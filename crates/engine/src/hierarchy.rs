//! Transform layers and the transform hierarchy.
//!
//! A transform layer is a row that draws nothing: it only carries a transform (and keys, and the
//! modifiers that move a transform) for the rows parented to it. A scene's transform hierarchy
//! parents rows to rows: each of its rows (any but the paper) follows its parent's place, the
//! parent its own parent's, up to a root, which follows nothing (and takes its own parallax). A row
//! in the hierarchy follows its parent there instead of the groups of rows round it; a row of
//! drawings as a parent moves its children as its current drawing's bottom layer moves.
//!
//! The lists keep their file order: the bottom one first, as a scene's rows are kept.

use std::collections::HashSet;

use crate::effects::Effect;
use crate::geom::{Affine, Vec2};
use crate::keyframes::Keyframes;
use crate::project::{AnimationLayer, Clip, Id};
use crate::transform::Transform;

/// What every transform layer is called.
pub const NAME: &str = "Transform";

/// A new transform layer's box is a square this share of the canvas's shorter side.
pub const BOX_SHARE: f32 = 0.4;

/// A transform layer's own data (its place is its row's transform and keys): its box in its own
/// space (`[x, y, width, height]`), which the transform tool shows; fixed when it is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransformLayer {
    pub bounds: [f32; 4],
}

impl TransformLayer {
    /// A new one on a canvas of `canvas` pixels: a square of [`BOX_SHARE`] of the shorter side
    /// centred on its own origin.
    pub fn new(canvas: (u32, u32)) -> TransformLayer {
        let side = BOX_SHARE * canvas.0.min(canvas.1) as f32;
        TransformLayer { bounds: [-side / 2.0, -side / 2.0, side, side] }
    }

    /// Its box's corners as `[x0, y0, x1, y1]`.
    pub fn corners(&self) -> [f32; 4] {
        let [x, y, w, h] = self.bounds;
        [x, y, x + w, y + h]
    }
}

/// A scene's transform hierarchy: the roots, and each parent's children, bottom first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hierarchy {
    pub roots: Vec<Id>,
    pub children: Vec<(Id, Vec<Id>)>,
}

impl Hierarchy {
    pub fn is_empty(&self) -> bool {
        self.roots.is_empty() && self.children.iter().all(|(_, c)| c.is_empty())
    }

    /// Whether `id` is in it (a root, a parent or a child).
    pub fn contains(&self, id: Id) -> bool {
        self.roots.contains(&id) || self.children.iter().any(|(p, c)| *p == id || c.contains(&id))
    }

    /// The parent `id` follows, if it is someone's child.
    pub fn parent_of(&self, id: Id) -> Option<Id> {
        self.children.iter().find(|(_, c)| c.contains(&id)).map(|(p, _)| *p)
    }

    /// The children of `id`, bottom first.
    pub fn children_of(&self, id: Id) -> &[Id] {
        self.children.iter().find(|(p, _)| *p == id).map_or(&[], |(_, c)| c.as_slice())
    }

    /// Those `id` follows, the outermost first (none for a root or a row not in it); a loop
    /// stops where it closes.
    pub fn ancestors(&self, id: Id) -> Vec<Id> {
        let mut out = Vec::new();
        let mut at = id;
        while let Some(p) = self.parent_of(at) {
            if p == id || out.contains(&p) {
                break;
            }
            out.push(p);
            at = p;
        }
        out.reverse();
        out
    }

    /// Everything under `id`, breadth first.
    pub fn descendants(&self, id: Id) -> Vec<Id> {
        let mut out: Vec<Id> = Vec::new();
        let mut next = vec![id];
        while let Some(at) = next.pop() {
            for &c in self.children_of(at) {
                if c != id && !out.contains(&c) {
                    out.push(c);
                    next.insert(0, c);
                }
            }
        }
        out
    }

    /// Whether putting `item` under `parent` would make it follow itself.
    pub fn would_loop(&self, item: Id, parent: Id) -> bool {
        parent == item || self.descendants(item).contains(&parent)
    }

