//! (Round 30) `VICTORY_LEDGER_SUBMIT_TELL=1|verify` (and `VICTORY_NATIVE_UPLOADS`): the pool allocators' blocks told
//! when the list that uses them is submitted, not held for a number of drains.
//!
//! The pool's three allocator entries (0x144d9d990 and 0x14555df00 into the core 0x144d9d9a0, 0x144e3cbf0 into the
//! 16-aligned core 0x144e3cc00) tell a block when it is handed out, before the title fills it, and until now the
//! drains published it again for `hold()` submissions. With the layer's threads above the title's
//! (`VICTORY_CHAIN_PRIORITY=2`) the title fills some blocks later than that (round 29: stale ranges in 18 of 52
//! windows with hold 6, none with 24, which cost 13 ms a frame).
//!
//! The real event: a block the title allocates while it records a list is final when that list is submitted (the
//! console's GPU reads it then). So:
//! - **A block is tied to a list by its thread.** A block handed out on a thread joins that thread's window; the
//!   title's `Close` on that thread hands the window to the list it closes (`crate::list`); the title's
//!   `ExecuteCommandLists` (`crate::queue::execute`, before any of the layer's own paths) tells the list's blocks after
//!   their bytes, once, joined: the next drain publishes them, the submission's refreshes take them.
//! - **Not taken before**: nothing reads them until then, so one take a block instead of up to `hold()`.
//! - **The bound guard (fail closed).** Every 4 KiB part of the pool counts its blocks not yet told at their
//!   submission. At each host submission, after its drain, the parts of every range its lists bind (`Step::Refresh`)
//!   that hold such a block are published at once (a list read a block of another thread's list before that list
//!   went, or binds wider than it reads): taken with the bytes as they are, and told again at the block's own
//!   submission.
//! - **On the hold as before** (the old tell, from then on): a block not wholly inside the pool's parts; a window no
//!   `Close` took within [`AGE`] drains (a thread that allocates and does not close a list); a bundle's blocks (never
//!   submitted by themselves); a list's blocks when it is reset without having been submitted.
//! - What outlives one list keeps its rules: the ring's allocations and the slab slots (D and E), the own and told
//!   classes. A pool block written after the submission that told it is a different hazard: the told check counts it
//!   apart.
//!
//! `verify` keeps the hold feeding the copies, with the windows, the lists and the parts kept beside it: per
//! submission, after its refreshes, the bound ranges over blocks of submitted lists whose bytes differ from what the
//! hold took (the misses told at submit fixes), those over blocks whose bytes changed since their list's submission
//! (what told at submit would leave out: 0 is the goal) and those over blocks whose list is not submitted yet (what
//! the guard publishes with `1`).

use std::cell::Cell;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

pub(super) const OFF: u8 = 0;
pub(super) const ON: u8 = 1;
pub(super) const VERIFY: u8 = 2;

const NAME: &str = "VICTORY_LEDGER_SUBMIT_TELL";
/// Drains a block may wait in its thread's window for a `Close` before it goes to the hold.
const AGE: u64 = 64;
/// The windows are looked at for old blocks every this many drains.
const AGE_EVERY: u64 = 8;
/// A block's word: on the hold path already (handed out in `verify`); the rest is the drain it was handed out at.
const HELD: u64 = 1 << 63;
/// Bound ranges wider than this (a pool page is 128 KiB) are wider than any block: the guard leaves them.
const WIDE: usize = 128 << 10;
/// (`verify`) Blocks compared a submission at most, and one in this many of the bound ranges' blocks compared.
const VERIFY_MOST: u64 = 512;
const VERIFY_EVERY: u64 = 8;
/// Windows at most (the threads beyond tell as before).
const WINDOWS_MOST: usize = 256;
const PART: usize = super::PART;

struct Asked {
    mode: u8,
    ab: bool,
}

fn asked() -> &'static Asked {
    static A: OnceLock<Asked> = OnceLock::new();
    A.get_or_init(|| {
        if super::ab_bit(NAME).is_some() {
            return Asked { mode: ON, ab: true };
        }
        let mode = match super::switch_env(NAME).as_deref().map(str::trim) {
            Some("1") => ON,
            Some("verify") if cfg!(feature = "diagnostics") => VERIFY,
            _ => OFF,
        };
        Asked { mode, ab: false }
    })
}

/// Whether the switch is asked for at all (its own variable, the umbrella, or `VICTORY_AB`).
#[inline]
pub(super) fn asked_any() -> bool {
    asked().mode != OFF
}

/// The mode in force: changed only by [`decide`], at a drain.
static MODE: AtomicU8 = AtomicU8::new(OFF);

#[inline]
pub(super) fn mode() -> u8 {
    MODE.load(Relaxed)
}

