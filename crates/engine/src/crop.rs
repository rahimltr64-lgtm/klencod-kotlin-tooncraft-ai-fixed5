//! Cropping a clip: its canvas becomes a window of the old one (a rectangle in whole pixels, which
//! may reach past the old canvas), everything in it showing where it showed in that window.
//!
//! Each picture becomes the new canvas's size, its pixels moved with the window (what falls
//! outside is lost); what is drawn from content of its own (vector shapes, paths, text) is drawn
//! again at the new size. Things at the top of the clip (rows that are groups, cameras or
//! transform layers, and the layers of other rows that sit in no group) move by the window's
//! offset, their position keys with them; a picture's transform takes the move its pixels made
//! (its pivot moving with them) so it shows where it did.
//!
//! The points effects keep follow what moved in their space, each with its keys. A mesh's points
//! are in a layer's own space (they move with a picture's pixels) or, for a group of layers, a
//! row or a group of rows, on the canvas (they move by the offset). The bones with no parent are
//! in their host's own space: they move with a picture's pixels and with what a top-level row
//! shows (it has no transform of its own to take the move); where a transform took the move
//! (groups, shapes, text, rows inside a group of rows) they stay. A warp's and a perspective's
//! points are fractions of the box round what they bend, so they follow it as they are.

use crate::bones::Bones;
use crate::effects::{Effect, EffectKind, mesh};
use crate::geom::Vec2;
use crate::keyframes::{self, KeyValue, Keyframes};
use crate::project::{Clip, DrawingLayer};
use crate::raster::Raster;
use crate::transform::Transform;

/// The largest side a crop gives a canvas.
pub const MOST_SIDE: u32 = 4096;

/// A crop's window on a canvas: its top left (whole pixels, anywhere) and its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Window {
    /// The whole canvas `size`.
    pub fn whole((width, height): (u32, u32)) -> Window {
        Window { x: 0, y: 0, width, height }
    }

    /// Kept to sizes a crop allows: 1 to [`MOST_SIDE`] a side.
    pub fn clamped(self) -> Window {
        Window { width: self.width.clamp(1, MOST_SIDE), height: self.height.clamp(1, MOST_SIDE), ..self }
    }

    fn offset(self) -> Vec2 {
        Vec2::new(self.x as f32, self.y as f32)
    }
}

/// Moves the position (and its keys) of a transform by `by`.
fn move_position(t: &mut Transform, keys: &mut Keyframes, by: Vec2) {
    t.position = t.position + by;
    for c in &mut keys.channels {
        for k in &mut c.keys {
            match (&mut k.value, c.id.as_str()) {
                (KeyValue::Point { at, .. }, keyframes::POSITION) => *at = *at + by,
                (KeyValue::Float(v), keyframes::POSITION_X) => *v += by.x,
                (KeyValue::Float(v), keyframes::POSITION_Y) => *v += by.y,
                _ => {}
            }
        }
    }
}

/// Adds `by` to the values of float channels in `keys` that `axis` picks out: `Some(true)` for
/// an x, `Some(false)` for a y.
fn move_floats(keys: &mut Keyframes, by: Vec2, axis: impl Fn(&str) -> Option<bool>) {
    for c in &mut keys.channels {
        let Some(x) = axis(&c.id) else { continue };
        let d = if x { by.x } else { by.y };
        for k in &mut c.keys {
            if let KeyValue::Float(v) = &mut k.value {
                *v += d;
            }
        }
    }
}

/// The bones of `rig` placed in the host's own space (those with no parent before them).
fn rootless(rig: &Bones) -> Vec<usize> {
    rig.bones.iter().enumerate().filter(|(i, b)| b.parent_index(*i).is_none()).map(|(i, _)| i).collect()
}

/// Which points of effects a move takes: meshes' (resting and shown), and rigs' bones with no
/// parent (their head's place).
#[derive(Clone, Copy)]
struct Points {
    meshes: bool,
    bones: bool,
}

