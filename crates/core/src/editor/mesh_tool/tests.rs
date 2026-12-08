use tooncraft_engine::effects::mesh::Mesh;
use tooncraft_engine::effects::{self, EffectKind};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::project::Project;

use super::*;
use crate::editor::Viewport;

/// An editor over a 400 × 300 canvas whose layer has a white block from (100, 100) to (200, 200).
fn editor() -> Editor {
    let mut p = Project::new("t", 400, 300, 12);
    p.scenes[0].layers[0].drawings[0].layers[0].pixels.paste(100, 100, 100, 100, &[255; 100 * 100 * 4]);
    let mut e = Editor::new(p);
    e.set_viewport(Viewport { width: 500.0, height: 400.0, density: 1.0, insets: [0.0; 4] });
    e
}

fn screen(e: &Editor, x: f32, y: f32) -> Vec2 {
    e.view().to_screen().apply(Vec2::new(x, y))
}

fn tap(e: &mut Editor, x: f32, y: f32) {
    let at = screen(e, x, y);
    assert!(e.stroke_begin(at, 1.0));
    e.stroke_end();
}

fn drag(e: &mut Editor, from: (f32, f32), to: (f32, f32)) {
    let (a, b) = (screen(e, from.0, from.1), screen(e, to.0, to.1));
    assert!(e.stroke_begin(a, 1.0));
    e.stroke_to(a.lerp(b, 0.5), 1.0);
    e.stroke_to(b, 1.0);
    e.stroke_end();
}

fn mesh(e: &Editor) -> (Mesh, tooncraft_engine::keyframes::Keyframes) {
    let fx = &e.project.scenes[0].layers[0].drawings[0].layers[0].effects[0];
    let EffectKind::Mesh(m) = &fx.kind else { panic!("not a mesh") };
    (m.clone(), fx.keyframes.clone())
}

/// A mesh laid by taps at the block's corners and middle.
fn laid() -> Editor {
    let mut e = editor();
    assert!(e.add_effect(false, effects::MESH));
    for (x, y) in [(100.0, 100.0), (200.0, 100.0), (200.0, 200.0), (100.0, 200.0), (150.0, 150.0)] {
        tap(&mut e, x, y);
    }
    e
}

#[test]
fn a_new_mesh_picks_the_tool_in_add_mode_and_taps_lay_points_and_triangles() {
    let mut e = editor();
    assert!(e.add_effect(false, effects::MESH));
    assert_eq!((e.tool, e.mesh_mode()), (Tool::Mesh, MeshMode::Add));
    // add mode shows the layers without their effects
    assert!(e.effects_enabled() && !e.effects_shown());
    tap(&mut e, 100.0, 100.0);
    tap(&mut e, 200.0, 100.0);
    assert_eq!(mesh(&e).0.points.len(), 2);
    assert!(mesh(&e).0.indices.is_empty());
    tap(&mut e, 150.0, 200.0);
    let (m, _) = mesh(&e);
    assert_eq!(m.points, vec![Vec2::new(100.0, 100.0), Vec2::new(200.0, 100.0), Vec2::new(150.0, 200.0)]);
    assert_eq!(m.triangles().count(), 1);
    // each tap one undo step
    e.undo();
    assert_eq!(mesh(&e).0.points.len(), 2);
    // a drag in add mode lays nothing
    drag(&mut e, (50.0, 50.0), (80.0, 80.0));
    assert_eq!(mesh(&e).0.points.len(), 2);
    // a mesh with three points or more picks transform mode when selected again
    let mut e = laid();
    let id = mesh_id(&e);
    e.select_effect(None);
    assert_eq!(e.tool, Tool::Pointer);
    e.select_effect(Some(id));
    assert_eq!((e.tool, e.mesh_mode()), (Tool::Mesh, MeshMode::Transform));
    assert!(e.effects_shown());
}

