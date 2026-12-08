use tooncraft_engine::effects;

use super::*;
use crate::Tool;
use crate::brush_editor::{Control, choices};
use crate::editor::EffectControl as C;
use crate::editor::ShapePreset;
use crate::editor::liquify::LIQUIFY_CARD;

/// The one group of a list's page, its heading, items and pictures.
fn only(p: &BlendPicker) -> &ChoiceGroup {
    assert_eq!(p.groups.len(), 1);
    &p.groups[0]
}

#[test]
fn an_effects_list_rows_push_a_page_with_the_reference_heading_order_and_current_item() {
    let s = Session::with_canvas(200, 100, 12);
    assert!(s.add_effect(false, effects::STROKE));
    let id = s.effect_card(false).unwrap().id;
    // the stroke's alignments: headed, outside first (no pictures), the default lit
    let p = s.choice_picker(false, id, C::Alignment).unwrap();
    let g = only(&p);
    assert_eq!(g.title.as_deref(), Some("STROKE ALIGNMENTS"));
    assert_eq!(g.items, ["Outside", "Center", "Inside"]);
    assert!(g.icons.is_empty());
    assert_eq!((p.label.as_str(), p.chosen), ("Outside", Some(0)));
    // a pick takes at once; the page (which stays) and the card's row show it; one undo step
    assert!(s.choose_effect_option(false, id, C::Alignment, 2));
    let p = s.choice_picker(false, id, C::Alignment).unwrap();
    assert_eq!((p.label.as_str(), p.chosen), ("Inside", Some(2)));
    let row = s.effect_card(false).unwrap().rows.into_iter().find(|r| r.control == C::Alignment).unwrap();
    assert_eq!(row.kind, EffectRowKind::Choice { options: g.items.clone(), chosen: 2 });
    assert!(s.undo());
    assert_eq!(s.choice_picker(false, id, C::Alignment).unwrap().label, "Outside");
    assert!(s.redo());
    assert_eq!(s.choice_picker(false, id, C::Alignment).unwrap().label, "Inside");
    // two picks in a row: two undo steps
    assert!(s.choose_effect_option(false, id, C::Alignment, 1));
    assert_eq!(s.choice_picker(false, id, C::Alignment).unwrap().label, "Center");
    assert!(s.undo());
    assert_eq!(s.choice_picker(false, id, C::Alignment).unwrap().label, "Inside");
    assert!(!s.choose_effect_option(false, id, C::Alignment, 3));
    // no page for a row that isn't a list, another card or the row's cards (the page goes back)
    assert!(s.choice_picker(false, id, C::Width).is_none());
    assert!(s.choice_picker(false, id + 1, C::Alignment).is_none());
    assert!(s.choice_picker(true, id, C::Alignment).is_none());
    // the noise's Target and Operation: their items alone, under no heading
    assert!(s.add_effect(false, effects::NOISE));
    let id = s.effect_card(false).unwrap().id;
    let target = s.choice_picker(false, id, C::Target).unwrap();
    assert_eq!(only(&target).title, None);
    assert_eq!(only(&target).items, ["Position", "Position X", "Position Y", "Rotation", "Scale X", "Scale Y"]);
    assert_eq!((target.label.as_str(), target.chosen), ("Position Y", Some(2)));
    let op = s.choice_picker(false, id, C::Operation).unwrap();
    assert_eq!((only(&op).title.clone(), only(&op).items.clone()), (None, vec!["Add".to_owned(), "Multiply".into()]));
    assert!(s.choose_effect_option(false, id, C::Operation, 1));
    assert_eq!(s.choice_picker(false, id, C::Operation).unwrap().chosen, Some(1));
}

#[test]
fn a_path_layers_stroke_lists_show_a_picture_beside_each_style() {
    let s = Session::new();
    s.set_viewport(1000.0, 800.0, 1.0, 50.0, 50.0, 50.0, 200.0);
    assert!(s.add_shape(ShapePreset::Hexagon));
    let card = s.path_cards().into_iter().find(|c| c.rows.iter().any(|r| r.control == C::PathCap)).unwrap();
    let id = card.id;
    let cases = [
        (C::PathAlignment, "STROKE ALIGNMENTS", ["Inside", "Center", "Outside"], ALIGN_ICONS),
        (C::PathCap, "CAP STYLES", ["Butt", "Round", "Square"], CAP_ICONS),
        (C::PathJoin, "JOIN STYLES", ["Miter", "Round", "Bevel"], JOIN_ICONS),
    ];
    for (control, title, items, icons) in cases {
        let p = s.choice_picker(false, id, control).unwrap();
        let g = only(&p);
        assert_eq!(g.title.as_deref(), Some(title), "{control:?}");
        assert_eq!(g.items, items, "{control:?}");
        assert_eq!(g.icons, icons, "{control:?}");
        // the picture under each name differs from the others
        assert!(
            icons.iter().all(|i| icons
                .iter()
                .filter(|j| crate::icons::icon_shapes(**j) == crate::icons::icon_shapes(*i))
                .count()
                == 1)
        );
    }
    // a pick from a page: the cap goes round, the page and the card show it
    assert!(s.choose_effect_option(false, id, C::PathCap, 1));
    assert_eq!(s.choice_picker(false, id, C::PathCap).unwrap().label, "Round");
    assert_eq!(s.choice_picker(false, id, C::PathCap).unwrap().chosen, Some(1));
}

