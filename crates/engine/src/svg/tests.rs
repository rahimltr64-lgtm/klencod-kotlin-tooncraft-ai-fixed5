use super::*;

const CANVAS: [f32; 4] = [0.0, 0.0, 200.0, 100.0];

fn import_str(p: &mut Project, svg: &str) -> Vec<DrawingLayer> {
    import(p, svg.as_bytes(), "drawing", CANVAS).unwrap()
}

fn project() -> Project {
    Project::new("t", 200, 100, 24)
}

fn style(l: &DrawingLayer) -> &VectorShape {
    &l.path.as_ref().unwrap().shape
}

fn near(a: Vec2, b: Vec2) -> bool {
    (a - b).length() < 1e-3
}

#[test]
fn each_shape_is_a_path_layer_in_a_folded_group_named_after_the_file_first_shape_at_the_bottom() {
    let mut p = project();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="80">
        <rect id="box" x="10" y="10" width="40" height="20" fill="#ff0000"/>
        <g transform="scale(2)">
            <circle cx="30" cy="20" r="5" fill="none" stroke="#0000ff" stroke-width="1.5"
                stroke-linejoin="round" stroke-linecap="square"/>
        </g>
    </svg>"##;
    let layers = import_str(&mut p, svg);
    let names: Vec<(&str, usize)> = layers.iter().map(|l| (l.name.as_str(), l.depth)).collect();
    // the group first, then what it holds top first: the circle (no id: "Shape 2") over the box
    assert_eq!(names, [("drawing", 0), ("Shape 2", 1), ("box", 1)]);
    let group = &layers[0];
    assert!(group.is_group() && group.group.is_some_and(|g| g.collapsed));
    // the box: four corners, every piece a curve with its handles a third along it, closed
    let b = style(&layers[2]);
    assert_eq!(b.fill, Paint::Colour(Rgba::new(1.0, 0.0, 0.0, 1.0)));
    assert!(b.stroke.is_none());
    assert_eq!(b.subpaths.len(), 1);
    let run = &b.subpaths[0];
    assert!(run.closed);
    let corners: Vec<Vec2> = run.points.iter().map(|q| q.at).collect();
    assert_eq!(corners, [Vec2::new(10.0, 10.0), Vec2::new(50.0, 10.0), Vec2::new(50.0, 30.0), Vec2::new(10.0, 30.0)]);
    let first = run.points[0];
    assert!(near(first.outward.unwrap(), Vec2::new(10.0 + 40.0 / 3.0, 10.0)));
    // its handle in comes from the piece closing the run
    assert!(near(first.inward.unwrap(), Vec2::new(10.0, 10.0 + 20.0 / 3.0)));
    // the circle: its group's scale carried into its points and its stroke's width
    let c = style(&layers[1]);
    assert!(c.fill.is_none());
    assert_eq!(c.stroke, Paint::Colour(Rgba::new(0.0, 0.0, 1.0, 1.0)));
    assert!((c.stroke_width - 3.0).abs() < 1e-4);
    assert_eq!((c.join, c.cap), (LineJoin::Round, LineCap::Square));
    let xs: Vec<f32> = c.subpaths[0].points.iter().map(|q| q.at.x).collect();
    assert!(xs.iter().all(|x| (50.0..=70.0 + 1e-3).contains(x)), "{xs:?}");
    // pivots on what each shows: nothing moved
    assert!(layers[1..].iter().all(|l| l.transform.position == l.transform.pivot.unwrap()));
    // the group: fits (twice its middle is within the canvas), its middle on the canvas's
    let pivot = group.transform.pivot.unwrap();
    assert_eq!(group.transform.position, Vec2::new(100.0, 50.0));
    assert_eq!(group.transform.scale, Vec2::new(1.0, 1.0));
    // the middle of what they reach (the box's [9, 51] × [9, 31] and the stroked circle's
    // [42, 78] × [22, 58] with their margins)
    assert!((pivot.x - 43.5).abs() < 1.0 && (pivot.y - 33.5).abs() < 1.0, "{pivot:?}");
}

