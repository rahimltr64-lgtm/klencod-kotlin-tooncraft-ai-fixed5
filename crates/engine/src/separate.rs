//! Separate Layers: a drawing's layers taken apart into rows of their own, right above its row,
//! each holding one drawing over the same frames with that layer in it (a group of layers made a
//! group of rows holding its layers' rows).
//!
//! What a layer looks like moves onto its row: its name, whether it shows and is locked, its mask
//! switches, the fill reference, its blend mode and its effects; the layer inside is left plain
//! (shown, unlocked, unmasked, Normal). A group of layers gives its group of rows its opacity,
//! mode, transform, keys, frames and folding, and goes. The layers' own keys, opacity, transform,
//! transparency lock and content stay with them. Keys are carried as they are: a group's frames,
//! counted in its drawing, are read in the scene by its group of rows.

use crate::blending;
use crate::effects::EffectKind;
use crate::project::{AnimationLayer, Clip, Drawing, DrawingLayer, Project};
use crate::projfile::Kind;

impl Drawing {
    /// Whether Separate Layers can take it apart: two layers or more at its top level, or one group
    /// holding something.
    pub fn has_layers_to_separate(&self) -> bool {
        let top = self.layers.iter().filter(|l| l.depth == 0).count();
        top >= 2 || (top == 1 && self.layers.first().is_some_and(DrawingLayer::is_group) && self.layers.len() > 1)
    }
}

impl Project {
    /// Separate Layers on drawing `index` of row `row` of `clip`: its layers become rows right
    /// above the row (in their order, the top one highest, in the row's group), the drawing goes
    /// (the row's other drawings staying where they are) and the row keeps its place under them.
    /// New rows at the top level follow what the row follows in the transform hierarchy; bones of a
    /// moved rig bound to a separated layer are bound to its row. The row's place afterwards; none
    /// when there is no such drawing, it can't be taken apart or its row is a sound row.
    pub fn separate_drawing(&mut self, clip: &mut Clip, row: usize, index: usize) -> Option<usize> {
        let r = clip.layers.get(row).filter(|r| r.holds_drawings() && !r.sound)?;
        if !r.drawings.get(index)?.has_layers_to_separate() {
            return None;
        }
        let (base, follows) = (r.depth, if r.depth == 0 { clip.hierarchy.parent_of(r.id) } else { None });
        let d = clip.layers.get_mut(row)?.delete_drawing(index, false)?;
        let (start, length) = (d.start, d.length);
        let mut rows: Vec<AnimationLayer> = Vec::with_capacity(d.layers.len());
        // each separated layer's file name, and its row's
        let mut renamed: Vec<(String, String)> = Vec::with_capacity(d.layers.len());
        for layer in d.layers {
            let old = self.file.uuid(Kind::Object, layer.id);
            let made = if layer.is_group() {
                self.group_row_from(layer, base)
            } else {
                self.row_from(layer, base, start, length)
            };
            renamed.push((old, self.file.uuid(Kind::Object, made.id)));
            rows.push(made);
        }
        for e in rows.iter_mut().flat_map(|r| r.effects.iter_mut()) {
            let EffectKind::Bones(rig) = &mut e.kind else { continue };
            for u in rig.bones.iter_mut().flat_map(|b| b.bound_layers.iter_mut()) {
                if let Some((_, new)) = renamed.iter().find(|(old, _)| old == u) {
                    u.clone_from(new);
                }
            }
        }
        if let Some(parent) = follows {
            for r in rows.iter().filter(|r| r.depth == 0) {
                clip.hierarchy.add(r.id, Some(parent), usize::MAX);
            }
        }
        let n = rows.len();
        let at = row.min(clip.layers.len());
        clip.layers.splice(at..at, rows);
        Some(at + n)
    }

