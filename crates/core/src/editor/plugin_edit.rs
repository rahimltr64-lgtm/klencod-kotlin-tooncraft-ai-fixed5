//! What plugins do to the project (`crate::plugins`), through the editor: everything one message
//! changes is one undo step, layers and rows are found by their ids, and pixels move in whole
//! rectangles of a drawing layer's own picture.

use tooncraft_engine::geom::IRect;
use tooncraft_engine::project::{AnimationLayer, DrawingLayer, Id};
use tooncraft_engine::selection::{Selection, Shape};

use super::{Editor, Step};

impl Editor {
    /// A plugin's message makes its first change: what it does until [`Editor::end_plugin_step`]
    /// is one undo step. A stroke being drawn ends first (the caller waits for the pen).
    pub(crate) fn begin_plugin_step(&mut self) {
        if self.plugin_step.is_some() {
            return;
        }
        self.end_stroke();
        self.drop_lift();
        self.merging = None;
        self.plugin_step = Some((self.snapshot(), 0));
    }

    /// The plugin's message ended: what it changed, if anything, is one step (named for the plugin
    /// `_id` in the log).
    pub(crate) fn end_plugin_step(&mut self, id: &str) {
        let Some((before, taken)) = self.plugin_step.take() else { return };
        // pixels written in place take no step of their own: what changed decides
        if taken > 0 || before.project != self.project {
            crate::applog::trail("plugin", &format!("a plugin changed the project: {id}"));
            self.record_step(Step::Plugin, before);
            self.changed();
        }
    }

    /// A short notice over the canvas, from a plugin (`ui.notice`).
    pub(crate) fn plugin_notice(&mut self, text: String) {
        self.notice = Some(std::borrow::Cow::Owned(text));
        self.view_changed();
    }

    /// How many strokes have been kept (for the plugins' `stroke.end`).
    pub(crate) fn strokes_kept(&self) -> u64 {
        self.strokes_kept
    }

    /// How many rows and drawing layers the open clip holds (for the plugins' `layer.add`).
    pub(crate) fn layers_count(&self) -> usize {
        self.clip().map_or(0, |c| {
            c.layers.len() + c.layers.iter().flat_map(|r| &r.drawings).map(|d| d.layers.len()).sum::<usize>()
        })
    }

    /// Where drawing layer `id` is in the open clip: its row, its drawing and its place there.
    pub(crate) fn find_drawing_layer(&self, id: Id) -> Option<(usize, usize, usize)> {
        let clip = self.clip()?;
        clip.layers.iter().enumerate().find_map(|(r, row)| {
            row.drawings
                .iter()
                .enumerate()
                .find_map(|(d, drawing)| drawing.layers.iter().position(|l| l.id == id).map(|l| (r, d, l)))
        })
    }

    fn drawing_layer_by_id(&self, id: Id) -> Option<(&AnimationLayer, &DrawingLayer)> {
        let (r, d, l) = self.find_drawing_layer(id)?;
        let row = self.clip()?.layers.get(r)?;
        Some((row, row.drawings.get(d)?.layers.get(l)?))
    }

    fn drawing_layer_by_id_mut(&mut self, id: Id) -> Option<&mut DrawingLayer> {
        let (r, d, l) = self.find_drawing_layer(id)?;
        self.clip_mut()?.layers.get_mut(r)?.drawings.get_mut(d)?.layers.get_mut(l)
    }

    /// The place of row `id` in the open clip.
    pub(crate) fn row_index(&self, id: Id) -> Option<usize> {
        self.clip()?.layers.iter().position(|r| r.id == id)
    }

    /// `w` × `h` pixels of drawing layer `id`'s picture from `x`, `y` (its own pixels: the canvas's
    /// for a layer that hasn't been moved), premultiplied RGBA rows from the top, clear past what it
    /// holds. Only a pixel layer's.
    pub(crate) fn plugin_read_pixels(&self, id: Id, x: i32, y: i32, w: u32, h: u32) -> Option<Vec<u8>> {
        let (_, layer) = self.drawing_layer_by_id(id)?;
        if !layer.is_pixel() {
            return None;
        }
        let rect = IRect::new(x, y, x.checked_add(i32::try_from(w).ok()?)?, y.checked_add(i32::try_from(h).ok()?)?);
        Some(layer.pixels.read_rect_any(rect))
    }

