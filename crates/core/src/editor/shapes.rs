//! Add Shape: the path tool's second tap lists nine preset shapes; a tap puts one in as a new path
//! layer, filled with the colour and unstroked, 0.4 of the canvas's visible area's smaller side
//! across as it shows (that many interface units carried through the zoom into the layer's
//! pixels; its stroke width, 0.04 of the side, stays in units), in the middle of what shows, its
//! pivot on the preset's middle, then picks the transform tool. One undo step. New paths of the path tool go where these
//! do: into a selected group at its top, else right above the selected layer, with Settings' Create
//! Vector Groups in a new open group of their own when there is no group round them.

use crate::editor::Step;
use std::collections::BTreeMap;

use tooncraft_engine::colour::Rgba;
use tooncraft_engine::geom::{Affine, Vec2};
use tooncraft_engine::groups::{self, Group};
use tooncraft_engine::keyframes::Keyframes;
use tooncraft_engine::project::Project;
use tooncraft_engine::transform::Transform;
use tooncraft_engine::vector::path::Subpath;
use tooncraft_engine::vector::path_layer::PathArt;
use tooncraft_engine::vector::presets::{self, Preset};
use tooncraft_engine::vector::{Paint, VectorShape};

use super::{Editor, Tool};

/// A preset shape of Add Shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum ShapePreset {
    Rectangle,
    Ellipse,
    RoundedRect,
    Triangle,
    Diamond,
    Pentagon,
    Hexagon,
    Star,
    Heart,
}

impl ShapePreset {
    /// In the order the popover lists them, two to a row.
    pub const ALL: [ShapePreset; 9] = [
        ShapePreset::Rectangle,
        ShapePreset::Ellipse,
        ShapePreset::RoundedRect,
        ShapePreset::Triangle,
        ShapePreset::Diamond,
        ShapePreset::Pentagon,
        ShapePreset::Hexagon,
        ShapePreset::Star,
        ShapePreset::Heart,
    ];

    pub(crate) fn preset(self) -> Preset {
        match self {
            ShapePreset::Rectangle => Preset::Rectangle,
            ShapePreset::Ellipse => Preset::Ellipse,
            ShapePreset::RoundedRect => Preset::RoundedRect,
            ShapePreset::Triangle => Preset::Triangle,
            ShapePreset::Diamond => Preset::Diamond,
            ShapePreset::Pentagon => Preset::Pentagon,
            ShapePreset::Hexagon => Preset::Hexagon,
            ShapePreset::Star => Preset::Star,
            ShapePreset::Heart => Preset::Heart,
        }
    }

    /// How large its picture shows in the popover's 60-unit box (across, down), centred.
    pub fn icon_size(self) -> (f32, f32) {
        match self {
            ShapePreset::Rectangle | ShapePreset::Ellipse => (58.0, 58.0),
            ShapePreset::RoundedRect => (58.0, 41.0),
            ShapePreset::Triangle => (53.0, 49.0),
            ShapePreset::Diamond => (49.0, 49.0),
            ShapePreset::Pentagon => (55.0, 53.0),
            ShapePreset::Hexagon => (52.0, 59.0),
            ShapePreset::Star => (52.0, 49.0),
            ShapePreset::Heart => (53.0, 51.5),
        }
    }
}

/// Add Shape's size, and its stroke's width, as shares of the smaller side of the canvas's
/// visible area.
pub const SHAPE_SHARE: f32 = 0.4;
pub const SHAPE_STROKE_SHARE: f32 = 0.04;
/// The box a preset's picture is drawn in (interface units), and the rounded rectangle's corners
/// in its picture.
pub const ICON_BOX: f32 = 60.0;
pub const ICON_ROUNDING: f32 = 8.0;

