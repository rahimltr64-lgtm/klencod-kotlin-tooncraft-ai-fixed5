//! ToonCraft's GPU renderer (wgpu): drawings, layers, compositing and presenting the canvas to a
//! window surface, for what `tooncraft-engine` describes.
//!
//! The core describes a frame as its layers back to front (each a picture with an opacity and
//! perhaps a tint: the onion skin's neighbours are layers too). The renderer keeps a texture per
//! picture, sending only the tiles whose version changed; composites them over the paper into a
//! canvas texture (with smaller copies for zooming out) only when the frame's revision or the
//! composite's area changes; and every time draws that canvas into the target through the view.
//! The composite covers the page and, past its edges, whatever of the layers reaches into the
//! part of the plane the view shows: layers moved or scaled past the page show over the surround,
//! the paper only on the page (or, an infinite paper, everywhere: the screen round the canvas then
//! takes its colour in place of the surround and the grid). While there is a selection, the screen
//! outside it is hatched over everything.
//!
//! Groups are laid together in a scratch texture and then laid on as one: a masked group (a base
//! and the layers clipped to it, its base alone in a second texture, laid on through its alpha) and
//! an isolated one (a row below full opacity or with a mode of its own, the onion skin's
//! neighbours). A layer or group with a blend mode is laid onto a copy of what is under it.
//!
//! GPU memory is bounded. A picture's texture covers only its painted tiles (and a margin). The
//! textures of pictures the frame doesn't show are kept while all the layer textures take less than
//! [`UNSHOWN_BUDGET`] (the least recently drawn go first); and when the frame shows more than the
//! layer budget ([`LAYER_BUDGET`], [`layer_budget_for`]), the frame is laid in turns,
//! each turn's pictures sent, drawn and let go of before the next is sent, but for the item
//! changing and those over it while they fit; what lies under the item changing is kept as one
//! picture, so that while it changes (a stroke, a drag) only it and what is over it are drawn
//! again. The composite's own textures (its smaller copies, the groups' scratch textures, the
//! copy under a blend mode, that picture) keep within [`COMPOSITE_BUDGET`]: the composite reaches
//! no further past the page than they fit.
//!
//! A symbol layer's frame laid out (see `tooncraft_engine::nested`) is composited first in a
//! texture of its own, the frames inside it before it, and laid in place of its picture. These
//! passes do the processor's sums (each picture placed and rounded to bytes, laid over and rounded
//! again; a group's colour rounded before it is laid), so what they make is what the processor's
//! drawing of the symbol would hold, within a level. A frame laid out the same is composited once
//! and kept (within [`NESTED_BUDGET`]) for the composites after. The passes stay within the
//! budgets as they go: each one's pictures are sent just before it, those of the passes before
//! letting go past the layer budget, and frames already laid in all their holders past the frames'
//! budget. A frame carrying effects (a symbol layer's that the GPU runs: see `effects`) has them
//! run over its composite, each a pass, before anything lays it.
//!
//! An export's smoothing ([`Smoother`]) composites each of a frame's passes the same way (each a
//! frame laid out, shifted by part of a pixel), adds their bytes into whole-number sums and reads
//! back the sums' nearest whole share: the processor's average of its drawings, within a level.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

use tooncraft_engine::brush::BlendMode;
use tooncraft_engine::effects::render::{self, FullWork};
use tooncraft_engine::geom::{Affine, IRect};
use tooncraft_engine::layered::Layered;
use tooncraft_engine::nested::{Nested, tile_aligned};
use tooncraft_engine::raster::{Raster, TILE, TILE_BYTES};
use tooncraft_engine::transform::{mapped_bounds, snapped};

pub use wgpu;

mod effects;
mod smooth;
pub use smooth::Smoother;
pub mod blur;
pub mod stamps;

/// The format of the layers' and the canvas's textures: premultiplied bytes, blended as they are.
pub const CANVAS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The most bytes of symbol frames' composites kept beyond those the last render drew (see
/// [`FrameLayer::nested`]), the least recently drawn let go first.
pub const NESTED_BUDGET: u64 = 128 << 20;

/// The most bytes of layer textures kept on the GPU at once (see the module) where the device's
/// memory isn't known: a frame showing more is laid in turns.
pub const LAYER_BUDGET: u64 = 1 << 30;

/// The textures of pictures a frame doesn't show are kept (to show them again quicker) while the
/// layer textures take less than this (or the layer budget, if it is less): past it the least
/// recently drawn go first.
pub const UNSHOWN_BUDGET: u64 = 256 << 20;

/// The least and the most of [`layer_budget_for`].
pub const LAYER_BUDGET_LEAST: u64 = 512 << 20;
pub const LAYER_BUDGET_MOST: u64 = 2 << 30;

/// The most bytes of layer textures kept on a device of `total` bytes of memory (its GPU shares
/// it): a sixth of it, between [`LAYER_BUDGET_LEAST`] and [`LAYER_BUDGET_MOST`]; [`LAYER_BUDGET`]
/// where it isn't known.
pub fn layer_budget_for(total: Option<u64>) -> u64 {
    total.map_or(LAYER_BUDGET, |t| (t / 6).clamp(LAYER_BUDGET_LEAST, LAYER_BUDGET_MOST))
}

/// The least and the most of [`frames_budget_for`].
pub const FRAMES_BUDGET_LEAST: u64 = 64 << 20;
pub const FRAMES_BUDGET_MOST: u64 = 1 << 30;

/// The most bytes of symbol frames' composites the canvas lays at once on a device of `total`
/// bytes of memory (its GPU shares it), the symbol layers past it drawn on the processor as
/// before (see `tooncraft_engine::symbol::SymbolPictures::set_frames_budget`): a twelfth of it,
/// between [`FRAMES_BUDGET_LEAST`] and [`FRAMES_BUDGET_MOST`]; the most where it isn't known.
pub fn frames_budget_for(total: Option<u64>) -> u64 {
    total.map_or(FRAMES_BUDGET_MOST, |t| (t / 12).clamp(FRAMES_BUDGET_LEAST, FRAMES_BUDGET_MOST))
}

/// The symbol frames' composites kept beyond those a render lays or shows (see
/// [`Renderer::set_nested_budget`]) on a device of `total` bytes: a quarter of
/// [`frames_budget_for`], [`NESTED_BUDGET`] at most.
pub fn nested_budget_for(total: Option<u64>) -> u64 {
    (frames_budget_for(total) / 4).min(NESTED_BUDGET)
}

/// The most bytes the composite (with its smaller copies), the groups' scratch textures, the copy
/// under a blend mode and the picture kept under the item changing take together: the composite
/// reaches no further past the page than they fit (the page always whole, as the device allows).
pub const COMPOSITE_BUDGET: u64 = 768 << 20;

/// A layer's texture covers its painted tiles and this many more each way (within its picture),
/// so that a picture growing a little keeps its texture.
pub const TEXTURE_MARGIN: u32 = 4;

/// A readback asks for at most this many bytes of buffer at once (and never more than the device
/// takes): a bigger rectangle is read in bands of rows.
pub const READBACK_BAND: u64 = 64 << 20;

/// A wait on the GPU is this long at most at a time; between, whether the device was lost is
/// looked at (see [`wait_for`]).
pub const WAIT_SLICE: std::time::Duration = std::time::Duration::from_millis(50);

/// The longest a wait on the GPU goes on before it gives up.
pub const WAIT_LONGEST: std::time::Duration = std::time::Duration::from_secs(10);

/// A device to draw with, and what it has been through.
#[derive(Clone, Debug)]
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub watch: DeviceWatch,
}

impl Gpu {
    /// A device with no window (tests, exports).
    pub fn headless() -> Result<Gpu, String> {
        Gpu::create(wgpu::Instance::default(), None)
    }

    /// A device that can draw into `surface`, made from `instance`.
    pub fn for_surface(instance: wgpu::Instance, surface: &wgpu::Surface<'_>) -> Result<Gpu, String> {
        Gpu::create(instance, Some(surface))
    }

    fn create(instance: wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Result<Gpu, String> {
        let started = std::time::Instant::now();
        if surface.is_some() {
            tell_adapters(&instance);
        }
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: surface,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("no GPU ({} ms): {e}", started.elapsed().as_millis()))?;
        let found = started.elapsed();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("tooncraft"),
            required_limits: adapter.limits(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|e| {
            format!(
                "the GPU's device ({:?} backend, {} ms): {e}",
                adapter.get_info().backend,
                started.elapsed().as_millis()
            )
        })?;
        log::info!("{}", device_summary(&adapter.get_info(), &device.limits()));
        log::info!(
            "the GPU picked in {} ms (the most powerful{}), its device made in {} ms",
            found.as_millis(),
            if surface.is_some() { " that draws in the window" } else { ", no window" },
            started.elapsed().saturating_sub(found).as_millis()
        );
        let watch = DeviceWatch::on(&device);
        Ok(Gpu { instance, adapter, device, queue, watch })
    }
}

/// What a device has been through since it was made: its errors (validation and out of memory)
/// counted, and whether its driver lost it. Clones share what they hold.
#[derive(Clone, Debug, Default)]
pub struct DeviceWatch {
    errors: Arc<AtomicU64>,
    lost: Arc<AtomicBool>,
}

/// How many of a device's errors are written to the log one by one; after them only the
/// 32nd, 64th, 128th and so on, with the count (a device lost fails every frame after).
pub const ERRORS_TOLD: u64 = 16;

impl DeviceWatch {
    /// Watches `device` from now on: an error is written to the log, never panics (wgpu's own
    /// handler panics, and a frame drawn wrong must never take the app down); a loss is written
    /// to the log and kept, for whoever draws to make a new device.
    pub fn on(device: &wgpu::Device) -> DeviceWatch {
        let watch = DeviceWatch::default();
        let errors = Arc::clone(&watch.errors);
        device.on_uncaptured_error(Arc::new(move |e| {
            let n = errors.fetch_add(1, Ordering::Relaxed) + 1;
            if error_told(n) {
                log::error!("{}", error_line(&e, n));
            }
        }));
        let lost = Arc::clone(&watch.lost);
        device.set_device_lost_callback(move |reason, message| {
            lost.store(true, Ordering::Release);
            log::error!("the GPU device was lost ({reason:?}): {message}");
        });
        watch
    }

    /// The errors the device has had.
    pub fn errors(&self) -> u64 {
        self.errors.load(Ordering::Relaxed)
    }

    /// Whether the device has been lost: nothing drawn with it shows any more.
    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }
}

/// A device's `n`-th error (from 1) as the log says it: running out of memory said as such.
pub fn error_line(e: &wgpu::Error, n: u64) -> String {
    match e {
        wgpu::Error::OutOfMemory { .. } => format!("the GPU is out of memory (GPU error {n} so far): {e}"),
        wgpu::Error::Validation { .. } => format!("GPU error ({n} so far), work it refused: {e}"),
        wgpu::Error::Internal { .. } => format!("GPU error ({n} so far), inside its driver: {e}"),
    }
}

/// The GPUs the system offers, each with its backend and kind, into the log; once a run (the
/// first window's device), so that a log says what was there to choose from.
fn tell_adapters(instance: &wgpu::Instance) {
    static TOLD: std::sync::Once = std::sync::Once::new();
    TOLD.call_once(|| {
        let started = std::time::Instant::now();
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
        let listed: Vec<String> = adapters
            .iter()
            .map(|a| {
                let info = a.get_info();
                format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type)
            })
            .collect();
        log::info!(
            "GPUs to choose from ({} ms): {}",
            started.elapsed().as_millis(),
            if listed.is_empty() { "none".to_owned() } else { listed.join("; ") }
        );
    });
}

/// Whether a device's `n`-th error (from 1) is written to the log (see [`ERRORS_TOLD`]).
pub fn error_told(n: u64) -> bool {
    n <= ERRORS_TOLD || n.is_power_of_two()
}

/// The most times a surface's configure is tried at once while the GPU refuses it for not coming
/// idle (see [`configure_tries`]).
pub const CONFIGURE_TRIES: u32 = 4;

/// How long after a refused configure the next try comes.
const CONFIGURE_AGAIN_AFTER: std::time::Duration = std::time::Duration::from_millis(2);

/// What wgpu's error says where a configure was refused because the GPU didn't come idle in time
/// (other work sent meanwhile, as while a project opens).
const NOT_IDLE: &str = "come idle";

/// Tries `configure` (one configure of a window's surface, giving its error if any) until it
/// works: again at once, [`CONFIGURE_AGAIN_AFTER`] apart and [`CONFIGURE_TRIES`] times at most,
/// while the GPU refuses it for not coming idle; any other error is given at once. How many tries
/// it took, or how many were made and the last error.
pub fn configure_tries(mut configure: impl FnMut() -> Option<String>) -> Result<u32, (u32, String)> {
    let mut tries = 0;
    loop {
        tries += 1;
        let Some(e) = configure() else { return Ok(tries) };
        if tries >= CONFIGURE_TRIES || !e.contains(NOT_IDLE) {
            return Err((tries, e));
        }
        std::thread::sleep(CONFIGURE_AGAIN_AFTER);
    }
}

/// Configures `surface` with `config` on `device` (tried again at once while the GPU is busy, see
/// [`configure_tries`]); whether it took. One refused leaves the surface unconfigured: the caller
/// tries again with the next frame, never draws on it as if it were.
pub fn configure_surface(
    device: &wgpu::Device,
    surface: &wgpu::Surface<'_>,
    config: &wgpu::SurfaceConfiguration,
) -> bool {
    let tried = configure_tries(|| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        surface.configure(device, config);
        pollster::block_on(scope.pop()).map(|e| e.to_string())
    });
    match tried {
        Err((tries, e)) => {
            log::warn!("the window's surface couldn't be configured yet (tried {tries} times): {e}");
            false
        }
        Ok(tries) => {
            if tries > 1 {
                log::info!("the window's surface configured in {tries} tries (the GPU was busy)");
            }
            log::info!(
                "surface {}×{} {:?} {:?} {:?}",
                config.width,
                config.height,
                config.format,
                config.present_mode,
                config.alpha_mode
            );
            true
        }
    }
}

/// How long to wait before making a device again after `failed` tries in a row failed (none yet:
/// at once): half a second, doubling, five seconds at most. A lost device is made again for as
/// long as the window lives (a driver reset can take a while to end).
pub fn remake_after(failed: u32) -> std::time::Duration {
    if failed == 0 {
        return std::time::Duration::ZERO;
    }
    let ms = (500u64 << failed.saturating_sub(1).min(4)).min(5_000);
    std::time::Duration::from_millis(ms)
}

/// The device in one line for the top of the log: the GPU, its driver and backend, and the limits
/// the canvas is drawn within.
pub fn device_summary(info: &wgpu::AdapterInfo, limits: &wgpu::Limits) -> String {
    format!(
        "GPU: {} ({:?}, {:?}), driver {} {}; textures to {} px, buffers to {} MB, uniform bindings to {} KB",
        info.name,
        info.backend,
        info.device_type,
        info.driver,
        info.driver_info,
        limits.max_texture_dimension_2d,
        limits.max_buffer_size >> 20,
        limits.max_uniform_buffer_binding_size >> 10
    )
}

/// One layer of a frame: a picture, its opacity, its tint (its colour replaced) if any, and where
/// it shows: the map `[a, b, c, d, e, f]` from its pixels to the canvas's,
/// `(a·x + c·y + e, b·x + d·y + f)`.
#[derive(Clone, Copy, Debug)]
pub struct FrameLayer<'a> {
    /// Names the picture's texture: the same id means the same texture, updated tile by tile.
    pub id: u64,
    pub pixels: &'a Raster,
    pub opacity: f32,
    pub tint: Option<[f32; 3]>,
    pub transform: [f32; 6],
    /// Moved, turned or scaled, it takes the nearest pixel at any size (else it blends them until
    /// it is scaled up past [`NEAREST_ABOVE`]).
    pub nearest: bool,
    /// How it meets what is under it.
    pub blend: BlendMode,
    /// A symbol layer's frame laid out (see `tooncraft_engine::nested`): composited in a texture
    /// of its own and laid in place of `pixels` (the map is from that frame's pixels), which are
    /// read only where it can't be (it is larger than the device's textures).
    pub nested: Option<&'a Arc<Nested>>,
}

/// A selection to hatch round: its mask (the coverage in a picture's alpha), the map from the
/// mask's pixels to the canvas's, how strongly the hatching shows (0..1) and the seconds it has
/// moved for.
#[derive(Clone, Copy, Debug)]
pub struct FrameSelection<'a> {
    pub id: u64,
    pub pixels: &'a Raster,
    pub transform: [f32; 6],
    pub strength: f32,
    pub time: f32,
}

/// What a frame shows, back to front: layers, and masked and isolated groups of them.
pub type FrameItem<'a> = Layered<FrameLayer<'a>>;

/// A layer shown where it is.
pub const UNMOVED: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// A layer scaled up more than this many times shows its pixels as they are; less, blended between
/// them.
pub const NEAREST_ABOVE: f32 = 2.0;

