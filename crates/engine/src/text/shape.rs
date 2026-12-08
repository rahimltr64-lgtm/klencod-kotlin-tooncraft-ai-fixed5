//! Shaping: the glyphs one face draws a run of characters with (in one direction and one script),
//! with their advances and offsets: ligatures, the joining forms of connected scripts, marks placed
//! on their letters, mirrored brackets in right-to-left runs, kerning. Done by harfrust, the
//! HarfBuzz shaping algorithm in Rust, with the font's default features (as the system's text engine
//! shapes); the optional ligatures are turned off while letters are spaced out.
//!
//! Also the parts of the Unicode text algorithms the layout needs: each character's script (for
//! splitting runs), and which characters ask to be drawn as emoji.

use std::ops::Range;

use harfrust::{BufferFlags, Direction, Feature, ShapeOptions, Tag, UnicodeBuffer};
use unicode_script::{Script, UnicodeScript};

use super::fonts::FaceEntry;

/// One glyph as shaped, in the order glyphs are drawn left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shaped {
    pub id: u16,
    /// Where its characters start in the text, in bytes (glyphs of one cluster share it).
    pub cluster: usize,
    /// How far on the next glyph starts, and where it is drawn from its place, in font units (y up).
    pub advance: i32,
    pub dx: i32,
    pub dy: i32,
}

/// The script a run of characters is shaped as.
pub type RunScript = Script;

/// The script of character `c` (Common for digits, punctuation and symbols, Inherited for marks).
pub fn script_of(c: char) -> Script {
    c.script()
}

/// Whether script `s` is a real one (not Common, Inherited or Unknown): the characters of other
/// scripts take the script of the run they are in.
pub fn is_real(s: Script) -> bool {
    !matches!(s, Script::Common | Script::Inherited | Script::Unknown)
}

/// How the shaper names script `s`.
fn shaper_script(s: Script) -> Option<harfrust::Script> {
    let name: [u8; 4] = s.short_name().as_bytes().try_into().ok()?;
    harfrust::Script::from_iso15924_tag(Tag::new(&name))
}

/// What a character is given to the shaper as: a tab as a space (it takes a space's room), any
/// other control as a zero-width space (it takes none).
fn as_shaped(c: char) -> char {
    match c {
        '\t' => ' ',
        c if c.is_control() => '\u{200B}',
        c => c,
    }
}

/// Up to this many bytes of the text either side of a run are given as its context (the shaper
/// looks at a few characters, for the joining of connected scripts).
const CONTEXT: usize = 32;

/// The part of `text` within `para` up to [`CONTEXT`] bytes before `at` (`before`) or after it.
fn context<'t>(text: &'t str, para: &Range<usize>, at: usize, before: bool) -> &'t str {
    let (mut a, mut b) = if before {
        (at.saturating_sub(CONTEXT).max(para.start), at)
    } else {
        (at, at.saturating_add(CONTEXT).min(para.end))
    };
    while a < b && !text.is_char_boundary(a) {
        a += 1;
    }
    while b > a && !text.is_char_boundary(b) {
        b -= 1;
    }
    text.get(a..b).unwrap_or_default()
}

/// Shapes characters `run` of `text` (within paragraph `para`) with `face`, right to left when
/// `rtl`, as script `script`; `spaced`: letters are spaced out (the optional ligatures off). The
/// glyphs come left to right as drawn; none when the face can't be shaped.
pub fn shape(
    face: &'static FaceEntry,
    text: &str,
    (para, run): (&Range<usize>, &Range<usize>),
    rtl: bool,
    script: Script,
    spaced: bool,
) -> Vec<Shaped> {
    let Some((font, data)) = face.shaper() else { return Vec::new() };
    shape_with((&font, data), text, (para, run), rtl, script, spaced)
}

