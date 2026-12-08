use super::mix::{Piece, Volume, mix, mix_pcm};
use super::peaks::{BUCKET, Peaks};
use super::*;
use std::sync::Arc;

/// A sine of `hz` at `amp` for `frames` frames at `rate`, on `channels` channels (the right a
/// half-turn behind on two).
fn sine(rate: u32, channels: u16, hz: f64, amp: f32, frames: usize) -> Pcm {
    let mut s = Vec::with_capacity(frames * usize::from(channels));
    for n in 0..frames {
        let phase = 2.0 * std::f64::consts::PI * hz * n as f64 / f64::from(rate);
        s.push(to_i16(amp * phase.sin() as f32));
        if channels == 2 {
            s.push(to_i16(-amp * phase.sin() as f32));
        }
    }
    Pcm::new(rate, channels, s)
}

/// A sound holding `v` throughout.
fn level(rate: u32, v: f32, frames: usize) -> Pcm {
    Pcm::new(rate, 1, vec![to_i16(v); frames])
}

#[test]
fn sixteen_bit_samples_come_back_exactly() {
    for v in [i16::MIN, -1, 0, 1, 12345, i16::MAX] {
        assert_eq!(to_i16(from_i16(v)), v);
    }
    assert_eq!(to_i16(1.0), i16::MAX);
    assert_eq!(to_i16(-1.0), i16::MIN);
    assert_eq!(to_i16(2.5), i16::MAX);
    assert_eq!(to_i16(f32::NAN), 0);
}

#[test]
fn a_wav_file_reads_back_byte_for_byte() {
    let pcm = sine(44_100, 2, 440.0, 0.8, 4410);
    let file = wav::encode(&pcm);
    assert_eq!(file.len(), 44 + 4410 * 4);
    assert_eq!(&file[..4], b"RIFF");
    assert_eq!(u32::from_le_bytes(file[24..28].try_into().unwrap()), 44_100);
    let back = wav::decode(&file).unwrap();
    assert_eq!(back, pcm);
    assert_eq!(wav::encode(&back), file);
    assert_eq!(SoundType::sniff(&file), Some(SoundType::Wav));
    assert_eq!(decode(&file), Some(pcm));
}

fn wav_of(format: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
    let block = channels * bits / 8;
    let mut f = b"RIFF".to_vec();
    f.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    f.extend_from_slice(b"WAVEfmt ");
    f.extend_from_slice(&16u32.to_le_bytes());
    f.extend_from_slice(&format.to_le_bytes());
    f.extend_from_slice(&channels.to_le_bytes());
    f.extend_from_slice(&rate.to_le_bytes());
    f.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
    f.extend_from_slice(&block.to_le_bytes());
    f.extend_from_slice(&bits.to_le_bytes());
    // a chunk of another kind (odd-sized, padded) before the data
    f.extend_from_slice(b"LIST");
    f.extend_from_slice(&3u32.to_le_bytes());
    f.extend_from_slice(&[1, 2, 3, 0]);
    f.extend_from_slice(b"data");
    f.extend_from_slice(&(data.len() as u32).to_le_bytes());
    f.extend_from_slice(data);
    f
}

#[test]
fn wav_files_of_other_sample_kinds_read_as_16_bit() {
    // 8-bit (128 the middle), 24-bit, 32-bit floats; more channels folded into two
    let eight = wav::decode(&wav_of(1, 1, 8000, 8, &[128, 192, 64, 255])).unwrap();
    assert_eq!((eight.rate, eight.channels), (8000, 1));
    assert_eq!(eight.samples, vec![0, 16384, -16384, 32512]);
    let mut d = Vec::new();
    for v in [0x40_0000i32, -0x40_0000, 0x7F_FFFF] {
        d.extend_from_slice(&v.to_le_bytes()[..3]);
    }
    let twenty_four = wav::decode(&wav_of(1, 1, 48_000, 24, &d)).unwrap();
    assert_eq!(twenty_four.samples, vec![16384, -16384, 32767]);
    let mut d = Vec::new();
    for v in [0.5f32, -0.25, 2.0] {
        d.extend_from_slice(&v.to_le_bytes());
    }
    let float = wav::decode(&wav_of(3, 1, 48_000, 32, &d)).unwrap();
    assert_eq!(float.samples, vec![16384, -8192, 32767]);
    // four channels: (0.5, 0.25, -0.5, -0.25) → left (0.5 − 0.5) / 2, right (0.25 − 0.25) / 2
    let mut d = Vec::new();
    for v in [16384i16, 8192, -16384, -8192, 16384, 8192, 16384, 8192] {
        d.extend_from_slice(&v.to_le_bytes());
    }
    let four = wav::decode(&wav_of(1, 4, 22_050, 16, &d)).unwrap();
    assert_eq!(four.channels, 2);
    assert_eq!(four.samples, vec![0, 0, 16384, 8192]);
    // not a sound we read
    assert!(wav::decode(&wav_of(2, 1, 8000, 4, &[0; 8])).is_none());
    assert!(wav::decode(b"RIFF\0\0\0\0WAVE").is_none());
    assert!(decode(b"not a sound at all").is_none());
}

