//! (Refresh and card-copy accounting, engineer R, diagnostics builds) `VICTORY_REFCLASS=1`: the submitting thread's
//! two copy stages broken down by class of title memory.
//!
//! - Refreshes (title memory -> a host copy's CPU side, `Shadow::update_free` per part): per stage of the submission
//!   (in front of the steps, between steps, the last ones, other) and class: parts, thread time (all threads, and the
//!   submitting thread's own), bytes asked, bytes taken, told bytes read and compared / found changed, bytes copied
//!   whole, clean looks, bytes taken into copies that live in the card's memory (they go up a second time), and, sampled
//!   (`VICTORY_REFCLASS_SAME=<n>`, default 16: one take in n), how many of the bytes a take copies held the same value
//!   already.
//! - Copies in the card's memory (`Host::card_before`): per class, the ranges, bytes and word pairs taken out of the CPU
//!   sides into the submission's send memory (and copied by the card into its own memory).
//!
//! With `VICTORY_CRIT_TRACE` each refresh part is also an event (kind [`crate::crittrace::k::REF_PART`]) and each
//! submission's sends per class one (kind `CARD_CLASS`), for `fault-sites\tools\crit_refclass.py`.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

pub(crate) const POOL: usize = 0;
pub(crate) const DE: usize = 1;
pub(crate) const HOLES: usize = 2;
pub(crate) const WC: usize = 3;
pub(crate) const OWN: usize = 4;
pub(crate) const VIEWS: usize = 5;
pub(crate) const DESC: usize = 6;
pub(crate) const CACHED: usize = 7;
pub(crate) const FFX: usize = 8;
pub(crate) const BELOW: usize = 9;
pub(crate) const OTHER: usize = 10;
pub(crate) const INPLACE: usize = 11;
pub(crate) const TEXTURES: usize = 12;
pub(crate) const N: usize = 13;
pub(crate) const NAMES: [&str; N] = [
    "pool C (constants, per-draw tables)",
    "D/E (dynamic data, slabs; told)",
    "D/E holes (old path)",
    "wc arena",
    "own uploads",
    "streaming views",
    "descriptors A/B",
    "cached GPU memory (old path)",
    "FFX upload (told, whole)",
    "32 MiB below the pool",
    "elsewhere (old path)",
    "in place",
    "textures",
];

/// Stages of a submission a refresh runs in.
pub(crate) const FRONT: usize = 0;
pub(crate) const STEPS: usize = 1;
pub(crate) const LAST: usize = 2;
pub(crate) const ELSE: usize = 3;
const NS_: usize = 4;
const STAGES: [&str; NS_] = ["in front of the steps", "between the steps", "the last refreshes", "elsewhere"];

// Fields of a refresh class.
const R_N: usize = 0;
const R_NS: usize = 1;
const R_NS_SUB: usize = 2;
const R_ASKED: usize = 3;
const R_TAKEN: usize = 4;
const R_TOLD_READ: usize = 5;
const R_TOLD_CHANGED: usize = 6;
const R_WHOLE: usize = 7;
const R_CLEAN_N: usize = 8;
const R_CLEAN_NS: usize = 9;
const R_SAMPLED: usize = 10;
const R_SAME: usize = 11;
const R_CARDED: usize = 12;
const R_ZERO: usize = 13;
const NF: usize = 14;

static R: [[[AtomicU64; NF]; N]; NS_] = [const { [const { [const { AtomicU64::new(0) }; NF] }; N] }; NS_];

// Fields of a class's sends.
const C_RUNS: usize = 0;
const C_BYTES: usize = 1;
const C_WORDS: usize = 2;
const C_COPIES: usize = 3;
const NC: usize = 4;
static C: [[AtomicU64; NC]; N] = [const { [const { AtomicU64::new(0) }; NC] }; N];
/// The card stage's own time, ns: what changed, taken, recorded, compare, and its submissions.
static CARD_NS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// The stage the submitting thread is in now (read by the helpers' parts).
static STAGE: AtomicUsize = AtomicUsize::new(ELSE);

thread_local! {
    static SUBMIT: Cell<bool> = const { Cell::new(false) };
    /// Told bytes read / changed, bytes copied whole, sampled bytes and those the same, since the part began.
    static TL: Cell<[u64; 5]> = const { Cell::new([0; 5]) };
}

