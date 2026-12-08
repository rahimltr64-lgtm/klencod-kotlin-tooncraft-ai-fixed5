//! The fonts text layers are drawn in: the faces we can draw with, and the resolver from a layer's
//! font name to the face that draws it.
//!
//! A text layer names its font by one string: a font's PostScript name, or "System Font" and a
//! style label for the platform's interface font at a weight. Built in are Inter's four weights
//! (SIL Open Font License 1.1, `assets/fonts`); Inter stands in for the interface font and for any
//! named font we don't have, at the weight and slant the name asks for. More faces are registered
//! while the app runs: the fonts the user imported (kept in the app's Fonts folder) and the
//! system's fonts where the platform lets us read them. A registered file's names are read from
//! its header and name tables alone; the rest of it only when the face is first drawn. The name a
//! layer keeps is never changed, so files keep it.
//!
//! A character the font lacks is drawn by another face, as the system's text engine falls back:
//! the interface font (Inter, at the weight asked for) first, then the platform's own fallback
//! faces in its order (those for the reader's languages first where several have it), then any
//! face we have that holds it. Only when none does is the font's own missing-glyph box drawn. An
//! emoji (a character shown as a picture by default, or one asked to be by its selector) is drawn
//! by a face with colour glyphs where one has it.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
use ttf_parser::{Face, GlyphId, PlatformId, Tag, name_id};

static INTER_REGULAR: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf");
static INTER_MEDIUM: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Medium.ttf");
static INTER_SEMIBOLD: &[u8] = include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf");
static INTER_BOLD: &[u8] = include_bytes!("../../../../assets/fonts/Inter-Bold.ttf");

/// The built-in faces' files (the interface's font too), lightest first.
pub const BUILT_IN: [&[u8]; 4] = [INTER_REGULAR, INTER_MEDIUM, INTER_SEMIBOLD, INTER_BOLD];

/// The font a new text layer names.
pub const DEFAULT_FONT: &str = "Helvetica";

/// The start of the names that mean the interface font ("System Font Bold").
pub const SYSTEM_FONT: &str = "System Font";

/// The interface font's style labels, in the order the Style list shows them.
pub const SYSTEM_STYLES: [&str; 18] = [
    "Regular",
    "Italic",
    "Thin",
    "Thin Italic",
    "ExtraLight",
    "ExtraLight Italic",
    "Light",
    "Light Italic",
    "Medium",
    "Medium Italic",
    "SemiBold",
    "SemiBold Italic",
    "Bold",
    "Bold Italic",
    "ExtraBold",
    "ExtraBold Italic",
    "Heavy",
    "Heavy Italic",
];

/// The interface font's line, ascent to descent, in ems.
pub const SYSTEM_LINE_HEIGHT: f32 = 1.1933;

/// How far an upright face is slanted to stand in for an italic one we don't have: about ten
/// degrees (across per unit up).
pub const STAND_IN_SLANT: f32 = 0.176_327;

/// The endings of the font files registered from a folder: TrueType and OpenType files and
/// collections of them.
pub const FONT_ENDINGS: [&str; 4] = ["ttf", "otf", "ttc", "otc"];

/// The most faces read from one collection file.
const MOST_FACES: u32 = 256;
/// The most bytes read of one table while registering (longer ones are cut there).
const MOST_TABLE: u32 = 1 << 20;
/// The largest font file read whole.
const MOST_FILE: u64 = 512 << 20;
/// The most files looked at in one folder's tree.
const MOST_FILES: usize = 20_000;
/// The most bytes read of a character map while finding what a face holds.
const MOST_CMAP: u32 = 16 << 20;

/// Where a face's file is.
enum Source {
    /// Built into the app.
    Built(&'static [u8]),
    /// A file, read when the face is first drawn (none if it can't be read then).
    File { path: PathBuf, loaded: OnceLock<Option<Box<[u8]>>> },
}

/// One face we can draw with: where its file is and what it says it is.
pub struct FaceEntry {
    source: Source,
    /// Its place in a collection file (0 in a file of one face).
    pub index: u32,
    pub postscript: String,
    pub family: String,
    pub style: String,
    /// 100 (thin) to 900 (heavy).
    pub weight: u16,
    pub italic: bool,
    /// It has glyphs in colours of their own (colour layers, or colour pictures).
    pub colour: bool,
    /// What shaping it needs, made when it is first shaped (none if its file can't be read).
    shaper: OnceLock<Option<harfrust::ShaperData>>,
    /// Its pair kerning's lookups (the `kern` feature's), in the order they apply; read when it
    /// is first kerned.
    kern_lookups: OnceLock<Vec<u16>>,
    /// The characters it has a glyph for, as ranges of codes (first, last), in order; read from
    /// its character map when first asked (its file isn't read whole for it).
    coverage: OnceLock<Box<[(u32, u32)]>>,
}

/// Faces are the same face only as the same entry (each is registered once).
impl PartialEq for FaceEntry {
    fn eq(&self, o: &FaceEntry) -> bool {
        std::ptr::eq(self, o)
    }
}

impl std::fmt::Debug for FaceEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FaceEntry")
            .field("postscript", &self.postscript)
            .field("family", &self.family)
            .field("style", &self.style)
            .field("weight", &self.weight)
            .field("italic", &self.italic)
            .field("file", &self.path())
            .field("index", &self.index)
            .finish()
    }
}

impl FaceEntry {
    fn new(source: Source, info: FaceInfo) -> FaceEntry {
        FaceEntry {
            source,
            index: info.index,
            postscript: info.postscript,
            family: info.family,
            style: info.style,
            weight: info.weight,
            italic: info.italic,
            colour: info.colour,
            shaper: OnceLock::new(),
            kern_lookups: OnceLock::new(),
            coverage: OnceLock::new(),
        }
    }

    /// The file it is read from; none for a built-in face.
    pub fn path(&self) -> Option<&Path> {
        match &self.source {
            Source::Built(_) => None,
            Source::File { path, .. } => Some(path),
        }
    }

    /// Whether its file is in memory (a built-in face, or a file's drawn from already).
    pub fn is_loaded(&self) -> bool {
        match &self.source {
            Source::Built(_) => true,
            Source::File { loaded, .. } => loaded.get().is_some_and(Option::is_some),
        }
    }

    /// Its file's bytes: the built-in ones, or the file's, read once when first asked for.
    fn bytes(&self) -> Option<&[u8]> {
        match &self.source {
            Source::Built(b) => Some(b),
            Source::File { path, loaded } => loaded.get_or_init(|| read_whole(path)).as_deref(),
        }
    }

