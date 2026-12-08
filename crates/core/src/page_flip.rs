//! The page flip (Settings › Gestures › Page Flip): three fingers put down on the canvas, then
//! moved up or down, flick through the frames round the one shown, as a number wheel beside the
//! right tool bar shows. Down goes later (Invert swaps it); the travel from where the fingers began
//! picks the frame, up to the setting's number of frames either way, all of them over
//! (1 − sensitivity) × 200 points (4 at the least), each frame a whole step. With Flip Through
//! Drawings the steps are the selected row's drawings, landing on each one's first frame. When a
//! finger lifts the frame goes back to the one the flip began on (Reset to Original Frame) or
//! stays. No undo step.

use crate::editor::Editor;

/// The travel over which the whole range is flipped at sensitivity 0 (points), and the least it
/// gets as the sensitivity rises.
pub const FULL_TRAVEL: f32 = 200.0;
pub const LEAST_TRAVEL: f32 = 4.0;

/// The wheel: its width, the gap from the right tool bar (or the screen's edge), the numbers'
/// largest size and the share of the wheel's width the widest takes (points).
pub const WHEEL_WIDTH: f32 = 64.0;
pub const WHEEL_GAP: f32 = 8.0;
pub const WHEEL_TEXT: f32 = 20.0;
pub const WHEEL_TEXT_SHARE: f32 = 0.8;
/// The rows lie round a drum, this far apart along it (points), the drum's radius growing with the
/// wheel's height: [`WHEEL_DRUM_BASE`] + [`WHEEL_DRUM_PER_HEIGHT`] × height (about 112 for a
/// wheel 312 tall, 90 for one 225 tall). A row shows while it faces the front, squashed by how
/// far it has turned.
pub const WHEEL_ROW: f32 = 32.5;
pub const WHEEL_DRUM_BASE: f32 = 32.0;
pub const WHEEL_DRUM_PER_HEIGHT: f32 = 0.2575;
/// The numbers' grey, at full strength in the band and fainter off it: the rows next to the band,
/// and the rest.
pub const WHEEL_TEXT_COLOUR: u32 = 0x80_80_80;
pub const WHEEL_NEXT_ALPHA: f32 = 0.36;
pub const WHEEL_FAR_ALPHA: f32 = 0.33;
/// Near the wheel's ends the rows fade out: whole up to this share of half its height from its
/// middle, gone at the second, evenly between (on the screen, whatever the drum's radius).
pub const WHEEL_FADE_FROM: f32 = 0.578;
pub const WHEEL_FADE_TO: f32 = 0.908;
/// The band behind the middle row: a capsule this wide and tall, centred in the wheel, in this
/// colour (0xAARRGGBB: #767680 at 18 %).
pub const WHEEL_BAND_WIDTH: f32 = 46.0;
pub const WHEEL_BAND_HEIGHT: f32 = 33.5;
pub const WHEEL_BAND: u32 = 0x2E_76_76_80;

/// Settings › Gestures › Page Flip.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct PageFlipSettings {
    pub on: bool,
    /// Frames before and after (1–50).
    pub frames: u32,
    /// 0..1.
    pub sensitivity: f32,
    pub invert: bool,
    pub reset: bool,
    pub drawings: bool,
}

impl Default for PageFlipSettings {
    fn default() -> PageFlipSettings {
        PageFlipSettings { on: true, frames: 10, sensitivity: 0.5, invert: false, reset: true, drawings: false }
    }
}

/// How many steps (frames or drawings) a travel of `dy` points down from where the fingers began
/// flips, at `sensitivity` with `frames` either way: whole steps, toward nothing.
pub fn flip_steps(dy: f32, settings: &PageFlipSettings) -> i32 {
    if !dy.is_finite() || dy == 0.0 {
        return 0;
    }
    let s = if settings.sensitivity.is_finite() { settings.sensitivity.clamp(0.0, 1.0) } else { 0.5 };
    let travel = ((1.0 - s) * FULL_TRAVEL).max(LEAST_TRAVEL);
    let sign = if (dy > 0.0) != settings.invert { 1.0 } else { -1.0 };
    let n = settings.frames.clamp(1, 50) as f32;
    (sign * dy.abs().min(travel) / travel * n).trunc() as i32
}

