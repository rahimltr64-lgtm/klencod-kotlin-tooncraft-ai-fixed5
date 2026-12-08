//! The path tool in egui: its top bar options (Snapping, the Path Mode with its list), its points
//! over the selected path layer, and Add Shape's popover beside the tool bar, its arrow toward the
//! tool. What it shows and does is the core's.

use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use tooncraft_core::icons::Icon;
use tooncraft_core::{Session, chrome, shape_popover_looks, shape_preset_picture, shape_presets, transform_looks};

use crate::icons;
use crate::ui::{Popover, UiState, c, semibold, theme};

/// The options in the top bar: Snapping (lit while on) and the mode (its list opens under it).
pub fn options(ui: &mut Ui, session: &Session, state: &mut UiState, bar: Rect) {
    let o = session.path_options();
    let l = transform_looks();
    // narrow or wide (each option's own width)
    let places = chrome::path_option_places(bar.right());
    let rect = |i: usize| {
        let (x, w) = places.get(i).map_or((bar.left(), l.option_width), |p| (p.left, p.width));
        Rect::from_min_size(pos2(x, bar.center().y - l.option_height / 2.0), vec2(w, l.option_height))
    };
    let icon = |ui: &mut Ui, r: Rect, which: Icon, on: bool, id: &str| {
        let response = ui.interact(r, ui.scope_id().with(id), Sense::click());
        if on {
            ui.painter().rect_filled(r, l.option_radius, c(theme().accent2));
        }
        icons::draw(ui.painter(), Rect::from_center_size(r.center(), vec2(50.0, 50.0)), which, c(theme().foreground));
        response.clicked()
    };
    if icon(ui, rect(0), Icon::Magnet, o.snapping, "path snapping") {
        session.set_path_snapping(!o.snapping);
    }
    let mode = rect(1);
    let open = state.popover == Some(Popover::PathMode);
    if icon(ui, mode, tooncraft_core::path_mode_icon(o.mode), open, "path mode") {
        state.popover = if open { None } else { Some(Popover::PathMode) };
        state.popover_anchor = pos2(mode.center().x, mode.bottom());
    }
}

/// The modes under their button, the current one ticked. Returns its card and whether one was
/// picked.
pub fn mode_list(ui: &mut Ui, session: &Session, anchor: Pos2) -> (Rect, bool) {
    let modes = tooncraft_core::path_modes();
    let current = session.path_options().mode;
    let looks = tooncraft_core::path_mode_looks();
    let items: Vec<_> = modes
        .iter()
        .map(|m| (tooncraft_core::path_mode_icon(*m), tooncraft_core::path_mode_label(*m), true, *m == current))
        .collect();
    let (r, picked) = crate::transform::option_list_sized(ui, &looks.title, &items, anchor, looks.width, looks.row);
    if let Some(m) = picked.and_then(|i| modes.get(i)) {
        session.set_path_mode(*m);
    }
    (r, picked.is_some())
}

/// The selected path layer's points over the canvas (`canvas`: the part of the screen it shows
/// in): snapping's guides, the selected point's handles (lines to their knobs), then the points
/// at their sizes, the dimmed ones first (the path tool's; the selection tool's and the
/// transform tool's, shown only).
pub fn gizmo(ui: &Ui, session: &Session, canvas: Rect) {
    let Some(g) = session.path_gizmo() else { return };
    let l = transform_looks();
    let p = ui.painter().with_clip_rect(canvas);
    let at = |q: tooncraft_core::GizmoPoint| pos2(q.x, q.y);
    for gl in &g.guides {
        p.line_segment([pos2(gl.x0, gl.y0), pos2(gl.x1, gl.y1)], Stroke::new(l.guide_width, c(l.guide_colour)));
    }
    if let Some(s) = g.selected {
        for k in &g.knobs {
            p.line_segment([at(s), at(*k)], Stroke::new(l.path_knob_line_width, c(l.path_knob_line)));
        }
    }
    for k in &g.knobs {
        let r = Rect::from_center_size(at(*k), vec2(l.path_knob, l.path_knob));
        p.rect_filled(r.expand(1.5), l.path_knob_radius + 1.5, c(l.path_knob_halo));
        p.rect(r, l.path_knob_radius, c(l.path_key_fill), Stroke::new(1.0, c(l.path_key_edge)), StrokeKind::Inside);
    }
    for full in [false, true] {
        let alpha = if full { 1.0 } else { l.path_key_dimmed };
        for (k, (q, f)) in g.points.iter().zip(&g.full).enumerate() {
            if *f != full {
                continue;
            }
            let size = g.sizes.get(k).copied().unwrap_or(1.0);
            let m = at(*q);
            let r = l.handle / 2.0 * size;
            p.circle_filled(m, r, c(l.handle_outer).gamma_multiply(alpha));
            p.circle_filled(m, r - l.handle_ring_width * size, c(l.handle_ring).gamma_multiply(alpha));
            p.circle_filled(m, l.handle_middle_side / 2.0 * size, c(l.handle_middle).gamma_multiply(alpha));
        }
    }
}