    /// Its file's bytes, read when first asked for and kept while the app runs (shared with
    /// whatever else draws with it).
    pub fn data(&'static self) -> Option<&'static [u8]> {
        self.bytes()
    }

    /// The face, parsed (cheap once its file is in memory: only its table directory is read).
    pub fn face(&'static self) -> Option<Face<'static>> {
        Face::parse(self.bytes()?, self.index).ok()
    }

    /// The face as the shaper reads it, and what shaping it needs (made once).
    pub fn shaper(&'static self) -> Option<(harfrust::FontRef<'static>, &'static harfrust::ShaperData)> {
        let font = harfrust::FontRef::from_index(self.bytes()?, self.index).ok()?;
        let data = self.shaper.get_or_init(|| Some(harfrust::ShaperData::new(&font))).as_ref()?;
        Some((font, data))
    }

    /// Runs `f` on the face without keeping its file in memory after (when it isn't already):
    /// for a look at a face that may never be drawn.
    pub fn with_face<R>(&self, f: impl FnOnce(&Face<'_>) -> R) -> Option<R> {
        let kept = match &self.source {
            Source::Built(b) => Some(*b),
            Source::File { loaded, .. } => loaded.get().and_then(|b| b.as_deref()),
        };
        if let Some(bytes) = kept {
            return Face::parse(bytes, self.index).ok().map(|face| f(&face));
        }
        let bytes = read_whole(self.path()?)?;
        let face = Face::parse(&bytes, self.index).ok()?;
        Some(f(&face))
    }

    /// Runs `f` on its file's bytes without keeping them in memory after (when they aren't
    /// already).
    pub fn with_bytes<R>(&self, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
        let kept = match &self.source {
            Source::Built(b) => Some(*b),
            Source::File { loaded, .. } => loaded.get().and_then(|b| b.as_deref()),
        };
        if let Some(bytes) = kept {
            return Some(f(bytes));
        }
        let bytes = read_whole(self.path()?)?;
        Some(f(&bytes))
    }

    /// The pair kerning between glyphs `a` and `b` in font units: what moves `b` after `a`.
    pub fn kerning(&self, face: &Face, a: GlyphId, b: GlyphId) -> i32 {
        pair_kerning(face, self.kern_lookups.get_or_init(|| kern_lookups(face)), a, b)
    }

    /// The characters it has a glyph for, as ranges of codes (first, last), in order.
    pub fn coverage(&self) -> &[(u32, u32)] {
        self.coverage.get_or_init(|| {
            let ranges = match &self.source {
                Source::Built(b) => read_coverage(&mut &b[..], self.index),
                Source::File { path, loaded } => match loaded.get().and_then(|b| b.as_deref()) {
                    Some(b) => read_coverage(&mut &b[..], self.index),
                    None => {
                        std::fs::File::open(path).map(|mut f| read_coverage(&mut f, self.index)).unwrap_or_default()
                    }
                },
            };
            ranges.into_boxed_slice()
        })
    }

    /// Whether it has a glyph for `c`.
    pub fn covers(&self, c: char) -> bool {
        let c = u32::from(c);
        let ranges = self.coverage();
        let i = ranges.partition_point(|&(_, last)| last < c);
        ranges.get(i).is_some_and(|&(first, _)| first <= c)
    }
}

/// A font file read whole; none when it can't be (or is past [`MOST_FILE`]).
fn read_whole(path: &Path) -> Option<Box<[u8]>> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len > MOST_FILE {
        return None;
    }
    let mut bytes = Vec::with_capacity(usize::try_from(len).ok()?);
    file.read_to_end(&mut bytes).ok()?;
    Some(bytes.into_boxed_slice())
}

/// The pair kerning between glyphs `a` and `b` that `face`'s lookups `lookups` give, in font units.
pub fn pair_kerning(face: &Face, lookups: &[u16], a: GlyphId, b: GlyphId) -> i32 {
    let Some(gpos) = face.tables().gpos else { return 0 };
    let mut total = 0;
    for &i in lookups {
        let Some(lookup) = gpos.lookups.get(i) else { continue };
        for j in 0..lookup.subtables.len() {
            let Some(PositioningSubtable::Pair(pair)) = lookup.subtables.get::<PositioningSubtable>(j) else {
                continue;
            };
            let Some(found) = pair_value(&pair, a, b) else { continue };
            total += i32::from(found);
            break;
        }
    }
    total
}

/// The advance a pair subtable gives the first glyph of `a`, `b`; none when it doesn't take the
/// pair (the next subtable is asked then).
fn pair_value(pair: &PairAdjustment, a: GlyphId, b: GlyphId) -> Option<i16> {
    match pair {
        PairAdjustment::Format1 { coverage, sets } => {
            let set = sets.get(coverage.get(a)?)?;
            Some(set.get(b)?.0.x_advance)
        }
        PairAdjustment::Format2 { coverage, classes, matrix } => {
            coverage.get(a)?;
            let (first, _) = matrix.get((classes.0.get(a), classes.1.get(b)))?;
            Some(first.x_advance)
        }
    }
}

/// The lookups of a face's `kern` features, each once, in the order lookups apply.
pub fn kern_lookups(face: &Face) -> Vec<u16> {
    let Some(gpos) = face.tables().gpos else { return Vec::new() };
    let kern = Tag::from_bytes(b"kern");
    let mut out = Vec::new();
    for i in 0..gpos.features.len() {
        let Some(f) = gpos.features.get(i).filter(|f| f.tag == kern) else { continue };
        for l in f.lookup_indices {
            if !out.contains(&l) {
                out.push(l);
            }
        }
    }
    out.sort_unstable();
    out
}

/// What a font file says of one face in it: its place in the file, its names, weight and slant
/// (read from its header, name and style tables alone).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceInfo {
    pub index: u32,
    pub postscript: String,
    pub family: String,
    pub style: String,
    pub weight: u16,
    pub italic: bool,
    /// It has colour layers (`COLR`) or colour pictures (`CBDT`, `sbix`).
    pub colour: bool,
}

/// Reads parts of a font file.
trait Parts {
    fn part(&mut self, offset: u32, len: u32) -> Option<Vec<u8>>;
}

impl Parts for &[u8] {
    fn part(&mut self, offset: u32, len: u32) -> Option<Vec<u8>> {
        let start = usize::try_from(offset).ok()?;
        self.get(start..start.checked_add(usize::try_from(len).ok()?)?).map(<[u8]>::to_vec)
    }
}

impl Parts for std::fs::File {
    fn part(&mut self, offset: u32, len: u32) -> Option<Vec<u8>> {
        self.seek(SeekFrom::Start(u64::from(offset))).ok()?;
        let mut buf = Vec::new();
        Read::by_ref(self).take(u64::from(len)).read_to_end(&mut buf).ok()?;
        (buf.len() == usize::try_from(len).ok()?).then_some(buf)
    }
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// The faces a font file (TrueType, OpenType, or a collection of them) holds that we can draw:
/// those with a character map and outlines, not hidden (a name starting with a dot).
fn scan(src: &mut impl Parts) -> Vec<FaceInfo> {
    let Some(head) = src.part(0, 12) else { return Vec::new() };
    let starts: Vec<u32> = if head.get(..4) == Some(b"ttcf".as_slice()) {
        let n = be32(&head, 8).unwrap_or(0).min(MOST_FACES);
        let Some(list) = src.part(12, n * 4) else { return Vec::new() };
        (0..n as usize).filter_map(|i| be32(&list, i * 4)).collect()
    } else {
        vec![0]
    };
    starts.into_iter().zip(0u32..).filter_map(|(at, index)| scan_face(src, at, index)).collect()
}

/// One face of a font file, its table directory at `at`.
fn scan_face(src: &mut impl Parts, at: u32, index: u32) -> Option<FaceInfo> {
    let dir = src.part(at, 12)?;
    let kind = dir.get(..4)?;
    if kind != [0, 1, 0, 0] && kind != b"true" && kind != b"OTTO" {
        return None;
    }
    let tables = u32::from(be16(&dir, 4)?);
    let records = src.part(at.checked_add(12)?, tables * 16)?;
    let find = |tag: &[u8; 4]| {
        records
            .as_chunks::<16>()
            .0
            .iter()
            .find(|r| r.starts_with(tag))
            .and_then(|r| Some((be32(r, 8)?, be32(r, 12)?.min(MOST_TABLE))))
    };
    // something to draw: a character map and outlines (TrueType's or CFF's)
    find(b"cmap")?;
    if find(b"glyf").is_none() && find(b"CFF ").is_none() {
        return None;
    }
    let (offset, len) = find(b"name")?;
    let name_table = src.part(offset, len)?;
    let names = ttf_parser::name::Table::parse(&name_table)?.names;
    let family = pick_name(names, &[name_id::TYPOGRAPHIC_FAMILY, name_id::FAMILY])?;
    let style =
        pick_name(names, &[name_id::TYPOGRAPHIC_SUBFAMILY, name_id::SUBFAMILY]).unwrap_or_else(|| "Regular".to_owned());
    let postscript = pick_name(names, &[name_id::POST_SCRIPT_NAME])
        .unwrap_or_else(|| format!("{family}-{style}").chars().filter(|c| !c.is_whitespace()).collect());
    if postscript.starts_with('.') || family.starts_with('.') {
        return None;
    }
    let os2_table = find(b"OS/2").and_then(|(o, l)| src.part(o, l));
    let os2 = os2_table.as_deref().and_then(ttf_parser::os2::Table::parse);
    let weight = match os2.map_or(400, |t| t.weight().to_number()) {
        0 => 400,
        w @ 1..=9 => w * 100,
        w => w.min(1000),
    };
    let italic = match os2 {
        Some(t) => t.style() != ttf_parser::Style::Normal,
        // the header's style bits: bit 1 italic
        None => find(b"head").and_then(|(o, l)| src.part(o, l)).and_then(|h| be16(&h, 44)).is_some_and(|s| s & 2 != 0),
    };
    let colour = find(b"COLR").is_some() || find(b"CBDT").is_some() || find(b"sbix").is_some();
    Some(FaceInfo { index, postscript, family, style, weight, italic, colour })
}

/// The first of names `ids` a face has: in English where it has one (a family named in several
/// languages), else in any it has that we can read.
fn pick_name(names: ttf_parser::name::Names, ids: &[u16]) -> Option<String> {
    let english = |n: &ttf_parser::name::Name| match n.platform_id {
        PlatformId::Windows => n.language_id == 0x0409,
        PlatformId::Macintosh => n.language_id == 0,
        _ => true,
    };
    let readable = |n: ttf_parser::name::Name| {
        n.to_string().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty() && !s.contains('\0'))
    };
    ids.iter().find_map(|&id| {
        let of = || names.into_iter().filter(move |n| n.name_id == id);
        of().filter(english).find_map(readable).or_else(|| of().find_map(readable))
    })
}

/// The characters face `index` of a font file has a glyph for (in its Unicode character maps), as
/// ranges of codes (first, last), in order: read from its table directory and character map alone.
fn read_coverage(src: &mut impl Parts, index: u32) -> Vec<(u32, u32)> {
    let Some(head) = src.part(0, 12) else { return Vec::new() };
    let at = if head.get(..4) == Some(b"ttcf".as_slice()) {
        match src.part(12 + index.min(MOST_FACES) * 4, 4).and_then(|b| be32(&b, 0)) {
            Some(at) => at,
            None => return Vec::new(),
        }
    } else {
        0
    };
    let Some(dir) = src.part(at, 12) else { return Vec::new() };
    let tables = u32::from(be16(&dir, 4).unwrap_or(0));
    let Some(records) = at.checked_add(12).and_then(|r| src.part(r, tables * 16)) else { return Vec::new() };
    let Some((offset, len)) = records
        .as_chunks::<16>()
        .0
        .iter()
        .find(|r| r.starts_with(b"cmap"))
        .and_then(|r| Some((be32(r, 8)?, be32(r, 12)?.min(MOST_CMAP))))
    else {
        return Vec::new();
    };
    let Some(data) = src.part(offset, len) else { return Vec::new() };
    let Some(cmap) = ttf_parser::cmap::Table::parse(&data) else { return Vec::new() };
    let mut codes: Vec<u32> = Vec::new();
    for sub in cmap.subtables.into_iter().filter(ttf_parser::cmap::Subtable::is_unicode) {
        sub.codepoints(|c| {
            // listed codes may still map to the missing glyph
            if sub.glyph_index(c).is_some() && codes.len() < 0x11_0000 {
                codes.push(c);
            }
        });
    }
    codes.sort_unstable();
    codes.dedup();
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for c in codes {
        match ranges.last_mut() {
            Some(last) if last.1.checked_add(1) == Some(c) => last.1 = c,
            _ => ranges.push((c, c)),
        }
    }
    ranges
}

/// The faces font file `bytes` holds that we can draw (none: not a font of ours).
pub fn faces_in(bytes: &[u8]) -> Vec<FaceInfo> {
    let mut src = bytes;
    scan(&mut src)
}

/// The faces the font file at `path` holds that we can draw, read from its header alone.
pub fn faces_in_file(path: &Path) -> Vec<FaceInfo> {
    std::fs::File::open(path).map(|mut f| scan(&mut f)).unwrap_or_default()
}

/// The built-in faces, lightest first.
pub fn built_in() -> &'static [FaceEntry] {
    static FACES: OnceLock<Vec<FaceEntry>> = OnceLock::new();
    FACES.get_or_init(|| {
        BUILT_IN
            .iter()
            .filter_map(|b| faces_in(b).into_iter().next().map(|info| FaceEntry::new(Source::Built(b), info)))
            .collect()
    })
}