    /// Puts `item` under `parent` (a root without one) at `index` among the others (bottom
    /// first, kept within the list); it is not taken out of another list first.
    pub fn add(&mut self, item: Id, parent: Option<Id>, index: usize) {
        let list = match parent {
            None => &mut self.roots,
            Some(p) => match self.children.iter().position(|(q, _)| *q == p) {
                Some(k) => match self.children.get_mut(k) {
                    Some((_, c)) => c,
                    None => return,
                },
                None => {
                    self.children.push((p, Vec::new()));
                    match self.children.last_mut() {
                        Some((_, c)) => c,
                        None => return,
                    }
                }
            },
        };
        list.insert(index.min(list.len()), item);
    }

    /// Takes `item` out of the roots and out of its parent's list (a list left empty goes), its
    /// own children staying under it.
    pub fn remove_keeping_children(&mut self, item: Id) {
        self.roots.retain(|r| *r != item);
        for (_, c) in &mut self.children {
            c.retain(|x| *x != item);
        }
        self.children.retain(|(p, c)| !c.is_empty() || *p == item);
    }

    /// Takes `item` and everything under it out.
    pub fn remove_with_children(&mut self, item: Id) {
        let under = self.descendants(item);
        self.remove_keeping_children(item);
        for x in std::iter::once(item).chain(under) {
            self.roots.retain(|r| *r != x);
            self.children.retain(|(p, _)| *p != x);
        }
    }

    /// The roots made again from the lists: what is someone's child leaves them, then each parent
    /// that is nobody's child and not yet a root joins them at the end (on top).
    pub fn update_roots(&mut self) {
        let children: HashSet<Id> = self.children.iter().flat_map(|(_, c)| c.iter().copied()).collect();
        self.roots.retain(|r| !children.contains(r));
        let parents: Vec<Id> = self.children.iter().map(|(p, _)| *p).collect();
        for p in parents {
            if !children.contains(&p) && !self.roots.contains(&p) {
                self.roots.push(p);
            }
        }
    }

    /// Everything in it: the roots, then each list's parent and children.
    pub fn items(&self) -> Vec<Id> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        let lists = self.children.iter().flat_map(|(p, c)| std::iter::once(p).chain(c));
        for &id in self.roots.iter().chain(lists) {
            if seen.insert(id) {
                out.push(id);
            }
        }
        out
    }

    /// Keeps only what `present` knows (as a file is read): roots and children that aren't are
    /// dropped, and a parent that isn't takes its whole list with it (its children aren't made
    /// roots).
    pub fn sanitize(&mut self, present: impl Fn(Id) -> bool) {
        self.roots.retain(|r| present(*r));
        self.children.retain(|(p, _)| present(*p));
        for (_, c) in &mut self.children {
            c.retain(|x| present(*x));
        }
    }

    /// The rows in it as the hierarchy's list shows them: the last root first, each parent
    /// above its children (the last child first), each with how deep it is.
    pub fn shown(&self) -> Vec<(Id, usize)> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for &r in self.roots.iter().rev() {
            self.show(r, 0, &mut out, &mut seen);
        }
        out
    }

    fn show(&self, id: Id, depth: usize, out: &mut Vec<(Id, usize)>, seen: &mut HashSet<Id>) {
        if !seen.insert(id) {
            return;
        }
        out.push((id, depth));
        for &c in self.children_of(id).iter().rev() {
            self.show(c, depth + 1, out, seen);
        }
    }

    /// The same links over other ids (`map` gives each one's new id; those it doesn't give go).
    pub fn remapped(&self, map: impl Fn(Id) -> Option<Id>) -> Hierarchy {
        Hierarchy {
            roots: self.roots.iter().filter_map(|r| map(*r)).collect(),
            children: self
                .children
                .iter()
                .filter_map(|(p, c)| Some((map(*p)?, c.iter().filter_map(|x| map(*x)).collect())))
                .collect(),
        }
    }
}

/// How one row that others follow places them at a scene frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    /// A transform layer, a group of rows or the camera: its transform there (keys counted from
    /// the scene's first frame), changed by its modifiers while effects show.
    Moved { transform: Transform, keyframes: Keyframes, effects: Vec<Effect>, fps: u32 },
    /// A row of drawings: its drawing's bottom top-level layer's transform (identity on a frame
    /// with no drawing), each drawing's from its first frame.
    Content { drawings: Vec<DrawingPlace>, fps: u32 },
}

