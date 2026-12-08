use super::*;
use crate::chrome::{rows_cap, timeline_height_dragged};
use crate::editor::Viewport;
use tooncraft_engine::project::Project;

/// The reference's landscape editor (744 points high).
const VIEW: f32 = 744.0;

/// An editor with eight rows (400 of rows, past the 200 the timeline shows), its timeline open.
fn editor() -> Editor {
    let mut p = Project::new("t", 40, 20, 24);
    let d = &mut p.scenes[0].layers[0].drawings[0];
    d.length = 4;
    d.layers[0].pixels.paste(10, 5, 4, 4, &[255, 0, 0, 255].repeat(16));
    let mut e = Editor::new(p);
    e.set_viewport(Viewport { width: 1133.0, height: VIEW, density: 1.0, insets: [0.0; 4] });
    for _ in 0..7 {
        assert!(e.add_layer());
    }
    e.set_timeline_expanded(true);
    e
}

/// The timeline's height as the interfaces lay it: its rows and the paper's.
fn height(e: &Editor) -> f32 {
    let rows = e.timeline().rows.len() as u32 + 1;
    timeline_height_dragged(rows, 0, false, true, e.timeline_dragged_height(), VIEW)
}

#[test]
fn a_press_held_a_tenth_of_a_second_takes_the_timelines_top_edge_along() {
    let mut e = editor();
    // nine rows (the paper's too) of 50 under the bars' 124: the rows' area at its 200
    assert_eq!(height(&e), 324.0);
    let top = VIEW - 324.0;
    e.header_down(500.0, top + 20.0, top, VIEW, 0.0, false);
    // before the tenth of a second nothing moves, even moving a little
    assert!(!e.header_move(500.0, top + 25.0, 0.05));
    assert_eq!(e.timeline_dragged_height(), None);
    // held: the edge stays where it is until the press moves (the height as it shows)
    assert!(!e.header_move(500.0, top + 25.0, 0.12));
    assert_eq!((e.timeline_dragged_height(), height(&e)), (Some(324.0), 324.0));
    // 100 up: the edge 100 up, the grab kept (a button under it no longer acts)
    assert!(e.header_move(500.0, top - 75.0, 0.2));
    assert_eq!((e.timeline_dragged_height(), height(&e)), (Some(424.0), 424.0));
    // far up: the height as tall as the rows (450 with the paper's) and no more
    assert!(e.header_move(500.0, 0.0, 0.3));
    assert_eq!(height(&e), 124.0 + 450.0);
    // the editor's room: 0.9 of (744 - 100) less the bars, rows past it scroll
    for _ in 0..4 {
        assert!(e.add_layer());
    }
    assert!((height(&e) - 579.6).abs() < 1e-3, "{}", height(&e));
    assert!((rows_cap(e.timeline_dragged_height(), VIEW, false) - 455.6).abs() < 1e-3);
    // far down: one row's 50 at least
    e.header_move(500.0, VIEW - 2.0, 0.4);
    assert_eq!(height(&e), 174.0);
    // let go 200 above the bottom: kept there (with the 25 it was taken by)
    let lift = e.header_up(500.0, VIEW - 200.0, 0.5);
    assert_eq!(lift, HeaderLift { held: true, dragged: true });
    assert_eq!(e.timeline_dragged_height(), Some(225.0));
    assert_eq!(height(&e), 225.0);
    // the press is over
    assert!(!e.header_move(500.0, 100.0, 0.6));
    assert_eq!(e.timeline_dragged_height(), Some(225.0));
}

