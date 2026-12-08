//! The Export page's preview made away from the interface's thread.
//!
//! Drawing the preview's frame can take seconds (a big rig's symbols drawn from scratch, the
//! frame smoothed), so the interfaces never draw it themselves: they ask for the preview as the
//! page now is and get the last picture made (none at first) and whether it is the page's as it
//! is, while a thread of its own draws the one wanted from a copy of what it needs, the session
//! not held. Asked again for something else meanwhile, it draws that next (the newest wanted
//! only); what it was drawing still shows until then.

use std::sync::Arc;

use parking_lot::Mutex;
use tooncraft_engine::export::frames::At;
use tooncraft_engine::export::gif::{self, GifOptions};
use tooncraft_engine::export::render::{Antialiasing, Resampling};
use tooncraft_engine::project::{Id, Project};

use crate::Thumbnail;

/// What a preview shows: the project as it was then, the frame, the size and how it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PreviewKey {
    pub revision: u64,
    pub clip: Option<Id>,
    pub scene: usize,
    pub at: Option<At>,
    pub width: u32,
    pub height: u32,
    pub resampling: Resampling,
    pub aa: Antialiasing,
    pub gif: Option<GifOptions>,
}

/// A preview to draw: what it shows, and the project it is drawn from.
pub(crate) struct PreviewJob {
    pub key: PreviewKey,
    pub project: Project,
}

/// The preview's work: the last picture made (with what it shows and its number), what is being
/// drawn, and what is wanted after it.
#[derive(Default)]
struct Work {
    made: Option<(PreviewKey, Thumbnail, u64)>,
    drawing: Option<PreviewKey>,
    next: Option<PreviewJob>,
    made_count: u64,
}

/// The preview's maker, kept with the export's state.
#[derive(Clone, Default)]
pub(crate) struct Previews(Arc<Mutex<Work>>);

impl std::fmt::Debug for Previews {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Previews")
    }
}

/// What [`Previews::shown`] gives: the picture made last when it isn't the one the caller has
/// (none when it is, or none is made yet), its number, and whether it shows the page as it is.
pub(crate) struct Shown {
    pub picture: Option<Thumbnail>,
    pub number: u64,
    pub current: bool,
}

impl Previews {
    /// The preview for `key`: whether it is made; when it isn't and isn't being drawn or wanted,
    /// it is wanted (`job` makes its drawing, called only then).
    pub(crate) fn shown(&self, key: &PreviewKey, known: u64, job: impl FnOnce() -> Option<PreviewJob>) -> Shown {
        let mut work = self.0.lock();
        let current = work.made.as_ref().is_some_and(|(k, _, _)| k == key);
        let under_way = work.drawing.as_ref() == Some(key) || work.next.as_ref().is_some_and(|j| &j.key == key);
        if !current
            && !under_way
            && let Some(job) = job()
        {
            work.next = Some(job);
            if work.drawing.is_none() {
                self.start(&mut work);
            }
        }
        let number = work.made.as_ref().map_or(0, |(_, _, n)| *n);
        let picture = work.made.as_ref().filter(|(_, _, n)| *n != known).map(|(_, p, _)| p.clone());
        Shown { picture, number, current }
    }

    /// Lets go of the pictures and of what is wanted (the page closed); one being drawn is let go
    /// of when it is done.
    pub(crate) fn forget(&self) {
        let mut work = self.0.lock();
        work.made = None;
        work.next = None;
    }

    /// Starts the thread drawing what is wanted, then whatever is wanted next, until nothing is.
    fn start(&self, work: &mut Work) {
        let Some(first) = work.next.take() else { return };
        work.drawing = Some(first.key.clone());
        let shared = Arc::clone(&self.0);
        let spawned = std::thread::Builder::new().name("export preview".into()).spawn(move || {
            let mut job = first;
            loop {
                let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw(&job)));
                let mut work = shared.lock();
                if let Ok(picture) = made {
                    work.made_count += 1;
                    let n = work.made_count;
                    work.made = Some((job.key.clone(), picture, n));
                }
                match work.next.take() {
                    Some(next) => {
                        work.drawing = Some(next.key.clone());
                        job = next;
                    }
                    None => {
                        work.drawing = None;
                        return;
                    }
                }
            }
        });
        // no thread to be had: nothing is drawn, asked for again next time
        if spawned.is_err() {
            work.drawing = None;
        }
    }
}

