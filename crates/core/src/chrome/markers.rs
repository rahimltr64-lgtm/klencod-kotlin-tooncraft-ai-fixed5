//! The timeline ruler's frame markers as both interfaces draw them: the strip of markers over the
//! frame numbers (each marker a comment's pill with a pin, or a bracket over its frames, on top),
//! what a tap on the ruler reaches, the play cursor's menu and a marker's info. Sizes in points;
//! a strip's places run from the cells' left (as [`crate::chrome::frame_x`]) and the ruler's top.

use crate::alert::Bounds;
use crate::chrome::{CELL_INSET, Theme, current_frame_box, frame_at, over};
use crate::editor::markers::{MarkerInfo, PIN, RULER, RULER_WITH_MARKERS, STRIP};

/// A marker starts this far before its first frame's left edge (where its pin's point is), and is
/// at least this wide.
pub const VIEW_SHIFT: f32 = 8.0;
pub const VIEW_LEAST: f32 = 20.0;
/// The comment's pill: its top in the strip, height, corners, its text's room (in from its left
/// and right: measured 13 and 11, its text 8 and 6 in with 5 more of line padding each side), the
/// text's size and its capitals' middle from the strip's top, the pill's fill (the foreground at
/// this alpha over the ruler) and its edge (the ruler's colour, this wide, inside it).
pub const PILL_TOP: f32 = 2.0;
pub const PILL_HEIGHT: f32 = 18.0;
pub const PILL_RADIUS: f32 = 3.0;
pub const PILL_TEXT_LEFT: f32 = 13.0;
pub const PILL_TEXT_RIGHT: f32 = 11.0;
pub const PILL_TEXT: f32 = 14.0;
pub const PILL_TEXT_MIDDLE: f32 = 10.25;
pub const PILL_ALPHA: f32 = 0.8;
pub const EDGE: f32 = 1.0;
/// The pin's shoulders (where its sides turn in toward its point) and the bracket's bar.
pub const PIN_SHOULDER: f32 = 7.0;
pub const BAR: f32 = 3.0;
/// A comment counts this wide a letter when telling whether a marker before the shown frames can
/// reach into them.
pub const LETTER_GUESS: f32 = 11.0;

/// The play cursor's menu: its buttons' titles' size and alpha, and the lines between them (their
/// width, height as a share of the menu's, corners).
pub const CURSOR_TITLE: f32 = 16.0;
pub const CURSOR_TITLE_ALPHA: f32 = 0.9;
pub const CURSOR_LINE: f32 = 2.0;
pub const CURSOR_LINE_SHARE: f32 = 0.7;
pub const CURSOR_LINE_RADIUS: f32 = 2.0;

/// One marker in the ruler's strip (x from the cells' left, scrolled; y from the ruler's top).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MarkerView {
    /// Its place in the scene's list (what its info edits).
    pub index: u32,
    /// Its whole box: what a tap on it reaches (a bracket's right end hangs past it).
    pub hit: Bounds,
    /// The comment's pill, and the room its text has (in from the pill's sides); the text is
    /// centred there for a one-frame marker, else from its left, cut at the room's right.
    pub pill: Bounds,
    pub text_left: f32,
    pub text_right: f32,
    pub centred: bool,
    pub comment: String,
    /// The pin's or bracket's outline (x, y pairs, closed) and the same shape as convex pieces to
    /// fill; its fill (the marker's colour).
    pub outline: Vec<f32>,
    pub pieces: Vec<Vec<f32>>,
    pub colour: u32,
}

/// The strip's colours in a theme: the pill's fill and text, the edge round the pill and shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MarkerLooks {
    pub pill: u32,
    pub text: u32,
    pub edge: u32,
    /// The info's typed numbers (white on the dark theme, black on the light).
    pub value: u32,
}

/// The strip's colours (the pill's fill the foreground at 80 % over the ruler, its text the
/// panels' ground, the edges the ruler's).
pub fn marker_looks_of(t: &Theme) -> MarkerLooks {
    let value = if t.foreground > 0x808080 { 0xFFFFFF } else { 0x000000 };
    MarkerLooks { pill: over(t.foreground, PILL_ALPHA, t.background2), text: t.background1, edge: t.background2, value }
}

