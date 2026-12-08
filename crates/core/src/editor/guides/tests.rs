use super::*;
use crate::Tool;
use crate::editor::Viewport;
use tooncraft_engine::project::Project;

fn editor() -> Editor {
    let mut e = Editor::new(Project::new("t", 200, 100, 24));
    e.set_viewport(Viewport { width: 1000.0, height: 800.0, density: 2.0, insets: [0.0; 4] });
    e
}

fn titles(cards: &[EffectCard]) -> Vec<&str> {
    cards.iter().map(|c| c.title.as_str()).collect()
}

fn labels(card: &EffectCard) -> Vec<&str> {
    card.rows.iter().map(|r| r.label.as_str()).collect()
}

/// Canvas point `p` on the screen.
fn screen(e: &Editor, p: Vec2) -> Vec2 {
    e.view().to_screen().apply(p)
}

/// The brush at its smallest; its radius.
fn small_brush(e: &mut Editor) -> f32 {
    e.pick_tool(Tool::Brush);
    e.set_brush_size(0.0);
    e.brush_size_px() / 2.0
}

fn alpha(e: &Editor, x: u32, y: u32) -> u8 {
    e.current_drawing().map_or(0, |d| d.layers[0].pixels.pixel(x, y)[3])
}

/// A pen stroke through canvas points.
fn stroke(e: &mut Editor, pts: &[Vec2]) {
    let s: Vec<Vec2> = pts.iter().map(|p| screen(e, *p)).collect();
    assert!(e.stroke_begin(s[0], 1.0));
    for p in &s[1..] {
        e.stroke_to(*p, 1.0);
    }
    e.stroke_end();
}

#[test]
fn the_menu_turns_the_guides_and_the_ruler_on_and_off_and_says_so() {
    let mut e = editor();
    assert_eq!(e.guide_menu(), GuideMenu { guides: "Enable Guides".into(), ruler: "Enable Ruler".into() });
    assert!(e.project.guides.is_none());
    assert!(e.toggle_guides());
    assert!(e.project.guides.as_ref().is_some_and(|g| g.enabled));
    assert_eq!(e.guide_menu().guides, "Disable Guides");
    assert!(e.toggle_ruler());
    assert_eq!(e.guide_menu().ruler, "Disable Ruler");
    assert!(e.toggle_guides());
    assert_eq!(e.guide_menu().guides, "Enable Guides");
    // no undo step: there is nothing to undo, and a stroke's undo leaves the guides
    assert!(!e.undo());
    e.pick_tool(Tool::Brush);
    // (below the ruler's band, which runs along the page's top)
    stroke(&mut e, &[Vec2::new(150.0, 70.0), Vec2::new(150.0, 80.0)]);
    assert!(e.toggle_guides());
    assert!(e.undo());
    assert!(e.project.guides.as_ref().is_some_and(|g| g.enabled && g.ruler_enabled));
}

