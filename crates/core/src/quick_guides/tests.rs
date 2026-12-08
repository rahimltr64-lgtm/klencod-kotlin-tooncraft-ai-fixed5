use super::*;
use crate::{SettingsButton, SettingsControl, SettingsOutcome};

#[test]
fn each_guide_shows_once_and_a_second_due_meanwhile_comes_on_top() {
    let mut g = Guides::default();
    assert!(g.offer(QuickGuide::Editor, 1.0));
    assert_eq!(g.shown, 1);
    // its bit is kept even while it shows: it won't come again
    g.dismiss();
    assert!(!g.offer(QuickGuide::Editor, 2.0));
    // the first effect a Parallax: its card, then the effects' over it, the Parallax waiting under
    assert!(g.offer(QuickGuide::Parallax, 3.0));
    assert!(g.offer(QuickGuide::Effects, 3.0));
    assert_eq!((g.shown, g.showing.map(|s| s.guide)), (1 | 8 | 2, Some(QuickGuide::Effects)));
    assert_eq!(g.under.map(|s| s.guide), Some(QuickGuide::Parallax));
    // a third meanwhile is lost, its bit set all the same
    assert!(!g.offer(QuickGuide::PixelLayer, 3.5) && g.shown & 4 == 4);
    // the effects' card goes: the Parallax comes forward, alone
    g.dismiss();
    assert_eq!((g.showing.map(|s| s.guide), g.under), (Some(QuickGuide::Parallax), None));
    // the IK loop's has no bit: it shows whenever asked
    g.dismiss();
    assert!(g.offer(QuickGuide::IkLoop, 4.0));
    assert!(g.showing.is_some_and(|s| s.guide == QuickGuide::IkLoop));
}

#[test]
fn a_card_over_another_is_shorter_with_the_one_under_peeking_out_above() {
    let effects = Showing { guide: QuickGuide::Effects, page: 0, since: 0.0 };
    // portrait 744 × 1133, over the Parallax card: the front x 63–681, y 319.5–813.5; the one under
    // 583 wide (x 80.5), its top at 301.5, #131313
    let v = guide_view(effects, 744.0, 1133.0, 0.0, false, true);
    assert_eq!(v.card, Bounds { x: 63.0, y: 319.5, width: 618.0, height: 494.0 });
    let b = v.behind.unwrap();
    assert!((b.x - 80.5).abs() < 1e-3 && (b.width - 583.0).abs() < 1e-3 && (b.y - 301.5).abs() < 1e-3, "{b:?}");
    assert!(b.y + b.height < v.card.y + v.card.height);
    assert_eq!(v.behind_fill, 0x131313);
    // the words from the top, the buttons from the bottom, the picture on the middle, as alone
    assert_eq!(v.caption_box.y - v.card.y, CAPTION_TOP);
    assert_eq!(v.card.y + v.card.height - (v.next.y + v.next.height), BUTTON_BOTTOM);
    assert_eq!(v.picture.y + v.picture.height / 2.0, v.card.y + v.card.height / 2.0);
    // alone: 514 tall, nothing under
    let alone = guide_view(effects, 744.0, 1133.0, 0.0, false, false);
    assert_eq!((alone.card.height, alone.behind), (514.0, None));
}

#[test]
fn a_tap_beside_the_card_closes_it_only_on_its_last_page() {
    let s = Session::with_canvas(64, 64, 24);
    s.show_quick_guide(QuickGuide::Effects);
    s.quick_guide_outside();
    assert!(s.quick_guide(744.0, 1133.0).is_some_and(|v| v.page == 0));
    s.quick_guide_next();
    s.quick_guide_outside();
    assert!(s.quick_guide(744.0, 1133.0).is_none());
}

