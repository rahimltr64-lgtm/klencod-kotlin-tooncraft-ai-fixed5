//! Brush files of our own making in each format read through, their settings as the mapping says;
//! damaged files refused or read in part (never a panic); real files from a corpus kept outside
//! the repository (`TC_BRUSH_CORPUS=<folder>[;<folder>...] cargo test -p tooncraft-engine --lib
//! a_corpus_of_real_brush_files -- --ignored --nocapture`).

use super::keyed::{Value, write};
use super::*;
use crate::brush::{BlendMode, GrainMode};
use crate::projfile::{ZipWriter, png};

pub fn decode(bytes: &[u8]) -> Option<Picture> {
    png::decode(bytes).map(|(w, h, rgba)| Picture { width: w as usize, height: h as usize, rgba })
}

pub fn read_file(bytes: &[u8], name: &str) -> Result<Imported, ImportError> {
    let mut n = 0;
    let mut ids = || {
        n += 1;
        format!("id-{n}")
    };
    read(bytes, name, &decode, &mut ids)
}

/// A grey PNG `w` × `h` of a disc in the middle (white paints), its edge `soft` pixels wide.
pub fn disc_png(w: u32, h: u32, soft: f32) -> Vec<u8> {
    let mut grey = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - w as f32 / 2.0, y as f32 + 0.5 - h as f32 / 2.0);
            let r = (dx * dx + dy * dy).sqrt();
            let edge = w.min(h) as f32 / 2.0 - 2.0;
            grey.push((((edge - r) / soft.max(0.5)).clamp(0.0, 1.0) * 255.0) as u8);
        }
    }
    png::encode_grey(w, h, &grey).unwrap()
}

/// A noisy grey PNG to stand for a grain.
pub fn noise_png(w: u32, h: u32) -> Vec<u8> {
    let grey: Vec<u8> = (0..w * h).map(|i| ((i.wrapping_mul(2_654_435_761) >> 13) & 0xFF) as u8).collect();
    png::encode_grey(w, h, &grey).unwrap()
}

/// A `.brush` zip of `fields` with these pictures, under `prefix` (and a second brush's under
/// `Sub01/`), written into `zip`.
pub fn brush_files(
    zip: &mut ZipWriter,
    prefix: &str,
    fields: &[(&str, Value)],
    shape: Option<&[u8]>,
    grain: Option<&[u8]>,
) {
    zip.file(&format!("{prefix}Brush.archive"), &write::archive(fields));
    if let Some(s) = shape {
        zip.file(&format!("{prefix}Shape.png"), s);
    }
    if let Some(g) = grain {
        zip.file(&format!("{prefix}Grain.png"), g);
    }
}

pub fn real(v: f64) -> Value {
    Value::Real(v)
}

pub fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

pub fn curve(points: &[(f64, f64)]) -> Value {
    Value::Array(points.iter().map(|(x, y)| Value::String(format!("{{{x}, {y}}}"))).collect())
}

/// A pencil-like brush with its own shape and grain.
pub fn pencil() -> Vec<u8> {
    let mut zip = ZipWriter::new(0);
    let fields = [
        ("name", text("Graphite Test")),
        ("plotSpacing", real(0.05)),
        ("maxSize", real(0.25)),
        ("minSize", real(0.01)),
        ("paintSize", real(0.4)),
        ("plotJitter", real(0.5)),
        ("shapeScatter", real(0.5)),
        ("shapeRandomise", Value::Bool(true)),
        ("shapeRotation", real(1.0)),
        ("shapeCount", real(0.2)),
        ("dynamicsGlazedFlow", real(0.6)),
        ("maxOpacity", real(0.9)),
        ("renderingRecursiveMixing", Value::Bool(true)),
        ("dynamicsPressureSize", real(0.8)),
        ("dynamicsPressureOpacity", real(0.5)),
        ("dynamicsPressureSizeCurve", curve(&[(0.0, 0.0), (1.0, 1.0)])),
        ("dynamicsJitterSize", real(0.2)),
        ("textureApplication", Value::Int(1)),
        ("textureScale", real(1.0)),
        ("grainDepth", real(0.7)),
        ("textureContrast", real(0.25)),
        ("grainBlendModeExtended", Value::Int(7)),
        ("extendedBlend2", Value::Int(1)),
        ("plotSmoothing", real(0.3)),
        ("dynamicsJitterHue", real(0.1)),
        ("bundledShapePath", Value::String("$null".into())),
    ];
    brush_files(&mut zip, "", &fields, Some(&disc_png(64, 64, 6.0)), Some(&noise_png(128, 128)));
    zip.finish()
}

