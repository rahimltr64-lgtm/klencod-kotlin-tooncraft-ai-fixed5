//! The pictures along a timeline cell: one every N frames (N the frames that fit in 108 units, at
//! least one), each N frames wide, edge to edge, the last cut at the cell's end; each what the cell
//! holds at its frame, cropped to the box round it and fitted into its place, centred.
//!
//! A group of rows' cell lays them from its left, each showing what the group shows on its first
//! frame (a looping group's repeats the same as the frames they repeat), over the cell's own grey.
//! A drawing's cell gives its first frame a picture of its own, one frame wide (at least 20 units,
//! less the point between cells) over the paper, then lays the others from there over the cell's
//! grey, each showing the drawing that many frames in, held at its last key. None while the cell is
//! narrower than 10 units.

use tooncraft_engine::project::{Clip, Id};

use super::Editor;
use crate::Thumbnail;

/// The units one picture of a cell spans at most (its frames: as many as fit, at least one).
pub const STRIP_SPACING: f32 = 108.0;
/// A cell narrower than this shows no pictures.
pub const STRIP_MIN_CELL: f32 = 10.0;
/// A drawing's first picture is one frame wide, but never narrower than this (less the point
/// between cells).
pub const FIRST_PICTURE_MIN: f32 = 20.0;

/// One picture along a timeline cell: its left from the cell's left and its width (interface
/// units), and the frame whose picture it shows: a group of rows' a frame of the scene, a
/// drawing's one of its own (0 its first).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct StripPicture {
    pub x: f32,
    pub width: f32,
    pub frame: u32,
}

/// Where a picture `width` × `height` goes in a place `box_width` × `box_height` (from its top
/// left): as large as fits, its shape kept, centred (`[x, y, width, height]`).
pub fn fit_in(width: f32, height: f32, box_width: f32, box_height: f32) -> [f32; 4] {
    if !(width > 0.0 && height > 0.0 && box_width > 0.0 && box_height > 0.0) {
        return [0.0; 4];
    }
    let scale = (box_width / width).min(box_height / height);
    let (w, h) = (width * scale, height * scale);
    [(box_width - w) / 2.0, (box_height - h) / 2.0, w, h]
}

/// The places of the pictures along a cell of `frames` frames, each `fw` wide: each one's left,
/// width and frames from the cell's first. With `first_alone` (a drawing's cell) the first picture
/// is one frame wide and those after it start where it ends; else all start from the cell's left.
fn places(frames: u32, fw: f32, first_alone: bool) -> Vec<(f32, f32, u32)> {
    let fw = if fw.is_finite() && fw > 0.0 { fw } else { crate::chrome::FRAME_WIDTH };
    let cell = crate::chrome::cell_width(frames, fw);
    if cell < STRIP_MIN_CELL {
        return Vec::new();
    }
    let n = ((STRIP_SPACING / fw).floor() as u32).max(1);
    let width = n as f32 * fw;
    if !first_alone {
        let count = (cell / width).ceil() as u32;
        return (0..count).map(|k| (k as f32 * width, width, k * n)).collect();
    }
    let first = fw.max(FIRST_PICTURE_MIN) - 1.0;
    let rest = ((cell - fw) / width).ceil().max(0.0) as u32;
    std::iter::once((0.0, first, 0))
        .chain((1..=rest).map(|k| (first + (k - 1) as f32 * width, width, (k - 1) * n + 1)))
        .collect()
}

/// The pictures along the cell of group of rows `g` of `clip`, its frames `frame_width` wide.
pub fn strip(clip: &Clip, g: usize, frame_width: f32) -> Vec<StripPicture> {
    let Some(row) = clip.layers.get(g).filter(|r| r.is_group()) else { return Vec::new() };
    let (start, end) = tooncraft_engine::moves::group_span(clip, row);
    // a looping group whose own keys don't change its look: each repeat shows the picture of the
    // frame it repeats
    let looped = row.group.is_some_and(|gr| gr.looping.is_some())
        && row.keyframes.is_empty()
        && row.effects.iter().all(|e| e.keyframes.is_empty());
    places(end - start + 1, frame_width, false)
        .into_iter()
        .map(|(x, width, k)| {
            let at = start.saturating_add(k);
            StripPicture { x, width, frame: if looped { clip.looped_frame(g, at) } else { at } }
        })
        .collect()
}

/// The pictures along the cell of drawing `id` on row `row` of `clip`, its frames `frame_width`
/// wide. An empty drawing keeps the first place alone: the paper still shows under its first
/// frame, with nothing on it.
pub fn drawing_strip(clip: &Clip, row: usize, id: Id, frame_width: f32) -> Vec<StripPicture> {
    let Some(d) = clip.layers.get(row).and_then(|r| r.drawings.get(r.drawing_index(id)?)) else { return Vec::new() };
    let shown = if d.is_clear() { 1 } else { usize::MAX };
    places(d.length, frame_width, true)
        .into_iter()
        .take(shown)
        .map(|(x, width, k)| StripPicture { x, width, frame: tooncraft_engine::thumbnail::picture_frame(d, k) })
        .collect()
}

