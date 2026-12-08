//! Groups in a list of layers (a drawing's) or of rows (a scene's).
//!
//! A list stays flat, its top entry first, each entry with its depth: 0 at the top level, one more
//! inside each group. A group's members are the entries right after it that are deeper than it, so
//! a group and everything in it are always one block of the list, the group first. The lists show
//! every entry but those inside a collapsed group.

use crate::playback::LoopMode;

/// How deep groups may nest.
pub const MOST_DEPTH: usize = 16;

/// An entry of a list that can hold groups.
pub trait Nested {
    /// 0 at the top level, its group's depth + 1 inside a group.
    fn depth(&self) -> usize;
    fn set_depth(&mut self, depth: usize);
    /// Whether it is a group (and so may hold entries).
    fn is_group(&self) -> bool;
    /// A group whose members are folded away in the lists.
    fn is_collapsed(&self) -> bool;
}

/// A group's own state, beyond what every layer has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Group {
    /// Its members are folded away in the lists.
    pub collapsed: bool,
    /// A group of rows shows (with all in it) only from its first frame to its last (from 1; none:
    /// no bound).
    pub start: Option<u32>,
    pub end: Option<u32>,
    /// A group of rows repeats what is in it past its content's end, up to its last frame: round
    /// and round, or back and forth (none: no repeat).
    pub looping: Option<LoopMode>,
}

/// One past the last entry inside entry `i` (`i + 1` for a layer or an empty group).
pub fn block_end<T: Nested>(list: &[T], i: usize) -> usize {
    let Some(depth) = list.get(i).map(Nested::depth) else { return i };
    list.iter().skip(i + 1).position(|e| e.depth() <= depth).map_or(list.len(), |k| i + 1 + k)
}

/// The group entry `i` is in.
pub fn parent<T: Nested>(list: &[T], i: usize) -> Option<usize> {
    let depth = list.get(i)?.depth();
    if depth == 0 {
        return None;
    }
    (0..i).rev().find(|&k| list.get(k).is_some_and(|e| e.depth() < depth))
}

/// The groups entry `i` is in, outermost first.
pub fn ancestors<T: Nested>(list: &[T], i: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = i;
    while let Some(g) = parent(list, at) {
        out.push(g);
        at = g;
    }
    out.reverse();
    out
}

/// The entries right inside group `g`, in order.
pub fn children<T: Nested>(list: &[T], g: usize) -> Vec<usize> {
    let Some(depth) = list.get(g).map(Nested::depth) else { return Vec::new() };
    (g + 1..block_end(list, g)).filter(|&k| list.get(k).is_some_and(|e| e.depth() == depth + 1)).collect()
}

/// The entries beside entry `i` in its group (or at the top level), itself among them, in order.
pub fn siblings<T: Nested>(list: &[T], i: usize) -> Vec<usize> {
    match parent(list, i) {
        Some(g) => children(list, g),
        None => (0..list.len()).filter(|&k| list.get(k).is_some_and(|e| e.depth() == 0)).collect(),
    }
}

/// The entries the lists show: all but those inside a collapsed group.
pub fn shown<T: Nested>(list: &[T]) -> Vec<usize> {
    let mut out = Vec::with_capacity(list.len());
    let mut i = 0;
    while let Some(e) = list.get(i) {
        out.push(i);
        i = if e.is_group() && e.is_collapsed() { block_end(list, i) } else { i + 1 };
    }
    out
}

/// Whether entry `i` is inside a group that hides it (`hidden` says which do) or is one.
pub fn hidden_by<T: Nested>(list: &[T], i: usize, hidden: impl Fn(&T) -> bool) -> bool {
    std::iter::once(i).chain(ancestors(list, i)).any(|k| list.get(k).is_some_and(&hidden))
}

/// Keeps the depths possible: the first entry at the top level, and none deeper than one inside the
/// entry above it (when that is a group) or than that entry.
pub fn normalise<T: Nested>(list: &mut [T]) {
    let mut most = 0;
    for e in list.iter_mut() {
        let depth = e.depth().min(most).min(MOST_DEPTH);
        e.set_depth(depth);
        most = if e.is_group() { depth + 1 } else { depth };
    }
}

