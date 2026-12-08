//! Symbol layers' frames drawn on the processor ahead of need, on a thread of their own.
//!
//! The canvas lays the shown clip's symbol layers out for the GPU within a share of the device's
//! memory; those past it are drawn on the processor, which for a big rig can take seconds. So the
//! canvas never draws them itself (see `SymbolPictures::set_drawn_ahead`): a frame shows what is
//! made, a layer whose frame isn't drawn yet left as it was, and this thread draws them: those the
//! frame shown owes first, then those of the frames coming next (while playing, and while the
//! canvas rests), within a budget of memory. Each frame drawn here is taken in by the next frame
//! drawn for the screen (which is drawn again as they come), so neither the interface nor a played
//! frame ever waits for one.
//!
//! The session draws them so (`Editor::set_symbols_drawn_ahead`; an editor of its own draws them
//! itself unless asked). A frame drawn here is drawn as the canvas would draw it, and keeps what
//! the canvas would keep: the symbols inside it laid out, their pictures drawn when read and kept
//! with their layouts within the unpacked pictures' budget, its own frame alone kept drawn; only
//! the frames the shown clip's layers read are handed over. (Drawing the frames inside it on the
//! processor and keeping them all held some 600 MB more for a big rig's frame, past what Android's
//! allocator gives blocks of a tile's size, about 1.3 GB, which ended the app.)

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use parking_lot::Mutex;
use tooncraft_engine::project::{Id, Project};
use tooncraft_engine::symbol::SymbolPictures;

/// How many frames past the shown one are drawn ahead while playing, and while the canvas rests.
pub(crate) const PLAYING_AHEAD: u32 = 48;
pub(crate) const RESTING_AHEAD: u32 = 3;

/// The least and the most of [`processor_budget_for`].
pub const PROCESSOR_BUDGET_LEAST: u64 = 64 << 20;
pub const PROCESSOR_BUDGET_MOST: u64 = tooncraft_engine::symbol::FRAMES_MOST;

/// The most bytes of symbol frames drawn on the processor kept at once on a device of `total`
/// bytes of memory, those drawn ahead of need half of it at most (see
/// `SymbolPictures::set_processor_budget`): a thirty-second of it, between
/// [`PROCESSOR_BUDGET_LEAST`] and [`PROCESSOR_BUDGET_MOST`]; the most where it isn't known.
pub fn processor_budget_for(total: Option<u64>) -> u64 {
    total.map_or(PROCESSOR_BUDGET_MOST, |t| (t / 32).clamp(PROCESSOR_BUDGET_LEAST, PROCESSOR_BUDGET_MOST))
}

/// The frames to draw ahead: a copy of the shown clip's part of the project and of the pictures
/// kept (numbered `kept`: see `frame_work::Kept::symbols`), the scene and open symbol clip, the
/// frames in turn (the first's owed frames, by clip and frame, drawn whatever the thread lays out
/// there), the most bytes of frames they may draw, and whether they were asked for while playing.
pub(crate) struct AheadJob {
    pub project: Project,
    pub scene: usize,
    pub open: Option<Id>,
    pub frames: Vec<u32>,
    pub owed: Vec<(Id, u32)>,
    pub pictures: SymbolPictures,
    pub kept: u64,
    pub budget: u64,
    pub playing: bool,
}

/// What the thread made: the pictures as they are after the frames done (for the pictures kept
/// numbered `kept`, at `place`), and the frames the shown clip's layers owed among them (those
/// the canvas reads; the frames inside them stay with the thread), taken in by the next frame.
struct Made {
    pictures: SymbolPictures,
    owed: HashMap<(Id, u32), u32>,
    kept: u64,
    place: (usize, Option<Id>),
}

#[derive(Default)]
struct Work {
    next: Option<AheadJob>,
    running: bool,
    /// What the last job was for (kept pictures and place), the frames it was to draw and those
    /// it has drawn.
    under_way: Option<(u64, (usize, Option<Id>))>,
    asked: Vec<u32>,
    done: HashSet<u32>,
    /// The job under way was asked for while playing.
    played: bool,
    made: Option<Made>,
    /// Calls off the frame being drawn.
    off: Arc<AtomicBool>,
    /// No thread could be had: every frame asked counts as drawn (the canvas then draws what it
    /// still owes itself).
    failed: bool,
}

