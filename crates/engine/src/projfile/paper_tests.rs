//! The paper's row in project files: its name, lock, effects and colour keys, and the rows of
//! keyframe mode hidden under it.

use serde_json::{Value, json};

use super::ids::Kind;
use super::tests::{NOW, records, sample, unpack};
use super::*;
use crate::colour::Rgba;
use crate::easing::{EaseKind, Easing};
use crate::effects::{self, Effect, EffectKind};
use crate::keyframes::{KeyValue, RGB};
use crate::project::{Id, PAPER_COLOUR, PAPER_NAME, Project};

/// The first scene's paper record and every layer record of its database, by UUID.
fn paper_of(p: &Project, bytes: &[u8]) -> (Value, std::collections::HashMap<String, (i64, Value)>) {
    let (_, files) = unpack(bytes);
    let uuid = p.file.uuid(Kind::Object, p.scenes[0].id);
    let scene = records(&files[&format!("Animations/{uuid}.tsanim")]);
    let paper = scene.layers.values().find(|(kind, _)| *kind == 11).map(|(_, j)| j.clone()).unwrap();
    (paper, scene.layers)
}

fn rgb(r: f32, g: f32, b: f32) -> KeyValue {
    KeyValue::Other(json!({"r": r, "g": g, "b": b}))
}

/// A project whose first scene's paper is renamed, locked, carries a blur and a chroma key, and
/// has its colour keyed from blue on frame 1 to red on frame 11.
fn with_paper() -> (Project, EditState) {
    let (mut p, state) = sample();
    let mut blur = Effect::new(p.new_id(), effects::GAUSSIAN_BLUR);
    blur.kind = EffectKind::GaussianBlur { radius: 7.0, clip_to_bounds: false };
    let key = Effect::new(p.new_id(), effects::CHROMA_KEY);
    let paper = &mut p.scenes[0].paper;
    paper.name = "Sky".into();
    paper.locked = true;
    paper.effects = vec![blur, key];
    let linear = Easing::new(EaseKind::Linear);
    let c = paper.keyframes.channel_mut(PAPER_COLOUR, RGB).unwrap();
    c.set(0, rgb(0.0, 0.0, 1.0), &linear);
    c.set(10, rgb(1.0, 0.0, 0.0), &linear);
    (p, state)
}

#[test]
fn the_papers_name_lock_effects_and_colour_keys_are_written_as_the_app_keeps_them() {
    let (p, state) = with_paper();
    let bytes = write(&p, &state, NOW).unwrap();
    let (paper, layers) = paper_of(&p, &bytes);
    let uuid = p.file.uuid(Kind::Background, p.scenes[0].id);
    assert_eq!((&paper["Na"], &paper["Lo"], &paper["Id"]), (&json!("Sky"), &json!(true), &json!(uuid)));
    // its effects listed in order, each its own record carried by the paper
    let fx: Vec<String> = p.scenes[0].paper.effects.iter().map(|e| p.file.uuid(Kind::Object, e.id)).collect();
    assert_eq!(paper["Ef"], json!(fx));
    assert_eq!(layers[&fx[0]].0, effects::GAUSSIAN_BLUR);
    assert_eq!(layers[&fx[1]].0, effects::CHROMA_KEY);
    for id in &fx {
        assert_eq!(layers[id].1["LI"], json!(uuid));
    }
    assert_eq!(layers[&fx[0]].1["r"].as_f64(), Some(7.0));
    // the colour's keys under `co`, of RGB colours, from the scene's first frame at 0
    let k = paper["K"].as_array().unwrap();
    assert_eq!(k[0], json!("co"));
    assert_eq!((&k[1]["f"], &k[1]["t"]), (&json!([0, 10]), &json!(5)));
    assert_eq!(k[1]["v"][1], json!({"r": 1.0, "g": 0.0, "b": 0.0}));
    // read back: the same paper (the effects' ids made anew)
    let back = read(&bytes).unwrap().project;
    let (was, now) = (&p.scenes[0].paper, &back.scenes[0].paper);
    assert_eq!((&now.name, now.locked, &now.keyframes), (&was.name, was.locked, &was.keyframes));
    let kinds = |l: &[Effect]| l.iter().map(|e| (e.name.clone(), e.kind.clone(), e.visible)).collect::<Vec<_>>();
    assert_eq!(kinds(&now.effects), kinds(&was.effects));
    // the colour at its frames: blue (mixed in OKLab, within a hair), halfway, red, red after
    let c = |f: u32| back.scenes[0].paper_colour_at(f);
    let blue = c(1);
    assert!(blue.r < 1e-4 && blue.g < 1e-4 && blue.b > 0.9999, "{blue:?}");
    assert_eq!(c(11), Rgba::new(1.0, 0.0, 0.0, 1.0));
    assert_eq!(c(40), c(11));
    let mid = c(6);
    assert!(mid.r > 0.1 && mid.b > 0.1 && mid.r < 0.9, "{mid:?}");
    // the second scene's plain paper: none of it written
    let (_, files) = unpack(&bytes);
    let second = p.file.uuid(Kind::Object, p.scenes[1].id);
    let s2 = records(&files[&format!("Animations/{second}.tsanim")]);
    let plain = s2.layers.values().find(|(k, _)| *k == 11).map(|(_, j)| j.clone()).unwrap();
    assert!(plain.get("Ef").is_none() && plain.get("K").is_none(), "{plain}");
    assert_eq!((&plain["Na"], &plain["Lo"]), (&json!(PAPER_NAME), &json!(false)));
}

