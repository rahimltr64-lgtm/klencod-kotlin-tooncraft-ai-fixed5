//! Layer masks in the editor: the layer and row menus' Toggle Mask, Hide Mask (Show Mask) and
//! Invert Mask, and the selection's Create Mask. Each is one undo step.

use crate::editor::Step;
use tooncraft_engine::keyframes::Keyframes;
use tooncraft_engine::mask::Masking;
use tooncraft_engine::project::DrawingLayer;
use tooncraft_engine::raster::Raster;
use tooncraft_engine::transform::Transform;

use super::Editor;

/// The name Create Mask gives the layer it makes (the same each time).
pub const MASK_NAME: &str = "Mask";

impl Editor {
    /// Changes the masking switches of layer `index` of the current drawing by `f`.
    fn edit_layer_masking(&mut self, index: usize, f: impl FnOnce(&mut Masking)) -> bool {
        self.edit_drawing_layer(Step::Mask, index, |l| {
            let was = l.masking;
            f(&mut l.masking);
            l.masking != was
        })
    }

    /// Changes the masking switches of row `index` by `f`.
    fn edit_row_masking(&mut self, index: usize, f: impl FnOnce(&mut Masking)) -> bool {
        self.edit_row(Step::Mask, index, |r| {
            let was = r.masking;
            f(&mut r.masking);
            r.masking != was
        })
    }

    /// Toggle Mask on layer `index` of the current drawing: masked by the layer under it, or not.
    pub fn toggle_layer_mask(&mut self, index: usize) -> bool {
        self.edit_layer_masking(index, |m| m.clipped = !m.clipped)
    }

    /// Hide Mask (`hidden`) or Show Mask (which also turns it the right way out) on layer `index`
    /// of the current drawing.
    pub fn set_layer_mask_hidden(&mut self, index: usize, hidden: bool) -> bool {
        self.edit_layer_masking(index, |m| show_or_hide(m, hidden))
    }

    /// Invert Mask on layer `index` of the current drawing: turned inside out, or back.
    pub fn invert_layer_mask(&mut self, index: usize) -> bool {
        self.edit_layer_masking(index, |m| m.inverted = !m.inverted)
    }

    /// Toggle Mask on row `index`.
    pub fn toggle_row_mask(&mut self, index: usize) -> bool {
        self.edit_row_masking(index, |m| m.clipped = !m.clipped)
    }

    /// Hide Mask (`hidden`) or Show Mask (which also turns it the right way out) on row `index`.
    pub fn set_row_mask_hidden(&mut self, index: usize, hidden: bool) -> bool {
        self.edit_row_masking(index, |m| show_or_hide(m, hidden))
    }

    /// Invert Mask on row `index`.
    pub fn invert_row_mask(&mut self, index: usize) -> bool {
        self.edit_row_masking(index, |m| m.inverted = !m.inverted)
    }

    /// What the menu of layer `index` of the current drawing (from the top) offers about masks.
    pub fn layer_mask_menu(&self, index: usize) -> MaskMenu {
        let Some(d) = self.current_drawing() else { return MaskMenu::default() };
        let masks: Vec<Masking> = d.layers.iter().map(|l| l.masking).collect();
        menu_among(&d.layers, &masks, index, false)
    }

    /// What the menu of row `index` (from the top) offers about masks: the paper's row lies under
    /// the bottom one of the scene's top level.
    pub fn row_mask_menu(&self, index: usize) -> MaskMenu {
        let Some(c) = self.clip() else { return MaskMenu::default() };
        let masks: Vec<Masking> = c.layers.iter().map(|r| r.masking).collect();
        menu_among(&c.layers, &masks, index, true)
    }

