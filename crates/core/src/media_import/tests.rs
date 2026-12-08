use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use super::*;
use crate::editor::LibraryTab;
use crate::sound_api::SoundSamples;
use crate::video::{VideoFacts, VideoPicture};
use tooncraft_engine::audio::{to_i16, wav};

/// Movies (any name with "movie" in it) of 320 × 180 at 30 fps, two seconds with sound, 4100 wide
/// when "big" is in the name; every file's sound a second of 48 kHz mono. While `hold` is set,
/// reading what a file is waits.
#[derive(Default)]
struct Fake {
    hold: AtomicBool,
}

impl VideoDecoder for Fake {
    fn probe(&self, path: String) -> Option<VideoFacts> {
        while self.hold.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(2));
        }
        if !path.contains("movie") {
            return None;
        }
        let width = if path.contains("big") { 4100 } else { 320 };
        Some(VideoFacts { width, height: 180, fps: 30.0, duration: 2.0, has_sound: true })
    }

    fn picture(&self, _path: String, _seconds: f64) -> Option<VideoPicture> {
        None
    }

    fn sound(&self, _path: String) -> Option<SoundSamples> {
        let level = to_i16(0.25).to_le_bytes();
        Some(SoundSamples { rate: 48_000, channels: 1, samples: level.repeat(48_000) })
    }

    fn close(&self, _path: String) {}
}

