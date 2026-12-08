//! Gradient fills in the colour picker: only a path layer's stroke and fill take them (the colour
//! button while it is bound to a path layer, and the layer's Fill and Stroke wells). The picker's
//! Solid / Linear / Radial buttons switch what the slot holds: Linear or Radial always makes a new
//! gradient from the colour being edited to opaque black across the path's bounds (a linear one
//! corner to corner, a radial one from the middle to a corner), Solid keeps the colour being
//! edited. While the slot holds a gradient the picker's colour controls edit its selected stop;
//! the gradient slider under the swatches shows the stops (a tap on the track puts one in, a middle
//! stop drags along it or, tapped again, offers Delete; the end stops stay), and while the picker
//! is open the canvas shows a handle for every stop along the gradient's line: the first and last
//! move its start and end, the middle ones slide along it, a tap on the line puts in a stop.

use tooncraft_engine::colour::Rgba;
use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::keyframes::KeyValue;
use tooncraft_engine::palette::Swatch;
use tooncraft_engine::project::Id;
use tooncraft_engine::vector::gradient::{Gradient, GradientKind};
use tooncraft_engine::vector::path::FLATNESS;
use tooncraft_engine::vector::{Paint, path_layer};

use super::effects::Well;
use super::{Bound, Editor, Tool};

/// What a picker's colour is: one colour, or a linear or radial gradient.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ColourKind {
    Solid,
    Linear,
    Radial,
}

/// A gradient's stop as the picker shows it: its colour (`0xRRGGBB`), alpha and place (0 … 1).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct GradientStopView {
    pub colour: u32,
    pub alpha: f32,
    pub at: f32,
}

/// What the colour the picker edits holds when it can hold a gradient: its kind, its stops (none
/// for a solid colour) and the stop selected.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ColourFill {
    pub kind: ColourKind,
    pub stops: Vec<GradientStopView>,
    pub selected: u32,
}

/// The gradient slider: its height, the track's height (corners half of it), a stop's handle and
/// how far in from each end a handle's middle goes; the Solid / Linear / Radial buttons (round,
/// this wide, this far apart, from the popover's top and right).
pub const GRADIENT_SLIDER_HEIGHT: f32 = 26.0;
pub const GRADIENT_TRACK: f32 = 12.0;
pub const GRADIENT_HANDLE: f32 = 20.0;
pub const GRADIENT_INSET: f32 = 10.0;
pub const KIND_BUTTON: f32 = 30.0;
pub const KIND_PITCH: f32 = 40.0;
pub const KIND_TOP: f32 = 15.0;
pub const KIND_RIGHT: f32 = 10.0;
/// The canvas gizmo: a handle's box and the room round it a press finds it in, the line's two
/// widths (the wider one grey under the white), the discs' scale (selected or not) and greys.
pub const GIZMO_HANDLE: f32 = 16.0;
pub const GIZMO_PADDING: f32 = 16.0;
pub const GIZMO_LINE_UNDER: f32 = 6.0;
pub const GIZMO_LINE: f32 = 4.0;
pub const GIZMO_SCALE: f32 = 1.1;
pub const GIZMO_SCALE_SELECTED: f32 = 1.2;
pub const GIZMO_GREY: f32 = 0.8;
/// The share of the outer disc the stop's own colour fills (**guess**: the reference draws
/// pictures of its own).
pub const GIZMO_INNER: f32 = 0.7;

/// The gradient slider's look, for an interface that can't read constants.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct GradientLooks {
    pub slider_height: f32,
    pub track: f32,
    pub handle: f32,
    pub inset: f32,
    pub kind_button: f32,
    pub kind_pitch: f32,
    pub kind_top: f32,
    pub kind_right: f32,
    pub gizmo_handle: f32,
    pub gizmo_line_under: f32,
    pub gizmo_line: f32,
    pub gizmo_scale: f32,
    pub gizmo_scale_selected: f32,
    pub gizmo_grey: f32,
    pub gizmo_inner: f32,
}

