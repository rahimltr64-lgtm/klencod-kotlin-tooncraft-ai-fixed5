//! GPU memory on a real device (skipped where there is no GPU): layer textures cover their painted
//! tiles, and frames showing more than the budget are laid in turns within it, looking the same.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use tooncraft_engine::brush::BlendMode;
use tooncraft_engine::layered::Layered;
use tooncraft_engine::raster::{Raster, TILE, TILE_BYTES, Tile, next_version};
use tooncraft_gpu::{Frame, FrameLayer, Gpu, LAYER_BUDGET, Renderer, TextureBytes, UNMOVED, wgpu};

fn gpu() -> Option<Gpu> {
    match Gpu::headless() {
        Ok(g) => {
            g.device.on_uncaptured_error(Arc::new(|e| panic!("GPU error: {e}")));
            Some(g)
        }
        Err(e) => {
            eprintln!("skipped: {e}");
            None
        }
    }
}

fn target(gpu: &Gpu, w: u32, h: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test target"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

/// A tile of one premultiplied colour.
fn tile_of(px: [u8; 4]) -> Arc<Tile> {
    Arc::new(Tile { px: px.repeat(TILE_BYTES / 4).into_boxed_slice(), version: next_version() })
}

/// A whole `side`² picture of one see-through colour (every tile the same one: little memory on
/// the processor, a whole texture's worth on the GPU).
fn whole(side: u32, k: u32) -> Raster {
    let mut r = Raster::new(side, side);
    let t = tile_of([(k * 37 % 200) as u8, (k * 11 % 60) as u8, (k * 5 % 90) as u8, 100 + (k % 50) as u8]);
    let (cols, rows) = r.grid();
    for ty in 0..rows {
        for tx in 0..cols {
            r.set_tile(tx, ty, Some(Arc::clone(&t)));
        }
    }
    r
}

fn frame<'a>(side: u32, layers: &'a [Raster], revision: u64) -> Frame<'a> {
    Frame {
        canvas: (side, side),
        paper: Some([1.0, 1.0, 1.0]),
        paper_infinite: false,
        layers: layers
            .iter()
            .enumerate()
            .map(|(i, pixels)| {
                Layered::One(FrameLayer {
                    nested: None,
                    id: i as u64 + 1,
                    pixels,
                    opacity: 0.9,
                    tint: None,
                    transform: UNMOVED,
                    nearest: false,
                    blend: BlendMode::Normal,
                })
            })
            .collect(),
        selection: None,
        revision,
    }
}

/// What a renderer did with a frame: the composite read back, the layer textures' most bytes at
/// once, its textures' bytes after, the turns it was laid in, the writes it sent and how long it
/// took (the GPU waited for).
struct Drawn {
    canvas: Vec<u8>,
    peak: u64,
    bytes: TextureBytes,
    turns: usize,
    writes: usize,
    took: Duration,
}

