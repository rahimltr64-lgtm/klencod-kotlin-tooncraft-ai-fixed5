use tooncraft_engine::effects;
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::project::Project;

use super::*;
use crate::editor::clipboard::Copied;
use crate::editor::effect_menu::EffectAction;

/// An editor whose drawing has two layers, the top one carrying a Gaussian Blur, Adjustments and
/// a Stroke (top to bottom), the blur selected.
fn editor() -> Editor {
    let mut e = Editor::new(Project::new("fx", 40, 20, 24));
    assert!(e.add_drawing_layer());
    e.select_drawing_layer(0);
    for kind in [effects::GAUSSIAN_BLUR, effects::ADJUSTMENTS, effects::STROKE] {
        assert!(e.add_effect(false, kind));
    }
    let blur = e.effects(false)[0].id;
    e.select_effect(Some(blur));
    e
}

fn names(e: &Editor) -> Vec<String> {
    e.effects(false).iter().map(|x| x.name.clone()).collect()
}

fn beside(e: &Editor) -> Vec<String> {
    e.effects(false).iter().filter(|x| x.secondary).map(|x| x.name.clone()).collect()
}

fn selected(e: &Editor) -> Vec<String> {
    e.effects(false).iter().filter(|x| x.selected).map(|x| x.name.clone()).collect()
}

/// Swipes effect row `index` (in a list 300 wide) by `dx` across, let go at `t`.
fn swipe(e: &mut Editor, index: usize, dx: f32, t: f64) {
    let y = 40.0 * index as f32 + 20.0;
    assert!(e.list_press(LayerList::Effects, index, Vec2::new(150.0, y), 300.0, 400.0, t));
    for k in 1..=4 {
        e.list_move(Vec2::new(150.0 + dx * k as f32 / 4.0, y), t + 0.01 * k as f64);
    }
    e.list_release(t + 0.05);
}

#[test]
fn effects_swiped_right_join_the_selected_one_and_leave_it_again() {
    let mut e = editor();
    swipe(&mut e, 2, 80.0, 0.0);
    assert_eq!(beside(&e), ["Stroke"]);
    assert_eq!(selected(&e), ["Gaussian Blur"]);
    swipe(&mut e, 1, 80.0, 1.0);
    assert_eq!(beside(&e), ["Adjustments", "Stroke"]);
    // swiped again it leaves them
    swipe(&mut e, 2, 80.0, 2.0);
    assert_eq!(beside(&e), ["Adjustments"]);
    // a tap selects one alone
    assert!(e.list_press(LayerList::Effects, 2, Vec2::new(150.0, 100.0), 300.0, 400.0, 3.0));
    assert!(e.list_release(3.05));
    let stroke = e.effects(false)[2].id;
    e.select_effect(Some(stroke));
    assert!(beside(&e).is_empty());
    // the row's tab has a list of its own
    assert!(e.nest_of(LayerList::RowEffects).is_empty());
}

#[test]
fn swiping_the_selected_effect_hands_it_on_or_lets_it_go() {
    // alone: deselected (the card then shows no effect's settings)
    let mut e = editor();
    swipe(&mut e, 0, 80.0, 0.0);
    assert!(selected(&e).is_empty() && !e.effect_picked(false));
    // with none selected the swiped one is the selected one
    swipe(&mut e, 1, 80.0, 1.0);
    assert_eq!(selected(&e), ["Adjustments"]);
    assert!(beside(&e).is_empty());
    // with others beside it: the topmost of them takes over, the rest dropped
    swipe(&mut e, 2, 80.0, 2.0);
    swipe(&mut e, 0, 80.0, 3.0);
    assert_eq!(beside(&e), ["Gaussian Blur", "Stroke"]);
    swipe(&mut e, 1, 80.0, 4.0);
    assert_eq!(selected(&e), ["Gaussian Blur"]);
    assert!(beside(&e).is_empty());
}