fn aiff_of(kind: &[u8; 4], compression: Option<&[u8; 4]>, channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
    let frames = data.len() as u32 / u32::from(channels * bits.div_ceil(8));
    let mut comm = Vec::new();
    comm.extend_from_slice(&channels.to_be_bytes());
    comm.extend_from_slice(&frames.to_be_bytes());
    comm.extend_from_slice(&bits.to_be_bytes());
    // 44100 as an 80-bit extended number
    comm.extend_from_slice(&[0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]);
    if let Some(c) = compression {
        comm.extend_from_slice(c);
        comm.extend_from_slice(&[0, 0]);
    }
    let mut body = kind.to_vec();
    body.extend_from_slice(b"COMM");
    body.extend_from_slice(&(comm.len() as u32).to_be_bytes());
    body.extend_from_slice(&comm);
    body.extend_from_slice(b"SSND");
    body.extend_from_slice(&(8 + data.len() as u32).to_be_bytes());
    body.extend_from_slice(&[0; 8]);
    body.extend_from_slice(data);
    let mut f = b"FORM".to_vec();
    f.extend_from_slice(&(body.len() as u32).to_be_bytes());
    f.extend_from_slice(&body);
    f
}

#[test]
fn aiff_files_read_either_way_round_and_floating() {
    let mut d = Vec::new();
    for v in [1000i16, -1000, 32767, -32768] {
        d.extend_from_slice(&v.to_be_bytes());
    }
    let file = aiff_of(b"AIFF", None, 2, 16, &d);
    assert_eq!(SoundType::sniff(&file), Some(SoundType::Aiff));
    let pcm = decode(&file).unwrap();
    assert_eq!((pcm.rate, pcm.channels), (44_100, 2));
    assert_eq!(pcm.samples, vec![1000, -1000, 32767, -32768]);
    let mut d = Vec::new();
    for v in [1000i16, -1000] {
        d.extend_from_slice(&v.to_le_bytes());
    }
    assert_eq!(aiff::decode(&aiff_of(b"AIFC", Some(b"sowt"), 1, 16, &d)).unwrap().samples, vec![1000, -1000]);
    let mut d = Vec::new();
    for v in [0.5f32, -0.125] {
        d.extend_from_slice(&v.to_be_bytes());
    }
    assert_eq!(aiff::decode(&aiff_of(b"AIFC", Some(b"fl32"), 1, 32, &d)).unwrap().samples, vec![16384, -4096]);
    assert!(aiff::decode(&aiff_of(b"AIFC", Some(b"ima4"), 1, 16, &[0; 4])).is_none());
}

#[test]
fn kinds_are_told_by_extension_and_by_their_bytes() {
    assert_eq!(SoundType::from_extension("WAV"), Some(SoundType::Wav));
    assert_eq!(SoundType::from_extension(".aif"), Some(SoundType::Aiff));
    assert_eq!(SoundType::from_extension("m4a"), Some(SoundType::M4a));
    assert_eq!(SoundType::from_extension("ogg"), None);
    assert_eq!(SoundType::sniff(b"fLaC\0\0\0\x22\0\0\0\0"), Some(SoundType::Flac));
    assert_eq!(SoundType::sniff(b"ID3\x04\0\0\0\0\0\0\0\0"), Some(SoundType::Mp3));
    assert_eq!(SoundType::sniff(b"\0\0\0\x20ftypM4A "), Some(SoundType::M4a));
    for t in SoundType::ALL {
        assert_eq!(SoundType::from_extension(t.extension()), Some(t));
    }
}

#[test]
fn sounds_are_read_between_their_samples() {
    let pcm = Pcm::new(4, 1, vec![0, 16384, -16384]);
    assert_eq!(pcm.seconds(), 0.75);
    assert_eq!(pcm.stereo_at(0.125), (0.25, 0.25));
    assert_eq!(pcm.stereo_at(0.375), (0.0, 0.0));
    assert_eq!(pcm.stereo_at(-0.1), (0.0, 0.0));
    // past the last sample it fades to nothing across one frame, then silence
    assert_eq!(pcm.stereo_at(0.625), (-0.25, -0.25));
    assert_eq!(pcm.stereo_at(0.75), (0.0, 0.0));
    assert_eq!(pcm.slice(1, 5).samples, vec![16384, -16384]);
}

