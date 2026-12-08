//! Reading the descriptors PSDs keep structured data in (a class and its keyed items, each a number,
//! text, an enumeration, a list or another descriptor…).

use super::{Cursor, PsdError, damaged};

/// One value of a descriptor.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Object(Descriptor),
    List(Vec<Value>),
    Double(f64),
    /// A unit (`#Pxl`, `#Prc`, `#Ang`, `#Pnt`…) and its number.
    Unit([u8; 4], f64),
    Text(String),
    /// An enumeration's type and value.
    Enum(String, String),
    Long(i32),
    Large(i64),
    Bool(bool),
    Class(String),
    /// Raw bytes (`tdta`, an alias, a path).
    Data(Vec<u8>),
    /// A list of numbers in one unit.
    Units([u8; 4], Vec<f64>),
    /// A reference (not looked into).
    Reference,
}

/// A descriptor: its class and items, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Descriptor {
    pub name: String,
    pub class: String,
    pub items: Vec<(String, Value)>,
}

impl Descriptor {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.items.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// The number at `key` (a double, a unit's number, a long or a large one).
    pub fn number(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(Value::number)
    }

    pub fn object(&self, key: &str) -> Option<&Descriptor> {
        match self.get(key)? {
            Value::Object(d) => Some(d),
            _ => None,
        }
    }

    pub fn list(&self, key: &str) -> Option<&[Value]> {
        match self.get(key)? {
            Value::List(l) => Some(l),
            _ => None,
        }
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }

    pub fn bool(&self, key: &str) -> Option<bool> {
        match self.get(key)? {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The value of the enumeration at `key`.
    pub fn enumerated(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Enum(_, v) => Some(v),
            _ => None,
        }
    }

    pub fn data(&self, key: &str) -> Option<&[u8]> {
        match self.get(key)? {
            Value::Data(d) => Some(d),
            _ => None,
        }
    }
}

impl Value {
    pub fn number(&self) -> Option<f64> {
        match *self {
            Value::Double(v) | Value::Unit(_, v) => Some(v),
            Value::Long(v) => Some(f64::from(v)),
            Value::Large(v) => Some(v as f64),
            _ => None,
        }
    }

    pub fn object(&self) -> Option<&Descriptor> {
        match self {
            Value::Object(d) => Some(d),
            _ => None,
        }
    }
}

/// How deep descriptors may nest.
const MOST_DEPTH: usize = 64;

/// A descriptor kept after a version number (16): the number checked, the descriptor read.
pub fn versioned(bytes: &[u8]) -> Result<Descriptor, PsdError> {
    let mut c = Cursor::new(bytes);
    if c.u32()? != 16 {
        return Err(damaged("a descriptor of another version"));
    }
    descriptor(&mut c, 0)
}

/// A descriptor from `c` (no version before it).
pub(crate) fn descriptor(c: &mut Cursor<'_>, depth: usize) -> Result<Descriptor, PsdError> {
    if depth > MOST_DEPTH {
        return Err(damaged("descriptors nest too deep"));
    }
    let name = c.unicode()?;
    let class = id(c)?;
    let n = c.u32()? as usize;
    let mut items = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        let k = id(c)?;
        let v = value(c, depth)?;
        items.push((k, v));
    }
    Ok(Descriptor { name, class, items })
}

/// A key or class id: a length then its bytes, or with length 0 four bytes.
fn id(c: &mut Cursor<'_>) -> Result<String, PsdError> {
    let n = c.u32()? as usize;
    let bytes = c.take(if n == 0 { 4 } else { n })?;
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

fn value(c: &mut Cursor<'_>, depth: usize) -> Result<Value, PsdError> {
    let kind = c.key()?;
    Ok(match &kind {
        b"Objc" | b"GlbO" => Value::Object(descriptor(c, depth + 1)?),
        b"VlLs" => {
            let n = c.u32()? as usize;
            let mut l = Vec::with_capacity(n.min(4096));
            for _ in 0..n {
                l.push(value(c, depth + 1)?);
            }
            Value::List(l)
        }
        b"doub" => Value::Double(c.f64()?),
        b"UntF" => {
            let unit = c.key()?;
            Value::Unit(unit, c.f64()?)
        }
        b"UnFl" => {
            let unit = c.key()?;
            let n = c.u32()? as usize;
            let mut l = Vec::with_capacity(n.min(4096));
            for _ in 0..n {
                l.push(c.f64()?);
            }
            Value::Units(unit, l)
        }
        b"TEXT" => Value::Text(c.unicode()?),
        b"enum" => {
            let t = id(c)?;
            Value::Enum(t, id(c)?)
        }
        b"long" => Value::Long(c.i32()?),
        b"comp" => Value::Large(c.u64()? as i64),
        b"bool" => Value::Bool(c.u8()? != 0),
        b"type" | b"GlbC" => {
            let _ = c.unicode()?;
            Value::Class(id(c)?)
        }
        b"alis" | b"tdta" | b"Pth " => {
            let n = c.u32()? as usize;
            Value::Data(c.take(n)?.to_vec())
        }
        b"ObAr" => {
            // an array of objects: a version, then a descriptor whose items are number lists
            let _ = c.u32()?;
            Value::Object(descriptor(c, depth + 1)?)
        }
        b"obj " => {
            let n = c.u32()? as usize;
            for _ in 0..n {
                reference_item(c)?;
            }
            Value::Reference
        }
        _ => return Err(damaged("a descriptor value of an unknown kind")),
    })
}

/// Steps over one item of a reference.
fn reference_item(c: &mut Cursor<'_>) -> Result<(), PsdError> {
    let kind = c.key()?;
    match &kind {
        b"prop" => {
            c.unicode()?;
            id(c)?;
            id(c)?;
        }
        b"Clss" => {
            c.unicode()?;
            id(c)?;
        }
        b"Enmr" => {
            c.unicode()?;
            id(c)?;
            id(c)?;
            id(c)?;
        }
        b"rele" => {
            c.unicode()?;
            id(c)?;
            c.u32()?;
        }
        b"Idnt" | b"indx" => {
            c.u32()?;
        }
        b"name" => {
            c.unicode()?;
            id(c)?;
            c.unicode()?;
        }
        _ => return Err(damaged("a reference of an unknown kind")),
    }
    Ok(())
}
