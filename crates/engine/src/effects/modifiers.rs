//! Property modifiers: effects that change one of the carrying layer's properties as frames go
//! by instead of drawing. Noise adds (or multiplies by, or puts in place) a random value drawn
//! afresh each frame, the same for a frame every time; Spin turns the layer at so many turns a
//! second; Orient Along Motion Path turns it the way its motion path heads.
//!
//! The random values come from a Mersenne Twister seeded with the effect's seed plus the frame,
//! mapped evenly onto min..max in 2²⁴ steps. (The reference's generator maps its draws in a way
//! not known yet, so the values differ from its; they are as steady and as even.)

use std::f32::consts::TAU;

use super::{Effect, EffectKind, Operation};
use crate::geom::Vec2;
use crate::keyframes::{Keyframes, POSITION, POSITION_X, POSITION_Y, ROTATION, SCALE_X, SCALE_Y};
use crate::transform::Transform;

/// The channels a modifier aimed at `target` changes: a group stands for its parts.
fn reaches(target: &str, channel: &str) -> bool {
    match target {
        "s" => channel == SCALE_X || channel == SCALE_Y,
        t if t == POSITION => channel == POSITION_X || channel == POSITION_Y || channel == POSITION,
        t => t == channel,
    }
}

/// The transform `plain` with its keys `keys` over it at frame `local` (from 0), then changed by
/// the shown modifiers of `effects` in order; `fps` is the scene's rate.
pub fn transform_at(effects: &[Effect], plain: &Transform, keys: &Keyframes, local: i64, fps: u32) -> Transform {
    let mut t = plain.tweened(keys, local);
    if effects.iter().any(|e| e.visible) {
        let orients = effects.iter().any(|e| e.visible && e.kind == EffectKind::Orient);
        let heading = if orients { heading(plain, keys, local) } else { 0.0 };
        let m = |channel: &str, v: f32| changed(effects, channel, v, local, fps, heading);
        t.position = Vec2::new(m(POSITION_X, t.position.x), m(POSITION_Y, t.position.y));
        t.rotation = m(ROTATION, t.rotation);
        t.scale = Vec2::new(m(SCALE_X, t.scale.x), m(SCALE_Y, t.scale.y));
    }
    t
}

/// The way a layer placed by `plain` and keyed by `keys` heads along its motion path at frame
/// `local` (from 0), radians clockwise from rightwards: the way from where its keys put it at that
/// frame to where they put it a frame later, its position as it is drawn (before any modifier).
/// From the frame before its last position key on (the last across key, when the position is
/// kept across and down; none without either) the heading stays that of the last frame's step;
/// standing still, or without position keys, it heads rightwards (0).
pub fn heading(plain: &Transform, keys: &Keyframes, local: i64) -> f32 {
    let last = |id: &str| keys.channel(id).and_then(|c| c.keys.iter().map(|k| k.frame).max());
    let Some(end) = last(POSITION).or_else(|| last(POSITION_X)) else { return 0.0 };
    let n = local.min(end.saturating_sub(1));
    let (a, b) = (plain.tweened(keys, n).position, plain.tweened(keys, n.saturating_add(1)).position);
    let step = b - a;
    let angle = step.y.atan2(step.x);
    if angle.is_finite() { angle } else { 0.0 }
}

/// Property `channel`'s value `value` at the carrying layer's frame `frame` (from 0) as its
/// shown modifiers change it, in order; `fps` is the scene's rate. (Orient Along Motion Path adds
/// nothing here: its heading needs the layer's keys, see [`transform_at`].)
pub fn modified(effects: &[Effect], channel: &str, value: f32, frame: i64, fps: u32) -> f32 {
    changed(effects, channel, value, frame, fps, 0.0)
}