/// What the thread made for some pictures kept and place: those pictures (see [`Made`]) and the
/// frames owed among them.
pub(crate) type Taken = (SymbolPictures, HashMap<(Id, u32), u32>);

/// The thread's work, kept with the editor.
#[derive(Clone, Default)]
pub(crate) struct SymbolsAhead(Arc<Mutex<Work>>);

impl std::fmt::Debug for SymbolsAhead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SymbolsAhead")
    }
}

/// How many frames the thread has drawn in all (the screen is drawn again when it changes).
static MADE: AtomicU64 = AtomicU64::new(0);

/// How many frames have been drawn ahead in all.
pub(crate) fn made_count() -> u64 {
    MADE.load(Ordering::Acquire)
}

impl SymbolsAhead {
    /// Draws `job`'s frames once the frame under way is drawn, in place of any job waiting; one
    /// under way for other pictures or another clip is called off.
    pub(crate) fn want(&self, job: AheadJob) {
        let mut work = self.0.lock();
        if work.under_way.is_some_and(|u| u != (job.kept, (job.scene, job.open))) {
            work.off.store(true, Ordering::Relaxed);
        }
        work.next = Some(job);
        if !work.running {
            self.start(&mut work);
        }
    }

    /// Calls off what is wanted and what is under way (what it draws is no longer wanted).
    pub(crate) fn call_off(&self) {
        let mut work = self.0.lock();
        work.next = None;
        work.off.store(true, Ordering::Relaxed);
        work.made = None;
        work.under_way = None;
        work.played = false;
        work.asked.clear();
        work.done.clear();
    }

    /// What the thread made for the pictures numbered `kept` at `place` since this was last
    /// asked, if anything.
    pub(crate) fn take(&self, kept: u64, place: (usize, Option<Id>)) -> Option<Taken> {
        let mut work = self.0.lock();
        match work.made.take() {
            Some(m) if m.kept == kept && m.place == place => Some((m.pictures, m.owed)),
            _ => None,
        }
    }

    /// Whether what the thread made for the pictures `kept` at `place` waits to be taken in.
    pub(crate) fn made_waiting(&self, kept: u64, place: (usize, Option<Id>)) -> bool {
        self.0.lock().made.as_ref().is_some_and(|m| m.kept == kept && m.place == place)
    }

    /// Whether frame `frame` is among those asked of the thread for the pictures `kept` at
    /// `place` (waiting, under way or done), and whether it is drawn.
    pub(crate) fn asked(&self, kept: u64, place: (usize, Option<Id>), frame: u32) -> (bool, bool) {
        let work = self.0.lock();
        if work.failed {
            return (true, true);
        }
        let next = work.next.as_ref().filter(|j| (j.kept, (j.scene, j.open)) == (kept, place));
        let ours = work.under_way == Some((kept, place));
        let asked = next.is_some_and(|j| j.frames.contains(&frame))
            || (ours && (work.asked.contains(&frame) || work.done.contains(&frame)));
        (asked, ours && work.done.contains(&frame))
    }

    /// Whether the thread is drawing or has work waiting.
    #[cfg(test)]
    pub(crate) fn busy(&self) -> bool {
        self.0.lock().running
    }

    /// Whether the thread is drawing frames asked for while playing, or has such work waiting.
    pub(crate) fn drawing_played(&self) -> bool {
        let work = self.0.lock();
        work.running && (work.played || work.next.as_ref().is_some_and(|j| j.playing))
    }

    /// Starts the thread on the job wanted, then on whatever is wanted next, until nothing is.
    fn start(&self, work: &mut Work) {
        work.running = true;
        let shared = Arc::clone(&self.0);
        let spawned = std::thread::Builder::new().name("symbols ahead".into()).spawn(move || run(&shared));
        // no thread to be had: drawn by the canvas instead (see `Editor::want_ahead`)
        if spawned.is_err() {
            work.running = false;
            work.next = None;
            work.failed = true;
        }
    }
}

