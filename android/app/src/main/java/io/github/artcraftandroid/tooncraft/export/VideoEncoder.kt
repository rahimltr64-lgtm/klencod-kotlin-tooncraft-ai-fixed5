package io.github.artcraftandroid.tooncraft.export

import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.media.MediaFormat
import android.os.Build
import android.os.SystemClock
import io.github.artcraftandroid.tooncraft.core.EncoderAsk
import io.github.artcraftandroid.tooncraft.core.EncoderInfo
import io.github.artcraftandroid.tooncraft.core.EncoderTry
import io.github.artcraftandroid.tooncraft.core.ExportJobInfo
import io.github.artcraftandroid.tooncraft.core.LogLevel
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.encoderFailure
import io.github.artcraftandroid.tooncraft.core.encoderTries
import io.github.artcraftandroid.tooncraft.core.exportStallSeconds
import io.github.artcraftandroid.tooncraft.core.logLine
import java.nio.ByteBuffer

/**
 * A movie's frames through the system's H.264 encoder: each frame the core draws (I420, BT.709's
 * video range) goes in, and each encoded picture that comes out goes back to the core, which puts
 * it in the movie file. Runs on the thread that calls [run].
 */
/** What came of trying the ways to start an encoder in turn: the first that started (with its try), and why each before it didn't. */
internal class Started<T>(val value: Pair<EncoderTry, T>?, val refused: List<String>)

/**
 * Copies [rows] rows of [rowLength] bytes from [src] (from [from], one after another) into [dst], each [stride]
 * bytes after the one before (the last row cut to what [dst] holds); whole when the rows are back to back.
 */
internal fun copyRows(dst: ByteBuffer, stride: Int, src: ByteArray, from: Int, rowLength: Int, rows: Int) {
    if (stride == rowLength && dst.limit() >= rowLength * rows && src.size >= from + rowLength * rows) {
        dst.position(0)
        dst.put(src, from, rowLength * rows)
        return
    }
    for (y in 0 until rows) {
        val at = y * stride
        val n = minOf(rowLength, dst.limit() - at, src.size - (from + y * rowLength))
        if (n <= 0) return
        dst.position(at)
        dst.put(src, from + y * rowLength, n)
    }
}

/**
 * Whether [v] is the same memory as [u] one byte on: the colour differences interleaved, Cb first (NV12), so the
 * frame's interleaved rows go into [u] whole. Found by writing into [u] and reading [v] (each put back after).
 */
internal fun interleavedFromFirst(u: ByteBuffer, v: ByteBuffer): Boolean {
    if (u.limit() < 2 || v.limit() < 1) return false
    val (keptU, keptV) = u.get(1) to v.get(0)
    var shared = true
    for (mark in listOf(0x5A.toByte(), 0x3C.toByte())) {
        u.put(1, mark)
        shared = shared && v.get(0) == mark
    }
    u.put(1, keptU)
    if (!shared) v.put(0, keptV)
    return shared
}

/** How an encoder's input picture lays out its colour: three planes, the differences interleaved Cb first, or another way (filled a byte at a time). */
internal enum class ChromaLayout { PLANAR, INTERLEAVED, OTHER }

/** Tries [tries] in order until [start] gives one (it throws for a try that doesn't start). */
internal fun <T> firstThatStarts(tries: List<EncoderTry>, start: (EncoderTry) -> T): Started<T> {
    val refused = mutableListOf<String>()
    for (t in tries) {
        try {
            return Started(t to start(t), refused)
        } catch (e: Exception) {
            refused += "${t.name} (${t.ask}): ${e.message ?: e.javaClass.simpleName}"
        }
    }
    return Started(null, refused)
}

class VideoEncoder(private val s: Session, private val info: ExportJobInfo) {
    private val width = info.width.toInt()
    private val height = info.height.toInt()
    private val fps = info.fps.toInt().coerceAtLeast(1)

    /** How long the encoder may take no frame and give no picture before the export gives up (the core's bound). */
    private val stallMs = (exportStallSeconds() * 1000.0).toLong()

    /** When the encoder last took a frame or gave a picture. */
    private var lastProgress = SystemClock.uptimeMillis()

    /** The encoder's input pictures' layout, found on the first one. */
    private var layout: ChromaLayout? = null

    /** Where the time went, ms: waiting for the core's frames, copying them in, waiting for the encoder. */
    private var framesMs = 0L
    private var copyMs = 0L
    private var encoderMs = 0L

    /** Gives up on an encoder that has done nothing for [stallMs]. */
    private fun checkStalled(what: String) {
        if (SystemClock.uptimeMillis() - lastProgress > stallMs) error("the system's encoder stopped $what for ${stallMs / 1000} s")
    }

