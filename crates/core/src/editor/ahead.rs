//! Pictures a project's file left packed, unpacked ahead of need on worker threads as the project
//! opens: the current frame's at once (the open waits for them), then the open clip's drawings
//! nearest the current frame, then the rest of it, then the other scenes' and the symbols', as
//! many as the budget of memory for pictures holds (see [`pictures_budget`]). The rest
//! are unpacked the first time they are wanted (a clear picture showing in a picture's place on
//! the canvas meanwhile), and past the budget those drawn least recently are let go of again
//! (`tooncraft_engine::unpack`). Each stays packed beside its pixels, so nothing of it is lost.

use std::sync::Arc;

use tooncraft_engine::project::{Clip, Drawing};
use tooncraft_engine::raster::Packed;

use super::Editor;

/// The most the pictures unpacked take (bytes): the reference's limit, on a device with memory to
/// spare.
pub const PICTURES_MOST: u64 = tooncraft_engine::unpack::MOST_BUDGET;
/// The least they are given, however short the device is (a few whole pictures).
pub const PICTURES_LEAST: u64 = 64 << 20;

/// The budget of the project's pictures (packed and unpacked: see `tooncraft_engine::unpack`) on
/// a device of `total` bytes of memory with `available`
/// free and `app` the most the system means the app to take (each as far as the system says):
/// a quarter of what is free, and half the larger of the app's share and an eighth of the device
/// (without the app's share, a quarter of the device), whichever is least; at most
/// [`PICTURES_MOST`], at least [`PICTURES_LEAST`].
pub fn pictures_budget(total: Option<u64>, available: Option<u64>, app: Option<u64>) -> u64 {
    let mut budget = PICTURES_MOST;
    if let Some(free) = available {
        budget = budget.min(free / 4);
    }
    let share = match (app, total) {
        (Some(app), Some(total)) => Some(app.max(total / 8) / 2),
        (Some(app), None) => Some(app / 2),
        (None, Some(total)) => Some(total / 4),
        (None, None) => None,
    };
    if let Some(share) = share {
        budget = budget.min(share);
    }
    budget.max(PICTURES_LEAST)
}

/// Whether layer `l`'s picture is a symbol's, drawn only when something reads it (see
/// `tooncraft_engine::symbol::SymbolPictures::gpu`): never unpacked ahead.
fn drawn_when_read(l: &tooncraft_engine::project::DrawingLayer) -> bool {
    l.symbol.is_some() && l.pixels.is_undrawn()
}

/// How many frames drawing `d` lies from `frame` (none inside it).
fn distance(d: &Drawing, frame: u32) -> u32 {
    let end = d.start.saturating_add(d.length.max(1) - 1);
    if frame < d.start { d.start - frame } else { frame.saturating_sub(end) }
}

impl Editor {
    /// The packed pictures the current frame shows that aren't unpacked; those that are, kept
    /// unpacked as this frame's (see `tooncraft_engine::unpack::next_frame`).
    pub(crate) fn pictures_now(&self) -> Vec<Arc<Packed>> {
        let Some(clip) = self.clip() else { return Vec::new() };
        let mut out: Vec<Arc<Packed>> = Vec::new();
        let shown = clip.layers.iter().flat_map(|r| &r.drawings).filter(|d| distance(d, self.frame) == 0);
        // (a symbol layer's picture laid out for the GPU is drawn only when read: never ahead)
        for pixels in shown.flat_map(|d| &d.layers).filter(|l| !drawn_when_read(l)).map(|l| &l.pixels) {
            pixels.mark_drawn();
            if let Some(p) = pixels.packed_part()
                && !p.is_unpacked()
                && !out.iter().any(|q| Arc::ptr_eq(q, &p))
            {
                out.push(p);
            }
        }
        out
    }