/// The thread: each job wanted in turn, each of its frames made in turn (those kept made at once),
/// what is made handed over after each, until it is called off, a newer job comes, its budget is
/// drawn or nothing is wanted. A job for the same pictures kept and place as the one before it
/// starts with what that one drew and laid out (the canvas never took in more than the frames its
/// layers read): it goes on from there instead of drawing them again.
fn run(shared: &Arc<Mutex<Work>>) {
    let mut carried: Option<(u64, (usize, Option<Id>), SymbolPictures)> = None;
    loop {
        let (job, off) = {
            let mut work = shared.lock();
            let Some(job) = work.next.take() else {
                work.running = false;
                return;
            };
            let place = (job.scene, job.open);
            // (what is done is this job's alone: what an earlier one handed over may be let go of)
            work.done.clear();
            work.under_way = Some((job.kept, place));
            work.asked.clone_from(&job.frames);
            work.played = job.playing;
            work.off = Arc::new(AtomicBool::new(false));
            (job, Arc::clone(&work.off))
        };
        let AheadJob { mut project, scene, open, frames, owed: owed_first, mut pictures, kept, budget, .. } = job;
        log::debug!(target: "symbols ahead", "a job: frames {frames:?}, a budget of {} MB", budget >> 20);
        if let Some((k, place, before)) = carried.take()
            && (k, place) == (kept, (scene, open))
        {
            pictures.take_drawn(before);
        }
        let first = frames.first().copied();
        // (the pictures it unpacks are let go of as any read, never kept as the shown frame's)
        pictures.set_ahead_of_shown(true);
        // (the bytes of the frames it hands over, counted against its budget)
        let mut drawn = 0u64;
        let mut owed_all: HashMap<(Id, u32), u32> = HashMap::new();
        // (a frame given up on part way through: what it drew isn't carried into the next job)
        let mut whole = true;
        for f in frames {
            if off.load(Ordering::Relaxed) || shared.lock().next.is_some() {
                break;
            }
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                tooncraft_engine::symbol::drawn_until_called_off(Arc::clone(&off), || {
                    // laid out, what it owes found (the copy holds the shown scene alone), that drawn,
                    // then given from what is made (so that the next frame finds the layers as the
                    // canvas will have them)
                    pictures.set_drawn_ahead(true);
                    project.make_symbols(0, open, f, &mut pictures);
                    let mut owed = pictures.owed().to_vec();
                    if Some(f) == first {
                        owed.extend(owed_first.iter().copied());
                    }
                    pictures.set_drawn_ahead(false);
                    if !owed.is_empty() {
                        project.draw_owed(0, open, &owed, &mut pictures);
                        project.show_kept_symbols(0, open, f, &mut pictures);
                        drawn += pictures.bytes_of(&owed);
                        owed_all.extend(owed.into_iter().map(|key| (key, f)));
                    }
                });
            }));
            // (called off part way: what it drew whole is kept, the rest wasn't)
            if made.is_err() {
                whole = false;
                break;
            }
            if off.load(Ordering::Relaxed) {
                break;
            }
            // (what it holds after each frame, to measure)
            if log::log_enabled!(target: "symbols ahead", log::Level::Debug) {
                let m = pictures.frames_memory();
                let mb = |b: u64| b >> 20;
                log::debug!(
                    target: "symbols ahead",
                    "frame {f} drawn: frames kept {} ({} MB, {} MB once), laid out {} ({} MB made), owed {} ({} MB); the heap {} MB, tiles {} MB, unpacked {} MB",
                    m.frames,
                    mb(m.bytes),
                    mb(m.once),
                    m.laid,
                    mb(m.laid_bytes),
                    owed_all.len(),
                    mb(drawn),
                    mb(tooncraft_engine::memory::heap().unwrap_or(0)),
                    tooncraft_engine::memory::tile_blocks() >> 6,
                    mb(tooncraft_engine::unpack::held_bytes())
                );
            }
            // (handed over: the frames the shown clip's layers owed, sharing their pixels with these;
            // the canvas keeps them within its budget for frames drawn ahead)
            let handed = pictures.handed_over(owed_all.keys());
            let mut work = shared.lock();
            work.done.insert(f);
            work.made = Some(Made { pictures: handed, owed: owed_all.clone(), kept, place: (scene, open) });
            MADE.fetch_add(1, Ordering::AcqRel);
            if drawn > budget {
                break;
            }
        }
        if whole {
            carried = Some((kept, (scene, open), pictures));
        }
        // (frames it didn't get to are no longer asked: asked again when wanted)
        let mut work = shared.lock();
        let Work { asked, done, .. } = &mut *work;
        asked.retain(|f| done.contains(f));
    }
}

