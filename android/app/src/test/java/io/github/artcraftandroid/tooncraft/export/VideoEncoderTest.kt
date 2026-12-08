package io.github.artcraftandroid.tooncraft.export

import io.github.artcraftandroid.tooncraft.core.EncoderAsk
import io.github.artcraftandroid.tooncraft.core.EncoderTry
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer

class VideoEncoderTest {
    private fun tries(vararg names: String) = names.flatMap { n ->
        listOf(EncoderAsk.HIGH_PROFILE, EncoderAsk.PLAIN, EncoderAsk.BARE).map { EncoderTry(n, it, 9_953_280u) }
    }

    @Test
    fun theEncodersAreTriedInTurnUntilOneStartsAndWhyEachBeforeItDidntIsKept() {
        // the first encoder refuses every way of asking (as on the tester's device, where the
        // system picked none for 1920x1080), the second takes the plain profile
        val asked = mutableListOf<Pair<String, EncoderAsk>>()
        val started = firstThatStarts(tries("c2.vendor.avc.encoder", "c2.android.avc.encoder")) { t ->
            asked += t.name to t.ask
            if (t.name == "c2.vendor.avc.encoder" || t.ask == EncoderAsk.HIGH_PROFILE) throw IllegalStateException("configure failed")
            "codec ${t.name}"
        }
        assertEquals("codec c2.android.avc.encoder", started.value?.second)
        assertEquals(EncoderAsk.PLAIN, started.value?.first?.ask)
        assertEquals(5, asked.size)
        assertEquals(4, started.refused.size)
        assertEquals("c2.vendor.avc.encoder (HIGH_PROFILE): configure failed", started.refused.first())
    }

    @Test
    fun noEncoderStartingGivesNoneAndEveryReason() {
        val started = firstThatStarts(tries("a", "b")) { throw RuntimeException("refused") }
        assertNull(started.value)
        assertEquals(6, started.refused.size)
        assertEquals(firstThatStarts(emptyList<EncoderTry>()) { 1 }.refused, emptyList<String>())
    }

    @Test
    fun rowsGoInByTheirStrideTheLastCutToWhatThePlaneHolds() {
        // 3 rows of 4 bytes into rows 6 apart, the plane ending 2 bytes into the last row: the rest of it left out
        val src = ByteArray(12) { (it + 1).toByte() }
        val plane = ByteBuffer.allocate(6 * 2 + 2)
        copyRows(plane, 6, src, 0, 4, 3)
        assertArrayEquals(byteArrayOf(1, 2, 3, 4, 0, 0, 5, 6, 7, 8, 0, 0, 9, 10), plane.array())
        // back to back: all at once, from an offset
        val whole = ByteBuffer.allocate(8)
        copyRows(whole, 4, src, 4, 4, 2)
        assertArrayEquals(byteArrayOf(5, 6, 7, 8, 9, 10, 11, 12), whole.array())
    }

    @Test
    fun anInterleavedPictureIsFoundByItsPlanesSharingMemoryAndLeftAsItWas() {
        val memory = ByteArray(16) { it.toByte() }
        val all = ByteBuffer.wrap(memory)
        val u = all.duplicate().apply { position(0) }.slice()
        val v = all.duplicate().apply { position(1) }.slice()
        assertTrue(interleavedFromFirst(u, v))
        assertArrayEquals(ByteArray(16) { it.toByte() }, memory)
        // Cr first (NV21), or planes of their own: not
        assertFalse(interleavedFromFirst(v, u))
        assertFalse(interleavedFromFirst(ByteBuffer.allocate(8), ByteBuffer.allocate(8)))
        assertArrayEquals(ByteArray(16) { it.toByte() }, memory)
        assertFalse(interleavedFromFirst(ByteBuffer.allocate(1), ByteBuffer.allocate(1)))
    }
}
