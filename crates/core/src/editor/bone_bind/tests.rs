use tooncraft_engine::effects::{self, EffectKind};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::project::Project;
use tooncraft_engine::projfile::Kind;

use super::*;
use crate::editor::{BoneMode, EffectControl, Viewport};

/// An editor over a 400 × 300 canvas whose drawing holds group G (A, a block at 40–80, inside it)
/// and B (a block at 200–240 across, 150–190 down), a rig on the row with B1 laid from (50, 60) to
/// (150, 60) and B2 from (250, 200) to (350, 200), B2 selected.
fn bound() -> Editor {
    let mut p = Project::new("t", 400, 300, 12);
    let g = p.new_layer_group("G");
    let mut a = p.new_drawing_layer("A");
    a.depth = 1;
    a.pixels.paste(40, 40, 40, 40, &[255; 40 * 40 * 4]);
    let mut b = p.new_drawing_layer("B");
    b.pixels.paste(200, 150, 40, 40, &[255; 40 * 40 * 4]);
    let d = &mut p.scenes[0].layers[0].drawings[0];
    d.layers = vec![g, a, b];
    d.settle_groups();
    let mut e = Editor::new(p);
    e.set_viewport(Viewport { width: 500.0, height: 400.0, density: 1.0, insets: [0.0; 4] });
    assert!(e.add_effect(true, effects::BONES));
    lay(&mut e, (50.0, 60.0), (150.0, 60.0));
    e.select_bone(None);
    lay(&mut e, (250.0, 200.0), (350.0, 200.0));
    e
}

