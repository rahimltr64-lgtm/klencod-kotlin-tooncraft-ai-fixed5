use tooncraft_engine::bones::{Bones, DEFAULT_LIMIT, NONE, VectorSkinning};
use tooncraft_engine::effects;
use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::project::Project;

use super::*;
use crate::editor::reorder::{HOLD_SECONDS, LayerList};
use crate::editor::{EffectRow, Viewport};

/// An editor over a 400 × 300 canvas shown at its own size, a rig added to the drawing layer (the
/// bone tool in hand).
fn rigged() -> Editor {
    let mut e = Editor::new(Project::new("t", 400, 300, 12));
    e.set_viewport(Viewport { width: 500.0, height: 400.0, density: 1.0, insets: [0.0; 4] });
    assert!(e.add_effect(false, effects::BONES));
    e
}

fn to_screen(e: &Editor) -> Affine {
    e.drawing_layer_world(0).unwrap().then(e.view().to_screen())
}

/// A press through `points` (the layer's pixels).
fn drag(e: &mut Editor, points: &[(f32, f32)]) {
    let m = to_screen(e);
    let at = |&(x, y): &(f32, f32)| m.apply(Vec2::new(x, y));
    let mut it = points.iter();
    let first = it.next().unwrap();
    assert!(e.stroke_begin(at(first), 1.0));
    for p in it {
        e.stroke_to(at(p), 1.0);
    }
    e.stroke_end();
}

/// A chain laid along x: B1 (100 to 200), B2 on its tail (to 280), B3 on B2's tail (to 340); B3
/// selected.
fn chain() -> Editor {
    let mut e = rigged();
    drag(&mut e, &[(100.0, 100.0), (150.0, 100.0), (200.0, 100.0)]);
    drag(&mut e, &[(201.0, 101.0), (240.0, 100.0), (280.0, 100.0)]);
    drag(&mut e, &[(281.0, 100.0), (310.0, 100.0), (340.0, 100.0)]);
    e
}

fn rig(e: &Editor) -> Bones {
    let host = e.rig_host().unwrap();
    e.rig_of_host(host).unwrap().0.clone()
}

fn titles(e: &Editor) -> Vec<String> {
    e.effect_cards(false).into_iter().map(|c| c.title).collect()
}

/// The row of control `c` in the cards shown.
fn find(e: &Editor, c: EffectControl) -> Option<EffectRow> {
    e.effect_cards(false).into_iter().flat_map(|card| card.rows).find(|r| r.control == c)
}

fn rig_id(e: &Editor) -> Id {
    e.rig_host().unwrap().effect
}

#[test]
fn the_rigs_cards_show_with_the_bone_tool_and_the_bones_with_one_selected() {
    let mut e = rigged();
    // no bone yet: the hierarchy's row and the vector handles' mode, each a card of its own
    assert_eq!(titles(&e), ["", ""]);
    let link = find(&e, EffectControl::BoneHierarchy).unwrap();
    assert_eq!((link.label.as_str(), link.kind, link.height), ("Edit Bone Hierarchy", EffectRowKind::Link, 47.0));
    let mode = find(&e, EffectControl::BoneVectorSkinning).unwrap();
    let options = vec!["Smooth".to_owned(), "Localized".to_owned(), "Smooth (Legacy)".to_owned()];
    assert_eq!(mode.kind, EffectRowKind::Choice { options, chosen: 0 });
    // a bone laid (and selected): its Bone and Constraints cards first
    drag(&mut e, &[(100.0, 100.0), (150.0, 100.0), (200.0, 100.0)]);
    assert_eq!(titles(&e), ["Bone", "Constraints", "", ""]);
    let cards = e.effect_cards(false);
    let labels = |k: usize| cards[k].rows.iter().map(|r| r.label.clone()).collect::<Vec<_>>();
    assert_eq!(labels(0), ["Name", "Strength"]);
    assert_eq!(
        labels(1),
        ["Rotation Limits", "Independent Rotation", "IK Target", "Ignored by IK", "Max IK Stretching"]
    );
    assert_eq!(cards[0].rows[0].kind, EffectRowKind::Text { text: "B1".into(), editable: true });
    assert!(
        matches!(&cards[0].rows[1].kind, EffectRowKind::Slider { value, min, max, text, .. } if (*value, *min, *max, text.as_str()) == (1.0, 0.0, 5.0, "1"))
    );
    assert!(
        matches!(&cards[1].rows[4].kind, EffectRowKind::Slider { value, min, max, text, .. } if (*value, *min, *max, text.as_str()) == (1.0, 1.0, 5.0, "100%"))
    );
    assert_eq!(cards[1].rows[2].kind, EffectRowKind::Choice { options: vec!["None".into()], chosen: 0 });
    assert!(cards.iter().all(|c| c.id == rig_id(&e)));
    // the bone let go: its cards go
    e.select_bone(None);
    assert_eq!(titles(&e), ["", ""]);
    // another tool in hand: none at all, and the drawing layer's tab shows nothing of the rig
    e.select_bone(Some(0));
    e.tool = Tool::Pointer;
    assert!(e.effect_cards(false).is_empty());
    assert!(e.effect_cards(true).is_empty());
}

