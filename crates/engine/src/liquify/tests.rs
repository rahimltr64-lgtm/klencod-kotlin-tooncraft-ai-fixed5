use super::*;

fn brush(mode: LiquifyMode, size: f32) -> LiquifyBrush {
    LiquifyBrush { mode, size, strength: 1.0 }
}

fn piece(a: (f32, f32), b: (f32, f32)) -> Piece {
    Piece { a: Vec2::new(a.0, a.1), b: Vec2::new(b.0, b.1), pressure_a: 1.0, pressure_b: 1.0 }
}

/// A picture `w` × `h` coloured by `f`.
fn picture(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Raster {
    let mut r = Raster::new(w, h);
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            px.extend_from_slice(&f(x, y));
        }
    }
    r.paste(0, 0, w, h, &px);
    r
}

fn near(a: f32, b: f32, within: f32) -> bool {
    (a - b).abs() <= within
}

#[test]
fn offsets_are_kept_to_a_ten_thousandth_of_a_pixel() {
    let mut m = OffsetMap::new(100, 70);
    assert!(m.is_identity());
    m.set(3, 4, Vec2::new(1.234_56, -7.5));
    assert_eq!(m.raw(3, 4), [12_345, -75_000]);
    assert_eq!(m.offset(3, 4), Vec2::new(1.2345, -7.5));
    assert!(!m.is_identity());
    // nothing off the map, and odd values kept harmless
    m.set(-1, 4, Vec2::new(9.0, 9.0));
    m.set(100, 4, Vec2::new(9.0, 9.0));
    assert_eq!(m.offset(-1, 4), Vec2::ZERO);
    m.set(5, 5, Vec2::new(f32::NAN, 1.0e12));
    assert_eq!(m.raw(5, 5), [0, i32::MAX]);
    // a copy shares the tiles until changed; clearing takes every offset back
    let copy = m.clone();
    m.clear();
    assert!(m.is_identity() && !copy.is_identity());
    assert_eq!(copy.offset(3, 4), Vec2::new(1.2345, -7.5));
}

#[test]
fn a_stretch_is_cut_into_pieces_a_third_of_the_brush_long() {
    assert_eq!(piece_count(0.0, 180.0), 1);
    assert_eq!(piece_count(100.0, 180.0), 1);
    assert_eq!(piece_count(130.0, 180.0), 2);
    // never more than ten
    assert_eq!(piece_count(1000.0, 30.0), 10);
    // a brush under 12 pixels cuts as one of 12
    assert_eq!(piece_count(20.0, 5.0), 5);
    let p = pieces(Vec2::new(0.0, 0.0), Vec2::new(130.0, 0.0), 0.2, 0.8, 180.0);
    assert_eq!(p.len(), 2);
    assert_eq!((p[0].a, p[0].b, p[1].b), (Vec2::ZERO, Vec2::new(65.0, 0.0), Vec2::new(130.0, 0.0)));
    // each keeps the stretch's pressures
    assert_eq!((p[1].pressure_a, p[1].pressure_b), (0.2, 0.8));
}

#[test]
fn the_last_mark_over_a_pixel_is_the_one_that_counts() {
    let p = piece((10.0, 10.0), (50.0, 10.0));
    let marks = Marks::of(&p, 20.0);
    // a mark every quarter pixel
    assert_eq!(marks.count, 160);
    // past the middle every mark to the end covers it
    assert_eq!(marks.last_over(Vec2::new(45.5, 10.5)), Some(160));
    // nearer the start the last one whose square reaches back to it: at 30.5
    assert_eq!(marks.last_over(Vec2::new(20.5, 10.5)), Some(82));
    assert_eq!(marks.centre(82), Vec2::new(30.5, 10.0));
    // above and beyond the squares, none
    assert_eq!(marks.last_over(Vec2::new(30.5, 25.5)), None);
    assert_eq!(marks.last_over(Vec2::new(0.2, 10.5)), None);
    // the piece's rect: the end squares with two pixels to spare, cut to the map
    let map = OffsetMap::new(300, 200);
    assert_eq!(map.piece_rect(&p, 20.0), IRect::new(0, 0, 62, 22));
}