/// A press from canvas point `from` through its middle to `to`.
fn lay(e: &mut Editor, from: (f32, f32), to: (f32, f32)) {
    let v = e.view().to_screen();
    let at = |(x, y): (f32, f32)| v.apply(Vec2::new(x, y));
    assert!(e.stroke_begin(at(from), 1.0));
    e.stroke_to(at(((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0)), 1.0);
    e.stroke_to(at(to), 1.0);
    e.stroke_end();
}

/// A tap at canvas point `(x, y)`.
fn tap(e: &mut Editor, x: f32, y: f32) {
    let at = e.view().to_screen().apply(Vec2::new(x, y));
    assert!(e.stroke_begin(at, 1.0));
    e.stroke_end();
}

fn ids(e: &Editor) -> (Id, Id, Id, Id) {
    let row = &e.project.scenes[0].layers[0];
    let d = &row.drawings[0];
    (row.id, d.layers[0].id, d.layers[1].id, d.layers[2].id)
}

fn uuid(e: &Editor, id: Id) -> String {
    e.project.file.uuid(Kind::Object, id)
}

fn bound_to(e: &Editor, bone: usize) -> Vec<String> {
    let EffectKind::Bones(rig) = &e.project.scenes[0].layers[0].effects[0].kind else { panic!("no rig") };
    rig.bones[bone].bound_layers.clone()
}

/// The page's rows: name, depth, holds, row, state.
fn rows(e: &Editor) -> Vec<(String, u32, bool, bool, BindingState)> {
    e.bone_bindings_page().unwrap().rows.into_iter().map(|r| (r.name, r.depth, r.holds, r.row, r.state)).collect()
}

fn row(
    name: &str,
    depth: u32,
    holds: bool,
    is_row: bool,
    state: BindingState,
) -> (String, u32, bool, bool, BindingState) {
    (name.to_owned(), depth, holds, is_row, state)
}

#[test]
fn the_cards_offer_the_bindings_page_only_for_a_rig_on_a_group_or_a_row() {
    let e = bound();
    let has = |e: &Editor, row: bool| {
        e.effect_cards(row).iter().flat_map(|c| &c.rows).any(|r| r.control == EffectControl::BoneBindings)
    };
    assert!(has(&e, true));
    // it sits between Edit Bone Hierarchy and Vector Skinning Mode, a card of its own
    let cards = e.effect_cards(true);
    let at = |c: EffectControl| cards.iter().position(|k| k.rows.iter().any(|r| r.control == c)).unwrap();
    assert_eq!(at(EffectControl::BoneBindings), at(EffectControl::BoneHierarchy) + 1);
    assert_eq!(at(EffectControl::BoneVectorSkinning), at(EffectControl::BoneBindings) + 1);
    // a rig on a pixel layer: no page, and the bone menu has no Edit Bone Binding
    let mut e = Editor::new(Project::new("t", 400, 300, 12));
    e.set_viewport(Viewport { width: 500.0, height: 400.0, density: 1.0, insets: [0.0; 4] });
    assert!(e.add_effect(false, effects::BONES));
    lay(&mut e, (50.0, 60.0), (150.0, 60.0));
    assert!(!has(&e, false));
    e.open_bone_bindings();
    assert!(e.bone_bindings_page().is_none());
    tap(&mut e, 100.0, 60.0);
    let labels: Vec<String> = e.transform_menu().unwrap().groups.concat().into_iter().map(|i| i.label).collect();
    assert!(!labels.iter().any(|l| l.contains("Binding")), "{labels:?}");
}

#[test]
fn the_page_lists_the_rigs_layer_and_what_it_holds_with_how_the_bone_stands() {
    use BindingState::{Bound, Free, Pulled};
    let mut e = bound();
    let (r, g, a, b) = ids(&e);
    e.open_bone_bindings();
    let page = e.bone_bindings_page().unwrap();
    assert_eq!(page.bone.as_deref(), Some("B2"));
    assert!(page.reset);
    // nothing bound: every bone bends everything
    assert_eq!(
        rows(&e),
        vec![
            row("Layer 1", 0, true, true, Pulled),
            row("G", 1, true, false, Pulled),
            row("A", 2, false, false, Pulled),
            row("B", 1, false, false, Pulled),
        ]
    );
    // A bound to B2: B2 bends A alone (and leaves G, B and the row to B1)
    assert!(e.toggle_bone_binding(a));
    assert_eq!(bound_to(&e, 1), vec![uuid(&e, a)]);
    let states = |e: &Editor| rows(e).into_iter().map(|r| r.4).collect::<Vec<_>>();
    assert_eq!(states(&e), vec![Free, Free, Bound, Free]);
    // one undo step
    e.undo();
    assert_eq!(states(&e), vec![Pulled; 4]);
    e.redo();
    // G bound too: A through it as well as itself; let A go and it is still bent, through G
    assert!(e.toggle_bone_binding(g));
    assert_eq!(states(&e), vec![Free, Bound, Bound, Free]);
    assert!(e.toggle_bone_binding(a));
    assert_eq!(states(&e), vec![Free, Bound, Pulled, Free]);
    assert_eq!(bound_to(&e, 1), vec![uuid(&e, g)]);
    // the row bound: everything on it
    assert!(e.toggle_bone_binding(r));
    assert_eq!(states(&e), vec![Bound, Bound, Pulled, Pulled]);
    // B1, bound to nothing while B2 is: bends nothing that B2 is bound to round it
    e.select_bone(Some(0));
    assert_eq!(states(&e), vec![Free; 4]);
    e.select_bone(Some(1));
    // the page's folding (its own): G folded hides A
    e.fold_bone_binding_row(g, true);
    let names: Vec<String> = rows(&e).into_iter().map(|r| r.0).collect();
    assert_eq!(names, ["Layer 1", "G", "B"]);
    assert!(e.bone_bindings_page().unwrap().rows[1].folded);
    assert!(e.current_drawing().unwrap().layers[0].group.is_some_and(|g| !g.collapsed));
    e.fold_bone_binding_row(g, false);
    // Reset: everything let go, one undo step
    assert!(e.reset_bone_bindings());
    assert!(bound_to(&e, 1).is_empty());
    assert_eq!(states(&e), vec![Pulled; 4]);
    e.undo();
    assert_eq!(bound_to(&e, 1).len(), 2);
    // no bone selected: the page asks for one, no rows, Reset off
    e.select_bone(None);
    let page = e.bone_bindings_page().unwrap();
    assert_eq!((page.bone, page.reset, page.rows.len()), (None, false, 0));
    assert_eq!(page.prompt, PICK_A_BONE);
    assert!(!e.toggle_bone_binding(b));
    // closed: gone
    e.close_bone_bindings();
    assert!(e.bone_bindings_page().is_none());
}

#[test]
fn while_the_page_is_open_the_canvas_outlines_the_bones_bound_layers() {
    let mut e = bound();
    let (_, _, a, b) = ids(&e);
    assert!(e.toggle_bone_binding(a));
    assert!(e.toggle_bone_binding(b));
    let outlines = |e: &Editor| e.bone_gizmo().unwrap().outlines;
    assert!(outlines(&e).is_empty());
    e.open_bone_bindings();
    let o = outlines(&e);
    assert_eq!(o.len(), 2);
    // each tinted inside at a tenth of its colour
    assert_eq!(e.bone_gizmo().unwrap().outline_tint, 0.1);
    assert!(o.iter().all(|l| l.colour == BOUND_OUTLINE && l.points.len() == 5));
    // A's box on the screen: its block 40 to 80
    let v = e.view().to_screen();
    let corner = v.apply(Vec2::new(40.0, 40.0));
    let far = v.apply(Vec2::new(80.0, 80.0));
    let first = &o[0].points;
    assert!((first[0].x - corner.x).abs() < 1e-3 && (first[0].y - corner.y).abs() < 1e-3);
    assert!((first[2].x - far.x).abs() < 1e-3 && (first[2].y - far.y).abs() < 1e-3);
    e.close_bone_bindings();
    assert!(outlines(&e).is_empty());
}

#[test]
fn edit_bone_binding_picks_a_layer_on_the_canvas_and_binds_it_from_its_menu() {
    let mut e = bound();
    let (r, _, a, b) = ids(&e);
    e.pick_bone_mode(BoneMode::Transform);
    // the selected bone's menu: Edit Bone Binding (no Reset while nothing is bound)
    tap(&mut e, 300.0, 200.0);
    let labels: Vec<String> = e.transform_menu().unwrap().groups.concat().into_iter().map(|i| i.label).collect();
    assert!(labels.contains(&"Edit Bone Binding".to_owned()) && !labels.contains(&"Reset Bone Binding".to_owned()));
    assert!(e.transform_action(TransformAction::BoneEditBinding));
    // only the bone being bound shows
    let g = e.bone_gizmo().unwrap();
    assert_eq!(g.bones.len(), 1);
    assert!(g.bones[0].selected);
    // a drag changes nothing
    let before = e.project.clone();
    lay(&mut e, (250.0, 200.0), (300.0, 250.0));
    assert_eq!(e.project, before);
    // a tap on A picks it: its name shown, its box outlined
    tap(&mut e, 60.0, 60.0);
    assert_eq!(e.take_notice().as_deref(), Some("A"));
    let o = e.bone_gizmo().unwrap().outlines;
    assert_eq!(o.len(), 1);
    assert_eq!(o[0].colour, PICKED_OUTLINE);
    assert!(e.transform_menu().is_none());
    // a tap on it again: the menu (a rig on the row binds the row too)
    tap(&mut e, 60.0, 60.0);
    let m = e.transform_menu().unwrap();
    let labels: Vec<String> = m.groups.concat().into_iter().map(|i| i.label).collect();
    assert_eq!(labels, ["Bind Animation Layer to Bone", "Bind Drawing Layer to Bone", "Cancel"]);
    assert_eq!(m.width, 320.0);
    assert!(e.transform_action(TransformAction::BoneBindLayer));
    assert_eq!(bound_to(&e, 1), vec![uuid(&e, a)]);
    // that ends it: every bone shows again
    assert_eq!(e.bone_gizmo().unwrap().bones.len(), 2);
    // again: the row this time, then A let go
    tap(&mut e, 300.0, 200.0);
    assert!(e.transform_action(TransformAction::BoneEditBinding));
    tap(&mut e, 60.0, 60.0);
    tap(&mut e, 60.0, 60.0);
    let labels: Vec<String> = e.transform_menu().unwrap().groups.concat().into_iter().map(|i| i.label).collect();
    assert_eq!(labels[1], "Unbind Drawing Layer from Bone");
    assert!(e.transform_action(TransformAction::BoneBindRow));
    assert_eq!(bound_to(&e, 1), vec![uuid(&e, a), uuid(&e, r)]);
    // the bound layers outlined in the bone's colour while picking, the picked one in blue
    tap(&mut e, 300.0, 200.0);
    assert!(e.transform_action(TransformAction::BoneEditBinding));
    tap(&mut e, 220.0, 170.0);
    let colours: Vec<u32> = e.bone_gizmo().unwrap().outlines.iter().map(|o| o.colour).collect();
    assert_eq!(colours, [PICKED_OUTLINE, BOUND_OUTLINE, BOUND_OUTLINE]);
    // a tap on nothing lets the pick go; Cancel ends it, nothing changed
    tap(&mut e, 380.0, 20.0);
    assert_eq!(e.bone_gizmo().unwrap().outlines.len(), 2);
    tap(&mut e, 220.0, 170.0);
    tap(&mut e, 220.0, 170.0);
    let before = e.project.clone();
    assert!(!e.transform_action(TransformAction::BoneBindCancel));
    assert_eq!(e.project, before);
    assert!(!e.binding_on_canvas());
    let _ = b;
    // Reset Bone Binding from the menu lets everything go
    tap(&mut e, 300.0, 200.0);
    assert!(e.transform_action(TransformAction::BoneResetBinding));
    assert!(bound_to(&e, 1).is_empty());
}

#[test]
fn a_bone_bound_to_one_layer_leaves_the_others_on_the_canvas() {
    // B2 bound to B and turned: A (pulled by B1 alone, at rest) isn't bent; B is
    let mut e = bound();
    let (_, _, a, b) = ids(&e);
    assert!(e.toggle_bone_binding(b));
    e.pick_bone_mode(BoneMode::Transform);
    e.set_keyframe_mode(true);
    lay(&mut e, (345.0, 200.0), (330.0, 240.0));
    let _ = e.render_frame();
    assert!(e.effects.get(a).is_none());
    assert!(e.effects.get(b).is_some());
}

#[test]
fn the_pages_drawing_layers_show_their_thumbnails_and_its_rows_none() {
    let mut e = bound();
    let (r, g, a, b) = ids(&e);
    e.open_bone_bindings();
    let page = e.bone_bindings_page().unwrap();
    let thumb = |id: Id| page.rows.iter().find(|x| x.id == id).unwrap().thumbnail;
    assert_eq!(thumb(r), None);
    assert!(thumb(g).is_some() && thumb(a).is_some() && thumb(b).is_some());
    // each layer's thumbnail is what it holds fitted whole: A's block (40 to 80 of 400 × 300) and
    // B's (200 to 240) each fill theirs
    let side = 40;
    let px = e.bone_binding_thumbnail(a, side, side).unwrap();
    assert_eq!(px.len(), (side * side * 4) as usize);
    let alpha_at = |px: &[u8], x: u32, y: u32| px[((y * side + x) * 4 + 3) as usize];
    assert!(alpha_at(&px, 2, 2) > 0 && alpha_at(&px, 20, 20) > 0 && alpha_at(&px, 37, 37) > 0, "A's block");
    assert!(alpha_at(&e.bone_binding_thumbnail(b, side, side).unwrap(), 20, 20) > 0);
    // the group's shows what it holds (A)
    let gp = e.bone_binding_thumbnail(g, side, side).unwrap();
    assert!(alpha_at(&gp, 20, 20) > 0);
    // a row (and an unknown id) has none
    assert!(e.bone_binding_thumbnail(r, side, side).is_none());
    // painted again: the row's thumbnail number changes
    let before = thumb(b);
    e.current_drawing_mut().unwrap().layers[2].pixels.paste(10, 10, 4, 4, &[255; 64]);
    let after = e.bone_bindings_page().unwrap().rows.iter().find(|x| x.id == b).unwrap().thumbnail;
    assert_ne!(before, after);
}
