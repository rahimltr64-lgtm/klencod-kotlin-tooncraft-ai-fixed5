//! Keyboard Shortcuts: keys the app's own shortcuts leave free, bound to commands by name.
//!
//! - Two sets of ready-made keys, each under a switch on its card: rows and layers (a new row or
//!   layer, its eye and its lock) and turning the view a quarter either way.
//! - Bind Keys (on its card) opens a panel: a command picked by its group and name, a key and its
//!   modifiers, Bind. What is bound there is kept, and bound again each start.

use tooncraft_plugin::serde_json::{Value, json};
use tooncraft_plugin::{Plugin, Result, commands, keys, storage, ui};

/// The ready-made keys, with Alt: (key, shift, command).
const ROW_KEYS: [(&str, bool, &str); 6] = [
    ("n", false, "row.add"),
    ("n", true, "layer.add"),
    ("e", false, "row.visibility"),
    ("e", true, "layer.visibility"),
    ("k", false, "row.lock"),
    ("k", true, "layer.lock"),
];
const TURN_KEYS: [(&str, &str); 2] = [("[", "turn-left"), ("]", "turn-right")];
/// The keys the panel offers.
const KEYS: [&str; 36] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w",
    "x", "y", "z", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9",
];
/// Where what is bound from the panel is kept.
const BOUND: &str = "bound";

#[derive(Default)]
struct Shortcuts {
    /// The panel's choices: a group, a command in it, a key and its modifiers.
    group: usize,
    command: usize,
    key: usize,
    ctrl: bool,
    shift: bool,
    alt: bool,
    /// What is bound from the panel: the keys and the command.
    bound: Vec<(keys::Keys, String)>,
    /// The commands to pick from, by group.
    groups: Vec<(String, Vec<(String, String)>)>,
}

fn with_alt(key: &str, shift: bool) -> keys::Keys {
    keys::Keys { key: key.to_owned(), ctrl: false, shift, alt: true }
}

fn shows(k: &keys::Keys) -> String {
    let mut out = String::new();
    for (on, word) in [(k.ctrl, "Ctrl+"), (k.alt, "Alt+"), (k.shift, "Shift+")] {
        if on {
            out.push_str(word);
        }
    }
    out.push_str(&k.key.to_uppercase());
    out
}

impl Shortcuts {
    fn set_rows(&mut self, on: bool) {
        for (key, shift, command) in ROW_KEYS {
            let keys = with_alt(key, shift);
            let _ = if on { keys::bind(&keys, command).map(|_| ()) } else { keys::unbind(&keys) };
        }
    }

    fn set_turns(&mut self, on: bool) {
        for (key, command) in TURN_KEYS {
            let keys = with_alt(key, false);
            let _ = if on { keys::bind(&keys, command).map(|_| ()) } else { keys::unbind(&keys) };
        }
    }

    fn keep(&self) {
        let list: Vec<Value> = self
            .bound
            .iter()
            .map(|(k, c)| json!({ "key": k.key, "ctrl": k.ctrl, "shift": k.shift, "alt": k.alt, "command": c }))
            .collect();
        let _ = storage::set(BOUND, Value::Array(list));
    }

    fn read_commands(&mut self) {
        let mut groups: Vec<(String, Vec<(String, String)>)> = Vec::new();
        for c in commands::list().unwrap_or_default() {
            // those taking arguments can't be run by a key alone
            if !c.args.is_empty() {
                continue;
            }
            match groups.iter_mut().find(|(g, _)| *g == c.group) {
                Some((_, list)) => list.push((c.name, c.label)),
                None => groups.push((c.group, vec![(c.name, c.label)])),
            }
        }
        self.groups = groups;
    }