impl super::Editor {
    /// With `on`, the symbol layers past the GPU's budget are drawn on the thread drawing ahead,
    /// a frame showing what is made meanwhile (else the canvas draws them itself, as before).
    pub(crate) fn set_symbols_drawn_ahead(&mut self, on: bool) {
        self.drawn_ahead = on;
        self.symbol_pictures.set_drawn_ahead(on);
        if !on {
            self.ahead.call_off();
        }
    }

    /// Takes in the symbols' frames the thread drew ahead since this was last done (for the
    /// pictures kept now, at the clip open now). Only where the frame's own pictures can't take
    /// their place after: before a frame's work is taken, and once it is taken in.
    pub(crate) fn take_ahead(&mut self) {
        if !self.drawn_ahead {
            return;
        }
        let place = (self.scene, self.open_symbol());
        if let Some((made, owed)) = self.ahead.take(self.kept.symbols, place) {
            let (now, length) = (self.frame, self.length().max(1));
            self.symbol_pictures.take_ahead(&made, &owed, now, length);
        }
    }

    /// After the frame shown at `frame` was given its symbols' pictures: the frames it owes (its
    /// layers past the GPU's budget whose frames aren't drawn yet, left as they were) and those of
    /// the frames coming next (while playing, and once while resting) asked of the thread drawing
    /// ahead, as far as they aren't asked already. Whether the frame owes any. One the thread drew
    /// and the frame still owes (the thread's frames let go of, or laid out otherwise there) is
    /// drawn by the canvas itself next time.
    pub(crate) fn want_ahead(&mut self, frame: u32) -> bool {
        if !self.drawn_ahead {
            return false;
        }
        let owed = !self.symbol_pictures.owed().is_empty();
        let place = (self.scene, self.open_symbol());
        self.owed_at = owed.then_some((place, frame));
        // (resting, only where a layer is past the budget; playing, the frames coming may be)
        let playing = self.playing();
        if !owed && !self.symbol_pictures.past_budget() && !(playing && self.shows_symbols()) {
            // (nor are the frames the thread draws for playing on, once stopped: called off)
            if !playing && self.ahead.drawing_played() {
                self.ahead.call_off();
            }
            return false;
        }
        let kept = self.kept.symbols;
        let (asked, drawn) = self.ahead.asked(kept, place, frame);
        // (drawn by the thread, still owed: asked again for what it owes by name; asked so once
        // already, drawn by the canvas resting; playing, never waited for; what the thread made
        // for it waiting to be taken in, taken by the next frame)
        let named = self.owed_named == Some((place, frame));
        if owed && drawn && !playing && named && !self.ahead.made_waiting(kept, place) {
            self.ahead_inline = Some((place, frame));
            return true;
        }
        let again = owed && drawn && !playing;
        let length = self.length().max(1);
        let look = if playing { PLAYING_AHEAD } else { RESTING_AHEAD }.min(length - 1);
        let next = |k: u32| (frame.max(1) - 1 + k) % length + 1;
        let soon = (1..=look.min(3)).all(|k| self.ahead.asked(kept, place, next(k)).0);
        // (playing, the thread behind the playhead or done with the frame: on from the next frame)
        let behind = playing && owed && (asked || drawn);
        if (!owed || asked) && soon && !behind && !again {
            return owed;
        }
        // (the frame shown asked for with what it owes by name: the thread's own pass may lay its
        // layers out otherwise, the canvas's counting what it shows already against the budget)
        let mut frames: Vec<u32> = Vec::new();
        let mut named_owed = Vec::new();
        if owed && !behind {
            frames.push(frame);
            named_owed = self.symbol_pictures.owed().to_vec();
            if again {
                self.owed_named = Some((place, frame));
            }
        }
        frames.extend((1..=look).map(next));
        let budget = self.symbol_pictures.ahead_room();
        let mut pictures = self.symbol_pictures.clone();
        pictures.set_drawn_ahead(false);
        self.ahead.want(AheadJob {
            project: self.project.frame_copy(self.scene),
            scene: self.scene,
            open: self.open_symbol(),
            frames,
            owed: named_owed,
            pictures,
            kept,
            budget,
            playing,
        });
        owed
    }

