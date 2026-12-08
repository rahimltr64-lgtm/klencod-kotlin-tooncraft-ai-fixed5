//! The desktop's movie decoder, as thin as it goes: what a movie is (its size, rate, length and
//! whether it has sound) and the picture showing at a time, through Media Foundation's source
//! reader on Windows and ffmpeg elsewhere; its sound through the sound services. The core decides
//! which pictures are wanted and keeps them.

use std::path::Path;
use std::sync::Mutex;

use tooncraft_core::{SoundSamples, VideoDecoder, VideoFacts, VideoPicture};

/// The decoder the session is given: the movies the core holds open (as many as Settings' Video
/// Decoding Memory Usage allows, the core letting go of the rest), each read forward while the
/// pictures asked for follow each other.
#[derive(Default)]
pub struct Decoder {
    open: Mutex<Vec<system::Reader>>,
}

impl VideoDecoder for Decoder {
    fn probe(&self, path: String) -> Option<VideoFacts> {
        system::probe(Path::new(&path))
    }

    fn picture(&self, path: String, seconds: f64) -> Option<VideoPicture> {
        let mut open = self.open.lock().ok()?;
        if !open.iter().any(|r| r.path == path) {
            open.push(system::Reader::open(&path)?);
        }
        open.iter_mut().find(|r| r.path == path)?.picture(seconds)
    }

    fn sound(&self, path: String) -> Option<SoundSamples> {
        crate::sound::decode(Path::new(&path)).ok()
    }

    fn close(&self, path: String) {
        if let Ok(mut open) = self.open.lock() {
            open.retain(|r| r.path != path);
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod system {
    use std::path::Path;
    use std::sync::OnceLock;

    use tooncraft_core::{VideoFacts, VideoPicture};
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    use windows::core::{GUID, HSTRING, Interface};

    /// Media Foundation, started once for the run.
    fn started() -> bool {
        static STARTED: OnceLock<bool> = OnceLock::new();
        *STARTED.get_or_init(|| {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            unsafe { MFStartup((MF_SDK_VERSION << 16) | MF_API_VERSION, MFSTARTUP_FULL) }.is_ok()
        })
    }

    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    /// Media Foundation's time unit: 100 ns.
    const UNITS: f64 = 10_000_000.0;

    /// A movie open for its pictures, as 32-bit BGRX through the reader's own converter.
    pub struct Reader {
        pub path: String,
        reader: IMFSourceReader,
        width: u32,
        height: u32,
        fps: f64,
        /// When the last picture read starts and ends (100 ns), and the picture.
        last: Option<(i64, i64, VideoPicture)>,
    }

    // the reader is free-threaded; it is only ever used under the decoder's lock
    unsafe impl Send for Reader {}

    fn ratio(v: u64) -> f64 {
        let (n, d) = ((v >> 32) as f64, (v & 0xFFFF_FFFF) as f64);
        if d > 0.0 { n / d } else { 0.0 }
    }

    fn open_reader(path: &str) -> windows::core::Result<IMFSourceReader> {
        let mut attrs: Option<IMFAttributes> = None;
        unsafe { MFCreateAttributes(&mut attrs, 1)? };
        let attrs = attrs.ok_or_else(windows::core::Error::empty)?;
        unsafe { attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)? };
        let reader = unsafe { MFCreateSourceReaderFromURL(&HSTRING::from(path), &attrs)? };
        unsafe {
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(VIDEO, true)?;
            let wanted = MFCreateMediaType()?;
            wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            reader.SetCurrentMediaType(VIDEO, None, &wanted)?;
        }
        Ok(reader)
    }

    pub fn probe(path: &Path) -> Option<VideoFacts> {
        if !started() {
            return None;
        }
        let path = path.to_string_lossy();
        let reader = open_reader(&path).ok()?;
        let got = unsafe { reader.GetCurrentMediaType(VIDEO).ok()? };
        let size = unsafe { got.GetUINT64(&MF_MT_FRAME_SIZE).ok()? };
        let fps = unsafe { got.GetUINT64(&MF_MT_FRAME_RATE) }.map(ratio).unwrap_or(30.0);
        let duration =
            unsafe { reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION) }
                .ok()
                .and_then(|v| u64::try_from(&v).ok())
                .map_or(0.0, |d| d as f64 / UNITS);
        let has_sound = unsafe { reader.GetNativeMediaType(AUDIO, 0) }.is_ok();
        Some(VideoFacts { width: (size >> 32) as u32, height: (size & 0xFFFF_FFFF) as u32, fps, duration, has_sound })
    }

    impl Reader {
        pub fn open(path: &str) -> Option<Reader> {
            if !started() {
                return None;
            }
            let reader = open_reader(path).ok()?;
            let got = unsafe { reader.GetCurrentMediaType(VIDEO).ok()? };
            let size = unsafe { got.GetUINT64(&MF_MT_FRAME_SIZE).ok()? };
            let fps = unsafe { got.GetUINT64(&MF_MT_FRAME_RATE) }.map(ratio).unwrap_or(30.0);
            Some(Reader {
                path: path.to_owned(),
                reader,
                width: (size >> 32) as u32,
                height: (size & 0xFFFF_FFFF) as u32,
                fps: if fps > 0.0 { fps } else { 30.0 },
                last: None,
            })
        }

        /// The picture showing `seconds` in: read on from the last one when it is a little ahead,
        /// else from the key picture before it.
        pub fn picture(&mut self, seconds: f64) -> Option<VideoPicture> {
            let at = (seconds.max(0.0) * UNITS) as i64;
            if let Some((start, end, p)) = &self.last
                && (*start..*end).contains(&at)
            {
                return Some(p.clone());
            }
            let ahead = self.last.as_ref().is_some_and(|(start, _, _)| *start <= at && at - *start < UNITS as i64);
            if !ahead {
                let pos = PROPVARIANT::from(at);
                unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &pos).ok()? };
                self.last = None;
            }
            let frame = (UNITS / self.fps) as i64;
            loop {
                let mut flags = 0u32;
                let mut ts = 0i64;
                let mut sample: Option<IMFSample> = None;
                let read = unsafe {
                    self.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample))
                };
                if read.is_err() {
                    return self.last.as_ref().map(|l| l.2.clone());
                }
                if let Some(s) = sample {
                    let length = unsafe { s.GetSampleDuration() }.unwrap_or(frame).max(1);
                    let end = ts + length;
                    if end > at {
                        let p = self.convert(&s)?;
                        self.last = Some((ts, end, p.clone()));
                        return Some(p);
                    }
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    // past the end: the last picture there is
                    return self.last.as_ref().map(|l| l.2.clone());
                }
            }
        }

        /// A sample's picture as straight RGBA (opaque).
        fn convert(&self, sample: &IMFSample) -> Option<VideoPicture> {
            let (w, h) = (self.width as usize, self.height as usize);
            let buffer = unsafe { sample.ConvertToContiguousBuffer().ok()? };
            let mut out = vec![255u8; w * h * 4];
            let mut copy = |row0: *const u8, pitch: isize| {
                for y in 0..h {
                    let line = unsafe { std::slice::from_raw_parts(row0.offset(pitch * y as isize), w * 4) };
                    let Some(dst) = out.get_mut(y * w * 4..(y + 1) * w * 4) else { break };
                    for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(line.as_chunks::<4>().0) {
                        *d = [s[2], s[1], s[0], 255];
                    }
                }
            };
            if let Ok(two) = buffer.cast::<IMF2DBuffer>() {
                let (mut row0, mut pitch) = (std::ptr::null_mut(), 0i32);
                unsafe { two.Lock2D(&mut row0, &mut pitch).ok()? };
                if !row0.is_null() {
                    copy(row0, pitch as isize);
                }
                unsafe { two.Unlock2D().ok()? };
            } else {
                let (mut data, mut len) = (std::ptr::null_mut(), 0u32);
                unsafe { buffer.Lock(&mut data, None, Some(&mut len)).ok()? };
                if !data.is_null() && len as usize >= w * h * 4 {
                    copy(data, (w * 4) as isize);
                }
                unsafe { buffer.Unlock().ok()? };
            }
            Some(VideoPicture { width: self.width, height: self.height, pixels: out })
        }
    }
}

