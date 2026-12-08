use tooncraft_engine::distort::Perspective;
use tooncraft_engine::effects::{self, EffectKind};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::keyframes::Keyframes;
use tooncraft_engine::project::Project;

use super::*;
use crate::editor::Viewport;
use crate::editor::warp_effect::WarpAnswer;

/// An editor over a 400 × 300 canvas whose layer has a white block from (100, 100) to (200, 200).
fn editor() -> Editor {
    let mut p = Project::new("t", 400, 300, 12);
    p.scenes[0].layers[0].drawings[0].layers[0].pixels.paste(100, 100, 100, 100, &[255; 100 * 100 * 4]);
    let mut e = Editor::new(p);
    e.set_viewport(Viewport { width: 500.0, height: 400.0, density: 1.0, insets: [0.0; 4] });
    e.set_transform_snapping(false);
    e
}

fn with_perspective() -> Editor {
    let mut e = editor();
    assert!(e.add_effect(false, effects::PERSPECTIVE));
    e
}

fn screen(e: &Editor, x: f32, y: f32) -> Vec2 {
    e.view().to_screen().apply(Vec2::new(x, y))
}

fn drag(e: &mut Editor, from: (f32, f32), to: (f32, f32)) {
    let (a, b) = (screen(e, from.0, from.1), screen(e, to.0, to.1));
    assert!(e.stroke_begin(a, 1.0));
    e.stroke_to(a.lerp(b, 0.5), 1.0);
    e.stroke_to(b, 1.0);
    e.stroke_end();
}

fn perspective_of(e: &Editor) -> (Perspective, Keyframes) {
    let fx = e.project.scenes[0].layers[0].drawings[0].layers[0].effects.iter().find(|x| x.kind.file_kind() == 121);
    let fx = fx.unwrap();
    let EffectKind::Perspective(p) = &fx.kind else { panic!("not a perspective") };
    (*p, fx.keyframes.clone())
}

fn near(a: Vec2, b: Vec2) -> bool {
    a.distance(b) < 1e-3
}

#[test]
fn handles_and_their_corners() {
    let mut p = Perspective::default();
    p.offsets[1] = Vec2::new(0.2, 0.1);
    // a corner's handle at its corner, a side's at the middle of its two corners
    assert!(near(handle_at(&p, (1.0, 0.0)), Vec2::new(1.2, 0.1)));
    assert!(near(handle_at(&p, (0.5, 0.0)), Vec2::new(0.6, 0.05)));
    assert!(near(handle_at(&p, (0.0, 0.5)), Vec2::new(0.0, 0.5)));
    // the top side's handle 0.1 lower: both top corners 0.1 lower
    let q = moved(&p, (0.5, 0.0), Vec2::new(0.6, 0.15)).unwrap();
    assert!(near(q.offsets[0], Vec2::new(0.0, 0.1)) && near(q.offsets[1], Vec2::new(0.2, 0.2)));
    assert_eq!((q.offsets[2], q.offsets[3]), (Vec2::ZERO, Vec2::ZERO));
    // a corner's handle: that corner alone, to the finger
    let q = moved(&p, (0.0, 1.0), Vec2::new(-0.25, 1.5)).unwrap();
    assert!(near(q.offsets[2], Vec2::new(-0.25, 0.5)) && q.offsets[1] == p.offsets[1]);
    // the top right corner across the top left: folded, not taken
    assert!(moved(&p, (1.0, 0.0), Vec2::new(-0.5, 0.0)).is_none());
}

#[test]
fn a_selected_perspective_puts_the_transform_tool_in_perspective_mode_with_eight_handles() {
    let mut e = with_perspective();
    assert_eq!((e.tool, e.scaling_mode()), (Tool::Pointer, ScalingMode::Perspective));
    assert!(e.effect_cards(false).is_empty());
    let g = e.transform_gizmo().unwrap();
    assert_eq!(g.handles.len(), 8);
    assert!(g.warp_points.is_empty() && g.box_shown && !g.rotation_shown);
    // the top right corner's handle on the block's corner, the top side's in its middle
    let (tr, top) = (screen(&e, 200.0, 100.0), screen(&e, 150.0, 100.0));
    assert!((g.handles[2].x - tr.x).abs() < 1e-3 && (g.handles[2].y - tr.y).abs() < 1e-3);
    assert!((g.handles[1].x - top.x).abs() < 1e-3 && (g.handles[1].y - top.y).abs() < 1e-3);
    // another effect selected: back to Uniform
    assert!(e.add_effect(false, effects::GAUSSIAN_BLUR));
    assert!(e.transform_gizmo().is_some());
    assert_eq!(e.scaling_mode(), ScalingMode::Uniform);
}

