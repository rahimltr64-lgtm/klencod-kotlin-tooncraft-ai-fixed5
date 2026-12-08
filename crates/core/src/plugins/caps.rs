//! What the plugin host reaches the app through: the shared host's traits
//! (`craft_plugin_host::app`), which the app implements ([`super::artwork`] is ToonCraft's side), so
//! the host's own parts (the list, the runtime, the API's methods that touch no project, panels,
//! files, timers, requests) hold nothing of the project's. Each capability is its own trait, handed
//! to every plugin's host as an [`AppSide`]. Two are ToonCraft's own until the shared host has keys
//! and filters ([`AppKeys`], [`FilterTargets`]).

use std::sync::Arc;

pub(crate) use craft_plugin_host::app::{
    Answer, ApiError, AppCommands, AppValue, Area, ArtworkAccess, PluginRef, Step, ValueKind,
};
use serde_json::Value;

use crate::keys::KeyCombo;

/// The app's own keys, as plugins' key bindings ask of them (`keys.bind`).
pub(crate) trait AppKeys: Send + Sync {
    /// What the app's own key `keys` runs, in words; none if the app leaves it free for plugins.
    fn key_used(&self, keys: &KeyCombo) -> Option<String>;
}

/// What a plugin's filter applies to.
pub(crate) trait FilterTargets: Send + Sync {
    /// The layers a filter applies to: the selected one, or every one of the frame.
    fn filter_layers(&self, whole_frame: bool) -> Vec<u64>;
}

/// The app's capabilities a plugin's host is handed.
#[derive(Clone)]
pub(crate) struct AppSide {
    pub(crate) artwork: Arc<dyn ArtworkAccess>,
    pub(crate) commands: Arc<dyn AppCommands>,
    /// The values of its own features plugins may hold.
    pub(crate) values: &'static [AppValue],
    pub(crate) keys: Arc<dyn AppKeys>,
    pub(crate) filters: Arc<dyn FilterTargets>,
}

impl std::fmt::Debug for AppSide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppSide").finish_non_exhaustive()
    }
}

impl AppSide {
    /// Method `method` answered by the capability that has it; none if no capability has it.
    pub(crate) fn call(&self, by: PluginRef<'_>, step: &mut Step, method: &str, args: &Value) -> Option<Answer> {
        if self.artwork.methods().contains(&method) {
            return Some(self.artwork.call(by, step, method, args));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, Weak};

    use serde_json::json;

    use craft_plugin_host::app::CommandInfo;

    use super::super::api;
    use super::super::host::{HostShared, HostState};
    use super::*;

    /// An app of nothing but a counter: what the host reaches, it reaches through these traits.
    #[derive(Default)]
    struct Counter {
        count: Mutex<u64>,
        steps: Mutex<u64>,
    }

    impl ArtworkAccess for Counter {
        fn methods(&self) -> &'static [&'static str] {
            &["count.add"]
        }

        fn call(&self, _: PluginRef<'_>, step: &mut Step, _: &str, _: &Value) -> Answer {
            step.begun = true;
            let mut count = self.count.lock().unwrap();
            *count += 1;
            Ok(json!({ "count": *count }))
        }

        fn read_pixels(&self, _: u64, _: Area) -> Option<Vec<u8>> {
            None
        }

        fn can_write(&self, _: u64) -> bool {
            false
        }

        fn write_pixels(&self, _: PluginRef<'_>, _: &mut Step, _: u64, _: Area, _: &[u8]) -> bool {
            false
        }

        fn read_mask(&self, _: Area) -> Option<Vec<u8>> {
            None
        }

        fn write_mask(&self, _: PluginRef<'_>, _: &mut Step, _: Area, _: &[u8]) -> bool {
            false
        }

        fn context(&self) -> Value {
            Value::Null
        }

        fn notice(&self, _: &str) {}

        fn end_step(&self, _: PluginRef<'_>, step: &mut Step) {
            if std::mem::take(&mut step.begun) {
                *self.steps.lock().unwrap() += 1;
            }
        }
    }

    impl AppCommands for Counter {
        fn list(&self) -> Vec<CommandInfo> {
            Vec::new()
        }

        fn run(&self, _: Option<(PluginRef<'_>, &mut Step)>, name: &str, _: &Value) -> Answer {
            Err(ApiError::not_found(format!("no command `{name}`")))
        }
    }

    impl AppKeys for Counter {
        fn key_used(&self, _: &KeyCombo) -> Option<String> {
            None
        }
    }

    impl FilterTargets for Counter {
        fn filter_layers(&self, _: bool) -> Vec<u64> {
            Vec::new()
        }
    }

    #[test]
    fn the_host_reaches_the_project_and_the_commands_only_through_the_apps_side() {
        let app = Arc::new(Counter::default());
        const MOST: AppValue =
            AppValue { key: "count.most", kind: ValueKind::Whole(1, 8), usual: 4, words: "The most." };
        let side = AppSide {
            artwork: app.clone(),
            commands: app.clone(),
            values: &[MOST],
            keys: app.clone(),
            filters: app.clone(),
        };
        let shared = HostShared::new("jane.count".into(), "Count".into(), "1.0.0".into(), None, Weak::new(), side);
        let mut state = HostState::bare(shared);
        assert_eq!(api::call(&mut state, "count.add", Value::Null).unwrap()["count"], 1);
        assert_eq!(api::call(&mut state, "count.add", Value::Null).unwrap()["count"], 2);
        // a message's changes, one step
        state.end_step();
        state.end_step();
        assert_eq!(*app.steps.lock().unwrap(), 1);
        // the project's methods are the app side's: ToonCraft's aren't here; the host's own still are
        assert_eq!(api::call(&mut state, "rows.list", Value::Null).unwrap_err().code, "unknown_method");
        assert_eq!(api::call(&mut state, "app.info", Value::Null).unwrap()["app"], "tooncraft");
        assert!(api::call(&mut state, "storage.keys", Value::Null).is_ok());
        let ran = api::call(&mut state, "commands.run", json!({ "name": "edit.undo" }));
        assert_eq!(ran.unwrap_err().code, "not_found");
        let bound = api::call(&mut state, "keys.bind", json!({ "key": "z", "ctrl": true, "command": "hello" }));
        assert!(bound.is_ok(), "{bound:?}");
        // the app's own values: its table, held in their range and kind
        let values = api::call(&mut state, "app.values", Value::Null).unwrap();
        assert_eq!(
            values,
            json!([{ "key": "count.most", "words": "The most.", "kind": "whole", "least": 1, "most": 8, "usual": 4, "held": false }])
        );
        let hold = |state: &mut HostState, value: Value| {
            api::call(state, "app.hold", json!({ "key": "count.most", "value": value }))
        };
        assert_eq!(hold(&mut state, json!(9)).unwrap_err().code, "bad_arguments");
        assert_eq!(hold(&mut state, json!(true)).unwrap_err().code, "bad_arguments");
        assert_eq!(
            api::call(&mut state, "app.hold", json!({ "key": "count.least", "value": 1 })).unwrap_err().code,
            "not_found"
        );
        assert!(hold(&mut state, json!(6)).is_ok());
        assert_eq!(state.shared.registry().holds, [("count.most".to_owned(), 6)]);
        assert_eq!(api::call(&mut state, "app.values", Value::Null).unwrap()[0]["held"], true);
        assert_eq!(api::call(&mut state, "app.release", json!({ "key": "count.most" })).unwrap()["released"], true);
        assert!(state.shared.registry().holds.is_empty());
    }
}
