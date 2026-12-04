//! (Round 22) Measured cuts of the translating threads' work (THIN, `victory-list-0..3`; `fault-sites\thin-profile.md`),
//! each behind its own switch, off by default, each A/B-able by name with `VICTORY_AB` (diagnostics builds; the
//! switch's bit is looked up once, then read as `crate::ab::pick` reads it):
//!
//! - `VICTORY_THIN_KEEP=1`: the per-list containers (`draw::State`, `host::Deferred`) are emptied in place and keep
//!   their capacity (up to [`ONE_CAP`] a container, [`ALL_CAP`] an object), and the states of lists that ran are
//!   kept for the next submitted list (`draw::State::spare`/`give_back`), so a list's maps and vectors are not made
//!   anew for each of ~222 lists a frame. Profile: ~31 thread-ms a frame of allocator work and heap-lock waits.
//! - `VICTORY_HASH_WORDS=1`: `host::AddressHash` hashes keys 8 bytes a round with a folded multiply (it hashed a
//!   byte a round); tables pick the function when they are made, so no table mixes the two. Placed-texture lookups
//!   (`resource::texture_at`, behind the table memo's checks) are answered from a per-thread front of earlier
//!   answers (that table only grows). Profile: ~14 thread-ms a frame.
//! - `VICTORY_BUFFER_VIEW_CACHE=1|verify`: buffer views are kept across lists in a per-thread CPU-only heap
//!   (`descriptor::host::BufViews`); `verify` makes each would-be hit the old way too, compares the descriptor
//!   bytes, counts what differs and uses the fresh one. Profile: ~25 thread-ms a frame.
//! - `VICTORY_RETIRE_BATCH=1`: resources the slot holds let go on a translating thread go into the global `RETIRED`
//!   line together, once per translated chunk, not under its lock once per slot.
//!
//! A meter line per change every 5 s ([`line`]) whenever any of them is set or named in `VICTORY_AB`.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// A switch: its name, its bit among the `VICTORY_AB` ones, its own value.
struct Switch {
    name: &'static str,
    #[cfg(feature = "diagnostics")]
    bit: OnceLock<Option<u32>>,
    env: OnceLock<u8>,
    verify: bool,
}

impl Switch {
    const fn new(name: &'static str, verify: bool) -> Switch {
        Switch {
            name,
            #[cfg(feature = "diagnostics")]
            bit: OnceLock::new(),
            env: OnceLock::new(),
            verify,
        }
    }

    /// 0 off, 1 on, 2 verify.
    #[inline]
    fn mode(&'static self) -> u8 {
        #[cfg(feature = "diagnostics")]
        if let Some(bit) = *self.bit.get_or_init(|| crate::ab::bit(self.name)) {
            if !crate::ab::on(bit) {
                return 0;
            }
            return self.own().max(1);
        }
        self.own()
    }

    fn own(&'static self) -> u8 {
        *self.env.get_or_init(|| {
            match std::env::var(self.name).as_deref() {
                Ok("1") => 1,
                Ok("verify") if self.verify => 2,
                _ => 0,
            }
        })
    }

    /// The switch's line, said once at the first meter line (logging is up by then).
    fn announce(&'static self) {
        #[cfg(feature = "diagnostics")]
        let switched = crate::ab::bit(self.name).is_some();
        #[cfg(not(feature = "diagnostics"))]
        let switched = false;
        let mode = self.own();
        if mode != 0 || switched {
            tracing::warn!(
                "ROUND 22 SWITCH ON: {}={}{} (round22.rs; meter lines 'round22 ...' every 5 s)",
                self.name,
                ["0", "1", "verify"][usize::from(mode)],
                if switched { ", turned on and off by VICTORY_AB" } else { "" }
            );
        }
    }

    fn asked(&'static self) -> bool {
        #[cfg(feature = "diagnostics")]
        if crate::ab::bit(self.name).is_some() {
            return true;
        }
        self.own() != 0
    }
}

