//! Shape Assist: a stroke whose pen rests at its end becomes the shape it looks like (a straight
//! line, a curve, a run of straight lines or an ellipse) and is drawn again as that shape. While
//! the pen stays down after that, the shape follows it.
//!
//! The pen's inputs carry where they fell on the canvas and on the screen: the tests that compare
//! a stroke with itself (how straight, how bent) work on the canvas, the ones with a set reach
//! (how still the pen rests, how far apart corners are, how near the end comes to the start) in
//! screen points.

use std::f32::consts::TAU;

use crate::geom::{Affine, Vec2};
use crate::vector::path::cubic;

/// The pen counts as resting while it stays this near (points) to where it rests.
pub const REST_REACH: f32 = 2.0;
/// A stroke is a straight line while it strays no further from the line between its ends than
/// this part of that line's length.
pub const LINE_STRAY: f32 = 0.1;
/// A curve bulges no further than this part of the line between its ends, and to one side (the
/// other side strays no further than [`LINE_STRAY`]).
pub const CURVE_BULGE: f32 = 0.4;
/// A curve's handles, at its middle, reach this part of the line between its ends each way.
pub const CURVE_HANDLE: f32 = 0.3;
/// A corner is where the way the stroke went in the inputs this many back turns from the way it
/// goes in as many ahead…
pub const CORNER_REACH: usize = 15;
/// …by enough that the turn's cosine falls more than this short of 1 (about 26°)…
pub const CORNER_TURN: f32 = 0.1;
/// …more than this far (points) from the corner before, and more than [`CORNER_REACH`] inputs on.
pub const CORNER_SPACING: f32 = 20.0;
/// Corners nearer each other than this part of the diagonal round them (but at most
/// [`CORNER_MERGE_MOST`] points) are one corner.
pub const CORNER_MERGE: f32 = 0.2;
pub const CORNER_MERGE_MOST: f32 = 60.0;
/// The most a run of straight lines may stray from the stroke, on average along it, as a part of
/// each line's length.
pub const POLYLINE_STRAY: f32 = 0.05;
/// A run of straight lines ending this near (points) to where it began is closed.
pub const CLOSE_REACH: f32 = 30.0;
/// The pen's pressure along the shape is the stroke's, evened over this many inputs each way.
pub const PRESSURE_REACH: usize = 15;
/// Inputs laid along each straight line, each half of a curve, and each full turn of an ellipse.
pub const LINE_STEPS: usize = 100;
pub const CURVE_STEPS: usize = 1000;
pub const ELLIPSE_STEPS: usize = 200;
/// A run of straight lines whose ends are nearer than this part of the diagonal round its corners
/// turns and scales about its middle as the pen moves (else about its first corner).
pub const FOLLOW_ABOUT_MIDDLE: f32 = 0.25;
/// The ellipse's angles are counted in steps of this many degrees.
const ANGLE_STEP: i32 = 5;

/// One input of the pen: where it fell on the canvas and on the screen, its pressure (0..1), how
/// it leaned (as [`crate::brush::stroke::Sample`] has it) and when (seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeInput {
    pub at: Vec2,
    pub screen: Vec2,
    pub pressure: f32,
    pub tilt: f32,
    pub orientation: f32,
    pub roll: f32,
    pub time: f64,
}

/// What a stroke turned into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    Line,
    Curve,
    Polyline,
    Ellipse,
}

/// An ellipse (or part of one): its middle, its axes (`a` along `axis`, an angle in radians, `b`
/// across), and the part drawn: from parameter `start` round `sweep` radians, the way the stroke
/// went (`forward`: the parameter growing).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipse {
    pub centre: Vec2,
    pub axis: f32,
    pub a: f32,
    pub b: f32,
    pub start: f32,
    pub sweep: f32,
    pub forward: bool,
    pub closed: bool,
}

impl Ellipse {
    fn frame(&self) -> (Vec2, Vec2) {
        let u = Vec2::new(self.axis.cos(), self.axis.sin());
        (u, Vec2::new(-u.y, u.x))
    }

    /// The point at parameter `t`.
    pub fn point(&self, t: f32) -> Vec2 {
        let (u, v) = self.frame();
        self.centre + u * (self.a * t.cos()) + v * (self.b * t.sin())
    }

    /// The parameter of the point on the ellipse in the direction of `p` from its middle.
    fn parameter_towards(&self, p: Vec2) -> f32 {
        let (u, v) = self.frame();
        let d = p - self.centre;
        let (x, y) = (d.dot(u) / self.a.max(1e-6), d.dot(v) / self.b.max(1e-6));
        let t = y.atan2(x);
        if t.is_finite() { t } else { 0.0 }
    }

    /// Its four ends of the axes: along the axis each way, then across each way.
    pub fn ends(&self) -> [Vec2; 4] {
        let (u, v) = self.frame();
        let c = self.centre;
        [c + u * self.a, c - u * self.a, c + v * self.b, c - v * self.b]
    }
}

/// The shape a stroke became.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub kind: ShapeKind,
    /// The points that place it: a line's ends; a curve's ends and middle; the corners of a run of
    /// straight lines (its ends among them); an ellipse's ends of the axes.
    pub controls: Vec<Vec2>,
    /// A curve's two halves (each a cubic's four points).
    pub halves: [[Vec2; 4]; 2],
    pub ellipse: Option<Ellipse>,
    /// A run of straight lines ends where it began.
    pub closed: bool,
    /// The inputs a line or a run of straight lines is laid between (a line's: its ends).
    corners: Vec<ShapeInput>,
    /// The last corner before a closed run was closed.
    pub unclosed_end: Vec2,
    /// The middle of the box round the stroke's inputs.
    pub middle: Vec2,
    /// The pressure along the stroke, by how far along it (evened), and its average.
    pressures: Vec<f32>,
    average: f32,
    first: ShapeInput,
    last: ShapeInput,
    /// Where the pen was when the shape last followed it.
    pen: ShapeInput,
}

/// Whether the pen rests at time `now`: its inputs from the last one back stay within
/// [`REST_REACH`] points (`unit` screen units a point) of the last one, one of them was more than
/// `delay` seconds before `now`, and the stroke went somewhere before that (the latest input
/// further off is its third or later).
pub fn rested(inputs: &[ShapeInput], now: f64, delay: f64, unit: f32) -> bool {
    let Some(last) = inputs.last() else { return false };
    let reach = REST_REACH * unit;
    let mut long_enough = false;
    for (i, input) in inputs.iter().enumerate().rev() {
        if input.screen.distance(last.screen) > reach {
            return i > 1 && long_enough;
        }
        if (now - input.time).abs() > delay {
            long_enough = true;
        }
    }
    // it never left where it rests: a dot, no shape
    false
}

