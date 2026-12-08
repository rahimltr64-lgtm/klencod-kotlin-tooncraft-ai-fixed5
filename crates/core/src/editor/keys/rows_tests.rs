//! Hiding rows, Show All Properties, Expand and Collapse X and Y, the curves button's alert, a held
//! key's press look, the selection undo brings back, and the rows another effect lets go.

use tooncraft_engine::easing::{EaseKind, Easing};
use tooncraft_engine::effects;
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::keyframes::{KeyValue, Keyframes, OPACITY, POSITION, POSITION_X, POSITION_Y, ROTATION};
use tooncraft_engine::project::Project;

use super::NO_KEY_TO_EASE;
use crate::chrome;
use crate::editor::grid::{KEY_PRESS_SCALE, KEY_RELEASE_SECONDS};
use crate::editor::reorder::{HOLD_SECONDS, ease_out, spring};
use crate::editor::{Editor, GridWindow, KeyRowAction as R, TransformField, Viewport};

const FW: f32 = 40.0;
const WIN: GridWindow = GridWindow { left: 0.0, width: 800.0, height: 400.0 };

/// One row with one painted drawing over frames 1 to 10, keyframe mode on: Opacity keys on frames
/// 1, 4 and 7, Rotation on 1 and 7.
fn editor() -> Editor {
    let mut e = Editor::new(Project::new("t", 200, 100, 24));
    e.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
    let v = e.view().to_screen();
    assert!(e.stroke_begin(v.apply(Vec2::new(50.0, 50.0)), 1.0));
    e.stroke_to(v.apply(Vec2::new(150.0, 50.0)), 1.0);
    e.stroke_end();
    for _ in 0..9 {
        e.extend_drawing();
    }
    e.set_keyframe_mode(true);
    put(&mut e, OPACITY, &[(0, KeyValue::Float(1.0)), (3, KeyValue::Float(0.5)), (6, KeyValue::Float(0.2))]);
    put(&mut e, ROTATION, &[(0, KeyValue::Float(0.0)), (6, KeyValue::Float(2.0))]);
    e
}

fn put(e: &mut Editor, channel: &str, keys: &[(i64, KeyValue)]) {
    let index = e.selected_drawing_layer();
    let l = &mut e.current_drawing_mut().unwrap().layers[index];
    for (f, v) in keys {
        super::key(&mut l.keyframes, channel, *f, v.clone(), &Easing::new(EaseKind::Linear), None);
    }
}

fn layer_keys(e: &Editor) -> Keyframes {
    e.current_drawing().unwrap().layers[e.selected_drawing_layer()].keyframes.clone()
}

fn labels(e: &Editor) -> Vec<String> {
    e.key_rows().into_iter().map(|r| r.label).collect()
}

fn headers(e: &Editor) -> Vec<(usize, String)> {
    e.key_rows().into_iter().enumerate().filter_map(|(i, r)| r.header.map(|h| (i, h))).collect()
}

fn rows(e: &Editor) -> Vec<usize> {
    e.key_rows().iter().enumerate().filter(|(_, r)| r.selected).map(|(i, _)| i).collect()
}

fn selected(e: &Editor) -> Vec<(usize, Vec<u32>)> {
    e.key_rows().into_iter().enumerate().filter(|(_, r)| !r.picked.is_empty()).map(|(i, r)| (i, r.picked)).collect()
}

/// Where scene frame `f` of the property row on line `line` is in the grid (its middle).
fn at(line: usize, f: u32) -> Vec2 {
    Vec2::new(chrome::frame_x(f, FW, 0.0) + FW / 2.0, chrome::TIMELINE_ROW + chrome::KEY_ROW * line as f32 + 15.0)
}

