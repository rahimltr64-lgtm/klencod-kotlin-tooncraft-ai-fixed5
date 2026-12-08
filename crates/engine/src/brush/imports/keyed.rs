//! Binary property lists (`bplist00`) and the keyed archives kept in them (an object graph:
//! `$objects`, `$top`), read only: what a `.brush` file's settings and a `.brushset` file's list
//! are kept as. Every read is bounds-checked, nesting is limited and so is the work a list may
//! ask for (a list whose objects refer to each other many times over is refused, never followed
//! for ever).

/// A property list value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Data(Vec<u8>),
    String(String),
    /// A reference to another object of a keyed archive.
    Uid(u64),
    Array(Vec<Value>),
    /// Keys in the order they were read.
    Dict(Vec<(String, Value)>),
}

impl Value {
    /// The value of `key`, if this is a dictionary that has it.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Dict(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_real(&self) -> Option<f64> {
        match self {
            Value::Real(r) => Some(*r),
            Value::Int(i) => Some(*i as f64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            Value::Int(i) => Some(*i != 0),
            _ => None,
        }
    }

    pub fn as_uid(&self) -> Option<u64> {
        match self {
            Value::Uid(u) => Some(*u),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }
}

/// The deepest nesting followed.
const MOST_DEPTH: usize = 48;
/// The most objects a list may say it has.
const MOST_OBJECTS: u64 = 4_000_000;
/// The most objects read in all (each object read again for every place it is referred to from).
const MOST_READS: usize = 2_000_000;

/// Reads a binary property list; none if it isn't one or is damaged.
pub fn read(bytes: &[u8]) -> Option<Value> {
    if bytes.get(..8)? != b"bplist00" {
        return None;
    }
    let trailer = bytes.get(bytes.len().checked_sub(32)?..)?;
    let offset_size = usize::from(*trailer.get(6)?);
    let ref_size = usize::from(*trailer.get(7)?);
    let count = be(trailer.get(8..16)?)?;
    let top = be(trailer.get(16..24)?)?;
    let table = usize::try_from(be(trailer.get(24..32)?)?).ok()?;
    if !(1..=8).contains(&offset_size) || !(1..=8).contains(&ref_size) || count > MOST_OBJECTS || top >= count {
        return None;
    }
    let reader = Reader { bytes, offset_size, ref_size, count, table, reads: std::cell::Cell::new(0) };
    reader.object(top, 0)
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset_size: usize,
    ref_size: usize,
    count: u64,
    table: usize,
    reads: std::cell::Cell<usize>,
}

impl Reader<'_> {
    fn offset_of(&self, object: u64) -> Option<usize> {
        if object >= self.count {
            return None;
        }
        let at = self.table.checked_add(usize::try_from(object).ok()?.checked_mul(self.offset_size)?)?;
        usize::try_from(be(self.bytes.get(at..at.checked_add(self.offset_size)?)?)?).ok()
    }

    /// The bytes from `at` for `len`.
    fn span(&self, at: usize, len: usize) -> Option<&[u8]> {
        self.bytes.get(at..at.checked_add(len)?)
    }

    /// The length a marker whose low nibble is `low` (at `at`) gives, and where its content starts.
    fn length(&self, at: usize, low: u8) -> Option<(usize, usize)> {
        let next = at.checked_add(1)?;
        if low != 0x0F {
            return Some((usize::from(low), next));
        }
        let marker = *self.bytes.get(next)?;
        if marker >> 4 != 0x1 {
            return None;
        }
        let size = 1usize.checked_shl(u32::from(marker & 0x0F))?;
        let start = next.checked_add(1)?;
        let len = usize::try_from(be(self.span(start, size)?)?).ok()?;
        Some((len, start.checked_add(size)?))
    }

    fn reference(&self, at: usize, i: usize) -> Option<u64> {
        be(self.span(at.checked_add(i.checked_mul(self.ref_size)?)?, self.ref_size)?)
    }

