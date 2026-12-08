//! The effects' wide blurs worked out on a smaller picture: the Gaussian of σ run twice (each time
//! with the picture's edge pixels repeated past its edges) is, once σ is several pixels wide, all
//! but the same as the picture averaged down `k` times smaller in blocks of `k` × `k`, blurred
//! there by Gaussians `k` times narrower and brought back up between its pixels. Its taps no longer
//! grow with the radius: a blur of radius 200 takes about what one of 30 takes.
//!
//! To keep the edges as the two full-size blurs make them, the picture is first grown by its edge
//! pixels repeated as far as a Gaussian reaches, and after the first blur what lies past the edges
//! is set again to the blurred edge (the second full-size blur repeats the first's edge pixels, not
//! the picture's). The narrower Gaussians are narrowed by what the averaging down and the bringing
//! up spread themselves, so the whole spreads as the full-size blurs do. What lies far enough from
//! anything shown stays clear to the bit.

use super::render::{CLEAR, Img, in_bands};

/// The narrowest a shrunk blur's Gaussian is in its smaller picture (pixels): a Gaussian of σ is
/// worked out `⌊σ / this⌋` times smaller, so from σ = 8 (radius 30) on. Within a level of the
/// full-size blur's pixels from there on.
const NARROWEST: f32 = 4.0;

/// The most times smaller a blur is worked out.
const MOST_SHRUNK: usize = 1024;

/// How many times smaller the effects' blur of σ (its Gaussian run twice) is worked out: 1, the
/// full-size picture, for a Gaussian narrower than twice [`NARROWEST`].
pub(super) fn shrink_for(sigma: f32) -> usize {
    if !super::positive(sigma) || !sigma.is_finite() {
        return 1;
    }
    ((sigma / NARROWEST).floor() as usize).clamp(1, MOST_SHRUNK)
}

/// The spread each of the two Gaussians has in a picture `k` times smaller, for the two of σ over
/// the full-size picture: what averaging down in blocks of `k` ((k² − 1) / 12) and bringing back
/// up between the pixels ((k² − 1) / 6) spread taken off the two's 2 σ², the rest shared by two.
pub(super) fn shrunk_sigma(sigma: f32, k: usize) -> f32 {
    let k = k.max(1) as f32;
    let own = (k * k - 1.0) / 4.0;
    ((2.0 * sigma * sigma - own).max(0.0) / 2.0).sqrt() / k
}

/// The effects' blur of `img` (the Gaussian of σ = `sigma`, twice, the edge pixels repeated past
/// the edges) worked out `k` times smaller; `gaussian` runs one Gaussian over a picture (across its
/// rows, then down its columns, the edge pixels repeated).
pub(super) fn blur_twice_shrunk(img: &mut Img, sigma: f32, k: usize, gaussian: &dyn Fn(&mut Img, f32)) {
    let (w, h) = (img.w, img.h);
    if w == 0 || h == 0 || k < 2 {
        return;
    }
    // the picture grown by its edge pixels as far as a full-size Gaussian reaches and a block more,
    // in whole blocks
    let reach = (sigma * 4.0).ceil().clamp(1.0, 4096.0) as usize;
    let grown = (reach.div_ceil(k) + 1) * k;
    let mut small = averaged_down(img, k, grown);
    let narrow = shrunk_sigma(sigma, k);
    gaussian(&mut small, narrow);
    // the second blur repeats the first's edge pixels: the full-size picture's first and last
    // pixels lie at these places in the smaller one
    let place = |i: usize| (grown + i) as f32 / k as f32 + 0.5 / k as f32 - 0.5;
    let (across, down) = ((place(0), place(w - 1)), (place(0), place(h - 1)));
    edges_again(&mut small, across, down);
    gaussian(&mut small, narrow);
    *img = brought_up(&small, k, grown, (w, h));
}

