//! `.kpp` presets and `.bundle` files. A preset is a PNG whose `preset` text holds the brush's
//! settings as XML: its tip drawn from a few numbers (an auto tip) or a picture it names, maybe a
//! texture it names and maybe a masking brush (a second brush along the same stroke, its settings
//! the same names under `MaskingBrush/Preset/`, its size a share of the first's and its coverage
//! combined with the first's by a composite op). A newer preset carries the pictures it names
//! itself, as base64 in a `resources` element. A bundle is a zip of presets (`paintoppresets/`)
//! and the pictures they name (`brushes/`: `.gbr` brushes and pipes, PNGs, `.abr` files;
//! `patterns/`: PNGs and `.pat` patterns), its manifest giving each file's MD5 sum.
//!
//! Mapped onto ours: the tip (an auto tip's circle as our round at the hardness that paints half as
//! far out, flattened by its ratio; anything else drawn), the spacing exactly (automatic spacing at
//! the size kept), the size kept as the size it starts at, the angle and what turns it (the
//! stroke's way, the pen's lean, at random), scatter, opacity and flow (wash mode builds up to the
//! opacity, as ours does to its greatest opacity), what pressure does to size, opacity, flow,
//! scatter and the texture's strength (each curve as our nearest straight control), the texture as
//! the grain fixed to the canvas on each stamp (its mask made as the preset's settings make it), the
//! colour's random hue, saturation and value, the background colour by pressure, the masking brush
//! as our second brush. Per-stroke randomness, random mirroring and ratio, and the other sensors
//! (speed, fade, distance) are left out.

use super::gbr::{self, Tip};
use super::{Curve, Decode, Pictures, grey_of};
use crate::brush::textures::TextureKind;
use crate::brush::{BlendMode, BrushSettings, GrainMode, Setting, abr};
use crate::projfile::ZipReader;

const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const JPEG: [u8; 3] = [0xFF, 0xD8, 0xFF];
/// The most presets read from a bundle, and the most bytes the pictures they take from it may
/// come to together.
const MOST_PRESETS: usize = 512;
const MOST_PICTURE_BYTES: usize = 256 << 20;
/// The most a preset's text may inflate to (its pictures in it as base64), and all of a bundle's.
const MOST_TEXT: usize = 128 << 20;
const MOST_BUNDLE_TEXT: usize = 512 << 20;
/// The side an auto tip is drawn at, when it is drawn.
const DRAWN_SIDE: usize = 256;
/// The most points an auto tip is drawn with.
const MOST_SPIKES: u32 = 32;
/// The deepest XML followed.
const MOST_DEPTH: usize = 64;

/// An XML element, read whole: its name (without a prefix), attributes, text and children.
#[derive(Clone, Debug, Default, PartialEq)]
struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    text: String,
    children: Vec<Element>,
}

impl Element {
    fn parse(text: &str) -> Option<Element> {
        // presets keep some sums as raw bytes: the control characters XML doesn't allow, as spaces
        let bad = |c: char| (c < ' ' && !matches!(c, '\t' | '\n' | '\r')) || matches!(c, '\u{FFFE}' | '\u{FFFF}');
        let cleaned: std::borrow::Cow<'_, str> =
            if text.contains(bad) { text.replace(bad, " ").into() } else { text.into() };
        let options = roxmltree::ParsingOptions { nodes_limit: 4_000_000, ..roxmltree::ParsingOptions::default() };
        let doc = roxmltree::Document::parse_with_options(&cleaned, options).ok()?;
        Some(Element::of(doc.root_element(), 0))
    }

    fn of(node: roxmltree::Node<'_, '_>, depth: usize) -> Element {
        let mut e = Element {
            name: node.tag_name().name().to_owned(),
            attributes: node.attributes().map(|a| (a.name().to_owned(), a.value().to_owned())).collect(),
            text: String::new(),
            children: Vec::new(),
        };
        for c in node.children() {
            if c.is_text() {
                e.text.push_str(c.text().unwrap_or_default());
            } else if c.is_element() && depth < MOST_DEPTH {
                e.children.push(Element::of(c, depth + 1));
            }
        }
        e
    }

    fn attribute(&self, key: &str) -> Option<&str> {
        self.attributes.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }

    /// This element or the first below it named `name`.
    fn find(&self, name: &str) -> Option<&Element> {
        if self.name == name {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(name))
    }

    /// Every element below this one named `name`, in order.
    fn all<'a>(&'a self, name: &str, out: &mut Vec<&'a Element>) {
        for c in &self.children {
            if c.name == name {
                out.push(c);
            }
            c.all(name, out);
        }
    }
}

