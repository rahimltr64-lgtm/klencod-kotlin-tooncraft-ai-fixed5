//! Easing curves: how a keyframed value moves from one keyframe to the next. Each curve maps the
//! time between two keys (0 at the first, 1 at the second) to how far the value has gone.

use serde_json::{Map, Value};

use crate::projfile::json::{f64_at, get, i64_at, num, number};

/// The kinds of curve, in the order the easing popover lists them; `code` is the file's number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EaseKind {
    #[default]
    Linear,
    Quadratic,
    Cubic,
    Quartic,
    Quintic,
    Bounce,
    Elastic,
    Exponential,
    Sine,
    Circular,
    Back,
    Hold,
    Loop,
    Custom,
}

impl EaseKind {
    pub const ALL: [EaseKind; 14] = [
        EaseKind::Linear,
        EaseKind::Quadratic,
        EaseKind::Cubic,
        EaseKind::Quartic,
        EaseKind::Quintic,
        EaseKind::Bounce,
        EaseKind::Elastic,
        EaseKind::Exponential,
        EaseKind::Sine,
        EaseKind::Circular,
        EaseKind::Back,
        EaseKind::Hold,
        EaseKind::Loop,
        EaseKind::Custom,
    ];

    /// The number the project file keeps for it.
    pub fn code(self) -> i64 {
        EaseKind::ALL.iter().position(|k| *k == self).map_or(0, |i| i as i64)
    }

    pub fn from_code(code: i64) -> Option<EaseKind> {
        usize::try_from(code).ok().and_then(|i| EaseKind::ALL.get(i)).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            EaseKind::Linear => "Linear",
            EaseKind::Quadratic => "Quadratic",
            EaseKind::Cubic => "Cubic",
            EaseKind::Quartic => "Quartic",
            EaseKind::Quintic => "Quintic",
            EaseKind::Bounce => "Bounce",
            EaseKind::Elastic => "Elastic",
            EaseKind::Exponential => "Exponential",
            EaseKind::Sine => "Sine",
            EaseKind::Circular => "Circular",
            EaseKind::Back => "Back",
            EaseKind::Hold => "Hold",
            EaseKind::Loop => "Loop",
            EaseKind::Custom => "Custom",
        }
    }

    /// Whether the curve has the Ease In / In Out / Out choice.
    pub fn has_mode(self) -> bool {
        !matches!(self, EaseKind::Linear | EaseKind::Hold | EaseKind::Loop | EaseKind::Custom)
    }

    /// Whether the curve has an Intensity.
    pub fn has_intensity(self) -> bool {
        matches!(
            self,
            EaseKind::Quadratic
                | EaseKind::Cubic
                | EaseKind::Quartic
                | EaseKind::Quintic
                | EaseKind::Elastic
                | EaseKind::Back
        )
    }

    /// Whether the popover draws the curve (the loop has no graph).
    pub fn has_graph(self) -> bool {
        self != EaseKind::Loop
    }

    /// The power of the four polynomial curves.
    fn power(self) -> Option<i32> {
        match self {
            EaseKind::Quadratic => Some(2),
            EaseKind::Cubic => Some(3),
            EaseKind::Quartic => Some(4),
            EaseKind::Quintic => Some(5),
            _ => None,
        }
    }
}

/// Which end of the curve eases.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EaseMode {
    In,
    #[default]
    InOut,
    Out,
}

impl EaseMode {
    /// In the order the popover's segments show them.
    pub const ALL: [EaseMode; 3] = [EaseMode::In, EaseMode::InOut, EaseMode::Out];

    pub fn code(self) -> i64 {
        match self {
            EaseMode::In => 0,
            EaseMode::Out => 1,
            EaseMode::InOut => 2,
        }
    }

    pub fn from_code(code: i64) -> EaseMode {
        match code {
            0 => EaseMode::In,
            1 => EaseMode::Out,
            _ => EaseMode::InOut,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            EaseMode::In => "Ease In",
            EaseMode::InOut => "Ease In Out",
            EaseMode::Out => "Ease Out",
        }
    }
}

