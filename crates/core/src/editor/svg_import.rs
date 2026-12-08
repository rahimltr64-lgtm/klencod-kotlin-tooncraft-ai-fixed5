//! SVG files taken into the open clip (Add Layer › Image, the Library's Import from Files, Add
//! Layer › Image Sequence): the file's shapes as path layers in a folded group named after it,
//! put at the top of the selected row's drawing on the current frame (one made there when it has
//! none; a new row above the selected one when that row can't take drawings, is a sound row or is
//! locked), fitted to the canvas or what the camera frames (see [`tooncraft_engine::svg`]). The
//! group is selected after. One undo step.

use crate::editor::Step;
use tooncraft_engine::clips::insert_target;
use tooncraft_engine::project::{Drawing, DrawingLayer, Project};
use tooncraft_engine::svg;

use super::{Editor, groups};

/// What a file not taken in is told by.
pub const UNREADABLE_SVG: &str = "it couldn't be read as an SVG";

/// The endings SVG files are taken by.
pub const SVG_ENDINGS: [&str; 1] = ["svg"];

/// Whether a file named `name` holding `bytes` is an SVG: by its name's ending, else by an `<svg`
/// near its start.
pub fn is_svg(name: &str, bytes: &[u8]) -> bool {
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    if SVG_ENDINGS.contains(&ending.as_str()) {
        return true;
    }
    let head = bytes.get(..bytes.len().min(1024)).unwrap_or_default();
    let text = String::from_utf8_lossy(head);
    let t = text.trim_start_matches('\u{feff}').trim_start();
    (t.starts_with("<?xml") || t.starts_with("<svg") || t.starts_with("<!DOCTYPE svg")) && text.contains("<svg")
}

/// Puts `layers` (a group first, then what it holds: as [`svg::import`] gives them) at the top of
/// `d`.
fn put_on_top(d: &mut Drawing, layers: Vec<DrawingLayer>) {
    d.layers.splice(0..0, layers);
}

impl Editor {
    /// SVG file `bytes` (named `name`) taken into the open clip, as the module says. One undo
    /// step; why not, when it isn't (nothing changed then).
    pub(crate) fn import_svg(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let canvas = self.canvas_size();
        let frame = self.frame;
        let Some(target) = self.clip().map(|c| insert_target(c, canvas, frame)) else {
            return Err(UNREADABLE_SVG.to_owned());
        };
        // read first: a file that can't be read changes nothing
        let layers = svg::import(&mut self.project, bytes, &super::video::stem(name), target)
            .map_err(|svg::SvgError::Unreadable| UNREADABLE_SVG.to_owned())?;
        let done = self.step(Step::SvgImport, |e| {
            // the row: the selected one when it takes drawings, else a new one above it
            let usable = e
                .clip()
                .and_then(|c| c.layers.get(e.layer))
                .is_some_and(|r| r.holds_drawings() && !r.sound && !r.locked);
            if !usable {
                let Some(clip) = e.clip() else { return false };
                let row_name = Project::free_name("Layer", clip.layers.iter().map(|l| l.name.as_str()));
                // as Add Layer › Layer makes one
                let mut row = e.project.new_animation_layer(&row_name);
                let at = e.layer;
                let Some(clip) = e.clip_mut() else { return false };
                let (place, depth) = groups::place_new(&clip.layers, at);
                row.depth = depth;
                clip.layers.insert(place.min(clip.layers.len()), row);
                e.layer = place;
            }
            if e.current_drawing_index().is_none() {
                let drawing = e.project.new_drawing(e.frame, e.drawing_length.max(1));
                if !e.add_on_row(e.layer, drawing) {
                    return false;
                }
            }
            let Some(d) = e.current_drawing_mut() else { return false };
            put_on_top(d, layers);
            e.drawing_layer = 0;
            e.clear_secondary_in_step()
        });
        if done { Ok(()) } else { Err(UNREADABLE_SVG.to_owned()) }
    }

    /// An SVG file as frame `frame`'s drawing of an image sequence (on the open clip's canvas): a
    /// drawing of one frame with its first layer and the file's group on top of it. None when it
    /// can't be read.
    pub(crate) fn svg_frame(&mut self, name: &str, bytes: &[u8], frame: u32) -> Option<Drawing> {
        let canvas = self.canvas_size();
        let target = insert_target(self.clip()?, canvas, frame);
        let layers = svg::import(&mut self.project, bytes, &super::video::stem(name), target).ok()?;
        let mut d = self.project.new_drawing(frame, 1);
        put_on_top(&mut d, layers);
        Some(d)
    }
}

#[cfg(test)]
#[path = "svg_import/tests.rs"]
mod tests;