/// The distance of `p` from the line through `a` and `b` (signed: positive to one side), or from
/// `a` when the two are one point.
fn stray(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let d = b - a;
    let len = d.length();
    if len <= 0.0 || !len.is_finite() {
        return p.distance(a);
    }
    d.cross(p - a) / len
}

/// The box round `points`: its smallest and largest corners.
fn bounds(points: impl Iterator<Item = Vec2>) -> Option<(Vec2, Vec2)> {
    points.fold(None, |b, p| match b {
        None => Some((p, p)),
        Some((lo, hi)) => Some((Vec2::new(lo.x.min(p.x), lo.y.min(p.y)), Vec2::new(hi.x.max(p.x), hi.y.max(p.y)))),
    })
}

/// The pen's pressure along a stroke, from its inputs and the screen length of each step to them
/// (`steps`, the first 0): spread over as many places as there are inputs by how far along the
/// stroke each was (gaps between places filled in a line), then evened over
/// [`PRESSURE_REACH`] places each way, each place in turn (the ones before it evened already).
fn pressure_along(inputs: &[ShapeInput], steps: &[f32]) -> Vec<f32> {
    let n = inputs.len();
    let mut out = vec![0.0f32; n];
    let total = steps.iter().map(|&d| f64::from(d)).sum::<f64>().max(1e-4);
    let last_place = n.saturating_sub(1);
    let (mut along, mut from) = (0.0f64, 0usize);
    for (input, &d) in inputs.iter().zip(steps) {
        along += f64::from(d);
        let place = ((along / total * last_place as f64) as usize).min(last_place);
        let gap = place.saturating_sub(from);
        if gap < 2 {
            if let Some(o) = out.get_mut(place) {
                *o = input.pressure;
            }
        } else {
            let was = out.get(from).copied().unwrap_or(0.0);
            for k in 0..=gap {
                let t = k as f32 / gap as f32;
                if let Some(o) = out.get_mut(from + k) {
                    *o = input.pressure * t + was * (1.0 - t);
                }
            }
        }
        from = place;
    }
    for i in 0..n {
        let lo = i.saturating_sub(PRESSURE_REACH);
        let hi = (i + PRESSURE_REACH).min(last_place);
        let (sum, count) = out.get(lo..=hi).map_or((0.0, 0.0), |w| (w.iter().sum::<f32>(), w.len() as f32));
        if let Some(o) = out.get_mut(i) {
            *o = sum / count.max(1e-5);
        }
    }
    out
}

/// The pressure `along` (0..1) the pressures, or `otherwise` past them.
fn pressure_at(pressures: &[f32], along: f32, otherwise: f32) -> f32 {
    let place = along * pressures.len().saturating_sub(1) as f32;
    if !place.is_finite() || place < 0.0 {
        return otherwise;
    }
    pressures.get(place as usize).copied().unwrap_or(otherwise)
}

/// The corners of a stroke (by input): see [`CORNER_REACH`], [`CORNER_TURN`] and
/// [`CORNER_SPACING`].
fn corners(inputs: &[ShapeInput], unit: f32) -> Vec<usize> {
    let n = inputs.len();
    let mut out: Vec<usize> = Vec::new();
    let mut since = 0usize;
    for i in (CORNER_REACH..n).take_while(|&i| i + CORNER_REACH + 1 < n) {
        let (Some(back), Some(here), Some(ahead)) =
            (inputs.get(i - CORNER_REACH), inputs.get(i), inputs.get(i + CORNER_REACH))
        else {
            continue;
        };
        let (went, goes) = (here.at - back.at, ahead.at - here.at);
        if went == Vec2::ZERO || goes == Vec2::ZERO || i <= since + CORNER_REACH {
            continue;
        }
        let cos = went.dot(goes) / (went.length() * goes.length());
        let apart = out
            .last()
            .and_then(|&c| inputs.get(c))
            .is_none_or(|c| c.screen.distance(here.screen) > CORNER_SPACING * unit);
        if (cos - 1.0).abs() > CORNER_TURN && apart {
            out.push(i);
            since = i;
        }
    }
    out
}

/// Which way, and how far round, the stroke goes about `centre`: every point along it (a step of
/// two pixels, at most a hundred a step) counted into the [`ANGLE_STEP`]-degree slice of the turn
/// it lies in, slices skipped by a jump of under a quarter turn counted too. Returns whether every
/// slice was reached, and whether the stroke went from slice to slice upward more often than down.
fn coverage(inputs: &[ShapeInput], centre: Vec2) -> (bool, bool) {
    let slices = (360 / ANGLE_STEP) as usize;
    let mut reached = vec![false; slices];
    let mut mark = |deg: i32| {
        if let Some(r) = reached.get_mut((deg.rem_euclid(360) / ANGLE_STEP) as usize) {
            *r = true;
        }
    };
    let slice_of = |p: Vec2| -> i32 {
        let deg = (p.y - centre.y).atan2(p.x - centre.x).to_degrees();
        let deg = if deg.is_finite() { deg as i32 } else { 0 };
        ((deg / ANGLE_STEP) * ANGLE_STEP).rem_euclid(360)
    };
    let (mut was, mut up, mut down) = (None::<i32>, 0usize, 0usize);
    for pair in inputs.windows(2) {
        let [p, q] = pair else { continue };
        let len = p.at.distance(q.at);
        let step = if len < 2.0 { 1.0 } else { (2.0 / len).max(0.01) };
        let count = (1.0 / step).ceil() as usize;
        for k in 0..=count {
            let t = (k as f32 * step).min(1.0);
            let s = slice_of(p.at.lerp(q.at, t));
            mark(s);
            if let Some(w) = was
                && w != s
            {
                if s > w {
                    up += 1;
                } else {
                    down += 1;
                }
                let jump = (s - w).abs();
                if (6..90).contains(&jump) {
                    let dir = if s > w { 1 } else { -1 };
                    let mut d = w;
                    while d != s {
                        mark(d);
                        d += dir;
                    }
                }
            }
            was = Some(s);
            if t >= 1.0 {
                break;
            }
        }
    }
    (reached.iter().all(|&r| r), up > down)
}

