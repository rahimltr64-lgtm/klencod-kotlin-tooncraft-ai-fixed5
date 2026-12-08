//! The project's own clips as the Library handles them: one put into a clip as a symbol (a new row
//! named after it, holding one drawing that shows it, centred on the canvas and shrunk to fit), new
//! empty clips, copies and deletion.

use crate::colour::Rgba;
use crate::geom::Vec2;
use crate::groups;
use crate::project::{AnimationLayer, Clip, Drawing, DrawingLayer, Id, Project, take_in};
use crate::symbol::{Symbol, SymbolPictures};
use crate::transform::Transform;

/// Where a clip put in as a symbol lands, and what decides its drawing's frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InsertAt {
    /// The selected row (none: no row is selected).
    pub selected: Option<usize>,
    /// The current frame (from 1).
    pub frame: u32,
    /// New drawings start on the first frame (else on the current frame).
    pub first_frame: bool,
    /// The default drawing length, what a one-frame clip's drawing lasts.
    pub drawing_length: u32,
    /// Centred and fitted by its whole canvas, not by what its first frame shows: a picture taken
    /// in, whose layer covers the whole picture, its see-through parts too.
    pub whole_canvas: bool,
}

/// The box round what `clip` shows at frame `frame` (from 1), in its own pixels (`[x0, y0, x1,
/// y1]`): every visible layer of every visible row's drawing there, as it lies; none when nothing
/// is drawn.
pub fn content_bounds(clip: &Clip, frame: u32) -> Option<[f32; 4]> {
    let times = clip.row_times(frame);
    let mut b = None;
    for (row, time) in clip.layers.iter().zip(times) {
        let Some(time) = time.filter(|_| row.visible && !row.is_group()) else { continue };
        let Some(d) = row.drawing_at(time.frame).and_then(|j| row.drawings.get(j)) else { continue };
        let local = i64::from(time.frame) - i64::from(d.start);
        for l in d.layers.iter().filter(|l| l.visible && !l.is_group()) {
            let painted = l.content_bounds();
            take_in(&mut b, row.world_at(l, &time, local, clip.fps, false), painted);
        }
    }
    b.filter(|[x0, y0, x1, y1]| x1 > x0 && y1 > y0)
}

/// Where a new row goes above the selected row `selected` of `layers` (top first), and its depth:
/// right above it in its group; with none, at the top. A top-level group takes the new row inside
/// it, as many of its own rows up from its bottom as the group's place among the top-level rows
/// counted from the bottom (the paper's row the first), plus one.
pub fn insert_place(layers: &[AnimationLayer], selected: Option<usize>) -> (usize, usize) {
    let Some((sel, row)) = selected.and_then(|i| layers.get(i).map(|r| (i, r))) else { return (0, 0) };
    if row.depth > 0 || !row.is_group() {
        return (sel, row.depth);
    }
    let tops: Vec<usize> = (0..layers.len()).filter(|&k| layers.get(k).is_some_and(|r| r.depth == 0)).collect();
    let place = tops.iter().position(|&k| k == sel).unwrap_or(0);
    // its place among the top-level rows from the bottom, the paper's row being the first
    let from_bottom = tops.len() - place;
    let children = groups::children(layers, sel);
    let below = (from_bottom + 1).min(children.len());
    let at = match children.len().checked_sub(1 + below).and_then(|k| children.get(k)) {
        // right under the child `below` rows up from the bottom: past its block
        Some(&child) => groups::block_end(layers, child),
        None => sel + 1,
    };
    (at, row.depth + 1)
}

/// How many frames a drawing showing symbol `s` once lasts in a clip at `fps`: its frames at its
/// rate counted at `fps` (cut to whole frames, at least one); a one-frame symbol lasts
/// `drawing_length`.
pub fn symbol_span(s: &Symbol, fps: u32, drawing_length: u32) -> u32 {
    let n = s.clip.length();
    if n <= 1 {
        return drawing_length.max(1);
    }
    let span = f64::from(fps.max(1)) / f64::from(s.clip.fps.max(1)) * f64::from(n);
    if span.is_finite() { (span.trunc() as u32).max(1) } else { 1 }
}

