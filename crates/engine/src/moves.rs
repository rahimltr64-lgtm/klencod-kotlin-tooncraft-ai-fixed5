//! Moving drawings along the timeline and across its rows by dragging them, and reversing them.
//!
//! What is dragged: drawings (one, or several selected together, from any rows) and groups of rows
//! (their cell, in time only). The drawings of one row form a block, from the earliest start to the
//! latest end among them. Every block moves by the same number of rows as the held one, and by the
//! same number of frames as the held one's block lands.
//!
//! A block lands among the target row's drawings (those being dragged away don't count). With the
//! magnet on it goes exactly where it is dropped: the drawing it would overlap and those after it are
//! pushed later as far as needed (gaps further on taking up the push), and on its own row, when a
//! dragged drawing leaves with the next one touching it, the later ones close up by its length. With
//! the magnet off it only goes into free frames: the held block, running into the next drawing, slides
//! back to end right before it when the gap is long enough; otherwise, and for any other block, the
//! spot is refused. Nothing is ever pushed then.
//!
//! A spot is refused as a whole when any block would start before the first frame or land off the
//! rows, on a group of rows (drawings) or another row (a group's cell), or on a locked row.

use std::collections::{HashMap, HashSet};

use crate::groups::block_end;
use crate::project::{AnimationLayer, Clip, Drawing, Id};

/// One thing dragged: a drawing (by id), or a group of rows' cell (the group row's id).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dragged {
    Drawing(Id),
    Group(Id),
}

/// Where a drag would put things: each drawing that moves (dragged or pushed) with its row and
/// start, and each dragged group of rows with how far it moves. `identity`: nothing would change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MovePlan {
    pub drawings: Vec<DrawingMove>,
    pub groups: Vec<(Id, i64)>,
    pub identity: bool,
}

/// A drawing's place after a move: its row (by id) and first frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawingMove {
    pub drawing: Id,
    pub row: Id,
    pub start: u32,
}

/// The dragged things of one row, and where they go.
struct Block {
    source: usize,
    target: usize,
    start: u32,
    end: u32,
    drawings: Vec<(Id, u32)>,
    group: Option<Id>,
}

/// Where a block lands on a row and what it pushes there: the landing frame and every other drawing
/// of the row that moves, with its new start.
fn place(
    row: &AnimationLayer,
    dragged: &HashSet<Id>,
    block: (u32, u32),
    to: i64,
    slide: bool,
    magnet: bool,
) -> Option<(u32, Vec<(Id, u32)>)> {
    let (start, end) = block;
    let length = i64::from(end) - i64::from(start) + 1;
    if to < 1 {
        return None;
    }
    let mut shift: i64 = 0;
    let mut before_end: i64 = 0;
    let mut landing: Option<i64> = None;
    let mut last_end: i64 = 0;
    let mut moved = Vec::new();
    let mut order: Vec<&Drawing> = row.drawings.iter().collect();
    order.sort_by_key(|d| d.start);
    for (k, d) in order.iter().enumerate() {
        if dragged.contains(&d.id) {
            // leaving: with the magnet, the next one touching it closes up
            if magnet && order.get(k + 1).is_some_and(|n| n.start == d.end().saturating_add(1)) {
                shift -= i64::from(d.length);
            }
            continue;
        }
        let (s, len) = (i64::from(d.start) + shift, i64::from(d.length));
        let new_start = match landing {
            None if to > s + len - 1 => {
                before_end = s + len - 1;
                s
            }
            None => {
                let at = if magnet {
                    to
                } else {
                    if length > s - before_end - 1 {
                        return None;
                    }
                    if to <= s - length {
                        to
                    } else if slide {
                        s - length
                    } else {
                        return None;
                    }
                };
                landing = Some(at);
                // pushed past the block when it lands on it (with the magnet)
                s.max(at + length)
            }
            Some(_) if magnet => s.max(last_end + 1),
            Some(_) => s,
        };
        last_end = new_start + len - 1;
        if new_start != i64::from(d.start) {
            moved.push((d.id, u32::try_from(new_start).ok()?));
        }
    }
    let at = landing.unwrap_or(to);
    Some((u32::try_from(at).ok().filter(|f| *f >= 1)?, moved))
}

