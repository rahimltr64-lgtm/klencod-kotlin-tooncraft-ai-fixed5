//! The row menu's Merge Down: a row of drawings and the one right under it (in the same group)
//! made one new row in their place, named after the upper one, 100 %, Pass Through.
//!
//! Their drawings are cut wherever the drawings covering a frame change. A stretch only one row
//! covers takes a copy of its drawing (frame by frame pictures when the drawing was cut at its
//! start and has keys after its first frame). A stretch both cover holds, by Settings' Drawing
//! Layer Merge Behaviour: both drawings' layers (the upper's over the lower's) — Separate, or
//! Separate if Animated when either is animated —, one vector layer of both's shapes (Separate if
//! Animated, nothing animated, only vector layers), or one picture of both rows as they show at
//! the stretch's first frame (Always Rasterize, or when the upper row is masked, below full
//! opacity or with a mode, either row follows another in the transform hierarchy, or an animated
//! drawing was cut at its start: then a picture a frame).

use crate::editor::Step;
use tooncraft_engine::project::{AnimationLayer, Drawing, DrawingLayer, Id};
use tooncraft_engine::raster::Raster;

use super::Editor;

/// Drawing Layer Merge Behaviour's choices, as Settings keeps them.
const SEPARATE: usize = 0;
const ALWAYS_RASTERIZE: usize = 2;

/// A stretch of the new row as it is made: its first and last frames, the layers it takes, its
/// picture (a picture stretch), and whether its layers make one vector layer.
type Planned = (u32, u32, Vec<DrawingLayer>, Option<Raster>, bool);

/// What one stretch of the new row holds.
enum Entry<'a> {
    Copy(&'a Drawing),
    Separate(&'a Drawing, &'a Drawing),
    Vector(&'a Drawing, &'a Drawing),
    Picture,
}

/// Whether `r` is a row of drawings that merges: not a group, the camera, a transform layer, a
/// video or a sound row, and holding a drawing.
fn mergeable(r: &AnimationLayer) -> bool {
    r.holds_drawings() && !r.sound && !r.drawings.is_empty()
}

/// The stretch `a`–`b` only drawing `d` covers: a copy of it, or a picture a frame when it was cut
/// at its start and has keys after its first frame.
fn single<'a>(d: &'a Drawing, a: u32, b: u32, out: &mut Vec<(u32, u32, Entry<'a>)>) {
    if d.start != a && d.layers.iter().any(keyed_later) {
        out.extend((a..=b).map(|f| (f, f, Entry::Picture)));
    } else {
        out.push((a, b, Entry::Copy(d)));
    }
}

/// Whether a layer is animated: some property or effect setting with two keys or more.
fn animated(l: &DrawingLayer) -> bool {
    let many = |k: &tooncraft_engine::keyframes::Keyframes| k.channels.iter().any(|c| c.keys.len() >= 2);
    many(&l.keyframes) || l.effects.iter().any(|e| many(&e.keyframes))
}

/// Whether a layer has a key after its drawing's first frame.
fn keyed_later(l: &DrawingLayer) -> bool {
    let later =
        |k: &tooncraft_engine::keyframes::Keyframes| k.channels.iter().flat_map(|c| &c.keys).any(|k| k.frame > 0);
    later(&l.keyframes) || l.effects.iter().any(|e| later(&e.keyframes))
}

impl Editor {
    /// Settings › Drawing Layer Merge Behaviour.
    pub fn set_merge_behaviour(&mut self, choice: usize) {
        self.merge_behaviour = choice.min(ALWAYS_RASTERIZE);
    }

    /// The row under row `index` in its group, when both merge.
    fn row_below(&self, index: usize) -> Option<usize> {
        let clip = self.clip()?;
        let upper = clip.layers.get(index)?;
        let beside = tooncraft_engine::groups::siblings(&clip.layers, index);
        let at = beside.iter().position(|&k| k == index)?;
        let lower = *beside.get(at + 1)?;
        (mergeable(upper) && clip.layers.get(lower).is_some_and(mergeable)).then_some(lower)
    }

    /// Whether the row menu offers Merge Down on row `index`.
    pub fn can_merge_rows_down(&self, index: usize) -> bool {
        self.row_below(index).is_some()
    }

