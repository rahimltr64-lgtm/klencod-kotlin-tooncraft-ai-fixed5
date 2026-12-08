use tooncraft_engine::easing::{EaseKind, Easing};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::keyframes::{KeyValue, OPACITY, ROTATION, SCALE_X};
use tooncraft_engine::project::Project;

use crate::chrome;
use crate::editor::groups::Refused;
use crate::editor::reorder::HOLD_SECONDS;
use crate::editor::{DrawingMenuAt, Editor, GridWindow, KeyMenuAction as M, KeyRowAction as R, Viewport};
use crate::keys::Shortcut;

const FW: f32 = 40.0;
const WIN: GridWindow = GridWindow { left: 0.0, width: 800.0, height: 400.0 };

/// One row with one painted drawing over frames 1 to 10, keyframe mode on (rows Position,
/// Rotation, Scale, Opacity): Opacity keys on frames 1, 4 and 7 (1, 0.5, 0.2), Rotation on 1 and 7
/// (0, 2).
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
    e.set_double_tap_select(true);
    put(&mut e, OPACITY, &[(0, 1.0), (3, 0.5), (6, 0.2)]);
    put(&mut e, ROTATION, &[(0, 0.0), (6, 2.0)]);
    e
}

/// Keys `channel` of the selected layer at its frames with values.
fn put(e: &mut Editor, channel: &str, keys: &[(i64, f32)]) {
    let index = e.selected_drawing_layer();
    let l = &mut e.current_drawing_mut().unwrap().layers[index];
    for &(f, v) in keys {
        super::super::key(&mut l.keyframes, channel, f, KeyValue::Float(v), &Easing::new(EaseKind::Linear), None);
    }
}

