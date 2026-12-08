//! The stock brushes' pictures: our own, drawn here in code like the others, each to the size,
//! proportions, tone, coverage and feature size of the brushes it is made for (the numbers below).
//! Grains are drawn at the size they repeat at on the canvas (a picture pixel per canvas pixel at a
//! scale of 1) and repeat seamlessly; shapes sit in their proportions in the middle of a square.

use std::f32::consts::{PI, TAU};

use super::{hash, smooth};

/// Value noise on a lattice repeating every `period` cells across and down (each its own), so a
/// picture of whole periods repeats seamlessly.
fn lattice(x: f32, y: f32, (px, py): (i32, i32), seed: u32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (smooth(x - xi as f32), smooth(y - yi as f32));
    let (px, py) = (px.max(1), py.max(1));
    let at = |i: i32, j: i32| hash(i.rem_euclid(px), j.rem_euclid(py), seed);
    let top = at(xi, yi) + (at(xi + 1, yi) - at(xi, yi)) * fx;
    let bottom = at(xi, yi + 1) + (at(xi + 1, yi + 1) - at(xi, yi + 1)) * fx;
    top + (bottom - top) * fy
}

/// [`lattice`] noise in `octaves` layers, each twice as fine as the last, 0..1.
fn layers(x: f32, y: f32, (px, py): (i32, i32), octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut f) = (0.0, 0.5, 0.0, 1i32);
    for o in 0..octaves {
        let k = f as f32;
        sum += amp * lattice(x * k, y * k, (px.saturating_mul(f), py.saturating_mul(f)), seed.wrapping_add(o * 7919));
        norm += amp;
        amp *= 0.5;
        f = f.saturating_mul(2);
    }
    sum / norm
}

/// Noise that never repeats within a picture (for shapes).
const FREE: (i32, i32) = (1 << 22, 1 << 22);

/// A normal value for pixel (`i`, `j`), from two hashes.
fn gauss(i: i32, j: i32, seed: u32) -> f32 {
    let u1 = hash(i, j, seed).max(1e-7);
    let u2 = hash(i, j, seed.wrapping_add(1));
    (-2.0 * u1.ln()).sqrt() * (TAU * u2).cos()
}

/// A square of `n` from `f(i, j, x, y)` (the pixel, and its centre over 0..1 each way).
fn floats(n: usize, f: impl Fn(i32, i32, f32, f32) -> f32) -> Vec<f32> {
    let mut out = Vec::with_capacity(n * n);
    for j in 0..n {
        for i in 0..n {
            out.push(f(i as i32, j as i32, (i as f32 + 0.5) / n as f32, (j as f32 + 0.5) / n as f32));
        }
    }
    out
}

fn bytes(v: impl Iterator<Item = f32>) -> Vec<u8> {
    v.map(|x| if x.is_finite() { x.round().clamp(0.0, 255.0) as u8 } else { 0 }).collect()
}

/// Values brought to a grey of `mean` and spread `std` (0..255).
fn toned(v: &[f32], mean: f32, std: f32) -> Vec<u8> {
    let n = v.len().max(1) as f64;
    let m = v.iter().map(|x| f64::from(*x)).sum::<f64>() / n;
    let s = (v.iter().map(|x| (f64::from(*x) - m).powi(2)).sum::<f64>() / n).sqrt().max(1e-9);
    bytes(v.iter().map(|x| ((f64::from(*x) - m) / s * f64::from(std) + f64::from(mean)) as f32))
}

/// The value `share` of `v` lies over.
fn over_share(v: &[f32], share: f32) -> f32 {
    let mut sorted: Vec<f32> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if sorted.is_empty() {
        return 0.0;
    }
    let k = (((1.0 - share.clamp(0.0, 1.0)) * sorted.len() as f32) as usize).min(sorted.len() - 1);
    let (_, at, _) = sorted.select_nth_unstable_by(k, f32::total_cmp);
    *at
}

// ---- grains ----

pub(super) fn fine_noise() -> Vec<u8> {
    bytes(floats(512, |i, j, _, _| 127.5 + 31.65 * gauss(i, j, 301)).into_iter())
}

pub(super) fn dark_speckle() -> Vec<u8> {
    bytes(floats(512, |i, j, _, _| 10.0 + 24.0 * (0.6 * gauss(i, j, 311)).exp()).into_iter())
}

