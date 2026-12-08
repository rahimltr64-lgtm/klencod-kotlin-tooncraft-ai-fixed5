//! Turbulent Displace: each pixel of the layer taken from a little way off, the way set by a
//! smooth random field, so lines wobble and wander (large and smooth with a big size, a fine
//! scatter with a small one), the field able to evolve over the frames.
//!
//! The field is our own gradient noise (a lattice of random unit gradients, the value between
//! them eased in), summed over `complexity` octaves each twice as fine and half as strong, two
//! of them (across and down) from the one seed. Settings as the file keeps them (record kind
//! 129): intensity `i` (the share of [`REACH`] pixels a pixel may move, −2..2), size `s` (the
//! field's grain in layer pixels, 1..1000), offset `o` (the field moved, ±512 px), complexity
//! `c` (1..5, its fraction blending the last octave in), seed `sd`, evolution `ev` (×10 000,
//! 0..10: a third coordinate of the field), the evolution cycle `eCL` and the frames per
//! evolution `fPE` (how the field moves on over the frames), the animation mode `eAM` (0
//! discrete steps, 1 continuous, 2 none) and anti-aliasing `aa` (pixels mixed from the four
//! round the place, else the nearest).

use serde_json::{Value, json};

use crate::geom::Vec2;
use crate::projfile::json::{bool_at, f64_at, get, i64_at, num, number};

/// The pixels an intensity of 100% may move a pixel at most.
pub const REACH: f32 = 100.0;
/// The ranges the card's sliders give.
pub const INTENSITY: (f32, f32) = (-2.0, 2.0);
pub const SIZE: (f32, f32) = (1.0, 1000.0);
pub const OFFSET: f32 = 512.0;
pub const COMPLEXITY: (f32, f32) = (1.0, 5.0);
pub const SEED: (i64, i64) = (0, 1_000_000);
pub const EVOLUTION: (f32, f32) = (0.0, 10.0);
pub const CYCLE: (i64, i64) = (0, 50);
pub const FRAMES_PER_STEP: (i64, i64) = (0, 60);
/// The file keeps the evolution as a whole number of ten-thousandths.
const EVOLUTION_SCALE: f32 = 10_000.0;

/// How the field moves on over the frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvolutionMode {
    /// By one evolution every `frames per evolution` frames, in steps.
    Discrete = 0,
    /// By one evolution every `frames per evolution` frames, smoothly.
    Continuous = 1,
    /// Not at all: the evolution set.
    None = 2,
}

impl EvolutionMode {
    /// In the card's list's order: None, Discrete, Continuous.
    pub const LISTED: [EvolutionMode; 3] = [EvolutionMode::None, EvolutionMode::Discrete, EvolutionMode::Continuous];

    pub fn label(self) -> &'static str {
        match self {
            EvolutionMode::None => "None",
            EvolutionMode::Discrete => "Discrete",
            EvolutionMode::Continuous => "Continuous",
        }
    }

    fn from_file(v: i64) -> EvolutionMode {
        match v {
            1 => EvolutionMode::Continuous,
            2 => EvolutionMode::None,
            _ => EvolutionMode::Discrete,
        }
    }
}

/// The field for one frame: the evolution it is read at, and (a continuous cycle nearing its
/// end) a second evolution blended in by its weight, so the cycle comes round seamlessly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phase {
    pub at: f32,
    pub blend: Option<(f32, f32)>,
}

/// A Turbulent Displace's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Turbulence {
    pub intensity: f32,
    pub size: f32,
    pub offset: Vec2,
    pub complexity: f32,
    pub seed: i64,
    pub evolution: f32,
    pub cycle: i64,
    pub frames_per_step: i64,
    pub mode: EvolutionMode,
    pub anti_alias: bool,
    /// Set for the frame drawn (see [`Turbulence::at_frame`]); not kept in files.
    pub phase: Option<Phase>,
}

impl Default for Turbulence {
    /// As a new one starts (measured on the reference's card).
    fn default() -> Turbulence {
        Turbulence {
            intensity: 0.02,
            size: 80.0,
            offset: Vec2::ZERO,
            complexity: 1.0,
            seed: 1,
            evolution: 0.0,
            cycle: 3,
            frames_per_step: 3,
            mode: EvolutionMode::Discrete,
            anti_alias: true,
            phase: None,
        }
    }
}

