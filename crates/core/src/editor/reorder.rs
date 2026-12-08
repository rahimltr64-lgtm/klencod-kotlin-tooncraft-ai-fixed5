//! Moving a layer of the current drawing (the Layers panel) or a timeline row (the timeline's layer
//! column) by dragging it.
//!
//! A press held still for [`HOLD_SECONDS`] lifts the row: it grows to [`LIFT_SCALE`] in its place.
//! Moving more than [`START_DISTANCE`] from where the pointer was then starts the drag: a picture of
//! the row follows the pointer, its middle under it, the row's place closes (a group's members' rows
//! too: they ride along) and the other rows make room where it would land, sliding over
//! [`SLIDE_SECONDS`]. Over a row's upper half it lands above that row, over its lower half below it,
//! beside it in its group; over a group's row, its top [`GROUP_EDGE`] above it, its bottom one below
//! it (below an open group: at its top), between them into the group (at its top, no room made).
//! Above the list it goes first, below the list last (never under the timeline's paper), beside
//! the list nowhere. Letting go lands it as one undo step, the picture sliding into its place (or
//! shrinking into the group's row); with nowhere to land, or leaving or joining a locked group (which
//! asks to unlock it), the picture fades away drifting and nothing moves. A lifted row let go without
//! moving shrinks back, and a press let go before the lift is a tap. A drawing layer moves within its
//! own drawing only. Masks and the selection go by what each layer is: a masked layer is masked by
//! whatever is under it now, and the selected layer stays selected wherever it goes.
//!
//! A selected row held while others are selected beside it takes them along: their places close
//! too, a count of the rows shows on the picture's corner, and they land together in their order.
//!
//! A press moved sideways before the lift, nearly level, swipes the row instead: it follows the
//! pointer to the right (dragging behind it past [`SWIPE_STRIP`]), and let go it selects the row
//! beside the selected ones, or takes it out of them, and slides back. To the left it uncovers the
//! row's actions (Lock, Duplicate, Delete; a scene's Rename, Duplicate, Delete; an effect's Delete): let go past
//! [`SWIPE_STRIP`] they stay uncovered until one is tapped or a press lands anywhere else in a list
//! (see `swipe`).
//!
//! The scenes popover's list goes the same way: a scene held and dragged moves in the list, one
//! swiped left uncovers its actions.
//!
//! Places are in interface units from the list's top left (the first row's top).

use std::collections::HashMap;

use tooncraft_engine::bones::hierarchy::Place;
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::groups;
use tooncraft_engine::project::Id;

use super::Editor;
use super::multi::DropOn;
use crate::chrome;

pub(crate) mod actions;
pub(crate) use actions::Reveal;
pub use actions::{SwipeButton, SwipeOutcome, SwipeView};

/// How long a press must stay still to lift a row (seconds), and how far it may move before then.
pub const HOLD_SECONDS: f64 = 0.5;
pub const HOLD_SLOP: f32 = 10.0;
/// A lifted row's size, reached over [`ANIMATION_SECONDS`] (and lost again over as long).
pub const LIFT_SCALE: f32 = 1.1;
/// How far a lifted row must be moved from where the pointer was at the lift to start the drag.
pub const START_DISTANCE: f32 = 4.0;
/// The lift, the shrink back, the drop into place and the fading away of a drag called off.
pub const ANIMATION_SECONDS: f64 = 0.2;
/// The rows making room during a drag.
pub const SLIDE_SECONDS: f64 = 0.4;
/// The rows going back after a drag called off.
pub const LIST_SECONDS: f64 = 0.2;
/// The most a called-off picture drifts across and down as it fades.
pub const CANCEL_DRIFT: f32 = 40.0;
/// The share of a group's row at its top (and at its bottom) where a row lands beside the group
/// rather than in it.
pub const GROUP_EDGE: f32 = 0.15;

/// A press moved past [`HOLD_SLOP`] before the lift swipes its row when it moved less than this up
/// or down, or that much less than [`SWIPE_RATIO`] times as far across; the next
/// [`SWIPE_CHECKS`] moves call the swipe off when they aren't.
pub const SWIPE_LEVEL: f32 = 5.0;
pub const SWIPE_RATIO: f32 = 1.6;
pub(super) const SWIPE_CHECKS: u8 = 3;
/// How far a swiped row follows the pointer, and how it drags behind it further on.
pub const SWIPE_STRIP: f32 = 50.0;
const SWIPE_ELASTIC: f32 = 0.015;
/// A swiped row going back to its place.
pub const SWIPE_BACK_SECONDS: f64 = 0.2;
/// The count on the picture of several rows dragged together: a disc this wide, its middle on the
/// picture's top right corner, green, the number in white at this size.
pub const COUNT_BADGE: f32 = 30.0;
pub const COUNT_FILL: u32 = 0x30D158;
pub const COUNT_TEXT: f32 = 17.0;

/// The id the timeline's paper row goes by.
const PAPER: Id = Id::MAX;

/// The scenes popover's rows.
pub const SCENE_ROW: f32 = 50.0;
/// Each action a row swiped to the left uncovers is this wide (our choice: the reference sizes them
/// at run time).
pub const SWIPE_BUTTON: f32 = 70.0;
/// The actions coming out to their full width once let go, and going back.
pub const SWIPE_REVEAL_SECONDS: f64 = 0.1;

/// How far a row swiped `dx` across shows: to the right when it swipes that way (as
/// [`swipe_offset`]), to the left as far as its actions reach (`left`) and dragging behind past
/// them.
pub(super) fn swipe_both(dx: f32, right: bool, left: f32) -> f32 {
    if dx >= 0.0 {
        return if right { swipe_offset(dx) } else { 0.0 };
    }
    let back = -dx;
    if left <= 0.0 {
        0.0
    } else if back <= left {
        dx
    } else {
        let d = back - left;
        -(left + d / (SWIPE_ELASTIC * d + 1.0))
    }
}