#[test]
fn two_pieces_add_up_at_known_samples() {
    let a = Arc::new(level(48_000, 0.25, 48_000));
    let b = Arc::new(level(48_000, 0.5, 48_000));
    let pieces = [
        Piece { pcm: a.clone(), at: 0.0, from: 0.0, length: 1.0, volume: Volume::plain(1.0) },
        Piece { pcm: b.clone(), at: 0.5, from: 0.0, length: 1.0, volume: Volume::plain(1.0) },
    ];
    let out = mix(&pieces, 48_000, 1, 0.0, 96_000);
    assert_eq!(out.len(), 96_000);
    assert_eq!(out[12_000], 0.25);
    assert_eq!(out[23_999], 0.25);
    assert_eq!(out[24_000], 0.75);
    assert_eq!(out[47_999], 0.75);
    assert_eq!(out[48_000], 0.5);
    assert_eq!(out[71_999], 0.5);
    assert_eq!(out[72_000], 0.0);
    // stereo: both sides; from later on the timeline
    let out = mix(&pieces, 48_000, 2, 0.75, 4);
    assert_eq!(out, vec![0.75; 8]);
    // half volume halves it; too loud is held at 1
    let quiet = [Piece { volume: Volume::plain(0.5), ..pieces[1].clone() }];
    assert_eq!(mix(&quiet, 48_000, 1, 0.5, 1), vec![0.25]);
    let loud = [Piece { volume: Volume::plain(3.0), ..pieces[1].clone() }];
    assert_eq!(mix(&loud, 48_000, 1, 0.5, 1), vec![1.0]);
}

#[test]
fn a_piece_starts_into_its_sound_and_stops_where_it_ends() {
    // a ramp: frame n holds n / 32768 at 1000 frames a second
    let ramp = Arc::new(Pcm::new(1000, 1, (0..1000).map(|n| n as i16).collect()));
    // placed at 2 s, from 0.25 s into the sound, for 0.5 s
    let p = [Piece { pcm: ramp.clone(), at: 2.0, from: 0.25, length: 0.5, volume: Volume::plain(1.0) }];
    let out = mix_pcm(&p, 1000, 1, 1.5, 1003);
    assert_eq!(out.samples[499], 0);
    assert_eq!(out.samples[500], 250);
    assert_eq!(out.samples[999], 749);
    assert_eq!(out.samples[1000], 0);
    // a piece longer than what is left of the sound stops at the sound's end
    let p = [Piece { pcm: ramp.clone(), at: 0.0, from: 0.9, length: 5.0, volume: Volume::plain(1.0) }];
    let out = mix_pcm(&p, 1000, 1, 0.0, 200);
    assert_eq!(out.samples[99], 999);
    assert_eq!(out.samples[100], 0);
}

#[test]
fn another_rate_is_read_between_samples() {
    // a 1 kHz sine at 44.1 kHz heard at 48 kHz: frame 12 is 0.25 ms in, a quarter turn: the top
    let s = Arc::new(sine(44_100, 1, 1000.0, 0.5, 4410));
    let p = [Piece { pcm: s.clone(), at: 0.0, from: 0.0, length: 0.1, volume: Volume::plain(1.0) }];
    let out = mix(&p, 48_000, 1, 0.0, 48);
    assert!((out[12] - 0.5).abs() < 0.002, "{}", out[12]);
    assert!(out[24].abs() < 0.004, "{}", out[24]);
    assert!((out[36] + 0.5).abs() < 0.002, "{}", out[36]);
}

#[test]
fn a_keyed_volume_runs_straight_between_frames() {
    let v = Volume { rate: 24.0, values: vec![0.0, 1.0, 0.5], skip: 0.0 };
    assert_eq!(v.at(0.0), 0.0);
    assert_eq!(v.at(1.0 / 48.0), 0.5);
    assert_eq!(v.at(1.0 / 24.0), 1.0);
    assert_eq!(v.at(1.5 / 24.0), 0.75);
    assert_eq!(v.at(10.0), 0.5);
    let a = Arc::new(level(48_000, 0.5, 48_000));
    let p = [Piece { pcm: a.clone(), at: 0.0, from: 0.0, length: 1.0, volume: v }];
    let out = mix(&p, 48_000, 1, 0.0, 4000);
    // 1/48 s is frame 1000
    assert_eq!(out[1000], 0.25);
    assert_eq!(out[2000], 0.5);
}

