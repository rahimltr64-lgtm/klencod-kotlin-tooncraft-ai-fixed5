//! Paths of cubic curves: points, each with the handles that bend the curve into and out of it,
//! and how they turn into straight pieces for filling and cutting.

use crate::geom::{Affine, Vec2};

/// How far the straight pieces of a flattened curve may stray from it, canvas pixels.
pub const FLATNESS: f32 = 0.1;
/// The most pieces one curve is cut into.
const MOST_PIECES: usize = 512;

/// A point of a path, with the handles (absolute positions) of the curves meeting there, if they
/// bend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathPoint {
    pub at: Vec2,
    pub inward: Option<Vec2>,
    pub outward: Option<Vec2>,
}

impl PathPoint {
    pub const fn corner(x: f32, y: f32) -> PathPoint {
        PathPoint { at: Vec2::new(x, y), inward: None, outward: None }
    }

    pub fn mapped(self, m: Affine) -> PathPoint {
        PathPoint {
            at: m.apply(self.at),
            inward: self.inward.map(|p| m.apply(p)),
            outward: self.outward.map(|p| m.apply(p)),
        }
    }
}

/// One run of points; closed back to its first point or open.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Subpath {
    pub points: Vec<PathPoint>,
    pub closed: bool,
}

impl Subpath {
    /// A closed run of straight pieces through `pts`.
    pub fn polygon(pts: &[Vec2]) -> Subpath {
        Subpath { points: pts.iter().map(|p| PathPoint::corner(p.x, p.y)).collect(), closed: true }
    }

    pub fn mapped(&self, m: Affine) -> Subpath {
        Subpath { points: self.points.iter().map(|p| p.mapped(m)).collect(), closed: self.closed }
    }

    /// The run as straight pieces within `tolerance` of its curves (a closed run's last piece back
    /// to its start left implied).
    pub fn flatten(&self, tolerance: f32) -> Vec<Vec2> {
        let mut out = Vec::with_capacity(self.points.len() * 2);
        let Some(first) = self.points.first() else { return out };
        out.push(first.at);
        let n = self.points.len();
        let pieces = if self.closed { n } else { n.saturating_sub(1) };
        for i in 0..pieces {
            let (Some(a), Some(b)) = (self.points.get(i), self.points.get((i + 1) % n)) else { continue };
            curve_points(a, b, tolerance, &mut out);
        }
        if self.closed && out.len() > 1 && out.first() == out.last() {
            out.pop();
        }
        out
    }
}

/// The points after `a` up to and including `b` along the curve between them.
fn curve_points(a: &PathPoint, b: &PathPoint, tolerance: f32, out: &mut Vec<Vec2>) {
    let (p0, p3) = (a.at, b.at);
    let (p1, p2) = (a.outward.unwrap_or(p0), b.inward.unwrap_or(p3));
    if a.outward.is_none() && b.inward.is_none() {
        out.push(p3);
        return;
    }
    // how many pieces keep the curve within the tolerance (from its second differences)
    let d1 = p0 - p1 * 2.0 + p2;
    let d2 = p1 - p2 * 2.0 + p3;
    let dd = d1.length().max(d2.length());
    let n = ((0.75 * dd / tolerance.max(1e-3)).sqrt().ceil() as usize).clamp(1, MOST_PIECES);
    for i in 1..=n {
        let t = i as f32 / n as f32;
        out.push(cubic(p0, p1, p2, p3, t));
    }
}

/// The point at `t` on the cubic from `p0` to `p3` bent by `p1` and `p2`.
pub fn cubic(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f32) -> Vec2 {
    let u = 1.0 - t;
    p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t)
}

/// A path's runs flattened, the open ones closed (as filling takes them).
pub fn flatten_all(subpaths: &[Subpath], tolerance: f32) -> Vec<Vec<Vec2>> {
    subpaths.iter().map(|s| s.flatten(tolerance)).filter(|p| p.len() >= 3).collect()
}

/// The signed area of a closed run of points (positive when it turns clockwise on a y-down page).
pub fn signed_area(pts: &[Vec2]) -> f32 {
    let n = pts.len();
    (0..n).filter_map(|i| Some(pts.get(i)?.cross(*pts.get((i + 1) % n)?))).sum::<f32>() / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_runs_keep_their_points() {
        let s = Subpath::polygon(&[Vec2::new(0.0, 0.0), Vec2::new(4.0, 0.0), Vec2::new(4.0, 3.0)]);
        assert_eq!(s.flatten(FLATNESS), vec![Vec2::new(0.0, 0.0), Vec2::new(4.0, 0.0), Vec2::new(4.0, 3.0)]);
        assert!((signed_area(&s.flatten(FLATNESS)) - 6.0).abs() < 1e-5);
    }

    #[test]
    fn curves_are_cut_finely_enough() {
        // a quarter circle from (100, 0) to (0, 100), handles at the usual 0.5523
        let k = 0.552_284_8 * 100.0;
        let s = Subpath {
            points: vec![
                PathPoint { at: Vec2::new(100.0, 0.0), inward: None, outward: Some(Vec2::new(100.0, k)) },
                PathPoint { at: Vec2::new(0.0, 100.0), inward: Some(Vec2::new(k, 100.0)), outward: None },
            ],
            closed: false,
        };
        let pts = s.flatten(FLATNESS);
        assert!(pts.len() > 8);
        // every piece's middle stays near the circle
        for w in pts.windows(2) {
            let m = (w[0] + w[1]) * 0.5;
            assert!((m.length() - 100.0).abs() < 0.2, "{}", m.length());
        }
        assert_eq!(pts.last().copied(), Some(Vec2::new(0.0, 100.0)));
    }

    #[test]
    fn mapping_moves_points_and_handles() {
        let p = PathPoint { at: Vec2::new(1.0, 1.0), inward: Some(Vec2::new(0.0, 1.0)), outward: None };
        let m = p.mapped(Affine::translate(Vec2::new(10.0, 0.0)));
        assert_eq!(m.at, Vec2::new(11.0, 1.0));
        assert_eq!(m.inward, Some(Vec2::new(10.0, 1.0)));
    }
}
