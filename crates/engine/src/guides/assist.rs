//! Drawing Assist and the ruler's hold on strokes. A stroke that starts near the ruler keeps to it
//! (its band's nearer edge, or its outline) whatever Drawing Assist says. Otherwise, with Drawing
//! Assist on, a stroke keeps to the guide's line through its first point that runs nearest the way
//! it has gone (chosen again as it goes until it has gone far enough, then kept), or to the
//! ellipse or rectangle shaped as the guide's through its first point. Points go onto lines
//! square to them, onto shapes along the ray from their middle.

use super::shapes::{ellipse_through, onto_ellipse, onto_line, onto_rectangle, rectangle_through, turned};
use super::{GuideKind, Guides, RulerKind};
use crate::geom::Vec2;

/// How far a stroke goes (in the layer's pixels) before the line it keeps to is fixed.
pub const LOCK_LENGTH: f32 = 100.0;
/// How near the ruler a stroke must start to keep to it (interface units on the screen).
pub const RULER_REACH: f32 = 20.0;
/// The isometric grid's upright lines win while the way gone is this much steeper than wide.
pub const ISOMETRIC_STEEP: f32 = 1.5;

/// What a held stroke keeps to, canvas space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Constraint {
    /// The line through `through` along `along`.
    Line { through: Vec2, along: Vec2 },
    /// The ellipse round `centre` with half axes `half`, turned by `angle`.
    Ellipse { centre: Vec2, half: Vec2, angle: f32 },
    /// The rectangle's outline round `centre`, half sides `half`, turned by `angle`.
    Rectangle { centre: Vec2, half: Vec2, angle: f32 },
}

impl Constraint {
    /// `p` put on what the stroke keeps to (a point that can't be put stays).
    pub fn apply(&self, p: Vec2) -> Vec2 {
        let q = match *self {
            Constraint::Line { through, along } => onto_line(p, through, along),
            Constraint::Ellipse { centre, half, angle } => onto_ellipse(p, centre, half, angle),
            Constraint::Rectangle { centre, half, angle } => onto_rectangle(p, centre, half, angle),
        };
        if q.is_finite() { q } else { p }
    }
}

/// What a stroke starting at `first` keeps to of the ruler, if it is on and the stroke starts
/// within `reach` canvas pixels of it (inside the band counts).
pub fn ruler_constraint(g: &Guides, first: Vec2, reach: f32) -> Option<Constraint> {
    if !g.ruler_enabled {
        return None;
    }
    let (o, angle) = (g.ruler_origin, g.ruler_rotation);
    let half = g.ruler_shape_size * 0.5;
    let near = match g.ruler_kind {
        RulerKind::Line => {
            let n = turned(Vec2::new(0.0, 1.0), angle);
            let side = (first - o).dot(n);
            if side.abs() - g.ruler_line_width / 2.0 >= reach {
                return None;
            }
            let edge = o + n * (g.ruler_line_width / 2.0).copysign(if side == 0.0 { 1.0 } else { side });
            return Some(Constraint::Line { through: edge, along: turned(Vec2::new(1.0, 0.0), angle) });
        }
        RulerKind::Ellipse => onto_ellipse(first, o, half, angle).distance(first),
        RulerKind::Rectangle => {
            let l = turned(first - o, -angle);
            let (dx, dy) = (l.x.abs() - half.x.abs(), l.y.abs() - half.y.abs());
            if dx > 0.0 || dy > 0.0 { Vec2::new(dx.max(0.0), dy.max(0.0)).length() } else { -dx.max(dy) }
        }
    };
    (near < reach).then_some(match g.ruler_kind {
        RulerKind::Ellipse => Constraint::Ellipse { centre: o, half, angle },
        _ => Constraint::Rectangle { centre: o, half, angle },
    })
}

