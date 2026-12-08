//! What the Library's "+" › Import from Photos and Import from Files offer, and the pictures they
//! read: pictures (PNG, JPEG, GIF, WebP, BMP, TIFF, TGA; an animated one a clip of its frames, each
//! lasting as long as it did), movies, sounds, brushes and palettes. The import itself runs as
//! the other media imports do (see `media_import`).

use std::io::Cursor;

use image::{AnimationDecoder, ImageDecoder, ImageFormat};
use tooncraft_engine::project::MAX_SIDE;

use crate::library::UNNAMED;

/// One file a picker handed over: its name and what it holds.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ImportFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// What an import took in: the clips made (or pictures placed, PSDs put in), the brushes and
/// palettes taken, the movies and sounds; the line to tell of the first file it couldn't take (none
/// or one); notes to tell of files taken otherwise than asked; and whether the Library closes (one
/// file picked there and taken in).
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct ImportReport {
    pub clips: u32,
    pub others: u32,
    pub videos: u32,
    pub sounds: u32,
    pub failed: Vec<String>,
    pub notes: Vec<String>,
    pub close_library: bool,
}

/// The pictures the importer reads, by the endings of their names.
pub const PICTURE_ENDINGS: [&str; 9] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "tga"];
/// The brushes and palettes it hands on: our own brushes and collections, and brush files made
/// for other painting apps.
pub const BRUSH_ENDINGS: [&str; 12] =
    ["tsbrush", "tsbrushes", "abr", "brush", "brushset", "kpp", "bundle", "gbr", "gih", "vbr", "sut", "sutg"];
pub const PALETTE_ENDINGS: [&str; 2] = ["palette", "json"];
/// The app's own project files (taken into the open project whole).
pub const PROJECT_ENDING: &str = "tsproj";
/// Why a project file wasn't taken in.
pub const UNREADABLE_PROJECT: &str = "it couldn't be read as a project";

/// The widest or tallest picture read (larger ones are refused before they are decoded); what is
/// over the canvas's own limit is shrunk to fit it.
const MOST_SIDE: u32 = 16_384;
/// The most frames an animated picture gives.
const MOST_FRAMES: usize = 1_000;

/// The kinds of file the pickers offer, as the system's media types: Import from Photos pictures
/// and movies, Import from Files anything (brushes and palettes have no media type of their own;
/// what can't be taken in is told).
#[uniffi::export]
pub fn library_import_types(photos: bool) -> Vec<String> {
    let types: &[&str] = if photos { &["image/*", "video/*"] } else { &["*/*"] };
    types.iter().map(|s| (*s).to_owned()).collect()
}

/// The same as the endings of the files' names, for a file dialog's filter: pictures and movies
/// for Photos; with sounds, brushes, palettes and PSDs for Files.
#[uniffi::export]
pub fn library_import_endings(photos: bool) -> Vec<String> {
    let mut endings: Vec<&str> = PICTURE_ENDINGS.to_vec();
    endings.extend(crate::media_import::MOVIE_ENDINGS);
    if !photos {
        endings.extend(crate::editor::svg_import::SVG_ENDINGS);
    }
    if !photos {
        endings.extend(crate::media_import::SOUND_ENDINGS);
        endings.extend(BRUSH_ENDINGS);
        endings.extend(PALETTE_ENDINGS);
        endings.extend(crate::psd_import::PSD_ENDINGS);
        endings.push(PROJECT_ENDING);
    }
    endings.into_iter().map(str::to_owned).collect()
}

/// The endings of the brush files the brush library's Import takes (a file dialog's filter).
#[uniffi::export]
pub fn brush_import_endings() -> Vec<String> {
    BRUSH_ENDINGS.iter().map(|s| (*s).to_owned()).collect()
}

/// The pictures' endings alone, SVG files with them (Add Layer › Image and Image Sequence).
#[uniffi::export]
pub fn picture_import_endings() -> Vec<String> {
    PICTURE_ENDINGS.iter().chain(&crate::editor::svg_import::SVG_ENDINGS).map(|s| (*s).to_owned()).collect()
}

/// A picture read: its size and its frames (straight RGBA, and how long each shows, in
/// milliseconds; a still picture has one frame of no length).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Picture {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<(Vec<u8>, u32)>,
}

/// The picture `bytes` hold, of any kind the importer reads, shrunk to the canvas's limit.
pub(crate) fn decode_picture(bytes: &[u8]) -> Result<Picture, String> {
    let format = image::guess_format(bytes).map_err(|_| "it isn't a picture".to_owned())?;
    let fail = |e: image::ImageError| e.to_string();
    let frames: Vec<(image::RgbaImage, u32)> = match format {
        ImageFormat::Gif => {
            let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).map_err(fail)?;
            too_large(decoder.dimensions())?;
            animation(decoder.into_frames())?
        }
        ImageFormat::WebP => {
            let decoder = image::codecs::webp::WebPDecoder::new(Cursor::new(bytes)).map_err(fail)?;
            too_large(decoder.dimensions())?;
            if decoder.has_animation() {
                animation(decoder.into_frames())?
            } else {
                vec![(image::DynamicImage::from_decoder(decoder).map_err(fail)?.to_rgba8(), 0)]
            }
        }
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Bmp | ImageFormat::Tiff | ImageFormat::Tga => {
            let reader = image::ImageReader::with_format(Cursor::new(bytes), format);
            too_large(reader.into_dimensions().map_err(fail)?)?;
            let picture = image::load_from_memory_with_format(bytes, format).map_err(fail)?;
            vec![(picture.to_rgba8(), 0)]
        }
        _ => return Err("pictures of this kind aren't read".to_owned()),
    };
    let Some((first, _)) = frames.first() else { return Err("it holds no picture".to_owned()) };
    let (w, h) = first.dimensions();
    if w == 0 || h == 0 {
        return Err("it holds no picture".to_owned());
    }
    // over the canvas's limit: shrunk to fit it, its shape kept
    let k = (MAX_SIDE as f32 / w.max(h) as f32).min(1.0);
    let (tw, th) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
    let frames = frames
        .into_iter()
        .map(|(img, ms)| {
            let img = if (tw, th) == img.dimensions() {
                img
            } else {
                image::imageops::resize(&img, tw, th, image::imageops::FilterType::Triangle)
            };
            (img.into_raw(), ms)
        })
        .collect();
    Ok(Picture { width: tw, height: th, frames })
}