#[uniffi::export]
pub fn marker_looks(light: bool) -> MarkerLooks {
    marker_looks_of(crate::chrome::theme_of(light))
}

/// The ruler's height: taller with a strip of markers over its numbers.
#[uniffi::export]
pub fn ruler_height(markers: bool) -> f32 {
    if markers { RULER_WITH_MARKERS } else { RULER }
}

/// The loop's band over the ruler while the loop is on, from the cells' left and the ruler's top:
/// from its `first` frame's left to its `last` frame's right (frames `frame_width` wide, scrolled
/// `scroll`), over the numbers (under the strip of `markers` when it shows) to the ruler's bottom,
/// in the theme's loop highlight, behind the numbers and the play cursor.
#[uniffi::export]
pub fn loop_band(first: u32, last: u32, frame_width: f32, scroll: f32, markers: bool) -> Bounds {
    let (first, last) = (first.max(1).min(last.max(1)), last.max(1).max(first.max(1)));
    let x0 = crate::chrome::frame_x(first, frame_width, scroll);
    let x1 = crate::chrome::frame_x(last, frame_width, scroll) + frame_width;
    let top = ruler_numbers_top(markers);
    Bounds { x: x0, y: top, width: (x1 - x0).max(0.0), height: ruler_height(markers) - top }
}

/// Where the frame numbers and the play cursor start in the ruler (under the strip).
#[uniffi::export]
pub fn ruler_numbers_top(markers: bool) -> f32 {
    if markers { STRIP } else { 0.0 }
}

/// The strip: each of `markers` (sorted by their first frame, as the timeline gives them) that
/// shows in the cells `width` wide, frames `frame_width` wide, scrolled by `scroll`; `text_widths`
/// are their comments' widths at [`PILL_TEXT`] (medium), in the same order. Later markers come
/// after (drawn over) earlier ones.
#[uniffi::export]
pub fn marker_strip(
    markers: Vec<MarkerInfo>,
    text_widths: Vec<f32>,
    frame_width: f32,
    scroll: f32,
    width: f32,
) -> Vec<MarkerView> {
    let fw = if frame_width.is_finite() && frame_width > 0.0 { frame_width } else { crate::chrome::FRAME_WIDTH };
    let first = frame_at(0.0, fw, scroll);
    let last = frame_at(width.max(0.0), fw, scroll);
    markers
        .iter()
        .enumerate()
        .filter_map(|(k, m)| {
            // a marker before the shown frames still counts while its comment may reach them
            let letters = m.comment.chars().count() as f32;
            let reach = m.end.saturating_add(((LETTER_GUESS * letters) / fw).floor().min(1e6) as u32);
            if reach < first || m.start > last {
                return None;
            }
            let next = markers.get(k + 1).map(|n| n.start);
            let text = text_widths.get(k).copied().filter(|w| w.is_finite()).unwrap_or(0.0).max(0.0);
            Some(view(m, next, text, fw, scroll))
        })
        .collect()
}