    /// Whether a plugin may write into drawing layer `id`: a pixel layer, neither it nor its row
    /// locked.
    pub(crate) fn plugin_can_write(&self, id: Id) -> bool {
        self.drawing_layer_by_id(id).is_some_and(|(row, layer)| layer.is_pixel() && !layer.locked && !row.locked)
    }

    /// `pixels` (premultiplied RGBA, `w` × `h`) written into drawing layer `id`'s picture at `x`,
    /// `y`, what lies past the canvas left out. False if the layer can't take them.
    pub(crate) fn plugin_write_pixels(&mut self, id: Id, x: i32, y: i32, w: u32, h: u32, pixels: &[u8]) -> bool {
        if !self.plugin_can_write(id) || pixels.len() != w as usize * h as usize * 4 {
            return false;
        }
        let Some(layer) = self.drawing_layer_by_id_mut(id) else { return false };
        layer.pixels.paste(x, y, w, h, pixels);
        self.changed();
        true
    }

    /// `w` × `h` bytes of the selection from `x`, `y`, a byte a pixel (0 out, 255 in); all 255
    /// with nothing selected (everything is then worked on).
    pub(crate) fn plugin_read_mask(&self, x: i32, y: i32, w: u32, h: u32) -> Option<Vec<u8>> {
        let rect = IRect::new(x, y, x.checked_add(i32::try_from(w).ok()?)?, y.checked_add(i32::try_from(h).ok()?)?);
        let Some(mask) = self.sel.mask.as_ref() else {
            return Some(vec![255; w as usize * h as usize]);
        };
        Some(mask.read_rect_any(rect).as_chunks::<4>().0.iter().map(|p| p[3]).collect())
    }

    /// The selection set from bytes: not offered here (a selection is made of shapes; a plugin sets
    /// one with `selection.set_rect`). False.
    pub(crate) fn plugin_write_mask(&mut self, _x: i32, _y: i32, _w: u32, _h: u32, _mask: &[u8]) -> bool {
        false
    }

    /// The selection as the rectangle (or ellipse in it) `x`, `y`, `w` × `h`, in canvas pixels.
    pub(crate) fn plugin_select(&mut self, rect: [f32; 4], ellipse: bool) -> bool {
        let shape = if ellipse { Shape::Ellipse(rect) } else { Shape::Rect(rect) };
        if shape.is_degenerate() {
            return false;
        }
        self.step(Step::Selection, |e| {
            e.set_selection(Some(Selection::of(shape)));
            true
        })
    }

    /// Nothing selected; or what was selected turned inside out.
    pub(crate) fn plugin_select_none(&mut self) -> bool {
        if self.sel.area.is_none() {
            return false;
        }
        self.step(Step::Selection, |e| {
            e.set_selection(None);
            true
        })
    }

    pub(crate) fn plugin_select_invert(&mut self) -> bool {
        let Some(mut area) = self.sel.area.clone() else { return false };
        area.inverted = !area.inverted;
        self.step(Step::Selection, |e| {
            e.set_selection(Some(area));
            true
        })
    }

    /// The selection's box in canvas pixels (`[x, y, w, h]`), if something is selected.
    pub(crate) fn plugin_selection_bounds(&self) -> Option<[i32; 4]> {
        let b = self.sel.mask.as_ref()?.content_bounds();
        (b.width() > 0 && b.height() > 0).then(|| [b.x0, b.y0, b.width() as i32, b.height() as i32])
    }

    /// Changes drawing layer `id` by `f`, as a step: whether it changed.
    pub(crate) fn plugin_edit_layer(&mut self, id: Id, f: impl FnOnce(&mut DrawingLayer) -> bool) -> bool {
        if self.find_drawing_layer(id).is_none() {
            return false;
        }
        self.step(Step::Plugin, |e| e.drawing_layer_by_id_mut(id).is_some_and(f))
    }

    /// Changes row `id` by `f`, as a step: whether it changed.
    pub(crate) fn plugin_edit_row(&mut self, id: Id, f: impl FnOnce(&mut AnimationLayer) -> bool) -> bool {
        let Some(index) = self.row_index(id) else { return false };
        self.step(Step::Plugin, |e| e.clip_mut().and_then(|c| c.layers.get_mut(index)).is_some_and(f))
    }