pub(super) fn sketch_paper() -> Vec<u8> {
    let v = floats(1024, |i, j, x, y| {
        0.55 * gauss(i, j, 321)
            + 0.35 * (layers(x * 256.0, y * 256.0, (256, 256), 2, 323) - 0.5) * 6.0
            + 0.25 * (layers(x * 16.0, y * 16.0, (16, 16), 3, 325) - 0.5) * 6.0
    });
    toned(&v, 98.7, 15.3)
}

/// Short bright strands, slightly bent, laid over a square of `n` (wrapping at its sides): their
/// brightness at each pixel.
fn strands(n: usize, count: i32, seed: u32, (shortest, longest): (f32, f32)) -> Vec<f32> {
    let mut out = vec![0.0f32; n * n];
    let side = n as f32;
    for k in 0..count {
        let r = |c: i32| hash(k * 6 + c, 7, seed);
        let (cx, cy, a, bend) = (r(0) * side, r(1) * side, r(2) * PI, (r(3) - 0.5) * 2.0);
        let length = shortest + r(4) * (longest - shortest);
        let bright = 0.4 + 0.6 * r(5);
        let steps = (length * 2.0) as i32;
        for s in 0..steps {
            let t = s as f32 / (steps - 1).max(1) as f32 - 0.5;
            let turn = a + bend * t;
            let (px, py) = (cx + turn.cos() * t * length, cy + turn.sin() * t * length);
            let (ix, iy) = ((px as i64).rem_euclid(n as i64) as usize, (py as i64).rem_euclid(n as i64) as usize);
            for (dy, b) in [(0, bright), (1, bright * 0.5)] {
                if let Some(p) = out.get_mut(((iy + dy) % n) * n + ix) {
                    *p = p.max(b);
                }
            }
        }
    }
    out
}

pub(super) fn fibre_mat() -> Vec<u8> {
    let fibres = strands(1024, 2600, 337, (8.0, 40.0));
    let v = floats(1024, |i, j, x, y| {
        let base = 0.6 * gauss(i, j, 331)
            + (layers(x * 64.0, y * 64.0, (64, 64), 3, 333) - 0.5) * 3.0
            + (layers(x * 8.0, y * 8.0, (8, 8), 3, 335) - 0.5) * 2.0;
        base + 2.2 * fibres.get(j as usize * 1024 + i as usize).copied().unwrap_or(0.0)
    });
    toned(&v, 116.9, 17.5)
}

pub(super) fn flakes() -> Vec<u8> {
    let v = floats(1024, |i, j, x, y| {
        let f = layers(x * 128.0, y * 320.0, (128, 320), 2, 341);
        let m = layers(x * 12.0, y * 30.0, (12, 30), 2, 343);
        let flake = smooth((f + (m - 0.5) * 0.4 - 0.56) * 7.0);
        0.35 * gauss(i, j, 345) + 3.0 * flake + (layers(x * 32.0, y * 64.0, (32, 64), 2, 347) - 0.5) * 1.5
    });
    toned(&v, 107.0, 26.7)
}

/// A paper's relief: a height field of `cells` across and `down` cells down, lit from the side
/// (its slopes), with a little noise, at a grey of `mean` and spread `std`.
fn relief((cells, down): (i32, i32), seed: u32, mean: f32, std: f32, noise: f32) -> Vec<u8> {
    let n = 1024usize;
    let h = floats(n, |_, _, x, y| layers(x * cells as f32, y * down as f32, (cells, down), 4, seed));
    let at = |i: usize, j: usize| h.get((j % n) * n + (i % n)).copied().unwrap_or(0.0);
    let slope: Vec<f32> = (0..n * n)
        .map(|k| {
            let (i, j) = (k % n, k / n);
            (at(i + 1, j) - at(i + n - 1, j)) + 0.4 * (at(i, j + 1) - at(i, j + n - 1))
        })
        .collect();
    let m = slope.iter().sum::<f32>() / slope.len().max(1) as f32;
    let spread = (slope.iter().map(|s| (s - m).powi(2)).sum::<f32>() / slope.len().max(1) as f32).sqrt();
    let v: Vec<f32> = slope
        .iter()
        .enumerate()
        .map(|(k, s)| s + noise * gauss((k % n) as i32, (k / n) as i32, seed + 2) * spread)
        .collect();
    toned(&v, mean, std)
}

pub(super) fn cold_press() -> Vec<u8> {
    relief((96, 38), 351, 159.9, 4.74, 0.6)
}

