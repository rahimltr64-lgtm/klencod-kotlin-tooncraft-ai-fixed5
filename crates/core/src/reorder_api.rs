//! What the interfaces hand the core while a row of the Layers panel, the timeline or the scenes
//! popover is pressed, held and dragged to a new place or swiped, and what they draw while it is
//! (see `editor::reorder`).

use tooncraft_engine::geom::Vec2;

use crate::Session;
use crate::editor::reorder::{COUNT_BADGE, COUNT_FILL, COUNT_TEXT, SCENE_ROW, SWIPE_BUTTON};
use crate::editor::{LayerList, ListDragView, SwipeOutcome, SwipeView};

/// How the count on several dragged rows' picture looks (the strip behind a swiped row is the
/// theme's `background3`).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct ListLooks {
    /// The count's disc: its width and fill; its number's size (white).
    pub count_badge: f32,
    pub count_fill: u32,
    pub count_text: f32,
    /// Each action a row swiped to the left uncovers: its width at full size, and its title's size
    /// (semibold, white).
    pub swipe_button: f32,
    pub swipe_title: f32,
    /// The scenes popover's rows.
    pub scene_row: f32,
}

#[uniffi::export]
pub fn list_looks() -> ListLooks {
    ListLooks {
        count_badge: COUNT_BADGE,
        count_fill: COUNT_FILL,
        count_text: COUNT_TEXT,
        swipe_button: SWIPE_BUTTON,
        swipe_title: crate::editor::reorder::actions::TITLE_SIZE,
        scene_row: SCENE_ROW,
    }
}

/// The Scenes popover: its width and its header (the title and the add button) over a row per
/// scene, the last row reaching its bottom.
pub const SCENES_WIDTH: f32 = 320.0;
pub const SCENES_HEADER: f32 = 62.0;

/// The Scenes popover's card on a screen `screen_width` × `screen_height` holding `scenes` rows:
/// centred on the screen, with no arrow (measured: 320 × 112 for one scene, at 406.5, 316 on the
/// 1133 × 744 landscape screen), kept 10 inside it.
#[uniffi::export]
pub fn scenes_card(screen_width: f32, screen_height: f32, scenes: u32) -> crate::alert::Bounds {
    let margin = crate::chrome::POPOVER_MARGIN;
    let height = SCENES_HEADER + SCENE_ROW * scenes as f32;
    let place = |screen: f32, size: f32| {
        let at = (screen - size) / 2.0;
        if at.is_finite() { at.max(margin) } else { margin }
    };
    crate::alert::Bounds {
        x: place(screen_width, SCENES_WIDTH),
        y: place(screen_height, height),
        width: SCENES_WIDTH,
        height,
    }
}

#[uniffi::export]
impl Session {
    /// A press on row `index` of `list` at `x`, `y` (from the list's top left: the first row's
    /// top), the list `width` wide and `visible` tall on the screen, at time `now` (seconds, any
    /// clock that keeps going). False when the row can't be held (the timeline's paper row).
    #[allow(clippy::too_many_arguments)]
    pub fn list_press(&self, list: LayerList, index: u32, x: f32, y: f32, width: f32, visible: f32, now: f64) -> bool {
        self.edit(|e| e.list_press(list, index as usize, Vec2::new(x, y), width, visible, now))
    }

    /// The press has moved to `x`, `y` (from the list's top left).
    pub fn list_move(&self, x: f32, y: f32, now: f64) {
        self.edit(|e| e.list_move(Vec2::new(x, y), now));
    }

    /// The press is let go: a dragged row lands (one undo step) or, let go beside the list, goes
    /// back. True when it was a tap, to handle as one.
    pub fn list_release(&self, now: f64) -> bool {
        self.edit(|e| e.list_release(now))
    }

    /// The press moved off up or down before the lift: the list scrolls with it.
    pub fn list_scrolling(&self) -> bool {
        self.edit(|e| e.list_scrolling())
    }

    /// The system took the press away.
    pub fn list_cancel(&self, now: f64) {
        self.edit(|e| e.list_cancel(now));
    }

    /// What the list being pressed or dragged in shows at `now`: each row's top, the held row's
    /// size in its place, the picture following the pointer; none when nothing is.
    pub fn list_drag(&self, now: f64) -> Option<ListDragView> {
        self.edit(|e| e.list_drag(now))
    }

    /// The rows swiped to the left whose actions show (or are going back) at `now`: for each, its
    /// list and place, how far left it shows and its actions, laid left to right across the strip
    /// it uncovers. The timeline's rows can show theirs together; the other lists one at a time.
    pub fn swipe_views(&self, now: f64) -> Vec<SwipeView> {
        self.edit(|e| e.swipe_views(now))
    }

    /// The Layers panel's or scenes popover's row whose actions show sent back (the popover
    /// closing); the timeline's rows keep theirs out.
    pub fn close_swipe(&self, now: f64) {
        self.edit(|e| e.close_swipe(now));
    }

    /// What the last action tapped left to the interface (a scene's name to edit), once.
    pub fn take_swipe_outcome(&self) -> Option<SwipeOutcome> {
        self.edit(|e| e.take_swipe_outcome())
    }

    /// The scenes popover's Rename: scene `index` named `name` (a blank name leaves it).
    pub fn rename_scene(&self, index: u32, name: String) -> bool {
        self.edit(|e| e.rename_scene(index as usize, &name))
    }

    /// The scenes popover's Duplicate, Delete and a drag (see [`crate::editor::Editor`]); each one
    /// undo step.
    pub fn duplicate_scene(&self, index: u32) -> bool {
        self.edit(|e| e.duplicate_scene(index as usize))
    }

    pub fn delete_scene(&self, index: u32) -> bool {
        self.edit(|e| e.delete_scene(index as usize))
    }

    pub fn move_scene(&self, from: u32, to: u32) -> bool {
        self.edit(|e| e.move_scene(from as usize, to as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scenes_card_is_centred_on_the_screen_as_measured() {
        let b = scenes_card(1133.0, 744.0, 1);
        assert_eq!((b.x, b.y, b.width, b.height), (406.5, 316.0, 320.0, 112.0));
        // more scenes: taller, still centred; past the screen: kept 10 inside its top
        let b = scenes_card(1133.0, 744.0, 3);
        assert_eq!((b.y, b.height), (266.0, 212.0));
        assert_eq!(scenes_card(600.0, 300.0, 9).y, 10.0);
    }
}
