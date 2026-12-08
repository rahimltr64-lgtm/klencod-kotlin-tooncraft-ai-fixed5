//! Strokes drawn from imported `.brush` files, against the same brushes drawn by our painting
//! app's engine (the reference for how the format's brushes look): the same straight line, pen
//! samples 2 px apart at 240 a second, constant pressure; their numbers measured once with both
//! engines side by side and kept here. Where the two engines can agree (spacing, size, pressure on
//! size, per-stamp opacity, a glaze's opacity, jitter's reach) the imported brush must come within
//! the bounds below.

use super::keyed::Value;
use super::tests::{brush_files, read_file};
use crate::brush::stroke::Colours;
use crate::brush::{Dab, Sample, StrokeBuilder, abr, textures};
use crate::colour::Rgba;
use crate::paint::{PaintMode, StrokePaint};
use crate::projfile::ZipWriter;
use crate::raster::Raster;

/// A case: its file's settings and switches, its own picture's side (none: a round tip) and the
/// pen's pressure.
struct Case {
    label: &'static str,
    fields: Vec<(&'static str, f64)>,
    flags: Vec<(&'static str, bool)>,
    shape: Option<u32>,
    pressure: f32,
}

/// What their engine laid in the line's steady middle (x 200..600): how many stamps, their mean
/// step and diameter (px; a round tip's disc), their opacity and how far the farthest strayed from
/// the line (in diameters).
#[derive(Clone, Copy, Debug)]
struct Measured {
    count: usize,
    step: f32,
    diameter: f32,
    alpha: f32,
    spread: f32,
}

/// The disc picture both engines were given (as the test helper draws it: 2 px in from the edge,
/// its edge 6 px soft).
fn disc(side: u32) -> Vec<u8> {
    super::tests::disc_png(side, side, 6.0)
}

fn case(
    label: &'static str,
    extra: &[(&'static str, f64)],
    flags: &[(&'static str, bool)],
    shape: Option<u32>,
    pressure: f32,
) -> Case {
    let mut fields = vec![("paintSize", 1.0), ("renderingRecursiveMixing", 1.0)];
    fields.retain(|(k, _)| !extra.iter().any(|(e, _)| e == k));
    fields.extend_from_slice(extra);
    Case { label, fields, flags: flags.to_vec(), shape, pressure }
}

fn cases() -> Vec<Case> {
    vec![
        case("round-spaced", &[("plotSpacing", 0.1), ("maxSize", 0.1)], &[], None, 1.0),
        case("round-dense", &[("plotSpacing", 0.02), ("maxSize", 0.1)], &[], None, 1.0),
        case("round-wide", &[("plotSpacing", 0.3), ("maxSize", 0.2)], &[], None, 1.0),
        case("picture", &[("plotSpacing", 0.05), ("maxSize", 0.25)], &[], Some(64), 1.0),
        case(
            "pressure-half",
            &[("plotSpacing", 0.1), ("maxSize", 0.15), ("dynamicsPressureSize", 1.0)],
            &[],
            None,
            0.5,
        ),
        case(
            "pressure-quarter",
            &[("plotSpacing", 0.1), ("maxSize", 0.15), ("dynamicsPressureSize", 1.0)],
            &[],
            None,
            0.25,
        ),
        case("flow", &[("plotSpacing", 0.1), ("maxSize", 0.1), ("dynamicsGlazedFlow", 0.6)], &[], None, 1.0),
        case(
            "glaze",
            &[("plotSpacing", 0.1), ("maxSize", 0.1), ("dynamicsGlazedFlow", 0.5), ("renderingRecursiveMixing", 0.0)],
            &[("renderingMaxTransfer", true)],
            None,
            1.0,
        ),
        case("jitter", &[("plotSpacing", 0.1), ("maxSize", 0.1), ("plotJitter", 0.5)], &[], None, 1.0),
    ]
}

const fn m(count: usize, step: f32, diameter: f32, alpha: f32, spread: f32) -> Measured {
    Measured { count, step, diameter, alpha, spread }
}

/// Their engine's numbers for each case (measured 2026-12-01, both engines side by side).
const THEIRS: [(&str, Measured); 9] = [
    ("round-spaced", m(88, 4.523, 20.882, 1.0, 0.0)),
    ("round-dense", m(271, 1.479, 20.882, 1.0, 0.0)),
    ("round-wide", m(17, 23.466, 41.764, 1.0, 0.0)),
    ("picture", m(70, 5.725, 64.0, 1.0, 0.0)),
    ("pressure-half", m(110, 3.636, 16.161, 1.0, 0.0)),
    ("pressure-quarter", m(181, 2.212, 8.581, 1.0, 0.0)),
    ("flow", m(88, 4.523, 20.882, 0.2789, 0.0)),
    ("glaze", m(88, 4.523, 20.882, 0.1768, 0.0)),
    ("jitter", m(89, 4.506, 20.882, 1.0, 0.454)),
];

fn file(c: &Case) -> Vec<u8> {
    let mut fields: Vec<(&str, Value)> = vec![("name", Value::String(c.label.to_owned()))];
    fields.extend(c.fields.iter().map(|(k, v)| (*k, Value::Real(*v))));
    fields.extend(c.flags.iter().map(|(k, v)| (*k, Value::Bool(*v))));
    if c.shape.is_some() {
        fields.push(("bundledShapePath", Value::String("$null".into())));
    }
    let mut zip = ZipWriter::new(0);
    let shape = c.shape.map(disc);
    brush_files(&mut zip, "", &fields, shape.as_deref(), None);
    zip.finish()
}

fn samples(pressure: f32) -> Vec<Sample> {
    (0..=300)
        .map(|i| Sample { time: Some(i as f64 / 240.0), ..Sample::new(100.0 + 2.0 * i as f32, 200.0, pressure) })
        .collect()
}

/// The imported brush's stroke along the line: its stamps, and the layer it paints (black).
fn ours(c: &Case) -> (Vec<Dab>, Raster, crate::brush::BrushSettings) {
    let read = read_file(&file(c), "case.brush").unwrap();
    for t in &read.textures {
        textures::import_picture(&format!("{}-{}", c.label, t.id), &t.name, t.kind, t.width, t.height, t.grey.clone());
    }
    let mut brush = read.brushes[0].clone();
    // the pictures under ids of this case's own (each test's reads number them alike)
    for t in &read.textures {
        if brush.shape == t.id {
            brush.shape = format!("{}-{}", c.label, t.id);
        }
    }
    let size = brush.size_px(brush.default_size);
    let colours = Colours { primary: Rgba::BLACK, secondary: Rgba::WHITE };
    let mut builder = StrokeBuilder::new(&brush, size, colours, 7);
    let layer = Raster::new(800, 400);
    let mut paint = StrokePaint::new(&layer, Rgba::BLACK, 1.0, &brush, PaintMode::Paint);
    let mut done = layer.clone();
    let mut dabs = Vec::new();
    for s in samples(c.pressure) {
        let laid = builder.add(s);
        let r = paint.add_dabs(&laid);
        paint.apply(&mut done, r);
        dabs.extend(laid);
    }
    let laid = builder.finish();
    let r = paint.add_dabs(&laid);
    paint.apply(&mut done, r);
    dabs.extend(laid);
    (dabs, done, brush)
}

fn measure(c: &Case, dabs: &[Dab]) -> Measured {
    let disc_share = if c.shape.is_none() { abr::ROUND_DISC as f32 } else { 1.0 };
    let mid: Vec<&Dab> = dabs.iter().filter(|d| !d.second && d.x >= 200.0 && d.x <= 600.0).collect();
    let mut xs: Vec<f32> = mid.iter().map(|d| d.x).collect();
    xs.sort_by(f32::total_cmp);
    let n = mid.len().max(1) as f32;
    let diameter = |d: &Dab| d.radius * 2.0 * disc_share;
    Measured {
        count: mid.len(),
        step: match (xs.first(), xs.last()) {
            (Some(a), Some(b)) if xs.len() > 1 => (b - a) / (xs.len() - 1) as f32,
            _ => 0.0,
        },
        diameter: mid.iter().map(|d| diameter(d)).sum::<f32>() / n,
        alpha: mid.iter().map(|d| d.flow.min(d.opacity)).sum::<f32>() / n,
        spread: mid.iter().map(|d| (d.y - 200.0).abs() / diameter(d).max(1e-3)).fold(0.0, f32::max),
    }
}

#[test]
fn imported_strokes_come_close_to_the_reference_engines() {
    let mut report = Vec::new();
    for c in cases() {
        let Some((_, theirs)) = THEIRS.iter().find(|(l, _)| *l == c.label) else { continue };
        let (dabs, layer, brush) = ours(&c);
        let m = measure(&c, &dabs);
        report.push(format!("{}: ours {m:?}, theirs {theirs:?}", c.label));
        let near = |a: f32, b: f32, share: f32| (a - b).abs() <= share * b.abs().max(1e-3);
        // the stamps as big, and as far apart (our sizes are whole pixels: within 3 %); pressed
        // lighter, theirs keep a half pixel more apart that ours scale down with the size (the
        // spacing is matched at the size the brush starts at)
        let apart = if c.label.starts_with("pressure") { 0.15 } else { 0.03 };
        assert!(near(m.step, theirs.step, apart), "{}: step {} vs {}", c.label, m.step, theirs.step);
        let (ours_n, theirs_n) = (m.count as f32, theirs.count as f32);
        assert!(near(ours_n, theirs_n, apart + 0.02), "{}: {ours_n} stamps vs {theirs_n}", c.label);
        assert!(near(m.diameter, theirs.diameter, 0.03), "{}: diameter {} vs {}", c.label, m.diameter, theirs.diameter);
        match c.label {
            // the glaze: whole stamps held, laid at the same again: the line's middle as opaque as
            // their strongest stamp
            "glaze" => {
                let a = f32::from(layer.pixel(400, 200)[3]) / 255.0;
                report.push(format!("glaze: the line's middle {a:.4}, their stamp {:.4}", theirs.alpha));
                assert!((a - theirs.alpha).abs() < 0.02, "glaze {a} vs {}", theirs.alpha);
            }
            // jitter: as far from the line
            "jitter" => assert!(near(m.spread, theirs.spread, 0.15), "jitter {} vs {}", m.spread, theirs.spread),
            // each stamp laying as much
            _ => assert!((m.alpha - theirs.alpha).abs() < 0.01, "{}: alpha {} vs {}", c.label, m.alpha, theirs.alpha),
        }
        report.push(format!(
            "  ours: spacing {:.4}, scatter {:.4}, size {}",
            brush.spacing,
            brush.scatter,
            brush.size_px(brush.default_size)
        ));
    }
    eprintln!("{}", report.join("\n"));
    assert_eq!(report.len(), 2 * THEIRS.len() + 1, "every case compared");
}
