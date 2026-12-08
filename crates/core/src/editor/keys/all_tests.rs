//! Show Keyframes for: every row's block of property rows under it (All Layers), the rows selected
//! beside the selected one showing theirs (The Selected Layer), what each block shows, selection
//! across blocks, keys tapped, boxed and dragged in another row's block, groups of rows and symbols.

use tooncraft_engine::easing::{EaseKind, Easing};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::keyframes::{KeyValue, Keyframes, OPACITY, ROTATION};
use tooncraft_engine::project::Project;

use crate::chrome::{self, KEY_ROW, TIMELINE_ROW};
use crate::editor::reorder::{HOLD_SECONDS, LayerList};
use crate::editor::{Editor, GridWindow, KeyRowAction as R, Viewport};

const FW: f32 = 40.0;
const WIN: GridWindow = GridWindow { left: 0.0, width: 800.0, height: 900.0 };

/// Two rows, keyframe mode on: the top one ("Layer 2", selected) a drawing over frames 1 to 4 with
/// Rotation keys on 1 and 4; under it "Layer 1", a painted drawing over frames 1 to 10 with Opacity
/// keys on 1, 4 and 7.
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
    put(&mut e, OPACITY, &[(0, 1.0), (3, 0.5), (6, 0.2)]);
    e.go_to_frame(1);
    assert!(e.add_layer());
    for _ in 0..3 {
        e.extend_drawing();
    }
    put(&mut e, ROTATION, &[(0, 0.0), (3, 2.0)]);
    e.set_keyframe_mode(true);
    assert_eq!((e.layer, e.frame()), (0, 1));
    e
}

/// Keys `channel` of the selected layer of the current drawing at its frames.
fn put(e: &mut Editor, channel: &str, keys: &[(i64, f32)]) {
    let index = e.selected_drawing_layer();
    let l = &mut e.current_drawing_mut().unwrap().layers[index];
    for &(f, v) in keys {
        super::key(&mut l.keyframes, channel, f, KeyValue::Float(v), &Easing::new(EaseKind::Linear), None);
    }
}

/// Row `row`'s first drawing's keys (its top layer's).
fn row_keys(e: &Editor, row: usize) -> Keyframes {
    e.clip().unwrap().layers[row].drawings[0].layers[0].keyframes.clone()
}

fn frames(k: &Keyframes, channel: &str) -> Vec<i64> {
    k.channel(channel).map(|c| c.keys.iter().map(|k| k.frame).collect()).unwrap_or_default()
}

/// The rows shown as (block, line, label).
fn seen(e: &Editor) -> Vec<(u32, u32, String)> {
    e.key_rows().into_iter().map(|r| (r.block, r.line, r.label)).collect()
}

fn index_of(e: &Editor, block: u32, label: &str) -> usize {
    e.key_rows().iter().position(|r| r.block == block && r.label == label).unwrap()
}

fn rows(e: &Editor) -> Vec<usize> {
    e.key_rows().iter().enumerate().filter(|(_, r)| r.selected).map(|(i, _)| i).collect()
}

fn picked(e: &Editor) -> Vec<(usize, Vec<u32>)> {
    e.key_rows().into_iter().enumerate().filter(|(_, r)| !r.picked.is_empty()).map(|(i, r)| (i, r.picked)).collect()
}

/// The middle of scene frame `f` on line `line` of the block under timeline row `row` (the grid's
/// own units).
fn at(e: &Editor, row: usize, line: u32, f: u32) -> Vec2 {
    let top = e.key_band_top_of(row).unwrap();
    Vec2::new(chrome::frame_x(f, FW, 0.0) + FW / 2.0, top + line as f32 * KEY_ROW + 15.0)
}

fn tap(e: &mut Editor, p: Vec2, now: f64) -> Option<crate::editor::DrawingMenuAt> {
    e.grid_press(p, FW, WIN, now);
    e.grid_release(now + 0.05)
}

