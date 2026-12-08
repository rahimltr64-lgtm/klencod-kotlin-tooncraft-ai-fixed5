//! The colour picker's look and its pickers' arithmetic, as both interfaces draw them: the
//! popover's sizes and places (interface units from the popover's top left; text placed by the
//! middle of its capitals, `*_mid`), the wheel (the hue ring round the saturation and brightness
//! triangle: where each part is, what a touch on it picks), and the Values tab's
//! sliders (what each shows and what moving it gives).

use std::f32::consts::PI;

use tooncraft_engine::colour::Rgba;

/// The popover, its tab bar (five tabs of 80) and the swatches (centres, radius 20; the
/// secondary behind, 26 to the right).
pub const POPOVER_WIDTH: f32 = 400.0;
/// The colour popover's card stands this far from the middle of the button it opens from (its
/// arrow, [`POPOVER_ARROW_DEPTH`] deep, in the gap), on the button's left; on its right when there
/// isn't room on the left (left-handed, the button is at the screen's left edge), as a popover
/// takes the side it shows most on; its top [`POPOVER_RAISE`] above the button's middle.
pub const POPOVER_OFFSET: f32 = 49.0;
pub const POPOVER_ARROW_DEPTH: f32 = 13.0;
pub const POPOVER_RAISE: f32 = 15.5;
/// The screen's margin a popover keeps.
pub const POPOVER_MARGIN: f32 = 10.0;

/// Where the colour popover goes for a button whose middle is at `anchor_x` on a screen
/// `screen_width` wide: its card's left, and whether its arrow points right (the card left of the
/// button) or left (the card right of it).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct PopoverSide {
    pub left: f32,
    pub arrow_right: bool,
}

#[uniffi::export]
pub fn colour_popover_side(anchor_x: f32, screen_width: f32) -> PopoverSide {
    let before = anchor_x - POPOVER_OFFSET - POPOVER_WIDTH;
    let after = anchor_x + POPOVER_OFFSET;
    // the side it shows more of (the left when equal), as a popover picks its arrow
    let shown = |left: f32| (left + POPOVER_WIDTH).min(screen_width - POPOVER_MARGIN) - left.max(POPOVER_MARGIN);
    if shown(before) >= shown(after) || !screen_width.is_finite() {
        PopoverSide { left: before, arrow_right: true }
    } else {
        PopoverSide { left: after, arrow_right: false }
    }
}
pub const POPOVER_HEIGHT: f32 = 718.0;

/// How large the colour popover is drawn on a screen `height` tall: whole (1) while it fits with 10
/// above and below; on a shorter screen (a phone on its side) smaller, so that its pages, tabs and
/// palettes all stay in reach; at the least half.
#[uniffi::export]
pub fn colour_popover_fit(height: f32) -> f32 {
    if !height.is_finite() {
        return 1.0;
    }
    ((height - 2.0 * POPOVER_MARGIN) / POPOVER_HEIGHT).clamp(0.5, 1.0)
}
pub const TAB_BAR: f32 = 50.0;
pub const TAB_WIDTH: f32 = 80.0;
/// The tab's icon (a 30 box centred this far below the bar's top), its label's middle and size;
/// the chosen one in the theme's `panel_title`, the others in its `tab_text`.
pub const TAB_ICON: f32 = 30.0;
pub const TAB_ICON_MID: f32 = 15.5;
pub const TAB_LABEL_MID: f32 = 40.5;
pub const TAB_LABEL_SIZE: f32 = 10.4;
pub const SWATCH_X: f32 = 30.0;
pub const SWATCH_Y: f32 = 30.5;
pub const SWATCH_RADIUS: f32 = 20.0;
pub const SWATCH_GAP: f32 = 26.0;
/// The content's left, width and top.
pub const LEFT: f32 = 10.0;
pub const WIDTH: f32 = 380.0;
pub const TOP: f32 = 64.5;

/// Classic: the saturation and brightness square (corners 3), the hue bar under it (round ends).
pub const SQUARE_HEIGHT: f32 = 316.0;
pub const SQUARE_RADIUS: f32 = 3.0;
pub const HUE_BAR_TOP: f32 = 395.5;
/// Every track's height (round ends), and the knobs on them and on the square: discs filled with
/// the colour they stand on, a white ring round them.
pub const TRACK: f32 = 20.0;
pub const KNOB_RADIUS: f32 = 10.0;
pub const KNOB_RING: f32 = 2.0;

/// The recent colours (Classic and Wheel) and the current palette (Classic, Wheel and Values):
/// their titles' middles (15 on the reference, in the theme's `secondary_label`), the recent strip
/// and the palette's grid of 38 square cells, corners 3; an empty slot's colour (both themes').
pub const TITLE_SIZE: f32 = 14.6;
pub const RECENT_MID: f32 = 442.75;
pub const RECENT_TOP: f32 = 464.5;
pub const RECENT_HEIGHT: f32 = 37.0;
pub const PALETTE_MID: f32 = 525.75;
pub const PALETTE_TOP: f32 = 547.5;
pub const CELL: f32 = 38.0;
pub const GRID_RADIUS: f32 = 3.0;
pub const EMPTY_SLOT: u32 = 0x333333;

/// Wheel: the wheel's box (left, top, side); the ring's width as a share of the side.
pub const WHEEL_LEFT: f32 = 30.0;
pub const WHEEL_SIDE: f32 = 340.0;
pub const RING_SHARE: f32 = 0.0925;
/// The triangle's knob (radius; the ring's knob is as wide as the ring).
pub const TRIANGLE_KNOB: f32 = 10.0;

/// Values: each slider's label middle and its track's top, label and value (15 on the reference;
/// smaller here, where the interface font runs wider; the label in the theme's `tab_text`, the
/// value in its `text`); the hexadecimal field (top, height, corners 8, edge 1; its caption's left
/// inset and the value's right inset; filled in the theme's `row`, edged in its `field_border`, the
/// caption in its `menu_label`).
pub const VALUE_LABEL_MID: [f32; 6] = [76.5, 128.5, 180.0, 320.75, 372.0, 424.0];
pub const VALUE_TRACK_TOP: [f32; 6] = [90.5, 142.5, 194.0, 334.5, 386.5, 438.0];
pub const VALUE_TEXT_SIZE: f32 = 13.8;
pub const HEX_TOP: f32 = 248.0;
pub const HEX_HEIGHT: f32 = 32.0;
pub const HEX_RADIUS: f32 = 8.0;
pub const HEX_INSET: f32 = 7.5;
pub const HEX_VALUE_INSET: f32 = 6.0;

/// Palettes: the list (from the content's top, clipped from `LIST_CLIP_TOP` to the tab bar's
/// top less 7), a palette every 166, its title's middle and the grid's top within it, the "more"
/// button (60 × 22 at the right, three rings 9 across every 15), the current palette's
/// ring (2 wide, 3 out from the grid, corners 5, in the theme's `accent1`), the add button (50
/// square, 5 from the top and 10 from the right; its cross 17 long).
pub const LIST_CLIP_TOP: f32 = 44.0;
pub const LIST_CLIP_BOTTOM: f32 = 57.0;
pub const PALETTE_PITCH: f32 = 166.0;
pub const PALETTE_CELL_HEIGHT: f32 = 148.0;
pub const PALETTE_TITLE_MID: f32 = 12.25;
pub const PALETTE_GRID_TOP: f32 = 34.0;
pub const MORE_WIDTH: f32 = 60.0;
pub const MORE_HEIGHT: f32 = 22.0;
pub const MORE_RING: f32 = 3.9;
pub const MORE_RING_WIDTH: f32 = 1.2;
pub const MORE_RING_GAP: f32 = 15.0;
pub const CURRENT_RING: f32 = 2.0;
pub const CURRENT_GAP: f32 = 3.0;
pub const CURRENT_RADIUS: f32 = 5.0;
pub const ADD_SIZE: f32 = 50.0;
pub const ADD_TOP: f32 = 5.0;
pub const ADD_RIGHT: f32 = 10.0;
pub const ADD_CROSS: f32 = 17.0;

