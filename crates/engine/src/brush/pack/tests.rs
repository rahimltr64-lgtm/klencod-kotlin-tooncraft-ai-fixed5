use super::*;
use crate::brush::{PLAIN_GRAIN, ROUND_SHAPE};

fn brush(id: &str, name: &str, spacing: f32) -> BrushSettings {
    let mut b = BrushSettings::new_brush();
    b.id = id.into();
    b.name = name.into();
    b.spacing = spacing;
    b
}

/// An ellipse `w` × `h` of grey values (white inside), our own test picture.
fn ellipse(w: usize, h: usize) -> Vec<u8> {
    (0..w * h)
        .map(|k| {
            let (x, y) = ((k % w) as f32 + 0.5 - w as f32 / 2.0, (k / w) as f32 + 0.5 - h as f32 / 2.0);
            let r = ((x / (w as f32 / 2.0)).powi(2) + (y / (h as f32 / 2.0)).powi(2)).sqrt();
            if r <= 1.0 { 255 } else { 0 }
        })
        .collect()
}

#[test]
fn a_brush_and_a_collection_read_back_as_shared() {
    let b = brush("tooncraft.brush.a", "Ink", 0.3);
    let one = read(&write_brush(&b, ("my.set", "My Set"), 1_700_000_000)).unwrap();
    assert_eq!(one.collection.as_deref(), Some("My Set"));
    assert_eq!(one.brushes, vec![b.clone()]);
    let c = brush("c-2", "Chalk", 0.5);
    let two = read(&write_collection("my.set", "My Set", &[c.clone(), b.clone()], 0)).unwrap();
    assert_eq!(two.collection.as_deref(), Some("My Set"));
    assert_eq!(two.brushes, vec![c, b]);
    // as the app shares: one folder named by the collection, its list, the collection, its brushes
    // and the pictures they name, no entries for folders
    let bytes = write_collection("my.set", "My Set", &[brush("x", "X", 0.1)], 0);
    let zip = ZipReader::new(&bytes).unwrap();
    let names: Vec<&str> = zip.names().collect();
    let round = format!("my.set/Textures/{ROUND_SHAPE}");
    let plain = format!("my.set/Textures/{PLAIN_GRAIN}");
    assert_eq!(names, ["my.set/lib", "my.set/data", "my.set/Brushes/x", round.as_str(), plain.as_str()]);
    let lib: Value = serde_json::from_slice(&zip.read("my.set/lib").unwrap()).unwrap();
    assert_eq!(lib["v"], json!(1));
    assert_eq!(lib["collections"], json!([]));
    assert_eq!(
        lib["textures"][0],
        json!({"v": 1, "id": ROUND_SHAPE, "name": "Hard Round", "ty": 0, "rs": {"w": 256, "h": 256}})
    );
    assert_eq!(
        lib["textures"][1],
        json!({"v": 1, "id": PLAIN_GRAIN, "name": "Plain", "ty": 1, "rs": {"w": 1, "h": 1}})
    );
    let data: Value = serde_json::from_slice(&zip.read("my.set/data").unwrap()).unwrap();
    assert_eq!(data, json!({"v": 1, "id": "my.set", "name": "My Set", "brushes": ["x"]}));
    // our own round written as the grey picture we draw it from
    let (w, h, grey) = grey_picture(&zip.read(&round).unwrap()).unwrap();
    let t = textures::find(ROUND_SHAPE).unwrap();
    assert_eq!((w, h, grey.as_slice()), (256, 256, t.pixels()));
}

