//! What a manifest may carry for the plugin's card beyond what the plugin host reads (the same
//! fields in every app; `docs/plugins.md`): its `actions` (rows on its card, each sending it a
//! command), its `brush_engines` (behind the `brush_engine` door) and its folder `controls` (a
//! folder someone picks for it outside the app, granted to it under the control's key). Controls of
//! other kinds are another app's to show and are passed over, as fields a later app adds are. Its
//! words are this app's own where it gives them (`labels` over `label`, by app id).

use craft_plugin_host::brushes::Engine;
use serde_json::Value;

/// A row on a plugin's card: tapping it sends the plugin the command `key`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CardAction {
    pub key: String,
    pub label: String,
}

/// A folder control on a plugin's card: the folder picked is granted to it as `key`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CardFolder {
    pub key: String,
    pub label: String,
}

/// A switch on a plugin's card (its manifest's `feature` or `switch` control): on or off, kept
/// for it, told to it as its settings are (`settings.get`, `setting` messages).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CardSwitch {
    pub key: String,
    pub label: String,
    /// As it starts.
    pub on: bool,
}

/// What a manifest carries for its card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Card {
    pub actions: Vec<CardAction>,
    /// Its engines as it lists them, keys its own (checked against its actions as its door opens).
    pub engines: Vec<Engine>,
    pub folders: Vec<CardFolder>,
    pub switches: Vec<CardSwitch>,
}

/// The most actions and controls a card has.
const MOST_ACTIONS: usize = 32;
const MOST_CONTROLS: usize = 64;

fn words(v: &Value, key: &str, most: usize) -> Option<String> {
    let text = craft_plugin_host::manifest::words_for(v, key, super::package::APP_ID)?;
    super::api::plain(text, most).then(|| text.to_owned())
}

fn key_of(v: &Value) -> Option<String> {
    let key = v.get("key")?.as_str()?;
    super::package::valid_key(key).then(|| key.to_owned())
}

/// The card manifest `text` carries (none of it: an empty card); none if what it carries doesn't
/// hold up.
pub(crate) fn read(text: &[u8]) -> Option<Card> {
    let value: Value = serde_json::from_slice(text).ok()?;
    let mut card = Card::default();
    if let Some(actions) = value.get("actions") {
        let actions = actions.as_array()?;
        if actions.len() > MOST_ACTIONS {
            return None;
        }
        for a in actions {
            let action = CardAction { key: key_of(a)?, label: words(a, "label", 40)? };
            if card.actions.iter().any(|b| b.key == action.key) {
                return None;
            }
            card.actions.push(action);
        }
    }
    if let Some(engines) = value.get("brush_engines") {
        for e in engines.as_array()? {
            let accepts = e
                .get("accepts")?
                .as_array()?
                .iter()
                .map(|a| a.as_str().map(|a| a.trim_start_matches('.').to_ascii_lowercase()))
                .collect::<Option<Vec<String>>>()?;
            let studio = match e.get("studio") {
                None | Some(Value::Null) => None,
                Some(s) => Some(s.as_str()?.to_owned()),
            };
            card.engines.push(Engine { key: key_of(e)?, label: words(e, "label", 40)?, accepts, studio });
        }
        let keys: Vec<&str> = card.actions.iter().map(|a| a.key.as_str()).collect();
        let fits = craft_plugin_host::brushes::engines_fit(
            &card.engines,
            super::package::valid_key,
            |l| super::api::plain(l, 40),
            &keys,
        );
        if !fits {
            return None;
        }
    }
    if let Some(controls) = value.get("controls") {
        let controls = controls.as_array()?;
        if controls.len() > MOST_CONTROLS {
            return None;
        }
        for c in controls {
            let kind = c.get("type").or_else(|| c.get("kind")).and_then(Value::as_str);
            let taken = |card: &Card, key: &str| {
                card.folders.iter().any(|f| f.key == key) || card.switches.iter().any(|f| f.key == key)
            };
            match kind {
                Some("folder") => {
                    let folder = CardFolder { key: key_of(c)?, label: words(c, "label", 40)? };
                    if taken(&card, &folder.key) {
                        return None;
                    }
                    card.folders.push(folder);
                }
                Some("feature" | "switch") => {
                    let on = c.get("on").or_else(|| c.get("value")).and_then(Value::as_bool).unwrap_or(false);
                    let switch = CardSwitch { key: key_of(c)?, label: words(c, "label", 40)?, on };
                    if taken(&card, &switch.key) {
                        return None;
                    }
                    card.switches.push(switch);
                }
                _ => {}
            }
        }
    }
    Some(card)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_card_reads_its_actions_engines_and_folders_and_refuses_what_doesnt_hold_up() {
        let text = json!({
            "id": "jane.pens", "actions": [{ "key": "studio", "label": "Pen studio" }],
            "brush_engines": [{ "key": "pens", "label": "Pens", "accepts": ["pens", ".PEN"], "studio": "studio" }],
            "controls": [
                { "key": "folder", "type": "folder", "label": "Folder" },
                { "key": "keep", "type": "feature", "label": "Keep things" }
            ]
        })
        .to_string();
        let card = read(text.as_bytes()).unwrap();
        assert_eq!(card.actions, [CardAction { key: "studio".into(), label: "Pen studio".into() }]);
        assert_eq!(card.engines.len(), 1);
        assert_eq!(card.engines[0].accepts, ["pens", "pen"]);
        assert_eq!(card.engines[0].studio.as_deref(), Some("studio"));
        assert_eq!(card.folders, [CardFolder { key: "folder".into(), label: "Folder".into() }]);
        assert_eq!(card.switches, [CardSwitch { key: "keep".into(), label: "Keep things".into(), on: false }]);
        // nothing of it: an empty card
        assert_eq!(read(br#"{"id": "jane.x"}"#), Some(Card::default()));
        // a label in this app's own words where it gives them, another app's passed over
        let own = json!({ "controls": [
            { "key": "keep", "type": "feature", "label": "Keep artworks", "labels": { "tooncraft": "Keep projects" } },
            { "key": "send", "type": "feature", "label": "Send them", "labels": { "procraft": "Send artworks" } }
        ] });
        let labels: Vec<String> =
            read(own.to_string().as_bytes()).unwrap().switches.into_iter().map(|s| s.label).collect();
        assert_eq!(labels, ["Keep projects", "Send them"]);
        // a studio that isn't one of its actions, an ending that isn't plain, two of one key
        for bad in [
            json!({ "brush_engines": [{ "key": "pens", "label": "Pens", "accepts": ["pens"], "studio": "nope" }] }),
            json!({ "brush_engines": [{ "key": "pens", "label": "Pens", "accepts": ["pe ns"] }] }),
            json!({ "brush_engines": [{ "key": "pens", "label": "Pens", "accepts": [] }] }),
            json!({ "actions": [{ "key": "a", "label": "A" }, { "key": "a", "label": "B" }] }),
            json!({ "actions": [{ "key": "Bad", "label": "A" }] }),
            json!({ "controls": [{ "key": "f", "type": "folder", "label": "" }] }),
            json!({ "actions": "studio" }),
        ] {
            assert_eq!(read(bad.to_string().as_bytes()), None, "{bad}");
        }
    }
}
