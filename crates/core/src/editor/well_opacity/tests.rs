use tooncraft_engine::effects;
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::project::Project;
use tooncraft_engine::vector::path::Subpath;
use tooncraft_engine::vector::path_layer::PathArt;
use tooncraft_engine::vector::{Paint, VectorShape};

use super::*;

/// An editor whose drawing holds a path layer (a square filled blue, no stroke) over its pixel
/// layer, the path layer selected.
fn editor() -> Editor {
    let mut p = Project::new("t", 100, 100, 24);
    let corners = [Vec2::new(10.0, 10.0), Vec2::new(60.0, 10.0), Vec2::new(60.0, 60.0), Vec2::new(10.0, 60.0)];
    let art = PathArt {
        shape: VectorShape {
            subpaths: vec![Subpath::polygon(&corners)],
            fill: Paint::Colour(Rgba::new(0.0, 0.0, 1.0, 1.0)),
            ..VectorShape::default()
        },
        ..PathArt::default()
    };
    let l = p.new_path_layer("Shape", art);
    p.scenes[0].layers[0].drawings[0].layers.insert(0, l);
    let mut e = Editor::new(p);
    e.select_drawing_layer(0);
    e
}

fn path_id(e: &Editor) -> tooncraft_engine::project::Id {
    e.current_drawing().unwrap().layers[0].id
}

#[test]
fn the_brushs_colour_takes_no_opacity() {
    let mut e = editor();
    assert!(e.well_opacity().is_none());
    assert!(!e.set_well_opacity(0.5));
}

#[test]
fn a_path_layers_fill_and_stroke_take_their_alpha_from_the_slider() {
    let mut e = editor();
    let id = path_id(&e);
    assert!(e.edit_path_colour(false));
    assert_eq!(e.well_opacity().map(|c| c.a), Some(1.0));
    // the alpha changes, the colour stays; a run of moves is one undo step
    assert!(e.set_well_opacity(0.6));
    assert!(e.set_well_opacity(0.4));
    let fill = e.path_colour(id, false).unwrap();
    assert!((fill.a - 0.4).abs() < 1e-6 && fill.b == 1.0 && fill.r == 0.0);
    assert!(!e.set_well_opacity(0.4));
    assert!(e.undo());
    assert_eq!(e.path_colour(id, false).map(|c| c.a), Some(1.0));
    assert!(e.redo());
    assert!(e.path_colour(id, false).is_some_and(|c| (c.a - 0.4).abs() < 1e-6));
    // the picker's colour then keeps that alpha
    e.set_colour(Rgba::new(1.0, 0.0, 0.0, 1.0));
    let fill = e.path_colour(id, false).unwrap();
    assert!(fill.r == 1.0 && (fill.a - 0.4).abs() < 1e-6);
    // the stroke, none at first, reads clear; raised, it shows black at that alpha
    e.end_effect_colour();
    assert!(e.edit_path_colour(true));
    assert_eq!(e.well_opacity().map(|c| c.a), Some(0.0));
    assert!(e.set_well_opacity(0.5));
    let stroke = e.path_colour(id, true).unwrap();
    assert!((stroke.a - 0.5).abs() < 1e-6);
    e.end_effect_colour();
    while e.undo() {}
    assert_eq!(e.path_colour(id, false).map(|c| c.a), Some(1.0));
}

#[test]
fn effect_colours_take_an_alpha_where_their_wells_do() {
    let mut e = editor();
    e.select_drawing_layer(1);
    assert!(e.add_effect(false, effects::DROP_SHADOW));
    let shadow = e.effects(false)[0].id;
    assert!(e.edit_effect_colour(false, shadow));
    // a drop shadow's colour carries its opacity
    assert!(e.well_opacity().is_some_and(|c| (c.a - 0.6).abs() < 1e-6));
    assert!(e.set_well_opacity(0.25));
    assert!(e.well_opacity().is_some_and(|c| (c.a - 0.25).abs() < 1e-6));
    e.end_effect_colour();
    // a chroma key's colour takes none
    assert!(e.add_effect(false, effects::CHROMA_KEY));
    let key = e.effects(false)[1].id;
    assert!(e.edit_effect_colour(false, key));
    assert!(e.well_opacity().is_none());
}

#[test]
fn the_track_runs_from_clear_to_the_colour_at_full_strength() {
    let stops = opacity_stops(Rgba::new(1.0, 0.5, 0.0, 0.3));
    assert_eq!(stops.len(), OPACITY_STOPS);
    assert_eq!(stops.first(), Some(&0x0000_0000));
    assert_eq!(stops.last(), Some(&0xFFFF_8000));
    assert_eq!(stops.get(2), Some(&0x8080_4000));
}
