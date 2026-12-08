//! Liquify: a pixel layer pushed, twirled, pinched and expanded under a brush.
//!
//! What the brush does is kept as a map of offsets over the layer's pixels: each pixel of the map
//! says where in the layer the picture shown there comes from (its own place plus the offset). The
//! map starts at nothing (the layer as it is). A stroke changes the map one piece at a time: each
//! piece runs from one place of the pen to the next and lays square marks along it, a quarter of a
//! pixel apart and as wide as the brush, the last mark over a pixel saying what happens there. How
//! much a pixel moves falls off smoothly with its distance from the piece, by the strength and the
//! pen's pressure:
//!
//! - **Push** drags the picture along the way the brush goes, by four fifths of the distance the
//!   piece has run past it, a little less for each mark;
//! - **Twirl Right** and **Twirl Left** turn the picture round each mark, clockwise and the other
//!   way on the screen, by a small angle each time;
//! - **Pinch** and **Expand** draw the picture in toward each mark or push it out from it;
//! - **Reconstruct** takes the offsets back toward nothing.
//!
//! Every change but Reconstruct's is a move of where the picture is read from, laid on what the
//! map said before (read between its pixels), so moves add up the way the picture went. The layer
//! is drawn through the map (its offsets scaled by the intensity, nearest or between pixels), and
//! a selection keeps all of it inside: an offset is kept only as far as the place it reads from is
//! selected. Offsets are kept to a ten-thousandth of a pixel.

use std::f32::consts::PI;
use std::sync::Arc;

use crate::geom::{IRect, Vec2};
use crate::raster::{Raster, TILE};
use crate::transform::sample;

/// Offsets are kept as whole ten-thousandths of a pixel.
pub const FIXED: f32 = 10_000.0;

/// The brush's sizes (pixels of the layer) and the size it starts at.
pub const MIN_SIZE: f32 = 1.0;
pub const MAX_SIZE: f32 = 512.0;
pub const DEFAULT_SIZE: f32 = 180.0;

/// How far Push carries the picture for each pixel the brush runs past it, and how much less
/// each further mark of a piece carries.
pub const PUSH_GAIN: f32 = 0.8;
pub const PUSH_DECAY: f32 = 0.9985;
/// The turn a twirl gives at full strength under the middle of the brush (radians a mark).
pub const TWIRL_TURN: f32 = 0.015 * PI;
/// How far Pinch and Expand move the picture: this share of the brush's size, by the strength
/// where it is and by its distance from the middle.
pub const PINCH_GAIN: f32 = 0.008;

/// Marks a pixel of a piece's length, and at most this many to a piece.
pub const MARKS_PER_PIXEL: f32 = 4.0;
pub const MAX_MARKS: u32 = 3000;
/// A stretch of the pen's way is cut into pieces about a third of the brush long (of a brush at
/// least this big), at most this many.
pub const PIECE_BRUSH: f32 = 12.0;
pub const MAX_PIECES: u32 = 10;
/// The pixels round a piece's ends that it may change, beyond the brush.
pub const PIECE_MARGIN: f32 = 2.0;

/// While the pen rests, the twirls, Pinch and Expand go on working this often (seconds), once
/// the pen has been still this long.
pub const REPEAT_EVERY: f64 = 1.0 / 60.0;
pub const REPEAT_AFTER: f64 = 1.3 / 60.0;

/// What the brush does to the picture under it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LiquifyMode {
    #[default]
    Push,
    TwirlRight,
    TwirlLeft,
    Pinch,
    Expand,
    Reconstruct,
}

impl LiquifyMode {
    /// In the order the popover lists them (their numbers in the settings).
    pub const ALL: [LiquifyMode; 6] = [
        LiquifyMode::Push,
        LiquifyMode::TwirlRight,
        LiquifyMode::TwirlLeft,
        LiquifyMode::Pinch,
        LiquifyMode::Expand,
        LiquifyMode::Reconstruct,
    ];

    pub fn raw(self) -> u32 {
        match self {
            LiquifyMode::Push => 0,
            LiquifyMode::TwirlRight => 1,
            LiquifyMode::TwirlLeft => 2,
            LiquifyMode::Pinch => 3,
            LiquifyMode::Expand => 4,
            LiquifyMode::Reconstruct => 5,
        }
    }

    /// The mode numbered `raw`; Push for any other number.
    pub fn from_raw(raw: u32) -> LiquifyMode {
        LiquifyMode::ALL.get(raw as usize).copied().unwrap_or_default()
    }

