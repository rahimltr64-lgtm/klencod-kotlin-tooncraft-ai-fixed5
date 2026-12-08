//! Pixels lifted out of a pixel layer by a selection (or all of it), to be moved, turned, scaled,
//! flipped, put in perspective and warped, then dropped back: while lifted, the layer shows what
//! was left and the lifted pixels where they go; dropping draws them there for good, resampled by
//! the resizing filter. A perspective or warp bends the lifted box first, then the transform
//! places what it made.

use crate::distort::{Distortion, place_mesh};
use crate::geom::{Affine, IRect, Vec2};
use crate::project::Id;
use crate::raster::{Raster, TILE, tile_rect};
use crate::transform::{Transform, place_exact, place_keeping};

/// How lifted pixels are resampled when they are dropped moved, turned or scaled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResizingFilter {
    /// Each pixel takes the one under it.
    Nearest,
    /// Each pixel blends the four nearest.
    #[default]
    Bilinear,
}

impl ResizingFilter {
    pub fn nearest(self) -> bool {
        self == ResizingFilter::Nearest
    }
}

/// Pixels lifted out of a layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Lift {
    /// The layer they came from.
    pub layer: Id,
    /// What the layer keeps meanwhile: its pixels with the lifted part taken out.
    pub rest: Raster,
    /// What was lifted, where it was (the layer's own coordinates).
    pub pixels: Raster,
    /// The box round what was lifted (the layer's own coordinates, `[x0, y0, x1, y1]`).
    pub bounds: [f32; 4],
    /// Where the lifted pixels go: moved, turned, scaled and flipped about the box's middle.
    pub transform: Transform,
    /// The box's perspective and warp, before the transform.
    pub distortion: Distortion,
    /// Whether a selection lifted them (or the transform tool the whole layer's, see
    /// [`Lift::take_whole`]): moved (not bent), they are dropped as far past the canvas as they go
    /// (the layer's reach); else, as when bent, within the canvas.
    pub selected: bool,
}

/// A bent box is drawn as this many quads across and down.
pub const MESH_CELLS: u32 = 20;

impl Lift {
    /// Lifts the part of `pixels` (layer `layer`'s) that `mask` covers: each pixel by the mask's
    /// coverage there (its alpha; no mask: all of it). None when nothing painted is covered.
    pub fn take(layer: Id, pixels: &Raster, mask: Option<&Raster>) -> Option<Lift> {
        Lift::take_with(layer, pixels, mask, None)
    }

    /// As [`Lift::take`] with a selection's `mask` (which lies on the canvas), what lies past the
    /// canvas lifted too where `holds` says the selection takes it in (a pixel's middle, the
    /// layer's own coordinates): a picture moved partly past the page and selected again comes
    /// along whole.
    pub fn take_past(layer: Id, pixels: &Raster, mask: &Raster, holds: &dyn Fn(f32, f32) -> bool) -> Option<Lift> {
        Lift::take_with(layer, pixels, Some(mask), Some(holds))
    }

    /// The whole of `pixels` (layer `layer`'s) lifted, past the canvas too, to be dropped as a
    /// selection's are: moved (not bent), as far past the canvas as they go (the transform tool
    /// moving a pixel layer's own pixels). None when nothing is painted.
    pub fn take_whole(layer: Id, pixels: &Raster) -> Option<Lift> {
        let mut lift = Lift::take_with(layer, pixels, None, None)?;
        lift.selected = true;
        Some(lift)
    }