/// Preset `preset`'s picture, `side` pixels square for the popover's 60-unit box: its silhouette in
/// white (premultiplied), the size [`ShapePreset::icon_size`] gives, centred.
pub fn preset_picture(preset: ShapePreset, side: u32) -> Vec<u8> {
    let side = side.clamp(1, 1024);
    let k = side as f32 / ICON_BOX;
    let (w, h) = preset.icon_size();
    let (w, h) = (w * k, h * k);
    let (x0, y0) = ((side as f32 - w) / 2.0, (side as f32 - h) / 2.0);
    let (sub, corners) = if preset == ShapePreset::RoundedRect {
        // its own picture: wider than tall, its corners rounded less
        let sub = Subpath::polygon(&[
            Vec2::new(x0, y0),
            Vec2::new(x0 + w, y0),
            Vec2::new(x0 + w, y0 + h),
            Vec2::new(x0, y0 + h),
        ]);
        let corners = (0..4).map(|p| ((0, p), ICON_ROUNDING * k)).collect();
        (sub, corners)
    } else {
        // the preset's points stretched over the box their content takes
        let (sub, _) = preset.preset().path();
        let pts: Vec<Vec2> = sub.points.iter().map(|p| p.at).collect();
        let (lo, hi) =
            pts.iter().fold((Vec2::new(f32::MAX, f32::MAX), Vec2::new(f32::MIN, f32::MIN)), |(lo, hi), p| {
                (Vec2::new(lo.x.min(p.x), lo.y.min(p.y)), Vec2::new(hi.x.max(p.x), hi.y.max(p.y)))
            });
        let span = Vec2::new((hi.x - lo.x).max(1e-3), (hi.y - lo.y).max(1e-3));
        let into = Affine::translate(Vec2::new(-lo.x, -lo.y))
            .then(Affine { a: w / span.x, d: h / span.y, ..Affine::IDENTITY })
            .then(Affine::translate(Vec2::new(x0, y0)));
        (sub.mapped(into), BTreeMap::new())
    };
    let mut art = PathArt {
        shape: VectorShape { subpaths: vec![sub], fill: Paint::Colour(Rgba::WHITE), ..VectorShape::default() },
        corners,
        ..PathArt::default()
    };
    let r = art.draw(&Keyframes::default(), 0, side, side);
    r.read_rect(r.bounds())
}

impl Editor {
    /// The canvas's visible area (the screen less the bars): its size in interface units and its
    /// middle on the screen.
    fn visible_area(&self) -> (Vec2, Vec2) {
        let v = self.viewport;
        let [left, top, right, bottom] = v.insets;
        let (w, h) = ((v.width - left - right).max(0.0), (v.height - top - bottom).max(0.0));
        let density = v.density.max(1e-3);
        (Vec2::new(w / density, h / density), Vec2::new(left + w / 2.0, top + h / 2.0))
    }

    /// Puts new path layer `art` (in its own space, placed at its origin) where the path tool's
    /// paths go, beside the selected layer of the current drawing (a drawing made on an empty
    /// frame): into a selected group at its top, right above a layer inside a group; at the top
    /// level right above the selected layer, or with Create Vector Groups in a new open group put
    /// there. Selects it and returns its index; none when the row or the selected layer is locked
    /// or the row is a group.
    pub(super) fn place_tool_path(&mut self, art: PathArt) -> Option<usize> {
        let row = self.clip()?.layers.get(self.layer)?;
        if row.locked || !row.holds_drawings() {
            return None;
        }
        if self.current_drawing_index().is_none() {
            // made as Add Drawing makes one on an empty frame
            let drawing = self.project.new_drawing(self.frame, self.drawing_length.max(1));
            if !self.add_on_row(self.layer, drawing) {
                return None;
            }
            self.drawing_layer = 0;
        }
        let names: Vec<String> = self.current_drawing()?.layers.iter().map(|l| l.name.clone()).collect();
        let mut path = self.project.new_path_layer(&Project::free_name("Shape", names.iter().map(String::as_str)), art);
        let mut group = self.project.new_layer_group(&Project::free_name("Layer", names.iter().map(String::as_str)));
        group.group = Some(Group { collapsed: false, ..Group::default() });
        let (wrap, chosen) = (self.create_vector_groups, self.drawing_layer);
        let d = self.current_drawing_mut()?;
        let k = chosen.min(d.layers.len().saturating_sub(1));
        let at = match d.layers.get(k) {
            None => 0,
            Some(t) if t.locked => return None,
            Some(t) if t.is_group() => {
                path.depth = t.depth + 1;
                k + 1
            }
            Some(t) if groups::parent(&d.layers, k).is_some() => {
                path.depth = t.depth;
                k
            }
            Some(_) if wrap => {
                (group.depth, path.depth) = (0, 1);
                d.layers.insert(k, group);
                k + 1
            }
            Some(_) => k,
        };
        let at = at.min(d.layers.len());
        d.layers.insert(at, path);
        d.settle_groups();
        self.drawing_layer = at;
        Some(at)
    }

    /// Settings › Tools › Path › Create Vector Groups: a new path at the top level goes into a new
    /// open group of its own.
    pub fn set_create_vector_groups(&mut self, on: bool) {
        self.create_vector_groups = on;
    }

