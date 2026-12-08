//! Smart objects: a placed layer's file id and corners (`SoLd`, else `PlLd`), and the files a PSD
//! keeps for them (`lnk2`, `lnkD`, `lnk3`: embedded or linked, each with its id, name and kind).

use super::descriptor::{Value, descriptor};
use super::{Cursor, Psd, Record};

/// A placed layer: the id of the file it shows, where that file's corners lie on the canvas (top
/// left, top right, bottom right, bottom left, x then y), whether it has smart filters, and the
/// file's own size when said.
#[derive(Clone, Debug, PartialEq)]
pub struct PsdPlacedProps {
    pub id: String,
    pub corners: [f64; 8],
    pub smart_filters: bool,
    pub size: Option<(f64, f64)>,
}

/// One file a PSD keeps for its smart objects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PsdLinkedFile<'a> {
    pub id: String,
    pub name: String,
    /// Its kind (`8BPS`, `8BPB`, `PNGf`…).
    pub kind: [u8; 4],
    /// Its bytes: none when it is linked from outside the file.
    pub data: Option<&'a [u8]>,
}

impl Record<'_> {
    /// Its placement, if it is a smart object.
    pub fn placed(&self) -> Option<PsdPlacedProps> {
        if let Some(data) = self.block(b"SoLd").or_else(|| self.block(b"SoLE")) {
            let mut c = Cursor::new(data);
            if c.take(4).ok()? == b"soLD" && c.u32().ok().is_some() && c.u32().ok()? == 16 {
                let d = descriptor(&mut c, 0).ok()?;
                let corners = match d.get("Trnf").or_else(|| d.get("nonAffineTransform")) {
                    Some(Value::List(l)) => eight(&l.iter().filter_map(Value::number).collect::<Vec<_>>()),
                    _ => None,
                };
                let size = d.object("Sz  ").and_then(|s| Some((s.number("Wdth")?, s.number("Hght")?)));
                if let (Some(id), Some(corners)) = (d.text("Idnt"), corners) {
                    return Some(PsdPlacedProps {
                        id: id.to_owned(),
                        corners,
                        smart_filters: d.get("filterFX").is_some(),
                        size,
                    });
                }
            }
        }
        let data = self.block(b"PlLd")?;
        let mut c = Cursor::new(data);
        if c.take(4).ok()? != b"plcL" {
            return None;
        }
        c.u32().ok()?;
        let id = c.pascal().ok()?;
        // page, pages, anti-aliasing, kind
        c.skip(16).ok()?;
        let mut corners = [0.0; 8];
        for v in &mut corners {
            *v = c.f64().ok()?;
        }
        Some(PsdPlacedProps { id, corners, smart_filters: false, size: None })
    }
}

fn eight(v: &[f64]) -> Option<[f64; 8]> {
    let mut out = [0.0; 8];
    if v.len() < 8 {
        return None;
    }
    out.copy_from_slice(v.get(..8)?);
    Some(out)
}

impl<'a> Psd<'a> {
    /// The files it keeps for its smart objects, in order.
    pub fn linked_files(&self) -> Vec<PsdLinkedFile<'a>> {
        let mut out = Vec::new();
        for b in self.globals.iter().filter(|b| matches!(&b.key, b"lnk2" | b"lnkD" | b"lnk3")) {
            let mut c = Cursor::new(b.data);
            while c.left() >= 8 {
                let Ok(n) = c.u64() else { break };
                let Ok(n) = usize::try_from(n) else { break };
                let Ok(entry) = c.take(n.min(c.left())) else { break };
                if let Some(f) = linked_file(entry) {
                    out.push(f);
                }
                // each entry padded to four bytes
                while !c.at().is_multiple_of(4) && c.left() > 0 {
                    let _ = c.skip(1);
                }
            }
        }
        out
    }
}

/// One entry of a linked files block.
fn linked_file(entry: &[u8]) -> Option<PsdLinkedFile<'_>> {
    let mut c = Cursor::new(entry);
    let kind = c.key().ok()?;
    let version = c.u32().ok()?;
    let id = c.pascal().ok()?;
    let name = c.unicode().ok()?;
    let file_kind = c.key().ok()?;
    let _creator = c.key().ok()?;
    let len = usize::try_from(c.u64().ok()?).ok()?;
    if c.u8().ok()? != 0 {
        // open parameters: a version and a descriptor
        c.u32().ok()?;
        descriptor(&mut c, 0).ok()?;
    }
    let data = match &kind {
        b"liFD" => Some(c.take(len.min(c.left())).ok()?),
        b"liFE" if version > 0 => None,
        _ => None,
    };
    Some(PsdLinkedFile { id, name, kind: file_kind, data })
}
