//! An export's frames made ahead of the job on threads of their own, handed out in order.
//!
//! One thread gives the frames' symbol layers their pictures in turn, on a copy of each scene it
//! keeps (a symbol's frames drawn for one frame serve the next, as the canvas keeps them); workers
//! draw the frames, several at once, each making of its frame what the export needs (the encoder's
//! planes, a picture file, a ProRes frame, or the pixels as drawn). The job takes them in order,
//! a few frames ahead of it at most, as many workers as the processor has cores to spare and the
//! memory free allows. Stopping lets every thread go at its next look, without waiting for it.
//!
//! A frame smoothed (several drawings shifted by parts of a pixel, averaged) is smoothed on the GPU
//! the canvas draws on where there is one ([`GpuSmoothing`]): each worker lays its frame's passes
//! out, then the GPU composites and averages them, a frame at a time. Where the GPU can't (another
//! size than the canvas's, the nearest pixels) the processor smooths the frame; a GPU that fails
//! once is left for the rest of the export.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use parking_lot::{Condvar, Mutex};
use tooncraft_engine::export::frames::At;
use tooncraft_engine::export::image::{self, ImageFormat};
use tooncraft_engine::export::render::{self, Antialiasing, Resampling};
use tooncraft_engine::export::{prores, yuv};
use tooncraft_engine::nested::Nested;
use tooncraft_engine::project::{Clip, Project};
use tooncraft_engine::symbol::SymbolPictures;
use tooncraft_gpu::{DeviceWatch, Smoother, wgpu};

/// What a frame is drawn from: a scene's frame, or a drawing on its own (its clip made by the job).
pub(crate) enum Source {
    Frame(At),
    Drawing(Box<Clip>),
}

/// What a worker makes of a frame once drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Make {
    /// The premultiplied pixels as drawn.
    Pixels,
    /// The planes the system's encoder takes: I420, or NV12 with `interleaved`.
    Planes { interleaved: bool },
    /// A picture file of `format` (`quality` JPEG's).
    Picture { format: ImageFormat, quality: f32 },
    /// A ProRes 4444 frame.
    ProRes,
}

/// How the frames are drawn: their size, how layers are brought to it, the smoothing, the size
/// effects are worked on within.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Drawn {
    pub width: u32,
    pub height: u32,
    pub resampling: Resampling,
    pub aa: Antialiasing,
    pub cap: u32,
}

/// What came of asking for a frame.
#[derive(Debug, PartialEq)]
pub(crate) enum Got {
    Made(Vec<u8>),
    /// It couldn't be made (its picture couldn't be encoded, or its worker failed).
    Failed,
    /// The frames were stopped.
    Stopped,
    /// Not one of those made ahead (asked out of turn): the job makes it itself.
    Missing,
}

/// The frames under way, shared by the job and the threads.
#[derive(Default)]
struct Line {
    /// Frames given their symbols' pictures, for the workers: their place, clip and frame.
    ready: VecDeque<(usize, Arc<Clip>, u32)>,
    /// Frames made, by their place, waiting to be taken (none: failed).
    made: BTreeMap<usize, Option<Vec<u8>>>,
    /// The place of the frame the job takes next, and of the next the symbols' thread gives.
    taken: usize,
    given: usize,
    stop: bool,
    /// The symbols' thread failed: the frames it hadn't given never come.
    broken: bool,
}

struct Shared {
    line: Mutex<Line>,
    changed: Condvar,
}

impl Shared {
    fn stop(&self) {
        self.line.lock().stop = true;
        self.changed.notify_all();
    }
}

/// Stops an export's frames from anywhere (the interface's Cancel while the job waits for one).
#[derive(Clone)]
pub(crate) struct Stopper(Arc<Shared>);

impl Stopper {
    pub(crate) fn stop(&self) {
        self.0.stop();
    }
}

impl std::fmt::Debug for Stopper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Stopper")
    }
}