/// What a frame of the canvas shows.
#[derive(Clone, Debug)]
pub struct Frame<'a> {
    /// The canvas's size in pixels.
    pub canvas: (u32, u32),
    /// The paper's colour (sRGB, opaque), or none for a clear canvas.
    pub paper: Option<[f32; 3]>,
    /// The paper fills everything, not only the page.
    pub paper_infinite: bool,
    /// Back to front.
    pub layers: Vec<FrameItem<'a>>,
    /// The selection, hatched round over everything.
    pub selection: Option<FrameSelection<'a>>,
    /// Changes whenever anything above does: the same revision reuses the last composite.
    pub revision: u64,
}

impl<'a> Frame<'a> {
    /// Every layer it shows, back to front.
    pub fn leaves(&self) -> Vec<&FrameLayer<'a>> {
        self.layers.iter().flat_map(Layered::leaves).collect()
    }
}

/// The view: the canvas-to-target map `p ↦ (a·x + c·y + e, b·x + d·y + f)` in target pixels.
pub type ViewMap = [f32; 6];

/// A grid drawn round the canvas in place of the plain surround: squares `period` target pixels
/// a side from the target's top left, fixed on the screen, each line the last `width` pixels of
/// its square, in `colour` (as the target encodes it, like the surround).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackgroundGrid {
    pub period: f32,
    pub width: f32,
    pub colour: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GridParams {
    lines: [f32; 4],
    colour: [f32; 4],
}

/// The part of the canvas plane a composite covers, in canvas pixels: the page and what of the
/// layers shows past its edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// The view's part of the plane is taken in steps this large (canvas pixels), so small pans and
/// zooms keep the composite.
pub const AREA_STEP: f64 = 256.0;

/// A composite for a view far off the page reaches this far past the view's edges (canvas pixels).
pub const FAR_MARGIN: f64 = 64.0;

/// A composite made for a view of the plane holds what a view zoomed out this many times as far
/// (about the same middle) would show, so that a pinch out or a pan within that keeps it.
pub const AREA_ROOM: f32 = 2.0;

/// `view` zoomed out `k` times about the middle of a target `target` pixels.
fn widened(view: ViewMap, target: (u32, u32), k: f32) -> ViewMap {
    let (cx, cy) = (target.0 as f32 / 2.0, target.1 as f32 / 2.0);
    let [a, b, c, d, e, f] = view;
    [a / k, b / k, c / k, d / k, cx + (e - cx) / k, cy + (f - cy) / k]
}

impl Area {
    fn pixels(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// Whether it holds all of `other`.
    fn holds(self, other: Area) -> bool {
        let end = |at: i32, len: u32| i64::from(at) + i64::from(len);
        self.x <= other.x
            && self.y <= other.y
            && end(self.x, self.width) >= end(other.x, other.width)
            && end(self.y, self.height) >= end(other.y, other.height)
    }
}

/// The area to composite in: the page while the view needs no more (`need`, see
/// [`composite_area`]); else the last composite's (`kept`, with its page) while it holds what the
/// view needs and is no larger than four times that or the roomy one; else the roomy one
/// (`roomy`: the area for the view zoomed out [`AREA_ROOM`] times, when it holds what is needed).
/// Pans and pinches over layers reaching past the page then make the composite again now and then
/// rather than at every step of the plane. A view far off the page (`need` without the page) has
/// its own area alone: a roomier one would hold many times what it shows.
fn kept_area(kept: Option<(Area, (u32, u32))>, need: Area, roomy: Area, page: (u32, u32)) -> Area {
    let whole = Area { x: 0, y: 0, width: page.0, height: page.1 };
    if need == whole || !need.holds(whole) {
        return need;
    }
    let fresh = if roomy.holds(need) { roomy } else { need };
    match kept {
        Some((area, at))
            if at == page && area.holds(need) && area.pixels() <= fresh.pixels().max(4 * need.pixels()) =>
        {
            area
        }
        _ => fresh,
    }
}

/// The bounding box `[x0, y0, x1, y1]` of `points`.
fn bounds_of(points: impl IntoIterator<Item = (f64, f64)>) -> Option<[f64; 4]> {
    points.into_iter().fold(None, |acc, (u, v)| {
        Some(match acc {
            None => [u, v, u, v],
            Some([x0, y0, x1, y1]) => [x0.min(u), y0.min(v), x1.max(u), y1.max(v)],
        })
    })
}

/// Where the composite of `frame` reaches: the page (the canvas's size cut to `max_side`), and
/// past it whatever the layers cover within the plane's part that `view` shows in a target of
/// `target` pixels (taken in steps of [`AREA_STEP`]), at most a page's size beyond each edge and
/// `max_side` across.
pub fn composite_area(frame: &Frame<'_>, view: ViewMap, target: (u32, u32), max_side: u32) -> Area {
    let max_side = max_side.max(1);
    let (pw, ph) = (frame.canvas.0.clamp(1, max_side), frame.canvas.1.clamp(1, max_side));
    let page = Area { x: 0, y: 0, width: pw, height: ph };
    let (pw, ph) = (f64::from(pw), f64::from(ph));
    // where the layers reach
    let corners = frame.leaves().into_iter().flat_map(|layer| {
        let b = match layer.nested {
            Some(n) => n.area,
            None => layer.pixels.content_tile_bounds(),
        };
        let [a, bb, c, d, e, f] = layer.transform.map(f64::from);
        let shows = !b.is_empty() && layer.transform.iter().all(|v| v.is_finite()) && (a * d - bb * c).abs() > 1e-12;
        let corners = if shows { vec![(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)] } else { Vec::new() };
        corners.into_iter().map(move |(x, y)| {
            let (x, y) = (f64::from(x), f64::from(y));
            (a * x + c * y + e, bb * x + d * y + f)
        })
    });
    let Some(reach) = bounds_of(corners) else { return page };
    if reach[0] >= 0.0 && reach[1] >= 0.0 && reach[2] <= pw && reach[3] <= ph {
        return page;
    }
    // the part of the plane the target shows
    let [va, vb, vc, vd, ve, vf] = view.map(f64::from);
    let det = va * vd - vb * vc;
    if !view.iter().all(|v| v.is_finite()) || det.abs() < 1e-12 {
        return page;
    }
    let (tw, th) = (f64::from(target.0), f64::from(target.1));
    let back = |(sx, sy): (f64, f64)| {
        let (dx, dy) = (sx - ve, sy - vf);
        ((vd * dx - vc * dy) / det, (va * dy - vb * dx) / det)
    };
    let Some(shown) = bounds_of([(0.0, 0.0), (tw, 0.0), (tw, th), (0.0, th)].map(back)) else { return page };
    // a view showing none of the page (a camera gone far off it while playing, or the plane panned
    // away): the part of it the layers reach, as large at most as round the page
    if shown[2] <= 0.0 || shown[0] >= pw || shown[3] <= 0.0 || shown[1] >= ph {
        return far_area(reach, shown, (pw, ph), tw * th, max_side).unwrap_or(page);
    }
    let down = |v: f64| (v / AREA_STEP).floor() * AREA_STEP;
    let up = |v: f64| (v / AREA_STEP).ceil() * AREA_STEP;
    let x0 = reach[0].max(down(shown[0])).max(-pw).min(0.0).floor();
    let y0 = reach[1].max(down(shown[1])).max(-ph).min(0.0).floor();
    let x1 = reach[2].min(up(shown[2])).min(2.0 * pw).max(pw).ceil();
    let y1 = reach[3].min(up(shown[3])).min(2.0 * ph).max(ph).ceil();
    // cut to the largest texture, sharing what is left between the two sides
    let fit = |before: f64, after: f64, side: f64| -> (f64, f64) {
        let room = f64::from(max_side) - side;
        if before + after <= room {
            return (before, after);
        }
        let b = (before * room / (before + after)).floor();
        (b, (room - b).max(0.0))
    };
    let (left, right) = fit(-x0, x1 - pw, pw);
    let (top, bottom) = fit(-y0, y1 - ph, ph);
    Area { x: -(left as i32), y: -(top as i32), width: (pw + left + right) as u32, height: (ph + top + bottom) as u32 }
}

/// [`composite_area`] for a view showing none of the page (`shown`, the part of the plane it
/// shows; `reach`, where the layers reach): what the layers reach of it and of [`FAR_MARGIN`] round
/// it, as many pixels at most as the page or the target (`target_px` pixels) holds, whichever is
/// more (a view zoomed out far keeps its middle), and `max_side` across; none when they reach
/// nothing there.
fn far_area(reach: [f64; 4], shown: [f64; 4], (pw, ph): (f64, f64), target_px: f64, max_side: u32) -> Option<Area> {
    // (cut to what an i32 holds with room: a picture laid everywhere reaches very far)
    let room = f64::from(i32::MAX / 4);
    let span = |lo: f64, hi: f64, s0: f64, s1: f64| -> Option<(f64, f64)> {
        let (a, b) = (lo.max(s0 - FAR_MARGIN).max(-room).floor(), hi.min(s1 + FAR_MARGIN).min(room).ceil());
        (!a.is_nan() && !b.is_nan() && a < b).then_some((a, b))
    };
    let (x0, x1) = span(reach[0], reach[2], shown[0], shown[2])?;
    let (y0, y1) = span(reach[1], reach[3], shown[1], shown[3])?;
    let (mut w, mut h) = (x1 - x0, y1 - y0);
    let most = (pw * ph).max(target_px).max(1.0);
    if w * h > most {
        let k = (most / (w * h)).sqrt();
        (w, h) = ((w * k).floor().max(1.0), (h * k).floor().max(1.0));
    }
    let side = f64::from(max_side.max(1));
    (w, h) = (w.min(side), h.min(side));
    // round the middle of what shows, within where they reach
    let middle =
        |lo: f64, hi: f64, len: f64, s0: f64, s1: f64| ((s0 + s1) / 2.0 - len / 2.0).floor().clamp(lo, hi - len);
    let x = middle(x0, x1, w, shown[0], shown[2]);
    let y = middle(y0, y1, h, shown[1], shown[3]);
    Some(Area { x: x as i32, y: y as i32, width: w as u32, height: h as u32 })
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct LayerParams {
    tint: [f32; 4],
    /// The opacity, 1 to draw the paper in place of a layer (and 1 when it fills everything), and (a
    /// group) 1 to keep it where its mask isn't and 1 when it has a mask; a layer's last always 0
    /// (the shaders keep products apart from sums with it, the processor's way).
    opacity: [f32; 4],
    /// The map back from the canvas into the layer's pixels (a, b, c, d) and (e, f, moved,
    /// nearest).
    back: [f32; 4],
    back_move: [f32; 4],
    /// The composite's corner on the canvas, and the page's width and height.
    area: [f32; 4],
    /// The blend mode's number, the corner of the picture's texture in its pixels (a group's always
    /// 0, used as the layer's last opacity is), and 1 for the processor's sums (see [`Exact`]).
    mode: [f32; 4],
    /// Where a picture placed with the processor's sums may lay anything (the part of the target
    /// its painted tiles cover, placed: what placing it on the processor reaches).
    clip: [f32; 4],
}

/// Laid with no limit to where.
const NO_CLIP: [f32; 4] = [-1.0e9, -1.0e9, 1.0e9, 1.0e9];

/// A pass doing the processor's sums (a symbol's frame): each picture placed blending its four
/// nearest pixels (never the nearest alone for being scaled up), its colour rounded to bytes before
/// it is laid, laid only where placing it reaches; a group's colour rounded before it is laid; a
/// pixel rounded to no coverage laying nothing on the frame itself (but its colour in a group).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Exact {
    No,
    Yes,
}

/// The parameters' map back for `transform`: none (unmoved), or its inverse and whether to take
/// the nearest pixel (always with `nearest`, else when scaled up past [`NEAREST_ABOVE`]).
fn back_params(transform: [f32; 6], nearest: bool) -> ([f32; 4], [f32; 4]) {
    let [a, b, c, d, e, f] = transform;
    let close = |x: f32, y: f32| (x - y).abs() < 1e-6;
    let unmoved = close(a, 1.0) && close(b, 0.0) && close(c, 0.0) && close(d, 1.0) && e.abs() < 1e-4 && f.abs() < 1e-4;
    let det = a * d - b * c;
    if unmoved || !transform.iter().all(|v| v.is_finite()) {
        return ([1.0, 0.0, 0.0, 1.0], [0.0; 4]);
    }
    if det.abs() < 1e-12 {
        // folded away: nothing of it shows
        return ([0.0; 4], [-1.0e9, -1.0e9, 1.0, 1.0]);
    }
    let inv = 1.0 / det;
    let (ia, ib, ic, id) = (d * inv, -b * inv, -c * inv, a * inv);
    let (ie, iff) = (-(ia * e + ic * f), -(ib * e + id * f));
    let nearest = if nearest || det.abs().sqrt() > NEAREST_ABOVE { 1.0 } else { 0.0 };
    ([ia, ib, ic, id], [ie, iff, 1.0, nearest])
}

/// As [`back_params`], for a pass doing the processor's sums: blending its four nearest pixels
/// however far it is scaled up (unless `nearest`).
fn exact_back_params(transform: [f32; 6], nearest: bool) -> ([f32; 4], [f32; 4]) {
    let (back, mut back_move) = back_params(transform, nearest);
    if back_move[2] > 0.5 && !nearest {
        back_move[3] = 0.0;
    }
    (back, back_move)
}

/// Where `layer`, laid in a pass doing the processor's sums, may lay anything: as placing it on the
/// processor reaches, every pixel of the frame's tiles its painted tiles (a symbol frame's: its
/// area's tiles) cover once placed by its map.
fn exact_clip(layer: &FrameLayer<'_>) -> [f32; 4] {
    let [a, b, c, d, e, f] = layer.transform;
    if tooncraft_engine::transform::is_identity(Affine { a, b, c, d, e, f }) {
        return NO_CLIP;
    }
    let r = exact_reach(layer);
    [r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32]
}

/// Whether `layer`, laid in a pass doing the processor's sums, is laid by them on bytes onto a copy
/// of what is under it rather than by the GPU's blending: with a blend mode, or at part strength
/// (where the sums land on halves the GPU's blending may round the other way). Laid opaque at full
/// strength, the GPU's blending gives the processor's bytes: the sum is never within a five
/// hundredth of a half.
fn by_bytes(layer: &FrameLayer<'_>) -> bool {
    let o = opacity_param(layer.opacity);
    layer.blend != BlendMode::Normal || (o > 0.0 && o < 1.0)
}

/// Where `layer` may change a frame laid with the processor's sums (its painted tiles, or its
/// symbol frame's area, where placing puts them).
fn exact_reach(layer: &FrameLayer<'_>) -> IRect {
    let [a, b, c, d, e, f] = layer.transform;
    let m = Affine { a, b, c, d, e, f };
    let own = match layer.nested {
        Some(n) => tile_aligned(n.area),
        None => layer.pixels.content_tile_bounds(),
    };
    if tooncraft_engine::transform::is_identity(m) { own } else { tile_aligned(mapped_bounds(m, own)) }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct DisplayParams {
    m: [f32; 4],
    /// The view's move, and the composite's corner on the canvas.
    t: [f32; 4],
    /// The composite's width and height, and how far across its texture they reach.
    size: [f32; 4],
    screen: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct HatchParams {
    back: [f32; 4],
    back_t: [f32; 4],
    size: [f32; 4],
    screen: [f32; 4],
    surround: [f32; 4],
    mask: [f32; 4],
    mask_t: [f32; 4],
}

/// The inverse of map `[a, b, c, d, e, f]`, none when it folds the plane flat.
fn inverse(m: [f32; 6]) -> Option<[f32; 6]> {
    let [a, b, c, d, e, f] = m;
    let det = a * d - b * c;
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let k = 1.0 / det;
    let (ia, ib, ic, id) = (d * k, -b * k, -c * k, a * k);
    Some([ia, ib, ic, id, -(ia * e + ic * f), -(ib * e + id * f)])
}

/// Each layer's parameters sit this far apart in their buffer (the dynamic offset's alignment).
const PARAMS_STRIDE: u64 = 256;

struct LayerTex {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// The picture's size (a picture of another size gets a new texture).
    full: (u32, u32),
    /// The tiles it covers.
    placement: Placement,
    /// Each covered tile's version as sent (0: clear), row by row.
    versions: Vec<u64>,
    /// The packed picture it holds whole (see [`Raster::packed_id`]): nothing to look at again.
    packed: Option<u64>,
    /// The render that last drew it.
    used: u64,
}

/// Where a picture's texture lies: the tiles it covers, from tile `origin`, `tiles` across and
/// down, and its size in pixels (cut to the picture's edges).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placement {
    /// Its first tile's column and row (negative past the canvas's top or left).
    origin: (i32, i32),
    tiles: (u32, u32),
    size: (u32, u32),
}

impl Placement {
    fn bytes(&self) -> u64 {
        u64::from(self.size.0) * u64::from(self.size.1) * 4
    }

    /// Its top left corner in the picture's pixels.
    fn origin_px(&self) -> [f32; 2] {
        [(self.origin.0 * TILE as i32) as f32, (self.origin.1 * TILE as i32) as f32]
    }

    /// Whether it covers tiles `[x0, y0, x1, y1)`.
    fn covers(&self, [x0, y0, x1, y1]: [i32; 4]) -> bool {
        x0 >= self.origin.0
            && y0 >= self.origin.1
            && i64::from(x1) <= i64::from(self.origin.0) + i64::from(self.tiles.0)
            && i64::from(y1) <= i64::from(self.origin.1) + i64::from(self.tiles.1)
    }
}

/// The tiles of `pixels` painted (past the canvas too), `[x0, y0, x1, y1)`; none when none is.
fn painted_tiles(pixels: &Raster) -> Option<[i32; 4]> {
    let b = pixels.content_tile_bounds();
    if b.is_empty() {
        return None;
    }
    let t = TILE as i32;
    Some([b.x0.div_euclid(t), b.y0.div_euclid(t), (b.x1 - 1).div_euclid(t) + 1, (b.y1 - 1).div_euclid(t) + 1])
}

/// The tiles a texture of `pixels` may cover: its grid, and past it as far as the picture reaches
/// when it holds pixels there (see [`Raster::reach`]).
fn reach_tiles(pixels: &Raster) -> [i32; 4] {
    let (cols, rows) = pixels.grid();
    let grid = [0, 0, cols.max(1) as i32, rows.max(1) as i32];
    if !pixels.has_beyond() {
        return grid;
    }
    let (r, t) = (pixels.reach(), TILE as i32);
    [r.x0.div_euclid(t), r.y0.div_euclid(t), (r.x1 - 1).div_euclid(t) + 1, (r.y1 - 1).div_euclid(t) + 1]
}

/// The texture for a picture `full` pixels across a grid of `grid` tiles, painted over `painted`:
/// those tiles and more each way within the grid ([`TEXTURE_MARGIN`] and a quarter of what is
/// painted, so that a picture painted further and further gets a new texture less and less often);
/// one tile for a picture with none painted.
#[cfg(test)]
fn cover(painted: Option<[i32; 4]>, grid: (u32, u32), full: (u32, u32)) -> Placement {
    cover_within(painted, grid, full, [0, 0, grid.0.max(1) as i32, grid.1.max(1) as i32])
}

/// As [`cover`], within tiles `within` (`[x0, y0, x1, y1)`: past the grid when the picture holds
/// pixels past its canvas).
fn cover_within(painted: Option<[i32; 4]>, grid: (u32, u32), full: (u32, u32), within: [i32; 4]) -> Placement {
    let margin = painted.map_or(0, |[x0, y0, x1, y1]| TEXTURE_MARGIN as i32 + (x1 - x0).max(y1 - y0) / 4);
    let [x0, y0, x1, y1] = painted.unwrap_or([0, 0, 1, 1]);
    let (x0, y0) = ((x0 - margin).max(within[0]), (y0 - margin).max(within[1]));
    let x1 = (x1 + margin).min(within[2]).max(x0 + 1);
    let y1 = (y1 + margin).min(within[3]).max(y0 + 1);
    let tiles = ((x1 - x0) as u32, (y1 - y0) as u32);
    // on the grid the last tiles end at the picture's edge; past it, whole
    let t = i64::from(TILE);
    let right = |end: i32, g: u32, f: u32| {
        if i64::from(end) > i64::from(g) { i64::from(end) * t } else { (i64::from(end) * t).min(i64::from(f)) }
    };
    let side =
        |end: i32, start: i32, g: u32, f: u32| (right(end, g, f) - i64::from(start) * t).clamp(1, 1 << 20) as u32;
    let size = (side(x1, x0, grid.0, full.0), side(y1, y0, grid.1, full.1));
    Placement { origin: (x0, y0), tiles, size }
}

/// The composite of a frame's first items over the paper, kept while the items over them change
/// (see [`Renderer::render`]): its texture, the items' numbers (see [`signatures`]), the paper's,
/// and the composite's area and page it was made in.
struct Below {
    scratch: Scratch,
    sigs: Vec<u64>,
    paper: u64,
    at: (Area, (u32, u32)),
    size: (u32, u32),
}

/// The bytes of GPU memory a renderer's textures take (see [`Renderer::texture_bytes`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextureBytes {
    /// The pictures' textures.
    pub layers: u64,
    /// The composite with its smaller copies, the groups' scratch textures, the copy under a blend
    /// mode and the picture kept under the item changing.
    pub composite: u64,
    /// The symbol frames' composites kept and their passes' scratch textures.
    pub nested: u64,
}

/// A texture the size of the canvas's, to lay a group or its mask in, or a copy of a target under a
/// blend mode.
struct Scratch {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

/// The textures a pass lays its groups and blend modes with, each its target's size: two a level
/// of groups (the group's, then its mask's) and the copy under a blend mode.
#[derive(Default)]
struct PassTextures {
    scratch: Vec<Scratch>,
    backdrop: Option<Scratch>,
    /// The render that last used them (a symbol frame's pass's).
    used: u64,
}

impl PassTextures {
    /// Made ready for `planned` laid in a target of `size`: as many scratch textures as its groups
    /// need, the copy under a blend mode if anything has one.
    fn ready(&mut self, device: &wgpu::Device, planned: &[Planned], size: (u32, u32)) {
        let wanted = 2 * depth_of(planned);
        if self.scratch.first().is_some_and(|s| (s.texture.width(), s.texture.height()) != size) {
            self.scratch.clear();
        }
        while self.scratch.len() < wanted {
            self.scratch.push(scratch_texture(device, size, false));
        }
        let blending = blends(planned);
        if self.backdrop.as_ref().is_some_and(|b| (b.texture.width(), b.texture.height()) != size) {
            self.backdrop = None;
        }
        if blending && self.backdrop.is_none() {
            self.backdrop = Some(scratch_texture(device, size, true));
        }
    }