/// A round soft airbrush naming a stock shape and glazing at a low flow.
pub fn airbrush(name: &str) -> Vec<(&'static str, Value)> {
    vec![
        ("name", Value::String(name.to_owned())),
        ("plotSpacing", real(0.1)),
        ("maxSize", real(1.0)),
        ("bundledShapePath", text("shape-medium-hard.png")),
        ("dynamicsGlazedFlow", real(0.5)),
        ("renderingMaxTransfer", Value::Bool(true)),
    ]
}

/// A set of two brushes, its list in XML.
pub fn set() -> Vec<u8> {
    let mut zip = ZipWriter::new(0);
    let list = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
                <key>brushes</key><array><string>B2</string><string>A1</string></array>\
                <key>name</key><string>Sky &amp; Sea</string></dict></plist>";
    zip.file("brushset.plist", list.as_bytes());
    brush_files(&mut zip, "A1/", &airbrush("First"), None, None);
    brush_files(&mut zip, "B2/", &airbrush("Second"), None, None);
    // a dual brush's second beside the second brush
    // its own picture (the path null), half as big
    let mut second = airbrush("Its Second");
    second.retain(|(k, _)| !matches!(*k, "maxSize" | "bundledShapePath"));
    second.push(("maxSize", real(0.5)));
    second.push(("bundledShapePath", Value::String("$null".into())));
    brush_files(&mut zip, "B2/Sub01/", &second, Some(&disc_png(32, 32, 1.0)), None);
    zip.finish()
}

#[test]
fn files_are_told_by_what_they_hold() {
    assert_eq!(format_of(&pencil(), "x.zip"), Some(Format::Brush));
    assert_eq!(format_of(&set(), "whatever"), Some(Format::BrushSet));
    assert_eq!(format_of(b"not a brush", "a.txt"), None);
    assert_eq!(format_of(b"not a brush", "a.brush"), Some(Format::Brush));
    assert_eq!(format_of(&gbr::tests::gbr(2, "x", 4, 4, 1, 20), "x"), Some(Format::Gbr));
    let vbr = format!("{}\n1.0\nRound\n10\n5\n1.0\n1.0\n0\n", gbr::GENERATED_MAGIC);
    assert_eq!(format_of(vbr.as_bytes(), "y"), Some(Format::Vbr));
    let preset = kpp::tests::kpp(&kpp::tests::auto_preset("P", 20.0, 0.1, 1.0, 1.0, ""));
    assert_eq!(format_of(&preset, "p.png"), Some(Format::Kpp));
    assert_eq!(ending("C:\\a\\B.BrushSet"), "brushset");
    assert_eq!(stem("/x/y/Inks.brushset"), "Inks");
}