    fn take_with(
        layer: Id,
        pixels: &Raster,
        mask: Option<&Raster>,
        holds: Option<&dyn Fn(f32, f32) -> bool>,
    ) -> Option<Lift> {
        let mut lifted = pixels.clone();
        let mut rest = Raster::new(pixels.width(), pixels.height());
        if let Some(mask) = mask {
            rest = pixels.clone();
            // (a selection lies on the canvas: what lies past it stays)
            lifted.clear_beyond();
            let (cols, rows) = pixels.grid();
            for ty in 0..rows {
                for tx in 0..cols {
                    if pixels.tile(tx, ty).is_none() {
                        continue;
                    }
                    let mut cover: Vec<u8> = match mask.tile(tx, ty) {
                        Some(t) => t.px.as_chunks::<4>().0.iter().map(|p| p[3]).collect(),
                        None => vec![0; (TILE * TILE) as usize],
                    };
                    // (the last tiles reach past the canvas's edge: there, as past it)
                    let (w, h) = (pixels.width() as i32, pixels.height() as i32);
                    let o = tile_rect(tx as i32, ty as i32);
                    if let Some(holds) = holds.filter(|_| o.x1 > w || o.y1 > h) {
                        for (i, c) in cover.iter_mut().enumerate() {
                            let (x, y) = (o.x0 + (i as u32 % TILE) as i32, o.y0 + (i as u32 / TILE) as i32);
                            if x >= w || y >= h {
                                *c = if holds(x as f32 + 0.5, y as f32 + 0.5) { 255 } else { 0 };
                            }
                        }
                    }
                    if let Some(t) = lifted.tile_mut(tx, ty) {
                        for (p, c) in t.px.as_chunks_mut::<4>().0.iter_mut().zip(&cover) {
                            *p = p.map(|v| scale(v, *c));
                        }
                    }
                    if let Some(t) = rest.tile_mut(tx, ty) {
                        for (p, c) in t.px.as_chunks_mut::<4>().0.iter_mut().zip(&cover) {
                            *p = p.map(|v| scale(v, 255 - *c));
                        }
                    }
                }
            }
            // (and past it, where the selection takes it in)
            if let (Some(holds), Some(past)) = (holds, pixels.beyond_tiles()) {
                for (&(tx, ty), tile) in past.iter() {
                    let o = tile_rect(tx, ty);
                    let cover: Vec<u8> = (0..TILE * TILE)
                        .map(|i| {
                            let (x, y) = (o.x0 + (i % TILE) as i32, o.y0 + (i / TILE) as i32);
                            if holds(x as f32 + 0.5, y as f32 + 0.5) { 255 } else { 0 }
                        })
                        .collect();
                    if cover.iter().all(|c| *c == 0) {
                        continue;
                    }
                    if let Some(t) = lifted.tile_mut_at(tx, ty) {
                        for ((p, s), c) in
                            t.px.as_chunks_mut::<4>().0.iter_mut().zip(tile.px.as_chunks::<4>().0).zip(&cover)
                        {
                            *p = s.map(|v| scale(v, *c));
                        }
                    }
                    if let Some(t) = rest.tile_mut_at(tx, ty) {
                        for (p, c) in t.px.as_chunks_mut::<4>().0.iter_mut().zip(&cover) {
                            *p = p.map(|v| scale(v, 255 - *c));
                        }
                    }
                }
            }
            lifted.drop_clear_tiles();
            rest.drop_clear_tiles();
        }
        let b = lifted.content_bounds();
        if b.is_empty() {
            return None;
        }
        let bounds = [b.x0 as f32, b.y0 as f32, b.x1 as f32, b.y1 as f32];
        let middle = Vec2::new((bounds[0] + bounds[2]) / 2.0, (bounds[1] + bounds[3]) / 2.0);
        Some(Lift {
            layer,
            rest,
            pixels: lifted,
            bounds,
            transform: Transform::still_at(middle),
            distortion: Distortion::default(),
            selected: mask.is_some(),
        })
    }

    /// The lifted box's middle (the layer's own coordinates).
    pub fn middle(&self) -> Vec2 {
        let [x0, y0, x1, y1] = self.bounds;
        Vec2::new((x0 + x1) / 2.0, (y0 + y1) / 2.0)
    }

    /// The map from where the lifted pixels were to where they go.
    pub fn matrix(&self) -> Affine {
        self.transform.matrix()
    }

    /// Whether they have been moved, turned, scaled, flipped, put in perspective or warped.
    pub fn moved(&self) -> bool {
        !self.transform.is_identity() || !self.distortion.is_flat()
    }

