//! The crop tool in egui: its rectangle over the canvas (the part past the canvas whitened, a black
//! outline, the corner and side handles, snapping's guides, the size label while a handle is
//! dragged) and its cards in the Properties column. Everything it shows and does is the core's.

use egui::{Align2, Color32, Pos2, Rect, Shape, Stroke, Ui, pos2, vec2};
use tooncraft_core::{GizmoPoint, Session};

use crate::ui::{UiState, c, medium, theme};

fn at(p: &GizmoPoint) -> Pos2 {
    pos2(p.x, p.y)
}

/// A handle's mark: white with a thin dark edge so it shows on any picture.
fn mark(p: &egui::Painter, r: Rect) {
    p.rect_filled(r, 2, Color32::WHITE);
    p.rect_stroke(r, 2, Stroke::new(1.0, Color32::from_black_alpha(140)), egui::StrokeKind::Outside);
}

/// The rectangle over the canvas (`canvas`: the part of the screen it shows in).
pub fn gizmo(ui: &Ui, session: &Session, canvas: Rect) {
    let Some(g) = session.crop_gizmo() else { return };
    let p = ui.painter().with_clip_rect(canvas);
    let white = Color32::from_white_alpha((g.shade.clamp(0.0, 1.0) * 255.0).round() as u8);
    for quad in &g.past_canvas {
        let pts: Vec<Pos2> = quad.iter().map(at).collect();
        if pts.len() >= 3 {
            p.add(Shape::convex_polygon(pts, white, Stroke::NONE));
        }
    }
    let corners: Vec<Pos2> = g.corners.iter().map(at).collect();
    if corners.len() == 4 {
        p.add(Shape::closed_line(corners.clone(), Stroke::new(1.0, Color32::BLACK)));
    }
    let l = tooncraft_core::transform_looks();
    for gl in &g.guides {
        p.line_segment([pos2(gl.x0, gl.y0), pos2(gl.x1, gl.y1)], Stroke::new(l.guide_width, c(l.guide_colour)));
    }
    for (i, h) in g.handles.iter().enumerate() {
        let centre = pos2(h.x, h.y);
        if h.corner {
            // an L along the rectangle's two sides from the corner
            let arm = h.width * 0.75;
            let (prev, next) = (corners.get((i + 3) % 4).copied(), corners.get((i + 1) % 4).copied());
            for other in [prev, next].into_iter().flatten() {
                let d = (other - centre).normalized();
                let end = centre + d * arm;
                let r = Rect::from_two_pos(centre, end).expand(2.5);
                mark(&p, r);
            }
        } else {
            mark(&p, Rect::from_center_size(centre, vec2(h.width, h.height) * 0.75));
        }
    }
    if let Some(label) = &g.label {
        let r = Rect::from_min_size(pos2(label.x, label.y), vec2(label.width, label.height));
        p.rect_filled(r, label.radius, c(theme().background2));
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            &label.text,
            medium(label.size),
            c(theme().foreground).gamma_multiply(0.9),
        );
    }
}

/// The crop tool's cards in the Properties column (`panel`) in place of the layer's while it is in
/// hand. True while they show.
pub fn page(ui: &mut Ui, session: &Session, state: &mut UiState, panel: Rect) -> bool {
    if !session.cropping() {
        return false;
    }
    let mut y = panel.top() + 50.0 - 12.0;
    let width = tooncraft_core::chrome::PANEL_WIDTH - 14.0;
    for card in session.crop_cards() {
        if y + 12.0 >= panel.bottom() {
            break;
        }
        y = crate::effects::settings_card(ui, session, state, (panel.left() + 7.0, y + 12.0, width), true, &card);
    }
    true
}