    fn object(&self, object: u64, depth: usize) -> Option<Value> {
        let reads = self.reads.get().checked_add(1)?;
        if depth > MOST_DEPTH || reads > MOST_READS {
            return None;
        }
        self.reads.set(reads);
        let at = self.offset_of(object)?;
        let marker = *self.bytes.get(at)?;
        let (kind, low) = (marker >> 4, marker & 0x0F);
        let body = at.checked_add(1)?;
        Some(match kind {
            0x0 => match low {
                0x8 => Value::Bool(false),
                0x9 => Value::Bool(true),
                _ => Value::Null,
            },
            0x1 => {
                let size = 1usize.checked_shl(u32::from(low))?;
                let v = be(self.span(body, size)?)?;
                // eight-byte integers are signed, shorter ones not
                Value::Int(if size == 8 { v as i64 } else { i64::try_from(v).ok()? })
            }
            0x2 => match low {
                2 => Value::Real(f64::from(f32::from_be_bytes(self.span(body, 4)?.try_into().ok()?))),
                3 => Value::Real(f64::from_be_bytes(self.span(body, 8)?.try_into().ok()?)),
                _ => return None,
            },
            // a date: kept as its seconds
            0x3 => Value::Real(f64::from_be_bytes(self.span(body, 8)?.try_into().ok()?)),
            0x4 => {
                let (len, start) = self.length(at, low)?;
                Value::Data(self.span(start, len)?.to_vec())
            }
            0x5 => {
                let (len, start) = self.length(at, low)?;
                Value::String(self.span(start, len)?.iter().map(|&b| char::from(b)).collect())
            }
            0x6 => {
                let (len, start) = self.length(at, low)?;
                let raw = self.span(start, len.checked_mul(2)?)?;
                let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
                Value::String(String::from_utf16_lossy(&units))
            }
            0x8 => Value::Uid(be(self.span(body, usize::from(low).checked_add(1)?)?)?),
            0xA => {
                let (len, start) = self.length(at, low)?;
                let mut items = Vec::with_capacity(len.min(4096));
                for i in 0..len {
                    items.push(self.object(self.reference(start, i)?, depth + 1)?);
                }
                Value::Array(items)
            }
            0xD => {
                let (len, start) = self.length(at, low)?;
                let values = start.checked_add(len.checked_mul(self.ref_size)?)?;
                let mut entries = Vec::with_capacity(len.min(4096));
                for i in 0..len {
                    let Value::String(key) = self.object(self.reference(start, i)?, depth + 1)? else { return None };
                    entries.push((key, self.object(self.reference(values, i)?, depth + 1)?));
                }
                Value::Dict(entries)
            }
            _ => return None,
        })
    }
}

/// A big-endian unsigned integer of one to eight bytes.
fn be(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() || bytes.len() > 8 {
        return None;
    }
    Some(bytes.iter().fold(0u64, |acc, &b| (acc << 8) | u64::from(b)))
}

/// A keyed archive: its objects and which is the root.
pub struct Archive {
    objects: Vec<Value>,
    root: u64,
}

/// An object of an archive: its fields.
#[derive(Clone, Copy)]
pub struct Object<'a> {
    archive: &'a Archive,
    fields: &'a Value,
}

impl Archive {
    /// The archive in `bytes`, if it is one.
    pub fn read(bytes: &[u8]) -> Option<Archive> {
        let top = read(bytes)?;
        let root = top.get("$top")?.get("root")?.as_uid()?;
        let Value::Dict(entries) = top else { return None };
        let objects = entries.into_iter().find(|(k, _)| k == "$objects").map(|(_, v)| v)?;
        let Value::Array(objects) = objects else { return None };
        Some(Archive { objects, root })
    }

    /// The archive's root object.
    pub fn root(&self) -> Option<Object<'_>> {
        self.object(self.root)
    }

    fn object(&self, uid: u64) -> Option<Object<'_>> {
        let fields = self.objects.get(usize::try_from(uid).ok()?)?;
        matches!(fields, Value::Dict(_)).then_some(Object { archive: self, fields })
    }

    /// The value at `uid` (`$null` reads as none).
    fn value(&self, uid: u64) -> Option<&Value> {
        match self.objects.get(usize::try_from(uid).ok()?)? {
            Value::String(s) if s == "$null" => None,
            v => Some(v),
        }
    }
}