/// The box a clip put into `clip` (whose canvas is `canvas`) at frame `frame` is centred and fitted
/// in (`[x0, y0, x1, y1]`): the canvas, or with a camera what the camera frames there (the box round
/// its corners).
pub fn insert_target(clip: &Clip, canvas: (u32, u32), frame: u32) -> [f32; 4] {
    let whole = [0.0, 0.0, canvas.0.max(1) as f32, canvas.1.max(1) as f32];
    let Some((cam, m)) = clip.camera_at(frame.max(1)) else { return whole };
    let corners = crate::camera::corners(&cam, m);
    if !corners.iter().all(|c| c.is_finite()) {
        return whole;
    }
    let inf = f32::INFINITY;
    let [x0, y0, x1, y1] = corners
        .iter()
        .fold([inf, inf, -inf, -inf], |[x0, y0, x1, y1], c| [x0.min(c.x), y0.min(c.y), x1.max(c.x), y1.max(c.y)]);
    if x1 - x0 < 1e-3 || y1 - y0 < 1e-3 { whole } else { [x0, y0, x1, y1] }
}

impl Project {
    /// A symbol layer "Layer 1" showing symbol clip `id`, placed in `target` (`[x0, y0, x1, y1]`,
    /// see [`insert_target`]): what its first frame shows (its whole canvas when that is empty or
    /// with `whole_canvas`, a picture taken in; the camera's rectangle when it has a camera, what
    /// the layer then shows) centred on the target, at its size or shrunk to fit it, never
    /// enlarged. None when there is no such clip.
    pub fn placed_symbol_layer(&mut self, id: Id, target: [f32; 4], whole_canvas: bool) -> Option<DrawingLayer> {
        let s = self.symbol(id)?;
        let whole = [0.0, 0.0, s.width.max(1) as f32, s.height.max(1) as f32];
        let [x0, y0, x1, y1] = match s.clip.camera_at(1) {
            Some((cam, _)) => [0.0, 0.0, cam.width.max(1) as f32, cam.height.max(1) as f32],
            None if whole_canvas => whole,
            None => content_bounds(&s.clip, 1).unwrap_or(whole),
        };
        let (cw, ch) = (x1 - x0, y1 - y0);
        let [tx0, ty0, tx1, ty1] = target;
        let (tw, th) = ((tx1 - tx0).max(1e-3), (ty1 - ty0).max(1e-3));
        let k = if cw <= tw && ch <= th { 1.0 } else { (tw / cw).min(th / ch) };
        let mut layer = self.new_symbol_layer("Layer 1", id, Vec2::new((x0 + x1) / 2.0, (y0 + y1) / 2.0));
        let middle = Vec2::new((tx0 + tx1) / 2.0, (ty0 + ty1) / 2.0);
        layer.transform = Transform { position: middle, scale: Vec2::new(k, k), ..layer.transform };
        Some(layer)
    }

    /// Symbol clip `id` put into `clip` (whose canvas is `canvas`) as the Library puts it: a new
    /// row named after it, placed by [`insert_place`], holding one drawing from the current frame
    /// (or the first) that shows the clip once ([`symbol_span`], at least up to the current
    /// frame), whose one layer is the symbol layer of [`Project::placed_symbol_layer`]. The new
    /// row's place; none when there is no such clip.
    pub fn insert_symbol_row(&mut self, clip: &mut Clip, canvas: (u32, u32), id: Id, at: InsertAt) -> Option<usize> {
        let s = self.symbol(id)?;
        let (name, span) = (s.clip.name.clone(), symbol_span(s, clip.fps, at.drawing_length));
        let layer = self.placed_symbol_layer(id, insert_target(clip, canvas, at.frame), at.whole_canvas)?;
        let frame = at.frame.max(1);
        let start = if at.first_frame { 1 } else { frame };
        let end = frame.max(start.saturating_add(span - 1));
        let mut row = self.new_animation_layer(&name);
        row.drawings = vec![Drawing { id: self.new_id(), start, length: end - start + 1, layers: vec![layer] }];
        let (place, depth) = insert_place(&clip.layers, at.selected);
        row.depth = depth;
        let place = place.min(clip.layers.len());
        clip.layers.insert(place, row);
        clip.settle_groups();
        Some(place)
    }

