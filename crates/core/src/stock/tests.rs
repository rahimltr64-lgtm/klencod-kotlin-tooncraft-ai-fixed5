use tooncraft_engine::brush::textures::{self, TextureKind};
use tooncraft_engine::brush::{BrushMode, BrushSettings, Setting, Switch, file};

use super::*;
use crate::brushes::{BrushLibrary, DEFAULT_BRUSH, DEFAULT_ERASER, DEFAULT_SMUDGE, preview};

fn stock() -> Vec<BrushSettings> {
    sets().into_iter().flat_map(|c| c.brushes).collect()
}

fn named(name: &str) -> BrushSettings {
    stock().into_iter().find(|b| b.name == name).unwrap_or_else(|| panic!("{name}"))
}

#[test]
fn the_stock_sets_come_in_order_each_brush_with_a_name_and_id_of_its_own() {
    let sets = sets();
    let names: Vec<&str> = sets.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Sketch", "Ink", "Paint", "Vectors", "Pixels", "Airbrushes", "Watercolors", "Fills"]);
    let brushes: Vec<Vec<&str>> = sets.iter().map(|c| c.brushes.iter().map(|b| b.name.as_str()).collect()).collect();
    assert_eq!(
        brushes,
        [
            vec![
                "Scribble Pencil",
                "Gritty Pencil",
                "HB Pencil",
                "6B Graphite",
                "3H Graphite",
                "Charcoal Stick",
                "Soft Chalk",
                "Streaked Chalk"
            ],
            vec!["Steady Ink", "Steady Fine Nib", "Fine Nib", "Ragged Ink", "Split Nib"],
            vec![
                "Plain Round",
                "Tapered Round",
                "Fading Round",
                "Oil Paint",
                "Thin Oil",
                "Hazy",
                "Scruffy",
                "Flat Bristle"
            ],
            vec!["Round Line", "Flat Line", "Round Shape", "Tapered Shape"],
            vec![
                "Single Pixel",
                "Clean Pixel",
                "Round Pixel 14",
                "Checkerboard Dither",
                "Plus Dither",
                "Dot Grid Dither",
                "Column Dither",
                "Row Dither"
            ],
            vec!["Soft Spray", "Medium Spray", "Hard Spray", "Wide Spray", "Halo"],
            vec!["Wash", "Blotted Wash", "Fine Wash", "Flat Wash", "Dry Wash", "Pooled Edges"],
            vec!["Lasso Fill", "Lasso Fill Under", "Vector Lasso Fill", "Vector Lasso Fill Under"],
        ]
    );
    // ids and names unique, none an id or name of our brushes from before
    let legacy: Vec<BrushSettings> = BrushLibrary::defaults()
        .collections
        .into_iter()
        .find(|c| c.id == crate::brushes::LEGACY_COLLECTION)
        .map(|c| c.brushes)
        .unwrap();
    let mut ids = std::collections::HashSet::new();
    let mut names = std::collections::HashSet::new();
    for b in stock().iter().chain(&legacy) {
        assert!(ids.insert(b.id.clone()), "{} twice", b.id);
        assert!(names.insert(b.name.to_lowercase()), "{} twice", b.name);
        assert!(b.id.starts_with("tooncraft.brush."), "{}", b.id);
    }
    assert_eq!((stock().len(), legacy.len()), (48, 22));
    let set_ids: Vec<String> = sets.iter().map(|c| c.id.clone()).collect();
    assert!(set_ids.iter().all(|id| id.starts_with("tooncraft.brushes.")));
    // the brush tools start with stock brushes: the tapered round, the plain round and the hard spray
    assert_eq!(
        [DEFAULT_BRUSH, DEFAULT_ERASER, DEFAULT_SMUDGE],
        ["tooncraft.brush.tapered_round", "tooncraft.brush.plain_round", "tooncraft.brush.hard_spray"]
    );
    let place = |id: &str| sets.iter().position(|c| c.brushes.iter().any(|b| b.id == id));
    assert_eq!((place(DEFAULT_BRUSH), place(DEFAULT_ERASER), place(DEFAULT_SMUDGE)), (Some(2), Some(2), Some(5)));
}