impl Turbulence {
    /// Reads a record; a missing key takes the default.
    pub fn read(v: &Value) -> Turbulence {
        let d = Turbulence::default();
        let f = |key: &str, d: f32| f64_at(v, key).map_or(d, |x| x as f32);
        let offset = get(v, "o").and_then(Value::as_array).and_then(|a| {
            let at = |i: usize| a.get(i).and_then(number).map(|x| x as f32);
            Some(Vec2::new(at(0)?, at(1)?))
        });
        Turbulence {
            intensity: f("i", d.intensity),
            size: f("s", d.size),
            offset: offset.unwrap_or(d.offset),
            complexity: f("c", d.complexity),
            seed: i64_at(v, "sd").unwrap_or(d.seed),
            evolution: f64_at(v, "ev").map_or(d.evolution, |x| x as f32 / EVOLUTION_SCALE),
            cycle: i64_at(v, "eCL").unwrap_or(d.cycle),
            frames_per_step: i64_at(v, "fPE").unwrap_or(d.frames_per_step),
            mode: i64_at(v, "eAM").map_or(d.mode, EvolutionMode::from_file),
            anti_alias: bool_at(v, "aa").unwrap_or(d.anti_alias),
            phase: None,
        }
        .clamped()
    }

    /// Its keys as the file writes them, the defaults left out.
    pub fn keys(&self) -> Vec<(&'static str, Option<Value>)> {
        let d = Turbulence::default();
        let when = |keep: bool, v: Value| keep.then_some(v);
        vec![
            ("i", when(self.intensity != d.intensity, num(self.intensity))),
            ("s", when(self.size != d.size, num(self.size))),
            ("o", when(self.offset != d.offset, json!([num(self.offset.x), num(self.offset.y)]))),
            ("c", when(self.complexity != d.complexity, num(self.complexity))),
            ("sd", when(self.seed != d.seed, json!(self.seed))),
            ("ev", when(self.evolution != d.evolution, json!((self.evolution * EVOLUTION_SCALE).round() as i64))),
            ("eCL", when(self.cycle != d.cycle, json!(self.cycle))),
            ("fPE", when(self.frames_per_step != d.frames_per_step, json!(self.frames_per_step))),
            ("eAM", when(self.mode != d.mode, json!(self.mode as i64))),
            ("aa", when(!self.anti_alias, json!(false))),
        ]
    }

    /// Every setting kept within the card's ranges (not a number: the default).
    pub fn clamped(mut self) -> Turbulence {
        let d = Turbulence::default();
        let keep = |v: f32, (lo, hi): (f32, f32), d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.intensity = keep(self.intensity, INTENSITY, d.intensity);
        self.size = keep(self.size, SIZE, d.size);
        self.offset =
            Vec2::new(keep(self.offset.x, (-OFFSET, OFFSET), 0.0), keep(self.offset.y, (-OFFSET, OFFSET), 0.0));
        self.complexity = keep(self.complexity, COMPLEXITY, d.complexity);
        self.seed = self.seed.clamp(SEED.0, SEED.1);
        self.evolution = keep(self.evolution, EVOLUTION, d.evolution);
        self.cycle = self.cycle.clamp(CYCLE.0, CYCLE.1);
        self.frames_per_step = self.frames_per_step.clamp(FRAMES_PER_STEP.0, FRAMES_PER_STEP.1);
        self
    }

    /// Whether it moves nothing.
    pub fn is_identity(&self) -> bool {
        self.intensity == 0.0
    }

    /// These settings for frame `frame` (the carrying layer's own, from 0): the phase its field is
    /// read at. Discrete: one evolution further every `frames per evolution` frames, back to the
    /// start after `cycle` steps (0: never); continuous: the same, smoothly, the cycle's end blended
    /// into its start; none (or no frames per evolution): the evolution set.
    pub fn at_frame(&self, frame: i64) -> Turbulence {
        let per = self.frames_per_step;
        let moving = self.mode != EvolutionMode::None && per > 0;
        let phase = if !moving {
            Phase { at: self.evolution, blend: None }
        } else {
            let frame = frame.max(0) as f64;
            let steps = frame / per as f64;
            match self.mode {
                EvolutionMode::Discrete => {
                    let mut n = steps.floor();
                    if self.cycle > 0 {
                        n = n.rem_euclid(self.cycle as f64);
                    }
                    Phase { at: self.evolution + n as f32, blend: None }
                }
                _ if self.cycle > 0 => {
                    let c = self.cycle as f64;
                    let t = steps.rem_euclid(c);
                    // the field at t blended toward the one a cycle back, so t = c meets t = 0
                    let w = (t / c) as f32;
                    Phase { at: self.evolution + t as f32, blend: Some((self.evolution + (t - c) as f32, w)) }
                }
                _ => Phase { at: self.evolution + steps as f32, blend: None },
            }
        };
        Turbulence { phase: Some(phase), ..self.clone() }
    }

    /// How far a pixel may move, in layer pixels (the margin the picture grows by).
    pub fn reach(&self) -> f32 {
        self.intensity.abs() * REACH
    }

