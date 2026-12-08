//! A part of a project written as a project of its own, as the Library's Export writes it from the
//! Project tab: what the Library's selection names and everything that needs.
//!
//! The selection's folders bring what they hold, at any depth. Each clip brings the clips its symbol
//! layers show, in turn, the videos its video rows show and the sounds its sound rows play (a video's
//! own sound bringing its video). The selection's folders come with the folders inside them, each
//! holding only what came along; what no folder that came holds sits at the root. The project then
//! has no scene (opened, it gets an empty one).

use std::collections::HashSet;

use crate::folders::FolderItem;
use crate::project::{Clip, Id, Project};
use crate::projfile::Kind;

/// What a part of a project holds: its clips, videos, sounds and folders, by id, each once, in
/// the order they were reached.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Subset {
    pub clips: Vec<Id>,
    pub videos: Vec<Id>,
    pub sounds: Vec<Id>,
    pub folders: Vec<Id>,
}

/// `id` put at the end of `list` unless it is there; whether it went in.
fn add(list: &mut Vec<Id>, id: Id) -> bool {
    if list.contains(&id) {
        return false;
    }
    list.push(id);
    true
}

impl Project {
    /// The video or sound a folder's kept item names, by its file name.
    fn media_of(&self, uuid: &str) -> Option<FolderItemMedia> {
        let named = |id: Id| self.file.uuid(Kind::Object, id) == uuid;
        if let Some(v) = self.videos.iter().find(|v| named(v.id)) {
            return Some(FolderItemMedia::Video(v.id));
        }
        self.sounds.iter().find(|s| named(s.id)).map(|s| FolderItemMedia::Sound(s.id))
    }

    /// The part `picked` (the Library's selection: clips, videos and sounds, folders) names, with
    /// what it needs (see the module). Scenes picked are left out: the part has none.
    pub fn subset(&self, picked: &[FolderItem]) -> Subset {
        let mut out = Subset::default();
        // the selection, its folders opened up
        let mut items: Vec<FolderItem> = Vec::new();
        for item in picked {
            if let FolderItem::Folder(f) = item {
                if self.folder(*f).is_none() {
                    continue;
                }
                add(&mut out.folders, *f);
                items.extend(self.folder_contents(*f));
            } else {
                items.push(item.clone());
            }
        }
        let mut pending: Vec<Id> = Vec::new();
        for item in &items {
            match item {
                FolderItem::Clip(c) if self.symbol(*c).is_some() => {
                    if add(&mut out.clips, *c) {
                        pending.push(*c);
                    }
                }
                FolderItem::Kept(uuid) => match self.media_of(uuid) {
                    Some(FolderItemMedia::Video(v)) => {
                        add(&mut out.videos, v);
                    }
                    Some(FolderItemMedia::Sound(s)) => self.add_sound(&mut out, s),
                    None => {}
                },
                _ => {}
            }
        }
        self.add_needs(&mut out, pending);
        // the folders inside the selection's, at any depth
        let mut at = 0;
        while let Some(&f) = out.folders.get(at) {
            at += 1;
            let inner: Vec<Id> = self
                .folder(f)
                .map(|f| f.children.iter().filter_map(|c| if let FolderItem::Folder(g) = c { Some(*g) } else { None }))
                .into_iter()
                .flatten()
                .filter(|g| self.folder(*g).is_some())
                .collect();
            for g in inner {
                add(&mut out.folders, g);
            }
        }
        out
    }

    /// What content showing clips `clips` (through symbol layers), videos `videos` (through video
    /// rows) and playing sounds `sounds` needs, as a part of this project: those, and what they
    /// need in turn (see the module). No folder. Ids this project hasn't are left out.
    pub fn needed_by(&self, clips: &[Id], videos: &[Id], sounds: &[Id]) -> Subset {
        let mut out = Subset::default();
        let mut pending = Vec::new();
        for &c in clips {
            if self.symbol(c).is_some() && add(&mut out.clips, c) {
                pending.push(c);
            }
        }
        for &v in videos {
            if self.video(v).is_some() {
                add(&mut out.videos, v);
            }
        }
        for &s in sounds {
            self.add_sound(&mut out, s);
        }
        self.add_needs(&mut out, pending);
        out
    }

