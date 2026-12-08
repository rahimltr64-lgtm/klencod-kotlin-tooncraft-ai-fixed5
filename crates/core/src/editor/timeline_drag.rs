//! The timeline's height dragged by its header: a press on the header held a tenth of a second
//! (moving less than 10 points meanwhile) takes the timeline's top edge along with it, and the
//! open clip keeps the height it is let go at (each clip its own, in the project file). Its rows'
//! area is then at most what that height leaves beside the bars (see
//! [`crate::chrome::timeline_height_dragged`]). A tap on the header while the timeline has a
//! dragged height offers to set it back.

use super::Editor;

/// How long a press on the header is held before it drags the height (seconds), and how far it
/// may move before then (interface units) without being called off.
pub const HOLD: f64 = 0.1;
pub const HOLD_SLOP: f32 = 10.0;
/// How far a press beside the buttons must drag (once held) before it counts as a drag, not a tap
/// (interface units).
pub const BUTTON_SLOP: f32 = 8.0;
/// The header menu's one item.
pub const RESET_TIMELINE_HEIGHT: &str = "Reset Timeline Height to Default";

/// A press on the header under way (interface units, the editor's; y down).
#[derive(Clone, Copy, Debug)]
pub(crate) struct HeaderPress {
    /// Where and when it went down, and where it was last seen before it was held (where the hold
    /// takes the edge).
    from: (f32, f32),
    time: f64,
    last: (f32, f32),
    /// The timeline's top and bottom edges then.
    top: f32,
    bottom: f32,
    /// Once held: how far below the timeline's top it took the edge, and its height then.
    held: Option<(f32, f32)>,
    /// It moved too far before it was held.
    off: bool,
    /// It dragged far enough that a button under it doesn't act.
    dragged: bool,
}

/// What a press on the header did, once lifted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct HeaderLift {
    /// It was held long enough to drag the height: no tap (the header's menu doesn't open).
    pub held: bool,
    /// It dragged the height far enough that a button under it doesn't act.
    pub dragged: bool,
}

impl Editor {
    /// The height the open clip's timeline was dragged to (interface units), none for its own.
    pub fn timeline_dragged_height(&self) -> Option<f32> {
        self.timeline_height
    }

    /// The open clip's timeline dragged to `height` (none: its own again). Not an undo step: as the
    /// clip's other view settings, it is kept in the project file.
    pub fn set_timeline_dragged_height(&mut self, height: Option<f32>) {
        let height = height.filter(|h| h.is_finite());
        if height != self.timeline_height {
            self.timeline_height = height;
            self.changed();
        }
    }

    /// A press on the timeline's header at (`x`, `y`) at `time` (seconds), the timeline's top edge
    /// at `top` and its bottom at `bottom`; only while the timeline is open. A press on one of its
    /// buttons (`on_button`, see [`crate::chrome::timeline_header_on_button`]) is the button's: held
    /// or dragged, it never moves the timeline, and the button acts on its lift.
    pub fn header_down(&mut self, x: f32, y: f32, top: f32, bottom: f32, time: f64, on_button: bool) {
        let finite = x.is_finite() && y.is_finite() && top.is_finite() && bottom.is_finite() && time.is_finite();
        self.header_press = (finite && !on_button && self.timeline_expanded()).then_some(HeaderPress {
            from: (x, y),
            time,
            last: (x, y),
            top,
            bottom,
            held: None,
            off: false,
            dragged: false,
        });
    }

    /// The press moved to (`x`, `y`) at `time`: held by now, the timeline's top edge follows it.
    /// True once it has dragged far enough that a button under it no longer acts.
    pub fn header_move(&mut self, x: f32, y: f32, time: f64) -> bool {
        let Some(mut p) = self.header_press else { return false };
        if p.off || !x.is_finite() || !y.is_finite() || !time.is_finite() {
            return false;
        }
        let (fx, fy) = p.from;
        if p.held.is_none() {
            if time - p.time < HOLD {
                p.off = (x - fx).hypot(y - fy) >= HOLD_SLOP;
                p.last = (x, y);
                self.header_press = Some(p);
                return false;
            }
            // held a tenth of a second in: where it was last seen then, and it moves on from there
            let at = p.last.1;
            p.held = Some((at - p.top, at));
        }
        let Some((grab, at)) = p.held else { return false };
        p.dragged |= (y - at).abs() >= BUTTON_SLOP;
        self.header_press = Some(p);
        self.set_timeline_dragged_height(Some(p.bottom - y + grab));
        p.dragged
    }

    /// The press lifted at (`x`, `y`) at `time` (the lift's place and time count as a move).
    pub fn header_up(&mut self, x: f32, y: f32, time: f64) -> HeaderLift {
        self.header_move(x, y, time);
        let p = self.header_press.take();
        HeaderLift { held: p.is_some_and(|p| p.held.is_some()), dragged: p.is_some_and(|p| p.dragged) }
    }

    /// The press called off (the window let it go): what it dragged stays.
    pub fn header_cancel(&mut self) {
        self.header_press = None;
    }

    /// Whether a tap on the header (not on its buttons) opens its menu: only while the timeline is
    /// open with a dragged height.
    pub fn header_menu(&self) -> bool {
        self.timeline_expanded() && self.timeline_height.is_some()
    }

    /// The menu's Reset Timeline Height to Default: the open clip's timeline its own height again.
    pub fn reset_timeline_height(&mut self) {
        self.set_timeline_dragged_height(None);
    }
}

#[cfg(test)]
#[path = "timeline_drag_tests.rs"]
mod tests;
