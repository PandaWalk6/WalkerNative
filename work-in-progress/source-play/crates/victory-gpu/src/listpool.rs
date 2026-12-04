//! (Engineer F, the one-second freezes) `VICTORY_LIST_BUFFER_POOL=1` (default off; named in `VICTORY_AB`, on and
//! off per phase): the buffers a list makes for one title copy, and lets go when it is reset, are kept by kind and
//! exact size and handed to the next copy of that size instead of a new committed resource each time.
//!
//! Two sites made 3 and 2 such buffers every frame, 144 of the ~158 committed creates a second in steady play
//! and ~83 ms a second of the translating threads (fault-sites\creates-in-play.md, run `fz-sites1-s-prison`):
//! [`crate::host::HostList::upload`] (the source of a title buffer -> texture copy) and the read-back buffer of a
//! texture -> buffer copy (`list::read_back`). A buffer goes back at the moment it was released before: when the
//! list's deferred work is dropped at its reset, after every submission of it has run ([`Held`]). At most
//! [`CAP_BYTES`] and [`CAP_EACH`] of one size are kept; a buffer given back past that is released as before. While
//! on, a line every 5 s gives the hits, the buffers made, kept and refused at the cap, and what is held.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

const NAME: &str = "VICTORY_LIST_BUFFER_POOL";
/// The most bytes the pool keeps.
const CAP_BYTES: u64 = 32 << 20;
/// The most buffers it keeps of one kind and size.
const CAP_EACH: usize = 32;

/// What a kept buffer is: its heap.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Kind {
    /// `Host::shared_buffer` (custom heap, mapped).
    Shared,
    /// `Host::upload_buffer` (mapped).
    Upload,
    /// `Host::read_back_buffer`.
    ReadBack,
}

/// Whether the pool is used now.
pub(crate) fn on() -> bool {
    #[cfg(all(windows, feature = "diagnostics"))]
    {
        static BIT: OnceLock<Option<u32>> = OnceLock::new();
        if let Some(bit) = *BIT.get_or_init(|| crate::ab::bit(NAME)) {
            return crate::ab::on(bit);
        }
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::switch::on(NAME))
}

/// The bookkeeping, apart from the buffers.
struct Pool<T> {
    free: HashMap<(Kind, u64), Vec<T>>,
    cap_bytes: u64,
    cap_each: usize,
    /// Held now.
    bytes: u64,
    count: usize,
    /// Since the last line: taken from the pool, asked for and not there (made), given back and kept, given back
    /// and refused at a cap.
    hits: u64,
    made: u64,
    kept: u64,
    refused: u64,
}

impl<T> Pool<T> {
    fn new(cap_bytes: u64, cap_each: usize) -> Self {
        Pool { free: HashMap::new(), cap_bytes, cap_each, bytes: 0, count: 0, hits: 0, made: 0, kept: 0, refused: 0 }
    }

    /// One of `kind` and `size`, if one is kept.
    fn take(&mut self, kind: Kind, size: u64) -> Option<T> {
        match self.free.get_mut(&(kind, size)).and_then(Vec::pop) {
            Some(t) => {
                self.bytes -= size;
                self.count -= 1;
                self.hits += 1;
                Some(t)
            }
            None => {
                self.made += 1;
                None
            }
        }
    }

    /// Keeps `t`; gives it back (to be released) past a cap.
    fn give(&mut self, kind: Kind, size: u64, t: T) -> Option<T> {
        let list = self.free.entry((kind, size)).or_default();
        if self.bytes + size > self.cap_bytes || list.len() >= self.cap_each {
            self.refused += 1;
            return Some(t);
        }
        list.push(t);
        self.bytes += size;
        self.count += 1;
        self.kept += 1;
        None
    }

    /// The line's numbers, and the window's counts started again.
    fn line(&mut self) -> String {
        let text = format!(
            "{} taken from the pool, {} made, {} kept at a list's reset, {} released at the cap; holds {} buffers, {} KiB in {} sizes (cap {} MiB, {} a size)",
            self.hits,
            self.made,
            self.kept,
            self.refused,
            self.count,
            self.bytes >> 10,
            self.free.values().filter(|v| !v.is_empty()).count(),
            self.cap_bytes >> 20,
            self.cap_each
        );
        (self.hits, self.made, self.kept, self.refused) = (0, 0, 0, 0);
        text
    }
}

