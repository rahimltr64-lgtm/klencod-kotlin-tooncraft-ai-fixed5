//! The crop tool, taken up from Settings › Info's Crop: a rectangle in whole pixels over the open
//! clip's canvas (all of it to start), changed by dragging it or its handles or by typing its
//! numbers in the Properties panel's Crop card, then Apply Crop makes it the canvas.
//!
//! The rectangle's handles: four corners (24 points square) and the sides' middles (24 by 8 along
//! their side), the sides' hidden while the rectangle's shorter side is under 40 points on the
//! screen, every handle's touch area 12 points larger from 50 points up. A press on a handle or in
//! the rectangle is the tool's (anywhere else it does nothing): in the rectangle it moves it (its
//! size kept), on a handle it moves that corner or side, the opposite one staying, each side
//! 1 … 4096 pixels (past the opposite side it stays a pixel wide). With snapping on, moved sides
//! snap to the canvas's sides and the rectangle's own as the drag began. The canvas doesn't turn
//! while cropping. Each drag and each number typed is a step undone and redone while cropping;
//! taking up another tool drops the rectangle and its steps.
//!
//! Apply Crop (when the rectangle isn't the whole canvas): an open scene crops every scene and the
//! project's canvas, an open symbol clip that clip alone (see `tooncraft_engine::crop`); one undo
//! step; the content stays where it was on the screen; the brush is taken up again.

use crate::editor::Step;
use tooncraft_engine::crop::{self, MOST_SIDE, Window};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::view::View;

use super::camera::FieldInfo;
use super::effects::{EffectCard, EffectControl, EffectRow, EffectRowKind, button};
use super::transform::{GizmoLine, GizmoPoint, SNAP_DISTANCE};
use super::{Editor, Tool};

/// The handles' places on the rectangle (across, down): the corners clockwise from the top left,
/// then the sides' middles: top, right, bottom, left.
const HANDLES: [(f32, f32); 8] =
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)];
/// A corner handle's side, and a side handle's length and thickness (points).
pub const CORNER: f32 = 24.0;
pub const SIDE_LONG: f32 = 24.0;
pub const SIDE_SHORT: f32 = 8.0;
/// The rectangle's shorter side on the screen below which the side handles hide, and from which
/// the handles' touch areas grow by [`HIT_PADDING`] (points).
const SIDES_FROM: f32 = 40.0;
const BIG_HITS_FROM: f32 = 50.0;
const HIT_PADDING: f32 = 12.0;
/// The size label shown while a handle is dragged: its box (centred across the screen, from its
/// top), corners and text size (points).
pub const LABEL_WIDTH: f32 = 90.0;
pub const LABEL_HEIGHT: f32 = 40.0;
pub const LABEL_TOP: f32 = 54.0;
pub const LABEL_RADIUS: f32 = 10.0;
pub const LABEL_SIZE: f32 = 18.0;
/// The part of the rectangle past the canvas shows in white at this alpha.
pub const SHADE: f32 = 0.4;

/// What a press on the crop tool holds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    Move,
    Handle(usize),
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    grab: Grab,
    /// The rectangle as the press found it.
    start: Window,
    /// Where the press went down, and the handle's place then (canvas pixels).
    pressed: Vec2,
    handle: Vec2,
}

/// The crop tool while it is in hand.
#[derive(Clone, Debug)]
pub(super) struct CropSession {
    pub(super) window: Window,
    undo: Vec<Window>,
    redo: Vec<Window>,
    drag: Option<Drag>,
    guides: Vec<GizmoLine>,
}

/// A handle as drawn: its middle, its size across and down (interface units), and whether it is a
/// corner's.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct CropHandle {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub corner: bool,
}

/// The size label: its text ("640 x 480px") and its box (interface units).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct CropLabel {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub size: f32,
}

/// What the crop tool shows over the canvas, in interface units from the screen's top left: the
/// rectangle's corners (top left, top right, bottom right, bottom left), the parts of it past the
/// canvas (four corners each) in white at `shade` alpha, its handles, snapping guides, and the
/// size label while a handle is dragged.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct CropGizmo {
    pub corners: Vec<GizmoPoint>,
    pub past_canvas: Vec<Vec<GizmoPoint>>,
    pub shade: f32,
    pub handles: Vec<CropHandle>,
    pub guides: Vec<GizmoLine>,
    pub label: Option<CropLabel>,
}

/// Whether `control` is one of the Crop card's.
pub(super) fn is_crop_control(control: EffectControl) -> bool {
    matches!(
        control,
        EffectControl::CropX
            | EffectControl::CropY
            | EffectControl::CropWidth
            | EffectControl::CropHeight
            | EffectControl::CropReset
            | EffectControl::CropApply
    )
}

