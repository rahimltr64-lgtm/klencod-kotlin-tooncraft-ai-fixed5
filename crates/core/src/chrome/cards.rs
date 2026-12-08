//! The Properties panel's cards as both interfaces lay them out: where each card goes down the
//! panel, its header and title, and its rows' parts (a slider's label, value, track and knob; a
//! list's label, value and chevron; a switch). Sizes in points; places from a card's top left, or
//! from its right edge where a name says `_RIGHT`. A text's "middle" is the middle of its line
//! (both interfaces centre a line there; it is where the capitals' middle falls).

/// The cards' inset from the panel's sides, the first card's gap below the tabs and below the
/// panel's header when there are none (the camera's, a group of rows'), the gap between cards and
/// their corners.
pub const CARD_INSET: f32 = 7.0;
pub const CARD_TOP: f32 = 15.0;
pub const CARD_TOP_UNTABBED: f32 = 11.0;
pub const CARD_GAP: f32 = 12.0;
pub const CARD_RADIUS: f32 = 10.0;
/// A card's header: its height (a card with nothing under it, as the Effects card with no effect,
/// is this tall), its title's size, left and middle.
pub const CARD_HEADER: f32 = 38.0;
pub const CARD_TITLE: f32 = 16.3;
pub const CARD_TITLE_X: f32 = 11.0;
pub const CARD_TITLE_MIDDLE: f32 = 18.85;
/// The header's add button (the Effects card's "+"): its middle from the card's right, and the box
/// its icon is drawn in.
pub const CARD_ADD_RIGHT: f32 = 26.0;
pub const CARD_ADD_BOX: f32 = 42.0;
/// The rows' heights: a slider, most others (a list, a switch, a colour, a field), the Transform
/// card's fields, an effect in the Effects card and what that list adds under its last effect.
pub const SLIDER_ROW: f32 = 63.0;
pub const CARD_ROW: f32 = 47.0;
pub const TRANSFORM_ROW: f32 = 94.0;
pub const EFFECT_ROW: f32 = 40.0;
pub const EFFECTS_END: f32 = 4.0;
/// An effect's name's left in its row, from the card's left (the capture's 843 for a card at 790,
/// whether shown or being renamed).
pub const EFFECT_NAME_X: f32 = 52.0;
/// A row's sides: its label's left and its control's right edge, from the card's sides; the label's
/// size; the middle of a row's label and control (all but a slider's).
pub const ROW_PAD: f32 = 11.0;
pub const ROW_LABEL: f32 = 14.0;
pub const ROW_MIDDLE: f32 = 19.5;
/// A slider's row: its label's middle, its value's size and middle (the value's right edge at
/// [`ROW_PAD`]), the track's middle and thickness (from [`ROW_PAD`] to [`ROW_PAD`] from the card's
/// sides) and the knob's diameter (its middle kept half of it inside the track's ends).
pub const SLIDER_LABEL_MIDDLE: f32 = 18.0;
pub const SLIDER_VALUE: f32 = 14.0;
pub const SLIDER_VALUE_MIDDLE: f32 = 16.0;
pub const SLIDER_TRACK_MIDDLE: f32 = 39.5;
pub const SLIDER_TRACK: f32 = 4.0;
pub const SLIDER_KNOB: f32 = 12.0;
/// A list's row (Blend Mode, Loop Mode): its value's size and right edge, and the chevron after it:
/// two arms at right angles, each this far across and up (or down) from the tip, a line this
/// thick with round ends, the tip's middle this far from the card's right (its ink 5 × 9, ending
/// 15.25 in).
pub const CHOICE_VALUE: f32 = 17.0;
pub const CHOICE_VALUE_RIGHT: f32 = 33.0;
pub const CHEVRON_ARM: f32 = 3.75;
pub const CHEVRON_LINE: f32 = 1.5;
pub const CHEVRON_RIGHT: f32 = 16.0;
/// The app's switch: its size (its right edge at [`ROW_PAD`]).
pub const SWITCH_WIDTH: f32 = 51.0;
pub const SWITCH_HEIGHT: f32 = 31.0;
/// Text fields side by side across a row (the Transform card's, an effect's points): their height,
/// the gap between them (the row's padding at the ends), how far into its row the first line of
/// them starts and how far the next line starts below it.
pub const FIELD_HEIGHT: f32 = 32.0;
pub const FIELD_GAP: f32 = 10.0;
pub const FIELD_TOP: f32 = 3.0;
pub const FIELD_LINE: f32 = 47.0;
/// A field's caption ("X", "Scale X") starts this far in from its left; its number, right-aligned
/// over the whole field, ends this far in from its right (so a long one runs under the caption
/// rather than being cut).
pub const FIELD_INSET: f32 = 6.0;

