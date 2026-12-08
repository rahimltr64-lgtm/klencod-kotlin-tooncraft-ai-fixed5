//! Symbol layers' frames composited on the GPU (skipped where there is none) against the same
//! frames drawn on the processor: each read back pixel by pixel, within a level.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::Arc;

use tooncraft_engine::blending::Blend;
use tooncraft_engine::brush::BlendMode;
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::layered::Layered;
use tooncraft_engine::project::{DrawingLayer, Id, Project};
use tooncraft_engine::raster::{Raster, TILE};
use tooncraft_engine::symbol::SymbolPictures;
use tooncraft_engine::transform::Transform;
use tooncraft_gpu::{Frame, FrameLayer, Gpu, Renderer, wgpu};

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

/// A picture `w` × `h` of soft round blobs in a few colours, some half clear, and a gradient band:
/// what placing between pixels and laying over makes many different sums of.
fn painted(w: u32, h: u32, seed: u32) -> Raster {
    let mut r = Raster::new(w, h);
    let mut s = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    let mut next = move || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        s >> 8
    };
    let blobs: Vec<(f32, f32, f32, [f32; 4])> = (0..6)
        .map(|_| {
            let (x, y) = ((next() % w) as f32, (next() % h) as f32);
            let radius = (next() % (w.min(h) / 3).max(4) + 6) as f32;
            let a = 0.35 + (next() % 65) as f32 / 100.0;
            let c = [(next() % 256) as f32 / 255.0, (next() % 256) as f32 / 255.0, (next() % 256) as f32 / 255.0, a];
            (x, y, radius, c)
        })
        .collect();
    let (cols, rows) = r.grid();
    for ty in 0..rows {
        for tx in 0..cols {
            let mut px = vec![0u8; (TILE * TILE * 4) as usize];
            let mut any = false;
            for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = (tx * TILE + i as u32 % TILE, ty * TILE + i as u32 / TILE);
                if x >= w || y >= h {
                    continue;
                }
                let mut c = [0.0f32; 4];
                // a gradient band across the middle
                if (y as f32 - h as f32 / 2.0).abs() < 6.0 {
                    let v = x as f32 / w as f32;
                    c = [v * 0.8, 0.2 * v, (1.0 - v) * 0.8, 0.8];
                }
                for &(bx, by, radius, col) in &blobs {
                    let d = ((x as f32 - bx).powi(2) + (y as f32 - by).powi(2)).sqrt();
                    let k = ((radius - d) / 3.0).clamp(0.0, 1.0) * col[3];
                    if k > 0.0 {
                        for ch in 0..3 {
                            c[ch] = col[ch] * k + c[ch] * (1.0 - k);
                        }
                        c[3] = k + c[3] * (1.0 - k);
                    }
                }
                if c[3] > 0.0 {
                    any = true;
                    for ch in 0..4 {
                        p[ch] = (c[ch] * 255.0).round() as u8;
                    }
                }
            }
            if any {
                r.tile_mut(tx, ty).unwrap().px.copy_from_slice(&px);
            }
        }
    }
    r.drop_clear_tiles();
    r
}

/// A drawing layer holding `pixels`, placed by `transform`.
fn layer(p: &mut Project, pixels: Raster, transform: Transform) -> DrawingLayer {
    let mut l = p.new_drawing_layer("L");
    l.pixels = pixels;
    l.transform = transform;
    l
}

/// Turned `rotation`, scaled `scale` about `pivot`, which lands on `at`.
fn moved(pivot: (f32, f32), at: (f32, f32), rotation: f32, scale: (f32, f32)) -> Transform {
    Transform {
        position: Vec2::new(at.0, at.1),
        rotation,
        scale: Vec2::new(scale.0, scale.1),
        pivot: Some(Vec2::new(pivot.0, pivot.1)),
        auto_pivot: false,
    }
}

/// A symbol clip of `size` with one row whose only drawing (frames 1 to 2) holds `layers` (top
/// first).
fn symbol(p: &mut Project, name: &str, size: (u32, u32), layers: Vec<DrawingLayer>) -> Id {
    let mut row = p.new_animation_layer(name);
    let mut d = p.new_drawing(1, 2);
    d.layers = layers;
    d.settle_groups();
    row.drawings = vec![d];
    p.new_symbol(name, size, 24, vec![row])
}

/// The scene's canvas composited at frame 1 (as the canvas does: its symbol layers laid out for
/// the GPU with `gpu`, else showing their pictures drawn on the processor), read back.
fn composite(gpu: &Gpu, p: &Project, on_gpu: bool) -> Vec<u8> {
    composite_within(gpu, p, on_gpu, None).0
}