/// Every face registered (the built-in ones first), their PostScript names, their families
/// (sorted by their characters' codes, each once), and a count of the changes.
struct Registry {
    faces: Vec<&'static FaceEntry>,
    names: HashSet<String>,
    families: Vec<String>,
    generation: u64,
}

impl Registry {
    fn list_families(&mut self) {
        let mut f: Vec<String> = self.faces.iter().map(|f| f.family.clone()).collect();
        f.sort();
        f.dedup();
        self.families = f;
    }
}

fn registry() -> &'static RwLock<Registry> {
    static REGISTRY: OnceLock<RwLock<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let faces: Vec<&'static FaceEntry> = built_in().iter().collect();
        let names = faces.iter().map(|f| f.postscript.clone()).collect();
        let mut r = Registry { faces, names, families: Vec::new(), generation: 0 };
        r.list_families();
        RwLock::new(r)
    })
}

fn read() -> RwLockReadGuard<'static, Registry> {
    registry().read().unwrap_or_else(PoisonError::into_inner)
}

fn write() -> RwLockWriteGuard<'static, Registry> {
    registry().write().unwrap_or_else(PoisonError::into_inner)
}

/// Every face we can draw with: the built-in ones, then those registered, in the order they came.
pub fn faces() -> Vec<&'static FaceEntry> {
    read().faces.clone()
}

/// Every face's family, each once, sorted by their characters' codes.
pub fn families() -> Vec<String> {
    read().families.clone()
}

/// The faces of family `family`, in the order they came.
pub fn family_faces(family: &str) -> Vec<&'static FaceEntry> {
    read().faces.iter().copied().filter(|f| f.family == family).collect()
}

/// The face with PostScript name `name` (the same letters in either case if none has it exactly).
pub fn find(name: &str) -> Option<&'static FaceEntry> {
    let r = read();
    let exact = r.faces.iter().find(|f| f.postscript == name);
    exact.or_else(|| r.faces.iter().find(|f| f.postscript.eq_ignore_ascii_case(name))).copied()
}

/// Moves on whenever faces are registered (what is laid out with a stand-in may draw otherwise).
pub fn generation() -> u64 {
    read().generation
}

/// Registers faces found in files (each its path and what it says it is); a face named as one
/// registered already is left out. Returns, for each, the face of its name now registered.
fn add(found: Vec<(PathBuf, FaceInfo)>) -> Vec<&'static FaceEntry> {
    let mut r = write();
    let mut out = Vec::with_capacity(found.len());
    let mut added = false;
    for (path, info) in found {
        if r.names.contains(&info.postscript) {
            out.extend(r.faces.iter().copied().find(|f| f.postscript == info.postscript));
            continue;
        }
        let entry: &'static FaceEntry =
            Box::leak(Box::new(FaceEntry::new(Source::File { path, loaded: OnceLock::new() }, info)));
        r.names.insert(entry.postscript.clone());
        r.faces.push(entry);
        out.push(entry);
        added = true;
    }
    if added {
        r.generation += 1;
        r.list_families();
    }
    out
}

/// Registers the faces of the font file at `path` (read from its header; its outlines when first
/// drawn). Returns the faces of its names now registered (its own, or those registered before
/// under the same names); none when it isn't a font we can draw.
pub fn register_file(path: &Path) -> Vec<&'static FaceEntry> {
    add(faces_in_file(path).into_iter().map(|info| (path.to_path_buf(), info)).collect())
}

/// Whether `path` names a font file by its ending.
pub fn is_font_file(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| FONT_ENDINGS.iter().any(|f| e.eq_ignore_ascii_case(f)))
}

/// Registers the font files in folder `dir` and, `depth` deep, the folders in it (1: the folder
/// alone), in the order of their paths. Returns how many faces were new.
pub fn register_folder(dir: &Path, depth: usize) -> usize {
    let mut files = Vec::new();
    let mut folders = vec![(dir.to_path_buf(), 1usize)];
    while let Some((folder, level)) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() && level < depth {
                folders.push((path, level + 1));
            } else if !kind.is_dir() && is_font_file(&path) && files.len() < MOST_FILES {
                files.push(path);
            }
        }
    }
    files.sort();
    let found: Vec<(PathBuf, FaceInfo)> =
        files.into_iter().flat_map(|p| faces_in_file(&p).into_iter().map(move |i| (p.clone(), i))).collect();
    let before = read().faces.len();
    add(found);
    read().faces.len().saturating_sub(before)
}