impl<'a> Object<'a> {
    /// The raw value of `key`, a reference followed once.
    pub fn raw(&self, key: &str) -> Option<&'a Value> {
        match self.fields.get(key)? {
            Value::Uid(u) => self.archive.value(*u),
            v => Some(v),
        }
    }

    /// The object `key` refers to.
    pub fn object(&self, key: &str) -> Option<Object<'a>> {
        self.archive.object(self.fields.get(key)?.as_uid()?)
    }

    pub fn real(&self, key: &str) -> Option<f64> {
        self.raw(key)?.as_real().filter(|v| v.is_finite())
    }

    pub fn bool(&self, key: &str) -> Option<bool> {
        self.raw(key)?.as_bool()
    }

    /// A string: inline, or a string object.
    pub fn string(&self, key: &str) -> Option<String> {
        match self.raw(key)? {
            Value::String(s) => Some(s.clone()),
            Value::Dict(_) => self.object(key)?.fields.get("NS.string")?.as_str().map(str::to_owned),
            _ => None,
        }
    }

    /// The values of the array `key` refers to, references followed once.
    pub fn values(&self, key: &str) -> Vec<&'a Value> {
        let Some(list) = self.object(key).and_then(|o| o.fields.get("NS.objects")?.as_array()) else {
            return Vec::new();
        };
        list.iter()
            .filter_map(|v| match v {
                Value::Uid(u) => self.archive.value(*u),
                v => Some(v),
            })
            .collect()
    }
}

/// Writing, for tests (here and in the crates above): a binary property list of `value`, and a
/// keyed archive's.
#[doc(hidden)]
pub mod write {
    use super::Value;

    /// `value` as a binary property list.
    pub fn plist(value: &Value) -> Vec<u8> {
        let mut objects: Vec<Vec<u8>> = Vec::new();
        flatten(value, &mut objects);
        let mut out = b"bplist00".to_vec();
        let mut offsets = Vec::new();
        for o in &objects {
            offsets.push(out.len() as u64);
            out.extend_from_slice(o);
        }
        let table = out.len() as u64;
        for o in offsets {
            out.extend_from_slice(&(o as u32).to_be_bytes());
        }
        out.extend_from_slice(&[0; 6]);
        out.push(4);
        out.push(4);
        out.extend_from_slice(&(objects.len() as u64).to_be_bytes());
        out.extend_from_slice(&0u64.to_be_bytes());
        out.extend_from_slice(&table.to_be_bytes());
        out
    }

    fn sized(out: &mut Vec<u8>, kind: u8, len: usize) {
        if len < 15 {
            out.push(kind << 4 | len as u8);
        } else {
            out.push(kind << 4 | 0x0F);
            out.push(0x12);
            out.extend_from_slice(&(len as u32).to_be_bytes());
        }
    }

    /// Adds `v` (and what it holds) to `objects`; its index.
    fn flatten(v: &Value, objects: &mut Vec<Vec<u8>>) -> u32 {
        let at = objects.len();
        objects.push(Vec::new());
        let mut out = Vec::new();
        match v {
            Value::Null => out.push(0x00),
            Value::Bool(b) => out.push(if *b { 0x09 } else { 0x08 }),
            Value::Int(i) => {
                out.push(0x13);
                out.extend_from_slice(&i.to_be_bytes());
            }
            Value::Real(r) => {
                out.push(0x23);
                out.extend_from_slice(&r.to_be_bytes());
            }
            Value::Data(d) => {
                sized(&mut out, 0x4, d.len());
                out.extend_from_slice(d);
            }
            Value::String(s) => {
                sized(&mut out, 0x5, s.len());
                out.extend_from_slice(s.as_bytes());
            }
            Value::Uid(u) => {
                out.push(0x83);
                out.extend_from_slice(&(*u as u32).to_be_bytes());
            }
            Value::Array(items) => {
                let refs: Vec<u32> = items.iter().map(|i| flatten(i, objects)).collect();
                sized(&mut out, 0xA, refs.len());
                for r in refs {
                    out.extend_from_slice(&r.to_be_bytes());
                }
            }
            Value::Dict(entries) => {
                let keys: Vec<u32> = entries.iter().map(|(k, _)| flatten(&Value::String(k.clone()), objects)).collect();
                let values: Vec<u32> = entries.iter().map(|(_, v)| flatten(v, objects)).collect();
                sized(&mut out, 0xD, keys.len());
                for r in keys.into_iter().chain(values) {
                    out.extend_from_slice(&r.to_be_bytes());
                }
            }
        }
        if let Some(slot) = objects.get_mut(at) {
            *slot = out;
        }
        at as u32
    }

