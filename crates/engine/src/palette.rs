//! Colour palettes and their files: a palette is a named row of up to 30 colour slots, kept as a
//! small JSON document (`{"v", "id", "name", "capacity", "colors": [...]}`), and the palettes the
//! picker lists are named by a library document (`{"v", "currentPalette", "palettes": [...]}`).
//!
//! A slot holds one colour or a gradient's stops (a palette keeps only the stops: no kind, no
//! points; `{"rgba": null, "gradient": {"v": 1, "c": [{"v": 1, "c": RGBA, "l": place}…]}}`).
//!
//! Reading is lenient: a colour is read from `{"rgba": {"r", "g", "b", "a"}}` (parts 0..1) or
//! `{"hex": "#RRGGBB"}` (black when it doesn't read), a gradient from its stops (one of another
//! form by its first colour), missing keys take their defaults, and keys we don't know are kept and
//! written back, as is every entry left unchanged. Writing gives every changed colour the `rgba`
//! form and every changed gradient its stops.

use serde_json::{Map, Value, json};

use crate::colour::Rgba;
use crate::projfile::json::{array_at, get, i64_at, number, str_at};
use crate::vector::gradient::{self, Stop};

/// How many colours a palette holds, and how many go in a row of the grid.
pub const CAPACITY: usize = 30;
pub const COLUMNS: usize = 10;

/// The file versions written.
const VERSION: i64 = 1;

/// A palette's slot: one colour or a gradient's stops, and what its entry held besides (kept for
/// writing back).
#[derive(Clone, Debug, PartialEq)]
pub struct Swatch {
    /// The colour; for a gradient its first stop's (what a picker that takes no gradient gets).
    pub colour: Rgba,
    /// A gradient's stops in their order; none for one colour.
    stops: Vec<Stop>,
    /// The entry as read, written back unchanged while the colour stays the same (it may hold
    /// what this app doesn't show).
    read: Option<(Value, u32)>,
}

/// A part at 8 bits as the recent colours compare them: cut, not rounded.
fn byte(v: f32) -> u8 {
    if v <= 0.0 {
        0
    } else if v >= 1.0 {
        255
    } else {
        (v * 255.0) as u8
    }
}

/// A colour's four parts at 8 bits.
fn bytes(c: Rgba) -> [u8; 4] {
    [byte(c.r), byte(c.g), byte(c.b), byte(c.a)]
}

impl Swatch {
    pub fn new(colour: Rgba) -> Swatch {
        Swatch { colour: colour.clamped(), stops: Vec::new(), read: None }
    }

    /// A gradient's stops (their colours kept within range); none make it black.
    pub fn of_gradient(stops: Vec<Stop>) -> Swatch {
        let stops: Vec<Stop> = stops.into_iter().map(|s| Stop { colour: s.colour.clamped(), at: s.at }).collect();
        let colour = stops.first().map_or(Rgba::BLACK, |s| s.colour);
        Swatch { colour, stops, read: None }
    }

    /// A gradient's stops; none for one colour.
    pub fn stops(&self) -> &[Stop] {
        &self.stops
    }

    pub fn is_gradient(&self) -> bool {
        !self.stops.is_empty()
    }

    /// `0xRRGGBB`.
    pub fn rgb_hex(&self) -> u32 {
        self.colour.rgb_hex()
    }

    /// Whether the recent colours take this one for `other` (and so take it out before putting
    /// `other` first): two colours alike at 8 bits a part, alpha too; two gradients of as many
    /// stops, each alike at 8 bits a part and at the very same place; and a colour against a
    /// gradient always (one side without stops matches any).
    pub fn matches(&self, other: &Swatch) -> bool {
        if !self.is_gradient() && !other.is_gradient() {
            return bytes(self.colour) == bytes(other.colour);
        }
        if !self.is_gradient() || !other.is_gradient() {
            return true;
        }
        self.stops.len() == other.stops.len()
            && self.stops.iter().zip(&other.stops).all(|(a, b)| bytes(a.colour) == bytes(b.colour) && a.at == b.at)
    }

