//! A large project drawn as the canvas draws it (on a GPU; skipped where there is none): moved,
//! zoomed and turned a step at a draw, and its frames stepped through, each draw timed.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
// The counting allocator (off Android, where the app counts its heap itself) hands each request to
// the system's.
#![allow(unsafe_code)]

use std::time::{Duration, Instant};

/// The heap counted off Android as the app counts it there (see `tooncraft_engine::memory::heap`).
#[cfg(not(target_os = "android"))]
mod counted_heap {
    use std::alloc::{GlobalAlloc, Layout, System};

    struct Counted;

    // SAFETY: each call is the system allocator's own, with the caller's arguments; only a count
    // is kept beside it.
    unsafe impl GlobalAlloc for Counted {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: as the caller promises for `layout`.
            let p = unsafe { System.alloc(layout) };
            if !p.is_null() {
                tooncraft_engine::memory::heap_took(layout.size());
            }
            p
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            // SAFETY: as the caller promises for `layout`.
            let p = unsafe { System.alloc_zeroed(layout) };
            if !p.is_null() {
                tooncraft_engine::memory::heap_took(layout.size());
            }
            p
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            // SAFETY: `ptr` came from this allocator with `layout`, as the caller promises.
            unsafe { System.dealloc(ptr, layout) };
            tooncraft_engine::memory::heap_gave(layout.size());
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            // SAFETY: as the caller promises for `ptr`, `layout` and `new_size`.
            let p = unsafe { System.realloc(ptr, layout, new_size) };
            if !p.is_null() {
                tooncraft_engine::memory::heap_gave(layout.size());
                tooncraft_engine::memory::heap_took(new_size);
            }
            p
        }
    }

    #[global_allocator]
    static COUNTED: Counted = Counted;
}

/// The process's resident memory (bytes), where the system tells it.
fn resident() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
    line.split_whitespace().nth(1)?.parse::<u64>().ok().map(|kb| kb * 1024)
}

/// What the heap holds now (bytes), as counted.
fn heap() -> u64 {
    tooncraft_engine::memory::heap().unwrap_or(0)
}

/// When the test began (the log's times are from it).
fn began() -> Instant {
    static AT: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *AT.get_or_init(Instant::now)
}

use tooncraft_core::Session;
use tooncraft_gpu::{Gpu, Renderer, wgpu};

const MB: u64 = 1 << 20;
/// The tester's tablet: all its memory, what was free, and what the app is meant to take.
const TOTAL: u64 = 3891 * MB;
const FREE: u64 = 1638 * MB;
const APP: u64 = 512 * MB;
/// The screen, in pixels.
const SCREEN: (u32, u32) = (1920, 1200);

/// The log's slow frames (what each took where), printed as they come.
struct SlowFrames;

impl log::Log for SlowFrames {
    fn enabled(&self, m: &log::Metadata<'_>) -> bool {
        m.level() <= log::Level::Warn || (m.target() == "symbols ahead" && std::env::var_os("TC_MEM_LOG").is_some())
    }

    fn log(&self, r: &log::Record<'_>) {
        if self.enabled(r.metadata()) {
            println!("  {:7.2} [{}] {}", began().elapsed().as_secs_f64(), r.target(), r.args());
        }
    }

    fn flush(&self) {}
}

static SLOW: SlowFrames = SlowFrames;

