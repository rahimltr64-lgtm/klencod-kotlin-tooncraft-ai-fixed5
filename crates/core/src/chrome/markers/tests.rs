use super::*;

fn marker(index: u32, start: u32, end: u32, comment: &str) -> MarkerInfo {
    MarkerInfo { index, start, end, comment: comment.to_owned(), colour: 0x7EC1D2, own_colour: false, looped: false }
}

fn pairs(v: &[f32]) -> Vec<(f32, f32)> {
    v.chunks(2).map(|p| (p[0], p[1])).collect()
}

#[test]
fn a_one_frame_marker_is_a_pin_on_its_frames_left_edge_over_a_pill_as_wide_as_its_text() {
    // frame 3 starts at 1 + 2 × 80 = 161 from the cells' left
    let v = marker_strip(vec![marker(0, 3, 3, "Walk")], vec![40.0], 80.0, 0.0, 800.0);
    let v = &v[0];
    assert_eq!(crate::chrome::frame_x(3, 80.0, 0.0), 161.0);
    // the pill: the text (40) and its room (8 + 6) is under a frame, so a frame wide, centred
    assert_eq!(v.pill, Bounds { x: 161.0, y: 2.0, width: 80.0, height: 18.0 });
    assert!(v.centred);
    assert_eq!((v.text_left, v.text_right), (174.0, 230.0));
    // the view starts 8 before the edge, 8 more than the pill: 153, 88 wide, the strip's height
    assert_eq!(v.hit, Bounds { x: 153.0, y: 0.0, width: 88.0, height: 20.0 });
    // the pin: 16 across the top, its shoulders 7 down, its point 16 down on the edge
    assert_eq!(pairs(&v.outline), vec![(153.0, 0.0), (169.0, 0.0), (169.0, 7.0), (161.0, 16.0), (153.0, 7.0)]);
    assert_eq!(v.pieces.len(), 1);
}

#[test]
fn a_one_frame_pill_grows_with_its_text_but_stops_at_the_next_marker() {
    let list = vec![marker(1, 3, 3, "A long comment"), marker(0, 5, 6, "")];
    // 200 of text wants 224; the next marker starts two frames on (160)
    let v = marker_strip(list.clone(), vec![200.0, 0.0], 80.0, 0.0, 800.0);
    assert_eq!(v[0].pill.width, 160.0);
    assert_eq!(v[0].hit.width, 168.0);
    // as measured: 69.6 of text makes a pill 94 wide (whole points up), 113.4 one 138
    let v = marker_strip(list.clone(), vec![69.6, 0.0], 80.0, 0.0, 800.0);
    assert_eq!(v[0].pill.width, 94.0);
    let v = marker_strip(list, vec![113.4, 0.0], 80.0, 0.0, 800.0);
    assert_eq!(v[0].pill.width, 138.0);
    // the marker it stops at comes after it (drawn over it), its index kept
    assert_eq!((v[0].index, v[1].index), (1, 0));
}

#[test]
fn a_range_is_a_bracket_from_its_first_frames_left_edge_to_its_last_frames_right_edge() {
    let v = marker_strip(vec![marker(0, 3, 7, "Run")], vec![30.0], 80.0, 0.0, 800.0);
    let v = &v[0];
    // its pill exactly over frames 3–7 (161 to 561), text from the left
    assert_eq!(v.pill, Bounds { x: 161.0, y: 2.0, width: 400.0, height: 18.0 });
    assert!(!v.centred);
    assert_eq!(v.hit, Bounds { x: 153.0, y: 0.0, width: 408.0, height: 20.0 });
    let o = pairs(&v.outline);
    // the bar runs 8 past both points; the points on 161 and 561 (frame 8's left edge)
    assert_eq!(o[0], (153.0, 0.0));
    assert_eq!(o[1], (569.0, 0.0));
    assert_eq!(o[3], (561.0, 16.0));
    assert_eq!(o[6], (161.0, 16.0));
    assert_eq!(crate::chrome::frame_x(8, 80.0, 0.0), 561.0);
    // the bar 3 tall, the half pins' shoulders 7 down
    assert_eq!((o[4], o[5], o[7]), ((561.0, 3.0), (161.0, 3.0), (153.0, 7.0)));
    // filled as three convex pieces: the bar and the two half pins
    assert_eq!(v.pieces.len(), 3);
}

