package io.github.artcraftandroid.tooncraft

import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.Context
import android.content.pm.ApplicationInfo
import android.hardware.display.DisplayManager
import android.os.Build
import android.view.Display
import androidx.annotation.RequiresApi
import androidx.core.content.edit
import androidx.core.content.pm.PackageInfoCompat
import io.github.artcraftandroid.tooncraft.core.DeviceFacts
import io.github.artcraftandroid.tooncraft.core.LogLevel
import io.github.artcraftandroid.tooncraft.core.RunExit
import io.github.artcraftandroid.tooncraft.core.logCrash
import io.github.artcraftandroid.tooncraft.core.logLine
import io.github.artcraftandroid.tooncraft.core.logNote
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream

/**
 * What the app's log tells of the tablet and of how runs ended, from what the system says (the
 * core writes it: see its applog): the device's summary, a crash nothing caught, and how the
 * system says the last runs ended, with the trace it kept of one that stopped answering.
 */
object RunLog {
    /**
     * A failure for the log's file as well as the system's log, bounded for each [what] (the core's
     * notes): what was being done (never a file's name), the exception's kind and message, and the
     * first frames of where it was thrown.
     */
    fun failed(what: String, e: Throwable, level: LogLevel = LogLevel.ERROR) {
        val frames = e.stackTrace.take(4).joinToString("") { "\n    at $it" }
        runCatching { logNote(level, what, "${e.javaClass.simpleName}: ${e.message}$frames") }
    }

    /** How many of the last runs' ends are told. */
    private const val RUNS = 5

    /** The most of a trace read, bytes (the core tells 32 KB of it). */
    private const val TRACE_READ_MOST = 64 shl 10

    /** Where the newest end told is kept (its time), so that each trace is told once. */
    private const val PREFS = "log"
    private const val TOLD = "exitTold"

    /** The tablet as the system tells it, for the top of the log. */
    @Suppress("DEPRECATION")
    fun device(context: Context): DeviceFacts {
        val info = runCatching { context.packageManager.getPackageInfo(context.packageName, 0) }.getOrNull()
        val debug = (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
        val am = context.getSystemService(ActivityManager::class.java)
        val memory = ActivityManager.MemoryInfo()
        runCatching { am?.getMemoryInfo(memory) }
        val metrics = context.resources.displayMetrics
        val display = runCatching {
            context.getSystemService(DisplayManager::class.java)?.getDisplay(Display.DEFAULT_DISPLAY)
        }.getOrNull()
        val chip = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            "${Build.SOC_MANUFACTURER} ${Build.SOC_MODEL}"
        } else {
            Build.HARDWARE
        }
        val library = File(context.applicationInfo.nativeLibraryDir ?: "").name
        return DeviceFacts(
            version = info?.versionName ?: "?",
            build = "version code ${info?.let { PackageInfoCompat.getLongVersionCode(it) } ?: "?"}, ${if (debug) "debug" else "release"}",
            system = "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})",
            device = "${Build.MANUFACTURER} ${Build.MODEL} (${Build.DEVICE}), build ${Build.FINGERPRINT}",
            chip = chip,
            cores = Runtime.getRuntime().availableProcessors().toUInt(),
            abis = "${Build.SUPPORTED_ABIS.joinToString()}; the app's library: $library",
            memoryTotal = memory.totalMem.takeIf { it > 0 }?.toULong(),
            memoryAvailable = memory.availMem.takeIf { it > 0 }?.toULong(),
            appMemory = Runtime.getRuntime().maxMemory().takeIf { it in 1 until Long.MAX_VALUE }?.toULong(),
            memoryLow = memory.lowMemory || am?.isLowRamDevice == true,
            screenWidth = metrics.widthPixels.toUInt(),
            screenHeight = metrics.heightPixels.toUInt(),
            density = metrics.density,
            dpi = metrics.densityDpi.toUInt(),
            refreshHz = display?.refreshRate,
        )
    }

    /** An exception nothing caught: its stack into the log, before the system's handler ends the app. */
    fun catchCrashes() {
        val before = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, error ->
            runCatching { logCrash("uncaught on thread \"${thread.name}\": ${error.stackTraceToString().trimEnd()}") }
            before?.uncaughtException(thread, error)
        }
    }

    /**
     * How the system says the app's last runs ended (Android 11 on), into the log, off the main
     * thread: a trace is read.
     */
    fun tellLastRuns(context: Context) {
        Thread({
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                runCatching { io.github.artcraftandroid.tooncraft.core.tellLastRuns(lastRuns(context)) }
                    .onFailure { logLine(LogLevel.WARNING, "runs", "how the last runs ended couldn't be read: $it") }
            } else {
                logLine(LogLevel.INFO, "runs", "the system tells how runs ended from Android 11 on")
            }
        }, "tooncraft-last-runs").start()
    }

    /** The last runs' ends as the system keeps them, a trace with the newest not told before. */
    @RequiresApi(Build.VERSION_CODES.R)
    private fun lastRuns(context: Context): List<RunExit> {
        val am = context.getSystemService(ActivityManager::class.java) ?: return emptyList()
        val exits = am.getHistoricalProcessExitReasons(context.packageName, 0, RUNS)
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val told = prefs.getLong(TOLD, 0L)
        val runs = exits.map { e ->
            val trace = if (e.timestamp > told && e.reason == ApplicationExitInfo.REASON_ANR) trace(e) else null
            RunExit(
                atMs = e.timestamp,
                reason = e.reason,
                status = e.status,
                importance = e.importance,
                pssKb = e.pss.coerceAtLeast(0).toULong(),
                rssKb = e.rss.coerceAtLeast(0).toULong(),
                description = e.description ?: "",
                trace = trace,
            )
        }
        exits.maxOfOrNull { it.timestamp }?.let { newest -> prefs.edit { putLong(TOLD, newest) } }
        return runs
    }

    /** The system's trace of how a run ended, as text; none if it kept none. */
    @RequiresApi(Build.VERSION_CODES.R)
    private fun trace(exit: ApplicationExitInfo): String? = runCatching {
        exit.traceInputStream?.use { String(readAtMost(it, TRACE_READ_MOST), Charsets.UTF_8) }
    }.getOrNull()

    private fun readAtMost(input: InputStream, most: Int): ByteArray {
        val out = ByteArrayOutputStream()
        val buffer = ByteArray(16 shl 10)
        while (out.size() < most) {
            val n = input.read(buffer, 0, minOf(buffer.size, most - out.size()))
            if (n < 0) break
            out.write(buffer, 0, n)
        }
        return out.toByteArray()
    }
}
