//! Automatic Pixel Edit Mode Switching: with no selection the transform tool moves a pixel layer's
//! pixels, unless its transform is animated or set up to be.

use tooncraft_engine::effects;
use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::project::Project;

use crate::editor::hierarchy::HierarchyDrop;
use crate::editor::{Editor, Tool, Viewport};

/// An editor on a 200 × 100 canvas shown 1:1, a black square at (40..60, 40..60) on frame 1 of a
/// drawing ten frames long, the transform tool in hand, the setting on.
fn editor() -> Editor {
    let mut e = Editor::new(Project::new("t", 200, 100, 24));
    e.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
    e.view = tooncraft_engine::view::View::from_affine(Affine::IDENTITY);
    if let Some(l) = e.current_drawing_mut().and_then(|d| d.layers.get_mut(0)) {
        l.pixels.paste(40, 40, 20, 20, &[0, 0, 0, 255].repeat(400));
        l.settle_pivot();
    }
    for _ in 0..9 {
        e.extend_drawing();
    }
    e.set_pixel_edit_switching(true);
    e.tap_tool(Tool::Pointer);
    e
}

fn drag(e: &mut Editor, from: (f32, f32), to: (f32, f32)) {
    let (a, b) = (Vec2::new(from.0, from.1), Vec2::new(to.0, to.1));
    assert!(e.stroke_begin(a, 1.0));
    e.stroke_to(a.lerp(b, 0.5), 1.0);
    e.stroke_to(b, 1.0);
    e.stroke_end();
}

fn alpha(e: &Editor, x: u32, y: u32) -> u8 {
    e.current_drawing().unwrap().layers[0].pixels.pixel(x, y)[3]
}

fn moved_layer(e: &Editor) -> bool {
    !e.current_drawing().unwrap().layers[0].transform.is_identity()
}

#[test]
fn with_no_selection_the_transform_tool_moves_a_pixel_layers_pixels_not_the_layer() {
    let mut e = editor();
    let steps = e.undo_steps();
    // the box frames the content, and the top bar offers the Resizing Filter as with a selection
    let g = e.transform_gizmo().unwrap();
    assert_eq!((g.corners[0].x, g.corners[0].y, g.corners[2].x, g.corners[2].y), (40.0, 40.0, 60.0, 60.0));
    assert!(e.works_on_selection());
    e.set_transform_snapping(false);
    drag(&mut e, (50.0, 50.0), (80.0, 55.0));
    // the layer's own transform stays as it was (the Transform card's values too)
    assert!(!moved_layer(&e));
    let card = e.transform_values().unwrap();
    assert_eq!((card.x, card.y), (50.0, 50.0));
    // the pixels land when another tool is picked: one undo step
    e.tap_tool(Tool::Brush);
    assert_eq!((alpha(&e, 50, 50), alpha(&e, 80, 55)), (0, 255));
    assert!(!moved_layer(&e));
    assert_eq!(e.undo_steps(), steps + 1);
    assert!(e.undo());
    assert_eq!((alpha(&e, 50, 50), alpha(&e, 80, 55)), (255, 0));
}

#[test]
fn the_layers_transform_moves_instead_when_it_is_animated_or_set_up_to_be() {
    // the setting off
    let mut e = editor();
    e.set_pixel_edit_switching(false);
    assert!(!e.works_on_selection());
    e.set_transform_snapping(false);
    drag(&mut e, (50.0, 50.0), (80.0, 55.0));
    assert!(moved_layer(&e) && alpha(&e, 50, 50) == 255);
    // keyframe mode on: the move keys the layer's transform, the pixels stay
    let mut e = editor();
    e.set_transform_snapping(false);
    e.set_keyframe_mode(true);
    assert!(!e.works_on_selection());
    drag(&mut e, (50.0, 50.0), (80.0, 55.0));
    let keyed = |e: &Editor| tooncraft_engine::transform::has_keys(&e.current_drawing().unwrap().layers[0].keyframes);
    assert!(keyed(&e) && alpha(&e, 50, 50) == 255);
    // keys on the layer's transform keep it there with keyframe mode off again
    e.set_keyframe_mode(false);
    assert!(keyed(&e));
    assert!(!e.works_on_selection());
    // a Warp effect on the layer (adding it picks the transform tool in Warp mode)
    let mut e = editor();
    assert!(e.add_effect(false, effects::WARP));
    assert_eq!(e.tool(), Tool::Pointer);
    assert!(!e.works_on_selection());
    // its row in the transform hierarchy
    let mut e = editor();
    let row = e.clip().unwrap().layers[0].id;
    assert!(e.hierarchy_drop(row, HierarchyDrop::Root));
    assert!(!e.works_on_selection());
    // a blur leaves it editing pixels (no selection made)
    let mut e = editor();
    assert!(e.add_effect(false, effects::GAUSSIAN_BLUR));
    assert_eq!(e.tool(), Tool::Pointer);
    assert!(e.works_on_selection() && !e.has_selection());
}