static KEEP_SWITCH: Switch = Switch::new("VICTORY_THIN_KEEP", false);
static HASH_SWITCH: Switch = Switch::new("VICTORY_HASH_WORDS", false);
static VIEW_SWITCH: Switch = Switch::new("VICTORY_BUFFER_VIEW_CACHE", true);
static RETIRE_SWITCH: Switch = Switch::new("VICTORY_RETIRE_BATCH", false);

/// `VICTORY_THIN_KEEP=1`.
#[inline]
pub(crate) fn thin_keep() -> bool {
    KEEP_SWITCH.mode() != 0
}

/// `VICTORY_HASH_WORDS=1`.
#[inline]
pub(crate) fn hash_words() -> bool {
    HASH_SWITCH.mode() != 0
}

/// `VICTORY_BUFFER_VIEW_CACHE`: 0 off, 1 on, 2 verify.
#[inline]
pub(crate) fn buffer_view_cache() -> u8 {
    VIEW_SWITCH.mode()
}

/// `VICTORY_RETIRE_BATCH=1`.
#[inline]
pub(crate) fn retire_batch() -> bool {
    RETIRE_SWITCH.mode() != 0
}

/// Whether the round's meters count: any of its switches set or named in `VICTORY_AB`.
#[inline]
pub(crate) fn meter() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        cfg!(feature = "diagnostics")
            && [&KEEP_SWITCH, &HASH_SWITCH, &VIEW_SWITCH, &RETIRE_SWITCH].iter().any(|s| s.asked())
    })
}

/// `0..4096`, for a table's slots made whole (`draw::State::tables`) without a vector a table.
pub(crate) static IOTA: [u32; 4096] = {
    let mut a = [0u32; 4096];
    let mut i = 0;
    while i < a.len() {
        a[i] = i as u32;
        i += 1;
    }
    a
};

/// The bytes one container keeps over a reset ([`Keep`]); more and it goes, as before.
pub(crate) const ONE_CAP: usize = 256 << 10;
/// The bytes one object (a list's state, its deferred work) keeps over a reset.
pub(crate) const ALL_CAP: usize = 1 << 20;

/// (`VICTORY_THIN_KEEP`) Moves emptied containers of an old object into a new one, capacity and all: `to` is the
/// new one's (empty, nothing allocated), `from` the old one's, emptied here and left holding `to`'s.
#[derive(Default)]
pub(crate) struct Keep {
    bytes: usize,
    shrunk: u64,
}

impl Keep {
    pub(crate) fn vec<T>(&mut self, to: &mut Vec<T>, from: &mut Vec<T>) {
        from.clear();
        let bytes = from.capacity() * size_of::<T>();
        if bytes <= ONE_CAP {
            self.bytes += bytes;
            std::mem::swap(to, from);
        } else {
            self.shrunk += 1;
        }
    }

    /// `same`: the two tables hash alike (`host::AddressBuild` of the same mode; std's are always kept).
    pub(crate) fn map<K, V, S>(
        &mut self,
        to: &mut std::collections::HashMap<K, V, S>,
        from: &mut std::collections::HashMap<K, V, S>,
        same: bool,
    ) {
        from.clear();
        let bytes = from.capacity() * (size_of::<(K, V)>() + 1);
        if same && bytes <= ONE_CAP {
            self.bytes += bytes;
            std::mem::swap(to, from);
        } else if from.capacity() > 0 {
            self.shrunk += 1;
        }
    }

    pub(crate) fn set<K, S>(&mut self, to: &mut std::collections::HashSet<K, S>, from: &mut std::collections::HashSet<K, S>, same: bool) {
        from.clear();
        let bytes = from.capacity() * (size_of::<K>() + 1);
        if same && bytes <= ONE_CAP {
            self.bytes += bytes;
            std::mem::swap(to, from);
        } else if from.capacity() > 0 {
            self.shrunk += 1;
        }
    }