    /// How far the pixel at layer point `p` takes its colour from: the field there, in layer
    /// pixels.
    pub fn displacement(&self, p: Vec2) -> Vec2 {
        let phase = self.phase.unwrap_or(Phase { at: self.evolution, blend: None });
        let q = (p + self.offset) * (1.0 / self.size.max(1e-3));
        let field = |z: f32| Vec2::new(self.fbm(q, z, 0), self.fbm(q, z, 1));
        let mut v = field(phase.at);
        if let Some((z, w)) = phase.blend {
            v = v * (1.0 - w) + field(z) * w;
        }
        v * (self.intensity * REACH)
    }

    /// The field's `axis` (0 across, 1 down) at `q` (in grains) and evolution `z`: `complexity`
    /// octaves, each twice as fine and half as strong, the fraction blending the last in; kept
    /// within −1..1.
    fn fbm(&self, q: Vec2, z: f32, axis: u32) -> f32 {
        let octaves = self.complexity.clamp(COMPLEXITY.0, COMPLEXITY.1);
        let whole = octaves.ceil() as u32;
        let (mut sum, mut total, mut amp, mut freq) = (0.0f32, 0.0f32, 1.0f32, 1.0f32);
        for o in 0..whole {
            let share = if o + 1 == whole && octaves.fract() > 0.0 { octaves.fract() } else { 1.0 };
            let seed = (self.seed as u64)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(u64::from(axis) * 0x5bd1_e995 + u64::from(o) * 0x27d4_eb2f);
            sum += noise3(q.x * freq, q.y * freq, z * freq.sqrt(), seed) * amp * share;
            total += amp * share;
            amp *= 0.5;
            freq *= 2.0;
        }
        if total > 0.0 { (sum / total).clamp(-1.0, 1.0) } else { 0.0 }
    }
}

