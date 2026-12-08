//! Smooth curves fitted to runs of points: a vector brush's line through its stamps, and a stamped
//! stroke's traced outline.
//!
//! A run is fitted with cubic pieces, each through its run's first and last points with handles
//! put where the curve comes closest to the points between (least squares, each point taken as far
//! along the piece as it lies along the run, so unevenly spaced points fit as well as even ones).
//! A piece whose points stray, on average squared, more than the tolerance is cut at its middle
//! point and both halves fitted again; one of fewer than six points is taken as it comes. Then
//! where two pieces meet each handle is turned toward the line through the other, as far as it
//! goes (in steps) without the piece straying more than a few times the tolerance, so that the
//! curve flows on through its points; and last each piece's handles are lengthened or shortened
//! along the ways they now point until the curve comes as near its points as it can (each point
//! taken where the curve comes nearest it). An outline is first cut at its corners (where the way
//! it runs turns sharply over a few points, unlike the points round it), each part fitted on its
//! own, so corners stay sharp; one with none is fitted all round, flowing on where it closes.

use crate::geom::Vec2;
use crate::vector::path::{PathPoint, Subpath, cubic};

/// A piece of a fitted curve: from `a` to `b`, bent by the handles `c1` (leaving `a`) and `c2`
/// (coming into `b`); fitted to the run's points `first..=last`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub a: Vec2,
    pub c1: Vec2,
    pub c2: Vec2,
    pub b: Vec2,
    first: usize,
    last: usize,
}

/// How closely a run is fitted: a line through a vector brush's stamps closely (its handles turned
/// in fine steps, the pieces where they meet allowed to stray twice the tolerance), a traced
/// outline loosely (two steps, ten times).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Line,
    Outline,
}

impl Fit {
    /// How far a piece may stray while its handles turn where it meets the next, as a multiple of
    /// the tolerance.
    fn slack(self) -> f32 {
        match self {
            Fit::Line => 2.0,
            Fit::Outline => 10.0,
        }
    }

    /// How far each handle is turned toward the other's line where two pieces meet: the shares
    /// tried, the first that keeps the piece within its slack taken (none: the handle stays). The
    /// handle coming in first, then the one going out.
    fn shares(self, going_out: bool) -> Vec<f32> {
        let (start, step) = match (self, going_out) {
            (Fit::Line, false) => (1.0, 0.05),
            (Fit::Line, true) => (0.5, 0.05),
            (Fit::Outline, _) => (0.5, 0.25),
        };
        // from the start down to a quarter (a quarter itself tried once)
        let mut out = Vec::new();
        let mut k = 0u32;
        loop {
            let f = start - step * k as f32;
            if f < 0.25 - 1e-4 {
                break;
            }
            out.push(f.max(0.25));
            k += 1;
        }
        out
    }
}

/// A run's pieces shorter than this many points are taken as fitted.
const FEWEST_TO_CUT: usize = 6;
/// The most pieces one run is cut into (a run of noise at no tolerance).
const MOST_PIECES: usize = 1 << 16;
/// How many times a piece's points are moved to where its curve comes nearest them and its
/// handles' lengths fitted again.
const LENGTH_FITS: usize = 3;
/// Newton's steps toward the nearest place on a curve, from where a point was before.
const NEAREST_STEPS: usize = 2;

/// The pieces of a smooth curve through `pts` (an open run), straying from them on average
/// (squared) no more than `tolerance` (canvas pixels squared). None for fewer than two points.
pub fn fit(pts: &[Vec2], tolerance: f32, how: Fit) -> Vec<Piece> {
    fit_run(pts, tolerance, how, false)
}