#[test]
fn a_brush_file_maps_onto_our_settings() {
    let read = read_file(&pencil(), "Pencils.brush").unwrap();
    assert_eq!(read.collection, "Pencils");
    let b = &read.brushes[0];
    assert_eq!(b.name, "Graphite Test");
    // the shape and grain pictures taken in: its own, at their own sizes
    assert_eq!(read.textures.len(), 2);
    let shape = read.textures.iter().find(|t| t.id == b.shape).unwrap();
    assert_eq!((shape.kind, shape.width, shape.height), (TextureKind::Shape, 64, 64));
    let grain = read.textures.iter().find(|t| t.id == b.grain).unwrap();
    assert_eq!((grain.kind, grain.width), (TextureKind::Grain, 128));
    // sizes: the file's units at 256 px each (a picture's square), the least at least a pixel
    assert_eq!((b.max_size, b.min_size), (64.0, 3.0));
    assert!((b.default_size - 0.4).abs() < 1e-6);
    // spacing: (0.0083 + √2·0.05) of the square, half a pixel and 0.05 more, at the size a pen half
    // pressed draws (the size follows the pressure)
    let start = b.size_px(b.default_size);
    let half = start * (1.0 - b.size_pressure / 2.0);
    let theirs = (0.0083 + std::f32::consts::SQRT_2 * 0.05) * half * 262.0 / 256.0 + 0.55;
    assert!((b.spacing * half - theirs).abs() < 1e-3, "{} vs {theirs}", b.spacing * half);
    // jitter 0.5 moves a stamp up to half of half its diagonal and a pixel: as far at the start size
    let reach = 0.5 * start / std::f32::consts::SQRT_2 + 1.0;
    assert!((b.scatter - reach / (start / 2.0)).abs() < 1e-4, "{}", b.scatter);
    assert!(b.scatter_all_directions);
    // a stamp count of floor(15 × 0.2) + 1
    assert_eq!(b.stamp_count, 4.0);
    assert_eq!((b.rotation_jitter, b.rotation_behaviour, b.random_base_rotation), (0.5, 1.0, true));
    // intense blending builds up: the flow through the opacity range to the power 2.5
    assert!((b.flow - (0.9f32 * 0.6).powf(2.5)).abs() < 1e-5);
    assert_eq!(b.max_opacity, 0.9);
    // a straight pressure curve: the same weight (the size's down to the least size at the start size)
    assert!((b.size_pressure - 0.8 * (1.0 - 3.0 / start)).abs() < 1e-4, "{}", b.size_pressure);
    assert!((b.opacity_pressure - 0.5).abs() < 1e-4);
    assert_eq!(b.size_jitter, 0.2);
    // a grain fixed to the canvas: over the whole stroke at the picture's width times the scale
    // over √2, our tile the kept width times our scale
    assert_eq!(b.grain_mode, GrainMode::PerStroke);
    assert!((b.grain_scale - 1.0 / std::f32::consts::SQRT_2).abs() < 1e-5);
    assert_eq!((b.grain_depth, b.grain_contrast), (0.7, 0.25));
    assert_eq!(b.grain_blend_mode, BlendMode::Subtract);
    assert_eq!(b.blend_mode, BlendMode::Multiply);
    assert_eq!((b.smoothing, b.hue_jitter), (0.3, 0.1));
}

#[test]
fn a_set_keeps_its_name_order_and_dual_brushes() {
    let read = read_file(&set(), "file name.brushset").unwrap();
    assert_eq!(read.collection, "Sky & Sea");
    let names: Vec<&str> = read.brushes.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Second", "First"]);
    let (with, alone) = (&read.brushes[0], &read.brushes[1]);
    assert!(alone.dual.is_none());
    let second = with.dual.as_deref().unwrap();
    assert_eq!(second.name, "Its Second");
    // its own picture; sized against the first by their greatest sizes (a round's 256 × 0.8157
    // ÷ our disc's share, a picture's 256: 128 against 215.6)
    assert!(read.textures.iter().any(|t| t.id == second.shape));
    let first = 256.0 * dotbrush::THEIR_ROUND_SHARE / abr::ROUND_DISC as f32;
    assert!((with.relative_dual_size - 128.0 / first.round()).abs() < 0.01, "{}", with.relative_dual_size);
    // a medium-hard stock round: our round at 0.75, drawn
    assert!(alone.shape.starts_with(abr::SOFT_TIP_PREFIX));
    // a uniform glaze at flow 0.5 keeps the strongest stamp: whole stamps held to √(0.5^2.5)
    assert_eq!(alone.flow, 1.0);
    assert!((alone.max_opacity - 0.5f32.powf(2.5).sqrt()).abs() < 1e-4);
    // a binary list and no list at all read too
    let mut zip = ZipWriter::new(0);
    let list = Value::Dict(vec![("name".into(), text("Binary")), ("brushes".into(), Value::Array(vec![text("only")]))]);
    zip.file("brushset.plist", &write::plist(&list));
    brush_files(&mut zip, "only/", &airbrush("Only"), None, None);
    let read = read_file(&zip.finish(), "b.brushset").unwrap();
    assert_eq!((read.collection.as_str(), read.brushes.len()), ("Binary", 1));
    let mut zip = ZipWriter::new(0);
    brush_files(&mut zip, "x/", &airbrush("Listless"), None, None);
    let read = read_file(&zip.finish(), "Listless.brushset").unwrap();
    assert_eq!((read.collection.as_str(), read.brushes[0].name.as_str()), ("Listless", "Listless"));
}

