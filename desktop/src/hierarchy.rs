//! The Transform Hierarchy popover in egui (from the timeline's hierarchy button, or a transform
//! row's cell menu) and a transform row's cell. The popover lists every row not in the scene's
//! transform hierarchy beside the hierarchy's tree; a row held a moment lifts and can be dragged
//! from one list to the other or within the tree. What the lists hold, where a row lands and what
//! landing does are the core's.

use egui::emath::TSTransform;
use egui::{Align2, CornerRadius, FontId, LayerId, Order, Painter, Pos2, Rect, Ui, pos2, vec2};
use tooncraft_core::{HierarchyDrop, HierarchyRow, HierarchySizes, Session, chrome, hierarchy_hint, hierarchy_sizes};

use crate::icons::{self, Icon};
use crate::ui::{c, theme};

/// The popover's own state: where the hierarchy button's top middle is (the popover points at
/// it), how far each list is scrolled (the first list, then the tree), and a press on a row.
#[derive(Default)]
pub struct HierarchyUi {
    pub button: Pos2,
    scroll: [f32; 2],
    press: Option<Press>,
}

/// A press on a row: the row, its list (0 the first, 1 the tree), where and when it began, and
/// what it has become.
struct Press {
    id: u64,
    list: usize,
    start: Pos2,
    since: f64,
    phase: Phase,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// Down, not yet held long enough to lift.
    Holding,
    /// Moved before the lift: its list follows the pointer from the scroll it had.
    Scrolling { from: f32 },
    /// Lifted at time `at`, the pointer then at `from`.
    Lifted { at: f64, from: Pos2 },
    /// The row follows the pointer.
    Dragging,
}

/// The popover above `anchor` (the hierarchy button's top middle): the title, the two lists'
/// labels, the first list and the tree on its own ground (when empty its icon and hint), and the
/// row being dragged. Returns the card.
pub fn popover(ui: &mut Ui, session: &Session, st: &mut HierarchyUi, anchor: Pos2) -> Rect {
    let z = hierarchy_sizes();
    let lists = session.hierarchy_lists();
    let size = vec2(z.width, z.height);
    crate::popovers::card_above(ui, "hierarchy popover", anchor, size, |ui, r| {
        let p = ui.painter().clone();
        let at = |x: f32, y: f32| r.min + vec2(x, y);
        let fg = c(theme().foreground);
        // each line of text centred in its height
        let title = crate::ui::semibold(z.title_size);
        let title_at = at(z.title_left, z.title_top + z.title_height / 2.0);
        p.text(title_at, Align2::LEFT_CENTER, "Transform Hierarchy", title, fg);
        let label = FontId::proportional(z.label_size);
        let grey = fg.gamma_multiply(z.label_alpha);
        let labels = z.labels_top + z.label_height / 2.0;
        p.text(at(z.title_left, labels), Align2::LEFT_CENTER, "All Layers", label.clone(), grey);
        p.text(at(z.tree_label_left, labels), Align2::LEFT_CENTER, "Hierarchy", label, grey);
        let areas = [
            Rect::from_min_max(at(0.0, z.lists_top), at(z.all_width, z.height)),
            Rect::from_min_max(at(z.all_width, z.lists_top), r.max),
        ];
        // the tree's ground, its bottom right corner the card's
        let corner = CornerRadius { nw: 0, ne: 0, sw: 0, se: z.tree_corner as u8 };
        p.rect_filled(areas[1], corner, c(theme().background2));
        let rows = [lists.all.as_slice(), lists.tree.as_slice()];
        input(ui, session, st, &z, areas, rows);

        let now = ui.input(|i| i.time);
        let press = st.press.as_ref().map(|q| (q.id, q.list, q.phase));
        let dragging = press.filter(|q| q.2 == Phase::Dragging);
        for (k, area) in areas.iter().enumerate() {
            let clip = p.with_clip_rect(area.intersect(p.clip_rect()));
            let list = rows.get(k).copied().unwrap_or_default();
            // a row dragged out of the tree takes what is under it along, out of sight
            let mut riding: Option<u32> = None;
            for (i, row) in list.iter().enumerate() {
                if let Some(depth) = riding {
                    if row.depth > depth {
                        continue;
                    }
                    riding = None;
                }
                let place = row_rect(*area, i, z.row, st.scroll.get(k).copied().unwrap_or(0.0));
                match press.filter(|q| q.0 == row.id && q.1 == k) {
                    // its place stays empty while it follows the pointer
                    Some((.., Phase::Dragging)) => {
                        riding = Some(row.depth);
                        continue;
                    }
                    // lifted: grown in its place, over the rest
                    Some((.., Phase::Lifted { at, .. })) => {
                        let t = ((now - at) / f64::from(z.lift_seconds.max(1e-3))).clamp(0.0, 1.0) as f32;
                        let scale = 1.0 + (z.lift_scale - 1.0) * t * t * (3.0 - 2.0 * t);
                        let layer = LayerId::new(Order::Tooltip, ui.scope_id().with("hierarchy lifted row"));
                        let centre = place.center().to_vec2();
                        ui.ctx().set_transform_layer(layer, TSTransform::new(centre * (1.0 - scale), scale));
                        draw_row(&ui.ctx().layer_painter(layer), place, row, k == 1, &z);
                    }
                    _ if place.intersects(*area) => draw_row(&clip, place, row, k == 1, &z),
                    _ => {}
                }
            }
        }
        // the empty tree: its icon over its hint, in the middle of its ground
        if lists.tree.is_empty() {
            let mid = areas[1].center();
            let tint = fg.gamma_multiply(z.hint_alpha);
            let icon = Rect::from_center_size(mid - vec2(0.0, z.empty_icon_rise), vec2(z.empty_icon, z.empty_icon));
            icons::draw_on(&p, icon, Icon::Hierarchy, tint, c(theme().background2));
            let hint = p.layout(hierarchy_hint(), FontId::proportional(z.hint_size), tint, z.hint_width);
            let top = mid.y - hint.size().y / 2.0;
            p.galley(pos2(mid.x - z.hint_width / 2.0, top), hint, tint);
        }
        // the dragged row, its own size, its middle under the pointer, over everything
        if let Some((id, k, _)) = dragging
            && let Some(row) = rows.get(k).and_then(|l| l.iter().find(|r| r.id == id))
            && let Some(pointer) = ui.input(|i| i.pointer.interact_pos())
            && let Some(area) = areas.get(k)
        {
            let place = Rect::from_center_size(pointer, vec2(area.width(), z.row));
            let layer = LayerId::new(Order::Tooltip, ui.scope_id().with("hierarchy dragged row"));
            draw_row(&ui.ctx().layer_painter(layer), place, row, k == 1, &z);
        }
    })
}

