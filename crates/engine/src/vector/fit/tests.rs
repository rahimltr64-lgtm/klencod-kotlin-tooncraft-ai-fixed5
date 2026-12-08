use super::*;
use crate::colour::Rgba;
use crate::raster::Raster;
use crate::vector::VectorShape;
use crate::vector::path::FLATNESS;
use crate::vector::tools::{self, TRACE_THRESHOLD};

/// A closed run of `n` points round a circle.
fn circle(cx: f32, cy: f32, r: f32, n: usize) -> Vec<Vec2> {
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            Vec2::new(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// `outline` filled into a picture `size` square, traced as a stamped stroke is.
fn traced(outline: &[Vec2], size: u32) -> Vec<Vec<Vec2>> {
    let mut r = Raster::new(size, size);
    VectorShape::filled(&[outline.to_vec()], Rgba::BLACK).draw(&mut r);
    tools::trace(&r, TRACE_THRESHOLD)
}

/// The fitted path as straight pieces.
fn flat(s: &Subpath) -> Vec<Vec2> {
    s.flatten(FLATNESS)
}

/// How far `p` lies from the straight pieces of the closed run `run`.
fn distance_to(run: &[Vec2], p: Vec2) -> f32 {
    crate::vector::distance_to_run(run, true, p)
}

#[test]
fn a_traced_circle_is_fitted_with_a_few_curves_that_keep_to_it() {
    // a disc of radius 50 (the default vector smoothing, 0.05)
    let outlines = traced(&circle(100.0, 100.0, 50.0, 720), 200);
    assert_eq!(outlines.len(), 1);
    let run = &outlines[0];
    let tolerance = tools::outline_tolerance(0.05);
    let fitted = fit_outline(run, tolerance);
    let straight = tools::simplify_closed(run, tolerance);
    // far fewer points than the straight pieces kept before, and every one with handles
    assert!(fitted.closed);
    let n = fitted.points.len();
    assert!(n <= 16, "{n} points");
    assert!(n * 4 <= straight.len(), "{n} against {}", straight.len());
    assert!(fitted.points.iter().all(|p| p.inward.is_some() && p.outward.is_some()));
    // the curve keeps within a quarter of a pixel of the circle (the tolerance: 0.2 px² on
    // average), and of the traced outline
    let pts = flat(&fitted);
    let worst = pts.iter().map(|p| (p.distance(Vec2::new(100.0, 100.0)) - 50.0).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.25, "{worst}");
    let worst_traced = pts.iter().map(|p| distance_to(run, *p)).fold(0.0f32, f32::max);
    assert!(worst_traced < 0.3, "{worst_traced}");
    // its area the traced outline's and the disc's within half a percent
    let area = crate::vector::path::signed_area(&pts).abs();
    let outline = crate::vector::path::signed_area(run).abs();
    let disc = std::f32::consts::PI * 50.0 * 50.0;
    println!(
        "a disc of radius 50 traced: {} points, fitted {n} (straight pieces kept before: {}), worst {worst:.3} px off the circle, {worst_traced:.3} off the trace, area {area:.0} (traced {outline:.0}, disc {disc:.0})",
        run.len(),
        straight.len()
    );
    assert!((area - outline).abs() / outline < 0.005, "{area} against {outline}");
    assert!((area - disc).abs() / disc < 0.005, "{area} against {disc}");
    // smooth: at each point the handles in and out lie on one line
    for p in &fitted.points {
        let (Some(i), Some(o)) = (p.inward, p.outward) else { continue };
        let cos = (p.at - i).normalized_or(Vec2::ZERO).dot((o - p.at).normalized_or(Vec2::ZERO));
        assert!(cos > 0.99, "{cos}");
    }
}

#[test]
fn a_small_circle_has_no_corners_and_a_square_keeps_its_four_sharp() {
    // a tight curve turns as much over four points as a corner, but alike all round
    let small = &traced(&circle(20.0, 20.0, 6.0, 360), 40)[0];
    assert!(corners(small).is_empty(), "{:?}", corners(small));
    let square = vec![Vec2::new(20.0, 20.0), Vec2::new(80.0, 20.0), Vec2::new(80.0, 80.0), Vec2::new(20.0, 80.0)];
    let run = &traced(&square, 100)[0];
    let found = corners(run);
    assert_eq!(found.len(), 4, "{found:?}");
    // each corner near one of the square's
    for k in &found {
        let p = run[*k];
        let near = square.iter().map(|c| c.distance(p)).fold(f32::MAX, f32::min);
        assert!(near < 1.5, "{p:?}");
    }
    // fitted: the edges straight, the corners sharp, within half a pixel of the square
    let fitted = fit_outline(run, tools::outline_tolerance(0.05));
    assert!(fitted.points.len() <= 12, "{}", fitted.points.len());
    let edge = |p: Vec2| distance_to(&square, p);
    let worst = flat(&fitted).into_iter().map(edge).fold(0.0f32, f32::max);
    println!(
        "a square traced: {} points, fitted {}, worst {worst:.3} px off its edges",
        run.len(),
        fitted.points.len()
    );
    assert!(worst < 0.6, "{worst}");
    let at_corner = |c: Vec2| fitted.points.iter().map(|p| p.at.distance(c)).fold(f32::MAX, f32::min);
    for c in &square {
        assert!(at_corner(*c) < 1.5, "{c:?}");
    }
}

/// A wave sampled every 2 pixels across 400, wobbling by up to 0.3 (as a hand's stamps do).
fn wave() -> Vec<Vec2> {
    (0..=200)
        .map(|i| {
            let x = i as f32 * 2.0;
            let wobble = ((i * 37) % 7) as f32 / 7.0 * 0.6 - 0.3;
            Vec2::new(x, 100.0 + 40.0 * (x / 60.0).sin() + wobble)
        })
        .collect()
}

#[test]
fn a_brushs_line_is_fitted_smoothly_with_far_fewer_points() {
    let pts = wave();
    // the stock line brushes' smoothing (0.35): about a pixel
    let tolerance = tools::line_tolerance(0.35);
    let fitted = fit_line(&pts, tolerance);
    let before = tools::simplify(&pts, tolerance);
    println!(
        "a wave of 201 stamps (smoothing 0.35): fitted {} points, straight pieces before {}",
        fitted.len(),
        before.len()
    );
    assert!(fitted.len() <= 20, "{} points", fitted.len());
    assert!(fitted.len() * 2 <= before.len(), "{} against {}", fitted.len(), before.len());
    // its ends are the stroke's
    assert_eq!(fitted.first().map(|p| p.at), pts.first().copied());
    assert_eq!(fitted.last().map(|p| p.at), pts.last().copied());
    // every stamp within a pixel and a half of the curve
    let path = Subpath { points: fitted.clone(), closed: false };
    let run = path.flatten(FLATNESS);
    let worst = pts.iter().map(|p| crate::vector::distance_to_run(&run, false, *p)).fold(0.0f32, f32::max);
    assert!(worst < 1.5, "{worst}");
    println!("  every stamp within {worst:.3} px of the curve");
    // the curve flows on through each point (handles in line), as a hand's line does
    let mut bent = 0;
    for p in &fitted {
        let (Some(i), Some(o)) = (p.inward, p.outward) else { continue };
        let cos = (p.at - i).normalized_or(Vec2::ZERO).dot((o - p.at).normalized_or(Vec2::ZERO));
        if cos < 0.999 {
            bent += 1;
        }
    }
    assert_eq!(bent, 0, "{fitted:?}");
    // no smoothing: kept to a quarter of a pixel of each stamp (more pieces)
    let close = fit_line(&pts, tools::line_tolerance(0.0));
    let run = Subpath { points: close.clone(), closed: false }.flatten(FLATNESS);
    let worst = pts.iter().map(|p| crate::vector::distance_to_run(&run, false, *p)).fold(0.0f32, f32::max);
    println!("  no smoothing: {} points, every stamp within {worst:.3} px", close.len());
    assert!(worst < 0.25, "{worst}");
    assert!(close.len() > fitted.len());
}

#[test]
fn short_runs_and_bad_numbers() {
    // one point stays a point; two make a straight piece; three pass through the middle one
    assert_eq!(fit_line(&[Vec2::new(1.0, 2.0)], 0.1), vec![PathPoint::corner(1.0, 2.0)]);
    let two = fit(&[Vec2::new(0.0, 0.0), Vec2::new(3.0, 0.0)], 0.1, Fit::Line);
    assert_eq!(two.len(), 1);
    assert_eq!((two[0].c1, two[0].c2), (Vec2::new(1.0, 0.0), Vec2::new(2.0, 0.0)));
    let three = fit(&[Vec2::new(0.0, 0.0), Vec2::new(5.0, 4.0), Vec2::new(10.0, 0.0)], 0.0, Fit::Line);
    assert_eq!(three.len(), 1);
    let mid = cubic(three[0].a, three[0].c1, three[0].c2, three[0].b, 0.5);
    assert!(mid.distance(Vec2::new(5.0, 4.0)) < 1e-4, "{mid:?}");
    // fewer than six points: one piece whatever the tolerance
    let five: Vec<Vec2> = (0..5).map(|i| Vec2::new(i as f32, (i * i) as f32)).collect();
    assert_eq!(fit(&five, 0.0, Fit::Line).len(), 1);
    // a straight run of many points is one piece
    let straight: Vec<Vec2> = (0..100).map(|i| Vec2::new(i as f32, 2.0 * i as f32)).collect();
    assert_eq!(fit(&straight, 0.001, Fit::Line).len(), 1);
    // none from nothing or bad numbers; a bad tolerance fits as closely as it can
    assert!(fit(&[], 0.1, Fit::Line).is_empty());
    assert!(fit(&[Vec2::new(f32::NAN, 0.0), Vec2::new(1.0, 1.0)], 0.1, Fit::Line).is_empty());
    assert!(!fit(&wave(), f32::NAN, Fit::Line).is_empty());
    // an outline of too few points stays as it was
    let tri = [Vec2::new(0.0, 0.0), Vec2::new(4.0, 0.0)];
    assert_eq!(fit_outline(&tri, 0.2).points.len(), 2);
    // resampled a pixel apart, corners kept
    let sq = [Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0), Vec2::new(0.0, 10.0)];
    let r = resample(&sq, 1.0);
    assert_eq!(r.len(), 40);
    assert!(sq.iter().all(|c| r.contains(c)));
}

#[test]
fn the_join_shares_tried_go_down_to_a_quarter() {
    assert_eq!(Fit::Outline.shares(false), vec![0.5, 0.25]);
    assert_eq!(Fit::Outline.shares(true), vec![0.5, 0.25]);
    let line_in = Fit::Line.shares(false);
    assert_eq!(line_in.len(), 16);
    assert_eq!(line_in.first().copied(), Some(1.0));
    assert!((line_in.last().copied().unwrap_or(0.0) - 0.25).abs() < 1e-4);
    assert_eq!(Fit::Line.shares(true).len(), 6);
}

#[test]
fn a_traced_circle_fits_as_well_from_wherever_its_outline_starts() {
    // the traced points lie unevenly (closer where the edge runs slantwise), so each start cuts
    // the round into pieces over differently spaced points; every one keeps to the circle (taken
    // evenly by count, as before, some starts strayed 1.7 px)
    let run = traced(&circle(100.0, 100.0, 50.0, 720), 200).remove(0);
    let tolerance = tools::outline_tolerance(0.05);
    let centre = Vec2::new(100.0, 100.0);
    let disc = std::f32::consts::PI * 50.0 * 50.0;
    let (mut most, mut total, mut most_area) = (0.0f32, 0.0f32, 0.0f32);
    for k in 0..run.len() {
        let mut r = run.clone();
        r.rotate_left(k);
        let pts = flat(&fit_outline(&r, tolerance));
        let worst = pts.iter().map(|p| (p.distance(centre) - 50.0).abs()).fold(0.0f32, f32::max);
        let area = (crate::vector::path::signed_area(&pts).abs() - disc).abs() / disc;
        assert!(worst < 0.25, "from point {k}: {worst} px off");
        assert!(area < 0.005, "from point {k}: area {area} off");
        most = most.max(worst);
        most_area = most_area.max(area);
        total += worst;
    }
    println!(
        "a traced disc of radius 50 fitted from each of its {} points: worst {most:.3} px off the circle (on average {:.3}), area at most {:.2} % off",
        run.len(),
        total / run.len() as f32,
        most_area * 100.0
    );
}

#[test]
fn the_same_picture_always_traces_the_same() {
    // each trace walks its outlines from the same points, so a stroke turns into the same shape
    let mut r = Raster::new(120, 120);
    let shapes = [circle(40.0, 40.0, 25.0, 360), circle(85.0, 80.0, 20.0, 360)];
    VectorShape::filled(&shapes, Rgba::BLACK).draw(&mut r);
    let first = tools::trace(&r, TRACE_THRESHOLD);
    assert_eq!(first.len(), 2);
    for _ in 0..8 {
        assert_eq!(tools::trace(&r, TRACE_THRESHOLD), first);
    }
    let tolerance = tools::outline_tolerance(0.05);
    let fitted: Vec<_> = first.iter().map(|o| fit_outline(o, tolerance)).collect();
    assert_eq!(first.iter().map(|o| fit_outline(o, tolerance)).collect::<Vec<_>>(), fitted);
}