#[test]
fn rows_hide_by_their_cross_or_menu_and_come_back_with_show_all_properties() {
    let mut e = editor();
    assert!(e.add_effect(false, effects::DROP_SHADOW));
    let all = ["Blur Radius", "Color", "Opacity", "Offset", "Position", "Rotation", "Scale", "Opacity"];
    assert_eq!(labels(&e), all);
    assert!(e.key_rows().iter().all(|r| r.closable));
    // Scale selected, then Rotation's cross: Rotation goes, Scale stays selected where it shows now
    assert!(!e.tap_key_row(6));
    assert!(e.hide_key_row(5));
    assert_eq!(labels(&e), ["Blur Radius", "Color", "Opacity", "Offset", "Position", "Scale", "Opacity"]);
    assert_eq!(rows(&e), [5]);
    // hidden twice: nothing more
    let scale = e.key_specs().into_iter().nth(5).unwrap();
    assert!(!e.hide_key_track(scale.row_id, super::KeyTrack { owner: scale.owner, id: ROTATION.into() }));
    // its menu: Hide, Show All Properties (something is hidden), Expand Property Group
    assert!(e.tap_key_row(5));
    assert_eq!(
        e.key_row_menu(),
        vec![vec![R::Hide, R::ShowAllProperties, R::ExpandGroup], vec![R::Copy], vec![R::DeleteKeyframes]]
    );
    assert!(e.key_row_action(R::Hide));
    assert_eq!(labels(&e), ["Blur Radius", "Color", "Opacity", "Offset", "Position", "Opacity"]);
    assert!(rows(&e).is_empty());
    assert!(e.key_rows_hidden_under(0));
    // the shadow's header: a tap selects it and every row under it, a second its menu
    assert_eq!(headers(&e), [(0, "Drop Shadow".to_owned()), (4, "Pixel Layer".to_owned())]);
    assert!(!e.tap_key_header(0));
    assert_eq!(rows(&e), [0, 1, 2, 3]);
    assert!(e.key_rows()[0].header_selected && !e.key_rows()[4].header_selected);
    assert!(!e.tap_key_header(1), "only a row with a header over it");
    assert!(e.tap_key_header(0));
    assert_eq!(e.key_row_menu(), vec![vec![R::Hide, R::ShowAllProperties], vec![R::Copy], vec![R::DeleteKeyframes]]);
    // a tap on one of its rows: that row's menu (the header stays selected, no longer the one the
    // menu acts on); a tap on the selected header: its menu at once
    assert!(e.tap_key_row(3));
    assert!(e.key_rows()[0].header_selected);
    assert!(!e.key_pick.header);
    assert!(e.tap_key_header(0));
    assert!(e.key_pick.header);
    assert_eq!(rows(&e), [0, 1, 2, 3]);
    // Hide on the header: the whole section goes, the layer's header moves up with its rows
    assert!(e.key_row_action(R::Hide));
    assert_eq!(labels(&e), ["Position", "Opacity"]);
    assert_eq!(headers(&e), [(0, "Pixel Layer".to_owned())]);
    assert!(rows(&e).is_empty());
    // the rows are hidden under this timeline row only
    assert!(e.add_layer());
    assert!(!e.key_rows_hidden_under(0));
    e.select_layer(1);
    assert!(e.key_rows_hidden_under(1));
    // Show All Properties: everything back, a row selected before following its place
    e.pick_key_row(Some(1));
    assert!(e.show_all_key_rows());
    assert_eq!(labels(&e), all);
    assert_eq!(rows(&e), [7]);
    assert!(!e.show_all_key_rows());
    assert!(!e.key_rows_hidden_under(1));
}

#[test]
fn the_row_menu_offers_show_all_properties_while_rows_are_hidden_under_it() {
    use crate::{RowAction, Session};
    let s = Session::with_canvas(200, 100, 12);
    s.set_keyframe_mode(true);
    let has = |s: &Session| s.row_menu(0).iter().flatten().any(|a| *a == RowAction::ShowAllProperties);
    assert!(!has(&s));
    assert_eq!(s.key_rows().len(), 4);
    assert!(s.hide_key_row(1));
    assert!(has(&s));
    // in a group of its own before the last
    let menu = s.row_menu(0);
    assert_eq!(menu[menu.len() - 2], [RowAction::ShowAllProperties]);
    assert!(s.row_action(0, RowAction::ShowAllProperties));
    assert_eq!(s.key_rows().len(), 4);
    assert!(!has(&s));
}

#[test]
fn the_cross_shows_while_there_are_two_lines_or_more() {
    let mut e = editor();
    assert!(e.add_effect(false, effects::SHARPNESS));
    let id = e.current_drawing().unwrap().layers[0].effects[0].id;
    e.select_effect(Some(id));
    e.set_only_selected_effect(true);
    // the sharpness's one row alone: no cross
    assert_eq!(labels(&e), ["Sharpness"]);
    assert!(!e.key_rows()[0].closable);
    e.set_only_selected_effect(false);
    assert!(e.key_rows().iter().all(|r| r.closable));
    // every row but one hidden: its header and it make two lines, so it keeps its cross
    for _ in 0..4 {
        assert!(e.hide_key_row(1));
    }
    assert_eq!(labels(&e), ["Sharpness"]);
    assert_eq!(e.key_lines(), 2);
    assert!(e.key_rows()[0].closable);
}

