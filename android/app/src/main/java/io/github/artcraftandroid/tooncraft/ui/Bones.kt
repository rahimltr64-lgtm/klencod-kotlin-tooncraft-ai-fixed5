package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.BoneBar
import io.github.artcraftandroid.tooncraft.core.BoneMode
import io.github.artcraftandroid.tooncraft.core.GizmoPoint
import io.github.artcraftandroid.tooncraft.core.Icon
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.Tool

/**
 * The bone tool's bones over the canvas: each a kite of four lines (the selected one in its own
 * colour, last), the selected bone's rotation limits and, in transform mode, its spots. All the
 * core's.
 */
@Composable
fun BoneGizmoOverlay(s: Session, vm: CanvasViewModel) {
    val g = remember(vm.version, vm.moves) { s.boneGizmo() } ?: return
    Canvas(Modifier.fillMaxSize()) {
        val u = density
        fun o(p: GizmoPoint) = Offset(p.x * u, p.y * u)
        // the layers being bound: the one picked and those bound, outlined under the bones
        for (l in g.outlines) {
            val first = l.points.firstOrNull() ?: continue
            val path = Path().apply {
                moveTo(o(first).x, o(first).y)
                for (p in l.points.drop(1)) lineTo(o(p).x, o(p).y)
            }
            // tinted inside, then outlined
            drawPath(path, rgb(l.colour).copy(alpha = g.outlineTint))
            drawPath(path, rgb(l.colour), style = Stroke(l.width * u))
        }
        val plain = rgb(g.colour)
        val chosen = rgb(g.selectedColour)
        for (k in g.bones) {
            val first = k.points.firstOrNull() ?: continue
            val path = Path().apply {
                moveTo(o(first).x, o(first).y)
                for (p in k.points.drop(1)) lineTo(o(p).x, o(p).y)
                close()
            }
            drawPath(path, if (k.selected) chosen else plain, style = Stroke(g.lineWidth * u))
        }
        for (l in g.limits) drawLine(chosen, Offset(l.x0 * u, l.y0 * u), Offset(l.x1 * u, l.y1 * u), g.lineWidth * u)
        for (p in g.spots) drawCircle(chosen, g.spot / 2f * u, o(p))
    }
}

/**
 * The left bar while a rig is selected ([bar], from the core): back (dimmer than the tools), the
 * transform tool, add and transform.
 */
@Composable
fun BoneToolBar(s: Session, vm: CanvasViewModel, bar: BoneBar, onBack: () -> Unit) {
    val z = Look.sizes
    val t = Look.theme
    At(0f, z.topBar, z.button, z.button) {
        val source = remember { MutableInteractionSource() }
        Canvas(Modifier.fillMaxSize().clickable(interactionSource = source, indication = null) {
            s.boneBack()
            onBack()
            vm.changed()
        }) { drawIcon(Icon.TOOL_BACK, rgb(t.toolBack)) }
    }
    At(0f, z.topBar + z.button, z.button, z.button) {
        IconButton(Icon.POINTER, on = bar.pointer, modifier = Modifier.fillMaxSize()) {
            s.tapTool(Tool.POINTER)
            vm.changed()
        }
    }
    At(0f, z.topBar + 2 * z.button, z.button, z.button) {
        IconButton(Icon.ADD_BONE, on = bar.add, modifier = Modifier.fillMaxSize()) {
            s.pickBoneMode(BoneMode.ADD)
            vm.changed()
        }
    }
    At(0f, z.topBar + 3 * z.button, z.button, z.button) {
        IconButton(Icon.TRANSFORM_BONE, on = bar.transform, modifier = Modifier.fillMaxSize()) {
            s.pickBoneMode(BoneMode.TRANSFORM)
            vm.changed()
        }
    }
}
