//! A crash in native code (the system's, a graphics driver's, or a library's, below what a Rust
//! panic catches) written to the log before the app goes, as the core's "the app crashed: " line,
//! so the next run's log (and Help's Share Log) says how the run before ended. On Windows the
//! process's filter for exceptions nothing handled writes the exception's code and the file of the
//! code it happened in, and the stack's frames (each as its file and the place in it); an exception
//! that would end the app is written as it happens too, before anything handles it (a driver that
//! ends the app its own way then still leaves where it went wrong); elsewhere handlers of the crash
//! signals write the signal's name. Either
//! writes straight to the log file (no lock, no memory taken: the crash may have happened holding
//! either) and then lets the crash go on as it would have (Windows' own report, the signal's own
//! end).

use std::fs::File;
use std::io::Write;
use std::sync::OnceLock;

/// The log file the crash is written to (a second handle on this run's log).
static LOG: OnceLock<File> = OnceLock::new();

/// A crash's line in the log, in the desktop log's own form (`[when LEVEL target] message`).
const PREFIX: &str = "[native ERROR crash] ";
/// An exception's line as it happens, before anything handles it.
#[cfg_attr(not(windows), allow(dead_code))]
const SEEN_PREFIX: &str = "[native WARN crash] ";

/// Writes a crash's line from `parts` into `buf` (cut short to fit), without taking memory: the log
/// line's prefix, the core's crash words, the parts, a line's end. How long it is.
fn line_into(buf: &mut [u8], parts: &[&str]) -> usize {
    let mut at = std::io::Cursor::new(buf);
    let _ = at.write_all(PREFIX.as_bytes());
    let _ = at.write_all(tooncraft_core::applog::CRASHED.as_bytes());
    for p in parts {
        let _ = at.write_all(p.as_bytes());
    }
    let _ = at.write_all(b"\n");
    usize::try_from(at.position()).unwrap_or(0)
}

/// Writes `parts` as a crash's line to the log file, if there is one.
fn write_crash(parts: &[&str]) {
    let mut buf = [0u8; 768];
    let n = line_into(&mut buf, parts);
    write_bytes(buf.get(..n).unwrap_or_default());
}

/// Writes `parts` after `prefix` as a line of the log file (cut short to fit), without taking
/// memory.
#[cfg_attr(not(windows), allow(dead_code))]
fn write_line(prefix: &str, parts: &[&str]) {
    let mut buf = [0u8; 768];
    let mut at = std::io::Cursor::new(buf.as_mut_slice());
    let _ = at.write_all(prefix.as_bytes());
    for p in parts {
        let _ = at.write_all(p.as_bytes());
    }
    let _ = at.write_all(b"\n");
    let n = usize::try_from(at.position()).unwrap_or(0);
    write_bytes(buf.get(..n).unwrap_or_default());
}

fn write_bytes(line: &[u8]) {
    let Some(mut file) = LOG.get() else { return };
    let _ = file.write_all(line);
    let _ = file.flush();
}

