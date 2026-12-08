//! The drawing menu's Separate Layers: each selected drawing's layers made rows of their own (see
//! `tooncraft_engine::separate`).

use crate::editor::Step;
use tooncraft_engine::project::{Drawing, Id};

use super::groups::{LockedGroup, Refused};
use super::reorder::LayerList;
use super::{Editor, open_clip};

impl Editor {
    /// Whether the drawing menu offers Separate Layers on drawing `id` of row `row`: not on a sound
    /// row, and the drawing holds two layers or more at its top level, or one group holding
    /// something.
    pub(super) fn can_separate_layers(&self, row: usize, id: Id) -> bool {
        let Some(r) = self.clip().and_then(|c| c.layers.get(row)) else { return false };
        !r.sound && r.drawing_index(id).and_then(|i| r.drawings.get(i)).is_some_and(Drawing::has_layers_to_separate)
    }

    /// The selected drawings Separate Layers takes (those that can be taken apart, the earliest
    /// first), and the first of their rows that is locked.
    fn separable_drawings(&self) -> (Vec<Id>, Option<Id>) {
        let Some(clip) = self.clip() else { return (Vec::new(), None) };
        let mut found: Vec<(u32, Id, bool, Id)> = Vec::new();
        for id in self.chosen_drawings() {
            let Some(r) = clip.layers.iter().find(|r| r.drawing_index(id).is_some()) else { continue };
            let Some(d) = r.drawing_index(id).and_then(|i| r.drawings.get(i)) else { continue };
            if !r.sound && d.has_layers_to_separate() && !found.iter().any(|f| f.1 == id) {
                found.push((d.start, id, r.locked, r.id));
            }
        }
        found.sort_by_key(|f| f.0);
        let locked = found.iter().find(|f| f.2).map(|f| f.3);
        (found.into_iter().filter(|f| !f.2).map(|f| f.1).collect(), locked)
    }

    /// Separate Layers: each selected drawing that can be taken apart, the earliest first, has its
    /// layers made rows of their own right above its row, over its frames, and goes from its row
    /// (the row's other drawings staying where they are); the last one's row is then selected
    /// alone. A drawing on a locked row is left, the first such row asking to be unlocked. One undo
    /// step.
    pub(super) fn separate_layers(&mut self) -> bool {
        let (ids, locked) = self.separable_drawings();
        if let Some(id) = locked {
            self.locked_prompt = Some(LockedGroup { list: LayerList::Rows, id, why: Refused::Locked });
            self.changed();
        }
        if ids.is_empty() {
            return false;
        }
        self.step(Step::LayersSeparated, |e| {
            let (scene, open) = (e.scene, e.open_symbol());
            let Some(mut clip) = e.clip().cloned() else { return false };
            let mut at = None;
            for id in &ids {
                let Some(row) = clip.layers.iter().position(|r| r.drawing_index(*id).is_some()) else { continue };
                let Some(index) = clip.layers.get(row).and_then(|r| r.drawing_index(*id)) else { continue };
                at = e.project.separate_drawing(&mut clip, row, index).or(at);
            }
            let Some(at) = at else { return false };
            let Some(slot) = open_clip(&mut e.project, scene, open) else { return false };
            *slot = clip;
            e.layer = at;
            e.drawing_layer = 0;
            e.clear_secondary_in_step()
        })
    }
}

#[cfg(test)]
mod tests {
    use tooncraft_engine::project::Project;

    use super::*;
    use crate::DrawingAction as A;

    /// An editor over row "Top" (a drawing at 1–8) and row "Art" with drawings at 1–2 (layers "A1",
    /// "A2"), 3–4 (one layer) and 5–6 (layers "C1", "C2", "C3"), "Art" selected at frame 1.
    fn editor() -> Editor {
        let mut p = Project::new("s", 8, 8, 24);
        let mut top = p.new_animation_layer("Top");
        top.drawings = vec![p.new_drawing(1, 8)];
        let mut art = p.new_animation_layer("Art");
        let mut drawings = Vec::new();
        for (start, names) in [(1, &["A1", "A2"][..]), (3, &["B1"][..]), (5, &["C1", "C2", "C3"][..])] {
            let mut d = p.new_drawing(start, 2);
            d.layers = names.iter().map(|n| p.new_drawing_layer(n)).collect();
            drawings.push(d);
        }
        art.drawings = drawings;
        p.scenes[0].layers = vec![top, art];
        let mut e = Editor::new(p);
        e.select_layer(1);
        e
    }