    /// As [`PassTextures::ready`] for a pass drawing `size` in their top left: kept while as large
    /// as that, else made again as large as the largest asked (rounded up to whole tiles).
    fn ready_within(&mut self, device: &wgpu::Device, planned: &[Planned], size: (u32, u32)) {
        let have = self.scratch.first().or(self.backdrop.as_ref()).map(|s| (s.texture.width(), s.texture.height()));
        let round = |v: u32| v.div_ceil(TILE).max(1) * TILE;
        let want = match have {
            Some((w, h)) if w >= size.0 && h >= size.1 => (w, h),
            Some((w, h)) => (round(w.max(size.0)), round(h.max(size.1))),
            None => (round(size.0), round(size.1)),
        };
        self.ready(device, planned, want);
    }

    fn bytes(&self) -> u64 {
        let side = |s: &Scratch| u64::from(s.texture.width()) * u64::from(s.texture.height()) * 4;
        self.scratch.iter().map(side).sum::<u64>() + self.backdrop.as_ref().map_or(0, side)
    }
}

/// A symbol frame's composite (see [`FrameLayer::nested`]): its texture, covering the frame's
/// area, and the render that last drew it.
struct NestedTex {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    used: u64,
    /// Its pass's place among those of the render that made it.
    made: usize,
    /// The box round what it paints, in its frame's pixels, once that was read back (for a group
    /// worked on at full size that lays it).
    painted: Option<IRect>,
}

/// A texture for a symbol frame's composite, `size` big.
fn frame_texture(device: &wgpu::Device, size: (u32, u32)) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("symbol frame"),
        size: extent(size.0, size.1),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: CANVAS_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

impl NestedTex {
    fn bytes(&self) -> u64 {
        u64::from(self.texture.width()) * u64::from(self.texture.height()) * 4
    }
}

/// A frame's items with their parameters' slots: a layer (its picture's id and mode), or a group at
/// a depth (a masked group's base and whether that shows, its members) and its mode.
enum Planned {
    Layer {
        slot: usize,
        id: u64,
        /// A symbol frame's composite in place of the picture's texture (by the frame's number).
        nested: Option<u64>,
        blend: BlendMode,
        /// Laid with the processor's sums onto a copy of what is under it (see [`by_bytes`]): the
        /// part of the target it may change, in the target's pixels (x0, y0, x1, y1).
        bytes: Option<[i32; 4]>,
    },
    Group {
        slot: usize,
        depth: usize,
        base: Option<Vec<Planned>>,
        show_base: bool,
        members: Vec<Planned>,
        blend: BlendMode,
    },
}

fn mode_param(blend: BlendMode, sums: f32) -> [f32; 4] {
    [blend.raw() as f32, 0.0, 0.0, sums]
}

/// Where each texture a pass reads starts, in its picture's pixels: the pictures' by their ids, the
/// symbol frames' composites by the frames' numbers; and which composites can be shown (the
/// others' layers show their pictures).
struct Corners<'c> {
    layers: &'c HashMap<u64, [f32; 2]>,
    nested: &'c HashMap<u64, [f32; 2]>,
}

impl Corners<'_> {
    /// The number of the composite `layer` shows in place of its picture, if any.
    fn shown(&self, layer: &FrameLayer<'_>) -> Option<u64> {
        layer.nested.map(|n| n.key).filter(|k| self.nested.contains_key(k))
    }
}

fn tint_param(tint: Option<[f32; 3]>) -> [f32; 4] {
    tint.map_or([0.0; 4], |[r, g, b]| [r, g, b, 1.0])
}

fn opacity_param(o: f32) -> f32 {
    if o.is_finite() { o.clamp(0.0, 1.0) } else { 0.0 }
}

/// Gives `items` (in groups `depth` deep) their parameters, in order after those in `params`; each
/// picture's texture starts at its corner in `corners` (its pixels).
fn plan(
    items: &[FrameItem<'_>],
    depth: usize,
    area: [f32; 4],
    params: &mut Vec<LayerParams>,
    corners: &Corners<'_>,
    exact: Exact,
) -> Vec<Planned> {
    let (still, still_move) = back_params(UNMOVED, false);
    // (2 inside a group: a pixel rounded to no coverage still adds its colour there, as laying a
    // group's pictures together does; laid on the frame itself, it adds nothing)
    let sums = match exact {
        Exact::Yes if depth == 0 => 1.0,
        Exact::Yes => 2.0,
        Exact::No => 0.0,
    };
    items
        .iter()
        .map(|item| match item {
            Layered::One(layer) => {
                let ((back, back_move), clip) = match exact {
                    Exact::Yes => (exact_back_params(layer.transform, layer.nearest), exact_clip(layer)),
                    Exact::No => (back_params(layer.transform, layer.nearest), NO_CLIP),
                };
                let shown = corners.shown(layer);
                let [cx, cy] = match shown {
                    Some(key) => corners.nested.get(&key).copied().unwrap_or([0.0; 2]),
                    None => corners.layers.get(&layer.id).copied().unwrap_or([0.0; 2]),
                };
                params.push(LayerParams {
                    tint: tint_param(layer.tint),
                    opacity: [opacity_param(layer.opacity), 0.0, 0.0, 0.0],
                    back,
                    back_move,
                    area,
                    mode: [layer.blend.raw() as f32, cx, cy, sums],
                    clip,
                });
                let bytes = (exact == Exact::Yes && by_bytes(layer)).then(|| {
                    let r = exact_reach(layer);
                    let (x, y) = (area[0] as i32, area[1] as i32);
                    [r.x0.saturating_sub(x), r.y0.saturating_sub(y), r.x1.saturating_sub(x), r.y1.saturating_sub(y)]
                });
                Planned::Layer { slot: params.len() - 1, id: layer.id, nested: shown, blend: layer.blend, bytes }
            }
            Layered::Masked { base, show_base, inverted, members, blend } => {
                let inverted = if *inverted { 1.0 } else { 0.0 };
                params.push(LayerParams {
                    tint: [0.0; 4],
                    opacity: [1.0, 0.0, inverted, 1.0],
                    back: still,
                    back_move: still_move,
                    area,
                    mode: mode_param(*blend, sums),
                    clip: NO_CLIP,
                });
                let slot = params.len() - 1;
                let base = plan(base, depth + 1, area, params, corners, exact);
                let members = plan(members, depth + 1, area, params, corners, exact);
                Planned::Group { slot, depth, base: Some(base), show_base: *show_base, members, blend: *blend }
            }
            Layered::Group { items, opacity, blend, tint } => {
                params.push(LayerParams {
                    tint: tint_param(*tint),
                    opacity: [opacity_param(*opacity), 0.0, 0.0, 0.0],
                    back: still,
                    back_move: still_move,
                    area,
                    mode: mode_param(*blend, sums),
                    clip: NO_CLIP,
                });
                let slot = params.len() - 1;
                let members = plan(items, depth + 1, area, params, corners, exact);
                Planned::Group { slot, depth, base: None, show_base: false, members, blend: *blend }
            }
        })
        .collect()
}

/// Symbol frame `n` and every frame laid out in it, into `order` (each once, those inside a frame
/// before it).
fn nested_in_order<'n>(n: &'n Nested, order: &mut Vec<&'n Nested>, seen: &mut HashSet<u64>) {
    if !seen.insert(n.key) {
        return;
    }
    for item in &n.items {
        for part in item.leaves() {
            if let Some(inner) = part.nested.as_deref() {
                nested_in_order(inner, order, seen);
            }
        }
    }
    order.push(n);
}

/// How many groups deep `items` go.
fn depth_of(items: &[Planned]) -> usize {
    items
        .iter()
        .map(|p| match p {
            Planned::Layer { .. } => 0,
            Planned::Group { base, members, .. } => 1 + base.as_deref().map_or(0, depth_of).max(depth_of(members)),
        })
        .max()
        .unwrap_or(0)
}

/// How many groups deep a frame's `items` go.
fn items_depth(items: &[FrameItem<'_>]) -> usize {
    items
        .iter()
        .map(|item| match item {
            Layered::One(_) => 0,
            Layered::Masked { base, members, .. } => 1 + items_depth(base).max(items_depth(members)),
            Layered::Group { items, .. } => 1 + items_depth(items),
        })
        .max()
        .unwrap_or(0)
}

/// Whether anything in a frame's `items` is laid with a mode other than Normal.
fn items_blend(items: &[FrameItem<'_>]) -> bool {
    items.iter().any(|item| match item {
        Layered::One(l) => l.blend != BlendMode::Normal,
        Layered::Masked { base, members, blend, .. } => {
            *blend != BlendMode::Normal || items_blend(base) || items_blend(members)
        }
        Layered::Group { items, blend, .. } => *blend != BlendMode::Normal || items_blend(items),
    })
}

/// The longest side the composite may take within [`COMPOSITE_BUDGET`]: it and its smaller copies
/// (a third more), two scratch textures a level of groups, the copy under a blend mode and (laid in
/// turns) the picture under the item changing are each its size. Never less than the page, never
/// more than `device_max`.
fn composite_side(frame: &Frame<'_>, device_max: u32, in_turns: bool) -> u32 {
    let textures = 4.0 / 3.0
        + 2.0 * items_depth(&frame.layers) as f64
        + f64::from(u8::from(items_blend(&frame.layers)))
        + f64::from(u8::from(in_turns));
    let side = (COMPOSITE_BUDGET as f64 / 4.0 / textures).sqrt() as u32;
    side.max(frame.canvas.0).max(frame.canvas.1).min(device_max).max(1)
}

/// One of a frame's items into `h`: its pictures' ids and tiles' versions, opacities, tints,
/// places and modes, and how they are laid.
fn hash_item(item: &FrameItem<'_>, h: &mut impl Hasher) {
    match item {
        Layered::One(l) if l.nested.is_some() => {
            (7u8, l.id, l.nested.map(|n| n.key)).hash(h);
            l.opacity.to_bits().hash(h);
            l.tint.map(|t| t.map(f32::to_bits)).hash(h);
            l.transform.map(f32::to_bits).hash(h);
            l.nearest.hash(h);
            l.blend.raw().hash(h);
        }
        Layered::One(l) => {
            1u8.hash(h);
            l.id.hash(h);
            let (cols, rows) = l.pixels.grid();
            (l.pixels.width(), l.pixels.height()).hash(h);
            for ty in 0..rows {
                for tx in 0..cols {
                    l.pixels.tile_version(tx, ty).hash(h);
                }
            }
            // (and those past the canvas)
            for (at, t) in l.pixels.beyond_tiles().iter().flat_map(|b| b.iter()) {
                (at, t.version).hash(h);
            }
            l.opacity.to_bits().hash(h);
            l.tint.map(|t| t.map(f32::to_bits)).hash(h);
            l.transform.map(f32::to_bits).hash(h);
            l.nearest.hash(h);
            l.blend.raw().hash(h);
        }
        Layered::Masked { base, show_base, inverted, members, blend } => {
            (2u8, *show_base, *inverted, blend.raw()).hash(h);
            base.iter().for_each(|i| hash_item(i, h));
            3u8.hash(h);
            members.iter().for_each(|i| hash_item(i, h));
            4u8.hash(h);
        }
        Layered::Group { items, opacity, blend, tint } => {
            (5u8, opacity.to_bits(), blend.raw(), tint.map(|t| t.map(f32::to_bits))).hash(h);
            items.iter().for_each(|i| hash_item(i, h));
            6u8.hash(h);
        }
    }
}

/// Each of a frame's items as a number, the same for an item that looks the same.
fn signatures(frame: &Frame<'_>) -> Vec<u64> {
    frame
        .layers
        .iter()
        .map(|item| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            hash_item(item, &mut h);
            h.finish()
        })
        .collect()
}

/// A frame's paper as a number.
fn paper_signature(frame: &Frame<'_>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (frame.paper.map(|p| p.map(f32::to_bits)), frame.paper_infinite).hash(&mut h);
    h.finish()
}

/// Whether anything in `items` is laid with a mode other than Normal.
fn blends(items: &[Planned]) -> bool {
    items.iter().any(|p| match p {
        Planned::Layer { blend, bytes, .. } => *blend != BlendMode::Normal || bytes.is_some(),
        Planned::Group { base, members, blend, .. } => {
            *blend != BlendMode::Normal || base.as_deref().is_some_and(blends) || blends(members)
        }
    })
}

/// A target being drawn into: its texture (to copy from) and its view.
#[derive(Clone, Copy)]
struct Target<'t> {
    texture: &'t wgpu::Texture,
    view: &'t wgpu::TextureView,
    /// What is drawn of it (its top left; a scratch texture shared by symbol frames' passes may be
    /// larger than the frame drawn in it).
    size: (u32, u32),
}