/// (`super::drain`) The mode until the next drain: what is asked (by its phase with `VICTORY_AB`) while the pool's
/// mode is `1` with every hook in, else off. The pool's parts are made once it is known.
pub(super) fn decide(pool_on: bool, pool: Option<(usize, usize, usize, usize)>) {
    let a = asked();
    if a.mode == OFF {
        return;
    }
    if let Some((base, count, size, _)) = pool {
        parts_init(base, count * size);
    }
    let want = match super::ab_pick(NAME) {
        Some(true) => ON,
        Some(false) => OFF,
        None => a.mode,
    };
    let want = if pool_on && PARTS.get().is_some() { want } else { OFF };
    let was = MODE.swap(want, Relaxed);
    if was != want {
        tracing::info!(
            was,
            now = want,
            ab = a.ab,
            "ledger: submit tell (VICTORY_LEDGER_SUBMIT_TELL, round 30) mode (0 off, 1 on: the pool allocators' blocks told at their list's submission, not held; 2 verify: the hold feeds the copies, the submit tell counted beside it)"
        );
    }
}

// ---- The pool's parts: blocks not yet told at their submission, and the drain each part was last told at one.

struct Parts {
    base: usize,
    end: usize,
    open: Box<[AtomicU32]>,
    /// The drain each part was last told at a list's submission.
    told: Box<[AtomicU64]>,
    /// (Round 30b) The drain a block was last handed out in each part, and the drain each was last published by the
    /// bound guard or the re-bind tell.
    alloc: Box<[AtomicU64]>,
    guarded: Box<[AtomicU64]>,
}

static PARTS: OnceLock<Parts> = OnceLock::new();

fn parts_init(base: usize, len: usize) {
    if len == 0 {
        return;
    }
    PARTS.get_or_init(|| {
        let n = len.div_ceil(PART);
        tracing::info!(
            base = format_args!("{base:#x}"),
            len = format_args!("{len:#x}"),
            parts = n,
            "ledger: submit tell (round 30): the pool's 4 KiB parts counted (blocks not yet told at their list's submission)"
        );
        Parts {
            base,
            end: base + len,
            open: (0..n).map(|_| AtomicU32::new(0)).collect(),
            told: (0..n).map(|_| AtomicU64::new(0)).collect(),
            alloc: (0..n).map(|_| AtomicU64::new(0)).collect(),
            guarded: (0..n).map(|_| AtomicU64::new(0)).collect(),
        }
    });
}

impl Parts {
    #[inline]
    fn holds(&self, at: usize, end: usize) -> bool {
        self.base <= at && at < end && end <= self.end
    }

    #[inline]
    fn index(&self, at: usize, end: usize) -> std::ops::Range<usize> {
        (at - self.base) / PART..(end - 1 - self.base) / PART + 1
    }

    fn open(&self, at: usize, end: usize) {
        for i in self.index(at, end) {
            self.open[i].fetch_add(1, Relaxed);
        }
    }

    fn close(&self, at: usize, end: usize) {
        for i in self.index(at, end) {
            let _ = self.open[i].fetch_update(Relaxed, Relaxed, |v| v.checked_sub(1));
        }
        OPEN_BLOCKS.fetch_update(Relaxed, Relaxed, |v| v.checked_sub(1)).ok();
    }

    /// The parts of `[at, end)` (cut to the pool) that hold a block not yet told at its submission, joined.
    fn open_runs(&self, at: usize, end: usize, out: &mut Vec<(usize, usize)>) -> bool {
        let (a, b) = (at.max(self.base), end.min(self.end));
        if a >= b {
            return false;
        }
        let mut any = false;
        for i in self.index(a, b) {
            if self.open[i].load(Relaxed) == 0 {
                continue;
            }
            any = true;
            let (p, q) = ((self.base + i * PART).max(a), (self.base + (i + 1) * PART).min(b));
            // (Joined with the run before only when this one starts inside it: the caller sorts and joins the rest.)
            match out.last_mut() {
                Some(last) if last.0 <= p && p <= last.1 => last.1 = last.1.max(q),
                _ => out.push((p, q)),
            }
        }
        any
    }
}

/// (Round 30b) `VICTORY_LEDGER_SUBMIT_REBIND=0|1` (default 1 with the submit tell): a bound range of at most a page
/// whose parts have had no block handed out for [`REBIND_AFTER`] drains is published at each submission that binds it
/// (a persistent block, rewritten in place: compare-before-send takes only what changed).
fn rebind_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    let on = *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_LEDGER_SUBMIT_REBIND").map_or(true, |v| v.trim() != "0");
        tracing::info!(on, after_drains = REBIND_AFTER, "ledger: submit tell, the re-bind tell (VICTORY_LEDGER_SUBMIT_REBIND, round 30b): a bound pool range whose parts had no block handed out for that many drains is published at every submission that binds it");
        on
    });
    // (Round 31) In a `VICTORY_AB` list the phase decides.
    static BIT: OnceLock<Option<bool>> = OnceLock::new();
    if BIT.get_or_init(|| super::ab_bit("VICTORY_LEDGER_SUBMIT_REBIND").map(|_| true)).is_some() {
        return super::ab_pick("VICTORY_LEDGER_SUBMIT_REBIND").unwrap_or(on);
    }
    on
}
const REBIND_AFTER: u64 = 24;

