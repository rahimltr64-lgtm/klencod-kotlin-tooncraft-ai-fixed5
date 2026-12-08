//! What the log says of the device as it changes, as each interface's system tells it: how hot it
//! runs and the battery saver (Android), the display (its size, density, rotation, refresh rate,
//! split screen or full screen), the input devices (each one's name, its maker's and product's
//! numbers, what it is, its pressure and tilt ranges), and the free space where the app keeps its
//! files. Each is told at the start and when it changes, bounded, never per frame.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use super::notes::{Limit, note_with};

/// The device's changes: the first forty of a kind, then one a minute (five saved up).
const DEVICE: Limit = Limit { first: 40, every: Duration::from_secs(60), saved: 5 };

/// How hot the device runs, as Android's thermal status says it (0 to 6), in the log's words.
pub fn thermal_words(status: i32) -> &'static str {
    match status {
        0 => "none (cool)",
        1 => "light: the system may slow the app a little",
        2 => "moderate: the system slows the app",
        3 => "severe: the system slows the app a lot",
        4 => "critical: the system is about to shut things down",
        5 => "emergency: the system shuts things down",
        6 => "shutdown: the device shuts down now",
        _ => "not known",
    }
}

/// The thermal status in one word: `none`, `light`, `moderate`, `severe`, `critical`,
/// `emergency`, `shutdown` (`not known` past them).
pub fn thermal_word(status: i32) -> &'static str {
    match status {
        0 => "none",
        1 => "light",
        2 => "moderate",
        3 => "severe",
        4 => "critical",
        5 => "emergency",
        6 => "shutdown",
        _ => "not known",
    }
}

/// How hot the device runs and the battery saver, as last told.
struct Heat {
    /// The thermal status and since when (none told yet, as on a computer).
    thermal: Mutex<Option<(i32, Instant)>>,
    /// The battery saver is on.
    saver: AtomicBool,
}

impl Heat {
    const fn new() -> Heat {
        Heat { thermal: Mutex::new(None), saver: AtomicBool::new(false) }
    }
}

#[cfg(not(test))]
static HEAT: Heat = Heat::new();

#[cfg(test)]
thread_local! {
    // (each test thread its own: a test telling them reaches no other test's slow lines)
    static HEAT: Heat = const { Heat::new() };
}

/// `f` on how hot the device runs and the battery saver, as last told.
#[cfg(not(test))]
fn with_heat<R>(f: impl FnOnce(&Heat) -> R) -> R {
    f(&HEAT)
}

/// `f` on how hot the device runs and the battery saver, as this test thread last told them.
#[cfg(test)]
fn with_heat<R>(f: impl FnOnce(&Heat) -> R) -> R {
    HEAT.with(f)
}

/// The line telling the thermal status is `status`: with the one before and how long it lasted
/// (`before`), when it was another.
pub(crate) fn thermal_line(status: i32, before: Option<(i32, Duration)>) -> String {
    let mut line = format!("thermal status {status}, {}", thermal_words(status));
    if let Some((was, lasted)) = before.filter(|(was, _)| *was != status) {
        let secs = lasted.as_secs();
        let lasted = if secs < 120 { format!("{secs} s") } else { format!("{} min", secs / 60) };
        line.push_str(&format!(" (was {was}, {}, for {lasted})", thermal_word(was)));
    }
    line
}

/// How hot the device runs changed to `status` (Android's thermal status, 0 to 6; told at the start
/// as well): a line saying it, and the one before; slow frames' lines say it from now on.
#[uniffi::export]
pub fn log_thermal(status: i32) {
    let now = Instant::now();
    let before = with_heat(|h| {
        let mut kept = h.thermal.lock();
        let before = *kept;
        // (the same again keeps when it began)
        if before.is_none_or(|(was, _)| was != status) {
            *kept = Some((status, now));
        }
        before.map(|(was, since)| (was, now.saturating_duration_since(since)))
    });
    let level = if status >= 2 { log::Level::Warn } else { log::Level::Info };
    note_with(level, "thermal", DEVICE, &thermal_line(status, before));
}

