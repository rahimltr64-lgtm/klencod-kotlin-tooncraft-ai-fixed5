package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

class InterfaceSizeTest {
    private val phone = Density(2.625f, fontScale = 1.3f)

    @Test
    fun theCoresDensityDrawsEveryDpAtItsFactorAndKeepsTheFontScale() {
        // a 412 dp phone at Automatic: 0.72 of 2.625
        val d = scaledDensity(phone, 2.625f * 0.72f)
        assertEquals(1.89f, d.density, 1e-4f)
        assertEquals(1.3f, d.fontScale, 1e-6f)
        with(d) {
            // the bars' 50 units: 36 dp of the screen's
            assertEquals(94.5f, 50.dp.toPx(), 1e-3f)
            assertEquals(36f, 50.dp.toPx() / phone.density, 1e-3f)
        }
        // text scales with the rest, the system's font scale on it as before
        val text = with(phone) { 14.sp.toPx() }
        assertEquals(text * 0.72f, with(d) { 14.sp.toPx() }, 1e-3f)
        // 200 % on a desktop-like 1.5: three pixels a unit
        with(scaledDensity(Density(1.5f), 3f)) { assertEquals(150f, 50.dp.toPx(), 1e-3f) }
    }

    @Test
    fun theSystemsDensityStaysWhenNothingChangesOrTheCoreGivesNoDensity() {
        assertSame(phone, scaledDensity(phone, 2.625f))
        for (bad in listOf(Float.NaN, Float.POSITIVE_INFINITY, 0f, -1f)) assertSame(phone, scaledDensity(phone, bad))
    }
}
