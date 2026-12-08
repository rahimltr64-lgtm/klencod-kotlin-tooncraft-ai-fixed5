package io.github.artcraftandroid.tooncraft.canvas

/**
 * Opens projects one at a time away from the screen's thread: [read] runs on [run]'s thread (reading a
 * large project takes seconds on a phone, and the screen never waits for it), and what came of it goes
 * to [done] on [post]'s thread: none, or what went wrong. Whatever the open throws is handed on, never
 * the app taken down by a file.
 */
class Opener(private val run: (Runnable) -> Unit, private val post: (Runnable) -> Unit) {
    /** A project is being opened: another open waits for it to end. */
    @Volatile
    var busy = false
        private set

    /** Opens [path] with [read]; false (nothing done) while another open is under way. */
    fun open(path: String, read: (String) -> Unit, done: (Exception?) -> Unit): Boolean {
        if (busy) return false
        busy = true
        run(
            Runnable {
                val failed = try {
                    read(path)
                    null
                } catch (e: Exception) {
                    e
                }
                post(
                    Runnable {
                        busy = false
                        done(failed)
                    },
                )
            },
        )
        return true
    }
}
