//! Filling an area with a colour: the fill tool on a pixel layer.
//!
//! The area is the pixels joined to the tapped one (across and up and down) whose colour is within
//! the threshold of the tapped colour on the source (the layer filled, or the frame's layers seen
//! together): where either is clear by alpha alone, else part by part of their straight colours.
//! Pixels already of the fill's colour count as filled. With gaps closed, short paths across the
//! open pixels from the edge of one line to another (not across a corner) become walls first. The
//! area then grows round by the expand distance, and is blurred or, with anti-aliasing, has its
//! steps smoothed along its edge; the colour goes into the layer in front of what is there, behind
//! it, erasing it, or (recolouring) in place of the colour tapped, keeping the layer's alpha.
//!
//! Everything is bounded by the canvas: a few passes over its pixels, a byte or two a pixel.

use crate::colour::Rgba;
use crate::geom::IRect;
use crate::raster::{Raster, TILE};

/// The most the area grows by, is blurred by, and the widest gap held back, pixels.
pub const MAX_EXPAND: u32 = 20;
pub const MAX_BLUR: u32 = 20;
pub const MAX_GAP: u32 = 50;

/// How the colour goes into the layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FillBlend {
    /// Behind on a clear spot (under the soft edges of lines), else in front.
    Automatic,
    InFront,
    Behind,
    Erase,
}

impl FillBlend {
    pub const ALL: [FillBlend; 4] = [FillBlend::Automatic, FillBlend::InFront, FillBlend::Behind, FillBlend::Erase];

    pub fn label(self) -> &'static str {
        match self {
            FillBlend::Automatic => "Automatic",
            FillBlend::InFront => "In Front",
            FillBlend::Behind => "Behind",
            FillBlend::Erase => "Erase",
        }
    }

    /// Its number in a settings file.
    pub fn raw(self) -> i64 {
        match self {
            FillBlend::Automatic => 0,
            FillBlend::InFront => 1,
            FillBlend::Behind => 2,
            FillBlend::Erase => 3,
        }
    }

    pub fn from_raw(v: i64) -> FillBlend {
        match v {
            1 => FillBlend::InFront,
            2 => FillBlend::Behind,
            3 => FillBlend::Erase,
            _ => FillBlend::Automatic,
        }
    }
}

/// The fill tool's settings (the top bar's threshold and the Fill section of the tool settings).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FillSettings {
    /// How far a colour may be from the tapped one and still be filled, 0..255.
    pub threshold: u8,
    /// The area is found on the frame's visible layers together (else on the layer filled).
    pub all_layers: bool,
    /// Pixels the area grows by, 0..20.
    pub expand: u32,
    pub blend: FillBlend,
    pub anti_aliasing: bool,
    /// Pixels the area's edge is blurred by, 0..20.
    pub blur: u32,
    /// Tapping a colour already on the layer puts the new colour in its place.
    pub smart_recolor: bool,
    pub close_gaps: bool,
    /// The widest gap held back, pixels, 0..50.
    pub gap_size: u32,
    /// For vector layers (kept for them; pixel fills don't use them): what a tap does, and
    /// whether new fill shapes merge with their neighbours.
    pub vector_mode: VectorFillMode,
    pub merge_vector_shapes: bool,
}

/// What the fill tool does on a vector layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VectorFillMode {
    RecolorConnected,
    RecolorTapped,
    AddShapes,
}

impl VectorFillMode {
    pub const ALL: [VectorFillMode; 3] =
        [VectorFillMode::RecolorConnected, VectorFillMode::RecolorTapped, VectorFillMode::AddShapes];

    pub fn label(self) -> &'static str {
        match self {
            VectorFillMode::RecolorConnected => "Recolor Connected Shapes",
            VectorFillMode::RecolorTapped => "Recolor Only Tapped",
            VectorFillMode::AddShapes => "Add Fill Shapes",
        }
    }

    pub fn raw(self) -> i64 {
        match self {
            VectorFillMode::RecolorConnected => 0,
            VectorFillMode::RecolorTapped => 1,
            VectorFillMode::AddShapes => 2,
        }
    }

    pub fn from_raw(v: i64) -> VectorFillMode {
        match v {
            1 => VectorFillMode::RecolorTapped,
            2 => VectorFillMode::AddShapes,
            _ => VectorFillMode::RecolorConnected,
        }
    }
}

impl Default for FillSettings {
    fn default() -> FillSettings {
        FillSettings {
            threshold: 90,
            all_layers: false,
            expand: 0,
            blend: FillBlend::Automatic,
            anti_aliasing: true,
            blur: 0,
            smart_recolor: true,
            close_gaps: false,
            gap_size: 40,
            vector_mode: VectorFillMode::RecolorConnected,
            merge_vector_shapes: true,
        }
    }
}

impl FillSettings {
    /// Each setting within its range.
    pub fn clamped(self) -> FillSettings {
        FillSettings {
            expand: self.expand.min(MAX_EXPAND),
            blur: self.blur.min(MAX_BLUR),
            gap_size: self.gap_size.min(MAX_GAP),
            ..self
        }
    }
}

/// How much of each pixel of `rect` takes the fill, 0..255, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Coverage {
    pub rect: IRect,
    pub data: Vec<u8>,
}

impl Coverage {
    /// The coverage at canvas pixel (`x`, `y`): none outside the rect.
    pub fn at(&self, x: i32, y: i32) -> u8 {
        let r = self.rect;
        if x < r.x0 || y < r.y0 || x >= r.x1 || y >= r.y1 {
            return 0;
        }
        let i = (y - r.y0) as usize * r.width() as usize + (x - r.x0) as usize;
        self.data.get(i).copied().unwrap_or(0)
    }

    /// Whether no pixel takes the fill.
    pub fn is_empty(&self) -> bool {
        self.data.iter().all(|v| *v == 0)
    }
}

/// A layer the area is found on: its picture and opacity. Lists of them go from the lowest up.
pub type SourceLayer<'a> = (&'a Raster, f32);

/// The area found from a tap: how much each pixel takes the fill, and the colour tapped on the
/// source (premultiplied).
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub coverage: Coverage,
    pub tapped: [u8; 4],
}

/// What a pixel of the source is to the fill.
const OPEN: u8 = 1;
const LINE: u8 = 2;
const WALL: u8 = 4;