fn four(block: u32) -> Vec<(u32, u32, String)> {
    ["Position", "Rotation", "Scale", "Opacity"]
        .iter()
        .enumerate()
        .map(|(i, l)| (block, i as u32, (*l).into()))
        .collect()
}

#[test]
fn all_layers_gives_every_row_and_the_paper_its_block_under_it() {
    let mut e = editor();
    // The Selected Layer: the selected row's block alone
    assert!(!e.keyframes_for_all());
    assert_eq!(seen(&e), four(0));
    assert_eq!(e.key_block_lines(), [(0, 4)]);
    // All Layers: every row's block under it, its lines counted from its row, then the paper's
    e.set_keyframes_for_all(true);
    let mut all = four(0);
    all.extend(four(1));
    all.push((2, 0, "Color".into()));
    assert_eq!(seen(&e), all);
    assert_eq!(e.key_block_lines(), [(0, 4), (1, 4), (2, 1)]);
    assert_eq!(e.key_lines(), 9);
    // each block's keys on its own drawing's frames, its band over them; the paper's over the scene
    let k = e.key_rows();
    assert_eq!((k[1].keys.clone(), k[7].keys.clone()), (vec![1, 4], vec![1, 4, 7]));
    assert_eq!((k[1].span_start, k[1].span_length), (1, 4));
    assert_eq!((k[7].span_start, k[7].span_length), (1, 10));
    assert_eq!((k[8].span_start, k[8].span_length), (1, 10));
    // the "×" on the rows of a block of two lines or more: not on the paper's one row
    assert!(k[..8].iter().all(|r| r.closable) && !k[8].closable);
    // the timeline lays each block under its row; its rows push those below down
    let tl = e.timeline();
    assert_eq!((tl.rows[0].key_lines, tl.rows[1].key_lines, tl.paper_key_lines), (4, 4, 1));
    let (grid, paper_top, lines) = e.grid_rows();
    assert_eq!(grid[1].top, TIMELINE_ROW + 4.0 * KEY_ROW);
    assert_eq!((paper_top, lines), (2.0 * TIMELINE_ROW + 8.0 * KEY_ROW, 9));
    assert_eq!(e.key_band_top_of(1), Some(2.0 * TIMELINE_ROW + 4.0 * KEY_ROW));
    // a row dragged in the layer column carries its block's height
    let items = e.list_items(LayerList::Rows);
    assert_eq!(
        items.iter().map(|i| i.height).collect::<Vec<_>>(),
        [TIMELINE_ROW + 4.0 * KEY_ROW, TIMELINE_ROW + 4.0 * KEY_ROW, TIMELINE_ROW + KEY_ROW]
    );
    // keyframe mode off: no lines anywhere
    e.set_keyframe_mode(false);
    assert_eq!(e.timeline().rows[0].key_lines, 0);
    assert_eq!(e.grid_rows().1, 2.0 * TIMELINE_ROW);
}

#[test]
fn another_rows_block_shows_its_first_drawings_bottom_layer_and_the_selected_row_its_own() {
    let mut e = editor();
    e.set_keyframes_for_all(true);
    // Layer 1 gets a second drawing on frames 11 to 12 and, in its first, a new layer on top
    e.select_layer(1);
    e.go_to_frame(11);
    assert!(e.add_drawing());
    e.go_to_frame(5);
    assert!(e.add_drawing_layer());
    assert_eq!(e.selected_drawing_layer(), 0);
    // selected, its block shows the selected (new, top) layer: no keys
    assert!(e.key_rows()[index_of(&e, 1, "Opacity")].keys.is_empty());
    // not selected, it shows its first drawing's bottom layer, the painted one with its keys
    e.select_layer(0);
    assert_eq!(e.key_rows()[index_of(&e, 1, "Opacity")].keys, [1, 4, 7]);
    // the selected row on a frame its drawing doesn't reach: its first drawing's, as another's
    e.go_to_frame(8);
    assert!(e.current_drawing().is_none());
    assert_eq!(e.key_rows()[index_of(&e, 0, "Rotation")].keys, [1, 4]);
    // there, Add Keyframe keys no row whose drawing the frame is out of
    e.pick_key_row(Some(index_of(&e, 0, "Rotation")));
    assert!(!e.add_keyframe());
    // a row of no drawings shows none
    assert!(e.add_layer());
    e.go_to_frame(1);
    assert!(e.delete_drawing());
    assert!(e.clip().unwrap().layers[0].drawings.is_empty());
    let blocks: Vec<usize> = e.key_block_lines().iter().map(|(r, _)| *r).collect();
    assert!(!blocks.contains(&0) && blocks.contains(&1) && blocks.contains(&2));
}