/// One marker's view: `next` the first frame of the marker after it, `text` its comment's width.
fn view(m: &MarkerInfo, next: Option<u32>, text: f32, fw: f32, scroll: f32) -> MarkerView {
    let one = m.start >= m.end;
    let span = (m.end.max(m.start) - m.start + 1) as f32 * fw;
    let x0 = CELL_INSET + (m.start.max(1) - 1) as f32 * fw - scroll;
    let label = if one {
        // as wide as its text (with the room round it), a frame at least, never past the next marker
        let fitted = (text + PILL_TEXT_LEFT + PILL_TEXT_RIGHT).ceil();
        let most = next.map_or(f32::INFINITY, |n| n.saturating_sub(m.start) as f32 * fw);
        fitted.min(most).max(fw)
    } else {
        span
    };
    let w = (label.max(span) + VIEW_SHIFT).max(VIEW_LEAST);
    let left = x0 - VIEW_SHIFT;
    let pts = |list: &[(f32, f32)]| list.iter().flat_map(|(x, y)| [left + x, *y]).collect::<Vec<f32>>();
    let (outline, pieces) = if one {
        let pin = [(0.0, 0.0), (PIN, 0.0), (PIN, PIN_SHOULDER), (PIN / 2.0, PIN), (0.0, PIN_SHOULDER)];
        (pts(&pin), vec![pts(&pin)])
    } else {
        // a bar along the top with a half pin hanging from each end, their points on the first
        // frame's left edge and (wide enough) the last frame's right edge
        let b = w - VIEW_SHIFT;
        let h = PIN / 2.0;
        let outline = [
            (0.0, 0.0),
            (b + PIN, 0.0),
            (b + PIN, PIN_SHOULDER),
            (b + h, PIN),
            (b + h, BAR),
            (h, BAR),
            (h, PIN),
            (0.0, PIN_SHOULDER),
        ];
        let bar = [(0.0, 0.0), (b + PIN, 0.0), (b + PIN, BAR), (0.0, BAR)];
        let left_half = [(0.0, BAR), (h, BAR), (h, PIN), (0.0, PIN_SHOULDER)];
        let right_half = [(b + h, BAR), (b + PIN, BAR), (b + PIN, PIN_SHOULDER), (b + h, PIN)];
        (pts(&outline), vec![pts(&bar), pts(&left_half), pts(&right_half)])
    };
    MarkerView {
        index: m.index,
        hit: Bounds { x: left, y: 0.0, width: w, height: STRIP },
        pill: Bounds { x: x0, y: PILL_TOP, width: label, height: PILL_HEIGHT },
        text_left: x0 + PILL_TEXT_LEFT,
        text_right: x0 + label - PILL_TEXT_RIGHT,
        centred: one,
        comment: m.comment.clone(),
        outline,
        pieces,
        colour: m.colour,
    }
}

/// What a tap on the ruler reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum RulerTap {
    /// The play cursor: its menu opens.
    Cursor,
    /// Marker `index` (in the scene's list): its info opens.
    Marker { index: u32 },
    /// A frame: the playhead goes there.
    Frame { frame: u32 },
}

/// `b` grown `g` times about its middle.
fn grown(b: &Bounds, g: f32) -> Bounds {
    let (w, h) = (b.width * g, b.height * g);
    Bounds { x: b.x + (b.width - w) / 2.0, y: b.y + (b.height - h) / 2.0, width: w, height: h }
}

/// The tap at `x` (from the cells' left), `y` (from the ruler's top) on a ruler whose current frame
/// is `current`, the scene having frame `markers` (the strip over the numbers) of which `views` show:
/// the play cursor first, then the markers (the one drawn on top first), else the frame under it.
/// On a screen where small targets grow (`growth` past 1, see
/// [`crate::interface_size::touch_growth`]) the cursor's tab and each marker take a tap that far
/// round themselves too, after every tap on one of them as drawn.
#[uniffi::export]
pub fn ruler_tap(
    x: f32,
    y: f32,
    current: u32,
    frame_width: f32,
    scroll: f32,
    markers: bool,
    views: Vec<MarkerView>,
    growth: f32,
) -> RulerTap {
    let top = ruler_numbers_top(markers);
    let cell = crate::chrome::frame_x(current, frame_width, scroll);
    let tab = current_frame_box(cell, frame_width, top);
    let inside = |b: &Bounds, x: f32, y: f32| x >= b.x && x < b.right() && y >= b.y && y < b.bottom();
    let g = if growth.is_finite() { growth.max(1.0) } else { 1.0 };
    for g in if g > 1.0 { vec![1.0, g] } else { vec![1.0] } {
        let tab = grown(&tab, g);
        if y >= top && x >= tab.x && x < tab.right() {
            return RulerTap::Cursor;
        }
        if let Some(v) = views.iter().rev().find(|v| inside(&grown(&v.hit, g), x, y)) {
            return RulerTap::Marker { index: v.index };
        }
    }
    RulerTap::Frame { frame: frame_at(x, frame_width, scroll) }
}

