//! The shapes Add Shape and the path tool's shape modes put in: nine fixed paths in a 100 × 100
//! box, each one closed run of points starting at its top (the rectangle's top left) and going
//! clockwise on the screen. The rounded rectangle is the rectangle's corners rounded by a radius
//! on each point, not curves.

use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

use super::path::{PathPoint, Subpath};
use crate::geom::Vec2;

/// The side of the box every preset is drawn in.
pub const BOX: f32 = 100.0;
/// The rounded rectangle's corner radius in the box.
pub const ROUNDED_RADIUS: f32 = 15.0;
/// The star's inner points' distance from the middle (its tips are half the box away).
pub const STAR_INNER: f32 = 25.0;

/// The ellipse's four points (just outside half the box) and its handles' reach and tilt.
const ELLIPSE_REACH: f32 = 50.00276;
const ELLIPSE_HANDLE: f32 = 27.671342;
const ELLIPSE_TILT: f32 = 0.063209;

/// A point or offset, across and down.
type Pair = (f32, f32);

/// The heart's points, each with its handles (offsets from it): the notch at the top, the right
/// lobe's top, the right side, the tip at the bottom, the left side and the left lobe's top.
const HEART: [(Pair, Pair, Pair); 6] = [
    ((50.0, 13.74), (-4.88, -7.68), (4.88, -7.68)),
    ((72.73, 1.0), (-9.49, 0.0), (14.83, 0.0)),
    ((100.0, 28.78), (0.0, -15.41), (0.0, 20.0)),
    ((50.0, 99.0), (0.0, 0.0), (0.0, 0.0)),
    ((0.0, 28.78), (0.0, 20.0), (0.0, -15.41)),
    ((27.27, 1.0), (-14.83, 0.0), (9.49, 0.0)),
];

/// A preset shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Preset {
    Rectangle,
    Ellipse,
    RoundedRect,
    Triangle,
    Diamond,
    Pentagon,
    Hexagon,
    Star,
    Heart,
}

/// A point with handles given as offsets from it (none where the offset is nothing).
fn point(at: Vec2, inward: Vec2, outward: Vec2) -> PathPoint {
    let handle = |d: Vec2| (d != Vec2::ZERO).then_some(at + d);
    PathPoint { at, inward: handle(inward), outward: handle(outward) }
}

/// `n` points round the box's middle, half the box away (`inner` for every other point when
/// given), the first straight up.
fn round_points(n: usize, inner: Option<f32>) -> Vec<Vec2> {
    let half = BOX / 2.0;
    (0..n)
        .map(|k| {
            let (angle, r) = match inner {
                Some(inner) => {
                    let tip = (k / 2) as f32 * TAU / (n / 2) as f32 - PI / 2.0;
                    if k % 2 == 1 { (tip + PI / (n / 2) as f32, inner) } else { (tip, half) }
                }
                None => (k as f32 * TAU / n as f32 - PI / 2.0, half),
            };
            Vec2::new(half + r * angle.cos(), half + r * angle.sin())
        })
        .collect()
}

impl Preset {
    /// In the order Add Shape lists them (two to a row).
    pub const ALL: [Preset; 9] = [
        Preset::Rectangle,
        Preset::Ellipse,
        Preset::RoundedRect,
        Preset::Triangle,
        Preset::Diamond,
        Preset::Pentagon,
        Preset::Hexagon,
        Preset::Star,
        Preset::Heart,
    ];

    /// Its run of points in the box, and the corner radius of each point that has one (keyed by
    /// run and point).
    pub fn path(self) -> (Subpath, BTreeMap<(usize, usize), f32>) {
        let corners = |pts: &[Vec2]| Subpath::polygon(pts);
        let square = [Vec2::new(0.0, 0.0), Vec2::new(BOX, 0.0), Vec2::new(BOX, BOX), Vec2::new(0.0, BOX)];
        let mut radii = BTreeMap::new();
        let sub = match self {
            Preset::Rectangle => corners(&square),
            Preset::RoundedRect => {
                for p in 0..square.len() {
                    radii.insert((0, p), ROUNDED_RADIUS);
                }
                corners(&square)
            }
            Preset::Ellipse => {
                let (half, r, h, t) = (BOX / 2.0, ELLIPSE_REACH, ELLIPSE_HANDLE, ELLIPSE_TILT);
                let points = vec![
                    point(Vec2::new(half, half - r), Vec2::new(-h, t), Vec2::new(h, t)),
                    point(Vec2::new(half + r, half), Vec2::new(t, -h), Vec2::new(t, h)),
                    point(Vec2::new(half, half + r), Vec2::new(h, t), Vec2::new(-h, t)),
                    point(Vec2::new(half - r, half), Vec2::new(t, h), Vec2::new(t, -h)),
                ];
                Subpath { points, closed: true }
            }
            Preset::Triangle => {
                // equilateral, a side the box wide, its middle on the box's
                let half = BOX / 2.0;
                let height = BOX * 3f32.sqrt() / 2.0;
                let top = half - height * 2.0 / 3.0;
                let base = half + height / 3.0;
                corners(&[Vec2::new(half, top), Vec2::new(BOX, base), Vec2::new(0.0, base)])
            }
            Preset::Diamond => corners(&[
                Vec2::new(BOX / 2.0, 0.0),
                Vec2::new(BOX, BOX / 2.0),
                Vec2::new(BOX / 2.0, BOX),
                Vec2::new(0.0, BOX / 2.0),
            ]),
            Preset::Pentagon => corners(&round_points(5, None)),
            Preset::Hexagon => corners(&round_points(6, None)),
            Preset::Star => corners(&round_points(10, Some(STAR_INNER))),
            Preset::Heart => {
                let v = |(x, y): (f32, f32)| Vec2::new(x, y);
                let points = HEART.iter().map(|&(at, i, o)| point(v(at), v(i), v(o))).collect();
                Subpath { points, closed: true }
            }
        };
        (sub, radii)
    }

