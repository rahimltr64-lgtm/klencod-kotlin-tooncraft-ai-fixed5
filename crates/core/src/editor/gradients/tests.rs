use tooncraft_engine::colour::{Rgba, mix_oklab};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::project::{Id, Project};
use tooncraft_engine::vector::path::Subpath;
use tooncraft_engine::vector::path_layer::PathArt;
use tooncraft_engine::vector::{Paint, VectorShape};

use super::*;
use crate::editor::Viewport;
use crate::editor::effects::EffectRowKind;

const BLUE: Rgba = Rgba::new(0.0, 0.0, 1.0, 1.0);
const RED: Rgba = Rgba::new(1.0, 0.0, 0.0, 1.0);

/// A drawing holding one pixel layer and a path layer over it: a square 20 … 60 filled blue (no
/// stroke), selected, the transform tool in hand (the colour button bound to the path's fill).
fn editor() -> (Editor, Id) {
    let mut p = Project::new("t", 200, 100, 24);
    let corners = [Vec2::new(20.0, 20.0), Vec2::new(60.0, 20.0), Vec2::new(60.0, 60.0), Vec2::new(20.0, 60.0)];
    let art = PathArt {
        shape: VectorShape {
            subpaths: vec![Subpath::polygon(&corners)],
            fill: Paint::Colour(BLUE),
            ..VectorShape::default()
        },
        ..PathArt::default()
    };
    let l = p.new_path_layer("Shape", art);
    let id = l.id;
    let d = &mut p.scenes[0].layers[0].drawings[0];
    d.length = 10;
    d.layers.insert(0, l);
    let mut e = Editor::new(p);
    e.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
    e.select_drawing_layer(0);
    e.tap_tool(Tool::Pointer);
    (e, id)
}

fn fill(e: &Editor, id: Id) -> Paint {
    e.path_paint(id, false).unwrap()
}

fn close(a: Rgba, b: Rgba) -> bool {
    [a.r - b.r, a.g - b.g, a.b - b.b, a.a - b.a].iter().all(|d| d.abs() < 1e-3)
}

#[test]
fn only_a_path_layers_stroke_and_fill_take_gradients() {
    let (mut e, id) = editor();
    assert_eq!(e.colour_fill(), Some(ColourFill { kind: ColourKind::Solid, stops: Vec::new(), selected: 0 }));
    // the brush's colour: no gradients
    e.tap_tool(Tool::Brush);
    assert_eq!(e.colour_fill(), None);
    assert!(!e.set_colour_kind(ColourKind::Linear));
    // the path's Stroke well: yes
    assert!(e.edit_path_colour(true));
    assert!(e.colour_fill().is_some());
    e.end_effect_colour();
    assert_eq!(e.colour_fill(), None);
    assert_eq!(fill(&e, id), Paint::Colour(BLUE));
}