/// How far right a row swiped `dx` across shows (none to the left).
pub(super) fn swipe_offset(dx: f32) -> f32 {
    if dx <= SWIPE_STRIP {
        dx.max(0.0)
    } else {
        let d = dx - SWIPE_STRIP;
        SWIPE_STRIP + d / (SWIPE_ELASTIC * d + 1.0)
    }
}

/// Whether a press's move `d` is level enough to swipe.
pub(super) fn level(d: Vec2) -> bool {
    d.y.abs() < SWIPE_LEVEL || d.y.abs() * SWIPE_RATIO < d.x.abs()
}

/// The two lists whose rows can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LayerList {
    /// The current drawing's layers in the Layers panel.
    DrawingLayers,
    /// The timeline's rows (the paper's row stays last).
    Rows,
    /// The rig's bones on the Bone Hierarchy page (each able to take others under it; never
    /// swiped).
    Bones,
    /// The scenes popover's scenes (swiped to the left only).
    Scenes,
    /// The Properties panel's effects of the selected drawing layer, and of the selected row (its
    /// tab): swiped to the right one joins the selected ones or leaves them, to the left it
    /// uncovers Delete.
    Effects,
    RowEffects,
}

/// The picture of a dragged row: its middle, its size and how much it shows.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct DragPreview {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub alpha: f32,
}

/// What a list being dragged in shows now.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ListDragView {
    pub list: LayerList,
    /// The held row's place in the list as it shows now.
    pub index: u32,
    /// Where each row shows, its top from the list's top (the timeline's paper row last); the held
    /// row's is its own place.
    pub tops: Vec<f32>,
    /// The rows not drawn: those riding along inside a dragged group, and the other selected rows
    /// dragged with it.
    pub riding: Vec<u32>,
    /// How many rows are dragged together (the count shows when more than one).
    pub count: u32,
    /// How far right the held row shows, swiped (left when below 0), and the actions it uncovers to
    /// the left (laid left to right across the strip, each as wide as the strip shared out).
    pub swipe: f32,
    pub actions: Vec<SwipeButton>,
    /// The held row shows in its place, `scale` times its size about its middle; else the preview
    /// stands for it and its place is empty.
    pub in_place: bool,
    pub scale: f32,
    pub preview: Option<DragPreview>,
    /// Something is still changing (or waiting for the lift): draw again next frame.
    pub animating: bool,
}

/// A row's top moving from one place to another.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slide {
    from: f32,
    to: f32,
    since: f64,
    seconds: f64,
}

impl Slide {
    fn still(at: f32) -> Slide {
        Slide { from: at, to: at, since: 0.0, seconds: 0.0 }
    }

    fn at(&self, now: f64) -> f32 {
        let t = progress(now, self.since, self.seconds);
        self.from + (self.to - self.from) * ease_in_out(t)
    }

    fn done(&self, now: f64) -> bool {
        self.from == self.to || now >= self.since + self.seconds
    }
}

/// How a dragged row lands by the row under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    Above,
    Below,
    Into,
}

/// Where a dragged row would land: by a row of the list without it (its id), or last of all; and
/// where the room for it opens among the rows without it (none when it goes into a group).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Target {
    on: Option<(Id, How)>,
    gap: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// Pressed, waiting for the lift.
    Holding,
    /// Moved too far before the lift: neither a tap nor a drag.
    Failed,
    /// Lifted (at the press's time plus the hold), the pointer then at `from`.
    Lifted { from: Vec2 },
    /// Following the pointer; where it would land.
    Dragging { target: Option<Target> },
    /// Let go after the lift without moving: shrinking back.
    Settling { since: f64 },
    /// Landed: the picture going from `from` into its place (or, into a group, shrinking into the
    /// group's row, `into` its id).
    Dropping { since: f64, from: Vec2, into: Option<Id> },
    /// Called off: the picture fading from `from`, drifting by `drift`.
    Cancelling { since: f64, from: Vec2, drift: Vec2 },
    /// Swiped: the row `offset` to the right (left below 0), its first moves still `checks` checked
    /// for going up or down.
    Swiping { offset: f32, checks: u8 },
    /// Let go (or called off) after a swipe: the row going back from `from`.
    SwipeBack { since: f64, from: f32 },
}

/// A press on a row, and the drag it may become.
#[derive(Clone, Debug)]
pub(crate) struct ListDrag {
    list: LayerList,
    /// The held row, and the rows that ride along with it: inside it, and the other selected rows
    /// dragged with it (with what is in them).
    id: Id,
    riding: Vec<Id>,
    /// The rows that move (each with what is in it), in the list's order: the held one, and the
    /// others selected when it is selected.
    moving: Vec<Id>,
    /// The list's width and the height of its part on the screen.
    width: f32,
    visible: f32,
    /// How far the row's actions reach when it is swiped to the left (none: no left swipe), and
    /// whether it swipes to the right.
    left: f32,
    right: bool,
    pressed: f64,
    start: Vec2,
    at: Vec2,
    phase: Phase,
    /// Each row's top as it slides, by the row's id.
    slides: HashMap<Id, Slide>,
}

/// A row of a list as it shows: its id, its height and whether it is a group's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Item {
    id: Id,
    pub(super) height: f32,
    group: bool,
}

pub(super) type Items = Vec<Item>;

/// The tops of `items` laid one under another, with a gap `gap` tall before the item at `gap_at`
/// (or after the last).
fn lay(items: &[Item], gap: Option<(usize, f32)>) -> Vec<(Id, f32)> {
    let mut y = 0.0;
    let mut out = Vec::with_capacity(items.len());
    for (k, item) in items.iter().enumerate() {
        if let Some((at, g)) = gap
            && at == k
        {
            y += g;
        }
        out.push((item.id, y));
        y += item.height;
    }
    out
}