    /// Whether `other` holds the same colour (at 8 bits) or the same stops.
    fn same(&self, other: &Swatch) -> bool {
        self.rgb_hex() == other.rgb_hex() && self.stops == other.stops
    }
}

/// A palette: its id, name, how many slots it has, and its slots in order (`None` is empty).
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub id: String,
    pub name: String,
    pub capacity: usize,
    pub slots: Vec<Option<Swatch>>,
    /// Keys of the file this app doesn't know, written back.
    pub extra: Map<String, Value>,
}

impl Palette {
    /// An empty palette of `CAPACITY` slots.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Palette {
        Palette { id: id.into(), name: name.into(), capacity: CAPACITY, slots: Vec::new(), extra: Map::new() }
    }

    /// A palette holding `colours` (`0xRRGGBB`) from its first slot on.
    pub fn with_colours(id: impl Into<String>, name: impl Into<String>, colours: &[u32]) -> Palette {
        let mut p = Palette::new(id, name);
        p.slots = colours.iter().take(CAPACITY).map(|&c| Some(Swatch::new(Rgba::from_rgb_hex(c)))).collect();
        p
    }

    /// The colour in slot `i`, if it holds one (a gradient's first).
    pub fn colour(&self, i: usize) -> Option<Rgba> {
        self.swatch(i).map(|s| s.colour)
    }

    /// What slot `i` holds, if anything.
    pub fn swatch(&self, i: usize) -> Option<&Swatch> {
        self.slots.get(i).and_then(|s| s.as_ref())
    }

    /// Every slot, `capacity` of them, `0xRRGGBB` or empty.
    pub fn slot_colours(&self) -> Vec<Option<u32>> {
        (0..self.capacity).map(|i| self.colour(i).map(Rgba::rgb_hex)).collect()
    }

    /// Every slot's gradient stops, `capacity` of them (none for a colour or an empty slot).
    pub fn slot_stops(&self) -> Vec<Vec<Stop>> {
        (0..self.capacity).map(|i| self.swatch(i).map(|s| s.stops.clone()).unwrap_or_default()).collect()
    }

    /// Puts `colour` in slot `i` (within the capacity). Returns whether anything changed.
    pub fn set(&mut self, i: usize, colour: Rgba) -> bool {
        self.put(i, Swatch::new(colour))
    }

    /// Puts `swatch` (a colour or a gradient's stops) in slot `i` (within the capacity). Returns
    /// whether anything changed.
    pub fn put(&mut self, i: usize, swatch: Swatch) -> bool {
        if i >= self.capacity {
            return false;
        }
        if self.swatch(i).is_some_and(|s| s.same(&swatch)) {
            return false;
        }
        if self.slots.len() <= i {
            self.slots.resize(i + 1, None);
        }
        if let Some(slot) = self.slots.get_mut(i) {
            *slot = Some(Swatch { read: None, ..swatch });
        }
        true
    }

    /// Empties slot `i`. Returns whether it held a colour.
    pub fn clear(&mut self, i: usize) -> bool {
        let had = self.colour(i).is_some();
        if let Some(slot) = self.slots.get_mut(i) {
            *slot = None;
        }
        while self.slots.last().is_some_and(Option::is_none) {
            self.slots.pop();
        }
        had
    }

    /// Inserts `colour` at slot `i` (within the capacity): the colours from there on move along
    /// into the first empty slot after it, and what goes past the capacity drops off the end.
    pub fn insert(&mut self, i: usize, colour: Rgba) {
        self.insert_swatch(i, Swatch::new(colour));
    }

    /// Inserts `swatch` at slot `i` as [`Palette::insert`] does a colour.
    pub fn insert_swatch(&mut self, i: usize, swatch: Swatch) {
        let i = i.min(self.capacity.saturating_sub(1));
        if self.slots.len() < i {
            self.slots.resize(i, None);
        }
        if let Some(gap) = self.slots.iter().skip(i).position(Option::is_none) {
            self.slots.remove(i + gap);
        }
        self.slots.insert(i, Some(swatch));
        self.slots.truncate(self.capacity);
        while self.slots.last().is_some_and(Option::is_none) {
            self.slots.pop();
        }
    }

    /// Moves what slot `from` holds to slot `to`: `from` is emptied, then it is inserted at `to`.
    /// Returns whether there was something to move.
    pub fn move_slot(&mut self, from: usize, to: usize) -> bool {
        let Some(swatch) = self.swatch(from).cloned() else { return false };
        if from == to {
            return false;
        }
        self.clear(from);
        self.insert_swatch(to, swatch);
        true
    }

    /// Puts `swatch` first, taking out the first slot that [`Swatch::matches`] it, and drops what
    /// goes past the capacity: the recent colours' way.
    pub fn push_front(&mut self, swatch: Swatch) {
        if let Some(i) = self.slots.iter().position(|s| s.as_ref().is_some_and(|s| s.matches(&swatch))) {
            self.slots.remove(i);
        }
        self.slots.insert(0, Some(swatch));
        self.slots.truncate(self.capacity);
    }

    /// The colours held, in order, empty slots left out.
    pub fn colours(&self) -> Vec<Rgba> {
        self.slots.iter().flatten().map(|s| s.colour).collect()
    }

    /// What the slots hold, in order, empty slots left out.
    pub fn swatches(&self) -> Vec<Swatch> {
        self.slots.iter().flatten().cloned().collect()
    }
}

