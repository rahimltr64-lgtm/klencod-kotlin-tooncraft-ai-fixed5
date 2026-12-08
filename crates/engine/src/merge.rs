//! One project taken into another, as the Library's import of a project file takes it: every clip
//! (its scenes and its own clips), video, sound and Library folder comes in with new ids, every
//! link between them followed (symbol layers to their clips, video and sound rows to their videos
//! and sounds, a video's clip to its video, the transform hierarchy, bones bound to layers, what
//! folders hold). Names are kept as they are (two clips may share one). The scenes join the
//! project's own after them when both projects have the same canvas size and frame rate; else they
//! come in as clips of their own size. Nothing is put into a scene.

use std::collections::HashMap;

use crate::effects::EffectKind;
use crate::folders::FolderItem;
use crate::project::{Clip, DEFAULT_FPS, Id, Project};
use crate::projfile::{Kind, random_uuid};
use crate::symbol::Symbol;

/// What a merge brought in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    /// Scenes put after the project's own, and clips (its own clips, and its scenes when they
    /// couldn't be scenes here).
    pub scenes: usize,
    pub clips: usize,
    pub videos: usize,
    pub sounds: usize,
    pub folders: usize,
}

/// A project's frame rate: its first scene's.
fn fps_of(p: &Project) -> u32 {
    p.scenes.first().map_or(DEFAULT_FPS, |c| c.fps)
}

/// The new ids given out, by the old.
struct Ids {
    map: HashMap<Id, Id>,
}

impl Ids {
    /// The new id of `old`, given now when it has none yet.
    fn of(&mut self, p: &mut Project, old: Id) -> Id {
        *self.map.entry(old).or_insert_with(|| p.new_id())
    }

    /// The new id of `old` when it has one (a link to something that didn't come along stays).
    fn get(&self, old: Id) -> Id {
        self.map.get(&old).copied().unwrap_or(old)
    }
}

impl Project {
    /// Project `src` taken into this one (see the module): the source's folders, and its clips,
    /// videos and sounds in no folder of its own, go into folder `into` (none: the top), which is
    /// marked changed at `now_ms`. What came in.
    pub fn merge(&mut self, src: Project, into: Option<Id>, now_ms: i64) -> Merged {
        self.merge_mapped(src, into, now_ms).0
    }

