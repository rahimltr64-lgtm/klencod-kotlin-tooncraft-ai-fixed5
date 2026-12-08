//! Text layers: one string in one style (a font by name, its size, a fill and a stroke colour, the
//! stroke's width, alignment, line and letter spacing, the share of the characters shown, and the
//! width lines wrap to), laid out from the layer's origin and drawn into its picture. The size,
//! spacings, colours, stroke width and trim are keyable.

pub mod colour;
pub mod fonts;
pub mod layout;
pub mod shape;

use serde_json::Value;

use crate::colour::Rgba;
use crate::geom::{IRect, Vec2};
use crate::keyframes::{Channel, KeyValue, Keyframes, RGBA};
use crate::projfile::json::{first_key, first_number, get, i64_at, num, str_at};
use crate::raster::Raster;
use crate::vector::{rgba, rgba_json};

use self::layout::{Setting, TextLayout};

/// The record's form we write; older ones (1 to 4) are read and changed to it.
pub const TEXT_VERSION: i64 = 5;

/// The channels a text layer keys beside opacity and its transform.
pub const FONT_SIZE: &str = "fs";
pub const LINE_SPACING: &str = "lis";
pub const LETTER_SPACING: &str = "les";
pub const COLOUR: &str = "co";
pub const STROKE_COLOUR: &str = "sc";
pub const STROKE_WIDTH: &str = "sw";
pub const END_TRIM: &str = "et";

/// Whether channel `id` changes what a text layer draws (not its opacity or transform).
pub fn draws(id: &str) -> bool {
    matches!(id, FONT_SIZE | LINE_SPACING | LETTER_SPACING | COLOUR | STROKE_COLOUR | STROKE_WIDTH | END_TRIM)
}

/// Whether the keys change what a text layer draws from one frame to another.
pub fn keyed(keys: &Keyframes) -> bool {
    keys.channels.iter().any(|c| !c.keys.is_empty() && draws(&c.id))
}

/// Where lines sit in the box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    /// The share of the room left in the box that goes before a line.
    pub fn factor(self) -> f32 {
        match self {
            TextAlign::Left => 0.0,
            TextAlign::Center => 0.5,
            TextAlign::Right => 1.0,
        }
    }

    pub fn code(self) -> i64 {
        match self {
            TextAlign::Left => 0,
            TextAlign::Center => 1,
            TextAlign::Right => 2,
        }
    }

    pub fn from_code(c: i64) -> TextAlign {
        match c {
            1 => TextAlign::Center,
            2 => TextAlign::Right,
            _ => TextAlign::Left,
        }
    }
}

/// Whether a colour is black in eight bits (as the file leaves black out).
fn is_black(c: Rgba) -> bool {
    let c = c.clamped();
    let byte = |v: f32| (v * 255.0).floor();
    [byte(c.r), byte(c.g), byte(c.b), byte(c.a)] == [0.0, 0.0, 0.0, 255.0]
}

/// The values a text layer is drawn with at a frame: its own, or its keys' there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub line_spacing: f32,
    pub letter_spacing: f32,
    pub colour: Rgba,
    pub stroke_colour: Rgba,
    /// A share of the font size.
    pub stroke_width: f32,
    pub end_trim: f32,
}

/// A text layer's own content, with how it was laid out last (and for which frame).
#[derive(Clone, Debug)]
pub struct TextArt {
    pub text: String,
    pub colour: Rgba,
    pub stroke_colour: Rgba,
    /// The stroke's width as a share of the font size (0 draws none).
    pub stroke_width: f32,
    pub align: TextAlign,
    /// A PostScript name, or "System Font" and a style (see [`fonts`]).
    pub font: String,
    /// Pixels.
    pub size: f32,
    /// The step from line to line as a share of the line's height.
    pub line_spacing: f32,
    /// Added after each character, in ems.
    pub letter_spacing: f32,
    /// The share of the characters shown, from the first, 0..1.
    pub end_trim: f32,
    /// Lines wrap to `width`; else only hard breaks end them (the width kept all the same).
    pub wrap: bool,
    pub width: f32,
    /// How it was laid out at frame `drawn_at` (from its drawing's first). Not part of what it is.
    pub laid: TextLayout,
    pub drawn_at: i64,
}

