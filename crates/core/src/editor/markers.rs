//! Frame markers in the editor: the play cursor's menu (Start Loop or Reset Start, Set Marker or
//! Delete Marker, End Loop or Reset End), a marker's info (From, To, colour, loop, comment,
//! delete), the markers the ruler shows, and the symbol Time card's Select From Markers: the
//! symbol's clip's markers as a picker, a pick keying the symbol's Time to play the marker from
//! the current frame.

use crate::editor::Step;
use tooncraft_engine::colour::Rgba;
use tooncraft_engine::markers::{self, FrameMarker};

use super::Editor;

/// The ruler's height with markers (a strip of them over the numbers) and without.
pub const RULER_WITH_MARKERS: f32 = 50.0;
pub const RULER: f32 = 30.0;
/// The marker strip's height; a one-frame marker's pin's side; the play cursor's menu's size and
/// its side buttons' width; the info popover's size.
pub const STRIP: f32 = 20.0;
pub const PIN: f32 = 16.0;
pub const CURSOR_MENU_WIDTH: f32 = 312.0;
pub const CURSOR_MENU_HEIGHT: f32 = 44.0;
pub const CURSOR_MENU_SIDE: f32 = 104.0;
pub const INFO_WIDTH: f32 = 300.0;
pub const INFO_HEIGHT: f32 = 250.0;
/// The Time card's Select From Markers row's height and the picker's cells' size.
pub const PICKER_ROW: f32 = 50.0;
pub const PICKER_CELL_WIDTH: f32 = 80.0;
pub const PICKER_CELL_HEIGHT: f32 = 100.0;

/// A marker as the ruler and its info show it: its place in the scene's list, its first and last
/// frames (from 1), comment, colour (0xRRGGBB: its own, else the theme's second accent), whether
/// it loops and whether it is one frame (a pin) or more (a bracket).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MarkerInfo {
    pub index: u32,
    pub start: u32,
    pub end: u32,
    pub comment: String,
    pub colour: u32,
    pub own_colour: bool,
    pub looped: bool,
}

/// The play cursor's menu: its three buttons' words (the loop's start and end, the marker), and
/// the marker on the current frame if any.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct CursorMenu {
    pub start: String,
    pub marker: String,
    pub end: String,
    pub covering: Option<u32>,
}

/// The play cursor menu's buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CursorAction {
    Start,
    Marker,
    End,
}

/// A marker's info's changes.
#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum MarkerEdit {
    /// From: the marker moved there, its length kept.
    From {
        frame: u32,
    },
    /// To: its last frame (not before its first).
    To {
        frame: u32,
    },
    /// Its colour (none: the accent's).
    Colour {
        colour: Option<u32>,
    },
    Looped {
        on: bool,
    },
    Comment {
        text: String,
    },
    Delete,
}

/// How near (in points) the ruler's drag snaps to a drawing's or a group's first or last frame,
/// while the timeline is magnetic: this over the frame width, whole frames.
pub const SCRUB_SNAP: f32 = 8.0;

impl Editor {
    /// The ruler dragged to frame `frame` (under the pointer), frames `frame_width` wide: playback
    /// stopped (as its button stops it), then the playhead goes there. While the timeline is
    /// magnetic, within [`SCRUB_SNAP`] over the frame width (whole frames, so only on frames 8
    /// points wide or narrower) of a row's drawing's first or last frame, or a group of rows'
    /// span's, it goes there instead: the first such in the rows' order, drawings in theirs.
    pub fn ruler_scrub(&mut self, frame: u32, frame_width: f32) {
        let reach = if frame_width.is_finite() && frame_width > 0.0 { (SCRUB_SNAP / frame_width).trunc() } else { 0.0 };
        let mut to = frame;
        if self.magnetic
            && reach >= 1.0
            && let Some(clip) = self.clip()
        {
            let reach = reach.min(f32::from(u16::MAX)) as u32;
            let ends = clip.layers.iter().flat_map(|r| {
                let drawings = (r.holds_drawings() && !r.sound).then_some(&r.drawings).into_iter().flatten();
                let span = r.group.iter().flat_map(|g| g.start.into_iter().chain(g.end));
                drawings.flat_map(|d| [d.start, d.end()]).chain(span)
            });
            if let Some(t) = ends.into_iter().find(|t| t.abs_diff(frame) <= reach) {
                to = t.max(1);
            }
        }
        if self.playing() {
            self.play_pause(0.0);
        }
        self.go_to_frame(to);
    }
    /// A marker's colour when it has none of its own: the theme's accent at full strength.
    fn marker_accent(&self) -> u32 {
        crate::chrome::theme_of(self.light).accent1
    }

    fn markers_of_scene(&self) -> &[FrameMarker] {
        self.clip().map_or(&[], |c| c.markers.as_slice())
    }

    /// The scene's markers, sorted by their first frame, as the ruler shows them.
    pub fn markers(&self) -> Vec<MarkerInfo> {
        let accent = self.marker_accent();
        let list = self.markers_of_scene();
        markers::by_start(list)
            .into_iter()
            .filter_map(|i| {
                let m = list.get(i)?;
                Some(MarkerInfo {
                    index: i as u32,
                    start: m.start,
                    end: m.end,
                    comment: m.comment.clone(),
                    colour: m.colour.map_or(accent, |c| c.rgb_hex()),
                    own_colour: m.colour.is_some(),
                    looped: m.looped,
                })
            })
            .collect()
    }

