//! The stroke effect: an outline by distance from the layer's edge.
//!
//! Each pixel's distance to the nearest covered pixel (any alpha) and to the nearest pixel not
//! fully covered is found between pixel centres; an outside stroke counts from the first, an
//! inside one from the second, a centred one from both. Narrow strokes look along rows and then
//! columns within a window as wide as the stroke (so their corners reach a little further than
//! their sides); from 45 pixels on the distances are exact.
//!
//! Only the distances the alignment reads are found, rows and columns are shared among threads,
//! and a window's search stops once nothing further along can be nearer; the distances are the
//! same to the bit as looking at every pixel of the window.

use super::StrokeAlign;
use super::render::{Img, in_bands};
use crate::colour::Rgba;

/// From this width (working pixels) on, distances are found without a window.
const WIDE: f32 = 45.0;
/// What a distance reads as where nothing is found.
const FAR: f32 = 2048.0;
/// A row distance (along a row, in whole pixels) where no seed is in the window.
const NONE: u8 = u8::MAX;

/// Draws a stroke `w` pixels wide round `img`'s covered part, in place (the picture is grown
/// for it already).
pub(super) fn stroke(img: &mut Img, w: f32, align: StrokeAlign, colour: Rgba, anti_alias: bool) {
    if !super::positive(w) || img.w == 0 || img.h == 0 {
        return;
    }
    let (iw, ih) = (img.w, img.h);
    // covered and fully covered as an 8-bit picture holds them: alpha × 255 rounding above 0
    // (from a half on), and below 255 (under 254.5)
    let n = (w.floor() as usize).max(1) + usize::from(anti_alias);
    let field = |seed: &(dyn Fn(&[f32; 4]) -> bool + Sync)| {
        let mut seeds = vec![false; iw * ih];
        let px = &img.px;
        in_bands(&mut seeds, iw, &|y0, band| {
            for (s, p) in band.iter_mut().zip(px.get(y0 * iw..).unwrap_or_default()) {
                *s = seed(p);
            }
        });
        if w >= WIDE { exact(&seeds, iw, ih) } else { windowed(&seeds, iw, ih, n) }
    };
    let to_covered = (align != StrokeAlign::Inside).then(|| field(&|p| p[3] * 255.0 >= 0.5));
    let to_open = (align != StrokeAlign::Outside).then(|| field(&|p| p[3] * 255.0 < 254.5));
    let half = if align == StrokeAlign::Center { w / 2.0 } else { w };
    let c = colour.clamped();
    let paint = [c.r * c.a, c.g * c.a, c.b * c.a, c.a];
    let distance = |field: &Option<Vec<f32>>, i: usize| field.as_ref().and_then(|f| f.get(i)).copied().unwrap_or(FAR);
    in_bands(&mut img.px, iw, &|y0, band| {
        for (k, p) in band.iter_mut().enumerate() {
            let i = y0 * iw + k;
            let d = match align {
                StrokeAlign::Outside => distance(&to_covered, i),
                StrokeAlign::Inside => distance(&to_open, i),
                StrokeAlign::Center => distance(&to_covered, i).max(distance(&to_open, i)),
            };
            if d > half + 1.0 {
                continue;
            }
            let mut cov = if anti_alias {
                let t = ((d - half) / 0.9).clamp(0.0, 1.0);
                1.0 - t * t * (3.0 - 2.0 * t)
            } else {
                1.0
            };
            if anti_alias && align == StrokeAlign::Center {
                cov *= 1.0 - (2.0 - w).max(0.0) * 0.6 * (p[3] - 0.5).abs();
            }
            let s = paint.map(|v| v * cov);
            *p = match align {
                // the layer over its stroke
                StrokeAlign::Outside => over(*p, s),
                StrokeAlign::Center => over(s, *p),
                // the stroke over the layer's colour made opaque, kept within the layer
                StrokeAlign::Inside => {
                    let a = p[3];
                    if a <= 0.0 {
                        [0.0; 4]
                    } else {
                        let opaque = [p[0] / a, p[1] / a, p[2] / a, 1.0];
                        over(s, opaque).map(|v| v * a)
                    }
                }
            };
        }
    });
}