/// A brush as a preset has it.
#[derive(Clone, Debug, PartialEq)]
struct Preset {
    name: String,
    tip: KppTip,
    /// Its size, pixels (an auto tip's diameter, a picture's side times its scale), if known.
    size: Option<f32>,
    /// Space between stamps as a share of the size, if it can be told.
    spacing: Option<f32>,
    /// The tip's own angle, radians (counter-clockwise).
    angle: f32,
    follows: bool,
    turns_at_random: bool,
    rotation_random: f32,
    rotation_per_stroke: bool,
    follows_tilt: bool,
    scatter: Option<(f32, Option<Curve>, bool, bool)>,
    /// Random hue, saturation, value at each stamp (0..1 each).
    colour_random: [f32; 3],
    mix_pressure: Option<Curve>,
    size_pressure: Option<Curve>,
    opacity_pressure: Option<Curve>,
    flow_pressure: Option<Curve>,
    opacity: f32,
    flow: f32,
    wash: bool,
    texture: Option<Texture>,
    missing: Vec<String>,
    masking: Option<Box<Masking>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Masking {
    preset: Preset,
    op: String,
    size: f32,
}

#[derive(Clone, Debug, PartialEq)]
enum KppTip {
    Round { hardness: f32, roundness: f32 },
    Grey(Tip),
    Png(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq)]
enum TexturePicture {
    Encoded(Vec<u8>),
    Grey(Tip),
}

#[derive(Clone, Debug, PartialEq)]
struct Texture {
    picture: TexturePicture,
    scale: f32,
    strength: f32,
    strength_pressure: Option<Curve>,
    soft: bool,
    invert: bool,
    mode: u32,
    brightness: f32,
    contrast: f32,
    neutral: f32,
    cutoff: (u32, f32, f32),
}

impl Texture {
    /// The mask at a pixel `grey` light and `alpha` opaque (both 0..1): clear counts as white;
    /// then lighter, of more contrast, inverted, its middle moved to the neutral point, cut outside
    /// the cutoffs. 1 keeps a stamp's paint where it multiplies.
    fn mask_value(&self, grey: f32, alpha: f32) -> f32 {
        let alpha = alpha.clamp(0.0, 1.0);
        let lit = grey.clamp(0.0, 1.0) * alpha + (1.0 - alpha);
        let mut m = ((lit - self.brightness - 0.5) * self.contrast + 0.5).clamp(0.0, 1.0);
        if self.invert {
            m = 1.0 - m;
        }
        let n = self.neutral.clamp(0.0, 1.0);
        let m = if n >= 1.0 || (n > 0.0 && m <= n) { m / (2.0 * n) } else { 0.5 + (m - n) / (2.0 - 2.0 * n) };
        let (policy, left, right) = self.cutoff;
        let outside = m < left || m > right;
        match policy {
            1 if outside => 0.0,
            2 if outside => 1.0,
            _ => m.clamp(0.0, 1.0),
        }
    }
}

/// A picture a preset names: by its kind's folder, its file's name, its own name and its MD5 sum.
#[derive(Clone, Copy, Debug, Default)]
struct Wanted<'a> {
    folder: &'a str,
    file: &'a str,
    name: &'a str,
    md5: &'a str,
}

impl Wanted<'_> {
    /// How surely a picture in `folder`, file `file`, named `name` with sum `md5` is this one: 3 by
    /// its sum, 2 by its file's name, 1 by its name (or its file's without the ending), 0 not.
    fn score(&self, folder: &str, file: &str, name: &str, md5: &str) -> u8 {
        if !folder.eq_ignore_ascii_case(self.folder) {
            return 0;
        }
        let last = |f: &str| f.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
        let same = |a: &str, b: &str| !a.trim().is_empty() && a.trim().eq_ignore_ascii_case(b.trim());
        let stem = |f: &str| f.rsplit_once('.').map_or(f, |(s, _)| s).to_owned();
        if same(self.md5, md5) {
            3
        } else if same(&last(self.file), &last(file)) {
            2
        } else if same(self.name, name) || same(self.name, &stem(&last(file))) {
            1
        } else {
            0
        }
    }
}

/// The surest of `items` (the first of those as sure), none if none is at all.
fn best<T>(items: impl Iterator<Item = (u8, T)>) -> Option<T> {
    let mut found: Option<(u8, T)> = None;
    for (score, item) in items {
        if score > 0 && found.as_ref().is_none_or(|(sure, _)| score > *sure) {
            found = Some((score, item));
        }
    }
    found.map(|(_, item)| item)
}

/// A number as a preset keeps it (a comma for the point where the app that saved it used one).
fn real(text: &str) -> Option<f32> {
    text.trim().replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite())
}

/// A curve as a preset keeps it: `x,y;x,y;...`.
fn curve_points(text: &str) -> Vec<(f32, f32)> {
    text.split(';')
        .filter_map(|p| {
            let (x, y) = p.split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect()
}

/// Whether `zip` is a bundle: its manifest, and the presets' folder.
pub fn is_bundle(zip: &ZipReader<'_>) -> bool {
    let mime = zip.read("mimetype").is_some_and(|m| m.starts_with(b"application/x-") && m.ends_with(b"resourcebundle"));
    mime || zip.names().any(|n| n == "META-INF/manifest.xml")
}

/// Whether a PNG holds a preset's settings.
pub fn has_preset(png: &[u8]) -> bool {
    texts(png, 1 << 20, true).iter().any(|(k, _)| k == "preset")
}

/// A PNG's text chunks (`tEXt`, `zTXt`, `iTXt`), keyword and text, each inflating to no more than
/// `most`; with `names_only`, the keywords alone (nothing inflated).
fn texts(png: &[u8], most: usize, names_only: bool) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if png.get(..8) != Some(&PNG[..]) {
        return out;
    }
    let inflate = |data: &[u8]| miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, most).ok();
    let mut at = 8usize;
    while let Some(len) = png.get(at..at.saturating_add(4)).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes) {
        let Some(kind) = png.get(at + 4..at + 8) else { break };
        let len = len as usize;
        let Some(data) = png.get(at + 8..(at + 8).saturating_add(len)) else { break };
        at = at.saturating_add(12).saturating_add(len);
        if kind == b"IEND" {
            break;
        }
        if !matches!(kind, b"tEXt" | b"zTXt" | b"iTXt") {
            continue;
        }
        let Some(z) = data.iter().position(|&b| b == 0) else { continue };
        let keyword = String::from_utf8_lossy(data.get(..z).unwrap_or_default()).into_owned();
        if names_only {
            out.push((keyword, String::new()));
            continue;
        }
        let rest = data.get(z + 1..).unwrap_or_default();
        let latin1 = |b: &[u8]| b.iter().map(|&b| char::from(b)).collect::<String>();
        let text = match kind {
            b"tEXt" => Some(latin1(rest)),
            b"zTXt" => rest.get(1..).and_then(inflate).map(|t| latin1(&t)),
            _ => {
                let (Some(&compressed), Some(body)) = (rest.first(), rest.get(2..)) else { continue };
                let mut parts = body.splitn(3, |&b| b == 0);
                let (_, _, text) = (parts.next(), parts.next(), parts.next().unwrap_or_default());
                let utf8 = if compressed == 1 { inflate(text) } else { Some(text.to_vec()) };
                utf8.map(|t| String::from_utf8_lossy(&t).into_owned())
            }
        };
        if let Some(t) = text {
            out.push((keyword, t));
        }
    }
    out
}

