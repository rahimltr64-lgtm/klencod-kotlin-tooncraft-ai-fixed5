//! What the tools do to a vector layer: a line fitted to a stroke, a stamped stroke traced into a
//! filled outline, strokes merged into the shape below, the eraser's cut, and the fill tool's
//! recolouring and new shapes.

use i_overlay::core::fill_rule::FillRule as Rule;
use i_overlay::float::clip::FloatClip;
use i_overlay::string::clip::ClipRule;

use crate::colour::Rgba;
use crate::geom::{IRect, Vec2};
use crate::raster::Raster;
use crate::vector::boolean::{self, Pieces};
use crate::vector::path::{PathPoint, Subpath, signed_area};
use crate::vector::scan::{self, FillRule};
use crate::vector::{Paint, VectorArt, VectorShape, even_odd_inside};
use crate::vector::{fit, overlaps};

/// The least alpha (of 255) a traced stroke's outline encloses.
pub const TRACE_THRESHOLD: u8 = 123;
/// Traced outlines of this many points or fewer are dropped.
const SMALLEST_TRACE: usize = 4;

/// How far a fitted line may stray from the stroke, by the brush's vector smoothing (0..1): from a
/// thousandth of a pixel to three pixels.
pub fn line_tolerance(smoothing: f32) -> f32 {
    let s = smoothing.clamp(0.0, 1.0);
    s * 3.0 + (1.0 - s) * 0.001
}

/// How far a traced outline may stray, by the vector smoothing (never under 0.04).
pub fn outline_tolerance(smoothing: f32) -> f32 {
    let s = smoothing.clamp(0.04, 1.0);
    s * 3.0 + (1.0 - s) * 0.05
}