fn too_large((w, h): (u32, u32)) -> Result<(), String> {
    if w > MOST_SIDE || h > MOST_SIDE { Err(format!("it is too large ({w} x {h})")) } else { Ok(()) }
}

fn animation(frames: image::Frames<'_>) -> Result<Vec<(image::RgbaImage, u32)>, String> {
    let mut out = Vec::new();
    for frame in frames.take(MOST_FRAMES) {
        let frame = frame.map_err(|e| e.to_string())?;
        let (n, d) = frame.delay().numer_denom_ms();
        let ms = n.checked_div(d).unwrap_or(0);
        out.push((frame.into_buffer(), ms));
    }
    Ok(out)
}

/// How many frames at `fps` a frame shown `ms` milliseconds lasts: at least one.
pub(crate) fn frames_for(ms: u32, fps: u32) -> u32 {
    ((f64::from(ms) * f64::from(fps) / 1000.0).round() as u32).max(1)
}

/// A file's name without its ending, for the clip made of it ("Unnamed" when nothing is left).
pub(crate) fn clip_name(file_name: &str) -> String {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = match base.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => base,
    };
    let stem = stem.trim();
    if stem.is_empty() { UNNAMED.to_owned() } else { stem.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        tooncraft_engine::projfile::png::encode(w, h, rgba).unwrap()
    }

    fn gif(frames: &[([u8; 4], u16)]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = image::codecs::gif::GifEncoder::new(&mut out);
            for (colour, centis) in frames {
                let img = image::RgbaImage::from_pixel(4, 2, image::Rgba(*colour));
                let delay = image::Delay::from_numer_denom_ms(u32::from(*centis) * 10, 1);
                enc.encode_frame(image::Frame::from_parts(img, 0, 0, delay)).unwrap();
            }
        }
        out
    }

    #[test]
    fn pictures_of_every_kind_read_and_the_others_are_refused() {
        let p = decode_picture(&png(3, 2, &[10, 20, 30, 255].repeat(6))).unwrap();
        assert_eq!((p.width, p.height, p.frames.len()), (3, 2, 1));
        assert_eq!(&p.frames[0].0[..4], &[10, 20, 30, 255]);
        let mut jpeg = Vec::new();
        image::RgbImage::from_pixel(8, 8, image::Rgb([200, 0, 0]))
            .write_to(&mut Cursor::new(&mut jpeg), ImageFormat::Jpeg)
            .unwrap();
        let j = decode_picture(&jpeg).unwrap();
        assert_eq!((j.width, j.height), (8, 8));
        assert!(j.frames[0].0[0] > 180);
        let g = decode_picture(&gif(&[([255, 0, 0, 255], 10), ([0, 0, 255, 255], 25)])).unwrap();
        let delays: Vec<u32> = g.frames.iter().map(|f| f.1).collect();
        assert_eq!(delays, [100, 250]);
        assert!(decode_picture(b"not a picture").is_err());
        assert!(decode_picture(&[]).is_err());
        // at 24 fps, a tenth of a second is two frames; no length is one
        assert_eq!((frames_for(100, 24), frames_for(250, 24), frames_for(0, 24)), (2, 6, 1));
        assert_eq!(clip_name("C:\\pics\\Walk cycle.png"), "Walk cycle");
        assert_eq!(clip_name(".png"), ".png");
        assert_eq!(clip_name("  .gif"), "Unnamed");
    }

    #[test]
    fn a_picture_larger_than_a_canvas_is_shrunk_to_fit_and_a_huge_one_refused() {
        let wide = image::RgbaImage::from_pixel(MAX_SIDE * 2, 4, image::Rgba([0, 255, 0, 255]));
        let mut bytes = Vec::new();
        wide.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png).unwrap();
        let p = decode_picture(&bytes).unwrap();
        assert_eq!((p.width, p.height), (MAX_SIDE, 2));
        // the size is read first: a picture saying it is huge is never decoded
        let mut huge = png(1, 1, &[0, 0, 0, 255]);
        huge[16..20].copy_from_slice(&(MOST_SIDE + 1).to_be_bytes());
        let crc = tooncraft_engine::projfile::zip::crc32(&huge[12..29]);
        huge[29..33].copy_from_slice(&crc.to_be_bytes());
        assert!(decode_picture(&huge).unwrap_err().contains("too large"));
    }
}
