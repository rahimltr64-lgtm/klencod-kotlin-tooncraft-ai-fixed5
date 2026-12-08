//! The preview the top bar's Size and Strength sliders show while they are dragged: a card 200
//! square under the slider holding one stamp of the brush in its middle, drawn by the brush itself,
//! and the value under it ("12px", "50%"). The Size slider's stamp is as big as the brush paints on
//! the screen now (the view's zoom) at full strength; the Strength slider's is seven tenths of the
//! card at the brush's strength. The stamp is white on the dark theme, near black on the light.
//! Shown for the brush, the eraser and the smudge's Size, and the brush's and eraser's Strength
//! (not the smudge's, nor while Liquify is in hand). The card goes when the slider is let go,
//! unless the press was a tap on the knob: then it stays, and its value can be typed into (a
//! size in pixels, kept within the brush's least and greatest; a strength in percent).

use tooncraft_engine::brush::{BlendMode, BrushSettings};
use tooncraft_engine::colour::Rgba;
use tooncraft_engine::paint::{PaintMode, StrokePaint};
use tooncraft_engine::raster::Raster;

use crate::editor::{Editor, Tool};
use crate::{Session, Thumbnail};

/// The card's side, its corners, the value's distance from its bottom, its height and size, its
/// colour (`0xRRGGBB`, the same on both themes), the card's gap under the top bar, and the share
/// of the card the Strength slider's stamp takes.
pub const SLIDER_PREVIEW_SIDE: f32 = 200.0;
pub const SLIDER_PREVIEW_RADIUS: f32 = 8.0;
pub const SLIDER_PREVIEW_LABEL_BOTTOM: f32 = 8.0;
pub const SLIDER_PREVIEW_LABEL_HEIGHT: f32 = 19.0;
pub const SLIDER_PREVIEW_LABEL_SIZE: f32 = 16.0;
pub const SLIDER_PREVIEW_LABEL_COLOUR: u32 = 0x80_80_80;
pub const SLIDER_PREVIEW_GAP: f32 = 8.0;
pub const SLIDER_PREVIEW_STRENGTH_STAMP: f32 = 0.7;
/// The stamp's colour on the light theme (white on the dark).
const LIGHT_INK: u32 = 0x14_14_14;

/// The preview card's looks (see the constants).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct SliderPreviewLook {
    pub side: f32,
    pub radius: f32,
    pub label_bottom: f32,
    pub label_height: f32,
    pub label_size: f32,
    pub label_colour: u32,
    pub gap: f32,
}

#[uniffi::export]
pub fn slider_preview_look() -> SliderPreviewLook {
    SliderPreviewLook {
        side: SLIDER_PREVIEW_SIDE,
        radius: SLIDER_PREVIEW_RADIUS,
        label_bottom: SLIDER_PREVIEW_LABEL_BOTTOM,
        label_height: SLIDER_PREVIEW_LABEL_HEIGHT,
        label_size: SLIDER_PREVIEW_LABEL_SIZE,
        label_colour: SLIDER_PREVIEW_LABEL_COLOUR,
        gap: SLIDER_PREVIEW_GAP,
    }
}

/// The card's top left under a slider from `slider_left` `slider_width` wide, under a top bar
/// whose bottom is at `bar_bottom`, on a screen `screen_width` wide: centred under the slider, kept
/// on the screen.
#[uniffi::export]
pub fn slider_preview_place(slider_left: f32, slider_width: f32, bar_bottom: f32, screen_width: f32) -> Vec<f32> {
    let side = SLIDER_PREVIEW_SIDE;
    let x = slider_left + (slider_width - side) / 2.0;
    let most = (screen_width - side - SLIDER_PREVIEW_GAP).max(SLIDER_PREVIEW_GAP);
    let x = if x.is_finite() { x.clamp(SLIDER_PREVIEW_GAP, most) } else { SLIDER_PREVIEW_GAP };
    vec![x, bar_bottom + SLIDER_PREVIEW_GAP]
}

/// What the preview shows: the value as words and the picture.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct SliderPreview {
    pub label: String,
    pub picture: Thumbnail,
}

/// Whether the Size slider (`strength`: the Strength slider) of the tool in hand shows its preview.
fn previews(e: &Editor, strength: bool) -> bool {
    let tool = e.tool();
    tool.has_brush() && !e.liquify_active() && !(strength && tool == Tool::Smudge)
}

/// The value the preview names: the size in whole pixels, or the strength in whole percent.
fn label(e: &Editor, strength: bool) -> String {
    if strength {
        format!("{}%", (e.brush_strength() * 100.0).trunc() as i64)
    } else {
        format!("{}px", e.brush_size_px().trunc() as i64)
    }
}

/// `b`'s least and greatest size times `k`, whole pixels, one at least.
fn scaled_range(b: &mut BrushSettings, k: f32) {
    b.min_size = (b.min_size * k).trunc().max(1.0);
    b.max_size = (b.max_size * k).trunc().max(1.0);
}

