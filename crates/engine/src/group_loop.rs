//! Groups of rows that show only between their own first and last frames and may repeat what is
//! in them: the frame each row of a scene shows at a scene frame.
//!
//! A group of rows shows from its first frame (none: the scene's first) to its last (none: no
//! bound). A looping one, past the end of what is in it, shows its content again from its first
//! frame: round and round, or back and forth. Groups inside a looping group see the frame it gives
//! them, and so on down.

use crate::groups::{self, block_end};
use crate::playback::LoopMode;
use crate::project::Clip;

impl Clip {
    /// The last frame entry `i` (a row or a group of rows) counts as reaching: a row's last
    /// drawing's end (0 with none); a group's own last frame when it has one, else the latest its
    /// entries reach (what a group repeats past its content isn't counted); a camera's or a
    /// transform layer's latest key (see [`crate::camera::last_frame`]).
    pub fn last_frame(&self, i: usize) -> u32 {
        let Some(row) = self.layers.get(i) else { return 0 };
        if row.is_camera() || row.is_transform_layer() {
            return crate::camera::last_frame(&row.keyframes);
        }
        match row.group {
            Some(g) => g.end.unwrap_or_else(|| self.group_content_end(i)),
            None => row.drawings.iter().map(crate::project::Drawing::end).max().unwrap_or(0),
        }
    }

    /// The latest frame the entries right inside group of rows `g` reach (see
    /// [`Clip::last_frame`]); 0 when it holds nothing.
    pub fn group_content_end(&self, g: usize) -> u32 {
        groups::children(&self.layers, g).into_iter().map(|k| self.last_frame(k)).max().unwrap_or(0)
    }

    /// The frame what is inside group of rows `g` shows at frame `frame` (from 1) as the group sees
    /// it: past the end of its content, within its frames, a looping group starts over from its
    /// first frame (round and round), or turns back (back and forth). Unchanged otherwise.
    pub fn looped_frame(&self, g: usize, frame: u32) -> u32 {
        let Some(group) = self.layers.get(g).and_then(|r| r.group) else { return frame };
        let Some(mode) = group.looping else { return frame };
        let first = group.start.unwrap_or(1);
        if group.end.is_some_and(|e| frame > e) || frame < first || frame > self.length() {
            return frame;
        }
        let end = self.group_content_end(g);
        if first >= frame || end == 0 || end >= frame || end < first {
            return frame;
        }
        let span = end - first + 1;
        let past = frame - first;
        match mode {
            LoopMode::Normal => first + past % span,
            LoopMode::Boomerang if span <= 1 => first,
            LoopMode::Boomerang => {
                let (turns, at) = (past / (span - 1), past % (span - 1));
                if turns % 2 == 0 { first + at } else { end - at }
            }
        }
    }

    /// Where each row is in time at scene frame `frame` (from 1), the top row first: the frame it
    /// shows, every looping group round it applied (the outermost first), and the frame each of
    /// those groups sees; none where a group round it doesn't show then. A group's own entry holds
    /// the frame it sees (what decides whether it shows, and where its keys are read).
    pub fn row_times(&self, frame: u32) -> Vec<Option<RowTime>> {
        let mut out: Vec<Option<RowTime>> = Vec::with_capacity(self.layers.len());
        // the groups open at this row: where each ends, and the time it gives what is in it
        let mut open: Vec<(usize, Option<RowTime>)> = Vec::new();
        for (i, row) in self.layers.iter().enumerate() {
            while open.last().is_some_and(|(end, _)| i >= *end) {
                open.pop();
            }
            let time = match open.last() {
                None => Some(RowTime { frame, groups: Vec::new() }),
                Some((_, t)) => t.clone(),
            };
            if row.is_group() {
                let inside = time.as_ref().filter(|t| row.shows_on(t.frame)).map(|t| {
                    let mut groups = t.groups.clone();
                    groups.push(t.frame);
                    RowTime { frame: self.looped_frame(i, t.frame), groups }
                });
                open.push((block_end(&self.layers, i), inside));
            }
            out.push(time);
        }
        out
    }

