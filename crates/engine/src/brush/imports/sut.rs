//! `.sut` sub tool materials: a SQLite database whose `Node` table names the brushes, each
//! pointing (`NodeVariantID`) at its settings in `Variant`, and whose `MaterialFile` table holds the
//! tip and texture materials the settings name by key. A material is a tar of a thumbnail (a PNG of
//! the picture, no more than 300 pixels a side), the picture itself in a container of its own and
//! the material's settings. The picture's own container is never opened: the tips and textures are
//! taken from the thumbnails, nothing in the file decrypted.
//!
//! Mapped onto ours: the thumbnail's ink as the shape (none: our round at the hardness, flattened by
//! the thickness), the spacing, angle (from the stroke's way where it turns with it) and random
//! turn, the size in pixels as the size it starts at, the opacity as our greatest opacity, the
//! flow, pressure on size, opacity and flow (each curve as our nearest straight control), chance on
//! size and opacity as their jitter, the texture as the grain fixed to the canvas over the stroke
//! (its density as the depth, its scale against its own width, reversed as inverted, its mode as
//! our nearest) and a spray as our scatter with as many stamps as its density. Tapers, ribbons,
//! thickness by pressure and the rest are left out.

use super::{Curve, Decode, Pictures, squashed};
use crate::brush::textures::TextureKind;
use crate::brush::{BlendMode, BrushSettings, GrainMode, Setting, abr};
use crate::projfile::sqlite::{self, Table, Value};

/// The most brushes read from one file, PNGs looked at in a material, pictures a tip may be, and
/// bytes of them all the brushes may have together.
const MOST_BRUSHES: usize = 256;
const MOST_PNGS: usize = 32;
const MOST_TIPS: usize = 4;
const MOST_TIP_BYTES: usize = 256 << 20;
/// The most files looked at in a material's tar.
const MOST_TAR_FILES: usize = 64;
const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
/// What turns the tip, as bits of the number a sub tool keeps: the stroke's way, and chance.
const TURNS_WITH_STROKE: i64 = 64;
const TURNS_AT_RANDOM: i64 = 128;
/// What drives a setting, as bits of an effect source list: pressure, tilt, speed, chance.
const BY_PRESSURE: u32 = 0x10;
const BY_CHANCE: u32 = 0x80;
const MOST_CURVE_POINTS: u32 = 64;
/// Pixels to a millimetre, for lengths kept in millimetres (unit 2): 350 pixels an inch.
const PIXELS_PER_MM: f64 = 350.0 / 25.4;

/// What drives one setting: the share left at its least for pressure (with its curve) and chance.
#[derive(Clone, Debug, Default, PartialEq)]
struct Dynamics {
    pressure: Option<(f32, Vec<(f32, f32)>)>,
    random: Option<f32>,
}

impl Dynamics {
    /// Our pressure control's weight: the setting from what pressure leaves at none up to all of
    /// it, along its curve.
    fn pressure_weight(&self) -> f32 {
        self.pressure.as_ref().map_or(0.0, |(least, points)| {
            let c = Curve::new(points);
            Curve::weight_for(|p| least + (1.0 - least) * c.at(p))
        })
    }

    /// Our jitter: the share chance takes away at most.
    fn jitter(&self) -> f32 {
        self.random.map_or(0.0, |least| 1.0 - least.clamp(0.0, 1.0))
    }
}

/// The brushes in a sub tool file, in its order (none if it isn't one).
pub fn read_brushes(bytes: &[u8], decode: Decode<'_>, pictures: &mut Pictures<'_>) -> Vec<BrushSettings> {
    let Some(db) = sqlite::open(bytes) else { return Vec::new() };
    let Some(nodes) = db.table("Node") else { return Vec::new() };
    let variants = db.table("Variant");
    let materials = db.table("MaterialFile");
    let named = |row: &Vec<Value>| {
        nodes.get(row, "NodeName").and_then(Value::as_text).map(str::trim).filter(|n| !n.is_empty()).map(str::to_owned)
    };
    let mut out = Vec::new();
    let mut left = MOST_TIP_BYTES;
    for row in &nodes.rows {
        let Some(name) = named(row) else { continue };
        let id = nodes.get(row, "NodeVariantID").and_then(Value::as_int);
        // a brush's settings give it a size: a fill's, or another tool's, don't
        let variant = variants.as_ref().and_then(|v| {
            id.and_then(|id| v.rows.iter().find(|r| v.get(r, "VariantID").and_then(Value::as_int) == Some(id)))
                .filter(|r| v.get(r, "BrushSize").and_then(Value::as_real).is_some())
                .map(|r| (v, r))
        });
        if let Some(variant) = variant {
            out.push(brush(&name, variant, materials.as_ref(), &mut left, decode, pictures));
        }
        if out.len() >= MOST_BRUSHES {
            break;
        }
    }
    out
}

