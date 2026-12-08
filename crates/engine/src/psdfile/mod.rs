//! Reading a layered PSD (or its large form, PSB), after the public description of the format:
//! the header, the image resources, every layer record (its rectangle, channels, mode, opacity,
//! flags, masks, name and blocks of extra information), the file's own extra information and the
//! flattened picture. Nothing is decoded until asked for: the channels stay the file's bytes, and
//! [`Psd::layer_pixels`] and [`Psd::merged_pixels`] turn them into straight RGBA at 8 bits a
//! channel from any depth (1, 8, 16 or 32 bits) and colour mode, packed raw, by PackBits or by
//! zlib with or without prediction.
//!
//! The reader never trusts a length: anything that runs past what holds it is refused as damaged,
//! and pictures are only decoded within the limits given.

pub mod build;
pub mod canvas;
pub mod descriptor;
pub mod engine_data;
mod pixels;
pub mod placed;
pub mod shape;
pub mod text;
pub mod timing;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod written_tests;

pub use pixels::Plane;

/// Why a PSD can't be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PsdError {
    /// Not a PSD, or cut short or damaged where it says.
    Damaged(String),
    /// Of a channel count not read (the count).
    ChannelCount(u16),
    /// Of a depth not read (bits a channel).
    BitDepth(u16),
    /// Of a colour mode not read.
    ColourMode(u16),
    /// Its pictures packed in a way not read.
    Compression(u16),
    /// Called off while it was taken in.
    Cancelled,
}

impl std::fmt::Display for PsdError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PsdError::Damaged(why) => write!(f, "the file is damaged or isn't a PSD ({why})"),
            PsdError::ChannelCount(n) => write!(f, "PSD files with a channel count of {n} can't be imported"),
            PsdError::BitDepth(n) => write!(f, "PSD files with a bit depth of {n} can't be imported"),
            PsdError::ColourMode(_) => write!(f, "the colour mode of this PSD file can't be imported"),
            PsdError::Compression(_) => write!(f, "the way this PSD file's pictures are packed can't be read"),
            PsdError::Cancelled => write!(f, "the import was called off"),
        }
    }
}

impl std::error::Error for PsdError {}

fn damaged(why: &str) -> PsdError {
    PsdError::Damaged(why.to_owned())
}

/// A PSD's colour modes, by their numbers in the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColourMode {
    Bitmap,
    Grayscale,
    Indexed,
    Rgb,
    Cmyk,
    Multichannel,
    Duotone,
    Lab,
}

impl ColourMode {
    fn from_raw(v: u16) -> Option<ColourMode> {
        Some(match v {
            0 => ColourMode::Bitmap,
            1 => ColourMode::Grayscale,
            2 => ColourMode::Indexed,
            3 => ColourMode::Rgb,
            4 => ColourMode::Cmyk,
            7 => ColourMode::Multichannel,
            8 => ColourMode::Duotone,
            9 => ColourMode::Lab,
            _ => return None,
        })
    }

    /// How many channels make its colour (before any transparency).
    pub fn colour_channels(self) -> usize {
        match self {
            ColourMode::Bitmap | ColourMode::Grayscale | ColourMode::Indexed | ColourMode::Duotone => 1,
            ColourMode::Rgb | ColourMode::Lab | ColourMode::Multichannel => 3,
            ColourMode::Cmyk => 4,
        }
    }
}

/// One image resource: its id, name and bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resource<'a> {
    pub id: u16,
    pub name: String,
    pub data: &'a [u8],
}

/// One block of extra information: its key and bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block<'a> {
    pub key: [u8; 4],
    pub data: &'a [u8],
}

/// One channel of a layer: its id (0, 1, 2… the colour's; −1 transparency; −2 the layer's mask;
/// −3 its real mask) and its bytes (how they are packed, then the data).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel<'a> {
    pub id: i16,
    pub data: &'a [u8],
}

/// A layer's mask as its record describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerMask {
    /// Top, left, bottom, right.
    pub rect: [i32; 4],
    /// The value outside the rectangle (0 or 255).
    pub default: u8,
    /// 1 its position relative to the layer, 2 turned off, 4 inverted when blending.
    pub flags: u8,
}

impl LayerMask {
    pub fn disabled(&self) -> bool {
        self.flags & 2 != 0
    }
}