/// The bounce's defaults.
pub const DEFAULT_BOUNCINESS: f32 = 0.7;
pub const DEFAULT_FIRST_BOUNCE: f32 = 0.2;
/// The custom curve's control points when none are set: the straight line's thirds.
pub const DEFAULT_CONTROLS: [[f32; 2]; 2] = [[1.0 / 3.0, 1.0 / 3.0], [2.0 / 3.0, 2.0 / 3.0]];
/// The most frames a step can hold.
pub const MOST_STEP: u32 = 100;
/// The most keyframes the loop can repeat.
pub const MOST_LOOPED: u32 = 20;
/// The greatest intensity: the back curve's overshoot goes past the others' 1.
pub const MOST_BACK_INTENSITY: f32 = 1.5;

/// The custom curve's presets, as control points.
pub const PRESETS: [(&str, [[f32; 2]; 2]); 4] = [
    ("Linear", DEFAULT_CONTROLS),
    ("Ease In", [[1.0, 0.0], [1.0, 1.0]]),
    ("Ease In Out", [[2.0 / 3.0, 0.0], [1.0 / 3.0, 1.0]]),
    ("Ease Out", [[0.0, 0.0], [0.0, 1.0]]),
];

/// The key the step is kept under in a keyframe's curve.
const STEP_KEY: &str = "sp";

/// A keyframe's curve toward the next keyframe, with every curve's settings (only the kind's own
/// ones are used and written).
#[derive(Clone, Debug, PartialEq)]
pub struct Easing {
    pub kind: EaseKind,
    pub mode: EaseMode,
    /// 0..1 (the polynomials and elastic), 0..1.5 (back).
    pub intensity: f32,
    /// The bounce's height kept from one bounce to the next, and the first fall's share of the
    /// time, each 0..1.
    pub bounciness: f32,
    pub first_bounce: f32,
    /// The loop: how many keyframes before this one it repeats.
    pub looped: u32,
    /// The custom curve's control points, x within 0..1.
    pub controls: [[f32; 2]; 2],
    /// The value changes only every `step` frames (1: every frame).
    pub step: u32,
    /// Keys we don't know, kept as read.
    pub other: Map<String, Value>,
}

impl Default for Easing {
    fn default() -> Easing {
        Easing::new(EaseKind::Linear)
    }
}

impl Easing {
    pub fn new(kind: EaseKind) -> Easing {
        Easing {
            kind,
            mode: EaseMode::InOut,
            intensity: 1.0,
            bounciness: DEFAULT_BOUNCINESS,
            first_bounce: DEFAULT_FIRST_BOUNCE,
            looped: 1,
            controls: DEFAULT_CONTROLS,
            step: 1,
            other: Map::new(),
        }
    }