/// The points of `pts` (an open run) that keep the run within `tolerance` of itself.
pub fn simplify(pts: &[Vec2], tolerance: f32) -> Vec<Vec2> {
    let n = pts.len();
    if n <= 2 {
        return pts.to_vec();
    }
    let mut keep = vec![false; n];
    if let Some(k) = keep.first_mut() {
        *k = true;
    }
    if let Some(k) = keep.last_mut() {
        *k = true;
    }
    let mut stack = vec![(0usize, n - 1)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (Some(&pa), Some(&pb)) = (pts.get(a), pts.get(b)) else { continue };
        let mut far = (0.0f32, a);
        for (i, p) in pts.iter().enumerate().take(b).skip(a + 1) {
            let d = crate::vector::distance_to_run(&[pa, pb], false, *p);
            if d > far.0 {
                far = (d, i);
            }
        }
        if far.0 > tolerance {
            if let Some(k) = keep.get_mut(far.1) {
                *k = true;
            }
            stack.push((a, far.1));
            stack.push((far.1, b));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// A closed run simplified the same way (cut at its two farthest-apart points).
pub fn simplify_closed(pts: &[Vec2], tolerance: f32) -> Vec<Vec2> {
    if pts.len() <= 4 {
        return pts.to_vec();
    }
    let Some(&first) = pts.first() else { return Vec::new() };
    let far =
        pts.iter().enumerate().max_by(|a, b| a.1.distance(first).total_cmp(&b.1.distance(first))).map_or(0, |m| m.0);
    let mut a: Vec<Vec2> = pts.get(..=far).map(<[Vec2]>::to_vec).unwrap_or_default();
    let mut b: Vec<Vec2> = pts.get(far..).map(<[Vec2]>::to_vec).unwrap_or_default();
    b.push(first);
    a = simplify(&a, tolerance);
    b = simplify(&b, tolerance);
    a.pop();
    b.pop();
    a.extend(b);
    a
}

/// A smooth open path through `pts` fitted within `tolerance` (see [`fit::fit_line`]).
pub fn fit_line(pts: &[Vec2], tolerance: f32) -> Vec<PathPoint> {
    fit::fit_line(pts, tolerance)
}

/// A vector brush's line through its stamps: fitted as a smooth curve (within the tolerance its
/// vector smoothing gives) when it smooths its lines or lays its stamps closer than half its size
/// apart; else through the stamps as they came.
pub fn line_points(pts: &[Vec2], smoothing: f32, spacing: f32) -> Vec<PathPoint> {
    if smoothing > 0.0 || spacing < 0.5 {
        fit::fit_line(pts, line_tolerance(smoothing))
    } else {
        pts.iter().map(|p| PathPoint::corner(p.x, p.y)).collect()
    }
}

/// The outlines of where `picture`'s alpha reaches `threshold` (between pixel centres, so edges
/// fall between pixels), each closed run with the inside on its right on the page.
pub fn trace(picture: &Raster, threshold: u8) -> Vec<Vec<Vec2>> {
    let r = picture.painted_bounds();
    if r.is_empty() {
        return Vec::new();
    }
    // the samples: pixel centres, with a clear pixel all round
    let (x0, y0) = (r.x0 - 1, r.y0 - 1);
    let (w, h) = (r.width() as usize + 2, r.height() as usize + 2);
    let mut v = vec![0.0f32; w * h];
    for j in 0..h {
        for i in 0..w {
            let (x, y) = (x0 + i as i32, y0 + j as i32);
            if x >= 0
                && y >= 0
                && let Some(s) = v.get_mut(j * w + i)
            {
                *s = f32::from(picture.pixel(x as u32, y as u32)[3]);
            }
        }
    }
    let th = f32::from(threshold);
    let at = |i: usize, j: usize| v.get(j * w + i).copied().unwrap_or(0.0);
    let inside = |i: usize, j: usize| at(i, j) >= th;
    // an edge between samples: across (from (i, j) to (i+1, j)) or down (to (i, j+1))
    type Edge = (bool, usize, usize);
    let point = |e: Edge| -> Vec2 {
        let (across, i, j) = e;
        let (a, b) = if across { (at(i, j), at(i + 1, j)) } else { (at(i, j), at(i, j + 1)) };
        let t = if (b - a).abs() > 1e-6 { ((th - a) / (b - a)).clamp(0.0, 1.0) } else { 0.5 };
        let (fx, fy) = if across { (i as f32 + t, j as f32) } else { (i as f32, j as f32 + t) };
        Vec2::new(x0 as f32 + fx + 0.5, y0 as f32 + fy + 0.5)
    };
    let mut next: std::collections::HashMap<Edge, Edge> = std::collections::HashMap::new();
    // the edges in the order found (top to bottom), each outline walked from the first of its
    // found, so the same picture always traces the same
    let mut found: Vec<Edge> = Vec::new();
    for j in 0..h - 1 {
        for i in 0..w - 1 {
            // corners clockwise from the top left, and the edges after each
            let c = [inside(i, j), inside(i + 1, j), inside(i + 1, j + 1), inside(i, j + 1)];
            let e: [Edge; 4] = [(true, i, j), (false, i + 1, j), (true, i, j + 1), (false, i, j)];
            let corner = |k: usize| c.get(k % 4).copied().unwrap_or(false);
            let edge = |k: usize| e.get(k % 4).copied().unwrap_or((true, 0, 0));
            // edges where the walk leaves the inside, and where it comes back in
            let leaving: Vec<usize> = (0..4).filter(|&k| corner(k) && !corner(k + 1)).collect();
            let entering: Vec<usize> = (0..4).filter(|&k| !corner(k) && corner(k + 1)).collect();
            match (leaving.as_slice(), entering.as_slice()) {
                ([a], [b]) => {
                    next.insert(edge(*a), edge(*b));
                    found.push(edge(*a));
                }
                ([a0, a1], [b0, b1]) => {
                    // a saddle: the middle decides whether the insides meet
                    let mid = (at(i, j) + at(i + 1, j) + at(i + 1, j + 1) + at(i, j + 1)) / 4.0 >= th;
                    // leaving edge k pairs with the entering edge after it (cutting off the
                    // outside corner between) when the insides meet, else the one before
                    let pair = |a: usize| {
                        let want = if mid { (a + 1) % 4 } else { (a + 3) % 4 };
                        if *b0 == want { *b0 } else { *b1 }
                    };
                    next.insert(edge(*a0), edge(pair(*a0)));
                    next.insert(edge(*a1), edge(pair(*a1)));
                    found.extend([edge(*a0), edge(*a1)]);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for start in found {
        if !next.contains_key(&start) {
            continue;
        }
        let mut run = Vec::new();
        let mut e = start;
        while let Some(n) = next.remove(&e) {
            run.push(point(e));
            e = n;
            if e == start {
                break;
            }
        }
        if run.len() > SMALLEST_TRACE {
            out.push(run);
        }
    }
    out
}

/// A stamped stroke as the filled shape it traces to, in `colour`: each outline cut at its corners
/// and fitted with curves within the tolerance the vector smoothing gives; none when nothing is
/// left.
pub fn traced_shape(picture: &Raster, colour: Rgba, smoothing: f32) -> Option<VectorShape> {
    let tolerance = outline_tolerance(smoothing);
    let subpaths: Vec<Subpath> = trace(picture, TRACE_THRESHOLD)
        .iter()
        .map(|r| fit::fit_outline(r, tolerance))
        .filter(|s| s.points.len() >= 2)
        .collect();
    if subpaths.is_empty() {
        return None;
    }
    Some(VectorShape { subpaths, fill: Paint::Colour(colour), ..VectorShape::default() })
}

/// The fewest points (a pixel apart) a shape's outline needs to be fitted with curves again after
/// it was merged or cut; smaller ones stay straight pieces.
const FEWEST_TO_REFIT: usize = 12;

/// Pieces of a merge or a cut as closed runs, fitted with curves again (taken a pixel apart, cut at
/// their corners) within `tolerance`.
fn refit(pieces: &Pieces, tolerance: f32) -> Vec<Subpath> {
    pieces
        .iter()
        .flatten()
        .filter(|c| c.len() >= 3)
        .map(|c| {
            let even = fit::resample(c, 1.0);
            if even.len() < FEWEST_TO_REFIT { Subpath::polygon(c) } else { fit::fit_outline(&even, tolerance) }
        })
        .collect()
}

/// An open run cut out of a line, fitted with curves again (taken a pixel apart) within
/// `tolerance`; a short one kept as it is.
fn refit_line(run: &[Vec2], tolerance: f32) -> Vec<PathPoint> {
    let mut even = Vec::with_capacity(run.len());
    for w in run.windows(2) {
        let (Some(&a), Some(&b)) = (w.first(), w.get(1)) else { continue };
        let parts = (a.distance(b).round() as usize).clamp(1, 100_000);
        even.extend((0..parts).map(|k| a.lerp(b, k as f32 / parts as f32)));
    }
    even.extend(run.last());
    if even.len() < FEWEST_TO_REFIT {
        return run.iter().map(|p| PathPoint::corner(p.x, p.y)).collect();
    }
    fit::fit_line(&even, tolerance)
}

/// Whether two paints are the same colour.
fn same_paint(a: &Paint, b: &Paint) -> bool {
    match (a, b) {
        (Paint::Colour(x), Paint::Colour(y)) => x.premultiplied_bytes() == y.premultiplied_bytes(),
        _ => a == b,
    }
}

/// How far a merged outline may stray (on average squared, as [`fit::fit_outline`] takes it) when
/// the two can't be joined keeping their curves and the join is fitted with curves again: both
/// shapes were fitted once already, so the merge keeps closely to what they are; fitted as loosely
/// as the brush smooths, every stroke merged would reshape the whole outline.
const MERGED_TOLERANCE: f32 = 0.02;

/// Puts a new brush shape on the layer: on top (or at the bottom when drawn behind), merged into
/// the shape it lands on when `merge` is on, that shape has no stroke, the same fill and they
/// overlap. The merged outline keeps both shapes' curves, cut where they meet, so what was drawn
/// before stays as it was drawn. Returns the shape's index.
pub fn place(art: &mut VectorArt, shape: VectorShape, behind: bool, merge: bool) -> usize {
    let candidate = if behind { 0 } else { art.shapes.len().saturating_sub(1) };
    if merge
        && !shape.has_stroke()
        && let Some(under) = art.shapes.get_mut(candidate)
        && under.stroke_width == 0.0
        && under.has_fill()
        && same_paint(&under.fill, &shape.fill)
    {
        let (a, b) = (under.fill_outlines(), shape.fill_outlines());
        if !boolean::intersection(&clean(&a), &clean(&b)).is_empty() {
            under.subpaths = overlaps::joined(&under.subpaths, &shape.subpaths).unwrap_or_else(|| {
                let joined = boolean::union(&[clean(&a), clean(&b)].concat(), FillRule::NonZero);
                refit(&joined, MERGED_TOLERANCE)
            });
            return candidate;
        }
    }
    if behind {
        art.shapes.insert(0, shape);
        0
    } else {
        art.shapes.push(shape);
        art.shapes.len() - 1
    }
}

/// Outlines filled by the even-odd rule made into outlines that fill the same by non-zero.
fn clean(outlines: &[Vec<Vec2>]) -> Vec<Vec<Vec2>> {
    boolean::outlines(&boolean::union(outlines, FillRule::EvenOdd))
}

/// Cuts the area `cut` (outlines filled by non-zero) out of the layer: filled shapes lose it, lines
/// are cut where they cross it (the pieces outside keep their width), and shapes left with nothing
/// go; what is left fitted with curves again within `tolerance`. Returns whether anything changed.
pub fn erase(art: &mut VectorArt, cut: &[Vec<Vec2>], tolerance: f32) -> bool {
    let reach = scan::bounds(cut);
    if reach.is_empty() {
        return false;
    }
    let mut changed = false;
    let mut kept = Vec::with_capacity(art.shapes.len());
    for mut shape in std::mem::take(&mut art.shapes) {
        if shape.bounds().intersect(reach).is_empty() {
            kept.push(shape);
            continue;
        }
        let lines = shape.has_stroke() && shape.subpaths.iter().all(|s| !s.closed);
        if lines || !shape.has_fill() {
            let runs: Vec<Vec<[f32; 2]>> = shape
                .subpaths
                .iter()
                .map(|s| {
                    let mut pts = s.flatten(crate::vector::path::FLATNESS);
                    if s.closed
                        && let Some(&f) = pts.first()
                    {
                        pts.push(f);
                    }
                    pts.iter().map(|p| [p.x, p.y]).collect()
                })
                .collect();
            let area: Vec<Vec<[f32; 2]>> = cut.iter().map(|c| c.iter().map(|p| [p.x, p.y]).collect()).collect();
            let inside = runs.clip_by(&area, Rule::NonZero, ClipRule { invert: false, boundary_included: false });
            if inside.iter().all(|r| r.len() < 2) {
                kept.push(shape);
                continue;
            }
            let outside = runs.clip_by(&area, Rule::NonZero, ClipRule { invert: true, boundary_included: true });
            changed = true;
            shape.subpaths = outside
                .into_iter()
                .filter(|r| r.len() >= 2)
                .map(|r| {
                    let run: Vec<Vec2> = r.iter().map(|[x, y]| Vec2::new(*x, *y)).collect();
                    Subpath { points: refit_line(&run, tolerance), closed: false }
                })
                .collect();
        } else {
            let fill = shape.fill_outlines();
            if boolean::intersection(&clean(&fill), cut).is_empty() {
                kept.push(shape);
                continue;
            }
            changed = true;
            shape.subpaths = refit(&boolean::difference(&fill, FillRule::EvenOdd, cut), tolerance);
        }
        if !shape.subpaths.is_empty() {
            kept.push(shape);
        }
    }
    art.shapes = kept;
    changed
}

/// The shapes a recolouring tap on shape `index` reaches: it, and every shape of its colour that
/// touches or overlaps one reached (when `connected`).
pub fn recolour_reach(art: &VectorArt, index: usize, connected: bool) -> Vec<usize> {
    let Some(first) = art.shapes.get(index) else { return Vec::new() };
    if !connected {
        return vec![index];
    }
    let colour_of = |s: &VectorShape| if s.has_fill() { s.fill.clone() } else { s.stroke.clone() };
    let colour = colour_of(first);
    let areas: Vec<Option<Vec<Vec<Vec2>>>> =
        art.shapes.iter().map(|s| same_paint(&colour_of(s), &colour).then(|| s.covered())).collect();
    let bounds: Vec<IRect> = art.shapes.iter().map(VectorShape::bounds).collect();
    let mut reached = vec![index];
    let mut todo = vec![index];
    while let Some(i) = todo.pop() {
        let Some(Some(a)) = areas.get(i) else { continue };
        for (j, other) in areas.iter().enumerate() {
            let Some(b) = other else { continue };
            if reached.contains(&j) {
                continue;
            }
            let (bi, bj) =
                (bounds.get(i).copied().unwrap_or(IRect::EMPTY), bounds.get(j).copied().unwrap_or(IRect::EMPTY));
            if bi.intersect(bj).is_empty() {
                continue;
            }
            // touching counts: each grown by a hair
            if !boolean::intersection(&grown(a), b).is_empty() {
                reached.push(j);
                todo.push(j);
            }
        }
    }
    reached.sort_unstable();
    reached
}

/// Outlines with a little width round their edges (so shapes that only touch overlap).
fn grown(outlines: &[Vec<Vec2>]) -> Vec<Vec<Vec2>> {
    let mut out = outlines.to_vec();
    for o in outlines {
        let mut ring = o.clone();
        if let Some(&f) = ring.first() {
            ring.push(f);
        }
        let knots: Vec<crate::vector::outline::Knot> =
            ring.iter().map(|p| crate::vector::outline::Knot { at: *p, radius: 0.05 }).collect();
        let band = crate::vector::outline::outline(&knots, crate::brush::LineCap::Butt, crate::brush::LineJoin::Bevel);
        if band.len() >= 3 {
            out.push(band);
        }
    }
    out
}

/// Recolours shape `index`: its fill, or a line's stroke.
pub fn recolour(shape: &mut VectorShape, colour: Rgba) -> bool {
    let paint = Paint::Colour(colour);
    let target = if shape.has_fill() { &mut shape.fill } else { &mut shape.stroke };
    if same_paint(target, &paint) {
        return false;
    }
    *target = paint;
    true
}

/// The lines the fill looked at round an area it found open: the edges of the shapes' covered
/// parts, every outline (outer and inner), as closed polylines.
pub fn open_lines(art: &VectorArt) -> Vec<Vec<Vec2>> {
    let all: Vec<Vec<Vec2>> = art.shapes.iter().flat_map(|s| s.covered()).collect();
    boolean::union(&all, FillRule::NonZero).into_iter().flatten().filter(|c| c.len() > 1).collect()
}

/// The closed area round canvas point `at` that the layer's shapes enclose, as outlines filled by
/// the even-odd rule (its edge, then the islands inside it), and the lowest shape on its edge;
/// none when the shapes leave it open.
pub fn enclosed(art: &VectorArt, at: Vec2) -> Option<(Vec<Vec<Vec2>>, usize)> {
    let covered: Vec<(usize, Vec<Vec<Vec2>>)> = art.shapes.iter().map(|s| s.covered()).enumerate().collect();
    let all: Vec<Vec<Vec2>> = covered.iter().flat_map(|(_, c)| c.iter().cloned()).collect();
    let pieces = boolean::union(&all, FillRule::NonZero);
    // the smallest hole holding the point
    let mut best: Option<(f32, &Vec<Vec2>)> = None;
    for piece in &pieces {
        for hole in piece.iter().skip(1) {
            if even_odd_inside(std::slice::from_ref(hole), at) {
                let size = signed_area(hole).abs();
                if best.is_none_or(|(s, _)| size < s) {
                    best = Some((size, hole));
                }
            }
        }
    }
    let (_, edge) = best?;
    let mut region = vec![edge.clone()];
    for piece in &pieces {
        let Some(outer) = piece.first() else { continue };
        if std::ptr::eq(outer, edge) {
            continue;
        }
        let inner = outer.first().is_some_and(|p| even_odd_inside(std::slice::from_ref(edge), *p))
            && signed_area(outer).abs() < signed_area(edge).abs();
        if inner {
            region.push(outer.clone());
        }
    }
    // the lowest shape touching the area's edge
    let edge_band = grown(std::slice::from_ref(edge));
    let lowest = covered
        .iter()
        .find(|(_, c)| !boolean::intersection(&edge_band, c).is_empty())
        .map_or(art.shapes.len(), |(i, _)| *i);
    Some((region, lowest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::{LineCap, LineJoin};
    use crate::vector::outline::{Knot, disc, outline};

    fn square(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Vec2> {
        vec![Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1)]
    }

    fn ring(x0: f32, y0: f32, x1: f32, y1: f32, w: f32) -> VectorShape {
        let pts = [Vec2::new(x0, y0), Vec2::new(x1, y0), Vec2::new(x1, y1), Vec2::new(x0, y1), Vec2::new(x0, y0)];
        VectorShape::stroked(&pts, Rgba::BLACK, w, LineCap::Round, LineJoin::Round)
    }

    #[test]
    fn tolerances_follow_the_smoothing() {
        assert!((line_tolerance(0.0) - 0.001).abs() < 1e-6);
        assert!((line_tolerance(1.0) - 3.0).abs() < 1e-6);
        assert!((line_tolerance(0.35) - (1.05 + 0.65 * 0.001)).abs() < 1e-5);
        assert!((outline_tolerance(0.0) - (0.12 + 0.96 * 0.05)).abs() < 1e-5);
    }

    #[test]
    fn simplifying_keeps_corners_and_drops_points_on_lines() {
        let pts: Vec<Vec2> =
            (0..=10).map(|i| Vec2::new(i as f32, 0.0)).chain((1..=10).map(|i| Vec2::new(10.0, i as f32))).collect();
        assert_eq!(simplify(&pts, 0.1), vec![Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0)]);
        let fitted = fit_line(&pts, 0.1);
        assert_eq!(fitted.len(), 3);
        assert!(fitted[0].inward.is_none() && fitted[2].outward.is_none());
        assert!(fitted[1].inward.is_some() && fitted[1].outward.is_some());
        let closed = simplify_closed(&disc(Vec2::new(50.0, 50.0), 20.0), 0.5);
        assert!(closed.len() >= 8 && closed.len() < disc(Vec2::new(50.0, 50.0), 20.0).len());
    }

    #[test]
    fn a_stamped_disc_traces_to_a_round_outline_and_a_ring_keeps_its_hole() {
        let mut r = Raster::new(100, 100);
        let cov = scan::coverage(&[disc(Vec2::new(50.0, 50.0), 20.0)], FillRule::NonZero, IRect::from_size(100, 100));
        crate::vector::render::lay(&mut r, &cov, Rgba::BLACK, crate::vector::render::Lay::Over);
        let runs = trace(&r, TRACE_THRESHOLD);
        assert_eq!(runs.len(), 1);
        let area = signed_area(&runs[0]).abs();
        assert!((area - std::f32::consts::PI * 400.0).abs() < 25.0, "{area}");
        // a ring: two runs, the hole the other way round
        let mut r = Raster::new(100, 100);
        let mut inner = disc(Vec2::new(50.0, 50.0), 10.0);
        inner.reverse();
        let cov =
            scan::coverage(&[disc(Vec2::new(50.0, 50.0), 25.0), inner], FillRule::NonZero, IRect::from_size(100, 100));
        crate::vector::render::lay(&mut r, &cov, Rgba::BLACK, crate::vector::render::Lay::Over);
        let shape = traced_shape(&r, Rgba::BLACK, 0.0).unwrap();
        assert_eq!(shape.subpaths.len(), 2);
        let back = VectorArt { shapes: vec![shape] }.render(100, 100);
        assert_eq!(back.pixel(50, 50)[3], 0);
        assert_eq!(back.pixel(50, 32)[3], 255);
        assert!(trace(&Raster::new(10, 10), TRACE_THRESHOLD).is_empty());
    }

    #[test]
    fn strokes_merge_into_the_shape_below_when_they_overlap_in_its_colour() {
        let mut art = VectorArt::default();
        let red = Rgba::new(1.0, 0.0, 0.0, 1.0);
        place(&mut art, VectorShape::filled(&[square(0.0, 0.0, 10.0, 10.0)], red), false, true);
        // overlapping, same colour: one shape
        place(&mut art, VectorShape::filled(&[square(5.0, 5.0, 15.0, 15.0)], red), false, true);
        assert_eq!(art.shapes.len(), 1);
        // apart, or another colour, or merging off: a shape of its own
        place(&mut art, VectorShape::filled(&[square(50.0, 50.0, 60.0, 60.0)], red), false, true);
        assert_eq!(art.shapes.len(), 2);
        place(&mut art, VectorShape::filled(&[square(52.0, 52.0, 58.0, 58.0)], Rgba::BLACK), false, true);
        assert_eq!(art.shapes.len(), 3);
        place(&mut art, VectorShape::filled(&[square(52.0, 52.0, 58.0, 58.0)], Rgba::BLACK), false, false);
        assert_eq!(art.shapes.len(), 4);
        // behind goes to the bottom
        assert_eq!(place(&mut art, VectorShape::filled(&[square(0.0, 90.0, 5.0, 95.0)], Rgba::WHITE), true, true), 0);
    }

    #[test]
    fn the_eraser_cuts_fills_and_lines() {
        let mut art = VectorArt {
            shapes: vec![
                VectorShape::filled(&[square(0.0, 0.0, 30.0, 10.0)], Rgba::BLACK),
                VectorShape::stroked(
                    &[Vec2::new(0.0, 50.0), Vec2::new(30.0, 50.0)],
                    Rgba::BLACK,
                    4.0,
                    LineCap::Butt,
                    LineJoin::Miter,
                ),
                VectorShape::filled(&[square(80.0, 80.0, 90.0, 90.0)], Rgba::BLACK),
            ],
        };
        let cut = square(10.0, -5.0, 20.0, 60.0);
        assert!(erase(&mut art, &[cut], 0.2));
        // the fill is two pieces now, the line two pieces of the same width, the far shape untouched
        assert_eq!(art.shapes.len(), 3);
        let r = art.render(100, 100);
        assert_eq!(r.pixel(15, 5)[3], 0);
        assert_eq!(r.pixel(5, 5)[3], 255);
        assert_eq!(r.pixel(15, 50)[3], 0);
        assert_eq!(r.pixel(25, 50)[3], 255);
        assert_eq!(art.shapes[1].subpaths.len(), 2);
        assert_eq!(art.shapes[1].stroke_width, 4.0);
        // erasing all of a shape removes it; erasing nothing changes nothing
        assert!(erase(&mut art, &[square(70.0, 70.0, 100.0, 100.0)], 0.2));
        assert_eq!(art.shapes.len(), 2);
        assert!(!erase(&mut art, &[square(200.0, 200.0, 210.0, 210.0)], 0.2));
        let blob = outline(&[Knot::new(0.0, 0.0, 60.0)], LineCap::Round, LineJoin::Round);
        assert!(erase(&mut art, &[blob], 0.2));
        assert!(art.shapes.iter().all(|s| !s.subpaths.is_empty()));
    }

    #[test]
    fn taps_recolour_a_shape_or_its_connected_shapes_of_one_colour() {
        let red = Rgba::new(1.0, 0.0, 0.0, 1.0);
        let art = VectorArt {
            shapes: vec![
                VectorShape::filled(&[square(0.0, 0.0, 10.0, 10.0)], red),
                VectorShape::filled(&[square(10.0, 0.0, 20.0, 10.0)], red),
                VectorShape::filled(&[square(20.0, 0.0, 30.0, 10.0)], Rgba::BLACK),
                VectorShape::filled(&[square(40.0, 0.0, 50.0, 10.0)], red),
            ],
        };
        assert_eq!(recolour_reach(&art, 0, true), vec![0, 1]);
        assert_eq!(recolour_reach(&art, 0, false), vec![0]);
        let mut s = art.shapes[2].clone();
        assert!(recolour(&mut s, red));
        assert!(!recolour(&mut s, red));
        let mut line = ring(0.0, 0.0, 5.0, 5.0, 2.0);
        assert!(recolour(&mut line, red));
        assert_eq!(line.stroke, Paint::Colour(red));
    }

    #[test]
    fn a_tap_inside_closed_lines_finds_their_area_and_an_open_one_none() {
        let art = VectorArt { shapes: vec![ring(10.0, 10.0, 60.0, 60.0, 4.0), ring(30.0, 30.0, 40.0, 40.0, 2.0)] };
        let (region, lowest) = enclosed(&art, Vec2::new(20.0, 20.0)).unwrap();
        assert_eq!(lowest, 0);
        // the area between the rings, the small ring's inside left out
        let fill = VectorShape::filled(&region, Rgba::BLACK);
        let r = VectorArt { shapes: vec![fill] }.render(100, 100);
        assert_eq!(r.pixel(20, 20)[3], 255);
        assert_eq!(r.pixel(35, 35)[3], 0);
        assert_eq!(r.pixel(80, 80)[3], 0);
        // inside the small ring
        let (small, lowest) = enclosed(&art, Vec2::new(35.0, 35.0)).unwrap();
        assert_eq!(lowest, 1);
        assert_eq!(small.len(), 1);
        // outside everything, or inside a line left open
        assert!(enclosed(&art, Vec2::new(90.0, 90.0)).is_none());
        let open = VectorArt {
            shapes: vec![VectorShape::stroked(
                &[Vec2::new(10.0, 10.0), Vec2::new(60.0, 10.0), Vec2::new(60.0, 60.0)],
                Rgba::BLACK,
                4.0,
                LineCap::Round,
                LineJoin::Round,
            )],
        };
        assert!(enclosed(&open, Vec2::new(40.0, 30.0)).is_none());
    }

    #[test]
    fn a_stroke_merged_into_a_shape_leaves_the_rest_of_it_as_it_was_drawn() {
        use crate::brush::stroke::{Colours, Sample, StrokeBuilder};
        use crate::brush::{BrushMode, BrushSettings};
        use crate::paint::{PaintMode, StrokePaint};
        // a vector shape brush that smooths its outlines as far as it goes: stamped without
        // spacing, hard-edged, 41 px wide
        let brush = BrushSettings {
            mode: BrushMode::VectorShape,
            spacing: 0.0,
            vector_smoothing: 1.0,
            anti_aliasing: false,
            ..BrushSettings::new_brush()
        };
        let (w, h) = (800u32, 400u32);
        // a stroke of it from one point to another, as the shape its stamps trace to
        let stroke = |from: Vec2, to: Vec2| {
            let ink = Colours { primary: Rgba::BLACK, secondary: Rgba::BLACK };
            let mut builder = StrokeBuilder::new(&brush, 41.0, ink, 1);
            let steps = from.distance(to).ceil().max(1.0) as usize;
            let mut dabs = Vec::new();
            for k in 0..=steps {
                let at = from.lerp(to, k as f32 / steps as f32);
                dabs.extend(builder.add(Sample::new(at.x, at.y, 1.0)));
            }
            dabs.extend(builder.finish());
            let mut stamped = Raster::new(w, h);
            let mut paint = StrokePaint::new(&Raster::new(w, h), Rgba::BLACK, 1.0, &brush, PaintMode::Paint);
            let rect = paint.add_dabs(&dabs);
            paint.apply(&mut stamped, rect);
            traced_shape(&stamped, Rgba::BLACK, brush.vector_smoothing).unwrap()
        };
        let mut art = VectorArt::default();
        place(&mut art, stroke(Vec2::new(100.0, 300.0), Vec2::new(700.0, 300.0)), false, true);
        let before = art.render(w, h);
        // five short strokes off its right half, each merged into it
        for k in 0..5 {
            let x = 250.0 + 90.0 * k as f32;
            let tick = stroke(Vec2::new(x, 300.0), Vec2::new(x + 20.0, 200.0 + 30.0 * k as f32));
            place(&mut art, tick, false, true);
        }
        assert_eq!(art.shapes.len(), 1);
        let after = art.render(w, h);
        // its left end, well away from them, is as it was drawn (two of them graze its edge, where
        // the outlines are joined by a close refit instead, under half a pixel off)
        let moved = (0..h)
            .flat_map(|y| (0..200u32).map(move |x| (x, y)))
            .filter(|&(x, y)| before.pixel(x, y)[3].abs_diff(after.pixel(x, y)[3]) > 64)
            .count();
        assert!(moved <= 32, "{moved} pixels of the first stroke's far end moved");
    }
}