    /// The ruler's strip of the scene's markers (see [`crate::chrome::markers::marker_strip`]).
    pub fn marker_strip(
        &self,
        frame_width: f32,
        scroll: f32,
        width: f32,
        text_widths: Vec<f32>,
    ) -> Vec<crate::chrome::markers::MarkerView> {
        crate::chrome::markers::marker_strip(self.markers(), text_widths, frame_width, scroll, width)
    }

    /// The play cursor's menu at the current frame.
    pub fn cursor_menu(&self) -> CursorMenu {
        let f = self.frame;
        let covering = self.markers_of_scene().iter().position(|m| m.covers(f)).map(|i| i as u32);
        let lp = &self.looping;
        CursorMenu {
            start: if lp.enabled && lp.start == Some(f) { "Reset Start" } else { "Start Loop" }.to_owned(),
            marker: if covering.is_some() { "Delete Marker" } else { "Set Marker" }.to_owned(),
            end: if lp.enabled && lp.end == Some(f) { "Reset End" } else { "End Loop" }.to_owned(),
            covering,
        }
    }

    /// One of the play cursor menu's buttons: the loop starting (or ending) at the current frame,
    /// turned on, or that bound let go; a new one-frame marker on the current frame (its index:
    /// its info opens), or the marker there deleted (one undo step). The index of a marker made.
    pub fn cursor_action(&mut self, action: CursorAction) -> Option<u32> {
        let f = self.frame;
        match action {
            CursorAction::Start | CursorAction::End => {
                let start = action == CursorAction::Start;
                let lp = &mut self.looping;
                let bound = if start { &mut lp.start } else { &mut lp.end };
                if lp.enabled && *bound == Some(f) {
                    *bound = None;
                } else {
                    *bound = Some(f);
                    lp.enabled = true;
                    // a bound past the other lets the other go
                    if let (Some(s), Some(e)) = (lp.start, lp.end)
                        && s > e
                    {
                        if start {
                            lp.end = None;
                        } else {
                            lp.start = None;
                        }
                    }
                }
                self.changed();
                None
            }
            CursorAction::Marker => match self.cursor_menu().covering {
                Some(i) => {
                    self.edit_marker(i, MarkerEdit::Delete);
                    None
                }
                None => {
                    let n = self.markers_of_scene().len();
                    let added = self.step(Step::Markers, |e| match e.clip_mut() {
                        Some(c) => {
                            c.markers.push(FrameMarker::at(f));
                            true
                        }
                        None => false,
                    });
                    added.then_some(n as u32)
                }
            },
        }
    }

    /// A change from marker `index`'s info: one undo step; refused (nothing changed) where it would
    /// share a frame with another marker or start before frame 1.
    pub fn edit_marker(&mut self, index: u32, edit: MarkerEdit) -> bool {
        let i = index as usize;
        let Some(m) = self.markers_of_scene().get(i).cloned() else { return false };
        let new = match &edit {
            MarkerEdit::Delete => None,
            MarkerEdit::From { frame } => {
                let start = (*frame).max(1);
                Some(FrameMarker { start, end: start + (m.end - m.start), ..m.clone() })
            }
            MarkerEdit::To { frame } => Some(FrameMarker { end: (*frame).max(m.start), ..m.clone() }),
            MarkerEdit::Colour { colour } => Some(FrameMarker { colour: colour.map(Rgba::from_rgb_hex), ..m.clone() }),
            MarkerEdit::Looped { on } => Some(FrameMarker { looped: *on, ..m.clone() }),
            MarkerEdit::Comment { text } => Some(FrameMarker { comment: text.clone(), ..m.clone() }),
        };
        if let Some(n) = &new
            && (*n == m || !markers::fits(self.markers_of_scene(), i, n))
        {
            return false;
        }
        let apply = |e: &mut Editor| {
            let Some(c) = e.clip_mut() else { return false };
            match new {
                Some(n) => match c.markers.get_mut(i) {
                    Some(slot) => *slot = n,
                    None => return false,
                },
                None if i < c.markers.len() => {
                    c.markers.remove(i);
                }
                None => return false,
            }
            true
        };
        match edit {
            // the colour picker's changes to one marker make one undo step
            MarkerEdit::Colour { .. } => self.step_merging(Step::Markers, ("marker colour", u64::from(index)), apply),
            _ => self.step(Step::Markers, apply),
        }
    }

    /// Opens marker `index`'s colour well: the colour picker shows and changes its colour (the
    /// accent's while it has none) until it closes. False when there is no such marker.
    pub fn edit_marker_colour(&mut self, index: u32) -> bool {
        if self.markers_of_scene().get(index as usize).is_none() {
            return false;
        }
        let brush_hue = self.colour_target.map_or(self.hue, |(_, h)| h);
        self.colour_target = Some((super::effects::Well::Marker { index }, brush_hue));
        if let Some(c) = self.marker_colour(index) {
            let (h, s, _) = c.to_hsv();
            if s > 0.0 {
                self.hue = h;
            }
        }
        self.changed();
        true
    }