/// The preview's picture, `side` pixels square: one stamp of the brush in the middle.
fn picture(e: &Editor, strength: bool, side: u32) -> Vec<u8> {
    let side = side.clamp(1, 2048);
    let mut raster = Raster::new(side, side);
    let mut b = e.brush().clone();
    b.smoothing = 0.0;
    b.draw_behind = false;
    if b.blend_mode == BlendMode::Erase {
        b.blend_mode = BlendMode::Normal;
    }
    let (size, strength_now) = if strength {
        ((side as f32 * SLIDER_PREVIEW_STRENGTH_STAMP).trunc(), e.brush_strength())
    } else {
        // as big as it paints on the screen: the view's scale (screen pixels a canvas pixel)
        let v = e.shown_view();
        let scale = (v.a * v.d - v.b * v.c).abs().sqrt();
        let k = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        scaled_range(&mut b, k);
        if let Some(d) = b.dual.as_mut() {
            scaled_range(d, k);
        }
        ((e.brush_size_px() * k).trunc().max(1.0), 1.0)
    };
    let ink = if e.light_theme() { Rgba::from_rgb_hex(LIGHT_INK) } else { Rgba::WHITE };
    let colours = tooncraft_engine::brush::stroke::Colours { primary: ink, secondary: ink };
    let mut builder = tooncraft_engine::brush::StrokeBuilder::new(&b, size, colours, 1);
    let mut paint = StrokePaint::new(&raster, ink, strength_now, &b, PaintMode::Paint);
    let middle = side as f32 / 2.0;
    let dabs = builder.add(tooncraft_engine::brush::Sample::new(middle, middle, 1.0));
    let r = paint.add_dabs(&dabs);
    paint.apply(&mut raster, r);
    let r = paint.add_dabs(&builder.finish());
    paint.apply(&mut raster, r);
    raster.read_rect(raster.bounds())
}

/// A value typed into the preview: the number in `text` (its "px" or "%" left out), a size made
/// whole pixels within the brush's least and greatest, a strength a percent within 0 … 100.
fn take_typed(e: &mut Editor, strength: bool, text: &str) -> bool {
    if !previews(e, strength) {
        return false;
    }
    let unit = if strength { "%" } else { "px" };
    let Ok(v) = text.replace(unit, "").trim().parse::<f32>() else { return false };
    if !v.is_finite() {
        return false;
    }
    if strength {
        e.set_brush_strength((v / 100.0).clamp(0.0, 1.0));
    } else {
        let b = e.brush();
        let lo = b.min_size.clamp(1.0, 5000.0);
        let hi = b.max_size.clamp(lo, 5000.0);
        let px = v.trunc().clamp(lo, hi);
        let slider = b.slider_for_px(px);
        e.set_brush_size(slider);
    }
    true
}

#[uniffi::export]
impl Session {
    /// Whether a press on the top bar's Size slider (`strength`: Strength) shows its preview.
    pub fn slider_previews(&self, strength: bool) -> bool {
        self.edit(|e| previews(e, strength))
    }

    /// The Size (or `strength`: Strength) slider's preview now, its picture `side` pixels square;
    /// none when the tool in hand shows none.
    pub fn slider_preview(&self, strength: bool, side: u32) -> Option<SliderPreview> {
        self.edit(|e| {
            if !previews(e, strength) {
                return None;
            }
            let side = side.clamp(1, 2048);
            let pixels = picture(e, strength, side);
            Some(SliderPreview { label: label(e, strength), picture: Thumbnail { width: side, height: side, pixels } })
        })
    }

