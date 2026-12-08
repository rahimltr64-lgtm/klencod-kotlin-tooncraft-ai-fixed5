package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.DrawScope
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.Icon
import io.github.artcraftandroid.tooncraft.core.MeshBar
import io.github.artcraftandroid.tooncraft.core.MeshMode
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.transformLooks

private val looks = transformLooks()

/** A mesh point's handle [size] across at [c]: the transform handle's rings, scaled. */
private fun DrawScope.meshHandle(c: Offset, size: Float) {
    val u = density
    val k = size / looks.handle
    drawCircle(rgb(looks.handleOuter), size / 2f * u, c)
    drawCircle(rgb(looks.handleRing), (size / 2f - looks.handleRingWidth * k) * u, c)
    drawCircle(rgb(looks.handleMiddle), looks.handleMiddleSide * k / 2f * u, c)
}

/**
 * The mesh tool's mesh over the canvas: every triangle's edges (a white line under a thin coloured
 * one) and its points as handles, the one being dragged larger. All the core's.
 */
@Composable
fun MeshGizmoOverlay(s: Session, vm: CanvasViewModel) {
    val g = remember(vm.version, vm.moves) { s.meshGizmo() } ?: return
    Canvas(Modifier.fillMaxSize()) {
        val u = density
        for (e in g.edges) drawLine(rgb(g.halo), Offset(e.x0 * u, e.y0 * u), Offset(e.x1 * u, e.y1 * u), g.haloWidth * u)
        for (e in g.edges) drawLine(rgb(g.line), Offset(e.x0 * u, e.y0 * u), Offset(e.x1 * u, e.y1 * u), g.lineWidth * u)
        g.points.forEachIndexed { i, p ->
            val dragged = g.dragged?.toInt() == i
            meshHandle(Offset(p.x * u, p.y * u), if (dragged) g.draggedPoint else g.point)
        }
    }
}

/** The left bar while a mesh is selected ([bar], from the core): back (dimmer), add, cut and transform. */
@Composable
fun MeshToolBar(s: Session, vm: CanvasViewModel, bar: MeshBar, onBack: () -> Unit) {
    val z = Look.sizes
    val t = Look.theme
    At(0f, z.topBar, z.button, z.button) {
        val source = remember { MutableInteractionSource() }
        Canvas(Modifier.fillMaxSize().clickable(interactionSource = source, indication = null) {
            s.meshBack()
            onBack()
            vm.changed()
        }) { drawIcon(Icon.TOOL_BACK, rgb(t.toolBack)) }
    }
    val modes = listOf(
        Triple(Icon.MESH_ADD, bar.add, MeshMode.ADD),
        Triple(Icon.MESH_CUT, bar.cut, MeshMode.CUT),
        Triple(Icon.MESH_TRANSFORM, bar.transform, MeshMode.TRANSFORM),
    )
    modes.forEachIndexed { i, (icon, on, mode) ->
        At(0f, z.topBar + (i + 1) * z.button, z.button, z.button) {
            IconButton(icon, on = on, modifier = Modifier.fillMaxSize()) {
                s.pickMeshMode(mode)
                vm.changed()
            }
        }
    }
}
