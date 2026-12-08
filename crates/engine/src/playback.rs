//! Playback: stepping through the frames at the clip's rate, once or in a loop (round and round,
//! or back and forth), and the jumps to either end.
//!
//! Every frame is shown: each tick due moves on by one frame, never more, so frames that take
//! longer to draw than their time slow playback down rather than leave drawings out. The ticks
//! keep to the clip's rate from when playback started (a frame drawn quickly after slow ones comes
//! sooner, to get back to time), but no more than [`MOST_BEHIND`] behind: further back (the app
//! away, or a long run of slow frames) the clock starts again from now. Sound isn't held back with
//! the frames: it plays on at its own pace.

/// How a loop runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopMode {
    /// Round and round.
    Normal,
    /// Back and forth.
    Boomerang,
}

/// The loop's settings: off by default, over the whole clip unless a start or end is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loop {
    pub enabled: bool,
    pub start: Option<u32>,
    pub end: Option<u32>,
    pub mode: LoopMode,
}

impl Default for Loop {
    fn default() -> Loop {
        Loop { enabled: false, start: None, end: None, mode: LoopMode::Normal }
    }
}

impl Loop {
    /// The frames playback runs over: the loop's when it is on, else the whole clip.
    pub fn range(&self, clip_length: u32) -> (u32, u32) {
        let len = clip_length.max(1);
        if !self.enabled {
            return (1, len);
        }
        let lo = self.start.unwrap_or(1).clamp(1, len);
        let hi = self.end.unwrap_or(len).clamp(1, len);
        if lo <= hi { (lo, hi) } else { (hi, lo) }
    }

    /// Where fast reverse jumps: the loop's start when it is on and has one (frame 1 from at or
    /// before it), else frame 1.
    pub fn reverse_target(&self, frame: u32) -> u32 {
        match self.start.filter(|_| self.enabled) {
            Some(start) if frame > start => start.max(1),
            _ => 1,
        }
    }

    /// Where fast forward jumps: the loop's end when it is on and has one (the last frame from at
    /// or after it), else the last frame.
    pub fn forward_target(&self, frame: u32, clip_length: u32) -> u32 {
        let last = clip_length.max(1);
        match self.end.filter(|_| self.enabled) {
            Some(end) if frame < end => end.clamp(1, last),
            _ => last,
        }
    }
}

/// The playback clock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Player {
    playing: bool,
    /// +1 forward, −1 back (a boomerang on its way back).
    step: i32,
    /// When the next frame is due, seconds.
    due: f64,
    /// The frame playback started from.
    from: u32,
}

impl Player {
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// The frame playback started from.
    pub fn started_from(&self) -> u32 {
        self.from
    }

    /// Starts playing at time `now` (seconds) from `frame`, `rate` frames a second (the clip's,
    /// whole or not); returns the frame to show first. From the last frame of the range (or
    /// outside it) playback starts again at its first.
    pub fn play(&mut self, now: f64, frame: u32, rate: f64, clip_length: u32, lp: &Loop) -> u32 {
        let (lo, hi) = lp.range(clip_length);
        let first = if frame >= hi || frame < lo { lo } else { frame };
        *self = Player { playing: true, step: 1, due: now + frame_time(rate), from: frame };
        first
    }

    pub fn pause(&mut self) {
        self.playing = false;
    }

    /// The frame to show at time `now`, from `frame`: the next one once its time has come (one
    /// frame a tick however late: none is left out). Without a loop, playback stops on the
    /// range's last frame.
    pub fn tick(&mut self, now: f64, frame: u32, rate: f64, clip_length: u32, lp: &Loop) -> u32 {
        if !self.playing || !now.is_finite() {
            return frame;
        }
        let (lo, hi) = lp.range(clip_length);
        let dt = frame_time(rate);
        let mut f = frame.clamp(lo, hi);
        // far behind: carry on from now rather than race to catch up
        if now - self.due > MOST_BEHIND {
            self.due = now;
        }
        if now >= self.due && self.playing {
            self.due += dt;
            let next = i64::from(f) + i64::from(self.step);
            f = if next > i64::from(hi) || next < i64::from(lo) {
                match (lp.enabled, lp.mode) {
                    (true, LoopMode::Normal) => lo,
                    (true, LoopMode::Boomerang) => {
                        self.step = -self.step;
                        (i64::from(f) + i64::from(self.step)).clamp(i64::from(lo), i64::from(hi)) as u32
                    }
                    (false, _) => {
                        self.playing = false;
                        hi
                    }
                }
            } else {
                next as u32
            };
            if !lp.enabled && f == hi {
                self.playing = false;
            }
        }
        f
    }

    /// Seconds until the next frame is due (0 when not playing).
    pub fn wait(&self, now: f64) -> f64 {
        if self.playing { (self.due - now).max(0.0) } else { 0.0 }
    }
}

/// How far behind its clock playback may fall (seconds) before it starts again from now.
pub const MOST_BEHIND: f64 = 0.5;

