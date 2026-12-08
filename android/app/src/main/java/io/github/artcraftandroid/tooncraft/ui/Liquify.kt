package io.github.artcraftandroid.tooncraft.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.unit.dp
import io.github.artcraftandroid.tooncraft.canvas.CanvasViewModel
import io.github.artcraftandroid.tooncraft.core.EffectControl
import io.github.artcraftandroid.tooncraft.core.Icon
import io.github.artcraftandroid.tooncraft.core.Session
import io.github.artcraftandroid.tooncraft.core.brushSizes
import io.github.artcraftandroid.tooncraft.core.ToolPopover
import io.github.artcraftandroid.tooncraft.core.toolPopoverPlace
import io.github.artcraftandroid.tooncraft.core.liquifyLooks
import io.github.artcraftandroid.tooncraft.core.liquifyOptionLeft
import io.github.artcraftandroid.tooncraft.core.liquifyPopoverHeight
import io.github.artcraftandroid.tooncraft.core.moreWidth
import io.github.artcraftandroid.tooncraft.core.barLooks

private val looks = liquifyLooks()
private val library = brushSizes()

/** The smudge tool's Liquify button before the Size slider, on a pixel layer (lit while on, labelled with the labels). */
@Composable
fun LiquifyButton(s: Session, vm: CanvasViewModel, w: Float, drop: Float, labels: Boolean, onToggled: () -> Unit) {
    val b = remember(vm.version) { s.liquifyButton() }
    if (!b.shown) return
    val t = Look.theme
    val z = Look.sizes
    val left = liquifyOptionLeft(w, w)
    val bw = moreWidth(w)
    // with its label the button grows to hold it: 60 tall, down to just under the label
    val height = if (labels) 60f else 40f
    val top = if (labels) z.labelsTextY + 12.5f - 60f else (z.topBar - height) / 2f
    At(left, top, bw, height) {
        Box(
            Modifier.fillMaxSize()
                .background(if (b.on) rgb(t.accent2) else rgb(t.background2), RoundedCornerShape(8.dp))
                .clickable {
                    s.toggleLiquify()
                    onToggled()
                    vm.changed()
                },
            contentAlignment = Alignment.TopCenter,
        ) {
            Canvas(Modifier.offset(0.dp, (drop + (z.topBar - 50f) / 2f - top).dp).requiredSize(50.dp)) {
                drawIcon(Icon.LIQUIFY, rgb(t.foreground), if (b.on) rgb(t.accent2) else rgb(t.background2))
            }
        }
    }
    if (labels) {
        val bl = barLooks(w)
        At(left, z.labelsTextY - 12f, bw, 24f) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Label("Liquify", bl.labelSize, rgb(t.foreground), semibold = bl.labelSemibold) }
        }
    }
}

/**
 * Liquify's popover beside the tool bar, its arrow toward the smudge tool at [anchorY]: its bar with the title, then
 * the mode rows (the chosen one lit) and the Filter, Intensity and Reset rows on one ground, scrolled when it is
 * shorter than they are. The Filter row pushes its list in the popover (its bar going back to Liquify).
 */