    /// Create Mask: a new pixel layer right under the selected one (in its groups, not moved
    /// itself), holding the selection as black (its coverage, soft edge and all, as the alpha) and
    /// hiding itself, with the selected layer masked by it; the new layer is selected and nothing
    /// is. One undo step.
    pub fn create_mask(&mut self) -> bool {
        self.commit_open_area();
        self.drop_lift();
        let Some(area) = self.sel.area.clone().filter(|a| !a.areas.is_empty()) else { return false };
        let i = self.selected_drawing_layer();
        let (frame, fps, fx) = (self.frame, self.fps(), self.effects_shown());
        let (w, h) = self.canvas_size();
        // where a layer in the selected one's groups shows when it isn't moved itself
        let world = (|| {
            let row = self.clip()?.layers.get(self.layer)?;
            let d = self.current_drawing()?;
            let s = d.layers.get(i)?;
            let still = DrawingLayer { transform: Transform::default(), keyframes: Keyframes::default(), ..s.clone() };
            Some(row.world_of(&still, frame, i64::from(frame) - i64::from(d.start), fps, fx))
        })();
        let Some(back) = world.and_then(|m| m.inverse()) else { return false };
        let mut coverage = area.mask(back, w, h);
        blacken(&mut coverage);
        self.step(Step::MaskCreated, |e| {
            let Some(d) = e.current_drawing() else { return false };
            let groups = d.layers.get(i).map(|l| l.groups.clone()).unwrap_or_default();
            let mut mask = e.project.new_drawing_layer(MASK_NAME);
            mask.pixels = coverage;
            mask.groups = groups;
            mask.masking = Masking { hidden: true, ..Masking::default() };
            mask.settle_pivot();
            let Some(d) = e.current_drawing_mut() else { return false };
            let Some(layer) = d.layers.get_mut(i) else { return false };
            layer.masking.clipped = true;
            let id = mask.id;
            d.layers.insert(i + 1, mask);
            e.drawing_layer = i + 1;
            e.set_selection(None);
            e.recentre_holders(id);
            true
        })
    }
}

/// `mask`'s pixels made black, their alpha kept.
fn blacken(mask: &mut Raster) {
    let (cols, rows) = mask.grid();
    for ty in 0..rows {
        for tx in 0..cols {
            if mask.tile(tx, ty).is_none() {
                continue;
            }
            if let Some(tile) = mask.tile_mut(tx, ty) {
                for px in tile.px.as_chunks_mut::<4>().0 {
                    for v in px.iter_mut().take(3) {
                        *v = 0;
                    }
                }
            }
        }
    }
}

/// Hide Mask, or Show Mask, which also turns the mask the right way out.
fn show_or_hide(m: &mut Masking, hidden: bool) {
    m.hidden = hidden;
    if !hidden {
        m.inverted = false;
    }
}

/// What a layer's menu offers about masks: Toggle Mask; Hide Mask (`Some(false)`) or Show Mask
/// (`Some(true)`: it hides itself now); Invert Mask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MaskMenu {
    pub toggle: bool,
    pub hide: Option<bool>,
    pub invert: bool,
}

/// The mask items for entry `i` of a list whose switches are `list` (bottom first), with or without
/// something under the list's bottom (`floor`): Toggle Mask once it is masked or has a layer under it;
/// Hide or Show Mask when the one over it is masked (Invert Mask too while it hides itself).
/// The mask items for entry `index` of `list` (each with its switches in `masks`) among those beside
/// it in its group: a group's members mask only each other; `floor` (the paper's row) lies under the
/// top level only.
fn menu_among<T: tooncraft_engine::groups::Nested>(
    list: &[T],
    masks: &[Masking],
    index: usize,
    floor: bool,
) -> MaskMenu {
    let beside = tooncraft_engine::groups::siblings(list, index);
    let Some(pos) = beside.iter().position(|&k| k == index) else { return MaskMenu::default() };
    let bottom_first: Vec<Masking> = beside.iter().rev().filter_map(|&k| masks.get(k).copied()).collect();
    let top_level = list.get(index).is_some_and(|e| e.depth() == 0);
    mask_menu(&bottom_first, beside.len() - 1 - pos, floor && top_level)
}

pub fn mask_menu(list: &[Masking], i: usize, floor: bool) -> MaskMenu {
    let Some(me) = list.get(i) else { return MaskMenu::default() };
    let under_clipped = list.get(i + 1).is_some_and(|m| m.clipped);
    MaskMenu {
        toggle: me.clipped || i > 0 || floor,
        hide: under_clipped.then_some(me.hidden),
        invert: under_clipped && me.hidden,
    }
}