/// A copy of font file `bytes` (of one face) named otherwise: its family, style and PostScript
/// name, in English. For tests and sample files: a face of our own under a name no other has.
pub fn renamed_copy(bytes: &[u8], family: &str, style: &str, postscript: &str) -> Option<Vec<u8>> {
    let tables = usize::from(be16(bytes, 4)?);
    let record = (0..tables).map(|i| 12 + i * 16).find(|&r| bytes.get(r..r + 4) == Some(b"name".as_slice()))?;
    // a name table of the four names, Windows Unicode US English
    let full = format!("{family} {style}");
    let strings: [(u16, &str); 4] = [(1, family), (2, style), (4, &full), (6, postscript)];
    let mut storage = Vec::new();
    let mut records = Vec::new();
    for (id, s) in strings {
        let utf16: Vec<u8> = s.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [3u16, 1, 0x0409, id, u16::try_from(utf16.len()).ok()?, u16::try_from(storage.len()).ok()?] {
            records.extend(v.to_be_bytes());
        }
        storage.extend(utf16);
    }
    let mut table = Vec::new();
    for v in [0u16, 4, u16::try_from(6 + records.len()).ok()?] {
        table.extend(v.to_be_bytes());
    }
    table.extend(records);
    table.extend(storage);
    let mut out = bytes.to_vec();
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
    let offset = u32::try_from(out.len()).ok()?;
    out.extend(&table);
    out.get_mut(record + 8..record + 12)?.copy_from_slice(&offset.to_be_bytes());
    out.get_mut(record + 12..record + 16)?.copy_from_slice(&u32::try_from(table.len()).ok()?.to_be_bytes());
    Some(out)
}

/// A copy of font file `bytes` (of one face) named otherwise (see [`renamed_copy`]) whose character
/// map holds only `map`: each code drawn by the glyph the file draws its character with. For tests
/// and sample files: a face of our own that lacks Latin letters, or has a script of its own.
pub fn remapped_copy(
    bytes: &[u8],
    map: &[(u32, char)],
    (family, style, postscript): (&str, &str, &str),
) -> Option<Vec<u8>> {
    let face = Face::parse(bytes, 0).ok()?;
    let mut groups: Vec<(u32, u16)> =
        map.iter().filter_map(|&(code, c)| Some((code, face.glyph_index(c)?.0))).collect();
    groups.sort_unstable();
    groups.dedup_by_key(|g| g.0);
    // a character map of one subtable: Windows, Unicode's full range, format 12, a group a code
    let mut table = Vec::new();
    for v in [0u16, 1, 3, 10] {
        table.extend(v.to_be_bytes());
    }
    table.extend(12u32.to_be_bytes());
    let count = u32::try_from(groups.len()).ok()?;
    table.extend(12u16.to_be_bytes());
    table.extend(0u16.to_be_bytes());
    table.extend((16 + 12 * count).to_be_bytes());
    table.extend(0u32.to_be_bytes());
    table.extend(count.to_be_bytes());
    for (code, glyph) in groups {
        for v in [code, code, u32::from(glyph)] {
            table.extend(v.to_be_bytes());
        }
    }
    let mut out = renamed_copy(bytes, family, style, postscript)?;
    let tables = usize::from(be16(&out, 4)?);
    let record = (0..tables).map(|i| 12 + i * 16).find(|&r| out.get(r..r + 4) == Some(b"cmap".as_slice()))?;
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
    let offset = u32::try_from(out.len()).ok()?;
    out.extend(&table);
    out.get_mut(record + 8..record + 12)?.copy_from_slice(&offset.to_be_bytes());
    out.get_mut(record + 12..record + 16)?.copy_from_slice(&u32::try_from(table.len()).ok()?.to_be_bytes());
    Some(out)
}

/// A copy of font file `bytes` (of one face) with tables `tables` put in (each a tag and its
/// contents, in place of a table of that tag). For tests and sample files: a face of our own with
/// shaping rules or colour glyphs of its own.
pub fn with_tables(bytes: &[u8], tables: &[([u8; 4], Vec<u8>)]) -> Option<Vec<u8>> {
    let count = usize::from(be16(bytes, 4)?);
    let mut all: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for i in 0..count {
        let r = bytes.get(12 + 16 * i..28 + 16 * i)?;
        let tag: [u8; 4] = r.get(..4)?.try_into().ok()?;
        if tables.iter().any(|(t, _)| *t == tag) {
            continue;
        }
        let (at, len) = (be32(r, 8)? as usize, be32(r, 12)? as usize);
        all.push((tag, bytes.get(at..at.checked_add(len)?)?.to_vec()));
    }
    all.extend(tables.iter().cloned());
    all.sort_by_key(|(t, _)| *t);
    let n = u16::try_from(all.len()).ok()?;
    let mut out = bytes.get(..4)?.to_vec();
    let (mut power, mut log) = (1u16, 0u16);
    while power * 2 <= n {
        power *= 2;
        log += 1;
    }
    for v in [n, power * 16, log, n * 16 - power * 16] {
        out.extend(v.to_be_bytes());
    }
    let mut at = 12 + 16 * all.len();
    let mut body = Vec::new();
    for (tag, data) in &all {
        out.extend(tag);
        out.extend(0u32.to_be_bytes());
        out.extend(u32::try_from(at).ok()?.to_be_bytes());
        out.extend(u32::try_from(data.len()).ok()?.to_be_bytes());
        body.extend(data);
        while !body.len().is_multiple_of(4) {
            body.push(0);
        }
        at = 12 + 16 * all.len() + body.len();
    }
    out.extend(body);
    Some(out)
}

/// What a font name draws with.
#[derive(Clone, Copy, Debug)]
pub struct Font {
    pub face: &'static FaceEntry,
    /// The weight and slant the name asks for (the face may be another weight).
    pub weight: u16,
    pub italic: bool,
    /// Across per unit up given to the outlines (an italic drawn by an upright face).
    pub slant: f32,
    /// The line's parts, in ems: above the baseline, below it, and the gap to the next line.
    pub ascent: f32,
    pub descent: f32,
    pub leading: f32,
    /// The interface font's style (its place in [`SYSTEM_STYLES`]), for a system name.
    pub system: Option<usize>,
    /// The name is a font we don't have, drawn by a stand-in.
    pub stand_in: bool,
}

impl Font {
    /// The line's height (ascent, descent and gap) in ems.
    pub fn line_height(&self) -> f32 {
        self.ascent + self.descent + self.leading
    }
}

/// The weight of a style label of the interface font (`"Bold Italic"` → 700).
pub fn system_weight(label: &str) -> u16 {
    match label.strip_suffix("Italic").map_or(label, str::trim_end) {
        "" | "Regular" => 400,
        "Thin" => 100,
        "ExtraLight" => 200,
        "Light" => 300,
        "Medium" => 500,
        "SemiBold" => 600,
        "Bold" => 700,
        "ExtraBold" => 800,
        "Heavy" => 900,
        _ => 400,
    }
}

/// The place in [`SYSTEM_STYLES`] of the interface font's style named by font name `name`
/// ("System Font" and one of the labels), if it is one.
pub fn system_style(name: &str) -> Option<usize> {
    let label = name.strip_prefix(SYSTEM_FONT)?.strip_prefix(' ')?;
    SYSTEM_STYLES.iter().position(|s| *s == label)
}

/// The font name of the interface font at `weight` (100 … 900, rounded to the hundred), upright
/// or italic.
pub fn system_name(weight: i64, italic: bool) -> String {
    let base = match (weight.clamp(100, 900) + 50) / 100 {
        1 => "Thin",
        2 => "ExtraLight",
        3 => "Light",
        5 => "Medium",
        6 => "SemiBold",
        7 => "Bold",
        8 => "ExtraBold",
        9 => "Heavy",
        _ => "Regular",
    };
    let label = match (base, italic) {
        ("Regular", true) => "Italic".to_owned(),
        (b, true) => format!("{b} Italic"),
        (b, false) => b.to_owned(),
    };
    format!("{SYSTEM_FONT} {label}")
}