/// Moves the points of `effects` that `which` names by `by`, with their keys.
fn move_points(effects: &mut [Effect], by: Vec2, which: Points) {
    for e in effects {
        match &mut e.kind {
            EffectKind::Mesh(m) if which.meshes => {
                for p in m.points.iter_mut().chain(m.shown.iter_mut()) {
                    *p = *p + by;
                }
                let n = m.points.len();
                move_floats(&mut e.keyframes, by, |id| mesh::channel_point(id).filter(|(_, i)| *i < n).map(|(x, _)| x));
            }
            EffectKind::Bones(rig) if which.bones => {
                let roots = rootless(rig);
                for &i in &roots {
                    if let Some(b) = rig.bones.get_mut(i) {
                        b.position = b.position + by;
                    }
                }
                move_floats(&mut e.keyframes, by, |id| {
                    let (name, i) = crate::bones::channel_bone(id)?;
                    let x = match name {
                        crate::bones::X => true,
                        crate::bones::Y => false,
                        _ => return None,
                    };
                    roots.contains(&i).then_some(x)
                });
            }
            _ => {}
        }
    }
}

/// Whether a transform only ever moves its content (no turn or scale, nor keys of them).
fn only_moves(t: &Transform, keys: &Keyframes) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() <= 1e-6;
    near(t.rotation, 0.0)
        && near(t.scale.x, 1.0)
        && near(t.scale.y, 1.0)
        && [keyframes::ROTATION, keyframes::SCALE_X, keyframes::SCALE_Y]
            .iter()
            .all(|id| keys.channel(id).is_none_or(|c| c.keys.is_empty()))
}

/// Whether a drawing layer's picture is painted (not drawn from content of its own).
fn painted(l: &DrawingLayer) -> bool {
    l.vector.is_none()
        && l.path.is_none()
        && l.text.is_none()
        && l.symbol.is_none()
        && l.group.is_none()
        && l.audio.is_none()
}

/// Crops one drawing layer to window `w`; `top`: it sits at the top of the clip (in no group).
fn crop_layer(l: &mut DrawingLayer, w: Window, top: bool) {
    let d = w.offset();
    if l.audio.is_some() {
        return;
    }
    if painted(l) {
        // the pixels move with the window; the transform takes the move so the picture shows
        // where it did (at the top, a transform that only moves already does)
        let mut px = Raster::new(w.width, w.height);
        if let Some((r, bytes)) = l.pixels.cropped() {
            px.paste(r.x0 - w.x, r.y0 - w.y, r.width(), r.height(), &bytes);
        }
        l.pixels = px;
        move_points(&mut l.effects, Vec2::ZERO - d, Points { meshes: true, bones: true });
        if !(top && only_moves(&l.transform, &l.keyframes)) {
            l.transform.pivot = Some(l.transform.pivot.unwrap_or(Vec2::ZERO) - d);
            if top {
                move_position(&mut l.transform, &mut l.keyframes, Vec2::ZERO - d);
            }
        }
        return;
    }
    if top {
        move_position(&mut l.transform, &mut l.keyframes, Vec2::ZERO - d);
    }
    // a group's mesh is on the canvas
    if l.is_group() {
        move_points(&mut l.effects, Vec2::ZERO - d, Points { meshes: true, bones: false });
    }
    // what is drawn from content of its own is drawn again at the new size
    l.pixels = Raster::new(w.width, w.height);
    l.redraw();
}