/// The span a group of rows' cell covers: its first frame (or the first), to its last (or the
/// scene's end).
pub fn group_span(clip: &Clip, row: &AnimationLayer) -> (u32, u32) {
    let g = row.group.unwrap_or_default();
    let start = g.start.unwrap_or(1);
    (start, g.end.unwrap_or_else(|| clip.length()).max(start))
}

impl Clip {
    /// Where dragging `items` (the held one at `held`) would put them with the pointer over the row
    /// at place `to_row` of `rows` (the rows as the timeline lists them, by place in the scene) and
    /// over frame `to_frame`; none when the spot is refused.
    pub fn plan_move(
        &self,
        rows: &[usize],
        items: &[Dragged],
        held: usize,
        to_row: usize,
        to_frame: i64,
        magnet: bool,
    ) -> Option<MovePlan> {
        let row_of = |item: Dragged| -> Option<usize> {
            match item {
                Dragged::Group(id) => self.layers.iter().position(|r| r.id == id && r.is_group()),
                Dragged::Drawing(id) => self.layers.iter().position(|r| r.drawing_index(id).is_some()),
            }
        };
        let held_item = *items.get(held)?;
        let held_row = row_of(held_item)?;
        let held_place = rows.iter().position(|&r| r == held_row)?;
        let offset = to_row as i64 - held_place as i64;
        // the blocks, a row each
        let mut blocks: Vec<Block> = Vec::new();
        for &item in items {
            let source = row_of(item)?;
            let row = self.layers.get(source)?;
            let from = rows.iter().position(|&r| r == source)? as i64;
            let target = *rows.get(usize::try_from(from + offset).ok()?)?;
            let k = match blocks.iter().position(|b| b.source == source) {
                Some(k) => k,
                None => {
                    blocks.push(Block { source, target, start: u32::MAX, end: 0, drawings: Vec::new(), group: None });
                    blocks.len() - 1
                }
            };
            let b = blocks.get_mut(k)?;
            match item {
                Dragged::Group(id) => {
                    let (s, e) = group_span(self, row);
                    b.group = Some(id);
                    b.start = b.start.min(s);
                    b.end = b.end.max(e);
                }
                Dragged::Drawing(id) => {
                    let d = row.drawings.get(row.drawing_index(id)?)?;
                    b.drawings.push((id, d.start));
                    b.start = b.start.min(d.start);
                    b.end = b.end.max(d.end());
                }
            }
        }
        let dragged: HashSet<Id> =
            items.iter().filter_map(|i| if let Dragged::Drawing(id) = i { Some(*id) } else { None }).collect();
        // the held block first, where it is dropped (it may slide); the others by as much
        blocks.sort_by_key(|b| b.source != held_row);
        let mut plan = MovePlan::default();
        let mut delta: Option<i64> = None;
        let mut identity = true;
        for b in &blocks {
            let target = self.layers.get(b.target)?;
            if target.locked {
                return None;
            }
            // pieces of sound land on sound rows only, drawings never on them
            if b.group.is_none() && self.layers.get(b.source).is_some_and(|s| s.sound != target.sound) {
                return None;
            }
            let to = match delta {
                None => to_frame,
                Some(d) => i64::from(b.start) + d,
            };
            if let Some(g) = b.group {
                // a group's cell moves in time on its own row only, with what is in it
                if b.target != b.source || to < 1 {
                    return None;
                }
                let d = to - i64::from(b.start);
                let end = block_end(&self.layers, b.source);
                let inside = self.layers.get(b.source + 1..end).unwrap_or_default();
                if inside.iter().flat_map(|r| &r.drawings).any(|x| i64::from(x.start) + d < 1) {
                    return None;
                }
                delta.get_or_insert(d);
                if d != 0 {
                    identity = false;
                    plan.groups.push((g, d));
                }
                continue;
            }
            if target.is_group() {
                return None;
            }
            if b.target == b.source && to == i64::from(b.start) {
                delta.get_or_insert(0);
                continue;
            }
            let (landing, pushed) = place(target, &dragged, (b.start, b.end), to, delta.is_none(), magnet)?;
            let d = i64::from(landing) - i64::from(b.start);
            delta.get_or_insert(d);
            identity = false;
            for (id, start) in &b.drawings {
                let start = u32::try_from(i64::from(*start) + d).ok().filter(|s| *s >= 1)?;
                plan.drawings.push(DrawingMove { drawing: *id, row: target.id, start });
            }
            for (id, start) in pushed {
                plan.drawings.push(DrawingMove { drawing: id, row: target.id, start });
            }
        }
        // what lands where it was changes nothing
        let unmoved = |m: &DrawingMove| {
            self.layers
                .iter()
                .any(|r| r.id == m.row && r.drawings.iter().any(|d| d.id == m.drawing && d.start == m.start))
        };
        plan.drawings.retain(|m| !unmoved(m));
        plan.identity = identity || (plan.drawings.is_empty() && plan.groups.is_empty());
        Some(plan)
    }

