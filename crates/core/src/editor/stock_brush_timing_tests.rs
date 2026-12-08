//! Every stock brush's time to keep up with a pen (an ignored measurement:
//! `cargo test -p tooncraft-core --lib -- --ignored --nocapture stock_brushes_timed`; with
//! `TC_GPU_STAMPS=1` large batches of stamps are laid on the device's GPU, as the apps lay them;
//! `TC_GPU_FROM` sets from how many pixels a batch goes there, `TC_BRUSH_PX` every brush's size).

use std::time::{Duration, Instant};

use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::project::Project;

use crate::editor::{Editor, Tool, Viewport};

/// A zigzag stroke as a tablet's pen sends it: 240 samples a second for two seconds, two to an
/// event (120 events a second), each event followed by the system's guess a sample ahead; 900
/// screen pixels a second over a 1920 × 1080 canvas shown 1:1, pressure between 0.3 and 0.9. The
/// time the whole stroke took (its end included).
fn zigzag(e: &mut Editor) -> Duration {
    let at = |k: u32| {
        let t = f64::from(k) / 240.0;
        // a zigzag 300 pixels tall, 3 legs a second, drifting right
        let leg = (t * 3.0).fract();
        let up = ((t * 3.0) as u32).is_multiple_of(2);
        let y = if up { 700.0 - 300.0 * leg } else { 400.0 + 300.0 * leg };
        (Vec2::new(300.0 + 400.0 * t as f32, y as f32), (0.6 + 0.3 * (t * 7.0).sin()) as f32)
    };
    let start = Instant::now();
    let (p, pr) = at(0);
    e.set_pen_time(0.0);
    e.stroke_begin(p, pr);
    for k in 1..=480u32 {
        e.set_pen_time(f64::from(k) / 240.0);
        let (p, pr) = at(k);
        e.stroke_to(p, pr);
        if k % 2 == 0 {
            let (next, npr) = at(k + 1);
            e.stroke_predict(&[(next, npr)]);
        }
    }
    e.stroke_end();
    start.elapsed()
}

fn editor() -> Editor {
    let mut e = Editor::new(Project::new("t", 1920, 1080, 24));
    e.set_viewport(Viewport { width: 1920.0, height: 1080.0, density: 1.0, insets: [0.0; 4] });
    e.view = tooncraft_engine::view::View::from_affine(Affine::IDENTITY);
    e
}

/// The GPU stamps are laid on while it is held, when `TC_GPU_STAMPS=1` (none: the processor's).
fn gpu_stamps() -> Option<tooncraft_gpu::Gpu> {
    if std::env::var("TC_GPU_STAMPS").as_deref() != Ok("1") {
        crate::effects_gpu::stamps_off();
        return None;
    }
    // (`TC_GPU_FROM`: from how many pixels a batch goes to the GPU)
    let from = std::env::var("TC_GPU_FROM").ok().and_then(|v| v.parse().ok());
    tooncraft_engine::paint::set_gpu_from(from.unwrap_or(tooncraft_engine::paint::GPU_FROM));
    match tooncraft_gpu::Gpu::headless() {
        Ok(gpu) => {
            crate::effects_gpu::stamps_on(&gpu);
            println!("TIMED on the GPU: {}", gpu.adapter.get_info().name);
            Some(gpu)
        }
        Err(e) => {
            println!("TIMED on the processor (no GPU: {e})");
            None
        }
    }
}

#[test]
#[ignore]
fn stock_brushes_timed() {
    let gpu = gpu_stamps();
    let filter = std::env::var("TC_BRUSHES").unwrap_or_default();
    let lib = editor().library().clone();
    let mut rows = Vec::new();
    for (c, col) in lib.collections.iter().enumerate() {
        for (i, b) in col.brushes.iter().enumerate() {
            if !filter.is_empty() && !filter.split(',').any(|f| b.id.contains(f)) {
                continue;
            }
            let mut best = (Duration::MAX, 0.0);
            for _ in 0..2 {
                let mut e = editor();
                e.tap_tool(Tool::Brush);
                e.show_collection(c);
                e.pick_brush(i);
                // (`TC_BRUSH_PX`: every brush at this many pixels instead of its own size)
                if let Some(px) = std::env::var("TC_BRUSH_PX").ok().and_then(|v| v.parse::<f32>().ok()) {
                    e.set_brush_size_px(px);
                }
                let px = e.brush().size_px(e.tool_brush().size);
                let t = zigzag(&mut e);
                if t < best.0 {
                    best = (t, px);
                }
            }
            rows.push((b.id.clone(), best.1, best.0));
        }
    }
    // the eraser
    let mut e = editor();
    e.tap_tool(Tool::Brush);
    let _ = zigzag(&mut e);
    e.tap_tool(Tool::Eraser);
    let px = e.brush().size_px(e.tool_brush().size);
    let t = zigzag(&mut e);
    rows.push(("(eraser) ".to_owned() + &e.tool_brush().brush, px, t));
    for (id, px, t) in &rows {
        println!("TIMED {id:<44} {px:7.1} px {:8.1} ms per second of pen", t.as_secs_f64() * 1000.0 / 2.0);
    }
    crate::effects_gpu::stamps_off();
    drop(gpu);
}

