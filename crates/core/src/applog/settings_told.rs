//! The settings at the start, as the log tells them: each that differs from its default, by where
//! it is in the settings file and its value (never a name, a path or a file: those are left out),
//! so that a log says what someone changed before what went wrong.

use serde_json::Value;

use crate::settings::AppSettings;

/// The longest a value is told, characters, and the longest the whole line.
const VALUE_MOST: usize = 60;
const LINE_MOST: usize = 4000;

/// The settings `now` that differ from `defaults` (both as the settings file has them): `where:
/// value` each, in the order of their places.
pub(crate) fn differing(now: &Value, defaults: &Value) -> Vec<String> {
    let mut out = Vec::new();
    walk(now, Some(defaults), "", &mut out);
    out
}

fn walk(now: &Value, default: Option<&Value>, at: &str, out: &mut Vec<String>) {
    match (now, default) {
        (Value::Object(map), Some(Value::Object(d))) => {
            for (key, value) in map {
                let place = if at.is_empty() { key.clone() } else { format!("{at}.{key}") };
                walk(value, d.get(key), &place, out);
            }
        }
        (value, default) if default != Some(value) => {
            let key = at.rsplit('.').next().unwrap_or(at).to_ascii_lowercase();
            let private = ["name", "path", "folder", "file", "dir"].iter().any(|w| key.contains(w));
            let said = if private { "(left out)".to_owned() } else { value_words(value) };
            out.push(format!("{at}: {said}"));
        }
        _ => {}
    }
}

/// A value as the log tells it: short, a long list as its length.
fn value_words(v: &Value) -> String {
    let text = match v {
        Value::Array(items) if items.len() > 8 => format!("[{} items]", items.len()),
        Value::String(s) => format!("{:?}", s.chars().take(VALUE_MOST).collect::<String>()),
        v => v.to_string(),
    };
    if text.chars().count() > VALUE_MOST {
        format!("{}…", text.chars().take(VALUE_MOST).collect::<String>())
    } else {
        text
    }
}

/// The settings `kept` as the log tells them at the start (see the module's note).
pub(crate) fn settings_line(kept: &AppSettings) -> String {
    let differing = differing(&kept.to_json(), &AppSettings::default().to_json());
    if differing.is_empty() {
        return "every setting at its default".to_owned();
    }
    let mut line = format!("{} settings differ from their defaults: {}", differing.len(), differing.join(", "));
    if line.chars().count() > LINE_MOST {
        line = format!("{}…", line.chars().take(LINE_MOST).collect::<String>());
    }
    line
}

/// Tells the settings `kept` in the log (see the module's note).
pub(crate) fn tell(kept: &AppSettings) {
    log::info!(target: "settings", "{}", settings_line(kept));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Only what differs from its default is told, by where it is; a name or a path is left out;
    /// a long list is told by its length.
    #[test]
    fn the_settings_that_differ_from_their_defaults_are_told() {
        let defaults = json!({"v": 1, "fill": {"threshold": 90, "blur": 0}, "prefs": {"leftHanded": false}, "tab": 0});
        let now = json!({
            "v": 1,
            "fill": {"threshold": 120, "blur": 0},
            "prefs": {"leftHanded": true, "exportName": "Sam's film"},
            "tab": 0,
            "keys": (0..20).collect::<Vec<i32>>(),
        });
        assert_eq!(
            differing(&now, &defaults),
            ["fill.threshold: 120", "keys: [20 items]", "prefs.exportName: (left out)", "prefs.leftHanded: true",]
        );
        assert_eq!(settings_line(&AppSettings::default()), "every setting at its default");
    }

    /// The app's own settings, changed: told by where they are in the file.
    #[test]
    fn the_app_s_settings_changed_are_told() {
        let mut kept = AppSettings::default();
        kept.fill.threshold = 120;
        kept.liquify.size = 77.0;
        let line = settings_line(&kept);
        assert!(line.starts_with("2 settings differ from their defaults: "), "{line}");
        assert!(line.contains("fill.threshold: 120") && line.contains("liquify.size: 77"), "{line}");
    }
}