    /// Whether the open clip has symbol layers.
    fn shows_symbols(&self) -> bool {
        self.clip().is_some_and(|c| {
            c.layers.iter().flat_map(|r| &r.drawings).flat_map(|d| &d.layers).any(|l| l.symbol.is_some())
        })
    }

    /// Whether the symbol layers past the GPU's budget at the frame shown are drawn (none owed
    /// there, or the thread has drawn them since): a frame drawn now shows them.
    pub(crate) fn symbols_ready_now(&self) -> bool {
        let place = (self.scene, self.open_symbol());
        match self.owed_at {
            Some(at) if at == (place, self.frame) => self.ahead.asked(self.kept.symbols, place, self.frame).1,
            _ => true,
        }
    }

    /// Whether the last frame drawn owed symbol layers' frames to the thread drawing ahead (the
    /// screen is drawn again as they come).
    pub(crate) fn symbols_owed(&self) -> bool {
        self.owed_at.is_some()
    }

    /// Whether the last frame drawn showed everything the frame shown now holds.
    pub(crate) fn frame_drawn_whole(&self) -> bool {
        self.pictures_current == Some((self.kept, self.shown_revision, (self.scene, self.open_symbol(), self.frame)))
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use tooncraft_engine::geom::Vec2;
    use tooncraft_engine::project::Project;
    use tooncraft_engine::raster::Raster;

    use super::*;
    use crate::editor::Editor;

    /// A picture `side`² with a soft gradient over most of it, shifted by `seed`.
    fn painted(side: u32, seed: u32) -> Raster {
        let mut r = Raster::new(side, side);
        let (cols, rows) = r.grid();
        for ty in 0..rows {
            for tx in 0..cols {
                let Some(t) = r.tile_mut(tx, ty) else { continue };
                for (i, px) in t.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let x = tx * 64 + i as u32 % 64;
                    let y = ty * 64 + i as u32 / 64;
                    let edge = side / 8 + seed * 16;
                    if x > edge && y > edge && x < side - edge && y < side - edge {
                        *px = [(x * 255 / side) as u8, (y * 255 / side) as u8, (seed * 90) as u8, 200];
                    }
                }
            }
        }
        r
    }

    /// A scene showing a symbol (`side`²) that holds another of two big pictures, turned a little
    /// more each frame (a drawing a frame): every frame shows another frame of it.
    fn rig(side: u32) -> Project {
        let mut p = Project::new("rig", 1280, 720, 24);
        let mut rows = Vec::new();
        for k in 0..2 {
            let mut row = p.new_animation_layer("Picture");
            let mut d = p.new_drawing(1, 1);
            d.layers[0].pixels = painted(side, k);
            row.drawings = vec![d];
            rows.push(row);
        }
        let inner = p.new_symbol("Inner", (side, side), 24, rows);
        let mut row = p.new_animation_layer("Turning");
        let mut drawings = Vec::new();
        for f in 1..=48 {
            let mut d = p.new_drawing(f, 1);
            let mut l = p.new_symbol_layer("Inner", inner, Vec2::new(side as f32 / 2.0, side as f32 / 2.0));
            l.transform.position = Vec2::new(side as f32 / 2.0, side as f32 / 2.0);
            l.transform.rotation = 0.02 * f as f32;
            d.layers = vec![l];
            drawings.push(d);
        }
        row.drawings = drawings;
        let outer = p.new_symbol("Outer", (side, side), 24, vec![row]);
        let mut l = p.new_symbol_layer("Outer", outer, Vec2::new(side as f32 / 2.0, side as f32 / 2.0));
        l.transform.position = Vec2::new(640.0, 360.0);
        l.transform.scale = Vec2::new(0.6, 0.6);
        let d = &mut p.scenes[0].layers[0].drawings[0];
        d.length = 48;
        d.layers = vec![l];
        p
    }

