//! Gradient fills: a linear or radial run of colour stops between a start and an end point, as the
//! project file keeps them (`{"g": {"v": 1, "t": 0 | 1, "g": {"v": 1, "c": [{"v": 1, "c": RGBA, "l":
//! place}…]}, "s": [x, y], "e": [x, y]}}`, the points in the shape's own space), and the colour
//! they give a point: the place along the line (linear) or out from the start (radial, the end on
//! the rim) held at both ends, the stops' colours mixed straight in their stored values at 16 bits.

use serde_json::{Map, Value};

use crate::colour::{Rgba, mix_oklab};
use crate::geom::{Affine, Vec2};
use crate::projfile::json::{array_at, f64_at, get, i64_at, num};

use super::{pair, rgba, rgba_json};

/// Linear (along the line from start to end) or radial (round the start, the end on the rim).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GradientKind {
    #[default]
    Linear,
    Radial,
}

/// A colour (straight alpha) at a place along the gradient (0 at the start, 1 at the end).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub colour: Rgba,
    pub at: f32,
}

/// A gradient fill, its points in the shape's own space.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub kind: GradientKind,
    pub stops: Vec<Stop>,
    pub start: Vec2,
    pub end: Vec2,
}

/// The most stops read from a file, and the most the drawing uses.
pub const MOST_STOPS: usize = 1024;
pub const DRAWN_STOPS: usize = 128;
/// The least length a gradient's line counts as.
const LEAST: f32 = 1.0 / 8_388_608.0;

/// A colour part as the drawing holds it: 16 bits, cut (not rounded).
fn sixteen(v: f32) -> f32 {
    if v.is_nan() || v <= 0.0 {
        0.0
    } else if v >= 1.0 {
        1.0
    } else {
        (v * 65535.0).trunc() / 65535.0
    }
}

/// A gradient's stops as the files keep them (a gradient fill's, and a palette's gradient, which
/// keeps only these): `{"v": 1, "c": [{"v": 1, "c": RGBA, "l": place}…]}`.
pub fn stops_json(stops: &[Stop]) -> Value {
    let stop = |s: &Stop| {
        let mut m = Map::new();
        m.insert("v".into(), Value::from(1));
        m.insert("c".into(), rgba_json(s.colour));
        m.insert("l".into(), num(s.at));
        Value::Object(m)
    };
    let mut colours = Map::new();
    colours.insert("v".into(), Value::from(1));
    colours.insert("c".into(), Value::Array(stops.iter().map(stop).collect()));
    Value::Object(colours)
}

/// The stops such a value holds, in its order (not sorted), [`MOST_STOPS`] at most.
pub fn read_stops(v: &Value) -> Vec<Stop> {
    array_at(v, "c")
        .iter()
        .take(MOST_STOPS)
        .map(|s| Stop { colour: get(s, "c").map_or(Rgba::BLACK, rgba), at: f64_at(s, "l").map_or(0.0, |l| l as f32) })
        .collect()
}

impl Gradient {
    /// A new gradient of `kind` from `colour` (at the start) to opaque black (at the end) across
    /// the rectangle from `origin`, `size` big: a linear one from its top left to its bottom right
    /// corner, a radial one from its middle to the bottom right corner.
    pub fn new(kind: GradientKind, colour: Rgba, origin: Vec2, size: Vec2) -> Gradient {
        let end = origin + size;
        let start = match kind {
            GradientKind::Linear => origin,
            GradientKind::Radial => origin + size * 0.5,
        };
        let stops = vec![Stop { colour: colour.clamped(), at: 0.0 }, Stop { colour: Rgba::BLACK, at: 1.0 }];
        Gradient { kind, stops, start, end }
    }

    /// The gradient a fill value (`{"g": …}`) holds, if it holds one: its stops as kept (not sorted).
    pub fn read(fill: &Value) -> Option<Gradient> {
        let g = get(fill, "g")?;
        let kind = if i64_at(g, "t") == Some(1) { GradientKind::Radial } else { GradientKind::Linear };
        Some(Gradient {
            kind,
            stops: get(g, "g").map(read_stops).unwrap_or_default(),
            start: pair(get(g, "s")).unwrap_or_default(),
            end: pair(get(g, "e")).unwrap_or_default(),
        })
    }