    /// A new empty clip `name` of `size` at `fps` (no scene): a white paper and one row "Layer 1"
    /// with no drawings. Its id.
    pub fn new_clip(&mut self, name: &str, size: (u32, u32), fps: u32) -> Id {
        let mut row = self.new_animation_layer("Layer 1");
        row.drawings.clear();
        let id = self.new_id();
        let clip = Clip {
            id,
            name: name.to_owned(),
            fps: fps.clamp(crate::project::MIN_FPS, crate::project::MAX_FPS),
            layers: vec![row],
            background: Rgba::WHITE,
            background_visible: true,
            background_infinite: false,
            background_in_symbols: false,
            paper: Default::default(),
            thumbnail_frame: 1,
            hierarchy: Default::default(),
            markers: Vec::new(),
            exact_fps: None,
        };
        let (w, h) = size;
        let side = |v: u32| v.clamp(crate::project::MIN_SIDE, crate::project::MAX_SIDE);
        self.symbols.push(Symbol { clip: clip.into(), width: side(w), height: side(h) });
        id
    }

    /// A copy of symbol clip `id` named "<its name> Copy", everything in it with new ids, listed
    /// right after it. The copy's id.
    pub fn duplicate_symbol(&mut self, id: Id) -> Option<Id> {
        let at = self.symbols.iter().position(|s| s.clip.id == id)?;
        let mut copy = self.symbols.get(at)?.clone();
        self.renew_clip(&mut copy.clip);
        let new = copy.clip.id;
        self.symbols.insert(at + 1, copy);
        Some(new)
    }

    /// A copy of scene `index` under the same name (a scene's copy takes no " Copy"), everything in
    /// it with new ids, listed right after it. The copy's place.
    pub fn duplicate_scene(&mut self, index: usize) -> Option<usize> {
        let mut copy = self.scenes.get(index)?.clone();
        let name = copy.name.clone();
        self.renew_clip(&mut copy);
        copy.name = name;
        self.scenes.insert(index + 1, copy);
        Some(index + 1)
    }

    /// `clip` made a copy: named "<its name> Copy", it and everything in it given new ids, the
    /// transform hierarchy following them.
    fn renew_clip(&mut self, clip: &mut Clip) {
        clip.id = self.new_id();
        clip.name = format!("{} Copy", clip.name);
        self.renew_effects(&mut clip.paper.effects);
        let mut renewed: Vec<(Id, Id)> = Vec::new();
        for row in &mut clip.layers {
            let was = row.id;
            row.id = self.new_id();
            renewed.push((was, row.id));
            self.renew_effects(&mut row.effects);
            for d in &mut row.drawings {
                d.id = self.new_id();
                for l in &mut d.layers {
                    l.id = self.new_id();
                    self.renew_effects(&mut l.effects);
                }
            }
        }
        // the transform hierarchy over the copies (ids it doesn't know kept)
        clip.hierarchy =
            clip.hierarchy.remapped(|id| Some(renewed.iter().find(|(was, _)| *was == id).map_or(id, |(_, now)| *now)));
        clip.settle_groups();
    }

    /// Takes symbol clip `id` out of the project. Symbol layers showing it are left as they are and
    /// show nothing. Whether there was one.
    pub fn delete_symbol(&mut self, id: Id) -> bool {
        let before = self.symbols.len();
        self.symbols.retain(|s| s.clip.id != id);
        self.symbols.len() != before
    }

    /// Gives the symbol layers of the drawings of row `row` of `clip` (on `canvas`) that cover
    /// `frame` the pictures they show there.
    pub fn show_row_symbols(&self, clip: &mut Clip, row: usize, frame: u32, canvas: (u32, u32)) {
        let (rate, outer) = (clip.rate(), clip.id);
        let Some(d) = clip.layers.get_mut(row).and_then(|r| r.drawings.iter_mut().find(|d| d.covers(frame))) else {
            return;
        };
        let local = i64::from(frame) - i64::from(d.start);
        let mut pictures = SymbolPictures::of(&self.file);
        crate::symbol::show_drawing(&self.symbols, rate, canvas, d, local, &mut pictures, &mut vec![outer]);
    }

