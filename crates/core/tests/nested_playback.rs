//! A project shaped like a tester's main scene drawn as the canvas draws it (on a GPU; skipped
//! where there is none): many rows of symbols two deep, each frame showing other frames of them,
//! the inner clips larger than the canvases they are put in. Its frames stepped through and
//! played, a symbol entered and left, an edit made inside it; each draw timed.
//! `cargo test -p tooncraft-core --test nested_playback -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use tooncraft_core::{LayerAction, Session};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::project::{AnimationLayer, Id, Project};
use tooncraft_engine::projfile::{self, EditState};
use tooncraft_engine::raster::Raster;
use tooncraft_gpu::{Gpu, Renderer, wgpu};

const MB: u64 = 1 << 20;
/// The tester's tablet: all its memory, what was free, and what the app is meant to take.
const TOTAL: u64 = 11185 * MB;
const FREE: u64 = 2928 * MB;
const APP: u64 = 512 * MB;
/// The screen, in pixels.
const SCREEN: (u32, u32) = (1920, 1200);
/// The scene's canvas, its symbol clips' and the pictures' clips'.
const CANVAS: (u32, u32) = (1580, 1152);
const GROUP: (u32, u32) = (1680, 1225);
const PICTURE: (u32, u32) = (2048, 2048);
/// How many frames the scene runs, how many picture clips there are and the rows of the larger
/// group.
const FRAMES: u32 = 48;
const PICTURES: u32 = 8;
const ROWS: u32 = 13;

/// A picture `size` with a few soft discs and a band on it, placed by `seed`.
fn painted(size: (u32, u32), seed: u32) -> Raster {
    let (w, h) = size;
    let mut r = Raster::new(w, h);
    let (sw, sh) = (w as f32, h as f32);
    let k = seed as f32;
    let discs = [
        (0.3 + 0.05 * (k % 3.0), 0.35, 0.2, [0.9, 0.2, 0.4]),
        (0.62, 0.4 + 0.04 * (k % 4.0), 0.24, [0.95, 0.6, 0.75]),
        (0.45, 0.72, 0.16, [0.2, 0.15, 0.25]),
    ];
    let (cols, rows) = r.grid();
    for ty in 0..rows {
        for tx in 0..cols {
            let Some(t) = r.tile_mut(tx, ty) else { continue };
            for (i, px) in t.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let x = (tx * 64 + i as u32 % 64) as f32;
                let y = (ty * 64 + i as u32 / 64) as f32;
                let mut c = [0.0f32; 4];
                if (y - sh * (0.2 + 0.07 * (k % 5.0))).abs() < 6.0 {
                    c = [0.3, 0.1, 0.2, 0.8];
                }
                for &(cx, cy, radius, col) in &discs {
                    let d = ((x - cx * sw).powi(2) + (y - cy * sh).powi(2)).sqrt();
                    let a = ((radius * sw.min(sh) - d) / 2.5).clamp(0.0, 1.0);
                    for ch in 0..3 {
                        c[ch] = col[ch] * a + c[ch] * (1.0 - a);
                    }
                    c[3] = a + c[3] * (1.0 - a);
                }
                *px = [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, (c[3] * 255.0) as u8];
            }
        }
    }
    r.drop_clear_tiles();
    r
}

/// A row of `FRAMES` one-frame drawings, drawing `f` holding a symbol layer showing
/// `pictures[pick(f)]` shrunk by `scale`, moved a little each frame.
fn symbol_row(
    p: &mut Project,
    name: &str,
    pictures: &[Id],
    row: u32,
    scale: f32,
    holder: (u32, u32),
) -> AnimationLayer {
    let mut out = p.new_animation_layer(name);
    let mut drawings = Vec::new();
    for f in 1..=FRAMES {
        let mut d = p.new_drawing(f, 1);
        let clip = pictures[((row + f / 4) % pictures.len() as u32) as usize];
        let mut l = p.new_symbol_layer("IMG", clip, Vec2::new(PICTURE.0 as f32 / 2.0, PICTURE.1 as f32 / 2.0));
        let (hw, hh) = (holder.0 as f32, holder.1 as f32);
        let t = f as f32 / FRAMES as f32;
        l.transform.position = Vec2::new(
            hw * (0.2 + 0.6 * ((row * 37 % 11) as f32 / 10.0)) + 12.0 * (t * TAU).sin(),
            hh * (0.25 + 0.5 * ((row * 53 % 7) as f32 / 6.0)) + 9.0 * (t * TAU).cos(),
        );
        l.transform.scale = Vec2::new(scale, scale);
        l.transform.rotation = 0.05 * (t * TAU + row as f32).sin();
        d.layers = vec![l];
        drawings.push(d);
    }
    out.drawings = drawings;
    out
}