#[test]
fn the_page_shows_the_chosen_guides_rows_and_cancel_goes_back_to_how_it_opened() {
    let mut e = editor();
    e.edit_guides();
    assert!(e.editing_guides());
    // the guides came on before the page took its copy: Cancel leaves them on
    assert!(e.guides().enabled);
    let cards = e.guide_cards();
    assert_eq!(titles(&cards), ["Drawing Guides", "Ruler", ""]);
    assert_eq!(labels(&cards[0]), ["Enabled", "Type", "Size", "Opacity", "Color", "Drawing Assist"]);
    assert!(
        matches!(&cards[0].rows[2].kind, EffectRowKind::Slider { value, max, text, .. } if *value == 60.0 && *max == 100.0 && text == "60px")
    );
    assert!(matches!(&cards[0].rows[3].kind, EffectRowKind::Slider { text, .. } if text == "15%"));
    assert_eq!(labels(&cards[1]), ["Enabled"]);
    assert_eq!(labels(&cards[2]), ["Handle Snapping", "Reset"]);
    // the size and the kind change; Cancel puts back the guides from when the page opened
    assert!(e.set_effect_number(true, GUIDES_CARD, EffectControl::GuideSize, 24.7));
    assert_eq!(e.guides().selected().size, 24);
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideType, 5));
    let symmetry = ["Enabled", "Type", "Symmetry Mode", "Rotational Symmetry", "Opacity", "Color"];
    assert_eq!(labels(&e.guide_cards()[0]), symmetry);
    e.guides_cancel();
    assert!(!e.editing_guides());
    let g = e.guides();
    assert!(g.enabled && g.kind == GuideKind::Grid && g.selected().size == 60);
    // Done keeps them; the perspective shows a well a point
    e.edit_guides();
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideType, 2));
    let rows = labels(&e.guide_cards()[0]).join(", ");
    assert_eq!(rows, "Enabled, Type, Perspective Mode, Opacity, Color, Color, Drawing Assist");
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuidePerspectiveMode, 2));
    assert_eq!(e.guide_cards()[0].rows.iter().filter(|r| r.label == "Color").count(), 3);
    // the guides off: their card has its switch only; the ruler on: its type and colour
    assert!(e.set_effect_flag(true, GUIDES_CARD, EffectControl::RulerEnabled, true));
    assert_eq!(labels(&e.guide_cards()[1]), ["Enabled", "Type", "Color"]);
    assert!(e.set_effect_flag(true, GUIDES_CARD, EffectControl::GuidesEnabled, false));
    assert_eq!(labels(&e.guide_cards()[0]), ["Enabled"]);
    e.guides_done();
    let g = e.guides();
    assert_eq!(
        (g.kind, g.selected().perspective, g.enabled, g.ruler_enabled),
        (GuideKind::Perspective, PerspectiveMode::ThreePoint, false, true)
    );
    // with the ruler on, Edit Guides leaves the guides off
    e.edit_guides();
    assert!(!e.guides().enabled);
}

#[test]
fn reset_handle_snapping_and_the_colour_wells() {
    let mut e = editor();
    e.edit_guides();
    assert!(e.set_effect_number(true, GUIDES_CARD, EffectControl::GuideOpacity, 0.6));
    assert!(e.set_effect_colour(true, GUIDES_CARD, EffectControl::GuideColour, Rgba::new(1.0, 0.0, 0.0, 0.2)));
    assert_eq!(e.guides().selected().colours[0], Rgba::new(1.0, 0.0, 0.0, 1.0));
    assert!(e.edit_guide_colour(0));
    e.set_target_colour(Rgba::new(0.0, 0.0, 1.0, 1.0));
    assert_eq!(e.guides().selected().colours[0], Rgba::new(0.0, 0.0, 1.0, 1.0));
    e.end_effect_colour();
    // the ruler's keeps its alpha
    assert!(e.set_effect_colour(true, GUIDES_CARD, EffectControl::RulerColour, Rgba::new(0.0, 1.0, 0.0, 0.25)));
    assert_eq!(e.guides().ruler_colour, Rgba::new(0.0, 1.0, 0.0, 0.25));
    // Reset: the chosen kind only
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideType, 1));
    assert!(e.set_effect_number(true, GUIDES_CARD, EffectControl::GuideSize, 30.0));
    assert!(e.press_effect_button(true, GUIDES_CARD, EffectControl::GuideReset));
    assert_eq!(e.guides().selected(), &GuideSettings::new(GuideKind::Isometric, (200, 100)));
    assert_eq!(e.guides().settings[0].opacity, 0.6);
    assert!(!e.press_effect_button(true, GUIDES_CARD, EffectControl::GuideReset));
    // the size stays within the canvas's shorter side
    assert!(e.set_effect_number(true, GUIDES_CARD, EffectControl::GuideSize, 9000.0));
    assert_eq!(e.guides().selected().size, 100);
    // Handle Snapping is the tools' magnet
    assert!(e.transform_snapping());
    assert!(e.set_effect_flag(true, GUIDES_CARD, EffectControl::GuideHandleSnapping, false));
    assert!(!e.transform_snapping());
}

