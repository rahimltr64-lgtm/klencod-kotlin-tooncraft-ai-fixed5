//! The Perspective effect: the four corners of a layer's picture each moved by an offset in
//! fractions of the picture's box (top left, top right, bottom left, bottom right), the picture
//! following so that straight lines stay straight (see [`crate::distort::Perspective`]). Corner
//! `i` is keyed on `cx,i` and `cy,i`, whose values replace its offset. Bones never move its corners.

use serde_json::{Value, json};

use crate::distort::Perspective;
use crate::geom::Vec2;
use crate::keyframes::Keyframes;
use crate::projfile::json::{get, num, number};

/// The record's key for each corner, in the offsets' order.
pub const KEYS: [&str; 4] = ["c0", "c1", "c2", "c3"];

/// The corners' names, in the offsets' order.
pub const CORNER_NAMES: [&str; 4] = ["Top Left", "Top Right", "Bottom Left", "Bottom Right"];

/// The channel keying corner `i`'s x offset (`x`) or y offset.
pub fn channel(x: bool, i: usize) -> String {
    format!("{},{i}", if x { "cx" } else { "cy" })
}

/// The perspective a record holds: each corner's `[x, y]`, a missing (or unreadable) one at zero.
pub fn read(v: &Value) -> Perspective {
    let mut p = Perspective::default();
    for (slot, key) in p.offsets.iter_mut().zip(KEYS) {
        let pair = get(v, key).and_then(Value::as_array);
        let at = |i: usize| pair.and_then(|a| a.get(i)).and_then(number).map(|x| x as f32);
        if let (Some(x), Some(y)) = (at(0), at(1)) {
            *slot = Vec2::new(x, y);
        }
    }
    p
}

/// Its keys as the file writes them: each corner only while it is moved.
pub fn keys(p: &Perspective) -> Vec<(&'static str, Option<Value>)> {
    KEYS.iter().zip(p.offsets).map(|(key, o)| (*key, (o != Vec2::ZERO).then(|| json!([num(o.x), num(o.y)])))).collect()
}

/// `p` at `frame`: each corner's offset from its keys where it has them.
pub fn at(p: &Perspective, keys: &Keyframes, frame: i64) -> Perspective {
    let mut out = *p;
    for (i, o) in out.offsets.iter_mut().enumerate() {
        let keyed = |x: bool| keys.float_at(&channel(x, i), frame).filter(|v| v.is_finite());
        *o = Vec2::new(keyed(true).unwrap_or(o.x), keyed(false).unwrap_or(o.y));
    }
    out
}

/// The box round where its corners lie over box `b` (`[x0, y0, x1, y1]`): what its picture covers.
pub fn reach(p: &Perspective, b: [f32; 4]) -> [f32; 4] {
    let [x0, y0, x1, y1] = b;
    let mut r = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    for k in 0..4 {
        let q = p.corner(k);
        let at = Vec2::new(x0 + q.x * (x1 - x0), y0 + q.y * (y1 - y0));
        if at.is_finite() {
            r = [r[0].min(at.x), r[1].min(at.y), r[2].max(at.x), r[3].max(at.y)];
        }
    }
    if r.iter().all(|v| v.is_finite()) { r } else { b }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyframes::{FLOAT, KeyValue};

    #[test]
    fn a_record_s_corners_are_read_and_written_as_the_app_keeps_them() {
        let v = json!({"c1": [0.25, -0.125], "c3": [0, 0.5], "c2": "odd"});
        let p = read(&v);
        assert_eq!(p.offsets, [Vec2::ZERO, Vec2::new(0.25, -0.125), Vec2::ZERO, Vec2::new(0.0, 0.5)]);
        let written: Vec<(&str, Option<Value>)> = keys(&p);
        assert_eq!(
            written,
            vec![("c0", None), ("c1", Some(json!([0.25, -0.125]))), ("c2", None), ("c3", Some(json!([0, 0.5])))]
        );
        // a new one writes nothing of its own
        assert!(keys(&Perspective::default()).iter().all(|(_, v)| v.is_none()));
    }

    #[test]
    fn keys_replace_a_corner_s_offset_between_them() {
        let mut p = Perspective::default();
        p.offsets[3] = Vec2::new(0.1, 0.2);
        let mut k = Keyframes::default();
        let e = crate::easing::Easing::default();
        let c = k.channel_mut(&channel(false, 3), FLOAT).unwrap();
        c.set(0, KeyValue::Float(0.0), &e);
        c.set(24, KeyValue::Float(0.3), &e);
        let mid = at(&p, &k, 12);
        assert_eq!(mid.offsets[3].x, 0.1);
        assert!((mid.offsets[3].y - 0.15).abs() < 1e-6);
        assert_eq!(at(&p, &k, 30).offsets[3].y, 0.3);
        assert_eq!(channel(true, 2), "cx,2");
    }

    #[test]
    fn its_reach_is_the_box_round_its_corners() {
        let mut p = Perspective::default();
        p.offsets[0] = Vec2::new(-0.5, 0.0);
        p.offsets[3] = Vec2::new(0.25, 0.5);
        assert_eq!(reach(&p, [10.0, 20.0, 110.0, 70.0]), [-40.0, 20.0, 135.0, 95.0]);
    }
}
