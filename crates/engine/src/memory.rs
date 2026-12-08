//! Large buffers (a file's pieces, a picture's pixels) asked of the system without risking the
//! process: a request the system refuses is counted and handed back as none, never an abort. Each
//! thread counts its own refusals, so whoever asked can tell "not enough memory" apart from a
//! damaged file.
//!
//! Where the app counts what its heap holds (its allocator telling [`heap_took`] and
//! [`heap_gave`]), long work that could take more than the device has (reading a large project)
//! looks at [`over_limit`] as it goes and stops cleanly past the limit set for it.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

// (const already: the lint misreads the Android target's thread locals)
#[allow(clippy::missing_const_for_thread_local)]
mod per_thread {
    use std::cell::Cell;

    thread_local! {
        /// The refusals on this thread so far.
        pub(super) static REFUSED: Cell<u64> = const { Cell::new(0) };
        /// Requests over this many bytes are refused on this thread (tests standing in for a
        /// device short of memory).
        pub(super) static MOST: Cell<u64> = const { Cell::new(u64::MAX) };
    }
}

use per_thread::{MOST, REFUSED};

/// Refusals on every thread so far.
static REFUSED_ALL: AtomicU64 = AtomicU64::new(0);

/// What the heap holds, as the app's allocator counts it, and whether it counts.
static HEAP: AtomicU64 = AtomicU64::new(0);
static COUNTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Past this many bytes in the heap, work that looks stops (see [`over_limit`]).
static LIMIT: AtomicU64 = AtomicU64::new(u64::MAX);

/// The blocks of a picture tile's size the heap holds (see [`tile_blocks`]).
static TILE_BLOCKS: AtomicU64 = AtomicU64::new(0);

/// The heap took `bytes` (an allocator's own call: no allocation in it).
#[inline]
pub fn heap_took(bytes: usize) {
    HEAP.fetch_add(bytes as u64, Ordering::Relaxed);
    COUNTED.store(true, Ordering::Relaxed);
    if bytes == crate::raster::TILE_BYTES {
        TILE_BLOCKS.fetch_add(1, Ordering::Relaxed);
    }
}

/// The heap gave back `bytes` (an allocator's own call).
#[inline]
pub fn heap_gave(bytes: usize) {
    HEAP.fetch_sub(bytes as u64, Ordering::Relaxed);
    if bytes == crate::raster::TILE_BYTES {
        TILE_BLOCKS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// How many blocks of a picture tile's size the heap holds now, where the app counts it: the
/// pictures' tiles (on Android the system's allocator keeps blocks of one size within a region of
/// their own, about 1.3 GB, and ends the app past it).
pub fn tile_blocks() -> u64 {
    TILE_BLOCKS.load(Ordering::Relaxed)
}

/// What the heap holds now, where the app counts it.
pub fn heap() -> Option<u64> {
    COUNTED.load(Ordering::Relaxed).then(|| HEAP.load(Ordering::Relaxed))
}

/// Work that looks stops once the heap holds more than `bytes` (none: no limit).
pub fn set_heap_limit(bytes: Option<u64>) {
    LIMIT.store(bytes.unwrap_or(u64::MAX), Ordering::Relaxed);
}

/// Whether the heap holds more than its limit (never where the app doesn't count it).
pub fn over_limit() -> bool {
    heap().is_some_and(|h| h > LIMIT.load(Ordering::Relaxed))
}

fn refuse() {
    REFUSED.with(|r| r.set(r.get() + 1));
    REFUSED_ALL.fetch_add(1, Ordering::Relaxed);
}

/// An empty vector with room for `len` bytes, or none (counted) when the system refuses it.
pub fn room(len: usize) -> Option<Vec<u8>> {
    if u64::try_from(len).unwrap_or(u64::MAX) > MOST.with(Cell::get) {
        refuse();
        return None;
    }
    let mut v = Vec::new();
    if v.try_reserve_exact(len).is_err() {
        refuse();
        return None;
    }
    Some(v)
}

/// `len` zero bytes, or none (counted) when the system refuses them.
pub fn zeroed(len: usize) -> Option<Vec<u8>> {
    let mut v = room(len)?;
    v.resize(len, 0);
    Some(v)
}

/// A copy of `bytes`, or none (counted) when the system refuses the room.
pub fn copy(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut v = room(bytes.len())?;
    v.extend_from_slice(bytes);
    Some(v)
}

/// The refusals on this thread so far (compare before and after a piece of work).
pub fn refused_here() -> u64 {
    REFUSED.with(Cell::get)
}

/// The refusals on every thread so far.
pub fn refused() -> u64 {
    REFUSED_ALL.load(Ordering::Relaxed)
}

/// Requests over `bytes` are refused on this thread from now on (none: as the system decides).
/// For tests standing in for a device short of memory.
pub fn refuse_over_here(bytes: Option<u64>) {
    MOST.with(|m| m.set(bytes.unwrap_or(u64::MAX)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_request_is_none_and_counted_on_its_thread() {
        let (here, all) = (refused_here(), refused());
        assert_eq!(zeroed(1000).map(|v| v.len()), Some(1000));
        assert_eq!(copy(b"abc").as_deref(), Some(&b"abc"[..]));
        refuse_over_here(Some(999));
        assert!(zeroed(1000).is_none() && copy(&[0; 1000]).is_none() && room(1000).is_none());
        assert!(room(999).is_some());
        assert_eq!(refused_here(), here + 3);
        assert!(refused() >= all + 3);
        // another thread asks as the system decides
        assert!(std::thread::spawn(|| zeroed(1000).is_some()).join().unwrap());
        refuse_over_here(None);
        assert!(zeroed(1000).is_some());
        // more than any system gives: refused, not an abort
        assert!(room(usize::MAX / 2).is_none());
        assert_eq!(refused_here(), here + 4);
    }
}
