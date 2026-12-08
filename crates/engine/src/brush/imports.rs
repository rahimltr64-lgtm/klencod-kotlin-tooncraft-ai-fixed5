//! Brush files made for other painting apps, taken in as brushes of ours: `.abr` (see
//! [`super::abr`]), `.brush` and `.brushset` ([`dotbrush`]), `.kpp` presets and the `.bundle` files
//! that gather them ([`kpp`]), `.gbr` brushes, `.gih` pipes and `.vbr` generated brushes ([`gbr`]),
//! and `.sut` materials ([`sut`]: their tip pictures and settings, nothing in them decrypted).
//!
//! Each format's settings are mapped onto ours as closely as our brushes can draw them; what
//! carries over exactly, roughly or not at all is written out beside each reader. A file is told by
//! what it holds first, then by its name's ending. Every read is bounds-checked: a damaged file is
//! refused or read in part, never a panic.

use std::collections::HashMap;

use super::pack::PackTexture;
use super::textures::TextureKind;
use super::{BrushSettings, ROUND_SHAPE, abr};

pub mod dotbrush;
pub mod gbr;
pub mod keyed;
pub mod kpp;
pub mod sut;

#[cfg(test)]
mod stroke_tests;
#[cfg(test)]
mod tests;

/// A decoded picture: straight RGBA, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// How pictures in a file (PNG, JPEG) are decoded: the caller's decoder, none for one it can't.
pub type Decode<'a> = &'a dyn Fn(&[u8]) -> Option<Picture>;

/// The kinds of brush file read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Abr,
    Brush,
    BrushSet,
    Kpp,
    Bundle,
    Gbr,
    Gih,
    Vbr,
    Sut,
}

/// The endings of the files' names read here.
pub const ENDINGS: [&str; 10] = ["abr", "brush", "brushset", "kpp", "bundle", "gbr", "gih", "vbr", "sut", "sutg"];

/// Why a file couldn't be taken in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// It held no brush that could be read (or isn't a brush file).
    NoBrushes,
    /// A brush file of an old kind that isn't read.
    OldFormat,
}

/// What a file gave: the collection's name (the set's own, else the file's), its brushes in order
/// and the pictures they use, and the pictures it named but didn't hold (by name; ours stand in).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Imported {
    pub collection: String,
    pub brushes: Vec<BrushSettings>,
    pub textures: Vec<PackTexture>,
    pub missing: Vec<String>,
}

const PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const ZIP: [u8; 4] = [b'P', b'K', 3, 4];
const SQLITE: &[u8] = b"SQLite format 3\0";

