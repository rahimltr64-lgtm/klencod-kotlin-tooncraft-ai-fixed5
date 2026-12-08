//! A brush and a brush collection as JSON documents, read leniently (whole numbers where
//! fractions go and the other way round, missing keys keep their defaults, keys we don't know are
//! kept and written back) and written with every setting.

use serde_json::{Map, Value, json};

use super::{BlendMode, BrushMode, BrushSettings, GrainMode, LineCap, LineJoin, Setting, Switch};
use crate::projfile::json::{bool_at, f64_at, get, i64_at, str_at};

/// The version written.
pub const VERSION: i64 = 3;

/// Each number's key, in the order written.
const NUMBERS: [(&str, Setting); 57] = [
    ("tiltControlThresholdInRadians", Setting::TiltThreshold),
    ("spacing", Setting::Spacing),
    ("smoothing", Setting::Smoothing),
    ("fallOff", Setting::FallOff),
    ("grainMovement", Setting::GrainMovement),
    ("grainScale", Setting::GrainScale),
    ("grainBrightness", Setting::GrainBrightness),
    ("grainContrast", Setting::GrainContrast),
    ("grainDepth", Setting::GrainDepth),
    ("grainDepthJitter", Setting::GrainDepthJitter),
    ("grainDepthPressureControl", Setting::GrainDepthPressure),
    ("grainDepthTiltControl", Setting::GrainDepthTilt),
    ("grainDepthSpeedControl", Setting::GrainDepthSpeed),
    ("scatter", Setting::Scatter),
    ("scatterPressureControl", Setting::ScatterPressure),
    ("stampCount", Setting::StampCount),
    ("stampCountJitter", Setting::StampCountJitter),
    ("stampCountPressureControl", Setting::StampCountPressure),
    ("sizeJitter", Setting::SizeJitter),
    ("sizePressureControl", Setting::SizePressure),
    ("sizeTiltControl", Setting::SizeTilt),
    ("sizeSpeedControl", Setting::SizeSpeed),
    ("sizeRollControl", Setting::SizeRoll),
    ("minSize", Setting::MinSize),
    ("maxSize", Setting::MaxSize),
    ("defaultSize", Setting::DefaultSize),
    ("relativeDualBrushSize", Setting::RelativeDualSize),
    ("flow", Setting::Flow),
    ("opacityJitter", Setting::FlowJitter),
    ("flowPressureControl", Setting::FlowPressure),
    ("flowRollControl", Setting::FlowRoll),
    ("opacityPressureControl", Setting::OpacityPressure),
    ("opacityTiltControl", Setting::FlowTilt),
    ("opacitySpeedControl", Setting::FlowSpeed),
    ("flowGradationTiltControl", Setting::GradationTilt),
    ("bleedTiltControl", Setting::BleedTilt),
    ("minRelativeOpacity", Setting::MinOpacity),
    ("maxRelativeOpacity", Setting::MaxOpacity),
    ("rotationJitter", Setting::RotationJitter),
    ("baseRotation", Setting::BaseRotation),
    ("rotationBehaviour", Setting::RotationBehaviour),
    ("rotationRollControl", Setting::RotationRoll),
    ("wetness", Setting::Wetness),
    ("wetnessPressureControl", Setting::WetnessPressure),
    ("wetnessJitter", Setting::WetnessJitter),
    ("load", Setting::Load),
    ("attack", Setting::Attack),
    ("attackPressureControl", Setting::AttackPressure),
    ("attackTiltControl", Setting::AttackTilt),
    ("attackRollControl", Setting::AttackRoll),
    ("attackJitter", Setting::AttackJitter),
    ("primarySecondaryJitter", Setting::ColourJitter),
    ("primarySecondaryPressureControl", Setting::ColourPressure),
    ("hueJitter", Setting::HueJitter),
    ("saturationJitter", Setting::SaturationJitter),
    ("brightnessJitter", Setting::BrightnessJitter),
    ("vectorSmoothing", Setting::VectorSmoothing),
];

