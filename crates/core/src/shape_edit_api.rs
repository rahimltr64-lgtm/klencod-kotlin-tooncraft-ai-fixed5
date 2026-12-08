//! What the interfaces ask of Shape Assist's Edit Shape: its button in the brush's (or eraser's)
//! top bar, placed as the smudge tool's Liquify button is (before the Size slider), and the
//! handles on the shape while it edits.

use crate::Session;

/// The Edit Shape button: whether it shows (after a stroke Shape Assist made a shape of, until
/// anything else is done) and whether it is lit (the shape being edited).
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EditShapeButton {
    pub shown: bool,
    pub on: bool,
}

/// A handle of Edit Shape, on the screen (interface units).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct ShapeHandle {
    pub x: f32,
    pub y: f32,
}

/// The handles' look: discs `size` across, white (`fill`) inside a dark ring (`ring`, `ring_width`
/// wide), as the transform tool's.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct ShapeHandleLooks {
    pub size: f32,
    pub fill: u32,
    pub ring: u32,
    pub ring_width: f32,
}

#[uniffi::export]
pub fn shape_handle_looks() -> ShapeHandleLooks {
    use crate::editor::transform as xf;
    ShapeHandleLooks {
        size: xf::HANDLE,
        fill: xf::HANDLE_MIDDLE,
        ring: xf::HANDLE_RING,
        ring_width: xf::HANDLE_RING_WIDTH,
    }
}

#[uniffi::export]
impl Session {
    /// The brush's (or eraser's) Edit Shape button.
    pub fn edit_shape_button(&self) -> EditShapeButton {
        self.edit(|e| {
            let lit = e.edit_shape_button();
            EditShapeButton { shown: lit.is_some(), on: lit.unwrap_or(false) }
        })
    }

    /// The Edit Shape button tapped: the editing begins, or ends and the button goes. False when
    /// it doesn't show.
    pub fn tap_edit_shape(&self) -> bool {
        self.edit(|e| e.tap_edit_shape())
    }

    /// The handles on the shape's points while Edit Shape edits (none otherwise).
    pub fn edit_shape_handles(&self) -> Vec<ShapeHandle> {
        self.edit(|e| e.edit_shape_handles().into_iter().map(|p| ShapeHandle { x: p.x, y: p.y }).collect())
    }
}