#[test]
fn a_press_that_moves_first_or_lifts_at_once_drags_nothing_and_a_slow_tap_still_taps() {
    let mut e = editor();
    let top = VIEW - 324.0;
    // 12 across before the tenth: called off, even held after
    e.header_down(500.0, top + 20.0, top, VIEW, 0.0, false);
    assert!(!e.header_move(512.0, top + 20.0, 0.05));
    assert!(!e.header_move(512.0, top - 80.0, 0.3));
    assert_eq!(e.header_up(512.0, top - 80.0, 0.4), HeaderLift { held: false, dragged: false });
    assert_eq!(e.timeline_dragged_height(), None);
    // a quick tap: a tap (and with no dragged height, no menu)
    e.header_down(500.0, top + 20.0, top, VIEW, 1.0, false);
    assert_eq!(e.header_up(500.0, top + 20.0, 1.05), HeaderLift { held: false, dragged: false });
    assert!(!e.header_menu());
    // a slow tap with a little shake: held where it went down (the edge 3 lower with it), a
    // button under it still acts
    e.header_down(500.0, top + 20.0, top, VIEW, 2.0, false);
    assert!(!e.header_move(500.0, top + 23.0, 2.12));
    assert_eq!(e.header_up(500.0, top + 23.0, 2.15), HeaderLift { held: true, dragged: false });
    assert_eq!((e.timeline_dragged_height(), height(&e)), (Some(321.0), 321.0));
    // the folded timeline takes no press
    e.set_timeline_expanded(false);
    e.header_down(500.0, VIEW - 30.0, VIEW - 50.0, VIEW, 3.0, false);
    assert!(!e.header_move(500.0, 100.0, 3.5));
    assert_eq!(e.timeline_dragged_height(), Some(321.0));
    // a bad number goes nowhere
    e.set_timeline_expanded(true);
    e.header_down(f32::NAN, top, top, VIEW, 4.0, false);
    assert!(!e.header_move(500.0, 100.0, 4.5));
    assert_eq!(e.timeline_dragged_height(), Some(321.0));
}

#[test]
fn the_header_menu_sets_the_height_back_and_each_clip_keeps_its_own_in_the_file() {
    let mut e = editor();
    let top = VIEW - 324.0;
    e.header_down(500.0, top + 10.0, top, VIEW, 0.0, false);
    e.header_up(500.0, top + 110.0, 0.3);
    assert_eq!(e.timeline_dragged_height(), Some(224.0));
    // the menu while open with a dragged height
    assert!(e.header_menu());
    e.set_timeline_expanded(false);
    assert!(!e.header_menu());
    e.set_timeline_expanded(true);
    // kept with the project and read back
    let saved = e.edit_state();
    assert_eq!(saved.scene_view(0).timeline_height, Some(224.0));
    let bytes = tooncraft_engine::projfile::write(&e.project, &saved, 0).unwrap();
    let back = tooncraft_engine::projfile::read(&bytes).unwrap();
    let mut f = Editor::new(Project::new("other", 10, 10, 24));
    f.open(back.project, &back.state);
    assert_eq!(f.timeline_dragged_height(), Some(224.0));
    // a symbol clip has its own: none until dragged; the scene's again on leaving (the first row,
    // the bottom one, made a symbol)
    e.select_layer(7);
    assert!(e.create_symbol_from_drawing(7, e.current_drawing_id().unwrap()));
    assert!(e.edit_clip(0));
    assert_eq!(e.timeline_dragged_height(), None);
    e.set_timeline_dragged_height(Some(300.0));
    assert!(e.leave_symbol());
    assert_eq!(e.timeline_dragged_height(), Some(224.0));
    assert!(e.edit_clip(0));
    assert_eq!(e.timeline_dragged_height(), Some(300.0));
    assert!(e.leave_symbol());
    // Reset Timeline Height to Default: its own again, the menu gone
    e.reset_timeline_height();
    assert_eq!((e.timeline_dragged_height(), e.header_menu()), (None, false));
    assert_eq!(e.edit_state().scene_view(0).timeline_height, None);
}

#[test]
fn a_press_on_a_header_button_never_drags_the_timeline_and_the_button_acts() {
    let mut e = editor();
    let top = VIEW - 324.0;
    // held 0.3 s on a button and dragged 50 up: the timeline stays, the lift no drag and no hold
    e.header_down(75.0, top + 25.0, top, VIEW, 0.0, true);
    assert!(!e.header_move(75.0, top + 25.0, 0.3));
    assert!(!e.header_move(75.0, top - 25.0, 0.6));
    let lift = e.header_up(75.0, top - 25.0, 0.7);
    assert_eq!(lift, HeaderLift { held: false, dragged: false });
    assert_eq!(e.timeline_dragged_height(), None);
    // the room beside it still drags
    e.header_down(285.0, top + 25.0, top, VIEW, 1.0, false);
    e.header_move(285.0, top + 25.0, 1.3);
    e.header_up(285.0, top - 25.0, 1.6);
    assert_eq!(e.timeline_dragged_height(), Some(374.0));
}