#[uniffi::export]
pub fn gradient_looks() -> GradientLooks {
    GradientLooks {
        slider_height: GRADIENT_SLIDER_HEIGHT,
        track: GRADIENT_TRACK,
        handle: GRADIENT_HANDLE,
        inset: GRADIENT_INSET,
        kind_button: KIND_BUTTON,
        kind_pitch: KIND_PITCH,
        kind_top: KIND_TOP,
        kind_right: KIND_RIGHT,
        gizmo_handle: GIZMO_HANDLE,
        gizmo_line_under: GIZMO_LINE_UNDER,
        gizmo_line: GIZMO_LINE,
        gizmo_scale: GIZMO_SCALE,
        gizmo_scale_selected: GIZMO_SCALE_SELECTED,
        gizmo_grey: GIZMO_GREY,
        gizmo_inner: GIZMO_INNER,
    }
}

/// Where a stop at place `at` has its handle's middle on a slider `width` wide.
#[uniffi::export]
pub fn gradient_stop_x(width: f32, at: f32) -> f32 {
    let at = if at.is_finite() { at.clamp(0.0, 1.0) } else { 0.0 };
    GRADIENT_INSET + (width - 2.0 * GRADIENT_INSET).max(0.0) * at
}

/// The place (0 … 1) a press `x` across a slider `width` wide stands for.
#[uniffi::export]
pub fn gradient_slider_place(width: f32, x: f32) -> f32 {
    let span = (width - 2.0 * GRADIENT_INSET).max(1e-6);
    if x.is_finite() { ((x - GRADIENT_INSET) / span).clamp(0.0, 1.0) } else { 0.0 }
}

/// A path layer's stroke or fill: the slot the picker edits when it can hold a gradient.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PaintSlot {
    pub id: Id,
    pub stroke: bool,
}

/// A stop's handle on the canvas: its middle (interface units), colour, alpha, whether selected.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct GradientHandle {
    pub x: f32,
    pub y: f32,
    pub colour: u32,
    pub alpha: f32,
    pub selected: bool,
}

/// The canvas gizmo while the picker shows a gradient: the line from the first handle to the last
/// and a handle for every stop.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GradientGizmo {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub handles: Vec<GradientHandle>,
}

/// What a press on the gizmo took: a stop's handle, or the line.
#[derive(Clone, Copy, Debug, PartialEq)]
enum GizmoOn {
    Handle(usize),
    Line,
}

/// A press on the gizmo: what it took, where it went down (interface units), whether it moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GizmoPress {
    on: GizmoOn,
    start: Vec2,
    moved: bool,
}

/// What a paint is.
fn kind_of(p: &Paint) -> ColourKind {
    match p.gradient().map(|g| g.kind) {
        Some(GradientKind::Linear) => ColourKind::Linear,
        Some(GradientKind::Radial) => ColourKind::Radial,
        None => ColourKind::Solid,
    }
}

fn stop_view(colour: Rgba, at: f32) -> GradientStopView {
    GradientStopView { colour: colour.rgb_hex(), alpha: colour.a.clamp(0.0, 1.0), at }
}

/// Stops as the interfaces show them.
pub(crate) fn stop_views(stops: &[tooncraft_engine::vector::gradient::Stop]) -> Vec<GradientStopView> {
    stops.iter().map(|s| stop_view(s.colour, s.at)).collect()
}

/// The share of the way from `a` to `b` point `p` stands for: its distance from `a` over the sum
/// of its distances from both.
fn distance_share(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let (d1, d2) = ((p - a).length(), (p - b).length());
    if d1 + d2 > 0.0 { (d1 / (d1 + d2)).clamp(0.0, 1.0) } else { 0.0 }
}

