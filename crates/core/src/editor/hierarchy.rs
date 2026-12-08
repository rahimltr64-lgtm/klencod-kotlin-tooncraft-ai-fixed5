//! Transform layers and the Transform Hierarchy popover in the editor.
//!
//! Add Layer's Transform Layer puts in a row that draws nothing and only carries a transform. The
//! timeline's hierarchy button (and a transform row's cell menu) opens a popover of two lists:
//! every row not in the scene's transform hierarchy, and the hierarchy as a tree. Rows dragged
//! from the first list into the tree join it (a root on the empty ground, a child on a row's
//! middle, a sibling above it on its upper edge); dragged within the tree they move; dragged back
//! they leave it with everything under them. Every move keeps each moved row where it shows at the
//! current frame (its transform made over in its new parent's space, keyed where it is keyed), one
//! undo step.

use crate::editor::Step;
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::hierarchy::{self, Hierarchy};
use tooncraft_engine::project::{Clip, Id};
use tooncraft_engine::transform::Transform;

use super::Editor;
use super::transform::Rule;

/// The popover: its size, its title (left, top, size), the two lists' labels (top, size, the
/// tree's left), where the lists start, the first list's width, the rows' height, the indent a
/// level and the most indent, the hold before a row lifts (seconds), and the share of a tree row
/// at its top that drops beside it rather than into it (points).
pub const POPOVER_WIDTH: f32 = 400.0;
pub const POPOVER_HEIGHT: f32 = 500.0;
pub const TITLE_LEFT: f32 = 20.0;
pub const TITLE_TOP: f32 = 20.0;
pub const TITLE_SIZE: f32 = 20.0;
pub const LABELS_TOP: f32 = 59.0;
pub const LABEL_SIZE: f32 = 15.0;
pub const TREE_LABEL_LEFT: f32 = 170.0;
pub const LISTS_TOP: f32 = 88.0;
pub const ALL_WIDTH: f32 = 150.0;
pub const ROW: f32 = 50.0;
pub const INDENT: f32 = 12.0;
pub const MOST_INDENT: f32 = 130.0;
pub const HOLD: f64 = 0.2;
pub const BESIDE_SHARE: f32 = 0.15;
/// The tree's ground's corner (its bottom right only), the empty tree's icon (its side, its middle
/// above the ground's) and hint (its width, height and text size).
pub const TREE_CORNER: f32 = 14.0;
pub const EMPTY_ICON: f32 = 40.0;
pub const EMPTY_ICON_RISE: f32 = 50.0;
pub const HINT_WIDTH: f32 = 125.0;
pub const HINT_HEIGHT: f32 = 100.0;
pub const HINT_SIZE: f32 = 14.0;
/// A transform row's cell menu's width.
pub const CELL_MENU_WIDTH: f32 = 280.0;
/// The title's and the labels' heights: each line of text is centred in its height from its top.
pub const TITLE_HEIGHT: f32 = 21.0;
pub const LABEL_HEIGHT: f32 = 18.0;
/// The lists' rows: a name's left and size, the tree's arrow (its side, its middle's left and how
/// far above the row's middle it sits) and the name after it (from the row's ground's left), and
/// the ground's corners.
pub const NAME_INSET: f32 = 14.0;
pub const NAME_SIZE: f32 = 15.0;
pub const ARROW_BOX: f32 = 38.0;
pub const ARROW_X: f32 = 31.5;
pub const ARROW_RISE: f32 = 3.5;
pub const TREE_NAME_X: f32 = 68.5;
pub const ROW_RADIUS: f32 = 4.0;
/// The foreground's alpha in the lists' labels, and in the empty tree's icon and hint.
pub const LABEL_ALPHA: f32 = 0.7;
pub const HINT_ALPHA: f32 = 0.3;
/// A transform row's cell: its pattern's tile (one frame wide at the timeline's width) and the
/// pattern's alpha over the cell.
pub const PATTERN_WIDTH: f32 = 80.0;
pub const PATTERN_HEIGHT: f32 = 50.0;
pub const PATTERN_ALPHA: f32 = 0.2;

/// A row of either list: the row's id and name, how deep it is in the tree (0 in the first list)
/// and its ground's indent.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HierarchyRow {
    pub id: u64,
    pub name: String,
    pub depth: u32,
    pub indent: f32,
}

/// The popover's two lists: the rows not in the hierarchy (the timeline's order, groups' members
/// flat, the paper left out) and the hierarchy's tree (the last root first, parents above their
/// children).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HierarchyLists {
    pub all: Vec<HierarchyRow>,
    pub tree: Vec<HierarchyRow>,
}