impl PartialEq for TextArt {
    fn eq(&self, o: &TextArt) -> bool {
        (&self.text, self.colour, self.stroke_colour, self.stroke_width, self.align, &self.font)
            == (&o.text, o.colour, o.stroke_colour, o.stroke_width, o.align, &o.font)
            && (self.size, self.line_spacing, self.letter_spacing, self.end_trim, self.wrap, self.width)
                == (o.size, o.line_spacing, o.letter_spacing, o.end_trim, o.wrap, o.width)
    }
}

impl Default for TextArt {
    fn default() -> TextArt {
        TextArt {
            text: String::new(),
            colour: Rgba::BLACK,
            stroke_colour: Rgba::BLACK,
            stroke_width: 0.0,
            align: TextAlign::Left,
            font: fonts::DEFAULT_FONT.to_owned(),
            size: 100.0,
            line_spacing: 1.0,
            letter_spacing: 0.0,
            end_trim: 1.0,
            wrap: false,
            width: 0.0,
            laid: TextLayout::default(),
            drawn_at: 0,
        }
    }
}

/// A float read leniently (plain or an older property's first key), kept finite and in reach.
fn float(layer: &Value, key: &str, default: f32, low: f32, high: f32) -> f32 {
    get(layer, key).and_then(first_number).map_or(default, |v| (v as f32).clamp(low, high))
}

/// A colour read leniently (plain or an older property's first key); black where none.
fn colour(layer: &Value, key: &str) -> Rgba {
    get(layer, key).and_then(first_key).filter(|v| v.is_object()).map_or(Rgba::BLACK, rgba)
}

/// An older property's keys (`{"k": [{"f", "vl", "e"}…]}`) as a colour channel, when it has two or
/// more (one is only the plain value).
fn colour_channel(id: &str, v: Option<&Value>) -> Option<Channel> {
    let keys = get(v?, "k")?.as_array()?;
    if keys.len() < 2 {
        return None;
    }
    let mut c = Channel::new(id, RGBA);
    for k in keys.iter().take(100_000) {
        let (Some(frame), Some(vl)) = (i64_at(k, "f"), get(k, "vl").filter(|v| v.is_object())) else { continue };
        let easing = get(k, "e").map(crate::easing::Easing::from_json).unwrap_or_default();
        c.set(frame, KeyValue::Other(rgba_json(rgba(vl))), &easing);
    }
    (!c.keys.is_empty()).then_some(c)
}

impl TextArt {
    /// Reads a record of the current form (leniently: an older property's first key is read as
    /// its value too).
    pub fn read(layer: &Value) -> TextArt {
        TextArt {
            text: str_at(layer, "t").unwrap_or_default().to_owned(),
            colour: colour(layer, "co"),
            stroke_colour: colour(layer, "sC"),
            stroke_width: float(layer, "sW", 0.0, 0.0, 100.0),
            align: TextAlign::from_code(i64_at(layer, "al").unwrap_or(0)),
            font: str_at(layer, "fN").unwrap_or(fonts::DEFAULT_FONT).to_owned(),
            size: float(layer, "fS", 100.0, layout::SMALLEST_SIZE, 1.0e5),
            line_spacing: float(layer, "li", 1.0, -1.0e3, 1.0e3),
            letter_spacing: float(layer, "le", 0.0, -1.0e3, 1.0e3),
            end_trim: float(layer, "eT", 1.0, 0.0, 1.0),
            wrap: i64_at(layer, "lBM") == Some(1),
            width: float(layer, "lBW", 0.0, 0.0, 1.0e6),
            ..TextArt::default()
        }
    }

