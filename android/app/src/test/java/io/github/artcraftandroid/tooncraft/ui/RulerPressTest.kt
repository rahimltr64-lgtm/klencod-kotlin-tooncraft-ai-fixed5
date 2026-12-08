package io.github.artcraftandroid.tooncraft.ui

import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Presses on the ruler sampled at 120 Hz on a tablet at 2.5 px a unit, its interface at 95 %. */
class RulerPressTest {
    private val unit = 2.5f * 0.95f
    private val hz = 120

    /** The samples of a press from [x0] (px) for [seconds], at [at] (its place a fraction of the way through). */
    private fun samples(x0: Float, seconds: Float, at: (Float) -> Float): List<Float> {
        val n = (seconds * hz).toInt()
        return (1..n).map { x0 + at(it.toFloat() / n) }
    }

    /** The first sample (counted from 1) at which [xs] scrub, or null when the press stays a tap. */
    private fun scrubsFrom(x0: Float, xs: List<Float>): Int? {
        val press = RulerPress(x0, unit)
        var first: Int? = null
        xs.forEachIndexed { i, x -> if (press.move(x) && first == null) first = i + 1 }
        // once it scrubs it keeps scrubbing, even back where it landed
        if (first != null) assertTrue(press.move(x0))
        return first
    }

    @Test
    fun aDragScrubsOnceItHasGoneTenUnitsAcrossAndAHeldOrTremblingPressStaysATap() {
        val x0 = 600f
        // a drag of 41 units in a third of a second (40 samples): past ten units at the 10th sample, 83 ms in
        assertEquals(10, scrubsFrom(x0, samples(x0, 1f / 3f) { f -> f * 41f * unit }))
        // to the left the same
        assertEquals(10, scrubsFrom(x0, samples(x0, 1f / 3f) { f -> -f * 41f * unit }))
        // a slow drag, 11 units in 3 s: no time limit, it scrubs once ten units across (the 328th sample, 2.73 s in)
        assertEquals(328, scrubsFrom(x0, samples(x0, 3f) { f -> f * 11f * unit }))
        // held 1.5 s, trembling 1.5 px either way at each sample: a tap (on the play cursor, its menu), though the
        // trembling travels 537 px, past ten units' 23.75 px (counting the travel took it for a drag)
        val trembling = (1..180).map { x0 + if (it % 2 == 0) 1.5f else -1.5f }
        val travel = trembling.zipWithNext { a, b -> abs(b - a) }.sum()
        assertEquals(537f, travel, 0.01f)
        assertEquals(null, scrubsFrom(x0, trembling))
        // just short of ten units, held: a tap
        assertEquals(null, scrubsFrom(x0, samples(x0, 1f) { f -> f * 9.9f * unit }))
        val press = RulerPress(x0, unit)
        assertFalse(press.move(x0 + 9.9f * unit))
        assertTrue(press.move(x0 + 10.01f * unit))
    }
}
