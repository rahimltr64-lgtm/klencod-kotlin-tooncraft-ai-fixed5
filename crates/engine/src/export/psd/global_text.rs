//! The file's text engine data (`Txt2`): one tree for every live text layer, its keys numbers:
//! the document's resources (fonts, line-breaking rules, style and paragraph sheets, one slot a
//! layer) and the engine's (its defaults and one entry a layer: its text, one paragraph run a
//! line and one style run). Written on one line without brackets.
//!
//! The parts that never change are kept below in the data's own compact notation and read into
//! nodes: dictionaries `<< /key value >>`, lists `[ ]`, numbers as written (with a point: always
//! with a fraction), `true` / `false`, properties `/Name`, strings `( )` (a backslash before `\`,
//! `(` and `)`, `\u{…}` for any other character), strings given as their bytes `<hex>`, and holes
//! `{NAME}` filled in as they are read.

use super::PsdText;
use super::engine_data::{Hint, Node, write};
use crate::text::TextAlign;

const DOCUMENT: &str = r##"/98 << /0 7 >> /0 << /1 << /0 [ {FONTS} << /0 << /99 /CoolTypeFont /0 << /0 (AdobeInvisFont) /2 0 >> >> >> <<
/0 << /99 /CoolTypeFont /0 << /0 (MyriadPro-Regular) /2 0 >> >> >> ] >> /2 << /0 [ << /0 << /0 () >> >> ] /1 [
<< /0 0 >> ] >> /3 << /0 [ << /0 << /0 (Photoshop6MojiKumiSet4) /5 << /0 0 /3 2 >> >> >> << /0 << /0
(Photoshop6MojiKumiSet3) /5 << /0 0 /3 4 >> >> >> << /0 << /0 (Photoshop6MojiKumiSet2) /5 << /0 0 /3 3 >> >>
>> << /0 << /0 (Photoshop6MojiKumiSet1) /5 << /0 0 /3 1 >> >> >> << /0 << /0 (YakumonoHankaku) /5 << /0 0 /3 1
>> >> >> << /0 << /0 (GyomatsuYakumonoHankaku) /5 << /0 0 /3 3 >> >> >> << /0 << /0 (GyomatsuYakumonoZenkaku)
/5 << /0 0 /3 4 >> >> >> << /0 << /0 (YakumonoZenkaku) /5 << /0 0 /3 2 >> >> >> ] /1 [ << /0 0 >> << /0 1 >>
<< /0 2 >> << /0 3 >> << /0 4 >> << /0 5 >> << /0 6 >> << /0 7 >> ] >> /4 << /0 [ << /0 << /0 (None) /5 << /0
() /1 () /2 () /3 () /4 0 >> >> >> << /0 << /0 (PhotoshopKinsokuHard) /5 << /0
(!\),.:;?]}\u{A2}\u{2014}\u{2019}\u{201D}\u{2030}\u{2103}\u{2109}\u{3001}\u{3002}\u{3005}\u{3009}\u{300B}\u{300A}\u{300F}\u{3011}\u{3015}\u{3041}\u{3043}\u{3045}\u{3047}\u{3049}\u{3063}\u{3083}\u{3085}\u{3087}\u{308E}\u{309B}\u{309C}\u{309D}\u{309E}\u{30A1}\u{30A3}\u{30A5}\u{30A7}\u{30A9}\u{30C3}\u{30E3}\u{30E5}\u{30E7}\u{30EE}\u{30F5}\u{30F6}\u{30FB}\u{30FC}\u{30FD}\u{30FE}\u{FF01}\u{FF05}\u{FF09}\u{FF0C}\u{FF0E}\u{FF1A}\u{FF1B}\u{FF1F}\u{FF3D}\u{FF5D})
/1
(\([{\u{A3}\u{A7}\u{2018}\u{201C}\u{3008}\u{300A}\u{300C}\u{300E}\u{3010}\u{3012}\u{3014}\u{FF03}\u{FF04}\u{FF08}\u{FF20}\u{FF3B}\u{FF5B}\u{FFE5})
/2 (\u{2014}\u{2025}\u{2026}) /3 (\u{3001}\u{3002}\u{FF0C}\u{FF0E}) /4 1 >> >> >> << /0 << /0
(PhotoshopKinsokuSoft) /5 << /0
(\u{2019}\u{201D}\u{3001}\u{3002}\u{3005}\u{3009}\u{300B}\u{300A}\u{300F}\u{3011}\u{3015}\u{309D}\u{309E}\u{30FB}\u{30FD}\u{30FE}\u{FF01}\u{FF09}\u{FF0C}\u{FF0E}\u{FF1A}\u{FF1B}\u{FF1F}\u{FF3D}\u{FF5D})
/1 (\u{2018}\u{201C}\u{3008}\u{300A}\u{300C}\u{300E}\u{3010}\u{3014}\u{FF08}\u{FF3B}\u{FF5B}) /2
(\u{2014}\u{2025}\u{2026}) /3 (\u{3001}\u{3002}\u{FF0C}\u{FF0E}) /4 2 >> >> >> << /0 << /0 (Hard) /5 << /0
(!\),.:;?]}\u{A2}\u{2014}\u{2019}\u{201D}\u{2030}\u{2103}\u{2109}\u{3001}\u{3002}\u{3005}\u{3009}\u{300B}\u{300A}\u{300F}\u{3011}\u{3015}\u{3041}\u{3043}\u{3045}\u{3047}\u{3049}\u{3063}\u{3083}\u{3085}\u{3087}\u{308E}\u{309B}\u{309C}\u{309D}\u{309E}\u{30A1}\u{30A3}\u{30A5}\u{30A7}\u{30A9}\u{30C3}\u{30E3}\u{30E5}\u{30E7}\u{30EE}\u{30F5}\u{30F6}\u{30FB}\u{30FC}\u{30FD}\u{30FE}\u{FF01}\u{FF05}\u{FF09}\u{FF0C}\u{FF0E}\u{FF1A}\u{FF1B}\u{FF1F}\u{FF3D}\u{FF5D})
/1
(\([{\u{A3}\u{A7}\u{2018}\u{201C}\u{3008}\u{300A}\u{300C}\u{300E}\u{3010}\u{3012}\u{3014}\u{FF03}\u{FF04}\u{FF08}\u{FF20}\u{FF3B}\u{FF5B}\u{FFE5})
/2 (\u{2014}\u{2025}\u{2026}) /3 (\u{3001}\u{3002}\u{FF0C}\u{FF0E}) /4 1 >> >> >> << /0 << /0 (Soft) /5 << /0
(\u{2019}\u{201D}\u{3001}\u{3002}\u{3005}\u{3009}\u{300B}\u{300A}\u{300F}\u{3011}\u{3015}\u{309D}\u{309E}\u{30FB}\u{30FD}\u{30FE}\u{FF01}\u{FF09}\u{FF0C}\u{FF0E}\u{FF1A}\u{FF1B}\u{FF1F}\u{FF3D}\u{FF5D})
/1 (\u{2018}\u{201C}\u{3008}\u{300A}\u{300C}\u{300E}\u{3010}\u{3014}\u{FF08}\u{FF3B}\u{FF5B}) /2
(\u{2014}\u{2025}\u{2026}) /3 (\u{3001}\u{3002}\u{FF0C}\u{FF0E}) /4 2 >> >> >> ] /1 [ << /0 0 >> << /0 1 >> <<
/0 2 >> << /0 3 >> << /0 4 >> ] >> /5 << /0 [ << /0 << /0 (Normal RGB) /6 {STYLE} >> >> << /0 << /0 (None) /5
0 /6 << >> >> >> ] /1 [ << /0 0 >> << /0 1 >> ] >> /6 << /0 [ << /0 << /0 (Normal RGB) /5 << /0 0 /1 0.0 /2
0.0 /3 0.0 /4 0.0 /5 0.0 /6 1 /7 1.2 /8 0 /9 false /10 6 /11 2 /12 2 /13 0 /14 36.0 /15 true /16 .5 /17 [ .8
1.0 1.33 ] /18 [ 0.0 0.0 0.0 ] /19 [ 1.0 1.0 1.0 ] /20 6 /21 false /22 0 /23 true /24 0 /25 0 /26 false /27
/nil /28 /nil /29 false /30 << >> /31 36.0 /32 << >> /33 0 /34 7 /35 2 /36 /nil /37 0 /38 false /39 0 /40 2 >>
>> >> << /0 << /0 (Basic Paragraph) /5 << /0 0 /1 0.0 /2 0.0 /3 0.0 /4 0.0 /5 0.0 /6 1 /7 1.2 /8 0 /9 false
/10 6 /11 2 /12 2 /13 0 /14 36.0 /15 true /16 .5 /17 [ .8 1.0 1.33 ] /18 [ 0.0 0.0 0.0 ] /19 [ 1.0 1.0 1.0 ]
/20 6 /21 false /22 0 /23 true /24 0 /25 0 /26 false /27 /nil /28 /nil /29 false /30 << >> /31 36.0 /32 << >>
/33 0 /34 7 /35 1 /36 /nil /37 0 /38 false /39 0 /40 2 >> /6 0 >> >> ] /1 [ << /0 0 >> << /0 1 >> ] >> /8 <<
/0 [ {SLOTS} ] >> /9 << /0 [ << /0 << /0 (kPredefinedNumericListStyleTag) /6 1 >> >> << /0 << /0
(kPredefinedUppercaseAlphaListStyleTag) /6 2 >> >> << /0 << /0 (kPredefinedLowercaseAlphaListStyleTag) /6 3 >>
>> << /0 << /0 (kPredefinedUppercaseRomanNumListStyleTag) /6 4 >> >> << /0 << /0
(kPredefinedLowercaseRomanNumListStyleTag) /6 5 >> >> << /0 << /0 (kPredefinedBulletListStyleTag) /6 6 >> >> ]
/1 [ << /0 0 >> << /0 1 >> << /0 2 >> << /0 3 >> << /0 4 >> << /0 5 >> ] >> >> /1 << /0 << /0 << /0 1 /1 [ <<
/0 ( ) /1 (1) >> << /0 (\u{D}) /1 (6) >> << /0 (\u{9}) /1 (0) >> << /0 <205C29> /1 (5) >> << /0 (\u{3}) /1 (5)
>> << /0 <3000> /1 (1) >> << /0 (\u{AD}) /1 (3) >> ] >> /1 0 /2 0 /3 .583 /4 .333 /5 .583 /6 .333 /7 .7 /8
true /9 [ << /0 0 /1 (\u{201C}) /2 (\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 1 /1 (\u{201D}) /2
(\u{201D}) /3 (\u{2019}) /4 (\u{2019}) >> << /0 2 /1 (\u{AB}) /2 (\u{BB}) /3 (\u{2018}) /4 (\u{2019}) >> << /0
3 /1 (\u{AB}) /2 (\u{BB}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 4 /1 (\u{201E}) /2 (\u{201C}) /3 (\u{201A}) /4
(\u{2018}) >> << /0 5 /1 (\u{201E}) /2 (\u{201C}) /3 (\u{201A}) /4 (\u{2018}) >> << /0 6 /1 (\u{AB}) /2
(\u{BB}) /3 (\u{2039}) /4 (\u{203A}) >> << /0 7 /1 (\u{201C}) /2 (\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >> <<
/0 8 /1 (\u{AB}) /2 (\u{BB}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 9 /1 (\u{AB}) /2 (\u{BB}) /3 (\u{2018}) /4
(\u{2019}) >> << /0 10 /1 (\u{201C}) /2 (\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 11 /1 (\u{201C}) /2
(\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 12 /1 (\u{201C}) /2 (\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >>
<< /0 13 /1 (\u{201D}) /2 (\u{201D}) /3 (\u{2019}) /4 (\u{2019}) >> << /0 14 /1 (\u{201C}) /2 (\u{201D}) /3
(\u{2018}) /4 (\u{2019}) >> << /0 15 /1 (\u{201C}) /2 (\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 16 /1
(\u{201D}) /2 (\u{201D}) /3 (\u{2019}) /4 (\u{2019}) >> << /0 17 /1 (\u{201C}) /2 (\u{201D}) /3 (\u{2018}) /4
(\u{2019}) >> << /0 18 /1 (\u{AB}) /2 (\u{BB}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 19 /1 (\u{AB}) /2 (\u{BB})
/3 (\u{2018}) /4 (\u{2019}) >> << /0 20 /1 (\u{201E}) /2 (\u{201C}) /3 (\u{201A}) /4 (\u{2018}) >> << /0 21 /1
(\u{201E}) /2 (\u{201C}) /3 (\u{201A}) /4 (\u{2018}) >> << /0 22 /1 (\u{201E}) /2 (\u{201C}) /3 (\u{201A}) /4
(\u{2018}) >> << /0 23 /1 (\u{201E}) /2 (\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 24 /1 (\u{201E}) /2
(\u{201D}) /3 (\u{201A}) /4 (\u{2019}) >> << /0 25 /1 (\u{AB}) /2 (\u{BB}) /3 (\u{2039}) /4 (\u{203A}) >> <<
/0 26 /1 (\u{201C}) /2 (\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 27 /1 (\u{201C}) /2 (\u{201D}) /3
(\u{2018}) /4 (\u{2019}) >> << /0 28 /1 (\u{201E}) /2 (\u{201D}) /3 (\u{2019}) /4 (\u{2019}) >> << /0 29 /1
(\u{301D}) /2 (\u{301E}) >> << /0 30 /1 (\u{300C}) /2 (\u{300D}) >> << /0 31 /1 (\u{201E}) /2 (\u{201C}) /3
(\u{2018}) /4 (\u{2019}) >> << /0 32 /1 (\u{201C}) /2 (\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 33 /1
(\u{201E}) /2 (\u{201C}) /3 (\u{201A}) /4 (\u{2018}) >> << /0 34 /1 (\u{AB}) /2 (\u{BB}) /3 (\u{2018}) /4
(\u{2019}) >> << /0 35 /1 (\u{201C}) /2 (\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 36 /1 (\u{201E}) /2
(\u{201C}) /3 (\u{201A}) /4 (\u{2018}) >> << /0 37 /1 (\u{AB}) /2 (\u{BB}) /3 (\u{2018}) /4 (\u{2019}) >> <<
/0 38 /1 (\u{201E}) /2 (\u{201C}) /3 (\u{201A}) /4 (\u{2018}) >> << /0 39 /1 (\u{AB}) /2 (\u{BB}) /3 (<) /4
(>) >> << /0 40 /1 (\u{201E}) /2 (\u{201C}) /3 (\u{201A}) /4 (\u{2018}) >> << /0 41 /1 (\u{AB}) /2 (\u{BB}) /3
(<) /4 (>) >> << /0 42 /1 (\u{201E}) /2 (\u{201C}) /3 (\u{201A}) /4 (\u{2018}) >> << /0 43 /1 (\u{201C}) /2
(\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >> << /0 44 /1 (\u{AB}) /2 (\u{BB}) /3 (\u{2039}) /4 (\u{203A}) >> <<
/0 45 /1 (\u{201C}) /2 (\u{201D}) /3 (\u{2018}) /4 (\u{2019}) >> ] /15 << /0 (WinSoft) >> /16 false >> /1 [
{LAYERS} ] /2 {STYLE} /3 << /0 0 /1 0.0 /2 0.0 /3 0.0 /4 0.0 /5 0.0 /6 1 /7 1.2 /8 0 /9 false /10 6 /11 2 /12
2 /13 0 /14 36.0 /15 true /16 .5 /17 [ .8 1.0 1.33 ] /18 [ 0.0 0.0 0.0 ] /19 [ 1.0 1.0 1.0 ] /20 6 /21 false
/22 0 /23 true /24 0 /25 0 /26 false /27 /nil /28 /nil /29 false /30 << >> /31 36.0 /32 << >> /33 0 /34 7 /35
2 /36 /nil /37 0 /38 false /39 0 /40 2 >> >>"##;

const DEFAULT_STYLE: &str = r##"<< /0 {N} /1 12.0 /2 false /3 false /4 false /5 0.0 /6 1.0 /7 1.0 /8 0 /9 0.0 /10 0.0 /11 1 /12 0 /13 0 /14 0 /15
0 /16 0 /17 0.0 /18 true /19 false /20 false /21 false /22 false /23 false /24 false /25 false /26 false /27
false /28 false /29 false /30 0 /31 false /32 false /33 false /34 false /35 1 /36 0.0 /37 2 /38 14 /39 0 /40
false /41 1 /42 0 /43 << /0 .5 >> /44 2 /45 2 /46 7 /47 0 /48 0 /49 -1.0 /50 -1.0 /51 0 /52 false /53 << /99
/SimplePaint /0 << /0 1 /1 [ 1.0 0.0 0.0 0.0 ] >> >> /54 << /99 /SimplePaint /0 << /0 1 /1 [ 0.0 0.0 0.0 0.0 ]
>> >> /55 << /99 /SimpleBlender >> /56 true /57 false /58 true /59 false /60 false /61 0 /62 0 /63 0.0 /64
10.0 /65 0.0 /66 [ ] /67 [ ] /68 0 /69 0 /70 0 /71 4 /72 0.0 /73 0.0 /74 false /75 false /76 false /77 true
/78 true /79 << /99 /SimplePaint /0 << /0 1 /1 [ 1.0 1.0 1.0 0.0 ] >> >> /80 false /81 0 /82 3.0 /83 3.0 /84
false /85 0 /86 << /99 /SimpleCustomFeature >> /87 100.0 /88 true >>"##;

/// A font of the font set.
const FONT: &str = "<< /0 << /99 /CoolTypeFont /0 << /0 {NAME} /2 1 >> >> >>";

/// A layer's slot among the document's resources (the same for every layer).
const SLOT: &str = "<< /0 << /2 << /6 [ -1.0 -1.0 ] /11 << /4 -1 /7 false >> >> >> >>";

/// A layer's style: its font, size, leading, tracking, fill and stroke.
const STYLE: &str = "<< /0 {FONT} /1 {SIZE} /2 false /3 false /4 false /5 {LEADING} /6 1.0 /7 1.0 /8 {TRACKING} \
                     /9 0.0 /11 1 /12 0 /13 0 /15 0 /16 0 /18 true /19 false /35 1 /38 14 \
                     /53 << /99 /SimplePaint /0 << /0 1 /1 {FILL} >> >> \
                     /54 << /99 /SimplePaint /0 << /0 1 /1 {STROKE} >> >> \
                     /56 true /57 {STROKED} /58 true /63 {WIDTH} >>";

/// A layer's entry: its text, a paragraph run a line, one style run over the whole text.
const LAYER: &str = "<< /0 << /0 {TEXT} /5 << /0 [ {LINES} ] >> \
                     /6 << /0 [ << /0 << /0 << /0 () /5 1 /6 {STYLE} >> >> /1 {LENGTH} >> ] >> \
                     /10 << /0 4 /2 true >> >> /1 << /0 [ << /0 0 >> ] >> >>";

/// A line's paragraph run: its alignment and length.
const LINE: &str = "<< /0 << /0 << /0 () /5 << /0 {JUSTIFICATION} /1 0.0 /2 0.0 /3 0.0 /4 0.0 /5 0.0 /7 1.2 \
                    /9 false /33 0 >> /6 1 >> >> /1 {LENGTH} >>";

/// Template text being read.
struct Reader<'t, 'f> {
    rest: std::iter::Peekable<std::str::Chars<'t>>,
    fill: &'f mut dyn FnMut(&str) -> Vec<Node>,
}

impl Reader<'_, '_> {
    fn skip(&mut self) {
        while self.rest.next_if(|c| c.is_whitespace()).is_some() {}
    }

    /// A word: up to a space or a closing bracket.
    fn word(&mut self) -> String {
        let mut out = String::new();
        while let Some(c) = self.rest.next_if(|c| !c.is_whitespace() && !matches!(c, ']' | '>' | '}')) {
            out.push(c);
        }
        out
    }

    /// A hole's name, after its `{`.
    fn hole(&mut self) -> String {
        let name: String = std::iter::from_fn(|| self.rest.next_if(|c| *c != '}')).collect();
        self.rest.next();
        name
    }

    /// Values up to `end`, holes spread among them.
    fn values(&mut self, end: char) -> Vec<Node> {
        let mut out = Vec::new();
        loop {
            self.skip();
            match self.rest.peek() {
                None => return out,
                Some(c) if *c == end => {
                    self.rest.next();
                    return out;
                }
                Some('{') => {
                    self.rest.next();
                    let name = self.hole();
                    out.extend((self.fill)(&name));
                }
                Some(_) => out.extend(self.value()),
            }
        }
    }

    /// Entries up to `>>` (or the end).
    fn entries(&mut self) -> Vec<(String, Node)> {
        let mut out = Vec::new();
        loop {
            self.skip();
            match self.rest.next() {
                Some('/') => {
                    let key = self.word();
                    self.skip();
                    let v = if self.rest.next_if_eq(&'{').is_some() {
                        let name = self.hole();
                        (self.fill)(&name).into_iter().next()
                    } else {
                        self.value()
                    };
                    out.extend(v.map(|v| (key, v)));
                }
                Some('>') => {
                    self.rest.next_if_eq(&'>');
                    return out;
                }
                _ => return out,
            }
        }
    }

    fn value(&mut self) -> Option<Node> {
        match self.rest.next()? {
            '<' => {
                if self.rest.next_if_eq(&'<').is_some() {
                    return Some(Node::Dict(self.entries()));
                }
                let hex: String = std::iter::from_fn(|| self.rest.next_if(|c| *c != '>')).collect();
                self.rest.next();
                let bytes = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok());
                Some(Node::Bytes(bytes.collect()))
            }
            '[' => Some(Node::List(self.values(']'))),
            '/' => Some(Node::Prop(self.word())),
            '(' => {
                let mut s = String::new();
                while let Some(c) = self.rest.next() {
                    match c {
                        ')' => break,
                        '\\' if self.rest.next_if_eq(&'u').is_some() => {
                            self.rest.next_if_eq(&'{');
                            let hex: String = std::iter::from_fn(|| self.rest.next_if(|c| *c != '}')).collect();
                            self.rest.next();
                            s.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                        }
                        '\\' => s.extend(self.rest.next()),
                        c => s.push(c),
                    }
                }
                Some(Node::Text(s))
            }
            c => {
                let w = format!("{c}{}", self.word());
                match w.as_str() {
                    "true" => Some(Node::Bool(true)),
                    "false" => Some(Node::Bool(false)),
                    _ => {
                        let hint = if w.contains('.') { Hint::Fraction } else { Hint::Auto };
                        w.parse().ok().map(|v| Node::Num(v, hint))
                    }
                }
            }
        }
    }
}

/// Template `t` read into a value, its holes filled by `fill`.
fn read(t: &str, fill: &mut dyn FnMut(&str) -> Vec<Node>) -> Node {
    let mut r = Reader { rest: t.chars().peekable(), fill };
    r.skip();
    r.value().unwrap_or(Node::Dict(Vec::new()))
}

/// Pixels as points: through 72 an inch and back, in single precision.
fn points(v: f32) -> f32 {
    (v / 72.0) * 72.0
}

/// A colour's values: alpha, red, green, blue, each with a fraction.
fn paint([r, g, b, a]: [f32; 4]) -> Node {
    Node::List([a, r, g, b].iter().map(|&v| Node::frac(f64::from(v))).collect())
}

/// The text engine data of the file's text layers, bottom first (each with its layer id, not
/// kept in it): every font once, in the order the layers name them, then two the engine keeps.
pub fn global_engine_data(texts: &[(u32, &PsdText)]) -> Vec<u8> {
    let mut fonts: Vec<&str> = Vec::new();
    for (_, t) in texts {
        if !fonts.contains(&t.style.font.as_str()) {
            fonts.push(&t.style.font);
        }
    }
    let font_index = |name: &str| fonts.iter().position(|f| *f == name).unwrap_or(0);
    let font_nodes: Vec<Node> =
        fonts.iter().map(|name| read(FONT, &mut |_| vec![Node::Text((*name).to_owned())])).collect();
    // the defaults name the last font of the set
    let defaults = || read(DEFAULT_STYLE, &mut |_| vec![Node::num((fonts.len() + 1) as f64)]);
    let layer = |t: &PsdText| {
        let s = &t.style;
        let text = format!("{}\r", t.text);
        let justification = match s.align {
            TextAlign::Left => 0.0,
            TextAlign::Center => 2.0,
            TextAlign::Right => 1.0,
        };
        let style = read(STYLE, &mut |hole| {
            vec![match hole {
                "FONT" => Node::num(font_index(&s.font) as f64),
                "SIZE" => Node::frac(f64::from(points(s.size))),
                "LEADING" => Node::frac(f64::from(points(s.line_spacing * s.line_height))),
                "TRACKING" => Node::num(f64::from(s.letter_spacing * 1000.0)),
                "FILL" => paint(s.colour),
                "STROKE" => paint(s.stroke_colour),
                "STROKED" => Node::Bool(s.stroke_width > 0.0 && s.stroke_colour[3] > 0.0),
                _ => Node::frac(f64::from(s.stroke_width)),
            }]
        });
        let mut style = Some(style);
        read(LAYER, &mut |hole| match hole {
            "TEXT" => vec![Node::Text(text.clone())],
            "LINES" => s
                .runs
                .iter()
                .map(|&n| {
                    read(LINE, &mut |hole| {
                        vec![if hole == "LENGTH" { Node::num(n as f64) } else { Node::num(justification) }]
                    })
                })
                .collect(),
            "STYLE" => style.take().into_iter().collect(),
            _ => vec![Node::num(text.encode_utf16().count() as f64)],
        })
    };
    let root = read(&format!("<< {DOCUMENT} >>"), &mut |hole| match hole {
        "FONTS" => font_nodes.clone(),
        "SLOTS" => texts.iter().map(|_| read(SLOT, &mut |_| Vec::new())).collect(),
        "LAYERS" => texts.iter().map(|&(_, t)| layer(t)).collect(),
        _ => vec![defaults()],
    });
    match root {
        Node::Dict(entries) => write(&entries, true),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_templates_read_whole() {
        let mut holes = Vec::new();
        let mut fill = |h: &str| {
            holes.push(h.to_owned());
            vec![Node::num(0.0)]
        };
        let Node::Dict(doc) = read(&format!("<< {DOCUMENT} >>"), &mut fill) else { panic!() };
        assert_eq!(doc.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["98", "0", "1"]);
        let Node::Dict(style) = read(DEFAULT_STYLE, &mut fill) else { panic!() };
        assert_eq!(style.len(), 89);
        let Node::Dict(layer) = read(STYLE, &mut fill) else { panic!() };
        assert_eq!(layer.len(), 25);
        for t in [FONT, SLOT, LAYER, LINE] {
            assert!(matches!(read(t, &mut fill), Node::Dict(d) if !d.is_empty()));
        }
        let want = ["FONTS STYLE SLOTS LAYERS STYLE", "N", "FONT SIZE LEADING TRACKING FILL STROKE STROKED WIDTH"];
        let rest = ["NAME", "TEXT LINES STYLE LENGTH", "JUSTIFICATION LENGTH"];
        assert_eq!(holes.join(" "), [want, rest].concat().join(" "));
    }
}