    pub fn label(self) -> &'static str {
        match self {
            LiquifyMode::Push => "Push",
            LiquifyMode::TwirlRight => "Twirl Right",
            LiquifyMode::TwirlLeft => "Twirl Left",
            LiquifyMode::Pinch => "Pinch",
            LiquifyMode::Expand => "Expand",
            LiquifyMode::Reconstruct => "Reconstruct",
        }
    }

    /// Whether it goes on working while the pen rests (a still pen pushes and restores nothing).
    pub fn repeats(self) -> bool {
        matches!(self, LiquifyMode::TwirlRight | LiquifyMode::TwirlLeft | LiquifyMode::Pinch | LiquifyMode::Expand)
    }

    /// The mode as it works on a canvas shown mirrored one way: the twirls trade places, so each
    /// still turns the way it says on the screen.
    pub fn mirrored(self) -> LiquifyMode {
        match self {
            LiquifyMode::TwirlRight => LiquifyMode::TwirlLeft,
            LiquifyMode::TwirlLeft => LiquifyMode::TwirlRight,
            other => other,
        }
    }
}

/// How the layer is read through the map: the pixel under each place, or between pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LiquifyFilter {
    Nearest,
    #[default]
    Bilinear,
}

impl LiquifyFilter {
    pub const ALL: [LiquifyFilter; 2] = [LiquifyFilter::Nearest, LiquifyFilter::Bilinear];

    pub fn raw(self) -> u32 {
        match self {
            LiquifyFilter::Nearest => 0,
            LiquifyFilter::Bilinear => 1,
        }
    }

    /// The filter numbered `raw`; Bilinear for any other number.
    pub fn from_raw(raw: u32) -> LiquifyFilter {
        if raw == 0 { LiquifyFilter::Nearest } else { LiquifyFilter::Bilinear }
    }

    pub fn label(self) -> &'static str {
        match self {
            LiquifyFilter::Nearest => "Nearest",
            LiquifyFilter::Bilinear => "Bilinear",
        }
    }

    pub fn nearest(self) -> bool {
        self == LiquifyFilter::Nearest
    }
}

/// The brush a piece is laid with: what it does, its size (pixels of the layer) and strength
/// (0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiquifyBrush {
    pub mode: LiquifyMode,
    pub size: f32,
    pub strength: f32,
}

/// One piece of a stroke: from `a` to `b` (pixels of the layer), the pen's pressure there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub a: Vec2,
    pub b: Vec2,
    pub pressure_a: f32,
    pub pressure_b: f32,
}

/// How many pieces a stretch of `length` pixels is cut into for a brush `size` across.
pub fn piece_count(length: f32, size: f32) -> u32 {
    if !(length.is_finite() && size.is_finite()) {
        return 1;
    }
    let each = size.max(PIECE_BRUSH) / 3.0;
    ((length / each).trunc() as u32).clamp(1, MAX_PIECES)
}

/// A stretch from `a` to `b` cut into its pieces, each keeping the stretch's two pressures.
pub fn pieces(a: Vec2, b: Vec2, pressure_a: f32, pressure_b: f32, size: f32) -> Vec<Piece> {
    let n = piece_count(a.distance(b), size);
    (0..n)
        .map(|i| {
            let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            Piece { a: a.lerp(b, t0), b: a.lerp(b, t1), pressure_a, pressure_b }
        })
        .collect()
}

/// One tile of offsets: `TILE` × `TILE` pairs (x, y), ten-thousandths of a pixel.
type Tile = Vec<[i32; 2]>;

const TILE_PIXELS: usize = (TILE * TILE) as usize;

/// Offsets over a layer's pixels, kept in tiles (only those ever changed); copies share their
/// tiles until changed, so keeping one for each undo step costs little.
#[derive(Clone, Debug)]
pub struct OffsetMap {
    width: u32,
    height: u32,
    cols: u32,
    tiles: Vec<Option<Arc<Tile>>>,
}

impl PartialEq for OffsetMap {
    fn eq(&self, other: &OffsetMap) -> bool {
        self.width == other.width
            && self.height == other.height
            && self.tiles.iter().zip(&other.tiles).all(|(a, b)| match (a, b) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
                (Some(t), None) | (None, Some(t)) => t.iter().all(|v| *v == [0, 0]),
            })
    }
}