/// A brush from its settings.
fn brush(
    name: &str,
    (table, row): (&Table, &Vec<Value>),
    materials: Option<&Table>,
    left: &mut usize,
    decode: Decode<'_>,
    pictures: &mut Pictures<'_>,
) -> BrushSettings {
    let number = |key: &str| table.get(row, key).and_then(Value::as_real).filter(|v| v.is_finite());
    let blob = |key: &str| table.get(row, key).and_then(Value::as_bytes);
    let percent = |key: &str| number(key).filter(|v| (0.0..=100.0).contains(v)).map(|v| (v / 100.0) as f32);
    let mut thumbnails = |column: &str, guess: bool| -> (Vec<Vec<u8>>, Option<u32>) {
        let Some(key) = blob(column).and_then(pattern_key) else { return (Vec::new(), None) };
        let (mut pngs, width) = materials.map(|m| material_pngs(m, &key, guess)).unwrap_or_default();
        pngs.retain(|png| left.checked_sub(png.len()).map(|l| *left = l).is_some());
        (pngs, width)
    };
    let patterned = number("BrushUsePatternImage").is_none_or(|v| v != 0.0);
    let (tips, _) = if patterned { thumbnails("BrushPatternImageArray", true) } else { (Vec::new(), None) };
    let (texture, texture_width) = thumbnails("TextureImage", false);
    let length = |key: &str| {
        // pixels (unit 0) or millimetres (2)
        let unit = number(&format!("{key}Unit")).unwrap_or(0.0).round() as i64;
        let per = match unit {
            0 => 1.0,
            2 => PIXELS_PER_MM,
            _ => 0.0,
        };
        number(key).map(|v| v * per).filter(|v| *v > 0.0).map(|v| v as f32)
    };
    let mut b = abr::import_base();
    b.name = name.chars().take(256).collect();
    let hardness = percent("BrushHardness").unwrap_or(1.0);
    let roundness = number("BrushThickness").filter(|v| (1.0..=100.0).contains(v)).map_or(1.0, |v| (v / 100.0) as f32);
    let flattened_down = number("BrushVerticalThicknes").is_some_and(|v| v != 0.0);
    // the first thumbnail that lays any ink
    let shape = tips.iter().find_map(|png| ink(png, decode)).and_then(|(w, h, grey)| {
        let (w, h, grey) = squashed(w, h, &grey, roundness);
        pictures.add(TextureKind::Shape, "", w, h, grey)
    });
    let picture = shape.is_some();
    b.shape = match shape {
        Some((id, _)) => id,
        None => pictures.round(hardness, roundness),
    };
    let fixed = number("BrushAutoIntervalType").is_none_or(|v| v == 0.0);
    if let Some(s) = number("BrushInterval").filter(|v| fixed && *v > 0.0) {
        Setting::Spacing.set(&mut b, (s / 100.0) as f32);
    }
    let turns = number("BrushRotationEffector").map_or(0, |v| v as i64);
    let follows = turns & TURNS_WITH_STROKE != 0;
    if follows {
        Setting::RotationBehaviour.set(&mut b, 1.0);
    }
    if turns & TURNS_AT_RANDOM != 0 {
        Setting::RotationJitter.set(&mut b, percent("BrushRotationRandomScale").unwrap_or(1.0));
    }
    // its angle from the stroke's way where it turns with it (its 0 pointing the tip's top along
    // it: a quarter turn back of ours); a round flattened side to side is ours a quarter turned
    let angle = number("BrushRotation").map_or(0.0, |v| v.to_radians() as f32);
    let side_to_side = !picture && !flattened_down && roundness < 1.0;
    let turn = if side_to_side { std::f32::consts::FRAC_PI_2 } else { 0.0 }
        - if follows { std::f32::consts::FRAC_PI_2 } else { 0.0 };
    Setting::BaseRotation.set(&mut b, (angle + turn).rem_euclid(std::f32::consts::TAU));
    if let Some(px) = length("BrushSize") {
        super::gbr::start_at(&mut b, px);
    }
    if let Some(o) = percent("Opacity") {
        Setting::MaxOpacity.set(&mut b, o.max(0.01));
    }
    if let Some(f) = percent("BrushFlow") {
        Setting::Flow.set(&mut b, f);
    }
    let pen = |key: &str| blob(key).and_then(dynamics);
    if let Some(d) = pen("BrushSizeEffector") {
        Setting::SizePressure.set(&mut b, d.pressure_weight());
        Setting::SizeJitter.set(&mut b, d.jitter());
    }
    let mut chance = 0.0f32;
    if let Some(d) = pen("BrushOpacityEffector") {
        Setting::OpacityPressure.set(&mut b, d.pressure_weight());
        chance = chance.max(d.jitter());
    }
    if let Some(d) = pen("BrushFlowEffector") {
        Setting::FlowPressure.set(&mut b, d.pressure_weight());
        chance = chance.max(d.jitter());
    }
    Setting::FlowJitter.set(&mut b, chance);
    // a spray: its particles scattered about an area the brush's size across, as many to a place
    if number("BrushUseSpray").is_some_and(|v| v != 0.0)
        && let (Some(particle), Some(area)) = (length("BrushSpraySize"), length("BrushSize"))
    {
        let density = number("BrushSprayDensity").map_or(1.0, |v| v.clamp(1.0, 100.0)) as f32;
        Setting::StampCount.set(&mut b, density.min(10.0));
        Setting::Scatter.set(&mut b, (area / particle.max(1.0)).max(0.0));
        b.scatter_all_directions = true;
        super::gbr::start_at(&mut b, particle);
    }
    // the texture: paper fixed to the canvas
    if let Some((w, h, grey)) = texture.iter().find_map(|png| ink(png, decode))
        && let Some((id, kept)) = pictures.add(TextureKind::Grain, "", w, h, grey)
    {
        b.grain = id;
        b.grain_mode = GrainMode::PerStroke;
        b.grain_inverted = number("TextureReverseDensity").is_some_and(|v| v != 0.0);
        let emphasized = number("TextureStressDensity").is_some_and(|v| v != 0.0);
        let density = percent("TextureDensity").unwrap_or(1.0) * if emphasized { 2.0 } else { 1.0 };
        Setting::GrainDepth.set(&mut b, density.min(1.0));
        // its thumbnail may be smaller than the picture
        let own = texture_width.filter(|w| *w > 0).map_or(w as f32, |own| own as f32);
        let scale = number("TextureScale2").filter(|v| *v > 0.0).map_or(1.0, |v| (v / 100.0) as f32);
        Setting::GrainScale.set(&mut b, own * scale / kept.max(1) as f32);
        b.grain_blend_mode = match number("TextureCompositeMode").map_or(0, |v| v as i64) {
            2 => BlendMode::Subtract,
            3 => BlendMode::Darken,
            5 => BlendMode::Overlay,
            7 => BlendMode::ColorDodge,
            8 => BlendMode::HardMix,
            9 => BlendMode::Height,
            _ => BlendMode::Multiply,
        };
        let share =
            |key: &str| number(key).filter(|v| (-100.0..=100.0).contains(v)).map_or(0.0, |v| (v / 100.0) as f32);
        let lighter = if b.grain_inverted { 1.0 } else { -1.0 };
        Setting::GrainBrightness.set(&mut b, lighter * share("TextureBrightness"));
        Setting::GrainContrast.set(&mut b, share("TextureContrast"));
    }
    b
}