#[test]
fn the_selected_layer_shows_the_rows_selected_beside_it_too() {
    let mut e = editor();
    let below = e.clip().unwrap().layers[1].id;
    e.swipe_entry(LayerList::Rows, below);
    let blocks: Vec<usize> = e.key_block_lines().iter().map(|(r, _)| *r).collect();
    assert_eq!(blocks, [0, 1]);
    // the paper's only while it is selected (or with All Layers)
    e.select_paper();
    assert_eq!(e.key_block_lines(), [(2, 1)]);
}

#[test]
fn rows_are_selected_across_blocks_and_act_each_on_its_own_layer() {
    let mut e = editor();
    e.set_keyframes_for_all(true);
    let (rot0, opa0, opa1) = (index_of(&e, 0, "Rotation"), index_of(&e, 0, "Opacity"), index_of(&e, 1, "Opacity"));
    // a label's tap in another row's block selects that row first, then the property row alone
    assert!(!e.tap_key_row(opa1));
    assert_eq!((e.layer, rows(&e)), (1, vec![opa1]));
    assert!(e.tap_key_row(opa1), "a second tap: its menu");
    // a swipe in another block selects that row and puts its property row beside the first
    assert_eq!(e.key_rows()[rot0].label, "Rotation");
    assert!(e.swipe_key_row(rot0));
    assert_eq!((e.layer, rows(&e)), (0, vec![rot0, opa1]));
    // Add Keyframe keys both, each on its own layer, one undo step
    e.go_to_frame(3);
    assert!(e.add_keyframe());
    assert_eq!(frames(&row_keys(&e, 0), ROTATION), [0, 2, 3]);
    assert_eq!(frames(&row_keys(&e, 1), OPACITY), [0, 2, 3, 6]);
    assert!(e.undo());
    assert_eq!((frames(&row_keys(&e, 0), ROTATION), frames(&row_keys(&e, 1), OPACITY)), (vec![0, 3], vec![0, 3, 6]));
    // undo brings back the rows selected across blocks
    assert_eq!(rows(&e), [rot0, opa1]);
    // past the top row's drawing: only the row whose drawing the frame is on
    e.go_to_frame(6);
    assert!(e.add_keyframe());
    assert_eq!((frames(&row_keys(&e, 0), ROTATION), frames(&row_keys(&e, 1), OPACITY)), (vec![0, 3], vec![0, 3, 5, 6]));
    assert!(e.undo());
    // the curve set on both rows' keys at or before the frame
    e.go_to_frame(4);
    assert!(e.set_picked_easing(Easing::new(EaseKind::Bounce)));
    let eased =
        |k: &Keyframes, c: &str, f: i64| k.channel(c).unwrap().keys.iter().find(|k| k.frame == f).unwrap().easing.kind;
    assert_eq!(eased(&row_keys(&e, 0), ROTATION, 3), EaseKind::Bounce);
    assert_eq!(eased(&row_keys(&e, 1), OPACITY, 3), EaseKind::Bounce);
    // another row selected from its header keeps them (they go by what they are)
    e.select_layer(1);
    assert_eq!(rows(&e), [rot0, opa1]);
    // Delete Keyframes takes every key of both, one undo step
    assert!(e.tap_key_row(opa1));
    assert!(e.key_row_action(R::DeleteKeyframes));
    assert!(row_keys(&e, 0).channel(ROTATION).is_none() && row_keys(&e, 1).channel(OPACITY).is_none());
    assert!(e.undo());
    // a tap on a cell of the frames grid lets them go
    let cell = Vec2::new(chrome::frame_x(2, FW, 0.0) + 5.0, 5.0);
    tap(&mut e, cell, 10.0);
    assert!(rows(&e).is_empty() && !e.key_picked());
    // keys copied from one block paste into another layer's same property
    assert!(!e.tap_key_row(opa1));
    assert!(e.tap_key_row(opa1));
    assert!(e.key_row_action(R::Copy));
    assert!(!e.tap_key_row(opa0));
    assert!(e.tap_key_row(opa0));
    assert!(e.key_row_menu()[1].contains(&R::Paste));
    assert!(e.key_row_action(R::Paste));
    assert_eq!(frames(&row_keys(&e, 0), OPACITY), [0, 3, 6]);
}

