package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.ColourFill
import io.github.artcraftandroid.tooncraft.core.ColourKind
import io.github.artcraftandroid.tooncraft.core.GradientStopView
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.gradientLooks
import io.github.artcraftandroid.tooncraft.core.gradientSliderPlace
import io.github.artcraftandroid.tooncraft.core.gradientStopX

private object GradientLook {
    val g = gradientLooks()
}

/** `hex` at [alpha]. */
private fun tint(hex: UInt, alpha: Float): Color = rgb(hex).copy(alpha = alpha.coerceIn(0f, 1f))

/** A stop's colour with its alpha. */
private fun stopColour(s: GradientStopView): Color = tint(s.colour, s.alpha)

/** [stops]' colours evenly spaced from [from] to [to] (one stop: its colour). */
private fun evenBrush(stops: List<GradientStopView>, from: Offset, to: Offset): Brush =
    if (stops.size > 1) Brush.linearGradient(stops.map(::stopColour), start = from, end = to)
    else androidx.compose.ui.graphics.SolidColor(stops.firstOrNull()?.let(::stopColour) ?: Color.Transparent)

/** A checker's two halves under a well of [radius] (pixels) round the scope's middle, so a see-through colour shows. */
fun DrawScope.checkerDisc(radius: Float) {
    drawCircle(Color.White, radius)
    drawArc(rgb(0xC8C8C8u), 45f, 180f, true, Offset(center.x - radius, center.y - radius), androidx.compose.ui.geometry.Size(2 * radius, 2 * radius))
}

/**
 * A well's disc of [radius] (pixels) round the scope's middle showing [stops]' colours evenly spaced along the 45° line
 * (top left to bottom right), over the checker when one is see-through ([checker]: always).
 */
fun DrawScope.gradientWell(stops: List<GradientStopView>, radius: Float, checker: Boolean = false) {
    if (checker || stops.any { it.alpha < 1f }) checkerDisc(radius)
    val c = center
    val reach = radius * 0.7071f
    drawCircle(evenBrush(stops, Offset(c.x - reach, c.y - reach), Offset(c.x + reach, c.y + reach)), radius, c)
}

/**
 * A palette's or the recent colours' cell at [topLeft], [size] big (pixels): [stops]' colours evenly spaced from its top
 * left corner to its bottom right, its corners rounded by [corners] (top left, top right, bottom right, bottom left).
 */
fun DrawScope.gradientCell(
    stops: List<GradientStopView>,
    topLeft: Offset,
    size: androidx.compose.ui.geometry.Size,
    corners: List<CornerRadius> = emptyList(),
) {
    val brush = evenBrush(stops, topLeft, Offset(topLeft.x + size.width, topLeft.y + size.height))
    val at = { k: Int -> corners.getOrElse(k) { CornerRadius.Zero } }
    val shape = androidx.compose.ui.geometry.RoundRect(androidx.compose.ui.geometry.Rect(topLeft, size), at(0), at(1), at(2), at(3))
    drawPath(androidx.compose.ui.graphics.Path().apply { addRoundRect(shape) }, brush)
}

/** The Solid, Linear and Radial buttons in their box (its top left at [left], [top]: the popover's top right, the floating panel's top middle), the kind shown ringed. */
@Composable
fun GradientKindButtons(s: Session, vm: CanvasViewModel, kind: ColourKind, left: Float, top: Float) {
    val g = GradientLook.g
    val fg = Look.theme.foreground
    listOf(ColourKind.SOLID, ColourKind.LINEAR, ColourKind.RADIAL).forEachIndexed { i, k ->
        At(left + i * g.kindPitch, top, g.kindButton, g.kindButton) {
            Canvas(Modifier.fillMaxSize().clickable {
                if (s.setColourKind(k)) vm.changed()
            }) {
                val r = size.minDimension / 2f
                when (k) {
                    ColourKind.SOLID -> drawCircle(tint(fg, 0.5f), r)
                    // top to bottom, from half the foreground to a tenth
                    ColourKind.LINEAR -> drawCircle(Brush.verticalGradient(listOf(tint(fg, 0.5f), tint(fg, 0.1f))), r)
                    // out from the middle toward a corner
                    ColourKind.RADIAL -> drawCircle(Brush.radialGradient(listOf(tint(fg, 0.5f), tint(fg, 0.1f)), center, r * 1.4142f), r)
                }
                if (k == kind) drawCircle(rgb(fg), r - density / 2f, style = Stroke(density))
            }
        }
    }
}

/**
 * The gradient slider at the content's top (its left at [x0], top at [y0], [width] wide): the
 * stops' colours along the track, a handle a stop (the selected one ringed); a tap on the track
 * puts a stop in, a middle stop drags, the selected middle stop tapped again offers Delete
 * ([onMenu], the handle's top in screen units).
 */
