//! Keyframe mode's blocks of property rows: one under each timeline row that shows its properties,
//! as Settings' Show Keyframes for says (The Selected Layer: the selected row and the rows selected
//! beside it; All Layers: every row shown, groups of rows and the paper's row too, each block under
//! its own row). A block shows the properties of one layer, its home: on the selected row of
//! drawings, the selected layer of the current drawing; on another row of drawings (or the selected
//! one on an empty frame), the bottom layer at the top of the stack of its first drawing that has
//! layers, its keys on that drawing's frames; the camera, a transform layer, a group of rows and the
//! paper show themselves, their keys on the scene's frames. A video row shows none.

use tooncraft_engine::effects::Effect;
use tooncraft_engine::keyframes::Keyframes;
use tooncraft_engine::project::{AnimationLayer, Drawing, DrawingLayer, Id};

use super::super::Editor;
use super::RigHost;

/// Whose properties a block shows: the timeline row it shows under (its place among the scene's
/// rows; the paper's, one past the last) and what of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyHome {
    pub row: usize,
    pub of: HomeOf,
}

/// What of its row a block shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HomeOf {
    /// Layer `layer` (counted from the top) of drawing `drawing` (its place on the row).
    Layer { drawing: usize, layer: usize },
    /// The row itself, keyed over the scene's frames: the camera, a transform layer, a group of
    /// rows.
    Row,
    /// The paper.
    Paper,
}

impl Editor {
    /// Settings › General › Keyframes › Show Keyframes for: All Layers (`true`) or The Selected
    /// Layer.
    pub fn set_keyframes_for_all(&mut self, all: bool) {
        if self.keys_for_all != all {
            self.keys_for_all = all;
            self.changed();
        }
    }

    /// Whether keyframe mode shows every row's properties (Show Keyframes for: All Layers).
    pub fn keyframes_for_all(&self) -> bool {
        self.keys_for_all
    }

    /// The homes of the blocks keyframe mode shows, top to bottom: the rows shown (not those in a
    /// folded group) that show their properties, then the paper's.
    pub(crate) fn key_homes(&self) -> Vec<KeyHome> {
        let Some(clip) = self.clip() else { return Vec::new() };
        let mut out = Vec::new();
        for i in tooncraft_engine::groups::shown(&clip.layers) {
            let Some(r) = clip.layers.get(i) else { continue };
            let shows = self.keys_for_all || i == self.layer || self.secondary_rows.contains(&r.id);
            if shows && let Some(h) = self.home_of(i) {
                out.push(h);
            }
        }
        let paper = clip.layers.len();
        if self.keys_for_all || self.layer == paper {
            out.push(KeyHome { row: paper, of: HomeOf::Paper });
        }
        out
    }

    /// The home of the block under timeline row `row` (the paper's: one past the last), if it shows
    /// anything.
    pub(crate) fn home_of(&self, row: usize) -> Option<KeyHome> {
        let clip = self.clip()?;
        let Some(r) = clip.layers.get(row) else {
            return (row == clip.layers.len()).then_some(KeyHome { row, of: HomeOf::Paper });
        };
        if r.is_camera() || r.is_transform_layer() || r.is_group() {
            return Some(KeyHome { row, of: HomeOf::Row });
        }
        if r.is_video() {
            return None;
        }
        if row == self.layer
            && let Some(drawing) = self.current_drawing_index()
        {
            return Some(KeyHome { row, of: HomeOf::Layer { drawing, layer: self.selected_drawing_layer() } });
        }
        // the bottom layer at the top of the stack (ours list the top one first) of the first
        // drawing that has layers
        r.drawings.iter().enumerate().find_map(|(drawing, d)| {
            let layer = d.layers.iter().rposition(|l| l.depth == 0)?;
            Some(KeyHome { row, of: HomeOf::Layer { drawing, layer } })
        })
    }

    /// The row a home is on (none for the paper).
    pub(crate) fn home_row(&self, h: KeyHome) -> Option<&AnimationLayer> {
        self.clip()?.layers.get(h.row)
    }

    /// The drawing a home's layer is in.
    pub(crate) fn home_drawing(&self, h: KeyHome) -> Option<&Drawing> {
        match h.of {
            HomeOf::Layer { drawing, .. } => self.home_row(h)?.drawings.get(drawing),
            HomeOf::Row | HomeOf::Paper => None,
        }
    }

    /// A home's drawing layer and its drawing's first frame.
    pub(crate) fn home_layer(&self, h: KeyHome) -> Option<(&DrawingLayer, u32)> {
        let HomeOf::Layer { layer, .. } = h.of else { return None };
        let d = self.home_drawing(h)?;
        Some((d.layers.get(layer)?, d.start))
    }

    pub(crate) fn home_layer_mut(&mut self, h: KeyHome) -> Option<&mut DrawingLayer> {
        let HomeOf::Layer { drawing, layer } = h.of else { return None };
        self.clip_mut()?.layers.get_mut(h.row)?.drawings.get_mut(drawing)?.layers.get_mut(layer)
    }