pub(super) fn progress(now: f64, since: f64, seconds: f64) -> f32 {
    if seconds <= 0.0 { 1.0 } else { ((now - since) / seconds).clamp(0.0, 1.0) as f32 }
}

/// A cubic Bézier timing curve from (0, 0) to (1, 1) through handles at (`x1`, `y1`) and (`x2`,
/// `y2`), at `t` along the time.
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let curve = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s) * (1.0 - s) + 3.0 * b * s * s * (1.0 - s) + s * s * s;
    // the curve's parameter whose x is t, by halving (the curve's x only grows)
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if curve(x1, x2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    curve(y1, y2, (lo + hi) / 2.0)
}

/// The system's ease-in-out and ease-in curves.
pub(crate) fn ease_in_out(t: f32) -> f32 {
    bezier(0.42, 0.0, 0.58, 1.0, t)
}

pub(super) fn ease_in(t: f32) -> f32 {
    bezier(0.42, 0.0, 1.0, 1.0, t)
}

/// The system's ease-out curve.
pub(super) fn ease_out(t: f32) -> f32 {
    if t <= 0.0 {
        0.0
    } else if t >= 1.0 {
        1.0
    } else {
        bezier(0.0, 0.0, 0.58, 1.0, t)
    }
}

/// How far a spring of damping ratio `damping` (below 1: a little past and back) has gone from 0 to
/// 1 at `t` of its time, its swing settled to a thousandth by the end (exactly 1 there).
pub(super) fn spring(t: f32, damping: f32) -> f32 {
    if t >= 1.0 {
        return 1.0;
    }
    let t = t.max(0.0);
    let zeta = damping.clamp(0.05, 0.999);
    // the natural frequency (in units of the whole time) that brings the swing down to 1/1000
    let w = 1000f32.ln() / zeta;
    let wd = w * (1.0 - zeta * zeta).sqrt();
    let fade = (-zeta * w * t).exp();
    1.0 - fade * ((wd * t).cos() + zeta / (1.0 - zeta * zeta).sqrt() * (wd * t).sin())
}

/// Two numbers in -1..1 from `seed`, the same each time.
pub(super) fn jitter(seed: f64) -> (f32, f32) {
    let mut x = seed.to_bits() ^ 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
    };
    (next(), next())
}

impl ListDrag {
    /// Its rows' ids made over by `new` (a list whose entries took new ids as they moved).
    fn renumber(&mut self, new: impl Fn(Id) -> Id) {
        self.id = new(self.id);
        for r in self.riding.iter_mut().chain(self.moving.iter_mut()) {
            *r = new(*r);
        }
        self.slides = self.slides.drain().map(|(id, s)| (new(id), s)).collect();
    }

    fn lift_time(&self) -> f64 {
        self.pressed + HOLD_SECONDS
    }

    /// Lifts the row once the press has been held long enough.
    fn advance(&mut self, now: f64) {
        if self.phase == Phase::Holding && now >= self.lift_time() {
            self.phase = Phase::Lifted { from: self.at };
        }
    }

    /// Sends every row toward its top in `tops`, over `seconds` from `now`.
    fn retarget(&mut self, tops: &[(Id, f32)], now: f64, seconds: f64) {
        for (id, to) in tops {
            let slide = self.slides.entry(*id).or_insert_with(|| Slide::still(*to));
            if slide.to != *to {
                *slide = Slide { from: slide.at(now), to: *to, since: now, seconds };
            }
        }
    }

    /// Where the held row would land among `others` (the list without it and what rides along)
    /// with the pointer at `at`, while it would land at `was`.
    fn target(&self, others: &[Item], was: Option<Target>, held: f32) -> Option<Target> {
        let at = self.at;
        // the last place the held row may take among the others (never under the paper's row)
        let last = others.iter().filter(|i| i.id != PAPER).count();
        let end = Target { on: None, gap: Some(last) };
        if !(0.0..=self.width).contains(&at.x) {
            return None;
        }
        let first = others.first().filter(|i| i.id != PAPER);
        if at.y < 0.0 {
            return Some(first.map_or(end, |i| Target { on: Some((i.id, How::Above)), gap: Some(0) }));
        }
        if at.y > self.visible {
            return Some(end);
        }
        let tops = lay(others, was.and_then(|t| t.gap).map(|g| (g, held)));
        for (k, ((_, top), item)) in tops.iter().zip(others).enumerate() {
            if at.y < *top {
                // in the room made before this row: where it was
                return Some(was.unwrap_or(Target { on: Some((item.id, How::Above)), gap: Some(k) }));
            }
            let h = item.height;
            if at.y < top + h {
                if item.id == PAPER {
                    return Some(end);
                }
                let f = (at.y - top) / h.max(1.0);
                let how = match item.group {
                    true if f < GROUP_EDGE => How::Above,
                    true if f > 1.0 - GROUP_EDGE => How::Below,
                    true => How::Into,
                    false if f < 0.5 => How::Above,
                    false => How::Below,
                };
                let gap = match how {
                    How::Above => Some(k),
                    How::Below => Some(k + 1),
                    How::Into => None,
                };
                return Some(Target { on: Some((item.id, how)), gap: gap.map(|g| g.min(last)) });
            }
        }
        Some(end)
    }
}

impl Editor {
    /// Whether rows `moving` (ids) hold the camera and landing `on` would put them in a group.
    fn camera_into_group(&self, moving: &[Id], on: Option<(Id, How)>) -> bool {
        let Some(clip) = self.clip() else { return false };
        let camera = moving.iter().any(|id| clip.layers.iter().any(|r| r.id == *id && r.is_camera()));
        camera && on.is_some_and(|(id, how)| how == How::Into || clip.layers.iter().any(|r| r.id == id && r.depth > 0))
    }

