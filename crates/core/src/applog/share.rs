//! Help's Share Log: the app's log handed on as one text file, `tooncraft-log.txt` (the share sheet
//! on Android, a saved file on the desktop), for someone whose app went wrong to send.
//!
//! It holds, in this order: a header (what the GPU start record says now and what the run before
//! left of it, the GPU each run drew with, how the run before ended, as its log tells and as the
//! system says); this run's log; the run before's. Each run's log begins with the device's summary
//! (see `runs`). A log too long for the file keeps its start and its end, with a line saying how
//! much was left out between. What could name the person or their files is left out of the whole
//! (see [`redact`]).

use std::fmt::Write as _;
use std::path::Path;

use super::runs;
use super::{LOG_FILE, PREVIOUS_LOG_FILE};

/// The file Share Log hands on.
pub const SHARED_LOG_FILE: &str = "tooncraft-log.txt";

/// What a log shared keeps at most of its start and of its end, bytes (two runs' within 7 MB).
pub(crate) const SHARED_HEAD: usize = 256 << 10;
pub(crate) const SHARED_TAIL: usize = 3 << 20;

/// Where the device's shared storage is: a path in it names one of the person's files.
const SHARED_STORAGE: [&str; 3] = ["/storage/", "/sdcard/", "/mnt/"];

/// [`SHARED_LOG_FILE`], for the interfaces.
#[uniffi::export]
pub fn shared_log_name() -> String {
    SHARED_LOG_FILE.to_owned()
}

/// What the interfaces say when the log couldn't be made ready to share.
#[uniffi::export]
pub fn share_log_failed() -> String {
    "The log couldn't be made ready to share.".to_owned()
}

/// Writes the log to share (see [`shared_log`]) into the file `to`, from the log's folder; whether
/// it was written (the log never begun, or the storage full, it isn't).
#[uniffi::export]
pub fn write_log_to_share(to: String) -> bool {
    let Some(dir) = super::log_folder() else {
        log::warn!("the log to share: the log has no folder");
        return false;
    };
    write_shared_log(&dir, Path::new(&to)).map_err(|e| log::warn!("the log to share: {e}")).is_ok()
}

/// Writes the log to share from the logs in `dir` into the file `to`, whole (never half a file
/// where it was asked for).
pub fn write_shared_log(dir: &Path, to: &Path) -> Result<(), String> {
    super::tell_left_out("so far");
    super::tell_trail("the log shared");
    super::tell_worst("the log shared");
    let text = shared_log(dir);
    if let Some(folder) = to.parent().filter(|f| !f.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    crate::write_whole(to, text.as_bytes()).map_err(|e| format!("{}: {e}", to.display()))
}

/// The log to share, from the logs in `dir` (the log's folder): see the module's note.
pub fn shared_log(dir: &Path) -> String {
    let now = read_bounded(&dir.join(LOG_FILE), SHARED_HEAD, SHARED_TAIL);
    let before = read_bounded(&dir.join(PREVIOUS_LOG_FILE), SHARED_HEAD, SHARED_TAIL);
    let mut out = String::from("ToonCraft's log\n\n");
    let record = runs::read_record(dir).unwrap_or_else(|| "none".to_owned());
    let _ = writeln!(out, "GPU start record ({}): {record}", runs::GPU_START_RECORD);
    if let Some(left) = now.as_deref().and_then(|l| said(l, runs::RECORD_LEFT)) {
        let _ = writeln!(out, "GPU start record the run before left: {left}");
    }
    for (run, log) in [("this run", &now), ("the run before", &before)] {
        let _ = writeln!(out, "GPU, {run}: {}", log.as_deref().and_then(gpu_line).unwrap_or("not in its log"));
    }
    let _ = writeln!(out, "The run before: {}", runs::run_end(before.as_deref()));
    if let Some(system) = now.as_deref().and_then(|l| said(l, runs::SYSTEM_SAYS)) {
        let _ = writeln!(out, "The system says it ended: {system}");
    }
    for (run, name, log) in [("This run", LOG_FILE, &now), ("The run before", PREVIOUS_LOG_FILE, &before)] {
        let _ = write!(out, "\n===== {run} ({name}) =====\n{}", log.as_deref().unwrap_or("(none)"));
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
    redact(&out, &app_folders(dir))
}

/// The GPU a log says its run drew with: what the renderer's last "GPU: " line says (the device
/// may have been made again).
fn gpu_line(log: &str) -> Option<&str> {
    log.lines().rev().find_map(|line| {
        let at = line.find("tooncraft_gpu")?;
        let rest = line.get(at..)?;
        let gpu = rest.find("GPU: ")?;
        rest.get(gpu + "GPU: ".len()..)
    })
}

/// What the first line in `log` whose message begins with `words` says after them.
fn said<'a>(log: &'a str, words: &str) -> Option<&'a str> {
    log.lines().find_map(|line| line.find(words).and_then(|at| line.get(at + words.len()..)))
}