#[test]
fn linear_or_radial_make_a_new_gradient_across_the_path_and_solid_keeps_the_colour() {
    let (mut e, id) = editor();
    assert!(e.set_colour_kind(ColourKind::Linear));
    let g = fill(&e, id).gradient().unwrap();
    assert_eq!(g.kind, GradientKind::Linear);
    assert_eq!((g.start, g.end), (Vec2::new(20.0, 20.0), Vec2::new(60.0, 60.0)));
    assert_eq!(g.stops.iter().map(|s| (s.colour, s.at)).collect::<Vec<_>>(), [(BLUE, 0.0), (Rgba::BLACK, 1.0)]);
    let shown = e.colour_fill().unwrap();
    assert_eq!((shown.kind, shown.stops.len(), shown.selected), (ColourKind::Linear, 2, 0));
    assert_eq!(shown.stops[0], GradientStopView { colour: 0x0000FF, alpha: 1.0, at: 0.0 });
    // the kind shown: nothing
    assert!(!e.set_colour_kind(ColourKind::Linear));
    // the picker edits the selected stop (its alpha kept)
    e.set_colour(RED);
    assert_eq!(fill(&e, id).gradient().unwrap().stops[0].colour, RED);
    e.select_gradient_stop(1);
    assert_eq!(e.colour(), Rgba::BLACK);
    // radial: a new one from the selected stop's colour, from the middle to the corner
    assert!(e.set_colour_kind(ColourKind::Radial));
    let g = fill(&e, id).gradient().unwrap();
    assert_eq!((g.kind, g.start, g.end), (GradientKind::Radial, Vec2::new(40.0, 40.0), Vec2::new(60.0, 60.0)));
    assert_eq!(g.stops[0].colour, Rgba::BLACK);
    // the selection kept in range (stop 1 of 2)
    assert_eq!(e.colour_fill().unwrap().selected, 1);
    // solid: the selected stop's colour
    e.select_gradient_stop(0);
    e.set_colour(RED);
    assert!(e.set_colour_kind(ColourKind::Solid));
    assert_eq!(fill(&e, id), Paint::Colour(RED));
    // each switch one undo step: back to the radial, the linear, blue
    assert!(e.undo());
    assert_eq!(fill(&e, id).gradient().map(|g| g.kind), Some(GradientKind::Radial));
    assert!(e.undo());
    assert!(e.undo());
    assert_eq!(fill(&e, id).gradient().map(|g| g.kind), Some(GradientKind::Linear));
}

#[test]
fn the_slider_puts_stops_in_drags_and_deletes_the_middle_ones_only() {
    let (mut e, id) = editor();
    e.set_colour(RED);
    assert!(e.set_colour_kind(ColourKind::Linear));
    // a tap on the track at the middle: a stop mixed from its neighbours, selected
    assert!(e.add_gradient_stop(0.5));
    let g = fill(&e, id).gradient().unwrap();
    assert_eq!(g.stops.len(), 3);
    assert!(close(g.stops[1].colour, mix_oklab(RED, Rgba::BLACK, 0.5)));
    assert_eq!(e.colour_fill().unwrap().selected, 1);
    // dragged: the middle one moves (and past nothing here), the ends don't
    assert_eq!(e.move_gradient_stop(1, 0.8), 1);
    assert!((fill(&e, id).gradient().unwrap().stops[1].at - 0.8).abs() < 1e-6);
    assert_eq!(e.move_gradient_stop(0, 0.5), 0);
    assert_eq!(fill(&e, id).gradient().unwrap().stops[0].at, 0.0);
    // a second stop put in before it; the first middle one dragged past it changes places
    assert!(e.add_gradient_stop(0.3));
    assert_eq!(e.colour_fill().unwrap().selected, 1);
    assert_eq!(e.move_gradient_stop(1, 0.9), 2);
    assert_eq!(e.colour_fill().unwrap().selected, 2);
    // a tap selects; on the selected middle stop its Delete is due; the ends never
    assert!(!e.tap_gradient_stop(1));
    assert!(e.tap_gradient_stop(1));
    assert!(e.delete_gradient_stop(1));
    assert_eq!(fill(&e, id).gradient().unwrap().stops.len(), 3);
    assert!(!e.tap_gradient_stop(0) && !e.tap_gradient_stop(0));
    assert!(!e.delete_gradient_stop(0) && !e.delete_gradient_stop(2));
    // the slider's places
    assert_eq!(gradient_stop_x(380.0, 0.0), 10.0);
    assert_eq!(gradient_stop_x(380.0, 1.0), 370.0);
    assert_eq!(gradient_slider_place(380.0, 190.0), 0.5);
    assert_eq!(gradient_slider_place(380.0, 0.0), 0.0);
}

