//! A project, or rows in an open clip, made of a PSD.
//!
//! Only RGB files of three or four channels are taken. What the file holds decides the shape:
//!
//! - **A frame animation:** one row with a drawing for each of its frames, as long as the frame's
//!   delay at the clip's rate (a frame of no delay a fifteenth of a second), each holding the
//!   layers shown on that frame with the frame's opacity and offset; the layers show on every frame
//!   but the active one, which keeps their own visibility.
//! - **A video timeline:** a row for each layer at the top (a drawing over its time), a row for each
//!   timeline group (a drawing for each layer in it, the folders round it as groups of layers) and a
//!   group of rows for each other folder at the top; position, scale, turn and opacity tracks become
//!   keys.
//! - **Else a still picture:** one row with one drawing holding every layer (folders as groups of
//!   layers) on frame 1; in an open clip at the current frame, on the selected row when there is
//!   room there.
//!
//! Each layer keeps its name, visibility, opacity (times its fill opacity for pixels and folders),
//! blend mode, clipping and transparency lock (its position lock as the padlock when asked for);
//! its pixel mask is laid into its pixels. Type layers stay text (unless asked for as pixels), shape
//! layers become path layers, smart objects become symbol layers of clips made of the files they
//! show (filed in a folder named after the PSD), and drop shadows and blurred smart objects keep
//! their effect. Adjustment layers are left out.
//!
//! The PSD's pixels map to the clip's at the clip's top left, everything shrunk when the PSD is
//! larger. A layer reaching past the canvas keeps all its pixels shrunk to fit it and scaled back
//! up (Downscale), or only the part on it (Clip). With Single Image the flattened picture alone is
//! taken (the layers when the file has none, and a note says so).

use std::collections::HashMap;

use super::canvas::{Entry, Picture, blend_of, crop, fit_within, layer_rgba, place, tree};
use super::descriptor::{Descriptor, Value, versioned};
use super::shape::PsdPaintProps;
use super::text::PsdTextProps;
use super::timing::seconds;
use super::{ColourMode, Divider, Psd, PsdError, Record, damaged};
use crate::blending::{self, Blend};
use crate::colour::Rgba;
use crate::easing::{EaseKind, Easing};
use crate::effects::{DROP_SHADOW, Effect, EffectKind, GAUSSIAN_BLUR};
use crate::geom::{Affine, Vec2};
use crate::keyframes::{FLOAT, KeyValue, OPACITY, POINT, POSITION, ROTATION, SCALE_X, SCALE_Y};
use crate::project::{
    AnimationLayer, Clip, DEFAULT_FPS, Drawing, DrawingLayer, Id, MAX_FPS, MAX_SIDE, MIN_FPS, Project,
};
use crate::text::{TextAlign, TextArt};
use crate::transform::Transform;
use crate::vector::gradient::{Gradient, GradientKind, Stop};
use crate::vector::path::{PathPoint, Subpath};
use crate::vector::path_layer::PathArt;
use crate::vector::{Paint, StrokeAlign, VectorShape};

/// The largest canvas side a PSD makes.
pub const LIMIT: u32 = MAX_SIDE;
/// The longest a frame of a frame animation lasts, in frames.
const MOST_FRAMES: u32 = 100_000;
/// The unit of lengths in points.
const POINTS: [u8; 4] = *b"#Pnt";
/// How deep PSDs inside PSDs are read.
const MOST_NESTING: usize = 16;
/// The blocks that make a record an adjustment layer.
const ADJUSTMENTS: [&[u8; 4]; 17] = [
    b"brit", b"levl", b"curv", b"expA", b"vibA", b"hue ", b"hue2", b"blnc", b"blwh", b"phfl", b"mixr", b"clrL",
    b"nvrt", b"post", b"thrs", b"grdm", b"selc",
];

/// Settings' Import › PSD.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PsdOptions {
    /// Import Mode: Single Image (else Separate Layers).
    pub single_image: bool,
    /// Resolution Limit Handling: Clip (else Downscale).
    pub clip: bool,
    /// Import Layer Locked States.
    pub locked_states: bool,
    /// Import Text as Pixel Layer.
    pub text_as_pixels: bool,
}

/// What was done to layers reaching past the canvas: nothing, cut, or shrunk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Adjustment {
    #[default]
    None,
    Clipped,
    Downscaled,
}

/// What an import made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub adjustment: Adjustment,
    /// Single Image was asked for and the file has no flattened picture (its layers came in).
    pub missing_image: bool,
    /// The drawing reaching furthest.
    pub last_drawing: Option<Id>,
    /// It was a frame animation (a new clip of it loops).
    pub frames: bool,
    /// The rows it added to the clip (at its top).
    pub rows: usize,
}

/// Where an import into an open clip puts a still picture: the current frame, the selected row (by
/// place, top first) and how long a new drawing lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub frame: u32,
    pub row: Option<usize>,
    pub length: u32,
}

/// Reads an embedded picture that isn't a PSD: its size and straight RGBA (none when it can't).
pub type PictureReader<'h> = &'h dyn Fn(&[u8]) -> Option<(u32, u32, Vec<u8>)>;

/// Told how far an import is (0 to 1) as it takes the PSD's layers in; false calls it off.
pub type Progress<'h> = &'h dyn Fn(f32) -> bool;

/// What a whole import shares, PSDs inside it too.
struct Shared<'h> {
    options: PsdOptions,
    pictures: PictureReader<'h>,
    now_ms: i64,
    /// The top PSD's name: its smart objects' clips go in a folder named so.
    psd_name: String,
    folder: Option<Id>,
    adjustment: Adjustment,
    depth: usize,
    /// Told how far the import is, by the top PSD's records begun of all of them.
    progress: Option<Progress<'h>>,
    begun: usize,
    records: usize,
}

/// Whether a block of `key` makes its record an adjustment layer (left out).
pub fn adjustment_key(key: &[u8; 4]) -> bool {
    ADJUSTMENTS.contains(&key)
}

/// Whether the reader takes `psd`: RGB, three or four channels, channels of colour, transparency
/// and masks only.
pub fn check(psd: &Psd<'_>) -> Result<(), PsdError> {
    if !(3..=4).contains(&psd.channels) {
        return Err(PsdError::ChannelCount(psd.channels));
    }
    if psd.mode != ColourMode::Rgb {
        return Err(PsdError::ColourMode(psd.mode as u16));
    }
    if psd.records.iter().any(|r| r.channels.iter().any(|c| !(-3..=2).contains(&c.id))) {
        return Err(damaged("a layer has channels besides its colour, transparency and masks"));
    }
    Ok(())
}

