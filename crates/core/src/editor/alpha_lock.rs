//! Lock Transparency in the editor: the row menu's (every pixel layer on a row) and the layer
//! menu's (one pixel layer), each one undo step, and which layers paint with their transparency
//! kept.

use super::Editor;
use crate::editor::Step;

impl Editor {
    /// Whether layer `k` of the current drawing keeps its transparency when painted: a pixel layer
    /// whose own lock is on, or whose row's is.
    pub(crate) fn alpha_locked(&self, k: usize) -> bool {
        let row = self.clip().and_then(|c| c.layers.get(self.layer));
        let layer = self.current_drawing().and_then(|d| d.layers.get(k));
        match (row, layer) {
            (Some(r), Some(l)) => l.is_pixel() && (l.alpha_lock || r.alpha_lock),
            _ => false,
        }
    }

    /// Lock Transparency (or Unlock) on row `index`: a plain row's, not a group's.
    pub fn toggle_row_alpha_lock(&mut self, index: usize) -> bool {
        self.edit_row(Step::TransparencyLock, index, |r| {
            if !r.holds_drawings() {
                return false;
            }
            r.alpha_lock = !r.alpha_lock;
            true
        })
    }

    /// Lock Transparency (or Unlock) on layer `index` of the current drawing: a pixel layer's, not
    /// a vector layer's or a group's.
    pub fn toggle_layer_alpha_lock(&mut self, index: usize) -> bool {
        self.edit_drawing_layer(Step::TransparencyLock, index, |l| {
            if !l.is_pixel() {
                return false;
            }
            l.alpha_lock = !l.alpha_lock;
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use tooncraft_engine::colour::Rgba;
    use tooncraft_engine::geom::{Affine, Vec2};
    use tooncraft_engine::project::Project;

    use crate::editor::{Editor, Tool, Viewport};

    const RED: [u8; 4] = [255, 0, 0, 255];

    /// An editor on a 200 × 100 canvas shown 1:1 at the screen's top left, its one layer a red
    /// square at (40..60, 40..60).
    fn editor() -> Editor {
        let mut e = Editor::new(Project::new("t", 200, 100, 24));
        e.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
        e.view = tooncraft_engine::view::View::from_affine(Affine::IDENTITY);
        if let Some(d) = e.current_drawing_mut() {
            d.layers[0].pixels.paste(40, 40, 20, 20, &RED.repeat(20 * 20));
        }
        e
    }

    fn pixel(e: &Editor, x: u32, y: u32) -> [u8; 4] {
        e.current_drawing().map_or([0; 4], |d| d.layers[0].pixels.pixel(x, y))
    }

    /// A blue stroke along the canvas's row 50, from 10 to 90.
    fn stroke_across(e: &mut Editor) {
        e.set_colour(Rgba::from_rgb_hex(0x0000FF));
        assert!(e.stroke_begin(Vec2::new(10.0, 50.0), 1.0));
        e.stroke_to(Vec2::new(50.0, 50.0), 1.0);
        e.stroke_to(Vec2::new(90.0, 50.0), 1.0);
        e.stroke_end();
    }

    #[test]
    fn locking_a_layer_or_its_row_is_one_step_and_only_for_pixel_layers_and_plain_rows() {
        let mut e = editor();
        assert!(!e.alpha_locked(0));
        let steps = e.history.len();
        assert!(e.toggle_layer_alpha_lock(0));
        assert_eq!(e.history.len(), steps + 1);
        assert!(e.drawing_layers()[0].alpha_lock && e.alpha_locked(0));
        assert!(e.toggle_layer_alpha_lock(0));
        assert!(!e.alpha_locked(0));
        e.undo();
        assert!(e.alpha_locked(0));
        e.undo();
        assert!(!e.alpha_locked(0));
        // the row's lock covers its pixel layers, not its vector layers
        assert!(e.toggle_row_alpha_lock(0));
        assert!(e.timeline().rows[0].alpha_lock);
        assert!(e.alpha_locked(0) && !e.drawing_layers()[0].alpha_lock);
        if let Some(d) = e.current_drawing_mut() {
            d.layers[0].vector = Some(tooncraft_engine::vector::VectorArt::default());
        }
        assert!(!e.alpha_locked(0));
        assert!(!e.toggle_layer_alpha_lock(0));
        // a group of rows has none
        e.add_row_group();
        let group = e.timeline().rows.iter().position(|r| r.group).unwrap();
        assert!(!e.toggle_row_alpha_lock(group));
    }

    #[test]
    fn a_stroke_on_a_locked_layer_colours_only_what_is_there() {
        let mut e = editor();
        e.tap_tool(Tool::Brush);
        // 8 pixels across
        let size = e.brush().slider_for_px(8.0);
        e.set_brush_size(size);
        assert!(e.toggle_layer_alpha_lock(0));
        stroke_across(&mut e);
        // the square turned blue, the clear canvas round it left clear
        assert_eq!(pixel(&e, 50, 50), [0, 0, 255, 255]);
        assert_eq!(pixel(&e, 20, 50), [0; 4]);
        assert_eq!(pixel(&e, 50, 42), RED, "beyond the stroke");
        assert!(e.undo());
        assert_eq!(pixel(&e, 50, 50), RED);
        // unlocked, the same stroke paints the clear canvas too
        assert!(e.toggle_layer_alpha_lock(0));
        stroke_across(&mut e);
        assert_eq!(pixel(&e, 20, 50), [0, 0, 255, 255]);
    }

    #[test]
    fn the_eraser_still_erases_and_the_row_lock_holds_every_pixel_layer_on_it() {
        let mut e = editor();
        let size = e.brush().slider_for_px(8.0);
        assert!(e.toggle_layer_alpha_lock(0));
        e.tap_tool(Tool::Eraser);
        e.set_brush_size(size);
        assert!(e.stroke_begin(Vec2::new(30.0, 50.0), 1.0));
        e.stroke_to(Vec2::new(70.0, 50.0), 1.0);
        e.stroke_end();
        assert_eq!(pixel(&e, 50, 50), [0; 4]);
        e.undo();
        // the row's lock alone (the layer's own off): a brush colours only the square
        assert!(e.toggle_layer_alpha_lock(0));
        assert!(e.toggle_row_alpha_lock(0));
        assert!(!e.drawing_layers()[0].alpha_lock && e.timeline().rows[0].alpha_lock);
        e.tap_tool(Tool::Brush);
        e.set_brush_size(size);
        stroke_across(&mut e);
        assert_eq!((pixel(&e, 50, 50), pixel(&e, 20, 50)), ([0, 0, 255, 255], [0; 4]));
        // a padlocked layer's lock can still be toggled
        assert!(e.set_drawing_layer_locked(0, true));
        assert!(e.toggle_layer_alpha_lock(0));
    }

    #[test]
    fn a_fill_on_a_locked_layer_colours_only_what_is_there_and_erases_nothing() {
        use tooncraft_engine::fill::{FillBlend, FillSettings};
        let mut e = editor();
        assert!(e.toggle_layer_alpha_lock(0));
        e.tap_tool(Tool::Fill);
        e.set_colour(Rgba::from_rgb_hex(0x0000FF));
        let tap = |e: &mut Editor, x: f32, y: f32| {
            let done = e.stroke_begin(Vec2::new(x, y), 1.0);
            e.stroke_end();
            done
        };
        assert!(tap(&mut e, 50.0, 50.0));
        assert_eq!(pixel(&e, 50, 50), [0, 0, 255, 255]);
        // the clear round the square takes none of it
        tap(&mut e, 10.0, 10.0);
        assert_eq!((pixel(&e, 10, 10), pixel(&e, 100, 80)), ([0; 4], [0; 4]));
        // erasing does nothing and is no step
        e.set_fill_settings(FillSettings { blend: FillBlend::Erase, ..e.fill_settings() });
        let steps = e.history.len();
        assert!(!tap(&mut e, 50.0, 50.0));
        assert_eq!((pixel(&e, 50, 50), e.history.len()), ([0, 0, 255, 255], steps));
    }

    #[test]
    fn copies_of_a_locked_layer_come_out_unlocked_and_copies_of_a_locked_row_locked() {
        let mut e = editor();
        assert!(e.toggle_layer_alpha_lock(0));
        assert!(e.toggle_row_alpha_lock(0));
        assert!(e.duplicate_drawing_layer(0));
        let layers = e.drawing_layers();
        assert_eq!(layers.iter().map(|l| l.alpha_lock).collect::<Vec<_>>(), [false, true]);
        // merged down, the picture is a layer of its own, unlocked
        assert!(e.merge_down(0));
        assert!(!e.drawing_layers()[0].alpha_lock);
        assert!(e.toggle_layer_alpha_lock(0));
        assert!(e.duplicate_layer(0));
        let rows = e.timeline().rows;
        assert!(rows[0].alpha_lock && rows[1].alpha_lock);
        // the copied row's drawing's layers come out unlocked
        let copy = &e.clip().unwrap().layers[0];
        assert!(copy.drawings.iter().flat_map(|d| d.layers.iter()).all(|l| !l.alpha_lock));
    }

    #[test]
    fn the_row_menu_and_the_layer_menu_offer_the_lock_by_its_state() {
        use crate::{LayerAction, RowAction, Session};
        let s = Session::with_canvas(200, 100, 12);
        let has = |groups: Vec<Vec<RowAction>>, a: RowAction| groups.iter().flatten().any(|x| *x == a);
        assert!(has(s.row_menu(0), RowAction::LockTransparency));
        assert!(s.row_action(0, RowAction::LockTransparency));
        assert!(has(s.row_menu(0), RowAction::UnlockTransparency));
        assert!(!has(s.row_menu(0), RowAction::LockTransparency));
        assert!(s.row_action(0, RowAction::UnlockTransparency));
        assert!(!s.timeline().rows[0].alpha_lock);
        let layer = |s: &Session| s.layer_menu(0).into_iter().flatten().collect::<Vec<_>>();
        assert!(layer(&s).contains(&LayerAction::LockTransparency));
        assert!(s.layer_action(0, LayerAction::LockTransparency));
        assert!(layer(&s).contains(&LayerAction::UnlockTransparency));
        assert!(s.drawing_layers()[0].alpha_lock);
    }
}
