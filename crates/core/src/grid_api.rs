//! What the interfaces hand the core while the timeline's frames grid is pressed, and what they draw
//! while it is (see `editor::grid`). Places are in interface units from the grid's top left with
//! no scroll: x from the cells' left (frame `f`'s cell starts at `frame_x(f, frame_width, 0)`), y
//! from the first row's top.

use tooncraft_engine::geom::Vec2;

use crate::editor::cell_strip::StripPicture;
use crate::editor::grid::{BOX_ALPHA, BOX_RADIUS};
use crate::editor::{DrawingMenuAt, GridView, GridWindow};
use crate::{Session, Thumbnail};

/// How the selecting rectangle looks: the theme's `accent1` at this strength, its corners rounded
/// this much.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct GridLooks {
    pub box_alpha: f32,
    pub box_radius: f32,
}

#[uniffi::export]
pub fn grid_looks() -> GridLooks {
    GridLooks { box_alpha: BOX_ALPHA, box_radius: BOX_RADIUS }
}

/// Where a picture `width` × `height` goes in a place `box_width` × `box_height` (from its top
/// left): as large as fits, its shape kept, centred (`[x, y, width, height]`).
#[uniffi::export]
pub fn fit_picture(width: f32, height: f32, box_width: f32, box_height: f32) -> Vec<f32> {
    crate::editor::cell_strip::fit_in(width, height, box_width, box_height).to_vec()
}

#[uniffi::export]
impl Session {
    /// The pictures along the cell of group of rows `row`, its frames `frame_width` wide: each one's
    /// left from the cell's left, its width, and the frame it shows (see [`Session::group_picture`]).
    pub fn group_strip(&self, row: u32, frame_width: f32) -> Vec<StripPicture> {
        self.edit(|e| e.group_strip(row as usize, frame_width))
    }

    /// What group of rows `row` shows on frame `frame`, cropped to the box round it and fitted into
    /// 180 × 100 pixels (premultiplied RGBA), to fit into its place in the cell; none when nothing of
    /// it shows there.
    pub fn group_picture(&self, row: u32, frame: u32) -> Option<Thumbnail> {
        self.edit(|e| e.group_picture(row as usize, frame))
    }

    /// The pictures along the cell of drawing `drawing` on row `row`, its frames `frame_width` wide:
    /// each one's left from the cell's left, its width, and the drawing's frame it shows (0 its
    /// first; see [`Session::drawing_picture`]). The first is over the paper, the rest over the
    /// cell's grey; none for an empty drawing.
    pub fn drawing_strip(&self, row: u32, drawing: u64, frame_width: f32) -> Vec<StripPicture> {
        self.edit(|e| e.drawing_strip(row as usize, drawing, frame_width))
    }

    /// What drawing `drawing` on row `row` shows `frame` frames into it, cropped to the box round it
    /// and fitted into 180 × 100 pixels (premultiplied RGBA), to fit into its place in the cell; none
    /// when nothing of it shows.
    pub fn drawing_picture(&self, row: u32, drawing: u64, frame: u32) -> Option<Thumbnail> {
        self.edit(|e| e.drawing_picture(row as usize, drawing, frame))
    }

    /// A press on the frames grid at `x`, `y`, its frames `frame_width` wide, the part of it on the
    /// screen `window`, at time `now` (seconds, any clock that keeps going).
    pub fn grid_press(&self, x: f32, y: f32, frame_width: f32, window: GridWindow, now: f64) {
        self.edit(|e| e.grid_press(Vec2::new(x, y), frame_width, window, now));
    }

    /// The grid was scrolled to `left` while pressed (by itself near a side, or otherwise): what
    /// the press reaches and how fast the grid scrolls by itself follow the part shown.
    pub fn grid_scrolled(&self, left: f32) {
        self.edit(|e| e.grid_scrolled(left));
    }

    /// How far the frames grid scrolls at most, `width` wide with frames `frame_width` wide, in the
    /// open scene (see [`crate::chrome::timeline_scroll_most`]).
    pub fn timeline_scroll_most(&self, frame_width: f32, width: f32) -> f32 {
        self.edit(|e| e.timeline_scroll_most(frame_width, width))
    }

    /// The press has moved to `x`, `y`.
    pub fn grid_move(&self, x: f32, y: f32, now: f64) {
        self.edit(|e| e.grid_move(Vec2::new(x, y), now));
    }

    /// The press is let go. After a tap on the current drawing or one selected beside it: where the
    /// drawing menu opens.
    pub fn grid_release(&self, now: f64) -> Option<DrawingMenuAt> {
        self.edit(|e| e.grid_release(now))
    }

    /// The system took the press away.
    pub fn grid_cancel(&self, now: f64) {
        self.edit(|e| e.grid_cancel(now));
    }

    /// Two fingers (or the desktop's trackpad pinch or ctrl and the wheel) begin pinching the
    /// frames. False while a drawing's grip is dragged: then there is no pinch.
    pub fn timeline_pinch_begin(&self) -> bool {
        self.edit(|e| e.timeline_pinch_begin())
    }

    /// The pinch at `scale` of its first spread, its middle `x` from the cells' left, the cells
    /// scrolled by `scroll`: the open clip's frame width changes with it; gives the cells' new
    /// scroll (what was under the middle stays there).
    pub fn timeline_pinch(&self, scale: f32, x: f32, scroll: f32, now: f64) -> f32 {
        self.edit(|e| e.timeline_pinch(scale, x, scroll, now))
    }

    /// The pinch is over.
    pub fn timeline_pinch_end(&self) {
        self.edit(|e| e.timeline_pinch_end());
    }

    /// What the grid shows at `now` while it is pressed (and while what the press did settles): the
    /// selecting rectangle, a lifted cell, dragged cells where they would land, the picture
    /// following the pointer, or that the press scrolls it.
    pub fn grid_view(&self, now: f64) -> Option<GridView> {
        self.edit(|e| e.grid_view(now))
    }
}
