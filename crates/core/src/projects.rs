//! The projects screen's and the New Project sheet's look as both interfaces draw it: sizes,
//! places and colours, in interface units (points on the reference, dp on Android, egui points on
//! the desktop). Text is placed by the middle of its capitals (`*_mid`): a line of the interface
//! font centred there sits as measured.

/// The header's height, and its buttons from the screen's right edge: the gap to the right and the
/// width of Help, Select and Import (text, centred in their frames), then the view mode, add
/// folder and add buttons (50 square).
pub const HEADER: f32 = 50.0;
pub const HEADER_TEXT: [(f32, f32); 3] = [(395.0, 46.0), (305.0, 65.0), (220.0, 60.0)];
pub const HEADER_ICONS: [f32; 3] = [145.0, 70.0, 0.0];
pub const HEADER_TEXT_SIZE: f32 = 15.75;
/// The title (34 bold) from the header's top, its left, and the back chevron and folder name.
pub const TITLE_X: f32 = 30.0;
pub const TITLE_MID: f32 = 68.5;
pub const TITLE_SIZE: f32 = 32.5;
pub const BACK_X: f32 = 27.0;
pub const BACK_NAME_X: f32 = 50.0;
/// The search field from the header's top.
pub const SEARCH_TOP: f32 = 102.0;
pub const SEARCH_HEIGHT: f32 = 36.0;
pub const SEARCH_RADIUS: f32 = 10.0;
pub const SEARCH_GLYPH_X: f32 = 10.0;
/// The grid: insets, the gap the columns keep at least, the cell's target width (wider above a
/// screen width), cells' height and the gap between rows; the thumbnail's share of the cell's
/// height, its corners and narrowest; the description's narrowest.
pub const GRID_TOP: f32 = 170.0;
pub const LIST_TOP: f32 = 150.0;
pub const INSET: f32 = 30.0;
pub const BOTTOM_INSET: f32 = 50.0;
pub const MIN_GAP: f32 = 20.0;
pub const TARGET_CELL: f32 = 250.0;
pub const TARGET_CELL_WIDE: f32 = 280.0;
pub const WIDE_LIBRARY: f32 = 1100.0;
pub const CELL_HEIGHT: f32 = 253.0;
pub const ROW_GAP: f32 = 40.0;
pub const THUMB_SHARE: f32 = 0.754_941;
pub const THUMB_RADIUS: f32 = 8.0;
pub const MIN_THUMB: f32 = 30.0;
pub const MIN_DESCRIPTION: f32 = 150.0;
/// Under the thumbnail: the name's field (top gap, height), the name's and the line's middles.
pub const NAME_GAP: f32 = 16.0;
pub const NAME_HEIGHT: f32 = 24.0;
pub const NAME_MID: f32 = 28.0;
pub const NAME_SIZE: f32 = 19.0;
pub const FOLDER_NAME_SIZE: f32 = 18.0;
pub const DETAIL_MID: f32 = 51.25;
pub const DETAIL_SIZE: f32 = 12.0;
/// The folder's picture in the thumbnail's box.
pub const FOLDER_WIDTH: f32 = 191.0;
pub const FOLDER_HEIGHT: f32 = 150.5;
/// Select mode: the check circle and where its middle sits from the cell's top, and the border a
/// checked thumbnail gets.
pub const CHECK: f32 = 24.0;
pub const CHECK_Y: f32 = 166.5;
pub const CHECK_BORDER: f32 = 4.0;
/// The list view: rows, the thumbnail (left, top gap, side), the text's left and middles.
pub const LIST_ROW: f32 = 60.0;
pub const LIST_THUMB_X: f32 = 40.0;
pub const LIST_THUMB_Y: f32 = 6.0;
pub const LIST_THUMB: f32 = 48.0;
pub const LIST_TEXT_X: f32 = 108.0;
pub const LIST_NAME_MID: f32 = 20.25;
pub const LIST_DETAIL_MID: f32 = 43.75;
/// The select bar: its height over the bottom inset, the side insets and each label's padding.
pub const SELECT_BAR: f32 = 50.0;
pub const SELECT_INSET: f32 = 20.0;
pub const SELECT_PAD: f32 = 6.5;
pub const SELECT_TEXT_SIZE: f32 = 16.5;
/// The view popover: width, rows, the padding at its ends and round its separator, the "Sort by"
/// row, the icon box and glyph, the labels' left, the arrow.
pub const POPOVER_WIDTH: f32 = 200.0;
pub const POPOVER_ROW: f32 = 40.0;
pub const POPOVER_PAD: f32 = 8.0;
pub const POPOVER_GAP: f32 = 4.0;
pub const POPOVER_SECTION: f32 = 32.0;
pub const POPOVER_ICON_X: f32 = 8.0;
pub const POPOVER_LABEL_X: f32 = 54.0;
pub const POPOVER_TEXT_SIZE: f32 = 15.25;
pub const POPOVER_SECTION_SIZE: f32 = 12.75;
pub const POPOVER_RADIUS: f32 = 14.0;
pub const ARROW: f32 = 12.5;
pub const ARROW_BASE: f32 = 18.0;
/// The Help card: width, header, rows (each with its separator), corners.
pub const HELP_WIDTH: f32 = 300.0;
pub const HELP_HEADER: f32 = 75.0;
pub const HELP_ROW: f32 = 58.0;
pub const HELP_RADIUS: f32 = 14.0;

/// The Help card's row that hands the app's log on (ours: the app's log as one text file, see
/// `applog::share`).
pub const SHARE_LOG: &str = "Share Log";

/// The Help card's rows, top to bottom: its pages and links as measured, then [`SHARE_LOG`]. (The
/// editor menu's Help shows the same card.)
pub const HELP_ROWS: [&str; 9] = [
    "Handbook",
    "Support",
    "Report an Issue",
    "Leave a Review",
    "Privacy Policy",
    "Terms of Service",
    "Licenses",
    "Imprint",
    SHARE_LOG,
];

/// What a tap on a Help card's row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum HelpAction {
    /// The card closes and the row's page shows (`help::help_page` of the row's place).
    Page,
    /// The card closes and a question comes first (`help::review_question`): Report an Issue or
    /// Leave a Review then shows that row's page.
    AskFirst,
    /// The card closes and the app's log is handed on (Android's share sheet, the desktop's save
    /// dialog).
    ShareLog,
}

/// A Help card's row: its words and what a tap on it does.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HelpRow {
    pub label: String,
    pub action: HelpAction,
}

/// [`HELP_ROWS`] with what each does, for the interfaces.
#[uniffi::export]
pub fn help_rows() -> Vec<HelpRow> {
    HELP_ROWS
        .iter()
        .map(|&label| HelpRow {
            label: label.to_owned(),
            action: match label {
                SHARE_LOG => HelpAction::ShareLog,
                "Leave a Review" => HelpAction::AskFirst,
                _ => HelpAction::Page,
            },
        })
        .collect()
}

