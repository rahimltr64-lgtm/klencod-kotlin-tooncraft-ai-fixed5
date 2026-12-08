//! The interface's own text in characters its font (Inter) lacks, such as names in other scripts:
//! drawn by the faces text layers fall back to (the platform's fallback families, the reader's
//! language first; see `tooncraft_core::interface_fallback`). Nothing is read at start: each face
//! is taken in once a frame has drawn a character it is wanted for, found and read off the
//! interface's thread (the character shows as a box until then), then laid in the fonts after
//! Inter in the fallback order.

use std::collections::HashSet;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use egui::epaint::{ClippedShape, Shape};
use tooncraft_core::{InterfaceFace, interface_fallback};

/// The weight (100 thin to 900 heavy) the interface's font family `family` draws: the plain text's
/// regular, then its medium, semibold and bold.
pub fn weight_of(family: &egui::FontFamily) -> u16 {
    match family {
        egui::FontFamily::Name(n) if &**n == "medium" => 500,
        egui::FontFamily::Name(n) if &**n == "semibold" => 600,
        egui::FontFamily::Name(n) if &**n == "bold" => 700,
        _ => 400,
    }
}

/// A face taken in: the weight it draws for, the face, and its file's bytes.
#[derive(Clone, Copy, Debug)]
pub struct Taken {
    pub weight: u16,
    pub face: InterfaceFace,
    pub bytes: &'static [u8],
}

/// What the finder sends back: a face found and read for a weight (its bytes none when its file
/// couldn't be read; how long finding and reading took), or that a batch of characters is done.
enum Found {
    Face(u16, InterfaceFace, Option<&'static [u8]>, Duration),
    Done,
}

/// The faces taken in and the characters being looked up.
pub struct FallbackFonts {
    /// The characters sent to be looked up, at each weight.
    seen: HashSet<(char, u16)>,
    taken: Vec<Taken>,
    /// Batches of characters being looked up.
    finding: usize,
    sent: Sender<Found>,
    found: Receiver<Found>,
    /// The time spent looking through frames, and the frames looked through (for the log).
    looked: Duration,
    frames: u64,
}

impl Default for FallbackFonts {
    fn default() -> FallbackFonts {
        let (sent, found) = channel();
        FallbackFonts {
            seen: HashSet::new(),
            taken: Vec::new(),
            finding: 0,
            sent,
            found,
            looked: Duration::ZERO,
            frames: 0,
        }
    }
}

/// Each piece of text in `shapes` that isn't plain ASCII, and the weight it is drawn at.
fn texts<'a>(shapes: impl Iterator<Item = &'a Shape>, out: &mut Vec<(&'a str, u16)>) {
    for shape in shapes {
        match shape {
            Shape::Vec(inner) => texts(inner.iter(), out),
            Shape::Text(t) => {
                let job = &t.galley.job;
                for section in &job.sections {
                    let range = section.byte_range.start.0..section.byte_range.end.0;
                    if let Some(text) = job.text.get(range).filter(|s| !s.is_ascii()) {
                        out.push((text, weight_of(&section.format.font_id.family)));
                    }
                }
            }
            _ => {}
        }
    }
}

/// Finds the faces characters `wanted` (each at its weight) fall back to and reads their files,
/// sending each face once a weight, then that the batch is done.
fn find(wanted: Vec<(char, u16)>, sent: &Sender<Found>) {
    let mut faces: Vec<(u16, InterfaceFace)> = Vec::new();
    let started = Instant::now();
    for (c, weight) in wanted {
        if let Some(face) = interface_fallback(c, weight)
            && !faces.contains(&(weight, face))
        {
            faces.push((weight, face));
            let bytes = face.bytes();
            let _ = sent.send(Found::Face(weight, face, bytes, started.elapsed()));
        }
    }
    let _ = sent.send(Found::Done);
}

impl FallbackFonts {
    /// Looks through the text a frame drew (`shapes`) for characters not looked up yet beside
    /// plain ASCII (which Inter has) and sends them to be looked up; whether it sent any.
    pub fn look(&mut self, shapes: &[ClippedShape]) -> bool {
        let started = Instant::now();
        let mut found = Vec::new();
        texts(shapes.iter().map(|c| &c.shape), &mut found);
        let mut wanted: Vec<(char, u16)> = Vec::new();
        for (text, weight) in found {
            wanted.extend(text.chars().filter(|c| !c.is_ascii()).map(|c| (c, weight)).filter(|k| self.seen.insert(*k)));
        }
        let sent = !wanted.is_empty();
        if sent {
            let to = self.sent.clone();
            let spawned = std::thread::Builder::new().name("fallback fonts".into()).spawn(move || find(wanted, &to));
            self.finding += usize::from(spawned.is_ok());
        }
        self.looked += started.elapsed();
        self.frames += 1;
        sent
    }

    /// Whether characters are being looked up (a frame soon takes their faces in).
    pub fn finding(&self) -> bool {
        self.finding > 0
    }

