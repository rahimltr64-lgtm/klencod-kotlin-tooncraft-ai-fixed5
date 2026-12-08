//! Reading brush files of the common image editors' kind (`.abr`, versions 6, 7 and 10 with
//! subversion 1 or 2): their sampled brush tips (8-bit or 16-bit grey, raw or run-length packed),
//! their patterns (grey or RGB, 8-bit) and the brush presets' descriptor, turned into our brushes
//! as measured. Every sampled tip becomes a shape picture of its own size (at most 1024 across)
//! and every pattern a grain picture; a computed tip softer than whole gets a picture drawn for it
//! (a round blurred by its softness). The tip's diameter and roundness are left out (a dual
//! brush's diameter only sizes it against the first), the angle is taken only with its dynamics;
//! spacing, flips, the dual brush, scatter and stamp count, size, flow and opacity dynamics, the
//! texture, colour dynamics, smoothing and the blend mode are taken as the import maps them.
//! Written from the format's public description; everything read is bounds-checked, and what
//! can't be read is skipped.

use std::collections::HashMap;

use super::pack::PackTexture;
use super::textures::TextureKind;
use super::{BlendMode, BrushSettings, GrainMode, ROUND_SHAPE, Setting};

/// The id a computed tip's picture takes when it is softer than whole: this, then its hardness
/// (0..1) as the shortest decimal that reads back the same ("0.5", "0.33", "0.0").
pub const SOFT_TIP_PREFIX: &str = "tooncraft.texture.shape.hardness_";
/// A soft computed tip's picture's side.
pub const SOFT_TIP_SIDE: usize = 512;
/// The longest side a tip's or a pattern's picture keeps (larger ones are scaled to fit).
pub const MOST_PICTURE_SIDE: usize = 1024;
/// The largest size a dual brush's diameter may grow its second brush to.
const MOST_DUAL_SIZE: f32 = 5000.0;

/// Why a file couldn't be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AbrError {
    /// Not a brush file of this kind (or too short to be one).
    NotAbr,
    /// One of the old versions (1 and 2), or one this reader doesn't know.
    Unsupported { version: u16, subversion: u16 },
    /// A file of the right kind holding no brushes.
    NoBrushes,
}

/// A sampled tip: its id in the file and its grey values (white = paint).
#[derive(Clone, Debug, PartialEq)]
pub struct Tip {
    pub id: String,
    pub width: usize,
    pub height: usize,
    pub grey: Vec<u8>,
}

/// A brush preset as the descriptor tells it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Preset {
    pub name: String,
    /// The sampled tip's id, none for a computed (round) tip.
    pub tip: Option<String>,
    /// Pixels.
    pub diameter: Option<f64>,
    /// Percent of the tip's size.
    pub spacing: Option<f64>,
    /// Degrees.
    pub angle: Option<f64>,
    /// Percent.
    pub roundness: Option<f64>,
    pub hardness: Option<f64>,
    pub flip_x: bool,
    pub flip_y: bool,
    /// The angle's dynamics, when the preset has them (only then is the angle taken).
    pub angle_dynamics: Option<AngleDynamics>,
    /// The second brush, when the preset's dual brush is on.
    pub dual: Option<Box<Preset>>,
    /// The dual brush's blend mode (its four-letter or long code): how the second brush combines.
    pub blend: Option<String>,
    /// The preset's descriptor (a dual brush's its own part): the rest of its settings.
    raw: Value,
}

/// A preset's angle dynamics: the jitter (percent) and what controls the angle (3: the stroke's
/// way turned back, 6: the stroke's way).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AngleDynamics {
    pub jitter: Option<f64>,
    pub control: Option<i64>,
}

/// A pattern (a brush's texture): its id in the file, its name and its grey values (an RGB one's
/// made grey; white = paint), at most [`MOST_PICTURE_SIDE`] across.
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub id: String,
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub grey: Vec<u8>,
}

/// What a file holds: its tips and patterns in file order and its presets (none when it has no
/// descriptor: then each tip is a brush).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Abr {
    pub tips: Vec<Tip>,
    pub patterns: Vec<Pattern>,
    pub presets: Vec<Preset>,
}

/// A big-endian reader that never reads past its end.
struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    fn new(data: &'a [u8]) -> Bytes<'a> {
        Bytes { data, at: 0 }
    }

    fn left(&self) -> usize {
        self.data.len().saturating_sub(self.at)
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let s = self.data.get(self.at..end)?;
        self.at = end;
        Some(s)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    fn u16(&mut self) -> Option<u16> {
        let b = self.take(2)?;
        Some(u16::from_be_bytes([*b.first()?, *b.get(1)?]))
    }

    fn u32(&mut self) -> Option<u32> {
        let b = self.take(4)?;
        Some(u32::from_be_bytes([*b.first()?, *b.get(1)?, *b.get(2)?, *b.get(3)?]))
    }

    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }

    fn f64(&mut self) -> Option<f64> {
        let b = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Some(f64::from_be_bytes(a))
    }

    fn code(&mut self) -> Option<[u8; 4]> {
        let b = self.take(4)?;
        let mut a = [0u8; 4];
        a.copy_from_slice(b);
        Some(a)
    }
}

/// The largest tip side read (larger ones are skipped).
const MAX_TIP: usize = 8192;
/// How deep descriptors may nest.
const MAX_DEPTH: u32 = 16;

/// Reads a brush file.
pub fn read(bytes: &[u8]) -> Result<Abr, AbrError> {
    let mut r = Bytes::new(bytes);
    if bytes.len() < 0x15 {
        return Err(AbrError::NotAbr);
    }
    let version = r.u16().ok_or(AbrError::NotAbr)?;
    let subversion = r.u16().ok_or(AbrError::NotAbr)?;
    if !matches!(version, 6 | 7 | 10) || !matches!(subversion, 1 | 2) {
        return Err(if version <= 10 { AbrError::Unsupported { version, subversion } } else { AbrError::NotAbr });
    }
    let mut abr = Abr::default();
    let mut saw_section = false;
    while r.left() >= 12 {
        // sections may be padded to an even length
        if r.data.get(r.at..r.at + 4) != Some(b"8BIM") {
            if r.data.get(r.at + 1..r.at + 5) == Some(b"8BIM") {
                r.at += 1;
            } else {
                break;
            }
        }
        r.at += 4;
        let (Some(key), Some(len)) = (r.code(), r.u32()) else { break };
        let Some(data) = r.take(len as usize) else { break };
        saw_section = true;
        match &key {
            b"samp" => abr.tips = tips(data, subversion),
            b"patt" => abr.patterns = patterns(data),
            b"desc" => abr.presets = presets(data),
            _ => {}
        }
    }
    if !saw_section {
        return Err(AbrError::NotAbr);
    }
    if abr.tips.is_empty() && abr.presets.is_empty() {
        return Err(AbrError::NoBrushes);
    }
    Ok(abr)
}

/// The sampled tips of a `samp` section.
fn tips(data: &[u8], subversion: u16) -> Vec<Tip> {
    let mut out = Vec::new();
    let mut r = Bytes::new(data);
    while r.left() >= 4 {
        let Some(size) = r.u32() else { break };
        let start = r.at;
        // each entry is padded to four bytes
        let next = start.saturating_add((size as usize).div_ceil(4) * 4);
        if let Some(tip) = r.data.get(start..start.saturating_add(size as usize)).and_then(|e| tip(e, subversion)) {
            out.push(tip);
        }
        if next <= r.at || next > data.len() {
            break;
        }
        r.at = next;
    }
    out
}

/// One sampled tip's entry: its id (a short string), a header we pass over, the tip's bounds,
/// depth and packing, then its values.
fn tip(entry: &[u8], subversion: u16) -> Option<Tip> {
    let mut r = Bytes::new(entry);
    let n = usize::from(r.u8()?);
    let id = String::from_utf8_lossy(r.take(n)?).into_owned();
    let skip = if subversion == 1 { 10 } else { 264 };
    r.take(skip)?;
    let (top, left, bottom, right) = (r.i32()?, r.i32()?, r.i32()?, r.i32()?);
    let depth = r.u16()?;
    let packed = r.u8()? == 1;
    let width = usize::try_from(right.checked_sub(left)?).ok()?;
    let height = usize::try_from(bottom.checked_sub(top)?).ok()?;
    if width == 0 || height == 0 || width > MAX_TIP || height > MAX_TIP || !matches!(depth, 8 | 16) {
        return None;
    }
    let bytes_per = usize::from(depth / 8);
    let row = width * bytes_per;
    let raw = if packed {
        let mut counts = Vec::with_capacity(height);
        for _ in 0..height {
            counts.push(usize::from(r.u16()?));
        }
        let mut out = Vec::with_capacity(row * height);
        for c in counts {
            let line = unpack_bits(r.take(c)?, row);
            out.extend_from_slice(&line);
        }
        out
    } else {
        r.take(row * height)?.to_vec()
    };
    if raw.len() < row * height {
        return None;
    }
    let grey = if bytes_per == 2 { raw.as_chunks::<2>().0.iter().map(|p| p[0]).collect() } else { raw };
    let (width, height, grey) = fit(width, height, grey);
    Some(Tip { id, width, height, grey })
}

/// Grey values `width` × `height` scaled down to fit [`MOST_PICTURE_SIDE`] each way, keeping
/// their shape (each way by a Catmull-Rom cubic widened by the scale, as smoothly as the reference
/// shrinks them); as they are when they already fit.
pub(crate) fn fit(width: usize, height: usize, grey: Vec<u8>) -> (usize, usize, Vec<u8>) {
    let most = MOST_PICTURE_SIDE;
    if (width <= most && height <= most) || width == 0 || height == 0 || grey.len() < width * height {
        return (width, height, grey);
    }
    let scale = most as f64 / width.max(height) as f64;
    let (w, h) = (
        ((width as f64 * scale).round() as usize).clamp(1, most),
        ((height as f64 * scale).round() as usize).clamp(1, most),
    );
    let values: Vec<f64> = grey.iter().take(width * height).map(|v| f64::from(*v)).collect();
    // across, then down
    let across = shrink(&values, width, height, w, true);
    let both = shrink(&across, w, height, h, false);
    let out = both.iter().map(|v| v.round().clamp(0.0, 255.0) as u8).collect();
    (w, h, out)
}

/// The Catmull-Rom cubic's weight at `x`.
fn catmull_rom(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        1.5 * x * x * x - 2.5 * x * x + 1.0
    } else if x < 2.0 {
        -0.5 * x * x * x + 2.5 * x * x - 4.0 * x + 2.0
    } else {
        0.0
    }
}