/// What a stroke from `first` that has reached `last` keeps to of the chosen guide (the caller
/// checks the guides are on with Drawing Assist); none for the symmetry guide, or for a line guide
/// before the stroke has moved.
pub fn guide_constraint(g: &Guides, first: Vec2, last: Vec2) -> Option<Constraint> {
    let s = g.selected();
    let (o, r) = (s.origin, s.rotation);
    let d = last - first;
    let line = |along: Vec2| Some(Constraint::Line { through: first, along });
    match g.kind {
        GuideKind::Symmetry => None,
        GuideKind::Ellipse => {
            Some(Constraint::Ellipse { centre: o, half: ellipse_through(first, o, s.shape_size * 0.5, r), angle: r })
        }
        GuideKind::Rectangle => Some(Constraint::Rectangle {
            centre: o,
            half: rectangle_through(first, o, s.shape_size * 0.5, r),
            angle: r,
        }),
        _ if d.length() < 1e-6 => None,
        GuideKind::Grid => {
            let l = turned(d, -r);
            line(turned(if l.y.abs() < l.x.abs() { Vec2::new(1.0, 0.0) } else { Vec2::new(0.0, 1.0) }, r))
        }
        GuideKind::Isometric => {
            let l = turned(d, -r);
            let (c, sn) = (30f32.to_radians().cos(), 30f32.to_radians().sin());
            let local = if l.y.abs() > ISOMETRIC_STEEP * l.x.abs() {
                Vec2::new(0.0, 1.0)
            } else if l.x * l.y > 0.0 {
                Vec2::new(c, sn)
            } else {
                Vec2::new(c, -sn)
            };
            line(turned(local, r))
        }
        GuideKind::Perspective => {
            let u = d.normalized_or(Vec2::ZERO);
            let points = [s.origin, s.origin2, s.origin3];
            let best = points
                .iter()
                .take(s.perspective.points())
                .map(|vp| (*vp, u.dot((first - *vp).normalized_or(Vec2::ZERO)).abs()))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            let best_score = best.map_or(0.0, |b| b.1);
            if u.y.abs() > u.x.abs() && u.y.abs() > best_score {
                line(Vec2::new(0.0, 1.0))
            } else if u.x.abs() > u.y.abs() && u.x.abs() > best_score {
                line(Vec2::new(1.0, 0.0))
            } else {
                let vp = best.map_or(o, |b| b.0);
                line((first - vp).normalized_or(Vec2::new(1.0, 0.0)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guides::PerspectiveMode;

    fn guides(kind: GuideKind) -> Guides {
        let mut g = Guides::new((1000, 500));
        g.enabled = true;
        g.kind = kind;
        g
    }

    fn along(c: Option<Constraint>) -> Vec2 {
        match c {
            Some(Constraint::Line { along, .. }) => along,
            other => panic!("{other:?}"),
        }
    }

    fn same_way(a: Vec2, b: Vec2) -> bool {
        (a.normalized_or(Vec2::ZERO).dot(b.normalized_or(Vec2::ZERO)).abs() - 1.0).abs() < 1e-4
    }

    #[test]
    fn the_grid_holds_strokes_across_or_up_through_their_first_point() {
        let g = guides(GuideKind::Grid);
        let first = Vec2::new(33.0, 47.0);
        let c = guide_constraint(&g, first, Vec2::new(80.0, 60.0));
        assert!(same_way(along(c), Vec2::new(1.0, 0.0)));
        assert_eq!(c.map(|c| c.apply(Vec2::new(120.0, 90.0))), Some(Vec2::new(120.0, 47.0)));
        assert!(same_way(along(guide_constraint(&g, first, Vec2::new(40.0, 10.0))), Vec2::new(0.0, 1.0)));
        // turned an eighth: its own axes
        let mut t = g.clone();
        t.selected_mut().rotation = std::f32::consts::FRAC_PI_4;
        assert!(same_way(along(guide_constraint(&t, first, first + Vec2::new(10.0, 9.0))), Vec2::new(1.0, 1.0)));
        assert_eq!(guide_constraint(&g, first, first), None);
    }

    #[test]
    fn the_isometric_grid_holds_strokes_upright_or_on_its_slopes() {
        let g = guides(GuideKind::Isometric);
        let f = Vec2::ZERO;
        assert!(same_way(along(guide_constraint(&g, f, Vec2::new(10.0, 16.0))), Vec2::new(0.0, 1.0)));
        assert!(same_way(along(guide_constraint(&g, f, Vec2::new(10.0, 14.0))), Vec2::new(0.866, 0.5)));
        assert!(same_way(along(guide_constraint(&g, f, Vec2::new(-10.0, 4.0))), Vec2::new(0.866, -0.5)));
    }

    #[test]
    fn perspective_holds_strokes_level_upright_or_toward_a_vanishing_point() {
        let mut g = guides(GuideKind::Perspective);
        // vanishing points at (200, 250) and (800, 250)
        let first = Vec2::new(400.0, 400.0);
        // heading toward the left point
        let c = guide_constraint(&g, first, first + Vec2::new(-40.0, -30.0));
        assert!(same_way(along(c), first - Vec2::new(200.0, 250.0)));
        assert!(same_way(along(guide_constraint(&g, first, first + Vec2::new(40.0, 1.0))), Vec2::new(1.0, 0.0)));
        assert!(same_way(along(guide_constraint(&g, first, first + Vec2::new(1.0, -40.0))), Vec2::new(0.0, 1.0)));
        // one point: only the first counts
        g.selected_mut().perspective = PerspectiveMode::OnePoint;
        let c = guide_constraint(&g, first, first + Vec2::new(-40.0, -31.0));
        assert!(same_way(along(c), first - Vec2::new(200.0, 250.0)), "{c:?}");
    }

    #[test]
    fn shapes_hold_strokes_to_their_like_through_the_first_point() {
        let g = guides(GuideKind::Ellipse);
        // a circle 150 across round (500, 250): through (500, 150) it is 100 round
        let c = guide_constraint(&g, Vec2::new(500.0, 150.0), Vec2::new(510.0, 150.0)).unwrap();
        assert!(c.apply(Vec2::new(700.0, 250.0)).distance(Vec2::new(600.0, 250.0)) < 1e-3);
        let g = guides(GuideKind::Rectangle);
        let c = guide_constraint(&g, Vec2::new(500.0, 150.0), Vec2::new(510.0, 150.0)).unwrap();
        assert_eq!(c.apply(Vec2::new(520.0, 200.0)), Vec2::new(540.0, 150.0));
        assert_eq!(guide_constraint(&guides(GuideKind::Symmetry), Vec2::ZERO, Vec2::new(5.0, 5.0)), None);
    }

    #[test]
    fn a_stroke_starting_near_the_ruler_keeps_to_its_nearer_edge_or_outline() {
        let mut g = Guides::new((1000, 500));
        assert_eq!(ruler_constraint(&g, Vec2::ZERO, 10.0), None);
        g.ruler_enabled = true;
        g.ruler_origin = Vec2::new(500.0, 250.0);
        // the band is 100 wide: its edges at y 200 and 300
        let c = ruler_constraint(&g, Vec2::new(10.0, 309.0), 10.0).unwrap();
        assert_eq!(c.apply(Vec2::new(70.0, 330.0)), Vec2::new(70.0, 300.0));
        let c = ruler_constraint(&g, Vec2::new(10.0, 240.0), 10.0).unwrap();
        assert_eq!(c.apply(Vec2::new(70.0, 330.0)), Vec2::new(70.0, 200.0));
        assert_eq!(ruler_constraint(&g, Vec2::new(10.0, 311.0), 10.0), None);
        // an ellipse ruler 100 across: near its outline only
        g.ruler_kind = RulerKind::Ellipse;
        assert!(ruler_constraint(&g, Vec2::new(500.0, 195.0), 10.0).is_some());
        assert!(ruler_constraint(&g, Vec2::new(500.0, 250.0), 10.0).is_none());
        g.ruler_kind = RulerKind::Rectangle;
        assert!(ruler_constraint(&g, Vec2::new(545.0, 250.0), 10.0).is_some());
        assert!(ruler_constraint(&g, Vec2::new(520.0, 250.0), 10.0).is_none());
    }
}
