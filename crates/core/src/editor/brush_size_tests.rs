//! A big brush keeps up with the pen: the time each pen event takes painting, by brush size.

use std::time::{Duration, Instant};

use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::project::Project;
use tooncraft_engine::raster::Raster;

use crate::editor::{Editor, Tool, Viewport};

/// A stroke across a 1920 × 1080 canvas shown 1:1 with brush `tool` at `px` pixels: 120 pen
/// events a second, 10 pixels apart (1,200 pixels a second, a brisk stroke); the time each event
/// took (the stroke's end last) and the layer's picture after.
fn stroke_with(tool: Tool, px: f32) -> (Vec<Duration>, Raster, f32) {
    let mut e = Editor::new(Project::new("t", 1920, 1080, 24));
    e.set_viewport(Viewport { width: 1920.0, height: 1080.0, density: 1.0, insets: [0.0; 4] });
    e.view = tooncraft_engine::view::View::from_affine(Affine::IDENTITY);
    e.tap_tool(tool);
    e.set_brush_size_px(px);
    let size = e.brush().size_px(e.tool_brush().size);
    let mut times = Vec::new();
    for k in 0..=120u32 {
        e.set_pen_time(f64::from(k) / 120.0);
        let at = Vec2::new(200.0 + 10.0 * k as f32, 300.0 + 3.0 * k as f32);
        let t = Instant::now();
        if k == 0 {
            assert!(e.stroke_begin(at, 1.0));
        } else {
            e.stroke_to(at, 1.0);
        }
        times.push(t.elapsed());
    }
    let t = Instant::now();
    e.stroke_end();
    times.push(t.elapsed());
    let pixels = e.current_drawing().unwrap().layers[0].pixels.clone();
    (times, pixels, size)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// The numbers by size (`cargo test -p tooncraft-core --lib -- --ignored --nocapture
/// brush_sizes_measured`).
#[test]
#[ignore]
fn brush_sizes_measured() {
    for tool in [Tool::Brush, Tool::Eraser] {
        for px in [50.0, 200.0, 500.0, 5000.0] {
            let (times, _, size) = stroke_with(tool, px);
            let mut sorted = times.clone();
            sorted.sort();
            let total: Duration = times.iter().sum();
            println!(
                "{tool:?} {size:.0} px: an event median {:.2} ms, slowest {:.2} ms, the stroke's end {:.2} ms, \
                 {:.0} ms in all for 1 s of pen",
                ms(sorted[sorted.len() / 2]),
                ms(sorted[sorted.len() - 1]),
                ms(times[times.len() - 1]),
                ms(total)
            );
        }
    }
}

/// Where a pen event's time goes at `px` pixels with the editor's own brush, the stroke's parts
/// timed alone as the editor runs them (`cargo test -p tooncraft-core --lib -- --ignored
/// --nocapture brush_parts_measured`).
#[test]
#[ignore]
fn brush_parts_measured() {
    use tooncraft_engine::brush::stroke::Colours;
    use tooncraft_engine::brush::{Sample, StrokeBuilder};
    use tooncraft_engine::colour::Rgba;
    use tooncraft_engine::paint::{PaintMode, StrokePaint};
    let e = Editor::new(Project::new("t", 1920, 1080, 24));
    let brush = e.brush().clone();
    println!(
        "the brush: spacing {}, smoothing {}, size {}..{}",
        brush.spacing, brush.smoothing, brush.min_size, brush.max_size
    );
    for px in [50.0f32, 200.0, 500.0] {
        let colours = Colours { primary: Rgba::BLACK, secondary: Rgba::WHITE };
        let mut builder = StrokeBuilder::new(&brush, px, colours, 7);
        let mut layer = Raster::new(1920, 1080);
        let mut paint = StrokePaint::new(&layer, Rgba::BLACK, 1.0, &brush, PaintMode::Paint);
        let (mut make, mut lay, mut apply, mut tail, mut dabs_n, mut tail_n) =
            (Duration::ZERO, Duration::ZERO, Duration::ZERO, Duration::ZERO, 0usize, 0usize);
        let mut shown = tooncraft_engine::geom::IRect::EMPTY;
        for k in 0..=120u32 {
            let t = Instant::now();
            let dabs = builder.add(Sample {
                time: Some(f64::from(k) / 120.0),
                ..Sample::new(200.0 + 10.0 * k as f32, 300.0 + 3.0 * k as f32, 1.0)
            });
            make += t.elapsed();
            dabs_n += dabs.len();
            let t = Instant::now();
            let r = paint.add_dabs(&dabs);
            lay += t.elapsed();
            let t = Instant::now();
            paint.apply_changed(&mut layer, r);
            apply += t.elapsed();
            // (shown again once a screen's frame: every other event)
            let t = Instant::now();
            if k % 2 == 0 {
                let ahead = builder.tail();
                tail_n += ahead.len();
                shown = paint.show_instead(&ahead, &mut layer, shown);
            }
            tail += t.elapsed();
        }
        println!(
            "{px:.0} px over 121 events: stamps {dabs_n}, made {:.1} ms; laid {:.1} ms; worked out on the layer {:.1} \
             ms; the smoothing's reach ahead ({tail_n} stamps) {:.1} ms",
            ms(make),
            ms(lay),
            ms(apply),
            ms(tail)
        );
    }
}

/// A big brush keeps up with the pen: a second of pen at the brush's greatest size takes under
/// six times what it takes at 50 pixels (it took about thirteen: each sample showed the line's
/// reach ahead again, twice over, and worked out every pixel each stamp reached). Each size is
/// the fastest of three goes, the two sizes taken in turn (a busy spell slows both alike), and the
/// small brush is counted at [`SMALL_FLOOR`] at least: quicker than that, its time is mostly what
/// any stroke costs, and the bound would shrink with it.
#[test]
fn a_big_brush_keeps_up_with_the_pen() {
    let second = |px: f32| {
        let (times, _, _) = stroke_with(Tool::Brush, px);
        times.iter().sum::<Duration>()
    };
    let (mut small, mut big) = (Duration::MAX, Duration::MAX);
    for _ in 0..3 {
        small = small.min(second(50.0));
        big = big.min(second(5000.0));
    }
    println!("a second of pen: {:.0} ms at 50 px, {:.0} ms at the greatest size", ms(small), ms(big));
    assert!(big < small.max(SMALL_FLOOR) * 6, "{big:?} against {small:?}");
}

/// The least a second of pen at 50 pixels is counted at in [`a_big_brush_keeps_up_with_the_pen`].
const SMALL_FLOOR: Duration = Duration::from_millis(30);