/// As [`modified`], an Orient Along Motion Path adding `heading` to the rotation.
fn changed(effects: &[Effect], channel: &str, value: f32, frame: i64, fps: u32, heading: f32) -> f32 {
    let mut v = value;
    for e in effects.iter().filter(|e| e.visible) {
        match e.at(frame) {
            EffectKind::Noise { target, operation, min, max, seed } if reaches(&target, channel) => {
                let n = noise(seed, frame, min, max);
                v = match operation {
                    Operation::Replace => n,
                    Operation::Add => v + n,
                    Operation::Multiply => v * n,
                };
            }
            EffectKind::Spin { clockwise, .. } if channel == ROTATION => {
                v += spin_turns(e, frame, fps) * TAU * if clockwise { 1.0 } else { -1.0 };
            }
            EffectKind::Orient if channel == ROTATION => v += heading,
            _ => {}
        }
    }
    v
}

/// The turns a spin has made by frame `frame` (from 0). With one speed (no keys, or one), speed ×
/// frames ÷ the rate. With keyed speeds: before the first key, its speed; a stretch between keys
/// already passed whose curve is one of the smooth ones eased in and out, the mean of its two
/// speeds over its length; any other stretch passed, and the one `frame` is in, frame by frame at
/// the speed each frame has; after the last key, its speed (frame by frame after a looping key).
fn spin_turns(e: &Effect, frame: i64, fps: u32) -> f32 {
    use crate::easing::{EaseKind, EaseMode};
    let fps = fps.max(1) as f32;
    let speed = |f: i64| match e.at(f) {
        EffectKind::Spin { speed, .. } if speed.is_finite() => speed,
        _ => 0.0,
    };
    let n = frame.clamp(-100_000, 100_000);
    let keys = e.keyframes.channel("sp").map_or(&[][..], |c| c.keys.as_slice());
    let value = |i: usize| match keys.get(i).map(|k| &k.value) {
        Some(crate::keyframes::KeyValue::Float(v)) if v.is_finite() => *v,
        _ => 0.0,
    };
    let frames = |from: i64, to: i64| (from..to).map(speed).sum::<f32>();
    if keys.len() < 2 || n <= 0 {
        if n < 0 {
            return -frames(n, 0) / fps;
        }
        return speed(0) * n as f32 / fps;
    }
    let first = keys.first().map_or(0, |k| k.frame);
    let mut turns = value(0) * first.clamp(0, n) as f32;
    for (i, pair) in keys.windows(2).enumerate() {
        let [a, b] = pair else { continue };
        if a.frame >= n {
            break;
        }
        let smooth = matches!(
            a.easing.kind,
            EaseKind::Linear
                | EaseKind::Quadratic
                | EaseKind::Cubic
                | EaseKind::Quartic
                | EaseKind::Quintic
                | EaseKind::Bounce
                | EaseKind::Elastic
                | EaseKind::Exponential
                | EaseKind::Sine
                | EaseKind::Circular
        ) && a.easing.mode == EaseMode::InOut;
        if b.frame <= n && smooth {
            turns += (value(i) + value(i + 1)) / 2.0 * (b.frame - a.frame) as f32;
        } else {
            turns += frames(a.frame.max(0), b.frame.min(n));
        }
    }
    if let Some(last) = keys.last()
        && last.frame < n
    {
        turns += if last.easing.kind == EaseKind::Loop {
            frames(last.frame.max(0), n)
        } else {
            value(keys.len() - 1) * (n - last.frame.max(0)) as f32
        };
    }
    turns / fps
}

/// The noise for frame `frame`: an even draw in `min..=max` from a generator seeded with
/// `seed + frame` (the ends swapped if the wrong way round).
pub fn noise(seed: i64, frame: i64, min: f32, max: f32) -> f32 {
    let (lo, hi) = if min > max { (max, min) } else { (min, max) };
    let mut mt = Twister::new(seed.wrapping_add(frame) as u32);
    // a whole number in 0..=2²⁴ by Lemire's method, then onto lo..=hi
    const SPAN: u64 = (1 << 24) + 1;
    let r = loop {
        let m = u64::from(mt.next()) * SPAN;
        if (m & 0xFFFF_FFFF) >= 0x00FF_FF01 {
            break m >> 32;
        }
    };
    if r == 1 << 24 { hi } else { lo + (hi - lo) * (r as f32 / (1u32 << 24) as f32) }
}

