//! What the interfaces ask of the selection tool: its top bar options (Add, Subtract, the mode
//! with its list, Deselect, More), the More menu, the Soft Edge slider and what shows over the
//! canvas while an area is drawn.

use crate::Session;
use crate::editor::{SelectionAction, SelectionMode, SelectionOverlay};
use crate::icons::Icon;
use crate::settings_api::keep_settings;

/// The selection tool's options as the top bar shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SelectionOptions {
    /// New areas take from the selection (Subtract lit), else add to it (Add lit).
    pub subtract: bool,
    pub mode: SelectionMode,
}

/// The selection modes, in their list's order.
#[uniffi::export]
pub fn selection_modes() -> Vec<SelectionMode> {
    SelectionMode::ALL.to_vec()
}

#[uniffi::export]
pub fn selection_mode_label(mode: SelectionMode) -> String {
    mode.label().to_owned()
}

#[uniffi::export]
pub fn selection_mode_icon(mode: SelectionMode) -> Icon {
    match mode {
        SelectionMode::Freehand => Icon::SelectFreehand,
        SelectionMode::Rectangle => Icon::SelectRectangle,
        SelectionMode::Ellipse => Icon::SelectEllipse,
    }
}

/// The mode list's title.
#[uniffi::export]
pub fn selection_mode_title() -> String {
    "Path Mode".to_owned()
}

#[uniffi::export]
pub fn selection_action_label(action: SelectionAction) -> String {
    action.label().to_owned()
}

#[uniffi::export]
pub fn selection_action_icon(action: SelectionAction) -> Icon {
    match action {
        SelectionAction::Copy => Icon::ActionCopy,
        SelectionAction::Cut => Icon::ActionCut,
        SelectionAction::Paste => Icon::ActionPaste,
        SelectionAction::Invert => Icon::Invert,
        SelectionAction::SoftEdge => Icon::SoftEdge,
        SelectionAction::CreateMask => Icon::Mask,
    }
}

/// The widest soft edge the slider reaches, canvas pixels.
#[uniffi::export]
pub fn max_soft_edge() -> f32 {
    tooncraft_engine::selection::MAX_SOFT_EDGE
}

/// The selection tool's sizes for the interfaces: the More menu's width and rows; the Soft Edge
/// popover's size, inset, title and value text, slider top and height, and where it points (the
/// screen's middle, this far below its top).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct SelectionLooks {
    pub menu_width: f32,
    pub menu_row: f32,
    pub soft_edge_width: f32,
    pub soft_edge_height: f32,
    pub soft_edge_inset: f32,
    pub soft_edge_title: f32,
    pub soft_edge_value: f32,
    pub soft_edge_slider_top: f32,
    pub soft_edge_slider_height: f32,
    pub soft_edge_y: f32,
}

#[uniffi::export]
pub fn selection_looks() -> SelectionLooks {
    use crate::chrome as k;
    SelectionLooks {
        menu_width: k::SELECTION_MENU_WIDTH,
        menu_row: k::SELECTION_MENU_ROW,
        soft_edge_width: k::SOFT_EDGE_WIDTH,
        soft_edge_height: k::SOFT_EDGE_HEIGHT,
        soft_edge_inset: k::SOFT_EDGE_INSET,
        soft_edge_title: k::SOFT_EDGE_TITLE,
        soft_edge_value: k::SOFT_EDGE_VALUE,
        soft_edge_slider_top: k::SOFT_EDGE_SLIDER_TOP,
        soft_edge_slider_height: k::SOFT_EDGE_SLIDER_HEIGHT,
        soft_edge_y: k::SOFT_EDGE_Y,
    }
}

#[uniffi::export]
impl Session {
    pub fn selection_options(&self) -> SelectionOptions {
        self.edit(|e| SelectionOptions { subtract: e.selection_subtracts(), mode: e.selection_mode() })
    }

    /// Add (false) or Subtract (true) tapped.
    pub fn set_selection_subtract(&self, subtract: bool) {
        self.with(|st| {
            st.editor.set_selection_subtracts(subtract);
            keep_settings(st);
        });
    }

    pub fn set_selection_mode(&self, mode: SelectionMode) {
        self.with(|st| {
            st.editor.set_selection_mode(mode);
            keep_settings(st);
        });
    }