#[test]
fn pictures_go_with_their_brushes_once_each_in_order_at_their_own_size() {
    // an imported picture of its own size and shape is written as it came
    let grey = ellipse(60, 40);
    let shape = textures::import_picture("test.pack.ellipse", "", TextureKind::Shape, 60, 40, grey.clone()).unwrap();
    assert_eq!(shape.source(), (60, 40, grey.as_slice()));
    assert_eq!(shape.side(), 60);
    let mut b = brush("b1", "Dual", 0.25);
    b.shape = shape.id.to_owned();
    b.grain = "tooncraft.texture.grain.paper".into();
    let mut kept = None;
    b.set_dual(true, &mut kept);
    if let Some(d) = b.dual.as_mut() {
        d.shape = "tooncraft.texture.shape.star".into();
        d.grain = "tooncraft.texture.grain.paper".into();
    }
    // a second brush naming the first's picture and one we don't have
    let mut c = brush("b2", "Other", 0.1);
    c.shape = shape.id.to_owned();
    c.grain = "someone.elses.grain".into();
    let bytes = write_collection("set", "Set", &[b, c], 0);
    let zip = ZipReader::new(&bytes).unwrap();
    let lib: Value = serde_json::from_slice(&zip.read("set/lib").unwrap()).unwrap();
    let listed: Vec<(&str, i64, i64, i64)> = lib["textures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["id"].as_str().unwrap(),
                t["ty"].as_i64().unwrap(),
                t["rs"]["w"].as_i64().unwrap(),
                t["rs"]["h"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("test.pack.ellipse", 0, 60, 40),
            ("tooncraft.texture.grain.paper", 1, 256, 256),
            ("tooncraft.texture.shape.star", 0, 256, 256)
        ]
    );
    let (w, h, back) = grey_picture(&zip.read("set/Textures/test.pack.ellipse").unwrap()).unwrap();
    assert_eq!((w, h), (60, 40));
    assert_eq!(back, grey);
    // read back: the pictures as they were written
    let pack = read(&bytes).unwrap();
    let ids: Vec<&str> = pack.textures.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["test.pack.ellipse", "tooncraft.texture.grain.paper", "tooncraft.texture.shape.star"]);
    let first = &pack.textures[0];
    assert_eq!((first.kind, first.width, first.height, &first.grey), (TextureKind::Shape, 60, 40, &grey));
    assert_eq!(pack.textures[1].kind, TextureKind::Grain);
}

/// A grey PNG of `w` × `h` all `v`.
fn flat(w: u32, h: u32, v: u8) -> Vec<u8> {
    png::encode_grey(w, h, &vec![v; (w * h) as usize]).unwrap()
}

#[test]
fn a_file_laid_out_as_the_app_shares_one_reads_with_its_pictures() {
    // the app's share of one brush (seen 2026-11-25): its collection's folder, the list naming a
    // 60 × 40 shape, its 1 × 1 RGBA white grain and the second brush's 32 × 32 shape, the
    // collection listing the brush alone, the brush, and each picture under its id, no ending
    let folder = "E6FFC6C9-E766-45C5-91AF-93910F0140AD";
    let lib = json!({"v": 1, "collections": [], "textures": [
        {"v": 1, "id": "D2344AD2-5446-41CF-BA6C-F30AB7AD6590", "name": "", "ty": 0, "rs": {"h": 40, "w": 60}},
        {"v": 1, "id": "factory.texture.flat", "name": "Flat", "ty": 1, "rs": {"h": 1, "w": 1}},
        {"v": 1, "id": "4CD0149E-DE6B-4F24-AD1B-9368ED6D760D", "name": "", "ty": 0, "rs": {"w": 32, "h": 32}}]});
    let data = json!({"brushes": ["6EADD201-4776-442A-A61C-CD73C7A1C9DA"], "name": "TC Dual", "v": 1, "id": folder});
    let brush = json!({"v": 3, "id": "6EADD201-4776-442A-A61C-CD73C7A1C9DA", "name": "TC Dual A", "spacing": 0.25,
        "shapeTexture": "D2344AD2-5446-41CF-BA6C-F30AB7AD6590", "grainTexture": "factory.texture.flat",
        "dualBrushSettings": {"shapeTexture": "4CD0149E-DE6B-4F24-AD1B-9368ED6D760D", "spacing": 0.4, "blendMode": 2,
            "grainTexture": "factory.texture.flat", "relativeDualBrushSize": 0.5}});
    let mut zip = ZipWriter::new(0);
    zip.file(&format!("{folder}/lib"), lib.to_string().as_bytes());
    zip.file(&format!("{folder}/data"), data.to_string().as_bytes());
    zip.file(&format!("{folder}/Brushes/6EADD201-4776-442A-A61C-CD73C7A1C9DA"), brush.to_string().as_bytes());
    zip.file(&format!("{folder}/Textures/4CD0149E-DE6B-4F24-AD1B-9368ED6D760D"), &flat(32, 32, 200));
    zip.file(&format!("{folder}/Textures/factory.texture.flat"), &png::encode(1, 1, &[255; 4]).unwrap());
    zip.file(&format!("{folder}/Textures/D2344AD2-5446-41CF-BA6C-F30AB7AD6590"), &flat(60, 40, 90));
    let pack = read(&zip.finish()).unwrap();
    assert_eq!(pack.collection.as_deref(), Some("TC Dual"));
    assert_eq!(pack.brushes.len(), 1);
    assert_eq!(pack.brushes[0].shape, "D2344AD2-5446-41CF-BA6C-F30AB7AD6590");
    let got: Vec<(&str, TextureKind, usize, usize, u8)> =
        pack.textures.iter().map(|t| (t.name.as_str(), t.kind, t.width, t.height, t.grey[0])).collect();
    assert_eq!(
        got,
        [
            ("", TextureKind::Shape, 60, 40, 90),
            ("Flat", TextureKind::Grain, 1, 1, 255),
            ("", TextureKind::Shape, 32, 32, 200)
        ]
    );
}