#[test]
fn the_card_is_laid_out_as_measured() {
    let s = Showing { guide: QuickGuide::Effects, page: 1, since: 0.0 };
    // portrait 744 × 1133, alone over the editor: the card x 63–681, y 309.5–823.5 (either way
    // round the iPad measures it 514 tall)
    let v = guide_view(s, 744.0, 1133.0, 0.0, false, false);
    assert_eq!(v.card, Bounds { x: 63.0, y: 309.5, width: 618.0, height: 514.0 });
    assert_eq!((v.radius, v.fill, v.dim), (10.0, 0x191919, 0.48));
    assert_eq!(v.caption_box, Bounds { x: 92.0, y: 331.5, width: 500.0, height: 18.0 });
    assert_eq!(v.title_box, Bounds { x: 92.0, y: 349.5, width: 500.0, height: 48.0 });
    assert_eq!(v.text_box, Bounds { x: 92.0, y: 409.5, width: 560.0, height: 75.0 });
    // the buttons 100 × 30, 29 in and 17 up; the dots 11 across, 18 apart, on the buttons' middle
    // (measured y 786–797)
    assert_eq!(v.skip, Some(Bounds { x: 92.0, y: 776.5, width: 100.0, height: 30.0 }));
    assert_eq!(v.next, Bounds { x: 552.0, y: 776.5, width: 100.0, height: 30.0 });
    assert_eq!((v.next_label.as_str(), v.page), ("Done", 1));
    assert_eq!(v.dots.len(), 2);
    assert_eq!(v.dots[0], Bounds { x: 357.5, y: 786.0, width: 11.0, height: 11.0 });
    assert_eq!(v.dots[1].x - v.dots[0].x, 18.0);
    // the picture 400 × 300 on the card's middle
    assert_eq!(v.picture, Bounds { x: 172.0, y: 416.5, width: 400.0, height: 300.0 });
    // the body and buttons: the foreground at 70 % and 90 % over the card (#AFAFAF, #D9D9D9 measured)
    assert_eq!((v.text_colour, v.button_colour), (0xAEAEAE, 0xD9D9D9), "measured #AFAFAF and #D9D9D9");
    // a wide picture is shrunk to 0.9 of the card; a one-page guide has no Skip and no dots
    let p = guide_view(Showing { guide: QuickGuide::Parallax, page: 0, since: 0.0 }, 1133.0, 744.0, 0.0, false, false);
    assert!((p.picture_scale - 556.2 / 560.0).abs() < 1e-5);
    assert_eq!((p.skip, p.dots.len(), p.next_label.as_str()), (None, 0, "Done"));
    let first =
        guide_view(Showing { guide: QuickGuide::Editor, page: 0, since: 0.0 }, 744.0, 1133.0, 0.0, false, false);
    assert_eq!(
        (first.caption.as_str(), first.title.as_str(), first.next_label.as_str()),
        ("Overview", "Tools", "Next")
    );
    // the light theme's card
    assert_eq!(guide_view(s, 744.0, 1133.0, 0.0, true, false).fill, 0xBEBEBE);
}

/// Whether `inner` lies within `outer` (to a hundredth).
fn inside(inner: &Bounds, outer: &Bounds) -> bool {
    let e = 0.01;
    inner.x >= outer.x - e
        && inner.y >= outer.y - e
        && inner.x + inner.width <= outer.x + outer.width + e
        && inner.y + inner.height <= outer.y + outer.height + e
}

