package io.github.artcraftandroid.tooncraft.ui

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BlockTouchesTest {
    @Test
    fun aHeldFingersMovesAreLeftToTheListsOnAPageAndEverythingElseIsTaken() {
        // the tester's font list: a page over the panel takes the touches under it, and took the
        // finger's moves too, after its list saw them, so the list's drag was called off each time
        // (it never scrolled, nor did any list, menu row or custom drag on such a page)
        assertFalse("a held move", blocksChange(pressed = true, previousPressed = true))
        // a press and a let-go are taken (nothing round the page starts on them)
        assertTrue("a press", blocksChange(pressed = true, previousPressed = false))
        assertTrue("a let-go", blocksChange(pressed = false, previousPressed = true))
        // a hover and the wheel (no button held) are taken
        assertTrue("a hover or the wheel", blocksChange(pressed = false, previousPressed = false))
    }
}
