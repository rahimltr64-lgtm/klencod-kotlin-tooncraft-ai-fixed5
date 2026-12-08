//! A scene as a layered PSD: one frame, a frame animation, or a video timeline.
//!
//! One frame: the rows, top first, as the timeline lists them: a group of rows is a folder named
//! after it (open unless folded); a row is a folder of its own only when it must be (a mode of its
//! own besides Normal and Pass Through, below full opacity, hidden) or when every row is asked to
//! be; otherwise its drawing's layers go straight into what holds it, and a drawing of one layer
//! (or one group) names everything from it after the row. A drawing's groups are folders too.
//! Every layer is its pixels where its transform puts them on the canvas, at its opacity there,
//! with its mode, clipping and lock; hidden ones are kept, hidden. The paper is an opaque layer at
//! the bottom. With effects rasterized, anything with effects is the picture they make of it: a
//! row's or a group's as one layer; without, effects are left out.
//!
//! A frame animation: every frame's records in a closed folder "Frame n" of their own, the last
//! frame's on top; all but the last frame's written hidden, each record shown on its own frame
//! only. A video timeline: each row a row of clips (an open folder) holding each of its drawings,
//! each lasting its frames; a drawing of several layers laid together as one.
//!
//! A scene with a camera is written through it: the canvas is the camera's picture, everything
//! carried into it as the camera frames it at each frame.
//!
//! A text layer is kept live (its text, font, size, colours, alignment and where it sits, beside
//! its pixels) unless text is rasterized. A symbol layer is a smart object: its pixels, where its
//! clip's corners lie, and its clip's frame there as a PSD of its own kept once in the file (the
//! same records, the paper hidden, no flattened picture; symbols inside it the same again).

use std::cell::RefCell;
use std::collections::HashMap;

use super::psd::{
    MAX_RECORDS, PsdFile, PsdGradient, PsdKind, PsdLayer, PsdLinked, PsdPaint, PsdPlaced, PsdShape, PsdStroke, PsdText,
    PsdTextStyle, PsdTimeline, Timing, psd_file,
};
use crate::brush::BlendMode;
use crate::effects::EffectCache;
use crate::geom::Affine;
use crate::group_loop::RowTime;
use crate::groups::block_end;
use crate::layered::{Layered, composite, drawing_items, lay};
use crate::project::{AnimationLayer, Clip, Drawing, DrawingLayer, Id};
use crate::projfile::{FileIds, Kind};
use crate::raster::Raster;
use crate::symbol::{Symbol, SymbolPictures, show_symbols};
use crate::text::TextArt;
use crate::text::layout;
use crate::transform::{is_identity, place};

/// How frames go into a PSD.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PsdSettings {
    /// Anything with effects as the picture its effects make (else the effects are left out).
    pub rasterize_effects: bool,
    /// Every row as a folder of its own, its layers keeping their own names.
    pub rows_as_folders: bool,
    /// Vector layers as pixels (else each a closed folder of its shapes, kept as paths).
    pub rasterize_vectors: bool,
    /// Text layers as pixels (else kept live: their text and style beside their pixels).
    pub rasterize_text: bool,
}

/// What a PSD's frames are drawn from besides their scene: the project's file ids, its symbol clips
/// (shown by smart objects) and what their frames are drawn with.
#[derive(Clone, Copy)]
pub struct PsdSource<'a> {
    pub ids: &'a FileIds,
    pub symbols: &'a [Symbol],
    pub pictures: &'a SymbolPictures,
}

/// The files a PSD's smart objects show: one for each clip and frame, with its id.
#[derive(Default)]
struct Linked {
    files: Vec<PsdLinked>,
    by: HashMap<(Id, u32), String>,
}

/// One PSD being written: where its frames come from, how, and the files its smart objects show.
struct Job<'a> {
    src: PsdSource<'a>,
    settings: PsdSettings,
    app: &'a str,
    cap: u32,
    linked: RefCell<Linked>,
    /// The symbol clips whose PSDs this one is inside (shown inside themselves, they are pixels).
    chain: Vec<Id>,
}