#[test]
fn position_expands_into_x_and_y_and_collapses_back() {
    let mut e = editor();
    let point = |x: f32, y: f32| KeyValue::Point { at: Vec2::new(x, y), inward: Vec2::ZERO, outward: Vec2::ZERO };
    put(&mut e, POSITION, &[(0, point(10.0, 20.0)), (6, point(70.0, 40.0))]);
    let placed = |e: &Editor, f: i64| {
        let l = &e.current_drawing().unwrap().layers[0];
        l.transform.tweened(&l.keyframes, f).position
    };
    let mid = placed(&e, 3);
    assert!(!e.tap_key_row(0));
    assert!(e.tap_key_row(0));
    assert_eq!(e.key_row_menu(), vec![vec![R::Hide, R::ExpandXY], vec![R::Copy], vec![R::DeleteKeyframes]]);
    assert!(e.key_row_action(R::ExpandXY));
    assert_eq!(labels(&e), ["Position X", "Position Y", "Rotation", "Scale", "Opacity"]);
    assert_eq!(rows(&e), [0]);
    let k = layer_keys(&e);
    assert!(k.channels.iter().all(|c| c.id != POSITION));
    let floats = |id: &str| k.channel(id).unwrap().keys.iter().map(|k| (k.frame, k.value.clone())).collect::<Vec<_>>();
    assert_eq!(floats(POSITION_X), [(0, KeyValue::Float(10.0)), (6, KeyValue::Float(70.0))]);
    assert_eq!(floats(POSITION_Y), [(0, KeyValue::Float(20.0)), (6, KeyValue::Float(40.0))]);
    assert_eq!(e.key_rows()[0].keys, [1, 7]);
    // the layer goes the same way
    assert!((placed(&e, 3) - mid).length() < 1e-3, "{:?} {mid:?}", placed(&e, 3));
    // one undo step
    assert!(e.undo());
    assert_eq!(labels(&e)[0], "Position");
    assert!(e.redo());
    assert_eq!(labels(&e)[..2], ["Position X", "Position Y"]);
    // Position X's menu: Collapse X and Y while both keep keys on the same frames and easings
    e.pick_key_row(Some(1));
    assert!(e.tap_key_row(1));
    assert_eq!(e.key_row_menu()[0], [R::Hide, R::CollapseXY]);
    assert!(e.key_row_action(R::CollapseXY));
    assert_eq!(labels(&e), ["Position", "Rotation", "Scale", "Opacity"]);
    assert_eq!(rows(&e), [0]);
    let k = layer_keys(&e);
    let pos = k.channel(POSITION).unwrap();
    assert_eq!(
        pos.keys.iter().map(|k| (k.frame, k.value.clone())).collect::<Vec<_>>(),
        [(0, point(10.0, 20.0)), (6, point(70.0, 40.0))]
    );
    assert!(k.channels.iter().all(|c| c.id != POSITION_X && c.id != POSITION_Y));
    // X keyed on a frame Y isn't: no Collapse
    assert!(e.key_row_action(R::ExpandXY));
    e.go_to_frame(3);
    e.pick_key_row(Some(0));
    assert!(e.add_keyframe());
    assert!(e.tap_key_row(0));
    assert_eq!(e.key_row_menu()[0], [R::Hide]);
    // Delete Keyframes on both: their rows stay, without keys
    e.pick_key_row(Some(1));
    assert!(e.swipe_key_row(0));
    assert!(e.key_row_action(R::DeleteKeyframes));
    assert_eq!(labels(&e)[..2], ["Position X", "Position Y"]);
    assert!(e.key_rows()[0].keys.is_empty() && e.key_rows()[1].keys.is_empty());
    // empty, they can be one again (no keys: nothing kept for Position)
    assert!(e.tap_key_row(1));
    assert_eq!(e.key_row_menu()[0], [R::Hide, R::CollapseXY]);
}

