//! The scene's camera over the canvas: its outline, and the outside darkened while playing (or
//! always). What and where come from the core.

use egui::{Color32, Pos2, Rect, Shape, Stroke, Ui, pos2};
use tooncraft_core::Session;

fn points(v: &[f32]) -> Vec<Pos2> {
    v.as_chunks::<2>().0.iter().map(|&[x, y]| pos2(x, y)).collect()
}

/// Draws the camera's overlay over the canvas (`canvas`: the part of the screen it shows in).
pub fn overlay(ui: &Ui, session: &Session, canvas: Rect) {
    let Some(o) = session.camera_overlay() else { return };
    let p = ui.painter().with_clip_rect(canvas);
    if o.darken > 0.0 {
        // one mesh (no feathered edges, so the parts meet without seams)
        let shade = Color32::from_black_alpha((o.darken.clamp(0.0, 1.0) * 255.0).round() as u8);
        let mut mesh = egui::Mesh::default();
        for part in o.outside.chunks(8) {
            let base = mesh.vertices.len() as u32;
            for q in points(part) {
                mesh.colored_vertex(q, shade);
            }
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
        p.add(Shape::mesh(mesh));
    }
    let mut ring = points(&o.corners);
    if let Some(first) = ring.first().copied() {
        ring.push(first);
    }
    p.add(Shape::line(ring, Stroke::new(o.line_width, Color32::BLACK)));
}