#[test]
fn a_corner_dragged_goes_under_the_finger_and_the_block_follows() {
    let mut e = with_perspective();
    // the bottom right corner 50 right and 20 down: half and a fifth of the block
    drag(&mut e, (200.0, 200.0), (250.0, 220.0));
    let (p, keys) = perspective_of(&e);
    assert!(keys.is_empty(), "out of keyframe mode: the plain offsets");
    assert!(near(p.offsets[3], Vec2::new(0.5, 0.2)), "{:?}", p.offsets[3]);
    assert!(p.offsets[..3].iter().all(|o| *o == Vec2::ZERO));
    // the canvas shows the block stretched toward the corner
    e.render_frame();
    let id = e.project.scenes[0].layers[0].drawings[0].layers[0].id;
    let shown = e.effects.get(id).unwrap();
    assert_eq!(shown.pixel(240, 205)[3], 255);
    assert_eq!(shown.pixel(240, 120)[3], 0);
    // the top side's handle 30 up: the top corners 0.3 higher, one undo step each
    drag(&mut e, (150.0, 100.0), (150.0, 70.0));
    let (p, _) = perspective_of(&e);
    assert!(near(p.offsets[0], Vec2::new(0.0, -0.3)) && near(p.offsets[1], Vec2::new(0.0, -0.3)));
    e.undo();
    assert_eq!(perspective_of(&e).0.offsets[0], Vec2::ZERO);
    e.undo();
    assert_eq!(perspective_of(&e).0, Perspective::default());
    // a move folding the quad isn't taken: the last quad that wasn't folded stays
    let (tr, folded, fine) = (screen(&e, 200.0, 100.0), screen(&e, 60.0, 100.0), screen(&e, 130.0, 100.0));
    assert!(e.stroke_begin(tr, 1.0));
    e.stroke_to(folded, 1.0);
    e.stroke_end();
    assert_eq!(perspective_of(&e).0, Perspective::default());
    assert!(e.stroke_begin(tr, 1.0));
    e.stroke_to(fine, 1.0);
    e.stroke_to(folded, 1.0);
    e.stroke_end();
    assert!(near(perspective_of(&e).0.offsets[1], Vec2::new(-0.7, 0.0)));
}

#[test]
fn in_keyframe_mode_a_drag_keys_every_corners_channels() {
    let mut e = with_perspective();
    e.set_keyframe_mode(true);
    drag(&mut e, (200.0, 200.0), (250.0, 220.0));
    let (p, keys) = perspective_of(&e);
    assert_eq!(p, Perspective::default(), "the plain offsets stay nought");
    assert_eq!(keys.channels.len(), 8);
    assert!((keys.float_at("cx,3", 0).unwrap() - 0.5).abs() < 1e-4);
    assert!((keys.float_at("cy,3", 0).unwrap() - 0.2).abs() < 1e-4);
    assert_eq!(keys.float_at("cx,0", 0), Some(0.0));
    // hidden: a drag shows it again and turns effects on
    e.project.scenes[0].layers[0].drawings[0].layers[0].effects[0].visible = false;
    e.effects_enabled = false;
    drag(&mut e, (200.0, 200.0), (200.0, 230.0));
    assert!(e.project.scenes[0].layers[0].drawings[0].layers[0].effects[0].visible && e.effects_enabled);
}

#[test]
fn perspective_mode_without_a_selection_selects_the_layers_perspective_or_asks() {
    // a vector layer: the alert offers adding one (no Edit Layer Contents)
    let mut e = editor();
    let v = e.project.new_vector_layer("V");
    e.project.scenes[0].layers[0].drawings[0].layers.insert(0, v);
    assert!(e.scaling_mode_usable(ScalingMode::Perspective));
    assert!(!e.set_scaling_mode(ScalingMode::Perspective));
    let prompt = e.warp_prompt().unwrap();
    assert_eq!((prompt.title.as_str(), prompt.edit_contents), ("Perspective Effect", false));
    assert!(prompt.message.contains("perspective"));
    assert!(e.answer_warp_prompt(WarpAnswer::AddEffect));
    assert_eq!(e.notice.as_deref(), Some(ADDED_NOTICE));
    assert_eq!(e.scaling_mode(), ScalingMode::Perspective);
    let l = &e.project.scenes[0].layers[0].drawings[0].layers[0];
    assert!(matches!(l.effects[0].kind, EffectKind::Perspective(_)));
    // back to Uniform, then Perspective again: the effect it has is selected, no alert
    assert!(e.set_scaling_mode(ScalingMode::Uniform));
    e.effect_pick = None;
    assert!(e.set_scaling_mode(ScalingMode::Perspective));
    assert!(e.warp_prompt().is_none() && e.perspective_host().is_some());
    // a pixel layer asks with Edit Layer Contents too
    let mut e = editor();
    assert!(!e.set_scaling_mode(ScalingMode::Perspective));
    assert!(e.warp_prompt().unwrap().edit_contents);
    assert!(!e.answer_warp_prompt(WarpAnswer::Cancel));
    assert!(e.warp_prompt().is_none() && e.project.scenes[0].layers[0].drawings[0].layers[0].effects.is_empty());
}

