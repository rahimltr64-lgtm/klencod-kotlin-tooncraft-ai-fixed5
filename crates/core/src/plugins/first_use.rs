//! What the thread calling in (the interface's) is held by as plugins are first used: none of their
//! code is ever compiled on it or waited for by it, even at the first start after the app is
//! installed, when nothing is compiled yet. Each plugin here is the app's own with a mark of its own
//! added to its code (a custom section, which nothing reads), so no other test has compiled it and
//! the tests keep nothing on the disk: every first use is cold. Each step must hand the thread back
//! within [`MOST_HELD`]; the times are printed for the log, on whichever engine runs plugins
//! (`CRAFT_PLUGIN_ENGINE=interpreter` for the interpreter).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use craft_plugin_host::runtime::{self, EngineKind};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::projfile::{ZipReader, ZipWriter};

use super::Plugins;
use super::bundled::BUNDLED;
use super::engines::Binding;
use super::package::read_package;
use super::tests::{store, wait_for};
use crate::Session;
use crate::editor::Tool;

/// The most a step may hold the thread calling in: a few frames, nothing compiled in it.
const MOST_HELD: Duration = Duration::from_millis(150);

/// The most the app's start may hold the thread it starts on, in the tests' debug build: its plugins'
/// files read and checked, nothing compiled.
const MOST_START: Duration = Duration::from_secs(2);

/// One of the brush sets the brush engine plugin reads.
const PIXEL: &[u8] = include_bytes!("engines/brushsets/Pixel.brushset");

/// `code` with a custom section of its own at its end: the same module, compiled nowhere yet.
fn marked(code: &[u8]) -> Vec<u8> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let mark = format!("{}-{}-{}", std::process::id(), since.as_nanos(), NEXT.fetch_add(1, Ordering::Relaxed));
    let name = b"first-use";
    let mut payload = vec![name.len() as u8];
    payload.extend_from_slice(name);
    payload.extend_from_slice(mark.as_bytes());
    let mut out = code.to_vec();
    out.push(0);
    let mut len = payload.len();
    loop {
        let byte = (len & 0x7f) as u8;
        len >>= 7;
        if len == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out.extend_from_slice(&payload);
    out
}

/// A bundled plugin as the app comes with it, its code marked: its name, id, code and file.
struct Fresh {
    name: &'static str,
    id: String,
    code: Vec<u8>,
    file: Vec<u8>,
    /// Whether it lists brush engines (it opens the brush engine door as it starts).
    engines: bool,
}

fn fresh(name: &'static str) -> Fresh {
    let bytes = BUNDLED.iter().find(|(n, _)| *n == name).unwrap().1;
    let package = read_package(bytes).unwrap();
    let mut zip = ZipWriter::new(0);
    zip.file("manifest.json", &package.text);
    let mut code = Vec::new();
    for (path, data) in &package.files {
        if path == "plugin.wasm" {
            code = marked(data);
            zip.file(path, &code);
        } else {
            zip.file(path, data);
        }
    }
    let engines = super::card::read(&package.text).is_some_and(|c| !c.engines.is_empty());
    Fresh { name, id: package.manifest.id, code, file: zip.finish(), engines }
}

