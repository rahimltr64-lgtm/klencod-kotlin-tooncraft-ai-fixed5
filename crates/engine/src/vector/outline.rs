//! The outline of a line drawn along points, each with its own half width: the edge on the left
//! going forward, the end cap, the edge on the right coming back, the start cap. Inner corners go
//! through the point itself, so the outline filled by the non-zero rule never has holes.

use crate::brush::{LineCap, LineJoin};
use crate::geom::Vec2;

/// How far an arc's straight pieces may stray from the true arc, canvas pixels.
const ARC_TOLERANCE: f32 = 0.1;
/// Points closer than this are one.
const SAME_POINT: f32 = 1e-3;
/// A miter longer than this many half widths is cut back to a bevel.
const MITER_LIMIT: f32 = 4.0;

/// A point of the line with its half width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knot {
    pub at: Vec2,
    pub radius: f32,
}

impl Knot {
    pub fn new(x: f32, y: f32, radius: f32) -> Knot {
        Knot { at: Vec2::new(x, y), radius }
    }
}

/// The closed outline of the line along `knots`, or a disc where they all meet in one place.
/// Empty when no knot has any width.
pub fn outline(knots: &[Knot], cap: LineCap, join: LineJoin) -> Vec<Vec2> {
    let mut pts: Vec<Knot> = Vec::with_capacity(knots.len());
    for k in knots.iter().filter(|k| k.at.is_finite() && k.radius.is_finite()) {
        let k = Knot { radius: k.radius.max(0.0), ..*k };
        match pts.last_mut() {
            Some(last) if last.at.distance(k.at) < SAME_POINT => last.radius = last.radius.max(k.radius),
            _ => pts.push(k),
        }
    }
    if pts.iter().all(|k| k.radius <= 0.0) {
        return Vec::new();
    }
    let (Some(first), Some(last)) = (pts.first().copied(), pts.last().copied()) else { return Vec::new() };
    if pts.len() == 1 {
        return disc(first.at, first.radius);
    }
    let dirs: Vec<Vec2> = pts.windows(2).map(dir).collect();
    let mut out = Vec::with_capacity(pts.len() * 2 + 32);
    side(&pts, &dirs, join, &mut out);
    let end_dir = dirs.last().copied().unwrap_or(Vec2::new(1.0, 0.0));
    cap_at(last, end_dir, cap, &mut out);
    let back: Vec<Knot> = pts.iter().rev().copied().collect();
    let back_dirs: Vec<Vec2> = dirs.iter().rev().map(|d| Vec2::new(-d.x, -d.y)).collect();
    side(&back, &back_dirs, join, &mut out);
    let start_dir = back_dirs.last().copied().unwrap_or(Vec2::new(-1.0, 0.0));
    cap_at(first, start_dir, cap, &mut out);
    out
}

/// A disc as a polygon.
pub fn disc(centre: Vec2, radius: f32) -> Vec<Vec2> {
    if radius <= 0.0 || !radius.is_finite() {
        return Vec::new();
    }
    let n = arc_steps(radius, std::f32::consts::TAU).max(8);
    let r = balanced(radius);
    (0..n)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            Vec2::new(centre.x + r * a.cos(), centre.y + r * a.sin())
        })
        .collect()
}

fn dir(w: &[Knot]) -> Vec2 {
    match w {
        [a, b] => (b.at - a.at).normalized_or(Vec2::new(1.0, 0.0)),
        _ => Vec2::new(1.0, 0.0),
    }
}

/// The left-hand normal of a direction on a y-down page (pointing left of travel as seen).
fn left(d: Vec2) -> Vec2 {
    Vec2::new(d.y, -d.x)
}

/// The edge on the left of `pts` going forward.
fn side(pts: &[Knot], dirs: &[Vec2], join: LineJoin, out: &mut Vec<Vec2>) {
    let Some(first) = pts.first() else { return };
    let Some(&d0) = dirs.first() else { return };
    out.push(first.at + left(d0) * first.radius);
    for (i, k) in pts.iter().enumerate().skip(1) {
        let Some(&din) = dirs.get(i - 1) else { continue };
        let Some(&dout) = dirs.get(i) else {
            // the last point
            out.push(k.at + left(din) * k.radius);
            continue;
        };
        let a = k.at + left(din) * k.radius;
        let b = k.at + left(dout) * k.radius;
        // turning right (clockwise on the page) puts this side on the outside of the corner
        let turn = din.cross(dout);
        let outer = turn > 0.0;
        if a.distance(b) < SAME_POINT {
            out.push(a);
        } else if !outer {
            out.extend([a, k.at, b]);
        } else {
            out.push(a);
            corner(k, din, dout, join, out);
            out.push(b);
        }
    }
}

/// The outside of a corner at `k` from direction `din` to `dout`.
fn corner(k: &Knot, din: Vec2, dout: Vec2, join: LineJoin, out: &mut Vec<Vec2>) {
    match join {
        LineJoin::Bevel => {}
        LineJoin::Round => {
            let from = left(din).y.atan2(left(din).x);
            let to = left(dout).y.atan2(left(dout).x);
            // the outside goes round the short way, as the travel turns
            let mut sweep = to - from;
            while sweep <= 0.0 {
                sweep += std::f32::consts::TAU;
            }
            arc(k.at, k.radius, from, from + sweep.min(std::f32::consts::PI), out);
        }
        LineJoin::Miter => {
            let half = left(din) + left(dout);
            let cos = half.length() / 2.0;
            if cos > 1e-3 && 1.0 / cos <= MITER_LIMIT {
                let m = half.normalized_or(left(din)) * (k.radius / cos);
                out.push(k.at + m);
            }
        }
    }
}