/// `0xRRGGBB` from `#RRGGBB` (or `RRGGBB`, any case, spaces round it allowed; `#RGB` doubles
/// each digit). Anything else is not a colour.
pub fn parse_hex(text: &str) -> Option<u32> {
    let t = text.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    if !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match t.len() {
        6 => u32::from_str_radix(t, 16).ok(),
        3 => {
            let v = u32::from_str_radix(t, 16).ok()?;
            let (r, g, b) = ((v >> 8) & 0xF, (v >> 4) & 0xF, v & 0xF);
            Some(((r * 0x11) << 16) | ((g * 0x11) << 8) | (b * 0x11))
        }
        _ => None,
    }
}

/// `#RRGGBB`, upper case.
pub fn hex_text(rgb: u32) -> String {
    format!("#{:06X}", rgb & 0xFF_FFFF)
}

/// What a colour entry holds: its `rgba` parts, else its `hex`, else its gradient's stops.
fn read_swatch(entry: &Value) -> Option<Swatch> {
    if let Some(c) = get(entry, "rgba") {
        return parts(c).map(Swatch::new);
    }
    if let Some(hex) = get(entry, "hex") {
        // a hexadecimal colour that doesn't read is black
        return Some(Swatch::new(hex.as_str().and_then(parse_hex).map_or(Rgba::BLACK, Rgba::from_rgb_hex)));
    }
    let g = get(entry, "gradient")?;
    let stops = gradient::read_stops(g);
    if !stops.is_empty() {
        return Some(Swatch::of_gradient(stops));
    }
    // a gradient of another form: its first colour stands for it
    first_parts(g).map(Swatch::new)
}

/// A colour from `{"r", "g", "b", "a"}` (parts 0..1, alpha 1 when missing).
fn parts(c: &Value) -> Option<Rgba> {
    let part = |k: &str| get(c, k).and_then(number);
    let (r, g, b) = (part("r")?, part("g")?, part("b")?);
    let a = part("a").unwrap_or(1.0);
    Some(Rgba::new(r as f32, g as f32, b as f32, a as f32).clamped())
}

/// The first colour of parts anywhere in `v`, depth first.
fn first_parts(v: &Value) -> Option<Rgba> {
    match v {
        Value::Object(m) => parts(v).or_else(|| m.values().find_map(first_parts)),
        Value::Array(a) => a.iter().find_map(first_parts),
        _ => None,
    }
}