/// As [`composite`], the renderer keeping its layer textures and its symbol frames' composites
/// within `budgets` if given; with the most each took at once.
fn composite_within(gpu: &Gpu, p: &Project, on_gpu: bool, budgets: Option<(u64, u64)>) -> (Vec<u8>, u64, u64) {
    let mut p = p.clone();
    let mut pictures = SymbolPictures::of(&p.file).with_gpu(on_gpu);
    p.show_symbols(0, None, 1, &mut pictures);
    let clip = &p.scenes[0];
    let d = &clip.layers[0].drawings[0];
    let layers: Vec<Layered<FrameLayer<'_>>> = tooncraft_engine::layered::drawing_items(d, 0, |l| {
        let m = l.matrix_at(0, clip.fps, true);
        let nested = l.symbol.as_ref().and_then(|u| u.nested.as_ref()).filter(|_| on_gpu);
        assert_eq!(nested.is_some(), on_gpu && l.symbol.is_some());
        vec![Layered::One(FrameLayer {
            id: l.id,
            pixels: &l.pixels,
            opacity: l.opacity,
            tint: None,
            transform: [m.a, m.b, m.c, m.d, m.e, m.f],
            nearest: false,
            blend: l.blend.mode(),
            nested,
        })]
    });
    let frame =
        Frame { canvas: (p.width, p.height), paper: None, paper_infinite: false, layers, selection: None, revision: 1 };
    let (w, h) = (p.width, p.height);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test target"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let mut r = Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm);
    if let Some((layers, frames)) = budgets {
        r.set_layer_budget(layers);
        r.set_nested_budget(frames);
    }
    let commands = r.render(&gpu.device, &gpu.queue, &frame, &view, (w, h), [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], [0.0; 4]);
    gpu.queue.submit([commands]);
    let (layers, frames) = (r.take_peak_layer_bytes(), r.take_peak_nested_bytes());
    (r.read_canvas(gpu).unwrap(), layers, frames)
}

/// The largest difference of any channel between `a` and `b`, and how many channels differ.
fn differences(a: &[u8], b: &[u8]) -> (u8, usize) {
    a.iter().zip(b).fold((0, 0), |(most, n), (x, y)| (most.max(x.abs_diff(*y)), n + usize::from(x != y)))
}

/// A rig (each clip's pictures its canvas's size, as files have them): a scene holding a symbol
/// turned, scaled and moved by parts of a pixel, its clip larger
/// than the scene's canvas (shown past it), holding another symbol (turned and scaled again, at half
/// strength, in Multiply) beside pictures in Screen and a group at 70 % whose second layer is
/// clipped to its first (and an inverted mask), the innermost holding pictures turned and scaled
/// up past twice their size; and the inner symbol again in the scene, moved by whole pixels. On
/// the GPU each pixel is within a level of the processor's drawing, and all but one in five hundred
/// the same (where the GPU's sums land a hair the other side of a half: with lavapipe none, an
/// Adreno 0.06 %, an NVIDIA GPU 0.1 %).
#[test]
fn a_rig_composited_on_the_gpu_shows_what_the_processor_draws_within_a_level() {
    let Some(gpu) = gpu() else { return };
    let mut p = Project::new("rig", 320, 220, 24);
    // innermost
    let a = layer(&mut p, painted(220, 170, 1), moved((100.0, 75.0), (110.0, 80.0), 0.37, (1.3, 0.9)));
    let b = layer(&mut p, painted(220, 170, 2), moved((20.0, 20.0), (60.3, 40.7), -0.2, (2.6, 2.2)));
    let inner = symbol(&mut p, "Inner", (220, 170), vec![b, a]);
    // middle: the inner symbol, a picture in Screen, a group at 70 % with a clipped layer, and an
    // inverted mask
    let mut use_inner = p.new_symbol_layer("Inner", inner, Vec2::new(110.0, 85.0));
    use_inner.transform = moved((110.0, 85.0), (180.5, 120.25), 0.61, (0.85, 1.1));
    use_inner.opacity = 0.5;
    use_inner.blend = Blend::Mode(BlendMode::Multiply);
    let mut screen = layer(&mut p, painted(420, 300, 3), moved((150.0, 125.0), (190.0, 140.0), -0.11, (1.0, 1.0)));
    screen.blend = Blend::Mode(BlendMode::Screen);
    let mut group = p.new_layer_group("G");
    group.opacity = 0.7;
    let mut base = layer(&mut p, painted(420, 300, 4), Transform::default());
    base.depth = 1;
    let mut clipped = layer(&mut p, painted(420, 300, 5), moved((0.0, 0.0), (3.6, -2.4), 0.05, (1.02, 1.0)));
    clipped.depth = 1;
    clipped.masking.clipped = true;
    let mut cutter = layer(&mut p, painted(420, 300, 6), Transform::default());
    cutter.masking.hidden = true;
    cutter.masking.inverted = true;
    let mut cut = layer(&mut p, painted(420, 300, 7), moved((0.0, 0.0), (10.0, 5.0), 0.0, (1.0, 1.0)));
    cut.masking.clipped = true;
    let middle = symbol(&mut p, "Middle", (420, 300), vec![use_inner, screen, group, clipped, base, cut, cutter]);
    // the scene
    let mut use_middle = p.new_symbol_layer("Middle", middle, Vec2::new(160.0, 110.0));
    use_middle.transform = moved((160.0, 110.0), (150.4, 118.6), 0.23, (0.8, 0.75));
    let mut again = p.new_symbol_layer("Inner again", inner, Vec2::ZERO);
    again.transform = moved((0.0, 0.0), (40.0, -12.0), 0.0, (1.0, 1.0));
    let mut d = p.new_drawing(1, 1);
    d.layers = vec![again, use_middle];
    p.scenes[0].layers[0].drawings = vec![d];
    let cpu = composite(&gpu, &p, false);
    let started = std::time::Instant::now();
    let on_gpu = composite(&gpu, &p, true);
    let (most, count) = differences(&cpu, &on_gpu);
    println!(
        "rig: {most} at most, {count} of {} channels differ ({:.3} %); on the GPU in {:?}",
        cpu.len(),
        count as f64 * 100.0 / cpu.len() as f64,
        started.elapsed()
    );
    assert!(cpu.iter().any(|v| *v > 0), "something is drawn");
    assert!(most <= 1, "{most} at most");
    assert!(count * 500 < cpu.len(), "{count} differ");
}

