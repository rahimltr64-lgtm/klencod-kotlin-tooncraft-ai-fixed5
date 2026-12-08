//! The time a PSD keeps: a video timeline's rate and length (resource 1075) and each layer's span
//! in it, a frame animation's frames and their delays (resource 4000) and each layer's state on
//! them (the records' metadata, `shmd`).

use super::descriptor::{Descriptor, Value, versioned};
use super::{Cursor, Psd, Record};

/// A video timeline's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timeline {
    /// Frames a second.
    pub fps: f64,
    /// Its length, seconds.
    pub duration: f64,
}

/// A frame animation: its frames' ids and delays (hundredths of a second), as its frame list
/// gives them, and the active one's place among them (its first set's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameAnimation {
    pub frames: Vec<(u32, u32)>,
    pub active: Option<usize>,
}

/// A layer's state over some of a frame animation's frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameState {
    /// Shown or hidden (none: as the layer is).
    pub shown: Option<bool>,
    /// The frames (by id) it holds for.
    pub frames: Vec<u32>,
    /// Moved by this much (pixels).
    pub offset: Option<(f64, f64)>,
    /// At this opacity, 0..1.
    pub opacity: Option<f64>,
}

/// A layer's place on a video timeline, seconds: where its clip starts, and where it shows from
/// and to, counted from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeSpan {
    pub start: f64,
    pub in_time: f64,
    pub out_time: f64,
}

/// A time given as a fraction (`numerator` / `denominator` seconds).
pub fn seconds(d: &Descriptor) -> Option<f64> {
    let n = d.number("numerator")?;
    let den = d.number("denominator")?;
    (den != 0.0).then(|| n / den)
}

impl Psd<'_> {
    /// The video timeline, if the file has one.
    pub fn timeline(&self) -> Option<Timeline> {
        let d = versioned(self.resource(1075)?).ok()?;
        let fps = d.number("frameRate").filter(|v| v.is_finite() && *v > 0.0)?;
        let duration = d.object("duration").and_then(seconds).unwrap_or(0.0);
        Some(Timeline { fps, duration })
    }

    /// The frame animation, if the file has one with frames.
    pub fn frame_animation(&self) -> Option<FrameAnimation> {
        let data = self.resource(4000)?;
        let mut c = Cursor::new(data);
        if c.take(4).ok()? != b"mani" {
            return None;
        }
        let _plugin = c.key().ok()?;
        let n = c.u32().ok()? as usize;
        let inner = c.take(n.min(c.left())).ok()?;
        let mut c = Cursor::new(inner);
        // its blocks: the animation's descriptor among them
        while c.left() >= 12 {
            if c.take(4).ok()? != b"8BIM" {
                return None;
            }
            let key = c.key().ok()?;
            let n = c.u32().ok()? as usize;
            let data = c.take(n.min(c.left())).ok()?;
            if &key == b"AnDs" {
                let d = versioned(data).ok()?;
                let frames: Vec<(u32, u32)> = d
                    .list("FrIn")?
                    .iter()
                    .filter_map(Value::object)
                    .map(|f| {
                        let id = f.number("FrID").unwrap_or(0.0).max(0.0) as u32;
                        let delay = f.number("FrDl").unwrap_or(0.0).max(0.0) as u32;
                        (id, delay)
                    })
                    .collect();
                let active = d
                    .list("FSts")
                    .and_then(|s| s.first())
                    .and_then(Value::object)
                    .and_then(|s| s.number("AFrm"))
                    .filter(|v| *v >= 0.0)
                    .map(|v| v as usize);
                return (!frames.is_empty()).then_some(FrameAnimation { frames, active });
            }
            // blocks padded to even
            if n % 2 == 1 && c.left() > 0 {
                let _ = c.skip(1);
            }
        }
        None
    }
}

impl Record<'_> {
    /// The descriptor of its metadata item `key` (`mlst` a frame animation's states, `tmln` a video
    /// timeline's span).
    pub fn metadata(&self, key: &[u8; 4]) -> Option<Descriptor> {
        let data = self.block(b"shmd")?;
        let mut c = Cursor::new(data);
        let n = c.u32().ok()?;
        for _ in 0..n.min(256) {
            if c.take(4).ok()? != b"8BIM" {
                return None;
            }
            let k = c.key().ok()?;
            c.skip(4).ok()?;
            let len = c.u32().ok()? as usize;
            let item = c.take(len.min(c.left())).ok()?;
            if &k == key {
                return versioned(item).ok();
            }
        }
        None
    }

    /// Its states over a frame animation's frames, in order.
    pub fn frame_states(&self) -> Vec<FrameState> {
        let Some(d) = self.metadata(b"mlst") else { return Vec::new() };
        d.list("LaSt")
            .unwrap_or_default()
            .iter()
            .filter_map(Value::object)
            .map(|s| FrameState {
                shown: s.bool("enab"),
                frames: s
                    .list("FrLs")
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Value::number)
                    .map(|v| v.max(0.0) as u32)
                    .collect(),
                offset: s.object("Ofst").and_then(|o| Some((o.number("Hrzn")?, o.number("Vrtc")?))),
                opacity: s.object("blendOptions").and_then(|b| b.number("Opct")).map(|v| v / 100.0),
            })
            .collect()
    }

    /// Its span on a video timeline: its start, and its in and out points from there, seconds.
    pub fn time_span(&self) -> Option<TimeSpan> {
        let d = self.metadata(b"tmln")?;
        let scope = d.object("timeScope")?;
        let time = |k: &str| scope.object(k).and_then(seconds);
        let start = time("Strt").unwrap_or(0.0);
        let out = time("outTime").or_else(|| time("duration"))?;
        Some(TimeSpan { start, in_time: time("inTime").unwrap_or(0.0), out_time: out })
    }
}