/// The project: `PICTURES` clips of two pictures each, larger than the canvas; a group of `ROWS`
/// rows of them and another of six (each frame showing other pictures, moved), both in the scene
/// over a painted background.
fn tester_shaped() -> Project {
    let mut p = Project::new("nested", CANVAS.0, CANVAS.1, 24);
    let mut pictures = Vec::new();
    for k in 0..PICTURES {
        let mut rows = Vec::new();
        for layer in 0..2 {
            let mut row = p.new_animation_layer(&format!("Layer {}", layer + 1));
            let mut d = p.new_drawing(1, 1);
            d.layers[0].pixels = painted(PICTURE, k * 2 + layer);
            row.drawings = vec![d];
            rows.push(row);
        }
        pictures.push(p.new_symbol(&format!("IMG_{k}"), PICTURE, 24, rows));
    }
    let rows: Vec<AnimationLayer> =
        (0..ROWS).map(|r| symbol_row(&mut p, &format!("Row {r}"), &pictures, r, 0.42, GROUP)).collect();
    let group = p.new_symbol("Group", GROUP, 24, rows);
    let rows: Vec<AnimationLayer> =
        (0..6).map(|r| symbol_row(&mut p, &format!("Part {r}"), &pictures, r + 3, 0.35, GROUP)).collect();
    let second = p.new_symbol("Second", GROUP, 24, rows);
    let mut scene_rows = Vec::new();
    for (name, clip, at, scale) in [("Group", group, (0.5, 0.5), 0.92), ("Second", second, (0.7, 0.55), 0.6)] {
        let mut row = p.new_animation_layer(name);
        let mut d = p.new_drawing(1, FRAMES);
        let mut l = p.new_symbol_layer(name, clip, Vec2::new(GROUP.0 as f32 / 2.0, GROUP.1 as f32 / 2.0));
        l.transform.position = Vec2::new(CANVAS.0 as f32 * at.0, CANVAS.1 as f32 * at.1);
        l.transform.scale = Vec2::new(scale, scale);
        d.layers = vec![l];
        row.drawings = vec![d];
        scene_rows.push(row);
    }
    let mut background = p.new_animation_layer("Background");
    let mut d = p.new_drawing(1, FRAMES);
    d.layers[0].pixels = painted(CANVAS, 99);
    background.drawings = vec![d];
    scene_rows.push(background);
    p.scenes[0].layers = scene_rows;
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

fn report(what: &str, times: &[f64]) {
    let (median, slowest, sum) = stats(times);
    let each: Vec<String> = times.iter().map(|t| format!("{t:.0}")).collect();
    println!("{what}: {} draws, median {median:.1} ms, slowest {slowest:.1} ms, {sum:.0} ms in all", times.len());
    println!("  each, ms: {}", each.join(" "));
}

/// The project opened as the tester's tablet would, then drawn as the canvas is: its frames
/// stepped through (each frame's pictures waited for, then drawn), the same again, played (the
/// playhead ticked every 16 ms on a thread of its own, the canvas drawing frame after frame), its
/// group entered at a frame and stepped through there, an edit made in it, then left; each
/// draw's time printed.
#[test]
#[ignore]
fn a_tester_shaped_project_plays_in_time() {
    let gpu = match Gpu::headless() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    let made = Instant::now();
    let bytes = projfile::write(&tester_shaped(), &EditState::default(), 1_700_000_000).unwrap();
    println!("made in {:.1} s ({} KB)", made.elapsed().as_secs_f64(), bytes.len() >> 10);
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
    s.open_project_file(bytes).unwrap();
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
    let mut renderer = Renderer::new(&gpu.device, format);
    renderer.set_layer_budget(tooncraft_gpu::layer_budget_for(Some(TOTAL)));
    renderer.set_nested_budget(tooncraft_gpu::nested_budget_for(Some(TOTAL)));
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
    // stepped: from the step to the frame drawn whole
    let step = |renderer: &mut Renderer, frame: u32| {
        let started = Instant::now();
        s.go_to_frame(frame);
        assert!(wait_for_frame(&s), "frame {frame}");
        draw(renderer);
        // (what it owed the thread drawing ahead waited for, then drawn again)
        // (100 draws at most)
        for _ in 0..100 {
            if s.frame_drawn_whole() {
                break;
            }
            assert!(wait_for_frame(&s), "frame {frame}");
            draw(renderer);
        }
        started.elapsed().as_secs_f64() * 1000.0
    };
    let first = step(&mut renderer, 1);
    let mut hashes = vec![screen_hash()];
    println!("the first frame drawn whole: {first:.0} ms");
    let mut times = Vec::new();
    for frame in 2..=FRAMES {
        times.push(step(&mut renderer, frame));
        hashes.push(screen_hash());
        let t = s.last_frame_times();
        if t.worked > Duration::from_millis(100) {
            println!(
                "  frame {frame}: {:.0} ms making its pictures, {:.0} ms sending and drawing",
                t.worked.as_secs_f64() * 1000.0,
                t.drawn.as_secs_f64() * 1000.0
            );
        }
    }
    report("frames 2 to 48 stepped, each from the step to it drawn whole", &times);
    let again: Vec<f64> = (2..=FRAMES).map(|f| step(&mut renderer, f)).collect();
    report("the same again", &again);
    let memory = s.symbol_frames_memory();
    println!(
        "  symbols' frames kept: {} ({} MB), laid out: {}; GPU textures now: {:.0} MB",
        memory.frames,
        memory.bytes / MB,
        memory.laid,
        {
            let b = renderer.texture_bytes();
            (b.layers + b.nested + b.composite) as f64 / MB as f64
        }
    );
    // played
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
        let mut last = 1;
        while started.elapsed() < Duration::from_secs(30) {
            let frame = s.timeline().frame;
            if frame < last || (last == FRAMES && !s.is_playing()) {
                break;
            }
            last = frame;
            let took = draw(&mut renderer);
            let whole = hashes.get(frame as usize - 1).is_some_and(|h| *h == screen_hash());
            played.push((frame, took, whole));
        }
        playing.store(false, std::sync::atomic::Ordering::Relaxed);
    });
    let took: Vec<f64> = played.iter().map(|p| p.1).collect();
    let mut shown: Vec<u32> = played.iter().map(|p| p.0).collect();
    shown.dedup();
    let whole: std::collections::BTreeSet<u32> = played.iter().filter(|p| p.2).map(|p| p.0).collect();
    report("played (ticked every 16 ms)", &took);
    println!(
        "  {:.1} s; frames shown: {}, {} of them drawn whole at least once; the draws, frame:ms (* whole): {}",
        started.elapsed().as_secs_f64(),
        shown.len(),
        whole.len(),
        played
            .iter()
            .map(|p| format!("{}:{:.0}{}", p.0, p.1, if p.2 { "*" } else { "" }))
            .collect::<Vec<_>>()
            .join(" ")
    );
    // the group entered at frame 20 (its clips drawn faintly behind it), stepped through there
    s.go_to_frame(20);
    assert!(wait_for_frame(&s));
    draw(&mut renderer);
    s.select_layer(0);
    let entering = Instant::now();
    assert!(s.layer_action(0, LayerAction::EditClip));
    assert!(wait_for_frame(&s));
    draw(&mut renderer);
    // (drawn until it shows everything, the context behind it too)
    // (100 draws at most)
    for _ in 0..100 {
        if s.frame_drawn_whole() {
            break;
        }
        assert!(wait_for_frame(&s));
        draw(&mut renderer);
    }
    println!("entered: drawn in {:.0} ms", entering.elapsed().as_secs_f64() * 1000.0);
    let inside: Vec<f64> = (21..=32).map(|f| step(&mut renderer, f)).collect();
    report("inside it, frames 21 to 32 stepped", &inside);
    // an edit inside it (a layer hidden and shown again: two steps), then left
    let edited = Instant::now();
    s.set_drawing_layer_visible(0, false);
    s.set_drawing_layer_visible(0, true);
    assert!(wait_for_frame(&s));
    let redrawn = draw(&mut renderer);
    println!(
        "an edit inside it: drawn again in {redrawn:.0} ms ({:.0} ms from the edit)",
        edited.elapsed().as_secs_f64() * 1000.0
    );
    let leaving = Instant::now();
    assert!(s.leave_symbol());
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
    let left = leaving.elapsed().as_secs_f64() * 1000.0;
    let again = step(&mut renderer, 20);
    println!("left: frame 20 drawn whole {left:.0} ms after; drawn again {again:.0} ms");
    let back: Vec<f64> = (21..=32).map(|f| step(&mut renderer, f)).collect();
    report("back in the scene, frames 21 to 32 stepped", &back);
}