/// Values `width` × `height` shrunk across (`across`, to `to` wide) or down (to `to` tall) by
/// the cubic widened by the scale, the edges' values carried on beyond them.
fn shrink(values: &[f64], width: usize, height: usize, to: usize, across: bool) -> Vec<f64> {
    let from = if across { width } else { height };
    let scale = from as f64 / to.max(1) as f64;
    let reach = 2.0 * scale.max(1.0);
    // each new place's weights over the old ones
    let weights: Vec<(isize, Vec<f64>)> = (0..to)
        .map(|j| {
            let c = (j as f64 + 0.5) * scale - 0.5;
            let lo = (c - reach).floor() as isize;
            let hi = (c + reach).ceil() as isize;
            let ws: Vec<f64> = (lo..=hi).map(|i| catmull_rom((i as f64 - c) / scale.max(1.0))).collect();
            let sum: f64 = ws.iter().sum();
            (lo, ws.iter().map(|x| x / if sum.abs() > 1e-12 { sum } else { 1.0 }).collect())
        })
        .collect();
    let (out_w, out_h) = if across { (to, height) } else { (width, to) };
    let at = |x: usize, y: usize| values.get(y * width + x).copied().unwrap_or(0.0);
    let mut out = Vec::with_capacity(out_w * out_h);
    for y in 0..out_h {
        for x in 0..out_w {
            let Some((lo, ws)) = weights.get(if across { x } else { y }) else { continue };
            let mut v = 0.0;
            for (k, wgt) in ws.iter().enumerate() {
                let i = (*lo + k as isize).clamp(0, (from as isize - 1).max(0)) as usize;
                v += wgt * if across { at(i, y) } else { at(x, i) };
            }
            out.push(v);
        }
    }
    out
}

/// The patterns of a `patt` section: each a length, then (version 1) its colour mode (grey or
/// RGB taken, others skipped), size, name and id, and its pixels as an array list (version 3)
/// whose depth word says grey (8) or RGB (24): one array a channel, each 8-bit, raw or packed.
fn patterns(data: &[u8]) -> Vec<Pattern> {
    let mut out = Vec::new();
    let mut r = Bytes::new(data);
    while r.left() >= 4 {
        let Some(len) = r.u32() else { break };
        if len == 0 {
            break;
        }
        let start = r.at;
        // each pattern is padded to four bytes
        let next = start.saturating_add((len as usize).div_ceil(4) * 4);
        if let Some(p) = r.data.get(start..start.saturating_add(len as usize).min(data.len())).and_then(pattern) {
            out.push(p);
        }
        if next <= r.at || next > data.len() {
            break;
        }
        r.at = next;
    }
    out
}

fn pattern(entry: &[u8]) -> Option<Pattern> {
    let mut r = Bytes::new(entry);
    if r.u32()? != 1 {
        return None;
    }
    let mode = r.u32()?;
    if !matches!(mode, 1 | 3) {
        return None;
    }
    // its height and width, again in the array list
    r.take(4)?;
    let name = unicode(&mut r)?.trim_end_matches(char::from(0)).to_owned();
    let n = usize::from(r.u8()?);
    let id = String::from_utf8_lossy(r.take(n)?).into_owned();
    if r.u32()? != 3 {
        return None;
    }
    r.u32()?;
    let (top, left, bottom, right) = (r.i32()?, r.i32()?, r.i32()?, r.i32()?);
    let depth = r.u32()?;
    let channels = match depth {
        8 => 1,
        24 => 3,
        _ => return None,
    };
    let width = usize::try_from(right.checked_sub(left)?).ok()?;
    let height = usize::try_from(bottom.checked_sub(top)?).ok()?;
    if !(1..=10_000).contains(&width) || !(1..=10_000).contains(&height) {
        return None;
    }
    let mut planes: Vec<Vec<u8>> = Vec::with_capacity(channels);
    for _ in 0..channels {
        let plane = if r.u32()? == 0 { None } else { array(&mut r, width, height)? };
        planes.push(plane.unwrap_or_else(|| vec![0; width * height]));
    }
    let grey = match planes.as_slice() {
        [g] => g.clone(),
        [red, green, blue] => red.iter().zip(green).zip(blue).map(|((r, g), b)| grey_of(*r, *g, *b)).collect(),
        _ => return None,
    };
    let (width, height, grey) = fit(width, height, grey);
    Some(Pattern { id, name, width, height, grey })
}

/// One written array of an array list (after its written flag): its length, depth, bounds, depth
/// again and packing, then `width` × `height` values; none for an empty or not 8-bit one.
fn array(r: &mut Bytes, width: usize, height: usize) -> Option<Option<Vec<u8>>> {
    let len = r.u32()? as usize;
    if len == 0 {
        return Some(None);
    }
    let start = r.at;
    let depth = r.u32()?;
    r.take(16)?;
    r.u16()?;
    let packed = r.u8()? == 1;
    let values = if depth != 8 {
        None
    } else if packed {
        let mut counts = Vec::with_capacity(height);
        for _ in 0..height {
            counts.push(usize::from(r.u16()?));
        }
        let mut out = Vec::with_capacity(width * height);
        for c in counts {
            out.extend_from_slice(&unpack_bits(r.take(c)?, width));
        }
        Some(out)
    } else {
        Some(r.take(width * height)?.to_vec())
    };
    // the next array starts after this one's length, whatever was read of it
    r.at = start.checked_add(len)?.min(r.data.len());
    Some(values)
}

/// An sRGB colour's grey as the reference makes an RGB pattern grey: the light each channel gives
/// (by the sRGB curve) weighted 0.2275, 0.7232 and 0.0585, on a grey of gamma 2.2 (red, green, blue
/// and grey 128 give 130, 220, 70 and 128, as measured).
fn grey_of(r: u8, g: u8, b: u8) -> u8 {
    let lin = |v: u8| {
        let c = f64::from(v) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let y = (0.2275 * lin(r) + 0.7232 * lin(g) + 0.0585 * lin(b)).clamp(0.0, 1.0);
    (y.powf(1.0 / 2.2) * 255.0).round().clamp(0.0, 255.0) as u8
}

/// A run-length packed line (a count byte: n < 128 copies the next n + 1 bytes, n > 128 repeats
/// the next byte 257 - n times, 128 is nothing), made exactly `len` long.
fn unpack_bits(data: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut r = Bytes::new(data);
    while out.len() < len {
        let Some(n) = r.u8() else { break };
        match n {
            0..=127 => match r.take(usize::from(n) + 1) {
                Some(run) => out.extend_from_slice(run),
                None => break,
            },
            128 => {}
            _ => match r.u8() {
                Some(v) => out.extend(std::iter::repeat_n(v, 257 - usize::from(n))),
                None => break,
            },
        }
    }
    out.resize(len, 0);
    out
}

/// A value of the descriptor.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Object(Vec<(String, Value)>),
    List(Vec<Value>),
    /// A double (`doub`).
    Number(f64),
    /// A 32-bit whole number (`long`).
    Long(i32),
    /// A number with its unit (`#Pxl`, `#Prc`, `#Ang` ...).
    Unit([u8; 4], f64),
    Text(String),
    /// An enumerated value's name.
    Enum(String),
    Bool(bool),
    Other,
}

impl Default for Value {
    fn default() -> Value {
        Value::Object(Vec::new())
    }
}

impl Value {
    fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// A number given in `unit` (one in another unit, or none, isn't taken).
    fn number_in(&self, key: &str, unit: &[u8; 4]) -> Option<f64> {
        match self.get(key)? {
            Value::Unit(u, v) if u == unit && v.is_finite() => Some(*v),
            _ => None,
        }
    }

    /// A percentage (`#Prc`).
    fn percent(&self, key: &str) -> Option<f64> {
        self.number_in(key, b"#Prc")
    }

    /// A double (not a whole number, not one with a unit).
    fn double(&self, key: &str) -> Option<f64> {
        match self.get(key)? {
            Value::Number(v) if v.is_finite() => Some(*v),
            _ => None,
        }
    }

    /// A 32-bit whole number.
    fn long(&self, key: &str) -> Option<i32> {
        match self.get(key)? {
            Value::Long(v) => Some(*v),
            _ => None,
        }
    }

    fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }

    /// An enumerated value's name.
    fn enumerated(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Enum(t) => Some(t),
            _ => None,
        }
    }

    fn boolean(&self, key: &str) -> Option<bool> {
        match self.get(key)? {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn flag(&self, key: &str) -> bool {
        self.boolean(key) == Some(true)
    }

    /// A part of its own (an object).
    fn part(&self, key: &str) -> Option<&Value> {
        self.get(key).filter(|v| matches!(v, Value::Object(_)))
    }
}

/// The presets of a `desc` section: the descriptor's `Brsh` list, each with its name and tip.
fn presets(data: &[u8]) -> Vec<Preset> {
    let mut r = Bytes::new(data);
    // the descriptor's version
    if r.u32().is_none() {
        return Vec::new();
    }
    let Some(root) = object(&mut r, 0) else { return Vec::new() };
    let Some(Value::List(list)) = root.get("Brsh") else { return Vec::new() };
    list.iter().filter(|p| p.get("Brsh").is_some()).map(|p| preset(p, true)).collect()
}

/// A preset's (or, not `top`, a dual brush's) settings: its name, its tip's, its angle's dynamics
/// and (a preset's) dual brush.
fn preset(p: &Value, top: bool) -> Preset {
    let none = Value::Object(Vec::new());
    let tip = p.get("Brsh").unwrap_or(&none);
    let angle_dynamics = p
        .part("angleDynamics")
        .map(|d| AngleDynamics { jitter: d.percent("jitter"), control: d.long("bVTy").map(i64::from) });
    // a dual brush is on unless it says it isn't
    let dual = p
        .part("dualBrush")
        .filter(|d| top && d.boolean("useDualBrush") != Some(false))
        .map(|d| Box::new(Preset { blend: d.enumerated("BlnM").map(str::to_owned), ..preset(d, false) }));
    let roundness = match tip.get("Rndn") {
        Some(Value::Unit(_, v) | Value::Number(v)) if v.is_finite() => Some(*v),
        _ => None,
    };
    Preset {
        name: p.text("Nm  ").unwrap_or_default().trim_end_matches(char::from(0)).to_owned(),
        tip: tip.text("sampledData").map(str::to_owned),
        diameter: tip.number_in("Dmtr", b"#Pxl"),
        spacing: tip.percent("Spcn"),
        angle: tip.number_in("Angl", b"#Ang"),
        roundness,
        hardness: tip.percent("Hrdn"),
        flip_x: tip.flag("flipX"),
        flip_y: tip.flag("flipY"),
        angle_dynamics,
        dual,
        blend: None,
        raw: p.clone(),
    }
}

/// A text of 16-bit code units: a count, then the units.
fn unicode(r: &mut Bytes) -> Option<String> {
    let n = r.u32()? as usize;
    if n > r.left() / 2 {
        return None;
    }
    let units: Vec<u16> = (0..n).map(|_| r.u16()).collect::<Option<_>>()?;
    // texts often end with a nul
    Some(String::from_utf16_lossy(&units).trim_end_matches(' ').to_owned())
}

/// A key: a length and its letters, or (length 0) four letters.
fn key(r: &mut Bytes) -> Option<String> {
    let n = r.u32()? as usize;
    let b = r.take(if n == 0 { 4 } else { n })?;
    Some(String::from_utf8_lossy(b).into_owned())
}

fn object(r: &mut Bytes, depth: u32) -> Option<Value> {
    if depth > MAX_DEPTH {
        return None;
    }
    unicode(r)?;
    key(r)?;
    let n = r.u32()? as usize;
    let mut items = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        let k = key(r)?;
        let v = value(r, depth)?;
        items.push((k, v));
    }
    Some(Value::Object(items))
}

