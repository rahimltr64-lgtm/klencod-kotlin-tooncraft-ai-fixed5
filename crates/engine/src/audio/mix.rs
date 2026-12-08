//! What is heard: the pieces of sound placed along the timeline, each read at the output's rate
//! (straight between its own samples), turned up or down by its volume, held within −1..1 and
//! added together in order, the sum never passing either end (each addition held there).

use std::sync::Arc;

use super::{Pcm, to_i16};

/// A piece's volume along it: its value at each of its frames (from its first, `rate` a second,
/// whole or not), straight between them, the last held after; one value is the volume throughout.
#[derive(Clone, Debug, PartialEq)]
pub struct Volume {
    pub rate: f64,
    pub values: Vec<f32>,
    /// Seconds into these values the piece starts (a piece cut from a longer one).
    pub skip: f64,
}

impl Volume {
    /// One volume throughout.
    pub fn plain(v: f32) -> Volume {
        Volume { rate: 1.0, values: vec![v], skip: 0.0 }
    }

    /// The volume `t` seconds into the piece.
    pub fn at(&self, t: f64) -> f32 {
        let last = self.values.len().saturating_sub(1);
        if last == 0 {
            return self.values.first().copied().unwrap_or(1.0);
        }
        let rate = if self.rate.is_finite() { self.rate.max(1.0) } else { 1.0 };
        let x = ((t + self.skip) * rate).max(0.0);
        let i = x.floor() as usize;
        if i >= last {
            return self.values.get(last).copied().unwrap_or(1.0);
        }
        let f = (x - i as f64) as f32;
        let (a, b) = (self.values.get(i).copied().unwrap_or(1.0), self.values.get(i + 1).copied().unwrap_or(1.0));
        a + (b - a) * f
    }
}

/// A piece of a sound placed on the timeline.
#[derive(Clone, Debug)]
pub struct Piece {
    pub pcm: Arc<Pcm>,
    /// Where it starts on the timeline, seconds.
    pub at: f64,
    /// Where in the sound it starts, seconds.
    pub from: f64,
    /// How long it plays, seconds (it stops sooner where the sound ends).
    pub length: f64,
    pub volume: Volume,
}

/// `frames` frames of `channels` (one or two) interleaved at `rate`, from `from` seconds on the
/// timeline: every piece heard there added together, within −1..1.
pub fn mix(pieces: &[Piece], rate: u32, channels: u16, from: f64, frames: usize) -> Vec<f32> {
    let rate = f64::from(rate.max(1));
    let c = usize::from(channels.clamp(1, 2));
    let mut out = vec![0f32; frames * c];
    if !from.is_finite() {
        return out;
    }
    for p in pieces {
        if !(p.at.is_finite() && p.from.is_finite() && p.length.is_finite()) || p.length <= 0.0 {
            continue;
        }
        let end = p.at + p.length.min(p.pcm.seconds() - p.from.max(0.0));
        // the output frames whose time falls in the piece: at <= from + n / rate < end
        let first = ((p.at - from) * rate).ceil().max(0.0);
        let last = ((end - from) * rate).ceil().min(frames as f64);
        if last <= first {
            continue;
        }
        for n in first as usize..last as usize {
            let t = from + n as f64 / rate - p.at;
            let gain = p.volume.at(t);
            if gain == 0.0 {
                continue;
            }
            // each piece held within −1..1, then added without passing either end
            let (l, r) = p.pcm.stereo_at(p.from + t);
            let (l, r) = ((l * gain).clamp(-1.0, 1.0), (r * gain).clamp(-1.0, 1.0));
            if c == 1 {
                if let Some(o) = out.get_mut(n) {
                    *o = (*o + (l + r) * 0.5).clamp(-1.0, 1.0);
                }
            } else if let Some([ol, or]) = out.get_mut(n * 2..n * 2 + 2) {
                *ol = (*ol + l).clamp(-1.0, 1.0);
                *or = (*or + r).clamp(-1.0, 1.0);
            }
        }
    }
    for v in &mut out {
        if v.is_nan() {
            *v = 0.0;
        }
    }
    out
}

/// [`mix`] as a sound of its own.
pub fn mix_pcm(pieces: &[Piece], rate: u32, channels: u16, from: f64, frames: usize) -> Pcm {
    let samples = mix(pieces, rate, channels, from, frames).iter().map(|v| to_i16(*v)).collect();
    Pcm::new(rate, channels.clamp(1, 2), samples)
}
