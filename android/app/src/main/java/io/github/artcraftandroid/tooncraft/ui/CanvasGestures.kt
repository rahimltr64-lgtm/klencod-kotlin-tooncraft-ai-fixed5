package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.pipetteLooks
import kotlinx.coroutines.delay

/**
 * The pipette's loupe over the canvas while the pipette is in hand: the light halo, the dark edge,
 * the colour ring (the colour before below, the colour under its middle above) and the cross in
 * the middle. What it shows is the core's; it follows the pointer moving it.
 */
@Composable
fun PipetteLoupeOverlay(s: Session, vm: CanvasViewModel) {
    val l = remember(vm.version, vm.moves) { s.pipetteLoupe() } ?: return
    val k = remember { pipetteLooks() }
    Canvas(Modifier.fillMaxSize()) {
        val u = density
        val c = Offset(l.x * u, l.y * u)
        val r = k.size / 2f
        drawCircle(rgb(k.light), (r + k.halo / 2f) * u, c, style = Stroke(k.halo * u))
        drawCircle(rgb(k.dark), (r - k.border / 2f) * u, c, style = Stroke(k.border * u))
        val ring = (r - k.border - k.ring / 2f) * u
        drawCircle(rgb(l.previous), ring, c, style = Stroke(k.ring * u))
        clipRect(c.x - r * u, c.y - r * u, c.x + r * u, c.y + k.split * u) {
            drawCircle(rgb(l.current), ring, c, style = Stroke(k.ring * u))
        }
        val gap = k.tickGap * u
        val len = k.tickLength * u
        val w = k.tickWidth * u
        val light = rgb(k.light)
        drawRect(light, Offset(c.x - gap - len, c.y - w / 2f), Size(len, w))
        drawRect(light, Offset(c.x + gap, c.y - w / 2f), Size(len, w))
        drawRect(light, Offset(c.x - w / 2f, c.y - gap - len), Size(w, len))
        drawRect(light, Offset(c.x - w / 2f, c.y + gap), Size(w, len))
    }
}

/**
 * The page flip's number wheel while three fingers flip through the frames: the band behind the
 * middle row, then the numbers, each squashed and as strong as its place round the drum says.
 */
@Composable
fun PageFlipWheelOverlay(s: Session, vm: CanvasViewModel) {
    val w = remember(vm.version, vm.moves) { s.pageFlipWheel() } ?: return
    val measurer = rememberTextMeasurer()
    Canvas(Modifier.fillMaxSize()) {
        val u = density
        clipRect(w.x * u, w.y * u, (w.x + w.width) * u, (w.y + w.height) * u) {
            drawRoundRect(
                Color(w.bandColour.toInt()), Offset(w.bandX * u, w.bandY * u), Size(w.bandWidth * u, w.bandHeight * u),
                CornerRadius(w.bandRadius * u),
            )
            val middle = (w.x + w.width / 2f) * u
            for (r in w.rows) {
                val style = TextStyle(
                    fontSize = (r.size.coerceAtLeast(1f) * u).toSp(), fontFamily = Look.family,
                    color = rgb(w.textColour).copy(alpha = r.alpha.coerceIn(0f, 1f)),
                )
                val text = measurer.measure(r.text, style)
                val at = Offset(middle - text.size.width / 2f, r.y * u - text.size.height / 2f)
                // turned away round the drum: squashed upright about its middle, as wide
                withTransform({ scale(1f, r.squash.coerceIn(0f, 1f), Offset(middle, r.y * u)) }) {
                    drawText(text, topLeft = at)
                }
            }
        }
    }
}

/**
 * The name of the tool just picked from the bar over the canvas, at full strength and then fading
 * out, as the core says; asked again when the core says it changes.
 */
@Composable
fun ToolBannerOverlay(s: Session, vm: CanvasViewModel) {
    var tick by remember { mutableIntStateOf(0) }
    val b = remember(vm.version, tick) { s.toolBanner() } ?: return
    LaunchedEffect(b) {
        delay(if (b.redrawIn > 0f) (b.redrawIn * 1000f).toLong().coerceAtLeast(1L) else 16L)
        tick++
    }
    val measurer = rememberTextMeasurer()
    Canvas(Modifier.fillMaxSize()) {
        val u = density
        val style = TextStyle(
            fontSize = (b.size * u).toSp(), fontFamily = Look.family,
            color = rgb(b.colour).copy(alpha = b.alpha.coerceIn(0f, 1f)),
        )
        val text = measurer.measure(b.text, style)
        drawText(text, topLeft = Offset(b.x * u - text.size.width / 2f, b.y * u - text.size.height / 2f))
    }
}