/// The cap at the end `k` of a line going `d` there, from its left edge round to its right.
fn cap_at(k: Knot, d: Vec2, cap: LineCap, out: &mut Vec<Vec2>) {
    let l = left(d);
    match cap {
        LineCap::Butt => {}
        LineCap::Square => {
            out.push(k.at + l * k.radius + d * k.radius);
            out.push(k.at - l * k.radius + d * k.radius);
        }
        LineCap::Round => {
            let from = l.y.atan2(l.x);
            arc(k.at, k.radius, from, from + std::f32::consts::PI, out);
        }
    }
    out.push(k.at - l * k.radius);
}

/// The points strictly between angles `from` and `to` on a circle (either way round).
fn arc(c: Vec2, r: f32, from: f32, to: f32, out: &mut Vec<Vec2>) {
    let sweep = to - from;
    let n = arc_steps(r, sweep.abs());
    let r = balanced(r);
    for i in 1..n {
        let a = from + sweep * i as f32 / n as f32;
        out.push(Vec2::new(c.x + r * a.cos(), c.y + r * a.sin()));
    }
}

/// The radius an arc's points sit at so that its straight pieces stray as far inside the true
/// arc as their corners stand outside it.
fn balanced(r: f32) -> f32 {
    if r > ARC_TOLERANCE { r + ARC_TOLERANCE / 2.0 } else { r }
}

/// How many straight pieces an arc of `sweep` radians needs at radius `r`.
fn arc_steps(r: f32, sweep: f32) -> usize {
    if r <= ARC_TOLERANCE || !sweep.is_finite() {
        return 1;
    }
    let step = 2.0 * (1.0 - ARC_TOLERANCE / r).clamp(-1.0, 1.0).acos();
    ((sweep / step.max(1e-3)).ceil() as usize).clamp(1, 256)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::IRect;
    use crate::vector::scan::{FillRule, coverage};

    fn area(knots: &[Knot], cap: LineCap, join: LineJoin) -> f32 {
        let o = outline(knots, cap, join);
        coverage(&[o], FillRule::NonZero, IRect::new(-200, -200, 400, 400)).values.iter().sum()
    }

    #[test]
    fn a_straight_line_is_a_band_with_its_caps() {
        let line = [Knot::new(0.0, 0.0, 5.0), Knot::new(100.0, 0.0, 5.0)];
        let butt = area(&line, LineCap::Butt, LineJoin::Round);
        assert!((butt - 1000.0).abs() < 2.0, "{butt}");
        let round = area(&line, LineCap::Round, LineJoin::Round);
        assert!((round - (1000.0 + std::f32::consts::PI * 25.0)).abs() < 3.0, "{round}");
        let square = area(&line, LineCap::Square, LineJoin::Round);
        assert!((square - 1100.0).abs() < 2.0, "{square}");
    }

    #[test]
    fn corners_never_leave_holes_and_joins_differ_outside() {
        // a sharp V
        let v = [Knot::new(0.0, 0.0, 6.0), Knot::new(50.0, 80.0, 6.0), Knot::new(100.0, 0.0, 6.0)];
        for join in [LineJoin::Round, LineJoin::Bevel, LineJoin::Miter] {
            let o = outline(&v, LineCap::Round, join);
            let c = coverage(&[o], FillRule::NonZero, IRect::new(-50, -50, 200, 200));
            // just inside the corner, on the line itself
            assert!(c.at(50, 77) > 0.99, "{join:?}: {}", c.at(50, 77));
        }
        let round = area(&v, LineCap::Butt, LineJoin::Round);
        let bevel = area(&v, LineCap::Butt, LineJoin::Bevel);
        assert!(round > bevel);
        // the other way round turns the other way: the same area
        let mut w = v;
        w.reverse();
        assert!((area(&w, LineCap::Butt, LineJoin::Round) - round).abs() < 2.0);
    }

    #[test]
    fn widths_change_along_the_line_and_one_place_is_a_disc() {
        let taper = [Knot::new(0.0, 0.0, 1.0), Knot::new(100.0, 0.0, 9.0)];
        let a = area(&taper, LineCap::Butt, LineJoin::Round);
        assert!((a - 1000.0).abs() < 3.0, "{a}");
        let dot = area(&[Knot::new(10.0, 10.0, 4.0), Knot::new(10.0, 10.0, 4.0)], LineCap::Round, LineJoin::Round);
        assert!((dot - std::f32::consts::PI * 16.0).abs() < 1.0, "{dot}");
        assert!(
            outline(&[Knot::new(0.0, 0.0, 0.0), Knot::new(5.0, 0.0, 0.0)], LineCap::Round, LineJoin::Round).is_empty()
        );
        assert!(outline(&[], LineCap::Round, LineJoin::Round).is_empty());
    }
}