#[test]
fn the_grid_draws_its_lines_over_the_whole_view() {
    let mut e = editor();
    assert!(e.guide_overlay().is_none());
    e.toggle_guides();
    let o = e.guide_overlay().expect("on");
    // 60 px apart at the view's zoom, both ways, each across the screen; no handles but editing
    let zoom = e.view().zoom();
    let upright = o.paths.iter().filter(|p| (p.points[0] - p.points[2]).abs() < 1e-3).count();
    let across = o.paths.len() - upright;
    let expect = |side: f32| (side / (60.0 * zoom)).floor() as usize;
    assert!(upright >= expect(1000.0) && upright <= expect(1000.0) + 2, "{upright}");
    assert!(across >= expect(800.0) && across <= expect(800.0) + 2, "{across}");
    assert!(o.paths.iter().all(|p| p.a == 0.15 && p.r == 0.0 && p.width == THIN_LINE));
    assert!(o.handles.is_empty() && o.fills.is_empty());
    // one line goes along the page's left edge (the origin is its corner)
    let left = screen(&e, Vec2::ZERO).x / 2.0;
    assert!(o.paths.iter().any(|p| (p.points[0] - left).abs() < 1e-3 && (p.points[2] - left).abs() < 1e-3));
}

#[test]
fn each_kind_draws_its_own_lines() {
    let mut e = editor();
    e.edit_guides();
    let count = |e: &Editor| e.guide_overlay().map_or(0, |o| o.paths.len());
    let grid = count(&e);
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideType, 1));
    // the isometric grid: three families
    assert!(count(&e) > grid);
    // the perspective: the fans, faded near the horizon, and the horizon 2 wide over them
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideType, 2));
    let o = e.guide_overlay().unwrap();
    let horizon = o.paths.last().unwrap();
    assert!((horizon.a - (0.2 + 0.8 * 0.2)).abs() < 1e-5 && horizon.width == THICK_LINE);
    assert!(o.paths.iter().any(|p| p.a < 0.2 * 0.5));
    assert!(o.paths.iter().any(|p| (p.r - 0.94).abs() < 1e-3) && o.paths.iter().any(|p| (p.r - 0.3).abs() < 1e-3));
    // the ellipse: closed rings, the shape itself among them
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideType, 3));
    let o = e.guide_overlay().unwrap();
    assert!(o.paths.len() > 1 && o.paths.iter().all(|p| p.closed));
    // the symmetry: its one axis, upright through the middle
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideType, 5));
    let o = e.guide_overlay().unwrap();
    let mid = screen(&e, Vec2::new(100.0, 50.0)) * 0.5;
    assert_eq!(o.paths.len(), 1);
    assert!((o.paths[0].points[0] - mid.x).abs() < 1e-2 && o.paths[0].width == THICK_LINE);
}

#[test]
fn the_ruler_shows_a_band_with_edges_or_ticks() {
    let mut e = editor();
    e.toggle_ruler();
    let o = e.guide_overlay().unwrap();
    assert!(o.paths.is_empty());
    assert_eq!(o.fills.len(), 1);
    let f = &o.fills[0];
    assert!((f.a - 0.4).abs() < 1e-6 && (f.r - 0.88).abs() < 1e-6);
    // 100 canvas pixels wide on the screen: past 25 points, so ticks (in grey), no edge lines
    let band = 100.0 * e.view().zoom() / 2.0;
    assert!(band > RULER_EDGES_UP_TO);
    assert!(!o.ruler_paths.is_empty() && o.ruler_paths.iter().all(|p| p.r == TICK_GREY));
    // zoomed far out: edge lines
    e.gesture(Vec2::new(500.0, 400.0), Vec2::ZERO, 0.1, 0.0);
    let o = e.guide_overlay().unwrap();
    assert_eq!(o.ruler_paths.len(), 2);
    assert!(o.ruler_paths.iter().all(|p| p.width == RULER_EDGE && (p.r - 0.88).abs() < 1e-6));
}

