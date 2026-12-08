package io.github.artcraftandroid.tooncraft

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import io.github.artcraftandroid.tooncraft.core.ThreadWatch
import io.github.artcraftandroid.tooncraft.core.WatchTold
import io.github.artcraftandroid.tooncraft.core.watchLookMs
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

/**
 * Asks the app's own thread to answer every so often while the app is in front, and hands the core's
 * [ThreadWatch] the times: when the thread has kept the question waiting long enough, the log gets where it
 * is (its stack), and how long it was gone once it answers. Before Android 11 the system keeps no account of
 * an app it closed as not responding, and a log sent after such a freeze said nothing of it.
 */
object MainThreadWatch {
    /** How many of the stack's frames go in the log. */
    private const val FRAMES_TOLD = 40

    @Volatile
    private var watcher: Thread? = null

    /** Watches from now on (the app came to the front); one watcher at a time. */
    @Synchronized
    fun start() {
        if (watcher != null) return
        val main = Looper.getMainLooper()
        val handler = Handler(main)
        watcher = Thread({ watch(handler, main.thread) }, "tooncraft-main-watch").apply {
            isDaemon = true
            start()
        }
    }

    /** Stops watching (the app went away): an app out of sight wakes for nothing. */
    @Synchronized
    fun stop() {
        watcher?.interrupt()
        watcher = null
    }

    private fun watch(handler: Handler, main: Thread) {
        val look = watchLookMs().toLong()
        val answered = AtomicLong(SystemClock.uptimeMillis())
        val asked = AtomicBoolean(false)
        ThreadWatch().use { stalls ->
            try {
                while (watcher === Thread.currentThread()) {
                    // asked again only once it has answered, so a stalled thread's queue doesn't fill with questions
                    if (asked.compareAndSet(false, true)) {
                        handler.post {
                            answered.set(SystemClock.uptimeMillis())
                            asked.set(false)
                        }
                    }
                    Thread.sleep(look)
                    val told = stalls.look(SystemClock.uptimeMillis().toULong(), answered.get().toULong()) ?: continue
                    stalls.tell(told, if (told is WatchTold.Stalled) stackOf(main) else "")
                }
            } catch (_: InterruptedException) {
                // stopped
            }
        }
    }

    private fun stackOf(thread: Thread): String =
        thread.stackTrace.take(FRAMES_TOLD).joinToString("\n") { "    at $it" }.ifEmpty { "    (no frames)" }
}