/// Row `i`'s place in list `area` scrolled by `scroll`, rows `height` tall.
fn row_rect(area: Rect, i: usize, height: f32, scroll: f32) -> Rect {
    Rect::from_min_size(pos2(area.left(), area.top() + i as f32 * height - scroll), vec2(area.width(), height))
}

/// The lists' presses: the wheel scrolls the list under the pointer; a press on a row held
/// [`HierarchySizes::hold`] lifts it, moved first it scrolls its list; a lifted row moved follows
/// the pointer, and let go over the tree it lands where the core says, over the first list (from
/// the tree) it leaves the hierarchy, anywhere else nothing happens.
fn input(
    ui: &Ui,
    session: &Session,
    st: &mut HierarchyUi,
    z: &HierarchySizes,
    areas: [Rect; 2],
    rows: [&[HierarchyRow]; 2],
) {
    let (pressed, down, at, now, wheel) = ui.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.interact_pos(),
            i.time,
            i.smooth_scroll_delta.y,
        )
    });
    let HierarchyUi { scroll, press, .. } = st;
    for (k, (area, list)) in areas.iter().zip(rows).enumerate() {
        let Some(s) = scroll.get_mut(k) else { continue };
        if press.is_none() && ui.rect_contains_pointer(*area) {
            *s -= wheel;
        }
        let most = (list.len() as f32 * z.row - area.height()).max(0.0);
        *s = if s.is_finite() { s.clamp(0.0, most) } else { 0.0 };
    }
    if pressed
        && press.is_none()
        && let Some(p) = at
    {
        for (k, (area, list)) in areas.iter().zip(rows).enumerate() {
            if !area.contains(p) || !ui.rect_contains_pointer(*area) {
                continue;
            }
            let i = (p.y - area.top() + scroll.get(k).copied().unwrap_or(0.0)) / z.row;
            if let Some(row) = list.get(i.max(0.0) as usize).filter(|_| i >= 0.0) {
                *press = Some(Press { id: row.id, list: k, start: p, since: now, phase: Phase::Holding });
            }
        }
    }
    let Some(q) = press.as_mut() else { return };
    ui.ctx().request_repaint();
    let p = at.unwrap_or(q.start);
    match q.phase {
        Phase::Holding if (p - q.start).length() > z.hold_slop => {
            q.phase = Phase::Scrolling { from: scroll.get(q.list).copied().unwrap_or(0.0) };
        }
        Phase::Holding if now - q.since >= f64::from(z.hold) => q.phase = Phase::Lifted { at: now, from: p },
        Phase::Scrolling { from } => {
            if let Some(s) = scroll.get_mut(q.list) {
                *s = from - (p.y - q.start.y);
            }
        }
        Phase::Lifted { from, .. } if (p - from).length() > z.drag_start => q.phase = Phase::Dragging,
        _ => {}
    }
    if down {
        return;
    }
    if q.phase == Phase::Dragging {
        let [all, tree] = areas;
        if tree.contains(p) {
            let y = p.y - tree.top() + scroll.get(1).copied().unwrap_or(0.0);
            session.hierarchy_drop(q.id, session.hierarchy_drop_at(y));
        } else if all.contains(p) && q.list == 1 {
            session.hierarchy_drop(q.id, HierarchyDrop::Remove);
        }
    }
    *press = None;
}

