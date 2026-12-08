//! The Warp effect: a 4 × 4 grid of points over a layer's picture, each moved by an offset in
//! fractions of the picture's box, the picture following the smooth patch they pull it into (see
//! [`crate::distort::Warp`]). Point (i, j) (i across, j down) is keyed on `cx,i,j` and `cy,i,j`,
//! whose values replace its offset; the points' depths (which part shows in front where the
//! picture folds over itself) are never keyed.

use serde_json::{Value, json};

use crate::distort::{WARP_SIDE, Warp};
use crate::geom::Vec2;
use crate::keyframes::Keyframes;
use crate::projfile::json::{get, num, number};

/// The channel keying point (`i` across, `j` down)'s x offset (`x`) or y offset.
pub fn channel(x: bool, i: usize, j: usize) -> String {
    format!("{},{i},{j}", if x { "cx" } else { "cy" })
}

/// The warp a record holds (`o`, `z`, `cZ`; the grid is always 4 × 4, whatever `w` and `h` say): a
/// list that is missing or not sixteen long reads as all zero (or all false).
pub fn read(v: &Value) -> Warp {
    let list = |key: &str| get(v, key).and_then(Value::as_array).filter(|a| a.len() == WARP_SIDE * WARP_SIDE);
    let mut w = Warp::default();
    if let Some(o) = list("o") {
        for (slot, p) in w.offsets.iter_mut().zip(o) {
            let p = p.as_array();
            let at = |i: usize| p.and_then(|p| p.get(i)).and_then(number).map_or(0.0, |x| x as f32);
            *slot = Vec2::new(at(0), at(1));
        }
    }
    if let Some(z) = list("z") {
        for (slot, d) in w.depths.iter_mut().zip(z) {
            *slot = number(d).map_or(0.0, |x| x as f32);
        }
    }
    if let Some(c) = list("cZ") {
        for (slot, f) in w.custom.iter_mut().zip(c) {
            *slot = f.as_bool().unwrap_or(false);
        }
    }
    w
}

/// Its keys as the file writes them: the offsets while one isn't zero, the depths and whether each
/// was set by hand while a depth isn't zero.
pub fn keys(w: &Warp) -> Vec<(&'static str, Option<Value>)> {
    let offsets = w.offsets.iter().map(|o| json!([num(o.x), num(o.y)])).collect();
    let deep = !w.level();
    vec![
        ("o", (!w.is_flat()).then_some(Value::Array(offsets))),
        ("z", deep.then(|| Value::Array(w.depths.iter().map(|d| num(*d)).collect()))),
        ("cZ", deep.then(|| json!(w.custom))),
    ]
}

/// `w` at `frame`: each point's offset from its keys where it has them.
pub fn at(w: &Warp, keys: &Keyframes, frame: i64) -> Warp {
    let mut out = *w;
    for (k, o) in out.offsets.iter_mut().enumerate() {
        let (i, j) = (k % WARP_SIDE, k / WARP_SIDE);
        let keyed = |x: bool| keys.float_at(&channel(x, i, j), frame).filter(|v| v.is_finite());
        *o = Vec2::new(keyed(true).unwrap_or(o.x), keyed(false).unwrap_or(o.y));
    }
    out
}

/// The box round where the warp's points lie over box `b` (`[x0, y0, x1, y1]`): what its picture
/// covers (the patch lies within its points).
pub fn reach(w: &Warp, b: [f32; 4]) -> [f32; 4] {
    let [x0, y0, x1, y1] = b;
    let mut r = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    for k in 0..WARP_SIDE * WARP_SIDE {
        let q = w.point(k);
        let p = Vec2::new(x0 + q.x * (x1 - x0), y0 + q.y * (y1 - y0));
        if p.is_finite() {
            r = [r[0].min(p.x), r[1].min(p.y), r[2].max(p.x), r[3].max(p.y)];
        }
    }
    if r.iter().all(|v| v.is_finite()) { r } else { b }
}
