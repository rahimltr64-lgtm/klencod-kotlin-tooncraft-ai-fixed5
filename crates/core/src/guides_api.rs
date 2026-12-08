//! What the interfaces ask of the drawing guides and the ruler: the menu's rows, the Edit Guides
//! page (its cards change through the effects' calls, `set_effect_number` and the rest, with the
//! cards' id), and what the canvas shows of them.

use crate::Session;
use crate::editor::EffectCard;
use crate::editor::guides::{GuideMenu, GuideOverlay};

#[uniffi::export]
impl Session {
    /// The editor menu's guide rows' words (Enable or Disable Guides, Enable or Disable Ruler).
    pub fn guide_menu(&self) -> GuideMenu {
        self.edit(|e| e.guide_menu())
    }

    /// The menu's Enable / Disable Guides.
    pub fn toggle_guides(&self) -> bool {
        self.edit(|e| e.toggle_guides())
    }

    /// The menu's Enable / Disable Ruler.
    pub fn toggle_ruler(&self) -> bool {
        self.edit(|e| e.toggle_ruler())
    }

    /// The menu's Edit Guides: the page opens in the Properties column (the interface shows the
    /// column while [`Session::editing_guides`] says so).
    pub fn edit_guides(&self) {
        self.edit(|e| e.edit_guides());
    }

    /// Whether the Edit Guides page is open.
    pub fn editing_guides(&self) -> bool {
        self.edit(|e| e.editing_guides())
    }

    /// The page's Done.
    pub fn guides_done(&self) {
        self.edit(|e| e.guides_done());
    }

    /// The page's Cancel: the guides as they were when it opened.
    pub fn guides_cancel(&self) {
        self.edit(|e| e.guides_cancel());
    }

    /// The Edit Guides page's cards (Drawing Guides, Ruler, the handles' card).
    pub fn guide_cards(&self) -> Vec<EffectCard> {
        self.edit(|e| e.guide_cards())
    }

    /// What the canvas shows of the guide and the ruler, and their handles.
    pub fn guide_overlay(&self) -> Option<GuideOverlay> {
        self.edit(|e| e.guide_overlay())
    }
}