    /// Marker `index`'s colour as its well shows it (the accent's while it has none).
    pub(super) fn marker_colour(&self, index: u32) -> Option<Rgba> {
        let m = self.markers_of_scene().get(index as usize)?;
        Some(m.colour.map_or_else(|| Rgba::from_rgb_hex(self.marker_accent()), |c| c.with_alpha(1.0)))
    }

    /// The selected symbol layer's clip's markers, sorted by their first frame, for Select From
    /// Markers (none for another layer).
    pub fn marker_picker(&self) -> Vec<MarkerInfo> {
        let accent = self.marker_accent();
        let Some((_, u)) = self.symbol_layer(self.selected_drawing_layer()) else { return Vec::new() };
        let Some(s) = self.project.symbol(u.clip) else { return Vec::new() };
        let list = &s.clip.markers;
        markers::by_start(list)
            .into_iter()
            .filter_map(|i| {
                let m = list.get(i)?;
                Some(MarkerInfo {
                    index: i as u32,
                    start: m.start,
                    end: m.end,
                    comment: m.comment.clone(),
                    colour: m.colour.map_or(accent, |c| c.rgb_hex()),
                    own_colour: m.colour.is_some(),
                    looped: m.looped,
                })
            })
            .collect()
    }

    /// The picker's markers whose comment holds `search` (any case; all when it is empty).
    pub fn marker_picker_matching(&self, search: &str) -> Vec<MarkerInfo> {
        let needle = search.trim().to_lowercase();
        let mut list = self.marker_picker();
        if !needle.is_empty() {
            list.retain(|m| m.comment.to_lowercase().contains(&needle));
        }
        list
    }

    /// The picker's cell picture of marker `index` of the selected symbol layer's clip: the clip at
    /// the marker's first frame, cut to fill `width` × `height` pixels.
    pub fn marker_thumbnail(&self, index: u32, width: u32, height: u32) -> Option<crate::Thumbnail> {
        let (clip, start) = self.marker_source(index)?;
        marker_picture(&self.project, clip, start, width, height)
    }

    /// What marker `index`'s picker picture shows: the selected symbol layer's clip and the
    /// marker's first frame.
    pub(crate) fn marker_source(&self, index: u32) -> Option<(tooncraft_engine::project::Id, u32)> {
        let (_, u) = self.symbol_layer(self.selected_drawing_layer())?;
        let m = self.project.symbol(u.clip)?.clip.markers.get(index as usize)?;
        Some((u.clip, m.start))
    }

    /// Changes whenever the picker's cell pictures would: with what the selected symbol layer's
    /// clip shows, its size and its markers' first frames; not with the frame shown, playback, a
    /// pick, or edits outside the clip. The interfaces make the pictures again only when it does
    /// (each one draws the clip).
    pub fn marker_picker_version(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let Some((_, u)) = self.symbol_layer(self.selected_drawing_layer()) else { return 0 };
        let Some(s) = self.project.symbol(u.clip) else { return 0 };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (s.width, s.height).hash(&mut h);
        for m in &s.clip.markers {
            m.start.hash(&mut h);
        }
        tooncraft_engine::thumbnail::clip_version(&self.project, &s.clip).hash(&mut h);
        h.finish()
    }

    /// Select From Markers' pick of marker `index` of the selected symbol layer's clip: the
    /// symbol's Time keyed to play it from the current frame (keys whatever keyframe mode says).
    /// One undo step.
    pub fn pick_marker(&mut self, index: u32) -> bool {
        let i = self.selected_drawing_layer();
        let Some((_, u)) = self.symbol_layer(i) else { return false };
        let Some(m) = self.project.symbol(u.clip).and_then(|s| s.clip.markers.get(index as usize).cloned()) else {
            return false;
        };
        let Some(at) = self.local_frame() else { return false };
        self.step(Step::Symbol, |e| {
            let Some(l) = e.current_drawing_mut().and_then(|d| d.layers.get_mut(i)) else { return false };
            let before = l.keyframes.clone();
            markers::pick(&mut l.keyframes, at, &m);
            l.keyframes != before
        })
    }
}

/// Select From Markers' cell picture: frame `start` of symbol clip `clip` of `project`, drawn at
/// the cell's own size (not the file thumbnail's, then scaled down) and cut to fill `width` ×
/// `height` pixels.
pub(crate) fn marker_picture(
    project: &tooncraft_engine::project::Project,
    clip: tooncraft_engine::project::Id,
    start: u32,
    width: u32,
    height: u32,
) -> Option<crate::Thumbnail> {
    let (w, h) = (width.clamp(1, 2048), height.clamp(1, 2048));
    let (sw, sh, rgba) = tooncraft_engine::projfile::symbol_thumbnail_covering(project, clip, start, w, h)?;
    Some(crate::Thumbnail { width: w, height: h, pixels: crate::library::cover(sw, sh, &rgba, w, h) })
}

#[cfg(test)]
mod tests;
