//! The scene's camera in the editor: Add Layer's Camera (offered while the scene has none), its
//! row (no drawings: drawing tools leave it alone), its Properties cards, the outline the canvas
//! shows round it with the outside darkened while playing (or always), and the view that follows it
//! while playing.

use crate::editor::Step;
use tooncraft_engine::camera::{self, Camera};
use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::project::AnimationLayer;
use tooncraft_engine::transform::has_keys;

use super::Editor;
use super::effects::{EffectCard, EffectControl, EffectRowKind, Format, button, row, slider};

/// What the timeline's "+" menu adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum RowAddItem {
    /// Opens the Add Audio alert (`sound_add_menu`).
    Audio,
    /// Opens the system's file picker for one movie (`video_import_types`), then
    /// `Session::import_video`.
    Video,
    /// Opens the Import Image alert (`image_add_text`), then `Session::import_image`.
    Image,
    /// Opens the file picker for several pictures, then `Session::import_image_sequence`.
    ImageSequence,
    Camera,
    TransformLayer,
    Group,
    Layer,
}

/// The menu's words for `item`.
#[uniffi::export]
pub fn row_add_label(item: RowAddItem) -> String {
    match item {
        RowAddItem::Audio => "Audio",
        RowAddItem::Video => "Video",
        RowAddItem::Image => "Image",
        RowAddItem::ImageSequence => "Image Sequence",
        RowAddItem::Camera => "Camera",
        RowAddItem::TransformLayer => "Transform Layer",
        RowAddItem::Group => "Group",
        RowAddItem::Layer => "Layer",
    }
    .to_owned()
}

/// One field of a row of typed numbers (as the Transform card's): what it changes, its label
/// (inside the field, on its left) and its value.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FieldInfo {
    pub control: EffectControl,
    pub label: String,
    pub value: f32,
    pub text: String,
}

/// What the canvas shows of the camera, in interface units (as the gizmos): its rectangle's corners (`[x, y]` four
/// times, clockwise from its top left), the outline's width, and how dark the outside shows
/// (0: not darkened) with the outside as four shapes of four corners each (together they cover
/// everything outside the rectangle, out past the screen).
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct CameraOverlay {
    pub corners: Vec<f32>,
    pub line_width: f32,
    pub darken: f32,
    pub outside: Vec<f32>,
}

impl Editor {
    /// Whether the selected row is placed by its own transform and holds no drawings: the scene's
    /// camera or a transform layer (the Properties panel shows its Effects and Transform cards,
    /// then the camera's own; keyframe mode shows its transform's rows).
    pub fn camera_selected(&self) -> bool {
        self.clip().and_then(|c| c.layers.get(self.layer)).is_some_and(|r| r.is_camera() || r.is_transform_layer())
    }

    /// The timeline's "+" menu: Audio, Video, Image, Image Sequence; Camera while the scene has
    /// none, Transform Layer, Group, Layer.
    pub fn row_add_menu(&self) -> Vec<Vec<RowAddItem>> {
        let camera = self.clip().is_some_and(|c| c.camera_row().is_none());
        let mut items = Vec::with_capacity(3);
        if camera {
            items.push(RowAddItem::Camera);
        }
        items.extend([RowAddItem::TransformLayer, RowAddItem::Group, RowAddItem::Layer]);
        vec![vec![RowAddItem::Audio, RowAddItem::Video, RowAddItem::Image, RowAddItem::ImageSequence], items]
    }

    /// Add Layer › Camera: a camera framing the canvas, its resolution the canvas's, on top of the
    /// rows, selected. None while the scene has one. One undo step.
    pub fn add_camera(&mut self) -> bool {
        if self.clip().is_none_or(|c| c.camera_row().is_some()) {
            return false;
        }
        let canvas = self.canvas_size();
        self.step(Step::NewCamera, |e| {
            let row = e.project.new_camera_row(canvas);
            let Some(clip) = e.clip_mut() else { return false };
            clip.layers.insert(0, row);
            e.layer = 0;
            e.drawing_layer = 0;
            e.clear_secondary_in_step()
        })
    }

    /// Settings › General › Follow the Camera Layer During Playback.
    pub fn set_follow_camera(&mut self, on: bool) {
        if self.follow_camera != on {
            self.follow_camera = on;
            self.changed();
        }
    }

