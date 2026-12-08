//! The mesh tool in egui: the mesh over the canvas (every triangle's edges, a white line under a
//! thin coloured one, and its points as handles, the one dragged larger), and the left bar it
//! brings while a Mesh effect is selected. Everything it shows and does is the core's.

use egui::{Pos2, Rect, Stroke, Ui, pos2, vec2};
use tooncraft_core::icons::Icon;
use tooncraft_core::{MeshMode, Session, chrome};

use crate::ui::{UiState, c, icon_button, theme};

/// A point's handle `size` across: the transform handle's rings, scaled.
fn handle(p: &egui::Painter, centre: Pos2, size: f32) {
    let l = tooncraft_core::transform_looks();
    let k = size / l.handle;
    p.circle_filled(centre, size / 2.0, c(l.handle_outer));
    p.circle_filled(centre, size / 2.0 - l.handle_ring_width * k, c(l.handle_ring));
    p.circle_filled(centre, l.handle_middle_side * k / 2.0, c(l.handle_middle));
}

/// The mesh over the canvas (`canvas`: the part of the screen the canvas shows in).
pub fn gizmo(ui: &Ui, session: &Session, canvas: Rect) {
    let Some(g) = session.mesh_gizmo() else { return };
    let p = ui.painter().with_clip_rect(canvas);
    let edge = |e: &tooncraft_core::GizmoLine| [pos2(e.x0, e.y0), pos2(e.x1, e.y1)];
    for e in &g.edges {
        p.line_segment(edge(e), Stroke::new(g.halo_width, c(g.halo)));
    }
    for e in &g.edges {
        p.line_segment(edge(e), Stroke::new(g.line_width, c(g.line)));
    }
    for (i, pt) in g.points.iter().enumerate() {
        let dragged = g.dragged.is_some_and(|d| d as usize == i);
        handle(&p, pos2(pt.x, pt.y), if dragged { g.dragged_point } else { g.point });
    }
}

/// The left bar while a mesh is selected: back, add, cut and transform. Whether it showed (else
/// the usual tools go there).
pub fn bar(ui: &mut Ui, session: &Session, state: &mut UiState, bar: Rect) -> bool {
    let Some(b) = session.mesh_bar() else { return false };
    let slot = |i: f32| {
        Rect::from_min_size(pos2(bar.left(), bar.top() + i * chrome::BUTTON), vec2(chrome::BUTTON, chrome::BUTTON))
    };
    // back, dimmer than the tools
    let back = slot(0.0);
    let response = ui.interact(back, ui.scope_id().with("mesh back"), egui::Sense::click());
    crate::icons::draw_on(ui.painter(), back, Icon::ToolBack, c(theme().tool_back), c(theme().background2));
    if response.clicked() {
        session.mesh_back();
        state.popover = None;
    }
    let modes = [(Icon::MeshAdd, b.add, MeshMode::Add), (Icon::MeshCut, b.cut, MeshMode::Cut)];
    for (i, (icon, on, mode)) in
        modes.into_iter().chain([(Icon::MeshTransform, b.transform, MeshMode::Transform)]).enumerate()
    {
        if icon_button(ui, slot(1.0 + i as f32), icon, on, true, &format!("mesh mode {i}")).clicked() {
            session.pick_mesh_mode(mode);
        }
    }
    true
}
