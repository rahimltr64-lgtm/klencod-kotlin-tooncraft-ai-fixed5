package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.EffectControl
import io.github.artcraftandroid.tooncraft.core.GuidePath
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.guidePageLooks

private fun colour(r: Float, g: Float, b: Float, a: Float) = Color(r.coerceIn(0f, 1f), g.coerceIn(0f, 1f), b.coerceIn(0f, 1f), a.coerceIn(0f, 1f))

/**
 * The drawing guide and the ruler over the canvas: the ruler's band, the guide's lines and their
 * handles. What and where come from the core (interface units). Read again whenever the session
 * changes or a pointer moves on the canvas.
 */
@Composable
fun GuideOverlayView(s: Session, vm: CanvasViewModel) {
    val o = remember(vm.version, vm.moves) { s.guideOverlay() } ?: return
    val t = Look.theme
    Canvas(Modifier.fillMaxSize()) {
        val u = density
        // the guide's lines, the ruler's fills and lines over them, the handles over all
        fun lines(paths: List<GuidePath>) {
            for (p in paths) {
                val c = colour(p.r, p.g, p.b, p.a)
                if (p.points.size == 4 && !p.closed) {
                    drawLine(c, Offset(p.points[0] * u, p.points[1] * u), Offset(p.points[2] * u, p.points[3] * u), p.width * u)
                    continue
                }
                val path = Path()
                for (k in 0 until p.points.size / 2) {
                    val x = p.points[2 * k] * u
                    val y = p.points[2 * k + 1] * u
                    if (k == 0) path.moveTo(x, y) else path.lineTo(x, y)
                }
                if (p.closed) path.close()
                drawPath(path, c, style = Stroke(p.width * u))
            }
        }
        lines(o.paths)
        for (f in o.fills) {
            if (f.points.size < 6) continue
            val path = Path()
            for (k in 0 until f.points.size / 2) {
                val x = f.points[2 * k] * u
                val y = f.points[2 * k + 1] * u
                if (k == 0) path.moveTo(x, y) else path.lineTo(x, y)
            }
            path.close()
            drawPath(path, colour(f.r, f.g, f.b, f.a))
        }
        lines(o.rulerPaths)
        for (h in o.handles) {
            val at = Offset(h.x * u, h.y * u)
            drawCircle(rgb(o.handleBack), o.handleOuter / 2f * u, at)
            drawCircle(rgb(o.handleRing), (o.handleOuter / 2f - o.handleRingWidth / 2f) * u, at, style = Stroke(o.handleRingWidth * u))
            drawCircle(if (h.held) rgb(t.accent1) else rgb(o.handleFill), o.handleInner / 2f * u, at)
        }
    }
}

/**
 * The Edit Guides page in the Properties column at [left], [top] ([width] wide, down to
 * [bottom]): Cancel and Done under the title, then the core's cards. False when it isn't open.
 */
@Composable
fun GuidesPage(
    s: Session,
    vm: CanvasViewModel,
    left: Float,
    top: Float,
    width: Float,
    bottom: Float,
    onColourWell: (Float, Float) -> Unit,
    onChoice: (Boolean, ULong, EffectControl) -> Unit = { _, _, _ -> },
): Boolean {
    val editing = remember(vm.version) { s.editingGuides() }
    if (!editing) return false
    val t = Look.theme
    val z = guidePageLooks()
    val w = (width - 2 * z.buttonInset - z.buttonGap) / 2
    val buttons = listOf(Triple("Cancel", left + z.buttonInset, t.disabled), Triple("Done", left + z.buttonInset + w + z.buttonGap, t.accent2))
    for ((label, x, fill) in buttons) {
        At(x, top + z.buttonTop, w, z.buttonHeight) {
            Box(
                Modifier.fillMaxSize().background(rgb(fill), RoundedCornerShape(z.buttonRadius.dp)).clickable {
                    if (label == "Done") s.guidesDone() else s.guidesCancel()
                    vm.changed()
                },
                contentAlignment = Alignment.Center,
            ) { Label(label, z.labelSize, rgb(t.buttonText)) }
        }
    }
    val cards = remember(vm.version) { s.guideCards() }
    var y = top + z.cardsTop
    for (card in cards) {
        val h = settingsCardHeight(card)
        if (y + h > bottom) break
        SettingsCard(s, vm, left + 7f, y, width - 14f, true, card, onColourWell, onChoice = onChoice)
        y += h + 12f
    }
    return true
}