    /// How far the value has gone at `t` (0..1 between the two keys). Overshoots past 0 or 1 where
    /// the curve does (elastic, back, custom).
    pub fn ease(&self, t: f32) -> f32 {
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
        let v = match self.kind {
            EaseKind::Linear => t,
            EaseKind::Hold => {
                if t >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
            EaseKind::Loop => 0.0,
            EaseKind::Custom => custom(self.controls, t),
            EaseKind::Bounce => {
                let out = |u: f32| bounce_out(u, self.bounciness, self.first_bounce);
                shaped(self.mode, t, out)
            }
            EaseKind::Elastic => elastic(self.mode, t, self.intensity.clamp(0.0, 1.0)),
            EaseKind::Exponential => exponential(self.mode, t),
            EaseKind::Sine => sine(self.mode, t),
            EaseKind::Circular => circular(self.mode, t),
            EaseKind::Back => {
                let a = self.intensity.clamp(0.0, MOST_BACK_INTENSITY);
                // the eased-in half: a cubic that dips below zero by the overshoot
                let dip = |u: f32| u * u * u - a * u * (std::f32::consts::PI * u).sin();
                symmetric(self.mode, t, dip)
            }
            k => match k.power() {
                Some(n) => {
                    let i = self.intensity.clamp(0.0, 1.0);
                    let curve = symmetric(self.mode, t, |u| u.powi(n));
                    i * curve + (1.0 - i) * t
                }
                None => t,
            },
        };
        if v.is_finite() { v } else { t }
    }

    /// The share of the way from the key at `start` to the next at `end` at frame `frame`, eased
    /// and stepped.
    pub fn at_frame(&self, start: i64, end: i64, frame: i64) -> f32 {
        let span = end - start;
        if span < 1 {
            return self.ease(0.0);
        }
        let step = i64::from(self.step.clamp(1, MOST_STEP));
        let gone = (frame - start).clamp(0, span);
        // stepped: the value holds for `step` frames at a time, the last key still met on time
        let gone = if step > 1 && gone < span { gone - gone % step } else { gone };
        self.ease(gone as f32 / span as f32)
    }

    /// The curve as a keyframe keeps it: the kind's own settings, those at their defaults left
    /// out (the bounce's and the custom curve's always written).
    pub fn to_json(&self) -> Value {
        let mut m = self.other.clone();
        for k in ["md", "it", "bnc", "fBR", "pF", "iC", "oC"] {
            m.remove(k);
        }
        m.insert("tp".into(), Value::from(self.kind.code()));
        if self.kind.has_mode() && self.mode != EaseMode::InOut {
            m.insert("md".into(), Value::from(self.mode.code()));
        }
        if self.kind.has_intensity() && self.intensity != 1.0 {
            m.insert("it".into(), num(self.intensity));
        }
        if self.kind == EaseKind::Bounce {
            m.insert("bnc".into(), num(self.bounciness));
            m.insert("fBR".into(), num(self.first_bounce));
        }
        if self.kind == EaseKind::Loop && self.looped != 1 {
            m.insert("pF".into(), Value::from(self.looped));
        }
        if self.kind == EaseKind::Custom {
            // the first control point is the curve's way out of its start, the second its way in
            let point = |p: [f32; 2]| Value::Array(vec![num(p[0]), num(p[1])]);
            m.insert("oC".into(), point(self.controls[0]));
            m.insert("iC".into(), point(self.controls[1]));
        }
        if self.step > 1 {
            m.insert(STEP_KEY.into(), Value::from(self.step));
        } else {
            m.remove(STEP_KEY);
        }
        Value::Object(m)
    }

    /// Reads a keyframe's curve leniently: an unknown kind is linear, settings out of range are
    /// brought in, keys we don't know are kept.
    pub fn from_json(v: &Value) -> Easing {
        let kind = i64_at(v, "tp").and_then(EaseKind::from_code).unwrap_or_default();
        let mut e = Easing::new(kind);
        e.mode = EaseMode::from_code(i64_at(v, "md").unwrap_or(2));
        let unit = |key: &str, default: f32| f64_at(v, key).map_or(default, |x| (x as f32).clamp(0.0, 1.0));
        e.intensity = f64_at(v, "it").map_or(1.0, |x| (x as f32).clamp(0.0, MOST_BACK_INTENSITY));
        if kind != EaseKind::Back {
            e.intensity = e.intensity.min(1.0);
        }
        e.bounciness = unit("bnc", DEFAULT_BOUNCINESS);
        e.first_bounce = unit("fBR", DEFAULT_FIRST_BOUNCE);
        e.looped = i64_at(v, "pF").map_or(1, |n| n.clamp(1, i64::from(MOST_LOOPED)) as u32);
        let point = |key: &str, default: [f32; 2]| {
            let p = get(v, key);
            let part = |i: usize| -> Option<f32> {
                let x = match p {
                    Some(Value::Array(a)) => a.get(i).and_then(number),
                    Some(o @ Value::Object(_)) => f64_at(o, if i == 0 { "x" } else { "y" }),
                    _ => None,
                };
                x.map(|x| x as f32)
            };
            match (part(0), part(1)) {
                (Some(x), Some(y)) => [x.clamp(0.0, 1.0), y],
                _ => default,
            }
        };
        e.controls = [point("oC", DEFAULT_CONTROLS[0]), point("iC", DEFAULT_CONTROLS[1])];
        e.step = i64_at(v, STEP_KEY).map_or(1, |n| n.clamp(1, i64::from(MOST_STEP)) as u32);
        if let Some(m) = v.as_object() {
            let known = ["tp", "md", "it", "bnc", "fBR", "pF", "iC", "oC", STEP_KEY];
            e.other =
                m.iter().filter(|(k, _)| !known.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        }
        e
    }
}

/// A curve built from its eased-in half `ease_in` (0 → 0, 1 → 1): out mirrors it, in-out runs it
/// at double speed and then its mirror.
fn symmetric(mode: EaseMode, t: f32, ease_in: impl Fn(f32) -> f32) -> f32 {
    match mode {
        EaseMode::In => ease_in(t),
        EaseMode::Out => 1.0 - ease_in(1.0 - t),
        EaseMode::InOut => {
            if t < 0.5 {
                ease_in(2.0 * t) / 2.0
            } else {
                1.0 - ease_in(2.0 - 2.0 * t) / 2.0
            }
        }
    }
}

/// A curve built from its eased-out form `ease_out` (as the bounce is).
fn shaped(mode: EaseMode, t: f32, ease_out: impl Fn(f32) -> f32) -> f32 {
    symmetric(mode, t, |u| 1.0 - ease_out(1.0 - u))
}

/// The bounce, eased out: a first fall over `first` of the time, then smaller and smaller hops,
/// each `bounciness` × 0.9 as high as the one before and as much shorter.
fn bounce_out(t: f32, bounciness: f32, first: f32) -> f32 {
    let shrink = 0.9 * bounciness.clamp(0.0, 1.0);
    let first = first.clamp(0.0, 1.0);
    // the first fall is the second half of a hop centred on 0
    let mut end = -first;
    for i in 0..20 {
        let height = shrink.powi(i);
        let width = 2.0 * first * height;
        if width < 0.01 {
            break;
        }
        end += width;
        if t <= end {
            let half = width / 2.0;
            let d = (t - (end - half)) / half;
            return 1.0 - height + height * d * d;
        }
    }
    1.0
}

/// The elastic: a wobble growing toward the eased end, damped by the intensity.
fn elastic(mode: EaseMode, t: f32, intensity: f32) -> f32 {
    // the wobble's turns and how fast it dies away
    const TURNS: f32 = 6.5 * std::f32::consts::PI;
    let damp = intensity.powi(4);
    let ease_in = |u: f32| (TURNS * u).sin() * (10.0 * (u - 1.0)).exp2() * damp.powf(1.0 - u);
    match mode {
        EaseMode::In => ease_in(t),
        EaseMode::Out => 1.0 + (-TURNS * (t + 1.0)).sin() * (-10.0 * t).exp2() * damp.powf(t),
        EaseMode::InOut => {
            if t < 0.5 {
                ease_in(2.0 * t) / 2.0
            } else {
                let u = 2.0 * t - 1.0;
                ((-TURNS * (u + 1.0)).sin() * (-10.0 * u).exp2() * damp.powf(u) + 2.0) / 2.0
            }
        }
    }
}

/// The exponential, its in and out forms stretched to meet 0 and 1 exactly.
fn exponential(mode: EaseMode, t: f32) -> f32 {
    let floor = (-10.0f32).exp2();
    match mode {
        EaseMode::In if t <= 0.0 => t,
        EaseMode::In => ((10.0 * (t - 1.0)).exp2() - floor) / (1.0 - floor),
        EaseMode::Out if t >= 1.0 => 1.0,
        EaseMode::Out => (1.0 - (-10.0 * t).exp2()) / (1.0 - floor),
        EaseMode::InOut if t < 0.5 => (20.0 * t - 10.0).exp2() / 2.0,
        EaseMode::InOut => 1.0 - (10.0 - 20.0 * t).exp2() / 2.0,
    }
}

fn sine(mode: EaseMode, t: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI};
    match mode {
        EaseMode::In => 1.0 - (t * FRAC_PI_2).cos(),
        EaseMode::Out => (t * FRAC_PI_2).sin(),
        EaseMode::InOut => (1.0 - (PI * t).cos()) / 2.0,
    }
}

fn circular(mode: EaseMode, t: f32) -> f32 {
    symmetric(mode, t, |u| 1.0 - (1.0 - u * u).max(0.0).sqrt())
}

/// The custom curve: the unit cubic Bézier through (0, 0), the two control points and (1, 1),
/// read at x = `t`.
fn custom(controls: [[f32; 2]; 2], t: f32) -> f32 {
    let [[x1, y1], [x2, y2]] = controls.map(|[x, y]| [f64::from(x.clamp(0.0, 1.0)), f64::from(y)]);
    let t = f64::from(t);
    // a cubic in s: 3(1-s)²s·p1 + 3(1-s)s²·p2 + s³
    let at = |s: f64, p1: f64, p2: f64| {
        let c = 3.0 * p1;
        let b = 3.0 * (p2 - p1) - c;
        let a = 1.0 - c - b;
        ((a * s + b) * s + c) * s
    };
    let slope = |s: f64| {
        let c = 3.0 * x1;
        let b = 3.0 * (x2 - x1) - c;
        let a = 1.0 - c - b;
        (3.0 * a * s + 2.0 * b) * s + c
    };
    const EPSILON: f64 = 1e-4;
    // Newton's steps first, then halving if they wander
    let mut s = t;
    let mut found = false;
    for _ in 0..8 {
        let err = at(s, x1, x2) - t;
        if err.abs() < EPSILON {
            found = true;
            break;
        }
        let d = slope(s);
        if d.abs() < 1e-6 {
            break;
        }
        s -= err / d;
    }
    if !found || !(0.0..=1.0).contains(&s) {
        let (mut lo, mut hi) = (0.0, 1.0);
        s = t;
        for _ in 0..40 {
            let x = at(s, x1, x2);
            if (x - t).abs() < EPSILON {
                break;
            }
            if x < t {
                lo = s;
            } else {
                hi = s;
            }
            s = (lo + hi) / 2.0;
        }
    }
    at(s, y1, y2) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(kind: EaseKind, mode: EaseMode) -> Easing {
        Easing { mode, ..Easing::new(kind) }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn every_curve_starts_at_zero_and_ends_at_one() {
        for kind in EaseKind::ALL {
            if matches!(kind, EaseKind::Loop) {
                continue;
            }
            for mode in EaseMode::ALL {
                let e = curve(kind, mode);
                assert!(e.ease(0.0).abs() < 2e-3, "{kind:?} {mode:?} at 0: {}", e.ease(0.0));
                assert!((e.ease(1.0) - 1.0).abs() < 2e-3, "{kind:?} {mode:?} at 1: {}", e.ease(1.0));
            }
        }
    }

    #[test]
    fn the_polynomials_ease_and_blend_with_the_line_by_intensity() {
        let q = curve(EaseKind::Quadratic, EaseMode::In);
        assert!(close(q.ease(0.5), 0.25));
        let q = curve(EaseKind::Quadratic, EaseMode::Out);
        assert!(close(q.ease(0.5), 0.75));
        let q = curve(EaseKind::Quadratic, EaseMode::InOut);
        assert!(close(q.ease(0.25), 0.125));
        assert!(close(q.ease(0.75), -2.0 * 0.5625 + 3.0 - 1.0));
        let c = curve(EaseKind::Cubic, EaseMode::Out);
        assert!(close(c.ease(0.5), 1.0 - 0.125));
        let c = curve(EaseKind::Quartic, EaseMode::InOut);
        assert!(close(c.ease(0.25), 8.0 * 0.25f32.powi(4)));
        let c = curve(EaseKind::Quintic, EaseMode::InOut);
        assert!(close(c.ease(0.75), 1.0 + 0.5 * (-0.5f32).powi(5)));
        let half = Easing { intensity: 0.5, ..curve(EaseKind::Quadratic, EaseMode::In) };
        assert!(close(half.ease(0.5), 0.5 * 0.25 + 0.5 * 0.5));
        let none = Easing { intensity: 0.0, ..curve(EaseKind::Quintic, EaseMode::Out) };
        assert!(close(none.ease(0.3), 0.3));
    }

    #[test]
    fn sine_circular_and_exponential_follow_their_formulas() {
        assert!(close(curve(EaseKind::Sine, EaseMode::Out).ease(1.0 / 3.0), 0.5));
        assert!(close(curve(EaseKind::Sine, EaseMode::InOut).ease(0.5), 0.5));
        assert!(close(curve(EaseKind::Circular, EaseMode::In).ease(0.6), 0.2));
        assert!(close(curve(EaseKind::Circular, EaseMode::Out).ease(0.4), 0.8));
        let e = curve(EaseKind::Exponential, EaseMode::In).ease(0.9);
        assert!(close(e, (0.5 - 1.0 / 1024.0) / (1.0 - 1.0 / 1024.0)));
        assert!(close(curve(EaseKind::Exponential, EaseMode::InOut).ease(0.5), 0.5));
        // the exponential and sine take no intensity
        let quiet = Easing { intensity: 0.2, ..curve(EaseKind::Sine, EaseMode::In) };
        assert_eq!(quiet.ease(0.4), curve(EaseKind::Sine, EaseMode::In).ease(0.4));
    }

    #[test]
    fn back_dips_below_zero_by_its_intensity() {
        let b = curve(EaseKind::Back, EaseMode::In);
        let low = (1..100).map(|i| b.ease(i as f32 / 100.0)).fold(f32::MAX, f32::min);
        assert!(low < -0.05, "{low}");
        let flat = Easing { intensity: 0.0, ..b.clone() };
        assert!(close(flat.ease(0.5), 0.125));
        let out = curve(EaseKind::Back, EaseMode::Out);
        assert!((1..100).any(|i| out.ease(i as f32 / 100.0) > 1.05));
    }

    #[test]
    fn elastic_wobbles_and_the_intensity_damps_it() {
        let e = curve(EaseKind::Elastic, EaseMode::Out);
        let over = (1..100).map(|i| e.ease(i as f32 / 100.0)).fold(f32::MIN, f32::max);
        assert!(over > 1.2, "{over}");
        let damped = Easing { intensity: 0.5, ..e.clone() };
        let over_damped = (1..100).map(|i| damped.ease(i as f32 / 100.0)).fold(f32::MIN, f32::max);
        assert!(over_damped < over);
    }

    #[test]
    fn the_bounce_falls_first_then_hops_lower_each_time() {
        let b = curve(EaseKind::Bounce, EaseMode::Out);
        // the first fall: t²/r² over the first fifth
        assert!(close(b.ease(0.1), 0.25));
        assert!(close(b.ease(0.2), 1.0));
        // the first hop is centred 0.2 + 0.126 in and dips to 1 - 0.63
        assert!(close(b.ease(0.326), 1.0 - 0.63));
        // after the hops die out it rests at 1
        assert!(close(b.ease(0.95), 1.0));
        let i = curve(EaseKind::Bounce, EaseMode::In);
        assert!(close(i.ease(0.9), 1.0 - b.ease(0.1)));
    }

    #[test]
    fn hold_jumps_at_the_end_and_custom_follows_its_controls() {
        let h = curve(EaseKind::Hold, EaseMode::InOut);
        assert_eq!((h.ease(0.0), h.ease(0.99), h.ease(1.0)), (0.0, 0.0, 1.0));
        let line = Easing::new(EaseKind::Custom);
        assert!(close(line.ease(0.37), 0.37));
        let ease_in_out = Easing { controls: PRESETS[2].1, ..Easing::new(EaseKind::Custom) };
        assert!(close(ease_in_out.ease(0.5), 0.5));
        assert!(ease_in_out.ease(0.2) < 0.2);
        let over = Easing { controls: [[0.3, 1.6], [0.7, 1.4]], ..Easing::new(EaseKind::Custom) };
        assert!(over.ease(0.6) > 1.0);
    }

    #[test]
    fn steps_hold_the_value_for_whole_runs_of_frames() {
        let e = Easing { step: 3, ..Easing::new(EaseKind::Linear) };
        let at: Vec<f32> = (0..=7).map(|f| e.at_frame(0, 7, f)).collect();
        assert_eq!(at[1], 0.0);
        assert_eq!(at[2], 0.0);
        assert!(close(at[3], 3.0 / 7.0));
        assert!(close(at[5], 3.0 / 7.0));
        assert!(close(at[6], 6.0 / 7.0));
        assert_eq!(at[7], 1.0);
        assert_eq!(Easing::new(EaseKind::Linear).at_frame(4, 4, 4), 0.0);
    }

    #[test]
    fn curves_are_kept_in_the_file_with_their_own_settings() {
        let linear = Easing::new(EaseKind::Linear).to_json();
        assert_eq!(linear, serde_json::json!({"tp": 0}));
        assert_eq!(Easing::new(EaseKind::Quadratic).to_json(), serde_json::json!({"tp": 1}));
        let custom = Easing::new(EaseKind::Custom).to_json();
        assert!(custom.get("oC").is_some() && custom.get("iC").is_some() && custom.get("md").is_none());
        // the older files' always-written mode reads the same
        assert_eq!(Easing::from_json(&serde_json::json!({"md": 2, "tp": 0})), Easing::new(EaseKind::Linear));
        let back = Easing { intensity: 1.4, ..Easing::new(EaseKind::Back) };
        assert_eq!(Easing::from_json(&back.to_json()), back);
        let bounce = Easing { mode: EaseMode::Out, ..Easing::new(EaseKind::Bounce) }.to_json();
        assert_eq!(bounce["tp"], 5);
        assert_eq!(bounce["md"], 1);
        assert!((bounce["bnc"].as_f64().unwrap_or(0.0) - 0.7).abs() < 1e-6);
        assert!(bounce.get("it").is_none());
        let custom = Easing { controls: [[0.25, -0.5], [0.75, 1.5]], ..Easing::new(EaseKind::Custom) };
        let back = Easing::from_json(&custom.to_json());
        assert_eq!(back, custom);
        let stepped = Easing { step: 2, intensity: 0.5, ..Easing::new(EaseKind::Cubic) };
        assert_eq!(Easing::from_json(&stepped.to_json()), stepped);
    }

    #[test]
    fn reading_is_lenient_and_keeps_unknown_keys() {
        let e = Easing::from_json(&serde_json::json!({"tp": 99, "md": 7, "it": 3.0, "zz": [1]}));
        assert_eq!((e.kind, e.mode, e.intensity), (EaseKind::Linear, EaseMode::InOut, 1.0));
        assert_eq!(e.to_json()["zz"], serde_json::json!([1]));
        let c = Easing::from_json(&serde_json::json!({"tp": 13, "iC": [-1.0, 0.5], "oC": {"x": 2, "y": 0.9}}));
        assert_eq!(c.controls, [[1.0, 0.9], [0.0, 0.5]]);
        assert_eq!(Easing::from_json(&serde_json::json!(null)), Easing::new(EaseKind::Linear));
    }
}
