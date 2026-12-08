use super::*;
use crate::editor::Viewport;
use tooncraft_engine::project::Project;

const BLUE: u32 = 0x33_66_CC;
const GREEN: u32 = 0x22_AA_44;
const RED: u32 = 0xCC_22_11;

/// A 200 × 100 canvas fitted in a 300 × 200 screen.
fn editor(density: f32) -> Editor {
    let mut e = Editor::new(Project::new("t", 200, 100, 24));
    e.set_viewport(Viewport { width: 300.0 * density, height: 200.0 * density, density, insets: [0.0; 4] });
    e
}

/// An opaque 9 × 9 block of `rgb` on the selected layer round the canvas point under screen point
/// (`x`, `y`).
fn block(e: &mut Editor, x: f32, y: f32, rgb: u32) {
    let p = e.view().screen_to_canvas(Vec2::new(x, y)).unwrap();
    let px: Vec<u8> = (0..81).flat_map(|_| [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255]).collect();
    let k = e.selected_drawing_layer();
    let l = e.current_drawing_mut().and_then(|d| d.layers.get_mut(k)).unwrap();
    l.pixels.paste(p.x.round() as i32 - 4, p.y.round() as i32 - 4, 9, 9, &px);
}

fn at(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn colour(e: &Editor) -> u32 {
    e.colour().rgb_hex()
}

/// To a thousandth (the loupe is kept on the canvas, so its place comes back through the view).
fn r(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

fn loupe(e: &Editor) -> (f32, f32) {
    let l = e.pipette_loupe().unwrap();
    (r(l.x), r(l.y))
}

fn press(e: &mut Editor, p: Vec2, t: f64) {
    e.set_pen_time(t);
    assert!(e.stroke_begin(p, 1.0));
}

fn drag(e: &mut Editor, p: Vec2, t: f64) {
    e.set_pen_time(t);
    e.stroke_to(p, 1.0);
}

/// The pointer lifts at `p` (its last move there, as the touches hand it).
fn lift(e: &mut Editor, p: Vec2, t: f64) {
    drag(e, p, t);
    e.stroke_end();
}

#[test]
fn picked_from_the_bar_the_loupe_takes_the_middle_of_the_screen_at_once() {
    let mut e = editor(1.0);
    block(&mut e, 150.0, 100.0, BLUE);
    e.set_colour(Rgba::BLACK);
    assert!(e.pipette_loupe().is_none());
    e.tap_tool(Tool::Pipette);
    let l = e.pipette_loupe().unwrap();
    assert_eq!((r(l.x), r(l.y), l.current, l.previous), (150.0, 100.0, BLUE, 0x000000));
    assert_eq!(colour(&e), BLUE);
    assert!(!e.can_undo(), "picking takes no undo step");
    // put down: the loupe goes, its colour becomes a recent one
    e.tap_tool(Tool::Brush);
    assert!(e.pipette_loupe().is_none());
    assert_eq!(e.recent().first().map(|c| c.rgb_hex()), Some(BLUE));
    // the loupe's looks as measured
    assert_eq!((LOOKS.size, LOOKS.border, LOOKS.halo, LOOKS.ring, LOOKS.split), (110.0, 2.0, 3.0, 14.0, 2.0));
    assert_eq!((LOOKS.dark, LOOKS.light), (0x181818, 0xF0F0F0));
    // on a screen of twice the density, in interface units still
    let mut e = editor(2.0);
    e.tap_tool(Tool::Pipette);
    assert_eq!(loupe(&e), (150.0, 100.0));
}

#[test]
fn a_drag_moves_the_loupe_by_as_much_as_the_pointer_and_keeps_it_on_the_screen() {
    let mut e = editor(1.0);
    block(&mut e, 190.0, 100.0, GREEN);
    block(&mut e, 110.0, 100.0, RED);
    e.tap_tool(Tool::Pipette);
    assert_eq!(colour(&e), 0xFFFFFF, "the paper in the middle");
    // the pointer goes down far from the loupe: the colour is the loupe's, not the pointer's
    press(&mut e, at(20.0, 180.0), 0.0);
    assert_eq!((loupe(&e), colour(&e)), ((150.0, 100.0), 0xFFFFFF));
    drag(&mut e, at(60.0, 180.0), 0.2);
    assert_eq!((loupe(&e), colour(&e)), ((190.0, 100.0), GREEN));
    drag(&mut e, at(-20.0, 180.0), 0.4);
    assert_eq!((loupe(&e), colour(&e)), ((110.0, 100.0), RED));
    // kept on the screen: the right edge less a pixel, the top
    drag(&mut e, at(980.0, -500.0), 0.6);
    assert_eq!(loupe(&e), (299.0, 0.0));
    lift(&mut e, at(980.0, -500.0), 1.0);
    // a drag keeps the pipette
    assert_eq!(e.tool(), Tool::Pipette);
    assert!(!e.can_undo());
    // a gesture taking the pointer keeps the colour and the pipette
    press(&mut e, at(20.0, 20.0), 2.0);
    drag(&mut e, at(-279.0, 120.0), 2.2);
    let c = colour(&e);
    e.cancel_stroke();
    assert_eq!((e.tool(), colour(&e), loupe(&e)), (Tool::Pipette, c, (0.0, 100.0)));
}

#[test]
fn lifting_keeps_the_newest_place_the_loupe_rested_on() {
    // a slip: red for 0.01 s before the lift, after green for 0.4 s: green
    let mut e = editor(1.0);
    block(&mut e, 190.0, 100.0, GREEN);
    block(&mut e, 110.0, 100.0, RED);
    e.tap_tool(Tool::Pipette);
    press(&mut e, at(150.0, 150.0), 0.0);
    drag(&mut e, at(190.0, 150.0), 0.1);
    drag(&mut e, at(110.0, 150.0), 0.5);
    assert_eq!(colour(&e), RED);
    lift(&mut e, at(110.0, 150.0), 0.51);
    assert_eq!((colour(&e), loupe(&e)), (GREEN, (190.0, 100.0)));
    // rested on red for 0.2 s: red
    press(&mut e, at(150.0, 150.0), 1.0);
    drag(&mut e, at(70.0, 150.0), 1.3);
    assert_eq!((colour(&e), loupe(&e)), (RED, (110.0, 100.0)));
    lift(&mut e, at(70.0, 150.0), 1.5);
    assert_eq!((colour(&e), loupe(&e)), (RED, (110.0, 100.0)));
    // nothing rested on (every place left within 0.033 s): the last
    press(&mut e, at(150.0, 150.0), 2.0);
    drag(&mut e, at(230.0, 150.0), 2.01);
    drag(&mut e, at(190.0, 150.0), 2.02);
    lift(&mut e, at(190.0, 150.0), 2.03);
    assert_eq!((colour(&e), loupe(&e)), (0xFFFFFF, (150.0, 100.0)));
    // green for 0.03 s is no rest either: the last, red
    press(&mut e, at(150.0, 150.0), 3.0);
    drag(&mut e, at(190.0, 150.0), 3.01);
    drag(&mut e, at(110.0, 150.0), 3.04);
    lift(&mut e, at(110.0, 150.0), 3.05);
    assert_eq!(colour(&e), RED);
}

#[test]
fn a_tap_takes_the_colour_and_goes_back_to_the_tool_before() {
    for (before, after) in [
        (Tool::Brush, Tool::Brush),
        (Tool::Eraser, Tool::Brush),
        (Tool::Smudge, Tool::Brush),
        (Tool::Fill, Tool::Fill),
        (Tool::Selection, Tool::Selection),
        (Tool::Pointer, Tool::Pointer),
    ] {
        let mut e = editor(1.0);
        block(&mut e, 150.0, 100.0, BLUE);
        e.tap_tool(before);
        e.set_colour(Rgba::BLACK);
        e.tap_tool(Tool::Pipette);
        e.set_colour(Rgba::BLACK);
        press(&mut e, at(40.0, 40.0), 0.0);
        lift(&mut e, at(43.0, 40.0), 0.3);
        assert_eq!((e.tool(), colour(&e)), (after, BLUE), "from {before:?}");
        assert_eq!(e.recent().first().map(|c| c.rgb_hex()), Some(BLUE));
    }
    // too long for a tap, or moved off and back: the pipette stays
    let mut e = editor(1.0);
    e.tap_tool(Tool::Pipette);
    press(&mut e, at(40.0, 40.0), 0.0);
    lift(&mut e, at(40.0, 40.0), 0.36);
    assert_eq!(e.tool(), Tool::Pipette);
    press(&mut e, at(40.0, 40.0), 1.0);
    drag(&mut e, at(51.0, 40.0), 1.1);
    lift(&mut e, at(40.0, 40.0), 1.2);
    assert_eq!(e.tool(), Tool::Pipette);
}

#[test]
fn a_long_press_shows_the_loupe_above_the_pointer_and_puts_the_pipette_down_as_it_lifts() {
    for density in [1.0, 2.0] {
        let mut e = editor(density);
        block(&mut e, 150.0 * density, 100.0 * density, BLUE);
        block(&mut e, 180.0 * density, 100.0 * density, GREEN);
        e.tap_tool(Tool::Eraser);
        e.set_colour(Rgba::BLACK);
        e.long_press_pipette(at(150.0, 140.0) * density, 0.4);
        // 40 points above the pointer
        let l = e.pipette_loupe().unwrap();
        assert_eq!((e.tool(), r(l.x), r(l.y), l.current, l.previous), (Tool::Pipette, 150.0, 100.0, BLUE, 0x000000));
        drag(&mut e, at(180.0, 140.0) * density, 0.6);
        assert_eq!((loupe(&e), colour(&e)), ((180.0, 100.0), GREEN));
        // the lift (a drag or not) puts it down: back to the brush after the eraser
        lift(&mut e, at(180.0, 140.0) * density, 0.8);
        assert_eq!((e.tool(), colour(&e)), (Tool::Brush, GREEN));
        assert_eq!(e.recent().first().map(|c| c.rgb_hex()), Some(GREEN));
        assert!(!e.can_undo());
    }
    // near the top, the loupe stays on the screen
    let mut e = editor(1.0);
    e.long_press_pipette(at(60.0, 25.0), 0.4);
    assert_eq!(loupe(&e), (60.0, 0.0));
    // a gesture taking the pointer puts it down too
    e.cancel_stroke();
    assert_eq!(e.tool(), Tool::Brush);
}

#[test]
fn a_long_press_waits_for_the_tools_own_holds() {
    let mut e = editor(1.0);
    assert!(e.long_press_allowed(), "the brush");
    e.tap_tool(Tool::Pipette);
    assert!(!e.long_press_allowed(), "the pipette itself");
    for tool in [Tool::Eraser, Tool::Smudge, Tool::Fill, Tool::Selection, Tool::Text, Tool::Path, Tool::Pointer] {
        e.tap_tool(tool);
        assert!(e.long_press_allowed(), "{tool:?} with nothing held");
    }
    // the transform tool holding the layer
    block(&mut e, 150.0, 100.0, BLUE);
    assert!(e.stroke_begin(at(150.0, 100.0), 1.0));
    assert!(!e.long_press_allowed());
    e.cancel_stroke();
}

#[test]
fn off_the_page_the_loupe_takes_the_surround_as_the_canvas_view_shows_it() {
    let mut e = editor(1.0);
    // the 200 × 100 page fitted in the 300 × 200 screen leaves its top edge off the page
    let off = at(150.0, 2.0);
    let p = e.view().screen_to_canvas(off).unwrap();
    assert!(p.y < 0.0, "{p:?} is off the page");
    e.tap_tool(Tool::Pipette);
    press(&mut e, at(150.0, 150.0), 0.0);
    drag(&mut e, at(150.0, 52.0), 0.2);
    assert_eq!(loupe(&e), (150.0, 2.0));
    // the dark theme's surround (#141414), as the reference's loupe takes off the page, not white
    assert_eq!(colour(&e), 0x141414);
    assert_eq!(e.sample(off).map(|c| c.rgb_hex()), Some(e.surround()));
    lift(&mut e, at(150.0, 52.0), 1.0);
    // the light theme's (#B4B4B4)
    e.set_light_theme(true);
    assert_eq!(e.sample(off).map(|c| c.rgb_hex()), Some(0xB4B4B4));
    e.set_light_theme(false);
    // a layer moved past the page shows over the surround, and the pipette sees it there
    let mut e = editor(1.0);
    block(&mut e, 150.0, 100.0, BLUE);
    e.tap_tool(Tool::Pointer);
    let x = e.transform_values().unwrap().x;
    assert!(e.set_transform_field(crate::editor::TransformField::X, x + 150.0));
    let moved = e.view().to_screen().apply(Vec2::new(250.0, 50.0));
    assert!(e.view().screen_to_canvas(moved).is_some_and(|p| p.x >= 200.0));
    assert_eq!(e.sample(moved).map(|c| c.rgb_hex()), Some(BLUE));
    // where it was, the paper; beside it off the page, the surround
    assert_eq!(e.sample(at(150.0, 100.0)).map(|c| c.rgb_hex()), Some(0xFFFFFF));
    let beside = e.view().to_screen().apply(Vec2::new(250.0, 20.0));
    assert_eq!(e.sample(beside).map(|c| c.rgb_hex()), Some(0x141414));
}