#[test]
fn push_drags_the_picture_along_the_stroke() {
    let mut map = OffsetMap::new(300, 200);
    let changed = map.lay(&piece((60.0, 100.0), (140.0, 100.0)), &brush(LiquifyMode::Push, 180.0), None);
    assert_eq!(changed, IRect::new(0, 8, 232, 192));
    // under the middle of the stroke the last mark is at its end, 320 marks on: the pixel reads
    // from 0.8 × 80 × 0.9985^320 = 39.59 pixels back along the way
    let o = map.offset(100, 100);
    assert!(near(o.x, -39.585, 0.01) && near(o.y, 0.0, 1e-3), "{o:?}");
    // farther from the stroke, less
    let side = map.offset(100, 150);
    assert!(side.x > o.x && side.x < -10.0, "{side:?}");
    // and past the brush, nothing
    assert_eq!(map.offset(100, 195), Vec2::ZERO);
    // a bar at x 60..64 shows 40 pixels on
    let bar = picture(300, 200, |x, _| if (60..64).contains(&x) { [0, 0, 0, 255] } else { [0; 4] });
    let mut out = bar.clone();
    resample(&bar, &map, map.bounds(), 1.0, LiquifyFilter::Bilinear, None, &mut out);
    assert_eq!(bar.pixel(100, 100)[3], 0);
    assert!(out.pixel(100, 100)[3] > 200, "{:?}", out.pixel(100, 100));
    // a still pen pushes nothing
    let mut still = OffsetMap::new(300, 200);
    still.lay(&piece((100.0, 100.0), (100.0, 100.0)), &brush(LiquifyMode::Push, 180.0), None);
    assert!(still.is_identity());
}

#[test]
fn twirls_turn_the_picture_clockwise_and_back_on_the_screen() {
    // one mark at (100, 100), 100 across; the pixel 20.5 to its right is 0.41 of the way out,
    // where the fall-off is 0.6334: a turn of 0.0298 radians
    let mut right = OffsetMap::new(300, 200);
    right.lay(&piece((100.0, 100.0), (100.0, 100.0)), &brush(LiquifyMode::TwirlRight, 100.0), None);
    let o = right.offset(120, 100);
    // the pixel right of the middle reads from above it: the picture turns clockwise (y down)
    assert!(near(o.x, 0.0058, 0.001) && near(o.y, -0.6120, 0.001), "{o:?}");
    let mut left = OffsetMap::new(300, 200);
    left.lay(&piece((100.0, 100.0), (100.0, 100.0)), &brush(LiquifyMode::TwirlLeft, 100.0), None);
    let o = left.offset(120, 100);
    assert!(near(o.x, -0.0240, 0.001) && near(o.y, 0.6115, 0.001), "{o:?}");
    // laid again, the turn adds up
    left.lay(&piece((100.0, 100.0), (100.0, 100.0)), &brush(LiquifyMode::TwirlLeft, 100.0), None);
    assert!(near(left.offset(120, 100).y, 2.0 * 0.6115, 0.02), "{:?}", left.offset(120, 100));
    // half the strength or half the pressure, about half the turn
    let mut soft = OffsetMap::new(300, 200);
    let p = Piece { pressure_a: 0.5, pressure_b: 0.5, ..piece((100.0, 100.0), (100.0, 100.0)) };
    soft.lay(&p, &brush(LiquifyMode::TwirlRight, 100.0), None);
    assert!(near(soft.offset(120, 100).y, -0.3062, 0.002), "{:?}", soft.offset(120, 100));
    assert_eq!(LiquifyMode::TwirlRight.mirrored(), LiquifyMode::TwirlLeft);
    assert_eq!(LiquifyMode::Push.mirrored(), LiquifyMode::Push);
}

#[test]
fn pinch_draws_the_picture_in_and_expand_pushes_it_out() {
    // 0.008 × 0.6334 × 0.4101 × 100 = 0.2078 pixels, out from the middle for Pinch
    let mut pinch = OffsetMap::new(300, 200);
    pinch.lay(&piece((100.0, 100.0), (100.0, 100.0)), &brush(LiquifyMode::Pinch, 100.0), None);
    let o = pinch.offset(120, 100);
    assert!(near(o.x, 0.2077, 0.0005) && near(o.y, 0.0051, 0.0005), "{o:?}");
    let mut expand = OffsetMap::new(300, 200);
    expand.lay(&piece((100.0, 100.0), (100.0, 100.0)), &brush(LiquifyMode::Expand, 100.0), None);
    let o = expand.offset(120, 100);
    assert!(near(o.x, -0.2077, 0.0005), "{o:?}");
    // nothing at the very middle nor at the rim
    let mut middle = OffsetMap::new(300, 200);
    middle.lay(&piece((100.5, 100.5), (100.5, 100.5)), &brush(LiquifyMode::Pinch, 100.0), None);
    assert_eq!(middle.offset(100, 100), Vec2::ZERO);
    assert_eq!(middle.offset(150, 100), Vec2::ZERO);
    assert!(pinch.offset(100, 100).x.abs() < 0.01 && LiquifyMode::Pinch.repeats() && !LiquifyMode::Push.repeats());
}