    /// The box the transform's handles act on: the lifted box, or round where its perspective
    /// and warp bent it.
    pub fn frame_bounds(&self) -> [f32; 4] {
        if self.distortion.is_flat() { self.bounds } else { self.distortion.reach(self.bounds) }
    }

    /// The lifted pixels where they go, on a clear picture of the layer's size.
    pub fn placed(&self, filter: ResizingFilter) -> Raster {
        let (w, h) = (self.rest.width(), self.rest.height());
        if !self.moved() {
            return self.pixels.clone();
        }
        if self.distortion.is_flat() {
            if self.selected {
                return place_keeping(&self.pixels, self.matrix(), w, h, filter.nearest());
            }
            return place_exact(&self.pixels, self.matrix(), w, h, filter.nearest());
        }
        let (m, d, b) = (self.matrix(), self.distortion, self.bounds);
        let depth = |u: f32, v: f32| d.warp.depth(Vec2::new(u, v));
        let order: Option<&dyn Fn(f32, f32) -> f32> = if d.warp.level() { None } else { Some(&depth) };
        let map = |u: f32, v: f32| m.apply(d.place(b, u, v));
        place_mesh(&self.pixels, b, map, (w, h), filter.nearest(), (MESH_CELLS, MESH_CELLS), order)
    }

    /// The layer's pixels with the lifted ones dropped where they go (left where they were, the
    /// two parts of a pixel the mask split add up again).
    pub fn dropped(&self, filter: ResizingFilter) -> Raster {
        let mut out = self.rest.clone();
        if self.moved() {
            out.composite_over(&self.placed(filter), 1.0);
        } else {
            let (cols, rows) = out.grid();
            for ty in 0..rows {
                for tx in 0..cols {
                    let Some(top) = self.pixels.tile(tx, ty) else { continue };
                    let Some(tile) = out.tile_mut(tx, ty) else { continue };
                    for (d, s) in tile.px.iter_mut().zip(top.px.iter()) {
                        *d = d.saturating_add(*s);
                    }
                }
            }
            // (and what was lifted past the canvas)
            for (&(tx, ty), top) in self.pixels.beyond_tiles().iter().flat_map(|b| b.iter()) {
                let Some(tile) = out.tile_mut_at(tx, ty) else { continue };
                for (d, s) in tile.px.iter_mut().zip(top.px.iter()) {
                    *d = d.saturating_add(*s);
                }
            }
        }
        out.drop_clear_tiles();
        out
    }

    /// Where the lifted box's corners show (the layer's own coordinates): top left, top right,
    /// bottom right, bottom left.
    pub fn corners(&self) -> [Vec2; 4] {
        let m = self.matrix();
        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(u, v)| m.apply(self.distortion.place(self.bounds, u, v)))
    }

    /// The box round what was lifted, as pixels.
    pub fn pixel_bounds(&self) -> IRect {
        let [x0, y0, x1, y1] = self.bounds;
        IRect::new(x0 as i32, y0 as i32, x1 as i32, y1 as i32)
    }
}

