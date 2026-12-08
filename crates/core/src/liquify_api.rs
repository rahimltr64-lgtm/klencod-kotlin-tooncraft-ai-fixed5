//! What the interfaces ask of the smudge tool's Liquify: its button in the top bar, its popover
//! (the modes, then the Filter, Intensity and Reset card) and the frames a stroke wants.

use tooncraft_engine::liquify::LiquifyMode;

use crate::Session;
use crate::editor::{EffectCard, LiquifyModeRow};
use crate::settings_api::keep_settings;

/// The Liquify button: whether it shows (the smudge tool on a pixel layer) and whether it is lit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LiquifyButton {
    pub shown: bool,
    pub on: bool,
}

/// The Liquify popover's sizes: its width, how much shorter than the screen it keeps and the
/// most it grows to, its corners; the bar on top with its title (size, left inset); the inset of
/// the rows' ground from the sides; the mode rows' height and their highlight's inset and corners;
/// the mode icon's box and the label after it.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct LiquifyLooks {
    pub width: f32,
    pub margin: f32,
    pub max_height: f32,
    pub radius: f32,
    pub bar: f32,
    pub title: String,
    pub title_size: f32,
    pub title_x: f32,
    pub section_inset: f32,
    pub mode_row: f32,
    pub mode_inset: f32,
    pub mode_radius: f32,
    pub mode_icon: f32,
    pub mode_label: f32,
    /// The button's width, narrow and wide, and its gap before the Size slider.
    pub button_narrow: f32,
    pub button_wide: f32,
    pub button_gap: f32,
}

#[uniffi::export]
pub fn liquify_looks() -> LiquifyLooks {
    use crate::chrome as k;
    LiquifyLooks {
        width: k::LIQUIFY_WIDTH,
        margin: k::LIQUIFY_MARGIN,
        max_height: k::LIQUIFY_MAX_HEIGHT,
        radius: k::LIQUIFY_RADIUS,
        bar: k::LIQUIFY_BAR,
        title: "Liquify".to_owned(),
        title_size: k::LIQUIFY_TITLE,
        title_x: k::LIQUIFY_TITLE_X,
        section_inset: k::LIQUIFY_SECTION_INSET,
        mode_row: k::LIQUIFY_MODE_ROW,
        mode_inset: k::LIQUIFY_MODE_INSET,
        mode_radius: k::LIQUIFY_MODE_RADIUS,
        mode_icon: k::LIQUIFY_MODE_ICON,
        mode_label: k::LIQUIFY_MODE_LABEL,
        button_narrow: k::MORE_NARROW,
        button_wide: k::MORE_WIDE,
        button_gap: k::MORE_GAP,
    }
}

/// The popover's height on a screen `screen_height` tall.
#[uniffi::export]
pub fn liquify_popover_height(screen_height: f32) -> f32 {
    crate::chrome::liquify_height(screen_height)
}

#[uniffi::export]
impl Session {
    /// The smudge tool's Liquify button.
    pub fn liquify_button(&self) -> LiquifyButton {
        self.edit(|e| LiquifyButton { shown: e.liquify_shown(), on: e.liquify_on() })
    }

    /// Whether the smudge tool liquifies now (its second tap opens Liquify's popover, not the
    /// brush library).
    pub fn liquify_active(&self) -> bool {
        self.edit(|e| e.liquify_active())
    }

    /// The Liquify button tapped: Liquify on or off (a session running ends, its work kept).
    pub fn toggle_liquify(&self) -> bool {
        self.with(|st| {
            let done = st.editor.toggle_liquify();
            keep_settings(st);
            done
        })
    }

    /// The popover's mode rows, the chosen one lit.
    pub fn liquify_modes(&self) -> Vec<LiquifyModeRow> {
        self.edit(|e| e.liquify_modes())
    }

    /// A mode row tapped (`mode` its number).
    pub fn set_liquify_mode(&self, mode: u32) {
        self.with(|st| {
            st.editor.set_liquify_mode(LiquifyMode::from_raw(mode));
            keep_settings(st);
        });
    }

    /// The popover's card under the modes (its rows answer through the settings cards' calls).
    pub fn liquify_card(&self) -> EffectCard {
        self.edit(|e| e.liquify_card())
    }

    /// Whether the frames should keep coming (and [`Session::tick`] be called on each): a Liquify
    /// stroke is under way, which goes on working while the pen rests.
    pub fn liquify_wants_frames(&self) -> bool {
        self.edit(|e| e.liquify_wants_frames())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_popover_is_as_tall_as_the_screen_allows() {
        let l = liquify_looks();
        assert_eq!((l.width, l.radius, l.title.as_str()), (200.0, 14.0, "Liquify"));
        assert_eq!(liquify_popover_height(1133.0), 530.0);
        assert_eq!(liquify_popover_height(600.0), 460.0);
        // never below its bar
        assert_eq!(liquify_popover_height(100.0), l.bar);
    }

    #[test]
    fn the_button_shows_on_a_pixel_layer_with_the_smudge_tool_and_turns_liquify_on() {
        let s = Session::new();
        assert_eq!(s.liquify_button(), LiquifyButton { shown: false, on: false });
        s.tap_tool(crate::Tool::Smudge);
        assert_eq!(s.liquify_button(), LiquifyButton { shown: true, on: false });
        assert!(s.toggle_liquify());
        assert_eq!(s.liquify_button(), LiquifyButton { shown: true, on: true });
        assert!(s.liquify_active());
        // Liquify's own size and strength: 180 pixels, full
        let t = s.tool_state();
        assert_eq!((t.size_px, t.strength), (180.0, 1.0));
        s.set_liquify_mode(3);
        let modes = s.liquify_modes();
        assert_eq!(modes.len(), 6);
        assert!(modes.iter().all(|m| m.chosen == (m.mode == 3)));
        assert_eq!(modes[3].label, "Pinch");
        let card = s.liquify_card();
        let heights: Vec<f32> = card.rows.iter().map(|r| r.height).collect();
        assert_eq!(heights, [47.0, 63.0, 50.0]);
        // the brush tool has no Liquify
        s.tap_tool(crate::Tool::Brush);
        assert!(!s.liquify_button().shown && !s.liquify_active());
    }
}