#[test]
fn effects_show_only_while_the_tool_in_hand_works_with_them() {
    use crate::editor::bone_tool::BoneMode;
    let mut e = editor();
    assert!(e.add_effect(false, effects::DROP_SHADOW));
    // the brush put down for the effect taken up again
    e.tap_tool(Tool::Brush);
    // the FX switch on: by the tool's own rule
    let shows = |e: &mut Editor, tool: Tool| {
        e.tool = tool;
        e.effects_shown()
    };
    for tool in [Tool::Pointer, Tool::Pipette] {
        assert!(shows(&mut e, tool), "{tool:?}");
    }
    for tool in [Tool::Selection, Tool::Brush, Tool::Eraser, Tool::Smudge, Tool::Fill, Tool::Text, Tool::Path] {
        assert!(!shows(&mut e, tool), "{tool:?}");
    }
    // the bone and mesh tools: not in their add modes
    e.bt.mode = BoneMode::Add;
    assert!(!shows(&mut e, Tool::Bone));
    e.bt.mode = BoneMode::Transform;
    assert!(shows(&mut e, Tool::Bone));
    for (mode, on) in [(MeshMode::Add, false), (MeshMode::Cut, true), (MeshMode::Transform, true)] {
        e.mt.mode = mode;
        assert_eq!(shows(&mut e, Tool::Mesh), on, "{mode:?}");
    }
    // the FX switch off: none
    e.set_effects_enabled(false);
    assert!(!shows(&mut e, Tool::Pointer) && !shows(&mut e, Tool::Pipette));
    e.set_effects_enabled(true);
    // the canvas: the shadowed picture under the transform tool, the layer as it is under the brush
    let own = |e: &mut Editor| -> bool {
        let layer: *const tooncraft_engine::raster::Raster =
            &e.project.scenes[0].layers[0].drawings[0].layers[0].pixels;
        let frame = e.render_frame();
        frame.layers.iter().flat_map(|l| l.leaves()).any(|l| std::ptr::eq(l.pixels, layer))
    };
    e.pick_tool(Tool::Pointer);
    assert!(!own(&mut e));
    e.pick_tool(Tool::Brush);
    assert!(own(&mut e));
    // the transform tool on a selection's pixels shows them as they are too
    e.pick_tool(Tool::Selection);
    e.set_selection_mode(crate::editor::SelectionMode::Rectangle);
    let (a, b) = (screen(&e, 90.0, 90.0), screen(&e, 210.0, 210.0));
    assert!(e.stroke_begin(a, 1.0));
    e.stroke_to(a.lerp(b, 0.5), 1.0);
    e.stroke_to(b, 1.0);
    e.stroke_end();
    e.pick_tool(Tool::Pointer);
    assert!(e.has_selection() && !e.effects_shown());
    // and playback draws them whatever the tool
    e.pick_tool(Tool::Brush);
    e.play_pause(0.0);
    assert!(e.effects_shown());
}

fn mesh_id(e: &Editor) -> Id {
    e.project.scenes[0].layers[0].drawings[0].layers[0].effects[0].id
}

#[test]
fn the_gizmo_shows_every_triangles_edges_and_the_points() {
    let mut e = laid();
    e.pick_mesh_mode(MeshMode::Transform);
    let g = e.mesh_gizmo().unwrap();
    assert_eq!(g.points.len(), 5);
    assert_eq!(g.edges.len(), 4 * 3);
    let corner = screen(&e, 100.0, 100.0);
    assert!((g.points[0].x - corner.x).abs() < 1e-3 && (g.points[0].y - corner.y).abs() < 1e-3);
    assert_eq!(
        (g.halo, g.halo_width, g.line, g.line_width, g.point, g.dragged_point),
        (0xFFFFFF, 2.0, 0x4D9DBF, 0.5, 10.0, 20.0)
    );
    assert_eq!(g.dragged, None);
    // a hidden mesh shows nothing
    let id = mesh_id(&e);
    e.set_effect_visible(false, id, false);
    assert!(e.mesh_gizmo().is_none());
}

#[test]
fn a_drag_while_effects_show_keys_the_point_and_leaves_where_it_rests() {
    let mut e = laid();
    e.pick_mesh_mode(MeshMode::Transform);
    assert!(!e.keyframe_mode);
    // the middle point, taken from 20 away (within the 30 reach), goes under the finger
    drag(&mut e, (165.0, 160.0), (170.0, 175.0));
    let (m, keys) = mesh(&e);
    assert_eq!(m.points[4], Vec2::new(150.0, 150.0), "where it rests stays");
    assert_eq!(keys.float_at("cx,4", 0), Some(170.0));
    assert_eq!(keys.float_at("cy,4", 0), Some(175.0));
    assert_eq!(m.shown(&keys, 0)[4], Vec2::new(170.0, 175.0));
    // one undo step
    e.undo();
    assert!(mesh(&e).1.is_empty());
    // a press away from every point moves nothing
    drag(&mut e, (300.0, 50.0), (320.0, 60.0));
    assert!(mesh(&e).1.is_empty());
}