    /// Lets the selection go (the top bar's Deselect). One undo step.
    pub fn deselect(&self) -> bool {
        self.edit(|e| e.clear_selection())
    }

    /// The More menu's items now.
    pub fn selection_actions(&self) -> Vec<SelectionAction> {
        self.edit(|e| e.selection_actions())
    }

    /// Does a More menu item; false when nothing changed (Soft Edge: the interface opens its
    /// slider).
    pub fn selection_action(&self, action: SelectionAction) -> bool {
        self.edit(|e| e.selection_action(action))
    }

    /// The selection's soft edge in canvas pixels (none without a selection).
    pub fn soft_edge(&self) -> Option<f32> {
        self.edit(|e| e.soft_edge())
    }

    /// The Soft Edge slider moved (canvas pixels): one undo step a drag.
    pub fn set_soft_edge(&self, px: f32) -> bool {
        self.edit(|e| e.set_soft_edge(px))
    }

    /// What shows over the canvas while the selection tool draws an area, at `time` seconds.
    pub fn selection_overlay(&self, time: f64) -> Option<SelectionOverlay> {
        self.edit(|e| e.selection_overlay(time))
    }

    /// Copies what is selected (the whole layer without a selection); `cut` takes it off too.
    pub fn copy_selection(&self, cut: bool) -> bool {
        let done = self.edit(|e| e.copy_selection(cut));
        if !done {
            let what = if cut { "cut" } else { "copy" };
            crate::applog::work::told("clipboard", true, &format!("{what}: nothing taken (no layer it can take from)"));
        }
        done
    }

    pub fn paste(&self) -> bool {
        let (done, waiting) = self.edit(|e| (e.paste(), e.system_paste_waiting()));
        // (a picture another app copied is read in by the interface, then pasted)
        if !done && !waiting {
            crate::applog::work::told(
                "clipboard",
                true,
                "paste: nothing put in (nothing copied, or no layer takes it)",
            );
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Phase, PointerEvent, PointerKind, Tool};

    fn pen(s: &Session, phase: Phase, x: f32, y: f32, time: f64) {
        s.pointer(PointerEvent {
            id: 1,
            phase,
            kind: PointerKind::Pen,
            x,
            y,
            pressure: 1.0,
            radius: 0.0,
            tilt: 0.0,
            orientation: 0.0,
            time,
        });
    }

    #[test]
    fn the_options_are_kept_between_runs_and_the_pen_draws_areas() {
        let dir = std::env::temp_dir().join(format!("tooncraft-selection-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Session::with_canvas(200, 100, 12);
        s.set_settings_folder(dir.to_string_lossy().into_owned());
        assert_eq!(s.selection_options(), SelectionOptions { subtract: false, mode: SelectionMode::Freehand });
        s.set_selection_subtract(true);
        s.set_selection_mode(SelectionMode::Ellipse);
        let again = Session::with_canvas(200, 100, 12);
        again.set_settings_folder(dir.to_string_lossy().into_owned());
        assert_eq!(again.selection_options(), SelectionOptions { subtract: true, mode: SelectionMode::Ellipse });
        let _ = std::fs::remove_dir_all(&dir);
        // a rectangle drawn with the pen, points closer than a sixtieth of a second apart left out
        s.set_viewport(200.0, 100.0, 1.0, 0.0, 0.0, 0.0, 0.0);
        s.fit();
        s.tap_tool(Tool::Selection);
        s.set_selection_mode(SelectionMode::Rectangle);
        s.set_selection_subtract(false);
        pen(&s, Phase::Down, 50.0, 30.0, 1.0);
        pen(&s, Phase::Move, 120.0, 70.0, 1.1);
        pen(&s, Phase::Move, 150.0, 90.0, 1.105);
        assert!(s.selection_overlay(0.0).is_some());
        pen(&s, Phase::Up, 150.0, 90.0, 1.106);
        assert!(s.has_selection() && s.selection_overlay(0.0).is_none());
        let shape = s.edit(|e| e.selection().map(|sel| sel.areas[0].shape.clone()));
        assert!(matches!(shape, Some(tooncraft_engine::selection::Shape::Rect(_))));
        assert_eq!(s.selection_actions().len(), 5);
        assert!(s.deselect());
        assert!(!s.has_selection());
    }
}