/// `v` scaled by coverage `c` (both 0..255), rounded.
fn scale(v: u8, c: u8) -> u8 {
    ((u16::from(v) * u16::from(c) + 127) / 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(r: &mut Raster, x0: u32, y0: u32, x1: u32, y1: u32, px: [u8; 4]) {
        for y in y0..y1 {
            for x in x0..x1 {
                if let Some(t) = r.tile_mut(x / TILE, y / TILE) {
                    let k = (((y % TILE) * TILE + x % TILE) * 4) as usize;
                    t.px[k..k + 4].copy_from_slice(&px);
                }
            }
        }
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    #[test]
    fn lifting_takes_what_the_mask_covers_and_leaves_the_rest() {
        let mut layer = Raster::new(200, 100);
        paint(&mut layer, 10, 10, 30, 30, RED);
        paint(&mut layer, 100, 50, 120, 70, BLUE);
        // a mask over the red square only, half covering its first column
        let mut mask = Raster::new(200, 100);
        paint(&mut mask, 11, 0, 60, 60, [0, 0, 0, 255]);
        paint(&mut mask, 10, 0, 11, 60, [0, 0, 0, 128]);
        let lift = Lift::take(7, &layer, Some(&mask)).unwrap();
        assert_eq!(lift.bounds, [10.0, 10.0, 30.0, 30.0]);
        assert_eq!(lift.pixels.pixel(20, 20), RED);
        assert_eq!(lift.pixels.pixel(10, 20), [128, 0, 0, 128]);
        assert_eq!(lift.pixels.pixel(110, 60), [0; 4]);
        assert_eq!(lift.rest.pixel(20, 20), [0; 4]);
        assert_eq!(lift.rest.pixel(10, 20), [127, 0, 0, 127]);
        assert_eq!(lift.rest.pixel(110, 60), BLUE);
        // not moved: dropping puts everything back as it was (the half pixel's two halves meet)
        assert!(!lift.moved());
        let back = lift.dropped(ResizingFilter::Bilinear);
        assert_eq!(back.pixel(20, 20), RED);
        assert_eq!(back.pixel(110, 60), BLUE);
        assert_eq!(back.pixel(10, 20)[3], 255);
        // nothing painted under the mask: nothing to lift
        let mut empty = Raster::new(200, 100);
        paint(&mut empty, 150, 0, 160, 10, [0, 0, 0, 255]);
        assert!(Lift::take(7, &layer, Some(&empty)).is_none());
    }

    #[test]
    fn dropping_draws_the_lifted_pixels_where_their_transform_puts_them() {
        let mut layer = Raster::new(200, 100);
        paint(&mut layer, 10, 10, 30, 30, RED);
        paint(&mut layer, 100, 50, 120, 70, BLUE);
        let mut lift = Lift::take(7, &layer, None).unwrap();
        assert_eq!(lift.bounds, [10.0, 10.0, 120.0, 70.0]);
        assert_eq!(lift.rest.tile_bounds(), IRect::EMPTY);
        // moved 50 right
        lift.transform.position = lift.transform.position + Vec2::new(50.0, 0.0);
        let out = lift.dropped(ResizingFilter::Nearest);
        assert_eq!(out.pixel(20, 20), [0; 4]);
        assert_eq!(out.pixel(70, 20), RED);
        assert_eq!(out.pixel(160, 60), BLUE);
        // twice the size about the box's middle (65, 40): the red square from -100.. to -60..
        let mut lift = Lift::take(7, &layer, None).unwrap();
        lift.transform.scale = Vec2::new(2.0, 2.0);
        let out = lift.dropped(ResizingFilter::Nearest);
        // (10, 10) goes to (65 - 110, 40 - 60): off the picture; (120, 70) to (175, 100)
        assert_eq!(out.pixel(140, 65), BLUE);
        assert_eq!(out.pixel(174, 99), BLUE);
        assert_eq!(out.pixel(110, 60), [0; 4]);
        // flipped across about the middle: x ↦ 130 - x
        let mut lift = Lift::take(7, &layer, None).unwrap();
        lift.transform.scale = Vec2::new(-1.0, 1.0);
        let out = lift.dropped(ResizingFilter::Bilinear);
        assert_eq!(out.pixel(105, 20), RED);
        assert_eq!(out.pixel(20, 60), BLUE);
        assert_eq!(lift.corners()[0], Vec2::new(120.0, 10.0));
    }

    #[test]
    fn a_perspective_or_warp_bends_the_box_before_the_transform_places_it() {
        let mut layer = Raster::new(200, 100);
        paint(&mut layer, 20, 20, 60, 60, RED);
        let mut lift = Lift::take(1, &layer, None).unwrap();
        // the bottom right corner pulled half the box right and down
        lift.distortion.perspective.offsets[3] = Vec2::new(0.5, 0.5);
        assert!(lift.moved());
        let fb = lift.frame_bounds();
        assert!(fb.iter().zip([20.0, 20.0, 80.0, 80.0]).all(|(a, b)| (a - b).abs() < 1e-3), "{fb:?}");
        assert!(lift.corners()[2].distance(Vec2::new(80.0, 80.0)) < 1e-3);
        let out = lift.dropped(ResizingFilter::Nearest);
        assert_eq!(out.pixel(74, 74), RED);
        assert_eq!(out.pixel(25, 25), RED);
        assert_eq!(out.pixel(25, 75)[3], 0);
        // then moved 100 right: the bent box goes with it
        lift.transform.position = lift.transform.position + Vec2::new(100.0, 0.0);
        assert!(lift.corners()[2].distance(Vec2::new(180.0, 80.0)) < 1e-3);
        assert_eq!(lift.dropped(ResizingFilter::Nearest).pixel(174, 74), RED);
        // a warp's corner point pulls the corner with it
        let mut lift = Lift::take(1, &layer, None).unwrap();
        lift.distortion.warp.offsets[0] = Vec2::new(-0.25, -0.25);
        assert!(lift.corners()[0].distance(Vec2::new(10.0, 10.0)) < 1e-3);
        assert_eq!(lift.dropped(ResizingFilter::Nearest).pixel(12, 12), RED);
    }

    #[test]
    fn the_filter_takes_the_nearest_pixel_or_blends() {
        let mut layer = Raster::new(64, 64);
        paint(&mut layer, 10, 10, 11, 11, [200, 0, 0, 255]);
        let mut lift = Lift::take(1, &layer, None).unwrap();
        // half a pixel to the right
        lift.transform.position = lift.transform.position + Vec2::new(0.5, 0.0);
        let near = lift.dropped(ResizingFilter::Nearest);
        let blend = lift.dropped(ResizingFilter::Bilinear);
        assert_eq!(near.pixel(10, 10)[3] + near.pixel(11, 10)[3], 255);
        assert_eq!(blend.pixel(10, 10), [100, 0, 0, 128]);
        assert_eq!(blend.pixel(11, 10), [100, 0, 0, 128]);
    }

    /// A selection's pixels dropped past the page are kept there (as far as the layer reaches),
    /// so a square moved to 50 above the top comes back when its layer is moved down; lifted
    /// without a selection (the whole layer), they keep to the canvas.
    #[test]
    fn a_selections_pixels_dropped_past_the_page_are_kept() {
        let mut layer = Raster::new(200, 100);
        paint(&mut layer, 20, 20, 30, 30, RED);
        let mut mask = Raster::new(200, 100);
        paint(&mut mask, 10, 10, 40, 40, [0, 0, 0, 255]);
        let mut lift = Lift::take(7, &layer, Some(&mask)).unwrap();
        lift.transform.position = lift.transform.position + Vec2::new(0.0, -70.0);
        let dropped = lift.dropped(ResizingFilter::Nearest);
        assert!(dropped.has_beyond());
        assert_eq!(dropped.content_bounds(), IRect::new(20, -50, 30, -40));
        assert_eq!((dropped.pixel_at(25, -45), dropped.pixel_at(25, 25)), (RED, [0; 4]));
        // the layer moved 60 down: the square shows on the page at 10..20
        let shown = crate::transform::place(&dropped, Affine::translate(Vec2::new(0.0, 60.0)), 200, 100, true);
        assert_eq!(shown.painted_bounds(), IRect::new(20, 10, 30, 20));
        assert_eq!(shown.pixel(25, 15), RED);
        // a selection covers nothing past the page: lifting under it again, that stays as it is
        assert!(Lift::take(7, &dropped, Some(&mask)).is_none());
        let mut more = dropped.clone();
        paint(&mut more, 20, 20, 30, 30, BLUE);
        let again = Lift::take(7, &more, Some(&mask)).unwrap();
        assert_eq!((again.rest.pixel_at(25, -45), again.pixels.pixel_at(25, -45)), (RED, [0; 4]));
        // the whole layer lifted and moved up keeps to the canvas
        let mut whole = Lift::take(7, &layer, None).unwrap();
        whole.transform.position = whole.transform.position + Vec2::new(0.0, -70.0);
        let cut = whole.dropped(ResizingFilter::Nearest);
        assert!(!cut.has_beyond() && cut.is_clear());
    }
}
