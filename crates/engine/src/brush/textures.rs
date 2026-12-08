//! The brushes' shape and grain pictures: our own, drawn here in code the first time each is
//! needed. 8-bit grey, white = paint. Shapes are a stamp's outline; grains tile seamlessly.

use std::f32::consts::{PI, TAU};
use std::sync::{OnceLock, RwLock};

mod stock;

pub use super::{PLAIN_GRAIN, ROUND_SHAPE};

/// The pictures the stock brushes are drawn with (see `stock`), by id.
pub const SOFT_ROUND: &str = "tooncraft.texture.shape.soft_round";
pub const FIRM_ROUND: &str = "tooncraft.texture.shape.firm_round";
pub const FULL: &str = "tooncraft.texture.shape.full";
pub const PIXEL: &str = "tooncraft.texture.shape.pixel";
pub const PIXEL_DISC: &str = "tooncraft.texture.shape.pixel_disc";
pub const CHALK_SCRUB: &str = "tooncraft.texture.shape.chalk_scrub";
pub const CHALK_HAZE: &str = "tooncraft.texture.shape.chalk_haze";
pub const DABBED_STICK: &str = "tooncraft.texture.shape.dabbed_stick";
pub const WAX_STICK: &str = "tooncraft.texture.shape.wax_stick";
pub const WAX_BLOB: &str = "tooncraft.texture.shape.wax_blob";
pub const DRY_SCRUB: &str = "tooncraft.texture.shape.dry_scrub";
pub const BRISTLE_ROWS: &str = "tooncraft.texture.shape.bristle_rows";
pub const SWIRL: &str = "tooncraft.texture.shape.swirl";
pub const PEBBLE: &str = "tooncraft.texture.shape.pebble";
pub const WIDE_WASH: &str = "tooncraft.texture.shape.wide_wash";
pub const WASH_BLOB: &str = "tooncraft.texture.shape.wash_blob";
pub const WASH_PATCH: &str = "tooncraft.texture.shape.wash_patch";
pub const SCRIBBLE_BALL: &str = "tooncraft.texture.shape.scribble_ball";
pub const FINE_NOISE: &str = "tooncraft.texture.grain.fine_noise";
pub const DARK_SPECKLE: &str = "tooncraft.texture.grain.dark_speckle";
pub const SKETCH_PAPER: &str = "tooncraft.texture.grain.sketch_paper";
pub const FIBRE_MAT: &str = "tooncraft.texture.grain.fibre_mat";
pub const FLAKES: &str = "tooncraft.texture.grain.flakes";
pub const COLD_PRESS: &str = "tooncraft.texture.grain.cold_press";
pub const RAG_PAPER: &str = "tooncraft.texture.grain.rag_paper";
pub const MOTTLED_PAPER: &str = "tooncraft.texture.grain.mottled_paper";
pub const FINE_WEAVE: &str = "tooncraft.texture.grain.fine_weave";
pub const BASKET_WEAVE: &str = "tooncraft.texture.grain.basket_weave";
pub const GAUZE: &str = "tooncraft.texture.grain.gauze";
pub const CHECKER: &str = "tooncraft.texture.grain.checker";
pub const PLUS: &str = "tooncraft.texture.grain.plus";
pub const DOT_GRID: &str = "tooncraft.texture.grain.dot_grid";
pub const COLUMNS: &str = "tooncraft.texture.grain.columns";
pub const ROWS: &str = "tooncraft.texture.grain.rows";

/// What a picture is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureKind {
    Shape,
    Grain,
}

/// Our first pictures' side, pixels (the plain grain is a single white pixel; the stock brushes'
/// pictures have sides of their own).
pub const SIDE: usize = 256;

/// A shape or grain picture.
pub struct BrushTexture {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: TextureKind,
    make: fn() -> Vec<u8>,
    /// The square drawn from (white = paint), row by row.
    pixels: OnceLock<Vec<u8>>,
    /// The picture as it came, when that isn't the square: its width, height and grey values (an
    /// imported picture of another size or shape, kept to be written out as it was).
    source: Option<(usize, usize, Vec<u8>)>,
}

impl std::fmt::Debug for BrushTexture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrushTexture").field("id", &self.id).finish_non_exhaustive()
    }
}

impl BrushTexture {
    const fn new(id: &'static str, name: &'static str, kind: TextureKind, make: fn() -> Vec<u8>) -> BrushTexture {
        BrushTexture { id, name, kind, make, pixels: OnceLock::new(), source: None }
    }

    /// The picture's grey values, row by row (drawn the first time they're asked for).
    pub fn pixels(&self) -> &[u8] {
        self.pixels.get_or_init(self.make)
    }

    /// Its side in pixels.
    pub fn side(&self) -> usize {
        (self.pixels().len() as f32).sqrt().round() as usize
    }

    /// The picture as it came (width, height, grey values, row by row): an imported one's own
    /// size and shape, else the square drawn from.
    pub fn source(&self) -> (usize, usize, &[u8]) {
        match &self.source {
            Some((w, h, grey)) => (*w, *h, grey.as_slice()),
            None => {
                let n = self.side();
                (n, n, self.pixels())
            }
        }
    }

    /// How many pixels of the canvas one repeat of a grain spans at a scale of 1: the picture's
    /// own width as it came.
    pub fn tile(&self) -> usize {
        self.source().0.max(1)
    }

