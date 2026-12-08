//! The Library's folders: one tree over the project's clips (and the resources it keeps without
//! showing them), shared by all of the Library's tabs. A folder holds clips and other folders; what
//! no folder holds sits at the root. Putting something in or taking it out marks that folder
//! changed now; renaming doesn't.
//!
//! Every walk down the tree keeps track of where it has been, so a tree a file got wrong (a folder
//! inside itself) never hangs it.

use std::collections::HashSet;

use crate::project::{Id, Project};

/// The name a new folder gets.
pub const NEW_FOLDER_NAME: &str = "Unnamed";

/// What a folder can hold.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FolderItem {
    /// One of the project's clips (a symbol clip, or a scene).
    Clip(Id),
    Folder(Id),
    /// A resource the project keeps without showing it (a video, a sound, a clip it couldn't
    /// read), by its UUID.
    Kept(String),
}

/// One folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Folder {
    pub id: Id,
    /// As typed: it may be empty.
    pub name: String,
    /// When something last went in or came out, in milliseconds since 1970 (UTC).
    pub modified: i64,
    /// When it was made, in seconds since 1970 (UTC).
    pub created: i64,
    /// What it holds, each once, in the order it went in.
    pub children: Vec<FolderItem>,
}

impl Folder {
    pub fn new(id: Id, name: &str, now_ms: i64) -> Folder {
        Folder { id, name: name.to_owned(), modified: now_ms, created: now_ms.div_euclid(1000), children: Vec::new() }
    }

    pub(crate) fn put(&mut self, item: FolderItem, now_ms: i64) {
        if !self.children.contains(&item) {
            self.children.push(item);
            self.modified = now_ms;
        }
    }

    fn take(&mut self, item: &FolderItem, now_ms: i64) -> bool {
        let before = self.children.len();
        self.children.retain(|c| c != item);
        let taken = self.children.len() != before;
        if taken {
            self.modified = now_ms;
        }
        taken
    }
}

