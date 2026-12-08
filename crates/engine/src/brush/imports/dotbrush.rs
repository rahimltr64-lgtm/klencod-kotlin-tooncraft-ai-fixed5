//! `.brush` and `.brushset` files. A brush file is a zip: `Brush.archive` (a keyed archive whose
//! root object holds the brush's settings by name), `Shape.png` and `Grain.png` (pictures of its
//! own; a picture it only names by a path came with the app that made it, and the nearest of ours
//! stands in) and, for a dual brush, its second brush's files in `Sub01/`. A set file is a zip of
//! brushes, each in a folder of its own, `brushset.plist` giving the set's name and the folders in
//! order.
//!
//! The settings are mapped onto ours by what each draws (the table, setting by setting, is kept
//! with the measurements). In short: the shape and grain pictures, the size range, the spacing (its
//! stamps the same distance apart on the canvas), the jitter (as our scatter), rotation, the
//! stamp count, size, flow and opacity with their pressure, tilt, speed and jitter controls, the
//! grain's scale, depth, movement, brightness, contrast and blend, colour jitter, the blend modes,
//! the wet mix and the dual brush come over, some only roughly; the tapers, spacing jitter,
//! pressure and tilt roundness, stroke-wide colour jitter, wet edges, burnt edges and the rest of
//! what our brushes don't have are left out.

use super::keyed::{Archive, Object, Value};
use super::{Curve, Decode, Pictures, grey_of, squashed, turned};
use crate::brush::textures::{self, TextureKind};
use crate::brush::{BlendMode, BrushSettings, GrainMode, PLAIN_GRAIN, Setting, abr};
use crate::projfile::ZipReader;

/// Canvas pixels a stamp's square is across for each 1 of the file's `maxSize`.
pub const PIXELS_PER_SIZE: f32 = 256.0;
/// The share of a stamp's square that a round tip of the app the files come from covers: a round
/// tip of ours stands in for one at this share of the size.
pub const THEIR_ROUND_SHARE: f32 = 0.8157;
/// What their spacing is a share of, for a stamp's square of 1.
const SPACED_SQUARE: f32 = 262.0 / 256.0;
/// Their least spacing (stamp squares) and how far each 1 of the file's `plotSpacing` takes it.
const SPACING_FLOOR: f32 = 0.0083;
const SPACING_PER_FILE: f32 = std::f32::consts::SQRT_2;
/// The most size (file units) a brush spaced at least [`ROOMY_SPACING`] apart reaches; a closer
/// spaced one less, down to 1 at none.
const MOST_SIZE_UNITS: f32 = 16.0;
const ROOMY_SPACING: f32 = 0.02;
/// Their per-stamp opacity is the flow (through the opacity range) to this power.
const FLOW_POWER: f32 = 2.5;
/// A moving grain's tile when it doesn't follow the stamp's size, canvas pixels for each 1 of the
/// file's `textureScale`.
const CROPPED_GRAIN_TILE: f32 = 256.0 / std::f32::consts::FRAC_1_SQRT_2;
/// How far their jitter moves a stamp, in half its square's diagonal for each 1 of the file's.
const JITTER_REACH: f32 = std::f32::consts::FRAC_1_SQRT_2;
/// The most brushes read from a set.
const MOST_IN_SET: usize = 2048;

/// The folder a dual brush's second is kept in, beside the first's files.
const SECONDARY: &str = "Sub01/";

/// Reads a `.brush` file; none if it isn't one.
pub fn read_brush(bytes: &[u8], decode: Decode<'_>, pictures: &mut Pictures<'_>) -> Option<BrushSettings> {
    let zip = ZipReader::new(bytes)?;
    brush_in(&zip, "", decode, pictures)
}

/// Reads a `.brushset` file: the set's name (if it says one) and its brushes in order; none if it
/// isn't one or holds no brush that reads.
pub fn read_set(
    bytes: &[u8],
    decode: Decode<'_>,
    pictures: &mut Pictures<'_>,
) -> Option<(Option<String>, Vec<BrushSettings>)> {
    let zip = ZipReader::new(bytes)?;
    let listed = zip.read("brushset.plist").and_then(|b| set_list(&b));
    let (name, folders) = match listed {
        Some((name, folders)) if !folders.is_empty() => (name, folders),
        // no list (or an empty one): every folder holding a brush, in the zip's order
        other => {
            let mut folders: Vec<String> = Vec::new();
            for n in zip.names() {
                if let Some(folder) = n.strip_suffix("/Brush.archive")
                    && !folder.contains('/')
                    && !folders.iter().any(|f| f == folder)
                {
                    folders.push(folder.to_owned());
                }
            }
            (other.and_then(|(n, _)| n), folders)
        }
    };
    let brushes: Vec<BrushSettings> = folders
        .iter()
        .take(MOST_IN_SET)
        .filter_map(|f| brush_in(&zip, &format!("{}/", f.trim_end_matches('/')), decode, pictures))
        .collect();
    (!brushes.is_empty()).then_some((name, brushes))
}