    /// The value at (`u`, `v`) (0..1 across the picture), filtered between pixels. Shapes are
    /// clear outside the picture; grains repeat.
    pub fn sample(&self, u: f32, v: f32) -> f32 {
        let px = self.pixels();
        let n = self.side().max(1);
        let wrap = self.kind == TextureKind::Grain;
        if n == 1 && wrap {
            return px.first().map_or(1.0, |p| f32::from(*p) / 255.0);
        }
        if !(u.is_finite() && v.is_finite()) {
            return 0.0;
        }
        if !wrap && (!(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v)) {
            return 0.0;
        }
        if n == 1 {
            // a one-pixel shape paints its square, and nothing past it
            return px.first().map_or(1.0, |p| f32::from(*p) / 255.0);
        }
        let (x, y) = (u * n as f32 - 0.5, v * n as f32 - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let ni = n as i64;
        // the two columns and rows read, repeated (a grain) or held at the edge (a shape): worked
        // out once each, not for each of the four pixels (it is asked for every pixel of a stamp)
        let pair = |k: i64| {
            if wrap {
                let a = k.rem_euclid(ni);
                (a, if a + 1 == ni { 0 } else { a + 1 })
            } else {
                (k.clamp(0, ni - 1), (k + 1).clamp(0, ni - 1))
            }
        };
        let ((i0, i1), (j0, j1)) = (pair(x0 as i64), pair(y0 as i64));
        let at = |i: i64, j: i64| px.get((j * ni + i) as usize).map_or(0.0, |p| f32::from(*p) / 255.0);
        let (a, b, c, d) = (at(i0, j0), at(i1, j0), at(i0, j1), at(i1, j1));
        let top = a + (b - a) * fx;
        let bottom = c + (d - c) * fx;
        top + (bottom - top) * fy
    }
}

static TEXTURES: [BrushTexture; 54] = [
    BrushTexture::new(super::ROUND_SHAPE, "Hard Round", TextureKind::Shape, hard_round),
    BrushTexture::new(SOFT_ROUND, "Soft Round", TextureKind::Shape, soft_round),
    BrushTexture::new("tooncraft.texture.shape.mist", "Mist", TextureKind::Shape, mist),
    BrushTexture::new("tooncraft.texture.shape.chalk", "Chalk", TextureKind::Shape, chalk),
    BrushTexture::new("tooncraft.texture.shape.charcoal", "Charcoal Block", TextureKind::Shape, charcoal),
    BrushTexture::new("tooncraft.texture.shape.bristles", "Bristles", TextureKind::Shape, bristles),
    BrushTexture::new("tooncraft.texture.shape.flat_tip", "Flat Tip", TextureKind::Shape, flat_tip),
    BrushTexture::new("tooncraft.texture.shape.splatter", "Splatter", TextureKind::Shape, splatter),
    BrushTexture::new("tooncraft.texture.shape.speckle", "Speckle", TextureKind::Shape, speckle),
    BrushTexture::new("tooncraft.texture.shape.square", "Square", TextureKind::Shape, square),
    BrushTexture::new("tooncraft.texture.shape.leaf", "Leaf", TextureKind::Shape, leaf),
    BrushTexture::new("tooncraft.texture.shape.star", "Star", TextureKind::Shape, star),
    BrushTexture::new(FIRM_ROUND, "Firm Round", TextureKind::Shape, stock::firm_round),
    BrushTexture::new(FULL, "Full", TextureKind::Shape, stock::full),
    BrushTexture::new(PIXEL, "Single Pixel", TextureKind::Shape, stock::pixel),
    BrushTexture::new(PIXEL_DISC, "Pixel Disc", TextureKind::Shape, stock::pixel_disc),
    BrushTexture::new(CHALK_SCRUB, "Chalk Scrub", TextureKind::Shape, stock::chalk_scrub),
    BrushTexture::new(CHALK_HAZE, "Chalk Haze", TextureKind::Shape, stock::chalk_haze),
    BrushTexture::new(DABBED_STICK, "Dabbed Stick", TextureKind::Shape, stock::dabbed_stick),
    BrushTexture::new(WAX_STICK, "Wax Stick", TextureKind::Shape, stock::wax_stick),
    BrushTexture::new(WAX_BLOB, "Wax Blob", TextureKind::Shape, stock::wax_blob),
    BrushTexture::new(DRY_SCRUB, "Dry Scrub", TextureKind::Shape, stock::dry_scrub),
    BrushTexture::new(BRISTLE_ROWS, "Bristle Rows", TextureKind::Shape, stock::bristle_rows),
    BrushTexture::new(SWIRL, "Swirl", TextureKind::Shape, stock::swirl),
    BrushTexture::new(PEBBLE, "Pebbles", TextureKind::Shape, stock::pebble),
    BrushTexture::new(WIDE_WASH, "Wide Wash", TextureKind::Shape, stock::wide_wash),
    BrushTexture::new(WASH_BLOB, "Wash Blob", TextureKind::Shape, stock::wash_blob),
    BrushTexture::new(WASH_PATCH, "Wash Patch", TextureKind::Shape, stock::wash_patch),
    BrushTexture::new(SCRIBBLE_BALL, "Scribble Ball", TextureKind::Shape, stock::scribble_ball),
    BrushTexture::new(super::PLAIN_GRAIN, "Plain", TextureKind::Grain, plain),
    BrushTexture::new("tooncraft.texture.grain.paper", "Paper", TextureKind::Grain, paper),
    BrushTexture::new("tooncraft.texture.grain.canvas", "Woven", TextureKind::Grain, woven),
    BrushTexture::new("tooncraft.texture.grain.noise", "Noise", TextureKind::Grain, noise),
    BrushTexture::new("tooncraft.texture.grain.fibre", "Fibre", TextureKind::Grain, fibre),
    BrushTexture::new("tooncraft.texture.grain.sponge", "Sponge", TextureKind::Grain, sponge),
    BrushTexture::new("tooncraft.texture.grain.hatching", "Hatching", TextureKind::Grain, hatching),
    BrushTexture::new("tooncraft.texture.grain.stipple", "Stipple", TextureKind::Grain, stipple),
    BrushTexture::new("tooncraft.texture.grain.clouds", "Clouds", TextureKind::Grain, clouds),
    BrushTexture::new(FINE_NOISE, "Fine Noise", TextureKind::Grain, stock::fine_noise),
    BrushTexture::new(DARK_SPECKLE, "Dark Speckle", TextureKind::Grain, stock::dark_speckle),
    BrushTexture::new(SKETCH_PAPER, "Sketch Paper", TextureKind::Grain, stock::sketch_paper),
    BrushTexture::new(FIBRE_MAT, "Fibre Mat", TextureKind::Grain, stock::fibre_mat),
    BrushTexture::new(FLAKES, "Flakes", TextureKind::Grain, stock::flakes),
    BrushTexture::new(COLD_PRESS, "Cold Press", TextureKind::Grain, stock::cold_press),
    BrushTexture::new(RAG_PAPER, "Rag Paper", TextureKind::Grain, stock::rag_paper),
    BrushTexture::new(MOTTLED_PAPER, "Mottled Paper", TextureKind::Grain, stock::mottled_paper),
    BrushTexture::new(FINE_WEAVE, "Fine Weave", TextureKind::Grain, stock::fine_weave),
    BrushTexture::new(BASKET_WEAVE, "Basket Weave", TextureKind::Grain, stock::basket_weave),
    BrushTexture::new(GAUZE, "Gauze", TextureKind::Grain, stock::gauze),
    BrushTexture::new(CHECKER, "Checker", TextureKind::Grain, stock::checker),
    BrushTexture::new(PLUS, "Plus", TextureKind::Grain, stock::plus),
    BrushTexture::new(DOT_GRID, "Dot Grid", TextureKind::Grain, stock::dot_grid),
    BrushTexture::new(COLUMNS, "Columns", TextureKind::Grain, stock::columns),
    BrushTexture::new(ROWS, "Rows", TextureKind::Grain, stock::rows),
];

/// The pictures taken in from other files (an imported brush's shape), added while the app runs
/// and kept for as long as it does.
static IMPORTED: RwLock<Vec<&'static BrushTexture>> = RwLock::new(Vec::new());

/// The longest side an imported shape is drawn from (larger ones are scaled down), and an
/// imported grain's.
pub const MAX_IMPORTED_SIDE: usize = 512;
pub const MAX_IMPORTED_GRAIN: usize = 1024;

fn no_pixels() -> Vec<u8> {
    Vec::new()
}

/// Our own pictures, shapes first.
pub fn all() -> &'static [BrushTexture] {
    &TEXTURES
}