#[cfg(feature = "diagnostics")]
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("VICTORY_REFCLASS").is_some_and(|v| v == "1");
        if on {
            tracing::info!(same_every = same_every(), "refresh classes (VICTORY_REFCLASS=1, engineer R): on");
        }
        on
    })
}

#[cfg(not(feature = "diagnostics"))]
#[inline(always)]
pub(crate) fn on() -> bool {
    false
}

/// One take in this many is compared before it is copied (0: none).
fn same_every() -> u64 {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_REFCLASS_SAME").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(16))
}

/// This is the submitting thread.
pub(crate) fn submit_thread_here() {
    SUBMIT.with(|s| s.set(true));
}

/// (Engineer T) Whether this is the submitting thread.
pub(crate) fn on_submit_thread() -> bool {
    SUBMIT.with(Cell::get)
}

/// The submitting thread enters `stage` (its refreshes, and the helpers' while it waits for them, count there).
#[inline]
pub(crate) fn stage(stage: usize) {
    if on() {
        STAGE.store(stage, Relaxed);
    }
}

/// The class of title memory at `at`.
pub(crate) fn class_of(at: usize) -> usize {
    if crate::wcinplace::mode() == 1 && crate::wcinplace::contains(at, 1) {
        return INPLACE;
    }
    match crate::ledger::where_class(at) {
        0 => POOL,
        1 => DE,
        2 => HOLES,
        3 => BELOW,
        5 => OWN,
        6 => WC,
        7 => VIEWS,
        8 => DESC,
        9 => CACHED,
        _ if crate::ledger::ffx_told_ever(at, at + 1) => FFX,
        _ => OTHER,
    }
}

/// Before a part of a refresh: the time (0: off), and the thread's counts cleared.
#[inline]
pub(crate) fn begin() -> u64 {
    if !on() {
        return 0;
    }
    TL.with(|t| t.set([0; 5]));
    qpc()
}

/// Told bytes read and compared, and those found changed ([`crate::shadow`]'s `take_told`).
#[inline]
pub(crate) fn told(read: usize, changed: usize) {
    if on() {
        TL.with(|t| {
            let mut v = t.get();
            v[0] += read as u64;
            v[1] += changed as u64;
            t.set(v);
        });
    }
}

/// Bytes copied whole (memory not watched).
#[inline]
pub(crate) fn whole(bytes: usize) {
    if on() {
        TL.with(|t| {
            let mut v = t.get();
            v[2] += bytes as u64;
            t.set(v);
        });
    }
}

static SAMPLE: AtomicU64 = AtomicU64::new(0);

/// (Sampled) A take of `title` into `held` (the copy's CPU side, before the copy): whether it is to be compared.
#[inline]
pub(crate) fn sample_take() -> bool {
    if !on() {
        return false;
    }
    let n = same_every();
    n != 0 && SAMPLE.fetch_add(1, Relaxed) % n == 0
}

/// (Sampled) Of `held` (the copy's bytes before a take) against `title` (what the take copies): bytes in whole dwords
/// that are the same.
pub(crate) fn compared(held: &[u8], title: &[u8]) {
    let n = held.len().min(title.len());
    let words = n / 4;
    let mut same = 0u64;
    for i in 0..words {
        if held[4 * i..4 * i + 4] == title[4 * i..4 * i + 4] {
            same += 4;
        }
    }
    TL.with(|t| {
        let mut v = t.get();
        v[3] += n as u64;
        v[4] += same;
        t.set(v);
    });
}

