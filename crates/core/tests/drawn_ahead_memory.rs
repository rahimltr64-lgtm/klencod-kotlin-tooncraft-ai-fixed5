//! Symbols drawn ahead on a thread of their own hold no more of the pictures' memory than the
//! canvas drawing them itself: a rig three deep, its symbols past the GPU's budget, stepped
//! through and played (on a GPU; skipped where there is none), drawn ahead and not, the most the
//! pictures' tiles took at once counted for each. On Android the system's allocator ends the app
//! past about 1.3 GB of blocks of a tile's size, whatever memory the device has: tiles held past
//! need are what brought a big rig down there.
//!
//! Its own test binary: the heap is counted by an allocator of its own (off Android, where the
//! app counts it itself), every thread's.

// The counting allocator hands each request to the system's.
#![allow(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tooncraft_core::Session;
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::project::{AnimationLayer, Id, Project};
use tooncraft_engine::projfile::{self, EditState};
use tooncraft_engine::raster::Raster;
use tooncraft_gpu::{Gpu, Renderer, wgpu};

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

const MB: u64 = 1 << 20;
/// A tablet with little memory: the GPU's budget for symbol frames its least (64 MB), the
/// processor's for those drawn on it its least too.
const TOTAL: u64 = 768 * MB;
const FREE: u64 = 400 * MB;
const APP: u64 = 256 * MB;
const SCREEN: (u32, u32) = (1280, 720);
const CANVAS: (u32, u32) = (1280, 720);
/// The clips' canvases, three deep: the scene shows tops, a top holds middles, a middle holds
/// leaves; each runs `FRAMES` frames, every frame another picture or another frame inside.
const TOP: (u32, u32) = (1280, 720);
const MIDDLE: (u32, u32) = (1024, 1024);
const LEAF: (u32, u32) = (512, 512);
const FRAMES: u32 = 8;
const LEAVES: u32 = 6;
const MIDDLES: u32 = 4;
/// The scene's rows of tops, each at another time (another frame): the first fits the GPU's
/// budget, the others go past it.
const TOPS: u32 = 4;

/// A picture `size` with a soft disc on it, placed and coloured by `seed`.
fn painted(size: (u32, u32), seed: u32) -> Raster {
    let (w, h) = size;
    let mut r = Raster::new(w, h);
    let (cx, cy) = (w as f32 * (0.3 + 0.05 * (seed % 7) as f32), h as f32 * (0.35 + 0.04 * (seed % 5) as f32));
    let radius = w.min(h) as f32 * 0.3;
    let colour = [(seed * 47 % 255) as u8, (seed * 91 % 255) as u8, (seed * 13 % 255) as u8];
    let (cols, rows) = r.grid();
    for ty in 0..rows {
        for tx in 0..cols {
            let Some(t) = r.tile_mut(tx, ty) else { continue };
            for (i, px) in t.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = (tx * 64 + i as u32 % 64) as f32;
                let y = (ty * 64 + i as u32 / 64) as f32;
                let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                let a = ((radius - d) / 3.0).clamp(0.0, 1.0);
                let k = (a * 255.0) as u16;
                *px = [colour[0], colour[1], colour[2], 255].map(|c| (u16::from(c) * k / 255) as u8);
            }
        }
    }
    r.drop_clear_tiles();
    r
}

/// A row showing symbol clip `clip` through one drawing over every frame, from its frame `time`,
/// placed at `at` (a share of `holder`) shrunk by `scale`.
fn showing(
    p: &mut Project,
    clip: Id,
    size: (u32, u32),
    time: u32,
    at: (f32, f32),
    scale: f32,
    holder: (u32, u32),
) -> AnimationLayer {
    let mut row = p.new_animation_layer("Shows");
    let mut d = p.new_drawing(1, FRAMES);
    let mut l = p.new_symbol_layer("Use", clip, Vec2::new(size.0 as f32 / 2.0, size.1 as f32 / 2.0));
    l.transform.position = Vec2::new(holder.0 as f32 * at.0, holder.1 as f32 * at.1);
    l.transform.scale = Vec2::new(scale, scale);
    l.transform.rotation = 0.03 * time as f32;
    if let Some(u) = l.symbol.as_mut() {
        u.time = time;
    }
    d.layers = vec![l];
    row.drawings = vec![d];
    row
}