impl<'a> Job<'a> {
    fn new(src: PsdSource<'a>, settings: PsdSettings, app: &'a str, cap: u32, chain: Vec<Id>) -> Job<'a> {
        Job { src, settings, app, cap, linked: RefCell::new(Linked::default()), chain }
    }

    /// `entries` (top first) written as a PSD of a canvas `canvas`.
    fn write(self, entries: &[Entry], canvas: (u32, u32), composite: Option<&[u8]>, timeline: PsdTimeline) -> Vec<u8> {
        let linked = self.linked.into_inner().files;
        write(entries, canvas, self.app, composite, timeline, &linked)
    }

    /// The id of the PSD of symbol `s`'s frame `frame`, made and kept the first time it is asked
    /// for; none when the symbol is already being written further out.
    fn linked_file(&self, s: &Symbol, frame: u32) -> Option<String> {
        if self.chain.contains(&s.clip.id) {
            return None;
        }
        let key = (s.clip.id, frame);
        if let Some(id) = self.linked.borrow().by.get(&key) {
            return Some(id.clone());
        }
        let data = self.symbol_psd(s, frame);
        let id = crate::projfile::random_uuid();
        let mut linked = self.linked.borrow_mut();
        linked.by.insert(key, id.clone());
        linked.files.push(PsdLinked { id: id.clone(), name: format!("{}.psd", s.clip.name), data });
        Some(id)
    }

    /// Symbol `s`'s frame `frame` as a PSD a smart object shows: its records at its own size (its
    /// camera's picture, when it has a camera), the paper hidden, no flattened picture.
    fn symbol_psd(&self, s: &Symbol, frame: u32) -> Vec<u8> {
        let canvas = (s.width.max(1), s.height.max(1));
        let mut clip = (*s.clip).clone();
        let mut pictures = self.src.pictures.clone();
        show_symbols(self.src.symbols, &mut clip, frame, canvas, &mut pictures);
        let size = psd_canvas(&clip, canvas);
        let mut chain = self.chain.clone();
        chain.push(s.clip.id);
        let inner = Job::new(self.src, self.settings, self.app, self.cap, chain);
        let mut entries = inner.frame_entries(&clip, frame, size);
        if let Some(paper) = entries.last_mut() {
            paper.visible = false;
        }
        inner.write(&entries, size, None, PsdTimeline::Still)
    }
}

/// A PSD that would need more records than a file holds ([`MAX_RECORDS`], a folder's start and
/// end each one): how many it would need. Such an export is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyLayers {
    pub needed: usize,
}

/// `entries` fit in one file.
fn fits(entries: &[Entry]) -> Result<(), TooManyLayers> {
    if entries.len() > MAX_RECORDS { Err(TooManyLayers { needed: entries.len() }) } else { Ok(()) }
}

/// The word a frame animation's folders are named with, before their number.
pub const FRAME_FOLDER: &str = "Frame";

/// One record before it is written: its pixels owned.
enum Part {
    Pixels(Raster),
    Text(Raster, Box<PsdText>),
    Placed(Raster, Box<PsdPlaced>),
    Solid([u8; 3]),
    Shape(PsdShape),
    Shaped(Raster, Box<PsdShape>),
    Start { open: bool, scene: bool },
    End,
}

struct Entry {
    name: String,
    part: Part,
    opacity: f32,
    visible: bool,
    blend: Option<BlendMode>,
    clipped: bool,
    alpha_locked: bool,
    timing: Option<Timing>,
}

impl Entry {
    fn end() -> Entry {
        Entry {
            name: String::new(),
            part: Part::End,
            opacity: 1.0,
            visible: true,
            blend: None,
            clipped: false,
            alpha_locked: false,
            timing: None,
        }
    }

    /// A picture at full opacity in Normal.
    fn plain(name: String, part: Part) -> Entry {
        Entry { name, part, blend: Some(BlendMode::Normal), ..Entry::end() }
    }
}

