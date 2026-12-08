//! The quick guide's card over the editor: the dim, the card, its words, its animated picture,
//! Skip, the page dots and Next / Done. Which guide, its page and its picture's shapes are the
//! core's (`quick_guides`).

use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use tooncraft_core::alert::Bounds;
use tooncraft_core::{GuideShape, Session};

use crate::ui::{c, medium, semibold};

fn rect(b: &Bounds) -> Rect {
    Rect::from_min_size(pos2(b.x, b.y), vec2(b.width, b.height))
}

/// Draws the guide showing, if any, over everything at `screen`, and takes its taps.
pub fn show(ui: &mut Ui, session: &Session, screen: Rect) {
    let Some(v) = session.quick_guide(screen.width(), screen.height()) else { return };
    ui.ctx().request_repaint();
    let id = ui.scope_id().with("quick guide");
    let layer = egui::LayerId::new(egui::Order::Foreground, id);
    let p = ui.ctx().layer_painter(layer);
    // the card blocks the editor
    let blocked = egui::Area::new(id.with("block"))
        .constrain(false)
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ui.ctx(), |ui| ui.allocate_rect(screen, Sense::click()))
        .inner;
    p.rect_filled(screen, 0, Color32::from_black_alpha((v.dim * 255.0) as u8));
    // a card waiting under this one peeks out above it
    if let Some(b) = v.behind.as_ref() {
        let corner = v.radius * b.width / v.card.width.max(1.0);
        p.rect_filled(rect(b).translate(screen.min.to_vec2()), corner, c(v.behind_fill));
    }
    let card = rect(&v.card).translate(screen.min.to_vec2());
    p.rect_filled(card, v.radius, c(v.fill));
    // a tap beside the card: on its last page it goes
    if blocked.clicked() && blocked.interact_pointer_pos().is_some_and(|q| !card.contains(q)) {
        session.quick_guide_outside();
    }
    let at = |b: &Bounds| rect(b).translate(screen.min.to_vec2());
    let caption = at(&v.caption_box);
    p.text(caption.left_center(), Align2::LEFT_CENTER, &v.caption, semibold(v.caption_size), c(v.foreground));
    let title = at(&v.title_box);
    p.text(title.left_center(), Align2::LEFT_CENTER, &v.title, semibold(v.title_size), c(v.foreground));
    if !v.text.is_empty() {
        let b = at(&v.text_box);
        let galley = p.layout(v.text.clone(), medium(v.text_size), c(v.text_colour), b.width());
        p.galley(b.min, galley, c(v.text_colour));
    }
    // the picture, its shapes scaled into its box
    let pic = at(&v.picture);
    let k = v.picture_scale;
    let to = |x: f32, y: f32| pos2(pic.left() + x * k, pic.top() + y * k);
    let clip = p.clone().with_clip_rect(pic);
    for s in &v.shapes {
        match s {
            GuideShape::Rect { x, y, width, height, radius, colour, alpha } => {
                let r = Rect::from_min_max(to(*x, *y), to(x + width, y + height));
                clip.rect_filled(r, radius * k, c(*colour).gamma_multiply(*alpha));
            }
            GuideShape::Ellipse { x, y, width, height, colour, alpha } => {
                let r = Rect::from_min_max(to(*x, *y), to(x + width, y + height));
                clip.add(egui::epaint::EllipseShape::filled(
                    r.center(),
                    r.size() / 2.0,
                    c(*colour).gamma_multiply(*alpha),
                ));
            }
            GuideShape::Line { points, width, colour, alpha, closed, dash } => {
                let pts: Vec<Pos2> = points.as_chunks::<2>().0.iter().map(|&[x, y]| to(x, y)).collect();
                let stroke = Stroke::new(width * k, c(*colour).gamma_multiply(*alpha));
                if *dash > 0.0 {
                    let mut path = pts.clone();
                    if *closed && let Some(first) = pts.first() {
                        path.push(*first);
                    }
                    clip.extend(egui::Shape::dashed_line(&path, stroke, dash * k, dash * k));
                } else if *closed {
                    clip.add(egui::Shape::closed_line(pts, stroke));
                } else {
                    clip.add(egui::Shape::line(pts, stroke));
                }
            }
            GuideShape::Skyline { points, colour, alpha } => {
                let pts: Vec<Pos2> = points.as_chunks::<2>().0.iter().map(|&[x, y]| to(x, y)).collect();
                clip.add(skyline(&pts, c(*colour).gamma_multiply(*alpha)));
            }
            GuideShape::Label { x, y, size, text, colour, alpha } => {
                p.text(
                    to(*x, *y),
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(size * k),
                    c(*colour).gamma_multiply(*alpha),
                );
            }
        }
    }
    // Skip, the dots, Next / Done
    let clicked = |b: Rect, which: &str| {
        let r = egui::Area::new(id.with(which))
            .constrain(false)
            .order(egui::Order::Tooltip)
            .fixed_pos(b.min)
            .show(ui.ctx(), |ui| ui.allocate_rect(Rect::from_min_size(b.min, b.size()), Sense::click()))
            .inner;
        r.clicked()
    };
    if let Some(skip) = v.skip.as_ref().map(at) {
        p.text(
            skip.left_center(),
            Align2::LEFT_CENTER,
            "Skip",
            FontId::proportional(v.button_size),
            c(v.button_colour),
        );
        if clicked(skip, "skip") {
            session.quick_guide_skip();
        }
    }
    let next = at(&v.next);
    p.text(
        next.right_center(),
        Align2::RIGHT_CENTER,
        &v.next_label,
        FontId::proportional(v.button_size),
        c(v.button_colour),
    );
    let mut go_to = None;
    for (i, d) in v.dots.iter().enumerate() {
        let r = at(d);
        let alpha = if i as u32 == v.page { 1.0 } else { 0.5 };
        p.circle_filled(r.center(), r.width() / 2.0, c(v.button_colour).gamma_multiply(alpha));
        if clicked(r.expand(3.0), &format!("dot {i}")) {
            go_to = Some(i as u32);
        }
    }
    if clicked(next, "next") {
        session.quick_guide_next();
    } else if let Some(i) = go_to {
        session.quick_guide_page(i);
    }
}

/// A skyline filled down to its base (its first point's height): the strip under each step.
fn skyline(points: &[Pos2], colour: Color32) -> egui::Shape {
    let base = points.first().map_or(0.0, |p| p.y);
    let mut mesh = egui::Mesh::default();
    for (a, b) in points.iter().zip(points.iter().skip(1)) {
        let i = mesh.vertices.len() as u32;
        for q in [*a, *b, pos2(b.x, base), pos2(a.x, base)] {
            mesh.colored_vertex(q, colour);
        }
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    }
    egui::Shape::mesh(mesh)
}