#[test]
fn reconstruct_takes_the_offsets_back_by_the_brush() {
    let mut map = OffsetMap::new(300, 200);
    for y in 0..200 {
        for x in 0..300 {
            map.set(x, y, Vec2::new(5.0, -3.0));
        }
    }
    map.lay(&piece((100.0, 100.0), (100.0, 100.0)), &brush(LiquifyMode::Reconstruct, 100.0), None);
    // at the middle nearly all of it goes
    assert!(map.offset(100, 100).x.abs() < 0.005, "{:?}", map.offset(100, 100));
    // half way out, the fall-off 0.4849 of it
    let o = map.offset(125, 100);
    assert!(near(o.x, 2.5757, 0.001) && near(o.y, -1.5454, 0.001), "{o:?}");
    // past the brush, kept
    assert_eq!(map.offset(160, 100), Vec2::new(5.0, -3.0));
    assert_eq!(LiquifyMode::from_raw(5), LiquifyMode::Reconstruct);
    assert_eq!(LiquifyMode::from_raw(9), LiquifyMode::Push);
}

#[test]
fn a_selection_keeps_offsets_only_where_they_read_from_selected_pixels() {
    let left = picture(300, 200, |x, _| if x < 100 { [0, 0, 0, 255] } else { [0; 4] });
    let right = picture(300, 200, |x, _| if x >= 100 { [0, 0, 0, 255] } else { [0; 4] });
    let stroke = piece((60.0, 100.0), (140.0, 100.0));
    // the pixel at 100 reads from 60.9: selected on the left, so kept
    let mut kept = OffsetMap::new(300, 200);
    kept.lay(&stroke, &brush(LiquifyMode::Push, 180.0), Some(&left));
    assert!(near(kept.offset(100, 100).x, -39.585, 0.01));
    // with only the right selected, it would read from outside: no offset
    let mut held = OffsetMap::new(300, 200);
    held.lay(&stroke, &brush(LiquifyMode::Push, 180.0), Some(&right));
    assert_eq!(held.offset(100, 100), Vec2::ZERO);
    assert!(held.offset(180, 100).x < -10.0);
    // drawing through the map, an unselected pixel shows itself
    let bar = picture(300, 200, |x, _| if (60..64).contains(&x) { [0, 0, 0, 255] } else { [0; 4] });
    let mut out = bar.clone();
    resample(&bar, &kept, kept.bounds(), 1.0, LiquifyFilter::Nearest, Some(&right), &mut out);
    assert_eq!(out.pixel(99, 100), bar.pixel(99, 100));
}

#[test]
fn the_layer_is_drawn_through_the_map_by_the_filter_and_the_intensity() {
    let src = picture(64, 32, |x, y| [(x * 4) as u8, (y * 8) as u8, 9, 255]);
    // no offsets: the very same picture either way
    let map = OffsetMap::new(64, 32);
    for filter in LiquifyFilter::ALL {
        let mut out = Raster::new(64, 32);
        resample(&src, &map, map.bounds(), 1.0, filter, None, &mut out);
        assert_eq!(out, src);
    }
    // half a pixel back: between two pixels, or the nearer one
    let mut half = OffsetMap::new(64, 32);
    half.set(10, 5, Vec2::new(-0.5, 0.0));
    let mut out = Raster::new(64, 32);
    resample(&src, &half, half.bounds(), 1.0, LiquifyFilter::Bilinear, None, &mut out);
    assert_eq!(out.pixel(10, 5)[0], 38);
    resample(&src, &half, half.bounds(), 1.0, LiquifyFilter::Nearest, None, &mut out);
    assert_eq!(out.pixel(10, 5)[0], 40);
    // ten pixels back at half intensity reads five back
    let mut far = OffsetMap::new(64, 32);
    far.set(20, 5, Vec2::new(-10.0, 0.0));
    resample(&src, &far, far.bounds(), 0.5, LiquifyFilter::Bilinear, None, &mut out);
    assert_eq!(out.pixel(20, 5), src.pixel(15, 5));
    // reading past the edge takes the edge's pixel
    far.set(2, 5, Vec2::new(-10.0, 0.0));
    resample(&src, &far, far.bounds(), 1.0, LiquifyFilter::Nearest, None, &mut out);
    assert_eq!(out.pixel(2, 5), src.pixel(0, 5));
    assert_eq!(LiquifyFilter::from_raw(0), LiquifyFilter::Nearest);
    assert_eq!(LiquifyFilter::default(), LiquifyFilter::Bilinear);
}

#[test]
fn odd_brushes_and_pieces_do_nothing() {
    let mut map = OffsetMap::new(50, 50);
    assert!(map.lay(&piece((10.0, 10.0), (20.0, 10.0)), &brush(LiquifyMode::Push, 0.0), None).is_empty());
    assert!(map.lay(&piece((10.0, f32::NAN), (20.0, 10.0)), &brush(LiquifyMode::Push, 20.0), None).is_empty());
    assert!(map.lay(&piece((500.0, 500.0), (600.0, 500.0)), &brush(LiquifyMode::Push, 20.0), None).is_empty());
    assert!(map.is_identity());
}
