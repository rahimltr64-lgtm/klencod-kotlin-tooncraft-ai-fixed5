//! What a slow frame's time went on past its own parts, for its line in the log: each effect it
//! made, with its kind, the layer, group or row it ran on and its time ([`effects_said`]); and each
//! plugin call that ran while it was drawn, by plugin and what it was told ([`plugin_call`],
//! [`calls_during`]). Only times and names, never what was drawn.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tooncraft_engine::effects::EffectTime;

/// The most effects named in a line: the rest are counted.
pub(crate) const EFFECTS_NAMED: usize = 5;
/// The most kinds of plugin call named in a line: the rest are counted.
pub(crate) const CALLS_NAMED: usize = 5;
/// The plugins' calls kept, the latest: enough for any frame's.
pub(crate) const CALLS_MOST: usize = 64;
/// A plugin call quicker than this isn't kept (it can't make a frame slow).
pub(crate) const CALL_LEAST: Duration = Duration::from_millis(1);
/// The longest plugin id and what a call was told kept, characters.
const WORDS_MOST: usize = 48;

/// `took` in the log's words: to a tenth of a millisecond under ten, whole from there.
pub(crate) fn ms_said(took: Duration) -> String {
    let ms = took.as_secs_f64() * 1000.0;
    if ms < 10.0 { format!("{ms:.1} ms") } else { format!("{ms:.0} ms") }
}

/// The effects a frame made (`times`), for its line: the slowest first, `Gaussian Blur on layer
/// "Ink" 45 ms`, the rest counted with their time; none if it made none.
pub(crate) fn effects_said(times: &[EffectTime]) -> Option<String> {
    if times.is_empty() {
        return None;
    }
    let mut sorted: Vec<&EffectTime> = times.iter().collect();
    sorted.sort_by_key(|t| std::cmp::Reverse(t.took));
    let mut parts: Vec<String> = sorted
        .iter()
        .take(EFFECTS_NAMED)
        .map(|t| format!("{} on {} {:?} {}", t.kind, t.owner.word(), t.name, ms_said(t.took)))
        .collect();
    let rest = sorted.get(EFFECTS_NAMED..).unwrap_or_default();
    if !rest.is_empty() {
        let took: Duration = rest.iter().map(|t| t.took).sum();
        parts.push(format!("and {} more ({})", rest.len(), ms_said(took)));
    }
    Some(format!("effects made: {}", parts.join(", ")))
}

/// A plugin's call: when it began, how long it took, the plugin and what it was told.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Call {
    at: Instant,
    took: Duration,
    plugin: String,
    what: String,
}

/// The plugins' latest calls (at most [`CALLS_MOST`]).
#[derive(Debug, Default)]
pub(crate) struct Calls(VecDeque<Call>);

impl Calls {
    pub(crate) const fn new() -> Calls {
        Calls(VecDeque::new())
    }

    /// Plugin `plugin` was told `what` (made only for a call kept) at `at`, taking `took`.
    pub(crate) fn add(&mut self, plugin: &str, what: impl FnOnce() -> String, at: Instant, took: Duration) {
        if took < CALL_LEAST {
            return;
        }
        let cut = |s: &str| s.chars().take(WORDS_MOST).collect::<String>();
        while self.0.len() >= CALLS_MOST {
            self.0.pop_front();
        }
        self.0.push_back(Call { at, took, plugin: cut(plugin), what: cut(&what()) });
    }

    /// The calls that ran (in part) between `from` and `to`, for a slow frame's line: by plugin and
    /// what each was told, the longest in all first, `jane.timer "timer" 30 ms (2 calls)`; none if
    /// none ran.
    pub(crate) fn during(&self, from: Instant, to: Instant) -> Option<String> {
        let mut kinds: Vec<(&str, &str, u32, Duration)> = Vec::new();
        for c in self.0.iter().filter(|c| c.at <= to && c.at + c.took >= from) {
            match kinds.iter_mut().find(|k| k.0 == c.plugin && k.1 == c.what) {
                Some(k) => {
                    k.2 += 1;
                    k.3 += c.took;
                }
                None => kinds.push((c.plugin.as_str(), c.what.as_str(), 1, c.took)),
            }
        }
        if kinds.is_empty() {
            return None;
        }
        kinds.sort_by_key(|k| std::cmp::Reverse(k.3));
        let mut parts: Vec<String> = kinds
            .iter()
            .take(CALLS_NAMED)
            .map(|(plugin, what, n, took)| {
                let n = if *n > 1 { format!(" ({n} calls)") } else { String::new() };
                format!("{plugin} {what:?} {}{n}", ms_said(*took))
            })
            .collect();
        let rest = kinds.get(CALLS_NAMED..).unwrap_or_default();
        if !rest.is_empty() {
            let took: Duration = rest.iter().map(|k| k.3).sum();
            parts.push(format!("and {} more ({})", rest.len(), ms_said(took)));
        }
        Some(format!("plugin calls meanwhile: {}", parts.join(", ")))
    }
}

static CALLS: Mutex<Calls> = Mutex::new(Calls::new());

/// Plugin `plugin` was told `what` (made only when the call is kept: one of [`CALL_LEAST`] or
/// more) at `at`, taking `took`: kept for the slow frames' lines.
pub(crate) fn plugin_call(plugin: &str, what: impl FnOnce() -> String, at: Instant, took: Duration) {
    if took < CALL_LEAST {
        return;
    }
    CALLS.lock().add(plugin, what, at, took);
}