    /// Add Shape's `preset` put in: a new path layer (see the module's note), selected; the
    /// transform tool picked. Whether it was put in.
    pub fn add_shape(&mut self, preset: ShapePreset) -> bool {
        let (size, middle) = self.visible_area();
        let side = size.x.min(size.y);
        if !(side.is_finite() && side > 0.0) {
            return false;
        }
        let density = self.viewport.density.max(1e-3);
        let (colour, view) = (self.colour, self.view);
        let put = self.step(Step::Shape, |e| {
            let Some(at) = e.place_tool_path(PathArt::default()) else { return false };
            // the visible area's middle and a diagonal of the side's length from it, in the space
            // the layer is placed in: the shape's size there and where its middle goes
            let back = e.drawing_layer_world(at).and_then(|w| w.inverse());
            let into = |p: Vec2| view.screen_to_canvas(p).zip(back).map(|(c, b)| b.apply(c));
            let reach = SHAPE_SHARE * side * density / std::f32::consts::SQRT_2;
            let (Some(place), Some(far)) = (into(middle), into(middle + Vec2::new(reach, reach))) else {
                return false;
            };
            let s = place.distance(far);
            if !(s.is_finite() && s > 0.0) {
                return false;
            }
            let (sub, corners) = preset.preset().scaled(Vec2::new(s / presets::BOX, s / presets::BOX));
            let art = PathArt {
                shape: VectorShape {
                    subpaths: vec![sub],
                    fill: Paint::Colour(colour),
                    stroke: Paint::None,
                    stroke_width: SHAPE_STROKE_SHARE * side,
                    ..VectorShape::default()
                },
                corners,
                ..PathArt::default()
            };
            let Some(l) = e.current_drawing_mut().and_then(|d| d.layers.get_mut(at)) else { return false };
            let half = Vec2::new(s / 2.0, s / 2.0);
            l.path = Some(art);
            l.transform = Transform { position: place, pivot: Some(half), ..Transform::default() };
            l.redraw();
            true
        });
        if put {
            self.pick_tool(Tool::Pointer);
        }
        put
    }
}

#[cfg(test)]
mod tests {
    use tooncraft_engine::colour::Rgba;
    use tooncraft_engine::geom::Vec2;
    use tooncraft_engine::groups::Group;
    use tooncraft_engine::project::Project;
    use tooncraft_engine::vector::Paint;

    use super::{ShapePreset, preset_picture};
    use crate::editor::{Editor, Tool, Viewport};

    /// An editor over a 400 × 300 canvas on a 1000 × 800 screen at density 2 with bars round it,
    /// so the visible area is 400 × 300 interface units.
    fn editor() -> Editor {
        let mut e = Editor::new(Project::new("t", 400, 300, 24));
        e.set_viewport(Viewport { width: 1000.0, height: 800.0, density: 2.0, insets: [100.0, 100.0, 100.0, 100.0] });
        e
    }

    fn names(e: &Editor) -> Vec<(String, u32, bool)> {
        e.drawing_layers().iter().map(|l| (l.name.clone(), l.depth, l.path)).collect()
    }

    #[test]
    fn add_shape_puts_a_filled_path_layer_in_the_middle_of_what_shows() {
        let mut e = editor();
        e.set_colour(Rgba::new(1.0, 0.0, 0.0, 1.0));
        assert!(e.add_shape(ShapePreset::Rectangle));
        assert_eq!(names(&e), [("Shape 1".to_owned(), 0, true), ("Layer 1".to_owned(), 0, false)]);
        assert_eq!(e.selected_drawing_layer(), 0);
        assert_eq!(e.tool(), Tool::Pointer);
        // 0.4 of the smaller side (300 units) across as it shows: 120 units, so 240 screen pixels,
        // in canvas pixels through the zoom; filled red, not stroked, the stroke width in units
        let s = 0.4 * 300.0 * 2.0 / e.view().zoom();
        let d = e.current_drawing().unwrap();
        let l = &d.layers[0];
        let art = l.path.as_ref().unwrap();
        let pts: Vec<Vec2> = art.shape.subpaths[0].points.iter().map(|p| p.at).collect();
        assert!(pts[2].distance(Vec2::new(s, s)) < 1e-2, "{pts:?} {s}");
        assert_eq!(art.shape.fill, Paint::Colour(Rgba::new(1.0, 0.0, 0.0, 1.0)));
        assert!(art.shape.stroke.is_none());
        assert!((art.shape.stroke_width - 12.0).abs() < 1e-4);
        // its middle on the canvas's middle (the canvas fits the visible area), pivot there too
        let m = l.matrix_at(0, 24, false).apply(Vec2::new(s / 2.0, s / 2.0));
        assert!(m.distance(Vec2::new(200.0, 150.0)) < 1.5, "{m:?}");
        let pivot = l.transform.pivot.unwrap();
        assert!(pivot.distance(Vec2::new(s / 2.0, s / 2.0)) < 1e-3, "{pivot:?}");
        // one undo step takes it away
        assert!(e.undo());
        assert_eq!(names(&e), [("Layer 1".to_owned(), 0, false)]);
    }