#[test]
fn a_layer_without_position_keys_expands_and_its_moves_key_x_and_y() {
    let mut e = editor();
    e.pick_key_row(Some(0));
    assert!(e.key_row_action(R::ExpandXY));
    assert_eq!(labels(&e)[..2], ["Position X", "Position Y"]);
    let k = layer_keys(&e);
    assert!(k.channels.iter().any(|c| c.id == POSITION_X && c.keys.is_empty()));
    assert!(k.channels.iter().any(|c| c.id == POSITION_Y && c.keys.is_empty()));
    // a move in keyframe mode keys X and Y, not Position
    e.go_to_frame(5);
    assert!(e.set_transform_field(TransformField::X, 33.0));
    let k = layer_keys(&e);
    assert!(k.channel(POSITION).is_none());
    assert_eq!(k.float_at(POSITION_X, 4), Some(33.0));
    assert!(k.channel(POSITION_Y).is_some_and(|c| c.key_at(4).is_some()));
    assert_eq!(labels(&e)[..2], ["Position X", "Position Y"]);
    // the project file keeps the split
    let bytes = tooncraft_engine::projfile::write(&e.project, &e.edit_state(), 0).unwrap();
    let back = tooncraft_engine::projfile::read(&bytes).unwrap();
    let l = &back.project.scenes[0].layers[0].drawings[0].layers[0];
    assert!(super::position_split(&l.keyframes));
}

#[test]
fn the_curves_button_without_a_key_to_show_brings_the_alert() {
    let mut e = editor();
    // no row selected: nothing
    assert!(!e.open_curves());
    assert_eq!(e.curves_alert(), None);
    // Opacity selected on frame 2, where it has no key, no key selected: the alert
    e.pick_key_row(Some(3));
    e.go_to_frame(2);
    assert!(!e.open_curves());
    assert_eq!(e.curves_alert(), Some(NO_KEY_TO_EASE));
    e.dismiss_curves_alert();
    assert_eq!(e.curves_alert(), None);
    // on a key's frame: the popover
    e.go_to_frame(4);
    assert!(e.open_curves());
    assert_eq!(e.curves_alert(), None);
    // a key selected elsewhere: the popover
    e.go_to_frame(2);
    assert!(e.pick_key(3, 7));
    e.go_to_frame(2);
    assert!(e.open_curves());
}

#[test]
fn a_held_key_shrinks_and_springs_back_when_let_go() {
    let mut e = editor();
    let look = |e: &mut Editor, t: f64| e.grid_view(t).and_then(|v| v.key_press);
    // pressed on Opacity's key on frame 4: shrinking over 0.15 s, easing out
    e.grid_press(at(3, 4), FW, WIN, 0.0);
    let k = look(&mut e, 0.0).unwrap();
    assert_eq!((k.row, k.frame, k.scale), (3, 4, 1.0));
    let half = look(&mut e, 0.075).unwrap().scale;
    assert!((half - (1.0 - 0.2 * ease_out(0.5))).abs() < 1e-5 && half < 0.9, "{half}");
    assert_eq!(look(&mut e, 0.15).unwrap().scale, KEY_PRESS_SCALE);
    assert_eq!(look(&mut e, 0.4).unwrap().scale, KEY_PRESS_SCALE);
    // let go: springing back from 0.8 over 0.2 s, then gone
    e.grid_release(0.4);
    assert_eq!(look(&mut e, 0.4).unwrap().scale, KEY_PRESS_SCALE);
    let back = look(&mut e, 0.5).unwrap().scale;
    assert!(back > 0.95 && back < 1.01, "{back}");
    assert!(e.grid_view(0.4 + KEY_RELEASE_SECONDS + 0.01).is_none());
    // held and dragged two frames on: small where it would land, and springing back there
    e.grid_press(at(3, 4), FW, WIN, 1.0);
    e.grid_move(at(3, 4) + Vec2::new(1.0, 0.0), 1.0 + HOLD_SECONDS + 0.1);
    e.grid_move(at(3, 6), 1.0 + HOLD_SECONDS + 0.3);
    let k = look(&mut e, 1.0 + HOLD_SECONDS + 0.3).unwrap();
    assert_eq!((k.frame, k.scale), (6, KEY_PRESS_SCALE));
    e.grid_release(2.0);
    assert_eq!(look(&mut e, 2.0).map(|k| k.frame), Some(6));
    // a drag called off by the system: back where it was
    e.grid_press(at(3, 6), FW, WIN, 3.0);
    e.grid_move(at(3, 6) + Vec2::new(1.0, 0.0), 3.0 + HOLD_SECONDS + 0.1);
    e.grid_move(at(3, 8), 3.0 + HOLD_SECONDS + 0.3);
    e.grid_cancel(4.0);
    assert_eq!(look(&mut e, 4.0).map(|k| k.frame), Some(6));
    // a press on a drawing's cell: no key looks pressed
    let cell = Vec2::new(chrome::frame_x(2, FW, 0.0) + 5.0, 10.0);
    e.grid_press(cell, FW, WIN, 10.0);
    assert_eq!(look(&mut e, 10.1), None);
    e.grid_release(10.2);
    // the curves: the spring's ends exact, a little past and back, the ease out ahead of the time
    assert_eq!((spring(0.0, 0.9), spring(1.0, 0.9)), (0.0, 1.0));
    let most = (0..=100).map(|i| spring(i as f32 / 100.0, 0.9)).fold(0.0f32, f32::max);
    assert!(most > 1.0 && most < 1.01, "{most}");
    assert!(spring(0.3, 0.9) > 0.6 && spring(0.3, 0.9) < 0.8);
    assert!(spring(0.5, 0.9) > spring(0.3, 0.9) && spring(0.5, 0.9) > 0.9);
    assert!(ease_out(0.5) > 0.6 && ease_out(0.0) == 0.0 && ease_out(1.0) == 1.0);
}

