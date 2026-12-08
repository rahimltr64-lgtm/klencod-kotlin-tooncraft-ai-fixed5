//! The bone tool in egui: the bones over the canvas (each a kite of four lines, the selected one in
//! its own colour, its rotation limits and its spots), and the left bar it brings while a rig is
//! selected. Everything it shows and does is the core's; its menu is the transform tool's.

use egui::{Pos2, Rect, Stroke, Ui, pos2, vec2};
use tooncraft_core::icons::Icon;
use tooncraft_core::{BoneMode, Session, Tool, chrome};

use crate::ui::{UiState, c, icon_button, theme};

fn at(p: &tooncraft_core::GizmoPoint) -> Pos2 {
    pos2(p.x, p.y)
}

/// The bones over the canvas (`canvas`: the part of the screen the canvas shows in).
pub fn gizmo(ui: &Ui, session: &Session, canvas: Rect) {
    let Some(g) = session.bone_gizmo() else { return };
    let p = ui.painter().with_clip_rect(canvas);
    // the layers being bound: the one picked and those bound, outlined under the bones
    for o in &g.outlines {
        let ring: Vec<Pos2> = o.points.iter().map(at).collect();
        // tinted inside (a closed box: its last point is its first)
        let inside = ring.get(..ring.len().saturating_sub(1)).unwrap_or_default().to_vec();
        p.add(egui::Shape::convex_polygon(inside, c(o.colour).gamma_multiply(g.outline_tint), Stroke::NONE));
        p.add(egui::Shape::line(ring, Stroke::new(o.width, c(o.colour))));
    }
    let (plain, chosen) = (c(g.colour), c(g.selected_colour));
    for k in &g.bones {
        let mut ring: Vec<Pos2> = k.points.iter().map(at).collect();
        if let Some(first) = ring.first().copied() {
            ring.push(first);
        }
        p.add(egui::Shape::line(ring, Stroke::new(g.line_width, if k.selected { chosen } else { plain })));
    }
    for l in &g.limits {
        p.line_segment([pos2(l.x0, l.y0), pos2(l.x1, l.y1)], Stroke::new(g.line_width, chosen));
    }
    for s in &g.spots {
        p.circle_filled(at(s), g.spot / 2.0, chosen);
    }
}

/// The left bar while a rig is selected: back, the transform tool, add and transform. Whether it
/// showed (else the usual tools go there).
pub fn bar(ui: &mut Ui, session: &Session, state: &mut UiState, bar: Rect) -> bool {
    let Some(b) = session.bone_bar() else { return false };
    let slot = |i: f32| {
        Rect::from_min_size(pos2(bar.left(), bar.top() + i * chrome::BUTTON), vec2(chrome::BUTTON, chrome::BUTTON))
    };
    // back, dimmer than the tools
    let back = slot(0.0);
    let response = ui.interact(back, ui.scope_id().with("bone back"), egui::Sense::click());
    crate::icons::draw_on(ui.painter(), back, Icon::ToolBack, c(theme().tool_back), c(theme().background2));
    if response.clicked() {
        session.bone_back();
        state.popover = None;
    }
    if icon_button(ui, slot(1.0), Icon::Pointer, b.pointer, true, "bone pointer").clicked() {
        session.tap_tool(Tool::Pointer);
    }
    if icon_button(ui, slot(2.0), Icon::AddBone, b.add, true, "bone add").clicked() {
        session.pick_bone_mode(BoneMode::Add);
    }
    if icon_button(ui, slot(3.0), Icon::TransformBone, b.transform, true, "bone transform").clicked() {
        session.pick_bone_mode(BoneMode::Transform);
    }
    true
}