    /// As a fill value: `{"g": …}`.
    pub fn json(&self) -> Value {
        let point = |p: Vec2| Value::Array(vec![num(p.x), num(p.y)]);
        let mut g = Map::new();
        g.insert("v".into(), Value::from(1));
        g.insert("t".into(), Value::from(i64::from(self.kind == GradientKind::Radial)));
        g.insert("g".into(), stops_json(&self.stops));
        g.insert("s".into(), point(self.start));
        g.insert("e".into(), point(self.end));
        let mut fill = Map::new();
        fill.insert("g".into(), Value::Object(g));
        Value::Object(fill)
    }

    /// Where point `p` falls: along the line from start to end over its length (none before the
    /// start), or out from the start over the line's length (radial); past 1 beyond the end.
    pub fn place(&self, p: Vec2) -> f32 {
        let d = self.end - self.start;
        let length = d.length();
        let q = p - self.start;
        let t = match self.kind {
            GradientKind::Linear => {
                let along = if length > 0.0 { (q.x * d.x + q.y * d.y) / length } else { q.x };
                along.max(0.0) / length.max(LEAST)
            }
            GradientKind::Radial => q.length() / length.max(LEAST),
        };
        if t.is_finite() { t } else { 0.0 }
    }

    /// The colour at place `t` as the drawing gives it (straight alpha): the first stop's up to
    /// it, then each pair mixed straight between its places, the last stop's past the last pair.
    pub fn colour_at_place(&self, t: f32) -> Rgba {
        let stops = self.stops.get(..self.stops.len().min(DRAWN_STOPS)).unwrap_or_default();
        let colour = |s: &Stop| {
            let c = s.colour;
            Rgba::new(sixteen(c.r), sixteen(c.g), sixteen(c.b), sixteen(c.a))
        };
        let Some(last) = stops.last() else { return Rgba::TRANSPARENT };
        for pair in stops.windows(2) {
            let [a, b] = pair else { continue };
            if t <= b.at {
                let k = ((t - a.at) / (b.at - a.at).max(LEAST)).clamp(0.0, 1.0);
                let (ca, cb) = (colour(a), colour(b));
                let l = |x: f32, y: f32| x + (y - x) * k;
                return Rgba::new(l(ca.r, cb.r), l(ca.g, cb.g), l(ca.b, cb.b), l(ca.a, cb.a));
            }
        }
        colour(last)
    }

    /// The colour the gradient gives point `p`.
    pub fn colour_at(&self, p: Vec2) -> Rgba {
        self.colour_at_place(self.place(p))
    }

    /// The colour a stop put in at place `t` takes: the pair of stops round it mixed in OKLab
    /// (alpha straight); opaque black where no pair holds it (before the first stop, or at or
    /// past the last).
    pub fn colour_for_new_stop(&self, t: f32) -> Rgba {
        for pair in self.stops.windows(2) {
            let [a, b] = pair else { continue };
            if a.at <= t && t < b.at {
                let span = b.at - a.at;
                let k = if span > 0.0 { (t - a.at) / span } else { 0.0 };
                return mix_oklab(a.colour, b.colour, k.clamp(0.0, 1.0));
            }
        }
        Rgba::BLACK
    }

    /// Sorts the stops by place, stops at the same place keeping their order.
    fn sort(&mut self) {
        self.stops.sort_by(|a, b| a.at.total_cmp(&b.at));
    }

    /// Puts in a stop at place `t` (0 … 1) with the colour [`Gradient::colour_for_new_stop`]
    /// gives; the stop then selected: the first at that place.
    pub fn add_stop(&mut self, t: f32) -> usize {
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
        let colour = self.colour_for_new_stop(t);
        self.stops.push(Stop { colour, at: t });
        self.sort();
        self.stops.iter().position(|s| s.at == t).unwrap_or(0)
    }

