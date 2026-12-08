//! Frame markers: named stretches of a clip's frames (one frame or several), shown on the
//! timeline's ruler. A symbol layer's Time card offers its clip's markers (Select From Markers):
//! picking one keys the symbol's Time to play that stretch from the current frame.
//!
//! A clip's markers keep the order they were made in; everything that shows them sorts them by
//! their first frame. Two markers never share a frame.

use serde_json::{Value, json};

use crate::colour::Rgba;
use crate::easing::{EaseKind, Easing};
use crate::keyframes::{INT, KeyValue, Keyframes};
use crate::projfile::json::{bool_at, i64_at, str_at};
use crate::symbol::TIME;

/// The record's version.
pub const VERSION: i64 = 1;

/// One marker: its first and last frames (from 1, the last included), its comment, its colour (none:
/// the theme's accent) and whether a pick of it loops.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameMarker {
    pub start: u32,
    pub end: u32,
    pub comment: String,
    pub colour: Option<Rgba>,
    pub looped: bool,
}

impl FrameMarker {
    /// A new marker on frame `frame` alone.
    pub fn at(frame: u32) -> FrameMarker {
        let f = frame.max(1);
        FrameMarker { start: f, end: f, comment: String::new(), colour: None, looped: false }
    }

    pub fn covers(&self, frame: u32) -> bool {
        frame >= self.start && frame <= self.end
    }

    /// Whether it shares a frame with `other`.
    pub fn overlaps(&self, other: &FrameMarker) -> bool {
        self.start <= other.end && other.start <= self.end
    }

    /// The marker from a clip record's list item (none when it holds no frames).
    pub fn read(v: &Value) -> Option<FrameMarker> {
        let frame = |key| i64_at(v, key).map(|f| f.clamp(1, i64::from(u32::MAX)) as u32);
        let start = frame("s")?;
        let end = frame("e").unwrap_or(start).max(start);
        let colour = v.get("cl").filter(|c| c.is_object()).map(|c| {
            let at = |k: &str| c.get(k).and_then(Value::as_f64).map_or(0.0, |x| x.clamp(0.0, 1.0) as f32);
            Rgba::new(at("r"), at("g"), at("b"), 1.0)
        });
        Some(FrameMarker {
            start,
            end,
            comment: str_at(v, "cm").unwrap_or_default().to_owned(),
            colour,
            looped: bool_at(v, "l").unwrap_or(false),
        })
    }

    /// The list item a clip record keeps (`l` only when on).
    pub fn json(&self) -> Value {
        let colour = self.colour.map_or(Value::Null, |c| json!({"r": c.r, "g": c.g, "b": c.b}));
        let mut v = json!({"v": VERSION, "s": self.start, "e": self.end, "cm": self.comment, "cl": colour});
        if self.looped
            && let Value::Object(m) = &mut v
        {
            m.insert("l".into(), json!(true));
        }
        v
    }
}

/// A clip record's markers (`ma`), leniently: items without frames, and those sharing a frame with
/// one before them, left out.
pub fn read_all(v: Option<&Value>) -> Vec<FrameMarker> {
    let mut out: Vec<FrameMarker> = Vec::new();
    for m in v.and_then(Value::as_array).into_iter().flatten().filter_map(FrameMarker::read) {
        if out.iter().all(|o| !o.overlaps(&m)) {
            out.push(m);
        }
    }
    out
}

/// The markers' indices sorted by their first frame.
pub fn by_start(markers: &[FrameMarker]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..markers.len()).collect();
    order.sort_by_key(|&i| markers.get(i).map_or(0, |m| m.start));
    order
}

/// Whether `m` can stand in place `index` of `markers` (or join them, `index` past the end): its
/// first frame from 1, its last not before its first, no frame shared with another.
pub fn fits(markers: &[FrameMarker], index: usize, m: &FrameMarker) -> bool {
    m.start >= 1 && m.end >= m.start && markers.iter().enumerate().all(|(i, o)| i == index || !o.overlaps(m))
}

/// Keys a symbol's Time (`keys`, counted from `at` = the current frame in the layer's frames) to
/// play `m` from there: its first frame at `at` (held when it is one frame, else running on
/// evenly), and for a stretch of n = last − first frames its last frame at `at` + n (the Time keys
/// in between first taken away when n ≥ 2), held, or looping back over the stretch when the marker
/// loops and n ≥ 2.
pub fn pick(keys: &mut Keyframes, at: i64, m: &FrameMarker) {
    let (s, e) = (i64::from(m.start), i64::from(m.end));
    let Some(c) = keys.channel_mut(TIME, INT) else { return };
    let kind = if s == e { EaseKind::Hold } else { EaseKind::Linear };
    c.set(at, KeyValue::Int(s), &Easing::new(kind));
    let n = e - s;
    if n <= 0 {
        return;
    }
    if n >= 2 {
        for f in at + 1..=at + n {
            c.remove(f);
        }
    }
    let end = if m.looped && n >= 2 { Easing::new(EaseKind::Loop) } else { Easing::new(EaseKind::Hold) };
    c.set(at + n, KeyValue::Int(e), &end);
}

#[cfg(test)]
mod tests;