    /// Selects drawing layer `id`: its row selected, the frame moved onto its drawing.
    pub(crate) fn plugin_select_layer(&mut self, id: Id) -> bool {
        let Some((r, d, l)) = self.find_drawing_layer(id) else { return false };
        let start = self.clip().and_then(|c| c.layers.get(r)?.drawings.get(d)).map(|d| d.start);
        self.select_layer(r);
        if let Some(start) = start
            && !self.current_drawing().is_some_and(|dr| dr.layers.iter().any(|x| x.id == id))
        {
            self.go_to_frame(start);
        }
        self.select_drawing_layer(l);
        true
    }

    /// The ids of the pixel layers a filter goes over: `layer` (the selected drawing layer if none),
    /// or with `frame`, every visible pixel layer of each row's drawing on the current frame.
    pub(crate) fn plugin_filter_layers(&self, frame: bool) -> Vec<Id> {
        let Some(clip) = self.clip() else { return Vec::new() };
        if frame {
            let f = self.frame();
            return clip
                .layers
                .iter()
                .filter(|r| r.visible && !r.locked)
                .filter_map(|r| r.drawings.iter().find(|d| d.covers(f)))
                .flat_map(|d| d.layers.iter())
                .filter(|l| l.is_pixel() && l.visible && !l.locked)
                .map(|l| l.id)
                .collect();
        }
        let chosen = self.current_drawing().and_then(|d| d.layers.get(self.selected_drawing_layer()));
        chosen.filter(|l| l.is_pixel()).map(|l| vec![l.id]).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use tooncraft_engine::project::Project;

    use crate::editor::Editor;

    #[test]
    fn a_plugins_changes_in_one_message_are_one_undo_step() {
        let mut e = Editor::new(Project::new("t", 64, 48, 24));
        assert!(e.add_drawing());
        let steps = e.undo_steps();
        let id = e.drawing_layers()[0].id;
        e.begin_plugin_step();
        assert!(e.plugin_write_pixels(id, 2, 3, 2, 1, &[255, 0, 0, 255, 0, 0, 255, 255]));
        assert!(e.add_drawing_layer());
        assert!(e.rename_layer(0, "Renamed"));
        e.end_plugin_step("jane.test");
        assert_eq!(e.undo_steps(), steps + 1);
        assert_eq!(e.plugin_read_pixels(id, 2, 3, 2, 1).unwrap(), [255, 0, 0, 255, 0, 0, 255, 255]);
        assert!(e.undo());
        assert_eq!(e.undo_steps(), steps);
        assert_eq!(e.plugin_read_pixels(id, 2, 3, 2, 1).unwrap(), [0; 8]);
        assert_eq!(e.drawing_layers().len(), 1);
        // a message that changes nothing takes no step
        e.begin_plugin_step();
        e.end_plugin_step("jane.test");
        assert_eq!(e.undo_steps(), steps);
    }

    #[test]
    fn a_locked_layer_or_row_refuses_a_plugins_pixels() {
        let mut e = Editor::new(Project::new("t", 64, 48, 24));
        assert!(e.add_drawing());
        let id = e.drawing_layers()[0].id;
        assert!(e.plugin_can_write(id));
        assert!(e.set_layer_locked(0, true));
        assert!(!e.plugin_can_write(id));
        assert!(!e.plugin_write_pixels(id, 0, 0, 1, 1, &[1, 2, 3, 255]));
        assert!(e.set_layer_locked(0, false));
        // a wrong length, or a layer that isn't there
        assert!(!e.plugin_write_pixels(id, 0, 0, 2, 1, &[1, 2, 3, 255]));
        assert!(!e.plugin_write_pixels(999_999, 0, 0, 1, 1, &[1, 2, 3, 255]));
    }

    #[test]
    fn undo_goes_by_without_its_notice_while_a_plugin_holds_it_hidden() {
        use crate::app_values::{Held, UNDO_HIDDEN};
        let mut e = Editor::new(Project::new("t", 64, 48, 24));
        assert!(e.add_drawing() && e.add_drawing());
        assert!(e.undo() && e.notice.is_some());
        e.notice = None;
        e.set_held(Held::new(vec![(UNDO_HIDDEN.into(), 1)]));
        assert!(e.undo() && e.notice.is_none());
        assert!(e.redo() && e.notice.is_none());
    }
}