    /// A keyed archive whose root holds `fields` (numbers, switches and strings inline; a string
    /// value as a string object; the curves as arrays of point strings).
    pub fn archive(fields: &[(&str, Value)]) -> Vec<u8> {
        let mut objects = vec![Value::String("$null".into())];
        let mut root = Vec::new();
        for (k, v) in fields {
            let v = match v {
                Value::String(_) => {
                    objects.push(v.clone());
                    Value::Uid((objects.len() - 1) as u64)
                }
                Value::Array(points) => {
                    let mut refs = Vec::new();
                    for p in points {
                        objects.push(p.clone());
                        refs.push(Value::Uid((objects.len() - 1) as u64));
                    }
                    objects.push(Value::Dict(vec![("NS.objects".into(), Value::Array(refs))]));
                    let list = (objects.len() - 1) as u64;
                    objects.push(Value::Dict(vec![("points".into(), Value::Uid(list))]));
                    Value::Uid((objects.len() - 1) as u64)
                }
                v => v.clone(),
            };
            root.push(((*k).to_owned(), v));
        }
        objects.push(Value::Dict(root));
        let root_at = (objects.len() - 1) as u64;
        let top = Value::Dict(vec![
            ("$archiver".into(), Value::String("NSKeyedArchiver".into())),
            ("$objects".into(), Value::Array(objects)),
            ("$top".into(), Value::Dict(vec![("root".into(), Value::Uid(root_at))])),
            ("$version".into(), Value::Int(100_000)),
        ]);
        plist(&top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_reads_back_and_an_archives_root_its_fields() {
        let v = Value::Dict(vec![
            ("name".into(), Value::String("Chalky".into())),
            ("n".into(), Value::Int(7)),
            ("r".into(), Value::Real(0.25)),
            ("b".into(), Value::Bool(true)),
            ("a".into(), Value::Array(vec![Value::Int(1), Value::String("x".repeat(40))])),
        ]);
        assert_eq!(read(&write::plist(&v)), Some(v));
        let a = write::archive(&[
            ("plotSpacing", Value::Real(0.1)),
            ("name", Value::String("Ink".into())),
            ("shapeRandomise", Value::Bool(true)),
            ("curve", Value::Array(vec![Value::String("{0, 0}".into()), Value::String("{1, 1}".into())])),
        ]);
        let archive = Archive::read(&a).unwrap();
        let root = archive.root().unwrap();
        assert_eq!(root.real("plotSpacing"), Some(0.1));
        assert_eq!(root.string("name").as_deref(), Some("Ink"));
        assert_eq!(root.bool("shapeRandomise"), Some(true));
        let curve = root.object("curve").unwrap();
        assert_eq!(curve.values("points").len(), 2);
        assert!(root.real("missing").is_none());
    }

    #[test]
    fn damaged_and_self_referring_lists_are_refused_quickly() {
        assert!(read(b"bplist00").is_none());
        assert!(read(&[]).is_none());
        let good = write::plist(&Value::Array(vec![Value::Int(1); 3]));
        for cut in 0..good.len() {
            let _ = read(&good[..cut]);
        }
        // an array whose two items are itself: refused by the nesting
        let list = |levels: u8| {
            let mut out = b"bplist00".to_vec();
            let mut offsets = Vec::new();
            for i in 0..levels {
                offsets.push(out.len() as u8);
                // each level's two items both the next level (or itself, with one level)
                let next = if levels == 1 { 0 } else { i + 1 };
                out.extend_from_slice(&[0xA2, next, next]);
            }
            offsets.push(out.len() as u8);
            out.extend_from_slice(&[0x10, 7]);
            let table = out.len() as u64;
            out.extend_from_slice(&offsets);
            out.extend_from_slice(&[0; 6]);
            out.extend_from_slice(&[1, 1]);
            out.extend_from_slice(&(u64::from(levels) + 1).to_be_bytes());
            out.extend_from_slice(&0u64.to_be_bytes());
            out.extend_from_slice(&table.to_be_bytes());
            out
        };
        assert!(read(&list(1)).is_none());
        // forty levels each naming the next twice: 2^40 reads asked for, refused after the most
        let started = std::time::Instant::now();
        assert!(read(&list(40)).is_none());
        assert!(started.elapsed().as_secs_f32() < 5.0, "{:?}", started.elapsed());
        // a few levels read whole
        assert!(matches!(read(&list(4)), Some(Value::Array(_))));
    }
}
