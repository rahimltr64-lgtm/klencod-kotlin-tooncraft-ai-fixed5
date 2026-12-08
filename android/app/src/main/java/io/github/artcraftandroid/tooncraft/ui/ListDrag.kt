package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.unit.dp
import io.github.artcraftandroid.tooncraft.core.LayerList
import io.github.artcraftandroid.tooncraft.core.ListDragView
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.SwipeButton
import io.github.artcraftandroid.tooncraft.core.SwipeView
import io.github.artcraftandroid.tooncraft.core.listLooks

/** The clock the core is given for presses and frames: the system's monotonic time, in seconds (the display's frames run on it too). */
fun nowSeconds(): Double = System.nanoTime() / 1e9

/**
 * A press, hold and drag on a list of rows that can be moved ([list]): the core's view of it, and
 * [clock], kept running on the display's frames while one shows. Where rows show and what a drop
 * does are the core's.
 */
class ListDragState(private val s: Session, val list: LayerList) {
    var clock by mutableDoubleStateOf(nowSeconds())

    /** What the list shows now, while one of its rows is pressed or dragged. */
    fun view(): ListDragView? = s.listDrag(clock)?.takeIf { it.list == list }

    /** Row [index]'s top from the list's top: where the drag puts it, else [natural]. */
    fun top(view: ListDragView?, index: Int, natural: Float): Float = view?.tops?.getOrNull(index) ?: natural

    /** The rows of this list with their actions out (swiped left), or going back (the timeline's can show theirs together). */
    fun swipes(): List<SwipeView> = s.swipeViews(clock).filter { it.list == list }

    /** How far row [index] shows to the right (left below 0) and the actions it uncovers: swiped while pressed, or with its actions out. */
    fun shift(view: ListDragView?, swipes: List<SwipeView>, index: Int): Pair<Float, List<SwipeButton>> {
        val held = view?.takeIf { it.index.toInt() == index && it.swipe != 0f }
        if (held != null) return held.swipe to held.actions
        val out = swipes.firstOrNull { it.index.toInt() == index } ?: return 0f to emptyList()
        return out.offset to out.buttons
    }
}

@Composable
fun rememberListDrag(s: Session, list: LayerList): ListDragState {
    val state = remember(s, list) { ListDragState(s, list) }
    val showing = state.view() != null || state.swipes().any { it.animating }
    LaunchedEffect(showing) {
        while (showing) {
            withFrameNanos { state.clock = it / 1e9 }
            if (s.listDrag(state.clock) == null && s.swipeViews(state.clock).none { it.animating }) break
        }
    }
    return state
}

/**
 * Hands a list's presses to the core: a press on the row [pick] finds (at a point from the list's
 * top left, in units; none for no row) starts a hold, then the moves and the let-go follow; [onTap]
 * gets the row a tap landed on. The list is [width] wide and [visible] tall on the screen, scrolled
 * [scrolled] units down; a press the core leaves to the list (moved off up or down before the
 * lift) scrolls it by [onScroll] (units, positive up).
 */
suspend fun PointerInputScope.listGestures(
    s: Session,
    drag: ListDragState,
    width: Float,
    visible: () -> Float,
    pick: (Float, Float) -> Int?,
    onChange: () -> Unit,
    scrolled: () -> Float = { 0f },
    onScroll: ((Float) -> Unit)? = null,
    onTap: (Int) -> Unit,
) {
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        val u = density
        val x = down.position.x / u
        val y = down.position.y / u + scrolled()
        val index = pick(x, y) ?: return@awaitEachGesture
        if (!s.listPress(drag.list, index.toUInt(), x, y, width, visible(), nowSeconds())) {
            // a row's actions were out: the press ran the one it landed on, or sent the row back
            drag.clock = nowSeconds()
            onChange()
            return@awaitEachGesture
        }
        down.consume()
        drag.clock = nowSeconds()
        var ended = false
        try {
            while (true) {
                val event = awaitPointerEvent()
                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                change.consume()
                if (onScroll != null && s.listScrolling()) {
                    onScroll(-(change.position.y - change.previousPosition.y) / u)
                }
                s.listMove(change.position.x / u, change.position.y / u + scrolled(), nowSeconds())
                drag.clock = nowSeconds()
                if (!change.pressed) {
                    ended = true
                    val tap = s.listRelease(nowSeconds())
                    drag.clock = nowSeconds()
                    onChange()
                    if (tap) onTap(index)
                    break
                }
            }
        } finally {
            // the system took the press away
            if (!ended) {
                s.listCancel(nowSeconds())
                drag.clock = nowSeconds()
                onChange()
            }
        }
    }
}

private val looks = listLooks()

/** The strip a swiped row uncovers: at [x], [y], as wide as the row moved ([w]), [h] tall. */
@Composable
fun SwipeStrip(x: Float, y: Float, w: Float, h: Float) {
    Box(Modifier.offset(x.dp, y.dp).size(w.dp, h.dp).background(rgb(Look.theme.background3)))
}

/**
 * The actions a row at [x], [y] ([w] × [h]) swiped [offset] to the left (below 0) uncovers: laid left
 * to right across the strip from its right edge back, each as wide as the strip shared out, white
 * titles on their colours.
 */
@Composable
fun ActionStrip(x: Float, y: Float, w: Float, h: Float, offset: Float, buttons: List<SwipeButton>) {
    if (offset >= 0f || buttons.isEmpty()) return
    val each = -offset / buttons.size
    buttons.forEachIndexed { k, b ->
        Box(
            Modifier.offset((x + w + offset + k * each).dp, y.dp).size(each.dp, h.dp).background(rgb(b.colour).copy(alpha = b.alpha)),
            contentAlignment = Alignment.Center,
        ) { if (each > 8f) Label(b.title, looks.swipeTitle, Color.White, semibold = true) }
    }
}

/** The count of rows dragged together on their picture's top right corner ([x], [y]); none for one. */
@Composable
fun CountBadge(x: Float, y: Float, count: UInt) {
    if (count < 2u) return
    val d = looks.countBadge
    Box(
        Modifier.offset((x - d / 2f).dp, (y - d / 2f).dp).size(d.dp, d.dp).background(rgb(looks.countFill), CircleShape),
        contentAlignment = Alignment.Center,
    ) { Label(count.toString(), looks.countText, Color.White) }
}

/** A row drawn at [x], [y] ([w] × [h]), grown by [scale] about its middle and shown at [alpha]: the lifted row and the dragged picture. */
@Composable
fun MovedRow(x: Float, y: Float, w: Float, h: Float, scale: Float, alpha: Float, content: @Composable () -> Unit) {
    Box(
        Modifier.offset(x.dp, y.dp).size(w.dp, h.dp).graphicsLayer {
            scaleX = scale
            scaleY = scale
            this.alpha = alpha
        },
    ) { content() }
}