#[test]
fn the_path_layer_draws_its_gradient() {
    let (mut e, id) = editor();
    e.set_colour(Rgba::WHITE);
    assert!(e.set_colour_kind(ColourKind::Linear));
    let l = e.current_drawing().unwrap().layers.iter().find(|l| l.id == id).unwrap().clone();
    let mut art = l.path.clone().unwrap();
    let r = art.draw(&l.keyframes, 0, 200, 100);
    // white at the top left corner, black at the bottom right, grey across the middle
    assert!(r.pixel(21, 21)[0] > 240, "{:?}", r.pixel(21, 21));
    assert!(r.pixel(58, 58)[0] < 15, "{:?}", r.pixel(58, 58));
    let mid = r.pixel(40, 40)[0];
    assert!((118..=138).contains(&mid), "{mid}");
    assert_eq!(r.pixel(40, 40)[3], 255);
}

#[test]
fn the_gizmo_shows_while_the_picker_is_open_and_moves_the_gradient() {
    let (mut e, id) = editor();
    assert!(e.set_colour_kind(ColourKind::Linear));
    assert!(e.gradient_gizmo().is_none(), "the picker is closed");
    e.set_colour_picker_open(true);
    let gz = e.gradient_gizmo().unwrap();
    let (to, _) = e.path_to_screen(id).unwrap();
    let (a, b) = (to.apply(Vec2::new(20.0, 20.0)), to.apply(Vec2::new(60.0, 60.0)));
    assert_eq!(gz.handles.len(), 2);
    assert!((gz.x0 - a.x).abs() < 1e-3 && (gz.y1 - b.y).abs() < 1e-3);
    assert!(gz.handles[0].selected && !gz.handles[1].selected);
    // the last handle dragged: the end follows into the layer's space
    assert!(e.gradient_press(b));
    let to_b = to.apply(Vec2::new(80.0, 60.0));
    e.gradient_move(to_b);
    assert_eq!(e.gradient_release(), None);
    let g = fill(&e, id).gradient().unwrap();
    assert!((g.end - Vec2::new(80.0, 60.0)).length() < 1e-3, "{:?}", g.end);
    assert_eq!(e.colour_fill().unwrap().selected, 1);
    // one undo step for the drag
    assert!(e.undo());
    assert!((fill(&e, id).gradient().unwrap().end - Vec2::new(60.0, 60.0)).length() < 1e-3);
    // a tap on the line half way: a stop in the middle
    let half = (a + b) * 0.5;
    assert!(e.gradient_press(half + Vec2::new(5.0, -5.0)));
    assert_eq!(e.gradient_release(), None);
    let g = fill(&e, id).gradient().unwrap();
    assert_eq!(g.stops.len(), 3);
    assert!((g.stops[1].at - 0.5).abs() < 0.02, "{:?}", g.stops[1]);
    // the middle handle tapped (selected already): its Delete due; far from it all: nothing
    let gz = e.gradient_gizmo().unwrap();
    let m = Vec2::new(gz.handles[1].x, gz.handles[1].y);
    assert!(e.gradient_press(m));
    assert_eq!(e.gradient_release(), Some(1));
    assert!(!e.gradient_press(Vec2::new(290.0, 190.0)));
    // dragged along the line: its place by its distances from the ends
    assert!(e.gradient_press(m));
    e.gradient_move(a + (b - a) * 0.25);
    e.gradient_release();
    assert!((fill(&e, id).gradient().unwrap().stops[1].at - 0.25).abs() < 0.02);
    // the picker closed: gone
    e.set_colour_picker_open(false);
    assert!(e.gradient_gizmo().is_none());
    assert!(!e.gradient_press(a));
}

#[test]
fn swapping_swatches_swaps_a_gradient_whole_and_wells_show_its_colours() {
    let (mut e, id) = editor();
    e.set_colour(RED);
    assert!(e.set_colour_kind(ColourKind::Linear));
    let shown: Vec<(u32, f32)> = e.well_gradient(true).iter().map(|s| (s.colour, s.alpha)).collect();
    assert_eq!(shown, vec![(0xFF0000, 1.0), (0x000000, 1.0)]);
    assert!(e.well_gradient(false).is_empty());
    e.swap_colours();
    assert!(e.path_paint(id, true).unwrap().gradient().is_some());
    assert!(e.path_paint(id, false).unwrap().gradient().is_none());
    // the brush's swatches show none
    e.tap_tool(Tool::Brush);
    assert!(e.well_gradient(true).is_empty());
}