    /// Whether what was kept stays under [`ALL_CAP`]; counted.
    pub(crate) fn within(&self) -> bool {
        let ok = self.bytes <= ALL_CAP;
        if meter() {
            KEEP[K_RESETS_KEPT].fetch_add(1, Relaxed);
            KEEP[K_SHRUNK].fetch_add(self.shrunk, Relaxed);
            KEEP[K_BYTES].fetch_add(self.bytes as u64, Relaxed);
            if !ok {
                KEEP[K_OVER].fetch_add(1, Relaxed);
            }
        }
        ok
    }
}

// --- VICTORY_THIN_KEEP counters ---------------------------------------------------------------------------------
pub(crate) const K_STATE_KEPT: usize = 0;
pub(crate) const K_STATE_OLD: usize = 1;
pub(crate) const K_STATE_NS_KEPT: usize = 2;
pub(crate) const K_STATE_NS_OLD: usize = 3;
pub(crate) const K_SPARE_TAKEN: usize = 4;
pub(crate) const K_SPARE_NONE: usize = 5;
pub(crate) const K_SPARE_GIVEN: usize = 6;
pub(crate) const K_SPARE_DROPPED: usize = 7;
pub(crate) const K_SHRUNK: usize = 8;
pub(crate) const K_OVER: usize = 9;
pub(crate) const K_NOT_CLEAN: usize = 10;
pub(crate) const K_DEF_KEPT: usize = 11;
pub(crate) const K_DEF_OLD: usize = 12;
pub(crate) const K_DEF_NS_KEPT: usize = 13;
pub(crate) const K_DEF_NS_OLD: usize = 14;
pub(crate) const K_BYTES: usize = 15;
pub(crate) const K_RESETS_KEPT: usize = 16;
const K_N: usize = 17;
pub(crate) static KEEP: [AtomicU64; K_N] = [const { AtomicU64::new(0) }; K_N];

// --- THIN chunks (all modes, with the meter on) -----------------------------------------------------------------
static THIN: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// A chunk translated on a THIN thread: list calls, nanoseconds, blocks asked of the allocator on the way.
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(crate) fn chunk(calls: u64, ns: u64, allocs: u64) {
    THIN[0].fetch_add(1, Relaxed);
    THIN[1].fetch_add(calls, Relaxed);
    THIN[2].fetch_add(ns, Relaxed);
    THIN[3].fetch_add(allocs, Relaxed);
}

// --- VICTORY_HASH_WORDS counters --------------------------------------------------------------------------------
pub(crate) const H_FRONT_HIT: usize = 0;
pub(crate) const H_FRONT_MISS: usize = 1;
pub(crate) const H_MEMO_ONCE: usize = 2;
const H_N: usize = 3;
pub(crate) static HASH: [AtomicU64; H_N] = [const { AtomicU64::new(0) }; H_N];

// --- VICTORY_BUFFER_VIEW_CACHE counters (per thread, flushed into these) ---------------------------------------
pub(crate) const B_LOOK: usize = 0;
pub(crate) const B_FAST: usize = 1;
pub(crate) const B_SLOW: usize = 2;
pub(crate) const B_NEW: usize = 3;
pub(crate) const B_VIEW: usize = 4;
pub(crate) const B_COPY: usize = 5;
pub(crate) const B_DEAD: usize = 6;
pub(crate) const B_OWN: usize = 7;
pub(crate) const B_FAIL: usize = 8;
pub(crate) const B_NO_ROOM: usize = 9;
pub(crate) const B_EVICT: usize = 10;
pub(crate) const B_SWEEP: usize = 11;
pub(crate) const B_FULL: usize = 12;
pub(crate) const B_NS_HIT: usize = 13;
pub(crate) const B_HITS_TIMED: usize = 14;
pub(crate) const B_NS_MAKE: usize = 15;
pub(crate) const B_MAKES_TIMED: usize = 16;
pub(crate) const B_VERIFY: usize = 17;
pub(crate) const B_DIFF_BYTES: usize = 18;
pub(crate) const B_DIFF_RES: usize = 19;
pub(crate) const B_NS_VERIFY_MAKE: usize = 20;
pub(crate) const B_INSERT: usize = 21;
pub(crate) const B_REMOVE: usize = 22;
pub(crate) const B_N: usize = 23;
pub(crate) static VIEWS: [AtomicU64; B_N] = [const { AtomicU64::new(0) }; B_N];
/// Entries kept now over all threads (inserts less removals since the start).
static VIEW_ENTRIES: AtomicU64 = AtomicU64::new(0);
/// The cap of a thread's cache, for the line.
pub(crate) static VIEW_PAIRS: AtomicU64 = AtomicU64::new(0);