/// A folder's start or end, from a record's divider block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Divider {
    /// A folder's start (its record is the folder's): open or closed, its blend key, and its sub-type
    /// (1 for a timeline's scene group).
    Start { open: bool, blend: Option<[u8; 4]>, sub: u32 },
    /// The end of a folder (the hidden record under what a folder holds).
    End,
}

/// One layer record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record<'a> {
    /// Top, left, bottom, right, in canvas pixels.
    pub rect: [i32; 4],
    pub channels: Vec<Channel<'a>>,
    /// The blend mode's key (`norm`, `mul `…).
    pub blend: [u8; 4],
    pub opacity: u8,
    /// Clipped to the layer under it.
    pub clipping: bool,
    /// 1 transparency protected, 2 hidden, 8 bit 4 useful, 16 pixel data irrelevant.
    pub flags: u8,
    pub mask: Option<LayerMask>,
    /// The real mask (with a vector mask besides, this is the pixel one).
    pub real_mask: Option<LayerMask>,
    /// Its name: in full from its Unicode block, else the short one.
    pub name: String,
    pub blocks: Vec<Block<'a>>,
}

impl<'a> Record<'a> {
    pub fn hidden(&self) -> bool {
        self.flags & 2 != 0
    }

    /// The first block of `key`.
    pub fn block(&self, key: &[u8; 4]) -> Option<&'a [u8]> {
        self.blocks.iter().find(|b| &b.key == key).map(|b| b.data)
    }

    /// Its divider, if it is a folder's start or end.
    pub fn divider(&self) -> Option<Divider> {
        let data = self.block(b"lsct").or_else(|| self.block(b"lsdk"))?;
        let mut c = Cursor::new(data);
        let kind = c.u32().ok()?;
        let mut blend = None;
        let mut sub = 0;
        if c.left() >= 8 && c.take(4).ok() == Some(b"8BIM".as_slice()) {
            blend = c.key().ok();
            if c.left() >= 4 {
                sub = c.u32().unwrap_or(0);
            }
        }
        match kind {
            1 => Some(Divider::Start { open: true, blend, sub }),
            2 => Some(Divider::Start { open: false, blend, sub }),
            3 => Some(Divider::End),
            _ => None,
        }
    }

    /// The width and height of its rectangle (none when empty or absurd).
    pub fn size(&self) -> Option<(u32, u32)> {
        rect_size(self.rect)
    }

    /// Its fill opacity, 0..255 (255 without one).
    pub fn fill_opacity(&self) -> u8 {
        self.block(b"iOpa").and_then(|d| d.first().copied()).unwrap_or(255)
    }

    /// Its id in the file, if it has one.
    pub fn layer_id(&self) -> Option<u32> {
        self.block(b"lyid").and_then(|d| Cursor::new(d).u32().ok())
    }

    /// Its protection flags (1 transparency, 2 pixels, 4 position; 0x80000000 all).
    pub fn protection(&self) -> u32 {
        self.block(b"lspf").and_then(|d| Cursor::new(d).u32().ok()).unwrap_or(0)
    }

    /// The channel of `id`.
    pub fn channel(&self, id: i16) -> Option<&Channel<'a>> {
        self.channels.iter().find(|c| c.id == id)
    }
}

/// The width and height of a rectangle (top, left, bottom, right); none when empty or absurd.
pub fn rect_size([top, left, bottom, right]: [i32; 4]) -> Option<(u32, u32)> {
    let w = u32::try_from(i64::from(right) - i64::from(left)).ok()?;
    let h = u32::try_from(i64::from(bottom) - i64::from(top)).ok()?;
    (w > 0 && h > 0 && w <= MAX_SIDE && h <= MAX_SIDE).then_some((w, h))
}

/// The widest or tallest picture read, PSB's own limit.
pub const MAX_SIDE: u32 = 300_000;

/// A whole PSD as read: everything but the pixels decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Psd<'a> {
    /// The large form (PSB).
    pub big: bool,
    pub channels: u16,
    pub width: u32,
    pub height: u32,
    /// Bits a channel: 1, 8, 16 or 32.
    pub depth: u16,
    pub mode: ColourMode,
    /// The colour mode data: an indexed file's palette (256 reds, greens, blues).
    pub mode_data: &'a [u8],
    pub resources: Vec<Resource<'a>>,
    /// Its layer records, the bottom one first (as the file lists them).
    pub records: Vec<Record<'a>>,
    /// The file's own blocks of extra information.
    pub globals: Vec<Block<'a>>,
    /// The flattened picture: how it is packed, then the data (none when the file ends first).
    pub merged: Option<&'a [u8]>,
}