pub(super) fn rag_paper() -> Vec<u8> {
    relief((64, 22), 361, 156.0, 6.44, 0.5)
}

pub(super) fn mottled_paper() -> Vec<u8> {
    let v = floats(1024, |i, j, x, y| {
        (layers(x * 48.0, y * 48.0, (48, 48), 4, 371) - 0.5) * 4.0
            + 0.25 * gauss(i, j, 373)
            + (layers(x * 6.0, y * 6.0, (6, 6), 2, 375) - 0.5) * 2.0
    });
    toned(&v, 156.9, 9.76)
}

/// A woven cloth of `cells` threads across and down (even counts, so it repeats): each cell a thread running across or down
/// by turns (bright in its middle, dark at the gaps between, as deep as `gap`), shaded by
/// `emboss`, wobbling over `wobble` cells, with `noise`.
fn weave(
    (cx, cy): (i32, i32),
    wobble: (i32, i32),
    gap: f32,
    emboss: f32,
    seed: u32,
    tone: (f32, f32),
    noise: f32,
) -> Vec<u8> {
    let v = floats(1024, |i, j, x, y| {
        let (u, w) = (x * cx as f32, y * cy as f32);
        let (iu, iw) = (u.floor(), w.floor());
        let (fu, fw) = (u - iu, w - iw);
        let over = (iu as i32 + iw as i32).rem_euclid(2) == 0;
        let (across, along) = if over { (fw, fu) } else { (fu, fw) };
        let thread = (PI * across).sin().max(0.0).powf(0.7) * (1.0 - gap * ((along - 0.5).abs() * 2.0).powi(6));
        let shade = emboss * if over { (PI * fw).cos() } else { (PI * fu).cos() };
        let wob = layers(x * wobble.0 as f32, y * wobble.1 as f32, wobble, 2, seed);
        thread + shade + noise * gauss(i, j, seed + 1) + 0.3 * (wob - 0.5)
    });
    toned(&v, tone.0, tone.1)
}

pub(super) fn fine_weave() -> Vec<u8> {
    weave((70, 48), (10, 8), 0.3, 0.35, 381, (125.4, 13.8), 0.25)
}

pub(super) fn basket_weave() -> Vec<u8> {
    weave((54, 52), (9, 13), 0.9, 0.2, 391, (113.6, 44.9), 0.12)
}

pub(super) fn gauze() -> Vec<u8> {
    let v = floats(1024, |i, j, x, y| {
        let k = 170.0;
        let wx = layers(x * 8.0, y * 8.0, (8, 8), 2, 401) - 0.5;
        let wy = layers(x * 8.0, y * 8.0, (8, 8), 2, 403) - 0.5;
        let tx = (PI * (x * k + wx * 3.0)).sin().abs();
        let ty = (PI * (y * k + wy * 3.0)).sin().abs();
        let threads = tx.max(ty).powi(3);
        let mottle = layers(x * 21.0, y * 21.0, (21, 21), 3, 405);
        threads * (0.6 + 0.8 * mottle) + 0.25 * gauss(i, j, 407) + (mottle - 0.5) * 1.2
    });
    toned(&v, 113.0, 18.7)
}

/// Tiny patterns laid a picture pixel per canvas pixel, white where they paint; the two-pixel ones
/// paint the canvas's first pixel (their phase on the canvas: a line along a row or column lands on
/// the same pixels whichever of them it is).
pub(super) fn checker() -> Vec<u8> {
    vec![255, 0, 0, 255]
}

/// A plus and a dot, four pixels square (six of the sixteen paint: as dense along any band of
/// rows or columns as the plus tiles allow).
#[rustfmt::skip]
const PLUS: [u8; 16] = [
    0, 255, 0, 0,
    255, 255, 255, 0,
    0, 255, 0, 0,
    0, 0, 0, 255,
];

pub(super) fn plus() -> Vec<u8> {
    PLUS.to_vec()
}

pub(super) fn dot_grid() -> Vec<u8> {
    vec![255, 0, 0, 0]
}

pub(super) fn columns() -> Vec<u8> {
    vec![255, 0, 255, 0]
}

pub(super) fn rows() -> Vec<u8> {
    vec![255, 255, 0, 0]
}

// ---- shapes ----

/// Paints its whole square.
pub(super) fn full() -> Vec<u8> {
    vec![255; 256 * 256]
}

