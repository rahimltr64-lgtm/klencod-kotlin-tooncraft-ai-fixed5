package io.github.artcraftandroid.tooncraft.ui

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.GizmoPoint
import io.github.artcraftandroid.tooncraft.core.Icon
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.pathModeIcon
import io.github.artcraftandroid.tooncraft.core.pathModeLabel
import io.github.artcraftandroid.tooncraft.core.pathModeLooks
import io.github.artcraftandroid.tooncraft.core.pathModes
import io.github.artcraftandroid.tooncraft.core.pathOptionPlaces
import io.github.artcraftandroid.tooncraft.core.shapePopoverLooks
import io.github.artcraftandroid.tooncraft.core.ToolPopover
import io.github.artcraftandroid.tooncraft.core.toolPopoverPlace
import io.github.artcraftandroid.tooncraft.core.shapePresetPicture
import io.github.artcraftandroid.tooncraft.core.shapePresets
import io.github.artcraftandroid.tooncraft.core.transformLooks
import java.nio.ByteBuffer

private val shapes = shapePopoverLooks()
private val gizmoLooks = transformLooks()
private val modeLooks = pathModeLooks()

/** The path tool's options in the top bar: Snapping (lit while on) and the mode, whose list [onModes] opens under it. */
@Composable
fun PathOptions(s: Session, vm: CanvasViewModel, w: Float, onModes: (Float, Float) -> Unit) {
    val o = remember(vm.version) { s.pathOptions() }
    val places = remember(w) { pathOptionPlaces(w) }
    val top = (Look.sizes.topBar - gizmoLooks.optionHeight) / 2f
    @Composable
    fun Option(i: Int, icon: Icon, on: Boolean, onTap: () -> Unit) {
        At(places[i].left, top, places[i].width, gizmoLooks.optionHeight) {
            Box(
                Modifier.fillMaxSize()
                    .background(if (on) rgb(Look.theme.accent2) else Color.Transparent, RoundedCornerShape(gizmoLooks.optionRadius.dp))
                    .clickable(onClick = onTap),
                contentAlignment = Alignment.Center,
            ) {
                Canvas(Modifier.requiredSize(50.dp)) {
                    drawIcon(icon, rgb(Look.theme.foreground), if (on) rgb(Look.theme.accent2) else rgb(Look.theme.background2))
                }
            }
        }
    }
    Option(0, Icon.MAGNET, o.snapping) {
        s.setPathSnapping(!o.snapping)
        vm.changed()
    }
    Option(1, pathModeIcon(o.mode), false) { onModes(places[1].left + places[1].width / 2f, top + gizmoLooks.optionHeight) }
}

/** The path tool's modes under their button, the current one ticked. */
@Composable
fun PathModeList(s: Session, vm: CanvasViewModel, screenW: Float, anchorX: Float, anchorY: Float, onClose: () -> Unit) {
    val modes = remember { pathModes() }
    val current = remember(vm.version) { s.pathOptions().mode }
    val items = modes.map { OptionItem(pathModeIcon(it), pathModeLabel(it), true, it == current) }
    OptionList(modeLooks.title, items, screenW, anchorX, anchorY, onPick = { i ->
        s.setPathMode(modes[i])
        vm.changed()
    }, onClose = onClose, w = modeLooks.width, row = modeLooks.row)
}

/**
 * The selected path layer's points over the canvas: snapping's guides, the selected point's handles (lines to their
 * knobs), then the points at their sizes, the dimmed ones first (the path tool's; the selection tool's and the
 * transform tool's, shown only). Read again whenever the session changes or a pointer moves on the canvas.
 */