/// `entries` (top first) written as a PSD of a canvas `canvas` with the flattened picture
/// `composite` (none for a PSD a smart object shows) and the files its smart objects show.
fn write(
    entries: &[Entry],
    canvas: (u32, u32),
    app: &str,
    composite: Option<&[u8]>,
    timeline: PsdTimeline,
    linked: &[PsdLinked],
) -> Vec<u8> {
    let layers: Vec<PsdLayer<'_>> = entries
        .iter()
        .map(|e| PsdLayer {
            name: &e.name,
            kind: match &e.part {
                Part::Pixels(r) => PsdKind::Pixels(r),
                Part::Text(r, t) => PsdKind::Text(r, t),
                Part::Placed(r, p) => PsdKind::Placed(r, p),
                Part::Solid(c) => PsdKind::Solid(*c),
                Part::Shape(shape) => PsdKind::Shape(shape),
                Part::Shaped(r, shape) => PsdKind::Shaped(r, shape),
                Part::Start { open, scene } => PsdKind::GroupStart { open: *open, scene: *scene },
                Part::End => PsdKind::GroupEnd,
            },
            opacity: e.opacity,
            visible: e.visible,
            blend: e.blend,
            clipped: e.clipped,
            alpha_locked: e.alpha_locked,
            timing: e.timing,
        })
        .collect();
    psd_file(&PsdFile { width: canvas.0, height: canvas.1, app, layers: &layers, composite, timeline, linked })
}

/// Frame `frame` of `clip` (its symbols shown) on a canvas `canvas` as a PSD's bytes, its flattened
/// picture `composite` (premultiplied RGBA, the canvas's size), `app` naming the program; effects
/// worked on within `cap` pixels a side. Refused when it needs more records than a file holds.
#[allow(clippy::too_many_arguments)]
pub fn frame_psd(
    clip: &Clip,
    src: PsdSource<'_>,
    frame: u32,
    canvas: (u32, u32),
    settings: PsdSettings,
    composite: &[u8],
    app: &str,
    cap: u32,
) -> Result<Vec<u8>, TooManyLayers> {
    let job = Job::new(src, settings, app, cap, vec![clip.id]);
    let entries = job.frame_entries(clip, frame, canvas);
    fits(&entries)?;
    Ok(job.write(&entries, canvas, Some(composite), PsdTimeline::Still))
}

/// A frame animation of `frames` (each frame's scene, its symbols shown, and the frame), at `fps`,
/// as a PSD's bytes; the rest as for [`frame_psd`].
#[allow(clippy::too_many_arguments)]
pub fn frames_psd(
    frames: &[(Clip, u32)],
    src: PsdSource<'_>,
    fps: u32,
    canvas: (u32, u32),
    settings: PsdSettings,
    composite: &[u8],
    app: &str,
    cap: u32,
) -> Result<Vec<u8>, TooManyLayers> {
    let count = u32::try_from(frames.len()).unwrap_or(u32::MAX);
    let job = Job::new(src, settings, app, cap, frames.iter().map(|(c, _)| c.id).collect());
    let mut all = Vec::new();
    // the last frame on top
    for (p, (clip, frame)) in frames.iter().enumerate().rev() {
        let own = u32::try_from(p).unwrap_or(u32::MAX).saturating_add(1);
        let mut entries =
            vec![Entry::plain(format!("{FRAME_FOLDER} {own}"), Part::Start { open: false, scene: false })];
        entries.extend(job.frame_entries(clip, *frame, canvas));
        entries.push(Entry::end());
        for e in &mut entries {
            e.timing = Some(Timing::Frame { own, count, shown: e.visible });
            e.visible &= own == count;
        }
        all.extend(entries);
    }
    fits(&all)?;
    Ok(job.write(&all, canvas, Some(composite), PsdTimeline::Frames { count, fps }))
}

/// A video timeline of `scenes` (each scene, its symbols shown, and its first frame on the
/// timeline, from 0) laid end to end, `total` frames at `fps`, as a PSD's bytes; the rest as for
/// [`frame_psd`].
#[allow(clippy::too_many_arguments)]
pub fn video_psd(
    scenes: &[(Clip, u32)],
    src: PsdSource<'_>,
    total: u32,
    fps: u32,
    canvas: (u32, u32),
    settings: PsdSettings,
    composite: &[u8],
    app: &str,
    cap: u32,
) -> Result<Vec<u8>, TooManyLayers> {
    let job = Job::new(src, settings, app, cap, scenes.iter().map(|(c, _)| c.id).collect());
    let mut all = Vec::new();
    // the later scenes on top
    for (clip, offset) in scenes.iter().rev() {
        let fx = EffectCache::default();
        let times = clip.row_times(1);
        let w = Walk { job: &job, clip, times: &times, fx: &fx, canvas, view: view_at(clip, 1) };
        w.video_rows(0..clip.layers.len(), *offset, &mut all);
    }
    // the paper, all along
    let mut paper = paper(scenes.first().map(|(c, _)| c), 1);
    paper.timing = Some(Timing::Span { start: 0, length: total, fps });
    all.push(paper);
    fits(&all)?;
    Ok(job.write(&all, canvas, Some(composite), PsdTimeline::Video { total, fps }))
}

