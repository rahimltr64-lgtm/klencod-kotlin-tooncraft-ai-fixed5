//! Brushes and brush collections as files to share and import: a zip holding one folder named by
//! the collection's id (also for a single brush, then its collection listing it alone), with the
//! library's list of the pictures inside (`lib`), the collection (`data`), its brushes
//! (`Brushes/<id>`), each a JSON document, and the pictures their shapes and grains name
//! (`Textures/<id>`, grey PNG files, white = paint) at their own sizes. Reading takes that, a
//! brush's or a collection's plain JSON, or anything close: whatever brushes and pictures can be
//! found.

use serde_json::{Value, json};

use super::BrushSettings;
use super::file;
use super::textures::{self, TextureKind};
use crate::projfile::{ZipReader, ZipWriter, png};

/// The most bytes a brush file may hold to be read.
pub const MAX_FILE: usize = 64 << 20;

/// A picture a brush file carries: its id (the one brushes name it by), its name, what it is
/// for, and its grey values (white = paint), `width` × `height`, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct PackTexture {
    pub id: String,
    pub name: String,
    pub kind: TextureKind,
    pub width: usize,
    pub height: usize,
    pub grey: Vec<u8>,
}

/// What a brush file holds: its brushes, in order, the collection's name if it is one, and the
/// pictures it carries.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pack {
    pub collection: Option<String>,
    pub brushes: Vec<BrushSettings>,
    pub textures: Vec<PackTexture>,
}

/// Whether a JSON document is a collection (it lists its brushes) rather than a brush.
fn is_collection(v: &Value) -> bool {
    v.get("brushes").is_some_and(Value::is_array)
}

/// Whether a JSON document looks like a brush (an object with one of a brush's settings).
fn is_brush(v: &Value) -> bool {
    v.is_object()
        && !is_collection(v)
        && ["spacing", "brushMode", "flow", "shapeTexture", "maxSize"].iter().any(|k| v.get(k).is_some())
}

/// Brush `b` of the collection `(id, name)` as a file to share: the collection's folder listing
/// it alone.
pub fn write_brush(b: &BrushSettings, collection: (&str, &str), unix_seconds: i64) -> Vec<u8> {
    write_collection(collection.0, collection.1, std::slice::from_ref(b), unix_seconds)
}

/// A collection's file to share: its list, each brush under `Brushes/` and the pictures they
/// name under `Textures/`.
pub fn write_collection(id: &str, name: &str, brushes: &[BrushSettings], unix_seconds: i64) -> Vec<u8> {
    let folder = folder_name(id);
    let entry = file::CollectionFile {
        id: id.to_owned(),
        name: name.to_owned(),
        brushes: brushes.iter().map(|b| b.id.clone()).collect(),
    };
    let pictures = pictures_of(brushes);
    let listed: Vec<Value> = pictures
        .iter()
        .map(|t| {
            let (w, h, _) = t.source();
            json!({"v": 1, "id": t.id, "name": t.name, "ty": kind_raw(t.kind), "rs": {"w": w, "h": h}})
        })
        .collect();
    let mut zip = ZipWriter::new(unix_seconds);
    let lib = json!({"v": 1, "collections": [], "textures": listed});
    zip.file(&format!("{folder}/lib"), lib.to_string().as_bytes());
    zip.file(&format!("{folder}/data"), file::write_collection(&entry).to_string().as_bytes());
    for b in brushes {
        zip.file(&format!("{folder}/Brushes/{}", folder_name(&b.id)), file::write(b).to_string().as_bytes());
    }
    for t in pictures {
        let (w, h, grey) = t.source();
        let (Ok(w32), Ok(h32)) = (u32::try_from(w), u32::try_from(h)) else { continue };
        if let Some(bytes) = png::encode_grey(w32, h32, grey) {
            zip.file(&format!("{folder}/Textures/{}", folder_name(t.id)), &bytes);
        }
    }
    zip.finish()
}

/// The pictures `brushes` name, each once, in the order they come: each brush's shape and grain,
/// then its second brush's; those we don't have are left out.
fn pictures_of(brushes: &[BrushSettings]) -> Vec<&'static textures::BrushTexture> {
    let mut out: Vec<&'static textures::BrushTexture> = Vec::new();
    for b in brushes {
        let mut named = vec![(b.shape.as_str(), TextureKind::Shape), (b.grain.as_str(), TextureKind::Grain)];
        if let Some(d) = &b.dual {
            named.push((d.shape.as_str(), TextureKind::Shape));
            named.push((d.grain.as_str(), TextureKind::Grain));
        }
        for (id, kind) in named {
            if let Some(t) = textures::find(id).filter(|t| t.kind == kind)
                && !out.iter().any(|o| o.id == t.id)
            {
                out.push(t);
            }
        }
    }
    out
}

/// A picture's kind as the library's list keeps it.
fn kind_raw(kind: TextureKind) -> i64 {
    match kind {
        TextureKind::Shape => 0,
        TextureKind::Grain => 1,
    }
}

/// A name for a folder or entry from an id: its letters, digits, dots, dashes and underscores.
fn folder_name(id: &str) -> String {
    let safe: String =
        id.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
    if safe.is_empty() { "unnamed".to_owned() } else { safe }
}