/// The battery saver is on or off (told at the start as well).
#[uniffi::export]
pub fn log_power_save(on: bool) {
    with_heat(|h| h.saver.store(on, Ordering::Relaxed));
    let text = if on { "the battery saver is on: the system may slow the app" } else { "the battery saver is off" };
    note_with(log::Level::Info, "power", DEVICE, text);
}

/// How hot the device runs and the battery saver in words, for a slow frame's line: `device:
/// thermal status 2 (moderate), the battery saver on`; none when neither is told (a computer).
pub(crate) fn heat_words(thermal: Option<i32>, saver: bool) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(status) = thermal {
        parts.push(format!("thermal status {status} ({})", thermal_word(status)));
    }
    if saver {
        parts.push("the battery saver on".to_owned());
    }
    (!parts.is_empty()).then(|| format!("device: {}", parts.join(", ")))
}

/// How hot the device runs and the battery saver now, as last told (see [`heat_words`]); never
/// waits.
pub(crate) fn heat_said() -> Option<String> {
    with_heat(|h| {
        let thermal = h.thermal.try_lock().and_then(|t| t.map(|(status, _)| status));
        heat_words(thermal, h.saver.load(Ordering::Relaxed))
    })
}

/// The display the app's window is on, and the window, as the interface's system tells it.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DisplayFacts {
    /// The window, pixels.
    pub width: u32,
    pub height: u32,
    /// Pixels to an interface unit.
    pub density: f32,
    /// How far the display is turned from its natural way, degrees (0, 90, 180, 270).
    pub rotation: u32,
    /// Frames a second, where told.
    pub refresh_hz: Option<f32>,
    /// The window shares the screen (split screen, a free window).
    pub multi_window: bool,
    /// The window takes the whole screen.
    pub full_screen: bool,
}

/// The display's line in the log: `display: 2560×1600 px at 2.00 px a unit, turned 90°, 120 Hz, in
/// split screen`.
pub fn display_line(f: &DisplayFacts) -> String {
    let mut line = format!("{}\u{d7}{} px at {:.2} px a unit", f.width, f.height, f.density);
    if f.rotation != 0 {
        line.push_str(&format!(", turned {}\u{b0}", f.rotation));
    }
    if let Some(hz) = f.refresh_hz.filter(|hz| hz.is_finite() && *hz > 0.0) {
        line.push_str(&format!(", {hz:.0} Hz"));
    }
    if f.multi_window {
        line.push_str(", sharing the screen (split screen or a window)");
    }
    if f.full_screen {
        line.push_str(", full screen");
    }
    line
}

/// The display as last told.
static DISPLAY: Mutex<Option<DisplayFacts>> = Mutex::new(None);

/// The display (and the window on it) as it is now: told if it isn't as last told. Cheap to call
/// whenever the window may have changed.
#[uniffi::export]
pub fn display_changed(facts: DisplayFacts) {
    if let Some(line) = display_told(&mut DISPLAY.lock(), facts) {
        note_with(log::Level::Info, "display", DEVICE, &line);
    }
}

/// The line telling the display `now`, if it isn't as `last` (which it becomes).
fn display_told(last: &mut Option<DisplayFacts>, now: DisplayFacts) -> Option<String> {
    // (a refresh rate or density that differs by a hair hasn't changed)
    let same = last.as_ref().is_some_and(|l| {
        l.width == now.width
            && l.height == now.height
            && (l.density - now.density).abs() < 0.01
            && l.rotation == now.rotation
            && l.refresh_hz.map(f32::round) == now.refresh_hz.map(f32::round)
            && l.multi_window == now.multi_window
            && l.full_screen == now.full_screen
    });
    if same {
        return None;
    }
    let line = display_line(&now);
    *last = Some(now);
    Some(line)
}

