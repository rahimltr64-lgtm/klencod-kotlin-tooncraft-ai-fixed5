use super::*;
use crate::editor::Viewport;
use tooncraft_engine::project::Project;

fn settings(sensitivity: f32, frames: u32, invert: bool) -> PageFlipSettings {
    PageFlipSettings { sensitivity, frames, invert, ..PageFlipSettings::default() }
}

#[test]
fn the_travel_picks_whole_steps_over_the_sensitivitys_distance() {
    // 50 %, 10 frames: 100 points for all ten, 10 a frame, toward nothing
    let s = settings(0.5, 10, false);
    let steps: Vec<i32> =
        [0.0, 9.9, 10.0, -25.0, 99.9, 100.0, 150.0, -1000.0].iter().map(|dy| flip_steps(*dy, &s)).collect();
    assert_eq!(steps, [0, 0, 1, -2, 9, 10, 10, -10]);
    // 0 %: 200 points; from 98 % on: 4 points at the least
    assert_eq!((flip_steps(19.9, &settings(0.0, 10, false)), flip_steps(20.0, &settings(0.0, 10, false))), (0, 1));
    assert_eq!(flip_steps(199.0, &settings(0.0, 10, false)), 9);
    assert_eq!((flip_steps(0.4, &settings(1.0, 10, false)), flip_steps(4.0, &settings(1.0, 10, false))), (1, 10));
    assert_eq!(flip_steps(2.0, &settings(0.98, 10, false)), 5);
    // inverted, up is later; 1 and 50 frames either way at the most
    assert_eq!(flip_steps(-30.0, &settings(0.5, 10, true)), 3);
    assert_eq!(flip_steps(100.0, &settings(0.5, 1, false)), 1);
    assert_eq!(flip_steps(100.0, &settings(0.5, 80, false)), 50);
    assert_eq!(flip_steps(f32::NAN, &s), 0);
    // the numbers' sizes: 20 up to two digits, then 64 × 0.8 shared out
    assert_eq!((label_size(1), label_size(2), label_size(4)), (20.0, 20.0, 12.8));
    assert!((label_size(3) - 17.067).abs() < 1e-3);
}

#[test]
fn flipping_through_drawings_steps_from_the_one_the_frame_is_in() {
    let starts = [1, 5, 9, 12];
    assert_eq!((start_index(&starts, 7), start_index(&starts, 12), start_index(&starts, 30)), (1, 3, 3));
    assert_eq!(start_index(&[3, 8], 1), 0);
    // a row with drawings starting at 1, 5, 9 and 12, the frame 7
    let mut e = Editor::new(Project::new("t", 200, 100, 24));
    e.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
    for (start, frame) in [(5, 5), (9, 9), (12, 12)] {
        e.go_to_frame(frame);
        e.add_drawing();
        assert_eq!(e.clip().unwrap().layers[0].drawings.last().map(|d| d.start), Some(start));
    }
    e.go_to_frame(7);
    let s = PageFlipSettings { drawings: true, ..PageFlipSettings::default() };
    let flip = Flip::begin(&e, s, [1, 2, 3], 100.0);
    // 10 points a step: +1 → 9, +5 → 12 (the last), −3 → 1 (the first)
    assert_eq!([110.0, 150.0, 70.0, 100.0].map(|y| flip.target(&e, y)), [9, 12, 1, 5]);
    // by frames, from 3: three back stops at 1
    e.go_to_frame(3);
    let flip = Flip::begin(&e, PageFlipSettings::default(), [1, 2, 3], 100.0);
    assert_eq!([65.0, 130.0].map(|y| flip.target(&e, y)), [1, 6]);
    assert_eq!(flip.back_to(), Some(3));
    let stays = Flip::begin(&e, PageFlipSettings { reset: false, ..PageFlipSettings::default() }, [1, 2, 3], 0.0);
    assert_eq!(stays.back_to(), None);
}