/// The ellipse round a stroke: its middle the middle of the box round the stroke, its long axis
/// out to the input furthest from there, its short one as long as the nearest input is near; drawn
/// from the first input round to the last the way the stroke went, or all the way round when the
/// stroke went round every side.
fn fit_ellipse(inputs: &[ShapeInput], middle: Vec2) -> Option<Ellipse> {
    let first = inputs.first()?;
    let last = inputs.last()?;
    let (mut far, mut a, mut b) = (first.at, first.at.distance(middle), first.at.distance(middle));
    for input in inputs {
        let d = input.at.distance(middle);
        if d > a {
            (far, a) = (input.at, d);
        }
        b = b.min(d);
    }
    let dir = (far - middle).normalized_or(Vec2::new(1.0, 0.0));
    let (closed, forward) = coverage(inputs, middle);
    let mut e = Ellipse { centre: middle, axis: dir.y.atan2(dir.x), a, b, start: 0.0, sweep: TAU, forward, closed };
    e.start = e.parameter_towards(first.at);
    if !closed {
        let end = e.parameter_towards(last.at);
        e.sweep = if forward {
            if end >= e.start { end - e.start } else { end + TAU - e.start }
        } else if e.start < end {
            e.start + TAU - end
        } else {
            e.start - end
        };
    }
    Some(e)
}

/// Turns and scales `p` about `pivot` as the move from `from` to `to` turns and scales about it.
fn follow_point(p: Vec2, pivot: Vec2, from: Vec2, to: Vec2) -> Vec2 {
    let (a, b) = (from - pivot, to - pivot);
    let scale = b.length() / a.length().max(1e-7);
    let turn = b.y.atan2(b.x) - a.y.atan2(a.x);
    let m = Affine::translate(Vec2::ZERO - pivot)
        .then(Affine::rotate(turn))
        .then(Affine::scale(scale))
        .then(Affine::translate(pivot));
    let q = m.apply(p);
    if q.is_finite() { q } else { p }
}

/// The shape a stroke's inputs look like, if any (`unit` screen units a point). Tried in turn: a straight line; a curve; a run of straight lines
/// between its corners (when it has corners and the lines stray little from it); an ellipse.
pub fn recognise(inputs: &[ShapeInput], unit: f32) -> Option<Shape> {
    let (first, last) = (*inputs.first()?, *inputs.last()?);
    if inputs.len() < 2 {
        return None;
    }
    let n = inputs.len();
    let chord = first.at.distance(last.at);
    let steps: Vec<f32> = std::iter::once(0.0)
        .chain(inputs.windows(2).map(|w| match w {
            [p, q] => p.screen.distance(q.screen),
            _ => 0.0,
        }))
        .collect();
    let length = steps.iter().map(|&d| f64::from(d)).sum::<f64>();
    // the input halfway along, by how far each step went
    let weighted = steps.iter().enumerate().map(|(i, &d)| f64::from(d) * i as f64).sum::<f64>();
    let middle_input = weighted / length.max(1e-4);
    let (mut most_one_side, mut most_other) = (0.0f32, 0.0f32);
    let mut straight = true;
    for input in inputs {
        let s = stray(input.at, first.at, last.at);
        if s >= 0.0 {
            most_one_side = most_one_side.max(s);
        } else {
            most_other = most_other.max(-s);
        }
        if s.abs() > LINE_STRAY * chord {
            straight = false;
        }
    }
    let pressures = pressure_along(inputs, &steps);
    let average = inputs.iter().map(|i| i.pressure).sum::<f32>() / n as f32;
    let middle = bounds(inputs.iter().map(|i| i.at)).map_or(first.at, |(lo, hi)| lo.lerp(hi, 0.5));
    let mut shape = Shape {
        kind: ShapeKind::Line,
        controls: vec![first.at, last.at],
        halves: [[first.at; 4]; 2],
        ellipse: None,
        closed: false,
        corners: vec![first, last],
        unclosed_end: last.at,
        middle,
        pressures,
        average,
        first,
        last,
        pen: last,
    };
    if straight {
        return Some(shape);
    }
    if most_one_side.max(most_other) < CURVE_BULGE * chord
        && chord > 0.0
        && most_one_side.min(most_other) < LINE_STRAY * chord
    {
        let m = if middle_input < 1.0 { 0 } else { (middle_input as usize).min(n - 1) };
        let mid = inputs.get(m).map_or(first.at, |i| i.at);
        let handle = (last.at - first.at).normalized_or(Vec2::ZERO) * (CURVE_HANDLE * chord);
        shape.kind = ShapeKind::Curve;
        shape.controls = vec![first.at, mid, last.at];
        shape.halves = [[first.at, first.at, mid - handle, mid], [mid, mid + handle, last.at, last.at]];
        return Some(shape);
    }
    let found = corners(inputs, unit);
    if !found.is_empty()
        && let Some(run) = polyline(inputs, &found, &steps, length, unit)
    {
        shape.kind = ShapeKind::Polyline;
        shape.controls = run.corners.iter().map(|p| p.at).collect();
        shape.corners = run.corners;
        shape.closed = run.closed;
        shape.unclosed_end = run.unclosed_end;
        return Some(shape);
    }
    shape.ellipse = Some(fit_ellipse(inputs, middle)?);
    shape.kind = ShapeKind::Ellipse;
    shape.controls = shape.ellipse.map(|e| e.ends().to_vec()).unwrap_or_default();
    Some(shape)
}

/// A run of straight lines: its corners (its ends among them), whether it is closed, and its last
/// corner before it was.
struct Run {
    corners: Vec<ShapeInput>,
    closed: bool,
    unclosed_end: Vec2,
}

/// The run of straight lines through the stroke's corners (`found`, by input), its ends among
/// them, if it strays little enough from the stroke (`steps`: each input's screen step from the
/// one before, `length` their sum).
fn polyline(inputs: &[ShapeInput], found: &[usize], steps: &[f32], length: f64, unit: f32) -> Option<Run> {
    let n = inputs.len();
    let mut at: Vec<usize> = std::iter::once(0).chain(found.iter().copied()).chain(std::iter::once(n - 1)).collect();
    let mut pts: Vec<ShapeInput> = at.iter().filter_map(|&i| inputs.get(i).copied()).collect();
    // corners near each other are one, halfway between them (the stroke's ends stay put)
    let (lo, hi) = bounds(pts.iter().map(|p| p.screen))?;
    let near = (lo.distance(hi) * CORNER_MERGE).min(CORNER_MERGE_MOST * unit);
    let mut gone = Vec::new();
    for k in 0..pts.len().saturating_sub(1) {
        let (Some(&p), Some(&q)) = (pts.get(k), pts.get(k + 1)) else { continue };
        if p.screen.distance(q.screen) < near {
            gone.push(k + 1);
            if k + 1 > 1
                && k + 2 < pts.len()
                && let Some(c) = pts.get_mut(k)
            {
                c.at = p.at.lerp(q.at, 0.5);
                c.screen = p.screen.lerp(q.screen, 0.5);
            }
        }
    }
    for &k in gone.iter().rev() {
        if k < pts.len() {
            pts.remove(k);
            at.remove(k);
        }
    }
    if pts.len() < 2 {
        return None;
    }
    // how far the lines stray from the stroke, on average along it, as a part of each line
    let mut strays = 0.0f64;
    for (span, ends) in pts.windows(2).zip(at.windows(2)) {
        let ([p, q], [i0, i1]) = (span, ends) else { continue };
        let line = f64::from(p.at.distance(q.at).max(1e-5));
        for i in *i0..*i1 {
            let (Some(input), Some(&d)) = (inputs.get(i), steps.get(i)) else { continue };
            strays += f64::from(d) * f64::from(stray(input.at, p.at, q.at).abs()) / line;
        }
    }
    if strays / length.max(1e-4) >= f64::from(POLYLINE_STRAY) {
        return None;
    }
    let start = *pts.first()?;
    let end = pts.last_mut()?;
    let unclosed_end = end.at;
    let closed = start.screen.distance(end.screen) < CLOSE_REACH * unit;
    if closed {
        end.at = start.at;
        end.screen = start.screen;
    }
    Some(Run { corners: pts, closed, unclosed_end })
}