    /// The canvas-to-screen map the canvas shows through: while playing with the view following
    /// the camera, the one that shows the camera upright in the room the bars leave, else the
    /// view's.
    pub fn shown_view(&self) -> Affine {
        let own = self.view.to_screen();
        if !(self.follow_camera && self.playing()) {
            return own;
        }
        // playing: the camera's modifiers apply whatever the FX switch says
        let Some((cam, m)) = self.clip().and_then(|c| c.camera_with(self.frame, true)) else {
            return own;
        };
        let vp = self.viewport;
        let [left, top, right, bottom] = vp.insets;
        let room = [left, top, vp.width - left - right, vp.height - top - bottom];
        camera::follow_view(&cam, m, room).unwrap_or(own)
    }

    /// What the canvas shows of the camera: none without one, while it is hidden, or inside a
    /// symbol's clip.
    pub fn camera_overlay(&self) -> Option<CameraOverlay> {
        if !self.entered.is_empty() {
            return None;
        }
        let clip = self.clip()?;
        let row = clip.layers.get(clip.camera_row()?)?;
        if !row.visible {
            return None;
        }
        let cam = row.camera?;
        let modifiers = self.effects_shown();
        let m = row.camera_matrix_at(self.frame, clip.fps, modifiers).then(self.shown_view());
        let corners = camera::corners(&cam, m);
        if !corners.iter().all(|c| c.is_finite()) {
            return None;
        }
        let darken = if cam.darkens(self.playing()) { cam.darkening.clamp(0.0, 1.0) } else { 0.0 };
        let vp = self.viewport;
        let density = vp.density.max(1e-3);
        let corners = corners.map(|c| c * (1.0 / density));
        let far = 4.0 * (vp.width.abs() + vp.height.abs()).max(1.0) / density;
        Some(CameraOverlay {
            corners: corners.iter().flat_map(|c| [c.x, c.y]).collect(),
            line_width: camera::OUTLINE_WIDTH,
            darken,
            outside: outside_of(&corners, far),
        })
    }

    /// The Properties panel's cards for the camera, after its Transform card: Resolution (Width,
    /// Height), Outside Darkening (Amount, Always Enabled) and, while any layer of the scene holds
    /// a Parallax effect, Parallax (Reset Parallax Origin); none for another row.
    pub fn camera_cards(&self) -> Vec<EffectCard> {
        let Some(clip) = self.clip() else { return Vec::new() };
        let Some(r) = clip.layers.get(self.layer) else { return Vec::new() };
        let Some(cam) = r.camera else { return Vec::new() };
        use EffectControl as C;
        let field = |control, label: &str, v: u32| FieldInfo {
            control,
            label: label.to_owned(),
            value: v as f32,
            text: v.to_string(),
        };
        let mut cards = vec![
            EffectCard {
                id: r.id,
                title: "Resolution".to_owned(),
                rows: vec![row_of_fields(vec![
                    field(C::CameraWidth, "Width", cam.width),
                    field(C::CameraHeight, "Height", cam.height),
                ])],
            },
            EffectCard {
                id: r.id,
                title: "Outside Darkening".to_owned(),
                rows: vec![
                    slider(C::CameraDarkening, "Amount", cam.darkening, (0.0, 1.0), Format::Percent(0)),
                    row(C::CameraAlwaysDarken, "Always Enabled", EffectRowKind::Toggle { on: cam.always_darken }),
                ],
            },
        ];
        if clip.holds_parallax() {
            let theme = crate::chrome::theme_of(self.light);
            cards.push(EffectCard {
                id: r.id,
                title: "Parallax".to_owned(),
                rows: vec![button(C::CameraResetParallax, "Reset Parallax Origin", theme.disabled, theme.button_text)],
            });
        }
        cards
    }

    /// The Parallax card's Reset Parallax Origin: the camera's place now (its map's move at the
    /// current frame, its modifiers applied while effects show) becomes the place parallax counts
    /// from, so every layer shows where its own transform puts it here. One undo step; not keyed.
    pub(super) fn reset_parallax_origin(&mut self) -> bool {
        let Some(clip) = self.clip() else { return false };
        let Some(i) = clip.camera_row() else { return false };
        let Some(row) = clip.layers.get(i) else { return false };
        let m = row.camera_matrix_at(self.frame, clip.fps, self.effects_shown());
        let origin = Vec2::new(m.e, m.f);
        if !origin.is_finite() {
            return false;
        }
        self.step(Step::Camera, |e| {
            let Some(cam) = e.clip_mut().and_then(|c| c.layers.get_mut(i)).and_then(|r| r.camera.as_mut()) else {
                return false;
            };
            let changed = cam.parallax_origin != origin;
            cam.parallax_origin = origin;
            changed
        })
    }

