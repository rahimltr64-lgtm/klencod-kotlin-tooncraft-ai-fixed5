use tooncraft_engine::brush::{BrushMode, BrushSettings};
use tooncraft_engine::colour::Rgba;
use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::project::Project;

use crate::editor::{Editor, Tool, Viewport};

/// An editor on a clear 200 × 100 canvas shown 1:1 at the screen's top left, with the brush tool.
fn editor() -> Editor {
    let mut e = Editor::new(Project::new("t", 200, 100, 24));
    e.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
    e.view = tooncraft_engine::view::View::from_affine(Affine::IDENTITY);
    e.tap_tool(Tool::Brush);
    let size = e.brush().slider_for_px(4.0);
    e.set_brush_size(size);
    e
}

/// Changes the brush the tool holds.
fn with_brush(e: &mut Editor, f: impl FnOnce(&mut BrushSettings)) {
    let id = e.tool_brush().brush.clone();
    let place = e.library.find(&id);
    if let Some(b) = place.and_then(|(c, b)| e.library.get_mut(c, b)) {
        f(b);
    }
}

fn pixel(e: &Editor, x: u32, y: u32) -> [u8; 4] {
    e.current_drawing().map_or([0; 4], |d| d.layers[0].pixels.pixel(x, y))
}

/// A blue loop round 40 … 120 × 20 … 80, a pen sample a pixel.
fn loop_round(e: &mut Editor) {
    e.set_colour(Rgba::from_rgb_hex(0x0000FF));
    let corners = [(40.0, 20.0), (120.0, 20.0), (120.0, 80.0), (40.0, 80.0), (40.0, 20.0)];
    assert!(e.stroke_begin(Vec2::new(40.0, 20.0), 1.0));
    for w in corners.windows(2) {
        let ((x0, y0), (x1, y1)): ((f32, f32), (f32, f32)) = (w[0], w[1]);
        let steps = (x1 - x0).abs().max((y1 - y0).abs()) as usize;
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            e.stroke_to(Vec2::new(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t), 1.0);
        }
    }
    e.stroke_end();
}

#[test]
fn an_auto_filling_brush_fills_the_loop_its_pen_drew() {
    let mut e = editor();
    with_brush(&mut e, |b| {
        b.auto_fill = true;
        b.smoothing = 0.0;
    });
    let steps = e.history.len();
    loop_round(&mut e);
    // the middle filled in the stroke's colour, outside left clear; one undo step for both
    assert_eq!(pixel(&e, 80, 50), [0, 0, 255, 255]);
    assert_eq!(pixel(&e, 160, 50), [0; 4]);
    assert_eq!(e.history.len(), steps + 1);
    assert!(e.undo());
    assert_eq!(pixel(&e, 80, 50), [0; 4]);
    // without it only the line
    let mut e = editor();
    with_brush(&mut e, |b| b.smoothing = 0.0);
    loop_round(&mut e);
    assert_eq!(pixel(&e, 80, 50), [0; 4]);
    assert_eq!(pixel(&e, 80, 20), [0, 0, 255, 255]);
    // a dab, or a line there and back, has nothing to fill
    let mut e = editor();
    with_brush(&mut e, |b| b.auto_fill = true);
    assert!(e.stroke_begin(Vec2::new(10.0, 10.0), 1.0));
    e.stroke_end();
    assert_eq!(pixel(&e, 10, 30), [0; 4]);
}

/// A vector shape brush that auto-fills (the stock Vector Lasso Fill) on a vector layer: the shape
/// its stroke makes takes in all the loop goes round, in the stroke's colour, as the reference's
/// fill of the pen's outline does (a tester's lasso fill on a vector layer gave the line alone).
#[test]
fn a_vector_shape_brush_that_auto_fills_makes_the_loop_one_filled_shape() {
    let mut p = Project::new("t", 200, 100, 24);
    let v = p.new_vector_layer("Vector");
    p.scenes[0].layers[0].drawings[0].layers = vec![v];
    let mut e = Editor::new(p);
    e.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
    e.view = tooncraft_engine::view::View::from_affine(Affine::IDENTITY);
    e.tap_tool(Tool::Brush);
    let size = e.brush().slider_for_px(4.0);
    e.set_brush_size(size);
    with_brush(&mut e, |b| {
        b.mode = BrushMode::VectorShape;
        b.auto_fill = true;
        b.smoothing = 0.0;
    });
    let steps = e.history.len();
    loop_round(&mut e);
    let art = e.current_drawing().and_then(|d| d.layers[0].vector.clone()).unwrap_or_default();
    assert_eq!(art.shapes.len(), 1, "one shape: the stroke and what it goes round");
    // the middle filled in the stroke's colour, the line too, outside left clear; one undo step
    let [r, g, b, a] = pixel(&e, 80, 50);
    assert!(r < 8 && g < 8 && b > 247 && a > 247, "the loop's middle: {:?}", [r, g, b, a]);
    assert!(pixel(&e, 80, 20)[3] > 247);
    assert_eq!(pixel(&e, 160, 50), [0; 4]);
    assert_eq!(e.history.len(), steps + 1);
    assert!(e.undo());
    assert_eq!(pixel(&e, 80, 50), [0; 4]);
    // without Auto Fill: the line's shape alone
    let mut p = Project::new("t", 200, 100, 24);
    let v = p.new_vector_layer("Vector");
    p.scenes[0].layers[0].drawings[0].layers = vec![v];
    let mut e = Editor::new(p);
    e.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
    e.view = tooncraft_engine::view::View::from_affine(Affine::IDENTITY);
    e.tap_tool(Tool::Brush);
    let size = e.brush().slider_for_px(4.0);
    e.set_brush_size(size);
    with_brush(&mut e, |b| {
        b.mode = BrushMode::VectorShape;
        b.auto_fill = false;
        b.smoothing = 0.0;
    });
    loop_round(&mut e);
    assert_eq!(pixel(&e, 80, 50), [0; 4]);
    assert!(pixel(&e, 80, 20)[3] > 247);
}
