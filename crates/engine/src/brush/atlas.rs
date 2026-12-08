//! Shape pictures drawn at the size a stamp lays them.
//!
//! A stamp a few pixels across reading its shape straight from the picture (hundreds of pixels
//! across) would pick a handful of the picture's pixels, a different handful each time the stamp
//! moves by part of a pixel: small textured stamps would speckle and flicker along a stroke. Each
//! shape is instead read as drawn at a size near the stamp's (a stamp under one and a half pixels:
//! one pixel):
//!
//! - anti-aliased, from the shape drawn once at the largest of its [`levels`] not over the stamp's
//!   whole pixels, spread over the stamp's square, with clear pixels all round that the stamp's edge
//!   fades into as it is read between pixels (a stamp as large as its picture or larger reads the
//!   picture itself: nothing to average); the picture's edges meet the drawn pixels' middles, not
//!   their outer edges, so the outer pixels stand half past the picture and a stamp's shape reaches
//!   about a pixel less across than its size (a hard round 31/32 of its square, stamped 4, 8 and
//!   20 pixels across, lays dots 2.9, 6.8 and 18.3 pixels across by their ink); each pixel is the
//!   picture's average over the stretch it stands for; the drawn sizes are kept, the least
//!   recently used let go past [`BUDGET`] bytes;
//! - not anti-aliased, a whole pixel of that size at a time, each the picture's value at its
//!   middle, with nothing past the stamp's square: a pixel brush's stamp lands on whole pixels.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use super::textures::BrushTexture;

/// How many bytes of drawn sizes are kept at most.
pub const BUDGET: usize = 32 << 20;

/// One shape drawn at one whole-pixel size: `n` × `n` pixels inside a clear one all round.
#[derive(Debug, PartialEq)]
pub struct ShapeCell {
    n: usize,
    /// The bordered square's values, row by row (white = paint).
    px: Vec<u8>,
}

impl ShapeCell {
    /// Its size in whole pixels (without the border).
    pub fn size(&self) -> usize {
        self.n
    }

    /// Its bordered square's values (`size + 2` on a side), row by row (white = paint).
    pub fn bordered(&self) -> &[u8] {
        &self.px
    }

    fn side(&self) -> usize {
        self.n + 2
    }

    fn at(&self, i: i64, j: i64) -> f32 {
        let side = self.side() as i64;
        if i < 0 || j < 0 || i >= side || j >= side {
            return 0.0;
        }
        self.px.get((j * side + i) as usize).map_or(0.0, |p| f32::from(*p) / 255.0)
    }