/// The ending of `file_name`, in lower case ("" without one).
pub fn ending(file_name: &str) -> String {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    base.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// The name of `file_name` without its folders or ending.
pub fn stem(file_name: &str) -> String {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = match base.rsplit_once('.') {
        Some((s, _)) if !s.trim().is_empty() => s,
        _ => base,
    };
    stem.trim().to_owned()
}

/// What kind of brush file `bytes` (named `file_name`) is, by what it holds, else by its ending;
/// none for one not read here.
pub fn format_of(bytes: &[u8], file_name: &str) -> Option<Format> {
    let end = ending(file_name);
    if bytes.starts_with(&ZIP)
        && let Some(zip) = crate::projfile::ZipReader::new(bytes)
    {
        let names: Vec<&str> = zip.names().collect();
        if names.iter().any(|n| n.eq_ignore_ascii_case("brushset.plist")) {
            return Some(Format::BrushSet);
        }
        if names.contains(&"Brush.archive") {
            return Some(Format::Brush);
        }
        if kpp::is_bundle(&zip) {
            return Some(Format::Bundle);
        }
        // a set whose list is missing: its brushes' folders
        if names.iter().any(|n| n.ends_with("/Brush.archive")) {
            return Some(Format::BrushSet);
        }
    }
    if bytes.starts_with(&PNG) && kpp::has_preset(bytes) {
        return Some(Format::Kpp);
    }
    if bytes.starts_with(SQLITE) {
        return Some(Format::Sut);
    }
    if bytes.starts_with(gbr::GENERATED_MAGIC.as_bytes()) {
        return Some(Format::Vbr);
    }
    // an `.abr` file: its version, subversion and first section's mark
    let word = |at: usize| bytes.get(at..at + 2).and_then(|b| b.try_into().ok()).map(u16::from_be_bytes);
    if matches!(word(0), Some(6 | 7 | 10)) && matches!(word(2), Some(1 | 2)) && bytes.get(4..8) == Some(b"8BIM") {
        return Some(Format::Abr);
    }
    // past the marks that can't be mistaken, the ending; then what the rest look like
    let by_ending = match end.as_str() {
        "abr" => Some(Format::Abr),
        "brush" => Some(Format::Brush),
        "brushset" => Some(Format::BrushSet),
        "kpp" => Some(Format::Kpp),
        "bundle" => Some(Format::Bundle),
        "gbr" => Some(Format::Gbr),
        "gih" => Some(Format::Gih),
        "vbr" => Some(Format::Vbr),
        "sut" | "sutg" => Some(Format::Sut),
        _ => None,
    };
    if by_ending.is_some() {
        return by_ending;
    }
    if gbr::is_brush(bytes) {
        return Some(Format::Gbr);
    }
    gbr::is_pipe(bytes).then_some(Format::Gih)
}

/// Whether `bytes`, named `file_name`, is a brush file of a kind read here.
pub fn is_brush_file(bytes: &[u8], file_name: &str) -> bool {
    format_of(bytes, file_name).is_some()
}

/// The brushes of brush file `bytes` named `file_name`, its pictures decoded by `decode`, each
/// brush and picture given an id by `new_id`.
pub fn read(
    bytes: &[u8],
    file_name: &str,
    decode: Decode<'_>,
    new_id: &mut dyn FnMut() -> String,
) -> Result<Imported, ImportError> {
    let name = stem(file_name);
    let format = format_of(bytes, file_name).ok_or(ImportError::NoBrushes)?;
    let mut pictures = Pictures::new(new_id);
    let (collection, mut brushes, missing) = match format {
        Format::Abr => {
            let read = abr::read(bytes).map_err(|e| match e {
                abr::AbrError::Unsupported { .. } => ImportError::OldFormat,
                _ => ImportError::NoBrushes,
            })?;
            let made = abr::brushes(&read, || pictures.id());
            pictures.list.extend(made.textures);
            (None, made.brushes, Vec::new())
        }
        Format::Brush => {
            let b = dotbrush::read_brush(bytes, decode, &mut pictures).ok_or(ImportError::NoBrushes)?;
            (None, vec![b], Vec::new())
        }
        Format::BrushSet => {
            let (set, brushes) = dotbrush::read_set(bytes, decode, &mut pictures).ok_or(ImportError::NoBrushes)?;
            (set, brushes, Vec::new())
        }
        Format::Kpp => {
            let (b, missing) = kpp::read_preset_file(bytes, decode, &mut pictures).ok_or(ImportError::NoBrushes)?;
            (None, vec![b], missing)
        }
        Format::Bundle => kpp::read_bundle_file(bytes, decode, &mut pictures).ok_or(ImportError::NoBrushes)?,
        Format::Gbr | Format::Gih => (None, gbr::read_brushes(bytes, &mut pictures), Vec::new()),
        Format::Vbr => (None, gbr::read_generated_brush(bytes, &mut pictures).into_iter().collect(), Vec::new()),
        Format::Sut => (None, sut::read_brushes(bytes, decode, &mut pictures), Vec::new()),
    };
    if brushes.is_empty() {
        return Err(ImportError::NoBrushes);
    }
    for (k, b) in brushes.iter_mut().enumerate() {
        if b.id.is_empty() {
            b.id = pictures.id();
        }
        if b.name.trim().is_empty() {
            b.name = format!("Brush {}", k + 1);
        }
    }
    let collection = collection.map(|c| c.trim().to_owned()).filter(|c| !c.is_empty()).unwrap_or(name);
    let collection = if collection.is_empty() { "Unnamed".to_owned() } else { collection };
    let brushes = brushes.into_iter().map(BrushSettings::clamped).collect();
    Ok(Imported { collection, brushes, textures: pictures.list, missing })
}

/// The pictures an import takes in, each once (the same picture twice is one), with ids of their
/// own.
pub struct Pictures<'a> {
    list: Vec<PackTexture>,
    new_id: &'a mut dyn FnMut() -> String,
    seen: HashMap<(bool, usize, usize, u64), String>,
}