impl Shape {
    /// The inputs the shape is drawn with (`to_screen` maps the canvas to the screen): along each
    /// straight line [`LINE_STEPS`] + 1, along each half of a curve [`CURVE_STEPS`] (the second
    /// with its end), round an ellipse [`ELLIPSE_STEPS`] a full turn (with its end). The pen's
    /// pressure goes along with the stroke's (evened), its lean as it last leaned.
    pub fn inputs(&self, to_screen: Affine) -> Vec<ShapeInput> {
        let lean = |at: Vec2, pressure: f32, time: f64| ShapeInput {
            at,
            screen: to_screen.apply(at),
            pressure,
            tilt: self.last.tilt,
            orientation: self.last.orientation,
            roll: 0.0,
            time,
        };
        let lerp_time = |t: f64| self.first.time + (self.last.time - self.first.time) * t;
        match self.kind {
            ShapeKind::Line => self.along_lines(1.0, to_screen),
            ShapeKind::Polyline => self.along_lines(self.average, to_screen),
            ShapeKind::Curve => {
                let mut out = Vec::with_capacity(2 * CURVE_STEPS + 1);
                let n = self.pressures.len();
                for (half, h) in self.halves.iter().enumerate() {
                    let steps = if half == 0 { CURVE_STEPS } else { CURVE_STEPS + 1 };
                    for k in 0..steps {
                        let t = k as f32 / CURVE_STEPS as f32;
                        // each half takes its half of the pressures
                        let place = (half * n + (t * n.saturating_sub(1) as f32) as usize) / 2;
                        let pressure = self.pressures.get(place).copied().unwrap_or(self.average);
                        let time = lerp_time((f64::from(t) + half as f64) * 0.5);
                        out.push(lean(cubic(h[0], h[1], h[2], h[3], t), pressure, time));
                    }
                }
                out
            }
            ShapeKind::Ellipse => {
                let Some(e) = self.ellipse else { return Vec::new() };
                let step = TAU / ELLIPSE_STEPS as f32;
                let count = (e.sweep / step - 1e-3).ceil().max(0.0) as usize;
                let sweep = e.sweep.max(0.001);
                (0..=count)
                    .map(|k| {
                        let turn = (k as f32 * step).min(e.sweep);
                        let along = (turn / sweep).min(1.0);
                        let otherwise = self.first.pressure + (self.last.pressure - self.first.pressure) * along;
                        let pressure = pressure_at(&self.pressures, along, otherwise);
                        let t = e.start + if e.forward { turn } else { -turn };
                        lean(e.point(t), pressure, lerp_time(f64::from(turn / sweep)))
                    })
                    .collect()
            }
        }
    }

    /// Inputs along the straight lines between the corners, [`LINE_STEPS`] + 1 a line, the
    /// pressure by how far along all of them (`otherwise` past the stroke's own).
    fn along_lines(&self, otherwise: f32, to_screen: Affine) -> Vec<ShapeInput> {
        let total = self
            .corners
            .windows(2)
            .map(|w| w.first().zip(w.get(1)).map_or(0.0, |(p, q)| p.at.distance(q.at)))
            .sum::<f32>()
            .max(1e-5);
        let count = self.corners.len() as f64;
        let mut out = Vec::with_capacity(self.corners.len().saturating_sub(1) * (LINE_STEPS + 1));
        let mut before = 0.0f32;
        for (j, w) in self.corners.windows(2).enumerate() {
            let [p, q] = w else { continue };
            let len = p.at.distance(q.at);
            for k in 0..=LINE_STEPS {
                let t = k as f32 / LINE_STEPS as f32;
                let at = p.at.lerp(q.at, t);
                let time_t = (j as f64 + f64::from(t)) / count;
                out.push(ShapeInput {
                    at,
                    screen: to_screen.apply(at),
                    pressure: pressure_at(&self.pressures, (before + len * t) / total, otherwise),
                    tilt: p.tilt,
                    orientation: p.orientation,
                    roll: 0.0,
                    time: p.time + (q.time - p.time) * time_t,
                });
            }
            before += len;
        }
        out
    }

    /// Point `k` of those that place it ([`Shape::controls`]) moved to canvas point `to`, the rest
    /// staying: a line's end or a run's corner goes there (a closed run's first corner its last
    /// too); a curve's end turns and scales the curve about its other end, its middle moves the
    /// middle and the handles round it along; an ellipse's end of an axis sets that axis's length
    /// (its direction kept). False when there is no such point.
    pub fn move_control(&mut self, k: usize, to: Vec2) -> bool {
        if !to.is_finite() || k >= self.controls.len() {
            return false;
        }
        match self.kind {
            ShapeKind::Line | ShapeKind::Polyline => {
                let last = self.corners.len().saturating_sub(1);
                // a closed run's first corner is its last too
                let both = self.closed && (k == 0 || k == last);
                for (j, c) in self.corners.iter_mut().enumerate() {
                    if j == k || (both && (j == 0 || j == last)) {
                        c.at = to;
                    }
                }
                if k == last && !self.closed {
                    self.unclosed_end = to;
                }
                self.controls = self.corners.iter().map(|c| c.at).collect();
            }
            ShapeKind::Curve => {
                let (start, middle, end) = (self.halves[0][0], self.halves[1][0], self.halves[1][3]);
                match k {
                    1 => {
                        let d = to - middle;
                        // the first half's end and its handle in, the second's start and its handle out
                        for (half, from) in [(0, 2), (1, 0)] {
                            if let Some(h) = self.halves.get_mut(half) {
                                for p in h.iter_mut().skip(from).take(2) {
                                    *p = *p + d;
                                }
                            }
                        }
                    }
                    _ => {
                        let (pivot, from) = if k == 0 { (end, start) } else { (start, end) };
                        for h in &mut self.halves {
                            for p in h.iter_mut() {
                                *p = follow_point(*p, pivot, from, to);
                            }
                        }
                    }
                }
                self.controls = vec![self.halves[0][0], self.halves[1][0], self.halves[1][3]];
            }
            ShapeKind::Ellipse => {
                let Some(e) = self.ellipse.as_mut() else { return false };
                let (u, v) = e.frame();
                let d = to - e.centre;
                let reach = if k < 2 { d.dot(u).abs() } else { d.dot(v).abs() };
                if reach.is_finite() && reach > 0.0 {
                    if k < 2 {
                        e.a = reach;
                    } else {
                        e.b = reach;
                    }
                }
                self.controls = e.ends().to_vec();
            }
        }
        true
    }