#[test]
fn undo_and_redo_bring_back_the_rows_and_keys_selected_with_the_step() {
    let mut e = editor();
    // Opacity's key on frame 4 selected, then deleted: nothing selected
    assert!(e.pick_key(3, 4));
    assert!(e.delete_keyframe());
    assert!(selected(&e).is_empty());
    // another key selected; undo: the deleted key back, selected as it was with its row
    assert!(e.pick_key(1, 7));
    assert!(e.undo());
    assert_eq!((rows(&e), selected(&e)), (vec![3], vec![(3, vec![4])]));
    // redo: as it was after the step; undone again: as it was before
    assert!(e.redo());
    assert!(selected(&e).is_empty());
    assert!(e.undo());
    assert_eq!(selected(&e), [(3, vec![4])]);
    // a row hidden since: the selection follows its row to where it shows now
    assert!(e.pick_key(3, 7));
    assert!(e.delete_keyframe());
    assert!(e.hide_key_row(1));
    assert!(e.undo());
    assert_eq!(labels(&e), ["Position", "Scale", "Opacity"]);
    assert_eq!((rows(&e), selected(&e)), (vec![2], vec![(2, vec![7])]));
}

#[test]
fn another_effect_selected_lets_the_selected_rows_go() {
    let mut e = editor();
    assert!(e.add_effect(false, effects::GAUSSIAN_BLUR));
    assert!(e.add_effect(false, effects::SHARPNESS));
    let ids: Vec<_> = e.current_drawing().unwrap().layers[0].effects.iter().map(|x| x.id).collect();
    e.select_effect(Some(ids[0]));
    // Opacity's key on frame 4 and its row selected
    let opacity = labels(&e).iter().rposition(|l| l == "Opacity").unwrap();
    assert!(e.pick_key(opacity, 4));
    e.select_effect(Some(ids[0]));
    assert_eq!(rows(&e), [opacity], "the same effect: nothing changes");
    e.select_effect(Some(ids[1]));
    assert!(rows(&e).is_empty());
    assert!(!e.key_picked());
    // the keys stay selected
    assert_eq!(selected(&e), [(opacity, vec![4])]);
}

#[test]
fn hidden_rows_and_open_groups_stay_in_the_project_file() {
    let mut e = editor();
    assert!(e.add_effect(false, effects::DROP_SHADOW));
    // the shadow's Color hidden, its Offset opened
    assert!(e.hide_key_row(1));
    e.pick_key_row(Some(2));
    assert!(e.key_row_action(R::ExpandGroup));
    let shown = labels(&e);
    assert_eq!(shown[..4], ["Blur Radius", "Opacity", "Offset X", "Offset Y"]);
    let picked = rows(&e);
    let bytes = tooncraft_engine::projfile::write(&e.project, &e.edit_state(), 0).unwrap();
    let back = tooncraft_engine::projfile::read(&bytes).unwrap();
    let mut f = Editor::new(Project::new("other", 20, 20, 24));
    f.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
    f.open(back.project, &back.state);
    assert_eq!(labels(&f), shown);
    assert!(f.key_rows_hidden_under(0));
    assert_eq!(rows(&f), picked, "the rows selected as the file keeps them");
    // shown again and saved: every row back after the next opening
    assert!(f.show_all_key_rows());
    let bytes = tooncraft_engine::projfile::write(&f.project, &f.edit_state(), 0).unwrap();
    let back = tooncraft_engine::projfile::read(&bytes).unwrap();
    f.open(back.project, &back.state);
    assert_eq!(labels(&f)[..5], ["Blur Radius", "Color", "Opacity", "Offset X", "Offset Y"]);
}