#[test]
fn a_new_shapes_fill_takes_a_gradient_and_its_new_stop_takes_the_colour_picked() {
    let s = crate::Session::with_canvas(400, 300, 24);
    s.add_shape(crate::ShapePreset::Hexagon);
    s.set_colour(0xE5_43_2B);
    assert!(s.set_colour_kind(ColourKind::Linear));
    let f = s.colour_fill().unwrap();
    assert_eq!(f.stops.iter().map(|st| (st.colour, st.at)).collect::<Vec<_>>(), [(0xE5432B, 0.0), (0, 1.0)]);
    assert!(s.add_gradient_stop(0.4));
    let f = s.colour_fill().unwrap();
    assert_eq!((f.stops.len(), f.selected), (3, 1));
    assert_ne!(f.stops[1].colour, 0, "{:?}", f.stops);
    s.set_colour(0xF2_C9_4C);
    let f = s.colour_fill().unwrap();
    assert_eq!(f.stops[1].colour, 0xF2C94C, "{:?}", f.stops);
}

#[test]
fn a_swatchs_gradient_goes_into_the_slot_its_kind_and_line_kept_or_gives_its_first_colour() {
    use tooncraft_engine::palette::Swatch;
    use tooncraft_engine::vector::gradient::Stop;
    let (mut e, id) = editor();
    let green = Rgba::new(0.0, 1.0, 0.0, 0.5);
    let three = vec![Stop { colour: RED, at: 0.0 }, Stop { colour: green, at: 0.6 }, Stop { colour: BLUE, at: 1.0 }];
    // the slot holds a colour: a new linear gradient across the path's bounds, one undo step
    e.take_swatch(&Swatch::of_gradient(three.clone()));
    let g = fill(&e, id).gradient().unwrap();
    assert_eq!((g.kind, g.start, g.end), (GradientKind::Linear, Vec2::new(20.0, 20.0), Vec2::new(60.0, 60.0)));
    assert_eq!(g.stops, three);
    assert!(e.undo());
    assert_eq!(fill(&e, id), Paint::Colour(BLUE));
    // the slot holds a radial gradient, its last stop selected: the stops replaced, its kind and
    // line kept, the selection kept within the new stops
    assert!(e.set_colour_kind(ColourKind::Radial));
    e.add_gradient_stop(0.5);
    e.select_gradient_stop(2);
    let before = fill(&e, id).gradient().unwrap();
    let two = vec![Stop { colour: green, at: 0.0 }, Stop { colour: RED, at: 1.0 }];
    e.take_swatch(&Swatch::of_gradient(two.clone()));
    let g = fill(&e, id).gradient().unwrap();
    assert_eq!((g.kind, g.start, g.end, &g.stops), (GradientKind::Radial, before.start, before.end, &two));
    assert_eq!(e.colour_fill().unwrap().selected, 1);
    // a colour swatch while it shows a gradient: the selected stop takes it, its alpha kept
    e.take_swatch(&Swatch::new(BLUE));
    assert_eq!(fill(&e, id).gradient().unwrap().stops[1].colour, BLUE);
    // the brush takes no gradient: the first stop's colour, opaque
    e.tap_tool(Tool::Brush);
    e.take_swatch(&Swatch::of_gradient(two));
    assert_eq!(e.colour(), Rgba::new(0.0, 1.0, 0.0, 1.0));
    e.take_swatch(&Swatch::new(Rgba::new(1.0, 0.0, 0.0, 0.25)));
    assert_eq!(e.colour(), RED);
}