    /// Where the pen was when the shape last followed it (or when it was found).
    pub fn pen(&self) -> ShapeInput {
        self.pen
    }

    /// The pen, still down, moved on to `pen` (`round`: a second finger is down): a line's end
    /// goes with it; a curve turns and scales about its start, an ellipse about its middle (made
    /// a circle through the pen with `round`), and a run of straight lines about its first corner
    /// (about its middle when it ends near where it began), as the pen's move turns and scales
    /// about there.
    pub fn follow(&mut self, pen: ShapeInput, round: bool) {
        if !pen.at.is_finite() {
            return;
        }
        match self.kind {
            ShapeKind::Line => {
                if let Some(end) = self.corners.last_mut() {
                    *end = pen;
                }
                if let Some(c) = self.controls.last_mut() {
                    *c = pen.at;
                }
            }
            ShapeKind::Curve => {
                let (pivot, from) = (self.halves[0][0], self.halves[1][3]);
                for h in &mut self.halves {
                    for p in h.iter_mut() {
                        *p = follow_point(*p, pivot, from, pen.at);
                    }
                }
                self.controls = vec![pivot, self.halves[1][0], self.halves[1][3]];
            }
            ShapeKind::Polyline => {
                let (Some(first), Some(end)) = (self.corners.first().map(|c| c.at), self.corners.last().map(|c| c.at))
                else {
                    return;
                };
                let diagonal = bounds(self.corners.iter().map(|c| c.at)).map_or(0.0, |(lo, hi)| lo.distance(hi));
                let pivot = if first.distance(end) < FOLLOW_ABOUT_MIDDLE * diagonal { self.middle } else { first };
                for c in &mut self.corners {
                    c.at = follow_point(c.at, pivot, end, pen.at);
                }
                self.unclosed_end = follow_point(self.unclosed_end, pivot, end, pen.at);
                self.controls = self.corners.iter().map(|c| c.at).collect();
            }
            ShapeKind::Ellipse => {
                let Some(e) = self.ellipse.as_mut() else { return };
                let (from, c) = (self.pen.at, e.centre);
                let (a, b) = (from - c, pen.at - c);
                let scale = b.length() / a.length().max(1e-7);
                let turn = b.y.atan2(b.x) - a.y.atan2(a.x);
                if scale.is_finite() && turn.is_finite() {
                    e.axis += turn;
                    e.a *= scale;
                    e.b *= scale;
                }
                if round {
                    let r = b.length();
                    e.a = r;
                    e.b = r;
                }
                self.controls = e.ends().to_vec();
            }
        }
        self.pen = pen;
        self.last = ShapeInput { at: self.last.at, ..pen };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inputs along `points` (canvas = screen, one a hundredth of a second apart), pressure 0.5.
    fn inputs(points: &[Vec2]) -> Vec<ShapeInput> {
        points
            .iter()
            .enumerate()
            .map(|(i, &p)| ShapeInput {
                at: p,
                screen: p,
                pressure: 0.5,
                tilt: 0.2,
                orientation: 0.1,
                roll: 0.3,
                time: i as f64 * 0.01,
            })
            .collect()
    }

    /// Points from `a` to `b`, `n` steps (both ends).
    fn run(a: Vec2, b: Vec2, n: usize) -> Vec<Vec2> {
        (0..=n).map(|k| a.lerp(b, k as f32 / n as f32)).collect()
    }

    /// Points round a circle about `c` of radius `r`, from angle `from` by `turn` radians, `n` steps.
    fn arc(c: Vec2, r: f32, from: f32, turn: f32, n: usize) -> Vec<Vec2> {
        (0..=n)
            .map(|k| {
                let t = from + turn * k as f32 / n as f32;
                c + Vec2::new(t.cos(), t.sin()) * r
            })
            .collect()
    }

    /// Points along straight lines through `corners`, `each` steps a line.
    fn lines_through(corners: &[Vec2], each: usize) -> Vec<Vec2> {
        let mut out = vec![corners[0]];
        for w in corners.windows(2) {
            out.extend(run(w[0], w[1], each).into_iter().skip(1));
        }
        out
    }

    fn oval() -> Vec<Vec2> {
        (0..=200).map(|k| k as f32 / 200.0 * TAU * 1.02).map(|t| Vec2::new(150.0 * t.cos(), 60.0 * t.sin())).collect()
    }

    fn bow() -> Vec<Vec2> {
        (0..=100)
            .map(|k| {
                let t = k as f32 / 100.0;
                Vec2::new(200.0 * t, 50.0 * (std::f32::consts::PI * t).sin())
            })
            .collect()
    }

    fn steps_of(ins: &[ShapeInput]) -> Vec<f32> {
        std::iter::once(0.0).chain(ins.windows(2).map(|w| w[0].screen.distance(w[1].screen))).collect()
    }

    fn near(a: Vec2, b: Vec2, within: f32) -> bool {
        a.distance(b) <= within
    }

    fn pen(at: Vec2) -> ShapeInput {
        ShapeInput { at, screen: at, pressure: 0.5, tilt: 0.2, orientation: 0.1, roll: 0.0, time: 9.0 }
    }

    #[test]
    fn a_stroke_that_strays_a_tenth_of_its_length_at_most_is_a_line_between_its_ends() {
        let mut pts = run(Vec2::new(10.0, 10.0), Vec2::new(210.0, 10.0), 100);
        // a wobble of 15 px on a 200 px stroke stays within a tenth
        pts[50].y += 15.0;
        let s = recognise(&inputs(&pts), 1.0).unwrap();
        assert_eq!(s.kind, ShapeKind::Line);
        assert_eq!(s.controls, vec![Vec2::new(10.0, 10.0), Vec2::new(210.0, 10.0)]);
        // laid as 101 inputs from end to end, full pressure, the first input's lean, no roll
        let laid = s.inputs(Affine::IDENTITY);
        assert_eq!(laid.len(), 101);
        assert!(laid.iter().all(|i| (i.at.y - 10.0).abs() < 1e-4 && i.roll == 0.0 && i.tilt == 0.2));
        assert_eq!(laid.first().unwrap().at, Vec2::new(10.0, 10.0));
        assert_eq!(laid.last().unwrap().at, Vec2::new(210.0, 10.0));
        // its times run from the first input's to halfway to the last's
        assert!((laid.last().unwrap().time - 0.5).abs() < 1e-9);
        // 25 px off (an eighth) is no longer a line
        pts[50].y += 10.0;
        assert_ne!(recognise(&inputs(&pts), 1.0).unwrap().kind, ShapeKind::Line);
    }

    #[test]
    fn a_shapes_points_moved_one_at_a_time_lay_it_again_through_them() {
        // a line's end moved: laid from its start to there
        let mut s = recognise(&inputs(&run(Vec2::new(10.0, 10.0), Vec2::new(210.0, 10.0), 100)), 1.0).unwrap();
        assert!(s.move_control(1, Vec2::new(150.0, 90.0)));
        assert_eq!(s.controls, vec![Vec2::new(10.0, 10.0), Vec2::new(150.0, 90.0)]);
        let laid = s.inputs(Affine::IDENTITY);
        assert_eq!((laid[0].at, laid.last().unwrap().at), (Vec2::new(10.0, 10.0), Vec2::new(150.0, 90.0)));
        // and its start
        assert!(s.move_control(0, Vec2::new(0.0, 0.0)));
        assert_eq!(s.inputs(Affine::IDENTITY)[0].at, Vec2::new(0.0, 0.0));
        assert!(!s.move_control(2, Vec2::ZERO) && !s.move_control(0, Vec2::new(f32::NAN, 0.0)));
        // a curve's middle moved: it passes through the new middle, its ends kept
        let mut c = recognise(&inputs(&bow()), 1.0).unwrap();
        let ends = (c.controls[0], c.controls[2]);
        assert!(c.move_control(1, c.controls[1] + Vec2::new(0.0, 20.0)));
        let laid = c.inputs(Affine::IDENTITY);
        assert!(near(laid[1000].at, c.controls[1], 1e-3));
        assert_eq!((c.controls[0], c.controls[2]), ends);
        // its end moved: the curve turned and scaled about the other end, through the new end
        assert!(c.move_control(2, Vec2::new(100.0, -100.0)));
        assert!(near(c.inputs(Affine::IDENTITY).last().unwrap().at, Vec2::new(100.0, -100.0), 1e-2));
        assert!(near(c.controls[0], ends.0, 1e-3));
    }

    #[test]
    fn a_stroke_bulging_to_one_side_less_than_four_tenths_is_a_curve_through_its_middle() {
        // a shallow arc: 200 px across, bulging 50 px (a quarter) to one side
        let s = recognise(&inputs(&bow()), 1.0).unwrap();
        assert_eq!(s.kind, ShapeKind::Curve);
        // its middle the input halfway along; handles 0.3 of the chord along it
        assert!(near(s.controls[1], Vec2::new(100.0, 50.0), 3.0), "{:?}", s.controls[1]);
        let [a, b] = s.halves;
        assert_eq!(a[0], a[1]);
        assert!(near(a[2], s.controls[1] - Vec2::new(60.0, 0.0), 1e-3));
        assert!(near(b[1], s.controls[1] + Vec2::new(60.0, 0.0), 1e-3));
        assert!(near(b[2], Vec2::new(200.0, 0.0), 1e-3) && b[2] == b[3]);
        let laid = s.inputs(Affine::IDENTITY);
        assert_eq!(laid.len(), 2001);
        assert!(near(laid[1000].at, s.controls[1], 1e-3));
        assert!((laid[1000].time - 0.5).abs() < 1e-9);
        // an S (bulging both ways by more than a tenth) is no curve
        let s_curve: Vec<Vec2> = (0..=100)
            .map(|k| {
                let t = k as f32 / 100.0;
                Vec2::new(200.0 * t, 40.0 * (TAU * t).sin())
            })
            .collect();
        assert_ne!(recognise(&inputs(&s_curve), 1.0).unwrap().kind, ShapeKind::Curve);
        // nor one bulging half its length (a half circle)
        let half = arc(Vec2::new(100.0, 0.0), 100.0, std::f32::consts::PI, std::f32::consts::PI, 120);
        assert_ne!(recognise(&inputs(&half), 1.0).unwrap().kind, ShapeKind::Curve);
    }

    #[test]
    fn a_corner_is_where_the_stroke_first_turns_past_a_tenth_of_cosine_fifteen_inputs_each_way() {
        // two straight runs of 100 inputs meeting at input 100
        let bend = |deg: f32| {
            let r = deg.to_radians();
            lines_through(
                &[Vec2::ZERO, Vec2::new(200.0, 0.0), Vec2::new(200.0 + 200.0 * r.cos(), 200.0 * r.sin())],
                100,
            )
        };
        // a turn of 20 degrees is none (its cosine 0.94)
        assert!(corners(&inputs(&bend(20.0)), 1.0).is_empty());
        // a right angle's is found ten inputs before it (there the way ahead, ten inputs on and
        // five turned, has turned atan(5/10), past 26 degrees, first), and again sixteen inputs
        // on, past it (23 px from the first: more than twenty points)
        assert_eq!(corners(&inputs(&bend(90.0)), 1.0), vec![90, 106]);
        let zig =
            lines_through(&[Vec2::ZERO, Vec2::new(200.0, 0.0), Vec2::new(200.0, 200.0), Vec2::new(400.0, 200.0)], 100);
        assert_eq!(corners(&inputs(&zig), 1.0), vec![90, 106, 190, 206]);
        // at five screen units a point twenty points is 100 px: one corner a turn
        assert_eq!(corners(&inputs(&zig), 5.0), vec![90, 190]);
        // a stroke too short for fifteen inputs each way has none
        assert!(corners(&inputs(&bend(90.0)[85..115]), 1.0).is_empty());
    }

    #[test]
    fn a_stroke_with_corners_is_a_run_of_lines_through_them() {
        // a Z drawn finely (2 px a step)
        let z = [Vec2::new(0.0, 0.0), Vec2::new(300.0, 0.0), Vec2::new(0.0, 300.0), Vec2::new(300.0, 300.0)];
        let s = recognise(&inputs(&lines_through(&z, 150)), 1.0).unwrap();
        assert_eq!(s.kind, ShapeKind::Polyline);
        assert!(!s.closed);
        assert_eq!(s.controls.len(), 4, "{:?}", s.controls);
        // its ends the stroke's, its corners where the turns were found (a few inputs before them)
        assert_eq!((s.controls[0], s.controls[3]), (z[0], z[3]));
        for (got, want) in s.controls.iter().zip(z) {
            assert!(near(*got, want, 30.0), "{got:?} {want:?}");
        }
        // 101 inputs a line, at the stroke's pressure along it
        let laid = s.inputs(Affine::IDENTITY);
        assert_eq!(laid.len(), 3 * 101);
        assert!(near(laid[100].at, s.controls[1], 1e-3) && near(laid[101].at, s.controls[1], 1e-3));
        assert!(laid.iter().all(|i| (i.pressure - 0.5).abs() < 1e-4));
    }

    #[test]
    fn corners_nearer_than_a_fifth_of_their_diagonal_are_one_halfway_between() {
        // turns at inputs 100 and 200 (30 px apart on a 300 px stroke): one corner halfway; the
        // stroke's ends stay
        let pts =
            lines_through(&[Vec2::ZERO, Vec2::new(300.0, 0.0), Vec2::new(300.0, 30.0), Vec2::new(0.0, 60.0)], 100);
        let ins = inputs(&pts);
        let steps = steps_of(&ins);
        let length = steps.iter().map(|&d| f64::from(d)).sum::<f64>();
        let run = polyline(&ins, &[100, 200], &steps, length, 1.0).unwrap();
        let at: Vec<Vec2> = run.corners.iter().map(|c| c.at).collect();
        assert_eq!(at.len(), 3, "{at:?}");
        assert!(near(at[1], Vec2::new(300.0, 15.0), 1e-3), "{at:?}");
        assert_eq!((at[0], at[2]), (Vec2::ZERO, Vec2::new(0.0, 60.0)));
        // a near pair at the stroke's end: the end goes, the corner before it stays
        let end = lines_through(&[Vec2::ZERO, Vec2::new(300.0, 0.0), Vec2::new(300.0, 30.0)], 100);
        let ins = inputs(&end);
        let run = polyline(&ins, &[100], &steps_of(&ins), 330.0, 1.0).unwrap();
        assert_eq!(run.corners.iter().map(|c| c.at).collect::<Vec<_>>(), vec![Vec2::ZERO, Vec2::new(300.0, 0.0)]);
    }

    #[test]
    fn a_run_of_lines_ending_near_its_start_is_closed_there() {
        // a triangle ending 20 points short of where it began
        let tri = [Vec2::new(0.0, 0.0), Vec2::new(300.0, 0.0), Vec2::new(150.0, 260.0), Vec2::new(12.0, 16.0)];
        let s = recognise(&inputs(&lines_through(&tri, 150)), 1.0).unwrap();
        assert_eq!(s.kind, ShapeKind::Polyline);
        assert!(s.closed);
        assert_eq!(s.controls.first(), s.controls.last());
        assert_eq!(s.unclosed_end, Vec2::new(12.0, 16.0));
        // 40 px short: 40 points open, 20 points (two screen units a point) closed
        let far = [tri[0], tri[1], tri[2], Vec2::new(24.0, 32.0)];
        let open = recognise(&inputs(&lines_through(&far, 150)), 1.0).unwrap();
        assert!(open.kind == ShapeKind::Polyline && !open.closed);
        assert!(recognise(&inputs(&lines_through(&far, 150)), 2.0).unwrap().closed);
    }

    #[test]
    fn a_round_stroke_is_an_ellipse_closed_when_it_goes_round_every_side() {
        // a circle of 100 about (200, 200) drawn all the way round (and a little past)
        let pts = arc(Vec2::new(200.0, 200.0), 100.0, 0.0, TAU * 1.05, 200);
        let s = recognise(&inputs(&pts), 1.0).unwrap();
        assert_eq!(s.kind, ShapeKind::Ellipse);
        let e = s.ellipse.unwrap();
        assert!(e.closed && e.forward);
        assert!(near(e.centre, Vec2::new(200.0, 200.0), 1.0), "{:?}", e.centre);
        assert!((e.a - 100.0).abs() < 1.0 && (e.b - 100.0).abs() < 2.0, "{} {}", e.a, e.b);
        assert!((e.sweep - TAU).abs() < 1e-5);
        assert_eq!(s.controls.len(), 4);
        // 200 inputs a turn and its end, starting where the stroke did
        let laid = s.inputs(Affine::IDENTITY);
        assert_eq!(laid.len(), 201);
        assert!(near(laid[0].at, pts[0], 2.0), "{:?}", laid[0].at);
        // drawn the other way round it goes backward
        let back: Vec<Vec2> = pts.iter().rev().copied().collect();
        assert!(!recognise(&inputs(&back), 1.0).unwrap().ellipse.unwrap().forward);
        // a wide oval: its long axis out to the furthest input, its short one the nearest's
        let e = recognise(&inputs(&oval()), 1.0).unwrap().ellipse.unwrap();
        assert!((e.a - 150.0).abs() < 1.0 && (e.b - 60.0).abs() < 1.0, "{} {}", e.a, e.b);
        assert!(e.axis.sin().abs() < 0.05);
    }

    #[test]
    fn a_round_stroke_short_of_a_full_turn_is_an_arc_from_its_start_to_its_end() {
        // three quarters of a circle, the stroke's own way
        let pts = arc(Vec2::ZERO, 100.0, 0.0, 1.5 * std::f32::consts::PI, 150);
        let s = recognise(&inputs(&pts), 1.0).unwrap();
        assert_eq!(s.kind, ShapeKind::Ellipse);
        let e = s.ellipse.unwrap();
        assert!(!e.closed);
        let laid = s.inputs(Affine::IDENTITY);
        assert!(near(laid.first().unwrap().at, pts[0], 30.0), "{:?}", laid.first());
        assert!(near(laid.last().unwrap().at, *pts.last().unwrap(), 30.0), "{:?}", laid.last());
        // the arc goes the stroke's way round, through its middle
        let middle = laid[laid.len() / 2].at;
        assert!(middle.x < 0.0, "{middle:?}");
    }

    #[test]
    fn a_scribble_whose_lines_stray_too_far_is_an_ellipse_round_it() {
        // an L with a wavy first stretch: corners, but its lines stray more than 5 %
        let mut pts = lines_through(&[Vec2::ZERO, Vec2::new(300.0, 0.0), Vec2::new(300.0, 300.0)], 150);
        for (k, p) in pts.iter_mut().enumerate().skip(5).take(120) {
            p.y += 40.0 * (k as f32 * 0.2).sin();
        }
        let s = recognise(&inputs(&pts), 1.0).unwrap();
        assert_eq!(s.kind, ShapeKind::Ellipse);
    }

    #[test]
    fn the_pen_rests_when_its_last_inputs_stay_within_two_points_longer_than_the_delay() {
        let mut ins = inputs(&run(Vec2::ZERO, Vec2::new(100.0, 0.0), 50));
        let t = ins.last().unwrap().time;
        // then still (within 2 points) for a while
        for k in 1..=10 {
            let mut i = *ins.last().unwrap();
            i.screen.x = 100.0 + if k % 2 == 0 { 0.5 } else { -0.5 };
            i.time = t + k as f64 * 0.05;
            ins.push(i);
        }
        let last = ins.last().unwrap().time;
        // the still inputs began at t: rested once now is more than the delay after it
        assert!(!rested(&ins, t + 0.55, 0.6, 1.0));
        assert!(rested(&ins, t + 0.61, 0.6, 1.0));
        assert!(rested(&ins, last + 0.7, 0.6, 1.0));
        // the pen 3 units off at the end: the still run is that one input alone, rested only once
        // it is old enough; at two screen units a point the 3 units are within 2 points again
        let mut shaky = ins.clone();
        shaky.last_mut().unwrap().screen.x += 3.0;
        assert!(!rested(&shaky, t + 0.61, 0.6, 1.0));
        assert!(rested(&shaky, t + 0.61, 0.6, 2.0));
        // a stroke that never left where it rests is a dot: no shape
        let dot = inputs(&[Vec2::ZERO, Vec2::new(0.5, 0.0), Vec2::new(1.0, 0.0)]);
        assert!(!rested(&dot, 10.0, 0.6, 1.0));
        // the stroke must have gone somewhere first: the latest input further off its third or later
        let short = inputs(&[Vec2::ZERO, Vec2::new(25.0, 0.0), Vec2::new(50.0, 0.0), Vec2::new(50.0, 0.0)]);
        assert!(!rested(&short, 10.0, 0.6, 1.0));
        let longer = inputs(&[
            Vec2::ZERO,
            Vec2::new(10.0, 0.0),
            Vec2::new(25.0, 0.0),
            Vec2::new(50.0, 0.0),
            Vec2::new(50.0, 0.0),
        ]);
        assert!(rested(&longer, 10.0, 0.6, 1.0));
    }

    #[test]
    fn the_shapes_pressure_goes_along_with_the_strokes_evened() {
        // pressure rising from 0 to 1 along a straight stroke
        let mut ins = inputs(&run(Vec2::ZERO, Vec2::new(300.0, 0.0), 100));
        let n = ins.len();
        for (k, i) in ins.iter_mut().enumerate() {
            i.pressure = k as f32 / (n - 1) as f32;
        }
        let s = recognise(&ins, 1.0).unwrap();
        let laid = s.inputs(Affine::IDENTITY);
        let (a, m, b) = (laid[0].pressure, laid[50].pressure, laid[100].pressure);
        assert!(a < m && m < b, "{a} {m} {b}");
        // evened over 15 each way: the start lifted above 0, the end held under 1
        assert!(a > 0.05 && b < 0.95, "{a} {b}");
        assert!((m - 0.5).abs() < 0.05, "{m}");
        // past the pressures (none): a line at full pressure
        let mut bare = s.clone();
        bare.pressures.clear();
        assert!(bare.inputs(Affine::IDENTITY).iter().all(|i| i.pressure == 1.0));
    }

    #[test]
    fn the_shape_follows_the_pen_still_down() {
        // a line's end goes with the pen
        let mut line = recognise(&inputs(&run(Vec2::ZERO, Vec2::new(100.0, 0.0), 50)), 1.0).unwrap();
        line.follow(pen(Vec2::new(0.0, 100.0)), false);
        assert_eq!(line.controls, vec![Vec2::ZERO, Vec2::new(0.0, 100.0)]);
        assert!(near(line.inputs(Affine::IDENTITY).last().unwrap().at, Vec2::new(0.0, 100.0), 1e-4));
        // a curve turns and scales about its start: its end to the pen, its middle along
        let mut curve = recognise(&inputs(&bow()), 1.0).unwrap();
        let mid = curve.controls[1];
        curve.follow(pen(Vec2::new(0.0, 400.0)), false);
        assert!(near(curve.controls[2], Vec2::new(0.0, 400.0), 1e-3));
        // turned a quarter and doubled: (x, y) to (-2y, 2x)
        assert!(near(curve.controls[1], Vec2::new(-2.0 * mid.y, 2.0 * mid.x), 1e-2), "{:?}", curve.controls[1]);
        // an ellipse about its middle, from where the pen was
        let mut circle = recognise(&inputs(&arc(Vec2::ZERO, 100.0, 0.0, TAU * 1.05, 200)), 1.0).unwrap();
        let (was, centre) = (circle.pen.at, circle.ellipse.unwrap().centre);
        circle.follow(pen(centre + (was - centre) * 1.5), false);
        let e = circle.ellipse.unwrap();
        assert!((e.a - 150.0).abs() < 2.0, "{}", e.a);
        // with a second finger down, a circle through the pen
        let mut o = recognise(&inputs(&oval()), 1.0).unwrap();
        let c = o.ellipse.unwrap().centre;
        o.follow(pen(c + Vec2::new(0.0, 80.0)), true);
        let e = o.ellipse.unwrap();
        assert!((e.a - 80.0).abs() < 1e-3 && (e.b - 80.0).abs() < 1e-3);
        // a run of lines about its first corner: doubled out to the pen
        let z = [Vec2::new(0.0, 0.0), Vec2::new(300.0, 0.0), Vec2::new(0.0, 300.0), Vec2::new(300.0, 300.0)];
        let mut zig = recognise(&inputs(&lines_through(&z, 150)), 1.0).unwrap();
        let before = zig.controls.clone();
        zig.follow(pen(Vec2::new(600.0, 600.0)), false);
        for (a, b) in zig.controls.iter().zip(&before) {
            assert!(near(*a, *b * 2.0, 1e-2), "{a:?} {b:?}");
        }
        // a closed one about its middle
        let tri = [Vec2::new(0.0, 0.0), Vec2::new(300.0, 0.0), Vec2::new(150.0, 260.0), Vec2::new(12.0, 16.0)];
        let mut closed = recognise(&inputs(&lines_through(&tri, 150)), 1.0).unwrap();
        let (middle, before) = (closed.middle, closed.controls.clone());
        let to = middle + (before[0] - middle) * 2.0;
        closed.follow(pen(to), false);
        for (a, b) in closed.controls.iter().zip(&before) {
            assert!(near(*a, middle + (*b - middle) * 2.0, 1e-2), "{a:?} {b:?}");
        }
    }
}
