//! What the interfaces ask of gradient fills: the picker's Solid / Linear / Radial buttons, the
//! gradient slider's stops and the canvas gizmo (see [`crate::editor::gradients`]).

use tooncraft_engine::geom::Vec2;

use crate::Session;
use crate::editor::gradients::{ColourFill, ColourKind, GradientGizmo, GradientStopView};

#[uniffi::export]
impl Session {
    /// What the colour the picker edits holds when it can hold a gradient (a path layer's stroke
    /// or fill); none when it can't (the buttons and the slider don't show).
    pub fn colour_fill(&self) -> Option<ColourFill> {
        self.edit(|e| e.colour_fill())
    }

    /// The picker's Solid, Linear or Radial button: true when the colour changed.
    pub fn set_colour_kind(&self, kind: ColourKind) -> bool {
        self.edit(|e| e.set_colour_kind(kind))
    }

    /// Selects stop `index` of the gradient.
    pub fn select_gradient_stop(&self, index: u32) {
        self.edit(|e| e.select_gradient_stop(index as usize));
    }

    /// A tap on stop `index`'s handle: selected; true when its Delete is due (a middle stop tapped
    /// again).
    pub fn tap_gradient_stop(&self, index: u32) -> bool {
        self.edit(|e| e.tap_gradient_stop(index as usize))
    }

    /// A tap on the gradient slider's track at place `at` (0 … 1): a stop put in there.
    pub fn add_gradient_stop(&self, at: f32) -> bool {
        self.edit(|e| e.add_gradient_stop(at))
    }

    /// Middle stop `index` dragged to place `at`: its place among the stops now.
    pub fn move_gradient_stop(&self, index: u32, at: f32) -> u32 {
        self.edit(|e| u32::try_from(e.move_gradient_stop(index as usize, at)).unwrap_or(index))
    }

    /// The stop's Delete: middle stop `index` deleted.
    pub fn delete_gradient_stop(&self, index: u32) -> bool {
        self.edit(|e| e.delete_gradient_stop(index as usize))
    }

    /// The colour picker open or closed (the canvas gizmo shows only while it is open; closed, it
    /// no longer floats, so it opens again as a popover).
    pub fn set_colour_picker_open(&self, open: bool) {
        self.with(|st| {
            if !open {
                st.picker.panel.close();
            }
            st.editor.set_colour_picker_open(open);
        });
    }

    /// The canvas gizmo to draw now, if any.
    pub fn gradient_gizmo(&self) -> Option<GradientGizmo> {
        self.edit(|e| e.gradient_gizmo())
    }

    /// A press goes down at (`x`, `y`) (interface units): true when the gizmo takes it.
    pub fn gradient_press(&self, x: f32, y: f32) -> bool {
        self.edit(|e| e.gradient_press(Vec2::new(x, y)))
    }

    /// The gizmo's press moves to (`x`, `y`).
    pub fn gradient_move(&self, x: f32, y: f32) {
        self.edit(|e| e.gradient_move(Vec2::new(x, y)));
    }

    /// The gizmo's press is let go: the stop whose Delete is due, if any.
    pub fn gradient_release(&self) -> Option<u32> {
        self.edit(|e| e.gradient_release())
    }

    /// The system took the gizmo's press.
    pub fn gradient_cancel(&self) {
        self.edit(|e| e.gradient_cancel());
    }

    /// While the picker floats the canvas takes the presses round it and hands the gizmo's to it:
    /// the stop whose Delete such a tap made due (the selected middle handle tapped), taken.
    pub fn take_gradient_delete(&self) -> Option<u32> {
        self.edit(|e| e.take_gradient_delete())
    }

    /// The stops a swatch shows for a gradient (`front`: the front swatch, else the back one),
    /// drawn evenly spaced with their alpha; none for a plain colour.
    pub fn well_gradient(&self, front: bool) -> Vec<GradientStopView> {
        self.edit(|e| e.well_gradient(front))
    }
}