/// The rate a new clip of `psd` gets: its timeline's, else 50 for a frame animation with delays
/// (15 without), else 24.
pub fn fps_of(psd: &Psd<'_>) -> u32 {
    let clamp = |v: f64| (v.round() as u32).clamp(MIN_FPS, MAX_FPS);
    if let Some(t) = psd.timeline() {
        return clamp(t.fps);
    }
    if let Some(a) = psd.frame_animation() {
        return if a.frames.iter().any(|f| f.1 != 0) { 50 } else { 15 };
    }
    DEFAULT_FPS
}

/// The name a file gives what is made of it: its name without its ending.
pub fn stem(file_name: &str) -> String {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    match base.rsplit_once('.') {
        Some((s, _)) if !s.is_empty() => s.to_owned(),
        _ => base.to_owned(),
    }
}

/// A new project of PSD `bytes` (a file named `name`): its size the PSD's shrunk to fit the
/// largest canvas, its rate the PSD's, one scene of what the PSD holds. `pictures` reads embedded
/// pictures that aren't PSDs; `now_ms` dates the folder its smart objects' clips go in.
pub fn new_project(
    bytes: &[u8],
    name: &str,
    options: PsdOptions,
    pictures: PictureReader<'_>,
    now_ms: i64,
) -> Result<(Project, Imported), PsdError> {
    new_project_told(bytes, name, (options, pictures), now_ms, None)
}

/// As [`new_project`], `progress` told how far it is as it goes (and heard: false calls the import
/// off, [`PsdError::Cancelled`]).
pub fn new_project_told(
    bytes: &[u8],
    name: &str,
    (options, pictures): (PsdOptions, PictureReader<'_>),
    now_ms: i64,
    progress: Option<Progress<'_>>,
) -> Result<(Project, Imported), PsdError> {
    let psd = Psd::read(bytes)?;
    check(&psd)?;
    let title = stem(name);
    let (w, h) = fit_within(psd.width, psd.height, LIMIT, LIMIT);
    let mut project = Project::blank(&title, w, h);
    let mut scene = project.new_empty_scene("Scene 1", fps_of(&psd));
    scene.layers.clear();
    let mut shared = Shared {
        options,
        pictures,
        now_ms,
        psd_name: title.clone(),
        folder: None,
        adjustment: Adjustment::None,
        depth: 0,
        progress,
        begun: 0,
        records: psd.records.len(),
    };
    let mut imported = import(&mut project, &mut scene, (w, h), &psd, &title, None, &mut shared)?;
    project.scenes.push(scene);
    imported.adjustment = shared.adjustment;
    Ok((project, imported))
}

/// PSD `bytes` (a file named `name`) put into `clip` of `project` (its canvas `canvas`): its rows
/// added at the top (a still picture as `placement` says), its smart objects' clips added to the
/// project.
pub fn import_into(
    project: &mut Project,
    clip: &mut Clip,
    canvas: (u32, u32),
    bytes: &[u8],
    name: &str,
    options: PsdOptions,
    placement: Placement,
    pictures: PictureReader<'_>,
    now_ms: i64,
) -> Result<Imported, PsdError> {
    let psd = Psd::read(bytes)?;
    check(&psd)?;
    let mut shared = Shared {
        options,
        pictures,
        now_ms,
        psd_name: stem(name),
        folder: None,
        adjustment: Adjustment::None,
        depth: 0,
        progress: None,
        begun: 0,
        records: psd.records.len(),
    };
    let mut imported = import(project, clip, canvas, &psd, &stem(name), Some(placement), &mut shared)?;
    imported.adjustment = shared.adjustment;
    Ok(imported)
}

/// Changes to a record in one drawing: shown or not, its opacity, its offset (PSD pixels) and its
/// keys.
#[derive(Clone, Debug, Default)]
struct Override {
    visible: Option<bool>,
    opacity: Option<f64>,
    offset: Option<(f64, f64)>,
    tracks: Option<Descriptor>,
}

/// One PSD going into a clip.
struct Job<'a, 'p, 'h> {
    psd: &'a Psd<'a>,
    /// The records worked from: the file's, or the flattened picture alone.
    records: Vec<Record<'a>>,
    /// The flattened picture standing as record 0 (straight RGBA, the PSD's size).
    composite: Option<Vec<u8>>,
    project: &'p mut Project,
    shared: &'p mut Shared<'h>,
    canvas: (u32, u32),
    /// From the PSD's pixels to the clip's.
    scale: f64,
    fps: u32,
    /// Each embedded file's clip, by its id.
    linked: HashMap<String, Id>,
    ppi: f64,
    /// The global light's angle, degrees.
    light: f64,
    /// The drawing reaching furthest.
    last: Option<(u32, Id)>,
}

/// A record standing for the flattened picture.
fn composite_record<'a>(name: &str, w: u32, h: u32) -> Record<'a> {
    let side = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
    Record {
        rect: [0, 0, side(h), side(w)],
        channels: Vec::new(),
        blend: *b"norm",
        opacity: 255,
        clipping: false,
        flags: 0,
        mask: None,
        real_mask: None,
        name: name.to_owned(),
        blocks: Vec::new(),
    }
}

