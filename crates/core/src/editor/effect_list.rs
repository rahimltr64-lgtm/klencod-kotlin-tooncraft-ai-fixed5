//! The Effects card's list as a list of rows: several effects selected at once and moved.
//!
//! Beside the selected effect, more of the layer's effects can be selected: a row swiped to the
//! right joins them (or, already among them, leaves them). With none selected the swiped one
//! becomes the selected one; the selected one swiped alone is deselected, and with others beside it
//! hands the selection to the topmost of them (the rest dropped). A tap selects one alone, as
//! before. The menu on the selected effect then copies and deletes all of them, and Deselect drops
//! them all. A row swiped to the left uncovers Delete, for it alone. Selecting another effect,
//! adding one and deleting one drop the effects selected beside it. A selected effect held and
//! dragged takes the others along, landing together in their order.

use tooncraft_engine::effects::Effect;
use tooncraft_engine::project::Id;

use super::multi::DropOn;
use super::reorder::LayerList;
use super::{Editor, Step};

/// The list of the effects of the tab shown (`row`: the row's).
fn list_of(row: bool) -> LayerList {
    if row { LayerList::RowEffects } else { LayerList::Effects }
}

impl Editor {
    /// Effect `id` of the tab shown (`row`: the row's) swiped to the right.
    pub(super) fn swipe_effect(&mut self, row: bool, id: Id) {
        let shown: Vec<Id> = self.nest_of(list_of(row)).iter().map(|e| e.id).collect();
        if !shown.contains(&id) {
            return;
        }
        // only this layer's effects stay selected beside the selected one
        self.secondary_effects.retain(|s| shown.contains(s));
        match self.effect_pick.filter(|p| shown.contains(p)) {
            // nothing selected: it is the selected one now
            None => self.select_effect(Some(id)),
            Some(p) if p != id => {
                match self.secondary_effects.iter().position(|s| *s == id) {
                    Some(k) => {
                        self.secondary_effects.remove(k);
                    }
                    None => self.secondary_effects.push(id),
                }
                self.changed();
            }
            // the selected one: alone, deselected; with others, the topmost of them selected
            Some(_) => {
                let next = shown.iter().find(|s| self.secondary_effects.contains(s)).copied();
                self.select_effect(next);
            }
        }
    }

    /// The selected effect and those selected beside it, of the tab shown (`row`: the row's), in
    /// the list's order.
    pub(super) fn chosen_effects(&self, row: bool) -> Vec<Id> {
        let Some(pick) = self.effect_pick else { return Vec::new() };
        self.effect_list(row).map_or_else(Vec::new, |l| {
            l.iter().filter(|e| e.id == pick || self.secondary_effects.contains(&e.id)).map(|e| e.id).collect()
        })
    }

    /// Whether effect `id` is selected beside the selected one.
    pub(super) fn effect_beside(&self, id: Id) -> bool {
        self.effect_pick.is_some() && self.secondary_effects.contains(&id)
    }

    /// The effects of the tab shown (`row`: the row's) with ids `ids` moved to `to` together, in
    /// their order in the list: one undo step.
    pub(super) fn move_effects(&mut self, row: bool, ids: &[Id], to: DropOn) -> bool {
        let Some(list) = self.effect_list(row) else { return false };
        let before: Vec<Id> = list.iter().map(|e| e.id).collect();
        let others: Vec<Id> = before.iter().copied().filter(|id| !ids.contains(id)).collect();
        let at = match to {
            DropOn::Above(on) => others.iter().position(|e| *e == on),
            DropOn::Below(on) => others.iter().position(|e| *e == on).map(|k| k + 1),
            DropOn::End => Some(others.len()),
            DropOn::Into(_) => None,
        };
        let Some(at) = at else { return false };
        self.step(Step::EffectOrder, |e| {
            let Some(list) = e.effect_list_mut(row) else { return false };
            let (moving, mut rest): (Vec<Effect>, Vec<Effect>) =
                std::mem::take(list).into_iter().partition(|x| ids.contains(&x.id));
            let at = at.min(rest.len());
            rest.splice(at..at, moving);
            *list = rest;
            list.iter().map(|x| x.id).ne(before.iter().copied())
        })
    }

    /// Deletes the selected effect and those selected beside it: one undo step.
    pub(super) fn delete_chosen_effects(&mut self, row: bool) -> bool {
        let gone = self.chosen_effects(row);
        if gone.is_empty() {
            return false;
        }
        let done = self.step(Step::EffectDeleted, |e| {
            let Some(list) = e.effect_list_mut(row) else { return false };
            list.retain(|x| !gone.contains(&x.id));
            true
        });
        if done {
            self.set_effect_pick(None);
        }
        done
    }
}

#[cfg(test)]
mod tests;