#[test]
fn presets_and_bundles_read_with_their_pictures() {
    let extra = "<param name=\"PressureRotation\" type=\"string\">true</param>\
                 <param name=\"RotationSensor\" type=\"string\">&lt;params id=\"drawingangle\"/&gt;</param>";
    let read =
        read_file(&kpp::tests::kpp(&kpp::tests::auto_preset("Flat", 30.0, 0.2, 0.9, 0.4, extra)), "Flat.kpp").unwrap();
    let b = &read.brushes[0];
    assert_eq!((b.name.as_str(), b.spacing), ("Flat", 0.2));
    // 30 px kept as the size it starts at; the angle turned the other way round
    assert!((b.size_px(b.default_size) - 30.0).abs() <= 1.0);
    assert!((b.base_rotation - (std::f32::consts::TAU - 0.5)).abs() < 1e-4);
    assert_eq!(b.rotation_behaviour, 1.0);
    // a flattened round drawn; wash mode: flow 0.5 building up to the opacity 0.8
    assert!(read.textures.iter().any(|t| t.id == b.shape && t.kind == TextureKind::Shape));
    assert_eq!((b.flow, b.max_opacity), (0.5, 0.8));
    assert!((b.size_pressure - 1.0).abs() < 1e-4);
    // a bundle: a preset naming a tip and a texture it holds
    let definition = "&lt;Brush type=\"gbr_brush\" filename=\"leaf.gbr\" spacing=\"0.3\" scale=\"1\"/&gt;";
    let preset = format!(
        "<Preset paintopid=\"paintbrush\" name=\"Leafy\"><param name=\"brush_definition\">{definition}</param>\
         <param name=\"Texture/Pattern/Enabled\">true</param><param name=\"Texture/Pattern/PatternFileName\">paper.png</param>\
         <param name=\"Texture/Pattern/Scale\">2</param><param name=\"Texture/Pattern/TexturingMode\">1</param>\
         <param name=\"Texture/Pattern/Strength\">0.6</param></Preset>"
    );
    let mut zip = ZipWriter::new(0);
    zip.file("mimetype", b"application/x-test-resourcebundle");
    zip.file(
        "META-INF/manifest.xml",
        b"<manifest><file-entry full-path=\"brushes/leaf.gbr\" md5sum=\"ab\"/></manifest>",
    );
    zip.file("meta.xml", b"<meta><title>Garden Set</title></meta>");
    zip.file("paintoppresets/leafy.kpp", &kpp::tests::kpp(&preset));
    zip.file("brushes/leaf.gbr", &gbr::tests::gbr(2, "leaf", 12, 8, 1, 30));
    zip.file("patterns/paper.png", &noise_png(64, 64));
    let read = read_file(&zip.finish(), "garden.bundle").unwrap();
    assert_eq!(read.collection, "Garden Set");
    let b = &read.brushes[0];
    assert_eq!((b.name.as_str(), b.spacing), ("Leafy", 0.3));
    let tip = read.textures.iter().find(|t| t.id == b.shape).unwrap();
    assert_eq!((tip.width, tip.height), (12, 8));
    assert_eq!((b.grain_mode, b.grain_movement, b.grain_scale), (GrainMode::PerStamp, 1.0, 2.0));
    assert_eq!((b.grain_blend_mode, b.grain_depth), (BlendMode::Subtract, 0.6));
    assert!(read.missing.is_empty());
}