    /// The frame each row shows at scene frame `frame` (see [`Clip::row_times`]).
    pub fn row_frames(&self, frame: u32) -> Vec<Option<u32>> {
        self.row_times(frame).into_iter().map(|t| t.map(|t| t.frame)).collect()
    }

    /// Where row `row` is in time at scene frame `frame` (from 1); none where a group round it
    /// doesn't show then.
    pub fn row_time(&self, row: usize, frame: u32) -> Option<RowTime> {
        let mut time = RowTime { frame, groups: Vec::new() };
        for g in groups::ancestors(&self.layers, row) {
            if !self.layers.get(g)?.shows_on(time.frame) {
                return None;
            }
            time.groups.push(time.frame);
            time.frame = self.looped_frame(g, time.frame);
        }
        Some(time)
    }

    /// The frame row `row` shows at scene frame `frame` (from 1); none where a group round it
    /// doesn't show then.
    pub fn row_frame(&self, row: usize, frame: u32) -> Option<u32> {
        self.row_time(row, frame).map(|t| t.frame)
    }
}

/// Where a row is in time at a scene frame: the frame it shows (its looping groups' applied) and
/// the frame each group round it sees, the outermost first (where its keys are read).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowTime {
    pub frame: u32,
    pub groups: Vec<u32>,
}

impl RowTime {
    /// A row with no looping group round it, at scene frame `frame`.
    pub fn plain(frame: u32) -> RowTime {
        RowTime { frame, groups: Vec::new() }
    }

    /// The frame group `k` of the `n` round the row (the outermost 0) sees. The times hold the
    /// innermost ones (a row drawn on its own, out of the groups round it, knows only those inside
    /// what is drawn); those further out see what the outermost known one sees.
    pub fn group_frame(&self, k: usize, n: usize) -> u32 {
        let outer = n.saturating_sub(self.groups.len());
        let known = |i: usize| self.groups.get(i).copied().unwrap_or(self.frame);
        if k < outer { known(0) } else { known(k - outer) }
    }

    /// The scene's frame (the outermost known one: the scene's own camera counts its keys there).
    pub fn scene_frame(&self) -> u32 {
        self.groups.first().copied().unwrap_or(self.frame)
    }
}

#[cfg(test)]
mod tests {
    use crate::groups::Group;
    use crate::playback::LoopMode;
    use crate::project::{Clip, Project};

    /// A scene of a group (frames `start` to `end`, looping as `looping`) holding one row with
    /// drawings at the spans given, over a plain row with one drawing on frames 1 to `tail`.
    fn scene(start: Option<u32>, end: Option<u32>, looping: Option<LoopMode>, spans: &[(u32, u32)], tail: u32) -> Clip {
        let mut p = Project::new("t", 8, 8, 24);
        let mut g = p.new_row_group("G");
        g.group = Some(Group { start, end, looping, ..Group::default() });
        let mut inner = p.new_animation_layer("A");
        inner.depth = 1;
        inner.drawings = spans.iter().map(|&(s, n)| p.new_drawing(s, n)).collect();
        let mut below = p.new_animation_layer("B");
        below.drawings = vec![p.new_drawing(1, tail)];
        let mut clip = p.scenes.remove(0);
        clip.layers = vec![g, inner, below];
        clip
    }

    fn frames(clip: &Clip, row: usize, to: u32) -> Vec<Option<u32>> {
        (1..=to).map(|f| clip.row_frames(f)[row]).collect()
    }

    #[test]
    fn a_looping_group_starts_its_content_over_past_its_end_until_its_last_frame() {
        // content on 1-3, the group to 8
        let c = scene(None, Some(8), Some(LoopMode::Normal), &[(1, 1), (2, 2)], 10);
        let seen: Vec<Option<u32>> = frames(&c, 1, 10);
        let s = Some;
        assert_eq!(seen, vec![s(1), s(2), s(3), s(1), s(2), s(3), s(1), s(2), None, None]);
        // the group's own entry sees the scene's frame; the row below it too
        assert_eq!(c.row_frames(9), vec![Some(9), None, Some(9)]);
        assert_eq!(c.row_frame(1, 5), Some(2));
        assert_eq!(c.row_frame(1, 9), None);
    }