#[cfg(test)]
mod tests {
    use tooncraft_engine::colour::Rgba;
    use tooncraft_engine::geom::{Affine, Vec2};
    use tooncraft_engine::layered::Layered;
    use tooncraft_engine::project::Project;

    use super::*;
    use crate::editor::{SelectionAction, SelectionMode, Tool, Viewport};

    const BLACK: [u8; 4] = [0, 0, 0, 255];

    /// An editor on a 200 × 100 canvas shown 1:1 at the screen's top left, two layers: the top one
    /// red all over, the bottom one a black square at (40..60, 40..60).
    fn editor() -> Editor {
        let mut e = Editor::new(Project::new("t", 200, 100, 24));
        e.set_viewport(Viewport { width: 300.0, height: 200.0, density: 1.0, insets: [0.0; 4] });
        e.view = tooncraft_engine::view::View::from_affine(Affine::IDENTITY);
        e.add_drawing_layer();
        if let Some(d) = e.current_drawing_mut() {
            d.layers[0].pixels.paste(0, 0, 200, 100, &[255, 0, 0, 255].repeat(200 * 100));
            d.layers[1].pixels.paste(40, 40, 20, 20, &BLACK.repeat(20 * 20));
        }
        e
    }

    fn masking(e: &Editor) -> Vec<Masking> {
        e.current_drawing().unwrap().layers.iter().map(|l| l.masking).collect()
    }

    #[test]
    fn toggle_hide_show_and_invert_change_the_switches_one_step_each() {
        let mut e = editor();
        assert_eq!(e.layer_mask_menu(1), MaskMenu::default(), "the bottom layer: nothing under it");
        assert_eq!(e.layer_mask_menu(0), MaskMenu { toggle: true, ..MaskMenu::default() });
        assert!(e.toggle_layer_mask(0));
        assert!(masking(&e)[0].clipped);
        // the frame lays the two together, kept where the square is
        let f = e.render_frame();
        assert!(matches!(f.layers.as_slice(), [Layered::Masked { show_base: true, inverted: false, .. }]));
        assert_eq!(e.layer_mask_menu(1), MaskMenu { toggle: false, hide: Some(false), invert: false });
        assert!(e.set_layer_mask_hidden(1, true));
        assert_eq!(e.layer_mask_menu(1), MaskMenu { toggle: false, hide: Some(true), invert: true });
        assert!(e.invert_layer_mask(1));
        assert_eq!(masking(&e)[1], Masking { clipped: false, hidden: true, inverted: true });
        // Show Mask turns it the right way out too, in one step
        assert!(e.set_layer_mask_hidden(1, false));
        assert_eq!(masking(&e)[1], Masking::default());
        e.undo();
        assert_eq!(masking(&e)[1], Masking { clipped: false, hidden: true, inverted: true });
        // rows: the paper's row under the bottom one
        assert_eq!(e.row_mask_menu(0), MaskMenu { toggle: true, ..MaskMenu::default() });
        assert!(e.toggle_row_mask(0) && e.clip().unwrap().layers[0].masking.clipped);
        assert!(e.set_row_mask_hidden(0, true) && e.invert_row_mask(0));
        assert!(e.timeline().rows[0].clipped && e.drawing_layers()[0].clipped);
    }

    #[test]
    fn the_pipette_sees_the_masked_layer_only_over_its_base() {
        let mut e = editor();
        e.toggle_layer_mask(0);
        let red = Rgba::new(1.0, 0.0, 0.0, 1.0);
        assert_eq!(e.sample(Vec2::new(50.0, 50.0)), Some(red));
        // off the square: the paper
        assert_eq!(e.sample(Vec2::new(150.0, 50.0)), Some(Rgba::WHITE));
        // the base turned inside out (and hidden): red round the square, the paper on it
        e.set_layer_mask_hidden(1, true);
        e.invert_layer_mask(1);
        assert_eq!(e.sample(Vec2::new(150.0, 50.0)), Some(red));
        assert_eq!(e.sample(Vec2::new(50.0, 50.0)), Some(Rgba::WHITE));
    }

