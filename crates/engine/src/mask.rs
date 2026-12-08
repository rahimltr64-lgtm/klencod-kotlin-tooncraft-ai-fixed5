//! Layer masks: a layer can be masked by the layer under it, showing only where that one is painted.
//!
//! Each layer and row keeps three switches. One that is *clipped* is masked by the nearest layer
//! under it in its list that isn't (its *base*): a run of clipped layers shares one base, and a
//! clipped layer with no base under it shows unmasked. The base and its run make a masked group
//! (see `layered`): the base laid as an opaque colour (unless it *hides* itself), the run over it,
//! each with its own opacity and mode, the whole kept where the base covers (its alpha, after its own
//! opacity, effects and transform), or where it doesn't when the base is *inverted*, then laid over
//! what is under the base with the base's mode. Visibility doesn't change who masks whom: a hidden
//! base masks everything away (or nothing, inverted).
//!
//! The same holds for a drawing's layers and for a scene's rows.

use serde_json::{Value, json};

use crate::brush::BlendMode;
use crate::layered::Layered;
use crate::projfile::json::bool_at;
use crate::raster::Raster;

/// A layer's or row's masking switches, as project files keep them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Masking {
    /// Masked by the layer under it (the nearest one under it that isn't).
    pub clipped: bool,
    /// Used as a mask, it doesn't show itself.
    pub hidden: bool,
    /// Used as a mask, it keeps what is over it where it isn't painted.
    pub inverted: bool,
}

impl Masking {
    /// The switches from a layer record's masking record (each off when missing).
    pub fn read(v: Option<&Value>) -> Masking {
        let on = |key: &str| v.and_then(|m| bool_at(m, key)).unwrap_or(false);
        Masking { clipped: on("cl"), hidden: on("hM"), inverted: on("iv") }
    }

    /// The masking record a layer record keeps (files keep one only when a switch is on).
    pub fn json(self) -> Value {
        json!({"v": 1, "cl": self.clipped, "hM": self.hidden, "iv": self.inverted})
    }

    /// Whether any switch is on.
    pub fn any(self) -> bool {
        self.clipped || self.hidden || self.inverted
    }
}

/// A stack's entries, bottom first (each its switches, the mode it lays a group with as a base, and
/// what it shows, perhaps nothing), laid out with their masks.
pub fn arrange<T>(stack: Vec<(Masking, BlendMode, Vec<Layered<T>>)>) -> Vec<Layered<T>> {
    let clipped: Vec<bool> = stack.iter().map(|(m, _, _)| m.clipped).collect();
    let mut out = Vec::new();
    // the group a base opened, its run gathering
    let mut open: Option<Layered<T>> = None;
    for (i, (m, blend, items)) in stack.into_iter().enumerate() {
        let next = clipped.get(i + 1).copied().unwrap_or(false);
        match open.as_mut() {
            Some(Layered::Masked { members, .. }) if m.clipped => {
                members.extend(items);
                if !next {
                    out.extend(open.take());
                }
            }
            _ if !m.clipped && next => {
                open = Some(Layered::Masked {
                    base: items,
                    show_base: !m.hidden,
                    inverted: m.inverted,
                    members: Vec::new(),
                    blend,
                });
            }
            _ => out.extend(items),
        }
    }
    out
}