/// The Help card's height: its header and the line under it, the rows with a separator between
/// each two, and the space under the last.
#[uniffi::export]
pub fn help_card_height() -> f32 {
    let rows = HELP_ROWS.len() as f32;
    HELP_HEADER + 1.0 + rows * HELP_ROW + (rows - 1.0) + 4.0
}

/// How far the Help card keeps from the screen's top and bottom when it doesn't fit.
pub const HELP_MARGIN: f32 = 10.0;

/// Where the Help card lies on a screen `height` tall.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct HelpCardFrame {
    /// Its top from the screen's, and its height.
    pub top: f32,
    pub height: f32,
    /// How far its rows (under the header) scroll: 0 when it fits.
    pub scroll_most: f32,
}

/// The Help card on a screen `height` tall: whole and centred while it fits with 10 above and
/// below; on a shorter screen (a phone on its side) as tall as that room, at the least the header
/// and one row, its rows scrolling under the header.
#[uniffi::export]
pub fn help_card_frame(height: f32) -> HelpCardFrame {
    let height = if height.is_finite() { height.max(0.0) } else { 0.0 };
    let full = help_card_height();
    let card = full.min(height - 2.0 * HELP_MARGIN).max(HELP_HEADER + 1.0 + HELP_ROW);
    HelpCardFrame { top: (height - card) / 2.0, height: card, scroll_most: full - card }
}

/// The New Project sheet, from its top left: size, how far above the screen's middle it sits,
/// corners, padding; the title; the fields (top, height, corners, text inset, the caption's and
/// value's middles); the FPS row; the workflow row; the presets; the buttons.
pub const SHEET_WIDTH: f32 = 403.0;
pub const SHEET_HEIGHT: f32 = 648.5;
pub const SHEET_RAISE: f32 = 5.25;
pub const SHEET_RADIUS: f32 = 10.0;
pub const SHEET_PAD: f32 = 20.0;
pub const SHEET_TITLE_MID: f32 = 31.25;
pub const SHEET_TITLE_SIZE: f32 = 19.0;
pub const NAME_TOP: f32 = 60.5;
pub const SIZE_TOP: f32 = 129.5;
pub const FIELD_HEIGHT: f32 = 50.0;
pub const FIELD_RADIUS: f32 = 8.0;
pub const FIELD_TEXT_X: f32 = 8.0;
pub const CAPTION_MID: f32 = 14.75;
pub const CAPTION_SIZE: f32 = 13.5;
pub const VALUE_MID: f32 = 34.0;
pub const VALUE_SIZE: f32 = 20.5;
pub const FIELD_GAP: f32 = 20.0;
pub const FPS_MID: f32 = 208.75;
pub const FPS_VALUE_MID: f32 = 206.25;
pub const FPS_TRACK_Y: f32 = 230.0;
pub const FPS_THUMB: f32 = 12.0;
pub const FPS_THUMB_DRAGGED: f32 = 30.0;
pub const WORKFLOW_MID: f32 = 266.0;
pub const SEGMENTS_TOP: f32 = 281.5;
pub const SEGMENTS_HEIGHT: f32 = 32.0;
pub const SEGMENT_INSET: f32 = 2.0;
pub const SEGMENT_RADIUS: f32 = 8.0;
pub const SEGMENT_TEXT_SIZE: f32 = 13.25;
pub const PRESETS_MID: f32 = 360.0;
pub const PRESETS_SIZE: f32 = 19.0;
pub const CHIPS_TOP: f32 = 387.5;
pub const CHIP_HEIGHT: f32 = 33.0;
pub const CHIP_PITCH: f32 = 43.0;
pub const CHIP_RADIUS: f32 = 4.0;
pub const CHIP_TEXT_X: f32 = 10.5;
pub const CHIP_DIVIDER: f32 = 58.0;
pub const CHIP_FPS_RIGHT: f32 = 12.0;
pub const CHIP_TEXT_SIZE: f32 = 13.0;
pub const BUTTON_HEIGHT: f32 = 44.0;
pub const CANCEL_WIDTH: f32 = 100.0;
pub const BUTTON_GAP: f32 = 10.0;
pub const CANCEL_RADIUS: f32 = 10.0;
pub const CREATE_RADIUS: f32 = 8.0;
pub const CANCEL_TEXT_SIZE: f32 = 17.0;
pub const CREATE_TEXT_SIZE: f32 = 19.0;

/// The projects screen's and the sheet's colours, `0xRRGGBB` (the dim's black as an alpha).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct ProjectsColours {
    pub background: u32,
    pub title: u32,
    pub header_text: u32,
    pub search_fill: u32,
    pub search_glyph: u32,
    pub name: u32,
    pub detail: u32,
    pub separator: u32,
    pub folder_back: u32,
    pub folder_front: u32,
    pub check_ring: u32,
    pub check_fill: u32,
    pub bar: u32,
    pub bar_text: u32,
    pub bar_text_disabled: u32,
    pub popover_border: u32,
    pub popover_separator: u32,
    pub help_fill: u32,
    pub help_border: u32,
    pub help_title: u32,
    pub help_version: u32,
    pub help_row: u32,
    pub help_separator: u32,
    pub dim: f32,
    pub sheet: u32,
    pub field_border: u32,
    pub caption: u32,
    pub value: u32,
    pub slider_fill: u32,
    pub slider_track: u32,
    pub segments: u32,
    pub segment_selected: u32,
    pub presets_title: u32,
    pub chip: u32,
    pub chip_text: u32,
    pub chip_divider: u32,
    pub cancel: u32,
    pub create: u32,
    pub create_text: u32,
    /// Every alert (`alert`): the card and its hairline edge, a button, the title, the message, a
    /// button's label and a destructive one's.
    pub alert_fill: u32,
    pub alert_edge: u32,
    pub alert_button: u32,
    pub alert_title: u32,
    pub alert_message: u32,
    pub alert_label: u32,
    pub alert_destructive: u32,
}