/// The bytes in base64 `text` (spaces and line breaks anywhere left out); none if it isn't.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The preset in `kpp`, with the length of its text; the pictures it names and doesn't hold found
/// by `file`. None if it isn't one.
fn preset(kpp: &[u8], file: &dyn Fn(&Wanted<'_>) -> Option<Vec<u8>>, most_text: usize) -> Option<(Preset, usize)> {
    let (root, length) = {
        let text = texts(kpp, most_text, false).into_iter().find(|(k, _)| k == "preset")?.1;
        (Element::parse(&text)?, text.len())
    };
    if root.name != "Preset" {
        return None;
    }
    let mut params_list = Vec::new();
    root.all("param", &mut params_list);
    let params: Vec<(&str, &str)> =
        params_list.iter().filter_map(|p| Some((p.attribute("name")?, p.text.trim()))).collect();
    let param = |name: &str| params.iter().find(|(k, _)| *k == name).map(|(_, v)| *v);
    let mut held: Vec<&Element> = Vec::new();
    if let Some(r) = root.child("resources") {
        held = r.children.iter().filter(|c| c.name == "resource").collect();
    }
    let find = |w: &Wanted<'_>| {
        let at = |e: &&Element, key: &str| e.attribute(key).unwrap_or_default().to_owned();
        let own = best(
            held.iter().map(|e| (w.score(&at(e, "type"), &at(e, "filename"), &at(e, "name"), &at(e, "md5sum")), *e)),
        );
        own.and_then(|e| base64(&e.text)).or_else(|| file(w))
    };
    let name = root.attribute("name").map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Imported Brush");
    let mut read = preset_of(name, &param, &find);
    let masked = param("MaskingBrush/Enabled") == Some("true");
    let own = |key: &str| param(&format!("MaskingBrush/Preset/{key}"));
    if masked && own("brush_definition").and_then(Element::parse).is_some_and(|d| d.find("Brush").is_some()) {
        let second = preset_of(name, &own, &find);
        if second.missing.is_empty() {
            read.masking = Some(Box::new(Masking {
                op: param("MaskingBrush/MaskingCompositeOp").unwrap_or("multiply").trim().to_owned(),
                size: param("MaskingBrush/MasterSizeCoeff").and_then(real).filter(|s| *s > 0.0).unwrap_or(1.0),
                preset: second,
            }));
        } else {
            read.missing.extend(second.missing);
        }
    }
    Some((read, length))
}

/// How pen pressure scales `option` (`Size`, `Opacity`, ...) of the settings `param` gives, if it
/// does: none if it can be switched off (`checkable`) and isn't on, if its pen settings are off, or
/// if its sensors leave pressure out.
fn pressure_curve<'p>(param: &dyn Fn(&str) -> Option<&'p str>, option: &str, checkable: bool) -> Option<Curve> {
    let key = |what: &str| param(&format!("{option}{what}"));
    if (checkable && param(&format!("Pressure{option}")) != Some("true")) || key("UseCurve") == Some("false") {
        return None;
    }
    let sensors = sensor_list(key("Sensor").unwrap_or_default());
    if !sensors.is_empty() && !sensors.iter().any(|s| s.attribute("id") == Some("pressure")) {
        return None;
    }
    Some(sensor_curve(param, option, "pressure"))
}

/// The sensors a sensor setting's XML lists.
fn sensor_list(definition: &str) -> Vec<Element> {
    match Element::parse(definition) {
        Some(r) if r.attribute("id") == Some("sensorslist") => {
            let mut all = Vec::new();
            r.all("ChildSensor", &mut all);
            all.into_iter().cloned().collect()
        }
        Some(r) => vec![r],
        None => Vec::new(),
    }
}

/// The curve `option`'s sensor `id` follows: the one its sensors share (its own key, else the
/// sensor read last, else the older keys), or, not shared, that sensor's own; else straight.
fn sensor_curve<'p>(param: &dyn Fn(&str) -> Option<&'p str>, option: &str, id: &str) -> Curve {
    let key = |what: &str| param(&format!("{option}{what}"));
    let definition = key("Sensor").unwrap_or_default();
    let sensors = sensor_list(definition);
    let older = (param(&format!("Custom{option}")) == Some("true")).then(|| param(&format!("Curve{option}"))).flatten();
    let last = sensors.last().and_then(|s| s.child("curve")).map(|c| c.text.clone());
    let read = if definition.contains("curve") { last } else { older.map(str::to_owned) };
    let own =
        sensors.iter().find(|s| s.attribute("id") == Some(id)).and_then(|s| s.child("curve")).map(|c| c.text.clone());
    let text = if key("UseSameCurve") != Some("false") { key("commonCurve").map(str::to_owned).or(read) } else { own };
    Curve::new(&text.map(|t| curve_points(&t)).unwrap_or_default())
}

/// How far a setting turned either way from its curve's middle (hue, saturation, value) goes.
fn swing(curve: &Curve) -> f32 {
    curve.0.iter().map(|p| (2.0 * p.1.clamp(0.0, 1.0) - 1.0).abs()).fold(0.0, f32::max)
}

/// The sensors that drive `option`, by their names (pressure, where it names none).
fn sensors_of<'p>(param: &dyn Fn(&str) -> Option<&'p str>, option: &str) -> Vec<String> {
    let named: Vec<String> = param(&format!("{option}Sensor"))
        .map(|t| {
            let list = sensor_list(t);
            list.iter().filter_map(|s| s.attribute("id").map(str::to_owned)).collect()
        })
        .unwrap_or_default();
    if named.is_empty() { vec!["pressure".to_owned()] } else { named }
}

