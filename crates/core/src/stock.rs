//! The stock brushes: the sets a new library starts with. Each brush is the app's own variant of a
//! familiar default brush: its settings (kept in `stock_brushes.rs`, written by a script) are each
//! moved by 1 % to 3 % from the type it follows, the move fixed by the brush's name, its name is its
//! own, and its shape and grain are pictures drawn by the app (see
//! `tooncraft_engine::brush::textures`).

use tooncraft_engine::brush::{BlendMode, BrushMode, BrushSettings, GrainMode, LineCap, LineJoin, Setting, Switch};

use crate::brushes::Collection;
use crate::icons::Icon;

/// A stock set as `stock_brushes.rs` keeps it.
pub(crate) struct StockSet {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: Icon,
    pub brushes: &'static [StockBrush],
}

/// A stock brush as `stock_brushes.rs` keeps it: its choices, its settings where they differ from a
/// new brush's, and its second brush with how the two combine.
pub(crate) struct StockBrush {
    pub id: &'static str,
    pub name: &'static str,
    pub mode: BrushMode,
    pub blend: BlendMode,
    pub grain_blend: BlendMode,
    pub per_stroke: bool,
    pub shape: &'static str,
    pub grain: &'static str,
    pub cap: LineCap,
    pub join: LineJoin,
    pub numbers: &'static [(Setting, f32)],
    pub switches: &'static [(Switch, bool)],
    pub dual: Option<(&'static StockBrush, BlendMode)>,
}

/// A stock brush's id, a stock set's.
pub(crate) fn brush_id(short: &str) -> String {
    format!("tooncraft.brush.{short}")
}

pub(crate) fn set_id(short: &str) -> String {
    format!("tooncraft.brushes.{short}")
}

impl StockBrush {
    /// Its settings, from a new brush's (each kept in its range).
    fn settings(&self) -> BrushSettings {
        let mut b = BrushSettings::new_brush();
        self.name.clone_into(&mut b.name);
        b.mode = self.mode;
        b.blend_mode = self.blend;
        b.grain_blend_mode = self.grain_blend;
        b.grain_mode = if self.per_stroke { GrainMode::PerStroke } else { GrainMode::PerStamp };
        self.shape.clone_into(&mut b.shape);
        self.grain.clone_into(&mut b.grain);
        b.line_cap = self.cap;
        b.line_join = self.join;
        for &(s, v) in self.numbers {
            s.set(&mut b, v);
        }
        for &(w, on) in self.switches {
            w.set(&mut b, on);
        }
        if let Some((second, blend)) = self.dual {
            let mut d = second.settings();
            // how it combines is the first brush's to keep, and its size against the first's
            d.blend_mode = BlendMode::Normal;
            d.relative_dual_size = 1.0;
            d.dual = None;
            b.dual = Some(Box::new(d));
            b.dual_blend_mode = blend;
        }
        b.clamped()
    }

    /// The brush as the library holds it.
    pub(crate) fn brush(&self) -> BrushSettings {
        let mut b = self.settings();
        b.id = brush_id(self.id);
        b
    }
}

/// The stock sets as collections, in the order a new library shows them.
pub(crate) fn sets() -> Vec<Collection> {
    crate::stock_brushes::SETS
        .iter()
        .map(|s| Collection {
            id: set_id(s.id),
            name: s.name.to_owned(),
            icon: s.icon,
            brushes: s.brushes.iter().map(StockBrush::brush).collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests;