/// Where a row dragged in the popover lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum HierarchyDrop {
    /// Back in the first list: out of the hierarchy with what is under it.
    Remove,
    /// On the tree's empty ground: a root, at the bottom.
    Root,
    /// On a tree row's upper edge: beside it, above it.
    Above { id: u64 },
    /// On the rest of a tree row: under it, the first of its children.
    Into { id: u64 },
}

/// A transform row's cell menu's one item.
pub const EDIT_HIERARCHY: &str = "Edit Transform Hierarchy";

impl Editor {
    /// Add Layer › Transform Layer: a new transform layer above the selected row (inside it when
    /// it is an open group), selected; not put in the hierarchy. One undo step.
    pub fn add_transform_layer(&mut self) -> bool {
        let canvas = self.canvas_size();
        self.step(Step::NewTransformLayer, |e| {
            let row = e.project.new_transform_row(canvas);
            let at = e.layer;
            let Some(clip) = e.clip_mut() else { return false };
            let (place, depth) = super::groups::place_new(&clip.layers, at);
            let mut row = row;
            row.depth = depth;
            clip.layers.insert(place.min(clip.layers.len()), row);
            clip.settle_groups();
            e.layer = place;
            e.drawing_layer = 0;
            e.clear_secondary_in_step()
        })
    }

    /// Whether the selected row is a transform layer.
    pub fn transform_layer_selected(&self) -> bool {
        self.clip().and_then(|c| c.layers.get(self.layer)).is_some_and(|r| r.is_transform_layer())
    }

    /// The popover's lists.
    pub fn hierarchy_lists(&self) -> HierarchyLists {
        let Some(clip) = self.clip() else { return HierarchyLists { all: Vec::new(), tree: Vec::new() } };
        let name = |id: Id| clip.layers.iter().find(|r| r.id == id).map(|r| r.name.clone());
        let all = clip
            .layers
            .iter()
            .filter(|r| !clip.hierarchy.contains(r.id))
            .map(|r| HierarchyRow { id: r.id, name: r.name.clone(), depth: 0, indent: 0.0 })
            .collect();
        let shown: Vec<(Id, usize)> =
            clip.hierarchy.shown().into_iter().filter(|(id, _)| clip.layers.iter().any(|r| r.id == *id)).collect();
        let deepest = shown.iter().map(|(_, d)| *d).max().unwrap_or(0);
        let tree = shown
            .into_iter()
            .filter_map(|(id, depth)| {
                Some(HierarchyRow { id, name: name(id)?, depth: depth as u32, indent: indent(depth, deepest) })
            })
            .collect();
        HierarchyLists { all, tree }
    }

    /// Where a row let go `y` points below the top of the tree's list (its scroll taken in)
    /// lands: on a row's upper edge beside it, on the rest of it under it, below the rows a root.
    pub fn hierarchy_drop_at(&self, y: f32) -> HierarchyDrop {
        let tree = self.hierarchy_lists().tree;
        if !y.is_finite() || y < 0.0 {
            return HierarchyDrop::Root;
        }
        let i = (y / ROW).floor() as usize;
        match tree.get(i) {
            None => HierarchyDrop::Root,
            Some(r) if y - i as f32 * ROW < BESIDE_SHARE * ROW => HierarchyDrop::Above { id: r.id },
            Some(r) => HierarchyDrop::Into { id: r.id },
        }
    }

    /// Lands row `id` where `drop` says: one undo step, every row moved staying where it shows
    /// at the current frame. False when nothing changed (or it would follow itself).
    pub fn hierarchy_drop(&mut self, id: Id, drop: HierarchyDrop) -> bool {
        let Some(clip) = self.clip() else { return false };
        if clip.layers.iter().all(|r| r.id != id) {
            return false;
        }
        let Some(hierarchy) = moved_hierarchy(&clip.hierarchy, id, drop) else { return false };
        if hierarchy == clip.hierarchy {
            return false;
        }
        // the rows that change parent: the one dropped (removing it takes those under it too)
        let mut moved = vec![id];
        if drop == HierarchyDrop::Remove {
            moved.extend(clip.hierarchy.descendants(id));
        }
        let mut after = clip.clone();
        after.hierarchy = hierarchy.clone();
        after.settle_groups();
        let edits = kept_places(clip, &after, &moved, self.frame);
        let (auto, first, easing) =
            (self.auto_keys && self.keyframe_mode, self.first_frame_key, self.default_easing.clone());
        self.step(Step::Hierarchy, |e| {
            let Some(clip) = e.clip_mut() else { return false };
            clip.hierarchy = hierarchy;
            for edit in &edits {
                let rule = Rule { local: edit.local, auto, first, easing: &easing };
                let Some(r) = clip.layers.iter_mut().find(|r| r.id == edit.row) else { continue };
                match edit.layer {
                    None => rule.apply(&mut r.transform, &mut r.keyframes, &edit.was, &edit.now),
                    Some(l) => {
                        let found = r.drawings.iter_mut().flat_map(|d| d.layers.iter_mut()).find(|x| x.id == l);
                        if let Some(x) = found {
                            rule.apply(&mut x.transform, &mut x.keyframes, &edit.was, &edit.now);
                        }
                    }
                }
            }
            clip.settle_groups();
            true
        })
    }
}

