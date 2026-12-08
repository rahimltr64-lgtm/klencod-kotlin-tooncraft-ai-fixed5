//! `.gbr` brushes, `.gih` pipes, `.vbr` generated brushes and `.pat` patterns. A brush (versions 1
//! to 3) is a header, its name and its picture: grey (how much each pixel paints) or RGBA (its
//! alpha paints). A pipe is a name line, a line of its parameters and its brushes one after another
//! (an animated brush: ours lays one shape, so a pipe is its first brush that paints). A generated
//! brush is text: a shape, its spacing, radius, points, hardness, aspect and angle. A pattern (a
//! `.kpp` preset's texture) is a header, its name and its pixels.
//!
//! Mapped onto ours: the picture as the shape, the spacing exactly (both a share of the stamp's
//! size), the brush's own size as the size it starts at; a generated brush's shape drawn as it
//! falls off (a plain circle as our round at the hardness that paints half as far out), its angle as
//! the base rotation.

use super::Pictures;
use crate::brush::textures::TextureKind;
use crate::brush::{BrushSettings, Setting, abr};

/// The largest tip side read, pixels.
const MOST_SIDE: u32 = 5000;
/// The most brushes of a pipe looked through for one that paints.
const MOST_IN_PIPE: usize = 256;
/// The side a generated brush's drawn tip is made at, pixels.
const DRAWN_SIDE: usize = 256;
/// The most points a generated brush is drawn with.
const MOST_SPIKES: u32 = 20;
/// A brush's magic word (versions 2 and 3), and a generated brush's first line.
pub const MAGIC: &[u8; 4] = b"\x47\x49\x4d\x50";
pub const GENERATED_MAGIC: &str = "\x47\x49\x4d\x50-VBR";

/// A tip: its name, its spacing (a share of its size) if it says one, and its grey values (white
/// paints), `width` × `height`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tip {
    pub name: String,
    pub spacing: Option<f32>,
    pub width: u32,
    pub height: u32,
    pub grey: Vec<u8>,
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..at.checked_add(4)?).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes)
}

/// Whether `bytes` starts with a brush.
pub fn is_brush(bytes: &[u8]) -> bool {
    brush(bytes, false).is_some()
}

/// Whether `bytes` is a pipe (its first brush read).
pub fn is_pipe(bytes: &[u8]) -> bool {
    pipe_brushes(bytes, false).is_some_and(|mut b| b.next().is_some())
}

/// The first tip in a brush or pipe file that paints anything (an animated pipe may start blank),
/// else its first; none if it is neither. A brush in colour paints by its alpha, or as a mask if
/// `masked` (its dark and opaque parts paint).
pub fn read_first(bytes: &[u8], masked: bool) -> Option<Tip> {
    if let Some((tip, _)) = brush(bytes, masked) {
        return Some(tip);
    }
    let mut first = None;
    for tip in pipe_brushes(bytes, masked)?.take(MOST_IN_PIPE) {
        if tip.grey.iter().any(|&v| v > 0) {
            return Some(tip);
        }
        first.get_or_insert(tip);
    }
    first
}

/// A pattern (`.pat`) as grey, each pixel its lightness times its alpha; none if it isn't one.
pub fn read_pattern(bytes: &[u8]) -> Option<Tip> {
    let header = word(bytes, 0)? as usize;
    let (version, width, height, depth) = (word(bytes, 4)?, word(bytes, 8)?, word(bytes, 12)?, word(bytes, 16)?);
    if version != 1 || bytes.get(20..24)? != b"GPAT" || header < 24 {
        return None;
    }
    if width == 0 || height == 0 || width > MOST_SIDE || height > MOST_SIDE || !(1..=4).contains(&depth) {
        return None;
    }
    let name = text_of(bytes.get(24..header)?);
    let depth = depth as usize;
    let image = bytes.get(header..header.checked_add(width as usize * height as usize * depth)?)?;
    let grey = image
        .chunks_exact(depth)
        .map(|px| {
            let get = |k: usize| u32::from(px.get(k).copied().unwrap_or(0));
            let (grey, alpha) = match depth {
                1 => (get(0), 255),
                2 => (get(0), get(1)),
                3 => ((get(0) * 299 + get(1) * 587 + get(2) * 114) / 1000, 255),
                _ => ((get(0) * 299 + get(1) * 587 + get(2) * 114) / 1000, get(3)),
            };
            (grey * alpha / 255) as u8
        })
        .collect();
    Some(Tip { name, spacing: None, width, height, grey })
}