fn draw(gpu: &Gpu, r: &mut Renderer, side: u32, layers: &[Raster], revision: u64) -> Drawn {
    let out = target(gpu, 256, 256);
    let view = out.create_view(&wgpu::TextureViewDescriptor::default());
    let _ = r.take_peak_layer_bytes();
    let started = Instant::now();
    let fit = 256.0 / side as f32;
    let cmds = r.render(
        &gpu.device,
        &gpu.queue,
        &frame(side, layers, revision),
        &view,
        (256, 256),
        [fit, 0.0, 0.0, fit, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    );
    gpu.queue.submit([cmds]);
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let took = started.elapsed();
    Drawn {
        canvas: r.read_canvas(gpu).unwrap(),
        peak: r.take_peak_layer_bytes(),
        bytes: r.texture_bytes(),
        turns: r.turns(),
        writes: r.writes(),
        took,
    }
}

/// The GPU's own count of the memory it has handed out, where the backend keeps one.
fn allocated(gpu: &Gpu) -> Option<u64> {
    gpu.device.generate_allocator_report().map(|r| r.total_allocated_bytes)
}

const MB: u64 = 1 << 20;

/// 30 whole layers of `side`² shown, drawn by a renderer with no budget and by one with `budget`;
/// then a tile of layer 21 changed twice (a stroke going on).
fn thirty_layers(side: u32, budget: u64) {
    let Some(gpu) = gpu() else { return };
    let mut layers: Vec<Raster> = (0..30).map(|k| whole(side, k)).collect();
    let layer_bytes = u64::from(side) * u64::from(side) * 4;
    let before_any = allocated(&gpu);
    // before: every layer's texture kept, whatever they take
    let mut unbounded = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    unbounded.set_layer_budget(u64::MAX);
    let all = draw(&gpu, &mut unbounded, side, &layers, 1);
    let all_allocated = allocated(&gpu);
    drop(unbounded);
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    // now: within the budget
    let mut bounded = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    bounded.set_layer_budget(budget);
    let within = draw(&gpu, &mut bounded, side, &layers, 1);
    let within_allocated = allocated(&gpu);
    println!(
        "30 whole {side}² layers: layer textures {} MB at most ({} MB kept), composite {} MB, {} turn(s) in {} ms \
         without a budget; {} MB at most ({} MB kept), composite {} MB, {} turns in {} ms within {} MB; the GPU's \
         count: {:?} MB before, {:?} MB without, {:?} MB within",
        all.peak / MB,
        all.bytes.layers / MB,
        all.bytes.composite / MB,
        all.turns,
        all.took.as_millis(),
        within.peak / MB,
        within.bytes.layers / MB,
        within.bytes.composite / MB,
        within.turns,
        within.took.as_millis(),
        budget / MB,
        before_any.map(|b| b / MB),
        all_allocated.map(|b| b / MB),
        within_allocated.map(|b| b / MB),
    );
    assert_eq!(all.peak, 30 * layer_bytes);
    assert_eq!(all.turns, 1);
    assert!(within.peak <= budget, "{} MB", within.peak / MB);
    assert!(within.bytes.layers <= budget);
    assert!(within.turns > 1);
    assert!(within.canvas == all.canvas, "the composites differ");
    // a stroke on layer 21: its first change keeps what is under it as one picture
    let mut unbounded = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    unbounded.set_layer_budget(u64::MAX);
    draw(&gpu, &mut unbounded, side, &layers, 1);
    for (step, shade) in [(2, 10u8), (3, 20)] {
        layers[20].set_tile(1, 1, Some(tile_of([shade, 0, 0, 255])));
        let all = draw(&gpu, &mut unbounded, side, &layers, step);
        let within = draw(&gpu, &mut bounded, side, &layers, step);
        println!(
            "a tile of layer 21 changed ({}): {} write(s) in {} ms without a budget; {} writes in {} turns, {} ms, \
             {} MB of layer textures kept within it",
            if step == 2 { "first" } else { "again" },
            all.writes,
            all.took.as_millis(),
            within.writes,
            within.turns,
            within.took.as_millis(),
            within.bytes.layers / MB
        );
        assert!(within.canvas == all.canvas, "the composites differ after change {step}");
        assert_eq!(all.writes, 1);
        assert!(within.peak <= budget);
        if step == 3 {
            // only layer 21 and those over it drawn again; those over it that weren't kept (half
            // the budget) sent again whole
            let kept = budget / 2 / layer_bytes;
            let resent = 10u64.saturating_sub(kept);
            let rows = u64::from(side.div_ceil(TILE));
            assert_eq!(within.writes as u64, 1 + resent * rows);
        }
    }
}

/// 30 whole 1024² layers (120 MB of textures) against a 32 MB budget: the same proportion as 30
/// whole 4096² layers (1.9 GB) against the least budget, 512 MB.
#[test]
fn thirty_shown_layers_are_laid_within_the_budget_and_look_the_same() {
    thirty_layers(1024, 32 * MB);
}

/// The same at 4096² (1.9 GB of textures without a budget) against [`LAYER_BUDGET`], the
/// desktop's: run by hand, it takes 2 GB of GPU memory.
#[test]
#[ignore]
fn thirty_shown_4096_layers_are_laid_within_the_budget() {
    thirty_layers(4096, LAYER_BUDGET);
}

/// A picture painted in a corner takes a texture round what is painted, not its whole size; a
/// cleared one lets its texture go down to a tile.
/// Cleared and painted again (Clear, then a stroke) between two frames: the layer's texture shows
/// the new paint alone, as a renderer that never saw the old paint draws it.
#[test]
fn a_layer_cleared_and_painted_again_shows_only_the_new_paint() {
    let Some(gpu) = gpu() else { return };
    let side = 1024;
    let px = |d: &Drawn, x: u32, y: u32| {
        let i = ((y * side + x) * 4) as usize;
        <[u8; 4]>::try_from(&d.canvas[i..i + 4]).unwrap()
    };
    let white = [255, 255, 255, 255];
    let mut ink = Raster::new(side, side);
    let red = tile_of([200, 0, 0, 255]);
    for ty in 2..6 {
        for tx in 2..6 {
            ink.set_tile(tx, ty, Some(Arc::clone(&red)));
        }
    }
    let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let layers = [ink];
    let before = draw(&gpu, &mut r, side, &layers, 1);
    assert_ne!(px(&before, 2 * TILE + 3, 2 * TILE + 3), white);
    // Clear (a new picture of the same size), then a stroke over a row of the old paint and past it
    let [mut ink] = layers;
    ink.clear();
    let blue = tile_of([0, 0, 200, 255]);
    for tx in 4..9 {
        ink.set_tile(tx, 4, Some(Arc::clone(&blue)));
    }
    let layers = [ink];
    let after = draw(&gpu, &mut r, side, &layers, 2);
    let fresh = draw(&gpu, &mut Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm), side, &layers, 1);
    assert_eq!(px(&after, 2 * TILE + 3, 2 * TILE + 3), white, "the old paint back");
    assert_eq!(px(&after, 5 * TILE + 3, 5 * TILE + 3), white, "the old paint back");
    assert_ne!(px(&after, 4 * TILE + 3, 4 * TILE + 3), white);
    assert_ne!(px(&after, 8 * TILE + 3, 4 * TILE + 3), white);
    assert!(after.canvas == fresh.canvas, "as a renderer that never saw the old paint draws it");
}