fn value(r: &mut Bytes, depth: u32) -> Option<Value> {
    let kind = r.code()?;
    Some(match &kind {
        b"Objc" | b"GlbO" => object(r, depth + 1)?,
        b"VlLs" => {
            let n = r.u32()? as usize;
            let mut items = Vec::with_capacity(n.min(256));
            for _ in 0..n {
                items.push(value(r, depth + 1)?);
            }
            Value::List(items)
        }
        b"doub" => Value::Number(r.f64()?),
        b"UntF" => {
            let unit = r.code()?;
            Value::Unit(unit, r.f64()?)
        }
        b"UnFl" => {
            r.code()?;
            let n = r.u32()? as usize;
            let first = if n > 0 { Some(r.f64()?) } else { None };
            r.take(n.saturating_sub(1).checked_mul(8)?)?;
            first.map_or(Value::Other, Value::Number)
        }
        b"TEXT" => Value::Text(unicode(r)?),
        b"enum" => {
            key(r)?;
            Value::Enum(key(r)?.trim_end().to_owned())
        }
        b"long" => Value::Long(r.i32()?),
        b"comp" => {
            let hi = r.u32()?;
            let lo = r.u32()?;
            Value::Number(((u64::from(hi) << 32) | u64::from(lo)) as f64)
        }
        b"bool" => Value::Bool(r.u8()? != 0),
        b"type" | b"GlbC" => {
            unicode(r)?;
            key(r)?;
            Value::Other
        }
        b"alis" | b"tdta" => {
            let n = r.u32()? as usize;
            r.take(n)?;
            Value::Other
        }
        // anything else can't be passed over safely: the descriptor stops here
        _ => return None,
    })
}

/// What an import makes: the collection's brushes and the pictures they use: every sampled tip a
/// shape at its own size (no name), every pattern a grain (its own name), each with a new id, then
/// the pictures drawn for soft computed tips.
#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    pub brushes: Vec<BrushSettings>,
    pub textures: Vec<PackTexture>,
}

/// The settings an imported brush starts from before its preset's are taken: a new brush's, with
/// Pixel Perfect on.
pub fn import_base() -> BrushSettings {
    BrushSettings { pixel_perfect: true, ..BrushSettings::new_brush() }
}

/// Our blend mode for a blend mode's code in the descriptor (none for one we don't know).
pub fn blend_of(code: &str) -> Option<BlendMode> {
    Some(match code {
        "Nrml" | "Dslv" | "Bhnd" => BlendMode::Normal,
        "Mltp" => BlendMode::Multiply,
        "Drkn" => BlendMode::Darken,
        "Lghn" => BlendMode::Lighten,
        "CDdg" => BlendMode::ColorDodge,
        "Scrn" => BlendMode::Screen,
        "CBrn" => BlendMode::ColorBurn,
        "linearDodge" => BlendMode::Add,
        "linearBurn" => BlendMode::LinearBurn,
        "lighterColor" => BlendMode::LighterColor,
        "darkerColor" => BlendMode::DarkerColor,
        "SftL" => BlendMode::SoftLight,
        "HrdL" => BlendMode::HardLight,
        "vividLight" => BlendMode::VividLight,
        "linearLight" => BlendMode::LinearLight,
        "pinLight" => BlendMode::PinLight,
        "Dfrn" => BlendMode::Difference,
        "Xclu" => BlendMode::Exclusion,
        "Sbtr" => BlendMode::Subtract,
        "blendDivide" => BlendMode::Divide,
        "H" => BlendMode::Hue,
        "Strt" => BlendMode::Saturation,
        "Clr" => BlendMode::Color,
        "Lmns" => BlendMode::Luminosity,
        "Ovrl" => BlendMode::Overlay,
        "hardMix" => BlendMode::HardMix,
        "linearHeight" => BlendMode::LinearHeight,
        "Hght" => BlendMode::Height,
        _ => return None,
    })
}

/// A percentage as a share, kept between 0 and `most` (0 or below: 0).
fn share(v: Option<f64>, most: f32) -> Option<f32> {
    v.map(|v| {
        let s = (v / 100.0) as f32;
        if s > 0.0 { s.min(most) } else { 0.0 }
    })
}

/// A dynamic's least value (`Mnm `, or the preset's least diameter) as the control's reach: 1 − the
/// least share; 1 when there is none (or it isn't a percentage, or is 0 or below).
fn reach(least: Option<f64>) -> f32 {
    match least {
        Some(m) if m > 0.0 => 1.0 - ((m / 100.0) as f32).min(1.0),
        _ => 1.0,
    }
}

/// What controls a dynamic, of those taken (0 off, 2 pen pressure, 3 pen tilt, 6 the stroke's
/// way); none for any other.
fn control(d: &Value) -> Option<i32> {
    d.long("bVTy").filter(|c| matches!(c, 0 | 2 | 3 | 6))
}

/// A computed tip's softness (`h`, 0..1, below 1): the share of its picture its round keeps,
/// 1 − 0.6 × t^0.7, and the blur's reach t = (10^(1 − h) − 1) / 9.
pub fn softness(h: f32) -> (f32, f32) {
    let t = ((10f32.powf(1.0 - h) - 1.0) / 9.0).clamp(0.0, 1.0);
    let p = t.powf(0.7);
    (p * 0.4 + (1.0 - p), t)
}

/// The share of a round tip's picture its disc fills (a hard disc 248 pixels across a 512
/// picture's half, as the reference's round): the round a soft tip's picture is drawn from.
pub const ROUND_DISC: f64 = 248.0 / 256.0;

/// The picture a computed tip of hardness `h` (0..1, below 1) is drawn from:
/// [`SOFT_TIP_SIDE`] square, the round ([`ROUND_DISC`] of the picture) shrunk to `f` of itself and
/// blurred by a Gaussian of σ = 0.27 × √2 × t × f × side / 2 (two passes of 0.27 × that radius
/// each), `f` and `t` from [`softness`]. Grey, white = paint.
pub fn soft_tip(h: f32) -> Vec<u8> {
    let n = SOFT_TIP_SIDE;
    let (f, t) = softness(h.clamp(0.0, 1.0));
    let half = n as f64 / 2.0;
    let radius = f64::from(f) * ROUND_DISC * half;
    let sigma = (0.27 * std::f64::consts::SQRT_2 * f64::from(t) * f64::from(f) * half).max(0.35);
    // the blurred round along a radius, every quarter pixel out to the corners
    let step = 0.25;
    let reach = (half * std::f64::consts::SQRT_2 + 2.0) / step;
    let profile: Vec<f64> = (0..=(reach as usize)).map(|k| blurred_round(k as f64 * step, radius, sigma)).collect();
    let mut out = Vec::with_capacity(n * n);
    for j in 0..n {
        for i in 0..n {
            let (dx, dy) = (i as f64 + 0.5 - half, j as f64 + 0.5 - half);
            let at = (dx * dx + dy * dy).sqrt() / step;
            let k = at.floor() as usize;
            let (a, b) = (profile.get(k).copied().unwrap_or(0.0), profile.get(k + 1).copied().unwrap_or(0.0));
            let v = a + (b - a) * (at - k as f64);
            out.push((v * 255.0).round().clamp(0.0, 255.0) as u8);
        }
    }
    out
}

/// A round of `radius` blurred by a Gaussian of `sigma`, at `rho` from its middle: across each
/// chord at height v the blur is the normal distribution's difference over the chord, summed over
/// v by Simpson's rule against the Gaussian.
fn blurred_round(rho: f64, radius: f64, sigma: f64) -> f64 {
    let reach = radius.min(7.0 * sigma);
    let steps = 256usize;
    let h = reach / steps as f64;
    let at = |v: f64| {
        let w = (radius * radius - v * v).max(0.0).sqrt();
        let g = (-0.5 * (v / sigma).powi(2)).exp() / (sigma * (2.0 * std::f64::consts::PI).sqrt());
        g * (normal((rho + w) / sigma) - normal((rho - w) / sigma))
    };
    let mut sum = at(0.0) + at(reach);
    for k in 1..steps {
        sum += at(k as f64 * h) * if k % 2 == 1 { 4.0 } else { 2.0 };
    }
    // both halves of the round
    (2.0 * sum * h / 3.0).clamp(0.0, 1.0)
}

/// The standard normal distribution's share below `x`.
fn normal(x: f64) -> f64 {
    0.5 * (1.0 + erf(x / std::f64::consts::SQRT_2))
}

/// The error function (to about 1e-7).
fn erf(x: f64) -> f64 {
    let s = x.signum();
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * x);
    let poly =
        ((((1.061_405_429 * t - 1.453_152_027) * t + 1.421_413_741) * t - 0.284_496_736) * t + 0.254_829_592) * t;
    s * (1.0 - poly * (-x * x).exp())
}

/// `v` with at most two decimals, no trailing zeros ("0.5", "0.25", "0").
fn short_decimal(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" { "0".to_owned() } else { s.to_owned() }
}

/// The pictures taken in so far: each file tip's picture (its id and size) and each pattern's, and
/// every picture made, in order.
struct Tips {
    tips: HashMap<String, (String, usize, usize)>,
    grains: HashMap<String, String>,
    textures: Vec<PackTexture>,
}

