//! Lines cut to a rectangle: the guides are drawn over the whole view, so each of their lines is
//! the part of an endless line (or a ray) that crosses the screen.

use crate::geom::Vec2;

/// The most lines one family draws (a grid zoomed far out shows no more than this).
pub const MOST_LINES: usize = 1000;

/// An axis-aligned rectangle, `min` its top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

impl Rect {
    pub fn new(min: Vec2, max: Vec2) -> Rect {
        Rect { min, max }
    }

    pub fn corners(self) -> [Vec2; 4] {
        [self.min, Vec2::new(self.max.x, self.min.y), self.max, Vec2::new(self.min.x, self.max.y)]
    }
}

/// The part of the line through `p` along `d` for parameters `t` in `lo..hi` that lies in `r`
/// (Liang–Barsky); none when it misses.
pub fn clip(p: Vec2, d: Vec2, (lo, hi): (f32, f32), r: Rect) -> Option<(Vec2, Vec2)> {
    let (mut t0, mut t1) = (lo, hi);
    for (q, dq, min, max) in [(p.x, d.x, r.min.x, r.max.x), (p.y, d.y, r.min.y, r.max.y)] {
        if dq.abs() < 1e-12 {
            if q < min || q > max {
                return None;
            }
            continue;
        }
        let (a, b) = ((min - q) / dq, (max - q) / dq);
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        t0 = t0.max(a);
        t1 = t1.min(b);
        if t0 > t1 {
            return None;
        }
    }
    (t0.is_finite() && t1.is_finite()).then(|| (p + d * t0, p + d * t1))
}

/// The whole line through `p` along `d`, cut to `r`.
pub fn line(p: Vec2, d: Vec2, r: Rect) -> Option<(Vec2, Vec2)> {
    clip(p, d, (f32::NEG_INFINITY, f32::INFINITY), r)
}

/// The ray from `p` along `d`, cut to `r`.
pub fn ray(p: Vec2, d: Vec2, r: Rect) -> Option<(Vec2, Vec2)> {
    clip(p, d, (0.0, f32::INFINITY), r)
}

/// Every line along `d` through `origin + n·k·spacing` (k whole, `n` the normal to `d`) that
/// crosses `r`, at most [`MOST_LINES`] (none when they would be closer than `least` apart).
pub fn parallel(origin: Vec2, d: Vec2, spacing: f32, least: f32, r: Rect) -> Vec<(Vec2, Vec2)> {
    let d = d.normalized_or(Vec2::new(1.0, 0.0));
    let n = Vec2::new(-d.y, d.x);
    if !(spacing.is_finite() && spacing > least.max(1e-6)) || !origin.is_finite() {
        return Vec::new();
    }
    // the corners' distances along the normal bound the lines that can cross
    let along: Vec<f32> = r.corners().iter().map(|c| (*c - origin).dot(n) / spacing).collect();
    let lo = along.iter().copied().fold(f32::INFINITY, f32::min).floor();
    let hi = along.iter().copied().fold(f32::NEG_INFINITY, f32::max).ceil();
    if !(lo.is_finite() && hi.is_finite()) || hi - lo > MOST_LINES as f32 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut k = lo;
    while k <= hi {
        if let Some(s) = line(origin + n * (k * spacing), d, r) {
            out.push(s);
        }
        k += 1.0;
    }
    out
}

/// The part of the convex polygon `poly` between the lines through `a` and through `b` square to
/// `b - a` (a band across it); empty when they meet.
pub fn strip(poly: &[Vec2], a: Vec2, b: Vec2) -> Vec<Vec2> {
    let n = b - a;
    if n.length() < 1e-9 {
        return Vec::new();
    }
    let keep = |poly: Vec<Vec2>, f: &dyn Fn(Vec2) -> f32| -> Vec<Vec2> {
        let mut out = Vec::new();
        for (i, &p) in poly.iter().enumerate() {
            let q = poly.get((i + 1) % poly.len()).copied().unwrap_or(p);
            let (fp, fq) = (f(p), f(q));
            if fp >= 0.0 {
                out.push(p);
            }
            if (fp >= 0.0) != (fq >= 0.0) {
                out.push(p + (q - p) * (fp / (fp - fq)));
            }
        }
        out
    };
    let inside_a = keep(poly.to_vec(), &|p| (p - a).dot(n));
    if inside_a.is_empty() {
        return inside_a;
    }
    keep(inside_a, &|p| (b - p).dot(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Rect {
        Rect::new(Vec2::ZERO, Vec2::new(100.0, 50.0))
    }

    #[test]
    fn lines_are_cut_to_the_rectangle() {
        let (a, b) = line(Vec2::new(10.0, 10.0), Vec2::new(1.0, 0.0), screen()).unwrap();
        assert_eq!((a, b), (Vec2::new(0.0, 10.0), Vec2::new(100.0, 10.0)));
        let (a, b) = line(Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0), screen()).unwrap();
        assert_eq!((a, b), (Vec2::ZERO, Vec2::new(50.0, 50.0)));
        assert!(line(Vec2::new(0.0, 60.0), Vec2::new(1.0, 0.0), screen()).is_none());
        // a ray only goes one way
        let (a, b) = ray(Vec2::new(50.0, 25.0), Vec2::new(-1.0, 0.0), screen()).unwrap();
        assert_eq!((a, b), (Vec2::new(50.0, 25.0), Vec2::new(0.0, 25.0)));
        assert!(ray(Vec2::new(150.0, 25.0), Vec2::new(1.0, 0.0), screen()).is_none());
    }

    #[test]
    fn a_band_cuts_the_rectangle_between_its_edges() {
        let band = strip(&screen().corners(), Vec2::new(0.0, 10.0), Vec2::new(0.0, 30.0));
        assert_eq!(band, [Vec2::new(100.0, 10.0), Vec2::new(100.0, 30.0), Vec2::new(0.0, 30.0), Vec2::new(0.0, 10.0)]);
        assert!(strip(&screen().corners(), Vec2::new(0.0, 60.0), Vec2::new(0.0, 80.0)).is_empty());
        assert!(strip(&screen().corners(), Vec2::new(5.0, 5.0), Vec2::new(5.0, 5.0)).is_empty());
    }

    #[test]
    fn a_family_of_lines_covers_the_rectangle_and_no_more() {
        // upright lines every 15 from x 5: 5, 20, …, 95
        let ls = parallel(Vec2::new(5.0, 0.0), Vec2::new(0.0, 1.0), 15.0, 1.0, screen());
        let xs: Vec<f32> = ls.iter().map(|l| l.0.x).collect();
        assert_eq!(xs, [95.0, 80.0, 65.0, 50.0, 35.0, 20.0, 5.0]);
        assert!(ls.iter().all(|l| l.0.y == 0.0 && l.1.y == 50.0 || l.0.y == 50.0 && l.1.y == 0.0));
        // too close together, or too many: none
        assert!(parallel(Vec2::ZERO, Vec2::new(0.0, 1.0), 0.5, 1.0, screen()).is_empty());
        let far = Rect::new(Vec2::ZERO, Vec2::new(1.0e6, 1.0));
        assert!(parallel(Vec2::ZERO, Vec2::new(0.0, 1.0), 2.0, 1.0, far).is_empty());
        assert!(parallel(Vec2::new(f32::NAN, 0.0), Vec2::new(0.0, 1.0), 10.0, 1.0, screen()).is_empty());
    }
}