    /// The rows of `list` as they show (not those inside a collapsed group), in order; the
    /// timeline's paper row last.
    pub(super) fn list_items(&self, list: LayerList) -> Items {
        let nest = self.nest_of(list);
        let shown = groups::shown(&nest);
        let mut out: Items = Vec::with_capacity(shown.len() + 1);
        // keyframe mode's property rows under the rows whose blocks show
        let lines = if self.keyframe_mode && list == LayerList::Rows { self.key_block_lines() } else { Vec::new() };
        let under = |i: usize| lines.iter().find(|(r, _)| *r == i).map_or(0, |(_, n)| *n);
        for i in shown {
            let Some(e) = nest.get(i) else { continue };
            let height = match list {
                LayerList::DrawingLayers | LayerList::Bones => chrome::PANEL_ROW,
                LayerList::Scenes => SCENE_ROW,
                LayerList::Effects | LayerList::RowEffects => chrome::cards::EFFECT_ROW,
                LayerList::Rows => chrome::TIMELINE_ROW + under(i) as f32 * chrome::KEY_ROW,
            };
            out.push(Item { id: e.id, height, group: e.group.is_some() });
        }
        if list == LayerList::Rows && self.clip().is_some() {
            // keyframe mode's property rows under it while its block shows
            let paper = self.clip().map_or(0, |c| c.layers.len());
            let height = chrome::TIMELINE_ROW + under(paper) as f32 * chrome::KEY_ROW;
            out.push(Item { id: PAPER, height, group: false });
        }
        out
    }

    /// The drag under way, with its row's place now; none (and the drag dropped) when its row is
    /// gone or its list changed under it.
    fn live_drag(&mut self) -> Option<(Items, usize)> {
        let drag = self.drag.as_ref()?;
        let items = self.list_items(drag.list);
        // dropped into a collapsed group, it shows as the group's row while its picture shrinks
        let into = match drag.phase {
            Phase::Dropping { into: Some(g), .. } => items.iter().position(|i| i.id == g),
            _ => None,
        };
        match items.iter().position(|i| i.id == drag.id).or(into) {
            Some(i) => Some((items, i)),
            None => {
                self.drag = None;
                None
            }
        }
    }

    /// A press on row `index` of `list` (as it shows) at `at` (the list `width` wide, `visible`
    /// tall on the screen), at time `now` (seconds). False when there is no such row (or it is the
    /// paper's), or when a row's actions showed: the press ran the one it landed on, or only sent
    /// the row back.
    pub fn list_press(&mut self, list: LayerList, index: usize, at: Vec2, width: f32, visible: f32, now: f64) -> bool {
        if self.swipe_press(list, index, at.x, width, now) {
            return false;
        }
        let items = self.list_items(list);
        let Some(id) = items.get(index).map(|i| i.id).filter(|id| *id != PAPER) else { return false };
        // a selected row takes the others selected along; what is inside them rides along too
        let nest = self.nest_of(list);
        let tops = self.chosen_tops(list);
        let moving: Vec<Id> = match nest.iter().position(|e| e.id == id) {
            Some(k) if tops.contains(&k) => tops.iter().filter_map(|&t| nest.get(t).map(|e| e.id)).collect(),
            _ => vec![id],
        };
        let riding = moving
            .iter()
            .filter_map(|m| nest.iter().position(|e| e.id == *m))
            .flat_map(|k| k..groups::block_end(&nest, k))
            .filter_map(|k| nest.get(k).map(|e| e.id))
            .filter(|r| *r != id)
            .collect();
        let slides = lay(&items, None).into_iter().map(|(id, top)| (id, Slide::still(top))).collect();
        let left = self.swipe_buttons(list, id).len() as f32 * SWIPE_BUTTON;
        let right =
            matches!(list, LayerList::DrawingLayers | LayerList::Rows | LayerList::Effects | LayerList::RowEffects);
        self.drag = Some(ListDrag {
            list,
            id,
            riding,
            moving,
            width,
            visible,
            left,
            right,
            pressed: now,
            start: at,
            at,
            phase: Phase::Holding,
            slides,
        });
        self.changed();
        true
    }

    /// The press has moved to `at`.
    /// The press moved off up or down before the lift: neither a tap nor a drag, the list's own
    /// to scroll with.
    pub fn list_scrolling(&self) -> bool {
        self.drag.as_ref().is_some_and(|d| d.phase == Phase::Failed)
    }

    pub fn list_move(&mut self, at: Vec2, now: f64) {
        let Some((items, index)) = self.live_drag() else { return };
        let Some(drag) = self.drag.as_mut() else { return };
        drag.advance(now);
        drag.at = at;
        let d = at - drag.start;
        match drag.phase {
            // moved off before the lift: a swipe when level enough, else nothing
            Phase::Holding if d.length() > HOLD_SLOP => {
                let swipes = (drag.right || drag.left > 0.0) && level(d);
                let offset = swipe_both(d.x, drag.right, drag.left);
                drag.phase = if swipes { Phase::Swiping { offset, checks: 0 } } else { Phase::Failed };
            }
            Phase::Swiping { offset, checks } => {
                drag.phase = if checks < SWIPE_CHECKS && !level(d) {
                    Phase::SwipeBack { since: now, from: offset }
                } else {
                    let offset = swipe_both(d.x, drag.right, drag.left);
                    Phase::Swiping { offset, checks: checks.saturating_add(1) }
                };
            }
            Phase::Lifted { from } if (at - from).length() > START_DISTANCE => {
                // the row leaves its place (with what rides along); the others close up round where
                // it was
                let gap = items.iter().take(index).filter(|i| !drag.riding.contains(&i.id)).count();
                let next = items.iter().skip(index + 1).find(|i| !drag.riding.contains(&i.id) && i.id != PAPER);
                let on = next.map(|i| (i.id, How::Above));
                drag.phase = Phase::Dragging { target: Some(Target { on, gap: Some(gap) }) };
            }
            _ => {}
        }
        if let Phase::Dragging { target } = drag.phase {
            let held = items.get(index).map_or(0.0, |i| i.height);
            let others: Items =
                items.iter().copied().filter(|i| i.id != drag.id && !drag.riding.contains(&i.id)).collect();
            let now_target = drag.target(&others, target, held);
            drag.phase = Phase::Dragging { target: now_target };
            let tops = lay(&others, now_target.and_then(|t| t.gap).map(|g| (g, held)));
            drag.retarget(&tops, now, SLIDE_SECONDS);
        }
        self.changed();
    }