impl Tips {
    /// The settings of preset `p` (a preset's, or a dual brush's own part) over `b`; the share of
    /// its picture a soft computed tip's round keeps (1 for any other tip).
    fn settle(&mut self, b: &mut BrushSettings, p: &Preset) -> f32 {
        let tip = p.tip.as_ref().and_then(|id| self.tips.get(id)).cloned();
        let (mut ratio, mut soft) = (1.0f32, 1.0f32);
        match tip {
            Some((id, w, h)) => {
                b.shape = id;
                // the spacing narrowed for a tip taller than wide
                ratio = (w as f32 / h.max(1) as f32).min(1.0);
            }
            // a computed tip (or a sampled one the file doesn't hold): round, or softer than whole a
            // picture drawn for it, spaced closer
            None => match p.hardness.map(|h| (h / 100.0).clamp(0.0, 1.0) as f32) {
                Some(h) if h < 1.0 => {
                    b.shape = self.soft_tip(h);
                    soft = softness(h).0;
                }
                _ => b.shape = ROUND_SHAPE.to_owned(),
            },
        }
        if let Some(s) = p.spacing {
            Setting::Spacing.set(b, soft * (ratio * (s / 100.0) as f32).clamp(0.0, 2.0));
        }
        b.shape_flip_x = p.flip_x;
        b.shape_flip_y = p.flip_y;
        if let Some(d) = &p.angle_dynamics {
            if let Some(j) = d.jitter {
                Setting::RotationJitter.set(b, (j / 100.0).clamp(0.0, 1.0) as f32);
            }
            match d.control {
                Some(3) => Setting::RotationBehaviour.set(b, -1.0),
                Some(6) => Setting::RotationBehaviour.set(b, 1.0),
                _ => {}
            }
            if let Some(a) = p.angle {
                Setting::BaseRotation.set(b, (a as f32).to_radians().rem_euclid(std::f32::consts::TAU));
            }
        }
        self.dynamics(b, &p.raw);
        soft
    }

    /// The soft computed tip's picture's id (drawn the first time this import needs it).
    fn soft_tip(&mut self, h: f32) -> String {
        let id = format!("{SOFT_TIP_PREFIX}{h:?}");
        if !self.textures.iter().any(|t| t.id == id) {
            self.textures.push(PackTexture {
                id: id.clone(),
                name: format!("Hardness {}", short_decimal(h)),
                kind: TextureKind::Shape,
                width: SOFT_TIP_SIDE,
                height: SOFT_TIP_SIDE,
                grey: soft_tip(h),
            });
        }
        id
    }

    /// The rest of a preset's settings (`p`, its descriptor): smoothing, the blend mode and flow of
    /// its tool options, the texture, scatter and stamp count, size and opacity dynamics, colour
    /// dynamics.
    fn dynamics(&self, b: &mut BrushSettings, p: &Value) {
        let tool = p.part("toolOptions");
        if tool.and_then(|t| t.boolean("smoothing")) == Some(false) {
            b.smoothing = 0.0;
        }
        // the tool options' mode, else the preset's own (a dual brush's: how it combines)
        if let Some(mode) = tool
            .and_then(|t| t.enumerated("Md  "))
            .and_then(blend_of)
            .or_else(|| p.enumerated("BlnM").and_then(blend_of))
        {
            b.blend_mode = mode;
        }
        if let Some(flow) = tool.and_then(|t| t.long("flow")) {
            Setting::Flow.set(b, share(Some(f64::from(flow)), 1.0).unwrap_or(0.0));
        }
        // the texture, unless it is said to be off
        if p.boolean("useTexture") != Some(false) {
            if let Some(grain) =
                p.part("Txtr").and_then(|t| t.text("Idnt")).and_then(|id| self.grains.get(id.trim_end_matches('\0')))
            {
                b.grain = grain.clone();
            }
            if let Some(inv) = p.boolean("InvT") {
                b.grain_inverted = inv;
            }
            if let Some(each) = p.boolean("TxtC") {
                b.grain_mode = if each { GrainMode::PerStamp } else { GrainMode::PerStroke };
            }
            if let Some(mode) = p.enumerated("textureBlendMode").and_then(blend_of) {
                b.grain_blend_mode = mode;
            }
            b.grain_movement = 1.0;
            if let Some(s) = p.percent("textureScale") {
                let s = (s / 100.0) as f32;
                Setting::GrainScale.set(b, if s > 0.1 { s.min(10.0) } else { 0.1 });
            }
            if let Some(v) = p.long("textureBrightness") {
                let sign = if b.grain_inverted { -1.0 } else { 1.0 };
                Setting::GrainBrightness.set(b, sign * (v as f32 / 150.0).clamp(-1.0, 1.0));
            }
            if let Some(v) = p.long("textureContrast") {
                let over = if v >= 0 { 100.0 } else { 50.0 };
                Setting::GrainContrast.set(b, (v as f32 / over).clamp(-1.0, 1.0));
            }
            if let Some(d) = share(p.percent("textureDepth"), 1.0) {
                Setting::GrainDepth.set(b, d);
            }
        }
        // scatter and the stamp count's dynamics only with scatter on; the count itself always
        let scatter = p.boolean("useScatter") == Some(true);
        if let Some(sd) = p.part("scatterDynamics").filter(|_| scatter) {
            if let Some(j) = share(sd.percent("jitter"), 10.0) {
                Setting::Scatter.set(b, j);
            }
            if let Some(both) = p.boolean("bothAxes") {
                b.scatter_all_directions = both;
            }
            if control(sd) == Some(2) {
                Setting::ScatterPressure.set(b, reach(sd.percent("Mnm ")));
            }
        }
        if let Some(n) = p.double("Cnt ") {
            Setting::StampCount.set(b, n.trunc() as f32);
        }
        if let Some(cd) = p.part("countDynamics").filter(|_| scatter) {
            if let Some(j) = share(cd.percent("jitter"), 1.0) {
                Setting::StampCountJitter.set(b, j);
            }
            if control(cd) == Some(2) {
                Setting::StampCountPressure.set(b, reach(cd.percent("Mnm ")));
            }
        }
        // size: by pen pressure or tilt down to the preset's least diameter
        if let Some(sz) = p.part("szVr") {
            if let Some(j) = share(sz.percent("jitter"), 1.0) {
                Setting::SizeJitter.set(b, j);
            }
            match control(sz) {
                Some(2) => Setting::SizePressure.set(b, reach(p.percent("minimumDiameter"))),
                Some(3) => Setting::SizeTilt.set(b, reach(p.percent("minimumDiameter"))),
                _ => {}
            }
        }
        // opacity: its jitter, by pen pressure or tilt down to its least
        if let Some(op) = p.part("opVr") {
            if let Some(j) = share(op.percent("jitter"), 1.0) {
                Setting::FlowJitter.set(b, j);
            }
            match control(op) {
                Some(2) => Setting::OpacityPressure.set(b, reach(op.percent("Mnm "))),
                Some(3) => Setting::FlowTilt.set(b, reach(op.percent("Mnm "))),
                _ => {}
            }
        }
        // colour dynamics, when on: the two colours' mix and the hue, saturation and brightness
        if p.boolean("useColorDynamics") == Some(true)
            && let Some(cl) = p.part("clVr")
        {
            if let Some(j) = share(cl.percent("jitter"), 1.0) {
                Setting::ColourJitter.set(b, j);
            }
            if control(cl) == Some(2)
                && let Some(m) = cl.percent("Mnm ")
            {
                Setting::ColourPressure.set(b, reach(Some(m)));
            }
            if let Some(v) = share(p.percent("H   "), 1.0) {
                Setting::HueJitter.set(b, v);
            }
            if let Some(v) = share(p.percent("Strt"), 1.0) {
                Setting::SaturationJitter.set(b, v);
            }
            if let Some(v) = share(p.percent("Brgh"), 1.0) {
                Setting::BrightnessJitter.set(b, v);
            }
        }
    }
}

