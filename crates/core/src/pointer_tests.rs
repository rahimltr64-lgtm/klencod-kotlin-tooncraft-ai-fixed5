//! Pointer events reaching the session: a move never waits on a frame holding the session, and a
//! pointer's moves come in one go (the transform tool takes the last of them alone).

use std::time::{Duration, Instant};

use tooncraft_engine::geom::Vec2;
use tooncraft_engine::project::Project;
use tooncraft_engine::projfile::EditState;

use crate::editor::Tool;
use crate::settings::Pref;
use crate::touch::{Phase, PointerEvent, PointerKind, TouchOutcome};
use crate::{PointerSample, Session, SettingsControl};

/// A session on a 400 × 300 canvas with a square painted at (150..250, 100..200), fitted to a
/// 1000 × 800 screen, the transform tool in hand moving the layer itself (not its pixels).
fn session() -> std::sync::Arc<Session> {
    let s = Session::new();
    let mut p = Project::new("p", 400, 300, 24);
    p.scenes[0].layers[0].drawings[0].layers[0].pixels.paste(150, 100, 100, 100, &[0, 0, 0, 255].repeat(100 * 100));
    s.with(|st| st.editor.open(p, &EditState::default()));
    s.set_viewport(1000.0, 800.0, 1.0, 0.0, 0.0, 0.0, 0.0);
    s.fit();
    s.settings_toggle(SettingsControl::Pref { pref: Pref::PixelEditSwitching }, false);
    s.tap_tool(Tool::Pointer);
    s.set_transform_snapping(false);
    s
}

/// Canvas point `at` on the screen.
fn on_screen(s: &Session, at: (f32, f32)) -> (f32, f32) {
    let m = s.view_map();
    let [a, b, c, d, e, f] = [m[0], m[1], m[2], m[3], m[4], m[5]];
    (a * at.0 + c * at.1 + e, b * at.0 + d * at.1 + f)
}

fn event(phase: Phase, at: (f32, f32)) -> PointerEvent {
    PointerEvent {
        id: 1,
        phase,
        kind: PointerKind::Mouse,
        x: at.0,
        y: at.1,
        pressure: 1.0,
        radius: 0.0,
        tilt: 0.0,
        orientation: 0.0,
        time: 0.0,
    }
}

fn sample(at: (f32, f32)) -> PointerSample {
    PointerSample { x: at.0, y: at.1, pressure: 1.0, radius: 0.0, tilt: 0.0, orientation: 0.0, ago: 0.0 }
}

/// Where the layer's transform puts the square's middle (canvas units; (200, 150) unmoved).
fn place(s: &Session) -> Vec2 {
    s.edit(|e| {
        e.current_drawing()
            .and_then(|d| d.layers.first())
            .map_or(Vec2::ZERO, |l| l.transform.matrix().apply(Vec2::new(200.0, 150.0)))
    })
}

/// While a frame holds the session (here held for 300 ms), the moves of a transform drag return
/// at once and wait beside it; the next to hold the session takes them in, the last alone, and
/// the layer is where the pointer went.
#[test]
fn a_move_while_a_frame_holds_the_session_waits_beside_it_and_is_taken_in_next() {
    let s = session();
    let start = place(&s);
    let from = on_screen(&s, (200.0, 150.0));
    let to = on_screen(&s, (260.0, 190.0));
    s.pointer(event(Phase::Down, from));
    let before = s.revision();
    let longest = std::thread::scope(|scope| {
        let held = s.shared.state.lock();
        let mover = scope.spawn(|| {
            let mut longest = Duration::ZERO;
            for k in 1..=20 {
                let f = k as f32 / 20.0;
                let at = (from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f);
                let t = Instant::now();
                s.pointer(event(Phase::Move, at));
                s.pointer_moves(1, PointerKind::Mouse, vec![sample(at)]);
                s.pointer_predicted(
                    1,
                    PointerKind::Mouse,
                    vec![crate::PredictedPoint { x: at.0, y: at.1, pressure: 1.0 }],
                );
                let _ = s.touch_due();
                longest = longest.max(t.elapsed());
            }
            longest
        });
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
        mover.join().unwrap()
    });
    println!("the longest a move waited while a frame held the session: {longest:?}");
    assert!(longest < Duration::from_millis(50), "{longest:?}");
    // taken in by the next to hold the session: one move (the last) for the transform tool
    let after = s.revision();
    assert!(after.wrapping_sub(before) <= 2, "{before} then {after}");
    let moved = place(&s) - start;
    assert!((moved.x - 60.0).abs() < 0.01 && (moved.y - 40.0).abs() < 0.01, "{moved:?}");
    s.pointer(event(Phase::Up, to));
    assert!((place(&s).x - start.x - 60.0).abs() < 0.01);
    // one undo step
    s.edit(|e| e.undo());
    assert_eq!(place(&s), start);
}