/// What `psd` (named `name`) holds put into `clip` (canvas `canvas`); `placement` for an open clip.
fn import(
    project: &mut Project,
    clip: &mut Clip,
    canvas: (u32, u32),
    psd: &Psd<'_>,
    name: &str,
    placement: Option<Placement>,
    shared: &mut Shared<'_>,
) -> Result<Imported, PsdError> {
    let mut imported = Imported::default();
    // the flattened picture, read only when it is taken
    let merged = || if psd.has_merged_flag() { psd.merged_pixels().ok().flatten() } else { None };
    let (records, composite) = if shared.options.single_image && psd.has_merged_flag() {
        match merged() {
            Some(px) => (vec![composite_record(name, psd.width, psd.height)], Some(px)),
            None => (Vec::new(), None),
        }
    } else if psd.records.is_empty() {
        match merged() {
            Some(px) => (vec![composite_record("Background", psd.width, psd.height)], Some(px)),
            None => (Vec::new(), None),
        }
    } else {
        imported.missing_image = shared.options.single_image;
        (psd.records.clone(), None)
    };
    let scale = (f64::from(canvas.0) / f64::from(psd.width.max(1)))
        .min(f64::from(canvas.1) / f64::from(psd.height.max(1)))
        .min(1.0);
    let ppi = psd
        .resource(1005)
        .and_then(|d| d.first_chunk::<4>())
        .map(|b| f64::from(u32::from_be_bytes(*b)) / 65_536.0)
        .filter(|v| *v > 0.0)
        .unwrap_or(72.0);
    let light =
        psd.resource(1037).and_then(|d| d.first_chunk::<4>()).map_or(120.0, |b| f64::from(i32::from_be_bytes(*b)));
    let mut job = Job {
        psd,
        records,
        composite,
        project,
        shared,
        canvas,
        scale,
        fps: clip.fps.max(1),
        linked: HashMap::new(),
        ppi,
        light,
        last: None,
    };
    job.import_linked()?;
    let rows = if job.records.is_empty() {
        // a flattened picture asked for and unreadable: nothing
        Vec::new()
    } else if let Some(anim) = psd.frame_animation() {
        imported.frames = true;
        job.frame_rows(&anim, &clip.layers)?
    } else if psd.timeline().is_some() {
        job.timeline_rows()?
    } else {
        match placement {
            None => job.still_rows(&clip.layers, 1, 1)?,
            Some(p) => {
                // the selected row when it is a row of drawings with room at the frame
                let frame = p.frame.max(1);
                let room = p.row.and_then(|i| clip.layers.get(i).map(|r| (i, r))).filter(|(_, r)| {
                    r.holds_drawings() && !r.sound && r.video.is_none() && !r.drawings.iter().any(|d| d.covers(frame))
                });
                match room {
                    Some((i, r)) => {
                        let next = r.drawings.iter().map(|d| d.start).filter(|&s| s > frame).min();
                        let end = frame.saturating_add(p.length.max(1) - 1);
                        let end = next.map_or(end, |s| end.min(s - 1));
                        let drawing = job.still_drawing(frame, end)?;
                        job.note_drawing(&drawing);
                        if let Some(row) = clip.layers.get_mut(i) {
                            let at = row.drawings.iter().position(|d| d.start > frame).unwrap_or(row.drawings.len());
                            row.drawings.insert(at, drawing);
                        }
                        Vec::new()
                    }
                    None => job.still_rows(&clip.layers, frame, frame)?,
                }
            }
        }
    };
    imported.rows = rows.len();
    imported.last_drawing = job.last.map(|(_, id)| id);
    // the new rows at the top, in their order
    let mut layers = rows;
    layers.append(&mut clip.layers);
    clip.layers = layers;
    clip.settle_groups();
    Ok(imported)
}