#[test]
fn each_change_on_the_cards_is_one_undo_step() {
    let mut e = rigged();
    drag(&mut e, &[(100.0, 100.0), (150.0, 100.0), (200.0, 100.0)]);
    let id = rig_id(&e);
    // the name
    assert!(e.set_effect_text(false, id, EffectControl::BoneName, "Arm"));
    assert_eq!(rig(&e).bones[0].name, "Arm");
    assert!(!e.set_effect_text(false, id, EffectControl::BoneName, "Arm"));
    e.undo();
    assert_eq!(rig(&e).bones[0].name, "B1");
    // the strength: kept from 0 to 5, a slider's moves one step
    assert!(e.set_effect_number(false, id, EffectControl::BoneStrength, 2.5));
    assert!(e.set_effect_number(false, id, EffectControl::BoneStrength, 9.0));
    assert_eq!(rig(&e).bones[0].strength, 5.0);
    assert!(
        matches!(find(&e, EffectControl::BoneStrength).unwrap().kind, EffectRowKind::Slider { ref text, .. } if text == "5")
    );
    e.undo();
    assert_eq!(rig(&e).bones[0].strength, 1.0);
    // rotation limits: on at 60° either way, with their row of fields; typed in degrees
    assert!(e.set_effect_flag(false, id, EffectControl::BoneRotationLimits, true));
    assert_eq!(rig(&e).bones[0].constraints.limits, Some((-DEFAULT_LIMIT, DEFAULT_LIMIT)));
    let EffectRowKind::Fields { fields } = find(&e, EffectControl::BoneMinRotation).unwrap().kind else { panic!() };
    let texts: Vec<(&str, &str)> = fields.iter().map(|f| (f.label.as_str(), f.text.as_str())).collect();
    assert_eq!(texts, [("Min", "-60°"), ("Max", "60°")]);
    assert!((fields[0].value + 60.0).abs() < 1e-3);
    assert!(e.set_effect_number(false, id, EffectControl::BoneMaxRotation, 90.0));
    let (lo, hi) = rig(&e).bones[0].constraints.limits.unwrap();
    assert!((lo + DEFAULT_LIMIT).abs() < 1e-6 && (hi - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
    e.undo();
    assert_eq!(rig(&e).bones[0].constraints.limits, Some((-DEFAULT_LIMIT, DEFAULT_LIMIT)));
    assert!(e.set_effect_flag(false, id, EffectControl::BoneRotationLimits, false));
    assert_eq!(rig(&e).bones[0].constraints.limits, None);
    assert!(find(&e, EffectControl::BoneMinRotation).is_none());
    // and typed with the limits off: nothing
    assert!(!e.set_effect_number(false, id, EffectControl::BoneMinRotation, 10.0));
    e.undo();
    e.undo();
    assert_eq!(rig(&e).bones[0].constraints.limits, None);
    // the switches
    assert!(e.set_effect_flag(false, id, EffectControl::BoneIndependentRotation, true));
    assert!(e.set_effect_flag(false, id, EffectControl::BoneIgnoredByIk, true));
    assert!(!e.set_effect_flag(false, id, EffectControl::BoneIgnoredByIk, true));
    let c = rig(&e).bones[0].constraints.clone();
    assert!(c.independent_rotation && c.ignored_by_ik);
    e.undo();
    assert!(!rig(&e).bones[0].constraints.ignored_by_ik && rig(&e).bones[0].constraints.independent_rotation);
    // Max IK Stretching: 1 to 5 times, shown as a share
    assert!(e.set_effect_number(false, id, EffectControl::BoneMaxIkStretching, 2.5));
    assert!(
        matches!(find(&e, EffectControl::BoneMaxIkStretching).unwrap().kind, EffectRowKind::Slider { ref text, .. } if text == "250%")
    );
    assert!(e.set_effect_number(false, id, EffectControl::BoneMaxIkStretching, 0.2));
    assert_eq!(rig(&e).bones[0].constraints.max_ik_stretching, 1.0);
    // the vector handles' mode
    assert!(e.choose_effect_option(false, id, EffectControl::BoneVectorSkinning, 2));
    assert_eq!(rig(&e).vector_skinning, VectorSkinning::SmoothLegacy);
    assert!(!e.choose_effect_option(false, id, EffectControl::BoneVectorSkinning, 3));
    e.undo();
    assert_eq!(rig(&e).vector_skinning, VectorSkinning::Smooth);
}

#[test]
fn the_ik_target_list_offers_none_and_every_other_bone() {
    let mut e = chain();
    let id = rig_id(&e);
    // B3 selected: None, B1, B2
    let EffectRowKind::Choice { options, chosen } = find(&e, EffectControl::BoneIkTarget).unwrap().kind else {
        panic!()
    };
    assert_eq!((options, chosen), (vec!["None".to_owned(), "B1".into(), "B2".into()], 0));
    assert!(e.choose_effect_option(false, id, EffectControl::BoneIkTarget, 1));
    assert_eq!(rig(&e).bones[2].constraints.ik_target, 0);
    // B2's list skips B2 itself
    e.select_bone(Some(1));
    assert!(e.choose_effect_option(false, id, EffectControl::BoneIkTarget, 2));
    assert_eq!(rig(&e).bones[1].constraints.ik_target, 2);
    assert!(matches!(find(&e, EffectControl::BoneIkTarget).unwrap().kind, EffectRowKind::Choice { chosen: 2, .. }));
    assert!(!e.choose_effect_option(false, id, EffectControl::BoneIkTarget, 3));
    assert!(e.choose_effect_option(false, id, EffectControl::BoneIkTarget, 0));
    assert_eq!(rig(&e).bones[1].constraints.ik_target, NONE);
    e.undo();
    assert_eq!(rig(&e).bones[1].constraints.ik_target, 2);
}

#[test]
fn a_target_under_its_own_chain_brings_the_warning_naming_it() {
    let mut e = chain();
    let id = rig_id(&e);
    assert!(find(&e, EffectControl::BoneFeedbackLoop).is_none());
    // B3 reaching for B2, which its chain (B1 to B3) moves
    assert!(e.choose_effect_option(false, id, EffectControl::BoneIkTarget, 2));
    assert_eq!(titles(&e)[0], "Warning ⚠️");
    let card = &e.effect_cards(false)[0];
    assert_eq!(
        card.rows[0],
        EffectRow {
            control: EffectControl::BoneFeedbackLoop,
            label: "IK Feedback Loop".into(),
            kind: EffectRowKind::Button { fill: WARNING_FILL, ink: WARNING_INK },
            height: 50.0,
        }
    );
    assert_eq!(card.rows[1].kind, EffectRowKind::Text { text: "B2".into(), editable: false });
    // the warning stands whatever bone is selected
    e.select_bone(None);
    assert_eq!(titles(&e), ["Warning ⚠️", "", ""]);
    // its button says what it means over the canvas
    assert!(e.press_effect_button(false, id, EffectControl::BoneFeedbackLoop));
    assert_eq!(e.take_notice().as_deref(), Some(FEEDBACK_NOTICE));
    // a loose target: no warning
    e.select_bone(Some(2));
    assert!(e.choose_effect_option(false, id, EffectControl::BoneIkTarget, 0));
    assert!(find(&e, EffectControl::BoneFeedbackLoop).is_none());
    // six bones, each one's own child reaching for it: four named, then a trail
    let host = e.rig_host().unwrap();
    e.edit_rig(host, |rig, _| {
        rig.bones.clear();
        for k in 0..12 {
            let parent = if k % 2 == 1 { (k - 1) as i64 } else { NONE };
            let mut b = tooncraft_engine::bones::Bone::new(&format!("T{k}"), parent, Vec2::new(k as f32 * 10.0, 0.0));
            b.length = 5.0;
            if k % 2 == 1 {
                b.constraints.ik_target = (k - 1) as i64;
            }
            rig.bones.push(b);
        }
        true
    });
    let named = find(&e, EffectControl::BoneAffectedTargets).unwrap().kind;
    assert_eq!(named, EffectRowKind::Text { text: "T0, T2, T4, T6, …".into(), editable: false });
}

#[test]
fn the_hierarchy_page_lists_the_bones_nested_and_a_tap_selects_one() {
    let mut e = chain();
    let rows: Vec<(String, u32, bool)> =
        e.bone_hierarchy().into_iter().map(|r| (r.name, r.depth, r.selected)).collect();
    assert_eq!(rows, [("B1".into(), 0, false), ("B2".into(), 1, false), ("B3".into(), 2, true)]);
    e.select_hierarchy_bone(0);
    assert_eq!(e.selected_bone(), Some(0));
    assert_eq!(titles(&e)[0], "Bone");
    assert!(
        matches!(find(&e, EffectControl::BoneName).unwrap().kind, EffectRowKind::Text { ref text, .. } if text == "B1")
    );
    // past the end: nothing
    e.select_hierarchy_bone(7);
    assert_eq!(e.selected_bone(), Some(0));
}

/// A press on row `index` of the hierarchy page held, dragged to `y` (from the list's top) and let
/// go.
fn drag_row(e: &mut Editor, index: usize, y: f32) {
    let at = Vec2::new(100.0, index as f32 * 50.0 + 25.0);
    assert!(e.list_press(LayerList::Bones, index, at, 300.0, 400.0, 0.0));
    let t = HOLD_SECONDS + 0.1;
    e.list_move(at, t);
    e.list_move(at + Vec2::new(0.0, 6.0), t);
    e.list_move(Vec2::new(100.0, y), t + 0.1);
    assert!(!e.list_release(t + 0.2));
}

#[test]
fn a_bone_dragged_on_the_hierarchy_page_moves_with_those_under_it_as_one_step() {
    let mut e = chain();
    let before = tooncraft_engine::bones::pose::Pose::rest(&rig(&e)).rest;
    // B2 (with B3 under it) dragged below the list: last at the top level
    drag_row(&mut e, 1, 390.0);
    let r = rig(&e);
    let family: Vec<(&str, i64)> = r.bones.iter().map(|b| (b.name.as_str(), b.parent)).collect();
    assert_eq!(family, [("B1", NONE), ("B2", NONE), ("B3", 1)]);
    // resting where they rested, B3 still selected
    let after = tooncraft_engine::bones::pose::Pose::rest(&r).rest;
    for (a, b) in before.iter().zip(&after) {
        assert!(a.head.distance(b.head) < 1e-3 && a.tail().distance(b.tail()) < 1e-3);
    }
    assert_eq!(e.selected_bone(), Some(2));
    let rows: Vec<u32> = e.bone_hierarchy().into_iter().map(|r| r.depth).collect();
    assert_eq!(rows, [0, 0, 1]);
    // B3 dropped on B1's middle: under B1, first; the rig in the page's order
    drag_row(&mut e, 2, 25.0);
    let r = rig(&e);
    let family: Vec<(&str, i64)> = r.bones.iter().map(|b| (b.name.as_str(), b.parent)).collect();
    assert_eq!(family, [("B1", NONE), ("B3", 0), ("B2", NONE)]);
    assert_eq!(e.selected_bone(), Some(1));
    // each drop one undo step
    e.undo();
    assert_eq!(rig(&e).bones.iter().map(|b| b.parent).collect::<Vec<_>>(), [NONE, NONE, 1]);
    e.undo();
    assert_eq!(rig(&e).bones.iter().map(|b| b.parent).collect::<Vec<_>>(), [NONE, 0, 1]);
    // a sideways press before the lift doesn't swipe a bone's row
    assert!(e.list_press(LayerList::Bones, 0, Vec2::new(100.0, 25.0), 300.0, 400.0, 0.0));
    e.list_move(Vec2::new(160.0, 26.0), 0.1);
    let view = e.list_drag(0.2);
    assert!(view.is_none_or(|v| v.swipe == 0.0));
    e.list_cancel(0.3);
}