#[test]
fn the_picker_closing_on_a_gradient_makes_it_a_recent_one_and_wells_show_its_stops() {
    let (mut e, id) = editor();
    // two colours closed on first, newest first
    e.tap_tool(Tool::Brush);
    for c in [0x00FF00, 0xFFFF00] {
        e.set_colour(Rgba::from_rgb_hex(c));
        e.colour_picker_closed();
    }
    e.tap_tool(Tool::Pointer);
    assert!(e.set_colour_kind(ColourKind::Linear));
    assert!(e.picker_value().is_gradient());
    e.colour_picker_closed();
    // the gradient first, as its stops; it took out the newest colour (a colour matches any
    // gradient), the older one stays
    let recent = e.recent();
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].stops().len(), 2);
    assert_eq!((recent[0].rgb_hex(), recent[1].rgb_hex()), (0x0000FF, 0x00FF00));
    // the Fill well's picker closing adds what it shows too, and goes back to the brush
    assert!(e.edit_path_colour(false));
    e.add_gradient_stop(0.5);
    e.colour_picker_closed();
    assert_eq!(e.recent()[0].stops().len(), 3);
    assert_eq!(e.recent()[1].stops().len(), 2);
    assert!(e.colour_target.is_none());
    // the Path Style card's Fill well carries the stops, its colour the first stop's
    let cards = e.path_cards();
    let style = cards.iter().find(|c| c.title == "Path Style").unwrap();
    let EffectRowKind::Colour { r, b, stops, .. } = &style.rows[0].kind else { panic!() };
    assert_eq!((*r, *b, stops.len()), (0.0, 1.0, 3));
    assert_eq!(stops[2], GradientStopView { colour: 0x000000, alpha: 1.0, at: 1.0 });
    let EffectRowKind::Colour { stops, .. } = &style.rows[1].kind else { panic!() };
    assert!(stops.is_empty());
    assert!(fill(&e, id).gradient().is_some());
}

/// Drags the stroke through canvas points `pts`, a point every pixel or so, as a pen gives them.
fn drag(e: &mut Editor, pts: &[(f32, f32)]) {
    let v = e.view().to_screen();
    let mut dense = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (Vec2::new(w[0].0, w[0].1), Vec2::new(w[1].0, w[1].1));
        let n = (b - a).length().ceil().max(1.0) as usize;
        dense.extend((0..n).map(|i| a + (b - a) * (i as f32 / n as f32)));
    }
    dense.extend(pts.last().map(|&(x, y)| Vec2::new(x, y)));
    let mut it = dense.into_iter().map(|p| v.apply(p));
    let Some(first) = it.next() else { return };
    assert!(e.stroke_begin(first, 1.0));
    for p in it {
        e.stroke_to(p, 1.0);
    }
    e.stroke_end();
}