/// Waits (60 s at most) until the current frame's pictures are all there to draw it whole.
fn wait_for_frame(s: &Session) -> bool {
    let started = Instant::now();
    while !s.frame_pictures_ready() {
        if started.elapsed() > Duration::from_secs(60) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

/// FNV-1a over `bytes`, from `h`.
fn fnv(mut h: u64, bytes: &[u8]) -> u64 {
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
    }
    h
}

const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;

/// The times' median and slowest, and their sum, ms.
fn stats(times: &[f64]) -> (f64, f64, f64) {
    let mut sorted = times.to_vec();
    sorted.sort_by(f64::total_cmp);
    let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    (median, sorted.last().copied().unwrap_or(0.0), times.iter().sum())
}

/// The project file `TC_BIG_PROJECT` names (one kept outside the repository: a tester's own work)
/// opened as the tester's tablet would, then drawn as the canvas is: once, then moved, zoomed and
/// turned a step at each draw, then its first 48 frames one at a time (each frame's pictures
/// waited for, then drawn); each draw's time (gathered, made, sent and drawn on the GPU, waited
/// for) printed as the median and the slowest. `TC_BIG_PROJECT=… cargo test -p tooncraft-core
/// --test big_project_frames -- --ignored --nocapture`; `TC_MEM_LOG=1` logs the memory as it goes
/// (the heap, the pictures' tiles and the resident memory four times a second, the thread drawing
/// ahead's after each frame), `TC_DRAWN_AHEAD=0` has the canvas draw the symbols past the GPU's
/// budget itself.
#[test]
#[ignore]
fn the_named_project_draws_in_time() {
    let Ok(path) = std::env::var("TC_BIG_PROJECT") else { return };
    let gpu = match Gpu::headless() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    let _ = began();
    let _ = log::set_logger(&SLOW).map(|()| log::set_max_level(log::LevelFilter::Debug));
    // (`TC_MEM_LOG=1`: the heap, resident memory and unpacked pictures sampled every quarter
    // second, and the thread drawing ahead's memory after each frame it draws)
    let sampling = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(std::env::var_os("TC_MEM_LOG").is_some()));
    let sampler = {
        let sampling = std::sync::Arc::clone(&sampling);
        std::thread::spawn(move || {
            let mb = |b: u64| b >> 20;
            while sampling.load(std::sync::atomic::Ordering::Relaxed) {
                println!(
                    "  {:7.2} [mem] heap {} MB, tiles {} MB, resident {} MB, unpacked {} MB, packed {} MB",
                    began().elapsed().as_secs_f64(),
                    mb(heap()),
                    tooncraft_engine::memory::tile_blocks() >> 6,
                    mb(resident().unwrap_or(0)),
                    mb(tooncraft_engine::unpack::held_bytes()),
                    mb(tooncraft_engine::unpack::packed_bytes())
                );
                std::thread::sleep(Duration::from_millis(250));
            }
        })
    };
    let s = Session::new();
    s.set_memory(TOTAL, FREE, APP);
    // (`TC_DRAWN_AHEAD=0`: symbol layers past the GPU's budget drawn by the canvas itself rather
    // than ahead on a thread, as the session draws them; `=1`: ahead)
    if let Ok(v) = std::env::var("TC_DRAWN_AHEAD") {
        s.set_symbols_drawn_ahead(v != "0");
    }
    let (w, h) = SCREEN;
    s.set_viewport(w as f32, h as f32, 2.0, 100.0, 100.0, 100.0, 120.0);
    let started = Instant::now();
    s.open_project(path).unwrap();
    assert!(wait_for_frame(&s));
    println!("opened in {:.1} s", started.elapsed().as_secs_f64());
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screen"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let mut renderer = within_the_tablets_budgets(Renderer::new(&gpu.device, format));
    // the screen read back, hashed (the rows 256-byte aligned: 1920 × 4 is)
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(w) * u64::from(h) * 4,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let screen_hash = || {
        let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        enc.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        gpu.queue.submit([enc.finish()]);
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let mapped = slice.get_mapped_range().unwrap();
        let hash = fnv(FNV_START, &mapped);
        drop(mapped);
        readback.unmap();
        hash
    };
    let draw = |renderer: &mut Renderer| {
        let started = Instant::now();
        let commands = s.render(renderer, &gpu.device, &gpu.queue, &view, SCREEN);
        gpu.queue.submit([commands]);
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        started.elapsed().as_secs_f64() * 1000.0
    };
    let first = draw(&mut renderer);
    let again = draw(&mut renderer);
    println!("the first draw: {first:.1} ms; the same again: {again:.1} ms");
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let report = |what: &str, times: &[f64]| {
        let (median, slowest, sum) = stats(times);
        println!("{what}: {} draws, median {median:.1} ms, slowest {slowest:.1} ms, {sum:.0} ms in all", times.len());
    };
    let moved: Vec<f64> = (0..60)
        .map(|_| {
            s.move_view(cx, cy, 9.0, 4.0, 1.0, 0.0);
            draw(&mut renderer)
        })
        .collect();
    report("moved 10 pixels a draw", &moved);
    let zoomed: Vec<f64> = (0..60)
        .map(|i| {
            s.move_view(cx, cy, 0.0, 0.0, if i < 30 { 1.03 } else { 1.0 / 1.03 }, 0.0);
            draw(&mut renderer)
        })
        .collect();
    report("zoomed 3 % a draw", &zoomed);
    let turned: Vec<f64> = (0..60)
        .map(|_| {
            s.move_view(cx, cy, 0.0, 0.0, 1.0, 0.02);
            draw(&mut renderer)
        })
        .collect();
    report("turned 1.1° a draw", &turned);
    let mut held = Vec::new();
    let mut hashes = Vec::new();
    let mut memory = Vec::new();
    let mut gpu_bytes = Vec::new();
    let mut whole = Vec::new();
    let frames: Vec<f64> = (2..=49)
        .map(|frame| {
            let stepped = Instant::now();
            s.go_to_frame(frame);
            assert!(wait_for_frame(&s), "frame {frame}");
            let mut took = draw(&mut renderer);
            // (what it owed the thread drawing ahead waited for, then drawn again)
            // (100 draws at most)
            for _ in 0..100 {
                if s.frame_drawn_whole() {
                    break;
                }
                assert!(wait_for_frame(&s), "frame {frame}");
                took = draw(&mut renderer);
            }
            whole.push(stepped.elapsed().as_secs_f64() * 1000.0);
            held.push(s.last_frame_times().held.as_secs_f64() * 1000.0);
            hashes.push(screen_hash());
            let m = s.symbol_frames_memory();
            if sampling.load(std::sync::atomic::Ordering::Relaxed) {
                println!(
                    "  {:7.2} [frame {frame}] {:.0} ms to whole; heap {} MB, tiles {} MB, resident {} MB; the canvas's frames {} {} MB ({} MB once), laid {}",
                    began().elapsed().as_secs_f64(),
                    stepped.elapsed().as_secs_f64() * 1000.0,
                    heap() >> 20,
                    tooncraft_engine::memory::tile_blocks() >> 6,
                    resident().unwrap_or(0) >> 20,
                    m.frames,
                    m.bytes >> 20,
                    m.once >> 20,
                    m.laid
                );
            }
            memory.push(m);
            // (the most each kind took at once since the last frame: the first draw's in the first)
            gpu_bytes.push((
                renderer.texture_bytes(),
                renderer.take_peak_layer_bytes(),
                renderer.take_peak_nested_bytes(),
            ));
            took
        })
        .collect();
    report("frames 2 to 49, one a draw", &frames);
    let each: Vec<String> = frames.iter().map(|t| format!("{t:.0}")).collect();
    println!("  each, ms: {}", each.join(" "));
    report("  from the step to the frame drawn whole", &whole);
    let each: Vec<String> = whole.iter().map(|t| format!("{t:.0}")).collect();
    println!("  each, ms: {}", each.join(" "));
    report("  of which holding the session", &held);
    let all = hashes.iter().fold(FNV_START, |h, x| fnv(h, &x.to_le_bytes()));
    println!("  the screens' hash, frames 2 to 49: {all:016x}");
    let mb = |b: u64| b as f64 / MB as f64;
    let peak = memory.iter().map(|m| m.peak).max().unwrap_or(0);
    let laid = memory.iter().map(|m| m.laid).max().unwrap_or(0);
    let laid_bytes = memory.iter().map(|m| m.laid_bytes).max().unwrap_or(0);
    let layers_gpu = gpu_bytes.iter().map(|b| b.1).max().unwrap_or(0);
    let nested_gpu = gpu_bytes.iter().map(|b| b.2).max().unwrap_or(0);
    let composite_gpu = gpu_bytes.iter().map(|b| b.0.composite).max().unwrap_or(0);
    println!(
        "  symbols laid out for the GPU: {laid} clip frames at most, {:.0} MB of pictures made for them alone; GPU          textures at most: pictures {:.0} MB, symbol frames {:.0} MB, composite {:.0} MB",
        mb(laid_bytes),
        mb(layers_gpu),
        mb(nested_gpu),
        mb(composite_gpu)
    );
    println!(
        "  the tablet's budgets ({:.0} MB): pictures {:.0} MB, symbol frames shown {:.0} MB and kept {:.0} MB; at most          {:.0} MB in all on the GPU",
        mb(TOTAL),
        mb(tooncraft_gpu::layer_budget_for(Some(TOTAL))),
        mb(tooncraft_gpu::frames_budget_for(Some(TOTAL))),
        mb(tooncraft_gpu::nested_budget_for(Some(TOTAL))),
        mb(layers_gpu + nested_gpu + composite_gpu)
    );
    let steady: Vec<f64> = memory.iter().map(|m| mb(m.bytes)).collect();
    let once: Vec<f64> = memory.iter().map(|m| mb(m.once)).collect();
    let (lo, hi) = (steady.iter().copied().fold(f64::MAX, f64::min), steady.iter().copied().fold(0.0, f64::max));
    let (olo, ohi) = (once.iter().copied().fold(f64::MAX, f64::min), once.iter().copied().fold(0.0, f64::max));
    println!(
        "  symbols' frames kept between frames: {lo:.0}–{hi:.0} MB counted ({olo:.0}–{ohi:.0} MB with shared tiles once),          {} frames at most; the most counted while a frame was made: {:.0} MB",
        memory.iter().map(|m| m.frames).max().unwrap_or(0),
        mb(peak)
    );
    // played from frame 1 as the app plays: the playhead ticked every 16 ms on a thread of its own
    // while the canvas draws one frame after another; each draw told whole when it owed no symbol
    // layer's frame to the thread drawing ahead (the onion skin hides while playing, so the
    // screens aren't the steps')
    s.go_to_frame(1);
    assert!(wait_for_frame(&s));
    draw(&mut renderer);
    // (100 draws at most)
    for _ in 0..100 {
        if s.frame_drawn_whole() {
            break;
        }
        assert!(wait_for_frame(&s));
        draw(&mut renderer);
    }
    let playing = std::sync::atomic::AtomicBool::new(true);
    let mut played: Vec<(u32, f64, bool)> = Vec::new();
    let started = Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            s.play_pause();
            while playing.load(std::sync::atomic::Ordering::Relaxed) {
                s.tick();
                std::thread::sleep(Duration::from_millis(16));
            }
            s.play_pause();
        });
        while started.elapsed() < Duration::from_secs(30) {
            let frame = s.timeline().frame;
            if frame > 49 || (frame < 2 && started.elapsed() > Duration::from_secs(1)) {
                break;
            }
            let took = draw(&mut renderer);
            played.push((frame, took, !s.symbols_owed()));
        }
        playing.store(false, std::sync::atomic::Ordering::Relaxed);
    });
    sampling.store(false, std::sync::atomic::Ordering::Relaxed);
    let _ = sampler.join();
    let took: Vec<f64> = played.iter().map(|p| p.1).collect();
    let mut shown: Vec<u32> = played.iter().filter(|p| p.0 >= 2).map(|p| p.0).collect();
    shown.dedup();
    let whole_frames: std::collections::BTreeSet<u32> = played.iter().filter(|p| p.2).map(|p| p.0).collect();
    report("played frames 1 to 49 (ticked every 16 ms)", &took);
    println!(
        "  {:.1} s; frames 2 to 49 shown: {}, {} of them drawn whole at least once; the draws, frame:ms (* whole): {}",
        started.elapsed().as_secs_f64(),
        shown.len(),
        whole_frames.len(),
        played
            .iter()
            .map(|p| format!("{}:{:.0}{}", p.0, p.1, if p.2 { "*" } else { "" }))
            .collect::<Vec<_>>()
            .join(" ")
    );
}

