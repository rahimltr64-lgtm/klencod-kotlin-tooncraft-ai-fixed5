//! What the speakers play: the scene's pieces of sound mixed from where playback is, kept in step
//! with the frames, and a frame's worth of sound while scrubbing.
//!
//! The interface's sound output pulls samples from a [`SoundOut`] on its own thread; the deck it
//! reads is set by the editor as playback starts, loops, stops and as the frame is moved by hand.
//! Its clock is the scene's time in seconds: playback from frame `f` at the clip's rate (whole or
//! not) starts at `(f − 1) / rate`, as the picture does, ahead by the output's latency (what is played now is heard
//! that much later), and wraps where the picture wraps.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use tooncraft_engine::audio::mix::{Piece, Volume, mix};
use tooncraft_engine::audio::{self, AudioUse, VOLUME};
use tooncraft_engine::groups;
use tooncraft_engine::playback::LoopMode;
use tooncraft_engine::project::{Clip, DrawingLayer, Id, Project};

/// The output's channels.
pub const CHANNELS: u16 = 2;
/// The rate the output runs at unless the interface says otherwise: the sounds' own.
pub const DEFAULT_RATE: u32 = audio::RATE;

/// The pieces of sound scene `clip` of `project` plays over all its frames (see [`pieces_in`]).
pub fn pieces(project: &Project, clip: &Clip) -> Vec<Piece> {
    pieces_in(project, clip, 1, clip.length())
}

/// Whether `clip` has sound: a sound row of its own or in a symbol its drawings show, however deep
/// (muted or not).
pub fn has_sound(project: &Project, clip: &Clip) -> bool {
    fn any(project: &Project, clip: &Clip, chain: &mut Vec<Id>) -> bool {
        if clip.layers.iter().any(|r| r.sound) {
            return true;
        }
        let used = clip.layers.iter().flat_map(|r| &r.drawings).flat_map(|d| &d.layers);
        let mut used: Vec<Id> = used.filter_map(|l| l.symbol.as_ref().map(|u| u.clip)).collect();
        used.sort_unstable();
        used.dedup();
        for id in used {
            if chain.contains(&id) || chain.len() > MOST_NESTED {
                continue;
            }
            let Some(s) = project.symbol(id) else { continue };
            chain.push(id);
            let found = any(project, &s.clip, chain);
            chain.pop();
            if found {
                return true;
            }
        }
        false
    }
    any(project, clip, &mut vec![clip.id])
}

/// How deep symbols inside symbols are heard.
const MOST_NESTED: usize = 8;

/// How far apart two times may be and still be one (seconds).
const SAME_TIME: f64 = 1e-6;