    /// Takes in what was found since: the interface's fonts set again with the faces new to it
    /// (they draw from the next frame). Whether it took any in.
    pub fn take_in(&mut self, ctx: &egui::Context) -> bool {
        let mut took = false;
        while let Ok(found) = self.found.try_recv() {
            took |= self.take(found);
        }
        if took {
            ctx.set_fonts(crate::ui::font_definitions(&self.taken));
        }
        took
    }

    /// Takes one thing found in; whether it was a face new to the fonts.
    fn take(&mut self, found: Found) -> bool {
        let (weight, face, bytes, after) = match found {
            Found::Done => {
                self.finding = self.finding.saturating_sub(1);
                return false;
            }
            Found::Face(weight, face, bytes, after) => (weight, face, bytes, after),
        };
        if self.taken.iter().any(|t| t.weight == weight && t.face == face) {
            return false;
        }
        let Some(bytes) = bytes else {
            log::warn!("the interface's fallback font {} couldn't be read", face.family());
            return false;
        };
        log::info!(
            "interface fallback font {} ({} KB) at weight {weight}: found and read in {after:?}; {:?} spent looking \
             through {} frames",
            face.family(),
            bytes.len() / 1024,
            self.looked,
            self.frames,
        );
        self.taken.push(Taken { weight, face, bytes });
        true
    }

    /// Waits up to `limit` for the characters being looked up, then takes their faces in.
    /// Whether it took any in.
    #[cfg(test)]
    fn settle(&mut self, ctx: &egui::Context, limit: Duration) -> bool {
        let started = Instant::now();
        let mut took = false;
        while self.finding > 0 {
            match self.found.recv_timeout(limit.saturating_sub(started.elapsed())) {
                Ok(found) => took |= self.take(found),
                Err(_) => break,
            }
        }
        if took {
            ctx.set_fonts(crate::ui::font_definitions(&self.taken));
        }
        took
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{FontId, Pos2, Rect, RichText, vec2};

    /// One pass of the interface drawing `lines`, each in the regular and the bold weight.
    fn pass(ctx: &egui::Context, lines: &[&str]) -> Vec<ClippedShape> {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            for line in lines {
                ui.label(*line);
                ui.label(RichText::new(*line).font(crate::ui::bold(14.0)));
            }
        });
        out.textures_delta.clear();
        out.shapes
    }

    #[test]
    fn characters_inter_lacks_take_in_the_faces_text_layers_fall_back_to() {
        // the machine's own fallback families (on one with none, nothing is taken in)
        tooncraft_core::Session::new().use_system_fonts();
        let ctx = egui::Context::default();
        crate::ui::install_fonts(&ctx);
        let text = "Café שלום Привет 日本語 한국어 ไทย";
        let mut fonts = FallbackFonts::default();
        // plain ASCII (and what Inter has) wants nothing
        assert!(!fonts.look(&pass(&ctx, &["Hello", "Layer 1"])));
        let wanted: Vec<char> = text.chars().filter(|c| interface_fallback(*c, 400).is_some()).collect();
        assert!(fonts.look(&pass(&ctx, &[text])));
        let regular = FontId::proportional(14.0);
        let had = |ctx: &egui::Context, font: &FontId| -> Vec<char> {
            ctx.fonts_mut(|f| wanted.iter().copied().filter(|c| f.has_glyph(font, *c)).collect())
        };
        assert!(had(&ctx, &regular).len() < wanted.len() || wanted.is_empty());
        let started = Instant::now();
        fonts.settle(&ctx, Duration::from_secs(30));
        let took = started.elapsed();
        let _ = pass(&ctx, &[text]);
        // every character a fallback face has now draws, at each weight; Inter's own (é, Cyrillic)
        // asked for nothing
        assert_eq!(had(&ctx, &regular), wanted);
        assert_eq!(had(&ctx, &crate::ui::bold(14.0)), wanted);
        assert!(!wanted.contains(&'é') && !wanted.contains(&'П'));
        let bytes: usize = fonts.taken.iter().map(|t| t.bytes.len()).sum();
        let families: Vec<String> = fonts.taken.iter().map(|t| format!("{} {}", t.face.family(), t.weight)).collect();
        println!("taken in {took:?}: {families:?}, {} KB", bytes / 1024);
        // looked at once: the same text again sends nothing
        assert!(!fonts.look(&pass(&ctx, &[text])));
    }

    #[test]
    fn looking_through_a_busy_frame_takes_little_time() {
        let ctx = egui::Context::default();
        crate::ui::install_fonts(&ctx);
        // 400 lines (800 labels), half of them in other scripts, all looked at already but the first
        let lines: Vec<String> = (0..400)
            .map(|i| if i % 2 == 0 { format!("Layer {i}") } else { format!("Ébauche {i} 草稿 שכבה") })
            .collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let shapes = pass(&ctx, &refs);
        let mut fonts = FallbackFonts::default();
        fonts.look(&shapes);
        let started = Instant::now();
        for _ in 0..20 {
            assert!(!fonts.look(&shapes));
        }
        let each = started.elapsed() / 20;
        let (spent, frames) = (fonts.looked, fonts.frames);
        assert_eq!(frames, 21);
        println!("a frame of 800 labels looked through in {each:?} ({spent:?} in all)");
        assert!(each < Duration::from_millis(5), "{each:?}");
    }
}