#[test]
fn brushes_pipes_and_generated_brushes_read() {
    let read = read_file(&gbr::tests::gbr(2, "Dots", 20, 10, 1, 40), "Dots.gbr").unwrap();
    let b = &read.brushes[0];
    assert_eq!((b.name.as_str(), b.spacing), ("Dots", 0.4));
    assert!((b.size_px(b.default_size) - 20.0).abs() <= 1.0);
    let vbr = format!("{}\n1.5\nStar\ndiamond\n20.0\n25.0\n5\n0.5\n2.0\n30.0\n", gbr::GENERATED_MAGIC);
    let read = read_file(vbr.as_bytes(), "Star.vbr").unwrap();
    let b = &read.brushes[0];
    assert_eq!((b.name.as_str(), b.spacing), ("Star", 0.2));
    assert!((b.size_px(b.default_size) - 50.0).abs() <= 1.0);
    assert!((b.base_rotation - 30f32.to_radians()).abs() < 1e-4);
    let circle = format!("{}\n1.0\nRound\n25\n5\n0.5\n1.0\n0\n", gbr::GENERATED_MAGIC);
    let b = &read_file(circle.as_bytes(), "Round.vbr").unwrap().brushes[0];
    assert!(b.shape.starts_with(abr::SOFT_TIP_PREFIX));
}

/// A sub tool database of one brush with a thumbnail tip and a texture.
pub fn sut() -> Vec<u8> {
    use crate::projfile::sqlite::Value as V;
    use crate::projfile::sqlitewrite::{NewTable, write};
    let key = "tip:data:0001";
    let key16: Vec<u8> = key.encode_utf16().flat_map(u16::to_le_bytes).chain([0, 0]).collect();
    let tex = "paper:data:0002";
    let tex16: Vec<u8> = tex.encode_utf16().flat_map(u16::to_le_bytes).chain([0, 0]).collect();
    // a tar holding a thumbnail
    let tar = |png: &[u8]| {
        let mut header = vec![0u8; 512];
        header[..13].copy_from_slice(b"thumbnail.png");
        let size = format!("{:011o}\0", png.len());
        header[124..136].copy_from_slice(size.as_bytes());
        header[257..262].copy_from_slice(b"ustar");
        let mut out = header;
        out.extend_from_slice(png);
        out.resize(out.len().div_ceil(512) * 512 + 1024, 0);
        out
    };
    // a dark tip on white
    let mut tip = Vec::new();
    for y in 0..40u32 {
        for x in 0..40u32 {
            let d = ((x as f32 - 19.5).powi(2) + (y as f32 - 19.5).powi(2)).sqrt();
            let v = if d < 15.0 { 0u8 } else { 255 };
            tip.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let tip_png = png::encode(40, 40, &tip).unwrap();
    let nodes = NewTable::new(
        "Node",
        &[("NodeName", "TEXT"), ("NodeVariantID", "INTEGER")],
        &[],
        vec![vec![V::Text("Inky Pen".into()), V::Int(7)], vec![V::Text("A Folder".into()), V::Null]],
    );
    let variant = NewTable::new(
        "Variant",
        &[
            ("VariantID", "INTEGER"),
            ("BrushSize", "REAL"),
            ("BrushInterval", "REAL"),
            ("Opacity", "REAL"),
            ("BrushFlow", "REAL"),
            ("BrushRotation", "REAL"),
            ("BrushPatternImageArray", "BLOB"),
            ("TextureImage", "BLOB"),
            ("TextureDensity", "REAL"),
            ("TextureScale2", "REAL"),
        ],
        &[],
        vec![vec![
            V::Int(7),
            V::Real(24.0),
            V::Real(15.0),
            V::Real(80.0),
            V::Real(50.0),
            V::Real(30.0),
            V::Blob(key16),
            V::Blob(tex16),
            V::Real(40.0),
            V::Real(150.0),
        ]],
    );
    let materials = NewTable::new(
        "MaterialFile",
        &[("CatalogPath", "TEXT"), ("FileData", "BLOB")],
        &[],
        vec![
            vec![V::Text(format!("x/{key}")), V::Blob(tar(&tip_png))],
            vec![V::Text(format!("x/{tex}")), V::Blob(tar(&noise_png(32, 32)))],
        ],
    );
    write(&[nodes, variant, materials])
}

#[test]
fn a_sub_tool_reads_its_thumbnails_and_settings() {
    let read = read_file(&sut(), "Inks.sut").unwrap();
    assert_eq!(read.brushes.len(), 1);
    let b = &read.brushes[0];
    assert_eq!((b.name.as_str(), b.spacing, b.max_opacity, b.flow), ("Inky Pen", 0.15, 0.8, 0.5));
    assert!((b.size_px(b.default_size) - 24.0).abs() <= 1.0);
    assert!((b.base_rotation - 30f32.to_radians()).abs() < 1e-4);
    // the dark disc on white as ink
    let tip = read.textures.iter().find(|t| t.id == b.shape).unwrap();
    assert_eq!((tip.width, tip.grey[20 * 40 + 20], tip.grey[0]), (40, 255, 0));
    assert_eq!((b.grain_mode, b.grain_depth, b.grain_scale), (GrainMode::PerStroke, 0.4, 1.5));
}

/// Every file of ours, cut short at many lengths and with bytes changed, read without a panic.
#[test]
fn damaged_brush_files_are_refused_or_read_in_part_never_a_panic() {
    let started = std::time::Instant::now();
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("p.brush", pencil()),
        ("s.brushset", set()),
        ("k.kpp", kpp::tests::kpp(&kpp::tests::auto_preset("P", 20.0, 0.1, 0.5, 0.7, ""))),
        ("g.gbr", gbr::tests::gbr(2, "x", 16, 16, 4, 20)),
        ("t.sut", sut()),
    ];
    let mut cuts = 0;
    for (name, bytes) in &files {
        assert!(read_file(bytes, name).is_ok(), "{name} whole");
        // cut at every length up to 600 bytes, then in steps
        let step = (bytes.len() / 300).max(1);
        let lengths = (0..bytes.len().min(600)).chain((600..bytes.len()).step_by(step));
        for len in lengths {
            let _ = read_file(&bytes[..len], name);
            cuts += 1;
        }
        // bytes changed through the file
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        for _ in 0..200 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let mut damaged = bytes.clone();
            let at = (state % damaged.len() as u64) as usize;
            damaged[at] ^= (state >> 32) as u8 | 1;
            let _ = read_file(&damaged, name);
        }
    }
    assert!(read_file(&[], "x.brush").is_err());
    assert!(read_file(&[0; 64], "x.kpp").is_err());
    eprintln!("{cuts} cut files read in {:?}", started.elapsed());
}

