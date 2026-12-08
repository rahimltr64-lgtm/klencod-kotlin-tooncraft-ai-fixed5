use tooncraft_engine::easing::{EaseKind, Easing};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::keyframes::{KeyValue, OPACITY, ROTATION};
use tooncraft_engine::project::Project;

use super::*;
use crate::editor::reorder::{SWIPE_BACK_SECONDS, SWIPE_STRIP};
use crate::editor::{KeyLabelRelease as R, Viewport};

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
    let index = e.selected_drawing_layer();
    let l = &mut e.current_drawing_mut().unwrap().layers[index];
    let linear = Easing::new(EaseKind::Linear);
    for (channel, keys) in [(OPACITY, vec![(0, 1.0), (3, 0.5), (6, 0.2)]), (ROTATION, vec![(0, 0.0), (6, 2.0)])] {
        for (f, v) in keys {
            super::super::key(&mut l.keyframes, channel, f, KeyValue::Float(v), &linear, None);
        }
    }
    e
}

/// Property row `label`'s place.
fn row(e: &Editor, label: &str) -> usize {
    e.key_rows().iter().position(|r| r.label == label).unwrap()
}

/// The selected rows' places.
fn selected(e: &Editor) -> Vec<usize> {
    e.key_rows().iter().enumerate().filter(|(_, r)| r.selected).map(|(i, _)| i).collect()
}

/// A press on row `r`'s label at (10, 10) through `moves` (offsets from there), let go at `now`.
fn press(e: &mut Editor, r: usize, moves: &[(f32, f32)], now: f64) -> R {
    assert!(e.key_label_press(r, Vec2::new(10.0, 10.0)));
    for (i, (dx, dy)) in moves.iter().enumerate() {
        e.key_label_move(Vec2::new(10.0 + dx, 10.0 + dy), now - 0.05 * (moves.len() - i) as f64);
    }
    e.key_label_release(now)
}

/// A press on the header over row `r`, as [`press`].
fn header_press(e: &mut Editor, r: usize, moves: &[(f32, f32)], now: f64) -> R {
    assert!(e.key_header_press(r, Vec2::new(10.0, 10.0)));
    for (i, (dx, dy)) in moves.iter().enumerate() {
        e.key_label_move(Vec2::new(10.0 + dx, 10.0 + dy), now - 0.05 * (moves.len() - i) as f64);
    }
    e.key_label_release(now)
}

/// The rows whose header is selected.
fn headers_selected(e: &Editor) -> Vec<usize> {
    e.key_rows().iter().enumerate().filter(|(_, r)| r.header_selected).map(|(i, _)| i).collect()
}

#[test]
fn a_header_swiped_joins_the_selection_alone_and_leaves_it_again() {
    let mut e = editor();
    assert!(e.add_effect(false, tooncraft_engine::effects::DROP_SHADOW));
    let headers: Vec<usize> =
        e.key_rows().iter().enumerate().filter(|(_, r)| r.header.is_some()).map(|(i, _)| i).collect();
    assert_eq!(headers, [0, 4]);
    let (rot, pos) = (row(&e, "Rotation"), row(&e, "Position"));
    assert_eq!(press(&mut e, rot, &[], 1.0), R::Tap { menu: false });
    // the layer's header swiped right: it joins alone (none of its rows), Rotation still the row
    // the menu acts on
    assert_eq!(header_press(&mut e, 4, &[(12.0, 1.0), (40.0, 2.0)], 2.0), R::Swiped);
    assert_eq!(headers_selected(&e), [4]);
    assert_eq!(selected(&e), [rot]);
    assert_eq!((e.tapped_key_row(), e.key_pick.header), (Some(rot), false));
    // the shadow's header too; then a row swiped in keeps both headers
    assert_eq!(header_press(&mut e, 0, &[(15.0, 0.0)], 3.0), R::Swiped);
    assert_eq!(headers_selected(&e), [0, 4]);
    assert_eq!(press(&mut e, pos, &[(15.0, 0.0)], 4.0), R::Swiped);
    assert_eq!(headers_selected(&e), [0, 4]);
    assert_eq!(selected(&e), [pos, rot]);
    // a tap on a selected header: its menu at once, the selection kept
    assert_eq!(header_press(&mut e, 4, &[], 5.0), R::Tap { menu: true });
    assert_eq!((e.tapped_key_row(), e.key_pick.header), (Some(4), true));
    assert_eq!(headers_selected(&e), [0, 4]);
    assert_eq!(selected(&e), [pos, rot]);
    // swiped out again: the one the menu acted on goes with it
    assert_eq!(header_press(&mut e, 4, &[(15.0, 0.0)], 6.0), R::Swiped);
    assert_eq!(headers_selected(&e), [0]);
    assert_eq!((e.tapped_key_row(), e.key_pick.header), (None, false));
    // a tap on a header not selected: it and its rows alone
    assert_eq!(header_press(&mut e, 4, &[], 7.0), R::Tap { menu: false });
    assert_eq!(headers_selected(&e), [4]);
    assert_eq!(selected(&e), [4, 5, 6, 7]);
    // a row not selected tapped: it alone, the header let go
    assert_eq!(press(&mut e, 0, &[], 8.0), R::Tap { menu: false });
    assert!(headers_selected(&e).is_empty());
    assert_eq!(selected(&e), [0]);
    // the header's label is the one that slides
    assert!(e.key_header_press(4, Vec2::new(10.0, 10.0)));
    e.key_label_move(Vec2::new(30.0, 10.0), 9.0);
    assert_eq!(e.key_label_slide(9.0), Some(KeyLabelSlide { row: 4, header: true, offset: 20.0 }));
    assert_eq!(e.key_label_release(9.1), R::Swiped);
    // a row hidden above it: the header's selection follows its section (now over row 3)
    assert_eq!(headers_selected(&e), [4]);
    assert!(e.hide_key_row(0));
    assert_eq!(headers_selected(&e), [3]);
    assert!(selected(&e).is_empty());
    // no header over a row: no press, no swipe
    assert!(!e.key_header_press(1, Vec2::ZERO));
    assert!(!e.swipe_key_header(1));
    assert!(!e.swipe_key_header(99));
}

