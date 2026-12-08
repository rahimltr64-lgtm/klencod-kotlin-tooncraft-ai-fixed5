//! Readbacks on a real device (skipped where there is no GPU): in bands within the buffer a
//! readback may take, each waited for in slices; an error, never a panic, on a lost device.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use tooncraft_engine::brush::BlendMode;
use tooncraft_engine::layered::Layered;
use tooncraft_engine::raster::{Raster, TILE};
use tooncraft_gpu::{
    Frame, FrameLayer, Gpu, Renderer, UNMOVED, WAIT_LONGEST, read_texture_in_bands, read_texture_rect, wgpu,
};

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

/// A readback in bands: the same pixels as one read, in as many bands as the rows need; a band
/// smaller than a row is refused, not a panic; and on a lost device, an error at once.
#[test]
fn a_readback_goes_in_bands_within_the_buffer_it_may_take() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = (300u32, 200u32);
    let mut ink = Raster::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let t = ink.tile_mut(x / TILE, y / TILE).unwrap();
            let at = (((y % TILE) * TILE + x % TILE) * 4) as usize;
            t.px[at..at + 4].copy_from_slice(&[(x % 251) as u8, (y % 241) as u8, 7, 255]);
        }
    }
    let frame = Frame {
        canvas: (w, h),
        paper: None,
        paper_infinite: false,
        layers: vec![Layered::One(FrameLayer {
            nested: None,
            id: 1,
            pixels: &ink,
            opacity: 1.0,
            tint: None,
            transform: UNMOVED,
            nearest: false,
            blend: BlendMode::Normal,
        })],
        selection: None,
        revision: 1,
    };
    let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    let out = target(&gpu, w, h);
    let view = out.create_view(&wgpu::TextureViewDescriptor::default());
    gpu.queue.submit([r.render(&gpu.device, &gpu.queue, &frame, &view, (w, h), UNMOVED, [0.0, 0.0, 0.0, 1.0])]);
    let whole = read_texture_rect(&gpu, &out, (0, 0), (w, h)).unwrap();
    assert_eq!(&whole[((150 * w + 250) * 4) as usize..][..4], &[250, 150, 7, 255]);
    // a row is 300 pixels, 1280 bytes with its padding: bands of 7 rows
    let (banded, bands) = read_texture_in_bands(&gpu, &out, (0, 0), (w, h), 1280 * 7).unwrap();
    println!("{w}×{h} read in {bands} bands of 7 rows");
    assert_eq!(bands, h.div_ceil(7));
    assert!(banded == whole);
    // from a corner, the same pixels as the whole read's
    let (corner, _) = read_texture_in_bands(&gpu, &out, (100, 50), (20, 30), 256 * 4).unwrap();
    assert_eq!(&corner[..4], &whole[((50 * w + 100) * 4) as usize..][..4]);
    assert!(read_texture_in_bands(&gpu, &out, (0, 0), (w, h), 1000).is_err());
    // on a lost device (its errors logged, not panics): an error, without waiting it out
    let Ok(other) = Gpu::headless() else { return };
    let out = target(&other, w, h);
    other.device.destroy();
    let _ = other.device.poll(wgpu::PollType::Poll);
    let started = Instant::now();
    let lost = read_texture_rect(&other, &out, (0, 0), (w, h));
    println!("a readback on a lost device: {lost:?} in {} ms", started.elapsed().as_millis());
    assert!(lost.is_err());
    assert!(started.elapsed() < WAIT_LONGEST + Duration::from_secs(1));
}
