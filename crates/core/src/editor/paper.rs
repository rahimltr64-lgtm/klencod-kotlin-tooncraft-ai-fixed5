//! The paper's row selected: a tap on the timeline's Background row (its header or its cells)
//! selects it as any row is selected, and the Properties panel then shows its Effects card and its
//! cards, two without titles: Color (the paper's colour well, the colour picker changing it, one
//! undo step a picking; keyed where its colour has keys or keyframe mode adds them) and Infinite
//! Background with Include in Symbols (a switch each, one undo step a change).
//!
//! The paper is the bottom of a clip's rows; while it is selected the selected row's place is one
//! past the last row, so what acts on a selected row (drawing, the drawing menu) finds none. Its
//! own effects are listed and edited as a row's (they draw nothing); keyframe mode shows its Color
//! row (its keys counting the clip's frames from 0) under its effects' rows. A second tap on its
//! header opens its row menu: Rename, Lock or Unlock, Paste Above (rows copied) and Show All
//! Properties (rows hidden under it); it can't be deleted or cleared.

use tooncraft_engine::colour::Rgba;
use tooncraft_engine::keyframes::{KeyValue, Keyframes};
use tooncraft_engine::project::{Id, PAPER_COLOUR};

use super::Editor;
use super::effects::{EffectCard, EffectControl, EffectRowKind, Well, colour, row};
use crate::RowAction;
use crate::editor::Step;

/// The paper's colour `c` as its keys keep it (`{"r", "g", "b"}`).
pub(super) fn colour_value(c: Rgba) -> KeyValue {
    let c = c.clamped();
    KeyValue::Other(serde_json::json!({"r": c.r, "g": c.g, "b": c.b}))
}

/// The value of the paper's `channel` at `local` (from the clip's first frame at 0) in `keys`, over
/// its plain colour `plain`.
pub(super) fn paper_value(keys: &Keyframes, channel: &str, local: i64, plain: Rgba) -> Option<KeyValue> {
    if channel != PAPER_COLOUR {
        return None;
    }
    let c = keys.channel(PAPER_COLOUR).and_then(|c| c.colour_at(local)).unwrap_or(plain);
    Some(colour_value(c))
}

/// Whether `control` is one of the paper's cards' rows.
pub(super) fn is_paper_control(control: EffectControl) -> bool {
    matches!(control, EffectControl::PaperColour | EffectControl::PaperInfinite | EffectControl::PaperInSymbols)
}

impl Editor {
    /// Whether the paper's row is the selected one.
    pub fn paper_selected(&self) -> bool {
        self.clip().is_some_and(|c| self.layer == c.layers.len())
    }

    /// Whether `index` (a place among the scene's rows) is the paper's: one past the last row.
    pub(crate) fn is_paper_row(&self, index: usize) -> bool {
        self.clip().is_some_and(|c| index == c.layers.len())
    }

    /// The id the timeline row at place `index` goes by: a row's, or the paper's (its clip's).
    pub(super) fn row_id_at(&self, index: usize) -> Option<Id> {
        let clip = self.clip()?;
        match clip.layers.get(index) {
            Some(r) => Some(r.id),
            None => (index == clip.layers.len()).then_some(clip.id),
        }
    }

    /// The paper's row menu (a second tap on its selected header), in its groups: Rename, Lock or
    /// Unlock, Paste Above while rows are copied; Show All Properties while property rows are
    /// hidden under it. Never Delete or Clear.
    pub(crate) fn paper_menu(&self) -> Vec<Vec<RowAction>> {
        let Some(clip) = self.clip() else { return Vec::new() };
        let mut first = vec![RowAction::Rename, if clip.paper.locked { RowAction::Unlock } else { RowAction::Lock }];
        if self.can_paste_rows() {
            first.push(RowAction::PasteAbove);
        }
        let mut groups = vec![first];
        if self.key_rows_hidden_under(clip.layers.len()) {
            groups.push(vec![RowAction::ShowAllProperties]);
        }
        groups
    }