/// The pieces of sound scene `clip` of `project` plays over its frames `first..=last` (from 1),
/// as each frame hears them. A frame hears, for one frame's time from its start:
/// - each sound row that shows then (not muted, not hidden, the groups round it showing) from
///   where its drawing is at the frame the row shows (looping groups round it applied): frame
///   `f` of a drawing from `s` with offset `o` from `(f − s + o) / fps` seconds into its sound;
/// - what the symbols its picture rows show hear (not muted), at the frame of their clip they are
///   at then: at the clip's own rate between frames, one clip frame a frame, as Time keys say,
///   round and round or back and forth; the sound itself always runs at its own speed.
///
/// Where one frame's sound runs on into the next's they are one piece; where it jumps (a loop
/// starting over, a symbol at another rate, a Time key) each frame's sound is a piece of its own,
/// one frame long.
pub fn pieces_in(project: &Project, clip: &Clip, first: u32, last: u32) -> Vec<Piece> {
    let mut hearing = Hearing { project, rows: HashMap::new() };
    let mut out = Vec::new();
    if !hearing.audible(clip) {
        return out;
    }
    let rate = clip.rate();
    let seconds = 1.0 / rate;
    let mut open: HashMap<Vec<Id>, Open> = HashMap::new();
    let mut slices = Vec::new();
    for frame in first.max(1)..=last {
        slices.clear();
        hearing.slices(clip, f64::from(frame), seconds, &mut vec![clip.id], &mut Vec::new(), &mut slices);
        for s in slices.drain(..) {
            match open.get_mut(&s.voice) {
                Some(o) if o.until == frame && (o.next_from - s.from).abs() < SAME_TIME => {
                    o.frames += 1;
                    o.until = frame.saturating_add(1);
                    o.next_from = s.from + seconds;
                    o.gains.push(s.gains.1);
                }
                _ => {
                    let new = Open {
                        pcm: s.pcm,
                        start: frame,
                        frames: 1,
                        until: frame.saturating_add(1),
                        from: s.from,
                        next_from: s.from + seconds,
                        gains: vec![s.gains.0, s.gains.1],
                    };
                    if let Some(done) = open.insert(s.voice, new) {
                        out.push(done.piece(rate));
                    }
                }
            }
        }
        // voices not heard on this frame end
        let ended: Vec<Vec<Id>> = open.iter().filter(|(_, o)| o.until <= frame).map(|(k, _)| k.clone()).collect();
        for k in ended {
            if let Some(done) = open.remove(&k) {
                out.push(done.piece(rate));
            }
        }
    }
    out.extend(open.into_values().map(|o| o.piece(rate)));
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// One frame's sound of one sound layer: which (the symbol layers it is heard through, then its
/// own), where in its sound it starts, and its gain at the frame's start and end.
struct Slice {
    voice: Vec<Id>,
    pcm: Arc<audio::Pcm>,
    from: f64,
    gains: (f32, f32),
}

/// A piece being gathered, frame by frame.
struct Open {
    pcm: Arc<audio::Pcm>,
    /// Its first scene frame, how many it runs for and the frame it would go on at.
    start: u32,
    frames: u32,
    until: u32,
    /// Where in the sound it starts, and where it would go on.
    from: f64,
    next_from: f64,
    /// Its gain at the start of each of its frames and at the end of the last.
    gains: Vec<f32>,
}

impl Open {
    fn piece(self, rate: f64) -> Piece {
        let first = self.gains.first().copied().unwrap_or(1.0);
        let volume = if self.gains.iter().all(|g| *g == first) {
            Volume::plain(first)
        } else {
            Volume { rate, values: self.gains, skip: 0.0 }
        };
        Piece {
            pcm: self.pcm,
            at: f64::from(self.start.max(1) - 1) / rate,
            from: self.from,
            length: f64::from(self.frames) / rate,
            volume,
        }
    }
}

/// What a walk through the clips knows: for each clip met, the rows of it that can be heard.
struct Hearing<'a> {
    project: &'a Project,
    rows: HashMap<Id, Vec<bool>>,
}