/// `f`'s time on this thread, and what it gave.
fn held<T>(f: impl FnOnce() -> T) -> (Duration, T) {
    let t = Instant::now();
    let out = f();
    (t.elapsed(), out)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Whether plugin `id` has started, and opened its brush engine door if it lists engines.
fn ready(plugins: &Plugins, p: &Fresh) -> bool {
    plugins.host(&p.id).is_some_and(|h| h.has_started())
        && (!p.engines || plugins.engines.doors_of(&p.id).contains(&"brush_engine"))
}

#[test]
fn the_app_starting_and_each_plugin_turned_on_never_wait_on_their_code() {
    let all: Vec<Fresh> = BUNDLED.iter().map(|(name, _)| fresh(name)).collect();
    let bundled: Vec<(&str, &[u8])> = all.iter().map(|p| (p.name, p.file.as_slice())).collect();
    let dir = store("first-use-start");
    // the first start after the app is installed: each added, off
    let (first, plugins) = held(|| Plugins::kept_in(Some(dir.clone()), &bundled));
    let mut worst = Duration::ZERO;
    let mut lines = vec![format!("the first start (each added) held {:.1} ms", ms(first))];
    // each turned on, nothing compiled yet; how long until it runs (its door open), off the thread
    for p in &all {
        let (on, problem) = held(|| plugins.set_on(p.id.clone(), true));
        assert_eq!(problem, None, "{}", p.name);
        let started = Instant::now() - on;
        assert!(wait_for(Duration::from_secs(120), || ready(&plugins, p)), "{} didn't start", p.name);
        let running = started.elapsed();
        lines.push(format!(
            "{}: turned on in {:.1} ms; running{} {:.0} ms after",
            p.name,
            ms(on),
            if p.engines { ", its door open," } else { "" },
            ms(running)
        ));
        worst = worst.max(on);
    }
    // a later start, every plugin on, nothing compiled in memory
    plugins.stop_all();
    drop(plugins);
    for p in &all {
        runtime::forget_compiled(&p.code);
    }
    let (later, again) = held(|| Plugins::kept_in(Some(dir.clone()), &bundled));
    let started = Instant::now() - later;
    assert!(wait_for(Duration::from_secs(120), || all.iter().all(|p| ready(&again, p))), "they didn't all start");
    lines.push(format!(
        "a later start, every plugin on, held {:.1} ms; all running {:.0} ms after",
        ms(later),
        ms(started.elapsed())
    ));
    println!("on the {:?}:\n  {}", runtime::preferred(), lines.join("\n  "));
    again.stop_all();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(worst <= MOST_HELD, "a turn on held the thread {worst:?}");
    // the start reads and checks the plugins' files on this thread (a debug build's pace here),
    // compiling none of them: compiling the app's own takes seconds
    for (what, took) in [("the first start", first), ("a later start", later)] {
        assert!(took <= MOST_START, "{what} held the thread {took:?}");
    }
}

/// Brush `name` of the library, which an engine made: chosen as the library chooses it (its
/// collection shown, then the brush picked), with its preview drawn. Its binding, and the time each
/// held the thread.
fn choose(session: &Session, name: &str) -> (Binding, Duration, Duration) {
    let (c, i, binding) = {
        let st = session.shared.state.lock();
        st.editor
            .library()
            .collections
            .iter()
            .enumerate()
            .find_map(|(c, col)| {
                col.brushes
                    .iter()
                    .enumerate()
                    .find_map(|(i, b)| (b.name == name).then(|| Binding::of(b).map(|bd| (c, i, bd))).flatten())
            })
            .expect("a brush an engine made")
    };
    session.shared.state.lock().editor.pick_tool(Tool::Brush);
    let (picked, _) = held(|| {
        session.show_brush_collection(c as u32);
        session.pick_brush(i as u32);
    });
    let (preview, _) = held(|| session.brush_preview(c as u32, i as u32, 240, 80));
    (binding, picked, preview)
}

/// A stroke across the canvas, a sample per call as the pen gives them: the longest a call held
/// the thread.
fn stroke(session: &Session, y: f32) -> Duration {
    let points: Vec<Vec2> = {
        let mut st = session.shared.state.lock();
        let e = &mut st.editor;
        e.set_brush_strength(1.0);
        assert!(e.add_drawing_layer() || e.current_drawing().is_none());
        let to = e.view().to_screen();
        (20..=180).map(|x| to.apply(Vec2::new(x as f32, y))).collect()
    };
    let (first, rest) = points.split_first().unwrap();
    let (mut longest, begun) = held(|| session.shared.state.lock().editor.stroke_begin(*first, 1.0));
    assert!(begun);
    for p in rest {
        longest = longest.max(held(|| session.shared.state.lock().editor.stroke_to(*p, 1.0)).0);
    }
    longest.max(held(|| session.shared.state.lock().editor.stroke_end()).0)
}

#[test]
fn a_brush_engine_brush_chosen_and_drawn_at_once_never_waits_on_its_code() {
    let p = fresh("brush-engine");
    let dir = store("first-use-stroke");
    let plugins = Plugins::kept_in(Some(dir.clone()), &[(p.name, &p.file)]);
    let session = Session::with_canvas(200, 120, 24);
    session.use_plugins(Arc::clone(&plugins));
    // its brushes in the library first: the plugin on, a set imported through it, the plugin off
    assert_eq!(plugins.set_on(p.id.clone(), true), None);
    assert!(wait_for(Duration::from_secs(120), || ready(&plugins, &p)), "its door opened");
    assert!(session.import_brushes(PIXEL.to_vec(), "Pixel.brushset".into()).is_ok());
    let host = plugins.host(&p.id).unwrap();
    assert_eq!(plugins.set_on(p.id.clone(), false), None);
    assert!(wait_for(Duration::from_secs(20), || host.has_ended()));
    // as at the first start after the app is installed: its code compiled nowhere, no look kept
    runtime::forget_compiled(&p.code);
    let _ = std::fs::remove_dir_all(dir.join(&p.id).join("looks"));
    let (on, _) = held(|| plugins.set_on(p.id.clone(), true));
    let started = Instant::now() - on;
    // at once, while its code compiles: the brush chosen and drawn with
    let (binding, picked, preview) = choose(&session, "Pixel");
    let early = stroke(&session, 30.0);
    let compiling = !ready(&plugins, &p);
    // its door open: the first strokes and previews by it, its look made aside first
    assert!(wait_for(Duration::from_secs(120), || ready(&plugins, &p)), "its door opened again");
    let open = started.elapsed();
    let (_, picked_open, preview_open) = choose(&session, "Pixel");
    let opened = stroke(&session, 60.0);
    assert!(wait_for(Duration::from_secs(60), || plugins.engines.look_settled(&binding)), "its look");
    let (_, picked_look, preview_look) = choose(&session, "Pixel");
    let by_it = stroke(&session, 90.0);
    println!(
        "on the {:?}: turned on in {:.1} ms; at once{}: chosen in {:.1} ms, its preview {:.1} ms, a stroke's \
         longest call {:.1} ms; its door open {:.0} ms after: chosen {:.1} ms, preview {:.1} ms, stroke {:.1} ms; \
         its look made: chosen {:.1} ms, preview {:.1} ms, stroke {:.1} ms",
        runtime::preferred(),
        ms(on),
        if compiling { " (still compiling)" } else { " (started already)" },
        ms(picked),
        ms(preview),
        ms(early),
        ms(open),
        ms(picked_open),
        ms(preview_open),
        ms(opened),
        ms(picked_look),
        ms(preview_look),
        ms(by_it),
    );
    plugins.stop_all();
    let _ = std::fs::remove_dir_all(&dir);
    let mut steps = vec![
        ("turned on", on),
        ("chosen", picked),
        ("its preview", preview),
        ("a stroke", early),
        ("chosen, its door open", picked_open),
        ("its preview, its door open", preview_open),
        ("a stroke, its door open", opened),
        ("chosen, its look made", picked_look),
        ("a stroke by it", by_it),
    ];
    // a preview the engine draws is a whole stroke of its code at once on this thread: quick where
    // the code is compiled; on the interpreter (where no compiler is) it is the interpreter's pace,
    // nothing compiled
    if runtime::preferred() == EngineKind::Compiler {
        steps.push(("its preview, its look made", preview_look));
    }
    for (what, took) in steps {
        assert!(took <= MOST_HELD, "{what} held the thread {took:?}");
    }
}

#[test]
fn the_projects_screen_opened_as_the_storage_folder_starts_never_waits_on_its_code() {
    let p = fresh("storage-folder");
    let dir = store("first-use-gallery");
    let plugins = Plugins::kept_in(Some(dir.clone()), &[(p.name, &p.file)]);
    let (on, _) = held(|| plugins.set_on(p.id.clone(), true));
    let started = Instant::now() - on;
    // the projects screen opened at once, while its code compiles, then once it runs
    let (early, _) = held(|| plugins.gallery_opened());
    assert!(wait_for(Duration::from_secs(120), || ready(&plugins, &p)), "it started");
    let running = started.elapsed();
    let (later, _) = held(|| plugins.gallery_opened());
    // the app started again with it on, nothing compiled in memory: the screen opened at once
    plugins.stop_all();
    drop(plugins);
    runtime::forget_compiled(&p.code);
    let (start, again) = held(|| Plugins::kept_in(Some(dir.clone()), &[(p.name, &p.file)]));
    let (first, _) = held(|| again.gallery_opened());
    assert!(wait_for(Duration::from_secs(120), || ready(&again, &p)), "it started again");
    println!(
        "on the {:?}: turned on in {:.1} ms, the screen opened {:.1} ms, running {:.0} ms after, the screen \
         opened then {:.1} ms; the app started with it on {:.1} ms, the screen opened at once {:.1} ms",
        runtime::preferred(),
        ms(on),
        ms(early),
        ms(running),
        ms(later),
        ms(start),
        ms(first),
    );
    again.stop_all();
    let _ = std::fs::remove_dir_all(&dir);
    for (what, took) in [
        ("turned on", on),
        ("opened while it compiled", early),
        ("opened", later),
        ("the app's start", start),
        ("opened at the start", first),
    ] {
        assert!(took <= MOST_HELD, "{what} held the thread {took:?}");
    }
}

/// One brush of [`PIXEL`] as a brush file of its own (`.brush`): its folder's files at the top.
fn one_brush() -> Vec<u8> {
    let set = ZipReader::new(PIXEL).unwrap();
    let names: Vec<String> = set.names().map(str::to_owned).collect();
    let folder = names.iter().find_map(|n| n.strip_suffix("/Brush.archive")).unwrap().to_owned();
    let mut zip = ZipWriter::new(0);
    for name in &names {
        if let Some(inside) = name.strip_prefix(&format!("{folder}/")) {
            zip.file(inside, &set.read(name).unwrap());
        }
    }
    zip.finish()
}

#[test]
fn a_brush_file_imported_never_waits_on_its_engine_being_compiled() {
    let p = fresh("brush-engine");
    let dir = store("first-use-import");
    let plugins = Plugins::kept_in(Some(dir.clone()), &[(p.name, &p.file)]);
    let session = Session::with_canvas(200, 120, 24);
    session.use_plugins(Arc::clone(&plugins));
    // the first start after the app is installed: the plugin turned on, a brush file imported as soon
    // as its door is open (its copy compiled aside, on the plugin's own thread)
    assert_eq!(plugins.set_on(p.id.clone(), true), None);
    assert!(wait_for(Duration::from_secs(120), || ready(&plugins, &p)), "its door opened");
    let brush = one_brush();
    let (first_use, done) = held(|| session.import_brushes(brush.clone(), "Pixel.brush".into()));
    assert!(done.is_ok());
    // its code forgotten as compiled, as if it were let go of: the import runs on the interpreter
    // meanwhile, nothing compiled on this thread
    runtime::forget_compiled(&p.code);
    let (forgotten, done) = held(|| session.import_brushes(brush.clone(), "Pixel.brush".into()));
    assert!(done.is_ok());
    // what the engine made of each: the brushes it binds in each collection the files came in as
    let made: Vec<Vec<String>> = {
        let st = session.shared.state.lock();
        st.editor
            .library()
            .collections
            .iter()
            .map(|c| c.brushes.iter().filter_map(Binding::of).map(|b| b.data).collect::<Vec<_>>())
            .filter(|data| !data.is_empty())
            .collect()
    };
    let (first, again) = match made.as_slice() {
        [.., first, again] => (first.clone(), again.clone()),
        _ => panic!("two collections the engine made brushes in: {made:?}"),
    };
    println!(
        "on the {:?}: a brush file ({} KB) imported in {:.1} ms as soon as its engine was on, {:.1} ms with its \
         code forgotten as compiled; {} and {} brushes drawn by the engine",
        runtime::preferred(),
        brush.len() / 1024,
        ms(first_use),
        ms(forgotten),
        first.len(),
        again.len(),
    );
    plugins.stop_all();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!first.is_empty(), "the import went through the engine");
    assert_eq!(first, again, "the engine made the same brush, compiled or not");
    // an import is the engine's code run on this thread: quick where it is compiled; on the
    // interpreter, at the interpreter's pace
    if runtime::preferred() == EngineKind::Compiler {
        assert!(first_use <= MOST_HELD, "an import held the thread {first_use:?}");
    }
    // forgotten, never compiled here: at most the interpreter's pace for one brush
    assert!(forgotten <= Duration::from_secs(1), "an import with its code forgotten held the thread {forgotten:?}");
}

#[test]
fn a_copy_for_one_piece_of_work_never_compiles_on_the_thread_asking_for_it() {
    let p = fresh("brush-engine");
    let code: Arc<[u8]> = Arc::from(p.code.as_slice());
    let engine = craft_plugin_host::doors::engine();
    let (took, now) = held(|| super::engines::engine_now(&code));
    println!("on the {:?}: a copy's engine chosen in {:.2} ms, {:?}", engine.kind(), ms(took), now.kind());
    assert!(took <= MOST_HELD, "{took:?}");
    // on the compiler: the interpreter meanwhile, the code compiled aside, the compiler after
    assert_eq!(now.kind(), EngineKind::Interpreter);
    if engine.kind() == EngineKind::Compiler {
        let compiled = wait_for(Duration::from_secs(120), || runtime::Module::ready(&engine, &code));
        assert!(compiled, "compiled aside");
        assert_eq!(super::engines::engine_now(&code).kind(), EngineKind::Compiler);
    }
}