pub const COLOURS: ProjectsColours = ProjectsColours {
    background: 0x232323,
    title: 0xEEEEEE,
    header_text: 0xB2B2B2,
    search_fill: 0x373737,
    search_glyph: 0x929292,
    name: 0xEEEEEE,
    detail: 0x898989,
    separator: 0x373737,
    folder_back: 0x76B1C1,
    folder_front: 0x7CBDCF,
    check_ring: 0xD6D6D6,
    check_fill: 0x7EC1D2,
    bar: 0x1E1E1E,
    bar_text: 0xB0B0B0,
    bar_text_disabled: 0x515151,
    popover_border: 0x373737,
    popover_separator: 0x3C3C3E,
    help_fill: 0x282828,
    help_border: 0x3C3C3C,
    help_title: 0x8B8B8B,
    help_version: 0x777777,
    help_row: 0xC6C6C6,
    help_separator: 0x3E3E40,
    dim: 0.486,
    sheet: 0x232323,
    field_border: 0x4C4C4C,
    caption: 0xB2B2B2,
    value: 0xFFFFFF,
    slider_fill: 0xEEEEEE,
    slider_track: 0x606060,
    segments: 0x383838,
    segment_selected: 0x737373,
    presets_title: 0xC5C5C5,
    chip: 0x2D2D2D,
    chip_text: 0xA1A1A1,
    chip_divider: 0x353535,
    cancel: 0x373737,
    create: 0x59828C,
    create_text: 0xDFE3E4,
    alert_fill: 0x181818,
    alert_edge: 0x343434,
    alert_button: 0x313131,
    alert_title: 0xF3F3F3,
    alert_message: 0xA2A2A2,
    alert_label: 0xFFFFFF,
    alert_destructive: 0xFE4346,
};

/// The projects screen in the light theme: the same recipe over the light grounds.
pub const COLOURS_LIGHT: ProjectsColours = ProjectsColours {
    background: 0xD2D2D2,
    title: 0x202020,
    header_text: 0x555555,
    search_fill: 0xC0C0C0,
    search_glyph: 0x707070,
    name: 0x202020,
    detail: 0x797979,
    separator: 0xC0C0C0,
    folder_back: 0x1678F6,
    folder_front: 0x0771F9,
    check_ring: 0xD6D6D6,
    check_fill: 0x016EFA,
    bar: 0xC8C8C8,
    bar_text: 0x525252,
    bar_text_disabled: 0x9E9E9E,
    popover_border: 0xC0C0C0,
    popover_separator: 0xC0C0C2,
    help_fill: 0xE7E7E7,
    help_border: 0xD3D3D3,
    help_title: 0x848484,
    help_version: 0x979797,
    help_row: 0x484848,
    help_separator: 0xD3D3D5,
    dim: 0.2,
    sheet: 0xD2D2D2,
    field_border: 0xAEAEAE,
    caption: 0x555555,
    value: 0x000000,
    slider_fill: 0x4D4D4D,
    slider_track: 0xAAAAAA,
    segments: 0xCFCFCF,
    segment_selected: 0xFFFFFF,
    presets_title: 0x444444,
    chip: 0xC9C9C9,
    chip_text: 0x646464,
    chip_divider: 0xC2C2C2,
    cancel: 0xC0C0C0,
    create: 0x1E7DF2,
    create_text: 0xE9F2FE,
    // not measured: a light card, its buttons a step darker, dark text, the light theme's red
    alert_fill: 0xF2F2F2,
    alert_edge: 0xDADADA,
    alert_button: 0xE1E1E1,
    alert_title: 0x101010,
    alert_message: 0x6E6E6E,
    alert_label: 0x101010,
    alert_destructive: 0xFF383C,
};

/// The projects screen's colours in the theme Settings picks (`light`: Light).
#[uniffi::export]
pub fn projects_colours_for(light: bool) -> ProjectsColours {
    if light { COLOURS_LIGHT } else { COLOURS }
}

/// Where the grid's cells go on a screen `width` wide.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct GridLayout {
    pub columns: u32,
    pub cell_width: f32,
    /// Between columns.
    pub gap: f32,
    /// Between a row's top and the next one's.
    pub pitch: f32,
    pub thumb_height: f32,
}

/// The grid on a screen `width` wide: as many cells of the target width as fit with at least the
/// gap between them, the leftover shared out among them.
#[uniffi::export]
pub fn grid_layout(width: f32) -> GridLayout {
    let width = if width.is_finite() { width.max(0.0) } else { 0.0 };
    let available = (width - 2.0 * INSET).max(1.0);
    let target = if width <= WIDE_LIBRARY { TARGET_CELL } else { TARGET_CELL_WIDE };
    let mut n = (available / target).floor().max(1.0) as u32;
    while n > 1 && gap_for(available, target, n) < MIN_GAP {
        n -= 1;
    }
    let cell_width = (available - MIN_GAP * (n - 1) as f32) / n as f32;
    GridLayout {
        columns: n,
        cell_width,
        gap: MIN_GAP,
        pitch: CELL_HEIGHT + ROW_GAP,
        thumb_height: CELL_HEIGHT * THUMB_SHARE,
    }
}

fn gap_for(available: f32, target: f32, n: u32) -> f32 {
    if n <= 1 { f32::INFINITY } else { (available - target * n as f32) / (n - 1) as f32 }
}

/// A thumbnail's left (from its cell's left) and width in a cell `cell_width` wide, for a canvas
/// `width` × `height`: as tall as the thumbnail row, as wide as the canvas's shape gives (between
/// the narrowest and the cell), centred.
#[uniffi::export]
pub fn thumb_frame(cell_width: f32, width: u32, height: u32) -> Vec<f32> {
    let aspect = width.max(1) as f32 / height.max(1) as f32;
    let w = (CELL_HEIGHT * THUMB_SHARE * aspect).clamp(MIN_THUMB, cell_width.max(MIN_THUMB));
    vec![(cell_width - w) / 2.0, w]
}

/// The name and line's left (from the cell's left) and width under a thumbnail `thumb_width` wide:
/// as wide as it, never narrower than the description's narrowest, centred.
#[uniffi::export]
pub fn description_frame(cell_width: f32, thumb_width: f32) -> Vec<f32> {
    let w = thumb_width.max(MIN_DESCRIPTION).min(cell_width.max(MIN_DESCRIPTION));
    vec![(cell_width - w) / 2.0, w]
}

/// The select bar's labels' left edges, for labels `widths` wide (their text), on a screen `width`
/// wide: the first and last at the sides' insets, the same gap between each.
#[uniffi::export]
pub fn select_bar_layout(width: f32, widths: Vec<f32>) -> Vec<f32> {
    let frames: Vec<f32> = widths.iter().map(|w| w.max(0.0) + 2.0 * SELECT_PAD).collect();
    let total: f32 = frames.iter().sum();
    let gaps = frames.len().saturating_sub(1).max(1) as f32;
    let gap = ((width - 2.0 * SELECT_INSET - total) / gaps).max(0.0);
    let mut x = SELECT_INSET;
    frames
        .iter()
        .map(|f| {
            let at = x + SELECT_PAD;
            x += f + gap;
            at
        })
        .collect()
}

/// The New Project sheet's top left on a screen `width` × `height` (where it has the room: see
/// [`sheet_frame`]).
#[uniffi::export]
pub fn sheet_origin(width: f32, height: f32) -> Vec<f32> {
    vec![((width - SHEET_WIDTH) / 2.0).max(0.0), ((height - SHEET_HEIGHT) / 2.0 - SHEET_RAISE).max(0.0)]
}