/// The palette menu: width, rows, padding above and below, the icon's middle and the label's left
/// from the menu's left, the label's size (17 on the reference); the arrow's length (pointing right
/// at the "more" button).
pub const MENU_WIDTH: f32 = 200.0;
pub const MENU_ROW: f32 = 44.0;
pub const MENU_PAD: f32 = 8.0;
pub const MENU_ICON_X: f32 = 30.0;
pub const MENU_LABEL_X: f32 = 58.0;
pub const MENU_LABEL_SIZE: f32 = 15.4;
/// The menu's icons: our 50-unit shapes drawn in a box this wide.
pub const MENU_ICON: f32 = 44.0;
pub const MENU_ARROW: f32 = 12.0;

/// While the gradient slider shows (at the content's top, 26 tall), the page under it gives up
/// this much: Classic's square and the wheel that much smaller and lower (the wheel kept in the
/// middle), Values' rows lower by a share of it, less the lower they sit ([`values_shift`]).
pub const GRADIENT_SHIFT: f32 = 36.0;
/// Where the Values page ends (the last track's bottom).
const VALUES_END: f32 = 458.0;

/// The opacity slider (shown while the colour edited takes an alpha, on every page but Palettes;
/// 26 tall, its 20 tall track in the middle) and the gap above it take this much at the foot of
/// the page above: Classic's square and the wheel that much smaller (the wheel kept in the
/// middle), the floating Values page's parts higher by a share of it, more the lower they sit
/// ([`colour_values_at`]). On the popover's Values page it sits in the room between the sliders
/// and the current palette.
pub const OPACITY_ROOM: f32 = GRADIENT_SHIFT;
/// The checker under the opacity slider's track (round ends, as every track): squares this wide,
/// white ones at this strength between clear ones.
pub const CHECKER: f32 = 5.0;
pub const CHECKER_ALPHA: f32 = 0.2;

/// The opacity slider's track's top (from the card's top) on page `tab` of the picker as laid out
/// (`floating`): where Classic's hue bar is without it (the page's foot it takes), or on the
/// popover's Values page halfway between the sliders' end and the current palette's title.
#[uniffi::export]
pub fn colour_opacity_top(floating: bool, tab: ColourTab) -> f32 {
    if tab == ColourTab::Values && !floating {
        return (VALUES_END + PALETTE_MID - PALETTE_TITLE_MID - TRACK) / 2.0;
    }
    colour_sizes_for(floating).hue_bar_top
}

/// Where a part of the Values page at `y` (from the card's top, as laid out with neither slider)
/// goes while the gradient slider (`gradient`) and the opacity slider (`opacity`) show.
#[uniffi::export]
pub fn colour_values_at(floating: bool, gradient: bool, opacity: bool, y: f32) -> f32 {
    let end = if floating { compact_values().end } else { VALUES_END };
    let mut at = y;
    if gradient {
        at += shift_before(y, end);
    }
    // the floating page gives up the opacity slider's room at its foot (the popover's has room)
    if opacity && floating && y.is_finite() {
        at -= OPACITY_ROOM * ((y - TOP) / (end - TOP)).clamp(0.0, 1.0);
    }
    at
}

/// How far a part of the Values page at `y` (from the popover's top) moves down while the
/// gradient slider shows: all of [`GRADIENT_SHIFT`] at the content's top, nothing at the page's end.
#[uniffi::export]
pub fn values_shift(y: f32) -> f32 {
    shift_before(y, VALUES_END)
}

/// [`values_shift`] for the picker as it is laid out (`floating`: the floating panel's Values page,
/// which ends higher).
#[uniffi::export]
pub fn colour_values_shift(floating: bool, y: f32) -> f32 {
    shift_before(y, if floating { compact_values().end } else { VALUES_END })
}

fn shift_before(y: f32, end: f32) -> f32 {
    let k = if y.is_finite() { ((end - y) / (end - TOP)).clamp(0.0, 1.0) } else { 0.0 };
    GRADIENT_SHIFT * k
}

// ---- the floating panel ----

/// The colour picker dragged off its button by its top floats as a panel of its own, this wide and
/// tall: no arrow, its own place, a close button at its top right; it stays while the canvas is
/// drawn on (a press outside it goes to what lies there) until it is closed or the colour button
/// is tapped again.
pub const FLOATING_WIDTH: f32 = 300.0;
pub const FLOATING_HEIGHT: f32 = 400.0;
/// The grabber at the card's top middle (both as a popover and floating): its size, top and
/// corners.
pub const GRABBER_WIDTH: f32 = 40.0;
pub const GRABBER_HEIGHT: f32 = 6.0;
pub const GRABBER_TOP: f32 = 6.5;
pub const GRABBER_RADIUS: f32 = 3.0;
/// Where a drag that floats (or moves) the card may start: no lower than this from its top and no
/// further than this either side of its middle.
pub const GRAB_ZONE_DEPTH: f32 = 30.0;
pub const GRAB_ZONE_HALF: f32 = 100.0;
/// How far a press in the grab zone moves before the card follows it.
pub const GRAB_SLOP: f32 = 4.0;
/// The floating panel's close button: its side, its right edge in from the card's and its middle
/// below the card's top.
pub const CLOSE_SIZE: f32 = 20.0;
pub const CLOSE_RIGHT: f32 = 12.0;
pub const CLOSE_MID: f32 = 30.0;
/// The Values page on the floating panel: one group of sliders at a time (Hue, Saturation and
/// Brightness, or Red, Green and Blue) under a two-way switch (`HSB | RGB`, this tall), then the
/// hexadecimal field, spread evenly between margins this deep at the content's top and bottom.
pub const SELECTOR_HEIGHT: f32 = 32.0;
pub const COMPACT_MARGIN: f32 = 8.0;
/// The switch's labels, in order (the first, HSB, chosen at first).
pub const SELECTOR_LABELS: [&str; 2] = ["HSB", "RGB"];

/// The floating Values page's places, from the card's top: the switch's top, each shown slider's
/// label middle and track top, the hexadecimal field's top, and where the page ends (its last
/// track's bottom).
struct CompactValues {
    selector_top: f32,
    label_mid: [f32; 3],
    track_top: [f32; 3],
    hex_top: f32,
    end: f32,
}

fn compact_values() -> CompactValues {
    // a group of three sliders as the popover lays its first three, from its first label's top
    let [l0, l1, l2, ..] = VALUE_LABEL_MID;
    let [t0, t1, t2, ..] = VALUE_TRACK_TOP;
    let group = t2 + TRACK - TOP;
    // the content between the swatches and the tab bar, less the margins
    let (top, bottom) = (TOP + COMPACT_MARGIN, FLOATING_HEIGHT - LIST_CLIP_BOTTOM - COMPACT_MARGIN);
    let gap = ((bottom - top - SELECTOR_HEIGHT - group - HEX_HEIGHT) / 2.0).max(0.0);
    let group_top = top + SELECTOR_HEIGHT + gap;
    let at = |y: f32| group_top + (y - TOP);
    CompactValues {
        selector_top: top,
        label_mid: [at(l0), at(l1), at(l2)],
        track_top: [at(t0), at(t1), at(t2)],
        hex_top: group_top + group + gap,
        end: group_top + group,
    }
}

/// A floating panel's place on the screen and its size (interface units).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct PanelFrame {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