/// The area a tap at canvas pixel `seed` fills with `colour` (opaque; `erasing` when the fill
/// erases), found on `layers` (all `width` × `height`) over the colour `under` (premultiplied:
/// the paper, or clear) by `settings`; None off the canvas.
pub fn find_area(
    layers: &[SourceLayer],
    under: [u8; 4],
    width: u32,
    height: u32,
    seed: (u32, u32),
    colour: Rgba,
    erasing: bool,
    settings: &FillSettings,
) -> Option<Area> {
    let s = settings.clamped();
    let (w, h) = (width as usize, height as usize);
    if seed.0 >= width || seed.1 >= height || w == 0 || h == 0 {
        return None;
    }
    let at = (seed.0 as usize, seed.1 as usize);
    let tapped = composite_pixel(layers, under, seed.0, seed.1);
    // pixels already of the fill's colour count as filled and stop it (erasing a colour that is
    // the fill's own takes another one)
    let mut stop = colour.with_alpha(1.0).premultiplied_bytes();
    if erasing && tapped == stop {
        stop = if tapped == [0, 0, 0, 255] { [255; 4] } else { [0, 0, 0, 255] };
    }
    let test = Test::new(tapped, s.threshold, stop);
    let mut kinds = classify(layers, under, width, height, &test);
    let open = |kinds: &[u8], i: usize| kinds.get(i).is_some_and(|k| k & (OPEN | WALL) == OPEN);
    let (mut inside, mut bounds) = flood_where(w, h, at, |i| open(&kinds, i));
    if s.close_gaps && s.gap_size > 0 && !bounds.is_empty() {
        mark_gaps(&mut kinds, &inside, w, h, bounds, s.gap_size);
        // tapped in what the gaps' walls cover, the fill goes on as if no gap were closed
        if kinds.get(at.1 * w + at.0).is_some_and(|k| k & WALL == 0) {
            (inside, bounds) = flood_where(w, h, at, |i| open(&kinds, i));
        }
    }
    drop(kinds);
    let coverage = soften(&inside, w, h, bounds, &s);
    Some(Area { coverage, tapped })
}

