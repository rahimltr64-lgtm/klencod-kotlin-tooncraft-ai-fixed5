use std::time::{Duration, Instant};

use tooncraft_engine::easing::Easing;
use tooncraft_engine::export::gif::GifWriter;
use tooncraft_engine::export::image::ImageFormat;
use tooncraft_engine::export::movie::{Container, MovieWriter, VideoCodec};
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::keyframes::{self, KeyValue};
use tooncraft_engine::projfile::EditState;

use super::*;
use crate::export::{self, ExportJobKind, ExportTab};
use crate::{ExportControl, Session};

/// A disc of `colour` (straight, opaque) smoothed over a pixel, as a canvas-sized picture's bytes.
fn disc(w: u32, h: u32, cx: f32, cy: f32, r: f32, colour: [u8; 3]) -> Vec<u8> {
    let mut px = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let a = (r - d + 0.5).clamp(0.0, 1.0);
            let i = ((y * w + x) * 4) as usize;
            for c in 0..3 {
                px[i + c] = (f32::from(colour[c]) * a).round() as u8;
            }
            px[i + 3] = (255.0 * a).round() as u8;
        }
    }
    px
}

/// A small project where everything moves: a sky, a disc drifting across (its layer keyed), and
/// a pulsing symbol turning (its clip four drawings of three frames, its layer keyed); 12 frames.
fn moving_project() -> Project {
    // (a size movies are made at as it is)
    let (w, h) = (128u32, 72u32);
    let mut p = Project::new("Moving", w, h, 24);
    let mut scene = p.scenes.remove(0);
    let mut sky = p.new_animation_layer("Sky");
    let mut d = p.new_drawing(1, 12);
    let gradient: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 2) as u8, 120, (i / w * 4) as u8, 255]).collect();
    d.layers[0].pixels.paste(0, 0, w, h, &gradient);
    sky.drawings = vec![d];
    let mut drift = p.new_animation_layer("Drift");
    let mut d = p.new_drawing(1, 12);
    d.layers[0].pixels.paste(0, 0, w, h, &disc(w, h, 18.0, 26.0, 11.0, [250, 90, 40]));
    let keys = d.layers[0].keyframes.channel_mut(keyframes::POSITION, keyframes::POINT).unwrap();
    for (f, x) in [(0, 0.0), (11, 83.5)] {
        let at = Vec2::new(x, f as f32 * 0.7);
        keys.set(f, KeyValue::Point { at, inward: Vec2::ZERO, outward: Vec2::ZERO }, &Easing::default());
    }
    drift.drawings = vec![d];
    let mut sun = p.new_animation_layer("Sun");
    let d = p.new_drawing(1, 12);
    sun.drawings = vec![d];
    scene.layers = vec![drift, sun, sky];
    p.symbol_from_drawing(&mut scene, (w, h), 1, 0).unwrap();
    let clip = p.symbols[0].clip.id;
    let poses: Vec<_> = (0..4u32)
        .map(|i| {
            let mut d = p.new_drawing(1 + i * 3, 3);
            d.layers[0].pixels.paste(0, 0, w, h, &disc(w, h, 92.0, 40.0, 8.0 + i as f32 * 2.5, [255, 210, 60]));
            d
        })
        .collect();
    p.symbol_mut(clip).unwrap().clip.layers[0].drawings = poses;
    let turn = &mut scene.layers[1].drawings[0].layers[0];
    turn.transform = tooncraft_engine::transform::Transform::still_at(Vec2::new(80.0, 36.0));
    let keys = turn.keyframes.channel_mut(keyframes::ROTATION, keyframes::FLOAT).unwrap();
    keys.set(0, KeyValue::Float(0.0), &Easing::default());
    keys.set(11, KeyValue::Float(1.3), &Easing::default());
    p.scenes.push(scene);
    p
}

/// The project as a file, open in a session, and as the job reads it.
fn opened() -> (std::sync::Arc<Session>, Project) {
    let bytes = tooncraft_engine::projfile::write(&moving_project(), &EditState::default(), 0).unwrap();
    let s = Session::new();
    s.open_project_file(bytes.clone()).unwrap();
    (s, tooncraft_engine::projfile::read(&bytes).unwrap().project)
}

fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("tooncraft-ahead-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Frame `frame` drawn one at a time, as the export draws it (High smoothing, the default).
fn drawn(p: &Project, frame: u32) -> Vec<u8> {
    let aa = Antialiasing { passes: 17, always: false };
    export::draw(p, At { scene: 0, frame }, p.width, p.height, Resampling::Standard, aa)
}

fn start(s: &Session, tab: ExportTab, dir: &std::path::Path) -> crate::ExportJobInfo {
    s.export_open();
    s.set_export_tab(tab);
    s.export_start(dir.to_string_lossy().into_owned()).unwrap()
}

#[test]
fn a_movies_frames_made_ahead_are_the_frames_drawn_one_at_a_time() {
    let (s, p) = opened();
    let dir = folder("movie");
    let info = start(&s, ExportTab::Video, &dir);
    assert_eq!((info.kind, info.steps), (ExportJobKind::Video, 12));
    for i in 0..12u32 {
        let want = yuv::nv12(&drawn(&p, i + 1), p.width, p.height);
        assert!(s.export_video_frame(i, true).unwrap() == want, "frame {i}");
    }
    s.export_cancel();
    // I420, and frames asked out of turn (drawn by the job itself), alike
    start(&s, ExportTab::Video, &dir);
    for i in [0u32, 5, 6, 2, 11] {
        let want = yuv::i420(&drawn(&p, i + 1), p.width, p.height);
        assert!(s.export_video_frame(i, false).unwrap() == want, "frame {i}");
    }
    s.export_cancel();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Smoothed on a GPU (skipped where there is none), a movie's frames are within a level of those
/// the processor smooths (their colours' planes alike within a level), every frame with something
/// moved smoothed there.
#[test]
fn a_movies_frames_smoothed_on_the_gpu_are_within_a_level_of_the_processors() {
    let Ok(gpu) = tooncraft_gpu::Gpu::headless() else { return };
    let (s, p) = opened();
    s.set_export_gpu(&gpu.device, &gpu.queue);
    let dir = folder("movie-gpu");
    let info = start(&s, ExportTab::Video, &dir);
    assert_eq!(info.steps, 12);
    let (w, h) = (p.width, p.height);
    let aa = Antialiasing { passes: 17, always: false };
    let mut most = 0;
    let mut moved = 0;
    for i in 0..12u32 {
        let shown = p.with_symbols_at(&p.scenes[0], i + 1, (w, h));
        moved += u64::from(
            render::smoothing_layout(&shown, &p.file, i + 1, (w, h), w, h, Resampling::Standard, 2048, aa).is_some(),
        );
        let want = yuv::nv12(&drawn(&p, i + 1), w, h);
        let got = s.export_video_frame(i, true).unwrap();
        assert_eq!(got.len(), want.len());
        most = got.iter().zip(&want).map(|(a, b)| a.abs_diff(*b)).fold(most, u8::max);
    }
    s.export_cancel();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(most <= 1, "{most} apart");
    assert!(moved >= 10, "{moved} frames moved");
    assert_eq!(s.export_smoothed_on_gpu(), moved);
}

#[test]
fn a_gif_sequences_and_a_prores_movie_made_ahead_are_what_one_frame_at_a_time_makes() {
    let (s, p) = opened();
    let frames: Vec<Vec<u8>> = (1..=12).map(|f| drawn(&p, f)).collect();
    let run = |tab: ExportTab, dir: &std::path::Path| {
        let info = start(&s, tab, dir);
        assert_eq!(info.kind, ExportJobKind::Files);
        while s.export_step().unwrap().done < info.steps {}
        s.export_finish().unwrap()
    };
    // the GIF: the same file
    let dir = folder("gif");
    let made = run(ExportTab::Gif, &dir);
    let mut gif = GifWriter::new(Vec::new(), p.width, p.height, export::ExportPrefs::default().gif_options()).unwrap();
    for f in &frames {
        gif.frame(f, 1.0 / 24.0).unwrap();
    }
    assert!(std::fs::read(&made.path).unwrap() == gif.finish().unwrap());
    let _ = std::fs::remove_dir_all(&dir);
    // a PNG sequence: the same files
    let dir = folder("png");
    let made = run(ExportTab::ImageSequence, &dir);
    for (n, f) in frames.iter().enumerate() {
        let file = std::path::Path::new(&made.path).join(format!("Moving_{:02}.png", n + 1));
        let want = image::encode(ImageFormat::Png, p.width, p.height, f, 1.0).unwrap();
        assert!(std::fs::read(&file).unwrap() == want, "{}", file.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
    // each row's drawings on their own: the same files
    let dir = folder("drawings");
    s.export_open();
    s.export_toggle(ExportControl::OnlyDrawings, true);
    let made = run(ExportTab::ImageSequence, &dir);
    s.export_toggle(ExportControl::OnlyDrawings, false);
    let scene = &p.scenes[0];
    let mut checked = 0;
    for (r, row) in scene.layers.iter().enumerate() {
        for (k, d) in row.drawings.iter().enumerate() {
            let aa = Antialiasing { passes: 17, always: false };
            let px = export::draw_drawing(&p, d, p.width, p.height, Resampling::Standard, aa);
            let want = image::encode(ImageFormat::Png, p.width, p.height, &px, 1.0).unwrap();
            let name = format!("{}_{}.png", row.name, k + 1);
            let file = std::path::Path::new(&made.path).join("Scene 1").join(&row.name).join(name);
            assert!(std::fs::read(&file).unwrap() == want, "{} (row {r})", file.display());
            checked += 1;
        }
    }
    assert_eq!(checked, 3);
    let _ = std::fs::remove_dir_all(&dir);
    // a ProRes movie (with transparency): the same file
    let dir = folder("prores");
    s.export_open();
    s.set_export_tab(ExportTab::Video);
    s.export_choose(ExportControl::FileType, 1);
    s.export_toggle(ExportControl::IncludeTransparency, true);
    let made = run(ExportTab::Video, &dir);
    let out = std::io::Cursor::new(Vec::new());
    let mut want =
        MovieWriter::with_codec(out, Container::QuickTime, VideoCodec::ProRes4444, p.width, p.height, 24).unwrap();
    for (i, f) in frames.iter().enumerate() {
        want.frame(&prores::encode(f, p.width, p.height), i as i64 * 1_000_000 / 24).unwrap();
    }
    assert!(std::fs::read(&made.path).unwrap() == want.finish().unwrap().into_inner());
    s.export_toggle(ExportControl::IncludeTransparency, false);
    s.export_choose(ExportControl::FileType, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn calling_an_export_off_lets_a_step_waiting_for_a_frame_go_at_once() {
    // frames slow to draw (smoothed on every one, a larger size): a step waits for the first (and
    // the frames under way when it is called off, finished by their threads, cost little)
    let (s, _) = opened();
    s.export_open();
    s.set_export_tab(ExportTab::ImageSequence);
    s.export_choose(ExportControl::AaQuality, 2);
    s.export_choose(ExportControl::AaMode, 1);
    s.export_text(ExportControl::Width, "960".into());
    let dir = folder("cancel");
    let info = s.export_start(dir.to_string_lossy().into_owned()).unwrap();
    assert_eq!(info.steps, 12);
    let stepping = {
        let s = std::sync::Arc::clone(&s);
        std::thread::spawn(move || {
            let r = s.export_step();
            (r, Instant::now())
        })
    };
    // once the step has the job (it waits for the frame without the session held)
    let until = Instant::now() + Duration::from_secs(10);
    while s.with(|st| st.export.job.is_some()) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(1));
    }
    std::thread::sleep(Duration::from_millis(10));
    let asked = Instant::now();
    s.export_cancel();
    let cancel_took = asked.elapsed();
    let (r, ended) = stepping.join().unwrap();
    assert_eq!(r, Err(crate::ExportError::Cancelled));
    let waited = ended.saturating_duration_since(asked);
    assert!(cancel_took < Duration::from_millis(50), "Cancel took {cancel_took:?}");
    assert!(waited < Duration::from_millis(500), "the step went {waited:?} after Cancel");
    // what the job wrote went
    assert!(!dir.join("Moving").exists());
    s.export_choose(ExportControl::AaQuality, 1);
    s.export_choose(ExportControl::AaMode, 0);
    let _ = std::fs::remove_dir_all(&dir);
}
