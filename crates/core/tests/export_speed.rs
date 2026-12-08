//! How long each export takes, a frame at a time, on projects made here: a small one (the demo:
//! 1920 × 1080, a second, nothing moving) and a medium one (the demo made ten seconds long, with a
//! cloud drifting across and a turning, pulsing sun, both symbols, so every frame is smoothed), and
//! on a project file named by `TC_EXPORT_PROJECT`. Each export type is run through the session as
//! the interfaces run it (a movie's frames as the system's encoder takes them, the encoder itself
//! left out), then a frame's work is taken apart: drawn, converted, encoded, written.
//! `cargo test --release -p tooncraft-core --test export_speed -- --ignored --nocapture`;
//! `EXPORT_SPEED_FRAMES` frames of each (24), `EXPORT_SPEED_OUT` keeps the projects made.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use tooncraft_core::{ExportControl, ExportJobKind, ExportTab, Session};
use tooncraft_engine::easing::Easing;
use tooncraft_engine::export::frames::At;
use tooncraft_engine::export::gif::{GifOptions, GifWriter};
use tooncraft_engine::export::image::{self, ImageFormat};
use tooncraft_engine::export::render::{Antialiasing, Resampling};
use tooncraft_engine::export::yuv;
use tooncraft_engine::geom::Vec2;
use tooncraft_engine::keyframes::{self, KeyValue};
use tooncraft_engine::project::{Drawing, Project};
use tooncraft_engine::projfile::EditState;

const W: u32 = 1920;
const H: u32 = 1080;
const FRAMES: u32 = 240;

/// A disc (premultiplied, its edge smoothed over a pixel) of `colour` (straight) in a box round it:
/// the box's corner and size, and its pixels.
fn disc(cx: f32, cy: f32, r: f32, colour: [u8; 4]) -> (i32, i32, u32, u32, Vec<u8>) {
    let (x0, y0) = ((cx - r - 2.0).floor() as i32, (cy - r - 2.0).floor() as i32);
    let side = (2.0 * r + 4.0).ceil() as u32;
    let mut px = vec![0u8; side as usize * side as usize * 4];
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = (x0 as f32 + x as f32 + 0.5 - cx, y0 as f32 + y as f32 + 0.5 - cy);
            let cover = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0) * f32::from(colour[3]) / 255.0;
            let i = ((y * side + x) * 4) as usize;
            for c in 0..3 {
                px[i + c] = (f32::from(colour[c]) * cover).round() as u8;
            }
            px[i + 3] = (255.0 * cover).round() as u8;
        }
    }
    (x0, y0, side, side, px)
}

/// Discs laid over each other into one picture (`w` × `h` from the canvas's corner).
fn discs(w: u32, h: u32, list: &[(f32, f32, f32, [u8; 4])]) -> Vec<u8> {
    let mut out = vec![0u8; w as usize * h as usize * 4];
    for &(cx, cy, r, colour) in list {
        let (x0, y0, side, _, px) = disc(cx, cy, r, colour);
        for y in 0..side as i32 {
            for x in 0..side as i32 {
                let (ox, oy) = (x0 + x, y0 + y);
                if ox < 0 || oy < 0 || ox >= w as i32 || oy >= h as i32 {
                    continue;
                }
                let s = ((y * side as i32 + x) * 4) as usize;
                let d = ((oy as u32 * w + ox as u32) * 4) as usize;
                let a = u32::from(px[s + 3]);
                for c in 0..4 {
                    out[d + c] = (u32::from(px[s + c]) + u32::from(out[d + c]) * (255 - a) / 255) as u8;
                }
            }
        }
    }
    out
}

/// A position key at `frame` (from the drawing's start).
fn put_position(d: &mut Drawing, layer: usize, frame: i64, at: Vec2) {
    let k = &mut d.layers[layer].keyframes;
    let ch = k.channel_mut(keyframes::POSITION, keyframes::POINT).unwrap();
    ch.set(frame, KeyValue::Point { at, inward: Vec2::ZERO, outward: Vec2::ZERO }, &Easing::default());
}

fn put_rotation(d: &mut Drawing, layer: usize, frame: i64, radians: f32) {
    let k = &mut d.layers[layer].keyframes;
    let ch = k.channel_mut(keyframes::ROTATION, keyframes::FLOAT).unwrap();
    ch.set(frame, KeyValue::Float(radians), &Easing::default());
}

/// The demo, a second long, nothing moving.
fn small() -> Project {
    tooncraft_core::demo::project()
}