#[cfg(not(windows))]
mod system {
    use std::path::Path;
    use std::process::Command;

    use tooncraft_core::{VideoFacts, VideoPicture};

    fn text(cmd: &mut Command) -> Option<String> {
        let out = cmd.output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn rate(s: &str) -> f64 {
        match s.split_once('/') {
            Some((n, d)) => n.trim().parse::<f64>().unwrap_or(0.0) / d.trim().parse::<f64>().unwrap_or(1.0).max(1e-9),
            None => s.trim().parse().unwrap_or(0.0),
        }
    }

    pub fn probe(path: &Path) -> Option<VideoFacts> {
        let video = text(
            Command::new("ffprobe")
                .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,r_frame_rate"])
                .args(["-show_entries", "format=duration", "-of", "default=noprint_wrappers=1"])
                .arg(path),
        )?;
        let get = |key: &str| video.lines().find_map(|l| l.strip_prefix(key).map(str::to_owned)).unwrap_or_default();
        let sound = text(
            Command::new("ffprobe")
                .args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0"])
                .arg(path),
        )
        .unwrap_or_default();
        Some(VideoFacts {
            width: get("width=").trim().parse().ok()?,
            height: get("height=").trim().parse().ok()?,
            fps: rate(&get("r_frame_rate=")),
            duration: get("duration=").trim().parse().unwrap_or(0.0),
            has_sound: !sound.trim().is_empty(),
        })
    }

    pub struct Reader {
        pub path: String,
        facts: VideoFacts,
    }

    impl Reader {
        pub fn open(path: &str) -> Option<Reader> {
            Some(Reader { path: path.to_owned(), facts: probe(Path::new(path))? })
        }

        pub fn picture(&mut self, seconds: f64) -> Option<VideoPicture> {
            let out = Command::new("ffmpeg")
                .args(["-v", "error", "-ss", &format!("{:.6}", seconds.max(0.0)), "-i", &self.path])
                .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
                .output()
                .ok()?;
            let (w, h) = (self.facts.width, self.facts.height);
            (out.status.success() && out.stdout.len() == w as usize * h as usize * 4).then_some(VideoPicture {
                width: w,
                height: h,
                pixels: out.stdout,
            })
        }
    }
}
