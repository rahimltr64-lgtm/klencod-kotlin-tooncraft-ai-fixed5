//! The symmetry guide's copies: a stroke drawn once shows again mirrored across its axes (or, with
//! Rotational Symmetry, turned round its middle). Mirror has one axis, Quadrant two, Octagon four,
//! all through the guide's origin, the first at its rotation and the others evenly between.

use std::f32::consts::PI;

use super::GuideSettings;
use crate::geom::{Affine, Vec2};

/// The maps from the stroke drawn to each copy, canvas space, the stroke itself (the identity)
/// first: the axes' reflections and the turns between them (a whole dihedral group), or with
/// Rotational Symmetry the turns by a share of a whole turn for each copy.
pub fn transforms(s: &GuideSettings) -> Vec<Affine> {
    let axes = s.symmetry.axes();
    let copies = 2 * axes;
    let o = s.origin;
    let about = |m: Affine| Affine::translate(Vec2::ZERO - o).then(m).then(Affine::translate(o));
    let mut out = Vec::with_capacity(copies);
    // the turns: by a whole turn over the copies (rotational), else by twice the axes' spacing
    let step = if s.rotational { 2.0 * PI / copies as f32 } else { PI / axes as f32 * 2.0 };
    let turns = if s.rotational { copies } else { axes };
    for k in 0..turns {
        out.push(about(Affine::rotate(step * k as f32)));
    }
    if !s.rotational {
        for k in 0..axes {
            out.push(about(reflection(s.rotation + PI * k as f32 / axes as f32)));
        }
    }
    out
}

/// The reflection across the line through the origin at `angle`.
pub fn reflection(angle: f32) -> Affine {
    let (s, c) = (2.0 * angle).sin_cos();
    Affine { a: c, b: s, c: s, d: -c, e: 0.0, f: 0.0 }
}

/// The axes' directions (unit, canvas space), the first at the guide's rotation.
pub fn axes(s: &GuideSettings) -> Vec<Vec2> {
    let n = s.symmetry.axes();
    (0..n)
        .map(|k| {
            let a = s.rotation + PI * k as f32 / n as f32;
            Vec2::new(a.cos(), a.sin())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guides::{GuideKind, SymmetryMode};

    fn near(a: Vec2, b: Vec2) -> bool {
        a.distance(b) < 1e-3
    }

    fn settings(mode: SymmetryMode, rotational: bool) -> GuideSettings {
        let mut s = GuideSettings::new(GuideKind::Symmetry, (200, 100));
        s.symmetry = mode;
        s.rotational = rotational;
        s
    }

    #[test]
    fn mirror_reflects_across_the_upright_axis_through_the_middle() {
        let t = transforms(&settings(SymmetryMode::Mirror, false));
        assert_eq!(t.len(), 2);
        assert!(near(t[0].apply(Vec2::new(30.0, 20.0)), Vec2::new(30.0, 20.0)));
        assert!(near(t[1].apply(Vec2::new(30.0, 20.0)), Vec2::new(170.0, 20.0)));
        // the axis is at a quarter turn: upright
        assert!(near(axes(&settings(SymmetryMode::Mirror, false))[0], Vec2::new(0.0, 1.0)));
    }

    #[test]
    fn quadrant_and_octagon_make_every_copy_of_their_groups() {
        let p = Vec2::new(130.0, 60.0);
        let q: Vec<Vec2> = transforms(&settings(SymmetryMode::Quadrant, false)).iter().map(|m| m.apply(p)).collect();
        assert_eq!(q.len(), 4);
        for want in [Vec2::new(130.0, 60.0), Vec2::new(70.0, 40.0), Vec2::new(70.0, 60.0), Vec2::new(130.0, 40.0)] {
            assert!(q.iter().any(|&x| near(x, want)), "{want:?} in {q:?}");
        }
        let o: Vec<Vec2> = transforms(&settings(SymmetryMode::Octagon, false)).iter().map(|m| m.apply(p)).collect();
        assert_eq!(o.len(), 8);
        // all the same distance from the middle, none twice
        for x in &o {
            assert!((x.distance(Vec2::new(100.0, 50.0)) - p.distance(Vec2::new(100.0, 50.0))).abs() < 1e-3);
        }
        for (i, a) in o.iter().enumerate() {
            assert!(o.iter().skip(i + 1).all(|b| !near(*a, *b)));
        }
    }

    #[test]
    fn rotational_symmetry_turns_instead_of_mirroring() {
        let t = transforms(&settings(SymmetryMode::Mirror, true));
        assert_eq!(t.len(), 2);
        assert!(near(t[1].apply(Vec2::new(130.0, 60.0)), Vec2::new(70.0, 40.0)));
        let t = transforms(&settings(SymmetryMode::Quadrant, true));
        assert_eq!(t.len(), 4);
        assert!(t.iter().all(|m| m.determinant() > 0.0));
    }
}