/// A part `[a, b)` of a refresh, begun at `t0` ([`begin`]), took `taken` bytes into the copy; `carded`: the copy lives
/// in the card's memory (what was taken goes up again).
#[inline]
pub(crate) fn part(t0: u64, a: usize, b: usize, taken: usize, carded: bool) {
    if t0 == 0 {
        return;
    }
    let t1 = qpc();
    let class = class_of(a);
    let stage = STAGE.load(Relaxed);
    let ns = ticks_ns(t1.saturating_sub(t0));
    let tl = TL.with(|t| t.replace([0; 5]));
    let r = &R[stage][class];
    r[R_N].fetch_add(1, Relaxed);
    r[R_NS].fetch_add(ns, Relaxed);
    if SUBMIT.with(Cell::get) {
        r[R_NS_SUB].fetch_add(ns, Relaxed);
    }
    r[R_ASKED].fetch_add((b - a) as u64, Relaxed);
    r[R_TAKEN].fetch_add(taken as u64, Relaxed);
    if taken == 0 {
        r[R_ZERO].fetch_add(1, Relaxed);
    }
    if tl[0] != 0 {
        r[R_TOLD_READ].fetch_add(tl[0], Relaxed);
        r[R_TOLD_CHANGED].fetch_add(tl[1], Relaxed);
    }
    if tl[2] != 0 {
        r[R_WHOLE].fetch_add(tl[2], Relaxed);
    }
    if tl[3] != 0 {
        r[R_SAMPLED].fetch_add(tl[3], Relaxed);
        r[R_SAME].fetch_add(tl[4], Relaxed);
    }
    if carded {
        r[R_CARDED].fetch_add(taken as u64, Relaxed);
    }
    #[cfg(feature = "diagnostics")]
    if crate::crittrace::on() {
        crate::crittrace::put_raw(
            crate::crittrace::k::REF_PART,
            t0,
            t1,
            class as u64 | (stage as u64) << 8 | u64::from(carded) << 12 | u64::from(SUBMIT.with(Cell::get)) << 13,
            taken as u64,
            (b - a) as u64,
        );
    }
}

/// A clean look at `[a, b)` (`Shadow::nothing_new`) from `t0` ([`ticks`]) said `clean`.
#[inline]
pub(crate) fn look(t0: u64, a: usize, clean: bool) {
    if t0 == 0 || !clean {
        return;
    }
    let ns = ticks_ns(qpc().saturating_sub(t0));
    let r = &R[STAGE.load(Relaxed)][class_of(a)];
    r[R_CLEAN_N].fetch_add(1, Relaxed);
    r[R_CLEAN_NS].fetch_add(ns, Relaxed);
}

/// The performance counter now if on, else 0.
#[inline]
pub(crate) fn ticks() -> u64 {
    if on() { qpc() } else { 0 }
}

/// A texture refresh from `t0`.
#[inline]
pub(crate) fn texture(t0: u64) {
    if t0 == 0 {
        return;
    }
    let t1 = qpc();
    let ns = ticks_ns(t1.saturating_sub(t0));
    let stage = STAGE.load(Relaxed);
    let r = &R[stage][TEXTURES];
    r[R_N].fetch_add(1, Relaxed);
    r[R_NS].fetch_add(ns, Relaxed);
    if SUBMIT.with(Cell::get) {
        r[R_NS_SUB].fetch_add(ns, Relaxed);
    }
    #[cfg(feature = "diagnostics")]
    if crate::crittrace::on() {
        crate::crittrace::put_raw(
            crate::crittrace::k::REF_PART,
            t0,
            t1,
            TEXTURES as u64 | (stage as u64) << 8 | u64::from(SUBMIT.with(Cell::get)) << 13,
            0,
            0,
        );
    }
}

/// A submission's sends to copies in the card's memory: per copy, its start (title address) and the ranges (offsets in
/// the copy) that go up; `short` says which go as word pairs.
pub(crate) fn sends(start: u64, ranges: &[(usize, usize)], short: impl Fn(usize, usize) -> bool) -> [u64; 3] {
    let mut per = [[0u64; 3]; N];
    let mut last = (usize::MAX, usize::MAX, OTHER);
    for &(a, b) in ranges {
        let at = start as usize + a;
        // Classes change only at a few lines: look again only past the last range's class window.
        let class = if last.0 <= at && at < last.1 {
            last.2
        } else {
            let c = class_of(at);
            last = (at & !0xffff, (at & !0xffff) + 0x10000, c);
            c
        };
        if short(a, b - a) {
            per[class][2] += ((b - a) / 4) as u64;
        } else {
            per[class][0] += 1;
            per[class][1] += (b - a) as u64;
        }
    }
    let mut all = [0u64; 3];
    for (class, p) in per.iter().enumerate() {
        if p.iter().all(|&v| v == 0) {
            continue;
        }
        C[class][C_RUNS].fetch_add(p[0], Relaxed);
        C[class][C_BYTES].fetch_add(p[1], Relaxed);
        C[class][C_WORDS].fetch_add(p[2], Relaxed);
        C[class][C_COPIES].fetch_add(1, Relaxed);
        for i in 0..3 {
            all[i] += p[i];
        }
        #[cfg(feature = "diagnostics")]
        if crate::crittrace::on() {
            let now = qpc();
            crate::crittrace::put_raw(crate::crittrace::k::CARD_CLASS, now, now, class as u64, p[1], p[0] | p[2] << 32);
        }
    }
    all
}