/// What drives a setting, from its effect source list: a header (its length, 40 to 48 bytes; what
/// drives it at 8; the least each source leaves, in percent, at 12 to 24; the lengths of pressure's
/// and tilt's curves at 32 and 36), then those curves.
fn dynamics(blob: &[u8]) -> Option<Dynamics> {
    let word = |at: usize| blob.get(at..at.checked_add(4)?).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
    let head = word(0)? as usize;
    if !(40..=48).contains(&head) || !head.is_multiple_of(4) || head > blob.len() {
        return None;
    }
    let on = word(8)?;
    let least = |k: usize| word(12 + 4 * k).map_or(0.0, |v| (v as i32).clamp(0, 100) as f32 / 100.0);
    let pressure_bytes = word(32)? as usize;
    let points = (pressure_bytes > 0).then(|| curve(blob, head, pressure_bytes)).flatten();
    Some(Dynamics {
        pressure: (on & BY_PRESSURE != 0).then(|| (least(0), points.unwrap_or_else(|| vec![(0.0, 0.0), (1.0, 1.0)]))),
        random: (on & BY_CHANCE != 0).then(|| least(3)),
    })
}

/// The curve `bytes` long at `at`: its kind (12), how many points and how far apart (16), then the
/// points as big-endian doubles; held to 0..1.
fn curve(blob: &[u8], at: usize, bytes: usize) -> Option<Vec<(f32, f32)>> {
    let word = |at: usize| blob.get(at..at.checked_add(4)?).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
    let (kind, count, stride) = (word(at)?, word(at.checked_add(4)?)?, word(at.checked_add(8)?)?);
    if kind != 12 || stride != 16 || !(2..=MOST_CURVE_POINTS).contains(&count) || bytes != 12 + 16 * count as usize {
        return None;
    }
    let double = |at: usize| blob.get(at..at.checked_add(8)?).and_then(|b| b.try_into().ok()).map(f64::from_be_bytes);
    let mut points = Vec::new();
    for k in 0..count as usize {
        let p = at.checked_add(12 + 16 * k)?;
        let (x, y) = (double(p)?, double(p.checked_add(8)?)?);
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        points.push((x.clamp(0.0, 1.0) as f32, y.clamp(0.0, 1.0) as f32));
    }
    (points.len() >= 2).then_some(points)
}