/// The colour picker's card as a panel: whether it floats and where, and a drag on its top under
/// way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Panel {
    /// Its top left on the screen while it floats (as last dragged: perhaps past the screen's
    /// edge while a drag goes on; kept inside once it ends).
    origin: Option<(f32, f32)>,
    drag: Option<PanelDrag>,
}

/// A press on the card's grab zone: where it went down on the screen, the card's top left then,
/// and whether it has moved far enough to carry the card.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PanelDrag {
    start: (f32, f32),
    card: (f32, f32),
    moving: bool,
}

impl Panel {
    /// Whether the card floats.
    pub fn floating(&self) -> bool {
        self.origin.is_some()
    }

    /// A press on the card, whose top left is at `card` on a screen `screen` big, at `at` (screen
    /// units): going down in the grab zone (the top [`GRAB_ZONE_DEPTH`] of the card, within
    /// [`GRAB_ZONE_HALF`] of its middle) it takes the press; once it has moved [`GRAB_SLOP`] the
    /// card floats, if it didn't, and follows it, kept inside the screen when it lifts. Returns
    /// whether the press is the panel's (a press elsewhere on the card is the card's controls').
    pub fn press(&mut self, phase: crate::Phase, at: (f32, f32), card: (f32, f32), screen: (f32, f32)) -> bool {
        use crate::Phase;
        let finite = at.0.is_finite() && at.1.is_finite() && card.0.is_finite() && card.1.is_finite();
        match phase {
            Phase::Down => {
                let width = if self.floating() { FLOATING_WIDTH } else { POPOVER_WIDTH };
                let (x, y) = (at.0 - card.0, at.1 - card.1);
                let grab = finite && (0.0..=GRAB_ZONE_DEPTH).contains(&y) && (x - width / 2.0).abs() <= GRAB_ZONE_HALF;
                self.drag = grab.then_some(PanelDrag { start: at, card, moving: false });
                grab
            }
            Phase::Move | Phase::Up | Phase::Cancel => {
                let Some(mut d) = self.drag else { return false };
                if finite {
                    let (dx, dy) = (at.0 - d.start.0, at.1 - d.start.1);
                    if !d.moving && dx.hypot(dy) >= GRAB_SLOP {
                        d.moving = true;
                    }
                    if d.moving {
                        self.origin = Some((d.card.0 + dx, d.card.1 + dy));
                    }
                }
                if matches!(phase, Phase::Up | Phase::Cancel) {
                    self.drag = None;
                    // once let go, kept where it shows
                    if let Some(f) = self.frame(screen) {
                        self.origin = Some((f.left, f.top));
                    }
                } else {
                    self.drag = Some(d);
                }
                true
            }
        }
    }

    /// Where the floating card shows on a screen `screen` big: its place, moved inside the screen
    /// less [`POPOVER_MARGIN`] all round (its top left kept on the screen when the screen is
    /// smaller than it); none while it doesn't float.
    pub fn frame(&self, screen: (f32, f32)) -> Option<PanelFrame> {
        let (x, y) = self.origin?;
        let inside = |v: f32, size: f32, room: f32| {
            let room = if room.is_finite() { room } else { f32::MAX };
            let most = (room - POPOVER_MARGIN - size).max(POPOVER_MARGIN);
            if v.is_finite() { v.clamp(POPOVER_MARGIN, most) } else { POPOVER_MARGIN }
        };
        Some(PanelFrame {
            left: inside(x, FLOATING_WIDTH, screen.0),
            top: inside(y, FLOATING_HEIGHT, screen.1),
            width: FLOATING_WIDTH,
            height: FLOATING_HEIGHT,
        })
    }

    /// Closed: it no longer floats, and a press under way ends.
    pub fn close(&mut self) {
        *self = Panel::default();
    }
}

/// The sizes above, for an interface that can't read constants.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ColourSizes {
    pub popover_width: f32,
    pub popover_height: f32,
    pub tab_bar: f32,
    pub tab_width: f32,
    pub tab_icon: f32,
    pub tab_icon_mid: f32,
    pub tab_label_mid: f32,
    pub tab_label_size: f32,
    pub swatch_x: f32,
    pub swatch_y: f32,
    pub swatch_radius: f32,
    pub swatch_gap: f32,
    pub left: f32,
    pub width: f32,
    pub top: f32,
    pub square_height: f32,
    pub square_radius: f32,
    pub hue_bar_top: f32,
    pub track: f32,
    pub knob_radius: f32,
    pub knob_ring: f32,
    pub title_size: f32,
    pub recent_mid: f32,
    pub recent_top: f32,
    pub recent_height: f32,
    pub palette_mid: f32,
    pub palette_top: f32,
    pub cell: f32,
    pub grid_radius: f32,
    pub empty_slot: u32,
    pub wheel_left: f32,
    pub wheel_side: f32,
    pub value_label_mid: Vec<f32>,
    pub value_track_top: Vec<f32>,
    pub value_text_size: f32,
    pub hex_top: f32,
    pub hex_height: f32,
    pub hex_radius: f32,
    pub hex_inset: f32,
    pub hex_value_inset: f32,
    pub list_clip_top: f32,
    pub list_clip_bottom: f32,
    pub palette_pitch: f32,
    pub palette_cell_height: f32,
    pub palette_title_mid: f32,
    pub palette_grid_top: f32,
    pub more_width: f32,
    pub more_height: f32,
    pub more_ring: f32,
    pub more_ring_width: f32,
    pub more_ring_gap: f32,
    pub current_ring: f32,
    pub current_gap: f32,
    pub current_radius: f32,
    pub add_size: f32,
    pub add_top: f32,
    pub add_right: f32,
    pub add_cross: f32,
    pub menu_width: f32,
    pub menu_row: f32,
    pub menu_pad: f32,
    pub menu_icon_x: f32,
    pub menu_label_x: f32,
    pub menu_label_size: f32,
    pub menu_icon: f32,
    pub menu_arrow: f32,
    pub gradient_shift: f32,
    pub opacity_room: f32,
    pub checker: f32,
    pub checker_alpha: f32,
    /// The layout of the floating panel ([`colour_sizes_for`]).
    pub floating: bool,
    /// Whether the recent colours and the current palette show under the first pages (as a
    /// popover; the floating panel has no room for them).
    pub lists: bool,
    /// The gradient kind buttons' box (Solid, Linear, Radial: a path layer's colours): its left and
    /// top in the card.
    pub kind_left: f32,
    pub kind_top: f32,
    pub grabber_left: f32,
    pub grabber_top: f32,
    pub grabber_width: f32,
    pub grabber_height: f32,
    pub grabber_radius: f32,
    /// The close button (floating only): its left, top and side.
    pub close_left: f32,
    pub close_top: f32,
    pub close_size: f32,
    /// The Values switch's top and height (floating only).
    pub selector_top: f32,
    pub selector_height: f32,
}

#[uniffi::export]
pub fn colour_sizes() -> ColourSizes {
    colour_sizes_for(false)
}