#[test]
fn handles_show_while_editing_and_move_what_they_hold() {
    let mut e = editor();
    e.edit_guides();
    let o = e.guide_overlay().unwrap();
    // the grid: its origin on the page's corner, its turning handle 200 below
    let corner = screen(&e, Vec2::ZERO) * 0.5;
    assert_eq!(o.handles.len(), 2);
    assert!((o.handles[0].x - corner.x).abs() < 1e-3 && (o.handles[0].y - corner.y).abs() < 1e-3);
    assert!((o.handles[1].y - corner.y - ROTATION_HANDLE).abs() < 1e-2);
    // dragged: the origin follows, snapping to the page's middle
    let to = screen(&e, Vec2::new(98.0, 40.0));
    assert!(e.stroke_begin(screen(&e, Vec2::ZERO) + Vec2::new(10.0, -10.0), 1.0));
    e.stroke_to(to, 1.0);
    assert!(e.guide_overlay().unwrap().handles[0].held);
    e.stroke_end();
    assert_eq!(e.guides().selected().origin, Vec2::new(100.0, 40.0));
    // the turning handle dragged to the right of the origin: a quarter turn back
    let o = e.guides().selected().origin;
    let h = e.guide_overlay().unwrap().handles[1].clone();
    assert!(e.stroke_begin(Vec2::new(h.x, h.y) * 2.0, 1.0));
    e.stroke_to(screen(&e, o + Vec2::new(30.0, 0.5)), 1.0);
    e.stroke_end();
    assert_eq!(e.guides().selected().rotation, -FRAC_PI_2);
    assert!(!e.undo());
    // nothing painted by any of it; Done hides the handles
    assert_eq!(alpha(&e, 100, 40), 0);
    e.guides_done();
    assert!(e.guide_overlay().unwrap().handles.is_empty());
}

#[test]
fn the_shapes_handles_size_them_and_the_perspectives_level_its_horizon() {
    let mut e = editor();
    e.edit_guides();
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideType, 3));
    // centre, turning handle, right, top
    assert_eq!(e.guide_overlay().unwrap().handles.len(), 4);
    let right = e.guide_overlay().unwrap().handles[2].clone();
    assert!(e.stroke_begin(Vec2::new(right.x, right.y) * 2.0, 1.0));
    e.stroke_to(screen(&e, Vec2::new(100.0 + 40.0, 50.0)), 1.0);
    e.stroke_end();
    // twice the distance from the middle (the height, 30, too far off to be made equal)
    assert!(e.guides().selected().shape_size.distance(Vec2::new(80.0, 30.0)) < 1e-3);
    // the perspective's second point moved up: the horizon turns to run through both points
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideType, 2));
    let p2 = e.guide_overlay().unwrap().handles[1].clone();
    assert!(e.stroke_begin(Vec2::new(p2.x, p2.y) * 2.0, 1.0));
    e.stroke_to(screen(&e, Vec2::new(160.0, 10.0)), 1.0);
    e.stroke_end();
    let s = e.guides().selected().clone();
    let want = (s.origin2.y - s.origin.y).atan2(s.origin2.x - s.origin.x);
    assert!((s.rotation - want).abs() < 1e-5 && s.rotation < 0.0);
}

#[test]
fn the_ruler_is_moved_by_its_band_and_holds_strokes_to_its_edge() {
    let mut e = editor();
    let r = small_brush(&mut e);
    assert!(r < 4.0, "{r}");
    e.toggle_ruler();
    // the band runs along the page's top, 100 wide: dragged from inside it, it moves
    assert!(e.stroke_begin(screen(&e, Vec2::new(50.0, 0.0)), 1.0));
    e.stroke_to(screen(&e, Vec2::new(60.0, 30.0)), 1.0);
    e.stroke_end();
    assert_eq!(e.guides().ruler_origin, Vec2::new(10.0, 30.0));
    assert_eq!(alpha(&e, 60, 30), 0);
    // its edges now at y -20 and 80: a wobbly stroke started 10 pt above the lower one keeps to it
    let near = 80.0 - 10.0 * 2.0 / e.view().zoom();
    stroke(&mut e, &[Vec2::new(20.0, near), Vec2::new(60.0, near + 3.0), Vec2::new(110.0, near - 4.0)]);
    for x in [30, 60, 100] {
        assert!(alpha(&e, x, 80) > 0, "{x}");
    }
    assert_eq!(alpha(&e, 100, 75), 0);
    // started further from it (below the band): drawn as it goes
    stroke(&mut e, &[Vec2::new(150.0, 95.0), Vec2::new(170.0, 99.0)]);
    assert!(alpha(&e, 160, 97) > 0);
}