/// Which of the drawings starting at `starts` (in order) frame `frame` is in: the last starting
/// at or before it (the first before them all).
pub fn start_index(starts: &[u32], frame: u32) -> usize {
    starts.iter().rposition(|s| *s <= frame).unwrap_or(0)
}

/// The size of a number of `digits` digits on the wheel (points).
pub fn label_size(digits: usize) -> f32 {
    (WHEEL_WIDTH * WHEEL_TEXT_SHARE / digits.max(1) as f32).min(WHEEL_TEXT)
}

/// The radius of the drum the rows of a wheel `height` tall lie round (points).
pub fn drum_radius(height: f32) -> f32 {
    (WHEEL_DRUM_BASE + WHEEL_DRUM_PER_HEIGHT * height.max(0.0)).max(WHEEL_ROW)
}

/// How much of its strength a row keeps `off` from the middle of a wheel `height` tall (see
/// [`WHEEL_FADE_FROM`]).
pub fn wheel_fade(off: f32, height: f32) -> f32 {
    let half = height / 2.0;
    if half.is_nan() || half <= 0.0 || !off.is_finite() {
        return 1.0;
    }
    ((WHEEL_FADE_TO - off.abs() / half) / (WHEEL_FADE_TO - WHEEL_FADE_FROM)).clamp(0.0, 1.0)
}

/// A number on the wheel: its text, the middle of its line (interface units), its size, how much
/// it is squashed upright about that middle (1: not at all; its width stays) and how strongly it
/// shows (0..1).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct PageFlipRow {
    pub text: String,
    pub y: f32,
    pub size: f32,
    pub squash: f32,
    pub alpha: f32,
}

/// The page flip's number wheel: its box (interface units), the band behind its middle row
/// (its box; colour 0xAARRGGBB, corners), the numbers' colour (0xRRGGBB) and the numbers shown,
/// the current frame's in the middle.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct PageFlipWheel {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub band_x: f32,
    pub band_y: f32,
    pub band_width: f32,
    pub band_height: f32,
    pub band_colour: u32,
    pub band_radius: f32,
    pub text_colour: u32,
    pub rows: Vec<PageFlipRow>,
}

/// A page flip under way.
#[derive(Clone, Debug)]
pub(crate) struct Flip {
    settings: PageFlipSettings,
    /// The frame it began on, and where the fingers' middle was (interface units, down).
    from: u32,
    y0: f32,
    /// With Flip Through Drawings: the selected row's drawings' first frames, and which the flip
    /// began in.
    starts: Vec<u32>,
    first: usize,
    /// The fingers flipping.
    pub ids: [u64; 3],
    /// The frame has changed (the three-finger tap no longer counts), and the wheel shows.
    pub changed: bool,
    pub shown: bool,
}