    fn show(&self) {
        let group_names: Vec<&str> = self.groups.iter().map(|(g, _)| g.as_str()).collect();
        let in_group = self.groups.get(self.group).map(|(_, list)| list.as_slice()).unwrap_or_default();
        let command_names: Vec<&str> = in_group.iter().map(|(_, label)| label.as_str()).collect();
        let chosen = self.command.min(command_names.len().saturating_sub(1)) as u32;
        let mut panel = ui::Panel::new("bind", "Bind Keys")
            .choice("group", "Group", &group_names, self.group as u32)
            .choice("command", "Command", &command_names, chosen)
            .choice("key", "Key", &KEYS, self.key as u32)
            .switch("ctrl", "Ctrl", self.ctrl)
            .switch("shift", "Shift", self.shift)
            .switch("alt", "Alt", self.alt)
            .button("bind", "Bind");
        for (k, c) in &self.bound {
            panel = panel.text(&format!("{}: {c}", shows(k)));
        }
        if !self.bound.is_empty() {
            panel = panel.button("clear", "Clear Bound Keys");
        }
        let _ = panel.show();
    }

    fn bind_chosen(&mut self) {
        let Some((name, _)) = self.groups.get(self.group).and_then(|(_, list)| list.get(self.command)).cloned() else {
            return;
        };
        let Some(key) = KEYS.get(self.key) else { return };
        let keys = keys::Keys { key: (*key).to_owned(), ctrl: self.ctrl, shift: self.shift, alt: self.alt };
        match keys::bind(&keys, &name) {
            Ok(said) => {
                self.bound.retain(|(k, _)| *k != keys);
                self.bound.push((keys, name));
                self.keep();
                let _ = ui::notice(&format!("{said} is bound"));
            }
            Err(e) => {
                let _ = ui::notice(&e.message);
            }
        }
    }
}

impl Plugin for Shortcuts {
    fn start(&mut self) -> Result<()> {
        ui::settings(&[
            ui::Setting::switch("rows", "Row and Layer Keys", true),
            ui::Setting::switch("turns", "Turn Keys", true),
        ])?;
        commands::register("bind", "Bind Keys")?;
        commands::register("turn-left", "Turn the View Left")?;
        commands::register("turn-right", "Turn the View Right")?;
        ui::menu_item("bind", "Bind Keys", "bind", ui::Place::Card)?;
        let values = ui::setting_values()?;
        let on = |key: &str| values.get(key).and_then(Value::as_bool).unwrap_or(true);
        let (rows, turns) = (on("rows"), on("turns"));
        self.set_rows(rows);
        self.set_turns(turns);
        // what was bound before, bound again
        if let Some(Value::Array(list)) = storage::get(BOUND)? {
            for item in list {
                let flag = |name: &str| item.get(name).and_then(Value::as_bool).unwrap_or(false);
                let key = item.get("key").and_then(Value::as_str).unwrap_or_default().to_owned();
                let command = item.get("command").and_then(Value::as_str).unwrap_or_default().to_owned();
                let keys = keys::Keys { key, ctrl: flag("ctrl"), shift: flag("shift"), alt: flag("alt") };
                if keys::bind(&keys, &command).is_ok() {
                    self.bound.push((keys, command));
                }
            }
        }
        Ok(())
    }

    fn command(&mut self, name: &str, _args: Value) {
        match name {
            "bind" => {
                self.read_commands();
                self.show();
            }
            "turn-left" => {
                let _ = commands::run("view.turn", json!({ "degrees": -90 }));
            }
            "turn-right" => {
                let _ = commands::run("view.turn", json!({ "degrees": 90 }));
            }
            _ => {}
        }
    }

    fn setting(&mut self, key: &str, value: Value) {
        let on = value.as_bool().unwrap_or(false);
        match key {
            "rows" => self.set_rows(on),
            "turns" => self.set_turns(on),
            _ => {}
        }
    }

    fn panel(&mut self, _panel: &str, key: Option<&str>, value: f64) {
        let at = value.max(0.0) as usize;
        match key {
            Some("group") => {
                self.group = at;
                self.command = 0;
            }
            Some("command") => self.command = at,
            Some("key") => self.key = at,
            Some("ctrl") => self.ctrl = value >= 0.5,
            Some("shift") => self.shift = value >= 0.5,
            Some("alt") => self.alt = value >= 0.5,
            Some("bind") => self.bind_chosen(),
            Some("clear") => {
                for (keys, _) in std::mem::take(&mut self.bound) {
                    let _ = keys::unbind(&keys);
                }
                self.keep();
            }
            _ => return,
        }
        self.show();
    }
}

tooncraft_plugin::export!(Shortcuts);