/// The demo ten seconds long (its bounces over and over), with a cloud drifting across the sky
/// and a sun with rays pulsing and turning, each a symbol of its own on a row over the ground.
fn medium() -> Project {
    let mut p = tooncraft_core::demo::project();
    let mut scene = p.scenes.remove(0);
    let one = scene.layers[0].drawings.len() as u32 * 2;
    // the ball and its shadow, bounce after bounce
    for row in 0..2 {
        let first: Vec<Drawing> = scene.layers[row].drawings.clone();
        let mut all = Vec::new();
        for k in 0..FRAMES / one {
            for d in &first {
                let mut d = d.clone();
                d.id = p.new_id();
                for l in &mut d.layers {
                    l.id = p.new_id();
                }
                d.start += k * one;
                all.push(d);
            }
        }
        scene.layers[row].drawings = all;
    }
    scene.layers[2].drawings[0].length = FRAMES;
    // the sun: a symbol of 12 drawings of two frames, its rays growing and shrinking
    let mut sun_row = p.new_animation_layer("Sun");
    let mut d = p.new_drawing(1, FRAMES);
    let list = [(360.0, 200.0, 70.0, [0xFF, 0xC8, 0x40, 0xFF])];
    d.layers[0].pixels.paste(0, 0, W, H, &discs(W, H, &list));
    sun_row.drawings = vec![d];
    // the cloud: a symbol of one drawing
    let mut cloud_row = p.new_animation_layer("Cloud");
    let mut d = p.new_drawing(1, FRAMES);
    let white = [0xFF, 0xFF, 0xFF, 0xF0];
    let puffs = [
        (200.0, 160.0, 60.0, white),
        (270.0, 140.0, 80.0, white),
        (350.0, 165.0, 55.0, white),
        (260.0, 190.0, 50.0, white),
    ];
    let (cw, ch) = (480, 300);
    d.layers[0].pixels.paste(0, 0, cw, ch, &discs(cw, ch, &puffs));
    cloud_row.drawings = vec![d];
    scene.layers.insert(2, cloud_row);
    scene.layers.insert(2, sun_row);
    let sun = p.symbol_from_drawing(&mut scene, (W, H), 2, 0).unwrap();
    let cloud = p.symbol_from_drawing(&mut scene, (W, H), 3, 0).unwrap();
    let _ = (sun, cloud);
    // the sun's clip pulses: 12 drawings of two frames
    let sun_clip = p.symbols[p.symbols.len() - 2].clip.id;
    let mut poses = Vec::new();
    for i in 0..12u32 {
        let mut d = p.new_drawing(1 + i * 2, 2);
        let grow = 1.0 + 0.25 * (i as f32 * std::f32::consts::TAU / 12.0).sin();
        let mut list = vec![(360.0, 200.0, 70.0, [0xFF, 0xC8, 0x40, 0xFF])];
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::TAU / 8.0;
            let (x, y) = (360.0 + a.cos() * 110.0 * grow, 200.0 + a.sin() * 110.0 * grow);
            list.push((x, y, 16.0 * grow, [0xFF, 0xA0, 0x30, 0xFF]));
        }
        d.layers[0].pixels.paste(0, 0, W, H, &discs(W, H, &list));
        poses.push(d);
    }
    p.symbol_mut(sun_clip).unwrap().clip.layers[0].drawings = poses;
    // the sun turns once in ten seconds; the cloud drifts across the sky
    let turn = &mut scene.layers[2].drawings[0];
    put_rotation(turn, 0, 0, 0.0);
    put_rotation(turn, 0, i64::from(FRAMES - 1), std::f32::consts::TAU);
    let drift = &mut scene.layers[3].drawings[0];
    let from = drift.layers[0].transform.position;
    put_position(drift, 0, 0, from);
    put_position(drift, 0, i64::from(FRAMES - 1), from + Vec2::new(1300.0, 60.0));
    p.scenes.push(scene);
    p
}

