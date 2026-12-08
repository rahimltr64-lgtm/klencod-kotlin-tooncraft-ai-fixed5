package io.github.artcraftandroid.tooncraft.ui

import kotlin.math.abs

/**
 * A press on the timeline's ruler that landed at [x0] (px), at [unit] px a unit: a tap until it
 * has gone [SLOP] units across from there, however long it is held and however it trembles, then
 * a scrub for the rest of the press (the playhead following it frame by frame).
 */
internal class RulerPress(private val x0: Float, private val unit: Float) {
    var scrubbing = false
        private set

    /** The press moved to [x] (px): whether it scrubs now. */
    fun move(x: Float): Boolean {
        if (!scrubbing && abs(x - x0) >= SLOP * unit) scrubbing = true
        return scrubbing
    }

    companion object {
        /** How far across a press goes before it scrubs, in units. */
        const val SLOP = 10f
    }
}