/// From now on a native crash is written to `log` (this run's log file) before the app goes.
pub fn watch(log: &File) {
    if let Ok(second) = log.try_clone() {
        let _ = LOG.set(second);
    }
    native::watch();
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod native {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_POINTERS, RtlCaptureStackBackTrace, SetUnhandledExceptionFilter,
    };
    use windows::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
        GetModuleHandleExW,
    };
    use windows::core::PCWSTR;

    /// The filter lets the crash go on to the system (its report, the Event Viewer's entry).
    const EXCEPTION_CONTINUE_SEARCH: i32 = 0;

    /// A crash is being written (one crashing as it is written goes straight on).
    static CRASHED: AtomicBool = AtomicBool::new(false);

    /// The exceptions that end the app when nothing handles them.
    const FATAL: [u32; 7] =
        [0xC000_0005, 0xC000_0006, 0xC000_001D, 0xC000_0096, STACK_OVERFLOW, 0xC000_0374, 0xC000_0409];
    const STACK_OVERFLOW: u32 = 0xC000_00FD;
    /// How many such exceptions are written as they happen (a driver may handle its own again and
    /// again).
    const MOST_SEEN: u32 = 8;
    static SEEN: AtomicU32 = AtomicU32::new(0);
    /// The most frames of a crash's stack written.
    const FRAMES: usize = 32;

    pub fn watch() {
        // SAFETY: `crashed` is a filter as the system calls one, for the whole process; `seen` a
        // handler as it calls one, first in line
        unsafe {
            SetUnhandledExceptionFilter(Some(crashed));
            AddVectoredExceptionHandler(1, Some(seen));
        }
    }

    /// An exception that ends the app if nothing handles it, written as it happens (its code and
    /// the file of the code it happened in); it goes on to be handled, or not, as before.
    unsafe extern "system" fn seen(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system gives the exception's pointers, valid while the handler runs
        let record = unsafe { info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) };
        let Some(record) = record else { return EXCEPTION_CONTINUE_SEARCH };
        let code = record.ExceptionCode.0.cast_unsigned();
        if FATAL.contains(&code) && code != STACK_OVERFLOW && SEEN.fetch_add(1, Ordering::Relaxed) < MOST_SEEN {
            let mut name = [0u8; 256];
            let file = module_of(record.ExceptionAddress, &mut name).map_or("the app's own code", |(n, _)| n);
            let mut numbers = [0u8; 64];
            let what = super::exception_words(code, record.ExceptionAddress as usize, &mut numbers);
            super::write_line(
                super::SEEN_PREFIX,
                &["an exception in ", file, " (", what, "): it ends the app if nothing handles it"],
            );
        }
        EXCEPTION_CONTINUE_SEARCH
    }

    /// An exception nothing handled: its code, where it happened and the file of the code there,
    /// written to the log; then it goes on to the system.
    unsafe extern "system" fn crashed(info: *const EXCEPTION_POINTERS) -> i32 {
        if CRASHED.swap(true, Ordering::SeqCst) {
            return EXCEPTION_CONTINUE_SEARCH;
        }
        // SAFETY: the system gives the crash's pointers, valid while the filter runs
        let record = unsafe { info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) };
        let (code, address) =
            record.map_or((0, std::ptr::null_mut()), |r| (r.ExceptionCode.0.cast_unsigned(), r.ExceptionAddress));
        let mut name = [0u8; 256];
        let file = module_of(address, &mut name).map_or("the app's own code", |(n, _)| n);
        let mut numbers = [0u8; 64];
        let what = super::exception_words(code, address as usize, &mut numbers);
        super::write_crash(&["a native crash in ", file, " (", what, ")"]);
        // the stack's frames from here (the filter's own and the system's that called it first),
        // but after a stack overflow, with next to no stack left to read them with
        if code != STACK_OVERFLOW {
            let mut frames = [std::ptr::null_mut::<core::ffi::c_void>(); FRAMES];
            // SAFETY: fills at most `frames`'s length with this thread's return addresses
            let count = usize::from(unsafe { RtlCaptureStackBackTrace(0, &mut frames, None) }).min(FRAMES);
            for (i, &pc) in frames.iter().take(count).enumerate() {
                let mut name = [0u8; 256];
                let mut words = [0u8; 96];
                let mut at = std::io::Cursor::new(words.as_mut_slice());
                let file = match module_of(pc, &mut name) {
                    Some((file, base)) => {
                        let _ = write!(at, "frame {i}: +{:#x} in ", (pc as usize).saturating_sub(base));
                        file
                    }
                    None => {
                        let _ = write!(at, "frame {i}: {:#x} in ", pc as usize);
                        "no file's code"
                    }
                };
                let n = usize::try_from(at.position()).unwrap_or(0);
                let head = words.get(..n).and_then(|b| std::str::from_utf8(b).ok()).unwrap_or("frame: ");
                super::write_line(super::PREFIX, &[head, file]);
            }
        }
        EXCEPTION_CONTINUE_SEARCH
    }

    /// The name of the file (a DLL, the app) whose code is at `address`, written into `out`, and
    /// where that file is loaded.
    fn module_of(address: *mut core::ffi::c_void, out: &mut [u8]) -> Option<(&str, usize)> {
        let mut module = HMODULE::default();
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        // SAFETY: with FROM_ADDRESS the name is read as an address in a module, not as text
        unsafe { GetModuleHandleExW(flags, PCWSTR(address.cast()), &mut module) }.ok()?;
        let mut wide = [0u16; 512];
        // SAFETY: `wide` is a buffer to fill, its length given
        let len = unsafe { GetModuleFileNameW(Some(module), &mut wide) } as usize;
        Some((super::file_name_into(wide.get(..len)?, out)?, module.0 as usize))
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
mod native {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// The signals a crash comes as.
    const SIGNALS: [libc::c_int; 5] = [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGABRT];

    /// The action a signal had before ours: put back once it came.
    #[derive(Clone, Copy)]
    struct Before(libc::c_int, libc::sigaction);

    // SAFETY: plain values the system gave (a handler's address, flags, a mask), only read
    unsafe impl Send for Before {}
    unsafe impl Sync for Before {}

    static BEFORE: OnceLock<Vec<Before>> = OnceLock::new();
    static CRASHED: AtomicBool = AtomicBool::new(false);

    pub fn watch() {
        let mut before = Vec::with_capacity(SIGNALS.len());
        for sig in SIGNALS {
            // SAFETY: a zeroed sigaction is a valid empty one; `crashed` is a handler as the system
            // calls one (SA_SIGINFO), on the alternate stack where there is one (a stack overflow)
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = crashed as *const () as usize;
                action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
                libc::sigemptyset(&mut action.sa_mask);
                let mut old: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(sig, &action, &mut old) == 0 {
                    before.push(Before(sig, old));
                }
            }
        }
        let _ = BEFORE.set(before);
    }

    /// A crash signal: its name written to the log, the action the signal had before put back, and
    /// the crash let go on (a fault happens again and takes that action; an abort raises again).
    extern "C" fn crashed(sig: libc::c_int, _info: *mut libc::siginfo_t, _context: *mut libc::c_void) {
        if !CRASHED.swap(true, Ordering::SeqCst) {
            super::write_crash(&["a native crash (", super::signal_name(sig), ")"]);
        }
        let old = BEFORE.get().and_then(|b| b.iter().find(|b| b.0 == sig)).map(|b| b.1);
        // SAFETY: sigaction may be called in a handler; a zeroed action is the default one
        unsafe {
            let back = old.unwrap_or_else(|| std::mem::zeroed());
            libc::sigaction(sig, &back, std::ptr::null_mut());
        }
    }
}