/// The imported pictures, oldest first.
pub fn imported() -> Vec<&'static BrushTexture> {
    IMPORTED.read().map(|v| v.clone()).unwrap_or_default()
}

/// The pictures of one kind: ours, then the imported ones.
pub fn of_kind(kind: TextureKind) -> impl Iterator<Item = &'static BrushTexture> {
    TEXTURES.iter().chain(imported()).filter(move |t| t.kind == kind)
}

/// The picture of `id`, if it is one of ours or was imported.
pub fn find(id: &str) -> Option<&'static BrushTexture> {
    TEXTURES.iter().find(|t| t.id == id).or_else(|| imported().into_iter().find(|t| t.id == id))
}

/// Takes in a picture of `side` × `side` grey values (white = paint) as `id`, named `name`; the
/// picture already taken in under that id if there is one. None when the values don't fill the
/// square.
pub fn import(id: &str, name: &str, kind: TextureKind, side: usize, pixels: Vec<u8>) -> Option<&'static BrushTexture> {
    if side == 0 || pixels.len() != side * side {
        return None;
    }
    if let Some(t) = find(id) {
        return Some(t);
    }
    let mut list = IMPORTED.write().ok()?;
    if let Some(t) = list.iter().find(|t| t.id == id) {
        return Some(t);
    }
    let texture: &'static BrushTexture = Box::leak(Box::new(BrushTexture {
        id: Box::leak(id.to_owned().into_boxed_str()),
        name: Box::leak(name.to_owned().into_boxed_str()),
        kind,
        make: no_pixels,
        pixels: OnceLock::from(pixels),
        source: None,
    }));
    list.push(texture);
    Some(texture)
}

/// Takes in a picture of `width` × `height` grey values (white = paint) as `id`, named `name`,
/// keeping it as it came (to be written out so) and drawing from a square made of it: a shape
/// centred on clear, a grain stretched over it so it still repeats; scaled down to at most
/// [`MAX_IMPORTED_SIDE`] (a grain [`MAX_IMPORTED_GRAIN`]). The picture already taken in under that
/// id if there is one. None when the values don't fill the size.
pub fn import_picture(
    id: &str,
    name: &str,
    kind: TextureKind,
    width: usize,
    height: usize,
    grey: Vec<u8>,
) -> Option<&'static BrushTexture> {
    if width == 0 || height == 0 || grey.len() != width.checked_mul(height)? {
        return None;
    }
    if let Some(t) = find(id) {
        return Some(t);
    }
    let (side, pixels) = match kind {
        TextureKind::Shape => squared(width, height, &grey)?,
        TextureKind::Grain => stretched(width, height, &grey, MAX_IMPORTED_GRAIN)?,
    };
    let mut list = IMPORTED.write().ok()?;
    if let Some(t) = list.iter().find(|t| t.id == id) {
        return Some(t);
    }
    debug_assert_eq!(pixels.len(), side * side);
    let source = (width != side || height != side).then_some((width, height, grey));
    let texture: &'static BrushTexture = Box::leak(Box::new(BrushTexture {
        id: Box::leak(id.to_owned().into_boxed_str()),
        name: Box::leak(name.to_owned().into_boxed_str()),
        kind,
        make: no_pixels,
        pixels: OnceLock::from(pixels),
        source,
    }));
    list.push(texture);
    Some(texture)
}

/// Whether `id` is a picture taken in from another file (one that can be deleted; our own can't).
pub fn is_imported(id: &str) -> bool {
    IMPORTED.read().is_ok_and(|v| v.iter().any(|t| t.id == id))
}

/// Lets go of the imported picture `id` (deleted): it no longer lists or is found. True when there
/// was one. (A brush still holding it draws on with it until it next takes a picture.)
pub fn forget(id: &str) -> bool {
    let Ok(mut list) = IMPORTED.write() else { return false };
    let before = list.len();
    list.retain(|t| t.id != id);
    list.len() != before
}