impl<'a> Job<'a, '_, '_> {
    fn record(&self, i: usize) -> Option<&Record<'a>> {
        self.records.get(i)
    }

    /// Remembers `d` if it reaches further than any drawing made so far.
    fn note_drawing(&mut self, d: &Drawing) {
        if self.last.is_none_or(|(end, _)| d.end() > end) {
            self.last = Some((d.end(), d.id));
        }
    }

    /// A new row named as the app names one ("Layer N", the lowest N not taken among `taken`).
    fn plain_row(&mut self, taken: &[AnimationLayer]) -> AnimationLayer {
        let name = Project::free_name("Layer", taken.iter().map(|l| l.name.as_str()));
        let mut row = self.project.new_animation_layer(&name);
        row.drawings.clear();
        row
    }

    /// A still picture's row: one drawing from `start` to `end` holding every record.
    fn still_rows(&mut self, taken: &[AnimationLayer], start: u32, end: u32) -> Result<Vec<AnimationLayer>, PsdError> {
        let mut row = self.plain_row(taken);
        let d = self.still_drawing(start, end)?;
        self.note_drawing(&d);
        row.drawings.push(d);
        Ok(vec![row])
    }

    fn still_drawing(&mut self, start: u32, end: u32) -> Result<Drawing, PsdError> {
        let entries = tree(&self.records);
        let layers = self.layers_of(&entries, 0, &|_| Override::default())?;
        Ok(self.drawing(start, end, layers))
    }

    /// A drawing from `start` to `end` holding `layers`.
    fn drawing(&mut self, start: u32, end: u32, layers: Vec<DrawingLayer>) -> Drawing {
        let start = start.max(1);
        let length = end.max(start) - start + 1;
        Drawing { id: self.project.new_id(), start, length, layers }
    }

    /// A frame animation's row: a drawing a frame, laid end to end from frame 1.
    fn frame_rows(
        &mut self,
        anim: &super::timing::FrameAnimation,
        taken: &[AnimationLayer],
    ) -> Result<Vec<AnimationLayer>, PsdError> {
        let n = self.records.len();
        // each record's state on each frame: shown (carried on from the frame before, shown at
        // first), and the frame's own opacity and offset
        let mut shown = vec![vec![true; anim.frames.len()]; n];
        let mut opacity = vec![vec![None; anim.frames.len()]; n];
        let mut offset = vec![vec![None; anim.frames.len()]; n];
        for i in 0..n {
            let states = self.record(i).map(Record::frame_states).unwrap_or_default();
            let mut prev = true;
            for (k, (id, _)) in anim.frames.iter().enumerate() {
                let state = states.iter().find(|s| s.frames.contains(id));
                let v = state.and_then(|s| s.shown).unwrap_or(prev);
                prev = v;
                if let Some(s) = shown.get_mut(i).and_then(|r| r.get_mut(k)) {
                    *s = v;
                }
                if let Some(o) = opacity.get_mut(i).and_then(|r| r.get_mut(k)) {
                    *o = state.and_then(|s| s.opacity).map(|v| v.clamp(0.0, 1.0));
                }
                if let Some(o) = offset.get_mut(i).and_then(|r| r.get_mut(k)) {
                    *o = state.and_then(|s| s.offset);
                }
            }
        }
        let entries = tree(&self.records);
        let mut row = self.plain_row(taken);
        let mut start = 1u32;
        for (k, (_, delay)) in anim.frames.iter().enumerate() {
            let secs = if *delay == 0 { 1.0 / 15.0 } else { f64::from(*delay) / 100.0 };
            let length = ((secs * f64::from(self.fps)).round() as u32).clamp(1, MOST_FRAMES);
            let on = |i: usize| shown.get(i).and_then(|r| r.get(k)).copied().unwrap_or(true);
            let kept = filter(&entries, &on);
            let active = anim.active == Some(k);
            let over = |i: usize| Override {
                visible: if active { None } else { Some(true) },
                opacity: opacity.get(i).and_then(|r| r.get(k)).copied().flatten(),
                offset: offset.get(i).and_then(|r| r.get(k)).copied().flatten(),
                tracks: None,
            };
            let layers = self.layers_of(&kept, 0, &over)?;
            let d = self.drawing(start, start + length - 1, layers);
            start = start.saturating_add(length);
            self.note_drawing(&d);
            row.drawings.push(d);
        }
        Ok(vec![row])
    }

    /// A record's span on the video timeline in frames (from 1, its last included), none without
    /// one.
    fn span(&self, i: usize) -> Option<(u32, u32)> {
        let s = self.record(i)?.time_span()?;
        let fps = f64::from(self.fps);
        let start = ((s.start + s.in_time) * fps).round().max(0.0) as u32 + 1;
        let end = (((s.start + s.out_time) * fps).round().max(0.0) as u32).max(start);
        Some((start, end))
    }

    /// The video timeline's rows.
    fn timeline_rows(&mut self) -> Result<Vec<AnimationLayer>, PsdError> {
        let entries = tree(&self.records);
        let mut rows = Vec::new();
        self.timeline_level(&entries, 0, &mut rows)?;
        Ok(rows)
    }

    /// The rows of `entries` (top first) at `depth`.
    fn timeline_level(
        &mut self,
        entries: &[Entry],
        depth: usize,
        rows: &mut Vec<AnimationLayer>,
    ) -> Result<(), PsdError> {
        for e in entries {
            match e {
                Entry::Layer(i) => {
                    let Some(mut row) = self.named_row(*i) else { continue };
                    row.depth = depth;
                    if let Some((start, end)) = self.span(*i) {
                        let tracks = self.record(*i).and_then(|r| r.metadata(b"tmln"));
                        let over = Override { tracks, ..Override::default() };
                        let layers = self.layers_of(std::slice::from_ref(e), 0, &|_| over.clone())?;
                        let d = self.drawing(start, end, layers);
                        self.note_drawing(&d);
                        row.drawings.push(d);
                    }
                    rows.push(row);
                }
                Entry::Folder(i, held) => {
                    let scene =
                        matches!(self.record(*i).and_then(Record::divider), Some(Divider::Start { sub: 1, .. }));
                    if scene {
                        let Some(mut row) = self.named_row(*i) else { continue };
                        row.depth = depth;
                        let mut drawings = Vec::new();
                        self.scene_drawings(held, &[], &mut drawings)?;
                        finish_row(&mut drawings);
                        for d in &drawings {
                            self.note_drawing(d);
                        }
                        row.drawings = drawings;
                        rows.push(row);
                    } else {
                        let Some(r) = self.record(*i).cloned() else { continue };
                        let mut group = self.project.new_row_group(&r.name);
                        let (opacity, blend) = (f32::from(r.opacity) / 255.0, blend_of(&r.blend));
                        group.opacity = opacity;
                        group.blend = blend.unwrap_or(Blend::PassThrough);
                        group.depth = depth;
                        rows.push(group);
                        self.timeline_level(held, depth + 1, rows)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// A row named after record `i`, at its opacity and with its blend mode (no drawings yet).
    fn named_row(&mut self, i: usize) -> Option<AnimationLayer> {
        let r = self.record(i)?;
        let (name, opacity, blend) = (r.name.clone(), f32::from(r.opacity) / 255.0, blend_of(&r.blend));
        let mut row = self.project.new_animation_layer(&name);
        row.drawings.clear();
        row.opacity = opacity;
        row.blend = blend.unwrap_or(Blend::PassThrough);
        Some(row)
    }

    /// A drawing for each layer under a timeline group (`held`, top first), each holding the
    /// folders round it (`chain`, outermost first) and itself.
    fn scene_drawings(&mut self, held: &[Entry], chain: &[usize], out: &mut Vec<Drawing>) -> Result<(), PsdError> {
        for e in held {
            match e {
                Entry::Layer(i) => {
                    let Some((start, end)) = self.span(*i) else { continue };
                    let mut entry = e.clone();
                    for f in chain.iter().rev() {
                        entry = Entry::Folder(*f, vec![entry]);
                    }
                    let tracks = self.record(*i).and_then(|r| r.metadata(b"tmln"));
                    let leaf = *i;
                    let over = move |j: usize| Override {
                        tracks: if j == leaf { tracks.clone() } else { None },
                        ..Override::default()
                    };
                    let layers = self.layers_of(&[entry], 0, &over)?;
                    out.push(self.drawing(start, end, layers));
                }
                Entry::Folder(i, inner) => {
                    let mut c = chain.to_vec();
                    c.push(*i);
                    self.scene_drawings(inner, &c, out)?;
                }
            }
        }
        Ok(())
    }

    /// The drawing layers of `entries` (top first) at `depth`, each folder followed by what it
    /// holds; `over` the changes for each record.
    fn layers_of(
        &mut self,
        entries: &[Entry],
        depth: usize,
        over: &dyn Fn(usize) -> Override,
    ) -> Result<Vec<DrawingLayer>, PsdError> {
        let mut out = Vec::new();
        for e in entries {
            match e {
                Entry::Layer(i) => {
                    if let Some(mut l) = self.layer(*i, &over(*i))? {
                        l.depth = depth;
                        out.push(l);
                    }
                }
                Entry::Folder(i, held) => {
                    let Some(r) = self.record(*i).cloned() else { continue };
                    let o = over(*i);
                    let mut g = self.project.new_layer_group(&r.name);
                    if let Some(group) = g.group.as_mut() {
                        group.collapsed = matches!(r.divider(), Some(Divider::Start { open: false, .. }));
                    }
                    g.visible = o.visible.unwrap_or(!r.hidden());
                    g.opacity = (self.opacity(&r, &o) * f64::from(r.fill_opacity()) / 255.0) as f32;
                    g.blend = blend_of(&r.blend).unwrap_or(Blend::PassThrough);
                    g.masking.clipped = r.clipping;
                    g.alpha_lock = r.flags & 1 != 0 || r.protection() & 1 != 0;
                    g.locked = self.shared.options.locked_states && r.protection() & 4 != 0;
                    g.depth = depth;
                    if let Some(fx) = self.drop_shadow(&r) {
                        g.effects.push(fx);
                    }
                    out.push(g);
                    out.extend(self.layers_of(held, depth + 1, over)?);
                }
            }
        }
        Ok(out)
    }

    /// Record `r`'s opacity (or the drawing's own), 0..1.
    fn opacity(&self, r: &Record<'_>, o: &Override) -> f64 {
        o.opacity.unwrap_or(f64::from(r.opacity) / 255.0).clamp(0.0, 1.0)
    }

    /// A record is begun: how far the import is told (the records of a PSD inside it tell how
    /// far the top one is); called off, [`PsdError::Cancelled`].
    fn begin_record(&mut self) -> Result<(), PsdError> {
        let s = &mut *self.shared;
        let Some(progress) = s.progress else { return Ok(()) };
        let told = (s.begun as f32 / s.records.max(1) as f32).min(1.0);
        if s.depth == 0 {
            s.begun += 1;
        }
        if progress(told) { Ok(()) } else { Err(PsdError::Cancelled) }
    }

    /// The drawing layer record `i` makes (none for one left out).
    fn layer(&mut self, i: usize, o: &Override) -> Result<Option<DrawingLayer>, PsdError> {
        self.begin_record()?;
        let Some(r) = self.record(i).cloned() else { return Ok(None) };
        if r.blocks.iter().any(|b| adjustment_key(&b.key)) {
            return Ok(None);
        }
        let offset = o.offset.unwrap_or((0.0, 0.0));
        let mut l = if let Some(p) = r.block(b"SoLd").and_then(|_| r.placed()) {
            match self.linked.get(&p.id).copied() {
                Some(clip) => self.symbol_layer(&r, clip, &p, offset),
                None => return Ok(None),
            }
        } else if r.block(b"vmsk").is_some() || r.block(b"vsms").is_some() {
            self.path_layer(&r, offset)
        } else if let Some(t) = (!self.shared.options.text_as_pixels).then(|| r.text()).flatten() {
            self.text_layer(&r, &t, offset)
        } else {
            let pixel = self.pixel_layer(i, &r, offset)?;
            let fill = f64::from(r.fill_opacity()) / 255.0;
            DrawingLayer { opacity: (self.opacity(&r, o) * fill) as f32, ..pixel }
        };
        if l.text.is_some() || l.path.is_some() || l.symbol.is_some() {
            l.opacity = self.opacity(&r, o) as f32;
        }
        l.visible = o.visible.unwrap_or(!r.hidden());
        l.blend = blend_of(&r.blend).unwrap_or(blending::NORMAL);
        l.masking.clipped = r.clipping;
        l.alpha_lock = r.flags & 1 != 0 || r.protection() & 1 != 0;
        l.locked = self.shared.options.locked_states && r.protection() & 4 != 0;
        if let Some(fx) = self.drop_shadow(&r) {
            l.effects.push(fx);
        }
        if let Some(tracks) = &o.tracks {
            self.keys(&mut l, tracks);
        }
        Ok(Some(l))
    }

    /// Record `i`'s pixels as a pixel layer: where they lie on the canvas, shrunk with it; reaching
    /// past the canvas, all of them shrunk to fit it and scaled back up (Downscale) or the part on
    /// it (Clip).
    fn pixel_layer(&mut self, i: usize, r: &Record<'_>, offset: (f64, f64)) -> Result<DrawingLayer, PsdError> {
        let mut l = self.project.new_drawing_layer(&r.name);
        let picture: Option<Picture> = match (&self.composite, i) {
            (Some(px), 0) => Some((px.clone(), (self.psd.width, self.psd.height), (0, 0))),
            _ => layer_rgba(self.psd, r, true)?,
        };
        let Some((rgba, (w, h), (left, top))) = picture else { return Ok(l) };
        let (cw, ch) = self.canvas;
        let k = self.scale;
        let inside = left >= 0
            && top >= 0
            && i64::from(left) + i64::from(w) <= i64::from(cw)
            && i64::from(top) + i64::from(h) <= i64::from(ch);
        let moved = offset != (0.0, 0.0);
        if inside || self.shared.options.clip {
            let part = if inside {
                Some((rgba, (w, h), (left, top)))
            } else {
                self.shared.adjustment = Adjustment::Clipped;
                crop(&rgba, (w, h), (left, top), (cw, ch))
            };
            let Some((rgba, size, (x, y))) = part else { return Ok(l) };
            l.pixels = place(&rgba, size, (i64::from(x), i64::from(y)), (k, k), self.canvas);
            if moved {
                l.transform = Transform {
                    position: Vec2::new((offset.0 * k) as f32, (offset.1 * k) as f32),
                    pivot: Some(Vec2::ZERO),
                    ..Transform::default()
                };
            }
            return Ok(l);
        }
        // past the canvas: shrunk to fit it, scaled back to its size where it lies
        self.shared.adjustment = Adjustment::Downscaled;
        let (nw, nh) = fit_within(w, h, cw, ch);
        let (kx, ky) = (f64::from(nw) / f64::from(w), f64::from(nh) / f64::from(h));
        l.pixels = place(&rgba, (w, h), (0, 0), (kx, ky), self.canvas);
        l.transform = Transform {
            position: Vec2::new(((f64::from(left) + offset.0) * k) as f32, ((f64::from(top) + offset.1) * k) as f32),
            scale: Vec2::new((k / kx) as f32, (k / ky) as f32),
            pivot: Some(Vec2::ZERO),
            ..Transform::default()
        };
        Ok(l)
    }

    /// Record `r`'s shape as a path layer (its pixels left out).
    fn path_layer(&mut self, r: &Record<'_>, offset: (f64, f64)) -> DrawingLayer {
        let (w, h) = (self.psd.width, self.psd.height);
        let shape = r.shape(w, h);
        let parts = match &shape {
            Some(s) => s.subpaths.clone(),
            None => r.vector_path(w, h).map(|p| p.0).unwrap_or_default(),
        };
        let pt = |p: [f64; 2]| Vec2::new(p[0] as f32, p[1] as f32);
        let subpaths: Vec<Subpath> = parts
            .iter()
            .map(|(closed, knots)| Subpath {
                closed: *closed,
                points: knots
                    .iter()
                    .map(|[a, p, b]| {
                        let at = pt(*p);
                        let side = |c: [f64; 2]| Some(pt(c)).filter(|v| (*v - at).length() > 1e-4);
                        PathPoint { at, inward: side(*a), outward: side(*b) }
                    })
                    .collect(),
            })
            .collect();
        // a colour, or a gradient across the path's bounds (unless the stroke style says it isn't
        // filled)
        let (origin, size) = bounds_of(&subpaths);
        let paint = |p: &PsdPaintProps, alpha: f32| match p {
            PsdPaintProps::Colour([cr, cg, cb]) => Paint::Colour(Rgba::new(*cr as f32, *cg as f32, *cb as f32, alpha)),
            PsdPaintProps::Gradient(g) => {
                let (start, end) = g.line(origin, size);
                Paint::of_gradient(&Gradient {
                    kind: if g.radial { GradientKind::Radial } else { GradientKind::Linear },
                    stops: g
                        .stops
                        .iter()
                        .map(|([cr, cg, cb, ca], at)| Stop { colour: Rgba::new(*cr, *cg, *cb, *ca), at: *at })
                        .collect(),
                    start: Vec2::new(start[0], start[1]),
                    end: Vec2::new(end[0], end[1]),
                })
            }
        };
        let fill = shape.as_ref().and_then(|s| s.fill.as_ref()).map_or(Paint::None, |f| paint(f, 1.0));
        let mut vs = VectorShape { subpaths, fill, ..VectorShape::default() };
        if let Some(st) = shape.as_ref().and_then(|s| s.stroke.as_ref()) {
            // a colour at the stroke's opacity; a gradient's stops as they are
            vs.stroke = paint(&st.paint, st.opacity as f32);
            vs.stroke_width = st.width as f32;
            vs.cap = match st.cap.as_str() {
                "strokeStyleRoundCap" => crate::brush::LineCap::Round,
                "strokeStyleSquareCap" => crate::brush::LineCap::Square,
                _ => crate::brush::LineCap::Butt,
            };
            vs.join = match st.join.as_str() {
                "strokeStyleRoundJoin" => crate::brush::LineJoin::Round,
                "strokeStyleBevelJoin" => crate::brush::LineJoin::Bevel,
                _ => crate::brush::LineJoin::Miter,
            };
            vs.align = match st.align.as_str() {
                "strokeStyleAlignInside" => StrokeAlign::Inside,
                "strokeStyleAlignOutside" => StrokeAlign::Outside,
                _ => StrokeAlign::Center,
            };
        }
        let art = PathArt { shape: vs, ..PathArt::default() };
        let mut l = self.project.new_path_layer(&r.name, art);
        let k = self.scale as f32;
        l.transform = Transform {
            position: Vec2::new((offset.0 * self.scale) as f32, (offset.1 * self.scale) as f32),
            scale: Vec2::new(k, k),
            pivot: Some(Vec2::ZERO),
            ..Transform::default()
        };
        l
    }

    /// Record `r`'s type as a text layer: its text and style, where its matrix puts it.
    fn text_layer(&mut self, r: &Record<'_>, t: &PsdTextProps, offset: (f64, f64)) -> DrawingLayer {
        let text = if t.caps == 2 { t.text.to_uppercase() } else { t.text.clone() };
        let rgba = |c: [f64; 4]| Rgba::new(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32);
        let size = t.size as f32;
        let font = if t.font.is_empty() { TextArt::default().font } else { t.font.clone() };
        let mut art = TextArt {
            text,
            colour: t.fill.map_or(Rgba::TRANSPARENT, rgba),
            stroke_colour: t.stroke.map_or(Rgba::BLACK, |(c, _)| rgba(c)),
            stroke_width: 0.0,
            align: match t.justification {
                1 => TextAlign::Right,
                2 => TextAlign::Center,
                _ => TextAlign::Left,
            },
            font,
            size,
            letter_spacing: if size > 0.0 { (t.tracking / 1000.0) as f32 } else { 0.0 },
            ..TextArt::default()
        };
        // the stroke of its stroke effect: its colour, and its width as a share of the size
        if let Some((colour, width)) = self.stroke_effect(r) {
            art.stroke_colour = colour;
            art.stroke_width = if size > 0.0 { width / size } else { 0.0 };
        }
        let font_line = crate::text::fonts::resolve(&art.font).map(|f| (f.line_height(), f.ascent));
        if let (Some(leading), Some((line, _))) = (t.leading, font_line) {
            let natural = f64::from(line) * t.size;
            if natural > 0.0 {
                art.line_spacing = (leading / natural) as f32;
            }
        }
        if let Some(width) = t.box_width {
            art.wrap = true;
            art.width = (t.bounds[2] - t.bounds[0] + 8.0).max(width.min(0.0)) as f32;
        }
        let mut l = self.project.new_text_layer(&r.name, art);
        // from the box's top left to where the matrix's origin lies
        let laid_width = l.text.as_ref().map_or(0.0, |a| a.laid.width);
        let ascent = font_line.map_or(0.8, |(_, a)| a) * size;
        let (ox, oy) = if t.box_width.is_some() {
            (t.bounds[0] as f32, t.bounds[1] as f32)
        } else {
            let factor = l.text.as_ref().map_or(0.0, |a| a.align.factor());
            (-laid_width * factor, -ascent)
        };
        let [a, b, c, d, e, f] = t.transform;
        let m = Affine { a: a as f32, b: b as f32, c: c as f32, d: d as f32, e: e as f32, f: f as f32 };
        let origin = m.apply(Vec2::new(ox, oy));
        let k = self.scale as f32;
        l.transform = decompose(
            Affine { e: 0.0, f: 0.0, ..m },
            Vec2::new((f64::from(origin.x) + offset.0) as f32 * k, (f64::from(origin.y) + offset.1) as f32 * k),
            k,
        );
        l
    }

    /// Record `r`'s stroke effect (`FrFX`) if it is on: its colour and width.
    fn stroke_effect(&self, r: &Record<'_>) -> Option<(Rgba, f32)> {
        let fx = effects(r)?;
        let s = fx.object("FrFX").filter(|s| s.bool("enab").unwrap_or(false))?;
        let colour = colour_of(s.object("Clr ")?)?;
        let width = s.number("Sz  ").unwrap_or(1.0) as f32;
        Some((colour, width))
    }

    /// Record `r`'s drop shadow (`DrSh`) as the effect, if it is on.
    fn drop_shadow(&mut self, r: &Record<'_>) -> Option<Effect> {
        let fx = effects(r)?;
        let s = fx.object("DrSh")?;
        if !s.bool("enab").unwrap_or(false) || !s.bool("present").unwrap_or(true) {
            return None;
        }
        let blur = self.pixels(s.get("blur")).unwrap_or(0.0).clamp(0.0, 1000.0);
        let colour = s.object("Clr ").and_then(colour_of).unwrap_or(Rgba::BLACK);
        let opacity = s.number("Opct").map_or(0.75, |v| (v / 100.0).clamp(0.0, 1.0));
        let angle = if s.bool("uglg").unwrap_or(true) { self.light } else { s.number("lagl").unwrap_or(self.light) };
        let a = angle.to_radians();
        let distance = self.pixels(s.get("Dstn")).unwrap_or(0.0) * self.scale;
        let offset = Vec2::new(
            ((std::f64::consts::PI - a).cos() * distance) as f32,
            ((std::f64::consts::PI - a).sin() * distance) as f32,
        );
        let mut e = Effect::new(self.project.new_id(), DROP_SHADOW);
        if let EffectKind::DropShadow { global, .. } = e.kind {
            e.kind = EffectKind::DropShadow { radius: blur as f32, colour, opacity: opacity as f32, offset, global };
        }
        Some(e)
    }

    /// A length in pixels: as given, or from points at the file's resolution.
    fn pixels(&self, v: Option<&Value>) -> Option<f64> {
        match v? {
            Value::Unit(POINTS, n) => Some(n / 72.0 * self.ppi),
            other => other.number(),
        }
    }

    /// A smart object as a symbol layer of `clip`, its clip's corners where the file puts them.
    fn symbol_layer(
        &mut self,
        r: &Record<'_>,
        clip: Id,
        p: &super::placed::PsdPlacedProps,
        offset: (f64, f64),
    ) -> DrawingLayer {
        let (sw, sh) = self.project.symbol(clip).map_or((1, 1), |s| (s.width.max(1), s.height.max(1)));
        let c = p.corners;
        let k = self.scale;
        let pt = |i: usize| -> (f64, f64) {
            let x = c.get(i * 2).copied().unwrap_or(0.0);
            let y = c.get(i * 2 + 1).copied().unwrap_or(0.0);
            ((x + offset.0) * k, (y + offset.1) * k)
        };
        let (tl, tr, br, bl) = (pt(0), pt(1), pt(2), pt(3));
        let rotation = (tr.1 - tl.1).atan2(tr.0 - tl.0);
        let sx = ((tr.0 - tl.0).hypot(tr.1 - tl.1)) / f64::from(sw);
        let sy = ((bl.0 - tl.0).hypot(bl.1 - tl.1)) / f64::from(sh);
        let centre = ((tl.0 + tr.0 + br.0 + bl.0) / 4.0, (tl.1 + tr.1 + br.1 + bl.1) / 4.0);
        let pivot = Vec2::new(sw as f32 / 2.0, sh as f32 / 2.0);
        let mut l = self.project.new_symbol_layer(&r.name, clip, pivot);
        l.transform = Transform {
            position: Vec2::new(centre.0 as f32, centre.1 as f32),
            rotation: rotation as f32,
            scale: Vec2::new(sx as f32, sy as f32),
            pivot: Some(pivot),
            ..Transform::default()
        };
        if let Some(radius) = self.blur_filter(r) {
            let mut e = Effect::new(self.project.new_id(), GAUSSIAN_BLUR);
            if let EffectKind::GaussianBlur { clip_to_bounds, .. } = e.kind {
                e.kind = EffectKind::GaussianBlur { radius: radius as f32, clip_to_bounds };
            }
            l.effects.push(e);
        }
        l
    }

    /// A smart object's Gaussian Blur smart filter, if on: its radius (three times the filter's).
    fn blur_filter(&self, r: &Record<'_>) -> Option<f64> {
        let data = r.block(b"SoLd")?;
        let d = super::descriptor::descriptor(&mut super::Cursor::new(data.get(12..)?), 0).ok()?;
        let fx = d.object("filterFX")?;
        if !fx.bool("enab").unwrap_or(true) {
            return None;
        }
        let list = fx.list("filterFXList")?;
        list.iter().filter_map(Value::object).find_map(|f| {
            let on = f.bool("enab").unwrap_or(true);
            let filter = f.object("Fltr")?;
            let blur = match f.get("filterID") {
                Some(Value::Long(v)) => *v == i32::from_be_bytes(*b"GsBn"),
                Some(Value::Enum(_, v)) | Some(Value::Text(v)) => v == "GsBn",
                _ => filter.class == "GsnB",
            } || filter.class == "GsnB";
            (on && blur).then(|| self.pixels(filter.get("Rds "))).flatten().map(|r| r * 3.0)
        })
    }

    /// A video timeline's tracks (a layer's `tmln`) as keys on `l`.
    fn keys(&mut self, l: &mut DrawingLayer, tmln: &Descriptor) {
        let Some(tracks) = tmln.list("trackList") else { return };
        let fps = f64::from(self.fps);
        let k = self.scale;
        // the keys move the layer from where it lies
        let pivot = l.transform.pivot_point();
        l.transform.pivot = Some(pivot);
        let base = l.transform;
        for t in tracks.iter().filter_map(Value::object) {
            if !t.bool("enab").unwrap_or(true) {
                continue;
            }
            let id = match t.get("trackID") {
                Some(Value::Enum(_, v)) => v.as_str(),
                _ => continue,
            };
            for key in t.list("keyList").unwrap_or_default().iter().filter_map(Value::object) {
                let frame = key.object("time").and_then(seconds).map_or(0, |s| (s * fps).round().max(0.0) as i64);
                let easing = match key.get("animInterpStyle") {
                    Some(Value::Enum(_, v)) if v == "hold" => Easing::new(EaseKind::Hold),
                    _ => Easing::new(EaseKind::Linear),
                };
                let Some(v) = key.object("animKey") else { continue };
                let point = |kf: &mut crate::keyframes::Keyframes, x: f64, y: f64| {
                    let at = base.position + Vec2::new((x * k) as f32, (y * k) as f32);
                    if let Some(c) = kf.channel_mut(POSITION, POINT) {
                        c.set(frame, KeyValue::Point { at, inward: Vec2::ZERO, outward: Vec2::ZERO }, &easing);
                    }
                };
                match id {
                    "sheetTransformTrack" => {
                        if let Some(p) = v.object("translation") {
                            point(&mut l.keyframes, p.number("Hrzn").unwrap_or(0.0), p.number("Vrtc").unwrap_or(0.0));
                        }
                        if let Some(s) = v.object("Scl ") {
                            for (ch, key, b) in [(SCALE_X, "Hrzn", base.scale.x), (SCALE_Y, "Vrtc", base.scale.y)] {
                                if let (Some(n), Some(c)) = (s.number(key), l.keyframes.channel_mut(ch, FLOAT)) {
                                    c.set(frame, KeyValue::Float(b * (n * 0.01) as f32), &easing);
                                }
                            }
                        }
                        if let (Some(a), Some(c)) = (v.number("rotation"), l.keyframes.channel_mut(ROTATION, FLOAT)) {
                            c.set(frame, KeyValue::Float(base.rotation + a.to_radians() as f32), &easing);
                        }
                    }
                    "sheetPositionTrack" => {
                        point(&mut l.keyframes, v.number("Hrzn").unwrap_or(0.0), v.number("Vrtc").unwrap_or(0.0));
                    }
                    "opacityTrack" => {
                        if let (Some(o), Some(c)) = (v.number("Opct"), l.keyframes.channel_mut(OPACITY, FLOAT)) {
                            c.set(frame, KeyValue::Float((o / 100.0).clamp(0.0, 1.0) as f32), &easing);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Every file the PSD keeps for its smart objects made a clip (PSDs inside it read as PSDs,
    /// other pictures as pictures), filed in the folder named after the top PSD.
    fn import_linked(&mut self) -> Result<(), PsdError> {
        for f in self.psd.linked_files() {
            let Some(data) = f.data else { continue };
            if self.linked.contains_key(&f.id) {
                continue;
            }
            let name = stem(&f.name);
            let id = if data.starts_with(b"8BPS") || matches!(&f.kind, b"8BPS" | b"8BPB") {
                if self.shared.depth >= MOST_NESTING {
                    continue;
                }
                let inner = Psd::read(data)?;
                check(&inner)?;
                let (w, h) = fit_within(inner.width, inner.height, LIMIT, LIMIT);
                let id = self.project.new_clip(&name, (w, h), fps_of(&inner));
                let mut clip = match self.project.symbol(id) {
                    Some(s) => (*s.clip).clone(),
                    None => continue,
                };
                clip.layers.clear();
                self.shared.depth += 1;
                let result = import(self.project, &mut clip, (w, h), &inner, &name, None, self.shared);
                self.shared.depth -= 1;
                result?;
                if let Some(s) = self.project.symbol_mut(id) {
                    s.clip = clip.into();
                }
                id
            } else {
                let Some((w, h, rgba)) = (self.shared.pictures)(data) else { continue };
                let (tw, th) = fit_within(w, h, LIMIT, LIMIT);
                let rgba = if (tw, th) == (w, h) {
                    rgba
                } else {
                    let r = place(
                        &rgba,
                        (w, h),
                        (0, 0),
                        (f64::from(tw) / f64::from(w), f64::from(th) / f64::from(h)),
                        (tw, th),
                    );
                    unpremultiplied(&r.read_rect(crate::geom::IRect::from_size(tw, th)))
                };
                self.project.picture_clip(&name, (tw, th), self.fps, &[(rgba, 1)])
            };
            self.file(id);
            self.linked.insert(f.id.clone(), id);
        }
        Ok(())
    }

    /// Clip `id` filed in the folder named after the top PSD (made at the Library's top the first
    /// time).
    fn file(&mut self, id: Id) {
        let folder = match self.shared.folder.filter(|f| self.project.folder(*f).is_some()) {
            Some(f) => f,
            None => {
                let f = self.project.new_folder(&self.shared.psd_name, None, self.shared.now_ms);
                self.shared.folder = Some(f);
                f
            }
        };
        self.project.move_to_folder(&[crate::folders::FolderItem::Clip(id)], Some(folder), self.shared.now_ms);
    }
}

/// Premultiplied RGBA made straight.
fn unpremultiplied(px: &[u8]) -> Vec<u8> {
    px.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, a]| {
            let a16 = u16::from(a);
            let c = |v: u8| (u16::from(v) * 255 + a16 / 2).checked_div(a16).map_or(0, |q| q.min(255) as u8);
            [c(r), c(g), c(b), a]
        })
        .collect()
}

/// Drawings laid in order without overlapping: sorted by start, the first from frame 1 at least,
/// each later one moved past the one before (its length kept).
fn finish_row(drawings: &mut [Drawing]) {
    drawings.sort_by_key(|d| d.start);
    let mut next = 1u32;
    for d in drawings.iter_mut() {
        d.start = d.start.max(next);
        next = d.end().saturating_add(1);
    }
}

/// `entries` with only the layers `on` keeps, and the folders holding any of them or kept
/// themselves.
fn filter(entries: &[Entry], on: &dyn Fn(usize) -> bool) -> Vec<Entry> {
    entries
        .iter()
        .filter_map(|e| match e {
            Entry::Layer(i) => on(*i).then_some(e.clone()),
            Entry::Folder(i, held) => {
                let kept = filter(held, on);
                (on(*i) || !kept.is_empty()).then_some(Entry::Folder(*i, kept))
            }
        })
        .collect()
}

/// A record's layer effects descriptor (`lfx2`).
fn effects(r: &Record<'_>) -> Option<Descriptor> {
    let data = r.block(b"lfx2")?;
    versioned(data.get(4..)?).ok()
}

/// A descriptor's colour (`Rd  `, `Grn `, `Bl  ` 0..255) as opaque.
fn colour_of(c: &Descriptor) -> Option<Rgba> {
    let part = |k: &str| c.number(k).map(|v| (v / 255.0).clamp(0.0, 1.0) as f32);
    Some(Rgba::new(part("Rd  ")?, part("Grn ")?, part("Bl  ")?, 1.0))
}

/// The bounds of a path's parts as drawn (their curves flattened): the corner and the size, nothing
/// for no points.
fn bounds_of(subpaths: &[Subpath]) -> ([f32; 2], [f32; 2]) {
    let mut points = subpaths.iter().flat_map(|s| s.flatten(crate::vector::path::FLATNESS)).filter(|p| p.is_finite());
    let Some(first) = points.next() else { return ([0.0; 2], [0.0; 2]) };
    let (lo, hi) = points.fold((first, first), |(lo, hi), p| {
        (Vec2::new(lo.x.min(p.x), lo.y.min(p.y)), Vec2::new(hi.x.max(p.x), hi.y.max(p.y)))
    });
    ([lo.x, lo.y], [hi.x - lo.x, hi.y - lo.y])
}

/// A transform from a matrix's turn, scale (and flip) `m` and where its origin lands, then scaled
/// by `k` about the canvas's corner (`position` already scaled).
fn decompose(m: Affine, position: Vec2, k: f32) -> Transform {
    let sx = m.a.hypot(m.b);
    let rotation = m.b.atan2(m.a);
    let det = m.a * m.d - m.b * m.c;
    let sy = if sx > 0.0 { det / sx } else { m.d };
    let finite = |v: f32, or: f32| if v.is_finite() { v } else { or };
    Transform {
        position,
        rotation: finite(rotation, 0.0),
        scale: Vec2::new(finite(sx * k, k), finite(sy * k, k)),
        pivot: Some(Vec2::ZERO),
        ..Transform::default()
    }
}

#[cfg(test)]
#[path = "build_tests.rs"]
mod tests;