impl<'t> Target<'t> {
    /// All of `texture`.
    fn whole(texture: &'t wgpu::Texture, view: &'t wgpu::TextureView) -> Target<'t> {
        Target { texture, view, size: (texture.width(), texture.height()) }
    }
}

/// What a pass draws: a slot laid over (a layer, a group's composite) or written in place (blended,
/// a base made opaque), and through which pipeline.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Draw {
    Layer,
    LayerBlend,
    Group,
    GroupBlend,
    Opaque,
}

/// The bindings of a frame's slots, and of the passes making shown bases opaque (by their group's
/// slot).
struct Binds {
    slots: Vec<Option<wgpu::BindGroup>>,
    opaque: HashMap<usize, wgpu::BindGroup>,
}

struct CanvasTex {
    texture: wgpu::Texture,
    /// The texture's size: at least the area's.
    size: (u32, u32),
    /// The part of the plane it holds, from its top left corner.
    area: Area,
    /// The page's size.
    page: (u32, u32),
    /// One view per mip level, and one of them all.
    levels: Vec<wgpu::TextureView>,
    all: wgpu::TextureView,
}

/// Draws frames of one canvas into targets of one format.
pub struct Renderer {
    format: wgpu::TextureFormat,
    layer_pipeline: wgpu::RenderPipeline,
    layer_blend_pipeline: wgpu::RenderPipeline,
    group_pipeline: wgpu::RenderPipeline,
    group_blend_pipeline: wgpu::RenderPipeline,
    opaque_pipeline: wgpu::RenderPipeline,
    layer_bgl: wgpu::BindGroupLayout,
    layer_params: wgpu::Buffer,
    params_capacity: u64,
    down_pipeline: wgpu::RenderPipeline,
    down_bgl: wgpu::BindGroupLayout,
    display_pipeline: wgpu::RenderPipeline,
    display_bgl: wgpu::BindGroupLayout,
    display_params: wgpu::Buffer,
    hatch_pipeline: wgpu::RenderPipeline,
    hatch_bgl: wgpu::BindGroupLayout,
    hatch_params: wgpu::Buffer,
    grid_pipeline: wgpu::RenderPipeline,
    grid_bgl: wgpu::BindGroupLayout,
    grid_params: wgpu::Buffer,
    /// The background grid drawn round the canvas, if it shows.
    grid: Option<BackgroundGrid>,
    sampler: wgpu::Sampler,
    /// Bound in place of a picture where none is read (the paper).
    blank: wgpu::TextureView,
    canvas: Option<CanvasTex>,
    /// The composite's scratch textures and copy under a blend mode.
    pass: PassTextures,
    /// The symbol frames' composites kept, by the frames' numbers; the textures their passes lay
    /// groups and blend modes with, by size; their pictures' parameters.
    nested: HashMap<u64, NestedTex>,
    nested_pass: PassTextures,
    nested_params: wgpu::Buffer,
    nested_capacity: u64,
    /// The effects run over symbol frames' composites.
    effects: effects::EffectPasses,
    composed: Option<u64>,
    layers: HashMap<u64, LayerTex>,
    renders: u64,
    /// A run of tiles laid side by side to be sent as one write (kept between writes).
    strip: Vec<u8>,
    /// The texture writes the last render sent.
    writes: usize,
    /// The most bytes of layer textures kept (see [`LAYER_BUDGET`]), and the most they reached
    /// since last asked.
    budget: u64,
    peak: u64,
    /// The most bytes of symbol frames' composites kept at once since last asked.
    nested_peak: u64,
    /// The most bytes of symbol frames' composites kept beyond those still to be laid (see
    /// [`NESTED_BUDGET`]).
    nested_budget: u64,
    /// The picture of the items under the one changing (laid in turns), and the items' numbers
    /// as last composited.
    below: Option<Below>,
    last_sigs: Vec<u64>,
    /// The turns the last composite was laid in (one when not laid in turns).
    turns: usize,
}

const PREMULTIPLIED_OVER: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
};

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages, dynamic: bool, size: u64) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: NonZeroU64::new(size),
        },
        count: None,
    }
}