impl Hearing<'_> {
    /// Whether anything in `clip` can be heard (see [`Hearing::heard_rows`]).
    fn audible(&mut self, clip: &Clip) -> bool {
        self.heard_rows(clip, &mut vec![clip.id]).iter().any(|h| *h)
    }

    /// Which rows of `clip` can be heard: sound rows that aren't muted and rows holding symbols
    /// whose clips can be, shown with every group round them (a clip already in `chain`, or deeper
    /// than [`MOST_NESTED`], can't be).
    fn heard_rows(&mut self, clip: &Clip, chain: &mut Vec<Id>) -> Vec<bool> {
        if let Some(rows) = self.rows.get(&clip.id) {
            return rows.clone();
        }
        let mut rows = Vec::with_capacity(clip.layers.len());
        for (i, row) in clip.layers.iter().enumerate() {
            let shown = row.visible
                && groups::ancestors(&clip.layers, i).iter().all(|&g| clip.layers.get(g).is_some_and(|r| r.visible));
            let heard = shown
                && if row.sound {
                    !row.muted
                } else if row.is_group() || chain.len() > MOST_NESTED {
                    false
                } else {
                    let used: Vec<Id> = row
                        .drawings
                        .iter()
                        .flat_map(|d| &d.layers)
                        .filter_map(|l| l.symbol.as_ref().filter(|u| l.visible && !u.muted).map(|u| u.clip))
                        .collect();
                    let mut any = false;
                    for id in used {
                        if any || chain.contains(&id) {
                            continue;
                        }
                        let Some(s) = self.project.symbol(id) else { continue };
                        chain.push(id);
                        any = self.heard_rows(&s.clip, chain).iter().any(|h| *h);
                        chain.pop();
                    }
                    any
                };
            rows.push(heard);
        }
        self.rows.insert(clip.id, rows.clone());
        rows
    }

    /// What `clip` hears at its frame `frame` (from 1, not whole between frames) for `seconds`,
    /// heard through the symbol layers `voice` names.
    fn slices(
        &mut self,
        clip: &Clip,
        frame: f64,
        seconds: f64,
        chain: &mut Vec<Id>,
        voice: &mut Vec<Id>,
        out: &mut Vec<Slice>,
    ) {
        let heard = self.heard_rows(clip, chain);
        if !heard.iter().any(|h| *h) {
            return;
        }
        let fps = clip.rate();
        let whole = if frame.is_finite() { frame.floor().clamp(1.0, f64::from(u32::MAX)) } else { 1.0 };
        let part = (frame - whole).clamp(0.0, 1.0);
        // the frame each row shows, its looping groups applied
        let times = if clip.layers.iter().any(|r| r.is_group()) {
            clip.row_frames(whole as u32)
        } else {
            vec![Some(whole as u32); clip.layers.len()]
        };
        for ((row, time), heard) in clip.layers.iter().zip(times).zip(heard) {
            let Some(at) = time.filter(|_| heard) else { continue };
            let Some(d) = row.drawings.iter().find(|d| d.covers(at)) else { continue };
            let local = f64::from(at - d.start) + part;
            for l in &d.layers {
                if row.sound {
                    let Some(a) = &l.audio else { continue };
                    let sound = self.project.sounds.iter().find(|s| s.id == a.sound);
                    let Some(pcm) = sound.and_then(|s| s.pcm.clone()) else { continue };
                    voice.push(l.id);
                    out.push(Slice {
                        voice: voice.clone(),
                        pcm,
                        from: (local + f64::from(a.offset)) / fps,
                        gains: (gain_at(l, a, local), gain_at(l, a, local + seconds * fps)),
                    });
                    voice.pop();
                    continue;
                }
                let Some(u) = l.symbol.as_ref().filter(|u| l.visible && !u.muted) else { continue };
                if chain.contains(&u.clip) || chain.len() > MOST_NESTED {
                    continue;
                }
                let Some(s) = self.project.symbol(u.clip) else { continue };
                let f = u.time_at(&l.keyframes, local, clip.rate(), s.clip.rate(), s.clip.length());
                chain.push(u.clip);
                voice.push(l.id);
                self.slices(&s.clip, f, seconds, chain, voice, out);
                voice.pop();
                chain.pop();
            }
        }
    }
}

/// Sound layer `l`'s gain `local` frames into its drawing (not whole): its volume, or its keys'
/// gains at the whole frames round it, straight between them.
fn gain_at(l: &DrawingLayer, a: &AudioUse, local: f64) -> f32 {
    let Some(c) = l.keyframes.channel(VOLUME).filter(|c| !c.keys.is_empty()) else { return audio::gain(a.volume) };
    let x = if local.is_finite() { local.max(0.0) } else { 0.0 };
    let i = x.floor();
    let g = |f: f64| audio::gain(c.float_at(f as i64).unwrap_or(a.volume));
    let (g0, g1) = (g(i), g(i + 1.0));
    g0 + (g1 - g0) * (x - i) as f32
}

/// Where the deck is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Run {
    /// Nothing to play.
    Still,
    /// Playing from `at` (scene seconds) up to `hi`, then round to `lo` again, or back and forth
    /// (silent on the way back, which doesn't show the ends twice: a `frame` shorter), or
    /// stopping; `back` is what is left of the way back.
    Playing { at: f64, lo: f64, hi: f64, looping: Option<LoopMode>, back: f64, frame: f64 },
    /// A frame's worth while scrubbing: from `at` to `end`.
    Snippet { at: f64, end: f64 },
}

/// The mixer the output reads.
#[derive(Debug)]
pub struct Deck {
    rate: u32,
    latency: f64,
    pieces: Vec<Piece>,
    run: Run,
}

impl Default for Deck {
    fn default() -> Deck {
        Deck { rate: DEFAULT_RATE, latency: 0.0, pieces: Vec::new(), run: Run::Still }
    }
}

impl Deck {
    /// Plays `pieces` from scene time `at` (seconds), within `lo..hi`, looping as `looping` says,
    /// the frames `frame` seconds long.
    pub fn play(&mut self, pieces: Vec<Piece>, at: f64, lo: f64, hi: f64, looping: Option<LoopMode>, frame: f64) {
        self.pieces = pieces;
        let at = (at + self.latency).max(0.0);
        self.run = Run::Playing { at, lo, hi: hi.max(lo), looping, back: 0.0, frame: frame.max(0.0) };
        // ahead of the end by the latency: wrapped as the picture will be
        self.settle();
    }