/// (Round 31, `VICTORY_PROBE_REBIND=1`, diagnostics) The re-bound ranges' pages go to the F23 writer probe.
/// `=2`: only the told check's stale pool ranges, their own 4 KiB page each (`check.rs`), not every re-bound range.
#[cfg(feature = "diagnostics")]
pub(crate) fn probe_rebind() -> bool {
    probe_rebind_mode() == 1
}

#[cfg(feature = "diagnostics")]
pub(crate) fn probe_rebind_mode() -> u8 {
    static ON: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_PROBE_REBIND").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
}

/// (Round 30b, the told check's samples) `p`'s part: drains since a block was last handed out there, last told at a
/// list's submission, last published by the guard or the re-bind tell.
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(super) fn history(p: usize) -> String {
    let Some(parts) = PARTS.get() else {
        return String::new();
    };
    if !(parts.base..parts.end).contains(&p) {
        return String::new();
    }
    let i = (p - parts.base) / PART;
    let now = super::DRAIN_NO.load(Relaxed);
    let ago = |v: u64| if v == 0 { "never".to_string() } else { format!("{} drains ago", now.saturating_sub(v)) };
    format!(
        ", its part: a block handed out {}, told at a list's submission {}, by the guard or re-bind {}",
        ago(parts.alloc[i].load(Relaxed)),
        ago(parts.told[i].load(Relaxed)),
        ago(parts.guarded[i].load(Relaxed))
    )
}

/// Blocks handed out and not yet told at their submission (nor gone to the hold).
static OPEN_BLOCKS: AtomicU64 = AtomicU64::new(0);

/// (The told check) The drain at which `p`'s part was last told at a list's submission (or by the guard), if ever.
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(super) fn told_at(p: usize) -> Option<u64> {
    let parts = PARTS.get()?;
    if !(parts.base..parts.end).contains(&p) {
        return None;
    }
    let d = parts.told[(p - parts.base) / PART].load(Relaxed);
    (d != 0).then_some(d)
}

/// (The told check) Whether `[p, q)` meets a part with a block not yet told at its submission.
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(super) fn open(p: usize, q: usize) -> bool {
    let Some(parts) = PARTS.get() else {
        return false;
    };
    let (a, b) = (p.max(parts.base), q.min(parts.end));
    a < b && parts.index(a, b).any(|i| parts.open[i].load(Relaxed) != 0)
}

// ---- The threads' windows.

/// A block handed out: `[at, end)`, and its word ([`HELD`], the drain it was handed out at).
#[derive(Clone, Copy)]
pub(crate) struct Block {
    at: usize,
    end: usize,
    word: u64,
}

struct Window {
    blocks: Mutex<Vec<Block>>,
    /// Changes whenever blocks leave the window (a close, the age): the thread's last block is no longer one to
    /// leave copies out of ([`inside_last`]).
    generation: AtomicU64,
}

static WINDOWS: Mutex<Vec<&'static Window>> = Mutex::new(Vec::new());

thread_local! {
    /// The thread's window: 0 none yet, 1 none to be had, else its address.
    static MINE: Cell<usize> = const { Cell::new(0) };
    /// (`1`) The block the thread was given last and its window's generation then.
    static LAST: Cell<(usize, usize, u64)> = const { Cell::new((0, 0, 0)) };
}

fn window(make: bool) -> Option<&'static Window> {
    match MINE.with(Cell::get) {
        0 if make => {
            let mut all = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
            if all.len() >= WINDOWS_MOST {
                MINE.with(|m| m.set(1));
                return None;
            }
            let w: &'static Window = Box::leak(Box::new(Window { blocks: Mutex::new(Vec::with_capacity(1024)), generation: AtomicU64::new(1) }));
            all.push(w);
            MINE.with(|m| m.set(std::ptr::from_ref(w) as usize));
            Some(w)
        }
        0 | 1 => None,
        // SAFETY: a window made above, leaked, never freed.
        at => Some(unsafe { &*(at as *const Window) }),
    }
}

/// What [`allocated`] did with a block.
pub(super) enum Took {
    /// Not taken: told as before.
    No,
    /// (`verify`) Kept in the window, and told as before.
    Beside,
    /// (`1`) Kept in the window, not told: told at its list's submission.
    Yes,
}

/// (The allocator stubs' callback) `[at, at + len)` was just handed out on this thread.
#[inline]
pub(super) fn allocated(at: usize, len: usize) -> Took {
    let m = mode();
    if m == OFF {
        return Took::No;
    }
    let end = at.saturating_add(len);
    let Some(parts) = PARTS.get() else {
        return Took::No;
    };
    if !parts.holds(at, end) {
        count(C_OUTSIDE, 1);
        return Took::No;
    }
    let Some(w) = window(true) else {
        count(C_NO_WINDOW, 1);
        return Took::No;
    };
    let drain = super::DRAIN_NO.load(Relaxed);
    parts.open(at, end);
    for i in parts.index(at, end) {
        parts.alloc[i].store(drain.max(1), Relaxed);
    }
    OPEN_BLOCKS.fetch_add(1, Relaxed);
    let word = if m == VERIFY { drain | HELD } else { drain };
    w.blocks.lock().unwrap_or_else(|e| e.into_inner()).push(Block { at, end, word });
    count(C_BLOCKS, 1);
    count(C_BYTES, len as u64);
    if m == ON {
        LAST.with(|l| l.set((at, end, w.generation.load(Relaxed))));
        Took::Yes
    } else {
        Took::Beside
    }
}