/// Each on/off's key (the smoothing ones go in their own object).
const SWITCHES: [(&str, Switch); 17] = [
    ("rollRelativeToStartOfStroke", Switch::RollFromStart),
    ("antiAliasing", Switch::AntiAliasing),
    ("pixelPerfect", Switch::PixelPerfect),
    ("linearBlend", Switch::GammaCorrect),
    ("drawBehind", Switch::DrawBehind),
    ("autoFill", Switch::AutoFill),
    ("shapeInverted", Switch::ShapeInverted),
    ("shapeFlipX", Switch::ShapeFlipX),
    ("shapeFlipY", Switch::ShapeFlipY),
    ("grainInverted", Switch::GrainInverted),
    ("scatterAllDirections", Switch::ScatterAllDirections),
    ("sizeCompression", Switch::SizeCompression),
    ("sizeTiltControlHorizStretch", Switch::SizeTiltStretch),
    ("sizeTiltControlShift", Switch::SizeTiltShift),
    ("randomBaseRotation", Switch::RandomBaseRotation),
    ("cleanAfterStroke", Switch::CleanAfterStroke),
    ("loadAfterStroke", Switch::LoadAfterStroke),
];

/// The smoothing switches under `smoothingOptions`: their keys, the longer names our earlier files
/// gave them, and their defaults (each written only while it isn't its default).
const SMOOTHING: [(&str, &str, Switch, bool); 3] = [
    ("g", "showGap", Switch::ShowGap, false),
    ("c", "catchUpWhenStrokeEnds", Switch::CatchUp, true),
    ("s", "adjustWithSpeed", Switch::AdjustWithSpeed, true),
];

/// Every key we read into a setting (the rest are kept as they were).
fn known(key: &str) -> bool {
    matches!(
        key,
        "v" | "id"
            | "name"
            | "lMD"
            | "brushMode"
            | "blendMode"
            | "grainBlendMode"
            | "grainRenderingMode"
            | "shapeTexture"
            | "grainTexture"
            | "vectorLineCap"
            | "vectorLineJoin"
            | "smoothingOptions"
            | "dualBrushSettings"
    ) || NUMBERS.iter().any(|(k, _)| *k == key)
        || SWITCHES.iter().any(|(k, _)| *k == key)
}

