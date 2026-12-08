//! A stroke's smoothing: each pen sample gives one smoothed sample, the weighted mean of the last
//! samples (a window of up to a thousand, the more the stronger the smoothing), weighted by a bell
//! centred a quarter of the window behind the pen, so the line trails the pen and rounds its
//! corners. The stroke's first sample fills the window, so the line leaves its start only as the
//! pen draws away from it. With Adjust With Speed, samples far apart (a fast pen) count less than
//! close ones. When the stroke ends the line can catch up with the pen along a curve.

use std::collections::VecDeque;

use super::stroke::Sample;
use crate::geom::Vec2;

/// The most samples the window holds (at full smoothing), and the copies of the first sample the
/// stroke starts with.
pub const MOST_WINDOW: usize = 1000;
/// Samples this far apart (pixels) or more count least with Adjust With Speed.
pub const FAST_STEP: f32 = 8.0;
/// How many smoothed places the end's curve looks back over for the line's way.
const LOOK_BACK: usize = 10;

/// A stroke's smoothing, sample by sample.
#[derive(Clone, Debug)]
pub struct Smoother {
    /// The smoothing's strength made a curve (`smoothing^1.8`), and the window's length.
    k: f32,
    window: usize,
    by_speed: bool,
    /// The last samples (the newest last) and how much each counts.
    samples: VecDeque<(Sample, f32)>,
    /// The last smoothed places, the newest last.
    recent: VecDeque<Sample>,
    /// How many pen samples it has taken.
    taken: usize,
}

impl Smoother {
    /// The smoothing of `smoothing` (0..1); `by_speed` counts fast samples less.
    pub fn new(smoothing: f32, by_speed: bool) -> Smoother {
        let s = if smoothing.is_finite() { smoothing.clamp(0.0, 1.0) } else { 0.0 };
        let k = s.powf(1.8);
        let window = ((MOST_WINDOW as f32 * k).floor() as usize).clamp(1, MOST_WINDOW);
        Smoother { k, window, by_speed, samples: VecDeque::new(), recent: VecDeque::new(), taken: 0 }
    }

    /// How many samples the window holds.
    pub fn window(&self) -> usize {
        self.window
    }

    /// Whether it changes anything.
    pub fn smooths(&self) -> bool {
        self.k > 0.0 && self.window > 1
    }

    /// The smoothed sample for pen sample `s`: its place and pressure the window's weighted mean,
    /// the rest (tilt, the way the pen leans, time) its own.
    pub fn add(&mut self, s: Sample) -> Sample {
        self.taken = self.taken.saturating_add(1);
        if !self.smooths() {
            self.remember(s);
            return s;
        }
        let weight = match self.samples.back() {
            // the first fills the window
            None => {
                self.samples.extend(std::iter::repeat_n((s, 1.0), MOST_WINDOW.min(self.window)));
                self.remember(s);
                return s;
            }
            Some((last, _)) if self.by_speed => {
                1.0 - 0.95 * (Vec2::new(s.x - last.x, s.y - last.y).length() / FAST_STEP).min(1.0)
            }
            Some(_) => 0.5,
        };
        self.samples.push_back((s, weight));
        while self.samples.len() > self.window {
            self.samples.pop_front();
        }
        // the bell's middle a quarter of the window back and its spread from half the window, both
        // counted in whole samples
        let n = self.samples.len();
        let (middle, half) = ((n / 4) as f32, (n / 2).max(1) as f32);
        let (mut x, mut y, mut p, mut total) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for (j, (q, w)) in self.samples.iter().rev().enumerate() {
            let d = 5.0 * (j as f32 - middle).abs() / half;
            let g = f64::from((-0.5 * d * d).exp() * w);
            x += g * f64::from(q.x);
            y += g * f64::from(q.y);
            p += g * f64::from(q.pressure);
            total += g;
        }
        let out = if total > 0.0 {
            Sample { x: (x / total) as f32, y: (y / total) as f32, pressure: (p / total) as f32, ..s }
        } else {
            s
        };
        self.remember(out);
        out
    }

    fn remember(&mut self, s: Sample) {
        self.recent.push_back(s);
        while self.recent.len() > LOOK_BACK + 1 {
            self.recent.pop_front();
        }
    }