#[test]
fn lengths_are_read_at_72_dots_an_inch() {
    let mut p = project();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="1in" height="1in">
        <rect x="0" y="0" width="0.5in" height="36pt" fill="black"/>
    </svg>"##;
    let layers = import_str(&mut p, svg);
    let pts: Vec<Vec2> = style(&layers[1]).subpaths[0].points.iter().map(|q| q.at).collect();
    assert_eq!(pts[2], Vec2::new(36.0, 36.0));
}

#[test]
fn gradients_keep_their_stops_and_line_in_the_canvass_coordinates() {
    let mut p = project();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100">
        <defs>
            <linearGradient id="l"><stop offset="0" stop-color="#ff0000"/>
                <stop offset="1" stop-color="#0000ff" stop-opacity="0.5"/></linearGradient>
            <radialGradient id="r" cx="50" cy="40" r="10" gradientUnits="userSpaceOnUse">
                <stop offset="0.25" stop-color="#00ff00"/><stop offset="1" stop-color="#000000"/></radialGradient>
        </defs>
        <rect x="10" y="10" width="100" height="20" fill="url(#l)" fill-opacity="0.2"/>
        <rect x="40" y="30" width="20" height="20" fill="url(#r)"/>
    </svg>"##;
    let layers = import_str(&mut p, svg);
    let lin = style(&layers[2]).fill.gradient().unwrap();
    assert_eq!(lin.kind, GradientKind::Linear);
    // along the box's top (its own box's units: 0 % to 100 % across), the stops as the file has
    // them (the fill's opacity left out)
    assert!(near(lin.start, Vec2::new(10.0, 10.0)) && near(lin.end, Vec2::new(110.0, 10.0)), "{lin:?}");
    assert_eq!(lin.stops.len(), 2);
    assert_eq!(lin.stops[0].colour, Rgba::new(1.0, 0.0, 0.0, 1.0));
    assert_eq!(lin.stops[1].colour, Rgba::new(0.0, 0.0, 1.0, 0.5));
    let rad = style(&layers[1]).fill.gradient().unwrap();
    assert_eq!(rad.kind, GradientKind::Radial);
    // from the middle to the rim straight below it
    assert!(near(rad.start, Vec2::new(50.0, 40.0)) && near(rad.end, Vec2::new(50.0, 50.0)), "{rad:?}");
    assert!((rad.stops[0].at - 0.25).abs() < 1e-6);
}

#[test]
fn a_non_zero_fill_with_a_stroke_is_split_its_overlaps_resolved_and_its_stroke_on_a_layer_above() {
    let mut p = project();
    // two squares the same way round overlapping: non-zero fills the overlap, even-odd wouldn't
    let both = "M10 10 L50 10 L50 50 L10 50 Z M30 30 L70 30 L70 70 L30 70 Z";
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
        <path id="pair" d="{both}" fill="#ff0000" stroke="#000000" stroke-width="2"/>
        <path d="{both}" fill="#ff0000" fill-rule="evenodd" stroke="#000000" stroke-width="2"/>
        <path d="M80 10 L90 10 L90 20 Z" fill="#ff0000"/>
    </svg>"##
    );
    let layers = import_str(&mut p, &svg);
    let names: Vec<&str> = layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["drawing", "Shape 4", "Shape 3", "pair", "pair"]);
    // bottom: the non-zero pair's fill, its overlap resolved into one outline (all closed), its
    // stroke clear
    let fill = style(&layers[4]);
    assert_eq!(fill.subpaths.len(), 1);
    assert!(fill.subpaths.iter().all(|s| s.closed));
    assert!(fill.stroke.is_none() && !fill.fill.is_none());
    // the outline's points are the union's corners: the overlap's inner corners not among them
    assert!(!fill.subpaths[0].points.iter().any(|q| near(q.at, Vec2::new(50.0, 50.0))));
    // right above: its stroke on the path as it was (two runs), fill clear
    let stroke = style(&layers[3]);
    assert_eq!(stroke.subpaths.len(), 2);
    assert!(stroke.fill.is_none() && !stroke.stroke.is_none() && (stroke.stroke_width - 2.0).abs() < 1e-5);
    // the even-odd one: one layer with both
    let odd = style(&layers[2]);
    assert_eq!(odd.subpaths.len(), 2);
    assert!(!odd.fill.is_none() && !odd.stroke.is_none());
    // a non-zero fill with nothing to resolve keeps its points (closed), one layer without a stroke
    let tri = style(&layers[1]);
    assert_eq!(tri.subpaths[0].points.len(), 3);
    assert!(tri.subpaths[0].closed && tri.subpaths[0].points[1].outward.is_some());
}