/// The weight and slant a font's name suggests (its style words: "Avenir-HeavyOblique" → 900,
/// italic), for a stand-in.
pub fn weight_in_name(name: &str) -> (u16, bool) {
    let n = name.to_lowercase();
    let italic = n.contains("italic") || n.contains("oblique");
    // the longer words first: "extrabold" holds "bold", "extralight" holds "light"
    let words: [(&str, u16); 13] = [
        ("hairline", 100),
        ("thin", 100),
        ("ultralight", 200),
        ("extralight", 200),
        ("semibold", 600),
        ("demibold", 600),
        ("extrabold", 800),
        ("ultrabold", 800),
        ("light", 300),
        ("medium", 500),
        ("heavy", 900),
        ("black", 900),
        ("bold", 700),
    ];
    let weight = words.iter().find(|(w, _)| n.contains(w)).map_or(400, |&(_, v)| v);
    (weight, italic)
}

/// The built-in upright face nearest `weight` (the lighter one of two as near).
fn nearest(weight: u16) -> Option<&'static FaceEntry> {
    built_in().iter().filter(|f| !f.italic).min_by_key(|f| (i32::from(f.weight) - i32::from(weight)).abs())
}

/// The face and line metrics font name `name` draws with: the interface font's stand-in at a
/// system name's weight (its line as tall as that font's); the face registered with that
/// PostScript name (if its file can be read); else a stand-in at the weight and slant the name
/// suggests.
pub fn resolve(name: &str) -> Option<Font> {
    let metrics = |face: &'static FaceEntry| -> Option<(f32, f32, f32)> {
        let f = face.face()?;
        let em = f32::from(f.units_per_em().max(1));
        Some((f32::from(f.ascender()) / em, -f32::from(f.descender()) / em, f32::from(f.line_gap()) / em))
    };
    let font = |face: &'static FaceEntry, weight: u16, italic: bool, system: Option<usize>, stand_in: bool| {
        let (mut ascent, mut descent, mut leading) = metrics(face)?;
        if system.is_some() {
            // as tall as the interface font's line, split as the stand-in splits its own
            let share = ascent / (ascent + descent).max(1e-6);
            (ascent, descent, leading) = (SYSTEM_LINE_HEIGHT * share, SYSTEM_LINE_HEIGHT * (1.0 - share), 0.0);
        }
        let slant = if italic && !face.italic { STAND_IN_SLANT } else { 0.0 };
        Some(Font { face, weight, italic, slant, ascent, descent, leading, system, stand_in })
    };
    if let Some(i) = system_style(name) {
        let label = SYSTEM_STYLES.get(i)?;
        let (weight, italic) = (system_weight(label), label.ends_with("Italic"));
        return font(nearest(weight)?, weight, italic, Some(i), false);
    }
    if let Some(found) = find(name).and_then(|face| font(face, face.weight, face.italic, None, false)) {
        return Some(found);
    }
    let (weight, italic) = weight_in_name(name);
    font(nearest(weight)?, weight, italic, None, true)
}

/// The font name an older record's typeface, weight and slant come to: the interface font's
/// name for "System Font"; a registered face of that family at that weight and slant by its
/// PostScript name; else the family as it is.
pub fn legacy_name(typeface: &str, weight: i64, italic: bool) -> String {
    if typeface == SYSTEM_FONT {
        return system_name(weight, italic);
    }
    let w = weight.clamp(100, 900);
    family_faces(typeface)
        .into_iter()
        .find(|f| i64::from(f.weight) == w && f.italic == italic)
        .map_or_else(|| typeface.to_owned(), |f| f.postscript.clone())
}

/// The faces of one of the platform's fallback families: a family by its name, or font files'
/// faces (each a file and its place in it; one family's weights and slants).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FallbackFaces {
    Family(String),
    Files(Vec<(PathBuf, u32)>),
}

/// One of the platform's fallback families, and the languages it is for (BCP 47 tags such as
/// "ja" or "zh-Hans"; none, or only script tags such as "und-Arab": any reader's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fallback {
    pub faces: FallbackFaces,
    pub langs: Vec<String>,
}

impl Fallback {
    pub fn family(name: &str, langs: &[&str]) -> Fallback {
        Fallback {
            faces: FallbackFaces::Family(name.to_owned()),
            langs: langs.iter().map(|l| (*l).to_owned()).collect(),
        }
    }
}

/// The platform's fallback families and the reader's languages, the faces they come to, and what
/// each character asked for came to (at a weight and slant), for the registry's generation.
#[derive(Default)]
struct Fallbacks {
    list: Vec<Fallback>,
    languages: Vec<String>,
    generation: Option<u64>,
    resolved: Vec<(Vec<&'static FaceEntry>, usize)>,
    found: HashMap<(char, u16, bool, bool), Option<&'static FaceEntry>>,
}

/// The most characters whose fallback is remembered.
const MOST_FOUND: usize = 200_000;

fn fallbacks() -> std::sync::MutexGuard<'static, Fallbacks> {
    static FALLBACKS: OnceLock<Mutex<Fallbacks>> = OnceLock::new();
    FALLBACKS.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Sets the platform's fallback families, in its order: what draws a character a font lacks
/// (after the interface font). Texts laid out already may draw otherwise (see [`generation`]).
pub fn set_fallbacks(list: Vec<Fallback>) {
    let mut fb = fallbacks();
    if fb.list == list {
        return;
    }
    fb.list = list;
    drop(fb);
    write().generation += 1;
}

/// The platform's fallback families, as set.
pub fn fallback_list() -> Vec<Fallback> {
    fallbacks().list.clone()
}

/// Sets the reader's languages, the first preferred (BCP 47 tags, "ja-JP", "zh-Hant-TW"): where
/// several fallback families have a character, the one for the reader's language draws it (Han
/// characters are drawn as the reader's language writes them).
pub fn set_languages(languages: Vec<String>) {
    let mut fb = fallbacks();
    if fb.languages == languages {
        return;
    }
    fb.languages = languages;
    drop(fb);
    write().generation += 1;
}

/// A language tag as compared: lower case with hyphens, a Chinese one with its script ("zh-TW" is
/// "zh-hant", "zh-CN" and "zh" are "zh-hans").
fn language_key(tag: &str) -> String {
    let t = tag.trim().replace('_', "-").to_lowercase();
    let mut parts = t.split('-');
    let base = parts.next().unwrap_or_default();
    if base != "zh" {
        return t;
    }
    let rest: Vec<&str> = parts.collect();
    let script =
        if rest.contains(&"hant") || rest.iter().any(|p| matches!(*p, "tw" | "hk" | "mo")) { "hant" } else { "hans" };
    format!("zh-{script}")
}

/// How well a family for languages `langs` suits a reader of `preferred` (lower is better):
/// 2k for the reader's k-th language exactly, 2k + 1 for its language alone; past them all for
/// a family for no language of the reader's.
fn language_score(langs: &[String], preferred: &[String]) -> usize {
    let mut best = usize::MAX;
    for (k, p) in preferred.iter().enumerate().take(32) {
        let p = language_key(p);
        let p_base = p.split('-').next().unwrap_or_default();
        for l in langs {
            let l = language_key(l);
            let l_base = l.split('-').next().unwrap_or_default();
            if l_base == "und" || l_base.is_empty() {
                continue;
            }
            if l == p {
                best = best.min(2 * k);
            } else if l_base == p_base {
                best = best.min(2 * k + 1);
            }
        }
    }
    best
}

/// The face of `faces` nearest a weight and slant: the slant asked for first, then the nearest
/// weight (the lighter of two as near), then the first.
fn nearest_of(faces: &[&'static FaceEntry], weight: u16, italic: bool) -> Option<&'static FaceEntry> {
    faces
        .iter()
        .copied()
        .min_by_key(|f| (f.italic != italic, (i32::from(f.weight) - i32::from(weight)).abs(), f.weight))
}

/// The face that draws character `c` when the font drawing a text lacks it, near weight `weight`
/// and slant `italic`: the interface font (Inter) if it has it; else the platform's fallback
/// families that have it, the one for the reader's first language among them, else the first;
/// else any face registered that has it (the face of its family nearest the weight). None when
/// no face has it.
pub fn fallback_face(c: char, weight: u16, italic: bool) -> Option<&'static FaceEntry> {
    fallback(c, weight, italic, false)
}

/// The face with colour glyphs that draws character `c` as an emoji: the first of the platform's
/// fallback families' colour faces that has it (the reader's languages first), else any colour face
/// registered that has it. None when no colour face has it.
pub fn colour_face(c: char) -> Option<&'static FaceEntry> {
    fallback(c, 400, false, true)
}

fn fallback(c: char, weight: u16, italic: bool, colour: bool) -> Option<&'static FaceEntry> {
    let mut fb = fallbacks();
    refresh(&mut fb);
    if let Some(found) = fb.found.get(&(c, weight, italic, colour)) {
        return *found;
    }
    let found = if colour { choose_colour(c, &fb.resolved) } else { choose_fallback(c, weight, italic, &fb.resolved) };
    if fb.found.len() < MOST_FOUND {
        fb.found.insert((c, weight, italic, colour), found);
    }
    found
}