/// The size label's text.
pub fn size_text(w: Window) -> String {
    format!("{} x {}px", w.width, w.height)
}

/// The rectangles of `w` outside canvas `size` (each `[x0, y0, x1, y1]`).
fn past_canvas(w: Window, (cw, ch): (u32, u32)) -> Vec<[f32; 4]> {
    let (x0, y0) = (w.x as f32, w.y as f32);
    let (x1, y1) = (x0 + w.width as f32, y0 + w.height as f32);
    let (cw, ch) = (cw as f32, ch as f32);
    let mut out = Vec::new();
    // above and below the canvas, across the whole rectangle; then left and right of it between
    if y0 < 0.0 {
        out.push([x0, y0, x1, y1.min(0.0)]);
    }
    if y1 > ch {
        out.push([x0, y0.max(ch), x1, y1]);
    }
    let (my0, my1) = (y0.max(0.0), y1.min(ch));
    if my1 > my0 {
        if x0 < 0.0 {
            out.push([x0, my0, x1.min(0.0), my1]);
        }
        if x1 > cw {
            out.push([x0.max(cw), my0, x1, my1]);
        }
    }
    out.retain(|r| r[2] > r[0] && r[3] > r[1]);
    out
}

impl Editor {
    /// Takes up the crop tool (Settings › Info's Crop): the rectangle over the whole canvas, the
    /// canvas fitted again if it was turned (it doesn't turn while cropping).
    pub fn start_crop(&mut self) {
        self.cancel_stroke();
        self.drop_lift();
        self.text_edit = None;
        self.liquify_finish();
        let whole = Window::whole(self.canvas_size());
        self.crop =
            Some(CropSession { window: whole, undo: Vec::new(), redo: Vec::new(), drag: None, guides: Vec::new() });
        if self.view.rotation().abs() > 1e-4 {
            self.fit();
        }
        self.changed();
    }

    /// Whether the crop tool is in hand.
    pub fn cropping(&self) -> bool {
        self.crop.is_some()
    }

    /// The crop tool's rectangle, while it is in hand.
    pub fn crop_window(&self) -> Option<Window> {
        self.crop.as_ref().map(|c| c.window)
    }

    /// Puts the crop tool down (another tool taken up): its rectangle and steps go.
    pub(super) fn end_crop(&mut self) {
        if self.crop.take().is_some() {
            self.changed();
        }
    }

    /// Sets the rectangle (each side kept to 1 … 4096), a step of its own when `step`.
    pub fn set_crop(&mut self, w: Window, step: bool) -> bool {
        let Some(c) = self.crop.as_mut() else { return false };
        let w = w.clamped();
        if w == c.window {
            return false;
        }
        if step {
            c.undo.push(c.window);
            c.redo.clear();
        }
        c.window = w;
        self.changed();
        true
    }

    /// Undoes the crop tool's last step, while it has one.
    pub(super) fn crop_undo(&mut self) -> bool {
        let Some(c) = self.crop.as_mut() else { return false };
        let Some(w) = c.undo.pop() else { return false };
        c.redo.push(c.window);
        c.window = w;
        self.changed();
        true
    }

    pub(super) fn crop_redo(&mut self) -> bool {
        let Some(c) = self.crop.as_mut() else { return false };
        let Some(w) = c.redo.pop() else { return false };
        c.undo.push(c.window);
        c.window = w;
        self.changed();
        true
    }

    pub(super) fn crop_can_undo(&self) -> bool {
        self.crop.as_ref().is_some_and(|c| !c.undo.is_empty())
    }

    pub(super) fn crop_can_redo(&self) -> bool {
        self.crop.as_ref().is_some_and(|c| !c.redo.is_empty())
    }

    /// The canvas point at screen point `p` (pixels) and back.
    fn canvas_at(&self, p: Vec2) -> Option<Vec2> {
        self.view.screen_to_canvas(p)
    }

    fn crop_screen(view: &View, p: Vec2) -> Vec2 {
        view.to_screen().apply(p)
    }

    /// A handle's place on the canvas.
    fn handle_at(w: Window, k: usize) -> Vec2 {
        let (hx, hy) = HANDLES.get(k).copied().unwrap_or((0.0, 0.0));
        Vec2::new(w.x as f32 + hx * w.width as f32, w.y as f32 + hy * w.height as f32)
    }

    /// The rectangle's shorter side on the screen (interface units).
    fn shorter_on_screen(&self, w: Window) -> f32 {
        w.width.min(w.height) as f32 * self.view.zoom() / self.viewport.density.max(1e-3)
    }