fn out_dir() -> PathBuf {
    std::env::var_os("EXPORT_SPEED_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(format!("tooncraft-export-speed-{}", std::process::id())))
}

/// `p` written as a project file into `dir`, named `name`.
fn saved(p: &Project, dir: &Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(format!("{name}.tsproj"));
    std::fs::write(&path, tooncraft_engine::projfile::write(p, &EditState::default(), 0).unwrap()).unwrap();
    path
}

fn frames_wanted() -> u32 {
    std::env::var("EXPORT_SPEED_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(24)
}

/// One export through the session: its frames, how long it took and how long it took to start, ms.
fn export(s: &Session, tab: ExportTab, file_type: Option<u32>, transparency: bool, last: u32) -> (u32, f64, f64) {
    s.export_open();
    s.set_export_tab(tab);
    if let Some(i) = file_type {
        s.export_choose(ExportControl::FileType, i);
    }
    s.export_toggle(ExportControl::IncludeTransparency, transparency);
    s.export_text(ExportControl::FirstFrame, "1".into());
    s.export_text(ExportControl::LastFrame, last.to_string());
    let dir = out_dir().join("exports");
    let _ = std::fs::remove_dir_all(&dir);
    let started = Instant::now();
    let info = s.export_start(dir.to_string_lossy().into_owned()).unwrap();
    let start = started.elapsed().as_secs_f64() * 1000.0;
    match info.kind {
        ExportJobKind::Video => {
            for i in 0..info.steps {
                std::hint::black_box(s.export_video_frame(i, true).unwrap());
            }
            let took = started.elapsed().as_secs_f64() * 1000.0;
            s.export_cancel();
            (info.steps, took, start)
        }
        ExportJobKind::Files => {
            loop {
                let p = s.export_step().unwrap();
                if p.done >= p.steps {
                    break;
                }
            }
            s.export_finish().unwrap();
            (info.steps, started.elapsed().as_secs_f64() * 1000.0, start)
        }
    }
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// `f` run on each item, each run's time (ms) and what it gave.
fn timed<T, R>(items: &[T], mut f: impl FnMut(&T) -> R) -> (Vec<f64>, Vec<R>) {
    let mut times = Vec::new();
    let mut out = Vec::new();
    for item in items {
        let t = Instant::now();
        out.push(f(item));
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    (times, out)
}

/// Every export type on the project at `path` (its first `last` frames), then a frame's work taken
/// apart on its first frames.
fn measure(name: &str, path: &Path, last: u32) {
    let s = Session::new();
    // smoothed on the GPU as the app smooths it, with `EXPORT_SPEED_GPU` (where there is one)
    let gpu = std::env::var_os("EXPORT_SPEED_GPU").and_then(|_| tooncraft_gpu::Gpu::headless().ok());
    if let Some(g) = &gpu {
        s.set_export_gpu(&g.device, &g.queue);
        println!("{name}: smoothed on the GPU ({})", g.adapter.get_info().name);
    }
    let opened = Instant::now();
    s.open_project(path.to_string_lossy().into_owned()).unwrap();
    let project: Arc<Project> = Arc::new(tooncraft_engine::projfile::read_path(path).unwrap().project);
    let total = project.scenes[0].length();
    let last = last.min(total).max(1);
    println!(
        "{name}: {}×{}, {total} frames at {} fps, opened in {:.1} s; frames 1–{last} exported",
        project.width,
        project.height,
        project.scenes[0].fps,
        opened.elapsed().as_secs_f64()
    );
    let runs: [(&str, ExportTab, Option<u32>, bool); 7] = [
        ("MP4 H.264 (frames as the encoder takes them)", ExportTab::Video, Some(0), false),
        ("MOV ProRes 4444 (with transparency)", ExportTab::Video, Some(1), true),
        ("GIF", ExportTab::Gif, None, false),
        ("PNG sequence", ExportTab::ImageSequence, Some(0), false),
        ("JPEG sequence", ExportTab::ImageSequence, Some(1), false),
        ("TIFF sequence", ExportTab::ImageSequence, Some(2), false),
        ("PNG picture", ExportTab::Image, Some(0), false),
    ];
    for (label, tab, file_type, transparency) in runs {
        let (frames, ms, start) = export(&s, tab, file_type, transparency, last);
        println!(
            "  {label}: {frames} frames in {:.2} s, {:.0} ms a frame (started in {start:.1} ms){}",
            ms / 1000.0,
            ms / f64::from(frames.max(1)),
            match s.export_smoothed_on_gpu() {
                0 => String::new(),
                n => format!(", {n} smoothed on the GPU"),
            }
        );
    }
    // a frame's work taken apart, on the first frames (at most 6)
    let ats: Vec<At> = (1..=last.min(6)).map(|frame| At { scene: 0, frame }).collect();
    let (w, h) = (project.width, project.height);
    let aa = Antialiasing { passes: 17, always: false };
    let (drawn_t, drawn) =
        timed(&ats, |at| tooncraft_core::export::draw(&project, *at, w, h, Resampling::Standard, aa));
    let (once_t, _) =
        timed(&ats, |at| tooncraft_core::export::draw(&project, *at, w, h, Resampling::Standard, Antialiasing::NONE));
    let (nv12_t, nv12s) = timed(&drawn, |px| yuv::nv12(px, w, h));
    // the movie's frames as the export makes them (ahead, its symbols' frames kept between
    // frames) against those drawn alone
    s.export_open();
    s.set_export_tab(ExportTab::Video);
    s.export_choose(ExportControl::FileType, 0);
    s.export_toggle(ExportControl::IncludeTransparency, false);
    s.export_text(ExportControl::FirstFrame, "1".into());
    s.export_text(ExportControl::LastFrame, last.to_string());
    let dir = out_dir().join("exports");
    let info = s.export_start(dir.to_string_lossy().into_owned()).unwrap();
    let alike = if (info.width, info.height) == (w, h) {
        let made: Vec<Vec<u8>> = (0..nv12s.len()).map(|i| s.export_video_frame(i as u32, true).unwrap()).collect();
        let same = made.iter().zip(&nv12s).filter(|(a, b)| a == b).count();
        let most = made.iter().zip(&nv12s).flat_map(|(a, b)| a.iter().zip(b)).map(|(x, y)| x.abs_diff(*y)).max();
        format!("{same} of {} (at most {} apart)", nv12s.len(), most.unwrap_or(0))
    } else {
        format!("not compared (the movie is {}×{})", info.width, info.height)
    };
    s.export_cancel();
    println!("  the movie's frames made ahead the same bytes as those drawn alone: {alike}");
    let (i420_t, _) = timed(&drawn, |px| yuv::i420(px, w, h));
    let (png_t, pngs) = timed(&drawn, |px| image::encode(ImageFormat::Png, w, h, px, 1.0).unwrap());
    let (jpeg_t, _) = timed(&drawn, |px| image::encode(ImageFormat::Jpeg, w, h, px, 1.0).unwrap());
    let dir = out_dir().join("written");
    std::fs::create_dir_all(&dir).unwrap();
    let mut n = 0;
    let (write_t, _) = timed(&pngs, |bytes| {
        n += 1;
        std::fs::write(dir.join(format!("{n}.png")), bytes).unwrap();
    });
    // as the job writes its files: beside, flushed to the disk, then moved over
    let (whole_t, _) = timed(&pngs, |bytes| {
        use std::io::Write;
        n += 1;
        let (beside, path) = (dir.join(format!("{n}.png.saving")), dir.join(format!("{n}.png")));
        let mut f = std::fs::File::create(&beside).unwrap();
        f.write_all(bytes).unwrap();
        f.sync_all().unwrap();
        drop(f);
        std::fs::rename(&beside, &path).unwrap();
    });
    let opts = GifOptions { bit_depth: 16, dithering: true, alpha_threshold: 128 };
    let mut gif = GifWriter::new(Vec::new(), w, h, opts).unwrap();
    // (a frame is written once the next differs: the last one by finish)
    let (gif_t, _) = timed(&drawn, |px| gif.frame(px, 1.0 / 24.0).unwrap());
    let t = Instant::now();
    gif.finish().unwrap();
    let gif_last = t.elapsed().as_secs_f64() * 1000.0;
    let gif_each = (gif_t.iter().sum::<f64>() + gif_last) / ats.len() as f64;
    println!(
        "  a frame taken apart (median of {}, ms): drawn smoothed (17 passes where moved) {:.0}, drawn once {:.0}, \
         NV12 {:.1}, I420 {:.1}, PNG encoded {:.0}, JPEG encoded {:.0}, PNG written {:.1} (whole, flushed: {:.1}), GIF frame {:.0}",
        ats.len(),
        median(drawn_t),
        median(once_t),
        median(nv12_t),
        median(i420_t),
        median(png_t),
        median(jpeg_t),
        median(write_t),
        median(whole_t),
        gif_each
    );
}

#[test]
#[ignore]
fn export_speed() {
    let dir = out_dir();
    let last = frames_wanted();
    if std::env::var_os("EXPORT_SPEED_SKIP_MADE").is_none() {
        measure("small (the demo)", &saved(&small(), &dir, "export-small"), last);
        measure("medium", &saved(&medium(), &dir, "export-medium"), last);
    }
    if let Some(path) = std::env::var_os("TC_EXPORT_PROJECT") {
        measure("named project", Path::new(&path), last);
    }
}