/// Where a moved entry lands, by the entry it is dropped on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    /// Right above entry `i`, beside it.
    Above(usize),
    /// Right below entry `i` (and what is in it), beside it; below an open group, at the top of it.
    Below(usize),
    /// At the top of group `i`.
    Into(usize),
    /// Last of all, at the top level.
    End,
}

/// The group a drop puts its entry in, and how deep.
pub fn drop_parent<T: Nested>(list: &[T], to: Drop) -> Option<(Option<usize>, usize)> {
    Some(match to {
        Drop::Above(r) => (parent(list, r), list.get(r)?.depth()),
        Drop::Below(r) => {
            let e = list.get(r)?;
            if e.is_group() && !e.is_collapsed() { (Some(r), e.depth() + 1) } else { (parent(list, r), e.depth()) }
        }
        Drop::Into(g) => {
            let e = list.get(g).filter(|e| e.is_group())?;
            (Some(g), e.depth() + 1)
        }
        Drop::End => (None, 0),
    })
}

/// Moves entry `from` (with what is in it) to `to`; its new place, or none when it can't go there
/// (inside itself, too deep, outside the list) or would stay where it is.
pub fn move_block<T: Nested>(list: &mut Vec<T>, from: usize, to: Drop) -> Option<usize> {
    move_block_within(list, from, to, MOST_DEPTH)
}

