use std::time::{Duration, Instant};

use parking_lot::Mutex;

use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A scripted stroke of three frames: each sample's time from coming to the frame that showed it
/// (20, 16; 40, 25, 20; 8 ms), the frames' times (5, 12, 7 ms), the queue's most (3), the stamps'
/// time over the stroke (30 ms on the processor, 6 on the GPU) come out as the line says them. A
/// sample taken in after a frame is gathered is the next frame's, another pointer's isn't the
/// stroke's, a frame gathered before the stroke isn't one of its frames, and a sample still
/// waiting as it ends isn't told.
#[test]
fn a_stroke_s_lag_is_told_from_its_samples_and_frames() {
    let mut lag = StrokeLag::default();
    // a frame gathered before the stroke began
    lag.gathered();
    lag.began(1, "pen", Some(("Pencil".to_owned(), 12.0)), (ms(100), ms(50)));
    lag.shown(0.001, ms(90));
    lag.taken(1, 0.000);
    lag.taken(1, 0.004);
    lag.queued(2);
    lag.gathered();
    // (after the frame is gathered: the next frame's; and another pointer's)
    lag.taken(1, 0.010);
    lag.taken(2, 0.011);
    lag.shown(0.020, ms(5));
    lag.taken(1, 0.025);
    lag.taken(1, 0.030);
    lag.queued(3);
    lag.gathered();
    lag.shown(0.050, ms(12));
    lag.taken(1, 0.060);
    lag.queued(1);
    lag.gathered();
    lag.shown(0.068, ms(7));
    // a frame shown again without being gathered isn't another, and a sample left waiting isn't told
    lag.shown(0.070, ms(100));
    lag.taken(1, 0.069);
    let words = lag.ended((ms(130), ms(56)));
    assert_eq!(
        words.as_deref(),
        Some(
            "“Pencil” at 12 px; pen to paint 20 ms median, 40 ms p95, 40 ms at most; 3 frames, 7.0 ms \
             median, 12 ms slowest; at most 3 samples waiting at once, 2.0 a frame; stamps 10 ms a frame \
             on the processor, 2.0 ms on the GPU"
        )
    );
    // forgotten: a finger's stroke no frame showed says so, and its stamps' time in all
    lag.began(3, "touch", None, (ms(0), ms(0)));
    lag.taken(3, 1.0);
    assert_eq!(
        lag.ended((ms(4), ms(0))).as_deref(),
        Some(
            "touch to paint: no sample shown while it was laid; no frame drawn while it was laid; at most 0 \
             samples waiting at once; stamps 4.0 ms on the processor, 0.0 ms on the GPU"
        )
    );
    // no stroke: nothing to tell
    assert_eq!(lag.ended((ms(0), ms(0))), None);
}

/// The middles are nearest-rank: the median of an even count is the lower middle one; none is 0.
#[test]
fn percentiles_are_nearest_rank() {
    assert_eq!(percentile(&mut [4.0, 1.0, 3.0, 2.0], 0.5), 2.0);
    assert_eq!(percentile(&mut [5.0, 1.0, 4.0, 2.0, 3.0], 0.5), 3.0);
    let mut hundred: Vec<f32> = (1..=100).rev().map(|k| k as f32).collect();
    assert_eq!(percentile(&mut hundred, 0.95), 95.0);
    assert_eq!(percentile(&mut [], 0.5), 0.0);
}

/// Watching a stroke costs well under a microsecond a sample, as the session does it (the lock
/// round each call, the stamps' clock read round a batch of stamps for each sample, a frame every
/// fourth sample), even in a debug build: the fastest of five strokes of 40 000 samples (a busy
/// spell slows one, not all). Working out the line of a stroke as long as it keeps whole (65 536
/// samples, a 240 Hz pen's four and a half minutes) takes a few milliseconds, once, as it ends.
#[test]
fn watching_a_stroke_costs_well_under_a_microsecond_a_sample() {
    const SAMPLES: u32 = 40_000;
    let lag = Mutex::new(StrokeLag::default());
    let mut fastest = Duration::MAX;
    for _ in 0..5 {
        lag.lock().began(1, "pen", Some(("Pencil".to_owned(), 12.0)), (Duration::ZERO, Duration::ZERO));
        let started = Instant::now();
        for k in 0..SAMPLES {
            let at = f64::from(k) / 240.0;
            let laying = Instant::now();
            lag.lock().taken(1, at);
            std::hint::black_box(laying.elapsed());
            if k % 4 == 3 {
                lag.lock().queued(4);
                lag.lock().gathered();
                lag.lock().shown(at + 0.008, ms(6));
            }
        }
        fastest = fastest.min(started.elapsed() / SAMPLES);
        let words = lag.lock().ended((ms(1000), Duration::ZERO)).unwrap_or_default();
        assert!(words.contains("10000 frames, 6.0 ms median"), "{words}");
        assert!(words.contains("at most 4 samples waiting at once, 4.0 a frame"), "{words}");
    }
    // the longest stroke kept whole, its line worked out
    lag.lock().began(1, "pen", None, (Duration::ZERO, Duration::ZERO));
    for k in 0..KEPT as u32 {
        let at = f64::from(k) / 240.0;
        let mut lag = lag.lock();
        lag.taken(1, at);
        lag.gathered();
        lag.shown(at + 0.004 + f64::from(k % 7) * 0.001, ms(u64::from(k % 11)));
    }
    let ending = Instant::now();
    let words = lag.lock().ended((Duration::ZERO, Duration::ZERO)).unwrap_or_default();
    let ended = ending.elapsed();
    eprintln!("watching a stroke: {fastest:?} a sample at the fastest; a {KEPT}-sample line worked out in {ended:?}");
    assert!(words.contains("pen to paint 7.0 ms median"), "{words}");
    assert!(fastest < Duration::from_micros(1), "{fastest:?} a sample");
    assert!(ended < Duration::from_millis(100), "{ended:?}");
}