/// A palette from its file's JSON; `None` if it isn't a palette at all.
pub fn read(v: &Value) -> Option<Palette> {
    let obj = v.as_object()?;
    let colours = get(v, "colors")?.as_array()?;
    let capacity =
        i64_at(v, "capacity").and_then(|c| usize::try_from(c).ok()).filter(|c| *c > 0).unwrap_or(CAPACITY).min(1000);
    let mut slots: Vec<Option<Swatch>> = colours
        .iter()
        .take(capacity)
        .map(|entry| {
            let swatch = read_swatch(entry)?;
            let hex = swatch.rgb_hex();
            Some(Swatch { read: Some((entry.clone(), hex)), ..swatch })
        })
        .collect();
    while slots.last().is_some_and(Option::is_none) {
        slots.pop();
    }
    let known = |k: &str| matches!(k, "v" | "id" | "name" | "capacity" | "colors");
    Some(Palette {
        id: str_at(v, "id").unwrap_or_default().to_owned(),
        name: str_at(v, "name").unwrap_or_default().to_owned(),
        capacity,
        slots,
        extra: obj.iter().filter(|(k, _)| !known(k)).map(|(k, v)| (k.clone(), v.clone())).collect(),
    })
}

/// A part as the file writes it: at most six decimals, whole numbers without a fraction.
fn part(x: f32) -> Value {
    let x = f64::from(x.clamp(0.0, 1.0));
    let rounded = (x * 1_000_000.0).round() / 1_000_000.0;
    if rounded.fract() == 0.0 { json!(rounded as i64) } else { json!(rounded) }
}

/// A slot's entry: the one read if its colour is unchanged, else the colour's `rgba` form or the
/// gradient's stops; an empty slot between colours is null.
fn write_entry(slot: Option<&Swatch>) -> Value {
    match slot {
        Some(Swatch { read: Some((entry, hex)), colour, .. }) if *hex == colour.rgb_hex() => entry.clone(),
        Some(s) if s.is_gradient() => json!({"rgba": Value::Null, "gradient": gradient::stops_json(&s.stops)}),
        Some(s) => json!({
            "rgba": {"r": part(s.colour.r), "g": part(s.colour.g), "b": part(s.colour.b), "a": part(s.colour.a)},
            "gradient": Value::Null,
        }),
        None => Value::Null,
    }
}

/// A palette's file JSON.
pub fn write(p: &Palette) -> Value {
    let mut m = Map::new();
    m.insert("v".into(), json!(VERSION));
    m.insert("id".into(), json!(p.id));
    m.insert("name".into(), json!(p.name));
    m.insert("capacity".into(), json!(p.capacity));
    m.insert("colors".into(), Value::Array(p.slots.iter().map(|s| write_entry(s.as_ref())).collect()));
    for (k, v) in &p.extra {
        m.entry(k.clone()).or_insert_with(|| v.clone());
    }
    Value::Object(m)
}

/// The library document: the palettes' ids in order, the current one's, and keys kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibraryFile {
    pub palettes: Vec<String>,
    pub current: Option<String>,
    pub extra: Map<String, Value>,
}

pub fn read_library(v: &Value) -> Option<LibraryFile> {
    let obj = v.as_object()?;
    let known = |k: &str| matches!(k, "v" | "currentPalette" | "palettes");
    Some(LibraryFile {
        palettes: array_at(v, "palettes").iter().filter_map(|p| p.as_str().map(str::to_owned)).collect(),
        current: str_at(v, "currentPalette").map(str::to_owned),
        extra: obj.iter().filter(|(k, _)| !known(k)).map(|(k, v)| (k.clone(), v.clone())).collect(),
    })
}