    /// Renames the paper's row: one undo step (a blank name changes nothing).
    pub fn rename_paper(&mut self, name: &str) -> bool {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return false;
        }
        self.step(Step::Paper, |e| {
            e.clip_mut().is_some_and(|c| std::mem::replace(&mut c.paper.name, name.clone()) != name)
        })
    }

    /// Locks or unlocks the paper's row: one undo step.
    pub fn set_paper_locked(&mut self, locked: bool) -> bool {
        self.step(Step::Paper, |e| {
            e.clip_mut().is_some_and(|c| std::mem::replace(&mut c.paper.locked, locked) != locked)
        })
    }

    /// The paper's row selected (a tap on its header or its cells): the rows and drawings selected
    /// beside go, as when another row is selected. No undo step.
    pub fn select_paper(&mut self) {
        self.end_stroke();
        let Some(rows) = self.clip().map(|c| c.layers.len()) else { return };
        if self.layer == rows {
            return;
        }
        self.clear_secondary();
        self.key_pick.keys.clear();
        self.drop_lift();
        self.commit_points();
        self.let_points_go();
        self.layer = rows;
        self.drawing_layer = 0;
        self.changed();
        self.liquify_settle();
    }

    /// The Properties panel's cards while the paper's row is selected: an untitled one with its
    /// Color, and an untitled one with Infinite Background and Include in Symbols. None otherwise.
    pub fn paper_cards(&self) -> Vec<EffectCard> {
        if !self.paper_selected() {
            return Vec::new();
        }
        let Some(clip) = self.clip() else { return Vec::new() };
        use EffectControl as C;
        let toggle = |c: C, label: &str, on: bool| row(c, label, EffectRowKind::Toggle { on });
        vec![
            EffectCard {
                id: clip.id,
                title: String::new(),
                rows: vec![colour(C::PaperColour, "Color", clip.paper_colour_at(self.frame), false)],
            },
            EffectCard {
                id: clip.id,
                title: String::new(),
                rows: vec![
                    toggle(C::PaperInfinite, "Infinite Background", clip.background_infinite),
                    toggle(C::PaperInSymbols, "Include in Symbols", clip.background_in_symbols),
                ],
            },
        ]
    }

    /// A switch of the paper's cards: Infinite Background or Include in Symbols. One undo step.
    pub(super) fn set_paper_flag(&mut self, control: EffectControl, on: bool) -> bool {
        self.step(Step::Paper, |e| {
            let Some(clip) = e.clip_mut() else { return false };
            let flag = match control {
                EffectControl::PaperInfinite => &mut clip.background_infinite,
                EffectControl::PaperInSymbols => &mut clip.background_in_symbols,
                _ => return false,
            };
            let changed = *flag != on;
            *flag = on;
            changed
        })
    }

    /// Opens the paper's colour well: the colour picker shows and changes the paper's colour until
    /// it closes. False without a clip open.
    pub(crate) fn edit_paper_colour(&mut self) -> bool {
        let Some(c) = self.paper_colour() else { return false };
        let brush_hue = self.colour_target.map_or(self.hue, |(_, h)| h);
        self.colour_target = Some((Well::Paper, brush_hue));
        let (h, s, _) = c.to_hsv();
        if s > 0.0 {
            self.hue = h;
        }
        self.changed();
        true
    }

    /// The paper's colour as its well shows it: at the current frame (opaque).
    pub(super) fn paper_colour(&self) -> Option<Rgba> {
        self.clip().map(|c| c.paper_colour_at(self.frame))
    }

    /// The paper's colour set (opaque: the paper has no alpha): a key at the current frame where
    /// its colour has keys or keyframe mode adds them (with Settings' first key on the clip's first
    /// frame, the colour as it was, for its first), else its plain colour. A picker's changes in a
    /// row make one undo step.
    pub(super) fn set_paper_colour(&mut self, c: Rgba) -> bool {
        let Some(id) = self.clip().map(|c| c.id) else { return false };
        let c = c.clamped().with_alpha(1.0);
        if !c.r.is_finite() || !c.g.is_finite() || !c.b.is_finite() {
            return false;
        }
        let local = i64::from(self.frame) - 1;
        let adds = self.auto_keys && self.keyframe_mode;
        let first = self.first_frame_key;
        let easing = self.default_easing.clone();
        self.step_merging(Step::Paper, ("paper colour", id), |e| {
            let Some(clip) = e.clip_mut() else { return false };
            if adds || clip.paper.keyframes.channel(PAPER_COLOUR).is_some() {
                let before = clip.paper.keyframes.clone();
                let base = first.then(|| colour_value(clip.background));
                super::keys::key(&mut clip.paper.keyframes, PAPER_COLOUR, local, colour_value(c), &easing, base);
                return clip.paper.keyframes != before;
            }
            if clip.background == c {
                return false;
            }
            clip.background = c;
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Viewport;
    use tooncraft_engine::geom::Vec2;
    use tooncraft_engine::project::Project;

    fn editor() -> Editor {
        let mut e = Editor::new(Project::new("t", 64, 48, 24));
        e.set_viewport(Viewport { width: 800.0, height: 600.0, density: 1.0, insets: [0.0; 4] });
        e
    }

    #[test]
    fn the_papers_row_is_selected_and_shows_its_two_untitled_cards() {
        let mut e = editor();
        assert!(!e.paper_selected() && e.paper_cards().is_empty());
        let rows = e.clip().map_or(0, |c| c.layers.len());
        e.select_paper();
        assert!(e.paper_selected());
        assert_eq!(e.layer, rows);
        // no tabs, no blank header, the timeline marks the paper and no row
        assert!(e.property_tabs().is_empty());
        assert!(!e.properties_blank());
        let tl = e.timeline();
        assert!(tl.paper_selected && tl.rows.iter().all(|r| !r.selected));
        let cards = e.paper_cards();
        assert_eq!(cards.len(), 2);
        assert!(cards.iter().all(|c| c.title.is_empty()));
        let labels: Vec<Vec<&str>> = cards.iter().map(|c| c.rows.iter().map(|r| r.label.as_str()).collect()).collect();
        assert_eq!(labels, vec![vec!["Color"], vec!["Infinite Background", "Include in Symbols"]]);
        assert!(matches!(
            cards[0].rows[0].kind,
            EffectRowKind::Colour { r, g, b, a, alpha: false, .. } if (r, g, b, a) == (1.0, 1.0, 1.0, 1.0)
        ));
        assert!(cards[1].rows.iter().all(|r| matches!(r.kind, EffectRowKind::Toggle { on: false })));
        // another row selected: the paper isn't any more
        e.select_layer(0);
        assert!(!e.paper_selected() && e.paper_cards().is_empty());
        assert!(!e.timeline().paper_selected);
    }

    #[test]
    fn the_switches_and_the_colour_change_the_paper_each_one_undo_step() {
        let mut e = editor();
        e.select_paper();
        let id = e.clip().map_or(0, |c| c.id);
        assert!(e.set_effect_flag(false, id, EffectControl::PaperInfinite, true));
        assert!(e.clip().is_some_and(|c| c.background_infinite && !c.background_in_symbols));
        assert!(e.render_frame().paper_infinite);
        assert!(e.set_effect_flag(false, id, EffectControl::PaperInSymbols, true));
        assert!(e.clip().is_some_and(|c| c.background_in_symbols));
        // the same again changes nothing
        assert!(!e.set_effect_flag(false, id, EffectControl::PaperInSymbols, true));
        // the well: the picker edits the paper (opaque), one undo step for a run of picks
        assert!(e.edit_paper_colour());
        e.set_colour(Rgba::new(1.0, 0.0, 0.0, 0.5));
        e.set_colour(Rgba::new(0.0, 0.0, 1.0, 1.0));
        assert_eq!(e.clip().map(|c| c.background), Some(Rgba::new(0.0, 0.0, 1.0, 1.0)));
        assert_eq!(e.colour(), Rgba::new(0.0, 0.0, 1.0, 1.0));
        e.colour_picker_closed();
        assert!(e.undo());
        assert_eq!(e.clip().map(|c| c.background), Some(Rgba::WHITE));
        // the paper stays selected through undo
        assert!(e.paper_selected());
        assert!(e.undo() && e.undo());
        assert!(e.clip().is_some_and(|c| !c.background_infinite && !c.background_in_symbols));
        assert!(e.paper_selected());
        assert!(e.redo());
        assert!(e.clip().is_some_and(|c| c.background_infinite));
    }

    #[test]
    fn drawing_with_the_paper_selected_leaves_every_row_alone() {
        let mut e = editor();
        let before = e.clip().cloned();
        e.select_paper();
        let v = e.view().to_screen();
        let (a, b) = (v.apply(Vec2::new(10.0, 10.0)), v.apply(Vec2::new(40.0, 30.0)));
        e.stroke_begin(a, 1.0);
        e.stroke_to(b, 1.0);
        e.stroke_end();
        assert_eq!(e.clip().map(|c| c.layers.clone()), before.map(|c| c.layers));
        assert!(e.paper_selected());
    }

    #[test]
    fn deleting_the_bottom_row_selects_the_row_above_not_the_paper() {
        let mut e = editor();
        assert!(e.add_layer());
        let rows = e.clip().map_or(0, |c| c.layers.len());
        e.select_layer(rows - 1);
        assert!(e.delete_layer(rows - 1));
        assert!(!e.paper_selected());
        assert_eq!(e.layer, rows - 2);
    }

    #[test]
    fn a_tap_on_the_papers_cells_selects_it_and_goes_to_the_frame() {
        let mut e = editor();
        let (rows, paper_top, _) = e.grid_rows();
        assert!(!rows.is_empty());
        let fw = crate::chrome::FRAME_WIDTH;
        let at = Vec2::new(fw * 2.5, paper_top + crate::chrome::TIMELINE_ROW / 2.0);
        assert!(e.grid_tap(at, fw).is_none());
        assert!(e.paper_selected());
        assert_eq!(e.frame(), 3);
        // below the paper's row: nothing
        e.select_layer(0);
        let below = Vec2::new(fw * 0.5, paper_top + crate::chrome::TIMELINE_ROW * 1.5);
        assert!(e.grid_tap(below, fw).is_none());
        assert!(!e.paper_selected());
    }

    #[test]
    fn the_papers_effects_card_takes_every_kind_and_edits_its_effects_as_a_rows() {
        use tooncraft_engine::effects;
        let mut e = editor();
        e.select_paper();
        assert!(e.effects(true).is_empty());
        // the Add Effect page: every group and kind, each available (the modifiers too)
        let groups = e.effect_groups(true);
        assert_eq!(groups.len(), 4);
        let kinds: Vec<i64> = groups.iter().flat_map(|g| g.items.iter().map(|i| i.kind)).collect();
        assert_eq!(kinds.len(), 17);
        assert!(groups.iter().flat_map(|g| &g.items).all(|i| i.available));
        for k in [effects::NOISE, effects::ORIENT, effects::SPIN, effects::PARALLAX] {
            assert!(kinds.contains(&k), "{k}");
        }
        // a blur added: one undo step, selected; its card in place of the paper's in the panel
        assert!(e.add_effect(true, effects::GAUSSIAN_BLUR));
        let list = e.effects(true);
        assert_eq!((list.len(), list[0].selected), (1, true));
        assert!(e.effect_picked(true) && e.timeline().has_effects);
        let id = list[0].id;
        let card = e.effect_cards(true);
        assert_eq!(card[0].title, "Gaussian Blur");
        assert!(e.set_effect_number(true, id, EffectControl::Radius, 12.0));
        let fx = |e: &Editor| e.clip().map(|c| c.paper.effects.clone()).unwrap_or_default();
        assert!(
            matches!(fx(&e)[0].kind, tooncraft_engine::effects::EffectKind::GaussianBlur { radius, .. } if radius == 12.0)
        );
        // hidden, renamed, a second added and moved above it, deleted: each one step
        assert!(e.set_effect_visible(true, id, false));
        assert!(e.rename_effect(true, id, "Soft"));
        assert!(e.add_effect(true, effects::STROKE));
        assert!(e.move_effect(true, 1, 0));
        assert_eq!(fx(&e).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), vec!["Stroke", "Soft"]);
        assert!(e.delete_effect(true, id));
        assert_eq!(fx(&e).len(), 1);
        for _ in 0..7 {
            assert!(e.undo());
        }
        assert!(fx(&e).is_empty() && e.paper_selected());
        // a noise on the paper: nothing of the paper's to change, so no targets
        assert!(e.add_effect(true, effects::NOISE));
        let noise = e.effects(true)[0].id;
        let card = e.effect_cards(true);
        let target = card[0].rows.iter().find(|r| r.control == EffectControl::Target).unwrap();
        assert!(matches!(&target.kind, EffectRowKind::Choice { options, .. } if options.is_empty()));
        assert!(!e.choose_effect_option(true, noise, EffectControl::Target, 0));
        // one rig at most
        assert!(e.add_effect(true, effects::BONES));
        assert!(!e.add_effect(true, effects::BONES));
        let bones = e.effect_groups(true).into_iter().flat_map(|g| g.items).find(|i| i.kind == effects::BONES);
        assert!(bones.is_some_and(|b| !b.available));
        // every kind picked in turn (a rig's, a mesh's or a warp's tool coming with it) and the
        // frame drawn: nothing breaks, and the paper still shows as it is
        for kind in kinds {
            if kind != effects::BONES {
                assert!(e.add_effect(true, kind), "{kind}");
            }
            let _ = e.render_frame();
            let _ = e.effect_cards(true);
        }
        e.select_effect(None);
        assert!(!e.effect_picked(true));
        assert_eq!(e.paper_cards().len(), 2);
        // the drawing layer's list is none of the paper's
        assert!(e.effects(false).is_empty());
    }

    #[test]
    fn the_papers_effects_leave_the_canvas_and_exports_as_they_were() {
        use tooncraft_engine::effects::{self, EffectKind};
        use tooncraft_engine::export::frames::At;
        let mut e = editor();
        e.select_paper();
        // a blue paper
        assert!(e.edit_paper_colour());
        e.set_colour(Rgba::new(0.0, 0.0, 1.0, 1.0));
        e.colour_picker_closed();
        let draw = |e: &Editor| {
            crate::export::draw(
                &e.project,
                At { scene: 0, frame: 1 },
                64,
                48,
                Default::default(),
                tooncraft_engine::export::render::Antialiasing::NONE,
            )
        };
        let blue = draw(&e);
        assert_eq!(&blue[..4], &[0, 0, 255, 255]);
        let at = e.view().to_screen().apply(Vec2::new(5.0, 5.0));
        let sampled = e.sample(at);
        assert_eq!(sampled, Some(Rgba::new(0.0, 0.0, 1.0, 1.0)));
        // a chroma key keyed to its blue, a wide blur, a stroke and a shadow on it: no change, on
        // the canvas (its pipette) or in an export
        for kind in [effects::CHROMA_KEY, effects::GAUSSIAN_BLUR, effects::STROKE, effects::DROP_SHADOW] {
            assert!(e.add_effect(true, kind));
        }
        if let Some(clip) = e.clip_mut() {
            clip.paper.effects[0].kind =
                EffectKind::ChromaKey { colour: Rgba::new(0.0, 0.0, 1.0, 1.0), threshold: 0.5, feathering: 0.0 };
            clip.paper.effects[1].kind = EffectKind::GaussianBlur { radius: 40.0, clip_to_bounds: false };
        }
        assert!(draw(&e) == blue, "the paper's effects changed the export");
        assert_eq!(e.sample(at), sampled);
        let frame = e.render_frame();
        assert_eq!((frame.paper, frame.paper_infinite), (Some([0.0, 0.0, 1.0]), false));
    }

    #[test]
    fn the_papers_row_menu_offers_its_few_and_never_delete() {
        use crate::{RowAction as A, Session};
        let s = Session::with_canvas(64, 48, 24);
        let paper = s.timeline().paper_index;
        assert_eq!(paper as usize, s.timeline().rows.len());
        assert_eq!(s.timeline().paper_name, "Background");
        s.select_paper();
        assert_eq!(s.row_menu(paper), vec![vec![A::Rename, A::Lock]]);
        // locked: Unlock, and its marker; one undo step
        assert!(s.row_action(paper, A::Lock));
        assert!(s.timeline().paper_locked);
        assert_eq!(s.row_menu(paper), vec![vec![A::Rename, A::Unlock]]);
        assert!(s.row_action(paper, A::Unlock));
        assert!(!s.timeline().paper_locked);
        // renamed by the interface's field
        s.rename_layer(paper, "Sky".into());
        assert_eq!(s.timeline().paper_name, "Sky");
        s.rename_layer(paper, "  ".into());
        assert_eq!(s.timeline().paper_name, "Sky");
        // rows copied: Paste Above puts them right above the paper
        s.select_layer(0);
        assert!(s.row_action(0, A::Copy));
        s.select_paper();
        assert_eq!(s.row_menu(paper), vec![vec![A::Rename, A::Lock, A::PasteAbove]]);
        let rows = s.timeline().rows.len();
        assert!(s.row_action(paper, A::PasteAbove));
        assert_eq!(s.timeline().rows.len(), rows + 1);
        // never Delete or Clear, Duplicate or Copy
        for a in [A::Delete, A::Clear, A::Duplicate, A::Copy, A::Rasterize, A::CreateSymbol] {
            assert!(!s.row_menu(s.timeline().paper_index).iter().flatten().any(|x| *x == a));
        }
    }

    #[test]
    fn keyframe_mode_shows_the_papers_color_row_under_its_effects_and_its_well_keys() {
        use tooncraft_engine::effects;
        use tooncraft_engine::keyframes::RGB;
        let mut e = editor();
        e.set_keyframe_mode(true);
        e.select_paper();
        let seen = |e: &Editor| e.key_rows().into_iter().map(|r| (r.label, r.header, r.line)).collect::<Vec<_>>();
        assert_eq!(seen(&e), vec![("Color".to_owned(), None, 0)]);
        // with a drop shadow: its rows first, then the paper's under its kind
        assert!(e.add_effect(true, effects::DROP_SHADOW));
        let rows = seen(&e);
        assert_eq!(rows[0], ("Blur Radius".to_owned(), Some("Drop Shadow".to_owned()), 1));
        assert_eq!(rows.last(), Some(&("Color".to_owned(), Some("Background Layer".to_owned()), 6)));
        assert!(e.undo());
        // the well in keyframe mode on frame 5: a key there and one on the first frame (the colour
        // as it was), one undo step
        e.go_to_frame(5);
        assert!(e.edit_paper_colour());
        e.set_colour(Rgba::new(1.0, 0.0, 0.0, 1.0));
        e.colour_picker_closed();
        let keys = |e: &Editor| e.key_rows().first().map(|r| r.keys.clone()).unwrap_or_default();
        assert_eq!(keys(&e), vec![1, 5]);
        let clip = e.clip().unwrap();
        assert_eq!(clip.paper.keyframes.channel("co").map(|c| c.kind), Some(RGB));
        assert_eq!((clip.background, clip.paper_colour_at(5)), (Rgba::WHITE, Rgba::new(1.0, 0.0, 0.0, 1.0)));
        // (mixed in OKLab, so white comes back within a hair)
        let white = clip.paper_colour_at(1);
        assert!(white.r > 0.9999 && white.g > 0.9999 && white.b > 0.9999, "{white:?}");
        // the well and the card show the colour at the frame; the paper's cell in the timeline its
        // own colour (white: the keys alone are red)
        assert_eq!(e.paper_colour(), Some(Rgba::new(1.0, 0.0, 0.0, 1.0)));
        assert_eq!(e.timeline().paper_colour, 0xFFFFFF);
        e.go_to_frame(1);
        assert!(
            matches!(e.paper_cards()[0].rows[0].kind, EffectRowKind::Colour { r, g, .. } if r > 0.9999 && g > 0.9999)
        );
        // out of keyframe mode the kept keys still key; Add Keyframe keys the tweened colour
        e.set_keyframe_mode(false);
        e.go_to_frame(9);
        assert!(e.edit_paper_colour());
        e.set_colour(Rgba::new(0.0, 1.0, 0.0, 1.0));
        e.colour_picker_closed();
        e.set_keyframe_mode(true);
        assert_eq!(keys(&e), vec![1, 5, 9]);
        e.go_to_frame(3);
        e.pick_key_row(Some(0));
        assert!(e.add_keyframe());
        assert_eq!(keys(&e), vec![1, 3, 5, 9]);
        let c = e.clip().unwrap().paper_colour_at(3);
        assert!(c.r > 0.2 && c.g > 0.2 && c.b < 0.9, "{c:?}");
        // the key on frame 3 picked in the grid under the paper's row, and deleted
        let (_, paper_top, lines) = e.grid_rows();
        assert_eq!(lines, 1);
        let fw = crate::chrome::FRAME_WIDTH;
        let under = Vec2::new(fw * 2.5, paper_top + crate::chrome::TIMELINE_ROW + 10.0);
        assert!(matches!(e.grid_spot(under, fw), super::super::grid::Spot::Key { key: 0, frame: 3 }));
        e.pick_key(0, 3);
        assert!(e.delete_keyframe());
        assert_eq!(keys(&e), vec![1, 5, 9]);
        // without keys and out of keyframe mode: the plain colour
        let mut e = editor();
        e.select_paper();
        assert!(e.edit_paper_colour());
        e.set_colour(Rgba::new(0.0, 0.0, 1.0, 1.0));
        e.colour_picker_closed();
        assert!(
            e.clip().is_some_and(|c| c.paper.keyframes.is_empty() && c.background == Rgba::new(0.0, 0.0, 1.0, 1.0))
        );
        // its cell then drawn blue, the paper selected
        let tl = e.timeline();
        assert_eq!((tl.paper_colour, tl.paper_selected), (0x0000FF, true));
    }

    #[test]
    fn rows_hidden_under_the_paper_come_back_from_its_menu() {
        use crate::{RowAction as A, Session};
        use tooncraft_engine::effects;
        let s = Session::with_canvas(64, 48, 24);
        s.set_keyframe_mode(true);
        s.select_paper();
        let paper = s.timeline().paper_index;
        assert!(s.edit(|e| e.add_effect(true, effects::GAUSSIAN_BLUR)));
        let shown = s.key_rows().len();
        assert_eq!(shown, 2);
        // the blur's radius hidden: the menu offers Show All Properties, which brings it back
        assert!(s.hide_key_row(0));
        assert_eq!(s.key_rows().len(), 1);
        assert_eq!(s.row_menu(paper).last(), Some(&vec![A::ShowAllProperties]));
        assert!(s.row_action(paper, A::ShowAllProperties));
        assert_eq!(s.key_rows().len(), shown);
        assert!(!s.row_menu(paper).iter().flatten().any(|a| *a == A::ShowAllProperties));
    }
}
