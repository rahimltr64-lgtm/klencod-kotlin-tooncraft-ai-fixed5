//! The run's worst moments: its slowest frames (the canvas's and the interface's) and the longest
//! stalls of the app's thread, each with what the app was doing then (the tool and brush in hand,
//! the rows, the canvas, the zoom, the frame, effects shown or not, playing or not, how hot the
//! device ran). The five slowest are kept as they come and told as one summary when the app goes
//! to the background or closes, and when the log is shared ([`tell_worst`]): a log then says at a
//! glance where the run was slowest, whatever the slow frames' bounds left out.

use parking_lot::Mutex;

use super::interface::CanvasAbout;

/// How many of the worst moments are kept and told.
pub const WORST_MOST: usize = 5;

/// What kind of moment it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Moment {
    /// A frame of the canvas's: gathered, its pictures made, drawn.
    Canvas,
    /// A frame of the interface's: its controls and the canvas, as the system measured it.
    Interface,
    /// The app's thread not answering.
    Stall,
}

impl Moment {
    fn words(self) -> &'static str {
        match self {
            Moment::Canvas => "a canvas frame",
            Moment::Interface => "an interface frame",
            Moment::Stall => "the app's thread stalled",
        }
    }
}

/// One of the worst moments: how long, what kind, when (Unix ms) and what the app was doing.
#[derive(Clone, Debug, PartialEq)]
struct Worst {
    ms: u64,
    moment: Moment,
    at: i64,
    doing: String,
}

/// The worst moments so far, the slowest first; and whether one came since they were last told.
#[derive(Debug, Default)]
pub(crate) struct WorstMoments {
    list: Vec<Worst>,
    fresh: bool,
}

impl WorstMoments {
    pub(crate) const fn new() -> WorstMoments {
        WorstMoments { list: Vec::new(), fresh: false }
    }

    /// Whether a moment of `ms` would be kept (it is among the slowest so far).
    pub(crate) fn wants(&self, ms: u64) -> bool {
        self.list.len() < WORST_MOST || self.list.last().is_some_and(|w| w.ms < ms)
    }

    /// A moment of `ms` at `at` (Unix ms), the app `doing` as it says: kept if it is among the
    /// slowest (the slowest of those kept going past [`WORST_MOST`]).
    pub(crate) fn offer(&mut self, ms: u64, moment: Moment, at: i64, doing: String) {
        if !self.wants(ms) {
            return;
        }
        let place = self.list.partition_point(|w| w.ms >= ms);
        self.list.insert(place, Worst { ms, moment, at, doing });
        self.list.truncate(WORST_MOST);
        self.fresh = true;
    }

    /// The summary for the log (`why` it is told: "the app went to the background"), if a moment
    /// came since it was last told: `the 3 slowest moments so far this run, the slowest first (...)`
    /// and a line each, `812 ms, a canvas frame at 14:03:07.250: ...`.
    pub(crate) fn summary(&mut self, why: &str) -> Option<String> {
        if !self.fresh {
            return None;
        }
        self.fresh = false;
        let lines: Vec<String> = self
            .list
            .iter()
            .map(|w| format!("{} ms, {} at {}: {}", w.ms, w.moment.words(), super::clock(w.at), w.doing))
            .collect();
        let n = lines.len();
        let what = if n == 1 { "moment".to_owned() } else { format!("{n} slowest moments") };
        Some(format!("the {what} so far this run, the slowest first ({why}):\n  {}", lines.join("\n  ")))
    }
}

static WORST: Mutex<WorstMoments> = Mutex::new(WorstMoments::new());

/// What the canvas showed when last drawn: what a moment with nothing of its own says (a stall).
#[cfg(not(test))]
static LAST_SHOWN: Mutex<Option<CanvasAbout>> = Mutex::new(None);

#[cfg(test)]
thread_local! {
    // (each test thread its own: another test drawing many frames at once never hides it)
    static LAST_SHOWN: Mutex<Option<CanvasAbout>> = const { Mutex::new(None) };
}

/// `f` on what the canvas showed when last drawn.
#[cfg(not(test))]
fn with_last_shown<R>(f: impl FnOnce(&Mutex<Option<CanvasAbout>>) -> R) -> R {
    f(&LAST_SHOWN)
}

/// `f` on what the canvas showed when last drawn, on this test thread.
#[cfg(test)]
fn with_last_shown<R>(f: impl FnOnce(&Mutex<Option<CanvasAbout>>) -> R) -> R {
    LAST_SHOWN.with(f)
}

/// The canvas drew a frame showing `about` (each frame: kept for the moments that can't look).
pub(crate) fn shown(about: CanvasAbout) {
    with_last_shown(|l| {
        if let Some(mut last) = l.try_lock() {
            *last = Some(about);
        }
    });
}

/// What the canvas showed when last drawn, in words (`as last drawn, the brush in hand, ...`); for a
/// moment with nothing of its own to say.
pub(crate) fn last_shown() -> String {
    match with_last_shown(|l| l.try_lock().and_then(|l| *l)) {
        Some(about) => format!("as last drawn, {}", about.doing(None, None)),
        None => "nothing drawn yet".to_owned(),
    }
}

/// `doing` with how hot the device runs after it, where that is told.
pub(crate) fn with_heat(mut doing: String) -> String {
    if let Some(heat) = super::device::heat_said() {
        doing.push_str("; ");
        doing.push_str(&heat);
    }
    doing
}