/// A range of one of an input device's axes.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct AxisRange {
    pub min: f32,
    pub max: f32,
    /// The smallest step it tells, 0 when not known.
    pub resolution: f32,
}

/// An input device as the system tells it.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct InputDeviceFacts {
    pub id: i32,
    /// Its name as it tells it (a product's name).
    pub name: String,
    /// Its maker's and its product's numbers (USB and Bluetooth ids), 0 when not told.
    pub vendor: u32,
    pub product: u32,
    /// What it is, as Android's input sources' bits say it.
    pub sources: u32,
    /// Plugged in or paired, rather than the device's own.
    pub external: bool,
    pub pressure: Option<AxisRange>,
    pub tilt: Option<AxisRange>,
}

/// How an input device came to be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum InputDeviceChange {
    /// There at the start.
    Present,
    Added,
    Changed,
}

/// Android's input sources (each its class's bits with its own), in the log's words, the most
/// telling first.
const SOURCES: [(u32, &str); 12] = [
    (0x0000_4002, "a stylus"),
    (0x0000_c002, "a Bluetooth stylus"),
    (0x0000_1002, "a touch screen"),
    (0x0010_0008, "a touchpad"),
    (0x0000_2002, "a mouse"),
    (0x0002_0004, "a relative mouse"),
    (0x0001_0004, "a trackball"),
    (0x0000_0101, "a keyboard"),
    (0x0000_0401, "a gamepad"),
    (0x0100_0010, "a joystick"),
    (0x0000_0201, "a d-pad"),
    (0x0040_0000, "a rotary encoder"),
];

/// What a device whose input sources are `sources` is: `a stylus, a touch screen`.
pub fn sources_words(sources: u32) -> String {
    let mut words: Vec<&str> =
        SOURCES.iter().filter(|(bits, _)| sources & bits == *bits).map(|(_, word)| *word).collect();
    // a Bluetooth stylus is a stylus too: said once
    if words.contains(&"a Bluetooth stylus") {
        words.retain(|w| *w != "a stylus");
    }
    if words.is_empty() { format!("sources {sources:#x}") } else { words.join(", ") }
}

/// An input device's line in the log: `input device 7 added: "Wacom One" (056a:037a), a stylus,
/// external; pressure 0–1 in steps of 0.0002, tilt 0–1.57`.
pub fn input_device_line(f: &InputDeviceFacts, change: InputDeviceChange) -> String {
    let how = match change {
        InputDeviceChange::Present => "there",
        InputDeviceChange::Added => "added",
        InputDeviceChange::Changed => "changed",
    };
    let mut line = format!(
        "input device {} {how}: {:?} ({:04x}:{:04x}), {}",
        f.id,
        f.name.chars().take(80).collect::<String>(),
        f.vendor,
        f.product,
        sources_words(f.sources)
    );
    if f.external {
        line.push_str(", external");
    }
    let range = |name: &str, r: &AxisRange| {
        let mut s = format!("{name} {}\u{2013}{}", short(r.min), short(r.max));
        if r.resolution > 0.0 && r.resolution.is_finite() {
            s.push_str(&format!(" in steps of {}", short(r.resolution)));
        }
        s
    };
    let axes: Vec<String> = [("pressure", f.pressure), ("tilt", f.tilt)]
        .iter()
        .filter_map(|(name, r)| r.as_ref().map(|r| range(name, r)))
        .collect();
    if !axes.is_empty() {
        line.push_str(&format!("; {}", axes.join(", ")));
    }
    line
}