/// A picture of `width` × `height` grey values stretched over a square of its larger side, at
/// most `most` across (taking the nearest value); its side and values.
fn stretched(width: usize, height: usize, grey: &[u8], most: usize) -> Option<(usize, Vec<u8>)> {
    if width == 0 || height == 0 || grey.len() != width * height {
        return None;
    }
    let out = width.max(height).min(most.max(1));
    let mut pixels = Vec::with_capacity(out * out);
    for j in 0..out {
        let y = (j * height / out).min(height - 1);
        for i in 0..out {
            let x = (i * width / out).min(width - 1);
            pixels.push(grey.get(y * width + x).copied().unwrap_or(0));
        }
    }
    Some((out, pixels))
}

/// A picture of `width` × `height` grey values made square (centred on clear) and scaled down
/// to at most [`MAX_IMPORTED_SIDE`] by averaging; its side and values.
pub fn squared(width: usize, height: usize, grey: &[u8]) -> Option<(usize, Vec<u8>)> {
    if width == 0 || height == 0 || grey.len() != width * height {
        return None;
    }
    let side = width.max(height);
    let (ox, oy) = ((side - width) / 2, (side - height) / 2);
    let at = |x: usize, y: usize| -> f32 {
        if x < ox || y < oy || x >= ox + width || y >= oy + height {
            return 0.0;
        }
        grey.get((y - oy) * width + (x - ox)).map_or(0.0, |v| f32::from(*v))
    };
    let out = side.min(MAX_IMPORTED_SIDE);
    let scale = side as f32 / out as f32;
    let mut pixels = Vec::with_capacity(out * out);
    for j in 0..out {
        let (y0, y1) = ((j as f32 * scale) as usize, (((j + 1) as f32 * scale).ceil() as usize).max(1));
        for i in 0..out {
            let (x0, x1) = ((i as f32 * scale) as usize, (((i + 1) as f32 * scale).ceil() as usize).max(1));
            let (mut sum, mut n) = (0.0, 0.0);
            for y in y0..y1.min(side) {
                for x in x0..x1.min(side) {
                    sum += at(x, y);
                    n += 1.0;
                }
            }
            pixels.push(if n > 0.0 { (sum / n).round().clamp(0.0, 255.0) as u8 } else { 0 });
        }
    }
    Some((out, pixels))
}

/// The widest or tallest picture the textures sheet's "+" keeps: larger ones are shrunk to fit,
/// their proportions kept.
pub const MOST_TAKEN_SIDE: usize = 1024;

/// How a picture taken in by the textures sheet's "+" holds its colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureKind {
    /// Colour with transparency: where it is opaque paints (its colours play no part).
    ColourAlpha,
    /// Colour, opaque: its brightness paints (white fully).
    Colour,
    /// Grey with transparency: its grey over black.
    GreyAlpha,
    /// Grey: as it is.
    Grey,
}

/// A picture taken in by the textures sheet's "+" as a brush's picture: `width` × `height` RGBA
/// values (row by row; grey ones with the grey in each colour) made grey, white = paint, as
/// [`PictureKind`] says, then shrunk to fit [`MOST_TAKEN_SIDE`] (by averaging) when it is that wide
/// or tall. Its width, height and grey values; none when the values don't fill the size.
pub fn picture_grey(width: usize, height: usize, rgba: &[u8], kind: PictureKind) -> Option<(usize, usize, Vec<u8>)> {
    if width == 0 || height == 0 || rgba.len() != width.checked_mul(height)?.checked_mul(4)? {
        return None;
    }
    // sRGB to linear light, its brightness (white at D50) and back with a gamma of 2.2
    let linear = |c: u8| {
        let c = f32::from(c) / 255.0;
        if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let grey: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, a]| {
            let v = match kind {
                PictureKind::ColourAlpha => f32::from(a) / 255.0,
                PictureKind::Colour => {
                    let y = 0.222_5 * linear(r) + 0.716_9 * linear(g) + 0.060_6 * linear(b);
                    y.clamp(0.0, 1.0).powf(1.0 / 2.2)
                }
                PictureKind::GreyAlpha => f32::from(r) / 255.0 * f32::from(a) / 255.0,
                PictureKind::Grey => f32::from(r) / 255.0,
            };
            (v * 255.0).round().clamp(0.0, 255.0) as u8
        })
        .collect();
    let longest = width.max(height);
    if longest < MOST_TAKEN_SIDE {
        return Some((width, height, grey));
    }
    // fitted into the square, each side cut to a whole pixel
    let scale = MOST_TAKEN_SIDE as f64 / longest as f64;
    let (w, h) = (((width as f64 * scale) as usize).max(1), ((height as f64 * scale) as usize).max(1));
    let mut out = Vec::with_capacity(w * h);
    for j in 0..h {
        let (y0, y1) = (j * height / h, ((j + 1) * height).div_ceil(h).min(height));
        for i in 0..w {
            let (x0, x1) = (i * width / w, ((i + 1) * width).div_ceil(w).min(width));
            let (mut sum, mut n) = (0u64, 0u64);
            for y in y0..y1.max(y0 + 1).min(height) {
                for x in x0..x1.max(x0 + 1).min(width) {
                    sum += u64::from(grey.get(y * width + x).copied().unwrap_or(0));
                    n += 1;
                }
            }
            out.push((sum + n / 2).checked_div(n).map_or(0, |v| v.min(255) as u8));
        }
    }
    Some((w, h, out))
}

/// The picture a brush's `id` names, or the kind's first (a hard round, a plain grain) for one we
/// don't have.
pub fn find_or_default(id: &str, kind: TextureKind) -> &'static BrushTexture {
    match find(id).filter(|t| t.kind == kind) {
        Some(t) => t,
        None => TEXTURES.iter().find(|t| t.kind == kind).unwrap_or(&TEXTURES[0]),
    }
}

// ---- drawing them ----

/// A picture from `f(x, y)` over 0..1 each way (pixel centres), values clamped to 0..1.
fn field(f: impl Fn(f32, f32) -> f32) -> Vec<u8> {
    let n = SIDE;
    (0..n * n)
        .map(|k| {
            let (i, j) = (k % n, k / n);
            let v = f((i as f32 + 0.5) / n as f32, (j as f32 + 0.5) / n as f32);
            (if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 } * 255.0).round() as u8
        })
        .collect()
}