/// How far `p` is from the segment from `a` to `b`.
fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let d = b - a;
    let len2 = d.x * d.x + d.y * d.y;
    let t = if len2 > 0.0 { (((p - a).x * d.x + (p - a).y * d.y) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + d * t)).length()
}

impl Editor {
    /// The slot the picker edits when it can hold a gradient: a path layer's Fill or Stroke well,
    /// or the front slot of the colour button bound to a path layer.
    pub(crate) fn gradient_slot(&self) -> Option<PaintSlot> {
        match self.colour_target {
            Some((Well::Path { id, stroke }, _)) => Some(PaintSlot { id, stroke }),
            Some(_) => None,
            None => match self.colour_bound()? {
                Bound::Path { id, fill_first } => Some(PaintSlot { id, stroke: !fill_first }),
                Bound::Text(_) => None,
            },
        }
    }

    /// A path layer's fill or (`stroke`) stroke at the current frame.
    pub(crate) fn path_paint(&self, id: Id, stroke: bool) -> Option<Paint> {
        let l = self.current_drawing()?.layers.iter().find(|l| l.id == id)?;
        let channel = if stroke { path_layer::STROKE } else { path_layer::FILL };
        if let Some(KeyValue::Other(v)) =
            l.path.as_ref()?.value_at(&l.keyframes, channel, self.local_frame().unwrap_or(0))
        {
            return Some(Paint::read(Some(&v)));
        }
        let shape = &l.path.as_ref()?.shape;
        Some(if stroke { shape.stroke.clone() } else { shape.fill.clone() })
    }

    /// The gradient a path layer's fill or stroke holds now, if it holds one.
    pub(crate) fn path_gradient(&self, id: Id, stroke: bool) -> Option<Gradient> {
        self.path_paint(id, stroke)?.gradient()
    }

    /// The selected stop of a gradient of `count` stops.
    pub(crate) fn gradient_stop_of(&self, count: usize) -> usize {
        self.gradient_stop.min(count.saturating_sub(1))
    }

    /// The slot and the gradient it holds, if it holds one.
    pub(super) fn slot_gradient(&self) -> Option<(PaintSlot, Gradient)> {
        let s = self.gradient_slot()?;
        Some((s, self.path_gradient(s.id, s.stroke)?))
    }

    /// Sets the slot's paint as one undo step of its own.
    fn set_slot_paint_once(&mut self, s: PaintSlot, p: Paint) -> bool {
        self.merging = None;
        let done = self.set_path_paint(s.id, s.stroke, p);
        self.merging = None;
        done
    }

    /// What the colour the picker edits holds, when it can hold a gradient (none: it can't).
    pub fn colour_fill(&self) -> Option<ColourFill> {
        let s = self.gradient_slot()?;
        let paint = self.path_paint(s.id, s.stroke).unwrap_or_default();
        let kind = kind_of(&paint);
        let (stops, selected) = match paint.gradient() {
            Some(g) => {
                let stops = g.stops.iter().map(|st| stop_view(st.colour, st.at)).collect();
                (stops, self.gradient_stop_of(g.stops.len()) as u32)
            }
            None => (Vec::new(), 0),
        };
        Some(ColourFill { kind, stops, selected })
    }

