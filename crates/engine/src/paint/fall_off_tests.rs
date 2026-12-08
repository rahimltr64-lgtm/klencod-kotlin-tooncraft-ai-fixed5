//! Fall-Off as the screen shows it: a long zigzag of a 50 px round brush at 10 % spacing (a stamp
//! every 5 px) and Fall-Off 100 %, white over a clear layer, read row by row along its middle.

use super::*;
use crate::brush::stroke::Colours;
use crate::brush::{Sample, StrokeBuilder};

/// Eleven rows 1005 px long along their middles, 100 px apart, joined at alternate ends.
const ROWS: usize = 11;
const ROW: f32 = 1005.0;
const DROP: f32 = 100.0;
const LEFT: f32 = 40.0;
const TOP: f32 = 40.0;

/// The zigzag's corners, in order.
fn zigzag() -> Vec<(f32, f32)> {
    let mut corners = vec![(LEFT, TOP)];
    for r in 0..ROWS {
        let y = TOP + r as f32 * DROP;
        let to = if r % 2 == 0 { LEFT + ROW } else { LEFT };
        corners.push((to, y));
        if r + 1 < ROWS {
            corners.push((to, y + DROP));
        }
    }
    corners
}

/// The points along the zigzag, a pixel apart.
fn path() -> Vec<(f32, f32)> {
    let corners = zigzag();
    let mut out = Vec::new();
    for w in corners.windows(2) {
        let (a, z) = (w[0], w[1]);
        let n = ((z.0 - a.0).abs() + (z.1 - a.1).abs()).round() as usize;
        out.extend((0..n).map(|i| {
            let k = i as f32 / n as f32;
            (a.0 + (z.0 - a.0) * k, a.1 + (z.1 - a.1) * k)
        }));
    }
    out.push(corners[corners.len() - 1]);
    out
}

/// The zigzag painted with `fall_off`: the layer after the stroke.
fn painted(fall_off: f32) -> Raster {
    let mut b = BrushSettings::new_brush();
    b.fall_off = fall_off;
    b.spacing = 0.1;
    b.smoothing = 0.0;
    let colours = Colours { primary: Rgba::WHITE, secondary: Rgba::BLACK };
    let mut s = StrokeBuilder::new(&b, 50.0, colours, 3);
    let mut dabs = Vec::new();
    // a pen sample a pixel, 2 ms apart
    for (i, (x, y)) in path().into_iter().enumerate() {
        let mut smp = Sample::new(x, y, 1.0);
        smp.time = Some(i as f64 * 0.002);
        dabs.extend(s.add(smp));
    }
    dabs.extend(s.finish());
    let mut layer = Raster::new(1100, 1120);
    let mut paint = StrokePaint::new(&layer, Rgba::WHITE, 1.0, &b, PaintMode::Paint);
    let r = paint.add_dabs(&dabs);
    paint.apply(&mut layer, r);
    layer
}

/// Row `r`'s mean coverage (0..1) along its middle, 60 px left out at either end.
fn row_cover(layer: &Raster, r: usize) -> f32 {
    let y = (TOP + r as f32 * DROP) as u32;
    let xs = (LEFT as u32 + 60)..(LEFT as u32 + ROW as u32 - 60);
    let n = xs.len() as f32;
    xs.map(|x| f32::from(layer.pixel(x, y)[3]) / 255.0).sum::<f32>() / n
}