    #[test]
    fn the_size_is_the_visible_sides_share_as_it_shows() {
        // zoomed in twice as far, the same share of the screen is half as many canvas pixels
        let mut e = editor();
        let s0 = 0.4 * 300.0 * 2.0 / e.view().zoom();
        e.gesture(Vec2::new(500.0, 400.0), Vec2::ZERO, 2.0, 0.0);
        assert!(e.add_shape(ShapePreset::Ellipse));
        let d = e.current_drawing().unwrap();
        let art = d.layers[0].path.as_ref().unwrap();
        let right = art.shape.subpaths[0].points[1].at;
        assert!((right.x - s0 / 2.0).abs() < 0.05, "{right:?} {s0}");
        // the stroke width doesn't follow the zoom
        assert!((art.shape.stroke_width - 12.0).abs() < 1e-4);
    }

    #[test]
    fn the_star_is_as_large_as_the_apps_on_the_same_screen() {
        // the app on the iPad (2026-11-25): no panels, the canvas view 1034 x 624 points, a 1920 x
        // 1080 canvas shown 932 points wide; its star's outer radius 257.2214 pixels (so 514.44
        // across), stroke width 24.96, pivot (257.22, 257.22) in its own space, placed at (960, 540)
        let mut e = Editor::new(Project::new("t", 1920, 1080, 24));
        e.set_viewport(Viewport { width: 2068.0, height: 1248.0, density: 2.0, insets: [0.0; 4] });
        let shown = 1920.0 * e.view().zoom() / 2.0;
        assert!((shown - 932.0).abs() < 1.0, "{shown}");
        assert!(e.add_shape(ShapePreset::Star));
        let d = e.current_drawing().unwrap();
        let l = &d.layers[0];
        let art = l.path.as_ref().unwrap();
        let top = art.shape.subpaths[0].points[0].at;
        let s = 2.0 * top.x;
        assert!((s - 514.44).abs() < 1.0, "{s}");
        assert!((art.shape.stroke_width - 24.96).abs() < 1e-3);
        assert!(l.transform.pivot.unwrap().distance(Vec2::new(s / 2.0, s / 2.0)) < 1e-3);
        assert!(l.transform.position.distance(Vec2::new(960.0, 540.0)) < 0.5, "{:?}", l.transform.position);
        // by ink, in the layer's own space: the app's star (its points as its file keeps them)
        // covers x 12.59 ... 501.85, y 0 ... 465.32
        let r = l.pixels.bounds();
        let px = l.pixels.read_rect(r);
        let (w, mut lo, mut hi) = (r.width() as usize, (i32::MAX, i32::MAX), (i32::MIN, i32::MIN));
        for (k, p) in px.chunks(4).enumerate() {
            if p[3] > 127 {
                let (x, y) = (r.x0 + (k % w) as i32, r.y0 + (k / w) as i32);
                lo = (lo.0.min(x), lo.1.min(y));
                hi = (hi.0.max(x), hi.1.max(y));
            }
        }
        let ink = (lo.0 as f32, lo.1 as f32, hi.0 as f32 + 1.0, hi.1 as f32 + 1.0);
        let theirs = (12.59, 0.0, 501.85, 465.32);
        for (a, b) in [(ink.0, theirs.0), (ink.1, theirs.1), (ink.2, theirs.2), (ink.3, theirs.3)] {
            assert!((a - b).abs() <= 1.5, "ours {ink:?} theirs {theirs:?}");
        }
    }

    #[test]
    fn a_rounded_rectangle_keeps_its_rounding_in_proportion() {
        let mut e = editor();
        assert!(e.add_shape(ShapePreset::RoundedRect));
        let d = e.current_drawing().unwrap();
        let art = d.layers[0].path.as_ref().unwrap();
        assert_eq!(art.corners.len(), 4);
        // 15 of the preset's 100, so 0.15 of the size
        let s = 0.4 * 300.0 * 2.0 / e.view().zoom();
        assert!(art.corners.values().all(|r| (r - 0.15 * s).abs() < 1e-3), "{:?}", art.corners);
    }