#[test]
fn a_read_paper_is_written_as_read_and_its_changes_over_it() {
    let (p, state) = with_paper();
    let bytes = write(&p, &state, NOW).unwrap();
    let back = read(&bytes).unwrap();
    // unchanged: the same record and effect records
    let again = write(&back.project, &back.state, NOW).unwrap();
    let ((was, was_layers), (now, now_layers)) = (paper_of(&p, &bytes), paper_of(&back.project, &again));
    assert_eq!(was, now);
    assert_eq!(was_layers.len(), now_layers.len());
    // the blur taken off, unlocked, its old name, its keys gone: written over the record
    let mut edited = back.project.clone();
    let gone = edited.scenes[0].paper.effects.remove(0).id;
    let kept = edited.scenes[0].paper.effects[0].id;
    let paper = &mut edited.scenes[0].paper;
    paper.locked = false;
    paper.name = PAPER_NAME.into();
    paper.keyframes = Default::default();
    let bytes = write(&edited, &back.state, NOW).unwrap();
    let (rec, layers) = paper_of(&edited, &bytes);
    assert!(rec.get("Lo").is_none() && rec.get("K").is_none(), "{rec}");
    assert_eq!(rec["Na"], json!(PAPER_NAME));
    assert_eq!(rec["Ef"], json!([edited.file.uuid(Kind::Object, kept)]));
    assert!(!layers.contains_key(&edited.file.uuid(Kind::Object, gone)));
    // and the last effect off: no list at all
    edited.scenes[0].paper.effects.clear();
    let bytes = write(&edited, &back.state, NOW).unwrap();
    let (rec, layers) = paper_of(&edited, &bytes);
    assert!(rec.get("Ef").is_none(), "{rec}");
    assert!(!layers.contains_key(&edited.file.uuid(Kind::Object, kept)));
    let back = read(&bytes).unwrap().project;
    assert_eq!(back.scenes[0].paper, crate::project::Paper::default());
}