#[test]
fn clip_paths_become_hidden_mask_layers_under_the_first_layer_they_clip() {
    let mut p = project();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
        <defs>
            <clipPath id="one"><rect x="0" y="0" width="50" height="50"/></clipPath>
            <clipPath id="two"><rect x="0" y="0" width="20" height="20"/><circle cx="60" cy="60" r="10"/></clipPath>
        </defs>
        <g clip-path="url(#one)">
            <rect id="a" x="10" y="10" width="80" height="80" fill="#ff0000"/>
            <rect id="b" x="20" y="20" width="10" height="10" fill="#00ff00" fill-rule="evenodd"/>
        </g>
        <rect id="c" x="5" y="5" width="10" height="10" fill="#0000ff"/>
        <g clip-path="url(#two)">
            <rect id="d" x="0" y="0" width="90" height="90" fill="#ffff00" stroke="#000000" stroke-width="2"/>
        </g>
    </svg>"##;
    let layers = import_str(&mut p, svg);
    let view: Vec<(&str, usize, bool, bool, bool)> =
        layers.iter().map(|l| (l.name.as_str(), l.depth, l.masking.clipped, l.masking.hidden, l.is_group())).collect();
    // bottom up: one's black rect (hidden) under a and b (clipped), c plain, then two's shapes in a
    // hidden group of their own under d's fill (clipped) and d's stroke (not clipped)
    assert_eq!(
        view,
        [
            ("drawing", 0, false, false, true),
            ("d", 1, false, false, false),
            ("d", 1, true, false, false),
            ("Group", 1, false, true, true),
            ("Shape 2", 2, false, false, false),
            ("Shape 1", 2, false, false, false),
            ("c", 1, false, false, false),
            ("b", 1, true, false, false),
            ("a", 1, true, false, false),
            ("Shape 6", 1, false, true, false),
        ]
    );
    let base = style(&layers[9]);
    assert_eq!(base.fill, Paint::Colour(Rgba::BLACK));
    assert!(base.stroke.is_none());
    let corners: Vec<Vec2> = base.subpaths[0].points.iter().map(|q| q.at).collect();
    assert_eq!(corners[2], Vec2::new(50.0, 50.0));
}

#[test]
fn a_file_larger_than_the_canvas_is_shrunk_to_fit_and_centred() {
    let mut p = project();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="400">
        <rect x="0" y="0" width="400" height="400" fill="#ff0000" stroke="#000000" stroke-width="8"/>
    </svg>"##;
    let layers = import_str(&mut p, svg);
    // twice its middle (about 400 a side) against 200 × 100: a quarter
    let fill = style(&layers[2]);
    let far = fill.subpaths[0].points.iter().map(|q| q.at.x.max(q.at.y)).fold(0.0, f32::max);
    assert!((far - 100.0).abs() < 0.5, "{far}");
    assert!((style(&layers[1]).stroke_width - 2.0).abs() < 0.05);
    let g = &layers[0];
    assert_eq!(g.transform.position, Vec2::new(100.0, 50.0));
    let pivot = g.transform.pivot.unwrap();
    assert!((pivot.x - 50.0).abs() < 1.5 && (pivot.y - 50.0).abs() < 1.5, "{pivot:?}");
    // all of it drawn on the layer's picture: its far corner painted
    assert!(layers[2].pixels.pixel(98, 98)[3] > 0);
}