#[test]
fn a_vector_drawing_made_a_vector_group_takes_a_gradient_fill_through_the_path_tool() {
    use tooncraft_engine::brush::BrushMode;
    let mut e = Editor::new(Project::new("t", 200, 100, 24));
    e.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
    // a closed outline drawn with a vector line brush, filled red with the fill tool
    let brush = e.tool_brush().brush.clone();
    if let Some((c, b)) = e.library.find(&brush)
        && let Some(b) = e.library.get_mut(c, b)
    {
        b.mode = BrushMode::VectorStroke;
    }
    e.set_brush_size(0.01);
    e.set_colour(Rgba::BLACK);
    drag(&mut e, &[(40.0, 20.0), (120.0, 20.0), (120.0, 80.0), (40.0, 80.0), (40.0, 20.0)]);
    e.set_colour(RED);
    e.tap_tool(Tool::Fill);
    let at = e.view().to_screen().apply(Vec2::new(80.0, 50.0));
    assert!(e.stroke_begin(at, 1.0));
    e.stroke_end();
    // Create Vector Group: a group of two path layers, the fill at the bottom
    let v = e.current_drawing().unwrap().layers.iter().position(|l| l.is_vector()).unwrap();
    assert!(e.create_vector_group(v));
    let d = e.current_drawing().unwrap();
    let (fill_at, line_at) = (v + 2, v + 1);
    assert!(d.is_vector_group(v) && d.layers[fill_at].is_path() && d.layers[line_at].is_path());
    assert_eq!((d.layers[line_at].name.as_str(), d.layers[fill_at].name.as_str()), ("Shape 2", "Shape 1"));
    let id = d.layers[fill_at].id;
    // the fill's path layer selected, the path tool in hand, the colour button's picker open:
    // it edits the fill (the stroke is clear) and offers Solid / Linear / Radial
    e.select_drawing_layer(fill_at);
    e.tap_tool(Tool::Path);
    e.set_colour_picker_open(true);
    assert_eq!(e.colour(), RED);
    assert_eq!(e.colour_fill().map(|f| f.kind), Some(ColourKind::Solid));
    // Radial: red in the middle to black at a corner, a handle for each stop on the canvas
    assert!(e.set_colour_kind(ColourKind::Radial));
    let g = fill(&e, id).gradient().unwrap();
    assert_eq!(g.kind, GradientKind::Radial);
    assert_eq!(g.stops.iter().map(|s| s.colour).collect::<Vec<_>>(), [RED, Rgba::BLACK]);
    assert!((g.start - Vec2::new(80.0, 50.0)).length() < 2.0, "{:?}", g.start);
    let gz = e.gradient_gizmo().unwrap();
    assert_eq!(gz.handles.len(), 2);
    // the gradient tool stands in: the path's points don't show meanwhile
    assert!(e.gradient_tool_on() && e.path_gizmo().is_none());
    // the end handle dragged out: the end follows
    let end = Vec2::new(gz.handles[1].x, gz.handles[1].y);
    assert!(e.gradient_press(end));
    e.gradient_move(end + Vec2::new(20.0, 0.0));
    assert_eq!(e.gradient_release(), None);
    let moved = fill(&e, id).gradient().unwrap();
    let (to, back) = e.path_to_screen(id).unwrap();
    let want = back.apply(to.apply(g.end) + Vec2::new(20.0, 0.0));
    assert!((moved.end - want).length() < 1e-2 && moved.start == g.start, "{:?} {want:?}", moved.end);
    // the end stop picked cyan: the picker edits it
    e.select_gradient_stop(1);
    e.set_colour_hsv(180.0, 1.0, 1.0);
    assert_eq!(fill(&e, id).gradient().unwrap().stops[1].colour.rgb_hex(), 0x00FFFF);
    // Linear: a new one from the selected stop's colour, corner to corner, drawn across the fill
    assert!(e.set_colour_kind(ColourKind::Linear));
    let g = fill(&e, id).gradient().unwrap();
    assert_eq!((g.kind, g.stops[0].colour.rgb_hex()), (GradientKind::Linear, 0x00FFFF));
    let l = e.current_drawing().unwrap().layers[fill_at].clone();
    let r = l.path.clone().unwrap().draw(&l.keyframes, 0, 200, 100);
    let (near, far) = (r.pixel(45, 25), r.pixel(115, 75));
    assert!(near[1] > 200 && near[2] > 200 && near[3] == 255, "{near:?}");
    assert!(far[1] < 60 && far[2] < 60 && far[3] == 255, "{far:?}");
    // the line's path layer is left alone
    let line = e.current_drawing().unwrap().layers[line_at].path.clone().unwrap();
    assert!(line.shape.fill.gradient().is_none() && line.shape.stroke.gradient().is_none());
    // the picker closed: the handles go and the path tool's points show
    e.set_colour_picker_open(false);
    assert!(e.gradient_gizmo().is_none());
    assert!(e.path_gizmo().is_some());
}