/// A brush from its JSON document (None if it isn't one: not an object).
pub fn read(v: &Value) -> Option<BrushSettings> {
    let obj = v.as_object()?;
    let mut b = BrushSettings::new_brush();
    b.id = str_at(v, "id").unwrap_or_default().to_owned();
    b.name = str_at(v, "name").unwrap_or("Unnamed").to_owned();
    b.modified = str_at(v, "lMD").map(str::to_owned);
    b.mode = i64_at(v, "brushMode").map_or(BrushMode::Pixel, BrushMode::from_raw);
    b.blend_mode = i64_at(v, "blendMode").map_or(BlendMode::Normal, BlendMode::from_raw);
    b.grain_blend_mode = i64_at(v, "grainBlendMode").map_or(BlendMode::Multiply, BlendMode::from_raw);
    b.grain_mode = if i64_at(v, "grainRenderingMode") == Some(1) { GrainMode::PerStroke } else { GrainMode::PerStamp };
    if let Some(s) = str_at(v, "shapeTexture") {
        s.clone_into(&mut b.shape);
    }
    if let Some(s) = str_at(v, "grainTexture") {
        s.clone_into(&mut b.grain);
    }
    b.line_cap = match i64_at(v, "vectorLineCap") {
        Some(0) => LineCap::Butt,
        Some(2) => LineCap::Square,
        _ => LineCap::Round,
    };
    b.line_join = match i64_at(v, "vectorLineJoin") {
        Some(0) => LineJoin::Miter,
        Some(2) => LineJoin::Bevel,
        _ => LineJoin::Round,
    };
    for (key, s) in NUMBERS {
        if let Some(x) = f64_at(v, key) {
            s.set(&mut b, x as f32);
        }
    }
    for (key, s) in SWITCHES {
        if let Some(on) = bool_at(v, key) {
            s.set(&mut b, on);
        }
    }
    if let Some(opts) = get(v, "smoothingOptions") {
        for (key, older, s, _) in SMOOTHING {
            if let Some(on) = bool_at(opts, key).or_else(|| bool_at(opts, older)) {
                s.set(&mut b, on);
            }
        }
        if let Some(on) = bool_at(opts, "catchUpOnFinalize") {
            b.catch_up = on;
        }
    }
    if let Some(d) = get(v, "dualBrushSettings").filter(|d| d.is_object()) {
        b.dual_blend_mode = i64_at(d, "blendMode").map_or(BlendMode::Multiply, BlendMode::from_raw);
        b.dual = read(d).map(|mut d| {
            // its blend mode is how it combines with the first brush, kept above
            d.blend_mode = BlendMode::Normal;
            d.dual = None;
            // its size against the first is the first brush's to keep (below)
            d.relative_dual_size = 1.0;
            Box::new(d)
        });
        // the second brush's size against the first is kept with the second brush (we keep it
        // with the first)
        if let Some(r) = f64_at(d, "relativeDualBrushSize") {
            Setting::RelativeDualSize.set(&mut b, r as f32);
        }
    }
    b.extra = obj.iter().filter(|(k, _)| !known(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
    Some(b.clamped())
}

/// A whole number written without a fraction, the rest as they are.
fn number(x: f32) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e9 { json!(x as i64) } else { json!(f64::from(x)) }
}

/// A brush's JSON document. The size of its second brush against it goes with the second brush,
/// as the app keeps it.
pub fn write(b: &BrushSettings) -> Value {
    write_with(b, b.blend_mode, None)
}

/// `b`'s document laid with `blend_mode`; `relative`: the size against the first brush, written
/// for a second brush (a first brush has none of its own).
fn write_with(b: &BrushSettings, blend_mode: BlendMode, relative: Option<f32>) -> Value {
    let mut m = Map::new();
    m.insert("v".into(), json!(VERSION));
    m.insert("id".into(), json!(b.id));
    m.insert("name".into(), json!(b.name));
    if let Some(d) = &b.modified {
        m.insert("lMD".into(), json!(d));
    }
    m.insert("brushMode".into(), json!(b.mode.raw()));
    m.insert("blendMode".into(), json!(blend_mode.raw()));
    m.insert("grainBlendMode".into(), json!(b.grain_blend_mode.raw()));
    m.insert("grainRenderingMode".into(), json!(i64::from(b.grain_mode == GrainMode::PerStroke)));
    m.insert("shapeTexture".into(), json!(b.shape));
    m.insert("grainTexture".into(), json!(b.grain));
    let cap = match b.line_cap {
        LineCap::Butt => 0,
        LineCap::Round => 1,
        LineCap::Square => 2,
    };
    let join = match b.line_join {
        LineJoin::Miter => 0,
        LineJoin::Round => 1,
        LineJoin::Bevel => 2,
    };
    m.insert("vectorLineCap".into(), json!(cap));
    m.insert("vectorLineJoin".into(), json!(join));
    for (key, s) in NUMBERS {
        let v = match (s, relative) {
            (Setting::RelativeDualSize, None) => continue,
            (Setting::RelativeDualSize, Some(r)) => r,
            _ => s.get(b),
        };
        m.insert(key.into(), number(v));
    }
    for (key, s) in SWITCHES {
        m.insert(key.into(), json!(s.get(b)));
    }
    let opts: Map<String, Value> = SMOOTHING
        .iter()
        .filter(|(_, _, s, default)| s.get(b) != *default)
        .map(|(k, _, s, _)| ((*k).to_owned(), json!(s.get(b))))
        .collect();
    m.insert("smoothingOptions".into(), Value::Object(opts));
    if let Some(d) = &b.dual {
        m.insert("dualBrushSettings".into(), write_with(d, b.dual_blend_mode, Some(b.relative_dual_size)));
    }
    for (k, v) in &b.extra {
        m.entry(k.clone()).or_insert_with(|| v.clone());
    }
    Value::Object(m)
}

/// A collection: its id, name and its brushes' ids in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectionFile {
    pub id: String,
    pub name: String,
    pub brushes: Vec<String>,
}

pub fn read_collection(v: &Value) -> Option<CollectionFile> {
    v.as_object()?;
    Some(CollectionFile {
        id: str_at(v, "id").unwrap_or_default().to_owned(),
        name: str_at(v, "name").unwrap_or_default().to_owned(),
        brushes: crate::projfile::json::array_at(v, "brushes")
            .iter()
            .filter_map(|b| b.as_str().map(str::to_owned))
            .collect(),
    })
}