/// The presets' pictures, made for one size (pixels a side).
#[derive(Default)]
pub struct ShapePictures {
    side: u32,
    textures: Vec<egui::TextureHandle>,
}

impl ShapePictures {
    fn get(&mut self, ui: &Ui, side: u32) -> &[egui::TextureHandle] {
        if self.side != side || self.textures.is_empty() {
            self.side = side;
            self.textures = shape_presets()
                .into_iter()
                .enumerate()
                .map(|(i, p)| {
                    let t = shape_preset_picture(p, side);
                    let image =
                        egui::ColorImage::from_rgba_premultiplied([t.width as usize, t.height as usize], &t.pixels);
                    ui.ctx().load_texture(format!("shape preset {i}"), image, egui::TextureOptions::LINEAR)
                })
                .collect();
        }
        &self.textures
    }
}

/// Add Shape's popover beside the tool bar, its middle level with the tool at `anchor` (kept on the
/// screen): the title, then the presets two to a row. Returns its card (with the arrow) and
/// whether a preset was put in.
pub fn add_shape(
    ui: &mut Ui,
    session: &Session,
    pictures: &mut ShapePictures,
    anchor: Pos2,
    screen: Rect,
) -> (Rect, bool) {
    let l = shape_popover_looks();
    let left_handed = session.appearance().left_handed;
    let side = chrome::tool_popover_place(chrome::ToolPopover::AddShape, screen.width(), left_handed);
    let (tip_x, left) = (screen.left() + side.tip_x, screen.left() + side.left);
    let top = crate::ui::within(anchor.y - l.height / 2.0, screen.top() + 10.0, screen.bottom() - l.height - 10.0);
    let card = Rect::from_min_size(pos2(left, top), vec2(l.width, l.height));
    let layer = egui::LayerId::new(egui::Order::Foreground, ui.scope_id().with("add shape"));
    let p = ui.ctx().layer_painter(layer);
    let fill = c(theme().background3);
    let edge = Stroke::new(1.0, c(theme().popover_border));
    p.rect_filled(card, CornerRadius::same(14), fill);
    p.rect_stroke(card, CornerRadius::same(14), edge, StrokeKind::Inside);
    let ay = crate::ui::within(anchor.y, top + 26.0, card.bottom() - 26.0);
    let arrow = crate::ui::side_arrow(&p, card, pos2(tip_x, ay), l.arrow_half, side.arrow_right);
    p.text(
        pos2(left + l.title_x, top + l.title_y + l.title_height / 2.0),
        Align2::LEFT_CENTER,
        &l.title,
        semibold(l.title_size),
        c(theme().foreground),
    );
    let side = (l.icon * ui.ctx().pixels_per_point()).round().max(1.0) as u32;
    let textures = pictures.get(ui, side).to_vec();
    let tint = c(theme().foreground).gamma_multiply(l.icon_alpha);
    let columns = l.columns.max(1) as usize;
    let mut picked = false;
    for (i, preset) in shape_presets().into_iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(left + (i % columns) as f32 * l.cell, top + l.grid_top + (i / columns) as f32 * l.cell),
            vec2(l.cell, l.cell),
        );
        if let Some(t) = textures.get(i) {
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            p.image(t.id(), cell.shrink(l.icon_inset), uv, tint);
        }
        let clicked = egui::Area::new(ui.scope_id().with(("add shape cell", i)))
            .constrain(false)
            .order(egui::Order::Foreground)
            .fixed_pos(cell.min)
            .show(ui.ctx(), |ui| ui.allocate_rect(cell, Sense::click()).clicked())
            .inner;
        if clicked {
            session.add_shape(preset);
            picked = true;
        }
    }
    (card.union(Rect::from_points(&arrow)), picked)
}