    /** Encodes every frame; [progress] after each, [cancelled] asked between them. */
    fun run(progress: (Int) -> Unit, cancelled: () -> Boolean) {
        val codec = start()
        val began = SystemClock.uptimeMillis()
        try {
            val out = MediaCodec.BufferInfo()
            val steps = info.steps.toInt()
            for (i in 0 until steps) {
                if (cancelled()) return
                var t = SystemClock.uptimeMillis()
                var index = codec.dequeueInputBuffer(TIMEOUT)
                while (index < 0) {
                    drain(codec, out, false, cancelled)
                    if (cancelled()) return
                    checkStalled("taking frames")
                    index = codec.dequeueInputBuffer(TIMEOUT)
                }
                val image = codec.getInputImage(index) ?: error("the encoder gave no picture to fill")
                val layout = layout ?: layoutOf(image).also { layout = it }
                encoderMs += SystemClock.uptimeMillis() - t
                t = SystemClock.uptimeMillis()
                // the frame as the picture lays it out where it can be copied in whole rows
                val frame = s.exportVideoFrame(i.toUInt(), layout == ChromaLayout.INTERLEAVED) ?: error("frame $i couldn't be drawn")
                framesMs += SystemClock.uptimeMillis() - t
                t = SystemClock.uptimeMillis()
                fill(image, frame, layout)
                copyMs += SystemClock.uptimeMillis() - t
                codec.queueInputBuffer(index, 0, width * height * 3 / 2, ptsUs(i), 0)
                lastProgress = SystemClock.uptimeMillis()
                t = SystemClock.uptimeMillis()
                drain(codec, out, false, cancelled)
                encoderMs += SystemClock.uptimeMillis() - t
                progress(i + 1)
            }
            var index = codec.dequeueInputBuffer(TIMEOUT)
            while (index < 0) {
                drain(codec, out, false, cancelled)
                if (cancelled()) return
                checkStalled("taking frames")
                index = codec.dequeueInputBuffer(TIMEOUT)
            }
            codec.queueInputBuffer(index, 0, 0, ptsUs(steps), MediaCodec.BUFFER_FLAG_END_OF_STREAM)
            lastProgress = SystemClock.uptimeMillis()
            val t = SystemClock.uptimeMillis()
            drain(codec, out, true, cancelled)
            encoderMs += SystemClock.uptimeMillis() - t
            logLine(LogLevel.INFO, "export", "movie frames: $steps in ${SystemClock.uptimeMillis() - began} ms (${layout?.name?.lowercase()} input): waiting for drawn frames $framesMs ms, copying them in $copyMs ms, the encoder $encoderMs ms")
        } finally {
            try {
                codec.stop()
            } catch (_: Exception) {
            }
            codec.release()
        }
    }

    private fun ptsUs(i: Int): Long = i.toLong() * 1_000_000L / fps

    /**
     * The encoder, configured and started for the job: the core orders the tries (the system's own pick, then
     * those that say they take the size, then the rest; each asked for less until it starts), since what an
     * encoder says it takes is often narrower than what it does.
     */
    private fun start(): MediaCodec {
        val list = MediaCodecList(MediaCodecList.REGULAR_CODECS)
        val pick = try {
            list.findEncoderForFormat(format(EncoderAsk.HIGH_PROFILE, info.bitRate))
        } catch (_: Exception) {
            null
        }
        val encoders = list.codecInfos.filter { c -> c.isEncoder && c.supportedTypes.any { it.equals(MediaFormat.MIMETYPE_VIDEO_AVC, ignoreCase = true) } }
            .mapNotNull { describe(it) }
        val started = firstThatStarts(encoderTries(encoders, pick, info.bitRate)) { t ->
            val codec = MediaCodec.createByCodecName(t.name)
            try {
                codec.configure(format(t.ask, t.bitRate), null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
                codec.start()
                codec
            } catch (e: Exception) {
                try {
                    codec.release()
                } catch (_: Exception) {
                }
                throw e
            }
        }
        started.value?.let { (t, codec) ->
            logLine(LogLevel.INFO, "export", "movie encoder ${t.name} (${t.ask}, ${t.bitRate} b/s) for ${width}x$height" + if (pick == null) ", the system picked none" else "")
            return codec
        }
        logLine(LogLevel.ERROR, "export", "no movie encoder started for ${width}x$height; encoders ${encoders.joinToString { "${it.name} (up to ${it.maxWidth}x${it.maxHeight}, takes the size ${it.takesSize})" }}; refused: ${started.refused.joinToString("; ")}")
        error(encoderFailure(width.toUInt(), height.toUInt(), encoders))
    }

    /** An encoder as the system describes it for this movie; none if it won't say. */
    private fun describe(c: MediaCodecInfo): EncoderInfo? = try {
        val caps = c.getCapabilitiesForType(MediaFormat.MIMETYPE_VIDEO_AVC)
        val video = caps.videoCapabilities
        val rates = video?.bitrateRange
        val hardware = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) c.isHardwareAccelerated else !c.name.startsWith("OMX.google.") && !c.name.startsWith("c2.android.")
        EncoderInfo(
            name = c.name,
            hardware = hardware,
            takesSize = video?.isSizeSupported(width, height) == true,
            maxWidth = (video?.supportedWidths?.upper ?: 0).coerceAtLeast(0).toUInt(),
            maxHeight = (video?.supportedHeights?.upper ?: 0).coerceAtLeast(0).toUInt(),
            minBitRate = (rates?.lower ?: 0).coerceAtLeast(0).toUInt(),
            maxBitRate = (rates?.upper ?: 0).coerceAtLeast(0).toUInt(),
        )
    } catch (_: Exception) {
        null
    }

