//! The drawing guides and the ruler: their lines and the ruler's band over the canvas with their
//! handles, and the Edit Guides page in the Properties column. What and where come from the core.

use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use tooncraft_core::Session;

use crate::ui::{UiState, c, theme};

fn points(v: &[f32]) -> Vec<Pos2> {
    v.as_chunks::<2>().0.iter().map(|&[x, y]| pos2(x, y)).collect()
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(byte(r), byte(g), byte(b), byte(a))
}

/// Draws the guide, the ruler and their handles over the canvas (`canvas`: the part of the
/// screen it shows in).
pub fn overlay(ui: &Ui, session: &Session, canvas: Rect) {
    let Some(o) = session.guide_overlay() else { return };
    let p = ui.painter().with_clip_rect(canvas);
    // the guide's lines, the ruler's fills and lines over them, the handles over all
    lines(&p, &o.paths);
    for f in &o.fills {
        let pts = points(&f.points);
        if pts.len() >= 3 {
            p.add(Shape::convex_polygon(pts, rgba(f.r, f.g, f.b, f.a), Stroke::NONE));
        }
    }
    lines(&p, &o.ruler_paths);
    for h in &o.handles {
        let at = pos2(h.x, h.y);
        p.circle_filled(at, o.handle_outer / 2.0, c(o.handle_back));
        let ring = o.handle_outer / 2.0 - o.handle_ring_width / 2.0;
        p.circle_stroke(at, ring, Stroke::new(o.handle_ring_width, c(o.handle_ring)));
        p.circle_filled(at, o.handle_inner / 2.0, c(if h.held { theme().accent1 } else { o.handle_fill }));
    }
}

fn lines(p: &egui::Painter, paths: &[tooncraft_core::GuidePath]) {
    for path in paths {
        let mut pts = points(&path.points);
        if path.closed
            && let Some(first) = pts.first().copied()
        {
            pts.push(first);
        }
        let colour = rgba(path.r, path.g, path.b, path.a);
        if let [a, b] = pts.as_slice() {
            p.line_segment([*a, *b], Stroke::new(path.width, colour));
        } else {
            p.add(Shape::line(pts, Stroke::new(path.width, colour)));
        }
    }
}

/// The Edit Guides page in the Properties column (`panel`): Cancel and Done under the title, then
/// the cards. True while it shows.
pub fn page(ui: &mut Ui, session: &Session, state: &mut UiState, panel: Rect) -> bool {
    if !session.editing_guides() {
        return false;
    }
    let looks = tooncraft_core::guide_page_looks();
    let p = ui.painter().clone();
    let w = (panel.width() - 2.0 * looks.button_inset - looks.button_gap) / 2.0;
    let top = panel.top() + looks.button_top;
    let buttons = [
        ("Cancel", panel.left() + looks.button_inset, theme().disabled),
        ("Done", panel.left() + looks.button_inset + w + looks.button_gap, theme().accent2),
    ];
    for (label, left, fill) in buttons {
        let r = Rect::from_min_size(pos2(left, top), vec2(w, looks.button_height));
        p.rect_filled(r, looks.button_radius, c(fill));
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(looks.label_size),
            c(theme().button_text),
        );
        if ui.interact(r, ui.scope_id().with(("guides button", label)), Sense::click()).clicked() {
            if label == "Done" {
                session.guides_done();
            } else {
                session.guides_cancel();
            }
        }
    }
    let mut y = panel.top() + looks.cards_top - 12.0;
    let width = tooncraft_core::chrome::PANEL_WIDTH - 14.0;
    for card in session.guide_cards() {
        if y + 12.0 >= panel.bottom() {
            break;
        }
        y = crate::effects::settings_card(ui, session, state, (panel.left() + 7.0, y + 12.0, width), true, &card);
    }
    true
}