/// A folder of files for one test, made empty.
fn folder(test: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("tooncraft-import-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn file(dir: &std::path::Path, name: &str, bytes: &[u8]) -> ImportPath {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    ImportPath { name: name.to_owned(), path: path.to_string_lossy().into_owned() }
}

fn png() -> Vec<u8> {
    tooncraft_engine::projfile::png::encode(2, 2, &[255, 0, 0, 255].repeat(4)).unwrap()
}

/// Half a second of 22.05 kHz mono as a WAV file.
fn wav_file() -> Vec<u8> {
    wav::encode(&Pcm::new(22_050, 1, vec![to_i16(0.5); 11_025]))
}

fn session(decoder: Arc<Fake>) -> Arc<Session> {
    let s = Session::new();
    let dir = std::env::temp_dir().join(format!("tooncraft-import-decoded-{}", std::process::id()));
    s.set_video_decoder(decoder, dir.to_string_lossy().into_owned());
    s
}

/// What the import did, waited for (five seconds at most).
fn done(s: &Session) -> ImportReport {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(r) = s.import_done() {
            return r;
        }
        assert!(Instant::now() < until, "the import didn't end");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn row_names(s: &Session) -> Vec<String> {
    s.edit(|e| e.clip().unwrap().layers.iter().map(|r| r.name.clone()).collect())
}

#[test]
fn several_files_from_the_library_stay_in_its_open_folder() {
    let s = session(Arc::new(Fake::default()));
    s.open_clip_library();
    let shelf = s.add_library_folder().unwrap();
    assert!(!s.library_tap(shelf));
    let dir = folder("library");
    let files = vec![
        file(&dir, "beach movie.mov", b"movie bytes"),
        file(&dir, "Clap.wav", &wav_file()),
        file(&dir, "Song.mp3", b"ID3 not really"),
        file(&dir, "Rock.png", &png()),
        file(&dir, "notes.txt", b"words"),
        file(&dir, "big movie.mp4", b"movie"),
    ];
    assert!(s.start_import(ImportFor::Library, files));
    let report = done(&s);
    assert_eq!((report.clips, report.videos, report.sounds, report.others), (1, 1, 2, 0));
    // one alert: the first file that wasn't taken; the Library stays open
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert!(report.failed[0].starts_with("notes.txt: "));
    assert!(!report.close_library);
    // nothing put into the open clip
    assert_eq!(row_names(&s), ["Layer 1"]);
    s.edit(|e| {
        // the movie as given, its facts, its clip
        let v = &e.project.videos[0];
        assert_eq!((v.name.as_str(), v.width, v.height, v.frames(), v.bytes.len()), ("beach movie", 320, 180, 60, 11));
        let clip = e.project.video_clip_of(v.id).unwrap();
        // the sounds kept at 44.1 kHz: half a second and a second
        let kept: Vec<(&str, usize)> =
            e.library_sounds().map(|x| (x.name.as_str(), x.pcm.as_ref().map_or(0, |p| p.frames()))).collect();
        assert_eq!(kept, [("Clap", 22_050), ("Song", 44_100)]);
        // in the open folder: the picture's clip, the video's clip and both sounds (the video
        // itself at the top of Videos); the tab as it was
        let held = e.project.folder_items(Some(shelf));
        assert_eq!(held.len(), 4, "{held:?}");
        assert!(held.contains(&tooncraft_engine::folders::FolderItem::Clip(clip)));
        assert_eq!(e.clip_library().tab, LibraryTab::AnimationClips);
        // the picture's clip as Add Layer › Image makes it: its row "Image", its paper hidden
        let rock = e.project.symbols.iter().find(|x| x.clip.name == "Rock").unwrap();
        assert_eq!((rock.clip.layers[0].name.as_str(), rock.clip.background_visible), ("Image", false));
        // one undo step takes it all away
        assert!(e.undo());
        assert!(e.project.videos.is_empty() && e.library_sounds().next().is_none() && e.project.symbols.is_empty());
    });
}

#[test]
fn one_file_from_the_library_goes_into_the_open_clip_too_and_the_library_closes() {
    let s = session(Arc::new(Fake::default()));
    let dir = folder("one");
    s.open_clip_library();
    // a movie: its clip as a symbol row named after it
    assert!(s.start_import(ImportFor::Library, vec![file(&dir, "walk movie.mov", b"movie")]));
    let report = done(&s);
    assert_eq!((report.videos, report.close_library), (1, true));
    assert_eq!(row_names(&s), ["walk movie", "Layer 1"]);
    // undone: the row goes, the video and its clip stay
    assert!(s.edit(|e| e.undo()));
    assert_eq!(row_names(&s), ["Layer 1"]);
    assert!(s.edit(|e| e.project.videos.len() == 1 && e.project.symbols.len() == 1));
    // a sound: a new sound row at the top, a second long (24 frames)
    assert!(s.start_import(ImportFor::Library, vec![file(&dir, "Theme.m4a", b"....ftypM4A ")]));
    assert_eq!(done(&s).sounds, 1);
    let (name, length) = s.edit(|e| {
        let row = &e.clip().unwrap().layers[0];
        (row.name.clone(), row.drawings[0].length)
    });
    assert_eq!((name.as_str(), length), ("Theme", 24));
    // a picture: as Add Layer › Image puts it (a symbol row "Rock")
    assert!(s.start_import(ImportFor::Library, vec![file(&dir, "Rock.png", &png())]));
    assert!(done(&s).close_library);
    assert_eq!(row_names(&s)[0], "Rock");
    // a see-through one goes in whole: one red pixel in a clear 4 × 4 corner keeps its place
    let mut dot = [0u8; 4 * 16];
    dot[..4].copy_from_slice(&[255, 0, 0, 255]);
    let dot = tooncraft_engine::projfile::png::encode(4, 4, &dot).unwrap();
    s.open_clip_library();
    assert!(s.start_import(ImportFor::Library, vec![file(&dir, "Dot.png", &dot)]));
    assert!(done(&s).close_library);
    let pivot = s.edit(|e| e.clip().unwrap().layers[0].drawings[0].layers[0].transform.pivot);
    assert_eq!(pivot, Some(tooncraft_engine::geom::Vec2::new(2.0, 2.0)));
    // one that can't be taken: told, the Library stays
    assert!(s.start_import(ImportFor::Library, vec![file(&dir, "notes.txt", b"x")]));
    let report = done(&s);
    assert_eq!((report.failed.len(), report.close_library), (1, false));
}

#[test]
fn the_sheet_shows_at_once_with_each_files_title_and_cancel_keeps_what_was_read() {
    let fake = Arc::new(Fake::default());
    let s = session(fake.clone());
    let dir = folder("cancel");
    fake.hold.store(true, Ordering::SeqCst);
    let files = vec![file(&dir, "Rock.png", &png()), file(&dir, "walk movie.mov", b"movie")];
    assert!(s.start_import(ImportFor::Library, files));
    // a second import waits for the first
    assert!(!s.start_import(ImportFor::Library, Vec::new()));
    // at once, with Cancel; the picture read (half the bar), the movie being looked at: "Importing"
    assert!(s.progress_sheet().unwrap().cancellable);
    // the bar reaches half once the picture's bytes are in, still "Importing Image" while it is
    // decoded; "Importing" once the picture is done
    let until = Instant::now() + Duration::from_secs(5);
    let reading = |p: &ProgressSheet| p.fraction < 0.5 || p.title == IMPORTING_IMAGE;
    while s.progress_sheet().is_some_and(|p| reading(&p)) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(2));
    }
    let sheet = s.progress_sheet().unwrap();
    assert_eq!((sheet.title.as_str(), sheet.fraction), ("Importing", 0.5));
    s.cancel_import();
    fake.hold.store(false, Ordering::SeqCst);
    // the picture read before Cancel goes in; the movie doesn't; nothing is told
    let report = done(&s);
    assert_eq!((report.clips, report.videos, report.failed.len(), report.close_library), (1, 0, 0, false));
    assert!(!s.importing() && s.progress_sheet().is_none());
    assert!(s.edit(|e| e.project.videos.is_empty() && e.project.symbols.len() == 1));
    // Add Layer › Video: "Importing Video Clip" from the start
    fake.hold.store(true, Ordering::SeqCst);
    assert!(s.start_import(ImportFor::Video, vec![file(&dir, "run movie.mov", b"movie")]));
    assert_eq!(s.progress_sheet().unwrap().title, "Importing Video Clip");
    fake.hold.store(false, Ordering::SeqCst);
    assert_eq!(done(&s).videos, 1);
}