#[test]
fn the_gradient_tool_stands_in_for_the_tool_while_the_picker_edits_a_gradient() {
    let (mut e, _) = editor();
    e.set_colour_picker_open(true);
    // a solid colour: the transform tool's box shows and the tool bar shows it chosen
    assert!(!e.gradient_tool_on());
    assert!(e.transform_gizmo().is_some());
    // Linear: the gradient tool stands in (no box), the tool in hand kept to come back
    assert!(e.set_colour_kind(ColourKind::Linear));
    assert!(e.gradient_tool_on());
    assert!(e.transform_gizmo().is_none());
    assert_eq!(e.tool(), Tool::Pointer);
    // back to Solid: the transform tool's box again
    assert!(e.set_colour_kind(ColourKind::Solid));
    assert!(!e.gradient_tool_on() && e.transform_gizmo().is_some());
    // a gradient with the picker closed: the tool in hand
    assert!(e.set_colour_kind(ColourKind::Radial));
    e.set_colour_picker_open(false);
    assert!(!e.gradient_tool_on() && e.transform_gizmo().is_some());
    // as the bars see it: no tool chosen while it stands in
    let s = crate::Session::with_canvas(400, 300, 24);
    s.add_shape(crate::ShapePreset::Hexagon);
    s.tap_tool(Tool::Path);
    s.set_colour_picker_open(true);
    assert!(!s.tool_state().resting && s.path_gizmo().is_some());
    assert!(s.set_colour_kind(ColourKind::Radial));
    assert!(s.tool_state().resting && s.path_gizmo().is_none());
    assert_eq!(s.tool_state().tool, Tool::Path);
    s.set_colour_picker_open(false);
    assert!(!s.tool_state().resting && s.path_gizmo().is_some());
}

#[test]
fn while_the_gradient_tool_stands_in_the_canvas_hands_its_presses_to_the_gizmo() {
    // (the picker floating beside the canvas: the canvas round it takes the presses)
    let (mut e, id) = editor();
    e.tap_tool(Tool::Path);
    e.set_colour_picker_open(true);
    assert!(e.set_colour_kind(ColourKind::Linear));
    let layers = e.current_drawing().unwrap().layers.len();
    let gz = e.gradient_gizmo().unwrap();
    let (a, b) = (Vec2::new(gz.x0, gz.y0), Vec2::new(gz.x1, gz.y1));
    // the end handle dragged: the end follows, and the path tool makes nothing
    assert!(e.stroke_begin(b, 1.0));
    e.stroke_to(b + Vec2::new(15.0, 0.0), 1.0);
    e.stroke_to(b + Vec2::new(30.0, 0.0), 1.0);
    e.stroke_end();
    let (_, back) = e.path_to_screen(id).unwrap();
    let g = fill(&e, id).gradient().unwrap();
    assert!((g.end - back.apply(b + Vec2::new(30.0, 0.0))).length() < 1e-2, "{:?}", g.end);
    assert_eq!(e.current_drawing().unwrap().layers.len(), layers);
    // one undo step for the drag
    assert!(e.undo());
    assert!((fill(&e, id).gradient().unwrap().end - back.apply(b)).length() < 1e-2);
    // a press off the gizmo: nothing at all
    assert!(!e.stroke_begin(Vec2::new(290.0, 190.0), 1.0));
    e.stroke_end();
    assert_eq!(e.current_drawing().unwrap().layers.len(), layers);
    // a tap on the line: a stop put in there; the selected middle handle tapped: its Delete due
    assert!(e.stroke_begin((a + b) * 0.5 + Vec2::new(5.0, -5.0), 1.0));
    e.stroke_end();
    assert_eq!(fill(&e, id).gradient().unwrap().stops.len(), 3);
    assert_eq!(e.take_gradient_delete(), None);
    let m = e.gradient_gizmo().unwrap().handles[1];
    assert!(e.stroke_begin(Vec2::new(m.x, m.y), 1.0));
    assert!(!e.long_press_allowed(), "a handle held takes no pipette up");
    e.stroke_end();
    assert_eq!(e.take_gradient_delete(), Some(1));
    assert_eq!(e.take_gradient_delete(), None);
    // the picker closed: the gizmo takes no press from the canvas
    e.set_colour_picker_open(false);
    e.stroke_begin(b, 1.0);
    assert!(!e.gradient_pressed());
    e.stroke_end();
}