#[test]
fn fall_off_keeps_the_stroke_whole_for_about_360_stamps_then_fades_as_one_over_the_stamps() {
    let layer = painted(1.0);
    let rows: Vec<f32> = (0..ROWS).map(|r| row_cover(&layer, r)).collect();
    // the reference's scratch pad, read the same way (white over #1A1A1A, coverage = (v − 26) / 229)
    let measured = [1.0, 0.987, 0.837, 0.664, 0.537, 0.449, 0.383, 0.334, 0.296, 0.264, 0.241];
    println!("fall-off rows: ours {rows:.3?}, measured {measured:?}");
    for (r, (ours, theirs)) in rows.iter().zip(measured).enumerate() {
        assert!((ours - theirs).abs() < 0.015, "row {r}: {ours:.3} against {theirs}");
    }
    // late on, about one over the stamps: coverage × stamps at the rows' middles near 550
    for (r, cover) in rows.iter().enumerate().skip(4) {
        let stamps = (r as f32 * (ROW + DROP) + ROW / 2.0) / 5.0;
        let n_cov = cover * stamps;
        assert!((520.0..=580.0).contains(&n_cov), "row {r}: {n_cov}");
    }
    // whole until the line along the middle first drops under 250 of 255: the reference at 365
    // stamps (1827 px), never fading to nothing
    let first_dim = path().iter().position(|&(x, y)| layer.pixel(x as u32, y as u32)[3] < 250);
    let stamps = first_dim.map_or(f32::MAX, |d| d as f32 / 5.0);
    println!("first under 250 after {stamps} stamps (measured 365)");
    assert!((350.0..=380.0).contains(&stamps), "{stamps}");
    assert!(rows[ROWS - 1] > 0.2);
    // without a fall-off the whole zigzag is laid whole
    let plain = painted(0.0);
    assert!((0..ROWS).all(|r| row_cover(&plain, r) > 0.999));
}

/// The stamps of a stroke of `b` at `size` px along `points` (a pen sample a pixel, 2 ms apart),
/// going on with the load `left` (as the core passes the last stroke's); the stamps and the load
/// the stroke leaves.
fn stroke_along(b: &BrushSettings, size: f32, points: &[(f32, f32)], left: Option<f32>) -> (Vec<Dab>, f32) {
    let colours = Colours { primary: Rgba::WHITE, secondary: Rgba::BLACK };
    let mut s = StrokeBuilder::new(b, size, colours, 3).carrying(left);
    let mut dabs = Vec::new();
    for (i, &(x, y)) in points.iter().enumerate() {
        let mut smp = Sample::new(x, y, 1.0);
        smp.time = Some(i as f64 * 0.002);
        dabs.extend(s.add(smp));
    }
    dabs.extend(s.finish());
    (dabs, s.load())
}

/// Points a pixel apart through `corners`.
fn through(corners: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for w in corners.windows(2) {
        let (a, z) = (w[0], w[1]);
        let n = ((z.0 - a.0).abs() + (z.1 - a.1).abs()).round().max(1.0) as usize;
        out.extend((0..n).map(|i| {
            let k = i as f32 / n as f32;
            (a.0 + (z.0 - a.0) * k, a.1 + (z.1 - a.1) * k)
        }));
    }
    out.extend(corners.last().copied());
    out
}

