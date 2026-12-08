//! The undo history's oldest pictures moved out of memory. Past its budget of memory the history
//! no longer lets its oldest steps go: their pictures (those no newer state holds) are written to
//! files of their own in a folder of the app's cache, each picture once however many steps share
//! it, and read back when the step is undone to and drawn. A file goes when the last step holding
//! its picture does. Steps are let go of only when there is no folder, the files would take more
//! than [`UNDO_STORED_MOST`], or a file can't be written.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use tooncraft_engine::raster::{Raster, stored_bytes};

use super::{Editor, UNDO_STORED_MOST};

/// A run's folder of pictures moved out of memory, and the number the next file takes.
#[derive(Debug)]
pub(crate) struct UndoStore {
    dir: PathBuf,
    next: u64,
}

/// Run folders older than this (hours) left in the undo folder by earlier runs are removed.
const STALE_HOURS: u64 = 6;

impl UndoStore {
    /// A folder of its own for this run inside `folder` (made), the run folders earlier runs left
    /// there more than [`STALE_HOURS`] ago removed; none when it can't be made.
    pub(crate) fn in_folder(folder: &Path) -> Option<UndoStore> {
        if let Ok(entries) = std::fs::read_dir(folder) {
            let stale = std::time::Duration::from_secs(STALE_HOURS * 3600);
            for e in entries.flatten() {
                let old = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
                if e.file_name().to_string_lossy().starts_with("run-") && old.is_some_and(|age| age > stale) {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
        let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let dir = folder.join(format!("run-{}-{started}", std::process::id()));
        match std::fs::create_dir_all(&dir) {
            Ok(()) => Some(UndoStore { dir, next: 0 }),
            Err(e) => {
                log::warn!("the undo history's folder couldn't be made: {e}");
                None
            }
        }
    }

    fn next_path(&mut self) -> PathBuf {
        self.next += 1;
        self.dir.join(format!("{}.dvtx", self.next))
    }
}

impl Drop for UndoStore {
    fn drop(&mut self) {
        // (its files go with the steps; the folder once empty)
        let _ = std::fs::remove_dir(&self.dir);
    }
}

impl Editor {
    /// The folder the undo history moves its oldest pictures to when it holds more than its
    /// budget (the app's cache).
    pub fn set_undo_folder(&mut self, folder: &Path) {
        self.undo_store = UndoStore::in_folder(folder);
    }

    /// The oldest `n` undo steps' pictures that no newer state holds (the steps after them, those
    /// to redo, the project now) moved out of memory into files, each once; their costs counted
    /// again. Nothing when there's no folder or the files take [`UNDO_STORED_MOST`] already; a
    /// file that can't be written stops it there.
    pub(super) fn store_oldest_steps(&mut self, n: usize) {
        let Some(store) = self.undo_store.as_mut() else { return };
        if stored_bytes() >= UNDO_STORED_MOST {
            return;
        }
        let started = std::time::Instant::now();
        let n = n.min(self.history.undo_steps().len());
        // the pictures the newer states hold, by their stamps (copies share one)
        let mut newer: HashSet<u64> = self.project.drawing_layers().map(|l| l.pixels.stamp()).collect();
        for s in self.history.undo_steps().iter().skip(n).chain(self.history.redo_steps()) {
            newer.extend(s.project.drawing_layers().map(|l| l.pixels.stamp()));
        }
        let wants = |r: &Raster| r.stamp() != 0 && !newer.contains(&r.stamp()) && r.packed_part().is_none();
        let mut stored: HashMap<u64, Raster> = HashMap::new();
        let mut failed = None;
        let mut written = 0usize;
        for s in self.history.undo_steps_mut().iter_mut().take(n) {
            s.project.change_pictures(wants, |r| {
                if failed.is_some() {
                    return;
                }
                if let Some(kept) = stored.get(&r.stamp()) {
                    *r = kept.clone();
                    return;
                }
                match r.stored(&store.next_path()) {
                    Ok(moved) => {
                        stored.insert(r.stamp(), moved.clone());
                        *r = moved;
                        written += 1;
                    }
                    Err(e) => failed = Some(e),
                }
            });
        }
        if let Some(e) = failed {
            log::warn!("moving the undo history's pictures out of memory: {e}");
        }
        // each step's cost against the state after it
        let steps = self.history.undo_steps_mut();
        for i in 0..n.min(steps.len()) {
            let (mine, after) = steps.split_at_mut(i + 1);
            let later = after.first().map_or(&self.project, |s| &s.project);
            if let Some(s) = mine.last_mut() {
                s.held = s.project.pixel_bytes_beyond(later);
            }
        }
        if written > 0 {
            log::info!(
                "the undo history moved {written} pictures of its {n} oldest steps out of memory in {} ms ({} MB in files)",
                started.elapsed().as_millis(),
                stored_bytes() >> 20
            );
        }
    }
}

#[cfg(test)]
#[path = "undo_store_tests.rs"]
mod tests;