/// `top` over `under`, both premultiplied.
fn over(top: [f32; 4], under: [f32; 4]) -> [f32; 4] {
    let keep = 1.0 - top[3];
    [top[0] + under[0] * keep, top[1] + under[1] * keep, top[2] + under[2] * keep, top[3] + under[3] * keep]
}

/// Each pixel's distance to the nearest `seed` pixel, looking `n` pixels along its row and then
/// `n` along its column; [`FAR`] where none is in reach.
fn windowed(seed: &[bool], w: usize, h: usize, n: usize) -> Vec<f32> {
    let n = n.min(usize::from(NONE) - 1);
    // along the rows: the nearest seed either way, if within `n`
    let mut row = vec![NONE; w * h];
    in_bands(&mut row, w, &|y0, band| {
        for (dy, out) in band.chunks_mut(w.max(1)).enumerate() {
            let seeds = seed.get((y0 + dy) * w..(y0 + dy + 1) * w).unwrap_or_default();
            let mut last: Option<usize> = None;
            for (x, (o, s)) in out.iter_mut().zip(seeds).enumerate() {
                if *s {
                    last = Some(x);
                }
                if let Some(l) = last.filter(|l| x - l <= n) {
                    *o = (x - l) as u8;
                }
            }
            let mut next: Option<usize> = None;
            for (x, (o, s)) in out.iter_mut().zip(seeds).enumerate().rev() {
                if *s {
                    next = Some(x);
                }
                if let Some(r) = next.filter(|r| r - x <= n) {
                    *o = (*o).min((r - x) as u8);
                }
            }
        }
    });
    // then down the columns: the nearest of the rows' distances, `j` rows away; the search goes
    // out from the pixel's own row and stops once rows that far can't be nearer (a distance
    // `j` rows away is at least `j`)
    let span = 2 * n + 1;
    let ni = n as isize;
    let table: Vec<f32> = (0..=n).flat_map(|d| (-ni..=ni).map(move |j| (d as f32).hypot(j as f32))).collect();
    let at = |d: u8, j: isize| table.get(usize::from(d) * span + (j + ni) as usize).copied().unwrap_or(FAR);
    let mut out = vec![FAR; w * h];
    in_bands(&mut out, w, &|y0, band| {
        for (dy, out) in band.chunks_mut(w.max(1)).enumerate() {
            let y = (y0 + dy) as isize;
            let row_at = |j: isize| {
                let yy = y + j;
                (yy >= 0 && (yy as usize) < h).then(|| row.get(yy as usize * w..(yy as usize + 1) * w)).flatten()
            };
            let rows: Vec<Option<&[u8]>> = (-ni..=ni).map(row_at).collect();
            let row_j = |j: isize| rows.get((j + ni) as usize).copied().flatten();
            for (x, o) in out.iter_mut().enumerate() {
                let mut best = FAR;
                for j in 0..=ni {
                    if j as f32 >= best {
                        break;
                    }
                    for j in if j == 0 { [0, 0] } else { [-j, j] } {
                        if let Some(&d) = row_j(j).and_then(|r| r.get(x)).filter(|d| **d != NONE) {
                            best = best.min(at(d, j));
                        }
                    }
                }
                *o = best;
            }
        }
    });
    out
}

/// Each pixel's exact distance to the nearest `seed` pixel ([`FAR`] when there is none): the
/// squared distances along rows, then the lower envelope of parabolas down each column.
fn exact(seed: &[bool], w: usize, h: usize) -> Vec<f32> {
    let inf = 1.0e20f64;
    // along each row, both ways; then laid out column by column (a column a row)
    let mut f = vec![inf; w * h];
    in_bands(&mut f, w, &|y0, band| {
        for (dy, out) in band.chunks_mut(w.max(1)).enumerate() {
            let seeds = seed.get((y0 + dy) * w..(y0 + dy + 1) * w).unwrap_or_default();
            let mut last: Option<usize> = None;
            for (x, (v, s)) in out.iter_mut().zip(seeds).enumerate() {
                if *s {
                    last = Some(x);
                }
                if let Some(l) = last {
                    *v = ((x - l) as f64).powi(2);
                }
            }
            last = None;
            for (x, (v, s)) in out.iter_mut().zip(seeds).enumerate().rev() {
                if *s {
                    last = Some(x);
                }
                if let Some(l) = last {
                    *v = v.min(((l - x) as f64).powi(2));
                }
            }
        }
    });
    let columns = transposed(&f, w, h, inf);
    let mut by_column = vec![FAR; w * h];
    in_bands(&mut by_column, h, &|x0, band| {
        let mut scratch = Envelope::default();
        let mut d = vec![0.0f64; h];
        for (dx, out) in band.chunks_mut(h.max(1)).enumerate() {
            let column = columns.get((x0 + dx) * h..(x0 + dx + 1) * h).unwrap_or_default();
            scratch.lower(column, &mut d);
            for (o, v) in out.iter_mut().zip(&d) {
                *o = if *v >= inf / 2.0 { FAR } else { (v.sqrt() as f32).min(FAR) };
            }
        }
    });
    transposed(&by_column, h, w, FAR)
}

