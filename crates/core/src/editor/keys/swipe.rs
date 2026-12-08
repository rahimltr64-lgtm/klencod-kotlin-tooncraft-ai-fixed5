//! A press on a keyframe mode property row's label, or on a section's header: let go where it went
//! down, a tap (see [`Editor::tap_key_row`], [`Editor::tap_key_header`]); moved off nearly level
//! before anything else, a swipe, as a row of the Layers panel or the timeline is swiped. The label
//! follows the pointer to the right (dragging behind it past the swipe strip) and, let go however
//! far it went, the row (or the header alone, not the rows under it) joins the selected ones or,
//! selected already, leaves them, even the last one; the keys, the row tapped last and the menus
//! stay as they were (one joining from another timeline row's block selects that row first). Then
//! the label goes back to its place. A move mostly up or down within the
//! first few moves calls the swipe off; a swipe to the left does nothing.

use tooncraft_engine::geom::Vec2;

use super::{Editor, KeySpec, RowPick};
use crate::editor::reorder::{HOLD_SLOP, SWIPE_BACK_SECONDS, SWIPE_CHECKS, ease_in_out, level, progress, swipe_offset};

/// What letting go of a label's press did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum KeyLabelRelease {
    /// Neither a tap nor a swipe that did something (moved off up or down, or swiped left).
    Ignored,
    /// A tap: the row (or header) picked (see [`Editor::tap_key_row`]); `menu` when its menu is due.
    Tap { menu: bool },
    /// A swipe: the row (or header) joined the selected ones or left them.
    Swiped,
}

/// A label shown moved right by a swipe (`offset` interface units), or going back after one: row
/// `row`'s, or (`header`) the header's over it.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct KeyLabelSlide {
    pub row: u32,
    pub header: bool,
    pub offset: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// Down, not moved off yet: a tap if let go now.
    Holding,
    /// Swiped: the label `offset` to the right, its first moves still `checks` checked for going
    /// up or down.
    Swiping { offset: f32, checks: u8 },
    /// Moved off up or down: nothing when let go.
    Failed,
    /// Let go (or called off) after a swipe: the label going back from `from`.
    Back { since: f64, from: f32 },
}

/// A press on property row `row`'s label (`header`: on the header over it), from `start`
/// (interface units).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LabelPress {
    row: usize,
    header: bool,
    start: Vec2,
    phase: Phase,
}

impl Editor {
    /// A press goes down on property row `row`'s label at `at`. False when there is no such row.
    pub fn key_label_press(&mut self, row: usize, at: Vec2) -> bool {
        if row >= self.key_specs().len() {
            return false;
        }
        self.key_label = Some(LabelPress { row, header: false, start: at, phase: Phase::Holding });
        true
    }

    /// A press goes down on the header over property row `row` at `at`. False when the row has no
    /// header over it.
    pub fn key_header_press(&mut self, row: usize, at: Vec2) -> bool {
        if !self.key_specs().get(row).is_some_and(|s| s.header.is_some()) {
            return false;
        }
        self.key_label = Some(LabelPress { row, header: true, start: at, phase: Phase::Holding });
        true
    }

    /// The press moves to `at` at time `now` (seconds).
    pub fn key_label_move(&mut self, at: Vec2, now: f64) {
        let Some(press) = self.key_label.as_mut() else { return };
        let d = at - press.start;
        press.phase = match press.phase {
            Phase::Holding if d.length() > HOLD_SLOP => {
                if level(d) {
                    Phase::Swiping { offset: swipe_offset(d.x), checks: 0 }
                } else {
                    Phase::Failed
                }
            }
            Phase::Swiping { offset, checks } if checks < SWIPE_CHECKS && !level(d) => {
                Phase::Back { since: now, from: offset }
            }
            Phase::Swiping { checks, .. } => {
                Phase::Swiping { offset: swipe_offset(d.x), checks: checks.saturating_add(1) }
            }
            other => other,
        };
        self.changed();
    }