/// (`super::told_src`) Whether `[at, end)` (a copy told at or after its bytes) lies inside the block this thread was
/// given last, still in its window: told at its list's submission, after this copy.
#[inline]
pub(super) fn inside_last(at: usize, end: usize) -> bool {
    let (a, b, g) = LAST.with(Cell::get);
    if a >= b || at < a || b < end {
        return false;
    }
    window(false).is_some_and(|w| w.generation.load(Relaxed) == g)
}

/// (`crate::list`, the title's `Close` on this thread) The thread's window, for the list it closes; a bundle's go to
/// the hold (a bundle is never submitted by itself).
pub(crate) fn closed(bundle: bool) -> Vec<Block> {
    let Some(w) = window(false) else {
        return Vec::new();
    };
    let taken = {
        let mut blocks = w.blocks.lock().unwrap_or_else(|e| e.into_inner());
        if blocks.is_empty() {
            count(C_CLOSES_EMPTY, 1);
            return Vec::new();
        }
        let room = blocks.len().clamp(64, 4096);
        std::mem::replace(&mut *blocks, Vec::with_capacity(room))
    };
    w.generation.fetch_add(1, Relaxed);
    count(C_CLOSES, 1);
    if bundle {
        to_hold(&taken, C_HOLD_BUNDLE);
        return Vec::new();
    }
    taken
}

/// (`crate::list`, the title's `Reset` of a list closed and never submitted) Its blocks go to the hold.
pub(crate) fn dropped(blocks: &[Block]) {
    to_hold(blocks, C_HOLD_DROPPED);
}

/// Blocks to the hold: told as before (from this thread's ring, held from the next drain on).
fn to_hold(blocks: &[Block], why: usize) {
    let Some(parts) = PARTS.get() else {
        return;
    };
    for b in blocks {
        parts.close(b.at, b.end);
        if b.word & HELD == 0 {
            count(why, 1);
            super::told(b.at, b.end - b.at, false);
        }
    }
}

/// (`crate::queue::execute`, the title's `ExecuteCommandLists`, before the layer's own paths) A list's blocks: the
/// title is done with them. Told after their bytes, once, joined across gaps of up to `READ_GAP` (a list's blocks lie
/// one below the other).
pub(crate) fn submitted(blocks: &[Block]) {
    let Some(parts) = PARTS.get() else {
        return;
    };
    if blocks.is_empty() {
        return;
    }
    let drain = super::DRAIN_NO.load(Relaxed);
    count(C_LISTS, 1);
    let tell = |r: (usize, usize)| {
        super::each_exempt(r.0, r.1 - r.0, |a, b| {
            if !super::push(a, ((b - a).min(u32::MAX as usize) as u64) | super::AFTER) {
                super::spill(a, b);
            }
        });
        for i in parts.index(r.0, r.1) {
            parts.told[i].store(drain.max(1), Relaxed);
        }
        count(C_RUNS, 1);
        count(C_RUN_BYTES, (r.1 - r.0) as u64);
    };
    let mut run: Option<(usize, usize)> = None;
    for b in blocks {
        parts.close(b.at, b.end);
        if b.word & HELD != 0 {
            #[cfg(feature = "diagnostics")]
            verify_note(b, drain);
            continue;
        }
        count(C_TOLD, 1);
        count(C_TOLD_BYTES, (b.end - b.at) as u64);
        let gap = super::READ_GAP;
        run = match run {
            Some((x, y)) if b.at <= y + gap && x <= b.end + gap => Some((x.min(b.at), y.max(b.end))),
            Some(r) => {
                tell(r);
                Some((b.at, b.end))
            }
            None => Some((b.at, b.end)),
        };
    }
    if let Some(r) = run {
        tell(r);
    }
}

/// (`super::drain`, on the drain's thread before its segment) Blocks no `Close` took within [`AGE`] drains: to the
/// hold from this drain on (into `new`, the drain's blocks given).
pub(super) fn age_out(drain_no: u64, new: &mut Vec<(usize, usize)>) {
    if !asked_any() || drain_no % AGE_EVERY != 0 {
        return;
    }
    let Some(parts) = PARTS.get() else {
        return;
    };
    let windows: Vec<&'static Window> = WINDOWS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for w in windows {
        let old: Vec<Block> = {
            let mut blocks = w.blocks.lock().unwrap_or_else(|e| e.into_inner());
            // (In the order they were handed out: their drains rise.)
            let k = blocks.partition_point(|b| (b.word & !HELD) + AGE < drain_no);
            if k == 0 {
                continue;
            }
            blocks.drain(..k).collect()
        };
        w.generation.fetch_add(1, Relaxed);
        for b in old {
            parts.close(b.at, b.end);
            if b.word & HELD == 0 {
                count(C_HOLD_AGED, 1);
                super::each_exempt(b.at, b.end - b.at, |a, c| new.push((a, c)));
            }
        }
    }
}