    /// A camera card's number: Width or Height (whole pixels, 1 to 4096; the pivot staying on the
    /// middle while it follows it and the camera keeps no transform keys, nothing shown moving), or
    /// the darkening's Amount (0 to 1; a drag one undo step).
    pub(super) fn set_camera_number(&mut self, control: EffectControl, value: f32) -> bool {
        let i = self.layer;
        let Some(row) = self.clip().and_then(|c| c.layers.get(i)).filter(|r| r.is_camera()) else { return false };
        if !value.is_finite() {
            return false;
        }
        let id = row.id;
        let change = move |e: &mut Editor| {
            let Some(r) = e.clip_mut().and_then(|c| c.layers.get_mut(i)) else { return false };
            let Some(mut cam) = r.camera else { return false };
            let side = (value.round() as i64).clamp(i64::from(camera::MIN_SIDE), i64::from(camera::MAX_SIDE)) as u32;
            match control {
                EffectControl::CameraWidth => cam.width = side,
                EffectControl::CameraHeight => cam.height = side,
                EffectControl::CameraDarkening => cam.darkening = value.clamp(0.0, 1.0),
                _ => return false,
            }
            if Some(cam) == r.camera {
                return false;
            }
            r.camera = Some(cam);
            settle_camera_pivot(r, &cam);
            true
        };
        if control == EffectControl::CameraDarkening {
            self.step_merging(Step::Camera, ("camera darkening", id), change)
        } else {
            self.step(Step::Camera, change)
        }
    }

    /// A camera card's switch: Always Enabled. One undo step.
    pub(super) fn set_camera_flag(&mut self, control: EffectControl, on: bool) -> bool {
        if control != EffectControl::CameraAlwaysDarken {
            return false;
        }
        let i = self.layer;
        self.step(Step::Camera, |e| {
            let Some(r) = e.clip_mut().and_then(|c| c.layers.get_mut(i)) else { return false };
            let Some(cam) = r.camera.as_mut() else { return false };
            let changed = cam.always_darken != on;
            cam.always_darken = on;
            changed
        })
    }
}

/// Whether `control` is one of the camera's cards'.
pub(super) fn is_camera_control(control: EffectControl) -> bool {
    matches!(
        control,
        EffectControl::CameraWidth
            | EffectControl::CameraHeight
            | EffectControl::CameraDarkening
            | EffectControl::CameraAlwaysDarken
    )
}

/// The height of a row of typed numbers: its fields (30 tall) 1.5 under its top, as the Transform
/// card's second row sits.
pub const FIELDS_ROW: f32 = 40.0;

/// A settings row of typed numbers side by side.
fn row_of_fields(fields: Vec<FieldInfo>) -> super::effects::EffectRow {
    let control = fields.first().map_or(EffectControl::CameraWidth, |f| f.control);
    super::effects::EffectRow { height: FIELDS_ROW, ..row(control, "", EffectRowKind::Fields { fields }) }
}

/// Keeps the camera's pivot on the middle of its rectangle while it follows it and no transform
/// keys are kept, moving its position so it shows where it was.
fn settle_camera_pivot(r: &mut AnimationLayer, cam: &Camera) {
    if r.transform.auto_pivot && !has_keys(&r.keyframes) && r.transform.pivot != Some(cam.centre()) {
        r.transform = r.transform.with_pivot(cam.centre());
    }
}

