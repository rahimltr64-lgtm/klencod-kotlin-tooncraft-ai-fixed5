//! The scene's camera: a rectangle of its own resolution, `(0, 0)` to `(width, height)` in its own
//! space, placed on the canvas by its row's transform (moved, turned and scaled, keyed as any
//! transform). A scene has one camera at most, a row of its timeline with no drawings.
//!
//! In the editor the canvas shows as always, the camera as an outline round its rectangle (and,
//! while playing or always when asked, everything outside it darkened). Exports draw each frame
//! through it: a picture of its resolution, the canvas carried into it by the inverse of its
//! matrix at that frame.

use crate::geom::{Affine, Vec2};
use crate::keyframes::Keyframes;
use crate::transform::{CHANNELS, Transform};

/// How much darker the outside of the camera shows, unless changed.
pub const DEFAULT_DARKENING: f32 = 0.5;
/// The least and most a side of its resolution takes.
pub const MIN_SIDE: u32 = 1;
pub const MAX_SIDE: u32 = 4096;
/// While playing with the view following the camera, how much of the room the camera fills.
pub const FOLLOW_FIT: f32 = 0.9;
/// The outline's width on the screen (points).
pub const OUTLINE_WIDTH: f32 = 1.0;
/// The name a new camera gets.
pub const NAME: &str = "Camera";

/// A camera's own settings (its place is its row's transform).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub width: u32,
    pub height: u32,
    /// How much darker the outside shows (0 to 1).
    pub darkening: f32,
    /// The outside shows darkened while not playing too.
    pub always_darken: bool,
    /// Where the camera was when parallax was last reset (kept for the file).
    pub parallax_origin: Vec2,
}

impl Camera {
    /// A camera of `width` × `height` pixels with the other settings as a new one has them.
    pub fn new(width: u32, height: u32) -> Camera {
        Camera {
            width: width.clamp(MIN_SIDE, MAX_SIDE),
            height: height.clamp(MIN_SIDE, MAX_SIDE),
            darkening: DEFAULT_DARKENING,
            always_darken: false,
            parallax_origin: Vec2::ZERO,
        }
    }

    /// Its size in its own space.
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.width as f32, self.height as f32)
    }

    /// The middle of its rectangle in its own space (where its pivot sits).
    pub fn centre(&self) -> Vec2 {
        self.size() * 0.5
    }

    /// The transform a new camera of this size gets: its middle on the canvas's middle, about its
    /// middle, so a camera of the canvas's size frames the canvas exactly.
    pub fn placed_on(&self, canvas: (u32, u32)) -> Transform {
        let at = Vec2::new(canvas.0 as f32 / 2.0, canvas.1 as f32 / 2.0);
        Transform { position: at, pivot: Some(self.centre()), ..Transform::default() }
    }

    /// Whether `darkening` shows the outside darkened (playing, or always).
    pub fn darkens(&self, playing: bool) -> bool {
        (playing || self.always_darken) && self.darkening > 0.0
    }
}

/// The map from camera space to the canvas at clip frame `frame` (from 1): its transform there.
pub fn matrix_at(transform: &Transform, keys: &Keyframes, frame: u32) -> Affine {
    transform.tweened(keys, i64::from(frame) - 1).matrix()
}

/// The corners of the camera's rectangle on the canvas through `m`, clockwise from its top left.
pub fn corners(camera: &Camera, m: Affine) -> [Vec2; 4] {
    let s = camera.size();
    [Vec2::ZERO, Vec2::new(s.x, 0.0), s, Vec2::new(0.0, s.y)].map(|p| m.apply(p))
}

/// The last frame the camera's row counts as reaching: the latest frame any of its transform
/// keys is kept at (as kept: from 0), or 1 without keys.
pub fn last_frame(keys: &Keyframes) -> u32 {
    let latest =
        CHANNELS.iter().filter_map(|id| keys.channel(id)).filter_map(|c| c.keys.iter().map(|k| k.frame).max()).max();
    match latest {
        Some(f) if f >= 0 => u32::try_from(f).unwrap_or(u32::MAX),
        _ => 1,
    }
}