/// Whether row `row` has a place in a PSD: a camera, a sound row and a video row have none (a
/// symbol showing a video's clip keeps its picture).
fn pictured(row: &AnimationLayer) -> bool {
    !(row.is_camera() || row.sound || row.video.is_some())
}

/// The paper's record: an opaque layer of its colour at frame `frame`, named after its row, shown
/// as it is.
fn paper(clip: Option<&Clip>, frame: u32) -> Entry {
    let (colour, shown) = clip.map_or(([255; 3], true), |c| {
        let p = c.paper_colour_at(frame).premultiplied_bytes();
        ([p[0], p[1], p[2]], c.background_visible)
    });
    let name = clip.map_or(crate::project::PAPER_NAME, |c| c.paper.name.as_str());
    Entry { visible: shown, ..Entry::plain(name.to_owned(), Part::Solid(colour)) }
}

impl Job<'_> {
    /// The records of frame `frame` of `clip` on a canvas `canvas`, top first.
    fn frame_entries(&self, clip: &Clip, frame: u32, canvas: (u32, u32)) -> Vec<Entry> {
        let mut fx = EffectCache::default();
        if self.settings.rasterize_effects {
            fx.update(clip, frame, self.cap, self.src.ids);
        }
        let times = clip.row_times(frame);
        let mut out = Vec::new();
        let w = Walk { job: self, clip, times: &times, fx: &fx, canvas, view: view_at(clip, frame) };
        w.rows(0..clip.layers.len(), &mut out);
        out.push(paper(Some(clip), frame));
        out
    }
}

/// The map from `clip`'s canvas to the PSD's at frame `frame`: into its camera's picture, when it
/// has a camera (one that can't be undone, or none, leaves the canvas as it is).
fn view_at(clip: &Clip, frame: u32) -> Affine {
    clip.camera_at(frame).and_then(|(_, m)| m.inverse()).unwrap_or(Affine::IDENTITY)
}

/// The PSD's canvas for `clip` on a canvas of `canvas` pixels: its camera's picture's size when it
/// has a camera, else the canvas.
pub fn psd_canvas(clip: &Clip, canvas: (u32, u32)) -> (u32, u32) {
    clip.camera_at(1).map_or(canvas, |(c, _)| (c.width.max(1), c.height.max(1)))
}

struct Walk<'a> {
    job: &'a Job<'a>,
    clip: &'a Clip,
    times: &'a [Option<RowTime>],
    fx: &'a EffectCache,
    canvas: (u32, u32),
    /// From the scene's canvas to the PSD's (through the camera, if any).
    view: Affine,
}