impl<'a> Pictures<'a> {
    pub fn new(new_id: &'a mut dyn FnMut() -> String) -> Pictures<'a> {
        Pictures { list: Vec::new(), new_id, seen: HashMap::new() }
    }

    /// A new id.
    pub fn id(&mut self) -> String {
        (self.new_id)()
    }

    /// The pictures taken so far.
    pub fn list(&self) -> &[PackTexture] {
        &self.list
    }

    /// Takes in grey values `width` × `height` (white = paint) as a shape or grain named `name`,
    /// scaled down to fit (see [`abr::MOST_PICTURE_SIDE`]); its id and the width it is kept at.
    /// None for values that don't fill the size, or a picture that paints nothing anywhere (a
    /// shape only).
    pub fn add(
        &mut self,
        kind: TextureKind,
        name: &str,
        width: usize,
        height: usize,
        grey: Vec<u8>,
    ) -> Option<(String, usize)> {
        if width == 0 || height == 0 || grey.len() != width.checked_mul(height)? {
            return None;
        }
        if kind == TextureKind::Shape && grey.iter().all(|&v| v == 0) {
            return None;
        }
        let (w, h, grey) = abr::fit(width, height, grey);
        let key = {
            use std::hash::{Hash, Hasher};
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            grey.hash(&mut hash);
            (kind == TextureKind::Grain, w, h, hash.finish())
        };
        if let Some(id) = self.seen.get(&key) {
            return Some((id.clone(), w));
        }
        let id = self.id();
        self.list.push(PackTexture { id: id.clone(), name: name.to_owned(), kind, width: w, height: h, grey });
        self.seen.insert(key, id.clone());
        Some((id, w))
    }

    /// A round tip of `hardness` (0 soft .. 1 hard) and `roundness` (1 a circle, less flattened
    /// top to bottom): our hard round for a hard circle, else a picture drawn for it (a soft one
    /// as the `.abr` reader draws its soft tips, then flattened).
    pub fn round(&mut self, hardness: f32, roundness: f32) -> String {
        let h = if hardness.is_finite() { (hardness.clamp(0.0, 1.0) * 100.0).round() / 100.0 } else { 1.0 };
        let r = if roundness.is_finite() { roundness.clamp(0.02, 1.0) } else { 1.0 };
        if r >= 0.995 {
            if h >= 0.995 {
                return ROUND_SHAPE.to_owned();
            }
            let id = format!("{}{h:?}", abr::SOFT_TIP_PREFIX);
            if !self.list.iter().any(|t| t.id == id) && super::textures::find(&id).is_none() {
                let n = abr::SOFT_TIP_SIDE;
                self.list.push(PackTexture {
                    id: id.clone(),
                    name: format!("Hardness {:.0}%", h * 100.0),
                    kind: TextureKind::Shape,
                    width: n,
                    height: n,
                    grey: abr::soft_tip(h),
                });
            }
            return id;
        }
        let n = abr::SOFT_TIP_SIDE;
        let round = if h >= 0.995 { hard_disc(n) } else { abr::soft_tip(h) };
        let (w, hh, grey) = squashed(n, n, &round, r);
        self.add(TextureKind::Shape, &format!("Round {:.0}%", r * 100.0), w, hh, grey)
            .map_or_else(|| ROUND_SHAPE.to_owned(), |(id, _)| id)
    }
}

/// A hard disc filling the share of an `n` square our round tip's does (see [`abr::ROUND_DISC`]),
/// its edge smoothed over a pixel.
fn hard_disc(n: usize) -> Vec<u8> {
    let half = n as f64 / 2.0;
    let radius = abr::ROUND_DISC * half;
    (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) as f64 + 0.5 - half, (i / n) as f64 + 0.5 - half);
            let d = (x * x + y * y).sqrt();
            ((radius - d + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8
        })
        .collect()
}

/// The grey values (white = paint) of `p`: its lightness times its alpha where `white_paints`,
/// else its darkness times its alpha.
pub fn grey_of(p: &Picture, white_paints: bool) -> Vec<u8> {
    p.rgba
        .as_chunks::<4>()
        .0
        .iter()
        .take(p.width.saturating_mul(p.height))
        .map(|&[r, g, b, a]| {
            let lum = (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114) / 1000;
            let ink = if white_paints { lum } else { 255 - lum.min(255) };
            (ink * u32::from(a) / 255) as u8
        })
        .collect()
}