#[test]
fn copy_and_delete_take_the_effects_selected_beside_and_paste_lands_them_on_another_layer() {
    let mut e = editor();
    swipe(&mut e, 2, 80.0, 0.0);
    assert!(e.effect_action(false, EffectAction::Copy));
    let copied: Vec<String> = match &e.clipboard {
        Some(Copied::Effects(l)) => l.iter().map(|x| x.name.clone()).collect(),
        _ => Vec::new(),
    };
    // in the list's order, the selected one first here because it is the top one
    assert_eq!(copied, ["Gaussian Blur", "Stroke"]);
    // pasted on the other layer, both land, with new ids
    e.select_drawing_layer(1);
    assert!(e.effect_action(false, EffectAction::Paste));
    assert_eq!(names(&e), ["Gaussian Blur", "Stroke"]);
    let ids: Vec<Id> = e.effects(false).iter().map(|x| x.id).collect();
    e.select_drawing_layer(0);
    assert!(e.effects(false).iter().all(|x| !ids.contains(&x.id)));
    // Delete takes both, as one undo step
    let blur = e.effects(false)[0].id;
    e.select_effect(Some(blur));
    swipe(&mut e, 2, 80.0, 1.0);
    assert!(e.effect_action(false, EffectAction::Delete));
    assert_eq!(names(&e), ["Adjustments"]);
    assert!(e.undo());
    assert_eq!(names(&e), ["Gaussian Blur", "Adjustments", "Stroke"]);
    // Deselect drops them all
    let blur = e.effects(false)[0].id;
    e.select_effect(Some(blur));
    swipe(&mut e, 1, 80.0, 2.0);
    assert!(e.effect_action(false, EffectAction::Deselect));
    assert!(selected(&e).is_empty() && beside(&e).is_empty());
}

#[test]
fn an_effect_swiped_left_uncovers_delete_for_it_alone() {
    let mut e = editor();
    swipe(&mut e, 2, 80.0, 0.0);
    swipe(&mut e, 1, -150.0, 1.0);
    let v = e.swipe_view(1.5);
    assert_eq!(
        v.as_ref().map(|v| v.buttons.iter().map(|b| b.title.clone()).collect::<Vec<_>>()),
        Some(vec!["Delete".to_owned()])
    );
    assert_eq!(v.as_ref().map(|v| v.index), Some(1));
    // a press on Delete deletes that effect alone; those selected are let go
    assert!(!e.list_press(LayerList::Effects, 1, Vec2::new(280.0, 60.0), 300.0, 400.0, 2.0));
    assert_eq!(names(&e), ["Gaussian Blur", "Stroke"]);
    assert_eq!(selected(&e), ["Gaussian Blur"]);
    assert!(beside(&e).is_empty());
    assert!(e.undo());
    assert_eq!(names(&e).len(), 3);
}

#[test]
fn effects_dragged_move_and_the_selected_ones_land_together() {
    let mut e = editor();
    // the bottom one dragged to the top
    let stroke = e.effects(false)[2].id;
    let blur = e.effects(false)[0].id;
    assert!(e.move_effects(false, &[stroke], DropOn::Above(blur)));
    assert_eq!(names(&e), ["Stroke", "Gaussian Blur", "Adjustments"]);
    assert!(!e.move_effects(false, &[stroke], DropOn::Above(blur)));
    // held and dragged in the list: the selected blur takes the stroke along to the end
    e.select_effect(Some(blur));
    swipe(&mut e, 0, 80.0, 0.0);
    assert_eq!(beside(&e), ["Stroke"]);
    assert!(e.list_press(LayerList::Effects, 1, Vec2::new(150.0, 60.0), 300.0, 400.0, 1.0));
    e.list_move(Vec2::new(150.0, 60.0), 1.6);
    for k in 1..=6 {
        e.list_move(Vec2::new(150.0, 60.0 + 20.0 * k as f32), 1.6 + 0.02 * k as f64);
    }
    assert!(!e.list_release(1.8));
    assert_eq!(names(&e), ["Adjustments", "Stroke", "Gaussian Blur"]);
    // one undo step brings the order back
    assert!(e.undo());
    assert_eq!(names(&e), ["Stroke", "Gaussian Blur", "Adjustments"]);
}