    /// A frame drawn as the canvas draws it (its pictures made away from the editor, then taken
    /// in): whether it is up to date, and how long its pictures took to make.
    fn draw(e: &mut Editor) -> (bool, Duration) {
        let mut work = e.frame_work();
        let started = Instant::now();
        work.run();
        let ran = started.elapsed();
        let (_, current) = e.frame_after(work);
        (current, ran)
    }

    /// Waits (30 s at most) until `ready` says so.
    fn wait(mut ready: impl FnMut() -> bool) -> bool {
        let started = Instant::now();
        while !ready() {
            if started.elapsed() > Duration::from_secs(30) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        true
    }

    /// The symbol layer's picture at the frame shown, every pixel.
    fn shown(e: &Editor) -> Vec<u8> {
        let l = &e.project.scenes[0].layers[0].drawings[0].layers[0];
        l.pixels.read_rect(l.pixels.bounds())
    }

    /// Past the GPU's frames budget, a frame shows what is made and owes the rest to the thread,
    /// which draws it (and, resting, the next frames): taken in by the next frame drawn, the same
    /// pixels as the processor draws there; a frame drawn ahead is whole at its first draw, in a
    /// fraction of the time the canvas took to draw it itself (as before).
    #[test]
    fn symbols_past_the_budget_are_drawn_ahead_and_a_frame_never_waits_for_them() {
        let p = rig(1024);
        let mut e = Editor::new(p.clone());
        e.set_symbol_frames_budget(Some(1));
        e.set_symbols_drawn_ahead(true);
        let (current, first) = draw(&mut e);
        assert!(current && e.symbols_owed() && !e.frame_drawn_whole(), "left to the thread");
        assert!(wait(|| e.symbols_ready_now()), "drawn there");
        let _ = draw(&mut e);
        assert!(e.frame_drawn_whole() && !e.symbols_owed());
        let mut cpu = p.clone();
        cpu.show_symbols(0, None, 1, &mut cpu.waiting_pictures());
        let l = &cpu.scenes[0].layers[0].drawings[0].layers[0];
        assert!(shown(&e) == l.pixels.read_rect(l.pixels.bounds()), "the processor's pixels");
        // resting: the next frames drawn ahead
        let (kept, place) = (e.kept.symbols, (0, None));
        assert!(wait(|| e.ahead.asked(kept, place, 4).1), "frame 4 drawn ahead");
        e.go_to_frame(4);
        let (_, ahead) = draw(&mut e);
        assert!(e.frame_drawn_whole(), "whole at its first draw");
        // the canvas drawing it itself
        e.set_symbols_drawn_ahead(false);
        e.go_to_frame(30);
        let (_, itself) = draw(&mut e);
        assert!(e.frame_drawn_whole());
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        println!(
            "a frame's pictures made: owing its symbol {:.1} ms, drawn ahead {:.1} ms, drawn by the canvas itself {:.1} ms",
            ms(first),
            ms(ahead),
            ms(itself)
        );
        assert!(first * 4 < itself && ahead * 4 < itself, "{first:?} {ahead:?} {itself:?}");
    }

    /// The frames asked of the thread while playing (the 48 coming) are called off once playing
    /// stops at a frame with nothing past the budget: none is drawn ahead from there.
    #[test]
    fn what_is_drawn_ahead_for_playing_is_called_off_once_stopped_with_nothing_past_the_budget() {
        let mut e = Editor::new(rig(1024));
        e.set_symbol_frames_budget(Some(1));
        e.set_symbols_drawn_ahead(true);
        e.play_pause(0.0);
        let _ = draw(&mut e);
        assert!(e.ahead.drawing_played(), "the frames coming asked of the thread");
        e.play_pause(0.1);
        // room for every frame on the GPU: nothing left to draw ahead
        e.set_symbol_frames_budget(None);
        let _ = draw(&mut e);
        assert!(!e.symbols_owed() && e.frame_drawn_whole());
        assert!(wait(|| !e.ahead.busy()), "called off");
        let (kept, place) = (e.kept.symbols, (0, None));
        assert!((2..=48).all(|f| !e.ahead.asked(kept, place, f).0), "nothing asked from there");
    }

    #[test]
    fn the_processor_budget_is_a_thirty_second_of_the_devices_memory_within_its_bounds() {
        const MB: u64 = 1 << 20;
        assert_eq!(processor_budget_for(None), PROCESSOR_BUDGET_MOST);
        // the TCL's 3.8 GB: 121 MB, 60 MB of it for frames drawn ahead (about what one frame of
        // the big rig keeps drawn on the processor)
        assert_eq!(processor_budget_for(Some(3891 * MB)) / MB, 121);
        assert_eq!(processor_budget_for(Some(16 << 30)), PROCESSOR_BUDGET_MOST);
        assert_eq!(processor_budget_for(Some(1 << 30)), PROCESSOR_BUDGET_LEAST);
    }

    /// Resting, the frames drawn ahead stay within half the processor's budget, however many are
    /// asked for (the twelve after frame 1, a budget of four of the rig's frames).
    #[test]
    fn the_frames_drawn_ahead_stay_within_their_share_of_the_budget() {
        let p = rig(512);
        let outer = p.symbols[1].clip.id;
        let one = p.symbol_picture(outer, 1).map_or(1, |r| r.painted_bytes()).max(1);
        let mut e = Editor::new(p);
        e.set_symbol_frames_budget(Some(1));
        e.set_symbol_processor_budget(4 * one);
        e.set_symbols_drawn_ahead(true);
        let _ = draw(&mut e);
        assert!(wait(|| e.symbols_ready_now()));
        let _ = draw(&mut e);
        assert!(wait(|| !e.ahead.busy()));
        let _ = draw(&mut e);
        let ahead = e.symbol_pictures.ahead_bytes();
        println!("drawn ahead: {ahead} bytes kept, within {}", 2 * one);
        assert!(ahead > 0 && ahead <= 2 * one, "{ahead} of {}", 2 * one);
        // the next frame, drawn ahead, whole at its first draw
        e.go_to_frame(2);
        let _ = draw(&mut e);
        assert!(e.frame_drawn_whole());
    }

    /// The thread draws a job's frames in turn until they take its budget: with a budget of a
    /// byte, the first frame alone; the frames it didn't get to are no longer asked.
    #[test]
    fn the_frames_drawn_ahead_stop_at_their_budget() {
        let mut e = Editor::new(rig(512));
        e.set_symbol_frames_budget(Some(1));
        e.set_symbols_drawn_ahead(true);
        let kept = e.kept.symbols;
        let ahead = SymbolsAhead::default();
        let mut pictures = e.symbol_pictures.clone();
        pictures.set_drawn_ahead(false);
        ahead.want(AheadJob {
            project: e.project.frame_copy(0),
            scene: 0,
            open: None,
            frames: vec![1, 2, 3, 4],
            owed: Vec::new(),
            pictures,
            kept,
            budget: 1,
            playing: false,
        });
        assert!(wait(|| !ahead.busy()));
        let done: Vec<bool> = (1..=4).map(|f| ahead.asked(kept, (0, None), f).1).collect();
        assert_eq!(done, [true, false, false, false]);
        assert!(!ahead.asked(kept, (0, None), 3).0, "asked again when wanted");
        // what it drew, taken in: kept until read
        let (made, owed) = ahead.take(kept, (0, None)).unwrap();
        assert!(!owed.is_empty());
        e.symbol_pictures.take_ahead(&made, &owed, 1, 48);
        assert!(e.symbol_pictures.ahead_bytes() > 0);
    }
}
