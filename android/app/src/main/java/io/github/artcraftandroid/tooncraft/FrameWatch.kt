package io.github.artcraftandroid.tooncraft

import android.os.Handler
import android.os.HandlerThread
import android.view.FrameMetrics
import android.view.Window
import io.github.artcraftandroid.tooncraft.core.slowFrameMs

/**
 * The interface's frames as the system measures them: one that took the core's slow frame time or
 * longer is handed on with where its time went (the core's noteInterfaceFrame puts it in the log,
 * bounded, with what was open). The system tells each frame's times on a thread of their own.
 */
object FrameWatch {
    private var thread: HandlerThread? = null
    private var listener: Window.OnFrameMetricsAvailableListener? = null

    /** From now on, a slow frame of [window]'s goes to [slow] (its total ms and its parts). */
    fun watch(window: Window, slow: (ULong, String) -> Unit) {
        stop(window)
        val limit = runCatching { slowFrameMs() }.getOrDefault(100uL)
        val t = HandlerThread("frame watch").apply { start() }
        val l = Window.OnFrameMetricsAvailableListener { _, metrics, _ ->
            val total = metrics.getMetric(FrameMetrics.TOTAL_DURATION) / 1_000_000
            if (total >= 0 && total.toULong() >= limit) {
                runCatching { slow(total.toULong(), parts(metrics)) }
            }
        }
        runCatching { window.addOnFrameMetricsAvailableListener(l, Handler(t.looper)) }
            .onSuccess { thread = t; listener = l }
            .onFailure { t.quitSafely() }
    }

    /** No more watching [window]'s frames. */
    fun stop(window: Window) {
        listener?.let { runCatching { window.removeOnFrameMetricsAvailableListener(it) } }
        listener = null
        thread?.quitSafely()
        thread = null
    }

    /** Where a frame's time went, as the system tells it (ms). */
    private fun parts(m: FrameMetrics): String {
        fun ms(id: Int) = m.getMetric(id) / 1_000_000
        val first = if (m.getMetric(FrameMetrics.FIRST_DRAW_FRAME) == 1L) ", the window's first" else ""
        return "waiting ${ms(FrameMetrics.UNKNOWN_DELAY_DURATION)} ms, input ${ms(FrameMetrics.INPUT_HANDLING_DURATION)} ms, " +
            "animation ${ms(FrameMetrics.ANIMATION_DURATION)} ms, layout ${ms(FrameMetrics.LAYOUT_MEASURE_DURATION)} ms, " +
            "draw ${ms(FrameMetrics.DRAW_DURATION)} ms, sync ${ms(FrameMetrics.SYNC_DURATION)} ms, " +
            "GPU commands ${ms(FrameMetrics.COMMAND_ISSUE_DURATION)} ms, swap ${ms(FrameMetrics.SWAP_BUFFERS_DURATION)} ms$first"
    }
}
