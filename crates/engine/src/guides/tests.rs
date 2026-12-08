use super::*;

#[test]
fn each_kind_is_set_up_for_the_canvas() {
    let g = Guides::new((1920, 1080));
    let grid = &g.settings[0];
    assert_eq!((grid.size, grid.origin, grid.opacity), (60, Vec2::ZERO, 0.15));
    assert_eq!(g.settings[1].size, 60);
    let p = &g.settings[2];
    assert_eq!(p.perspective, PerspectiveMode::TwoPoint);
    assert_eq!(p.opacity, 0.2);
    assert_eq!(
        (p.origin, p.origin2, p.origin3),
        (Vec2::new(384.0, 540.0), Vec2::new(1536.0, 540.0), Vec2::new(960.0, 864.0))
    );
    assert_eq!(p.colours, PERSPECTIVE_COLOURS);
    for k in [3, 4] {
        assert_eq!(g.settings[k].origin, Vec2::new(960.0, 540.0));
        assert_eq!(g.settings[k].shape_size, Vec2::new(324.0, 324.0));
        assert_eq!(g.settings[k].size, 1);
    }
    let s = &g.settings[5];
    assert_eq!(
        (s.origin, s.rotation, s.symmetry),
        (Vec2::new(960.0, 540.0), std::f32::consts::FRAC_PI_2, SymmetryMode::Mirror)
    );
    assert!(!g.enabled && !g.ruler_enabled && g.assist);
    assert_eq!(
        (g.ruler_line_width, g.ruler_shape_size, g.ruler_colour),
        (100.0, Vec2::new(100.0, 100.0), DEFAULT_RULER_COLOUR)
    );
}

#[test]
fn a_new_record_is_written_as_the_app_writes_it() {
    let v = Guides::new((1000, 500)).json();
    assert_eq!(v["grS"], json!({"s": 60}));
    assert_eq!(v["isS"], json!({"s": 60}));
    assert_eq!(
        v["peS"],
        json!({"pM": 1, "op": 0.2, "o": [200, 250], "o2": [800, 250], "o3": [500, 400],
               "c": {"r": 0.94, "g": 0.27, "b": 0.16},
               "c2": {"r": 0.3, "g": 0.69, "b": 0.69},
               "c3": {"r": 0.8, "g": 0.65, "b": 0.08}})
    );
    assert_eq!(v["elS"], json!({"o": [500, 250], "sS": [150, 150]}));
    assert_eq!(v["reS"], json!({"o": [500, 250], "sS": [150, 150]}));
    assert_eq!(v["syS"], json!({"o": [500, 250], "r": 1.5707964}));
    // everything else at what a missing key reads as: left out
    let keys: Vec<&String> = v.as_object().map(|m| m.keys().collect()).unwrap_or_default();
    assert_eq!(keys, ["elS", "grS", "isS", "peS", "reS", "syS"]);
}

#[test]
fn records_read_back_unchanged() {
    let mut g = Guides::new((1920, 1080));
    g.enabled = true;
    g.ruler_enabled = true;
    g.kind = GuideKind::Symmetry;
    g.ruler_kind = RulerKind::Ellipse;
    g.ruler_origin = Vec2::new(10.5, -3.0);
    g.ruler_rotation = 0.25;
    g.ruler_shape_size = Vec2::new(40.0, 80.0);
    g.ruler_line_width = 32.0;
    g.ruler_colour = Rgba::new(0.5, 0.25, 1.0, 0.75);
    g.assist = false;
    let s = g.selected_mut();
    s.symmetry = SymmetryMode::Octagon;
    s.rotational = true;
    s.opacity = 0.5;
    s.colours[0] = Rgba::new(1.0, 0.0, 0.5, 1.0);
    let v = g.json();
    assert_eq!(v["gE"], json!(true));
    assert_eq!(v["rE"], json!(true));
    assert_eq!(v["gT"], json!(5));
    assert_eq!(v["rT"], json!(1));
    assert_eq!(v["aD"], json!(false));
    assert_eq!(v["rLW"], json!(32));
    assert_eq!(v["syS"]["sM"], json!(2));
    assert_eq!(v["syS"]["rS"], json!(true));
    let back = Guides::read(&v, (1, 1)).expect("an object");
    assert_eq!(back, g);
    assert_eq!(back.json(), v);
}

#[test]
fn unknown_keys_are_kept_and_missing_ones_read_as_the_app_reads_them() {
    let v = json!({"grS": {"zz": 3}, "isS": {}, "peS": {}, "elS": {}, "reS": {}, "syS": {}, "new": [1, 2]});
    let g = Guides::read(&v, (100, 100)).expect("an object");
    let grid = &g.settings[0];
    assert_eq!((grid.size, grid.opacity, grid.origin, grid.colours[0]), (1, 0.15, Vec2::ZERO, Rgba::BLACK));
    assert_eq!(g.settings[2].perspective, PerspectiveMode::OnePoint);
    assert!(!g.enabled && g.assist);
    assert_eq!(g.ruler_colour, DEFAULT_RULER_COLOUR);
    assert_eq!(g.json(), v);
}

#[test]
fn a_missing_kind_is_set_up_for_the_canvas_and_odd_values_are_refused() {
    let v = json!({"gT": 9, "rT": -1, "grS": {"s": 12, "o": ["x", 2]}, "syS": "no"});
    let g = Guides::read(&v, (200, 100)).expect("an object");
    assert_eq!(g.kind, GuideKind::Grid);
    assert_eq!(g.ruler_kind, RulerKind::Line);
    assert_eq!(g.settings[0].size, 12);
    assert_eq!(g.settings[0].origin, Vec2::ZERO);
    assert_eq!(g.settings[5], GuideSettings::new(GuideKind::Symmetry, (200, 100)));
    assert_eq!(g.settings[2], GuideSettings::new(GuideKind::Perspective, (200, 100)));
    assert!(Guides::read(&json!([1]), (1, 1)).is_none());
}

#[test]
fn modes_and_kinds_count_as_the_app_counts_them() {
    assert_eq!(SymmetryMode::ALL.map(SymmetryMode::axes), [1, 2, 4]);
    assert_eq!(PerspectiveMode::ALL.map(PerspectiveMode::points), [1, 2, 3]);
    assert_eq!(GuideKind::ALL.map(|k| k.code()), [0, 1, 2, 3, 4, 5]);
    assert_eq!(GuideKind::from_code(6), None);
}
