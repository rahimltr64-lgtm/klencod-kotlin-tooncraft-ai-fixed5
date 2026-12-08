//! Projects as the app writes them today: the records' shapes taken from its own exports (the
//! compact keys, plain values, defaults left out), our own small pictures and values. Each reads
//! as the app shows it and is written back unchanged.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::sqlite::Value as Cell;
use super::tests::{SceneRecords, b, database, ours, pack, records, scene_database, t, unpack};
use super::*;
use crate::blending::Blend;
use crate::brush::BlendMode;
use crate::easing::{EaseKind, EaseMode};
use crate::effects::EffectKind;
use crate::geom::Vec2;
use crate::keyframes::KeyValue;
use crate::texture;
use crate::vector::Paint;

const NOW: i64 = 1_763_028_000;
const DATE: &str = "2026-11-25T02:36:55Z";

fn picture(w: u16, h: u16, bgra: [u8; 4]) -> Vec<u8> {
    let pixels = bgra.repeat(usize::from(w) * usize::from(h));
    texture::encode(&texture::Texture { width: w, height: h, pixels }).unwrap()
}

/// The app's new-project edit state for `scenes` (each scene's own loop and onion switch), with
/// `chosen` the selection (scene, row, layer, drawing) and the current frame.
fn edit_state(scenes: &[(&str, Value, bool)], chosen: [&str; 4], frame: u32) -> Value {
    let mut per = Vec::new();
    for (id, lo, onion) in scenes {
        per.push(json!(id));
        per.push(
            json!({"cTH": null, "dDD": 1, "dWf": 0, "lo": lo, "nDS": 1, "oSE": onion, "sFW": 80, "tM": 0, "v": 2}),
        );
    }
    let fade = json!([0.5833333, 0.46666667, 0.35, 0.23333333, 0.11666667]);
    json!({"cF": frame, "exS": null, "pCS": per, "sC": chosen[0], "sAL": chosen[1], "sCL": chosen[2],
        "sD": chosen[3], "v": 6,
        "oS": {"a": 5, "aC": {"b": 0.192, "g": 0.769, "r": 0.353}, "aO": fade, "b": 5,
               "bC": {"b": 0.168, "g": 0.263, "r": 0.897}, "bO": fade, "m": 0, "o": 0, "t": 0, "v": 3}})
}

const NO_LOOP: &str = r#"{"e": null, "en": false, "md": 0, "s": null, "v": 1}"#;