    fn rows(e: &Editor) -> Vec<String> {
        e.clip().unwrap().layers.iter().map(|r| r.name.clone()).collect()
    }

    fn drawing_id(e: &Editor, row: usize, k: usize) -> Id {
        e.clip().unwrap().layers[row].drawings[k].id
    }

    #[test]
    fn the_menu_offers_it_on_a_drawing_of_several_layers_after_create_symbol() {
        let mut e = editor();
        assert_eq!(e.drawing_menu()[1], vec![A::CreateSymbol, A::SeparateLayers]);
        e.go_to_frame(3);
        assert!(!e.drawing_menu().iter().flatten().any(|a| *a == A::SeparateLayers), "one layer");
        assert_eq!(crate::drawing_action_label(A::SeparateLayers), "Separate Layers");
    }

    #[test]
    fn separate_layers_makes_rows_above_the_row_and_one_undo_takes_it_back() {
        let mut e = editor();
        let before = e.project.clone();
        assert!(e.drawing_action(A::SeparateLayers));
        assert_eq!(rows(&e), ["Top", "A1", "A2", "Art"]);
        assert_eq!(e.layer, 3, "the drawing's row selected");
        let spans: Vec<(u32, u32)> = e.clip().unwrap().layers[3].drawings.iter().map(|d| (d.start, d.length)).collect();
        assert_eq!(spans, vec![(3, 2), (5, 2)], "the other drawings stay where they are");
        let new: Vec<(u32, u32)> =
            e.clip().unwrap().layers[1..3].iter().map(|r| (r.drawings[0].start, r.drawings[0].length)).collect();
        assert_eq!(new, vec![(1, 2), (1, 2)]);
        assert!(e.undo());
        assert_eq!(e.project, before);
        assert!(e.redo());
        assert_eq!(rows(&e), ["Top", "A1", "A2", "Art"]);
    }

    #[test]
    fn every_selected_drawing_is_separated_earliest_first_in_one_step() {
        let mut e = editor();
        let (b, c) = (drawing_id(&e, 1, 1), drawing_id(&e, 1, 2));
        e.secondary_drawings = vec![c, b];
        let steps = e.history.len();
        assert!(e.drawing_action(A::SeparateLayers));
        // the later drawing's rows land right above the row, under the earlier one's; B (one layer)
        // is left on its row
        assert_eq!(rows(&e), ["Top", "A1", "A2", "C1", "C2", "C3", "Art"]);
        assert_eq!(e.clip().unwrap().layers[6].drawings.iter().map(|d| d.id).collect::<Vec<_>>(), vec![b]);
        assert_eq!(e.history.len(), steps + 1);
        assert!(e.secondary_drawings.is_empty());
        assert_eq!(e.layer, 6);
    }

    #[test]
    fn a_locked_row_asks_to_be_unlocked_and_is_left_alone() {
        let mut e = editor();
        e.clip_mut().unwrap().layers[1].locked = true;
        let before = e.project.clone();
        assert!(!e.drawing_action(A::SeparateLayers));
        assert_eq!(e.project, before);
        let (name, kind, why) = e.locked_prompt().unwrap();
        assert_eq!((name.as_str(), why), ("Art", Refused::Locked));
        assert_eq!(kind, "Animation Layer");
        // a hidden row is no reason to refuse
        let mut e = editor();
        e.clip_mut().unwrap().layers[1].visible = false;
        assert!(e.drawing_action(A::SeparateLayers));
        assert!(e.locked_prompt().is_none());
    }
}