/// What the file in `bytes` holds; None when no brush can be read from it.
pub fn read(bytes: &[u8]) -> Option<Pack> {
    if bytes.len() > MAX_FILE {
        return None;
    }
    let pack = match ZipReader::new(bytes) {
        Some(zip) => read_zip(&zip),
        None => {
            let v: Value = serde_json::from_slice(bytes).ok()?;
            if is_collection(&v) {
                // a collection without its brushes holds nothing to import
                None
            } else if is_brush(&v) {
                file::read(&v).map(|b| Pack { brushes: vec![b], ..Pack::default() })
            } else {
                None
            }
        }
    }?;
    (!pack.brushes.is_empty()).then_some(pack)
}

/// A picture file's grey values (white = paint): grey as it is, colours by their brightness,
/// times their opacity. Its width, height and values.
pub fn grey_picture(bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let (w, h, rgba) = png::decode(bytes)?;
    let grey = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|[r, g, b, a]| {
            let lum = (u32::from(*r) * 77 + u32::from(*g) * 150 + u32::from(*b) * 29 + 128) >> 8;
            ((lum * u32::from(*a) + 127) / 255).min(255) as u8
        })
        .collect();
    Some((w as usize, h as usize, grey))
}

/// The pictures in a brush file: those its list names, each read from `Textures/<id>` (or with a
/// `.png` ending) in the folder the list is in; without a list, every picture under a `Textures`
/// folder, taken for a shape.
fn read_pictures(zip: &ZipReader, names: &[String]) -> Vec<PackTexture> {
    let json = |name: &str| zip.read(name).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let lib =
        names.iter().filter(|n| n.rsplit('/').next() == Some("lib")).min_by_key(|n| n.matches('/').count()).cloned();
    let base = lib.as_deref().and_then(|l| l.rsplit_once('/')).map_or(String::new(), |(b, _)| format!("{b}/"));
    let listed = lib.as_deref().and_then(json);
    let picture_at = |id: &str| -> Option<(usize, usize, Vec<u8>)> {
        let safe = folder_name(id);
        [format!("{base}Textures/{id}"), format!("{base}Textures/{safe}"), format!("{base}Textures/{id}.png")]
            .iter()
            .find_map(|n| zip.read(n))
            .and_then(|b| grey_picture(&b))
    };
    let mut out: Vec<PackTexture> = Vec::new();
    match listed.as_ref().and_then(|l| l.get("textures")).and_then(Value::as_array) {
        Some(list) => {
            for t in list {
                let Some(id) = t.get("id").and_then(Value::as_str).filter(|id| !id.is_empty()) else { continue };
                if out.iter().any(|o| o.id == id) {
                    continue;
                }
                let kind = if t.get("ty").and_then(Value::as_i64) == Some(1) {
                    TextureKind::Grain
                } else {
                    TextureKind::Shape
                };
                let name = t.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
                if let Some((width, height, grey)) = picture_at(id) {
                    out.push(PackTexture { id: id.to_owned(), name, kind, width, height, grey });
                }
            }
        }
        None => {
            for n in names.iter().filter(|n| n.split('/').rev().nth(1) == Some("Textures")) {
                let file = n.rsplit('/').next().unwrap_or_default();
                let id = file.strip_suffix(".png").unwrap_or(file);
                if let Some((width, height, grey)) = zip.read(n).and_then(|b| grey_picture(&b)) {
                    let (id, name, kind) = (id.to_owned(), String::new(), TextureKind::Shape);
                    out.push(PackTexture { id, name, kind, width, height, grey });
                }
            }
        }
    }
    out
}

fn read_zip(zip: &ZipReader) -> Option<Pack> {
    let json = |name: &str| zip.read(name).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let names: Vec<String> = zip.names().filter(|n| !n.ends_with('/')).map(str::to_owned).collect();
    let textures = read_pictures(zip, &names);
    // the brushes under a Brushes folder, by the name of their entry
    let mut found: Vec<(String, BrushSettings)> = names
        .iter()
        .filter(|n| n.split('/').rev().nth(1) == Some("Brushes"))
        .filter_map(|n| {
            let v = json(n).filter(is_brush)?;
            let b = file::read(&v)?;
            Some((n.rsplit('/').next().unwrap_or_default().to_owned(), b))
        })
        .collect();
    // the brush or collection itself: the shallowest `data`
    let data = names
        .iter()
        .filter(|n| n.rsplit('/').next() == Some("data"))
        .min_by_key(|n| n.matches('/').count())
        .and_then(|n| json(n));
    match data {
        Some(v) if is_collection(&v) => {
            let c = file::read_collection(&v)?;
            // the collection's order first, then any brush it doesn't list
            let mut brushes = Vec::new();
            for id in &c.brushes {
                if let Some(i) = found.iter().position(|(entry, b)| b.id == *id || *entry == folder_name(id)) {
                    brushes.push(found.remove(i).1);
                }
            }
            brushes.extend(found.into_iter().map(|(_, b)| b));
            Some(Pack { collection: Some(c.name), brushes, textures })
        }
        Some(v) if is_brush(&v) => {
            let mut brushes: Vec<BrushSettings> = file::read(&v).into_iter().collect();
            brushes.extend(found.into_iter().map(|(_, b)| b));
            Some(Pack { collection: None, brushes, textures })
        }
        _ => {
            // no list: any brush in it
            let mut brushes: Vec<BrushSettings> = found.into_iter().map(|(_, b)| b).collect();
            if brushes.is_empty() {
                brushes = names.iter().filter_map(|n| json(n).filter(is_brush).and_then(|v| file::read(&v))).collect();
            }
            Some(Pack { collection: None, brushes, textures })
        }
    }
}

#[cfg(test)]
mod tests;