impl Walk<'_> {
    /// A picture on the PSD's canvas: `r` where `m` puts it on the scene's canvas, carried through
    /// the camera.
    fn placed(&self, r: &Raster, m: Affine) -> Raster {
        let m = m.then(self.view);
        if is_identity(m) && (r.width(), r.height()) == self.canvas {
            r.clone()
        } else {
            place(r, m, self.canvas.0, self.canvas.1, false)
        }
    }

    /// Rows `range` of the scene, top first.
    fn rows(&self, range: std::ops::Range<usize>, out: &mut Vec<Entry>) {
        let mut i = range.start;
        while let Some(row) = self.clip.layers.get(i).filter(|_| i < range.end) {
            let end = block_end(&self.clip.layers, i).min(range.end);
            if !pictured(row) {
                i = end.max(i + 1);
                continue;
            }
            let time = self.times.get(i).and_then(Option::as_ref);
            let frame = time.map_or(1, |t| t.frame);
            let opacity = row.opacity_at(frame);
            if let Some(picture) = self.fx.get(row.id) {
                out.push(self.effected(row, picture, opacity));
            } else if row.is_group() {
                out.push(self.folder(row, opacity, !row.group.is_some_and(|g| g.collapsed), false));
                self.rows(i + 1..end, out);
                out.push(Entry::end());
            } else {
                self.row(row, time, opacity, out);
            }
            i = end.max(i + 1);
        }
    }

    /// A row or group of rows as the picture its effects make, at `opacity`.
    fn effected(&self, row: &AnimationLayer, picture: &Raster, opacity: f32) -> Entry {
        Entry {
            name: row.name.clone(),
            part: Part::Pixels(self.placed(picture, Affine::IDENTITY)),
            opacity,
            visible: row.visible,
            blend: Some(row.blend.mode()),
            clipped: row.masking.clipped,
            alpha_locked: row.alpha_lock,
            timing: None,
        }
    }

    /// A folder's start for row `row` at `opacity`; `scene` a video timeline's row of clips.
    fn folder(&self, row: &AnimationLayer, opacity: f32, open: bool, scene: bool) -> Entry {
        Entry {
            name: row.name.clone(),
            part: Part::Start { open, scene },
            opacity,
            visible: row.visible,
            blend: if row.blend.is_pass_through() { None } else { Some(row.blend.mode()) },
            clipped: row.masking.clipped,
            alpha_locked: row.alpha_lock,
            timing: None,
        }
    }

    /// A row of drawings: a folder when it must be one, its drawing's layers.
    fn row(&self, row: &AnimationLayer, time: Option<&RowTime>, opacity: f32, out: &mut Vec<Entry>) {
        let plain = row.blend.is_pass_through() || row.blend.mode() == BlendMode::Normal;
        let folder = self.job.settings.rows_as_folders || !plain || opacity < 1.0 || !row.visible;
        if folder {
            out.push(self.folder(row, opacity, true, false));
        }
        let shown = time.and_then(|t| row.drawings.iter().find(|d| d.covers(t.frame)).map(|d| (t, d)));
        if let Some((t, d)) = shown {
            let alone = d.layers.iter().filter(|l| l.depth == 0).count() == 1;
            let name = (!folder && alone).then_some(row.name.as_str());
            self.layers(row, d, t, 0..d.layers.len(), name, out);
        }
        if folder {
            out.push(Entry::end());
        }
    }

    /// Layers `range` of drawing `d` (shown by `row` at `time`), top first, each named `name` if
    /// given (else its own).
    fn layers(
        &self,
        row: &AnimationLayer,
        d: &Drawing,
        time: &RowTime,
        range: std::ops::Range<usize>,
        name: Option<&str>,
        out: &mut Vec<Entry>,
    ) {
        let local = i64::from(time.frame) - i64::from(d.start);
        let mut i = range.start;
        while let Some(l) = d.layers.get(i).filter(|_| i < range.end) {
            let end = block_end(&d.layers, i).min(range.end);
            let entry = |part, blend| Entry {
                name: name.unwrap_or(&l.name).to_owned(),
                part,
                opacity: l.opacity_at(local),
                visible: l.visible,
                blend,
                clipped: l.masking.clipped,
                alpha_locked: l.alpha_lock,
                timing: None,
            };
            let effected = self.fx.get(l.id);
            if l.is_group() {
                match effected {
                    // a group with effects: their picture, on the canvas as it is
                    Some(picture) => {
                        out.push(entry(Part::Pixels(self.placed(picture, Affine::IDENTITY)), Some(l.blend.mode())))
                    }
                    None => {
                        let open = !l.group.is_some_and(|g| g.collapsed);
                        let blend = if l.blend.is_pass_through() { None } else { Some(l.blend.mode()) };
                        out.push(entry(Part::Start { open, scene: false }, blend));
                        self.layers(row, d, time, i + 1..end, name, out);
                        out.push(Entry::end());
                    }
                }
            } else if let Some(part) = effected.is_none().then(|| self.live(row, l, time, local)).flatten() {
                out.push(entry(part, Some(l.blend.mode())));
            } else if let Some(art) =
                l.vector.as_ref().filter(|_| !self.job.settings.rasterize_vectors && effected.is_none())
            {
                // a vector layer kept as its shapes: a closed folder of them, the top one first
                let m = self.fx.world(row, l, time, local, self.clip.fps, true);
                let blend = if l.blend.is_pass_through() { None } else { Some(l.blend.mode()) };
                out.push(entry(Part::Start { open: false, scene: false }, blend));
                for shape in art.shapes.iter().rev() {
                    let record = Entry {
                        opacity: 1.0,
                        clipped: false,
                        alpha_locked: false,
                        ..entry(Part::Shape(psd_shape(shape, m.then(self.view))), Some(BlendMode::Normal))
                    };
                    out.push(record);
                }
                out.push(Entry::end());
            } else {
                let m = self.fx.world(row, l, time, local, self.clip.fps, true);
                let pixels = self.placed(effected.unwrap_or(&l.pixels), m);
                out.push(entry(Part::Pixels(pixels), Some(l.blend.mode())));
            }
            i = end.max(i + 1);
        }
    }

    /// Layer `l` (shown by `row` at `time`, `local` frames into its drawing) kept live: a symbol as a
    /// smart object, a text layer as live text (unless text is rasterized); none for anything else.
    fn live(&self, row: &AnimationLayer, l: &DrawingLayer, time: &RowTime, local: i64) -> Option<Part> {
        let world = self.fx.world(row, l, time, local, self.clip.fps, true);
        let m = world.then(self.view);
        if let Some(u) = l.symbol.as_ref() {
            let s = self.job.src.symbols.iter().find(|s| s.clip.id == u.clip)?;
            let frame = u.frame_at(&l.keyframes, local, self.clip.rate(), s.clip.rate(), s.clip.length());
            let file = self.job.linked_file(s, frame)?;
            let size = u.framed.unwrap_or((s.width, s.height));
            let placed =
                PsdPlaced { file, layer: self.job.src.ids.uuid(Kind::Object, l.id), corners: corners(m, size), size };
            return Some(Part::Placed(self.placed(&l.pixels, world), Box::new(placed)));
        }
        // a path layer: its pixels with its path, fill and stroke
        if let Some(art) = l.path.as_ref() {
            if self.job.settings.rasterize_vectors {
                return None;
            }
            let shape = psd_shape(&art.shape_at(&l.keyframes, local), m);
            return Some(Part::Shaped(self.placed(&l.pixels, world), Box::new(shape)));
        }
        let art = l.text.as_ref().filter(|_| !self.job.settings.rasterize_text)?;
        let text = live_text(art, l, local, m)?;
        Some(Part::Text(self.placed(&l.pixels, world), Box::new(text)))
    }

    /// Drawing `d` (shown by `row` at `time`) laid together on the canvas: its layers where they
    /// show, at their opacity and mode, masks laid as they show.
    fn drawing_picture(&self, row: &AnimationLayer, d: &Drawing, time: &RowTime) -> Raster {
        let local = i64::from(time.frame) - i64::from(d.start);
        let items = drawing_items(d, local, |l| {
            let m = self.fx.world(row, l, time, local, self.clip.fps, true);
            vec![Layered::One((self.fx.get(l.id).unwrap_or(&l.pixels), l.opacity_at(local), m, l.blend.mode()))]
        });
        let mut out = Raster::new(self.canvas.0, self.canvas.1);
        type Shown<'s> = (&'s Raster, f32, Affine, BlendMode);
        composite(&items, &mut out, &|&(r, opacity, m, mode): &Shown<'_>, dst: &mut Raster| {
            lay(dst, &self.placed(r, m), opacity, mode);
        });
        out
    }

    /// Rows `range` of the scene as a video timeline's, top first, its frame 1 at timeline frame
    /// `offset` (from 0).
    fn video_rows(&self, range: std::ops::Range<usize>, offset: u32, out: &mut Vec<Entry>) {
        let (cap, ids) = (self.job.cap, self.job.src.ids);
        let fps = self.clip.fps;
        let span = |start: u32, length: u32| Some(Timing::Span { start: offset.saturating_add(start), length, fps });
        let all = span(0, self.clip.length());
        let mut i = range.start;
        while let Some(row) = self.clip.layers.get(i).filter(|_| i < range.end) {
            let end = block_end(&self.clip.layers, i).min(range.end);
            if !pictured(row) {
                i = end.max(i + 1);
                continue;
            }
            let opacity = row.opacity_at(1);
            let first = row.drawings.iter().map(|d| d.start).min();
            // a row with effects, rasterized: their picture where its first drawing starts, all along
            let effected = (self.job.settings.rasterize_effects && !row.effects.is_empty())
                .then(|| first.or(row.group.map(|_| 1)))
                .flatten()
                .and_then(|f| {
                    let mut fx = EffectCache::default();
                    fx.update(self.clip, f, cap, ids);
                    fx.get(row.id).cloned()
                });
            if let Some(picture) = effected {
                out.push(Entry { timing: all, ..self.effected(row, &picture, opacity) });
            } else if row.is_group() {
                let open = !row.group.is_some_and(|g| g.collapsed);
                out.push(Entry { timing: all, ..self.folder(row, opacity, open, false) });
                self.video_rows(i + 1..end, offset, out);
                out.push(Entry { timing: all, ..Entry::end() });
            } else {
                out.push(Entry { timing: all, ..self.folder(row, opacity, true, true) });
                // the later drawings on top
                let mut drawings: Vec<&Drawing> = row.drawings.iter().collect();
                drawings.sort_by_key(|d| std::cmp::Reverse(d.start));
                for d in drawings {
                    let time = self.clip.row_times(d.start).get(i).cloned().flatten();
                    let time = time.unwrap_or(RowTime { frame: d.start, groups: Vec::new() });
                    let mut fx = EffectCache::default();
                    if self.job.settings.rasterize_effects && d.layers.iter().any(|l| !l.effects.is_empty()) {
                        fx.update(self.clip, d.start, cap, ids);
                    }
                    let w = Walk { fx: &fx, view: view_at(self.clip, d.start), ..*self };
                    let at = out.len();
                    if d.layers.iter().filter(|l| l.depth == 0).count() == 1 {
                        w.layers(row, d, &time, 0..d.layers.len(), None, out);
                    } else {
                        // several layers: laid together as one, unnamed
                        out.push(Entry::plain(String::new(), Part::Pixels(w.drawing_picture(row, d, &time))));
                    }
                    for e in out.iter_mut().skip(at) {
                        e.timing = span(d.start.saturating_sub(1), d.length);
                    }
                }
                out.push(Entry { timing: all, ..Entry::end() });
            }
            i = end.max(i + 1);
        }
    }
}