#[test]
fn the_bar_moves_over_the_files_and_through_a_long_one() {
    let job = Job::new(ImportFor::Library, 4);
    let dir = folder("bar");
    // three blocks and a half, read from a quarter of the bar over half of it
    let long = file(&dir, "long.bin", &vec![7u8; BLOCK * 7 / 2]);
    let bytes = read_file(&job, &long.path, 0.25, 0.5).unwrap();
    assert_eq!(bytes.len(), BLOCK * 7 / 2);
    assert_eq!(*job.progress.lock(), 0.75);
    // four pictures: the first's share a quarter, all of them the whole bar; a picture's title
    let files: Vec<ImportPath> = (0..4).map(|i| file(&dir, &format!("p{i}.png"), &png())).collect();
    assert!(take(&job, None, ImportFor::Library, &files[0], (0.0, 0.25)).is_ok());
    assert_eq!((*job.progress.lock(), *job.title.lock()), (0.25, IMPORTING_IMAGE));
    let g = gather(&job, None, ImportFor::Library, &files);
    assert_eq!((g.taken.len(), g.failed), (4, None));
    assert_eq!((*job.progress.lock(), *job.title.lock()), (1.0, IMPORTING));
    // called off: the file isn't read, nothing told
    job.cancelled.store(true, Ordering::SeqCst);
    assert_eq!(read_file(&job, &long.path, 0.0, 1.0), Err(String::new()));
    let g = gather(&job, None, ImportFor::Library, &files);
    assert!(g.taken.is_empty() && g.failed.is_none());
}

#[test]
fn add_layer_video_and_add_audio_go_through_the_sheet_too() {
    let s = session(Arc::new(Fake::default()));
    let dir = folder("layers");
    assert!(s.start_import(ImportFor::Video, vec![file(&dir, "walk movie.mov", b"movie")]));
    let report = done(&s);
    assert_eq!((report.videos, report.failed.len(), report.close_library), (1, 0, false));
    assert_eq!(row_names(&s)[0], "walk movie");
    assert!(s.start_import(ImportFor::Audio, vec![file(&dir, "Theme.m4a", b"....ftypM4A ")]));
    assert_eq!(done(&s).sounds, 1);
    assert_eq!(row_names(&s)[0], "Theme");
    // a file that isn't a movie: told
    assert!(s.start_import(ImportFor::Video, vec![file(&dir, "notes.mov", b"x")]));
    let report = done(&s);
    assert_eq!(report.failed, ["notes.mov: The file isn't a video that can be imported, or it is damaged."]);
}