/// The selected layer's keys of `channel`: frame (from the drawing's first) and value.
fn keys(e: &Editor, channel: &str) -> Vec<(i64, f32)> {
    let l = &e.current_drawing().unwrap().layers[e.selected_drawing_layer()];
    l.keyframes
        .channel(channel)
        .map(|c| {
            c.keys
                .iter()
                .map(|k| match k.value {
                    KeyValue::Float(v) => (k.frame, v),
                    _ => (k.frame, f32::NAN),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn easing_at(e: &Editor, channel: &str, frame: i64) -> EaseKind {
    let l = &e.current_drawing().unwrap().layers[e.selected_drawing_layer()];
    l.keyframes.channel(channel).and_then(|c| c.keys.iter().find(|k| k.frame == frame)).unwrap().easing.kind
}

/// Where scene frame `f` of property row `row` is in the grid (its middle).
fn at(row: usize, f: u32) -> Vec2 {
    Vec2::new(chrome::frame_x(f, FW, 0.0) + FW / 2.0, chrome::TIMELINE_ROW + chrome::KEY_ROW * row as f32 + 15.0)
}

fn tap(e: &mut Editor, p: Vec2, now: f64) -> Option<DrawingMenuAt> {
    e.grid_press(p, FW, WIN, now);
    e.grid_release(now + 0.05)
}

/// Select Multiple's rectangle from `a` to `b`.
fn rectangle(e: &mut Editor, a: Vec2, b: Vec2, now: f64) {
    e.arm_select_multiple();
    e.grid_press(a, FW, WIN, now);
    e.grid_move(b, now + 0.1);
    e.grid_release(now + 0.2);
}

fn selected(e: &Editor) -> Vec<(usize, Vec<u32>)> {
    e.key_rows().into_iter().enumerate().filter(|(_, r)| !r.picked.is_empty()).map(|(i, r)| (i, r.picked)).collect()
}

fn rows(e: &Editor) -> Vec<usize> {
    e.key_rows().iter().enumerate().filter(|(_, r)| r.selected).map(|(i, _)| i).collect()
}

/// Holds the key at `from` until it lifts, then drags it to `to`.
fn drag(e: &mut Editor, from: Vec2, to: Vec2, t: f64) {
    e.grid_press(from, FW, WIN, t);
    e.grid_move(from + Vec2::new(1.0, 0.0), t + HOLD_SECONDS + 0.1);
    e.grid_move(to, t + HOLD_SECONDS + 0.3);
}

#[test]
fn a_tap_selects_a_key_alone_and_a_second_tap_opens_the_key_menu() {
    let mut e = editor();
    assert_eq!(tap(&mut e, at(3, 4), 0.0), None);
    assert_eq!((e.frame(), rows(&e), selected(&e)), (4, vec![3], vec![(3, vec![4])]));
    // another key takes its place
    assert_eq!(tap(&mut e, at(3, 7), 1.0), None);
    assert_eq!(selected(&e), [(3, vec![7])]);
    // a second tap on it: the key menu over the row (Paste only with keys copied, Loop with two)
    let menu = tap(&mut e, at(3, 7), 2.0);
    let top = chrome::TIMELINE_ROW + 3.0 * chrome::KEY_ROW;
    assert_eq!(menu, Some(DrawingMenuAt { frame: 7, y: top, cell_menu: None, key_menu: true }));
    assert_eq!(e.key_menu(), vec![vec![M::Copy, M::SelectMultiple], vec![M::Delete]]);
    // a key on a row not selected: it and its row alone, no menu
    assert_eq!(tap(&mut e, at(1, 7), 3.0), None);
    assert_eq!((rows(&e), selected(&e)), (vec![1], vec![(1, vec![7])]));
    // a label's tap selects its row and keeps the keys; on a selected row it opens the row's menu
    assert!(!e.tap_key_row(3));
    assert_eq!((rows(&e), selected(&e)), (vec![3], vec![(1, vec![7])]));
    assert!(e.tap_key_row(3));
    // a tap where the row has no key lets the keys go, the frame staying; on the selected row the
    // key menu opens, without Copy or Delete
    assert!(tap(&mut e, at(3, 9), 4.0).is_some_and(|m| m.key_menu && m.frame == 7));
    assert_eq!((e.frame(), selected(&e)), (7, vec![]));
    assert_eq!(e.key_menu(), vec![vec![M::SelectMultiple]]);
    // on another row: that row alone, no menu
    assert_eq!(tap(&mut e, at(0, 2), 5.0), None);
    assert_eq!((e.frame(), rows(&e)), (7, vec![0]));
    // another timeline row selected (a new one): its property rows and keys are not those selected
    assert_eq!(tap(&mut e, at(3, 4), 6.0), None);
    assert!(e.add_layer());
    assert!(!e.key_picked() && rows(&e).is_empty() && selected(&e).is_empty());
    // back on the first: its property row still selected, its keys let go
    e.select_layer(1);
    assert!(e.key_picked());
    assert_eq!((rows(&e), selected(&e)), (vec![3], vec![]));
}

#[test]
fn the_rectangle_selects_the_rows_it_spans_and_the_keys_it_meets() {
    let mut e = editor();
    // from Rotation's frame 3 to Opacity's frame 8: Rotation's 7, Opacity's 4 and 7 (not frame 1)
    rectangle(&mut e, at(1, 3), at(3, 8), 0.0);
    assert_eq!(rows(&e), [1, 2, 3]);
    assert_eq!(selected(&e), [(1, vec![7]), (3, vec![4, 7])]);
    // a tap on a selected key keeps them all and opens the menu, Loop offered (three keys)
    assert!(tap(&mut e, at(3, 4), 1.0).is_some());
    assert_eq!(selected(&e), [(1, vec![7]), (3, vec![4, 7])]);
    assert_eq!(e.key_menu(), vec![vec![M::Copy, M::SelectMultiple], vec![M::Loop], vec![M::Delete]]);
    // the menu's Delete: every key of those rows from frame 4 to 7, one undo step
    assert!(e.key_menu_action(M::Delete));
    assert_eq!((keys(&e, OPACITY), keys(&e, ROTATION)), (vec![(0, 1.0)], vec![(0, 0.0)]));
    assert_eq!(selected(&e), []);
    assert!(e.undo());
    assert_eq!(keys(&e, OPACITY), [(0, 1.0), (3, 0.5), (6, 0.2)]);
    // a rectangle over the drawings' row alone lets the rows and keys go
    rectangle(&mut e, Vec2::new(5.0, 10.0), Vec2::new(150.0, 20.0), 2.0);
    assert_eq!((rows(&e), selected(&e)), (vec![], vec![]));
}

#[test]
fn held_keys_are_dragged_along_their_row_as_one_step() {
    let mut e = editor();
    rectangle(&mut e, at(3, 4), at(3, 7), 0.0);
    assert_eq!(selected(&e), [(3, vec![4, 7])]);
    // held on frame 4 and moved two frames on: both go, shown where they would land
    drag(&mut e, at(3, 4), at(3, 6), 1.0);
    assert_eq!(e.key_rows()[3].keys, [1, 6, 9]);
    assert_eq!(e.key_rows()[3].picked, [6, 9]);
    assert_eq!(keys(&e, OPACITY), [(0, 1.0), (3, 0.5), (6, 0.2)], "not yet");
    e.grid_release(2.0);
    assert_eq!(keys(&e, OPACITY), [(0, 1.0), (5, 0.5), (8, 0.2)]);
    assert_eq!(selected(&e), [(3, vec![6, 9])]);
    assert_eq!(keys(&e, ROTATION), [(0, 0.0), (6, 2.0)], "other rows stay");
    assert!(e.undo());
    assert_eq!(keys(&e, OPACITY), [(0, 1.0), (3, 0.5), (6, 0.2)]);
    // held and let go without moving: nothing moves, the keys stay selected
    rectangle(&mut e, at(3, 4), at(3, 7), 2.5);
    e.grid_press(at(3, 4), FW, WIN, 2.6);
    e.grid_move(at(3, 4), 2.6 + HOLD_SECONDS + 0.1);
    e.grid_release(2.6 + HOLD_SECONDS + 0.2);
    assert_eq!((keys(&e, OPACITY).len(), selected(&e)), (3, vec![(3, vec![4, 7])]));
    // taken away by the system mid-drag: they go back
    drag(&mut e, at(3, 4), at(3, 6), 2.8);
    e.grid_cancel(3.9);
    assert_eq!(keys(&e, OPACITY), [(0, 1.0), (3, 0.5), (6, 0.2)]);
    assert_eq!(e.key_rows()[3].keys, [1, 4, 7]);
    // dragged far right: kept in the drawing (frames 1 to 10), the last on frame 10
    rectangle(&mut e, at(3, 4), at(3, 7), 3.0);
    drag(&mut e, at(3, 4), Vec2::new(790.0, at(3, 4).y), 4.0);
    e.grid_release(5.0);
    assert_eq!(keys(&e, OPACITY), [(0, 1.0), (6, 0.5), (9, 0.2)]);
    // dragged left onto frame 1: the key there gives way, the layer has fewer keys and none stays
    // selected
    rectangle(&mut e, at(3, 7), at(3, 10), 6.0);
    drag(&mut e, at(3, 7), at(3, 1), 7.0);
    e.grid_release(8.0);
    assert_eq!(keys(&e, OPACITY), [(0, 0.5), (3, 0.2)]);
    assert_eq!(selected(&e), []);
    // a key not selected is dragged alone
    drag(&mut e, at(1, 7), at(1, 9), 9.0);
    e.grid_release(10.0);
    assert_eq!(keys(&e, ROTATION), [(0, 0.0), (8, 2.0)]);
    // a locked row says so and nothing moves
    assert!(e.set_layer_locked(0, true));
    drag(&mut e, at(1, 9), at(1, 5), 11.0);
    assert_eq!(e.locked_prompt().map(|(_, _, why)| why), Some(Refused::RowLocked));
    e.grid_release(12.0);
    assert_eq!(keys(&e, ROTATION), [(0, 0.0), (8, 2.0)]);
}

#[test]
fn copied_keys_paste_into_the_selected_rows() {
    let mut e = editor();
    // Opacity's 4 and 7 copied from the key menu (frame 4's key eased Bounce)
    rectangle(&mut e, at(3, 4), at(3, 4), 0.0);
    assert!(e.set_picked_easing(Easing::new(EaseKind::Bounce)));
    rectangle(&mut e, at(3, 4), at(3, 7), 1.0);
    assert!(tap(&mut e, at(3, 4), 2.0).is_some());
    assert!(e.key_menu_action(M::Copy));
    // the menu on an empty frame of the row: Paste, the first copied key on the current frame
    e.go_to_frame(2);
    assert!(tap(&mut e, at(3, 9), 3.0).is_some());
    assert_eq!(e.key_menu(), vec![vec![M::Paste, M::SelectMultiple]]);
    assert!(e.key_menu_action(M::Paste));
    assert_eq!(keys(&e, OPACITY), [(0, 1.0), (1, 0.5), (3, 0.5), (4, 0.2), (6, 0.2)]);
    assert_eq!(easing_at(&e, OPACITY, 1), EaseKind::Bounce);
    assert!(e.undo());
    // the row's menu: on their own frames; one property copied into one selected row of one
    // property (Rotation), whatever its id, in place of its key on frame 7
    e.pick_key_row(Some(1));
    assert_eq!(e.key_row_menu(), vec![vec![R::Hide], vec![R::Copy, R::Paste], vec![R::DeleteKeyframes]]);
    assert!(e.key_row_action(R::Paste));
    assert_eq!(keys(&e, ROTATION), [(0, 0.0), (3, 0.5), (6, 0.2)]);
    assert_eq!(easing_at(&e, ROTATION, 3), EaseKind::Bounce);
    // several rows selected: only the one of the same id takes them
    assert!(e.undo());
    rectangle(&mut e, at(1, 9), at(3, 10), 4.0);
    assert_eq!(rows(&e), [1, 2, 3]);
    e.go_to_frame(9);
    assert!(e.paste_keys(Some(9)));
    // the first on frame 9, the second as far after it (past the drawing's end: kept, as the copied
    // spacing is)
    assert_eq!(keys(&e, OPACITY), [(0, 1.0), (3, 0.5), (6, 0.2), (8, 0.5), (11, 0.2)]);
    assert_eq!(keys(&e, ROTATION), [(0, 0.0), (6, 2.0)]);
    assert!(keys(&e, SCALE_X).is_empty());
    // that key past the drawing's end tapped: the frame goes there (no drawing), nothing selected
    assert_eq!(tap(&mut e, at(3, 12), 4.5), None);
    assert_eq!((e.frame(), selected(&e)), (12, vec![]));
    e.go_to_frame(9);
    assert!(e.undo());
    // another layer's Opacity, by the keyboard: on their own frames
    assert!(e.add_drawing_layer());
    e.pick_key_row(Some(3));
    assert!(crate::keys::run(&mut e, Shortcut::Paste, 0.0));
    assert_eq!(keys(&e, OPACITY), [(3, 0.5), (6, 0.2)]);
    // the row's Copy takes every key of the selected rows
    e.select_drawing_layer(1);
    let rotation = e.key_rows().iter().position(|r| r.label == "Rotation").unwrap();
    e.pick_key_row(Some(rotation));
    assert!(e.key_row_action(R::Copy));
    assert!(e.key_row_action(R::DeleteKeyframes));
    assert!(keys(&e, ROTATION).is_empty());
    assert!(e.key_row_action(R::Paste));
    assert_eq!(keys(&e, ROTATION), [(0, 0.0), (6, 2.0)]);
}

#[test]
fn the_curve_add_and_delete_keyframe_act_on_every_selected_row_and_key() {
    let mut e = editor();
    rectangle(&mut e, at(1, 4), at(3, 7), 0.0);
    assert_eq!(selected(&e), [(1, vec![7]), (3, vec![4, 7])]);
    assert!(e.set_picked_easing(Easing::new(EaseKind::Bounce)));
    assert_eq!(e.picked_easing().map(|c| c.kind), Some(EaseKind::Bounce));
    assert_eq!(
        [easing_at(&e, OPACITY, 0), easing_at(&e, OPACITY, 3), easing_at(&e, OPACITY, 6), easing_at(&e, ROTATION, 6)],
        [EaseKind::Linear, EaseKind::Bounce, EaseKind::Bounce, EaseKind::Bounce]
    );
    // a selected row without selected keys: its key at or before the current frame
    e.pick_key_row(Some(1));
    e.go_to_frame(5);
    assert_eq!(e.picked_easing(), None, "no key on frame 5");
    assert!(e.set_picked_easing(Easing::new(EaseKind::Sine)));
    assert_eq!((easing_at(&e, ROTATION, 0), easing_at(&e, ROTATION, 6)), (EaseKind::Sine, EaseKind::Bounce));
    // Add Keyframe keys every selected row on the current frame
    rectangle(&mut e, at(1, 9), at(3, 9), 1.0);
    e.go_to_frame(3);
    assert!(e.add_keyframe());
    assert_eq!(keys(&e, OPACITY).iter().map(|k| k.0).collect::<Vec<_>>(), [0, 2, 3, 6]);
    assert_eq!(keys(&e, ROTATION).iter().map(|k| k.0).collect::<Vec<_>>(), [0, 2, 6]);
    assert_eq!(keys(&e, SCALE_X).iter().map(|k| k.0).collect::<Vec<_>>(), [0, 2]);
    assert!(e.undo());
    // Delete Keyframe: the selected keys of each selected row
    rectangle(&mut e, at(1, 4), at(3, 7), 2.0);
    assert!(e.delete_keyframe());
    assert_eq!((keys(&e, OPACITY), keys(&e, ROTATION)), (vec![(0, 1.0)], vec![(0, 0.0)]));
    // a selected row without selected keys: its key at the current frame
    e.pick_key_row(Some(3));
    e.go_to_frame(1);
    assert!(e.delete_keyframe());
    assert!(keys(&e, OPACITY).is_empty());
}

#[test]
fn loop_keys_each_row_over_the_selected_frames() {
    let mut e = editor();
    // Opacity's three keys and Rotation's 7
    rectangle(&mut e, at(1, 1), at(3, 7), 0.0);
    assert_eq!(selected(&e), [(1, vec![1, 7]), (3, vec![1, 4, 7])]);
    assert!(tap(&mut e, at(3, 4), 1.0).is_some());
    assert!(e.key_menu().contains(&vec![M::Loop]));
    assert!(e.key_menu_action(M::Loop));
    // the last key of each row loops back over the keys from the first
    let looped = |e: &Editor, c: &str| {
        let l = &e.current_drawing().unwrap().layers[0];
        let k = l.keyframes.channel(c).unwrap().keys.last().cloned().unwrap();
        (k.frame, k.easing.kind, k.easing.looped)
    };
    assert_eq!(looped(&e, OPACITY), (6, EaseKind::Loop, 2));
    assert_eq!(looped(&e, ROTATION), (6, EaseKind::Loop, 1));
    // the opacity after its last key repeats from the first
    let l = &e.current_drawing().unwrap().layers[0];
    let ch = l.keyframes.channel(OPACITY).unwrap();
    assert_eq!(ch.float_at(7), ch.float_at(0));
    // one undo step takes both rows back
    assert!(e.undo());
    assert_eq!((easing_at(&e, OPACITY, 6), easing_at(&e, ROTATION, 6)), (EaseKind::Linear, EaseKind::Linear));
    // over frames 4 to 7, where Rotation has no key on 4: a key there holding its value (half way
    // from 0 to 2), each row's last looping back over one key; the layer has more keys, so the
    // selection is let go
    rectangle(&mut e, at(1, 4), at(3, 7), 2.0);
    assert_eq!(selected(&e), [(1, vec![7]), (3, vec![4, 7])]);
    assert!(tap(&mut e, at(3, 4), 3.0).is_some());
    assert!(e.key_menu_action(M::Loop));
    assert_eq!(keys(&e, ROTATION), [(0, 0.0), (3, 1.0), (6, 2.0)]);
    assert_eq!(keys(&e, OPACITY), [(0, 1.0), (3, 0.5), (6, 0.2)]);
    assert_eq!((looped(&e, OPACITY), looped(&e, ROTATION)), ((6, EaseKind::Loop, 1), (6, EaseKind::Loop, 1)));
    assert_eq!(selected(&e), []);
}

#[test]
fn on_a_phone_a_press_just_beside_a_key_takes_it_and_one_further_off_does_not() {
    // the tester's phone at 72 % (1.26 pixels a unit, 280 to the inch): small targets grow 1.363
    // times, so a key's cell (40 × 30 units here) takes presses 27.3 across and 20.4 up or down
    // from its middle; on a tablet at 100 % only its own cell
    let fx = |f: u32| chrome::frame_x(f, FW, 0.0);
    let opacity_middle = chrome::TIMELINE_ROW + 3.0 * chrome::KEY_ROW + 15.0;
    let beside = Vec2::new(fx(5) + 5.0, opacity_middle);
    let further = Vec2::new(fx(5) + 8.0, opacity_middle);
    let above = Vec2::new(fx(4) + 20.0, opacity_middle - 19.0);
    for (density, ppi, grows) in [(1.26, 280.0, true), (2.5, 344.4, false)] {
        let mut e = editor();
        e.set_viewport(Viewport { width: 720.0, height: 1604.0, density, insets: [0.0; 4] });
        e.set_screen_ppi(ppi);
        assert_eq!(e.touch_growth() > 1.0, grows);
        // 5 units into frame 5 (no key), 25 from frame 4's key: taken on the phone (on the tablet
        // the empty frame's tap: the keys let go)
        tap(&mut e, beside, 0.0);
        let picked = if grows { vec![(3, vec![4])] } else { vec![] };
        assert_eq!(selected(&e), picked, "{density}");
        // 28 from it: past the grown cell, the empty frame's tap
        tap(&mut e, further, 1.0);
        assert_eq!(selected(&e), vec![]);
        // 4 units into the Scale row above (no keys there): Opacity's key on the phone
        tap(&mut e, above, 2.0);
        assert_eq!(selected(&e), picked, "{density}");
        // a key in the cell pressed is always that one, never a nearer grown neighbour's
        assert_eq!(tap(&mut e, at(3, 7), 3.0), None);
        assert_eq!(selected(&e), [(3, vec![7])]);
        // a tap on the timeline row's cells just over the property rows never takes a key below
        // (the keys picked stay as they were: a cell's tap lets only the rows go)
        let on_cell = Vec2::new(fx(1) + 20.0, chrome::TIMELINE_ROW - 2.0);
        tap(&mut e, on_cell, 4.0);
        assert_eq!(selected(&e), [(3, vec![7])], "{density}");
    }
}

#[test]
fn the_umbrella_row_and_only_the_rows_with_keys_show_as_settings_say() {
    // rows and headers shown: label, its header, whether its "×" shows
    let shown = |e: &Editor| -> Vec<(String, Option<String>, bool)> {
        e.key_rows().into_iter().map(|r| (r.label, r.header, r.closable)).collect()
    };
    let row = |l: &str, h: Option<&str>, x: bool| (l.to_owned(), h.map(str::to_owned), x);
    let mut e = editor();
    // Automatic, every row: no header without effects, each row's "×"
    assert_eq!(
        shown(&e),
        [
            row("Position", None, true),
            row("Rotation", None, true),
            row("Scale", None, true),
            row("Opacity", None, true)
        ]
    );
    assert_eq!(e.key_lines(), 4);
    // Always Visible: the layer's kind over its rows, a line of its own
    e.set_key_row_settings(true, false);
    assert_eq!(shown(&e)[0], row("Position", Some("Pixel Layer"), true));
    assert_eq!(e.key_lines(), 5);
    // Only Show Properties with Keyframes: Rotation and Opacity (keys on 1, 7 and 1, 4, 7) under
    // the header, no "×" on them (seen with two rows under the umbrella row)
    e.set_key_row_settings(true, true);
    assert_eq!(shown(&e), [row("Rotation", Some("Pixel Layer"), false), row("Opacity", None, false)]);
    assert_eq!(e.key_lines(), 3);
    // Automatic again: the two rows alone
    e.set_key_row_settings(false, true);
    assert_eq!(shown(&e), [row("Rotation", None, false), row("Opacity", None, false)]);
    // a tap lands on the rows as they now lie: Opacity's key on frame 4 is on the second line
    assert_eq!(tap(&mut e, at(1, 4), 0.0), None);
    assert_eq!(selected(&e), [(1, vec![4])]);
    // a key added to Scale brings its row back
    e.set_key_row_settings(false, false);
    assert!(!e.tap_key_row(2));
    e.go_to_frame(3);
    assert!(e.add_keyframe());
    e.set_key_row_settings(false, true);
    let labels: Vec<String> = e.key_rows().into_iter().map(|r| r.label).collect();
    assert_eq!(labels, ["Rotation", "Scale", "Opacity"]);
}

#[test]
fn the_selected_effect_rows_and_keys_are_kept_in_the_file_and_reopened() {
    use std::collections::BTreeSet;
    let mut e = editor();
    // a blur on the layer, selected; then Opacity's keys on frames 4 and 7 (its second and third)
    // and the Rotation and Opacity rows selected
    assert!(e.add_effect(false, tooncraft_engine::effects::GAUSSIAN_BLUR));
    let blur = e.effect_pick;
    assert!(blur.is_some());
    let place = |e: &Editor, label: &str| e.key_rows().iter().position(|r| r.label == label).unwrap();
    let (rotation, opacity) = (place(&e, "Rotation"), place(&e, "Opacity"));
    e.set_picked_rows(Some(opacity), [rotation, opacity].into());
    e.set_picked_keys([(opacity, 3), (opacity, 6)].into());
    let (rows, keys) = (e.picked_rows(), e.picked_keys());
    assert_eq!(keys.len(), 2);
    let bytes = tooncraft_engine::projfile::write(&e.project, &e.edit_state(), 0).unwrap();
    let back = tooncraft_engine::projfile::read(&bytes).unwrap();
    // as the file names them: the effect, both rows, Opacity's keys by their places (1 and 2)
    assert!(back.state.selected_effect.is_some());
    assert_eq!(back.state.key_rows.len(), 2);
    assert_eq!(
        back.state.key_picks.iter().map(|(t, p)| (t.channel.as_str(), p.clone())).collect::<Vec<_>>(),
        [(OPACITY, vec![1, 2])]
    );
    let mut f = Editor::new(Project::new("u", 200, 100, 24));
    f.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
    f.open(back.project, &back.state);
    assert!(f.effect_pick.is_some());
    assert_eq!((f.picked_rows(), f.picked_keys()), (rows, keys));
    // written again, the same
    let again =
        tooncraft_engine::projfile::read(&tooncraft_engine::projfile::write(&f.project, &f.edit_state(), 0).unwrap())
            .unwrap();
    assert_eq!((again.state.key_rows, again.state.key_picks), (back.state.key_rows, back.state.key_picks));
    // nothing selected: none kept
    f.set_effect_pick(None);
    f.set_picked_keys(BTreeSet::new());
    let none = f.edit_state();
    assert_eq!((none.selected_effect, none.key_rows.len(), none.key_picks.len()), (None, 0, 0));
}