#[test]
fn every_stock_brush_is_in_range_reads_back_from_its_file_and_paints() {
    for b in stock() {
        assert_eq!(b.clone().clamped(), b, "{} is out of range", b.name);
        for brush in std::iter::once(&b).chain(b.dual.as_deref()) {
            let shape = textures::find(&brush.shape).unwrap_or_else(|| panic!("{}: {}", b.name, brush.shape));
            let grain = textures::find(&brush.grain).unwrap_or_else(|| panic!("{}: {}", b.name, brush.grain));
            assert_eq!((shape.kind, grain.kind), (TextureKind::Shape, TextureKind::Grain), "{}", b.name);
        }
        // its file holds it whole
        assert_eq!(file::read(&file::write(&b)).as_ref(), Some(&b), "{}", b.name);
        // a stroke across a picture paints, and only as far as the picture
        let px = preview(&b, 250, 80);
        assert_eq!(px.len(), 250 * 80 * 4);
        let painted = px.chunks(4).filter(|p| p[3] > 0).count();
        assert!(painted > 150, "{}: {painted}", b.name);
    }
}

#[test]
fn the_pixel_brushes_lay_unbroken_one_pixel_lines() {
    for name in ["Single Pixel", "Clean Pixel"] {
        let b = named(name);
        assert!(b.spacing <= 1.0 && b.spacing > 0.95, "{name}: {}", b.spacing);
        assert!(!b.anti_aliasing && b.max_size == 1.0, "{name}");
        // a long straight line along a row: every pixel it passes painted, all or nothing
        let mut raster = tooncraft_engine::raster::Raster::new(320, 8);
        let colours = tooncraft_engine::brush::stroke::Colours {
            primary: tooncraft_engine::colour::Rgba::WHITE,
            secondary: tooncraft_engine::colour::Rgba::WHITE,
        };
        let mut s = b.clone();
        s.smoothing = 0.0;
        let mut builder = tooncraft_engine::brush::StrokeBuilder::new(&s, 1.0, colours, 1);
        let mut paint = tooncraft_engine::paint::StrokePaint::new(
            &raster,
            tooncraft_engine::colour::Rgba::WHITE,
            1.0,
            &s,
            tooncraft_engine::paint::PaintMode::Paint,
        );
        for i in 0..=60 {
            let dabs = builder.add(tooncraft_engine::brush::Sample::new(10.0 + i as f32 * 5.0, 4.5, 1.0));
            let r = paint.add_dabs(&dabs);
            paint.apply(&mut raster, r);
        }
        let r = paint.add_dabs(&builder.finish());
        paint.apply(&mut raster, r);
        let row = raster.read_rect(tooncraft_engine::geom::IRect::new(0, 4, 320, 5));
        let alpha: Vec<u8> = row.chunks(4).map(|p| p[3]).collect();
        let gaps = (11..309).filter(|&x| alpha[x] == 0).count();
        assert_eq!(gaps, 0, "{name}: {alpha:?}");
        assert!(alpha.iter().all(|a| *a == 0 || *a == 255), "{name}");
    }
}

/// The rule the stock settings were moved by (`stock_brushes.rs` is written by a script that keeps
/// the settings before the move): FNV-1a of the brush's name and the setting's file key, mixed.
fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// How much brush `name` moves setting `key`: 1 % to 2.95 % of it, up or down, the same every time.
fn moved(name: &str, key: &str) -> f64 {
    let mut z = (fnv(name) ^ fnv(key).rotate_left(17)).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    let share = 0.01 + 0.0195 * ((z >> 40) as f64 / (1u64 << 24) as f64);
    if z & 1 == 0 { share } else { -share }
}