/// Real brush files kept outside the repository: every file read, its brushes counted.
#[test]
#[ignore = "needs TC_BRUSH_CORPUS"]
fn a_corpus_of_real_brush_files_reads() {
    let Ok(folders) = std::env::var("TC_BRUSH_CORPUS") else { return };
    let mut files = Vec::new();
    let mut walk = vec![];
    for f in folders.split(';').filter(|f| !f.trim().is_empty()) {
        walk.push(std::path::PathBuf::from(f.trim()));
    }
    while let Some(p) = walk.pop() {
        if p.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&p) {
                walk.extend(entries.flatten().map(|e| e.path()));
            }
        } else if ENDINGS.contains(&ending(&p.to_string_lossy()).as_str()) {
            files.push(p);
        }
    }
    files.sort();
    let (mut ok, mut brushes, mut failed) = (0, 0, Vec::new());
    let mut by_format: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
    for p in &files {
        let Ok(bytes) = std::fs::read(p) else { continue };
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let started = std::time::Instant::now();
        let read = read_file(&bytes, &name);
        let ms = started.elapsed().as_millis();
        let entry = by_format.entry(ending(&name)).or_default();
        entry.0 += 1;
        match read {
            Ok(r) => {
                ok += 1;
                brushes += r.brushes.len();
                entry.1 += r.brushes.len();
                for b in &r.brushes {
                    assert!(b.spacing.is_finite() && b.max_size >= b.min_size, "{name}: {}", b.name);
                }
                if ms > 2000 {
                    eprintln!("slow: {name} {ms} ms");
                }
            }
            Err(e) => failed.push(format!("{name}: {e:?}")),
        }
    }
    eprintln!("{} files, {ok} read, {brushes} brushes; by ending (files, brushes): {by_format:?}", files.len());
    for f in &failed {
        eprintln!("not read: {f}");
    }
}