/// One pixel.
pub(super) fn pixel() -> Vec<u8> {
    vec![255]
}

/// The circle inscribed in a square of 14 pixels, pixel by pixel.
pub(super) fn pixel_disc() -> Vec<u8> {
    bytes(
        floats(14, |i, j, _, _| {
            let (dx, dy) = (i as f32 + 0.5 - 7.0, j as f32 + 0.5 - 7.0);
            if dx * dx + dy * dy < 49.0 { 255.0 } else { 0.0 }
        })
        .into_iter(),
    )
}

/// A round solid to 40 % of its radius, fading out to its edge.
pub(super) fn firm_round() -> Vec<u8> {
    bytes(floats(256, |_, _, x, y| smooth((1.0 - super::radius(x, y)) / 0.6) * 255.0).into_iter())
}

/// A stamp: a ragged ellipse or rounded box in the middle of the square, its inside streaked
/// along a direction, cut so a share of it paints, its tone varied and brought to a mean.
struct Patch {
    /// The stamp's width and height as shares of the square's side.
    aspect: (f32, f32),
    /// Its middle, over 0..1 each way.
    centre: (f32, f32),
    /// 1 an ellipse, 0 a box with rounded corners.
    round: f32,
    /// How far its edge wanders, and over how many cells.
    ragged: f32,
    ragged_cells: i32,
    /// The streaks' direction (radians), how much longer than wide, how many across, in how many
    /// layers; and how much they and their finer copies and a pixel grit cut into it.
    angle: f32,
    stretch: f32,
    cells: f32,
    octaves: u32,
    coarse: f32,
    fine: f32,
    grit: f32,
    /// A ramp across it (more paint where it is higher: across, down) and a fall from its middle.
    ramp: (f32, f32),
    fall: f32,
    /// The share of the stamp's own box that paints, and its mean grey there (0..255); how much its
    /// tone varies; how soft the cut is.
    cover: f32,
    mean: f32,
    vary: f32,
    soft: f32,
    seed: u32,
}

const PATCH: Patch = Patch {
    aspect: (1.0, 1.0),
    centre: (0.5, 0.5),
    round: 1.0,
    ragged: 0.4,
    ragged_cells: 5,
    angle: 0.0,
    stretch: 1.0,
    cells: 10.0,
    octaves: 3,
    coarse: 1.0,
    fine: 0.0,
    grit: 0.0,
    ramp: (0.0, 0.0),
    fall: 0.0,
    cover: 0.3,
    mean: 80.0,
    vary: 0.3,
    soft: 0.04,
    seed: 0,
};

/// The side the stamps are drawn at.
const STAMP: usize = 512;

/// Where (`x`, `y`) lies against a ragged ellipse (`round` 1) or rounded box (0) of `aspect` about
/// `centre`: over 0 inside (never past the box).
fn envelope(x: f32, y: f32, p: &Patch) -> f32 {
    let u = (x - p.centre.0) / (p.aspect.0 / 2.0);
    let v = (y - p.centre.1) / (p.aspect.1 / 2.0);
    if u.abs() > 1.0 || v.abs() > 1.0 {
        return -1.0;
    }
    let e = 2.0 + (1.0 - p.round) * 8.0;
    let d = (u.abs().powf(e) + v.abs().powf(e)).powf(1.0 / e);
    let c = p.ragged_cells as f32;
    let n = layers(x * c, y * c, (p.ragged_cells, p.ragged_cells), 3, p.seed) - 0.5;
    1.0 - d + n * p.ragged
}

/// Noise streaked along `angle`: `stretch` times longer than wide, `cells` across.
fn streaks(x: f32, y: f32, angle: f32, stretch: f32, cells: f32, octaves: u32, seed: u32) -> f32 {
    let (c, s) = (angle.cos(), angle.sin());
    let (a, b) = (x * c + y * s, -x * s + y * c);
    layers(a * cells / stretch + 7.3, b * cells + 3.1, FREE, octaves, seed)
}

/// Coverage `f` cut at the value `share` of it lies over, softened by `soft`, times `shade`, and
/// brought to a mean grey of `mean` over the whole square.
fn cut(f: &[f32], shade: &[f32], share: f32, soft: f32, mean: f32) -> Vec<u8> {
    let t = over_share(f, share);
    let painted: Vec<f32> = f.iter().zip(shade).map(|(v, s)| smooth((v - t) / soft.max(1e-4) + 0.5) * s).collect();
    let m = painted.iter().sum::<f32>() / painted.len().max(1) as f32;
    let k = if m > 1e-9 { mean / 255.0 / m } else { 0.0 };
    bytes(painted.iter().map(|v| (v * k).clamp(0.0, 1.0) * 255.0))
}