#[test]
fn plain_json_and_odd_archives_are_read_leniently() {
    let b = brush("p", "Plain", 0.2);
    let plain = read(file::write(&b).to_string().as_bytes()).unwrap();
    assert_eq!(plain.brushes, vec![b.clone()]);
    // a collection's list alone, something else, damaged bytes: nothing
    let list =
        file::write_collection(&file::CollectionFile { id: "c".into(), name: "C".into(), brushes: vec!["p".into()] });
    assert!(read(list.to_string().as_bytes()).is_none());
    assert!(read(br#"{"colors": []}"#).is_none());
    assert!(read(b"PK\x03\x04 nonsense").is_none());
    assert!(read(&[]).is_none());
    // an archive of brushes with no list still gives its brushes, and pictures under a Textures
    // folder are taken for shapes; a picture that isn't one is passed over
    let mut zip = ZipWriter::new(0);
    zip.file("loose/one", file::write(&b).to_string().as_bytes());
    zip.file("loose/notes.txt", b"hello");
    zip.file("loose/Textures/blot.png", &flat(4, 2, 7));
    zip.file("loose/Textures/broken", b"not a picture");
    let pack = read(&zip.finish()).unwrap();
    assert_eq!(pack.brushes, vec![b]);
    let got: Vec<(&str, usize, usize)> = pack.textures.iter().map(|t| (t.id.as_str(), t.width, t.height)).collect();
    assert_eq!(got, [("blot", 4, 2)]);
}

/// A collection file to try in another app, when `BRUSH_FILE_OUT` names where to write it (kept
/// outside the repo): a brush with an imported 60 × 40 shape and a second brush with one of our
/// shapes, and a brush with our chalk shape and paper grain.
#[test]
fn a_collection_file_to_try_elsewhere() {
    let Some(out) = std::env::var_os("BRUSH_FILE_OUT") else { return };
    let shape = textures::import_picture(
        "7C0000A1-0000-4000-8000-0000E11195E1",
        "",
        TextureKind::Shape,
        60,
        40,
        ellipse(60, 40),
    )
    .unwrap();
    let mut a = brush("7C0000B1-0000-4000-8000-000000000001", "TC Ours Dual", 0.25);
    a.shape = shape.id.to_owned();
    let mut kept = None;
    a.set_dual(true, &mut kept);
    if let Some(d) = a.dual.as_mut() {
        d.shape = "tooncraft.texture.shape.star".into();
        d.spacing = 0.4;
    }
    a.relative_dual_size = 0.5;
    a.dual_blend_mode = crate::brush::BlendMode::Darken;
    let mut b = brush("7C0000B2-0000-4000-8000-000000000002", "TC Ours Chalk", 0.1);
    b.shape = "tooncraft.texture.shape.chalk".into();
    b.grain = "tooncraft.texture.grain.paper".into();
    let bytes = write_collection("7C0000C1-0000-4000-8000-0000000000C1", "TC Ours", &[a, b], 1_764_000_000);
    std::fs::write(out, bytes).unwrap();
}