    /// Makes the moves `plan` says: each drawing to its row and frame (kept in order on its row, any
    /// overlap left pushed along), each group of rows with all in it. False when nothing changed.
    pub fn apply_move(&mut self, plan: &MovePlan) -> bool {
        if plan.identity {
            return false;
        }
        let mut touched: HashSet<Id> = HashSet::new();
        // take the moving drawings off their rows, then put each where it goes
        let mut taken: HashMap<Id, Drawing> = HashMap::new();
        for m in &plan.drawings {
            for row in &mut self.layers {
                if let Some(i) = row.drawing_index(m.drawing) {
                    touched.insert(row.id);
                    taken.insert(m.drawing, row.drawings.remove(i));
                    break;
                }
            }
        }
        for m in &plan.drawings {
            let Some(d) = taken.remove(&m.drawing) else { continue };
            let Some(row) = self.layers.iter_mut().find(|r| r.id == m.row) else { continue };
            touched.insert(row.id);
            row.drawings.push(Drawing { start: m.start.max(1), ..d });
        }
        // a group with what is in it: its frames, its rows' drawings, the groups inside
        for &(id, d) in &plan.groups {
            let Some(g) = self.layers.iter().position(|r| r.id == id) else { continue };
            let end = block_end(&self.layers, g);
            let shift = |f: u32| u32::try_from((i64::from(f) + d).max(1)).unwrap_or(1);
            for (k, row) in self.layers.iter_mut().enumerate().take(end).skip(g) {
                if let Some(group) = row.group.as_mut() {
                    if k == g {
                        group.start = Some(shift(group.start.unwrap_or(1)));
                    } else {
                        group.start = group.start.map(shift);
                    }
                    group.end = group.end.map(shift);
                }
                for x in &mut row.drawings {
                    x.start = shift(x.start);
                }
                touched.insert(row.id);
            }
        }
        for row in self.layers.iter_mut().filter(|r| touched.contains(&r.id)) {
            settle(row);
        }
        true
    }

    /// Reverses the drawings `ids` of one row inside the frames they span: each keeps its length,
    /// the first takes the last's place and so on, the gaps between them mirrored. False when they
    /// aren't two or more of one row.
    pub fn reverse_drawings(&mut self, ids: &[Id]) -> bool {
        let Some(row) = self.layers.iter_mut().find(|r| ids.iter().any(|id| r.drawing_index(*id).is_some())) else {
            return false;
        };
        let mine: Vec<usize> =
            row.drawings.iter().enumerate().filter(|(_, d)| ids.contains(&d.id)).map(|(i, _)| i).collect();
        if mine.len() < 2 || mine.len() != ids.len() {
            return false;
        }
        let first = mine.iter().filter_map(|&i| row.drawings.get(i)).map(|d| d.start).min().unwrap_or(1);
        let last = mine.iter().filter_map(|&i| row.drawings.get(i)).map(Drawing::end).max().unwrap_or(first);
        for &i in &mine {
            if let Some(d) = row.drawings.get_mut(i) {
                d.start = first + last - d.end();
            }
        }
        row.drawings.sort_by_key(|d| d.start);
        true
    }
}