/// A PSD 1920 x 1080 holding a red block (layer "Red") over its paper.
fn psd_file() -> Vec<u8> {
    use tooncraft_engine::export::psd::{PsdFile, PsdKind, PsdLayer, PsdTimeline, psd_file};
    let mut red = tooncraft_engine::raster::Raster::new(1920, 1080);
    red.paste(10, 10, 4, 4, &[255, 0, 0, 255].repeat(16));
    let layer = |name, kind| PsdLayer {
        name,
        kind,
        opacity: 1.0,
        visible: true,
        blend: Some(tooncraft_engine::brush::BlendMode::Normal),
        clipped: false,
        alpha_locked: false,
        timing: None,
    };
    let layers = [layer("Red", PsdKind::Pixels(&red)), layer("Background", PsdKind::Solid([255; 3]))];
    psd_file(&PsdFile {
        width: 1920,
        height: 1080,
        app: "Test",
        layers: &layers,
        composite: None,
        timeline: PsdTimeline::Still,
        linked: &[],
    })
}

#[test]
fn a_psd_from_the_library_goes_into_the_open_clip_as_one_undo_step() {
    let s = session(Arc::new(Fake::default()));
    s.open_clip_library();
    let dir = folder("psd");
    let before = row_names(&s);
    assert!(s.start_import(ImportFor::Library, vec![file(&dir, "Poster.psd", &psd_file())]));
    let report = done(&s);
    assert_eq!((report.clips, report.failed.len(), report.notes.len()), (1, 0, 0));
    assert!(report.close_library);
    // the selected row has a drawing at frame 1: a new row at the top, one frame long, holding the
    // file's layers, selected
    let mut rows = vec!["Layer 2".to_owned()];
    rows.extend(before.iter().cloned());
    assert_eq!(row_names(&s), rows);
    let (span, layers, selected): ((u32, u32), Vec<String>, usize) = s.edit(|e| {
        let d = &e.clip().unwrap().layers[0].drawings[0];
        ((d.start, d.length), d.layers.iter().map(|l| l.name.clone()).collect(), e.selected_layer())
    });
    assert_eq!(
        (span, layers.as_slice(), selected),
        ((1, 1), ["Red".to_owned(), "Background".to_owned()].as_slice(), 0)
    );
    // one undo step takes it all away
    s.undo();
    assert_eq!(row_names(&s), before);
    // a file that isn't one the app reads: told why
    assert!(s.start_import(ImportFor::Library, vec![file(&dir, "Bad.psd", b"8BPS\0\x01 not really")]));
    let report = done(&s);
    assert_eq!(report.failed, ["Bad.psd: the file is damaged, or isn't a PSD the app reads"]);
    assert!(crate::library_import::library_import_endings(false).contains(&"psd".to_owned()));
}