/// A press on a slider takes the knob at once within this far across of its middle (a box half
/// as big again as the knob while dragged, 30, round it); the knob keeps its place under the
/// finger when the press is on the knob itself (within half [`SLIDER_KNOB`] both ways), else it
/// jumps to the finger. A press further off waits for the way it goes ([`slider_drag`]).
pub const SLIDER_GRAB: f32 = 22.5;
/// How far a press away from the knob moves before its way decides.
pub const SLIDER_DECIDE: f32 = 10.0;

/// What a press away from a slider's knob turned out to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SliderDrag {
    /// Not far enough yet to tell (let go now, it is a tap: the knob jumps there).
    Undecided,
    /// Across: the knob jumps to the finger and follows it.
    Slider,
    /// Up or down while the panel has more than it shows: the panel scrolls, the slider stays.
    Scroll,
}

/// The Time card's Select From Markers row (a symbol whose clip has frame markers): its height,
/// above the Time slider.
pub const PICKER_ROW: f32 = 50.0;
/// Its label's and chevron's middle (as measured: 8.5 above the row's middle, as the other rows'
/// sit above theirs), and its ground while pressed (the foreground at this alpha).
pub const PICKER_ROW_MIDDLE: f32 = 20.75;
pub const PICKER_PRESSED_ALPHA: f32 = 0.05;

/// The symbol's Time card: Select From Markers (while its clip has markers) over the Time slider.
#[uniffi::export]
pub fn time_card_height(markers: bool) -> f32 {
    card_height(if markers { PICKER_ROW } else { 0.0 } + SLIDER_ROW)
}

/// The Effects card's menu (see [`crate::editor::effect_menu`]).
pub use crate::editor::effect_menu::{
    EFFECT_MENU_GAP, EFFECT_MENU_HEADER_X, EFFECT_MENU_ICON, EFFECT_MENU_ROW, EFFECT_MENU_WIDTH,
};

/// A card's height: its header and the rows under it.
#[uniffi::export]
pub fn card_height(rows: f32) -> f32 {
    CARD_HEADER + rows.max(0.0)
}

/// The Effects card's height with `effects` effects in it: its header alone with none.
#[uniffi::export]
pub fn effects_card_height(effects: u32) -> f32 {
    if effects == 0 { CARD_HEADER } else { CARD_HEADER + EFFECT_ROW * effects as f32 + EFFECTS_END }
}

/// The first card's top under the tabs' bottom.
#[uniffi::export]
pub fn first_card_top(above: f32) -> f32 {
    above + CARD_TOP
}

/// The first card's top under the bottom of a panel's header with no tabs under it.
#[uniffi::export]
pub fn first_card_top_untabbed(header_bottom: f32) -> f32 {
    header_bottom + CARD_TOP_UNTABBED
}

/// The next card's top after a card ending at `bottom`.
#[uniffi::export]
pub fn next_card_top(bottom: f32) -> f32 {
    bottom + CARD_GAP
}

/// A slider's knob's middle from the card's left on a card `width` wide at `t` (0 … 1) of its range.
#[uniffi::export]
pub fn slider_knob_x(width: f32, t: f32) -> f32 {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    let from = ROW_PAD + SLIDER_KNOB / 2.0;
    from + (width - 2.0 * from).max(0.0) * t
}

