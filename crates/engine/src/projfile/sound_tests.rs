//! Sound rows, their pieces and the sound files in project files.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};

use super::ids::Kind;
use super::sqlite::{self, Value as Cell};
use super::tests::{pack, rich_project};
use super::zip::ZipReader;
use super::*;
use crate::audio::{Pcm, Sound, SoundType, VOLUME, to_i16, wav};
use crate::easing::Easing;
use crate::keyframes::{Channel, FLOAT, KeyValue};
use crate::project::Project;

pub(super) const NOW: i64 = 1_763_028_000;

/// A project file's files by their path in its folder.
pub(super) fn unpack(bytes: &[u8]) -> HashMap<String, Vec<u8>> {
    let zip = ZipReader::new(bytes).unwrap();
    let names: Vec<String> = zip.names().map(str::to_owned).collect();
    let folder = names[0].trim_end_matches('/').to_owned();
    names
        .iter()
        .filter(|n| !n.ends_with('/'))
        .map(|n| (n[folder.len() + 1..].to_owned(), zip.read(n).unwrap()))
        .collect()
}

/// A scene database's layer records (kind and JSON) and drawing records, by UUID.
pub(super) fn records(bytes: &[u8]) -> (HashMap<String, (i64, Value)>, HashMap<String, Value>) {
    let db = sqlite::open(bytes).unwrap();
    let json = |c: &Cell| serde_json::from_slice::<Value>(c.as_bytes()?).ok();
    let layers = db
        .table("layers")
        .unwrap()
        .rows
        .iter()
        .filter_map(|r| Some((r[0].as_text()?.to_owned(), (r[1].as_int()?, json(&r[2])?))))
        .collect();
    let drawings = db
        .table("drawings")
        .unwrap()
        .rows
        .iter()
        .filter_map(|r| Some((r[0].as_text()?.to_owned(), json(&r[1])?)))
        .collect();
    (layers, drawings)
}

pub(super) fn table(bytes: &[u8], name: &str) -> Vec<Vec<Cell>> {
    sqlite::open(bytes).unwrap().table(name).unwrap().rows
}

/// A second of a 441 Hz sine at 44.1 kHz, one channel, as a WAV file.
fn tone() -> Vec<u8> {
    let samples =
        (0..44_100).map(|n| to_i16(0.5 * (2.0 * std::f32::consts::PI * 441.0 * n as f32 / 44_100.0).sin())).collect();
    wav::encode(&Pcm::new(44_100, 1, samples))
}

#[test]
fn a_sound_row_read_and_written_unchanged_is_as_it_was() {
    let files = rich_project();
    let opened = read(&pack(&files)).unwrap();
    let p = &opened.project;
    // the sound: its facts as kept (its bytes aren't a sound we read)
    assert_eq!(p.sounds.len(), 1);
    let s = &p.sounds[0];
    assert_eq!((s.name.as_str(), s.kind, s.channels, s.rate, s.duration), ("Beat", SoundType::Wav, 2, 44_100, 1.0));
    assert_eq!(s.bytes.as_slice(), b"RIFF sound");
    assert!(s.pcm.is_none());
    // the row: a sound row, its drawing from frame 1 to 9 holding the piece
    let row = p.scenes[0].layers.iter().find(|r| r.sound).unwrap();
    assert_eq!((row.name.as_str(), row.muted, row.drawings.len()), ("Audio", false, 1));
    let d = &row.drawings[0];
    assert_eq!((d.start, d.length, d.layers.len()), (1, 9, 1));
    // the older form: its volume (1 dB) the first key of a channel of one key
    let a = d.layers[0].audio.as_ref().unwrap();
    assert_eq!((a.sound, a.offset, a.volume), (s.id, 0, 1.0));
    assert!(d.layers[0].keyframes.channel(VOLUME).is_none());
    assert!(!d.layers[0].is_pixel());
    // written as it is: its records, its files and its row of the sounds' table, byte for byte
    let written = unpack(&write(p, &opened.state, NOW).unwrap());
    let (before, before_d) = records(&files["Animations/SCN-1.tsanim"]);
    let (after, after_d) = records(&written["Animations/SCN-1.tsanim"]);
    for id in ["SND-1", "AUD-L"] {
        assert_eq!(after.get(id), before.get(id), "{id}");
    }
    assert_eq!(after_d.get("DRW-S"), before_d.get("DRW-S"));
    for path in ["Audio/AUD-1", "Audio/AUD-1.wav"] {
        assert_eq!(written[path], files[path], "{path}");
    }
    assert_eq!(
        table(&written["data"], "res_audio_clips"),
        vec![vec![Cell::Text("AUD-1".into()), Cell::Text("wav".into())]]
    );
}