/// The card stage's parts' time (`part`: 0 what changed, 1 taken, 2 recorded, 3 the compare, 4 the rest).
pub(crate) fn card_part(part: usize, ns: u64) {
    if on() && part < CARD_NS.len() {
        CARD_NS[part].fetch_add(ns, Relaxed);
    }
}

/// Nanoseconds from `t0` ([`ticks`]) to now.
pub(crate) fn ns_since(t0: u64) -> u64 {
    ticks_ns(qpc().saturating_sub(t0))
}

/// The performance counter (the trace's clock).
#[inline]
fn qpc() -> u64 {
    let mut t = 0i64;
    // SAFETY: a valid out pointer.
    unsafe { windows_sys::Win32::System::Performance::QueryPerformanceCounter(&mut t) };
    t as u64
}

fn ticks_ns(ticks: u64) -> u64 {
    static FREQ: OnceLock<u64> = OnceLock::new();
    let f = *FREQ.get_or_init(|| {
        let mut f = 0i64;
        // SAFETY: a valid out pointer.
        unsafe { windows_sys::Win32::System::Performance::QueryPerformanceFrequency(&mut f) };
        f.max(1) as u64
    });
    (u128::from(ticks) * 1_000_000_000 / u128::from(f)) as u64
}

/// Every 5 s: per frame, by stage and class.
pub(crate) fn line(frames: f64) {
    if !on() || frames <= 0.0 {
        return;
    }
    let take = |a: &AtomicU64| a.swap(0, Relaxed) as f64 / frames;
    let mb = |v: f64| v / (1 << 20) as f64;
    for (s, name) in STAGES.iter().enumerate() {
        let mut parts = Vec::new();
        for (c, cname) in NAMES.iter().enumerate() {
            let r = &R[s][c];
            let v: [f64; NF] = std::array::from_fn(|i| take(&r[i]));
            if v[R_N] == 0.0 && v[R_CLEAN_N] == 0.0 {
                continue;
            }
            let same = if v[R_SAMPLED] > 0.0 { format!("{:.0} %", 100.0 * v[R_SAME] / v[R_SAMPLED]) } else { "-".into() };
            parts.push(format!(
                "[{cname}] parts {:.0} (took nothing {:.0}), {:.2} thread-ms ({:.2} on the submitting thread), asked {:.1} MiB, taken {:.2} MiB (into copies in the card's memory {:.2}), told read {:.2} MiB changed {:.2}, whole {:.2} MiB, clean looks {:.0} in {:.2} ms, sampled same {same} of {:.3} MiB",
                v[R_N],
                v[R_ZERO],
                v[R_NS] / 1e6,
                v[R_NS_SUB] / 1e6,
                mb(v[R_ASKED]),
                mb(v[R_TAKEN]),
                mb(v[R_CARDED]),
                mb(v[R_TOLD_READ]),
                mb(v[R_TOLD_CHANGED]),
                mb(v[R_WHOLE]),
                v[R_CLEAN_N],
                v[R_CLEAN_NS] / 1e6,
                mb(v[R_SAMPLED]),
            ));
        }
        if !parts.is_empty() {
            tracing::info!("refresh classes (VICTORY_REFCLASS=1), {name}, per frame: {}", parts.join("; "));
        }
    }
    let mut parts = Vec::new();
    for (c, cname) in NAMES.iter().enumerate() {
        let v: [f64; NC] = std::array::from_fn(|i| take(&C[c][i]));
        if v[C_COPIES] == 0.0 {
            continue;
        }
        parts.push(format!("[{cname}] copies {:.1}, runs {:.0} ({:.2} MiB), word pairs {:.0} ({:.3} MiB)", v[C_COPIES], v[C_RUNS], mb(v[C_BYTES]), v[C_WORDS], mb(v[C_WORDS] * 4.0)));
    }
    let ns: [f64; 5] = std::array::from_fn(|i| take(&CARD_NS[i]) / 1e6);
    tracing::info!(
        "refresh classes (VICTORY_REFCLASS=1), copies in the card's memory, per frame: what changed {:.2} ms, taken {:.2}, recorded {:.2}, compare {:.2}, the rest of the stage {:.2}; sends by class: {}",
        ns[0],
        ns[1],
        ns[2],
        ns[3],
        ns[4],
        parts.join("; ")
    );
}