/// A project's files: its `data` (record, edit state, scenes, the pictures' places, `audio`
/// resources) and each scene's database (`scenes`: id, record, layers, drawings).
#[allow(clippy::type_complexity)]
fn files(
    name: &str,
    es: Value,
    scene_order: &[&str],
    clips: &[&str],
    shared: Vec<(&str, &str, (i64, i64, i64, i64))>,
    audio: &[&str],
    scenes: Vec<(&str, Value, Vec<(&str, i64, Value)>, Vec<Value>)>,
) -> HashMap<String, Vec<u8>> {
    let me = json!({"cD": DATE, "fr": 24, "id": "PRJ-1", "mO": 11, "na": name, "oD": DATE,
        "re": {"h": 64, "w": 96}, "tC": null, "v": 1});
    let others = json!({"anD": [], "auD": [], "dRI": [], "tSD": [], "txD": [], "v": 1, "viD": []});
    let id = "\"id\" TEXT PRIMARY KEY NOT NULL";
    let owner = "\"ownerId\" TEXT NOT NULL, \"ownerType\" INTEGER NOT NULL, \"textureId\" TEXT NOT NULL";
    let rows = |list: &[&str]| list.iter().map(|id| vec![t(id)]).collect::<Vec<_>>();
    let n = Cell::Int;
    let data = database(vec![
        ours(
            "meta_i",
            "\"key\" TEXT PRIMARY KEY NOT NULL, \"value\" INTEGER NOT NULL",
            &[0],
            vec![vec![t("v"), n(1)], vec![t("sv"), n(2)]],
        ),
        ours(
            "meta_d",
            "\"key\" TEXT PRIMARY KEY NOT NULL, \"value\" BLOB NOT NULL",
            &[0],
            vec![vec![t("me"), b(&me)], vec![t("eS"), b(&es)], vec![t("oR"), b(&others)]],
        ),
        ours(
            "scenes",
            &format!("{id}, \"index\" INTEGER NOT NULL"),
            &[0],
            scene_order.iter().enumerate().map(|(i, s)| vec![t(s), n(i as i64)]).collect(),
        ),
        ours("res_anim_clips", id, &[0], rows(clips)),
        ours("res_video_clips", id, &[0], Vec::new()),
        ours(
            "res_audio_clips",
            &format!("{id}, \"fileType\" INTEGER NOT NULL"),
            &[0],
            audio.iter().map(|a| vec![t(a), t("wav")]).collect(),
        ),
        ours(
            "res_shared_textures",
            &format!(
                "{owner}, \"width\" INTEGER NOT NULL, \"height\" INTEGER NOT NULL, \"x\" INTEGER NOT NULL, \
                 \"y\" INTEGER NOT NULL, \"w\" INTEGER NOT NULL, \"h\" INTEGER NOT NULL, PRIMARY KEY (\"ownerId\", \"ownerType\")"
            ),
            &[0, 1],
            shared
                .iter()
                .map(|(o, tex, (x, y, w, h))| vec![t(o), n(1), t(tex), n(*w), n(*h), n(*x), n(*y), n(*w), n(*h)])
                .collect(),
        ),
        ours(
            "res_shared_owners",
            &format!("{owner}, \"index\" INTEGER NOT NULL, PRIMARY KEY (\"ownerId\", \"ownerType\")"),
            &[0, 1],
            Vec::new(),
        ),
    ]);
    let mut out: HashMap<String, Vec<u8>> = HashMap::new();
    out.insert("data".into(), data);
    for (sid, record, layers, drawings) in scenes {
        let layers = layers.into_iter().map(|(id, kind, json)| vec![t(id), Cell::Int(kind), b(&json)]).collect();
        let drawings = drawings.iter().map(|d| vec![t(d["id"].as_str().unwrap()), b(d)]).collect();
        out.insert(
            format!("Animations/{sid}.tsanim"),
            scene_database(&record, layers, drawings, Vec::new(), Vec::new()),
        );
    }
    for (_, tex, (_, _, w, h)) in &shared {
        out.insert(format!("Textures/{tex}"), picture(*w as u16, *h as u16, [40, 60, 220, 255]));
    }
    out.insert("Videos/".into(), Vec::new());
    out
}

fn clip(id: &str, name: &str, order: &[&str], more: Value) -> Value {
    let mut c = json!({"cD": DATE, "cL": null, "fr": 24, "id": id, "lMD": DATE, "lO": order, "ma": [], "na": name,
        "re": {"h": 64, "w": 96}, "tF": 1, "tH": {"c": [], "r": [], "v": 1}, "v": 5});
    c.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    c
}

/// A layer record: the keys every layer has (as the app leaves them: no `Vi`, `Lo`, `DI` when
/// not in a drawing) and its own.
fn layer(id: &str, name: &str, drawing: Option<&str>, own: Value) -> Value {
    let mut m = json!({"Id": id, "LD": DATE, "Na": name, "V": 3});
    if let Some(d) = drawing {
        m["DI"] = json!(d);
    }
    m.as_object_mut().unwrap().extend(own.as_object().unwrap().clone());
    m
}

fn drawing(id: &str, row: &str, s: u32, e: u32, ly: &[&str]) -> Value {
    json!({"e": e, "id": id, "l": row, "lMD": "1970-01-01T00:00:00Z", "ly": ly, "s": s, "v": 3})
}

fn background(id: &str) -> (&str, i64, Value) {
    (id, 11, layer(id, "Background", None, json!({"v": 2})))
}