/// The ground indent of a tree row `depth` deep among rows at most `deepest` deep.
fn indent(depth: usize, deepest: usize) -> f32 {
    let step = if deepest == 0 { INDENT } else { INDENT.min(MOST_INDENT / deepest as f32) };
    (step * depth as f32).min(MOST_INDENT)
}

/// `h` with `id` landed where `drop` says; none when it can't land there.
fn moved_hierarchy(h: &Hierarchy, id: Id, drop: HierarchyDrop) -> Option<Hierarchy> {
    let mut out = h.clone();
    match drop {
        HierarchyDrop::Remove => {
            if !h.contains(id) {
                return None;
            }
            out.remove_with_children(id);
        }
        HierarchyDrop::Root => {
            out.remove_keeping_children(id);
            out.add(id, None, 0);
        }
        HierarchyDrop::Into { id: t } => {
            if !h.contains(t) || h.would_loop(id, t) {
                return None;
            }
            out.remove_keeping_children(id);
            let n = out.children_of(t).len();
            out.add(id, Some(t), n);
        }
        HierarchyDrop::Above { id: t } => {
            if t == id || !h.contains(t) {
                return None;
            }
            let parent = h.parent_of(t);
            if parent.is_some_and(|p| h.would_loop(id, p)) {
                return None;
            }
            out.remove_keeping_children(id);
            let list = match parent {
                Some(p) => out.children_of(p).to_vec(),
                None => out.roots.clone(),
            };
            let at = list.iter().position(|x| *x == t).map_or(list.len(), |k| k + 1);
            out.add(id, parent, at);
        }
    }
    Some(out)
}

/// A transform made over so its row (or one of its drawings' layers) stays where it shows: what
/// it showed at `local` (its own frames) and what it takes.
struct KeptPlace {
    row: Id,
    layer: Option<Id>,
    local: i64,
    was: Transform,
    now: Transform,
}

/// What keeps each of the `moved` rows of `before` where it shows at scene frame `frame` once the
/// hierarchy is `after`'s: a row with a transform of its own (a transform layer, a group of rows,
/// the camera) takes it over; a row of drawings has each of its drawings' top-level layers take
/// theirs over (at the frame for the drawing there, at their first frame for the others).
fn kept_places(before: &Clip, after: &Clip, moved: &[Id], frame: u32) -> Vec<KeptPlace> {
    let mut out = Vec::new();
    for &id in moved {
        let (Some(r0), Some(r1)) =
            (before.layers.iter().find(|r| r.id == id), after.layers.iter().find(|r| r.id == id))
        else {
            continue;
        };
        if r0.is_group() || r0.is_transform_layer() || r0.is_camera() {
            let local = i64::from(frame) - 1;
            let was = r0.transform.tweened(&r0.keyframes, local);
            let world = was.matrix().then(r0.parents_at_frame(frame, false));
            let parent = r1.parents_at_frame(frame, false);
            if let Some(now) = hierarchy::kept_in(world, parent, was.pivot_point(), &was) {
                out.push(KeptPlace { row: id, layer: None, local, was, now });
            }
            continue;
        }
        for d in &r0.drawings {
            let at = if d.covers(frame) { frame } else { d.start };
            let local = i64::from(at) - i64::from(d.start);
            let (from, to) = (r0.parents_at_frame(at, false), r1.parents_at_frame(at, false));
            for l in d.layers.iter().filter(|l| l.depth == 0) {
                let was = l.transform.tweened(&l.keyframes, local);
                let world = was.matrix().then(from);
                if let Some(now) = hierarchy::kept_in(world, to, was.pivot_point(), &was) {
                    out.push(KeptPlace { row: id, layer: Some(l.id), local, was, now });
                }
            }
        }
    }
    // nothing to write where nothing moves
    out.retain(|k| !same(&k.was, &k.now));
    out
}

fn same(a: &Transform, b: &Transform) -> bool {
    let near = |x: f32, y: f32| (x - y).abs() < 1e-4;
    let v = |p: Vec2, q: Vec2| near(p.x, q.x) && near(p.y, q.y);
    v(a.position, b.position) && near(a.rotation, b.rotation) && v(a.scale, b.scale)
}

#[cfg(test)]
mod tests;