#[test]
fn a_new_sound_and_its_row_are_written_and_read_back() {
    let mut p = Project::new("Song", 64, 48, 24);
    let id = p.new_id();
    let mut sound = Sound::new(id, "Tone", SoundType::Wav, tone());
    assert_eq!((sound.channels, sound.rate, sound.duration), (1, 44_100, 1.0));
    assert!(sound.pcm.is_some() && sound.peaks.is_some());
    sound.name = "Tone".into();
    p.sounds.push(sound);
    let mut row = p.new_sound_row("Tone", id, 3, 24);
    {
        let a = row.drawings[0].layers[0].audio.as_mut().unwrap();
        a.offset = 12;
        a.volume = -6.0;
    }
    row.muted = true;
    p.scenes[0].layers.insert(0, row);
    let bytes = write(&p, &EditState::default(), NOW).unwrap();
    let files = unpack(&bytes);
    let uuid = p.file.uuid(Kind::Object, id);
    // the file as taken in, its facts beside it, its row in the sounds' table
    assert_eq!(files[&format!("Audio/{uuid}.wav")], tone());
    let meta: Value = serde_json::from_slice(&files[&format!("Audio/{uuid}")]).unwrap();
    assert_eq!(
        (&meta["v"], &meta["id"], &meta["na"], &meta["fT"], &meta["cC"], &meta["sR"], &meta["du"]),
        (&json!(1), &json!(uuid), &json!("Tone"), &json!("wav"), &json!(1), &json!(44_100), &json!(1.0))
    );
    assert_eq!(
        table(&files["data"], "res_audio_clips"),
        vec![vec![Cell::Text(uuid.clone()), Cell::Text("wav".into())]]
    );
    // the row (a standard row that is a sound row), its drawing and its piece (kind 9)
    let scene = p.file.uuid(Kind::Object, p.scenes[0].id);
    let (layers, drawings) = records(&files[&format!("Animations/{scene}.tsanim")]);
    let row = &p.scenes[0].layers[0];
    let (kind, r) = &layers[&p.file.uuid(Kind::Object, row.id)];
    assert_eq!((*kind, &r["iA"], &r["mu"]), (10, &json!(true), &json!(true)));
    let d = &drawings[&p.file.uuid(Kind::Object, row.drawings[0].id)];
    assert_eq!((&d["s"], &d["e"]), (&json!(3), &json!(26)));
    let (kind, l) = &layers[&p.file.uuid(Kind::Object, row.drawings[0].layers[0].id)];
    assert_eq!(*kind, 9);
    assert_eq!((&l["v"], &l["aC"]), (&json!(2), &json!({"v": 1, "id": uuid, "fT": "wav"})));
    assert_eq!((&l["vo"], &l["sO"]), (&json!(-6), &json!(12)));
    // no video, no keys
    assert!(l.get("vC").is_none() && l.get("K").is_none());
    // read back: the same sound (decoded again), row and piece
    let back = read(&bytes).unwrap().project;
    assert_eq!(back.sounds.len(), 1);
    assert_eq!(back.sounds[0].pcm, p.sounds[0].pcm);
    let row = &back.scenes[0].layers[0];
    assert!(row.sound && row.muted);
    let a = row.drawings[0].layers[0].audio.as_ref().unwrap();
    assert_eq!((a.sound, a.offset, a.volume), (back.sounds[0].id, 12, -6.0));
    // and written again, nothing changes
    assert!(write(&back, &EditState::default(), NOW).unwrap() == write(&back, &EditState::default(), NOW).unwrap());
}