/// The set's name and its brushes' folders from `brushset.plist` (binary or XML).
fn set_list(bytes: &[u8]) -> Option<(Option<String>, Vec<String>)> {
    if bytes.starts_with(b"bplist") {
        let root = super::keyed::read(bytes)?;
        let name = root.get("name").and_then(Value::as_str).map(str::to_owned);
        let folders = root.get("brushes")?.as_array()?.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
        return Some((name, folders));
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let after = |key: &str| text.split_once(&format!("<key>{key}</key>")).map(|(_, rest)| rest);
    let strings = |part: &str| -> Vec<String> {
        part.split("<string>").skip(1).filter_map(|s| s.split_once("</string>").map(|(v, _)| unescape(v))).collect()
    };
    let name = after("name").and_then(|rest| {
        // the name's own string: the first after its key, unless another key comes first
        let next_key = rest.find("<key>").unwrap_or(rest.len());
        let next_string = rest.find("<string>")?;
        (next_string < next_key).then(|| strings(rest).into_iter().next()).flatten()
    });
    let array = after("brushes").and_then(|rest| rest.split_once("</array>")).map(|(a, _)| a);
    Some((name, array.map(strings).unwrap_or_default()))
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// A brush file's root object's values.
struct Fields<'a>(Object<'a>);

impl Fields<'_> {
    fn num(&self, key: &str) -> Option<f32> {
        self.0
            .real(key)
            .or_else(|| self.0.bool(key).map(|b| if b { 1.0 } else { 0.0 }))
            .map(|v| v as f32)
            .filter(|v| v.is_finite())
    }

    fn or(&self, key: &str, absent: f32) -> f32 {
        self.num(key).unwrap_or(absent)
    }

    fn flag(&self, key: &str) -> bool {
        self.num(key).is_some_and(|v| v >= 0.5)
    }

    /// A string, none for the archive's null or an empty one.
    fn text(&self, key: &str) -> Option<String> {
        self.0.string(key).filter(|s| s != "$null" && !s.trim().is_empty())
    }

    /// A curve's points (`{x, y}` strings), if it has two or more.
    fn curve(&self, key: &str) -> Option<Curve> {
        let points: Vec<(f32, f32)> = self
            .0
            .object(key)?
            .values("points")
            .iter()
            .filter_map(|v| {
                let s = v.as_str()?;
                let (x, y) = s.trim_matches(|c| c == '{' || c == '}').split_once(',')?;
                Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
            })
            .collect();
        (points.len() >= 2).then(|| Curve::new(&points))
    }
}

/// A picture as a brush file gives it.
enum Picture {
    None,
    /// One that came with the app the file is from, by its name (not in the file).
    Stock(String),
    /// One in the file (PNG or JPEG).
    Own(Vec<u8>),
}

/// The brush whose files are under `prefix` in `zip`.
fn brush_in(
    zip: &ZipReader<'_>,
    prefix: &str,
    decode: Decode<'_>,
    pictures: &mut Pictures<'_>,
) -> Option<BrushSettings> {
    let archive = Archive::read(&zip.read(&format!("{prefix}Brush.archive"))?)?;
    let f = Fields(archive.root()?);
    // a picture of the brush's own is in the file by its own name (its path then null), or by the
    // name its path gives; else the path names one that came with the app
    let picture = |path: &str, own: &str| match f.text(path) {
        None => zip.read(&format!("{prefix}{own}")).map_or(Picture::None, Picture::Own),
        Some(name) => {
            let file = name.rsplit('/').next().unwrap_or(&name);
            match zip.read(&format!("{prefix}{name}")).or_else(|| zip.read(&format!("{prefix}{file}"))) {
                Some(bytes) => Picture::Own(bytes),
                None => Picture::Stock(name),
            }
        }
    };
    let shape = picture("bundledShapePath", "Shape.png");
    let grain = picture("bundledGrainPath", "Grain.png");
    let mut b = abr::import_base();
    b.name = f.text("name").unwrap_or_else(|| "Imported Brush".to_owned()).trim().chars().take(256).collect();
    let round = settle_shape(&mut b, &f, &shape, decode, pictures);
    let sizes = settle_sizes(&mut b, &f, round);
    settle_paint(&mut b, &f, sizes);
    settle_spacing(&mut b, &f, sizes);
    settle_fall_off(&mut b, &f);
    settle_placement(&mut b, &f, sizes);
    settle_grain(&mut b, &f, &grain, decode, pictures, sizes);
    settle_rest(&mut b, &f);
    // a dual brush's second, sized against the first by their greatest sizes
    if !prefix.ends_with(SECONDARY)
        && let Some(mut second) = brush_in(zip, &format!("{prefix}{SECONDARY}"), decode, pictures)
    {
        second.id.clear();
        second.dual = None;
        let relative = second.max_size / b.max_size.max(1.0);
        b.relative_dual_size = relative.clamp(0.001, 5.0);
        // our second brush follows the first's size, held within its own range
        b.dual_blend_mode = dual_blend(&f);
        b.dual = Some(Box::new(second));
    }
    Some(b)
}

