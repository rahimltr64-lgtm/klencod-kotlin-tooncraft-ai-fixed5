package io.github.artcraftandroid.tooncraft.canvas

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PointerFactsTest {
    @Test
    fun aPointersFirstComingIsToldOnceWithWhatAReportOfAPenNeeds() {
        val told = PointersTold()
        assertTrue(told.isNew(7, 2, 0x5002))
        assertFalse(told.isNew(7, 2, 0x5002))
        // the same device's finger, or its pen from another source, is told too
        assertTrue(told.isNew(7, 1, 0x1002))
        assertTrue(told.isNew(7, 2, 0x4002))
        val line = pointerFacts("down", deviceFacts(0x256c, 0x006d, null), 2, 0x5002, "pen", 0f, 0f..1f, 0, 1.5f)
        assertEquals(
            "a pointer down: device 256c:006d, tool stylus, source 0x5002, taken for pen; pressure 0.000 (its device gives 0.00 to 1.00); buttons 0x0; touch 1.5 px",
            line,
        )
        // a built-in device's name is told, an external one's isn't
        assertEquals("device 0001:0002 \"sec_e-pen\"", deviceFacts(1, 2, "sec_e-pen"))
        assertTrue(pointerFacts("hovering", "no device", 9, 0, "touch", 1f, null, 0, 0f).contains("tool 9") )
    }

    @Test
    fun eachDevicesFirstPenStrokeIsSummedUpAsItLifts() {
        val strokes = PenStrokesTold()
        strokes.began(3)
        assertTrue(strokes.summing)
        listOf(0f, 0.25f, 0.5f).forEach(strokes::sample)
        assertEquals("the first pen stroke from device 3: 3 samples, pressure 0.000 to 0.500", strokes.lifted())
        // its second isn't, nor a stroke never begun
        strokes.began(3)
        assertFalse(strokes.summing)
        assertNull(strokes.lifted())
        strokes.began(4)
        assertEquals("the first pen stroke from device 4: no samples", strokes.lifted())
        // a pen's buttons: none held is never told; each way they show, once
        val buttons = PenButtonsTold()
        assertFalse(buttons.isNew(4, 0, 0))
        assertTrue(buttons.isNew(4, 0x20, 0))
        assertFalse(buttons.isNew(4, 0x20, 0))
        assertTrue(buttons.isNew(4, 0x20, 0x20))
        assertEquals(
            "its buttons as keys: none said; its device's sources 0x5002; the system ignores stylus buttons (Ignore all stylus button presses is on)",
            penButtonKeysFacts(emptyList(), 0x5002, false),
        )
    }
}