    /// The packed pictures the `count` frames after the current one show (round to the start past
    /// the end, as playing loops) that aren't unpacked, the nearest first: unpacked ahead while
    /// playing.
    pub(crate) fn pictures_next(&self, count: u32) -> Vec<Arc<Packed>> {
        let Some(clip) = self.clip() else { return Vec::new() };
        let length = self.length().max(1);
        let mut out: Vec<Arc<Packed>> = Vec::new();
        for k in 1..=count.min(length) {
            let frame = (self.frame.saturating_sub(1) + k) % length + 1;
            let shown = clip.layers.iter().flat_map(|r| &r.drawings).filter(|d| distance(d, frame) == 0);
            for p in
                shown.flat_map(|d| &d.layers).filter(|l| !drawn_when_read(l)).filter_map(|l| l.pixels.packed_part())
            {
                if !p.is_unpacked() && !out.iter().any(|q| Arc::ptr_eq(q, &p)) {
                    out.push(p);
                }
            }
        }
        out
    }

    /// The packed pictures to unpack ahead of need, the likeliest wanted first, as many as
    /// `budget` bytes (unpacked) hold.
    pub(crate) fn pictures_ahead(&self, budget: u64) -> Vec<Arc<Packed>> {
        let open = self.clip();
        let mut order: Vec<&Drawing> = Vec::new();
        if let Some(clip) = open {
            let mut near: Vec<&Drawing> = clip.layers.iter().flat_map(|r| &r.drawings).collect();
            near.sort_by_key(|d| distance(d, self.frame));
            order.extend(near);
        }
        let rest = self.project.scenes.iter().chain(self.project.symbols.iter().map(|s| &*s.clip));
        for clip in rest.filter(|c| open.is_none_or(|o: &Clip| o.id != c.id)) {
            order.extend(clip.layers.iter().flat_map(|r| &r.drawings));
        }
        let mut out: Vec<Arc<Packed>> = Vec::new();
        let mut used = 0u64;
        for p in order
            .into_iter()
            .flat_map(|d| &d.layers)
            .filter(|l| !drawn_when_read(l))
            .filter_map(|l| l.pixels.packed_part())
        {
            if p.is_unpacked() || out.iter().any(|q| Arc::ptr_eq(q, &p)) {
                continue;
            }
            if used + p.unpacked_bytes() > budget {
                break;
            }
            used += p.unpacked_bytes();
            out.push(p);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use tooncraft_engine::project::Project;
    use tooncraft_engine::projfile::{self, EditState};

    #[test]
    fn the_budget_follows_the_devices_memory_and_the_apps_share() {
        const GB: u64 = 1 << 30;
        const MB: u64 = 1 << 20;
        // nothing known: the most
        assert_eq!(pictures_budget(None, None, None), PICTURES_MOST);
        // the tester's tablet: 3.8 GB, 1.6 GB free, the app meant to take 512 MB: 256 MB
        assert_eq!(pictures_budget(Some(3891 * MB), Some(1638 * MB), Some(512 * MB)), 256 * MB);
        // a big tablet: 12 GB, 5 GB free, 512 MB: an eighth of the device, halved
        assert_eq!(pictures_budget(Some(12 * GB), Some(5 * GB), Some(512 * MB)), 768 * MB);
        // little free: a quarter of it
        assert_eq!(pictures_budget(Some(12 * GB), Some(GB), Some(512 * MB)), 256 * MB);
        // the device alone (the desktop on Linux): a quarter of it, up to the most
        assert_eq!(pictures_budget(Some(2 * GB), None, None), GB / 2);
        assert_eq!(pictures_budget(Some(32 * GB), None, None), PICTURES_MOST);
        // however short: the least
        assert_eq!(pictures_budget(Some(GB), Some(100 * MB), Some(64 * MB)), PICTURES_LEAST);
    }

    #[test]
    fn playing_unpacks_ahead_the_next_frames_round_the_loop() {
        let mut e = opened();
        e.go_to_frame(4);
        let greys: Vec<u8> = e.pictures_next(3).iter().map(|p| grey_of(p, &e)).collect();
        // frames 5, then 1 and 2 (the loop's start)
        assert_eq!(greys, [200, 40, 80]);
    }

    #[test]
    fn the_current_frames_pictures_are_those_drawn_on_it() {
        let e = opened();
        let now = e.pictures_now();
        assert_eq!(now.len(), 1);
        assert_eq!(grey_of(&now[0], &e), 120);
        tooncraft_engine::unpack::unpack_now(now);
        assert!(e.current_drawing().unwrap().layers[0].pixels.is_unpacked());
        assert!(e.pictures_now().is_empty());
    }

    /// A project read from its file: one row of five one-frame drawings, each painted 10 × 10
    /// with its own grey (frame k: grey 40·k), opened on frame 3.
    fn opened() -> Editor {
        let mut p = Project::new("t", 64, 64, 24);
        let mut drawings = Vec::new();
        for k in 1..=5u32 {
            let mut d = p.new_drawing(k, 1);
            let g = (40 * k) as u8;
            d.layers[0].pixels.paste(20, 20, 10, 10, &[g, g, g, 255].repeat(100));
            drawings.push(d);
        }
        p.scenes[0].layers[0].drawings = drawings;
        let bytes = projfile::write(&p, &EditState { frame: 3, ..EditState::default() }, 1_700_000_000).unwrap();
        let read = projfile::read(&bytes).unwrap();
        let mut e = Editor::new(Project::new("x", 10, 10, 24));
        e.open(read.project, &read.state);
        e
    }

    fn grey_of(p: &Arc<Packed>, e: &Editor) -> u8 {
        let d = e.clip().unwrap().layers[0]
            .drawings
            .iter()
            .find(|d| d.layers[0].pixels.packed_part().is_some_and(|q| Arc::ptr_eq(&q, p)));
        d.map_or(0, |d| (40 * d.start) as u8)
    }

    #[test]
    fn the_pictures_nearest_the_current_frame_go_first_within_the_budget() {
        let e = opened();
        assert_eq!(e.frame(), 3);
        // read, every picture is still packed
        let layers: Vec<_> = e.clip().unwrap().layers[0].drawings.iter().map(|d| d.layers[0].pixels.clone()).collect();
        assert!(layers.iter().all(|r| !r.is_unpacked()));
        let all = e.pictures_ahead(u64::MAX);
        let greys: Vec<u8> = all.iter().map(|p| grey_of(p, &e)).collect();
        // frame 3 first, then 2 and 4, then 1 and 5
        assert_eq!(greys[0], 120);
        assert_eq!(greys[1..3].iter().copied().collect::<std::collections::BTreeSet<_>>(), [80, 160].into());
        assert_eq!(greys[3..].iter().copied().collect::<std::collections::BTreeSet<_>>(), [40, 200].into());
        // a budget of two pictures (10 × 10 × 4 bytes each): the two nearest
        let two = e.pictures_ahead(800);
        assert_eq!(two.len(), 2);
        assert_eq!(grey_of(&two[0], &e), 120);
        assert!(e.pictures_ahead(799).len() == 1 && e.pictures_ahead(0).is_empty());
    }

    #[test]
    fn a_picture_still_packed_shows_clear_until_unpacked_then_as_painted() {
        let e = opened();
        let pixels = &e.current_drawing().unwrap().layers[0].pixels;
        assert!(!pixels.is_unpacked());
        // on the canvas: a clear picture in its place, and it asked for
        {
            let frame = e.frame_layers();
            let leaves = frame.leaves();
            assert!(leaves.iter().all(|l| !std::ptr::eq(l.pixels, pixels)));
            assert!(leaves.iter().any(|l| l.pixels.is_clear() && l.pixels.width() == 64));
        }
        let t = std::time::Instant::now();
        while !pixels.is_unpacked() && t.elapsed() < std::time::Duration::from_secs(10) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(pixels.is_unpacked(), "unpacked on a worker");
        let frame = e.frame_layers();
        assert!(frame.leaves().iter().any(|l| std::ptr::eq(l.pixels, pixels)));
        assert_eq!(pixels.pixel(25, 25), [120, 120, 120, 255]);
    }
}
