//! Remove Partial Vector Overlaps (Settings › Info): where the outlines of a vector layer's filled
//! shapes, or of a vector group's filled path layers, meet (crossing, one touching the other, or
//! the ends of a stretch two outlines share), each curve is cut so both outlines have a point
//! there, at the very same place. What shows doesn't change: a curve cut in two draws as it did.
//!
//! A layer is taken only as a whole: every shape of a vector layer (every path layer right inside
//! a group) unstroked or stroked with nothing that shows, its runs all closed and no corner
//! rounded; a group's path layers without keys. Outlines are cut where they meet another shape's
//! (never their own).

use crate::geom::Vec2;
use crate::groups;
use crate::project::{DrawingLayer, Project};

use super::path::{PathPoint, Subpath, flatten_all};
use super::{Paint, VectorShape};

/// How near (pixels) a meeting may be to a curve's end and leave the curve whole, and how near
/// (in the curve's own measure, 0..1) two cuts of one curve may come before they are one.
pub const MEET: f64 = 0.01;
/// How straight (pixels from its chord) a piece of curve must be to count as a line.
const FLAT: f64 = 1.0e-4;
/// How deep a pair of curves is halved before its pieces count as lines whatever they are.
const DEEPEST: u32 = 40;
/// Meetings of one pair of curves this near each other (pixels) are one.
const SAME_MEETING: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
struct P {
    x: f64,
    y: f64,
}

impl P {
    fn of(v: Vec2) -> P {
        P { x: f64::from(v.x), y: f64::from(v.y) }
    }

    fn vec2(self) -> Vec2 {
        Vec2::new(self.x as f32, self.y as f32)
    }

    fn sub(self, o: P) -> P {
        P { x: self.x - o.x, y: self.y - o.y }
    }

    fn add(self, o: P) -> P {
        P { x: self.x + o.x, y: self.y + o.y }
    }

    fn scale(self, k: f64) -> P {
        P { x: self.x * k, y: self.y * k }
    }

    fn lerp(self, o: P, t: f64) -> P {
        self.add(o.sub(self).scale(t))
    }

    fn cross(self, o: P) -> f64 {
        self.x * o.y - self.y * o.x
    }

    fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    fn distance(self, o: P) -> f64 {
        self.sub(o).length()
    }
}

/// A cubic curve: its start, its two handles and its end.
type Cubic = [P; 4];

fn at(c: &Cubic, t: f64) -> P {
    let [a, b, cc, d] = *c;
    let (ab, bc, cd) = (a.lerp(b, t), b.lerp(cc, t), cc.lerp(d, t));
    ab.lerp(bc, t).lerp(bc.lerp(cd, t), t)
}

/// The curve cut at `t`: the piece before and the piece after.
fn halves(c: &Cubic, t: f64) -> (Cubic, Cubic) {
    let [a, b, cc, d] = *c;
    let (ab, bc, cd) = (a.lerp(b, t), b.lerp(cc, t), cc.lerp(d, t));
    let (abc, bcd) = (ab.lerp(bc, t), bc.lerp(cd, t));
    let m = abc.lerp(bcd, t);
    ([a, ab, abc, m], [m, bcd, cd, d])
}

/// Its control points' box: left, top, right, bottom.
fn bounds(c: &Cubic) -> [f64; 4] {
    c.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |[x0, y0, x1, y1], p| {
        [x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)]
    })
}

fn boxes_meet(a: [f64; 4], b: [f64; 4], slack: f64) -> bool {
    a[0] <= b[2] + slack && b[0] <= a[2] + slack && a[1] <= b[3] + slack && b[1] <= a[3] + slack
}

/// How far its handles stray from its chord.
fn bend(c: &Cubic) -> f64 {
    let [a, b, cc, d] = *c;
    let chord = d.sub(a);
    let len = chord.length();
    if len < 1e-12 {
        return b.distance(a).max(cc.distance(a));
    }
    (chord.cross(b.sub(a)).abs() / len).max(chord.cross(cc.sub(a)).abs() / len)
}

/// The place on curve `c` nearest `p` (its measure and distance): the nearest of a run of samples,
/// then refined by halving the step round it.
fn nearest_on(c: &Cubic, p: P) -> (f64, f64) {
    const SAMPLES: usize = 64;
    let mut best = (0.0, at(c, 0.0).distance(p));
    for i in 1..=SAMPLES {
        let t = i as f64 / SAMPLES as f64;
        let d = at(c, t).distance(p);
        if d < best.1 {
            best = (t, d);
        }
    }
    let mut step = 1.0 / SAMPLES as f64;
    while step > 1e-12 {
        for t in [best.0 - step, best.0 + step] {
            let t = t.clamp(0.0, 1.0);
            let d = at(c, t).distance(p);
            if d < best.1 {
                best = (t, d);
            }
        }
        step /= 2.0;
    }
    best
}