/// The sizes of the picker as a popover (400 × 718), or (`floating`) as a floating panel (300 ×
/// 400): there the content is 280 wide (the pickers made to fit between the swatches and the tab
/// bar by the popover's rules: the square and the wheel as tall as there is room, the palette's 10
/// columns of cells as wide as fit, five tabs of 60), no recent colours or current palette under
/// the pages, the Values page one group of sliders at a time, the gradient kind buttons in the
/// middle and the add button clear of the close button.
#[uniffi::export]
pub fn colour_sizes_for(floating: bool) -> ColourSizes {
    let z = popover_sizes();
    if !floating {
        return z;
    }
    let (w, h) = (FLOATING_WIDTH, FLOATING_HEIGHT);
    let width = w - 2.0 * LEFT;
    // the content between the swatches and the tab bar, each page given all of it
    let room = h - LIST_CLIP_BOTTOM - TOP;
    // Classic: the square gives up what the popover's picker is taller by; its hue bar stays the
    // same distance under it
    let picker = HUE_BAR_TOP + TRACK + CLASSIC_BOTTOM - TOP;
    let square = SQUARE_HEIGHT - (picker - room);
    // Wheel: as tall as there is room (no wider than the content), the same margin round it
    let wheel = room.min(w) - (WHEEL_BOX - WHEEL_SIDE);
    let cell = (width / 10.0).floor();
    let values = compact_values();
    ColourSizes {
        popover_width: w,
        popover_height: h,
        tab_width: w / ColourTab::ALL.len() as f32,
        width,
        square_height: square,
        hue_bar_top: TOP + square + (HUE_BAR_TOP - TOP - SQUARE_HEIGHT),
        wheel_left: (w - wheel) / 2.0,
        wheel_side: wheel,
        value_label_mid: values.label_mid.to_vec(),
        value_track_top: values.track_top.to_vec(),
        hex_top: values.hex_top,
        cell,
        palette_cell_height: PALETTE_GRID_TOP + 3.0 * cell,
        palette_pitch: PALETTE_PITCH - 3.0 * (CELL - cell),
        add_right: CLOSE_RIGHT + CLOSE_SIZE + 2.0,
        floating: true,
        lists: false,
        kind_left: (w - KIND_BOX) / 2.0,
        kind_top: FLOATING_KIND_TOP,
        grabber_left: (w - GRABBER_WIDTH) / 2.0,
        close_left: w - CLOSE_RIGHT - CLOSE_SIZE,
        close_top: CLOSE_MID - CLOSE_SIZE / 2.0,
        close_size: CLOSE_SIZE,
        selector_top: values.selector_top,
        selector_height: SELECTOR_HEIGHT,
        ..z
    }
}

/// Classic's picker ends this far under its hue bar (the popover's: 362 tall from the content's
/// top).
const CLASSIC_BOTTOM: f32 = 11.0;
/// The wheel's box (the wheel 7 in from it all round).
const WHEEL_BOX: f32 = 354.0;
/// The gradient kind buttons' box: three of [`crate::editor::gradients::KIND_BUTTON`] every
/// [`crate::editor::gradients::KIND_PITCH`]; on the floating panel in the middle, this far down.
const KIND_BOX: f32 = 110.0;
const FLOATING_KIND_TOP: f32 = 22.0;

fn popover_sizes() -> ColourSizes {
    ColourSizes {
        popover_width: POPOVER_WIDTH,
        popover_height: POPOVER_HEIGHT,
        tab_bar: TAB_BAR,
        tab_width: TAB_WIDTH,
        tab_icon: TAB_ICON,
        tab_icon_mid: TAB_ICON_MID,
        tab_label_mid: TAB_LABEL_MID,
        tab_label_size: TAB_LABEL_SIZE,
        swatch_x: SWATCH_X,
        swatch_y: SWATCH_Y,
        swatch_radius: SWATCH_RADIUS,
        swatch_gap: SWATCH_GAP,
        left: LEFT,
        width: WIDTH,
        top: TOP,
        square_height: SQUARE_HEIGHT,
        square_radius: SQUARE_RADIUS,
        hue_bar_top: HUE_BAR_TOP,
        track: TRACK,
        knob_radius: KNOB_RADIUS,
        knob_ring: KNOB_RING,
        title_size: TITLE_SIZE,
        recent_mid: RECENT_MID,
        recent_top: RECENT_TOP,
        recent_height: RECENT_HEIGHT,
        palette_mid: PALETTE_MID,
        palette_top: PALETTE_TOP,
        cell: CELL,
        grid_radius: GRID_RADIUS,
        empty_slot: EMPTY_SLOT,
        wheel_left: WHEEL_LEFT,
        wheel_side: WHEEL_SIDE,
        value_label_mid: VALUE_LABEL_MID.to_vec(),
        value_track_top: VALUE_TRACK_TOP.to_vec(),
        value_text_size: VALUE_TEXT_SIZE,
        hex_top: HEX_TOP,
        hex_height: HEX_HEIGHT,
        hex_radius: HEX_RADIUS,
        hex_inset: HEX_INSET,
        hex_value_inset: HEX_VALUE_INSET,
        list_clip_top: LIST_CLIP_TOP,
        list_clip_bottom: LIST_CLIP_BOTTOM,
        palette_pitch: PALETTE_PITCH,
        palette_cell_height: PALETTE_CELL_HEIGHT,
        palette_title_mid: PALETTE_TITLE_MID,
        palette_grid_top: PALETTE_GRID_TOP,
        more_width: MORE_WIDTH,
        more_height: MORE_HEIGHT,
        more_ring: MORE_RING,
        more_ring_width: MORE_RING_WIDTH,
        more_ring_gap: MORE_RING_GAP,
        current_ring: CURRENT_RING,
        current_gap: CURRENT_GAP,
        current_radius: CURRENT_RADIUS,
        add_size: ADD_SIZE,
        add_top: ADD_TOP,
        add_right: ADD_RIGHT,
        add_cross: ADD_CROSS,
        menu_width: MENU_WIDTH,
        menu_row: MENU_ROW,
        menu_pad: MENU_PAD,
        menu_icon_x: MENU_ICON_X,
        menu_label_x: MENU_LABEL_X,
        menu_label_size: MENU_LABEL_SIZE,
        menu_icon: MENU_ICON,
        menu_arrow: MENU_ARROW,
        gradient_shift: GRADIENT_SHIFT,
        opacity_room: OPACITY_ROOM,
        checker: CHECKER,
        checker_alpha: CHECKER_ALPHA,
        floating: false,
        lists: true,
        kind_left: POPOVER_WIDTH - crate::editor::gradients::KIND_RIGHT - KIND_BOX,
        kind_top: crate::editor::gradients::KIND_TOP,
        grabber_left: (POPOVER_WIDTH - GRABBER_WIDTH) / 2.0,
        grabber_top: GRABBER_TOP,
        grabber_width: GRABBER_WIDTH,
        grabber_height: GRABBER_HEIGHT,
        grabber_radius: GRABBER_RADIUS,
        close_left: 0.0,
        close_top: 0.0,
        close_size: 0.0,
        selector_top: 0.0,
        selector_height: 0.0,
    }
}

/// The picker's tabs, in the bar's order. Pick isn't a page: it takes up the pipette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum ColourTab {
    Classic,
    Wheel,
    Values,
    Pick,
    Palettes,
}

impl ColourTab {
    pub const ALL: [ColourTab; 5] =
        [ColourTab::Classic, ColourTab::Wheel, ColourTab::Values, ColourTab::Pick, ColourTab::Palettes];

    pub fn label(self) -> &'static str {
        match self {
            ColourTab::Classic => "Classic",
            ColourTab::Wheel => "Wheel",
            ColourTab::Values => "Values",
            ColourTab::Pick => "Pick",
            ColourTab::Palettes => "Palettes",
        }
    }

    pub fn icon(self) -> crate::icons::Icon {
        use crate::icons::Icon;
        match self {
            ColourTab::Classic => Icon::ColourClassic,
            ColourTab::Wheel => Icon::ColourWheel,
            ColourTab::Values => Icon::ColourValues,
            ColourTab::Pick => Icon::Pipette,
            ColourTab::Palettes => Icon::ColourPalettes,
        }
    }

    /// The name kept in the picker's settings file.
    pub(crate) fn key(self) -> &'static str {
        match self {
            ColourTab::Classic => "classic",
            ColourTab::Wheel => "wheel",
            ColourTab::Values => "values",
            ColourTab::Pick => "pick",
            ColourTab::Palettes => "palettes",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<ColourTab> {
        ColourTab::ALL.into_iter().find(|t| t.key() == key && *t != ColourTab::Pick)
    }
}