/// Gives `b` the file's shape: its own picture (flattened by its roundness), or ours nearest the
/// one it names, or our round. Whether it is a round tip (sizes are read against the share of the
/// square it covers).
fn settle_shape(
    b: &mut BrushSettings,
    f: &Fields<'_>,
    shape: &Picture,
    decode: Decode<'_>,
    pictures: &mut Pictures<'_>,
) -> bool {
    let roundness = f.or("shapeRoundness", 1.0).clamp(0.05, 1.0);
    b.shape_inverted = f.flag("shapeInverted");
    let own = match shape {
        Picture::Own(bytes) => decode(bytes).map(|p| (p.width, p.height, grey_of(&p, true))),
        _ => None,
    };
    if let Some((w, h, grey)) = own {
        let (w, h, grey) = squashed(w, h, &grey, roundness);
        if let Some((id, _)) = pictures.add(TextureKind::Shape, "", w, h, grey) {
            b.shape = id;
            return false;
        }
    }
    let name = match shape {
        Picture::Stock(name) => name.as_str(),
        _ => "",
    };
    match stock_shape(name) {
        Stand::Round(hardness) => {
            b.shape = pictures.round(hardness, roundness);
            true
        }
        Stand::Ours(id) => {
            b.shape = squashed_ours(id, roundness, pictures);
            false
        }
    }
}

/// Our picture `id`, flattened by `roundness` (a new picture) where it isn't round.
fn squashed_ours(id: &str, roundness: f32, pictures: &mut Pictures<'_>) -> String {
    if roundness >= 0.995 {
        return id.to_owned();
    }
    let Some(t) = textures::find(id) else { return id.to_owned() };
    let (w, h, grey) = t.source();
    let (w, h, grey) = squashed(w, h, grey, roundness);
    pictures.add(TextureKind::Shape, t.name, w, h, grey).map_or_else(|| id.to_owned(), |(id, _)| id)
}

/// Our stand-in for a picture that came with the app a file is from.
enum Stand {
    Round(f32),
    Ours(&'static str),
}

/// Whether name `n` (lower case) says `word`: as a word of it, or the start of one.
fn says(n: &str, word: &str) -> bool {
    if !word.chars().all(|c| c.is_ascii_alphabetic()) {
        return n.contains(word);
    }
    n.split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(word) || (word.len() >= 5 && t.ends_with(word)))
}

/// Our shape nearest a stock shape's name (none: our hard round).
fn stock_shape(name: &str) -> Stand {
    let n = name.to_lowercase();
    if n.trim().is_empty() {
        return Stand::Round(1.0);
    }
    let words: Vec<&str> = n.split(|c: char| !c.is_alphanumeric()).collect();
    let whole = |these: &[&str]| these.iter().any(|w| words.contains(w));
    let any = |these: &[&str]| these.iter().any(|w| says(&n, w));
    if any(&["blank"]) {
        return Stand::Ours(textures::FULL);
    }
    if any(&["medium-hard", "medium hard", "mediumhard"]) {
        return Stand::Round(0.75);
    }
    if whole(&["hard", "pen", "solid", "round"]) && !any(&["soft", "ink", "rect", "glow"]) {
        return Stand::Round(1.0);
    }
    if any(&["medium"]) {
        return Stand::Round(0.5);
    }
    if any(&["soft", "air", "blur", "glow"]) {
        return Stand::Ours(textures::SOFT_ROUND);
    }
    let table: &[(&[&str], &str)] = &[
        // the media first: their names often say grain or noise as well
        (&["charcoal", "conte", "graphite", "pencil"], "tooncraft.texture.shape.charcoal"),
        (&["chalk", "pastel", "crayon"], "tooncraft.texture.shape.chalk"),
        (&["scribble"], textures::SCRIBBLE_BALL),
        (&["star", "sparkle", "glint", "flare", "twinkle"], "tooncraft.texture.shape.star"),
        (&["leaf", "foliage", "tree", "petal", "flower"], "tooncraft.texture.shape.leaf"),
        (&["pebble", "rocks", "stone", "limestone"], textures::PEBBLE),
        (&["spray", "mist", "aero"], "tooncraft.texture.shape.mist"),
        (&["speckle", "dots", "noise", "grain", "grit", "sand"], "tooncraft.texture.shape.speckle"),
        (&["splat", "flick", "spatter", "drip"], "tooncraft.texture.shape.splatter"),
        (&["bristle", "fan", "hair", "fur"], "tooncraft.texture.shape.bristles"),
        (&["flat", "chisel"], "tooncraft.texture.shape.flat_tip"),
        (&["dry", "streak", "scrape"], textures::DRY_SCRUB),
        (&["wax", "oil", "acrylic", "gouache", "paint", "dab", "chunk", "rough"], textures::WAX_BLOB),
        (&["water", "wash", "stain", "blot", "blob", "bleed", "ink"], textures::WASH_BLOB),
        (&["swirl", "wind", "hook"], textures::SWIRL),
        (&["square", "pixel", "block", "box", "rect", "brick"], "tooncraft.texture.shape.square"),
    ];
    table
        .iter()
        .find(|(words, _)| words.iter().any(|w| says(&n, w)))
        .map_or(Stand::Round(1.0), |(_, id)| Stand::Ours(id))
}