#[test]
fn a_brush_that_doesnt_reload_goes_on_with_what_the_last_stroke_left() {
    // as on the iPad (2026-11-25): a round brush 16.5 px across as the capture shows it (its dot 16
    // screen pixels at 2.06 canvas pixels a point), spacing 10 %, Fall-Off 100 % and Load After
    // Stroke off; five rows 1813 px long, 51.5 apart, then a second stroke of 618 px under them.
    // The app's second stroke laid its first stamp whole (200, 55, 50: the colour itself) and went
    // on at the coverage the first one ended with (0.095 against 0.095)
    let mut b = BrushSettings::new_brush();
    b.fall_off = 1.0;
    b.spacing = 0.1;
    b.smoothing = 0.0;
    b.load_after_stroke = false;
    let (left, top, row, drop) = (40.0, 40.0, 1813.0, 51.5);
    let mut corners = vec![(left, top)];
    for r in 0..5 {
        let y = top + r as f32 * drop;
        let to = if r % 2 == 0 { left + row } else { left };
        corners.push((to, y));
        if r < 4 {
            corners.push((to, y + drop));
        }
    }
    let end = corners[corners.len() - 1];
    let size = 16.5;
    let (first, load) = stroke_along(&b, size, &through(&corners), None);
    let y2 = top + 5.0 * drop;
    let second_path = through(&[(left + 60.0, y2), (left + 678.0, y2)]);
    let (second, load2) = stroke_along(&b, size, &second_path, Some(load));
    let mut layer = Raster::new(1900, 360);
    for dabs in [&first, &second] {
        let mut stroke = StrokePaint::new(&layer, Rgba::WHITE, 1.0, &b, PaintMode::Paint);
        let r = stroke.add_dabs(dabs);
        stroke.apply(&mut layer, r);
    }
    let cover = |x: f32, y: f32| f32::from(layer.pixel(x as u32, y as u32)[3]) / 255.0;
    let end_cover = (0..40).map(|k| cover(end.0 - 60.0 - k as f32 * 5.0, end.1)).sum::<f32>() / 40.0;
    let after_dot = (0..40).map(|k| cover(left + 160.0 + k as f32 * 10.0, y2)).sum::<f32>() / 40.0;
    let dot = cover(left + 60.0, y2);
    println!("end of the first stroke {end_cover:.3}, second stroke {after_dot:.3}, its first stamp {dot:.3}");
    assert!((end_cover - 0.095).abs() < 0.03, "{end_cover}");
    assert!((after_dot - end_cover).abs() < 0.015, "{after_dot} against {end_cover}");
    assert!(dot > 0.98, "{dot}");
    assert!(second.first().is_some_and(|d| (d.flow - 1.0).abs() < 1e-4));
    assert!(load2 <= load);
    // a brush that reloads lays its second stroke whole again
    b.load_after_stroke = true;
    let (again, _) = stroke_along(&b, size, &second_path, Some(load));
    assert!(again.iter().take(150).all(|d| (d.flow - 1.0).abs() < 1e-4));
    // the first stroke of a brush that doesn't reload lays its first stamp whole (as every
    // stroke's, whatever its Load) and goes on full
    b.load_after_stroke = false;
    b.load = 0.1;
    let (fresh, _) = stroke_along(&b, size, &second_path, None);
    assert!((fresh[0].flow - 1.0).abs() < 1e-4, "{}", fresh[0].flow);
    assert!(fresh.iter().skip(1).take(100).all(|d| (d.flow - 1.0).abs() < 1e-4));
}

#[test]
fn every_strokes_first_stamp_is_laid_whole_whatever_the_load() {
    // as on the iPad (2026-11-25): round brushes spaced two sizes apart, no fall-off, reloading;
    // a stroke with Load 1 lays every stamp whole; with Load 0.1 its first stamp whole (1.0) and the
    // rest at half (0.50, down to 0.494 by the sixteenth); with Load 0.05 the first whole and the
    // rest at 0.157 (the canvas's stamps, black on white)
    let mut b = BrushSettings::new_brush();
    b.spacing = 2.0;
    b.smoothing = 0.0;
    let path = through(&[(40.0, 40.0), (1000.0, 40.0)]);
    let flows = |b: &BrushSettings| stroke_along(b, 30.0, &path, None).0.iter().map(|d| d.flow).collect::<Vec<_>>();
    let full = flows(&b);
    assert!(full.len() >= 16 && full.iter().all(|f| (f - 1.0).abs() < 1e-4), "{full:?}");
    b.load = 0.1;
    let tenth = flows(&b);
    assert!((tenth[0] - 1.0).abs() < 1e-4, "{tenth:?}");
    assert!((tenth[1] - 0.5).abs() < 0.003, "{tenth:?}");
    assert!((tenth[15] - 0.494).abs() < 0.003, "{tenth:?}");
    b.load = 0.05;
    let twentieth = flows(&b);
    assert!((twentieth[0] - 1.0).abs() < 1e-4, "{twentieth:?}");
    assert!(twentieth.iter().skip(1).take(14).all(|f| (f - 0.157).abs() < 0.003), "{twentieth:?}");
    // a brush that doesn't reload: its next stroke's first stamp whole too, then what was left
    b.load = 0.1;
    b.load_after_stroke = false;
    let (_, left) = stroke_along(&b, 30.0, &path, Some(0.1));
    let (next, _) = stroke_along(&b, 30.0, &path, Some(left));
    assert!((next[0].flow - 1.0).abs() < 1e-4 && (next[1].flow - 0.49).abs() < 0.01, "{:?}", &next[..3]);
}