    /// Plays one frame's worth (`seconds`) of `pieces` from scene time `at`.
    pub fn snippet(&mut self, pieces: Vec<Piece>, at: f64, seconds: f64) {
        self.pieces = pieces;
        self.run = Run::Snippet { at, end: at + seconds.max(0.0) };
    }

    /// Plays nothing.
    pub fn stop(&mut self) {
        self.run = Run::Still;
    }

    /// The pieces while playing goes on (after an edit).
    pub fn set_pieces(&mut self, pieces: Vec<Piece>) {
        self.pieces = pieces;
    }

    pub fn is_playing(&self) -> bool {
        self.run != Run::Still
    }

    /// Where the deck is in the scene, seconds (none while still).
    pub fn position(&self) -> Option<f64> {
        match self.run {
            Run::Still => None,
            Run::Playing { at, .. } | Run::Snippet { at, .. } => Some(at),
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// The output's rate (frames a second) and how long what it is given takes to be heard.
    pub fn set_output(&mut self, rate: u32, latency: f64) {
        self.rate = rate.clamp(8_000, 192_000);
        self.latency = if latency.is_finite() { latency.clamp(0.0, 1.0) } else { 0.0 };
    }

    /// A start past the end wraps (or stops) as the picture would.
    fn settle(&mut self) {
        if let Run::Playing { at, lo, hi, looping: Some(LoopMode::Normal), frame, .. } = self.run
            && at >= hi
            && hi > lo
        {
            let span = hi - lo;
            let at = lo + (at - lo) % span;
            self.run = Run::Playing { at, lo, hi, looping: Some(LoopMode::Normal), back: 0.0, frame };
        }
    }

    /// The next `frames` frames, two channels interleaved.
    pub fn render(&mut self, frames: usize) -> Vec<f32> {
        let rate = f64::from(self.rate.max(1));
        let mut out = Vec::with_capacity(frames * usize::from(CHANNELS));
        let mut left = frames;
        // each turn plays up to the next place something changes
        for _ in 0..64 {
            if left == 0 {
                break;
            }
            match self.run {
                Run::Still => break,
                Run::Snippet { at, end } => {
                    let n = (((end - at) * rate).round().max(0.0) as usize).min(left);
                    out.extend(mix(&self.pieces, self.rate, CHANNELS, at, n));
                    left -= n;
                    let at = at + n as f64 / rate;
                    self.run = if n == 0 || at >= end - 0.5 / rate { Run::Still } else { Run::Snippet { at, end } };
                }
                Run::Playing { at, lo, hi, looping, back, frame } if back > 0.0 => {
                    // on the way back: silence for as long as it takes
                    let n = ((back * rate).round().max(0.0) as usize).min(left);
                    out.resize(out.len() + n * usize::from(CHANNELS), 0.0);
                    left -= n;
                    let back = (back - n as f64 / rate).max(0.0);
                    let back = if back < 0.5 / rate { 0.0 } else { back };
                    self.run = Run::Playing { at, lo, hi, looping, back, frame };
                }
                Run::Playing { at, lo, hi, looping, frame, .. } => {
                    let n = (((hi - at) * rate).ceil().max(0.0) as usize).min(left);
                    out.extend(mix(&self.pieces, self.rate, CHANNELS, at, n));
                    left -= n;
                    let at = at + n as f64 / rate;
                    if at < hi - 1e-9 {
                        self.run = Run::Playing { at, lo, hi, looping, back: 0.0, frame };
                        continue;
                    }
                    let over = at - hi;
                    self.run = match looping {
                        Some(LoopMode::Normal) => Run::Playing { at: lo + over, lo, hi, looping, back: 0.0, frame },
                        // back to the second frame, silent for as long as the way back shows
                        Some(LoopMode::Boomerang) => {
                            let back = (hi - lo - frame).max(0.0);
                            Run::Playing { at: lo + frame + over, lo, hi, looping, back, frame }
                        }
                        None => Run::Still,
                    };
                }
            }
        }
        out.resize(frames * usize::from(CHANNELS), 0.0);
        out
    }
}

/// Keeps the deck in step with the editor: after each command it compares where playback is with
/// where it was.
#[derive(Debug, Default)]
pub(crate) struct SoundSync {
    pub(crate) out: Arc<SoundOut>,
    last: Option<crate::editor::sound::Cue>,
    /// The project's revision the deck's pieces were taken at.
    revision: u64,
    /// The Audio Recording sheet, while it is open.
    pub(crate) recorder: Option<Recorder>,
}

impl SoundSync {
    /// Starts, stops or scrubs the deck as the editor has moved since last time (`scrub`: Settings'
    /// Play Audio While Scrubbing).
    pub(crate) fn sync(&mut self, editor: &crate::editor::Editor, scrub: bool) {
        let cue = editor.sound_cue();
        let Some(last) = self.last.replace(cue) else { return };
        let frame_seconds = tooncraft_engine::playback::frame_time(cue.rate);
        let at = f64::from(cue.frame.max(1) - 1) * frame_seconds;
        let same_place = (cue.scene, cue.open) == (last.scene, last.open);
        if cue.playing && (!last.playing || !same_place) {
            let (lo, hi) = cue.range;
            let (lo, hi) = (f64::from(lo.max(1) - 1) * frame_seconds, f64::from(hi.max(1)) * frame_seconds);
            self.out.deck.lock().play(editor.sound_pieces(), at, lo, hi, cue.looping, frame_seconds);
            self.revision = editor.revision();
        } else if cue.playing {
            // edits while playing are heard at once
            if editor.revision() != self.revision {
                self.revision = editor.revision();
                self.out.deck.lock().set_pieces(editor.sound_pieces());
            }
        } else if last.playing {
            // stopped at the end, the deck plays the last frame out; paused, it stops
            let ended = cue.looping.is_none() && cue.frame == cue.range.1 && same_place;
            if !ended {
                self.out.deck.lock().stop();
            }
        } else if scrub && same_place && cue.frame != last.frame {
            self.out.deck.lock().snippet(editor.sound_pieces_at(cue.frame), at, frame_seconds);
        }
    }
}

/// The Audio Recording sheet's stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum RecordingStage {
    /// Asking the system for the microphone.
    WaitingForPermission,
    /// Refused: the alert says so, the button stays off.
    Denied,
    /// Ready: the red button starts recording.
    Ready,
    Recording,
}

/// The meters' cells, and where their colours change: green below 40, yellow below 56, red on.
pub const METER_CELLS: u32 = 64;
pub const METER_YELLOW_FROM: u32 = 40;
pub const METER_RED_FROM: u32 = 56;
/// The meters' colours, and how faint an unlit cell is.
pub const METER_GREEN: u32 = 0x97D58B;
pub const METER_YELLOW: u32 = 0xE9BB72;
pub const METER_RED: u32 = 0xF46767;
pub const METER_UNLIT_ALPHA: f32 = 0.2;

/// Cell `i`'s colour (0xRRGGBB) of a meter.
#[uniffi::export]
pub fn meter_colour(i: u32) -> u32 {
    if i >= METER_RED_FROM {
        METER_RED
    } else if i >= METER_YELLOW_FROM {
        METER_YELLOW
    } else {
        METER_GREEN
    }
}

/// The cells a level (0..1 of full scale) lights.
pub fn meter_lit(level: f32) -> u32 {
    if level.is_finite() { ((level.clamp(0.0, 1.0) * METER_CELLS as f32) as u32).min(METER_CELLS) } else { 0 }
}

/// What the Audio Recording sheet shows.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct RecordingView {
    pub stage: RecordingStage,
    /// The name field: the clip's name, "Recording…" while recording (then not editable).
    pub name: String,
    pub name_editable: bool,
    /// Each meter's lit cells (left channel, right).
    pub left: u32,
    pub right: u32,
    /// The round button: on once the microphone is allowed; showing stop while recording.
    pub button_enabled: bool,
    pub recording: bool,
}