/// Adds a thread's counts.
pub(crate) fn views_add(counts: &mut [u64; B_N]) {
    for (sum, n) in VIEWS.iter().zip(counts.iter_mut()) {
        if *n != 0 {
            sum.fetch_add(std::mem::take(n), Relaxed);
        }
    }
}

// --- VICTORY_RETIRE_BATCH counters ------------------------------------------------------------------------------
pub(crate) const R_BATCHED: usize = 0;
pub(crate) const R_FLUSHES: usize = 1;
pub(crate) const R_DIRECT: usize = 2;
pub(crate) const R_NS_FLUSH: usize = 3;
pub(crate) const R_NS_DIRECT: usize = 4;
const R_N: usize = 5;
pub(crate) static RETIRE: [AtomicU64; R_N] = [const { AtomicU64::new(0) }; R_N];

fn take<const N: usize>(a: &[AtomicU64; N]) -> [f64; N] {
    std::array::from_fn(|i| a[i].swap(0, Relaxed) as f64)
}

fn ratio(a: f64, b: f64) -> f64 {
    if b > 0.0 { a / b } else { 0.0 }
}

/// Hashing 4,096 table-memo-like keys (address, 32 descriptor bytes, kind, stores, depth) with each function: ns a
/// key, and the fullest of 1,024 buckets by the low bits (4 on average; a hash that leaves low bits alone piles up).
fn hash_bench() -> [(f64, u32); 2] {
    use std::hash::BuildHasher;
    let keys: Vec<(u64, [u64; 4], u8, bool, usize)> = (0..4096u64)
        .map(|i| (0x2_0000_0000 + i * 32, [0x5745_4956 | (i << 32), 7, 0, 0], (i % 5) as u8, i % 3 == 0, 0))
        .collect();
    [false, true].map(|words| {
        let build = crate::host::AddressBuild::with(words);
        let began = std::time::Instant::now();
        let mut acc = 0u64;
        for _ in 0..4 {
            for k in &keys {
                acc ^= build.hash_one(std::hint::black_box(k));
            }
        }
        std::hint::black_box(acc);
        let ns = began.elapsed().as_nanos() as f64 / (4.0 * keys.len() as f64);
        let mut buckets = [0u32; 1024];
        for k in &keys {
            buckets[(build.hash_one(k) & 1023) as usize] += 1;
        }
        (ns, buckets.iter().copied().max().unwrap_or(0))
    })
}