#[test]
fn a_waveform_summary_keeps_each_buckets_extremes() {
    let mut s = vec![0i16; BUCKET * 10];
    s[5] = 1000;
    s[BUCKET * 3 + 7] = -8192;
    s[BUCKET * 9 + 1] = 16384;
    let pcm = Pcm::new(BUCKET as u32 * 4, 1, s);
    let p = Peaks::of(&pcm);
    assert_eq!(p.buckets.len(), 10);
    assert_eq!(p.buckets[0], (0, 1000));
    assert_eq!(p.buckets[3], (-8192, 0));
    assert_eq!(p.buckets[1], (0, 0));
    assert_eq!(p.seconds(), 2.5);
    // four buckets a second: the first second in two columns, then past the end
    let c = p.columns(0.0, 1.0, 2);
    assert_eq!(c, vec![(0.0, from_i16(1000)), (-0.25, 0.0)]);
    let c = p.columns(2.0, 3.0, 2);
    assert_eq!(c, vec![(0.0, 0.5), (0.0, 0.0)]);
    // a column narrower than a bucket still shows its bucket
    let c = p.columns(0.75, 0.80, 3);
    assert_eq!(c, vec![(-0.25, 0.0); 3]);
    // stereo: both channels count
    let st = Pcm::new(1000, 2, vec![100, -200, 300, 50]);
    assert_eq!(Peaks::of(&st).buckets, vec![(-200, 300)]);
    assert_eq!(p.columns(0.0, 1.0, 0), Vec::<(f32, f32)>::new());
}

#[test]
fn many_channels_fold_into_two_and_odd_values_are_safe() {
    let p = Pcm::from_f32(1000, 3, &[0.5, 0.25, 0.5]);
    assert_eq!(p.channels, 2);
    assert_eq!(p.samples, vec![16384, 8192]);
    let p = Pcm::new(0, 7, vec![1, 2, 3]);
    assert_eq!((p.rate, p.channels, p.frames()), (1, 1, 3));
    let p = Pcm::new(10, 2, vec![1, 2, 3]);
    assert_eq!(p.samples, vec![1, 2]);
    let nothing = Arc::new(Pcm::default());
    let piece = [Piece { pcm: nothing.clone(), at: 0.0, from: 0.0, length: 1.0, volume: Volume::plain(1.0) }];
    assert_eq!(mix(&piece, 0, 0, 0.0, 3), vec![0.0; 3]);
    let odd = [Piece { pcm: nothing.clone(), at: f64::NAN, from: 0.0, length: 1.0, volume: Volume::plain(1.0) }];
    assert_eq!(mix(&odd, 48_000, 2, 0.0, 2), vec![0.0; 4]);
    assert_eq!(mix(&piece, 48_000, 2, f64::INFINITY, 1), vec![0.0; 2]);
}

#[test]
fn pieces_add_up_without_passing_either_end_in_order() {
    // +0.75, +0.75, −0.75: the second addition held at 1, the third takes it to 0.25
    let up = Arc::new(level(1000, 0.75, 10));
    let down = Arc::new(level(1000, -0.75, 10));
    let piece =
        |pcm: &Arc<Pcm>| Piece { pcm: pcm.clone(), at: 0.0, from: 0.0, length: 1.0, volume: Volume::plain(1.0) };
    let out = mix(&[piece(&up), piece(&up), piece(&down)], 1000, 1, 0.0, 1);
    assert_eq!(out, vec![0.25]);
    // in another order the sum stays within: −0.75 + 0.75 + 0.75 = 0.75
    let out = mix(&[piece(&down), piece(&up), piece(&up)], 1000, 1, 0.0, 1);
    assert_eq!(out, vec![0.75]);
    // a piece turned past 1 on its own is held at 1 before it is added
    let loud = Piece { volume: Volume::plain(2.0), ..piece(&up) };
    assert_eq!(mix(&[loud, piece(&down)], 1000, 1, 0.0, 1), vec![0.25]);
}

#[test]
fn volumes_are_decibels_silent_from_minus_thirty() {
    assert_eq!(gain(0.0), 1.0);
    assert!((gain(-6.0) - 0.501_187).abs() < 1e-5);
    assert!((gain(10.0) - 3.162_278).abs() < 1e-5);
    assert!((gain(-29.9) - 0.031_989).abs() < 1e-5);
    assert_eq!(gain(-30.0), 0.0);
    assert_eq!(gain(-45.0), 0.0);
    assert_eq!(gain(f32::NAN), 1.0);
}

#[test]
fn a_sound_is_taken_to_another_rate_between_its_samples() {
    // a second at 48 kHz of a 1 kHz sine becomes 44 100 frames; its quarter turn still at the top
    let s = sine(48_000, 2, 1000.0, 0.5, 48_000);
    let r = s.resampled(RATE);
    assert_eq!((r.rate, r.channels, r.frames()), (44_100, 2, 44_100));
    // 0.25 ms in: frame 11.025 at 44.1 kHz; frame 11 is close
    let (l, rr) = r.frame(11);
    assert!((l - 0.5 * (2.0 * std::f32::consts::PI * 11.0 / 44.1).sin()).abs() < 0.002, "{l}");
    assert!((rr + l).abs() < 1e-4);
    assert_eq!(s.resampled(48_000), s);
}