    /// The line's catch-up with the pen at `pen` when the stroke ends, from where the smoothing
    /// reached: a curve leaving along the line's way (bent toward the pen the closer it is, the
    /// more the smoothing), in a third of the window's steps, the pressure easing in; empty when
    /// the line is already there.
    pub fn catch_up(&self, pen: Sample) -> Vec<Sample> {
        self.curve_to(pen, (self.window / 3).max(1))
    }

    /// The line's reach to the pen at `pen` shown while the stroke goes on (never laid): once a
    /// twentieth of the window's samples have come and three smoothed places are known, the end's
    /// curve in a thirtieth of the window's steps (two at least); before then straight to the pen.
    pub fn tail(&self, pen: Sample) -> Vec<Sample> {
        let Some(&from) = self.recent.back() else { return Vec::new() };
        if Vec2::new(pen.x - from.x, pen.y - from.y).length() <= 1e-3 {
            return Vec::new();
        }
        if self.taken >= self.window / 20 && self.recent.len() > 2 {
            self.curve_to(pen, (self.window / 30).max(2))
        } else {
            vec![pen]
        }
    }

    /// From where the smoothing reached to `pen` along the end's curve, in `steps` steps.
    fn curve_to(&self, pen: Sample, steps: usize) -> Vec<Sample> {
        let Some(&from) = self.recent.back() else { return Vec::new() };
        let start = Vec2::new(from.x, from.y);
        let end = Vec2::new(pen.x, pen.y);
        let gap = end - start;
        let length = gap.length();
        if length.is_nan() || length <= 1e-3 {
            return Vec::new();
        }
        let to_pen = gap.normalized_or(Vec2::ZERO);
        // the line's way now, and over its last few places
        let back = |k: usize| self.recent.iter().rev().nth(k).map(|q| Vec2::new(q.x, q.y));
        let now = back(1).map_or(to_pen, |b| (start - b).normalized_or(to_pen));
        let over = self.recent.front().map_or(now, |q| (start - Vec2::new(q.x, q.y)).normalized_or(now));
        let last_step = back(1).map_or(0.0, |b| start.distance(b));
        let near = if last_step > 0.0 { 1.0 - (length / (200.0 * last_step)).min(1.0) } else { 0.0 };
        let reach = self.k + (1.0 - self.k) * near * (1.0 + over.dot(to_pen)) / 2.0;
        let control = start + now * (length * reach.clamp(0.0, 1.0));
        (1..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let u = 1.0 - t;
                let at = start * (u * u) + control * (2.0 * u * t) + end * (t * t);
                let pressure = from.pressure + (pen.pressure - from.pressure) * t.powf(1.6);
                Sample { x: at.x, y: at.y, pressure, ..pen }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_grows_with_the_smoothing_as_measured() {
        let w = |s: f32| Smoother::new(s, true).window();
        assert_eq!((w(0.1), w(0.25), w(0.5), w(0.75), w(1.0)), (15, 82, 287, 595, 1000));
        assert!(!Smoother::new(0.0, true).smooths() && !Smoother::new(0.02, true).smooths());
        // none: samples pass as they are
        let mut s = Smoother::new(0.0, true);
        assert_eq!(s.add(Sample::new(3.0, 4.0, 0.5)), Sample::new(3.0, 4.0, 0.5));
    }

    /// The smoothed places of a pen moving right `step` px a sample, `n` samples.
    fn run(smoothing: f32, by_speed: bool, step: f32, n: usize) -> (Smoother, Vec<Sample>) {
        let mut s = Smoother::new(smoothing, by_speed);
        let out = (0..n).map(|i| s.add(Sample::new(i as f32 * step, 0.0, 1.0))).collect();
        (s, out)
    }

    #[test]
    fn the_line_trails_the_pen_by_a_quarter_of_the_window() {
        // 50 %: a window of 287; once the start's copies have gone by, about 72 samples behind
        let (_, out) = run(0.5, false, 1.0, 1200);
        let lag = 1199.0 - out[1199].x;
        assert!((lag - 71.5).abs() < 0.1, "{lag}");
        // anchored: early on it hardly leaves the start
        assert!(out[30].x < 1.0, "{}", out[30].x);
        // 10 %: 3 samples behind (a whole quarter of the window of 15)
        let (_, out) = run(0.1, false, 1.0, 200);
        assert!((199.0 - out[199].x - 3.0).abs() < 0.1, "{}", out[199].x);
    }

    #[test]
    fn the_bell_sits_a_whole_quarter_of_the_window_back() {
        // 10 %: a window of 15, the bell's middle 3 samples back (not 3.75) and its spread 7 wide:
        // a pen standing at 0 for long, then one sample at each whole place, gives the mean of
        // those places under that bell
        let mut s = Smoother::new(0.1, false);
        for _ in 0..40 {
            s.add(Sample::new(0.0, 0.0, 1.0));
        }
        let mut last = Sample::new(0.0, 0.0, 1.0);
        for i in 1..=20 {
            last = s.add(Sample::new(i as f32, 0.0, 1.0));
        }
        let (mut sum, mut total) = (0.0f64, 0.0f64);
        for j in 0..15 {
            let d = 5.0 * (j as f64 - 3.0).abs() / 7.0;
            let g = (-0.5 * d * d).exp();
            sum += g * (20 - j) as f64;
            total += g;
        }
        assert!((f64::from(last.x) - sum / total).abs() < 1e-3, "{} {}", last.x, sum / total);
    }

    #[test]
    fn fast_samples_count_less_with_adjust_with_speed() {
        // a slow pen then a fast jump: by speed the jump counts a twentieth of a slow sample
        let mut a = Smoother::new(0.25, true);
        let mut b = Smoother::new(0.25, false);
        for i in 0..200 {
            a.add(Sample::new(i as f32 * 0.5, 0.0, 1.0));
            b.add(Sample::new(i as f32 * 0.5, 0.0, 1.0));
        }
        let fa = a.add(Sample::new(200.0, 0.0, 1.0));
        let fb = b.add(Sample::new(200.0, 0.0, 1.0));
        assert!(fa.x < fb.x, "{} {}", fa.x, fb.x);
    }

    #[test]
    fn the_end_catches_up_along_a_curve_with_the_pressure_easing_in() {
        let (s, out) = run(0.5, false, 1.0, 400);
        let last = *out.last().unwrap();
        let pen = Sample { pressure: 0.0, ..Sample::new(399.0, 0.0, 0.0) };
        let tail = s.catch_up(pen);
        // a third of the window's steps, ending on the pen
        assert_eq!(tail.len(), 287 / 3);
        assert_eq!((tail.last().unwrap().x, tail.last().unwrap().pressure), (399.0, 0.0));
        // straight on along a straight line; the pressure eased (t^1.6 a third of the way: 17 %)
        assert!(tail.iter().all(|q| q.y.abs() < 1e-3 && q.x > last.x - 1e-3));
        let third = tail[tail.len() / 3 - 1];
        assert!((third.pressure - (1.0 - (1.0f32 / 3.0).powf(1.6))).abs() < 0.02, "{}", third.pressure);
        // already there: nothing
        assert!(Smoother::new(0.5, false).catch_up(pen).is_empty());
    }

    #[test]
    fn the_shown_reach_to_the_pen_is_straight_at_first_then_the_ends_curve_in_fewer_steps() {
        // 50 %: a window of 287; its twentieth is 14 samples
        let (s, _) = run(0.5, false, 1.0, 13);
        let pen = Sample::new(12.0, 0.0, 1.0);
        assert_eq!(s.tail(pen), vec![pen], "straight to the pen before a twentieth has come");
        let (s, out) = run(0.5, false, 1.0, 400);
        let pen = Sample::new(399.0, 0.0, 1.0);
        let tail = s.tail(pen);
        // a thirtieth of the window's steps (9), on the end's curve, ending on the pen
        assert_eq!(tail.len(), 287 / 30);
        assert_eq!(tail.last().unwrap().x, 399.0);
        let curve = s.catch_up(pen);
        assert!((tail[0].x - curve[curve.len() / 9 - 1].x).abs() < 3.0, "{} {}", tail[0].x, curve[0].x);
        assert!(tail[0].x > out.last().unwrap().x);
        // a tenth: a window of 15, still two steps at least
        let (s, _) = run(0.1, false, 1.0, 100);
        assert_eq!(s.tail(Sample::new(120.0, 0.0, 1.0)).len(), 2);
        // at the pen already: nothing
        let (s, out) = run(0.5, false, 0.0, 50);
        assert!(s.tail(*out.last().unwrap()).is_empty());
    }
}