/// Each pixel of `picture` times the alpha of `mask` there (a picture of the same size), or what is
/// left of it (`inverted`).
pub fn keep_where(picture: &mut Raster, mask: &Raster, inverted: bool) {
    let (cols, rows) = picture.grid();
    if mask.grid() != (cols, rows) {
        return;
    }
    // (its tiles past the canvas too)
    let past = picture.beyond_tiles().iter().flat_map(|b| b.keys().copied()).collect::<Vec<_>>();
    let grid = (0..rows).flat_map(|ty| (0..cols).map(move |tx| (tx as i32, ty as i32)));
    for (tx, ty) in grid.chain(past) {
        if picture.tile_at(tx, ty).is_none() {
            continue;
        }
        let cover = mask.tile_at(tx, ty);
        if cover.is_none() && inverted {
            continue;
        }
        let Some(tile) = picture.tile_mut_at(tx, ty) else { continue };
        match &cover {
            None => tile.px.fill(0),
            Some(c) => {
                for (p, m) in tile.px.as_chunks_mut::<4>().0.iter_mut().zip(c.px.as_chunks::<4>().0) {
                    let a = f32::from(m[3]) / 255.0;
                    let k = if inverted { 1.0 - a } else { a };
                    for v in p.iter_mut() {
                        *v = (f32::from(*v) * k).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
    picture.drop_clear_tiles();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::TILE;

    fn clip() -> Masking {
        Masking { clipped: true, ..Masking::default() }
    }

    fn one(n: u32) -> Vec<Layered<u32>> {
        vec![Layered::One(n)]
    }

    #[test]
    fn the_switches_are_read_and_written_as_files_keep_them() {
        let m = Masking::read(Some(&json!({"v": 1, "cl": true, "hM": false, "iv": true})));
        assert_eq!(m, Masking { clipped: true, hidden: false, inverted: true });
        assert_eq!(m.json(), json!({"v": 1, "cl": true, "hM": false, "iv": true}));
        assert!(m.any() && !Masking::default().any());
        assert_eq!(Masking::read(None), Masking::default());
        assert_eq!(Masking::read(Some(&json!({"v": 1}))), Masking::default());
    }

    #[test]
    fn a_run_of_clipped_layers_shares_the_nearest_unclipped_layer_under_it() {
        let hide = Masking { hidden: true, inverted: true, ..Masking::default() };
        let (n, screen) = (BlendMode::Normal, BlendMode::Screen);
        // 0 plain, 1 a hidden inverted base in Screen, 2 and 3 clipped to it, 4 plain, 5 clipped to 4
        let laid = arrange(vec![
            (Masking::default(), n, one(0)),
            (hide, screen, one(1)),
            (clip(), n, one(2)),
            (clip(), n, one(3)),
            (Masking::default(), n, one(4)),
            (clip(), n, one(5)),
        ]);
        assert_eq!(
            laid,
            vec![
                Layered::One(0),
                Layered::Masked {
                    base: one(1),
                    show_base: false,
                    inverted: true,
                    members: vec![Layered::One(2), Layered::One(3)],
                    blend: screen,
                },
                Layered::Masked { base: one(4), show_base: true, inverted: false, members: one(5), blend: n },
            ]
        );
        // clipped with nothing under it: unmasked; a base's switches mean nothing without a run
        let laid = arrange(vec![(clip(), n, one(0)), (clip(), n, one(1)), (hide, n, one(2))]);
        assert_eq!(laid, vec![Layered::One(0), Layered::One(1), Layered::One(2)]);
        // an entry showing nothing still takes part: a hidden base masks its run
        let laid = arrange(vec![(Masking::default(), n, Vec::new()), (clip(), n, one(1))]);
        assert_eq!(
            laid,
            vec![Layered::Masked { base: Vec::new(), show_base: true, inverted: false, members: one(1), blend: n }]
        );
    }

    #[test]
    fn pictures_are_kept_where_the_mask_covers() {
        let mut picture = Raster::new(TILE * 2, 4);
        picture.paste(0, 0, TILE * 2, 4, &vec![200; (TILE * 2 * 4 * 4) as usize]);
        let mut mask = Raster::new(TILE * 2, 4);
        mask.paste(0, 0, 2, 1, &[0, 0, 0, 255, 0, 0, 0, 128]);
        let mut kept = picture.clone();
        keep_where(&mut kept, &mask, false);
        assert_eq!(kept.pixel(0, 0), [200; 4]);
        assert_eq!(kept.pixel(1, 0), [100; 4]);
        assert_eq!(kept.pixel(0, 1), [0; 4]);
        // the second tile has no mask at all: gone
        assert_eq!(kept.pixel(TILE + 1, 0), [0; 4]);
        let mut kept = picture.clone();
        keep_where(&mut kept, &mask, true);
        assert_eq!(kept.pixel(0, 0), [0; 4]);
        assert_eq!(kept.pixel(0, 1), [200; 4]);
        assert_eq!(kept.pixel(TILE + 1, 0), [200; 4]);
    }
}