@Composable
fun LiquifyPopover(s: Session, vm: CanvasViewModel, w: Float, h: Float, anchorY: Float, onClose: () -> Unit) {
    val t = Look.theme
    val z = Look.sizes
    val modes = remember(vm.version) { s.liquifyModes() }
    val card = remember(vm.version) { s.liquifyCard() }
    val height = liquifyPopoverHeight(h)
    // beside the tool bar, on its left when it is at the screen's right (left-handed)
    val side = remember(vm.version, w) { toolPopoverPlace(ToolPopover.LIQUIFY, w, s.appearance().leftHanded) }
    val tipX = side.tipX
    val left = side.left
    val lowest = z.topBar + library.libraryTopGap
    val highest = maxOf(h - library.libraryBottomGap - height, lowest)
    val top = (anchorY - height / 2f).coerceIn(lowest, highest)
    Scrim(onClose)
    Box(Modifier.offset(left.dp, top.dp).size(looks.width.dp, height.dp).popoverCard().blockTouches())
    // the arrow toward the tool
    val ay = anchorY.coerceIn(top + 26f, top + height - 26f)
    SideArrow(tipX, ay, library.libraryArrowDepth, library.libraryArrowHalf, side.arrowRight)
    // the Filter row's list pushed in the popover: back to Liquify on its bar, the list under it (it goes back when
    // the row no longer shows)
    var filtering by remember { mutableStateOf<Triple<Boolean, ULong, EffectControl>?>(null) }
    filtering?.let { key ->
        val (r, id, control) = key
        val picker = remember(vm.version, key) { s.choicePicker(r, id, control) }
        if (picker == null) {
            androidx.compose.runtime.SideEffect { filtering = null }
            return
        }
        val sizes = remember { brushSizes() }
        At(left, top, looks.width, looks.bar) {
            Row(
                Modifier.fillMaxSize().clickable { filtering = null },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Canvas(Modifier.padding(start = 1.dp).size(40.dp)) { drawIcon(Icon.BACK, rgb(t.secondaryLabel), rgb(t.background3)) }
                Label(looks.title, sizes.pickerBackSize, rgb(t.secondaryLabel))
            }
        }
        Box(Modifier.offset(left.dp, (top + looks.bar).dp).size(looks.width.dp, (height - looks.bar).dp).clipToBounds()) {
            PickerList(vm, picker, key, height - looks.bar) { s.chooseEffectOption(r, id, control, it) }
        }
        return
    }
    At(left + looks.titleX, top, looks.width - looks.titleX, looks.bar) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.CenterStart) { Label(looks.title, looks.titleSize, rgb(t.foreground), semibold = true) }
    }
    val inner = looks.width - 2 * looks.sectionInset
    val content = modes.size * looks.modeRow + card.rows.sumOf { it.height.toDouble() }.toFloat()
    val ground = rgb(t.foreground).copy(alpha = 0.05f)
    Box(
        Modifier.offset(left.dp, (top + looks.bar).dp).size(looks.width.dp, (height - looks.bar).dp)
            .clipToBounds().verticalScroll(rememberScrollState()),
    ) {
        Box(Modifier.size(looks.width.dp, content.dp)) {
            Box(Modifier.offset(looks.sectionInset.dp, 0.dp).size(inner.dp, content.dp).background(ground, RoundedCornerShape(10.dp)))
            modes.forEachIndexed { i, m ->
                val y = i * looks.modeRow
                val bx = looks.sectionInset + looks.modeInset
                val bw = inner - 2 * looks.modeInset
                val ink = (if (m.chosen) rgb(t.selectedForeground) else rgb(t.foreground)).copy(alpha = 0.9f)
                At(bx, y + 3f, bw, looks.modeRow - 6f) {
                    Box(
                        Modifier.fillMaxSize()
                            .background(if (m.chosen) rgb(t.accent2) else androidx.compose.ui.graphics.Color.Transparent, RoundedCornerShape(looks.modeRadius.dp))
                            .clickable {
                                s.setLiquifyMode(m.mode)
                                vm.changed()
                            },
                    ) {
                        Canvas(Modifier.offset(0.dp, ((looks.modeRow - 6f - looks.modeIcon) / 2f).dp).size(looks.modeIcon.dp)) {
                            drawIcon(m.icon, ink, if (m.chosen) rgb(t.accent2) else rgb(t.background3))
                        }
                        Box(Modifier.offset(looks.modeIcon.dp, 0.dp).size((bw - looks.modeIcon).dp, (looks.modeRow - 6f).dp), contentAlignment = Alignment.CenterStart) {
                            Label(m.label, looks.modeLabel, ink, semibold = true)
                        }
                    }
                }
            }
            var ry = modes.size * looks.modeRow
            card.rows.forEach { spec ->
                SettingRow(s, vm, looks.sectionInset, ry, inner, false, card.id, spec, { _, _ -> }, {}, {}) { r, id, c -> filtering = Triple(r, id, c) }
                ry += spec.height
            }
        }
    }
}