    /// The press is let go at time `now`: a tap picks the row (or header), a swipe to the right
    /// puts it into the selected ones or takes it out.
    pub fn key_label_release(&mut self, now: f64) -> KeyLabelRelease {
        let Some(press) = self.key_label else { return KeyLabelRelease::Ignored };
        match press.phase {
            Phase::Holding => {
                self.key_label = None;
                let menu = if press.header { self.tap_key_header(press.row) } else { self.tap_key_row(press.row) };
                KeyLabelRelease::Tap { menu }
            }
            Phase::Swiping { offset, .. } => {
                self.key_label = Some(LabelPress { phase: Phase::Back { since: now, from: offset }, ..press });
                let swipe = |e: &mut Editor| {
                    if press.header { e.swipe_key_header(press.row) } else { e.swipe_key_row(press.row) }
                };
                if offset > 0.0 && swipe(self) {
                    KeyLabelRelease::Swiped
                } else {
                    self.changed();
                    KeyLabelRelease::Ignored
                }
            }
            Phase::Failed => {
                self.key_label = None;
                KeyLabelRelease::Ignored
            }
            Phase::Back { .. } => KeyLabelRelease::Ignored,
        }
    }

    /// The system took the press (or the pointer left): nothing happens, a swiped label goes back.
    pub fn key_label_cancel(&mut self, now: f64) {
        let Some(press) = self.key_label else { return };
        self.key_label = match press.phase {
            Phase::Swiping { offset, .. } => {
                Some(LabelPress { phase: Phase::Back { since: now, from: offset }, ..press })
            }
            Phase::Back { .. } => Some(press),
            Phase::Holding | Phase::Failed => None,
        };
        self.changed();
    }

    /// Whether a label's press is being followed: the interface sends its moves and its release.
    pub fn key_label_pressed(&self) -> bool {
        self.key_label.is_some_and(|p| !matches!(p.phase, Phase::Back { .. }))
    }

    /// The label shown moved at time `now`: while swiped or going back (none when it is home).
    pub fn key_label_slide(&mut self, now: f64) -> Option<KeyLabelSlide> {
        let press = self.key_label?;
        let offset = match press.phase {
            Phase::Swiping { offset, .. } => offset,
            Phase::Back { since, from } => {
                let t = progress(now, since, SWIPE_BACK_SECONDS);
                if t >= 1.0 {
                    self.key_label = None;
                    return None;
                }
                from * (1.0 - ease_in_out(t))
            }
            Phase::Holding | Phase::Failed => return None,
        };
        Some(KeyLabelSlide { row: press.row as u32, header: press.header, offset })
    }

    /// Property row `row` swiped to the right: it joins the selected rows, or, selected, leaves
    /// them (even the last one). The selected keys, the row tapped last (while it stays selected)
    /// and the menus stay; a row of another timeline row's block joining selects that row first.
    /// False when there is no such row.
    pub fn swipe_key_row(&mut self, row: usize) -> bool {
        let Some((pick, home)) = self.key_specs().get(row).map(|s| (s.pick(), s.home)) else { return false };
        if !self.key_pick.rows.remove(&pick) {
            self.select_home_row(home);
            self.key_pick.rows.insert(pick);
        }
        self.swiped();
        true
    }

    /// The header over property row `row` swiped to the right: it alone (not the rows under it)
    /// joins the selected ones, or, selected, leaves them. The rest as [`Editor::swipe_key_row`].
    /// False when the row has no header over it.
    pub fn swipe_key_header(&mut self, row: usize) -> bool {
        let Some((pick, home)) =
            self.key_specs().get(row).filter(|s| s.header.is_some()).map(|s| (KeySpec::header_pick(s), s.home))
        else {
            return false;
        };
        if !self.key_pick.headers.remove(&pick) {
            self.select_home_row(home);
            self.key_pick.headers.insert(pick);
        }
        self.swiped();
        true
    }

    /// After a swipe: the row (or header) tapped last stays the one the menu acts on while it stays
    /// selected.
    fn swiped(&mut self) {
        let p = &mut self.key_pick;
        let kept = |set: &std::collections::BTreeSet<RowPick>, r: &RowPick| set.contains(r);
        let stays = p.row.as_ref().is_some_and(|r| if p.header { kept(&p.headers, r) } else { kept(&p.rows, r) });
        if !stays {
            (p.row, p.header) = (None, false);
        }
        self.changed();
    }
}

#[cfg(test)]
mod tests;