#[test]
fn the_guides_and_liquify_lists_and_the_brush_editors_line_lists_carry_their_headings() {
    let s = Session::with_canvas(200, 100, 12);
    // the Edit Guides page with the guides on
    s.edit_guides();
    if !s.guide_cards().iter().any(|card| card.rows.iter().any(|r| r.control == C::GuideType)) {
        s.toggle_guides();
    }
    let guides = s.guide_cards();
    let find = |c: C| guides.iter().find(|card| card.rows.iter().any(|r| r.control == c)).map(|card| card.id);
    let id = find(C::GuideType).unwrap();
    let p = s.choice_picker(true, id, C::GuideType).unwrap();
    assert_eq!(only(&p).title.as_deref(), Some("TYPE"));
    assert!(only(&p).icons.is_empty());
    if let Some(ruler) = find(C::RulerType) {
        assert_eq!(only(&s.choice_picker(true, ruler, C::RulerType).unwrap()).title.as_deref(), Some("TYPE"));
    }
    // the Liquify popover's Filter: its two filters' pictures, no heading (shown with the smudge on
    // a pixel layer)
    s.tap_tool(Tool::Smudge);
    if s.edit(|e| e.liquify_shown()) {
        let p = s.choice_picker(false, LIQUIFY_CARD, C::LiquifyFilter).unwrap();
        assert_eq!(only(&p).title, None);
        assert_eq!(only(&p).icons, [Icon::FilterNearest, Icon::FilterBilinear]);
        assert_eq!((p.label.as_str(), p.chosen), ("Bilinear", Some(1)));
    }
    // the brush editor's Line Cap and Line Join lists: the same headings and pictures as a path's
    let b = tooncraft_engine::brush::BrushSettings::default();
    let (cap, chosen) = choices(&b, &b, Control::LineCap);
    assert_eq!((cap.len(), chosen), (1, Some(b.line_cap as u32)));
    assert_eq!((cap[0].title.as_deref(), cap[0].icons.as_slice()), (Some("CAP STYLES"), CAP_ICONS.as_slice()));
    let (join, _) = choices(&b, &b, Control::LineJoin);
    assert_eq!((join[0].title.as_deref(), join[0].icons.as_slice()), (Some("JOIN STYLES"), JOIN_ICONS.as_slice()));
    // the brush mode list has neither
    let (mode, _) = choices(&b, &b, Control::BrushMode);
    assert_eq!((mode[0].title.clone(), mode[0].icons.len()), (None, 0));
}

#[test]
fn a_list_whose_pictures_dont_match_its_items_shows_names_alone() {
    let p = page(C::PathCap, vec!["Butt".into(), "Round".into()], 5);
    assert!(only(&p).icons.is_empty());
    assert_eq!((p.label.as_str(), p.chosen), ("", None));
    let p = page(C::PathCap, vec!["Butt".into(), "Round".into(), "Square".into()], 2);
    assert_eq!(only(&p).icons, CAP_ICONS);
    assert_eq!((p.label.as_str(), p.chosen), ("Square", Some(2)));
}

#[test]
fn an_items_picture_sits_in_a_row_tall_square_before_its_name() {
    let s = crate::brush_sizes();
    // the square as tall as a row's pitch, the name 6 after it: 66 in (16 without a picture)
    assert_eq!(s.picker_icon_box, s.picker_row + 1.0);
    assert_eq!(s.picker_inset + s.picker_icon_box + s.picker_icon_gap, 66.0);
    // our pictures' glyphs keep to the box's middle 30 units: about the reference's 30-point picture
    let glyph = s.picker_icon * 30.0 / 50.0;
    assert!((24.0..=30.0).contains(&glyph), "{glyph}");
    assert!(s.picker_icon <= s.picker_icon_box);
}