/// As [`shape`], with a face as the shaper reads it and what shaping it needs (for a face whose
/// file is only lent, not kept).
pub fn shape_with(
    (font, data): (&harfrust::FontRef<'_>, &harfrust::ShaperData),
    text: &str,
    (para, run): (&Range<usize>, &Range<usize>),
    rtl: bool,
    script: Script,
    spaced: bool,
) -> Vec<Shaped> {
    let Some(chars) = text.get(run.clone()) else { return Vec::new() };
    let mut buffer = UnicodeBuffer::new();
    for (i, c) in chars.char_indices() {
        buffer.add(as_shaped(c), u32::try_from(run.start + i).unwrap_or(u32::MAX));
    }
    buffer.set_direction(if rtl { Direction::RightToLeft } else { Direction::LeftToRight });
    if let Some(s) = shaper_script(script) {
        buffer.set_script(s);
    }
    let mut flags = BufferFlags::empty();
    if run.start == para.start {
        flags |= BufferFlags::BEGINNING_OF_TEXT;
    }
    if run.end == para.end {
        flags |= BufferFlags::END_OF_TEXT;
    }
    buffer.set_flags(flags);
    buffer.set_pre_context(context(text, para, run.start, true));
    buffer.set_post_context(context(text, para, run.end, false));
    let off = [Feature::new(Tag::new(b"liga"), 0, ..), Feature::new(Tag::new(b"clig"), 0, ..)];
    let features: &[Feature] = if spaced { &off } else { &[] };
    let shaper = data.shaper(font).build();
    let glyphs = shaper.shape(buffer, ShapeOptions::new().features(features));
    glyphs
        .glyph_infos()
        .iter()
        .zip(glyphs.glyph_positions())
        .map(|(info, pos)| Shaped {
            id: u16::try_from(info.glyph_id).unwrap_or(0),
            cluster: info.cluster as usize,
            advance: pos.x_advance,
            dx: pos.x_offset,
            dy: pos.y_offset,
        })
        .collect()
}

/// Whether character `c` is shown as an emoji picture by default (Unicode's emoji presentation).
pub fn emoji_by_default(c: char) -> bool {
    matches!(
        u32::from(c),
        0x231A..=0x231B
            | 0x23E9..=0x23EC
            | 0x23F0
            | 0x23F3
            | 0x25FD..=0x25FE
            | 0x2614..=0x2615
            | 0x2648..=0x2653
            | 0x267F
            | 0x2693
            | 0x26A1
            | 0x26AA..=0x26AB
            | 0x26BD..=0x26BE
            | 0x26C4..=0x26C5
            | 0x26CE
            | 0x26D4
            | 0x26EA
            | 0x26F2..=0x26F3
            | 0x26F5
            | 0x26FA
            | 0x26FD
            | 0x2705
            | 0x270A..=0x270B
            | 0x2728
            | 0x274C
            | 0x274E
            | 0x2753..=0x2755
            | 0x2757
            | 0x2795..=0x2797
            | 0x27B0
            | 0x27BF
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
            | 0x1F004
            | 0x1F0CF
            | 0x1F18E
            | 0x1F191..=0x1F19A
            | 0x1F1E6..=0x1F1FF
            | 0x1F201
            | 0x1F21A
            | 0x1F22F
            | 0x1F232..=0x1F236
            | 0x1F238..=0x1F23A
            | 0x1F250..=0x1F251
            | 0x1F300..=0x1F64F
            | 0x1F680..=0x1F6FF
            | 0x1F7E0..=0x1F7FF
            | 0x1F900..=0x1F9FF
            | 0x1FA70..=0x1FAFF
    )
}

/// Whether the characters of one reader's character (a letter with what follows it) ask to be
/// drawn as an emoji picture: an emoji by default not asked to be text (U+FE0E), or any character
/// asked to be an emoji (U+FE0F), a keycap, a skin tone, a flag's letters or tags, or emoji joined
/// by joiners.
pub fn wants_emoji(chars: &[char]) -> bool {
    let Some(&base) = chars.first() else { return false };
    if chars.contains(&'\u{FE0E}') {
        return false;
    }
    emoji_by_default(base)
        || chars.iter().any(|&c| {
            matches!(u32::from(c), 0xFE0F | 0x20E3 | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F)
                || (c == '\u{200D}' && chars.iter().skip(1).any(|&n| emoji_by_default(n)))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::fonts::built_in;

    #[test]
    fn scripts_are_real_or_shared() {
        assert_eq!(script_of('a'), Script::Latin);
        assert_eq!(script_of('\u{05D0}'), Script::Hebrew);
        assert_eq!(script_of('\u{0628}'), Script::Arabic);
        assert!(!is_real(script_of('1')) && !is_real(script_of(' ')) && !is_real(script_of('\u{0301}')));
        assert_eq!(shaper_script(Script::Arabic), harfrust::Script::from_iso15924_tag(Tag::new(b"Arab")));
    }

    #[test]
    fn emoji_are_known_by_their_presentation_and_selectors() {
        assert!(wants_emoji(&['\u{1F600}']));
        assert!(!wants_emoji(&['\u{1F600}', '\u{FE0E}']), "asked to be text");
        assert!(!wants_emoji(&['\u{2764}']), "a heart is text by default");
        assert!(wants_emoji(&['\u{2764}', '\u{FE0F}']));
        assert!(wants_emoji(&['1', '\u{FE0F}', '\u{20E3}']), "a keycap");
        assert!(wants_emoji(&['\u{1F44D}', '\u{1F3FD}']));
        assert!(!wants_emoji(&['a']) && !wants_emoji(&['\u{2713}']) && !wants_emoji(&[]));
    }

    #[test]
    fn a_run_is_shaped_in_the_font_s_glyphs_with_its_kerning() {
        let inter = &built_in()[0];
        let text = "AV";
        let g = shape(inter, text, (&(0..2), &(0..2)), false, Script::Latin, false);
        let face = inter.face().unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].id, face.glyph_index('A').unwrap().0);
        assert_eq!((g[0].cluster, g[1].cluster), (0, 1));
        // A and V pull together: the A's advance less than its own
        let own = i32::from(face.glyph_hor_advance(face.glyph_index('A').unwrap()).unwrap());
        assert!(g[0].advance < own, "{} vs {own}", g[0].advance);
        // a tab is a space; a control takes no room
        let t = shape(inter, "\t\u{1}", (&(0..2), &(0..2)), false, Script::Common, false);
        assert_eq!(t[0].id, face.glyph_index(' ').unwrap().0);
        assert_eq!(t[1].advance, 0);
    }
}