#[cfg(not(any(windows, unix)))]
mod native {
    pub fn watch() {}
}

/// A signal's name.
#[cfg_attr(not(unix), allow(dead_code))]
fn signal_name(sig: i32) -> &'static str {
    #[cfg(unix)]
    {
        match sig {
            libc::SIGSEGV => "SIGSEGV, a bad memory access",
            libc::SIGBUS => "SIGBUS, a bad memory access",
            libc::SIGILL => "SIGILL, a bad instruction",
            libc::SIGFPE => "SIGFPE, an arithmetic fault",
            libc::SIGABRT => "SIGABRT, aborted",
            _ => "a signal",
        }
    }
    #[cfg(not(unix))]
    {
        let _ = sig;
        "a signal"
    }
}

/// "exception 0xC0000005 at 0x…" into `out`, without taking memory.
#[cfg_attr(not(windows), allow(dead_code))]
fn exception_words(code: u32, address: usize, out: &mut [u8]) -> &str {
    let mut at = std::io::Cursor::new(&mut *out);
    let _ = write!(at, "exception {code:#010X} at {address:#x}");
    let n = usize::try_from(at.position()).unwrap_or(0);
    out.get(..n).and_then(|b| std::str::from_utf8(b).ok()).unwrap_or("an exception")
}