/// Reads bytes from the front, never past the end.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(bytes: &'a [u8]) -> Cursor<'a> {
        Cursor { bytes, at: 0 }
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn left(&self) -> usize {
        self.bytes.len().saturating_sub(self.at)
    }

    pub fn rest(&self) -> &'a [u8] {
        self.bytes.get(self.at..).unwrap_or_default()
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8], PsdError> {
        let end = self.at.checked_add(n).ok_or_else(|| damaged("a length overflows"))?;
        let s = self.bytes.get(self.at..end).ok_or_else(|| damaged("it ends early"))?;
        self.at = end;
        Ok(s)
    }

    pub fn skip(&mut self, n: usize) -> Result<(), PsdError> {
        self.take(n).map(|_| ())
    }

    pub fn u8(&mut self) -> Result<u8, PsdError> {
        Ok(self.take(1)?.first().copied().unwrap_or(0))
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], PsdError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    pub fn u16(&mut self) -> Result<u16, PsdError> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    pub fn i16(&mut self) -> Result<i16, PsdError> {
        Ok(i16::from_be_bytes(self.array()?))
    }

    pub fn u32(&mut self) -> Result<u32, PsdError> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    pub fn i32(&mut self) -> Result<i32, PsdError> {
        Ok(i32::from_be_bytes(self.array()?))
    }

    pub fn u64(&mut self) -> Result<u64, PsdError> {
        Ok(u64::from_be_bytes(self.array()?))
    }

    pub fn f64(&mut self) -> Result<f64, PsdError> {
        Ok(f64::from_be_bytes(self.array()?))
    }

    pub fn key(&mut self) -> Result<[u8; 4], PsdError> {
        self.array()
    }

    /// A length of 4 bytes, or 8 in a PSB.
    pub fn length(&mut self, big: bool) -> Result<usize, PsdError> {
        let n = if big { self.u64()? } else { u64::from(self.u32()?) };
        usize::try_from(n).map_err(|_| damaged("a length is too large"))
    }

    /// A Unicode string: its count of UTF-16 units, then them (a trailing nul dropped).
    pub fn unicode(&mut self) -> Result<String, PsdError> {
        let n = self.u32()? as usize;
        let bytes = self.take(n.checked_mul(2).ok_or_else(|| damaged("a string is too long"))?)?;
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|&p| u16::from_be_bytes(p)).collect();
        let mut s = String::from_utf16_lossy(&units);
        while s.ends_with('\0') {
            s.pop();
        }
        Ok(s)
    }

    /// A Pascal string: its length byte, then its bytes (read as UTF-8, else Latin-1).
    pub fn pascal(&mut self) -> Result<String, PsdError> {
        let n = self.u8()? as usize;
        Ok(text_of(self.take(n)?))
    }
}

/// Bytes as text: UTF-8 when they are, else Latin-1.
fn text_of(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}

/// The keys whose blocks have 8-byte lengths in a PSB.
const LONG_KEYS: [&[u8; 4]; 14] = [
    b"LMsk", b"Lr16", b"Lr32", b"Layr", b"Mt16", b"Mt32", b"Mtrn", b"Alph", b"FMsk", b"lnk2", b"FEid", b"FXid",
    b"PxSD", b"lnkE",
];

/// Reads blocks of extra information from `c` until `end`: each a signature, a key, a length and
/// the data. Writers pad differently (to 2 or 4, inside the length or after it): padding between
/// blocks is stepped over.
fn blocks<'a>(c: &mut Cursor<'a>, end: usize, big: bool) -> Result<Vec<Block<'a>>, PsdError> {
    let mut out = Vec::new();
    loop {
        // step over up to three bytes of padding before the next signature
        let mut found = false;
        for pad in 0..4 {
            let at = c.at() + pad;
            if at + 12 > end {
                break;
            }
            let sig = c.bytes.get(at..at + 4);
            if sig == Some(b"8BIM".as_slice()) || sig == Some(b"8B64".as_slice()) {
                c.skip(pad)?;
                found = true;
                break;
            }
        }
        if !found {
            break;
        }
        c.skip(4)?;
        let key = c.key()?;
        let len = c.length(big && LONG_KEYS.contains(&&key))?;
        if c.at().saturating_add(len) > end {
            return Err(damaged("a block runs past its section"));
        }
        out.push(Block { key, data: c.take(len)? });
    }
    Ok(out)
}