pub fn write_library(l: &LibraryFile) -> Value {
    let mut m = Map::new();
    m.insert("v".into(), json!(VERSION));
    m.insert("currentPalette".into(), l.current.as_ref().map_or(Value::Null, |c| json!(c)));
    m.insert("palettes".into(), json!(l.palettes));
    for (k, v) in &l.extra {
        m.entry(k.clone()).or_insert_with(|| v.clone());
    }
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_from_either_form_and_written_as_parts() {
        let v = json!({
            "v": 1, "id": "p", "name": "Mine", "capacity": 30,
            "colors": [
                {"hex": "#FF8000"},
                {"rgba": {"r": 0, "g": 0.5, "b": 1, "a": 1}, "gradient": null},
                {"rgba": null, "gradient": null},
                {"rgba": {"r": 1, "g": 1, "b": 1}}
            ]
        });
        let p = read(&v).unwrap();
        assert_eq!((p.id.as_str(), p.name.as_str(), p.capacity), ("p", "Mine", 30));
        assert_eq!(p.slot_colours()[..4], [Some(0xFF8000), Some(0x0080FF), None, Some(0xFFFFFF)]);
        assert_eq!(p.slot_colours().len(), 30);
        // unchanged entries go back as read; a changed one in the rgba form
        let mut q = p.clone();
        q.set(0, Rgba::from_rgb_hex(0x000000));
        let w = write(&q);
        assert_eq!(w["colors"][0], json!({"rgba": {"r": 0, "g": 0, "b": 0, "a": 1}, "gradient": null}));
        assert_eq!(w["colors"][1], v["colors"][1]);
        assert_eq!(w["colors"][2], Value::Null);
        assert_eq!(read(&w).unwrap().slot_colours(), q.slot_colours());
    }

    #[test]
    fn reading_is_lenient_and_keeps_unknown_keys() {
        assert!(read(&json!([1, 2])).is_none());
        assert!(read(&json!({"name": "x"})).is_none());
        let p = read(&json!({"colors": [{"hex": "nope"}, {"hex": "abc"}, 7], "tag": {"a": 1}})).unwrap();
        assert_eq!((p.capacity, p.name.as_str()), (CAPACITY, ""));
        assert_eq!(p.slot_colours()[..3], [Some(0x000000), Some(0xAABBCC), None]);
        let w = write(&p);
        assert_eq!(w["tag"], json!({"a": 1}));
        assert_eq!(w["v"], json!(1));
        // more colours than room: the first ones kept
        let many: Vec<Value> = (0..40).map(|i| json!({"hex": format!("#0000{i:02X}")})).collect();
        let p = read(&json!({"capacity": 30, "colors": many})).unwrap();
        assert_eq!(p.slots.len(), 30);
        // a gradient entry goes back untouched while unchanged, shown by its first colour
        let g = json!({"rgba": null, "gradient": {"stops": [{"c": {"r": 0, "g": 0, "b": 1}, "l": 0}]}});
        let p = read(&json!({"colors": [g.clone(), {"rgba": null, "gradient": null}]})).unwrap();
        assert_eq!(p.slot_colours()[..2], [Some(0x0000FF), None]);
        assert_eq!(write(&p)["colors"][0], g);
    }

    #[test]
    fn slots_set_clear_and_take_recent_colours_to_the_front() {
        let mut p = Palette::new("r", "Recent");
        assert!(p.set(4, Rgba::WHITE));
        assert!(!p.set(4, Rgba::WHITE));
        assert!(!p.set(30, Rgba::WHITE));
        assert_eq!(p.slots.len(), 5);
        assert!(p.clear(4));
        assert!(p.slots.is_empty());
        for c in [0xFF0000, 0x00FF00, 0x0000FF, 0xFF0000] {
            p.push_front(Swatch::new(Rgba::from_rgb_hex(c)));
        }
        assert_eq!(p.colours().iter().map(|c| c.rgb_hex()).collect::<Vec<_>>(), [0xFF0000, 0x0000FF, 0x00FF00]);
        for i in 0..40 {
            p.push_front(Swatch::new(Rgba::from_rgb_hex(i)));
        }
        assert_eq!(p.slots.len(), CAPACITY);
        assert_eq!(p.colour(0).map(Rgba::rgb_hex), Some(39));
    }

    #[test]
    fn inserting_moves_colours_along_to_the_next_gap_and_moving_reorders() {
        let hex = |p: &Palette| p.slot_colours().into_iter().take(6).collect::<Vec<_>>();
        let mut p = Palette::with_colours("p", "P", &[1, 2, 3]);
        p.clear(1);
        p.slots.push(Some(Swatch::new(Rgba::from_rgb_hex(4))));
        // 1, _, 3, 4: inserting at 0 fills the gap after it
        p.insert(0, Rgba::from_rgb_hex(9));
        assert_eq!(hex(&p), [Some(9), Some(1), Some(3), Some(4), None, None]);
        // past the end: padded with empty slots
        p.insert(5, Rgba::from_rgb_hex(7));
        assert_eq!(hex(&p), [Some(9), Some(1), Some(3), Some(4), None, Some(7)]);
        // a full palette drops its last colour
        let mut full = Palette::with_colours("f", "F", &(0..30).collect::<Vec<_>>());
        full.insert(0, Rgba::from_rgb_hex(0xFF));
        assert_eq!((full.colour(0).map(Rgba::rgb_hex), full.colour(29).map(Rgba::rgb_hex)), (Some(0xFF), Some(28)));
        // moving: 9 to slot 3
        assert!(p.move_slot(0, 3));
        assert_eq!(hex(&p), [None, Some(1), Some(3), Some(9), Some(4), Some(7)]);
        assert!(!p.move_slot(0, 2));
    }

    fn stops(parts: &[(u32, f32)]) -> Vec<Stop> {
        parts.iter().map(|&(c, at)| Stop { colour: Rgba::from_rgb_hex(c), at }).collect()
    }

    #[test]
    fn gradients_are_kept_as_their_stops_read_written_and_moved() {
        let entry = json!({"rgba": null, "gradient": {"v": 1, "c": [
            {"v": 1, "c": {"r": 1, "g": 0, "b": 0, "a": 1}, "l": 0},
            {"v": 1, "c": {"r": 0, "g": 0, "b": 1, "a": 0.5}, "l": 0.75}]}});
        let p = read(&json!({"colors": [{"hex": "#00FF00"}, entry.clone()]})).unwrap();
        let g = p.swatch(1).unwrap();
        assert!(g.is_gradient() && !p.swatch(0).unwrap().is_gradient());
        assert_eq!(g.stops().len(), 2);
        assert_eq!((g.stops()[1].at, g.stops()[1].colour.a), (0.75, 0.5));
        // the slot's colour is the first stop's; the slots' stops line up with the slots
        assert_eq!(p.slot_colours()[..2], [Some(0x00FF00), Some(0xFF0000)]);
        let all = p.slot_stops();
        assert_eq!((all.len(), all[0].len(), all[1].len(), all[2].len()), (CAPACITY, 0, 2, 0));
        // unchanged: written back as read
        assert_eq!(write(&p)["colors"][1], entry);
        // a new gradient put in: its stops alone, the colour null
        let mut q = Palette::new("q", "Q");
        assert!(q.put(3, Swatch::of_gradient(stops(&[(0xFFFFFF, 0.0), (0x000000, 1.0)]))));
        assert!(!q.put(3, Swatch::of_gradient(stops(&[(0xFFFFFF, 0.0), (0x000000, 1.0)]))));
        let w = write(&q);
        assert_eq!(w["colors"][3]["rgba"], Value::Null);
        assert_eq!(w["colors"][3]["gradient"]["c"][1]["l"], json!(1));
        assert_eq!(w["colors"][3]["gradient"]["c"][0]["v"], json!(1));
        let back = read(&w).unwrap();
        assert_eq!(back.swatch(3).map(|s| s.stops().to_vec()), q.swatch(3).map(|s| s.stops().to_vec()));
        // a gradient moved keeps its stops
        assert!(q.move_slot(3, 0));
        assert_eq!(q.swatch(0).map(|s| s.stops().len()), Some(2));
        // a colour over it replaces it
        assert!(q.set(0, Rgba::WHITE));
        assert!(!q.swatch(0).unwrap().is_gradient());
        // a gradient with no stops it can read: by its first colour, as before
        let odd = read(&json!({"colors": [{"rgba": null, "gradient": {"x": [{"r": 0, "g": 1, "b": 0}]}}]})).unwrap();
        assert_eq!(
            (odd.colour(0).map(Rgba::rgb_hex), odd.swatch(0).map(Swatch::is_gradient)),
            (Some(0x00FF00), Some(false))
        );
    }

    #[test]
    fn the_recent_colours_take_out_what_matches_first_a_colour_matching_any_gradient() {
        let red = Swatch::new(Rgba::from_rgb_hex(0xFF0000));
        // 8 bits a part, cut: 0.999 and 0.9985 both 254; alpha counts
        let a = Swatch::new(Rgba::new(0.999, 0.0, 0.0, 1.0));
        let b = Swatch::new(Rgba::new(0.9985, 0.0, 0.0, 1.0));
        assert!(a.matches(&b) && !a.matches(&red));
        assert!(!red.matches(&Swatch::new(Rgba::new(1.0, 0.0, 0.0, 0.5))));
        // gradients: as many stops, alike colours, the very same places
        let g = Swatch::of_gradient(stops(&[(0xFF0000, 0.0), (0x0000FF, 1.0)]));
        assert!(g.matches(&Swatch::of_gradient(stops(&[(0xFF0000, 0.0), (0x0000FF, 1.0)]))));
        assert!(!g.matches(&Swatch::of_gradient(stops(&[(0xFF0000, 0.0), (0x0000FF, 0.9)]))));
        assert!(!g.matches(&Swatch::of_gradient(stops(&[(0xFF0000, 0.0), (0x0000FE, 1.0)]))));
        assert!(!g.matches(&Swatch::of_gradient(stops(&[(0xFF0000, 0.0), (0x0000FF, 1.0), (0, 1.0)]))));
        // a colour against a gradient: always (the reference's comparison)
        assert!(g.matches(&red) && red.matches(&g));
        // so a gradient put first takes out the newest colour, and a colour the newest gradient
        let mut p = Palette::new("r", "Recent");
        for c in [0x0000FF, 0x00FF00] {
            p.push_front(Swatch::new(Rgba::from_rgb_hex(c)));
        }
        p.push_front(g.clone());
        assert_eq!(p.swatches().len(), 2);
        assert!(p.swatch(0).unwrap().is_gradient());
        assert_eq!(p.colour(1).map(Rgba::rgb_hex), Some(0x0000FF));
        p.push_front(red.clone());
        assert_eq!(p.slot_colours()[..2], [Some(0xFF0000), Some(0x0000FF)]);
        assert!(p.swatches().iter().all(|s| !s.is_gradient()));
    }

    #[test]
    fn hex_text_parses_leniently() {
        assert_eq!(parse_hex("#00ff7F"), Some(0x00FF7F));
        assert_eq!(parse_hex(" 123456 "), Some(0x123456));
        assert_eq!(parse_hex("#fff"), Some(0xFFFFFF));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("#12345G"), None);
        assert_eq!(parse_hex("+12345"), None);
        assert_eq!(parse_hex(""), None);
        assert_eq!(hex_text(0x0A0B0C), "#0A0B0C");
    }

    #[test]
    fn the_library_keeps_order_current_and_unknown_keys() {
        let v = json!({"v": 1, "currentPalette": "b", "palettes": ["a", "b", 3], "more": true});
        let l = read_library(&v).unwrap();
        assert_eq!(l.palettes, ["a", "b"]);
        assert_eq!(l.current.as_deref(), Some("b"));
        let w = write_library(&l);
        assert_eq!(w["more"], json!(true));
        assert_eq!(read_library(&w).unwrap(), l);
        assert!(read_library(&json!("x")).is_none());
    }
}
