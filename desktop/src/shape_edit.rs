//! Shape Assist's Edit Shape in egui: its button in the brush's (or eraser's) top bar, where the
//! smudge tool's Liquify button goes, and the handles on the shape while it edits. What they do is
//! the core's.

use egui::{Rect, Sense, Stroke, Ui, pos2, vec2};
use tooncraft_core::{Session, chrome};

use crate::icons::{self, Icon};
use crate::ui::{c, theme};

/// The Edit Shape button's place in a top bar `bar` (none while it doesn't show): before the Size
/// slider, as the Liquify button is.
pub fn button_rect(session: &Session, bar: Rect) -> Option<Rect> {
    if !session.edit_shape_button().shown {
        return None;
    }
    let left = chrome::liquify_option_left(bar.right(), bar.width());
    let width = chrome::more_width(bar.width());
    let height = chrome::OPTION_HEIGHT;
    Some(Rect::from_min_size(pos2(left, bar.center().y - height / 2.0), vec2(width, height)))
}

/// Draws the Edit Shape button at `r` (lit while the shape is being edited); a tap begins the
/// editing, or ends it (the button then leaves the bar).
pub fn button(ui: &mut Ui, session: &Session, r: Rect) {
    let on = session.edit_shape_button().on;
    let response = ui.interact(r, ui.scope_id().with("edit shape"), Sense::click());
    if on {
        ui.painter().rect_filled(r, chrome::OPTION_RADIUS, c(theme().accent2));
    }
    let under = if on { theme().accent2 } else { theme().background2 };
    icons::draw_on(
        ui.painter(),
        Rect::from_center_size(r.center(), vec2(50.0, 50.0)),
        Icon::EditShape,
        c(theme().foreground),
        c(under),
    );
    if response.clicked() {
        session.tap_edit_shape();
    }
}

/// The handles on the shape's points while Edit Shape edits: white discs in a dark ring.
pub fn handles(ui: &Ui, session: &Session, canvas: Rect) {
    let handles = session.edit_shape_handles();
    if handles.is_empty() {
        return;
    }
    let l = tooncraft_core::shape_handle_looks();
    let p = ui.painter().with_clip_rect(canvas);
    for h in handles {
        let at = pos2(h.x, h.y);
        p.circle_filled(at, l.size / 2.0, c(l.fill));
        p.circle_stroke(at, l.size / 2.0 - l.ring_width / 2.0, Stroke::new(l.ring_width, c(l.ring)));
    }
}