@Composable
fun GradientSlider(s: Session, vm: CanvasViewModel, fill: ColourFill, x0: Float, y0: Float, width: Float, onMenu: (UInt, Offset) -> Unit) {
    val g = GradientLook.g
    val shown by rememberUpdatedState(fill)
    At(x0, y0, width, g.sliderHeight) {
        Canvas(
            Modifier.fillMaxSize().pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown()
                    val u = density
                    val w = size.width / u
                    val stops = shown.stops
                    fun handleAt(x: Float): Int? = stops.indices
                        .filter { kotlin.math.abs(gradientStopX(w, stops[it].at) - x) <= g.handle / 2f + 4f }
                        .minByOrNull { kotlin.math.abs(gradientStopX(w, stops[it].at) - x) }
                    val on = handleAt(down.position.x / u)
                    var dragging: UInt? = on?.takeIf { it > 0 && it < stops.size - 1 }?.toUInt()
                    var moved = false
                    down.consume()
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        if (!change.pressed) {
                            if (!moved) {
                                if (on != null) {
                                    if (s.tapGradientStop(on.toUInt())) {
                                        onMenu(on.toUInt(), Offset(x0 + gradientStopX(w, stops[on].at), y0 + g.sliderHeight / 2f - g.handle / 2f))
                                    }
                                } else {
                                    s.addGradientStop(gradientSliderPlace(w, down.position.x / u))
                                }
                                vm.changed()
                            }
                            break
                        }
                        if ((change.position - down.position).getDistance() > 4f * u) moved = true
                        val d = dragging
                        if (moved && d != null) {
                            dragging = s.moveGradientStop(d, gradientSliderPlace(w, change.position.x / u))
                            vm.changed()
                        }
                        change.consume()
                    }
                }
            },
        ) {
            val u = density
            val track = g.track * u
            val ty = (size.height - track) / 2f
            val stops = fill.stops
            if (stops.any { it.alpha < 1f }) {
                // a checker under see-through stops
                val cell = track / 2f
                var x = 0f
                var col = 0
                while (x < size.width) {
                    for (row in 0..1) {
                        if ((col + row) % 2 == 0) {
                            drawRect(Color.White.copy(alpha = 0.2f), Offset(x, ty + row * cell), androidx.compose.ui.geometry.Size(cell.coerceAtMost(size.width - x), cell))
                        }
                    }
                    x += cell
                    col++
                }
            }
            if (stops.isNotEmpty()) {
                val pairs = stops.map { it.at.coerceIn(0f, 1f) to tint(it.colour, it.alpha) }.toTypedArray()
                val brush = if (pairs.size > 1) Brush.horizontalGradient(*pairs) else androidx.compose.ui.graphics.SolidColor(pairs[0].second)
                drawRoundRect(brush, Offset(0f, ty), androidx.compose.ui.geometry.Size(size.width, track), CornerRadius(track / 2f))
            }
            val w = size.width / u
            stops.forEachIndexed { i, st ->
                val c = Offset(gradientStopX(w, st.at) * u, size.height / 2f)
                drawCircle(tint(st.colour, st.alpha), g.handle / 2f * u, c)
                if (i.toUInt() == fill.selected) drawCircle(Color.White, g.handle / 2f * u - u, c, style = Stroke(2f * u))
            }
        }
    }
}

/** The canvas gizmo while the colour popover is open: the line and a handle a stop (no touches: the popover's ground passes them on). */
@Composable
fun GradientGizmoLayer(s: Session, vm: CanvasViewModel) {
    val gizmo = remember(vm.version) { s.gradientGizmo() } ?: return
    val g = GradientLook.g
    Canvas(Modifier.fillMaxSize()) {
        val u = density
        val grey = Color(g.gizmoGrey, g.gizmoGrey, g.gizmoGrey)
        val a = Offset(gizmo.x0 * u, gizmo.y0 * u)
        val b = Offset(gizmo.x1 * u, gizmo.y1 * u)
        drawLine(grey, a, b, g.gizmoLineUnder * u)
        drawLine(Color.White, a, b, g.gizmoLine * u)
        for (h in gizmo.handles) {
            val at = Offset(h.x * u, h.y * u)
            val outer = g.gizmoHandle / 2f * u * (if (h.selected) g.gizmoScaleSelected else g.gizmoScale)
            drawCircle(if (h.selected) Color.White else grey, outer, at)
            drawCircle(tint(h.colour, h.alpha), outer * g.gizmoInner, at)
        }
    }
}

/** The top of the gizmo's handle for stop [i] (where its Delete menu points), while it shows. */
fun gizmoHandleTop(s: Session, i: UInt): Offset? =
    s.gradientGizmo()?.handles?.getOrNull(i.toInt())?.let { Offset(it.x, it.y - GradientLook.g.gizmoHandle / 2f) }

/**
 * The colour popover's ground: a press on the gradient gizmo goes to it (a drag moves it; let go,
 * a stop whose Delete is due comes to [onMenu] with its handle's top), any other tap closes the
 * popover ([onClose]).
 */
fun Modifier.colourGround(s: Session, vm: CanvasViewModel, onMenu: (UInt, Offset) -> Unit, onClose: () -> Unit): Modifier = pointerInput(Unit) {
    awaitEachGesture {
        val down = awaitFirstDown()
        val u = density
        val gizmo = s.gradientPress(down.position.x / u, down.position.y / u)
        down.consume()
        while (true) {
            val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id }
            if (change == null) {
                if (gizmo) s.gradientCancel()
                vm.changed()
                break
            }
            if (!change.pressed) {
                if (gizmo) {
                    val stop = s.gradientRelease()
                    if (stop != null) gizmoHandleTop(s, stop)?.let { onMenu(stop, it) }
                    vm.changed()
                } else {
                    onClose()
                }
                break
            }
            if (gizmo) {
                s.gradientMove(change.position.x / u, change.position.y / u)
                vm.changed()
            }
            change.consume()
        }
    }
}