#[test]
fn a_swipe_to_the_right_puts_a_property_row_in_the_selection_and_another_takes_it_out() {
    let mut e = editor();
    let (rot, opa) = (row(&e, "Rotation"), row(&e, "Opacity"));
    // a tap (a little wobble) picks Rotation alone, a second its menu; a key of it selected
    assert_eq!(press(&mut e, rot, &[(3.0, 2.0)], 1.0), R::Tap { menu: false });
    assert_eq!(selected(&e), [rot]);
    // (no key menu at a first tap)
    assert!(e.tap_key(rot, 7).is_none());
    let keys = e.picked_keys();
    assert_eq!(keys.len(), 1);
    // Opacity swiped right: it joins Rotation, the key and the row tapped last stay, no menu
    assert_eq!(press(&mut e, opa, &[(12.0, 1.0), (30.0, 2.0), (45.0, 3.0)], 2.0), R::Swiped);
    let mut both = vec![rot, opa];
    both.sort_unstable();
    assert_eq!(selected(&e), both);
    assert_eq!(e.picked_keys(), keys);
    assert_eq!(e.tapped_key_row(), Some(rot));
    // swiped again it leaves; Rotation swiped, the last one, leaves too: none selected
    assert_eq!(press(&mut e, opa, &[(15.0, 0.0)], 3.0), R::Swiped);
    assert_eq!(selected(&e), [rot]);
    assert_eq!(press(&mut e, rot, &[(15.0, 0.0)], 4.0), R::Swiped);
    assert!(selected(&e).is_empty());
    assert_eq!(e.tapped_key_row(), None);
    // swiped into an empty selection: alone; a tap on it then opens its menu
    assert_eq!(press(&mut e, opa, &[(20.0, -2.0)], 5.0), R::Swiped);
    assert_eq!(selected(&e), [opa]);
    assert_eq!(press(&mut e, opa, &[], 6.0), R::Tap { menu: true });
    // the press is over
    assert!(!e.key_label_pressed());
}

#[test]
fn only_a_level_move_to_the_right_swipes_and_the_label_follows_then_goes_back() {
    let mut e = editor();
    let (rot, opa) = (row(&e, "Rotation"), row(&e, "Opacity"));
    assert_eq!(press(&mut e, rot, &[], 1.0), R::Tap { menu: false });
    // to the left: the label doesn't move, nothing changes
    assert_eq!(press(&mut e, opa, &[(-20.0, 0.0), (-60.0, 1.0)], 2.0), R::Ignored);
    assert_eq!(selected(&e), [rot]);
    // up or down before anything else: neither a tap nor a swipe
    assert_eq!(press(&mut e, opa, &[(2.0, 14.0), (40.0, 14.0)], 3.0), R::Ignored);
    assert_eq!(selected(&e), [rot]);
    // a swipe that turns down within its first moves is called off
    assert_eq!(press(&mut e, opa, &[(14.0, 1.0), (16.0, 30.0)], 4.0), R::Ignored);
    assert_eq!(selected(&e), [rot]);
    // the label follows the pointer, dragging behind it past the strip, and goes back once let go
    assert!(e.key_label_press(opa, Vec2::new(10.0, 10.0)));
    e.key_label_move(Vec2::new(40.0, 11.0), 5.0);
    assert_eq!(e.key_label_slide(5.0), Some(KeyLabelSlide { row: opa as u32, header: false, offset: 30.0 }));
    assert!(e.key_label_pressed());
    e.key_label_move(Vec2::new(210.0, 12.0), 5.1);
    let far = e.key_label_slide(5.1).unwrap().offset;
    assert!(far > SWIPE_STRIP && far < 200.0, "{far}");
    assert_eq!(e.key_label_release(5.2), R::Swiped);
    assert!(!e.key_label_pressed());
    let half = e.key_label_slide(5.2 + SWIPE_BACK_SECONDS / 2.0).unwrap().offset;
    assert!(half > 0.0 && half < far, "{half}");
    assert_eq!(e.key_label_slide(5.2 + SWIPE_BACK_SECONDS), None);
    // called off by the system: nothing changes, the label goes back
    assert!(e.key_label_press(rot, Vec2::new(10.0, 10.0)));
    e.key_label_move(Vec2::new(30.0, 10.0), 6.0);
    e.key_label_cancel(6.0);
    assert!(!e.key_label_pressed());
    assert!(e.key_label_slide(6.05).is_some_and(|s| s.offset > 0.0));
    assert_eq!(e.key_label_release(6.1), R::Ignored);
    // no such row
    assert!(!e.key_label_press(99, Vec2::ZERO));
    assert!(!e.swipe_key_row(99));
}