/// One place two curves meet: where along each (0..1) and the point.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Meeting {
    ta: f64,
    tb: f64,
    at: P,
}

/// Where segment `a` crosses segment `b` (their places along each), none when they don't (or run
/// side by side).
fn segments_cross(a0: P, a1: P, b0: P, b1: P) -> Option<(f64, f64)> {
    let (da, db) = (a1.sub(a0), b1.sub(b0));
    let d = da.cross(db);
    let scale = da.length() * db.length();
    if scale <= 0.0 || d.abs() <= 1e-12 * scale {
        return None;
    }
    let w = b0.sub(a0);
    let s = w.cross(db) / d;
    let t = w.cross(da) / d;
    const EDGE: f64 = 1e-9;
    ((-EDGE..=1.0 + EDGE).contains(&s) && (-EDGE..=1.0 + EDGE).contains(&t))
        .then(|| (s.clamp(0.0, 1.0), t.clamp(0.0, 1.0)))
}

/// Where pieces `a` (from `ra.0` to `ra.1` of its curve) and `b` cross, halving them until each
/// is a line.
fn crossings(a: &Cubic, ra: (f64, f64), b: &Cubic, rb: (f64, f64), depth: u32, out: &mut Vec<Meeting>) {
    if !boxes_meet(bounds(a), bounds(b), 0.0) {
        return;
    }
    let (fa, fb) = (bend(a) <= FLAT, bend(b) <= FLAT);
    if (fa && fb) || depth >= DEEPEST {
        if let Some((s, t)) = segments_cross(a[0], a[3], b[0], b[3]) {
            out.push(Meeting { ta: ra.0 + s * (ra.1 - ra.0), tb: rb.0 + t * (rb.1 - rb.0), at: a[0].lerp(a[3], s) });
        }
        return;
    }
    // the less straight one (or the larger, both bent) is halved
    let ka = bend(a) * (1.0 + chord(a)) >= bend(b) * (1.0 + chord(b));
    if (ka && !fa) || fb {
        let (l, r) = halves(a, 0.5);
        let m = (ra.0 + ra.1) / 2.0;
        crossings(&l, (ra.0, m), b, rb, depth + 1, out);
        crossings(&r, (m, ra.1), b, rb, depth + 1, out);
    } else {
        let (l, r) = halves(b, 0.5);
        let m = (rb.0 + rb.1) / 2.0;
        crossings(a, ra, &l, (rb.0, m), depth + 1, out);
        crossings(a, ra, &r, (m, rb.1), depth + 1, out);
    }
}

fn chord(c: &Cubic) -> f64 {
    c[3].distance(c[0])
}

/// Everywhere curves `a` and `b` meet: where one's end lies on the other, where they cross, and
/// the ends of a stretch they share (then nothing between them).
fn meetings(a: &Cubic, b: &Cubic) -> Vec<Meeting> {
    if !boxes_meet(bounds(a), bounds(b), MEET) {
        return Vec::new();
    }
    // each end lying on the other curve
    let mut ends = Vec::new();
    for (t, p) in [(0.0, a[0]), (1.0, a[3])] {
        let (tb, d) = nearest_on(b, p);
        if d <= MEET {
            ends.push(Meeting { ta: t, tb, at: p });
        }
    }
    for (t, p) in [(0.0, b[0]), (1.0, b[3])] {
        let (ta, d) = nearest_on(a, p);
        if d <= MEET {
            ends.push(Meeting { ta, tb: t, at: p });
        }
    }
    let ends = distinct(ends);
    // two of them with the curves together between: a shared stretch, met only at its ends
    if ends.len() >= 2 {
        let (lo, hi) = ends.iter().fold((f64::MAX, f64::MIN), |(lo, hi), m| (lo.min(m.ta), hi.max(m.ta)));
        let together =
            hi - lo > MEET && [0.25, 0.5, 0.75].iter().all(|k| nearest_on(b, at(a, lo + (hi - lo) * k)).1 <= MEET);
        if together {
            return ends;
        }
    }
    let mut out = ends;
    crossings(a, (0.0, 1.0), b, (0.0, 1.0), 0, &mut out);
    distinct(out)
}

/// The meetings with those at the same place made one (the first kept).
fn distinct(list: Vec<Meeting>) -> Vec<Meeting> {
    let mut out: Vec<Meeting> = Vec::with_capacity(list.len());
    for m in list {
        if !out.iter().any(|o| o.at.distance(m.at) <= SAME_MEETING) {
            out.push(m);
        }
    }
    out
}