impl Flip {
    /// Three fingers `ids` down with their middle at height `y` (screen units): a flip from the
    /// current frame.
    pub fn begin(e: &Editor, settings: PageFlipSettings, ids: [u64; 3], y: f32) -> Flip {
        let density = e.viewport().density.max(1e-3);
        let from = e.frame();
        // only a row of drawings (not a group of rows, the camera, a video or sound) flips by its
        // drawings
        let starts: Vec<u32> = if settings.drawings {
            e.clip()
                .and_then(|c| c.layers.get(e.selected_layer()))
                .filter(|row| row.holds_drawings() && !row.sound)
                .map(|row| row.drawings.iter().map(|d| d.start).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let first = start_index(&starts, from);
        Flip { settings, from, y0: y / density, starts, first, ids, changed: false, shown: false }
    }

    /// The fingers' middle is at height `y` (screen units): the frame it picks.
    pub fn target(&self, e: &Editor, y: f32) -> u32 {
        let density = e.viewport().density.max(1e-3);
        let k = flip_steps(y / density - self.y0, &self.settings);
        if self.starts.is_empty() {
            let f = i64::from(self.from) + i64::from(k);
            return f.clamp(1, i64::from(u32::MAX)) as u32;
        }
        let last = self.starts.len() as i64 - 1;
        let i = (self.first as i64 + i64::from(k)).clamp(0, last.max(0)) as usize;
        self.starts.get(i).copied().unwrap_or(self.from)
    }

    /// The frame to go back to when it ends, if any.
    pub fn back_to(&self) -> Option<u32> {
        self.settings.reset.then_some(self.from)
    }

    /// The numbers the wheel holds: frames from N before the first frame (1 at the least) to N
    /// after it, or the drawings' first frames as far either way.
    fn numbers(&self) -> Vec<u32> {
        let n = self.settings.frames.clamp(1, 50);
        if self.starts.is_empty() {
            return (self.from.saturating_sub(n).max(1)..=self.from.saturating_add(n)).collect();
        }
        let n = n as usize;
        let lo = self.first.saturating_sub(n);
        let hi = (self.first + n).min(self.starts.len() - 1);
        self.starts.get(lo..=hi).map(<[u32]>::to_vec).unwrap_or_default()
    }

    /// The wheel once the fingers have moved: centred down the canvas's free area, half its
    /// height, its right side [`WHEEL_GAP`] from the right bar; the current frame's number in the
    /// middle in the band, those round it turning away round the drum, fainter.
    pub fn wheel(&self, e: &Editor) -> Option<PageFlipWheel> {
        if !self.shown {
            return None;
        }
        let vp = e.viewport();
        let density = vp.density.max(1e-3);
        let [_, top, right, bottom] = vp.insets.map(|v| v / density);
        let (w, h) = (vp.width / density, vp.height / density);
        let free = (h - top - bottom).max(0.0);
        let height = free / 2.0;
        let y = top + free / 4.0;
        let x = w - right - WHEEL_GAP - WHEEL_WIDTH;
        let numbers = self.numbers();
        let current = e.frame();
        // the row of the current frame, or of the drawing it is in
        let at = numbers.iter().rposition(|f| *f <= current).unwrap_or(0) as f32;
        let middle = y + height / 2.0;
        let radius = drum_radius(height);
        let rows = numbers
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                // a row's place round the drum: shown while it faces the front
                let away = i as f32 - at;
                let turn = away * WHEEL_ROW / radius;
                (turn.abs() < std::f32::consts::FRAC_PI_2).then(|| {
                    let text = f.to_string();
                    let off = radius * turn.sin();
                    let alpha = match away.abs().round() as u32 {
                        0 => 1.0,
                        1 => WHEEL_NEXT_ALPHA,
                        _ => WHEEL_FAR_ALPHA,
                    } * wheel_fade(off, height);
                    PageFlipRow { y: middle + off, size: label_size(text.len()), squash: turn.cos(), alpha, text }
                })
            })
            .collect();
        Some(PageFlipWheel {
            x,
            y,
            width: WHEEL_WIDTH,
            height,
            band_x: x + (WHEEL_WIDTH - WHEEL_BAND_WIDTH) / 2.0,
            band_y: middle - WHEEL_BAND_HEIGHT / 2.0,
            band_width: WHEEL_BAND_WIDTH,
            band_height: WHEEL_BAND_HEIGHT,
            band_colour: WHEEL_BAND,
            band_radius: WHEEL_BAND_HEIGHT / 2.0,
            text_colour: WHEEL_TEXT_COLOUR,
            rows,
        })
    }
}

#[cfg(test)]
mod tests;
