//! Parallax: layers carried along with the scene's camera by their depth, so the far ones (depth
//! 1) stay put in the camera's view while the near ones (depth 0) stay on the canvas.
//!
//! The camera's offset at a frame is its own map's move (where its space's origin lands on the
//! canvas, its Noise, Orient and Spin applied) less the place kept when parallax was last reset
//! (`pO`). A layer moves by that offset times the sum of the depths along its chain, straight on
//! the canvas, outside everything else: the depth of the top-level row (or the top-level group of
//! rows) it is in, then those of the groups of layers round it in its drawing and its own. Rows
//! and groups of rows inside a group of rows ride on that group's alone. A depth comes from a
//! layer's shown Parallax effect (the last one, when there are several); the camera's own is
//! never used. Without a camera, or with no shown Parallax of any depth in the scene, nothing
//! moves; and nothing moves while effects are hidden.

use std::sync::Arc;

use crate::effects::{Effect, EffectKind};
use crate::geom::{Affine, Vec2};
use crate::keyframes::Keyframes;
use crate::project::Clip;
use crate::transform::Transform;

/// The depth a layer with `effects` is given: its last shown Parallax's, 0 without one.
pub fn depth_of(effects: &[Effect]) -> f32 {
    effects
        .iter()
        .filter(|e| e.visible)
        .filter_map(|e| match e.kind {
            EffectKind::Parallax { depth } if depth.is_finite() => Some(depth),
            _ => None,
        })
        .next_back()
        .unwrap_or(0.0)
}

/// Whether `effects` hold a Parallax effect at all (shown or not, of any depth).
pub fn has_parallax(effects: &[Effect]) -> bool {
    effects.iter().any(|e| matches!(e.kind, EffectKind::Parallax { .. }))
}

/// The scene's camera as parallax reads it: its place and keys, its modifiers, the scene's rate
/// and the place kept at the last reset.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraPlace {
    pub transform: Transform,
    pub keyframes: Keyframes,
    pub effects: Vec<Effect>,
    pub fps: u32,
    pub origin: Vec2,
}

impl CameraPlace {
    /// The camera's offset at scene frame `frame` (from 1): its map's move there less its origin.
    pub fn offset(&self, frame: u32) -> Vec2 {
        let local = i64::from(frame) - 1;
        let m =
            crate::effects::modifiers::transform_at(&self.effects, &self.transform, &self.keyframes, local, self.fps)
                .matrix();
        let off = Vec2::new(m.e, m.f) - self.origin;
        if off.is_finite() { off } else { Vec2::ZERO }
    }

    /// The move of a chain of depth `depth` at scene frame `frame` (from 1).
    pub fn shift(&self, frame: u32, depth: f32) -> Affine {
        if depth == 0.0 || !depth.is_finite() {
            return Affine::IDENTITY;
        }
        Affine::translate(self.offset(frame) * depth)
    }
}

/// What a row keeps of the scene's camera for parallax (set when the scene's groups are settled;
/// not kept in files and no part of what the row is).
#[derive(Clone, Debug, Default)]
pub struct ParallaxLink(pub Option<Arc<CameraPlace>>);

impl PartialEq for ParallaxLink {
    fn eq(&self, _: &ParallaxLink) -> bool {
        true
    }
}

impl Clip {
    /// The camera parallax reads in this scene: none without a camera, or when no layer but the
    /// camera has a shown Parallax of some depth.
    pub fn parallax_camera(&self) -> Option<Arc<CameraPlace>> {
        let i = self.camera_row()?;
        let row = self.layers.get(i)?;
        let camera = row.camera?;
        let deep = |effects: &[Effect]| depth_of(effects) != 0.0;
        let any = self.layers.iter().enumerate().any(|(k, r)| {
            k != i && (deep(&r.effects) || r.drawings.iter().flat_map(|d| d.layers.iter()).any(|l| deep(&l.effects)))
        });
        any.then(|| {
            Arc::new(CameraPlace {
                transform: row.transform,
                keyframes: row.keyframes.clone(),
                effects: row.effects.clone(),
                fps: self.fps,
                origin: camera.parallax_origin,
            })
        })
    }

    /// Whether any layer of the scene (its rows', the camera's, any drawing's) holds a Parallax
    /// effect, shown or not: the camera's Parallax card shows then.
    pub fn holds_parallax(&self) -> bool {
        self.layers.iter().any(|r| {
            has_parallax(&r.effects)
                || r.drawings.iter().flat_map(|d| d.layers.iter()).any(|l| has_parallax(&l.effects))
        })
    }
}

#[cfg(test)]
mod tests;