/// A closed run's curves (point to point, the last back to the first).
fn curves_of(sub: &Subpath) -> Vec<Cubic> {
    let n = sub.points.len();
    (0..n)
        .filter_map(|i| {
            let (a, b) = (sub.points.get(i)?, sub.points.get((i + 1) % n)?);
            Some([P::of(a.at), P::of(a.outward.unwrap_or(a.at)), P::of(b.inward.unwrap_or(b.at)), P::of(b.at)])
        })
        .collect()
}

/// A closed run of curves as points with their handles (none where a handle sits on its point).
fn points_of(curves: &[Cubic]) -> Vec<PathPoint> {
    let n = curves.len();
    (0..n)
        .filter_map(|k| {
            let c = curves.get(k)?;
            let before = curves.get((k + n - 1) % n)?;
            let at = c[0].vec2();
            let handle = |h: P| {
                let h = h.vec2();
                (h != at).then_some(h)
            };
            Some(PathPoint { at, inward: handle(before[2]), outward: handle(c[1]) })
        })
        .collect()
}

/// A curve cut at each of `cuts` (its measure and the point to cut at), in order; cuts nearer than
/// [`MEET`] to the one before (or to the end) left out. The pieces meet at the cut points exactly.
fn cut_curve(c: &Cubic, mut cuts: Vec<(f64, P)>) -> Vec<Cubic> {
    cuts.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut out = Vec::with_capacity(cuts.len() + 1);
    let mut rest = *c;
    // where the rest starts on the whole curve
    let mut from = 0.0;
    for (t, p) in cuts {
        if t - from <= MEET || 1.0 - t <= MEET {
            continue;
        }
        let (mut l, mut r) = halves(&rest, (t - from) / (1.0 - from));
        l[3] = p;
        r[0] = p;
        out.push(l);
        rest = r;
        from = t;
    }
    out.push(rest);
    out
}

/// The outlines of several shapes (each a list of closed runs), every curve cut where another
/// shape's curves meet it farther than [`MEET`] from its ends. None when nothing was cut.
pub fn cut_where_they_meet(items: &[Vec<Subpath>]) -> Option<Vec<Vec<Subpath>>> {
    // each shape's runs' curves, and each shape's box
    let curves: Vec<Vec<Vec<Cubic>>> = items
        .iter()
        .map(|subs| subs.iter().map(|s| if s.points.len() >= 2 { curves_of(s) } else { Vec::new() }).collect())
        .collect();
    let boxes: Vec<Option<[f64; 4]>> = curves
        .iter()
        .map(|subs| {
            subs.iter()
                .flatten()
                .map(bounds)
                .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
        })
        .collect();
    // the cuts each curve takes, by (shape, run, curve)
    let mut cuts: std::collections::BTreeMap<(usize, usize, usize), Vec<(f64, P)>> = Default::default();
    let curve_list = |i: usize| {
        curves
            .get(i)
            .into_iter()
            .flat_map(|subs| subs.iter().enumerate())
            .flat_map(|(s, list)| list.iter().enumerate().map(move |(k, c)| (s, k, c, bounds(c))))
            .collect::<Vec<_>>()
    };
    for i in 0..curves.len() {
        let Some(Some(bi)) = boxes.get(i) else { continue };
        let ci = curve_list(i);
        for j in i + 1..curves.len() {
            let Some(Some(bj)) = boxes.get(j) else { continue };
            if !boxes_meet(*bi, *bj, MEET) {
                continue;
            }
            let cj = curve_list(j);
            for &(sa, ka, a, ba) in &ci {
                for &(sb, kb, b, bb) in &cj {
                    if !boxes_meet(ba, bb, MEET) {
                        continue;
                    }
                    for m in meetings(a, b) {
                        if m.at.distance(a[0]) > MEET && m.at.distance(a[3]) > MEET {
                            cuts.entry((i, sa, ka)).or_default().push((m.ta, m.at));
                        }
                        if m.at.distance(b[0]) > MEET && m.at.distance(b[3]) > MEET {
                            cuts.entry((j, sb, kb)).or_default().push((m.tb, m.at));
                        }
                    }
                }
            }
        }
    }
    let mut changed = false;
    let out = items
        .iter()
        .enumerate()
        .map(|(i, subs)| {
            subs.iter()
                .enumerate()
                .map(|(s, sub)| {
                    let Some(list) = curves.get(i).and_then(|c| c.get(s)) else { return sub.clone() };
                    if !list.iter().enumerate().any(|(k, _)| cuts.contains_key(&(i, s, k))) {
                        return sub.clone();
                    }
                    let pieces: Vec<Cubic> = list
                        .iter()
                        .enumerate()
                        .flat_map(|(k, c)| match cuts.get(&(i, s, k)) {
                            Some(at) => cut_curve(c, at.clone()),
                            None => vec![*c],
                        })
                        .collect();
                    if pieces.len() > list.len() {
                        changed = true;
                    }
                    Subpath { points: points_of(&pieces), closed: true }
                })
                .collect()
        })
        .collect();
    changed.then_some(out)
}