    /// Text typed into the kept preview's value: taken when it holds a number (see the module).
    pub fn type_slider_value(&self, strength: bool, text: String) -> bool {
        self.edit(|e| take_typed(e, strength, &text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Viewport;
    use tooncraft_engine::project::Project;

    fn editor() -> Editor {
        let mut e = Editor::new(Project::new("t", 400, 300, 24));
        e.set_viewport(Viewport { width: 800.0, height: 600.0, density: 2.0, insets: [0.0; 4] });
        e.pick_tool(Tool::Brush);
        // a plain round brush
        assert!(e.new_brush());
        e
    }

    /// How far the ink reaches across the picture's middle row and its strongest alpha.
    fn ink(pixels: &[u8], side: u32) -> (u32, u8) {
        let row = (side / 2) as usize;
        let alpha = |x: usize| pixels[(row * side as usize + x) * 4 + 3];
        let inked: Vec<usize> = (0..side as usize).filter(|x| alpha(*x) > 8).collect();
        let reach = match (inked.first(), inked.last()) {
            (Some(a), Some(b)) => (b - a + 1) as u32,
            _ => 0,
        };
        (reach, (0..side as usize).map(alpha).max().unwrap_or(0))
    }

    #[test]
    fn the_size_preview_lays_one_stamp_as_big_as_the_brush_paints_on_the_screen() {
        let mut e = editor();
        e.set_brush_size(e.brush().slider_for_px(20.0));
        assert_eq!(label(&e, false), "20px");
        let v = e.shown_view();
        let scale = (v.a * v.d - v.b * v.c).abs().sqrt();
        let px = picture(&e, false, 600);
        let (wide, most) = ink(&px, 600);
        // the stamp across the middle row: the size times the screen's pixels a canvas pixel
        let want = 20.0 * scale;
        assert!((wide as f32 - want).abs() <= want * 0.15 + 3.0, "{wide} against {want}");
        assert!(most > 200, "full strength: {most}");
        // white on the dark theme, near black on the light
        let mid = ((300 * 600 + 300) * 4) as usize;
        assert!(px[mid] > 200);
        e.set_light_theme(true);
        let px = picture(&e, false, 600);
        assert!(px[mid] < 40 && px[mid + 3] > 200, "{:?}", &px[mid..mid + 4]);
        // zoomed in twice as far: twice as wide
        e.set_light_theme(false);
        e.gesture(tooncraft_engine::geom::Vec2::new(800.0, 600.0), tooncraft_engine::geom::Vec2::ZERO, 2.0, 0.0);
        let v = e.shown_view();
        let scale2 = (v.a * v.d - v.b * v.c).abs().sqrt();
        assert!((scale2 / scale - 2.0).abs() < 0.05, "{scale2} {scale}");
        let (wide2, _) = ink(&picture(&e, false, 600), 600);
        assert!((wide2 as f32 - 2.0 * wide as f32).abs() <= wide as f32 * 0.2 + 3.0, "{wide2} against {wide}");
    }

    #[test]
    fn the_strength_preview_lays_seven_tenths_of_the_card_at_the_brush_strength() {
        let mut e = editor();
        e.set_brush_strength(0.555);
        assert_eq!(label(&e, true), "55%");
        let (wide, faint) = ink(&picture(&e, true, 200), 200);
        e.set_brush_strength(1.0);
        let (_, strong) = ink(&picture(&e, true, 200), 200);
        // the stamp 140 of 200 (a soft edge allowed), fainter at a lower strength
        assert!((100..=150).contains(&wide), "{wide}");
        assert!(faint < strong, "{faint} {strong}");
        assert_eq!(label(&e, true), "100%");
    }

    #[test]
    fn previews_show_for_the_brush_tools_but_not_the_smudges_strength() {
        let s = Session::with_canvas(400, 300, 24);
        s.tap_tool(Tool::Brush);
        assert!(s.slider_previews(false) && s.slider_previews(true));
        let p = s.slider_preview(true, 100).unwrap();
        assert_eq!((p.picture.width, p.picture.height, p.picture.pixels.len()), (100, 100, 100 * 100 * 4));
        s.tap_tool(Tool::Eraser);
        assert!(s.slider_previews(false) && s.slider_previews(true));
        s.tap_tool(Tool::Smudge);
        assert!(s.slider_previews(false) && !s.slider_previews(true));
        assert!(s.slider_preview(true, 100).is_none());
        s.tap_tool(Tool::Fill);
        assert!(!s.slider_previews(false));
        assert!(s.slider_preview(false, 100).is_none());
        // the card centred under the slider, kept on the screen
        assert_eq!(slider_preview_place(500.0, 206.0, 50.0, 1000.0), vec![503.0, 58.0]);
        assert_eq!(slider_preview_place(900.0, 206.0, 50.0, 1000.0), vec![792.0, 58.0]);
    }

    #[test]
    fn a_typed_value_takes_a_size_in_whole_pixels_within_the_brush_and_a_strength_in_percent() {
        let mut e = editor();
        let (lo, hi) = (e.brush().min_size.max(1.0), e.brush().max_size);
        assert!(take_typed(&mut e, false, "25.9px"));
        assert_eq!(e.brush_size_px(), 25.0);
        assert!(take_typed(&mut e, false, " 30 "));
        assert_eq!(e.brush_size_px(), 30.0);
        // past the brush's greatest or under its least: held there
        assert!(take_typed(&mut e, false, "100000"));
        assert_eq!(e.brush_size_px(), hi.round());
        assert!(take_typed(&mut e, false, "0"));
        assert_eq!(e.brush_size_px(), lo.round());
        // not a number: nothing taken
        assert!(!take_typed(&mut e, false, "big"));
        assert!(!take_typed(&mut e, false, "inf"));
        assert!(!take_typed(&mut e, false, ""));
        assert_eq!(e.brush_size_px(), lo.round());
        // a strength: percent, held within 0 … 100
        assert!(take_typed(&mut e, true, "40%"));
        assert!((e.brush_strength() - 0.4).abs() < 1e-6);
        assert!(take_typed(&mut e, true, "250"));
        assert_eq!(e.brush_strength(), 1.0);
        assert!(take_typed(&mut e, true, "-5"));
        assert_eq!(e.brush_strength(), 0.0);
        // the smudge's strength has no preview to type into
        e.pick_tool(Tool::Smudge);
        assert!(!take_typed(&mut e, true, "50"));
    }
}