    /// The handles shown, by their place in [`HANDLES`].
    fn shown_handles(&self, w: Window) -> Vec<usize> {
        let sides = self.shorter_on_screen(w) >= SIDES_FROM;
        (0..HANDLES.len()).filter(|&k| k < 4 || sides).collect()
    }

    /// A handle's size across and down on the screen (interface units, unturned).
    fn handle_size(k: usize) -> (f32, f32) {
        match k {
            0..=3 => (CORNER, CORNER),
            4 | 6 => (SIDE_LONG, SIDE_SHORT),
            _ => (SIDE_SHORT, SIDE_LONG),
        }
    }

    /// A press of the crop tool at screen point `at`: on a handle (the corners first) or in the
    /// rectangle, it is the tool's.
    pub(super) fn crop_press_begin(&mut self, at: Vec2) -> bool {
        let Some(w) = self.crop_window() else { return false };
        let Some(pressed) = self.canvas_at(at) else { return false };
        let reach_density = self.reach_density();
        let pad = if self.shorter_on_screen(w) >= BIG_HITS_FROM { HIT_PADDING } else { 0.0 };
        let grab = self
            .shown_handles(w)
            .into_iter()
            .find(|&k| {
                let centre = Editor::crop_screen(&self.view, Editor::handle_at(w, k));
                let (hw, hh) = Editor::handle_size(k);
                (at.x - centre.x).abs() <= (hw / 2.0 + pad) * reach_density
                    && (at.y - centre.y).abs() <= (hh / 2.0 + pad) * reach_density
            })
            .map(Grab::Handle)
            .or_else(|| {
                let inside = pressed.x >= w.x as f32
                    && pressed.y >= w.y as f32
                    && pressed.x <= (w.x as f32 + w.width as f32)
                    && pressed.y <= (w.y as f32 + w.height as f32);
                inside.then_some(Grab::Move)
            });
        let Some(grab) = grab else { return false };
        let handle = match grab {
            Grab::Handle(k) => Editor::handle_at(w, k),
            Grab::Move => Vec2::new(w.x as f32, w.y as f32),
        };
        if let Some(c) = self.crop.as_mut() {
            c.drag = Some(Drag { grab, start: w, pressed, handle });
            c.guides.clear();
        }
        self.changed();
        true
    }

    pub(super) fn crop_pressing(&self) -> bool {
        self.crop.as_ref().is_some_and(|c| c.drag.is_some())
    }

    /// The canvas's sides and the rectangle's as the drag began, across (`x`) or down: the places
    /// a moved side snaps to.
    fn crop_targets(&self, start: Window, x: bool) -> [f32; 4] {
        let (cw, ch) = self.canvas_size();
        if x {
            [0.0, cw as f32, start.x as f32, start.x as f32 + start.width as f32]
        } else {
            [0.0, ch as f32, start.y as f32, start.y as f32 + start.height as f32]
        }
    }

    /// How far to move to snap any of `sides` to a target (the nearest within reach), and the
    /// target; none with snapping off.
    fn crop_snap(&self, targets: &[f32; 4], sides: &[f32]) -> Option<(f32, f32)> {
        if !self.xf.snapping {
            return None;
        }
        let reach = SNAP_DISTANCE * self.viewport.density.max(1e-3) / self.view.zoom().max(1e-6);
        let mut best: Option<(f32, f32)> = None;
        for &s in sides {
            for &t in targets {
                let d = t - s;
                if d.abs() <= reach && best.is_none_or(|(b, _)| d.abs() < b.abs()) {
                    best = Some((d, t));
                }
            }
        }
        best
    }

    /// A guide line on the screen along canvas `x` (or `y` when not `across`) over the canvas and
    /// the rectangle.
    fn crop_guide(&self, at: f32, across: bool, w: Window) -> GizmoLine {
        let (cw, ch) = self.canvas_size();
        let density = self.viewport.density.max(1e-3);
        let (a, b) = if across {
            let (lo, hi) = ((w.y as f32).min(0.0), (w.y as f32 + w.height as f32).max(ch as f32));
            (Vec2::new(at, lo), Vec2::new(at, hi))
        } else {
            let (lo, hi) = ((w.x as f32).min(0.0), (w.x as f32 + w.width as f32).max(cw as f32));
            (Vec2::new(lo, at), Vec2::new(hi, at))
        };
        let (a, b) = (Editor::crop_screen(&self.view, a), Editor::crop_screen(&self.view, b));
        GizmoLine { x0: a.x / density, y0: a.y / density, x1: b.x / density, y1: b.y / density }
    }