#[test]
fn markers_off_the_shown_frames_are_left_out_unless_their_comment_may_reach_in() {
    // scrolled 800: the first frame shown is 10 (its last point)
    assert_eq!(crate::chrome::frame_at(0.0, 80.0, 800.0), 10);
    let short = marker(0, 1, 1, "0123456789");
    let long = marker(0, 1, 1, &"x".repeat(100));
    // ten letters guess 110 (a frame more): reach frame 2; a hundred: 1100 (13 frames), frame 14
    assert!(marker_strip(vec![short], vec![100.0], 80.0, 800.0, 400.0).is_empty());
    assert_eq!(marker_strip(vec![long], vec![900.0], 80.0, 800.0, 400.0).len(), 1);
    // past the right end: out
    assert!(marker_strip(vec![marker(0, 30, 31, "")], vec![0.0], 80.0, 0.0, 400.0).is_empty());
    // scrolled, a marker moves left with its frames
    let v = marker_strip(vec![marker(0, 12, 12, "")], vec![0.0], 80.0, 800.0, 400.0);
    assert_eq!(v[0].pill.x, 81.0);
}

#[test]
fn a_tap_on_the_ruler_reaches_the_cursor_then_a_marker_then_a_frame() {
    let views = marker_strip(vec![marker(0, 2, 2, ""), marker(1, 3, 5, "")], vec![0.0, 0.0], 80.0, 0.0, 800.0);
    // the current frame 4: its tab from 240 to 322, under the strip (from 20)
    assert_eq!(ruler_tap(250.0, 30.0, 4, 80.0, 0.0, true, views.clone(), 1.0), RulerTap::Cursor);
    // in the strip over the tab: the bracket of 3–5 (153 … 401)
    assert_eq!(ruler_tap(250.0, 10.0, 4, 80.0, 0.0, true, views.clone(), 1.0), RulerTap::Marker { index: 1 });
    // where the pin of 2 (73–161) and the bracket (153–) meet, the later one is on top
    assert_eq!(ruler_tap(155.0, 10.0, 4, 80.0, 0.0, true, views.clone(), 1.0), RulerTap::Marker { index: 1 });
    assert_eq!(ruler_tap(100.0, 10.0, 4, 80.0, 0.0, true, views.clone(), 1.0), RulerTap::Marker { index: 0 });
    // past the markers in the strip, and in the numbers' row off the tab: frames
    assert_eq!(ruler_tap(500.0, 10.0, 4, 80.0, 0.0, true, views.clone(), 1.0), RulerTap::Frame { frame: 7 });
    assert_eq!(ruler_tap(100.0, 30.0, 4, 80.0, 0.0, true, views, 1.0), RulerTap::Frame { frame: 2 });
    // markers scrolled out of sight: the strip is still there, the cursor under it
    assert_eq!(ruler_tap(250.0, 5.0, 4, 80.0, 0.0, true, Vec::new(), 1.0), RulerTap::Frame { frame: 4 });
    // no markers: the cursor fills the ruler's height
    assert_eq!(ruler_tap(250.0, 5.0, 4, 80.0, 0.0, false, Vec::new(), 1.0), RulerTap::Cursor);
    assert_eq!(ruler_tap(330.0, 5.0, 4, 80.0, 0.0, false, Vec::new(), 1.0), RulerTap::Frame { frame: 5 });
}

#[test]
fn the_ruler_is_50_with_markers_its_numbers_20_down() {
    assert_eq!((ruler_height(true), ruler_height(false)), (50.0, 30.0));
    assert_eq!((ruler_numbers_top(true), ruler_numbers_top(false)), (20.0, 0.0));
}