/// Crops `clip` to window `w` (kept to the sizes a crop allows): see the module's notes.
pub fn crop_clip(clip: &mut Clip, w: Window) {
    let w = w.clamped();
    let d = w.offset();
    for row in &mut clip.layers {
        let top_row = row.depth == 0 && row.followed.is_none();
        let placed = row.group.is_some() || row.camera.is_some() || row.transform_layer.is_some();
        if top_row && placed {
            move_position(&mut row.transform, &mut row.keyframes, Vec2::ZERO - d);
        }
        // a row's (or group's) mesh is on the canvas; a top-level row's space is the canvas's
        move_points(&mut row.effects, Vec2::ZERO - d, Points { meshes: true, bones: top_row && !placed });
        for drawing in &mut row.drawings {
            for l in &mut drawing.layers {
                let top = top_row && l.depth == 0;
                crop_layer(l, w, top);
            }
        }
    }
    clip.settle_groups();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bones::{Bone, Bones, NONE, VectorSkinning};
    use crate::colour::Rgba;
    use crate::distort::{Perspective, Warp};
    use crate::easing::Easing;
    use crate::effects::{BONES, MESH, PERSPECTIVE, WARP};
    use crate::keyframes::FLOAT;
    use crate::project::{AnimationLayer, Id, Project};
    use crate::projfile::write_render as render_frame;

    /// The pixel at `x`, `y` of a straight RGBA picture `w` wide.
    fn at(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    /// The part of picture `px` (`w` wide) in window `win`, clear where it reaches past it.
    fn window(px: &[u8], (w, h): (u32, u32), win: Window) -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..win.height as i32 {
            for x in 0..win.width as i32 {
                let (sx, sy) = (x + win.x, y + win.y);
                if sx >= 0 && sy >= 0 && (sx as u32) < w && (sy as u32) < h {
                    out.extend(at(px, w, sx as u32, sy as u32));
                } else {
                    out.extend([0, 0, 0, 0]);
                }
            }
        }
        out
    }

    /// A project 120 × 90 (no paper) with a painted square.
    fn sample() -> Project {
        let mut p = Project::new("Crop", 120, 90, 24);
        let clip = &mut p.scenes[0];
        clip.background = Rgba::TRANSPARENT;
        let row = &mut clip.layers[0];
        row.drawings[0].layers[0].pixels.paste(40, 30, 10, 10, &[255; 400]);
        p
    }

    fn frame(p: &Project) -> Vec<u8> {
        render_frame(p, &p.scenes[0], 1, p.width, p.height)
    }

    #[test]
    fn a_painted_square_lands_where_the_window_shows_it() {
        let mut p = sample();
        let before = frame(&p);
        let win = Window { x: 30, y: 20, width: 50, height: 40 };
        crop_clip(&mut p.scenes[0], win);
        (p.width, p.height) = (win.width, win.height);
        let layer = &p.scenes[0].layers[0].drawings[0].layers[0];
        assert_eq!((layer.pixels.width(), layer.pixels.height()), (50, 40));
        assert_eq!(layer.pixels.painted_bounds(), crate::geom::IRect::new(10, 10, 20, 20));
        assert_eq!(layer.transform, Transform::default(), "a layer that only moves keeps its transform");
        assert_eq!(frame(&p), window(&before, (120, 90), win));
    }

    #[test]
    fn turned_moved_grouped_and_drawn_layers_show_as_they_did_in_the_window() {
        let mut p = sample();
        // a second row: a layer moved and turned about a pivot (its pixels inside the window in its
        // own space: a picture keeps what the window holds of it there)
        let mut row = p.new_animation_layer("Turned");
        {
            let l = &mut row.drawings[0].layers[0];
            l.pixels.paste(30, 25, 30, 12, &[200; 30 * 12 * 4]);
            l.transform = Transform {
                position: Vec2::new(70.0, 50.0),
                rotation: 0.4,
                scale: Vec2::new(1.2, 0.8),
                pivot: Some(Vec2::new(25.0, 16.0)),
                auto_pivot: false,
            };
        }
        p.scenes[0].layers.insert(0, row);
        // a text layer at the top, moved
        let mut text_row = p.new_animation_layer("Words");
        {
            let l = &mut text_row.drawings[0].layers[0];
            l.text = Some(crate::text::TextArt { text: "Ab".into(), size: 30.0, ..Default::default() });
            l.transform.position = Vec2::new(5.0, 40.0);
            l.redraw();
        }
        p.scenes[0].layers.insert(0, text_row);
        p.scenes[0].settle_groups();
        let before = frame(&p);
        for win in [
            Window { x: 20, y: 15, width: 80, height: 60 },
            Window { x: -10, y: -5, width: 140, height: 100 },
            Window { x: 0, y: 0, width: 120, height: 90 },
        ] {
            let mut cropped = p.clone();
            crop_clip(&mut cropped.scenes[0], win);
            (cropped.width, cropped.height) = (win.width, win.height);
            let after = frame(&cropped);
            let want = window(&before, (120, 90), win);
            // the same pixels where the old canvas was (past it, what was off the page now shows),
            // but for a level of the turned picture's samples
            let mut off = 0;
            for (i, (a, b)) in after.chunks(4).zip(want.chunks(4)).enumerate() {
                let (x, y) = ((i as u32 % win.width) as i32 + win.x, (i as u32 / win.width) as i32 + win.y);
                if (0..120).contains(&x) && (0..90).contains(&y) {
                    off += a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 2).count();
                }
            }
            assert!(off == 0, "{off} channels off in {win:?}");
            assert!(after.chunks(4).filter(|p| p[3] > 0).count() > 400, "the content shows");
        }
    }

    fn key(k: &mut Keyframes, id: &str, frame: i64, v: f32) {
        if let Some(c) = k.channel_mut(id, FLOAT) {
            c.set(frame, KeyValue::Float(v), &Easing::default());
        }
    }

    /// The values of float channel `id`'s keys.
    fn floats(k: &Keyframes, id: &str) -> Vec<f32> {
        let values = |c: &keyframes::Channel| {
            c.keys.iter().filter_map(|k| if let KeyValue::Float(v) = k.value { Some(v) } else { None }).collect()
        };
        k.channel(id).map(values).unwrap_or_default()
    }

    /// The channels of `after` off by more than 2 levels from `want` where the old canvas `size`
    /// was (both pictures of window `win`).
    fn off(after: &[u8], want: &[u8], win: Window, (w, h): (u32, u32)) -> usize {
        let mut n = 0;
        for (i, (a, b)) in after.chunks(4).zip(want.chunks(4)).enumerate() {
            let (x, y) = ((i as u32 % win.width) as i32 + win.x, (i as u32 / win.width) as i32 + win.y);
            if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
                n += a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 2).count();
            }
        }
        n
    }

    /// A block `w` × `h` at (`x`, `y`) whose red rises across it and green down it, opaque.
    fn ramp(px: &mut Raster, x: i32, y: i32, w: u32, h: u32) {
        let bytes: Vec<u8> =
            (0..w * h).flat_map(|k| [(k % w * 255 / w) as u8, (k / w * 255 / h) as u8, 90, 255]).collect();
        px.paste(x, y, w, h, &bytes);
    }

    /// The first mesh among `effects`, with its keys.
    fn mesh_of(effects: &[Effect]) -> Option<(&mesh::Mesh, &Keyframes)> {
        effects.iter().find_map(|e| if let EffectKind::Mesh(m) = &e.kind { Some((m, &e.keyframes)) } else { None })
    }

    /// The first rig among `effects`, with its keys.
    fn rig_of(effects: &[Effect]) -> Option<(&Bones, &Keyframes)> {
        effects.iter().find_map(|e| if let EffectKind::Bones(r) = &e.kind { Some((r, &e.keyframes)) } else { None })
    }

    /// A mesh over the rectangle `[x0, y0, x1, y1]`: its corners and middle, the middle keyed to
    /// `middle` at the drawing's first frame.
    fn mesh_effect(id: Id, [x0, y0, x1, y1]: [f32; 4], middle: Vec2) -> Effect {
        let mut fx = Effect::new(id, MESH);
        let mut m = mesh::Mesh {
            points: vec![
                Vec2::new(x0, y0),
                Vec2::new(x1, y0),
                Vec2::new(x1, y1),
                Vec2::new(x0, y1),
                Vec2::new((x0 + x1) / 2.0, (y0 + y1) / 2.0),
            ],
            ..mesh::Mesh::default()
        };
        m.triangulate();
        fx.kind = EffectKind::Mesh(m);
        key(&mut fx.keyframes, &mesh::channel(true, 4), 0, middle.x);
        key(&mut fx.keyframes, &mesh::channel(false, 4), 0, middle.y);
        fx
    }

    /// A rig of two bones from `head`: B1 along x, 60 long, moved 12 across by its keys; B2 on its
    /// tail, 50 long, turned down half a radian by its.
    fn rig_effect(id: Id, head: Vec2) -> Effect {
        let mut fx = Effect::new(id, BONES);
        let mut b1 = Bone::new("B1", NONE, head);
        b1.length = 60.0;
        let mut b2 = Bone::new("B2", 0, Vec2::new(1.0, 0.0));
        b2.length = 50.0;
        fx.kind = EffectKind::Bones(Bones { bones: vec![b1, b2], vector_skinning: VectorSkinning::Smooth });
        key(&mut fx.keyframes, &crate::bones::channel(crate::bones::X, 0), 0, head.x + 12.0);
        key(&mut fx.keyframes, &crate::bones::channel(crate::bones::Y, 0), 0, head.y);
        key(&mut fx.keyframes, &crate::bones::channel(crate::bones::ROTATION, 1), 0, 0.5);
        fx
    }

    /// A 200 × 160 project (no paper): a ramp under a mesh (its middle keyed off its rest) on one
    /// row, a ramp bar under a two-bone rig (posed by its keys) on a row above it.
    fn rigged() -> Project {
        let mut p = Project::new("Points", 200, 160, 24);
        p.scenes[0].background = Rgba::TRANSPARENT;
        let fx = mesh_effect(p.new_id(), [40.0, 30.0, 140.0, 90.0], Vec2::new(110.0, 75.0));
        let l = &mut p.scenes[0].layers[0].drawings[0].layers[0];
        ramp(&mut l.pixels, 40, 30, 100, 60);
        l.effects.push(fx);
        let mut row = p.new_animation_layer("Arm");
        let fx = rig_effect(p.new_id(), Vec2::new(30.0, 125.0));
        let l = &mut row.drawings[0].layers[0];
        ramp(&mut l.pixels, 30, 118, 110, 14);
        l.effects.push(fx);
        p.scenes[0].layers.insert(0, row);
        p.scenes[0].settle_groups();
        p
    }

    #[test]
    fn a_meshs_points_and_rootless_bones_move_with_a_pictures_pixels() {
        let p = rigged();
        let before = render_frame(&p, &p.scenes[0], 1, p.width, p.height);
        let win = Window { x: 25, y: 20, width: 150, height: 125 };
        let mut cropped = p.clone();
        crop_clip(&mut cropped.scenes[0], win);
        (cropped.width, cropped.height) = (win.width, win.height);
        // the mesh: every resting point and the middle's keys moved by the window's offset
        let rows = &cropped.scenes[0].layers;
        let (m, keys) = mesh_of(&rows[1].drawings[0].layers[0].effects).unwrap();
        let want = [(15.0, 10.0), (115.0, 10.0), (115.0, 70.0), (15.0, 70.0), (65.0, 40.0)];
        assert_eq!(m.points, want.map(|(x, y)| Vec2::new(x, y)));
        assert_eq!(floats(keys, "cx,4"), [85.0]);
        assert_eq!(floats(keys, "cy,4"), [55.0]);
        // the rig: the bone with no parent and its x and y keys moved; its child (on its tail, in
        // its frame) and the turn's keys as they were
        let (rig, keys) = rig_of(&rows[0].drawings[0].layers[0].effects).unwrap();
        assert_eq!(rig.bones[0].position, Vec2::new(5.0, 105.0));
        assert_eq!(rig.bones[1].position, Vec2::new(1.0, 0.0));
        assert_eq!(floats(keys, "bx,0"), [17.0]);
        assert_eq!(floats(keys, "by,0"), [105.0]);
        assert_eq!(floats(keys, "brot,1"), [0.5]);
        // drawn, it is what the window showed of the frame before
        let want = window(&before, (200, 160), win);
        let after = render_frame(&cropped, &cropped.scenes[0], 1, win.width, win.height);
        assert_eq!(off(&after, &want, win, (200, 160)), 0);
        // left where they were (as before this was fixed), the points pull the pictures off
        let mut unmoved = cropped.clone();
        for (r, old) in unmoved.scenes[0].layers.iter_mut().zip(&p.scenes[0].layers) {
            r.drawings[0].layers[0].effects = old.drawings[0].layers[0].effects.clone();
        }
        let stale = render_frame(&unmoved, &unmoved.scenes[0], 1, win.width, win.height);
        let bad = off(&stale, &want, win, (200, 160));
        assert!(bad > 10_000, "{bad} channels off with the points unmoved");
    }

    #[test]
    fn warp_and_perspective_points_follow_the_box_as_they_are() {
        let mut p = Project::new("Box", 200, 160, 24);
        p.scenes[0].background = Rgba::TRANSPARENT;
        let mut warp = Warp::default();
        warp.offsets[5] = Vec2::new(0.12, -0.08);
        let mut fx = Effect::new(p.new_id(), WARP);
        fx.kind = EffectKind::Warp(warp);
        key(&mut fx.keyframes, &crate::effects::warp::channel(false, 2, 2), 0, 0.1);
        let l = &mut p.scenes[0].layers[0].drawings[0].layers[0];
        ramp(&mut l.pixels, 40, 30, 100, 50);
        l.effects.push(fx);
        let mut row = p.new_animation_layer("Keystone");
        let mut persp = Perspective::default();
        persp.offsets[1] = Vec2::new(0.0, 0.2);
        persp.offsets[3] = Vec2::new(-0.1, -0.2);
        let mut fx = Effect::new(p.new_id(), PERSPECTIVE);
        fx.kind = EffectKind::Perspective(persp);
        let l = &mut row.drawings[0].layers[0];
        ramp(&mut l.pixels, 60, 95, 90, 40);
        l.effects.push(fx);
        p.scenes[0].layers.insert(0, row);
        p.scenes[0].settle_groups();
        let before = render_frame(&p, &p.scenes[0], 1, p.width, p.height);
        let win = Window { x: 30, y: 25, width: 140, height: 120 };
        let mut cropped = p.clone();
        crop_clip(&mut cropped.scenes[0], win);
        (cropped.width, cropped.height) = (win.width, win.height);
        // the records are as they were (fractions of the box round each picture)
        for (r, old) in cropped.scenes[0].layers.iter().zip(&p.scenes[0].layers) {
            assert_eq!(r.drawings[0].layers[0].effects, old.drawings[0].layers[0].effects);
        }
        let after = render_frame(&cropped, &cropped.scenes[0], 1, win.width, win.height);
        assert_eq!(off(&after, &window(&before, (200, 160), win), win, (200, 160)), 0);
    }

    #[test]
    fn points_move_with_a_top_level_rows_content_and_stay_where_a_transform_took_the_move() {
        let mut p = Project::new("Rows", 200, 160, 24);
        p.scenes[0].background = Rgba::TRANSPARENT;
        // the first row: a ramp, the row's own mesh over it (its space is the canvas's)
        let fx = mesh_effect(p.new_id(), [30.0, 20.0, 120.0, 80.0], Vec2::new(90.0, 40.0));
        let first = &mut p.scenes[0].layers[0];
        ramp(&mut first.drawings[0].layers[0].pixels, 30, 20, 90, 60);
        first.effects.push(fx);
        // a group of rows, moved, with a rig of its own; in it a row with a mesh of its own over
        // a ramp, and a vector layer with a rig
        let mut group = p.new_row_group("Group");
        group.transform.position = Vec2::new(15.0, 5.0);
        group.effects.push(rig_effect(p.new_id(), Vec2::new(50.0, 120.0)));
        let mut inner = p.new_animation_layer("Inner");
        inner.depth = 1;
        ramp(&mut inner.drawings[0].layers[0].pixels, 40, 100, 120, 30);
        inner.effects.push(mesh_effect(p.new_id(), [40.0, 100.0, 160.0, 130.0], Vec2::new(110.0, 120.0)));
        let mut shapes = p.new_vector_layer("Shapes");
        shapes.effects.push(rig_effect(p.new_id(), Vec2::new(10.0, 10.0)));
        inner.drawings[0].layers.push(shapes);
        // a last row: a group of layers, moved, with a mesh of its own over the ramp it holds
        let mut last = p.new_animation_layer("Grouped");
        let mut held = last.drawings[0].layers.remove(0);
        ramp(&mut held.pixels, 120, 15, 60, 50);
        held.depth = 1;
        let mut folder = p.new_layer_group("Folder");
        folder.transform.position = Vec2::new(3.0, 4.0);
        folder.effects.push(mesh_effect(p.new_id(), [123.0, 19.0, 183.0, 69.0], Vec2::new(140.0, 50.0)));
        last.drawings[0].layers = vec![folder, held];
        p.scenes[0].layers.extend([group, inner, last]);
        p.scenes[0].settle_groups();
        let before = render_frame(&p, &p.scenes[0], 1, p.width, p.height);
        // (the window's right and bottom on the old canvas's: rows working at full size are cut
        // at the canvas, so what is bent past it is cut alike)
        let win = Window { x: 10, y: 5, width: 190, height: 155 };
        let mut cropped = p.clone();
        crop_clip(&mut cropped.scenes[0], win);
        (cropped.width, cropped.height) = (win.width, win.height);
        let rows = &cropped.scenes[0].layers;
        // rows' meshes are on the canvas: moved by the offset, in a group of rows or not
        let (m, keys) = mesh_of(&rows[0].effects).unwrap();
        assert_eq!(m.points[0], Vec2::new(20.0, 15.0));
        assert_eq!((floats(keys, "cx,4"), floats(keys, "cy,4")), (vec![80.0], vec![35.0]));
        let (m, keys) = mesh_of(&rows[2].effects).unwrap();
        assert_eq!(m.points[0], Vec2::new(30.0, 95.0));
        assert_eq!((floats(keys, "cx,4"), floats(keys, "cy,4")), (vec![100.0], vec![115.0]));
        // the group took the move: its rig (in its own space) stays, as does the shapes' rig
        assert_eq!(rows[1].transform.position, Vec2::new(5.0, 0.0));
        assert_eq!(rig_of(&rows[1].effects), rig_of(&p.scenes[0].layers[1].effects));
        let shapes = |r: &AnimationLayer| r.drawings[0].layers[1].effects.clone();
        assert_eq!(shapes(&rows[2]), shapes(&p.scenes[0].layers[2]));
        // a group of layers' mesh is on the canvas too
        let (m, keys) = mesh_of(&rows[3].drawings[0].layers[0].effects).unwrap();
        assert_eq!(m.points[0], Vec2::new(113.0, 14.0));
        assert_eq!((floats(keys, "cx,4"), floats(keys, "cy,4")), (vec![130.0], vec![45.0]));
        // drawn, it is what the window showed of the frame before
        let after = render_frame(&cropped, &cropped.scenes[0], 1, win.width, win.height);
        assert_eq!(off(&after, &window(&before, (200, 160), win), win, (200, 160)), 0);
    }

    #[test]
    fn windows_are_kept_to_a_crop_s_sizes() {
        let w = Window { x: -5, y: 9, width: 0, height: 9000 }.clamped();
        assert_eq!((w.x, w.y, w.width, w.height), (-5, 9, 1, MOST_SIDE));
        assert_eq!(Window::whole((3, 4)), Window { x: 0, y: 0, width: 3, height: 4 });
    }
}