/// `value` moved by `by` to four figures, inside `low..high` (the other way where it would leave
/// them); nothing at none or either end moves; whole numbers move only to a whole number within 3 %.
fn shifted(value: f64, by: f64, (low, high): (f64, f64), whole: bool) -> f64 {
    let inside = |v: f64| v > low + 1e-6 && v < high - 1e-6;
    if value.abs() < 1e-6 || !inside(value) {
        return value;
    }
    let figures = |v: f64| {
        let scale = 10f64.powi(3 - v.abs().log10().floor() as i32);
        (v * scale).round() / scale
    };
    [value * (1.0 + by), value * (1.0 - by)]
        .into_iter()
        .map(|v| if whole { v.round() } else { figures(v) })
        .find(|&v| inside(v) && (v / value - 1.0).abs() <= 0.03 + 1e-9 && v != value)
        .unwrap_or(value)
}

#[test]
fn the_rule_moves_each_value_one_to_three_hundredths_and_keeps_ends_and_none() {
    for (name, key) in [("Tapered Round", "spacing"), ("Tapered Round", "flow"), ("Halo", "spacing")] {
        let by = moved(name, key);
        assert!((0.01..=0.0295).contains(&by.abs()), "{name} {key} {by}");
        assert_eq!(by, moved(name, key), "the same every time");
    }
    assert_ne!(moved("Soft Spray", "spacing"), moved("Medium Spray", "spacing"));
    assert_eq!(shifted(0.0, 0.03, (0.0, 1.0), false), 0.0);
    assert_eq!(shifted(1.0, -0.03, (0.0, 1.0), false), 1.0);
    assert_eq!(shifted(-1.0, 0.03, (-1.0, 1.0), false), -1.0);
    assert!((shifted(0.5, 0.02, (0.0, 1.0), false) - 0.51).abs() < 1e-9);
    // past the end it moves the other way
    assert!((shifted(0.99, 0.02, (0.0, 1.0), false) - 0.9702).abs() < 1e-9);
    // whole numbers: 150 moves to 153 or 147, 20 can't move within 3 %
    assert!([147.0, 153.0].contains(&shifted(150.0, 0.02, (1.0, 5000.0), true)));
    assert_eq!(shifted(20.0, 0.029, (1.0, 5000.0), true), 20.0);
}

