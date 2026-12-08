use super::*;
use crate::selection::{Area, Shape};
use crate::vector::path::signed_area;

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Region {
    Region::of(&Selection::of(Shape::Rect([x0, y0, x1, y1])), Affine::IDENTITY)
}

fn line(pts: &[(f32, f32)]) -> Subpath {
    Subpath { points: pts.iter().map(|&(x, y)| PathPoint::corner(x, y)).collect(), closed: false }
}

/// A circle of radius 50 round (50, 50): four curves from its top, clockwise.
fn circle() -> Subpath {
    let k = 0.552_284_8 * 50.0;
    let p = |x: f32, y: f32, ix: f32, iy: f32, ox: f32, oy: f32| PathPoint {
        at: Vec2::new(x, y),
        inward: Some(Vec2::new(ix, iy)),
        outward: Some(Vec2::new(ox, oy)),
    };
    Subpath {
        points: vec![
            p(50.0, 0.0, 50.0 - k, 0.0, 50.0 + k, 0.0),
            p(100.0, 50.0, 100.0, 50.0 - k, 100.0, 50.0 + k),
            p(50.0, 100.0, 50.0 + k, 100.0, 50.0 - k, 100.0),
            p(0.0, 50.0, 0.0, 50.0 + k, 0.0, 50.0 - k),
        ],
        closed: true,
    }
}

fn ends(s: &Subpath) -> (Vec2, Vec2) {
    (s.points.first().unwrap().at, s.points.last().unwrap().at)
}

fn near(a: Vec2, x: f32, y: f32) -> bool {
    (a.x - x).abs() < 1e-3 && (a.y - y).abs() < 1e-3
}

fn both(s: Split) -> (Vec<Subpath>, Vec<Subpath>) {
    match s {
        Split::Both { inside, outside } => (inside, outside),
        other => panic!("not cut: {other:?}"),
    }
}

/// The area a list of closed runs fills by the even-odd rule (holes inside outer edges).
fn area(runs: &[Subpath]) -> f32 {
    let mut areas: Vec<f32> = runs.iter().map(|r| signed_area(&r.flatten(0.01)).abs()).collect();
    areas.sort_by(|a, b| b.total_cmp(a));
    // the largest is the outer edge, the others holes in it (as the tests lay them out)
    let (first, rest) = areas.split_first().unwrap();
    if runs.len() > 1 && rest.iter().all(|a| *a < *first) { first - rest.iter().sum::<f32>() } else { *first }
}

#[test]
fn a_line_through_a_rectangle_is_cut_at_its_edges_into_three_runs() {
    let s = both(cut(&[line(&[(0.0, 50.0), (100.0, 50.0)])], false, &rect(30.0, 0.0, 70.0, 100.0), false));
    assert_eq!((s.0.len(), s.1.len()), (1, 2));
    let (a, b) = ends(&s.0[0]);
    assert!(near(a, 30.0, 50.0) && near(b, 70.0, 50.0), "{a:?} {b:?}");
    assert!(s.0[0].points.iter().all(|p| p.inward.is_none() && p.outward.is_none()) && !s.0[0].closed);
    let (a, b) = ends(&s.1[0]);
    assert!(near(a, 0.0, 50.0) && near(b, 30.0, 50.0));
    let (a, b) = ends(&s.1[1]);
    assert!(near(a, 70.0, 50.0) && near(b, 100.0, 50.0));
    // inverted: the other way round
    let s = both(cut(&[line(&[(0.0, 50.0), (100.0, 50.0)])], false, &rect(30.0, 0.0, 70.0, 100.0), true));
    assert_eq!((s.0.len(), s.1.len()), (2, 1));
}