/// The gap the sheet keeps over the keyboard, and from the screen's top and bottom when the
/// screen is shorter than the sheet.
pub const SHEET_KEYBOARD_GAP: f32 = 10.0;
pub const SHEET_MARGIN: f32 = 10.0;

/// A screen narrower than the sheet with its padding each side shows it filling the screen,
/// its corners square (a window that narrow is a compact one).
pub const SHEET_FULL_BELOW: f32 = SHEET_WIDTH + 2.0 * SHEET_PAD;

/// The backing behind Cancel and Create, in the sheet's colour, starts this far above them: the
/// rows scroll under it.
pub const BUTTONS_BACKING: f32 = 4.0;

/// The least the sheet is made, however little room the keyboard leaves: its buttons and a field.
pub const SHEET_LEAST: f32 = 2.0 * SHEET_PAD + BUTTON_HEIGHT + BUTTONS_BACKING + FIELD_HEIGHT;

/// Where the New Project sheet lies, from the screen's top left: as measured where it has the
/// room; on a short screen as tall as the room left, its rows (the title to the presets) scrolling
/// under its buttons, which keep to its bottom over a backing in its colour; on a narrow screen
/// filling it. The rows keep their places (from the sheet's top, scrolled) and widths (the width
/// less the padding each side).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct SheetFrame {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    /// The rows' width.
    pub inner: f32,
    /// How far the rows scroll (0 when all of them show) and how tall they are: shown down to
    /// `rows_bottom` (from the sheet's top), they scroll by the difference.
    pub scroll_most: f32,
    pub rows_height: f32,
    pub rows_bottom: f32,
    /// The buttons' top, from the sheet's top.
    pub buttons_top: f32,
}

/// The New Project sheet on a screen `width` × `height` whose bottom `keyboard` covers (0: none):
/// centred, as measured, where there is room; past the keyboard, raised to end 10 over it as far
/// as the screen's top allows (Create in sight), and made shorter than that, its rows scrolling,
/// when even that leaves too little room; 10 from the top and bottom of a screen shorter than it
/// (shorter still over the keyboard, never under [`SHEET_LEAST`]); filling a screen narrower than
/// [`SHEET_FULL_BELOW`] down to the keyboard.
#[uniffi::export]
pub fn sheet_frame(width: f32, height: f32, keyboard: f32) -> SheetFrame {
    let fin = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
    let (width, height, keyboard) = (fin(width), fin(height), fin(keyboard));
    let full = width < SHEET_FULL_BELOW;
    let (left, top, w, h, radius) = if full {
        let h = (height - keyboard).max(SHEET_LEAST.min(height));
        (0.0, 0.0, width, h, 0.0)
    } else {
        // the room: the screen within its margins, and above the keyboard
        let room_bottom = (height - SHEET_MARGIN).min(height - keyboard - SHEET_KEYBOARD_GAP);
        let room = room_bottom - SHEET_MARGIN;
        let h = SHEET_HEIGHT.min(room).max(SHEET_LEAST.min(SHEET_HEIGHT));
        let centred = (height - SHEET_HEIGHT) / 2.0 - SHEET_RAISE;
        let top = centred.min(room_bottom - h).max(SHEET_MARGIN);
        (((width - SHEET_WIDTH) / 2.0).max(0.0), top, SHEET_WIDTH, h, SHEET_RADIUS)
    };
    let buttons_top = h - SHEET_PAD - BUTTON_HEIGHT;
    let rows_bottom = (buttons_top - BUTTONS_BACKING).max(0.0);
    let rows_height = SHEET_HEIGHT - SHEET_PAD - BUTTON_HEIGHT - BUTTONS_BACKING;
    SheetFrame {
        left,
        top,
        width: w,
        height: h,
        radius,
        inner: (w - 2.0 * SHEET_PAD).max(0.0),
        scroll_most: (rows_height - rows_bottom).max(0.0),
        rows_height,
        rows_bottom,
        buttons_top,
    }
}

/// The sheet's rows scrolled to `scroll` kept within how far they scroll in `frame`.
#[uniffi::export]
pub fn sheet_scroll_within(frame: SheetFrame, scroll: f32) -> f32 {
    if scroll.is_finite() { scroll.clamp(0.0, frame.scroll_most) } else { 0.0 }
}

/// The view popover's height: Grid and List, the separator, "Sort by" and the four orders.
#[uniffi::export]
pub fn view_popover_height() -> f32 {
    2.0 * POPOVER_PAD + 6.0 * POPOVER_ROW + 2.0 * POPOVER_GAP + 1.0 + POPOVER_SECTION
}

/// The sizes above, for an interface that can't read constants.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct ProjectsSizes {
    pub header: f32,
    pub header_text_size: f32,
    pub title_x: f32,
    pub title_mid: f32,
    pub title_size: f32,
    pub back_x: f32,
    pub back_name_x: f32,
    pub search_top: f32,
    pub search_height: f32,
    pub search_radius: f32,
    pub search_glyph_x: f32,
    pub grid_top: f32,
    pub list_top: f32,
    pub inset: f32,
    pub bottom_inset: f32,
    pub thumb_radius: f32,
    pub name_gap: f32,
    pub name_height: f32,
    pub name_mid: f32,
    pub name_size: f32,
    pub folder_name_size: f32,
    pub detail_mid: f32,
    pub detail_size: f32,
    pub folder_width: f32,
    pub folder_height: f32,
    pub check: f32,
    pub check_y: f32,
    pub check_border: f32,
    pub list_row: f32,
    pub list_thumb_x: f32,
    pub list_thumb_y: f32,
    pub list_thumb: f32,
    pub list_text_x: f32,
    pub list_name_mid: f32,
    pub list_detail_mid: f32,
    pub select_bar: f32,
    pub select_text_size: f32,
    pub popover_width: f32,
    pub popover_row: f32,
    pub popover_pad: f32,
    pub popover_gap: f32,
    pub popover_section: f32,
    pub popover_icon_x: f32,
    pub popover_label_x: f32,
    pub popover_text_size: f32,
    pub popover_section_size: f32,
    pub popover_radius: f32,
    pub arrow: f32,
    pub arrow_base: f32,
    pub help_width: f32,
    pub help_header: f32,
    pub help_row: f32,
    pub help_radius: f32,
    pub drag_lift: f32,
    pub sheet_width: f32,
    pub sheet_height: f32,
    pub sheet_radius: f32,
    pub sheet_pad: f32,
    pub sheet_title_mid: f32,
    pub sheet_title_size: f32,
    pub name_top: f32,
    pub size_top: f32,
    pub field_height: f32,
    pub field_radius: f32,
    pub field_text_x: f32,
    pub caption_mid: f32,
    pub caption_size: f32,
    pub value_mid: f32,
    pub value_size: f32,
    pub field_gap: f32,
    pub fps_mid: f32,
    pub fps_value_mid: f32,
    pub fps_track_y: f32,
    pub fps_thumb: f32,
    pub fps_thumb_dragged: f32,
    pub workflow_mid: f32,
    pub segments_top: f32,
    pub segments_height: f32,
    pub segment_inset: f32,
    pub segment_radius: f32,
    pub segment_text_size: f32,
    pub presets_mid: f32,
    pub presets_size: f32,
    pub chips_top: f32,
    pub chip_height: f32,
    pub chip_pitch: f32,
    pub chip_radius: f32,
    pub chip_text_x: f32,
    pub chip_divider: f32,
    pub chip_fps_right: f32,
    pub chip_text_size: f32,
    pub button_height: f32,
    pub cancel_width: f32,
    pub button_gap: f32,
    pub cancel_radius: f32,
    pub create_radius: f32,
    pub cancel_text_size: f32,
    pub create_text_size: f32,
}