fn encode(v: f32) -> i32 {
    let n = (v * FIXED).trunc();
    if n.is_finite() { n.clamp(i32::MIN as f32, i32::MAX as f32) as i32 } else { 0 }
}

fn decode(n: i32) -> f32 {
    n as f32 / FIXED
}

impl OffsetMap {
    /// A map of no offsets over a layer `width` × `height` (at least one pixel each way).
    pub fn new(width: u32, height: u32) -> OffsetMap {
        let (width, height) = (width.max(1), height.max(1));
        let (cols, rows) = (width.div_ceil(TILE), height.div_ceil(TILE));
        OffsetMap { width, height, cols, tiles: vec![None; (cols * rows) as usize] }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn bounds(&self) -> IRect {
        IRect::from_size(self.width, self.height)
    }

    /// Whether no pixel has an offset.
    pub fn is_identity(&self) -> bool {
        self.tiles.iter().flatten().all(|t| t.iter().all(|v| *v == [0, 0]))
    }

    fn slot(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
            return None;
        }
        let (x, y) = (x as u32, y as u32);
        Some((((y / TILE) * self.cols + x / TILE) as usize, ((y % TILE) * TILE + x % TILE) as usize))
    }

    /// Pixel (`x`, `y`)'s offset as kept (ten-thousandths of a pixel); none outside the map.
    pub fn raw(&self, x: i32, y: i32) -> [i32; 2] {
        let Some((t, i)) = self.slot(x, y) else { return [0, 0] };
        self.tiles.get(t).and_then(Option::as_ref).and_then(|tile| tile.get(i)).copied().unwrap_or([0, 0])
    }

    /// Pixel (`x`, `y`)'s offset in pixels.
    pub fn offset(&self, x: i32, y: i32) -> Vec2 {
        let [ox, oy] = self.raw(x, y);
        Vec2::new(decode(ox), decode(oy))
    }

    /// Sets pixel (`x`, `y`)'s offset (kept to a ten-thousandth of a pixel); nothing outside the
    /// map.
    pub fn set(&mut self, x: i32, y: i32, offset: Vec2) {
        self.set_raw(x, y, [encode(offset.x), encode(offset.y)]);
    }

    fn set_raw(&mut self, x: i32, y: i32, v: [i32; 2]) {
        let Some((t, i)) = self.slot(x, y) else { return };
        let Some(slot) = self.tiles.get_mut(t) else { return };
        if slot.is_none() && v == [0, 0] {
            return;
        }
        let tile = Arc::make_mut(slot.get_or_insert_with(|| Arc::new(vec![[0, 0]; TILE_PIXELS])));
        if let Some(p) = tile.get_mut(i) {
            *p = v;
        }
    }

