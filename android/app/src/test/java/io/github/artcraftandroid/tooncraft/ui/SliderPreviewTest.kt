package io.github.artcraftandroid.tooncraft.ui

import io.github.artcraftandroid.tooncraft.core.BarSliderLift
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SliderPreviewTest {
    @Test
    fun aTapOnTheKnobKeepsThePreviewAndADragLetGoClosesIt() {
        val open = SliderPreviewAt(strength = false, left = 10f, bottom = 50f, width = 206f)
        assertEquals(open.copy(kept = true), sliderPreviewLifted(open, false, BarSliderLift(0.4f, true)))
        assertNull(sliderPreviewLifted(open, false, BarSliderLift(0.4f, false)))
        // the other slider let go: this one's preview as it was
        assertEquals(open, sliderPreviewLifted(open, true, BarSliderLift(0.4f, false)))
        // nothing open: nothing to keep
        assertNull(sliderPreviewLifted(null, false, BarSliderLift(0.4f, true)))
    }
}