#[test]
fn a_rows_hidden_in_another_block_stay_hidden_under_that_row() {
    let mut e = editor();
    e.set_keyframes_for_all(true);
    let rot1 = index_of(&e, 1, "Rotation");
    assert!(e.hide_key_row(rot1));
    assert!(e.key_rows_hidden_under(1) && !e.key_rows_hidden_under(0));
    let labels =
        |e: &Editor, b: u32| e.key_rows().into_iter().filter(|r| r.block == b).map(|r| r.label).collect::<Vec<_>>();
    assert_eq!(labels(&e, 1), ["Position", "Scale", "Opacity"]);
    assert_eq!(labels(&e, 0).len(), 4);
    // its block's row menu offers Show All Properties (its tap selected that row)
    let pos1 = index_of(&e, 1, "Position");
    assert!(!e.tap_key_row(pos1));
    assert!(e.tap_key_row(pos1));
    assert_eq!(e.key_row_menu()[0], [R::Hide, R::ShowAllProperties, R::ExpandXY]);
    assert!(e.key_row_action(R::ShowAllProperties));
    assert_eq!(labels(&e, 1).len(), 4);
}

#[test]
fn keys_in_another_rows_block_are_tapped_dragged_alone_and_never_boxed() {
    let mut e = editor();
    e.set_keyframes_for_all(true);
    let (rot0, opa1) = (index_of(&e, 0, "Rotation"), index_of(&e, 1, "Opacity"));
    // a tap on the lower row's key on frame 7: that row selected, its frame, the key alone, no menu
    assert_eq!(
        {
            let p = at(&e, 1, 3, 7);
            tap(&mut e, p, 0.0)
        },
        None
    );
    assert_eq!((e.layer, e.frame()), (1, 7));
    assert_eq!((rows(&e), picked(&e)), (vec![opa1], vec![(opa1, vec![7])]));
    // tapped again (now in the selected row's block): the key menu
    assert!(
        {
            let p = at(&e, 1, 3, 7);
            tap(&mut e, p, 1.0)
        }
        .is_some_and(|m| m.key_menu)
    );
    // the top row's key on frame 4 from here: it selected, its key alone
    assert_eq!(
        {
            let p = at(&e, 0, 1, 4);
            tap(&mut e, p, 2.0)
        },
        None
    );
    assert_eq!((e.layer, e.frame(), picked(&e)), (0, 4, vec![(rot0, vec![4])]));
    // the rectangle across both blocks takes the selected row's block's keys and rows only
    e.arm_select_multiple();
    let (a, b) = (at(&e, 0, 1, 1), at(&e, 1, 3, 7));
    e.grid_press(a, FW, WIN, 3.0);
    e.grid_move(b, 3.1);
    e.grid_release(3.2);
    assert!(rows(&e).iter().all(|r| e.key_rows()[*r].block == 0));
    assert_eq!(picked(&e), [(rot0, vec![1, 4])]);
    // a key of the lower row held and dragged from frame 4 to 6: it alone moves, the top row stays
    // selected, one undo step
    let from = at(&e, 1, 3, 4);
    e.grid_press(from, FW, WIN, 10.0);
    e.grid_move(from + Vec2::new(1.0, 0.0), 10.0 + HOLD_SECONDS + 0.1);
    e.grid_move(at(&e, 1, 3, 6), 10.0 + HOLD_SECONDS + 0.3);
    e.grid_release(10.0 + HOLD_SECONDS + 0.4);
    assert_eq!(frames(&row_keys(&e, 1), OPACITY), [0, 5, 6]);
    assert_eq!((frames(&row_keys(&e, 0), ROTATION), e.layer), (vec![0, 3], 0));
    assert!(e.undo());
    assert_eq!(frames(&row_keys(&e, 1), OPACITY), [0, 3, 6]);
    // that row locked: its alert, nothing moves
    assert!(e.set_layer_locked(1, true));
    e.grid_press(from, FW, WIN, 20.0);
    e.grid_move(from + Vec2::new(1.0, 0.0), 20.0 + HOLD_SECONDS + 0.1);
    e.grid_move(at(&e, 1, 3, 6), 20.0 + HOLD_SECONDS + 0.3);
    e.grid_release(20.0 + HOLD_SECONDS + 0.4);
    assert!(e.locked_prompt.is_some());
    assert_eq!(frames(&row_keys(&e, 1), OPACITY), [0, 3, 6]);
}

