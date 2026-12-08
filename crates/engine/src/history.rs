//! Undo and redo by snapshots. A snapshot of a document is cheap: pictures share their tiles, so
//! only what a step changed takes new memory.

/// The steps that can be undone and redone, oldest first.
#[derive(Clone, Debug)]
pub struct History<T> {
    undo: Vec<T>,
    redo: Vec<T>,
    limit: usize,
}

impl<T> History<T> {
    /// A history keeping at most `limit` steps (at least one).
    pub fn new(limit: usize) -> History<T> {
        History { undo: Vec::new(), redo: Vec::new(), limit: limit.max(1) }
    }

    /// A step was taken: `before` is how things were. Whatever could be redone is gone.
    pub fn record(&mut self, before: T) {
        self.undo.push(before);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Puts `current` back as it was before the last step; false when there is nothing to undo.
    pub fn undo(&mut self, current: &mut T) -> bool {
        let Some(before) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(current, before));
        true
    }

    /// Takes the last undone step again; false when there is nothing to redo.
    pub fn redo(&mut self, current: &mut T) -> bool {
        let Some(after) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(current, after));
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// The steps that can be undone, oldest first.
    pub fn undo_steps(&self) -> &[T] {
        &self.undo
    }

    /// The steps that can be undone, oldest first, to change in place.
    pub fn undo_steps_mut(&mut self) -> &mut [T] {
        &mut self.undo
    }

    /// The steps that can be redone, the next to redo last.
    pub fn redo_steps(&self) -> &[T] {
        &self.redo
    }

    /// Lets go of the `n` oldest steps that can be undone.
    pub fn forget_oldest(&mut self, n: usize) {
        self.undo.drain(..n.min(self.undo.len()));
    }

    /// How many steps can be undone.
    pub fn len(&self) -> usize {
        self.undo.len()
    }

    /// Whether no step can be undone.
    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The step undone last (how things were before it was undone), to change in place.
    pub fn last_redo_mut(&mut self) -> Option<&mut T> {
        self.redo.last_mut()
    }

    /// The step taken last (how things were before it), to change in place.
    pub fn last_undo_mut(&mut self) -> Option<&mut T> {
        self.undo.last_mut()
    }

    /// Keeps only the steps `keep` says to, undone and redone alike.
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.undo.retain(&mut keep);
        self.redo.retain(keep);
    }

    /// Changes every step kept, undone and redone alike.
    pub fn for_each_mut(&mut self, mut f: impl FnMut(&mut T)) {
        self.undo.iter_mut().for_each(&mut f);
        self.redo.iter_mut().for_each(f);
    }

    /// Forgets every step.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_swap_snapshots_and_a_new_step_drops_the_redo() {
        let mut h = History::new(2);
        let mut doc = 0;
        for next in 1..=3 {
            h.record(doc);
            doc = next;
        }
        // only two steps kept
        assert!(h.undo(&mut doc) && doc == 2);
        assert!(h.undo(&mut doc) && doc == 1);
        assert!(!h.undo(&mut doc) && doc == 1);
        assert!(h.redo(&mut doc) && doc == 2);
        h.record(doc);
        doc = 9;
        assert!(!h.can_redo() && h.can_undo());
        assert!(!h.redo(&mut doc));
        h.clear();
        assert!(!h.can_undo());
    }

    #[test]
    fn steps_can_be_marked_and_dropped_from_both_ends() {
        let mut h = History::new(10);
        let mut doc = 0;
        for next in 1..=5 {
            h.record(doc);
            doc = next;
        }
        assert!(h.undo(&mut doc) && doc == 4);
        if let Some(r) = h.last_redo_mut() {
            *r += 101;
        }
        // the odd steps go, from the undone ones too
        h.retain(|v| v % 2 == 0);
        h.for_each_mut(|v| *v *= 10);
        assert_eq!(h.len(), 2);
        assert!(h.redo(&mut doc) && doc == 1060);
        assert!(h.undo(&mut doc) && doc == 4);
        assert!(h.undo(&mut doc) && doc == 20);
        assert!(h.undo(&mut doc) && doc == 0);
        assert!(!h.undo(&mut doc));
        if let Some(u) = h.last_undo_mut() {
            *u = 7;
        }
    }
}