#[test]
fn the_magnet_snaps_a_dragged_corner_to_the_canvas() {
    let mut e = with_perspective();
    e.set_transform_snapping(true);
    // the bottom right corner dragged 3 px short of the canvas's right edge (400): snapped onto it
    drag(&mut e, (200.0, 200.0), (397.0, 200.0));
    let (p, _) = perspective_of(&e);
    assert!(near(p.offsets[3], Vec2::new(2.0, 0.0)), "{:?}", p.offsets[3]);
}

#[test]
fn keyframe_mode_shows_each_effects_rows_the_rows_first_under_their_kinds() {
    let mut e = editor();
    e.set_keyframe_mode(true);
    // no effects: the layer's own four rows, no headers
    let rows = e.key_rows();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|r| r.header.is_none()));
    assert_eq!(e.key_lines(), 4);
    // a warp, a blur (no point rows) and a perspective on the layer, a mesh on its row
    assert!(e.add_effect(false, effects::WARP));
    assert!(e.add_effect(false, effects::GAUSSIAN_BLUR));
    assert!(e.add_effect(false, effects::PERSPECTIVE));
    assert!(e.add_effect(true, effects::MESH));
    if let EffectKind::Mesh(m) = &mut e.project.scenes[0].layers[0].effects[0].kind {
        m.points = vec![Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)];
        m.triangulate();
    }
    let rows = e.key_rows();
    let seen: Vec<(&str, Option<&str>, u32)> =
        rows.iter().map(|r| (r.label.as_str(), r.header.as_deref(), r.line)).collect();
    assert_eq!(
        seen,
        vec![
            ("Control Points", Some("Mesh"), 1),
            ("Control Points", Some("Warp"), 3),
            ("Blur Radius", Some("Gaussian Blur"), 5),
            ("Control Points", Some("Perspective"), 7),
            ("Position", Some("Pixel Layer"), 9),
            ("Rotation", None, 10),
            ("Scale", None, 11),
            ("Opacity", None, 12),
        ]
    );
    assert_eq!(e.key_lines(), 13);
    // Add Keyframe on the perspective's row: its eight channels keyed at the frame with the
    // corners where they are (a corner dragged first: its offset kept in the key)
    e.set_keyframe_mode(false);
    let id = e.project.scenes[0].layers[0].drawings[0].layers[0].effects.get(2).map(|x| x.id);
    e.select_effect(id);
    assert!(e.perspective_effect_editing());
    drag(&mut e, (200.0, 200.0), (250.0, 200.0));
    e.set_keyframe_mode(true);
    e.pick_key_row(Some(3));
    assert!(e.add_keyframe());
    let (p, keys) = perspective_of(&e);
    assert_eq!(keys.channels.len(), 8);
    assert!((keys.float_at("cx,3", 0).unwrap() - p.offsets[3].x).abs() < 1e-6);
    assert_eq!(e.key_rows()[3].keys, vec![e.frame]);
    // the warp's row: 32 channels; the mesh's (on the row, keyed at scene frames): six
    e.pick_key_row(Some(1));
    assert!(e.add_keyframe());
    let warp = &e.project.scenes[0].layers[0].drawings[0].layers[0].effects[0];
    assert_eq!(warp.keyframes.channels.len(), 32);
    e.pick_key_row(Some(0));
    assert!(e.add_keyframe());
    let mesh = &e.project.scenes[0].layers[0].effects[0];
    assert_eq!(mesh.keyframes.channels.len(), 6);
    assert_eq!(mesh.keyframes.float_at("cx,1", 0), Some(10.0));
    assert_eq!(e.key_rows()[0].keys, vec![e.frame]);
}