/// (`crate::host`, a submission, after its drain) Whether the bound guard has anything to look at.
#[inline]
pub(crate) fn guard_wanted() -> bool {
    asked_any() && OPEN_BLOCKS.load(Relaxed) != 0
}

/// (`crate::host`, a submission, after its drain and before its refreshes) The ranges its lists bind: the parts of
/// them with a block not yet told at its submission are published now (with `1`; counted in `verify`).
pub(crate) fn guard(ranges: &mut dyn Iterator<Item = (usize, usize)>) {
    let Some(parts) = PARTS.get() else {
        return;
    };
    let mut hit: Vec<(usize, usize)> = Vec::new();
    let mut wide: Vec<(usize, usize)> = Vec::new();
    let mut bound = 0u64;
    let mut ranges_hit = 0u64;
    let (mut wide_n, mut wide_hit) = (0u64, 0u64);
    let (mut bound_bytes, mut rebind_n, mut rebind_bytes) = (0u64, 0u64, 0u64);
    let mut rebind: Vec<(usize, usize)> = Vec::new();
    let now = super::DRAIN_NO.load(Relaxed);
    for (at, len) in ranges {
        if len == 0 || at >= parts.end || at.saturating_add(len) <= parts.base {
            continue;
        }
        bound += 1;
        // (A binding wider than a pool page is wider than any block it reads: it spans other lists' pages. Their
        // open blocks are not published for it; counted.)
        if len > WIDE {
            wide_n += 1;
            if parts.open_runs(at, at + len, &mut wide) {
                wide_hit += 1;
            }
            continue;
        }
        bound_bytes += len as u64;
        if parts.open_runs(at, at + len, &mut hit) {
            ranges_hit += 1;
            continue;
        }
        // (Round 30b) A block bound again: its parts have had no block handed out for `REBIND_AFTER` drains (a
        // persistent block, which the title may rewrite in place: no allocation tells it again).
        let (a, b) = (at.max(parts.base), (at + len).min(parts.end));
        if parts.index(a, b).all(|i| parts.alloc[i].load(Relaxed) + REBIND_AFTER < now) {
            rebind_n += 1;
            rebind_bytes += (b - a) as u64;
            // (Round 31, `VICTORY_PROBE_REBIND=1`, diagnostics) Who rewrites such a block in place: its pages probed
            // (the F23 writer probe, 16 runs a round at most).
            #[cfg(feature = "diagnostics")]
            if probe_rebind() {
                crate::lockmeter::probe_also(a & !0xfff, b.next_multiple_of(0x1000) - (a & !0xfff));
            }
            if rebind_on() {
                rebind.push((a, b));
            }
        }
    }
    count(C_BOUND_BYTES, bound_bytes);
    count(C_REBIND, rebind_n);
    count(C_REBIND_BYTES, rebind_bytes);
    if !rebind.is_empty() {
        super::normalize(&mut rebind);
        let drain = now.max(1);
        let mut segment: Vec<(usize, usize)> = Vec::with_capacity(rebind.len());
        for (a, b) in rebind {
            super::each_exempt(a, b - a, |x, y| segment.push((x, y)));
        }
        for &(a, b) in &segment {
            for i in parts.index(a, b) {
                parts.guarded[i].store(drain, Relaxed);
            }
        }
        if !segment.is_empty() {
            let mut store = super::STORE.write().unwrap_or_else(|e| e.into_inner());
            super::publish(&mut store, segment);
        }
    }
    count(C_BOUND, bound);
    count(C_WIDE, wide_n);
    if !wide.is_empty() {
        count(C_WIDE_HIT, wide_hit);
        super::normalize(&mut wide);
        count(C_WIDE_BYTES, wide.iter().map(|r| (r.1 - r.0) as u64).sum());
    }
    if hit.is_empty() {
        return;
    }
    count(C_GUARD_RANGES, ranges_hit);
    super::normalize(&mut hit);
    count(C_GUARD_BYTES, hit.iter().map(|r| (r.1 - r.0) as u64).sum());
    if asked().mode == VERIFY {
        return;
    }
    let mut segment: Vec<(usize, usize)> = Vec::with_capacity(hit.len());
    for (a, b) in hit {
        super::each_exempt(a, b - a, |x, y| segment.push((x, y)));
    }
    if segment.is_empty() {
        return;
    }
    let drain = super::DRAIN_NO.load(Relaxed).max(1);
    for &(a, b) in &segment {
        for i in parts.index(a, b) {
            parts.guarded[i].store(drain, Relaxed);
        }
    }
    count(C_GUARD_SEGMENTS, 1);
    let mut store = super::STORE.write().unwrap_or_else(|e| e.into_inner());
    super::publish(&mut store, segment);
}