/// Distance from the middle, 1 at the inscribed circle.
fn radius(x: f32, y: f32) -> f32 {
    ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt() * 2.0
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A lattice point hashed to 0..1.
fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h =
        (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 0x00ff_ffff as f32
}

/// Value noise on a lattice repeating every `period` cells, so it tiles.
fn value_noise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (smooth(x - xi as f32), smooth(y - yi as f32));
    let p = period.max(1);
    let at = |i: i32, j: i32| hash(i.rem_euclid(p), j.rem_euclid(p), seed);
    let top = at(xi, yi) + (at(xi + 1, yi) - at(xi, yi)) * fx;
    let bottom = at(xi, yi + 1) + (at(xi + 1, yi + 1) - at(xi, yi + 1)) * fx;
    top + (bottom - top) * fy
}

/// Value noise in `octaves` layers, each twice as fine as the last.
fn fbm(x: f32, y: f32, period: i32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut f) = (0.0, 0.5, 0.0, 1.0f32);
    for o in 0..octaves {
        sum += amp * value_noise(x * f, y * f, period * f as i32, seed.wrapping_add(o * 7919));
        norm += amp;
        amp *= 0.5;
        f *= 2.0;
    }
    sum / norm
}

fn contrast(v: f32, k: f32) -> f32 {
    ((v - 0.5) * k + 0.5).clamp(0.0, 1.0)
}

/// Points (x, y, radius) spread by a hash, inside the middle of the square.
fn spots(seed: u32, count: i32, spread: f32, size: (f32, f32)) -> Vec<(f32, f32, f32)> {
    (0..count)
        .map(|k| {
            let a = hash(k, 0, seed) * TAU;
            let d = hash(k, 1, seed).sqrt() * spread;
            (0.5 + a.cos() * d, 0.5 + a.sin() * d, size.0 + hash(k, 2, seed) * (size.1 - size.0))
        })
        .collect()
}

fn hard_round() -> Vec<u8> {
    let edge = 1.0 / SIDE as f32;
    field(|x, y| ((1.0 - radius(x, y)) / (2.0 * edge) + 0.5).clamp(0.0, 1.0))
}

fn soft_round() -> Vec<u8> {
    field(|x, y| smooth(1.0 - radius(x, y)))
}

fn mist() -> Vec<u8> {
    field(|x, y| {
        let r = radius(x, y);
        (-(r * r) * 4.5).exp() * smooth((1.0 - r) * 6.0)
    })
}

fn chalk() -> Vec<u8> {
    field(|x, y| {
        let n = fbm(x * 10.0, y * 10.0, 10, 3, 11);
        let edge = smooth((1.0 - radius(x, y) + (n - 0.5) * 0.3) * 5.0);
        let speck = smooth((fbm(x * 40.0, y * 40.0, 40, 2, 13) - 0.32) * 6.0);
        edge * speck
    })
}

fn charcoal() -> Vec<u8> {
    field(|x, y| {
        let n = fbm(x * 6.0, y * 6.0, 6, 4, 31);
        let block = 1.0 - ((x - 0.5).abs() * 2.2).max((y - 0.5).abs() * 2.0);
        let edge = smooth((block - 0.1 + (n - 0.5) * 0.4) * 5.0);
        edge * contrast(fbm(x * 30.0, y * 18.0, 30, 3, 37), 1.7).max(0.2)
    })
}

fn bristles() -> Vec<u8> {
    field(|x, y| {
        let across = (x - 0.5).abs() * 2.0;
        let along = (y - 0.5).abs() * 2.0;
        let hairs = 0.5 + 0.5 * (x * 70.0 + fbm(x * 8.0, y * 2.0, 8, 2, 5) * 5.0).sin();
        let body = smooth((1.0 - across) * 4.0) * smooth((1.0 - along) * 2.5);
        body * (0.3 + 0.7 * hairs)
    })
}

fn flat_tip() -> Vec<u8> {
    field(|x, y| {
        let across = (x - 0.5).abs() * 2.0;
        let along = (y - 0.5).abs() * 2.0;
        smooth((1.0 - across) * 3.0) * smooth((1.0 - along * 3.5) * 4.0)
    })
}

fn splatter() -> Vec<u8> {
    let drops = spots(41, 24, 0.42, (0.015, 0.09));
    field(move |x, y| {
        drops.iter().fold(0.0f32, |acc, &(cx, cy, r)| {
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / r;
            acc.max(smooth((1.0 - d) * 3.0))
        })
    })
}

fn speckle() -> Vec<u8> {
    let dots = spots(57, 60, 0.45, (0.008, 0.025));
    field(move |x, y| {
        dots.iter().fold(0.0f32, |acc, &(cx, cy, r)| {
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / r;
            acc.max(smooth((1.0 - d) * 2.0) * 0.85)
        })
    })
}

fn square() -> Vec<u8> {
    let edge = 2.0 / SIDE as f32;
    field(|x, y| {
        let d = 1.0 - ((x - 0.5).abs() * 2.0).max((y - 0.5).abs() * 2.0);
        ((d - 0.05) / edge).clamp(0.0, 1.0)
    })
}

fn leaf() -> Vec<u8> {
    field(|x, y| {
        let (u, v) = ((x - 0.5) * 2.0, (y - 0.5) * 2.0);
        let t = ((v + 0.9) / 1.6).clamp(0.0, 1.0);
        let width = 0.5 * (t * PI).sin().powf(0.8);
        let blade = smooth((width - u.abs()) * 30.0) * if v < 0.7 { 1.0 } else { 0.0 };
        let vein = 1.0 - 0.45 * smooth((0.02 - u.abs()) * 60.0);
        blade * vein
    })
}