/// The corners of a picture `size` where `m` puts it: top left, top right, bottom right, bottom left.
fn corners(m: Affine, (w, h): (u32, u32)) -> [f32; 8] {
    let (w, h) = (w as f32, h as f32);
    let at = |x: f32, y: f32| (m.a * x + m.c * y + m.e, m.b * x + m.d * y + m.f);
    let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = [at(0.0, 0.0), at(w, 0.0), at(w, h), at(0.0, h)];
    [x0, y0, x1, y1, x2, y2, x3, y3]
}

/// Text layer `l` (its text `art`, `local` frames into its drawing, put on the canvas by `m`) as
/// live text: what it shows there, its style, and where it sits: its anchor on its first baseline
/// at its alignment's side, its boxes from there in points.
fn live_text(art: &TextArt, l: &DrawingLayer, local: i64, m: Affine) -> Option<PsdText> {
    let (laid, style, _) = art.lay_out(&l.keyframes, local)?;
    let shown = layout::trimmed(&art.text, style.end_trim);
    let text: String = shown.chars().map(|c| if c == '\n' || c == '\u{2029}' { '\r' } else { c }).collect();
    // each line to the next one's start, the last to the end and the return after it
    let starts: Vec<usize> =
        laid.lines.iter().enumerate().map(|(i, line)| if i == 0 { 0 } else { line.start }).collect();
    let runs: Vec<usize> = starts
        .iter()
        .enumerate()
        .map(|(i, &from)| {
            let to = starts.get(i + 1).copied().unwrap_or(shown.len());
            let n = shown.get(from..to.max(from)).map_or(0, |s| s.encode_utf16().count());
            if i + 1 == starts.len() { n + 1 } else { n }
        })
        .collect();
    let width = laid.width;
    // from the box's top left to the anchor (none without a line)
    let (ox, oy) = match laid.lines.first() {
        Some(first) => {
            let ox = match art.align {
                crate::text::TextAlign::Left => 0.0,
                crate::text::TextAlign::Center => -0.5 * width,
                crate::text::TextAlign::Right => -width,
            };
            (ox, -first.baseline)
        }
        None => (0.0, 0.0),
    };
    let points = |v: f32| (v / 72.0) * 72.0;
    let rect = |x: f32, y: f32, w: f32, h: f32| {
        let (left, top) = (points(x + ox), points(y + oy));
        [left, top, points(w) + left, points(h) + top]
    };
    let ink = l.pixels.painted_bounds();
    let ink =
        if ink.is_empty() { [0.0; 4] } else { [ink.x0 as f32, ink.y0 as f32, ink.width() as f32, ink.height() as f32] };
    let rgba = |c: crate::colour::Rgba| [c.r, c.g, c.b, c.a];
    Some(PsdText {
        transform: [m.a, m.b, m.c, m.d, m.e - (m.a * ox + m.c * oy), m.f - (m.b * ox + m.d * oy)],
        text,
        bounds: rect(0.0, 0.0, width, laid.height),
        bounding_box: rect(ink[0], ink[1], ink[2], ink[3]),
        style: PsdTextStyle {
            font: art.font.clone(),
            size: style.size,
            line_height: laid.line_height,
            line_spacing: style.line_spacing,
            letter_spacing: style.letter_spacing,
            align: art.align,
            colour: rgba(style.colour),
            stroke_colour: rgba(style.stroke_colour),
            stroke_width: style.stroke_width,
            runs,
        },
    })
}

