use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::project::Project;

use crate::editor::transform::{GizmoPoint, ScalingMode};
use crate::editor::{Editor, Tool, Viewport};

/// An editor on a 200 × 100 canvas shown 1:1 at the screen's top left, on frame 2 of a row whose
/// drawing on frame 1 holds a square at (40..60, 40..60) and whose drawing on frame 3 is empty.
fn editor() -> Editor {
    let mut p = Project::new("t", 200, 100, 24);
    let mut first = p.new_drawing(1, 1);
    let black: Vec<u8> = [0, 0, 0, 255].repeat(20 * 20);
    first.layers[0].pixels.paste(40, 40, 20, 20, &black);
    let second = p.new_drawing(2, 1);
    let third = p.new_drawing(3, 1);
    if let Some(c) = p.scenes.first_mut() {
        c.layers[0].drawings = vec![first, second, third];
    }
    let mut e = Editor::new(p);
    e.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
    e.view = tooncraft_engine::view::View::from_affine(Affine::IDENTITY);
    e.go_to_frame(2);
    e
}

fn drag(e: &mut Editor, from: Vec2, to: Vec2) {
    assert!(e.stroke_begin(from, 1.0));
    e.stroke_to(from.lerp(to, 0.5), 1.0);
    e.stroke_to(to, 1.0);
    e.stroke_end();
}

fn point(g: GizmoPoint) -> Vec2 {
    Vec2::new(g.x, g.y)
}

fn near(a: Vec2, b: Vec2) -> bool {
    a.distance(b) < 1e-2
}

#[test]
fn the_neighbour_out_of_its_pegs_gets_a_box_whose_handles_move_scale_and_turn_it() {
    let mut e = editor();
    e.set_transform_snapping(false);
    assert!(e.toggle_onion_peg(-1));
    // the box round the neighbour's square (the drawing shown has nothing painted), its four
    // corner handles (20 across: no edge handles), the turning knob 50 under it, no pivot
    let g = e.transform_gizmo().unwrap_or_else(|| panic!("a box"));
    assert_eq!((g.corners[0], g.corners[2]), (GizmoPoint { x: 40.0, y: 40.0 }, GizmoPoint { x: 60.0, y: 60.0 }));
    assert_eq!(g.handles.len(), 4);
    assert_eq!(g.rotation, GizmoPoint { x: 50.0, y: 110.0 });
    assert!(g.box_shown && g.rotation_shown && g.pivot.is_none());
    // a drag inside moves it (no undo step), the box with it
    drag(&mut e, Vec2::new(50.0, 50.0), Vec2::new(80.0, 45.0));
    let peg = e.onion.peg(-1).unwrap_or(Affine::IDENTITY);
    assert!(near(peg.apply(Vec2::new(40.0, 40.0)), Vec2::new(70.0, 35.0)), "{peg:?}");
    assert_eq!(e.undo_steps(), 0);
    let g = e.transform_gizmo().unwrap_or_else(|| panic!("a box"));
    assert!(near(point(g.corners[0]), Vec2::new(70.0, 35.0)) && near(point(g.corners[2]), Vec2::new(90.0, 55.0)));
    // the bottom right corner dragged out: twice as large about the top left (Uniform)
    drag(&mut e, Vec2::new(90.0, 55.0), Vec2::new(110.0, 75.0));
    let peg = e.onion.peg(-1).unwrap_or(Affine::IDENTITY);
    assert!(near(peg.apply(Vec2::new(40.0, 40.0)), Vec2::new(70.0, 35.0)), "{peg:?}");
    assert!(near(peg.apply(Vec2::new(60.0, 60.0)), Vec2::new(110.0, 75.0)), "{peg:?}");
    // Freeform: an edge's handle (the box is 40 across now) scales one way only
    assert!(e.set_scaling_mode(ScalingMode::Freeform));
    let g = e.transform_gizmo().unwrap_or_else(|| panic!("a box"));
    assert_eq!(g.handles.len(), 8);
    // the right edge's middle (110, 55) to (130, 55): half as wide again
    drag(&mut e, Vec2::new(110.0, 55.0), Vec2::new(130.0, 55.0));
    let peg = e.onion.peg(-1).unwrap_or(Affine::IDENTITY);
    assert!(near(peg.apply(Vec2::new(60.0, 60.0)), Vec2::new(130.0, 75.0)), "{peg:?}");
    assert!(near(peg.apply(Vec2::new(40.0, 40.0)), Vec2::new(70.0, 35.0)), "{peg:?}");
    assert!(e.set_scaling_mode(ScalingMode::Uniform));
    // the knob dragged a quarter turn round the box's middle (100, 55): turned about it
    let g = e.transform_gizmo().unwrap_or_else(|| panic!("a box"));
    let middle = Vec2::new(100.0, 55.0);
    let knob = point(g.rotation);
    let reach = knob.distance(middle);
    drag(&mut e, knob, middle + Vec2::new(-reach, 0.0));
    let peg = e.onion.peg(-1).unwrap_or(Affine::IDENTITY);
    assert!(near(peg.apply(Vec2::new(50.0, 50.0)), middle), "{peg:?}");
    let turned = peg.apply(Vec2::new(60.0, 50.0)) - peg.apply(Vec2::new(50.0, 50.0));
    assert!(turned.x.abs() < 1e-2 && turned.y > 0.0, "{turned:?}");
    // flipped across: about the box's middle, mirrored
    let before = peg;
    assert!(e.flip_layer(true));
    let peg = e.onion.peg(-1).unwrap_or(Affine::IDENTITY);
    assert!(near(peg.apply(Vec2::new(50.0, 50.0)), middle), "{peg:?}");
    let det = |m: Affine| m.a * m.d - m.b * m.c;
    assert!(det(peg) * det(before) < 0.0);
    // a press called off puts it back
    let g = e.transform_gizmo().unwrap_or_else(|| panic!("a box"));
    let inside = (point(g.corners[0]) + point(g.corners[2])) * 0.5;
    assert!(e.stroke_begin(inside, 1.0));
    e.stroke_to(inside + Vec2::new(30.0, 0.0), 1.0);
    assert!(!near(e.onion.peg(-1).unwrap_or(Affine::IDENTITY).apply(middle), peg.apply(middle)));
    e.transform_cancel();
    assert_eq!(e.onion.peg(-1), Some(peg));
    // none of it an undo step
    assert_eq!(e.undo_steps(), 0);
    // Perspective and Warp aren't offered for it; for the layer again, once another tool is taken
    assert!(!e.scaling_mode_usable(ScalingMode::Perspective) && !e.scaling_mode_usable(ScalingMode::Warp));
    e.pick_tool(Tool::Brush);
    assert!(e.transform_gizmo().is_none());
}

#[test]
fn a_neighbour_with_nothing_painted_has_no_box_and_a_drag_anywhere_moves_it() {
    let mut e = editor();
    e.set_transform_snapping(false);
    assert!(e.toggle_onion_peg(1));
    assert!(e.transform_gizmo().is_none());
    drag(&mut e, Vec2::new(150.0, 20.0), Vec2::new(160.0, 30.0));
    let peg = e.onion.peg(1).unwrap_or(Affine::IDENTITY);
    assert!(near(Vec2::new(peg.e, peg.f), Vec2::new(10.0, 10.0)), "{peg:?}");
    assert_eq!(e.undo_steps(), 0);
}
