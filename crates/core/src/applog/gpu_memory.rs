//! What the GPU holds of the app's, as the log tells it: the layers' textures against their
//! budget, the composite's, and (where the GPU's allocator says) all the memory taken and set
//! aside. Told at the first frame drawn and each time it grows or shrinks by [`STEP`]; looked at
//! once a second at most, so a frame costs a look at the clock.

use std::time::{Duration, Instant};

use super::notes::Limit;

/// How often the GPU's memory is looked at, at most.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// The change in it that is told.
pub(crate) const STEP: u64 = 256 << 20;
/// Its lines: the first twenty, then one a minute (three saved up).
pub(crate) const GPU_MEMORY: Limit = Limit { first: 20, every: Duration::from_secs(60), saved: 3 };

/// What the GPU holds, bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GpuMemory {
    /// The layers' textures, and the most they may take.
    pub(crate) layers: u64,
    pub(crate) budget: u64,
    /// The composite with its smaller copies and scratch textures.
    pub(crate) composite: u64,
    /// All the memory the GPU's allocator has given out and set aside, where it tells.
    pub(crate) allocated: Option<u64>,
    pub(crate) reserved: Option<u64>,
}

impl GpuMemory {
    /// What `renderer` holds on `device`.
    pub(crate) fn of(renderer: &tooncraft_gpu::Renderer, device: &tooncraft_gpu::wgpu::Device) -> GpuMemory {
        let bytes = renderer.texture_bytes();
        let report = device.generate_allocator_report();
        GpuMemory {
            layers: bytes.layers,
            budget: renderer.layer_budget(),
            composite: bytes.composite,
            allocated: report.as_ref().map(|r| r.total_allocated_bytes),
            reserved: report.as_ref().map(|r| r.total_reserved_bytes),
        }
    }

    /// What it comes to: all the allocator gave out where it tells, else the textures counted.
    fn total(&self) -> u64 {
        self.allocated.unwrap_or(self.layers.saturating_add(self.composite))
    }
}

/// The line telling `m`: `GPU memory: the layers' textures 412 MB of their 1024 MB budget, the
/// composite 64 MB; 530 MB taken of 768 MB set aside`.
pub(crate) fn gpu_memory_line(m: &GpuMemory) -> String {
    let mb = |b: u64| b >> 20;
    let mut line = format!(
        "the layers' textures {} MB of their {} MB budget, the composite {} MB",
        mb(m.layers),
        mb(m.budget),
        mb(m.composite)
    );
    match (m.allocated, m.reserved) {
        (Some(a), Some(r)) => line.push_str(&format!("; {} MB taken of {} MB set aside", mb(a), mb(r))),
        (Some(a), None) => line.push_str(&format!("; {} MB taken", mb(a))),
        _ => line.push_str("; the GPU tells nothing more"),
    }
    line
}

/// When the GPU's memory was last looked at and what was last told of it.
#[derive(Debug, Default)]
pub(crate) struct GpuMemoryWatch {
    looked: Option<Instant>,
    told: Option<u64>,
}

impl GpuMemoryWatch {
    /// A frame drawn at `now`: if it is time to look, what `read` says is looked at; the line to
    /// tell, when it is the first or it changed by [`STEP`].
    pub(crate) fn look(&mut self, now: Instant, read: impl FnOnce() -> GpuMemory) -> Option<String> {
        if self.looked.is_some_and(|at| now.saturating_duration_since(at) < LOOK_EVERY) {
            return None;
        }
        self.looked = Some(now);
        let m = read();
        let total = m.total();
        if self.told.is_some_and(|told| told.abs_diff(total) < STEP) {
            return None;
        }
        self.told = Some(total);
        Some(gpu_memory_line(&m))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(layers_mb: u64, allocated_mb: Option<u64>) -> GpuMemory {
        GpuMemory {
            layers: layers_mb << 20,
            budget: 1024 << 20,
            composite: 64 << 20,
            allocated: allocated_mb.map(|a| a << 20),
            reserved: allocated_mb.map(|a| (a + 238) << 20),
        }
    }

    /// The first frame tells it; then only a change of a step, looked at once a second: 6000
    /// frames at 60 a second, growing a megabyte a frame, tell a line each 256 MB or so.
    #[test]
    fn the_gpu_s_memory_is_told_at_first_and_as_it_changes_by_a_step() {
        let mut watch = GpuMemoryWatch::default();
        let start = Instant::now();
        let mut lines = Vec::new();
        let mut reads = 0;
        for frame in 0..6000u64 {
            let now = start + Duration::from_millis(frame * 1000 / 60);
            if let Some(line) = watch.look(now, || {
                reads += 1;
                held(100 + frame, Some(200 + frame))
            }) {
                lines.push(line);
            }
        }
        // looked at once a second (100 s), told at the start and at the first look after each
        // 256 MB grown (60 MB a second: each fifth look)
        assert!((100..=101).contains(&reads), "{reads}");
        assert_eq!(lines.len(), 20, "{lines:#?}");
        assert_eq!(
            lines[0],
            "the layers' textures 100 MB of their 1024 MB budget, the composite 64 MB; 200 MB taken of 438 MB set aside"
        );
        assert_eq!(
            gpu_memory_line(&held(5, None)),
            "the layers' textures 5 MB of their 1024 MB budget, the composite 64 MB; the GPU tells nothing more"
        );
    }
}