    /// The value at (`u`, `v`) (0..1 across the stamp's square), between its pixels (the border
    /// fading the edge).
    pub fn sample(&self, u: f32, v: f32) -> f32 {
        if !(u.is_finite() && v.is_finite()) {
            return 0.0;
        }
        let n = self.n as f32;
        // (pixel i's middle is at i + 0.5 across the square, i + 1 into the bordered one)
        let (x, y) = (u * n + 0.5, v * n + 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (i, j) = (x0 as i64, y0 as i64);
        let top = self.at(i, j) + (self.at(i + 1, j) - self.at(i, j)) * fx;
        let bottom = self.at(i, j + 1) + (self.at(i + 1, j + 1) - self.at(i, j + 1)) * fx;
        top + (bottom - top) * fy
    }
}

/// The whole-pixel size a stamp `diameter` pixels across is drawn at (under 1.5: one pixel).
pub fn whole_size(diameter: f32) -> usize {
    if diameter.is_finite() && diameter >= 1.5 { diameter.round() as usize } else { 1 }
}

/// The largest size a shape is drawn at, and each smaller size's part of the one above it.
pub const LARGEST_LEVEL: usize = 1024;
pub const LEVEL_STEP: f64 = 0.9;

/// The sizes a shape picture `side` pixels across is drawn at: its side (at most
/// [`LARGEST_LEVEL`]), then each [`LEVEL_STEP`] of the one before and at least a pixel smaller, down
/// to one pixel (below 10, every whole size).
pub fn levels(side: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut s = side.min(LARGEST_LEVEL);
    while s > 0 {
        out.push(s);
        s = ((s as f64 * LEVEL_STEP) as usize).min(s - 1);
    }
    out
}

/// The size an anti-aliased stamp `diameter` pixels across reads a shape picture `side` pixels
/// across at: the largest of its [`levels`] not over the stamp's whole pixels (its part of a pixel
/// left out; under 1.5: one pixel), spread over the stamp's square.
pub fn level_for(diameter: f32, side: usize) -> usize {
    let whole = if diameter.is_finite() && diameter >= 1.5 { diameter.min(1.0e6) as usize } else { 1 };
    // (down the chain as `levels` makes it, without making it: a stamp asks this each time)
    let mut s = side.min(LARGEST_LEVEL);
    while s > whole {
        s = ((s as f64 * LEVEL_STEP) as usize).min(s - 1);
    }
    s.max(1)
}

/// `shape` drawn for an anti-aliased stamp `diameter` pixels across (see the module's notes);
/// none when the stamp reads the picture itself (its largest size is the picture's own), or the
/// picture has no pixels.
pub fn cell(shape: &'static BrushTexture, diameter: f32) -> Option<Arc<ShapeCell>> {
    let side = shape.side();
    if side < 2 {
        return None;
    }
    let n = level_for(diameter, side);
    if n >= side {
        return None;
    }
    let key = (std::ptr::from_ref(shape) as usize, n);
    let cells = cells();
    if let Ok(mut c) = cells.lock()
        && let Some(found) = c.take(key)
    {
        return Some(found);
    }
    let made = Arc::new(draw(shape.pixels(), side, n));
    if let Ok(mut c) = cells.lock() {
        c.keep(key, Arc::clone(&made));
    }
    Some(made)
}

/// `shape`'s value at (`u`, `v`) (0..1 across the stamp's square) for a stamp `diameter` pixels
/// across without anti-aliasing: the whole pixel of its size it falls in, read at that pixel's
/// middle; nothing past the square.
pub fn hard_sample(shape: &BrushTexture, diameter: f32, u: f32, v: f32) -> f32 {
    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
        return 0.0;
    }
    let (n, side) = (whole_size(diameter), shape.side().max(1));
    let at = |t: f32| {
        let pixel = ((t * n as f32) as usize).min(n - 1);
        (((pixel as f64 + 0.5) * side as f64 / n as f64) as usize).min(side - 1)
    };
    shape.pixels().get(at(v) * side + at(u)).map_or(0.0, |p| f32::from(*p) / 255.0)
}