/// A symbol inside a symbol eight deep, each turned and scaled a little about another point and
/// moved by part of a pixel, the innermost holding a picture: the differences of one level don't
/// grow as the frames are laid inside one another (within a level, all but one in a thousand the
/// same).
/// A clip larger than the scene's canvas, shrunk to fit there (as the Library puts one in), shows
/// whole on the GPU as on the processor: its gradient band reaches across the shrunk clip, where
/// before it stopped where the scene's canvas ended in the clip's own pixels.
#[test]
fn a_clip_larger_than_the_canvas_shrunk_to_fit_shows_whole_on_the_gpu() {
    let Some(gpu) = gpu() else { return };
    let mut p = Project::new("big", 160, 120, 24);
    let pic = layer(&mut p, painted(320, 320, 5), Transform::default());
    let clip = symbol(&mut p, "Big", (320, 320), vec![pic]);
    let mut l = p.new_symbol_layer("Big", clip, Vec2::new(160.0, 160.0));
    l.transform = moved((160.0, 160.0), (80.0, 60.0), 0.0, (0.375, 0.375));
    let mut d = p.new_drawing(1, 1);
    d.layers = vec![l];
    p.scenes[0].layers[0].drawings = vec![d];
    let cpu = composite(&gpu, &p, false);
    let on_gpu = composite(&gpu, &p, true);
    let (most, count) = differences(&cpu, &on_gpu);
    println!("larger clip: {most} at most, {count} of {} channels differ", cpu.len());
    assert!(most <= 1, "{most} at most");
    assert!(count * 500 < cpu.len(), "{count} differ");
    // the band (the clip's rows 154..166, all across) lands on row 60, from x 20 to 140: past x 80
    // it is the clip's part past the scene's 160 pixels
    let alpha = |px: &[u8], x: usize, y: usize| px[(y * 160 + x) * 4 + 3];
    for x in [30, 70, 100, 130] {
        assert!(alpha(&cpu, x, 60) > 0 && alpha(&on_gpu, x, 60) > 0, "nothing at {x}, 60");
    }
}