#[test]
fn the_stock_settings_sit_within_three_hundredths_of_the_values_they_were_moved_from() {
    // (brush, setting, its file key, the value before the move), checked by hand
    let checked: [(&str, Setting, &str, f64); 16] = [
        ("Tapered Round", Setting::SizePressure, "sizePressureControl", 0.8),
        ("Tapered Round", Setting::DefaultSize, "defaultSize", 0.1),
        ("Tapered Round", Setting::MaxSize, "maxSize", 512.0),
        ("Plain Round", Setting::DefaultSize, "defaultSize", 0.117),
        ("Hard Spray", Setting::FlowPressure, "flowPressureControl", 0.82),
        ("Soft Spray", Setting::FlowPressure, "flowPressureControl", 0.98),
        ("Medium Spray", Setting::FlowPressure, "flowPressureControl", 0.98),
        ("Wide Spray", Setting::Scatter, "scatter", 8.028_16),
        ("Wide Spray", Setting::StampCountPressure, "stampCountPressureControl", 0.89),
        ("Wide Spray", Setting::MaxSize, "maxSize", 51.0),
        ("Flat Wash", Setting::BaseRotation, "baseRotation", 4.712_389),
        ("Flat Wash", Setting::MaxSize, "maxSize", 150.0),
        ("Halo", Setting::Flow, "flow", 0.245_910_24),
        ("Halo", Setting::RelativeDualSize, "relativeDualBrushSize", 0.204_245_7),
        ("Oil Paint", Setting::Attack, "attack", 0.74),
        ("Steady Ink", Setting::Smoothing, "smoothing", 0.38),
    ];
    for (name, setting, key, before) in checked {
        let now = f64::from(setting.get(&named(name)));
        let (lo, hi) = setting.range();
        let whole = matches!(setting, Setting::MinSize | Setting::MaxSize | Setting::StampCount);
        let rule = shifted(before, moved(name, key), (f64::from(lo), f64::from(hi)), whole);
        assert!((now - rule).abs() <= 1e-6 * rule.abs().max(1.0), "{name} {key}: {now} against {rule}");
        let share = (now / before - 1.0).abs();
        assert!(share <= 0.03, "{name} {key}: {share}");
        // these all move: none sits at an end, and the whole ones have room to
        if key != "maxSize" || before >= 50.0 {
            assert!(share >= 0.009, "{name} {key} didn't move: {now}");
        }
    }
    // the same value moves differently in different brushes
    assert_ne!(named("Soft Spray").flow_pressure, named("Medium Spray").flow_pressure);
    // values at an end, none, and switches and choices stay
    let oil = named("Oil Paint");
    assert_eq!((oil.wetness, oil.max_opacity, oil.load, oil.fall_off), (1.0, 1.0, 1.0, 0.0));
    assert!(oil.random_base_rotation && !oil.scatter_all_directions && oil.grain_inverted);
    let fill = named("Lasso Fill Under");
    assert!(fill.auto_fill && fill.draw_behind);
    assert_eq!(named("Round Line").mode, BrushMode::VectorStroke);
    assert_eq!(named("Tapered Shape").mode, BrushMode::VectorShape);
    // whole numbers too small to move within 3 % stay; spacing of stamps just touching only closes
    let pixel = named("Single Pixel");
    assert_eq!((pixel.max_size, pixel.min_size, pixel.default_size), (1.0, 1.0, 1.0));
    assert!(pixel.spacing < 1.0 && pixel.spacing >= 0.97);
    // a grain laid at its own size stays at it (pixel patterns would blur)
    for dither in ["Checkerboard Dither", "Plus Dither", "Dot Grid Dither", "Column Dither", "Row Dither"] {
        let b = named(dither);
        assert_eq!((b.grain_scale, b.grain_movement, b.min_size, b.max_size), (1.0, 1.0, 2.0, 14.0), "{dither}");
        assert!(!Switch::AntiAliasing.get(&b), "{dither}");
    }
}

/// Writes each shipped brush's file (`<id>.json`) and preview (`previews/<id>.pgm`) into the folder
/// `STOCK_OUT` names, and each brush
/// file in the folder `BRUSHES_IN` names as the app reads it (`<file>.json`), for checks kept
/// outside: `STOCK_OUT=dir BRUSHES_IN=dir cargo test -p tooncraft-core --lib write_stock_files -- --ignored`.
#[test]
#[ignore]
fn write_stock_files() {
    let Ok(out) = std::env::var("STOCK_OUT") else { return };
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(out.join("read")).unwrap();
    std::fs::create_dir_all(out.join("previews")).unwrap();
    for c in BrushLibrary::defaults().collections {
        for b in &c.brushes {
            let v = serde_json::json!({"collection": c.name, "brush": file::write(b)});
            std::fs::write(out.join(format!("{}.json", b.id)), serde_json::to_vec_pretty(&v).unwrap()).unwrap();
            // its preview's coverage, as a grey picture
            let (w, h) = (500u32, 160u32);
            let mut pgm = format!("P5 {w} {h} 255 ").into_bytes();
            pgm.extend(preview(b, w, h).chunks(4).map(|p| p[3]));
            std::fs::write(out.join("previews").join(format!("{}.pgm", b.id)), pgm).unwrap();
        }
    }
    if let Ok(dir) = std::env::var("BRUSHES_IN") {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let Ok(bytes) = std::fs::read(entry.path()) else { continue };
            let Some(b) = serde_json::from_slice(&bytes).ok().as_ref().and_then(file::read) else { continue };
            let name = format!("{}.json", entry.file_name().to_string_lossy());
            std::fs::write(out.join("read").join(name), serde_json::to_vec_pretty(&file::write(&b)).unwrap()).unwrap();
        }
    }
}