/// The colour of the layers together over `under` at (`x`, `y`), premultiplied.
fn composite_pixel(layers: &[SourceLayer], under: [u8; 4], x: u32, y: u32) -> [u8; 4] {
    let mut out = under.map(f32::from).map(|v| v / 255.0);
    for (r, o) in layers {
        let o = if o.is_finite() { o.clamp(0.0, 1.0) } else { 0.0 };
        let p = r.pixel(x, y).map(|v| f32::from(v) / 255.0 * o);
        let keep = 1.0 - p[3];
        for (c, s) in out.iter_mut().zip(p) {
            *c = s + *c * keep;
        }
    }
    out.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// A pixel's straight colour (premultiplied parts over its alpha, cut at 255).
fn straight(p: &[u8; 4]) -> [u8; 3] {
    let a = u32::from(p[3]).max(1);
    [p[0], p[1], p[2]].map(|c| (u32::from(c) * 255 / a).min(255) as u8)
}

/// How a pixel compares with the tapped one.
struct Test {
    tapped: [u8; 4],
    tapped_rgb: [u8; 3],
    threshold: u8,
    stop: [u8; 4],
    /// Below this alpha, a tap on a nearly clear pixel sees lines by their alpha alone.
    line_alpha: u8,
}

impl Test {
    fn new(tapped: [u8; 4], threshold: u8, stop: [u8; 4]) -> Test {
        let line_alpha = (u16::from(threshold) * 3).min(254) as u8;
        Test { tapped, tapped_rgb: straight(&tapped), threshold, stop, line_alpha }
    }

    /// Within the threshold of the tapped colour: by alpha alone where either is clear, else
    /// each straight part (alpha left out).
    fn near(&self, p: &[u8; 4]) -> bool {
        if p[3] == 0 || self.tapped[3] == 0 {
            return p[3].abs_diff(self.tapped[3]) <= self.threshold.min(254);
        }
        straight(p).iter().zip(self.tapped_rgb).all(|(a, b)| a.abs_diff(b) <= self.threshold)
    }

    fn kind(&self, p: &[u8; 4]) -> u8 {
        let near = self.near(p);
        let open = if near && *p != self.stop { OPEN } else { 0 };
        let line = if self.tapped[3] < self.line_alpha { p[3] > self.line_alpha } else { !near };
        open | if line { LINE } else { 0 }
    }
}

/// Each canvas pixel's kind (open to the fill, a line for closing gaps), the layers seen
/// together over `under`, row by row.
fn classify(layers: &[SourceLayer], under: [u8; 4], width: u32, height: u32, test: &Test) -> Vec<u8> {
    let w = width as usize;
    let clear = test.kind(&under);
    let mut out = vec![clear; w * height as usize];
    let (cols, rows) = (width.div_ceil(TILE), height.div_ceil(TILE));
    let mut mixed = vec![0.0f32; (TILE * TILE * 4) as usize];
    let mut px = vec![0u8; (TILE * TILE * 4) as usize];
    for ty in 0..rows {
        for tx in 0..cols {
            let tiles: Vec<_> = layers
                .iter()
                .filter_map(|(r, o)| {
                    let o = if o.is_finite() { o.clamp(0.0, 1.0) } else { 0.0 };
                    r.tile(tx, ty).filter(|_| o > 0.0).map(|t| (t, o))
                })
                .collect();
            let pixels: &[u8] = match tiles.as_slice() {
                // nothing painted here: every pixel is clear, as the canvas starts
                [] => continue,
                [(tile, o)] if *o >= 1.0 && under[3] == 0 => &tile.px,
                _ => {
                    for m in mixed.as_chunks_mut::<4>().0.iter_mut() {
                        *m = under.map(f32::from);
                    }
                    for (tile, o) in &tiles {
                        for (m, p) in mixed.as_chunks_mut::<4>().0.iter_mut().zip(tile.px.as_chunks::<4>().0) {
                            let keep = 1.0 - f32::from(p[3]) / 255.0 * o;
                            for (c, s) in m.iter_mut().zip(p) {
                                *c = f32::from(*s) * o + *c * keep;
                            }
                        }
                    }
                    for (d, m) in px.iter_mut().zip(&mixed) {
                        *d = m.round().clamp(0.0, 255.0) as u8;
                    }
                    &px
                }
            };
            let (x0, y0) = (tx * TILE, ty * TILE);
            let (tw, th) = ((width - x0).min(TILE) as usize, (height - y0).min(TILE) as usize);
            for y in 0..th {
                let from = y * TILE as usize * 4;
                let start = (y0 as usize + y) * w + x0 as usize;
                let (Some(src), Some(row)) = (pixels.get(from..from + tw * 4), out.get_mut(start..start + tw)) else {
                    continue;
                };
                for (d, p) in row.iter_mut().zip(src.as_chunks::<4>().0) {
                    *d = test.kind(p);
                }
            }
        }
    }
    out
}

/// The pixels of a `w` × `h` grid joined to `seed` (across and up and down) through pixels where
/// `open` holds: 1 inside, 0 outside, row by row, and their bounds. Each run of a row is filled
/// whole and the rows above and below it looked along for more.
fn flood_where(w: usize, h: usize, seed: (usize, usize), open: impl Fn(usize) -> bool) -> (Vec<u8>, IRect) {
    let mut inside = vec![0u8; w * h];
    let mut bounds = IRect::EMPTY;
    let free = |inside: &[u8], i: usize| inside.get(i) == Some(&0) && open(i);
    let mut stack = vec![seed];
    while let Some((x, y)) = stack.pop() {
        let row = y * w;
        if x >= w || y >= h || !free(&inside, row + x) {
            continue;
        }
        let mut l = x;
        while l > 0 && free(&inside, row + l - 1) {
            l -= 1;
        }
        let mut r = x;
        while r + 1 < w && free(&inside, row + r + 1) {
            r += 1;
        }
        if let Some(run) = inside.get_mut(row + l..=row + r) {
            run.fill(1);
        }
        bounds = bounds.union(IRect::new(l as i32, y as i32, r as i32 + 1, y as i32 + 1));
        for ny in [y.wrapping_sub(1), y + 1] {
            if ny >= h {
                continue;
            }
            let next = ny * w;
            let mut nx = l;
            while nx <= r {
                if free(&inside, next + nx) {
                    stack.push((nx, ny));
                    while nx <= r && free(&inside, next + nx) {
                        nx += 1;
                    }
                } else {
                    nx += 1;
                }
            }
        }
    }
    (inside, bounds)
}

/// The directions a gap is looked for along, in half pixels a step: every way to the ring of the
/// 5 × 5 square round a pixel and the four straight half steps, not the half diagonals.
const GAP_WAYS: [(f32, f32); 20] = [
    (-1.0, -1.0),
    (-0.5, -1.0),
    (0.0, -1.0),
    (0.5, -1.0),
    (1.0, -1.0),
    (-1.0, -0.5),
    (0.0, -0.5),
    (1.0, -0.5),
    (-1.0, 0.0),
    (-0.5, 0.0),
    (0.5, 0.0),
    (1.0, 0.0),
    (-1.0, 0.5),
    (0.0, 0.5),
    (1.0, 0.5),
    (-1.0, 1.0),
    (-0.5, 1.0),
    (0.0, 1.0),
    (0.5, 1.0),
    (1.0, 1.0),
];

/// Walls up the gaps in the lines round the area found (`inside`, within `bounds`): from every
/// line pixel at a line's edge, along each of the ways, the open pixels up to another line no
/// more than `gap` steps on become a wall, unless a line lies across the path's middle within
/// about its length (a corner, not a gap). Off the canvas counts as a line.
fn mark_gaps(kinds: &mut [u8], inside: &[u8], w: usize, h: usize, bounds: IRect, gap: u32) {
    let (wi, hi) = (w as i32, h as i32);
    let line = |kinds: &[u8], x: i32, y: i32| -> bool {
        x < 0 || y < 0 || x >= wi || y >= hi || kinds.get(y as usize * w + x as usize).is_some_and(|k| k & LINE != 0)
    };
    let reach = gap as i32 + 1;
    let work = IRect::new(bounds.x0 - reach, bounds.y0 - reach, bounds.x1 + reach, bounds.y1 + reach)
        .intersect(IRect::from_size(w as u32, h as u32));
    let longest = (w.max(h) / 10).max(3) as i32;
    let mut walls: Vec<usize> = Vec::new();
    let mut path: Vec<usize> = Vec::new();
    for py in work.y0..work.y1 {
        for px in work.x0..work.x1 {
            if !line(kinds, px, py) {
                continue;
            }
            // inside a line every way meets the line at once: only its edge looks out
            let edge = (-1..=1).any(|dy| (-1..=1).any(|dx| !line(kinds, px + dx, py + dy)));
            if !edge {
                continue;
            }
            for (dx, dy) in GAP_WAYS {
                path.clear();
                let mut met = None;
                for k in 1..=gap as i32 {
                    let (ox, oy) = ((dx * k as f32) as i32, (dy * k as f32) as i32);
                    if ox == 0 && oy == 0 {
                        continue;
                    }
                    let (qx, qy) = (px + ox, py + oy);
                    if line(kinds, qx, qy) {
                        met = Some(k);
                        break;
                    }
                    let q = qy as usize * w + qx as usize;
                    // a path out of the area walls nothing that matters
                    if inside.get(q) != Some(&1) {
                        break;
                    }
                    if path.last() != Some(&q) {
                        path.push(q);
                    }
                }
                let Some(k) = met.filter(|k| *k >= 2) else { continue };
                if path.is_empty() {
                    continue;
                }
                // across the path's middle, a line near means a corner
                let (mx, my) = (px as f32 + 0.5 + dx * k as f32 / 2.0, py as f32 + 0.5 + dy * k as f32 / 2.0);
                let len = (dx * dx + dy * dy).sqrt().max(1e-6);
                let (nx, ny) = (-dy / len, dx / len);
                let n = (k - 1).clamp(3, longest);
                let corner = (1..=n).any(|j| {
                    [1.0f32, -1.0].iter().any(|side| {
                        let (sx, sy) = (mx + nx * j as f32 * side, my + ny * j as f32 * side);
                        line(kinds, sx.floor() as i32, sy.floor() as i32)
                    })
                });
                if !corner {
                    walls.extend_from_slice(&path);
                }
            }
        }
    }
    for i in walls {
        if let Some(k) = kinds.get_mut(i) {
            *k |= WALL;
        }
    }
}

/// The area as coverage: grown round by the expand distance, then blurred, or with the
/// anti-aliasing its edge smoothed along its length.
fn soften(inside: &[u8], w: usize, h: usize, bounds: IRect, s: &FillSettings) -> Coverage {
    if bounds.is_empty() {
        return Coverage { rect: IRect::EMPTY, data: Vec::new() };
    }
    let reach = (s.expand + s.blur) as i32 + 2;
    let rect = IRect::new(bounds.x0 - reach, bounds.y0 - reach, bounds.x1 + reach, bounds.y1 + reach)
        .intersect(IRect::from_size(w as u32, h as u32));
    let (rw, rh) = (rect.width() as usize, rect.height() as usize);
    let (ox, oy) = (rect.x0.max(0) as usize, rect.y0.max(0) as usize);
    let mut data: Vec<u8> =
        (0..rw * rh).map(|i| if inside.get((oy + i / rw) * w + ox + i % rw) == Some(&1) { 255 } else { 0 }).collect();
    if s.expand > 0 {
        dilate(&mut data, rw, rh, s.expand);
    }
    if s.blur > 0 {
        blur_box(&mut data, rw, rh, s.blur);
    } else if s.anti_aliasing {
        smooth_edges(&mut data, rw, rh);
    }
    Coverage { rect, data }
}

/// Grows the painted pixels of `data` (255) by a disc of `radius`: every pixel within it of one
/// takes 255. Exact, by each pixel's squared distance to the nearest (down the columns, then a
/// lower envelope of parabolas along the rows).
fn dilate(data: &mut [u8], w: usize, h: usize, radius: u32) {
    let far = radius.saturating_add(1).min(254) as u8;
    // down each column: the distance to the nearest painted pixel above or below, cut at `far`
    let mut column = vec![far; w * h];
    for x in 0..w {
        let mut d = far;
        for y in 0..h {
            d = if data.get(y * w + x) == Some(&255) { 0 } else { d.saturating_add(1).min(far) };
            if let Some(c) = column.get_mut(y * w + x) {
                *c = d;
            }
        }
        let mut d = far;
        for y in (0..h).rev() {
            d = if data.get(y * w + x) == Some(&255) { 0 } else { d.saturating_add(1).min(far) };
            if let Some(c) = column.get_mut(y * w + x) {
                *c = (*c).min(d);
            }
        }
    }
    let r2 = (radius * radius) as f32;
    let mut f = vec![0.0f32; w];
    let mut v = vec![0usize; w];
    let mut z = vec![0.0f32; w + 1];
    for y in 0..h {
        for (x, fx) in f.iter_mut().enumerate() {
            let c = f32::from(column.get(y * w + x).copied().unwrap_or(far));
            *fx = c * c;
        }
        // the lower envelope of the parabolas (x - q)² + f(q)
        let at = |s: &[f32], i: usize| s.get(i).copied().unwrap_or(f32::MAX);
        let mut k = 0usize;
        if let Some(v0) = v.get_mut(0) {
            *v0 = 0;
        }
        if let Some(z0) = z.get_mut(0) {
            *z0 = f32::NEG_INFINITY;
        }
        if let Some(z1) = z.get_mut(1) {
            *z1 = f32::INFINITY;
        }
        for q in 1..w {
            loop {
                let vk = v.get(k).copied().unwrap_or(0);
                let qf = q as f32;
                let vf = vk as f32;
                let s = ((at(&f, q) + qf * qf) - (at(&f, vk) + vf * vf)) / (2.0 * (qf - vf));
                if s <= at(&z, k) && k > 0 {
                    k -= 1;
                    continue;
                }
                k += 1;
                if let Some(slot) = v.get_mut(k) {
                    *slot = q;
                }
                if let Some(slot) = z.get_mut(k) {
                    *slot = s;
                }
                if let Some(slot) = z.get_mut(k + 1) {
                    *slot = f32::INFINITY;
                }
                break;
            }
        }
        let mut k = 0usize;
        for x in 0..w {
            while at(&z, k + 1) < x as f32 {
                k += 1;
            }
            let vk = v.get(k).copied().unwrap_or(0);
            let d = (x as f32 - vk as f32).powi(2) + at(&f, vk);
            if d <= r2
                && let Some(p) = data.get_mut(y * w + x)
            {
                *p = 255;
            }
        }
    }
}

/// Smooths the edge of a hard-edged area along its length: at each pixel across an edge, a
/// weighted average of 25 samples along the edge (half a pixel's diagonal apart, weights falling
/// off as e^(-i²/8)), taken in as far as the edge is steep.
fn smooth_edges(data: &mut [u8], w: usize, h: usize) {
    let src: Vec<f32> = data.iter().map(|v| f32::from(*v) / 255.0).collect();
    let at = |x: i32, y: i32| -> f32 {
        let (x, y) = (x.clamp(0, w as i32 - 1), y.clamp(0, h as i32 - 1));
        src.get(y as usize * w + x as usize).copied().unwrap_or(0.0)
    };
    let sample = |x: f32, y: f32| -> f32 {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (xi, yi) = (x0 as i32, y0 as i32);
        let top = at(xi, yi) * (1.0 - fx) + at(xi + 1, yi) * fx;
        let bottom = at(xi, yi + 1) * (1.0 - fx) + at(xi + 1, yi + 1) * fx;
        top * (1.0 - fy) + bottom * fy
    };
    let step = 0.5 * std::f32::consts::SQRT_2;
    let weights: Vec<(f32, f32)> = (-12..=12).map(|i| (i as f32 * step, (-(i * i) as f32 / 8.0).exp())).collect();
    let total: f32 = weights.iter().map(|(_, wt)| wt).sum();
    for y in 0..h {
        for x in 0..w {
            let (xi, yi) = (x as i32, y as i32);
            let (gx, gy) = ((at(xi + 1, yi) - at(xi - 1, yi)) / 2.0, (at(xi, yi + 1) - at(xi, yi - 1)) / 2.0);
            let g = gx.hypot(gy);
            if g < 0.001 {
                continue;
            }
            let (tx, ty) = (-gy / g, gx / g);
            let mean =
                weights.iter().map(|(d, wt)| sample(x as f32 + tx * d, y as f32 + ty * d) * wt).sum::<f32>() / total;
            let here = at(xi, yi);
            let k = (4.0 * g).clamp(0.0, 1.0);
            if let Some(p) = data.get_mut(y * w + x) {
                *p = ((here + (mean - here) * k) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Blurs `data` (`w` × `h`) as a gaussian over a disc of `radius` (its spread the radius) does:
/// three box blurs across and down of the same spread, outside counting as 0.
fn blur_box(data: &mut [u8], w: usize, h: usize, radius: u32) {
    // the disc-cut gaussian spreads about 0.48 of its radius along each axis
    let sigma = radius as f32 * 0.48;
    let k = (((4.0 * sigma * sigma / 3.0 + 1.0).sqrt() - 1.0) / 2.0).round().max(1.0) as usize;
    let mut line: Vec<u32> = Vec::new();
    for _ in 0..3 {
        for y in 0..h {
            line.clear();
            line.extend((0..w).map(|x| u32::from(data.get(y * w + x).copied().unwrap_or(0))));
            box_line(&line, k, |x, v| {
                if let Some(d) = data.get_mut(y * w + x) {
                    *d = v;
                }
            });
        }
        for x in 0..w {
            line.clear();
            line.extend((0..h).map(|y| u32::from(data.get(y * w + x).copied().unwrap_or(0))));
            box_line(&line, k, |y, v| {
                if let Some(d) = data.get_mut(y * w + x) {
                    *d = v;
                }
            });
        }
    }
}

/// The mean of each `2k + 1` run of `line` (outside counting as 0), handed out place by place.
fn box_line(line: &[u32], k: usize, mut out: impl FnMut(usize, u8)) {
    let n = line.len();
    let span = (2 * k + 1) as u32;
    let mut sum: u32 = line.iter().take(k + 1).sum();
    for i in 0..n {
        out(i, ((sum + span / 2) / span).min(255) as u8);
        if let Some(v) = line.get(i + k + 1) {
            sum += v;
        }
        if i >= k
            && let Some(v) = line.get(i - k)
        {
            sum -= v;
        }
    }
}

/// How the colour goes into the layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pour {
    InFront,
    Behind,
    Erase,
    /// In place of the colour `from` (premultiplied) where the layer has it, as far as each
    /// pixel is within `threshold` of it: its shading kept as an offset, its alpha kept.
    Recolour {
        from: [u8; 4],
        threshold: u8,
    },
}

impl Pour {
    /// How a fill by `s` pours, with the tapped colour `tapped` (premultiplied) found on the
    /// layer filled itself (`on_layer`) or on other layers.
    pub fn for_fill(s: &FillSettings, tapped: [u8; 4], on_layer: bool) -> Pour {
        let pour = match s.blend {
            // behind on a clear spot (under the lines' soft edges), else in front
            FillBlend::Automatic => {
                if tapped[3] < 3 {
                    Pour::Behind
                } else {
                    Pour::InFront
                }
            }
            FillBlend::InFront => Pour::InFront,
            FillBlend::Behind => Pour::Behind,
            FillBlend::Erase => Pour::Erase,
        };
        if pour == Pour::InFront && s.smart_recolor && on_layer && tapped[3] > 0 {
            return Pour::Recolour { from: tapped, threshold: s.threshold };
        }
        pour
    }
}

/// Pours `colour` (opaque) into `target` as far as `coverage` says; returns the pixels it changed.
pub fn pour(target: &mut Raster, coverage: &Coverage, colour: Rgba, how: Pour) -> IRect {
    pour_into(target, coverage, colour, how, false)
}

/// As [`pour`] into a layer whose transparency is locked: worked as if opaque and its alpha laid
/// back on, so only pixels with some alpha take the colour, by the coverage over their own colour
/// (in front) or under it (behind), alphas kept; erasing leaves the layer as it was.
pub fn pour_keeping_alpha(target: &mut Raster, coverage: &Coverage, colour: Rgba, how: Pour) -> IRect {
    if how == Pour::Erase {
        return IRect::EMPTY;
    }
    pour_into(target, coverage, colour, how, true)
}

fn pour_into(target: &mut Raster, coverage: &Coverage, colour: Rgba, how: Pour, keep_alpha: bool) -> IRect {
    let c = colour.clamped();
    let fill = [c.r, c.g, c.b];
    let fill_bytes = c.with_alpha(1.0).premultiplied_bytes();
    let recolour = match how {
        Pour::Recolour { from, threshold } => {
            let s = straight(&from);
            Some(([s[0], s[1], s[2]].map(|v| f32::from(v) / 255.0), (f32::from(threshold) / 255.0).max(1e-4)))
        }
        _ => None,
    };
    let rect = coverage.rect.intersect(target.bounds());
    let mut changed = IRect::EMPTY;
    for (tx, ty) in target.tiles_in(rect) {
        let (ox, oy) = ((tx * TILE) as i32, (ty * TILE) as i32);
        let part = rect.intersect(IRect::new(ox, oy, ox + TILE as i32, oy + TILE as i32));
        let any = (part.y0..part.y1).any(|y| (part.x0..part.x1).any(|x| coverage.at(x, y) > 0));
        // erasing and recolouring (and any pour keeping the alpha) leave a tile never painted alone
        let alone = keep_alpha || matches!(how, Pour::Erase | Pour::Recolour { .. });
        if !any || (alone && target.tile(tx, ty).is_none()) {
            continue;
        }
        let Some(tile) = target.tile_mut(tx, ty) else { continue };
        let cw = coverage.rect.width() as usize;
        for y in part.y0..part.y1 {
            let row = (y - coverage.rect.y0) as usize * cw;
            for x in part.x0..part.x1 {
                let m = coverage.data.get(row + (x - coverage.rect.x0) as usize).copied().unwrap_or(0);
                if m == 0 {
                    continue;
                }
                let at = (((y - oy) as u32 * TILE + (x - ox) as u32) * 4) as usize;
                let Some(px) = tile.px.get_mut(at..at + 4) else { continue };
                // a whole pixel in front is the colour itself
                if m == 255 && how == Pour::InFront && !keep_alpha {
                    px.copy_from_slice(&fill_bytes);
                    continue;
                }
                let p: [u8; 4] = [0, 1, 2, 3].map(|k| px.get(k).copied().unwrap_or(0));
                let out = match recolour {
                    Some((from, threshold)) => recoloured(p, fill, from, threshold, f32::from(m) / 255.0, fill_bytes),
                    None if keep_alpha => mix_atop(p.map(|v| f32::from(v) / 255.0), fill, f32::from(m) / 255.0, how),
                    None => mix(p.map(|v| f32::from(v) / 255.0), fill, f32::from(m) / 255.0, how),
                };
                for (o, v) in px.iter_mut().zip(out) {
                    *o = (v * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        changed = changed.union(part);
    }
    changed
}

/// A premultiplied pixel `p` (0..1) with the colour `fill` poured in at `m` (0..1).
fn mix(p: [f32; 4], fill: [f32; 3], m: f32, how: Pour) -> [f32; 4] {
    let [r, g, b, a] = p;
    match how {
        Pour::InFront | Pour::Recolour { .. } => {
            [fill[0] * m + r * (1.0 - m), fill[1] * m + g * (1.0 - m), fill[2] * m + b * (1.0 - m), m + a * (1.0 - m)]
        }
        Pour::Behind => {
            let k = m * (1.0 - a);
            [r + fill[0] * k, g + fill[1] * k, b + fill[2] * k, a + k]
        }
        Pour::Erase => p.map(|v| v * (1.0 - m)),
    }
}

/// A premultiplied pixel `p` (0..1) whose alpha is locked with the colour `fill` poured in at `m`:
/// in front, its colour toward the fill's by `m`; behind, the colour the fill under it would show
/// through its own see-through part; its alpha kept either way.
fn mix_atop(p: [f32; 4], fill: [f32; 3], m: f32, how: Pour) -> [f32; 4] {
    let [r, g, b, a] = p;
    if a <= 0.0 {
        return p;
    }
    match how {
        Pour::InFront | Pour::Recolour { .. } => {
            [r * (1.0 - m) + fill[0] * m * a, g * (1.0 - m) + fill[1] * m * a, b * (1.0 - m) + fill[2] * m * a, a]
        }
        Pour::Behind => {
            let k = m * (1.0 - a);
            let shown = a + k;
            let s = [(r + fill[0] * k) / shown, (g + fill[1] * k) / shown, (b + fill[2] * k) / shown];
            [s[0] * a, s[1] * a, s[2] * a, a]
        }
        Pour::Erase => p,
    }
}

/// The pixel `p` (premultiplied bytes) recoloured from `from` to `fill` (straight, 0..1) at `m`:
/// as far as its colour is near `from` (within `threshold`), it moves by the colours' difference;
/// its alpha stays.
fn recoloured(p: [u8; 4], fill: [f32; 3], from: [f32; 3], threshold: f32, m: f32, fill_bytes: [u8; 4]) -> [f32; 4] {
    let a = f32::from(p[3]) / 255.0;
    if a <= 0.0 {
        return [0.0; 4];
    }
    let dst = straight(&p).map(|v| f32::from(v) / 255.0);
    let d = dst.iter().zip(from).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
    let same = p == fill_bytes;
    let k = if same { 0.0 } else { (m * (1.0 - d / threshold)).clamp(0.0, 1.0) };
    let mut out = [0.0; 4];
    for ((o, x), (f, r)) in out.iter_mut().zip(dst).zip(fill.iter().zip(from)) {
        *o = (x + (f - r) * k).clamp(0.0, 1.0) * a;
    }
    out[3] = a;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture `w` × `h` with `paint` pixels (premultiplied) set.
    fn picture(w: u32, h: u32, paint: impl Fn(u32, u32) -> Option<[u8; 4]>) -> Raster {
        let mut r = Raster::new(w, h);
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                if let Some(p) = paint(x, y) {
                    let i = ((y * w + x) * 4) as usize;
                    px[i..i + 4].copy_from_slice(&p);
                }
            }
        }
        r.paste(0, 0, w, h, &px);
        r
    }

    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const RED: Rgba = Rgba::new(1.0, 0.0, 0.0, 1.0);

    /// A square ring of black lines `t` thick from `a` to `b` (inclusive), with a gap of `gap`
    /// pixels in its top side.
    fn ring(w: u32, h: u32, a: u32, b: u32, t: u32, gap: u32) -> Raster {
        let mid = (a + b) / 2;
        picture(w, h, |x, y| {
            let on_side = (x >= a && x <= b && ((y >= a && y < a + t) || (y <= b && y + t > b)))
                || (y >= a && y <= b && ((x >= a && x < a + t) || (x <= b && x + t > b)));
            let in_gap = y < a + t && x >= mid.saturating_sub(gap / 2) && x < mid - gap / 2 + gap;
            (on_side && !(gap > 0 && in_gap)).then_some(BLACK)
        })
    }

    fn hard() -> FillSettings {
        FillSettings { anti_aliasing: false, ..FillSettings::default() }
    }

    fn area(layer: &Raster, seed: (u32, u32), s: &FillSettings) -> Area {
        find_area(&[(layer, 1.0)], [0; 4], layer.width(), layer.height(), seed, RED, false, s).unwrap()
    }

    #[test]
    fn a_tap_fills_the_area_its_colour_reaches_and_stops_at_lines() {
        let layer = ring(60, 60, 10, 49, 2, 0);
        let a = area(&layer, (30, 30), &hard());
        assert_eq!(a.tapped, [0; 4]);
        let cov = &a.coverage;
        assert_eq!((cov.at(30, 30), cov.at(12, 12)), (255, 255));
        // the line and what is outside it are left
        assert_eq!((cov.at(10, 30), cov.at(5, 5)), (0, 0));
        let mut out = layer.clone();
        pour(&mut out, cov, RED, Pour::for_fill(&hard(), a.tapped, true));
        assert_eq!(out.pixel(30, 30), [255, 0, 0, 255]);
        assert_eq!((out.pixel(5, 5), out.pixel(10, 30)), ([0; 4], BLACK));
        // off the canvas there is nothing to fill
        assert!(find_area(&[(&layer, 1.0)], [0; 4], 60, 60, (60, 3), RED, false, &hard()).is_none());
    }

    #[test]
    fn colours_compare_straight_part_by_part_and_clear_ones_by_alpha() {
        // grey 100 straight at half alpha, then grey 200 opaque
        let layer = picture(30, 4, |x, _| match x {
            10..20 => Some([50, 50, 50, 128]),
            20.. => Some([200, 200, 200, 255]),
            _ => Some([100, 100, 100, 255]),
        });
        // tapped on opaque grey 100: the half-clear grey 100 is the same colour (alpha left out)
        let a = area(&layer, (2, 2), &FillSettings { threshold: 5, ..hard() });
        assert_eq!((a.coverage.at(15, 2), a.coverage.at(25, 2)), (255, 0));
        // on a clear picture only alpha counts, and never across a whole step of it
        let clear = picture(30, 4, |x, _| (x >= 15).then_some([255, 0, 0, 255]));
        let a = area(&clear, (2, 2), &FillSettings { threshold: 255, ..hard() });
        assert_eq!((a.coverage.at(14, 2), a.coverage.at(15, 2)), (255, 0));
        // 0 takes only the very colour (the half-clear grey comes out at 99 straight)
        let exact = area(&layer, (2, 2), &FillSettings { threshold: 0, ..hard() });
        assert_eq!((exact.coverage.at(9, 2), exact.coverage.at(15, 2)), (255, 0));
    }

    #[test]
    fn pixels_of_the_fills_own_colour_stop_it() {
        let layer = picture(30, 4, |x, _| (x == 15).then_some([255, 0, 0, 255]));
        let s = FillSettings { threshold: 255, ..hard() };
        let a = area(&layer, (2, 2), &s);
        assert_eq!((a.coverage.at(14, 2), a.coverage.at(15, 2), a.coverage.at(16, 2)), (255, 0, 0));
        // tapped on the fill's colour, nothing fills; erasing it does
        let on = area(&layer, (15, 2), &s);
        assert!(on.coverage.is_empty());
        let erase = find_area(&[(&layer, 1.0)], [0; 4], 30, 4, (15, 2), RED, true, &s).unwrap();
        assert_eq!(erase.coverage.at(15, 2), 255);
    }

    #[test]
    fn layers_seen_together_bound_the_area() {
        let lines = ring(40, 40, 5, 34, 2, 0);
        let empty = Raster::new(40, 40);
        let alone = find_area(&[(&empty, 1.0)], [0; 4], 40, 40, (20, 20), RED, false, &hard()).unwrap();
        assert_eq!(alone.coverage.at(2, 2), 255);
        let together =
            find_area(&[(&lines, 1.0), (&empty, 1.0)], [0; 4], 40, 40, (20, 20), RED, false, &hard()).unwrap();
        assert_eq!((together.coverage.at(20, 20), together.coverage.at(2, 2)), (255, 0));
        // over white paper the tapped colour is the paper's, and the lines still bound it
        let paper = find_area(&[(&lines, 1.0)], [255; 4], 40, 40, (20, 20), RED, false, &hard()).unwrap();
        assert_eq!(paper.tapped, [255; 4]);
        assert_eq!((paper.coverage.at(20, 20), paper.coverage.at(2, 2)), (255, 0));
    }

    #[test]
    fn closed_gaps_hold_the_fill_back_at_small_gaps_only() {
        let layer = ring(100, 100, 20, 79, 3, 6);
        let open = area(&layer, (50, 50), &hard());
        // through the gap it runs outside
        assert_eq!(open.coverage.at(3, 3), 255);
        let closing = FillSettings { close_gaps: true, gap_size: 10, ..hard() };
        let closed = area(&layer, (50, 50), &closing);
        assert_eq!((closed.coverage.at(50, 50), closed.coverage.at(24, 24)), (255, 255));
        assert_eq!((closed.coverage.at(3, 3), closed.coverage.at(50, 10)), (0, 0));
        // a gap wider than the gap size lets it through
        let short = FillSettings { close_gaps: true, gap_size: 4, ..hard() };
        assert_eq!(area(&layer, (50, 50), &short).coverage.at(3, 3), 255);
        // the ring's corners are not taken for gaps
        assert_eq!(closed.coverage.at(24, 75), 255);
    }

    #[test]
    fn the_area_grows_round_and_blurs() {
        let layer = ring(60, 60, 10, 49, 2, 0);
        let grown = FillSettings { expand: 3, ..hard() };
        let a = area(&layer, (30, 30), &grown);
        // under the line and a pixel past it
        assert_eq!((a.coverage.at(10, 30), a.coverage.at(9, 30), a.coverage.at(8, 30)), (255, 255, 0));
        // round at the corners: (12,12) grown by 3 reaches (10,10) but not (9,9)
        assert_eq!((a.coverage.at(10, 10), a.coverage.at(9, 9)), (255, 0));
        let blurred = FillSettings { blur: 6, ..hard() };
        let a = area(&layer, (30, 30), &blurred);
        let edge = a.coverage.at(12, 30);
        assert!(edge > 0 && edge < 255, "{edge}");
        assert_eq!(a.coverage.at(30, 30), 255);
    }

    #[test]
    fn anti_aliasing_smooths_slanted_edges_and_leaves_straight_ones() {
        // along a straight line the edge stays hard
        let straight = picture(40, 40, |x, _| (x == 20).then_some(BLACK));
        let a = area(&straight, (5, 5), &FillSettings::default());
        assert!((0..40).all(|y| a.coverage.at(19, y) == 255 && a.coverage.at(20, y) == 0));
        // along a slanted one its steps are smoothed
        let slanted = picture(40, 40, |x, y| (x == y || x == y + 1).then_some(BLACK));
        let a = area(&slanted, (5, 20), &FillSettings::default());
        let steps: Vec<u8> = (2..30).map(|y| a.coverage.at(y - 1, y)).collect();
        assert!(steps.iter().any(|v| *v > 0 && *v < 255), "{steps:?}");
        assert_eq!(a.coverage.at(5, 30), 255);
        let hard_edge = area(&slanted, (5, 20), &hard());
        assert!((2..30).all(|y| hard_edge.coverage.at(y - 1, y) == 255));
    }

    #[test]
    fn automatic_pours_behind_on_a_clear_spot_and_recolours_paint() {
        let s = FillSettings::default();
        assert_eq!(Pour::for_fill(&s, [0, 0, 0, 2], true), Pour::Behind);
        assert_eq!(
            Pour::for_fill(&s, [0, 0, 255, 255], true),
            Pour::Recolour { from: [0, 0, 255, 255], threshold: 90 }
        );
        assert_eq!(Pour::for_fill(&s, [0, 0, 255, 255], false), Pour::InFront);
        let off = FillSettings { smart_recolor: false, ..s };
        assert_eq!(Pour::for_fill(&off, [0, 0, 255, 255], true), Pour::InFront);
        let erase = FillSettings { blend: FillBlend::Erase, ..s };
        assert_eq!(Pour::for_fill(&erase, [0, 0, 255, 255], true), Pour::Erase);
    }

    #[test]
    fn a_locked_transparency_takes_the_fill_only_where_there_is_alpha() {
        // opaque blue, half see-through black, clear
        let base = picture(12, 4, |x, _| match x {
            0..4 => Some([0, 0, 255, 255]),
            4..8 => Some([0, 0, 0, 128]),
            _ => None,
        });
        let all = Coverage { rect: IRect::new(0, 0, 12, 4), data: vec![255; 48] };
        let half = Coverage { rect: IRect::new(0, 0, 12, 4), data: vec![128; 48] };
        let mut front = base.clone();
        pour_keeping_alpha(&mut front, &all, RED, Pour::InFront);
        assert_eq!(
            (front.pixel(1, 1), front.pixel(5, 1), front.pixel(10, 1)),
            ([255, 0, 0, 255], [128, 0, 0, 128], [0; 4])
        );
        let mut soft = base.clone();
        pour_keeping_alpha(&mut soft, &half, RED, Pour::InFront);
        assert_eq!(soft.pixel(1, 1), [128, 0, 127, 255]);
        // behind: the opaque pixel as it was, the see-through one tinted by what shows through it
        let mut behind = base.clone();
        pour_keeping_alpha(&mut behind, &all, RED, Pour::Behind);
        assert_eq!(behind.pixel(1, 1), [0, 0, 255, 255]);
        assert_eq!(behind.pixel(5, 1), [64, 0, 0, 128]);
        // erasing leaves it as it was; no tile is made where there was none
        let mut erased = base.clone();
        assert!(pour_keeping_alpha(&mut erased, &all, RED, Pour::Erase).is_empty());
        assert_eq!(erased, base);
        let mut clear = Raster::new(100, 100);
        pour_keeping_alpha(
            &mut clear,
            &Coverage { rect: IRect::new(0, 0, 100, 100), data: vec![255; 10_000] },
            RED,
            Pour::InFront,
        );
        assert!(clear.tile(1, 1).is_none());
    }

    #[test]
    fn behind_erase_and_recolour() {
        let base = picture(10, 10, |x, _| (x < 5).then_some([0, 0, 255, 255]).or(Some([0, 0, 0, 128])));
        let all = Coverage { rect: IRect::new(0, 0, 10, 10), data: vec![255; 100] };
        let mut behind = base.clone();
        pour(&mut behind, &all, RED, Pour::Behind);
        assert_eq!(behind.pixel(2, 2), [0, 0, 255, 255]);
        assert_eq!(behind.pixel(7, 2), [127, 0, 0, 255]);
        let mut erased = base.clone();
        pour(&mut erased, &all, RED, Pour::Erase);
        assert_eq!(erased.pixel(2, 2), [0; 4]);
        // blue goes red with its alpha kept; black is too far from blue to change
        let mut recoloured = base.clone();
        pour(&mut recoloured, &all, RED, Pour::Recolour { from: [0, 0, 255, 255], threshold: 90 });
        assert_eq!(recoloured.pixel(2, 2), [255, 0, 0, 255]);
        assert_eq!(recoloured.pixel(7, 2), [0, 0, 0, 128]);
        // a lighter blue moves toward red by how near it is, keeping its offset
        let light = picture(4, 4, |_, _| Some([60, 60, 255, 255]));
        let mut out = light.clone();
        let near = Coverage { rect: IRect::new(0, 0, 4, 4), data: vec![255; 16] };
        pour(&mut out, &near, RED, Pour::Recolour { from: [0, 0, 255, 255], threshold: 90 });
        assert_eq!(out.pixel(1, 1), [145, 60, 170, 255]);
        // erasing makes no tiles where there were none
        let mut clear = Raster::new(100, 100);
        pour(&mut clear, &Coverage { rect: IRect::new(0, 0, 100, 100), data: vec![255; 10_000] }, RED, Pour::Erase);
        assert!(clear.tile(1, 1).is_none());
    }

    #[test]
    fn a_whole_large_canvas_fills_quickly() {
        let (w, h) = (4096, 4096);
        let layer = ring(w, h, 1000, 3000, 4, 30);
        let s = FillSettings { close_gaps: true, gap_size: 40, expand: 2, ..FillSettings::default() };
        let started = std::time::Instant::now();
        let a =
            find_area(&[(&layer, 1.0)], [0; 4], w, h, (2000, 2000), Rgba::from_rgb_hex(0x00FF00), false, &s).unwrap();
        let found = started.elapsed();
        let mut out = layer.clone();
        pour(&mut out, &a.coverage, Rgba::from_rgb_hex(0x00FF00), Pour::InFront);
        let total = started.elapsed();
        eprintln!("4096 x 4096, a 2000 px square with closed gaps: found in {found:?}, poured by {total:?}");
        assert_eq!(out.pixel(2000, 2000), [0, 255, 0, 255]);
        assert_eq!(out.pixel(10, 10), [0; 4]);
        let empty = Raster::new(w, h);
        let started = std::time::Instant::now();
        let a =
            find_area(&[(&empty, 1.0)], [0; 4], w, h, (5, 5), Rgba::BLACK, false, &FillSettings::default()).unwrap();
        let mut out = empty.clone();
        pour(&mut out, &a.coverage, Rgba::BLACK, Pour::InFront);
        eprintln!("4096 x 4096 empty canvas filled in {:?}", started.elapsed());
        assert_eq!(out.pixel(4095, 4095), BLACK);
    }
}