#[test]
fn hidden_shapes_stay_hidden_and_the_nearest_opacity_is_taken() {
    let mut p = project();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
        <g opacity="0.5"><g opacity="0.5"><rect x="0" y="0" width="10" height="10" fill="red"/></g></g>
        <rect x="0" y="0" width="10" height="10" fill="red" visibility="hidden"/>
    </svg>"##;
    let layers = import_str(&mut p, svg);
    // as measured: a group's opacity over a shape's is never multiplied into it
    assert!((layers[2].opacity - 0.5).abs() < 1e-4, "{}", layers[2].opacity);
    assert!(layers[2].visible && !layers[1].visible);

    // the shape's own opacity before its group's; a shape with none of its own takes its group's
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
        <g opacity="0.5">
          <rect id="own" x="0" y="0" width="10" height="10" fill="black" opacity="0.8"/>
          <rect id="inherited" x="20" y="0" width="10" height="10" fill="black"/>
        </g>
        <rect id="plain" x="40" y="0" width="10" height="10" fill="black"/>
    </svg>"##;
    let layers = import_str(&mut p, svg);
    let opacity = |name: &str| layers.iter().find(|l| l.name == name).map(|l| l.opacity);
    assert_eq!(opacity("own").map(|o| (o * 100.0).round()), Some(80.0));
    assert_eq!(opacity("inherited").map(|o| (o * 100.0).round()), Some(50.0));
    assert_eq!(opacity("plain"), Some(1.0));
}

#[test]
fn shapes_set_not_to_display_come_in_hidden_in_their_place() {
    let mut p = project();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
        <rect id="first" x="0" y="0" width="10" height="10" fill="red"/>
        <rect x="20" y="0" width="10" height="10" fill="green" display="none"/>
        <rect x="40" y="0" width="10" height="10" fill="blue" style="fill-opacity:1; display: none"/>
        <rect id="last" x="60" y="0" width="10" height="10" fill="blue"/>
    </svg>"##;
    let layers = import_str(&mut p, svg);
    // the group, then top first: last, Shape 3 (hidden), Shape 2 (hidden), first
    let names: Vec<(&str, bool)> = layers.iter().skip(1).map(|l| (l.name.as_str(), l.visible)).collect();
    assert_eq!(names, vec![("last", true), ("Shape 3", false), ("Shape 2", false), ("first", true)]);
}

#[test]
fn pieces_of_no_length_go_and_quadratics_become_cubics() {
    let mut p = project();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
        <path d="M0 0 L10 0 L10 0 L10 10 L0 10 L0 0 Z" fill="red"/>
        <path d="M0 50 Q30 20 60 50" fill="none" stroke="black"/>
    </svg>"##;
    let layers = import_str(&mut p, svg);
    let square = &style(&layers[2]).subpaths[0];
    assert_eq!(square.points.len(), 4);
    let q = &style(&layers[1]).subpaths[0];
    assert!(!q.closed);
    assert_eq!(q.points.len(), 2);
    // the cubic's handles two thirds of the way to the quadratic's control
    assert!(near(q.points[0].outward.unwrap(), Vec2::new(20.0, 30.0)));
    assert!(near(q.points[1].inward.unwrap(), Vec2::new(40.0, 30.0)));
    assert!(q.points[0].inward.is_none() && q.points[1].outward.is_none());
}

#[test]
fn what_isnt_an_svg_is_refused_and_pictures_and_text_inside_are_left_out() {
    let mut p = project();
    assert_eq!(import(&mut p, b"", "x", CANVAS).unwrap_err(), SvgError::Unreadable);
    assert_eq!(import(&mut p, b"not an svg", "x", CANVAS).unwrap_err(), SvgError::Unreadable);
    assert_eq!(import(&mut p, &[0x89, b'P', b'N', b'G'], "x", CANVAS).unwrap_err(), SvgError::Unreadable);
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
        <image href="file:///etc/passwd" width="10" height="10"/>
        <text x="10" y="10">Hi</text>
    </svg>"##;
    let layers = import_str(&mut p, svg);
    // the group alone, at the canvas's middle
    assert_eq!(layers.len(), 1);
    assert_eq!(layers[0].name, "drawing");
}