#[test]
fn edits_to_a_sound_row_write_over_only_what_changed() {
    let files = rich_project();
    let opened = read(&pack(&files)).unwrap();
    let mut p = opened.project.clone();
    {
        let row = p.scenes[0].layers.iter_mut().find(|r| r.sound).unwrap();
        row.muted = true;
        let l = &mut row.drawings[0].layers[0];
        let a = l.audio.as_mut().unwrap();
        a.offset = 6;
        // the volume keyed: 0 dB at its first frame, −12 at its fifth
        let mut c = Channel::new(VOLUME, FLOAT);
        c.set(0, KeyValue::Float(0.0), &Easing::default());
        c.set(4, KeyValue::Float(-12.0), &Easing::default());
        l.keyframes.channels.push(c);
    }
    p.sounds[0].name = "Drums".into();
    let written = unpack(&write(&p, &opened.state, NOW).unwrap());
    let (before, _) = records(&files["Animations/SCN-1.tsanim"]);
    let (after, _) = records(&written["Animations/SCN-1.tsanim"]);
    let (row, row_was) = (&after["SND-1"].1, &before["SND-1"].1);
    assert_eq!(row["mu"], json!(true));
    for key in ["iA", "Na", "op", "bM", "dr"] {
        assert_eq!(row[key], row_was[key], "{key}");
    }
    // the older record, its volume keyed now, written in the current form: the volume a number,
    // its keys the layer's
    let (l, l_was) = (&after["AUD-L"].1, &before["AUD-L"].1);
    assert_eq!((&l["sO"], &l["v"], &l["vo"]), (&json!(6), &json!(2), &json!(1)));
    assert_eq!(l["K"][0], json!("v"));
    assert_eq!((&l["K"][1]["f"], &l["K"][1]["v"]), (&json!([0, 4]), &json!([0, -12])));
    assert_eq!((&l["aC"], &l["Na"], &l["vC"]), (&l_was["aC"], &l_was["Na"], &l_was["vC"]));
    // the renamed sound's facts: its name and date, the rest as it was; its file as it was
    let meta: Value = serde_json::from_slice(&written["Audio/AUD-1"]).unwrap();
    assert_eq!((&meta["na"], &meta["sR"], &meta["cC"]), (&json!("Drums"), &json!(44_100), &json!(2)));
    assert_eq!(written["Audio/AUD-1.wav"], files["Audio/AUD-1.wav"]);
    // read back, the keyed volume comes back as keys
    let back = read(&pack(&written)).unwrap().project;
    let l = &back.scenes[0].layers.iter().find(|r| r.sound).unwrap().drawings[0].layers[0];
    assert_eq!(l.keyframes.float_at(VOLUME, 2), Some(-6.0));
    assert_eq!(l.audio.as_ref().map(|a| (a.offset, a.volume)), Some((6, 1.0)));
}

#[test]
fn a_deleted_sound_takes_its_files_and_row_with_it() {
    let files = rich_project();
    let opened = read(&pack(&files)).unwrap();
    let mut p = opened.project.clone();
    p.scenes[0].layers.retain(|r| !r.sound);
    p.sounds.clear();
    let written = unpack(&write(&p, &opened.state, NOW).unwrap());
    assert!(!written.contains_key("Audio/AUD-1") && !written.contains_key("Audio/AUD-1.wav"));
    assert!(table(&written["data"], "res_audio_clips").is_empty());
    let (after, after_d) = records(&written["Animations/SCN-1.tsanim"]);
    assert!(!after.contains_key("SND-1") && !after.contains_key("AUD-L") && !after_d.contains_key("DRW-S"));
    // the other files stay
    assert_eq!(written["Videos/VID-1.mov"], files["Videos/VID-1.mov"]);
}

#[test]
fn a_sound_row_naming_a_sound_not_read_is_kept_whole() {
    let mut files = rich_project();
    files.remove("Audio/AUD-1.wav");
    let opened = read(&pack(&files)).unwrap();
    assert!(opened.project.sounds.is_empty());
    assert!(opened.project.scenes[0].layers.iter().all(|r| !r.sound));
    let skipped: HashMap<&str, usize> = opened.skipped.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    assert_eq!(skipped.get("missing sound file"), Some(&1));
    assert_eq!(skipped.get("sound row of sounds not read"), Some(&1));
    // written back as it was
    let written = unpack(&write(&opened.project, &opened.state, NOW).unwrap());
    let (before, _) = records(&files["Animations/SCN-1.tsanim"]);
    let (after, _) = records(&written["Animations/SCN-1.tsanim"]);
    for id in ["SND-1", "AUD-L"] {
        assert_eq!(after.get(id), before.get(id), "{id}");
    }
    assert_eq!(written["Audio/AUD-1"], files["Audio/AUD-1"]);
    assert_eq!(table(&written["data"], "res_audio_clips").len(), 1);
}

#[test]
fn other_kinds_of_sound_are_kept_with_their_facts_until_decoded() {
    let mut p = Project::new("Song", 64, 48, 24);
    let id = p.new_id();
    let mut s = Sound::new(id, "Song", SoundType::M4a, b"\0\0\0\x20ftypM4A ".to_vec());
    assert!(s.pcm.is_none());
    // the system hands in its samples: its facts and summary follow
    s.set_pcm(Pcm::new(48_000, 2, vec![0; 96_000]));
    assert_eq!((s.channels, s.rate, s.duration), (2, 48_000, 1.0));
    assert_eq!(s.peaks.as_ref().map(|k| k.buckets.len()), Some(188));
    p.sounds.push(s);
    let row = p.new_sound_row("Song", id, 1, 24);
    p.scenes[0].layers.insert(0, row);
    let files = unpack(&write(&p, &EditState::default(), NOW).unwrap());
    let uuid = p.file.uuid(Kind::Object, id);
    assert!(files.contains_key(&format!("Audio/{uuid}.m4a")));
    assert_eq!(table(&files["data"], "res_audio_clips")[0][1], Cell::Text("m4a".into()));
    let _ = Arc::clone(p.sounds[0].pcm.as_ref().unwrap());
}
