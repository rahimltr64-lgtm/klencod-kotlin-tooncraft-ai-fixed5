//! What a stroke's line in the log says of its lag, after how it ended (see [`super::input`]): the
//! brush and its size, how long its samples took from coming in to the frame that first showed
//! them painted (median, 95th percentile, most), the frames made while it was laid (how many, their
//! median and slowest time), the most samples waiting in the queue at once and how many a frame
//! showed, and the time its stamps took to lay a frame on the processor and on the GPU.
//!
//! Cheap enough to watch every sample: a sample costs the push of the time it came, a frame a pass
//! over the samples it shows; the middles are worked out once, as the stroke ends.

use std::time::Duration;

use super::input::short;

/// The most samples' delays and frames' times a stroke keeps for its middles (a 240 Hz pen's four
/// and a half minutes); its counts and most go on past them.
const KEPT: usize = 1 << 16;

/// A stroke's lag as it is laid (see the module's note): told of its samples as they are taken
/// in, of each frame as it is gathered and as it is shown.
#[derive(Debug, Default)]
pub(crate) struct StrokeLag {
    /// The stroke's pointer while one is laid, its kind as the log names it, and its brush (name
    /// and size in pixels) when it paints.
    pointer: Option<u64>,
    kind: &'static str,
    brush: Option<(String, f32)>,
    /// When the samples taken into the stroke and not yet shown came (the session's clock,
    /// seconds), and how many of the first of them the frame being made shows (none while no
    /// frame of the stroke is being made).
    waiting: Vec<f64>,
    gathered: Option<usize>,
    /// Each sample's time from coming to being shown (ms, the first [`KEPT`]), how many were
    /// shown, and the longest.
    delays: Vec<f32>,
    shown: u32,
    delay_most: f32,
    /// Each frame's time (ms, the first [`KEPT`]), how many, and the slowest.
    frames: Vec<f32>,
    frame_count: u32,
    frame_most: f32,
    /// The most samples waiting in the queue at once.
    queued_most: usize,
    /// The stamps' clock as the stroke began (the processor's, the GPU's).
    stamps_from: (Duration, Duration),
}

impl StrokeLag {
    /// A stroke began with pointer `pointer` (of `kind`, as the log names it), with `brush` when it
    /// paints; `stamps` is the stamps' clock now (see `tooncraft_engine::paint::stamps_time`).
    pub(crate) fn began(
        &mut self,
        pointer: u64,
        kind: &'static str,
        brush: Option<(String, f32)>,
        stamps: (Duration, Duration),
    ) {
        self.forget();
        self.pointer = Some(pointer);
        self.kind = kind;
        self.brush = brush;
        self.stamps_from = stamps;
    }

    /// A sample of pointer `pointer` that came at `arrived` (the session's clock) was taken in:
    /// one of the stroke's when it is its pointer's.
    pub(crate) fn taken(&mut self, pointer: u64, arrived: f64) {
        if self.pointer == Some(pointer) && arrived.is_finite() && self.waiting.len() < KEPT {
            self.waiting.push(arrived);
        }
    }

    /// `waiting` samples waited in the queue to be taken in together.
    pub(crate) fn queued(&mut self, waiting: usize) {
        if self.pointer.is_some() {
            self.queued_most = self.queued_most.max(waiting);
        }
    }

    /// A frame is gathered: it shows the samples taken in so far.
    pub(crate) fn gathered(&mut self) {
        if self.pointer.is_some() {
            self.gathered = Some(self.waiting.len());
        }
    }

    /// The frame last gathered was shown at `now` (the session's clock), made in `took`.
    pub(crate) fn shown(&mut self, now: f64, took: Duration) {
        let Some(gathered) = self.gathered.take() else { return };
        let gathered = gathered.min(self.waiting.len());
        for arrived in self.waiting.drain(..gathered) {
            let delay = ((now - arrived).max(0.0) * 1000.0) as f32;
            self.shown = self.shown.saturating_add(1);
            self.delay_most = self.delay_most.max(delay);
            if self.delays.len() < KEPT {
                self.delays.push(delay);
            }
        }
        let took = took.as_secs_f32() * 1000.0;
        self.frame_count = self.frame_count.saturating_add(1);
        self.frame_most = self.frame_most.max(took);
        if self.frames.len() < KEPT {
            self.frames.push(took);
        }
    }

    /// The stroke ended (`stamps`, the stamps' clock now): what its line says of its lag, and it is
    /// forgotten. None when no stroke was being watched.
    pub(crate) fn ended(&mut self, stamps: (Duration, Duration)) -> Option<String> {
        self.pointer?;
        let words = self.words(stamps);
        self.forget();
        Some(words)
    }

    /// `“Pencil” at 12 px; pen to paint 21 ms median, 38 ms p95, 64 ms at most; 84 frames, 9.2 ms
    /// median, 31 ms slowest; at most 12 samples waiting at once, 2.5 a frame; stamps 4.1 ms a
    /// frame on the processor, 0.0 ms on the GPU`.
    fn words(&mut self, stamps: (Duration, Duration)) -> String {
        let mut parts = Vec::with_capacity(5);
        if let Some((name, size)) = &self.brush {
            parts.push(format!("“{name}” at {} px", short(*size)));
        }
        if self.shown > 0 {
            parts.push(format!(
                "{} to paint {} ms median, {} ms p95, {} ms at most",
                self.kind,
                short(percentile(&mut self.delays, 0.5)),
                short(percentile(&mut self.delays, 0.95)),
                short(self.delay_most)
            ));
        } else {
            parts.push(format!("{} to paint: no sample shown while it was laid", self.kind));
        }
        let frames = self.frame_count;
        if frames > 0 {
            parts.push(format!(
                "{frames} frames, {} ms median, {} ms slowest",
                short(percentile(&mut self.frames, 0.5)),
                short(self.frame_most)
            ));
        } else {
            parts.push("no frame drawn while it was laid".to_owned());
        }
        let mut queue = format!("at most {} samples waiting at once", self.queued_most);
        if frames > 0 {
            queue.push_str(&format!(", {:.1} a frame", self.shown as f32 / frames as f32));
        }
        parts.push(queue);
        let cpu = stamps.0.saturating_sub(self.stamps_from.0).as_secs_f32() * 1000.0;
        let gpu = stamps.1.saturating_sub(self.stamps_from.1).as_secs_f32() * 1000.0;
        if frames > 0 {
            let per = frames as f32;
            parts.push(format!(
                "stamps {} ms a frame on the processor, {} ms on the GPU",
                short(cpu / per),
                short(gpu / per)
            ));
        } else {
            parts.push(format!("stamps {} ms on the processor, {} ms on the GPU", short(cpu), short(gpu)));
        }
        parts.join("; ")
    }

    /// Ready for the next stroke (what it holds kept, emptied).
    fn forget(&mut self) {
        self.pointer = None;
        self.brush = None;
        self.waiting.clear();
        self.gathered = None;
        self.delays.clear();
        self.shown = 0;
        self.delay_most = 0.0;
        self.frames.clear();
        self.frame_count = 0;
        self.frame_most = 0.0;
        self.queued_most = 0;
    }
}

/// The `p` (0..1) nearest-rank percentile of `values` (sorted here), 0 when there are none.
fn percentile(values: &mut [f32], p: f32) -> f32 {
    values.sort_unstable_by(f32::total_cmp);
    let rank = (p * values.len() as f32).ceil() as usize;
    values.get(rank.saturating_sub(1)).copied().unwrap_or(0.0)
}

#[cfg(test)]
#[path = "stroke_lag/tests.rs"]
mod tests;