    #[test]
    fn shapes_go_into_a_selected_group_or_beside_a_layer_in_one() {
        let mut e = editor();
        let mut p = Project::new("t", 400, 300, 24);
        let mut group = p.new_layer_group("Layer 2");
        group.group = Some(Group { collapsed: false, ..Group::default() });
        let mut inner = p.new_drawing_layer("Layer 3");
        inner.depth = 1;
        let d = &mut p.scenes[0].layers[0].drawings[0];
        d.layers.insert(0, inner);
        d.layers.insert(0, group);
        d.settle_groups();
        e.open(p, &Default::default());
        e.set_viewport(Viewport { width: 1000.0, height: 800.0, density: 2.0, insets: [100.0; 4] });
        // the group chosen: at its top
        e.select_drawing_layer(0);
        assert!(e.add_shape(ShapePreset::Star));
        assert_eq!(
            names(&e)[..3],
            [("Layer 2".into(), 0, false), ("Shape 1".into(), 1, true), ("Layer 3".into(), 1, false)]
        );
        // a layer inside it chosen: right above that layer
        e.select_drawing_layer(2);
        assert!(e.add_shape(ShapePreset::Heart));
        assert_eq!(names(&e)[2..4], [("Shape 2".into(), 1, true), ("Layer 3".into(), 1, false)]);
        assert_eq!(e.selected_drawing_layer(), 2);
    }

    /// Add Shape's triangle has its point above its box's top (its middle on the box's): in the
    /// layer's own space that is past the canvas's top, and its picture still holds it, as far up as
    /// the shape goes (the tester's flat-topped triangle). A star and a heart likewise.
    #[test]
    fn a_shape_added_keeps_its_points_past_the_layers_canvas() {
        for preset in [ShapePreset::Triangle, ShapePreset::Star, ShapePreset::Heart] {
            let mut e = editor();
            assert!(e.add_shape(preset));
            let l = &e.current_drawing().unwrap().layers[0];
            let art = l.path.as_ref().unwrap().drawn.bounds();
            let painted = l.pixels.content_bounds();
            if preset == ShapePreset::Triangle {
                assert!(art.y0 < 0, "{art:?}");
            }
            // the picture reaches the shape's top and left (within its edge's anti-aliasing)
            assert!(painted.y0 <= art.y0 + 2 && painted.x0 <= art.x0 + 2, "{preset:?}: {painted:?} in {art:?}");
            assert!(painted.y1 >= art.y1 - 2 && painted.x1 >= art.x1 - 2, "{preset:?}: {painted:?} in {art:?}");
        }
    }

    #[test]
    fn create_vector_groups_wraps_a_top_level_shape_in_an_open_group() {
        let mut e = editor();
        e.set_create_vector_groups(true);
        assert!(e.add_shape(ShapePreset::Triangle));
        let rows: Vec<_> = e.drawing_layers().iter().map(|l| (l.name.clone(), l.depth, l.group, l.collapsed)).collect();
        assert_eq!(
            rows,
            [
                ("Layer 2".to_owned(), 0, true, false),
                ("Shape 1".to_owned(), 1, false, false),
                ("Layer 1".to_owned(), 0, false, false)
            ]
        );
        assert_eq!(e.selected_drawing_layer(), 1);
    }

    #[test]
    fn an_empty_frame_gets_a_drawing_and_a_locked_layer_takes_no_shape() {
        let mut e = editor();
        e.go_to_frame(5);
        assert!(e.current_drawing().is_none());
        assert!(e.add_shape(ShapePreset::Diamond));
        assert_eq!(names(&e), [("Shape 1".to_owned(), 0, true), ("Layer 1".to_owned(), 0, false)]);
        let mut e = editor();
        e.set_drawing_layer_locked(0, true);
        assert!(!e.add_shape(ShapePreset::Diamond));
        assert_eq!(e.tool(), Tool::Brush);
        assert_eq!(names(&e), [("Layer 1".to_owned(), 0, false)]);
    }

    #[test]
    fn each_preset_has_a_picture_the_size_it_shows() {
        for p in ShapePreset::ALL {
            let px = preset_picture(p, 120);
            assert_eq!(px.len(), 120 * 120 * 4);
            // the painted columns and rows match its size in the 60-unit box (2 pixels a unit)
            let painted = |x: usize, y: usize| px[(y * 120 + x) * 4 + 3] > 127;
            let cols = (0..120).filter(|&x| (0..120).any(|y| painted(x, y))).count() as f32;
            let rows = (0..120).filter(|&y| (0..120).any(|x| painted(x, y))).count() as f32;
            let (w, h) = p.icon_size();
            assert!((cols - 2.0 * w).abs() <= 2.0 && (rows - 2.0 * h).abs() <= 2.0, "{p:?} {cols} × {rows}");
        }
    }
}
