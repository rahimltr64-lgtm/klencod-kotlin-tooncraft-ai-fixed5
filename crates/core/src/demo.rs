//! The demo project the library starts with on a first launch: our own little animation, drawn
//! here from simple shapes. A ball bounces twice across a field under a pale sky, squashing where
//! it lands and stretching as it falls and rises, its shadow growing and fading with its height;
//! each pose a drawing two frames long, on its own row, over a row holding the ground.

use tooncraft_engine::colour::Rgba;
use tooncraft_engine::project::{Clip, Project};
use tooncraft_engine::raster::Raster;

/// The demo's name, size and rate, and the frame its picture shows.
pub const NAME: &str = "Bouncing Ball";
pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;
pub const FPS: u32 = 24;
/// Poses, the frames each lasts, and the poses one bounce takes.
pub const POSES: u32 = 12;
pub const HOLD: u32 = 2;
const BOUNCE: u32 = 6;
/// Where the ground's top is, the ball's radius and outline, how high it flies, and where it
/// starts and ends across the canvas.
const GROUND_Y: f32 = 820.0;
const RADIUS: f32 = 90.0;
const OUTLINE: f32 = 7.0;
const HEIGHT_MAX: f32 = 430.0;
const FROM_X: f32 = 330.0;
const TO_X: f32 = 1590.0;
/// When the demo says it was last opened (2022-05-01): it sorts after what is opened since.
pub const OPENED: i64 = 1_651_363_200;
/// The picture shows the ball near the top of its first bounce.
pub const THUMBNAIL_FRAME: u32 = 7;

/// Colours, straight RGBA.
const SKY: [u8; 4] = [0xDC, 0xEB, 0xF5, 0xFF];
const FIELD: [u8; 4] = [0x8F, 0xC0, 0x7A, 0xFF];
const FIELD_EDGE: [u8; 4] = [0x5E, 0x93, 0x52, 0xFF];
const HILL: [u8; 4] = [0xB5, 0xD6, 0xA4, 0xFF];
const SUN: [u8; 4] = [0xFF, 0xD8, 0x6B, 0xFF];
const BALL: [u8; 4] = [0xE8, 0x61, 0x3C, 0xFF];
const BALL_EDGE: [u8; 4] = [0x3A, 0x26, 0x24, 0xFF];
const SHINE: [u8; 4] = [0xFF, 0xE2, 0xC8, 0xFF];
const SHADOW: [u8; 4] = [0x24, 0x3A, 0x22, 0xFF];

/// A pose of the ball: its middle and its half width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub rx: f32,
    pub ry: f32,
    /// Its height above the ground, 0 to 1.
    pub lift: f32,
}

/// Pose `i` (from 0): along the canvas at an even pace, up and down a parabola each bounce;
/// squashed where it touches the ground, stretched on the way down and up.
pub fn pose(i: u32) -> Pose {
    let i = i.min(POSES - 1);
    let t = (i % BOUNCE) as f32 / BOUNCE as f32;
    let lift = 4.0 * t * (1.0 - t);
    let x = FROM_X + (TO_X - FROM_X) * i as f32 / (POSES - 1) as f32;
    let (sx, sy) = if i.is_multiple_of(BOUNCE) {
        (1.25, 0.8)
    } else if lift < 0.6 {
        (0.9, 1.12)
    } else {
        (1.0, 1.0)
    };
    let (rx, ry) = (RADIUS * sx, RADIUS * sy);
    Pose { x, y: GROUND_Y - ry - lift * HEIGHT_MAX, rx, ry, lift }
}

/// A premultiplied picture of part of the canvas that shapes are laid into.
struct Sheet {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    px: Vec<u8>,
}

impl Sheet {
    fn new(x: i32, y: i32, w: u32, h: u32) -> Sheet {
        Sheet { x, y, w, h, px: vec![0; w as usize * h as usize * 4] }
    }