    /// The bounds of path layer `id`'s path now (its own space): origin and size; a square of 1000
    /// from the corner when it has none.
    fn path_rect(&self, id: Id) -> (Vec2, Vec2) {
        let local = self.local_frame().unwrap_or(0);
        let points: Vec<Vec2> = self
            .current_drawing()
            .and_then(|d| d.layers.iter().find(|l| l.id == id))
            .and_then(|l| Some(l.path.as_ref()?.shape_at(&l.keyframes, local)))
            .map(|shape| shape.subpaths.iter().flat_map(|s| s.flatten(FLATNESS)).filter(|p| p.is_finite()).collect())
            .unwrap_or_default();
        let Some(first) = points.first() else { return (Vec2::ZERO, Vec2::new(1000.0, 1000.0)) };
        let (mut lo, mut hi) = (*first, *first);
        for p in &points {
            lo = Vec2::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Vec2::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        (lo, hi - lo)
    }

    /// The picker's Solid / Linear / Radial: Linear or Radial makes a new gradient from the colour
    /// being edited to opaque black across the path's bounds, Solid keeps the colour being edited;
    /// the kind shown already does nothing. One undo step.
    pub fn set_colour_kind(&mut self, kind: ColourKind) -> bool {
        let Some(s) = self.gradient_slot() else { return false };
        let paint = self.path_paint(s.id, s.stroke).unwrap_or_default();
        if kind_of(&paint) == kind {
            return false;
        }
        let editing = self.colour();
        let next = match kind {
            ColourKind::Solid => Paint::Colour(editing),
            ColourKind::Linear | ColourKind::Radial => {
                let (origin, size) = self.path_rect(s.id);
                let k = if kind == ColourKind::Radial { GradientKind::Radial } else { GradientKind::Linear };
                Paint::of_gradient(&Gradient::new(k, editing, origin, size))
            }
        };
        self.set_slot_paint_once(s, next)
    }

    /// A palette's or the recent colours' swatch tapped: a colour becomes the colour (the selected
    /// stop's, while the picker shows a gradient); a gradient's stops go into the slot when it
    /// takes gradients (in place of the stops of the gradient it holds, its kind and line kept;
    /// else as a new linear gradient across the path's bounds, one undo step), else its first
    /// stop's colour becomes the colour.
    pub fn take_swatch(&mut self, swatch: &Swatch) {
        if swatch.is_gradient()
            && let Some(s) = self.gradient_slot()
        {
            let paint = self.path_paint(s.id, s.stroke).unwrap_or_default();
            let g = match paint.gradient() {
                Some(g) => Gradient { stops: swatch.stops().to_vec(), ..g },
                None => {
                    let (origin, size) = self.path_rect(s.id);
                    Gradient {
                        kind: GradientKind::Linear,
                        stops: swatch.stops().to_vec(),
                        start: origin,
                        end: origin + size,
                    }
                }
            };
            self.set_slot_paint_once(s, Paint::of_gradient(&g));
            self.changed();
            return;
        }
        // the brush's colour is opaque; a well keeps its own alpha
        self.set_colour(swatch.colour.with_alpha(1.0));
    }

    /// Selects stop `i` of the slot's gradient (the picker then edits its colour).
    pub fn select_gradient_stop(&mut self, i: usize) {
        if self.slot_gradient().is_some_and(|(_, g)| i < g.stops.len()) && self.gradient_stop != i {
            self.gradient_stop = i;
            self.changed();
        }
    }

    /// A tap on stop `i`'s handle (the slider's or the canvas's): selects it; a middle stop tapped
    /// while selected has its Delete due (true).
    pub fn tap_gradient_stop(&mut self, i: usize) -> bool {
        let Some((_, g)) = self.slot_gradient() else { return false };
        if i >= g.stops.len() {
            return false;
        }
        let due = self.gradient_stop_of(g.stops.len()) == i && g.is_middle(i);
        self.select_gradient_stop(i);
        due
    }

    /// Puts a stop in at place `t` (its colour the stops round it mixed), selected. One undo step.
    pub fn add_gradient_stop(&mut self, t: f32) -> bool {
        let Some((s, mut g)) = self.slot_gradient() else { return false };
        let i = g.add_stop(t);
        self.gradient_stop = i;
        self.set_slot_paint_once(s, Paint::of_gradient(&g))
    }

    /// Drags middle stop `i` to place `t` (a drag's moves make one undo step): where it is now
    /// among the stops (they keep in order of place), selected; the end stops don't move.
    pub fn move_gradient_stop(&mut self, i: usize, t: f32) -> usize {
        let Some((s, mut g)) = self.slot_gradient() else { return i };
        if !g.is_middle(i) {
            return i;
        }
        let at = g.move_stop(i, t);
        self.gradient_stop = at;
        self.set_path_paint(s.id, s.stroke, Paint::of_gradient(&g));
        at
    }

    /// Deletes middle stop `i` (the selection kept in range). One undo step.
    pub fn delete_gradient_stop(&mut self, i: usize) -> bool {
        let Some((s, mut g)) = self.slot_gradient() else { return false };
        if !g.delete_stop(i) {
            return false;
        }
        self.gradient_stop = self.gradient_stop_of(g.stops.len());
        self.set_slot_paint_once(s, Paint::of_gradient(&g))
    }

    /// The interface says whether the colour picker is open (the gizmo shows only then).
    pub fn set_colour_picker_open(&mut self, open: bool) {
        if self.picker_open != open {
            self.picker_open = open;
            if !open {
                self.gradient_press = None;
                self.gradient_delete = None;
            }
            self.changed();
        }
    }

    /// Path layer `id`'s own space to the screen (pixels), and back.
    fn path_to_screen(&self, id: Id) -> Option<(Affine, Affine)> {
        let i = self.current_drawing()?.layers.iter().position(|l| l.id == id)?;
        let to = self.drawing_layer_world(i)?.then(self.view.to_screen());
        Some((to, to.inverse()?))
    }

    /// Whether the gradient tool stands in for the tool in hand: the colour picker open on a
    /// gradient (not with the pipette, not while playing). The tool bar then shows no tool
    /// chosen and the top bar no options, and the tool's own handles (the path tool's points, the
    /// transform tool's box) don't show; the tool comes back as the picker turns to Solid or
    /// closes.
    pub fn gradient_tool_on(&self) -> bool {
        self.picker_open && self.tool != Tool::Pipette && !self.playing() && self.slot_gradient().is_some()
    }

    /// Where the gizmo's handles are (screen pixels), with the slot and its gradient.
    fn gizmo_places(&self) -> Option<(PaintSlot, Gradient, Vec<Vec2>, Affine)> {
        if !self.gradient_tool_on() {
            return None;
        }
        let (s, g) = self.slot_gradient()?;
        let (to, back) = self.path_to_screen(s.id)?;
        let d = g.end - g.start;
        let places = g.stops.iter().map(|st| to.apply(g.start + d * st.at)).collect();
        Some((s, g, places, back))
    }

    /// The canvas gizmo while the picker is open on a gradient: the line and a handle a stop.
    pub fn gradient_gizmo(&self) -> Option<GradientGizmo> {
        let (_, g, places, _) = self.gizmo_places()?;
        let density = self.viewport.density.max(1e-3);
        let selected = self.gradient_stop_of(g.stops.len());
        let handles: Vec<GradientHandle> = places
            .iter()
            .zip(&g.stops)
            .enumerate()
            .map(|(i, (p, st))| GradientHandle {
                x: p.x / density,
                y: p.y / density,
                colour: st.colour.rgb_hex(),
                alpha: st.colour.a.clamp(0.0, 1.0),
                selected: i == selected,
            })
            .collect();
        let (first, last) = (handles.first()?, handles.last()?);
        Some(GradientGizmo { x0: first.x, y0: first.y, x1: last.x, y1: last.y, handles })
    }

    /// A press goes down at `at` (interface units): true when the gizmo takes it (a handle, the
    /// nearest within its box and the room round it, or the line).
    pub fn gradient_press(&mut self, at: Vec2) -> bool {
        let Some(gizmo) = self.gradient_gizmo() else { return false };
        let reach = (GIZMO_HANDLE / 2.0 + GIZMO_PADDING) * self.touch_growth();
        let near = gizmo
            .handles
            .iter()
            .enumerate()
            .map(|(i, h)| (i, (Vec2::new(h.x, h.y) - at).length(), Vec2::new(h.x, h.y) - at))
            .filter(|(_, _, d)| d.x.abs() <= reach && d.y.abs() <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, ..)| i);
        let on = match near {
            Some(i) => GizmoOn::Handle(i),
            None => {
                let (a, b) = (Vec2::new(gizmo.x0, gizmo.y0), Vec2::new(gizmo.x1, gizmo.y1));
                if gizmo.handles.len() < 2 || segment_distance(at, a, b) > GIZMO_HANDLE + GIZMO_PADDING {
                    return false;
                }
                GizmoOn::Line
            }
        };
        self.gradient_press = Some(GizmoPress { on, start: at, moved: false });
        true
    }