#[test]
fn on_a_short_or_narrow_screen_the_whole_card_is_scaled_down_to_stay_on_it() {
    let s = Showing { guide: QuickGuide::Editor, page: 0, since: 0.0 };
    // the iPad either way round, and a tablet in landscape: the measured card, in the middle
    for (w, h) in [(744.0, 1133.0), (1133.0, 744.0), (1280.0, 800.0)] {
        let v = guide_view(s, w, h, 0.0, false, false);
        assert_eq!(card_scale(w, h), 1.0, "{w} × {h}");
        assert_eq!(v.card, Bounds { x: (w - 618.0) / 2.0, y: (h - 514.0) / 2.0, width: 618.0, height: 514.0 });
        assert_eq!((v.next.width, v.next.height, v.title_size, v.radius), (100.0, 30.0, TITLE_SIZE, 10.0));
        assert_eq!((v.picture.width, v.picture_scale), (400.0, 1.0));
    }
    // phones and small windows in landscape (and a phone upright): every part on the screen, 20 off
    // its edges, the card scaled whole by what the shorter (or narrower) side leaves
    for (w, h, k) in [
        (915.0, 412.0, 372.0 / 514.0),
        (800.0, 360.0, 320.0 / 514.0),
        (640.0, 480.0, 440.0 / 514.0),
        (412.0, 915.0, 372.0 / 618.0),
    ] {
        let v = guide_view(s, w, h, 0.0, false, false);
        assert!((card_scale(w, h) - k).abs() < 1e-6, "{w} × {h}");
        let room =
            Bounds { x: CARD_MARGIN, y: CARD_MARGIN, width: w - 2.0 * CARD_MARGIN, height: h - 2.0 * CARD_MARGIN };
        assert!(inside(&v.card, &room), "{w} × {h}: {:?}", v.card);
        // as tall as the room (or as wide), in the middle
        let fits = (v.card.height - room.height).abs() < 0.01 || (v.card.width - room.width).abs() < 0.01;
        assert!(fits && ((v.card.x + v.card.width / 2.0) - w / 2.0).abs() < 0.01);
        // Skip, Next and the dots on the card, scaled, apart from each other; the buttons kept 30 tall
        // to tap
        let skip = v.skip.unwrap();
        for b in [&skip, &v.next].into_iter().chain(&v.dots) {
            assert!(inside(b, &v.card), "{w} × {h}: {b:?}");
        }
        assert!((v.next.width - 100.0 * k).abs() < 1e-3 && v.next.height == 30.0 && skip.height == 30.0);
        assert!((v.dots[0].width - 11.0 * k).abs() < 1e-3 && (v.dots[1].x - v.dots[0].x - 18.0 * k).abs() < 1e-3);
        let dots_end = v.dots.last().map_or(0.0, |d| d.x + d.width);
        assert!(skip.x + skip.width < v.dots[0].x && dots_end < v.next.x);
        // the bottom row's middle 32 (scaled) up from the card's bottom, the words and picture with it
        assert!((v.card.y + v.card.height - (v.next.y + v.next.height / 2.0) - 32.0 * k).abs() < 1e-3);
        assert!((v.title_size - TITLE_SIZE * k).abs() < 1e-4 && (v.button_size - BUTTON_SIZE * k).abs() < 1e-4);
        assert!((v.text_box.width - 560.0 * k).abs() < 1e-3 && (v.radius - 10.0 * k).abs() < 1e-4);
        assert!((v.picture_scale - k).abs() < 1e-6 && inside(&v.picture, &v.card));
        // the title's box over the text's, the picture under them, the buttons under the picture
        assert!(v.title_box.y + v.title_box.height <= v.text_box.y + 0.01);
        assert!(v.picture.y + v.picture.height <= v.next.y + 0.01);
    }
    // a wide picture is shrunk to 0.9 of the card, and then with it
    let p = guide_view(Showing { guide: QuickGuide::Parallax, page: 0, since: 0.0 }, 800.0, 360.0, 0.0, false, false);
    let k = 320.0 / 514.0;
    assert!((p.picture_scale - 556.2 / 560.0 * k).abs() < 1e-5 && inside(&p.picture, &p.card));
    // a screen with no room at all still gives a card (scaled to the least), never a bad number
    let tiny = guide_view(s, 10.0, 10.0, 0.0, false, false);
    assert!(tiny.card.width > 0.0 && tiny.card.width.is_finite() && tiny.next.height > 0.0);
    assert!(guide_view(s, f32::NAN, 600.0, 0.0, false, false).card.height.is_finite());
}