#[test]
fn drawing_assist_holds_a_stroke_to_the_grid_line_its_way_picks() {
    let mut e = editor();
    let r = small_brush(&mut e);
    assert!(r < 4.0, "{r}");
    e.toggle_guides();
    // across, wobbling: held level through the first point
    let ys = [50.0, 55.0, 46.0, 53.0, 48.0];
    let pts: Vec<Vec2> = ys.iter().enumerate().map(|(i, y)| Vec2::new(20.0 + 40.0 * i as f32, *y)).collect();
    stroke(&mut e, &pts);
    assert!(alpha(&e, 100, 50) > 0);
    assert_eq!(alpha(&e, 60, 55), 0);
    // short, mostly down: held upright (decided at the end)
    stroke(&mut e, &[Vec2::new(30.0, 10.0), Vec2::new(36.0, 30.0)]);
    assert!(alpha(&e, 30, 25) > 0);
    assert_eq!(alpha(&e, 36, 30), 0);
    // Drawing Assist off: strokes go where they are drawn
    e.edit_guides();
    assert!(e.set_effect_flag(true, GUIDES_CARD, EffectControl::GuideAssist, false));
    e.guides_done();
    stroke(&mut e, &[Vec2::new(150.0, 70.0), Vec2::new(170.0, 90.0)]);
    assert!(alpha(&e, 160, 80) > 0);
}

#[test]
fn the_symmetry_guide_paints_each_copy_of_a_stroke_in_one_step() {
    let mut e = editor();
    e.pick_tool(Tool::Brush);
    e.edit_guides();
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideType, 5));
    e.guides_done();
    // a short stroke on the left: its mirror image on the right, nothing between
    stroke(&mut e, &[Vec2::new(30.0, 30.0), Vec2::new(30.0, 70.0)]);
    assert!(alpha(&e, 30, 50) > 200);
    assert!(alpha(&e, 170, 50) > 200, "{}", alpha(&e, 170, 50));
    assert_eq!(alpha(&e, 100, 50), 0);
    assert!(e.undo());
    assert_eq!(alpha(&e, 170, 50), 0);
    // Quadrant: four copies
    e.edit_guides();
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideSymmetryMode, 1));
    e.guides_done();
    stroke(&mut e, &[Vec2::new(30.0, 20.0), Vec2::new(40.0, 20.0)]);
    for (x, y) in [(35, 20), (165, 20), (35, 80), (165, 80)] {
        assert!(alpha(&e, x, y) > 200, "({x}, {y})");
    }
    // guides off: one stroke only
    e.toggle_guides();
    stroke(&mut e, &[Vec2::new(60.0, 40.0), Vec2::new(60.0, 45.0)]);
    assert_eq!(alpha(&e, 140, 42), 0);
}

#[test]
fn strokes_paint_while_the_page_is_open() {
    let mut e = Editor::new(Project::new("t", 1920, 1080, 24));
    e.set_viewport(Viewport { width: 1488.0, height: 2266.0, density: 2.0, insets: [100.0, 100.0, 676.0, 600.0] });
    e.pick_tool(Tool::Brush);
    e.edit_guides();
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideType, 5));
    assert!(e.choose_effect_option(true, GUIDES_CARD, EffectControl::GuideSymmetryMode, 1));
    // a pen's samples a pixel apart (the brush's smoothing trails a few behind)
    let path: Vec<Vec2> = (0..=400)
        .map(|i| {
            let x = 300.0 + i as f32;
            Vec2::new(x, 260.0 - (x - 500.0).abs() * 0.3)
        })
        .collect();
    stroke(&mut e, &path);
    assert!(alpha(&e, 500, 260) > 0);
    assert!(alpha(&e, 1920 - 500, 260) > 0);
}