/// Where face `face` comes in the order [`fallback_face`] looks in (lower first): its family's
/// place among the platform's fallback families, the reader's languages' first (then in the
/// platform's order); past them all for a face of none of them.
pub fn fallback_rank(face: &FaceEntry) -> usize {
    let mut fb = fallbacks();
    refresh(&mut fb);
    let mut order: Vec<(usize, usize)> = Vec::new();
    for (k, (faces, score)) in fb.resolved.iter().enumerate() {
        if faces.iter().any(|f| std::ptr::eq(*f, face)) {
            order.push((*score, k));
        }
    }
    let mut ranked: Vec<(usize, usize)> = fb.resolved.iter().enumerate().map(|(k, (_, s))| (*s, k)).collect();
    ranked.sort_unstable();
    order.into_iter().min().and_then(|best| ranked.iter().position(|r| *r == best)).unwrap_or(ranked.len())
}

/// The fallback families' faces and their suit to the reader, found again when faces were
/// registered or the list or languages changed since.
fn refresh(fb: &mut Fallbacks) {
    let generation = generation();
    if fb.generation != Some(generation) {
        let r = read();
        let resolved = fb
            .list
            .iter()
            .map(|f| {
                let faces: Vec<&'static FaceEntry> = match &f.faces {
                    FallbackFaces::Family(name) => r.faces.iter().copied().filter(|e| e.family == *name).collect(),
                    FallbackFaces::Files(files) => r
                        .faces
                        .iter()
                        .copied()
                        .filter(|e| files.iter().any(|(p, i)| e.path() == Some(p.as_path()) && e.index == *i))
                        .collect(),
                };
                (faces, language_score(&f.langs, &fb.languages))
            })
            .filter(|(faces, _)| !faces.is_empty())
            .collect();
        drop(r);
        fb.resolved = resolved;
        fb.found.clear();
        fb.generation = Some(generation);
    }
}