/// A key held lifts after Settings' Drag and Drop Hold Delay (0.3 s unless set), not before.
#[test]
fn a_key_lifts_after_the_drag_and_drop_hold_delay() {
    use crate::editor::grid::KEY_HOLD_SECONDS;
    let lifted_after = |hold: Option<f64>, held: f64| {
        let mut e = editor();
        e.set_keyframes_for_all(true);
        if let Some(h) = hold {
            e.set_keyframe_hold(h);
        }
        let from = at(&e, 1, 3, 4);
        e.grid_press(from, FW, WIN, 10.0);
        // held without moving, then dragged two frames on
        e.grid_move(from, 10.0 + held);
        e.grid_move(at(&e, 1, 3, 6), 10.0 + held + 0.01);
        e.grid_release(10.0 + held + 0.02);
        frames(&row_keys(&e, 1), OPACITY) == [0, 5, 6]
    };
    assert_eq!(KEY_HOLD_SECONDS, 0.3);
    assert!(!lifted_after(None, 0.25), "not before 0.3 s");
    assert!(lifted_after(None, 0.31), "lifted at 0.3 s (it was 0.5)");
    assert!(lifted_after(Some(0.0), 0.0), "at once with a delay of 0");
    assert!(!lifted_after(Some(0.5), 0.45));
    assert!(lifted_after(Some(0.5), 0.51));
    // past the setting's range: held to its ends
    assert!(!lifted_after(Some(3.0), 0.45));
}

#[test]
fn groups_of_rows_show_their_own_rows_and_their_rows_theirs_while_open() {
    let mut e = editor();
    // a group of rows selected: its own Position, Rotation, Scale and Opacity, on the scene's frames
    assert!(e.add_row_group());
    let g = e.layer;
    assert!(e.clip().unwrap().layers[g].is_group());
    let labels = |e: &Editor, b: usize| {
        e.key_rows().into_iter().filter(|r| r.block as usize == b).map(|r| r.label).collect::<Vec<_>>()
    };
    assert_eq!(labels(&e, g), ["Position", "Rotation", "Scale", "Opacity"]);
    let opa = index_of(&e, g as u32, "Opacity");
    assert_eq!((e.key_rows()[opa].span_start, e.key_rows()[opa].span_length), (1, 10));
    e.pick_key_row(Some(opa));
    e.go_to_frame(5);
    assert!(e.add_keyframe());
    let gk = e.clip().unwrap().layers[g].keyframes.clone();
    assert!(frames(&gk, OPACITY).contains(&4));
    assert_eq!(e.key_rows()[opa].keys.last(), Some(&5));
    // a row added into it (it open and selected): with All Layers the group's block, then the row's
    assert!(e.add_layer());
    let inside = e.layer;
    assert_eq!(e.clip().unwrap().layers[inside].depth, 1);
    e.set_keyframes_for_all(true);
    let g = e.clip().unwrap().layers.iter().position(|r| r.is_group()).unwrap();
    let blocks: Vec<usize> = e.key_block_lines().iter().map(|(r, _)| *r).collect();
    assert!(blocks.windows(2).any(|w| w == [g, inside]), "{blocks:?}");
    // folded: the rows in it show no block (they show no row either)
    assert!(e.set_group_collapsed(LayerList::Rows, g, true));
    let blocks: Vec<usize> = e.key_block_lines().iter().map(|(r, _)| *r).collect();
    assert!(blocks.contains(&g) && !blocks.contains(&inside));
}