impl Patch {
    fn draw(&self) -> Vec<u8> {
        let area = self.aspect.0 * self.aspect.1;
        let f = floats(STAMP, |i, j, x, y| {
            let env = envelope(x, y, self);
            if env <= 0.0 {
                return -10.0;
            }
            let mut f = env
                + self.coarse
                    * (streaks(x, y, self.angle, self.stretch, self.cells, self.octaves, self.seed + 11) - 0.5);
            if self.fine != 0.0 {
                f += self.fine
                    * (streaks(x, y, self.angle, self.stretch * 2.0, self.cells * 6.0, 2, self.seed + 13) - 0.5);
            }
            if self.grit != 0.0 {
                f += self.grit * gauss(i, j, self.seed + 17) * 0.1;
            }
            f + self.ramp.0 * (x - 0.5) + self.ramp.1 * (y - 0.5)
                - self.fall * ((x - 0.5).hypot(y - self.centre.1) * 2.0)
        });
        let shade = floats(STAMP, |_, _, x, y| 1.0 - self.vary * layers(x * 24.0, y * 24.0, FREE, 3, self.seed + 23));
        cut(&f, &shade, self.cover * area, self.soft, self.mean * area)
    }
}

pub(super) fn chalk_scrub() -> Vec<u8> {
    Patch {
        aspect: (0.893, 1.0),
        centre: (0.5, 0.45),
        round: 0.6,
        ragged: 0.6,
        angle: -1.1,
        stretch: 2.5,
        cells: 16.0,
        coarse: 0.7,
        fine: 0.9,
        grit: 2.2,
        cover: 0.3233,
        mean: 79.3,
        vary: 0.4,
        seed: 501,
        ..PATCH
    }
    .draw()
}

pub(super) fn chalk_haze() -> Vec<u8> {
    Patch {
        aspect: (1.0, 0.941),
        round: 0.5,
        ragged: 0.6,
        angle: -0.35,
        stretch: 3.0,
        cells: 16.0,
        coarse: 0.8,
        fine: 1.0,
        grit: 2.6,
        cover: 0.1724,
        mean: 44.7,
        vary: 0.5,
        seed: 511,
        ..PATCH
    }
    .draw()
}

pub(super) fn dabbed_stick() -> Vec<u8> {
    Patch {
        round: 0.6,
        ragged_cells: 4,
        angle: PI / 2.0,
        stretch: 3.5,
        cells: 26.0,
        coarse: 1.5,
        fine: 0.5,
        grit: 0.8,
        cover: 0.2348,
        mean: 58.7,
        vary: 0.25,
        seed: 521,
        ..PATCH
    }
    .draw()
}

pub(super) fn wax_stick() -> Vec<u8> {
    Patch {
        aspect: (0.479, 1.0),
        round: 0.2,
        ragged: 0.3,
        ragged_cells: 6,
        angle: PI / 2.0,
        stretch: 5.0,
        cells: 12.0,
        octaves: 4,
        coarse: 0.6,
        fine: 0.7,
        grit: 0.6,
        cover: 0.4466,
        mean: 104.5,
        seed: 531,
        ..PATCH
    }
    .draw()
}

pub(super) fn wax_blob() -> Vec<u8> {
    Patch {
        aspect: (0.897, 1.0),
        round: 0.9,
        ragged: 0.5,
        ragged_cells: 4,
        cells: 5.0,
        octaves: 4,
        fine: 0.35,
        grit: 0.6,
        cover: 0.4669,
        mean: 116.2,
        vary: 0.35,
        seed: 541,
        ..PATCH
    }
    .draw()
}

pub(super) fn dry_scrub() -> Vec<u8> {
    Patch {
        aspect: (0.9, 0.8),
        centre: (0.5, 0.45),
        ragged: 0.5,
        ragged_cells: 4,
        angle: 0.15,
        stretch: 6.0,
        cells: 20.0,
        coarse: 0.8,
        fine: 1.2,
        grit: 2.0,
        fall: 1.2,
        cover: 0.0974 / 0.72,
        mean: 24.9 / 0.72,
        vary: 0.5,
        seed: 551,
        ..PATCH
    }
    .draw()
}