    /// The gizmo's press moves to `at`: a handle dragged (the first moves the start, the last the
    /// end, a middle one slides by its distances from the two); a drag's moves make one undo step.
    pub fn gradient_move(&mut self, at: Vec2) {
        let Some(mut press) = self.gradient_press else { return };
        if !press.moved && (at - press.start).length() <= super::reorder::HOLD_SLOP {
            return;
        }
        press.moved = true;
        let GizmoOn::Handle(i) = press.on else {
            self.gradient_press = Some(press);
            return;
        };
        let Some((s, mut g, places, back)) = self.gizmo_places() else { return };
        let density = self.viewport.density.max(1e-3);
        let screen = at * density;
        let last = g.stops.len().saturating_sub(1);
        let mut held = i;
        if i == 0 {
            g.start = back.apply(screen);
        } else if i == last {
            g.end = back.apply(screen);
        } else if let (Some(a), Some(b)) = (places.first(), places.last()) {
            held = g.move_stop(i, distance_share(screen, *a, *b));
        }
        press.on = GizmoOn::Handle(held);
        self.gradient_press = Some(press);
        self.gradient_stop = held;
        self.set_path_paint(s.id, s.stroke, Paint::of_gradient(&g));
    }

    /// The gizmo's press is let go: a tap on a handle selects it (on the selected middle stop: its
    /// Delete due, the stop given), a tap on the line puts a stop in there.
    pub fn gradient_release(&mut self) -> Option<u32> {
        let press = self.gradient_press.take()?;
        if press.moved {
            self.merging = None;
            return None;
        }
        match press.on {
            GizmoOn::Handle(i) => self.tap_gradient_stop(i).then_some(i as u32),
            GizmoOn::Line => {
                let gizmo = self.gradient_gizmo()?;
                let (a, b) = (Vec2::new(gizmo.x0, gizmo.y0), Vec2::new(gizmo.x1, gizmo.y1));
                self.add_gradient_stop(distance_share(press.start, a, b));
                None
            }
        }
    }

    /// The system took the gizmo's press.
    pub fn gradient_cancel(&mut self) {
        if self.gradient_press.take().is_some() {
            self.merging = None;
        }
    }

    /// Whether a press on the gizmo is being followed.
    pub fn gradient_pressed(&self) -> bool {
        self.gradient_press.is_some()
    }

    /// The stop whose Delete a press the canvas handed the gizmo made due (a tap on the selected
    /// middle handle while the picker floats), taken: the interface offers it.
    pub fn take_gradient_delete(&mut self) -> Option<u32> {
        self.gradient_delete.take()
    }

    /// The colours a well shows for the slot that holds a gradient (its stops' colours with their
    /// alpha, drawn evenly spaced): none for a solid colour. `front`: the colour button's front
    /// slot.
    pub fn well_gradient(&self, front: bool) -> Vec<GradientStopView> {
        let slot = match (self.colour_target, self.colour_bound()) {
            (Some((Well::Path { id, stroke }, _)), _) if front => Some((id, stroke)),
            (None, Some(Bound::Path { id, fill_first })) => Some((id, front != fill_first)),
            _ => None,
        };
        slot.and_then(|(id, stroke)| self.path_gradient(id, stroke)).map(|g| stop_views(&g.stops)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