    /// Moves stop `i` to place `t` (0 … 1), the stops sorted again: where it is now.
    pub fn move_stop(&mut self, i: usize, t: f32) -> usize {
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
        let Some(s) = self.stops.get_mut(i) else { return i };
        s.at = t;
        // the moved stop is told apart by a mark while the stops are sorted
        let mut marked: Vec<(Stop, bool)> = self.stops.iter().enumerate().map(|(k, s)| (*s, k == i)).collect();
        marked.sort_by(|a, b| a.0.at.total_cmp(&b.0.at));
        let at = marked.iter().position(|(_, m)| *m).unwrap_or(i);
        self.stops = marked.into_iter().map(|(s, _)| s).collect();
        at
    }

    /// Whether stop `i` is between the first and the last (only those move on the slider and can
    /// be deleted).
    pub fn is_middle(&self, i: usize) -> bool {
        i > 0 && i + 1 < self.stops.len()
    }

    /// Deletes stop `i` when it is a middle one.
    pub fn delete_stop(&mut self, i: usize) -> bool {
        if !self.is_middle(i) {
            return false;
        }
        self.stops.remove(i);
        true
    }

    /// The gradient as it shows on its shape mapped by `m` (moved, turned, flipped or scaled): its
    /// start mapped; a linear one's end set so that every point keeps its place along it (exact
    /// under any map), a radial one's end mapped (exact while `m` scales evenly).
    pub fn mapped(&self, m: Affine) -> Gradient {
        let start = m.apply(self.start);
        let mapped_end = m.apply(self.end);
        let d = self.end - self.start;
        let along = d.dot(d);
        let end = match (self.kind, m.inverse()) {
            // a point's place is (p − s)·d / |d|²; on the map it is (p′ − s′)·v, v = M⁻ᵀd / |d|²,
            // which a line from s′ to s′ + v / |v|² gives
            (GradientKind::Linear, Some(inv)) if along > 0.0 => {
                let v = Vec2::new(inv.a * d.x + inv.b * d.y, inv.c * d.x + inv.d * d.y) * (1.0 / along);
                let reach = v.dot(v);
                let end = start + v * (1.0 / reach);
                if reach > 0.0 && end.is_finite() { end } else { mapped_end }
            }
            _ => mapped_end,
        };
        Gradient { start, end, ..self.clone() }
    }