/// A pointer's moves in one go: the transform tool takes the last alone (the session's revision
/// moves on once for ten places), a brush every place (a stroke round a corner passes through it).
#[test]
fn a_pointers_moves_in_one_go_take_the_last_alone_for_the_transform_tool_and_every_one_for_a_stroke() {
    let s = session();
    let start = place(&s);
    let from = on_screen(&s, (200.0, 150.0));
    s.pointer(event(Phase::Down, from));
    s.pointer(event(Phase::Move, on_screen(&s, (205.0, 150.0))));
    let before = s.revision();
    let samples: Vec<PointerSample> =
        (1..=10).map(|k| sample(on_screen(&s, (205.0 + 5.0 * k as f32, 150.0)))).collect();
    s.pointer_moves(1, PointerKind::Mouse, samples);
    let after = s.revision();
    assert_eq!(after.wrapping_sub(before), 1, "{before} then {after}");
    assert!((place(&s).x - start.x - 55.0).abs() < 0.01);
    s.pointer(event(Phase::Up, on_screen(&s, (255.0, 150.0))));
    // a brush (on a layer not moved): through the corner at (350, 50)
    let s = session();
    s.tap_tool(Tool::Brush);
    let corner = (350.0, 50.0);
    s.pointer(event(Phase::Down, on_screen(&s, (300.0, 50.0))));
    s.pointer_moves(
        1,
        PointerKind::Mouse,
        [(320.0, 50.0), (340.0, 50.0), corner, (350.0, 70.0), (350.0, 90.0)].map(|p| sample(on_screen(&s, p))).to_vec(),
    );
    s.pointer(event(Phase::Up, on_screen(&s, (350.0, 100.0))));
    let at_corner =
        s.edit(|e| e.current_drawing().and_then(|d| d.layers.first()).map_or([0; 4], |l| l.pixels.pixel_at(349, 51)));
    assert!(at_corner[3] > 0, "the stroke missed the corner: {at_corner:?}");
}

/// A two-finger event's sample: each finger's place, and how long before now it was taken.
type PinchStep = ((f32, f32), (f32, f32), f32);

/// Two fingers' places, as the interface hands over a two-finger event's samples: a place of
/// each in turn, in the order they happened, each with how long before now it was.
fn pinch_moves(s: &Session, steps: &[PinchStep]) {
    for &(a, b, ago) in steps {
        s.pointer_moves(1, PointerKind::Touch, vec![PointerSample { ago, ..sample(a) }]);
        s.pointer_moves(2, PointerKind::Touch, vec![PointerSample { ago, ..sample(b) }]);
    }
}

