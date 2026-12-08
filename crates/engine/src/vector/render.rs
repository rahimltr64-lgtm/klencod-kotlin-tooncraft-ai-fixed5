//! Laying filled outlines onto a picture: a colour over what is there by the coverage, or the
//! coverage taken out of it.

use crate::colour::Rgba;
use crate::geom::IRect;
use crate::raster::{Raster, TILE, tiles_over};
use crate::vector::scan::Coverage;

/// How a filled outline goes onto the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lay {
    /// The colour over what is there.
    #[default]
    Over,
    /// What is there taken away as far as the outline covers it.
    Erase,
}

/// Where coverage `cov` is laid on `target`: as far as the picture reaches (past its canvas only
/// where the coverage was worked out there; see [`Raster::reach`]), marked as reaching past it
/// when it does.
fn laid_area(target: &mut Raster, cov: &Coverage) -> IRect {
    let rect = cov.rect.intersect(target.reach());
    if !rect.is_empty() && rect.intersect(target.bounds()) != rect {
        target.mark_past_edge();
    }
    rect
}

/// Lays `colour` (straight alpha) onto `target` as far as `cov` covers each pixel.
pub fn lay(target: &mut Raster, cov: &Coverage, colour: Rgba, how: Lay) {
    let rect = laid_area(target, cov);
    if rect.is_empty() {
        return;
    }
    let c = colour.clamped();
    let tiles: Vec<(i32, i32)> = tiles_over(rect).collect();
    for (tx, ty) in tiles {
        let (ox, oy) = (tx * TILE as i32, ty * TILE as i32);
        let area = rect.intersect(IRect::new(ox, oy, ox + TILE as i32, oy + TILE as i32));
        if area.is_empty() {
            continue;
        }
        if how == Lay::Erase && target.tile_at(tx, ty).is_none() {
            continue;
        }
        let Some(tile) = target.tile_mut_at(tx, ty) else { continue };
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let k = cov.at(x, y);
                if k <= 0.0 {
                    continue;
                }
                let i = (((y - oy) as u32 * TILE + (x - ox) as u32) * 4) as usize;
                let Some([r, g, b, a]) = tile.px.get_mut(i..i + 4) else { continue };
                let under = [*r, *g, *b, *a].map(|v| f32::from(v) / 255.0);
                let out = match how {
                    Lay::Erase => under.map(|v| v * (1.0 - k)),
                    Lay::Over => {
                        let sa = c.a * k;
                        let keep = 1.0 - sa;
                        [
                            c.r * sa + under[0] * keep,
                            c.g * sa + under[1] * keep,
                            c.b * sa + under[2] * keep,
                            sa + under[3] * keep,
                        ]
                    }
                };
                for (o, v) in [r, g, b, a].into_iter().zip(out) {
                    *o = (v * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// Lays the colour `colour_of` gives each pixel (straight alpha) onto `target` over what is
/// there, as far as `cov` covers it.
pub fn lay_by(target: &mut Raster, cov: &Coverage, colour_of: impl Fn(i32, i32) -> Rgba) {
    let rect = laid_area(target, cov);
    if rect.is_empty() {
        return;
    }
    let tiles: Vec<(i32, i32)> = tiles_over(rect).collect();
    for (tx, ty) in tiles {
        let (ox, oy) = (tx * TILE as i32, ty * TILE as i32);
        let area = rect.intersect(IRect::new(ox, oy, ox + TILE as i32, oy + TILE as i32));
        if area.is_empty() {
            continue;
        }
        let Some(tile) = target.tile_mut_at(tx, ty) else { continue };
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let k = cov.at(x, y);
                if k <= 0.0 {
                    continue;
                }
                let c = colour_of(x, y).clamped();
                let i = (((y - oy) as u32 * TILE + (x - ox) as u32) * 4) as usize;
                let Some([r, g, b, a]) = tile.px.get_mut(i..i + 4) else { continue };
                let under = [*r, *g, *b, *a].map(|v| f32::from(v) / 255.0);
                let sa = c.a * k;
                let keep = 1.0 - sa;
                let out = [
                    c.r * sa + under[0] * keep,
                    c.g * sa + under[1] * keep,
                    c.b * sa + under[2] * keep,
                    sa + under[3] * keep,
                ];
                for (o, v) in [r, g, b, a].into_iter().zip(out) {
                    *o = (v * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Vec2;
    use crate::vector::scan::{FillRule, coverage};

    #[test]
    fn a_shape_lays_its_colour_and_an_eraser_takes_it_away() {
        let mut r = Raster::new(100, 100);
        let sq = vec![Vec2::new(10.0, 10.0), Vec2::new(30.0, 10.0), Vec2::new(30.0, 30.0), Vec2::new(10.0, 30.0)];
        let cov = coverage(&[sq], FillRule::NonZero, IRect::from_size(100, 100));
        lay(&mut r, &cov, Rgba::new(1.0, 0.0, 0.0, 1.0), Lay::Over);
        assert_eq!(r.pixel(20, 20), [255, 0, 0, 255]);
        assert_eq!(r.pixel(5, 5), [0, 0, 0, 0]);
        let half = vec![Vec2::new(0.0, 0.0), Vec2::new(20.0, 0.0), Vec2::new(20.0, 100.0), Vec2::new(0.0, 100.0)];
        let cut = coverage(&[half], FillRule::NonZero, IRect::from_size(100, 100));
        lay(&mut r, &cut, Rgba::BLACK, Lay::Erase);
        assert_eq!(r.pixel(15, 20), [0, 0, 0, 0]);
        assert_eq!(r.pixel(25, 20), [255, 0, 0, 255]);
        // a see-through colour over another: premultiplied
        lay(&mut r, &cov, Rgba::new(0.0, 0.0, 1.0, 0.5), Lay::Over);
        assert_eq!(r.pixel(25, 20), [128, 0, 128, 255]);
    }
}