/// The Audio Recording sheet: its stage, the name typed, what has been recorded (at the
/// microphone's rate and channels, made a 44.1 kHz stereo sound at the end) and the latest levels.
#[derive(Debug)]
pub(crate) struct Recorder {
    pub stage: RecordingStage,
    pub name: String,
    pub samples: Vec<i16>,
    pub rate: u32,
    pub channels: u16,
    pub levels: [f32; 2],
}

impl Recorder {
    pub(crate) fn new() -> Recorder {
        Recorder {
            stage: RecordingStage::WaitingForPermission,
            name: crate::editor::sound::UNNAMED.to_owned(),
            samples: Vec::new(),
            rate: audio::RATE,
            channels: 2,
            levels: [0.0; 2],
        }
    }

    /// The microphone's answer.
    pub(crate) fn permission(&mut self, granted: bool) {
        if self.stage == RecordingStage::WaitingForPermission {
            self.stage = if granted { RecordingStage::Ready } else { RecordingStage::Denied };
        }
    }

    pub(crate) fn start(&mut self) -> bool {
        if self.stage != RecordingStage::Ready {
            return false;
        }
        self.samples.clear();
        self.stage = RecordingStage::Recording;
        true
    }

    /// More of the microphone (`channels` interleaved at `rate`; the first push sets them): kept,
    /// and each channel's level (the root mean square of what came; one channel on both meters)
    /// for the meters.
    pub(crate) fn push(&mut self, samples: &[i16], rate: u32, channels: u16) {
        if self.stage != RecordingStage::Recording || channels == 0 {
            return;
        }
        if self.samples.is_empty() {
            (self.rate, self.channels) = (rate.max(1), channels);
        }
        self.samples.extend_from_slice(samples);
        let n_ch = usize::from(self.channels.max(1));
        for (c, level) in self.levels.iter_mut().enumerate() {
            let (sum, n) = samples
                .iter()
                .skip(c.min(n_ch - 1))
                .step_by(n_ch)
                .fold((0f64, 0usize), |(s, n), v| (s + (f64::from(*v) / 32768.0).powi(2), n + 1));
            *level = if n == 0 { 0.0 } else { (sum / n as f64).sqrt() as f32 };
        }
    }