pub fn write_collection(c: &CollectionFile) -> Value {
    json!({"v": 1, "id": c.id, "name": c.name, "brushes": c.brushes})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_brush_reads_back_as_written() {
        let mut b = BrushSettings::new_brush();
        b.id = "tooncraft.brush.test".into();
        b.name = "Test".into();
        b.spacing = 0.25;
        b.size_pressure = -0.5;
        b.grain_mode = GrainMode::PerStroke;
        b.blend_mode = BlendMode::Screen;
        b.show_gap = true;
        b.stamp_count = 4.0;
        let mut kept = None;
        b.set_dual(true, &mut kept);
        b.dual_blend_mode = BlendMode::Subtract;
        let v = write(&b);
        assert_eq!(v["spacing"], json!(0.25));
        assert_eq!(v["stampCount"], json!(4));
        assert_eq!(v["dualBrushSettings"]["blendMode"], json!(21));
        assert_eq!(v["smoothingOptions"], json!({"g": true}));
        assert_eq!(read(&v), Some(b));
    }

    #[test]
    fn a_brush_is_read_leniently_and_keeps_keys_it_does_not_know() {
        let v = json!({
            "v": 2, "id": "x", "name": "Pen", "spacing": 0, "flow": 0.46, "maxSize": 51.0,
            "sizePressureControl": 0.61, "grainBlendMode": 28, "brushMode": 2, "somethingNew": [1, 2],
            "scatter": "lots", "smoothingOptions": {"catchUpWhenStrokeEnds": false}
        });
        let b = read(&v).unwrap();
        assert_eq!((b.spacing, b.max_size, b.mode), (0.0, 51.0, BrushMode::VectorStroke));
        assert!((b.flow - 0.46).abs() < 1e-6 && (b.size_pressure - 0.61).abs() < 1e-6);
        assert_eq!(b.grain_blend_mode, BlendMode::LinearHeight);
        assert_eq!(b.scatter, 0.0);
        assert!(!b.catch_up);
        assert_eq!(write(&b)["somethingNew"], json!([1, 2]));
        assert!(read(&json!([1])).is_none());
    }

    #[test]
    fn the_smoothing_switches_go_by_their_short_keys_each_only_off_its_default() {
        // as the app keeps a brush with the switches as they start: nothing in the options
        let b = BrushSettings::new_brush();
        assert_eq!(write(&b)["smoothingOptions"], json!({}));
        // Show Gap on, Catch Up and Adjust With Speed off: each written
        let v = json!({"v": 3, "id": "x", "name": "Pen", "smoothingOptions": {"g": true, "c": false, "s": false}});
        let b = read(&v).unwrap();
        assert!(b.show_gap && !b.catch_up && !b.adjust_with_speed);
        assert_eq!(write(&b)["smoothingOptions"], json!({"g": true, "c": false, "s": false}));
        // one kept on: left out
        let b = read(&json!({"v": 3, "id": "x", "name": "Pen", "smoothingOptions": {"c": false}})).unwrap();
        assert!(!b.show_gap && !b.catch_up && b.adjust_with_speed);
        assert_eq!(write(&b)["smoothingOptions"], json!({"c": false}));
    }

    #[test]
    fn the_second_brushs_relative_size_is_kept_with_the_second_brush() {
        // as the app writes a dual brush: the relative size only inside `dualBrushSettings`
        let v = json!({"v": 3, "id": "x", "name": "Dual", "spacing": 0.25,
            "dualBrushSettings": {"spacing": 0.4, "blendMode": 2, "relativeDualBrushSize": 0.5}});
        let b = read(&v).unwrap();
        assert!((b.relative_dual_size - 0.5).abs() < 1e-6);
        assert_eq!(b.dual_blend_mode, BlendMode::Darken);
        let w = write(&b);
        assert!(w.get("relativeDualBrushSize").is_none());
        assert_eq!(w["dualBrushSettings"]["relativeDualBrushSize"], json!(0.5));
        assert_eq!(read(&w), Some(b));
        // a brush without a second one writes none
        assert!(write(&BrushSettings::new_brush()).get("relativeDualBrushSize").is_none());
    }

    #[test]
    fn a_collection_reads_back() {
        let c = CollectionFile { id: "c".into(), name: "Inking".into(), brushes: vec!["a".into(), "b".into()] };
        assert_eq!(read_collection(&write_collection(&c)), Some(c));
    }
}