/// The file at `path` as text, or its first `head` and last `tail` bytes (each to whole lines)
/// with a line between saying how much was left out; none if it can't be read.
pub(crate) fn read_bounded(path: &Path, head: usize, tail: usize) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let length = usize::try_from(file.metadata().ok()?.len()).unwrap_or(usize::MAX);
    if length <= head.saturating_add(tail) {
        let mut bytes = Vec::with_capacity(length);
        file.read_to_end(&mut bytes).ok()?;
        return Some(String::from_utf8_lossy(&bytes).into_owned());
    }
    let mut start = vec![0; head];
    file.read_exact(&mut start).ok()?;
    let start = match start.iter().rposition(|&b| b == b'\n') {
        Some(i) => start.get(..=i).unwrap_or_default().to_vec(),
        None => Vec::new(),
    };
    file.seek(SeekFrom::Start(u64::try_from(length - tail).ok()?)).ok()?;
    let mut end = Vec::with_capacity(tail);
    file.read_to_end(&mut end).ok()?;
    let end = match end.iter().position(|&b| b == b'\n') {
        Some(i) => end.get(i + 1..).unwrap_or_default().to_vec(),
        None => end,
    };
    let left = length.saturating_sub(start.len() + end.len());
    let mut text = String::from_utf8_lossy(&start).into_owned();
    let _ = writeln!(text, "[... {} KB of the log left out here ...]", left.div_ceil(1024));
    text.push_str(&String::from_utf8_lossy(&end));
    Some(text)
}

/// The app's own folders, from the log's folder `dir`: on Android the app's folder its files are
/// in (and the app's private folder by both its names), on the desktop the log's folder itself.
fn app_folders(dir: &Path) -> Vec<String> {
    let text = |p: &Path| p.to_string_lossy().into_owned();
    // (never a folder as short as the storage's root)
    let deep = |p: &Path| p.to_string_lossy().trim_matches(['/', '\\']).len() > 3;
    if dir.file_name().is_some_and(|n| n == "files")
        && let Some(app) = dir.parent().filter(|a| deep(a))
    {
        let mut folders = vec![text(app)];
        if let Some(package) = app.file_name().map(|p| p.to_string_lossy().into_owned()) {
            folders.push(format!("/data/data/{package}"));
            folders.push(format!("/data/user/0/{package}"));
        }
        return folders;
    }
    if deep(dir) { vec![text(dir)] } else { Vec::new() }
}

/// `text` with what could name the person or their files left out:
/// - the app's own folders (`app`) shortened to `<app>`, the rest of the path kept (nothing in them
///   is the person's own, but for the names of projects);
/// - the name in a home folder's path (`C:\Users\<name>`, `/home/<name>`, `/Users/<name>`) as
///   `<home>`, the rest of the path kept;
/// - a file's path in the device's shared storage (`/storage/…`, `/sdcard/…`) and the address of a
///   file another app handed over (`content://…`, `file://…`): only the file's kind (its
///   extension) kept, and the app that handed it over.
pub fn redact(text: &str, app: &[String]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(rest) = text.get(at..).filter(|r| !r.is_empty()) {
        let starts = at == 0 || text.as_bytes().get(at - 1).is_some_and(|&b| !b.is_ascii_alphanumeric());
        if starts && let Some(n) = left_out(rest, app, &mut out) {
            at += n.max(1);
            continue;
        }
        let c = rest.chars().next().unwrap_or_default();
        out.push(c);
        at += c.len_utf8();
    }
    out
}