/// A slow pinch in whose samples come in together after the interface's thread stalled (a
/// tester's canvas glided back to the fit: every sample was stamped when it was handed over, so the
/// stalled 0.3 s of pinching counted as one sixtieth's step, shrinking the canvas below 0.85
/// in it, and the pinch was taken for a quick one): each sample keeps its own time, so the
/// canvas stays where the pinch left it. A pinch that is quick (half its spread in a step)
/// still fits the canvas, however late its samples come.
#[test]
fn a_slow_pinchs_samples_that_come_in_late_keep_their_own_times_and_fit_nothing() {
    let pinch = |ages: bool, steps: u32, each: f32| {
        let s = session();
        s.move_view(500.0, 400.0, 0.0, 0.0, 2.0, 0.0);
        let (y, mid) = (400.0, 500.0);
        let half = |k: u32| 200.0 * each.powi(k as i32);
        let age = |k: u32| if ages { (steps - k) as f32 / 60.0 } else { 0.0 };
        let down = if ages { (steps as f32 + 1.0) / 60.0 } else { 0.0 };
        assert!(s.pointer_now(1, Phase::Down, PointerKind::Touch, mid - 200.0, y, 1.0, 0.0, 0.0, 0.0, down).is_none());
        assert!(s.pointer_now(2, Phase::Down, PointerKind::Touch, mid + 200.0, y, 1.0, 0.0, 0.0, 0.0, down).is_none());
        let moves: Vec<_> = (1..=steps).map(|k| ((mid - half(k), y), (mid + half(k), y), age(k))).collect();
        pinch_moves(&s, &moves);
        // the next event, a frame later
        std::thread::sleep(Duration::from_millis(20));
        let last = half(steps) * 0.995;
        pinch_moves(&s, &[((mid - last, y), (mid + last, y), 0.0)]);
        let out = s.pointer_now(1, Phase::Up, PointerKind::Touch, mid - last, y, 1.0, 0.0, 0.0, 0.0, 0.0);
        let _ = s.pointer_now(2, Phase::Up, PointerKind::Touch, mid + last, y, 1.0, 0.0, 0.0, 0.0, 0.0);
        (out, s.edit(|e| e.view_gliding()))
    };
    // 18 sixtieths of a slow pinch (0.98 of the spread a sixtieth), 0.3 s, come in at once
    assert_eq!(pinch(true, 18, 0.98), (None, false), "kept their own times: no fit");
    // stamped when handed over, as they were: taken for one step, so for a quick pinch
    assert_eq!(pinch(false, 18, 0.98), (Some(TouchOutcome::Refit), true), "stamped on arrival");
    // a quick pinch (0.7 of the spread in a sixtieth) late as well: still fits
    assert_eq!(pinch(true, 2, 0.7), (Some(TouchOutcome::Refit), true), "a quick pinch");
}

/// A pen sending 470 samples a second (a tablet's, one sample an event, the system's guess after
/// each and the interface asking when a held pen is due and what to show, as Android does) while
/// the canvas's own thread draws a frame every 17 ms (a tester's line trailed the pen and caught
/// up in chunks, the interface's thread busy painting for up to 1.75 s): no event paints on the
/// interface's thread (each only puts its samples by, at most 5 ms), every frame takes every
/// sample since the last and shows the line reaching the latest (its reach to the pen drawn
/// after the frame's last move, not up to a sixtieth of a second of the pen's own time old), and
/// the stroke is whole when the pen lifts. Then, the stroke over, moves are taken as they come.
#[test]
fn a_fast_pens_samples_wait_for_the_frame_and_every_frame_shows_the_line_at_the_pen() {
    let s = session();
    s.tap_tool(Tool::Brush);
    // the legacy Brush Pen (its smoothing draws the line's reach to the pen ahead of it)
    let lib = s.brush_library();
    let mut picked = false;
    for c in 0..lib.collections.len() as u32 {
        s.show_brush_collection(c);
        if let Some(i) = s.brush_library().brushes.iter().position(|b| b.name == "Brush Pen") {
            s.pick_brush(i as u32);
            picked = true;
            break;
        }
    }
    assert!(picked);
    s.shared.frames_take_moves.store(true, std::sync::atomic::Ordering::Release);
    // 1000 canvas pixels a second along y = 250 (below the square), 470 samples a second
    let rate = 470.0f32;
    let canvas_at = |k: u32| (40.0 + 1000.0 * k as f32 / rate, 250.0);
    let pen = |s: &Session, phase: Phase, k: u32| {
        let (x, y) = on_screen(s, canvas_at(k));
        s.pointer_now(1, phase, PointerKind::Pen, x, y, 0.6, 0.0, 0.0, 0.0, 0.0);
    };
    let painted = |s: &Session, (x, y): (f32, f32)| {
        s.edit(|e| {
            e.current_drawing()
                .and_then(|d| d.layers.first())
                .map_or(0, |l| l.pixels.pixel_at(x.round() as i32, y.round() as i32)[3])
        })
    };
    pen(&s, Phase::Down, 0);
    let (mut slowest, mut frames, mut short) = (Duration::ZERO, 0, Vec::new());
    for k in 1..=130u32 {
        let at = on_screen(&s, canvas_at(k));
        let next = on_screen(&s, canvas_at(k + 1));
        let t = Instant::now();
        s.pointer_moves(1, PointerKind::Pen, vec![PointerSample { pressure: 0.6, ..sample(at) }]);
        s.pointer_predicted(1, PointerKind::Pen, vec![crate::PredictedPoint { x: next.0, y: next.1, pressure: 0.6 }]);
        let _ = s.touch_due();
        let _ = s.pipette_loupe();
        slowest = slowest.max(t.elapsed());
        assert!(crate::moves_waiting(&s.shared), "sample {k} was taken in on the interface's thread");
        // a frame every 8 samples (17 ms): it takes them all in and shows the line at the pen
        if k % 8 == 0 {
            let _ = crate::gather_away(&s.shared, 0.0, |_| true);
            assert!(!crate::moves_waiting(&s.shared));
            frames += 1;
            if painted(&s, canvas_at(k)) == 0 {
                short.push(k);
            }
        }
    }
    pen(&s, Phase::Up, 130);
    println!("{frames} frames; the slowest event took {slowest:?}");
    assert!(short.is_empty(), "frames after samples {short:?} showed the line short of the pen");
    assert!(slowest < Duration::from_millis(5), "{slowest:?}");
    // the stroke whole once the pen lifts (the samples after the last frame taken by the lift)
    let gaps: Vec<u32> = (1..=130).filter(|&k| painted(&s, canvas_at(k)) == 0).collect();
    assert!(gaps.is_empty(), "no paint under samples {gaps:?}");
    assert!(!crate::moves_waiting(&s.shared));
    // no stroke: a move is taken as it comes
    s.tap_tool(Tool::Pointer);
    pen(&s, Phase::Down, 0);
    s.pointer_moves(1, PointerKind::Pen, vec![sample(on_screen(&s, canvas_at(5)))]);
    assert!(!crate::moves_waiting(&s.shared));
    pen(&s, Phase::Up, 5);
}

