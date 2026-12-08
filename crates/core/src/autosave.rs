//! Saving the open project as work goes on.
//!
//! While a project file is open in the editor, a clock saves it every 30 seconds, as long as
//! anything in it changed since it was read or last saved; the interfaces also save it when the
//! app stops being the one in front, when it goes to the background or closes, and on leaving the
//! editor. A save due while a pointer is down or the animation plays waits until they end (it is
//! looked at again every second), so a stroke is never saved half drawn and drawing and playback
//! are never shared with one. Every save is whole: the file is written beside the project's and
//! then moved over it, so a save cut short (the app killed mid-write) leaves the last one as it
//! was. Saves never overlap: one waits for the one before it to end. The interfaces call
//! [`crate::Session::autosave`] off their own threads, so packing a big project never holds up the
//! screen.

use crate::{FileError, Session};

/// Seconds between saves.
pub const INTERVAL_SECONDS: f64 = 30.0;
/// How soon a save put off by a busy screen is looked at again.
pub const RETRY_SECONDS: f64 = 1.0;

/// The clock: when the next save is due (the session's clock), while a project file is open.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Autosave {
    next: Option<f64>,
}

impl Autosave {
    /// A project file opened at `now`: its first save is due a whole interval on.
    pub(crate) fn open(&mut self, now: f64) {
        self.next = Some(now + INTERVAL_SECONDS);
    }

    /// The project let go of: nothing more is due.
    pub(crate) fn close(&mut self) {
        self.next = None;
    }

    /// A scene opened (which saves the project at once): the next save is due `now`, while a
    /// project file is open.
    pub(crate) fn due_now(&mut self, now: f64) {
        if self.next.is_some() {
            self.next = Some(now);
        }
    }

    /// Seconds from `now` until the next save is due (0 when it is), none with no project file open.
    pub(crate) fn due(&self, now: f64) -> Option<f64> {
        self.next.map(|next| (next - now).max(0.0))
    }

    /// Whether a save goes ahead at `now` (`busy` while a pointer is down or the animation plays):
    /// when one is due and the screen isn't busy, and the clock moves on a whole interval; a busy
    /// screen puts it off by [`RETRY_SECONDS`].
    pub(crate) fn take(&mut self, now: f64, busy: bool) -> bool {
        let Some(next) = self.next else { return false };
        if now < next {
            return false;
        }
        if busy {
            self.next = Some(now + RETRY_SECONDS);
            return false;
        }
        self.next = Some(now + INTERVAL_SECONDS);
        true
    }
}

#[uniffi::export]
impl Session {
    /// Seconds until the open project's next save is due (0 when it is): call
    /// [`Session::autosave`] then. None while no project file is open in the editor.
    pub fn autosave_due(&self) -> Option<f64> {
        let now = self.shared.now();
        // looked at every second: the state alone, nothing else woken
        self.shared.state.lock().autosave.due(now)
    }

