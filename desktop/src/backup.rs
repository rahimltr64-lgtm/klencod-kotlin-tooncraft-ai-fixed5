//! The backup reminder's card over the editor, and the title-only alert a backup ends in. When
//! the card shows, where it goes and what its buttons do are the core's (`backup`).

use std::time::Duration;

use egui::{Align2, FontId, Pos2, Rect, Sense, Ui, pos2, vec2};
use tooncraft_core::alert::{self, Bounds};
use tooncraft_core::{BackupCard, BackupNotice, Session};

use crate::ui::{bold, c};

/// The reminder's clock moves on when it is due (`alert_up` while an alert is over the editor);
/// the card while it shows, laid under the editor's top at `top`.
pub fn tick(ui: &Ui, session: &Session, alert_up: bool, top: f32) -> Option<BackupCard> {
    if session.backup_due().is_some_and(|d| d <= 0.0) {
        session.backup_tick(alert_up);
    }
    if let Some(d) = session.backup_due() {
        ui.ctx().request_repaint_after(Duration::from_secs_f64(d.clamp(0.05, 60.0)));
    }
    session.backup_card(top)
}

fn rect(origin: Pos2, b: &Bounds) -> Rect {
    Rect::from_min_size(origin + vec2(b.x, b.y), vec2(b.width, b.height))
}

/// The card's box on the screen (what the canvas leaves alone).
pub fn card_rect(origin: Pos2, card: &BackupCard) -> Rect {
    rect(origin, &card.card)
}

/// Draws the card; its Later and Backup now act. Returns the alert a backup ended in.
pub fn show(ui: &mut Ui, session: &Session, card: &BackupCard, origin: Pos2) -> Option<BackupNotice> {
    let p = ui.painter().clone();
    let whole = rect(origin, &card.card);
    // it takes the presses that land on it
    ui.interact(whole, ui.scope_id().with("backup card"), Sense::click());
    p.rect_filled(whole, card.radius, c(card.fill).gamma_multiply(card.fill_alpha));
    let title = rect(origin, &card.title);
    p.text(title.center(), Align2::CENTER_CENTER, &card.title_text, bold(card.title_size), c(card.title_colour));
    let message = rect(origin, &card.message);
    // wrapped to its box, centred both ways in it
    let mut job = egui::text::LayoutJob::simple(
        card.message_text.clone(),
        bold(card.message_size),
        c(card.message_colour),
        message.width(),
    );
    job.halign = egui::Align::Center;
    let galley = p.layout_job(job);
    let at = pos2(message.center().x, message.center().y - galley.size().y / 2.0);
    p.galley(at, galley, c(card.message_colour));
    let later = rect(origin, &card.later);
    let later_hit = ui.interact(later, ui.scope_id().with("backup later"), Sense::click());
    let dim = |pressed: bool| if pressed { 0.5 } else { 1.0 };
    p.text(
        later.center(),
        Align2::CENTER_CENTER,
        &card.later_text,
        FontId::proportional(card.later_size),
        c(card.later_colour).gamma_multiply(dim(later_hit.is_pointer_button_down_on())),
    );
    let backup = rect(origin, &card.backup);
    let backup_hit = ui.interact(backup, ui.scope_id().with("backup now"), Sense::click());
    let pressed = dim(backup_hit.is_pointer_button_down_on());
    p.rect_filled(backup, card.button_radius, c(card.backup_fill).gamma_multiply(pressed));
    p.text(
        backup.center(),
        Align2::CENTER_CENTER,
        &card.backup_label,
        bold(card.backup_size),
        c(card.backup_text).gamma_multiply(pressed),
    );
    if later_hit.clicked() {
        session.backup_later();
    }
    if backup_hit.clicked() {
        return Some(session.backup_project());
    }
    None
}

/// The alert a backup ended in: its title alone, gone by itself after its time (`since` and `now`
/// by the interface's clock); false once it is gone.
pub fn notice(ui: &Ui, screen: Rect, (title, message): (&str, &str), since: f64, seconds: f32, now: f64) -> bool {
    if now - since >= f64::from(seconds) {
        return false;
    }
    ui.ctx().request_repaint_after(Duration::from_secs_f64((f64::from(seconds) - (now - since)).max(0.01)));
    let looks = crate::ui::looks();
    let sizes = alert::alert_sizes();
    let layout = alert::alert_layout(screen.width(), screen.height(), 1, u32::from(!message.is_empty()), Vec::new());
    let card = rect(screen.min, &layout.card);
    // over everything (a sheet such as Settings included)
    let layer = egui::LayerId::new(egui::Order::Tooltip, ui.scope_id().with("backup notice"));
    let p = ui.ctx().layer_painter(layer);
    p.rect_filled(card, sizes.radius, c(looks.alert_fill));
    p.rect_stroke(card, sizes.radius, egui::Stroke::new(sizes.edge, c(looks.alert_edge)), egui::StrokeKind::Inside);
    // the layout's places are from the screen's corner, as the card's
    let mid = layout.title_mids.first().copied().unwrap_or(0.0);
    p.text(
        pos2(screen.left() + layout.text_x, screen.top() + mid),
        Align2::LEFT_CENTER,
        title,
        crate::ui::semibold(sizes.title_size),
        c(looks.alert_title),
    );
    if let Some(mid) = layout.message_mids.first().filter(|_| !message.is_empty()) {
        p.text(
            pos2(screen.left() + layout.text_x, screen.top() + mid),
            Align2::LEFT_CENTER,
            message,
            crate::projects::regular(sizes.message_size),
            c(looks.alert_message),
        );
    }
    true
}