/// A drawing's first frame and length, and its bottom top-level layer's transform, keys and
/// modifiers.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawingPlace {
    pub start: u32,
    pub length: u32,
    pub transform: Transform,
    pub keyframes: Keyframes,
    pub effects: Vec<Effect>,
}

impl Link {
    /// The map from its children's parent space to its own parent's at scene frame `frame`
    /// (from 1), with its modifiers while `modifiers`.
    pub fn matrix_at(&self, frame: u32, modifiers: bool) -> Affine {
        let at = |t: &Transform, k: &Keyframes, e: &[Effect], local: i64, fps: u32| {
            if modifiers {
                crate::effects::modifiers::transform_at(e, t, k, local, fps).matrix()
            } else {
                t.tweened(k, local).matrix()
            }
        };
        match self {
            Link::Moved { transform, keyframes, effects, fps } => {
                at(transform, keyframes, effects, i64::from(frame) - 1, *fps)
            }
            Link::Content { drawings, fps } => drawings
                .iter()
                .find(|d| frame >= d.start && frame < d.start.saturating_add(d.length))
                .map_or(Affine::IDENTITY, |d| {
                    at(&d.transform, &d.keyframes, &d.effects, i64::from(frame) - i64::from(d.start), *fps)
                }),
        }
    }
}

/// What a row follows through the hierarchy: the links over it (the outermost first), how many of
/// its own innermost groups still move it under them (a row inside a group that is in the
/// hierarchy), and the parallax depth of the root it hangs from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Followed {
    pub links: Vec<Link>,
    pub inner_groups: usize,
    pub root_depth: f32,
}

impl Followed {
    /// The links' maps at scene frame `frame`, one after another (the innermost first).
    pub fn matrix_at(&self, frame: u32, modifiers: bool) -> Affine {
        self.links.iter().rev().fold(Affine::IDENTITY, |m, l| m.then(l.matrix_at(frame, modifiers)))
    }
}

impl Clip {
    /// Rows `gone` (deleted) taken out of the hierarchy with everything under them: what followed
    /// them follows nothing now (and isn't moved to stay where it showed).
    pub fn drop_from_hierarchy(&mut self, gone: &[Id]) {
        for id in gone {
            self.hierarchy.remove_with_children(*id);
        }
    }

    /// Copies of rows linked into the hierarchy as a duplicate or a paste links them: each copy
    /// (`(source, copy)` of `pairs`) whose source followed a parent (`parent_of`) goes at the end
    /// of the list (on top) of that parent's copy when `copy_of` gives one (for the copied row and
    /// its parent), else of the parent itself when the scene has it; a copy whose source followed
    /// nothing stays out. Then, when anything was linked, the roots are made again from the lists.
    pub fn link_copies(
        &mut self,
        pairs: &[(Id, Id)],
        parent_of: impl Fn(Id) -> Option<Id>,
        copy_of: impl Fn(Id, Id) -> Option<Id>,
    ) {
        let mut linked = false;
        for &(source, copy) in pairs {
            let Some(parent) = parent_of(source) else { continue };
            let target = match copy_of(source, parent) {
                Some(c) => c,
                None if self.layers.iter().any(|r| r.id == parent) => parent,
                None => continue,
            };
            if target != copy && !self.hierarchy.would_loop(copy, target) {
                self.hierarchy.add(copy, Some(target), usize::MAX);
                linked = true;
            }
        }
        if linked {
            self.hierarchy.update_roots();
        }
    }
}

impl crate::project::Project {
    /// A new transform layer on a canvas of `canvas` pixels: "Transform", at the canvas's origin
    /// (its pivot there too, following its box's middle), its box [`BOX_SHARE`] of the shorter
    /// side; no drawings.
    pub fn new_transform_row(&mut self, canvas: (u32, u32)) -> AnimationLayer {
        let mut row = self.new_animation_layer(NAME);
        row.drawings.clear();
        row.transform = Transform::still_at(Vec2::ZERO);
        row.transform_layer = Some(TransformLayer::new(canvas));
        row
    }
}

impl AnimationLayer {
    pub fn is_transform_layer(&self) -> bool {
        self.transform_layer.is_some()
    }

