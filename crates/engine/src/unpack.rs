//! Unpacking the pictures a file left packed (see [`crate::raster::Raster::packed`]) on worker
//! threads: ahead of need, as the project opens, or at once when one is wanted on the screen and
//! isn't ready (a clear picture of its size shows in its place meanwhile).
//!
//! The pictures count against a budget of memory (set from the device's: see [`set_budget`]),
//! packed and unpacked: the packed bytes stay (nothing else holds them), so the unpacked pictures
//! have what is left ([`limit`], never under [`LEAST_UNPACKED`]). Past it, those not drawn in the
//! frame shown now are let go of, the least recently read first, until they take half of it;
//! they stay packed, so they are unpacked again when next wanted, nothing of them lost.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError, Weak};

use crate::raster::{Packed, Raster};

/// The most the pictures unpacked may take (bytes), on a device with memory to spare.
pub const MOST_BUDGET: u64 = 1_000_000_000;

/// The least the unpacked pictures are given, however much the packed ones take (a few whole
/// pictures).
pub const LEAST_UNPACKED: u64 = 64 << 20;

static BUDGET: AtomicU64 = AtomicU64::new(MOST_BUDGET);

/// The bytes the packed pictures alive hold.
static PACKED: AtomicU64 = AtomicU64::new(0);

/// The frame clock: moved on as each frame is drawn (see [`next_frame`]); the pictures drawn in
/// the frame shown now are stamped with it.
static NOW: AtomicU64 = AtomicU64::new(1);

/// The clock each read of a packed picture is stamped with (the least recently read go first).
static TICK: AtomicU64 = AtomicU64::new(1);

/// How often unpacking was refused for want of memory.
static REFUSED: AtomicU64 = AtomicU64::new(0);

/// How many pictures have been let go of to keep within the budget.
static LET_GO: AtomicU64 = AtomicU64::new(0);

/// The pictures unpacked, as they came (each looked at again when the budget is passed), and the
/// bytes they took then.
#[derive(Default)]
struct Held {
    list: Vec<Weak<Packed>>,
    bytes: u64,
}

fn held() -> std::sync::MutexGuard<'static, Held> {
    static HELD: OnceLock<Mutex<Held>> = OnceLock::new();
    HELD.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// The bytes the pictures may take from now on, packed and unpacked (letting go of what is past
/// it now).
pub fn set_budget(bytes: u64) {
    BUDGET.store(bytes, Ordering::Relaxed);
    let limit = limit();
    let mut h = held();
    if h.bytes > limit {
        let_go_down_to(&mut h, limit / 2, false);
    }
}

/// The bytes the pictures may take, packed and unpacked.
pub fn budget() -> u64 {
    BUDGET.load(Ordering::Relaxed)
}

/// The bytes the packed pictures alive hold.
pub fn packed_bytes() -> u64 {
    PACKED.load(Ordering::Relaxed)
}

/// The bytes the unpacked pictures may take: the budget less what the packed ones hold, at least
/// [`LEAST_UNPACKED`] (or the whole budget, if it is less).
pub fn limit() -> u64 {
    let budget = budget();
    budget.saturating_sub(packed_bytes()).max(budget.min(LEAST_UNPACKED))
}

pub(crate) fn packed_made(bytes: u64) {
    PACKED.fetch_add(bytes, Ordering::Relaxed);
}

pub(crate) fn packed_gone(bytes: u64) {
    // (each picture takes off what it put on: never below nothing)
    PACKED.fetch_sub(bytes, Ordering::Relaxed);
}

/// The bytes the pictures unpacked take now (each still unpacked counted once).
pub fn held_bytes() -> u64 {
    let mut h = held();
    sweep(&mut h);
    h.bytes
}

/// The bytes left for unpacking (see [`limit`]).
pub fn room() -> u64 {
    limit().saturating_sub(held_bytes())
}

/// The frame clock now (see [`next_frame`]).
pub fn now() -> u64 {
    NOW.load(Ordering::Relaxed)
}

/// The next stamp for a read.
pub(crate) fn tick() -> u64 {
    TICK.fetch_add(1, Ordering::Relaxed)
}

/// A frame is being drawn: the pictures read from now on are those it shows (never let go of
/// until another frame is drawn).
pub fn next_frame() {
    NOW.fetch_add(1, Ordering::Relaxed);
}

/// How often unpacking a picture was refused for want of memory so far (it showed clear, to be
/// tried again).
pub fn short_of_memory() -> u64 {
    REFUSED.load(Ordering::Relaxed)
}

/// How many pictures have been let go of to keep within the budget so far.
pub fn let_go_count() -> u64 {
    LET_GO.load(Ordering::Relaxed)
}

pub(crate) fn refused() {
    REFUSED.fetch_add(1, Ordering::Relaxed);
}

/// `p` was unpacked: counted, and past the budget the least recently drawn let go of.
pub(crate) fn unpacked(p: &Arc<Packed>) {
    let mut h = held();
    h.list.push(Arc::downgrade(p));
    h.bytes += p.unpacked_bytes();
    let limit = limit();
    if h.bytes > limit {
        let_go_down_to(&mut h, limit / 2, false);
    }
}