    /// A row holding one drawing from `start` for `length` frames with `layer` in it: the layer's
    /// look on the row, the layer left plain.
    fn row_from(&mut self, mut layer: DrawingLayer, base: usize, start: u32, length: u32) -> AnimationLayer {
        let mut row = self.new_animation_layer(&layer.name);
        take_look(&mut row, &mut layer, base);
        // a piece of sound has no mode of its own
        if !layer.is_audio() {
            row.blend = std::mem::replace(&mut layer.blend, blending::NORMAL);
        }
        row.effects = std::mem::take(&mut layer.effects);
        layer.depth = 0;
        layer.groups.clear();
        row.drawings = vec![Drawing { id: self.new_id(), start, length, layers: vec![layer] }];
        row
    }

    /// A group of rows standing for group of layers `layer`: its look, and its opacity, mode,
    /// transform, keys, frames, folding and effects.
    fn group_row_from(&mut self, mut layer: DrawingLayer, base: usize) -> AnimationLayer {
        let mut g = self.new_row_group(&layer.name);
        take_look(&mut g, &mut layer, base);
        g.opacity = layer.opacity;
        g.blend = layer.blend;
        g.transform = layer.transform;
        g.keyframes = std::mem::take(&mut layer.keyframes);
        g.group = layer.group;
        g.effects = std::mem::take(&mut layer.effects);
        g
    }
}