/// The most bytes of vector layers drawn again for a frame's smoothing passes laid out before the
/// GPU is free for them (those after are laid out as it takes them).
const READY_BYTES: u64 = 64 << 20;

/// The GPU the canvas draws on, for the exports' smoothing: its device and queue, and what watches
/// the device where something does.
#[derive(Clone, Debug)]
pub(crate) struct ExportGpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub watch: Option<DeviceWatch>,
}

/// An export's smoothing on the GPU, shared by its workers: the GPU, what smooths on it (made when
/// first needed, its textures within `budgets`), whether it failed (the processor smooths from
/// then on), and how many frames it smoothed.
#[derive(Debug)]
pub(crate) struct GpuSmoothing {
    gpu: ExportGpu,
    budgets: (u64, u64),
    smoother: Mutex<Option<Smoother>>,
    failed: std::sync::atomic::AtomicBool,
    pub smoothed: std::sync::atomic::AtomicU64,
}

impl GpuSmoothing {
    /// Smoothing on `gpu`, on a device of `total` bytes of memory where that is known: its
    /// pictures' textures within half the canvas's share (the canvas keeps its own meanwhile).
    pub(crate) fn new(gpu: ExportGpu, total: Option<u64>) -> GpuSmoothing {
        GpuSmoothing {
            gpu,
            budgets: (tooncraft_gpu::layer_budget_for(total) / 2, tooncraft_gpu::nested_budget_for(total)),
            smoother: Mutex::new(None),
            failed: std::sync::atomic::AtomicBool::new(false),
            smoothed: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Frame `frame` of `clip` drawn as `drawn` says, smoothed on the GPU where it can be (the
    /// passes laid out here, composited and averaged there, one frame at a time), else on the
    /// processor; a GPU that fails once is left for the rest of the export.
    pub(crate) fn draw(&self, clip: &Clip, project: &Project, frame: u32, drawn: Drawn) -> Vec<u8> {
        let canvas = (project.width, project.height);
        let Drawn { width, height, resampling, aa, cap } = drawn;
        let ok = !self.failed.load(std::sync::atomic::Ordering::Relaxed)
            && Smoother::fits(&self.gpu.device, (width, height))
            && self.gpu.watch.as_ref().is_none_or(|w| !w.is_lost());
        if !ok {
            return render::frame_smoothed(clip, &project.file, frame, canvas, width, height, resampling, cap, aa);
        }
        // (a frame the GPU doesn't smooth drawn here, its effects worked out once)
        let layout = match render::smoothing(clip, &project.file, frame, canvas, width, height, resampling, cap, aa) {
            render::Smoothing::Drawn(px) => return px,
            render::Smoothing::Passes(layout) => layout,
        };
        {
            // the first passes laid out here, beside the other workers' (their vector layers drawn
            // again within READY_BYTES), the rest as the GPU takes them
            let mut ready: Vec<Option<Arc<Nested>>> = Vec::new();
            let mut bytes = 0u64;
            while ready.len() < layout.len() && bytes < READY_BYTES {
                let pass = layout.pass(ready.len());
                bytes += pass.made;
                ready.push(Some(pass));
            }
            let mut pass = |k: usize| ready.get_mut(k).and_then(Option::take).unwrap_or_else(|| layout.pass(k));
            let mut smoother = self.smoother.lock();
            let s = smoother.get_or_insert_with(|| {
                let mut s = Smoother::new(&self.gpu.device);
                s.set_budgets(self.budgets.0, self.budgets.1);
                s
            });
            let watch = self.gpu.watch.clone();
            let lost = move || watch.as_ref().is_some_and(DeviceWatch::is_lost);
            match s.smoothed(&self.gpu.device, &self.gpu.queue, layout.len(), layout.size(), &mut pass, lost) {
                Ok(px) => {
                    self.smoothed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    return px;
                }
                Err(e) => {
                    self.failed.store(true, std::sync::atomic::Ordering::Relaxed);
                    crate::applog::work::told(
                        "export",
                        true,
                        &format!("smoothing on the GPU failed ({e}): smoothed on the processor from here on"),
                    );
                }
            }
        }
        render::frame_smoothed(clip, &project.file, frame, canvas, width, height, resampling, cap, aa)
    }
}

/// Frame `frame` of `clip` drawn as `drawn` says: smoothed on the GPU where `gpu` can, else on the
/// processor.
pub(crate) fn draw_frame(
    clip: &Clip,
    project: &Project,
    frame: u32,
    drawn: Drawn,
    gpu: Option<&GpuSmoothing>,
) -> Vec<u8> {
    match gpu {
        Some(g) => g.draw(clip, project, frame, drawn),
        None => {
            let Drawn { width, height, resampling, aa, cap } = drawn;
            let canvas = (project.width, project.height);
            render::frame_smoothed(clip, &project.file, frame, canvas, width, height, resampling, cap, aa)
        }
    }
}

/// The frames a job will ask for, made ahead of it once it first asks.
pub(crate) struct Ahead {
    shared: Arc<Shared>,
    project: Arc<Project>,
    /// The steps' places that are frames, in order, with what each is drawn from (taken by the
    /// threads when they start).
    order: Vec<usize>,
    sources: Option<Vec<Source>>,
    drawn: Drawn,
    /// Where frames are smoothed on the GPU, when the job has one.
    gpu: Option<Arc<GpuSmoothing>>,
    /// How many workers, what they make (none until the job first asks), and whether they run.
    workers: usize,
    make: Option<Make>,
    running: bool,
}

/// The most frames drawn at once.
pub(crate) const MOST_WORKERS: usize = 8;

/// The bytes a frame takes while it is drawn `width` × `height`, the pictures it is laid from
/// aside: the frame, the copy a layer is brought to size in, a vector layer drawn again, a picture
/// placed; smoothed, the sum of its passes (four bytes a channel) and the pass under way.
pub(crate) fn frame_bytes(width: u32, height: u32, smoothed: bool) -> u64 {
    let px = u64::from(width.max(1)) * u64::from(height.max(1)) * 4;
    if smoothed { px * 10 } else { px * 5 }
}

/// How many frames are drawn at once: a core kept for the rest of the app (and the job taking
/// them), at most [`MOST_WORKERS`], within `budget` bytes of memory; one at least.
pub(crate) fn workers(cores: usize, width: u32, height: u32, smoothed: bool, budget: u64) -> usize {
    let by_memory = usize::try_from(budget / frame_bytes(width, height, smoothed).max(1)).unwrap_or(usize::MAX);
    cores.saturating_sub(1).min(MOST_WORKERS).min(by_memory).max(1)
}

/// The memory an export's frames may take while drawn: a fifth of what is free (where the system
/// says; the symbols' frames kept and the rest of the app need theirs), else an eighth of all
/// there is, else a gigabyte; within 64 MB and 2 GB.
pub(crate) fn memory_budget(available: Option<u64>, total: Option<u64>) -> u64 {
    let budget = available.map(|a| a / 5).or(total.map(|t| t / 8)).unwrap_or(1 << 30);
    budget.clamp(64 << 20, 2 << 30)
}

impl Ahead {
    /// The frames of `sources` (at the steps' places `order`) of `project`, drawn as `drawn` says,
    /// on `workers` threads once the job first asks for one.
    pub(crate) fn new(
        project: Arc<Project>,
        order: Vec<usize>,
        sources: Vec<Source>,
        drawn: Drawn,
        workers: usize,
        gpu: Option<Arc<GpuSmoothing>>,
    ) -> Ahead {
        let shared = Arc::new(Shared { line: Mutex::new(Line::default()), changed: Condvar::new() });
        let workers = workers.max(1);
        Ahead { shared, project, order, sources: Some(sources), drawn, gpu, workers, make: None, running: false }
    }

    pub(crate) fn stopper(&self) -> Stopper {
        Stopper(Arc::clone(&self.shared))
    }

    /// How many frames are drawn at once.
    pub(crate) fn worker_count(&self) -> usize {
        self.workers
    }

    /// The frame at step `step`, made as `make` says: the threads started at the first ask (a
    /// different `make` later is made by the job itself), then waited for in turn.
    pub(crate) fn take(&mut self, step: usize, make: Make) -> Got {
        if self.make.is_none() {
            self.make = Some(make);
            self.running = self.start(make);
        }
        if !self.running || self.make != Some(make) {
            return Got::Missing;
        }
        let Some(place) = self.order.iter().position(|&s| s == step) else { return Got::Missing };
        let mut line = self.shared.line.lock();
        if place < line.taken {
            return Got::Missing;
        }
        // frames skipped over go
        if place > line.taken {
            line.made.retain(|&p, _| p >= place);
            line.taken = place;
            self.shared.changed.notify_all();
        }
        loop {
            if line.stop {
                return Got::Stopped;
            }
            if let Some(made) = line.made.remove(&place) {
                line.taken = place + 1;
                self.shared.changed.notify_all();
                return made.map_or(Got::Failed, Got::Made);
            }
            if line.broken && place >= line.given {
                return Got::Failed;
            }
            self.shared.changed.wait(&mut line);
        }
    }

    /// Starts the threads; false when none would start (the job then draws each frame itself).
    fn start(&mut self, make: Make) -> bool {
        let Some(sources) = self.sources.take() else { return false };
        let window = self.workers + 2;
        let (shared, project) = (Arc::clone(&self.shared), Arc::clone(&self.project));
        let giver = std::thread::Builder::new().name("export symbols".into()).spawn(move || {
            let gave = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                give_symbols(&shared, &project, sources, window);
            }));
            if gave.is_err() {
                shared.line.lock().broken = true;
                shared.changed.notify_all();
            }
        });
        if giver.is_err() {
            return false;
        }
        let mut started = 0;
        for n in 0..self.workers {
            let (shared, project, drawn) = (Arc::clone(&self.shared), Arc::clone(&self.project), self.drawn);
            let gpu = self.gpu.clone();
            let spawned = std::thread::Builder::new()
                .name(format!("export frames {n}"))
                .spawn(move || draw_frames(&shared, &project, drawn, make, gpu.as_deref()));
            started += usize::from(spawned.is_ok());
        }
        if started == 0 {
            self.shared.stop();
            return false;
        }
        self.workers = started;
        true
    }
}