@Composable
fun PathGizmoOverlay(s: Session, vm: CanvasViewModel) {
    val g = remember(vm.version, vm.moves) { s.pathGizmo() } ?: return
    val l = gizmoLooks
    Canvas(Modifier.fillMaxSize()) {
        val u = density
        fun o(p: GizmoPoint) = Offset(p.x * u, p.y * u)
        for (gl in g.guides) drawLine(rgb(l.guideColour), Offset(gl.x0 * u, gl.y0 * u), Offset(gl.x1 * u, gl.y1 * u), l.guideWidth * u)
        g.selected?.let { sel -> for (k in g.knobs) drawLine(rgb(l.pathKnobLine), o(sel), o(k), l.pathKnobLineWidth * u) }
        for (k in g.knobs) {
            val side = l.pathKnob * u
            val halo = side + 3f * u
            val r = l.pathKnobRadius * u
            drawRoundRect(rgb(l.pathKnobHalo), o(k) - Offset(halo / 2f, halo / 2f), Size(halo, halo), CornerRadius(r + 1.5f * u))
            drawRoundRect(rgb(l.pathKeyFill), o(k) - Offset(side / 2f, side / 2f), Size(side, side), CornerRadius(r))
            drawRoundRect(
                rgb(l.pathKeyEdge), o(k) - Offset(side / 2f - 0.5f * u, side / 2f - 0.5f * u),
                Size(side - u, side - u), CornerRadius(r), style = Stroke(1f * u),
            )
        }
        for (full in listOf(false, true)) {
            val alpha = if (full) 1f else l.pathKeyDimmed
            g.points.forEachIndexed { i, p ->
                if (g.full.getOrNull(i) != full) return@forEachIndexed
                val size = g.sizes.getOrNull(i) ?: 1f
                val r = l.handle / 2f * u * size
                drawCircle(rgb(l.handleOuter).copy(alpha = alpha), r, o(p))
                drawCircle(rgb(l.handleRing).copy(alpha = alpha), r - l.handleRingWidth * u * size, o(p))
                drawCircle(rgb(l.handleMiddle).copy(alpha = alpha), l.handleMiddleSide / 2f * u * size, o(p))
            }
        }
    }
}

/** The presets' pictures as bitmaps, [side] pixels square. */
private fun presetBitmaps(side: Int): List<ImageBitmap> = shapePresets().map { p ->
    val t = shapePresetPicture(p, side.toUInt())
    val bitmap = Bitmap.createBitmap(t.width.toInt(), t.height.toInt(), Bitmap.Config.ARGB_8888)
    bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(t.pixels))
    bitmap.asImageBitmap()
}

/**
 * Add Shape's popover beside the tool bar, its middle level with the path tool at [anchorY] (kept on the screen),
 * its arrow toward the tool: the title, then the presets two to a row; a tap puts one in and closes it.
 */
@Composable
fun AddShapePopover(s: Session, vm: CanvasViewModel, w: Float, h: Float, anchorY: Float, onClose: () -> Unit) {
    val t = Look.theme
    // beside the tool bar, on its left when it is at the screen's right (left-handed)
    val place = remember(vm.version, w) { toolPopoverPlace(ToolPopover.ADD_SHAPE, w, s.appearance().leftHanded) }
    val tipX = place.tipX
    val left = place.left
    val top = (anchorY - shapes.height / 2f).coerceIn(10f, maxOf(10f, h - shapes.height - 10f))
    val side = with(LocalDensity.current) { shapes.icon.dp.toPx() }.toInt().coerceAtLeast(1)
    val pictures = remember(side) { presetBitmaps(side) }
    val presets = remember { shapePresets() }
    Scrim(onClose)
    Box(Modifier.offset(left.dp, top.dp).size(shapes.width.dp, shapes.height.dp).popoverCard().blockTouches())
    // the arrow toward the tool
    val ay = anchorY.coerceIn(top + 26f, top + shapes.height - 26f)
    SideArrow(tipX, ay, shapes.arrowDepth, shapes.arrowHalf, place.arrowRight)
    Box(
        Modifier.offset((left + shapes.titleX).dp, (top + shapes.titleY).dp).size((shapes.width - shapes.titleX).dp, shapes.titleHeight.dp),
        contentAlignment = Alignment.CenterStart,
    ) { Label(shapes.title, shapes.titleSize, rgb(t.foreground), semibold = true) }
    val tint = ColorFilter.tint(rgb(t.foreground).copy(alpha = shapes.iconAlpha))
    val columns = shapes.columns.toInt().coerceAtLeast(1)
    presets.forEachIndexed { i, preset ->
        val x = left + (i % columns) * shapes.cell
        val y = top + shapes.gridTop + (i / columns) * shapes.cell
        At(x, y, shapes.cell, shapes.cell) {
            Box(
                Modifier.fillMaxSize().clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {
                    s.addShape(preset)
                    vm.changed()
                    onClose()
                },
                contentAlignment = Alignment.Center,
            ) {
                pictures.getOrNull(i)?.let { Image(it, contentDescription = null, modifier = Modifier.size(shapes.icon.dp), colorFilter = tint) }
            }
        }
    }
}