/// What our writer gives back for every scene of `bytes`, by scene file.
fn scenes_of(bytes: &[u8]) -> HashMap<String, SceneRecords> {
    unpack(bytes).1.into_iter().filter(|(k, _)| k.ends_with(".tsanim")).map(|(k, v)| (k, records(&v))).collect()
}

/// `bytes` read, then written back unedited: every clip, layer and drawing record the same.
fn kept_as_written(files: &HashMap<String, Vec<u8>>) -> Opened {
    let bytes = pack(files);
    let opened = read(&bytes).unwrap();
    assert!(opened.skipped.is_empty(), "{:?}", opened.skipped);
    let again = write(&opened.project, &opened.state, NOW).unwrap();
    let (before, after) = (scenes_of(&bytes), scenes_of(&again));
    assert_eq!(before.len(), after.len());
    for (file, was) in &before {
        let now = &after[file];
        assert_eq!(now.clip, was.clip, "{file}");
        assert_eq!(now.layers, was.layers, "{file}");
        assert_eq!(now.drawings, was.drawings, "{file}");
    }
    opened
}

#[test]
fn rows_a_group_a_mask_blend_modes_compact_keys_and_a_path_read_as_the_app_shows_them() {
    let pos = json!(["pos", {"e": [{"tp": 2}, {"tp": 0}], "f": [0, 4], "t": 2,
        "v": [{"p": [30.5, 20.5]}, {"p": [50.5, 40.5]}]}]);
    let star = json!({"s": [{"p": [{"p": [8, 0]}, {"p": [16, 16]}, {"p": [0, 16]}]}]});
    let layers = vec![
        background("BG"),
        ("ROW-1", 10, layer("ROW-1", "Layer 1", None, json!({"dr": ["DRW-1", "DRW-2"], "v": 3}))),
        (
            "PIX-1",
            0,
            layer(
                "PIX-1",
                "Layer 1",
                Some("DRW-1"),
                json!({"lMD": DATE, "tf": {"p": [12, 10], "pv": [12, 10]}, "v": 4}),
            ),
        ),
        (
            "PTH-1",
            3,
            layer(
                "PTH-1",
                "Layer 2",
                Some("DRW-1"),
                json!({"fC": {"c": {"a": 1, "b": 0.88, "g": 0.44, "r": 0.18}},
                "p": star, "sW": 2.5, "tf": {"p": [60, 40], "pv": [8, 8]}, "v": 2}),
            ),
        ),
        (
            "PIX-4",
            0,
            layer(
                "PIX-4",
                "Layer 1",
                Some("DRW-2"),
                json!({"lMD": DATE, "tf": {"p": [40, 30], "pv": [40, 30]}, "v": 4}),
            ),
        ),
        ("ROW-2", 10, layer("ROW-2", "Layer 2", None, json!({"PI": "GRP-1", "dr": ["DRW-3"], "v": 3}))),
        (
            "PIX-2",
            0,
            layer(
                "PIX-2",
                "Layer 1",
                Some("DRW-3"),
                json!({"K": pos, "bM": 3, "lMD": DATE, "op": 0.6196581,
                "tf": {"p": [30.5, 20.5], "pv": [30.5, 20.5]}, "v": 4}),
            ),
        ),
        (
            "ROW-3",
            10,
            layer(
                "ROW-3",
                "Layer 3",
                None,
                json!({"MD": {"cl": true, "hM": false, "iv": false, "v": 1}, "PI": "GRP-1",
                "dr": ["DRW-4"], "v": 3}),
            ),
        ),
        (
            "PIX-3",
            0,
            layer(
                "PIX-3",
                "Layer 1",
                Some("DRW-4"),
                json!({"lMD": DATE, "tf": {"p": [32, 24], "pv": [32, 24]}, "v": 4}),
            ),
        ),
        (
            "GRP-1",
            5,
            layer(
                "GRP-1",
                "Group",
                None,
                json!({"ch": ["ROW-2", "ROW-3"], "tf": {"p": [40, 30], "pv": [40, 30]}, "v": 2}),
            ),
        ),
    ];
    let drawings = vec![
        drawing("DRW-1", "ROW-1", 1, 2, &["PIX-1", "PTH-1"]),
        drawing("DRW-2", "ROW-1", 3, 5, &["PIX-4"]),
        drawing("DRW-3", "ROW-2", 1, 5, &["PIX-2"]),
        drawing("DRW-4", "ROW-3", 1, 1, &["PIX-3"]),
    ];
    let lo: Value = serde_json::from_str(NO_LOOP).unwrap();
    let es = edit_state(&[("SCN-A", lo, false)], ["SCN-A", "ROW-1", "PTH-1", "DRW-1"], 1);
    let shared = vec![
        ("PIX-1", "TEX-1", (6, 6, 12, 8)),
        ("PIX-4", "TEX-4", (30, 22, 20, 16)),
        ("PIX-2", "TEX-2", (20, 12, 21, 17)),
        ("PIX-3", "TEX-3", (16, 8, 32, 32)),
    ];
    let scene = clip("SCN-A", "Scene 1", &["BG", "ROW-1", "GRP-1"], json!({}));
    let f = files("Shapes", es, &["SCN-A"], &["SCN-A"], shared, &[], vec![("SCN-A", scene, layers, drawings)]);
    let opened = kept_as_written(&f);
    let clip = &opened.project.scenes[0];
    let names: Vec<(&str, usize, bool)> =
        clip.layers.iter().map(|r| (r.name.as_str(), r.depth, r.is_group())).collect();
    assert_eq!(names, [("Group", 0, true), ("Layer 3", 1, false), ("Layer 2", 1, false), ("Layer 1", 0, false)]);
    assert!(clip.layers[1].masking.clipped);
    // the multiply layer at 62 %, keyed from (30.5, 20.5) at its first frame to (50.5, 40.5) at its
    // fifth, cubic in and out from the first key
    let l = &clip.layers[2].drawings[0].layers[0];
    assert_eq!(l.blend, Blend::Mode(BlendMode::Multiply));
    assert!((l.opacity - 0.6196581).abs() < 1e-6);
    let ch = l.keyframes.channel("pos").unwrap();
    assert_eq!(ch.keys.iter().map(|k| k.frame).collect::<Vec<_>>(), [0, 4]);
    assert_eq!((ch.keys[0].easing.kind, ch.keys[0].easing.mode), (EaseKind::Cubic, EaseMode::InOut));
    assert_eq!(ch.keys[1].easing.kind, EaseKind::Linear);
    let KeyValue::Point { at, .. } = ch.keys[1].value else { panic!() };
    assert_eq!(at, Vec2::new(50.5, 40.5));
    // half way along at the drawing's third frame (local 2), as the app's export shows it
    assert_eq!(ch.point_at(2), Some(Vec2::new(40.5, 30.5)));
    // the star: three points, no handles, its fill
    let path = clip.layers[3].drawings[0].layers[0].path.as_ref().unwrap();
    let points = &path.shape.subpaths[0].points;
    assert_eq!(points.len(), 3);
    assert!(points.iter().all(|p| p.inward.is_none() && p.outward.is_none()));
    let Paint::Colour(fill) = &path.shape.fill else { panic!() };
    assert!((fill.b - 0.88).abs() < 1e-6);
    assert_eq!(opened.state.layer, 3);
}