    /// A home's own keys (its layer's, its row's or the paper's) and the scene frame their 0 is.
    pub(crate) fn home_keys(&self, h: KeyHome) -> Option<(&Keyframes, u32)> {
        match h.of {
            HomeOf::Layer { .. } => self.home_layer(h).map(|(l, start)| (&l.keyframes, start)),
            HomeOf::Row => Some((&self.home_row(h)?.keyframes, 1)),
            HomeOf::Paper => Some((&self.clip()?.paper.keyframes, 1)),
        }
    }

    /// A home's effects: its row's (`row`; the paper's for the paper), else its layer's (none for a
    /// row that shows itself).
    pub(crate) fn home_effects(&self, h: KeyHome, row: bool) -> Option<&Vec<Effect>> {
        match (row, h.of) {
            (true, HomeOf::Paper) => Some(&self.clip()?.paper.effects),
            (true, _) => Some(&self.home_row(h)?.effects),
            (false, _) => self.home_layer(h).map(|(l, _)| &l.effects),
        }
    }

    pub(crate) fn home_effects_mut(&mut self, h: KeyHome, row: bool) -> Option<&mut Vec<Effect>> {
        match (row, h.of) {
            (true, HomeOf::Paper) => Some(&mut self.clip_mut()?.paper.effects),
            (true, _) => Some(&mut self.clip_mut()?.layers.get_mut(h.row)?.effects),
            (false, _) => self.home_layer_mut(h).map(|l| &mut l.effects),
        }
    }

    /// The effects a home's own list shows (with Only Show Properties of the Selected Effect): its
    /// layer's, or for a row that shows itself (and the paper) its row's.
    pub(crate) fn home_shown_effects(&self, h: KeyHome) -> Option<&Vec<Effect>> {
        self.home_effects(h, !matches!(h.of, HomeOf::Layer { .. }))
    }

    /// The scene frame a container's keys count from 0: a row's own effects', a row's and the
    /// paper's from the scene's first; a layer's and its effects' from its drawing's first.
    pub(crate) fn home_start(&self, h: KeyHome, rig: Option<RigHost>) -> Option<u32> {
        match (rig, h.of) {
            (Some(r), _) if r.row => Some(1),
            (_, HomeOf::Layer { .. }) => self.home_drawing(h).map(|d| d.start),
            _ => Some(1),
        }
    }

    /// The current frame as a container's keys count it.
    pub(crate) fn home_local(&self, h: KeyHome, rig: Option<RigHost>) -> Option<i64> {
        self.home_start(h, rig).map(|s| i64::from(self.frame) - i64::from(s))
    }

    /// The current frame as a container's keys count it, while a key can go there: a layer's and
    /// its effects' within its drawing (a row's, a row's own effects' and the paper's anywhere in
    /// the scene and past its end).
    pub(crate) fn home_local_within(&self, h: KeyHome, rig: Option<RigHost>) -> Option<i64> {
        let local = self.home_local(h, rig)?;
        let on_drawing = matches!(h.of, HomeOf::Layer { .. }) && !rig.is_some_and(|r| r.row);
        let (lo, hi) = self.key_bounds(h, rig);
        (!on_drawing || (lo..=hi).contains(&local)).then_some(local)
    }

    /// The frames a container's keys can be on, as they count them: within its drawing (a row's own
    /// effects', a row's that shows itself and the paper's: the scene).
    pub(crate) fn key_bounds(&self, h: KeyHome, rig: Option<RigHost>) -> (i64, i64) {
        let scene = i64::from(self.clip().map_or(1, |c| c.length()).max(1)) - 1;
        match (rig, h.of) {
            (Some(r), _) if r.row => (0, scene),
            (_, HomeOf::Layer { .. }) => (0, self.home_drawing(h).map_or(scene, |d| i64::from(d.length.max(1)) - 1)),
            _ => (0, scene),
        }
    }

    /// The frames (of the scene) a selected row's band covers in a block: its drawing's, or for a
    /// row that shows itself (and the paper) the scene's.
    pub(crate) fn home_span(&self, h: KeyHome) -> (u32, u32) {
        match self.home_drawing(h) {
            Some(d) => (d.start, d.length.max(1)),
            None => (1, self.clip().map_or(1, |c| c.length()).max(1)),
        }
    }

    /// The id of the timeline row a home is under (the paper's: its clip's).
    pub(crate) fn home_row_id(&self, h: KeyHome) -> Option<Id> {
        self.row_id_at(h.row)
    }

    /// Makes the row a home is under the selected one (a tap in its block does first), keeping it
    /// showing the same layer when its frame is in the same drawing. Whether the selected row
    /// changed.
    pub(crate) fn select_home_row(&mut self, h: KeyHome) -> bool {
        if h.row == self.layer {
            return false;
        }
        if self.is_paper_row(h.row) {
            self.select_paper();
        } else {
            self.select_layer(h.row);
        }
        self.layer == h.row
    }

    /// After [`Editor::select_home_row`] and a move to a frame: the drawing layer the home showed
    /// stays the one shown while the current drawing is its drawing.
    pub(crate) fn keep_home_layer(&mut self, h: KeyHome) {
        if let HomeOf::Layer { drawing, layer } = h.of
            && h.row == self.layer
            && self.current_drawing_index() == Some(drawing)
            && self.drawing_layer != layer
        {
            self.drawing_layer = layer;
            self.changed();
        }
    }
}