/// Our grain nearest a stock grain's name (none: plain).
fn stock_grain(name: &str) -> &'static str {
    let n = name.to_lowercase();
    let table: &[(&[&str], &str)] = &[
        (&["canvas", "weave", "burlap", "cloth", "fabric", "linen", "denim"], textures::FINE_WEAVE),
        (&["basket"], textures::BASKET_WEAVE),
        (&["gauze", "mesh", "grid"], textures::GAUZE),
        (&["halftone", "dot"], textures::DOT_GRID),
        (&["hatch", "line", "stripe"], "tooncraft.texture.grain.hatching"),
        (&["stipple"], "tooncraft.texture.grain.stipple"),
        (&["cloud", "smoke", "fog", "wash", "water", "wet", "marble"], "tooncraft.texture.grain.clouds"),
        (&["sponge", "cell", "organic"], "tooncraft.texture.grain.sponge"),
        (&["fibre", "fiber", "straw", "hair"], textures::FIBRE_MAT),
        (&["flake", "rust", "bark", "grunge", "dirt", "dust"], textures::FLAKES),
        (&["speckle", "spray", "sand", "grit"], textures::DARK_SPECKLE),
        (&["noise", "static"], textures::FINE_NOISE),
        (&["cold", "watercolour", "watercolor"], textures::COLD_PRESS),
        (&["rag", "mottle", "worn", "dirty"], textures::MOTTLED_PAPER),
        (&["charcoal", "chalk", "pastel", "rough", "coarse", "concrete", "stone", "rock"], textures::RAG_PAPER),
        (&["paper", "sketch", "pencil", "cardboard"], textures::SKETCH_PAPER),
        (&["checker"], textures::CHECKER),
    ];
    table
        .iter()
        .find(|(words, _)| words.iter().any(|w| n.contains(w)))
        .map_or("tooncraft.texture.grain.paper", |(_, id)| *id)
}

/// The size of a brush in canvas pixels as ours lays it, for each 1 of the file's size: the stamp's
/// square, or for a round tip the share of it their round covers, as our round's disc covers its
/// own share.
fn size_unit(round: bool) -> f32 {
    if round { PIXELS_PER_SIZE * THEIR_ROUND_SHARE / abr::ROUND_DISC as f32 } else { PIXELS_PER_SIZE }
}

/// What the sizes read give the rest: the size the brush starts at (canvas pixels) and whether its
/// tip is a round one.
#[derive(Clone, Copy)]
struct Sizes {
    start: f32,
    round: bool,
}

/// The file's spacing (`plotSpacing`), 0 when it has none.
fn file_spacing(f: &Fields<'_>) -> f32 {
    f.or("plotSpacing", 0.0).max(0.0)
}

/// Gives `b` the file's least, greatest and starting sizes.
fn settle_sizes(b: &mut BrushSettings, f: &Fields<'_>, round: bool) -> Sizes {
    let unit = size_unit(round);
    // a brush spaced closer than roomy may be only so big
    let spacing = file_spacing(f);
    let most_units =
        if spacing <= 0.0 { 1.0 } else { 1.0 + (MOST_SIZE_UNITS - 1.0) * (spacing / ROOMY_SPACING).min(1.0) };
    let max_units = f.or("maxSize", 1.0).max(0.0).min(most_units);
    let max = (max_units * unit).clamp(1.0, 5000.0);
    let min = f.num("minSize").map_or(1.0, |m| (m.max(0.0) * unit).clamp(1.0, max));
    Setting::MaxSize.set(b, max);
    Setting::MinSize.set(b, min.min(b.max_size));
    // where the size slider starts: as the file's painting size says, else its preview size
    let start = f.num("paintSize").or_else(|| f.num("previewSize")).unwrap_or(0.3).clamp(0.0, 1.0);
    Setting::DefaultSize.set(b, start);
    Sizes { start: b.size_px(start), round }
}

/// Gives `b` the spacing that lays its stamps as far apart on the canvas as the file's do, at the
/// size it starts at (where pressure takes the size down, at the size a pen half pressed draws:
/// their gaps keep a half pixel more that ours scale down with the size, so lighter and harder
/// presses come out about as far either side).
fn settle_spacing(b: &mut BrushSettings, f: &Fields<'_>, sizes: Sizes) {
    let v = file_spacing(f);
    // the older spacing (version 0, a file of a dual brush from before there was a version) puts
    // stamps 1/√2 as far
    let version = f.num("plotSpacingVersion").unwrap_or(if f.num("dualBlendMode").is_some() { 0.0 } else { 1.0 });
    let stride = if version < 0.5 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
    let roundness = f.or("shapeRoundness", 1.0).clamp(0.05, 1.0);
    let pressed = 1.0 - b.size_pressure.max(0.0) / 2.0;
    let ours = (sizes.start * pressed).max(b.min_size).max(1.0);
    let square = square_of(ours, sizes.round);
    let spacing = SPACING_FLOOR + SPACING_PER_FILE * v;
    let step = (spacing * square * SPACED_SQUARE * roundness * stride + 0.5 + v).max(0.25);
    Setting::Spacing.set(b, step / ours);
}