    /// The gradient a share `k` of the way from `self` to `b`: the stops paired by place in the
    /// list (colours mixed in OKLab, alpha and places straight), the longer one's extra stops as
    /// they are, the points mixed straight, the kind `self`'s.
    pub fn tween(&self, b: &Gradient, k: f32) -> Gradient {
        let l = |x: f32, y: f32| x + (y - x) * k;
        let n = self.stops.len().min(b.stops.len());
        let mut stops: Vec<Stop> = self
            .stops
            .iter()
            .zip(&b.stops)
            .map(|(p, q)| Stop { colour: mix_oklab(p.colour, q.colour, k), at: l(p.at, q.at) })
            .collect();
        let longer = if self.stops.len() > n { &self.stops } else { &b.stops };
        stops.extend(longer.iter().skip(n).copied());
        Gradient {
            kind: self.kind,
            stops,
            start: Vec2::new(l(self.start.x, b.start.x), l(self.start.y, b.start.y)),
            end: Vec2::new(l(self.end.x, b.end.x), l(self.end.y, b.end.y)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn red_to_blue() -> Gradient {
        Gradient {
            kind: GradientKind::Linear,
            stops: vec![
                Stop { colour: Rgba::new(1.0, 0.0, 0.0, 1.0), at: 0.0 },
                Stop { colour: Rgba::new(0.0, 0.0, 1.0, 0.5), at: 1.0 },
            ],
            start: Vec2::new(10.0, 0.0),
            end: Vec2::new(110.0, 0.0),
        }
    }

    fn close(a: Rgba, b: Rgba) -> bool {
        [a.r - b.r, a.g - b.g, a.b - b.b, a.a - b.a].iter().all(|d| d.abs() < 2e-4)
    }

    #[test]
    fn a_fill_value_reads_and_writes_as_the_file_keeps_it() {
        let v = json!({"g": {"v": 1, "t": 1, "s": [1.5, 2.0], "e": [30.0, 40.0], "g": {"v": 1, "c": [
            {"v": 1, "c": {"r": 1.0, "g": 0.0, "b": 0.0, "a": 1.0}, "l": 0.75},
            {"v": 1, "c": {"r": 0.0, "g": 1.0, "b": 0.0, "a": 0.5}, "l": 0.25}]}}});
        let g = Gradient::read(&v).unwrap();
        assert_eq!(g.kind, GradientKind::Radial);
        // kept in the file's order (not sorted)
        assert_eq!(g.stops.iter().map(|s| s.at).collect::<Vec<_>>(), [0.75, 0.25]);
        assert_eq!((g.start, g.end), (Vec2::new(1.5, 2.0), Vec2::new(30.0, 40.0)));
        assert_eq!(Gradient::read(&g.json()), Some(g.clone()));
        assert_eq!(g.json()["g"]["t"], json!(1));
        assert!(Gradient::read(&json!({"c": {"r": 1}})).is_none());
    }

    #[test]
    fn the_place_runs_along_the_line_or_out_from_the_start_held_at_the_ends() {
        let g = red_to_blue();
        assert_eq!(g.place(Vec2::new(10.0, 50.0)), 0.0);
        assert!((g.place(Vec2::new(60.0, -20.0)) - 0.5).abs() < 1e-6);
        // before the start: none; past the end: past 1
        assert_eq!(g.place(Vec2::new(-40.0, 0.0)), 0.0);
        assert!((g.place(Vec2::new(160.0, 0.0)) - 1.5).abs() < 1e-6);
        let radial = Gradient { kind: GradientKind::Radial, ..g.clone() };
        assert!((radial.place(Vec2::new(10.0, 50.0)) - 0.5).abs() < 1e-6);
        assert!((radial.place(Vec2::new(-40.0, 0.0)) - 0.5).abs() < 1e-6);
        // a line of no length: everything at the start's colour or the far one's
        let dot = Gradient { end: g.start, ..g.clone() };
        assert!(dot.place(Vec2::new(11.0, 0.0)) > 1.0);
        assert_eq!(dot.place(Vec2::new(5.0, 0.0)), 0.0);
    }

    #[test]
    fn the_colours_mix_straight_between_stops_and_hold_past_the_ends() {
        let g = red_to_blue();
        assert!(close(g.colour_at(Vec2::new(0.0, 0.0)), Rgba::new(1.0, 0.0, 0.0, 1.0)));
        assert!(close(g.colour_at(Vec2::new(60.0, 0.0)), Rgba::new(0.5, 0.0, 0.5, 0.75)));
        assert!(close(g.colour_at(Vec2::new(500.0, 0.0)), Rgba::new(0.0, 0.0, 1.0, 0.5)));
        // stops inside: the first's colour up to it, the last's beyond it
        let inner = Gradient {
            stops: vec![
                Stop { colour: Rgba::WHITE, at: 0.25 },
                Stop { colour: Rgba::BLACK, at: 0.5 },
                Stop { colour: Rgba::new(1.0, 0.0, 0.0, 1.0), at: 0.75 },
            ],
            ..g.clone()
        };
        assert!(close(inner.colour_at_place(0.1), Rgba::WHITE));
        assert!(close(inner.colour_at_place(0.375), Rgba::new(0.5, 0.5, 0.5, 1.0)));
        assert!(close(inner.colour_at_place(0.9), Rgba::new(1.0, 0.0, 0.0, 1.0)));
        // the parts cut to 16 bits
        let third = Gradient { stops: vec![Stop { colour: Rgba::new(1.0 / 3.0, 0.0, 0.0, 1.0), at: 0.0 }], ..g };
        assert_eq!(third.colour_at_place(0.0).r, (65535.0f32 / 3.0).trunc() / 65535.0);
        // no stops: nothing
        let none = Gradient { stops: Vec::new(), ..red_to_blue() };
        assert_eq!(none.colour_at_place(0.5), Rgba::TRANSPARENT);
    }

    #[test]
    fn stops_put_in_take_the_oklab_mix_or_black_and_sort_keeping_ties_in_order() {
        let mut g = red_to_blue();
        let at = g.add_stop(0.5);
        assert_eq!(at, 1);
        assert!(close(g.stops[1].colour, mix_oklab(g.stops[0].colour, g.stops[2].colour, 0.5)));
        // at or past the last stop: black, after the last stop (the first at its place selected)
        let at = g.add_stop(1.0);
        assert_eq!((at, g.stops[3].colour), (2, Rgba::BLACK));
        assert_eq!(g.stops.len(), 4);
        // a middle stop moved to 0 stays after the first; then deleted; the ends can't be
        let i = g.move_stop(1, 0.0);
        assert_eq!(i, 1);
        let i = g.move_stop(1, 0.9);
        assert_eq!(i, 1, "{:?}", g.stops);
        assert!(!g.delete_stop(0) && !g.delete_stop(3));
        assert!(g.delete_stop(1));
        assert_eq!(g.stops.len(), 3);
        // a stop moved past another changes place in the list
        let mut h = red_to_blue();
        h.add_stop(0.2);
        h.add_stop(0.6);
        assert_eq!(h.move_stop(1, 0.8), 2);
        assert_eq!(h.stops.iter().map(|s| s.at).collect::<Vec<_>>(), [0.0, 0.6, 0.8, 1.0]);
    }

    #[test]
    fn gradients_tween_stop_by_stop_their_points_straight_and_their_kind_held() {
        let a = red_to_blue();
        let mut b = Gradient { kind: GradientKind::Radial, start: Vec2::new(30.0, 20.0), ..a.clone() };
        b.stops[1].at = 0.5;
        b.stops.push(Stop { colour: Rgba::WHITE, at: 1.0 });
        let m = a.tween(&b, 0.5);
        assert_eq!(m.kind, GradientKind::Linear);
        assert_eq!(m.start, Vec2::new(20.0, 10.0));
        assert_eq!(m.stops.len(), 3);
        assert!((m.stops[1].at - 0.75).abs() < 1e-6);
        assert_eq!(m.stops[2], b.stops[2]);
    }

    #[test]
    fn a_mapped_gradient_gives_each_mapped_point_the_place_it_had() {
        // squashed, sheared, turned and moved: a linear gradient keeps every point's place exactly
        let m = Affine { a: 1.5, b: 0.4, c: -0.3, d: 0.6, e: 70.0, f: -12.0 };
        let mut linear = red_to_blue();
        (linear.start, linear.end) = (Vec2::new(10.0, 20.0), Vec2::new(50.0, 35.0));
        let moved = linear.mapped(m);
        for p in [Vec2::new(10.0, 20.0), Vec2::new(30.0, 0.0), Vec2::new(44.0, 61.0), Vec2::new(90.0, 35.0)] {
            assert!((moved.place(m.apply(p)) - linear.place(p)).abs() < 1e-4, "{p:?}");
        }
        // a radial one flipped and scaled evenly keeps them too
        let radial = Gradient { kind: GradientKind::Radial, ..linear };
        let even = Affine { a: -2.0, b: 0.0, c: 0.0, d: 2.0, e: 100.0, f: 5.0 }.then(Affine::rotate(0.3));
        let moved = radial.mapped(even);
        for p in [Vec2::new(10.0, 20.0), Vec2::new(30.0, 0.0), Vec2::new(44.0, 61.0)] {
            assert!((moved.place(even.apply(p)) - radial.place(p)).abs() < 1e-4, "{p:?}");
        }
    }
}
