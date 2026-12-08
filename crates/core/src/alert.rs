//! The alerts both interfaces show (a title, a message and buttons), laid out as measured: a card
//! 320 wide with large corners a little above the screen's middle, the title and the message
//! left-aligned and wrapped to the card less 30 each side, then the buttons as capsules 48 tall,
//! two side by side, more (or two whose labels don't fit) one under another. Text is placed by the
//! middle of its capitals; the interfaces wrap it at [`ALERT_TEXT_WIDTH`] and hand back how many
//! lines each part took.

/// The card's width, its corners and how far above the screen's middle its middle sits; how near
/// the screen's edges it may come when tall.
pub const ALERT_WIDTH: f32 = 320.0;
pub const ALERT_RADIUS: f32 = 34.0;
pub const ALERT_RAISE: f32 = 12.5;
pub const ALERT_MARGIN: f32 = 20.0;
/// The title's and message's left from the card's, and the width they wrap at.
pub const ALERT_TEXT_X: f32 = 30.0;
pub const ALERT_TEXT_WIDTH: f32 = ALERT_WIDTH - 2.0 * ALERT_TEXT_X;
/// The title: its size (capitals 12 tall), its first line's middle from the card's top, and the
/// step between its lines.
pub const ALERT_TITLE_SIZE: f32 = 16.5;
pub const ALERT_TITLE_MID: f32 = 32.0;
pub const ALERT_TITLE_LINE: f32 = 22.0;
/// The message: its size (capitals 10.5 tall), its first line's middle from the title's last's,
/// and the step between its lines.
pub const ALERT_MESSAGE_SIZE: f32 = 14.5;
pub const ALERT_MESSAGE_GAP: f32 = 26.75;
pub const ALERT_MESSAGE_LINE: f32 = 20.0;
/// From the last line's middle to the buttons' top; the buttons' height, the card's inset round
/// them and the gap between two; their labels' size, and the room a label keeps from its
/// capsule's ends for two to sit side by side.
pub const ALERT_BUTTONS_GAP: f32 = 29.25;
pub const ALERT_BUTTON_HEIGHT: f32 = 48.0;
pub const ALERT_INSET: f32 = 16.0;
pub const ALERT_BUTTON_GAP: f32 = 8.0;
pub const ALERT_BUTTON_TEXT_SIZE: f32 = 16.5;
pub const ALERT_LABEL_ROOM: f32 = 12.0;
/// The card's edge: a hairline.
pub const ALERT_EDGE: f32 = 0.5;

/// A box: its left, top, width and height (interface units).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct Bounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Bounds {
    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }
}

/// The alert's sizes an interface needs before laying it out (to wrap its text) and to draw it.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct AlertSizes {
    pub width: f32,
    pub radius: f32,
    pub edge: f32,
    pub text_width: f32,
    pub title_size: f32,
    pub message_size: f32,
    pub button_text_size: f32,
}

#[uniffi::export]
pub fn alert_sizes() -> AlertSizes {
    AlertSizes {
        width: ALERT_WIDTH,
        radius: ALERT_RADIUS,
        edge: ALERT_EDGE,
        text_width: ALERT_TEXT_WIDTH,
        title_size: ALERT_TITLE_SIZE,
        message_size: ALERT_MESSAGE_SIZE,
        button_text_size: ALERT_BUTTON_TEXT_SIZE,
    }
}

/// Where an alert's parts go on the screen: the card, the text's left, each title and message
/// line's middle, and each button (in the order given; their corners are half their height).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct AlertLayout {
    pub card: Bounds,
    pub text_x: f32,
    pub title_mids: Vec<f32>,
    pub message_mids: Vec<f32>,
    pub buttons: Vec<Bounds>,
}