/// Their stamp's square, for one of ours `ours` pixels across.
fn square_of(ours: f32, round: bool) -> f32 {
    if round { ours * abr::ROUND_DISC as f32 / THEIR_ROUND_SHARE } else { ours }
}

/// Gives `b` where its stamps go and how they turn: the jitter as our scatter, the stamp count,
/// rotation, flips.
fn settle_placement(b: &mut BrushSettings, f: &Fields<'_>, sizes: Sizes) {
    // the jitter moves a stamp up to the file's value times half its square's diagonal, and a
    // pixel, across (and along) the stroke; our scatter moves it up to half its size times the
    // scatter: as far at the size the brush starts at
    let lateral = f.or("plotJitter", 0.0).max(0.0);
    let linear = f.num("plotJitterLongitudinal").unwrap_or(lateral).max(0.0);
    let reach = lateral.max(linear);
    if reach > 0.0 {
        let ours = sizes.start.max(1.0);
        let theirs = reach * square_of(ours, sizes.round) * JITTER_REACH + 1.0;
        Setting::Scatter.set(b, theirs / (ours / 2.0));
        // along as well as across when the jitter goes nearly as far both ways
        b.scatter_all_directions = (linear >= 0.5 * lateral && lateral >= 0.5 * linear) || lateral <= 0.0;
    }
    // stamps at each place: one more than fifteen times the file's count
    if let Some(v) = f.num("shapeCount") {
        Setting::StampCount.set(b, ((v * 15.0).floor() + 1.0).clamp(1.0, 16.0));
    }
    Setting::StampCountJitter.set(b, f.or("shapeCountJitter", 0.0));
    // rotation: their scatter turns each stamp at random, a whole turn's spread at 1
    Setting::RotationJitter.set(b, f.or("shapeScatter", 0.0).clamp(0.0, 1.0));
    b.random_base_rotation = f.flag("shapeRandomise");
    let follow = f.or("shapeRotation", 0.0).clamp(-1.0, 1.0);
    let azimuth = f.flag("shapeAzimuth") || f.flag("shapeRoll");
    if follow > 0.0 {
        Setting::RotationBehaviour.set(b, follow);
    } else if azimuth {
        // following the pen's lean rather than the stroke
        Setting::RotationBehaviour.set(b, -1.0);
    }
    // the shape's own angle, with the shape editor's turn of its picture
    let turn = match f.num("shapeOrientation").map_or(1, |n| n.round() as i32) {
        2 => std::f32::consts::PI,
        3 => std::f32::consts::FRAC_PI_2,
        4 => -std::f32::consts::FRAC_PI_2,
        _ => 0.0,
    };
    let angle = f.or("shapeAngle", 0.0) + turn;
    Setting::BaseRotation.set(b, angle.rem_euclid(std::f32::consts::TAU));
}

/// The rendering mode's index among the six (light, uniform, intense and heavy glaze, uniform and
/// intense blending) by the file's switches, or older files' keys.
fn rendering(f: &Fields<'_>) -> usize {
    const MODES: [(bool, bool, bool); 6] = [
        (false, true, false),
        (false, true, true),
        (false, false, false),
        (false, false, true),
        (true, false, true),
        (true, false, false),
    ];
    let mut switches =
        (f.flag("renderingRecursiveMixing"), f.flag("renderingMaxTransfer"), f.flag("renderingModulatedTransfer"));
    match f.num("dynamicsRenderType").or_else(|| f.num("dynamicsGlazeType")).map(|t| t.round() as i64) {
        Some(1) => switches = (false, false, false),
        Some(2) => switches = (false, true, false),
        Some(0 | 3) => switches = (true, false, false),
        Some(_) => {}
        None => {
            if let Some(glazed) = f.num("dynamicsGlaze").map(|g| g >= 0.5) {
                switches = if glazed { (false, false, false) } else { (true, false, false) };
            }
        }
    }
    MODES.iter().position(|&m| m == switches).unwrap_or(2)
}

/// How much of a control the pressure curve `curve` (after the overall one) leaves at each
/// pressure, folded into our straight control's weight with the file's amount `amount`.
fn pressure_weight(amount: f32, overall: Option<&Curve>, curve: Option<&Curve>) -> f32 {
    if amount == 0.0 {
        return 0.0;
    }
    let through = |p: f32| {
        let p = overall.map_or(p, |c| c.at(p)).clamp(0.0, 1.0);
        curve.map_or(p, |c| c.at(p)).clamp(0.0, 1.0)
    };
    (amount.abs() * Curve::weight_for(through)).clamp(0.0, 1.0) * amount.signum()
}