/// Our brushes for what a file holds: each preset (or, without presets, each tip) a new brush
/// from [`import_base`] with its preset's settings (see `Tips::settle`); a dual brush that is on
/// becomes its second brush (named "Unnamed", turned at random, combined by its own blend mode,
/// sized against the first by their diameters (a soft computed second tip by the share its round
/// keeps too): larger, its greatest size grown with it). Every tip and pattern becomes a picture
/// (in file order), then the pictures drawn for soft computed tips. `new_id` gives each brush and
/// picture an id.
pub fn brushes(abr: &Abr, mut new_id: impl FnMut() -> String) -> Imported {
    let mut tips = Tips { tips: HashMap::new(), grains: HashMap::new(), textures: Vec::new() };
    for t in &abr.tips {
        if tips.tips.contains_key(&t.id) {
            continue;
        }
        let id = new_id();
        tips.textures.push(PackTexture {
            id: id.clone(),
            name: String::new(),
            kind: TextureKind::Shape,
            width: t.width,
            height: t.height,
            grey: t.grey.clone(),
        });
        tips.tips.insert(t.id.clone(), (id, t.width, t.height));
    }
    for p in &abr.patterns {
        let id = new_id();
        tips.textures.push(PackTexture {
            id: id.clone(),
            name: p.name.clone(),
            kind: TextureKind::Grain,
            width: p.width,
            height: p.height,
            grey: p.grey.clone(),
        });
        tips.grains.entry(p.id.clone()).or_insert(id);
    }
    let mut brushes = Vec::new();
    let presets: Vec<Preset> = if abr.presets.is_empty() {
        abr.tips.iter().map(|t| Preset { tip: Some(t.id.clone()), ..Preset::default() }).collect()
    } else {
        abr.presets.clone()
    };
    for (k, p) in presets.iter().enumerate() {
        let name = if p.name.trim().is_empty() { format!("Brush {}", k + 1) } else { p.name.trim().to_owned() };
        let mut b = import_base();
        b.id = new_id();
        b.name = name;
        tips.settle(&mut b, p);
        if let Some(dp) = &p.dual {
            let mut d = import_base();
            d.id.clear();
            let soft = tips.settle(&mut d, dp);
            d.rotation_jitter = 1.0;
            // the second brush's own blend mode is how it combines with the first
            b.dual_blend_mode = std::mem::take(&mut d.blend_mode);
            if let (Some(dd), Some(pd)) = (dp.diameter, p.diameter)
                && pd > 0.0
            {
                let relative = soft * (dd / pd) as f32;
                b.relative_dual_size = relative;
                if relative > 1.0 {
                    let grown = (relative * b.max_size).ceil().max(d.max_size);
                    d.max_size = if grown > d.min_size + 1.0 { grown.min(MOST_DUAL_SIZE) } else { d.min_size + 1.0 };
                }
            }
            b.dual = Some(Box::new(d));
        }
        brushes.push(b);
    }
    Imported { brushes, textures: tips.textures }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn be16(v: u16) -> [u8; 2] {
        v.to_be_bytes()
    }

    fn be32(v: u32) -> [u8; 4] {
        v.to_be_bytes()
    }

    /// One sampled tip's entry, subversion 2, its values run-length packed when `packed`.
    fn tip_entry(id: &str, w: u32, h: u32, value: u8, packed: bool) -> Vec<u8> {
        let mut e = vec![id.len() as u8];
        e.extend_from_slice(id.as_bytes());
        e.extend(std::iter::repeat_n(0u8, 264));
        for v in [0u32, 0, h, w] {
            e.extend_from_slice(&be32(v));
        }
        e.extend_from_slice(&be16(8));
        e.push(u8::from(packed));
        if packed {
            // each row: one repeat run of `w` values
            let run = [(257 - w) as u8, value];
            for _ in 0..h {
                e.extend_from_slice(&be16(2));
            }
            for _ in 0..h {
                e.extend_from_slice(&run);
            }
        } else {
            e.extend(std::iter::repeat_n(value, (w * h) as usize));
        }
        let mut out = be32(e.len() as u32).to_vec();
        out.extend_from_slice(&e);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        out
    }

    fn section(key: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut s = b"8BIM".to_vec();
        s.extend_from_slice(key);
        s.extend_from_slice(&be32(data.len() as u32));
        s.extend_from_slice(data);
        s
    }

    /// A descriptor text: a count, then the units, ending with a nul (as written by the editors,
    /// and as the reference reads them).
    fn text(t: &str) -> Vec<u8> {
        let units: Vec<u16> = t.encode_utf16().chain(std::iter::once(0)).collect();
        let mut out = be32(units.len() as u32).to_vec();
        for u in units {
            out.extend_from_slice(&be16(u));
        }
        out
    }

    fn code_key(k: &str) -> Vec<u8> {
        let mut out = be32(0).to_vec();
        out.extend_from_slice(k.as_bytes());
        out
    }

    fn long_key(k: &str) -> Vec<u8> {
        let mut out = be32(k.len() as u32).to_vec();
        out.extend_from_slice(k.as_bytes());
        out
    }

    fn unit_float(unit: &str, v: f64) -> Vec<u8> {
        let mut out = b"UntF".to_vec();
        out.extend_from_slice(unit.as_bytes());
        out.extend_from_slice(&v.to_be_bytes());
        out
    }

    /// A descriptor with one preset named `name` over tip `tip`.
    fn desc(name: &str, tip: &str) -> Vec<u8> {
        let mut tipobj = b"Objc".to_vec();
        tipobj.extend(text(""));
        tipobj.extend(long_key("sampledBrush"));
        tipobj.extend_from_slice(&be32(5));
        tipobj.extend(code_key("Dmtr"));
        tipobj.extend(unit_float("#Pxl", 120.0));
        tipobj.extend(code_key("Spcn"));
        tipobj.extend(unit_float("#Prc", 25.0));
        tipobj.extend(code_key("Angl"));
        tipobj.extend(unit_float("#Ang", 90.0));
        tipobj.extend(long_key("flipX"));
        tipobj.extend_from_slice(b"bool");
        tipobj.push(0);
        tipobj.extend(long_key("sampledData"));
        tipobj.extend_from_slice(b"TEXT");
        tipobj.extend(text(tip));
        let mut preset = b"Objc".to_vec();
        preset.extend(text(""));
        preset.extend(code_key("brsP"));
        preset.extend_from_slice(&be32(2));
        preset.extend(code_key("Nm  "));
        preset.extend_from_slice(b"TEXT");
        preset.extend(text(name));
        preset.extend(code_key("Brsh"));
        preset.extend(tipobj);
        let mut d = be32(16).to_vec();
        d.extend(text(""));
        d.extend(code_key("null"));
        d.extend_from_slice(&be32(1));
        d.extend(code_key("Brsh"));
        d.extend_from_slice(b"VlLs");
        d.extend_from_slice(&be32(1));
        d.extend(preset);
        d
    }

    fn file(sections: &[Vec<u8>]) -> Vec<u8> {
        let mut f = be16(6).to_vec();
        f.extend_from_slice(&be16(2));
        for s in sections {
            f.extend_from_slice(s);
        }
        f
    }

    #[test]
    fn sampled_tips_and_presets_become_brushes_with_shapes() {
        let id = "$1234";
        let mut samp = tip_entry(id, 6, 4, 200, true);
        samp.extend(tip_entry("$raw", 3, 3, 255, false));
        let bytes = file(&[section(b"samp", &samp), section(b"desc", &desc("Chunky", id))]);
        let abr = read(&bytes).unwrap();
        assert_eq!(abr.tips.len(), 2);
        assert_eq!((abr.tips[0].width, abr.tips[0].height), (6, 4));
        assert!(abr.tips[0].grey.iter().all(|v| *v == 200));
        assert!(abr.tips[1].grey.iter().all(|v| *v == 255));
        assert_eq!(abr.presets.len(), 1);
        let p = &abr.presets[0];
        assert_eq!((p.name.as_str(), p.tip.as_deref()), ("Chunky", Some(id)));
        assert_eq!((p.diameter, p.spacing, p.angle), (Some(120.0), Some(25.0), Some(90.0)));
        let mut n = 0;
        let made = brushes(&abr, || {
            n += 1;
            format!("id{n}")
        });
        assert_eq!(made.brushes.len(), 1);
        let b = &made.brushes[0];
        assert_eq!(b.name, "Chunky");
        // the diameter left out, the size the new brush's; the angle not taken without its
        // dynamics
        assert_eq!((b.max_size, b.default_size), (512.0, 0.25));
        assert!((b.spacing - 0.25).abs() < 1e-6);
        assert_eq!(b.base_rotation, 0.0);
        assert!(b.pixel_perfect);
        // every tip a picture of its own size, no name, its id a new one (the unused one too)
        assert_eq!(made.textures.len(), 2);
        assert_eq!((made.textures[1].width, made.textures[1].height), (3, 3));
        let t = &made.textures[0];
        assert_eq!(b.shape, t.id);
        assert_eq!((t.name.as_str(), t.kind, t.width, t.height), ("", TextureKind::Shape, 6, 4));
        assert!(t.grey.iter().all(|v| *v == 200));
    }

    #[test]
    fn without_a_descriptor_each_tip_is_a_brush() {
        let bytes = file(&[section(b"samp", &tip_entry("$a", 2, 2, 9, false))]);
        let abr = read(&bytes).unwrap();
        let made = brushes(&abr, || "x".into());
        assert_eq!(made.brushes.len(), 1);
        assert_eq!(made.brushes[0].name, "Brush 1");
        assert_eq!(made.brushes[0].max_size, 512.0);
        assert_eq!((made.textures[0].width, made.textures[0].height), (2, 2));
    }

    fn key(k: &str) -> Vec<u8> {
        if k.len() == 4 { code_key(k) } else { long_key(k) }
    }

    fn obj(class: &str, items: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
        let mut out = b"Objc".to_vec();
        out.extend(text(""));
        out.extend(key(class));
        out.extend_from_slice(&be32(items.len() as u32));
        for (k, v) in items {
            out.extend(key(k));
            out.extend(v);
        }
        out
    }

    fn boolean(on: bool) -> Vec<u8> {
        let mut out = b"bool".to_vec();
        out.push(u8::from(on));
        out
    }

    fn text_value(t: &str) -> Vec<u8> {
        let mut out = b"TEXT".to_vec();
        out.extend(text(t));
        out
    }

    fn enum_value(kind: &str, v: &str) -> Vec<u8> {
        let mut out = b"enum".to_vec();
        out.extend(key(kind));
        out.extend(key(v));
        out
    }

    fn long(v: i32) -> Vec<u8> {
        let mut out = b"long".to_vec();
        out.extend_from_slice(&v.to_be_bytes());
        out
    }

    fn sampled(tip: &str, d: f64, s: f64, a: f64, rnd: f64, fx: bool, fy: bool) -> Vec<u8> {
        obj(
            "sampledBrush",
            vec![
                ("Dmtr", unit_float("#Pxl", d)),
                ("Angl", unit_float("#Ang", a)),
                ("Rndn", unit_float("#Prc", rnd)),
                ("Spcn", unit_float("#Prc", s)),
                ("flipX", boolean(fx)),
                ("flipY", boolean(fy)),
                ("sampledData", text_value(tip)),
            ],
        )
    }

    fn computed(d: f64, h: f64, s: f64, a: f64, rnd: f64) -> Vec<u8> {
        obj(
            "computedBrush",
            vec![
                ("Dmtr", unit_float("#Pxl", d)),
                ("Hrdn", unit_float("#Prc", h)),
                ("Angl", unit_float("#Ang", a)),
                ("Rndn", unit_float("#Prc", rnd)),
                ("Spcn", unit_float("#Prc", s)),
            ],
        )
    }

    fn dual(on: bool, brsh: Vec<u8>, mode: &str) -> Vec<u8> {
        obj(
            "dualBrush",
            vec![
                ("useDualBrush", boolean(on)),
                ("Flip", boolean(false)),
                ("Brsh", brsh),
                ("BlnM", enum_value("BlnM", mode)),
                ("useScatter", boolean(false)),
                ("Spcn", unit_float("#Prc", 100.0)),
            ],
        )
    }

    fn preset_obj(name: &str, brsh: Vec<u8>, rest: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
        let mut items = vec![("Nm  ", text_value(name)), ("Brsh", brsh)];
        items.extend(rest);
        obj("brushPreset", items)
    }

    fn desc_of(presets: Vec<Vec<u8>>) -> Vec<u8> {
        let mut d = be32(16).to_vec();
        d.extend(text(""));
        d.extend(code_key("null"));
        d.extend_from_slice(&be32(1));
        d.extend(code_key("Brsh"));
        d.extend_from_slice(b"VlLs");
        d.extend_from_slice(&be32(presets.len() as u32));
        for p in presets {
            d.extend(p);
        }
        d
    }

    /// The file imported on the iPad (2026-11-25), our own tips and values.
    fn measured_test_file() -> Vec<u8> {
        let (t1, t2) = ("7c000001-0000-4000-8000-0000e11195e1", "7c000002-0000-4000-8000-000000041a90");
        let mut samp = tip_entry(t1, 60, 40, 255, false);
        samp.extend(tip_entry(t2, 32, 32, 255, false));
        let presets = vec![
            preset_obj(
                "TC Dual A",
                sampled(t1, 60.0, 25.0, 30.0, 50.0, true, false),
                vec![("dualBrush", dual(true, sampled(t2, 30.0, 40.0, 45.0, 70.0, false, true), "Drkn"))],
            ),
            preset_obj(
                "TC Dual B",
                computed(40.0, 100.0, 10.0, 0.0, 40.0),
                vec![("dualBrush", dual(true, computed(120.0, 100.0, 20.0, 0.0, 100.0), "Mltp"))],
            ),
            preset_obj(
                "TC Dual Off",
                sampled(t1, 50.0, 15.0, 0.0, 100.0, false, false),
                vec![("dualBrush", dual(false, sampled(t2, 30.0, 40.0, 0.0, 100.0, false, false), "Drkn"))],
            ),
            preset_obj("TC Round 50", computed(30.0, 100.0, 12.0, 60.0, 50.0), vec![]),
        ];
        file(&[section(b"samp", &samp), section(b"patt", &[]), section(b"desc", &desc_of(presets))])
    }

    #[test]
    fn dual_brushes_and_roundness_read_as_measured() {
        // what the app made of the same file (its brushes pulled from its library): see each
        // assertion
        let abr = read(&measured_test_file()).unwrap();
        let mut n = 0;
        let made = brushes(&abr, || {
            n += 1;
            format!("id{n}")
        });
        let names: Vec<&str> = made.brushes.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["TC Dual A", "TC Dual B", "TC Dual Off", "TC Round 50"]);
        // two pictures, kept at 60 × 40 and 32 × 32, no names; Dual Off shares A's
        let sizes: Vec<(usize, usize, &str)> =
            made.textures.iter().map(|t| (t.width, t.height, t.name.as_str())).collect();
        assert_eq!(sizes, [(60, 40, ""), (32, 32, "")]);
        let (a, b, off, round) = (&made.brushes[0], &made.brushes[1], &made.brushes[2], &made.brushes[3]);
        // A: spacing 0.25, flipped across, not turned (no angle dynamics), size pressure 0, Pixel
        // Perfect on, 512 / 0.25 as a new brush
        assert_eq!(a.shape, made.textures[0].id);
        assert!((a.spacing - 0.25).abs() < 1e-6 && a.shape_flip_x && !a.shape_flip_y);
        assert_eq!((a.base_rotation, a.size_pressure, a.max_size, a.default_size), (0.0, 0.0, 512.0, 0.25));
        assert!(a.pixel_perfect);
        // its second brush: the ring, spacing 0.4, flipped up, turned at random, "Unnamed", Darken
        // (2), half the size (30 of 60), its greatest size left at 512
        let d = a.dual.as_deref().unwrap();
        assert_eq!(d.shape, made.textures[1].id);
        assert!((d.spacing - 0.4).abs() < 1e-6 && d.shape_flip_y && !d.shape_flip_x);
        assert_eq!((d.rotation_jitter, d.base_rotation, d.name.as_str()), (1.0, 0.0, "Unnamed"));
        assert_eq!((a.dual_blend_mode, a.dual_blend_mode.raw()), (BlendMode::Darken, 2));
        assert!((a.relative_dual_size - 0.5).abs() < 1e-6);
        assert_eq!(d.max_size, 512.0);
        // B: computed and whole (round), spacing 0.1; its second brush three times the size (120
        // of 40), so its greatest size grows to 3 × 512 = 1536; Multiply (3)
        assert_eq!(b.shape, ROUND_SHAPE);
        assert!((b.spacing - 0.1).abs() < 1e-6);
        let d = b.dual.as_deref().unwrap();
        assert!((d.spacing - 0.2).abs() < 1e-6);
        assert!((b.relative_dual_size - 3.0).abs() < 1e-6);
        assert_eq!((d.max_size, b.dual_blend_mode.raw()), (1536.0, 3));
        // Off: its dual brush off, so none
        assert!(off.dual.is_none());
        assert_eq!(off.shape, made.textures[0].id);
        assert!((off.spacing - 0.15).abs() < 1e-6);
        // Round 50: roundness left out (the round shape whole, nothing stretched), and its angle not
        // taken: the same brush as at roundness 100 but for its id
        assert_eq!(round.shape, ROUND_SHAPE);
        assert!((round.spacing - 0.12).abs() < 1e-6 && round.base_rotation == 0.0);
        let whole = {
            let presets = vec![preset_obj("TC Round 50", computed(30.0, 100.0, 12.0, 60.0, 100.0), vec![])];
            let f = file(&[section(b"desc", &desc_of(presets))]);
            brushes(&read(&f).unwrap(), || "id".into()).brushes.remove(0)
        };
        assert_eq!(*round, BrushSettings { id: round.id.clone(), ..whole });
    }

    #[test]
    fn the_angle_comes_with_its_dynamics_and_soft_tips_are_spaced_closer() {
        let dynamics = |control: i32| {
            obj("brVr", vec![("bVTy", long(control)), ("fStp", long(25)), ("jitter", unit_float("#Prc", 25.0))])
        };
        let presets = vec![
            preset_obj("Way", computed(30.0, 100.0, 10.0, 45.0, 100.0), vec![("angleDynamics", dynamics(6))]),
            preset_obj("Back", computed(30.0, 100.0, 10.0, 45.0, 100.0), vec![("angleDynamics", dynamics(3))]),
            preset_obj("Soft", computed(30.0, 0.0, 10.0, 0.0, 100.0), vec![]),
            preset_obj("Half", computed(30.0, 50.0, 10.0, 0.0, 100.0), vec![]),
        ];
        let f = file(&[section(b"desc", &desc_of(presets))]);
        let made = brushes(&read(&f).unwrap(), || "x".into());
        let (way, back, soft, half) = (&made.brushes[0], &made.brushes[1], &made.brushes[2], &made.brushes[3]);
        assert!((way.base_rotation - std::f32::consts::FRAC_PI_4).abs() < 1e-5);
        assert_eq!((way.rotation_jitter, way.rotation_behaviour), (0.25, 1.0));
        assert_eq!(back.rotation_behaviour, -1.0);
        // hardness 0: a picture of its own at 0.4 of the spacing; 50 %: 1 − 0.6 × ((√10 − 1) / 9)^0.7
        assert_eq!(soft.shape, format!("{SOFT_TIP_PREFIX}0.0"));
        assert_eq!(half.shape, format!("{SOFT_TIP_PREFIX}0.5"));
        assert!((soft.spacing - 0.04).abs() < 1e-5, "{}", soft.spacing);
        let t = ((10f32.sqrt() - 1.0) / 9.0).powf(0.7);
        assert!((half.spacing - 0.1 * (1.0 - 0.6 * t)).abs() < 1e-5, "{}", half.spacing);
    }

    #[test]
    fn every_blend_mode_code_maps_to_its_brush_mode() {
        // the reference's table from the descriptor's codes (in its order) to its brush modes
        let codes = [
            "Nrml",
            "Dslv",
            "Bhnd",
            "Mltp",
            "Drkn",
            "Lghn",
            "CDdg",
            "Scrn",
            "CBrn",
            "linearDodge",
            "linearBurn",
            "lighterColor",
            "darkerColor",
            "SftL",
            "HrdL",
            "vividLight",
            "linearLight",
            "pinLight",
            "Dfrn",
            "Xclu",
            "Sbtr",
            "blendDivide",
            "H",
            "Strt",
            "Clr",
            "Lmns",
            "Ovrl",
            "hardMix",
            "linearHeight",
            "Hght",
        ];
        let raw = [
            0, 0, 0, 3, 2, 7, 9, 8, 4, 10, 5, 11, 6, 13, 14, 15, 16, 17, 19, 20, 21, 22, 23, 24, 25, 26, 12, 18, 28, 27,
        ];
        for (code, r) in codes.iter().zip(raw) {
            assert_eq!(blend_of(code).map(BlendMode::raw), Some(r), "{code}");
        }
        assert_eq!(blend_of("Nope"), None);
    }

    #[test]
    fn old_odd_and_damaged_files_are_refused_or_cut_short() {
        assert_eq!(read(b"short"), Err(AbrError::NotAbr));
        let mut old = be16(2).to_vec();
        old.extend(std::iter::repeat_n(0u8, 30));
        assert_eq!(read(&old), Err(AbrError::Unsupported { version: 2, subversion: 0 }));
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend(std::iter::repeat_n(0u8, 30));
        assert_eq!(read(&png), Err(AbrError::NotAbr));
        let empty = file(&[section(b"patt", &[0; 8])]);
        assert_eq!(read(&empty), Err(AbrError::NoBrushes));
        // a tip cut off part way through is skipped; the file still reads
        let mut samp = tip_entry("$a", 4, 4, 1, false);
        let cut = samp.len() - 10;
        samp.truncate(cut);
        let bytes = file(&[section(b"samp", &samp), section(b"desc", &desc("A", "$missing"))]);
        let abr = read(&bytes).unwrap();
        assert!(abr.tips.is_empty());
        // a preset whose tip isn't there takes a computed tip (round, without a hardness)
        let kept = brushes(&abr, || "x".into());
        assert_eq!(kept.brushes.len(), 1);
        assert_eq!(kept.brushes[0].shape, ROUND_SHAPE);
        // every prefix of a good file reads or is refused without a panic
        let good = file(&[section(b"samp", &tip_entry("$1", 5, 5, 3, true)), section(b"desc", &desc("B", "$1"))]);
        for n in 0..good.len() {
            let _ = read(&good[..n]);
        }
    }

    /// Real files, when `ABR_CORPUS` names a folder of them (kept outside the repo).
    #[test]
    fn a_corpus_of_real_files_reads() {
        let Some(dir) = std::env::var_os("ABR_CORPUS") else { return };
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("abr")) {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            match read(&bytes) {
                Ok(abr) => {
                    let made = brushes(&abr, || "id".into());
                    let named: Vec<&str> = made.brushes.iter().take(5).map(|b| b.name.as_str()).collect();
                    // ABR_DUMP names where to write the first shapes' pictures, to look at
                    if let Some(out) = std::env::var_os("ABR_DUMP") {
                        for (k, t) in made.textures.iter().enumerate().take(12) {
                            let png =
                                crate::projfile::png::encode_grey(t.width as u32, t.height as u32, &t.grey).unwrap();
                            let mut name = out.clone();
                            name.push(format!("-{k}.png"));
                            std::fs::write(name, png).unwrap();
                        }
                    }
                    println!(
                        "{}: {} tips, {} presets, {} brushes, {} shapes; first {named:?}",
                        path.display(),
                        abr.tips.len(),
                        abr.presets.len(),
                        made.brushes.len(),
                        made.textures.len()
                    );
                    assert!(!made.brushes.is_empty());
                }
                Err(e) => println!("{}: {e:?}", path.display()),
            }
        }
    }

    #[test]
    fn packed_lines_unpack_to_their_length() {
        assert_eq!(unpack_bits(&[2, 1, 2, 3, 254, 7], 6), vec![1, 2, 3, 7, 7, 7]);
        assert_eq!(unpack_bits(&[128, 0, 5], 3), vec![5, 0, 0]);
        assert_eq!(unpack_bits(&[200], 4), vec![0, 0, 0, 0]);
    }

    /// A line run-length packed: repeats of up to 128 as one run, the rest copied.
    fn pack_line(line: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < line.len() {
            let mut n = 1;
            while i + n < line.len() && line[i + n] == line[i] && n < 128 {
                n += 1;
            }
            if n >= 2 {
                out.push((257 - n) as u8);
                out.push(line[i]);
                i += n;
            } else {
                let start = i;
                while i < line.len() && i - start < 128 && (i + 1 >= line.len() || line[i + 1] != line[i]) {
                    i += 1;
                }
                if i == start {
                    i += 1;
                }
                out.push((i - start - 1) as u8);
                out.extend_from_slice(&line[start..i]);
            }
        }
        out
    }

    /// A tip of any grey values, subversion 2, packed or raw.
    fn tip_of(id: &str, w: u32, h: u32, grey: &[u8], packed: bool) -> Vec<u8> {
        let mut e = vec![id.len() as u8];
        e.extend_from_slice(id.as_bytes());
        e.extend(std::iter::repeat_n(0u8, 264));
        for v in [0u32, 0, h, w] {
            e.extend_from_slice(&be32(v));
        }
        e.extend_from_slice(&be16(8));
        e.push(u8::from(packed));
        if packed {
            let lines: Vec<Vec<u8>> = grey.chunks(w as usize).map(pack_line).collect();
            for l in &lines {
                e.extend_from_slice(&be16(l.len() as u16));
            }
            for l in &lines {
                e.extend_from_slice(l);
            }
        } else {
            e.extend_from_slice(grey);
        }
        let mut out = be32(e.len() as u32).to_vec();
        out.extend_from_slice(&e);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        out
    }

    /// A pattern: grey (one plane) or RGB (three), 8-bit, its arrays packed or raw, then the two
    /// masks unwritten.
    fn pattern_of(id: &str, name: &str, w: u32, h: u32, planes: &[Vec<u8>], packed: bool) -> Vec<u8> {
        let mut e = be32(1).to_vec();
        e.extend_from_slice(&be32(if planes.len() == 1 { 1 } else { 3 }));
        e.extend_from_slice(&be16(h as u16));
        e.extend_from_slice(&be16(w as u16));
        e.extend(text(name));
        e.push(id.len() as u8);
        e.extend_from_slice(id.as_bytes());
        let mut list = Vec::new();
        for v in [0u32, 0, h, w] {
            list.extend_from_slice(&be32(v));
        }
        list.extend_from_slice(&be32(8 * planes.len() as u32));
        for plane in planes {
            let mut a = be32(8).to_vec();
            for v in [0u32, 0, h, w] {
                a.extend_from_slice(&be32(v));
            }
            a.extend_from_slice(&be16(8));
            a.push(u8::from(packed));
            if packed {
                let lines: Vec<Vec<u8>> = plane.chunks(w as usize).map(pack_line).collect();
                for l in &lines {
                    a.extend_from_slice(&be16(l.len() as u16));
                }
                for l in &lines {
                    a.extend_from_slice(l);
                }
            } else {
                a.extend_from_slice(plane);
            }
            list.extend_from_slice(&be32(1));
            list.extend_from_slice(&be32(a.len() as u32));
            list.extend(a);
        }
        for _ in 0..2 {
            list.extend_from_slice(&be32(0));
        }
        e.extend_from_slice(&be32(3));
        e.extend_from_slice(&be32(list.len() as u32));
        e.extend(list);
        let mut out = be32(e.len() as u32).to_vec();
        out.extend(e);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        out
    }

    fn double(v: f64) -> Vec<u8> {
        let mut out = b"doub".to_vec();
        out.extend_from_slice(&v.to_be_bytes());
        out
    }

    fn pct(v: f64) -> Vec<u8> {
        unit_float("#Prc", v)
    }

    /// A dynamic: what controls it, its jitter and least value (when given).
    fn dynamic(control: i32, jitter: f64, least: Option<f64>) -> Vec<u8> {
        let mut items = vec![("bVTy", long(control)), ("fStp", long(25)), ("jitter", pct(jitter))];
        if let Some(m) = least {
            items.push(("Mnm ", pct(m)));
        }
        obj("brVr", items)
    }

    const DYN_TIP: &str = "7c000011-0000-4000-8000-0000000d1a01";
    const UNUSED_TIP: &str = "7c000012-0000-4000-8000-0000000d1a02";
    const BIG_TIP: &str = "7c000013-0000-4000-8000-0000000d1a03";
    const GREY_PAT: &str = "7c000021-0000-4000-8000-0000000fa771";
    const RGB_PAT: &str = "7c000022-0000-4000-8000-0000000fa772";
    const BIG_PAT: &str = "7c000023-0000-4000-8000-0000000fa773";

    /// The file of our own tips, patterns and values for the import's dynamics, scatter, texture,
    /// colour dynamics and soft tips (imported on the iPad, 2026-11-25).
    fn dynamics_test_file() -> Vec<u8> {
        let ellipse: Vec<u8> = (0..40)
            .flat_map(|y| {
                (0..60).map(move |x| {
                    let (dx, dy) = ((x as f32 + 0.5 - 30.0) / 30.0, (y as f32 + 0.5 - 20.0) / 20.0);
                    (255.0 * ((1.0 - (dx * dx + dy * dy).sqrt()) * 8.0).clamp(0.0, 1.0)).round() as u8
                })
            })
            .collect();
        let mut samp = tip_of(DYN_TIP, 60, 40, &ellipse, false);
        samp.extend(tip_of(UNUSED_TIP, 16, 16, &[200; 256], false));
        // 1100 × 200, stripes 20 rows apart: fits 1024 × 186
        let big: Vec<u8> =
            (0..200u32).flat_map(|y| std::iter::repeat_n(if (y / 20) % 2 == 0 { 255 } else { 60 }, 1100)).collect();
        samp.extend(tip_of(BIG_TIP, 1100, 200, &big, true));
        // a grey pattern (a ramp across), an RGB one in quarters (red, green / blue, grey 128), a
        // large grey one in stripes
        let ramp: Vec<u8> = (0..32u32).flat_map(|_| (0..64u32).map(|x| (x * 4) as u8)).collect();
        let quarter =
            |c: [u8; 4]| -> Vec<u8> { (0..8).flat_map(|y| (0..8).map(move |x| c[(y / 4) * 2 + x / 4])).collect() };
        let rgb = [quarter([255, 0, 0, 128]), quarter([0, 255, 0, 128]), quarter([0, 0, 255, 128])];
        let stripes: Vec<u8> =
            (0..600u32).flat_map(|y| std::iter::repeat_n(if (y / 30) % 2 == 0 { 230 } else { 30 }, 1200)).collect();
        let mut patt = pattern_of(GREY_PAT, "TC Grey", 64, 32, &[ramp], false);
        patt.extend(pattern_of(RGB_PAT, "TC Colour", 8, 8, &rgb, false));
        patt.extend(pattern_of(BIG_PAT, "TC Big", 1200, 600, &[stripes], true));
        let txtr = |id: &str| obj("Ptrn", vec![("Nm  ", text_value("TC")), ("Idnt", text_value(id))]);
        let presets = vec![
            preset_obj(
                "TC Dyn",
                sampled(DYN_TIP, 60.0, 25.0, 0.0, 100.0, false, false),
                vec![
                    ("useTipDynamics", boolean(false)),
                    ("minimumDiameter", pct(25.0)),
                    ("szVr", dynamic(2, 30.0, None)),
                    ("opVr", dynamic(3, 10.0, Some(40.0))),
                    ("useScatter", boolean(true)),
                    ("bothAxes", boolean(false)),
                    ("scatterDynamics", dynamic(2, 250.0, Some(20.0))),
                    ("Cnt ", double(3.0)),
                    ("countDynamics", dynamic(2, 50.0, Some(60.0))),
                    ("useTexture", boolean(true)),
                    ("Txtr", txtr(GREY_PAT)),
                    ("InvT", boolean(true)),
                    ("TxtC", boolean(false)),
                    ("textureBlendMode", enum_value("BlnM", "Drkn")),
                    ("textureScale", pct(150.0)),
                    ("textureBrightness", long(75)),
                    ("textureContrast", long(-25)),
                    ("textureDepth", pct(60.0)),
                    ("useColorDynamics", boolean(true)),
                    ("clVr", dynamic(2, 20.0, Some(50.0))),
                    ("H   ", pct(10.0)),
                    ("Strt", pct(30.0)),
                    ("Brgh", pct(40.0)),
                    (
                        "toolOptions",
                        obj(
                            "toolOptions",
                            vec![
                                ("flow", long(40)),
                                ("smoothing", boolean(false)),
                                ("Md  ", enum_value("BlnM", "Mltp")),
                            ],
                        ),
                    ),
                ],
            ),
            preset_obj(
                "TC Soft 50",
                computed(40.0, 50.0, 20.0, 0.0, 100.0),
                vec![
                    ("useScatter", boolean(false)),
                    ("scatterDynamics", dynamic(0, 100.0, None)),
                    ("Cnt ", double(2.0)),
                    ("useColorDynamics", boolean(false)),
                    ("clVr", dynamic(0, 50.0, None)),
                    ("Txtr", txtr(RGB_PAT)),
                    ("textureScale", pct(5.0)),
                ],
            ),
            preset_obj(
                "TC Soft 0 Dual",
                computed(50.0, 0.0, 10.0, 0.0, 100.0),
                vec![(
                    "dualBrush",
                    obj(
                        "dualBrush",
                        vec![
                            ("useDualBrush", boolean(true)),
                            ("Flip", boolean(false)),
                            ("Brsh", computed(100.0, 25.0, 30.0, 0.0, 100.0)),
                            ("BlnM", enum_value("BlnM", "Scrn")),
                            ("useScatter", boolean(true)),
                            ("Spcn", pct(100.0)),
                            ("Cnt ", double(4.0)),
                            ("bothAxes", boolean(true)),
                            ("scatterDynamics", dynamic(0, 50.0, None)),
                            ("countDynamics", dynamic(0, 0.0, None)),
                        ],
                    ),
                )],
            ),
            preset_obj(
                "TC Missing Tip",
                sampled("7c0000ff-0000-4000-8000-000000000000", 30.0, 15.0, 0.0, 100.0, false, false),
                vec![],
            ),
            preset_obj(
                "TC Missing Soft",
                obj(
                    "sampledBrush",
                    vec![
                        ("Dmtr", unit_float("#Pxl", 30.0)),
                        ("Hrdn", pct(75.0)),
                        ("Spcn", pct(15.0)),
                        ("sampledData", text_value("7c0000fe-0000-4000-8000-000000000000")),
                    ],
                ),
                vec![],
            ),
            preset_obj(
                "TC Tex Off",
                computed(30.0, 100.0, 10.0, 0.0, 100.0),
                vec![
                    ("useTexture", boolean(false)),
                    ("Txtr", txtr(GREY_PAT)),
                    ("textureScale", pct(200.0)),
                    ("minimumDiameter", pct(0.0)),
                    ("szVr", dynamic(3, 0.0, None)),
                    ("opVr", dynamic(2, 0.0, None)),
                    ("useColorDynamics", boolean(true)),
                    ("clVr", dynamic(2, 0.0, None)),
                ],
            ),
        ];
        file(&[section(b"samp", &samp), section(b"patt", &patt), section(b"desc", &desc_of(presets))])
    }

    #[test]
    fn dynamics_scatter_texture_colour_and_soft_tips_read_as_the_import_maps_them() {
        let bytes = dynamics_test_file();
        // ABR_WRITE names where to write the file (to import it into the reference)
        if let Some(out) = std::env::var_os("ABR_WRITE") {
            std::fs::write(out, &bytes).unwrap();
        }
        let abr = read(&bytes).unwrap();
        let mut n = 0;
        let made = brushes(&abr, || {
            n += 1;
            format!("id{n}")
        });
        // every tip and pattern a picture in file order (the large ones fitted to 1024), then the
        // soft tips as first used
        let pictures: Vec<(&str, TextureKind, usize, usize)> =
            made.textures.iter().map(|t| (t.name.as_str(), t.kind, t.width, t.height)).collect();
        use TextureKind::{Grain, Shape};
        assert_eq!(
            pictures,
            [
                ("", Shape, 60, 40),
                ("", Shape, 16, 16),
                ("", Shape, 1024, 186),
                ("TC Grey", Grain, 64, 32),
                ("TC Colour", Grain, 8, 8),
                ("TC Big", Grain, 1024, 512),
                ("Hardness 0.5", Shape, 512, 512),
                ("Hardness 0", Shape, 512, 512),
                ("Hardness 0.25", Shape, 512, 512),
                ("Hardness 0.75", Shape, 512, 512),
            ]
        );
        let ids: Vec<&str> = made.textures.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(
            ids[6..],
            [
                "tooncraft.texture.shape.hardness_0.5",
                "tooncraft.texture.shape.hardness_0.0",
                "tooncraft.texture.shape.hardness_0.25",
                "tooncraft.texture.shape.hardness_0.75"
            ]
        );
        // the RGB pattern made grey as the reference made it: red, green, blue, grey 128
        let colour = &made.textures[4].grey;
        assert_eq!([colour[0], colour[7], colour[56], colour[63]], [130, 220, 70, 128]);
        // the large ones shrunk as smoothly as the reference's (its pictures down the first stripe
        // edge: tip 255 255 197 48 60 60 from row 16, pattern 230 230 238 174 18 30 from row 22):
        // flat parts the same, the edge's rows within 21 levels
        let tip_col: Vec<i32> = (16..22).map(|y| i32::from(made.textures[2].grey[y * 1024])).collect();
        let pat_col: Vec<i32> = (22..28).map(|y| i32::from(made.textures[5].grey[y * 1024])).collect();
        for (ours, theirs) in
            tip_col.iter().zip([255, 255, 197, 48, 60, 60]).chain(pat_col.iter().zip([230, 230, 238, 174, 18, 30]))
        {
            assert!((ours - theirs).abs() <= 21, "{tip_col:?} {pat_col:?}");
        }
        assert_eq!((tip_col[0], tip_col[5], pat_col[0], pat_col[5]), (255, 60, 230, 30));
        // the grey ramp kept as it was
        assert_eq!((made.textures[3].grey[0], made.textures[3].grey[63]), (0, 252));
        let b = |name: &str| made.brushes.iter().find(|b| b.name == name).unwrap();
        let close = |a: f32, b: f32| (a - b).abs() < 1e-5;

        let d = b("TC Dyn");
        assert_eq!(d.shape, ids[0]);
        assert!(close(d.spacing, 0.25));
        // the tool options: smoothing off, Multiply, flow 40
        assert_eq!((d.smoothing, d.blend_mode), (0.0, BlendMode::Multiply));
        assert!(close(d.flow, 0.4));
        // size by pressure down to the least diameter (25 %) whatever the tip dynamics' switch
        assert!(close(d.size_jitter, 0.3) && close(d.size_pressure, 0.75) && d.size_tilt == 0.0);
        // opacity by tilt down to 40 %
        assert!(close(d.flow_jitter, 0.1) && close(d.flow_tilt, 0.6) && d.opacity_pressure == 0.0);
        // scatter 250 %, one way, by pressure down to 20 %; three stamps, half jittered, by pressure
        // down to 60 %
        assert!(close(d.scatter, 2.5) && !d.scatter_all_directions && close(d.scatter_pressure, 0.8));
        assert!(d.stamp_count == 3.0 && close(d.stamp_count_jitter, 0.5) && close(d.stamp_count_pressure, 0.4));
        // the grey pattern, inverted, over the whole stroke, Darken, 150 %, brightness 75 inverted,
        // contrast −25 of 50, depth 60 %
        assert_eq!(d.grain, ids[3]);
        assert!(d.grain_inverted && d.grain_mode == GrainMode::PerStroke && d.grain_blend_mode == BlendMode::Darken);
        assert!(close(d.grain_scale, 1.5) && close(d.grain_brightness, -0.5) && close(d.grain_contrast, -0.5));
        assert!(close(d.grain_depth, 0.6) && d.grain_movement == 1.0);
        // colour dynamics: the two colours 20 %, by pressure down to 50 %; hue 10, saturation 30,
        // brightness 40
        assert!(close(d.colour_jitter, 0.2) && close(d.colour_pressure, 0.5));
        assert!(close(d.hue_jitter, 0.1) && close(d.saturation_jitter, 0.3) && close(d.brightness_jitter, 0.4));

        let s50 = b("TC Soft 50");
        assert_eq!(s50.shape, ids[6]);
        assert!(close(s50.spacing, softness(0.5).0 * 0.2));
        // scatter off: none; the count all the same; colour dynamics off: none; the texture on unless
        // said otherwise, its scale at least 10 %
        assert!(s50.scatter == 0.0 && s50.stamp_count == 2.0 && s50.colour_jitter == 0.0);
        assert_eq!(s50.grain, ids[4]);
        assert!(close(s50.grain_scale, 0.1));

        let s0 = b("TC Soft 0 Dual");
        assert_eq!(s0.shape, ids[7]);
        assert!(close(s0.spacing, 0.04));
        let dual = s0.dual.as_deref().unwrap();
        assert_eq!((dual.shape.as_str(), s0.dual_blend_mode), (ids[8], BlendMode::Screen));
        let f = softness(0.25).0;
        assert!(close(dual.spacing, f * 0.3));
        // sized by the diameters and by the share its soft round keeps: 0.6236 × 2
        assert!(close(s0.relative_dual_size, f * 2.0), "{}", s0.relative_dual_size);
        assert_eq!(dual.max_size, (f * 2.0 * 512.0).ceil());
        assert!(close(dual.scatter, 0.5) && dual.stamp_count == 4.0 && dual.scatter_all_directions);
        assert_eq!(dual.rotation_jitter, 1.0);

        // a sampled tip the file doesn't hold: a computed one (round, or soft by its hardness)
        assert_eq!(b("TC Missing Tip").shape, ROUND_SHAPE);
        assert!(close(b("TC Missing Tip").spacing, 0.15));
        assert_eq!(b("TC Missing Soft").shape, ids[9]);

        // the texture off: none of it; tilt down to 0 % is the whole reach; pressure with no least is
        // the whole reach; colour pressure only with a least given
        let off = b("TC Tex Off");
        assert!(off.grain == crate::brush::PLAIN_GRAIN && off.grain_scale == 1.0);
        assert!(off.size_tilt == 1.0 && off.opacity_pressure == 1.0 && off.colour_pressure == 0.0);
    }

    #[test]
    fn a_soft_tip_is_a_round_blurred_by_its_softness() {
        // hardness 0.5: the round keeps f = 1 − 0.6 t^0.7 of itself (t = 0.2403, f = 0.7789)
        let (f, t) = softness(0.5);
        assert!((t - 0.240_3).abs() < 1e-3 && (f - 0.778_9).abs() < 1e-3, "{f} {t}");
        let side = SOFT_TIP_SIDE;
        // the reference's pictures along a radius from the middle (at 0, 40, 80, ... 255 pixels),
        // pulled from its library: ours within 2 levels
        let measured: [(f32, [i32; 10]); 4] = [
            (0.0, [245, 225, 153, 59, 11, 1, 0, 0, 0, 0]),
            (0.25, [255, 255, 252, 213, 99, 15, 4, 1, 0, 0]),
            (0.5, [255, 255, 255, 255, 245, 83, 16, 1, 0, 0]),
            (0.75, [255, 255, 255, 255, 255, 254, 134, 1, 0, 0]),
        ];
        for (h, theirs) in measured {
            let pic = soft_tip(h);
            assert_eq!(pic.len(), side * side);
            let ours: Vec<i32> = [0usize, 40, 80, 120, 160, 200, 220, 240, 250, 255]
                .iter()
                .map(|r| i32::from(pic[(side / 2) * side + side / 2 + r]))
                .collect();
            for (o, m) in ours.iter().zip(theirs) {
                assert!((o - m).abs() <= 2, "hardness {h}: {ours:?} against {theirs:?}");
            }
        }
        let pic = soft_tip(0.5);
        // softer: wider and fainter at the same place
        let soft = soft_tip(0.0);
        assert!(soft[(side / 2) * side + side / 2 + 60] < pic[(side / 2) * side + side / 2 + 60]);
        // nearly whole: a hard edge within a couple of pixels
        let hard = soft_tip(0.99);
        let row = &hard[(side / 2) * side + side / 2..(side / 2 + 1) * side];
        let ramp = row.iter().filter(|v| **v > 10 && **v < 245).count();
        assert!(ramp <= 3, "{ramp}");
    }
}