// ---- (`verify`, diagnostics) The submitted blocks, for the compare after each submission's refreshes.

#[cfg(feature = "diagnostics")]
struct Noted {
    end: usize,
    digest: u64,
    drain: u64,
}

#[cfg(feature = "diagnostics")]
static NOTED: Mutex<Option<(std::collections::BTreeMap<usize, Noted>, u64)>> = Mutex::new(None);

#[cfg(feature = "diagnostics")]
fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(feature = "diagnostics")]
fn title_digest(at: usize, end: usize, buf: &mut Vec<u8>) -> u64 {
    buf.resize(end - at, 0);
    crate::host::copy_mapped(buf.as_mut_ptr(), at as *const u8, end - at, false);
    digest(buf)
}

/// (`verify`) A block of a list submitted now: its bytes' digest, which told at submit would have taken.
#[cfg(feature = "diagnostics")]
fn verify_note(b: &Block, drain: u64) {
    thread_local! {
        static BUF: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let d = BUF.with(|buf| title_digest(b.at, b.end, &mut buf.borrow_mut()));
    let mut g = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    let (map, inserts) = g.get_or_insert_with(|| (std::collections::BTreeMap::new(), 0));
    // The page's earlier lives at these addresses go.
    let gone: Vec<usize> = map.range(..b.end).rev().take_while(|(_, n)| n.end > b.at).map(|(&k, _)| k).collect();
    for k in gone {
        map.remove(&k);
    }
    map.insert(b.at, Noted { end: b.end, digest: d, drain });
    *inserts += 1;
    if *inserts % 65536 == 0 {
        map.retain(|_, n| n.drain + AGE >= drain);
    }
}

#[cfg(feature = "diagnostics")]
pub(crate) fn verify_on() -> bool {
    asked().mode == VERIFY && mode() == VERIFY
}

/// (`verify`, `crate::host`, a submission after its refreshes) Its bound ranges over blocks of submitted lists:
/// those whose bytes differ from the copy's (what the hold took last: the misses told at submit fixes), and those over
/// blocks whose bytes changed since their list's submission (what told at submit would leave out).
#[cfg(feature = "diagnostics")]
pub(crate) fn verify_submission(refreshes: &[(std::sync::Arc<crate::shadow::Shadow>, usize, usize)]) {
    let Some(parts) = PARTS.get() else {
        return;
    };
    let (mut title, mut held, mut buf) = (Vec::new(), Vec::new(), Vec::new());
    let g = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    let Some((map, _)) = g.as_ref() else {
        return;
    };
    let (mut over, mut missed, mut missed_bytes, mut rewritten, mut open_n) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let (mut skipped, mut wide, mut dead, mut rewritten_open) = (0u64, 0u64, 0u64, 0u64);
    let mut samples: Vec<String> = Vec::new();
    for (s, at, len) in refreshes {
        let (a, b) = ((*at).max(parts.base), at.saturating_add(*len).min(parts.end));
        if a >= b {
            continue;
        }
        if *len > WIDE {
            wide += 1;
            continue;
        }
        if open(a, b) {
            open_n += 1;
        }
        for (&start, n) in map.range(..b).rev() {
            if n.end <= a {
                break;
            }
            // (The page trailers the page take allocates and the fence records rewrite: dead to the GPU.)
            if super::dead_bytes(start, n.end).is_some() {
                dead += 1;
                continue;
            }
            static TURN: AtomicU64 = AtomicU64::new(0);
            if over >= VERIFY_MOST || TURN.fetch_add(1, Relaxed) % VERIFY_EVERY != 0 {
                skipped += 1;
                continue;
            }
            let (x, y) = (a.max(start), b.min(n.end));
            over += 1;
            if title_digest(start, n.end, &mut buf) != n.digest {
                // (A newer block of an unsubmitted list in its parts: the page's next life, or a neighbour.)
                if open(start, n.end) {
                    rewritten_open += 1;
                    continue;
                }
                rewritten += 1;
                if samples.len() < 4 {
                    samples.push(format!("{start:#x}+{:#x} rewritten {} drains after its submission", n.end - start, super::DRAIN_NO.load(Relaxed).saturating_sub(n.drain)));
                }
                continue;
            }
            let Ok(d) = s.told_check(x, y - x, &mut title, &mut held, false) else {
                continue;
            };
            let runs: Vec<(usize, usize)> = d
                .runs
                .iter()
                .filter(|r| !crate::watch::landed_lately(r.0, r.1 - r.0, 2) && super::dead_bytes(r.0, r.1).is_none())
                .map(|r| (r.0, r.1))
                .collect();
            if !runs.is_empty() {
                missed += 1;
                missed_bytes += runs.iter().map(|r| (r.1 - r.0) as u64).sum::<u64>();
                if samples.len() < 8 {
                    samples.push(format!("{start:#x}+{:#x} differs from the copy ({} B) {} drains after its submission", n.end - start, runs.iter().map(|r| r.1 - r.0).sum::<usize>(), super::DRAIN_NO.load(Relaxed).saturating_sub(n.drain)));
                }
            }
        }
    }
    drop(g);
    count(C_V_OVER, over);
    count(C_V_MISSED, missed);
    count(C_V_MISSED_BYTES, missed_bytes);
    count(C_V_REWRITTEN, rewritten);
    count(C_V_OPEN, open_n);
    count(C_V_SUBMISSIONS, 1);
    count(C_V_SKIPPED, skipped);
    count(C_V_WIDE, wide);
    count(C_V_DEAD, dead);
    count(C_V_REWRITTEN_OPEN, rewritten_open);
    if !samples.is_empty() {
        let mut s = SAMPLES.lock().unwrap_or_else(|e| e.into_inner());
        let room = 8usize.saturating_sub(s.len());
        s.extend(samples.into_iter().take(room));
    }
}

#[cfg(feature = "diagnostics")]
static SAMPLES: Mutex<Vec<String>> = Mutex::new(Vec::new());

// ---- The meter.

const C_BLOCKS: usize = 0;
const C_BYTES: usize = 1;
const C_OUTSIDE: usize = 2;
const C_NO_WINDOW: usize = 3;
const C_CLOSES: usize = 4;
const C_CLOSES_EMPTY: usize = 5;
const C_LISTS: usize = 6;
const C_TOLD: usize = 7;
const C_TOLD_BYTES: usize = 8;
const C_RUNS: usize = 9;
const C_RUN_BYTES: usize = 10;
const C_HOLD_BUNDLE: usize = 11;
const C_HOLD_DROPPED: usize = 12;
const C_HOLD_AGED: usize = 13;
const C_BOUND: usize = 14;
const C_GUARD_RANGES: usize = 15;
const C_GUARD_BYTES: usize = 16;
const C_GUARD_SEGMENTS: usize = 17;
const C_V_OVER: usize = 18;
const C_V_MISSED: usize = 19;
const C_V_MISSED_BYTES: usize = 20;
const C_V_REWRITTEN: usize = 21;
const C_V_OPEN: usize = 22;
const C_V_SUBMISSIONS: usize = 23;
/// The drains' told bytes (new, at the write, after) and what the copies read as told: by the mode in force.
const C_NEW_BYTES: usize = 24;
const C_READ_BYTES: usize = 25;
const C_DRAINS: usize = 26;
const C_ALLOC_TELLS: usize = 27;
const C_WIDE: usize = 28;
const C_WIDE_HIT: usize = 29;
const C_WIDE_BYTES: usize = 30;
const C_V_SKIPPED: usize = 31;
const C_V_WIDE: usize = 32;
const C_V_DEAD: usize = 33;
const C_V_REWRITTEN_OPEN: usize = 34;
const C_BOUND_BYTES: usize = 35;
const C_REBIND: usize = 36;
const C_REBIND_BYTES: usize = 37;
const CN: usize = 38;

static C: [[AtomicU64; CN]; 3] = [const { [const { AtomicU64::new(0) }; CN] }; 3];
static FRAMES: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static FRAME_AT: AtomicU64 = AtomicU64::new(0);

#[inline]
fn count(i: usize, v: u64) {
    C[usize::from(mode()).min(2)][i].fetch_add(v, Relaxed);
}

/// (`super::drain`) A drain's own told bytes (before what is held).
pub(super) fn drained(new_bytes: u64) {
    if !asked_any() {
        return;
    }
    count(C_NEW_BYTES, new_bytes);
    count(C_DRAINS, 1);
    let frame = crate::frame::current();
    let was = FRAME_AT.swap(frame, Relaxed);
    if was != 0 {
        FRAMES[usize::from(mode()).min(2)].fetch_add(frame.saturating_sub(was), Relaxed);
    }
}

/// (`super::copied`) Told bytes a copy read.
#[inline]
pub(super) fn copied(read: usize) {
    if asked_any() && read != 0 {
        count(C_READ_BYTES, read as u64);
    }
}

/// (`super::victory_ledger_wrote`) A pool block told at its allocation (the hold's path).
#[inline]
pub(super) fn alloc_told() {
    if asked_any() {
        count(C_ALLOC_TELLS, 1);
    }
}

/// Every 5 s with the ledger's lines: `submit tell (round 30)`, one for each mode that had drains.
pub(super) fn line() {
    if !asked_any() {
        return;
    }
    #[cfg(feature = "diagnostics")]
    let samples = std::mem::take(&mut *SAMPLES.lock().unwrap_or_else(|e| e.into_inner()));
    #[cfg(not(feature = "diagnostics"))]
    let samples: Vec<String> = Vec::new();
    for m in 0..3 {
        let v: [u64; CN] = std::array::from_fn(|i| C[m][i].swap(0, Relaxed));
        let frames = FRAMES[m].swap(0, Relaxed);
        if v[C_DRAINS] == 0 {
            continue;
        }
        let f = frames.max(1) as f64;
        let per = |i: usize| v[i] as f64 / f;
        let kib = |i: usize| v[i] as f64 / f / 1024.0;
        let held_blocks = v[C_ALLOC_TELLS];
        let told = v[C_TOLD];
        tracing::info!(
            "submit tell (VICTORY_LEDGER_SUBMIT_TELL={}, round 30), {frames} frames, mode {} (0 off, 1 on, 2 verify), per frame: \
             {:.0} pool blocks into windows ({:.1} KiB), {:.1} closes took a window ({:.1} found it empty), {:.1} lists submitted with blocks; \
             PUBLISHED AT SUBMIT {:.0} blocks ({:.1} KiB) in {:.1} joined runs ({:.1} KiB); \
             STILL ON A HOLD: {:.0} blocks told at their allocation ({} drains each), of them outside the pool's parts {:.1}, no window {:.1}, \
             aged in their window (no close within {AGE} drains) {:.1}, bundles' {:.1}, lists reset unsubmitted {:.1}; \
             THE BOUND GUARD: {:.0} bound pool ranges, {:.1} over a block whose list was not submitted yet ({:.1} KiB published{});              of the bound ranges wider than a pool page (left by the guard) {:.1}, {:.1} over such blocks ({:.1} KiB not published); \
             narrow bound pool ranges' KiB {:.1}; RE-BIND (round 30b, {}): {:.1} ranges bound again over parts idle {REBIND_AFTER} drains ({:.1} KiB); \
             TAKES: publications a block {} (hold path {} drains each), the drains' own told {:.1} KiB, the copies read {:.1} KiB as told \
             ({:.2} per KiB told){}{}",
            match asked().mode {
                ON if asked().ab => "VICTORY_AB",
                ON => "1",
                VERIFY => "verify",
                _ => "0",
            },
            m,
            per(C_BLOCKS),
            kib(C_BYTES),
            per(C_CLOSES),
            per(C_CLOSES_EMPTY),
            per(C_LISTS),
            per(C_TOLD),
            kib(C_TOLD_BYTES),
            per(C_RUNS),
            kib(C_RUN_BYTES),
            held_blocks as f64 / f,
            super::hold(),
            per(C_OUTSIDE),
            per(C_NO_WINDOW),
            per(C_HOLD_AGED),
            per(C_HOLD_BUNDLE),
            per(C_HOLD_DROPPED),
            per(C_BOUND),
            per(C_GUARD_RANGES),
            kib(C_GUARD_BYTES),
            if asked().mode == VERIFY { ", not published: verify" } else { "" },
            per(C_WIDE),
            per(C_WIDE_HIT),
            kib(C_WIDE_BYTES),
            kib(C_BOUND_BYTES),
            if rebind_on() { "published" } else { "counted only: VICTORY_LEDGER_SUBMIT_REBIND=0" },
            per(C_REBIND),
            kib(C_REBIND_BYTES),
            if m == usize::from(ON) && told + held_blocks > 0 {
                format!("{:.2}", (told as f64 + held_blocks as f64 * super::hold() as f64) / (told + held_blocks) as f64)
            } else {
                format!("{}", super::hold())
            },
            super::hold(),
            kib(C_NEW_BYTES),
            kib(C_READ_BYTES),
            if v[C_NEW_BYTES] != 0 { v[C_READ_BYTES] as f64 / v[C_NEW_BYTES] as f64 } else { 0.0 },
            if m == usize::from(VERIFY) {
                format!(
                    "; VERIFY at {:.1} submissions a frame, after their refreshes: bound ranges over blocks of submitted lists {:.1}, \
                     DIFFERING FROM WHAT THE HOLD TOOK (the misses told at submit fixes) {:.2} ({:.2} KiB), \
                     REWRITTEN SINCE THEIR LIST'S SUBMISSION (told at submit would leave them out: 0 is the goal) {:.2} (and {:.2} with a block                      of an unsubmitted list in their parts: the page's next life), \
                     bound over blocks whose list was not submitted yet (the guard's, with 1) {:.1}; not compared: (1 in {VERIFY_EVERY} compared, {VERIFY_MOST} a submission at most) {:.1}, wide ranges {:.1}, page trailers {:.1}",
                    per(C_V_SUBMISSIONS),
                    per(C_V_OVER),
                    per(C_V_MISSED),
                    kib(C_V_MISSED_BYTES),
                    per(C_V_REWRITTEN),
                    per(C_V_REWRITTEN_OPEN),
                    per(C_V_OPEN),
                    per(C_V_SKIPPED),
                    per(C_V_WIDE),
                    per(C_V_DEAD),
                )
            } else {
                String::new()
            },
            if samples.is_empty() || m != usize::from(VERIFY) { String::new() } else { format!("; first: {}", samples.join("; ")) },
        );
    }
    let open = OPEN_BLOCKS.load(Relaxed);
    let windows = WINDOWS.lock().unwrap_or_else(|e| e.into_inner()).len();
    tracing::info!(open, windows, "submit tell (round 30): blocks not yet told at their submission now, threads' windows");
}
