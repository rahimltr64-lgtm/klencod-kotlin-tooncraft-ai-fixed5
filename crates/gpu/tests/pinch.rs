//! A pinch over a frame whose layers reach past the page, on a real device (skipped where there
//! is none): each draw timed, and how many made the composite again.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::time::Instant;

use tooncraft_engine::brush::BlendMode;
use tooncraft_engine::layered::Layered;
use tooncraft_engine::raster::{Raster, TILE};
use tooncraft_gpu::{Frame, FrameLayer, Gpu, Renderer, wgpu};

/// A picture `w` × `h` painted all over in a shade of `k`.
fn painted(w: u32, h: u32, k: u8) -> Raster {
    let mut r = Raster::new(w, h);
    let (cols, rows) = r.grid();
    for ty in 0..rows {
        for tx in 0..cols {
            let t = r.tile_mut(tx, ty).unwrap();
            for (i, px) in t.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let v = ((i as u32 + tx * 7 + ty * 13) % 200) as u8;
                *px = [v / 2, k, v / 3, 255];
            }
        }
    }
    let _ = TILE;
    r
}

/// Twelve full layers on a 1920 × 1080 page, the top one scaled to reach half a page past each
/// side, pinched out from four times close to a tenth and back in (3 % a draw) on a 1600 × 1000
/// screen: each draw sent and waited for. `cargo test -p tooncraft-gpu --test pinch -- --nocapture`.
#[test]
fn a_pinch_over_layers_past_the_page_composites_now_and_then() {
    let gpu = match Gpu::headless() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    let (cw, ch) = (1920u32, 1080u32);
    let pictures: Vec<Raster> = (0..12).map(|k| painted(cw, ch, k * 20)).collect();
    let layers = pictures
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let transform = if i == 11 { [2.0, 0.0, 0.0, 2.0, -960.0, -540.0] } else { [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
            Layered::One(FrameLayer {
                nested: None,
                id: i as u64 + 1,
                pixels: p,
                opacity: 0.5,
                tint: None,
                transform,
                nearest: false,
                blend: BlendMode::Normal,
            })
        })
        .collect();
    let frame =
        Frame { canvas: (cw, ch), paper: Some([1.0; 3]), paper_infinite: false, layers, selection: None, revision: 1 };
    let (tw, th) = (1600u32, 1000u32);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screen"),
        size: wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let mut renderer = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let mut zooms = Vec::new();
    let mut z = 4.0f32;
    while z > 0.1 {
        zooms.push(z);
        z /= 1.03;
    }
    let back: Vec<f32> = zooms.iter().rev().copied().collect();
    zooms.extend(back);
    let mut draw = |z: f32| {
        let m = [z, 0.0, 0.0, z, tw as f32 / 2.0 - cw as f32 / 2.0 * z, th as f32 / 2.0 - ch as f32 / 2.0 * z];
        let started = Instant::now();
        let commands = renderer.render(&gpu.device, &gpu.queue, &frame, &view, (tw, th), m, [0.1, 0.1, 0.1, 1.0]);
        gpu.queue.submit([commands]);
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        (started.elapsed().as_secs_f64() * 1000.0, renderer.turns() > 0)
    };
    let _ = draw(4.0);
    let mut times = Vec::new();
    let mut composites = 0;
    for &z in &zooms {
        let (t, made) = draw(z);
        times.push(t);
        composites += usize::from(made);
    }
    let mut sorted = times.clone();
    sorted.sort_by(f64::total_cmp);
    println!(
        "{} draws: the composite made again {composites} times; median {:.1} ms, slowest {:.1} ms, {:.0} ms in all",
        times.len(),
        sorted[sorted.len() / 2],
        sorted[sorted.len() - 1],
        times.iter().sum::<f64>()
    );
    assert!(composites <= 10, "{composites}");
}
