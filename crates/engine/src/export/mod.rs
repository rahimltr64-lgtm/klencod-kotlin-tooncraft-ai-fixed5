//! Getting an animation out: which frames an export takes and when each shows, the frames drawn at
//! the export's size, and the files: pictures (PNG, JPEG, TIFF, BMP, TGA), animated GIFs, and MP4
//! and QuickTime movies around the H.264 a system's encoder makes (with the frames converted to
//! what encoders take).

pub mod frames;
pub mod gif;
pub mod image;
pub mod jpeg;
pub mod movie;
pub mod prores;
pub mod psd;
pub mod psd_frame;
pub mod render;
pub mod yuv;

/// Writes sample files for checking with other programs' readers:
/// `EXPORT_SAMPLES=<folder> cargo test -p tooncraft-engine export_samples -- --ignored`; with
/// `EXPORT_H264=<file>` (a byte stream, one delimiter before each picture, no reordering) it is
/// wrapped as an MP4 and a QuickTime movie, with `EXPORT_REMUX=<movie>` that movie is rewrapped.
#[cfg(test)]
mod samples {
    use std::path::PathBuf;

    use super::*;

    #[test]
    #[ignore]
    fn export_samples() {
        let Some(dir) = std::env::var_os("EXPORT_SAMPLES").map(PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (97u32, 61u32);
        let px: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                let a = if x < 20 { (x * 12) as u8 } else { 255 };
                let c = |v: u32| (v * u32::from(a) / 255) as u8;
                [c(x * 255 / w), c(y * 255 / h), c(128), a]
            })
            .collect();
        for f in image::ImageFormat::ALL {
            let file = image::encode(f, w, h, &px, 0.9).unwrap();
            std::fs::write(dir.join(format!("sample.{}", f.extension())), file).unwrap();
        }
        let opts = gif::GifOptions { bit_depth: 16, dithering: true, alpha_threshold: 128 };
        let mut g = gif::GifWriter::new(Vec::new(), w, h, opts).unwrap();
        for k in 0..12u32 {
            let mut f = px.clone();
            for y in 0..h {
                let x = (k * 7 + y / 4) % w;
                let i = ((y * w + x) * 4) as usize;
                f[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
            g.frame(&f, 1.0 / 24.0).unwrap();
        }
        std::fs::write(dir.join("sample.gif"), g.finish().unwrap()).unwrap();
        if let Some(h264) = std::env::var_os("EXPORT_H264") {
            let stream = std::fs::read(h264).unwrap();
            // access units: each from a delimiter
            let mut units: Vec<Vec<u8>> = Vec::new();
            for u in movie::units(&stream) {
                if u[0] & 0x1F == 9 || units.is_empty() {
                    units.push(Vec::new());
                }
                let last = units.last_mut().unwrap();
                last.extend_from_slice(&[0, 0, 0, 1]);
                last.extend_from_slice(u);
            }
            for c in [movie::Container::Mp4, movie::Container::QuickTime] {
                let out = std::fs::File::create(dir.join(format!("wrapped.{}", c.extension()))).unwrap();
                let mut m = movie::MovieWriter::new(out, c, 320, 240, 24).unwrap();
                for (i, au) in units.iter().enumerate() {
                    m.sample(au, i as i64 * 1_000_000 / 24, false).unwrap();
                }
                m.finish().unwrap();
            }
        }
        if let Some(remux) = std::env::var_os("EXPORT_REMUX") {
            let track = movie::read_track(&std::fs::read(remux).unwrap()).unwrap();
            for c in [movie::Container::Mp4, movie::Container::QuickTime] {
                let out = std::fs::File::create(dir.join(format!("rewrapped.{}", c.extension()))).unwrap();
                let mut m = movie::MovieWriter::new(out, c, track.width, track.height, 24).unwrap();
                m.config_units(&[&track.sps, &track.pps]);
                for (data, pts, key) in &track.samples {
                    m.sample_prefixed(data, *pts, *key).unwrap();
                }
                m.finish().unwrap();
            }
        }
    }
}