    /// The offset at point `q` (pixels; pixel centres at whole numbers and a half), read between
    /// the four nearest pixels of the map, those off the map left out.
    pub fn smooth(&self, q: Vec2) -> Vec2 {
        if !q.is_finite() {
            return Vec2::ZERO;
        }
        let (fx, fy) = (q.x - 0.5, q.y - 0.5);
        let (ix, iy) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - ix, fy - iy);
        let (ix, iy) = (ix as i32, iy as i32);
        let mut sum = Vec2::ZERO;
        let mut weight = 0.0;
        for (dx, dy, w) in
            [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)]
        {
            if w <= 0.0 || self.slot(ix + dx, iy + dy).is_none() {
                continue;
            }
            sum = sum + self.offset(ix + dx, iy + dy) * w;
            weight += w;
        }
        if weight > 0.0 { sum * (1.0 / weight) } else { Vec2::ZERO }
    }

    /// Every offset back to nothing.
    pub fn clear(&mut self) {
        *self = OffsetMap::new(self.width, self.height);
    }

    /// The pixels a piece laid with a brush `size` across may change: the squares at its two ends
    /// with a little to spare, cut to the map.
    pub fn piece_rect(&self, piece: &Piece, size: f32) -> IRect {
        let reach = size.max(0.0) / 2.0 + PIECE_MARGIN;
        let (a, b) = (piece.a, piece.b);
        if !(a.is_finite() && b.is_finite() && reach.is_finite()) {
            return IRect::EMPTY;
        }
        IRect::new(
            (a.x.min(b.x) - reach).floor() as i32,
            (a.y.min(b.y) - reach).floor() as i32,
            (a.x.max(b.x) + reach).ceil() as i32,
            (a.y.max(b.y) + reach).ceil() as i32,
        )
        .intersect(self.bounds())
    }

    /// Lays one piece of a stroke with `brush`, held inside the selection `mask` (a picture over
    /// the layer whose alpha is how far each pixel is selected) when there is one. Returns the
    /// pixels it may have changed.
    pub fn lay(&mut self, piece: &Piece, brush: &LiquifyBrush, mask: Option<&Raster>) -> IRect {
        let size = brush.size;
        if !(size.is_finite() && size > 0.0 && brush.strength.is_finite()) {
            return IRect::EMPTY;
        }
        let rect = self.piece_rect(piece, size);
        if rect.is_empty() {
            return IRect::EMPTY;
        }
        let marks = Marks::of(piece, size);
        let strength = brush.strength.clamp(0.0, 1.0);
        // every mark reads the map as it was before the piece
        let mut out = Vec::with_capacity(rect.width() as usize * rect.height() as usize);
        for y in rect.y0..rect.y1 {
            for x in rect.x0..rect.x1 {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let new = marks.last_over(p).and_then(|j| self.moved(p, &marks, j, brush.mode, strength, mask));
                out.push(new.map(|v| [encode(v.x), encode(v.y)]));
            }
        }
        let w = rect.width() as usize;
        for (i, v) in out.into_iter().enumerate() {
            if let Some(v) = v {
                self.set_raw(rect.x0 + (i % w) as i32, rect.y0 + (i / w) as i32, v);
            }
        }
        rect
    }

    /// The new offset of the pixel centred at `p` under mark `j` (none: it stays).
    fn moved(
        &self,
        p: Vec2,
        marks: &Marks,
        j: u32,
        mode: LiquifyMode,
        strength: f32,
        mask: Option<&Raster>,
    ) -> Option<Vec2> {
        let half = marks.size / 2.0;
        // how near the piece (not the mark): the brush's fall-off, a smooth step
        let along = marks.b - marks.a;
        let t = ((p - marks.a).dot(along) / along.dot(along).max(1.19e-7)).clamp(0.0, 1.0);
        let r = (p - (marks.a + along * t)).length() / half;
        let g = (1.0 - r).clamp(0.0, 1.0);
        let f = g * g * (3.0 - 2.0 * g);
        if f <= 0.0 {
            return None;
        }
        let pressure = marks.pressure(j);
        let w = f * strength * pressure;
        let centre = marks.centre(j);
        let d = p - centre;
        let shift = match mode {
            LiquifyMode::Reconstruct => {
                let [ox, oy] = self.raw(p.x.floor() as i32, p.y.floor() as i32);
                return Some(Vec2::new(decode(ox), decode(oy)) * (1.0 - w.clamp(0.0, 1.0)));
            }
            LiquifyMode::Push => {
                let k = j as f32;
                marks.direction * (PUSH_GAIN * w * k * PUSH_DECAY.powf(k))
            }
            LiquifyMode::TwirlRight | LiquifyMode::TwirlLeft => {
                let sign = if mode == LiquifyMode::TwirlRight { -1.0 } else { 1.0 };
                let (sin, cos) = (sign * TWIRL_TURN * strength * pressure * f).sin_cos();
                Vec2::new(cos * d.x - sin * d.y, sin * d.x + cos * d.y) - d
            }
            LiquifyMode::Pinch | LiquifyMode::Expand => {
                let len = d.length();
                if len <= 1e-6 {
                    Vec2::ZERO
                } else {
                    let sign = if mode == LiquifyMode::Pinch { 1.0 } else { -1.0 };
                    d * (sign * PINCH_GAIN * w * r * marks.size / len)
                }
            }
        };
        let mut new = self.smooth(p + shift) + shift;
        if let Some(mask) = mask {
            new = new * selected(mask, p + new);
        }
        new.is_finite().then_some(new)
    }
}

/// How far the pixel of `mask` under point `q` is selected (its alpha, 0..1), the nearest edge
/// pixel's past the edge.
fn selected(mask: &Raster, q: Vec2) -> f32 {
    if !q.is_finite() {
        return 0.0;
    }
    let x = (q.x.floor() as i64).clamp(0, i64::from(mask.width()) - 1) as u32;
    let y = (q.y.floor() as i64).clamp(0, i64::from(mask.height()) - 1) as u32;
    f32::from(mask.pixel(x, y)[3]) / 255.0
}