#[test]
fn with_effects_hidden_a_drag_moves_where_the_point_rests_and_lays_the_triangles_again() {
    let mut e = laid();
    e.pick_mesh_mode(MeshMode::Transform);
    e.set_effects_enabled(false);
    // the middle point dragged past the right edge: the triangles laid again round it
    drag(&mut e, (150.0, 150.0), (250.0, 150.0));
    let (m, keys) = mesh(&e);
    assert!(keys.is_empty());
    assert_eq!(m.points[4], Vec2::new(250.0, 150.0));
    // now outside the square: three triangles round the square's hull and the point
    assert_eq!(m.triangles().count(), 3);
}

#[test]
fn cut_mode_takes_points_away_by_a_tap_and_triangles_by_a_drag() {
    let mut e = laid();
    e.pick_mesh_mode(MeshMode::Transform);
    // a key on point 4, then point 2 taken away: point 4's key becomes point 3's
    drag(&mut e, (150.0, 150.0), (160.0, 150.0));
    e.pick_mesh_mode(MeshMode::Cut);
    tap(&mut e, 205.0, 195.0);
    let (m, keys) = mesh(&e);
    assert_eq!(m.points.len(), 4);
    assert_eq!(keys.float_at("cx,3", 0), Some(160.0));
    assert!(keys.channel("cx,4").is_none());
    // a tap far from every point takes nothing away
    tap(&mut e, 300.0, 50.0);
    assert_eq!(mesh(&e).0.points.len(), 4);
    // a fresh mesh: a stroke across its top triangle cuts it away
    let mut e = laid();
    e.pick_mesh_mode(MeshMode::Cut);
    assert_eq!(mesh(&e).0.triangles().count(), 4);
    drag(&mut e, (150.0, 105.0), (150.0, 120.0));
    let (m, _) = mesh(&e);
    assert_eq!(m.triangles().count(), 3);
    assert_eq!(m.deleted.len(), 1);
    e.undo();
    assert_eq!(mesh(&e).0.triangles().count(), 4);
}

#[test]
fn the_back_button_lets_the_mesh_go_and_a_usual_tool_does_too() {
    let mut e = laid();
    e.mesh_back();
    assert_eq!((e.tool, e.effect_pick), (Tool::Pointer, None));
    let id = mesh_id(&e);
    e.select_effect(Some(id));
    assert_eq!(e.tool, Tool::Mesh);
    e.pick_tool(Tool::Brush);
    assert_eq!(e.effect_pick, None);
    assert!(e.mesh_bar().is_none());
}

#[test]
fn bones_carry_the_meshs_points_on_the_canvas_and_in_the_gizmo() {
    let mut e = laid();
    let mesh_id = mesh_id(&e);
    // a rig on the same layer: one bone along the block's top edge, turned a quarter at frame 1
    assert!(e.add_effect(false, effects::BONES));
    let v = e.view().to_screen();
    let at = |x: f32, y: f32| v.apply(Vec2::new(x, y));
    assert!(e.stroke_begin(at(100.0, 150.0), 1.0));
    e.stroke_to(at(150.0, 150.0), 1.0);
    e.stroke_to(at(200.0, 150.0), 1.0);
    e.stroke_end();
    // the bone moved 40 right, keyed (a rest-pose move with effects hidden is not what is wanted)
    let rig = e.project.scenes[0].layers[0].drawings[0].layers[0].effects[1].id;
    {
        let fx = &mut e.project.scenes[0].layers[0].drawings[0].layers[0].effects[1];
        let ch = fx.keyframes.channel_mut("bx,0", tooncraft_engine::keyframes::FLOAT).unwrap();
        ch.set(0, tooncraft_engine::keyframes::KeyValue::Float(140.0), &tooncraft_engine::easing::Easing::default());
    }
    let _ = rig;
    e.select_effect(Some(mesh_id));
    e.pick_mesh_mode(MeshMode::Transform);
    let g = e.mesh_gizmo().unwrap();
    // every point carried 40 right (one bone: a plain move)
    let middle = screen(&e, 190.0, 150.0);
    assert!((g.points[4].x - middle.x).abs() < 0.05 && (g.points[4].y - middle.y).abs() < 0.05, "{:?}", g.points[4]);
    // the canvas: the block drawn 40 further right through the mesh (not bent a second time)
    e.render_frame();
    let shown = e.effects.get(e.project.scenes[0].layers[0].drawings[0].layers[0].id).unwrap();
    assert_eq!(shown.pixel(235, 150)[3], 255);
    assert_eq!(shown.pixel(120, 150)[3], 0);
}