fn choose_colour(c: char, resolved: &[(Vec<&'static FaceEntry>, usize)]) -> Option<&'static FaceEntry> {
    let mut best: Option<(usize, &'static FaceEntry)> = None;
    for (faces, score) in resolved {
        if best.is_some_and(|(s, _)| s <= *score) {
            continue;
        }
        if let Some(face) = faces.iter().copied().find(|f| f.colour && f.covers(c)) {
            best = Some((*score, face));
        }
    }
    if let Some((_, face)) = best {
        return Some(face);
    }
    read().faces.iter().copied().find(|f| f.colour && f.covers(c))
}

fn choose_fallback(
    c: char,
    weight: u16,
    italic: bool,
    resolved: &[(Vec<&'static FaceEntry>, usize)],
) -> Option<&'static FaceEntry> {
    if let Some(inter) = nearest(weight).filter(|f| f.covers(c)) {
        return Some(inter);
    }
    let mut best: Option<(usize, &'static FaceEntry)> = None;
    for (faces, score) in resolved {
        if best.is_some_and(|(s, _)| s <= *score) {
            continue;
        }
        if let Some(face) = nearest_of(faces, weight, italic).filter(|f| f.covers(c)) {
            best = Some((*score, face));
        } else if let Some(face) = faces.iter().copied().find(|f| f.covers(c)) {
            // a weight of the family that has it, where the nearest doesn't
            best = Some((*score, face));
        }
    }
    if let Some((_, face)) = best {
        return Some(face);
    }
    let r = read();
    let first = r.faces.iter().copied().find(|f| f.covers(c))?;
    let family: Vec<&'static FaceEntry> = r.faces.iter().copied().filter(|f| f.family == first.family).collect();
    Some(nearest_of(&family, weight, italic).filter(|f| f.covers(c)).unwrap_or(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_faces_are_inter_s_four_weights() {
        let f = built_in();
        assert_eq!(f.len(), 4);
        assert!(f.iter().all(|f| f.family == "Inter" && !f.italic), "{f:?}");
        assert_eq!(f.iter().map(|f| f.weight).collect::<Vec<_>>(), [400, 500, 600, 700]);
        assert!(f.iter().all(|f| f.postscript.starts_with("Inter-")));
        assert!(f.iter().all(|f| !kern_lookups(&f.face().unwrap()).is_empty()), "Inter kerns through GPOS");
        // registered first, and listed as one family
        assert!(faces().iter().take(4).zip(f).all(|(a, b)| std::ptr::eq(*a, b)));
        assert!(families().contains(&"Inter".to_owned()));
    }

    #[test]
    fn system_names_take_the_interface_font_at_their_weight_with_its_line() {
        assert_eq!(system_style("System Font Bold"), Some(12));
        assert_eq!(system_style("System Font Heavy Italic"), Some(17));
        assert_eq!(system_style("System Font"), None);
        assert_eq!(system_style("System FontBold"), None);
        let bold = resolve("System Font Bold").unwrap();
        assert_eq!((bold.face.weight, bold.weight, bold.italic, bold.stand_in), (700, 700, false, false));
        assert!((bold.line_height() - SYSTEM_LINE_HEIGHT).abs() < 1e-5);
        assert_eq!(bold.leading, 0.0);
        // a thin one is drawn by the lightest face we have; an italic slanted
        let thin = resolve("System Font Thin Italic").unwrap();
        assert_eq!((thin.face.weight, thin.weight, thin.italic), (400, 100, true));
        assert!((thin.slant - STAND_IN_SLANT).abs() < 1e-6);
        assert_eq!(resolve("System Font Heavy").unwrap().face.weight, 700);
        assert_eq!(resolve("System Font SemiBold").unwrap().face.weight, 600);
        assert_eq!(resolve("System Font Regular").unwrap().slant, 0.0);
    }

    #[test]
    fn postscript_names_find_our_faces_and_others_get_a_stand_in() {
        let inter = resolve("Inter-SemiBold").unwrap();
        assert_eq!((inter.face.weight, inter.stand_in, inter.system), (600, false, None));
        // its own line: ascent, descent and gap from the face
        let f = inter.face.face().unwrap();
        let em = f32::from(f.units_per_em());
        assert!((inter.ascent - f32::from(f.ascender()) / em).abs() < 1e-6);
        // fonts we don't have are drawn by Inter at the weight and slant their names say
        let h = resolve(DEFAULT_FONT).unwrap();
        assert_eq!((h.face.weight, h.stand_in, h.italic), (400, true, false));
        let hb = resolve("Helvetica-BoldOblique").unwrap();
        assert_eq!((hb.face.weight, hb.italic), (700, true));
        assert!(hb.slant > 0.0);
        assert_eq!(weight_in_name("Avenir-Heavy"), (900, false));
        assert_eq!(weight_in_name("HelveticaNeue-UltraLight"), (200, false));
        assert_eq!(weight_in_name("Futura-MediumItalic"), (500, true));
        assert_eq!(weight_in_name("SomeFont-ExtraBold"), (800, false));
        assert_eq!(weight_in_name("Georgia"), (400, false));
        assert_eq!(resolve("Avenir-Medium").unwrap().face.weight, 500);
    }

    #[test]
    fn older_records_typefaces_come_to_one_name() {
        assert_eq!(legacy_name("System Font", 600, false), "System Font SemiBold");
        assert_eq!(legacy_name("System Font", 800, false), "System Font ExtraBold");
        assert_eq!(legacy_name("System Font", 400, true), "System Font Italic");
        assert_eq!(legacy_name("System Font", 700, true), "System Font Bold Italic");
        assert_eq!(legacy_name("System Font", 400, false), "System Font Regular");
        assert_eq!(legacy_name("Inter", 700, false), "Inter-Bold");
        // a family we don't have stays as it is
        assert_eq!(legacy_name("Avenir Next", 700, false), "Avenir Next");
        assert_eq!(system_name(640, false), "System Font SemiBold");
    }

    #[test]
    fn inter_kerns_pairs_from_its_positioning_table() {
        let entry = resolve("Inter-Regular").unwrap().face;
        let face = entry.face().unwrap();
        let g = |c: char| face.glyph_index(c).unwrap();
        // a capital A and V pull together; two H's don't
        assert!(entry.kerning(&face, g('A'), g('V')) < 0);
        assert_eq!(entry.kerning(&face, g('H'), g('H')), 0);
    }

    /// A folder of its own under the system's temporary one, empty.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tooncraft-fonts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A collection file of `faces` (each a file of one face): the header, then each face's
    /// tables moved after it.
    fn collection(faces: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"ttcf".to_vec();
        out.extend(0x0001_0000u32.to_be_bytes());
        out.extend(u32::try_from(faces.len()).unwrap().to_be_bytes());
        let starts_at = out.len();
        out.extend(vec![0u8; 4 * faces.len()]);
        for (k, f) in faces.iter().enumerate() {
            while !out.len().is_multiple_of(4) {
                out.push(0);
            }
            let base = u32::try_from(out.len()).unwrap();
            out[starts_at + 4 * k..starts_at + 4 * k + 4].copy_from_slice(&base.to_be_bytes());
            // the face's directory with its tables' offsets moved by where it starts
            let n = usize::from(be16(f, 4).unwrap());
            let mut copy = f.clone();
            for i in 0..n {
                let at = 12 + 16 * i + 8;
                let off = be32(f, at).unwrap() + base;
                copy[at..at + 4].copy_from_slice(&off.to_be_bytes());
            }
            out.extend(copy);
        }
        out
    }

    #[test]
    fn a_font_file_s_faces_are_read_from_its_header_and_names() {
        let info = faces_in(INTER_BOLD);
        assert_eq!(info.len(), 1);
        let i = &info[0];
        assert_eq!((i.family.as_str(), i.style.as_str(), i.postscript.as_str()), ("Inter", "Bold", "Inter-Bold"));
        assert_eq!((i.weight, i.italic, i.index), (700, false, 0));
        // a renamed copy says its new names; the weight is its own still
        let copy = renamed_copy(INTER_BOLD, "Tc Header", "Heavyish", "TcHeader-Heavyish").unwrap();
        let i = &faces_in(&copy)[0];
        assert_eq!(
            (i.family.as_str(), i.style.as_str(), i.postscript.as_str()),
            ("Tc Header", "Heavyish", "TcHeader-Heavyish")
        );
        assert_eq!(i.weight, 700);
        // a collection: each face with its place
        let both = collection(&[
            renamed_copy(INTER_REGULAR, "Tc Pair", "Regular", "TcPair-Regular").unwrap(),
            renamed_copy(INTER_BOLD, "Tc Pair", "Bold", "TcPair-Bold").unwrap(),
        ]);
        let info = faces_in(&both);
        let got: Vec<(u32, &str, u16)> = info.iter().map(|i| (i.index, i.postscript.as_str(), i.weight)).collect();
        assert_eq!(got, [(0, "TcPair-Regular", 400), (1, "TcPair-Bold", 700)]);
        // not fonts: nothing
        assert!(faces_in(b"").is_empty());
        assert!(faces_in(b"ttcf\0\x01\0\0\0\0\0\x05").is_empty());
        assert!(faces_in(&INTER_BOLD[..200]).is_empty());
        assert!(faces_in(b"PK\x03\x04 not a font at all").is_empty());
        // a hidden face (a dot first) isn't taken
        let hidden = renamed_copy(INTER_REGULAR, ".Tc Hidden", "Regular", ".TcHidden").unwrap();
        assert!(faces_in(&hidden).is_empty());
    }

    #[test]
    fn a_registered_file_draws_by_its_postscript_name_and_is_read_whole_only_when_drawn() {
        let dir = temp_dir("lazy");
        let path = dir.join("TcLazy.ttf");
        // a big file: its tables, then 20 MB past them that registering never reads
        let mut bytes = renamed_copy(INTER_SEMIBOLD, "Tc Lazy", "SemiBold", "TcLazy-SemiBold").unwrap();
        bytes.extend(vec![0u8; 20 << 20]);
        std::fs::write(&path, &bytes).unwrap();
        assert!(resolve("TcLazy-SemiBold").unwrap().stand_in, "not registered yet");
        let g = generation();
        let started = std::time::Instant::now();
        let got = register_file(&path);
        let took = started.elapsed();
        assert_eq!(got.len(), 1);
        let entry = got[0];
        assert!(!entry.is_loaded(), "only its header and names were read");
        assert!(took.as_millis() < 200, "registering a 20 MB file took {took:?}");
        assert!(generation() > g);
        assert!(families().contains(&"Tc Lazy".to_owned()));
        assert_eq!(family_faces("Tc Lazy").len(), 1);
        // a look at it doesn't keep it either
        assert_eq!(entry.with_face(|f| f.units_per_em()), Some(2048));
        assert!(!entry.is_loaded());
        // drawn: its own face (not a stand-in), its file read then
        let font = resolve("TcLazy-SemiBold").unwrap();
        assert!(!font.stand_in && std::ptr::eq(font.face, entry));
        assert!(entry.is_loaded());
        assert_eq!((font.face.weight, font.slant), (600, 0.0));
        // registered again (or a face of the same name in another file): the one already there
        let g = generation();
        let again = register_file(&path);
        assert!(again.len() == 1 && std::ptr::eq(again[0], entry));
        assert_eq!(generation(), g, "nothing new");
        let other = dir.join("TcLazyCopy.ttf");
        std::fs::write(&other, &bytes[..bytes.len() - (20 << 20)]).unwrap();
        assert!(std::ptr::eq(register_file(&other)[0], entry));
        // a file that isn't a font registers nothing
        let junk = dir.join("junk.ttf");
        std::fs::write(&junk, b"no font here").unwrap();
        assert!(register_file(&junk).is_empty());
        assert!(register_file(&dir.join("missing.ttf")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_registers_its_font_files_to_the_depth_asked() {
        let dir = temp_dir("folder");
        let regular = renamed_copy(INTER_REGULAR, "Tc Folder", "Regular", "TcFolder-Regular").unwrap();
        std::fs::write(dir.join("a.TTF"), regular).unwrap();
        std::fs::write(dir.join("notes.txt"), b"not a font").unwrap();
        let deeper = dir.join("more");
        std::fs::create_dir_all(&deeper).unwrap();
        let both = collection(&[
            renamed_copy(INTER_MEDIUM, "Tc Folder", "Medium", "TcFolder-Medium").unwrap(),
            renamed_copy(INTER_BOLD, "Tc Folder", "Bold", "TcFolder-Bold").unwrap(),
        ]);
        std::fs::write(deeper.join("b.ttc"), &both).unwrap();
        // the folder alone, then a level down too
        assert_eq!(register_folder(&dir, 1), 1);
        assert_eq!(family_faces("Tc Folder").len(), 1);
        assert_eq!(register_folder(&dir, 2), 2);
        let styles: Vec<String> = family_faces("Tc Folder").iter().map(|f| f.style.clone()).collect();
        assert_eq!(styles, ["Regular", "Medium", "Bold"]);
        // the collection's second face draws from its own place in the file
        let bold = resolve("TcFolder-Bold").unwrap();
        assert_eq!((bold.face.index, bold.face.weight, bold.stand_in), (1, 700, false));
        assert!(bold.face.face().is_some());
        assert_eq!(legacy_name("Tc Folder", 500, false), "TcFolder-Medium");
        assert_eq!(register_folder(&dir, 2), 0, "nothing new the second time");
        assert_eq!(register_folder(&dir.join("missing"), 3), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writes a copy of built-in face `src` named `postscript` (family `family`, style `style`)
    /// holding only `map` into a file of `dir` and registers it.
    fn remapped(dir: &Path, src: &[u8], map: &[(u32, char)], names: (&str, &str, &str)) -> &'static FaceEntry {
        let path = dir.join(format!("{}.ttf", names.2));
        std::fs::write(&path, remapped_copy(src, map, names).unwrap()).unwrap();
        register_file(&path)[0]
    }

    #[test]
    fn a_face_s_characters_are_read_from_its_character_map_alone() {
        let inter = &built_in()[0];
        assert!(inter.covers('A') && inter.covers('é') && inter.covers('Ж') && inter.covers('Ω'));
        assert!(!inter.covers('\u{05D0}') && !inter.covers('\u{4E00}'), "no Hebrew, no Han");
        let count: u32 = inter.coverage().iter().map(|(a, b)| b - a + 1).sum();
        assert!(count > 2000, "{count} characters");
        assert!(inter.coverage().windows(2).all(|w| w[0].1 + 1 < w[1].0), "ranges in order, apart");
        // a registered file's character map is read without the rest of the file
        let dir = temp_dir("coverage");
        let map = [(0x0531, 'A'), (0x0532, 'B'), (0x0534, 'C')];
        let entry = remapped(&dir, INTER_REGULAR, &map, ("Tc Cover", "Regular", "TcCover-Regular"));
        assert_eq!(entry.coverage(), &[(0x0531, 0x0532), (0x0534, 0x0534)]);
        assert!(!entry.is_loaded());
        assert!(entry.covers('\u{0532}') && !entry.covers('\u{0533}') && !entry.covers('A'));
        // a collection's second face, by its own map
        let both = collection(&[
            remapped_copy(INTER_REGULAR, &[(0x0535, 'A')], ("Tc Cover Two", "Regular", "TcCoverTwo-Regular")).unwrap(),
            remapped_copy(INTER_BOLD, &[(0x0536, 'A')], ("Tc Cover Two", "Bold", "TcCoverTwo-Bold")).unwrap(),
        ]);
        let path = dir.join("two.ttc");
        std::fs::write(&path, both).unwrap();
        let faces = register_file(&path);
        assert_eq!(faces[1].coverage(), &[(0x0536, 0x0536)]);
        assert_eq!(faces[0].coverage(), &[(0x0535, 0x0535)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn languages_are_matched_by_tag_then_by_language() {
        let s = |langs: &[&str], preferred: &[&str]| {
            let l: Vec<String> = langs.iter().map(|x| (*x).to_owned()).collect();
            let p: Vec<String> = preferred.iter().map(|x| (*x).to_owned()).collect();
            language_score(&l, &p)
        };
        assert_eq!(s(&["ja"], &["ja"]), 0);
        assert_eq!(s(&["ja"], &["ja-JP"]), 1);
        assert_eq!(s(&["ko"], &["en-US", "ko-KR"]), 3);
        assert_eq!(s(&["zh-Hant"], &["zh-TW"]), 0, "Taiwan writes traditional characters");
        assert_eq!(s(&["zh-Hant"], &["zh-Hant-HK"]), 0);
        assert_eq!(s(&["zh-Hans"], &["zh_CN"]), 0);
        assert_eq!(s(&["zh-Hans"], &["zh"]), 0);
        assert_eq!(s(&["zh-Hans"], &["zh-TW"]), 1);
        // script-only families and families for no language of the reader's: past them all
        assert_eq!(s(&["und-Arab"], &["ar"]), usize::MAX);
        assert_eq!(s(&[], &["ja"]), usize::MAX);
        assert_eq!(s(&["ja"], &[]), usize::MAX);
    }

    #[test]
    fn a_character_a_font_lacks_comes_from_the_interface_font_then_the_platform_s_families() {
        // Latin from Inter, at the weight asked for (the lighter of two as near)
        assert_eq!(fallback_face('A', 400, false), Some(&built_in()[0]));
        assert_eq!(fallback_face('A', 700, true), Some(&built_in()[3]));
        assert_eq!(fallback_face('A', 650, false), Some(&built_in()[2]));
        assert_eq!(fallback_face('A', 100, false), Some(&built_in()[0]));
        // a character no face has: none
        assert_eq!(fallback_face('\u{10FFFD}', 400, false), None);
        // Thai letters in three faces of two families: one for Japanese readers (two weights),
        // one for Korean ones; the second family lacks one of them
        let dir = temp_dir("fallbacks");
        let thai = |n: u32| (0x0E00 + 1..=0x0E00 + n).map(|c| (c, 'A')).collect::<Vec<_>>();
        let ja = remapped(&dir, INTER_REGULAR, &thai(3), ("Tc Fall Ja", "Regular", "TcFallJa-Regular"));
        let ja_bold = remapped(&dir, INTER_BOLD, &thai(3), ("Tc Fall Ja", "Bold", "TcFallJa-Bold"));
        let ko = remapped(&dir, INTER_REGULAR, &thai(2), ("Tc Fall Ko", "Regular", "TcFallKo-Regular"));
        let (k1, k3) = ('\u{0E01}', '\u{0E03}');
        // no families set: the first face registered that has it (of its family, the nearest weight)
        assert_eq!(fallback_face(k1, 400, false), Some(ja));
        assert_eq!(fallback_face(k1, 800, false), Some(ja_bold));
        // the platform's families in their order
        let g = generation();
        set_fallbacks(vec![Fallback::family("Tc Fall Ko", &["ko"]), Fallback::family("Tc Fall Ja", &["ja"])]);
        assert!(generation() > g, "texts laid out before may draw otherwise");
        assert_eq!(fallback_list().len(), 2);
        assert_eq!(fallback_face(k1, 400, false), Some(ko));
        assert_eq!(fallback_face(k3, 400, false), Some(ja), "only the second has it");
        // the order faces come in: their family's place, past them all for a face of none
        assert_eq!([fallback_rank(ko), fallback_rank(ja), fallback_rank(ja_bold)], [0, 1, 1]);
        assert_eq!(fallback_rank(&built_in()[0]), 2);
        // a face's file read once, shared
        assert_eq!(ja.data(), ja.data());
        assert_eq!(ja.data().map(<[u8]>::to_vec), std::fs::read(ja.path().unwrap()).ok());
        // the reader's languages first
        set_languages(vec!["ja-JP".into()]);
        assert_eq!(fallback_face(k1, 400, false), Some(ja));
        assert_eq!(fallback_face(k1, 700, false), Some(ja_bold));
        assert_eq!([fallback_rank(ja), fallback_rank(ko)], [0, 1]);
        set_languages(vec!["fr-FR".into(), "ko".into()]);
        assert_eq!(fallback_face(k1, 400, false), Some(ko));
        assert_eq!(fallback_face(k3, 400, false), Some(ja));
        // a family by its files
        set_languages(Vec::new());
        let file = ja.path().unwrap().to_path_buf();
        set_fallbacks(vec![Fallback { faces: FallbackFaces::Files(vec![(file, 0)]), langs: Vec::new() }]);
        assert_eq!(fallback_face(k1, 700, false), Some(ja), "only that file is in the list");
        // Latin still from Inter
        assert_eq!(fallback_face('Q', 400, false), Some(&built_in()[0]));
        set_fallbacks(Vec::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Times reading the system's fonts on this machine (`cargo test -p tooncraft-engine --
    /// --ignored system_fonts --nocapture`): the faces found and how long it took.
    #[test]
    #[ignore = "reads the machine's own fonts"]
    fn system_fonts_time() {
        let dirs: Vec<PathBuf> = [std::env::var_os("WINDIR").map(|w| PathBuf::from(w).join("Fonts"))]
            .into_iter()
            .flatten()
            .chain(["/usr/share/fonts", "/System/Library/Fonts", "/system/fonts"].map(PathBuf::from))
            .collect();
        let started = std::time::Instant::now();
        let n: usize = dirs.iter().map(|d| register_folder(d, 4)).sum();
        println!("{n} system faces in {:?}, {} families", started.elapsed(), families().len());
    }
}