/// The pieces fitted to `pts`; `round`: the run closes (its last point its first), and the last
/// piece flows on into the first as the others do into the next.
fn fit_run(pts: &[Vec2], tolerance: f32, how: Fit, round: bool) -> Vec<Piece> {
    let n = pts.len();
    if n < 2 || pts.iter().any(|p| !p.is_finite()) {
        return Vec::new();
    }
    let tolerance = if tolerance.is_finite() { tolerance.max(0.0) } else { 0.0 };
    let mut pieces = Vec::new();
    // the parts still to fit, the first part on top
    let mut todo = vec![(0usize, n - 1)];
    while let Some((first, last)) = todo.pop() {
        let Some(run) = pts.get(first..=last) else { continue };
        let piece = fit_piece(run, first, last);
        let count = last - first + 1;
        if count < FEWEST_TO_CUT || mean_stray(&piece, run) <= tolerance || pieces.len() + todo.len() >= MOST_PIECES {
            pieces.push(piece);
        } else {
            let middle = (first + last) / 2;
            todo.push((middle, last));
            todo.push((first, middle));
        }
    }
    smooth_joins(&mut pieces, pts, tolerance * how.slack(), how, round);
    for p in &mut pieces {
        if let Some(run) = pts.get(p.first..=p.last) {
            *p = fit_lengths(p, run);
        }
    }
    pieces
}

/// How far along the run each of its points lies (0 at the first, 1 at the last), by the straight
/// pieces between them; evenly when the run has no length.
fn along(run: &[Vec2]) -> Vec<f32> {
    let n = run.len();
    let mut out = Vec::with_capacity(n);
    let mut total = 0.0f32;
    let mut before: Option<Vec2> = None;
    for p in run {
        if let Some(q) = before {
            total += p.distance(q);
        }
        out.push(total);
        before = Some(*p);
    }
    if total > 1e-6 && total.is_finite() {
        out.iter_mut().for_each(|t| *t /= total);
    } else {
        let last = (n.max(2) - 1) as f32;
        out.iter_mut().enumerate().for_each(|(k, t)| *t = k as f32 / last);
    }
    out
}

/// The piece from the run's first point to its last fitted to the points between, each taken as
/// far along the piece as it lies along the run.
fn fit_piece(run: &[Vec2], first: usize, last: usize) -> Piece {
    fit_piece_at(run, &along(run), first, last)
}