#[test]
fn the_strip_colours_are_the_foreground_over_the_ruler_and_its_grounds() {
    let d = marker_looks(false);
    assert_eq!(d, MarkerLooks { pill: 0xC4C4C4, text: 0x191919, edge: 0x1E1E1E, value: 0xFFFFFF });
    let l = marker_looks(true);
    assert_eq!(l, MarkerLooks { pill: 0x424242, text: 0xBEBEBE, edge: 0xC8C8C8, value: 0x000000 });
}

#[test]
fn the_cursor_menu_is_three_buttons_312_by_44_with_lines_between() {
    let m = cursor_menu_layout();
    assert_eq!((m.width, m.height), (312.0, 44.0));
    assert_eq!((m.start.width, m.marker.x, m.marker.width, m.end.x), (104.0, 104.0, 104.0, 208.0));
    // 2 wide, 0.7 of the height (30.8), centred on 104 and 208
    let l = &m.lines;
    assert_eq!((l[0].x, l[1].x, l[0].width), (103.0, 207.0, 2.0));
    assert!((l[0].height - 30.8).abs() < 1e-4 && (l[0].y - 6.6).abs() < 1e-4);
}

#[test]
fn the_info_lays_its_controls_as_measured() {
    let i = marker_info_layout();
    assert_eq!((i.width, i.height), (300.0, 250.0));
    assert_eq!(i.from, Bounds { x: 12.0, y: 12.0, width: 108.0, height: 32.0 });
    assert_eq!(i.to, Bounds { x: 130.0, y: 12.0, width: 108.0, height: 32.0 });
    assert_eq!(i.swatch, Bounds { x: 254.0, y: 12.0, width: 30.0, height: 30.0 });
    assert_eq!(i.loop_button, Bounds { x: 244.0, y: 58.0, width: 50.0, height: 50.0 });
    assert_eq!(i.comment, Bounds { x: 12.0, y: 56.0, width: 226.0, height: 182.0 });
    assert_eq!(i.delete, Bounds { x: 242.0, y: 192.0, width: 54.0, height: 54.0 });
}

#[test]
fn the_picker_fits_three_cells_a_row_in_the_panel() {
    let cells = marker_picker_cells(4, 300.0);
    let xs: Vec<f32> = cells.iter().map(|c| c.cell.x).collect();
    assert_eq!(xs, vec![15.0, 110.0, 205.0, 15.0]);
    assert_eq!((cells[0].cell.y, cells[3].cell.y), (20.0, 140.0));
    // the picture square and centred across the cell, the comment 8 under it
    assert_eq!(cells[0].picture, Bounds { x: 17.25, y: 20.0, width: 75.5, height: 75.5 });
    assert_eq!(cells[0].name.y, 103.5);
    assert_eq!(marker_picker_height(4, 300.0), 290.0);
    assert_eq!(marker_picker_height(0, 300.0), 70.0);
    // a wider grid spreads the gaps: 400 wide fits 4 (370 of room: gaps 16.67)
    let wide = marker_picker_cells(4, 400.0);
    assert!((wide[1].cell.x - (15.0 + 80.0 + 50.0 / 3.0)).abs() < 1e-3);
}

#[test]
fn the_info_points_at_the_shown_part_of_its_marker() {
    // the pin of frame 1 (213 - 220 = -7 … 81 from the cells' left): its middle at the strip's top
    let hit = Bounds { x: -7.0, y: 0.0, width: 88.0, height: 20.0 };
    assert_eq!(marker_info_anchor(hit, 900.0, false), vec![37.0, 0.0]);
    // the first marker, made by Set Marker as the ruler grows: 20 lower, its part from the cells'
    // left (the capture's 260.5 for the pin's 257)
    assert_eq!(marker_info_anchor(hit, 900.0, true), vec![40.5, 20.0]);
    // a bracket running past the cells' right end: the shown part's middle
    let long = Bounds { x: 700.0, y: 0.0, width: 400.0, height: 20.0 };
    assert_eq!(marker_info_anchor(long, 900.0, false)[0], 800.0);
}