impl Editor {
    /// The pictures along the cell of group of rows `row`, its frames `frame_width` wide.
    pub fn group_strip(&self, row: usize, frame_width: f32) -> Vec<StripPicture> {
        self.clip().map_or_else(Vec::new, |c| strip(c, row, frame_width))
    }

    /// What group of rows `row` shows on frame `frame`, cropped to the box round it and fitted into
    /// 180 × 100 pixels (premultiplied RGBA); none when nothing of it shows there.
    pub fn group_picture(&self, row: usize, frame: u32) -> Option<Thumbnail> {
        let (width, height, pixels) = tooncraft_engine::thumbnail::group_picture(self.clip()?, row, frame)?;
        Some(Thumbnail { width, height, pixels })
    }

    /// The pictures along the cell of drawing `id` on row `row`, its frames `frame_width` wide.
    pub fn drawing_strip(&self, row: usize, id: Id, frame_width: f32) -> Vec<StripPicture> {
        self.clip().map_or_else(Vec::new, |c| drawing_strip(c, row, id, frame_width))
    }

    /// What drawing `id` on row `row` shows `frame` frames into it, cropped to the box round it and
    /// fitted into 180 × 100 pixels (premultiplied RGBA); none when nothing of it shows.
    pub fn drawing_picture(&self, row: usize, id: Id, frame: u32) -> Option<Thumbnail> {
        let r = self.clip()?.layers.get(row)?;
        let d = r.drawings.get(r.drawing_index(id)?)?;
        let (width, height, pixels) = tooncraft_engine::thumbnail::drawing_picture(d, frame)?;
        Some(Thumbnail { width, height, pixels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tooncraft_engine::easing::{EaseKind, Easing};
    use tooncraft_engine::groups::Group;
    use tooncraft_engine::keyframes::{FLOAT, KeyValue, SCALE_X};
    use tooncraft_engine::playback::LoopMode;
    use tooncraft_engine::project::Project;

    /// A scene whose group of rows spans frames 1 to `end` (looping or not) over one row with a
    /// drawing on frames 1 and 2.
    fn scene(end: u32, looping: bool) -> Clip {
        let mut p = Project::new("t", 100, 100, 24);
        let mut clip = p.scenes[0].clone();
        let mut g = p.new_row_group("G");
        g.group = Some(Group { end: Some(end), looping: looping.then_some(LoopMode::Normal), ..Group::default() });
        let mut row = p.new_animation_layer("R");
        row.depth = 1;
        row.drawings[0].length = 2;
        clip.layers.insert(0, g);
        clip.layers.insert(1, row);
        clip.settle_groups();
        clip
    }

    #[test]
    fn a_picture_every_frames_that_fit_in_108_edge_to_edge_the_last_cut() {
        let clip = scene(6, false);
        // 80 wide frames: one a frame, six over the cell (479 wide)
        let s = strip(&clip, 0, 80.0);
        assert_eq!(s.len(), 6);
        assert_eq!((s[1].x, s[1].width, s[1].frame), (80.0, 80.0, 2));
        // 40 wide: two frames a picture (80 wide), three pictures (the cell 239 wide)
        let s = strip(&clip, 0, 40.0);
        assert_eq!(s.iter().map(|p| (p.x, p.frame)).collect::<Vec<_>>(), [(0.0, 1), (80.0, 3), (160.0, 5)]);
        // 20 wide: five frames a picture (100 wide), two pictures, the last cut at 119
        let s = strip(&clip, 0, 20.0);
        assert_eq!(s.iter().map(|p| (p.x, p.width, p.frame)).collect::<Vec<_>>(), [(0.0, 100.0, 1), (100.0, 100.0, 6)]);
        // a cell under 10 wide: none (6 frames of 1.5 make 8)
        assert!(strip(&clip, 0, 1.5).is_empty());
        // not a group: none
        assert!(strip(&clip, 1, 80.0).is_empty());
    }

    #[test]
    fn a_looping_groups_repeats_show_the_frames_they_repeat() {
        let clip = scene(6, true);
        let frames: Vec<u32> = strip(&clip, 0, 80.0).iter().map(|p| p.frame).collect();
        assert_eq!(frames, [1, 2, 1, 2, 1, 2]);
    }

    #[test]
    fn pictures_fit_their_place_centred() {
        assert_eq!(fit_in(180.0, 90.0, 80.0, 50.0), [0.0, 5.0, 80.0, 40.0]);
        assert_eq!(fit_in(100.0, 100.0, 80.0, 50.0), [15.0, 0.0, 50.0, 50.0]);
        assert_eq!(fit_in(0.0, 10.0, 80.0, 50.0), [0.0; 4]);
    }

    /// An editor whose scene has one row holding a drawing `length` frames long with a black block
    /// 40 x 20 drawn on it: the editor, the row's place and the drawing's id.
    fn drawing_scene(length: u32) -> (Editor, usize, Id) {
        let mut p = Project::new("t", 200, 100, 24);
        let mut row = p.new_animation_layer("R");
        row.drawings[0].length = length;
        row.drawings[0].layers[0].pixels.paste(20, 20, 40, 20, &[0, 0, 0, 255].repeat(800));
        let id = row.drawings[0].id;
        if let Some(c) = p.scenes.first_mut() {
            c.layers.insert(0, row);
        }
        (Editor::new(p), 0, id)
    }

    /// Each picture's left and width along drawing `id`'s cell, frames `fw` wide.
    fn laid(e: &Editor, row: usize, id: Id, fw: f32) -> Vec<(f32, f32)> {
        e.drawing_strip(row, id, fw).iter().map(|p| (p.x, p.width)).collect()
    }

    #[test]
    fn a_drawings_first_picture_is_one_frame_wide_and_the_rest_follow_it() {
        let (e, row, id) = drawing_scene(3);
        // 80 wide frames: the first 79 wide over its frame, the others 80 wide from 79, one a frame
        assert_eq!(laid(&e, row, id, 80.0), [(0.0, 79.0), (79.0, 80.0), (159.0, 80.0)]);
        // 40 wide: the first 39, then two frames a picture: one more over the cell (119 wide)
        assert_eq!(laid(&e, row, id, 40.0), [(0.0, 39.0), (39.0, 80.0)]);
        // 15 wide: the first is still 19 wide, then seven frames a picture
        assert_eq!(laid(&e, row, id, 15.0), [(0.0, 19.0), (19.0, 105.0)]);
        // a cell under 10 wide: none (3 frames of 3 make 8)
        assert!(laid(&e, row, id, 3.0).is_empty());
        // a one-frame drawing: its picture alone
        let (e, row, id) = drawing_scene(1);
        assert_eq!(laid(&e, row, id, 80.0), [(0.0, 79.0)]);
    }

    #[test]
    fn a_still_drawing_shows_one_picture_all_along_and_a_keyed_one_its_frames() {
        let (mut e, row, id) = drawing_scene(4);
        let frames =
            |e: &Editor, fw: f32| -> Vec<u32> { e.drawing_strip(row, id, fw).iter().map(|p| p.frame).collect() };
        assert_eq!(frames(&e, 80.0), [0, 0, 0, 0]);
        // keyed to grow from its first frame to its third: the pictures follow, then hold
        let ease = Easing::new(EaseKind::Linear);
        let layer = &mut e.project.scenes[0].layers[row].drawings[0].layers[0];
        let x = layer.keyframes.channel_mut(SCALE_X, FLOAT).unwrap();
        x.set(0, KeyValue::Float(1.0), &ease);
        x.set(2, KeyValue::Float(2.0), &ease);
        assert_eq!(frames(&e, 80.0), [0, 1, 2, 2]);
        // 40 wide: its first frame, then one picture for frames 1 and 2 (the cell 159 wide), then 3
        assert_eq!(frames(&e, 40.0), [0, 1, 2]);
        // the pictures differ: 2:1 at first, 4:1 at its third frame
        let size = |f: u32| e.drawing_picture(row, id, f).map(|t| (t.width, t.height));
        assert_eq!((size(0), size(2)), (Some((180, 90)), Some((180, 45))));
        // emptied, the cell keeps its first place (the paper, 79 wide over its first frame) with
        // nothing on it, at any frame width (19 wide at 15)
        e.project.scenes[0].layers[row].drawings[0].layers[0].pixels = tooncraft_engine::raster::Raster::new(200, 100);
        assert_eq!(frames(&e, 80.0), [0]);
        assert_eq!(laid(&e, row, id, 80.0), [(0.0, 79.0)]);
        assert_eq!(laid(&e, row, id, 15.0), [(0.0, 19.0)]);
        assert!(e.drawing_picture(row, id, 0).is_none());
    }

    #[test]
    fn a_drawings_picture_is_cropped_to_what_it_shows() {
        let (e, row, id) = drawing_scene(1);
        // the 40 x 20 block, 2:1, fitted into 180 x 100: all black
        let t = e.drawing_picture(row, id, 0).unwrap();
        assert_eq!((t.width, t.height), (180, 90));
        assert!(t.pixels.as_chunks::<4>().0.iter().all(|p| *p == [0, 0, 0, 255]));
        assert!(e.drawing_picture(row, 999, 0).is_none());
        assert!(e.drawing_picture(row + 1, id, 0).is_none());
    }
}