    /// The clock's save: the open project saved back to its file when a save is due, the screen
    /// isn't busy (no pointer down, the animation not playing; else it is put off a second) and
    /// anything changed. True when it wrote the file. Call it off the interface's thread: packing a
    /// big project takes a while, though the session is held only while it is copied.
    pub fn autosave(&self) -> Result<bool, FileError> {
        let now = self.shared.now();
        let go = {
            let mut st = self.shared.state.lock();
            let busy = st.touches.any_down() || st.editor.playing();
            st.autosave.take(now, busy)
        };
        if !go {
            return Ok(false);
        }
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Phase, PointerEvent, PointerKind, TimelineInfo};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};
    use tooncraft_engine::project::Project;
    use tooncraft_engine::projfile::EditState;

    fn pen(s: &Session, phase: Phase, x: f32, y: f32) {
        s.pointer(PointerEvent {
            id: 1,
            phase,
            kind: PointerKind::Pen,
            x,
            y,
            pressure: 0.5,
            radius: 0.0,
            tilt: 0.0,
            orientation: 0.0,
            time: 0.0,
        });
    }

    fn stroke(s: &Session, y: f32) {
        pen(s, Phase::Down, 100.0, y);
        pen(s, Phase::Move, 150.0, y);
        pen(s, Phase::Up, 200.0, y);
    }

    /// The clock's next save made due now.
    fn make_due(s: &Session) {
        s.with(|st| {
            if st.autosave.next.is_some() {
                st.autosave.next = Some(0.0);
            }
        });
    }

    fn painted(t: &TimelineInfo) -> usize {
        t.rows.iter().flat_map(|r| &r.cells).filter(|c| !c.clear).count()
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tooncraft-autosave-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A project file of a `w` × `h` canvas at `path`, its one row empty.
    fn new_file(path: &Path, w: u32, h: u32) {
        Session::with_canvas(w, h, 12).save_project(path.to_string_lossy().into_owned()).unwrap();
    }

    fn opened(path: &Path) -> std::sync::Arc<Session> {
        let s = Session::new();
        s.open_project(path.to_string_lossy().into_owned()).unwrap();
        s.set_viewport(300.0, 200.0, 1.0, 0.0, 0.0, 0.0, 0.0);
        s
    }

    #[test]
    fn a_save_cut_short_keeps_the_last_good_project_and_the_next_save_mends_it() {
        let dir = folder("cut");
        let path = dir.join("Cut.tsproj");
        let beside = dir.join("Cut.tsproj.saving");
        new_file(&path, 200, 100);
        let s = opened(&path);
        stroke(&s, 50.0);
        assert!(s.save_timed().unwrap().is_some());
        let good = std::fs::read(&path).unwrap();
        // more work, then a save killed halfway through writing the file
        s.add_drawing();
        stroke(&s, 80.0);
        crate::CUT_SHORT.with(|c| c.set(Some(good.len() / 2)));
        assert!(s.save_timed().is_err());
        // the project file is the last good one, whole; the half-written one lies beside it
        assert_eq!(std::fs::read(&path).unwrap(), good);
        assert!(beside.exists());
        // the app killed now and opened again: the last good project, nothing lost of it
        let back = opened(&path);
        assert_eq!(painted(&back.timeline()), 1);
        drop(back);
        // the app went on instead: the next save writes everything, and the leftover goes
        let saved = s.save_timed().unwrap().unwrap();
        // (the new picture was packed by the save cut short: what it packed is kept all the same)
        assert_eq!(saved.packed, 0);
        assert!(!beside.exists());
        let back = opened(&path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(painted(&back.timeline()), 2);
    }

    #[test]
    fn a_save_packs_again_only_the_pictures_painted_since_the_last() {
        let dir = folder("packs");
        let path = dir.join("Packs.tsproj");
        new_file(&path, 400, 300);
        let s = opened(&path);
        for y in [70.0, 90.0, 110.0, 130.0] {
            s.add_drawing();
            stroke(&s, y);
        }
        let first = s.save_timed().unwrap().unwrap();
        // nothing painted since: nothing saved
        assert!(s.save_timed().unwrap().is_none());
        // one drawing painted again: that one picture packed, the other three as they were
        stroke(&s, 100.0);
        let second = s.save_timed().unwrap().unwrap();
        // a change that paints nothing (a row renamed): no picture packed
        s.rename_layer(0, "Walk".into());
        let third = s.save_timed().unwrap().unwrap();
        println!("pictures packed: {} then {} then {}", first.packed, second.packed, third.packed);
        assert_eq!((first.packed, second.packed, third.packed), (4, 1, 0));
        // and everything comes back as it was painted
        let before = s.timeline();
        let back = opened(&path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(painted(&back.timeline()), painted(&before));
        assert_eq!(painted(&before), 4);
        let pixels = |s: &Session| s.with(|st| st.editor.project.clone());
        let (a, b) = (pixels(&s), pixels(&back));
        let layers = |p: &Project| -> Vec<Vec<u8>> {
            p.scenes[0]
                .layers
                .iter()
                .flat_map(|r| &r.drawings)
                .flat_map(|d| &d.layers)
                .filter_map(|l| l.pixels.cropped().map(|c| c.1))
                .collect()
        };
        assert_eq!(layers(&a), layers(&b));
    }

    #[test]
    fn the_clock_saves_the_work_and_an_app_killed_after_finds_it_on_reopening() {
        let dir = folder("kill");
        let path = dir.join("Walk.tsproj");
        new_file(&path, 200, 100);
        let s = opened(&path);
        // the first save is due 30 seconds after the opening
        assert!(s.autosave_due().is_some_and(|d| (29.0..=30.0).contains(&d)), "{:?}", s.autosave_due());
        assert!(!s.autosave().unwrap());
        // due while the pen is down: put off a second, nothing written
        pen(&s, Phase::Down, 100.0, 100.0);
        pen(&s, Phase::Move, 150.0, 100.0);
        make_due(&s);
        assert!(!s.autosave().unwrap());
        assert!(s.autosave_due().is_some_and(|d| d > 0.9 && d <= 1.0), "{:?}", s.autosave_due());
        pen(&s, Phase::Up, 200.0, 100.0);
        make_due(&s);
        assert!(s.autosave().unwrap());
        assert!(s.autosave_due().is_some_and(|d| d > 29.0), "{:?}", s.autosave_due());
        // nothing changed since: the clock moves on, nothing is written
        make_due(&s);
        assert!(!s.autosave().unwrap());
        // playing puts it off too
        s.add_drawing();
        stroke(&s, 80.0);
        s.play_pause();
        make_due(&s);
        assert!(!s.autosave().unwrap());
        s.play_pause();
        make_due(&s);
        assert!(s.autosave().unwrap());
        let before = s.timeline();
        // the app killed: no close, no save of its own
        drop(s);
        let back = opened(&path);
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(painted(&back.timeline()), 2);
        assert_eq!(painted(&before), 2);
        assert_eq!(left, [std::ffi::OsString::from("Walk.tsproj")]);
    }

    #[test]
    fn nothing_is_due_without_a_project_file_or_after_leaving_the_editor() {
        let s = Session::with_canvas(200, 100, 12);
        assert_eq!(s.autosave_due(), None);
        assert!(!s.autosave().unwrap());
        // a project from bytes has no file to go back to
        s.open_project_file(s.project_file().unwrap()).unwrap();
        assert_eq!(s.autosave_due(), None);
        let dir = folder("closed");
        let path = dir.join("Closed.tsproj");
        new_file(&path, 200, 100);
        let s = opened(&path);
        assert!(s.autosave_due().is_some());
        s.close_project().unwrap();
        assert_eq!(s.autosave_due(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_from_several_threads_at_once_never_mix() {
        let dir = folder("threads");
        let path = dir.join("Busy.tsproj");
        new_file(&path, 400, 300);
        let s = opened(&path);
        let mut wrote = Vec::new();
        for round in 0..6u32 {
            // each stroke on the canvas (it is fitted inside the view, the top rows of the view off it)
            stroke(&s, 70.0 + round as f32 * 15.0);
            let saves: Vec<_> = (0..4)
                .map(|_| {
                    let s = std::sync::Arc::clone(&s);
                    std::thread::spawn(move || s.save().unwrap())
                })
                .collect();
            // one of the four writes what changed; the others wait for it and find nothing new
            wrote.push(saves.into_iter().map(|t| t.join().unwrap()).filter(|w| *w).count());
        }
        let pixels =
            |s: &Session| s.with(|st| st.editor.project.scenes[0].layers[0].drawings[0].layers[0].pixels.clone());
        let back = opened(&path);
        let left = std::fs::read_dir(&dir).unwrap().count();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(wrote, [1; 6]);
        // the file holds every stroke, as the session has them
        assert!(pixels(&back) == pixels(&s));
        assert_eq!(left, 1);
    }

    #[test]
    fn a_save_cut_off_mid_write_leaves_the_last_whole_project() {
        let dir = folder("halfway");
        let path = dir.join("Half.tsproj");
        new_file(&path, 200, 100);
        let s = opened(&path);
        stroke(&s, 100.0);
        assert!(s.save().unwrap());
        // a save killed mid-write leaves its half-written file beside the project's
        let whole = std::fs::read(&path).unwrap();
        let beside = dir.join("Half.tsproj.saving");
        std::fs::write(&beside, &whole[..whole.len() / 2]).unwrap();
        drop(s);
        // the project opens as last saved, and the library lists it alone
        let back = opened(&path);
        assert_eq!(painted(&back.timeline()), 1);
        let library = crate::ProjectLibrary::new(dir.to_string_lossy().into_owned());
        let ids: Vec<String> = library.view().items.iter().map(|i| i.id.clone()).collect();
        // the next save writes over the half file and moves it into place
        back.add_drawing();
        stroke(&back, 60.0);
        assert!(back.save().unwrap());
        let half_left = beside.exists();
        let again = opened(&path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(ids.iter().filter(|i| i.contains("Half")).collect::<Vec<_>>(), ["Half.tsproj"]);
        assert!(!half_left);
        assert_eq!(painted(&again.timeline()), 2);
    }

    /// A line drawing (`w` × `h` premultiplied RGBA): rings and strokes over a third of it, as an
    /// animation drawing has, different for each `seed`.
    fn line_art(w: u32, h: u32, seed: u32) -> Vec<u8> {
        let mut px = vec![0u8; (w * h * 4) as usize];
        let (cx, cy) = ((w / 2 + seed * 7 % 200) as f32, (h / 2) as f32);
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                let r = (dx * dx + dy * dy).sqrt();
                let ring = (r % 60.0) < 3.0 && r < h as f32 / 2.5;
                let line = ((x + y * 2 + seed) % 97) < 2 && y > h / 3 && y < h * 2 / 3;
                if ring || line {
                    let i = ((y * w + x) * 4) as usize;
                    px[i..i + 4].copy_from_slice(&[20, 20, (seed % 255) as u8, 255]);
                }
            }
        }
        px
    }

    /// A project of `rows` rows of `drawings` one-frame drawings each, every one a line drawing.
    fn big_project(w: u32, h: u32, rows: u32, drawings: u32) -> Project {
        let mut p = Project::new("Big", w, h, 24);
        let mut layers = Vec::new();
        for r in 0..rows {
            let mut row = p.new_animation_layer(&format!("Layer {}", r + 1));
            row.drawings.clear();
            for f in 0..drawings {
                let mut d = p.new_drawing(f + 1, 1);
                if let Some(l) = d.layers.first_mut() {
                    l.pixels.paste(0, 0, w, h, &line_art(w, h, r * 1000 + f));
                }
                row.drawings.push(d);
            }
            layers.push(row);
        }
        if let Some(scene) = p.scenes.first_mut() {
            scene.layers = layers;
        }
        p
    }

    /// Times saves of a big project: drawn in this session (every picture packed at each save), a
    /// stroke later, and opened from its file with a stroke added (pictures as read kept as they
    /// were).
    fn time_saves(w: u32, h: u32, rows: u32, drawings: u32) -> [crate::SaveTimes; 3] {
        let dir = folder(&format!("big-{w}-{rows}-{drawings}"));
        let path = dir.join("Big.tsproj");
        new_file(&path, w, h);
        let s = opened(&path);
        // the whole project put in as if drawn since it was opened
        let p = big_project(w, h, rows, drawings);
        s.with(|st| st.editor.open(p, &EditState::default()));
        let drawn = s.save_timed().unwrap().unwrap();
        stroke(&s, 50.0);
        let again = s.save_timed().unwrap().unwrap();
        drop(s);
        let s = opened(&path);
        // (the pictures the open unpacks ahead on worker threads unpacked first: the save alone timed)
        while tooncraft_engine::unpack::unpacking() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        stroke(&s, 60.0);
        let reopened = s.save_timed().unwrap().unwrap();
        // kept for a device's own measure when asked
        if let Some(out) = std::env::var_os("TOONCRAFT_BIG_OUT") {
            std::fs::copy(&path, out).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
        [drawn, again, reopened]
    }

    #[test]
    fn a_save_holds_the_session_only_while_the_project_is_copied() {
        // 3 rows of 12 drawings of 640 × 360 (a test build is slow: the release figures are the
        // ignored test below)
        let [drawn, again, reopened] = time_saves(640, 360, 3, 12);
        println!("drawn {drawn:?}\nagain {again:?}\nreopened {reopened:?}");
        for t in [drawn, again, reopened] {
            assert!(t.held < Duration::from_millis(50), "{t:?}");
            assert!(t.held * 10 < t.whole, "{t:?}");
        }
        // pictures as read aren't packed again, and a save after one stroke packs one picture
        assert!(again.packed <= 1 && reopened.packed <= 1, "{again:?} {reopened:?}");
        // and a save of an opened project, its pictures written as the file had them, costs about
        // what a save packing one picture does in the session that drew them (a test build, the
        // PC: first 60-81 ms, again 53-69, reopened 66-78; packing every picture is no longer
        // what a first save mostly costs, so the first is no yardstick)
        assert!(reopened.whole < again.whole * 2, "{reopened:?} {again:?}");
    }

    /// The child of [`saves_killed_mid_write_always_leave_a_whole_project`]: opens the project file
    /// named by `TOONCRAFT_SAVER` and saves it again and again, a stroke more each time, saying
    /// "saved N" after each. Does nothing when run on its own.
    #[test]
    #[ignore = "run by saves_killed_mid_write_always_leave_a_whole_project"]
    fn saver_child() {
        let Some(path) = std::env::var_os("TOONCRAFT_SAVER") else { return };
        let s = opened(Path::new(&path));
        for n in 0..10_000u32 {
            stroke(&s, 10.0 + (n % 80) as f32);
            s.save().unwrap();
            println!("saved {n}");
        }
    }

    #[test]
    fn saves_killed_mid_write_always_leave_a_whole_project() {
        use std::io::BufRead;
        let dir = folder("killed");
        let path = dir.join("Killed.tsproj");
        // a project of some size, so that its file takes a while to write
        let s = Session::with_canvas(1280, 720, 12);
        s.with(|st| st.editor.open(big_project(1280, 720, 1, 12), &EditState::default()));
        s.save_project(path.to_string_lossy().into_owned()).unwrap();
        drop(s);
        let exe = std::env::current_exe().unwrap();
        let mut beside_left = 0;
        for k in 0..8u64 {
            let mut child = std::process::Command::new(&exe)
                .args(["autosave::tests::saver_child", "--exact", "--ignored", "--nocapture", "--test-threads=1"])
                .env("TOONCRAFT_SAVER", &path)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            // after its first save, killed at a different moment each time
            let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
            let first = lines.find(|l| l.as_ref().is_ok_and(|l| l.starts_with("saved")));
            assert!(first.is_some(), "the saver never saved");
            std::thread::sleep(Duration::from_millis(7 + k * 23));
            child.kill().unwrap();
            child.wait().unwrap();
            drop(lines);
            if dir.join("Killed.tsproj.saving").exists() {
                beside_left += 1;
            }
            // whatever moment it was killed at, the project opens whole
            let back = Session::new();
            back.open_project(path.to_string_lossy().into_owned()).unwrap();
            assert_eq!(back.timeline().rows.len(), 1);
            assert!(painted(&back.timeline()) >= 12);
        }
        let _ = std::fs::remove_dir_all(&dir);
        println!("{beside_left} of 8 kills came while a file was being written");
    }

    /// The figures for a big project, in a release build:
    /// `cargo test --release -p tooncraft-core --lib big_project_save_times -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement: run in a release build"]
    fn big_project_save_times() {
        // 3 rows of 100 drawings, 1920 × 1080: 300 line drawings
        let started = Instant::now();
        let [drawn, again, reopened] = time_saves(1920, 1080, 3, 100);
        println!("built and saved in {:?}", started.elapsed());
        println!("drawn this session: {drawn:?}\na stroke later: {again:?}\nreopened, a stroke: {reopened:?}");
        for t in [drawn, again, reopened] {
            assert!(t.held < Duration::from_millis(50), "{t:?}");
        }
    }

    #[test]
    fn saves_come_every_30_seconds_from_the_opening_and_wait_for_a_busy_screen() {
        let mut a = Autosave::default();
        // no project file open: nothing due, nothing taken
        assert_eq!(a.due(5.0), None);
        assert!(!a.take(100.0, false));
        a.open(10.0);
        assert_eq!(a.due(10.0), Some(30.0));
        assert_eq!(a.due(25.0), Some(15.0));
        assert!(!a.take(39.9, false));
        // due at 40: a stroke under way puts it off a second at a time
        assert_eq!(a.due(41.0), Some(0.0));
        assert!(!a.take(40.0, true));
        assert_eq!(a.due(40.0), Some(1.0));
        assert!(!a.take(40.5, false));
        assert!(!a.take(41.0, true));
        assert!(a.take(42.0, false));
        // then a whole interval on from the save
        assert_eq!(a.due(42.0), Some(30.0));
        assert!(!a.take(71.0, false));
        assert!(a.take(72.0, false));
        a.close();
        assert_eq!(a.due(200.0), None);
        assert!(!a.take(200.0, false));
    }
}