/// A row of either list in `rect`: its ground from its indent (in the tree, the tree's row ground
/// round it), the tree's arrow, and its name.
fn draw_row(p: &Painter, rect: Rect, r: &HierarchyRow, tree: bool, z: &HierarchySizes) {
    let t = theme();
    if tree {
        p.rect_filled(rect, 0, c(t.hierarchy_tree_ground));
    }
    let ground = rect.with_min_x(rect.left() + r.indent);
    p.rect_filled(ground, z.row_radius, c(t.hierarchy_row));
    let ink = c(t.foreground);
    let x = if tree {
        let middle = pos2(ground.left() + z.arrow_x, rect.center().y - z.arrow_rise);
        let arrow = Rect::from_center_size(middle, vec2(z.arrow_box, z.arrow_box));
        icons::draw_on(p, arrow, Icon::HierarchyArrow, ink, c(t.hierarchy_row));
        ground.left() + z.tree_name_x
    } else {
        ground.left() + z.name_inset
    };
    let name = p.with_clip_rect(ground.intersect(p.clip_rect()));
    name.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, &r.name, FontId::proportional(z.name_size), ink);
}

/// A transform row's one cell from `x0` to `x1` at the row whose top is `y`: the patterned cells'
/// ground, and on it our tree glyph once a tile from the cell's left, at the pattern's alpha.
pub fn transform_cell(p: &Painter, x0: f32, x1: f32, y: f32) {
    let z = hierarchy_sizes();
    let span = Rect::from_min_max(pos2(x0, y), pos2(x1, y + chrome::TIMELINE_ROW - 1.0));
    let ground = c(theme().camera_cell);
    p.rect_filled(span, chrome::CELL_RADIUS, ground);
    let shown = span.intersect(p.clip_rect());
    if z.pattern_width <= 0.0 || !shown.is_positive() {
        return;
    }
    let cell = p.with_clip_rect(shown);
    let glyph = c(theme().foreground).gamma_multiply(z.pattern_alpha);
    let first = ((shown.left() - x0) / z.pattern_width).floor().max(0.0) as u32;
    let last = ((shown.right() - x0) / z.pattern_width).ceil().max(0.0) as u32;
    for k in first..last {
        let tile =
            Rect::from_min_size(pos2(x0 + k as f32 * z.pattern_width, y), vec2(z.pattern_width, z.pattern_height));
        let box_side = chrome::CAMERA_GLYPH_BOX;
        icons::draw_on(
            &cell,
            Rect::from_center_size(tile.center(), vec2(box_side, box_side)),
            Icon::Hierarchy,
            glyph,
            ground,
        );
    }
}