#[uniffi::export]
pub fn projects_sizes() -> ProjectsSizes {
    ProjectsSizes {
        header: HEADER,
        header_text_size: HEADER_TEXT_SIZE,
        title_x: TITLE_X,
        title_mid: TITLE_MID,
        title_size: TITLE_SIZE,
        back_x: BACK_X,
        back_name_x: BACK_NAME_X,
        search_top: SEARCH_TOP,
        search_height: SEARCH_HEIGHT,
        search_radius: SEARCH_RADIUS,
        search_glyph_x: SEARCH_GLYPH_X,
        grid_top: GRID_TOP,
        list_top: LIST_TOP,
        inset: INSET,
        bottom_inset: BOTTOM_INSET,
        thumb_radius: THUMB_RADIUS,
        name_gap: NAME_GAP,
        name_height: NAME_HEIGHT,
        name_mid: NAME_MID,
        name_size: NAME_SIZE,
        folder_name_size: FOLDER_NAME_SIZE,
        detail_mid: DETAIL_MID,
        detail_size: DETAIL_SIZE,
        folder_width: FOLDER_WIDTH,
        folder_height: FOLDER_HEIGHT,
        check: CHECK,
        check_y: CHECK_Y,
        check_border: CHECK_BORDER,
        list_row: LIST_ROW,
        list_thumb_x: LIST_THUMB_X,
        list_thumb_y: LIST_THUMB_Y,
        list_thumb: LIST_THUMB,
        list_text_x: LIST_TEXT_X,
        list_name_mid: LIST_NAME_MID,
        list_detail_mid: LIST_DETAIL_MID,
        select_bar: SELECT_BAR,
        select_text_size: SELECT_TEXT_SIZE,
        popover_width: POPOVER_WIDTH,
        popover_row: POPOVER_ROW,
        popover_pad: POPOVER_PAD,
        popover_gap: POPOVER_GAP,
        popover_section: POPOVER_SECTION,
        popover_icon_x: POPOVER_ICON_X,
        popover_label_x: POPOVER_LABEL_X,
        popover_text_size: POPOVER_TEXT_SIZE,
        popover_section_size: POPOVER_SECTION_SIZE,
        popover_radius: POPOVER_RADIUS,
        arrow: ARROW,
        arrow_base: ARROW_BASE,
        help_width: HELP_WIDTH,
        help_header: HELP_HEADER,
        help_row: HELP_ROW,
        help_radius: HELP_RADIUS,
        drag_lift: DRAG_LIFT,
        sheet_width: SHEET_WIDTH,
        sheet_height: SHEET_HEIGHT,
        sheet_radius: SHEET_RADIUS,
        sheet_pad: SHEET_PAD,
        sheet_title_mid: SHEET_TITLE_MID,
        sheet_title_size: SHEET_TITLE_SIZE,
        name_top: NAME_TOP,
        size_top: SIZE_TOP,
        field_height: FIELD_HEIGHT,
        field_radius: FIELD_RADIUS,
        field_text_x: FIELD_TEXT_X,
        caption_mid: CAPTION_MID,
        caption_size: CAPTION_SIZE,
        value_mid: VALUE_MID,
        value_size: VALUE_SIZE,
        field_gap: FIELD_GAP,
        fps_mid: FPS_MID,
        fps_value_mid: FPS_VALUE_MID,
        fps_track_y: FPS_TRACK_Y,
        fps_thumb: FPS_THUMB,
        fps_thumb_dragged: FPS_THUMB_DRAGGED,
        workflow_mid: WORKFLOW_MID,
        segments_top: SEGMENTS_TOP,
        segments_height: SEGMENTS_HEIGHT,
        segment_inset: SEGMENT_INSET,
        segment_radius: SEGMENT_RADIUS,
        segment_text_size: SEGMENT_TEXT_SIZE,
        presets_mid: PRESETS_MID,
        presets_size: PRESETS_SIZE,
        chips_top: CHIPS_TOP,
        chip_height: CHIP_HEIGHT,
        chip_pitch: CHIP_PITCH,
        chip_radius: CHIP_RADIUS,
        chip_text_x: CHIP_TEXT_X,
        chip_divider: CHIP_DIVIDER,
        chip_fps_right: CHIP_FPS_RIGHT,
        chip_text_size: CHIP_TEXT_SIZE,
        button_height: BUTTON_HEIGHT,
        cancel_width: CANCEL_WIDTH,
        button_gap: BUTTON_GAP,
        cancel_radius: CANCEL_RADIUS,
        create_radius: CREATE_RADIUS,
        cancel_text_size: CANCEL_TEXT_SIZE,
        create_text_size: CREATE_TEXT_SIZE,
    }
}

/// How long the cells take to scroll a new project into sight (not measured: the system's own
/// scroll animation).
pub const SCROLL_TO_SECONDS: f32 = 0.3;

/// How tall the cells' content is (from the top of the area under the search field) with `count`
/// cells on a screen `width` wide: the grid's rows with the space above the first and under the
/// last, or the list's rows.
#[uniffi::export]
pub fn content_height(width: f32, list: bool, count: u32) -> f32 {
    if list {
        count as f32 * LIST_ROW
    } else {
        let g = grid_layout(width);
        let rows = count.div_ceil(g.columns.max(1)) as f32;
        GRID_TOP - LIST_TOP + rows * g.pitch - ROW_GAP + BOTTOM_INSET
    }
}

/// Cell `index`'s top and bottom in the cells' content (a grid cell its whole height, a list row
/// its whole row).
fn cell_span(width: f32, list: bool, index: u32) -> (f32, f32) {
    if list {
        let top = index as f32 * LIST_ROW;
        (top, top + LIST_ROW)
    } else {
        let g = grid_layout(width);
        let top = GRID_TOP - LIST_TOP + (index / g.columns.max(1)) as f32 * g.pitch;
        (top, top + CELL_HEIGHT)
    }
}

