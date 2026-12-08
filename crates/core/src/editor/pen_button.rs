//! The pen's side button, standing in for a double tap on the pen: as Settings' Pen Button says,
//! the eraser taken up (and, with the eraser in hand, the tool used before it), the tool used before
//! taken up, the colour picker shown, or nothing. The tool used before is the one in hand before the
//! last change of tool.

use super::{Editor, Tool};

/// What the pen's button does (Settings › Gestures › Pen Button), in the setting's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum PenButtonAction {
    /// The eraser, and with it in hand the tool used before (the first choice, as a pen's own).
    #[default]
    EraserAndBack,
    /// The tool used before.
    ToolBefore,
    /// The colour picker shown.
    ColourPicker,
    /// Nothing.
    Nothing,
}

impl PenButtonAction {
    /// The choice at place `index` of the setting's list (the first for any other).
    pub fn from_index(index: usize) -> PenButtonAction {
        match index {
            1 => PenButtonAction::ToolBefore,
            2 => PenButtonAction::ColourPicker,
            3 => PenButtonAction::Nothing,
            _ => PenButtonAction::EraserAndBack,
        }
    }
}

/// What a press of the pen's button asks of the interface after the core did its part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum PenButtonOutcome {
    /// Nothing changed.
    Nothing,
    /// Another tool is in hand (the bars show it).
    ToolChanged,
    /// The interface shows the colour picker (as its button does).
    ShowColourPicker,
}

impl Editor {
    /// Settings' Pen Button.
    pub fn set_pen_button(&mut self, action: PenButtonAction) {
        self.pen_button = action;
    }

    pub fn pen_button_action(&self) -> PenButtonAction {
        self.pen_button
    }

    /// The tool in hand before the last change of tool.
    pub fn tool_before(&self) -> Tool {
        self.tool_before
    }

    /// The pen's button pressed (hovering or touching): what Settings' Pen Button says.
    pub fn press_pen_button(&mut self) -> PenButtonOutcome {
        let to = match self.pen_button {
            PenButtonAction::EraserAndBack if self.tool != Tool::Eraser => Tool::Eraser,
            PenButtonAction::EraserAndBack | PenButtonAction::ToolBefore => self.tool_before,
            PenButtonAction::ColourPicker => return PenButtonOutcome::ShowColourPicker,
            PenButtonAction::Nothing => return PenButtonOutcome::Nothing,
        };
        if to == self.tool {
            return PenButtonOutcome::Nothing;
        }
        self.pick_tool(to);
        PenButtonOutcome::ToolChanged
    }
}

#[cfg(test)]
mod tests {
    use tooncraft_engine::project::Project;

    use super::*;

    #[test]
    fn the_pen_button_does_what_the_setting_says() {
        let mut e = Editor::new(Project::new("t", 200, 100, 24));
        assert_eq!(e.tool(), Tool::Brush);
        // the first choice: the eraser, then back to the tool before it, again and again
        assert_eq!(e.pen_button_action(), PenButtonAction::EraserAndBack);
        assert_eq!(e.press_pen_button(), PenButtonOutcome::ToolChanged);
        assert_eq!((e.tool(), e.tool_before()), (Tool::Eraser, Tool::Brush));
        assert_eq!(e.press_pen_button(), PenButtonOutcome::ToolChanged);
        assert_eq!(e.tool(), Tool::Brush);
        // from the fill tool: the eraser and back to the fill
        e.pick_tool(Tool::Fill);
        e.press_pen_button();
        assert_eq!(e.tool(), Tool::Eraser);
        e.press_pen_button();
        assert_eq!(e.tool(), Tool::Fill);
        // the tool before: to and fro between the last two
        e.set_pen_button(PenButtonAction::from_index(1));
        assert_eq!(e.press_pen_button(), PenButtonOutcome::ToolChanged);
        assert_eq!(e.tool(), Tool::Eraser);
        e.press_pen_button();
        assert_eq!(e.tool(), Tool::Fill);
        e.pick_tool(Tool::Smudge);
        e.press_pen_button();
        assert_eq!(e.tool(), Tool::Fill);
        // the colour picker: the interface shows it, the tool stays
        e.set_pen_button(PenButtonAction::from_index(2));
        assert_eq!(e.press_pen_button(), PenButtonOutcome::ShowColourPicker);
        assert_eq!(e.tool(), Tool::Fill);
        // nothing
        e.set_pen_button(PenButtonAction::from_index(3));
        assert_eq!(e.press_pen_button(), PenButtonOutcome::Nothing);
        assert_eq!(e.tool(), Tool::Fill);
        // a list place past the end: the first choice
        assert_eq!(PenButtonAction::from_index(9), PenButtonAction::EraserAndBack);
    }

    #[test]
    fn the_eraser_and_back_with_no_tool_before_leaves_the_eraser_in_hand() {
        let mut e = Editor::new(Project::new("t", 200, 100, 24));
        e.pick_tool(Tool::Eraser);
        // the tool before the eraser: the brush
        assert_eq!(e.tool_before(), Tool::Brush);
        assert_eq!(e.press_pen_button(), PenButtonOutcome::ToolChanged);
        assert_eq!(e.tool(), Tool::Brush);
        // with the tool before the same as the tool in hand: nothing changes
        let mut e = Editor::new(Project::new("t", 200, 100, 24));
        e.set_pen_button(PenButtonAction::ToolBefore);
        assert_eq!(e.press_pen_button(), PenButtonOutcome::Nothing);
    }
}