#[uniffi::export]
pub fn colour_tabs() -> Vec<ColourTab> {
    ColourTab::ALL.to_vec()
}

#[uniffi::export]
pub fn colour_tab_label(tab: ColourTab) -> String {
    tab.label().to_owned()
}

#[uniffi::export]
pub fn colour_tab_icon(tab: ColourTab) -> crate::icons::Icon {
    tab.icon()
}

// ---- the wheel ----

/// Which part of the wheel a touch went down on, and so what it moves until it lifts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum WheelPart {
    Ring,
    Triangle,
}

/// A point in the wheel's box (interface units from its top left).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct WheelPoint {
    pub x: f32,
    pub y: f32,
}

/// The wheel for a colour, in a box `side` square: the ring's radii (round the box's middle), the
/// triangle's corners (on the ring's inside, standing still: the hue's at the right, white at the
/// top left, black at the bottom left), the knobs' middles and radii, and the colours the knobs
/// and the hue's corner are filled with.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct WheelLayout {
    pub centre: WheelPoint,
    pub outer: f32,
    pub inner: f32,
    pub hue_corner: WheelPoint,
    pub white_corner: WheelPoint,
    pub black_corner: WheelPoint,
    /// `0xRRGGBB` at full saturation and brightness.
    pub hue_colour: u32,
    pub ring_knob: WheelPoint,
    pub ring_knob_radius: f32,
    pub triangle_knob: WheelPoint,
    pub triangle_knob_radius: f32,
    /// The colour itself.
    pub colour: u32,
}

/// The wheel's geometry in a box `side` square.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub side: f32,
}

/// A third of a half turn: the triangle's angle at the black corner.
const SIXTY: f32 = PI / 3.0;

impl Wheel {
    pub fn centre(self) -> (f32, f32) {
        (self.side / 2.0, self.side / 2.0)
    }

    pub fn outer(self) -> f32 {
        self.side / 2.0
    }

    pub fn inner(self) -> f32 {
        self.outer() - RING_SHARE * self.side
    }

    /// The triangle's side.
    fn edge(self) -> f32 {
        self.inner() * 3f32.sqrt()
    }

    /// A point on a circle of `radius` round the middle at `degrees` (clockwise from the right,
    /// as the screen's y grows downward).
    fn at(self, degrees: f32, radius: f32) -> (f32, f32) {
        let (cx, cy) = self.centre();
        let a = degrees * PI / 180.0;
        (cx + radius * a.cos(), cy + radius * a.sin())
    }

    /// The triangle's corners: the hue's, white's and black's.
    pub fn corners(self) -> [(f32, f32); 3] {
        let r = self.inner();
        [self.at(0.0, r), self.at(240.0, r), self.at(120.0, r)]
    }

    /// The part a touch going down at (`x`, `y`) takes, the triangle's knob at `knob`: the knob
    /// itself goes to the triangle, the ring takes its band, and the triangle everything else.
    pub fn part_at(self, x: f32, y: f32, knob: (f32, f32)) -> WheelPart {
        let (cx, cy) = self.centre();
        let d = (x - cx).hypot(y - cy);
        if (x - knob.0).hypot(y - knob.1) <= TRIANGLE_KNOB {
            WheelPart::Triangle
        } else if (self.inner()..=self.outer()).contains(&d) {
            WheelPart::Ring
        } else {
            WheelPart::Triangle
        }
    }

    /// The hue (degrees, 0..360) of the ring's angle toward (`x`, `y`).
    pub fn hue_at(self, x: f32, y: f32) -> Option<f32> {
        let (cx, cy) = self.centre();
        let (dx, dy) = (x - cx, y - cy);
        if !(dx.is_finite() && dy.is_finite()) || (dx == 0.0 && dy == 0.0) {
            return None;
        }
        Some(dy.atan2(dx).to_degrees().rem_euclid(360.0))
    }

    /// How far it is from the black corner to the far edge (white to the hue) along a line
    /// turned `phi` from the edge up to white.
    fn reach(self, phi: f32) -> f32 {
        self.edge() * SIXTY.sin() / (2.0 * SIXTY - phi).sin()
    }

    /// Where saturation `s` and brightness `v` sit in the triangle: the line from the black corner
    /// turns from the white corner (none) to the hue's (full) with the saturation, and the
    /// brightness is the share of the way along it to the far edge.
    pub fn point(self, s: f32, v: f32) -> (f32, f32) {
        let [_, _, b] = self.corners();
        let phi = s.clamp(0.0, 1.0) * SIXTY;
        let d = v.clamp(0.0, 1.0) * self.reach(phi);
        (b.0 + d * phi.sin(), b.1 - d * phi.cos())
    }

    /// The saturation and brightness at (`x`, `y`): the inverse of `point`, a point left of the
    /// triangle or below its black corner held to them, the turn kept between the two edges and
    /// the share at most the whole way.
    pub fn saturation_brightness_at(self, x: f32, y: f32) -> Option<(f32, f32)> {
        if !(x.is_finite() && y.is_finite()) {
            return None;
        }
        let [_, _, b] = self.corners();
        let (dx, up) = ((x - b.0).max(0.0), (b.1 - y).max(0.0));
        let phi = (PI / 2.0 - up.atan2(dx)).clamp(0.0, SIXTY);
        let v = (dx.hypot(up) / self.reach(phi)).min(1.0);
        Some((phi / SIXTY, v))
    }

    /// Everything the wheel draws for a colour.
    pub fn layout(self, hue: f32, s: f32, v: f32) -> WheelLayout {
        let p = |(x, y): (f32, f32)| WheelPoint { x, y };
        let [h, w, b] = self.corners();
        let ring_width = self.outer() - self.inner();
        let (cx, cy) = self.centre();
        WheelLayout {
            centre: p((cx, cy)),
            outer: self.outer(),
            inner: self.inner(),
            hue_corner: p(h),
            white_corner: p(w),
            black_corner: p(b),
            hue_colour: Rgba::from_hsv(hue, 1.0, 1.0).rgb_hex(),
            ring_knob: p(self.at(hue, self.inner() + ring_width / 2.0)),
            ring_knob_radius: ring_width / 2.0,
            triangle_knob: p(self.point(s, v)),
            triangle_knob_radius: TRIANGLE_KNOB,
            colour: Rgba::from_hsv(hue, s, v).rgb_hex(),
        }
    }
}

// ---- Values ----

/// The Values tab's sliders, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum ValueKind {
    Red,
    Green,
    Blue,
    Hue,
    Saturation,
    Brightness,
}

impl ValueKind {
    pub const ALL: [ValueKind; 6] = [
        ValueKind::Red,
        ValueKind::Green,
        ValueKind::Blue,
        ValueKind::Hue,
        ValueKind::Saturation,
        ValueKind::Brightness,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ValueKind::Red => "Red",
            ValueKind::Green => "Green",
            ValueKind::Blue => "Blue",
            ValueKind::Hue => "Hue",
            ValueKind::Saturation => "Saturation",
            ValueKind::Brightness => "Brightness",
        }
    }
}

/// One slider as the Values tab shows it: its label, the value as written at its right, the
/// knob's place along the track (0..1), the track's colours from end to end (evenly spaced;
/// straight blends between them), and the knob's colour (the track's under it).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ValueSlider {
    pub kind: ValueKind,
    pub label: String,
    pub text: String,
    pub position: f32,
    pub stops: Vec<u32>,
    pub knob: u32,
}