fn pipeline(
    device: &wgpu::Device,
    label: &str,
    source: &str,
    bgl: &wgpu::BindGroupLayout,
    (vs, fs): (&str, &str),
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    topology: wgpu::PrimitiveTopology,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(bgl)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState { topology, ..Default::default() },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Begins a pass drawing into `view`.
fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

static ZEROS: [u8; TILE_BYTES] = [0; TILE_BYTES];

impl Renderer {
    /// A renderer drawing into targets of `format`.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Renderer {
        let frag = wgpu::ShaderStages::FRAGMENT;
        let layer_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("layer"),
            entries: &[
                texture_entry(0),
                uniform_entry(1, frag, true, size_of::<LayerParams>() as u64),
                texture_entry(2),
                texture_entry(3),
            ],
        });
        let down_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("down"),
            entries: &[texture_entry(0)],
        });
        let display_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("display"),
            entries: &[
                texture_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: frag,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                uniform_entry(2, wgpu::ShaderStages::VERTEX, false, size_of::<DisplayParams>() as u64),
            ],
        });
        let hatch_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hatch"),
            entries: &[
                texture_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: frag,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture_entry(2),
                uniform_entry(3, frag, false, size_of::<HatchParams>() as u64),
            ],
        });
        let list = wgpu::PrimitiveTopology::TriangleList;
        let layer_source = concat!(include_str!("shaders/blend.wgsl"), include_str!("shaders/layer.wgsl"));
        let group_source = concat!(include_str!("shaders/blend.wgsl"), include_str!("shaders/group.wgsl"));
        let canvas_pipeline = |label, source, entry, blend| {
            pipeline(device, label, source, &layer_bgl, ("vs_full", entry), CANVAS_FORMAT, blend, list)
        };
        let layer_pipeline = canvas_pipeline("layer", layer_source, "fs_layer", Some(PREMULTIPLIED_OVER));
        let layer_blend_pipeline = canvas_pipeline("layer blend", layer_source, "fs_layer_blend", None);
        let group_pipeline = canvas_pipeline("group", group_source, "fs_group", Some(PREMULTIPLIED_OVER));
        let group_blend_pipeline = canvas_pipeline("group blend", group_source, "fs_group_blend", None);
        let opaque_pipeline = canvas_pipeline("opaque base", group_source, "fs_opaque", None);
        let down_pipeline = pipeline(
            device,
            "down",
            include_str!("shaders/down.wgsl"),
            &down_bgl,
            ("vs_full", "fs_down"),
            CANVAS_FORMAT,
            None,
            list,
        );
        let display_pipeline = pipeline(
            device,
            "display",
            include_str!("shaders/display.wgsl"),
            &display_bgl,
            ("vs_display", "fs_display"),
            format,
            Some(PREMULTIPLIED_OVER),
            wgpu::PrimitiveTopology::TriangleStrip,
        );
        let hatch_pipeline = pipeline(
            device,
            "hatch",
            include_str!("shaders/hatch.wgsl"),
            &hatch_bgl,
            ("vs_full", "fs_hatch"),
            format,
            Some(PREMULTIPLIED_OVER),
            list,
        );
        let hatch_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hatch"),
            size: size_of::<HatchParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grid_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("grid"),
            entries: &[uniform_entry(0, frag, false, size_of::<GridParams>() as u64)],
        });
        let grid_pipeline = pipeline(
            device,
            "grid",
            include_str!("shaders/grid.wgsl"),
            &grid_bgl,
            ("vs_full", "fs_grid"),
            format,
            None,
            list,
        );
        let grid_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("grid"),
            size: size_of::<GridParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let params_capacity = 16;
        let layer_params = params_buffer(device, params_capacity);
        let display_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("display"),
            size: size_of::<DisplayParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("canvas"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let blank = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("blank"),
                size: extent(1, 1),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: CANVAS_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        Renderer {
            format,
            layer_pipeline,
            layer_blend_pipeline,
            group_pipeline,
            group_blend_pipeline,
            opaque_pipeline,
            layer_bgl,
            layer_params,
            params_capacity,
            down_pipeline,
            down_bgl,
            display_pipeline,
            display_bgl,
            display_params,
            hatch_pipeline,
            hatch_bgl,
            hatch_params,
            grid_pipeline,
            grid_bgl,
            grid_params,
            grid: None,
            sampler,
            blank,
            canvas: None,
            pass: PassTextures::default(),
            nested: HashMap::new(),
            nested_pass: PassTextures::default(),
            nested_params: params_buffer(device, params_capacity),
            nested_capacity: params_capacity,
            effects: effects::EffectPasses::new(device),
            composed: None,
            layers: HashMap::new(),
            renders: 0,
            strip: Vec::new(),
            writes: 0,
            budget: LAYER_BUDGET,
            peak: 0,
            nested_peak: 0,
            nested_budget: NESTED_BUDGET,
            below: None,
            last_sigs: Vec::new(),
            turns: 0,
        }
    }

    /// The format of the targets it draws into.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// How many layer textures it keeps.
    pub fn kept_layers(&self) -> usize {
        self.layers.len()
    }

    /// The most bytes of layer textures it keeps from now on (see [`LAYER_BUDGET`]).
    pub fn set_layer_budget(&mut self, bytes: u64) {
        self.budget = bytes.max(1);
    }

    /// The most bytes of symbol frames' composites it keeps beyond those a render still lays or
    /// shows, from now on (see [`NESTED_BUDGET`]).
    pub fn set_nested_budget(&mut self, bytes: u64) {
        self.nested_budget = bytes;
    }

    /// The most bytes of layer textures it keeps.
    pub fn layer_budget(&self) -> u64 {
        self.budget
    }

    /// The bytes of GPU memory its textures take now.
    pub fn texture_bytes(&self) -> TextureBytes {
        let layers = self.layers.values().map(|t| t.placement.bytes()).sum();
        let side = |w: u32, h: u32| u64::from(w) * u64::from(h) * 4;
        let canvas = self.canvas.as_ref().map_or(0, |c| {
            (0..c.levels.len() as u32).map(|l| side((c.size.0 >> l).max(1), (c.size.1 >> l).max(1))).sum()
        });
        let scratch = |s: &Scratch| side(s.texture.width(), s.texture.height());
        let composite = canvas + self.pass.bytes() + self.below.as_ref().map_or(0, |b| scratch(&b.scratch));
        let nested =
            self.nested.values().map(NestedTex::bytes).sum::<u64>() + self.nested_pass.bytes() + self.effects.bytes();
        TextureBytes { layers, composite, nested }
    }

    /// The most bytes of layer textures kept at once since it was last asked.
    pub fn take_peak_layer_bytes(&mut self) -> u64 {
        std::mem::replace(&mut self.peak, self.layers.values().map(|t| t.placement.bytes()).sum())
    }

    /// The turns the last composite was laid in: one while the frame's pictures fit the budget,
    /// none when nothing was composited.
    pub fn turns(&self) -> usize {
        self.turns
    }

    /// Forgets the composite, so the next render makes it again.
    pub fn invalidate(&mut self) {
        self.composed = None;
    }

    /// The background grid round the canvas from the next frame on (none: the plain surround).
    pub fn set_background_grid(&mut self, grid: Option<BackgroundGrid>) {
        self.grid = grid;
    }

    /// Draws `frame` into `target` (`target_size` pixels) through `view`, over `surround` (the
    /// target's colour around the canvas, as the target encodes it). The commands are returned to
    /// be submitted before anything drawn over them.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &Frame<'_>,
        target: &wgpu::TextureView,
        target_size: (u32, u32),
        view: ViewMap,
        surround: [f32; 4],
    ) -> wgpu::CommandBuffer {
        self.renders += 1;
        self.writes = 0;
        self.turns = 0;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("canvas") });
        // the symbol frames' composites first (those that can't be made show their pictures)
        let (nested_corners, made) = self.compose_nested(device, queue, &mut encoder, frame);
        let shows_nested = |l: &FrameLayer<'_>| l.nested.is_some_and(|n| nested_corners.contains_key(&n.key));
        // where each picture's texture lies (its painted tiles), and what they all take
        let leaves: Vec<&FrameLayer<'_>> = frame.leaves().into_iter().filter(|l| !shows_nested(l)).collect();
        let placements: HashMap<u64, Placement> =
            leaves.iter().map(|l| (l.id, self.placement(l.id, l.pixels))).collect();
        let shown: u64 = placements.values().map(Placement::bytes).sum();
        let in_turns = shown > self.budget;
        let max_side = composite_side(frame, device.limits().max_texture_dimension_2d, in_turns);
        let page = (frame.canvas.0.clamp(1, max_side), frame.canvas.1.clamp(1, max_side));
        let need = composite_area(frame, view, target_size, max_side);
        let roomy = composite_area(frame, widened(view, target_size, AREA_ROOM), target_size, max_side);
        let area = kept_area(self.canvas.as_ref().map(|c| (c.area, c.page)), need, roomy, page);
        // an infinite paper takes the place of the surround and the grid round the canvas
        let (surround, grid) = match frame.paper {
            Some([r, g, b]) if frame.paper_infinite => ([r, g, b, 1.0], false),
            _ => (surround, true),
        };
        let wanted = texture_size(area, page, max_side);
        let fits = |c: &CanvasTex| {
            c.size.0 >= area.width
                && c.size.1 >= area.height
                && c.size.0 <= wanted.0 + 512
                && c.size.1 <= wanted.1 + 512
        };
        if self.canvas.as_ref().is_none_or(|c| !fits(c)) {
            self.canvas = Some(canvas_texture(device, wanted, area, page));
            self.composed = None;
        }
        if let Some(c) = self.canvas.as_mut()
            && (c.area, c.page) != (area, page)
        {
            (c.area, c.page) = (area, page);
            self.composed = None;
        }
        let corners: HashMap<u64, [f32; 2]> = placements.iter().map(|(id, p)| (*id, p.origin_px())).collect();
        if in_turns {
            // more shown than the budget: what the frame doesn't show goes, and it is laid in turns
            let selection = frame.selection.map(|s| s.id);
            self.layers.retain(|id, _| placements.contains_key(id) || Some(*id) == selection);
            if let Some(sel) = frame.selection {
                let place = self.placement(sel.id, sel.pixels);
                self.sync_layer(device, queue, sel.id, sel.pixels, place);
            }
            let sigs = signatures(frame);
            if made || self.composed != Some(frame.revision) || sigs != self.last_sigs {
                encoder = self.compose_in_turns(device, queue, encoder, frame, sigs, &placements, &nested_corners);
                self.composed = Some(frame.revision);
            }
        } else {
            self.below = None;
            self.last_sigs.clear();
            let mut uploaded = false;
            for layer in &leaves {
                let place =
                    placements.get(&layer.id).copied().unwrap_or_else(|| self.placement(layer.id, layer.pixels));
                uploaded |= self.sync_layer(device, queue, layer.id, layer.pixels, place);
            }
            if let Some(sel) = frame.selection {
                let place = self.placement(sel.id, sel.pixels);
                self.sync_layer(device, queue, sel.id, sel.pixels, place);
            }
            self.note_peak();
            let keep: HashSet<u64> = placements.keys().copied().chain(frame.selection.map(|s| s.id)).collect();
            self.evict(&keep);
            if uploaded || made || self.composed != Some(frame.revision) {
                let corners = Corners { layers: &corners, nested: &nested_corners };
                self.compose(device, queue, &mut encoder, frame, &corners);
                self.composed = Some(frame.revision);
                self.turns = 1;
            }
        }
        self.display(device, queue, &mut encoder, target, target_size, view, surround, grid);
        if let Some(sel) = frame.selection {
            self.hatch(device, queue, &mut encoder, target, target_size, view, surround, sel);
        }
        encoder.finish()
    }

    /// The sizes group `n`, worked on at full size within `cap` pixels a side, goes through (see
    /// `render::full_work`), from the box round what its pictures paint as the processor finds it:
    /// each picture's painted box where its map puts it (a frame's read back from its composite:
    /// see [`effects::EffectPasses::painted_box`]), within the canvas. None: nothing painted.
    /// An error: not the GPU's to make (larger than its textures, or brought back otherwise).
    fn full_work(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        n: &Nested,
        cap: u32,
        corners: &HashMap<u64, [f32; 2]>,
    ) -> Result<Option<FullWork>, String> {
        let renders = self.renders;
        let mut bounds = IRect::EMPTY;
        for part in n.items.iter().flat_map(Layered::leaves) {
            let own = match part.nested.as_deref().filter(|inner| corners.contains_key(&inner.key)) {
                None => part.pixels.content_bounds(),
                Some(inner) => {
                    let Some(t) = self.nested.get(&inner.key) else { return Err("a frame not made".into()) };
                    match t.painted {
                        Some(found) => found,
                        None => {
                            let size = (t.texture.width(), t.texture.height());
                            let found = self.effects.painted_box((device, queue), encoder, &t.view, size, renders)?;
                            let (x, y) = (inner.area.x0, inner.area.y0);
                            let found = found
                                .map_or(IRect::EMPTY, |[x0, y0, x1, y1]| IRect::new(x0 + x, y0 + y, x1 + x, y1 + y));
                            if let Some(t) = self.nested.get_mut(&inner.key) {
                                t.painted = Some(found);
                            }
                            found
                        }
                    }
                }
            };
            bounds = bounds.union(mapped_bounds(part.matrix, own));
        }
        let bounds = bounds.intersect(IRect::from_size(n.size.0, n.size.1));
        if bounds.is_empty() {
            return Ok(None);
        }
        let most = device.limits().max_texture_dimension_2d;
        match render::full_work(bounds, cap, n.size) {
            Some(work) if work.drawn.0.max(work.drawn.1) <= most => Ok(Some(work)),
            _ => Err("not worked on at full size here".into()),
        }
    }

    /// Composites the symbol frames `frame`'s layers show (see [`FrameLayer::nested`]) not kept
    /// from before, each in a texture of its own over its area, those inside a frame before it,
    /// with the processor's sums (see [`Exact`]), within the budgets (see the module); the others
    /// are kept while they fit the frames' budget beyond those this render shows. Where each
    /// texture shown starts in its
    /// frame's pixels, by the frame's number (a frame larger than the device's textures isn't
    /// made: its layer shows its picture), and whether any was made.
    fn compose_nested(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &Frame<'_>,
    ) -> (HashMap<u64, [f32; 2]>, bool) {
        let renders = self.renders;
        self.effects.begin(renders);
        let max_side = device.limits().max_texture_dimension_2d;
        let mut order: Vec<&Nested> = Vec::new();
        let mut seen = HashSet::new();
        for layer in frame.leaves() {
            if let Some(n) = layer.nested {
                nested_in_order(n.as_ref(), &mut order, &mut seen);
            }
        }
        let mut corners = HashMap::new();
        let mut todo: Vec<&Nested> = Vec::new();
        for n in &order {
            if n.area.width() > max_side || n.area.height() > max_side {
                continue;
            }
            corners.insert(n.key, [n.area.x0 as f32, n.area.y0 as f32]);
            match self.nested.get_mut(&n.key) {
                Some(t) => t.used = renders,
                None => todo.push(n),
            }
        }
        if todo.is_empty() {
            self.evict_nested();
            return (corners, false);
        }
        // what the canvas lays itself: its pictures (kept while the frames are made) and the frames
        // it shows (kept to the end)
        let leaves = frame.leaves();
        let canvas_ids: HashSet<u64> = leaves.iter().map(|l| l.id).collect();
        let shown: HashSet<u64> = leaves.iter().filter_map(|l| l.nested.map(|n| n.key)).collect();
        // the last pass to lay each frame made and each picture
        let (mut last_frame, mut last_picture) = (HashMap::new(), HashMap::new());
        for (i, n) in todo.iter().enumerate() {
            for part in n.items.iter().flat_map(Layered::leaves) {
                match part.nested.as_deref().filter(|inner| corners.contains_key(&inner.key)) {
                    Some(inner) => last_frame.insert(inner.key, i),
                    None => last_picture.insert(part.id, i),
                };
            }
        }
        // room for every pass's parameters at once
        let count: u64 = todo.iter().map(|n| (usize::from(n.paper.is_some()) + param_count(&n.items)) as u64).sum();
        if count > self.nested_capacity {
            self.nested_capacity = count.next_power_of_two();
            self.nested_params = params_buffer(device, self.nested_capacity);
        }
        let mut params: Vec<LayerParams> = Vec::new();
        // (the parameters of frames not drawn after all)
        let mut skipped = 0u64;
        // drawn in order (a frame's own frames before it), each pass's pictures sent just before it:
        // past the layer budget the pictures of the passes before go first, past the frames' budget
        // the frames laid in all their holders (what is drawn so far sent to the GPU first, so that
        // what goes is let go)
        for (i, n) in todo.iter().enumerate() {
            // a group worked on at full size: the sizes it goes through, from the box round what
            // its pictures paint; drawn that large, its effects run there and averaged back
            let full = match n.full.map(|cap| self.full_work(device, queue, encoder, n, cap, &corners)) {
                None => None,
                Some(Ok(Some(work))) => Some(work),
                Some(found) => {
                    skipped += (usize::from(n.paper.is_some()) + param_count(&n.items)) as u64;
                    match found {
                        // nothing painted: a clear picture
                        Ok(_) => {
                            let (texture, view) =
                                frame_texture(device, (n.area.width().max(1), n.area.height().max(1)));
                            let painted = Some(IRect::EMPTY);
                            self.nested.insert(n.key, NestedTex { texture, view, used: renders, made: i, painted });
                        }
                        // not the GPU's to make: its layer shows its picture
                        Err(_) => {
                            corners.remove(&n.key);
                        }
                    }
                    continue;
                }
            };
            let items: Vec<FrameItem<'_>> = n
                .items
                .iter()
                .map(|item| {
                    item.map(&mut |p| FrameLayer {
                        id: p.id,
                        pixels: &p.pixels,
                        opacity: p.opacity,
                        tint: None,
                        transform: {
                            // (drawn at full size: placed as the processor places it there)
                            let m = full.map_or(p.matrix, |work| snapped(p.matrix.then(work.to)));
                            [m.a, m.b, m.c, m.d, m.e, m.f]
                        },
                        nearest: false,
                        blend: p.blend,
                        nested: p.nested.as_ref(),
                    })
                })
                .collect();
            let mut places: Vec<(u64, &Raster, Placement)> = Vec::new();
            for l in items.iter().flat_map(Layered::leaves) {
                if l.nested.is_some_and(|inner| corners.contains_key(&inner.key)) || places.iter().any(|p| p.0 == l.id)
                {
                    continue;
                }
                places.push((l.id, l.pixels, self.placement(l.id, l.pixels)));
            }
            let need: u64 = places
                .iter()
                .filter(|(id, _, place)| self.layers.get(id).is_none_or(|t| t.placement != *place))
                .map(|(_, _, place)| place.bytes())
                .sum();
            if self.layer_bytes() + need > self.budget {
                submit_so_far(device, queue, encoder);
                let keep: HashSet<u64> = places.iter().map(|p| p.0).chain(canvas_ids.iter().copied()).collect();
                let later = |id: &u64| last_picture.get(id).is_some_and(|&last| last > i);
                self.let_layers_go(need, &keep, later);
            }
            let mut textures = HashMap::new();
            for (id, pixels, place) in &places {
                self.sync_layer(device, queue, *id, pixels, *place);
                textures.insert(*id, place.origin_px());
            }
            self.note_peak();
            let first = params.len();
            let area = match full {
                Some(work) => [0.0, 0.0, work.drawn.0 as f32, work.drawn.1 as f32],
                None => [n.area.x0 as f32, n.area.y0 as f32, n.size.0 as f32, n.size.1 as f32],
            };
            let paper = n.paper.map(|[r, g, b, _]| {
                let (back, back_move) = back_params(UNMOVED, false);
                let tint = [f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0, 1.0];
                let opacity = [1.0, 1.0, 1.0, 0.0];
                params.push(LayerParams { tint, opacity, back, back_move, area, mode: [0.0; 4], clip: NO_CLIP });
                params.len() - 1
            });
            let planned = {
                let corners = Corners { layers: &textures, nested: &corners };
                plan(&items, 0, area, &mut params, &corners, Exact::Yes)
            };
            write_params(queue, &self.nested_params, first, params.get(first..).unwrap_or_default());
            let size = (n.area.width().max(1), n.area.height().max(1));
            let (texture, view) = frame_texture(device, size);
            self.nested.insert(n.key, NestedTex { texture, view, used: renders, made: i, painted: None });
            // (one set of scratch textures for every frame's pass, as large as the largest)
            self.nested_pass.ready_within(device, &planned, full.map_or(size, |work| work.drawn));
            self.nested_pass.used = renders;
            if let Some(work) = full {
                self.effects.full_target(device, work.drawn);
            }
            if let Some(tex) = self.nested.get(&n.key) {
                let pass = &self.nested_pass;
                let binds = self.binds_for(device, &planned, count, paper, &self.nested_params, pass);
                match full {
                    None => {
                        let target = Target::whole(&tex.texture, &tex.view);
                        self.draw_list(encoder, &planned, &binds, target, true, paper, pass);
                        // the effects it carries, over what it lays
                        self.effects.run(device, queue, encoder, (&tex.texture, &tex.view), &n.effects, renders);
                    }
                    Some(work) => {
                        if let Some((texture, view)) = self.effects.full() {
                            let target = Target { texture, view, size: work.drawn };
                            self.draw_list(encoder, &planned, &binds, target, true, paper, pass);
                        }
                        let into = (&tex.view, (n.area.x0, n.area.y0));
                        self.effects.run_full((device, queue), encoder, &work, &n.effects, into, renders);
                    }
                }
            }
            self.note_nested_peak();
            // frames no pass after this lays and the canvas doesn't show, kept within the budget
            let spare = |key: &u64| !shown.contains(key) && last_frame.get(key).is_none_or(|&last| last <= i);
            let spare_bytes: u64 = self.nested.iter().filter(|(k, _)| spare(k)).map(|(_, t)| t.bytes()).sum();
            if spare_bytes > self.nested_budget {
                submit_so_far(device, queue, encoder);
                self.let_frames_go(spare_bytes, spare);
            }
        }
        debug_assert_eq!(params.len() as u64 + skipped, count);
        self.evict_nested();
        (corners, true)
    }

    /// The bytes the pictures' textures take now.
    fn layer_bytes(&self) -> u64 {
        self.layers.values().map(|t| t.placement.bytes()).sum()
    }

    /// Lets go of pictures' textures not in `keep` until those left and `need` more fit the budget:
    /// first those no pass still to come lays (`later` says which do), the least recently drawn
    /// first.
    fn let_layers_go(&mut self, need: u64, keep: &HashSet<u64>, later: impl Fn(&u64) -> bool) {
        let mut total = self.layer_bytes();
        while total + need > self.budget {
            let next =
                self.layers.iter().filter(|(id, _)| !keep.contains(*id)).min_by_key(|(id, t)| (later(id), t.used));
            let Some((&id, t)) = next else { break };
            total -= t.placement.bytes();
            self.layers.remove(&id);
        }
    }

    /// Lets go of the symbol frames' composites `spare` takes (`bytes` of them), those drawn
    /// longest ago first, until they fit the frames' budget (see [`NESTED_BUDGET`]).
    fn let_frames_go(&mut self, bytes: u64, spare: impl Fn(&u64) -> bool) {
        let mut total = bytes;
        while total > self.nested_budget {
            let next = self.nested.iter().filter(|(k, _)| spare(k)).min_by_key(|(_, t)| (t.used, t.made));
            let Some((&key, t)) = next else { break };
            total -= t.bytes();
            self.nested.remove(&key);
        }
    }

    /// Notes the most the symbol frames' composites and their passes' textures took at once.
    fn note_nested_peak(&mut self) {
        let now = self.texture_bytes().nested;
        self.nested_peak = self.nested_peak.max(now);
    }

    /// The most bytes of symbol frames' composites and their passes' textures kept at once since
    /// it was last asked.
    pub fn take_peak_nested_bytes(&mut self) -> u64 {
        let now = self.texture_bytes().nested;
        std::mem::replace(&mut self.nested_peak, now)
    }

    /// Lets go of the symbol frames' composites this render didn't draw past [`NESTED_BUDGET`] (the
    /// least recently drawn first), and of the textures of passes this render didn't use.
    fn evict_nested(&mut self) {
        let renders = self.renders;
        let mut total: u64 = self.nested.values().filter(|t| t.used < renders).map(NestedTex::bytes).sum();
        while total > self.nested_budget {
            let oldest = self.nested.iter().filter(|(_, t)| t.used < renders).min_by_key(|(_, t)| t.used);
            let Some((&key, t)) = oldest else { break };
            total -= t.bytes();
            self.nested.remove(&key);
        }
        if self.nested_pass.used + 1 < renders {
            self.nested_pass = PassTextures::default();
        }
    }

    /// Where the texture of picture `id` (`pixels`) is to lie: where it lies, while that still
    /// covers what is painted and isn't more than four times what that needs; else round what is
    /// painted.
    fn placement(&self, id: u64, pixels: &Raster) -> Placement {
        let full = (pixels.width(), pixels.height());
        let painted = painted_tiles(pixels);
        // (past the canvas, the last tiles whole: pixels past its edge may lie in them)
        let (cols, rows) = pixels.grid();
        let sized = if pixels.has_beyond() { (cols * TILE, rows * TILE) } else { full };
        let need = cover_within(painted, pixels.grid(), sized, reach_tiles(pixels));
        match self.layers.get(&id) {
            Some(t)
                if t.full == full
                    && painted.is_none_or(|b| t.placement.covers(b))
                    && t.placement.bytes() <= 4 * need.bytes() =>
            {
                t.placement
            }
            _ => need,
        }
    }

    /// Keeps the most bytes of layer textures kept at once.
    fn note_peak(&mut self) {
        let total = self.layers.values().map(|t| t.placement.bytes()).sum();
        self.peak = self.peak.max(total);
    }

    /// Brings the texture of picture `id` up to date with `pixels`, lying at `place`; true when
    /// anything was sent.
    fn sync_layer(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: u64,
        pixels: &Raster,
        place: Placement,
    ) -> bool {
        let full = (pixels.width(), pixels.height());
        let size = place.size;
        let renders = self.renders;
        let tex = match self.layers.get_mut(&id) {
            Some(t) if t.full == full && t.placement == place => t,
            _ => {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("layer"),
                    size: extent(size.0, size.1),
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: CANVAS_FORMAT,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                let versions = vec![0; (place.tiles.0 * place.tiles.1) as usize];
                let made = LayerTex { texture, view, full, placement: place, versions, packed: None, used: renders };
                self.layers.entry(id).insert_entry(made).into_mut()
            }
        };
        tex.used = renders;
        // a packed picture never changes: sent whole once, its tiles needn't be read again (nor
        // unpacked again for it, when they were let go of)
        if pixels.packed_id().is_some() && tex.packed == pixels.packed_id() {
            return false;
        }
        let mut sent = false;
        let row_bytes = (TILE * 4) as usize;
        let ((ox, oy), (cols, rows)) = (place.origin, place.tiles);
        let (end_x, end_y) = (ox + cols as i32, oy + rows as i32);
        for ty in oy..end_y {
            let y = (ty - oy) as u32 * TILE;
            let mut tx = ox;
            while tx < end_x {
                // a run of changed tiles along the row: one write for all of it
                let start = tx;
                while tx < end_x {
                    let at = (ty - oy) as usize * cols as usize + (tx - ox) as usize;
                    let Some(kept) = tex.versions.get_mut(at) else { break };
                    let version = pixels.tile_version_at(tx, ty);
                    if *kept == version {
                        break;
                    }
                    *kept = version;
                    tx += 1;
                }
                if tx == start {
                    tx += 1;
                    continue;
                }
                sent = true;
                let run = (tx - start) as usize;
                // (the run's tiles held while they are sent: a packed picture may let go of its own)
                let tiles: Vec<_> = (start..tx).map(|t| pixels.tile_at(t, ty)).collect();
                let tile = |i: usize| tiles.get(i).and_then(Option::as_ref).map_or(&ZEROS[..], |t| &t.px[..]);
                let data: &[u8] = if run == 1 {
                    tile(0)
                } else {
                    // the run's rows side by side: row r of each tile, then row r + 1
                    self.strip.clear();
                    self.strip.reserve(run * TILE_BYTES);
                    for r in 0..TILE as usize {
                        for t in 0..run {
                            let px = tile(t);
                            let row = px.get(r * row_bytes..(r + 1) * row_bytes).or_else(|| ZEROS.get(..row_bytes));
                            self.strip.extend_from_slice(row.unwrap_or(&[]));
                        }
                    }
                    &self.strip
                };
                let x = (start - ox) as u32 * TILE;
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &tex.texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x, y, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    data,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(TILE * 4 * run as u32),
                        rows_per_image: Some(TILE),
                    },
                    extent((TILE * run as u32).min(size.0 - x), TILE.min(size.1 - y)),
                );
                self.writes += 1;
            }
        }
        // (unpacked: a picture refused the memory read clear this once, to be sent again)
        tex.packed = pixels.packed_id().filter(|_| pixels.is_unpacked());
        sent
    }

    /// How many texture writes the last render sent (each run of changed tiles along a row is one).
    pub fn writes(&self) -> usize {
        self.writes
    }

    /// Lets go of the least recently drawn layer textures past [`UNSHOWN_BUDGET`] (never this
    /// render's).
    fn evict(&mut self, keep: &HashSet<u64>) {
        let mut total: u64 = self.layers.values().map(|t| t.placement.bytes()).sum();
        while total > UNSHOWN_BUDGET.min(self.budget) {
            let oldest = self.layers.iter().filter(|(_, t)| t.used < self.renders).min_by_key(|(_, t)| t.used);
            let Some((&id, t)) = oldest else { break };
            total -= t.placement.bytes();
            self.layers.remove(&id);
        }
        // (and past the budget, pictures only symbol frames laid: their frames are kept)
        self.let_layers_go(0, keep, |_| false);
    }

    /// Writes the parameters of `frame`'s slots (the paper in slot 0, then each layer and group in
    /// order, the pictures' textures starting at `corners`) and makes the scratch textures and the
    /// copy under a blend mode it needs, each `size`; its items as planned.
    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &Frame<'_>,
        area: [f32; 4],
        size: (u32, u32),
        corners: &Corners<'_>,
    ) -> (Vec<Planned>, u64) {
        let (back, back_move) = back_params(UNMOVED, false);
        let tint = frame.paper.map_or([0.0; 4], |[r, g, b]| [r, g, b, 1.0]);
        let everywhere = if frame.paper_infinite { 1.0 } else { 0.0 };
        let mut params = vec![LayerParams {
            tint,
            opacity: [1.0, 1.0, everywhere, 0.0],
            back,
            back_move,
            area,
            mode: [0.0; 4],
            clip: NO_CLIP,
        }];
        let planned = plan(&frame.layers, 0, area, &mut params, corners, Exact::No);
        let count = params.len() as u64;
        if count > self.params_capacity {
            self.params_capacity = count.next_power_of_two();
            self.layer_params = params_buffer(device, self.params_capacity);
        }
        let mut bytes = vec![0u8; (PARAMS_STRIDE * count) as usize];
        for (slot, p) in params.iter().enumerate() {
            let at = slot * PARAMS_STRIDE as usize;
            if let Some(s) = bytes.get_mut(at..at + size_of::<LayerParams>()) {
                s.copy_from_slice(bytemuck::bytes_of(p));
            }
        }
        queue.write_buffer(&self.layer_params, 0, &bytes);
        // two scratch textures a level of groups, the canvas's size; the copy under a blend mode
        let wanted = 2 * depth_of(&planned);
        self.pass.ready(device, &planned, size);
        self.pass.scratch.truncate(wanted);
        if !blends(&planned) {
            self.pass.backdrop = None;
        }
        (planned, count)
    }

    /// The bindings of `items` (and of the paper, with `paper`), among `count` slots.
    fn binds_for(
        &self,
        device: &wgpu::Device,
        items: &[Planned],
        count: u64,
        paper: Option<usize>,
        params: &wgpu::Buffer,
        pass: &PassTextures,
    ) -> Binds {
        let backdrop = pass.backdrop.as_ref().map_or(&self.blank, |b| &b.view);
        let bind = |view: &wgpu::TextureView, mask: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("layer"),
                layout: &self.layer_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: params,
                            offset: 0,
                            size: NonZeroU64::new(size_of::<LayerParams>() as u64),
                        }),
                    },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(mask) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(backdrop) },
                ],
            })
        };
        let mut binds = Binds { slots: (0..count).map(|_| None).collect(), opaque: HashMap::new() };
        if let Some(b) = paper.and_then(|slot| binds.slots.get_mut(slot)) {
            *b = Some(bind(&self.blank, &self.blank));
        }
        self.bind_all(items, &mut binds, &bind, pass);
        binds
    }

    /// The smaller copies of the composite, each from the one before.
    fn mips(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) {
        let Some(canvas) = self.canvas.as_ref() else { return };
        for pair in canvas.levels.windows(2) {
            let [from, to] = pair else { continue };
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("down"),
                layout: &self.down_bgl,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(from) }],
            });
            let mut pass = begin(encoder, "down", to, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
            pass.set_pipeline(&self.down_pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Composites `frame` (more shown than the budget) in turns (see the module): from the picture
    /// kept of the first items while they are as it holds them, each turn's pictures sent (as many
    /// items as fit the budget), drawn and submitted, their textures then let go of but for the item
    /// changing since the last composite and those over it while they fit; the picture of the items
    /// under the one changing kept. The encoder to go on with.
    fn compose_in_turns(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mut encoder: wgpu::CommandEncoder,
        frame: &Frame<'_>,
        sigs: Vec<u64>,
        placements: &HashMap<u64, Placement>,
        nested: &HashMap<u64, [f32; 2]>,
    ) -> wgpu::CommandEncoder {
        let Some((area, size, at, texture, level0)) = self.canvas.as_ref().and_then(|c| {
            let area = [c.area.x as f32, c.area.y as f32, c.page.0 as f32, c.page.1 as f32];
            Some((area, c.size, (c.area, c.page), c.texture.clone(), c.levels.first()?.clone()))
        }) else {
            return encoder;
        };
        let corners: HashMap<u64, [f32; 2]> = placements.iter().map(|(id, p)| (*id, p.origin_px())).collect();
        let (planned, count) = self.prepare(device, queue, frame, area, size, &Corners { layers: &corners, nested });
        let n = planned.len().min(frame.layers.len());
        let paper = paper_signature(frame);
        // the picture of the first items, while they are as it holds them
        let kept = match self.below.as_ref() {
            Some(b) if b.size == size && b.at == at && b.paper == paper && sigs.starts_with(&b.sigs) => b.sigs.len(),
            _ => 0,
        };
        // the first item changed since the last composite: those under it make the picture kept
        let changed =
            sigs.iter().zip(&self.last_sigs).position(|(a, b)| a != b).unwrap_or(sigs.len().min(self.last_sigs.len()));
        let live = changed.max(kept).min(n);
        // the textures kept after: the item changing and those over it, while they fit half the
        // budget (the other half for the turns)
        let bytes_of = |item: &FrameItem<'_>| -> u64 {
            item.leaves().iter().filter_map(|l| placements.get(&l.id)).map(Placement::bytes).sum()
        };
        let mut keep = HashSet::new();
        let mut kept_bytes = 0;
        for item in frame.layers.get(live..n).unwrap_or_default() {
            let bytes = bytes_of(item);
            if kept_bytes + bytes > self.budget / 2 {
                break;
            }
            kept_bytes += bytes;
            keep.extend(item.leaves().iter().map(|l| l.id));
        }
        // the others go now (each is sent in its turn), so that every turn has room
        let selection = frame.selection.map(|s| s.id);
        self.layers.retain(|id, _| keep.contains(id) || Some(*id) == selection);
        let copy = |encoder: &mut wgpu::CommandEncoder, from: &wgpu::Texture, to: &wgpu::Texture| {
            let at = |texture| wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            };
            encoder.copy_texture_to_texture(at(from), at(to), extent(size.0, size.1));
        };
        if kept > 0
            && let Some(b) = self.below.as_ref()
        {
            copy(&mut encoder, &b.scratch.texture, &texture);
        }
        let target = Target::whole(&texture, &level0);
        let mut i = kept;
        loop {
            // this turn's items: as many as the room left takes (one at least), ending where the
            // picture is kept
            let stop = if i < live { live } else { n };
            let resident: u64 = self.layers.values().map(|t| t.placement.bytes()).sum();
            let room = self.budget.saturating_sub(resident);
            let new_bytes = |item: &FrameItem<'_>| -> u64 {
                item.leaves()
                    .iter()
                    .filter_map(|l| placements.get(&l.id).map(|p| (l.id, p)))
                    .filter(|(id, p)| self.layers.get(id).is_none_or(|t| t.placement != **p))
                    .map(|(_, p)| p.bytes())
                    .sum()
            };
            let mut end = i;
            let mut bytes = 0;
            while end < stop {
                let more = frame.layers.get(end).map_or(0, new_bytes);
                if end > i && bytes + more > room {
                    break;
                }
                bytes += more;
                end += 1;
            }
            let items = frame.layers.get(i..end).unwrap_or_default();
            for layer in items.iter().flat_map(Layered::leaves) {
                // (a symbol frame's composite shows in its picture's place: the picture isn't read)
                if layer.nested.is_some_and(|n| nested.contains_key(&n.key)) {
                    continue;
                }
                let place =
                    placements.get(&layer.id).copied().unwrap_or_else(|| self.placement(layer.id, layer.pixels));
                self.sync_layer(device, queue, layer.id, layer.pixels, place);
            }
            self.note_peak();
            let turn = planned.get(i..end).unwrap_or_default();
            let binds = self.binds_for(
                device,
                turn,
                count,
                (i == 0 && frame.paper.is_some()).then_some(0),
                &self.layer_params,
                &self.pass,
            );
            self.draw_list(&mut encoder, turn, &binds, target, i == 0, (i == 0).then_some(0), &self.pass);
            self.turns += 1;
            // the items under the one changing, kept as one picture
            if end == live && live > kept {
                if self.below.as_ref().is_none_or(|b| b.size != size) {
                    self.below =
                        Some(Below { scratch: below_texture(device, size), sigs: Vec::new(), paper, at, size });
                }
                if let Some(b) = self.below.as_mut() {
                    copy(&mut encoder, &texture, &b.scratch.texture);
                    b.sigs = sigs.get(..live).unwrap_or_default().to_vec();
                    (b.paper, b.at) = (paper, at);
                }
            }
            // their textures go, but those kept
            for layer in items.iter().flat_map(Layered::leaves) {
                if !keep.contains(&layer.id) {
                    self.layers.remove(&layer.id);
                }
            }
            i = end;
            if i >= n {
                break;
            }
            // drawn before the next turn is sent: its textures are let go of first
            let done = queue.submit([std::mem::replace(
                &mut encoder,
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("canvas") }),
            )
            .finish()]);
            if let Err(e) = wait_for(device, done, WAIT_LONGEST, || false) {
                log::warn!("a turn of the composite wasn't waited for: {e}");
            }
        }
        self.mips(device, &mut encoder);
        self.last_sigs = sigs;
        encoder
    }

    fn compose(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &Frame<'_>,
        corners: &Corners<'_>,
    ) {
        let Some((area, size)) = self
            .canvas
            .as_ref()
            .map(|c| ([c.area.x as f32, c.area.y as f32, c.page.0 as f32, c.page.1 as f32], c.size))
        else {
            return;
        };
        let (planned, count) = self.prepare(device, queue, frame, area, size, corners);
        let paper = frame.paper.is_some().then_some(0);
        let binds = self.binds_for(device, &planned, count, paper, &self.layer_params, &self.pass);
        let Some(canvas) = self.canvas.as_ref() else { return };
        if let Some(level0) = canvas.levels.first() {
            let target = Target::whole(&canvas.texture, level0);
            self.draw_list(encoder, &planned, &binds, target, true, Some(0), &self.pass);
        }
        self.mips(device, encoder);
    }

    /// Makes the bindings of each of `items`: a layer's picture, or a group's scratch textures (and,
    /// for a shown base, the one making it opaque).
    fn bind_all(
        &self,
        items: &[Planned],
        binds: &mut Binds,
        bind: &impl Fn(&wgpu::TextureView, &wgpu::TextureView) -> wgpu::BindGroup,
        pass: &PassTextures,
    ) {
        for item in items {
            match item {
                Planned::Layer { slot, nested: Some(key), .. } => {
                    if let (Some(b), Some(tex)) = (binds.slots.get_mut(*slot), self.nested.get(key)) {
                        *b = Some(bind(&tex.view, &self.blank));
                    }
                }
                Planned::Layer { slot, id, .. } => {
                    if let (Some(b), Some(tex)) = (binds.slots.get_mut(*slot), self.layers.get(id)) {
                        *b = Some(bind(&tex.view, &self.blank));
                    }
                }
                Planned::Group { slot, depth, base, show_base, members, .. } => {
                    if let (Some(b), Some(group), Some(mask)) =
                        (binds.slots.get_mut(*slot), pass.scratch.get(2 * depth), pass.scratch.get(2 * depth + 1))
                    {
                        *b = Some(bind(&group.view, &mask.view));
                        if *show_base {
                            binds.opaque.insert(*slot, bind(&mask.view, &self.blank));
                        }
                    }
                    if let Some(base) = base {
                        self.bind_all(base, binds, bind, pass);
                    }
                    self.bind_all(members, binds, bind, pass);
                }
            }
        }
    }

    /// Draws `items` into `target` (cleared first with `clear`), after slot `first` (the paper):
    /// each group laid together in its level's scratch texture (a masked group's base alone in the
    /// other) and then laid on; anything with a blend mode laid onto a copy of the target.
    fn draw_list(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        items: &[Planned],
        binds: &Binds,
        target: Target<'_>,
        clear: bool,
        first: Option<usize>,
        pass: &PassTextures,
    ) {
        let mut pending: Vec<(usize, Draw)> = first.into_iter().map(|slot| (slot, Draw::Layer)).collect();
        let mut cleared = !clear;
        for item in items {
            match item {
                Planned::Layer { slot, bytes: Some(r), .. } => {
                    // (only where it may change anything: the copy and the draw within that)
                    let (w, h) = (target.texture.width() as i32, target.texture.height() as i32);
                    let (x0, y0, x1, y1) = (r[0].clamp(0, w), r[1].clamp(0, h), r[2].clamp(0, w), r[3].clamp(0, h));
                    if x0 >= x1 || y0 >= y1 {
                        continue;
                    }
                    let part = [x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32];
                    self.flush(encoder, &mut pending, binds, target, &mut cleared);
                    self.copy_backdrop(encoder, target, pass, Some(part));
                    pending.push((*slot, Draw::LayerBlend));
                    self.flush_within(encoder, &mut pending, binds, target, &mut cleared, Some(part));
                }
                Planned::Layer { slot, blend, .. } if *blend == BlendMode::Normal => pending.push((*slot, Draw::Layer)),
                Planned::Layer { slot, .. } => {
                    self.flush(encoder, &mut pending, binds, target, &mut cleared);
                    self.copy_backdrop(encoder, target, pass, None);
                    pending.push((*slot, Draw::LayerBlend));
                    self.flush(encoder, &mut pending, binds, target, &mut cleared);
                }
                Planned::Group { slot, depth, base, show_base, members, blend } => {
                    self.flush(encoder, &mut pending, binds, target, &mut cleared);
                    if let (Some(group), Some(mask)) = (pass.scratch.get(2 * depth), pass.scratch.get(2 * depth + 1)) {
                        let group = Target { texture: &group.texture, view: &group.view, size: target.size };
                        let mask = Target { texture: &mask.texture, view: &mask.view, size: target.size };
                        let mut group_clear = true;
                        if let Some(base) = base {
                            self.draw_list(encoder, base, binds, mask, true, None, pass);
                            if *show_base {
                                // the base's colours, opaque, under its run
                                let mut opaque = vec![(*slot, Draw::Opaque)];
                                let mut fresh = false;
                                self.flush(encoder, &mut opaque, binds, group, &mut fresh);
                                group_clear = false;
                            }
                        }
                        self.draw_list(encoder, members, binds, group, group_clear, None, pass);
                    }
                    if *blend == BlendMode::Normal {
                        pending.push((*slot, Draw::Group));
                    } else {
                        self.copy_backdrop(encoder, target, pass, None);
                        pending.push((*slot, Draw::GroupBlend));
                        self.flush(encoder, &mut pending, binds, target, &mut cleared);
                    }
                }
            }
        }
        self.flush(encoder, &mut pending, binds, target, &mut cleared);
    }

    /// Copies `target` as it is now into the backdrop (all of it, or `part`: x, y, width, height),
    /// for what is laid on it with a blend mode.
    fn copy_backdrop(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: Target<'_>,
        pass: &PassTextures,
        part: Option<[u32; 4]>,
    ) {
        let Some(backdrop) = pass.backdrop.as_ref() else { return };
        let (w, h) = target.size;
        if backdrop.texture.width() < w || backdrop.texture.height() < h {
            return;
        }
        let [x, y, pw, ph] = part.unwrap_or([0, 0, w, h]);
        let at = |texture| wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        };
        encoder.copy_texture_to_texture(at(target.texture), at(&backdrop.texture), extent(pw, ph));
    }

    /// Draws the slots waiting into `target` in one pass, clearing it first if it isn't yet.
    fn flush(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pending: &mut Vec<(usize, Draw)>,
        binds: &Binds,
        target: Target<'_>,
        cleared: &mut bool,
    ) {
        self.flush_within(encoder, pending, binds, target, cleared, None);
    }

    /// As [`Self::flush`], drawing only within `part` (x, y, width, height) when given.
    fn flush_within(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pending: &mut Vec<(usize, Draw)>,
        binds: &Binds,
        target: Target<'_>,
        cleared: &mut bool,
        part: Option<[u32; 4]>,
    ) {
        if *cleared && pending.is_empty() {
            return;
        }
        let load = if *cleared { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) };
        let mut pass = begin(encoder, "compose", target.view, load);
        let (tw, th) = target.size;
        if (target.texture.width(), target.texture.height()) != (tw, th) {
            // (a scratch texture larger than what is drawn: only its top left)
            pass.set_viewport(0.0, 0.0, tw as f32, th as f32, 0.0, 1.0);
            pass.set_scissor_rect(0, 0, tw, th);
        }
        if let Some([x, y, w, h]) = part {
            pass.set_scissor_rect(x, y, w, h);
        }
        for (slot, draw) in pending.drain(..) {
            let bind = match draw {
                Draw::Opaque => binds.opaque.get(&slot),
                _ => binds.slots.get(slot).and_then(Option::as_ref),
            };
            let Some(bind) = bind else { continue };
            pass.set_pipeline(match draw {
                Draw::Layer => &self.layer_pipeline,
                Draw::LayerBlend => &self.layer_blend_pipeline,
                Draw::Group => &self.group_pipeline,
                Draw::GroupBlend => &self.group_blend_pipeline,
                Draw::Opaque => &self.opaque_pipeline,
            });
            pass.set_bind_group(0, bind, &[(slot as u64 * PARAMS_STRIDE) as u32]);
            pass.draw(0..3, 0..1);
        }
        *cleared = true;
    }

    fn display(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        target_size: (u32, u32),
        view: ViewMap,
        surround: [f32; 4],
        with_grid: bool,
    ) {
        let [r, g, b, a] = surround.map(f64::from);
        let mut pass = begin(encoder, "display", target, wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }));
        if let Some(grid) = self.grid.filter(|g| with_grid && g.period.is_finite() && g.period >= 1.0) {
            let p = GridParams { lines: [grid.period, grid.width.max(0.0), 0.0, 0.0], colour: grid.colour };
            queue.write_buffer(&self.grid_params, 0, bytemuck::bytes_of(&p));
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("grid"),
                layout: &self.grid_bgl,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: self.grid_params.as_entire_binding() }],
            });
            pass.set_pipeline(&self.grid_pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        let Some(canvas) = self.canvas.as_ref() else { return };
        if !view.iter().all(|v| v.is_finite()) {
            return;
        }
        let [va, vb, vc, vd, ve, vf] = view;
        let a = canvas.area;
        let (w, h) = (a.width as f32, a.height as f32);
        let p = DisplayParams {
            m: [va, vb, vc, vd],
            t: [ve, vf, a.x as f32, a.y as f32],
            size: [w, h, w / canvas.size.0.max(1) as f32, h / canvas.size.1.max(1) as f32],
            screen: [target_size.0.max(1) as f32, target_size.1.max(1) as f32, 0.0, 0.0],
        };
        queue.write_buffer(&self.display_params, 0, bytemuck::bytes_of(&p));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("display"),
            layout: &self.display_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&canvas.all) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: self.display_params.as_entire_binding() },
            ],
        });
        pass.set_pipeline(&self.display_pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..4, 0..1);
    }

    /// Hatches the screen outside the selection `sel`, over what `display` drew.
    fn hatch(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        target_size: (u32, u32),
        view: ViewMap,
        surround: [f32; 4],
        sel: FrameSelection<'_>,
    ) {
        let (Some(canvas), Some(mask)) = (self.canvas.as_ref(), self.layers.get(&sel.id)) else { return };
        let [mx, my] = mask.placement.origin_px();
        let (Some(back), Some(into_mask)) = (inverse(view), inverse(sel.transform)) else { return };
        let a = canvas.area;
        let (w, h) = (a.width as f32, a.height as f32);
        let strength = if sel.strength.is_finite() { sel.strength.clamp(0.0, 1.0) } else { 1.0 };
        let p = HatchParams {
            back: [back[0], back[1], back[2], back[3]],
            back_t: [back[4], back[5], a.x as f32, a.y as f32],
            size: [w, h, w / canvas.size.0.max(1) as f32, h / canvas.size.1.max(1) as f32],
            screen: [target_size.0.max(1) as f32, target_size.1.max(1) as f32, sel.time, strength],
            surround,
            mask: [into_mask[0], into_mask[1], into_mask[2], into_mask[3]],
            mask_t: [into_mask[4], into_mask[5], mx, my],
        };
        queue.write_buffer(&self.hatch_params, 0, bytemuck::bytes_of(&p));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hatch"),
            layout: &self.hatch_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&canvas.all) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&mask.view) },
                wgpu::BindGroupEntry { binding: 3, resource: self.hatch_params.as_entire_binding() },
            ],
        });
        let mut pass = begin(encoder, "hatch", target, wgpu::LoadOp::Load);
        pass.set_pipeline(&self.hatch_pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The page's pixels in the composite (premultiplied, row by row), as the last render made it.
    pub fn read_canvas(&self, gpu: &Gpu) -> Result<Vec<u8>, String> {
        let canvas = self.canvas.as_ref().ok_or("nothing rendered yet")?;
        let page = Area { x: 0, y: 0, width: canvas.page.0, height: canvas.page.1 };
        if !canvas.area.holds(page) {
            return Err("the last composite was made off the page".into());
        }
        let origin = (canvas.area.x.unsigned_abs(), canvas.area.y.unsigned_abs());
        read_texture_rect(gpu, &canvas.texture, origin, canvas.page)
    }

    /// The whole composite (premultiplied, row by row) and the part of the plane it covers.
    pub fn read_composite(&self, gpu: &Gpu) -> Result<(Area, Vec<u8>), String> {
        let canvas = self.canvas.as_ref().ok_or("nothing rendered yet")?;
        let a = canvas.area;
        Ok((a, read_texture_rect(gpu, &canvas.texture, (0, 0), (a.width, a.height))?))
    }
}