#[test]
fn the_loops_band_spans_its_frames_over_the_numbers_under_the_strip() {
    // frames 2 to 4, 80 wide, unscrolled: from frame 2's left (1 + 80) to frame 4's right
    let b = loop_band(2, 4, 80.0, 0.0, false);
    assert_eq!((b.x, b.width, b.y, b.height), (81.0, 240.0, 0.0, ruler_height(false)));
    // with markers, under their strip; scrolled, moved left with the frames
    let b = loop_band(2, 4, 80.0, 50.0, true);
    assert_eq!((b.x, b.y, b.height), (31.0, STRIP, RULER_WITH_MARKERS - STRIP));
    // one frame, a bound round the wrong way, a zero start: never negative, at least frame 1
    assert_eq!(loop_band(3, 3, 40.0, 0.0, false).width, 40.0);
    assert_eq!(loop_band(5, 2, 40.0, 0.0, false), loop_band(2, 5, 40.0, 0.0, false));
    assert_eq!(loop_band(0, 1, 40.0, 0.0, false).x, crate::chrome::frame_x(1, 40.0, 0.0));
    // the timeline says the loop's frames: unset, frame 1 to the clip's last
    let mut e = crate::editor::Editor::new(tooncraft_engine::project::Project::new("x", 16, 16, 24));
    let tl = e.timeline();
    assert!(!tl.looping && tl.loop_first == 1 && tl.loop_last == tl.length);
    e.go_to_frame(3);
    e.cursor_action(crate::editor::markers::CursorAction::Start);
    let tl = e.timeline();
    assert!(tl.looping && tl.loop_first == 3 && tl.loop_last == tl.length);
}

#[test]
fn on_a_phone_the_cursor_and_the_markers_take_taps_round_them_after_those_on_them() {
    // the tester's phone at 72 %: small targets grow 1.363 times
    let g = crate::interface_size::touch_growth(1.26, 280.0);
    let views = marker_strip(vec![marker(0, 2, 2, ""), marker(1, 6, 8, "")], vec![0.0, 0.0], 80.0, 0.0, 800.0);
    // the current frame 4: its tab 240–322 (82 wide, middle 281); grown, 225.1–336.9
    assert_eq!(ruler_tap(230.0, 30.0, 4, 80.0, 0.0, true, views.clone(), 1.0), RulerTap::Frame { frame: 3 });
    assert_eq!(ruler_tap(230.0, 30.0, 4, 80.0, 0.0, true, views.clone(), g), RulerTap::Cursor);
    assert_eq!(ruler_tap(336.0, 30.0, 4, 80.0, 0.0, true, views.clone(), g), RulerTap::Cursor);
    assert_eq!(ruler_tap(338.0, 30.0, 4, 80.0, 0.0, true, views.clone(), g), RulerTap::Frame { frame: 5 });
    // the strip's 20 units grown to 27.3 about its middle: a tap 3 under the strip, on the pin of
    // 2 (73–161), takes it on the phone and is frame 2's on a tablet
    assert_eq!(ruler_tap(100.0, 23.0, 4, 80.0, 0.0, true, views.clone(), 1.0), RulerTap::Frame { frame: 2 });
    assert_eq!(ruler_tap(100.0, 23.0, 4, 80.0, 0.0, true, views.clone(), g), RulerTap::Marker { index: 0 });
    // a tap on something as drawn is always that one, never a grown neighbour's: the cursor's own
    // tab under the strip, and the bracket's own box beside the pin's grown one
    assert_eq!(ruler_tap(245.0, 30.0, 4, 80.0, 0.0, true, views.clone(), g), RulerTap::Cursor);
    let pin = views[0].hit;
    let bracket = views[1].hit;
    assert!(bracket.x > pin.right());
    assert_eq!(ruler_tap(bracket.x + 1.0, 10.0, 4, 80.0, 0.0, true, views.clone(), g), RulerTap::Marker { index: 1 });
    // no growth below 1 and none from a number that isn't one
    for bad in [0.5, f32::NAN] {
        assert_eq!(ruler_tap(230.0, 30.0, 4, 80.0, 0.0, true, views.clone(), bad), RulerTap::Frame { frame: 3 });
    }
}
