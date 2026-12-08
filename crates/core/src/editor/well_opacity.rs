//! The colour picker's opacity slider: under the picker's page (not on Palettes) while the colour it
//! edits takes an alpha — a path layer's fill or stroke (a gradient's selected stop), a text layer's
//! colour or stroke colour, a drop shadow's or a stroke effect's colour, the ruler's colour. The
//! brush's colour, a guide's, a chroma key's, a marker's and the paper's take none. Its track runs
//! from clear to the colour at full strength over a checker; moving it sets the alpha, the colour
//! kept, keyed as the well's colour is (a run of moves one undo step).

use tooncraft_engine::colour::Rgba;
use tooncraft_engine::effects::EffectKind;

use super::Editor;
use super::effects::{EffectControl, Well};

/// How many colours the slider's track is drawn through (evenly spaced, from clear black to the
/// colour at full strength, mixed straight).
pub const OPACITY_STOPS: usize = 5;

/// `c` as `0xAARRGGBB`.
pub(crate) fn argb(c: Rgba) -> u32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (byte(c.a) << 24) | (byte(c.r) << 16) | (byte(c.g) << 8) | byte(c.b)
}

/// The slider's track for colour `c`: [`OPACITY_STOPS`] colours from clear black to `c` at full
/// strength, mixed straight (alpha and colour alike), as `0xAARRGGBB`.
pub fn opacity_stops(c: Rgba) -> Vec<u32> {
    let last = (OPACITY_STOPS - 1) as f32;
    (0..OPACITY_STOPS)
        .map(|k| {
            let t = k as f32 / last;
            argb(Rgba::new(c.r * t, c.g * t, c.b * t, t))
        })
        .collect()
}

impl Editor {
    /// The colour the open well holds, when it takes an alpha (see the module's notes); a well
    /// holding nothing (no fill, no stroke) reads as clear black.
    pub fn well_opacity(&self) -> Option<Rgba> {
        let (well, _) = self.colour_target?;
        let takes = match well {
            Well::Effect { row, id } => self
                .effect_list(row)?
                .iter()
                .find(|e| e.id == id)
                .is_some_and(|e| matches!(e.kind, EffectKind::DropShadow { .. } | EffectKind::Stroke { .. })),
            Well::Path { .. } | Well::Text { .. } => true,
            Well::Guide { slot } => slot == super::guides::RULER_SLOT,
            Well::Marker { .. } | Well::Paper => false,
        };
        takes.then(|| self.effect_colour().unwrap_or(Rgba::TRANSPARENT))
    }

    /// The opacity slider moved to `alpha` (0 … 1): the open well's colour at that alpha. False
    /// when the well takes no alpha or nothing changed.
    pub fn set_well_opacity(&mut self, alpha: f32) -> bool {
        let Some(was) = self.well_opacity() else { return false };
        let Some((well, _)) = self.colour_target else { return false };
        let a = if alpha.is_finite() { alpha.clamp(0.0, 1.0) } else { was.a };
        let c = was.with_alpha(a);
        match well {
            Well::Effect { row, id } => self.set_effect_colour(row, id, EffectControl::Colour, c),
            Well::Path { id, stroke } => self.set_path_colour(id, stroke, c, true),
            Well::Text { id, stroke } => self.set_text_colour(id, stroke, c, true),
            Well::Guide { slot } => self.set_guide_colour(slot, c),
            Well::Marker { .. } | Well::Paper => false,
        }
    }
}

#[cfg(test)]
mod tests;