/// Draws the picture (`side` × `side`) at `n` pixels, a clear pixel all round: the picture's edges
/// at the outer pixels' middles (pixel `i` stands for the stretch `i - 1/2 .. i + 1/2` of `n - 1`
/// across the picture; one pixel stands for the whole picture), each pixel the picture's average
/// over its stretch, the part past the picture clear.
fn draw(picture: &[u8], side: usize, n: usize) -> ShapeCell {
    let out = n + 2;
    let mut px = vec![0u8; out * out];
    let scale = side as f64 / n.saturating_sub(1).max(1) as f64;
    // across the rows first, then down
    let lead = if n > 1 { 0.5 } else { 0.0 };
    let spans: Vec<Vec<(usize, f64)>> = (0..n).map(|o| span(o, lead, scale, side)).collect();
    let mut across = vec![0f64; n * side];
    for y in 0..side {
        let Some(row) = picture.get(y * side..(y + 1) * side) else { continue };
        for (o, s) in spans.iter().enumerate() {
            let sum: f64 = s.iter().map(|&(i, w)| f64::from(row.get(i).copied().unwrap_or(0)) * w).sum();
            if let Some(a) = across.get_mut(y * n + o) {
                *a = sum / scale;
            }
        }
    }
    for (oy, s) in spans.iter().enumerate() {
        for ox in 0..n {
            let sum: f64 = s.iter().map(|&(i, w)| across.get(i * n + ox).copied().unwrap_or(0.0) * w).sum();
            if let Some(p) = px.get_mut((oy + 1) * out + ox + 1) {
                *p = (sum / scale).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    ShapeCell { n, px }
}

/// The picture's pixels output pixel `o` stands for (`scale` picture pixels each, starting `lead`
/// of a pixel before the picture's edge) and how much of each.
fn span(o: usize, lead: f64, scale: f64, side: usize) -> Vec<(usize, f64)> {
    let (a, b) = (((o as f64 - lead) * scale).max(0.0), ((o as f64 + 1.0 - lead) * scale).min(side as f64));
    if b <= a {
        return Vec::new();
    }
    let first = a.floor() as usize;
    let last = (b.ceil() as usize).min(side);
    (first..last)
        .filter_map(|i| {
            let w = (b.min(i as f64 + 1.0) - a.max(i as f64)).max(0.0);
            (w > 0.0).then_some((i, w))
        })
        .collect()
}

/// The drawn sizes kept, by picture and size, with when each was last used.
#[derive(Default)]
struct Cells {
    kept: HashMap<(usize, usize), (Arc<ShapeCell>, u64)>,
    bytes: usize,
    clock: u64,
}

impl Cells {
    fn take(&mut self, key: (usize, usize)) -> Option<Arc<ShapeCell>> {
        self.clock += 1;
        let now = self.clock;
        self.kept.get_mut(&key).map(|(c, used)| {
            *used = now;
            Arc::clone(c)
        })
    }

    fn keep(&mut self, key: (usize, usize), cell: Arc<ShapeCell>) {
        let size = cell.px.len();
        if size > BUDGET {
            return;
        }
        self.clock += 1;
        if let Some((old, _)) = self.kept.insert(key, (cell, self.clock)) {
            self.bytes -= old.px.len();
        }
        self.bytes += size;
        while self.bytes > BUDGET {
            let Some(oldest) = self.kept.iter().min_by_key(|(_, (_, used))| *used).map(|(k, _)| *k) else { break };
            if let Some((c, _)) = self.kept.remove(&oldest) {
                self.bytes -= c.px.len();
            }
        }
    }
}

fn cells() -> &'static Mutex<Cells> {
    static CELLS: OnceLock<Mutex<Cells>> = OnceLock::new();
    CELLS.get_or_init(Mutex::default)
}

/// How many bytes the drawn sizes kept hold now.
pub fn kept_bytes() -> usize {
    cells().lock().map_or(0, |c| c.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::textures;

    #[test]
    fn a_stamp_is_drawn_at_its_whole_pixel_size() {
        assert_eq!(whole_size(0.3), 1);
        assert_eq!(whole_size(1.49), 1);
        assert_eq!(whole_size(1.5), 2);
        assert_eq!(whole_size(13.6), 14);
        assert_eq!(whole_size(f32::NAN), 1);
        let chalk = textures::find(textures::CHALK_SCRUB).unwrap();
        let c = cell(chalk, 13.8).unwrap();
        assert_eq!(level_for(13.8, chalk.side()), 13);
        assert_eq!((c.size(), c.side()), (13, 15), "a clear pixel all round");
        // the same size again: the one kept
        assert!(Arc::ptr_eq(&c, &cell(chalk, 14.2).unwrap()));
        assert!(kept_bytes() >= 15 * 15);
        // as large as the picture: read from the picture itself
        assert!(cell(chalk, chalk.side() as f32).is_none());
        assert!(cell(textures::find(textures::PIXEL).unwrap(), 4.0).is_none());
    }

    /// The sizes a shape is drawn at: from its side (at most 1024) down by 0.9 each step, at least a
    /// pixel each, every whole size below 10; a stamp reads the largest not over its whole pixels.
    #[test]
    fn a_shape_is_drawn_at_a_chain_of_sizes_and_a_stamp_reads_the_largest_not_over_it() {
        let l = levels(1024);
        assert_eq!(&l[..6], &[1024, 921, 828, 745, 670, 603]);
        assert_eq!(&l[l.len() - 12..], &[15, 13, 11, 9, 8, 7, 6, 5, 4, 3, 2, 1]);
        assert!(l.windows(2).all(|w| w[1] < w[0] && w[1] as f64 <= w[0] as f64 * 0.9 + 1e-9));
        assert_eq!(levels(4096)[0], 1024);
        assert_eq!(levels(64)[..3], [64, 57, 51]);
        assert_eq!(levels(1), [1]);
        assert_eq!(levels(0), Vec::<usize>::new());
        for (d, n) in [
            (0.4, 1),
            (1.49, 1),
            (1.5, 1),
            (2.0, 2),
            (5.7, 5),
            (9.99, 9),
            (10.5, 9),
            (14.2, 13),
            (60.0, 56),
            (100.0, 97),
            (5000.0, 1024),
        ] {
            assert_eq!(level_for(d, 1024), n, "{d}");
        }
        assert_eq!(level_for(f32::NAN, 1024), 1);
        // a stamp of the picture's size or more reads the picture
        let chalk = textures::find(textures::CHALK_SCRUB).unwrap();
        let side = chalk.side();
        assert!(cell(chalk, side as f32 + 5.0).is_none());
        assert_eq!(cell(chalk, side as f32 - 1.0).map(|c| c.size()), levels(side).into_iter().find(|&n| n < side));
    }

    #[test]
    fn an_anti_aliased_cell_averages_the_stretch_each_pixel_stands_for_its_edges_at_their_middles() {
        // a 6 × 6 picture drawn at 4: the picture's edges at the outer pixels' middles, so each
        // pixel stands for 2 picture pixels and the outer ones half past the picture
        let white = draw(&[255u8; 36], 6, 4);
        let v = |c: &ShapeCell, x: usize, y: usize| c.px[(y + 1) * 6 + x + 1];
        assert_eq!((v(&white, 0, 0), v(&white, 1, 0), v(&white, 1, 1), v(&white, 3, 3)), (64, 128, 255, 64));
        // a 2 × 2 white block at its top left: within the first two pixels both ways, a quarter
        // in each (the outer ones half past the picture, the next ones half on the block)
        let mut pic = vec![0u8; 36];
        for y in 0..2 {
            for x in 0..2 {
                pic[y * 6 + x] = 255;
            }
        }
        let c = draw(&pic, 6, 4);
        assert_eq!((v(&c, 0, 0), v(&c, 1, 0), v(&c, 0, 1), v(&c, 1, 1), v(&c, 2, 2)), (64, 64, 64, 64, 0));
        // the border is clear and the picture's ink is kept (4 of 36 pixels over 3 × 3 drawn)
        assert!(c.px[..6].iter().all(|p| *p == 0));
        let total: f32 = c.px.iter().map(|p| f32::from(*p) / 255.0).sum();
        assert!((total - 9.0 * 4.0 / 36.0).abs() < 0.01, "{total}");
        // one pixel stands for the whole picture
        assert_eq!(draw(&pic, 6, 1).px[4], (255.0 * 4.0 / 36.0_f32).round() as u8);
        // read between pixels: a pixel's middle gives its value, the square's edge half its own
        assert!((white.sample(1.5 / 4.0, 1.5 / 4.0) - 1.0).abs() < 1e-4);
        assert!((white.sample(0.0, 1.5 / 4.0) - 64.0 / 255.0).abs() < 1e-4);
        // mirrored places read alike (here across the middle of a symmetric row)
        let sym = draw(&[0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0], 4, 3);
        for u in [0.1, 0.27, 0.4] {
            assert!((sym.sample(u, 0.5) - sym.sample(1.0 - u, 0.5)).abs() < 1e-4, "{u}");
        }
    }

    /// A hard round filling 31/32 of its square (as round shape pictures do), stamped once at a
    /// whole size, lays a dot about a pixel narrower than its size by its ink, as measured: 2.9,
    /// 3.8, 6.8, 10.5 and 18.3 pixels across at 4, 5, 8, 12 and 20; half covered about half a
    /// pixel inside the round's edge.
    #[test]
    fn a_round_stamp_reaches_about_a_pixel_less_across_than_its_size() {
        let side = 512;
        let mut pic = vec![0u8; side * side];
        for y in 0..side {
            for x in 0..side {
                let (dx, dy) = (x as f32 + 0.5 - 256.0, y as f32 + 0.5 - 256.0);
                if dx.hypot(dy) < 248.0 {
                    pic[y * side + x] = 255;
                }
            }
        }
        for (size, measured) in [(4usize, 2.94f32), (5, 3.76), (8, 6.81), (12, 10.52), (20, 18.31)] {
            let n = level_for(size as f32, side);
            let c = draw(&pic, side, n);
            // the stamp's ink, sampled finely across its square
            let k = 200;
            let mut ink = 0.0;
            for j in 0..k {
                for i in 0..k {
                    ink += c.sample((i as f32 + 0.5) / k as f32, (j as f32 + 0.5) / k as f32);
                }
            }
            let area = ink / (k * k) as f32 * (size * size) as f32;
            let across = 2.0 * (area / std::f32::consts::PI).sqrt();
            assert!((across - measured).abs() < 0.2, "{size}: {across} across, measured {measured}");
        }
    }

    #[test]
    fn a_hard_stamp_reads_whole_pixels_and_nothing_past_them() {
        let disc = textures::find(textures::PIXEL_DISC).unwrap();
        let at = |x: f32, y: f32| hard_sample(disc, 14.0, x / 14.0, y / 14.0);
        // the 14 px disc: all or nothing, symmetric, its rows as a circle in 14 px gives them
        let rows: Vec<usize> =
            (0..14).map(|y| (0..14).filter(|x| at(*x as f32 + 0.5, y as f32 + 0.5) > 0.5).count()).collect();
        assert!((0..14).all(|y| (0..14).all(|x| [0.0, 1.0].contains(&at(x as f32 + 0.5, y as f32 + 0.5)))));
        assert_eq!(rows, rows.iter().rev().copied().collect::<Vec<_>>());
        assert_eq!(rows[7], 14);
        assert!(rows[0] > 0 && rows[0] < 14, "{rows:?}");
        // anywhere inside one pixel reads the same; past the square, nothing
        assert_eq!(at(7.1, 7.2), at(7.9, 7.9));
        assert_eq!(hard_sample(disc, 14.0, -0.01, 0.5), 0.0);
        assert_eq!(hard_sample(disc, 14.0, 1.0, 0.5), 0.0);
        // a one-pixel shape: its square, whatever the stamp's size
        let pixel = textures::find(textures::PIXEL).unwrap();
        assert_eq!((hard_sample(pixel, 3.0, 0.5, 0.5), hard_sample(pixel, 3.0, 1.2, 0.5)), (1.0, 0.0));
    }

    #[test]
    fn drawn_sizes_are_kept_within_their_budget() {
        let mut c = Cells::default();
        let big = |n: usize| Arc::new(ShapeCell { n, px: vec![0; n * n] });
        let side = 2048; // 4 MB each
        for k in 0..12 {
            c.keep((1, k), big(side));
            assert!(c.bytes <= BUDGET);
        }
        assert_eq!(c.kept.len(), BUDGET / (side * side));
        // the ones used last stay
        assert!(c.take((1, 11)).is_some());
        assert!(c.take((1, 0)).is_none());
    }
}
