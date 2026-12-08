package io.github.artcraftandroid.tooncraft.canvas

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

class OpenerTest {
    /** Runnables kept to run when the test says, as the open thread's and the main thread's queues. */
    private class Queue {
        val jobs = ArrayDeque<Runnable>()
        fun add(r: Runnable) {
            jobs.addLast(r)
        }
        fun runAll() {
            while (jobs.isNotEmpty()) jobs.removeFirst().run()
        }
    }

    @Test
    fun aProjectIsReadOffTheScreensThreadAndWhatCameOfItToldOnIt() {
        val (reader, screen) = Queue() to Queue()
        val opener = Opener(reader::add, screen::add)
        val read = mutableListOf<String>()
        var told: Exception? = RuntimeException("not yet")
        assertTrue(opener.open("a.tsproj", { read += it }) { told = it })
        // nothing read on the calling (screen's) thread
        assertEquals(emptyList<String>(), read)
        assertTrue(opener.busy)
        reader.runAll()
        assertEquals(listOf("a.tsproj"), read)
        // what came of it waits for the screen's thread
        assertTrue(opener.busy)
        screen.runAll()
        assertNull(told)
        assertFalse(opener.busy)
    }

    @Test
    fun anOpenThatThrowsIsHandedOnNeverThrownAndASecondWaitsForTheFirst() {
        val (reader, screen) = Queue() to Queue()
        val opener = Opener(reader::add, screen::add)
        // the core's fault (a panic comes over as a runtime exception), not only a file error
        val fault = IllegalStateException("the core failed")
        var told: Exception? = null
        assertTrue(opener.open("big.tsproj", { throw fault }) { told = it })
        // a second tap while the first is read: nothing
        assertFalse(opener.open("other.tsproj", { throw AssertionError("not read") }) {})
        reader.runAll()
        screen.runAll()
        assertSame(fault, told)
        assertFalse(opener.busy)
        // over: the next one opens
        var again = false
        assertTrue(opener.open("other.tsproj", {}) { again = it == null })
        reader.runAll()
        screen.runAll()
        assertTrue(again)
    }
}