#[test]
fn a_first_paper_records_inline_colour_keys_are_its_keys_and_stop_taking_over_once_changed() {
    // a paper of the first record: its colour inline, keyed from grey to green
    let (p, state) = sample();
    let bytes = write(&p, &state, NOW).unwrap();
    let inline = json!({"v": 1, "k": [
        {"v": 1, "f": 0, "vl": {"r": 0.5, "g": 0.5, "b": 0.5}, "e": {"md": 2, "tp": 0}},
        {"v": 1, "f": 4, "vl": {"r": 0.0, "g": 1.0, "b": 0.0}, "e": {"md": 2, "tp": 0}},
    ]});
    let older = super::tests::with_layer_records(
        &bytes,
        |_, kind, j| {
            if kind == 11 {
                j["v"] = json!(1);
                j["co"] = inline.clone();
                j["if"] = json!(false);
                j["iS"] = json!(false);
            }
        },
        Vec::new(),
    );
    let back = read(&older).unwrap();
    let scene = &back.project.scenes[0];
    assert_eq!(scene.background, Rgba::new(0.5, 0.5, 0.5, 1.0));
    assert_eq!(scene.paper_colour_at(5), Rgba::new(0.0, 1.0, 0.0, 1.0));
    let ch = scene.paper.keyframes.channel(PAPER_COLOUR).unwrap();
    assert_eq!((ch.kind, ch.keys.iter().map(|k| k.frame).collect::<Vec<_>>()), (RGB, vec![0, 4]));
    // written unchanged: its inline colour as it was, no `K`
    let (rec, _) = paper_of(&back.project, &write(&back.project, &back.state, NOW).unwrap());
    assert_eq!((&rec["v"], &rec["co"]), (&json!(1), &inline));
    assert!(rec.get("K").is_none(), "{rec}");
    // its keys changed: in `K`, the inline colour its plain one alone (so it can't take over)
    let mut edited = back.project.clone();
    let linear = Easing::new(EaseKind::Linear);
    edited.scenes[0].paper.keyframes.channel_mut(PAPER_COLOUR, RGB).unwrap().set(8, rgb(1.0, 1.0, 0.0), &linear);
    let bytes = write(&edited, &back.state, NOW).unwrap();
    let (rec, _) = paper_of(&edited, &bytes);
    assert_eq!(rec["co"]["k"].as_array().map(Vec::len), Some(1));
    assert_eq!(rec["co"]["k"][0]["vl"], json!({"r": 0.5, "g": 0.5, "b": 0.5}));
    assert_eq!(rec["K"][1]["f"], json!([0, 4, 8]));
    let again = read(&bytes).unwrap().project;
    assert_eq!(again.scenes[0].paper.keyframes, edited.scenes[0].paper.keyframes);
}

#[test]
fn rows_hidden_under_the_paper_are_kept_by_the_papers_id() {
    let (p, state) = with_paper();
    let clip = p.scenes[0].id;
    let blur = p.scenes[0].paper.effects[0].id;
    let tracks = vec![(
        clip,
        vec![
            KeptTrack { owner: clip, channel: "co".into() },
            KeptTrack { owner: blur, channel: "property_group".into() },
        ],
    )];
    let state = EditState { hidden_tracks: tracks, ..state };
    let bytes = write(&p, &state, NOW).unwrap();
    // as the app keeps them: the paper's UUID, its own row's owner the paper too
    let es = super::tests::meta(&super::tests::tables(&unpack(&bytes).1["data"]), "eS");
    let paper = p.file.uuid(Kind::Background, clip);
    assert_eq!(es["hC"][0], json!(paper));
    let owners: Vec<&str> = es["hC"][1].as_array().unwrap().iter().map(|t| t["l"].as_str().unwrap()).collect();
    assert!(owners.contains(&paper.as_str()) && owners.contains(&p.file.uuid(Kind::Object, blur).as_str()));
    // read back onto the paper and its effect
    let back = read(&bytes).unwrap();
    let clip = back.project.scenes[0].id;
    let blur = back.project.scenes[0].paper.effects[0].id;
    let (row, list) = &back.state.hidden_tracks[0];
    assert_eq!(*row, clip);
    let mut got: Vec<(Id, &str)> = list.iter().map(|t| (t.owner, t.channel.as_str())).collect();
    got.sort();
    let mut want = vec![(clip, "co"), (blur, "property_group")];
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn a_duplicated_symbols_paper_effects_take_new_ids() {
    let mut p = Project::new("t", 32, 24, 12);
    let id = p.new_clip("Clip", (32, 24), 12);
    let fx = Effect::new(p.new_id(), effects::STROKE);
    let was = fx.id;
    p.symbols[0].clip.paper.effects.push(fx);
    let copy = p.duplicate_symbol(id).unwrap();
    let copied = &p.symbol(copy).unwrap().clip.paper.effects;
    assert_eq!(copied.len(), 1);
    assert_ne!(copied[0].id, was);
    assert_eq!(copied[0].kind, p.symbol(id).unwrap().clip.paper.effects[0].kind);
}