#[test]
fn a_layer_texture_covers_its_painted_tiles() {
    let Some(gpu) = gpu() else { return };
    let side = 2048;
    let mut ink = Raster::new(side, side);
    let red = tile_of([200, 0, 0, 255]);
    for ty in 3..5 {
        for tx in 6..9 {
            ink.set_tile(tx, ty, Some(Arc::clone(&red)));
        }
    }
    let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let layers = [ink];
    let drawn = draw(&gpu, &mut r, side, &layers, 1);
    // 3 × 2 tiles painted from (6, 3), with the margin (4, and a quarter of 3: none) 11 × 9 tiles
    assert_eq!(drawn.bytes.layers, u64::from(11 * TILE) * u64::from(9 * TILE) * 4);
    let px = |d: &Drawn, x: u32, y: u32| {
        let i = ((y * side + x) * 4) as usize;
        <[u8; 4]>::try_from(&d.canvas[i..i + 4]).unwrap()
    };
    // red where painted (laid at 0.9 over white), white around
    assert_eq!(px(&drawn, 6 * TILE + 3, 3 * TILE + 3), px(&drawn, 9 * TILE - 1, 5 * TILE - 1));
    assert_ne!(px(&drawn, 6 * TILE + 3, 3 * TILE + 3), [255, 255, 255, 255]);
    assert_eq!(px(&drawn, 6 * TILE - 1, 3 * TILE + 3), [255, 255, 255, 255]);
    assert_eq!(px(&drawn, 100, 1500), [255, 255, 255, 255]);
    // painted further off: a new texture round both
    let [mut ink] = layers;
    ink.set_tile(20, 12, Some(Arc::clone(&red)));
    let layers = [ink];
    let drawn = draw(&gpu, &mut r, side, &layers, 2);
    assert_eq!(drawn.bytes.layers, u64::from(28 * TILE) * u64::from(20 * TILE) * 4);
    assert_ne!(px(&drawn, 20 * TILE + 1, 12 * TILE + 1), [255, 255, 255, 255]);
    assert_ne!(px(&drawn, 6 * TILE + 3, 3 * TILE + 3), [255, 255, 255, 255]);
    // cleared: one tile
    let layers = [Raster::new(side, side)];
    let drawn = draw(&gpu, &mut r, side, &layers, 3);
    assert_eq!(drawn.bytes.layers, u64::from(TILE * TILE) * 4);
    assert_eq!(px(&drawn, 20 * TILE + 1, 12 * TILE + 1), [255, 255, 255, 255]);
}