impl Project {
    pub fn folder(&self, id: Id) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }

    pub(crate) fn folder_mut(&mut self, id: Id) -> Option<&mut Folder> {
        self.folders.iter_mut().find(|f| f.id == id)
    }

    /// Whether `item` is still in the project (a folder or clip of ours; anything kept is).
    pub fn holds_item(&self, item: &FolderItem) -> bool {
        match item {
            FolderItem::Clip(id) => self.symbol(*id).is_some() || self.scenes.iter().any(|c| c.id == *id),
            FolderItem::Folder(id) => self.folder(*id).is_some(),
            FolderItem::Kept(_) => true,
        }
    }

    /// The folder holding `item` (the last one listing it, should a file list it in two); none at
    /// the root.
    pub fn parent_folder(&self, item: &FolderItem) -> Option<Id> {
        self.folders.iter().rev().find(|f| f.children.contains(item)).map(|f| f.id)
    }

    /// What `folder` holds that is still in the project, or with none, what sits at the root: the
    /// folders no folder holds, then the clips and kept resources no folder holds.
    pub fn folder_items(&self, folder: Option<Id>) -> Vec<FolderItem> {
        match folder {
            Some(id) => self
                .folder(id)
                .map(|f| f.children.iter().filter(|c| self.holds_item(c)).cloned().collect())
                .unwrap_or_default(),
            None => {
                let held: HashSet<&FolderItem> = self.folders.iter().flat_map(|f| &f.children).collect();
                let mut items: Vec<FolderItem> =
                    self.folders.iter().map(|f| FolderItem::Folder(f.id)).filter(|f| !held.contains(f)).collect();
                items.extend(self.symbols.iter().map(|s| FolderItem::Clip(s.clip.id)).filter(|c| !held.contains(c)));
                items
            }
        }
    }

    /// Whether folder `id` is `ancestor` or lies anywhere under it.
    pub fn folder_within(&self, id: Id, ancestor: Id) -> bool {
        let mut seen = HashSet::new();
        let mut at = Some(id);
        while let Some(f) = at {
            if f == ancestor {
                return true;
            }
            if !seen.insert(f) {
                return false;
            }
            at = self.parent_folder(&FolderItem::Folder(f));
        }
        false
    }

    /// Everything under folder `id` at any depth, folders included (not `id` itself), each once,
    /// shallowest first.
    pub fn folder_contents(&self, id: Id) -> Vec<FolderItem> {
        let mut seen: HashSet<Id> = HashSet::from([id]);
        let mut out = Vec::new();
        let mut queue = vec![id];
        while !queue.is_empty() {
            let mut next = Vec::new();
            for f in queue {
                for c in self.folder(f).map(|f| f.children.as_slice()).unwrap_or_default() {
                    if let FolderItem::Folder(sub) = c {
                        if !seen.insert(*sub) {
                            continue;
                        }
                        next.push(*sub);
                    }
                    if !out.contains(c) {
                        out.push(c.clone());
                    }
                }
            }
            queue = next;
        }
        out
    }

    /// A new folder `name` inside `parent` (none: at the root), made now. Its id.
    pub fn new_folder(&mut self, name: &str, parent: Option<Id>, now_ms: i64) -> Id {
        let id = self.new_id();
        self.folders.push(Folder::new(id, name, now_ms));
        if let Some(p) = parent.and_then(|p| self.folder_mut(p)) {
            p.put(FolderItem::Folder(id), now_ms);
        }
        id
    }

    /// `items` moved into folder `target` (none: the root): each leaves the folders holding it and
    /// goes in, and both folders are marked changed now. A folder never goes into itself or into
    /// one under it; nothing moves into a folder that isn't there. Whether anything moved.
    pub fn move_to_folder(&mut self, items: &[FolderItem], target: Option<Id>, now_ms: i64) -> bool {
        if target.is_some_and(|t| self.folder(t).is_none()) {
            return false;
        }
        let mut moved = false;
        for item in items {
            if !self.holds_item(item) {
                continue;
            }
            if let (FolderItem::Folder(f), Some(t)) = (item, target)
                && self.folder_within(t, *f)
            {
                continue;
            }
            let already = match target {
                Some(t) => self.folder(t).is_some_and(|f| f.children.contains(item)),
                None => self.parent_folder(item).is_none(),
            };
            if already {
                continue;
            }
            self.unfile(item, now_ms);
            if let Some(t) = target.and_then(|t| self.folder_mut(t)) {
                t.put(item.clone(), now_ms);
            }
            moved = true;
        }
        moved
    }

    /// `item` taken out of every folder holding it (each marked changed now); whether one did.
    pub fn unfile(&mut self, item: &FolderItem, now_ms: i64) -> bool {
        let mut any = false;
        for f in &mut self.folders {
            any |= f.take(item, now_ms);
        }
        any
    }

    /// Folder `id` renamed `name`, as typed (renaming doesn't mark it changed). Whether it changed.
    pub fn rename_folder(&mut self, id: Id, name: &str) -> bool {
        match self.folder_mut(id) {
            Some(f) if f.name != name => {
                name.clone_into(&mut f.name);
                true
            }
            _ => false,
        }
    }

    /// Folder `id` and every folder under it removed (the folder holding it marked changed now).
    /// What else was under them, which the caller deletes or keeps at the root.
    pub fn remove_folder(&mut self, id: Id, now_ms: i64) -> Vec<FolderItem> {
        if self.folder(id).is_none() {
            return Vec::new();
        }
        let inside = self.folder_contents(id);
        let gone: HashSet<Id> = inside
            .iter()
            .filter_map(|c| match c {
                FolderItem::Folder(f) => Some(*f),
                _ => None,
            })
            .chain([id])
            .collect();
        self.folders.retain(|f| !gone.contains(&f.id));
        for f in gone.iter().map(|g| FolderItem::Folder(*g)) {
            self.unfile(&f, now_ms);
        }
        inside.into_iter().filter(|c| !matches!(c, FolderItem::Folder(_))).collect()
    }

    /// A copy of folder `id` beside it, named "<its name> Copy", with copies of every folder and
    /// symbol clip under it (each folder with its own name and dates, each clip as Duplicate makes
    /// one); videos and sounds aren't copied. The copy's id, and whether anything was left out.
    pub fn duplicate_folder(&mut self, id: Id, now_ms: i64) -> Option<(Id, bool)> {
        let original = self.folder(id)?.clone();
        let parent = self.parent_folder(&FolderItem::Folder(id));
        let mut skipped = false;
        let top = self.new_id();
        self.folders.push(Folder {
            id: top,
            name: format!("{} Copy", original.name),
            children: Vec::new(),
            ..original.clone()
        });
        let mut seen: HashSet<Id> = HashSet::from([id]);
        let mut queue = vec![(original, top)];
        while let Some((from, to)) = queue.pop() {
            for child in &from.children {
                let copy = match child {
                    FolderItem::Folder(sub) => {
                        let Some(f) = self.folder(*sub).cloned().filter(|_| seen.insert(*sub)) else { continue };
                        let new = self.new_id();
                        self.folders.push(Folder { id: new, children: Vec::new(), ..f.clone() });
                        queue.push((f, new));
                        FolderItem::Folder(new)
                    }
                    FolderItem::Clip(clip) => match self.duplicate_symbol(*clip) {
                        Some(new) => FolderItem::Clip(new),
                        None => continue,
                    },
                    FolderItem::Kept(_) => {
                        skipped = true;
                        continue;
                    }
                };
                if let Some(f) = self.folder_mut(to) {
                    f.put(copy, now_ms);
                }
            }
        }
        if let Some(p) = parent.and_then(|p| self.folder_mut(p)) {
            p.put(FolderItem::Folder(top), now_ms);
        }
        Some((top, skipped))
    }

    /// Clip `copy` put in the folder holding clip `original`, if one does.
    pub fn file_beside(&mut self, original: Id, copy: Id, now_ms: i64) {
        if let Some(p) = self.parent_folder(&FolderItem::Clip(original)).and_then(|p| self.folder_mut(p)) {
            p.put(FolderItem::Clip(copy), now_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_763_547_630_457;

    fn project() -> (Project, Id, Id) {
        let mut p = Project::new("t", 40, 20, 24);
        let a = p.new_clip("A", (40, 20), 24);
        let b = p.new_clip("B", (40, 20), 24);
        (p, a, b)
    }

    #[test]
    fn the_root_holds_what_no_folder_does_and_moves_mark_both_folders_changed() {
        let (mut p, a, b) = project();
        let f = p.new_folder(NEW_FOLDER_NAME, None, T0);
        let folder = p.folder(f).unwrap();
        assert_eq!((folder.name.as_str(), folder.modified, folder.created), ("Unnamed", T0, T0 / 1000));
        assert_eq!(p.folder_items(None), [FolderItem::Folder(f), FolderItem::Clip(a), FolderItem::Clip(b)]);
        assert!(p.move_to_folder(&[FolderItem::Clip(a)], Some(f), T0 + 5));
        assert_eq!(p.folder_items(None), [FolderItem::Folder(f), FolderItem::Clip(b)]);
        assert_eq!(p.folder_items(Some(f)), [FolderItem::Clip(a)]);
        assert_eq!(p.folder(f).unwrap().modified, T0 + 5);
        // into a sub-folder: both the old and the new folder change
        let g = p.new_folder("Sub", Some(f), T0 + 6);
        assert_eq!(p.folder(f).unwrap().modified, T0 + 6);
        assert!(p.move_to_folder(&[FolderItem::Clip(a)], Some(g), T0 + 9));
        assert_eq!((p.folder(f).unwrap().modified, p.folder(g).unwrap().modified), (T0 + 9, T0 + 9));
        assert_eq!(p.parent_folder(&FolderItem::Clip(a)), Some(g));
        // already there: nothing moves, nothing changes
        assert!(!p.move_to_folder(&[FolderItem::Clip(a)], Some(g), T0 + 20));
        assert_eq!(p.folder(g).unwrap().modified, T0 + 9);
        // renaming leaves the date alone, and takes any name as typed
        assert!(p.rename_folder(g, ""));
        assert_eq!((p.folder(g).unwrap().name.as_str(), p.folder(g).unwrap().modified), ("", T0 + 9));
        // back to the root
        assert!(p.move_to_folder(&[FolderItem::Clip(a)], None, T0 + 30));
        assert_eq!(p.parent_folder(&FolderItem::Clip(a)), None);
    }

    #[test]
    fn a_folder_never_goes_into_itself_or_one_under_it() {
        let (mut p, _, _) = project();
        let f = p.new_folder("F", None, T0);
        let g = p.new_folder("G", Some(f), T0);
        assert!(!p.move_to_folder(&[FolderItem::Folder(f)], Some(f), T0 + 1));
        assert!(!p.move_to_folder(&[FolderItem::Folder(f)], Some(g), T0 + 1));
        assert!(p.folder_within(g, f) && !p.folder_within(f, g));
        // a tree a file got wrong (each inside the other) doesn't hang a walk
        p.folders[0].children.push(FolderItem::Folder(f));
        p.folders[1].children.push(FolderItem::Folder(f));
        assert!(!p.folder_within(f, 999));
        assert_eq!(p.folder_contents(f), [FolderItem::Folder(g)]);
    }

    #[test]
    fn removing_a_folder_removes_those_under_it_and_hands_back_the_rest() {
        let (mut p, a, b) = project();
        let f = p.new_folder("F", None, T0);
        let g = p.new_folder("G", Some(f), T0);
        p.move_to_folder(&[FolderItem::Clip(a)], Some(f), T0);
        p.move_to_folder(&[FolderItem::Clip(b), FolderItem::Kept("VID".into())], Some(g), T0);
        let inside = p.remove_folder(f, T0 + 1);
        assert_eq!(inside, [FolderItem::Clip(a), FolderItem::Clip(b), FolderItem::Kept("VID".into())]);
        assert!(p.folders.is_empty());
    }

    #[test]
    fn duplicating_a_folder_copies_folders_and_clips_under_it_but_not_videos() {
        let (mut p, a, _) = project();
        let f = p.new_folder("Walks", None, T0);
        let g = p.new_folder("Old", Some(f), T0);
        p.move_to_folder(&[FolderItem::Clip(a)], Some(g), T0);
        p.move_to_folder(&[FolderItem::Kept("VID".into())], Some(f), T0);
        let (copy, skipped) = p.duplicate_folder(f, T0 + 100).unwrap();
        assert!(skipped);
        assert_eq!(p.folder(copy).unwrap().name, "Walks Copy");
        let inside = p.folder_items(Some(copy));
        assert_eq!(inside.len(), 1);
        let FolderItem::Folder(sub) = inside[0] else { panic!("{inside:?}") };
        assert_ne!(sub, g);
        assert_eq!(p.folder(sub).unwrap().name, "Old");
        let FolderItem::Clip(c) = p.folder_items(Some(sub))[0] else { panic!() };
        assert_ne!(c, a);
        assert_eq!(p.symbol(c).unwrap().clip.name, "A Copy");
        // the top copy sits beside the original, at the root
        assert!(p.folder_items(None).contains(&FolderItem::Folder(copy)));
        // the original is as it was
        assert_eq!(p.folder_items(Some(g)), [FolderItem::Clip(a)]);
    }

    #[test]
    fn a_copy_of_a_clip_goes_in_its_folder() {
        let (mut p, a, _) = project();
        let f = p.new_folder("F", None, T0);
        p.move_to_folder(&[FolderItem::Clip(a)], Some(f), T0);
        let copy = p.duplicate_symbol(a).unwrap();
        p.file_beside(a, copy, T0 + 1);
        assert_eq!(p.folder_items(Some(f)), [FolderItem::Clip(a), FolderItem::Clip(copy)]);
        assert!(p.unfile(&FolderItem::Clip(a), T0 + 2));
        assert_eq!(p.folder(f).unwrap().modified, T0 + 2);
    }
}