    /// What each clip of `pending` needs into `out`, and what those clips need in turn.
    fn add_needs(&self, out: &mut Subset, mut pending: Vec<Id>) {
        let mut at = 0;
        while let Some(&id) = pending.get(at) {
            at += 1;
            let Some(s) = self.symbol(id) else { continue };
            for clip in needs(&s.clip) {
                if self.symbol(clip).is_some() && add(&mut out.clips, clip) {
                    pending.push(clip);
                }
            }
            for row in &s.clip.layers {
                if let Some(v) = row.video.filter(|v| self.video(*v).is_some()) {
                    add(&mut out.videos, v);
                }
                for l in row.drawings.iter().flat_map(|d| &d.layers) {
                    if let Some(a) = &l.audio {
                        self.add_sound(out, a.sound);
                    }
                }
            }
        }
    }

    /// Sound `id` into `out` (a video's own sound with its video).
    fn add_sound(&self, out: &mut Subset, id: Id) {
        let Some(s) = self.sounds.iter().find(|s| s.id == id) else { return };
        add(&mut out.sounds, id);
        if let Some(v) = s.video.filter(|v| self.video(*v).is_some()) {
            add(&mut out.videos, v);
        }
    }

    /// This project cut down to `part`: no scenes; its clips, videos and sounds; its folders, each
    /// holding only what is in it. Everything keeps its id and its name in the file.
    pub fn subset_project(&self, part: &Subset) -> Project {
        let mut p = self.clone();
        p.scenes.clear();
        p.symbols.retain(|s| part.clips.contains(&s.clip.id));
        p.videos.retain(|v| part.videos.contains(&v.id));
        p.sounds.retain(|s| part.sounds.contains(&s.id));
        let media: HashSet<String> =
            part.videos.iter().chain(&part.sounds).map(|id| self.file.uuid(Kind::Object, *id)).collect();
        p.folders.retain(|f| part.folders.contains(&f.id));
        for f in &mut p.folders {
            f.children.retain(|c| match c {
                FolderItem::Clip(id) => part.clips.contains(id),
                FolderItem::Folder(id) => part.folders.contains(id),
                FolderItem::Kept(uuid) => media.contains(uuid),
            });
        }
        p
    }
}

/// A video or sound a folder holds.
enum FolderItemMedia {
    Video(Id),
    Sound(Id),
}