#[test]
fn a_symbol_row_the_camera_and_a_transform_layer_show_their_rows_in_their_blocks() {
    let mut e = editor();
    e.set_keyframes_for_all(true);
    // the top row made a symbol: its block shows the symbol layer's rows (headed with its kind
    // under an effect)
    assert!(e.create_symbol_from_rows(0));
    let s =
        e.clip().unwrap().layers.iter().position(|r| r.drawings.iter().any(|d| d.layers.iter().any(|l| l.is_symbol())));
    let s = s.unwrap();
    let mine = |e: &Editor, b: usize| e.key_rows().into_iter().filter(|r| r.block as usize == b).collect::<Vec<_>>();
    // a symbol layer adds Time, the frame of its clip it shows, after Opacity
    assert_eq!(
        mine(&e, s).iter().map(|r| r.label.as_str()).collect::<Vec<_>>(),
        ["Position", "Rotation", "Scale", "Opacity", "Time"]
    );
    e.select_layer(s);
    // keyed where it is: the frame it shows there, a whole number
    let time = e.key_rows().iter().position(|r| r.label == "Time" && r.block as usize == s).unwrap();
    e.pick_key_row(Some(time));
    assert!(e.add_keyframe());
    let layer = e.clip().unwrap().layers[s].drawings.iter().flat_map(|d| d.layers.iter()).find(|l| l.is_symbol());
    let keys = layer.unwrap().keyframes.channel(tooncraft_engine::symbol::TIME).unwrap();
    assert_eq!(
        keys.keys.iter().map(|k| k.value.clone()).collect::<Vec<_>>(),
        [tooncraft_engine::keyframes::KeyValue::Int(1)]
    );
    assert_eq!(e.key_rows()[time].keys.len(), 1);
    assert!(e.add_effect(false, tooncraft_engine::effects::GAUSSIAN_BLUR));
    assert!(mine(&e, s).iter().any(|r| r.header.as_deref() == Some("Symbol Layer")));
    // the camera: Position, Rotation and Scale; a transform layer the same, headed with its own kind
    assert!(e.add_camera());
    let cam = e.clip().unwrap().layers.iter().position(|r| r.is_camera()).unwrap();
    assert_eq!(mine(&e, cam).iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["Position", "Rotation", "Scale"]);
    assert!(e.add_transform_layer());
    let t = e.layer;
    assert!(e.clip().unwrap().layers[t].is_transform_layer());
    assert!(e.add_effect(true, tooncraft_engine::effects::NOISE));
    assert!(mine(&e, t).iter().any(|r| r.header.as_deref() == Some("Transform Layer")), "{:?}", mine(&e, t));
}

#[test]
fn the_setting_reaches_keyframe_mode_and_is_kept() {
    let s = crate::Session::new();
    let pref = crate::SettingsControl::Pref { pref: crate::settings::Pref::KeyframesFor };
    s.settings_segment(pref, 1);
    assert!(s.with(|st| st.editor.keyframes_for_all()));
    s.settings_segment(pref, 0);
    assert!(!s.with(|st| st.editor.keyframes_for_all()));
}
