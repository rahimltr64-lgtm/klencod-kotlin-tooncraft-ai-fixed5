//! Paints the core's icons (outlines in a 50-unit box): each drawn once per size into a texture
//! from the core's coverage, then shown tinted with its colour.

use std::collections::HashMap;
use std::sync::Arc;

use egui::{Color32, Id, Painter, Pos2, Rect, Stroke, TextureHandle, TextureOptions, pos2, vec2};
pub use tooncraft_core::icons::Icon;
use tooncraft_core::icons::icon_mask;

/// The icons drawn so far, by icon and size in pixels.
#[derive(Clone, Default)]
struct Drawn(Arc<HashMap<(Icon, u32), TextureHandle>>);

/// `icon`'s texture `px` pixels square: white, its coverage as alpha.
fn texture(p: &Painter, icon: Icon, px: u32) -> TextureHandle {
    let id = Id::unique("tooncraft icons");
    if let Some(t) = p.ctx().data(|d| d.get_temp::<Drawn>(id)).and_then(|d| d.0.get(&(icon, px)).cloned()) {
        return t;
    }
    let side = px as usize;
    let pixels = icon_mask(icon, px).into_iter().map(Color32::from_white_alpha).collect();
    let image = egui::ColorImage::new([side, side], pixels);
    let t = p.ctx().load_texture(format!("icon {icon:?} {px}"), image, TextureOptions::LINEAR);
    p.ctx().data_mut(|d| {
        let drawn = d.get_temp_mut_or_default::<Drawn>(id);
        Arc::make_mut(&mut drawn.0).insert((icon, px), t.clone());
    });
    t
}

/// Draws `icon` centred in `rect` in `colour`. Its holes show what is under it (`under`, what it
/// sits on, is no longer needed to paint them).
pub fn draw_on(p: &Painter, rect: Rect, icon: Icon, colour: Color32, _under: Color32) {
    let side = rect.width().min(rect.height());
    let ppp = p.ctx().pixels_per_point();
    let px = (side * ppp).round().clamp(1.0, 1024.0) as u32;
    // on whole pixels, so the texture lands on the screen's pixels as it was drawn
    let shown = px as f32 / ppp;
    let min = rect.center() - vec2(shown, shown) / 2.0;
    let min = pos2((min.x * ppp).round() / ppp, (min.y * ppp).round() / ppp);
    let t = texture(p, icon, px);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.image(t.id(), Rect::from_min_size(min, vec2(shown, shown)), uv, colour);
}

/// Draws `icon` on the bars' colour.
pub fn draw(p: &Painter, rect: Rect, icon: Icon, colour: Color32) {
    draw_on(p, rect, icon, colour, crate::ui::c(crate::ui::theme().background2));
}

/// A disc of `colour` with a thin grey ring: the colour button.
pub fn colour_disc(p: &Painter, centre: Pos2, colour: Color32) {
    p.circle_filled(centre, 15.0, colour);
    p.circle_stroke(centre, 15.0, Stroke::new(1.0, Color32::from_rgb(0x70, 0x70, 0x70)));
}