pub(super) fn bristle_rows() -> Vec<u8> {
    Patch {
        aspect: (1.0, 0.882),
        round: 0.1,
        ragged: 0.25,
        ragged_cells: 6,
        stretch: 16.0,
        cells: 30.0,
        coarse: 1.4,
        fine: 0.8,
        grit: 0.8,
        cover: 0.4167,
        mean: 84.6,
        vary: 0.45,
        seed: 561,
        ..PATCH
    }
    .draw()
}

pub(super) fn pebble() -> Vec<u8> {
    Patch {
        aspect: (0.9, 1.0),
        round: 0.8,
        ragged_cells: 4,
        cells: 34.0,
        octaves: 2,
        coarse: 1.3,
        fine: 0.4,
        grit: 0.5,
        ramp: (0.4, 1.0),
        cover: 0.1936,
        mean: 45.6,
        seed: 581,
        ..PATCH
    }
    .draw()
}

/// A wash of paint: a broad patch, its edge wandering, its inside mottled.
const WASH: Patch = Patch {
    round: 0.55,
    ragged_cells: 5,
    cells: 5.0,
    octaves: 4,
    coarse: 0.3,
    fine: 0.08,
    grit: 0.1,
    soft: 0.02,
    ..PATCH
};

pub(super) fn wide_wash() -> Vec<u8> {
    Patch { aspect: (1.0, 0.658), ragged: 0.35, cover: 0.6835, mean: 147.5, vary: 0.25, seed: 591, ..WASH }.draw()
}

pub(super) fn wash_blob() -> Vec<u8> {
    Patch { aspect: (1.0, 0.633), ragged: 0.45, coarse: 0.35, cover: 0.6151, mean: 121.4, vary: 0.4, seed: 601, ..WASH }
        .draw()
}

pub(super) fn wash_patch() -> Vec<u8> {
    Patch { aspect: (1.0, 0.711), ragged: 0.4, cover: 0.6738, mean: 148.0, vary: 0.25, seed: 611, ..WASH }.draw()
}

/// Strokes running round a middle: a ring of noise long along the turn, its radius bent a little.
pub(super) fn swirl() -> Vec<u8> {
    let f = floats(STAMP, |i, j, x, y| {
        let (dx, dy) = (x - 0.5, y - 0.5);
        let r = dx.hypot(dy) * 2.0;
        if r >= 0.97 {
            return -10.0;
        }
        let turn = dy.atan2(dx) / TAU;
        let bent = r + (layers(x * 5.0, y * 5.0, (5, 5), 2, 571) - 0.5) * 0.2;
        let tex = layers(bent * 70.0, turn * 6.0, (1 << 22, 6), 3, 573);
        let fine = layers(bent * 260.0, turn * 12.0, (1 << 22, 12), 2, 577);
        let ring = smooth((r - 0.08) * 4.0) * smooth((0.94 - r) * 9.0);
        ring * 0.8 + (tex - 0.5) * 1.4 + (fine - 0.5) * 0.6 + gauss(i, j, 579) * 0.05
    });
    let shade = floats(STAMP, |_, _, x, y| 1.0 - 0.3 * layers(x * 24.0, y * 24.0, FREE, 3, 575));
    cut(&f, &shade, 0.393, 0.04, 92.0)
}

/// A ball of looping strokes: the level lines of a slow noise, thick, in a ragged round.
pub(super) fn scribble_ball() -> Vec<u8> {
    let p = Patch { aspect: (1.0, 0.977), ragged: 0.35, seed: 623, ..PATCH };
    let f = floats(STAMP, |i, j, x, y| {
        let env = envelope(x, y, &p);
        if env <= 0.0 {
            return -10.0;
        }
        let h = layers(x * 4.0, y * 4.0, FREE, 3, 621);
        let loops = smooth((0.5 - (h * 70.0).sin().abs()) * 2.5);
        env * 0.9 + loops * 0.8 + (layers(x * 60.0, y * 60.0, FREE, 2, 625) - 0.5) * 0.6 + gauss(i, j, 629) * 0.08
    });
    let shade = floats(STAMP, |_, _, x, y| 1.0 - 0.3 * layers(x * 24.0, y * 24.0, FREE, 3, 627));
    let area = p.aspect.0 * p.aspect.1;
    cut(&f, &shade, 0.4367 * area, 0.05, 99.0 * area)
}