#[test]
fn the_wheel_stands_left_of_the_right_bar_halfway_down_the_free_canvas() {
    let mut e = Editor::new(Project::new("t", 200, 100, 24));
    // density 2; the bars: left 50, top 50, right 50, bottom (the timeline) 150 points
    e.set_viewport(Viewport { width: 1488.0, height: 2266.0, density: 2.0, insets: [100.0, 100.0, 100.0, 300.0] });
    e.go_to_frame(5);
    let mut flip = Flip::begin(&e, PageFlipSettings::default(), [1, 2, 3], 1000.0);
    assert!(flip.wheel(&e).is_none(), "not before the fingers move");
    flip.shown = true;
    e.go_to_frame(8);
    let w = flip.wheel(&e).unwrap();
    // x: 744 − 50 − 8 − 64; the free height 1133 − 50 − 150 = 933: half of it, a quarter down
    assert_eq!((w.x, w.width, w.height, w.y), (622.0, 64.0, 466.5, 50.0 + 233.25));
    let middle = w.y + w.height / 2.0;
    assert_eq!((w.band_x, w.band_width, w.band_y, w.band_height), (631.0, 46.0, middle - 16.75, 33.5));
    // frames 1 to 15 (5 ± 10), the current one, 8, in the middle at full size and strength
    let eight = w.rows.iter().find(|r| r.text == "8").unwrap();
    assert_eq!((eight.y, eight.size, eight.squash, eight.alpha), (middle, 20.0, 1.0, 1.0));
    let texts: Vec<&str> = w.rows.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(texts.first().copied(), Some("1"));
    // those round it turn away: higher numbers lower down, squashed and fainter, as wide
    let nine = w.rows.iter().find(|r| r.text == "9").unwrap();
    assert!(nine.y > middle && nine.size == 20.0 && nine.squash < 1.0 && nine.alpha < 1.0);
    assert!(w.rows.windows(2).all(|p| p[0].y < p[1].y));
    assert_eq!((w.text_colour, w.band_colour), (0x808080, 0x2E767680));
    // fullscreen: 8 from the screen's edge
    e.set_viewport(Viewport { width: 1488.0, height: 2266.0, density: 2.0, insets: [0.0; 4] });
    assert_eq!(flip.wheel(&e).map(|w| (w.x, w.y, w.height)), Some((672.0, 283.25, 566.5)));
}

/// The wheel of a flip from frame 1 to frame 4 on the reference's landscape screen (1133 × 744
/// points at 2 pixels a point, the bars 50), the canvas free from 50 down to `free_bottom`.
fn measured_wheel(free_bottom: f32) -> PageFlipWheel {
    let mut e = Editor::new(Project::new("t", 1920, 1080, 24));
    let bottom = (744.0 - free_bottom) * 2.0;
    e.set_viewport(Viewport { width: 2266.0, height: 1488.0, density: 2.0, insets: [100.0, 100.0, 100.0, bottom] });
    let mut flip = Flip::begin(&e, PageFlipSettings::default(), [1, 2, 3], 600.0);
    flip.shown = true;
    e.go_to_frame(4);
    flip.wheel(&e).unwrap()
}

#[test]
fn the_wheel_turns_its_rows_round_a_drum_as_measured() {
    // the timeline folded: the free canvas 50–674, the wheel 312 tall, its middle 362 (as measured);
    // the column 1011–1075, 8 left of the bar at 1083
    let w = measured_wheel(674.0);
    let middle = w.y + w.height / 2.0;
    assert_eq!((w.x, w.width, w.height, middle), (1011.0, 64.0, 312.0, 362.0));
    // the band: the capture's #767680 at 18 % (230 / 230 / 232 over white, 38 / 38 / 40 over
    // #141414), a capsule 2040–2132 × 690.5–757.5 pixels: 46 × 33.5 points, 9 in from each side
    let over = |under: f32, c: u32| {
        under + (((w.band_colour >> c) & 0xFF) as f32 - under) * (w.band_colour >> 24) as f32 / 255.0
    };
    assert_eq!(
        [over(255.0, 16), over(255.0, 0), over(20.0, 16), over(20.0, 0)].map(f32::round),
        [230.0, 232.0, 38.0, 39.0]
    );
    assert_eq!((w.band_x, w.band_x + w.band_width), (1020.0, 1066.0));
    assert_eq!((w.band_y, w.band_y + w.band_height, w.band_radius), (345.25, 378.75, 16.75));
    // the rows shown: 1–9 round 4 (the capture's), the drum radius about 112 and rows 32.5 apart
    let texts: Vec<&str> = w.rows.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(texts, ["1", "2", "3", "4", "5", "6", "7", "8", "9"]);
    assert!((drum_radius(312.0) - 112.34).abs() < 0.01);
    // the digits' middles from the middle row by ink (27-flip-png): −85.25, −61.5, −32, 0, +32,
    // +61.25, +85, +102.5, +111.75; their heights (pixels) 28 in the band, then 28, 25, 18, 12, 5
    let measured = [-85.25, -61.5, -32.0, 0.0, 32.0, 61.25, 85.0, 102.5, 111.75];
    let heights = [18.0, 25.0, 28.0, 28.0, 28.0, 25.0, 18.0, 12.0, 5.0];
    for ((row, m), h) in w.rows.iter().zip(measured).zip(heights) {
        let y = row.y - middle;
        assert!((y - m).abs() <= 1.0, "{}: {y} against {m}", row.text);
        let ours = 28.0 * row.squash;
        assert!((ours - h).abs() <= 2.0, "{}: {ours} px tall against {h}", row.text);
        assert_eq!(row.size, 20.0, "squashed, not shrunk");
    }
    // their strength: #808080 whole in the band, 0.36 beside it, 0.33 further (the capture's 59 and
    // 56 over #141414, 210 and 213 over white), fading near the wheel's ends: the capture's rows
    // read 0.32 three away (+85), 0.25 four away (+102.5) and 0.19 five away (+111.75) by their
    // brightest pixel over #141414
    let alphas: Vec<f32> = w.rows.iter().map(|r| r.alpha).collect();
    let capture = [0.32, 0.33, 0.36, 1.0, 0.36, 0.33, 0.32, 0.25, 0.19];
    for ((row, a), c) in w.rows.iter().zip(&alphas).zip(capture) {
        assert!((a - c).abs() <= 0.015, "{}: {a} against {c}", row.text);
    }
    assert_eq!(&alphas[1..6], [0.33, 0.36, 1.0, 0.36, 0.33]);
    let grey = |under: f32, a: f32| (under + (128.0 - under) * a).round();
    assert_eq!((grey(20.0, 0.36), grey(20.0, 0.33), grey(255.0, 0.36), grey(255.0, 0.33)), (59.0, 56.0, 209.0, 213.0));
}