/// The twelve directions to a cube's edge middles (and four of them again, so a hash's low four
/// bits pick one evenly enough): the lattice's gradients.
const GRADIENTS: [[f32; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [0.0, -1.0, -1.0],
];

/// The gradient at lattice point (`i`, `j`, `k`) for `seed`: one of [`GRADIENTS`], picked by a
/// quick integer hash of the point and the seed.
fn gradient(i: i64, j: i64, k: i64, seed: u64) -> [f32; 3] {
    let mut h = (i as u64).wrapping_mul(0x9E37_79B1)
        ^ (j as u64).wrapping_mul(0x85EB_CA77)
        ^ (k as u64).wrapping_mul(0xC2B2_AE3D)
        ^ seed;
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    GRADIENTS.get((h & 15) as usize).copied().unwrap_or([1.0, 1.0, 0.0])
}

/// The ease between lattice points: 0 at 0, 1 at 1, flat at both (6t⁵ − 15t⁴ + 10t³).
fn ease(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Our gradient noise at (`x`, `y`, `z`) for `seed`: about −1..1, smooth, 0 on the lattice.
pub fn noise3(x: f32, y: f32, z: f32, seed: u64) -> f32 {
    let (xf, yf, zf) = (x.floor(), y.floor(), z.floor());
    let (i, j, k) = (xf as i64, yf as i64, zf as i64);
    let (fx, fy, fz) = (x - xf, y - yf, z - zf);
    let dot = |di: i64, dj: i64, dk: i64| {
        let g = gradient(i + di, j + dj, k + dk, seed);
        g[0] * (fx - di as f32) + g[1] * (fy - dj as f32) + g[2] * (fz - dk as f32)
    };
    let (u, v, w) = (ease(fx), ease(fy), ease(fz));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(dot(0, 0, 0), dot(1, 0, 0), u);
    let x10 = lerp(dot(0, 1, 0), dot(1, 1, 0), u);
    let x01 = lerp(dot(0, 0, 1), dot(1, 0, 1), u);
    let x11 = lerp(dot(0, 1, 1), dot(1, 1, 1), u);
    lerp(lerp(x00, x10, v), lerp(x01, x11, v), w).clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_one_and_its_record_go_by_the_measured_defaults_and_keys() {
        let d = Turbulence::default();
        assert_eq!((d.intensity, d.size, d.complexity, d.seed), (0.02, 80.0, 1.0, 1));
        assert_eq!((d.cycle, d.frames_per_step, d.mode, d.anti_alias), (3, 3, EvolutionMode::Discrete, true));
        // the defaults are left out of the record
        assert!(d.keys().iter().all(|(_, v)| v.is_none()));
        // the record the reference wrote for 108%, 509, (−512, 512), 3, 188034, 5.0854, 11, 13,
        // continuous, no anti-aliasing
        let v = json!({"i": 1.0769231, "s": 509.03845, "o": [-512, 512], "c": 3.034188, "sd": 188034,
            "ev": 50854, "eCL": 11, "fPE": 13, "eAM": 1, "aa": false});
        let t = Turbulence::read(&v);
        assert!((t.intensity - 1.076_923).abs() < 1e-5 && (t.size - 509.038).abs() < 1e-2);
        assert_eq!((t.offset, t.seed, t.cycle, t.frames_per_step), (Vec2::new(-512.0, 512.0), 188034, 11, 13));
        assert!((t.evolution - 5.0854).abs() < 1e-4 && (t.complexity - 3.0342).abs() < 1e-3);
        assert_eq!((t.mode, t.anti_alias), (EvolutionMode::Continuous, false));
        // and back: the same keys and values
        let keys: std::collections::BTreeMap<_, _> = t.keys().into_iter().filter_map(|(k, v)| Some((k, v?))).collect();
        assert_eq!(keys["ev"], json!(50854));
        assert_eq!(keys["eAM"], json!(1));
        assert_eq!(keys["aa"], json!(false));
        let offset: Vec<f64> = keys["o"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
        assert_eq!(offset, [-512.0, 512.0]);
        // None is 2; out of range is kept in it
        assert_eq!(Turbulence::read(&json!({"eAM": 2})).mode, EvolutionMode::None);
        assert_eq!(Turbulence::read(&json!({"i": 9.0, "s": 0.0, "c": 7})).intensity, 2.0);
        assert_eq!(Turbulence::read(&json!({"s": 0.0})).size, 1.0);
    }

    #[test]
    fn the_noise_is_smooth_bounded_and_the_seeds_own() {
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        let mut worst_step = 0.0f32;
        for i in 0..2000 {
            let x = i as f32 * 0.013;
            let a = noise3(x, x * 0.7, 0.3, 7);
            let b = noise3(x + 0.001, x * 0.7, 0.3, 7);
            lo = lo.min(a);
            hi = hi.max(a);
            worst_step = worst_step.max((a - b).abs());
        }
        assert!(lo >= -1.0 && hi <= 1.0 && hi - lo > 0.8, "{lo}..{hi}");
        // a thousandth of a grain moves it a few thousandths at most: smooth
        assert!(worst_step < 0.01, "{worst_step}");
        // the same seed the same, another seed another
        assert_eq!(noise3(1.3, 2.7, 0.0, 5), noise3(1.3, 2.7, 0.0, 5));
        assert_ne!(noise3(1.3, 2.7, 0.0, 5), noise3(1.3, 2.7, 0.0, 6));
    }

    #[test]
    fn a_pixel_moves_at_most_the_intensitys_reach_and_the_field_evolves_by_the_mode() {
        let t = Turbulence { intensity: 1.08, size: 100.0, ..Turbulence::default() };
        let mut most = 0.0f32;
        for i in 0..400 {
            let d = t.displacement(Vec2::new(i as f32 * 7.3, i as f32 * 3.1));
            most = most.max(d.x.abs()).max(d.y.abs());
        }
        assert!(most <= 108.0 + 1e-3, "{most}");
        assert!(most > 30.0, "{most}");
        assert!((t.reach() - 108.0).abs() < 1e-3);
        // a size of 1: neighbours a pixel apart move unlike each other (a fine scatter)
        let fine = Turbulence { intensity: 1.0, size: 1.0, ..Turbulence::default() };
        let (a, b) = (fine.displacement(Vec2::new(10.3, 10.3)), fine.displacement(Vec2::new(11.3, 10.3)));
        assert!((a - b).length() > 1.0);
        // discrete: a step every 3 frames, back after 3 steps
        let at = |t: &Turbulence, f: i64| t.at_frame(f).phase.unwrap();
        assert_eq!([0, 2, 3, 6, 9].map(|f| at(&t, f).at), [0.0, 0.0, 1.0, 2.0, 0.0]);
        // continuous: smooth, its cycle's end the same field as its start
        let c = Turbulence { mode: EvolutionMode::Continuous, ..t.clone() };
        assert!((at(&c, 4).at - 4.0 / 3.0).abs() < 1e-5);
        let p = Vec2::new(123.0, 45.0);
        let start = c.at_frame(0).displacement(p);
        let end = c.at_frame(9).displacement(p);
        assert!((start - end).length() < 1e-3, "{start:?} {end:?}");
        // a slow cycle comes round without a jump: its last frame next to its first
        let slow = Turbulence { frames_per_step: 60, ..c.clone() };
        let last = slow.at_frame(179).displacement(p);
        assert!((last - slow.at_frame(0).displacement(p)).length() < 3.0, "{last:?}");
        // none, or no frames per evolution: the evolution set
        let n = Turbulence { mode: EvolutionMode::None, evolution: 2.5, ..t.clone() };
        assert_eq!(at(&n, 17).at, 2.5);
        let z = Turbulence { frames_per_step: 0, evolution: 1.5, ..t };
        assert_eq!(at(&z, 17).at, 1.5);
    }
}