/// A name as these files keep it: up to its first zero, trimmed.
fn text_of(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw.split(|&b| b == 0).next().unwrap_or_default()).trim().to_owned()
}

/// A brush at the start of `bytes`, and how many bytes it takes.
fn brush(bytes: &[u8], masked: bool) -> Option<(Tip, usize)> {
    let header = word(bytes, 0)? as usize;
    let version = word(bytes, 4)?;
    let (width, height, depth) = (word(bytes, 8)?, word(bytes, 12)?, word(bytes, 16)?);
    // versions 2 and 3 have the magic word and the spacing (per cent of the size) after the depth
    let spacing = match version {
        1 if header >= 20 => None,
        2 | 3 if header >= 28 && bytes.get(20..24)? == MAGIC => Some(word(bytes, 24)? as f32 / 100.0),
        _ => return None,
    };
    if width == 0 || height == 0 || width > MOST_SIDE || height > MOST_SIDE || !(depth == 1 || depth == 4) {
        return None;
    }
    let fixed = if version == 1 { 20 } else { 28 };
    let name = text_of(bytes.get(fixed..header)?);
    let size = (width as usize).checked_mul(height as usize)?.checked_mul(depth as usize)?;
    let image = bytes.get(header..header.checked_add(size)?)?;
    let grey = match (depth, masked) {
        (1, _) => image.to_vec(),
        (_, false) => image.iter().skip(3).step_by(4).copied().collect(),
        (_, true) => image
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| {
                let [r, g, b, a] = px.map(u32::from);
                let grey = (11 * r + 16 * g + 5 * b) / 32;
                ((255 - grey.min(255)) * a / 255) as u8
            })
            .collect(),
    };
    Some((Tip { name, spacing: spacing.filter(|s| *s > 0.0), width, height, grey }, header + size))
}

/// A pipe's brushes, each read as it is come to; none if it isn't one.
fn pipe_brushes(bytes: &[u8], masked: bool) -> Option<impl Iterator<Item = Tip> + '_> {
    let first = bytes.iter().take(4096).position(|&b| b == b'\n')?;
    let rest = bytes.get(first + 1..)?;
    let second = first + 1 + rest.iter().take(4096).position(|&b| b == b'\n')?;
    let name = String::from_utf8_lossy(bytes.get(..first)?).trim().to_owned();
    let line = String::from_utf8_lossy(bytes.get(first + 1..second)?).into_owned();
    let count: usize = line.split_whitespace().next()?.parse().ok()?;
    let (mut at, mut n) = (second + 1, 0);
    // the first must be a brush for this to be a pipe
    brush(bytes.get(at..)?, masked)?;
    Some(std::iter::from_fn(move || {
        if n >= count {
            return None;
        }
        let (mut tip, used) = brush(bytes.get(at..)?, masked)?;
        (n, at) = (n + 1, at + used);
        // the pipe's name
        tip.name = name.clone();
        Some(tip)
    }))
}