/// Lets go of every picture unpacked but not drawn in the frame shown now (the system is short of
/// memory); the bytes they took.
pub fn let_go_unused() -> u64 {
    let mut h = held();
    let before = {
        sweep(&mut h);
        h.bytes
    };
    let_go_down_to(&mut h, 0, true);
    before.saturating_sub(h.bytes)
}

/// Drops from the list what is gone or packed again (and anything listed twice), and counts the
/// bytes of the rest.
fn sweep(h: &mut Held) {
    let mut seen = HashSet::new();
    let mut bytes = 0;
    h.list.retain(|w| {
        let Some(p) = w.upgrade() else { return false };
        if !p.is_unpacked() || !seen.insert(Arc::as_ptr(&p)) {
            return false;
        }
        bytes += p.unpacked_bytes();
        true
    });
    h.bytes = bytes;
}

/// Lets go of pictures not drawn in the frame shown now, the least recently read first, until they
/// take `goal` bytes or none of those is left (`all`: every one of them, whatever they take).
fn let_go_down_to(h: &mut Held, goal: u64, all: bool) {
    sweep(h);
    let now = now();
    let mut candidates: Vec<(u64, Arc<Packed>)> =
        h.list.iter().filter_map(Weak::upgrade).filter(|p| p.drawn() < now).map(|p| (p.used(), p)).collect();
    candidates.sort_by_key(|(used, _)| *used);
    for (_, p) in candidates {
        if !all && h.bytes <= goal {
            break;
        }
        let bytes = p.unpacked_bytes();
        if p.let_go() {
            h.bytes = h.bytes.saturating_sub(bytes);
            LET_GO.fetch_add(1, Ordering::Relaxed);
        }
    }
    sweep(h);
}

/// The most workers unpacking at once.
pub const MOST_WORKERS: usize = 8;

/// The pictures waiting, how many are being unpacked, and how many workers there are.
#[derive(Default)]
struct Queue {
    waiting: VecDeque<Arc<Packed>>,
    busy: usize,
    workers: usize,
}

struct Pool {
    queue: Mutex<Queue>,
    wake: Condvar,
}

fn pool() -> &'static Pool {
    static POOL: OnceLock<Pool> = OnceLock::new();
    POOL.get_or_init(|| Pool { queue: Mutex::new(Queue::default()), wake: Condvar::new() })
}

/// Unpacks `pictures` on the workers, in order (`urgent`: before those already waiting); those
/// unpacked already are left out.
pub fn unpack_soon(pictures: Vec<Arc<Packed>>, urgent: bool) {
    let p = pool();
    let Ok(mut q) = p.queue.lock() else { return };
    let fresh = pictures.into_iter().filter(|x| !x.is_unpacked());
    if urgent {
        for x in fresh.collect::<Vec<_>>().into_iter().rev() {
            q.waiting.push_front(x);
        }
    } else {
        q.waiting.extend(fresh);
    }
    let wanted =
        std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, MOST_WORKERS).min(q.waiting.len());
    while q.workers < wanted {
        let spawned = std::thread::Builder::new().name("unpack".into()).spawn(work);
        if spawned.is_err() {
            break;
        }
        q.workers += 1;
    }
    drop(q);
    p.wake.notify_all();
}

fn work() {
    let p = pool();
    loop {
        let next = {
            let Ok(mut q) = p.queue.lock() else { return };
            loop {
                if let Some(x) = q.waiting.pop_front() {
                    q.busy += 1;
                    break x;
                }
                q = match p.wake.wait(q) {
                    Ok(q) => q,
                    Err(_) => return,
                };
            }
        };
        // (one nothing holds but the queue any more isn't wanted: a symbol's picture of a frame
        // since left, a project closed)
        if Arc::strong_count(&next) > 1 {
            Packed::unpack(&next);
        }
        drop(next);
        if let Ok(mut q) = p.queue.lock() {
            q.busy -= 1;
        }
    }
}

/// Whether pictures wait to be unpacked or are being unpacked now (the screen is drawn again as
/// they come).
pub fn unpacking() -> bool {
    pool().queue.lock().is_ok_and(|q| !q.waiting.is_empty() || q.busy > 0)
}

/// `pixels` when its pixels are there (kept until another frame is drawn); else a clear picture
/// of its size in its place, and it unpacked as soon as a worker is free (drawing it can't wait).
pub fn ready_or_placeholder(pixels: &Raster) -> &Raster {
    if pixels.is_unpacked() {
        pixels.mark_drawn();
        return pixels;
    }
    if let Some(p) = pixels.packed_part() {
        unpack_soon(vec![p], true);
    }
    placeholder(pixels.width(), pixels.height())
}