/// The preview `job` wants drawn: its frame at its size (clear where there is none), as a GIF
/// shows it on the GIF's tab.
pub(crate) fn draw(job: &PreviewJob) -> Thumbnail {
    let k = &job.key;
    let (w, h) = (k.width, k.height);
    let mut pixels = match k.at {
        Some(at) => crate::export::draw(&job.project, at, w, h, k.resampling, k.aa),
        None => vec![0; w as usize * h as usize * 4],
    };
    if let Some(opts) = k.gif {
        pixels = gif::as_shown(&pixels, w, opts);
    }
    Thumbnail { width: w, height: h, pixels }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use tooncraft_engine::projfile::EditState;

    use crate::{ExportControl, Session};

    /// The demo with its ball's first pose a symbol, smoothed the most on every frame: a preview
    /// slow to draw.
    fn heavy() -> std::sync::Arc<Session> {
        let mut p = crate::demo::project();
        let mut scene = p.scenes.remove(0);
        let size = (p.width, p.height);
        p.symbol_from_drawing(&mut scene, size, 0, 0).unwrap();
        p.scenes.push(scene);
        let s = Session::new();
        s.open_project_file(tooncraft_engine::projfile::write(&p, &EditState::default(), 0).unwrap()).unwrap();
        s.export_open();
        s.export_choose(ExportControl::AaQuality, 0);
        s.export_choose(ExportControl::AaMode, 1);
        s
    }

    #[test]
    fn the_export_pages_preview_never_holds_the_interface_while_it_is_drawn() {
        let s = heavy();
        let (w, h) = (960, 540);
        // drawn here and now (as the interfaces did): the time it takes
        let t = Instant::now();
        let first = s.export_preview(w, h);
        let alone = t.elapsed();
        // asked as the interfaces ask, every few milliseconds, with another call of the page's
        // between: neither ever waits on the drawing
        let mut worst = Duration::ZERO;
        let mut known = 0;
        let mut shown_first = None;
        let until = Instant::now() + Duration::from_secs(60);
        loop {
            let t = Instant::now();
            let shown = s.export_preview_shown(w, h, known);
            let _ = s.export_page(false);
            worst = worst.max(t.elapsed());
            if let Some(p) = shown.picture {
                shown_first = Some(p);
            }
            known = shown.number;
            if shown.current || Instant::now() > until {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(shown_first.as_ref(), Some(&first), "the preview made away is the one drawn here");
        // another frame: what was made shows (not current) until the new one is, never waited for
        s.set_export_preview_frame(9);
        let want = s.export_preview(w, h);
        let shown = s.export_preview_shown(w, h, known);
        assert!(shown.picture.is_none() && !shown.current, "the last picture stays the interface's meanwhile");
        let until = Instant::now() + Duration::from_secs(60);
        let mut last = None;
        loop {
            let t = Instant::now();
            let shown = s.export_preview_shown(w, h, known);
            worst = worst.max(t.elapsed());
            if let Some(p) = shown.picture {
                last = Some(p);
            }
            known = shown.number;
            if shown.current || Instant::now() > until {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(last.as_ref(), Some(&want));
        println!("the preview drawn alone {alone:?}; the interface's calls took {worst:?} at most");
        assert!(worst < Duration::from_millis(50), "{worst:?} (the preview alone: {alone:?})");
        // closing the page lets the pictures go
        s.export_close();
        s.export_open();
        assert!(s.export_preview_shown(w, h, 0).picture.is_none());
    }
}
