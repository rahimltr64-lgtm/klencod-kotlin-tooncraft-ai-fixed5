//! Joining and cutting outlines: the union of shapes (overlaps merged), one taken out of another,
//! and whether two overlap. Each result is a list of pieces, each piece an outer edge followed by
//! its holes.

use i_overlay::core::fill_rule::FillRule as Rule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::overlay::FloatOverlay;

use crate::geom::Vec2;
use crate::vector::scan::FillRule;

/// Pieces: each an outer edge, then its holes.
pub type Pieces = Vec<Vec<Vec<Vec2>>>;

fn points(outlines: &[Vec<Vec2>]) -> Vec<Vec<[f32; 2]>> {
    outlines
        .iter()
        .map(|o| o.iter().filter(|p| p.is_finite()).map(|p| [p.x, p.y]).collect::<Vec<_>>())
        .filter(|o| o.len() >= 3)
        .collect()
}

fn back(shapes: Vec<Vec<Vec<[f32; 2]>>>) -> Pieces {
    shapes
        .into_iter()
        .map(|piece| piece.into_iter().map(|c| c.into_iter().map(|[x, y]| Vec2::new(x, y)).collect()).collect())
        .collect()
}

fn rule(r: FillRule) -> Rule {
    match r {
        FillRule::NonZero => Rule::NonZero,
        FillRule::EvenOdd => Rule::EvenOdd,
    }
}

/// The outlines as clean pieces (overlaps and loops of the same outline merged).
pub fn union(outlines: &[Vec<Vec2>], fill: FillRule) -> Pieces {
    let subj = points(outlines);
    if subj.is_empty() {
        return Vec::new();
    }
    back(FloatOverlay::with_subj(&subj).overlay(OverlayRule::Subject, rule(fill)))
}

/// `subject` with `cut` taken out of it.
pub fn difference(subject: &[Vec<Vec2>], subject_fill: FillRule, cut: &[Vec<Vec2>]) -> Pieces {
    let subj = points(subject);
    if subj.is_empty() {
        return Vec::new();
    }
    let clip = points(cut);
    if clip.is_empty() {
        return union(subject, subject_fill);
    }
    // the subject made clean by its own rule first, so the cut can go by non-zero
    let clean: Vec<Vec<[f32; 2]>> = FloatOverlay::with_subj(&subj)
        .overlay(OverlayRule::Subject, rule(subject_fill))
        .into_iter()
        .flatten()
        .collect();
    back(FloatOverlay::with_subj_and_clip(&clean, &clip).overlay(OverlayRule::Difference, Rule::NonZero))
}

/// Where `a` and `b` overlap.
pub fn intersection(a: &[Vec<Vec2>], b: &[Vec<Vec2>]) -> Pieces {
    let (s, c) = (points(a), points(b));
    if s.is_empty() || c.is_empty() {
        return Vec::new();
    }
    back(FloatOverlay::with_subj_and_clip(&s, &c).overlay(OverlayRule::Intersect, Rule::NonZero))
}

/// The pieces' outlines in one list (outer edges and holes alike, ready to fill by non-zero).
pub fn outlines(pieces: &Pieces) -> Vec<Vec<Vec2>> {
    pieces.iter().flatten().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::path::signed_area;

    fn square(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Vec2> {
        vec![Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)]
    }

    fn area(p: &Pieces) -> f32 {
        // holes run the other way round, so their areas take themselves off
        p.iter().flatten().map(|c| signed_area(c)).sum::<f32>().abs()
    }

    #[test]
    fn overlapping_squares_join_into_one_piece() {
        let u = union(&[square(0.0, 0.0, 10.0, 10.0), square(5.0, 5.0, 15.0, 15.0)], FillRule::NonZero);
        assert_eq!(u.len(), 1);
        assert!((area(&u) - 175.0).abs() < 0.01, "{}", area(&u));
        let apart = union(&[square(0.0, 0.0, 1.0, 1.0), square(5.0, 5.0, 6.0, 6.0)], FillRule::NonZero);
        assert_eq!(apart.len(), 2);
    }

    #[test]
    fn a_cut_through_the_middle_leaves_two_pieces_and_one_inside_a_hole() {
        let cut = difference(&[square(0.0, 0.0, 30.0, 10.0)], FillRule::NonZero, &[square(10.0, -5.0, 20.0, 15.0)]);
        assert_eq!(cut.len(), 2);
        assert!((area(&cut) - 200.0).abs() < 0.01);
        let holed = difference(&[square(0.0, 0.0, 30.0, 30.0)], FillRule::NonZero, &[square(10.0, 10.0, 20.0, 20.0)]);
        assert_eq!(holed.len(), 1);
        assert_eq!(holed[0].len(), 2);
        assert!((area(&holed) - 800.0).abs() < 0.01);
        let all = difference(&[square(1.0, 1.0, 2.0, 2.0)], FillRule::NonZero, &[square(0.0, 0.0, 3.0, 3.0)]);
        assert!(all.is_empty());
    }

    #[test]
    fn overlaps_are_found_and_bad_input_is_empty() {
        let o = intersection(&[square(0.0, 0.0, 10.0, 10.0)], &[square(5.0, 5.0, 15.0, 15.0)]);
        assert!((area(&o) - 25.0).abs() < 0.01);
        assert!(intersection(&[square(0.0, 0.0, 1.0, 1.0)], &[square(2.0, 2.0, 3.0, 3.0)]).is_empty());
        assert!(union(&[vec![Vec2::new(0.0, 0.0), Vec2::new(f32::NAN, 1.0)]], FillRule::NonZero).is_empty());
    }
}