/// How finely (pixels) an outline is flattened to tell whether a piece of curve lies inside it.
const INSIDE_FLATNESS: f32 = 0.01;
/// How near (pixels) the middle of a piece may come to the other outline before it counts as lying
/// along it: twice the flattening, so a piece any farther off is told inside or out for sure.
const ALONG: f64 = 2.0 * INSIDE_FLATNESS as f64;
/// How near (pixels) two pieces' ends must be to link: cuts put both at the very same place, and a
/// meeting left uncut lies within [`MEET`] of the curve's end.
const LINK: f64 = 2.0 * MEET;

/// Two shapes' outlines (closed runs, filled even-odd) joined into one, each keeping its own
/// curves: both cut where they meet, the pieces of each that lie outside the other kept and linked
/// end to end into closed runs. None when that can't be told for sure (an open run, a piece lying
/// along the other outline, more or fewer than two ends meeting at a point), for the caller to
/// join them another way.
pub fn joined(a: &[Subpath], b: &[Subpath]) -> Option<Vec<Subpath>> {
    if !a.iter().chain(b).all(|r| r.closed) {
        return None;
    }
    let items = [a.to_vec(), b.to_vec()];
    let cut = cut_where_they_meet(&items).unwrap_or_else(|| items.to_vec());
    let curves: Vec<Vec<Cubic>> =
        cut.iter().map(|subs| subs.iter().filter(|s| s.points.len() >= 2).flat_map(curves_of).collect()).collect();
    let outlines: Vec<Vec<Vec<Vec2>>> = items.iter().map(|subs| flatten_all(subs, INSIDE_FLATNESS)).collect();
    let mut kept = Vec::new();
    for (i, list) in curves.iter().enumerate() {
        let (Some(others), Some(other_outline)) = (curves.get(1 - i), outlines.get(1 - i)) else { return None };
        for c in list {
            // a piece that is only a point
            if bounds(c)[2] - bounds(c)[0] + bounds(c)[3] - bounds(c)[1] <= FLAT {
                continue;
            }
            let mid = at(c, 0.5);
            let spot = [mid.x, mid.y, mid.x, mid.y];
            // a piece lying along the other outline can't be told inside or out
            if others.iter().any(|o| boxes_meet(bounds(o), spot, ALONG) && nearest_on(o, mid).1 <= ALONG) {
                return None;
            }
            if !inside(other_outline, mid) {
                kept.push(*c);
            }
        }
    }
    linked(&kept)
}

/// Whether `p` is inside `outlines` filled even-odd.
fn inside(outlines: &[Vec<Vec2>], p: P) -> bool {
    let mut odd = false;
    for o in outlines {
        for (a, b) in o.iter().zip(o.iter().cycle().skip(1)) {
            let (a, b) = (P::of(*a), P::of(*b));
            if (a.y > p.y) != (b.y > p.y) && a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) > p.x {
                odd = !odd;
            }
        }
    }
    odd
}

/// Pieces of curve linked end to end into closed runs (a piece turned round where its far end is
/// the one that meets). None unless every end meets exactly one other piece's end.
fn linked(pieces: &[Cubic]) -> Option<Vec<Subpath>> {
    let mut used = vec![false; pieces.len()];
    let mut runs = Vec::new();
    for first in 0..pieces.len() {
        if used.get(first) != Some(&false) {
            continue;
        }
        let mut run: Vec<Cubic> = vec![*pieces.get(first)?];
        let mut here = first;
        if let Some(u) = used.get_mut(first) {
            *u = true;
        }
        loop {
            let end = run.last()?[3];
            let mut meets = pieces
                .iter()
                .enumerate()
                .filter(|&(j, c)| j != here && (c[0].distance(end) <= LINK || c[3].distance(end) <= LINK));
            let (Some((next, c)), None) = (meets.next(), meets.next()) else { return None };
            if next == first {
                if c[0].distance(end) > LINK {
                    return None;
                }
                break;
            }
            if used.get(next) != Some(&false) {
                return None;
            }
            if let Some(u) = used.get_mut(next) {
                *u = true;
            }
            let mut c = if c[0].distance(end) <= LINK { *c } else { [c[3], c[2], c[1], c[0]] };
            c[0] = end;
            run.push(c);
            here = next;
        }
        runs.push(Subpath { points: points_of(&run), closed: true });
    }
    Some(runs)
}

