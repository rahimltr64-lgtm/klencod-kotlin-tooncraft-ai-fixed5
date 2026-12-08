//! Which frames an export takes and when each shows.
//!
//! A range is the current scene, or every scene one after another, its frames numbered from 1
//! across it. An export takes the frames from its first to its last; at the scene's own rate it
//! shows each of them once, at another rate it steps through them by the ratio of the two rates
//! (some frames shown twice, some left out), as many as fit before the last.

use crate::project::Project;

/// The part of the project an export takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Range {
    #[default]
    CurrentClip,
    AllScenes,
}

/// A frame of the project: the scene (an index into its scenes) and the scene's frame, from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    pub scene: usize,
    pub frame: u32,
}

/// The scenes a range runs through, in order, each with its length in frames.
pub fn spans(project: &Project, range: Range, current: usize) -> Vec<(usize, u32)> {
    match range {
        Range::CurrentClip => project.scenes.get(current).map(|c| vec![(current, c.length())]).unwrap_or_default(),
        Range::AllScenes => project.scenes.iter().enumerate().map(|(i, c)| (i, c.length())).collect(),
    }
}

/// How many frames a range has.
pub fn total(spans: &[(usize, u32)]) -> u32 {
    spans.iter().fold(0u32, |n, (_, len)| n.saturating_add(*len))
}

/// Where frame `n` of a range (from 1) is.
pub fn locate(spans: &[(usize, u32)], n: u32) -> Option<At> {
    let mut rest = n.checked_sub(1)?;
    for &(scene, len) in spans {
        if rest < len {
            return Some(At { scene, frame: rest + 1 });
        }
        rest -= len;
    }
    None
}

/// The rate a range is stepped through at: its first scene's.
pub fn rate(project: &Project, spans: &[(usize, u32)]) -> u32 {
    spans.first().and_then(|(i, _)| project.scenes.get(*i)).map_or(crate::project::DEFAULT_FPS, |c| c.fps).max(1)
}

/// The frames (numbered across the range) an export of `first..=last` shows, one after another,
/// at `fps` frames a second when the range's own rate is `rate`.
pub fn plan(first: u32, last: u32, rate: u32, fps: u32) -> Vec<u32> {
    let (first, rate, fps) = (first.max(1), u64::from(rate.max(1)), u64::from(fps.max(1)));
    if last < first {
        return Vec::new();
    }
    if rate == fps {
        return (first..=last).collect();
    }
    // the k-th frame shown is the one k · rate / fps frames after the first, cut down
    let span = u64::from(last - first);
    let mut out = Vec::new();
    for k in 0u64.. {
        let step = k * rate / fps;
        if step > span {
            break;
        }
        out.push(first + step as u32);
    }
    out
}

/// A frame's time in a GIF: whole hundredths of a second, cut down (never under one).
pub fn gif_delay(seconds: f64) -> u16 {
    let cs = seconds / 0.01;
    if cs.is_finite() { (cs as i64).clamp(1, i64::from(u16::MAX)) as u16 } else { 1 }
}

/// The rate a GIF plays at when each frame lasts `1 / fps` seconds: its delays are whole
/// hundredths, so 24 frames a second play at 25.
pub fn gif_rate(fps: u32) -> f64 {
    100.0 / f64::from(gif_delay(1.0 / f64::from(fps.max(1))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        let mut p = Project::new("t", 8, 8, 24);
        let scene = p.new_scene("Scene 2", 12);
        p.scenes.push(scene);
        p.scenes[0].layers[0].drawings[0].length = 5;
        p.scenes[1].layers[0].drawings[0].length = 3;
        p
    }

    #[test]
    fn ranges_run_through_one_scene_or_all() {
        let p = project();
        let one = spans(&p, Range::CurrentClip, 1);
        assert_eq!(one, vec![(1, 3)]);
        assert_eq!(total(&one), 3);
        let all = spans(&p, Range::AllScenes, 1);
        assert_eq!(total(&all), 8);
        assert_eq!(locate(&all, 1), Some(At { scene: 0, frame: 1 }));
        assert_eq!(locate(&all, 5), Some(At { scene: 0, frame: 5 }));
        assert_eq!(locate(&all, 6), Some(At { scene: 1, frame: 1 }));
        assert_eq!(locate(&all, 8), Some(At { scene: 1, frame: 3 }));
        assert_eq!((locate(&all, 0), locate(&all, 9)), (None, None));
        assert_eq!((rate(&p, &all), rate(&p, &one)), (24, 12));
    }

    #[test]
    fn frames_step_by_the_ratio_of_the_rates() {
        assert_eq!(plan(2, 5, 24, 24), vec![2, 3, 4, 5]);
        // half the rate: every other frame
        assert_eq!(plan(1, 6, 24, 12), vec![1, 3, 5]);
        // twice the rate: each frame twice
        assert_eq!(plan(1, 3, 12, 24), vec![1, 1, 2, 2, 3, 3]);
        // 24 to 10: steps of 2.4 frames, cut down
        assert_eq!(plan(1, 10, 24, 10), vec![1, 3, 5, 8, 10]);
        assert!(plan(4, 3, 24, 24).is_empty());
    }

    #[test]
    fn gif_delays_are_whole_hundredths_cut_down() {
        assert_eq!(gif_delay(1.0 / 24.0), 4);
        assert_eq!(gif_delay(2.0 / 24.0), 8);
        assert_eq!(gif_delay(1.0 / 60.0), 1);
        assert_eq!(gif_delay(1.0 / 25.0), 4);
        assert_eq!(gif_rate(24), 25.0);
        assert_eq!(gif_rate(60), 100.0);
        assert_eq!(gif_rate(10), 10.0);
    }
}
