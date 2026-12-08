//! Interface Look: the interface's accent colour and the area round the canvas in colours of your
//! own, each under a switch on the plugin's card. It sets them through `ui.look`; turned off, the
//! app's own colours come back.

use tooncraft_plugin::serde_json::Value;
use tooncraft_plugin::{Plugin, Result, ui};

const ACCENT: u32 = 0xFF9F0A;
const SURROUND: u32 = 0x202428;

struct Look {
    accent_on: bool,
    accent: u32,
    surround_on: bool,
    surround: u32,
}

impl Default for Look {
    fn default() -> Look {
        Look { accent_on: true, accent: ACCENT, surround_on: false, surround: SURROUND }
    }
}

impl Look {
    fn apply(&self) {
        let _ = ui::look(self.accent_on.then_some(self.accent), self.surround_on.then_some(self.surround));
    }
}

impl Plugin for Look {
    fn start(&mut self) -> Result<()> {
        ui::settings(&[
            ui::Setting::switch("accent_on", "Accent Colour", true),
            ui::Setting::colour("accent", "Accent", ACCENT),
            ui::Setting::switch("surround_on", "Canvas Surround", false),
            ui::Setting::colour("surround", "Surround", SURROUND),
        ])?;
        // what was set before
        for (key, value) in ui::setting_values()? {
            self.set(&key, &value);
        }
        self.apply();
        Ok(())
    }

    fn setting(&mut self, key: &str, value: Value) {
        self.set(key, &value);
        self.apply();
    }
}

impl Look {
    fn set(&mut self, key: &str, value: &Value) {
        let colour = || value.as_u64().map(|c| c as u32 & 0xFF_FFFF);
        match key {
            "accent_on" => self.accent_on = value.as_bool().unwrap_or(self.accent_on),
            "surround_on" => self.surround_on = value.as_bool().unwrap_or(self.surround_on),
            "accent" => self.accent = colour().unwrap_or(self.accent),
            "surround" => self.surround = colour().unwrap_or(self.surround),
            _ => {}
        }
    }
}

tooncraft_plugin::export!(Look);