/// The piece with its handles' lengths fitted again along the ways they point (as the joins left
/// them), each point taken where the curve comes nearest it (a few times over): the curve keeps
/// nearer its points and still flows on through each joint. As it was where that fails (a handle
/// on its point, too few points, a length that would turn back).
fn fit_lengths(p: &Piece, run: &[Vec2]) -> Piece {
    let (l1, l2) = (p.c1.distance(p.a), p.c2.distance(p.b));
    if run.len() < 4 || !(l1 > 1e-6 && l2 > 1e-6) {
        return *p;
    }
    let (w1, w2) = ((p.c1 - p.a) * (1.0 / l1), (p.c2 - p.b) * (1.0 / l2));
    let mut ts = along(run);
    let mut best = *p;
    for _ in 0..LENGTH_FITS {
        nearest(&best, run, &mut ts);
        // least squares for the two lengths, the ends and the ways held
        let (mut m11, mut m12, mut m22, mut v1, mut v2) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for (q, t) in run.iter().zip(&ts) {
            let t = f64::from(*t);
            let u = 1.0 - t;
            let (b0, b1, b2, b3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            // the point less what the ends put in, and what each length puts in per pixel
            let rx = f64::from(q.x) - (b0 + b1) * f64::from(p.a.x) - (b2 + b3) * f64::from(p.b.x);
            let ry = f64::from(q.y) - (b0 + b1) * f64::from(p.a.y) - (b2 + b3) * f64::from(p.b.y);
            let (ax, ay) = (b1 * f64::from(w1.x), b1 * f64::from(w1.y));
            let (bx, by) = (b2 * f64::from(w2.x), b2 * f64::from(w2.y));
            m11 += ax * ax + ay * ay;
            m12 += ax * bx + ay * by;
            m22 += bx * bx + by * by;
            v1 += ax * rx + ay * ry;
            v2 += bx * rx + by * ry;
        }
        let det = m11 * m22 - m12 * m12;
        if det.abs() < 1e-12 {
            break;
        }
        let (k1, k2) = ((m22 * v1 - m12 * v2) / det, (m11 * v2 - m12 * v1) / det);
        if !(k1 > 0.0 && k2 > 0.0 && k1.is_finite() && k2.is_finite()) {
            break;
        }
        best = Piece { c1: p.a + w1 * k1 as f32, c2: p.b + w2 * k2 as f32, ..*p };
    }
    best
}

/// Moves each of `ts` (how far along `p` each point of `run` is taken) toward where the curve comes
/// nearest that point.
fn nearest(p: &Piece, run: &[Vec2], ts: &mut [f32]) {
    // the curve's first and second derivatives' control points
    let (d0, d1, d2) = ((p.c1 - p.a) * 3.0, (p.c2 - p.c1) * 3.0, (p.b - p.c2) * 3.0);
    let (e0, e1) = ((d1 - d0) * 2.0, (d2 - d1) * 2.0);
    for (q, t) in run.iter().zip(ts.iter_mut()) {
        for _ in 0..NEAREST_STEPS {
            let u = 1.0 - *t;
            let off = cubic(p.a, p.c1, p.c2, p.b, *t) - *q;
            let speed = d0 * (u * u) + d1 * (2.0 * u * *t) + d2 * (*t * *t);
            let bend = e0 * u + e1 * *t;
            let slope = speed.dot(speed) + off.dot(bend);
            if slope.abs() > 1e-9 {
                let moved = *t - off.dot(speed) / slope;
                if moved.is_finite() {
                    *t = moved.clamp(0.0, 1.0);
                }
            }
        }
    }
}

/// The piece from the run's first point to its last, its handles fitted to the points between
/// taken `ts` along it.
fn fit_piece_at(run: &[Vec2], ts: &[f32], first: usize, last: usize) -> Piece {
    let (Some(&a), Some(&b)) = (run.first(), run.last()) else {
        return Piece { a: Vec2::ZERO, c1: Vec2::ZERO, c2: Vec2::ZERO, b: Vec2::ZERO, first, last };
    };
    let thirds = Piece { a, c1: a.lerp(b, 1.0 / 3.0), c2: a.lerp(b, 2.0 / 3.0), b, first, last };
    match run.len() {
        0..=2 => thirds,
        3 => {
            // both handles where the curve's middle lands on the middle point
            let m = run.get(1).copied().unwrap_or(a);
            let c = (m * 8.0 - a - b) * (1.0 / 6.0);
            Piece { a, c1: c, c2: c, b, first, last }
        }
        _ => {
            // least squares for the two handles, the ends held
            let (mut s11, mut s12, mut s22) = (0.0f64, 0.0f64, 0.0f64);
            let (mut r1, mut r2) = ((0.0f64, 0.0f64), (0.0f64, 0.0f64));
            for (p, t) in run.iter().zip(ts) {
                let t = f64::from(*t);
                let u = 1.0 - t;
                let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                let rx = f64::from(p.x) - w0 * f64::from(a.x) - w3 * f64::from(b.x);
                let ry = f64::from(p.y) - w0 * f64::from(a.y) - w3 * f64::from(b.y);
                s11 += w1 * w1;
                s12 += w1 * w2;
                s22 += w2 * w2;
                r1 = (r1.0 + w1 * rx, r1.1 + w1 * ry);
                r2 = (r2.0 + w2 * rx, r2.1 + w2 * ry);
            }
            let det = s11 * s22 - s12 * s12;
            if det.abs() < 1e-12 {
                return thirds;
            }
            let solve = |v1: f64, v2: f64| ((s22 * v1 - s12 * v2) / det, (s11 * v2 - s12 * v1) / det);
            let (c1x, c2x) = solve(r1.0, r2.0);
            let (c1y, c2y) = solve(r1.1, r2.1);
            let c1 = Vec2::new(c1x as f32, c1y as f32);
            let c2 = Vec2::new(c2x as f32, c2y as f32);
            if !c1.is_finite() || !c2.is_finite() {
                return thirds;
            }
            Piece { a, c1, c2, b, first, last }
        }
    }
}

/// How far, on average squared, the run's points lie from the piece's points as far along it as
/// they lie along the run (the sum over one less than the points; all of it for one point).
fn mean_stray(p: &Piece, run: &[Vec2]) -> f32 {
    let n = run.len();
    if n == 0 {
        return 0.0;
    }
    let sum: f32 = run
        .iter()
        .zip(along(run))
        .map(|(q, t)| {
            let d = cubic(p.a, p.c1, p.c2, p.b, t) - *q;
            d.dot(d)
        })
        .sum();
    if n < 2 { sum } else { sum / (n - 1) as f32 }
}

/// Where two pieces meet, each handle turned toward the line through the other (the handle into
/// the joint first, toward the line of the one leaving it; then the one leaving, toward the line
/// of the first as it was) as far as keeps its piece within `slack`; `round`: where the last
/// meets the first too.
fn smooth_joins(pieces: &mut [Piece], pts: &[Vec2], slack: f32, how: Fit, round: bool) {
    let n = pieces.len();
    let joints = if round && n >= 2 { n } else { n.saturating_sub(1) };
    for i in 0..joints {
        let next = (i + 1) % n;
        let (Some(&before), Some(&after)) = (pieces.get(i), pieces.get(next)) else { continue };
        let joint = before.b;
        let (into, out) = (joint - before.c2, joint - after.c1);
        let (into_len, out_len) = (into.length(), out.length());
        if !(into_len > 1e-6 && out_len > 1e-6) {
            continue;
        }
        let into_aim = joint + out * (into_len / out_len);
        let out_aim = joint + into * (out_len / into_len);
        let run_of = |p: &Piece| pts.get(p.first..=p.last).unwrap_or_default();
        for f in how.shares(false) {
            let mut tried = before;
            tried.c2 = before.c2.lerp(into_aim, f);
            if mean_stray(&tried, run_of(&before)) < slack {
                if let Some(p) = pieces.get_mut(i) {
                    *p = tried;
                }
                break;
            }
        }
        for f in how.shares(true) {
            let mut tried = after;
            tried.c1 = after.c1.lerp(out_aim, f);
            if mean_stray(&tried, run_of(&after)) < slack {
                if let Some(p) = pieces.get_mut(next) {
                    *p = tried;
                }
                break;
            }
        }
    }
}

/// A handle where it bends the curve (none where it lies on its point).
fn handle(at: Vec2, h: Vec2) -> Option<Vec2> {
    (h.distance(at) > 1e-4).then_some(h)
}

/// The pieces of an open run as its path's points: each piece's start with the handles round it,
/// the last piece's end.
pub fn open_points(pieces: &[Piece]) -> Vec<PathPoint> {
    let mut out: Vec<PathPoint> = Vec::with_capacity(pieces.len() + 1);
    let mut inward = None;
    for p in pieces {
        out.push(PathPoint { at: p.a, inward, outward: handle(p.a, p.c1) });
        inward = handle(p.b, p.c2);
    }
    if let Some(last) = pieces.last() {
        out.push(PathPoint { at: last.b, inward, outward: None });
    }
    out
}

/// The pieces of a closed run (the last ending where the first starts) as its path's points.
fn closed_points(pieces: &[Piece]) -> Vec<PathPoint> {
    let n = pieces.len();
    (0..n)
        .filter_map(|i| {
            let p = pieces.get(i)?;
            let before = pieces.get((i + n - 1) % n)?;
            Some(PathPoint { at: p.a, inward: handle(p.a, before.c2), outward: handle(p.a, p.c1) })
        })
        .collect()
}

/// A smooth open path through `pts` (a vector brush's stamps), fitted closely within `tolerance`.
/// One point stays a point.
pub fn fit_line(pts: &[Vec2], tolerance: f32) -> Vec<PathPoint> {
    if pts.len() == 1 {
        return pts.iter().map(|p| PathPoint::corner(p.x, p.y)).collect();
    }
    open_points(&fit(pts, tolerance, Fit::Line))
}

/// The cosine of the turn at point `i` of the closed run `pts` over `reach` points each way (1:
/// running straight on, -1: back on itself); none where a side has no length.
fn turn(pts: &[Vec2], i: usize, reach: usize) -> Option<f32> {
    let n = pts.len();
    if n == 0 {
        return None;
    }
    let at = |k: usize| pts.get(k % n).copied();
    let p = at(i)?;
    let before = p - at(i + n * (reach / n + 1) - reach)?;
    let after = at(i + reach)? - p;
    let (lb, la) = (before.length(), after.length());
    (lb > 1e-6 && la > 1e-6).then(|| before.dot(after) / (lb * la))
}

/// The corners of a closed run (indices, in order): where it turns by more than about 37° over four
/// points each way — at the sharpest point near — unless the turn over two points each way is
/// much the same at the points round it (a tight curve, not a corner). Looked for every point,
/// and on past a corner by seven.
pub fn corners(pts: &[Vec2]) -> Vec<usize> {
    const REACH: usize = 4;
    const NEAR: usize = 2;
    const SHARP: f32 = 0.8;
    const ALIKE: f32 = 0.1;
    let n = pts.len();
    let mut out: Vec<usize> = Vec::new();
    if n < 2 * REACH + 1 {
        return out;
    }
    let mut i = 0;
    while i < n {
        let Some(c) = turn(pts, i, REACH) else {
            i += 1;
            continue;
        };
        if c >= SHARP {
            i += 1;
            continue;
        }
        // the sharpest point within four each way
        let mut best = (c, i);
        for d in 0..=2 * REACH {
            let k = (i + n - REACH + d) % n;
            if let Some(ck) = turn(pts, k, REACH)
                && ck < best.0
            {
                best = (ck, k);
            }
        }
        let k = best.1;
        // how many points either way turn much as it does over two points each way
        let here = turn(pts, k, NEAR);
        let mut alike = 0;
        for dir in [1usize, n - 1] {
            for step in 1..=REACH {
                let j = (k + dir * step) % n;
                match (here, turn(pts, j, NEAR)) {
                    (Some(a), Some(b)) if (a - b).abs() <= ALIKE => alike += 1,
                    _ => break,
                }
            }
        }
        if alike < 3 && !out.contains(&k) {
            out.push(k);
        }
        i += 7;
    }
    out.sort_unstable();
    out
}

/// A traced outline (a closed run, points about a pixel apart) as a closed smooth path: cut at its
/// corners, each part fitted loosely within `tolerance` (the whole round from its first point when
/// it has none, flowing on where it closes).
pub fn fit_outline(pts: &[Vec2], tolerance: f32) -> Subpath {
    let n = pts.len();
    if n < 3 {
        return Subpath::polygon(pts);
    }
    let mut cuts = corners(pts);
    let round = cuts.is_empty();
    if round {
        cuts.push(0);
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for (j, &from) in cuts.iter().enumerate() {
        let to = cuts.get((j + 1) % cuts.len()).copied().unwrap_or(from);
        // the part from one corner round to the next (past the run's end and on from its start)
        let part: Vec<Vec2> = if from < to {
            pts.get(from..=to).map(<[Vec2]>::to_vec).unwrap_or_default()
        } else {
            pts.iter().skip(from).chain(pts.iter().take(to + 1)).copied().collect()
        };
        pieces.extend(fit_run(&part, tolerance, Fit::Outline, round));
    }
    if pieces.is_empty() {
        return Subpath::polygon(pts);
    }
    Subpath { points: closed_points(&pieces), closed: true }
}

/// A closed run of straight pieces (as boolean shapes come out) taken a pixel apart along it, its
/// corners kept, ready to fit as a traced outline.
pub fn resample(poly: &[Vec2], step: f32) -> Vec<Vec2> {
    let n = poly.len();
    let step = if step.is_finite() && step > 1e-3 { step } else { 1.0 };
    let mut out = Vec::new();
    for i in 0..n {
        let (Some(&a), Some(&b)) = (poly.get(i), poly.get((i + 1) % n)) else { continue };
        out.push(a);
        let len = a.distance(b);
        let parts = (len / step).round().clamp(1.0, 1.0e5) as usize;
        for k in 1..parts {
            out.push(a.lerp(b, k as f32 / parts as f32));
        }
    }
    out
}

#[cfg(test)]
mod tests;
