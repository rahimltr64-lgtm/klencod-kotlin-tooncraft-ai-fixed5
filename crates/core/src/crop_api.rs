//! What the interfaces ask of the crop tool (taken up from Settings › Info's Crop): whether it is
//! in hand, what it shows over the canvas, and its cards in the Properties panel (their numbers
//! and buttons go through the cards' calls, `set_effect_number` and `press_effect_button`).

use crate::Session;
use crate::editor::{CropGizmo, EffectCard};

#[uniffi::export]
impl Session {
    /// Whether the crop tool is in hand: the Properties panel then shows its cards
    /// ([`Session::crop_cards`]) in place of the layer's, and taps on any tool put it down.
    pub fn cropping(&self) -> bool {
        self.edit(|e| e.cropping())
    }

    /// The crop tool's rectangle, handles, size label and guides over the canvas.
    pub fn crop_gizmo(&self) -> Option<CropGizmo> {
        self.edit(|e| e.crop_gizmo())
    }

    /// The Properties panel's cards while cropping: Crop (X and Y, Width and Height, Reset), then
    /// Apply Crop.
    pub fn crop_cards(&self) -> Vec<EffectCard> {
        self.edit(|e| e.crop_cards())
    }
}