#[test]
fn two_fingers_on_the_rulers_band_move_and_turn_it_snapping_to_eighths_never_scaling() {
    use crate::touch::{Phase, PointerEvent, PointerKind, Touches};
    let mut e = editor();
    e.toggle_ruler();
    let before = e.guides();
    assert_eq!(before.ruler_origin, Vec2::ZERO);
    let mut touches = Touches::default();
    let finger = |e: &Editor, id: u64, phase: Phase, p: Vec2, t: f64| {
        let s = screen(e, p);
        PointerEvent {
            id,
            phase,
            kind: PointerKind::Touch,
            x: s.x,
            y: s.y,
            pressure: 1.0,
            radius: 0.0,
            tilt: 0.0,
            orientation: 0.0,
            time: t,
        }
    };
    let view = e.view();
    // two fingers down on the band (it runs along the page's top, 100 wide)
    let ev = finger(&e, 1, Phase::Down, Vec2::new(40.0, 0.0), 0.0);
    touches.handle(&mut e, ev);
    let ev = finger(&e, 2, Phase::Down, Vec2::new(80.0, 0.0), 0.05);
    touches.handle(&mut e, ev);
    assert!(e.ruler_pinching());
    // the second goes 30 degrees round the first and further off: turned 30 degrees about their
    // middle, moved with it, as wide as it was
    let to = Vec2::new(40.0, 0.0) + Vec2::new(30f32.to_radians().cos(), 30f32.to_radians().sin()) * 80.0;
    let ev = finger(&e, 2, Phase::Move, to, 0.1);
    touches.handle(&mut e, ev);
    let g = e.guides();
    assert!((g.ruler_rotation - 30f32.to_radians()).abs() < 1e-4, "{}", g.ruler_rotation);
    let middle = Vec2::new(40.0, 0.0).lerp(to, 0.5);
    let want = middle + turned(Vec2::ZERO - Vec2::new(60.0, 0.0), 30f32.to_radians());
    assert!(g.ruler_origin.distance(want) < 1e-2, "{:?} {want:?}", g.ruler_origin);
    assert_eq!(g.ruler_line_width, before.ruler_line_width);
    // 44 degrees is taken to 45 (within a hundredth of a half turn of an eighth)
    let to = Vec2::new(40.0, 0.0) + Vec2::new(44f32.to_radians().cos(), 44f32.to_radians().sin()) * 40.0;
    let ev = finger(&e, 2, Phase::Move, to, 0.15);
    touches.handle(&mut e, ev);
    assert!((e.guides().ruler_rotation - FRAC_PI_4).abs() < 1e-5);
    // the canvas never moved; a finger up leaves the ruler where it is, and the other draws nothing
    assert_eq!(e.view(), view);
    let ev = finger(&e, 2, Phase::Up, to, 0.2);
    touches.handle(&mut e, ev);
    assert!(!e.ruler_pinching());
    assert!((e.guides().ruler_rotation - FRAC_PI_4).abs() < 1e-5);
    let ev = finger(&e, 1, Phase::Move, Vec2::new(150.0, 80.0), 0.25);
    touches.handle(&mut e, ev);
    let ev = finger(&e, 1, Phase::Up, Vec2::new(150.0, 80.0), 0.3);
    touches.handle(&mut e, ev);
    assert!(e.current_drawing().is_none_or(|d| d.layers[0].pixels.pixel(150, 80)[3] == 0));
    // two fingers off the band move the canvas as ever
    let ev = finger(&e, 3, Phase::Down, Vec2::new(150.0, 90.0), 1.0);
    touches.handle(&mut e, ev);
    let ev = finger(&e, 4, Phase::Down, Vec2::new(190.0, 90.0), 1.05);
    touches.handle(&mut e, ev);
    assert!(!e.ruler_pinching());
}