    /// `colour` at `alpha` laid over pixel (`x`, `y`) of the canvas by `cover` (0..1).
    fn lay(&mut self, x: i32, y: i32, colour: [u8; 4], cover: f32) {
        let (lx, ly) = (x - self.x, y - self.y);
        if lx < 0 || ly < 0 || lx >= self.w as i32 || ly >= self.h as i32 || cover <= 0.0 {
            return;
        }
        let a = cover.min(1.0) * f32::from(colour[3]) / 255.0;
        let at = (ly as usize * self.w as usize + lx as usize) * 4;
        let Some(p) = self.px.get_mut(at..at + 4).and_then(|p| p.as_mut_array::<4>()) else { return };
        let [r, g, b, al] = p;
        for (dst, src) in [(r, colour[0]), (g, colour[1]), (b, colour[2])] {
            *dst = (f32::from(src) * a + f32::from(*dst) * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
        }
        *al = (255.0 * a + f32::from(*al) * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
    }

    /// A filled ellipse, its edge smoothed over a pixel.
    fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, colour: [u8; 4], alpha: f32) {
        let (rx, ry) = (rx.max(0.5), ry.max(0.5));
        let (x0, x1) = ((cx - rx - 1.0).floor() as i32, (cx + rx + 1.0).ceil() as i32);
        let (y0, y1) = ((cy - ry - 1.0).floor() as i32, (cy + ry + 1.0).ceil() as i32);
        let near = rx.min(ry);
        for y in y0..y1 {
            for x in x0..x1 {
                let (dx, dy) = ((x as f32 + 0.5 - cx) / rx, (y as f32 + 0.5 - cy) / ry);
                let d = ((dx * dx + dy * dy).sqrt() - 1.0) * near;
                self.lay(x, y, colour, (0.5 - d).clamp(0.0, 1.0) * alpha);
            }
        }
    }

    /// Everything from `top` down, its top edge smoothed.
    fn below(&mut self, top: f32, colour: [u8; 4]) {
        for y in self.y..self.y + self.h as i32 {
            let cover = (y as f32 + 1.0 - top).clamp(0.0, 1.0);
            for x in self.x..self.x + self.w as i32 {
                self.lay(x, y, colour, cover);
            }
        }
    }

    fn into_raster(self, raster: &mut Raster) {
        raster.paste(self.x, self.y, self.w, self.h, &self.px);
    }
}

/// The ball in pose `p`: its outline, its body, a shine at its top left.
fn ball(p: Pose) -> Sheet {
    let pad = OUTLINE + 4.0;
    let (x, y) = ((p.x - p.rx - pad).floor() as i32, (p.y - p.ry - pad).floor() as i32);
    let (w, h) = ((2.0 * (p.rx + pad)).ceil() as u32 + 2, (2.0 * (p.ry + pad)).ceil() as u32 + 2);
    let mut s = Sheet::new(x, y, w, h);
    s.ellipse(p.x, p.y, p.rx + OUTLINE / 2.0, p.ry + OUTLINE / 2.0, BALL_EDGE, 1.0);
    s.ellipse(p.x, p.y, p.rx - OUTLINE / 2.0, p.ry - OUTLINE / 2.0, BALL, 1.0);
    s.ellipse(p.x - p.rx * 0.38, p.y - p.ry * 0.42, p.rx * 0.22, p.ry * 0.14, SHINE, 0.9);
    s
}

/// The shadow under pose `p`: smaller and fainter the higher the ball.
fn shadow(p: Pose) -> Sheet {
    let rx = RADIUS * 1.1 * (1.0 - 0.45 * p.lift);
    let ry = 16.0 * (1.0 - 0.45 * p.lift);
    let (x, y) = ((p.x - rx - 2.0).floor() as i32, (GROUND_Y + 14.0 - ry - 2.0).floor() as i32);
    let mut s = Sheet::new(x, y, (2.0 * rx).ceil() as u32 + 6, (2.0 * ry).ceil() as u32 + 6);
    s.ellipse(p.x, GROUND_Y + 14.0, rx, ry, SHADOW, 0.32 * (1.0 - 0.6 * p.lift));
    s
}

/// The ground, the hills behind it and the sun.
fn scenery() -> Sheet {
    let mut s = Sheet::new(0, 0, WIDTH, HEIGHT);
    s.ellipse(1560.0, 210.0, 95.0, 95.0, SUN, 1.0);
    s.ellipse(420.0, GROUND_Y + 60.0, 620.0, 230.0, HILL, 1.0);
    s.ellipse(1400.0, GROUND_Y + 90.0, 760.0, 250.0, HILL, 1.0);
    s.below(GROUND_Y - 4.0, FIELD_EDGE);
    s.below(GROUND_Y + 4.0, FIELD);
    s
}

/// The demo project, made fresh.
pub fn project() -> Project {
    let mut p = Project::new(NAME, WIDTH, HEIGHT, FPS);
    let mut scene: Clip = p.scenes.remove(0);
    scene.background = Rgba::from_rgb_hex(u32::from_be_bytes([0, SKY[0], SKY[1], SKY[2]]));
    scene.thumbnail_frame = THUMBNAIL_FRAME;
    // the ground: the scene's first row, one drawing as long as the animation
    let mut ground = scene.layers.remove(0);
    ground.name = "Ground".to_owned();
    let mut d = p.new_drawing(1, POSES * HOLD);
    if let Some(l) = d.layers.first_mut() {
        scenery().into_raster(&mut l.pixels);
    }
    ground.drawings = vec![d];
    let row = |p: &mut Project, name: &str, make: fn(Pose) -> Sheet| {
        let mut r = p.new_animation_layer(name);
        r.drawings = (0..POSES)
            .map(|i| {
                let mut d = p.new_drawing(1 + i * HOLD, HOLD);
                if let Some(l) = d.layers.first_mut() {
                    make(pose(i)).into_raster(&mut l.pixels);
                }
                d
            })
            .collect();
        r
    };
    let ball_row = row(&mut p, "Ball", ball);
    let shadow_row = row(&mut p, "Shadow", shadow);
    scene.layers = vec![ball_row, shadow_row, ground];
    p.scenes.push(scene);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ball_bounces_twice_squashing_and_stretching() {
        // on the ground at poses 0 and 6, squashed; highest at 3 and 9
        for i in [0, 6] {
            let p = pose(i);
            assert_eq!((p.lift, p.rx, p.ry), (0.0, 112.5, 72.0));
            assert!((p.y + p.ry - GROUND_Y).abs() < 1e-3, "touches the ground");
        }
        assert_eq!(pose(3).lift, 1.0);
        assert!((pose(3).y - (GROUND_Y - RADIUS - HEIGHT_MAX)).abs() < 1e-3);
        // stretched on the way down and up
        assert_eq!((pose(1).rx, pose(5).ry), (81.0, 100.8));
        assert_eq!(pose(2).rx, RADIUS);
        // across the canvas at an even pace, never off it
        assert_eq!((pose(0).x, pose(11).x, pose(99).x), (FROM_X, TO_X, TO_X));
        for i in 0..POSES {
            let p = pose(i);
            assert!(p.x - p.rx > 0.0 && p.x + p.rx < WIDTH as f32 && p.y - p.ry > 0.0);
        }
    }

    #[test]
    fn each_rows_layer_shows_in_its_layers_panel_thumbnail_on_every_frame() {
        // the ball starts near the canvas's left and ends near its right: the thumbnails showed
        // the canvas's middle, so stopped on frame 1 the ball's and the shadow's showed nothing
        let p = project();
        let scene = &p.scenes[0];
        for row in &scene.layers {
            for frame in [1, 7, 12, 24] {
                let Some(d) = row.drawings.iter().find(|d| d.covers(frame)) else { continue };
                let t = crate::editor::layer_thumbnail(d, 0, 40, 40).unwrap();
                // what it holds fitted whole: across or down most of the 40 (the flat shadow across,
                // the stretched ball down)
                let painted = |at: &dyn Fn(usize, usize) -> usize| {
                    (0..40).filter(|a| (0..40).any(|b| t.get(at(*a, b) * 4 + 3).is_some_and(|v| *v > 0))).count()
                };
                let (columns, rows) = (painted(&|x, y| y * 40 + x), painted(&|y, x| y * 40 + x));
                assert!(columns.max(rows) >= 36, "{} on {frame}: {columns} columns, {rows} rows painted", row.name);
            }
        }
    }

    #[test]
    fn the_demo_is_three_rows_of_our_drawings_that_save_and_read_back() {
        let p = project();
        assert_eq!((p.name.as_str(), p.width, p.height), (NAME, 1920, 1080));
        let scene = &p.scenes[0];
        assert_eq!((scene.fps, scene.length(), scene.thumbnail_frame), (24, 24, 7));
        let names: Vec<&str> = scene.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Ball", "Shadow", "Ground"]);
        assert_eq!(scene.layers[0].drawings.len(), 12);
        assert_eq!((scene.layers[0].drawings[11].start, scene.layers[0].drawings[11].length), (23, 2));
        // the ball's middle at pose 3 is its colour, the sky above it clear on its row
        let top = pose(3);
        let px = scene.layers[0].drawings[3].layers[0].pixels.pixel(top.x as u32, top.y as u32);
        assert_eq!(px, BALL);
        assert_eq!(scene.layers[0].drawings[3].layers[0].pixels.pixel(top.x as u32, 20)[3], 0);
        // the outline is dark at the ball's edge
        let edge =
            scene.layers[0].drawings[0].layers[0].pixels.pixel(pose(0).x as u32, (pose(0).y - pose(0).ry) as u32);
        assert!(edge[0] < 0x80 && edge[3] > 200, "{edge:?}");
        // the ground fills the bottom; the shadow is fainter when the ball is high
        let g = &scene.layers[2].drawings[0].layers[0].pixels;
        assert_eq!(g.pixel(10, HEIGHT - 1), FIELD);
        let shade = |i: usize| {
            scene.layers[1].drawings[i].layers[0].pixels.pixel(pose(i as u32).x as u32, (GROUND_Y + 14.0) as u32)[3]
        };
        assert!(shade(0) > shade(3) && shade(3) > 0);
        // saved and read back as it is
        let bytes = tooncraft_engine::projfile::write(&p, &Default::default(), 1_700_000_000).unwrap();
        let back = tooncraft_engine::projfile::read(&bytes).unwrap().project;
        assert_eq!(back.scenes[0].layers.len(), 3);
        assert_eq!(back.scenes[0].layers[0].drawings[3].layers[0].pixels.pixel(top.x as u32, top.y as u32), BALL);
        let summary = tooncraft_engine::projfile::peek(&bytes).unwrap();
        assert_eq!((summary.name.as_str(), summary.fps), (NAME, 24));
        assert!(summary.thumbnail.is_some());
        // small enough to ship in every first launch
        assert!(bytes.len() < 1_500_000, "{} bytes", bytes.len());
    }
}