#[test]
fn symbols_eight_deep_stay_within_a_level_of_the_processors_drawing() {
    let Some(gpu) = gpu() else { return };
    let mut p = Project::new("deep", 256, 256, 24);
    let pic = layer(&mut p, painted(256, 256, 11), Transform::default());
    let mut clip = symbol(&mut p, "S0", (256, 256), vec![pic]);
    for k in 1..8 {
        let f = k as f32;
        let mut l = p.new_symbol_layer("S", clip, Vec2::new(128.0, 128.0));
        l.transform = moved((128.0, 128.0), (128.0 + 0.37 * f, 127.0 - 0.21 * f), 0.07 * f, (1.0 + 0.01 * f, 0.99));
        let mut under = layer(&mut p, painted(256, 256, 20 + k), moved((0.0, 0.0), (0.5, 0.25), 0.0, (1.0, 1.0)));
        under.opacity = 0.3;
        clip = symbol(&mut p, "S", (256, 256), vec![l, under]);
    }
    let mut top = p.new_symbol_layer("Top", clip, Vec2::new(128.0, 128.0));
    top.transform = moved((128.0, 128.0), (128.3, 128.6), 0.1, (0.9, 0.9));
    let mut d = p.new_drawing(1, 1);
    d.layers = vec![top];
    p.scenes[0].layers[0].drawings = vec![d];
    let cpu = composite(&gpu, &p, false);
    let on_gpu = composite(&gpu, &p, true);
    let (most, count) = differences(&cpu, &on_gpu);
    println!(
        "eight deep: {most} at most, {count} of {} channels differ ({:.3} %)",
        cpu.len(),
        count as f64 * 100.0 / cpu.len() as f64
    );
    assert!(cpu.iter().any(|v| *v > 0), "something is drawn");
    assert!(most <= 1, "{most} at most");
    assert!(count * 1000 < cpu.len(), "{count} differ");
}

/// Twelve symbols in the scene, each holding three of its own, each of those a turned picture of
/// its own: laid with budgets far under what they all take, the passes let go of the pictures and
/// frames already laid as they go (at most what one symbol's frames and pictures take past the
/// budgets at once, under half what they take kept whole) and the canvas is the same.
#[test]
fn symbol_frames_keep_within_their_budgets_and_show_the_same() {
    let Some(gpu) = gpu() else { return };
    let mut p = Project::new("many", 512, 512, 24);
    let mut outers = Vec::new();
    for k in 0..12u32 {
        let mut inners = Vec::new();
        for j in 0..3u32 {
            let seed = 100 + k * 3 + j;
            let pic = layer(
                &mut p,
                painted(256, 256, seed),
                moved((128.0, 128.0), (128.5, 128.25), 0.1 * j as f32 + 0.05, (0.9, 0.9)),
            );
            let inner = symbol(&mut p, &format!("In {k} {j}"), (256, 256), vec![pic]);
            let mut use_inner = p.new_symbol_layer("In", inner, Vec2::new(128.0, 128.0));
            use_inner.transform = moved((128.0, 128.0), (100.0 + 30.0 * j as f32, 128.0), -0.07, (0.7, 0.7));
            inners.push(use_inner);
        }
        let outer = symbol(&mut p, &format!("Out {k}"), (256, 256), inners);
        let mut use_outer = p.new_symbol_layer("Out", outer, Vec2::new(128.0, 128.0));
        let (x, y) = (60.0 + 40.0 * (k % 4) as f32, 80.0 + 60.0 * (k / 4) as f32);
        use_outer.transform = moved((128.0, 128.0), (x + 0.3, y + 0.6), 0.02 * k as f32, (1.1, 1.1));
        use_outer.opacity = 0.8;
        outers.push(use_outer);
    }
    let mut d = p.new_drawing(1, 1);
    d.layers = outers;
    p.scenes[0].layers[0].drawings = vec![d];
    let cpu = composite(&gpu, &p, false);
    let (whole, layers_whole, frames_whole) = composite_within(&gpu, &p, true, None);
    let (layers_budget, frames_budget) = (1 << 20, 1 << 20);
    let (within, layers_most, frames_most) = composite_within(&gpu, &p, true, Some((layers_budget, frames_budget)));
    let (most, count) = differences(&cpu, &within);
    println!(
        "kept whole: pictures {layers_whole} B, frames {frames_whole} B; within 1 MB budgets: pictures {layers_most} B,          frames {frames_most} B; against the processor {most} at most, {count} of {} channels differ",
        cpu.len()
    );
    assert!(cpu.iter().any(|v| *v > 0), "something is drawn");
    assert_eq!(within, whole, "the budgets change nothing shown");
    assert!(most <= 1 && count * 1000 < cpu.len(), "{most} at most, {count} differ");
    assert!(frames_most * 2 < frames_whole, "frames: {frames_most} of {frames_whole}");
    assert!(layers_most * 2 < layers_whole, "pictures: {layers_most} of {layers_whole}");
}