/// What paint `p` lays in a PSD, where `m` puts its shape on the canvas: its colour (0..255 a
/// part, whatever its alpha), or its gradient with its line on the canvas; none for no paint.
fn psd_paint(p: &crate::vector::Paint, m: Affine) -> Option<PsdPaint> {
    if p.is_none() {
        return None;
    }
    if let Some(g) = p.gradient() {
        let at = |v: crate::geom::Vec2| {
            let q = m.apply(v);
            [q.x, q.y]
        };
        return Some(PsdPaint::Gradient(PsdGradient {
            radial: g.kind == crate::vector::gradient::GradientKind::Radial,
            stops: g.stops.iter().map(|s| ([s.colour.r, s.colour.g, s.colour.b, s.colour.a], s.at)).collect(),
            start: at(g.start),
            end: at(g.end),
        }));
    }
    p.colour().map(|c| PsdPaint::Solid([c.r, c.g, c.b].map(|v| v.clamp(0.0, 1.0) * 255.0)))
}

/// Whether paint `p` shows anything: a colour above 0 alpha, or a gradient with a stop above it.
fn shows(p: &crate::vector::Paint) -> bool {
    match p.gradient() {
        Some(g) => g.stops.iter().any(|s| s.colour.a > 0.0),
        None => !p.is_none() && p.colour().is_some_and(|c| c.a > 0.0),
    }
}