/// The size of the composite's texture for `area`: the page's own when it is only the page, else
/// the area's rounded up (so small changes keep the texture).
fn texture_size(area: Area, page: (u32, u32), max_side: u32) -> (u32, u32) {
    if (area.x, area.y, area.width, area.height) == (0, 0, page.0, page.1) {
        return page;
    }
    let up = |v: u32| v.div_ceil(256).saturating_mul(256).min(max_side.max(v));
    (up(area.width), up(area.height))
}

/// How many parameter slots planning `items` takes (see [`plan`]): one for each picture and group.
fn param_count<T>(items: &[Layered<T>]) -> usize {
    items
        .iter()
        .map(|item| match item {
            Layered::One(_) => 1,
            Layered::Masked { base, members, .. } => 1 + param_count(base) + param_count(members),
            Layered::Group { items, .. } => 1 + param_count(items),
        })
        .sum()
}

/// Writes `params` into `buffer` from slot `first` on.
fn write_params(queue: &wgpu::Queue, buffer: &wgpu::Buffer, first: usize, params: &[LayerParams]) {
    if params.is_empty() {
        return;
    }
    let mut bytes = vec![0u8; PARAMS_STRIDE as usize * params.len()];
    for (k, p) in params.iter().enumerate() {
        let at = k * PARAMS_STRIDE as usize;
        if let Some(s) = bytes.get_mut(at..at + size_of::<LayerParams>()) {
            s.copy_from_slice(bytemuck::bytes_of(p));
        }
    }
    queue.write_buffer(buffer, first as u64 * PARAMS_STRIDE, &bytes);
}

