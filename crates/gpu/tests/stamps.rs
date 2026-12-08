//! Brush stamps on a real device (skipped where there is no GPU): every kind of stamp the GPU lays
//! comes out within a level of the processor's on the layer (a hard-edged brush's stay on the
//! processor), and how long each stroke takes each way.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use tooncraft_engine::brush::stroke::Colours;
use tooncraft_engine::brush::textures;
use tooncraft_engine::brush::{BlendMode, BrushSettings, Sample, StrokeBuilder};
use tooncraft_engine::colour::Rgba;
use tooncraft_engine::paint::{PaintMode, StampJob, StrokePaint, set_gpu_from, set_stamper};
use tooncraft_engine::raster::Raster;
use tooncraft_gpu::Gpu;
use tooncraft_gpu::stamps::Stamps;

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

/// A zigzag stroke of `brush` at `size` pixels over a 1200 × 800 layer (pressure and tilt
/// changing, the pen's samples 240 a second), painted and worked out sample by sample; the layer
/// and the time it took.
fn stroke(brush: &BrushSettings, size: f32) -> (Raster, Duration) {
    let colours = Colours { primary: Rgba::new(0.1, 0.2, 0.6, 1.0), secondary: Rgba::WHITE };
    let mut builder = StrokeBuilder::new(brush, size, colours, 11);
    let mut layer = Raster::new(1200, 800);
    layer.paste(500, 300, 40, 40, &[200, 30, 30, 255].repeat(1600));
    let mut paint = StrokePaint::new(&layer, colours.primary, 0.9, brush, PaintMode::Paint);
    let started = Instant::now();
    for k in 0..=240u32 {
        let t = f64::from(k) / 240.0;
        let leg = (t * 3.0).fract();
        let up = ((t * 3.0) as u32).is_multiple_of(2);
        let y = if up { 600.0 - 400.0 * leg } else { 200.0 + 400.0 * leg };
        let s = Sample {
            time: Some(t),
            tilt: 0.3 + 0.5 * t as f32,
            orientation: 1.0 + t as f32,
            ..Sample::new(150.0 + 900.0 * t as f32, y as f32, (0.5 + 0.4 * (t * 9.0).sin()) as f32)
        };
        let dabs = builder.add(s);
        let r = paint.add_dabs(&dabs);
        paint.apply_changed(&mut layer, r);
    }
    let r = paint.add_dabs(&builder.finish());
    paint.apply_changed(&mut layer, r);
    (layer, started.elapsed())
}

/// The most two layers differ by in levels of 255, and how many channels differ at all.
fn levels_apart(a: &Raster, b: &Raster) -> (u32, usize) {
    let mut most = 0;
    let mut differ = 0;
    for y in 0..a.height() {
        for x in 0..a.width() {
            for (p, q) in a.pixel(x, y).iter().zip(b.pixel(x, y)) {
                let d = u32::from(p.abs_diff(q));
                most = most.max(d);
                differ += usize::from(d > 0);
            }
        }
    }
    (most, differ)
}