/// A vector shape as a PSD keeps it, where `m` puts it on the canvas: its path's points and
/// controls, its fill and its stroke (its width scaled with `m`), and its path's size there.
fn psd_shape(shape: &crate::vector::VectorShape, m: Affine) -> PsdShape {
    let at = |p: crate::geom::Vec2| {
        let q = m.apply(p);
        [q.x, q.y]
    };
    let subpaths = shape
        .subpaths
        .iter()
        .map(|sp| {
            let points = sp
                .points
                .iter()
                .map(|p| [at(p.inward.unwrap_or(p.at)), at(p.at), at(p.outward.unwrap_or(p.at))])
                .collect();
            (sp.closed, points)
        })
        .collect();
    let fill = psd_paint(&shape.fill, m);
    let scale = (m.a * m.d - m.b * m.c).abs().sqrt();
    let stroke =
        psd_paint(&shape.stroke, m).filter(|_| shows(&shape.stroke) && shape.stroke_width > 0.0).map(|paint| {
            PsdStroke {
                paint,
                opacity: shape.stroke.colour().map_or(1.0, |c| c.a.clamp(0.0, 1.0)),
                width: shape.stroke_width * if scale.is_finite() { scale } else { 1.0 },
                cap: shape.cap,
                join: shape.join,
                align: shape.align,
            }
        });
    // the path's bounds on the canvas
    let points: Vec<crate::geom::Vec2> = shape
        .subpaths
        .iter()
        .flat_map(|s| s.flatten(crate::vector::path::FLATNESS))
        .map(|p| m.apply(p))
        .filter(|p| p.is_finite())
        .collect();
    let size = match points.first() {
        Some(first) => {
            let (lo, hi) = points.iter().fold((*first, *first), |(lo, hi), p| {
                (
                    crate::geom::Vec2::new(lo.x.min(p.x), lo.y.min(p.y)),
                    crate::geom::Vec2::new(hi.x.max(p.x), hi.y.max(p.y)),
                )
            });
            [hi.x - lo.x, hi.y - lo.y]
        }
        None => [0.0; 2],
    };
    PsdShape { subpaths, fill, filled: shows(&shape.fill), stroke, size }
}

#[cfg(test)]
mod tests;