    /// The map from a transform layer's own space to the canvas at scene frame `frame` (from
    /// 1): its transform there (its modifiers applied with `modifiers`), then what it follows,
    /// then its parallax.
    pub fn transform_layer_matrix_at(&self, frame: u32, fps: u32, modifiers: bool) -> Affine {
        let local = i64::from(frame) - 1;
        let own = if modifiers {
            crate::effects::modifiers::transform_at(&self.effects, &self.transform, &self.keyframes, local, fps)
        } else {
            self.transform.tweened(&self.keyframes, local)
        };
        own.matrix().then(self.parents_at_frame(frame, modifiers)).then(self.parallax_at(frame, 0.0, modifiers))
    }

    /// How it moves the rows that follow it in the hierarchy.
    fn link(&self, fps: u32) -> Link {
        if self.is_group() || self.is_transform_layer() || self.is_camera() {
            // a group's modifiers move nothing
            let effects = if self.is_group() { Vec::new() } else { self.effects.clone() };
            return Link::Moved { transform: self.transform, keyframes: self.keyframes.clone(), effects, fps };
        }
        let drawings = self
            .drawings
            .iter()
            .filter_map(|d| {
                let l = d.layers.iter().rev().find(|l| l.depth == 0)?;
                Some(DrawingPlace {
                    start: d.start,
                    length: d.length,
                    transform: l.transform,
                    keyframes: l.keyframes.clone(),
                    effects: l.effects.clone(),
                })
            })
            .collect();
        Link::Content { drawings, fps }
    }
}

impl Clip {
    /// What each row follows through the hierarchy (none for a row the hierarchy doesn't reach),
    /// in the rows' order.
    pub(crate) fn followed(&self) -> Vec<Option<Followed>> {
        if self.hierarchy.is_empty() {
            return vec![None; self.layers.len()];
        }
        let by_id = |id: Id| self.layers.iter().find(|r| r.id == id);
        let links_of = |id: Id| -> (Vec<Link>, f32) {
            let up = self.hierarchy.ancestors(id);
            let root = up.first().copied().unwrap_or(id);
            let depth = by_id(root).map_or(0.0, |r| crate::parallax::depth_of(&r.effects));
            (up.iter().filter_map(|a| by_id(*a)).map(|r| r.link(self.fps)).collect(), depth)
        };
        let ids: Vec<Id> = self.layers.iter().map(|r| r.id).collect();
        self.layers
            .iter()
            .enumerate()
            .map(|(i, r)| {
                if r.depth == 0 && !self.hierarchy.contains(r.id) {
                    return None;
                }
                if self.hierarchy.contains(r.id) {
                    let (links, root_depth) = links_of(r.id);
                    return Some(Followed { links, inner_groups: 0, root_depth });
                }
                // the innermost group round it that is in the hierarchy
                let chain = crate::groups::ancestors(&self.layers, i);
                let n = chain.len();
                let (k, g) = chain
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, g)| ids.get(**g).is_some_and(|id| self.hierarchy.contains(*id)))?;
                let group = self.layers.get(*g)?;
                let (mut links, root_depth) = links_of(group.id);
                links.push(group.link(self.fps));
                Some(Followed { links, inner_groups: n - k - 1, root_depth })
            })
            .collect()
    }
}

/// The plain transform that keeps something whose map to the canvas is `world` where it is under a
/// parent whose map is `parent`, its pivot `pivot` kept: the local map's turn and scale (any skew
/// lost), its position the pivot's place under it.
pub fn kept_in(world: Affine, parent: Affine, pivot: Vec2, like: &Transform) -> Option<Transform> {
    let local = world.then(parent.inverse()?);
    // its turn from where it takes x, its scales along its own axes (a flip on y)
    let sx = local.a.hypot(local.b);
    if sx <= 1e-9 {
        return None;
    }
    let rotation = local.b.atan2(local.a);
    let scale = Vec2::new(sx, local.determinant() / sx);
    let position = local.apply(pivot);
    if !position.is_finite() || !rotation.is_finite() || !scale.is_finite() {
        return None;
    }
    Some(Transform { position, rotation, scale, ..*like })
}

#[cfg(test)]
mod tests;
