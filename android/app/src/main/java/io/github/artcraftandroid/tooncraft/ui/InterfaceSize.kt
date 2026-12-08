package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.Density
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.screenPpi
import io.github.artcraftandroid.tooncraft.core.touchDeviceKind
import io.github.artcraftandroid.tooncraft.core.touchGrowth

/**
 * How much small touch targets (a slider's knob, the curve's points) reach further than drawn on this
 * screen at the interface's size, so a finger takes them from as far away in millimetres as on the
 * measured screen (the core's `touchGrowth`): 1 on a tablet at 100 %, more on a phone at 72 %.
 */
val LocalTouchGrowth = compositionLocalOf { 1f }

/**
 * The system's [base] density with the interface's on it: [density] pixels per dp, the core's (the
 * system's density times Settings › Appearance › Interface Size's factor). The text keeps the system's
 * font scale. The system's own is kept as it is when nothing changes, and when [density] is no density.
 */
fun scaledDensity(base: Density, density: Float): Density =
    if (!density.isFinite() || density <= 0f || density == base.density) base else Density(density, base.fontScale)

/**
 * The app's screens drawn at the interface's size: every dp in them (the core's interface units) is
 * drawn at the density the core works out for the window, the device and the size picked, so the
 * bars, panels, popovers, menus, cards and the timeline all scale together and the screens lay
 * themselves out in the window's units at that size. The canvas keeps its pixels.
 */
@Composable
fun InterfaceSized(model: CanvasViewModel, content: @Composable () -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val base = LocalDensity.current
        // a phone or a tablet by the screen's shorter side (not the window's)
        val kind = touchDeviceKind(LocalConfiguration.current.smallestScreenWidthDp.toFloat())
        // read again only when the size picked changes (its row or its keys)
        val picked by remember(model) { derivedStateOf { model.version; model.session.interfaceSizeIndex() } }
        val (w, h) = constraints.maxWidth.toFloat() to constraints.maxHeight.toFloat()
        val scale = remember(w, h, base.density, kind, picked) { model.session.interfaceScale(w, h, base.density, kind) }
        // the screen's real pixels to the inch, for how far small targets reach (the core's reading
        // of what the system says: the panel's own, each drawn pixel larger under a smaller size set
        // over the panel's)
        val view = LocalView.current
        val metrics = view.resources.displayMetrics
        val display = view.display
        val ppi = remember(metrics.xdpi, metrics.ydpi, metrics.densityDpi, display, w, h) {
            val real = android.graphics.Point()
            @Suppress("DEPRECATION")
            display?.getRealSize(real)
            val mode = display?.mode
            val drawn = minOf(real.x, real.y).toFloat()
            val panel = if (mode != null) minOf(mode.physicalWidth, mode.physicalHeight).toFloat() else 0f
            screenPpi(metrics.xdpi, metrics.ydpi, metrics.densityDpi.toFloat(), drawn, panel)
        }
        SideEffect { model.session.setScreenPpi(ppi) }
        val growth = remember(scale.density, ppi) { touchGrowth(scale.density, ppi) }
        CompositionLocalProvider(LocalDensity provides scaledDensity(base, scale.density), LocalTouchGrowth provides growth) { content() }
    }
}