/// The key a pattern list names its first picture by: a UTF-16 string with `:data:` in it.
fn pattern_key(blob: &[u8]) -> Option<String> {
    let mut current = String::new();
    let mut found = Vec::new();
    for pair in blob.as_chunks::<2>().0 {
        match char::from_u32(u32::from(u16::from_le_bytes(*pair))).filter(|c| c.is_ascii_graphic()) {
            Some(c) => current.push(c),
            None => found.push(std::mem::take(&mut current)),
        }
    }
    found.push(current);
    found.into_iter().find(|s| s.contains(":data:") && s.len() >= 8)
}

/// The thumbnails of the material `key` names (a row with it in a text column), else (a tip's,
/// `guess`) of one holding a brush pattern, else of any; with the picture's own width where the
/// material says.
fn material_pngs(table: &Table, key: &str, guess: bool) -> (Vec<Vec<u8>>, Option<u32>) {
    let named: Vec<&Vec<Value>> =
        table.rows.iter().filter(|r| r.iter().any(|v| v.as_text().is_some_and(|t| t.contains(key)))).collect();
    let rows = if !named.is_empty() || !guess {
        named
    } else {
        let patterns: Vec<&Vec<Value>> = table
            .rows
            .iter()
            .filter(|r| r.iter().any(|v| matches!(v, Value::Blob(b) if find(b, 0, b"BrushPattern").is_some())))
            .collect();
        if patterns.is_empty() { table.rows.iter().collect() } else { patterns }
    };
    let blobs: Vec<&[u8]> = rows
        .into_iter()
        .flat_map(|r| r.iter().filter_map(|v| if let Value::Blob(b) = v { Some(b.as_slice()) } else { None }))
        .collect();
    let (mut thumbnails, mut width) = (Vec::new(), None);
    for files in blobs.iter().filter_map(|b| tar_files(b)) {
        for (name, file) in files {
            if name.ends_with(b".png") && file.starts_with(&PNG) {
                thumbnails.push(file.to_vec());
            } else if name.ends_with(b".layer") {
                // the layer's own size, read from the plain header before its picture (never the
                // picture itself)
                width = width.or_else(|| png_width(file));
            }
        }
    }
    if !thumbnails.is_empty() {
        thumbnails.truncate(MOST_TIPS);
        return (thumbnails, width);
    }
    // no tar: the PNGs in the material as they are, largest first
    let mut found: Vec<(u64, &[u8])> = blobs.into_iter().flat_map(pngs).take(MOST_PNGS).collect();
    found.sort_by_key(|(area, _)| std::cmp::Reverse(*area));
    (found.into_iter().take(MOST_TIPS).map(|(_, png)| png.to_vec()).collect(), width)
}