fn star() -> Vec<u8> {
    field(|x, y| {
        let (u, v) = (x - 0.5, y - 0.5);
        let a = v.atan2(u) + PI / 2.0;
        let r = (u * u + v * v).sqrt() * 2.0;
        // five points: the outline swings between the points and the hollows
        let k = (a * 5.0 / TAU).rem_euclid(1.0);
        let tri = (k - 0.5).abs() * 2.0;
        let outline = 0.42 + 0.53 * tri;
        smooth((outline - r) * 60.0)
    })
}

fn plain() -> Vec<u8> {
    vec![255]
}

fn paper() -> Vec<u8> {
    field(|x, y| {
        let fine = fbm(x * 64.0, y * 64.0, 64, 3, 101);
        let broad = fbm(x * 8.0, y * 8.0, 8, 3, 103);
        contrast(0.55 + (fine - 0.5) * 1.2 + (broad - 0.5) * 0.5, 1.4)
    })
}

fn woven() -> Vec<u8> {
    field(|x, y| {
        let n = 48.0;
        let (cx, cy) = ((x * n).floor() as i32, (y * n).floor() as i32);
        let (fx, fy) = ((x * n).fract(), (y * n).fract());
        // threads over and under by turns
        let over = (cx + cy).rem_euclid(2) == 0;
        let thread = if over { (fy * PI).sin() } else { (fx * PI).sin() };
        let n2 = fbm(x * 96.0, y * 96.0, 96, 2, 111);
        (0.35 + 0.6 * thread.powf(0.6)) * (0.8 + 0.4 * n2)
    })
}

fn noise() -> Vec<u8> {
    let n = SIDE as i32;
    let mut out = Vec::with_capacity(SIDE * SIDE);
    for j in 0..n {
        for i in 0..n {
            out.push((hash(i, j, 131) * 255.0).round() as u8);
        }
    }
    out
}

fn fibre() -> Vec<u8> {
    field(|x, y| {
        let streak = fbm(x * 4.0, y * 96.0, 4, 3, 141);
        let fine = fbm(x * 32.0, y * 128.0, 32, 2, 143);
        contrast(0.5 + (streak - 0.5) * 1.3 + (fine - 0.5) * 0.6, 1.6)
    })
}

fn sponge() -> Vec<u8> {
    field(|x, y| {
        // the distance to the nearest of a few hashed points per cell: holes in a foam
        let n = 12;
        let (px, py) = (x * n as f32, y * n as f32);
        let (cx, cy) = (px.floor() as i32, py.floor() as i32);
        let mut best = f32::MAX;
        for dj in -1..=1 {
            for di in -1..=1 {
                let (i, j) = (cx + di, cy + dj);
                let (wi, wj) = (i.rem_euclid(n), j.rem_euclid(n));
                let fx = i as f32 + hash(wi, wj, 151);
                let fy = j as f32 + hash(wi, wj, 153);
                best = best.min(((px - fx).powi(2) + (py - fy).powi(2)).sqrt());
            }
        }
        smooth((best - 0.25) * 3.0)
    })
}

fn hatching() -> Vec<u8> {
    field(|x, y| {
        let lines = 24.0;
        let t = ((x + y) * lines).fract();
        let wobble = fbm(x * 16.0, y * 16.0, 16, 2, 161);
        let line = smooth(1.0 - ((t - 0.5).abs() * 2.0) * 2.2 + (wobble - 0.5) * 0.6);
        1.0 - line * 0.85
    })
}

fn stipple() -> Vec<u8> {
    field(|x, y| {
        let n = 40;
        let (px, py) = (x * n as f32, y * n as f32);
        let (cx, cy) = (px.floor() as i32, py.floor() as i32);
        let mut v = 1.0f32;
        for dj in -1..=1 {
            for di in -1..=1 {
                let (i, j) = (cx + di, cy + dj);
                let (wi, wj) = (i.rem_euclid(n), j.rem_euclid(n));
                let fx = i as f32 + 0.2 + 0.6 * hash(wi, wj, 171);
                let fy = j as f32 + 0.2 + 0.6 * hash(wi, wj, 173);
                let r = 0.12 + 0.18 * hash(wi, wj, 175);
                let d = ((px - fx).powi(2) + (py - fy).powi(2)).sqrt();
                v = v.min(smooth((d - r) * 8.0));
            }
        }
        v
    })
}