/// Sends what `encoder` holds to the GPU now and goes on in a new one, so that the textures it
/// used can be let go once it is done.
fn submit_so_far(device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder) {
    let fresh = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("canvas") });
    queue.submit([std::mem::replace(encoder, fresh).finish()]);
}

fn params_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("layer params"),
        size: PARAMS_STRIDE * capacity.max(1),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// A texture the canvas's size: to draw a group into (and copy from), or (`backdrop`) to copy into.
fn scratch_texture(device: &wgpu::Device, size: (u32, u32), backdrop: bool) -> Scratch {
    let usage = if backdrop {
        wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(if backdrop { "backdrop" } else { "group" }),
        size: extent(size.0, size.1),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: CANVAS_FORMAT,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Scratch { texture, view }
}

/// A texture the canvas's size to keep a copy of the composite in (see [`Below`]).
fn below_texture(device: &wgpu::Device, size: (u32, u32)) -> Scratch {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("below"),
        size: extent(size.0, size.1),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: CANVAS_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Scratch { texture, view }
}

fn canvas_texture(device: &wgpu::Device, size: (u32, u32), area: Area, page: (u32, u32)) -> CanvasTex {
    let mips = size.0.max(size.1).max(1).ilog2() + 1;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("canvas"),
        size: extent(size.0, size.1),
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: CANVAS_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let levels = (0..mips)
        .map(|level| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some("canvas level"),
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        })
        .collect();
    let all = texture.create_view(&wgpu::TextureViewDescriptor::default());
    CanvasTex { texture, size, area, page, levels, all }
}

fn extent(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 }
}

/// Reads a texture's first level back: 4 bytes a pixel, rows top to bottom without padding.
pub fn read_texture(gpu: &Gpu, texture: &wgpu::Texture, width: u32, height: u32) -> Result<Vec<u8>, String> {
    read_texture_rect(gpu, texture, (0, 0), (width, height))
}

/// Reads `size` pixels of a texture's first level from `origin`, as [`read_texture`] does: in bands
/// of rows within [`READBACK_BAND`] and the device's `max_buffer_size`, each waited for in slices
/// (see [`wait_for`]).
pub fn read_texture_rect(
    gpu: &Gpu,
    texture: &wgpu::Texture,
    origin: (u32, u32),
    size: (u32, u32),
) -> Result<Vec<u8>, String> {
    let band = READBACK_BAND.min(gpu.device.limits().max_buffer_size);
    read_texture_in_bands(gpu, texture, origin, size, band).map(|(px, _)| px)
}

/// [`read_texture_rect`] with each band's buffer at most `band` bytes: the pixels, and how many
/// bands they were read in. Refused when one row is more than a band holds, and when the GPU
/// doesn't finish (lost, or past [`WAIT_LONGEST`]).
pub fn read_texture_in_bands(
    gpu: &Gpu,
    texture: &wgpu::Texture,
    origin: (u32, u32),
    (width, height): (u32, u32),
    band: u64,
) -> Result<(Vec<u8>, u32), String> {
    let row = width as usize * 4;
    let padded = row.div_ceil(256) * 256;
    let rows = (band / padded.max(1) as u64).min(u64::from(height.max(1))) as u32;
    if rows == 0 {
        return Err(format!("a row of {width} pixels needs more than a readback of {band} bytes holds"));
    }
    let mut out = Vec::with_capacity(row * height as usize);
    let mut bands = 0;
    let mut y = 0;
    while y < height {
        let h = rows.min(height - y);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded * h as usize) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder =
            gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("readback") });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: origin.0, y: origin.1 + y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded as u32),
                    rows_per_image: Some(h),
                },
            },
            extent(width, h),
        );
        let done = gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        wait_for(&gpu.device, done, WAIT_LONGEST, || gpu.watch.is_lost())?;
        rx.recv_timeout(WAIT_SLICE).map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let view = buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        for chunk in view.chunks(padded.max(1)) {
            out.extend_from_slice(chunk.get(..row).unwrap_or(chunk));
        }
        drop(view);
        buffer.unmap();
        bands += 1;
        y += h;
    }
    Ok((out, bands))
}