/// The plugins' calls that ran between `from` and `to` (see [`Calls::during`]); none if none ran,
/// or the calls are held just now (never waits).
pub(crate) fn calls_during(from: Instant, to: Instant) -> Option<String> {
    CALLS.try_lock()?.during(from, to)
}

/// What a message to a plugin (its text, JSON) tells it, for the log: its type (`timer`,
/// `command`), an event's name with it (`event frame changed`).
pub(crate) fn message_what(text: &str) -> String {
    let field = |name: &str| -> Option<&str> {
        let key = format!("\"{name}\":\"");
        let start = text.find(&key)? + key.len();
        let rest = text.get(start..)?;
        rest.get(..rest.find('"')?)
    };
    match field("type") {
        Some("event") => format!("event {}", field("event").unwrap_or("of a kind not told")),
        Some(kind) => kind.to_owned(),
        None => "a message".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tooncraft_engine::effects::EffectOwner;

    fn time(kind: &'static str, owner: EffectOwner, name: &str, us: u64) -> EffectTime {
        EffectTime { kind, owner, name: name.into(), took: Duration::from_micros(us) }
    }

    #[test]
    fn a_slow_frame_names_its_effects_the_slowest_first() {
        assert_eq!(effects_said(&[]), None);
        let mut times = vec![
            time("Stroke", EffectOwner::Layer, "Ink", 3_140),
            time("Gaussian Blur", EffectOwner::Layer, "Ink", 45_200),
            time("Drop Shadow", EffectOwner::LayerGroup, "Character \"A\"", 12_000),
            time("laying together", EffectOwner::Row, "Row 2", 800),
        ];
        assert_eq!(
            effects_said(&times).unwrap(),
            "effects made: Gaussian Blur on layer \"Ink\" 45 ms, Drop Shadow on group \"Character \\\"A\\\"\" 12 ms, \
             Stroke on layer \"Ink\" 3.1 ms, laying together on row \"Row 2\" 0.8 ms"
        );
        for i in 0..4 {
            times.push(time("Pixelate", EffectOwner::RowGroup, "Scene", 100 + i));
        }
        let said = effects_said(&times).unwrap();
        assert!(said.ends_with(", Pixelate on group of rows \"Scene\" 0.1 ms, and 3 more (0.3 ms)"), "{said}");
    }

    #[test]
    fn a_slow_frame_names_the_plugin_calls_that_ran_while_it_was_drawn() {
        let ms = Duration::from_millis;
        let base = Instant::now();
        let t0 = base + ms(1_000);
        let mut calls = Calls::new();
        // too quick to keep, whatever it was
        calls.add(
            "jane.quick",
            || panic!("a call too quick to keep is never asked what it was"),
            t0,
            Duration::from_micros(300),
        );
        calls.add("jane.timer", || "timer".into(), t0, ms(20));
        calls.add("jane.timer", || "timer".into(), t0 + ms(30), ms(10));
        calls.add("bob.sync", || "event frame changed".into(), t0 + ms(35), ms(40));
        // before the frame, and after it
        calls.add("old.one", || "command".into(), base + ms(500), ms(5));
        calls.add("late.one", || "command".into(), t0 + ms(400), ms(5));
        assert_eq!(
            calls.during(t0 + ms(10), t0 + ms(110)).unwrap(),
            "plugin calls meanwhile: bob.sync \"event frame changed\" 40 ms, jane.timer \"timer\" 30 ms (2 calls)"
        );
        assert_eq!(calls.during(t0 + ms(200), t0 + ms(300)), None);
        // only the latest are kept
        for i in 0..200u64 {
            calls.add("many", || "timer".into(), t0 + ms(1_000 + i), ms(1));
        }
        assert_eq!(calls.0.len(), CALLS_MOST);
        assert_eq!(calls.during(t0, t0 + ms(110)), None);
    }

    #[test]
    fn a_message_is_named_by_its_type() {
        assert_eq!(message_what(r#"{"timer":3,"type":"timer"}"#), "timer");
        assert_eq!(message_what(r#"{"event":"frame changed","frame":4,"type":"event"}"#), "event frame changed");
        assert_eq!(message_what("not json"), "a message");
    }

    /// Keeping a call costs next to nothing: a quick one is passed by at once, a kept one is a
    /// few allocations (well under ten microseconds in a debug build; it took a millisecond).
    #[test]
    fn keeping_a_plugin_call_costs_next_to_nothing() {
        let mut calls = Calls::new();
        let n = 20_000u32;
        let t0 = Instant::now();
        let started = Instant::now();
        for _ in 0..n {
            calls.add("jane.quick", || "timer".into(), t0, Duration::from_micros(10));
        }
        let quick = started.elapsed() / n;
        let started = Instant::now();
        for _ in 0..n {
            calls.add("jane.timer", || "timer".into(), t0, Duration::from_millis(2));
        }
        let kept = started.elapsed() / n;
        println!("a plugin call: {quick:?} passed by, {kept:?} kept");
        assert!(quick < Duration::from_micros(1) && kept < Duration::from_micros(10), "{quick:?} {kept:?}");
    }
}