    /// What was recorded, as the sound taken in: 44.1 kHz, two channels.
    pub(crate) fn sound(&self) -> audio::Pcm {
        let n = usize::from(self.channels.max(1));
        let floats: Vec<f32> = self.samples.iter().map(|v| audio::from_i16(*v)).collect();
        let pcm = audio::Pcm::from_f32(self.rate, self.channels, &floats);
        let stereo = if n == 1 {
            audio::Pcm::new(pcm.rate, 2, pcm.samples.iter().flat_map(|v| [*v, *v]).collect())
        } else {
            pcm
        };
        stereo.resampled(audio::RATE)
    }

    pub(crate) fn view(&self) -> RecordingView {
        let recording = self.stage == RecordingStage::Recording;
        let [left, right] = self.levels;
        RecordingView {
            stage: self.stage,
            name: if recording { "Recording\u{2026}".to_owned() } else { self.name.clone() },
            name_editable: !recording,
            left: if recording { meter_lit(left) } else { 0 },
            right: if recording { meter_lit(right) } else { 0 },
            button_enabled: matches!(self.stage, RecordingStage::Ready | RecordingStage::Recording),
            recording,
        }
    }
}

/// The sound output's side of the deck: the interface's audio thread pulls samples from it,
/// without waiting on the editor.
#[derive(Debug, Default, uniffi::Object)]
pub struct SoundOut {
    pub(crate) deck: Arc<Mutex<Deck>>,
}

#[uniffi::export]
impl SoundOut {
    /// The output's rate (frames a second) and its latency (seconds from being given a sample to
    /// it being heard).
    pub fn set_output(&self, rate: u32, latency: f64) {
        self.deck.lock().set_output(rate, latency);
    }

    /// The next `frames` frames to play: two channels interleaved, 16-bit little-endian (silence
    /// when there is nothing to play).
    pub fn render(&self, frames: u32) -> Vec<u8> {
        let out = self.render_f32(frames);
        out.iter().flat_map(|v| audio::to_i16(*v).to_le_bytes()).collect()
    }

    /// Whether anything is playing (the output may rest while nothing is).
    pub fn active(&self) -> bool {
        self.deck.lock().is_playing()
    }

    pub fn rate(&self) -> u32 {
        self.deck.lock().rate()
    }
}

impl SoundOut {
    /// The next `frames` frames to play, two channels interleaved, −1..1.
    pub fn render_f32(&self, frames: u32) -> Vec<f32> {
        self.deck.lock().render(frames.min(1 << 16) as usize)
    }
}

#[cfg(test)]
mod tests;