/// The preset the settings `param` give, called `called`, the pictures it names found by `find`.
fn preset_of<'p>(
    called: &str,
    param: &dyn Fn(&str) -> Option<&'p str>,
    find: &dyn Fn(&Wanted<'_>) -> Option<Vec<u8>>,
) -> Preset {
    let mut missing = Vec::new();
    let definition = param("brush_definition").and_then(Element::parse);
    let brush = definition.as_ref().and_then(|d| d.find("Brush"));
    let number = |e: Option<&Element>, key: &str| e.and_then(|e| e.attribute(key)).and_then(real);
    let automatic = brush.and_then(|b| b.attribute("useAutoSpacing")).is_some_and(|v| v == "1" || v == "true");
    let (tip, turns_at_random) = brush
        .and_then(|b| tip_of(b, find, &mut missing))
        .unwrap_or((KppTip::Round { hardness: 1.0, roundness: 1.0 }, false));
    let flag = |name: &str| param(name).is_some_and(|v| v == "true");
    let value = |name: &str| param(name).and_then(real);
    let on = |option: &str| flag(&format!("Pressure{option}")) && param(&format!("{option}UseCurve")) != Some("false");
    let driven = |option: &str, id: &str| on(option) && sensors_of(param, option).iter().any(|s| s == id);
    let amount = |option: &str| value(&format!("{option}Value")).unwrap_or(1.0).clamp(0.0, 1.0);
    let colours = |id: &str| {
        let by = |option: &str| if driven(option, id) { amount(option) } else { 0.0 };
        let turned = |option: &str| by(option) * swing(&sensor_curve(param, option, id));
        [turned("h"), turned("s"), turned("v")]
    };
    // the texture: in the preset as the base64 of its base64 (older ones), else one it names
    let inline = || {
        let once = base64(param("Texture/Pattern/Pattern")?)?;
        if once.starts_with(&PNG) {
            return Some(once);
        }
        base64(&String::from_utf8_lossy(&once)).filter(|p| p.starts_with(&PNG))
    };
    let texture = flag("Texture/Pattern/Enabled")
        .then(|| {
            if let Some(png) = inline() {
                return Some(TexturePicture::Encoded(png));
            }
            let name = param("Texture/Pattern/Name").unwrap_or_default();
            let wanted = Wanted {
                folder: "patterns",
                file: param("Texture/Pattern/PatternFileName").filter(|f| !f.is_empty()).unwrap_or(name),
                name,
                md5: param("Texture/Pattern/PatternMD5Sum").unwrap_or_default(),
            };
            let picture = find(&wanted).and_then(|bytes| {
                if bytes.starts_with(&PNG) || bytes.starts_with(&JPEG) {
                    Some(TexturePicture::Encoded(bytes))
                } else {
                    gbr::read_pattern(&bytes).map(TexturePicture::Grey)
                }
            });
            if picture.is_none() && !(wanted.file.is_empty() && wanted.md5.is_empty()) {
                missing.push(if wanted.file.is_empty() { wanted.md5 } else { wanted.file }.to_owned());
            }
            picture
        })
        .flatten()
        .map(|picture| Texture {
            picture,
            scale: value("Texture/Pattern/Scale").filter(|s| *s > 0.0).unwrap_or(1.0),
            strength: value("Texture/Pattern/Strength")
                .or_else(|| value("Texture/Strength/Value"))
                .unwrap_or(1.0)
                .clamp(0.0, 1.0),
            strength_pressure: pressure_curve(param, "Texture/Strength/", true),
            soft: flag("Texture/Pattern/UseSoftTexturing"),
            invert: flag("Texture/Pattern/Invert"),
            mode: value("Texture/Pattern/TexturingMode").map_or(0, |m| m.clamp(0.0, 255.0) as u32),
            brightness: value("Texture/Pattern/Brightness").unwrap_or(0.0).clamp(-1.0, 1.0),
            contrast: value("Texture/Pattern/Contrast").unwrap_or(1.0).clamp(0.0, 16.0),
            neutral: value("Texture/Pattern/NeutralPoint").unwrap_or(0.5).clamp(0.0, 1.0),
            cutoff: (
                value("Texture/Pattern/CutoffPolicy").map_or(0, |p| p.clamp(0.0, 2.0) as u32),
                value("Texture/Pattern/CutoffLeft").unwrap_or(0.0) / 255.0,
                value("Texture/Pattern/CutoffRight").unwrap_or(255.0) / 255.0,
            ),
        });
    let size = brush.and_then(|b| stamp_side(b, &tip));
    let own_spacing = match (brush, size) {
        // automatic: the coefficient times the square root of the side (the side itself under a
        // pixel), as a share of the side
        (Some(b), Some(side)) if automatic => {
            let k = b.attribute("autoSpacingCoeff").and_then(real).filter(|c| *c > 0.0).unwrap_or(1.0);
            Some(k * if side < 1.0 { side } else { side.sqrt() } / side)
        }
        _ => number(brush, "spacing").filter(|s| *s > 0.0),
    };
    // spacing that follows the pen: as many stamps as it lays over middling pressures
    let spacing_scale = pressure_curve(param, "Spacing", true).map_or(1.0, |c| {
        let stamps: f32 = (0..=10).map(|i| 1.0 / c.at(0.25 + 0.5 * i as f32 / 10.0).max(0.01)).sum();
        11.0 / stamps * value("SpacingValue").unwrap_or(1.0).clamp(0.0, 5.0)
    });
    Preset {
        name: called.to_owned(),
        tip,
        size,
        spacing: own_spacing.map(|s| s * spacing_scale),
        angle: number(brush, "angle").unwrap_or(0.0),
        follows: flag("PressureRotation") && param("RotationSensor").is_some_and(|s| s.contains("drawingangle")),
        turns_at_random,
        rotation_random: if driven("Rotation", "fuzzy") {
            value("RotationValue").unwrap_or(1.0).clamp(0.0, 1.0)
        } else {
            0.0
        },
        rotation_per_stroke: driven("Rotation", "fuzzystroke"),
        follows_tilt: driven("Rotation", "ascension"),
        scatter: on("Scatter")
            .then(|| {
                (
                    value("ScatterValue").or_else(|| value("Scattering/Amount")).unwrap_or(1.0).clamp(0.0, 5.0),
                    pressure_curve(param, "Scatter", true),
                    flag("Scattering/AxisX"),
                    flag("Scattering/AxisY"),
                )
            })
            .filter(|s| (s.2 || s.3) && s.0 > 0.0),
        colour_random: colours("fuzzy"),
        mix_pressure: pressure_curve(param, "Mix", true),
        size_pressure: pressure_curve(param, "Size", true),
        opacity_pressure: pressure_curve(param, "Opacity", false),
        flow_pressure: pressure_curve(param, "Flow", false),
        opacity: value("OpacityValue").filter(|v| *v > 0.0).unwrap_or(1.0).clamp(0.0, 1.0),
        flow: value("FlowValue").filter(|v| *v > 0.0).unwrap_or(1.0).clamp(0.0, 1.0),
        wash: param("PaintOpAction").and_then(real) != Some(1.0),
        texture,
        missing,
        masking: None,
    }
}