/// Where along its range (0 … 1) a slider on a card `width` wide is set by a touch `x` from the
/// card's left: the knob's middle follows the touch.
#[uniffi::export]
pub fn slider_value_at(width: f32, x: f32) -> f32 {
    let from = ROW_PAD + SLIDER_KNOB / 2.0;
    let span = (width - 2.0 * from).max(1e-6);
    if x.is_finite() { ((x - from) / span).clamp(0.0, 1.0) } else { 0.0 }
}

/// A press on a slider of a card `width` wide set at `t` (0 … 1), `x` from the card's left and `y`
/// from the track's middle: the knob taken at once, held this far right of its middle (0: it jumps
/// to the finger), or none when the press waits for the way it goes ([`slider_drag`]). On a screen
/// where small targets grow (`growth` past 1, see [`crate::interface_size::touch_growth`]) the knob
/// and its grab box take presses that much further round them; the knob is drawn as it is.
#[uniffi::export]
pub fn slider_press(width: f32, t: f32, x: f32, y: f32, growth: f32) -> Option<f32> {
    if !(x.is_finite() && y.is_finite()) {
        return None;
    }
    let g = if growth.is_finite() { growth.max(1.0) } else { 1.0 };
    let off = x - slider_knob_x(width, t);
    let half = SLIDER_KNOB / 2.0 * g;
    let grab = SLIDER_GRAB * g;
    if off.abs() <= half && y.abs() <= half {
        Some(off)
    } else if off.abs() <= grab && y.abs() <= grab {
        Some(0.0)
    } else {
        None
    }
}

/// The way a press away from a slider's knob goes once it has moved `dx` across and `dy` down:
/// undecided within [`SLIDER_DECIDE`]; then up or down (more down than across) scrolls the panel
/// when `can_scroll` (it has more than it shows); anything else moves the slider.
#[uniffi::export]
pub fn slider_drag(dx: f32, dy: f32, can_scroll: bool) -> SliderDrag {
    if !(dx.is_finite() && dy.is_finite()) || dx.hypot(dy) < SLIDER_DECIDE {
        SliderDrag::Undecided
    } else if can_scroll && dy.abs() > dx.abs() {
        SliderDrag::Scroll
    } else {
        SliderDrag::Slider
    }
}

/// Where a slider on a card `width` wide is set by a finger at `x` from the card's left holding the
/// knob `held` right of its middle (from [`slider_press`]).
#[uniffi::export]
pub fn slider_value_held(width: f32, x: f32, held: f32) -> f32 {
    slider_value_at(width, x - if held.is_finite() { held } else { 0.0 })
}

/// The width of each of `count` text fields side by side across a card `width` wide.
#[uniffi::export]
pub fn field_width(width: f32, count: u32) -> f32 {
    let n = count.max(1) as f32;
    ((width - 2.0 * ROW_PAD - FIELD_GAP * (n - 1.0)) / n).max(0.0)
}

/// The left of field `index` of `count` side by side across a card `width` wide, from its left.
#[uniffi::export]
pub fn field_left(width: f32, count: u32, index: u32) -> f32 {
    ROW_PAD + index as f32 * (field_width(width, count) + FIELD_GAP)
}

/// The chevron's three points (an arm's end, the tip, the other arm's end) as x, y pairs, for a
/// card whose right edge is at `right` and a row whose middle is at `middle`.
#[uniffi::export]
pub fn chevron_points(right: f32, middle: f32) -> Vec<f32> {
    let tip = right - CHEVRON_RIGHT;
    vec![tip - CHEVRON_ARM, middle - CHEVRON_ARM, tip, middle, tip - CHEVRON_ARM, middle + CHEVRON_ARM]
}

