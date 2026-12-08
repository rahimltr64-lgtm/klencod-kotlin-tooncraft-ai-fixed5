//! Values of ToonCraft's own features a plugin may hold while it runs (`app.hold`,
//! `docs/plugins.md`): whether a two-finger gesture leaves the canvas's turn alone, whether a quick
//! pinch fits the canvas, whether undo and redo show their notice. Each is a value the app has
//! without any plugin (its usual one), read by the feature's own code the same way whoever holds
//! it; a held value lasts while the plugin holding it runs, and the usual comes back as it stops.

use crate::plugins::caps::{AppValue, ValueKind};

/// A two-finger gesture leaves the canvas's turn as it is.
pub(crate) const KEEP_TURN: &str = "gesture.keep_turn";
/// A quick pinch in leaves the canvas's size as it is, rather than fitting it.
pub(crate) const KEEP_FIT: &str = "gesture.keep_fit";
/// Undo and redo go by without their notice.
pub(crate) const UNDO_HIDDEN: &str = "notices.undo_hidden";
/// How near square a turned canvas goes square as a two-finger gesture ends, in hundredths of a
/// radian (the app's usual: [`crate::editor::SQUARE_UP_WITHIN`]).
pub(crate) const SQUARE_WITHIN: &str = "gesture.square_within";

/// Every value a plugin may hold, by key. Only ever added to.
pub(crate) const VALUES: &[AppValue] = &[
    AppValue {
        key: KEEP_TURN,
        kind: ValueKind::Switch,
        usual: 0,
        words: "A two-finger gesture leaves the canvas's turn as it is.",
    },
    AppValue {
        key: KEEP_FIT,
        kind: ValueKind::Switch,
        usual: 0,
        words: "A quick pinch in leaves the canvas's size as it is, rather than fitting it.",
    },
    AppValue {
        key: UNDO_HIDDEN,
        kind: ValueKind::Switch,
        usual: 0,
        words: "Undo and redo go by without their notice.",
    },
    AppValue {
        key: SQUARE_WITHIN,
        kind: ValueKind::Whole(0, 78),
        usual: 6,
        words: "How near square, in hundredths of a radian, a turned canvas goes square as a two-finger gesture ends.",
    },
];

/// The values plugins hold now, by key; the app's usual for every other.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Held(Vec<(String, i64)>);

impl Held {
    pub(crate) fn new(held: Vec<(String, i64)>) -> Held {
        Held(held)
    }

    /// What a plugin holds `key` at, if one does.
    pub(crate) fn get(&self, key: &str) -> Option<i64> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| *v)
    }

    /// `key`'s value: as held, or the app's usual.
    pub(crate) fn value(&self, key: &str) -> i64 {
        self.get(key).or_else(|| VALUES.iter().find(|v| v.key == key).map(|v| v.usual)).unwrap_or(0)
    }

    /// Whether switch `key` is on.
    pub(crate) fn on(&self, key: &str) -> bool {
        self.value(key) != 0
    }
}