/// The named project's scene drawn on the processor as an export draws it, frame after frame (its
/// symbols' frames kept between frames, as the canvas keeps them), each frame hashed and timed: the
/// same file gives the same hashes while what is drawn doesn't change. `TC_BIG_PROJECT=… cargo
/// test -p tooncraft-core --test big_project_frames -- --ignored --nocapture drawn_alike`.
#[test]
#[ignore]
fn the_named_projects_frames_are_drawn_alike() {
    use tooncraft_engine::effects::render as fx;
    use tooncraft_engine::export::render::{self, Resampling};
    let Ok(path) = std::env::var("TC_BIG_PROJECT") else { return };
    let mut p = tooncraft_engine::projfile::read_path(std::path::Path::new(&path)).unwrap().project;
    let canvas = (p.width, p.height);
    let cap = fx::cap(fx::DEFAULT_QUALITY);
    let mut pictures = p.waiting_pictures();
    let (mut all, mut times) = (FNV_START, Vec::new());
    for frame in 1..=49 {
        let started = Instant::now();
        p.show_symbols(0, None, frame, &mut pictures);
        let px = render::frame(&p.scenes[0], &p.file, frame, canvas, canvas.0, canvas.1, Resampling::Standard, cap);
        times.push(started.elapsed().as_secs_f64() * 1000.0);
        let h = fnv(FNV_START, &px);
        all = fnv(all, &h.to_le_bytes());
        print!("{frame}:{:08x} ", h >> 32);
    }
    println!();
    let (median, slowest, sum) = stats(&times);
    println!(
        "frames 1 to 49 drawn on the processor: median {median:.0} ms, slowest {slowest:.0} ms, {sum:.0} ms in all; hash {all:016x}"
    );
}