/// `x` for a range: as few figures as tell it.
fn short(x: f32) -> String {
    if !x.is_finite() {
        return "?".to_owned();
    }
    let s = format!("{x:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// An input device there at the start, added or changed.
#[uniffi::export]
pub fn log_input_device(facts: InputDeviceFacts, change: InputDeviceChange) {
    note_with(log::Level::Info, "input device", DEVICE, &input_device_line(&facts, change));
}

/// An input device gone.
#[uniffi::export]
pub fn log_input_device_removed(id: i32) {
    note_with(log::Level::Info, "input device", DEVICE, &format!("input device {id} removed"));
}

/// The free space's line: `storage: 12.3 GB free of 256.0 GB where the app keeps its files (at
/// the start)`.
pub fn storage_line(free: u64, total: u64, when: &str) -> String {
    let gb = |b: u64| b as f64 / 1e9;
    let low = if free < 1 << 30 { "; under a gigabyte free" } else { "" };
    format!("{:.1} GB free of {:.1} GB where the app keeps its files ({when}){low}", gb(free), gb(total))
}

/// The free space where the app keeps its files (`free` and `total` bytes), told `when` ("at the
/// start", "as a save failed").
#[uniffi::export]
pub fn log_storage(free: u64, total: u64, when: String) {
    let level = if free < 1 << 30 { log::Level::Warn } else { log::Level::Info };
    note_with(level, "storage", DEVICE, &storage_line(free, total, &when));
}

/// How the interface finds the free space in a folder (its bytes free and in all), where the core
/// can't itself (the desktop's).
type FreeSpace = fn(&Path) -> Option<(u64, u64)>;
static FREE_SPACE: Mutex<Option<FreeSpace>> = Mutex::new(None);

/// The desktop's way of finding the free space in a folder, for the log's storage lines.
pub fn set_free_space(f: FreeSpace) {
    *FREE_SPACE.lock() = Some(f);
}

/// Tells the free space in `dir` (`when`), where the interface told how to find it.
pub fn tell_free_space(dir: &Path, when: &str) {
    let find = *FREE_SPACE.lock();
    if let Some((free, total)) = find.and_then(|f| f(dir)) {
        log_storage(free, total, when.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::applog::notes::capture::captured;

    fn tablet() -> DisplayFacts {
        DisplayFacts {
            width: 2560,
            height: 1600,
            density: 2.0,
            rotation: 0,
            refresh_hz: Some(120.0),
            multi_window: false,
            full_screen: true,
        }
    }

    /// The display is told at the start and as it changes, never again while it stays.
    #[test]
    fn the_display_is_told_as_it_changes() {
        let mut last = None;
        assert_eq!(
            display_told(&mut last, tablet()).as_deref(),
            Some("2560×1600 px at 2.00 px a unit, 120 Hz, full screen")
        );
        for _ in 0..100 {
            assert_eq!(display_told(&mut last, DisplayFacts { refresh_hz: Some(120.004), ..tablet() }), None);
        }
        let split = DisplayFacts { width: 1280, rotation: 90, multi_window: true, full_screen: false, ..tablet() };
        assert_eq!(
            display_told(&mut last, split).as_deref(),
            Some("1280×1600 px at 2.00 px a unit, turned 90°, 120 Hz, sharing the screen (split screen or a window)")
        );
        assert_eq!(
            display_line(&DisplayFacts { refresh_hz: None, full_screen: false, ..tablet() }),
            "2560×1600 px at 2.00 px a unit"
        );
    }

    /// An input device says what it is and its pressure and tilt ranges.
    #[test]
    fn an_input_device_says_what_it_is_and_its_ranges() {
        let pen = InputDeviceFacts {
            id: 7,
            name: "Wacom One".to_owned(),
            vendor: 0x056a,
            product: 0x037a,
            sources: 0x0000_4002 | 0x0000_1002,
            external: true,
            pressure: Some(AxisRange { min: 0.0, max: 1.0, resolution: 0.000_244 }),
            tilt: Some(AxisRange { min: 0.0, max: 1.25, resolution: 0.0 }),
        };
        assert_eq!(
            input_device_line(&pen, InputDeviceChange::Added),
            "input device 7 added: \"Wacom One\" (056a:037a), a stylus, a touch screen, external; pressure 0–1 in steps \
             of 0.0002, tilt 0–1.25"
        );
        let keys = InputDeviceFacts {
            sources: 0x0000_0101,
            pressure: None,
            tilt: None,
            external: false,
            name: "gpio-keys".to_owned(),
            vendor: 0,
            product: 0,
            ..pen
        };
        assert_eq!(
            input_device_line(&keys, InputDeviceChange::Present),
            "input device 7 there: \"gpio-keys\" (0000:0000), a keyboard"
        );
        assert_eq!(sources_words(0x0000_c002), "a Bluetooth stylus");
        assert_eq!(sources_words(0x8000_0000), "sources 0x80000000");
    }

    /// How hot the device runs, the battery saver and the free space are told in words; under a
    /// gigabyte free says so. A change of the thermal status says the one before and how long it
    /// lasted; slow frames' lines (the canvas's and the interface's) then say how hot it runs.
    /// (In tests they are each thread's own.)
    #[test]
    fn heat_the_battery_saver_and_free_space_are_told_in_words() {
        let ((), lines) = captured(|| {
            log_thermal(0);
            log_thermal(0);
            log_thermal(3);
            log_power_save(true);
            log_storage(512 << 20, 64_000_000_000, "as a save failed".to_owned());
        });
        assert_eq!(
            lines,
            [
                "thermal: thermal status 0, none (cool)",
                "thermal: thermal status 0, none (cool)",
                "thermal: thermal status 3, severe: the system slows the app a lot (was 0, none, for 0 s)",
                "power: the battery saver is on: the system may slow the app",
                "storage: 0.5 GB free of 64.0 GB where the app keeps its files (as a save failed); under a gigabyte free",
            ]
        );
        assert_eq!(thermal_words(42), "not known");
        assert_eq!(thermal_word(42), "not known");
        let heat = "device: thermal status 3 (severe), the battery saver on";
        assert_eq!(heat_said().as_deref(), Some(heat));
        // the canvas's slow frame
        let s = crate::Session::new();
        let g = crate::gather(&mut s.shared.state.lock(), 0.0);
        let line = crate::SlowFrames::default().look(Duration::from_millis(150), Duration::ZERO, &g).unwrap();
        assert!(line.ends_with(&format!("; {heat}")), "{line}");
        // the interface's
        let ((), lines) = captured(|| s.note_interface_frame(240, "layout 200 ms".into()));
        assert!(lines.len() == 1 && lines[0].ends_with(&format!("; {heat}")), "{lines:?}");
    }

    #[test]
    fn a_thermal_change_says_the_status_before_and_how_long_it_lasted() {
        let s = Duration::from_secs;
        assert_eq!(thermal_line(1, None), "thermal status 1, light: the system may slow the app a little");
        assert_eq!(thermal_line(1, Some((1, s(30)))), "thermal status 1, light: the system may slow the app a little");
        assert_eq!(
            thermal_line(2, Some((1, s(95)))),
            "thermal status 2, moderate: the system slows the app (was 1, light, for 95 s)"
        );
        assert_eq!(thermal_line(0, Some((2, s(600)))), "thermal status 0, none (cool) (was 2, moderate, for 10 min)");
        assert_eq!(heat_words(None, false), None);
        assert_eq!(heat_words(Some(0), false).as_deref(), Some("device: thermal status 0 (none)"));
        assert_eq!(heat_words(None, true).as_deref(), Some("device: the battery saver on"));
    }

    /// Saying how hot the device runs costs next to nothing (a slow frame's line is made a few
    /// times a minute at most; well under ten microseconds even so).
    #[test]
    fn saying_how_hot_the_device_runs_costs_next_to_nothing() {
        let n = 10_000u32;
        let started = Instant::now();
        for _ in 0..n {
            std::hint::black_box(heat_said());
        }
        let each = started.elapsed() / n;
        println!("how hot the device runs, said: {each:?}");
        assert!(each < Duration::from_micros(10), "{each:?}");
    }
}