/// Moves `layer`'s name, switches, masking and fill reference onto `row`, at `base` plus the
/// layer's depth; the layer is left shown, unlocked, unmasked and not the fill reference.
fn take_look(row: &mut AnimationLayer, layer: &mut DrawingLayer, base: usize) {
    row.name.clone_from(&layer.name);
    row.visible = std::mem::replace(&mut layer.visible, true);
    row.locked = std::mem::replace(&mut layer.locked, false);
    row.masking = std::mem::take(&mut layer.masking);
    row.fill_reference = std::mem::replace(&mut layer.fill_reference, false);
    row.depth = base + layer.depth;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blending::Blend;
    use crate::bones::{Bone, Bones};
    use crate::brush::BlendMode;
    use crate::easing::Easing;
    use crate::effects::Effect;
    use crate::geom::Vec2;
    use crate::groups::Group;
    use crate::keyframes::{FLOAT, KeyValue, Keyframes, OPACITY};
    use crate::mask::Masking;

    fn key(k: &mut Keyframes, frame: i64, v: f32) {
        k.channel_mut(OPACITY, FLOAT).unwrap().set(frame, KeyValue::Float(v), &Easing::default());
    }

    /// A project whose scene has row "Top" (one drawing at 1) over row "Art" holding a drawing at
    /// frames 3–6 of: "Ink", group "G" (holding "A" and "B") and "Paper", with drawings at 1 and 8
    /// beside it.
    fn project() -> (Project, Clip) {
        let mut p = Project::new("t", 8, 8, 24);
        let top = p.new_animation_layer("Top");
        let mut art = p.new_animation_layer("Art");
        let before = p.new_drawing(1, 2);
        let after = p.new_drawing(8, 1);
        let mut d = p.new_drawing(3, 4);
        let ink = p.new_drawing_layer("Ink");
        let mut g = p.new_layer_group("G");
        g.opacity = 0.5;
        g.blend = Blend::Mode(BlendMode::Multiply);
        g.group = Some(Group { collapsed: true, ..Group::default() });
        g.transform.position = Vec2::new(3.0, 4.0);
        key(&mut g.keyframes, 2, 0.25);
        let mut a = p.new_drawing_layer("A");
        a.depth = 1;
        let mut b = p.new_vector_layer("B");
        b.depth = 1;
        let paper = p.new_drawing_layer("Paper");
        d.layers = vec![ink, g, a, b, paper];
        art.drawings = vec![before, d, after];
        let mut clip = p.scenes.remove(0);
        clip.layers = vec![top, art];
        (p, clip)
    }

    fn names(c: &Clip) -> Vec<(String, usize)> {
        c.layers.iter().map(|r| (r.name.clone(), r.depth)).collect()
    }

    #[test]
    fn only_a_drawing_of_two_layers_or_a_group_holding_one_can_be_taken_apart() {
        let mut p = Project::new("t", 4, 4, 24);
        let mut d = p.new_drawing(1, 1);
        assert!(!d.has_layers_to_separate(), "one plain layer");
        d.layers = vec![p.new_layer_group("G")];
        assert!(!d.has_layers_to_separate(), "an empty group");
        let mut inner = p.new_drawing_layer("A");
        inner.depth = 1;
        d.layers.push(inner);
        assert!(d.has_layers_to_separate(), "a group holding a layer");
        d.layers = vec![p.new_drawing_layer("A"), p.new_drawing_layer("B")];
        assert!(d.has_layers_to_separate(), "two layers");
        d.layers.clear();
        assert!(!d.has_layers_to_separate(), "nothing");
    }

    #[test]
    fn each_layer_becomes_a_row_above_its_row_over_the_same_frames() {
        let (mut p, mut clip) = project();
        let ids: Vec<u64> = clip.layers[1].drawings[1].layers.iter().map(|l| l.id).collect();
        let at = p.separate_drawing(&mut clip, 1, 1).unwrap();
        assert_eq!(at, 6);
        let want = [("Top", 0), ("Ink", 0), ("G", 0), ("A", 1), ("B", 1), ("Paper", 0), ("Art", 0)];
        assert_eq!(names(&clip), want.map(|(n, d)| (n.to_owned(), d)).to_vec());
        // the drawing gone from its row, the others where they were
        let spans: Vec<(u32, u32)> = clip.layers[6].drawings.iter().map(|d| (d.start, d.length)).collect();
        assert_eq!(spans, vec![(1, 2), (8, 1)]);
        // each layer (keeping its id) alone on a drawing over frames 3-6 of its row
        for (k, &(row, layer)) in [(1, 0), (3, 2), (4, 3), (5, 4)].iter().enumerate() {
            let r = &clip.layers[row];
            assert_eq!(r.drawings.len(), 1, "row {k}");
            let d = &r.drawings[0];
            assert_eq!((d.start, d.length), (3, 4));
            assert_eq!(d.layers.iter().map(|l| (l.id, l.depth)).collect::<Vec<_>>(), vec![(ids[layer], 0)]);
        }
        assert!(clip.layers[4].drawings[0].layers[0].is_vector(), "B stays a vector layer");
        // the group of layers is a group of rows now: its opacity, mode, place, keys and folding
        let g = &clip.layers[2];
        assert!(g.is_group() && g.drawings.is_empty());
        assert_eq!(g.group, Some(Group { collapsed: true, ..Group::default() }));
        assert_eq!((g.opacity, g.blend), (0.5, Blend::Mode(BlendMode::Multiply)));
        assert_eq!(g.transform.position, Vec2::new(3.0, 4.0));
        assert_eq!(g.keyframes.float_at(OPACITY, 2), Some(0.25), "its keys carried as they were");
        assert!(!clip.layers.iter().flat_map(|r| &r.drawings).flat_map(|d| &d.layers).any(|l| l.id == ids[1]));
    }

    #[test]
    fn a_layers_look_moves_onto_its_row_and_the_layer_is_left_plain() {
        let (mut p, mut clip) = project();
        let mut bones = Bones::default();
        let mut bone = Bone::new("B1", -1, Vec2::ZERO);
        let ink_uuid = p.file.uuid(Kind::Object, clip.layers[1].drawings[1].layers[0].id);
        let other = "00000000-0000-0000-0000-000000000001".to_owned();
        bone.bound_layers = vec![ink_uuid, other.clone()];
        bones.bones.push(bone);
        let mut rig = Effect::new(p.new_id(), crate::effects::BONES);
        rig.kind = EffectKind::Bones(bones);
        let blur = Effect::new(p.new_id(), crate::effects::GAUSSIAN_BLUR);
        let blur_id = blur.id;
        {
            let ink = &mut clip.layers[1].drawings[1].layers[0];
            ink.visible = false;
            ink.locked = true;
            ink.fill_reference = true;
            ink.opacity = 0.75;
            ink.alpha_lock = true;
            ink.masking = Masking { clipped: true, hidden: true, inverted: true };
            ink.blend = Blend::Mode(BlendMode::Multiply);
            key(&mut ink.keyframes, 1, 0.5);
            ink.effects = vec![blur];
        }
        clip.layers[1].drawings[1].layers[1].effects = vec![rig];
        p.separate_drawing(&mut clip, 1, 1).unwrap();
        let row = &clip.layers[1];
        assert_eq!((row.name.as_str(), row.visible, row.locked, row.fill_reference), ("Ink", false, true, true));
        assert_eq!(row.masking, Masking { clipped: true, hidden: true, inverted: true });
        assert_eq!(row.blend, Blend::Mode(BlendMode::Multiply));
        assert_eq!((row.opacity, row.alpha_lock), (1.0, false));
        assert!(row.keyframes.is_empty(), "the row has no keys");
        assert_eq!(row.effects.iter().map(|e| e.id).collect::<Vec<_>>(), vec![blur_id], "its effects moved");
        let ink = &row.drawings[0].layers[0];
        assert_eq!((ink.visible, ink.locked, ink.fill_reference), (true, false, false));
        assert_eq!(ink.masking, Masking::default());
        assert_eq!(ink.blend, blending::NORMAL);
        assert!(ink.effects.is_empty());
        assert_eq!((ink.opacity, ink.alpha_lock), (0.75, true), "its own opacity and lock stay");
        assert_eq!(ink.keyframes.float_at(OPACITY, 1), Some(0.5), "its own keys stay");
        // the group's rig moved onto the group of rows, its bone bound to Ink's row now
        let EffectKind::Bones(rig) = &clip.layers[2].effects[0].kind else { panic!("the rig moved") };
        let ink_row = p.file.uuid(Kind::Object, clip.layers[1].id);
        assert_eq!(rig.bones[0].bound_layers, vec![ink_row, other]);
    }

    #[test]
    fn inside_a_group_of_rows_the_rows_stay_in_it_and_at_the_top_they_follow_the_rows_parent() {
        let (mut p, mut clip) = project();
        let mut parent = p.new_animation_layer("Parent");
        parent.drawings.clear();
        let pid = parent.id;
        clip.layers.insert(0, parent);
        let art = clip.layers[2].id;
        clip.hierarchy.add(pid, None, 0);
        clip.hierarchy.add(art, Some(pid), 0);
        p.separate_drawing(&mut clip, 2, 1).unwrap();
        // the top-level new rows follow Parent after Art; the group's rows go with their group
        let ink = clip.layers[2].id;
        let g = clip.layers[3].id;
        let paper = clip.layers[6].id;
        assert_eq!(clip.hierarchy.children_of(pid), &[art, ink, g, paper]);
        assert!(!clip.hierarchy.contains(clip.layers[4].id));

        let (mut p, mut clip) = project();
        let mut group = p.new_row_group("Rows");
        group.depth = 0;
        clip.layers[1].depth = 1;
        clip.layers.insert(1, group);
        let at = p.separate_drawing(&mut clip, 2, 1).unwrap();
        assert_eq!(at, 7);
        let want = [("Top", 0), ("Rows", 0), ("Ink", 1), ("G", 1), ("A", 2), ("B", 2), ("Paper", 1), ("Art", 1)];
        assert_eq!(names(&clip), want.map(|(n, d)| (n.to_owned(), d)).to_vec());
        assert!(clip.hierarchy.is_empty());
    }

    #[test]
    fn nothing_is_done_to_a_drawing_that_cant_be_taken_apart() {
        let (mut p, mut clip) = project();
        let before = clip.clone();
        assert_eq!(p.separate_drawing(&mut clip, 1, 0), None, "one layer");
        assert_eq!(p.separate_drawing(&mut clip, 1, 5), None, "no such drawing");
        assert_eq!(p.separate_drawing(&mut clip, 9, 0), None, "no such row");
        clip.layers[1].sound = true;
        assert_eq!(p.separate_drawing(&mut clip, 1, 1), None, "a sound row");
        clip.layers[1].sound = false;
        assert_eq!(clip, before);
    }
}