/// `r` keeping its textures within the budgets the app gives it on the tablet ([`TOTAL`]), as the
/// session keeps its symbol frames on the GPU within theirs.
fn within_the_tablets_budgets(mut r: Renderer) -> Renderer {
    r.set_layer_budget(tooncraft_gpu::layer_budget_for(Some(TOTAL)));
    r.set_nested_budget(tooncraft_gpu::nested_budget_for(Some(TOTAL)));
    r
}

/// One screen drawn by a session: its renderer, target and a buffer to read it back in.
struct Screen {
    renderer: Renderer,
    target: wgpu::Texture,
    readback: wgpu::Buffer,
}

impl Screen {
    fn new(gpu: &Gpu) -> Screen {
        let (w, h) = SCREEN;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screen"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(w) * u64::from(h) * 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Screen { renderer: within_the_tablets_budgets(Renderer::new(&gpu.device, format)), target, readback }
    }

    /// As [`Screen::draw`], drawn again until it shows everything (a symbol layer's frame owed to
    /// the thread drawing ahead waited for).
    fn draw_whole(&mut self, gpu: &Gpu, s: &Session) -> Vec<u8> {
        let mut out = self.draw(gpu, s);
        // (100 draws at most)
        for _ in 0..100 {
            if s.frame_drawn_whole() {
                break;
            }
            assert!(wait_for_frame(s));
            out = self.draw(gpu, s);
        }
        out
    }

