//! The trail: the last things done, kept in memory (each note of the log's, told or left out by
//! its bounds, and the editor's own steps: undo and redo, a tool taken up, playback started or
//! stopped, the frame moved to, a change made and where), never a name or what was drawn. It goes
//! into the log when the log is shared and when the app panics, so that what led up to a problem
//! is there even where the notes' bounds left it out.

use std::collections::VecDeque;

use parking_lot::Mutex;

/// How many of the last things done are kept.
pub const TRAIL_MOST: usize = 100;
/// The longest an entry is kept, characters.
const ENTRY_MOST: usize = 200;

/// The last things done: when (Unix ms), what kind, what.
#[derive(Debug, Default)]
pub(crate) struct Trail {
    entries: VecDeque<(i64, String, String)>,
}

impl Trail {
    pub(crate) const fn new() -> Trail {
        Trail { entries: VecDeque::new() }
    }

    /// `text` of `kind` done at `at_ms`; one of the same kind (`frame` moved to while scrubbing)
    /// just before it is replaced when `replaces`, so a scrub is one entry.
    pub(crate) fn add(&mut self, at_ms: i64, kind: &str, text: &str, replaces: bool) {
        if replaces && self.entries.back().is_some_and(|(_, k, _)| k == kind) {
            self.entries.pop_back();
        }
        while self.entries.len() >= TRAIL_MOST {
            self.entries.pop_front();
        }
        let text: String = text.chars().take(ENTRY_MOST).collect();
        self.entries.push_back((at_ms, kind.to_owned(), text));
    }

    /// The trail as lines, the oldest first: `14:03:07.250 interface: settings opened`.
    pub(crate) fn lines(&self) -> Vec<String> {
        self.entries.iter().map(|(at, kind, text)| format!("{} {kind}: {text}", super::clock(*at))).collect()
    }
}

static TRAIL: Mutex<Trail> = Mutex::new(Trail::new());

/// Adds `text` of `kind` to the trail.
pub fn trail(kind: &str, text: &str) {
    add(kind, text, false);
}

/// Adds `text` of `kind` to the trail in place of one of the same kind just before it.
pub fn trail_replacing(kind: &str, text: &str) {
    add(kind, text, true);
}

fn add(kind: &str, text: &str, replaces: bool) {
    let now = crate::unix_now_ms();
    #[cfg(test)]
    if capture::took(now, kind, text, replaces) {
        return;
    }
    // (never waits: a panic while the trail is held leaves the entry out)
    if let Some(mut t) = TRAIL.try_lock() {
        t.add(now, kind, text, replaces);
    }
}

/// The trail's lines, the oldest first (none if it is held just now: never waits).
pub(crate) fn trail_lines() -> Vec<String> {
    TRAIL.try_lock().map(|t| t.lines()).unwrap_or_default()
}

/// Writes the trail into the log (`why`: "the log shared", "a panic"); never waits for it.
pub fn tell_trail(why: &str) {
    let lines = trail_lines();
    if lines.is_empty() {
        return;
    }
    log::info!(target: "trail", "the last {} things done, the oldest first ({why}):\n  {}", lines.len(), lines.join("\n  "));
}

/// The trail of a thread capturing the notes (tests): its own.
#[cfg(test)]
pub(crate) mod capture {
    use std::cell::RefCell;

    use super::Trail;

    thread_local! {
        static CAPTURED: RefCell<Option<Trail>> = const { RefCell::new(None) };
    }

    /// What `f` does, and the trail it left on this thread (its lines, the times left out).
    pub(crate) fn captured<T>(f: impl FnOnce() -> T) -> (T, Vec<String>) {
        CAPTURED.with(|c| *c.borrow_mut() = Some(Trail::new()));
        let out = f();
        let trail = CAPTURED.with(|c| c.borrow_mut().take()).unwrap_or_default();
        let lines = trail.entries.iter().map(|(_, kind, text)| format!("{kind}: {text}")).collect();
        (out, lines)
    }

    pub(super) fn took(at: i64, kind: &str, text: &str, replaces: bool) -> bool {
        CAPTURED.with(|c| {
            let mut c = c.borrow_mut();
            let Some(trail) = c.as_mut() else { return false };
            trail.add(at, kind, text, replaces);
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trail keeps the last hundred things, the oldest going first; a scrub is one entry; an
    /// entry is cut short.
    #[test]
    fn the_trail_keeps_the_last_hundred_things_done() {
        let mut t = Trail::new();
        for i in 0..250 {
            t.add(1_000 * i64::from(i), "stroke", &format!("stroke {i}"), false);
        }
        let lines = t.lines();
        assert_eq!(lines.len(), TRAIL_MOST);
        assert!(lines[0].ends_with(" stroke: stroke 150"), "{}", lines[0]);
        assert!(lines[99].ends_with(" stroke: stroke 249"), "{}", lines[99]);
        for f in 1..=40 {
            t.add(0, "frame", &format!("frame {f}"), true);
        }
        let lines = t.lines();
        assert_eq!(lines.len(), TRAIL_MOST);
        assert!(lines[99].ends_with("frame: frame 40") && lines[98].ends_with("stroke: stroke 249"), "{lines:?}");
        t.add(0, "x", &"y".repeat(1000), false);
        assert_eq!(t.lines()[99], format!("00:00:00.000 x: {}", "y".repeat(ENTRY_MOST)));
    }

    /// The editor's steps go on the trail: a tool taken up, a change and where, undo and redo, the
    /// frame moved to (once for a scrub).
    #[test]
    fn the_editor_s_steps_go_on_the_trail() {
        let s = crate::Session::new();
        let ((), lines) = capture::captured(|| {
            s.tap_tool(crate::Tool::Eraser);
            for f in 2..=6 {
                s.go_to_frame(f);
            }
            s.undo();
        });
        assert!(lines.iter().any(|l| l == "tool: the eraser taken up"), "{lines:#?}");
        assert_eq!(lines.iter().filter(|l| l.starts_with("frame: ")).count(), 1, "{lines:#?}");
        assert!(lines.iter().any(|l| l == "frame: moved to frame 6"), "{lines:#?}");
        assert!(lines.iter().any(|l| l.starts_with("undo: ")), "{lines:#?}");
    }
}