impl Drop for Ahead {
    fn drop(&mut self) {
        // (the threads go at their next look; nothing waits for them)
        self.shared.stop();
    }
}

/// The symbols' thread: each frame in turn given its symbol layers' pictures (on a copy of its
/// scene kept from frame to frame, the symbols' frames kept alongside), no more than `window`
/// frames ahead of the job.
fn give_symbols(shared: &Shared, project: &Project, sources: Vec<Source>, window: usize) {
    let mut scenes: HashMap<usize, Clip> = HashMap::new();
    let mut pictures: SymbolPictures = project.waiting_pictures();
    for (place, source) in sources.into_iter().enumerate() {
        {
            let mut line = shared.line.lock();
            while !line.stop && place >= line.taken + window {
                shared.changed.wait(&mut line);
            }
            if line.stop {
                return;
            }
            // (frames the job skipped over aren't made)
            if place < line.taken {
                continue;
            }
        }
        let (clip, frame) = match source {
            Source::Frame(at) => {
                let Some(scene) = project.scenes.get(at.scene) else {
                    let mut line = shared.line.lock();
                    line.made.insert(place, None);
                    line.given = place + 1;
                    drop(line);
                    shared.changed.notify_all();
                    continue;
                };
                let kept = scenes.entry(at.scene).or_insert_with(|| scene.clone());
                project.show_symbols_for_export(kept, at.frame, &mut pictures);
                (Arc::new(kept.clone()), at.frame)
            }
            Source::Drawing(clip) => {
                let canvas = (project.width, project.height);
                (Arc::new(project.with_symbols_at(&clip, 1, canvas)), 1)
            }
        };
        // past the heap's limit the symbols' frames kept go (drawn again as needed)
        if tooncraft_engine::memory::over_limit() {
            pictures.forget();
        }
        let mut line = shared.line.lock();
        line.ready.push_back((place, clip, frame));
        line.given = place + 1;
        drop(line);
        shared.changed.notify_all();
    }
}