    /// The press is let go at time `now`: lands a dragged row, or calls the drag off. True when it
    /// was a tap (let go before the lift, without moving away).
    pub fn list_release(&mut self, now: f64) -> bool {
        let Some((items, _)) = self.live_drag() else { return false };
        let Some(drag) = self.drag.as_mut() else { return false };
        drag.advance(now);
        let (list, id, at, phase) = (drag.list, drag.id, drag.at, drag.phase);
        match phase {
            Phase::Holding => {
                self.drag = None;
                self.changed();
                true
            }
            Phase::Lifted { .. } => {
                drag.phase = Phase::Settling { since: now };
                self.changed();
                false
            }
            // a swipe to the right selects the row beside the selected ones (or takes it out); one
            // to the left far enough leaves its actions uncovered
            Phase::Swiping { offset, .. } => {
                if offset < -SWIPE_STRIP {
                    let reach = drag.left;
                    self.drag = None;
                    self.reveal_actions(list, id, offset, reach, now);
                    return false;
                }
                drag.phase = Phase::SwipeBack { since: now, from: offset };
                // a row with its actions out swiped to the right: they go back (nothing selected)
                if offset > 0.0 && !self.swipe_back(list, id, now) {
                    self.swipe_entry(list, id);
                }
                self.changed();
                false
            }
            Phase::Dragging { target: Some(t) } => {
                let to = match t.on {
                    None => DropOn::End,
                    Some((on, How::Above)) => DropOn::Above(on),
                    Some((on, How::Below)) => DropOn::Below(on),
                    Some((on, How::Into)) => DropOn::Into(on),
                };
                let mut into = t.on.filter(|(_, how)| *how == How::Into).map(|(on, _)| on);
                let moving = drag.moving.clone();
                // a bone: moved on the page, the drag following each bone to its new place
                if list == LayerList::Bones {
                    let place = match t.on {
                        None => Place::End,
                        Some((on, How::Above)) => Place::Above(on as usize),
                        Some((on, How::Below)) => Place::Below(on as usize),
                        Some((on, How::Into)) => Place::Into(on as usize),
                    };
                    match self.drop_bone(id as usize, place) {
                        Some(map) => {
                            let renumber = |old: Id| map.get(old as usize).map_or(old, |&n| n as Id);
                            into = into.map(renumber);
                            if let Some(drag) = self.drag.as_mut() {
                                drag.renumber(renumber);
                            }
                        }
                        None => {
                            self.call_off(&items, now);
                            self.changed();
                            return false;
                        }
                    }
                    let natural = lay(&self.list_items(list), None);
                    if let Some(drag) = self.drag.as_mut() {
                        for (rid, top) in natural.iter().filter(|(rid, _)| drag.riding.contains(rid)) {
                            drag.slides.insert(*rid, Slide::still(*top));
                        }
                        drag.retarget(&natural, now, SLIDE_SECONDS);
                        drag.phase = Phase::Dropping { since: now, from: at, into };
                    }
                    self.changed();
                    return false;
                }
                // the camera never goes into a group of rows
                if list == LayerList::Rows && self.camera_into_group(&moving, t.on) {
                    self.call_off(&items, now);
                    self.changed();
                    return false;
                }
                match self.move_entries(list, &moving, to) {
                    Err(group) => {
                        // a locked group: nothing moves, the alert asks to unlock it
                        self.locked_prompt = Some(group);
                        self.call_off(&items, now);
                    }
                    _ => {
                        // what rode along shows in its new place at once; the others are already
                        // going where the move puts them
                        let natural = lay(&self.list_items(list), None);
                        if let Some(drag) = self.drag.as_mut() {
                            for (rid, top) in natural.iter().filter(|(rid, _)| drag.riding.contains(rid)) {
                                drag.slides.insert(*rid, Slide::still(*top));
                            }
                            drag.retarget(&natural, now, SLIDE_SECONDS);
                            drag.phase = Phase::Dropping { since: now, from: at, into };
                        }
                    }
                }
                self.changed();
                false
            }
            Phase::Dragging { target: None } => {
                self.call_off(&items, now);
                false
            }
            _ => {
                self.drag = None;
                self.changed();
                false
            }
        }
    }

    /// The system took the press away: a drag is called off, a lifted row shrinks back.
    pub fn list_cancel(&mut self, now: f64) {
        let Some((items, _)) = self.live_drag() else { return };
        let Some(drag) = self.drag.as_mut() else { return };
        drag.advance(now);
        match drag.phase {
            Phase::Lifted { .. } => drag.phase = Phase::Settling { since: now },
            Phase::Swiping { offset, .. } => drag.phase = Phase::SwipeBack { since: now, from: offset },
            Phase::Dragging { .. } => self.call_off(&items, now),
            Phase::Holding | Phase::Failed => self.drag = None,
            _ => {}
        }
        self.changed();
    }

    /// The picture fades away drifting, and the rows go back to their places.
    fn call_off(&mut self, items: &[Item], now: f64) {
        let Some(drag) = self.drag.as_mut() else { return };
        let (dx, dy) = jitter(drag.pressed + now);
        drag.phase = Phase::Cancelling { since: now, from: drag.at, drift: Vec2::new(dx, dy) * CANCEL_DRIFT };
        drag.retarget(&lay(items, None), now, LIST_SECONDS);
        self.changed();
    }