    #[test]
    fn merging_a_masked_layer_down_keeps_it_where_the_base_covers() {
        let mut e = editor();
        e.toggle_layer_mask(0);
        e.set_layer_mask_hidden(1, true);
        assert!(e.merge_down(0));
        let d = e.current_drawing().unwrap();
        assert_eq!(d.layers.len(), 1);
        assert_eq!(d.layers[0].pixels.pixel(50, 50), [255, 0, 0, 255]);
        assert_eq!(d.layers[0].pixels.pixel(150, 50), [0; 4]);
        // the merged layer stands for the lower one: its switches kept
        assert_eq!(d.layers[0].masking, Masking { hidden: true, ..Masking::default() });
    }

    #[test]
    fn create_mask_puts_the_selection_under_the_layer_as_a_hidden_mask_in_one_step() {
        let mut e = editor();
        e.pick_tool(Tool::Selection);
        e.set_selection_mode(SelectionMode::Rectangle);
        for (p, at) in [(Vec2::new(100.0, 20.0), true), (Vec2::new(140.0, 60.0), false)] {
            if at {
                assert!(e.stroke_begin(p, 1.0));
            } else {
                e.stroke_to(p, 1.0);
                e.stroke_end();
            }
        }
        assert!(e.selection_actions().contains(&SelectionAction::CreateMask));
        assert!(e.selection_action(SelectionAction::CreateMask));
        let d = e.current_drawing().unwrap();
        assert_eq!(d.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Layer 2", "Mask", "Layer 1"]);
        assert_eq!(
            masking(&e),
            [
                Masking { clipped: true, ..Masking::default() },
                Masking { hidden: true, ..Masking::default() },
                Masking::default(),
            ]
        );
        // black where it was selected, clear elsewhere; the mask picked, nothing selected
        assert_eq!(d.layers[1].pixels.pixel(120, 40), BLACK);
        assert_eq!(d.layers[1].pixels.pixel(50, 50), [0; 4]);
        assert_eq!(e.selected_drawing_layer(), 1);
        assert!(!e.has_selection());
        // the red shows on the selected rectangle only, over the square's layer
        let red = Rgba::new(1.0, 0.0, 0.0, 1.0);
        assert_eq!(e.sample(Vec2::new(120.0, 40.0)), Some(red));
        assert_eq!(e.sample(Vec2::new(50.0, 50.0)), Some(Rgba::new(0.0, 0.0, 0.0, 1.0)));
        assert_eq!(e.sample(Vec2::new(10.0, 10.0)), Some(Rgba::WHITE));
        // one step back: as it was, the selection too
        assert!(e.undo());
        assert_eq!(e.current_drawing().unwrap().layers.len(), 2);
        assert!(e.has_selection() && masking(&e)[0] == Masking::default());
    }

    #[test]
    fn the_menu_offers_toggle_above_the_bottom_and_hide_show_and_invert_under_a_masked_layer() {
        let clip = Masking { clipped: true, ..Masking::default() };
        let plain = Masking::default();
        let hidden = Masking { hidden: true, ..Masking::default() };
        // the bottom layer: nothing under it, nothing masked over it
        assert_eq!(mask_menu(&[plain, plain], 0, false), MaskMenu::default());
        // with the paper's row under it: Toggle Mask
        assert_eq!(mask_menu(&[plain], 0, true), MaskMenu { toggle: true, ..MaskMenu::default() });
        // a base under a masked layer: Hide Mask, then Show Mask and Invert Mask
        assert_eq!(mask_menu(&[plain, clip], 0, false), MaskMenu { toggle: false, hide: Some(false), invert: false });
        assert_eq!(mask_menu(&[hidden, clip], 0, false), MaskMenu { toggle: false, hide: Some(true), invert: true });
        // the masked layer: Toggle Mask
        assert_eq!(mask_menu(&[plain, clip], 1, false), MaskMenu { toggle: true, ..MaskMenu::default() });
        // a masked layer under another: Toggle, and Hide Mask too (it changes nothing while it is masked)
        assert_eq!(
            mask_menu(&[plain, clip, clip], 1, false),
            MaskMenu { toggle: true, hide: Some(false), invert: false }
        );
        assert_eq!(mask_menu(&[], 0, false), MaskMenu::default());
    }
}