    /// Merge Down on row `index` and the row under it: one new row in their place (see the
    /// module), selected. One undo step.
    pub fn merge_rows_down(&mut self, index: usize) -> bool {
        let Some(lower_at) = self.row_below(index) else { return false };
        let behaviour = self.merge_behaviour;
        let (size, cap, fps) = (self.canvas_size(), self.shown_cap(), self.fps());
        let Some(clip) = self.clip() else { return false };
        let (Some(upper), Some(lower)) = (clip.layers.get(index), clip.layers.get(lower_at)) else { return false };
        let followed = |r: &AnimationLayer| clip.hierarchy.parent_of(r.id).is_some();
        let row_forces = (upper.masking.clipped && !lower.masking.clipped)
            || upper.opacity < 1.0
            || !(upper.blend.is_pass_through() || upper.blend.mode() == tooncraft_engine::brush::BlendMode::Normal)
            || followed(upper)
            || followed(lower);
        // the stretches, in frame order
        let mut entries: Vec<(u32, u32, Entry)> = Vec::new();
        let (mut ui, mut li, mut done) = (0usize, 0usize, 0u32);
        let (us, ls) = (&upper.drawings, &lower.drawings);
        while let (Some(u), Some(l)) = (us.get(ui), ls.get(li)) {
            let a = u.start.min(l.start).max(done + 1);
            let mut b = u.end().min(l.end());
            if a < u.start {
                b = b.min(u.start - 1);
            }
            if a < l.start {
                b = b.min(l.start - 1);
            }
            match (u.start <= b, l.start <= b) {
                (true, false) => single(u, a, b, &mut entries),
                (false, true) => single(l, a, b, &mut entries),
                (true, true) => {
                    let layers = l.layers.iter().rev().chain(u.layers.iter().rev()).filter(|x| x.depth == 0);
                    let mut any_animated = false;
                    let mut forced = behaviour == ALWAYS_RASTERIZE || row_forces;
                    let mut all_vector = true;
                    for x in layers {
                        if animated(x) {
                            any_animated = true;
                            let started = if u.layers.iter().any(|y| y.id == x.id) { u.start } else { l.start };
                            forced |= started != a;
                        }
                        all_vector &= x.vector.is_some() && !x.is_group();
                    }
                    if forced {
                        if any_animated {
                            entries.extend((a..=b).map(|f| (f, f, Entry::Picture)));
                        } else {
                            entries.push((a, b, Entry::Picture));
                        }
                    } else if behaviour == SEPARATE || any_animated {
                        entries.push((a, b, Entry::Separate(u, l)));
                    } else if all_vector {
                        entries.push((a, b, Entry::Vector(u, l)));
                    } else {
                        entries.push((a, b, Entry::Picture));
                    }
                }
                (false, false) => {}
            }
            done = b;
            if u.end() <= b {
                ui += 1;
            }
            if l.end() <= b {
                li += 1;
            }
        }
        for d in us.iter().skip(ui).chain(ls.iter().skip(li)) {
            let a = d.start.max(done + 1);
            if a <= d.end() {
                entries.push((a, d.end(), Entry::Copy(d)));
            }
        }
        entries.sort_by_key(|(a, _, _)| *a);
        // the pictures: both rows as they show at each stretch's first frame
        let blocks: [&[AnimationLayer]; 2] = [std::slice::from_ref(upper), std::slice::from_ref(lower)];
        let pictures: Vec<Option<Raster>> = entries
            .iter()
            .map(|(a, _, e)| {
                matches!(e, Entry::Picture)
                    .then(|| tooncraft_engine::flatten::rows_picture(&blocks, &self.project.file, *a, fps, size, cap))
            })
            .collect();
        let name = upper.name.clone();
        let depth = upper.depth;
        let plan: Vec<Planned> = entries
            .iter()
            .zip(pictures)
            .map(|((a, b, e), pic)| {
                let (layers, vector) = match e {
                    Entry::Copy(d) => (d.layers.clone(), false),
                    Entry::Separate(u, l) => (u.layers.iter().chain(&l.layers).cloned().collect(), false),
                    Entry::Vector(u, l) => (u.layers.iter().chain(&l.layers).cloned().collect(), true),
                    Entry::Picture => (Vec::new(), false),
                };
                (*a, *b, layers, pic, vector)
            })
            .collect();
        let (upper_id, lower_id): (Id, Id) = (upper.id, lower.id);
        self.step(Step::RowsMerged, |e| {
            let mut row = e.project.new_animation_layer(&name);
            row.depth = depth;
            row.drawings = Vec::new();
            for (a, b, layers, pic, vector) in plan {
                let mut d = e.project.new_drawing(a, b - a + 1);
                d.layers = if let Some(pixels) = pic {
                    vec![DrawingLayer { pixels, ..e.project.new_drawing_layer("Layer 1") }]
                } else if vector {
                    let first = layers.iter().rev().find(|l| l.vector.is_some()).cloned();
                    let shapes = tooncraft_engine::flatten::merged_shapes(&layers, 0, fps);
                    let mut v = e.project.new_vector_layer(first.as_ref().map_or("Layer 1", |l| l.name.as_str()));
                    if let Some(f) = first {
                        (v.visible, v.locked, v.masking) = (f.visible, f.locked, f.masking);
                    }
                    v.vector = Some(shapes);
                    v.redraw();
                    vec![v]
                } else {
                    let copied = e.project.copy_drawing(&Drawing { layers, ..d.clone() });
                    copied.layers
                };
                d.settle_groups();
                row.drawings.push(d);
            }
            let Some(clip) = e.clip_mut() else { return false };
            let Some(at) = clip.layers.iter().position(|r| r.id == upper_id) else { return false };
            clip.layers.insert(at, row);
            clip.layers.retain(|r| r.id != upper_id && r.id != lower_id);
            // both rows go as a delete takes them: out of the transform hierarchy with what followed them
            clip.drop_from_hierarchy(&[upper_id, lower_id]);
            clip.settle_groups();
            e.layer = at;
            e.drawing_layer = 0;
            e.clear_secondary_in_step()
        })
    }
}

#[cfg(test)]
mod tests;