/// Every 1 s with the frame-rate line (`host.rs`); says its lines every 5 s.
pub(crate) fn line(frames: f64) {
    if !meter() {
        return;
    }
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        for s in [&KEEP_SWITCH, &HASH_SWITCH, &VIEW_SWITCH, &RETIRE_SWITCH] {
            s.announce();
        }
    });
    static WINDOW: std::sync::Mutex<Option<(std::time::Instant, f64, [u8; 4], bool)>> = std::sync::Mutex::new(None);
    let modes = [KEEP_SWITCH.mode(), HASH_SWITCH.mode(), VIEW_SWITCH.mode(), RETIRE_SWITCH.mode()];
    let (f, mixed) = {
        let mut w = WINDOW.lock().unwrap_or_else(|e| e.into_inner());
        let (began, sum, was, mixed) = w.get_or_insert((std::time::Instant::now(), 0.0, modes, false));
        *sum += frames;
        *mixed |= *was != modes;
        *was = modes;
        if began.elapsed() < std::time::Duration::from_secs(5) {
            return;
        }
        let out = (sum.max(1.0), *mixed);
        *w = Some((std::time::Instant::now(), 0.0, modes, false));
        out
    };
    let said = |m: u8| ["off", "ON", "verify"][usize::from(m.min(2))];
    let window = if mixed { " (A/B: a switch changed inside this window)" } else { "" };
    let thin = take(&THIN);
    tracing::info!(
        "round22 thin: per frame over {f:.0} frames{window}: chunks {:.0}, list calls {:.0}, in translation {:.2} ms (all threads, {:.3} us a call), \
         allocator blocks asked on THIN {:.0} ({:.2} a list call)",
        thin[0] / f,
        thin[1] / f,
        thin[2] / 1e6 / f,
        ratio(thin[2] / 1e3, thin[1]),
        thin[3] / f,
        ratio(thin[3], thin[1]),
    );
    let k = take(&KEEP);
    tracing::info!(
        "round22 thin-keep (VICTORY_THIN_KEEP {} now) per frame: list states reset in place {:.0} ({:.2} us each) / dropped as before {:.0} \
         ({:.2} us each); spare states taken {:.0}, none to take {:.0}, given back {:.0}, dropped (spares full or too big) {:.0}; host lists' \
         deferred work reset in place {:.0} ({:.2} us each) / as before {:.0} ({:.2} us each); resets keeping capacity {:.0}, KB kept a reset {:.1}; \
         containers let go over {} KB {:.1}, objects over {} KB {:.2}; NOT CLEAN after a reset {:.0} (must be 0)",
        said(modes[0]),
        k[K_STATE_KEPT] / f,
        ratio(k[K_STATE_NS_KEPT] / 1e3, k[K_STATE_KEPT]),
        k[K_STATE_OLD] / f,
        ratio(k[K_STATE_NS_OLD] / 1e3, k[K_STATE_OLD]),
        k[K_SPARE_TAKEN] / f,
        k[K_SPARE_NONE] / f,
        k[K_SPARE_GIVEN] / f,
        k[K_SPARE_DROPPED] / f,
        k[K_DEF_KEPT] / f,
        ratio(k[K_DEF_NS_KEPT] / 1e3, k[K_DEF_KEPT]),
        k[K_DEF_OLD] / f,
        ratio(k[K_DEF_NS_OLD] / 1e3, k[K_DEF_OLD]),
        k[K_RESETS_KEPT] / f,
        ratio(k[K_BYTES] / 1024.0, k[K_RESETS_KEPT]),
        ONE_CAP >> 10,
        k[K_SHRUNK] / f,
        ALL_CAP >> 10,
        k[K_OVER] / f,
        k[K_NOT_CLEAN] / f,
    );
    if k[K_NOT_CLEAN] > 0.0 {
        tracing::warn!("round22 thin-keep: a state or deferred work was NOT CLEAN after a reset in place: VICTORY_THIN_KEEP is NOT SAFE as built");
    }
    let h = take(&HASH);
    let [(old_ns, old_most), (new_ns, new_most)] = hash_bench();
    tracing::info!(
        "round22 hash-words (VICTORY_HASH_WORDS {} now; tables made from now on hash so): a table-memo key hashed byte by byte {old_ns:.1} ns, \
         by words {new_ns:.1} ns; fullest of 1024 buckets over 4096 keys (low bits, 4 on average) {old_most} / {new_most}; placed-texture \
         lookups per frame answered by the thread's front {:.0}, through the table's lock {:.0}; memo entries of placed views looked up once \
         (were twice) {:.0}",
        said(modes[1]),
        h[H_FRONT_HIT] / f,
        h[H_FRONT_MISS] / f,
        h[H_MEMO_ONCE] / f,
    );
    let v = take(&VIEWS);
    let entries = {
        let now = VIEW_ENTRIES.load(Relaxed) as i64 + v[B_INSERT] as i64 - v[B_REMOVE] as i64;
        VIEW_ENTRIES.store(now.max(0) as u64, Relaxed);
        now.max(0)
    };
    let hits = v[B_FAST] + v[B_SLOW];
    let check_us = ratio(v[B_NS_HIT] / 1e3, v[B_HITS_TIMED]);
    let make_us = ratio(v[B_NS_MAKE] / 1e3, v[B_MAKES_TIMED]);
    tracing::info!(
        "round22 buffer-view-cache (VICTORY_BUFFER_VIEW_CACHE {} now) per frame: buffer views asked first in a list run {:.0}, HITS {:.0} \
         ({:.1} %; {:.0} at once, {:.0} after asking for the copy again), misses: first seen {:.0}, view gone or other {:.0}, host copy \
         other {:.0}, host copy gone {:.0}; made the old way {:.0} ({make_us:.2} us each), a hit's check {check_us:.2} us, SAVED {:.2} \
         thread-ms a frame{}; not kept: own bytes {:.0}, no view {:.0}, no room {:.0}; evicted {:.0} in {:.1} sweeps, full {:.2}; entries now \
         {entries} (cap {} a thread); verify: compared {:.0}, made {:.2} us each, BYTES DIFFER {:.0}, RESOURCE DIFFERS {:.0} (both must be 0)",
        said(modes[2]),
        v[B_LOOK] / f,
        hits / f,
        100.0 * ratio(hits, v[B_LOOK]),
        v[B_FAST] / f,
        v[B_SLOW] / f,
        v[B_NEW] / f,
        v[B_VIEW] / f,
        v[B_COPY] / f,
        v[B_DEAD] / f,
        (v[B_LOOK] - hits).max(0.0) / f,
        (hits / f) * (make_us - check_us).max(0.0) / 1e3,
        if modes[2] == 2 { " (would be: verify makes every hit again)" } else { "" },
        v[B_OWN] / f,
        v[B_FAIL] / f,
        v[B_NO_ROOM] / f,
        v[B_EVICT] / f,
        v[B_SWEEP] / f,
        v[B_FULL] / f,
        VIEW_PAIRS.load(Relaxed),
        v[B_VERIFY] / f,
        ratio(v[B_NS_VERIFY_MAKE] / 1e3, v[B_VERIFY]),
        v[B_DIFF_BYTES] / f,
        v[B_DIFF_RES] / f,
    );
    if v[B_DIFF_BYTES] > 0.0 || v[B_DIFF_RES] > 0.0 {
        tracing::warn!("round22 buffer-view-cache: verify found kept views that differ from fresh ones: the cache is NOT SAFE as built");
    }
    let r = take(&RETIRE);
    tracing::info!(
        "round22 retire-batch (VICTORY_RETIRE_BATCH {} now) per frame: slot holds' resources let go into the line of retired objects one \
         at a time {:.0} ({:.3} us each under its lock), in batches {:.0} in {:.0} flushes ({:.1} a flush, {:.3} us a flush, {:.3} us a resource)",
        said(modes[3]),
        r[R_DIRECT] / f,
        ratio(r[R_NS_DIRECT] / 1e3, r[R_DIRECT]),
        r[R_BATCHED] / f,
        r[R_FLUSHES] / f,
        ratio(r[R_BATCHED], r[R_FLUSHES]),
        ratio(r[R_NS_FLUSH] / 1e3, r[R_FLUSHES]),
        ratio(r[R_NS_FLUSH] / 1e3, r[R_BATCHED]),
    );
}