/// Keeps a row's drawings in order, one that would start on or before the end of the one before it
/// pushed to start right after it.
fn settle(row: &mut AnimationLayer) {
    row.drawings.sort_by_key(|d| d.start);
    let mut next = 1;
    for d in &mut row.drawings {
        d.start = d.start.max(next);
        next = d.end().saturating_add(1);
    }
}

/// Moves the group of rows `rows[0]` (the rest of `rows` what is in it) to start on frame `start`,
/// keeping its length: its last frame (`scene_end` when it has none) moves as far as its first, and
/// so does everything in it (see [`retime_group_start`]). Whether it moved.
pub fn retime_group(rows: &mut [AnimationLayer], start: u32, scene_end: u32) -> bool {
    retime_group_start(rows, start, true, scene_end)
}

/// Moves the first frame of the group of rows `rows[0]` (the rest of `rows` what is in it) to
/// `start` (from 1; a first frame it hadn't is set), and what is in it as far: the groups inside
/// it (their first frames set, their last frames never before them), the drawings of each row
/// inside (a row held so its first drawing stays on frame 1 or later) and every key of all of them
/// and of their effects. With `move_end` its last frame (`scene_end` when it has none) moves as far
/// too; else it stays, and `start` may not pass it. Whether it moved.
pub fn retime_group_start(rows: &mut [AnimationLayer], start: u32, move_end: bool, scene_end: u32) -> bool {
    let Some(g) = rows.first().and_then(|r| r.group) else { return false };
    if start < 1 || g.start == Some(start) || (!move_end && g.end.is_some_and(|e| start > e)) {
        return false;
    }
    let d = i64::from(start) - i64::from(g.start.unwrap_or(1));
    let at_least = |f: i64, floor: i64| u32::try_from(f.max(floor)).unwrap_or(u32::MAX);
    for (k, row) in rows.iter_mut().enumerate() {
        let mut by = d;
        if let Some(group) = row.group.as_mut() {
            if k == 0 {
                group.start = Some(start);
                if move_end {
                    group.end = Some(at_least(i64::from(group.end.unwrap_or(scene_end)) + d, 1));
                }
            } else {
                let s = at_least(i64::from(group.start.unwrap_or(1)) + d, 1);
                group.start = Some(s);
                group.end = group.end.map(|e| at_least(i64::from(e) + d, i64::from(s)));
            }
        } else {
            if let Some(first) = row.drawings.iter().map(|x| x.start).min() {
                by = d.max(1 - i64::from(first));
            }
            for x in &mut row.drawings {
                x.start = at_least(i64::from(x.start) + by, 1);
            }
            settle(row);
        }
        if d != 0 {
            row.keyframes.shift(by);
            for e in &mut row.effects {
                e.keyframes.shift(d);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::groups::Group;
    use crate::project::Project;

    /// A scene of rows, each with drawings at the spans given; the project and the drawings' ids by
    /// row.
    fn scene(rows: &[&[(u32, u32)]]) -> (Clip, Vec<Vec<Id>>) {
        let mut p = Project::new("t", 8, 8, 24);
        let mut layers = Vec::new();
        let mut ids = Vec::new();
        for (k, spans) in rows.iter().enumerate() {
            let mut row = p.new_animation_layer(&format!("R{k}"));
            row.drawings = spans.iter().map(|&(s, n)| p.new_drawing(s, n)).collect();
            ids.push(row.drawings.iter().map(|d| d.id).collect());
            layers.push(row);
        }
        let mut clip = p.scenes.remove(0);
        clip.layers = layers;
        (clip, ids)
    }

    fn spans(clip: &Clip, row: usize) -> Vec<(u32, u32)> {
        clip.layers[row].drawings.iter().map(|d| (d.start, d.length)).collect()
    }

    /// Drags `items` (the first held) to row place `to_row`, frame `to`, and applies it; whether it
    /// was allowed.
    fn drag(clip: &mut Clip, items: &[Dragged], to_row: usize, to: i64, magnet: bool) -> bool {
        let rows: Vec<usize> = (0..clip.layers.len()).collect();
        match clip.plan_move(&rows, items, 0, to_row, to, magnet) {
            Some(plan) => {
                clip.apply_move(&plan);
                assert!(clip.layers.iter().all(AnimationLayer::is_well_formed));
                true
            }
            None => false,
        }
    }

    fn order(clip: &Clip, row: usize, ids: &[Id]) -> Vec<(usize, u32)> {
        clip.layers[row].drawings.iter().map(|d| (ids.iter().position(|i| *i == d.id).unwrap_or(99), d.start)).collect()
    }

    #[test]
    fn with_the_magnet_a_dragged_drawing_goes_where_dropped_and_the_others_make_room() {
        // A B C D on frames 1-4: B onto 3 gives A C B D, onto 4 A C D B, onto 1 B A C D
        for (to, want) in [(3, vec![(0, 1), (2, 2), (1, 3), (3, 4)]), (4, vec![(0, 1), (2, 2), (3, 3), (1, 4)])] {
            let (mut c, ids) = scene(&[&[(1, 1), (2, 1), (3, 1), (4, 1)]]);
            assert!(drag(&mut c, &[Dragged::Drawing(ids[0][1])], 0, to, true));
            assert_eq!(order(&c, 0, &ids[0]), want);
        }
        let (mut c, ids) = scene(&[&[(1, 1), (2, 1), (3, 1), (4, 1)]]);
        assert!(drag(&mut c, &[Dragged::Drawing(ids[0][1])], 0, 1, true));
        assert_eq!(order(&c, 0, &ids[0]), vec![(1, 1), (0, 2), (2, 3), (3, 4)]);
        // into the middle of a long drawing: it goes after the block whole; a gap further on takes
        // up the push
        let (mut c, ids) = scene(&[&[(1, 3), (8, 1), (12, 1)]]);
        assert!(drag(&mut c, &[Dragged::Drawing(ids[0][2])], 0, 2, true));
        assert_eq!(spans(&c, 0), vec![(2, 1), (3, 3), (8, 1)]);
        // where it already is: nothing to do
        let (c, ids) = scene(&[&[(1, 1), (2, 1)]]);
        let plan = c.plan_move(&[0], &[Dragged::Drawing(ids[0][1])], 0, 0, 2, true).unwrap();
        assert!(plan.identity && plan.drawings.is_empty());
    }

    #[test]
    fn without_the_magnet_only_free_frames_take_it_and_the_held_block_slides_back_into_a_gap() {
        // A B C D on frames 1-4: B onto C slides back into its own frame (nothing changes), onto
        // D finds no room
        let (mut c, ids) = scene(&[&[(1, 1), (2, 1), (3, 1), (4, 1)]]);
        let plan = c.plan_move(&[0], &[Dragged::Drawing(ids[0][1])], 0, 0, 3, false).unwrap();
        assert!(plan.identity);
        assert!(!drag(&mut c, &[Dragged::Drawing(ids[0][1])], 0, 4, false));
        let (mut c, ids) = scene(&[&[(1, 1), (5, 1)]]);
        assert!(drag(&mut c, &[Dragged::Drawing(ids[0][0])], 0, 3, false));
        assert_eq!(spans(&c, 0), vec![(3, 1), (5, 1)]);
        let (mut c, ids) = scene(&[&[(1, 1), (5, 1)]]);
        assert!(drag(&mut c, &[Dragged::Drawing(ids[0][0])], 0, 5, false));
        assert_eq!(spans(&c, 0), vec![(4, 1), (5, 1)]);
        // its own frames count as free; a gap too short for it doesn't take it
        let (mut c, ids) = scene(&[&[(1, 2), (4, 1)]]);
        assert!(drag(&mut c, &[Dragged::Drawing(ids[0][0])], 0, 3, false));
        assert_eq!(spans(&c, 0), vec![(2, 2), (4, 1)]);
        let (mut c, ids) = scene(&[&[(1, 1), (3, 1), (5, 2)]]);
        assert!(!drag(&mut c, &[Dragged::Drawing(ids[0][2])], 0, 2, false));
    }

    #[test]
    fn several_drawings_move_by_the_held_ones_rows_and_frames_together() {
        // R0: A[1] B[2]; R1: C[1] D[2]; R2 empty: B and D down a row, B held
        let (mut c, ids) = scene(&[&[(1, 1), (2, 1)], &[(1, 1), (2, 1)], &[]]);
        let items = [Dragged::Drawing(ids[0][1]), Dragged::Drawing(ids[1][1])];
        assert!(drag(&mut c, &items, 1, 2, true));
        assert_eq!(order(&c, 0, &ids[0]), vec![(0, 1)]);
        assert_eq!(order(&c, 1, &[ids[1][0], ids[0][1]]), vec![(0, 1), (1, 2)]);
        assert_eq!(order(&c, 2, &[ids[1][1]]), vec![(0, 2)]);
        // off the rows, or a block before the first frame: refused as a whole
        let (mut c, ids) = scene(&[&[(3, 1)], &[(1, 1)]]);
        let items = [Dragged::Drawing(ids[0][0]), Dragged::Drawing(ids[1][0])];
        assert!(!drag(&mut c, &items, 1, 3, true));
        assert!(!drag(&mut c, &items, 0, 2, true));
        assert!(drag(&mut c, &items, 0, 4, true));
        assert_eq!((spans(&c, 0), spans(&c, 1)), (vec![(4, 1)], vec![(2, 1)]));
        // a locked row takes nothing
        let (mut c, ids) = scene(&[&[(1, 1)], &[]]);
        c.layers[1].locked = true;
        assert!(!drag(&mut c, &[Dragged::Drawing(ids[0][0])], 1, 1, true));
    }

    #[test]
    fn a_block_keeps_its_spacing_and_what_lies_inside_it_is_in_the_way() {
        // A[1-2] X[3] B[4-6], A and B a frame later: X closes up behind them with the magnet
        let (mut c, ids) = scene(&[&[(1, 2), (3, 1), (4, 3)]]);
        let items = [Dragged::Drawing(ids[0][0]), Dragged::Drawing(ids[0][2])];
        let mut off = c.clone();
        assert!(drag(&mut c, &items, 0, 2, true));
        assert_eq!(order(&c, 0, &ids[0]), vec![(1, 1), (0, 2), (2, 5)]);
        assert!(!drag(&mut off, &items, 0, 2, false));
    }

    #[test]
    fn a_group_of_rows_moves_in_time_with_what_is_in_it() {
        let (mut c, ids) = scene(&[&[], &[(1, 1), (3, 2)], &[(2, 1)]]);
        c.layers[0].group = Some(Group { end: Some(6), ..Group::default() });
        c.layers[1].depth = 1;
        let g = c.layers[0].id;
        assert!(drag(&mut c, &[Dragged::Group(g)], 0, 3, true));
        assert_eq!(c.layers[0].group.map(|g| (g.start, g.end)), Some((Some(3), Some(8))));
        assert_eq!(spans(&c, 1), vec![(3, 1), (5, 2)]);
        assert_eq!(spans(&c, 2), vec![(2, 1)]);
        assert!(!drag(&mut c, &[Dragged::Group(g)], 1, 3, true));
        assert!(!drag(&mut c, &[Dragged::Drawing(ids[2][0])], 0, 1, true));
    }

    #[test]
    fn a_group_of_rows_retimed_starts_on_the_frame_keeping_its_length() {
        // G[5-10] holding R1 with drawings at 5 and 7-8, and an inner group H[6-] holding R2 at 6
        let (mut c, _) = scene(&[&[], &[(5, 1), (7, 2)], &[], &[(6, 1)]]);
        c.layers[0].group = Some(Group { start: Some(5), end: Some(10), ..Group::default() });
        c.layers[2].group = Some(Group { start: Some(6), ..Group::default() });
        for (k, depth) in [(1, 1), (2, 1), (3, 2)] {
            c.layers[k].depth = depth;
        }
        assert!(retime_group(&mut c.layers, 20, 12));
        assert_eq!(c.layers[0].group.map(|g| (g.start, g.end)), Some((Some(20), Some(25))));
        assert_eq!(spans(&c, 1), vec![(20, 1), (22, 2)]);
        assert_eq!(c.layers[2].group.map(|g| (g.start, g.end)), Some((Some(21), None)));
        assert_eq!(spans(&c, 3), vec![(21, 1)]);
        // back earlier; a group with no bounds counts from the first frame to the scene's end
        assert!(retime_group(&mut c.layers, 2, 12));
        assert_eq!(spans(&c, 1), vec![(2, 1), (4, 2)]);
        c.layers[0].group = Some(Group::default());
        assert!(retime_group(&mut c.layers, 3, 12));
        assert_eq!(c.layers[0].group.map(|g| (g.start, g.end)), Some((Some(3), Some(14))));
        // not a group, or no frame: nothing
        assert!(!retime_group(&mut c.layers[1..], 3, 12));
        assert!(!retime_group(&mut c.layers, 0, 12));
    }

    #[test]
    fn reversing_mirrors_the_drawings_in_their_span() {
        let (mut c, ids) = scene(&[&[(1, 1), (2, 2), (6, 1)], &[(1, 1)]]);
        assert!(c.reverse_drawings(&ids[0]));
        assert_eq!(order(&c, 0, &ids[0]), vec![(2, 1), (1, 4), (0, 6)]);
        assert_eq!(spans(&c, 0), vec![(1, 1), (4, 2), (6, 1)]);
        // one alone, or of two rows: nothing
        assert!(!c.reverse_drawings(&ids[0][..1]));
        assert!(!c.reverse_drawings(&[ids[0][0], ids[1][0]]));
    }

    #[test]
    fn the_start_of_a_group_moves_what_is_in_it_with_its_keys_and_keeps_its_end() {
        use crate::easing::{EaseKind, Easing};
        use crate::keyframes::{FLOAT, KeyValue, OPACITY};
        // G[1-8] (an opacity key on its frame 2) holding R1 at 1 and 3-4, R2 at 2
        let (mut c, _) = scene(&[&[], &[(1, 1), (3, 2)], &[(2, 1)]]);
        c.layers[0].group = Some(Group { end: Some(8), ..Group::default() });
        let e = Easing::new(EaseKind::Linear);
        c.layers[0].keyframes.channel_mut(OPACITY, FLOAT).unwrap().set(1, KeyValue::Float(0.5), &e);
        for k in [1, 2] {
            c.layers[k].depth = 1;
        }
        assert!(retime_group_start(&mut c.layers, 3, false, 8));
        assert_eq!(c.layers[0].group.map(|g| (g.start, g.end)), Some((Some(3), Some(8))));
        assert_eq!(c.layers[0].keyframes.channel(OPACITY).unwrap().keys[0].frame, 3);
        assert_eq!(spans(&c, 1), vec![(3, 1), (5, 2)]);
        assert_eq!(spans(&c, 2), vec![(4, 1)]);
        // the same start again: nothing; then back by 4: each row stops with its first drawing on frame 1
        assert!(!retime_group_start(&mut c.layers[..2], 3, false, 8));
        c.layers[0].group = Some(Group { start: Some(5), end: Some(8), ..Group::default() });
        assert!(retime_group_start(&mut c.layers, 1, false, 8));
        assert_eq!(spans(&c, 1), vec![(1, 1), (3, 2)]);
        assert_eq!(spans(&c, 2), vec![(1, 1)]);
        // never past its own last frame
        assert!(!retime_group_start(&mut c.layers, 9, false, 8));
    }
}