/// The clips `clip`'s symbol layers show.
fn needs(clip: &Clip) -> Vec<Id> {
    let mut out = Vec::new();
    for l in clip.layers.iter().flat_map(|r| &r.drawings).flat_map(|d| &d.layers) {
        if let Some(u) = &l.symbol {
            add(&mut out, u.clip);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{Sound, SoundType};
    use crate::geom::Vec2;
    use crate::projfile::{EditState, read, write};

    /// A project with clips "A" (showing "B" through a symbol layer and playing sound "Beat"), "B"
    /// (showing video "Film" through its clip "Film"), "C" alone and "D" in folder "F" (which holds
    /// folder "G", which holds "E"); folder "H" holds "C"; sound "Hum" loose.
    fn sample() -> (Project, [Id; 5], [Id; 3], [Id; 2], Id) {
        let mut p = Project::new("Big", 200, 100, 12);
        let [a, b, c, d, e] = ["A", "B", "C", "D", "E"].map(|n| p.new_clip(n, (40, 30), 12));
        let film = p.add_video("Film", std::sync::Arc::new(vec![1, 2, 3]), (8, 6), 12.0, 1.0).unwrap();
        let film_clip = p.new_video_clip(film, true).unwrap();
        let beat = p.new_id();
        p.sounds.push(Sound::new(beat, "Beat", SoundType::Wav, vec![0; 8]));
        let hum = p.new_id();
        p.sounds.push(Sound::new(hum, "Hum", SoundType::Wav, vec![0; 8]));
        // A shows B and plays Beat; B shows the video's clip
        let mut shows_b = p.new_drawing(1, 4);
        shows_b.layers.push(p.new_symbol_layer("B", b, Vec2::ZERO));
        let beat_row = p.new_sound_row("Beat", beat, 1, 4);
        let mut shows_film = p.new_drawing(1, 4);
        shows_film.layers.push(p.new_symbol_layer("Film", film_clip, Vec2::ZERO));
        let s = p.symbols.iter_mut().find(|s| s.clip.id == a).unwrap();
        s.clip.layers[0].drawings.push(shows_b);
        s.clip.layers.push(beat_row);
        let s = p.symbols.iter_mut().find(|s| s.clip.id == b).unwrap();
        s.clip.layers[0].drawings.push(shows_film);
        let f = p.new_folder("F", None, 1);
        let g = p.new_folder("G", Some(f), 1);
        let h = p.new_folder("H", None, 1);
        p.move_to_folder(&[FolderItem::Clip(d)], Some(f), 1);
        p.move_to_folder(&[FolderItem::Clip(e)], Some(g), 1);
        p.move_to_folder(&[FolderItem::Clip(c)], Some(h), 1);
        (p, [a, b, c, d, e], [f, g, h], [beat, hum], film)
    }

    #[test]
    fn a_clip_brings_the_clips_videos_and_sounds_it_needs() {
        let (p, [a, b, c, ..], _, [beat, hum], film) = sample();
        let film_clip = p.video_clip_of(film).unwrap();
        let part = p.subset(&[FolderItem::Clip(a)]);
        assert_eq!(part.clips, vec![a, b, film_clip]);
        assert_eq!(part.videos, vec![film]);
        // the film's own sound plays in its clip: it comes with the video
        let film_sound = p.video_sound(film).unwrap().id;
        assert_eq!(part.sounds, vec![beat, film_sound]);
        assert!(part.folders.is_empty());
        // C alone needs nothing more; a sound or video picked alone is all there is
        assert_eq!(p.subset(&[FolderItem::Clip(c)]).clips, vec![c]);
        let named = |id: Id| FolderItem::Kept(p.file.uuid(Kind::Object, id));
        let alone = p.subset(&[named(hum), named(film)]);
        assert_eq!((alone.clips.len(), alone.sounds.clone(), alone.videos.clone()), (0, vec![hum], vec![film]));
        // a scene picked is left out
        assert_eq!(p.subset(&[FolderItem::Clip(p.scenes[0].id)]), Subset::default());
    }

    #[test]
    fn copied_content_needs_its_clips_in_turn_and_comes_into_another_project_with_new_ids() {
        let (p, [a, b, _, d, _], _, [beat, hum], film) = sample();
        let film_clip = p.video_clip_of(film).unwrap();
        let film_sound = p.video_sound(film).unwrap().id;
        // a copied symbol layer showing A and a sound row playing Hum
        let part = p.needed_by(&[a], &[], &[hum]);
        assert_eq!(part.clips, vec![a, b, film_clip]);
        assert_eq!(part.videos, vec![film]);
        assert_eq!(part.sounds, vec![hum, beat, film_sound]);
        assert!(part.folders.is_empty());
        // a video row alone: the video; ids the project hasn't: nothing
        assert_eq!(p.needed_by(&[], &[film], &[]).videos, vec![film]);
        assert_eq!(p.needed_by(&[9999], &[9998], &[9997]), Subset::default());
        // taken into another project: new ids for each, the links between them followed, at the top
        let stash = p.subset_project(&p.needed_by(&[d], &[], &[]));
        let mut other = Project::new("Other", 50, 40, 24);
        let (_, map) = other.merge_mapped(stash.clone(), None, 0);
        let new_d = map[&d];
        assert!(other.symbol(new_d).is_some_and(|s| s.clip.name == "D"));
        assert_eq!(other.folder_items(None), vec![FolderItem::Clip(new_d)]);
        // again: another copy of its own
        let (_, again) = other.merge_mapped(stash, None, 0);
        assert_ne!(again[&d], new_d);
        assert_eq!(other.symbols.iter().filter(|s| s.clip.name == "D").count(), 2);
    }

    #[test]
    fn a_folder_brings_what_it_holds_and_the_folders_inside_it() {
        let (p, [a, _, c, d, e], [f, g, h], ..) = sample();
        let part = p.subset(&[FolderItem::Folder(f), FolderItem::Clip(a)]);
        assert_eq!(part.folders, vec![f, g]);
        assert!(part.clips.starts_with(&[d, e, a]), "{:?}", part.clips);
        assert!(!part.clips.contains(&c) && !part.folders.contains(&h));
        let cut = p.subset_project(&part);
        assert!(cut.scenes.is_empty());
        let names: Vec<&str> = cut.symbols.iter().map(|s| s.clip.name.as_str()).collect();
        assert_eq!(names, vec!["A", "B", "D", "E", "Film"]);
        assert_eq!(cut.folders.iter().map(|f| f.id).collect::<Vec<_>>(), vec![f, g]);
        // F holds G and D, G holds E; A and the rest sit at the root
        assert_eq!(cut.folder(f).unwrap().children, vec![FolderItem::Folder(g), FolderItem::Clip(d)]);
        assert_eq!(cut.folder(g).unwrap().children, vec![FolderItem::Clip(e)]);
        let root = cut.folder_items(None);
        assert!(root.contains(&FolderItem::Folder(f)) && root.contains(&FolderItem::Clip(a)));
        // a folder picked inside an unpicked one sits at the root
        let inner = p.subset_project(&p.subset(&[FolderItem::Folder(g)]));
        assert_eq!(inner.folder_items(None), vec![FolderItem::Folder(g)]);
    }

    #[test]
    fn the_part_written_and_read_back_holds_its_clips_and_no_scene() {
        let (p, [a, ..], ..) = sample();
        // a project as made, and as read from its file (what the file held of the rest left out)
        let read_in = read(&write(&p, &EditState::default(), 0).unwrap()).unwrap().project;
        let a_read = read_in.symbols.iter().find(|s| s.clip.name == "A").unwrap().clip.id;
        let from_file = read_in.subset_project(&read_in.subset(&[FolderItem::Clip(a_read)]));
        let (bytes, _) = crate::projfile::write_cleaned(&from_file, &EditState::default(), 0).unwrap();
        let opened = read(&bytes).unwrap();
        assert!(opened.project.scenes.is_empty());
        assert!(!opened.skipped.iter().any(|(what, _)| what.contains("missing")), "{:?}", opened.skipped);
        assert_eq!(opened.project.symbols.len(), 3);
        let zip = crate::projfile::ZipReader::new(&bytes).unwrap();
        let scene = p.file.uuid(Kind::Object, p.scenes[0].id);
        assert!(!zip.names().any(|n| n.contains(&scene)), "the scene's files are left out");
        let cut = p.subset_project(&p.subset(&[FolderItem::Clip(a)]));
        let bytes = write(&cut, &EditState::default(), 0).unwrap();
        let back = read(&bytes).unwrap().project;
        assert!(back.scenes.is_empty());
        let mut names: Vec<String> = back.symbols.iter().map(|s| s.clip.name.clone()).collect();
        names.sort();
        assert_eq!(names, vec!["A", "B", "Film"]);
        assert_eq!(back.videos.len(), 1);
        assert_eq!(back.sounds.iter().filter(|s| s.video.is_none()).count(), 1);
        // A still shows B, B the film's clip
        let shows = |p: &Project, clip: &str| -> Vec<String> {
            let c = &p.symbols.iter().find(|s| s.clip.name == clip).unwrap().clip;
            needs(c).into_iter().filter_map(|id| p.symbol(id).map(|s| s.clip.name.clone())).collect()
        };
        assert_eq!(shows(&back, "A"), vec!["B"]);
        assert_eq!(shows(&back, "B"), vec!["Film"]);
    }
}