    /// `s`'s canvas drawn, waited for and read back (the rows 256-byte aligned: 1920 × 4 is).
    fn draw(&mut self, gpu: &Gpu, s: &Session) -> Vec<u8> {
        let (w, h) = SCREEN;
        let view = self.target.create_view(&wgpu::TextureViewDescriptor::default());
        let commands = s.render(&mut self.renderer, &gpu.device, &gpu.queue, &view, SCREEN);
        let mut enc = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        enc.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        gpu.queue.submit([commands, enc.finish()]);
        let slice = self.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let out = slice.get_mapped_range().unwrap().to_vec();
        self.readback.unmap();
        out
    }
}

/// The named project opened twice as the tester's tablet would, one session compositing its
/// symbols' frames on the GPU (the canvas's way) and one drawing them on the processor (as before,
/// and as an export draws them), both drawn at its first frame and then at frames 2 to 49 and read
/// back: all but one in ten thousand channels the same, and every one within two levels of the
/// other's (one with lavapipe; two on a few with an NVIDIA GPU, whose sums round some halves the
/// other way, a symbol inside another carrying that into its holder).
/// `TC_BIG_PROJECT=… cargo test -p tooncraft-core --test big_project_frames -- --ignored
/// --nocapture screens_match`.
#[test]
#[ignore]
fn the_named_projects_screens_match_the_processors_drawing() {
    let Ok(path) = std::env::var("TC_BIG_PROJECT") else { return };
    let gpu = match Gpu::headless() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    let open = |on_gpu: bool| {
        let s = Session::new();
        s.set_memory(TOTAL, FREE, APP);
        let (w, h) = SCREEN;
        s.set_viewport(w as f32, h as f32, 2.0, 100.0, 100.0, 100.0, 120.0);
        s.set_gpu_symbols(on_gpu);
        s.open_project(path.clone()).unwrap();
        assert!(wait_for_frame(&s));
        s
    };
    let (on_gpu, on_cpu) = (open(true), open(false));
    let (mut a, mut b) = (Screen::new(&gpu), Screen::new(&gpu));
    let (mut most, mut differ, mut channels, mut worst) = (0u8, 0usize, 0usize, (0u32, 0usize));
    for frame in 1..=49 {
        for s in [&on_gpu, &on_cpu] {
            s.go_to_frame(frame);
            assert!(wait_for_frame(s), "frame {frame}");
        }
        let (x, y) = (a.draw_whole(&gpu, &on_gpu), b.draw_whole(&gpu, &on_cpu));
        let (m, n) =
            x.iter().zip(&y).fold((0u8, 0usize), |(m, n), (p, q)| (m.max(p.abs_diff(*q)), n + usize::from(p != q)));
        if n > worst.1 {
            worst = (frame, n);
        }
        most = most.max(m);
        differ += n;
        channels += x.len();
        print!("{frame}:{m}/{n} ");
    }
    println!();
    println!(
        "frames 1 to 49 on the GPU against the processor: {most} at most; {differ} of {channels} channels differ \
         ({:.4} %), the most in frame {} ({})",
        differ as f64 * 100.0 / channels as f64,
        worst.0,
        worst.1
    );
    assert!(most <= 2, "{most} at most");
    assert!(differ * 10_000 < channels, "{differ} of {channels} differ");
}