/// Whether a stroke of `paint`, `width` wide, shows anything (a colour or a gradient stop with
/// some alpha).
fn stroke_shows(paint: &Paint, width: f32) -> bool {
    if width.is_nan() || width <= 0.0 {
        return false;
    }
    match paint {
        Paint::None => false,
        Paint::Colour(c) => c.a > 0.0,
        Paint::Gradient(_) => paint.gradient().is_none_or(|g| g.stops.iter().any(|s| s.colour.a > 0.0)),
    }
}

/// Whether a path's kept corner radii (the file's flat list `[{s, p}, radius, …]`) round a corner.
fn rounds_a_corner(path_other: &serde_json::Map<String, serde_json::Value>) -> bool {
    path_other
        .get("r")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|r| r.iter().skip(1).step_by(2).any(|v| v.as_f64().is_some_and(|x| x > 0.0)))
}

/// Whether a shape's outline can be cut: no stroke that shows, every run closed.
fn takes_cuts(s: &VectorShape) -> bool {
    !stroke_shows(&s.stroke, s.stroke_width) && s.subpaths.iter().all(|r| r.closed)
}

/// A vector layer's shapes cut where they meet, if every one of them can be. Whether any was.
pub fn cut_vector_layer(l: &mut DrawingLayer) -> bool {
    let Some(art) = l.vector.as_mut() else { return false };
    if !art.shapes.iter().all(|s| takes_cuts(s) && !rounds_a_corner(&s.path_other)) {
        return false;
    }
    let items: Vec<Vec<Subpath>> = art.shapes.iter().map(|s| s.subpaths.clone()).collect();
    let Some(cut) = cut_where_they_meet(&items) else { return false };
    for (shape, subs) in art.shapes.iter_mut().zip(cut) {
        if shape.subpaths != subs {
            shape.subpaths = subs;
            // the radii that were there (none round) named points by their old places
            shape.path_other.remove("r");
        }
    }
    l.redraw();
    true
}

/// The path layers right inside group `g` of `layers` cut where they meet, if the group holds
/// path layers only (one at least), each without keys and able to be cut. Whether any was.
pub fn cut_group(layers: &mut [DrawingLayer], g: usize) -> bool {
    if !layers.get(g).is_some_and(DrawingLayer::is_group) {
        return false;
    }
    let end = groups::block_end(layers, g);
    let depth = layers.get(g).map_or(0, |l| l.depth);
    let Some(members) = layers.get(g + 1..end) else { return false };
    let fits = |l: &DrawingLayer| {
        l.depth == depth + 1
            && l.keyframes.is_empty()
            && l.path.as_ref().is_some_and(|p| takes_cuts(&p.shape) && !p.corners.values().any(|r| *r > 0.0))
    };
    if members.is_empty() || !members.iter().all(fits) {
        return false;
    }
    let items: Vec<Vec<Subpath>> =
        members.iter().map(|l| l.path.as_ref().map(|p| p.shape.subpaths.clone()).unwrap_or_default()).collect();
    let Some(cut) = cut_where_they_meet(&items) else { return false };
    let Some(members) = layers.get_mut(g + 1..end) else { return false };
    for (l, subs) in members.iter_mut().zip(cut) {
        let Some(p) = l.path.as_mut() else { continue };
        if p.shape.subpaths != subs {
            p.shape.subpaths = subs;
            p.corners.clear();
            l.redraw();
        }
    }
    true
}

/// Every scene and clip of `project` gone through: each vector layer and each group of path
/// layers cut where its outlines meet. How many layers and groups changed.
pub fn remove_partial_overlaps(project: &mut Project) -> usize {
    let clips = project.scenes.iter_mut().chain(project.symbols.iter_mut().map(|s| &mut *s.clip));
    let mut changed = 0;
    for d in clips.flat_map(|c| c.layers.iter_mut()).flat_map(|r| r.drawings.iter_mut()) {
        for i in 0..d.layers.len() {
            let kind = d.layers.get(i).map(|l| (l.is_vector(), l.is_group()));
            let done = match kind {
                Some((true, _)) => d.layers.get_mut(i).is_some_and(cut_vector_layer),
                Some((_, true)) => cut_group(&mut d.layers, i),
                _ => false,
            };
            changed += usize::from(done);
        }
    }
    changed
}

#[cfg(test)]
mod tests;