/// `img` grown by `grown` pixels on each side (its edge pixels repeated) and averaged down in blocks
/// of `k` × `k`, across its rows and then down its columns.
fn averaged_down(img: &Img, k: usize, grown: usize) -> Img {
    let (w, h) = (img.w, img.h);
    let sw = (w + 2 * grown).div_ceil(k);
    let sh = (h + 2 * grown).div_ceil(k);
    let share = 1.0 / k as f32;
    // the full-size pixels block `i` takes along a side `n` long (the edge ones repeated)
    let from = |i: usize, n: usize| (i * k..(i + 1) * k).map(move |j| j.saturating_sub(grown).min(n - 1));
    let mut rows = vec![CLEAR; h * sw];
    in_bands(&mut rows, sw, &|y0, band| {
        for (dy, out) in band.chunks_mut(sw).enumerate() {
            let row = img.px.get((y0 + dy) * w..(y0 + dy + 1) * w).unwrap_or_default();
            for (i, o) in out.iter_mut().enumerate() {
                let mut sum = [0.0f32; 4];
                for x in from(i, w) {
                    let p = row.get(x).copied().unwrap_or(CLEAR);
                    for (s, v) in sum.iter_mut().zip(p) {
                        *s += v;
                    }
                }
                *o = sum.map(|s| s * share);
            }
        }
    });
    let mut small = Img::new(sw, sh);
    in_bands(&mut small.px, sw, &|j0, band| {
        for (dj, out) in band.chunks_mut(sw).enumerate() {
            let mut sum = vec![[0.0f32; 4]; sw];
            for y in from(j0 + dj, h) {
                let row = rows.get(y * sw..(y + 1) * sw).unwrap_or_default();
                for (s, p) in sum.iter_mut().zip(row) {
                    for (s, v) in s.iter_mut().zip(p) {
                        *s += v;
                    }
                }
            }
            for (o, s) in out.iter_mut().zip(sum) {
                *o = s.map(|s| s * share);
            }
        }
    });
    small
}

/// Where `u` (a place along a side `n` pixels long) falls between two pixels: the first of them
/// and how far towards the next (the end pixels past the ends).
fn between(u: f32, n: usize) -> (usize, usize, f32) {
    let last = n.saturating_sub(1);
    let u = u.clamp(0.0, last as f32);
    let i = (u.floor() as usize).min(last);
    (i, (i + 1).min(last), u - i as f32)
}

/// `a` and `b` mixed, `t` of the way from `a` to `b`.
fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let s = 1.0 - t;
    [a[0] * s + b[0] * t, a[1] * s + b[1] * t, a[2] * s + b[2] * t, a[3] * s + b[3] * t]
}

/// What lies before `across.0` or past `across.1` in each row of `img` set to the row's value
/// there, then the rows before `down.0` or past `down.1` set to the picture's there.
fn edges_again(img: &mut Img, across: (f32, f32), down: (f32, f32)) {
    let (w, h) = (img.w, img.h);
    for row in img.px.chunks_mut(w.max(1)) {
        let at = |u: f32| {
            let (i, j, t) = between(u, w);
            mix(row.get(i).copied().unwrap_or(CLEAR), row.get(j).copied().unwrap_or(CLEAR), t)
        };
        let (first, last) = (at(across.0), at(across.1));
        for (x, p) in row.iter_mut().enumerate() {
            if (x as f32) < across.0 {
                *p = first;
            } else if (x as f32) > across.1 {
                *p = last;
            }
        }
    }
    let row_at = |px: &[[f32; 4]], v: f32| -> Vec<[f32; 4]> {
        let (i, j, t) = between(v, h);
        let a = px.get(i * w..(i + 1) * w).unwrap_or_default();
        let b = px.get(j * w..(j + 1) * w).unwrap_or_default();
        a.iter().zip(b).map(|(a, b)| mix(*a, *b, t)).collect()
    };
    let (first, last) = (row_at(&img.px, down.0), row_at(&img.px, down.1));
    for (y, row) in img.px.chunks_mut(w.max(1)).enumerate() {
        if (y as f32) < down.0 {
            row.copy_from_slice(&first);
        } else if (y as f32) > down.1 {
            row.copy_from_slice(&last);
        }
    }
}