/// The longer side in pixels of the stamps a `Brush` element lays at its own size.
fn stamp_side(brush: &Element, tip: &KppTip) -> Option<f32> {
    let side = if brush.attribute("type") == Some("auto_brush") {
        brush.find("MaskGenerator")?.attribute("diameter").and_then(real)?
    } else {
        let (w, h) = match tip {
            KppTip::Grey(t) => (t.width, t.height),
            KppTip::Png(png) => png_size(png)?,
            KppTip::Round { .. } => return None,
        };
        let scale = brush.attribute("scale").and_then(real).filter(|s| *s > 0.0).unwrap_or(1.0);
        w.max(h) as f32 * scale
    };
    (side.is_finite() && side > 0.0).then_some(side)
}

/// A PNG's width and height, from its header.
fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let word = |at: usize| png.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
    (png.starts_with(&PNG) && png.get(12..16) == Some(b"IHDR")).then(|| Some((word(16)?, word(20)?))).flatten()
}

/// The tip a `Brush` element describes, and whether each stamp turns at random; none (round) if it
/// names a picture that can't be had (its name in `missing`).
fn tip_of(
    brush: &Element,
    find: &dyn Fn(&Wanted<'_>) -> Option<Vec<u8>>,
    missing: &mut Vec<String>,
) -> Option<(KppTip, bool)> {
    if brush.attribute("type")? == "auto_brush" {
        return auto_tip(brush);
    }
    let file = brush.attribute("filename")?;
    let name = brush.attribute("name");
    let wanted = Wanted {
        folder: "brushes",
        file,
        name: name.unwrap_or_default(),
        md5: brush.attribute("md5sum").unwrap_or_default(),
    };
    // a colour picture laid as a mask (its dark, opaque parts paint), as its application says
    let masked = match brush.attribute("brushApplication").map(str::trim) {
        Some(a) => a == "0",
        None => {
            brush.attribute("preserveLightness").map(str::trim) != Some("1")
                && matches!(brush.attribute("ColorAsMask").map(str::trim), Some("1" | "true"))
        }
    };
    let tip = find(&wanted).and_then(|bytes| {
        if bytes.starts_with(&PNG) {
            return Some(KppTip::Png(bytes));
        }
        let from_abr = || {
            let read = abr::read(&bytes).ok()?;
            let at = read.tips.iter().position(|t| Some(t.id.as_str()) == name).unwrap_or(0);
            let t = read.tips.into_iter().nth(at)?;
            Some(Tip {
                name: String::new(),
                spacing: None,
                width: t.width as u32,
                height: t.height as u32,
                grey: t.grey,
            })
        };
        let tip = if file.to_ascii_lowercase().ends_with(".abr") {
            from_abr()
        } else {
            gbr::read_first(&bytes, masked).or_else(from_abr)
        };
        tip.map(KppTip::Grey)
    });
    if tip.is_none() {
        missing.push(file.to_owned());
    }
    tip.map(|t| (t, false))
}

/// How an auto tip's paint falls off from its middle to its edge.
#[derive(Clone, Debug, PartialEq)]
enum Falloff {
    Fade,
    Blur,
    Curve(Curve),
}

/// An auto tip's mask.
#[derive(Clone, Debug, PartialEq)]
struct Mask {
    rectangle: bool,
    falloff: Falloff,
    ratio: f32,
    fades: (f32, f32),
    spikes: u32,
    density: f32,
    randomness: f32,
}

/// An auto tip: a plain circle is our round (its fade the hardness, its ratio the roundness);
/// anything else is drawn. With whether each stamp turns at random (a circle with holes or noise).
fn auto_tip(brush: &Element) -> Option<(KppTip, bool)> {
    let mask = brush.find("MaskGenerator")?;
    let number = |e: &Element, key: &str, or: f32| e.attribute(key).and_then(real).unwrap_or(or);
    let falloff = match mask.attribute("id") {
        Some("gauss") => Falloff::Blur,
        Some("soft") => {
            let points = curve_points(mask.attribute("softness_curve").unwrap_or_default());
            if points.len() >= 2 { Falloff::Curve(Curve::new(&points)) } else { Falloff::Fade }
        }
        _ => Falloff::Fade,
    };
    let m = Mask {
        rectangle: matches!(mask.attribute("type"), Some("rect" | "rct")),
        falloff,
        ratio: number(mask, "ratio", 1.0).clamp(0.01, 1.0),
        fades: (number(mask, "hfade", 1.0).clamp(0.0, 1.0), number(mask, "vfade", 1.0).clamp(0.0, 1.0)),
        spikes: (number(mask, "spikes", 2.0).round().clamp(2.0, MOST_SPIKES as f32)) as u32,
        density: number(brush, "density", 1.0).clamp(0.0, 1.0),
        randomness: number(brush, "randomness", 0.0).clamp(0.0, 1.0),
    };
    let round = !m.rectangle && m.ratio >= 0.999;
    let speckled = m.density < 1.0 || m.randomness > 0.0;
    let plain = !m.rectangle && (m.spikes == 2 || round) && !speckled;
    let fade = (m.fades.0 + m.fades.1) / 2.0;
    // our round paints half halfway between its hardness and its edge
    Some(match (&m.falloff, plain) {
        (Falloff::Fade, true) => (KppTip::Round { hardness: 2.0 * faded_half(fade) - 1.0, roundness: m.ratio }, false),
        (Falloff::Blur, true) if blur_half(fade) >= 0.5 => {
            (KppTip::Round { hardness: 2.0 * blur_half(fade) - 1.0, roundness: m.ratio }, false)
        }
        _ => (KppTip::Grey(draw(&m)), round && speckled),
    })
}

/// An auto tip drawn, white for paint.
fn draw(m: &Mask) -> Tip {
    let n = DRAWN_SIDE;
    let squeeze = if m.spikes == 2 { m.ratio } else { 1.0 };
    let (w, h) = (n, ((n as f32 * squeeze).round() as usize).max(1));
    let slice = std::f32::consts::TAU / m.spikes as f32;
    let mut grey = Vec::with_capacity(w * h);
    for y in 0..h {
        let py = (y as f32 + 0.5) / h as f32 * 2.0 - 1.0;
        for x in 0..w {
            let px = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let (u, v) = if m.spikes == 2 {
                (px, py)
            } else {
                let folded = py.atan2(px).rem_euclid(slice);
                let folded = folded.min(slice - folded);
                let r = px.hypot(py);
                (r * folded.cos(), r * folded.sin() / m.ratio)
            };
            let mut value = paint_at(m, u, v);
            if unit_noise(x, y, 1) >= m.density {
                value = 0.0;
            }
            value *= 1.0 - m.randomness * unit_noise(x, y, 2);
            grey.push((value.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    Tip { name: String::new(), spacing: None, width: w as u32, height: h as u32, grey }
}

/// How much an auto tip paints at `(u, v)`, its edge at 1 across and up.
fn paint_at(m: &Mask, u: f32, v: f32) -> f32 {
    let (hfade, vfade) = m.fades;
    if m.rectangle {
        let (u, v) = (u.abs(), v.abs());
        if u.max(v) > 1.0 {
            return 0.0;
        }
        return match &m.falloff {
            Falloff::Fade => straight(u, hfade).min(straight(v, vfade)),
            Falloff::Blur => blurred_side(u, hfade) * blurred_side(v, vfade),
            Falloff::Curve(c) => {
                let side = |t: f32| c.at(t) * (1.0 - c.at(1.0 - t));
                side(u) * side(v)
            }
        };
    }
    let n = u * u + v * v;
    if n > 1.0 {
        return 0.0;
    }
    match &m.falloff {
        Falloff::Fade => {
            let share = |w: f32, fade: f32| {
                if w == 0.0 {
                    0.0
                } else if fade <= 1e-4 {
                    f32::INFINITY
                } else {
                    (w / fade) * (w / fade)
                }
            };
            let nf = share(u, hfade) + share(v, vfade);
            if nf < 1.0 {
                1.0
            } else if !nf.is_finite() {
                1.0 - n
            } else if nf - n <= 1e-6 {
                0.0
            } else {
                (1.0 - n * (nf - 1.0) / (nf - n)).clamp(0.0, 1.0)
            }
        }
        Falloff::Blur => blurred_round(n.sqrt(), (hfade + vfade) / 2.0),
        Falloff::Curve(c) => c.at(n),
    }
}

fn straight(t: f32, inner: f32) -> f32 {
    if t <= inner {
        1.0
    } else if inner >= 1.0 {
        0.0
    } else {
        ((1.0 - t) / (1.0 - inner)).clamp(0.0, 1.0)
    }
}

/// A blurred edge `edge` of the way out over `blur`, as a share of the middle's paint.
fn gaussian(t: f32, edge: f32, blur: f32) -> f32 {
    if t >= 1.0 {
        return 0.0;
    }
    let blur = blur.max(1e-4);
    let at = |t: f32| erf((edge - t) / blur) + erf((edge + t) / blur);
    let middle = at(0.0);
    if middle > 0.0 { (at(t) / middle).clamp(0.0, 1.0) } else { 0.0 }
}

fn blurred_round(t: f32, fade: f32) -> f32 {
    let soft = (1.0 - fade).clamp(1e-6, 1.0 - 1e-6);
    gaussian(t, 1.0 - 0.6761 * soft, 0.3825 * soft)
}

fn blurred_side(t: f32, fade: f32) -> f32 {
    let soft = 1.0 - fade.clamp(0.0, 1.0) / 2.0;
    gaussian(t, 1.0 - 0.5 * soft, 0.2828 * soft)
}

fn blur_half(fade: f32) -> f32 {
    (0..=200).map(|i| i as f32 / 200.0).find(|t| blurred_round(*t, fade) <= 0.5).unwrap_or(1.0)
}

fn faded_half(fade: f32) -> f32 {
    ((1.0 + fade * fade) / 2.0).sqrt()
}

fn erf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let poly = t * (0.254_829_6 + t * (-0.284_496_7 + t * (1.421_413_8 + t * (-1.453_152 + t * 1.061_405_4))));
    let e = 1.0 - poly * (-x * x).exp();
    if x < 0.0 { -e } else { e }
}

/// A number from 0 to 1 for pixel `(x, y)`, the same every time; `salt` gives another one.
fn unit_noise(x: usize, y: usize, salt: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ salt;
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// Our blend mode nearest a texture's or masking brush's composite op.
fn op_mode(op: &str) -> Option<BlendMode> {
    Some(match op {
        "normal" | "over" => BlendMode::Normal,
        "multiply" => BlendMode::Multiply,
        "darken" => BlendMode::Darken,
        "burn" => BlendMode::ColorBurn,
        "linear_burn" | "inverse_subtract" | "hard_mix_softer_photoshop" => BlendMode::LinearBurn,
        "lighten" => BlendMode::Lighten,
        "screen" => BlendMode::Screen,
        "dodge" => BlendMode::ColorDodge,
        "linear_dodge" => BlendMode::Add,
        "overlay" => BlendMode::Overlay,
        "hard_mix_photoshop" => BlendMode::HardMix,
        "hard_mix" => BlendMode::VividLight,
        "difference" => BlendMode::Difference,
        "subtract" => BlendMode::Subtract,
        "divide" => BlendMode::Divide,
        "height" | "height_photoshop" => BlendMode::Height,
        "linear_height" | "linear_height_photoshop" => BlendMode::LinearHeight,
        _ => return None,
    })
}

/// A texturing mode's composite op (0 multiply, 1 subtract, ...), none for those that colour.
fn texture_op(mode: u32) -> Option<&'static str> {
    const OPS: [&str; 16] = [
        "multiply",
        "subtract",
        "",
        "",
        "darken",
        "overlay",
        "dodge",
        "burn",
        "linear_dodge",
        "linear_burn",
        "hard_mix_photoshop",
        "hard_mix_softer_photoshop",
        "height",
        "linear_height",
        "height_photoshop",
        "linear_height_photoshop",
    ];
    OPS.get(mode as usize).copied().filter(|op| !op.is_empty())
}

/// Our brush for preset `p`.
fn brush_of(p: &Preset, decode: Decode<'_>, pictures: &mut Pictures<'_>) -> BrushSettings {
    let mut b = abr::import_base();
    b.name = p.name.clone();
    b.shape = match &p.tip {
        KppTip::Round { hardness, roundness } => pictures.round(*hardness, *roundness),
        KppTip::Grey(t) => pictures
            .add(TextureKind::Shape, "", t.width as usize, t.height as usize, t.grey.clone())
            .map_or_else(|| pictures.round(1.0, 1.0), |(id, _)| id),
        KppTip::Png(png) => decode(png)
            .and_then(|pic| {
                let grey = grey_of(&pic, false);
                pictures.add(TextureKind::Shape, "", pic.width, pic.height, grey)
            })
            .map_or_else(|| pictures.round(1.0, 1.0), |(id, _)| id),
    };
    if let Some(s) = p.spacing {
        Setting::Spacing.set(&mut b, s);
    }
    if let Some(px) = p.size {
        gbr::start_at(&mut b, px);
    }
    // its tips turn counter-clockwise on the canvas, ours clockwise
    Setting::BaseRotation.set(&mut b, (-p.angle).rem_euclid(std::f32::consts::TAU));
    if p.follows {
        Setting::RotationBehaviour.set(&mut b, 1.0);
    } else if p.follows_tilt {
        Setting::RotationBehaviour.set(&mut b, -1.0);
    }
    let random = if p.turns_at_random { 1.0 } else { p.rotation_random };
    Setting::RotationJitter.set(&mut b, random);
    b.random_base_rotation = p.rotation_per_stroke;
    if let Some((amount, pressure, along, _)) = &p.scatter {
        // as far as `amount` diameters either way; ours half the size times the scatter, across
        // the stroke and (all directions) along it
        Setting::Scatter.set(&mut b, 2.0 * amount);
        b.scatter_all_directions = *along;
        if let Some(c) = pressure {
            Setting::ScatterPressure.set(&mut b, Curve::weight_for(|x| c.at(x)));
        }
    }
    let [hue, saturation, value] = p.colour_random;
    Setting::HueJitter.set(&mut b, hue);
    Setting::SaturationJitter.set(&mut b, saturation);
    Setting::BrightnessJitter.set(&mut b, value);
    if let Some(c) = &p.mix_pressure {
        // the background colour where pressure leaves the colour out: ours, the secondary colour
        // at light pressure
        Setting::ColourPressure.set(&mut b, Curve::weight_for(|x| c.at(x)).abs());
    }
    if let Some(c) = &p.size_pressure {
        Setting::SizePressure.set(&mut b, Curve::weight_for(|x| c.at(x)));
    }
    // a texture multiplied (not soft) takes its strength from the paint laid
    let strength = p.texture.as_ref().filter(|t| t.mode == 0 && !t.soft).map_or(1.0, |t| t.strength);
    if p.wash {
        // each stamp lays the flow, the stroke building up to the opacity
        Setting::Flow.set(&mut b, p.flow * strength);
        Setting::MaxOpacity.set(&mut b, p.opacity);
    } else {
        Setting::Flow.set(&mut b, p.opacity * p.flow * strength);
    }
    if let Some(c) = &p.opacity_pressure {
        Setting::OpacityPressure.set(&mut b, Curve::weight_for(|x| c.at(x)));
    }
    if let Some(c) = &p.flow_pressure {
        Setting::FlowPressure.set(&mut b, Curve::weight_for(|x| c.at(x)));
    }
    if let Some(t) = &p.texture {
        texture(&mut b, t, decode, pictures);
    }
    if let Some(m) = &p.masking {
        let mut second = brush_of(&m.preset, decode, pictures);
        second.id.clear();
        second.dual = None;
        b.relative_dual_size = m.size.clamp(0.001, 5.0);
        b.dual_blend_mode = op_mode(&m.op).unwrap_or(BlendMode::Multiply);
        b.dual = Some(Box::new(second));
    }
    b
}

/// Gives `b` a preset's texture as its grain: the mask made of its picture, fixed to the canvas on
/// each stamp at its scale, as deep as its strength (a multiplied one whole: its strength is in the
/// paint laid), combined by our mode nearest its own.
fn texture(b: &mut BrushSettings, t: &Texture, decode: Decode<'_>, pictures: &mut Pictures<'_>) {
    let mask = |grey: f32, alpha: f32| (t.mask_value(grey / 255.0, alpha / 255.0) * 255.0).round() as u8;
    let picture = match &t.picture {
        TexturePicture::Encoded(bytes) => decode(bytes).map(|p| {
            let grey = p
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .take(p.width * p.height)
                .map(|&[r, g, bl, a]| {
                    let grey = ((11.0 * f32::from(r) + 16.0 * f32::from(g) + 5.0 * f32::from(bl)) / 32.0).floor();
                    mask(grey, f32::from(a))
                })
                .collect::<Vec<u8>>();
            (p.width, p.height, grey)
        }),
        TexturePicture::Grey(g) => {
            Some((g.width as usize, g.height as usize, g.grey.iter().map(|&v| mask(f32::from(v), 255.0)).collect()))
        }
    };
    let Some((w, h, grey)) = picture else { return };
    let Some((id, kept)) = pictures.add(TextureKind::Grain, "", w, h, grey) else { return };
    b.grain = id;
    b.grain_mode = GrainMode::PerStamp;
    b.grain_movement = 1.0;
    Setting::GrainScale.set(b, t.scale * w as f32 / kept.max(1) as f32);
    b.grain_blend_mode = texture_op(t.mode).and_then(op_mode).unwrap_or(BlendMode::Multiply);
    let depth = if t.mode == 0 && !t.soft { 1.0 } else { t.strength };
    Setting::GrainDepth.set(b, depth);
    if let Some(c) = &t.strength_pressure {
        Setting::GrainDepthPressure.set(b, Curve::weight_for(|x| c.at(x)));
    }
}

/// Reads a `.kpp` preset file alone (only the pictures it holds itself: one it only names comes
/// round), and the names of the pictures it lacked.
pub fn read_preset_file(
    bytes: &[u8],
    decode: Decode<'_>,
    pictures: &mut Pictures<'_>,
) -> Option<(BrushSettings, Vec<String>)> {
    let (p, _) = preset(bytes, &|_| None, MOST_TEXT)?;
    Some((brush_of(&p, decode, pictures), p.missing))
}

/// Reads a `.bundle` file: its title (if it has one), its presets' brushes in its order, and the
/// pictures they named that it didn't hold.
pub fn read_bundle_file(
    bytes: &[u8],
    decode: Decode<'_>,
    pictures: &mut Pictures<'_>,
) -> Option<(Option<String>, Vec<BrushSettings>, Vec<String>)> {
    let zip = ZipReader::new(bytes)?;
    if !is_bundle(&zip) {
        return None;
    }
    let names: Vec<String> = zip.names().map(str::to_owned).collect();
    let title = zip
        .read("meta.xml")
        .and_then(|m| Element::parse(&String::from_utf8_lossy(&m)))
        .and_then(|m| ["title", "name"].iter().find_map(|k| m.find(k).map(|e| e.text.trim().to_owned())))
        .filter(|t| !t.is_empty());
    let sums: Vec<(String, String)> = zip
        .read("META-INF/manifest.xml")
        .and_then(|m| Element::parse(&String::from_utf8_lossy(&m)))
        .map(|m| {
            let mut entries = Vec::new();
            m.all("file-entry", &mut entries);
            entries
                .into_iter()
                .filter_map(|e| Some((e.attribute("full-path")?.to_owned(), e.attribute("md5sum")?.to_owned())))
                .collect()
        })
        .unwrap_or_default();
    let sum = |name: &str| sums.iter().find(|(path, _)| path == name).map_or("", |(_, s)| s.as_str());
    let left = std::cell::Cell::new(MOST_PICTURE_BYTES);
    let file = |w: &Wanted<'_>| {
        let name = best(names.iter().filter_map(|n| {
            let (top, _) = n.split_once('/')?;
            Some((w.score(top, n, "", sum(n)), n))
        }))?;
        let bytes = zip.read(name)?;
        let rest = left.get().checked_sub(bytes.len())?;
        left.set(rest);
        Some(bytes)
    };
    let mut text_left = MOST_BUNDLE_TEXT;
    let (mut brushes, mut missing) = (Vec::new(), Vec::new());
    let kept = |n: &&String| n.starts_with("paintoppresets/") && n.to_ascii_lowercase().ends_with(".kpp");
    for n in names.iter().filter(kept).take(MOST_PRESETS) {
        if text_left == 0 {
            break;
        }
        let Some((p, length)) = zip.read(n).and_then(|kpp| preset(&kpp, &file, text_left.min(MOST_TEXT))) else {
            continue;
        };
        text_left = text_left.saturating_sub(length);
        missing.extend(p.missing.iter().cloned());
        brushes.push(brush_of(&p, decode, pictures));
    }
    missing.sort();
    missing.dedup();
    (!brushes.is_empty()).then_some((title, brushes, missing))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A PNG of one grey pixel with a `preset` text chunk holding `xml`.
    pub fn kpp(xml: &str) -> Vec<u8> {
        let mut png = crate::projfile::png::encode(1, 1, &[255, 255, 255, 255]).unwrap();
        let mut chunk = b"preset\0".to_vec();
        chunk.extend_from_slice(xml.as_bytes());
        let mut c = (chunk.len() as u32).to_be_bytes().to_vec();
        c.extend_from_slice(b"tEXt");
        c.extend_from_slice(&chunk);
        let crc = crate::projfile::zip::crc32(&c[4..]);
        c.extend_from_slice(&crc.to_be_bytes());
        // before IEND (its last 12 bytes)
        let at = png.len() - 12;
        png.splice(at..at, c);
        png
    }

    pub fn auto_preset(name: &str, diameter: f32, spacing: f32, fade: f32, ratio: f32, extra: &str) -> String {
        let definition = format!(
            "<Brush type=\"auto_brush\" spacing=\"{spacing}\" angle=\"0.5\" randomness=\"0\" density=\"1\" useAutoSpacing=\"0\">\
             <MaskGenerator diameter=\"{diameter}\" ratio=\"{ratio}\" hfade=\"{fade}\" vfade=\"{fade}\" spikes=\"2\" type=\"circle\" id=\"default\"/></Brush>"
        );
        let escaped = definition.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        format!(
            "<Preset paintopid=\"paintbrush\" name=\"{name}\">\
             <param name=\"brush_definition\" type=\"string\">{escaped}</param>\
             <param name=\"OpacityValue\" type=\"string\">0.8</param>\
             <param name=\"FlowValue\" type=\"string\">0.5</param>\
             <param name=\"PressureSize\" type=\"string\">true</param>\
             <param name=\"SizeSensor\" type=\"string\">&lt;params id=\"pressure\"&gt;&lt;curve&gt;0,0;1,1;&lt;/curve&gt;&lt;/params&gt;</param>\
             {extra}</Preset>"
        )
    }

    #[test]
    fn a_preset_reads_its_tip_spacing_size_and_paint() {
        let xml = auto_preset("Soft Pen", 40.0, 0.1, 0.5, 0.5, "");
        let bytes = kpp(&xml);
        assert!(has_preset(&bytes));
        let (p, _) = preset(&bytes, &|_| None, MOST_TEXT).unwrap();
        assert_eq!(p.name, "Soft Pen");
        assert_eq!((p.size, p.spacing), (Some(40.0), Some(0.1)));
        assert!(matches!(p.tip, KppTip::Round { roundness, .. } if (roundness - 0.5).abs() < 1e-6));
        assert!(p.size_pressure.is_some() && p.wash);
        assert!((p.opacity - 0.8).abs() < 1e-6 && (p.flow - 0.5).abs() < 1e-6);
    }

    #[test]
    fn base64_reads_with_breaks() {
        assert_eq!(base64("aGVs\nbG8="), Some(b"hello".to_vec()));
        assert_eq!(base64("!!"), None);
    }
}