/// The marks of one piece: `count` of them, the j-th (from 1) at `a` + j / count of the way to
/// `b`, each a square `size` across.
struct Marks {
    a: Vec2,
    b: Vec2,
    pressure_a: f32,
    pressure_b: f32,
    count: u32,
    size: f32,
    /// The way the picture is read from: back along the piece, one mark's step long.
    direction: Vec2,
}

impl Marks {
    fn of(piece: &Piece, size: f32) -> Marks {
        let length = piece.a.distance(piece.b);
        let count = ((MARKS_PER_PIXEL * length).max(1.0).trunc() as u32).clamp(1, MAX_MARKS);
        let way = (piece.b - piece.a).normalized_or(Vec2::ZERO);
        let pressure = |p: f32| if p.is_finite() { p.max(0.0) } else { 1.0 };
        Marks {
            a: piece.a,
            b: piece.b,
            pressure_a: pressure(piece.pressure_a),
            pressure_b: pressure(piece.pressure_b),
            count,
            size,
            direction: way * (-length / count as f32),
        }
    }

    fn centre(&self, j: u32) -> Vec2 {
        self.a.lerp(self.b, j as f32 / self.count as f32)
    }

    fn pressure(&self, j: u32) -> f32 {
        let t = j as f32 / self.count as f32;
        (self.pressure_a + (self.pressure_b - self.pressure_a) * t).min(1.0)
    }

    fn covers(&self, j: u32, p: Vec2) -> bool {
        let c = self.centre(j);
        let half = self.size / 2.0;
        p.x >= c.x - half && p.x < c.x + half && p.y >= c.y - half && p.y < c.y + half
    }

    /// The last mark whose square holds point `p`, none when no mark does.
    fn last_over(&self, p: Vec2) -> Option<u32> {
        let n = f64::from(self.count);
        let half = f64::from(self.size) / 2.0;
        // each way, the marks j / n that come near enough: an interval of j
        let mut lo = 1.0f64;
        let mut hi = n;
        for (start, end, at) in [(self.a.x, self.b.x, p.x), (self.a.y, self.b.y, p.y)] {
            let (start, d, at) = (f64::from(start), f64::from(end - start), f64::from(at));
            if d.abs() < 1e-12 {
                if (at - start).abs() > half + 1e-9 {
                    return None;
                }
                continue;
            }
            let (e0, e1) = ((at - half - start) / d * n, (at + half - start) / d * n);
            lo = lo.max(e0.min(e1));
            hi = hi.min(e0.max(e1));
        }
        if hi < lo - 1e-6 {
            return None;
        }
        let top = (hi.floor() as i64).clamp(1, i64::from(self.count)) as u32;
        // the edges of a square are half in, half out: check the nearest ones by hand
        (top.saturating_sub(2).max(1)..=(top + 1).min(self.count)).rev().find(|j| self.covers(*j, p))
    }
}

/// Draws `source` through `map` into `out` over `rect`: each pixel shows the source at its own
/// place plus its offset scaled by `intensity` (kept on the picture), nearest or read between
/// pixels by `filter`, the offset kept only as far as the pixel is selected in `mask`.
pub fn resample(
    source: &Raster,
    map: &OffsetMap,
    rect: IRect,
    intensity: f32,
    filter: LiquifyFilter,
    mask: Option<&Raster>,
    out: &mut Raster,
) {
    let rect = rect.intersect(map.bounds()).intersect(out.bounds());
    if rect.is_empty() {
        return;
    }
    let intensity = if intensity.is_finite() { intensity.max(0.0) } else { 1.0 };
    let (max_x, max_y) = (map.width().saturating_sub(1) as f32, map.height().saturating_sub(1) as f32);
    let mut px = Vec::with_capacity(rect.width() as usize * rect.height() as usize * 4);
    for y in rect.y0..rect.y1 {
        for x in rect.x0..rect.x1 {
            let mut o = map.offset(x, y) * intensity;
            if let Some(mask) = mask {
                o = o * selected(mask, Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
            }
            let qx = (x as f32 + o.x).clamp(0.0, max_x) + 0.5;
            let qy = (y as f32 + o.y).clamp(0.0, max_y) + 0.5;
            let c = if o == Vec2::ZERO {
                source.pixel(x as u32, y as u32).map(f32::from)
            } else {
                sample(source, qx, qy, filter.nearest())
            };
            px.extend(c.map(|v| v.round().clamp(0.0, 255.0) as u8));
        }
    }
    out.paste(rect.x0, rect.y0, rect.width(), rect.height(), &px);
}

#[cfg(test)]
mod tests;