    /// As [`Project::merge`], with the new id of each of the source's clips, videos and sounds by
    /// its old one.
    pub fn merge_mapped(&mut self, src: Project, into: Option<Id>, now_ms: i64) -> (Merged, HashMap<Id, Id>) {
        let into = into.filter(|f| self.folder(*f).is_some());
        let as_scenes = (src.width, src.height) == (self.width, self.height) && fps_of(&src) == fps_of(self);
        let mut ids = Ids { map: HashMap::new() };
        // every clip's id first, so links between clips find them whatever the order
        for c in src.scenes.iter().chain(src.symbols.iter().map(|s| &*s.clip)) {
            ids.of(self, c.id);
        }
        for v in &src.videos {
            ids.of(self, v.id);
        }
        for s in &src.sounds {
            ids.of(self, s.id);
        }
        let Project { scenes, symbols, videos, sounds, folders, width, height, file: src_file, .. } = src;
        // the clips, each one's rows, drawings, layers and effects with new ids
        let mut layer_uuids: HashMap<String, Id> = HashMap::new();
        let mut renew = |p: &mut Project, ids: &mut Ids, mut clip: Clip| -> Clip {
            clip.id = ids.get(clip.id);
            p.renew_effects(&mut clip.paper.effects);
            let mut rows: HashMap<Id, Id> = HashMap::new();
            for row in &mut clip.layers {
                let was = row.id;
                row.id = p.new_id();
                rows.insert(was, row.id);
                layer_uuids.insert(src_file.uuid(Kind::Object, was), row.id);
                p.renew_effects(&mut row.effects);
                row.video = row.video.map(|v| ids.get(v));
                for d in &mut row.drawings {
                    d.id = p.new_id();
                    for l in &mut d.layers {
                        let was = l.id;
                        l.id = p.new_id();
                        layer_uuids.insert(src_file.uuid(Kind::Object, was), l.id);
                        p.renew_effects(&mut l.effects);
                        if let Some(u) = l.symbol.as_mut() {
                            u.clip = ids.get(u.clip);
                        }
                        if let Some(a) = l.audio.as_mut() {
                            a.sound = ids.get(a.sound);
                        }
                    }
                }
            }
            clip.hierarchy = clip.hierarchy.remapped(|id| Some(rows.get(&id).copied().unwrap_or(id)));
            clip
        };
        let mut scenes: Vec<Clip> = scenes.into_iter().map(|c| renew(self, &mut ids, c)).collect();
        let mut symbols: Vec<Symbol> = symbols
            .into_iter()
            .map(|s| Symbol { clip: renew(self, &mut ids, s.clip.into_clip()).into(), ..s })
            .collect();
        // bones bound to layers name them by their file names: the new layers' now
        let named: HashMap<String, String> =
            layer_uuids.iter().map(|(old, new)| (old.clone(), self.file.uuid(Kind::Object, *new))).collect();
        for clip in scenes.iter_mut().chain(symbols.iter_mut().map(|s| &mut *s.clip)) {
            for row in &mut clip.layers {
                let layers =
                    row.drawings.iter_mut().flat_map(|d| d.layers.iter_mut()).flat_map(|l| l.effects.iter_mut());
                for e in row.effects.iter_mut().chain(layers) {
                    if let EffectKind::Bones(rig) = &mut e.kind {
                        for b in &mut rig.bones {
                            for u in &mut b.bound_layers {
                                if let Some(n) = named.get(u) {
                                    *u = n.clone();
                                }
                            }
                        }
                    }
                }
            }
            clip.settle_groups();
        }
        // the videos and sounds, and each video's clip named after its video again
        let mut out = Merged { videos: videos.len(), sounds: sounds.len(), ..Merged::default() };
        let video_clips: Vec<(Id, Id)> = symbols
            .iter()
            .filter_map(|s| {
                let name =
                    src_file.uuid(Kind::Object, ids.map.iter().find(|(_, n)| **n == s.clip.id).map(|(o, _)| *o)?);
                let (video, _) = name.split_once('/')?;
                let v = videos.iter().find(|v| src_file.uuid(Kind::Object, v.id) == video)?;
                Some((s.clip.id, ids.get(v.id)))
            })
            .collect();
        // each video's and sound's file name then, and its new id, in their order
        let mut media: Vec<(String, Id)> = Vec::new();
        for mut v in videos {
            media.push((src_file.uuid(Kind::Object, v.id), ids.get(v.id)));
            v.id = ids.get(v.id);
            self.videos.push(v);
        }
        for mut s in sounds {
            media.push((src_file.uuid(Kind::Object, s.id), ids.get(s.id)));
            s.id = ids.get(s.id);
            s.video = s.video.map(|v| ids.get(v));
            self.sounds.push(s);
        }
        for (clip, video) in video_clips {
            let name = format!("{}/{}", self.file.uuid(Kind::Object, video), random_uuid());
            self.file.assign(Kind::Object, clip, name);
        }
        // the clips: the scenes after this project's own, or as clips of the source's size
        let came: Vec<(Id, Id)> = scenes
            .iter()
            .chain(symbols.iter().map(|s| &*s.clip))
            .filter_map(|c| Some((*ids.map.iter().find(|(_, n)| **n == c.id)?.0, c.id)))
            .collect();
        if as_scenes {
            out.scenes = scenes.len();
            self.scenes.extend(scenes);
        } else {
            symbols.splice(0..0, scenes.into_iter().map(|clip| Symbol { clip: clip.into(), width, height }));
        }
        out.clips = came.len() - out.scenes;
        self.symbols.extend(symbols);
        // the folders, with new ids, holding what they held
        let folder_ids: Vec<(Id, Id)> = folders.iter().map(|f| (f.id, self.new_id())).collect();
        let new_folder = |old: Id| folder_ids.iter().find(|(o, _)| *o == old).map(|(_, n)| *n);
        let new_media = |name: &str| media.iter().find(|(n, _)| n == name).map(|(_, id)| *id);
        let held: Vec<FolderItem> = folders.iter().flat_map(|f| f.children.iter().cloned()).collect();
        let mut made = Vec::with_capacity(folders.len());
        for mut f in folders {
            f.id = new_folder(f.id).unwrap_or(f.id);
            f.children = f
                .children
                .iter()
                .filter_map(|c| match c {
                    FolderItem::Clip(c) => Some(FolderItem::Clip(ids.get(*c))),
                    FolderItem::Folder(g) => new_folder(*g).map(FolderItem::Folder),
                    FolderItem::Kept(u) => new_media(u).map(|id| FolderItem::Kept(self.file.uuid(Kind::Object, id))),
                })
                .collect();
            made.push(f);
        }
        out.folders = made.len();
        // what no folder of the source held goes into the open folder: its folders, clips, videos
        // and sounds, in their order
        let mut loose: Vec<FolderItem> = Vec::new();
        for (old, new) in &folder_ids {
            if !held.contains(&FolderItem::Folder(*old)) {
                loose.push(FolderItem::Folder(*new));
            }
        }
        for (old, new) in &came {
            if !held.contains(&FolderItem::Clip(*old)) {
                loose.push(FolderItem::Clip(*new));
            }
        }
        for (name, id) in &media {
            if !held.contains(&FolderItem::Kept(name.clone())) {
                loose.push(FolderItem::Kept(self.file.uuid(Kind::Object, *id)));
            }
        }
        self.folders.extend(made);
        if let Some(t) = into.and_then(|t| self.folder_mut(t)) {
            for it in loose {
                t.put(it, now_ms);
            }
        }
        (out, ids.map)
    }
}

#[cfg(test)]
#[path = "merge/tests.rs"]
mod tests;