/// Where a marker's info points (x from the cells' left, y from the ruler's top): the middle of the
/// part of the marker `hit` the ruler shows (cells `width` wide; a marker reaches 8 past their left),
/// at the strip's top. Opened by Set Marker making the scene's first marker (the ruler growing as
/// it opens) it points where the marker was laid before the ruler grew: the strip's bottom, its
/// part from the cells' left (the ruler then reaching no further). The info stays where it opened.
#[uniffi::export]
pub fn marker_info_anchor(hit: Bounds, width: f32, grown: bool) -> Vec<f32> {
    let left = hit.x.max(if grown { 0.0 } else { -VIEW_SHIFT });
    let right = hit.right().min(width).max(left);
    vec![(left + right) / 2.0, if grown { STRIP } else { 0.0 }]
}

/// The play cursor's menu: its size, the side buttons' width (the middle one between them), and the
/// lines between the buttons.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct CursorMenuLayout {
    pub width: f32,
    pub height: f32,
    /// The three buttons, left to right, from the menu's top left.
    pub start: Bounds,
    pub marker: Bounds,
    pub end: Bounds,
    /// The two lines, centred on the buttons' boundaries.
    pub lines: Vec<Bounds>,
    pub line_radius: f32,
    pub title: f32,
    pub title_alpha: f32,
}

#[uniffi::export]
pub fn cursor_menu_layout() -> CursorMenuLayout {
    use crate::editor::markers::{CURSOR_MENU_HEIGHT as H, CURSOR_MENU_SIDE as S, CURSOR_MENU_WIDTH as W};
    let line_h = H * CURSOR_LINE_SHARE;
    let line = |x: f32| Bounds { x: x - CURSOR_LINE / 2.0, y: (H - line_h) / 2.0, width: CURSOR_LINE, height: line_h };
    CursorMenuLayout {
        width: W,
        height: H,
        start: Bounds { x: 0.0, y: 0.0, width: S, height: H },
        marker: Bounds { x: S, y: 0.0, width: W - 2.0 * S, height: H },
        end: Bounds { x: W - S, y: 0.0, width: S, height: H },
        lines: vec![line(S), line(W - S)],
        line_radius: CURSOR_LINE_RADIUS,
        title: CURSOR_TITLE,
        title_alpha: CURSOR_TITLE_ALPHA,
    }
}

/// A marker's info: its controls' places from the popover's top left (its size
/// [`crate::editor::markers::INFO_WIDTH`] × [`crate::editor::markers::INFO_HEIGHT`]).
pub const INFO_INSET: f32 = 12.0;
pub const INFO_FIELD_WIDTH: f32 = 108.0;
pub const INFO_FIELD_HEIGHT: f32 = 32.0;
pub const INFO_FIELD_GAP: f32 = 10.0;
pub const INFO_SWATCH: f32 = 30.0;
pub const INFO_SWATCH_RIGHT: f32 = 16.0;
pub const INFO_LOOP: f32 = 50.0;
pub const INFO_LOOP_GAP: f32 = 16.0;
pub const INFO_DELETE_INSET: f32 = 4.0;
/// The fields' corners, label and value sizes; the comment box's corners and text size; the loop
/// button's alpha when off; the delete button's alpha.
pub const INFO_FIELD_RADIUS: f32 = 8.0;
pub const INFO_FIELD_LABEL: f32 = 14.0;
pub const INFO_FIELD_VALUE: f32 = 14.0;
pub const INFO_COMMENT_RADIUS: f32 = 8.0;
pub const INFO_COMMENT_TEXT: f32 = 18.0;
/// The comment's text in from the box's left and top (its first line's capitals' top 12.5 down).
pub const INFO_COMMENT_INSET_X: f32 = 5.0;
pub const INFO_COMMENT_INSET_Y: f32 = 8.0;
/// The fields' label and value in from their sides; the swatch's rim (white at this alpha, this
/// wide, inside it).
pub const INFO_FIELD_PAD: f32 = 10.0;
pub const INFO_SWATCH_RIM: f32 = 1.0;
pub const INFO_SWATCH_RIM_ALPHA: f32 = 0.5;
pub const INFO_COMMENT_ALPHA: f32 = 0.8;
pub const INFO_LOOP_OFF_ALPHA: f32 = 0.5;
pub const INFO_DELETE_ALPHA: f32 = 0.8;