#[test]
fn a_keyed_camera_parallax_a_blurred_symbol_a_vector_stroke_a_sound_and_a_marker_read_and_stay() {
    let cam_keys =
        json!(["pos", {"e": [{"tp": 0}, {"tp": 0}], "f": [0, 9], "t": 2, "v": [{"p": [40, 32]}, {"p": [56, 32]}]}]);
    let wave = json!([{"cS": 1, "jS": 1, "sC": {"c": {"a": 1, "b": 0.19, "g": 0.24, "r": 0.88}}, "sW": 6,
        "p": {"s": [{"c": false, "p": [{"o": [2.5, 1.5], "p": [10, 50]}, {"i": [-2.5, -1.2], "o": [3, 1.25], "p": [20, 54]},
            {"i": [-4.5, 3.5], "p": [40, 48]}]}]}}]);
    let layers = vec![
        background("BG"),
        ("ROW-1", 10, layer("ROW-1", "Layer 1", None, json!({"Ef": ["FX-P"], "dr": ["DRW-1"], "v": 3}))),
        (
            "PIX-1",
            0,
            layer(
                "PIX-1",
                "Layer 1",
                Some("DRW-1"),
                json!({"lMD": DATE, "tf": {"p": [20, 30], "pv": [20, 30]}, "v": 4}),
            ),
        ),
        (
            "VEC-1",
            1,
            layer("VEC-1", "Layer 2", Some("DRW-1"), json!({"s": wave, "tf": {"p": [25, 51], "pv": [25, 51]}, "v": 3})),
        ),
        ("FX-P", 127, layer("FX-P", "Parallax", None, json!({"LI": "ROW-1", "d": 0.508547}))),
        ("ROW-2", 10, layer("ROW-2", "Layer 2", None, json!({"dr": ["DRW-2"], "v": 3}))),
        (
            "SYM-1",
            4,
            layer(
                "SYM-1",
                "Layer 1",
                Some("DRW-2"),
                json!({"cl": {"id": "CLP-1", "v": 1}, "tf": {"p": [66, 32], "pv": [66, 32]}, "v": 2}),
            ),
        ),
        (
            "CAM-1",
            6,
            layer(
                "CAM-1",
                "Camera",
                None,
                json!({"K": cam_keys, "re": {"h": 64, "w": 96},
                "tf": {"p": [40, 32], "pv": [48, 32], "s": [0.7, 0.7]}, "v": 2}),
            ),
        ),
        ("SND-L", 9, layer("SND-L", "", Some("DRW-S"), json!({"aC": {"fT": "wav", "id": "AUD-1", "v": 1}, "v": 2}))),
        ("SND-1", 10, layer("SND-1", "Tone", None, json!({"dr": ["DRW-S"], "iA": true, "v": 3}))),
    ];
    let drawings = vec![
        drawing("DRW-1", "ROW-1", 1, 10, &["PIX-1", "VEC-1"]),
        drawing("DRW-2", "ROW-2", 1, 10, &["SYM-1"]),
        drawing("DRW-S", "SND-1", 1, 24, &["SND-L"]),
    ];
    let marker = json!([{"cl": null, "cm": "a note", "e": 4, "s": 1, "v": 1}]);
    let scene =
        clip("SCN-B", "Scene 1", &["BG", "ROW-1", "ROW-2", "CAM-1", "SND-1"], json!({"cL": "CAM-1", "ma": marker}));
    // the symbol's own clip: its paper infinite, its layer blurred (the radius left out at 20)
    let sym_layers = vec![
        ("SBG", 11, layer("SBG", "Background", None, json!({"if": true, "v": 2}))),
        ("SROW", 10, layer("SROW", "Layer 2", None, json!({"dr": ["SDRW"], "v": 3}))),
        (
            "SPIX",
            0,
            layer(
                "SPIX",
                "Layer 1",
                Some("SDRW"),
                json!({"Ef": ["FX-B"], "lMD": DATE, "tf": {"p": [66, 32], "pv": [66, 32]}, "v": 4}),
            ),
        ),
        ("FX-B", 100, layer("FX-B", "Gaussian Blur", None, json!({"LI": "SPIX"}))),
    ];
    let sym = clip("CLP-1", "Layer 2", &["SBG", "SROW"], json!({}));
    let lo: Value = serde_json::from_str(NO_LOOP).unwrap();
    let es = edit_state(&[("SCN-B", lo, false)], ["SCN-B", "SND-1", "SND-L", "DRW-S"], 1);
    let shared = vec![("PIX-1", "TEX-1", (8, 20, 24, 20)), ("SPIX", "TEX-S", (56, 22, 20, 20))];
    let mut f = files(
        "Camera",
        es,
        &["SCN-B"],
        &["SCN-B", "CLP-1"],
        shared,
        &["AUD-1"],
        vec![
            ("SCN-B", scene, layers, drawings),
            ("CLP-1", sym, sym_layers, vec![drawing("SDRW", "SROW", 1, 10, &["SPIX"])]),
        ],
    );
    let meta = json!({"cC": 1, "du": 1, "fT": "wav", "id": "AUD-1", "lMD": DATE, "na": "Tone", "sR": 44100, "v": 1});
    f.insert("Audio/AUD-1".into(), serde_json::to_vec(&meta).unwrap());
    let pcm = crate::audio::Pcm::new(44_100, 1, vec![0; 44_100]);
    f.insert("Audio/AUD-1.wav".into(), crate::audio::wav::encode(&pcm));
    let opened = kept_as_written(&f);
    let p = &opened.project;
    let clip = &p.scenes[0];
    let names: Vec<&str> = clip.layers.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Tone", "Camera", "Layer 2", "Layer 1"]);
    assert!(clip.layers[0].sound && clip.layers[0].drawings[0].layers[0].audio.is_some());
    // the camera: 0.7, from x 40 at frame 1 to 56 at frame 10
    let cam = &clip.layers[1];
    assert!(cam.camera.is_some());
    assert_eq!(cam.transform.scale, Vec2::new(0.7, 0.7));
    assert_eq!(cam.keyframes.channel("pos").unwrap().keys.iter().map(|k| k.frame).collect::<Vec<_>>(), [0, 9]);
    assert!(clip.camera_at(10).is_some());
    // the symbol and its blurred layer, the default radius
    let use_ = clip.layers[2].drawings[0].layers[0].symbol.as_ref().unwrap();
    let sym = p.symbol(use_.clip).unwrap();
    assert_eq!(
        sym.clip.layers[0].drawings[0].layers[0].effects[0].kind,
        EffectKind::GaussianBlur { radius: 20.0, clip_to_bounds: false }
    );
    // parallax on the row, and the vector stroke with its handles
    assert_eq!(clip.layers[3].effects[0].kind, EffectKind::Parallax { depth: 0.508547 });
    let vector = clip.layers[3].drawings[0].layers[0].vector.as_ref().unwrap();
    let points = &vector.shapes[0].subpaths[0].points;
    assert_eq!(points.len(), 3);
    assert!(points[0].inward.is_none() && points[2].outward.is_none() && points[1].inward.is_some());
    assert_eq!(vector.shapes[0].stroke_width, 6.0);
    // the marker is kept with the scene's record (checked by `kept_as_written`); a rewrite after an
    // edit elsewhere keeps it too
    let mut edited = p.clone();
    edited.scenes[0].layers[3].opacity = 0.5;
    let again = write(&edited, &opened.state, NOW).unwrap();
    let scene = scenes_of(&again).into_values().find(|s| s.clip["id"] == "SCN-B").unwrap();
    assert_eq!(scene.clip["ma"], marker);
    assert_eq!(scene.layers["ROW-1"].1["op"], json!(0.5));
}