#[test]
fn moved_pixels_land_when_keyframe_mode_or_the_setting_turns_off_or_the_frame_changes() {
    for how in 0..3 {
        let mut e = editor();
        e.set_transform_snapping(false);
        drag(&mut e, (50.0, 50.0), (80.0, 55.0));
        match how {
            0 => e.set_keyframe_mode(true),
            1 => e.set_pixel_edit_switching(false),
            _ => e.go_to_frame(2),
        }
        if how == 2 {
            e.go_to_frame(1);
        }
        assert_eq!((alpha(&e, 50, 50), alpha(&e, 80, 55)), (0, 255), "{how}");
        assert!(!moved_layer(&e), "{how}");
    }
}

#[test]
fn a_selection_still_lifts_only_its_pixels() {
    let mut e = editor();
    e.set_transform_snapping(false);
    // the second tap's selection: the content's rectangle
    assert!(e.quick_select());
    assert!(e.works_on_selection());
    drag(&mut e, (50.0, 50.0), (80.0, 55.0));
    e.tap_tool(Tool::Brush);
    assert_eq!((alpha(&e, 50, 50), alpha(&e, 80, 55)), (0, 255));
    // several layers selected: the box round them all moves the layers
    let mut e = editor();
    assert!(e.add_drawing_layer());
    if let Some(l) = e.current_drawing_mut().and_then(|d| d.layers.get_mut(0)) {
        l.pixels.paste(120, 40, 20, 20, &[255, 0, 0, 255].repeat(400));
        l.settle_pivot();
    }
    // (the transform tool is in hand: a second tap would make a selection)
    assert!(e.select_all_layers());
    assert_eq!(e.tool(), Tool::Pointer);
    assert!(!e.works_on_selection() && !e.has_selection());
}

/// The layer's pixels moved half past the page and dropped, then moved back: whole again (they
/// are kept past the page, and lifted from there again); scaled up past the page they keep what
/// lies there (a tester's picture came back cut flat where the page's edge had been).
#[test]
fn a_layers_pixels_moved_past_the_page_and_back_come_back_whole() {
    let mut e = editor();
    e.set_transform_snapping(false);
    let before = e.current_drawing().unwrap().layers[0].pixels.clone();
    let whole = tooncraft_engine::geom::IRect::new(30, 30, 230, 70);
    drag(&mut e, (50.0, 50.0), (200.0, 50.0));
    e.tap_tool(Tool::Brush);
    let moved = e.current_drawing().unwrap().layers[0].pixels.clone();
    assert_eq!(moved.content_bounds(), tooncraft_engine::geom::IRect::new(190, 40, 210, 60));
    assert_eq!(moved.pixel_at(205, 50), [0, 0, 0, 255]);
    // the box frames all of it, past the page too, and it comes back whole
    e.tap_tool(Tool::Pointer);
    let g = e.transform_gizmo().unwrap();
    assert_eq!((g.corners[0].x, g.corners[2].x), (190.0, 210.0));
    drag(&mut e, (195.0, 50.0), (45.0, 50.0));
    e.tap_tool(Tool::Brush);
    let back = &e.current_drawing().unwrap().layers[0].pixels;
    assert_eq!(back.content_bounds(), before.content_bounds());
    assert_eq!(back.read_rect_any(whole), before.read_rect_any(whole));
    // scaled up four times about its top left (the bottom right handle from 60 to 120)
    e.tap_tool(Tool::Pointer);
    drag(&mut e, (60.0, 60.0), (120.0, 120.0));
    e.tap_tool(Tool::Brush);
    // (blended between pixels, its edges spread a pixel or two)
    let scaled = &e.current_drawing().unwrap().layers[0].pixels;
    let b = scaled.content_bounds();
    assert!((b.x0 - 40).abs() <= 2 && (b.y1 - 120).abs() <= 2, "{b:?}");
    assert_eq!(scaled.pixel_at(110, 110), [0, 0, 0, 255]);
}