    pub(super) fn crop_to(&mut self, at: Vec2) {
        let Some(drag) = self.crop.as_ref().and_then(|c| c.drag) else { return };
        let Some(now) = self.canvas_at(at) else { return };
        let s = drag.start;
        let moved = now - drag.pressed;
        let mut guides = Vec::new();
        let w = match drag.grab {
            Grab::Move => {
                let mut x = (s.x as f32 + moved.x).round();
                let mut y = (s.y as f32 + moved.y).round();
                let (fw, fh) = (s.width as f32, s.height as f32);
                if let Some((d, t)) = self.crop_snap(&self.crop_targets(s, true), &[x, x + fw]) {
                    x += d;
                    guides.push((t, true));
                }
                if let Some((d, t)) = self.crop_snap(&self.crop_targets(s, false), &[y, y + fh]) {
                    y += d;
                    guides.push((t, false));
                }
                Window { x: x.round() as i32, y: y.round() as i32, ..s }
            }
            Grab::Handle(k) => {
                let (hx, hy) = HANDLES.get(k).copied().unwrap_or((0.0, 0.0));
                let mut p = drag.handle + moved;
                let mut w = s;
                if hx != 0.5 {
                    if let Some((d, t)) = self.crop_snap(&self.crop_targets(s, true), &[p.x]) {
                        p.x += d;
                        guides.push((t, true));
                    }
                    let anchor = s.x as f32 + (1.0 - hx) * s.width as f32;
                    let span = if hx > 0.5 { p.x - anchor } else { anchor - p.x };
                    let width = (span.max(1.0) as u32).clamp(1, MOST_SIDE);
                    w.width = width;
                    w.x = if hx > 0.5 { anchor as i32 } else { anchor as i32 - width as i32 };
                }
                if hy != 0.5 {
                    if let Some((d, t)) = self.crop_snap(&self.crop_targets(s, false), &[p.y]) {
                        p.y += d;
                        guides.push((t, false));
                    }
                    let anchor = s.y as f32 + (1.0 - hy) * s.height as f32;
                    let span = if hy > 0.5 { p.y - anchor } else { anchor - p.y };
                    let height = (span.max(1.0) as u32).clamp(1, MOST_SIDE);
                    w.height = height;
                    w.y = if hy > 0.5 { anchor as i32 } else { anchor as i32 - height as i32 };
                }
                w
            }
        };
        let lines: Vec<GizmoLine> = guides.into_iter().map(|(t, across)| self.crop_guide(t, across, w)).collect();
        if let Some(c) = self.crop.as_mut() {
            c.window = w.clamped();
            c.guides = lines;
        }
        self.changed();
    }

    /// The press ends: a step when it changed the rectangle.
    pub(super) fn crop_end(&mut self) {
        let Some(c) = self.crop.as_mut() else { return };
        c.guides.clear();
        if let Some(drag) = c.drag.take()
            && drag.start != c.window
        {
            c.undo.push(drag.start);
            c.redo.clear();
        }
        self.changed();
    }

    /// The press is called off: the rectangle as it began.
    pub(super) fn crop_cancel(&mut self) {
        let Some(c) = self.crop.as_mut() else { return };
        c.guides.clear();
        if let Some(drag) = c.drag.take() {
            c.window = drag.start;
            self.changed();
        }
    }

    /// What the crop tool shows over the canvas, while it is in hand.
    pub fn crop_gizmo(&self) -> Option<CropGizmo> {
        let c = self.crop.as_ref()?;
        let w = c.window;
        let density = self.viewport.density.max(1e-3);
        let pt = |p: Vec2| {
            let s = Editor::crop_screen(&self.view, p);
            GizmoPoint { x: s.x / density, y: s.y / density }
        };
        let corners = (0..4).map(|k| pt(Editor::handle_at(w, k))).collect();
        let past_canvas = past_canvas(w, self.canvas_size())
            .into_iter()
            .map(|[x0, y0, x1, y1]| {
                [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].iter().map(|&(x, y)| pt(Vec2::new(x, y))).collect()
            })
            .collect();
        let handles = self
            .shown_handles(w)
            .into_iter()
            .map(|k| {
                let at = pt(Editor::handle_at(w, k));
                let (width, height) = Editor::handle_size(k);
                CropHandle { x: at.x, y: at.y, width, height, corner: k < 4 }
            })
            .collect();
        let label = c.drag.filter(|d| matches!(d.grab, Grab::Handle(_))).map(|_| CropLabel {
            text: size_text(w),
            x: self.viewport.width / density / 2.0 - LABEL_WIDTH / 2.0,
            y: LABEL_TOP,
            width: LABEL_WIDTH,
            height: LABEL_HEIGHT,
            radius: LABEL_RADIUS,
            size: LABEL_SIZE,
        });
        Some(CropGizmo { corners, past_canvas, shade: SHADE, handles, guides: c.guides.clone(), label })
    }