/// Grey values `width` × `height` flattened top to bottom to `roundness` of their height, in the
/// middle of a picture of the same size (clear above and below).
pub fn squashed(width: usize, height: usize, grey: &[u8], roundness: f32) -> (usize, usize, Vec<u8>) {
    let r = if roundness.is_finite() { roundness.clamp(0.01, 1.0) } else { 1.0 };
    if r >= 0.999 || width == 0 || height == 0 {
        return (width, height, grey.to_vec());
    }
    let mut out = vec![0u8; width * height];
    let mid = height as f32 / 2.0;
    for y in 0..height {
        // the source row this row reads, stretched about the middle
        let from = (y as f32 + 0.5 - mid) / r + mid - 0.5;
        if from < -0.5 || from > height as f32 - 0.5 {
            continue;
        }
        let y0 = from.floor().clamp(0.0, (height - 1) as f32) as usize;
        let y1 = (y0 + 1).min(height - 1);
        let t = (from - y0 as f32).clamp(0.0, 1.0);
        for x in 0..width {
            let a = f32::from(grey.get(y0 * width + x).copied().unwrap_or(0));
            let b = f32::from(grey.get(y1 * width + x).copied().unwrap_or(0));
            if let Some(o) = out.get_mut(y * width + x) {
                *o = (a + (b - a) * t).round() as u8;
            }
        }
    }
    (width, height, out)
}

/// Grey values `width` × `height` turned `quarters` quarter turns clockwise.
pub fn turned(width: usize, height: usize, grey: &[u8], quarters: i32) -> (usize, usize, Vec<u8>) {
    let q = quarters.rem_euclid(4);
    if q == 0 || grey.len() != width * height {
        return (width, height, grey.to_vec());
    }
    let (w, h) = if q == 2 { (width, height) } else { (height, width) };
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = match q {
                1 => (y, height - 1 - x),
                2 => (width - 1 - x, height - 1 - y),
                _ => (width - 1 - y, x),
            };
            out.push(grey.get(sy * width + sx).copied().unwrap_or(0));
        }
    }
    (w, h, out)
}

/// A curve through points (x, y), each 0..1 from the left, read straight between them (flat past
/// its ends); a straight line from (0, 0) to (1, 1) with fewer than two points.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve(Vec<(f32, f32)>);

impl Curve {
    pub fn new(points: &[(f32, f32)]) -> Curve {
        let mut p: Vec<(f32, f32)> = points.iter().copied().filter(|(x, y)| x.is_finite() && y.is_finite()).collect();
        p.sort_by(|a, b| a.0.total_cmp(&b.0));
        if p.len() < 2 {
            p = vec![(0.0, 0.0), (1.0, 1.0)];
        }
        Curve(p)
    }

    pub fn at(&self, x: f32) -> f32 {
        let x = if x.is_finite() { x } else { 0.0 };
        let (Some(first), Some(last)) = (self.0.first(), self.0.last()) else { return x };
        if x <= first.0 {
            return first.1;
        }
        if x >= last.0 {
            return last.1;
        }
        for w in self.0.windows(2) {
            if let [a, b] = w
                && x <= b.0
            {
                let span = (b.0 - a.0).max(1e-6);
                return a.1 + (b.1 - a.1) * (x - a.0) / span;
            }
        }
        last.1
    }

    /// The weight of our straight control (a setting at 1 − w + w·p of itself at pressure p) that
    /// comes nearest a setting at `of(p)` of itself (1 at full pressure), by least squares over the
    /// pressures; within −1..1.
    pub fn weight_for(of: impl Fn(f32) -> f32) -> f32 {
        let (mut num, mut den) = (0.0f32, 0.0f32);
        for k in 0..=20 {
            let p = k as f32 / 20.0;
            let lost = 1.0 - of(p);
            num += lost * (1.0 - p);
            den += (1.0 - p) * (1.0 - p);
        }
        if den > 0.0 { (num / den).clamp(-1.0, 1.0) } else { 0.0 }
    }
}