fn clouds() -> Vec<u8> {
    field(|x, y| contrast(fbm(x * 4.0, y * 4.0, 4, 5, 181), 1.5))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_taken_in_is_made_grey_by_its_transparency_or_brightness_and_fitted() {
        // red, half-clear blue, clear white, opaque white
        let px = [255, 0, 0, 255, 0, 0, 255, 128, 255, 255, 255, 0, 255, 255, 255, 255];
        let alpha = picture_grey(2, 2, &px, PictureKind::ColourAlpha).unwrap();
        assert_eq!(alpha, (2, 2, vec![255, 128, 0, 255]));
        // opaque: by brightness in a gamma of 2.2 (white white, black black, sRGB 128 near 127)
        let opaque = [255, 255, 255, 255, 0, 0, 0, 255, 128, 128, 128, 255, 0, 255, 0, 255];
        let (_, _, g) = picture_grey(2, 2, &opaque, PictureKind::Colour).unwrap();
        assert_eq!((g[0], g[1]), (255, 0));
        assert!((125..=129).contains(&g[2]), "{}", g[2]);
        assert!(g[3] > 200, "green is bright: {}", g[3]);
        // grey: as it is; grey with transparency over black
        assert_eq!(picture_grey(1, 1, &[200, 200, 200, 255], PictureKind::Grey).unwrap().2, vec![200]);
        assert_eq!(picture_grey(1, 1, &[200, 200, 200, 128], PictureKind::GreyAlpha).unwrap().2, vec![100]);
        // under 1024 a side it keeps its size; 2048 × 1000 halves to 1024 × 500, averaged
        assert_eq!(picture_grey(1023, 1, &[255; 1023 * 4], PictureKind::Grey).unwrap().0, 1023);
        let mut big = vec![0u8; 2048 * 1000 * 4];
        for (k, p) in big.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = if k % 2 == 0 { 255 } else { 0 };
            p.copy_from_slice(&[v, v, v, 255]);
        }
        let (w, h, g) = picture_grey(2048, 1000, &big, PictureKind::Grey).unwrap();
        assert_eq!((w, h), (1024, 500));
        assert!(g.iter().all(|v| (127..=128).contains(v)));
        assert!(picture_grey(2, 2, &[0; 4], PictureKind::Grey).is_none());
    }

    #[test]
    fn an_imported_picture_can_be_let_go_of_and_ours_cant() {
        let id = "test.forget.picture";
        assert!(import_picture(id, "Gone", TextureKind::Grain, 2, 2, vec![255; 4]).is_some());
        assert!(is_imported(id) && find(id).is_some());
        assert!(forget(id));
        assert!(!is_imported(id) && find(id).is_none());
        assert!(!forget(id));
        assert!(!is_imported(super::super::ROUND_SHAPE));
        assert!(!forget(super::super::ROUND_SHAPE));
        assert!(find(super::super::ROUND_SHAPE).is_some());
    }

    #[test]
    fn every_picture_is_drawn_whole_and_named_once() {
        let mut ids = std::collections::HashSet::new();
        for t in all() {
            assert!(ids.insert(t.id), "{} twice", t.id);
            let n = t.side();
            assert!([1, 2, 4, 14, SIDE, 512, 1024].contains(&n), "{}: {n}", t.id);
            assert_eq!(t.pixels().len(), n * n);
            // something to paint, and (for shapes but the whole square's) clear at the corners
            assert!(t.pixels().iter().any(|p| *p > 128), "{}", t.id);
            if t.kind == TextureKind::Shape && ![FULL, PIXEL].contains(&t.id) {
                assert!(t.sample(0.01, 0.01) < 0.05, "{}", t.id);
            }
        }
        assert_eq!(all().iter().filter(|t| t.kind == TextureKind::Shape).count(), 29);
        assert_eq!(all().iter().filter(|t| t.kind == TextureKind::Grain).count(), 25);
    }

    /// The share of `t`'s pixels over half way, and its mean and spread (0..255).
    fn tone(t: &BrushTexture) -> (f32, f32, f32) {
        let px = t.pixels();
        let n = px.len() as f32;
        let over = px.iter().filter(|p| **p > 128).count() as f32 / n;
        let mean = px.iter().map(|p| f32::from(*p)).sum::<f32>() / n;
        let spread = (px.iter().map(|p| (f32::from(*p) - mean).powi(2)).sum::<f32>() / n).sqrt();
        (over, mean, spread)
    }

    #[test]
    fn the_stock_grains_have_their_size_tone_and_spread_and_repeat_seamlessly() {
        // (id, side, mean, spread)
        let grains = [
            (FINE_NOISE, 512, 127.5, 31.65),
            (DARK_SPECKLE, 512, 38.1, 20.2),
            (SKETCH_PAPER, 1024, 98.7, 15.3),
            (FIBRE_MAT, 1024, 116.9, 17.5),
            (FLAKES, 1024, 107.0, 26.7),
            (COLD_PRESS, 1024, 159.9, 4.74),
            (RAG_PAPER, 1024, 156.0, 6.44),
            (MOTTLED_PAPER, 1024, 156.9, 9.76),
            (FINE_WEAVE, 1024, 125.4, 13.8),
            (BASKET_WEAVE, 1024, 113.6, 44.9),
            (GAUZE, 1024, 113.0, 18.7),
        ];
        for (id, side, mean, spread) in grains {
            let t = find(id).unwrap();
            assert_eq!((t.kind, t.side(), t.tile()), (TextureKind::Grain, side, side), "{id}");
            let (_, m, s) = tone(t);
            assert!((m - mean).abs() < 2.0 && (s - spread).abs() < spread * 0.12 + 1.0, "{id}: {m} {s}");
            // across the seam (last column to first, last row to first) no more change than between
            // any neighbours inside (a weave's threads meet at the seam as they do inside)
            let px = t.pixels();
            let at = |i: usize, j: usize| f32::from(px[(j % side) * side + i % side]);
            let step = |a: usize, b: usize, across: bool| -> f32 {
                (0..side)
                    .map(|k| if across { (at(a, k) - at(b, k)).abs() } else { (at(k, a) - at(k, b)).abs() })
                    .sum::<f32>()
                    / side as f32
            };
            for across in [true, false] {
                let inside = (0..side - 1).map(|k| step(k, k + 1, across)).fold(0.0f32, f32::max);
                let seam = step(side - 1, 0, across);
                assert!(seam <= inside * 1.02 + 0.5, "{id}: seam {seam} against {inside}");
            }
        }
        // the dither patterns: one picture pixel a canvas pixel, all or nothing
        for (id, side, on) in [(CHECKER, 2, 2), (PLUS, 4, 6), (DOT_GRID, 2, 1), (COLUMNS, 2, 2), (ROWS, 2, 2)] {
            let t = find(id).unwrap();
            assert_eq!(t.side(), side, "{id}");
            assert_eq!(t.pixels().iter().filter(|p| **p == 255).count(), on, "{id}");
            assert!(t.pixels().iter().all(|p| *p == 0 || *p == 255), "{id}");
            // the two-pixel patterns paint the canvas's first pixel: a line along a row or column
            // lands on the same pixels whichever of them it is
            if side == 2 {
                assert_eq!(t.pixels()[0], 255, "{id}");
            }
            for j in 0..side * 3 {
                for i in 0..side * 3 {
                    let v = t.sample((i as f32 + 0.5) / side as f32, (j as f32 + 0.5) / side as f32);
                    assert!(v == 0.0 || v == 1.0, "{id} at {i}, {j}: {v}");
                    assert_eq!(v, f32::from(t.pixels()[(j % side) * side + i % side]) / 255.0);
                }
            }
        }
    }

    #[test]
    fn the_stock_shapes_cover_their_share_in_their_proportions() {
        // (id, the stamp's width and height as shares of the square, share painted of that box,
        // mean grey there)
        let shapes = [
            (CHALK_SCRUB, (0.893, 1.0), 0.3233, 79.3),
            (CHALK_HAZE, (1.0, 0.941), 0.1724, 44.7),
            (DABBED_STICK, (1.0, 1.0), 0.2348, 58.7),
            (WAX_STICK, (0.479, 1.0), 0.4466, 104.5),
            (WAX_BLOB, (0.897, 1.0), 0.4669, 116.2),
            (DRY_SCRUB, (1.0, 1.0), 0.0974, 24.9),
            (BRISTLE_ROWS, (1.0, 0.882), 0.4167, 84.6),
            (SWIRL, (1.0, 1.0), 0.393, 92.0),
            (PEBBLE, (0.9, 1.0), 0.1936, 45.6),
            (WIDE_WASH, (1.0, 0.658), 0.6835, 147.5),
            (WASH_BLOB, (1.0, 0.633), 0.6151, 121.4),
            (WASH_PATCH, (1.0, 0.711), 0.6738, 148.0),
            (SCRIBBLE_BALL, (1.0, 0.977), 0.4367, 99.0),
        ];
        for (id, (w, h), share, mean) in shapes {
            let t = find(id).unwrap();
            assert_eq!((t.kind, t.side()), (TextureKind::Shape, 512), "{id}");
            let (over, m, _) = tone(t);
            assert!((over - share * w * h).abs() < 0.02, "{id}: {over} against {}", share * w * h);
            assert!((m - mean * w * h).abs() < 3.0, "{id}: {m} against {}", mean * w * h);
            // nothing past its box
            let px = t.pixels();
            for (j, row) in px.chunks(512).enumerate() {
                for (i, p) in row.iter().enumerate() {
                    let (x, y) = ((i as f32 + 0.5) / 512.0, (j as f32 + 0.5) / 512.0);
                    if (x - 0.5).abs() > w / 2.0 + 0.01 || (y - 0.5).abs() > h / 2.0 + 0.06 {
                        assert_eq!(*p, 0, "{id} at {i}, {j}");
                    }
                }
            }
        }
        // the rounds: the firm one solid to 40 % of its radius, then fading out to its edge
        let firm = find(FIRM_ROUND).unwrap();
        assert!(firm.sample(0.5, 0.5) > 0.99 && firm.sample(0.5 + 0.19, 0.5) > 0.98);
        assert!((firm.sample(0.5 + 0.35, 0.5) - 0.5).abs() < 0.03);
        assert!(firm.sample(0.999, 0.5) < 0.01);
        // the whole square's, and the pixel disc inscribed in 14 pixels
        assert!(find(FULL).unwrap().pixels().iter().all(|p| *p == 255));
        let disc = find(PIXEL_DISC).unwrap();
        assert_eq!(disc.pixels().iter().filter(|p| **p == 255).count(), 156);
        assert!(disc.pixels().iter().all(|p| *p == 0 || *p == 255));
    }

    /// Writes each of our pictures as a grey PGM file into the folder `TEXTURES_OUT` names, to look
    /// at them: `TEXTURES_OUT=dir cargo test -p tooncraft-engine --lib write_pictures -- --ignored`.
    #[test]
    #[ignore]
    fn write_pictures() {
        let Ok(dir) = std::env::var("TEXTURES_OUT") else { return };
        std::fs::create_dir_all(&dir).unwrap();
        for t in all() {
            let n = t.side();
            let mut out = format!("P5 {n} {n} 255 ").into_bytes();
            out.extend_from_slice(t.pixels());
            std::fs::write(std::path::Path::new(&dir).join(format!("{}.pgm", t.id)), out).unwrap();
        }
    }

    /// Each stock picture is drawn the first time a brush needs it (a stroke, a preview): how long
    /// that takes, each and all, in this build (`--nocapture` prints them).
    #[test]
    fn the_stock_pictures_draw_in_good_time() {
        let mut total = 0.0;
        let mut slowest = (0.0, "");
        for t in all() {
            let started = std::time::Instant::now();
            let px = (t.make)();
            let took = started.elapsed().as_secs_f64();
            assert_eq!(px.len(), t.pixels().len(), "{}", t.id);
            total += took;
            if took > slowest.0 {
                slowest = (took, t.id);
            }
            println!("{:>8.1} ms  {}", took * 1000.0, t.id);
        }
        println!("all {:.2} s, the slowest {} ({:.0} ms)", total, slowest.1, slowest.0 * 1000.0);
        // generous for a loaded machine: none a second and a half, all ten seconds
        assert!(slowest.0 < 1.5 && total < 10.0, "{total} s, {slowest:?}");
    }

    #[test]
    fn a_one_pixel_shape_paints_its_square_and_nothing_past_it() {
        let px = find(PIXEL).unwrap();
        assert_eq!((px.kind, px.side()), (TextureKind::Shape, 1));
        assert_eq!((px.sample(0.5, 0.5), px.sample(0.0, 1.0), px.sample(0.99, 0.01)), (1.0, 1.0, 1.0));
        assert_eq!((px.sample(1.01, 0.5), px.sample(0.5, -0.01), px.sample(f32::NAN, 0.5)), (0.0, 0.0, 0.0));
        // a one-pixel grain still covers everything
        assert_eq!(find_or_default(PLAIN_GRAIN, TextureKind::Grain).sample(7.5, -3.0), 1.0);
    }

    #[test]
    fn shapes_are_clear_outside_and_grains_repeat() {
        let round = find_or_default(super::super::ROUND_SHAPE, TextureKind::Shape);
        assert!(round.sample(0.5, 0.5) > 0.99);
        assert_eq!(round.sample(1.5, 0.5), 0.0);
        let paper = find_or_default("tooncraft.texture.grain.paper", TextureKind::Grain);
        assert!((paper.sample(0.3, 0.7) - paper.sample(1.3, -0.3)).abs() < 1e-4);
        assert_eq!(find_or_default("someone.else", TextureKind::Grain).sample(0.2, 0.2), 1.0);
        assert_eq!(round.sample(f32::NAN, 0.5), 0.0);
    }
}