/// The full-size picture (`w` × `h`) brought back up from `small` (`k` times smaller, grown by
/// `grown` full-size pixels on each side): each pixel mixed from the four smaller ones around its
/// middle, across and then down.
fn brought_up(small: &Img, k: usize, grown: usize, (w, h): (usize, usize)) -> Img {
    let (sw, sh) = (small.w, small.h);
    let place = |i: usize| (grown + i) as f32 / k as f32 + 0.5 / k as f32 - 0.5;
    let cols: Vec<(usize, usize, f32)> = (0..w).map(|x| between(place(x), sw)).collect();
    let mut wide = vec![CLEAR; sh * w];
    in_bands(&mut wide, w, &|j0, band| {
        for (dj, out) in band.chunks_mut(w).enumerate() {
            let row = small.px.get((j0 + dj) * sw..(j0 + dj + 1) * sw).unwrap_or_default();
            for (o, &(i, j, t)) in out.iter_mut().zip(&cols) {
                *o = mix(row.get(i).copied().unwrap_or(CLEAR), row.get(j).copied().unwrap_or(CLEAR), t);
            }
        }
    });
    let mut out = Img::new(w, h);
    in_bands(&mut out.px, w, &|y0, band| {
        for (dy, out) in band.chunks_mut(w).enumerate() {
            let (i, j, t) = between(place(y0 + dy), sh);
            let a = wide.get(i * w..(i + 1) * w).unwrap_or_default();
            let b = wide.get(j * w..(j + 1) * w).unwrap_or_default();
            for ((o, a), b) in out.iter_mut().zip(a).zip(b) {
                *o = mix(*a, *b, t);
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::render::{SIGMA_PER_RADIUS, effect_blur, gaussian_blur};

    /// A `w` × `h` picture as hard on a blur as a layer gets: discs with sharp edges in colour,
    /// one-pixel lines, a patch of noise, and paint touching every edge (a picture cropped to what
    /// is painted, as a blur kept within its bounds gets it), the rest clear.
    fn hard(w: usize, h: usize) -> Img {
        let mut img = Img::new(w, h);
        let mut seed = 0x2545_f491_u32;
        for y in 0..h {
            for x in 0..w {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let (fx, fy) = (x as f32, y as f32);
                let disc = |cx: f32, cy: f32, r: f32| f32::from((fx - cx).hypot(fy - cy) < r);
                let mut a = disc(w as f32 * 0.3, h as f32 * 0.4, h as f32 * 0.2)
                    .max(disc(w as f32 * 0.75, h as f32 * 0.7, h as f32 * 0.12) * 0.6);
                if (x + 3 * y) % 37 == 0 || x == w / 2 {
                    a = a.max(0.9);
                }
                if x > w * 6 / 10 && x < w * 9 / 10 && y < h / 3 {
                    a = a.max((seed % 1000) as f32 / 1000.0);
                }
                if x == 0 || y == 0 || x == w - 1 || (y == h - 1 && x % 7 < 3) {
                    a = 1.0;
                }
                img.px[y * w + x] = [a * fx / w as f32, a * 0.5, a * (1.0 - fy / h as f32), a];
            }
        }
        img
    }

    /// The effect's blur as the full-size Gaussians make it.
    fn full_size(img: &Img, r: f32) -> Img {
        let mut out = img.clone();
        gaussian_blur(&mut out, SIGMA_PER_RADIUS * r);
        gaussian_blur(&mut out, SIGMA_PER_RADIUS * r);
        out
    }

    /// The most two pictures differ by in levels of 255 (each channel rounded as stored), and by
    /// how much on average (in levels, unrounded).
    fn levels_apart(a: &Img, b: &Img) -> (u32, f64) {
        let level = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as i32;
        let mut most = 0;
        let mut total = 0.0;
        for (p, q) in a.px.iter().zip(&b.px) {
            for c in 0..4 {
                most = most.max((level(p[c]) - level(q[c])).unsigned_abs());
                total += f64::from((p[c] - q[c]).abs()) * 255.0;
            }
        }
        (most, total / (a.px.len().max(1) * 4) as f64)
    }

    /// Below radius 30 the blur is the full-size one's to the bit; from there on it is worked out
    /// smaller.
    #[test]
    fn narrow_blurs_stay_the_full_size_ones_to_the_bit() {
        assert_eq!(shrink_for(SIGMA_PER_RADIUS * 29.0), 1);
        assert_eq!(shrink_for(SIGMA_PER_RADIUS * 30.0), 2);
        assert_eq!(shrink_for(SIGMA_PER_RADIUS * 200.0), 13);
        assert_eq!(shrink_for(0.0), 1);
        assert_eq!(shrink_for(f32::NAN), 1);
        assert_eq!(shrink_for(f32::INFINITY), 1);
        let img = hard(160, 120);
        for r in [0.5, 2.0, 7.5, 16.0, 20.0, 29.0] {
            let mut quick = img.clone();
            effect_blur(&mut quick, r);
            assert_eq!(quick, full_size(&img, r), "radius {r}");
        }
    }

    /// From radius 30 on, the blur worked out smaller gives the full-size blur's pixels within a
    /// level (edges, lines and noise alike), and what lies far from anything shown stays clear.
    #[test]
    fn wide_blurs_stay_within_a_level_of_the_full_size_ones() {
        let img = hard(300, 220);
        for r in [30.0, 40.0, 61.0, 100.0, 200.0] {
            let mut quick = img.clone();
            effect_blur(&mut quick, r);
            let (most, mean) = levels_apart(&quick, &full_size(&img, r));
            println!("radius {r}: at most {most} level apart, {mean:.3} on average");
            assert!(most <= 1, "radius {r}: {most} levels apart");
            assert!(mean < 0.25, "radius {r}: {mean:.3} levels apart on average");
        }
        // a dot in a wide clear picture, grown for the blur as the effect grows it: the same
        // within a level, and clear to the bit where it doesn't reach
        let (w, h, r) = (900, 700, 100.0);
        let mut dot = Img::new(w, h);
        for y in 340..360 {
            for x in 440..460 {
                dot.px[y * w + x] = [0.2, 0.4, 0.6, 1.0];
            }
        }
        let mut quick = dot.clone();
        effect_blur(&mut quick, r);
        assert!(levels_apart(&quick, &full_size(&dot, r)).0 <= 1);
        assert!(quick.px[350 * w + 450][3] > 0.0);
        // (as far as the two full-size Gaussians reach, 4 σ each, and a block more each way)
        let sigma = SIGMA_PER_RADIUS * r;
        let reach = 2 * (sigma * 4.0).ceil() as usize + 2 * shrink_for(sigma) + 2;
        for (i, p) in quick.px.iter().enumerate() {
            let (x, y) = (i % w, i / w);
            if x + reach < 440 || y + reach < 340 || x > 460 + reach || y > 360 + reach {
                assert_eq!(*p, CLEAR, "({x}, {y})");
            }
        }
        let mut clear = Img::new(400, 300);
        effect_blur(&mut clear, 150.0);
        assert!(clear.px.iter().all(|p| *p == CLEAR));
        // the smallest pictures keep their size and a sensible colour
        for (w, h) in [(1, 1), (1, 9), (11, 1), (5, 3)] {
            let mut tiny = Img::new(w, h);
            tiny.px.fill([0.25, 0.5, 0.0, 0.5]);
            effect_blur(&mut tiny, 120.0);
            assert_eq!((tiny.w, tiny.h, tiny.px.len()), (w, h, w * h));
            for p in &tiny.px {
                assert!(p.iter().zip([0.25, 0.5, 0.0, 0.5]).all(|(a, b)| (a - b).abs() < 1.0e-5), "{p:?}");
            }
        }
    }

    /// The spread each smaller Gaussian has: the two full-size ones' spread less what averaging down
    /// and bringing up spread, shared by two.
    #[test]
    fn the_smaller_gaussians_spread_what_is_left() {
        assert!((shrunk_sigma(10.0, 1) - 10.0).abs() < 1.0e-5);
        for (sigma, k) in [(8.1f32, 2usize), (27.0, 6), (54.0, 13)] {
            let s = shrunk_sigma(sigma, k) * k as f32;
            let total = 2.0 * s * s + (k * k - 1) as f32 / 4.0;
            assert!((total - 2.0 * sigma * sigma).abs() < 1.0e-2, "σ {sigma}, k {k}: {total}");
        }
    }

    /// The effect's blur of radius 200 over a 1080² layer (grown by 200 on each side, as a blur
    /// past its bounds grows it), where the full-size Gaussians take 433 taps a pixel each way,
    /// four times: within a bound on the PC in a release build, and in a debug build within one as
    /// loose as such a build needs (70 to 170 ms measured in one).
    #[test]
    fn a_blur_of_radius_200_over_1080_squared_keeps_within_its_time() {
        let release = !cfg!(debug_assertions);
        let img = hard(1080, 1080).padded((200, 200, 200, 200));
        let mut best = f64::INFINITY;
        for _ in 0..3 {
            let mut work = img.clone();
            let start = std::time::Instant::now();
            effect_blur(&mut work, 200.0);
            best = best.min(start.elapsed().as_secs_f64() * 1000.0);
            std::hint::black_box(&work);
        }
        let bound = if release { 150.0 } else { 1500.0 };
        println!("the effect's blur of radius 200 over {}²: {best:.1} ms (bound {bound} ms)", img.w);
        assert!(best < bound, "{best:.1} ms");
    }
}