/// One frame's time at `rate` frames a second (at least 1).
pub fn frame_time(rate: f64) -> f64 {
    if rate.is_finite() { 1.0 / rate.max(1.0) } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plays_once_through_and_stops_on_the_last_frame() {
        let lp = Loop::default();
        let mut p = Player::default();
        // from the last frame it starts again at 1
        assert_eq!(p.play(0.0, 4, 24.0, 4, &lp), 1);
        let dt = frame_time(24.0);
        assert_eq!(p.tick(dt * 0.5, 1, 24.0, 4, &lp), 1);
        assert_eq!(p.tick(dt * 1.01, 1, 24.0, 4, &lp), 2);
        // late: the next frame, not the one the time would say
        assert_eq!(p.tick(dt * 3.01, 2, 24.0, 4, &lp), 3);
        assert_eq!(p.tick(dt * 3.02, 3, 24.0, 4, &lp), 4);
        assert!(!p.is_playing());
        assert_eq!(p.tick(dt * 9.0, 4, 24.0, 4, &lp), 4);
        assert_eq!(p.started_from(), 4);
    }

    #[test]
    fn a_loop_runs_round_or_back_and_forth() {
        let lp = Loop { enabled: true, start: Some(2), end: Some(4), mode: LoopMode::Normal };
        let mut p = Player::default();
        assert_eq!(p.play(0.0, 1, 10.0, 9, &lp), 2);
        let mut f = 2;
        let mut seen = vec![];
        for i in 1..=5 {
            f = p.tick(0.1 * f64::from(i) + 1e-6, f, 10.0, 9, &lp);
            seen.push(f);
        }
        assert_eq!(seen, vec![3, 4, 2, 3, 4]);
        let bo = Loop { mode: LoopMode::Boomerang, ..lp };
        let mut p = Player::default();
        let mut f = p.play(0.0, 2, 10.0, 9, &bo);
        let mut seen = vec![];
        for i in 1..=6 {
            f = p.tick(0.1 * f64::from(i) + 1e-6, f, 10.0, 9, &bo);
            seen.push(f);
        }
        assert_eq!(seen, vec![3, 4, 3, 2, 3, 4]);
        assert!(p.is_playing());
    }

    #[test]
    fn the_jumps_go_to_the_loop_or_the_ends() {
        let off = Loop::default();
        assert_eq!((off.reverse_target(7), off.forward_target(2, 9)), (1, 9));
        let on = Loop { enabled: true, start: Some(3), end: Some(6), mode: LoopMode::Normal };
        assert_eq!((on.reverse_target(5), on.reverse_target(3)), (3, 1));
        assert_eq!((on.forward_target(5, 9), on.forward_target(6, 9)), (6, 9));
        assert_eq!(on.range(4), (3, 4));
        assert_eq!(Loop { enabled: true, start: Some(8), end: Some(2), ..on }.range(9), (2, 8));
    }

    #[test]
    fn far_behind_it_carries_on_from_now() {
        let lp = Loop { enabled: true, ..Loop::default() };
        let mut p = Player::default();
        p.play(0.0, 1, 24.0, 100, &lp);
        let f = p.tick(60.0, 1, 24.0, 100, &lp);
        assert_eq!(f, 2);
        assert!(p.wait(60.0) > 0.0);
    }

    #[test]
    fn a_rate_that_isnt_whole_keeps_its_own_time() {
        // 29.97 frames a second: frame 301 comes 10.01 s in, not 10 s
        let lp = Loop { enabled: false, ..Loop::default() };
        let rate = 30_000.0 / 1001.0;
        let mut p = Player::default();
        let mut f = p.play(0.0, 1, rate, 1000, &lp);
        let mut now = 0.0;
        while f < 301 {
            now += 0.001;
            f = p.tick(now, f, rate, 1000, &lp);
        }
        assert!((now - 10.01).abs() < 0.0015, "{now}");
        assert!((frame_time(rate) - 1001.0 / 30_000.0).abs() < 1e-12);
        assert_eq!((frame_time(0.0), frame_time(f64::NAN)), (1.0, 1.0));
    }

    /// Frames that take three times their time to draw: every frame shown, one a tick, playback
    /// running at a third of its rate; quick ones after get back to time, while not too far behind.
    #[test]
    fn slow_frames_slow_playback_and_none_is_left_out() {
        let lp = Loop { enabled: true, ..Loop::default() };
        let (fps, len) = (24.0, 48);
        let dt = frame_time(fps);
        let mut p = Player::default();
        let mut f = p.play(0.0, 1, fps, len, &lp);
        let (mut now, mut shown) = (0.0, vec![f]);
        for _ in 0..12 {
            // each frame takes 3 frame times to draw, then the next tick comes
            now += 3.0 * dt;
            f = p.tick(now, f, fps, len, &lp);
            shown.push(f);
        }
        assert_eq!(shown, (1..=13).collect::<Vec<u32>>(), "every frame, in order");
        let rate = 12.0 / now;
        println!("drawn at 1/3 of the frame time: {rate:.1} frames a second of 24");
        assert!((rate - 8.0).abs() < 0.01);
        // far behind by now (1.5 s): the clock started again rather than racing
        assert!(now - p.due < MOST_BEHIND);
        // quick frames again: due at the clip's rate, one a tick
        let before = f;
        for _ in 0..4 {
            now += dt * 0.25;
            f = p.tick(now, f, fps, len, &lp);
        }
        assert!(f - before <= 4);
    }
}