/// Everything outside the convex shape `corners` (clockwise or not) as four shapes of four
/// corners: each edge and the same edge pushed `far` out from the middle along the lines through
/// its ends.
fn outside_of(corners: &[Vec2; 4], far: f32) -> Vec<f32> {
    let middle = corners.iter().fold(Vec2::ZERO, |a, &c| a + c) * 0.25;
    let out = |c: Vec2| {
        let d = c - middle;
        let len = d.length();
        if len > 1e-6 { c + d * (far / len) } else { c }
    };
    let next = corners.iter().cycle().skip(1);
    corners.iter().zip(next).flat_map(|(&a, &b)| [a, b, out(b), out(a)]).flat_map(|p| [p.x, p.y]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Viewport;
    use tooncraft_engine::project::Project;

    fn editor() -> Editor {
        let mut e = Editor::new(Project::new("t", 200, 100, 24));
        e.set_viewport(Viewport { width: 1000.0, height: 800.0, density: 2.0, insets: [0.0; 4] });
        e
    }

    #[test]
    fn add_layer_offers_the_camera_while_the_scene_has_none() {
        let mut e = editor();
        assert_eq!(
            e.row_add_menu(),
            vec![
                vec![RowAddItem::Audio, RowAddItem::Video, RowAddItem::Image, RowAddItem::ImageSequence],
                vec![RowAddItem::Camera, RowAddItem::TransformLayer, RowAddItem::Group, RowAddItem::Layer]
            ]
        );
        assert!(e.add_camera());
        let clip = e.clip().unwrap();
        assert_eq!(clip.camera_row(), Some(0));
        assert_eq!(e.layer, 0);
        assert!(e.camera_selected());
        let row = &clip.layers[0];
        assert_eq!((row.name.as_str(), row.drawings.len()), ("Camera", 0));
        let cam = row.camera.unwrap();
        assert_eq!((cam.width, cam.height), (200, 100));
        assert_eq!(row.transform.position, Vec2::new(100.0, 50.0));
        // one camera only
        assert_eq!(e.row_add_menu()[1], vec![RowAddItem::TransformLayer, RowAddItem::Group, RowAddItem::Layer]);
        assert!(!e.add_camera());
        // one undo step
        assert!(e.undo());
        assert!(e.clip().unwrap().camera_row().is_none());
    }

    #[test]
    fn drawings_never_go_on_the_camera_and_it_is_never_copied() {
        let mut e = editor();
        assert!(e.add_camera());
        assert!(!e.add_drawing());
        assert!(e.clip().unwrap().layers[0].drawings.is_empty());
        assert!(!e.duplicate_layer(0));
        assert!(!e.copy_rows(0));
        assert_eq!(e.clip().unwrap().layers.len(), 2);
        // the brush on the camera's row paints nothing
        e.pick_tool(crate::Tool::Brush);
        let before = e.project.clone();
        e.stroke_begin(Vec2::new(500.0, 400.0), 1.0);
        e.stroke_to(Vec2::new(520.0, 420.0), 1.0);
        e.stroke_end();
        assert_eq!(e.project.scenes, before.scenes);
    }

    #[test]
    fn the_cards_change_the_resolution_about_the_middle_and_the_darkening() {
        let mut e = editor();
        assert!(e.add_camera());
        let cards = e.camera_cards();
        assert_eq!(cards.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Resolution", "Outside Darkening"]);
        assert!(
            matches!(&cards[1].rows[0].kind, EffectRowKind::Slider { value, text, .. } if *value == 0.5 && text == "50%")
        );
        // wider: the left edge stays (the pivot follows the middle, the position moves with it)
        assert!(e.set_camera_number(EffectControl::CameraWidth, 300.0));
        let row = &e.clip().unwrap().layers[0];
        let m = row.camera_matrix_at(1, 24, true);
        assert!((m.apply(Vec2::ZERO) - Vec2::ZERO).length() < 1e-3, "{:?}", m.apply(Vec2::ZERO));
        assert_eq!(row.camera.unwrap().width, 300);
        // kept in range; the same value changes nothing
        assert!(e.set_camera_number(EffectControl::CameraHeight, 9000.0));
        assert_eq!(e.clip().unwrap().layers[0].camera.unwrap().height, 4096);
        assert!(!e.set_camera_number(EffectControl::CameraHeight, 4096.0));
        // a drag of the amount is one undo step
        assert!(e.set_camera_number(EffectControl::CameraDarkening, 0.3));
        assert!(e.set_camera_number(EffectControl::CameraDarkening, 0.8));
        assert!(e.undo());
        assert_eq!(e.clip().unwrap().layers[0].camera.unwrap().darkening, 0.5);
        assert!(e.set_camera_flag(EffectControl::CameraAlwaysDarken, true));
        assert!(e.clip().unwrap().layers[0].camera.unwrap().always_darken);
        // another row has no camera cards
        e.select_layer(1);
        assert!(e.camera_cards().is_empty());
        assert!(!e.set_camera_number(EffectControl::CameraWidth, 10.0));
    }

    #[test]
    fn the_overlay_outlines_the_camera_and_darkens_outside_while_playing() {
        let mut e = editor();
        assert!(e.camera_overlay().is_none());
        assert!(e.add_camera());
        let o = e.camera_overlay().unwrap();
        // the canvas fitted in the screen: the outline on the paper's edges, 1 point wide
        // (in interface units: the screen's over its density)
        let v = e.view().to_screen();
        let top_left = v.apply(Vec2::ZERO) * 0.5;
        assert!((o.corners[0] - top_left.x).abs() < 1e-3 && (o.corners[1] - top_left.y).abs() < 1e-3);
        assert_eq!((o.line_width, o.darken, o.outside.len()), (1.0, 0.0, 32));
        // always darkened when asked
        assert!(e.set_camera_flag(EffectControl::CameraAlwaysDarken, true));
        assert_eq!(e.camera_overlay().unwrap().darken, 0.5);
        // hidden: nothing
        e.set_layer_visible(0, false);
        assert!(e.camera_overlay().is_none());
    }

    #[test]
    fn the_outside_covers_everything_round_the_camera() {
        let corners = [Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(10.0, 5.0), Vec2::new(0.0, 5.0)];
        let shapes = outside_of(&corners, 1000.0);
        let inside = |p: Vec2, q: &[f32]| {
            // a point is in a convex shape when it is on the same side of every edge
            let pts: Vec<Vec2> = q.chunks(2).map(|c| Vec2::new(c[0], c[1])).collect();
            let sides: Vec<f32> = (0..4)
                .map(|k| {
                    let (a, b) = (pts[k], pts[(k + 1) % 4]);
                    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
                })
                .collect();
            sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0)
        };
        for p in [Vec2::new(-50.0, 2.0), Vec2::new(5.0, -50.0), Vec2::new(60.0, 60.0), Vec2::new(5.0, 300.0)] {
            assert!(shapes.chunks(8).any(|q| inside(p, q)), "{p:?}");
        }
        assert!(!shapes.chunks(8).any(|q| inside(Vec2::new(5.0, 2.5), q)));
    }

    #[test]
    fn the_view_follows_the_camera_only_while_playing() {
        let mut e = editor();
        assert!(e.add_camera());
        let own = e.view().to_screen();
        assert_eq!(e.shown_view(), own);
        e.play_pause(0.0);
        assert!(e.playing());
        // the 200 × 100 camera at 90 % of the 1000 × 800 room: 900 wide, centred
        let v = e.shown_view();
        let (a, b) = (v.apply(Vec2::ZERO), v.apply(Vec2::new(200.0, 100.0)));
        assert!(
            (a - Vec2::new(50.0, 175.0)).length() < 1e-3 && (b - Vec2::new(950.0, 625.0)).length() < 1e-3,
            "{a:?} {b:?}"
        );
        e.set_follow_camera(false);
        assert_eq!(e.shown_view(), own);
    }

    #[test]
    fn the_camera_takes_only_its_modifiers_which_move_it_while_effects_show() {
        use tooncraft_engine::effects;
        let mut e = editor();
        // the transform tool shows effects (the brush wouldn't)
        e.pick_tool(crate::editor::Tool::Pointer);
        assert!(e.add_camera());
        let available = |e: &Editor, kind: i64| {
            e.effect_groups(true).iter().flat_map(|g| g.items.clone()).find(|i| i.kind == kind).map(|i| i.available)
        };
        assert_eq!(available(&e, effects::NOISE), Some(true));
        assert_eq!(available(&e, effects::SPIN), Some(true));
        assert_eq!(available(&e, effects::ORIENT), Some(true));
        // nothing else is listed: one group of three
        for other in [effects::GAUSSIAN_BLUR, effects::PARALLAX, effects::BONES, effects::DROP_SHADOW, effects::WARP] {
            assert_eq!(available(&e, other), None, "{other}");
        }
        let groups = e.effect_groups(true);
        assert_eq!((groups.len(), groups[0].title.as_str(), groups[0].items.len()), (1, "Property Modifiers", 3));
        assert!(!e.add_effect(true, effects::GAUSSIAN_BLUR));
        // a spin of a turn a second at 24 fps: a quarter turn by frame 7, clockwise about its middle
        assert!(e.add_effect(true, effects::SPIN));
        assert_eq!(e.effects(true).len(), 1);
        e.go_to_frame(7);
        let row = &e.clip().unwrap().layers[0];
        let m = row.camera_matrix_at(7, 24, true);
        assert!((m.apply(Vec2::ZERO) - Vec2::new(150.0, -50.0)).length() < 1e-3, "{:?}", m.apply(Vec2::ZERO));
        assert!((row.camera_matrix_at(7, 24, false).apply(Vec2::ZERO) - Vec2::ZERO).length() < 1e-3);
        // exports draw through the turned camera; the overlay and the transform tool's box follow it
        let (_, through) = e.clip().unwrap().camera_at(7).unwrap();
        assert_eq!(through, m);
        let o = e.camera_overlay().unwrap();
        let screen = e.view().to_screen().apply(Vec2::new(150.0, -50.0)) * 0.5;
        assert!((o.corners[0] - screen.x).abs() < 1e-2 && (o.corners[1] - screen.y).abs() < 1e-2);
        // with effects hidden the camera stands still
        e.set_effects_enabled(false);
        let o = e.camera_overlay().unwrap();
        let screen = e.view().to_screen().apply(Vec2::ZERO) * 0.5;
        assert!((o.corners[0] - screen.x).abs() < 1e-2 && (o.corners[1] - screen.y).abs() < 1e-2);
    }

    #[test]
    fn parallax_moves_layers_with_the_camera_and_reset_takes_the_cameras_place_as_its_origin() {
        use crate::editor::transform::TransformField;
        use tooncraft_engine::effects;
        let mut e = editor();
        assert!(e.add_camera());
        let titles = |e: &Editor| e.camera_cards().iter().map(|c| c.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&e), ["Resolution", "Outside Darkening"]);
        // the drawing's row (under the camera) at depth 1
        e.select_layer(1);
        assert!(e.add_effect(true, effects::PARALLAX));
        let id = e.effects(true)[0].id;
        assert!(e.set_effect_number(true, id, EffectControl::Depth, 1.0));
        // where row 1's drawing's layer lands, as the canvas and the tools place it
        let shift = |e: &Editor| {
            let clip = e.clip().unwrap();
            let row = &clip.layers[1];
            let d = row.drawings.first().unwrap_or_else(|| panic!("no drawing on {:?}", row.name));
            row.world_of(&d.layers[0], e.frame, 0, clip.fps, e.effects_enabled).apply(Vec2::ZERO)
        };
        assert!((shift(&e) - Vec2::ZERO).length() < 1e-3);
        // the camera moved 50 right: the layer moves with it, unless effects are hidden
        e.select_layer(0);
        assert_eq!(titles(&e), ["Resolution", "Outside Darkening", "Parallax"]);
        assert!(e.set_transform_field(TransformField::X, 150.0));
        e.select_layer(1);
        assert!((shift(&e) - Vec2::new(50.0, 0.0)).length() < 1e-3, "{:?}", shift(&e));
        e.set_effects_enabled(false);
        assert!((shift(&e) - Vec2::ZERO).length() < 1e-3);
        e.set_effects_enabled(true);
        // Reset Parallax Origin: the camera's place now counts as none; one step, undone
        e.select_layer(0);
        let card = e.camera_cards().pop().unwrap();
        assert!(matches!(card.rows[0].kind, EffectRowKind::Button { .. }));
        assert_eq!(card.rows[0].label, "Reset Parallax Origin");
        assert!(e.press_effect_button(true, card.id, EffectControl::CameraResetParallax));
        assert_eq!(e.clip().unwrap().layers[0].camera.unwrap().parallax_origin, Vec2::new(50.0, 0.0));
        e.select_layer(1);
        assert!((shift(&e) - Vec2::ZERO).length() < 1e-3);
        assert!(!e.press_effect_button(true, card.id, EffectControl::CameraResetParallax));
        assert!(e.undo());
        assert!((shift(&e) - Vec2::new(50.0, 0.0)).length() < 1e-3);
    }

    #[test]
    fn keyframe_mode_shows_and_keys_the_cameras_transform() {
        let mut e = editor();
        assert!(e.add_camera());
        e.set_keyframe_mode(true);
        let rows = e.key_rows();
        assert_eq!(rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["Position", "Rotation", "Scale"]);
        e.go_to_frame(5);
        e.pick_key_row(Some(0));
        assert!(e.add_keyframe());
        assert!(e.key_rows()[0].keys.contains(&5));
        // kept as the scene counts frames, from 0
        let keys = &e.clip().unwrap().layers[0].keyframes;
        assert!(keys.channel(tooncraft_engine::keyframes::POSITION).is_some_and(|c| c.key_at(4).is_some()));
        assert!(e.delete_keyframe());
        assert!(!e.key_rows()[0].keys.contains(&5));
    }

    /// Where the canvas lays the bottom row's drawing layer across (its map's move), as drawn.
    fn canvas_shift(e: &mut Editor) -> f32 {
        let f = e.render_frame();
        f.layers.iter().flat_map(|i| i.leaves()).last().map_or(f32::NAN, |l| l.transform[4])
    }

    #[test]
    fn the_camera_keys_undoes_plays_and_drives_parallax_as_the_reference_does() {
        use crate::editor::transform::TransformField;
        use tooncraft_engine::effects;
        use tooncraft_engine::keyframes::{POSITION, SCALE_X};
        // the iPad's test: a camera, the drawing (frames 1–3, so that playing from 2 starts there)
        // under it with a Parallax of 50 % on its pixel layer, the transform tool in hand
        let mut e = editor();
        e.pick_tool(crate::editor::Tool::Pointer);
        assert!(e.add_camera());
        e.select_layer(1);
        assert!(e.extend_drawing() && e.extend_drawing());
        assert!(e.add_effect(false, effects::PARALLAX));
        let id = e.effects(false)[0].id;
        assert!(e.set_effect_number(false, id, EffectControl::Depth, 0.5));
        // a first key typed on frame 2 keys frame 1 with the value before too
        e.select_layer(0);
        e.set_keyframe_mode(true);
        e.go_to_frame(2);
        assert!(e.set_transform_field(TransformField::X, 200.0));
        let keys = &e.clip().unwrap().layers[0].keyframes;
        let pos = keys.channel(POSITION).unwrap();
        assert_eq!(pos.keys.iter().map(|k| k.frame).collect::<Vec<_>>(), [0, 1]);
        assert_eq!((pos.point_at(0), pos.point_at(1)), (Some(Vec2::new(100.0, 50.0)), Some(Vec2::new(200.0, 50.0))));
        assert!(e.set_transform_field(TransformField::ScaleX, 2.0));
        let sx =
            e.clip().unwrap().layers[0].keyframes.channel(SCALE_X).map(|c| c.keys.iter().map(|k| k.frame).collect());
        assert_eq!(sx, Some(vec![0, 1]));
        assert!(e.undo());
        e.set_keyframe_mode(false);
        // undo takes the playhead back to the frame the change was made on
        let before = e.clip().unwrap().layers[0].keyframes.clone();
        e.go_to_frame(2);
        assert!(e.set_transform_field(TransformField::Y, 60.0));
        e.go_to_frame(5);
        assert!(e.undo());
        assert_eq!(e.frame(), 2);
        assert_eq!(e.clip().unwrap().layers[0].keyframes, before);
        // +100 px of camera at 50 %: +50 at frame 2, none at frame 1 (the iPad: +49.8)
        e.select_layer(1);
        assert!((canvas_shift(&mut e) - 50.0).abs() < 1e-3, "{}", canvas_shift(&mut e));
        e.go_to_frame(1);
        assert!(canvas_shift(&mut e).abs() < 1e-3);
        // FX off: gone in the still editor ...
        e.go_to_frame(2);
        e.set_effects_enabled(false);
        assert!(canvas_shift(&mut e).abs() < 1e-3);
        let own = e.view().to_screen();
        assert_eq!(e.shown_view(), own);
        // ... and applied while playing, the view switched to the camera's frame
        e.play_pause(0.0);
        assert!(e.playing() && e.frame() == 2);
        assert!((canvas_shift(&mut e) - 50.0).abs() < 1e-3, "{}", canvas_shift(&mut e));
        assert_ne!(e.shown_view(), own);
        e.play_pause(0.01);
        e.go_to_frame(2);
        assert!(canvas_shift(&mut e).abs() < 1e-3);
        assert_eq!(e.shown_view(), own);
        e.set_effects_enabled(true);
        // a hidden camera still drives it
        assert!(e.set_layer_visible(0, false));
        assert!((canvas_shift(&mut e) - 50.0).abs() < 1e-3);
    }
}