impl<'a> Psd<'a> {
    /// Reads `bytes` as a PSD or PSB: its structure, not yet its pixels.
    pub fn read(bytes: &'a [u8]) -> Result<Psd<'a>, PsdError> {
        let mut c = Cursor::new(bytes);
        if c.take(4).ok() != Some(b"8BPS".as_slice()) {
            return Err(damaged("no PSD signature"));
        }
        let big = match c.u16()? {
            1 => false,
            2 => true,
            _ => return Err(damaged("an unknown version")),
        };
        c.skip(6)?;
        let channels = c.u16()?;
        let height = c.u32()?;
        let width = c.u32()?;
        let depth = c.u16()?;
        let raw_mode = c.u16()?;
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(damaged("an impossible size"));
        }
        let mode = ColourMode::from_raw(raw_mode).ok_or(PsdError::ColourMode(raw_mode))?;
        let n = c.u32()? as usize;
        let mode_data = c.take(n)?;

        // image resources
        let n = c.u32()? as usize;
        let section = c.take(n)?;
        let resources = resources(section)?;

        // layers and masks
        let n = c.length(big)?;
        let section_start = c.at();
        let section = c.take(n)?;
        let (records, globals) =
            if section.is_empty() { (Vec::new(), Vec::new()) } else { layers(bytes, section_start, n, big)? };

        let merged = (c.left() >= 2).then(|| c.rest());
        Ok(Psd { big, channels, width, height, depth, mode, mode_data, resources, records, globals, merged })
    }

    /// The resource of `id`.
    pub fn resource(&self, id: u16) -> Option<&'a [u8]> {
        self.resources.iter().find(|r| r.id == id).map(|r| r.data)
    }

    /// The file's own block of `key`.
    pub fn global(&self, key: &[u8; 4]) -> Option<&'a [u8]> {
        self.globals.iter().find(|b| &b.key == key).map(|b| b.data)
    }

    /// Whether the file says it holds a real flattened picture (its version resource; files without
    /// one are taken to).
    pub fn has_merged_flag(&self) -> bool {
        match self.resource(1057) {
            Some(d) => d.get(4).is_none_or(|&b| b != 0),
            None => true,
        }
    }
}

/// The image resources of `section`.
fn resources(section: &[u8]) -> Result<Vec<Resource<'_>>, PsdError> {
    let mut c = Cursor::new(section);
    let mut out = Vec::new();
    while c.left() >= 12 {
        let sig = c.take(4)?;
        if !matches!(sig, b"8BIM" | b"MeSa" | b"AgHg" | b"PHUT" | b"DCSR") {
            return Err(damaged("a resource without its signature"));
        }
        let id = c.u16()?;
        let n = c.u8()? as usize;
        let name = text_of(c.take(n)?);
        // the name's length byte and bytes padded to an even count
        if (n + 1) % 2 == 1 {
            c.skip(1)?;
        }
        let size = c.u32()? as usize;
        let data = c.take(size)?;
        if size % 2 == 1 && c.left() > 0 {
            c.skip(1)?;
        }
        out.push(Resource { id, name, data });
    }
    Ok(out)
}

/// The layer records and the file's own blocks of the layer and mask section (`n` bytes from
/// `start` in `bytes`).
fn layers(bytes: &[u8], start: usize, n: usize, big: bool) -> Result<(Vec<Record<'_>>, Vec<Block<'_>>), PsdError> {
    let end = start.checked_add(n).ok_or_else(|| damaged("a length overflows"))?;
    let mut c = Cursor { bytes: bytes.get(..end).ok_or_else(|| damaged("it ends early"))?, at: start };
    let info_len = c.length(big)?;
    let info_start = c.at();
    let mut records = if info_len > 0 {
        let info_end = info_start.checked_add(info_len).ok_or_else(|| damaged("a length overflows"))?;
        if info_end > end {
            return Err(damaged("the layers run past their section"));
        }
        let mut inner = Cursor { bytes: bytes.get(..info_end).unwrap_or_default(), at: info_start };
        let r = layer_info(&mut inner, big)?;
        c.at = info_end;
        r
    } else {
        Vec::new()
    };
    // the global layer mask
    if c.left() >= 4 {
        let n = c.u32()? as usize;
        c.skip(n.min(c.left()))?;
    }
    let globals = blocks(&mut c, end, big)?;
    // a deep file's layers are in a block of their own
    if records.is_empty()
        && let Some(b) = globals.iter().find(|b| matches!(&b.key, b"Lr16" | b"Lr32" | b"Layr"))
    {
        let mut inner = Cursor::new(b.data);
        records = layer_info(&mut inner, big)?;
    }
    Ok((records, globals))
}