#[test]
fn the_rows_fade_out_near_the_wheels_ends_on_the_screen() {
    // whole to 0.578 of half the height from the middle, gone at 0.908, whatever the height (a fit
    // of both captures' far rows: 102.5 and 111.75 of 156, 80 and 89.75 of 112.5)
    assert_eq!((wheel_fade(0.0, 312.0), wheel_fade(90.0, 312.0), wheel_fade(-90.0, 312.0)), (1.0, 1.0, 1.0));
    assert!((wheel_fade(102.5, 312.0) - 0.76).abs() < 0.01);
    assert!((wheel_fade(111.75, 312.0) - 0.58).abs() < 0.01);
    assert!((wheel_fade(80.0, 225.0) - 0.60).abs() < 0.01);
    assert!((wheel_fade(89.75, 225.0) - 0.33).abs() < 0.01);
    assert_eq!((wheel_fade(142.0, 312.0), wheel_fade(200.0, 312.0)), (0.0, 0.0));
    assert_eq!((wheel_fade(5.0, 0.0), wheel_fade(f32::NAN, 312.0)), (1.0, 1.0));
}

#[test]
fn the_wheel_with_the_timeline_open_has_a_smaller_drum() {
    // the free canvas 50–500: the wheel 225 tall, its middle 275; rows 1–8 round 4
    let w = measured_wheel(500.0);
    let middle = w.y + w.height / 2.0;
    assert_eq!((w.height, middle), (225.0, 275.0));
    assert!((drum_radius(225.0) - 89.94).abs() < 0.01);
    let texts: Vec<&str> = w.rows.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(texts, ["1", "2", "3", "4", "5", "6", "7", "8"]);
    // by ink (41-flip-white): −79.75, −60.25, −32.5, 0, +32.5, +60, +79.75, +89; heights 13, 22,
    // 28, 28, 28, 22, 13, 2 pixels
    let measured = [-79.75, -60.25, -32.5, 0.0, 32.5, 60.0, 79.75, 89.0];
    let heights = [13.0, 22.0, 28.0, 28.0, 28.0, 22.0, 13.0, 2.0];
    for ((row, m), h) in w.rows.iter().zip(measured).zip(heights) {
        assert!((row.y - middle - m).abs() <= 1.0, "{}: {} against {m}", row.text, row.y - middle);
        assert!((28.0 * row.squash - h).abs() <= 2.0, "{}: {} px", row.text, 28.0 * row.squash);
    }
    // the far rows fade: the capture's 0.20 three away (+80) and 0.11 four away (+89.75) over white
    let alphas: Vec<f32> = w.rows.iter().map(|r| r.alpha).collect();
    let capture = [0.20, 0.33, 0.36, 1.0, 0.36, 0.33, 0.20, 0.11];
    for ((row, a), c) in w.rows.iter().zip(&alphas).zip(capture) {
        assert!((a - c).abs() <= 0.015, "{}: {a} against {c}", row.text);
    }
}