/// The six sliders for the colour `rgb` (`0xRRGGBB`) and the picker's `hue`, `s`, `v`.
pub fn value_sliders(rgb: u32, hue: f32, s: f32, v: f32) -> Vec<ValueSlider> {
    let (r, g, b) = ((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
    ValueKind::ALL
        .into_iter()
        .map(|kind| {
            let (text, position, stops) = match kind {
                ValueKind::Red => (r.to_string(), r as f32 / 255.0, vec![rgb & 0x00FFFF, rgb | 0xFF0000]),
                ValueKind::Green => (g.to_string(), g as f32 / 255.0, vec![rgb & 0xFF00FF, rgb | 0x00FF00]),
                ValueKind::Blue => (b.to_string(), b as f32 / 255.0, vec![rgb & 0xFFFF00, rgb | 0x0000FF]),
                ValueKind::Hue => (
                    format!("{}°", hue.clamp(0.0, 360.0) as u32),
                    (hue / 360.0).clamp(0.0, 1.0),
                    (0..=6).map(|k| Rgba::from_hsv(k as f32 * 60.0, 1.0, 1.0).rgb_hex()).collect(),
                ),
                // the saturation track at half brightness, whatever the colour's (as measured)
                ValueKind::Saturation => (
                    percent(s),
                    s.clamp(0.0, 1.0),
                    vec![Rgba::from_hsv(hue, 0.0, 0.5).rgb_hex(), Rgba::from_hsv(hue, 1.0, 0.5).rgb_hex()],
                ),
                ValueKind::Brightness => (percent(v), v.clamp(0.0, 1.0), vec![0x000000, 0xFFFFFF]),
            };
            let knob = blend_stops(&stops, position);
            ValueSlider { kind, label: kind.label().to_owned(), text, position, stops, knob }
        })
        .collect()
}

fn percent(x: f32) -> String {
    format!("{}%", (x.clamp(0.0, 1.0) * 100.0).round() as u32)
}

/// The colour `t` (0..1) along evenly spaced `stops`, blended straight between them.
pub fn blend_stops(stops: &[u32], t: f32) -> u32 {
    let n = stops.len();
    if n < 2 {
        return stops.first().copied().unwrap_or(0);
    }
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 } * (n - 1) as f32;
    let i = (t.floor() as usize).min(n - 2);
    let f = t - i as f32;
    let (a, b) = (stops.get(i).copied().unwrap_or(0), stops.get(i + 1).copied().unwrap_or(0));
    let mix = |shift: u32| {
        let (x, y) = (((a >> shift) & 0xFF) as f32, ((b >> shift) & 0xFF) as f32);
        ((x + (y - x) * f).round() as u32).min(255) << shift
    };
    mix(16) | mix(8) | mix(0)
}

/// What moving slider `kind` to `position` (0..1) gives: the colour (`0xRRGGBB`), or the hue,
/// saturation and brightness when it is one of those.
pub enum ValueChange {
    Rgb(u32),
    Hsv(f32, f32, f32),
}

pub fn value_change(kind: ValueKind, position: f32, rgb: u32, hue: f32, s: f32, v: f32) -> Option<ValueChange> {
    if !position.is_finite() {
        return None;
    }
    let t = position.clamp(0.0, 1.0);
    let byte = (t * 255.0).round() as u32;
    Some(match kind {
        ValueKind::Red => ValueChange::Rgb((rgb & 0x00FFFF) | (byte << 16)),
        ValueKind::Green => ValueChange::Rgb((rgb & 0xFF00FF) | (byte << 8)),
        ValueKind::Blue => ValueChange::Rgb((rgb & 0xFFFF00) | byte),
        ValueKind::Hue => ValueChange::Hsv(t * 360.0, s, v),
        ValueKind::Saturation => ValueChange::Hsv(hue, t, v),
        ValueKind::Brightness => ValueChange::Hsv(hue, s, t),
    })
}

/// The knob's place (0..1) along a track `width` wide at `x` from its left: the knob's middle
/// keeps its radius inside each end.
#[uniffi::export]
pub fn track_position(x: f32, width: f32) -> f32 {
    let span = (width - 2.0 * KNOB_RADIUS).max(1.0);
    if x.is_finite() { ((x - KNOB_RADIUS) / span).clamp(0.0, 1.0) } else { 0.0 }
}

/// The knob's middle (from the track's left) for `position` along a track `width` wide.
#[uniffi::export]
pub fn track_knob_x(position: f32, width: f32) -> f32 {
    let span = (width - 2.0 * KNOB_RADIUS).max(0.0);
    KNOB_RADIUS + span * if position.is_finite() { position.clamp(0.0, 1.0) } else { 0.0 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_opacity_slider_takes_the_pages_foot_or_the_room_under_the_values() {
        // Classic and Wheel: where the hue bar is without it, the page giving up its room
        assert_eq!(colour_opacity_top(false, ColourTab::Classic), HUE_BAR_TOP);
        assert_eq!(colour_opacity_top(false, ColourTab::Wheel), HUE_BAR_TOP);
        let z = colour_sizes_for(false);
        assert!(z.hue_bar_top - OPACITY_ROOM + TRACK < HUE_BAR_TOP - 3.0);
        // the popover's Values page: between the sliders and the palette's title, nothing moved
        let top = colour_opacity_top(false, ColourTab::Values);
        assert!(top - 3.0 > VALUES_END && top + TRACK + 3.0 < PALETTE_MID - PALETTE_TITLE_MID);
        assert_eq!(colour_values_at(false, false, true, 300.0), 300.0);
        // floating: the page's parts higher, the hexadecimal field clear of the slider's box
        let f = colour_sizes_for(true);
        let top = colour_opacity_top(true, ColourTab::Values);
        assert_eq!(top, f.hue_bar_top);
        let hex = colour_values_at(true, false, true, f.hex_top);
        assert!(hex < f.hex_top && hex + f.hex_height <= top - 3.0, "{hex} {top}");
        assert_eq!(
            colour_values_at(true, false, true, f.selector_top),
            f.selector_top - OPACITY_ROOM * (COMPACT_MARGIN / (compact_values().end - TOP))
        );
        // with the gradient slider too: as before at the top
        assert_eq!(colour_values_at(true, true, false, TOP), TOP + GRADIENT_SHIFT);
    }

    use super::*;
    use crate::Phase;

    #[test]
    fn the_floating_panel_lays_every_page_out_inside_its_300_by_400() {
        // as a popover: the sizes as before, nothing of the panel's
        let pop = colour_sizes_for(false);
        assert_eq!(pop, colour_sizes());
        assert_eq!((pop.popover_width, pop.popover_height, pop.tab_width, pop.width), (400.0, 718.0, 80.0, 380.0));
        assert!(pop.lists && !pop.floating);
        assert_eq!((pop.kind_left, pop.kind_top), (280.0, 15.0));
        assert_eq!((pop.grabber_left, pop.grabber_width), (180.0, 40.0));
        let z = colour_sizes_for(true);
        assert!(z.floating && !z.lists);
        assert_eq!((z.popover_width, z.popover_height), (FLOATING_WIDTH, FLOATING_HEIGHT));
        // the content 10 in from each side; five tabs of 60 fill the bar
        assert_eq!((z.left, z.width), (10.0, 280.0));
        assert_eq!(z.tab_width * 5.0, 300.0);
        // the content runs from under the swatches to over the tab bar (with the popover's gap)
        let bottom = z.popover_height - LIST_CLIP_BOTTOM;
        assert_eq!(bottom, 343.0);
        // Classic: the square as tall as is left after the hue bar, which ends 11 over the bottom
        assert_eq!(z.square_height, 232.5);
        assert_eq!(z.hue_bar_top, z.top + z.square_height + 15.0);
        assert_eq!(z.hue_bar_top + z.track + 11.0, bottom);
        // Wheel: in the middle, as tall as the room less its margin, under the content's top
        assert_eq!(z.wheel_side, 264.5);
        assert_eq!(z.wheel_left * 2.0 + z.wheel_side, z.popover_width);
        assert!(z.top + z.wheel_side <= bottom);
        // the palette's ten columns fit the content; its cells a pitch apart
        assert_eq!(z.cell, 28.0);
        assert!(10.0 * z.cell <= z.width);
        assert_eq!(z.palette_cell_height, z.palette_grid_top + 3.0 * z.cell);
        assert_eq!(z.palette_pitch - z.palette_cell_height, pop.palette_pitch - pop.palette_cell_height);
        // the close button 12 in from the right, its middle 30 down; the add button clear of it
        assert_eq!((z.close_left, z.close_top, z.close_size), (268.0, 20.0, 20.0));
        assert!(z.popover_width - z.add_right <= z.close_left);
        // the grabber and the gradient kind buttons in the middle
        assert_eq!(z.grabber_left * 2.0 + z.grabber_width, z.popover_width);
        assert_eq!(z.kind_left * 2.0 + 110.0, z.popover_width);
        assert_eq!(z.kind_top, 22.0);
        // Values: the switch, one group of three sliders and the hexadecimal field, spread evenly
        // between margins of 8
        assert_eq!((z.selector_top, z.selector_height), (z.top + 8.0, 32.0));
        assert_eq!((z.value_label_mid.len(), z.value_track_top.len()), (3, 3));
        let selector_end = z.selector_top + z.selector_height;
        let first = z.value_label_mid[0] - 12.0;
        let last = z.value_track_top[2] + z.track;
        assert!(
            (first - selector_end - (z.hex_top - last)).abs() < 1e-4,
            "{first} {selector_end} {last} {}",
            z.hex_top
        );
        assert_eq!(z.hex_top + z.hex_height, bottom - 8.0);
        // the rows a group apart as on the popover
        for i in 0..3 {
            assert_eq!(z.value_track_top[i] - z.value_label_mid[i], pop.value_track_top[i] - pop.value_label_mid[i]);
        }
        // every page's parts lie inside the card, above the tab bar
        let bar = z.popover_height - z.tab_bar;
        for y in [z.hue_bar_top + z.track, z.top + z.wheel_side, z.hex_top + z.hex_height, last] {
            assert!(y <= bar, "{y}");
        }
        // the gradient slider's room: the floating Values page gives it up above its end only
        assert_eq!(colour_values_shift(true, z.top), GRADIENT_SHIFT);
        assert_eq!(colour_values_shift(true, last), 0.0);
        assert_eq!(colour_values_shift(false, 200.0), values_shift(200.0));
    }

    #[test]
    fn a_drag_on_the_cards_top_floats_it_and_moves_it_kept_on_the_screen() {
        let screen = (1280.0, 800.0);
        let card = (800.0, 60.0);
        let mut p = Panel::default();
        assert!(!p.floating() && p.frame(screen).is_none());
        // a press below the grab zone, or too far from the middle, is the card's controls'
        assert!(!p.press(Phase::Down, (card.0 + 200.0, card.1 + 31.0), card, screen));
        assert!(!p.press(Phase::Move, (card.0 + 300.0, card.1 + 200.0), card, screen));
        assert!(!p.floating());
        assert!(!p.press(Phase::Down, (card.0 + 99.0, card.1 + 10.0), card, screen));
        assert!(!p.press(Phase::Down, (card.0 + 301.0, card.1 + 10.0), card, screen));
        // on the grabber: taken; a move under the slop leaves it, past it the card floats and
        // follows the press from where it went down
        let down = (card.0 + 200.0, card.1 + 9.0);
        assert!(p.press(Phase::Down, down, card, screen));
        assert!(p.press(Phase::Move, (down.0 + 2.0, down.1 + 2.0), card, screen));
        assert!(!p.floating());
        assert!(p.press(Phase::Move, (down.0 - 300.0, down.1 + 150.0), card, screen));
        assert!(p.floating());
        let f = p.frame(screen).unwrap_or_else(|| panic!("floats"));
        assert_eq!((f.left, f.top, f.width, f.height), (500.0, 210.0, 300.0, 400.0));
        // past the screen's edge it shows inside it, 10 in; let go there, it stays where it shows
        assert!(p.press(Phase::Move, (down.0 + 600.0, down.1 + 900.0), card, screen));
        let f = p.frame(screen).unwrap_or_else(|| panic!("floats"));
        assert_eq!((f.left, f.top), (1280.0 - 10.0 - 300.0, 800.0 - 10.0 - 400.0));
        assert!(p.press(Phase::Up, (down.0 + 600.0, down.1 + 900.0), card, screen));
        let kept = p.frame(screen);
        // a later drag starts from where it shows (the floating card's middle is 150 across)
        let card = (970.0, 390.0);
        assert!(!p.press(Phase::Down, (card.0 + 260.0, card.1 + 5.0), card, screen));
        assert_eq!(p.frame(screen), kept);
        assert!(p.press(Phase::Down, (card.0 + 150.0, card.1 + 5.0), card, screen));
        assert!(p.press(Phase::Move, (card.0 + 100.0, card.1 - 95.0), card, screen));
        let f = p.frame(screen).unwrap_or_else(|| panic!("floats"));
        assert_eq!((f.left, f.top), (920.0, 290.0));
        assert!(p.press(Phase::Cancel, (card.0 + 100.0, card.1 - 95.0), card, screen));
        // a smaller screen (turned) keeps it inside; one smaller than the card keeps its corner on
        let f = p.frame((1000.0, 500.0)).unwrap_or_else(|| panic!("floats"));
        assert_eq!((f.left, f.top), (690.0, 90.0));
        let f = p.frame((200.0, 200.0)).unwrap_or_else(|| panic!("floats"));
        assert_eq!((f.left, f.top), (10.0, 10.0));
        // bad numbers move nothing
        assert!(p.press(Phase::Down, (1070.0, 295.0), (920.0, 290.0), screen));
        assert!(p.press(Phase::Move, (f32::NAN, 5.0), (920.0, 290.0), screen));
        assert!(p.press(Phase::Up, (f32::INFINITY, 5.0), (920.0, 290.0), screen));
        assert_eq!(p.frame(screen).map(|f| (f.left, f.top)), Some((920.0, 290.0)));
        // closed, it no longer floats
        p.close();
        assert!(!p.floating() && p.frame(screen).is_none());
    }

    #[test]
    fn the_colour_popover_is_drawn_smaller_to_fit_a_short_screen() {
        // the measured screen on its side (744) and taller: whole
        assert_eq!(colour_popover_fit(744.0), 1.0);
        assert_eq!(colour_popover_fit(738.0), 1.0);
        // a phone on its side (411 dp at 72 %: 571 across the short way): 551 of 718, so its tab bar
        // and palettes show
        assert!((colour_popover_fit(571.0) * POPOVER_HEIGHT - (571.0 - 2.0 * POPOVER_MARGIN)).abs() < 1e-3);
        assert!(colour_popover_fit(571.0) < 0.77);
        // never under half; a number that isn't one draws it whole
        assert_eq!(colour_popover_fit(100.0), 0.5);
        assert_eq!(colour_popover_fit(f32::NAN), 1.0);
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn the_colour_popover_opens_beside_its_button_on_the_side_it_shows_on() {
        // the button at the screen's right (its middle 25 in): the card left of it, as measured (its
        // right 24 short of the button's left), the arrow pointing right
        assert_eq!(colour_popover_side(1415.0, 1440.0), PopoverSide { left: 966.0, arrow_right: true });
        // left-handed, the button at the left edge: no room on its left, the card right of it (74),
        // the arrow pointing left; on a small screen too
        assert_eq!(colour_popover_side(25.0, 1440.0), PopoverSide { left: 74.0, arrow_right: false });
        assert_eq!(colour_popover_side(25.0, 640.0), PopoverSide { left: 74.0, arrow_right: false });
        // a colour well in a panel docked on the left: right of it while that shows more
        assert!(!colour_popover_side(200.0, 1440.0).arrow_right);
        // as much room each way: the left, the side wanted first
        assert!(colour_popover_side(720.0, 1440.0).arrow_right);
        // no number: the usual side
        assert!(colour_popover_side(f32::NAN, f32::NAN).arrow_right);
    }

    #[test]
    fn the_wheel_has_the_measured_ring_and_an_inscribed_triangle_standing_still() {
        let w = Wheel { side: WHEEL_SIDE };
        assert!(close(w.outer(), 170.0));
        assert!(close(w.inner(), 170.0 - 31.45));
        // the hue corner at the right, white up and black down on the left, whatever the hue
        let [h, wt, b] = w.corners();
        assert!(close(h.0, 170.0 + w.inner()) && close(h.1, 170.0));
        assert!(close(wt.0, 170.0 - w.inner() / 2.0) && wt.1 < 170.0);
        assert!(close(b.0, wt.0) && b.1 > 170.0);
        assert_eq!(w.layout(0.0, 1.0, 1.0).hue_corner, w.layout(200.0, 1.0, 1.0).hue_corner);
    }

    #[test]
    fn touches_pick_the_ring_or_the_triangle_and_map_to_colours() {
        let w = Wheel { side: WHEEL_SIDE };
        let far = (-100.0, -100.0);
        assert_eq!(w.part_at(170.0, 170.0, far), WheelPart::Triangle);
        assert_eq!(w.part_at(170.0 + 150.0, 170.0, far), WheelPart::Ring);
        // the box's corners, outside the ring, go to the triangle
        assert_eq!(w.part_at(2.0, 2.0, far), WheelPart::Triangle);
        // the triangle's knob wins over the ring under it
        let [_, _, b] = w.corners();
        assert_eq!(w.part_at(b.0 - 3.0, b.1 + 3.0, b), WheelPart::Triangle);
        assert_eq!(w.part_at(b.0 - 3.0, b.1 + 3.0, far), WheelPart::Ring);
        // the ring's angle is the hue, clockwise from the right
        assert!(close(w.hue_at(300.0, 170.0).unwrap(), 0.0));
        assert!(close(w.hue_at(170.0, 300.0).unwrap(), 90.0));
        assert!(close(w.hue_at(40.0, 170.0).unwrap(), 180.0));
        assert!(close(w.hue_at(170.0, 40.0).unwrap(), 270.0));
        assert_eq!(w.hue_at(170.0, 170.0), None);
        // the corners give the hue, white and black
        let [h, wt, b] = w.corners();
        let at = |p: (f32, f32)| w.saturation_brightness_at(p.0, p.1).unwrap();
        let (s, v) = at(h);
        assert!(close(s, 1.0) && close(v, 1.0), "{s} {v}");
        let (s, v) = at(wt);
        assert!(close(s, 0.0) && close(v, 1.0));
        assert!(close(at(b).1, 0.0));
        // the middle: half saturation, two thirds of the way to the far edge
        let (s, v) = at((170.0, 170.0));
        assert!(close(s, 0.5) && close(v, 2.0 / 3.0), "{s} {v}");
        // a point and back
        for (s0, v0) in [(0.4, 0.7), (0.0, 0.3), (1.0, 0.5), (0.9, 1.0)] {
            let (x, y) = w.point(s0, v0);
            let (s, v) = at((x, y));
            assert!(close(s, s0) && close(v, v0), "{s0} {v0}: {s} {v}");
        }
        // outside: left of the white-black edge holds to it, past the far edge the whole way
        let (s, v) = at((20.0, 170.0));
        assert!(close(s, 0.0) && close(v, 0.5), "{s} {v}");
        let (s, v) = at((400.0, 170.0));
        assert!(close(s, 1.0) && close(v, 1.0));
        assert_eq!(w.saturation_brightness_at(f32::NAN, 1.0), None);
    }

    #[test]
    fn the_layout_places_both_knobs() {
        let w = Wheel { side: WHEEL_SIDE };
        let l = w.layout(0.0, 0.0, 0.0);
        assert!(close(l.ring_knob.x, 170.0 + w.inner() + 15.725) && close(l.ring_knob.y, 170.0));
        assert!(close(l.ring_knob_radius, 15.725));
        assert!(close(l.triangle_knob.x, l.black_corner.x) && close(l.triangle_knob.y, l.black_corner.y));
        assert_eq!((l.hue_colour, l.colour), (0xFF0000, 0x000000));
        // the ring's knob goes round with the hue: at the bottom for 90 degrees
        let l = w.layout(90.0, 1.0, 1.0);
        assert!(close(l.ring_knob.x, 170.0) && l.ring_knob.y > 300.0);
        assert!(close(l.triangle_knob.x, l.hue_corner.x) && close(l.triangle_knob.y, l.hue_corner.y));
    }

    #[test]
    fn values_show_each_part_with_its_track_and_move_it() {
        let s = value_sliders(0x000000, 0.0, 0.0, 0.0);
        let text: Vec<&str> = s.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(text, ["0", "0", "0", "0°", "0%", "0%"]);
        let red = s.first().unwrap();
        assert_eq!((red.label.as_str(), red.stops.as_slice(), red.knob), ("Red", &[0x000000, 0xFF0000][..], 0x000000));
        // the saturation track at half brightness; its knob grey at none
        let sat = s.get(4).unwrap();
        assert_eq!((sat.stops.as_slice(), sat.knob), (&[0x808080, 0x800000][..], 0x808080));
        // white: the red track from cyan to white, its knob white
        let s = value_sliders(0xFFFFFF, 0.0, 0.0, 1.0);
        assert_eq!((s[0].stops.as_slice(), s[0].knob), (&[0x00FFFF, 0xFFFFFF][..], 0xFFFFFF));
        assert_eq!(s[5].text, "100%");
        // the hue written in whole degrees, cut down; the brightness track black to white
        let s = value_sliders(0x0000FF, 239.7, 1.0, 1.0);
        assert_eq!(s[3].text, "239°");
        assert_eq!(s[5].stops, [0x000000, 0xFFFFFF]);
        // moving them
        assert!(matches!(
            value_change(ValueKind::Green, 1.0, 0x102030, 0.0, 0.0, 0.0),
            Some(ValueChange::Rgb(0x10FF30))
        ));
        assert!(
            matches!(value_change(ValueKind::Hue, 0.5, 0, 0.0, 0.2, 0.3), Some(ValueChange::Hsv(h, s, v)) if close(h, 180.0) && s == 0.2 && v == 0.3)
        );
        assert!(value_change(ValueKind::Red, f32::NAN, 0, 0.0, 0.0, 0.0).is_none());
        assert_eq!(blend_stops(&[0x000000, 0xFF0000], 0.5), 0x800000);
        assert_eq!(blend_stops(&[], 0.5), 0);
        assert!(close(track_position(10.0, 380.0), 0.0) && close(track_position(370.0, 380.0), 1.0));
        assert!(close(track_knob_x(0.5, 380.0), 190.0));
    }
}