    /// The Properties panel's cards while cropping: Crop (X and Y, Width and Height, Reset), then
    /// Apply Crop; none otherwise.
    pub fn crop_cards(&self) -> Vec<EffectCard> {
        let Some(w) = self.crop_window() else { return Vec::new() };
        let theme = crate::chrome::theme_of(self.light);
        let field = |control: EffectControl, label: &str, v: f32| FieldInfo {
            control,
            label: label.to_owned(),
            value: v,
            text: format!("{v}"),
        };
        let fields = |a: FieldInfo, b: FieldInfo| EffectRow {
            control: a.control,
            label: String::new(),
            kind: EffectRowKind::Fields { fields: vec![a, b] },
            height: crate::chrome::cards::CARD_ROW,
        };
        use EffectControl as C;
        vec![
            EffectCard {
                id: 0,
                title: "Crop".to_owned(),
                rows: vec![
                    fields(field(C::CropX, "X", w.x as f32), field(C::CropY, "Y", w.y as f32)),
                    fields(
                        field(C::CropWidth, "Width", w.width as f32),
                        field(C::CropHeight, "Height", w.height as f32),
                    ),
                    button(C::CropReset, "Reset", theme.disabled, theme.button_text),
                ],
            },
            EffectCard {
                id: 1,
                title: String::new(),
                rows: vec![button(C::CropApply, "Apply Crop", theme.accent2, theme.button_text)],
            },
        ]
    }

    /// A number typed into the Crop card (whole pixels; the sides 1 … 4096). One step.
    pub(super) fn set_crop_number(&mut self, control: EffectControl, value: f32) -> bool {
        let Some(w) = self.crop_window() else { return false };
        if !value.is_finite() {
            return false;
        }
        let v = value.round().clamp(-1.0e6, 1.0e6) as i32;
        let side = |v: i32| v.clamp(1, MOST_SIDE as i32) as u32;
        let next = match control {
            EffectControl::CropX => Window { x: v, ..w },
            EffectControl::CropY => Window { y: v, ..w },
            EffectControl::CropWidth => Window { width: side(v), ..w },
            EffectControl::CropHeight => Window { height: side(v), ..w },
            _ => return false,
        };
        self.set_crop(next, true)
    }

    /// The Crop card's buttons: Reset (the whole canvas, one step) and Apply Crop.
    pub(super) fn press_crop_button(&mut self, control: EffectControl) -> bool {
        match control {
            EffectControl::CropReset => self.set_crop(Window::whole(self.canvas_size()), true),
            EffectControl::CropApply => self.apply_crop(),
            _ => false,
        }
    }

    /// Apply Crop: the rectangle becomes the canvas (nothing when it is the whole canvas). An open
    /// scene crops every scene and the project's canvas, an open symbol clip that clip alone. One
    /// undo step; the content stays where it was on the screen; the brush is taken up again.
    pub fn apply_crop(&mut self) -> bool {
        let Some(w) = self.crop_window() else { return false };
        let whole = Window::whole(self.canvas_size());
        if w == whole || w.width == 0 || w.height == 0 {
            return false;
        }
        self.cancel_stroke();
        self.set_selection(None);
        let symbol = self.open_symbol();
        let done = self.step(Step::Crop, |e| {
            match symbol {
                Some(id) => {
                    let Some(s) = e.project.symbols.iter_mut().find(|s| s.clip.id == id) else { return false };
                    crop::crop_clip(&mut s.clip, w);
                    (s.width, s.height) = (w.width, w.height);
                }
                None => {
                    for scene in &mut e.project.scenes {
                        crop::crop_clip(scene, w);
                    }
                    (e.project.width, e.project.height) = (w.width, w.height);
                }
            }
            true
        });
        if !done {
            return false;
        }
        // the content stays where it showed: the canvas's top left moves by the window's offset,
        // and the view with it (undo and redo move both back and forth)
        let by = Vec2::new(w.x as f32, w.y as f32);
        let at = self.origin(symbol) + by;
        match self.origins.iter_mut().find(|(c, _)| *c == symbol) {
            Some((_, o)) => *o = at,
            None => self.origins.push((symbol, at)),
        }
        self.keep_content_in_view(by);
        self.crop = None;
        self.pick_tool(Tool::Brush);
        self.changed();
        true
    }
}

#[cfg(test)]
mod tests;