/// Where the time goes for the brushes `TC_BRUSHES` names (ids' parts, comma separated): the
/// stroke's parts timed alone as the editor runs them, over the same zigzag at its size.
#[test]
#[ignore]
fn stock_brush_parts() {
    use tooncraft_engine::brush::stroke::Colours;
    use tooncraft_engine::brush::{Sample, StrokeBuilder};
    use tooncraft_engine::colour::Rgba;
    use tooncraft_engine::paint::{PaintMode, StrokePaint};
    use tooncraft_engine::raster::Raster;
    let filter = std::env::var("TC_BRUSHES").unwrap_or_default();
    let lib = editor().library().clone();
    for (c, col) in lib.collections.iter().enumerate() {
        for (i, b) in col.brushes.iter().enumerate() {
            if filter.is_empty() || !filter.split(',').any(|f| b.id.contains(f)) {
                continue;
            }
            let mut e = editor();
            e.tap_tool(Tool::Brush);
            e.show_collection(c);
            e.pick_brush(i);
            let px = e.brush().size_px(e.tool_brush().size);
            let brush = e.brush().clone();
            let colours = Colours { primary: Rgba::BLACK, secondary: Rgba::WHITE };
            let mut builder = StrokeBuilder::new(&brush, px, colours, 7);
            let mut layer = Raster::new(1920, 1080);
            let mut paint = StrokePaint::new(&layer, Rgba::BLACK, 1.0, &brush, PaintMode::Paint);
            let (mut make, mut lay, mut apply, mut tail, mut dabs_n, mut tail_n) =
                (Duration::ZERO, Duration::ZERO, Duration::ZERO, Duration::ZERO, 0usize, 0usize);
            let mut shown = tooncraft_engine::geom::IRect::EMPTY;
            for k in 0..=480u32 {
                let t = f64::from(k) / 240.0;
                let leg = (t * 3.0).fract();
                let up = ((t * 3.0) as u32).is_multiple_of(2);
                let y = if up { 700.0 - 300.0 * leg } else { 400.0 + 300.0 * leg };
                let s = Sample {
                    time: Some(t),
                    ..Sample::new(300.0 + 400.0 * t as f32, y as f32, (0.6 + 0.3 * (t * 7.0).sin()) as f32)
                };
                let t0 = Instant::now();
                let dabs = builder.add(s);
                make += t0.elapsed();
                dabs_n += dabs.len();
                let t0 = Instant::now();
                let r = paint.add_dabs(&dabs);
                lay += t0.elapsed();
                let t0 = Instant::now();
                paint.apply_changed(&mut layer, r);
                apply += t0.elapsed();
                let t0 = Instant::now();
                if k % 4 == 0 {
                    let ahead = builder.tail();
                    tail_n += ahead.len();
                    shown = paint.show_instead(&ahead, &mut layer, shown);
                }
                tail += t0.elapsed();
            }
            let ms = |d: Duration| d.as_secs_f64() * 1000.0 / 2.0;
            println!(
                "PARTS {:<36} {px:6.1} px, spacing {:.3}, smoothing {:.3}: stamps {dabs_n}, a second of pen: made {:.1} ms, laid {:.1}, worked out {:.1}, reach ahead ({tail_n} stamps) {:.1}",
                b.id,
                brush.spacing,
                brush.smoothing,
                ms(make),
                ms(lay),
                ms(apply),
                ms(tail)
            );
        }
    }
}