    private fun format(ask: EncoderAsk, bitRate: UInt): MediaFormat = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height).apply {
        setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible)
        setInteger(MediaFormat.KEY_BIT_RATE, bitRate.toInt().coerceAtLeast(1))
        setInteger(MediaFormat.KEY_FRAME_RATE, fps)
        setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)
        if (ask == EncoderAsk.BARE) return@apply
        setInteger(MediaFormat.KEY_COLOR_STANDARD, MediaFormat.COLOR_STANDARD_BT709)
        setInteger(MediaFormat.KEY_COLOR_RANGE, MediaFormat.COLOR_RANGE_LIMITED)
        setInteger(MediaFormat.KEY_COLOR_TRANSFER, MediaFormat.COLOR_TRANSFER_SDR_VIDEO)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
        if (ask == EncoderAsk.HIGH_PROFILE) setInteger(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.AVCProfileHigh)
    }

    /** The input picture's colour layout. */
    private fun layoutOf(image: android.media.Image): ChromaLayout {
        val (y, u, v) = Triple(image.planes[0], image.planes[1], image.planes[2])
        return when {
            u.pixelStride == 1 && v.pixelStride == 1 -> ChromaLayout.PLANAR
            y.pixelStride == 1 && u.pixelStride == 2 && v.pixelStride == 2 && u.rowStride == v.rowStride && interleavedFromFirst(u.buffer, v.buffer) -> ChromaLayout.INTERLEAVED
            else -> ChromaLayout.OTHER
        }
    }

    /** Copies the frame (NV12 for an interleaved picture, else I420) into the encoder's picture, by its planes' strides. */
    private fun fill(image: android.media.Image, yuv: ByteArray, layout: ChromaLayout) {
        val cw = (width + 1) / 2
        val ch = (height + 1) / 2
        val planes = image.planes
        if (layout == ChromaLayout.INTERLEAVED) {
            val y = planes[0]
            copyRows(y.buffer, y.rowStride, yuv, 0, width, height)
            val (u, v) = planes[1] to planes[2]
            copyRows(u.buffer, u.rowStride, yuv, width * height, cw * 2, ch)
            // Cb's plane ends at its last byte: the last Cr byte is reached through Cr's
            val last = (ch - 1) * v.rowStride + (cw - 1) * 2
            if (last >= 0 && last < v.buffer.limit()) v.buffer.put(last, yuv[width * height + cw * ch * 2 - 1])
            return
        }
        val sources = listOf(Triple(0, width, height), Triple(width * height, cw, ch), Triple(width * height + cw * ch, cw, ch))
        for ((p, src) in sources.withIndex()) {
            val (start, w, h) = src
            val plane = planes[p]
            val buffer = plane.buffer
            val row = plane.rowStride
            val pixel = plane.pixelStride
            if (pixel == 1) {
                copyRows(buffer, row, yuv, start, w, h)
                continue
            }
            for (r in 0 until h) {
                val at = r * row
                for (x in 0 until w) {
                    val i = at + x * pixel
                    if (i < buffer.limit()) buffer.put(i, yuv[start + r * w + x])
                }
            }
        }
    }

    /**
     * Hands what the encoder gave out to the core; with [end], until the end of the stream, or until the job is
     * [cancelled] or the encoder gives nothing for too long.
     */
    private fun drain(codec: MediaCodec, out: MediaCodec.BufferInfo, end: Boolean, cancelled: () -> Boolean) {
        while (true) {
            val index = codec.dequeueOutputBuffer(out, if (end) TIMEOUT else 0)
            if (index >= 0) lastProgress = SystemClock.uptimeMillis()
            when {
                index == MediaCodec.INFO_TRY_AGAIN_LATER -> {
                    if (!end || cancelled()) return
                    checkStalled("giving pictures")
                }
                index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    // the parameter sets, where the encoder gives them this way
                    val format = codec.outputFormat
                    for (key in listOf("csd-0", "csd-1")) {
                        val b = format.getByteBuffer(key) ?: continue
                        val bytes = ByteArray(b.remaining())
                        b.get(bytes)
                        s.exportVideoConfig(bytes)
                    }
                }
                index >= 0 -> {
                    val buffer = codec.getOutputBuffer(index)
                    if (buffer != null && out.size > 0) {
                        buffer.position(out.offset)
                        buffer.limit(out.offset + out.size)
                        val bytes = ByteArray(out.size)
                        buffer.get(bytes)
                        if (out.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
                            s.exportVideoConfig(bytes)
                        } else {
                            s.exportVideoSample(bytes, out.presentationTimeUs, out.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0)
                        }
                    }
                    codec.releaseOutputBuffer(index, false)
                    if (out.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return
                }
            }
        }
    }

    private companion object {
        const val TIMEOUT = 10_000L
    }
}