    /// What the list being dragged in shows at time `now`; none once the drag is over.
    pub fn list_drag(&mut self, now: f64) -> Option<ListDragView> {
        let (items, index) = self.live_drag()?;
        let actions = self.drag.as_ref().map_or_else(Vec::new, |d| self.swipe_buttons(d.list, d.id));
        let drag = self.drag.as_mut()?;
        drag.advance(now);
        let natural = lay(&items, None);
        let tops: Vec<f32> = natural.iter().map(|(id, top)| drag.slides.get(id).map_or(*top, |s| s.at(now))).collect();
        let sliding = drag.slides.values().any(|s| !s.done(now));
        let held = items.get(index).map_or(0.0, |i| i.height);
        let folded = items.get(index).is_some_and(|i| i.id != drag.id);
        let (width, list, phase, pointer, lift) = (drag.width, drag.list, drag.phase, drag.at, drag.lift_time());
        let count = drag.moving.len() as u32;
        let swipe = match phase {
            Phase::Swiping { offset, .. } => offset,
            Phase::SwipeBack { since, from } => from * (1.0 - ease_in_out(progress(now, since, SWIPE_BACK_SECONDS))),
            _ => 0.0,
        };
        let preview = move |x: f32, y: f32, alpha: f32| DragPreview { x, y, width, height: held, alpha };
        // a group's members ride along hidden while it is dragged
        let riding: Vec<u32> = match phase {
            Phase::Dragging { .. } => {
                items.iter().enumerate().filter(|(_, i)| drag.riding.contains(&i.id)).map(|(k, _)| k as u32).collect()
            }
            _ => Vec::new(),
        };
        let (in_place, scale, preview, busy) = match phase {
            Phase::Holding => (true, 1.0, None, true),
            Phase::Failed | Phase::Swiping { .. } => (true, 1.0, None, false),
            Phase::SwipeBack { since, .. } => {
                if progress(now, since, SWIPE_BACK_SECONDS) >= 1.0 && !sliding {
                    self.drag = None;
                    return None;
                }
                (true, 1.0, None, true)
            }
            Phase::Lifted { .. } => {
                let t = progress(now, lift, ANIMATION_SECONDS);
                (true, 1.0 + (LIFT_SCALE - 1.0) * ease_in_out(t), None, t < 1.0)
            }
            Phase::Dragging { .. } => (false, 1.0, Some(preview(pointer.x, pointer.y, 1.0)), true),
            Phase::Settling { since } => {
                let t = progress(now, since, ANIMATION_SECONDS);
                if t >= 1.0 && !sliding {
                    self.drag = None;
                    return None;
                }
                (true, LIFT_SCALE - (LIFT_SCALE - 1.0) * ease_in_out(t), None, true)
            }
            Phase::Dropping { since, from, into } => {
                let t = progress(now, since, ANIMATION_SECONDS);
                if t >= 1.0 && !sliding {
                    self.drag = None;
                    return None;
                }
                let e = ease_in(t);
                let group = into.and_then(|g| natural.iter().zip(&items).find(|((id, _), _)| *id == g));
                let p = match group {
                    // into a group: shrinking to nothing at the middle of the group's row
                    Some(((_, top), item)) => {
                        let to = Vec2::new(width / 2.0, top + item.height / 2.0);
                        let at = from + (to - from) * e;
                        let k = 1.0 - e;
                        DragPreview { x: at.x, y: at.y, width: width * k, height: held * k, alpha: 1.0 }
                    }
                    None => {
                        let place = natural.get(index).map_or(0.0, |(_, top)| *top);
                        let to = Vec2::new(width / 2.0, place + held / 2.0);
                        let at = from + (to - from) * e;
                        preview(at.x, at.y, 1.0)
                    }
                };
                (folded, 1.0, Some(p), true)
            }
            Phase::Cancelling { since, from, drift } => {
                let t = progress(now, since, ANIMATION_SECONDS);
                if t >= 1.0 && !sliding {
                    self.drag = None;
                    return None;
                }
                let e = ease_in(t);
                let at = from + drift * e;
                (true, 1.0, Some(preview(at.x, at.y, 1.0 - e)), true)
            }
        };
        Some(ListDragView {
            list,
            index: index as u32,
            tops,
            riding,
            count,
            actions: if swipe < 0.0 { actions } else { Vec::new() },
            swipe,
            in_place,
            scale,
            preview,
            animating: busy || sliding,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tooncraft_engine::project::Project;

    /// An editor whose drawing has layers A (top) to D, B selected, and three rows, the middle one
    /// selected.
    fn editor() -> Editor {
        let mut p = Project::new("x", 16, 16, 24);
        let row2 = p.new_animation_layer("Layer 2");
        let row3 = p.new_animation_layer("Layer 3");
        let layers: Vec<_> = ["A", "B", "C", "D"].iter().map(|n| p.new_drawing_layer(n)).collect();
        let clip = &mut p.scenes[0];
        clip.layers.insert(0, row2);
        clip.layers.push(row3);
        clip.layers[1].drawings[0].layers = layers;
        let mut e = Editor::new(p);
        e.select_layer(1);
        e.select_drawing_layer(1);
        e
    }

    fn names(e: &Editor) -> Vec<String> {
        e.drawing_layers().into_iter().map(|l| l.name).collect()
    }

    fn rows(e: &Editor) -> Vec<String> {
        e.clip().map(|c| c.layers.iter().map(|r| r.name.clone()).collect()).unwrap_or_default()
    }

    const W: f32 = chrome::PANEL_WIDTH;
    const R: f32 = chrome::PANEL_ROW;

    /// Presses row `index` of `list` at its middle, holds it, lifts it and drags it to `y`, at
    /// `x` across; returns the time.
    fn drag_to(e: &mut Editor, list: LayerList, index: usize, x: f32, y: f32) -> f64 {
        let start = Vec2::new(W / 2.0, index as f32 * R + R / 2.0);
        assert!(e.list_press(list, index, start, W, 400.0, 0.0));
        e.list_move(start, 0.6);
        e.list_move(Vec2::new(x, y), 0.7);
        0.7
    }

    #[test]
    fn a_held_row_lifts_after_half_a_second_and_a_quick_press_is_a_tap() {
        let mut e = editor();
        let at = Vec2::new(100.0, 75.0);
        assert!(e.list_press(LayerList::DrawingLayers, 1, at, W, 400.0, 10.0));
        let v = e.list_drag(10.3).unwrap();
        assert!(v.in_place && v.animating && v.scale == 1.0 && v.preview.is_none());
        // lifted at 10.5, full size 0.2 s later
        assert!(e.list_drag(10.6).unwrap().scale > 1.0);
        let v = e.list_drag(10.8).unwrap();
        assert!((v.scale - LIFT_SCALE).abs() < 1e-4 && !v.animating);
        // let go without moving: no tap, it shrinks back over 0.2 s, nothing moved and no step
        assert!(!e.list_release(10.8));
        assert!(e.list_drag(10.9).unwrap().scale > 1.0);
        assert!(e.list_drag(11.1).is_none());
        assert_eq!(names(&e), ["A", "B", "C", "D"]);
        assert!(!e.can_undo());
        // a quick press is a tap; one that wanders off before the lift is neither
        assert!(e.list_press(LayerList::DrawingLayers, 1, at, W, 400.0, 20.0));
        e.list_move(at + Vec2::new(3.0, 3.0), 20.1);
        assert!(e.list_release(20.2));
        assert!(e.list_drag(20.2).is_none());
        assert!(e.list_press(LayerList::DrawingLayers, 1, at, W, 400.0, 30.0));
        assert!(!e.list_scrolling());
        e.list_move(at + Vec2::new(0.0, 12.0), 30.1);
        // (that one scrolls the list)
        assert!(e.list_scrolling());
        assert!(!e.list_release(30.7));
        assert!(!e.list_scrolling());
        // one moved level swipes its row instead
        assert!(e.list_press(LayerList::Rows, 0, at, W, 400.0, 35.0));
        e.list_move(at + Vec2::new(30.0, 0.0), 35.1);
        assert!(!e.list_scrolling());
        e.list_cancel(35.2);
        // a lifted row barely moved isn't dragged yet
        assert!(e.list_press(LayerList::DrawingLayers, 1, at, W, 400.0, 40.0));
        e.list_move(at, 40.6);
        e.list_move(at + Vec2::new(0.0, 3.0), 40.7);
        assert!(e.list_drag(40.7).unwrap().in_place);
        e.list_move(at + Vec2::new(0.0, 5.0), 40.8);
        let v = e.list_drag(40.8).unwrap();
        assert!(!v.in_place);
        assert_eq!(v.preview.map(|p| (p.x, p.y, p.height)), Some((at.x, at.y + 5.0, R)));
    }

    #[test]
    fn a_dragged_layer_lands_above_or_below_the_row_under_the_pointer() {
        // B (row 1) over C's lower half: below C
        let mut e = editor();
        let now = drag_to(&mut e, LayerList::DrawingLayers, 1, 100.0, 2.0 * R + 40.0);
        // the rows make room: A stays, C moves up into B's place, the gap after it, D stays (B's
        // own top is its place in the list, empty while its picture is dragged)
        let v = e.list_drag(now + 1.0).unwrap();
        assert_eq!(v.tops, [0.0, R, R, 3.0 * R]);
        assert!(!e.list_release(now + 1.0));
        assert_eq!(names(&e), ["A", "C", "B", "D"]);
        // the selection stays on B, and one undo puts it back
        assert_eq!(e.selected_drawing_layer(), 2);
        assert!(e.undo());
        assert_eq!(names(&e), ["A", "B", "C", "D"]);
        assert_eq!(e.selected_drawing_layer(), 1);
        assert!(e.redo());
        assert_eq!((names(&e), e.selected_drawing_layer()), (vec!["A".into(), "C".into(), "B".into(), "D".into()], 2));
        // A over D's upper half: above D, i.e. under B
        let mut e = editor();
        let now = drag_to(&mut e, LayerList::DrawingLayers, 0, 100.0, 3.0 * R + 10.0);
        assert!(!e.list_release(now));
        assert_eq!(names(&e), ["B", "C", "A", "D"]);
        assert_eq!(e.selected_drawing_layer(), 0);
        // D above the list: first; A below the list: last
        let mut e = editor();
        let now = drag_to(&mut e, LayerList::DrawingLayers, 3, 100.0, -30.0);
        e.list_release(now);
        assert_eq!(names(&e), ["D", "A", "B", "C"]);
        let mut e = editor();
        let now = drag_to(&mut e, LayerList::DrawingLayers, 0, 100.0, 450.0);
        e.list_release(now);
        assert_eq!(names(&e), ["B", "C", "D", "A"]);
    }

    #[test]
    fn a_drop_slides_into_place_and_a_drag_beside_the_list_is_called_off() {
        let mut e = editor();
        let now = drag_to(&mut e, LayerList::DrawingLayers, 1, 100.0, 2.0 * R + 40.0);
        e.list_release(now);
        // the picture goes from the pointer into its new place (row 2) and is gone after 0.2 s
        let v = e.list_drag(now).unwrap();
        assert_eq!((v.index, v.in_place), (2, false));
        assert_eq!(v.preview.map(|p| (p.x, p.y)), Some((100.0, 2.0 * R + 40.0)));
        let v = e.list_drag(now + 0.2).unwrap();
        assert_eq!(v.preview.map(|p| (p.x, p.y)), Some((W / 2.0, 2.0 * R + R / 2.0)));
        assert!(e.list_drag(now + 0.5).is_none());
        // beside the list: nowhere to land, the rows close up; let go, it fades away drifting
        let mut e = editor();
        let now = drag_to(&mut e, LayerList::DrawingLayers, 1, W + 20.0, 2.0 * R + 40.0);
        let v = e.list_drag(now + 1.0).unwrap();
        assert_eq!(v.tops[0], 0.0);
        assert_eq!(&v.tops[2..], [R, 2.0 * R]);
        assert!(!e.list_release(now + 1.0));
        let v = e.list_drag(now + 1.1).unwrap();
        let p = v.preview.unwrap();
        assert!(v.in_place && p.alpha < 1.0 && p.alpha > 0.0);
        assert!((p.x - (W + 20.0)).abs() <= CANCEL_DRIFT && (p.y - (2.0 * R + 40.0)).abs() <= CANCEL_DRIFT);
        assert!(e.list_drag(now + 1.5).is_none());
        assert_eq!(names(&e), ["A", "B", "C", "D"]);
        assert!(!e.can_undo());
        // dropped where it was: nothing moves, no step
        let mut e = editor();
        let now = drag_to(&mut e, LayerList::DrawingLayers, 1, 100.0, R + 10.0);
        e.list_release(now);
        assert_eq!(names(&e), ["A", "B", "C", "D"]);
        assert!(!e.can_undo());
    }

    #[test]
    fn rows_move_with_their_drawings_and_never_under_the_paper() {
        let mut e = editor();
        // the paper's row can't be held
        assert!(!e.list_press(LayerList::Rows, 3, Vec2::new(10.0, 160.0), 220.0, 400.0, 0.0));
        // the top row over the paper's row: lands last, above the paper
        let now = drag_to(&mut e, LayerList::Rows, 0, 100.0, 3.0 * chrome::TIMELINE_ROW + 30.0);
        e.list_release(now);
        assert_eq!(rows(&e), ["Layer 1", "Layer 3", "Layer 2"]);
        // the selected row is still the one holding the drawing with A to D
        assert_eq!(e.selected_layer(), 0);
        assert_eq!(names(&e), ["A", "B", "C", "D"]);
        assert!(e.undo());
        assert_eq!((rows(&e), e.selected_layer()), (vec!["Layer 2".into(), "Layer 1".into(), "Layer 3".into()], 1));
    }

    #[test]
    fn a_drag_ends_when_its_row_goes() {
        let mut e = editor();
        let now = drag_to(&mut e, LayerList::DrawingLayers, 0, 100.0, 120.0);
        assert!(e.delete_drawing_layer(0));
        assert!(e.list_drag(now).is_none());
        assert!(!e.list_release(now));
        assert_eq!(names(&e), ["B", "C", "D"]);
    }

    #[test]
    fn the_timing_curves_run_from_nothing_to_all() {
        for f in [ease_in_out, ease_in] {
            assert!(f(0.0).abs() < 1e-4 && (f(1.0) - 1.0).abs() < 1e-4);
            assert!(f(0.25) < f(0.5) && f(0.5) < f(0.75));
        }
        assert!((ease_in_out(0.5) - 0.5).abs() < 1e-3);
        assert!(ease_in(0.5) < 0.5);
        let (a, b) = jitter(12.5);
        assert!((-1.0..=1.0).contains(&a) && (-1.0..=1.0).contains(&b) && (a, b) == jitter(12.5));
    }
    #[test]
    fn a_level_press_swipes_its_row_in_and_a_selected_row_drags_the_others_along() {
        let mut e = editor();
        let list = LayerList::DrawingLayers;
        // C swiped right: it follows the pointer, dragging behind past the strip, and joins B
        let at = Vec2::new(100.0, 2.5 * R);
        assert!(e.list_press(list, 2, at, W, 400.0, 10.0));
        e.list_move(at + Vec2::new(12.0, 1.0), 10.1);
        assert_eq!(e.list_drag(10.1).map(|v| v.swipe), Some(12.0));
        e.list_move(at + Vec2::new(150.0, 2.0), 10.2);
        let far = e.list_drag(10.2).map_or(0.0, |v| v.swipe);
        assert!(far > SWIPE_STRIP && far < 100.0, "{far}");
        assert!(!e.list_release(10.3));
        assert!(e.drawing_layers().get(2).is_some_and(|l| l.secondary));
        // it slides back, then the press is over
        assert!(e.list_drag(10.35).is_some_and(|v| v.swipe > 0.0 && v.swipe < far));
        assert!(e.list_drag(10.6).is_none());
        // a press going up and down isn't a swipe; nor is one turning so in its first moves
        assert!(e.list_press(list, 3, Vec2::new(100.0, 3.5 * R), W, 400.0, 20.0));
        e.list_move(Vec2::new(108.0, 3.5 * R + 8.0), 20.1);
        assert!(e.list_drag(20.1).is_some_and(|v| v.swipe == 0.0));
        assert!(!e.list_release(20.2));
        assert!(!e.drawing_layers().get(3).is_some_and(|l| l.secondary));
        assert!(e.list_press(list, 3, Vec2::new(100.0, 3.5 * R), W, 400.0, 30.0));
        e.list_move(Vec2::new(112.0, 3.5 * R), 30.1);
        e.list_move(Vec2::new(115.0, 3.5 * R + 20.0), 30.15);
        assert!(!e.list_release(30.2));
        assert!(!e.drawing_layers().get(3).is_some_and(|l| l.secondary));
        // B (selected) held and dragged below D: C goes along, its place closed, the count two
        let now = drag_to(&mut e, list, 1, 100.0, 2.0 * R + 40.0);
        let v = e.list_drag(now).unwrap();
        assert_eq!((v.count, v.riding.clone()), (2, vec![2]));
        assert!(!e.list_release(now));
        assert_eq!(names(&e), ["A", "D", "B", "C"]);
        assert_eq!(e.selected_drawing_layer(), 2);
        assert!(e.drawing_layers().get(3).is_some_and(|l| l.secondary));
        // a row not selected drags alone
        let now = drag_to(&mut e, list, 0, 100.0, 450.0);
        assert_eq!(e.list_drag(now).map(|v| v.count), Some(1));
        e.list_release(now);
        assert_eq!(names(&e), ["D", "B", "C", "A"]);
    }
}
