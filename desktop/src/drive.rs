//! Scripted input for test runs (the `drive` feature): lines appended to the file named by
//! `TOONCRAFT_DRIVE` become pointer, key and text events fed to the interface frame by frame, so
//! a test can work the real window without the system's cursor or keyboard. Coordinates are in
//! interface points. Each command is logged as it starts ("drive: ...").
//!
//! `move x y`, `click x y`, `rclick x y`, `dclick x y`, `down x y`, `up x y`,
//! `drag x0 y0 x1 y1 [steps]`, `pen x0 y0 x1 y1 [steps]` (a pen with pressure),
//! `hold x y frames`, `key name [ctrl] [shift] [alt]`, `text abc`, `wheel x y dy`, `wait n`,
//! `gone`, `mark name`.

use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Mutex;

use egui::{Event, Modifiers, PointerButton, Pos2, pos2};

struct Driver {
    path: std::path::PathBuf,
    read: u64,
    partial: String,
    /// Each frame's events, still to feed.
    frames: VecDeque<Vec<Event>>,
    /// Commands not yet turned into frames.
    commands: VecDeque<String>,
    last: Pos2,
}

static DRIVER: Mutex<Option<Driver>> = Mutex::new(None);

/// Starts the driver when `TOONCRAFT_DRIVE` names a file.
pub fn start() {
    let Some(path) = std::env::var_os("TOONCRAFT_DRIVE") else { return };
    log::info!("drive: reading {}", path.to_string_lossy());
    if let Ok(mut d) = DRIVER.lock() {
        *d = Some(Driver {
            path: path.into(),
            read: 0,
            partial: String::new(),
            frames: VecDeque::new(),
            commands: VecDeque::new(),
            last: Pos2::ZERO,
        });
    }
}

/// True while a driver runs (the window keeps drawing to read it).
pub fn active() -> bool {
    DRIVER.lock().is_ok_and(|d| d.is_some())
}

/// Adds this frame's scripted events to `raw`.
pub fn feed(raw: &mut egui::RawInput) {
    let Ok(mut guard) = DRIVER.lock() else { return };
    let Some(d) = guard.as_mut() else { return };
    d.poll();
    if d.frames.is_empty()
        && let Some(line) = d.commands.pop_front()
    {
        log::info!("drive: {line}");
        d.plan(&line);
    }
    if let Some(events) = d.frames.pop_front() {
        raw.focused = true;
        raw.events.extend(events);
    }
}

fn press(at: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos: at, button, pressed, modifiers }
}

fn touch(id: u64, phase: egui::TouchPhase, pos: Pos2, force: f32) -> Event {
    Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(id), phase, pos, force: Some(force) }
}

impl Driver {
    fn poll(&mut self) {
        let Ok(mut f) = std::fs::File::open(&self.path) else { return };
        if f.seek(SeekFrom::Start(self.read)).is_err() {
            return;
        }
        let mut more = String::new();
        let Ok(n) = f.read_to_string(&mut more) else { return };
        self.read += n as u64;
        self.partial.push_str(&more);
        while let Some(i) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=i).collect();
            let line = line.trim().to_owned();
            if !line.is_empty() && !line.starts_with('#') {
                self.commands.push_back(line);
            }
        }
    }

    fn plan(&mut self, line: &str) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| words.get(i).and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
        let at = |i: usize| pos2(num(i), num(i + 1));
        let none = Modifiers::NONE;
        let prim = PointerButton::Primary;
        match words.first().copied().unwrap_or("") {
            "move" => {
                self.last = at(1);
                self.frames.push_back(vec![Event::PointerMoved(self.last)]);
            }
            "click" | "rclick" => {
                let p = at(1);
                let b = if words.first() == Some(&"rclick") { PointerButton::Secondary } else { prim };
                self.frames.push_back(vec![Event::PointerMoved(p)]);
                self.frames.push_back(vec![press(p, b, true, none)]);
                self.frames.push_back(vec![press(p, b, false, none)]);
                self.last = p;
            }
            "dclick" => {
                let p = at(1);
                self.frames.push_back(vec![Event::PointerMoved(p)]);
                for _ in 0..2 {
                    self.frames.push_back(vec![press(p, prim, true, none)]);
                    self.frames.push_back(vec![press(p, prim, false, none)]);
                }
            }
            "down" => {
                let p = at(1);
                self.frames.push_back(vec![Event::PointerMoved(p), press(p, prim, true, none)]);
            }
            "up" => {
                let p = at(1);
                self.frames.push_back(vec![Event::PointerMoved(p), press(p, prim, false, none)]);
            }
            "hold" => {
                let p = at(1);
                self.frames.push_back(vec![Event::PointerMoved(p), press(p, prim, true, none)]);
                for _ in 0..(num(3) as usize).max(1) {
                    self.frames.push_back(vec![Event::PointerMoved(p)]);
                }
                self.frames.push_back(vec![press(p, prim, false, none)]);
            }
            "drag" => {
                let (a, b) = (at(1), at(3));
                let steps = (num(5) as usize).max(2);
                self.frames.push_back(vec![Event::PointerMoved(a)]);
                self.frames.push_back(vec![press(a, prim, true, none)]);
                for k in 1..=steps {
                    self.frames.push_back(vec![Event::PointerMoved(a + (b - a) * (k as f32 / steps as f32))]);
                }
                self.frames.push_back(vec![press(b, prim, false, none)]);
            }
            "pen" => {
                use egui::TouchPhase as T;
                let (a, b) = (at(1), at(3));
                let steps = (num(5) as usize).max(2);
                self.frames.push_back(vec![touch(7, T::Start, a, 0.2)]);
                for k in 1..=steps {
                    let t = k as f32 / steps as f32;
                    let force = 0.2 + 0.8 * (t * std::f32::consts::PI).sin();
                    self.frames.push_back(vec![touch(7, T::Move, a + (b - a) * t, force)]);
                }
                self.frames.push_back(vec![touch(7, T::End, b, 0.2)]);
            }
            "key" => {
                let Some(key) = words.get(1).and_then(|n| egui::Key::from_name(n)) else {
                    log::warn!("drive: no key {line}");
                    return;
                };
                let has = |m: &str| words.contains(&m);
                let modifiers = Modifiers {
                    alt: has("alt"),
                    ctrl: has("ctrl"),
                    shift: has("shift"),
                    mac_cmd: false,
                    command: has("ctrl"),
                };
                let ev = |pressed| Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers };
                self.frames.push_back(vec![ev(true)]);
                self.frames.push_back(vec![ev(false)]);
            }
            "text" => {
                let text = line.split_once(' ').map_or("", |x| x.1).to_owned();
                self.frames.push_back(vec![Event::Text(text)]);
            }
            "wheel" => {
                let p = at(1);
                self.frames.push_back(vec![
                    Event::PointerMoved(p),
                    Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, num(3)),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: none,
                    },
                ]);
            }
            "wait" => {
                for _ in 0..(num(1) as usize).max(1) {
                    self.frames.push_back(Vec::new());
                }
            }
            "gone" => self.frames.push_back(vec![Event::PointerGone]),
            _ => {}
        }
    }
}
