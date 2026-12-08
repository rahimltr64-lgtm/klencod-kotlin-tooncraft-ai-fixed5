//! How long each effect took to make its picture, for the log's slow frames: the effects' cache
//! keeps what each effect it ran took, with the layer, group or row it ran on, until it is asked
//! ([`super::EffectCache::take_times`]). Only the time is kept, never what was drawn.
//!
//! The chain tells each effect's time as it runs ([`record`]); the cache watches the chain for the
//! time of each picture it makes ([`timed`]) and keeps the times under the picture's owner. A chain
//! run with nobody watching (an export's, a symbol's) keeps nothing.

use std::time::Duration;

use super::{EffectKind, default_name};

/// What an effect ran on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// A drawing's layer.
    Layer,
    /// A group of a drawing's layers.
    LayerGroup,
    /// A row of the timeline (its drawing's layers laid together).
    Row,
    /// A group of rows.
    RowGroup,
}

impl Owner {
    /// The owner's kind in the log's words: `layer`, `group`, `row`, `group of rows`.
    pub fn word(self) -> &'static str {
        match self {
            Owner::Layer => "layer",
            Owner::LayerGroup => "group",
            Owner::Row => "row",
            Owner::RowGroup => "group of rows",
        }
    }
}

/// One effect's picture made: the effect's kind (as the app first names it), what it ran on and
/// that one's name, and how long it took.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectTime {
    pub kind: &'static str,
    pub owner: Owner,
    pub name: String,
    pub took: Duration,
}

/// What laying a group's or a row's pictures together for its effects is called in the times.
pub const LAID_TOGETHER: &str = "laying together";
/// What drawing shapes or text at the quality's full size for their effects is called.
pub const DRAWN_FULL_SIZE: &str = "drawing at full size";
/// What bending a layer's picture by its bones is called.
pub const BENT_BY_BONES: &str = "Bones";

/// The most times kept between two asks: past it the quickest goes.
pub const TIMES_MOST: usize = 64;
/// The longest owner's name kept, characters.
pub const NAME_MOST: usize = 40;

// (const already: the lint misreads the Android target's thread locals)
#[allow(clippy::missing_const_for_thread_local)]
mod per_thread {
    use std::cell::RefCell;
    use std::time::Duration;

    thread_local! {
        /// The times told on this thread while [`super::timed`] watches.
        pub(super) static WATCHED: RefCell<Option<Vec<(&'static str, Duration)>>> = const { RefCell::new(None) };
    }
}

use per_thread::WATCHED;

/// An effect of `kind` ran on this thread in `took`: kept while [`timed`] watches.
pub(crate) fn record(kind: &EffectKind, took: Duration) {
    record_as(default_name(kind.file_kind()), took);
}

/// A step called `what` took `took` on this thread: kept while [`timed`] watches.
pub(crate) fn record_as(what: &'static str, took: Duration) {
    WATCHED.with(|w| {
        if let Ok(mut w) = w.try_borrow_mut()
            && let Some(list) = w.as_mut()
        {
            list.push((what, took));
        }
    });
}

/// What `f` returns, and each step it told on this thread with its time, in order.
pub(crate) fn timed<T>(f: impl FnOnce() -> T) -> (T, Vec<(&'static str, Duration)>) {
    let before = WATCHED.with(|w| w.try_borrow_mut().map(|mut w| w.replace(Vec::new())).ok().flatten());
    let out = f();
    let list = WATCHED.with(|w| w.try_borrow_mut().map(|mut w| std::mem::replace(&mut *w, before)).ok().flatten());
    (out, list.unwrap_or_default())
}

/// Keeps `list`'s times in `times` under `owner` named `name` (cut to [`NAME_MOST`]); past
/// [`TIMES_MOST`] the quickest go.
pub(crate) fn keep(times: &mut Vec<EffectTime>, owner: Owner, name: &str, list: Vec<(&'static str, Duration)>) {
    if list.is_empty() {
        return;
    }
    let name: String = name.chars().take(NAME_MOST).collect();
    for (kind, took) in list {
        times.push(EffectTime { kind, owner, name: name.clone(), took });
    }
    while times.len() > TIMES_MOST {
        let quickest = times.iter().enumerate().min_by_key(|(_, t)| t.took).map(|(i, _)| i);
        match quickest {
            Some(i) => {
                times.swap_remove(i);
            }
            None => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_watched_is_kept_and_watches_do_not_leak() {
        record_as("unwatched", Duration::from_millis(5));
        let ((), list) = timed(|| {
            record_as("a", Duration::from_millis(1));
            record(&EffectKind::new(super::super::GAUSSIAN_BLUR), Duration::from_millis(2));
        });
        assert_eq!(list, [("a", Duration::from_millis(1)), ("Gaussian Blur", Duration::from_millis(2))]);
        // after the watch, nothing more is kept
        record_as("after", Duration::from_millis(1));
        let ((), list) = timed(|| {});
        assert!(list.is_empty(), "{list:?}");
    }

    #[test]
    fn the_times_kept_are_bounded_the_quickest_going() {
        let mut times = Vec::new();
        for i in 0..200u64 {
            keep(&mut times, Owner::Layer, &"n".repeat(100), vec![("Stroke", Duration::from_micros(i))]);
        }
        assert_eq!(times.len(), TIMES_MOST);
        assert!(times.iter().all(|t| t.took >= Duration::from_micros(200 - TIMES_MOST as u64)), "{times:?}");
        assert!(times.iter().all(|t| t.name.chars().count() == NAME_MOST));
    }

    /// Telling a time costs next to nothing, watched or not (well under a microsecond each in a
    /// debug build; an effect takes a thousand times that).
    #[test]
    fn telling_a_time_costs_next_to_nothing() {
        let n = 100_000u32;
        let started = std::time::Instant::now();
        for _ in 0..n {
            record_as("x", Duration::ZERO);
        }
        let unwatched = started.elapsed() / n;
        let started = std::time::Instant::now();
        let ((), list) = timed(|| {
            for _ in 0..n {
                record_as("x", Duration::ZERO);
            }
        });
        let watched = started.elapsed() / n;
        assert_eq!(list.len(), n as usize);
        println!("a time told: {unwatched:?} unwatched, {watched:?} watched");
        assert!(
            unwatched < Duration::from_micros(2) && watched < Duration::from_micros(2),
            "{unwatched:?} {watched:?}"
        );
    }
}
