//! What the interfaces ask of the timeline's header beyond its buttons: a press held there drags
//! the timeline's height, and a tap on it may offer to set the height back
//! ([`crate::editor::timeline_drag`]).

use crate::Session;
use crate::editor::timeline_drag::{HeaderLift, RESET_TIMELINE_HEIGHT};

/// The header menu's one item's words.
#[uniffi::export]
pub fn reset_timeline_height_label() -> String {
    RESET_TIMELINE_HEIGHT.to_owned()
}

#[uniffi::export]
impl Session {
    /// A press on the timeline's header (buttons included) at (`x`, `y`) at `time` (seconds, the
    /// interface's clock), the timeline's top edge at `top` and its bottom at `bottom` (interface
    /// units, the editor's, y down).
    pub fn timeline_header_down(&self, x: f32, y: f32, top: f32, bottom: f32, time: f64, on_button: bool) {
        self.edit(|e| e.header_down(x, y, top, bottom, time, on_button));
    }

    /// The press moved: true once it drags the height far enough that a button under it no longer
    /// acts.
    pub fn timeline_header_move(&self, x: f32, y: f32, time: f64) -> bool {
        self.edit(|e| e.header_move(x, y, time))
    }

    /// The press lifted: whether it was held (no tap) and whether it dragged (no button).
    pub fn timeline_header_up(&self, x: f32, y: f32, time: f64) -> HeaderLift {
        self.edit(|e| e.header_up(x, y, time))
    }

    /// The press called off by the system.
    pub fn timeline_header_cancel(&self) {
        self.edit(|e| e.header_cancel());
    }

    /// A tap on the header beside its buttons: whether its menu (Reset Timeline Height to Default)
    /// opens.
    pub fn timeline_header_menu(&self) -> bool {
        self.edit(|e| e.header_menu())
    }

    /// The header menu's Reset Timeline Height to Default.
    pub fn reset_timeline_height(&self) {
        self.edit(|e| e.reset_timeline_height());
    }
}
