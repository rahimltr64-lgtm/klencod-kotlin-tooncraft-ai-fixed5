//! The text tool in egui: the box over the text being edited (its frame, the width handles, the
//! blinking caret, the selection with its bars, the part an input method is composing) and the
//! edit menu pointing at the caret; the keyboard's typing, keys, input method and clipboard handed
//! to the core. What it shows and does is the core's.

use std::time::Duration;

use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use tooncraft_core::{GizmoPoint, Session, TextMenuItem, TextQuad, text_looks, text_menu_icon, text_menu_label};

use crate::icons;
use crate::ui::{Popover, UiState, c, theme};

/// A colour given as 0xAARRGGBB.
fn argb(v: u32) -> Color32 {
    Color32::from_rgba_unmultiplied((v >> 16) as u8, (v >> 8) as u8, v as u8, (v >> 24) as u8)
}

fn at(p: GizmoPoint) -> Pos2 {
    pos2(p.x, p.y)
}

fn quad(p: &egui::Painter, q: &TextQuad, colour: Color32) {
    p.add(Shape::convex_polygon(q.corners.iter().map(|c| at(*c)).collect(), colour, Stroke::NONE));
}

/// The box over the text being edited (`canvas`: the part of the screen the canvas shows in;
/// `can_paste`: the clipboard holds text): the composed part's and the selection's highlights,
/// the frame, the caret while it is on, the selection's bars with their knobs (the first's on its
/// top, the last's under its bottom), then the width handles. Asks for a frame when the caret
/// next blinks.
pub fn gizmo(ui: &Ui, session: &Session, canvas: Rect, can_paste: bool) {
    let Some(g) = session.text_gizmo(can_paste) else { return };
    let l = text_looks();
    let p = ui.painter().with_clip_rect(canvas);
    for q in &g.marked {
        quad(&p, q, argb(l.marked));
    }
    for q in &g.selection {
        quad(&p, q, argb(l.highlight));
    }
    let mut ring: Vec<Pos2> = g.frame.iter().map(|q| at(*q)).collect();
    if let Some(first) = ring.first().copied() {
        ring.push(first);
    }
    p.add(Shape::line(ring, Stroke::new(l.frame_width, argb(l.frame_colour))));
    if g.caret_on
        && let [top, bottom] = g.caret.as_slice()
    {
        p.line_segment([at(*top), at(*bottom)], Stroke::new(l.caret_width, argb(g.caret_colour)));
    }
    for (k, bar) in g.bars.chunks(2).enumerate() {
        if let [top, bottom] = bar {
            let (top, bottom) = (at(*top), at(*bottom));
            p.line_segment([top, bottom], Stroke::new(l.bar_width, argb(l.bar)));
            let along = (bottom - top).normalized();
            let knob = if k == 0 { top - along * l.knob_radius } else { bottom + along * l.knob_radius };
            p.circle_filled(knob, l.knob_radius, argb(l.bar));
        }
    }
    for h in &g.handles {
        crate::transform::handle(&p, at(*h));
    }
    if !g.caret.is_empty() {
        ui.ctx().request_repaint_after(Duration::from_secs_f32(g.caret_flip_in.max(0.01)));
    }
}

/// Hands the keyboard to the text being edited: typed text, the input method's composing and
/// committing, the keys that move the caret and delete, and Copy, Cut and Paste. Tells the input
/// method where the caret is. Nothing while no text is edited or an interface field has the
/// keyboard.
pub fn keyboard(ui: &mut Ui, session: &Session, state: &UiState, canvas: Rect) {
    if !session.text_editing() || ui.ctx().memory(|m| m.focused().is_some()) {
        return;
    }
    // sheets over the editor keep the keys
    if matches!(state.popover, Some(Popover::Settings | Popover::Library)) {
        return;
    }
    let events = ui.input(|i| i.events.clone());
    for event in events {
        match event {
            egui::Event::Text(t) => {
                session.text_insert(t);
            }
            egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                session.text_compose(text);
            }
            egui::Event::Ime(egui::ImeEvent::Commit(t)) => {
                if t.is_empty() {
                    session.text_compose(String::new());
                } else {
                    session.text_insert(t);
                }
            }
            egui::Event::Ime(egui::ImeEvent::DeleteSurrounding { before_chars, after_chars }) => {
                for _ in 0..before_chars {
                    session.text_delete(false);
                }
                for _ in 0..after_chars {
                    session.text_delete(true);
                }
            }
            egui::Event::Key { key, pressed: true, modifiers, .. } => {
                session.text_key(key.name().to_lowercase(), modifiers.command, modifiers.shift);
            }
            egui::Event::Copy => {
                if let Some(s) = session.text_selected() {
                    ui.ctx().copy_text(s);
                }
            }
            egui::Event::Cut => {
                if let Some(s) = session.text_menu_pick(TextMenuItem::Cut, None) {
                    ui.ctx().copy_text(s);
                }
            }
            egui::Event::Paste(s) => {
                session.text_insert(s);
            }
            _ => {}
        }
    }
    // the input method's window goes by the caret (or the selection's start)
    if let Some(g) = session.text_gizmo(false) {
        let mark = g.caret.first().or(g.bars.first()).map_or(canvas.center(), |q| at(*q));
        let bottom = g.caret.get(1).or(g.bars.get(1)).map_or(mark, |q| at(*q));
        let cursor = Rect::from_two_pos(mark, bottom).expand2(vec2(0.5, 0.0));
        ui.ctx().output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Normal,
                rect: canvas,
                cursor_rect: cursor,
                should_interrupt_composition: false,
            });
        });
    }
}