/// The scroll that brings cell `index` (of `count`) into sight in the cells' area, `height` tall
/// on a screen `width` wide, scrolled `scroll` now: as it is while the cell shows whole, else moved
/// as little as brings it in (its top to the area's top when it is above or taller than the area,
/// its bottom to the area's bottom when it is below), within the content's ends.
#[uniffi::export]
pub fn scroll_to_show(width: f32, height: f32, list: bool, count: u32, index: u32, scroll: f32) -> f32 {
    let height = if height.is_finite() { height.max(0.0) } else { 0.0 };
    let most = (content_height(width, list, count) - height).max(0.0);
    let scroll = if scroll.is_finite() { scroll.clamp(0.0, most) } else { 0.0 };
    if index >= count {
        return scroll;
    }
    let (top, bottom) = cell_span(width, list, index);
    let to = if top < scroll || bottom - top > height {
        top
    } else if bottom > scroll + height {
        bottom - height
    } else {
        scroll
    };
    to.clamp(0.0, most)
}

/// Where a scroll from `from` to `to` is `elapsed` seconds after it began: eased in and out over
/// [`SCROLL_TO_SECONDS`], then exactly `to` (so an interface knows it is over).
#[uniffi::export]
pub fn scroll_between(from: f32, to: f32, elapsed: f32) -> f32 {
    let t = if elapsed.is_finite() { (elapsed / SCROLL_TO_SECONDS).max(0.0) } else { 1.0 };
    if t >= 1.0 { to } else { from + (to - from) * t * t * (3.0 - 2.0 * t) }
}

/// A drag resting on a folder opens it only over the middle of its cell: this far in from each
/// side, as a share of the cell's width and height. The dragged picture is lifted this much larger.
pub const DROP_MIDDLE: f32 = 0.2;
pub const DRAG_LIFT: f32 = 1.1;

/// A cell under a point: its place in the list, and whether the point is in its middle part.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct CellHit {
    pub index: u32,
    pub middle: bool,
}

/// Which cell is under a point `x`, `y` of a screen `width` wide, `y` from the top of the cells'
/// area (under the search field) with the scroll taken in; none over the gaps between cells or
/// past the last. A grid cell is its thumbnail's row and the name and line under it (its whole
/// height); a list row its whole width less the inset at the right.
#[uniffi::export]
pub fn cell_at(width: f32, list: bool, count: u32, x: f32, y: f32) -> Option<CellHit> {
    if !x.is_finite() || !y.is_finite() || y < 0.0 {
        return None;
    }
    let inside = |u: f32, v: f32| {
        (DROP_MIDDLE..=1.0 - DROP_MIDDLE).contains(&u) && (DROP_MIDDLE..=1.0 - DROP_MIDDLE).contains(&v)
    };
    let (index, middle) = if list {
        let right = width - INSET;
        if x < 0.0 || x > right {
            return None;
        }
        let row = (y / LIST_ROW).floor();
        (row as u32, inside(x / right, (y - row * LIST_ROW) / LIST_ROW))
    } else {
        let g = grid_layout(width);
        let top = y - (GRID_TOP - LIST_TOP);
        let (dx, row) = (x - INSET, (top / g.pitch).floor());
        let dy = top - row * g.pitch;
        if top < 0.0 || dx < 0.0 || dy > CELL_HEIGHT {
            return None;
        }
        let col = (dx / (g.cell_width + g.gap)).floor();
        let cx = dx - col * (g.cell_width + g.gap);
        if col >= g.columns as f32 || cx > g.cell_width {
            return None;
        }
        (row as u32 * g.columns + col as u32, inside(cx / g.cell_width, dy / CELL_HEIGHT))
    };
    (index < count).then_some(CellHit { index, middle })
}

/// Whether a point `x`, `y` (from the cells' area's top left, a screen `width` wide) is on the
/// open folder's title: its line, from the chevron to the right inset.
pub fn title_hit(width: f32, x: f32, y: f32) -> bool {
    let mid = TITLE_MID - LIST_TOP;
    (mid - HEADER / 2.0..=mid + HEADER / 2.0).contains(&y) && (TITLE_X - 10.0..=width - INSET).contains(&x)
}

/// The header's buttons' left edges on a screen `width` wide: Help, Select, Import, view mode, add
/// folder, add.
#[uniffi::export]
pub fn header_positions(width: f32) -> Vec<f32> {
    let mut out: Vec<f32> = HEADER_TEXT.iter().map(|(gap, w)| width - gap - w).collect();
    out.extend(HEADER_ICONS.iter().map(|gap| width - gap - 50.0));
    out
}

