//! Colour Tools.
//!
//! - **Colour Harmonies** (the editor's menu): a panel of colours that go with the one you paint
//!   with (its complement, its neighbours, a triad, a split complement, its shades) and the colours
//!   you used last; a tap paints with one. It follows the colour as it changes.
//! - **Filters** on the selected layer or the whole frame: Invert Colours, Desaturate (by an
//!   amount) and Posterize (to so many levels a channel). Each applies as one undo step.

use tooncraft_plugin::serde_json::Value;
use tooncraft_plugin::{Plugin, Result, brush, commands, document, events, filters, pixels, storage, ui};

/// How many colours used last are kept.
const RECENT: usize = 8;
/// Rows a filter reads and writes at a time (a 4096-wide layer: 4 MB a band).
const BAND: u32 = 256;

#[derive(Default)]
struct Colours {
    /// The panel shows.
    open: bool,
    /// The colours used last, newest first.
    recent: Vec<u32>,
    /// What each row of the panel shows, by its key.
    rows: Vec<(String, Vec<u32>)>,
}

/// `rgb` as hue (degrees), saturation and lightness (0..1).
fn hsl(rgb: u32) -> (f32, f32, f32) {
    let c = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
    let (r, g, b) = (c(16), c(8), c(0));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s, l)
}