    #[test]
    fn back_and_forth_turns_at_both_ends() {
        let c = scene(Some(2), None, Some(LoopMode::Boomerang), &[(2, 4)], 12);
        let seen: Vec<u32> = (2..=12).map(|f| c.looped_frame(0, f)).collect();
        assert_eq!(seen, vec![2, 3, 4, 5, 4, 3, 2, 3, 4, 5, 4]);
        // before the group's first frame nothing of it shows
        assert_eq!(c.row_frames(1)[1], None);
    }

    #[test]
    fn without_a_loop_or_past_the_scene_the_frame_is_unchanged() {
        let c = scene(None, None, None, &[(1, 2)], 6);
        assert_eq!(frames(&c, 1, 6), (1..=6).map(Some).collect::<Vec<_>>());
        let c = scene(None, None, Some(LoopMode::Normal), &[(1, 2)], 6);
        assert_eq!(c.looped_frame(0, 5), 1);
        assert_eq!(c.looped_frame(0, 7), 7);
    }

    #[test]
    fn a_group_inside_a_looping_group_sees_the_frame_it_gives() {
        let mut c = scene(None, Some(9), Some(LoopMode::Normal), &[(1, 3)], 9);
        // a second group inside the first, from frame 2 on, holding the row
        let mut p = Project::new("t", 8, 8, 24);
        let mut inner = p.new_row_group("H");
        inner.group = Some(Group { start: Some(2), ..Group::default() });
        inner.depth = 1;
        c.layers[1].depth = 2;
        c.layers.insert(1, inner);
        // the outer repeats 1-3; the inner shows from 2 of that
        assert_eq!(frames(&c, 2, 9), vec![None, Some(2), Some(3), None, Some(2), Some(3), None, Some(2), Some(3)]);
    }

    #[test]
    fn frames_drawn_show_the_repeat_and_the_group_moves_on_its_own_frames() {
        use crate::easing::{EaseKind, Easing};
        use crate::keyframes::{FLOAT, KeyValue, POSITION_X};
        use crate::layered::{Layered, frame_stack};
        let mut c = scene(None, Some(8), Some(LoopMode::Normal), &[(1, 1), (2, 2)], 8);
        // the group keyed to slide right one pixel a frame
        let e = Easing::new(EaseKind::Linear);
        let x = c.layers[0].keyframes.channel_mut(POSITION_X, FLOAT).unwrap();
        x.set(0, KeyValue::Float(0.0), &e);
        x.set(10, KeyValue::Float(10.0), &e);
        c.settle_groups();
        let first = c.layers[1].drawings[0].layers[0].id;
        let shown = |f: u32| -> Vec<(*const crate::raster::Raster, f32)> {
            frame_stack(&c, f, None, false)
                .iter()
                .flat_map(Layered::leaves)
                .map(|(r, _, back, _, _)| (*r as *const _, back.map_or(0.0, |b| -b.e)))
                .collect()
        };
        let pixels = |id| {
            c.layers
                .iter()
                .flat_map(|r| &r.drawings)
                .flat_map(|d| &d.layers)
                .find(|l| l.id == id)
                .map(|l| &l.pixels as *const _)
        };
        // frame 4 repeats frame 1's drawing, the group then 3 pixels across (its frame 4)
        let at4 = shown(4);
        assert_eq!(at4.len(), 2);
        assert_eq!(Some(at4[1].0), pixels(first));
        assert!((at4[1].1 - 3.0).abs() < 1e-4, "{at4:?}");
    }

    #[test]
    fn the_scene_runs_to_a_groups_own_last_frame_and_its_content_end_counts_children() {
        // content 1-3 in a group to frame 8 over a row to 5: the scene is 8 long
        let c = scene(None, Some(8), Some(LoopMode::Normal), &[(1, 3)], 5);
        assert_eq!(c.length(), 8);
        assert_eq!(c.group_content_end(0), 3);
        // a group ending before what is in it: what passes its end doesn't count
        let c = scene(None, Some(2), None, &[(1, 6)], 4);
        assert_eq!(c.length(), 4);
        assert_eq!(c.last_frame(0), 2);
        // a group with no last frame of its own reaches as far as what is in it
        let c = scene(None, None, None, &[(1, 9)], 4);
        assert_eq!(c.length(), 9);
    }
}