/// What stands in for the start of `rest`, if it is to be left out (see [`redact`]), put into
/// `out`; how many bytes of `rest` it stands for.
fn left_out(rest: &str, app: &[String], out: &mut String) -> Option<usize> {
    if let Some(folder) = app.iter().find(|a| !a.is_empty() && rest.starts_with(a.as_str())) {
        out.push_str("<app>");
        return Some(folder.len());
    }
    if let Some(n) = home(rest) {
        out.push_str("<home>");
        return Some(n);
    }
    for scheme in ["content://", "file://"] {
        if rest.get(..scheme.len()).is_some_and(|s| s.eq_ignore_ascii_case(scheme)) {
            let n = address_length(rest);
            let address = rest.get(scheme.len()..n)?;
            let from = if scheme == "content://" {
                format!("{}/", address.split('/').next().unwrap_or_default())
            } else {
                String::new()
            };
            out.push_str(&format!("{scheme}{from}…{}", extension(address)));
            return Some(n);
        }
    }
    if SHARED_STORAGE.iter().any(|root| rest.starts_with(root)) {
        let n = path_length(rest);
        out.push_str(&format!("<storage>/…{}", extension(rest.get(..n)?)));
        return Some(n);
    }
    None
}

/// The length of the home folder's path `rest` begins with, name and all; none if it begins with
/// none. A name may hold spaces, apostrophes and brackets.
fn home(rest: &str) -> Option<usize> {
    let b = rest.as_bytes();
    let drive = b.first().is_some_and(u8::is_ascii_alphabetic)
        && b.get(1) == Some(&b':')
        && matches!(b.get(2), Some(b'\\' | b'/'))
        && rest.get(3..8).is_some_and(|w| w.eq_ignore_ascii_case("users"))
        && matches!(b.get(8), Some(b'\\' | b'/'));
    let prefix = if drive { 9 } else { ["/home/", "/Users/"].iter().find(|p| rest.starts_with(**p))?.len() };
    let name = rest.get(prefix..)?;
    let n = name.find(|c: char| "/\\\n\r\t\"<>|:;*?".contains(c)).unwrap_or(name.len());
    (n > 0).then_some(prefix + n)
}

/// How far the address `rest` begins with goes: to a space, a quote or what an address only holds
/// encoded; a closing bracket at its end is the text's when the address opens none.
fn address_length(rest: &str) -> usize {
    let n = rest.find(|c: char| c.is_whitespace() || "\"`<>[]{}|".contains(c)).unwrap_or(rest.len());
    let address = rest.get(..n).unwrap_or_default();
    if address.ends_with(')') && !address.contains('(') { n - 1 } else { n }
}

/// How far the path `rest` begins with goes: to its line's end, a double quote or what no file's
/// name holds (`<>|`), or a colon, comma or semicolon before a space or the end. A space doesn't
/// end it: a file's name may hold one.
fn path_length(rest: &str) -> usize {
    let b = rest.as_bytes();
    let ends = |i: usize, c: u8| match c {
        b'\n' | b'\r' | b'\t' | b'"' | b'<' | b'>' | b'|' => true,
        b':' | b',' | b';' => b.get(i + 1).is_none_or(u8::is_ascii_whitespace),
        _ => false,
    };
    b.iter().enumerate().position(|(i, &c)| ends(i, c)).unwrap_or(b.len())
}