/// A pen stroke's line in the log ends with its lag, as the session watches it: the brush and its
/// size, its samples' time to the frame that showed them, the frames gathered while it was laid
/// (a frame every 8 samples, as the canvas's own thread takes them in), the most samples waiting
/// in the queue at once (8) and how many a frame showed (the press and 24 samples over 3 frames).
#[test]
fn a_pen_stroke_s_line_tells_its_lag() {
    let s = session();
    s.tap_tool(Tool::Brush);
    let (name, size) = s.edit(|e| (e.brush().name.clone(), e.brush_size_px()));
    s.shared.frames_take_moves.store(true, std::sync::atomic::Ordering::Release);
    let canvas_at = |k: u32| (40.0 + 4.0 * k as f32, 250.0);
    let pen = |s: &Session, phase: Phase, k: u32| {
        let (x, y) = on_screen(s, canvas_at(k));
        s.pointer_now(1, phase, PointerKind::Pen, x, y, 0.6, 0.0, 0.0, 0.0, 0.0);
    };
    let started = Instant::now();
    let ((), lines) = crate::applog::notes::capture::captured(|| {
        pen(&s, Phase::Down, 0);
        for k in 1..=24u32 {
            let at = on_screen(&s, canvas_at(k));
            s.pointer_moves(1, PointerKind::Pen, vec![PointerSample { pressure: 0.6, ..sample(at) }]);
            if k % 8 == 0 {
                let (g, _) = crate::gather_away(&s.shared, 0.0, |_| true).expect("gathered");
                s.shared.frame_took(&g, Duration::ZERO);
            }
        }
        pen(&s, Phase::Up, 24);
    });
    let took = started.elapsed();
    let strokes: Vec<&String> = lines.iter().filter(|l| l.starts_with("stroke: ")).collect();
    assert_eq!(strokes.len(), 1, "{lines:?}");
    let line = strokes[0];
    println!("{line}");
    let short = crate::applog::input::short;
    assert!(line.contains(&format!(", lifted; “{name}” at {} px; pen to paint ", short(size))), "{line}");
    assert!(line.contains(" ms at most; 3 frames, "), "{line}");
    assert!(line.contains("; at most 8 samples waiting at once, 8.3 a frame; stamps "), "{line}");
    // no sample waited longer than the whole stroke took
    let most: f32 = line
        .split(" ms at most")
        .next()
        .and_then(|l| l.rsplit(", ").next())
        .and_then(|n| n.parse().ok())
        .expect("the most");
    assert!(most <= took.as_secs_f32() * 1000.0, "{most} ms of {took:?}");
}
