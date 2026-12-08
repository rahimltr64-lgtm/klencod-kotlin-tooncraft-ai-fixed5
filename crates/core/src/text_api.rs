//! What the interfaces ask of the text tool: the box over the text being edited (its frame,
//! handles, caret, selection and edit menu) and its looks, and the keyboard's typing, deleting,
//! caret moves, composition and the menu's items.

use crate::Session;
use crate::editor::{TextGizmo, TextInputState, TextMenuItem, TextMove, text_edit};

/// The text box's sizes and colours (colours 0xAARRGGBB; sizes in interface units).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct TextLooks {
    /// The width handles' discs.
    pub handle: f32,
    pub frame_width: f32,
    pub frame_colour: u32,
    pub caret_width: f32,
    /// The caret's time on (and off), seconds.
    pub caret_blink: f32,
    pub highlight: u32,
    pub marked: u32,
    pub bar: u32,
    pub bar_width: f32,
    pub knob_radius: f32,
    /// The edit menu's width and rows.
    pub menu_width: f32,
    pub menu_row: f32,
}

#[uniffi::export]
pub fn text_looks() -> TextLooks {
    TextLooks {
        handle: text_edit::HANDLE,
        frame_width: text_edit::FRAME_WIDTH,
        frame_colour: text_edit::FRAME_COLOUR,
        caret_width: text_edit::CARET_WIDTH,
        caret_blink: text_edit::CARET_BLINK,
        highlight: text_edit::HIGHLIGHT,
        marked: text_edit::MARKED,
        bar: text_edit::BAR,
        bar_width: text_edit::BAR_WIDTH,
        knob_radius: text_edit::KNOB_RADIUS,
        menu_width: text_edit::MENU_WIDTH,
        menu_row: text_edit::MENU_ROW,
    }
}

/// An edit menu item's icon.
#[uniffi::export]
pub fn text_menu_icon(item: TextMenuItem) -> crate::icons::Icon {
    item.icon()
}

/// An edit menu item's words.
#[uniffi::export]
pub fn text_menu_label(item: TextMenuItem) -> String {
    item.label().to_owned()
}

#[uniffi::export]
impl Session {
    /// Whether a text is being edited: the keyboard shows and keys type into it (the app's own
    /// shortcuts wait).
    pub fn text_editing(&self) -> bool {
        self.edit(|e| e.text_editing())
    }

    /// The on-screen keyboard covers `cover` screen units of the screen's bottom (0 when it is
    /// away): the canvas moves up to keep the text typed into above it, and back down after.
    pub fn set_keyboard_cover(&self, cover: f32) {
        self.edit(|e| e.set_keyboard_cover(cover));
    }

    /// The box over the text being edited (`can_paste`: the clipboard holds text, for the edit
    /// menu), the caret blinking by the session's clock; none when none is.
    pub fn text_gizmo(&self, can_paste: bool) -> Option<TextGizmo> {
        let now = self.shared.now();
        self.edit(|e| {
            let (on, flip_in) = e.text_caret_blink(now);
            let mut g = e.text_gizmo(can_paste)?;
            (g.caret_on, g.caret_flip_in) = (on, flip_in);
            Some(g)
        })
    }

    /// A key pressed while a text is edited (its name, lower case, as for `key`): the arrows,
    /// Home and End move the caret (⇧ extending the selection, ⌘ further), Backspace and Delete
    /// delete, Return breaks the line, ⌘A selects all. Whether it was one of these.
    pub fn text_key(&self, key: String, command: bool, shift: bool) -> bool {
        self.edit(|e| e.text_key(&key, command, shift))
    }

    /// Types `text` at the caret in place of the selection (a line break for Return).
    pub fn text_insert(&self, text: String) -> bool {
        self.edit(|e| e.text_insert(&text))
    }

    /// An input method's text being composed, in place of what was being composed; empty takes
    /// it away.
    pub fn text_compose(&self, text: String) -> bool {
        self.edit(|e| e.text_compose(&text))
    }

    /// What was being composed becomes plain text.
    pub fn text_finish_compose(&self) {
        self.edit(|e| e.text_finish_compose());
    }

    /// Backspace, or (`forward`) Delete.
    pub fn text_delete(&self, forward: bool) -> bool {
        self.edit(|e| e.text_delete(forward))
    }

    /// Moves the caret; `extend` keeps the selection's other end where it is.
    pub fn text_move(&self, to: TextMove, extend: bool) -> bool {
        self.edit(|e| e.text_move(to, extend))
    }

    pub fn text_select_all(&self) {
        self.edit(|e| e.text_select_all());
    }

    /// The selected text (for Copy), if any.
    pub fn text_selected(&self) -> Option<String> {
        self.edit(|e| e.text_selected())
    }

    /// An edit menu item picked (`paste`: the clipboard's text for Paste); the text to put on the
    /// clipboard for Copy and Cut.
    pub fn text_menu_pick(&self, item: TextMenuItem, paste: Option<String>) -> Option<String> {
        self.edit(|e| e.text_menu_pick(item, paste))
    }

    /// What an input method sees of the text being edited: the text, the selection and the part
    /// being composed, in UTF-16 units (as Android counts text); none while none is edited.
    pub fn text_input_state(&self) -> Option<TextInputState> {
        self.edit(|e| e.text_input_state())
    }

    /// An input method sets the selection from `start` to `end` (the caret), UTF-16 units.
    pub fn text_select_range(&self, start: u32, end: u32) -> bool {
        self.edit(|e| e.text_select_range(start, end))
    }

    /// An input method marks characters `start..end` (UTF-16 units) as being composed.
    pub fn text_compose_region(&self, start: u32, end: u32) -> bool {
        self.edit(|e| e.text_compose_region(start, end))
    }

    /// An input method deletes `before` UTF-16 units before the selection and `after` after it.
    pub fn text_delete_around(&self, before: u32, after: u32) -> bool {
        self.edit(|e| e.text_delete_around(before, after))
    }

    /// Stops editing (the keyboard goes).
    pub fn end_text_edit(&self) {
        self.edit(|e| e.end_text_edit());
    }
}

#[cfg(test)]
mod tests {
    use crate::{Phase, PointerEvent, PointerKind, Session, Tool};

    #[test]
    fn keys_type_into_the_text_being_edited_and_wait_as_shortcuts() {
        let s = Session::with_canvas(400, 200, 12);
        s.set_viewport(400.0, 200.0, 1.0, 0.0, 0.0, 0.0, 0.0);
        s.tap_tool(Tool::Text);
        for phase in [Phase::Down, Phase::Up] {
            s.pointer(PointerEvent {
                id: 1,
                phase,
                kind: PointerKind::Pen,
                x: 50.0,
                y: 40.0,
                pressure: 1.0,
                radius: 0.0,
                tilt: 0.0,
                orientation: 0.0,
                time: 0.0,
            });
        }
        assert!(s.text_editing());
        // B would pick the brush: here it is the text's
        assert_eq!(s.key("b".into(), false, false, false), None);
        assert!(s.text_insert("b".into()));
        assert_eq!(s.tool_state().tool, Tool::Text);
        let g = s.text_gizmo(false).unwrap();
        assert_eq!(g.caret.len(), 2);
        s.end_text_edit();
        assert!(!s.text_editing());
        assert!(s.key("b".into(), false, false, false).is_some());
        assert_eq!(text_menu_label_of(crate::TextMenuItem::SelectAll), "Select All");
    }

    fn text_menu_label_of(item: crate::TextMenuItem) -> String {
        super::text_menu_label(item)
    }
}