/// The extension (with its dot) of the file `path` names, if it has a plain one; else nothing.
fn extension(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((_, ext)) if (1..=10).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric()) => {
            format!(".{ext}")
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("tooncraft-share-{name}-{}", std::process::id())).join("files");
        let _ = std::fs::remove_dir_all(d.parent().unwrap());
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_log_to_share_holds_the_header_then_this_run_then_the_run_before() {
        let dir = folder("order");
        // the run before: the desktop's form, closed as it should
        std::fs::write(
            dir.join(PREVIOUS_LOG_FILE),
            "[2026-11-28T09:00:00Z INFO  tooncraft_desktop] ToonCraft 0.0.1\n\
             [2026-11-28T09:00:01Z INFO  tooncraft_gpu] GPU: Adreno 750 (Vulkan, IntegratedGpu), driver 1.3\n\
             [2026-11-28T10:00:00Z INFO  runs] the app closed\n",
        )
        .unwrap();
        // this run: Android's form, with what its start told of the run before
        std::fs::write(
            dir.join(LOG_FILE),
            "ToonCraft 0.0.1 log, 2026-11-29 14:03:07 UTC\n\
             14:03:07.300 INFO device: ToonCraft 0.0.1 (version code 199, debug), core 0.0.1\n\
             14:03:07.310 INFO runs: the run before: it closed as it should\n\
             14:03:07.311 INFO runs: GPU start record left by the run before: Vulkan drew (Adreno 750), kept by \
             ToonCraft 0.0.1\n\
             14:03:07.400 INFO runs: the system says the run before ended: 2026-11-29 10:00:00.000 UTC, it ended \
             itself (reason 1, status 0)\n\
             14:03:08.000 INFO tooncraft_gpu: GPU: Adreno 750 (Gl, IntegratedGpu), driver 3.2\n\
             14:03:09.000 ERROR tooncraft_gpu: GPU error (1 so far): Validation\n",
        )
        .unwrap();
        std::fs::write(dir.join(runs::GPU_START_RECORD), "Gl drew (Adreno 750)\nToonCraft 0.0.1\n").unwrap();
        let to = dir.parent().unwrap().join("shared").join(SHARED_LOG_FILE);
        write_shared_log(&dir, &to).unwrap();
        let text = std::fs::read_to_string(&to).unwrap();
        let now = std::fs::read_to_string(dir.join(LOG_FILE)).unwrap();
        let before = std::fs::read_to_string(dir.join(PREVIOUS_LOG_FILE)).unwrap();
        assert_eq!(
            text,
            format!(
                "ToonCraft's log\n\n\
                 GPU start record (gpu-start.txt): Gl drew (Adreno 750), kept by ToonCraft 0.0.1\n\
                 GPU start record the run before left: Vulkan drew (Adreno 750), kept by ToonCraft 0.0.1\n\
                 GPU, this run: Adreno 750 (Gl, IntegratedGpu), driver 3.2\n\
                 GPU, the run before: Adreno 750 (Vulkan, IntegratedGpu), driver 1.3\n\
                 The run before: it closed as it should\n\
                 The system says it ended: 2026-11-29 10:00:00.000 UTC, it ended itself (reason 1, status 0)\n\
                 \n===== This run (tooncraft.log) =====\n{now}\
                 \n===== The run before (tooncraft.previous.log) =====\n{before}"
            )
        );
        // nothing yet: said so, in the same order
        let empty = folder("empty");
        let text = shared_log(&empty);
        assert_eq!(
            text,
            "ToonCraft's log\n\n\
             GPU start record (gpu-start.txt): none\n\
             GPU, this run: not in its log\n\
             GPU, the run before: not in its log\n\
             The run before: no log of it\n\
             \n===== This run (tooncraft.log) =====\n(none)\n\
             \n===== The run before (tooncraft.previous.log) =====\n(none)\n"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        let _ = std::fs::remove_dir_all(empty.parent().unwrap());
    }

    #[test]
    fn a_log_too_long_keeps_its_start_and_end_to_whole_lines() {
        let dir = folder("long");
        // 100,000 lines of 20 bytes (2 MB) against a start of 1 KB and an end of 4 KB
        let lines: String = (0..100_000).map(|i| format!("line {i:014}\n")).collect();
        let path = dir.join(LOG_FILE);
        std::fs::write(&path, &lines).unwrap();
        let text = read_bounded(&path, 1024, 4096).unwrap();
        assert!(text.starts_with("line 00000000000000\n"));
        assert!(text.ends_with("line 00000000099999\n"));
        let kept: Vec<&str> = text.lines().collect();
        let note = kept.iter().position(|l| l.starts_with("[... ")).unwrap();
        assert_eq!(kept[note], "[... 1949 KB of the log left out here ...]");
        // whole lines either side of the note
        assert!(kept.iter().all(|l| l.len() == 19 || l.starts_with("[... ")), "{kept:?}");
        assert_eq!(note, 51);
        assert_eq!(kept.len() - note - 1, 204);
        // a log within the bounds is as it is
        assert_eq!(read_bounded(&path, 2 << 20, 0).unwrap(), lines);
        assert!(read_bounded(&dir.join("gone.log"), 1, 1).is_none());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn what_could_name_the_person_or_their_files_is_left_out() {
        let app = app_folders(Path::new("/storage/emulated/0/Android/data/io.github.artcraftandroid.tooncraft/files"));
        let r = |t: &str| redact(t, &app);
        // the app's own folders, by each of their names
        assert_eq!(
            r("saving /storage/emulated/0/Android/data/io.github.artcraftandroid.tooncraft/files/x.log"),
            "saving <app>/files/x.log"
        );
        assert_eq!(
            r("/data/user/0/io.github.artcraftandroid.tooncraft/files/projects/A.tsproj"),
            "<app>/files/projects/A.tsproj"
        );
        assert_eq!(r("(/data/data/io.github.artcraftandroid.tooncraft/cache)"), "(<app>/cache)");
        // home folders: the name goes, the rest stays
        assert_eq!(
            r(r"opening C:\Users\Jo Smith\AppData\Roaming\x.tsproj"),
            r"opening <home>\AppData\Roaming\x.tsproj"
        );
        assert_eq!(r("c:/users/jo/x and /home/o'brien/y and /Users/jo"), "<home>/x and <home>/y and <home>");
        // the person's files: only their kind
        assert_eq!(
            r("reading /storage/emulated/0/Download/Jo's Walk Cycle (2).psd: no room"),
            "reading <storage>/….psd: no room"
        );
        assert_eq!(r("\"/sdcard/Movies/holiday.mp4\" too big"), "\"<storage>/….mp4\" too big");
        assert_eq!(
            r("importing content://com.android.providers.downloads.documents/document/msf%3A12.tsproj failed"),
            "importing content://com.android.providers.downloads.documents/….tsproj failed"
        );
        assert_eq!(r("(file:///storage/emulated/0/Secret%20name.abr)"), "(file://….abr)");
        // nothing else changes: words, the system's paths, a GPU's name, the reference to a path
        // inside another word
        let plain = "GPU: Mali-G715 (Vulkan), /vendor/lib64/egl/libGLES_mali.so, x/home/y, é ✓";
        assert_eq!(r(plain), plain);
        // what went through once stays as it is
        let once = r("at \"/storage/emulated/0/a.png\" and C:\\Users\\jo\\b");
        assert_eq!(once, "at \"<storage>/….png\" and <home>\\b");
        // a space doesn't end a file's path (its name may hold one): the rest of its line goes
        assert_eq!(r("at /storage/emulated/0/My Art/a b.png took 3 ms"), "at <storage>/…");
        assert_eq!(r(&once), once);
        // the desktop's log folder is the app's folder itself
        let desk = app_folders(Path::new(r"C:\Users\jo\AppData\Roaming\ToonCraft"));
        assert_eq!(
            redact(r"C:\Users\jo\AppData\Roaming\ToonCraft\projects\P.tsproj", &desk),
            r"<app>\projects\P.tsproj"
        );
        assert_eq!(redact(r"C:\Users\jo\Desktop\a.png", &desk), r"<home>\Desktop\a.png");
    }

    #[test]
    fn the_log_shared_leaves_out_what_its_logs_name_of_the_person() {
        let dir = folder("redact");
        let own = dir.join("projects").join("Walk.tsproj");
        std::fs::write(
            dir.join(LOG_FILE),
            format!(
                "14:00:00.000 INFO tooncraft_core: saved {}\n14:00:01.000 WARN interface: import: /storage/emulated/0/Download/me.psd: gone\n",
                own.display()
            ),
        )
        .unwrap();
        let text = shared_log(&dir);
        let sep = std::path::MAIN_SEPARATOR;
        assert!(text.contains(&format!("saved <app>{sep}files{sep}projects{sep}Walk.tsproj\n")), "{text}");
        assert!(text.contains("import: <storage>/….psd: gone\n"), "{text}");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}