/// `src` (rows of `w`, `h` of them) laid out column by column: `h`-long rows, `w` of them.
fn transposed<T: Copy + Send + Sync>(src: &[T], w: usize, h: usize, fill: T) -> Vec<T> {
    let mut out = vec![fill; w * h];
    in_bands(&mut out, h, &|x0, band| {
        let cols = band.len() / h.max(1);
        for y in 0..h {
            let from = src.get(y * w + x0..y * w + x0 + cols).unwrap_or_default();
            for (dx, v) in from.iter().enumerate() {
                if let Some(o) = band.get_mut(dx * h + y) {
                    *o = *v;
                }
            }
        }
    });
    out
}

/// The parabolas kept by the lower envelope, kept between lines so as not to be made again.
#[derive(Default)]
struct Envelope {
    finite: Vec<usize>,
    v: Vec<usize>,
    z: Vec<f64>,
}

impl Envelope {
    /// The squared distance transform of one line: `d[q]` = min over p of (q − p)² + f[p] (the
    /// lower envelope of the parabolas rooted at each finite `f[p]`).
    fn lower(&mut self, f: &[f64], d: &mut [f64]) {
        let inf = 1.0e20f64;
        let fq = |q: usize| f.get(q).copied().unwrap_or(inf);
        self.finite.clear();
        self.finite.extend((0..f.len()).filter(|&q| fq(q) < inf));
        let Some((&first, rest)) = self.finite.split_first() else {
            d.iter_mut().for_each(|x| *x = inf);
            return;
        };
        // the parabolas kept, and where each starts to be the lowest
        let (v, z) = (&mut self.v, &mut self.z);
        v.clear();
        z.clear();
        v.push(first);
        z.push(f64::NEG_INFINITY);
        for &q in rest {
            while let (Some(&p), Some(&from)) = (v.last(), z.last()) {
                let s = ((fq(q) + (q * q) as f64) - (fq(p) + (p * p) as f64)) / (2.0 * (q as f64 - p as f64));
                if s <= from && v.len() > 1 {
                    v.pop();
                    z.pop();
                    continue;
                }
                v.push(q);
                z.push(s);
                break;
            }
        }
        let mut j = 0usize;
        for (q, out) in d.iter_mut().enumerate() {
            while z.get(j + 1).is_some_and(|s| *s < q as f64) {
                j += 1;
            }
            let p = v.get(j).copied().unwrap_or(first);
            *out = (q as f64 - p as f64).powi(2) + fq(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_windowed_distances_agree_within_the_window() {
        let (w, h) = (40, 30);
        let mut seed = vec![false; w * h];
        for (x, y) in [(5, 5), (30, 20), (20, 10)] {
            seed[y * w + x] = true;
        }
        let e = exact(&seed, w, h);
        let n = windowed(&seed, w, h, 6);
        for y in 0..h {
            for x in 0..w {
                let truth = [(5, 5), (30, 20), (20, 10)]
                    .iter()
                    .map(|&(sx, sy)| ((x as f32 - sx as f32).powi(2) + (y as f32 - sy as f32).powi(2)).sqrt())
                    .fold(f32::MAX, f32::min);
                assert!((e[y * w + x] - truth).abs() < 1e-3, "{x},{y}: {} vs {truth}", e[y * w + x]);
                if truth <= 6.0 {
                    assert!((n[y * w + x] - truth).abs() < 1e-3);
                }
            }
        }
        assert!(exact(&[false; 4], 2, 2).iter().all(|d| *d == FAR));
    }
}