/// A worker: frames taken in turn, drawn, made into what the export needs.
fn draw_frames(shared: &Shared, project: &Project, drawn: Drawn, make: Make, gpu: Option<&GpuSmoothing>) {
    loop {
        let (place, clip, frame) = {
            let mut line = shared.line.lock();
            loop {
                if line.stop {
                    return;
                }
                if let Some(next) = line.ready.pop_front() {
                    break next;
                }
                shared.changed.wait(&mut line);
            }
        };
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let px = draw_frame(&clip, project, frame, drawn, gpu);
            drop(clip);
            finish(px, drawn.width, drawn.height, make)
        }))
        .ok()
        .flatten();
        let mut line = shared.line.lock();
        // (one the job skipped over meanwhile isn't kept)
        if place >= line.taken {
            line.made.insert(place, made);
        }
        drop(line);
        shared.changed.notify_all();
    }
}

/// A frame's pixels (`width` × `height`) made as `make` says.
pub(crate) fn finish(px: Vec<u8>, width: u32, height: u32, make: Make) -> Option<Vec<u8>> {
    match make {
        Make::Pixels => Some(px),
        Make::Planes { interleaved: true } => Some(yuv::nv12(&px, width, height)),
        Make::Planes { interleaved: false } => Some(yuv::i420(&px, width, height)),
        Make::Picture { format, quality } => image::encode(format, width, height, &px, quality),
        Make::ProRes => Some(prores::encode(&px, width, height)),
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod counts {
    use super::*;

    #[test]
    fn frames_drawn_at_once_keep_a_core_spare_and_within_the_memory() {
        // 16 cores, plenty of memory: the most
        assert_eq!(workers(16, 1920, 1080, true, 2 << 30), MOST_WORKERS);
        // 8 cores: seven
        assert_eq!(workers(8, 1920, 1080, false, 2 << 30), 7);
        // a smoothed 1080p frame takes some 83 MB: 400 MB holds five
        assert_eq!(frame_bytes(1920, 1080, true), 82_944_000);
        assert_eq!(workers(8, 1920, 1080, true, 400 << 20), 5);
        assert_eq!(workers(8, 1920, 1080, true, 300 << 20), 3);
        // never none
        assert_eq!(workers(1, 1920, 1080, true, 1), 1);
        assert_eq!(workers(8, 8192, 8192, true, 64 << 20), 1);
        // the budget: a fifth of what is free, else an eighth of all, else a gigabyte
        assert_eq!(memory_budget(Some(5 << 30), Some(12 << 30)), 1 << 30);
        assert_eq!(memory_budget(None, Some(8 << 30)), 1 << 30);
        assert_eq!(memory_budget(None, None), 1 << 30);
        assert_eq!(memory_budget(Some(100 << 20), None), 64 << 20);
        assert_eq!(memory_budget(Some(64 << 30), None), 2 << 30);
        // a tablet of 4 GB with 1.6 GB free: four smoothed 1080p frames at once (some 330 MB)
        let tablet = memory_budget(Some(1638 << 20), Some(3891 << 20));
        assert_eq!(workers(8, 1920, 1080, true, tablet), 4);
    }
}