/// The cards' sizes, for an interface that can't read the constants above.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct CardSizes {
    pub inset: f32,
    pub top: f32,
    pub gap: f32,
    pub radius: f32,
    pub header: f32,
    pub title: f32,
    pub title_x: f32,
    pub title_middle: f32,
    pub add_right: f32,
    pub add_box: f32,
    pub slider_row: f32,
    pub row: f32,
    pub transform_row: f32,
    pub effect_row: f32,
    pub effects_end: f32,
    pub pad: f32,
    pub label: f32,
    pub middle: f32,
    pub slider_label_middle: f32,
    pub slider_value: f32,
    pub slider_value_middle: f32,
    pub slider_track_middle: f32,
    pub slider_track: f32,
    pub slider_knob: f32,
    /// The knob while a press holds it, and how long it takes to grow to it or shrink back.
    pub slider_knob_held: f32,
    pub slider_knob_seconds: f32,
    pub choice_value: f32,
    pub choice_value_right: f32,
    pub chevron_line: f32,
    pub switch_width: f32,
    pub switch_height: f32,
    pub field_height: f32,
    pub field_top: f32,
    pub field_line: f32,
    pub field_inset: f32,
    /// The Time card's Select From Markers row: its height, its label's middle, its pressed ground.
    pub picker_row: f32,
    pub picker_row_middle: f32,
    pub picker_pressed_alpha: f32,
    pub effect_name_x: f32,
}