#[test]
fn a_project_file_comes_into_the_open_project_whole_and_the_library_stays_open() {
    let s = session(Arc::new(Fake::default()));
    let dir = folder("project");
    // a project of the open one's size and rate: a scene with a row, a clip in a folder
    let (w, h, fps) = s.edit(|e| (e.project.width, e.project.height, e.project.scenes[0].fps));
    let mut src = tooncraft_engine::project::Project::new("Other", w, h, fps);
    src.scenes[0].layers[0].name = "Theirs".to_owned();
    let clip = src.new_clip("Walk", (w, h), fps);
    let f = src.new_folder("Moves", None, 1);
    src.move_to_folder(&[tooncraft_engine::folders::FolderItem::Clip(clip)], Some(f), 1);
    let bytes = tooncraft_engine::projfile::write(&src, &Default::default(), 0).unwrap();
    s.open_clip_library();
    let scenes = s.edit(|e| e.project.scenes.len());
    assert!(s.start_import(ImportFor::Library, vec![file(&dir, "Other.tsproj", &bytes)]));
    let report = done(&s);
    assert_eq!((report.clips, report.close_library), (2, false), "{:?}", report.failed);
    assert!(report.failed.is_empty());
    s.edit(|e| {
        // its scene after ours, its clip and folder; nothing in the open scene
        assert_eq!(e.project.scenes.len(), scenes + 1);
        assert_eq!(e.project.scenes.last().unwrap().layers[0].name, "Theirs");
        assert!(e.project.symbols.iter().any(|s| s.clip.name == "Walk"));
        assert!(e.project.folders.iter().any(|f| f.name == "Moves"));
        // and saved: read back the same
        let saved = tooncraft_engine::projfile::write(&e.project, &Default::default(), 0).unwrap();
        let back = tooncraft_engine::projfile::read(&saved).unwrap().project;
        assert_eq!(back.scenes.len(), scenes + 1);
        assert_eq!(back.scenes.last().unwrap().layers[0].name, "Theirs");
        let walk = back.symbols.iter().find(|s| s.clip.name == "Walk").unwrap().clip.id;
        let moves = back.folders.iter().find(|f| f.name == "Moves").unwrap();
        assert_eq!(moves.children, [tooncraft_engine::folders::FolderItem::Clip(walk)]);
    });
    assert_eq!(row_names(&s), ["Layer 1"]);
    // one undo takes it all out
    assert!(s.edit(|e| e.undo()));
    assert_eq!(s.edit(|e| e.project.scenes.len()), scenes);
    assert!(s.edit(|e| e.project.folders.is_empty()));
    // a damaged file: told, nothing taken
    assert!(s.start_import(ImportFor::Library, vec![file(&dir, "Broken.tsproj", &bytes[..bytes.len() / 2])]));
    let report = done(&s);
    assert_eq!(report.clips, 0);
    assert!(report.failed[0].contains(crate::library_import::UNREADABLE_PROJECT), "{:?}", report.failed);
}

#[test]
fn svg_files_from_the_library_and_add_layer_image_go_into_the_open_clips_drawing() {
    let s = session(Arc::new(Fake::default()));
    s.open_clip_library();
    let dir = folder("svg");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><circle id="dot" cx="10" cy="10" r="5" fill="#ff0000"/></svg>"##;
    let before = row_names(&s);
    let layers = |s: &Session| s.edit(|e| e.drawing_layers().into_iter().map(|l| l.name).collect::<Vec<_>>());
    assert_eq!(layers(&s), ["Layer 1"]);
    assert!(s.start_import(ImportFor::Library, vec![file(&dir, "Dot.svg", svg)]));
    let report = done(&s);
    assert_eq!((report.clips, report.failed.len()), (1, 0));
    assert!(report.close_library);
    // the selected row's drawing: the file's group on top (folded: the panel lists it alone)
    assert_eq!(row_names(&s), before);
    assert_eq!(layers(&s), ["Dot", "Layer 1"]);
    s.undo();
    assert_eq!(layers(&s), ["Layer 1"]);
    // one that can't be read: told why
    assert!(s.start_import(ImportFor::Library, vec![file(&dir, "Bad.svg", b"<svg")]));
    let report = done(&s);
    assert_eq!(report.failed, [format!("Bad.svg: {}", crate::editor::svg_import::UNREADABLE_SVG)]);
    // Add Layer › Image takes one too, by its ending or what it starts with
    assert!(s.import_image("Dot.svg".to_owned(), svg.to_vec()));
    assert!(s.import_image("drawing".to_owned(), svg.to_vec()));
    assert_eq!(layers(&s), ["drawing", "Dot", "Layer 1"]);
    assert!(!s.import_image("Bad.svg".to_owned(), b"<svg".to_vec()));
    // the pickers offer them
    assert!(crate::library_import::library_import_endings(false).contains(&"svg".to_owned()));
    assert!(crate::library_import::picture_import_endings().contains(&"svg".to_owned()));
    // an image sequence of SVG files: a frame each
    assert!(s.start_import(ImportFor::ImageSequence, vec![file(&dir, "a1.svg", svg), file(&dir, "a2.svg", svg)]));
    let report = done(&s);
    assert_eq!(report.clips, 2);
    assert_eq!(row_names(&s)[0], "Image Sequence");
}
