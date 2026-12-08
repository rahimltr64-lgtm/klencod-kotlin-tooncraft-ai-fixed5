package io.github.artcraftandroid.tooncraft.ui

import org.junit.Assert.assertEquals
import org.junit.Test

class OnceTest {
    @Test
    fun doneThenTheFocusLostRenamesOnce() {
        var renames = 0
        val commit = Once { renames++ }
        // the keyboard's Done, then the field losing its focus as it goes
        commit()
        commit()
        assertEquals(1, renames)
    }
}