#[test]
fn bounced_opacity_keys_a_darkened_row_a_text_and_each_scenes_own_loop_read_as_the_app_shows_them() {
    let op = json!(["op", {"e": [{"bnc": 0.7, "fBR": 0.2, "md": 1, "tp": 5}, {"tp": 0}], "f": [0, 3], "t": 0, "v": [1, 0.14957266]}]);
    let layers = vec![
        background("BG"),
        ("ROW-1", 10, layer("ROW-1", "Layer 1", None, json!({"bM": 2, "dr": ["DRW-1"], "op": 0.6196581, "v": 3}))),
        (
            "PIX-1",
            0,
            layer(
                "PIX-1",
                "Layer 1",
                Some("DRW-1"),
                json!({"K": op, "lMD": DATE, "tf": {"p": [30, 20], "pv": [30, 20]}, "v": 4}),
            ),
        ),
        (
            "TXT-1",
            2,
            layer(
                "TXT-1",
                "Layer 2",
                Some("DRW-1"),
                json!({"fS": 100, "t": "Hi TC", "tf": {"p": [70, 52], "pv": [12.7, 6]}, "v": 5}),
            ),
        ),
    ];
    let scene1 = clip("SCN-1", "Scene 1", &["BG", "ROW-1"], json!({}));
    let layers2 = vec![
        background("BG2"),
        ("ROW-2", 10, layer("ROW-2", "Layer 1", None, json!({"dr": ["DRW-2"], "v": 3}))),
        (
            "PIX-2",
            0,
            layer(
                "PIX-2",
                "Layer 1",
                Some("DRW-2"),
                json!({"lMD": DATE, "tf": {"p": [48, 32], "pv": [48, 32]}, "v": 4}),
            ),
        ),
    ];
    let scene2 = clip("SCN-2", "Scene 2", &["BG2", "ROW-2"], json!({}));
    let lo1 = json!({"e": 4, "en": true, "md": 0, "s": 2, "v": 1});
    let lo2: Value = serde_json::from_str(NO_LOOP).unwrap();
    let es =
        edit_state(&[("SCN-1", lo1, true), ("SCN-2", lo2.clone(), false)], ["SCN-2", "ROW-2", "PIX-2", "DRW-2"], 4);
    let shared = vec![("PIX-1", "TEX-1", (10, 10, 40, 20)), ("PIX-2", "TEX-2", (30, 20, 36, 24))];
    let f = files(
        "Opacity",
        es,
        &["SCN-1", "SCN-2"],
        &["SCN-1", "SCN-2"],
        shared,
        &[],
        vec![
            ("SCN-1", scene1, layers, vec![drawing("DRW-1", "ROW-1", 1, 4, &["PIX-1", "TXT-1"])]),
            ("SCN-2", scene2, layers2, vec![drawing("DRW-2", "ROW-2", 4, 4, &["PIX-2"])]),
        ],
    );
    let opened = kept_as_written(&f);
    let p = &opened.project;
    let row = &p.scenes[0].layers[0];
    assert_eq!(row.blend, Blend::Mode(BlendMode::Darken));
    assert!((row.opacity - 0.6196581).abs() < 1e-6);
    // the bounce's out ease with its settings
    // (a drawing's layers are listed top first: the text over the band)
    let layer = &row.drawings[0].layers[1];
    let k = &layer.keyframes.channel("op").unwrap().keys[0].easing;
    assert_eq!((k.kind, k.mode), (EaseKind::Bounce, EaseMode::Out));
    assert!((k.bounciness - 0.7).abs() < 1e-6 && (k.first_bounce - 0.2).abs() < 1e-6);
    let text = row.drawings[0].layers[0].text.as_ref().unwrap();
    assert_eq!((text.text.as_str(), text.size), ("Hi TC", 100.0));
    // the second scene open at frame 4, its drawing from the frame it was made on
    assert_eq!((opened.state.scene, opened.state.frame), (1, 4));
    assert_eq!(p.scenes[1].layers[0].drawings[0].start, 4);
    // each scene keeps its own loop and onion skin in the file, whichever is open
    let bytes = write(p, &opened.state, NOW).unwrap();
    let es = super::tests::meta(&super::tests::tables(&unpack(&bytes).1["data"]), "eS");
    assert_eq!(es["pCS"][1]["lo"], json!({"e": 4, "en": true, "md": 0, "s": 2, "v": 1}));
    assert_eq!(es["pCS"][1]["oSE"], json!(true));
    assert_eq!(es["pCS"][3]["lo"], lo2);
}