    /// A new clip `name` of a picture taken in: `size` at `fps`, a white paper and one row "Layer
    /// 1" holding a drawing a frame of the picture (`frames`: each one's straight RGBA pixels, the
    /// size's, and how many frames it lasts), one after another from frame 1. Its id.
    pub fn picture_clip(&mut self, name: &str, size: (u32, u32), fps: u32, frames: &[(Vec<u8>, u32)]) -> Id {
        let id = self.new_clip(name, size, fps);
        let (w, h) = self.symbol(id).map_or((1, 1), |s| (s.width, s.height));
        let mut start = 1u32;
        let mut drawings = Vec::new();
        for (rgba, length) in frames {
            let mut d = self.new_drawing(start, (*length).max(1));
            if let Some(l) = d.layers.first_mut() {
                l.pixels = crate::raster::Raster::new(w, h);
                let premultiplied: Vec<u8> = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|&[r, g, b, a]| {
                        let m = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
                        [m(r), m(g), m(b), a]
                    })
                    .collect();
                l.pixels.paste(0, 0, w, h, &premultiplied);
            }
            start = start.saturating_add(d.length);
            drawings.push(d);
        }
        if let Some(row) = self.symbol_mut(id).and_then(|s| s.clip.layers.first_mut()) {
            row.drawings = drawings;
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour::Rgba;

    #[test]
    fn a_picture_taken_in_is_a_clip_of_its_frames_one_after_another() {
        let mut p = Project::new("P", 200, 100, 24);
        let red: Vec<u8> = [255, 0, 0, 255].repeat(6);
        let half: Vec<u8> = [0, 0, 255, 128].repeat(6);
        let id = p.picture_clip("Sprite", (3, 2), 12, &[(red, 1), (half, 3)]);
        let s = p.symbol(id).unwrap();
        assert_eq!((s.clip.name.as_str(), s.width, s.height, s.clip.fps), ("Sprite", 3, 2, 12));
        let row = &s.clip.layers[0];
        let spans: Vec<(u32, u32)> = row.drawings.iter().map(|d| (d.start, d.length)).collect();
        assert_eq!(spans, [(1, 1), (2, 3)]);
        assert_eq!(s.clip.length(), 4);
        // kept premultiplied, as every picture is
        let px = row.drawings[1].layers[0].pixels.pixel(2, 1);
        assert_eq!(px, [0, 0, 128, 128]);
        assert_eq!(row.drawings[0].layers[0].pixels.pixel(0, 0), [255, 0, 0, 255]);
    }

    /// A project of 200 × 100 at 24 fps whose symbol "Walk" (100 × 50 at `fps`) has a red block
    /// at (10, 10)–(30, 20) on its first frame and drawings over `frames` frames.
    fn project(fps: u32, frames: u32) -> (Project, Id) {
        let mut p = Project::new("P", 200, 100, 24);
        let id = p.new_clip("Walk", (100, 50), fps);
        let mut d = p.new_drawing(1, frames);
        if let Some(l) = d.layers.first_mut() {
            let block: Vec<u8> = (0..20 * 10).flat_map(|_| [255, 0, 0, 255]).collect();
            l.pixels.paste(10, 10, 20, 10, &block);
        }
        if let Some(r) = p.symbol_mut(id).and_then(|s| s.clip.layers.first_mut()) {
            r.drawings.push(d);
        }
        (p, id)
    }

    fn at(selected: Option<usize>, frame: u32) -> InsertAt {
        InsertAt { selected, frame, first_frame: false, drawing_length: 1, whole_canvas: false }
    }

    #[test]
    fn a_clip_goes_in_as_a_row_named_after_it_above_the_selected_one_centred_and_once_long() {
        let (mut p, id) = project(12, 6);
        let mut scene = p.scenes[0].clone();
        let below = p.new_animation_layer("Below");
        scene.layers.push(below);
        // the selected row is "Below" (index 1): the new row goes right above it
        let place = p.insert_symbol_row(&mut scene, (200, 100), id, at(Some(1), 5)).unwrap();
        assert_eq!(place, 1);
        let row = &scene.layers[1];
        assert_eq!(row.name, "Walk");
        assert_eq!(scene.layers[2].name, "Below");
        // 6 frames at 12 fps last 12 frames at 24, from the current frame
        assert_eq!((row.drawings[0].start, row.drawings[0].length), (5, 12));
        let l = &row.drawings[0].layers[0];
        assert_eq!(l.name, "Layer 1");
        assert_eq!(l.symbol.as_ref().map(|u| (u.clip, u.time, u.own_rate, u.looping)), Some((id, 1, true, true)));
        // the block's middle (20, 15) lands on the canvas's middle, unscaled
        assert_eq!(l.transform.pivot, Some(Vec2::new(20.0, 15.0)));
        assert_eq!(l.transform.position, Vec2::new(100.0, 50.0));
        assert_eq!(l.transform.scale, Vec2::new(1.0, 1.0));
    }

    #[test]
    fn a_larger_clip_is_shrunk_to_fit_and_an_empty_one_centres_its_canvas() {
        let mut p = Project::new("P", 200, 100, 24);
        let big = p.new_clip("Big", (800, 200), 24);
        let mut scene = p.scenes[0].clone();
        p.insert_symbol_row(&mut scene, (200, 100), big, at(Some(0), 1)).unwrap();
        let t = scene.layers[0].drawings[0].layers[0].transform;
        // nothing drawn: its whole canvas, 800 × 200 into 200 × 100: a quarter
        assert_eq!(t.pivot, Some(Vec2::new(400.0, 100.0)));
        assert_eq!(t.scale, Vec2::new(0.25, 0.25));
        // an empty clip is one frame long: the default drawing length
        let d = &scene.layers[0].drawings[0];
        assert_eq!((d.start, d.length), (1, 1));
        let mut scene = p.scenes[0].clone();
        p.insert_symbol_row(&mut scene, (200, 100), big, InsertAt { drawing_length: 3, ..at(Some(0), 4) }).unwrap();
        let d = &scene.layers[0].drawings[0];
        assert_eq!((d.start, d.length), (4, 3));
    }

    #[test]
    fn with_a_camera_a_clip_is_centred_and_fitted_on_what_the_camera_frames() {
        let (mut p, id) = project(24, 1);
        let mut scene = p.scenes[0].clone();
        // the scene's camera: 50 × 25, its middle at (150, 30), zoomed out twice (100 × 50 framed)
        let mut cam = p.new_camera_row((200, 100));
        let c = crate::camera::Camera::new(50, 25);
        cam.camera = Some(c);
        cam.transform =
            Transform { position: Vec2::new(150.0, 30.0), scale: Vec2::new(2.0, 2.0), ..c.placed_on((50, 25)) };
        scene.layers.insert(0, cam);
        assert_eq!(insert_target(&scene, (200, 100), 1), [100.0, 5.0, 200.0, 55.0]);
        p.insert_symbol_row(&mut scene, (200, 100), id, at(Some(1), 1)).unwrap();
        let t = scene.layers[1].drawings[0].layers[0].transform;
        // the block's middle on the camera's middle, unscaled (20 × 10 fits 100 × 50)
        assert_eq!(
            (t.pivot, t.position, t.scale),
            (Some(Vec2::new(20.0, 15.0)), Vec2::new(150.0, 30.0), Vec2::new(1.0, 1.0))
        );
        // a clip of its own with a 400 × 100 camera: the camera's rectangle fitted (a half)
        let big = p.new_clip("Framed", (800, 200), 24);
        let mut inner = p.new_camera_row((800, 200));
        let c = crate::camera::Camera::new(400, 100);
        inner.camera = Some(c);
        inner.transform = c.placed_on((800, 200));
        p.symbol_mut(big).unwrap().clip.layers.insert(0, inner);
        let mut scene = p.scenes[0].clone();
        p.insert_symbol_row(&mut scene, (200, 100), big, at(Some(0), 1)).unwrap();
        let t = scene.layers[0].drawings[0].layers[0].transform;
        assert_eq!(
            (t.pivot, t.position, t.scale),
            (Some(Vec2::new(200.0, 50.0)), Vec2::new(100.0, 50.0), Vec2::new(0.5, 0.5))
        );
        // no camera, or a flat one: the canvas
        assert_eq!(insert_target(&p.scenes[0], (200, 100), 1), [0.0, 0.0, 200.0, 100.0]);
    }

    #[test]
    fn from_the_first_frame_the_drawing_still_reaches_the_current_frame() {
        let (mut p, id) = project(24, 3);
        let mut scene = p.scenes[0].clone();
        p.insert_symbol_row(&mut scene, (200, 100), id, InsertAt { first_frame: true, ..at(Some(0), 7) }).unwrap();
        let d = &scene.layers[0].drawings[0];
        assert_eq!((d.start, d.length), (1, 7));
        let mut scene = p.scenes[0].clone();
        p.insert_symbol_row(&mut scene, (200, 100), id, InsertAt { first_frame: true, ..at(Some(0), 2) }).unwrap();
        let d = &scene.layers[0].drawings[0];
        assert_eq!((d.start, d.length), (1, 3));
    }

    #[test]
    fn rows_land_beside_a_row_in_a_group_on_top_with_none_and_inside_a_top_level_group() {
        let mut p = Project::new("P", 200, 100, 24);
        let mut layers = Vec::new();
        // top first: A, G (holding C1, C2, C3), B
        let a = p.new_animation_layer("A");
        layers.push(a);
        let g = p.new_row_group("G");
        layers.push(g);
        for name in ["C1", "C2", "C3"] {
            let mut c = p.new_animation_layer(name);
            c.depth = 1;
            layers.push(c);
        }
        let b = p.new_animation_layer("B");
        layers.push(b);
        // none selected: the top
        assert_eq!(insert_place(&layers, None), (0, 0));
        // a row in the group: right above it, in the group
        assert_eq!(insert_place(&layers, Some(3)), (3, 1));
        // a top-level row: right above it
        assert_eq!(insert_place(&layers, Some(5)), (5, 0));
        // the group is second from the bottom of three top-level rows (the paper first): place 2
        // from the bottom, so three of its rows up, capped at its three: on top of them
        assert_eq!(insert_place(&layers, Some(1)), (2, 1));
        // with A gone the group is the top one of two, place 2: still above all three
        let fewer: Vec<AnimationLayer> = layers[1..].to_vec();
        assert_eq!(insert_place(&fewer, Some(0)), (1, 1));
        // the group at the bottom (place 1): two of its rows up, above C2, under C1
        let mut bottom = vec![layers[5].clone()];
        bottom.extend_from_slice(&layers[1..5]);
        assert_eq!(insert_place(&bottom, Some(1)), (3, 1));
    }

    #[test]
    fn a_new_clip_is_an_empty_row_on_white_and_copies_and_deletion_keep_the_rest() {
        let (mut p, id) = project(24, 2);
        let fresh = p.new_clip("Unnamed", (640, 480), 12);
        let s = p.symbol(fresh).unwrap();
        assert_eq!((s.width, s.height, s.clip.fps, s.clip.name.as_str()), (640, 480, 12, "Unnamed"));
        assert_eq!(s.clip.layers.len(), 1);
        assert_eq!(s.clip.layers[0].name, "Layer 1");
        assert!(s.clip.layers[0].drawings.is_empty());
        assert!(s.clip.background_visible && s.clip.background == Rgba::WHITE);
        assert!(p.scenes.iter().all(|c| c.id != fresh));

        let copy = p.duplicate_symbol(id).unwrap();
        let names: Vec<&str> = p.symbols.iter().map(|s| s.clip.name.as_str()).collect();
        assert_eq!(names, ["Walk", "Walk Copy", "Unnamed"]);
        let (a, b) = (p.symbol(id).unwrap(), p.symbol(copy).unwrap());
        assert_eq!(a.clip.layers[0].drawings[0].layers[0].pixels, b.clip.layers[0].drawings[0].layers[0].pixels);
        assert_ne!(a.clip.layers[0].id, b.clip.layers[0].id);
        assert_ne!(a.clip.layers[0].drawings[0].layers[0].id, b.clip.layers[0].drawings[0].layers[0].id);

        assert!(p.delete_symbol(id));
        assert!(!p.delete_symbol(id));
        assert!(p.symbol(id).is_none() && p.symbol(copy).is_some());
    }
}