/// Gives `b` how much it paints: flow and opacity (their per-stamp opacity, and a glaze's stroke
/// that doesn't build past it), with their pressure, tilt, speed and jitter controls; size
/// dynamics; the blend mode.
fn settle_paint(b: &mut BrushSettings, f: &Fields<'_>, sizes: Sizes) {
    let overall = f.curve("dynamicsPressureOverall");
    let flow = f.or("dynamicsGlazedFlow", 1.0).clamp(0.0, 1.0);
    let most = f.num("maxOpacity").unwrap_or(1.0).clamp(0.0, 1.0).max(0.01);
    let least = f.or("minOpacity", 0.0).clamp(0.0, most);
    // their stamp lays the flow through the opacity range, to a power
    let stamp = (least + (most - least) * flow).powf(FLOW_POWER).clamp(0.0, 1.0);
    let glaze = rendering(f) <= 1;
    if glaze && stamp < 0.999 {
        // a light or uniform glaze keeps the strongest stamp: ours lays whole stamps held to an
        // opacity that, laid at that opacity again, gives theirs
        Setting::Flow.set(b, 1.0);
        let held = (stamp * most).sqrt().clamp(0.01, 1.0);
        Setting::MaxOpacity.set(b, held);
        Setting::MinOpacity.set(b, held * least / most);
    } else {
        Setting::Flow.set(b, stamp.max(0.01));
        Setting::MaxOpacity.set(b, most);
        Setting::MinOpacity.set(b, least);
    }
    let size_curve = f.curve("dynamicsPressureSizeCurve");
    let opacity_curve = f.curve("dynamicsPressureOpacityCurve");
    // their pressure takes the size down to the least size, ours towards nothing (then held at the
    // least): as far down at the size the brush starts at
    let size_weight = pressure_weight(f.or("dynamicsPressureSize", 0.0), overall.as_ref(), size_curve.as_ref());
    let floor = if size_weight > 0.0 { 1.0 - b.min_size / sizes.start.max(1.0) } else { 1.0 };
    Setting::SizePressure.set(b, size_weight * floor.clamp(0.0, 1.0));
    Setting::OpacityPressure
        .set(b, pressure_weight(f.or("dynamicsPressureOpacity", 0.0), overall.as_ref(), opacity_curve.as_ref()));
    Setting::FlowPressure.set(b, pressure_weight(f.or("dynamicsPressureOpacityTransfer", 0.0), overall.as_ref(), None));
    Setting::SizeJitter.set(b, f.or("dynamicsJitterSize", 0.0));
    Setting::FlowJitter.set(b, f.or("dynamicsJitterOpacity", 0.0));
    Setting::SizeSpeed.set(b, f.or("dynamicsSpeedSize", 0.0));
    Setting::FlowSpeed.set(b, f.or("dynamicsSpeedOpacity", 0.0));
    Setting::FlowTilt.set(b, f.or("dynamicsTiltOpacity", 0.0));
    Setting::SizeTilt.set(b, f.or("dynamicsTiltSize", 0.0));
    Setting::GradationTilt.set(b, f.or("dynamicsTiltGradation", 0.0));
    // the bleed's file value is its control to the power 2.2
    Setting::BleedTilt.set(b, f.or("dynamicsTiltBleed", 0.0).max(0.0).powf(1.0 / 2.2));
    b.size_compression = f.or("dynamicsTiltCompression", 1.0) >= 0.5 && b.size_tilt > 0.0;
    // the angle tilt starts to count from (a share of a quarter turn)
    Setting::TiltThreshold.set(b, f.or("dynamicsTiltAngle", 0.1).clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2);
    // blend modes by the files' numbers: the newest key first; behind as drawing behind
    if let Some(n) = ["extendedBlend2", "extendedBlend", "blendMode"].iter().find_map(|k| f.num(k)) {
        match n.round() as i64 {
            BEHIND => b.draw_behind = true,
            n => b.blend_mode = blend_of(n),
        }
    }
    b.gamma_correct = f.flag("blendGammaCorrect");
}

/// Gives `b` the fall-off: theirs fades the stroke by the cube root of its length, gone by 33 px
/// over the amount cubed; ours runs the paint out stamp by stamp: as much as fades theirs halfway
/// as far along at the size the brush starts at.
fn settle_fall_off(b: &mut BrushSettings, f: &Fields<'_>) {
    let falloff = f.or("dynamicsFalloff", 0.0).clamp(0.0, 1.0);
    if falloff > 0.0 {
        let half_way = 33.0 * (0.5 / falloff).powi(3);
        let step = (b.spacing * b.size_px(b.default_size)).max(1.0);
        Setting::FallOff.set(b, fall_off_for(half_way / step));
    }
}

/// Behind, as brush files number blend modes.
const BEHIND: i64 = 18;