/// Waits for the GPU to finish submission `done`, [`WAIT_SLICE`] at a time, looking between slices
/// whether the device was `lost`; gives up past `longest` or when it was. A device lost in the
/// middle of a wait (which wgpu may answer with a panic) is an error, never a panic. How many
/// slices it took.
pub fn wait_for(
    device: &wgpu::Device,
    done: wgpu::SubmissionIndex,
    longest: std::time::Duration,
    lost: impl Fn() -> bool,
) -> Result<u32, String> {
    let started = std::time::Instant::now();
    let mut slices = 0;
    loop {
        slices += 1;
        let poll = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            device.poll(wgpu::PollType::Wait { submission_index: Some(done.clone()), timeout: Some(WAIT_SLICE) })
        }));
        match poll {
            Ok(Ok(_)) => return Ok(slices),
            Ok(Err(wgpu::PollError::Timeout)) => {}
            Ok(Err(e)) => return Err(e.to_string()),
            Err(_) => return Err("the GPU device was lost while it was waited for".into()),
        }
        if lost() {
            return Err("the GPU device was lost".into());
        }
        if started.elapsed() >= longest {
            return Err(format!("the GPU didn't finish within {} ms", longest.as_millis()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device's error says what kind it is: out of memory said as such.
    #[test]
    fn a_device_s_error_says_its_kind() {
        let oom = wgpu::Error::OutOfMemory { source: Box::new(std::io::Error::other("no room")) };
        assert!(
            error_line(&oom, 3).starts_with("the GPU is out of memory (GPU error 3 so far): "),
            "{}",
            error_line(&oom, 3)
        );
        let refused = wgpu::Error::Validation {
            source: Box::new(std::io::Error::other("bad")),
            description: "a bind group that doesn't match".to_owned(),
        };
        assert_eq!(error_line(&refused, 1), "GPU error (1 so far), work it refused: a bind group that doesn't match");
    }

    fn painted(w: u32, h: u32, x: u32, y: u32) -> Raster {
        let mut r = Raster::new(w, h);
        if let Some(t) = r.tile_mut(x / TILE, y / TILE) {
            t.px[0..4].copy_from_slice(&[0, 0, 0, 255]);
        }
        r
    }

    fn frame<'a>(canvas: (u32, u32), layers: &[(&'a Raster, [f32; 6])]) -> Frame<'a> {
        Frame {
            canvas,
            paper: Some([1.0; 3]),
            paper_infinite: false,
            layers: layers
                .iter()
                .enumerate()
                .map(|(i, &(pixels, transform))| {
                    Layered::One(FrameLayer {
                        nested: None,
                        id: i as u64,
                        pixels,
                        opacity: 1.0,
                        tint: None,
                        transform,
                        nearest: false,
                        blend: BlendMode::Normal,
                    })
                })
                .collect(),
            selection: None,
            revision: 1,
        }
    }

    /// The whole page and plenty round it in a 1000 × 1000 target.
    const FAR: ViewMap = [0.1, 0.0, 0.0, 0.1, 400.0, 400.0];

    #[test]
    fn the_area_is_the_page_while_everything_stays_on_it() {
        let ink = painted(1000, 600, 500, 300);
        let f = frame((1000, 600), &[(&ink, UNMOVED), (&ink, [1.0, 0.0, 0.0, 1.0, 10.0, 0.0])]);
        assert_eq!(composite_area(&f, FAR, (1000, 1000), 8192), Area { x: 0, y: 0, width: 1000, height: 600 });
        // nothing painted reaches nowhere, however far it is moved
        let empty = Raster::new(1000, 600);
        let f = frame((1000, 600), &[(&empty, [1.0, 0.0, 0.0, 1.0, 5000.0, 0.0])]);
        assert_eq!(composite_area(&f, FAR, (1000, 1000), 8192), Area { x: 0, y: 0, width: 1000, height: 600 });
    }

    #[test]
    fn a_layer_moved_past_the_page_widens_the_area_by_its_painted_tiles() {
        // a dot in the tile at (0..64, 0..64), moved 100 left and 30 up
        let ink = painted(1000, 600, 0, 0);
        let f = frame((1000, 600), &[(&ink, [1.0, 0.0, 0.0, 1.0, -100.0, -30.0])]);
        assert_eq!(composite_area(&f, FAR, (1000, 1000), 8192), Area { x: -100, y: -30, width: 1100, height: 630 });
        // turned a quarter about the origin: x' = -y, y' = x; the tile lands at (-64..0, 0..64)
        let f = frame((1000, 600), &[(&ink, [0.0, 1.0, -1.0, 0.0, 0.0, 0.0])]);
        assert_eq!(composite_area(&f, FAR, (1000, 1000), 8192), Area { x: -64, y: 0, width: 1064, height: 600 });
    }

    #[test]
    fn the_area_reaches_no_further_than_a_page_beyond_or_the_view_shows() {
        let ink = painted(1000, 600, 999, 599);
        // moved far right and down: a page's size past the edges at most
        let f = frame((1000, 600), &[(&ink, [1.0, 0.0, 0.0, 1.0, 5000.0, 5000.0])]);
        assert_eq!(composite_area(&f, FAR, (1000, 1000), 8192), Area { x: 0, y: 0, width: 2000, height: 1200 });
        // a view showing only x up to (1000 - 400) / 0.1 = 6000, y up to 6000: so far, in steps
        let f = frame((1000, 600), &[(&ink, [1.0, 0.0, 0.0, 1.0, 300.0, 0.0])]);
        assert_eq!(composite_area(&f, FAR, (1000, 1000), 8192), Area { x: 0, y: 0, width: 1300, height: 600 });
        // zoomed in on the page's middle: what lies past the edge isn't shown, so not composited
        let close = [4.0, 0.0, 0.0, 4.0, -1500.0, -1000.0];
        assert_eq!(composite_area(&f, close, (1000, 1000), 8192), Area { x: 0, y: 0, width: 1000, height: 600 });
        // a view reaching 156 past the right edge takes the plane up to its next step, 1280
        let edge = [1.0, 0.0, 0.0, 1.0, -156.0, 0.0];
        assert_eq!(composite_area(&f, edge, (1000, 600), 8192), Area { x: 0, y: 0, width: 1280, height: 600 });
    }

    /// A pinch out from four times close to a tenth over a page with a layer reaching a page past
    /// each side, and back in, a step of 3 % a frame (and a pan across): the area the composite is
    /// made in changes every step of the plane when it follows the view, a few times when kept
    /// while it holds what shows; it never fails to hold what shows; with nothing past the page it
    /// is the page throughout.
    #[test]
    fn a_pinch_over_layers_past_the_page_keeps_the_composites_area_while_it_holds_what_shows() {
        let mut ink = Raster::new(1000, 600);
        for (x, y) in [(0, 0), (999, 599)] {
            if let Some(t) = ink.tile_mut(x / TILE, y / TILE) {
                t.px[0..4].copy_from_slice(&[0, 0, 0, 255]);
            }
        }
        let past = [3.0, 0.0, 0.0, 3.0, -1000.0, -600.0];
        let target = (1600, 1000);
        // the page's middle in the target's, at zoom z, moved by `pan` target pixels
        let view_at = |z: f32, pan: f32| -> ViewMap { [z, 0.0, 0.0, z, 800.0 - 500.0 * z + pan, 500.0 - 300.0 * z] };
        let mut zooms: Vec<f32> = Vec::new();
        let mut z = 4.0f32;
        while z > 0.1 {
            zooms.push(z);
            z /= 1.03;
        }
        let back: Vec<f32> = zooms.iter().rev().copied().collect();
        zooms.extend(back);
        let views: Vec<ViewMap> =
            zooms.iter().map(|&z| view_at(z, 0.0)).chain((0..60).map(|i| view_at(1.0, i as f32 * 20.0))).collect();
        let count = |f: &Frame<'_>, keep: bool| {
            let (mut kept, mut changes) = (None::<(Area, (u32, u32))>, 0);
            for &v in &views {
                let need = composite_area(f, v, target, 8192);
                let area = if keep {
                    let roomy = composite_area(f, widened(v, target, AREA_ROOM), target, 8192);
                    kept_area(kept, need, roomy, f.canvas)
                } else {
                    need
                };
                assert!(area.holds(need), "{area:?} holds {need:?}");
                if kept.map(|k| k.0) != Some(area) {
                    changes += 1;
                }
                kept = Some((area, f.canvas));
            }
            changes
        };
        let f = frame((1000, 600), &[(&ink, past)]);
        let (following, keeping) = (count(&f, false), count(&f, true));
        println!("{} views: the area changed {following} times following the view, {keeping} kept", views.len());
        assert!(following > 20, "{following}");
        assert!(keeping <= 8, "{keeping}");
        let on_page = frame((1000, 600), &[(&ink, UNMOVED)]);
        assert_eq!(count(&on_page, true), 1);
        // a kept area much larger than what a close view needs gives way to a roomy one; one
        // needing only the page has the page
        let huge = Area { x: -1000, y: -600, width: 3000, height: 1800 };
        let near = Area { x: 0, y: 0, width: 1256, height: 600 };
        let page = Area { x: 0, y: 0, width: 1000, height: 600 };
        assert_eq!(kept_area(Some((huge, (1000, 600))), near, near, (1000, 600)), near);
        assert_eq!(kept_area(Some((huge, (1000, 600))), near, huge, (1000, 600)), huge);
        assert_eq!(kept_area(Some((huge, (1000, 600))), page, huge, (1000, 600)), page);
        // another page: made anew
        assert_eq!(kept_area(Some((huge, (999, 600))), near, near, (1000, 600)), near);
    }

    #[test]
    fn the_area_fits_the_largest_texture_sharing_the_room_between_its_sides() {
        let ink = Raster::new(1000, 600);
        let mut ink = ink;
        for (x, y) in [(0, 0), (999, 599)] {
            if let Some(t) = ink.tile_mut(x / TILE, y / TILE) {
                t.px[0..4].copy_from_slice(&[0, 0, 0, 255]);
            }
        }
        // scaled 3 times about the page's middle: reaching a page past each side
        let f = frame((1000, 600), &[(&ink, [3.0, 0.0, 0.0, 3.0, -1000.0, -600.0])]);
        assert_eq!(composite_area(&f, FAR, (1000, 1000), 8192), Area { x: -1000, y: -600, width: 3000, height: 1800 });
        assert_eq!(composite_area(&f, FAR, (1000, 1000), 2000), Area { x: -500, y: -600, width: 2000, height: 1800 });
    }

    /// A view showing none of the page (a camera flown far off it, followed while playing): the
    /// area is where the view shows what the layers reach there, so they show; at most three pages
    /// each way (as round the page) round the middle of what shows, and the largest texture;
    /// nothing reaching there, the page.
    #[test]
    fn a_view_far_off_the_page_has_the_area_where_it_shows_the_layers() {
        // a dot in the tile at (0..64, 0..64), moved 6000 left and 1500 down; one on the page
        let ink = painted(1000, 600, 0, 0);
        let f = frame((1000, 600), &[(&ink, [1.0, 0.0, 0.0, 1.0, -6000.0, 1500.0]), (&ink, UNMOVED)]);
        // 1:1 on a 1000 × 1000 target, showing (-6400..-5400, 1200..2200)
        let camera = [1.0, 0.0, 0.0, 1.0, 6400.0, -1200.0];
        let a = composite_area(&f, camera, (1000, 1000), 8192);
        assert!(a.holds(Area { x: -6000, y: 1500, width: 64, height: 64 }), "{a:?}");
        // (where the two reach together, -6000..64 by 0..1564, within the view and its margin)
        assert_eq!(a, Area { x: -6000, y: 1136, width: 664, height: 428 });
        // the view a little off: only what it shows of them
        let off = [1.0, 0.0, 0.0, 1.0, 8000.0, -1200.0];
        assert_eq!(composite_area(&f, off, (1000, 1000), 8192), Area { x: 0, y: 0, width: 1000, height: 600 });
        // a picture scaled ten times far off, a view a twentieth of the size showing (-25000..-5000,
        // -10000..10000): as many pixels as the target holds (more than the page) round the middle
        // of what shows, cut to the largest texture
        let mut big = Raster::new(1000, 600);
        for (x, y) in [(0, 0), (999, 599)] {
            if let Some(t) = big.tile_mut(x / TILE, y / TILE) {
                t.px[0..4].copy_from_slice(&[0, 0, 0, 255]);
            }
        }
        let f = frame((1000, 600), &[(&big, [10.0, 0.0, 0.0, 10.0, -20000.0, -3000.0])]);
        let wide = [0.05, 0.0, 0.0, 0.05, 1250.0, 500.0];
        assert_eq!(composite_area(&f, wide, (1000, 1000), 8192), Area { x: -15645, y: -387, width: 1290, height: 774 });
        assert_eq!(composite_area(&f, wide, (1000, 1000), 1000), Area { x: -15500, y: -387, width: 1000, height: 774 });
    }

    /// A camera far off a 1920 × 1080 page among layers reaching over many pages, played on a
    /// 2560 × 1600 screen at 121 % (a tablet's composite there took 267 MB, some twenty times what
    /// the page's takes, for reaching up to three pages each way and keeping a roomier one): the
    /// composite holds what the view shows of them and no more than the view and a margin of
    /// [`FAR_MARGIN`] round it, and no roomier or older composite is kept for it; zoomed out to a
    /// quarter, no more pixels than the screen holds, round the middle of what shows.
    #[test]
    fn a_far_views_composite_is_no_larger_than_the_view_and_its_margin() {
        // a picture scaled ten times, reaching over -30000..-10000 by -5000..5000
        let mut big = Raster::new(2000, 1000);
        for (x, y) in [(0, 0), (1999, 999)] {
            if let Some(t) = big.tile_mut(x / TILE, y / TILE) {
                t.px[0..4].copy_from_slice(&[0, 0, 0, 255]);
            }
        }
        let f = frame((1920, 1080), &[(&big, [10.0, 0.0, 0.0, 10.0, -30000.0, -5000.0])]);
        let (tw, th) = (2560u32, 1600u32);
        let page = Area { x: 0, y: 0, width: 1920, height: 1080 };
        let looking_at = |z: f32, (cx, cy): (f32, f32)| -> ViewMap {
            [z, 0.0, 0.0, z, tw as f32 / 2.0 - z * cx, th as f32 / 2.0 - z * cy]
        };
        for (z, at) in [(1.21, (-20000.0, 0.0)), (1.21, (-12345.0, 2222.0)), (2.0, (-29000.0, -4500.0))] {
            let view = looking_at(z, at);
            let (vw, vh) = (f64::from(tw) / f64::from(z), f64::from(th) / f64::from(z));
            let shows = |x: f64, y: f64| {
                let (x0, y0) = (f64::from(at.0) - vw / 2.0, f64::from(at.1) - vh / 2.0);
                (x0 + x * vw, y0 + y * vh)
            };
            let a = composite_area(&f, view, (tw, th), 8192);
            // what shows of the picture is in it: the view's corners, within the picture
            for (u, v) in [(0.02, 0.02), (0.98, 0.02), (0.98, 0.98), (0.02, 0.98)] {
                let (x, y) = shows(u, v);
                let (x, y) = (x.clamp(-30000.0, -10001.0), y.clamp(-5000.0, 4999.0));
                assert!(a.holds(Area { x: x as i32, y: y as i32, width: 1, height: 1 }), "{z} {at:?}: {a:?}");
            }
            let most = (vw + 2.0 * FAR_MARGIN + 2.0) * (vh + 2.0 * FAR_MARGIN + 2.0);
            assert!(a.pixels() as f64 <= most, "{z} {at:?}: {a:?} ({} px against {most:.0})", a.pixels());
            // neither a roomier one nor the last, larger, is kept for it
            let roomy = composite_area(&f, widened(view, (tw, th), AREA_ROOM), (tw, th), 8192);
            assert!(roomy.pixels() > a.pixels());
            assert_eq!(kept_area(None, a, roomy, (1920, 1080)), a);
            assert_eq!(kept_area(Some((roomy, (1920, 1080))), a, roomy, (1920, 1080)), a);
        }
        // zoomed out to a quarter (the view 10240 × 6400): the screen's pixels at most, round the
        // middle
        let a = composite_area(&f, looking_at(0.25, (-20000.0, 0.0)), (tw, th), 8192);
        assert!(a.pixels() <= u64::from(tw) * u64::from(th), "{a:?}");
        assert!(a.holds(Area { x: -20000, y: 0, width: 1, height: 1 }), "{a:?}");
        // back over the page: round the page as before (the far rule not taken)
        let a = composite_area(&f, looking_at(1.21, (960.0, 540.0)), (tw, th), 8192);
        assert!(a.holds(page), "{a:?}");
    }

    /// As a tablet's log had it: a configure refused for the GPU not coming idle is tried again at
    /// once and takes as soon as one works; refused every time it gives up after a few tries, a few
    /// milliseconds in all (the next frame tries again); any other error isn't tried again.
    #[test]
    fn a_configure_refused_while_the_gpu_is_busy_is_tried_again_at_once() {
        let busy = "Validation Error\n\nCaused by:\n  In Surface::configure\n    Failed to wait for GPU to come \
                    idle before reconfiguring the Surface";
        let mut refused = 2;
        let started = std::time::Instant::now();
        let tried = configure_tries(|| {
            (refused > 0).then(|| {
                refused -= 1;
                busy.to_owned()
            })
        });
        assert_eq!(tried, Ok(3));
        let mut calls = 0;
        let given_up = configure_tries(|| {
            calls += 1;
            Some(busy.to_owned())
        });
        let took = started.elapsed();
        assert_eq!(given_up, Err((CONFIGURE_TRIES, busy.to_owned())));
        assert_eq!(calls, CONFIGURE_TRIES);
        println!("refused twice then configured, and refused {calls} times, in {} ms", took.as_millis());
        assert!(took < std::time::Duration::from_millis(200), "{took:?}");
        let mut calls = 0;
        let other = configure_tries(|| {
            calls += 1;
            Some("Requested format Rgba16Float is not in list of supported formats".to_owned())
        });
        assert!(matches!(other, Err((1, _))));
        assert_eq!(calls, 1);
        assert_eq!(configure_tries(|| None), Ok(1));
    }

    #[test]
    fn the_layer_budget_is_a_sixth_of_the_devices_memory_within_its_bounds() {
        let gb = 1u64 << 30;
        assert_eq!(layer_budget_for(None), LAYER_BUDGET);
        assert_eq!(layer_budget_for(Some(12 * gb)), LAYER_BUDGET_MOST);
        assert_eq!(layer_budget_for(Some(6 * gb)), gb);
        assert_eq!(layer_budget_for(Some(2 * gb)), LAYER_BUDGET_LEAST);
    }

    #[test]
    fn the_symbol_frames_budget_is_a_twelfth_of_the_devices_memory_within_its_bounds() {
        let mb = 1u64 << 20;
        assert_eq!(frames_budget_for(None), FRAMES_BUDGET_MOST);
        // a 3.8 GB tablet: 324 MB (a sixteenth gave 243 MB), the frames kept past a render a
        // quarter of it (at most 128 MB); an 11 GB one 932 MB; 16 GB and more the most
        assert_eq!(frames_budget_for(Some(3891 * mb)), 324 * mb + mb / 4);
        assert_eq!(nested_budget_for(Some(3891 * mb)), 81 * mb + mb / 16);
        assert_eq!(frames_budget_for(Some(11185 * mb)), 932 * mb + mb / 12);
        assert_eq!(frames_budget_for(Some(16 << 30)), FRAMES_BUDGET_MOST);
        assert_eq!(frames_budget_for(Some(512 * mb)), FRAMES_BUDGET_LEAST);
    }

    /// A picture holding pixels past its canvas gets a texture reaching past it (its first tile's
    /// column and row negative), and the composite reaches them where its layer shows them.
    #[test]
    fn a_layer_texture_reaches_the_pixels_past_its_canvas() {
        let mut r = Raster::new(1000, 600);
        r.paste_any(-100, -70, 10, 10, &[1, 2, 3, 255].repeat(100));
        assert_eq!(painted_tiles(&r), Some([-2, -2, -1, 0]), "(rows -70 to -60 cross the tile edge at -64)");
        assert_eq!(reach_tiles(&r), [-26, -26, 42, 36]);
        let p = cover_within(painted_tiles(&r), r.grid(), (1000, 600), reach_tiles(&r));
        assert!(p.covers([-2, -2, -1, 0]) && p.origin.0 < 0 && p.origin.1 < 0, "{:?}", (p.origin, p.tiles));
        assert_eq!(p.origin_px(), [p.origin.0 as f32 * 64.0, p.origin.1 as f32 * 64.0]);
        // left where it is, the composite reaches past the page's top left to them
        let f = frame((1000, 600), &[(&r, UNMOVED)]);
        let a = composite_area(&f, FAR, (1000, 1000), 8192);
        assert!(a.x <= -100 && a.y <= -70, "{a:?}");
        // a picture with nothing past its canvas keeps to its grid
        assert_eq!(reach_tiles(&painted(1000, 600, 0, 0)), [0, 0, 16, 10]);
    }

    #[test]
    fn a_layer_texture_covers_the_painted_tiles_and_a_margin_within_the_picture() {
        // 3 × 2 tiles from (6, 3) of a 32 × 32 grid: 4 more each way, cut at the top
        let p = cover(Some([6, 3, 9, 5]), (32, 32), (2048, 2048));
        assert_eq!((p.origin, p.tiles, p.size), ((2, 0), (11, 9), (704, 576)));
        assert_eq!(p.origin_px(), [128.0, 0.0]);
        // 20 tiles across: the margin grows by a quarter of them
        let p = cover(Some([10, 10, 30, 12]), (64, 64), (4096, 4096));
        assert_eq!((p.origin, p.tiles), ((1, 1), (38, 20)));
        // at a picture's edge not a whole number of tiles in: cut to the picture
        let p = cover(Some([0, 0, 2, 2]), (2, 2), (100, 70));
        assert_eq!((p.origin, p.tiles, p.size), ((0, 0), (2, 2), (100, 70)));
        // a whole picture: the picture; none painted: a tile
        assert_eq!(cover(Some([0, 0, 64, 64]), (64, 64), (4096, 4096)).size, (4096, 4096));
        assert_eq!(cover(None, (32, 32), (2048, 2048)).size, (64, 64));
    }

    #[test]
    fn the_composite_keeps_within_its_budget_past_the_page_never_on_it() {
        let ink = Raster::new(4096, 4096);
        let f = frame((4096, 4096), &[(&ink, UNMOVED)]);
        // the composite, its smaller copies and the kept picture: 768 MB / 4 / (4/3 + 1), squared
        let side = composite_side(&f, 16384, true);
        assert_eq!(side, ((COMPOSITE_BUDGET as f64 / 4.0 / (4.0 / 3.0 + 1.0)).sqrt()) as u32);
        assert!(side > 4096 && side < 12288, "{side}");
        // a small page reaches no further than the device allows; a page bigger than the budget is whole
        let small = frame((512, 512), &[(&ink, UNMOVED)]);
        assert_eq!(composite_side(&small, 4096, false), 4096);
        let huge = Frame { canvas: (16384, 16384), ..frame((4096, 4096), &[(&ink, UNMOVED)]) };
        assert_eq!(composite_side(&huge, 16384, true), 16384);
    }

    #[test]
    fn a_lost_device_is_made_again_at_once_then_less_and_less_often() {
        let ms: Vec<u128> = (0..8).map(|n| remake_after(n).as_millis()).collect();
        assert_eq!(ms, [0, 500, 1000, 2000, 4000, 5000, 5000, 5000]);
        assert_eq!(remake_after(u32::MAX).as_millis(), 5000);
    }

    #[test]
    fn the_texture_is_the_page_s_size_or_the_area_s_rounded_up() {
        assert_eq!(texture_size(Area { x: 0, y: 0, width: 1000, height: 600 }, (1000, 600), 8192), (1000, 600));
        assert_eq!(texture_size(Area { x: -10, y: 0, width: 1010, height: 600 }, (1000, 600), 8192), (1024, 768));
        assert_eq!(texture_size(Area { x: -10, y: 0, width: 1010, height: 600 }, (1000, 600), 1010), (1010, 768));
    }
}