/// The header's text buttons' widths: Help, Select (Done in select mode), Import.
#[uniffi::export]
pub fn header_text_widths() -> Vec<f32> {
    HEADER_TEXT.iter().map(|(_, w)| *w).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_card_ends_with_share_log_under_its_eight_rows() {
        let rows = help_rows();
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels.len(), 9);
        assert_eq!(labels[..2], ["Handbook", "Support"]);
        assert_eq!(labels[7], "Imprint");
        assert_eq!(labels[8], "Share Log");
        // each row its page, Leave a Review asking first, Share Log handing on the log
        let actions: Vec<HelpAction> = rows.iter().map(|r| r.action).collect();
        let mut want = vec![HelpAction::Page; 9];
        want[3] = HelpAction::AskFirst;
        want[8] = HelpAction::ShareLog;
        assert_eq!(actions, want);
        assert_eq!(rows[8].action, HelpAction::ShareLog);
        // 75 + 1 + 9 × 58 + 8 + 4 (the eight rows alone: 551)
        assert_eq!(help_card_height(), 610.0);
        // whole and centred on a tall screen; on a phone on its side (411 dp at 72 %: 571) 551 tall,
        // its rows scrolling the 59 left; never shorter than the header and a row
        assert_eq!(help_card_frame(834.0), HelpCardFrame { top: 112.0, height: 610.0, scroll_most: 0.0 });
        assert_eq!(help_card_frame(630.0), HelpCardFrame { top: 10.0, height: 610.0, scroll_most: 0.0 });
        let phone = help_card_frame(571.0);
        assert_eq!((phone.top, phone.height, phone.scroll_most), (10.0, 551.0, 59.0));
        assert_eq!(help_card_frame(50.0).height, 134.0);
        assert_eq!(help_card_frame(f32::NAN).height, 134.0);
    }

    #[test]
    fn the_grid_has_two_columns_upright_and_three_on_its_side() {
        // portrait, as measured: two cells of 332, 20 apart, rows 293 apart, thumbnails 191 tall
        let g = grid_layout(744.0);
        assert_eq!((g.columns, g.cell_width, g.gap, g.pitch), (2, 332.0, 20.0, 293.0));
        assert!((g.thumb_height - 191.0).abs() < 0.01);
        // landscape: three cells of 344.3; a 16:9 thumbnail 340 wide, centred (x 32.4, 396.7, 761)
        let g = grid_layout(1133.0);
        assert_eq!(g.columns, 3);
        assert!((g.cell_width - 344.333).abs() < 0.01);
        let f = thumb_frame(g.cell_width, 1920, 1080);
        assert!((f[1] - 339.6).abs() < 0.1 && (INSET + f[0] - 32.4).abs() < 0.1);
        // portrait cuts it to the cell; a square one is as wide as tall, the name 191 wide too
        assert_eq!(thumb_frame(332.0, 1920, 1080), [0.0, 332.0]);
        let sq = thumb_frame(332.0, 2048, 2048);
        assert!((sq[1] - 191.0).abs() < 0.01);
        assert!((description_frame(332.0, sq[1])[1] - 191.0).abs() < 0.01);
        assert_eq!(description_frame(332.0, 40.0), [91.0, 150.0]);
        assert_eq!(grid_layout(100.0).columns, 1);
        assert_eq!(grid_layout(f32::NAN).columns, 1);
        assert_eq!(grid_layout(3000.0).columns, 9);
    }

    #[test]
    fn a_point_finds_the_cell_under_it() {
        // portrait grid: two cells of 332 from x 30 and 382, rows 293 apart from 20 under the area
        let at = |list, x, y| cell_at(744.0, list, if list { 3 } else { 5 }, x, y);
        let index = |list, x, y| at(list, x, y).map(|h| h.index);
        assert_eq!(index(false, 40.0, 25.0), Some(0));
        assert_eq!(index(false, 400.0, 25.0), Some(1));
        assert_eq!(index(false, 40.0, 20.0 + 293.0 + 100.0), Some(2));
        // the name under the thumbnail is the cell's too; the gaps aren't
        assert_eq!(index(false, 100.0, 20.0 + 250.0), Some(0));
        assert_eq!(index(false, 100.0, 20.0 + 260.0), None);
        assert_eq!(index(false, 372.0, 100.0), None);
        assert_eq!(index(false, 10.0, 100.0), None);
        assert_eq!(index(false, 100.0, 10.0), None);
        // past the last cell
        assert_eq!(index(false, 400.0, 20.0 + 2.0 * 293.0 + 5.0), None);
        // the middle part: 20 % to 80 % of the cell's 332 × 253 both ways
        let middle = |x, y| at(false, x, y).is_some_and(|h| h.middle);
        assert!(middle(30.0 + 166.0, 20.0 + 126.5));
        assert!(middle(30.0 + 66.5, 20.0 + 50.7) && middle(30.0 + 265.5, 20.0 + 202.3));
        assert!(!middle(30.0 + 66.0, 20.0 + 126.5) && !middle(30.0 + 166.0, 20.0 + 50.0));
        assert!(!middle(30.0 + 266.0, 20.0 + 126.5) && !middle(30.0 + 166.0, 20.0 + 203.0));
        // the list: rows of 60
        assert_eq!(index(true, 300.0, 130.0), Some(2));
        assert_eq!(index(true, 300.0, 181.0), None);
        assert_eq!(index(true, 720.0, 10.0), None);
        assert_eq!(index(true, f32::NAN, 10.0), None);
        assert!(at(true, 357.0, 150.0).is_some_and(|h| h.middle));
        // the title: its line above the area (its middle 81.5 above it), from 20 in to the inset
        assert!(title_hit(744.0, 100.0, -81.5) && title_hit(744.0, 20.0, -106.5) && title_hit(744.0, 714.0, -56.5));
        assert!(!title_hit(744.0, 100.0, -50.0) && !title_hit(744.0, 10.0, -81.5) && !title_hit(744.0, 720.0, -81.5));
    }

    #[test]
    fn the_header_and_select_bar_sit_as_measured() {
        let x = header_positions(744.0);
        assert_eq!(x, [303.0, 374.0, 464.0, 549.0, 624.0, 694.0]);
        // Edit, Rename, Export, Duplicate, Delete: frames at 20, 158, 327, 485, 665
        let at = select_bar_layout(744.0, vec![28.0, 58.0, 48.0, 69.0, 46.0]);
        for (got, want) in at.iter().zip([20.0, 158.0, 327.0, 485.0, 665.0]) {
            assert!((got - SELECT_PAD - want).abs() < 1.5, "{got} vs {want}");
        }
        // the sheet: 403 wide, from y 237 on the iPad's portrait screen
        assert_eq!(sheet_origin(744.0, 1133.0), [170.5, 237.0]);
        assert_eq!(sheet_origin(640.0, 1024.0), [118.5, 182.5]);
        // the popover, 297 tall (y 94 to 391)
        assert!((view_popover_height() - 297.0).abs() < 0.5);
    }

    /// The sheet's place, size and scroll: `(left, top, width, height, radius, scroll_most)`.
    fn frame_of(w: f32, h: f32, keyboard: f32) -> (f32, f32, f32, f32, f32, f32) {
        let f = sheet_frame(w, h, keyboard);
        (f.left, f.top, f.width, f.height, f.radius, f.scroll_most)
    }

    #[test]
    fn the_new_project_sheet_fits_short_and_narrow_screens_its_rows_scrolling_under_its_buttons() {
        // where it has the room, as measured (the iPad's portrait screen) and nothing scrolls; the
        // rows end under the buttons' backing (4 over them, 20 + 44 from the bottom), the last
        // preset chip (387.5 + 3 × 43 + 33 = 549.5) above it
        let f = sheet_frame(744.0, 1133.0, 0.0);
        assert_eq!(frame_of(744.0, 1133.0, 0.0), (170.5, 237.0, 403.0, 648.5, 10.0, 0.0));
        assert_eq!((f.inner, f.buttons_top, f.rows_bottom, f.rows_height), (363.0, 584.5, 580.5, 580.5));
        assert!(CHIPS_TOP + 3.0 * CHIP_PITCH + CHIP_HEIGHT <= f.rows_bottom);
        assert_eq!(frame_of(1133.0, 744.0, 0.0), (365.0, 42.5, 403.0, 648.5, 10.0, 0.0));
        // over a keyboard: a 300 tall one, raised to end 10 over it (from 182.5 to 65.5); the
        // Legion's portrait keyboard (372 of 1024), too tall for it: 10 from the top, 10 over the
        // keyboard, its rows scrolling the 16.5 it lacks; a landscape one leaves 320
        assert_eq!(frame_of(640.0, 1024.0, 300.0), (118.5, 65.5, 403.0, 648.5, 10.0, 0.0));
        assert_eq!(frame_of(640.0, 1024.0, 372.0), (118.5, 10.0, 403.0, 632.0, 10.0, 16.5));
        assert_eq!(frame_of(1024.0, 640.0, 300.0), (310.5, 10.0, 403.0, 320.0, 10.0, 328.5));
        assert_eq!(sheet_frame(640.0, 1024.0, f32::NAN), sheet_frame(640.0, 1024.0, 0.0));
        // the tester's phone in landscape (1273 x 571 at 72 %) and a desktop window 480 tall: 10
        // from the top and the bottom, Create on the screen, the rows scrolling what is missing
        for (w, h, top_of_create) in [(1273.0, 571.0, 497.0), (640.0, 480.0, 406.0)] {
            let f = sheet_frame(w, h, 0.0);
            assert_eq!((f.top, f.height, f.scroll_most), (10.0, h - 20.0, SHEET_HEIGHT - (h - 20.0)));
            assert_eq!(f.top + f.buttons_top, top_of_create);
            assert!(f.top + f.buttons_top + BUTTON_HEIGHT <= h - SHEET_MARGIN);
            // scrolled to its end the last chip shows above the backing
            assert!(CHIPS_TOP + 3.0 * CHIP_PITCH + CHIP_HEIGHT - f.scroll_most <= f.rows_bottom);
            assert_eq!(f.rows_bottom + f.scroll_most, f.rows_height);
        }
        // between a screen it fits with its margins and one it doesn't, no jump
        let tall = sheet_frame(800.0, SHEET_HEIGHT + 2.0 * SHEET_MARGIN, 0.0);
        assert_eq!((tall.top, tall.height, tall.scroll_most), (10.0, SHEET_HEIGHT, 0.0));
        let a = sheet_frame(800.0, 675.0, 0.0);
        assert_eq!((a.top, a.height), (10.0, SHEET_HEIGHT));
        // a phone held upright (411 wide): filling the screen, square, the rows as wide as it less
        // 20 each side, Create 20 from its bottom; down to the keyboard when one shows
        let f = sheet_frame(411.0, 917.0, 0.0);
        assert_eq!(frame_of(411.0, 917.0, 0.0), (0.0, 0.0, 411.0, 917.0, 0.0, 0.0));
        assert_eq!((f.inner, f.buttons_top), (371.0, 853.0));
        let f = sheet_frame(411.0, 917.0, 400.0);
        assert_eq!((f.height, f.buttons_top, f.scroll_most), (517.0, 453.0, 131.5));
        // however little room the keyboard leaves, a field and the buttons
        assert_eq!(sheet_frame(800.0, 300.0, 280.0).height, SHEET_LEAST);
        assert_eq!(sheet_frame(411.0, 300.0, 280.0).height, SHEET_LEAST);
        // the scroll kept within
        let f = sheet_frame(640.0, 480.0, 0.0);
        assert_eq!(sheet_scroll_within(f, -5.0), 0.0);
        assert_eq!(sheet_scroll_within(f, 100.0), 100.0);
        assert_eq!(sheet_scroll_within(f, 900.0), f.scroll_most);
        assert_eq!(sheet_scroll_within(f, f32::NAN), 0.0);
    }

    #[test]
    fn a_cell_is_scrolled_into_sight_by_as_little_as_brings_it_in() {
        // portrait (two columns, rows 293 apart from 20 down), twenty cells in an area 900 tall:
        // the content 20 + 10 × 293 − 40 + 50 = 2960, scrolled at most 2060
        let (w, h) = (744.0, 900.0);
        assert_eq!(content_height(w, false, 20), 2960.0);
        assert_eq!(content_height(w, false, 21), 3253.0);
        assert_eq!(content_height(w, true, 20), 1200.0);
        // cells already in sight: the scroll stays (row 2 runs 606 to 859, inside 0..900)
        assert_eq!(scroll_to_show(w, h, false, 20, 5, 0.0), 0.0);
        assert_eq!(scroll_to_show(w, h, false, 20, 0, 0.0), 0.0);
        // below: its bottom to the area's bottom (row 3 ends 1152; the last row 2910)
        assert_eq!(scroll_to_show(w, h, false, 20, 6, 0.0), 252.0);
        assert_eq!(scroll_to_show(w, h, false, 20, 19, 0.0), 2010.0);
        // above: its top to the area's top (the first row from 20; row 2 from 606)
        assert_eq!(scroll_to_show(w, h, false, 20, 0, 1500.0), 20.0);
        assert_eq!(scroll_to_show(w, h, false, 20, 4, 1500.0), 606.0);
        // part in sight counts as out of it: row 4 (1192 to 1445) scrolled 1300 comes down to 1192
        assert_eq!(scroll_to_show(w, h, false, 20, 8, 1300.0), 1192.0);
        // landscape, three columns: cell 7 is on row 2
        assert_eq!(scroll_to_show(1133.0, 500.0, false, 9, 7, 0.0), 606.0 + 253.0 - 500.0);
        // the list: rows 60 tall from 0
        assert_eq!(scroll_to_show(w, 500.0, true, 40, 30, 0.0), 1360.0);
        assert_eq!(scroll_to_show(w, 500.0, true, 40, 3, 1360.0), 180.0);
        // an area shorter than a cell: its top; within the content's ends; nothing past the last
        assert_eq!(scroll_to_show(w, 100.0, false, 20, 4, 0.0), 606.0);
        assert_eq!(scroll_to_show(w, 4000.0, false, 20, 19, 0.0), 0.0);
        assert_eq!(scroll_to_show(w, h, false, 20, 20, 300.0), 300.0);
        assert_eq!(scroll_to_show(w, h, false, 20, 20, 9000.0), 2060.0);
        assert_eq!(scroll_to_show(w, f32::NAN, false, 20, 19, f32::NAN), 2657.0);
        // the animation: from and to at its ends (exactly), half way at half time, only going on
        assert_eq!(scroll_between(100.0, 700.0, 0.0), 100.0);
        assert_eq!(scroll_between(100.0, 700.0, SCROLL_TO_SECONDS), 700.0);
        assert_eq!(scroll_between(0.1, 0.3, 5.0), 0.3);
        assert!((scroll_between(100.0, 700.0, SCROLL_TO_SECONDS / 2.0) - 400.0).abs() < 1e-3);
        let path: Vec<f32> = (0..=30).map(|i| scroll_between(100.0, 700.0, i as f32 * 0.01)).collect();
        assert!(path.windows(2).all(|p| p[0] <= p[1]), "{path:?}");
        assert!(path[3] - path[0] < path[16] - path[13], "eased in");
        assert_eq!(scroll_between(100.0, 700.0, f32::NAN), 700.0);
    }
}