/// `pixels`, unpacked now if they weren't (kept until another frame is drawn): for a frame that
/// shows whole or not at all.
pub fn ready_now(pixels: &Raster) -> &Raster {
    pixels.mark_drawn();
    if let Some(p) = pixels.packed_part() {
        Packed::unpack(&p);
    }
    pixels
}

/// Unpacks `pictures` on the workers (those waiting already go after them) and waits for them
/// all.
pub fn unpack_now(pictures: Vec<Arc<Packed>>) {
    let wanted: Vec<Arc<Packed>> = pictures.into_iter().filter(|p| !p.is_unpacked()).collect();
    unpack_soon(wanted.clone(), true);
    // (helping out on this thread: a picture the workers are on waits for them, under its lock)
    for p in wanted {
        Packed::unpack(&p);
    }
}

/// A clear picture of `width` × `height`, made once a size and kept.
fn placeholder(width: u32, height: u32) -> &'static Raster {
    static MADE: OnceLock<Mutex<HashMap<(u32, u32), &'static Raster>>> = OnceLock::new();
    let made = MADE.get_or_init(Mutex::default);
    let Ok(mut m) = made.lock() else {
        static ONE: OnceLock<Raster> = OnceLock::new();
        return ONE.get_or_init(|| Raster::new(1, 1));
    };
    m.entry((width, height)).or_insert_with(|| Box::leak(Box::new(Raster::new(width, height))))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::raster::PackedSource;
    use crate::texture::{Texture, encode};

    /// A packed picture of `side`² pixels of grey `shade`.
    fn packed(side: u16, shade: u8) -> Raster {
        let px = [shade, shade, shade, 255].repeat(usize::from(side) * usize::from(side));
        let bytes = encode(&Texture { width: side, height: side, pixels: px }).unwrap();
        let source = PackedSource { bytes: Arc::new(bytes), at: (0, 0), area: (side.into(), side.into()) };
        Raster::packed(side.into(), side.into(), source)
    }

    /// Past the budget, the pictures not drawn now are let go of, the least recently drawn first,
    /// down to half of it; the frame's own stay, and those let go read the same again.
    #[test]
    fn past_the_budget_the_least_recently_drawn_are_let_go_of_down_to_half() {
        let pictures: Vec<Raster> = (0..8u8).map(|k| packed(64, 20 * k + 10)).collect();
        let each = 64 * 64 * 4;
        let mut h = Held::default();
        // drawn in turn, one frame each: picture k last drawn at frame k
        for r in &pictures {
            next_frame();
            assert_eq!(r.pixel(1, 1)[3], 255);
            r.mark_drawn();
            h.list.push(Arc::downgrade(&r.packed_part().unwrap()));
        }
        sweep(&mut h);
        assert_eq!(h.bytes, 8 * each);
        // a budget of 6: down to 3, the oldest going first; the last drawn (this frame's) stays
        let_go_down_to(&mut h, 3 * each, false);
        let kept: Vec<bool> = pictures.iter().map(Raster::is_unpacked).collect();
        assert_eq!(kept, [false, false, false, false, false, true, true, true]);
        assert_eq!(h.bytes, 3 * each);
        // the frame shown now keeps its pictures whatever they take
        let_go_down_to(&mut h, 0, false);
        let kept: Vec<bool> = pictures.iter().map(Raster::is_unpacked).collect();
        assert_eq!(kept, [false, false, false, false, false, false, false, true]);
        // those let go read as they did (read, not drawn: they may go again, the least recently
        // read first)
        assert_eq!(pictures[0].pixel(5, 5), [10, 10, 10, 255]);
        assert_eq!(pictures[1].pixel(5, 5), [30, 30, 30, 255]);
        assert_eq!(pictures[2].pixel(5, 5), [50, 50, 50, 255]);
        // (listed again as they are unpacked again, as `unpacked` lists them)
        h.list.extend(pictures[..3].iter().map(|r| Arc::downgrade(&r.packed_part().unwrap())));
        let_go_down_to(&mut h, 3 * each, false);
        let kept: Vec<bool> = pictures.iter().map(Raster::is_unpacked).collect();
        assert_eq!(kept, [false, true, true, false, false, false, false, true]);
        assert_eq!(pictures[0].pixel(5, 5), [10, 10, 10, 255]);
        // drawn in a new frame: the others go, it stays
        next_frame();
        let _ = ready_or_placeholder(&pictures[0]);
        h.list.push(Arc::downgrade(&pictures[0].packed_part().unwrap()));
        let_go_down_to(&mut h, 0, true);
        let kept: Vec<bool> = pictures.iter().map(Raster::is_unpacked).collect();
        assert_eq!(kept, [true, false, false, false, false, false, false, false]);
        assert_eq!(h.bytes, each);
    }

    /// Pictures asked for now are all unpacked when the call returns.
    #[test]
    fn pictures_asked_for_now_are_there_when_asked() {
        let pictures: Vec<Raster> = (0..6u8).map(|k| packed(100, k)).collect();
        unpack_now(pictures.iter().filter_map(Raster::packed_part).collect());
        assert!(pictures.iter().all(Raster::is_unpacked));
    }
}