/// The edit menu while it is open, pointing down at the caret (or where the selection was
/// tapped): a row per item, its icon and label. A pick does it (Copy and Cut put the text on the
/// clipboard; Paste takes `clipboard`). Returns its card.
pub fn menu(ui: &mut Ui, session: &Session, clipboard: Option<&str>) -> Option<Rect> {
    let g = session.text_gizmo(clipboard.is_some())?;
    if g.menu.is_empty() {
        return None;
    }
    let l = text_looks();
    let size = vec2(l.menu_width, 16.0 + l.menu_row * g.menu.len() as f32);
    let mut picked = None;
    let card = crate::popovers::card_above(ui, "text menu", at(g.menu_at), size, |ui, r| {
        let p = ui.painter().clone();
        for (k, item) in g.menu.iter().enumerate() {
            let row =
                Rect::from_min_size(pos2(r.left(), r.top() + 8.0 + l.menu_row * k as f32), vec2(r.width(), l.menu_row));
            let colour = c(theme().menu_label);
            icons::draw_on(
                &p,
                Rect::from_center_size(pos2(row.left() + 22.0, row.center().y), vec2(30.0, 30.0)),
                text_menu_icon(*item),
                colour,
                c(theme().background3),
            );
            p.text(
                pos2(row.left() + 40.0, row.center().y),
                Align2::LEFT_CENTER,
                text_menu_label(*item),
                FontId::proportional(16.0),
                colour,
            );
            if ui.interact(row, ui.scope_id().with(("text menu", k)), Sense::click()).clicked() {
                picked = Some(*item);
            }
        }
    });
    if let Some(item) = picked {
        if let Some(s) = session.text_menu_pick(item, clipboard.map(str::to_owned)) {
            ui.ctx().copy_text(s);
        }
        return None;
    }
    Some(card)
}

#[cfg(test)]
mod tests {
    use tooncraft_core::{Phase, PointerEvent, PointerKind, Session, TextMenuItem, Tool};

    use crate::ui::UiState;

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    /// One interface frame with `events`, the keyboard handed to the text; what it put on the
    /// clipboard and whether it told the input method where the caret is.
    fn frame(ctx: &egui::Context, session: &Session, events: Vec<egui::Event>) -> (Vec<String>, bool) {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))),
            events,
            ..Default::default()
        };
        let canvas = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut out = ctx.run_ui(raw, |ui| super::keyboard(ui, session, &UiState::default(), canvas));
        out.textures_delta.clear();
        let copied = out
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        (copied, out.platform_output.ime.is_some())
    }

    /// Everything the text holds (selected, then the selection put back).
    fn text_of(session: &Session) -> String {
        session.text_menu_pick(TextMenuItem::SelectAll, None);
        let t = session.text_selected().unwrap_or_default();
        session.text_key("right".into(), false, false);
        t
    }

    #[test]
    fn the_keyboard_types_composes_moves_and_copies_into_the_text() {
        let session = Session::with_canvas(800, 600, 24);
        session.set_viewport(800.0, 600.0, 1.0, 0.0, 0.0, 0.0, 0.0);
        let ctx = egui::Context::default();
        // nothing edited: the events are left alone, the input method not asked for
        let (_, ime) = frame(&ctx, &session, vec![egui::Event::Text("x".into())]);
        assert!(!ime);
        session.tap_tool(Tool::Text);
        for phase in [Phase::Down, Phase::Up] {
            session.pointer(PointerEvent {
                id: 1,
                phase,
                kind: PointerKind::Mouse,
                x: 200.0,
                y: 200.0,
                pressure: 1.0,
                radius: 0.0,
                tilt: 0.0,
                orientation: 0.0,
                time: 0.0,
            });
        }
        assert!(session.text_editing());
        let none = egui::Modifiers::NONE;
        let (_, ime) = frame(
            &ctx,
            &session,
            vec![
                egui::Event::Text("Sunny".into()),
                key(egui::Key::Enter, none),
                egui::Event::Text("sidd".into()),
                key(egui::Key::Backspace, none),
                egui::Event::Ime(egui::ImeEvent::Preedit { text: "e u".into(), active_range_chars: None }),
                egui::Event::Ime(egui::ImeEvent::Commit("e up".into())),
            ],
        );
        assert!(ime, "the input method goes by the caret");
        assert_eq!(text_of(&session), "Sunny\nside up");
        // ⇧← twice selects "up"; Copy puts it on the clipboard, Cut takes it away
        let shift = egui::Modifiers::SHIFT;
        let (copied, _) = frame(
            &ctx,
            &session,
            vec![key(egui::Key::ArrowLeft, shift), key(egui::Key::ArrowLeft, shift), egui::Event::Copy],
        );
        assert_eq!(copied, ["up"]);
        let (copied, _) = frame(&ctx, &session, vec![egui::Event::Cut]);
        assert_eq!(copied, ["up"]);
        assert_eq!(text_of(&session), "Sunny\nside ");
        // Paste types the clipboard's text; ⌘Home goes to the start
        frame(&ctx, &session, vec![egui::Event::Paste("down".into()), key(egui::Key::Home, egui::Modifiers::COMMAND)]);
        frame(&ctx, &session, vec![egui::Event::Text("A ".into())]);
        assert_eq!(text_of(&session), "A Sunny\nside down");
        // an empty commit takes away what was being composed
        frame(
            &ctx,
            &session,
            vec![egui::Event::Ime(egui::ImeEvent::Preedit { text: "zz".into(), active_range_chars: None })],
        );
        frame(&ctx, &session, vec![egui::Event::Ime(egui::ImeEvent::Commit(String::new()))]);
        assert_eq!(text_of(&session), "A Sunny\nside down");
    }
}