/// An alert on a screen `width` × `height` whose title wrapped to `title_lines` lines and message
/// to `message_lines` (none when empty), with buttons whose labels are `label_widths` wide.
#[uniffi::export]
pub fn alert_layout(
    width: f32,
    height: f32,
    title_lines: u32,
    message_lines: u32,
    label_widths: Vec<f32>,
) -> AlertLayout {
    let width = if width.is_finite() { width.max(0.0) } else { 0.0 };
    let height = if height.is_finite() { height.max(0.0) } else { 0.0 };
    // the lines' middles from the card's top
    let title: Vec<f32> = (0..title_lines).map(|i| ALERT_TITLE_MID + i as f32 * ALERT_TITLE_LINE).collect();
    let first = title.last().map_or(ALERT_TITLE_MID, |m| m + ALERT_MESSAGE_GAP);
    let message: Vec<f32> = (0..message_lines).map(|i| first + i as f32 * ALERT_MESSAGE_LINE).collect();
    let buttons_top = message.last().or(title.last()).map_or(ALERT_INSET, |m| m + ALERT_BUTTONS_GAP);
    // two side by side while each label fits its half; else (or more) one under another
    let n = label_widths.len();
    let half = (ALERT_WIDTH - 2.0 * ALERT_INSET - ALERT_BUTTON_GAP) / 2.0;
    let fits = |w: &f32| !w.is_finite() || *w <= half - 2.0 * ALERT_LABEL_ROOM;
    let side_by_side = n == 2 && label_widths.iter().all(fits);
    let full = ALERT_WIDTH - 2.0 * ALERT_INSET;
    let places: Vec<Bounds> = if side_by_side {
        (0..2)
            .map(|i| Bounds {
                x: ALERT_INSET + i as f32 * (half + ALERT_BUTTON_GAP),
                y: buttons_top,
                width: half,
                height: ALERT_BUTTON_HEIGHT,
            })
            .collect()
    } else {
        (0..n)
            .map(|i| Bounds {
                x: ALERT_INSET,
                y: buttons_top + i as f32 * (ALERT_BUTTON_HEIGHT + ALERT_BUTTON_GAP),
                width: full,
                height: ALERT_BUTTON_HEIGHT,
            })
            .collect()
    };
    let rows = if side_by_side { 1 } else { n };
    let buttons_height = rows as f32 * ALERT_BUTTON_HEIGHT + rows.saturating_sub(1) as f32 * ALERT_BUTTON_GAP;
    let card_height = buttons_top + buttons_height + ALERT_INSET;
    // a little above the middle, kept off the screen's edges; from the top when too tall
    let left = (width - ALERT_WIDTH) / 2.0;
    let centred = (height - card_height) / 2.0 - ALERT_RAISE;
    let top = if card_height + 2.0 * ALERT_MARGIN > height {
        ALERT_MARGIN
    } else {
        centred.clamp(ALERT_MARGIN, height - ALERT_MARGIN - card_height)
    };
    AlertLayout {
        card: Bounds { x: left, y: top, width: ALERT_WIDTH, height: card_height },
        text_x: left + ALERT_TEXT_X,
        title_mids: title.iter().map(|m| top + m).collect(),
        message_mids: message.iter().map(|m| top + m).collect(),
        buttons: places.iter().map(|b| Bounds { x: left + b.x, y: top + b.y, ..*b }).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_two_line_alert_sits_as_measured() {
        // the reference's portrait screen, a one-line title, a two-line message and two buttons:
        // the card x 212–532, y 468–640; the title's capitals' middle at 500, the message's at
        // 526.75 and 546.75; the buttons 140 × 48 at y 576, x 228 and 376
        let l = alert_layout(744.0, 1133.0, 1, 2, vec![32.0, 56.0]);
        assert_eq!(l.card, Bounds { x: 212.0, y: 468.0, width: 320.0, height: 172.0 });
        assert_eq!(l.text_x, 242.0);
        assert_eq!(l.title_mids, [500.0]);
        assert_eq!(l.message_mids, [526.75, 546.75]);
        assert_eq!(
            l.buttons,
            [
                Bounds { x: 228.0, y: 576.0, width: 140.0, height: 48.0 },
                Bounds { x: 376.0, y: 576.0, width: 140.0, height: 48.0 },
            ]
        );
        // the text wraps 260 wide, the card's corners 34
        assert_eq!((alert_sizes().text_width, alert_sizes().radius), (260.0, 34.0));
    }

    #[test]
    fn every_line_of_a_long_message_stays_above_the_buttons() {
        // the projects screen's Delete alert wraps to three lines: the card grows 20 a line and
        // the buttons go down with it, the last line's bottom (its middle and half a line) 19.25
        // above them
        for lines in 1..=8 {
            let l = alert_layout(744.0, 1133.0, 1, lines, vec![50.0, 50.0]);
            let last = *l.message_mids.last().unwrap();
            let buttons = l.buttons[0].y;
            assert_eq!(l.card.height, 152.0 + 20.0 * (lines - 1) as f32);
            assert!((buttons - (last + ALERT_MESSAGE_LINE / 2.0) - 19.25).abs() < 1e-4, "{lines}: {buttons} {last}");
            assert_eq!(l.buttons[0].bottom() + ALERT_INSET, l.card.bottom());
        }
        // on the Legion's portrait screen (640 × 1024) the three-line one: 192 tall from y 403.5
        let l = alert_layout(640.0, 1024.0, 1, 3, vec![50.0, 50.0]);
        assert_eq!((l.card.x, l.card.y, l.card.height), (160.0, 403.5, 192.0));
    }

    #[test]
    fn buttons_stack_when_three_or_too_wide() {
        // three: one under another, 288 wide, 8 apart
        let l = alert_layout(744.0, 1133.0, 1, 0, vec![40.0, 60.0, 50.0]);
        let ys: Vec<f32> = l.buttons.iter().map(|b| b.y - l.card.y).collect();
        assert_eq!(ys, [61.25, 117.25, 173.25]);
        assert!(l.buttons.iter().all(|b| b.width == 288.0 && b.x == 228.0));
        assert_eq!(l.card.height, 61.25 + 3.0 * 48.0 + 16.0 + 16.0);
        // two whose label is wider than its capsule less 12 each end: stacked too
        assert_eq!(alert_layout(744.0, 1133.0, 1, 1, vec![40.0, 116.0]).buttons[1].x, 376.0);
        assert_eq!(alert_layout(744.0, 1133.0, 1, 1, vec![40.0, 117.0]).buttons[1].x, 228.0);
        // one: the whole width
        assert_eq!(alert_layout(744.0, 1133.0, 1, 1, vec![20.0]).buttons[0].width, 288.0);
    }

    #[test]
    fn a_title_alone_or_a_tall_alert_still_fits() {
        // no message: the buttons 29.25 under the title's middle
        let l = alert_layout(744.0, 1133.0, 1, 0, vec![30.0, 30.0]);
        assert_eq!(l.buttons[0].y - l.card.y, 61.25);
        // a two-line title: its lines 22 apart, the message after the second
        let l = alert_layout(744.0, 1133.0, 2, 1, vec![30.0, 30.0]);
        assert_eq!(l.title_mids.iter().map(|m| m - l.card.y).collect::<Vec<_>>(), [32.0, 54.0]);
        assert_eq!(l.message_mids[0] - l.card.y, 80.75);
        // taller than the screen: from 20 down, never above it
        let l = alert_layout(744.0, 400.0, 1, 30, vec![30.0, 30.0]);
        assert_eq!(l.card.y, 20.0);
        let l = alert_layout(f32::NAN, -5.0, 0, 0, vec![]);
        assert!(l.card.y.is_finite() && l.card.x.is_finite());
    }
}