/// Where a marker's info puts its controls.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct MarkerInfoLayout {
    pub width: f32,
    pub height: f32,
    pub from: Bounds,
    pub to: Bounds,
    pub swatch: Bounds,
    /// Shown only for a marker over more than one frame.
    pub loop_button: Bounds,
    pub comment: Bounds,
    pub delete: Bounds,
    pub field_radius: f32,
    pub field_label: f32,
    pub field_value: f32,
    pub comment_radius: f32,
    pub comment_text: f32,
    pub comment_alpha: f32,
    pub comment_inset_x: f32,
    pub comment_inset_y: f32,
    pub field_pad: f32,
    pub swatch_rim: f32,
    pub swatch_rim_alpha: f32,
    pub loop_off_alpha: f32,
    pub delete_alpha: f32,
}

#[uniffi::export]
pub fn marker_info_layout() -> MarkerInfoLayout {
    use crate::editor::markers::{INFO_HEIGHT as H, INFO_WIDTH as W};
    let from = Bounds { x: INFO_INSET, y: INFO_INSET, width: INFO_FIELD_WIDTH, height: INFO_FIELD_HEIGHT };
    let to = Bounds { x: from.right() + INFO_FIELD_GAP, ..from };
    let swatch =
        Bounds { x: W - INFO_SWATCH_RIGHT - INFO_SWATCH, y: INFO_INSET, width: INFO_SWATCH, height: INFO_SWATCH };
    let loop_button = Bounds {
        x: swatch.x + INFO_SWATCH / 2.0 - INFO_LOOP / 2.0,
        y: swatch.bottom() + INFO_LOOP_GAP,
        width: INFO_LOOP,
        height: INFO_LOOP,
    };
    let comment_top = from.bottom() + INFO_INSET;
    let comment =
        Bounds { x: INFO_INSET, y: comment_top, width: to.right() - INFO_INSET, height: H - INFO_INSET - comment_top };
    // the delete button: square, from the comment's right (and 4 in) to 4 from the popover's sides
    let side = W - INFO_DELETE_INSET - (comment.right() + INFO_DELETE_INSET);
    let delete = Bounds { x: W - INFO_DELETE_INSET - side, y: H - INFO_DELETE_INSET - side, width: side, height: side };
    MarkerInfoLayout {
        width: W,
        height: H,
        from,
        to,
        swatch,
        loop_button,
        comment,
        delete,
        field_radius: INFO_FIELD_RADIUS,
        field_label: INFO_FIELD_LABEL,
        field_value: INFO_FIELD_VALUE,
        comment_radius: INFO_COMMENT_RADIUS,
        comment_text: INFO_COMMENT_TEXT,
        comment_alpha: INFO_COMMENT_ALPHA,
        comment_inset_x: INFO_COMMENT_INSET_X,
        comment_inset_y: INFO_COMMENT_INSET_Y,
        field_pad: INFO_FIELD_PAD,
        swatch_rim: INFO_SWATCH_RIM,
        swatch_rim_alpha: INFO_SWATCH_RIM_ALPHA,
        loop_off_alpha: INFO_LOOP_OFF_ALPHA,
        delete_alpha: INFO_DELETE_ALPHA,
    }
}