/// Hue (degrees), saturation and lightness as `0xRRGGBB`.
fn rgb_of(h: f32, s: f32, l: f32) -> u32 {
    let h = h.rem_euclid(360.0) / 360.0;
    let (s, l) = (s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
    let channel = |t: f32| {
        if s == 0.0 {
            return l;
        }
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u32;
    (byte(channel(h + 1.0 / 3.0)) << 16) | (byte(channel(h)) << 8) | byte(channel(h - 1.0 / 3.0))
}

/// The harmonies of `rgb`: each row's key, label and colours.
fn harmonies(rgb: u32) -> Vec<(&'static str, &'static str, Vec<u32>)> {
    let (h, s, l) = hsl(rgb);
    let turn = |by: f32| rgb_of(h + by, s, l);
    vec![
        ("complement", "Complementary", vec![rgb, turn(180.0)]),
        ("analogous", "Analogous", vec![turn(-30.0), rgb, turn(30.0)]),
        ("triad", "Triadic", vec![rgb, turn(120.0), turn(240.0)]),
        ("split", "Split Complementary", vec![rgb, turn(150.0), turn(210.0)]),
        ("shades", "Shades", [0.15, 0.3, 0.45, 0.6, 0.75, 0.9].iter().map(|v| rgb_of(h, s, *v)).collect()),
    ]
}

impl Colours {
    fn show(&mut self) {
        let rgb = brush::colour().unwrap_or(0);
        let mut panel = ui::Panel::new("harmonies", "Colour Harmonies");
        self.rows.clear();
        for (key, label, colours) in harmonies(rgb) {
            panel = panel.colours(key, label, &colours, None);
            self.rows.push((key.to_owned(), colours));
        }
        if !self.recent.is_empty() {
            panel = panel.colours("recent", "Used Last", &self.recent, None);
            self.rows.push(("recent".to_owned(), self.recent.clone()));
        }
        if panel.show().is_ok() {
            self.open = true;
        }
    }

    fn remember(&mut self, rgb: u32) {
        self.recent.retain(|c| *c != rgb);
        self.recent.insert(0, rgb);
        self.recent.truncate(RECENT);
        let _ = storage::set("recent", self.recent.iter().map(|c| Value::from(*c)).collect());
    }
}

/// Each pixel of `layers` (premultiplied RGBA8) through `change` (straight RGB in, out), a band
/// of rows at a time; alpha kept.
fn filter_layers(layers: &[u64], change: impl Fn([f32; 3]) -> [f32; 3]) {
    let Ok(info) = document::info() else { return };
    let (w, h) = (info.width, info.height);
    for &layer in layers {
        let mut y = 0;
        while y < h {
            let rows = BAND.min(h - y);
            let Ok(mut px) = pixels::read(layer, 0, y as i32, w, rows) else { break };
            let mut any = false;
            for p in px.chunks_exact_mut(4) {
                let a = p[3];
                if a == 0 {
                    continue;
                }
                any = true;
                let alpha = a as f32 / 255.0;
                let straight = [p[0] as f32 / 255.0 / alpha, p[1] as f32 / 255.0 / alpha, p[2] as f32 / 255.0 / alpha];
                let out = change(straight);
                for (slot, v) in p.iter_mut().zip(out) {
                    *slot = (v.clamp(0.0, 1.0) * alpha * 255.0).round() as u8;
                }
            }
            if any {
                let _ = pixels::write(layer, 0, y as i32, w, rows, &px);
            }
            y += rows;
        }
    }
}

impl Plugin for Colours {
    fn start(&mut self) -> Result<()> {
        commands::register("harmonies", "Colour Harmonies")?;
        ui::menu_item("harmonies", "Colour Harmonies", "harmonies", ui::Place::Menu)?;
        filters::register("invert", "Invert Colours", &[])?;
        filters::register(
            "desaturate",
            "Desaturate",
            &[ui::Setting::slider("amount", "Amount", 0.0, 100.0, 1.0, 100.0, "%")],
        )?;
        filters::register(
            "posterize",
            "Posterize",
            &[ui::Setting::slider("levels", "Levels", 2.0, 16.0, 1.0, 4.0, "")],
        )?;
        events::subscribe(&[events::COLOUR_CHANGE])?;
        if let Some(Value::Array(list)) = storage::get("recent")? {
            self.recent = list.iter().filter_map(Value::as_u64).map(|c| c as u32 & 0xFF_FFFF).take(RECENT).collect();
        }
        Ok(())
    }

    fn command(&mut self, name: &str, _args: Value) {
        if name == "harmonies" {
            self.show();
        }
    }

    fn event(&mut self, event: &str, fields: Value) {
        if event == events::COLOUR_CHANGE {
            if let Some(rgb) = fields.get("rgb").and_then(Value::as_u64) {
                self.remember(rgb as u32 & 0xFF_FFFF);
            }
            if self.open {
                self.show();
            }
        }
    }

    fn panel(&mut self, _panel: &str, key: Option<&str>, value: f64) {
        let Some(key) = key else { return };
        let picked = self.rows.iter().find(|(k, _)| k == key).and_then(|(_, colours)| colours.get(value as usize));
        if let Some(&rgb) = picked {
            // the colour set tells this plugin nothing (its own change): kept and shown here
            let _ = brush::set_colour(rgb);
            self.remember(rgb);
            self.show();
        }
    }

    fn panel_closed(&mut self, _panel: &str) {
        self.open = false;
    }

    fn filter(&mut self, filter: &str, layers: &[u64], values: Value) {
        let number = |key: &str, or: f64| values.get(key).and_then(Value::as_f64).unwrap_or(or) as f32;
        match filter {
            "invert" => filter_layers(layers, |[r, g, b]| [1.0 - r, 1.0 - g, 1.0 - b]),
            "desaturate" => {
                let amount = number("amount", 100.0) / 100.0;
                filter_layers(layers, |[r, g, b]| {
                    let grey = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    [r + (grey - r) * amount, g + (grey - g) * amount, b + (grey - b) * amount]
                });
            }
            "posterize" => {
                let steps = (number("levels", 4.0).round().max(2.0)) - 1.0;
                filter_layers(layers, |c| c.map(|v| (v * steps).round() / steps));
            }
            _ => {}
        }
    }
}

tooncraft_plugin::export!(Colours);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_go_round_hue_saturation_and_lightness_and_back() {
        for rgb in [0xFF0000, 0x00FF00, 0x0000FF, 0x7EC1D2, 0x808080, 0x000000, 0xFFFFFF, 0x123456] {
            let (h, s, l) = hsl(rgb);
            let back = rgb_of(h, s, l);
            for shift in [16, 8, 0] {
                let (a, b) = (((rgb >> shift) & 0xFF) as i32, ((back >> shift) & 0xFF) as i32);
                assert!((a - b).abs() <= 1, "{rgb:06x} {back:06x}");
            }
        }
        assert_eq!(harmonies(0xFF0000)[0].2, vec![0xFF0000, 0x00FFFF]);
    }
}