/// Our blend mode for a blend mode's number in a brush file (Normal for one we don't have).
fn blend_of(n: i64) -> BlendMode {
    match n {
        1 => BlendMode::Multiply,
        2 => BlendMode::Screen,
        3 => BlendMode::Add,
        4 => BlendMode::Lighten,
        5 => BlendMode::Exclusion,
        6 => BlendMode::Difference,
        7 => BlendMode::Subtract,
        8 => BlendMode::LinearBurn,
        9 => BlendMode::ColorDodge,
        10 => BlendMode::ColorBurn,
        11 => BlendMode::Overlay,
        12 => BlendMode::HardLight,
        13 => BlendMode::Color,
        14 => BlendMode::Luminosity,
        15 => BlendMode::Hue,
        16 => BlendMode::Saturation,
        17 => BlendMode::SoftLight,
        20 => BlendMode::HardMix,
        21 => BlendMode::VividLight,
        22 => BlendMode::LinearLight,
        23 => BlendMode::PinLight,
        24 => BlendMode::LighterColor,
        25 => BlendMode::DarkerColor,
        26 => BlendMode::Divide,
        27 => BlendMode::Height,
        28 => BlendMode::LinearHeight,
        34 => BlendMode::Darken,
        _ => BlendMode::Normal,
    }
}

/// A grain's or a second brush's mode by the file's number: their own heights, the layers' modes,
/// Darken as older files number it (19), and Add (3), which a second brush once combined by, as
/// Normal.
fn blend_of_own(n: i64, add_is_normal: bool) -> BlendMode {
    match n {
        19 => BlendMode::Darken,
        3 if add_is_normal => BlendMode::Normal,
        n => blend_of(n),
    }
}

/// How a dual brush's second combines with the first.
fn dual_blend(f: &Fields<'_>) -> BlendMode {
    ["dualBlendModeExtended", "dualBlendMode"]
        .iter()
        .find_map(|k| f.num(k))
        .map_or(BlendMode::Normal, |n| blend_of_own(n.round() as i64, true))
}

/// Our fall-off that brings a stamp's flow to half after `stamps` stamps at full opacity (the paint
/// down to a tenth: each stamp keeps 1 − φ·(0.001 + 0.008·φ) of it).
pub fn fall_off_for(stamps: f32) -> f32 {
    if !stamps.is_finite() || stamps <= 0.0 {
        return 1.0;
    }
    // the drain a stamp that gets there takes
    let drain = 1.0 - (0.1f32.ln() / stamps).exp();
    // φ·(0.001 + 0.008·φ) = drain
    let phi = (-0.001 + (0.001f32 * 0.001 + 4.0 * 0.008 * drain).sqrt()) / (2.0 * 0.008);
    phi.clamp(0.0, 1.0)
}

/// Gives `b` the file's grain: its own picture (turned as its editor turned it) or ours nearest
/// the one it names, where it sits (on the whole stroke, fixed to the canvas, or with each stamp)
/// and its tile on the canvas, its depth, brightness, contrast and blend.
fn settle_grain(
    b: &mut BrushSettings,
    f: &Fields<'_>,
    grain: &Picture,
    decode: Decode<'_>,
    pictures: &mut Pictures<'_>,
    sizes: Sizes,
) {
    // the grain's own key first; a file with only the older one and a grain fixed to the canvas
    // had that grain a quarter turn round and not inverted
    let texturized = f.num("textureApplication").is_some_and(|v| v.round() as i64 == 1);
    let older = f.num("grainOrientation").is_none() && f.num("textureOrientation").is_some() && texturized;
    let orientation = f.num("grainOrientation").or_else(|| f.num("textureOrientation")).map_or(1, |n| n.round() as i32);
    let orientation = if older {
        match orientation {
            1 => 3,
            2 => 4,
            3 => 2,
            _ => 1,
        }
    } else {
        orientation
    };
    // quarter turns clockwise: a half turn, then a quarter one way and the other
    let quarters = match orientation {
        2 => 2,
        3 => 3,
        4 => 1,
        _ => 0,
    };
    let own = match grain {
        Picture::Own(bytes) => decode(bytes).map(|p| (p.width, p.height, grey_of(&p, true))),
        _ => None,
    };
    // the picture's own width (its tile goes by it) and the width it is kept at
    let mut widths = None;
    match own {
        Some((w, h, grey)) => {
            let (tw, th, grey) = turned(w, h, &grey, quarters);
            if let Some((id, kept)) = pictures.add(TextureKind::Grain, "", tw, th, grey) {
                b.grain = id;
                widths = Some((tw as f32, kept as f32));
            }
        }
        None => {
            if let Picture::Stock(name) = grain {
                b.grain = stock_grain(name).to_owned();
                widths = textures::find(&b.grain).map(|t| (t.tile() as f32, t.tile() as f32));
            }
        }
    }
    let Some((own_width, kept_width)) = widths else {
        b.grain = PLAIN_GRAIN.to_owned();
        return;
    };
    b.grain_inverted = f.flag("textureInverted") && !older;
    let scale = f.or("textureScale", 1.0).max(0.0);
    let start = sizes.start.max(1.0);
    if texturized {
        // fixed to the canvas over the whole stroke: their tile is the picture's width times the
        // scale over √2; ours the kept width times our scale
        b.grain_mode = GrainMode::PerStroke;
        Setting::GrainScale.set(b, own_width * scale / std::f32::consts::SQRT_2 / kept_width);
        b.grain_movement = 1.0;
    } else {
        // with each stamp: their tile follows the stamp's size (the stamp's diagonal times the
        // scale) or, zoomed, stays as the scale says, in between by the zoom; it rolls with the
        // canvas as far as the movement says
        b.grain_mode = GrainMode::PerStamp;
        let zoom = f.or("textureZoom", 0.0).clamp(0.0, 1.0);
        let follow = std::f32::consts::FRAC_1_SQRT_2 / scale.max(1.0 / 32.0);
        let cropped = start / (CROPPED_GRAIN_TILE * scale).max(CROPPED_GRAIN_TILE / 32.0 / 128.0);
        let tile = (start / (follow * (1.0 - zoom) + cropped * zoom)).max(1.0);
        let movement = f.or("textureMovement", 0.0).clamp(0.0, 1.0);
        b.grain_movement = movement;
        // ours: fixed to the canvas the kept picture's width times the scale, fixed to the stamp
        // its size times the scale; the scale by the part that counts most
        let ours = if movement >= 0.5 { tile / kept_width } else { tile / start };
        Setting::GrainScale.set(b, ours);
    }
    Setting::GrainDepth.set(b, f.or("grainDepth", 1.0));
    Setting::GrainDepthJitter.set(b, f.or("grainDepthJitter", 0.0));
    Setting::GrainBrightness.set(b, f.or("textureBrightness", 0.0));
    Setting::GrainContrast.set(b, f.or("textureContrast", 0.0));
    if let Some(n) = ["grainBlendModeExtended", "grainBlendMode"].iter().find_map(|k| f.num(k)) {
        b.grain_blend_mode = blend_of_own(n.round() as i64, false);
    }
}

