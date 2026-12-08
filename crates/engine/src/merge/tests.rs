use std::collections::HashSet;

use super::*;
use crate::audio::{Sound, SoundType};
use crate::bones::{Bone, Bones};
use crate::effects::Effect;
use crate::folders::FolderItem;
use crate::geom::Vec2;

/// A 200 × 100 project at `fps`: "Scene 1" holding transform layer "T" over "Walker" (its drawing
/// painted at (10, 10), parented to T, showing clip "Walk" through a symbol layer, a rig bound to
/// its painted layer) and a sound row of sound "Beat"; clip "Walk" in folder "F", which holds folder
/// "G".
fn source(fps: u32) -> Project {
    let mut p = Project::new("src", 200, 100, fps);
    let walk = p.new_clip("Walk", (200, 100), fps);
    let t = p.new_transform_row((200, 100));
    let mut walker = p.new_animation_layer("Walker");
    let mut d = p.new_drawing(1, 10);
    d.layers[0].pixels.paste(10, 10, 1, 1, &[255, 0, 0, 255]);
    let painted = d.layers[0].id;
    let symbol = p.new_symbol_layer("Layer 2", walk, Vec2::ZERO);
    d.layers.push(symbol);
    walker.drawings = vec![d];
    let mut bone = Bone::new("B1", -1, Vec2::ZERO);
    bone.bound_layers = vec![p.file.uuid(Kind::Object, painted)];
    let mut rig = Effect::new(p.new_id(), crate::effects::BONES);
    rig.kind = EffectKind::Bones(Bones { bones: vec![bone], ..Bones::default() });
    walker.effects.push(rig);
    let sound_id = p.new_id();
    p.sounds.push(Sound::new(sound_id, "Beat", SoundType::Wav, Vec::new()));
    let beat = p.new_sound_row("Beat", sound_id, 1, 10);
    let (tid, wid) = (t.id, walker.id);
    let scene = &mut p.scenes[0];
    scene.layers = vec![t, walker, beat];
    scene.hierarchy.add(tid, None, 0);
    scene.hierarchy.add(wid, Some(tid), 0);
    scene.settle_groups();
    let f = p.new_folder("F", None, 1);
    p.new_folder("G", Some(f), 1);
    p.move_to_folder(&[FolderItem::Clip(walk)], Some(f), 1);
    p
}

/// Every id the project's clips hold (clips, rows, drawings, layers), each once.
fn every_id(p: &Project) -> Vec<Id> {
    let mut out = Vec::new();
    for c in p.scenes.iter().chain(p.symbols.iter().map(|s| &*s.clip)) {
        out.push(c.id);
        for r in &c.layers {
            out.push(r.id);
            for d in &r.drawings {
                out.push(d.id);
                out.extend(d.layers.iter().map(|l| l.id));
            }
        }
    }
    out
}

#[test]
fn a_project_of_the_same_size_and_rate_comes_in_with_its_scenes_after_ours_and_every_link_kept() {
    let mut p = Project::new("ours", 200, 100, 24);
    let x = p.new_folder("X", None, 1);
    let src = source(24);
    let ours = p.scenes[0].id;
    let m = p.merge(src, Some(x), 5_000);
    assert_eq!((m.scenes, m.clips, m.sounds, m.videos, m.folders), (1, 1, 1, 0, 2));
    // the scene after ours, its name as it was; every id once
    assert_eq!(p.scenes.len(), 2);
    assert_eq!((p.scenes[0].id, p.scenes[1].name.as_str()), (ours, "Scene 1"));
    let ids = every_id(&p);
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
    // the symbol layer shows the clip that came in, the sound row plays the sound that came in
    let scene = &p.scenes[1];
    let walk = p.symbols.iter().find(|s| s.clip.name == "Walk").unwrap().clip.id;
    let walker = &scene.layers[1];
    assert_eq!(walker.drawings[0].layers[1].symbol.as_ref().unwrap().clip, walk);
    let beat = p.sounds.iter().find(|s| s.name == "Beat").unwrap().id;
    assert_eq!(scene.layers[2].drawings[0].layers[0].audio.as_ref().unwrap().sound, beat);
    // the painted pixel, the transform hierarchy over the new rows, the rig bound to the new layer
    assert_eq!(walker.drawings[0].layers[0].pixels.pixel(10, 10), [255, 0, 0, 255]);
    assert_eq!(scene.hierarchy.children_of(scene.layers[0].id), [walker.id]);
    let EffectKind::Bones(rig) = &walker.effects[0].kind else { panic!("no rig") };
    assert_eq!(rig.bones[0].bound_layers, [p.file.uuid(Kind::Object, walker.drawings[0].layers[0].id)]);
    // the folders with new ids: F (holding the clip and G) and the scene and sound loose, in X
    let f = p.folders.iter().find(|f| f.name == "F").unwrap();
    let g = p.folders.iter().find(|f| f.name == "G").unwrap();
    assert_eq!(f.children, [FolderItem::Folder(g.id), FolderItem::Clip(walk)]);
    let x = p.folder(x).unwrap();
    assert_eq!(x.children[0], FolderItem::Folder(f.id));
    assert!(x.children.contains(&FolderItem::Clip(scene.id)));
    assert!(x.children.contains(&FolderItem::Kept(p.file.uuid(Kind::Object, beat))));
    assert_eq!(x.modified, 5_000);
}

#[test]
fn a_project_of_another_rate_or_size_brings_its_scenes_as_clips_of_its_own_size() {
    let mut p = Project::new("ours", 200, 100, 24);
    let m = p.merge(source(12), None, 0);
    assert_eq!((m.scenes, m.clips), (0, 2));
    assert_eq!(p.scenes.len(), 1);
    let scene = p.symbols.iter().find(|s| s.clip.name == "Scene 1").unwrap();
    assert_eq!((scene.width, scene.height, scene.clip.fps), (200, 100, 12));
    // at the top, nothing in a folder but what the source's folders held
    let mut q = Project::new("ours", 320, 240, 24);
    q.merge(source(24), None, 0);
    assert_eq!(q.scenes.len(), 1);
    assert!(q.symbols.iter().any(|s| s.clip.name == "Scene 1" && (s.width, s.height) == (200, 100)));
    // the same project twice: everything twice, ids apart
    let mut r = Project::new("ours", 200, 100, 24);
    r.merge(source(24), None, 0);
    r.merge(source(24), None, 0);
    assert_eq!(r.scenes.len(), 3);
    let ids = every_id(&r);
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
}