#[uniffi::export]
pub fn card_sizes() -> CardSizes {
    CardSizes {
        inset: CARD_INSET,
        top: CARD_TOP,
        gap: CARD_GAP,
        radius: CARD_RADIUS,
        header: CARD_HEADER,
        title: CARD_TITLE,
        title_x: CARD_TITLE_X,
        title_middle: CARD_TITLE_MIDDLE,
        add_right: CARD_ADD_RIGHT,
        add_box: CARD_ADD_BOX,
        slider_row: SLIDER_ROW,
        row: CARD_ROW,
        transform_row: TRANSFORM_ROW,
        effect_row: EFFECT_ROW,
        effects_end: EFFECTS_END,
        pad: ROW_PAD,
        label: ROW_LABEL,
        middle: ROW_MIDDLE,
        slider_label_middle: SLIDER_LABEL_MIDDLE,
        slider_value: SLIDER_VALUE,
        slider_value_middle: SLIDER_VALUE_MIDDLE,
        slider_track_middle: SLIDER_TRACK_MIDDLE,
        slider_track: SLIDER_TRACK,
        slider_knob: SLIDER_KNOB,
        slider_knob_held: super::slider::SLIDER_KNOB_HELD,
        slider_knob_seconds: super::slider::SLIDER_KNOB_SECONDS as f32,
        choice_value: CHOICE_VALUE,
        choice_value_right: CHOICE_VALUE_RIGHT,
        chevron_line: CHEVRON_LINE,
        switch_width: SWITCH_WIDTH,
        switch_height: SWITCH_HEIGHT,
        field_height: FIELD_HEIGHT,
        field_top: FIELD_TOP,
        field_line: FIELD_LINE,
        field_inset: FIELD_INSET,
        picker_row: PICKER_ROW,
        picker_row_middle: PICKER_ROW_MIDDLE,
        picker_pressed_alpha: PICKER_PRESSED_ALPHA,
        effect_name_x: EFFECT_NAME_X,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome::{DARK, LIGHT, over};

    // the capture's pixel layer (2 px a point, the panel 30 lower than ours): the tabs 280–312, the
    // Effects card 327–365, Blending 377–525, Transform from 537; the card 401–687 across
    const TABS_BOTTOM: f32 = 312.0;
    const LEFT: f32 = 401.0;
    const RIGHT: f32 = 687.0;

    #[test]
    fn the_cards_stack_as_measured() {
        // the first card 15 below the tabs (ours 12), an empty Effects card 38 tall (ours 47)
        let effects = first_card_top(TABS_BOTTOM);
        assert_eq!(effects, 327.0);
        assert_eq!(effects_card_height(0), 38.0);
        // Blending: the header 38 (ours 40), a slider and a list's row: 148 (ours 150)
        let blending = next_card_top(effects + effects_card_height(0));
        assert_eq!(blending, 377.0);
        assert_eq!(card_height(SLIDER_ROW + CARD_ROW), 148.0);
        let transform = next_card_top(blending + card_height(SLIDER_ROW + CARD_ROW));
        assert_eq!(transform, 537.0);
        // the animation layer's Playback card: two switches, 537–669
        assert_eq!(card_height(2.0 * CARD_ROW), 132.0);
        // effects listed: 40 a row and 4 under them
        assert_eq!(effects_card_height(3), 38.0 + 124.0);
        assert_eq!(card_height(-5.0), CARD_HEADER);
    }

    #[test]
    fn the_time_card_grows_by_select_from_markers() {
        // 38 + 50 + 63 with markers, 38 + 63 without
        assert_eq!(time_card_height(true), 151.0);
        assert_eq!(time_card_height(false), 101.0);
    }

    #[test]
    fn a_panel_with_no_tabs_starts_its_cards_11_under_its_header() {
        // the camera's Properties (44-camera-props): the header to 100 points, the panel's fill to
        // 221 pixels and the Effects card from 222 (111.0); then Transform 161, Resolution 305,
        // Outside Darkening 402 and Parallax 562, 12 apart
        let effects = first_card_top_untabbed(100.0);
        assert_eq!(effects, 111.0);
        let transform = next_card_top(effects + effects_card_height(0));
        assert_eq!(transform, 161.0);
        let resolution = next_card_top(transform + card_height(TRANSFORM_ROW));
        assert_eq!(resolution, 305.0);
        let darkening = next_card_top(resolution + card_height(CARD_ROW));
        assert_eq!(darkening, 402.0);
        assert_eq!(next_card_top(darkening + card_height(SLIDER_ROW + CARD_ROW)), 562.0);
        // under tabs it stays 15
        assert_eq!(first_card_top(312.0) - 312.0, 15.0);
    }

    #[test]
    fn titles_and_rows_sit_where_measured() {
        // the titles' capitals 340.2–351.5 in the Effects card (327): their middle 18.85 down; their
        // left 12.4 in, the stem's at 11 plus our face's bearing (about 1 at this size)
        let middle = (340.23 + 351.5) / 2.0 - 327.0;
        assert!((CARD_TITLE_MIDDLE - middle).abs() < 0.05, "{middle}");
        assert!((CARD_TITLE_X + 1.07 - 12.39).abs() < 0.5);
        // Blending (377): "Opacity" capitals' middle 433.0, "100%" digits' 431.06 and its right
        // end 675.0, the track 452.5–456.5 and 412.0–676.0 with the knob at the end (670 middle)
        let row = 377.0 + CARD_HEADER;
        assert!((row + SLIDER_LABEL_MIDDLE - 433.0).abs() < 0.1);
        assert!((row + SLIDER_VALUE_MIDDLE - 431.06).abs() < 0.1);
        assert!((row + SLIDER_TRACK_MIDDLE - 454.5).abs() < 0.01);
        assert_eq!(SLIDER_TRACK, 4.0);
        let width = RIGHT - LEFT;
        assert_eq!(LEFT + ROW_PAD, 412.0);
        assert_eq!(LEFT + slider_knob_x(width, 1.0), 670.0);
        assert_eq!(LEFT + slider_knob_x(width, 1.0) + SLIDER_KNOB / 2.0, 676.0);
        assert_eq!(slider_knob_x(width, 0.0), ROW_PAD + SLIDER_KNOB / 2.0);
        // a touch where the knob is reads that value back; off the ends, the ends
        for t in [0.0, 0.3, 0.75, 1.0] {
            assert!((slider_value_at(width, slider_knob_x(width, t)) - t).abs() < 1e-5);
        }
        assert_eq!((slider_value_at(width, -40.0), slider_value_at(width, 900.0)), (0.0, 1.0));
        assert_eq!(slider_value_at(width, f32::NAN), 0.0);
        // Blend Mode (its row from 478): "B", "Normal" and the chevron's middles 497.5; "Normal"
        // ends 34.1 from the right (ours 31), the chevron's ink 666.5–671.75, 493–502
        let list = row + SLIDER_ROW;
        assert!((list + ROW_MIDDLE - 497.52).abs() < 0.05);
        let p = chevron_points(RIGHT, list + ROW_MIDDLE);
        let half = CHEVRON_LINE / 2.0;
        let (ink_left, ink_right) = (p[0] - half, p[2] + half);
        assert!((ink_right - 671.75).abs() < 0.3, "{ink_right}");
        assert!((ink_right - ink_left - 5.0).abs() < 0.5 && (p[5] - p[1] + CHEVRON_LINE - 9.0).abs() < 0.01);
        // the switches: 51 × 31, their right edge 11 in, middle 19.5 down a row (the capture's
        // toggles 579–610 in a row from 575)
        assert_eq!((SWITCH_WIDTH, SWITCH_HEIGHT), (51.0, 31.0));
        assert_eq!(537.0 + CARD_HEADER + ROW_MIDDLE - SWITCH_HEIGHT / 2.0, 579.0);
        assert_eq!(RIGHT - ROW_PAD, 676.0);
        // the add button's middle (660.85, 345.75)
        assert!((RIGHT - CARD_ADD_RIGHT - 660.85).abs() < 0.3);
        assert!((CARD_HEADER / 2.0 - (345.75 - 327.0)).abs() < 0.3);
    }

    #[test]
    fn the_transform_cards_fields_sit_where_measured() {
        // the capture's Transform card (537): X, Y and the angle 578–610 (41 down, 32 tall), the
        // scales 625–657; edges at 412, 493.5 | 503.5, 584.5 | 594.5, 676 and 412, 539 | 549, 676
        let width = RIGHT - LEFT;
        let row = 537.0 + CARD_HEADER;
        assert_eq!((row + FIELD_TOP, row + FIELD_TOP + FIELD_LINE, FIELD_HEIGHT), (578.0, 625.0, 32.0));
        assert_eq!(CARD_HEADER + TRANSFORM_ROW, 132.0);
        let three: Vec<(f32, f32)> = (0..3)
            .map(|i| (LEFT + field_left(width, 3, i), LEFT + field_left(width, 3, i) + field_width(width, 3)))
            .collect();
        for ((l, r), (ml, mr)) in three.iter().zip([(412.0, 493.5), (503.5, 584.5), (594.5, 676.0)]) {
            assert!((l - ml).abs() <= 0.5 && (r - mr).abs() <= 0.5, "{three:?}");
        }
        let two: Vec<(f32, f32)> = (0..2)
            .map(|i| (LEFT + field_left(width, 2, i), LEFT + field_left(width, 2, i) + field_width(width, 2)))
            .collect();
        for ((l, r), (ml, mr)) in two.iter().zip([(412.0, 539.0), (549.0, 676.0)]) {
            assert!((l - ml).abs() <= 0.5 && (r - mr).abs() <= 0.5, "{two:?}");
        }
        assert_eq!(field_width(10.0, 0), 0.0);
    }

    #[test]
    fn a_slider_takes_a_press_on_its_knob_at_once_and_one_elsewhere_by_the_way_it_goes() {
        // the iPad, landscape (2026-11-25): a card 286 wide; Offset X's knob at 0.66
        let width = 286.0;
        let knob = slider_knob_x(width, 0.66);
        // on the knob: held where it was taken (no jump), the panel never scrolls
        assert_eq!(slider_press(width, 0.66, knob + 4.0, -3.0, 1.0), Some(4.0));
        assert!((slider_value_held(width, knob + 4.0, 4.0) - 0.66).abs() < 1e-5);
        // beside it, within the grab box: taken at once, jumping to the finger
        assert_eq!(slider_press(width, 0.66, knob + 20.0, 2.0, 1.0), Some(0.0));
        assert_eq!(slider_press(width, 0.66, knob - 22.5, 0.0, 1.0), Some(0.0));
        // further off: it waits
        assert_eq!(slider_press(width, 0.66, knob - 23.0, 0.0, 1.0), None);
        assert_eq!(slider_press(width, 0.66, 60.0, 0.0, 1.0), None);
        assert_eq!(slider_press(width, 0.66, f32::NAN, 0.0, 1.0), None);
        // under 10 points of movement nothing is decided (let go, a tap: the knob jumps there)
        assert_eq!(slider_drag(6.0, 7.0, true), SliderDrag::Undecided);
        // up or down: the panel scrolls (seen: Blur Radius stayed 20px while the cards moved up);
        // with nothing to scroll the slider takes it (seen: Opacity went to 15%)
        assert_eq!(slider_drag(2.0, -12.0, true), SliderDrag::Scroll);
        assert_eq!(slider_drag(2.0, -12.0, false), SliderDrag::Slider);
        // across: the slider (seen: Offset Y followed the finger from 850 to 900)
        assert_eq!(slider_drag(11.0, 3.0, true), SliderDrag::Slider);
        assert_eq!(slider_drag(-8.0, 8.0, true), SliderDrag::Slider);
        assert_eq!(slider_drag(f32::NAN, 30.0, true), SliderDrag::Undecided);
    }

    #[test]
    fn on_a_phone_a_sliders_knob_and_grab_box_reach_further_than_drawn() {
        // the tester's phone at 72 %: small targets grow 1.363 times (the knob drawn 12 as ever)
        let g = crate::interface_size::touch_growth(1.26, 280.0);
        let width = 286.0;
        let knob = slider_knob_x(width, 0.66);
        // on the knob: within 8.2 of its middle it is held where taken
        assert_eq!(slider_press(width, 0.66, knob + 8.0, 0.0, g), Some(8.0));
        assert_eq!(slider_press(width, 0.66, knob + 8.0, 0.0, 1.0), Some(0.0));
        // its grab box: 30.7 round it
        assert_eq!(slider_press(width, 0.66, knob - 30.0, 0.0, g), Some(0.0));
        assert_eq!(slider_press(width, 0.66, knob - 30.0, 0.0, 1.0), None);
        assert_eq!(slider_press(width, 0.66, knob - 31.0, 0.0, g), None);
        assert_eq!(slider_press(width, 0.66, knob, 30.0, g), Some(0.0));
        // in millimetres on the phone the grab box is the measured screen's 45 points across
        let mm = 2.0 * SLIDER_GRAB * g * 1.26 / 280.0 * 25.4;
        assert!((mm - 2.0 * SLIDER_GRAB / 163.0 * 25.4).abs() < 1e-3, "{mm}");
        // no growth below 1 or from a number that isn't one
        assert_eq!(slider_press(width, 0.66, knob - 30.0, 0.0, 0.5), None);
        assert_eq!(slider_press(width, 0.66, knob - 30.0, 0.0, f32::NAN), None);
    }

    #[test]
    fn a_fields_caption_and_number_sit_six_in_from_its_sides() {
        // the iPad (2026-11-25): the X field 801–882.3, "X" ink from 808, "887.5" ink to 875.5
        // (the glyphs' own sides a point or less)
        let left = 790.0 + ROW_PAD;
        assert_eq!(left, 801.0);
        assert!((808.0 - (left + FIELD_INSET)) <= 1.0);
        let right = left + field_width(286.0, 3);
        assert!(((right - FIELD_INSET) - 875.5).abs() <= 1.0, "{right}");
        assert_eq!(card_sizes().field_inset, 6.0);
    }

    #[test]
    fn the_quieter_parts_of_a_card_take_the_measured_greys() {
        // the slider's value and the rows' labels: the title's grey (#B2B2B2); the chevron and the
        // add button #DADADA, the foreground at 90 % over the card
        assert_eq!(DARK.card_title, 0xB2B2B2);
        assert_eq!(DARK.card_glyph, 0xDADADA);
        assert_eq!(DARK.card_glyph, over(DARK.foreground, 0.9, DARK.card));
        assert_eq!(LIGHT.card_glyph, over(LIGHT.foreground, 0.9, LIGHT.card));
        let s = card_sizes();
        assert_eq!((s.header, s.top, s.gap, s.pad, s.slider_value), (38.0, 15.0, 12.0, 11.0, 14.0));
    }
}