/// [`move_block`] in a list whose entries may nest `most` deep.
pub fn move_block_within<T: Nested>(list: &mut Vec<T>, from: usize, to: Drop, most: usize) -> Option<usize> {
    let end = block_end(list, from);
    if from >= list.len() {
        return None;
    }
    let (at, depth) = match to {
        Drop::Above(r) => (r, list.get(r)?.depth()),
        Drop::Below(r) => {
            let e = list.get(r)?;
            if e.is_group() && !e.is_collapsed() { (r + 1, e.depth() + 1) } else { (block_end(list, r), e.depth()) }
        }
        Drop::Into(g) => (g + 1, list.get(g).filter(|e| e.is_group())?.depth() + 1),
        Drop::End => (list.len(), 0),
    };
    // dropped on itself or on what is in it: it stays
    if let Drop::Above(r) | Drop::Below(r) | Drop::Into(r) = to
        && (from..end).contains(&r)
    {
        return None;
    }
    let shift = depth as isize - list.get(from)?.depth() as isize;
    let deepest = list.get(from..end)?.iter().map(Nested::depth).max().unwrap_or(0);
    if deepest as isize + shift > most as isize {
        return None;
    }
    let landing = if at > from { at - (end - from) } else { at };
    if landing == from && shift == 0 {
        return None;
    }
    let mut block: Vec<T> = list.drain(from..end).collect();
    for e in &mut block {
        e.set_depth((e.depth() as isize + shift).max(0) as usize);
    }
    let landing = landing.min(list.len());
    list.splice(landing..landing, block);
    Some(landing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct E(&'static str, usize, Option<bool>);

    impl Nested for E {
        fn depth(&self) -> usize {
            self.1
        }
        fn set_depth(&mut self, depth: usize) {
            self.1 = depth;
        }
        fn is_group(&self) -> bool {
            self.2.is_some()
        }
        fn is_collapsed(&self) -> bool {
            self.2 == Some(true)
        }
    }

    /// G (open) holding a, H (collapsed) holding b; then c.
    fn list() -> Vec<E> {
        vec![E("G", 0, Some(false)), E("a", 1, None), E("H", 1, Some(true)), E("b", 2, None), E("c", 0, None)]
    }

    fn shape(l: &[E]) -> Vec<(&'static str, usize)> {
        l.iter().map(|e| (e.0, e.1)).collect()
    }

    #[test]
    fn blocks_parents_and_what_shows() {
        let l = list();
        assert_eq!((block_end(&l, 0), block_end(&l, 1), block_end(&l, 2), block_end(&l, 4)), (4, 2, 4, 5));
        assert_eq!((parent(&l, 0), parent(&l, 1), parent(&l, 3), parent(&l, 4)), (None, Some(0), Some(2), None));
        assert_eq!(ancestors(&l, 3), vec![0, 2]);
        assert_eq!(children(&l, 0), vec![1, 2]);
        assert_eq!((siblings(&l, 2), siblings(&l, 4), siblings(&l, 3)), (vec![1, 2], vec![0, 4], vec![3]));
        assert_eq!(shown(&l), vec![0, 1, 2, 4]);
        assert!(hidden_by(&l, 3, |e| e.0 == "G") && !hidden_by(&l, 4, |e| e.0 == "G"));
    }

    #[test]
    fn impossible_depths_are_brought_back() {
        let mut l = vec![E("a", 2, None), E("G", 0, Some(false)), E("b", 3, None), E("c", 1, None)];
        normalise(&mut l);
        assert_eq!(shape(&l), [("a", 0), ("G", 0), ("b", 1), ("c", 1)]);
    }

    #[test]
    fn entries_move_with_what_is_in_them() {
        // c into G: at its top
        let mut l = list();
        assert_eq!(move_block(&mut l, 4, Drop::Into(0)), Some(1));
        assert_eq!(shape(&l), [("G", 0), ("c", 1), ("a", 1), ("H", 1), ("b", 2)]);
        // H (with b) out, below c
        let mut l = list();
        assert_eq!(move_block(&mut l, 2, Drop::Below(4)), Some(3));
        assert_eq!(shape(&l), [("G", 0), ("a", 1), ("c", 0), ("H", 0), ("b", 1)]);
        // below an open group: into its top; below a collapsed one: after it
        let mut l = list();
        assert_eq!(move_block(&mut l, 4, Drop::Below(0)), Some(1));
        assert_eq!(l[1], E("c", 1, None));
        let mut l = list();
        assert_eq!(move_block(&mut l, 4, Drop::Below(2)), Some(4));
        assert_eq!(shape(&l), [("G", 0), ("a", 1), ("H", 1), ("b", 2), ("c", 1)]);
        // a above G: out of it, first
        let mut l = list();
        assert_eq!(move_block(&mut l, 1, Drop::Above(0)), Some(0));
        assert_eq!(shape(&l), [("a", 0), ("G", 0), ("H", 1), ("b", 2), ("c", 0)]);
        // never into itself or what is in it; staying put moves nothing
        let mut l = list();
        assert_eq!(move_block(&mut l, 0, Drop::Into(2)), None);
        assert_eq!(move_block(&mut l, 0, Drop::Below(1)), None);
        assert_eq!(move_block(&mut l, 0, Drop::Into(0)), None);
        assert_eq!(move_block(&mut l, 1, Drop::Above(1)), None);
        assert_eq!(move_block(&mut l, 1, Drop::Below(0)), None);
        assert_eq!(move_block(&mut l, 4, Drop::Below(4)), None);
        assert_eq!(l, list());
        // c below the collapsed H's block when dropped below b (inside H): beside b
        let mut l = list();
        assert_eq!(move_block(&mut l, 4, Drop::Below(3)), Some(4));
        assert_eq!(shape(&l), [("G", 0), ("a", 1), ("H", 1), ("b", 2), ("c", 2)]);
        // last of all
        let mut l = list();
        assert_eq!(move_block(&mut l, 1, Drop::End), Some(4));
        assert_eq!(shape(&l), [("G", 0), ("H", 1), ("b", 2), ("c", 0), ("a", 0)]);
        assert_eq!(move_block(&mut l, 4, Drop::End), None);
        assert_eq!(drop_parent(&list(), Drop::Below(3)), Some((Some(2), 2)));
        assert_eq!(drop_parent(&list(), Drop::Into(1)), None);
    }
}