/// The view that shows the camera (camera space to the canvas through `m`) upright, centred in
/// the room `room` (`[x, y, width, height]`, view units) and as large as [`FOLLOW_FIT`] of the
/// room it fits: the map from the canvas to the view. None for a camera that can't be undone.
pub fn follow_view(camera: &Camera, m: Affine, room: [f32; 4]) -> Option<Affine> {
    let [x, y, w, h] = room;
    let s = camera.size();
    if !(w > 0.0 && h > 0.0 && s.x > 0.0 && s.y > 0.0) {
        return None;
    }
    let fit = (w / s.x).min(h / s.y) * FOLLOW_FIT;
    let (fw, fh) = (s.x * fit, s.y * fit);
    let place = Affine { a: fit, b: 0.0, c: 0.0, d: fit, e: x + (w - fw) / 2.0, f: y + (h - fh) / 2.0 };
    Some(m.inverse()?.then(place))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::easing::Easing;
    use crate::keyframes::{Channel, FLOAT, KeyValue, ROTATION, SCALE_X};

    fn near(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-3
    }

    #[test]
    fn a_new_camera_frames_the_canvas_and_keeps_its_sides_in_range() {
        let c = Camera::new(1920, 1080);
        let m = c.placed_on((1920, 1080)).matrix();
        let k = corners(&c, m);
        assert!(near(k[0], Vec2::ZERO) && near(k[2], Vec2::new(1920.0, 1080.0)));
        assert_eq!(Camera::new(0, 9000), Camera { width: 1, height: 4096, ..Camera::new(1, 4096) });
        assert_eq!(c.darkening, 0.5);
        assert!(!c.darkens(false) && c.darkens(true));
        assert!(Camera { always_darken: true, ..c }.darkens(false));
        assert!(!Camera { darkening: 0.0, ..c }.darkens(true));
    }

    #[test]
    fn scaled_up_the_camera_takes_in_more_of_the_canvas_about_its_middle() {
        let c = Camera::new(200, 100);
        let t = Transform { scale: Vec2::new(2.0, 2.0), ..c.placed_on((200, 100)) };
        let k = corners(&c, t.matrix());
        assert!(near(k[0], Vec2::new(-100.0, -50.0)) && near(k[2], Vec2::new(300.0, 150.0)));
    }

    #[test]
    fn the_last_frame_is_the_latest_key_as_kept_or_one() {
        let mut keys = Keyframes::default();
        assert_eq!(last_frame(&keys), 1);
        let mut rot = Channel::new(ROTATION, FLOAT);
        rot.set(99, KeyValue::Float(1.0), &Easing::default());
        let mut sx = Channel::new(SCALE_X, FLOAT);
        sx.set(40, KeyValue::Float(2.0), &Easing::default());
        keys.channels = vec![rot, sx];
        assert_eq!(last_frame(&keys), 99);
        // keys of other properties don't count
        let mut op = Channel::new(crate::keyframes::OPACITY, FLOAT);
        op.set(500, KeyValue::Float(0.5), &Easing::default());
        keys.channels.push(op);
        assert_eq!(last_frame(&keys), 99);
    }

    #[test]
    fn the_follow_view_shows_the_camera_upright_and_centred_at_nine_tenths() {
        let c = Camera::new(200, 100);
        // turned a quarter and moved
        let t = Transform {
            rotation: std::f32::consts::FRAC_PI_2,
            position: Vec2::new(500.0, 400.0),
            ..c.placed_on((0, 0))
        };
        let m = t.matrix();
        let v = follow_view(&c, m, [10.0, 20.0, 1000.0, 1000.0]).unwrap_or(Affine::IDENTITY);
        // the camera's corners land on a 900 × 450 box centred in the room
        let k = corners(&c, m).map(|p| v.apply(p));
        assert!(near(k[0], Vec2::new(60.0, 295.0)), "{:?}", k[0]);
        assert!(near(k[2], Vec2::new(960.0, 745.0)), "{:?}", k[2]);
        assert!(follow_view(&c, m, [0.0, 0.0, 0.0, 10.0]).is_none());
    }
}