/// The files in a tar (name, bytes), as far as they read; none if `bytes` isn't one.
fn tar_files(bytes: &[u8]) -> Option<Vec<(&[u8], &[u8])>> {
    if bytes.get(257..262)? != b"ustar" {
        return None;
    }
    let mut out = Vec::new();
    let mut at = 0usize;
    while out.len() < MOST_TAR_FILES {
        let Some(header) = at.checked_add(512).and_then(|end| bytes.get(at..end)) else { break };
        let name = header.get(..100).unwrap_or_default();
        let name = name.split(|&b| b == 0).next().unwrap_or_default();
        let size = header
            .get(124..136)
            .unwrap_or_default()
            .iter()
            .skip_while(|&&b| b == b' ')
            .take_while(|b| (b'0'..=b'7').contains(*b))
            .try_fold(0usize, |n, &d| n.checked_mul(8)?.checked_add(usize::from(d - b'0')));
        let (Some(size), false) = (size, name.is_empty()) else { break };
        let start = at + 512;
        let Some(file) = start.checked_add(size).and_then(|end| bytes.get(start..end)) else { break };
        out.push((name, file));
        let Some(next) = size.div_ceil(512).checked_mul(512).and_then(|s| start.checked_add(s)) else { break };
        at = next;
    }
    Some(out)
}

/// The width the first PNG header in `bytes` gives.
fn png_width(bytes: &[u8]) -> Option<u32> {
    let start = find(bytes, 0, &PNG)?;
    bytes.get(start + 16..start + 20).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes).filter(|w| *w > 0)
}

/// The PNGs inside `bytes` (each from its signature through its end chunk), with their areas.
fn pngs(bytes: &[u8]) -> Vec<(u64, &[u8])> {
    let mut out = Vec::new();
    let mut from = 0;
    while out.len() < MOST_PNGS {
        let Some(start) = find(bytes, from, &PNG) else { break };
        let Some(end) = find(bytes, start + 8, b"IEND").map(|e| e + 8) else { break };
        let size = |at: usize| bytes.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
        if let (Some(w), Some(h), Some(png)) = (size(start + 16), size(start + 20), bytes.get(start..end)) {
            out.push((u64::from(w) * u64::from(h), png));
        }
        from = end;
    }
    out
}

fn find(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    hay.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}

/// A thumbnail as the ink it lays (white = paint): its dark parts as far as they are opaque (a
/// material is dark on clear, or on white); one with next to no dark in it (light on clear) by
/// how opaque it is. None if it lays none, or isn't a picture.
fn ink(png: &[u8], decode: Decode<'_>) -> Option<(usize, usize, Vec<u8>)> {
    let p = decode(png)?;
    let (dark, cover): (Vec<u8>, Vec<u8>) = p
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .take(p.width * p.height)
        .map(|&[r, g, b, a]| {
            let grey = (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000;
            (((255 - grey.min(255)) * u32::from(a) / 255) as u8, a)
        })
        .unzip();
    let sum = |v: &[u8]| v.iter().map(|&x| u64::from(x)).sum::<u64>();
    let grey = if sum(&dark) * 50 < sum(&cover) { cover } else { dark };
    (grey.len() == p.width * p.height && grey.iter().any(|&v| v > 0)).then_some((p.width, p.height, grey))
}
