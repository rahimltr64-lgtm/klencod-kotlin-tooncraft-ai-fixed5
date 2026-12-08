//! Smart objects: a layer placed from a PSD kept inside the file. The layer's records say which
//! file it shows and where its corners lie (`PlLd`, and the same again as a descriptor, `SoLd`);
//! the file itself is kept once among the linked files (`lnk2`).

use super::{Value, classed, descriptor, put32};

/// A smart object's placement.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdPlaced {
    /// The id of the file it shows (see [`PsdLinked`]).
    pub file: String,
    /// The layer's own id.
    pub layer: String,
    /// Its corners on the canvas: top left, top right, bottom right, bottom left, each x then y.
    pub corners: [f32; 8],
    /// The size of the picture it places, pixels.
    pub size: (u32, u32),
}

/// A file kept inside a PSD for its smart objects.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdLinked {
    /// Its id, as the smart objects showing it name it.
    pub id: String,
    /// Its file name.
    pub name: String,
    /// The PSD's bytes.
    pub data: Vec<u8>,
}

/// The warp of a placement that isn't warped: its bounds the placed picture's size from the top
/// left of the box round its corners.
fn warp(p: &PsdPlaced) -> Vec<(&'static str, Value)> {
    let xs = [p.corners[0], p.corners[2], p.corners[4], p.corners[6]];
    let ys = [p.corners[1], p.corners[3], p.corners[5], p.corners[7]];
    let left = xs.into_iter().fold(f32::INFINITY, f32::min);
    let top = ys.into_iter().fold(f32::INFINITY, f32::min);
    let (w, h) = (p.size.0 as f32, p.size.1 as f32);
    let bounds = vec![
        ("Top ", Value::Double(f64::from(top))),
        ("Left", Value::Double(f64::from(left))),
        ("Rght", Value::Double(f64::from(left + w))),
        ("Btom", Value::Double(f64::from(top + h))),
    ];
    vec![
        ("warpStyle", Value::Enum("warpStyle", "warpNone")),
        ("warpValue", Value::Double(0.0)),
        ("warpPerspective", Value::Double(0.0)),
        ("warpPerspectiveOther", Value::Double(0.0)),
        ("warpRotate", Value::Enum("Ornt", "Hrzn")),
        ("bounds", Value::Class("classFloatRect", bounds)),
        ("uOrder", Value::Long(4)),
        ("vOrder", Value::Long(4)),
    ]
}

fn corners(p: &PsdPlaced) -> Value {
    Value::List(p.corners.iter().map(|&c| Value::Double(f64::from(c))).collect())
}

/// A placement's `PlLd` data: its kind, version 3, the file's id, page 1 of 1, anti-aliased, a
/// raster, its corners, and its warp (version 0, then a version-16 descriptor).
pub fn placed_layer(p: &PsdPlaced) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"plcL");
    put32(&mut out, 3);
    pascal(&mut out, &p.file);
    put32(&mut out, 1);
    put32(&mut out, 1);
    put32(&mut out, 16);
    put32(&mut out, 2);
    for c in p.corners {
        out.extend_from_slice(&f64::from(c).to_be_bytes());
    }
    put32(&mut out, 0);
    put32(&mut out, 16);
    out.extend_from_slice(&classed("warp", &warp(p)));
    out
}

/// A placement's `SoLd` data: its kind, version 4, then a version-16 descriptor of the file's and
/// the layer's ids, its page, frames, corners, warp, size and resolution.
pub fn smart_object(p: &PsdPlaced) -> Vec<u8> {
    let time = || Value::Object(vec![("numerator", Value::Long(0)), ("denominator", Value::Long(600))]);
    let (w, h) = p.size;
    let items = vec![
        ("Idnt", Value::Text(p.file.clone())),
        ("placed", Value::Text(p.layer.clone())),
        ("PgNm", Value::Long(1)),
        ("totalPages", Value::Long(1)),
        ("Crop", Value::Long(1)),
        ("frameStep", time()),
        ("duration", time()),
        ("frameCount", Value::Long(1)),
        ("Annt", Value::Long(16)),
        ("Type", Value::Long(2)),
        ("Trnf", corners(p)),
        ("nonAffineTransform", corners(p)),
        ("warp", Value::Class("warp", warp(p))),
        (
            "Sz  ",
            Value::Class("Pnt ", vec![("Wdth", Value::Double(f64::from(w))), ("Hght", Value::Double(f64::from(h)))]),
        ),
        ("Rslt", Value::Unit(b"#Rsl", 72.0)),
        ("comp", Value::Long(-1)),
        ("compInfo", Value::Object(vec![("compID", Value::Long(-1)), ("originalCompID", Value::Long(-1))])),
        (
            "ClMg",
            Value::Class(
                "ClMg",
                vec![(
                    "placedLayerOCIOConversion",
                    Value::Enum("placedLayerOCIOConversion", "placedLayerOCIOConvertEmbedded"),
                )],
            ),
        ),
    ];
    let mut out = Vec::new();
    out.extend_from_slice(b"soLD");
    put32(&mut out, 4);
    put32(&mut out, 16);
    out.extend_from_slice(&descriptor(&items));
    out
}

/// A string with its length byte first (at most 255 bytes), unpadded.
fn pascal(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    let b = b.get(..b.len().min(255)).unwrap_or_default();
    out.push(b.len() as u8);
    out.extend_from_slice(b);
}

/// The linked files' block (`lnk2`) data: each file as embedded data (`liFD`, version 7) with its
/// length first, padded to four bytes: its id, name, kind (`8BPB`) and maker, its bytes, then an
/// empty child id, no modification time and unlocked.
pub fn linked_files(files: &[PsdLinked]) -> Vec<u8> {
    let mut out = Vec::new();
    for f in files {
        let mut e = Vec::new();
        e.extend_from_slice(b"liFD");
        put32(&mut e, 7);
        pascal(&mut e, &f.id);
        super::unicode(&mut e, &f.name, true);
        e.extend_from_slice(b"8BPB");
        e.extend_from_slice(b"8BIM");
        e.extend_from_slice(&(f.data.len() as u64).to_be_bytes());
        // no open parameters
        e.push(0);
        e.extend_from_slice(&f.data);
        super::unicode(&mut e, "", true);
        e.extend_from_slice(&0f64.to_be_bytes());
        e.push(0);
        out.extend_from_slice(&(e.len() as u64).to_be_bytes());
        out.extend_from_slice(&e);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    out
}
