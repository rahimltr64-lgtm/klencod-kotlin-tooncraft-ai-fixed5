package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.EffectControl
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.transformLooks
import kotlin.math.hypot

/** A handle's mark over [r] (pixels): white with a thin dark edge so it shows on any picture. */
private fun DrawScope.cropMark(r: Rect) {
    val corner = CornerRadius(2f * density)
    drawRoundRect(Color.Black.copy(alpha = 0.55f), r.topLeft - Offset(density, density), r.size.copy(r.width + 2 * density, r.height + 2 * density), corner)
    drawRoundRect(Color.White, r.topLeft, r.size, corner)
}

/**
 * The crop tool over the canvas: the part of its rectangle past the canvas whitened, a black
 * outline, the corner and side handles, snapping's guides and, while a handle is dragged, the size
 * label. All the core's.
 */
@Composable
fun CropGizmoOverlay(s: Session, vm: CanvasViewModel) {
    val g = remember(vm.version, vm.moves) { s.cropGizmo() } ?: return
    val looks = remember { transformLooks() }
    Canvas(Modifier.fillMaxSize()) {
        val u = density
        val white = Color.White.copy(alpha = g.shade.coerceIn(0f, 1f))
        for (quad in g.pastCanvas) {
            if (quad.size < 3) continue
            val path = Path()
            quad.forEachIndexed { i, p -> if (i == 0) path.moveTo(p.x * u, p.y * u) else path.lineTo(p.x * u, p.y * u) }
            path.close()
            drawPath(path, white)
        }
        val corners = g.corners.map { Offset(it.x * u, it.y * u) }
        if (corners.size == 4) {
            val outline = Path()
            corners.forEachIndexed { i, p -> if (i == 0) outline.moveTo(p.x, p.y) else outline.lineTo(p.x, p.y) }
            outline.close()
            drawPath(outline, Color.Black, style = Stroke(width = u))
        }
        for (l in g.guides) drawLine(rgb(looks.guideColour), Offset(l.x0 * u, l.y0 * u), Offset(l.x1 * u, l.y1 * u), looks.guideWidth * u)
        g.handles.forEachIndexed { i, h ->
            val c = Offset(h.x * u, h.y * u)
            if (h.corner) {
                // an L along the rectangle's two sides from the corner
                val arm = h.width * 0.75f * u
                for (other in listOf(corners.getOrNull((i + 3) % 4), corners.getOrNull((i + 1) % 4))) {
                    if (other == null) continue
                    val d = other - c
                    val len = hypot(d.x, d.y).coerceAtLeast(1e-3f)
                    val end = c + d * (arm / len)
                    val pad = 2.5f * u
                    cropMark(Rect(minOf(c.x, end.x) - pad, minOf(c.y, end.y) - pad, maxOf(c.x, end.x) + pad, maxOf(c.y, end.y) + pad))
                }
            } else {
                val (hw, hh) = h.width * 0.75f * u / 2f to h.height * 0.75f * u / 2f
                cropMark(Rect(c.x - hw, c.y - hh, c.x + hw, c.y + hh))
            }
        }
    }
    val label = g.label ?: return
    val t = Look.theme
    At(label.x, label.y, label.width, label.height) {
        Box(
            Modifier.fillMaxSize().background(rgb(t.background2), RoundedCornerShape(label.radius.dp)),
            contentAlignment = Alignment.Center,
        ) { Label(label.text, label.size, rgb(t.foreground).copy(alpha = 0.9f), semibold = false) }
    }
}

/** The crop tool's cards in the Properties column (in place of the layer's while it is in hand). */
@Composable
fun CropPage(
    s: Session,
    vm: CanvasViewModel,
    left: Float,
    top: Float,
    width: Float,
    bottom: Float,
    onColourWell: (Float, Float) -> Unit,
    onChoice: (Boolean, ULong, EffectControl) -> Unit = { _, _, _ -> },
) {
    val cards = remember(vm.version) { s.cropCards() }
    var y = top + 50f
    for (card in cards) {
        val h = settingsCardHeight(card)
        if (y + h > bottom) break
        SettingsCard(s, vm, left + 7f, y, width - 14f, true, card, onColourWell, onChoice = onChoice)
        y += h + 12f
    }
}