/// A generated brush (`.vbr`).
#[derive(Clone, Debug, PartialEq)]
pub struct Generated {
    pub name: String,
    pub shape: GeneratedShape,
    /// Space between stamps as a share of the size.
    pub spacing: f32,
    /// Its radius, pixels.
    pub radius: f32,
    /// The edge, 0 soft to 1 hard.
    pub hardness: f32,
    /// How many times wider than tall it is (1 to 20); with more than two points, how sharp they
    /// are.
    pub aspect: f32,
    /// Its angle, radians.
    pub angle: f32,
    /// How many points it has around: two is the plain shape, more a star of the shape.
    pub spikes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneratedShape {
    Circle,
    Square,
    Diamond,
}

/// The generated brush in `bytes`; none if it isn't one. Version 1.0 is a circle (its spacing,
/// radius, hardness, aspect and angle a line each); 1.5 names its shape first and has the number of
/// points after the radius.
pub fn read_generated(bytes: &[u8]) -> Option<Generated> {
    let text = String::from_utf8_lossy(bytes.get(..bytes.len().min(4096))?);
    let mut lines = text.lines().map(str::trim);
    if lines.next()? != GENERATED_MAGIC {
        return None;
    }
    let version = lines.next()?;
    let name = lines.next()?.to_owned();
    let number = |line: Option<&str>| line?.parse::<f32>().ok().filter(|v| v.is_finite());
    let shape = match version {
        "1.0" => GeneratedShape::Circle,
        "1.5" => match lines.next()? {
            "circle" => GeneratedShape::Circle,
            "square" => GeneratedShape::Square,
            "diamond" => GeneratedShape::Diamond,
            _ => return None,
        },
        _ => return None,
    };
    let spacing = number(lines.next())?;
    let radius = number(lines.next())?;
    let spikes = if version == "1.5" { number(lines.next())? } else { 2.0 };
    let (hardness, aspect, angle) = (number(lines.next())?, number(lines.next())?, number(lines.next())?);
    Some(Generated {
        name,
        shape,
        spacing: (spacing / 100.0).max(0.0),
        radius: radius.clamp(0.5, 2500.0),
        hardness: hardness.clamp(0.0, 1.0),
        aspect: aspect.clamp(1.0, 20.0),
        angle: angle.to_radians(),
        spikes: (spikes.round().clamp(2.0, MOST_SPIKES as f32)) as u32,
    })
}

/// A generated brush's tip drawn as it falls off ([`generated_falloff`]); none for a plain circle,
/// which our round stands in for. Each of its `spikes` slices around is the same shape: a point's
/// angle folded into the first half slice, its distance up from the slice's middle taken `aspect`
/// times. Two points is the plain shape `aspect` times as wide as tall; more make a star.
pub fn generated_tip(g: &Generated) -> Option<Tip> {
    let reach: fn(f32, f32) -> f32 = match g.shape {
        GeneratedShape::Circle if g.spikes == 2 && g.aspect <= 1.0001 => return None,
        GeneratedShape::Circle => f32::hypot,
        GeneratedShape::Square => f32::max,
        GeneratedShape::Diamond => |x, y| x + y,
    };
    let squeeze = if g.spikes == 2 { g.aspect } else { 1.0 };
    let (w, h) = (DRAWN_SIDE, ((DRAWN_SIDE as f32 / squeeze).round() as usize).max(1));
    let slice = std::f32::consts::TAU / g.spikes as f32;
    let mut grey = Vec::with_capacity(w * h);
    for y in 0..h {
        let py = ((y as f32 + 0.5) / h as f32 * 2.0 - 1.0) / squeeze;
        for x in 0..w {
            let px = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let folded = py.atan2(px).rem_euclid(slice);
            let folded = folded.min(slice - folded);
            let r = px.hypot(py);
            let d = reach(r * folded.cos(), r * folded.sin() * g.aspect);
            grey.push((generated_falloff(d, g.hardness) * 255.0).round() as u8);
        }
    }
    Some(Tip { name: g.name.clone(), spacing: Some(g.spacing), width: w as u32, height: h as u32, grey })
}

/// How much a generated brush paints `t` of the way out (1 its edge, none past it): an S from all
/// of it to none, `1 - 2f²` to the half and `2(1-f)²` after, of `t` raised to `0.4 / (1 - hardness)`.
pub fn generated_falloff(t: f32, hardness: f32) -> f32 {
    if t >= 1.0 {
        return 0.0;
    }
    let soft = 1.0 - hardness.clamp(0.0, 1.0);
    let f = if soft < 4e-7 { 0.0 } else { t.max(0.0).powf(0.4 / soft) };
    if f < 0.5 { 1.0 - 2.0 * f * f } else { 2.0 * (1.0 - f) * (1.0 - f) }
}

/// How far out a generated brush of `hardness` paints half.
pub fn generated_half(hardness: f32) -> f32 {
    0.5f32.powf((1.0 - hardness.clamp(0.0, 1.0)) / 0.4)
}

/// A brush of tip `t`: its picture as the shape, its spacing, and its own size as the size it
/// starts at (a picture `t.width` × `t.height` is drawn on a square of its longer side).
pub fn tip_brush(t: &Tip, pictures: &mut Pictures<'_>) -> Option<BrushSettings> {
    let (id, _) = pictures.add(TextureKind::Shape, "", t.width as usize, t.height as usize, t.grey.clone())?;
    let mut b = abr::import_base();
    b.name = t.name.clone();
    b.shape = id;
    if let Some(s) = t.spacing {
        Setting::Spacing.set(&mut b, s);
    }
    start_at(&mut b, t.width.max(t.height) as f32);
    Some(b)
}

/// Starts `b`'s size slider at `px` pixels, its greatest size grown to take it.
pub fn start_at(b: &mut BrushSettings, px: f32) {
    if !px.is_finite() || px <= 0.0 {
        return;
    }
    if px > b.max_size {
        Setting::MaxSize.set(b, (px * 2.0).ceil());
    }
    let at = b.slider_for_px(px);
    Setting::DefaultSize.set(b, at);
}

/// The brushes of a brush or pipe file: one (a pipe's first brush that paints).
pub fn read_brushes(bytes: &[u8], pictures: &mut Pictures<'_>) -> Vec<BrushSettings> {
    read_first(bytes, false).and_then(|t| tip_brush(&t, pictures)).into_iter().collect()
}

/// The brush of a generated brush file: its tip drawn, or our round at the hardness that paints
/// half as far out as its does; its spacing, angle and size.
pub fn read_generated_brush(bytes: &[u8], pictures: &mut Pictures<'_>) -> Option<BrushSettings> {
    let g = read_generated(bytes)?;
    let mut b = match generated_tip(&g) {
        Some(tip) => tip_brush(&tip, pictures)?,
        None => {
            let mut b = abr::import_base();
            // ours paints half halfway between its hardness and its edge
            b.shape = pictures.round((2.0 * generated_half(g.hardness) - 1.0).clamp(0.0, 1.0), 1.0);
            b
        }
    };
    b.name = g.name.clone();
    Setting::Spacing.set(&mut b, g.spacing);
    Setting::BaseRotation.set(&mut b, g.angle.rem_euclid(std::f32::consts::TAU));
    start_at(&mut b, 2.0 * g.radius);
    Some(b)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn gbr(version: u32, name: &str, width: u32, height: u32, depth: u32, spacing: u32) -> Vec<u8> {
        let fixed: u32 = if version == 1 { 20 } else { 28 };
        let header = fixed + name.len() as u32 + 1;
        let mut out = Vec::new();
        for v in [header, version, width, height, depth] {
            out.extend_from_slice(&v.to_be_bytes());
        }
        if version >= 2 {
            out.extend_from_slice(MAGIC);
            out.extend_from_slice(&spacing.to_be_bytes());
        }
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        for i in 0..width * height {
            if depth == 1 {
                out.push((i * 40) as u8);
            } else {
                out.extend_from_slice(&[255, 0, 0, (i * 40) as u8]);
            }
        }
        out
    }

    #[test]
    fn a_brush_reads_with_its_name_spacing_and_picture() {
        let t = read_first(&gbr(2, "Pencil", 3, 2, 1, 25), false).unwrap();
        assert_eq!((t.name.as_str(), t.spacing, t.width, t.height), ("Pencil", Some(0.25), 3, 2));
        assert_eq!(t.grey, [0, 40, 80, 120, 160, 200]);
        let t = read_first(&gbr(1, "Old", 2, 2, 4, 0), false).unwrap();
        assert_eq!((t.spacing, t.grey.as_slice()), (None, &[0, 40, 80, 120][..]));
        assert!(is_brush(&gbr(3, "New", 2, 2, 1, 10)));
    }

    #[test]
    fn a_pipe_is_its_first_brush_that_paints() {
        let blank = |name: &str| {
            let mut b = gbr(2, name, 3, 2, 1, 50);
            let len = b.len();
            b[len - 6..].fill(0);
            b
        };
        let mut file = b"Stars\n3 ncells:3 dim:1 sel0:random\n".to_vec();
        file.extend(blank("Empty"));
        file.extend(gbr(2, "Second", 3, 2, 1, 50));
        file.extend(gbr(2, "Third", 3, 2, 1, 50));
        assert!(is_pipe(&file) && !is_brush(&file));
        let t = read_first(&file, false).unwrap();
        assert_eq!((t.name.as_str(), t.grey[1]), ("Stars", 40));
        assert!(read_first(b"nothing\n1\n", false).is_none());
    }

    #[test]
    fn generated_brushes_read_and_draw() {
        let vbr = |rest: &str| format!("{GENERATED_MAGIC}\n{rest}").into_bytes();
        let g = read_generated(&vbr("1.5\nStar\ndiamond\n20.0\n25.0\n5\n0.5\n2.0\n30.0\n")).unwrap();
        assert_eq!((g.shape, g.spikes, g.spacing, g.radius), (GeneratedShape::Diamond, 5, 0.2, 25.0));
        let t = generated_tip(&g).unwrap();
        assert_eq!((t.width, t.height), (256, 256));
        let circle = read_generated(&vbr("1.0\nRound\n10\n5\n1.0\n1.0\n0\n")).unwrap();
        assert!(generated_tip(&circle).is_none());
        assert!((generated_falloff(0.0, 0.5) - 1.0).abs() < 1e-6);
        assert_eq!(generated_falloff(1.0, 0.5), 0.0);
        assert!(read_generated(&vbr("9.9\n")).is_none());
    }
}