/// Select From Markers' picker: the grid's insets (top, left, bottom, right), the gaps between its
/// rows and between cells in a row; a cell's picture (square, centred across the cell) and the gap
/// from it to the comment under it.
pub const PICKER_INSET_TOP: f32 = 20.0;
pub const PICKER_INSET_SIDE: f32 = 15.0;
pub const PICKER_INSET_BOTTOM: f32 = 50.0;
pub const PICKER_ROW_GAP: f32 = 20.0;
pub const PICKER_ITEM_GAP: f32 = 15.0;
pub const PICKER_PICTURE: f32 = 75.5;
pub const PICKER_NAME_GAP: f32 = 8.0;
/// The picker page (its ground the menus' background): the back row's middle under the panel's
/// top, the title's left, the search field's
/// sides (in from the panel's), and where the comment's capitals' middle falls below the picture.
pub const PICKER_BACK_MIDDLE: f32 = 25.75;
pub const PICKER_TITLE_X: f32 = 20.0;
pub const PICKER_SEARCH_INSET: f32 = 18.0;
pub const PICKER_NAME_MIDDLE: f32 = 20.0;

/// One cell of the picker's grid (from the grid's top left, unscrolled).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct PickerCell {
    pub cell: Bounds,
    pub picture: Bounds,
    /// The comment's line: its top and the width it may take.
    pub name: Bounds,
}

/// The picker's `count` cells in a grid `width` wide: as many columns as fit, the cells spread so
/// the gaps between them are equal (the item gap at least), rows down from the top inset.
#[uniffi::export]
pub fn marker_picker_cells(count: u32, width: f32) -> Vec<PickerCell> {
    use crate::editor::markers::{PICKER_CELL_HEIGHT as CH, PICKER_CELL_WIDTH as CW};
    let room = (width - 2.0 * PICKER_INSET_SIDE).max(CW);
    let columns = (((room + PICKER_ITEM_GAP) / (CW + PICKER_ITEM_GAP)).floor() as u32).max(1);
    let gap = if columns > 1 { (room - columns as f32 * CW) / (columns - 1) as f32 } else { 0.0 };
    (0..count)
        .map(|i| {
            let (r, k) = (i / columns, i % columns);
            let cell = Bounds {
                x: PICKER_INSET_SIDE + k as f32 * (CW + gap),
                y: PICKER_INSET_TOP + r as f32 * (CH + PICKER_ROW_GAP),
                width: CW,
                height: CH,
            };
            let picture = Bounds {
                x: cell.x + (CW - PICKER_PICTURE) / 2.0,
                y: cell.y,
                width: PICKER_PICTURE,
                height: PICKER_PICTURE,
            };
            let name = Bounds {
                x: cell.x,
                y: picture.bottom() + PICKER_NAME_GAP,
                width: CW,
                height: CH - PICKER_PICTURE - PICKER_NAME_GAP,
            };
            PickerCell { cell, picture, name }
        })
        .collect()
}

/// The picker grid's height with `count` cells `width` wide (its insets taken in).
#[uniffi::export]
pub fn marker_picker_height(count: u32, width: f32) -> f32 {
    marker_picker_cells(count, width).last().map_or(PICKER_INSET_TOP, |c| c.cell.bottom()) + PICKER_INSET_BOTTOM
}

/// The strip's and the picker page's measures, for an interface that can't read the constants.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct MarkerStripSizes {
    pub view_shift: f32,
    pub pill_radius: f32,
    pub pill_text: f32,
    pub pill_text_middle: f32,
    pub edge: f32,
    pub picker_inset_top: f32,
    pub picker_back_middle: f32,
    pub picker_title_x: f32,
    pub picker_search_inset: f32,
    pub picker_name_middle: f32,
}

#[uniffi::export]
pub fn marker_strip_sizes() -> MarkerStripSizes {
    MarkerStripSizes {
        view_shift: VIEW_SHIFT,
        pill_radius: PILL_RADIUS,
        pill_text: PILL_TEXT,
        pill_text_middle: PILL_TEXT_MIDDLE,
        edge: EDGE,
        picker_inset_top: PICKER_INSET_TOP,
        picker_back_middle: PICKER_BACK_MIDDLE,
        picker_title_x: PICKER_TITLE_X,
        picker_search_inset: PICKER_SEARCH_INSET,
        picker_name_middle: PICKER_NAME_MIDDLE,
    }
}

#[cfg(test)]
mod tests;