    /// Reads an older record: each property's first key is its value, a property with more keys
    /// gives a channel; before version 4 the font is a typeface, a weight and a slant.
    pub fn read_legacy(layer: &Value) -> (TextArt, Vec<Channel>) {
        let mut art = TextArt::read(layer);
        if get(layer, "fN").is_none() {
            let typeface = str_at(layer, "ty").unwrap_or(fonts::SYSTEM_FONT);
            let weight = i64_at(layer, "wg").unwrap_or(400);
            art.font = fonts::legacy_name(typeface, weight, i64_at(layer, "st") == Some(1));
        }
        let mut channels = Vec::new();
        for (key, id) in
            [("sW", STROKE_WIDTH), ("fS", FONT_SIZE), ("li", LINE_SPACING), ("le", LETTER_SPACING), ("eT", END_TRIM)]
        {
            channels.extend(Keyframes::from_inline(id, get(layer, key)));
        }
        for (key, id) in [("co", COLOUR), ("sC", STROKE_COLOUR)] {
            channels.extend(colour_channel(id, get(layer, key)));
        }
        (art, channels)
    }

    /// The record's own keys of the current form with their values; none where the file leaves a
    /// default out.
    pub fn fields(&self) -> [(&'static str, Option<Value>); 12] {
        [
            ("t", Some(Value::from(self.text.as_str()))),
            ("co", (!is_black(self.colour)).then(|| rgba_json(self.colour))),
            ("sC", (!is_black(self.stroke_colour)).then(|| rgba_json(self.stroke_colour))),
            ("sW", (self.stroke_width != 0.0).then(|| num(self.stroke_width))),
            ("al", (self.align != TextAlign::Left).then(|| Value::from(self.align.code()))),
            ("fN", (self.font != fonts::DEFAULT_FONT).then(|| Value::from(self.font.as_str()))),
            ("fS", Some(num(self.size))),
            ("li", (self.line_spacing != 1.0).then(|| num(self.line_spacing))),
            ("le", (self.letter_spacing != 0.0).then(|| num(self.letter_spacing))),
            ("eT", (self.end_trim != 1.0).then(|| num(self.end_trim))),
            ("lBM", self.wrap.then(|| Value::from(1))),
            ("lBW", (self.width != 0.0).then(|| num(self.width))),
        ]
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Its values at `local` (frames from its drawing's first) as keys `keys` give them.
    pub fn style_at(&self, keys: &Keyframes, local: i64) -> TextStyle {
        let float = |id: &str, own: f32| keys.float_at(id, local).filter(|v| v.is_finite()).unwrap_or(own);
        let colour = |id: &str, own: Rgba| keys.channel(id).and_then(|c| c.colour_at(local)).unwrap_or(own);
        TextStyle {
            size: float(FONT_SIZE, self.size).clamp(layout::SMALLEST_SIZE, 1.0e5),
            line_spacing: float(LINE_SPACING, self.line_spacing),
            letter_spacing: float(LETTER_SPACING, self.letter_spacing),
            colour: colour(COLOUR, self.colour),
            stroke_colour: colour(STROKE_COLOUR, self.stroke_colour),
            stroke_width: float(STROKE_WIDTH, self.stroke_width).max(0.0),
            end_trim: float(END_TRIM, self.end_trim).clamp(0.0, 1.0),
        }
    }

    /// Its value of channel `id` at `local`: the keys' there, else its own; none for a channel not
    /// its own.
    pub fn value_at(&self, keys: &Keyframes, id: &str, local: i64) -> Option<KeyValue> {
        let s = self.style_at(keys, local);
        Some(match id {
            FONT_SIZE => KeyValue::Float(s.size),
            LINE_SPACING => KeyValue::Float(s.line_spacing),
            LETTER_SPACING => KeyValue::Float(s.letter_spacing),
            STROKE_WIDTH => KeyValue::Float(s.stroke_width),
            END_TRIM => KeyValue::Float(s.end_trim),
            COLOUR => KeyValue::Other(rgba_json(s.colour)),
            STROKE_COLOUR => KeyValue::Other(rgba_json(s.stroke_colour)),
            _ => return None,
        })
    }

    /// Lays out what it shows at `local` with keys `keys`: the characters its trim leaves.
    pub fn lay_out(&self, keys: &Keyframes, local: i64) -> Option<(TextLayout, TextStyle, fonts::Font)> {
        let style = self.style_at(keys, local);
        let font = fonts::resolve(&self.font)?;
        let shows = layout::shows(style.stroke_colour);
        let setting = Setting {
            size: style.size,
            letter_spacing: style.letter_spacing,
            line_spacing: style.line_spacing,
            wrap: self.wrap.then_some(self.width.max(1.0)),
            align: self.align,
            stroke: if shows { style.stroke_width * style.size } else { 0.0 },
        };
        let laid = layout::lay_out(layout::trimmed(&self.text, style.end_trim), &font, &setting);
        Some((laid, style, font))
    }

    /// Draws what it shows at `local` into a clear picture `width` × `height`, keeping its layout
    /// as the last.
    pub fn draw(&mut self, keys: &Keyframes, local: i64, width: u32, height: u32) -> Raster {
        let mut r = Raster::new(width, height);
        self.drawn_at = local;
        let Some((laid, style, _)) = self.lay_out(keys, local) else {
            self.laid = TextLayout::default();
            return r;
        };
        layout::draw(&mut r, &laid, style.colour, style.stroke_colour);
        self.laid = laid;
        r
    }

    /// Draws what it shows at `local` (keys `keys`) moved, turned or scaled by `m` into a clear
    /// picture `width` × `height` (the layer's pixels drawn at another size).
    pub fn draw_mapped(
        &self,
        keys: &Keyframes,
        local: i64,
        m: crate::geom::Affine,
        (width, height): (u32, u32),
    ) -> Raster {
        let mut r = Raster::new(width, height);
        if let Some((laid, style, _)) = self.lay_out(keys, local) {
            layout::draw_mapped(&mut r, &laid, (style.colour, style.stroke_colour), m);
        }
        r
    }

    /// The box round what it showed last (its stroke included), in its own pixels.
    pub fn bounds(&self) -> IRect {
        self.laid.bounds()
    }

    /// The middle of the box it showed last.
    pub fn centre(&self) -> Vec2 {
        self.laid.centre()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_record_reads_with_its_defaults_and_writes_them_left_out() {
        let art = TextArt::read(&json!({"v": 5, "t": "Hi", "fS": 80}));
        assert_eq!(art, TextArt { text: "Hi".into(), size: 80.0, ..TextArt::default() });
        let written: Vec<&str> = art.fields().iter().filter(|(_, v)| v.is_some()).map(|(k, _)| *k).collect();
        assert_eq!(written, ["t", "fS"]);
        // the worked example: everything off its default
        let v = json!({"v": 5, "t": "Sunny\nside up", "co": {"r": 0.9, "g": 0.2, "b": 0.1, "a": 1},
            "sC": {"r": 1, "g": 1, "b": 1, "a": 1}, "sW": 0.05, "al": 1, "fN": "System Font Bold", "fS": 80,
            "li": 1.25, "le": 0.1, "eT": 0.5, "lBM": 1, "lBW": 600});
        let art = TextArt::read(&v);
        assert_eq!(
            (art.align, art.wrap, art.width, art.font.as_str()),
            (TextAlign::Center, true, 600.0, "System Font Bold")
        );
        let mut back = serde_json::Map::new();
        back.insert("v".into(), json!(5));
        for (k, val) in art.fields() {
            if let Some(val) = val {
                back.insert(k.into(), val);
            }
        }
        let close = |a: &Value, b: &Value| (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6;
        for k in ["t", "al", "fN", "fS", "lBM", "lBW"] {
            assert_eq!(back[k], v[k], "{k}");
        }
        for k in ["sW", "li", "le", "eT"] {
            assert!(close(&back[k], &v[k]), "{k}");
        }
        assert!(close(&back["co"]["r"], &json!(0.9)) && back["sC"]["g"] == json!(1));
    }

    #[test]
    fn black_by_eight_bits_is_left_out_and_a_manual_width_kept() {
        let art = TextArt {
            colour: Rgba::new(0.003, 0.0, 0.0, 1.0),
            stroke_colour: Rgba::new(0.0, 0.0, 0.0, 0.5),
            width: 320.0,
            ..TextArt::default()
        };
        let f = art.fields();
        let get = |k: &str| f.iter().find(|(key, _)| *key == k).and_then(|(_, v)| v.clone());
        assert!(get("co").is_none(), "under one step of 255 is black");
        assert!(get("sC").is_some(), "half clear is not");
        assert_eq!(get("lBW"), Some(json!(320)), "kept while lines don't wrap");
        assert!(get("lBM").is_none());
    }

    #[test]
    fn older_records_take_their_first_keys_and_make_channels_of_more() {
        let key = |f: i64, vl: Value| json!({"v": 1, "f": f, "vl": vl, "e": {"md": 2, "tp": 0}});
        let one = |vl: Value| json!({"v": 1, "k": [key(0, vl)]});
        let red = json!({"r": 1, "g": 0, "b": 0, "a": 1});
        let blue = json!({"r": 0, "g": 0, "b": 1, "a": 1});
        let v = json!({"v": 3, "t": "Go", "ty": "System Font", "wg": 600, "st": 1, "al": 1,
            "co": {"v": 1, "k": [key(0, red.clone()), key(10, blue)]}, "sC": one(red), "sW": one(json!(0)),
            "fS": one(json!(120)), "li": one(json!(1)), "le": one(json!(0)),
            "eT": {"v": 1, "k": [key(0, json!(0)), key(12, json!(1))]}, "lBM": 1, "lBW": 400});
        let (art, channels) = TextArt::read_legacy(&v);
        assert_eq!(art.font, "System Font SemiBold Italic");
        assert_eq!((art.size, art.end_trim, art.width, art.wrap), (120.0, 0.0, 400.0, true));
        assert_eq!(art.colour, Rgba::new(1.0, 0.0, 0.0, 1.0));
        assert_eq!(art.stroke_colour, Rgba::new(1.0, 0.0, 0.0, 1.0));
        let ids: Vec<&str> = channels.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, [END_TRIM, COLOUR]);
        let keys = Keyframes { channels };
        let mid = art.style_at(&keys, 6);
        assert!((mid.end_trim - 0.5).abs() < 1e-6);
        assert!(mid.colour.r < 1.0 && mid.colour.b > 0.0);
        // version 4 names its font, and an older width is a property
        let v4 = json!({"v": 4, "t": "x", "fN": "Avenir-Heavy", "fS": one(json!(50)), "lBW": one(json!(90))});
        let (art, _) = TextArt::read_legacy(&v4);
        assert_eq!((art.font.as_str(), art.size, art.width), ("Avenir-Heavy", 50.0, 90.0));
    }

    #[test]
    fn keys_change_the_size_and_trim_drawn() {
        let mut art = TextArt { text: "Hello".into(), size: 40.0, ..TextArt::default() };
        let mut keys = Keyframes::default();
        let e = crate::easing::Easing::default();
        let c = keys.channel_mut(END_TRIM, crate::keyframes::FLOAT).unwrap();
        c.set(0, KeyValue::Float(0.0), &e);
        c.set(10, KeyValue::Float(1.0), &e);
        assert!(keyed(&keys));
        let none = art.draw(&keys, 0, 300, 80);
        assert!(none.is_clear(), "nothing shown at a trim of 0");
        assert!(art.bounds().is_empty());
        let half = art.draw(&keys, 5, 300, 80);
        let half_width = art.laid.width;
        let all = art.draw(&keys, 10, 300, 80);
        assert!(!half.is_clear() && half_width > 0.0 && art.laid.width > half_width * 1.5);
        assert_ne!(half, all);
        assert_eq!(art.value_at(&keys, END_TRIM, 5), Some(KeyValue::Float(0.5)));
        assert_eq!(art.value_at(&keys, FONT_SIZE, 5), Some(KeyValue::Float(40.0)));
        assert_eq!(art.value_at(&keys, "zz", 5), None);
        // the box's middle, for the pivot
        assert_eq!(art.centre(), Vec2::new(art.laid.width / 2.0, art.laid.height / 2.0));
    }

    #[test]
    fn a_clear_stroke_draws_none_and_takes_no_room() {
        let mut art = TextArt { text: "A".into(), stroke_width: 0.2, ..TextArt::default() };
        art.draw(&Keyframes::default(), 0, 200, 200);
        let stroked = art.bounds();
        art.stroke_colour = Rgba::TRANSPARENT;
        art.draw(&Keyframes::default(), 0, 200, 200);
        assert_eq!(stroked.x0, -10);
        assert_eq!(art.bounds().x0, 0);
    }
}