/// The brushes the GPU lays: each kind of shape, grains of each mode, flips, inversion, hard
/// edges, squashed and turned stamps, gradation and bleed.
fn brushes() -> Vec<(&'static str, BrushSettings, f32)> {
    let base = || {
        let mut b = BrushSettings::new_brush();
        b.smoothing = 0.0;
        b.spacing = 0.05;
        b.size_pressure = 0.6;
        b
    };
    let mut out = Vec::new();
    // the exact round and the smooth round drawn at its size (under 32 px) and worked out (above)
    out.push(("hard round", base(), 120.0));
    let mut b = base();
    b.shape = textures::SOFT_ROUND.to_owned();
    out.push(("soft round small", b.clone(), 20.0));
    out.push(("soft round big", b, 300.0));
    // a shape picture with a grain per stamp (multiply), turned with the pen, squashed by tilt
    let mut b = base();
    b.shape = textures::CHALK_SCRUB.to_owned();
    b.grain = textures::SKETCH_PAPER.to_owned();
    b.grain_blend_mode = BlendMode::Multiply;
    b.rotation_behaviour = -1.0;
    b.size_tilt = 0.6;
    b.size_compression = true;
    b.flow = 0.4;
    out.push(("chalk, sketch paper", b.clone(), 260.0));
    // the same past its largest drawn size (the picture itself), a grain fixed to the stamp
    b.grain_movement = 0.0;
    b.grain_blend_mode = BlendMode::Height;
    out.push(("chalk huge, height grain", b.clone(), 1500.0));
    // every grain mode
    for mode in [
        BlendMode::Subtract,
        BlendMode::Darken,
        BlendMode::Overlay,
        BlendMode::ColorDodge,
        BlendMode::ColorBurn,
        BlendMode::LinearBurn,
        BlendMode::HardMix,
        BlendMode::LinearHeight,
    ] {
        let mut b = base();
        b.shape = textures::WASH_BLOB.to_owned();
        b.grain = textures::COLD_PRESS.to_owned();
        b.grain_blend_mode = mode;
        b.grain_inverted = mode == BlendMode::Overlay;
        b.grain_brightness = 0.1;
        b.grain_contrast = 0.3;
        b.grain_scale = 1.4;
        out.push(("wash blob", b, 180.0));
    }
    // flipped and inverted; hard edged (no anti-aliasing) and read hard
    let mut b = base();
    b.shape = textures::BRISTLE_ROWS.to_owned();
    b.shape_flip_x = true;
    b.shape_flip_y = true;
    b.shape_inverted = true;
    out.push(("bristles flipped, inverted", b, 140.0));
    let mut b = base();
    b.shape = textures::DABBED_STICK.to_owned();
    b.anti_aliasing = false;
    b.rotation_jitter = 0.5;
    out.push(("dabbed stick, hard", b, 200.0));
    // gradation and bleed from the pen's lean, a hard round squashed
    let mut b = base();
    b.gradation_tilt = 0.8;
    b.bleed_tilt = 0.5;
    b.size_tilt = 0.8;
    b.size_compression = true;
    out.push(("round with gradation and bleed", b, 160.0));
    out
}

#[test]
fn every_kind_of_stamp_the_gpu_lays_comes_out_within_a_level_of_the_processors() {
    let Some(gpu) = gpu() else { return };
    let stamps = Arc::new(Stamps::new(&gpu).expect("compute shaders"));
    // every batch to the GPU, however small
    set_gpu_from(0);
    let laid = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (s, l) = (stamps.clone(), laid.clone());
    let on = move || {
        let (s, l) = (s.clone(), l.clone());
        set_stamper(Some(Arc::new(move |job: &mut StampJob| {
            s.run(job).unwrap();
            l.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            true
        })));
    };
    for (k, (name, mut brush, size)) in brushes().into_iter().enumerate() {
        // (each its own brush: what a brush's strokes learn of where to lay is kept by its id)
        brush.id = format!("tooncraft.test.stamps.{k}");
        set_stamper(None);
        let (cpu, cpu_time) = stroke(&brush, size);
        on();
        let before = laid.load(std::sync::atomic::Ordering::Relaxed);
        let (gpu_layer, gpu_time) = stroke(&brush, size);
        set_stamper(None);
        let batches = laid.load(std::sync::atomic::Ordering::Relaxed) - before;
        let (most, differ) = levels_apart(&cpu, &gpu_layer);
        println!(
            "STAMPS {name:<34} {size:6.0} px: {batches} batches on the GPU, at most {most} level(s) apart ({differ} channels), processor {:.0} ms, GPU {:.0} ms",
            cpu_time.as_secs_f64() * 1000.0,
            gpu_time.as_secs_f64() * 1000.0
        );
        if brush.anti_aliasing {
            assert!(batches > 0, "{name}: nothing went to the GPU");
            assert!(most <= 1, "{name}: {most} levels apart ({differ} channels)");
        } else {
            // a hard-edged brush stays on the processor
            assert_eq!((batches, most), (0, 0), "{name}");
        }
        assert!(!cpu.is_clear());
    }
}
