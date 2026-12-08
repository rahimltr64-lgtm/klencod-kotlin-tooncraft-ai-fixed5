package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.Icon
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.liquifyOptionLeft
import io.github.artcraftandroid.tooncraft.core.moreWidth
import io.github.artcraftandroid.tooncraft.core.shapeHandleLooks

private val handleLooks = shapeHandleLooks()

/** The brush's (or eraser's) Edit Shape button before the Size slider, where Liquify goes, after a stroke Shape Assist made a shape of (lit while the shape is edited). */
@Composable
fun EditShapeButton(s: Session, vm: CanvasViewModel, w: Float, drop: Float) {
    val b = remember(vm.version) { s.editShapeButton() }
    if (!b.shown) return
    val t = Look.theme
    val z = Look.sizes
    val left = liquifyOptionLeft(w, w)
    val bw = moreWidth(w)
    val height = 40f
    val top = drop + (z.topBar - height) / 2f
    At(left, top, bw, height) {
        Box(
            Modifier.fillMaxSize()
                .background(if (b.on) rgb(t.accent2) else rgb(t.background2), RoundedCornerShape(8.dp))
                .clickable {
                    s.tapEditShape()
                    vm.changed()
                },
            contentAlignment = Alignment.Center,
        ) {
            Canvas(Modifier.offset(0.dp, 0.dp).requiredSize(50.dp)) {
                drawIcon(Icon.EDIT_SHAPE, rgb(t.foreground), if (b.on) rgb(t.accent2) else rgb(t.background2))
            }
        }
    }
}

/** Edit Shape's handles on the shape's points while it edits: white discs in a dark ring (the core's places). */
@Composable
fun ShapeHandlesOverlay(s: Session, vm: CanvasViewModel) {
    val handles = remember(vm.version, vm.moves) { s.editShapeHandles() }
    if (handles.isEmpty()) return
    Canvas(Modifier.fillMaxSize()) {
        val u = density
        val r = handleLooks.size / 2f * u
        val ring = handleLooks.ringWidth * u
        for (h in handles) {
            val c = Offset(h.x * u, h.y * u)
            drawCircle(rgb(handleLooks.fill), r, c)
            drawCircle(rgb(handleLooks.ring), r - ring / 2f, c, style = Stroke(ring))
        }
    }
}