/// A kept buffer: the resource and its mapping (0: none).
pub(crate) struct Buffer {
    pub(crate) resource: ID3D12Resource,
    pub(crate) data: usize,
}

static POOL: LazyLock<Mutex<Pool<Buffer>>> = LazyLock::new(|| Mutex::new(Pool::new(CAP_BYTES, CAP_EACH)));

/// A kept buffer of `kind` and `size`, if there is one (counted as made if not).
pub(crate) fn take(kind: Kind, size: u64) -> Option<Buffer> {
    let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let taken = pool.take(kind, size);
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::Instant::now();
    if last.is_none_or(|t| now.duration_since(t).as_secs() >= 5) {
        let first = last.is_none();
        *last = Some(now);
        let line = pool.line();
        drop(pool);
        if first {
            tracing::info!("list buffer pool on ({NAME}): {line}");
        } else {
            tracing::info!("list buffer pool in the last 5 s ({NAME}): {line}");
        }
    }
    taken
}

/// A list's hold on a buffer that goes to the pool when the hold is dropped (the list's reset), while the pool is
/// on; else it is released as before.
pub(crate) struct Held {
    kind: Kind,
    size: u64,
    buffer: Option<Buffer>,
}

impl Held {
    pub(crate) fn new(kind: Kind, size: u64, resource: ID3D12Resource, data: *mut u8) -> Held {
        Held { kind, size, buffer: Some(Buffer { resource, data: data as usize }) }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let Some(buffer) = self.buffer.take() else { return };
        if !on() {
            return;
        }
        let refused = POOL.lock().unwrap_or_else(|e| e.into_inner()).give(self.kind, self.size, buffer);
        // (Released outside the lock.)
        drop(refused);
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, Pool};

    #[test]
    fn an_empty_pool_counts_a_make() {
        let mut p: Pool<u32> = Pool::new(1 << 20, 4);
        assert_eq!(p.take(Kind::Shared, 256), None);
        assert_eq!((p.hits, p.made, p.count, p.bytes), (0, 1, 0, 0));
    }

    #[test]
    fn a_buffer_given_back_is_taken_by_its_kind_and_exact_size_only() {
        let mut p: Pool<u32> = Pool::new(1 << 20, 4);
        assert_eq!(p.give(Kind::ReadBack, 256, 7), None);
        assert_eq!((p.count, p.bytes, p.kept), (1, 256, 1));
        assert_eq!(p.take(Kind::ReadBack, 512), None);
        assert_eq!(p.take(Kind::Shared, 256), None);
        assert_eq!(p.take(Kind::ReadBack, 256), Some(7));
        assert_eq!((p.count, p.bytes, p.hits, p.made), (0, 0, 1, 2));
        assert_eq!(p.take(Kind::ReadBack, 256), None);
    }

    #[test]
    fn the_caps_refuse_and_hand_the_buffer_back() {
        let mut p: Pool<u32> = Pool::new(1000, 2);
        assert_eq!(p.give(Kind::Shared, 400, 1), None);
        assert_eq!(p.give(Kind::Shared, 400, 2), None);
        // Third of one size: over the per-size cap.
        assert_eq!(p.give(Kind::Shared, 400, 3), Some(3));
        // Another size: over the byte cap (800 + 300 > 1000).
        assert_eq!(p.give(Kind::Upload, 300, 4), Some(4));
        assert_eq!(p.give(Kind::Upload, 200, 5), None);
        assert_eq!((p.count, p.bytes, p.kept, p.refused), (3, 1000, 3, 2));
    }

    #[test]
    fn the_line_starts_the_window_again_and_keeps_what_is_held() {
        let mut p: Pool<u32> = Pool::new(1 << 20, 4);
        p.give(Kind::Shared, 1024, 1);
        p.take(Kind::Shared, 2048);
        let line = p.line();
        assert!(line.starts_with("0 taken from the pool, 1 made, 1 kept"), "{line}");
        assert!(line.contains("holds 1 buffers, 1 KiB in 1 sizes"), "{line}");
        assert_eq!((p.hits, p.made, p.kept, p.refused, p.count), (0, 0, 0, 0, 1));
    }
}