/// A moment of `ms` (`moment`) just now, the app doing as `doing` says (made only if it is kept):
/// kept if it is among the run's slowest.
pub(crate) fn offer(ms: u64, moment: Moment, doing: impl FnOnce() -> String) {
    // (held only for a look and to put it in: what the app was doing is made with nothing held,
    // as it may look at the session)
    if !WORST.lock().wants(ms) {
        return;
    }
    let doing = doing();
    WORST.lock().offer(ms, moment, crate::unix_now_ms(), doing);
}

/// Writes the run's worst moments so far into the log (`why` they are told: "the app closed"), if
/// one came since they were last told.
pub fn tell_worst(why: &str) {
    let summary = WORST.lock().summary(why);
    if let Some(summary) = summary {
        log::info!(target: "worst", "{summary}");
    }
}

/// The app went to the background (out of sight): the run's worst moments so far go in the log,
/// as the system may end it any time after.
#[uniffi::export]
pub fn log_app_in_background() {
    tell_worst("the app went to the background");
    log::logger().flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The five slowest are kept, the slowest first, each told with when and what the app was
    /// doing; the summary is told again only once another came.
    #[test]
    fn the_five_slowest_moments_are_kept_and_told_once_each_time_one_comes() {
        let mut w = WorstMoments::new();
        assert_eq!(w.summary("the app closed"), None, "none yet");
        // 14:03:07.250 UTC on 2026-11-29
        let at = 1_795_960_987_250;
        w.offer(150, Moment::Canvas, at, "the first".into());
        assert_eq!(
            w.summary("the app went to the background").unwrap(),
            "the moment so far this run, the slowest first (the app went to the background):\n  \
             150 ms, a canvas frame at 14:03:07.250: the first"
        );
        assert_eq!(w.summary("the app closed"), None, "nothing came since");
        for (i, ms) in [120, 900, 300, 101, 640, 450, 110].into_iter().enumerate() {
            let moment = if i % 2 == 0 { Moment::Interface } else { Moment::Stall };
            w.offer(ms, moment, at + 1_000 * (i as i64 + 1), format!("number {i}"));
        }
        let told = w.summary("the app closed").unwrap();
        assert_eq!(
            told,
            "the 5 slowest moments so far this run, the slowest first (the app closed):\n  \
             900 ms, the app's thread stalled at 14:03:09.250: number 1\n  \
             640 ms, an interface frame at 14:03:12.250: number 4\n  \
             450 ms, the app's thread stalled at 14:03:13.250: number 5\n  \
             300 ms, an interface frame at 14:03:10.250: number 2\n  \
             150 ms, a canvas frame at 14:03:07.250: the first"
        );
        // a quicker one than all five changes nothing
        assert!(!w.wants(150));
        w.offer(150, Moment::Canvas, at, "too quick".into());
        assert_eq!(w.summary("the app closed"), None);
    }

    /// A slow canvas frame, a slow interface frame and a stall come in as the run's worst moments,
    /// each saying what the app was doing (a stall, as the canvas was last drawn).
    #[test]
    fn slow_frames_and_stalls_come_in_with_what_the_app_was_doing() {
        let s = crate::Session::new();
        s.tap_tool(crate::Tool::Eraser);
        let g = crate::gather(&mut s.shared.state.lock(), 0.0);
        // (longer than any other test's, so they are the three slowest)
        s.shared.frame_took(&g, std::time::Duration::from_secs(900));
        s.note_interface_frame(1_000_001, "layout 1000001 ms".into());
        crate::applog::ThreadWatch::default().tell(crate::applog::WatchTold::Answered { ms: 1_000_002 }, String::new());
        let told: Vec<Worst> = WORST.lock().list.iter().take(3).cloned().collect();
        let kinds: Vec<Moment> = told.iter().map(|w| w.moment).collect();
        assert_eq!(kinds, [Moment::Stall, Moment::Interface, Moment::Canvas]);
        assert_eq!((told[0].ms, told[1].ms), (1_000_002, 1_000_001));
        assert!((900_000..901_000).contains(&told[2].ms), "{}", told[2].ms);
        let canvas = &told[2].doing;
        assert!(
            canvas.contains(" ms gathering, 0 ms making its pictures, 900000 ms drawing; the eraser ("),
            "{canvas}"
        );
        assert!(canvas.contains(" in hand, 1 row, ") && canvas.contains(" on a 1920×1080 canvas, zoom "), "{canvas}");
        assert!(canvas.contains(", frame 1, effects ") && canvas.contains(", not playing"), "{canvas}");
        let interface = &told[1].doing;
        assert!(interface.starts_with("layout 1000001 ms; open: nothing; the eraser ("), "{interface}");
        let stall = &told[0].doing;
        assert!(stall.starts_with("as last drawn, the "), "{stall}");
    }

    /// Keeping the moments costs next to nothing each frame: what the canvas shows kept, a quick
    /// moment passed by (well under a microsecond each in a debug build).
    #[test]
    fn keeping_the_worst_moments_costs_next_to_nothing_each_frame() {
        let mut w = WorstMoments::new();
        for i in 0..WORST_MOST as u64 {
            w.offer(10_000 + i, Moment::Canvas, 0, String::new());
        }
        let s = crate::Session::new();
        let about = CanvasAbout::of(&s.shared.state.lock().editor);
        let n = 100_000u32;
        let started = std::time::Instant::now();
        for i in 0..n {
            shown(about);
            if w.wants(u64::from(i % 200)) {
                w.offer(1, Moment::Canvas, 0, String::new());
            }
        }
        let each = started.elapsed() / n;
        println!("a frame's part in the worst moments: {each:?}");
        assert!(each < std::time::Duration::from_micros(1), "{each:?}");
    }
}