#[test]
fn the_rectangle_takes_the_headers_it_spans_and_a_header_alone_acts_on_nothing() {
    use crate::editor::KeyRowAction as A;
    use crate::editor::clipboard::Copied;
    let mut e = editor();
    assert!(e.add_effect(false, tooncraft_engine::effects::DROP_SHADOW));
    // the shadow's header on line 0 over its four rows (lines 1 to 4), the layer's on line 5 over
    // Position, Rotation, Scale and Opacity (rows 4 to 7, lines 6 to 9)
    let band = e.key_band_top_of(e.layer).unwrap();
    let line = |l: u32| band + l as f32 * crate::chrome::KEY_ROW + 15.0;
    let fw = 40.0;
    // over the layer's header and its first two rows: the header and those rows
    e.select_keys_in(Vec2::new(0.0, line(5)), Vec2::new(10.0 * fw, line(7)), fw);
    assert_eq!((headers_selected(&e), selected(&e)), (vec![4], vec![4, 5]));
    // from the shadow's last row to the layer's header: that row and the header
    e.select_keys_in(Vec2::new(0.0, line(4)), Vec2::new(fw, line(5)), fw);
    assert_eq!((headers_selected(&e), selected(&e)), (vec![4], vec![3]));
    // over both headers' sections: both headers
    e.select_keys_in(Vec2::new(0.0, line(0)), Vec2::new(fw, line(9)), fw);
    assert_eq!(headers_selected(&e), [0, 4]);
    assert_eq!(selected(&e), (0..8).collect::<Vec<_>>());
    // rows alone: no header
    e.select_keys_in(Vec2::new(0.0, line(6)), Vec2::new(fw, line(6)), fw);
    assert!(headers_selected(&e).is_empty());
    assert_eq!(selected(&e), [4]);
    // the layer's Opacity keys copied (the shadow has an Opacity row of its own, above)
    let opa = e.key_rows().iter().rposition(|r| r.label == "Opacity").unwrap();
    assert_eq!(opa, 7);
    e.pick_key_row(Some(opa));
    assert!(e.tap_key_row(opa));
    assert!(e.key_row_action(A::Copy));
    fn copied(e: &Editor) -> Vec<(String, usize)> {
        match &e.clipboard {
            Some(Copied::Keys(k)) => k.iter().map(|c| (c.id.clone(), c.keys.len())).collect(),
            _ => Vec::new(),
        }
    }
    let held = copied(&e);
    assert_eq!(held, [(OPACITY.to_owned(), 3)]);
    // the layer's header alone: swiped in, the row swiped out, then tapped for its menu
    assert!(e.swipe_key_header(4));
    assert!(e.swipe_key_row(opa));
    assert_eq!((headers_selected(&e), selected(&e)), (vec![4], vec![]));
    assert!(e.tap_key_header(4));
    // its menu offers no Paste (nothing of the header's takes keys); Copy keeps the clipboard,
    // Delete Keyframes, Add Keyframe and Delete Keyframe change nothing
    assert_eq!(e.key_row_menu(), vec![vec![A::Hide], vec![A::Copy], vec![A::DeleteKeyframes]]);
    let before = e.current_drawing().unwrap().layers[e.selected_drawing_layer()].keyframes.clone();
    assert!(e.key_row_action(A::Copy));
    assert_eq!(copied(&e), held);
    assert!(!e.key_row_action(A::DeleteKeyframes));
    assert!(!e.add_keyframe());
    assert!(!e.delete_keyframe());
    assert_eq!(e.current_drawing().unwrap().layers[e.selected_drawing_layer()].keyframes, before);
    // the curves' buttons show; the curves bring the alert (no key to show)
    assert!(e.key_picked());
    assert!(!e.open_curves());
    assert!(e.curves_alert().is_some());
}