/// The records and their channels' data of a layer info section (after its length).
fn layer_info<'a>(c: &mut Cursor<'a>, big: bool) -> Result<Vec<Record<'a>>, PsdError> {
    if c.left() < 2 {
        return Ok(Vec::new());
    }
    let count = c.i16()?.unsigned_abs() as usize;
    let mut records = Vec::with_capacity(count.min(4096));
    let mut lengths = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        let (r, l) = record(c, big)?;
        records.push(r);
        lengths.push(l);
    }
    for (r, ls) in records.iter_mut().zip(&lengths) {
        for (ch, &len) in r.channels.iter_mut().zip(ls) {
            ch.data = c.take(len)?;
        }
    }
    Ok(records)
}

/// One layer record, and its channels' data lengths (their data follows all records).
fn record<'a>(c: &mut Cursor<'a>, big: bool) -> Result<(Record<'a>, Vec<usize>), PsdError> {
    let rect = [c.i32()?, c.i32()?, c.i32()?, c.i32()?];
    let n = c.u16()? as usize;
    if n > 56 {
        return Err(damaged("a layer has too many channels"));
    }
    let mut channels = Vec::with_capacity(n);
    let mut lengths = Vec::with_capacity(n);
    for _ in 0..n {
        let id = c.i16()?;
        lengths.push(c.length(big)?);
        channels.push(Channel { id, data: &[] });
    }
    if c.take(4)? != b"8BIM" {
        return Err(damaged("a layer record without its blend signature"));
    }
    let blend = c.key()?;
    let opacity = c.u8()?;
    // clipped only by a 1 (other values aren't clipping)
    let clipping = c.u8()? == 1;
    let flags = c.u8()?;
    c.skip(1)?;
    let extra = c.u32()? as usize;
    let extra_end = c.at().checked_add(extra).ok_or_else(|| damaged("a length overflows"))?;
    if extra_end > c.bytes.len() {
        return Err(damaged("a layer record runs past its section"));
    }
    // the mask
    let mask_len = c.u32()? as usize;
    let mask_data = c.take(mask_len)?;
    let (mask, real_mask) = masks(mask_data, channels.iter().any(|ch| ch.id == -3));
    // blending ranges
    let n = c.u32()? as usize;
    c.skip(n)?;
    // the name, padded to 4 with its length byte
    let name_start = c.at();
    let mut name = c.pascal()?;
    let used = c.at() - name_start;
    let pad = (4 - used % 4) % 4;
    if c.at() + pad <= extra_end {
        c.skip(pad)?;
    }
    let mut inner = Cursor { bytes: c.bytes.get(..extra_end).unwrap_or_default(), at: c.at() };
    let blocks = blocks(&mut inner, extra_end, big)?;
    c.at = extra_end;
    if let Some(d) = blocks.iter().find(|b| &b.key == b"luni")
        && let Ok(full) = Cursor::new(d.data).unicode()
    {
        name = full;
    }
    Ok((Record { rect, channels, blend, opacity, clipping, flags, mask, real_mask, name, blocks }, lengths))
}

/// A record's mask data: its mask, and its real mask when it has both a vector and a pixel one
/// (`real`: the record has the real mask's channel, −3). The real mask's flags, background and
/// rectangle come right after the first mask's flags (the files have them there, whatever the
/// description says), then the mask's parameters.
fn masks(d: &[u8], real: bool) -> (Option<LayerMask>, Option<LayerMask>) {
    let mut c = Cursor::new(d);
    let read = |c: &mut Cursor<'_>| -> Option<LayerMask> {
        let rect = [c.i32().ok()?, c.i32().ok()?, c.i32().ok()?, c.i32().ok()?];
        Some(LayerMask { rect, default: 0, flags: 0 })
    };
    let Some(mut first) = read(&mut c) else { return (None, None) };
    first.default = c.u8().unwrap_or(0);
    first.flags = c.u8().unwrap_or(0);
    if !real || d.len() < 36 {
        return (Some(first), None);
    }
    let flags = c.u8().unwrap_or(0);
    let default = c.u8().unwrap_or(0);
    let real = read(&mut c).map(|m| LayerMask { default, flags, ..m });
    (Some(first), real)
}