#[test]
fn a_path_layers_older_whole_path_keys_migrate_from_their_rows_menu_after_asking() {
    use serde_json::json;
    use tooncraft_engine::vector::path_layer::{LEGACY_PATH, PathArt};
    let mut e = editor();
    // an older file's path layer whose two keyed paths have two and three points
    let key = |f: i64, vl: serde_json::Value| json!({"v": 1, "f": f, "vl": vl, "e": {"tp": 0}});
    let pt = |x: f64| json!({"v": 1, "po": [x, 10], "in": null, "ou": null, "pT": 0});
    let record = json!({
        "v": 1, "op": {"v": 1, "k": [key(0, json!(1))]}, "bM": 0, "tf": {},
        "p": {"v": 1, "k": [
            key(0, json!({"v": 1, "cp": [pt(10.0), pt(50.0)], "cl": false})),
            key(4, json!({"v": 1, "cp": [pt(20.0), pt(90.0), pt(120.0)], "cl": false})),
        ]},
        "sC": {"v": 1, "k": [key(0, json!({"v": 1, "c": {"r": 1, "g": 0, "b": 0, "a": 1}, "g": null}))]},
        "sW": {"v": 1, "k": [key(0, json!(4))]},
        "fC": {"v": 1, "k": [key(0, json!({"v": 1, "c": {"r": 0, "g": 0, "b": 0, "a": 0}, "g": null}))]},
        "sT": {"v": 1, "k": [key(0, json!(0))]}, "eT": {"v": 1, "k": [key(0, json!(1))]},
        "jS": 0, "cS": 0, "sA": 1
    });
    let (art, channels) = PathArt::read_legacy(&record);
    let mut l = e.project.new_path_layer("P", art);
    l.keyframes = Keyframes { channels };
    e.current_drawing_mut().unwrap().layers = vec![l];
    e.select_drawing_layer(0);
    let row = labels(&e).iter().position(|s| s == "Control Points").unwrap();
    assert!(!labels(&e).iter().any(|s| s == "Corner Radius"));
    // selected, then its menu: Migrate Legacy Keyframes after the row's own items
    assert!(!e.tap_key_row(row));
    assert!(e.tap_key_row(row));
    assert_eq!(e.key_row_menu()[0], vec![R::Hide, R::MigrateLegacyKeyframes]);
    // another row has none
    assert!(!e.tap_key_row(0));
    assert!(!e.key_row_menu()[0].contains(&R::MigrateLegacyKeyframes));
    // asked, and called off: nothing changes
    e.tap_key_row(row);
    assert!(e.key_row_action(R::MigrateLegacyKeyframes));
    assert!(e.migrate_prompt());
    assert!(!e.answer_migrate_prompt(false));
    assert!(!e.migrate_prompt());
    assert!(layer_keys(&e).channel(LEGACY_PATH).is_some());
    // asked again and gone ahead: each point keyed, one undo step
    assert!(e.key_row_action(R::MigrateLegacyKeyframes));
    assert!(e.answer_migrate_prompt(true));
    let keys = layer_keys(&e);
    assert!(keys.channel(LEGACY_PATH).is_none());
    let frames = |id: &str| keys.channel(id).unwrap().keys.iter().map(|k| k.frame).collect::<Vec<_>>();
    assert_eq!((frames("cp,0,0"), frames("cp,0,1"), frames("cr,0,1")), (vec![0, 4], vec![0, 4], vec![0, 4]));
    assert!(keys.channel("cp,0,2").is_none(), "the point the layer's own path lacks is let go");
    assert!(labels(&e).iter().any(|s| s == "Corner Radius"));
    assert!(e.undo());
    assert!(layer_keys(&e).channel(LEGACY_PATH).is_some());
    // nothing asking, nothing done
    assert!(!e.answer_migrate_prompt(true));
}