#[test]
fn a_circle_is_cut_into_two_arcs_that_stay_curves() {
    let (inside, outside) = both(cut(&[circle()], false, &rect(50.0, -10.0, 110.0, 110.0), false));
    assert_eq!((inside.len(), outside.len()), (1, 1));
    let arc = &inside[0];
    let (a, b) = ends(arc);
    assert!(near(a, 50.0, 0.0) && near(b, 50.0, 100.0), "{a:?} {b:?}");
    // two curves, its middle point the circle's, every point of it on the circle
    assert_eq!(arc.points.len(), 3);
    assert!(near(arc.points[1].at, 100.0, 50.0));
    for p in arc.flatten(0.01) {
        assert!((p.distance(Vec2::new(50.0, 50.0)) - 50.0).abs() < 0.1, "{p:?}");
        assert!(p.x >= 50.0 - 1e-3);
    }
    let (a, b) = ends(&outside[0]);
    assert!(near(a, 50.0, 100.0) && near(b, 50.0, 0.0));
    // cut off the middle of a curve: the curve split where it crosses, its shape kept
    let (inside, _) = both(cut(&[circle()], false, &rect(80.0, 0.0, 200.0, 100.0), false));
    for p in inside[0].flatten(0.01) {
        assert!((p.distance(Vec2::new(50.0, 50.0)) - 50.0).abs() < 0.1, "{p:?}");
    }
    assert!((ends(&inside[0]).0.x - 80.0).abs() < 1e-3);
}

#[test]
fn a_crossing_at_a_joint_counts_once_and_runs_wholly_on_one_side_stay_whole() {
    let bent = line(&[(0.0, 50.0), (50.0, 50.0), (100.0, 50.0)]);
    let (inside, outside) = both(cut(std::slice::from_ref(&bent), false, &rect(50.0, 0.0, 120.0, 100.0), false));
    assert_eq!((inside.len(), outside.len()), (1, 1));
    assert_eq!(inside[0].points.len(), 2);
    assert!(near(ends(&inside[0]).0, 50.0, 50.0) && near(ends(&outside[0]).1, 50.0, 50.0));
    assert_eq!(cut(std::slice::from_ref(&bent), false, &rect(-10.0, 0.0, 120.0, 100.0), false), Split::Inside);
    assert_eq!(cut(std::slice::from_ref(&bent), false, &rect(200.0, 0.0, 300.0, 100.0), false), Split::Outside);
    // nothing selected: all of it outside
    assert_eq!(cut(&[bent], false, &Region::default(), false), Split::Outside);
}

#[test]
fn areas_join_and_take_away_as_the_selection_lays_them() {
    // two overlapping rectangles added: one cut each side, none where they overlap
    let mut sel = Selection::of(Shape::Rect([20.0, 0.0, 50.0, 100.0]));
    sel.areas.push(Area { shape: Shape::Rect([40.0, 0.0, 70.0, 100.0]), additive: true });
    let region = Region::of(&sel, Affine::IDENTITY);
    let (inside, outside) = both(cut(&[line(&[(0.0, 50.0), (100.0, 50.0)])], false, &region, false));
    assert_eq!((inside.len(), outside.len()), (1, 2));
    assert!(near(ends(&inside[0]).0, 20.0, 50.0) && near(ends(&inside[0]).1, 70.0, 50.0));
    // a strip taken out of the middle: two runs inside, three outside
    let mut sel = Selection::of(Shape::Rect([0.0, 0.0, 100.0, 100.0]));
    sel.areas.push(Area { shape: Shape::Rect([40.0, -10.0, 60.0, 110.0]), additive: false });
    let region = Region::of(&sel, Affine::IDENTITY);
    assert!(region.contains(Vec2::new(20.0, 50.0)) && !region.contains(Vec2::new(50.0, 50.0)));
    let (inside, outside) = both(cut(&[line(&[(-10.0, 50.0), (110.0, 50.0)])], false, &region, false));
    assert_eq!((inside.len(), outside.len()), (2, 3));
    // carried into a layer's space: a layer moved 100 across sees the rectangle 100 further left
    let region =
        Region::of(&Selection::of(Shape::Ellipse([0.0, 0.0, 100.0, 100.0])), Affine::translate(Vec2::new(-100.0, 0.0)));
    assert!(region.contains(Vec2::new(-50.0, 50.0)) && !region.contains(Vec2::new(50.0, 50.0)));
}