/// The rig: `LEAVES` leaves of a picture a frame, `MIDDLES` middles showing every leaf (each from
/// another frame), a top showing every middle, and the scene showing the top `TOPS` times.
fn rig() -> Project {
    let mut p = Project::new("rig", CANVAS.0, CANVAS.1, 24);
    let mut leaves = Vec::new();
    for k in 0..LEAVES {
        let mut row = p.new_animation_layer("Drawn");
        let mut drawings = Vec::new();
        for f in 1..=FRAMES {
            let mut d = p.new_drawing(f, 1);
            d.layers[0].pixels = painted(LEAF, k * FRAMES + f);
            drawings.push(d);
        }
        row.drawings = drawings;
        leaves.push(p.new_symbol(&format!("Leaf {k}"), LEAF, 24, vec![row]));
    }
    let mut middles = Vec::new();
    for m in 0..MIDDLES {
        let rows: Vec<AnimationLayer> = (0..LEAVES)
            .map(|k| {
                let at = (0.2 + 0.12 * k as f32, 0.25 + 0.1 * ((k + m) % 5) as f32);
                showing(&mut p, leaves[k as usize], LEAF, 1 + (k + m) % FRAMES, at, 0.8, MIDDLE)
            })
            .collect();
        middles.push(p.new_symbol(&format!("Middle {m}"), MIDDLE, 24, rows));
    }
    let rows: Vec<AnimationLayer> = (0..MIDDLES)
        .map(|m| showing(&mut p, middles[m as usize], MIDDLE, 1 + m, (0.2 + 0.2 * m as f32, 0.5), 0.5, TOP))
        .collect();
    let top = p.new_symbol("Top", TOP, 24, rows);
    p.scenes[0].layers = (0..TOPS).map(|t| showing(&mut p, top, TOP, 1 + 2 * t, (0.5, 0.5), 0.9, CANVAS)).collect();
    p
}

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

/// The most bytes of tiles held at once while `run` runs (looked at every millisecond), beyond
/// those held as it began.
fn tiles_peak(run: impl FnOnce()) -> u64 {
    let tiles = || tooncraft_engine::memory::tile_blocks() * tooncraft_engine::raster::TILE_BYTES as u64;
    let before = tiles();
    let peak = Arc::new(AtomicU64::new(before));
    let done = Arc::new(AtomicBool::new(false));
    let watch = {
        let (peak, done) = (Arc::clone(&peak), Arc::clone(&done));
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                peak.fetch_max(tiles(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(1));
            }
        })
    };
    run();
    done.store(true, Ordering::Relaxed);
    let _ = watch.join();
    peak.load(Ordering::Relaxed).max(tiles()).saturating_sub(before)
}

/// The rig opened on the small tablet, drawn ahead or not, each frame stepped to and drawn whole,
/// then played a second: the most its pictures' tiles took at once.
fn stepped_and_played(gpu: &Gpu, bytes: &[u8], ahead: bool) -> u64 {
    tiles_peak(|| {
        let s = Session::new();
        s.set_memory(TOTAL, FREE, APP);
        s.set_symbols_drawn_ahead(ahead);
        let (w, h) = SCREEN;
        s.set_viewport(w as f32, h as f32, 1.0, 0.0, 0.0, 0.0, 0.0);
        s.open_project_file(bytes.to_vec()).unwrap();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screen"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut renderer = Renderer::new(&gpu.device, format);
        renderer.set_layer_budget(tooncraft_gpu::layer_budget_for(Some(TOTAL)));
        renderer.set_nested_budget(tooncraft_gpu::nested_budget_for(Some(TOTAL)));
        let mut draw = || {
            let commands = s.render(&mut renderer, &gpu.device, &gpu.queue, &view, SCREEN);
            gpu.queue.submit([commands]);
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        };
        let mut owed = 0;
        for frame in (1..=FRAMES).chain(1..=FRAMES) {
            s.go_to_frame(frame);
            assert!(wait_for_frame(&s), "frame {frame}");
            draw();
            owed += usize::from(s.symbols_owed());
            // (100 draws at most)
            for _ in 0..100 {
                if s.frame_drawn_whole() {
                    break;
                }
                assert!(wait_for_frame(&s), "frame {frame}");
                draw();
            }
            assert!(s.frame_drawn_whole(), "frame {frame}");
        }
        // (drawn ahead, the frames past the budget were the thread's to draw)
        assert_eq!(owed > 0, ahead, "{owed} frames owed");
        s.go_to_frame(1);
        s.play_pause();
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(1) {
            s.tick();
            draw();
        }
        s.play_pause();
    })
}

/// Drawn ahead, the most the pictures' tiles take at once stays within a tenth (and a frame of
/// the canvas) of what they take with the canvas drawing those symbols itself. (Before, the
/// thread kept every frame it drew inside the frames it drew, and handed them all to the canvas.)
#[test]
fn symbols_drawn_ahead_hold_no_more_than_the_canvas_drawing_them_itself() {
    let gpu = match Gpu::headless() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    let bytes = projfile::write(&rig(), &EditState::default(), 1_700_000_000).unwrap();
    let itself = stepped_and_played(&gpu, &bytes, false);
    let ahead = stepped_and_played(&gpu, &bytes, true);
    let frame = u64::from(CANVAS.0) * u64::from(CANVAS.1) * 4;
    println!(
        "the pictures' tiles at most: the canvas drawing the symbols itself {:.1} MB, drawn ahead {:.1} MB",
        itself as f64 / MB as f64,
        ahead as f64 / MB as f64
    );
    assert!(itself > 0);
    assert!(ahead <= itself + itself / 10 + frame, "{ahead} against {itself}");
}