    /// Its path scaled by `k` (across and down) from the box's top left.
    pub fn scaled(self, k: Vec2) -> (Subpath, BTreeMap<(usize, usize), f32>) {
        let (sub, radii) = self.path();
        scaled(&sub, &radii, k)
    }
}

/// Run `sub` and its corner radii scaled by `k` (across and down) from the origin: its points and
/// handles; each radius by how long a radius at 45° comes out.
pub fn scaled(
    sub: &Subpath,
    radii: &BTreeMap<(usize, usize), f32>,
    k: Vec2,
) -> (Subpath, BTreeMap<(usize, usize), f32>) {
    let s = |p: Vec2| Vec2::new(p.x * k.x, p.y * k.y);
    let points = sub
        .points
        .iter()
        .map(|p| PathPoint { at: s(p.at), inward: p.inward.map(s), outward: p.outward.map(s) })
        .collect();
    let stretch = ((k.x * k.x + k.y * k.y) / 2.0).sqrt();
    let radii = radii.iter().map(|(at, r)| (*at, r * stretch)).collect();
    (Subpath { points, closed: sub.closed }, radii)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec2, x: f32, y: f32) -> bool {
        (a.x - x).abs() < 1e-3 && (a.y - y).abs() < 1e-3
    }

    fn at(p: Preset, i: usize) -> Vec2 {
        p.path().0.points[i].at
    }

    /// Twice the area the run's points enclose, positive when they go clockwise on the screen
    /// (y down).
    fn turning(p: Preset) -> f32 {
        let pts: Vec<Vec2> = p.path().0.points.iter().map(|q| q.at).collect();
        (0..pts.len())
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                a.x * b.y - b.x * a.y
            })
            .sum()
    }

    #[test]
    fn every_preset_is_one_closed_run_from_its_top_going_clockwise() {
        for p in Preset::ALL {
            let (sub, _) = p.path();
            assert!(sub.closed, "{p:?}");
            assert!(turning(p) > 0.0, "{p:?} runs anticlockwise");
            let top = sub.points.iter().map(|q| q.at.y).fold(f32::INFINITY, f32::min);
            // the first point is the topmost (the heart's lobes rise above its notch, which comes first)
            if p != Preset::Heart {
                assert!((sub.points[0].at.y - top).abs() < 1e-3, "{p:?}");
            }
        }
        let counts: Vec<usize> = Preset::ALL.iter().map(|p| p.path().0.points.len()).collect();
        assert_eq!(counts, [4, 4, 4, 3, 4, 5, 6, 10, 6]);
    }

    #[test]
    fn the_numbers_of_each_shape() {
        assert!(near(at(Preset::Rectangle, 0), 0.0, 0.0) && near(at(Preset::Rectangle, 2), 100.0, 100.0));
        let (_, radii) = Preset::RoundedRect.path();
        assert_eq!(radii.len(), 4);
        assert!(radii.values().all(|r| *r == 15.0));
        assert!(near(at(Preset::Triangle, 0), 50.0, -7.735_027));
        assert!(near(at(Preset::Triangle, 1), 100.0, 78.867_51));
        assert!(near(at(Preset::Pentagon, 1), 97.552_83, 34.549_15));
        assert!(near(at(Preset::Hexagon, 1), 93.301_27, 25.0));
        assert!(near(at(Preset::Star, 1), 64.694_66, 29.774_75));
        assert!(near(at(Preset::Star, 5), 50.0, 75.0));
        let e = Preset::Ellipse.path().0;
        assert!(near(e.points[0].at, 50.0, -0.00276));
        assert!(near(e.points[0].outward.unwrap(), 77.671_34, 0.060_449));
        let h = Preset::Heart.path().0;
        assert_eq!(h.points[3].inward, None);
        assert!(near(h.points[1].outward.unwrap(), 87.56, 1.0));
    }

    #[test]
    fn scaling_stretches_points_handles_and_radii() {
        let (sub, radii) = Preset::RoundedRect.scaled(Vec2::new(2.0, 1.0));
        assert!(near(sub.points[2].at, 200.0, 100.0));
        // a 45° radius of 15 comes out 15 × √((4 + 1) / 2)
        assert!((radii[&(0, 0)] - 15.0 * 2.5f32.sqrt()).abs() < 1e-4);
        let (e, _) = Preset::Ellipse.scaled(Vec2::new(-1.0, 0.5));
        assert!(near(e.points[1].at, -100.002_76, 25.0));
        assert!(near(e.points[1].outward.unwrap(), -100.065_97, 38.835_67));
    }
}