#[test]
fn a_filled_square_is_cut_into_two_closed_halves_along_the_selection() {
    let square =
        Subpath::polygon(&[Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0), Vec2::new(100.0, 100.0), Vec2::new(0.0, 100.0)]);
    let (inside, outside) = both(cut(std::slice::from_ref(&square), true, &rect(50.0, -10.0, 150.0, 110.0), false));
    assert_eq!((inside.len(), outside.len()), (1, 1));
    assert!(inside[0].closed && outside[0].closed);
    // each a rectangle of four corners, half the square
    assert_eq!((inside[0].points.len(), outside[0].points.len()), (4, 4));
    assert!((area(&inside) - 5000.0).abs() < 0.5 && (area(&outside) - 5000.0).abs() < 0.5);
    assert!(inside[0].points.iter().all(|p| p.at.x >= 50.0 - 1e-3));
    // an open run fills as if closed: the same
    let mut open = square.clone();
    open.closed = false;
    let (inside, _) = both(cut(&[open], true, &rect(50.0, -10.0, 150.0, 110.0), false));
    assert!((area(&inside) - 5000.0).abs() < 0.5 && inside[0].closed);
    // a selection inside the area: the inside part is the selection's, the rest the square with a hole
    let (inside, outside) = both(cut(&[square], true, &rect(40.0, 40.0, 60.0, 60.0), false));
    assert_eq!((inside.len(), outside.len()), (1, 2));
    assert!((area(&inside) - 400.0).abs() < 0.5 && (area(&outside) - 9600.0).abs() < 0.5);
}

#[test]
fn a_filled_circle_keeps_its_curves_and_takes_the_selection_s_edge() {
    let (inside, outside) = both(cut(&[circle()], true, &rect(50.0, -10.0, 110.0, 110.0), false));
    assert_eq!((inside.len(), outside.len()), (1, 1));
    let half = std::f32::consts::PI * 50.0 * 50.0 / 2.0;
    assert!((area(&inside) - half).abs() < 2.0 && (area(&outside) - half).abs() < 2.0, "{}", area(&inside));
    // the arc's two curves and the straight edge down x = 50: three points
    assert_eq!(inside[0].points.len(), 3);
    assert!(inside[0].points.iter().any(|p| p.outward.is_some()));
}

#[test]
fn the_box_round_curves_takes_their_extremes_not_their_handles() {
    let hump = Subpath {
        points: vec![
            PathPoint { at: Vec2::new(0.0, 0.0), inward: None, outward: Some(Vec2::new(50.0, 100.0)) },
            PathPoint { at: Vec2::new(100.0, 0.0), inward: Some(Vec2::new(50.0, 100.0)), outward: None },
        ],
        closed: false,
    };
    let b = curve_bounds(&[hump]).unwrap();
    assert!((b[0] - 0.0).abs() < 1e-3 && (b[2] - 100.0).abs() < 1e-3 && (b[3] - 75.0).abs() < 1e-3, "{b:?}");
    assert!(curve_bounds(&[]).is_none());
}

#[test]
fn a_bend_moves_points_and_handle_ends_and_a_warp_bends_straight_pieces() {
    let square = Subpath::polygon(&[Vec2::new(0.0, 0.0), Vec2::new(90.0, 0.0), Vec2::new(90.0, 90.0)]);
    let f = |p: Vec2| Vec2::new(p.x, p.y + p.x * p.x / 90.0);
    // a perspective (no line bending): straight pieces keep no handles
    let flat = bent(std::slice::from_ref(&square), f, false);
    assert!(flat[0].points.iter().all(|p| p.inward.is_none() && p.outward.is_none()));
    assert!(near(flat[0].points[1].at, 90.0, 90.0));
    // a warp: the first piece's ends get handles at its thirds, where the bend takes them
    let warped = bent(&[square], f, true);
    let first = warped[0].points[0];
    assert!(near(first.outward.unwrap(), 30.0, 10.0), "{:?}", first.outward);
    assert!(near(warped[0].points[1].inward.unwrap(), 60.0, 40.0));
    // a closed run's first point takes its inward handle from its last neighbour
    assert!(near(first.inward.unwrap(), 30.0, 40.0), "{:?}", first.inward);
}