#[test]
fn the_pictures_move_with_their_clocks() {
    let th = chrome::theme_of(false);
    // the effects' picture: the FX highlight on for the first half of its 4 s, off for the second
    let lit = |t: f32| {
        picture(QuickGuide::Effects, 0, t, th)
            .iter()
            .any(|s| matches!(s, GuideShape::Rect { x, alpha, .. } if *x == 120.0 && *alpha == 1.0))
    };
    assert!(lit(0.5) && !lit(2.5) && lit(4.5));
    // the pixel layer's scribble slides by (−80, −30) between 0.5 and 1.5 s
    let first_x = |t: f32| {
        picture(QuickGuide::PixelLayer, 0, t, th)
            .iter()
            .find_map(|s| match s {
                GuideShape::Line { points, width, .. } if *width == 7.0 => points.first().copied(),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(first_x(0.2), 130.0);
    assert!((first_x(2.0) - 50.0).abs() < 1e-4);
    // the parallax rows come one by one in its first 5 s, then the camera pans
    let rows = |t: f32| {
        picture(QuickGuide::Parallax, 0, t, th).iter().filter(|s| matches!(s, GuideShape::Skyline { .. })).count()
    };
    assert_eq!((rows(0.1), rows(2.6), rows(4.9), rows(7.0)), (1, 5, 8, 8));
    let label = |t: f32| {
        picture(QuickGuide::Parallax, 0, t, th).iter().find_map(|s| match s {
            GuideShape::Label { text, .. } => Some(text.clone()),
            _ => None,
        })
    };
    assert_eq!(label(0.1).as_deref(), Some("Depth: 88%"));
    assert_eq!(label(4.9).as_deref(), Some("Depth: 0%"));
    assert_eq!(label(7.0), None);
}

#[test]
fn the_session_shows_them_once_kept_with_the_settings_until_reset() {
    let dir = std::env::temp_dir().join(format!("tooncraft-guides-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let s = Session::with_canvas(64, 64, 24);
    s.set_settings_folder(dir.to_string_lossy().into_owned());
    s.editor_shown();
    let v = s.quick_guide(744.0, 1133.0).expect("the editor's guide");
    assert_eq!((v.guide, v.page), (QuickGuide::Editor, 0));
    s.quick_guide_next();
    assert_eq!(s.quick_guide(744.0, 1133.0).unwrap().page, 1);
    s.quick_guide_page(2);
    assert_eq!(s.quick_guide(744.0, 1133.0).unwrap().next_label, "Done");
    s.quick_guide_next();
    assert!(s.quick_guide(744.0, 1133.0).is_none());
    // the next run doesn't show it again
    let again = Session::with_canvas(64, 64, 24);
    again.set_settings_folder(dir.to_string_lossy().into_owned());
    again.editor_shown();
    assert!(again.quick_guide(744.0, 1133.0).is_none());
    // the first effect: the effects' guide; Skip closes it
    assert!(again.add_effect(false, tooncraft_engine::effects::GAUSSIAN_BLUR));
    assert_eq!(again.quick_guide(744.0, 1133.0).map(|v| v.guide), Some(QuickGuide::Effects));
    again.quick_guide_skip();
    assert!(again.add_effect(false, tooncraft_engine::effects::GAUSSIAN_BLUR));
    assert!(again.quick_guide(744.0, 1133.0).is_none());
    // the first Parallax still has its own
    assert!(again.add_effect(false, tooncraft_engine::effects::PARALLAX));
    assert_eq!(again.quick_guide(744.0, 1133.0).map(|v| v.guide), Some(QuickGuide::Parallax));
    again.quick_guide_skip();
    // Reset All Quick Guides: a title alone for a second, and they come back
    let reset = again.settings_button(SettingsControl::Button { button: SettingsButton::ResetQuickGuides });
    assert_eq!(
        reset,
        SettingsOutcome::Notice { title: "Reset All Quick Guides".into(), message: String::new(), seconds: 1.0 }
    );
    again.editor_shown();
    assert_eq!(again.quick_guide(744.0, 1133.0).map(|v| v.guide), Some(QuickGuide::Editor));
    // the IK loop's shows when asked, again and again
    again.quick_guide_skip();
    again.show_quick_guide(QuickGuide::IkLoop);
    assert_eq!(again.quick_guide(744.0, 1133.0).map(|v| v.guide), Some(QuickGuide::IkLoop));
    let _ = std::fs::remove_dir_all(&dir);
}
