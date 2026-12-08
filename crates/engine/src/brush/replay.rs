//! Recorded strokes replayed through the engine, for comparing its pictures with others kept
//! outside the repository: `STROKE_REPLAY=job.json cargo test -p tooncraft-engine --lib
//! replay_recorded_strokes -- --ignored`. A job names a brush (a brush file's JSON), its size,
//! strength and colour, what it does (paint, erase or smudge), pictures to take in for it (raw grey
//! files), the layer it starts from (raw premultiplied RGBA, the canvas's size), and its strokes:
//! each a list of `[x, y, pressure, milliseconds]` samples in canvas pixels, with the way the pen
//! points (`orientation`, radians, 0 toward the top). The layer it leaves is written as raw
//! premultiplied RGBA. Several jobs may be listed, separated by `;`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::stroke::Colours;
use super::textures::{self, TextureKind};
use super::{BlendMode, Sample, StrokeBuilder, file};
use crate::colour::Rgba;
use crate::paint::{PaintMode, StrokePaint};
use crate::raster::Raster;
use crate::smudge::Smudge;

fn num(v: &Value, k: &str, or: f64) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(or)
}

fn path_in(base: &Path, v: &Value, k: &str) -> Option<PathBuf> {
    v.get(k).and_then(Value::as_str).map(|p| base.join(p))
}

/// Runs one job file and writes its layer.
fn run(job_path: &Path) {
    let base = job_path.parent().unwrap_or(Path::new("."));
    let job: Value = serde_json::from_slice(&std::fs::read(job_path).unwrap()).unwrap();
    let (w, h) = (num(&job, "width", 1920.0) as u32, num(&job, "height", 1080.0) as u32);
    for p in job.get("pictures").and_then(Value::as_array).into_iter().flatten() {
        let kind = if p["kind"] == "grain" { TextureKind::Grain } else { TextureKind::Shape };
        let grey = std::fs::read(path_in(base, p, "file").unwrap()).unwrap();
        let (pw, ph) = (num(p, "w", 0.0) as usize, num(p, "h", 0.0) as usize);
        textures::import_picture(p["id"].as_str().unwrap(), "replay", kind, pw, ph, grey).unwrap();
    }
    let raw = job.get("brush").unwrap();
    let brush = file::read(raw.get("brush").unwrap_or(raw)).unwrap();
    let size = num(&job, "size", 10.0) as f32;
    let strength = num(&job, "strength", 1.0) as f32;
    let c: Vec<f32> = job
        .get("colour")
        .and_then(Value::as_array)
        .map_or(vec![0.0, 0.0, 0.0, 1.0], |a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect());
    let colour = Rgba::new(c[0], c[1], c[2], *c.get(3).unwrap_or(&1.0));
    let mode = job.get("mode").and_then(Value::as_str).unwrap_or("paint");
    let mut layer = Raster::new(w, h);
    if let Some(before) = path_in(base, &job, "before") {
        layer.paste(0, 0, w, h, &std::fs::read(before).unwrap());
    }
    let seed = num(&job, "seed", 1.0) as u64;
    // the stamps laid together: each sample's alone, or a display frame's (`frame_hz` a second)
    let frame_hz = num(&job, "frame_hz", 0.0);
    // the way the pen points on the screen (0 toward the top, turning clockwise)
    let orientation = num(&job, "orientation", 0.0) as f32;
    for (k, stroke) in job["strokes"].as_array().unwrap().iter().enumerate() {
        let samples: Vec<Sample> = stroke
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                let a: Vec<f64> = s.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
                Sample { time: Some(a[3] / 1000.0), orientation, ..Sample::new(a[0] as f32, a[1] as f32, a[2] as f32) }
            })
            .collect();
        let colours = Colours { primary: colour, secondary: Rgba::WHITE };
        let mut builder = StrokeBuilder::new(&brush, size, colours, seed.wrapping_add(k as u64));
        if mode == "smudge" {
            builder = builder.smudging(strength);
            let mut smudge = Smudge::new(&brush, strength);
            for batch in batches(&mut builder, samples, frame_hz) {
                smudge.add_dabs(&mut layer, &batch);
            }
            continue;
        }
        let pm =
            if mode == "erase" || brush.blend_mode == BlendMode::Erase { PaintMode::Erase } else { PaintMode::Paint };
        let mut paint = StrokePaint::new(&layer, colour, strength, &brush, pm);
        let mut done = layer.clone();
        for batch in batches(&mut builder, samples, frame_hz) {
            let r = paint.add_dabs(&batch);
            paint.apply(&mut done, r);
        }
        if brush.auto_fill {
            let r = paint.fill_path(builder.path());
            paint.apply(&mut done, r);
        }
        layer = done;
    }
    let out = path_in(base, &job, "out").unwrap();
    std::fs::write(out, layer.read_rect(layer.bounds())).unwrap();
}

/// The stroke's stamps in the groups they are laid in: each sample's own, or with `frame_hz` above
/// 0 every sample's within one frame of that rate (counted from the stroke's first sample), then
/// the stroke's end.
fn batches(builder: &mut StrokeBuilder, samples: Vec<Sample>, frame_hz: f64) -> Vec<Vec<super::Dab>> {
    let mut out: Vec<Vec<super::Dab>> = Vec::new();
    let t0 = samples.first().and_then(|s| s.time).unwrap_or(0.0);
    let mut frame = None;
    for s in samples {
        let dabs = builder.add(s);
        let f = (frame_hz > 0.0).then(|| ((s.time.unwrap_or(t0) - t0) * frame_hz).floor() as i64);
        match (out.last_mut(), f) {
            (Some(last), Some(f)) if frame == Some(f) => last.extend(dabs),
            _ => out.push(dabs),
        }
        frame = f;
    }
    out.push(builder.finish());
    out
}

#[test]
#[ignore]
fn replay_recorded_strokes() {
    let Ok(jobs) = std::env::var("STROKE_REPLAY") else { return };
    for j in jobs.split(';').filter(|j| !j.is_empty()) {
        run(Path::new(j));
    }
}