/// Gives `b` the rest: smoothing, the wet mix and colour dynamics.
fn settle_rest(b: &mut BrushSettings, f: &Fields<'_>) {
    let smoothing = f.or("plotSmoothing", 0.0).max(f.or("plotMovingAverageStabilization", 0.0));
    Setting::Smoothing.set(b, smoothing);
    // the wet mix: once it has water (dilution) it mixes with what is under it; more water keeps
    // less of the paint it carries
    let dilution = f.or("dynamicsMix", 0.0).clamp(0.0, 1.0);
    if dilution > 0.0 {
        Setting::Wetness.set(b, (1.0 - dilution).max(0.05));
        Setting::Load.set(b, f.or("dynamicsLoad", 1.0));
        Setting::Attack.set(b, f.or("dynamicsPressureMix", 0.0));
        Setting::WetnessJitter.set(b, f.or("dynamicsWetnessJitter", 0.0));
    }
    // colour jitter stamp by stamp, and the secondary colour by jitter and by pressure
    Setting::HueJitter.set(b, f.or("dynamicsJitterHue", 0.0));
    Setting::SaturationJitter.set(b, f.or("dynamicsJitterSaturation", 0.0));
    Setting::BrightnessJitter.set(b, f.or("dynamicsJitterLightness", 0.0));
    Setting::ColourJitter.set(b, f.or("jitterSecondary", 0.0));
    Setting::ColourPressure.set(b, f.or("dynamicsPressureSecondaryColor", 0.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stand_ins_go_by_the_names_words() {
        assert!(matches!(stock_shape("Hard Round"), Stand::Round(h) if h == 1.0));
        assert!(matches!(stock_shape("medium hard"), Stand::Round(h) if h == 0.75));
        assert!(matches!(stock_shape("Soft Airbrush"), Stand::Ours(id) if id == textures::SOFT_ROUND));
        assert!(matches!(stock_shape("Penguin feather"), Stand::Round(_)));
        assert!(matches!(stock_shape("Chalk Grain 2"), Stand::Ours(id) if id.ends_with("chalk")));
        assert_eq!(stock_grain("Rough Canvas"), textures::FINE_WEAVE);
        assert_eq!(stock_grain("Something Else"), "tooncraft.texture.grain.paper");
    }

    #[test]
    fn the_fall_off_halves_the_flow_where_asked() {
        for stamps in [60.0f32, 255.0, 400.0, 5000.0] {
            let phi = fall_off_for(stamps);
            let keep = 1.0 - phi * (0.001 + 0.008 * phi);
            if phi < 1.0 {
                // the load at a tenth after that many stamps
                assert!((keep.powf(stamps) - 0.1).abs() < 0.01, "{stamps}: {phi}");
            }
        }
        // sooner than ours can: all of it
        assert_eq!(fall_off_for(10.0), 1.0);
        assert_eq!(fall_off_for(0.0), 1.0);
    }
}