/// The 32-bit Mersenne Twister (MT19937).
struct Twister {
    state: [u32; 624],
    at: usize,
}

impl Twister {
    fn new(seed: u32) -> Twister {
        let mut state = [0u32; 624];
        let mut prev = seed;
        for (i, s) in state.iter_mut().enumerate() {
            *s = if i == 0 { seed } else { 1_812_433_253u32.wrapping_mul(prev ^ (prev >> 30)).wrapping_add(i as u32) };
            prev = *s;
        }
        Twister { state, at: 624 }
    }

    fn next(&mut self) -> u32 {
        if self.at >= 624 {
            self.twist();
        }
        let mut y = self.state.get(self.at).copied().unwrap_or(0);
        self.at += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9D2C_5680;
        y ^= (y << 15) & 0xEFC6_0000;
        y ^ (y >> 18)
    }

    fn twist(&mut self) {
        for i in 0..624 {
            let s = |k: usize| self.state.get(k % 624).copied().unwrap_or(0);
            let y = (s(i) & 0x8000_0000) | (s(i + 1) & 0x7FFF_FFFF);
            let mut v = s(i + 397) ^ (y >> 1);
            if y & 1 == 1 {
                v ^= 0x9908_B0DF;
            }
            if let Some(slot) = self.state.get_mut(i) {
                *slot = v;
            }
        }
        self.at = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::easing::Easing;
    use crate::effects::{NOISE, SPIN};
    use crate::keyframes::{FLOAT, KeyValue};

    #[test]
    fn the_twister_gives_the_known_sequence() {
        // MT19937 seeded with 5489: its first outputs as published
        let mut mt = Twister::new(5489);
        assert_eq!((mt.next(), mt.next(), mt.next()), (3_499_211_612, 581_869_302, 3_890_346_734));
    }

    #[test]
    fn noise_is_the_same_for_a_frame_each_time_and_within_its_range() {
        let a: Vec<f32> = (0..50).map(|f| noise(0, f, -10.0, 10.0)).collect();
        let b: Vec<f32> = (0..50).map(|f| noise(0, f, -10.0, 10.0)).collect();
        assert_eq!(a, b);
        assert!(a.iter().all(|v| (-10.0..=10.0).contains(v)));
        // it changes from frame to frame, and with the seed
        assert!(a.windows(2).filter(|w| w[0] != w[1]).count() > 45);
        assert_ne!(noise(1, 0, -10.0, 10.0), a[0]);
        // the seed and the frame add up
        assert_eq!(noise(3, 4, 0.0, 1.0), noise(7, 0, 0.0, 1.0));
        // the wrong way round is the same range
        assert!((0..20).all(|f| (2.0..=5.0).contains(&noise(9, f, 5.0, 2.0))));
        assert_eq!(noise(9, 3, 4.0, 4.0), 4.0);
    }

    #[test]
    fn modifiers_change_their_property_by_their_operation() {
        let mut add = Effect::new(1, NOISE);
        let y = modified(std::slice::from_ref(&add), POSITION_Y, 100.0, 3, 24);
        assert_eq!(y, 100.0 + noise(0, 3, -10.0, 10.0));
        assert_eq!(modified(std::slice::from_ref(&add), POSITION_X, 100.0, 3, 24), 100.0);
        if let EffectKind::Noise { target, operation, min, max, .. } = &mut add.kind {
            *target = "s".into();
            *operation = Operation::Multiply;
            (*min, *max) = (2.0, 2.0);
        }
        assert_eq!(modified(std::slice::from_ref(&add), SCALE_X, 1.5, 0, 24), 3.0);
        assert_eq!(modified(std::slice::from_ref(&add), SCALE_Y, 1.5, 0, 24), 3.0);
        add.visible = false;
        assert_eq!(modified(std::slice::from_ref(&add), SCALE_Y, 1.5, 0, 24), 1.5);
    }

    #[test]
    fn spin_turns_at_its_speed_and_adds_its_keyed_speeds_up() {
        let mut spin = Effect::new(1, SPIN);
        // one turn a second at 24 fps: a quarter turn by frame 6
        let r = modified(std::slice::from_ref(&spin), ROTATION, 0.0, 6, 24);
        assert!((r - TAU / 4.0).abs() < 1e-5);
        if let EffectKind::Spin { clockwise, .. } = &mut spin.kind {
            *clockwise = false;
        }
        assert!((modified(std::slice::from_ref(&spin), ROTATION, 0.0, 6, 24) + TAU / 4.0).abs() < 1e-5);
        // keyed: 1 turn a second held for 12 frames, then 3
        let mut keyed = Effect::new(2, SPIN);
        let hold = Easing::new(crate::easing::EaseKind::Hold);
        keyed.keyframes.channel_mut("sp", FLOAT).unwrap().set(0, KeyValue::Float(1.0), &hold);
        keyed.keyframes.channel_mut("sp", FLOAT).unwrap().set(12, KeyValue::Float(3.0), &hold);
        let r = modified(std::slice::from_ref(&keyed), ROTATION, 0.0, 24, 24);
        assert!((r - TAU * (0.5 + 1.5)).abs() < 1e-4, "{r}");
        // eased in and out (linear): a stretch passed counts the mean of its speeds; the stretch
        // under way adds frame by frame
        let mut smooth = Effect::new(3, SPIN);
        let linear = Easing::new(crate::easing::EaseKind::Linear);
        smooth.keyframes.channel_mut("sp", FLOAT).unwrap().set(0, KeyValue::Float(1.0), &linear);
        smooth.keyframes.channel_mut("sp", FLOAT).unwrap().set(24, KeyValue::Float(3.0), &linear);
        let r = modified(std::slice::from_ref(&smooth), ROTATION, 0.0, 24, 24);
        assert!((r - TAU * 2.0).abs() < 1e-4, "{r}");
        let r = modified(std::slice::from_ref(&smooth), ROTATION, 0.0, 12, 24);
        assert!((r - TAU * 17.5 / 24.0).abs() < 1e-4, "{r}");
        // after the last key, its speed
        let r = modified(std::slice::from_ref(&smooth), ROTATION, 0.0, 36, 24);
        assert!((r - TAU * (2.0 + 1.5)).abs() < 1e-4, "{r}");
    }

    /// Keys of a position moving along `points` (frame, x, y), each key's curve `kinds`.
    fn moving(points: &[(i64, f32, f32)], kind: crate::easing::EaseKind) -> Keyframes {
        let mut keys = Keyframes::default();
        let c = keys.channel_mut(POSITION, crate::keyframes::POINT).unwrap();
        for &(f, x, y) in points {
            let at = KeyValue::Point { at: Vec2::new(x, y), inward: Vec2::ZERO, outward: Vec2::ZERO };
            c.set(f, at, &Easing::new(kind));
        }
        keys
    }

    #[test]
    fn orient_heads_the_way_the_motion_path_goes_and_holds_its_last_step() {
        use crate::easing::EaseKind;
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
        let plain = Transform::default();
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        // down and right at 45°: clockwise on the canvas (y grows downwards)
        let keys = moving(&[(5, 0.0, 0.0), (15, 10.0, 10.0)], EaseKind::Linear);
        assert!(near(heading(&plain, &keys, 8), FRAC_PI_4));
        // before the first key it stands still: rightwards
        assert_eq!(heading(&plain, &keys, 2), 0.0);
        // from the frame before the last key on, the last step's way, however late
        assert!(near(heading(&plain, &keys, 14), FRAC_PI_4) && near(heading(&plain, &keys, 400), FRAC_PI_4));
        // standing still on a hold, then the jump's way on the frame before it (straight up)
        let held = moving(&[(0, 0.0, 0.0), (10, 0.0, -10.0)], EaseKind::Hold);
        assert_eq!(heading(&plain, &held, 4), 0.0);
        assert!(near(heading(&plain, &held, 9), -FRAC_PI_2));
        // a loop keeps the layer going round but the heading frozen at the last step's
        let mut looped = moving(&[(0, 0.0, 0.0), (10, 0.0, 10.0)], EaseKind::Linear);
        let c = looped.channel_mut(POSITION, crate::keyframes::POINT).unwrap();
        c.keys[1].easing = Easing { looped: 1, ..Easing::new(EaseKind::Loop) };
        assert!(near(heading(&plain, &looped, 15), FRAC_PI_2));
        // one key, or none: rightwards
        assert_eq!(heading(&plain, &moving(&[(3, 5.0, 5.0)], EaseKind::Linear), 3), 0.0);
        assert_eq!(heading(&plain, &Keyframes::default(), 3), 0.0);
        // across and down kept apart: only the across keys count for the end, down alone never
        let mut split = Keyframes::default();
        let x = split.channel_mut(POSITION_X, FLOAT).unwrap();
        x.set(0, KeyValue::Float(0.0), &Easing::default());
        x.set(4, KeyValue::Float(4.0), &Easing::default());
        let y = split.channel_mut(POSITION_Y, FLOAT).unwrap();
        y.set(0, KeyValue::Float(0.0), &Easing::default());
        y.set(8, KeyValue::Float(8.0), &Easing::default());
        // at 1: one across, one down: 45°; from 3 on frozen at that, though down still moves
        assert!(near(heading(&plain, &split, 1), FRAC_PI_4) && near(heading(&plain, &split, 6), FRAC_PI_4));
        let mut down = Keyframes::default();
        let y = down.channel_mut(POSITION_Y, FLOAT).unwrap();
        y.set(0, KeyValue::Float(0.0), &Easing::default());
        y.set(8, KeyValue::Float(8.0), &Easing::default());
        assert_eq!(heading(&plain, &down, 3), 0.0);
    }

    #[test]
    fn orient_adds_its_heading_to_the_rotation_in_order_while_shown() {
        use crate::easing::EaseKind;
        let keys = moving(&[(0, 0.0, 0.0), (10, 0.0, 10.0)], EaseKind::Linear);
        let plain = Transform { rotation: 0.25, ..Transform::default() };
        let orient = Effect::new(1, crate::effects::ORIENT);
        assert_eq!(orient.kind, EffectKind::Orient);
        let t = transform_at(std::slice::from_ref(&orient), &plain, &keys, 4, 24);
        assert!((t.rotation - (0.25 + std::f32::consts::FRAC_PI_2)).abs() < 1e-5, "{}", t.rotation);
        // twice: added twice; hidden: nothing
        let both = [orient.clone(), orient.clone()];
        assert!((transform_at(&both, &plain, &keys, 4, 24).rotation - (0.25 + std::f32::consts::PI)).abs() < 1e-5);
        let hidden = Effect { visible: false, ..orient.clone() };
        assert_eq!(transform_at(std::slice::from_ref(&hidden), &plain, &keys, 4, 24).rotation, 0.25);
        // after a spin, in order: the two add up
        let spin = Effect::new(2, SPIN);
        let r = transform_at(&[spin, orient], &plain, &keys, 6, 24).rotation;
        assert!((r - (0.25 + TAU / 4.0 + std::f32::consts::FRAC_PI_2)).abs() < 1e-4, "{r}");
        // the position is left as the keys put it
        assert_eq!(t.position, Vec2::new(0.0, 4.0));
    }
}