/// The last part of the path `wide` (UTF-16) written into `out` as UTF-8 (cut short to fit), without
/// taking memory; none when empty.
#[cfg_attr(not(windows), allow(dead_code))]
fn file_name_into<'a>(wide: &[u16], out: &'a mut [u8]) -> Option<&'a str> {
    let start = wide.iter().rposition(|&c| c == u16::from(b'\\') || c == u16::from(b'/')).map_or(0, |i| i + 1);
    let mut n = 0;
    for ch in char::decode_utf16(wide.get(start..)?.iter().copied()).map(|r| r.unwrap_or('?')) {
        let mut b = [0u8; 4];
        let s = ch.encode_utf8(&mut b);
        let Some(slot) = out.get_mut(n..n + s.len()) else { break };
        slot.copy_from_slice(s.as_bytes());
        n += s.len();
    }
    (n > 0).then(|| out.get(..n).and_then(|b| std::str::from_utf8(b).ok())).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_line_is_what_the_next_runs_log_reads_as_a_crash() {
        let mut buf = [0u8; 256];
        let n = line_into(&mut buf, &["a native crash in nvoglv64.dll (", "exception 0xC0000005 at 0x7ff0", ")"]);
        let line = std::str::from_utf8(&buf[..n]).unwrap();
        assert!(line.ends_with('\n'));
        let log = format!("[2026-11-29T10:00:00Z INFO  tooncraft] opened\n{line}");
        assert_eq!(
            tooncraft_core::applog::run_end(Some(&log)),
            "it crashed: a native crash in nvoglv64.dll (exception 0xC0000005 at 0x7ff0)"
        );
        // cut short to the buffer, still a line the log reads
        let mut small = [0u8; 40];
        assert_eq!(line_into(&mut small, &["x".repeat(100).as_str()]), 40);
        // the words for an exception and a file's name, without taking memory
        let mut out = [0u8; 64];
        assert_eq!(exception_words(0xC000_0005, 0x7ff0, &mut out), "exception 0xC0000005 at 0x7ff0");
        let wide: Vec<u16> = r"C:\Windows\System32\nvoglv64.dll".encode_utf16().collect();
        let mut name = [0u8; 64];
        assert_eq!(file_name_into(&wide, &mut name), Some("nvoglv64.dll"));
        let mut tiny = [0u8; 4];
        assert_eq!(file_name_into(&wide, &mut tiny), Some("nvog"));
        assert_eq!(file_name_into(&[], &mut name), None);
    }

    /// The child's side of the next test: the handler watching a log in the folder it is given,
    /// then a crash in native code (a read of address 0).
    #[test]
    #[allow(unsafe_code)]
    fn crash_child() {
        let Ok(dir) = std::env::var("TOONCRAFT_CRASH_CHILD") else { return };
        let log = File::create(std::path::Path::new(&dir).join("child.log")).unwrap();
        watch(&log);
        // (no box asking about the crash: the test waits on it)
        #[cfg(windows)]
        // SAFETY: a process-wide switch of the system's own crash box
        unsafe {
            windows::Win32::System::Diagnostics::Debug::SetErrorMode(
                windows::Win32::System::Diagnostics::Debug::SEM_NOGPFAULTERRORBOX,
            );
        }
        // SAFETY: none: this crashes on purpose, in the child process only
        let v = unsafe { std::ptr::read_volatile(std::ptr::null::<u8>()) };
        println!("{v}");
    }

    #[test]
    fn a_native_crash_is_written_to_the_log_before_the_app_goes() {
        let dir = std::env::temp_dir().join(format!("tooncraft-crash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let me = std::env::current_exe().unwrap();
        let out = std::process::Command::new(me)
            .args(["crash::tests::crash_child", "--exact", "--nocapture", "--test-threads", "1"])
            .env("TOONCRAFT_CRASH_CHILD", &dir)
            .output()
            .unwrap();
        assert!(!out.status.success(), "the child crashed");
        let log = std::fs::read_to_string(dir.join("child.log")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let end = tooncraft_core::applog::run_end(Some(&log));
        assert!(end.starts_with("it crashed: a native crash"), "{end}");
        if cfg!(windows) {
            assert!(end.contains("exception 0xC0000005"), "{end}");
            // written as it happened, then as the crash, with the stack's frames
            assert!(log.contains("[native WARN crash] an exception in "), "{log}");
            assert!(log.contains("): it ends the app if nothing handles it"), "{log}");
            let frames = log.lines().filter(|l| l.starts_with("[native ERROR crash] frame ")).count();
            assert!(frames >= 2, "{log}");
            assert!(log.lines().any(|l| l.starts_with("[native ERROR crash] frame ") && l.ends_with(".exe")), "{log}");
        } else {
            assert!(end.contains("SIGSEGV") || end.contains("SIGBUS"), "{end}");
        }
    }
}
