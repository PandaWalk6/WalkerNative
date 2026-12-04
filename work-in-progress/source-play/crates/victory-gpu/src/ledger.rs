//! (`VICTORY_LEDGER`) Known writes instead of discovered ones
//! (`fault-sites/layer-known-writes-design.md`, its closing section): title
//! memory whose writers we know tells us what it wrote, byte by byte, and is
//! neither guarded nor asked of the kernel. For now that is the title's
//! constants pool (`crate::pooltable`, `fault-sites/pool-allocator-re.md`,
//! `fault-sites/re-constants-upload.md`), registered as exempt once the title
//! has set it up ([`exempt`]).
//!
//! - Unset or `0`: off. Nothing here runs but a load or two of a switch.
//! - `verify`: guards and the journal as before; what they find written in
//!   exempt memory is checked against what was told ([`noted`], [`faulted`]),
//!   and a line every five seconds says how much of it was covered.
//! - `1`: exempt memory is never guarded, never asked of write-watch and
//!   never noted in the journal (`crate::watch`); each host copy over it takes
//!   exactly the byte ranges told since it last looked ([`View`]).
//! - In diagnostics builds `VICTORY_AB` may name `VICTORY_LEDGER`: `1` in the
//!   phases that have its bit, off in the others. The mode only ever changes
//!   at a [`drain`] (on the submitting thread, before that submission's asking
//!   and refreshes), what is told is told in both phases, and a change to `1`
//!   starts every copy's view anew ([`EPOCH`]) and gives the guards back, while
//!   a change to off leaves the exempt blocks unguarded and not clean, so the
//!   first asking after it finds all of them written. `verify` is the
//!   environment's alone.
//!
//! Producers (any thread, thousands of times a frame, no lock once a thread
//! has its ring): [`title_wrote`] and [`victory_ledger_wrote`] (the latter for
//! machine code: the stubs at the title's allocator entries and its `memcpy`,
//! `memmove` and `memset` imports, [`install`]); [`ours`] for our own writes
//! (the `crate::pagekinds::ours` chokepoint). Each thread has a ring of
//! entries; when it is full, a bit per 4 KiB part of the pool takes the range.
//!
//! Consumer: [`drain`], once per submission, takes the rings into one sorted
//! segment of byte ranges and publishes it under the next number. Every range
//! is published by the drain that took it and again by the next submissions'
//! drains, `VICTORY_LEDGER_HOLD` drains in all (default 3; a [`drain_again`]
//! in between publishes it too, and holds it still):
//! the allocator stubs tell a block before the title fills it, and the import
//! stubs tell a copy just before it is made, so a refresh between the telling
//! and the bytes would take what was there before. Each host copy over exempt
//! memory keeps a [`View`]: the last segment it read and the byte ranges it has
//! still to take; a refresh takes exactly those of its range.
//!
//! (`VICTORY_LEDGER_WIDE`, [`wide`]) Regions D and E beside the pool: checked
//! in `verify`; with `1`, exempt memory too while the pool's mode is `1`, less
//! their holes, with segments and views of their own.

// (Round 16) `VICTORY_TOLD_CHECK=1`: bound ranges compared with the title's bytes after their submission's refreshes.
#[cfg(feature = "diagnostics")]
mod check;
// (Round 31) `VICTORY_TOLD_FFX=1`: the FidelityFX DLL's copies into its upload buffer told, routed to the old path.
mod ffx;
// (Round 32) `VICTORY_TOLD_CACHED_WRITERS=<bits>`: the cached GPU memory's last untold writers (28A2), told at entry.
mod cachedw;
// (Round 32) `VICTORY_TOLD_WC_SLOTS=1`: the 0x2e000 wc buffer of 0x5c0-byte records told at its writers' returns.
mod wcslots;
pub(crate) use ffx::unskip as ffx_unskip;
// (Round 30) `VICTORY_LEDGER_SUBMIT_TELL=1|verify`: the pool allocators' blocks told at their list's submission.
mod submit;
mod told;
mod wide;
// (Upload hooks, engineer U2) `VICTORY_DE_AFTER=verify|1`: E's ring allocations told after their bytes.
mod deafter;

/// (U2, `VICTORY_DE_AFTER=verify`) Whether a wide take's compare is to be checked for misses.
#[inline]
pub(crate) fn de_after_verifying() -> bool {
    deafter::verifying()
}
pub(crate) use deafter::{compared as de_after_compared, unchecked as de_after_unchecked};

/// (Engineer R, `crate::refclass`) The where-meter's class of title memory at `at` (0 pool, 1 D/E exempt, 2 D/E holes,
/// 3 the 32 MiB below the pool, 4 elsewhere, 5-8 the told classes own, wc, views, descriptors, 9 cached GPU memory).
pub(crate) fn where_class(at: usize) -> usize {
    wide::class_of(at)
}

/// (Engineer R, `crate::host::pull`) The pool's exempt range (pool C), or nothing.
pub(crate) fn pool_range() -> (usize, usize) {
    if count() > 0 { range(0) } else { (0, 0) }
}

/// (Engineer R) Whether the FidelityFX DLL's copies ever told `[a, b)`.
pub(crate) fn ffx_told_ever(a: usize, b: usize) -> bool {
    ffx::told_ever(a, b)
}

/// (Round 30, `crate::list`) A pool block handed out while a list was recorded, kept with the list until it is submitted.
pub(crate) use submit::Block as SubmitBlock;
pub(crate) use submit::{closed as submit_closed, dropped as submit_dropped, guard as submit_guard, guard_wanted as submit_guard_wanted, submitted as submit_submitted};
#[cfg(feature = "diagnostics")]
pub(crate) use submit::{verify_on as submit_verify_on, verify_submission as submit_verify};

/// (Round 30) Whether `VICTORY_LEDGER_SUBMIT_TELL` is asked for at all: the lists keep their blocks, the queue tells them.
#[inline]
pub(crate) fn submit_asked() -> bool {
    submit::asked_any()
}

#[cfg(feature = "diagnostics")]
pub(crate) use check::{bound as check_bound, hot_snapshot as check_hot_snapshot, hot_wanted as check_hot_wanted, on as check_on, submission as check_submission};
// (Round 20) The send mode of exempt D and E, and the census of GPU writers there; the card check's tags.
pub(crate) use wide::{SEND_BLOCK as WIDE_SEND_BLOCK, SEND_COMPARE as WIDE_SEND_COMPARE, send_mode as wide_send_mode};
#[cfg(feature = "diagnostics")]
pub(crate) use wide::{GPU_COPY, GPU_ROOT, GPU_SIZED, census_on as gpu_census_on, gpu_census};
#[cfg(feature = "diagnostics")]
pub(crate) use wide::{entry_of as wide_entry_of, gpu_written_near, place_of as wide_place_of};

#[cfg(feature = "diagnostics")]
/// (Round 20) The number of the last drain (the card check's send stamps).
pub(crate) fn drain_no() -> u64 {
    DRAIN_NO.load(Relaxed)
}

#[cfg(feature = "diagnostics")]
/// (Round 20, the card check) The exempt ranges of D and E now (empty while wide is off).
pub(crate) fn wide_exempt_now() -> Vec<(usize, usize)> {
    if !wide::on() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some((lo, hi)) = wide::bounds() {
        wide::each_exempt(lo, hi - lo, |a, b| out.push((a, b)));
    }
    out
}

// ---- (Round 20b) Card unknown: GPU writes over copies whose sends compare with the CPU side.
//
// Under `VICTORY_GRAPHICS_NO_BACK` nothing of what shaders write comes back to a copy's CPU side, so a told run
// compared with it before it goes up (`Shadow::compare_in`, "compare-before-send") skips bytes the title rewrote with
// the value the CPU side holds while the card holds the shader's: a counter the title resets to 0 (round 20's card
// check: E's ring entry 1, site 0x144e31e00). The fix: a submission's declared GPU writes mark their lines of the copy
// card unknown (`Shadow::card_unknown_mark`, with the submission's drain number g); a told line newer than g (a fresh
// tell, kept here by line: never a hold's re-publication) goes up whole and is known again. The old path sends what
// it finds written whole already; where it compares too (`VICTORY_SEND_CHANGED`, copies of changes only), a marked
// line it takes goes up whole.

/// Bytes of a line of [`fresh_at`] and of the copies' marks.
pub(crate) const LINE: usize = 64;

/// (Round 20b) `VICTORY_CARD_UNKNOWN`: unset or anything but `0`, on (it acts only where a told path compares: the
/// pool's and D's and E's exempt memory); `0` off (an A/B of the fix only).
pub(crate) fn card_unknown_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_CARD_UNKNOWN").map_or(true, |v| v.trim() != "0");
        if on {
            tracing::info!(
                line_bytes = LINE,
                "card unknown (VICTORY_CARD_UNKNOWN, round 20b): on; a declared GPU write (a UAV of its own length, a copy's \
                 destination, a root UAV from its start through its ring allocation, else its ring entry's copy, else its \
                 exempt range) marks its lines of the copy card unknown; a told run over such a line, told fresh after the \
                 GPU-writing submission, goes up whole (hold re-publications are compared as before); the line \"card \
                 unknown (round 20b)\" every 5 s"
            );
        } else {
            tracing::warn!("card unknown (VICTORY_CARD_UNKNOWN=0, round 20b): OFF: round 20's compare-before-send over GPU-written bytes");
        }
        on
    })
}

/// Per line from `.0`: the drain number that last published a fresh tell of it (0: none kept).
static FRESH: OnceLock<(usize, Box<[AtomicU32]>)> = OnceLock::new();
/// What the table covers from its start: the pool, D and E lie in the 174 MiB graphics buffer, in that order.
const FRESH_SPAN: usize = 256 << 20;

fn fresh_table() -> Option<&'static (usize, Box<[AtomicU32]>)> {
    if let Some(t) = FRESH.get() {
        return Some(t);
    }
    let base = if count() > 0 { range(0).0 } else { wide::bounds()?.0 } / BLOCK * BLOCK;
    Some(FRESH.get_or_init(|| {
        tracing::info!(
            base = format_args!("{base:#x}"),
            end = format_args!("{:#x}", base + FRESH_SPAN),
            "card unknown (round 20b): fresh tells kept by 64-byte line over this range (a line outside it that a GPU write marks goes up whole)"
        );
        (base, (0..FRESH_SPAN / LINE).map(|_| AtomicU32::new(0)).collect())
    }))
}

/// (The drains) `runs` were published fresh (told since the drain before, not re-published by the hold) at drain
/// `drain`.
fn fresh_note(runs: &[(usize, usize)], drain: u64) {
    if runs.is_empty() || !card_unknown_on() {
        return;
    }
    let Some((base, lines)) = fresh_table() else {
        return;
    };
    let d = (drain.max(1) as u32) & FRESH_DRAIN;
    for &(a, b) in runs {
        if b <= *base || a >= b {
            continue;
        }
        let (a, b) = (a.max(*base), b.min(base + FRESH_SPAN));
        if a >= b {
            continue;
        }
        for k in (a - base) / LINE..=(b - 1 - base) / LINE {
            // A line the tell holds in part is marked so (the card check tells its K1 apart); one held whole by
            // another tell of the same drain stays whole. (The drains run on one thread.)
            let line_at = base + k * LINE;
            let whole = a <= line_at && line_at + LINE <= b;
            let cur = lines[k].load(Relaxed);
            let v = if whole || (cur & FRESH_DRAIN == d && cur & FRESH_PART == 0) { d } else { d | FRESH_PART };
            lines[k].store(v, Relaxed);
        }
    }
}

/// (Round 20b) Of [`fresh_at`]'s value: the drain number, and the bit "the last fresh tell held the line in part".
pub(crate) const FRESH_DRAIN: u32 = 0x7fff_ffff;
pub(crate) const FRESH_PART: u32 = 0x8000_0000;

/// (Round 20b) The drain that last published a fresh tell of the line holding `p` (`Some(0)`: none since the table
/// began), with [`FRESH_PART`] if that tell held the line in part; `None` where the table does not reach.
pub(crate) fn fresh_at(p: usize) -> Option<u32> {
    let (base, lines) = FRESH.get()?;
    lines.get(p.checked_sub(*base)? / LINE).map(|x| x.load(Relaxed))
}

/// (Round 20b) The drain number a submission's marks carry: its own (taken at its start), the last one.
pub(crate) fn card_unknown_drain() -> u64 {
    DRAIN_NO.load(Relaxed)
}

/// (Round 20b) Where a root UAV declared from `start` to its copy's end (`end`) may write, bounded: its ring
/// allocation (with `VICTORY_LEDGER_ALLOC_SITES=1`), else its ring entry's copy, else the exempt range it starts in
/// (the pool's, D's or E's), else 64 KiB (memory on the old path: its sends are whole anyway).
pub(crate) fn root_write_end(start: usize, end: usize) -> usize {
    let bound = wide::alloc_range(start)
        .map(|r| r.1)
        .or_else(|| wide::entry_range(start).map(|r| r.1))
        .or_else(|| (0..count()).map(range).find(|r| (r.0..r.1).contains(&start)).map(|r| r.1))
        .or_else(|| wide::first_meeting(start, start + 1).map(|r| r.1))
        .unwrap_or(start + BLOCK);
    bound.min(end).max(start)
}

/// (Round 20b) The meter's counts: [class][place] bytes (and for the forced sends, runs in `CU_RUNS`).
pub(crate) const CU_MARKED: usize = 0;
pub(crate) const CU_FORCED: usize = 1;
pub(crate) const CU_FORCED_OLD: usize = 2;
pub(crate) const CU_CLEARED: usize = 3;
const CU_RUNS: usize = 4;
const CUN: usize = 5;
const CU_PLACES: [&str; 3] = ["the pool", "D and E", "elsewhere"];
static CU: [[AtomicU64; 3]; CUN] = [const { [const { AtomicU64::new(0) }; 3] }; CUN];
static CU_DECLARED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static CU_FRAME: AtomicU64 = AtomicU64::new(0);

pub(crate) fn card_unknown_count(class: usize, at: usize, bytes: u64) {
    let place = if count() > 0 && (0..count()).map(range).any(|r| (r.0..r.1).contains(&at)) {
        0
    } else if wide::exempt_contains(at) {
        1
    } else {
        2
    };
    CU[class.min(CUN - 1)][place].fetch_add(bytes, Relaxed);
    if class == CU_FORCED || class == CU_FORCED_OLD {
        CU[CU_RUNS][place].fetch_add(1, Relaxed);
    }
}

/// (Round 20b, `Host::submit`) The declared GPU writes a submission marked: (writes, of them root UAVs).
pub(crate) fn card_unknown_declared(writes: u64, roots: u64) {
    CU_DECLARED[0].fetch_add(writes, Relaxed);
    CU_DECLARED[1].fetch_add(roots, Relaxed);
}

fn card_unknown_line() {
    if !card_unknown_on() {
        return;
    }
    let now = crate::frame::current();
    let frames = now.saturating_sub(CU_FRAME.swap(now, Relaxed)).max(1) as f64;
    let v: Vec<[u64; 3]> = (0..CUN).map(|c| std::array::from_fn(|p| CU[c][p].swap(0, Relaxed))).collect();
    let by = |c: usize, kib: bool| {
        (0..3)
            .map(|p| if kib { format!("{} {:.1} KiB", CU_PLACES[p], v[c][p] as f64 / 1024.0 / frames) } else { format!("{} {:.1}", CU_PLACES[p], v[c][p] as f64 / frames) })
            .collect::<Vec<_>>()
            .join(", ")
    };
    tracing::info!(
        "card unknown (round 20b), per frame over {frames:.0} frames: GPU writes declared {:.1} (root UAVs {:.1}); bytes marked [{}]; \
         told runs forced whole (fresh tells over marked lines) [{}] in [{}] runs; the old path's compared takes forced [{}]; \
         lines known again [{}]",
        CU_DECLARED[0].swap(0, Relaxed) as f64 / frames,
        CU_DECLARED[1].swap(0, Relaxed) as f64 / frames,
        by(CU_MARKED, true),
        by(CU_FORCED, true),
        by(CU_RUNS, false),
        by(CU_FORCED_OLD, true),
        by(CU_CLEARED, true),
    );
}

/// (Round 20, the card check) The told check's class of `p` and its block's tell history, ring allocation and slab
/// slot, as its stale samples name them.
#[cfg(feature = "diagnostics")]
pub(crate) fn card_tags(p: usize) -> (&'static str, String) {
    check::tags(p)
}

use std::borrow::Cow;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering::{AcqRel, Acquire, Relaxed, Release, SeqCst}};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

const OFF: u8 = 0;
const ON: u8 = 1;
const VERIFY: u8 = 2;

/// The unit guards and the journal go by (`crate::watch::PAGE`).
const BLOCK: usize = crate::watch::PAGE;
/// A part of a block, the unit the kernel and the spill bitmap go by.
const PART: usize = 4096;
/// A journal note of a whole block.
const WHOLE: u16 = u16::MAX;

/// What the environment asks for: the mode, or the switch's bit in `VICTORY_AB`.
struct Asked {
    mode: u8,
    ab: Option<u32>,
}

fn asked() -> &'static Asked {
    static ASKED: OnceLock<Asked> = OnceLock::new();
    ASKED.get_or_init(|| {
        if let Some(bit) = ab_bit("VICTORY_LEDGER") {
            return Asked { mode: OFF, ab: Some(bit) };
        }
        let mode = match switch_env("VICTORY_LEDGER").as_deref().map(str::trim) {
            Some("1") => ON,
            Some("verify") => VERIFY,
            _ => OFF,
        };
        Asked { mode, ab: None }
    })
}

// ---- (Round 14) `VICTORY_NATIVE_UPLOADS=1`: every told mode that is safe together, A/B-able as a whole
// (`VICTORY_AB=<s>,VICTORY_NATIVE_UPLOADS`: one bit for all of them). A switch's own variable wins over the
// umbrella's value for it; a switch named in `VICTORY_AB` itself goes by its own bit.

const NATIVE: &str = "VICTORY_NATIVE_UPLOADS";

/// Whether the umbrella is asked for: by its variable, or named in `VICTORY_AB`.
pub(crate) fn native_asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        #[cfg(feature = "diagnostics")]
        if crate::ab::bit(NATIVE).is_some() {
            return true;
        }
        std::env::var(NATIVE).is_ok_and(|v| matches!(v.trim(), "1" | "2"))
    })
}

/// (Round 26) `VICTORY_NATIVE_UPLOADS=2`: the umbrella plus this round's told modes that have a verify (wc's mode 3).
/// 1 for `1` (or the umbrella named in `VICTORY_AB`), 0 when not asked.
pub(crate) fn native_level() -> u8 {
    static L: OnceLock<u8> = OnceLock::new();
    *L.get_or_init(|| match std::env::var(NATIVE).as_deref().map(str::trim) {
        Ok("2") => 2,
        _ => u8::from(native_asked()),
    })
}

/// What the umbrella sets a switch to. (Round 15) `VICTORY_TOLD_VIEWS` too: its mode `1` is built.
fn native_value(name: &str) -> Option<&'static str> {
    match name {
        "VICTORY_LEDGER" | "VICTORY_LEDGER_WIDE" | "VICTORY_TOLD_DESCRIPTORS" | "VICTORY_TOLD_OWN" | "VICTORY_VIEW_SLOTS" | "VICTORY_TOLD_VIEWS" => {
            Some("1")
        }
        // (Round 30) The pool allocators' blocks told at their list's submission (fail closed to the hold).
        "VICTORY_LEDGER_SUBMIT_TELL" => Some("1"),
        // The wc arena's best mode: the kernel asked about the told blocks only (round 14: coalesced).
        // (Round 26) With `VICTORY_NATIVE_UPLOADS=2`: mode 3, no kernel asking but the nets and the retained set's readers.
        "VICTORY_TOLD_WC" if native_level() == 2 => Some("3"),
        // (Round 28A) With `VICTORY_NATIVE_UPLOADS=2`: the title's cached GPU memory journal-fed (its verify ran first).
        "VICTORY_TOLD_CACHED" if native_level() == 2 => Some("1"),
        "VICTORY_TOLD_WC" => Some("2"),
        _ => None,
    }
}

/// A switch's value: its own variable if it is set, else what the umbrella sets it to.
pub(crate) fn switch_env(name: &str) -> Option<String> {
    match std::env::var(name) {
        Ok(v) => Some(v),
        Err(_) if native_asked() => native_value(name).map(str::to_string),
        Err(_) => None,
    }
}

/// A switch's bit in `VICTORY_AB`: its own, or (one the umbrella sets) the umbrella's.
pub(crate) fn ab_bit(name: &str) -> Option<u32> {
    #[cfg(feature = "diagnostics")]
    {
        crate::ab::bit(name).or_else(|| if native_value(name).is_some() { crate::ab::bit(NATIVE) } else { None })
    }
    #[cfg(not(feature = "diagnostics"))]
    {
        let _ = name;
        None
    }
}

/// Whether this phase has the switch on (`None`: it does not change while the title runs).
pub(crate) fn ab_pick(name: &str) -> Option<bool> {
    #[cfg(feature = "diagnostics")]
    {
        ab_bit(name).map(crate::ab::on)
    }
    #[cfg(not(feature = "diagnostics"))]
    {
        let _ = name;
        None
    }
}

/// (Round 14) The umbrella's line, once.
fn native_line() {
    if !native_asked() {
        return;
    }
    let ab = ab_bit("VICTORY_LEDGER").is_some();
    let of = |name: &str| format!("{name}={}", switch_env(name).unwrap_or_else(|| "unset".into()));
    tracing::info!(
        "native uploads: on (VICTORY_NATIVE_UPLOADS={}{}): {}, {}, {}, {}, {}, {}, {}, {} (round 15; round 26: 2 adds wc's mode 3; round 30: the submit tell); \
         each class still says its own \"on\" line, and keeps the old path where a hook or pattern is not found",
        native_level().max(1),
        if ab { ", A/B as a whole" } else { "" },
        of("VICTORY_LEDGER"),
        of("VICTORY_LEDGER_WIDE"),
        of("VICTORY_TOLD_DESCRIPTORS"),
        of("VICTORY_TOLD_WC"),
        of("VICTORY_TOLD_OWN"),
        of("VICTORY_VIEW_SLOTS"),
        of("VICTORY_TOLD_VIEWS"),
        of("VICTORY_LEDGER_SUBMIT_TELL"),
    );
}

/// The mode in force: changed only by [`drain`].
static MODE: AtomicU8 = AtomicU8::new(OFF);

/// Whether exempt memory goes by the ledger alone (`VICTORY_LEDGER=1`, now).
#[inline]
pub(crate) fn on() -> bool {
    MODE.load(Relaxed) == ON
}

// ---- Exempt ranges.

const MOST: usize = 4;
/// `[start, end)` of each, on 64 KiB lines; set once each, before the count.
static EXEMPT: [[AtomicUsize; 2]; MOST] = [const { [const { AtomicUsize::new(0) }; 2] }; MOST];
static EXEMPT_N: AtomicUsize = AtomicUsize::new(0);
/// Registrations, one at a time.
static REGISTER: Mutex<()> = Mutex::new(());

#[inline]
fn count() -> usize {
    EXEMPT_N.load(Acquire)
}

#[inline]
fn range(i: usize) -> (usize, usize) {
    (EXEMPT[i][0].load(Relaxed), EXEMPT[i][1].load(Relaxed))
}

/// The parts of `[at, at + len)` in exempt ranges, each cut to its range.
#[inline]
fn each_exempt(at: usize, len: usize, mut f: impl FnMut(usize, usize)) {
    let end = at.saturating_add(len);
    for i in 0..count() {
        let (a, b) = range(i);
        if a < end && at < b {
            f(at.max(a), end.min(b));
        }
    }
}

fn exempt_any(from: usize, to: usize) -> bool {
    (0..count()).any(|i| {
        let (a, b) = range(i);
        a < to && from < b
    })
}

/// Whether `[from, to)` meets exempt memory: the pool's, and
/// (`VICTORY_LEDGER_WIDE=1`, on) D's and E's less their holes.
#[inline]
fn exempt_meets(from: usize, to: usize) -> bool {
    exempt_any(from, to) || wide::on() && wide::exempt_meets(from, to) || told::exempt_meets(from, to)
}

/// Whether 64 KiB block `block` (a `crate::watch` page number) is exempt
/// memory (exempt ranges lie on 64 KiB lines: a block is in one whole or not
/// at all).
#[inline]
pub(crate) fn exempt_block(block: usize) -> bool {
    let at = block.wrapping_mul(BLOCK);
    (0..count()).any(|i| {
        let (a, b) = range(i);
        a <= at && at < b
    }) || wide::on() && wide::exempt_block(block) || told::exempt_block(block)
}

/// `[start, start + len)`, cut inward to 64 KiB lines, is told by its
/// writers from now on: with `1` no guard, no kernel asking and no journal note
/// covers it (its guards are given back now), and every copy over it takes it
/// whole once.
pub(crate) fn exempt(start: usize, len: usize) {
    let _one = REGISTER.lock().unwrap_or_else(|e| e.into_inner());
    let (a, b) = (start.next_multiple_of(BLOCK), start.saturating_add(len) / BLOCK * BLOCK);
    let n = count();
    if a >= b || n >= MOST || exempt_any(a, b) {
        return;
    }
    if n == 0 {
        spill_over(a, b);
        verify_over(a, b);
        blocks_over(B_POOL, a, b);
    }
    EXEMPT[n][0].store(a, Relaxed);
    EXEMPT[n][1].store(b, Relaxed);
    EXEMPT_N.store(n + 1, Release);
    // Every copy's view begins anew: it never took this as exempt memory.
    EPOCH.fetch_add(1, SeqCst);
    bounds_changed();
    if on() {
        crate::watch::exempt_opened(a, b);
    }
    tracing::info!(start = format_args!("{a:#x}"), end = format_args!("{b:#x}"), "ledger: exempt memory, told by its writers (VICTORY_LEDGER)");
}

/// (Round 28A, `VICTORY_TOLD_CACHED=verify`; `crate::watch::writes`) The asking's caller on this thread (none: the
/// submission's asking ahead, `watch::ask_ahead`, or `watch::buffer_writes`).
#[inline]
pub(crate) fn cached_asker(at: Option<&'static std::panic::Location<'static>>) {
    wide::cached_asker(at);
}

/// (Round 28A, `VICTORY_TOLD_CACHED`; `crate::shadow::Shadow::refresh`) A list reads `[at, at + len)` of a title
/// buffer: a sized range, or (`tail`) a root view's rest of the buffer.
#[inline]
pub(crate) fn cached_declared(at: usize, len: usize, tail: bool) {
    wide::cached_declared(at, len, tail);
}

/// (Round 28A, `VICTORY_TOLD_CACHED`; `crate::watch::ask_ahead` and `writes`) A refresh asks about these exact ranges
/// (what its lists read): the cached GPU memory's pages they hold are marked as read by the card.
#[inline]
pub(crate) fn cached_bound(ranges: &mut dyn Iterator<Item = (usize, usize)>) {
    wide::cached_bound(ranges);
}

/// (Round 15, `victory-hle`'s `XMemVirtualAlloc`) `[start, start + len)` is the title's cached GPU memory (the
/// console's GPU bit 0x2000, not write-combined): its own class in the where-meter and the discovery-left line.
pub fn gpu_cached_region(start: usize, len: usize) {
    if len != 0 {
        wide::gpu_cached(start, len);
    }
}

/// (Round 15, `VICTORY_TOLD_VIEWS=1`) `f`'s tells of ours are noted in the journal by the caller itself (the
/// landings beside the guards): the told views' feed leaves them out.
pub(crate) fn noted_by_caller<T>(f: impl FnOnce() -> T) -> T {
    told::NOTED_BY_CALLER.with(|c| c.set(true));
    let out = f();
    told::NOTED_BY_CALLER.with(|c| c.set(false));
    out
}

/// (Round 15, `VICTORY_TOLD_VIEWS=1`, on) Whether `[start, end)` meets the streaming views, which go by their tells
/// (journal-fed: neither guarded nor asked).
#[inline]
pub(crate) fn views_told_meets(start: usize, end: usize) -> bool {
    on() && told::views_fed_meets(start, end)
}

/// (Round 15, `VICTORY_TOLD_VIEWS=1`, on) Whether 64 KiB block `block` is of the told views: never guarded.
#[inline]
pub(crate) fn views_told_block(block: usize) -> bool {
    on() && told::views_fed_block(block)
}

/// (Round 33, `VICTORY_TOLD_WC3_TAKE_GUARD=1`, wc mode 3) Our read took `len` bytes of title memory at `src` into
/// `taken`: wc pages whose bytes taken are not their baseline's are noted at the next drain.
#[inline]
pub(crate) fn wc3_taken(src: usize, taken: *const u8, len: usize) {
    if on() {
        told::wc3_taken(src, taken, len);
    }
}

/// (`VICTORY_LEDGER=1`) Of `[start, end)`: the exempt part (the first exempt
/// range it meets, cut to it), if it has one. The parts before and after it
/// are the caller's.
pub(crate) fn untracked(start: usize, end: usize) -> Option<(usize, usize)> {
    if !on() {
        return None;
    }
    let pool = (0..count()).map(range).find(|&(a, b)| a < end && start < b);
    // (`VICTORY_LEDGER_WIDE=1`, on) Of D's and E's too: the lowest of them all.
    let wide = if wide::on() { wide::first_meeting(start, end) } else { None };
    // (`VICTORY_TOLD_DESCRIPTORS=1`, on) And descriptor regions A and B; (`VICTORY_TOLD_OWN=1`,
    // `VICTORY_TOLD_WC=1`, on) and the memory whose journal its tells keep: answered from the journal.
    pool.into_iter()
        .chain(wide)
        .chain(told::first_meeting(start, end))
        .chain(told::fed_meeting(start, end))
        .min()
        .map(|(a, b)| (start.max(a), end.min(b)))
}

/// (Round 24, `VICTORY_CLEAN_COUNT`) The parts of `[start, end)` outside the journal-fed pieces now (with the ledger on:
/// `crate::watch::writes_since` answers the fed parts from the journal alone, as the drains' tells keep it), pushed onto
/// `rest`; all of it with the ledger off.
pub(crate) fn fed_rest(start: usize, end: usize, rest: &mut Vec<(usize, usize)>) {
    if start >= end {
        return;
    }
    if !on() {
        rest.push((start, end));
        return;
    }
    told::with_fed(|s| match s {
        Some(s) => s.cut_into(start, end, rest),
        None => rest.push((start, end)),
    });
}

/// (Round 24, `VICTORY_CLEAN_COUNT`) What a clean proof of a host copy is made under, of the ledger: its mode, whether
/// D and E are exempt, and its epoch (views begin anew; something told had nowhere to go). A change of any ends every
/// proof.
pub(crate) fn round24_key() -> u64 {
    EPOCH.load(Acquire).wrapping_mul(16) | u64::from(MODE.load(Relaxed)) | u64::from(wide::on()) << 3
}

/// (`VICTORY_LEDGER=1`) `[from, to)` in pieces, in order, each exempt or not;
/// `None` when no part of it is exempt (or the ledger is not on).
pub(crate) fn split(from: usize, to: usize) -> Option<Vec<(usize, usize, bool)>> {
    if !on() || !exempt_meets(from, to) {
        return None;
    }
    let mut parts: Vec<(usize, usize)> = Vec::new();
    each_exempt(from, to - from, |a, b| parts.push((a, b)));
    if wide::on() {
        wide::each_exempt(from, to - from, |a, b| parts.push((a, b)));
    }
    if let Some((a, b)) = told::first_meeting(from, to) {
        parts.push((a.max(from), b.min(to)));
    }
    parts.sort_unstable();
    let mut out = Vec::with_capacity(2 * parts.len() + 1);
    let mut at = from;
    for (a, b) in parts {
        if at < a {
            out.push((at, a, false));
        }
        out.push((a, b, true));
        at = b;
    }
    if at < to {
        out.push((at, to, false));
    }
    Some(out)
}

/// (Round 19) [`split`] without a vector: `f(start, end, exempt)` for each piece of `[from, to)` in order (nothing
/// for an empty range). The exempt pieces of the pool, of D and E and of the descriptors lie apart (at most a few
/// dozen meet one range: kept on the stack, the rest by [`split`]).
#[inline]
fn split_each(from: usize, to: usize, mut f: impl FnMut(usize, usize, bool)) {
    const MOST_PARTS: usize = 32;
    let mut parts = [(0usize, 0usize); MOST_PARTS];
    let (mut n, mut over) = (0usize, false);
    let mut add = |a: usize, b: usize| {
        if n < MOST_PARTS {
            parts[n] = (a, b);
            n += 1;
        } else {
            over = true;
        }
    };
    each_exempt(from, to - from, &mut add);
    if wide::on() {
        wide::each_exempt(from, to - from, &mut add);
    }
    if let Some((a, b)) = told::first_meeting(from, to) {
        add(a.max(from), b.min(to));
    }
    if over {
        for (a, b, e) in split(from, to).unwrap_or_else(|| vec![(from, to, false)]) {
            f(a, b, e);
        }
        return;
    }
    let parts = &mut parts[..n];
    parts.sort_unstable();
    let mut at = from;
    for &(a, b) in parts.iter() {
        if at < a {
            f(at, a, false);
        }
        f(a, b, true);
        at = b;
    }
    if at < to {
        f(at, to, false);
    }
}

/// (Round 19) `VICTORY_TOLD_FED_CHECK=1` (diagnostics): every [`outside`] answer is also computed round 18c's way
/// (`split` and `told::fed_outside_walk` per range) and compared; differences are counted and the first eight logged.
#[cfg(feature = "diagnostics")]
fn fed_check() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_TOLD_FED_CHECK").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::info!("told: ledger::outside checked against round 18c's walk at every call (VICTORY_TOLD_FED_CHECK=1, round 19): on");
        }
        on
    })
}

#[cfg(feature = "diagnostics")]
static FED_CHECKED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// (Round 18c's) `ranges` with their exempt parts cut out, the walk per range.
#[cfg(feature = "diagnostics")]
fn outside_walk(ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let fed = ranges.iter().any(|&(a, b)| a < b && told::fed_meeting_walk(a, b).is_some());
    let mut out = Vec::with_capacity(ranges.len() + 2);
    for &(from, to) in ranges {
        match split(from, to) {
            Some(parts) => out.extend(parts.into_iter().filter(|p| !p.2).map(|p| (p.0, p.1))),
            None => out.push((from, to)),
        }
    }
    if fed {
        out = out.into_iter().flat_map(told::fed_outside_walk).collect();
    }
    out
}

/// (`VICTORY_LEDGER=1`) `ranges` with their exempt parts cut out: nothing of
/// exempt memory is asked of the kernel or the guards.
///
/// (Round 19) The journal-fed pieces from their set (`told::with_fed`, built once per change), each range cut by
/// halving into one output vector: no vector per range, no walk of wc's bitmaps per range.
pub(crate) fn outside(ranges: &[(usize, usize)]) -> Cow<'_, [(usize, usize)]> {
    if !on() {
        return Cow::Borrowed(ranges);
    }
    #[cfg(feature = "diagnostics")]
    let _cost = cost_timer(TC_OUTSIDE);
    let out = told::with_fed(|fed| {
        // As round 18c: the fed pieces cut only when some range meets them.
        let fed = fed.filter(|f| ranges.iter().any(|&(a, b)| a < b && f.meets(a, b)));
        if fed.is_none() && !ranges.iter().any(|&(a, b)| a < b && exempt_meets(a, b)) {
            return None;
        }
        let mut out: Vec<(usize, usize)> = Vec::with_capacity(ranges.len() + 4);
        for &(from, to) in ranges {
            let mut push = |a: usize, b: usize| match fed {
                Some(f) => f.cut_into(a, b, &mut out),
                None => out.push((a, b)),
            };
            if from < to && exempt_meets(from, to) {
                split_each(from, to, |a, b, exempt| {
                    if !exempt {
                        push(a, b);
                    }
                });
            } else {
                push(from, to);
            }
        }
        Some(out)
    });
    #[cfg(feature = "diagnostics")]
    if fed_check() {
        let walk = outside_walk(ranges);
        let same = match &out {
            Some(o) => *o == walk,
            None => walk.as_slice() == ranges,
        };
        FED_CHECKED[0].fetch_add(1, Relaxed);
        if !same && FED_CHECKED[1].fetch_add(1, Relaxed) < 8 {
            tracing::warn!(
                ranges = ?&ranges[..ranges.len().min(4)],
                new = ?out.as_ref().map(|o| o[..o.len().min(8)].to_vec()),
                old = ?&walk[..walk.len().min(8)],
                "told: ledger::outside differs from round 18c's walk (VICTORY_TOLD_FED_CHECK=1)"
            );
        }
    }
    match out {
        Some(o) => Cow::Owned(o),
        None => Cow::Borrowed(ranges),
    }
}

/// (Round 18c's `outside`, kept for reference: replaced in round 19.)
#[allow(dead_code)]
fn outside_r18c(ranges: &[(usize, usize)]) -> Cow<'_, [(usize, usize)]> {
    let fed = on() && ranges.iter().any(|&(a, b)| a < b && told::fed_meeting(a, b).is_some());
    if !on() || !fed && !ranges.iter().any(|&(a, b)| a < b && exempt_meets(a, b)) {
        return Cow::Borrowed(ranges);
    }
    let mut out = Vec::with_capacity(ranges.len() + 2);
    for &(from, to) in ranges {
        match split(from, to) {
            Some(parts) => out.extend(parts.into_iter().filter(|p| !p.2).map(|p| (p.0, p.1))),
            None => out.push((from, to)),
        }
    }
    // (`VICTORY_TOLD_OWN=1`, `VICTORY_TOLD_WC=1`, on) Nor the memory whose journal its tells keep (its copies
    // take it the old way, from the journal: it is not in `split`'s pieces).
    if fed {
        out = out.into_iter().flat_map(told::fed_outside_walk).collect();
    }
    Cow::Owned(out)
}

/// (`VICTORY_LEDGER=1`) Of ranges shaders may be writing (`busy`): `Err` if
/// the exempt part of one has bytes told and not yet taken (`pending`: the
/// copy's view); else the parts that are not exempt, for the usual look.
pub(crate) fn cut_busy(busy: Vec<(usize, usize)>, pending: impl Fn(usize, usize) -> bool) -> Result<Vec<(usize, usize)>, ()> {
    if !on() || !busy.iter().any(|&(a, e)| exempt_meets(a, e)) {
        return Ok(busy);
    }
    let mut out = Vec::with_capacity(busy.len());
    for (from, to) in busy {
        let Some(parts) = split(from, to) else {
            out.push((from, to));
            continue;
        };
        for (a, b, exempt) in parts {
            if !exempt {
                out.push((a, b));
            } else if pending(a, b) {
                return Err(());
            }
        }
    }
    Ok(out)
}

// ---- Producers.

/// Entries of a thread's ring of writes (16 bytes each: 256 KiB a thread).
const SLOTS: usize = 16384;
/// Entries of a thread's ring of faults (`verify` only): its own, so that a
/// thread whose writes fill its ring still has every fault checked.
const FAULT_SLOTS: usize = 4096;
/// Rings at most, of either kind (the writes of threads beyond go to the
/// spill bitmap).
const RINGS_MOST: usize = 256;
/// An entry's second word: a fault (`verify`), its writer in the title's image.
const FAULT: u64 = 1 << 63;
const IN_TITLE: u64 = 1 << 62;
/// An entry's second word: written at the telling (a copy's import, ours, a
/// trailer), not a block given to be filled (an allocation): held one
/// submission's drain more, not [`hold`]'s.
const AT_WRITE: u64 = 1 << 61;
/// An entry's second word: told after the write was done (the game's flush
/// helper, the D index tables): published once, not held.
const AFTER: u64 = 1 << 60;
/// A block given to be filled (an allocation): held [`hold`] drains.
const ALLOC: u64 = 0;
/// An entry's bits 56-59: which producer told it ([`wide::SRC_OTHER`] and
/// the others), for the wide meter.
const SRC_SHIFT: u32 = 56;

/// One thread's entries of one kind: (address, length or fault), written by
/// that thread only (`head`), taken by [`drain`] only (`tail`).
struct Ring {
    head: AtomicUsize,
    tail: AtomicUsize,
    slots: Box<[[AtomicU64; 2]]>,
    /// A ring of faults.
    faults: bool,
}

static RINGS: Mutex<Vec<&'static Ring>> = Mutex::new(Vec::new());

thread_local! {
    /// The thread's rings, of writes and of faults: 0 none yet, [`NO_RING`]
    /// none to be had, else its address.
    static MINE: [std::cell::Cell<usize>; 2] = const { [std::cell::Cell::new(0), std::cell::Cell::new(0)] };
}
const NO_RING: usize = 1;

/// The thread's ring of writes (`faults` false) or of faults.
fn ring(faults: bool) -> Option<&'static Ring> {
    let k = usize::from(faults);
    match MINE.with(|m| m[k].get()) {
        0 => {
            let mut rings = RINGS.lock().unwrap_or_else(|e| e.into_inner());
            if rings.len() >= RINGS_MOST {
                MINE.with(|m| m[k].set(NO_RING));
                return None;
            }
            // (Made on the heap: no big value on a title thread's stack.)
            let n = if faults { FAULT_SLOTS } else { SLOTS };
            let slots: Box<[[AtomicU64; 2]]> = (0..n).map(|_| [AtomicU64::new(0), AtomicU64::new(0)]).collect();
            let ring: &'static Ring = Box::leak(Box::new(Ring { head: AtomicUsize::new(0), tail: AtomicUsize::new(0), slots, faults }));
            rings.push(ring);
            MINE.with(|m| m[k].set(std::ptr::from_ref(ring) as usize));
            Some(ring)
        }
        NO_RING => None,
        // SAFETY: a ring made above, leaked, never freed.
        at => Some(unsafe { &*(at as *const Ring) }),
    }
}

/// Into the thread's ring (of faults if `info` is one); false if it is full
/// (or there is none).
#[inline]
fn push(at: usize, info: u64) -> bool {
    let Some(r) = ring(info & FAULT != 0) else {
        return false;
    };
    let n = r.slots.len();
    let h = r.head.load(Relaxed);
    if h.wrapping_sub(r.tail.load(Acquire)) >= n {
        return false;
    }
    let slot = &r.slots[h % n];
    slot[0].store(at as u64, Relaxed);
    slot[1].store(info, Relaxed);
    r.head.store(h.wrapping_add(1), Release);
    true
}

thread_local! {
    /// The block the thread was given last, `[start, end)`, and the drain's
    /// number ([`DRAIN_NO`]) when it was told.
    static LAST: std::cell::Cell<(usize, usize, u64)> = const { std::cell::Cell::new((0, 0, 0)) };
}

/// `[at, at + len)` was written (`now`: or is, at once) or given to be filled
/// (an allocation): its exempt parts are told.
///
/// A write told at once that lies inside the block the thread was given last
/// is not pushed while that block is still published for long enough. The
/// block was told at drain number `d` or later, so it is published by drains
/// up to number `d + hold() - 1` at least (a re-asking's drain adds a number
/// and holds what it publishes). The write, told at number `now`, needs
/// drains up to `now + 2`: this one's next, and one more. So it is left out
/// while `now + 3 <= d + hold()`. That is the usual copy of an upload helper
/// into the block it has just allocated.
#[inline]
fn told(at: usize, len: usize, now: bool) {
    told_src(at, len, if now { AT_WRITE } else { ALLOC }, wide::SRC_OTHER);
}

/// [`told`] of a `kind` ([`ALLOC`], [`AT_WRITE`] or [`AFTER`]) by producer
/// `src`: the parts of `[at, at + len)` in exempt memory, and
/// (`VICTORY_LEDGER_WIDE`) in D and E (the tracked ranges in verify, the
/// exempt ones with `1`). A wide part that finds the ring full goes to a bitmap
/// of D and E of its own; one that misses that too is lost (counted).
#[inline]
fn told_src(at: usize, len: usize, kind: u64, src: u64) {
    if len == 0 {
        return;
    }
    // (Engineer T, `VICTORY_TEX_TOLD`) Textures are told of every hooked writer of the title's (after its bytes, or
    // before them: an allocation or a tell at the write).
    crate::textold::told(at, len, if kind == AFTER { crate::textold::S_HOOK } else { crate::textold::S_BEFORE });
    let end = at.saturating_add(len);
    // (Round 28A, `VICTORY_TOLD_CACHED`) The title's hooked writers in its cached GPU memory: an allocation held as the
    // ring's are, a tell at the write a drain more, one after its bytes once.
    wide::cached_hooked(at, len, if kind == ALLOC { (hold().min(64) - 1) as u8 } else { u8::from(kind == AT_WRITE) });
    // (Round 13) A copy is told after its bytes now (`AFTER`): one inside the block is left out as before.
    if kind == AT_WRITE || kind == AFTER {
        let (a, b, d) = LAST.with(std::cell::Cell::get);
        let hold = hold() as u64;
        if a <= at && end <= b && hold >= 3 && DRAIN_NO.load(Relaxed) + 3 <= d + hold {
            n(N_DEDUPED).fetch_add(1, Relaxed);
            // (U2, `VICTORY_DE_AFTER=verify`) Pushed for its check alone: with `1` it would be published.
            if deafter::verifying() {
                deafter::covered(at, len, kind, src);
            }
            return;
        }
        // (Round 30, `VICTORY_LEDGER_SUBMIT_TELL=1`) Inside the block the thread was given last, still in its window:
        // that block is told at its list's submission, after this copy (made on this thread before its `Close`).
        if submit::inside_last(at, end) {
            n(N_DEDUPED).fetch_add(1, Relaxed);
            return;
        }
    }
    let drain_no = DRAIN_NO.load(Relaxed);
    let mut told_any = false;
    each_exempt(at, len, |a, b| {
        told_any = true;
        if !push(a, (b - a).min(u32::MAX as usize) as u64 | kind) {
            spill(a, b);
        }
    });
    let mut wide_any = false;
    if wide::telling() {
        wide::each_told(at, len, |a, b| {
            wide_any = true;
            if push(a, (b - a).min(u32::MAX as usize) as u64 | kind | src << SRC_SHIFT) || wide::spill(a, b) {
                told_any = true;
            } else {
                n(N_WIDE_LOST).fetch_add(1, Relaxed);
            }
        });
    }
    // (Round 28A) Ring entry 0's one copy is an allocation of its own (0x140f83c30, stored at 0x140cc826a): it lies in
    // the streaming CPU view (0x143400000+3 MiB in the runs), apart from C, D and E, so the ring stub's tells of its 49
    // allocation sites ended here unheard. A hooked title tell that met nothing above goes to the told views (their
    // journal while they are told, their stamps in their verify): an allocation as a block handed out (held `hold()`
    // drains), one told at the write a drain more, one told after its bytes once.
    if !told_any && !wide_any {
        told::hooked_elsewhere(at, len, kind == ALLOC, kind == AT_WRITE);
    }
    // (Round 13, review 6) The thread's last block only if some of it was told (pushed or spilled): a block
    // given before its memory was registered (or wholly outside it) was not, and a copy into it is not left out.
    if kind == ALLOC && told_any {
        LAST.with(|l| l.set((at, end, drain_no)));
    }
}

/// The title wrote `[at, at + len)`, or is writing it now on this thread.
/// Ranges outside exempt memory cost a compare or two.
pub fn title_wrote(at: usize, len: usize) {
    told(at, len, true);
}

/// For machine code (the Windows x64 way): our stubs at the title's allocator
/// entries ([`install`]). `[at, at + len)` is a block just given out, which the
/// title fills from now on: held [`hold`] drains.
pub extern "system" fn victory_ledger_wrote(at: usize, len: usize) {
    // (Nothing unwinds into the title's frames.)
    // (Round 30, `VICTORY_LEDGER_SUBMIT_TELL`) With `1` a pool block goes into its thread's window and is told at its
    // list's submission, not now; in `verify` both; else (and where it cannot be tied to a list) as before.
    let _ = std::panic::catch_unwind(|| match submit::allocated(at, len) {
        submit::Took::Yes => {}
        submit::Took::No | submit::Took::Beside => {
            submit::alloc_told();
            told(at, len, false);
        }
    });
}

/// For machine code: our stubs at the title's `memcpy`, `memmove` and `memset`
/// imports, after the call (round 13, review 5: the stub calls the function
/// through and tells its destination when the bytes are in). Told after the
/// write: published once (it was told before the copy until round 12, and a
/// copy preempted for longer than its two drains' hold could stay stale).
pub extern "system" fn victory_ledger_copied(at: usize, len: usize) {
    let _ = std::panic::catch_unwind(|| told_src(at, len, AFTER, wide::SRC_COPY));
}

/// (Round 31, `VICTORY_TOLD_FFX=1`) For machine code: our stubs at the FidelityFX DLL's `memcpy`, `memmove` and
/// `memset` imports, after the call: `[at, at + len)` written by the DLL ([`ffx::told`]).
pub extern "system" fn victory_ledger_ffx_copied(at: usize, len: usize) {
    let _ = std::panic::catch_unwind(|| ffx::told(at, len));
}

/// (`VICTORY_LEDGER_WIDE`) For machine code: the game's flush helper's stub,
/// `[at, at + len)` written back by the game after it filled it: told once.
pub extern "system" fn victory_ledger_flushed(at: usize, len: usize) {
    let _ = std::panic::catch_unwind(|| told_src(at, len, AFTER, wide::SRC_FLUSH));
}

/// (`VICTORY_LEDGER_WIDE`) For machine code: the list writer's stub, it
/// appended to `obj`'s array from index `old` on (`obj` 0: it wrote nothing).
pub extern "system" fn victory_ledger_list(obj: usize, old: u32) {
    let _ = std::panic::catch_unwind(|| wide::list(obj, old));
}

/// (`VICTORY_LEDGER_WIDE`) For machine code: the ring wrappers' stub, the ring
/// core gave `[at, at + size)` of entry `entry` to the allocation site that
/// returns to `site` (left out for the sites whose memory the GPU writes).
pub extern "system" fn victory_ledger_ring(at: usize, size: usize, site: usize, entry: u32) {
    let _ = std::panic::catch_unwind(|| wide::ring(at, size, site, entry));
}

/// (`VICTORY_LEDGER_WIDE`) For machine code: the D index table builder's
/// stub, it returned `index`.
pub extern "system" fn victory_ledger_index(index: u32) {
    let _ = std::panic::catch_unwind(|| wide::index(index));
}

/// (Round 17, `VICTORY_LEDGER_WIDE`) For machine code: the slab block pool's slot stub, the pop returned `at`
/// to the filler 0x143747670 (which stores into it next).
pub extern "system" fn victory_ledger_slot(at: usize) {
    let _ = std::panic::catch_unwind(|| wide::slot(at));
}

/// (Round 19, `VICTORY_LEDGER_WIDE`) For machine code: block pool A's slot stub, the generic pop returned `at` to
/// the filler 0x14374b700 (which stores 16 records into it next).
pub extern "system" fn victory_ledger_slot_a(at: usize) {
    let _ = std::panic::catch_unwind(|| wide::slot_a(at));
}

/// (Round 17b, wc) For machine code: the palette filler's first memcpy (0x14429aa85) copied `len` bytes to `dst`;
/// `rdi` and `r12` are the filler's own, from which its second memcpy (0x14429aabc) takes its place and length.
pub extern "system" fn victory_ledger_palette(dst: usize, len: usize, rdi: usize, r12: usize) {
    let _ = std::panic::catch_unwind(|| told::palette_copied(dst, len, rdi, r12));
}

/// (Round 17b) The palette filler 0x144299dd0's two copies into the wc palette pool, by its bytes from
/// 0x14429aa5c (unique): the first `call` (+0x29) and the second (+0x60) must go to the same import thunk
/// (`jmp [rip+x]`, memcpy's). Only the first call's operand lies inside one aligned 16-byte chunk; the second's
/// is told from the first's registers, before its bytes. (call site, thunk.)
fn palette_call() -> Option<(usize, usize)> {
    let hits = crate::pooltable::find_all(&[
        "48 8B 83 50 01 00 00 8B 70 0C 48 C1 E6 04 48 03 B3 58 01 00 00 48 83 EC 20 48 8B 93 80 00 00 00 48 89 F1 4D 89 F0 C5 F8 77 E8 ?? ?? ?? ?? 48 83 C4 20 49 8B 84 24 B0 01 00 00 48 85 C0 74 2A 44 8B 80 DC 00 00 00 48 8B 90 E0 00 00 00 83 C7 07 81 E7 F8 FF 00 00 48 01 FE 48 83 EC 20 48 89 F1 E8",
    ]);
    let [at] = hits[0][..] else {
        tracing::warn!(hits = hits[0].len(), "told: the palette filler's copies not found once by their bytes: not hooked (round 17b)");
        return None;
    };
    let (first, second) = (at + 0x29, at + 0x60);
    let (t1, t2) = (crate::pooltable::rip(first, 1, 5), crate::pooltable::rip(second, 1, 5));
    // SAFETY: the title's code, the call's target.
    let thunk = unsafe { (t1 as *const [u8; 2]).read() };
    (t1 == t2 && thunk == [0xff, 0x25]).then_some((first, t1))
}

/// (Round 17b) The palette filler's first memcpy goes here: called as memcpy (`rcx` dst, `rdx` src, `r8` len), it
/// keeps dst and len, calls the thunk with all as they were, then tells `palette(dst, len, rdi, r12)` (the
/// filler's own non-volatile registers, unchanged by any callee) and returns memcpy's `rax`.
fn palette_stub(at: usize) -> Vec<u8> {
    // stub-bytes-begin: palette
    let mut code: Vec<u8> = vec![
        0x48, 0x83, 0xec, 0x38, // 00 sub rsp, 0x38
        0x48, 0x89, 0x4c, 0x24, 0x20, // 04 mov [rsp+0x20], rcx
        0x4c, 0x89, 0x44, 0x24, 0x28, // 09 mov [rsp+0x28], r8
        0xff, 0x15, 0, 0, 0, 0, // 0e call [rip+memcpy thunk]
        0x48, 0x89, 0x44, 0x24, 0x30, // 14 mov [rsp+0x30], rax
        0x48, 0x8b, 0x4c, 0x24, 0x20, // 19 mov rcx, [rsp+0x20]
        0x48, 0x8b, 0x54, 0x24, 0x28, // 1e mov rdx, [rsp+0x28]
        0x49, 0x89, 0xf8, // 23 mov r8, rdi
        0x4d, 0x89, 0xe1, // 26 mov r9, r12
        0xff, 0x15, 0, 0, 0, 0, // 29 call [rip+palette]
        0x48, 0x8b, 0x44, 0x24, 0x30, // 2f mov rax, [rsp+0x30]
        0x48, 0x83, 0xc4, 0x38, // 34 add rsp, 0x38
        0xc3, // 38 ret
    ];
    // stub-bytes-end
    for (disp, next, w) in [(0x10usize, 0x14usize, W_PAL_FN), (0x2b, 0x2f, W_PAL_TOLD)] {
        let d = (crate::pooltable::STUB_PAGE + 8 * w) as i64 - (at + next) as i64;
        code[disp..disp + 4].copy_from_slice(&(d as i32).to_le_bytes());
    }
    code
}

/// [`palette_stub`]'s unwind information: `UWOP_ALLOC_SMALL` of 0x38 at 4.
const PALETTE_UNWIND: [u8; 8] = [0x01, 0x04, 0x01, 0x00, 0x04, 0x02 | ((0x38 - 8) / 8) << 4, 0x00, 0x00];

/// One of our own writers wrote, or is about to write, `[at, at + len)`
/// (`crate::pagekinds::ours`). Told at once, for the refreshes still to come in
/// this submission (a title's buffer copy done at submission, a landing), and
/// once more at the next drain.
pub(crate) fn ours(at: usize, len: usize) {
    // (Round 9, `VICTORY_TOLD_*`, `VICTORY_ASK_CENSUS`) Marked in the told classes' parts.
    told::tell(at, len, told::SRC_OURS);
    // (Round 18b) The discovery line's "our own writers wrote": what the kernel finds of ours, by class.
    if len != 0 {
        wide::count_where(wide::W_OURS, at, (at.saturating_add(len).div_ceil(4096) - at / 4096) as u64);
        // (Round 26, `VICTORY_TOLD_CACHED=verify`) Stamped in the title's cached GPU memory.
        wide::cached_ours(at, len);
    }
    if len == 0 || count() == 0 {
        return;
    }
    let mut runs = Vec::new();
    each_exempt(at, len, |a, b| runs.push((a, b)));
    // (`VICTORY_LEDGER_WIDE=1`, on) And D's and E's, in their own segments.
    let mut wide_runs = Vec::new();
    if wide::on() {
        wide::each_exempt(at, len, |a, b| wide_runs.push((a, b)));
    }
    if runs.is_empty() && wide_runs.is_empty() {
        return;
    }
    told(at, len, true);
    if !wide_runs.is_empty() {
        wide::publish_ours(wide_runs);
    }
    if runs.is_empty() {
        return;
    }
    n(N_OURS).fetch_add(1, Relaxed);
    normalize(&mut runs);
    let mut store = STORE.write().unwrap_or_else(|e| e.into_inner());
    publish(&mut store, runs);
}

// ---- The spill bitmap, over the first exempt range: a bit per 4 KiB part.

static SPILL: AtomicPtr<AtomicU64> = AtomicPtr::new(std::ptr::null_mut());
static SPILL_WORDS: AtomicUsize = AtomicUsize::new(0);
static SPILL_BASE: AtomicUsize = AtomicUsize::new(0);
static SPILL_END: AtomicUsize = AtomicUsize::new(0);
/// A range told with no ring and no bitmap to take it: every view begins anew.
static OVERFLOW: AtomicBool = AtomicBool::new(false);

fn spill_over(a: usize, b: usize) {
    let words = ((b - a) / PART).div_ceil(64);
    let bits: Box<[AtomicU64]> = (0..words).map(|_| AtomicU64::new(0)).collect();
    SPILL_BASE.store(a, Relaxed);
    SPILL_END.store(b, Relaxed);
    SPILL_WORDS.store(words, Relaxed);
    SPILL.store(Box::leak(bits).as_mut_ptr(), Release);
}

fn spill_bits() -> Option<(&'static [AtomicU64], usize, usize)> {
    let p = SPILL.load(Acquire);
    // SAFETY: null, or the leaked bits of `spill_over`, `SPILL_WORDS` long (stored before).
    (!p.is_null()).then(|| (unsafe { std::slice::from_raw_parts(p.cast_const(), SPILL_WORDS.load(Relaxed)) }, SPILL_BASE.load(Relaxed), SPILL_END.load(Relaxed)))
}

fn spill(a: usize, b: usize) {
    n(N_SPILLED).fetch_add(1, Relaxed);
    match spill_bits() {
        Some((bits, base, end)) if base <= a && b <= end => {
            // (Round 13, review 14) Release: an after-the-write tell's bytes are seen by the drain's AcqRel swap.
            for part in (a - base) / PART..=(b - 1 - base) / PART {
                bits[part / 64].fetch_or(1 << (part % 64), Release);
            }
        }
        _ => OVERFLOW.store(true, Release),
    }
}

// ---- Segments.

/// The segments kept, oldest first: each the byte ranges of a drain (or of
/// one write of ours), sorted, apart.
struct Store {
    /// The number of `segs[0]`.
    first: u64,
    segs: VecDeque<Arc<[(usize, usize)]>>,
    /// For each segment: the drain it was published by ([`DRAIN_NO`]; a write
    /// of ours, the last drain before it).
    drains: VecDeque<u64>,
}

impl Store {
    fn get(&self, seq: u64) -> Option<&Arc<[(usize, usize)]>> {
        seq.checked_sub(self.first).and_then(|i| self.segs.get(i as usize))
    }

    fn drain_of(&self, seq: u64) -> u64 {
        seq.checked_sub(self.first).and_then(|i| self.drains.get(i as usize)).copied().unwrap_or(0)
    }
}

const KEEP: usize = 1024;
static STORE: RwLock<Store> = RwLock::new(Store { first: 1, segs: VecDeque::new(), drains: VecDeque::new() });
/// Drains so far (submissions' and re-askings').
static DRAIN_NO: AtomicU64 = AtomicU64::new(0);
/// The number of the last segment published (0: none).
static SEQ: AtomicU64 = AtomicU64::new(0);
/// Views of an older number begin anew: the ledger began, or something told
/// had nowhere to go.
static EPOCH: AtomicU64 = AtomicU64::new(1);

/// `runs` (sorted and apart) as the next segment; its number. The caller holds
/// the store.
fn publish(store: &mut Store, runs: Vec<(usize, usize)>) -> u64 {
    let seq = store.first + store.segs.len() as u64;
    // (Round 13) Its blocks' numbers before its own.
    published(B_POOL, &runs, seq);
    let runs: Arc<[(usize, usize)]> = runs.into();
    store.segs.push_back(runs.clone());
    store.drains.push_back(DRAIN_NO.load(Relaxed));
    while store.segs.len() > KEEP {
        store.segs.pop_front();
        store.drains.pop_front();
        store.first += 1;
    }
    SEQ.store(seq, Release);
    verify_told(seq, &runs);
    seq
}

/// Sorted, overlapping and touching ranges joined.
fn normalize(runs: &mut Vec<(usize, usize)>) {
    runs.retain(|r| r.0 < r.1);
    runs.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(runs.len());
    for &(a, b) in runs.iter() {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    *runs = out;
}

fn contains(runs: &[(usize, usize)], at: usize) -> bool {
    let i = runs.partition_point(|r| r.1 <= at);
    i < runs.len() && runs[i].0 <= at
}

fn meets(runs: &[(usize, usize)], from: usize, to: usize) -> bool {
    let i = runs.partition_point(|r| r.1 <= from);
    i < runs.len() && runs[i].0 < to
}

/// The parts of sorted, apart `runs` inside `[from, to)`, taken out of them.
fn cut(runs: &mut Vec<(usize, usize)>, from: usize, to: usize) -> Vec<(usize, usize)> {
    let i = runs.partition_point(|r| r.1 <= from);
    let mut j = i;
    let (mut out, mut keep) = (Vec::new(), Vec::new());
    while j < runs.len() && runs[j].0 < to {
        let (a, b) = runs[j];
        if a < from {
            keep.push((a, from));
        }
        out.push((a.max(from), b.min(to)));
        if b > to {
            keep.push((to, b));
        }
        j += 1;
    }
    if i < j {
        runs.splice(i..j, keep);
    }
    out
}

// ---- (Round 13, reviews 2 and 9) Per 64 KiB block of the pool's first exempt
// range ([`B_POOL`]) and of exempt D and E ([`B_WIDE`]): the number of the last
// segment of its store that told any of it, and the asking number
// (`crate::watch`'s) of the last publication of a tell of it while it was
// exempt.
//
// - The segment numbers let a view that fell behind the segments kept take
//   only the blocks told since it last looked ([`behind`]), not all of its span.
// - The asking numbers answer `crate::watch::writes` for exempt memory: the
//   journal notes none of it, and callers other than the copies' refreshes
//   (the by-address pages, textures, the descriptor heap's tracker) took a
//   frozen answer until round 13. They are given under the journal's lock, so
//   that an asking either sees a number or was answered before it was drawn.

const B_POOL: usize = 0;
const B_WIDE: usize = 1;

struct Blocks {
    base: usize,
    end: usize,
    seq: Box<[AtomicU64]>,
    asking: Box<[AtomicU64]>,
}

static BLOCKS: [OnceLock<Blocks>; 2] = [const { OnceLock::new() }; 2];
/// Blocks published since their asking numbers were last given (`(k, block)`), and whether any are.
static TO_STAMP: Mutex<Vec<(u8, u32)>> = Mutex::new(Vec::new());
static TO_STAMP_ANY: AtomicBool = AtomicBool::new(false);
/// Callers of `crate::watch::writes` over exempt memory, logged once each.
static ASKED_BY: Mutex<Vec<&'static std::panic::Location<'static>>> = Mutex::new(Vec::new());

/// The blocks of kind `k` over `[a, b)` (64 KiB lines).
pub(super) fn blocks_over(k: usize, a: usize, b: usize) {
    if a < b {
        let n = (b - a) / BLOCK;
        let zeros = || -> Box<[AtomicU64]> { (0..n).map(|_| AtomicU64::new(0)).collect() };
        let _ = BLOCKS[k].set(Blocks { base: a, end: b, seq: zeros(), asking: zeros() });
    }
}

/// Of sorted `runs`, each block of kind `k` they touch, once.
fn each_block(k: usize, runs: &[(usize, usize)], mut f: impl FnMut(&Blocks, usize)) {
    let Some(bl) = BLOCKS[k].get() else {
        return;
    };
    let mut last = usize::MAX;
    for &(a, b) in runs {
        let (a, b) = (a.max(bl.base), b.min(bl.end));
        if a >= b {
            continue;
        }
        for i in (a - bl.base) / BLOCK..=(b - 1 - bl.base) / BLOCK {
            if i != last {
                f(bl, i);
                last = i;
            }
        }
    }
}

/// (The store's writer, before the segment's number is) Segment `seq` of kind `k` told `runs`. Those of
/// its blocks that are exempt now get an asking number at the next stamping ([`stamp`]).
pub(super) fn published(k: usize, runs: &[(usize, usize)], seq: u64) {
    let exempt_now = if k == B_POOL { on() } else { wide::on() };
    let mut to: Vec<(u8, u32)> = Vec::new();
    each_block(k, runs, |bl, i| {
        bl.seq[i].fetch_max(seq, Release);
        if exempt_now {
            to.push((k as u8, i as u32));
        }
    });
    if !to.is_empty() {
        TO_STAMP.lock().unwrap_or_else(|e| e.into_inner()).extend(to);
        TO_STAMP_ANY.store(true, Release);
    }
}

/// (`k`'s mode turned on, or its views began anew) Every block of kind `k` counts as written at the next stamping.
fn stamp_all(k: usize) {
    if let Some(bl) = BLOCKS[k].get() {
        TO_STAMP.lock().unwrap_or_else(|e| e.into_inner()).extend((0..bl.seq.len()).map(|i| (k as u8, i as u32)));
        TO_STAMP_ANY.store(true, Release);
    }
}

/// Whether blocks wait for their asking numbers (`crate::watch` then stamps them, under its journal's lock).
#[inline]
pub(crate) fn to_stamp() -> bool {
    TO_STAMP_ANY.load(Acquire)
}

/// (`crate::watch`, under its journal's write lock) The blocks published since the last stamping, at asking
/// number `now`.
pub(crate) fn stamp(now: u64) {
    TO_STAMP_ANY.store(false, Release);
    let to = std::mem::take(&mut *TO_STAMP.lock().unwrap_or_else(|e| e.into_inner()));
    for (k, i) in to {
        if let Some(bl) = BLOCKS[k as usize].get() {
            bl.asking[i as usize].fetch_max(now, Release);
        }
    }
}

/// The block of kind `k` and its index holding `at`, if it is exempt now.
#[inline]
fn stamped_block(at: usize) -> Option<(&'static Blocks, usize)> {
    let pool = on() && exempt_any(at, at + 1);
    let k = if pool {
        B_POOL
    } else if on() && wide::on() && wide::exempt_contains(at) {
        B_WIDE
    } else {
        return None;
    };
    let bl = BLOCKS[k].get()?;
    (bl.base..bl.end).contains(&at).then(|| (bl, (at - bl.base) / BLOCK))
}

/// (`crate::watch`, its journal held) The asking number of 64 KiB page `page`'s last tell, if it is exempt
/// memory the ledger stamps (the pool's, D's and E's while exempt).
#[inline]
pub(crate) fn stamp_of(page: usize) -> Option<u64> {
    if !on() {
        return None;
    }
    stamped_block(page.wrapping_mul(BLOCK)).map(|(bl, i)| bl.asking[i].load(Acquire))
}

/// (`crate::watch::writes`, its journal held) `pages` (page, asking; in order: the journal's answer for a range)
/// with the stamped exempt pages of `[first, last)` told after asking `since` put in, each at the newer of the
/// two.
pub(crate) fn stamped(first: usize, last: usize, since: u64, pages: &mut Vec<(usize, u64)>) {
    if !on() {
        return;
    }
    let mut add: Vec<(usize, u64)> = Vec::new();
    for page in first..last {
        if let Some(s) = stamp_of(page)
            && s > since
        {
            add.push((page, s));
        }
    }
    if add.is_empty() {
        return;
    }
    let mut out: Vec<(usize, u64)> = Vec::with_capacity(pages.len() + add.len());
    let (mut i, mut j) = (0, 0);
    while i < pages.len() || j < add.len() {
        if j >= add.len() || i < pages.len() && pages[i].0 < add[j].0 {
            out.push(pages[i]);
            i += 1;
        } else if i >= pages.len() || add[j].0 < pages[i].0 {
            out.push(add[j]);
            j += 1;
        } else {
            out.push((pages[i].0, pages[i].1.max(add[j].1)));
            i += 1;
            j += 1;
        }
    }
    *pages = out;
}

/// (`crate::watch::writes`) Whether `[start, end)` meets memory [`stamped`] answers.
#[inline]
pub(crate) fn stamped_meets(start: usize, end: usize) -> bool {
    on() && (exempt_any(start, end) || wide::on() && wide::exempt_meets(start, end))
}

/// (`crate::watch::writes`) A caller other than the copies' refreshes asked about exempt memory: logged once
/// per place.
pub(crate) fn asked_by(at: &'static std::panic::Location<'static>) {
    let mut seen = ASKED_BY.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() < 64 && !seen.iter().any(|l| l.file() == at.file() && l.line() == at.line()) {
        seen.push(at);
        tracing::info!(
            caller = %at,
            "ledger: a caller of watch::writes asked about exempt memory: answered from the ledger's tells (round 13, review 2)"
        );
    }
}

/// A view of kind `k` that fell behind the segments kept: the blocks of its span (exempt parts, `each`) told by
/// a segment newer than `seen` go into `whole`.
fn behind(k: usize, st: &mut ViewState, span: (usize, usize), each: &dyn Fn(usize, usize, &mut dyn FnMut(usize, usize))) -> bool {
    let Some(bl) = BLOCKS[k].get() else {
        return false;
    };
    let (a, b) = (span.0.max(bl.base), span.1.min(bl.end));
    let mut add: Vec<(usize, usize)> = Vec::new();
    if a < b {
        for i in (a - bl.base) / BLOCK..=(b - 1 - bl.base) / BLOCK {
            if bl.seq[i].load(Acquire) > st.seen {
                let (x, y) = ((bl.base + i * BLOCK).max(a), (bl.base + (i + 1) * BLOCK).min(b));
                each(x, y - x, &mut |p, q| add.push((p, q)));
            }
        }
    }
    // A span that reaches past the blocks (it cannot: they cover the exempt ranges) is taken whole there.
    if span.0 < bl.base || span.1 > bl.end {
        let mut out = Vec::new();
        each(span.0, span.1.saturating_sub(span.0), &mut |p, q| {
            if p < bl.base || q > bl.end {
                out.push((p, q));
            }
        });
        if !out.is_empty() {
            return false;
        }
    }
    add.sort_unstable();
    st.whole = merged(&st.whole, &add, 0);
    true
}

// ---- (Round 13, review 5) The net: a rolling slice of exempt memory compared,
// at each submission's drain while the pool's mode is `1`, with every buffer
// copy's CPU side over it (`crate::shadow::net_compare`). A difference where
// the copy has nothing told to take is a candidate; looked at again
// [`NET_AFTER`] drains later (a tell under way, or a page trailer the drain
// reads every fourth drain, has come in by then), one that still differs with
// nothing to take is a find: counted, sampled, and told (after its bytes,
// published once), so every copy takes it. A write nobody told is then stale on
// the card for as long as the net takes to come round to it, not for good.
// `VICTORY_LEDGER_NET_KB=<KiB a frame>` (default 1024, spread over the drains;
// 0: none).

/// Drains before a candidate is looked at again.
const NET_AFTER: u64 = 6;
/// Candidates kept at most.
const NET_MOST: usize = 4096;

#[derive(Default)]
struct NetState {
    /// The next address to look at, in the list of exempt ranges.
    at: usize,
    /// (drain found, copy id, start, end).
    candidates: Vec<(u64, u64, usize, usize)>,
    /// Since the last line: drains, bytes compared, copies looked at, ns, candidates, candidates gone (told
    /// meanwhile or the same again), finds and their bytes by class, candidates dropped (too many).
    drains: u64,
    bytes: u64,
    copies: u64,
    ns: u64,
    candidates_n: u64,
    gone: u64,
    finds: [u64; NET_CLASSES],
    find_bytes: [u64; NET_CLASSES],
    dropped: u64,
    samples: Vec<String>,
    frames_from: u64,
    /// (Round 14) The longest drain's net, ns.
    longest_ns: u64,
    /// (Round 17) Of `ns`, the candidates looked at again.
    due_ns: u64,
    /// (Round 19) Samples of real (not bookkeeping) finds since the line; the bytes buffers of the slot-by-slot cut.
    samples_real: u64,
    title: Vec<u8>,
    held: Vec<u8>,
}

const NET_CLASSES: usize = 9;
/// (Round 17) "slabs (free links)" is split by the slot's own in-use byte: a freed slot's link is the title's
/// bookkeeping, a live slot's difference a real untold write; and an 8-byte free-list link of a block pool
/// (0x144ea5b80) outside the slab pools, by its shape, apart from D and E.
/// (Round 19) A find in the slabs is cut at its slots to the bytes that differ in each and judged slot by slot (round
/// 17b judged the whole run, joined across 64 bytes: freed slots' links with a live slot between them that did not
/// differ read "a live slot"); a block pool's slot (A, B, the slab block pool) apart, by its free link's shape; and
/// what lies in no known pool (round 17b gave it to the pool below it and read that pool's map past its end).
const NET_CLASS: [&str; NET_CLASSES] = [
    "pool, a page's trailer",
    "pool, the rest",
    "D",
    "E",
    "slabs, a freed slot (its free link: bookkeeping)",
    "slabs, a live slot (untold: real)",
    "D/E, a block pool's free-list link (8 bytes, by its shape: bookkeeping)",
    "slabs, a block pool's slot (untold: real)",
    "slabs, in no known pool (untold: real)",
];

static NET_STATE: Mutex<Option<NetState>> = Mutex::new(None);

/// (Round 14) Bytes the net compared, for the discovery-left line (swapped there).
pub(super) static NET_BYTES_ALL: AtomicU64 = AtomicU64::new(0);

fn net_kb() -> usize {
    static KB: OnceLock<usize> = OnceLock::new();
    *KB.get_or_init(|| std::env::var("VICTORY_LEDGER_NET_KB").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(1024))
}

/// The exempt ranges now, the pool's and (on) D's and E's, in order.
fn exempt_list() -> Vec<(usize, usize)> {
    let mut list: Vec<(usize, usize)> = (0..count()).map(range).collect();
    if wide::on() {
        if let Some((lo, hi)) = wide::bounds() {
            wide::each_exempt(lo, hi - lo, |a, b| list.push((a, b)));
        }
    }
    list.sort_unstable();
    list
}

/// (Round 17) Whether a difference at `[a, b)` of exempt memory is the title's own bookkeeping, dead to the GPU,
/// and which: a pool page's trailer; in a slab pool, bytes of a slot its in-use byte calls free (0x145244d50
/// writes the free link after clearing it), or the first qword of a block pool's slot (0x144ea5b80's link);
/// elsewhere in D and E, one aligned qword whose title value is 0 or an address in the graphics buffer (a free
/// link by its shape). `None`: GPU data (or not known to be dead).
pub(super) fn dead_bytes(a: usize, b: usize) -> Option<&'static str> {
    if exempt_any(a, b) {
        if let Some((base, n, size, _)) = crate::pooltable::pool()
            && size >= 0x18
            && a >= base
            && b <= base + n * size
        {
            let page_end = base + ((a - base) / size + 1) * size;
            if a >= page_end - 0x18 && b <= page_end {
                return Some("a pool page's trailer");
            }
        }
        return None;
    }
    let link_shape = |at: usize| {
        let mut v = [0u8; 8];
        crate::host::copy_mapped(v.as_mut_ptr(), at as *const u8, 8, false);
        let v = u64::from_le_bytes(v) as usize;
        let (lo, hi) = wide::bounds().unwrap_or((0, 0));
        let lo = if count() != 0 { range(0).0.min(lo) } else { lo };
        v == 0 || (lo..hi).contains(&v)
    };
    // (Round 17b) A run may span slots (differences are joined across 64 bytes: r17's stale samples were adjacent
    // freed slots' links, `elem·k + 1..4` bytes from a slot's start): dead if every slot it meets is free.
    if let Some((_, map, base, elem)) = wide::slab_pool(a) {
        if map == 0 {
            let slot = base + (a - base) / elem * elem;
            return (b <= slot + 8 && link_shape(slot)).then_some("a freed block's free-list link (0x144ea5b80)");
        }
        let first = base + (a - base) / elem * elem;
        let all_free = (first..b).step_by(elem).take(4096).all(|slot| wide::slab_used(map, base, elem, slot) == Some(false));
        return (all_free && b - first <= 4096 * elem).then_some("a freed slab slot (its free link, 0x145244d50)");
    }
    let q = a & !7;
    (wide::contains(a) && b <= q + 8 && link_shape(q)).then_some("a free-list link by its shape (8 bytes, 0x144ea5b80)")
}

/// The class of a find at `[a, b)`.
fn net_class(a: usize, b: usize) -> usize {
    if wide::region_of(a) == Some(2) {
        return if dead_bytes(a, b).is_some() { 4 } else { 5 };
    }
    if !exempt_any(a, b) && dead_bytes(a, b).is_some() {
        return 6;
    }
    if exempt_any(a, b) {
        if let Some((base, n, size, _)) = crate::pooltable::pool()
            && size >= 0x18
            && a >= base
            && b <= base + n * size
        {
            let page_end = base + ((a - base) / size + 1) * size;
            if a >= page_end - 0x18 && b <= page_end {
                return 0;
            }
        }
        return 1;
    }
    match wide::region_of(a) {
        Some(0) => 2,
        Some(2) => 4,
        _ => 3,
    }
}

/// (Each submission's drain, the pool's mode `1`) The candidates due, and the next slice.
fn net(drain: u64) {
    let kb = net_kb();
    if kb == 0 || !on() {
        return;
    }
    let began = std::time::Instant::now();
    let mut guard = NET_STATE.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(|| NetState { frames_from: crate::frame::current(), ..Default::default() });
    st.drains += 1;
    // The candidates due: still different with nothing to take is a find. (Round 17) Taken out in place: the
    // partition made two new vectors a drain.
    let mut due: Vec<(u64, u64, usize, usize)> = Vec::new();
    st.candidates.retain(|c| {
        let now = c.0 + NET_AFTER <= drain;
        if now {
            due.push(*c);
        }
        !now
    });
    let seq = SEQ.load(Acquire);
    let (mut title, mut held) = (std::mem::take(&mut st.title), std::mem::take(&mut st.held));
    for (_, id, a, b) in due {
        let (bytes, _, again) = crate::shadow::net_compare(a, b, Some(id), 64);
        st.bytes += bytes as u64;
        if again.is_empty() {
            st.gone += 1;
            continue;
        }
        for (_, p, q) in again {
            // (Round 19) In the slabs, slot by slot: (class, bytes, the pool's name) of each piece that differs.
            let mut pieces: Vec<(usize, usize, Option<String>)> = Vec::new();
            if wide::region_of(p) == Some(2) && crate::shadow::net_read(id, p, q, &mut title, &mut held) {
                for (x, y, used, pool) in wide::slab_cut(p, q, p, &title, &held) {
                    let class = match (used, &pool) {
                        (Some(false), _) => 4,
                        (Some(true), _) => 5,
                        (None, Some(_)) => {
                            if dead_bytes(x, y).is_some() {
                                6
                            } else {
                                7
                            }
                        }
                        (None, None) => 8,
                    };
                    pieces.push((class, y - x, pool));
                }
            }
            if pieces.is_empty() {
                pieces.push((net_class(p, q), q - p, None));
            }
            for (class, len, _) in &pieces {
                st.finds[*class] += 1;
                st.find_bytes[*class] += *len as u64;
            }
            // (Round 19) The samples show the real ones first: a find of a bookkeeping class only while there is room.
            let real = pieces.iter().find(|x| !matches!(x.0, 0 | 4 | 6));
            let shown = real.or(pieces.first()).cloned();
            if let Some((class, _, pool)) = shown
                && (st.samples.len() < 8 || real.is_some() && st.samples_real < 8)
            {
                let age = BLOCKS[B_POOL]
                    .get()
                    .filter(|bl| (bl.base..bl.end).contains(&p))
                    .map(|bl| seq.saturating_sub(bl.seq[(p - bl.base) / BLOCK].load(Acquire)));
                let text = format!(
                    "{p:#x}+{:#x} ({}{}, copy #{id}{}{})",
                    q - p,
                    NET_CLASS[class],
                    pool.map_or(String::new(), |n| format!(", {n}")),
                    age.map_or(String::new(), |k| format!(", its block last told {k} segments before")),
                    // (Round 16) The ring allocation holding it, with `VICTORY_LEDGER_ALLOC_SITES=1`.
                    wide::alloc_site(p).map_or(String::new(), |a| format!(", {a}"))
                );
                if real.is_some() {
                    st.samples_real += 1;
                    // A real one replaces a bookkeeping sample when the list is full.
                    if st.samples.len() >= 8 {
                        if let Some(i) = st.samples.iter().position(|t| t.contains("bookkeeping")) {
                            st.samples[i] = text;
                        }
                    } else {
                        st.samples.push(text);
                    }
                } else {
                    st.samples.push(text);
                }
            }
            // Told after its bytes: every copy takes it at the next drain.
            told_src(p, q - p, AFTER, wide::SRC_OTHER);
        }
    }
    (st.title, st.held) = (title, held);
    st.due_ns += began.elapsed().as_nanos() as u64;
    // The next slice: a sixteenth of a frame's budget a drain.
    let list = exempt_list();
    let total: usize = list.iter().map(|r| r.1 - r.0).sum();
    if total != 0 {
        let mut left = (kb << 10).div_ceil(16).max(4096);
        let mut at = st.at % total;
        while left > 0 {
            // `at` as an address in the list.
            let (mut off, mut piece) = (at, (0, 0));
            for &(a, b) in &list {
                if off < b - a {
                    piece = (a + off, b);
                    break;
                }
                off -= b - a;
            }
            let (a, b) = (piece.0, piece.1.min(piece.0 + left));
            if a >= b {
                break;
            }
            let (bytes, copies, found) = crate::shadow::net_compare(a, b, None, 256);
            st.bytes += bytes as u64;
            NET_BYTES_ALL.fetch_add(bytes as u64, Relaxed);
            st.copies += copies as u64;
            for (id, p, q) in found {
                st.candidates_n += 1;
                if st.candidates.len() < NET_MOST {
                    st.candidates.push((drain, id, p, q));
                } else {
                    st.dropped += 1;
                }
            }
            left -= b - a;
            at = (at + (b - a)) % total;
        }
        st.at = at;
    }
    let ns = began.elapsed().as_nanos() as u64;
    st.ns += ns;
    st.longest_ns = st.longest_ns.max(ns);
}

/// The net's line, every five seconds.
fn net_line() {
    let mut guard = NET_STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(st) = guard.as_mut() else {
        return;
    };
    if st.drains == 0 {
        return;
    }
    let frame = crate::frame::current();
    let f = frame.saturating_sub(st.frames_from).max(1) as f64;
    let total: u64 = st.finds.iter().sum();
    let by: Vec<String> = (0..NET_CLASSES)
        .filter(|&c| st.finds[c] != 0)
        .map(|c| format!("{} {} ({} B)", NET_CLASS[c], st.finds[c], st.find_bytes[c]))
        .collect();
    let (table, long) = crate::shadow::buffers_count();
    tracing::info!(
        "ledger net (VICTORY_LEDGER_NET_KB={} a frame; round 14: the copies found by a range of the buffer table, {} entries, \
         {} longer than 1 MiB, not a walk of it), last {:.0} frames: {:.2} MiB a frame of exempt memory \
         compared with {:.1} copies' CPU sides a drain, {:.3} ms a frame on the submitting thread ({:.1} us a drain, \
         longest {:.1} us; round 17: of it the candidates looked at again {:.1} us a drain, the compare buffers kept \
         per thread); {} candidates (title bytes \
         unlike the copy's with nothing told to take), {} gone when looked at again, {} dropped; finds {} (written, never \
         told, now told: 0 expected but in the classes the title's own bookkeeping writes): {}; first: {}",
        net_kb(),
        table,
        long,
        f,
        st.bytes as f64 / f / (1 << 20) as f64,
        st.copies as f64 / st.drains as f64,
        st.ns as f64 / 1e6 / f,
        st.ns as f64 / 1e3 / st.drains as f64,
        st.longest_ns as f64 / 1e3,
        st.due_ns as f64 / 1e3 / st.drains as f64,
        st.candidates_n,
        st.gone,
        st.dropped,
        total,
        if by.is_empty() { "none".to_string() } else { by.join(", ") },
        if st.samples.is_empty() { "none".to_string() } else { st.samples.join("; ") },
    );
    let (at, candidates) = (st.at, std::mem::take(&mut st.candidates));
    let (title, held) = (std::mem::take(&mut st.title), std::mem::take(&mut st.held));
    *st = NetState { at, candidates, frames_from: frame, title, held, ..Default::default() };
}

// ---- Views: a host copy's place in the segments.

/// A host copy's view of the ledger (`crate::shadow::Shadow`): the last
/// segment it read, and what of its span it has to take still. That is byte
/// ranges told since it took them, joined across gaps of up to [`READ_GAP`]
/// (what lies between is read and compared too), and what it never took (or
/// must take again). Every refresh of the copy asks whether its range is clean,
/// on every worker: under the read lock while the view is up to date. The write
/// lock brings it up to date (once a drain) and takes.
#[derive(Default)]
pub(crate) struct View {
    pool: RwLock<ViewState>,
    /// (`VICTORY_LEDGER_WIDE=1`) Of D and E, read from their own segments.
    wide: RwLock<ViewState>,
    /// (`VICTORY_LEDGER_WIDE=1`) The wide meter's window this copy was last counted in.
    window: AtomicU64,
}

#[derive(Default)]
struct ViewState {
    epoch: u64,
    seen: u64,
    whole: Vec<(usize, usize)>,
    told: Vec<(usize, usize)>,
}

/// Views with more ranges pending than this begin anew.
const PENDING_MOST: usize = 1 << 18;

/// Whether an exempt piece (one of [`split`]'s) is D's or E's.
#[inline]
pub(crate) fn wide_piece(at: usize) -> bool {
    wide::on() && wide::exempt_contains(at)
}

impl View {
    /// Of `[from, to)` (exempt memory inside the copy's `span`): what to take
    /// now, never taken (or to be taken again whole) and told, both taken out
    /// of the view.
    pub(crate) fn take(&self, from: usize, to: usize, span: (usize, usize)) -> (Vec<(usize, usize)>, Vec<(usize, usize)>) {
        let mut st = self.pool.write().unwrap_or_else(|e| e.into_inner());
        sync(&mut st, span);
        let whole = cut(&mut st.whole, from, to);
        let told = cut(&mut st.told, from, to);
        (whole, told)
    }

    /// (`VICTORY_LEDGER_WIDE=1`) [`View::take`] of an exempt piece of D or E
    /// ([`wide_piece`]); `pending` says what the old path owed the copy of a
    /// range, for a view that begins (`wide::sync`).
    pub(crate) fn take_wide(
        &self, from: usize, to: usize, span: (usize, usize), pending: &dyn Fn(usize, usize) -> Vec<(usize, usize)>,
    ) -> (Vec<(usize, usize)>, Vec<(usize, usize)>) {
        wide::take(&self.wide, from, to, span, pending)
    }

    /// Whether nothing of `[from, to)` is to be taken.
    pub(crate) fn clean(&self, from: usize, to: usize, span: (usize, usize)) -> bool {
        #[cfg(feature = "diagnostics")]
        let _timed = Drainer::timed();
        if wide_piece(from) {
            return wide::clean(&self.wide, from, to, span);
        }
        // (Round 13, review 7) Exempt A and B under a copy: never clean (the pool's view has nothing of them);
        // its refresh takes them the tracked way, and they are tracked again then.
        if told_piece(from) {
            return false;
        }
        let answer = |st: &ViewState| !meets(&st.whole, from, to) && !meets(&st.told, from, to);
        let clean = {
            let st = self.pool.read().unwrap_or_else(|e| e.into_inner());
            (st.epoch == EPOCH.load(Acquire) && st.seen >= SEQ.load(Acquire)).then(|| answer(&st))
        };
        let clean = clean.unwrap_or_else(|| {
            let mut st = self.pool.write().unwrap_or_else(|e| e.into_inner());
            sync(&mut st, span);
            answer(&st)
        });
        // (Counted with diagnostics only: thousands a frame, from every worker.)
        #[cfg(feature = "diagnostics")]
        if clean {
            n(N_CLEAN).fetch_add(1, Relaxed);
        }
        clean
    }
}

/// The view brought up to the last segment: a view of an older epoch, or one
/// that read before the oldest segment kept, takes all of its span's exempt
/// memory (its number set before the caller reads title memory). The new runs
/// are merged into those pending in one pass, both being in order.
fn sync(st: &mut ViewState, span: (usize, usize)) {
    let epoch = EPOCH.load(Acquire);
    let now = SEQ.load(Acquire);
    let anew = |st: &mut ViewState| {
        n(N_RESETS).fetch_add(1, Relaxed);
        st.epoch = epoch;
        st.seen = now;
        st.told.clear();
        st.whole.clear();
        each_exempt(span.0, span.1.saturating_sub(span.0), |a, b| st.whole.push((a, b)));
        st.whole.sort_unstable();
    };
    if st.epoch != epoch {
        return anew(st);
    }
    if st.seen >= now {
        return;
    }
    let store = STORE.read().unwrap_or_else(|e| e.into_inner());
    if st.seen + 1 < store.first {
        drop(store);
        // (Round 13, review 9) The blocks told since it last looked, not all of its span.
        if behind(B_POOL, st, span, &|at, len, f| each_exempt(at, len, |a, b| f(a, b))) {
            n(N_BEHIND).fetch_add(1, Relaxed);
            st.seen = now;
            return;
        }
        return anew(st);
    }
    n(N_PULLS).fetch_add(1, Relaxed);
    let mut add: Vec<(usize, usize)> = Vec::new();
    for seq in st.seen + 1..=now {
        let Some(runs) = store.get(seq) else {
            continue;
        };
        let i = runs.partition_point(|r| r.1 <= span.0);
        for &(a, b) in &runs[i..] {
            if a >= span.1 {
                break;
            }
            add.push((a.max(span.0), b.min(span.1)));
        }
    }
    drop(store);
    st.seen = now;
    if !add.is_empty() {
        // (One segment is in order already, and usually one is read.)
        add.sort_unstable();
        st.told = merged(&st.told, &add, READ_GAP);
    }
    if st.told.len() > PENDING_MOST {
        anew(st);
    }
}

/// Two lists of runs, each in order, as one in order, joined where less than
/// `gap` bytes lie between runs.
fn merged(a: &[(usize, usize)], b: &[(usize, usize)], gap: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        let next = if j >= b.len() || (i < a.len() && a[i].0 <= b[j].0) {
            i += 1;
            a[i - 1]
        } else {
            j += 1;
            b[j - 1]
        };
        match out.last_mut() {
            Some(last) if next.0 <= last.1 + gap => last.1 = last.1.max(next.1),
            _ => out.push(next),
        }
    }
    out
}

/// Bytes a copy took by the ledger in one refresh: whole (never taken, or
/// anew), told runs read, of them changed and gone in, the runs those went up
/// in, and the ns of it.
pub(crate) fn copied(whole: usize, read: usize, changed: usize, runs: usize, ns: u64) {
    n(N_TAKES).fetch_add(1, Relaxed);
    if whole != 0 {
        n(N_WHOLE_BYTES).fetch_add(whole as u64, Relaxed);
    }
    submit::copied(read);
    if read != 0 {
        n(N_TOLD_BYTES).fetch_add(read as u64, Relaxed);
        n(N_CHANGED_BYTES).fetch_add(changed as u64, Relaxed);
        n(N_SENT_RUNS).fetch_add(runs as u64, Relaxed);
    }
    n(N_COPY_NS).fetch_add(ns, Relaxed);
    #[cfg(feature = "diagnostics")]
    if Drainer::here() {
        n(N_SUBMIT_NS).fetch_add(ns, Relaxed);
        TOLD_COST[TC_COPIES].fetch_add(ns, Relaxed);
    }
}

/// (`VICTORY_LEDGER_WIDE=1`) [`copied`] of a refresh's exempt pieces of D and E.
pub(crate) fn copied_wide(whole: usize, read: usize, changed: usize, runs: usize, ns: u64) {
    #[cfg(feature = "diagnostics")]
    let here = Drainer::here();
    #[cfg(not(feature = "diagnostics"))]
    let here = false;
    #[cfg(feature = "diagnostics")]
    if here {
        TOLD_COST[TC_COPIES].fetch_add(ns, Relaxed);
    }
    wide::copied(whole, read, changed, runs, ns, here);
}

/// (`VICTORY_LEDGER_WIDE=1`) A refresh of a copy whose buffer is `span`
/// (`crate::shadow`), for the wide meter: where the copy lies against exempt
/// memory. Nothing unless `VICTORY_LEDGER_WIDE=1` and the pool's mode is `1`.
#[inline]
pub(crate) fn refreshed(view: &View, span: (usize, usize)) {
    if !on() || wide::asked() != ON {
        return;
    }
    let mut exempt: usize = (0..count()).map(range).map(|(a, b)| span.1.min(b).saturating_sub(span.0.max(a))).sum();
    if wide::on() {
        exempt += wide::exempt_bytes(span.0, span.1);
    }
    wide::refreshed(&view.window, span, exempt);
}

/// (Diagnostics) Time spent in ledger code by threads that drain (the
/// submitting thread), apart from the drain itself.
#[cfg(feature = "diagnostics")]
struct Drainer(Option<std::time::Instant>);

#[cfg(feature = "diagnostics")]
thread_local! {
    static DRAINS_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(feature = "diagnostics")]
impl Drainer {
    fn here() -> bool {
        DRAINS_HERE.with(std::cell::Cell::get)
    }

    fn timed() -> Drainer {
        Drainer(Drainer::here().then(std::time::Instant::now))
    }
}

#[cfg(feature = "diagnostics")]
impl Drop for Drainer {
    fn drop(&mut self) {
        if let Some(t) = self.0 {
            let ns = t.elapsed().as_nanos() as u64;
            n(N_SUBMIT_NS).fetch_add(ns, Relaxed);
            TOLD_COST[TC_COPIES].fetch_add(ns, Relaxed);
        }
    }
}

// ---- (Round 19) `told cost (round 19)`: the submitting thread's (the draining thread's) ms a frame in told code, by
// function group, every 5 s, so that a live run says what each change of round 19 bought.

/// `ledger::outside` with `told::fed_outside`'s cut (the old path's askings: what lies outside the told classes).
#[cfg(feature = "diagnostics")]
pub(crate) const TC_OUTSIDE: usize = 0;
/// `told::tick` (the told classes' feed into the journal, wc's askings of its told blocks, the nets).
#[cfg(feature = "diagnostics")]
pub(crate) const TC_TICK: usize = 1;
/// The drain's own rest (`drain_with` less the tick and the net: the rings, segments, the wide drain and publish).
#[cfg(feature = "diagnostics")]
pub(crate) const TC_DRAIN: usize = 2;
/// The ledger net (`net`).
#[cfg(feature = "diagnostics")]
pub(crate) const TC_NET: usize = 3;
/// The copies' told path on the submitting thread (`View::clean`, `update_exact`/`update_wide`, `take_told`).
#[cfg(feature = "diagnostics")]
pub(crate) const TC_COPIES: usize = 4;
/// `VICTORY_TOLD_CHECK`.
#[cfg(feature = "diagnostics")]
pub(crate) const TC_CHECK: usize = 5;
#[cfg(feature = "diagnostics")]
const TC_N: usize = 6;
#[cfg(feature = "diagnostics")]
const TC_NAMES: [&str; TC_N] = [
    "ledger::outside and told::fed_outside (the askings' cut-outs)",
    "told::tick and feed",
    "the drain's own rest (rings, segments, wide)",
    "the ledger net",
    "the copies' told path (View::clean, update_exact/update_wide, take_told)",
    "the told check",
];
#[cfg(feature = "diagnostics")]
static TOLD_COST: [AtomicU64; TC_N] = [const { AtomicU64::new(0) }; TC_N];
/// Calls of `ledger::outside` on the submitting thread since the line.
#[cfg(feature = "diagnostics")]
static TOLD_COST_CALLS: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "diagnostics")]
static TOLD_COST_FRAME: AtomicU64 = AtomicU64::new(0);

/// (Round 19) Times its scope into group `g` when on the draining (submitting) thread.
#[cfg(feature = "diagnostics")]
pub(crate) struct CostTimer(usize, Option<std::time::Instant>);

#[cfg(feature = "diagnostics")]
#[inline]
pub(crate) fn cost_timer(g: usize) -> CostTimer {
    let here = Drainer::here();
    if here && g == TC_OUTSIDE {
        TOLD_COST_CALLS.fetch_add(1, Relaxed);
    }
    CostTimer(g, here.then(std::time::Instant::now))
}

#[cfg(feature = "diagnostics")]
impl Drop for CostTimer {
    fn drop(&mut self) {
        if let Some(t) = self.1 {
            TOLD_COST[self.0].fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
        }
    }
}

/// (Round 19) Adds `ns` to group `g` (the caller knows it is on the submitting thread).
#[cfg(feature = "diagnostics")]
pub(crate) fn cost_add(g: usize, ns: u64) {
    TOLD_COST[g].fetch_add(ns, Relaxed);
}

/// The line, every 5 s with the ledger's lines.
#[cfg(feature = "diagnostics")]
fn told_cost_line() {
    let frame = crate::frame::current();
    let from = TOLD_COST_FRAME.swap(frame, Relaxed);
    let v: [u64; TC_N] = std::array::from_fn(|g| TOLD_COST[g].swap(0, Relaxed));
    let calls = TOLD_COST_CALLS.swap(0, Relaxed);
    if from == 0 || frame <= from {
        return;
    }
    let f = (frame - from) as f64;
    let ms = |ns: u64| ns as f64 / 1e6 / f;
    let groups: Vec<String> = (0..TC_N).map(|g| format!("{} {:.2}", TC_NAMES[g], ms(v[g]))).collect();
    let (checked, differ) = (FED_CHECKED[0].swap(0, Relaxed), FED_CHECKED[1].load(Relaxed));
    tracing::info!(
        "told cost (round 19), the submitting thread, ms a frame over {:.0} frames: {}; in all {:.2} (round 18c measured about 12 at 4-6k draws: outside 4.3-4.7, tick/feed 2.5-3.1, copies 1.9-3.3, the drain 1.9, nets 0.3-0.5); ledger::outside called {:.0} times a frame there, the journal-fed set built {} times (round 19: once per change, not per range){}",
        f,
        groups.join(", "),
        ms(v.iter().sum()),
        calls as f64 / f,
        told::fed_built(),
        if fed_check() { format!("; VICTORY_TOLD_FED_CHECK=1: {checked} answers compared with round 18c's walk, {differ} differed (0 expected)") } else { String::new() },
    );
}

/// Told runs of a refresh are read in spans joined across gaps of up to this
/// many bytes: one read and one compare each, not one per run. The drain and
/// the views join runs across the same gaps.
pub(crate) const READ_GAP: usize = 512;
/// What differs in them goes up in runs joined across gaps of up to this many
/// bytes (what lies between is the CPU side's, as the card has it).
pub(crate) const SEND_GAP: usize = 256;

/// Sorted, apart `runs` joined where less than `gap` bytes lie between them.
pub(crate) fn joined(runs: &[(usize, usize)], gap: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(runs.len());
    for &(a, b) in runs {
        match out.last_mut() {
            Some(last) if a <= last.1 + gap => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// `runs` sorted and joined where less than `gap` bytes lie between them.
fn join(runs: &mut Vec<(usize, usize)>, gap: usize) {
    runs.retain(|r| r.0 < r.1);
    runs.sort_unstable();
    let mut k = 0;
    for i in 0..runs.len() {
        let (a, b) = runs[i];
        if k > 0 && a <= runs[k - 1].1 + gap {
            runs[k - 1].1 = runs[k - 1].1.max(b);
        } else {
            runs[k] = (a, b);
            k += 1;
        }
    }
    runs.truncate(k);
}

// ---- The drain.

struct Drain {
    /// What earlier drains took (joined), each with the submissions' drains it
    /// is still to be published by: allocations `hold() - 1`, what was written
    /// at its telling 1.
    held: Vec<(Vec<(usize, usize)>, usize)>,
    /// The pool and each page's state when last looked at.
    pool: Option<(usize, usize, usize, usize)>,
    states: Vec<u64>,
    installed: bool,
    /// The last segment's number at the drain before.
    last: u64,
    since: std::time::Instant,
    /// The frame at the drain before: the frames between two drains count to
    /// the mode in force between them.
    frame: u64,
}

static DRAIN: Mutex<Option<Drain>> = Mutex::new(None);

/// Counters since the last lines, one set for each mode (0 off, 1 on, 2
/// verify), counted to the mode in force ([`n`]): with `VICTORY_AB` the lines
/// of one mode hold none of the other's.
const NC: usize = 27;
static N: [[AtomicU64; NC]; 3] = [const { [const { AtomicU64::new(0) }; NC] }; 3];
/// (`VICTORY_LEDGER_WIDE`) Wide parts lost to a full ring.
const N_WIDE_LOST: usize = 25;
/// Frames while each mode was in force, since the last lines.
static FRAMES: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// Counter `i` of the mode in force.
#[inline]
fn n(i: usize) -> &'static AtomicU64 {
    &N[(MODE.load(Relaxed) as usize).min(2)][i]
}

const N_DRAINS: usize = 0;
/// Entries taken from the rings.
const N_ENTRIES: usize = 1;
/// Runs and bytes of the segments published by drains.
const N_RUNS: usize = 2;
const N_BYTES: usize = 3;
const N_TRAILERS: usize = 4;
const N_OURS: usize = 5;
const N_SPILLED: usize = 6;
const N_OVERFLOWS: usize = 7;
const N_CLEAN: usize = 8;
const N_RESETS: usize = 9;
const N_WHOLE_BYTES: usize = 10;
const N_TOLD_BYTES: usize = 11;
/// Bytes the rings, the bitmap and the trailers gave a drain (before what is
/// held; a copy inside a block told with it counted twice).
const N_NEW_BYTES: usize = 12;
const N_DRAIN_NS: usize = 13;
/// Of the told runs copies took: bytes that differed from the copy and went in
/// (and up), the runs they went up in, the ns of it all.
const N_CHANGED_BYTES: usize = 14;
const N_SENT_RUNS: usize = 15;
const N_COPY_NS: usize = 16;
/// Views that read new segments (one copy's view, once a drain each).
const N_PULLS: usize = 17;
/// Refreshes of exempt memory that took something.
const N_TAKES: usize = 18;
/// Copies not pushed: inside the block their thread was given last ([`told`]).
const N_DEDUPED: usize = 19;
/// The drain's parts: the rings and the bitmap, the pages' states, joining and
/// publishing.
const N_RINGS_NS: usize = 20;
const N_STATES_NS: usize = 21;
const N_JOIN_NS: usize = 22;
/// (Diagnostics) Ledger code on threads that drain, but the drain.
const N_SUBMIT_NS: usize = 23;
/// Runs a drain took, joined (before what is held).
const N_NEW_RUNS: usize = 24;
/// (Round 13) Views that fell behind the segments kept and took the blocks told since (not all of their span).
const N_BEHIND: usize = 26;

/// The pages' states are looked at every this many drains, a word each: what
/// they tell is the trailers, the title's own records (no shader reads them),
/// and the page table is written all the time by the title's threads (every
/// word read was one more cache line taken from another core, at every drain).
const STATES_EVERY: u64 = 4;

/// On the submitting thread, once per submission before its asking: what was
/// told since the drain before, as the next segment (with what earlier drains
/// took and still hold). Registers the pool and installs the hooks once the
/// title has set it up; changes the mode.
pub(crate) fn drain() {
    drain_with(true);
}

/// [`drain`] again in the same submission, before a re-asking
/// (`Host::settle_stale`): what it takes is published now and held through the
/// next submissions' drains too, as is what earlier drains hold.
pub(crate) fn drain_again() {
    drain_with(false);
}

/// (Round 13, review 15) The switches read and the meters set up once, outside the fault handler: until
/// then [`faulted`] does nothing (it ran their first reads, an allocation and possibly a log line, inside the
/// handler).
static READY: AtomicBool = AtomicBool::new(false);

fn init() {
    if READY.load(Relaxed) {
        return;
    }
    let _ = asked();
    let _ = wide::asked();
    let _ = told::any();
    native_line();
    wide::count_where(wide::W_ASKINGS, 0, 0);
    // (Round 13, review 16) The pool table's switches are gone since round 1: say so once if one is set.
    for name in ["VICTORY_POOL_TABLE", "VICTORY_POOL_EXACT"] {
        let in_ab = ab_bit(name).is_some();
        if std::env::var_os(name).is_some() || in_ab {
            tracing::warn!(name, "ledger: this switch no longer exists (replaced by VICTORY_LEDGER in round 1): ignored");
        }
    }
    READY.store(true, Release);
}

fn drain_with(submission: bool) {
    init();
    // (Round 31, `VICTORY_TOLD_FFX`) The FidelityFX DLL's tells' number at this drain; its slots hooked once loaded.
    if submission {
        ffx::at_drain();
        // (Round 32, `VICTORY_TOLD_CACHED_WRITERS`) The cached GPU memory's writers hooked once the image is known.
        cachedw::at_drain();
        // (Round 32, `VICTORY_TOLD_WC_SLOTS`) The 0x2e000 wc buffer's writers hooked once the image is known.
        wcslots::at_drain();
        // (U2, `VICTORY_CB_PLACE`) The constant uploaders' alignment, once; the pool's pages.
        crate::cbplace::at_drain();
    }
    // (Round 9) The told classes go by the drains whatever the pool's and D and E's modes are.
    {
        #[cfg(feature = "diagnostics")]
        let _cost = cost_timer(TC_TICK);
        told::tick(crate::frame::current());
    }
    let asked = asked();
    let pool_asked = asked.mode != OFF || asked.ab.is_some();
    if !pool_asked && wide::asked() == OFF {
        return;
    }
    let drain_no = DRAIN_NO.fetch_add(1, Relaxed) + 1;
    let began = std::time::Instant::now();
    #[cfg(feature = "diagnostics")]
    DRAINS_HERE.with(|h| h.set(true));
    let mut guard = DRAIN.lock().unwrap_or_else(|e| e.into_inner());
    let d = guard.get_or_insert_with(|| Drain {
        held: Vec::new(),
        pool: None,
        states: Vec::new(),
        installed: false,
        last: 0,
        since: std::time::Instant::now(),
        frame: crate::frame::current(),
    });
    if d.pool.is_none() {
        let Some(pool) = crate::pooltable::pool() else {
            return;
        };
        if pool_asked {
            exempt(pool.0, pool.1 * pool.2);
        }
        d.pool = Some(pool);
        d.states = vec![0; pool.1];
    }
    if !d.installed {
        d.installed = true;
        install();
    }
    if wide::asked() != OFF {
        wide::register();
    }
    // The frames since the drain before, to the mode in force then.
    let frame = crate::frame::current();
    FRAMES[(MODE.load(Relaxed) as usize).min(2)].fetch_add(frame.saturating_sub(d.frame), Relaxed);
    d.frame = frame;
    if wide::asked() != OFF {
        wide::frames(frame);
    }
    // The mode, from here on until the next drain.
    let want = match asked.ab {
        #[cfg(feature = "diagnostics")]
        Some(bit) => {
            if crate::ab::on(bit) {
                ON
            } else {
                OFF
            }
        }
        _ => asked.mode,
    };
    // (Round 11, review 1) Mode 1 only with every hook of the pool's in (fail closed).
    let want = if want == ON && !POOL_HOOKS.load(Relaxed) {
        static HELD_OFF: AtomicBool = AtomicBool::new(false);
        if !HELD_OFF.swap(true, Relaxed) {
            tracing::warn!("ledger: not every hook of the pool's is in (allocator entries, imports, unwind information): mode 1 stays off");
        }
        OFF
    } else {
        want
    };
    let was = MODE.load(Relaxed);
    if want != was {
        if want == ON {
            EPOCH.fetch_add(1, SeqCst);
        }
        MODE.store(want, SeqCst);
        if want == ON {
            // (Round 13, review 2) The journal has nothing of it from here on: every block counts as written once.
            stamp_all(B_POOL);
            for i in 0..count() {
                let (a, b) = range(i);
                crate::watch::exempt_opened(a, b);
            }
        }
        tracing::info!(was, now = want, "ledger: mode (0 off, 1 on, 2 verify) (VICTORY_LEDGER)");
    }
    // (`VICTORY_LEDGER_WIDE=1`) D and E's mode, from here on until the next drain: on only with the pool's.
    if wide::asked() == ON {
        wide::decide(MODE.load(Relaxed) == ON);
    }
    // (U2, `VICTORY_DE_AFTER`) Only while D and E less their holes are told.
    deafter::decide(wide::on());
    let de_verify = deafter::verifying();
    let (mut de_alloc, mut de_after): (Vec<(usize, usize)>, Vec<(usize, usize)>) = Default::default();
    // (`VICTORY_TOLD_DESCRIPTORS=1`) Descriptor regions A and B: exempt only with the pool's mode `1`.
    told::decide(MODE.load(Relaxed) == ON);
    // (Round 28A, `VICTORY_TOLD_CACHED=1`) The title's cached GPU memory: journal-fed with the pool's mode `1`; its
    // tells into the journal, its net.
    wide::cached_drain(MODE.load(Relaxed) == ON);
    // (Round 30, `VICTORY_LEDGER_SUBMIT_TELL`) On only with the pool's mode `1` and every hook of the pool's in.
    submit::decide(MODE.load(Relaxed) == ON && POOL_HOOKS.load(Relaxed), d.pool);
    // The rings: blocks given (`new`) and what was written at its telling (`now`).
    let mut new: Vec<(usize, usize)> = Vec::new();
    let mut now: Vec<(usize, usize)> = Vec::new();
    // (Round 13) What was told after its bytes were in (the copies' imports since round 13): published once.
    let mut after: Vec<(usize, usize)> = Vec::new();
    let mut faults: Vec<(usize, u64)> = Vec::new();
    // (`VICTORY_LEDGER_WIDE`) The same of D and E: blocks given, written at the telling, told after.
    let (mut w_new, mut w_now, mut w_after, mut w_faults): (Vec<(usize, usize)>, Vec<(usize, usize)>, Vec<(usize, usize)>, Vec<(usize, u64)>) =
        Default::default();
    // (Theirs) Entries and bytes told, by producer.
    let mut w_sources = [[0u64; 2]; wide::SOURCES];
    let mut entries = 0u64;
    let rings: Vec<&'static Ring> = RINGS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // The rings of faults first, then those of writes. A thread tells a block or a copy into its ring of
    // writes before it writes, and a fault goes into its ring of faults after: the head of the one is
    // stored before the head of the other, so a fault taken here has the telling before it taken too.
    // (Read in the order the rings were made, a ring of writes read before the thread's ring of faults
    // missed a telling made between the two reads, and the fault after it was judged without it: round
    // 2's late fills "told ~49 drains before", which is when the page was last filled.)
    let (fault_rings, write_rings): (Vec<&'static Ring>, Vec<&'static Ring>) = rings.into_iter().partition(|r| r.faults);
    for r in fault_rings.into_iter().chain(write_rings) {
        let (h, t) = (r.head.load(Acquire), r.tail.load(Relaxed));
        let mut i = t;
        while i != h {
            let slot = &r.slots[i % r.slots.len()];
            let (at, info) = (slot[0].load(Relaxed) as usize, slot[1].load(Relaxed));
            let wide = wide::contains(at);
            if info & FAULT != 0 {
                if wide { w_faults.push((at, info)) } else { faults.push((at, info)) }
            } else if info & deafter::ONLY != 0 {
                // (U2, `VICTORY_DE_AFTER=verify`) For its set alone, never published.
                if de_verify {
                    de_after.push((at, at + (info & 0xffff_ffff) as usize));
                }
            } else {
                entries += 1;
                let run = (at, at + (info & 0xffff_ffff) as usize);
                // (U2, `VICTORY_DE_AFTER=verify`) E's ring allocations into its set, the tells after the bytes (or at the
                // write) into E out of it.
                if de_verify && wide && wide::in_e(at) {
                    if info & (AT_WRITE | AFTER) != 0 {
                        de_after.push(run);
                    } else if (info >> SRC_SHIFT) & 0xf == wide::SRC_RING {
                        de_alloc.push(run);
                    }
                }
                if wide {
                    let s = &mut w_sources[((info >> SRC_SHIFT) & 0xf).min(wide::SOURCES as u64 - 1) as usize];
                    s[0] += 1;
                    s[1] += info & 0xffff_ffff;
                }
                // (Round 13) Told after the write: published once, in the pool as in D and E.
                let to = match (wide, info & AT_WRITE != 0, info & AFTER != 0) {
                    (true, _, true) => &mut w_after,
                    (true, true, _) => &mut w_now,
                    (true, _, _) => &mut w_new,
                    (false, _, true) => &mut after,
                    (false, true, _) => &mut now,
                    _ => &mut new,
                };
                // A thread's blocks come one below the other, and its copies go into them: joined as they
                // come where they can be, the sort below has less to do.
                match to.last_mut() {
                    Some(last) if run.0 <= last.1 + READ_GAP && last.0 <= run.1 + READ_GAP => {
                        *last = (last.0.min(run.0), last.1.max(run.1));
                    }
                    _ => to.push(run),
                }
            }
            i = i.wrapping_add(1);
        }
        r.tail.store(h, Release);
    }
    n(N_ENTRIES).fetch_add(entries, Relaxed);
    if de_verify {
        deafter::drained(drain_no, de_alloc, de_after);
    }
    // (`VICTORY_LEDGER_WIDE`) D and E's bitmap: held as blocks given.
    if wide::asked() != OFF {
        let before = w_new.len();
        wide::take_spill(&mut w_new);
        wide::spilled((w_new.len() - before) as u64);
    }
    // The spill bitmap (of either kind: held as blocks given).
    if let Some((bits, base, _)) = spill_bits() {
        for (w, word) in bits.iter().enumerate() {
            if word.load(Relaxed) == 0 {
                continue;
            }
            let mut v = word.swap(0, AcqRel);
            while v != 0 {
                let part = w * 64 + v.trailing_zeros() as usize;
                v &= v - 1;
                new.push((base + part * PART, base + (part + 1) * PART));
            }
        }
    }
    let rings_done = std::time::Instant::now();
    // Pages taken since they were last looked at: the take wrote a 0x18-byte trailer at the page's
    // end (`take_page`, before it marks the page taken).
    if pool_asked
        && drain_no % STATES_EVERY == 0
        && let Some((base, count, size, table)) = d.pool
    {
        for i in 0..count {
            // SAFETY: `table` and `i` from `pooltable::pool`.
            let state = unsafe { crate::pooltable::state(table, i) };
            if crate::pooltable::taken(state) && !crate::pooltable::taken(d.states[i]) && size >= 0x18 {
                let end = base + (i + 1) * size;
                // (Round 13, review 13) Cut to exempt memory: a page across its inward-rounded edge puts nothing
                // outside it into a segment.
                each_exempt(end - 0x18, 0x18, |a, b| now.push((a, b)));
                n(N_TRAILERS).fetch_add(1, Relaxed);
            }
            d.states[i] = state;
        }
    }
    let states_done = std::time::Instant::now();
    // (Round 30) Blocks no `Close` took in time: held from this drain on, as blocks given.
    submit::age_out(drain_no, &mut new);
    // (Round 20b) This drain's own tells (not the hold's), by line, before they are joined across gaps.
    fresh_note(&new, drain_no);
    fresh_note(&now, drain_no);
    fresh_note(&after, drain_no);
    join(&mut new, READ_GAP);
    join(&mut now, READ_GAP);
    join(&mut after, READ_GAP);
    n(N_NEW_RUNS).fetch_add((new.len() + now.len() + after.len()) as u64, Relaxed);
    let new_bytes: u64 = new.iter().chain(&now).chain(&after).map(|r| (r.1 - r.0) as u64).sum();
    n(N_NEW_BYTES).fetch_add(new_bytes, Relaxed);
    submit::drained(new_bytes);
    let mut segment: Vec<(usize, usize)> =
        Vec::with_capacity(new.len() + now.len() + after.len() + d.held.iter().map(|h| h.0.len()).sum::<usize>());
    segment.extend_from_slice(&new);
    segment.extend_from_slice(&now);
    segment.extend_from_slice(&after);
    for (held, _) in &d.held {
        segment.extend_from_slice(held);
    }
    join(&mut segment, READ_GAP);
    // A block given is in the segments of `hold()` submissions' drains (this one's and the next
    // ones'), what was written at its telling in two: a drain between the telling and the bytes
    // (an import's stub tells just before the copy) takes what was there, the next one what is.
    // A re-asking's drain publishes what is held, and holds what it takes as from this drain on.
    if submission {
        for (_, left) in &mut d.held {
            *left -= 1;
        }
        d.held.retain(|(_, left)| *left > 0);
    }
    if hold() > 1 && !new.is_empty() {
        d.held.push((new, hold() - 1));
    }
    if !now.is_empty() {
        d.held.push((now, 1));
    }
    if OVERFLOW.swap(false, AcqRel) {
        n(N_OVERFLOWS).fetch_add(1, Relaxed);
        EPOCH.fetch_add(1, SeqCst);
        // (Round 13) What was lost is not in the blocks' numbers either.
        stamp_all(B_POOL);
    }
    n(N_DRAINS).fetch_add(1, Relaxed);
    n(N_RUNS).fetch_add(segment.len() as u64, Relaxed);
    n(N_BYTES).fetch_add(segment.iter().map(|r| (r.1 - r.0) as u64).sum(), Relaxed);
    let last = d.last;
    if !segment.is_empty() {
        let mut store = STORE.write().unwrap_or_else(|e| e.into_inner());
        publish(&mut store, segment);
    }
    d.last = SEQ.load(Acquire);
    let joined_done = std::time::Instant::now();
    if MODE.load(Relaxed) == VERIFY {
        verify_drain(drain_no, last, d.last, &faults);
    }
    if wide::asked() != OFF {
        wide::drain(drain_no, submission, w_new, w_now, w_after, &w_faults, &w_sources);
    }
    // (Round 13, review 2) The blocks this drain published, at an asking number of the journal's.
    if to_stamp() {
        crate::watch::stamp_exempt();
    }
    // (Round 13, review 5) The net, at submissions' drains while the pool's mode is `1`.
    let net_began = std::time::Instant::now();
    if submission && MODE.load(Relaxed) == ON {
        net(drain_no);
    }
    let net_ns = net_began.elapsed().as_nanos() as u64;
    #[cfg(feature = "diagnostics")]
    {
        cost_add(TC_NET, net_ns);
        cost_add(TC_DRAIN, (began.elapsed().as_nanos() as u64).saturating_sub(net_ns));
    }
    #[cfg(not(feature = "diagnostics"))]
    let _ = net_ns;
    n(N_RINGS_NS).fetch_add((rings_done - began).as_nanos() as u64, Relaxed);
    n(N_STATES_NS).fetch_add((states_done - rings_done).as_nanos() as u64, Relaxed);
    n(N_JOIN_NS).fetch_add((joined_done - states_done).as_nanos() as u64, Relaxed);
    n(N_DRAIN_NS).fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
    if d.since.elapsed().as_secs() >= 5 {
        d.since = std::time::Instant::now();
        lines();
        verify_line();
        net_line();
        #[cfg(feature = "diagnostics")]
        told_cost_line();
        // (Round 20b)
        card_unknown_line();
        // (Round 30)
        submit::line();
        if wide::asked() != OFF {
            wide::lines();
        }
        // (U2)
        deafter::line();
    }
}

/// The meter's lines, one for each mode that had drains since the last ones.
fn lines() {
    let rings = RINGS.lock().unwrap_or_else(|e| e.into_inner()).len();
    for mode in 0..3 {
        let v: [u64; NC] = std::array::from_fn(|i| N[mode][i].swap(0, Relaxed));
        let frames = FRAMES[mode].swap(0, Relaxed);
        if v[N_DRAINS] == 0 {
            continue;
        }
        let f = frames.max(1) as f64;
        let drains = v[N_DRAINS] as f64;
        let ms = |ns: u64| ns as f64 / 1e6;
        tracing::info!(
            "ledger mode {mode} (0 off, 1 on, 2 verify), {frames} frames, per frame: {:.1} drains; {:.0} entries taken from the \
             rings ({:.0} a drain; {:.0} copies not pushed, inside their thread's last block), {:.0} runs a drain after joining \
             ({:.0} in a segment with what is held, {:.1} KiB), {:.1} KiB new; drains {:.3} ms each, {:.2} ms a frame \
             (rings {:.2}, page states {:.2}, joining and publishing {:.2}); {:.1} page trailers, {:.1} writes of ours, \
             {:.1} spilled, {} overflows; copies: {:.0} refreshes took, {:.1} views read segments, {:.1} KiB read as told, \
             {:.1} KiB of it differed and went up in {:.0} runs, {:.1} KiB taken whole, {:.0} clean answers, {:.1} views begun \
             anew ({:.1} fell behind and took only the blocks told since), {:.2} ms in the copies' ledger path (all threads); \
             submitting thread in ledger code {:.2} ms a frame \
             (drains and, with diagnostics, the rest); hold {} drains (blocks given; written at the telling 2), {} rings; \
             {} wide parts lost to a full ring",
            drains / f,
            v[N_ENTRIES] as f64 / f,
            v[N_ENTRIES] as f64 / drains,
            v[N_DEDUPED] as f64 / f,
            v[N_NEW_RUNS] as f64 / drains,
            v[N_RUNS] as f64 / drains,
            v[N_BYTES] as f64 / 1024.0 / drains,
            v[N_NEW_BYTES] as f64 / 1024.0 / f,
            ms(v[N_DRAIN_NS]) / drains,
            ms(v[N_DRAIN_NS]) / f,
            ms(v[N_RINGS_NS]) / f,
            ms(v[N_STATES_NS]) / f,
            ms(v[N_JOIN_NS]) / f,
            v[N_TRAILERS] as f64 / f,
            v[N_OURS] as f64 / f,
            v[N_SPILLED] as f64 / f,
            v[N_OVERFLOWS],
            v[N_TAKES] as f64 / f,
            v[N_PULLS] as f64 / f,
            v[N_TOLD_BYTES] as f64 / 1024.0 / f,
            v[N_CHANGED_BYTES] as f64 / 1024.0 / f,
            v[N_SENT_RUNS] as f64 / f,
            v[N_WHOLE_BYTES] as f64 / 1024.0 / f,
            v[N_CLEAN] as f64 / f,
            v[N_RESETS] as f64 / f,
            v[N_BEHIND] as f64 / f,
            ms(v[N_COPY_NS]) / f,
            ms(v[N_DRAIN_NS] + v[N_SUBMIT_NS]) / f,
            hold(),
            rings,
            v[N_WIDE_LOST],
        );
    }
}

// ---- `verify`: what the guards and the journal find, against what was told.

/// (`VICTORY_LEDGER_HOLD=<drains>`, default 6, at most 64) In how many
/// submissions' drains a block given out (an allocation) is published: the one
/// that takes it and the next ones (1: that one alone). What was written at its
/// telling is in two, whatever this is. 6 since round 4: round 3's verify (at
/// 3) still had fills of one writer (around +0x325b4f0) up to 3 drains late. A
/// repeat whose bytes did not change sends nothing (`Shadow::take_told`), so
/// what the hold costs is reading and comparing the runs again.
fn hold() -> usize {
    static HOLD: OnceLock<usize> = OnceLock::new();
    *HOLD.get_or_init(|| {
        let asked = std::env::var("VICTORY_LEDGER_HOLD").ok();
        let hold = asked.as_deref().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(6).clamp(1, 64);
        // (Round 20) Said when set: what it does (0 is taken as 1).
        if let Some(v) = asked {
            tracing::info!(
                value = %v,
                hold,
                "ledger: the hold (VICTORY_LEDGER_HOLD, 1..64, round 20 line): on; a block given out (an allocation, a ring or slab slot, told before its fill) is published at the drain that takes it and again at the next {} submissions' drains; a write told at its writing at that drain and the next; one told after its bytes once. 1 (or 0): published once, a fill after that drain is never sent unless another tell covers it; and the copies inside the thread's last block are no longer left out (that needs 3 or more)",
                hold - 1
            );
        }
        hold
    })
}

/// Why a write was missed: (a) a writer of the title's own CPU-only records in
/// the pool (page trailers, fence records: `pooltable::bookkeeping`), whatever
/// was told; (b) a late fill: told, and taken before its bytes were in; (c)
/// never told.
const KNOWN: usize = 0;
const LATE: usize = 1;
const NEVER: usize = 2;
const CLASS: [&str; 3] = ["a bookkeeping", "b late fill", "c never told"];

/// A late fill's lateness in drains, for its bucket: 1, 2, 3, 4, 5-8, 9+.
fn late_bucket(drains: u64) -> usize {
    match drains {
        0 | 1 => 0,
        2 => 1,
        3 => 2,
        4 => 3,
        5..=8 => 4,
        _ => 5,
    }
}

/// The segments the fault check looks back over.
const LOOK_BACK: u64 = 64;

/// Counts since the last line.
#[derive(Default)]
struct Counts {
    /// Journal notes: units checked (a whole block or a part), whole blocks,
    /// covered, missed by class, late fills by one segment and by more, misses
    /// with a title write fault in the block since its last note, notes not
    /// checked.
    units: u64,
    whole: u64,
    covered: u64,
    missed: [u64; 3],
    late_one: u64,
    late_more: u64,
    missed_faulted: u64,
    /// Notes of a block with no segment published and no title write fault
    /// since its last note: told written again with nothing written (a block
    /// the guards leave resting, or cannot cover). Not checked.
    renoted: u64,
    dropped: u64,
    /// Title write faults: checked, covered, missed by class, late fills by
    /// [`late_bucket`], not checked (ring full).
    faults: u64,
    faults_covered: u64,
    faults_missed: [u64; 3],
    faults_late: [u64; 6],
    faults_lost: u64,
}

/// One missing writer's tally since the last line.
#[derive(Default)]
struct Writer {
    count: u64,
    class: [u64; 3],
    /// How many drains before the write it was last told (late fills and
    /// bookkeeping told before), at most 256 kept.
    late: Vec<u64>,
}

struct Verify {
    base: usize,
    end: usize,
    /// Per 4 KiB part: the last segment that told any of it (0: none).
    told: Vec<u64>,
    /// Per 64 KiB block: the last segment's number when the journal last
    /// noted it (0: never).
    prev: Vec<u64>,
    /// Per block: the last title write that faulted in it (address, writer),
    /// and whether one did since the journal last noted it.
    fault: Vec<(usize, u64)>,
    faulted: Vec<bool>,
    n: Counts,
    /// By writer (a fault's second word; 0: a note with no fault seen).
    writers: std::collections::HashMap<u64, Writer>,
}

static VERIFY_STATE: Mutex<Option<Verify>> = Mutex::new(None);
/// Journal notes of exempt blocks since the last drain: (block, parts, the
/// last segment's number then).
static REPORTS: Mutex<Vec<(usize, u16, u64)>> = Mutex::new(Vec::new());
/// Faults that found the thread's ring full, since the last line.
static FAULTS_LOST: AtomicU64 = AtomicU64::new(0);
/// The functions of class (a), `[start, end)` and what each is (found by
/// their bytes at [`install`]).
static BOOKKEEPING: OnceLock<Vec<(usize, usize, &'static str)>> = OnceLock::new();

fn verify_over(a: usize, b: usize) {
    if asked().mode != VERIFY {
        return;
    }
    let blocks = (b - a) / BLOCK;
    *VERIFY_STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Verify {
        base: a,
        end: b,
        told: vec![0; (b - a) / PART],
        prev: vec![0; blocks],
        fault: vec![(0, 0); blocks],
        faulted: vec![false; blocks],
        n: Counts::default(),
        writers: Default::default(),
    });
}

/// Segment `seq` told `runs`. The caller holds the store.
fn verify_told(seq: u64, runs: &[(usize, usize)]) {
    if MODE.load(Relaxed) != VERIFY {
        return;
    }
    let mut v = VERIFY_STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(v) = v.as_mut() else {
        return;
    };
    for &(a, b) in runs {
        let (a, b) = (a.max(v.base), b.min(v.end));
        if a < b {
            for part in (a - v.base) / PART..=(b - 1 - v.base) / PART {
                v.told[part] = seq;
            }
        }
    }
}

/// (`crate::watch`'s journal, with its lock held) Block `block` is noted
/// written (`parts`, a bit per 4 KiB). Whether the note is to be left out:
/// with `1`, for exempt memory, whose writes are the ledger's; with `verify` it
/// is kept, and checked at the next drain.
#[inline]
pub(crate) fn noted(block: usize, parts: u16) -> bool {
    // (`VICTORY_LEDGER_WIDE=verify`) D and E stay on the old path: their notes stand, and are checked.
    if wide::verifying() && wide::block(block) {
        wide::report(block, parts);
    }
    match MODE.load(Relaxed) {
        OFF => false,
        ON => exempt_block(block),
        _ => {
            if exempt_block(block) {
                let mut r = REPORTS.lock().unwrap_or_else(|e| e.into_inner());
                if r.len() < 1 << 20 {
                    r.push((block, parts, SEQ.load(Acquire)));
                } else {
                    drop(r);
                    if let Some(v) = VERIFY_STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                        v.n.dropped += 1;
                    }
                }
            }
            false
        }
    }
}

/// (`verify`, `crate::watch`'s fault handler) A write into a guarded block at
/// `at`, by the code at `rip`: checked at the next drain against the ranges
/// told since the drain before it. Into the thread's ring of faults.
pub(crate) fn faulted(at: usize, rip: usize) {
    if !READY.load(Acquire) {
        return;
    }
    // (`VICTORY_LEDGER_WIDE`) Counted by where it is.
    wide::count_where(wide::W_FAULTS, at, 1);
    let pool = MODE.load(Relaxed) == VERIFY && exempt_any(at, at + 1);
    let (start, end) = crate::loadmeter::title_range();
    let info = if (start..end).contains(&rip) { FAULT | IN_TITLE | ((rip - start) as u64 & 0xffff_ffff) } else { FAULT | (rip as u64 & 0xffff_ffff) };
    // (`VICTORY_TOLD_VIEWS=verify`) A fault in the streaming views: noted with its writer.
    if told::any() {
        told::fault(at, info);
        // (Round 13, `VICTORY_VIEW_SLOTS`) And counted by its 4 KiB page's class.
        told::slots_fault(at, info);
    }
    if !pool && !(wide::verifying() && wide::contains(at)) {
        return;
    }
    if !push(at, info) {
        FAULTS_LOST.fetch_add(1, Relaxed);
    }
}

/// (`VICTORY_LEDGER_WIDE`, `crate::watch`) Blocks `[first, last)` made
/// read-only, for the wide meter of where the old path still works.
#[inline]
pub(crate) fn made_read_only(first: usize, last: usize) {
    wide::count_where(wide::W_READ_ONLY, first.wrapping_mul(BLOCK), last.saturating_sub(first) as u64);
}

/// (`VICTORY_LEDGER_WIDE`, `crate::watch`) Blocks `[first, last)` asked of the
/// kernel, for the same meter.
#[inline]
pub(crate) fn asked_kernel(first: usize, last: usize) {
    wide::count_where(wide::W_KERNEL, first.wrapping_mul(BLOCK), last.saturating_sub(first) as u64);
    wide::count_where(wide::W_ASKINGS, first.wrapping_mul(BLOCK), 1);
    // (Round 18) And by why it is asked (the discovery line's split by cause).
    wide::count_cause(first.wrapping_mul(BLOCK), last.saturating_sub(first) as u64, told::ask_cause());
}

/// (Round 9, `crate::upload`, `crate::memory`, `victory-hle`'s write-combined
/// arena) `[start, start + len)` is memory of a told class's kind
/// (`told::OWN_UPLOAD`, `OWN_DIRECTORY`, `OWN_ARENA`, `WC_ARENA`).
pub fn told_region(kind: u8, start: usize, len: usize) {
    // (Round 27, `VICTORY_WC_READ_CENSUS`) The wc arena's CPU-read census knows the arena.
    if kind == told::WC_ARENA {
        crate::wcread::arena(start, len);
    }
    told::register(kind, start, len);
}

/// (Round 13, H-V1, `victory-hle`'s physical memory) The runtime mapped section `handle` at `offset` into a view
/// of the title's: with `VICTORY_VIEW_SLOTS`, once, a self-test of 4 KiB protection on a view of that section of
/// our own.
pub fn runtime_view(handle: usize, offset: u64) {
    told::runtime_view(handle, offset);
}

/// (Round 13, H-V1, `crate::watch`) The runtime unmaps or remaps `[at, at + len)`: the streaming views' slot
/// classes there go.
#[inline]
pub(crate) fn view_unmapped(at: usize, len: usize) {
    told::view_unmapped(at, len, false);
}

/// (Round 14, `crate::watch::title_memory_remapped`) The runtime mapped `[at, at + len)` of a streaming view: the
/// classes told for it just before (the game queues its maps) are kept, older ones go.
pub(crate) fn view_mapped(at: usize, len: usize) {
    told::view_unmapped(at, len, true);
}

/// (Round 13, H-V1, `VICTORY_VIEW_SLOTS=1`, `crate::watch::protect_alias`) The 4 KiB pages of 64 KiB block `block`
/// (of the CPU view) to leave writable when its alias is guarded: those of resource virtual chunks only.
#[inline]
pub(crate) fn alias_writable(block: usize) -> u16 {
    told::alias_writable(block)
}

/// (Round 13, H-V1) Counted: an alias guard armed with `writable` of its pages left writable.
#[inline]
pub(crate) fn alias_armed(writable: u16) {
    told::alias_armed(writable);
}

/// (Round 9) Kinds for [`told_region`].
pub const TOLD_UPLOAD: u8 = told::OWN_UPLOAD;
pub const TOLD_DIRECTORY: u8 = told::OWN_DIRECTORY;
pub const TOLD_ARENA: u8 = told::OWN_ARENA;
pub const TOLD_WC_ARENA: u8 = told::WC_ARENA;

/// (Round 9) An upload block zeroed by us (`by_title` false) or handed to the
/// title to fill (true): marked in the told classes' parts.
#[inline]
pub(crate) fn told_write(at: usize, len: usize, by_title: bool) {
    told::tell(at, len, if by_title { told::SRC_HANDOUT } else { told::SRC_OURS });
}

/// (Round 13, `crate::list`, `VICTORY_TOLD_OWN`) An upload block of a list being submitted: the title is done
/// with it (told after its bytes, once).
#[inline]
pub(crate) fn told_submitted(at: usize, len: usize) {
    told::tell(at, len, told::SRC_SUBMITTED);
}

/// (Round 9, `descriptor::create_heap`) The placed shader-visible view heap.
#[inline]
pub(crate) fn told_heap(start: usize, len: usize) {
    told::heap(start, len);
}

/// (Round 9, `VICTORY_TOLD_DESCRIPTORS=1`) Whether an exempt piece (one of
/// [`split`]'s) is descriptor regions A and B.
#[inline]
pub(crate) fn told_piece(at: usize) -> bool {
    told::exempt_contains(at)
}

/// (Round 13, review 7, `Shadow::update_exact`) A copy's refresh met exempt A and B: tracked again now.
pub(crate) fn told_piece_met() {
    told::desc_copy_met();
}

/// (Round 9, `crate::watch::kernel_written`) The kernel found the 4 KiB pages
/// at `found` written in `[start, start + len)`.
#[inline]
pub(crate) fn kernel_found(start: usize, len: usize, found: &[usize]) {
    // (Round 18) The 4 KiB pages found written, by class (the discovery line: is anything written there at all).
    wide::count_where(wide::W_FOUND, start, found.len() as u64);
    if told::any() {
        told::kernel_found(start, len, found);
    }
}

/// (Round 9, `crate::watch::guard`) The guards found `blocks` written.
#[inline]
pub(crate) fn guard_found(blocks: &[usize]) {
    if told::any() {
        told::guard_found(blocks);
    }
}

/// Whether a fault's writer (its second word) is one of class (a).
fn bookkeeping(writer: u64) -> bool {
    if writer & IN_TITLE == 0 {
        return false;
    }
    let rip = crate::loadmeter::title_range().0 + (writer & 0xffff_ffff) as usize;
    BOOKKEEPING.get().is_some_and(|known| known.iter().any(|&(a, b, _)| (a..b).contains(&rip)))
}

impl Verify {
    fn tally(&mut self, writer: u64, class: usize, late: Option<u64>) {
        let w = self.writers.entry(writer & !FAULT).or_default();
        w.count += 1;
        w.class[class] += 1;
        if let Some(late) = late
            && w.late.len() < 256
        {
            w.late.push(late);
        }
    }
}

/// At a drain in `verify` (drain number `drain`): the faults the rings held
/// and the journal's notes since the drain before, against what was told.
/// `last`: the last segment's number at the drain before; `now`: now.
fn verify_drain(drain: u64, last: u64, now: u64, faults: &[(usize, u64)]) {
    // The last segments (number, drain, ranges), read before the check's lock.
    let recent: Vec<(u64, u64, Arc<[(usize, usize)]>)> = {
        let store = STORE.read().unwrap_or_else(|e| e.into_inner());
        (now.saturating_sub(LOOK_BACK - 1).max(1)..=now).filter_map(|s| store.get(s).map(|r| (s, store.drain_of(s), r.clone()))).collect()
    };
    let reports = std::mem::take(&mut *REPORTS.lock().unwrap_or_else(|e| e.into_inner()));
    let mut guard = VERIFY_STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(v) = guard.as_mut() else {
        return;
    };
    v.n.faults_lost += FAULTS_LOST.swap(0, Relaxed);
    for &(at, info) in faults {
        if !(v.base..v.end).contains(&at) {
            continue;
        }
        v.n.faults += 1;
        v.fault[(at - v.base) / BLOCK] = (at, info);
        v.faulted[(at - v.base) / BLOCK] = true;
        if recent.iter().filter(|(s, _, _)| *s > last).any(|(_, _, runs)| contains(runs, at)) {
            v.n.faults_covered += 1;
            continue;
        }
        // Drains from the last one that told it to this one: the hold that would have had it.
        let late = recent.iter().rev().find(|(s, _, runs)| *s <= last && contains(runs, at)).map(|&(_, d, _)| drain.saturating_sub(d).max(1));
        let class = if bookkeeping(info) {
            KNOWN
        } else if late.is_some() {
            LATE
        } else {
            NEVER
        };
        v.n.faults_missed[class] += 1;
        if class == LATE {
            v.n.faults_late[late_bucket(late.unwrap_or(1))] += 1;
        }
        v.tally(info, class, late);
    }
    for (block, parts, stamp) in reports {
        let Some(b) = (block * BLOCK).checked_sub(v.base).map(|o| o / BLOCK).filter(|&b| b < v.prev.len()) else {
            continue;
        };
        let prev = v.prev[b];
        // A title write faulted in it since its last note (else the guards may tell it written with no
        // write: a block they leave resting, or one with a view they cannot cover).
        let faulted = std::mem::take(&mut v.faulted[b]);
        let first = b * (BLOCK / PART);
        // The units checked: the block (a guard's whole note) or each part.
        let units: Vec<(usize, usize)> = if parts == WHOLE {
            v.n.whole += 1;
            vec![(first, first + BLOCK / PART)]
        } else {
            (0..BLOCK / PART).filter(|k| parts >> k & 1 != 0).map(|k| (first + k, first + k + 1)).collect()
        };
        for (p0, p1) in units {
            v.n.units += 1;
            let newest = v.told[p0..p1].iter().copied().max().unwrap_or(0);
            if newest > prev {
                v.n.covered += 1;
                continue;
            }
            if !faulted && stamp == prev {
                v.n.renoted += 1;
                continue;
            }
            // The writer, if a fault in the block since its last note names one.
            let writer = if faulted { v.fault[b].1 } else { 0 };
            if faulted {
                v.n.missed_faulted += 1;
            }
            let early = (newest != 0).then(|| prev + 1 - newest);
            let class = if bookkeeping(writer) {
                KNOWN
            } else if early.is_some() {
                LATE
            } else {
                NEVER
            };
            v.n.missed[class] += 1;
            if class == LATE {
                if early == Some(1) {
                    v.n.late_one += 1;
                } else {
                    v.n.late_more += 1;
                }
            }
            v.tally(writer, class, early);
        }
        v.prev[b] = stamp;
    }
}

/// A missing writer as the verify line names it: who, how many, its class
/// (`class`, or the one most of its misses are in), how long before it was
/// told.
fn describe(writer: u64, w: &mut Writer, class: Option<usize>) -> String {
    let who = if writer == 0 {
        "(no fault seen in the block)".to_string()
    } else if writer & IN_TITLE != 0 {
        format!("+{:#x}", writer & 0xffff_ffff)
    } else {
        format!("(not the title's) ..{:08x}", writer & 0xffff_ffff)
    };
    let (class, count) = match class {
        Some(c) => (c, w.class[c]),
        None => ((0..3).max_by_key(|&c| w.class[c]).unwrap_or(NEVER), w.count),
    };
    let typical = if class == NEVER || w.late.is_empty() {
        "never told".to_string()
    } else {
        w.late.sort_unstable();
        format!("typically told {} drain(s) before", w.late[w.late.len() / 2])
    };
    format!("{who} x{count} ({}, {typical})", CLASS[class])
}

/// The verify line, every five seconds (from the drain).
fn verify_line() {
    let mut guard = VERIFY_STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(v) = guard.as_mut() else {
        return;
    };
    let n = std::mem::take(&mut v.n);
    let mut writers: Vec<(u64, Writer)> = std::mem::take(&mut v.writers).into_iter().collect();
    writers.sort_unstable_by(|a, b| b.1.count.cmp(&a.1.count).then(a.0.cmp(&b.0)));
    let top: Vec<String> = writers.iter_mut().take(10).map(|(writer, w)| describe(*writer, w, None)).collect();
    // Class (c) on its own: who writes what is never told.
    writers.sort_unstable_by(|a, b| b.1.class[NEVER].cmp(&a.1.class[NEVER]).then(a.0.cmp(&b.0)));
    let never: Vec<String> =
        writers.iter_mut().filter(|(_, w)| w.class[NEVER] != 0).take(5).map(|(writer, w)| describe(*writer, w, Some(NEVER))).collect();
    let relevant = n.faults_missed[LATE] + n.faults_missed[NEVER];
    tracing::info!(
        "ledger verify, last 5 s (hold {} drains): GPU-relevant misses (b+c): {} of {} faults ({:.2} %); \
         {} old-path written parts ({} whole 64 KiB blocks), {} covered, {} told written again with nothing written since \
         (not checked), {} missed: (a) bookkeeping {}, (b) late fills {} ({} by one segment, {} by more), (c) never told {} \
         [{} of the misses with a title write fault in the block since its last note]; \
         {} title write faults, {} covered, {} missed: (a) bookkeeping {}, (b) late fills {} \
         (late by 1 drain: {}, 2: {}, 3: {}, 4: {}, 5-8: {}, 9+: {}), (c) not told in the last {} segments {}; \
         {} faults not checked (ring full), {} notes not checked; top missing writers: {}; top never-told writers (c): {}",
        hold(),
        relevant,
        n.faults,
        if n.faults == 0 { 0.0 } else { relevant as f64 * 100.0 / n.faults as f64 },
        n.units,
        n.whole,
        n.covered,
        n.renoted,
        n.missed.iter().sum::<u64>(),
        n.missed[KNOWN],
        n.missed[LATE],
        n.late_one,
        n.late_more,
        n.missed[NEVER],
        n.missed_faulted,
        n.faults,
        n.faults_covered,
        n.faults_missed.iter().sum::<u64>(),
        n.faults_missed[KNOWN],
        n.faults_missed[LATE],
        n.faults_late[0],
        n.faults_late[1],
        n.faults_late[2],
        n.faults_late[3],
        n.faults_late[4],
        n.faults_late[5],
        LOOK_BACK,
        n.faults_missed[NEVER],
        n.faults_lost,
        n.dropped,
        if top.is_empty() { "none".to_string() } else { top.join("; ") },
        if never.is_empty() { "none".to_string() } else { never.join("; ") }
    );
}

// ---- The hooks: the title's allocator entries and its memory-copy imports.

/// The words of our stubs' page ([`install`]): the allocator cores, `wrote`,
/// the exempt bounds the copy stubs test, and the imports' functions.
const W_CORE: usize = 0;
const W_CORE16: usize = 1;
const W_WROTE: usize = 2;
const W_LO: usize = 3;
const W_HI: usize = 4;
const W_REAL: usize = 5;
/// `victory_ledger_copied`, for the copy stubs (after the imports' words).
const W_COPIED: usize = W_REAL + IMPORTS_MOST;
/// (`VICTORY_LEDGER_WIDE`) `victory_ledger_flushed`, the ring core, `victory_ledger_ring`, the index
/// builder, `victory_ledger_index`, the addresses of the slab region's base and size slots, where the
/// flush helper goes on, and a zero word (for slots not found).
const W_FLUSHED: usize = W_COPIED + 1;
const W_RING_CORE: usize = W_COPIED + 2;
const W_RINGED: usize = W_COPIED + 3;
const W_INDEX_FN: usize = W_COPIED + 4;
const W_INDEXED: usize = W_COPIED + 5;
const W_SLAB_BASE_SLOT: usize = W_COPIED + 6;
const W_SLAB_SIZE_SLOT: usize = W_COPIED + 7;
const W_CLWB_RESUME: usize = W_COPIED + 8;
const W_ZERO: usize = W_COPIED + 9;
/// (`VICTORY_LEDGER_WIDE`) The list writer, and its stub's Rust function.
const W_LIST_FN: usize = W_COPIED + 10;
const W_LISTED: usize = W_COPIED + 11;
/// (Round 17) The slab block pool's pop, and its stub's Rust function.
const W_SLOT_FN: usize = W_COPIED + 12;
const W_SLOTTED: usize = W_COPIED + 13;
/// (Round 17b) The palette filler's memcpy thunk, and its stub's Rust function.
const W_PAL_FN: usize = W_COPIED + 14;
const W_PAL_TOLD: usize = W_COPIED + 15;
/// (Round 19) Block pool A's pop (the generic 0x1401377e0), and its stub's Rust function.
const W_SLOT_A_FN: usize = W_COPIED + 16;
const W_SLOTTED_A: usize = W_COPIED + 17;
/// (Round 31, `VICTORY_TOLD_FFX`) The FidelityFX DLL's copy stubs: their bounds (the whole address space), their
/// Rust function, and the three functions' real addresses (`memcpy`, `memmove`, `memset`).
const W_FFX_LO: usize = W_COPIED + 18;
const W_FFX_HI: usize = W_COPIED + 19;
const W_FFX_COPIED: usize = W_COPIED + 20;
const W_FFX_REAL: usize = W_COPIED + 21;
/// (Round 31, `VICTORY_TOLD_POOL_WRITERS` bit 1) The third allocator core (`pooltable::third_core`).
const W_CORE3: usize = W_COPIED + 24;
/// (U2, `VICTORY_SUBRENDER_TELL`) Subrender 0x1435a3b80, and its stub's Rust function.
const W_SUB_FN: usize = W_COPIED + 25;
const W_SUB_TOLD: usize = W_COPIED + 26;

/// (U2, upload hooks item 3, `VICTORY_SUBRENDER_TELL=verify`) Subrender (0x1435a3b80, one caller: the call at
/// 0x140013a73) writes, after its last write-back (0x1435a4a2c, `[block, end)`), a 0x5c-byte record at
/// `[ctx+0x60] = end` inside the block it allocated at 0x1435a3d12 (site 0x1435a3d17), and its second top block
/// (`[ctx+0x88]`, `[ctx+0x90]` bytes, site 0x1435a41e3) is written back on one path only (0x1435a46d2). Its call goes
/// to a stub that calls it as it was called (the fifth argument copied) and then tells both ranges after their bytes.
/// `verify`: told for `VICTORY_DE_AFTER=verify`'s set only (never published), so that a verify run without those two
/// sites in `VICTORY_DE_AFTER_KEEP` shows whether they could leave the list.
fn subrender_asked() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_SUBRENDER_TELL").is_ok_and(|v| v.trim() == "verify");
        if on {
            tracing::info!("ledger: Subrender's record and second block told at its return (VICTORY_SUBRENDER_TELL=verify, U2 item 3): for DE_AFTER verify's set only");
        }
        on
    })
}
const SUB_FN: usize = 0x1_435a_3b80;
const SUB_CALL: usize = 0x1_4001_3a73;
/// Tells since the line: calls, record bytes, second-block bytes.
static SUB_N: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// For machine code: Subrender returned; `ctx` its first argument.
pub extern "system" fn victory_subrender_done(ctx: usize) {
    let _ = std::panic::catch_unwind(|| {
        if ctx == 0 || !deafter::verifying() {
            return;
        }
        // SAFETY: Subrender's batch context, which it has just used (plain fields).
        let (base, rec, blk, len) = unsafe {
            (
                ((ctx + 0x58) as *const usize).read_volatile(),
                ((ctx + 0x60) as *const usize).read_volatile(),
                ((ctx + 0x88) as *const usize).read_volatile(),
                ((ctx + 0x90) as *const u32).read_volatile() as usize,
            )
        };
        SUB_N[0].fetch_add(1, Relaxed);
        // Block 1's written part and the record after it (U2, after up-devsub-s-ow: the record alone left ~0.37 KiB a
        // frame of 0x1435a3d17's bytes untold): `[ctx+0x58], [ctx+0x60] + 0x5c)`, as Subrender stores them.
        if rec != 0 && base != 0 && rec >= base && rec - base < 1 << 20 {
            deafter::covered(base, rec + 0x5c - base, AFTER, wide::SRC_OTHER);
            SUB_N[1].fetch_add((rec + 0x5c - base) as u64, Relaxed);
        }
        if blk != 0 && (1..=1 << 20).contains(&len) {
            deafter::covered(blk, len, AFTER, wide::SRC_OTHER);
            SUB_N[2].fetch_add(len as u64, Relaxed);
        }
    });
}

/// Subrender's call (runtime) and Subrender (runtime), if the call is `E8` to it and its entry is as read
/// (`push r15 .. push rbx; sub rsp, 0xf8`).
fn subrender_call(image: usize) -> Option<(usize, usize)> {
    const PREFERRED: usize = 0x1_4000_0000;
    let (call, f) = (SUB_CALL - PREFERRED + image, SUB_FN - PREFERRED + image);
    // SAFETY: the title's own code, mapped and readable.
    let (c, e) = unsafe { ((call as *const [u8; 5]).read_unaligned(), (f as *const [u8; 19]).read_unaligned()) };
    let rel = i32::from_le_bytes([c[1], c[2], c[3], c[4]]) as i64;
    let entry = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xf8, 0x00, 0x00, 0x00];
    (c[0] == 0xe8 && (call as i64 + 5 + rel) as usize == f && e == entry).then_some((call, f))
}

/// (U2) The Subrender stub's counts, for the DE_AFTER line.
pub(super) fn subrender_counts() -> (u64, u64, u64) {
    (SUB_N[0].swap(0, Relaxed), SUB_N[1].swap(0, Relaxed), SUB_N[2].swap(0, Relaxed))
}

/// The stub the call of Subrender goes to: called with its arguments (`rcx` the batch context, `rdx`, `r8`, `r9`,
/// the fifth at `[rsp+0x28]`); it calls Subrender with the same (the fifth copied into its own frame), then
/// `victory_subrender_done(ctx)`, and returns Subrender's `rax`.
fn subrender_stub(at: usize) -> Vec<u8> {
    // stub-bytes-begin: subrender
    let mut code: Vec<u8> = vec![
        0x48, 0x83, 0xec, 0x38, // 00 sub rsp, 0x38
        0x48, 0x89, 0x4c, 0x24, 0x30, // 04 mov [rsp+0x30], rcx (the context)
        0x48, 0x8b, 0x44, 0x24, 0x60, // 09 mov rax, [rsp+0x60] (the fifth)
        0x48, 0x89, 0x44, 0x24, 0x20, // 0e mov [rsp+0x20], rax
        0xff, 0x15, 0, 0, 0, 0, // 13 call [rip+subrender]
        0x48, 0x89, 0x44, 0x24, 0x28, // 19 mov [rsp+0x28], rax
        0x48, 0x8b, 0x4c, 0x24, 0x30, // 1e mov rcx, [rsp+0x30]
        0xff, 0x15, 0, 0, 0, 0, // 23 call [rip+done]
        0x48, 0x8b, 0x44, 0x24, 0x28, // 29 mov rax, [rsp+0x28]
        0x48, 0x83, 0xc4, 0x38, // 2e add rsp, 0x38
        0xc3, // 32 ret
    ];
    // stub-bytes-end
    wide::fix_words(&mut code, at, &[(0x15, 0x19, W_SUB_FN), (0x25, 0x29, W_SUB_TOLD)]);
    code
}

/// [`subrender_stub`]'s unwind information: `UWOP_ALLOC_SMALL` of 0x38 at 4.
const SUB_UNWIND: [u8; 8] = [0x01, 0x04, 0x01, 0x00, 0x04, 0x02 | ((0x38 - 8) / 8) << 4, 0x00, 0x00];

/// (Round 31) `VICTORY_TOLD_POOL_WRITERS=<bits>` (default 0): the title's writers of persistent pool blocks that the
/// re-bind tell found rewritten, told at the write. Bit 1: the third allocator core's blocks (0x144d9f450: the small
/// records 0x140188430 fills), told as the pool's two cores' blocks are.
pub(crate) fn pool_writers() -> u32 {
    static W: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *W.get_or_init(|| {
        let w = std::env::var("VICTORY_TOLD_POOL_WRITERS").ok().and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0);
        if w != 0 {
            tracing::info!(bits = w, "ledger: the title's pool writers told at the write (VICTORY_TOLD_POOL_WRITERS, round 31; bit 1 the third allocator core 0x144d9f450)");
        }
        w
    })
}
/// (Round 11, review 1) Whether every hook of the pool's is in: the allocator entries, the three
/// imports and the stubs' unwind information. Mode 1 waits for it.
static POOL_HOOKS: AtomicBool = AtomicBool::new(false);
/// Where the stubs' words are (0: no stubs).
static WORDS: AtomicUsize = AtomicUsize::new(0);

/// The copy stubs' bounds: all exempt memory between them.
fn bounds_changed() {
    let words = WORDS.load(Acquire);
    if words == 0 {
        return;
    }
    let (mut lo, mut hi) = (0..count()).map(range).fold((usize::MAX, 0), |(lo, hi), (a, b)| (lo.min(a), hi.max(b)));
    // (`VICTORY_LEDGER_WIDE`) And D and E: the stubs test the outer bounds, `told` cuts to the ranges.
    if let Some((a, b)) = wide::bounds() {
        (lo, hi) = (lo.min(a), hi.max(b));
    }
    // SAFETY: the stubs' words, in a read-write page of ours that is never freed.
    unsafe {
        (*((words + 8 * W_LO) as *const AtomicU64)).store(lo as u64, SeqCst);
        (*((words + 8 * W_HI) as *const AtomicU64)).store(hi as u64, SeqCst);
    }
}

/// A stub for an import of `memcpy`, `memmove` or `memset` (the title's
/// import table slot points at it). A destination (`rcx`) whose range (`r8`
/// bytes) does not meet `[lo, hi)` goes on at once: a tail jump to the
/// function the slot named before, with every argument register and the stack
/// as they came (the stub is never on the stack then). One that meets it is
/// called through (round 13, review 5): the function runs with `rcx`, `rdx`
/// and `r8` as they came and `rsp % 16 == 8`, then `copied(rcx, r8)` tells the
/// destination after its bytes are in, and the function's `rax` is returned.
/// Placed `at` bytes into the page, the function in word `real`.
///
/// The tail jump lies before the `sub rsp`, inside the declared prologue, so
/// an unwind there sees a leaf; from the `sub` on the frame is 0x38 bytes.
fn copy_stub(at: usize, real: usize) -> Vec<u8> {
    copy_stub_words(at, real, W_LO, W_HI, W_COPIED)
}

/// (Round 31) [`copy_stub`] with its bounds and its Rust function in words of its own (the FidelityFX DLL's stubs:
/// bounds the whole address space, `victory_ledger_ffx_copied`). The same bytes.
fn copy_stub_words(at: usize, real: usize, lo: usize, hi: usize, copied: usize) -> Vec<u8> {
    // stub-bytes-begin: copy
    let mut code: Vec<u8> = vec![
        0x48, 0x3b, 0x0d, 0, 0, 0, 0, // 00 cmp rcx, [rip+hi]
        0x73, 0x0d, // 07 jae 0x16
        0x4a, 0x8d, 0x04, 0x01, // 09 lea rax, [rcx+r8]
        0x48, 0x3b, 0x05, 0, 0, 0, 0, // 0d cmp rax, [rip+lo]
        0x77, 0x06, // 14 ja 0x1c
        0xff, 0x25, 0, 0, 0, 0, // 16 jmp [rip+real]
        0x48, 0x83, 0xec, 0x38, // 1c sub rsp, 0x38
        0x48, 0x89, 0x4c, 0x24, 0x20, // 20 mov [rsp+0x20], rcx
        0x4c, 0x89, 0x44, 0x24, 0x28, // 25 mov [rsp+0x28], r8
        0xff, 0x15, 0, 0, 0, 0, // 2a call [rip+real]
        0x48, 0x89, 0x44, 0x24, 0x30, // 30 mov [rsp+0x30], rax
        0x48, 0x8b, 0x4c, 0x24, 0x20, // 35 mov rcx, [rsp+0x20]
        0x48, 0x8b, 0x54, 0x24, 0x28, // 3a mov rdx, [rsp+0x28]
        0xff, 0x15, 0, 0, 0, 0, // 3f call [rip+copied]
        0x48, 0x8b, 0x44, 0x24, 0x30, // 45 mov rax, [rsp+0x30]
        0x48, 0x83, 0xc4, 0x38, // 4a add rsp, 0x38
        0xc3, // 4e ret
    ];
    // stub-bytes-end
    for (disp, next, word) in [(0x03, 0x07, hi), (0x10, 0x14, lo), (0x18, 0x1c, real), (0x2c, 0x30, real), (0x41, 0x45, copied)] {
        let d = (crate::pooltable::STUB_PAGE + 8 * word) as i64 - (at + next) as i64;
        code[disp..disp + 4].copy_from_slice(&(d as i32).to_le_bytes());
    }
    code
}

/// [`copy_stub`]'s unwind information: version 1, a prologue to the end of its
/// `sub rsp` (the compares and the tail jump before it leave the stack alone),
/// one slot (`UWOP_ALLOC_SMALL` of 0x38 bytes at offset 0x20) and its padding.
const COPY_UNWIND: [u8; 8] = [0x01, 0x20, 0x01, 0x00, 0x20, 0x02 | ((0x38 - 8) / 8) << 4, 0x00, 0x00];

/// An import of the title's that is hooked: which function (0 `memcpy`, 1
/// `memmove`, 2 `memset`), the DLL it names, and its import table slot.
struct Import {
    which: usize,
    dll: String,
    slot: usize,
}

const IMPORTED: [&str; 3] = ["memcpy", "memmove", "memset"];
/// Import slots hooked at most (one stub each).
const IMPORTS_MOST: usize = 6;

/// Whether `name` is a C runtime DLL whose `memcpy`, `memmove` and `memset`
/// are hooked.
fn crt_dll(name: &[u8]) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with(b"vcruntime") || n.starts_with(b"api-ms-win-crt-") || n == b"ucrtbase.dll" || n == b"msvcrt.dll"
}

/// The title's imports of `memcpy`, `memmove` and `memset` from the C runtime,
/// read from its import descriptors, and how the descriptors were found.
///
/// Our loader hands Windows a copy whose import directory is its empty
/// terminator (`victory_loader::prepare`: it binds the slots itself, from the
/// original bytes), and leaves the descriptors and their name tables where they
/// were, before that terminator. So a directory that begins with its
/// terminator is read backwards from it, each descriptor checked (its slots
/// inside the import address table's directory, its name a DLL's), to the
/// first that is not one; any other directory is read forwards.
fn import_slots(image: usize, end: usize) -> (Vec<Import>, &'static str) {
    let mut found = Vec::new();
    let inside = |at: usize, n: usize| at >= image && at.saturating_add(n) <= end;
    // SAFETY: the title's mapped image: every read below is checked to lie in it.
    unsafe {
        let u32_at = |at: usize| (at as *const u32).read_unaligned() as usize;
        let name_at = |at: usize| -> Vec<u8> {
            (0..64).take_while(|&i| inside(at + i, 1)).map(|i| ((at + i) as *const u8).read()).take_while(|&b| b != 0).collect()
        };
        if !inside(image + 0x3c, 4) {
            return (found, "no headers");
        }
        let nt = image + u32_at(image + 0x3c);
        let opt = nt + 24;
        if !inside(opt, 112 + 16 * 8) || (opt as *const u16).read_unaligned() != 0x20b {
            return (found, "no PE32+ optional header");
        }
        let dir = u32_at(opt + 112 + 8);
        let (iat, iat_size) = (u32_at(opt + 112 + 12 * 8), u32_at(opt + 112 + 12 * 8 + 4));
        if dir == 0 || !inside(image + dir, 20) {
            return (found, "no import directory");
        }
        let size = end - image;
        let valid = |d: usize| -> bool {
            if !inside(d, 20) {
                return false;
            }
            let (names, name, slots) = (u32_at(d), u32_at(d + 12), u32_at(d + 16));
            let slots_ok = if iat_size != 0 { (iat..iat + iat_size).contains(&slots) } else { slots != 0 && slots < size };
            if !slots_ok || slots % 8 != 0 || names >= size || names % 8 != 0 || name == 0 || name >= size {
                return false;
            }
            let n = name_at(image + name);
            !n.is_empty() && n.iter().all(|&c| c > 32 && c < 127) && n.to_ascii_lowercase().ends_with(b".dll")
        };
        let first = image + dir;
        let rewritten = u32_at(first + 12) == 0 && u32_at(first + 16) == 0;
        let (mut d, how) = if rewritten {
            let mut d = first;
            let mut k = 0;
            while k < 4096 && d >= image + 20 && valid(d - 20) {
                d -= 20;
                k += 1;
            }
            (d, "backwards from the loader's empty import directory")
        } else {
            (first, "forwards from the import directory")
        };
        while valid(d) {
            let (names, name, slots) = (u32_at(d), u32_at(d + 12), u32_at(d + 16));
            d += 20;
            let dll = name_at(image + name);
            if names == 0 || !crt_dll(&dll) {
                continue;
            }
            let mut i = 0;
            while inside(image + names + 8 * i, 8) && inside(image + slots + 8 * i, 8) {
                let e = ((image + names + 8 * i) as *const u64).read_unaligned();
                if e == 0 {
                    break;
                }
                if e >> 63 == 0 && inside(image + (e & 0x7fff_ffff) as usize + 2, 1) {
                    let symbol = name_at(image + (e & 0x7fff_ffff) as usize + 2);
                    if let Some(which) = IMPORTED.iter().position(|f| f.as_bytes() == &symbol[..])
                        && found.len() < IMPORTS_MOST
                    {
                        found.push(Import { which, dll: String::from_utf8_lossy(&dll).into_owned(), slot: image + slots + 8 * i });
                    }
                }
                i += 1;
            }
        }
        (found, how)
    }
}

/// The pointer at `slot`, an import table slot of the title's, replaced.
///
/// # Safety
/// `slot` is such a slot, eight-aligned, and `value` does what it did.
unsafe fn put_slot(slot: usize, value: usize) -> bool {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, PAGE_WRITECOPY, VirtualProtect};
    if slot % 8 != 0 {
        return false;
    }
    let mut old = 0u32;
    // SAFETY: as the caller says; the page is made writable for the store and put back.
    unsafe {
        if VirtualProtect(slot as *const _, 8, PAGE_READWRITE, &mut old) == 0
            && VirtualProtect(slot as *const _, 8, PAGE_WRITECOPY, &mut old) == 0
        {
            return false;
        }
        (*(slot as *const AtomicUsize)).store(value, SeqCst);
        let mut was = 0u32;
        VirtualProtect(slot as *const _, 8, old, &mut was);
    }
    true
}

/// Once, at the first drain that finds the pool: stubs at the title's three
/// allocator entries (each block given, `[rax, rax + size)`) and its
/// `memcpy`, `memmove` and `memset` imports (each destination in exempt
/// memory), with unwind information for each. Everything is found by its
/// bytes or by name.
fn install() {
    use windows_sys::Win32::System::Diagnostics::Debug::{FlushInstructionCache, IMAGE_RUNTIME_FUNCTION_ENTRY, RtlAddFunctionTable};
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    const ALLOC_AT: [usize; 2] = [0x000, 0x100];
    const COPY_AT: [usize; IMPORTS_MOST] = [0x200, 0x280, 0x300, 0x380, 0x400, 0x480];
    const CLWB_AT: usize = 0x500;
    const RING_AT: usize = 0x600;
    const INDEX_AT: usize = 0x680;
    const LIST_AT: usize = 0x6c0;
    // (Round 17) After the list stub's 0x47 bytes.
    const SLOT_AT: usize = 0x710;
    // (Round 17b) After the slot stub's 0x22 bytes.
    const PALETTE_AT: usize = 0x740;
    // (Round 19) After the palette stub's 0x39 bytes: block pool A's slot stub (0x22 bytes).
    const SLOT_A_AT: usize = 0x780;
    const UNWIND_AT: usize = 0x800;
    const TABLE_AT: usize = 0x900;
    // (Round 31, `VICTORY_TOLD_FFX`) The FidelityFX DLL's three copy stubs (0x4f bytes each), after the function
    // table (at most 21 entries of 12 bytes: to 0x9fc).
    const FFX_AT: [usize; 3] = [0xa00, 0xa80, 0xb00];
    // (Round 31, `VICTORY_TOLD_POOL_WRITERS` bit 1) The third allocator core's stub (0xca bytes).
    const CORE3_AT: usize = 0xc00;
    let (image, end) = crate::loadmeter::title_range();
    if image == 0 {
        return;
    }
    let allocators = crate::pooltable::allocators();
    let (slots, how) = import_slots(image, end);
    // (`VICTORY_LEDGER_WIDE`) The flush helper, the ring wrappers' calls, the index builder's call.
    let wide = if wide::asked() != OFF { wide::find() } else { None };
    // (`verify`) The title's writers of its own CPU-only records in the pool: class (a) of the misses.
    if asked().mode == VERIFY || wide::asked() == VERIFY {
        let known = crate::pooltable::bookkeeping();
        for &(a, b, what) in &known {
            tracing::info!(start = format_args!("+{:#x}", a - image), end = format_args!("+{:#x}", b - image), what, "ledger verify: bookkeeping writer, class (a)");
        }
        if known.len() != 5 {
            tracing::warn!(found = known.len(), "ledger verify: not all 5 bookkeeping writers found (2 page takes, 2 fence records, 1 slab free)");
        }
        let _ = BOOKKEEPING.set(known);
    }
    let Some(page) = crate::pooltable::stub_pages(image) else {
        tracing::warn!("ledger: no memory for the stubs near the title's image: nothing hooked");
        return;
    };
    let words = page + crate::pooltable::STUB_PAGE;
    // SAFETY: the stubs' words, in the read-write page `stub_pages` just made.
    let word = |i: usize, v: usize| unsafe { ((words + 8 * i) as *mut u64).write(v as u64) };
    word(W_WROTE, victory_ledger_wrote as *const () as usize);
    word(W_COPIED, victory_ledger_copied as *const () as usize);
    let mut code = vec![0xccu8; crate::pooltable::STUB_PAGE];
    // (offset, length, unwind codes) of each function, in order.
    let mut functions: Vec<(usize, usize, &[u8])> = Vec::new();
    let mut put = |at: usize, bytes: Vec<u8>, unwind: &'static [u8], code: &mut Vec<u8>| {
        code[at..at + bytes.len()].copy_from_slice(&bytes);
        functions.push((at, bytes.len(), unwind));
    };
    let mut cores = [0usize; 2];
    if let Some(a) = &allocators {
        cores = [a.core, a.core16];
        for (k, (&core, w)) in cores.iter().zip([W_CORE, W_CORE16]).enumerate() {
            if core != 0 {
                word(w, core);
                put(ALLOC_AT[k], crate::pooltable::make_stub(ALLOC_AT[k], w, W_WROTE), &crate::pooltable::STUB_UNWIND, &mut code);
            }
        }
    }
    let mut reals = [0usize; IMPORTS_MOST];
    for (k, import) in slots.iter().enumerate() {
        // SAFETY: an import table slot of the title's (`import_slots`), bound before the title ran.
        reals[k] = unsafe { (*(import.slot as *const AtomicUsize)).load(SeqCst) };
        if reals[k] != 0 {
            word(W_REAL + k, reals[k]);
            put(COPY_AT[k], copy_stub(COPY_AT[k], W_REAL + k), &COPY_UNWIND, &mut code);
        }
    }
    if let Some(w) = wide {
        word(W_ZERO, 0);
        word(W_FLUSHED, victory_ledger_flushed as *const () as usize);
        word(W_RINGED, victory_ledger_ring as *const () as usize);
        word(W_INDEXED, victory_ledger_index as *const () as usize);
        let zero = words + 8 * W_ZERO;
        let (slab_base, slab_size) = w.slab_slots();
        word(W_SLAB_BASE_SLOT, if slab_base != 0 { slab_base } else { zero });
        word(W_SLAB_SIZE_SLOT, if slab_size != 0 { slab_size } else { zero });
        if w.clwb != 0 {
            word(W_CLWB_RESUME, w.clwb + 5);
            put(CLWB_AT, wide::clwb_stub(CLWB_AT), &wide::CLWB_UNWIND, &mut code);
        }
        if w.ring_core != 0 && !w.ring_calls.is_empty() {
            word(W_RING_CORE, w.ring_core);
            put(RING_AT, wide::ring_stub(RING_AT), &wide::RING_UNWIND, &mut code);
        }
        if w.index_fn != 0 && w.index_call != 0 {
            word(W_INDEX_FN, w.index_fn);
            put(INDEX_AT, wide::index_stub(INDEX_AT), &wide::INDEX_UNWIND, &mut code);
        }
        if w.list_fn != 0 && w.list_call != 0 {
            word(W_LIST_FN, w.list_fn);
            word(W_LISTED, victory_ledger_list as *const () as usize);
            put(LIST_AT, wide::list_stub(LIST_AT), &wide::LIST_UNWIND, &mut code);
        }
        if w.slot_fn != 0 && w.slot_call != 0 {
            word(W_SLOT_FN, w.slot_fn);
            word(W_SLOTTED, victory_ledger_slot as *const () as usize);
            put(SLOT_AT, wide::slot_stub(SLOT_AT), &wide::SLOT_UNWIND, &mut code);
        }
        if w.slot_a_fn != 0 && w.slot_a_call != 0 {
            word(W_SLOT_A_FN, w.slot_a_fn);
            word(W_SLOTTED_A, victory_ledger_slot_a as *const () as usize);
            put(SLOT_A_AT, wide::slot_stub_words(SLOT_A_AT, W_SLOT_A_FN, W_SLOTTED_A), &wide::SLOT_UNWIND, &mut code);
        }
    }
    // (Round 17b) The palette filler's first copy, with told wc asked (or the umbrella).
    let palette = if switch_env("VICTORY_TOLD_WC").is_some_and(|v| v.trim() != "0") || ab_bit("VICTORY_TOLD_WC").is_some() {
        palette_call()
    } else {
        None
    };
    if let Some((_, thunk)) = palette {
        word(W_PAL_FN, thunk);
        word(W_PAL_TOLD, victory_ledger_palette as *const () as usize);
        put(PALETTE_AT, palette_stub(PALETTE_AT), &PALETTE_UNWIND, &mut code);
    }
    // (Round 31, `VICTORY_TOLD_POOL_WRITERS` bit 1) The third allocator core: the same stub as the pool's two cores'.
    let core3 = if pool_writers() & 1 != 0 { crate::pooltable::third_core() } else { None };
    if pool_writers() & 1 != 0 && core3.is_none() {
        tracing::warn!("ledger: VICTORY_TOLD_POOL_WRITERS bit 1: the third allocator core (0x144d9f450) not found by its bytes: not hooked");
    }
    if let Some((c3, _)) = &core3 {
        word(W_CORE3, *c3);
        put(CORE3_AT, crate::pooltable::make_stub(CORE3_AT, W_CORE3, W_WROTE), &crate::pooltable::STUB_UNWIND, &mut code);
    }
    // (U2, `VICTORY_SUBRENDER_TELL=verify`) Subrender's one call, when its bytes are as expected (0x33 bytes at 0xd00).
    const SUB_AT: usize = 0xd00;
    let sub_call = if subrender_asked() && wide.is_some() { subrender_call(image) } else { None };
    if subrender_asked() && sub_call.is_none() {
        tracing::warn!("ledger: VICTORY_SUBRENDER_TELL: Subrender's call or entry not as expected (or D and E not told): not hooked");
    }
    if let Some((_, f)) = sub_call {
        word(W_SUB_FN, f);
        word(W_SUB_TOLD, victory_subrender_done as *const () as usize);
        put(SUB_AT, subrender_stub(SUB_AT), &SUB_UNWIND, &mut code);
    }
    // (Round 31) The FidelityFX DLL's copy stubs: their real functions are written when the DLL is found (a drain on).
    let ffx_stubs = ffx::asked();
    if ffx_stubs {
        word(W_FFX_LO, 0);
        word(W_FFX_HI, usize::MAX);
        word(W_FFX_COPIED, victory_ledger_ffx_copied as *const () as usize);
        for (k, &at) in FFX_AT.iter().enumerate() {
            word(W_FFX_REAL + k, 0);
            put(at, copy_stub_words(at, W_FFX_REAL + k, W_FFX_LO, W_FFX_HI, W_FFX_COPIED), &COPY_UNWIND, &mut code);
        }
    }
    WORDS.store(words, Release);
    bounds_changed();
    // Unwind information and the function table, after the code.
    let mut table: Vec<IMAGE_RUNTIME_FUNCTION_ENTRY> = Vec::new();
    for (i, &(at, len, unwind)) in functions.iter().enumerate() {
        let info = UNWIND_AT + 8 * i;
        code[info..info + unwind.len()].copy_from_slice(unwind);
        let mut f = IMAGE_RUNTIME_FUNCTION_ENTRY { BeginAddress: at as u32, EndAddress: (at + len) as u32, ..Default::default() };
        f.Anonymous.UnwindInfoAddress = info as u32;
        table.push(f);
    }
    let table_bytes = table.len() * size_of::<IMAGE_RUNTIME_FUNCTION_ENTRY>();
    // SAFETY: our page, read-write until the protection below; the table is plain data.
    let (executable, registered) = unsafe {
        std::ptr::copy_nonoverlapping(table.as_ptr().cast::<u8>(), code.as_mut_ptr().add(TABLE_AT), table_bytes);
        std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
        let mut old = 0u32;
        let executable = VirtualProtect(page as *const _, crate::pooltable::STUB_PAGE, PAGE_EXECUTE_READ, &mut old) != 0;
        FlushInstructionCache(GetCurrentProcess(), page as *const _, crate::pooltable::STUB_PAGE);
        (executable, executable && !table.is_empty() && RtlAddFunctionTable((page + TABLE_AT) as *const IMAGE_RUNTIME_FUNCTION_ENTRY, table.len() as u32, page as u64))
    };
    if !executable {
        tracing::warn!("ledger: the stubs' page could not be made executable: nothing hooked");
        return;
    }
    // (Round 13, review 8) Without unwind information a walk through a stub (exception dispatch, the meters'
    // stack walks) would take garbage frames: nothing is hooked then, in verify too.
    if !registered && !table.is_empty() {
        tracing::warn!("ledger: the stubs' unwind information could not be registered: nothing hooked");
        return;
    }
    // The code and its words are in: the title's code goes there from now on.
    let (mut entries, mut redirected) = (0, 0);
    if let Some(a) = &allocators {
        for &(at, core) in &a.entries {
            entries += 1;
            let k = if core == a.core { 0 } else { 1 };
            if cores[k] != 0 && crate::pooltable::redirect(at, page + ALLOC_AT[k]) {
                redirected += 1;
            }
        }
    }
    if ffx_stubs {
        ffx::stubs_ready(words, FFX_AT.map(|at| page + at), W_FFX_REAL);
    }
    if let Some((c3, entries3)) = &core3 {
        let done = entries3.iter().filter(|&&at| crate::pooltable::redirect(at, page + CORE3_AT)).count();
        tracing::info!(
            core = format_args!("+{:#x}", c3 - image),
            entries = entries3.len(),
            redirected = done,
            entry = format_args!("+{:#x}", entries3[0] - image),
            "ledger: the third allocator core's entries hooked (VICTORY_TOLD_POOL_WRITERS bit 1, round 31): each block it gives is told as the pool's are"
        );
    }
    let mut imports = 0;
    let mut hooked = [false; 3];
    for (k, import) in slots.iter().enumerate() {
        // SAFETY: the slot named that function, and the stub ends in a jump to it.
        let done = reals[k] != 0 && unsafe { put_slot(import.slot, page + COPY_AT[k]) };
        if done {
            imports += 1;
            hooked[import.which] = true;
        }
        tracing::info!(
            function = IMPORTED[import.which],
            dll = %import.dll,
            slot = format_args!("+{:#x}", import.slot - image),
            bound = format_args!("{:#x}", reals[k]),
            hooked = done,
            "ledger: import slot"
        );
    }
    tracing::info!(
        stubs = format_args!("{page:#x}"),
        core = format_args!("+{:#x}", cores[0].saturating_sub(image)),
        core16 = format_args!("+{:#x}", cores[1].saturating_sub(image)),
        entries,
        redirected,
        imports_found = slots.len(),
        imports,
        found = how,
        unwind = registered,
        "ledger: the title's allocator entries and memcpy/memmove/memset imports hooked (VICTORY_LEDGER)"
    );
    // (`VICTORY_LEDGER_WIDE`) The flush helper's first instruction, the wrappers' calls of the core, the
    // index builder's call: to the stubs.
    if let Some(w) = wide {
        let clwb = w.clwb != 0 && crate::pooltable::entry_jump(w.clwb, 5, page + CLWB_AT);
        let rings = if w.ring_core != 0 { w.ring_calls.iter().filter(|&&at| crate::pooltable::redirect_call(at, page + RING_AT)).count() } else { 0 };
        let index = w.index_fn != 0 && w.index_call != 0 && crate::pooltable::redirect_call(w.index_call, page + INDEX_AT);
        let list = w.list_fn != 0 && w.list_call != 0 && crate::pooltable::redirect_call(w.list_call, page + LIST_AT);
        // (Round 17) The slab block pool's one pop call, for its filler's inline stores.
        let slot = w.slot_fn != 0 && w.slot_call != 0 && crate::pooltable::redirect_call(w.slot_call, page + SLOT_AT);
        // (Round 19) Block pool A's one pop call, for its filler's inline stores (0x14374b700).
        let slot_a = w.slot_a_fn != 0 && w.slot_a_call != 0 && crate::pooltable::redirect_call(w.slot_a_call, page + SLOT_A_AT);
        tracing::info!(
            clwb,
            ring_calls = rings,
            index,
            list,
            slot,
            slot_a,
            slot_a_told = wide::slot_a_telling(),
            "ledger wide: the flush helper, the ring wrappers' calls of the core (2 expected), the D index builder's call, the \
             list writer's call, (round 17) the slab block pool's pop call and (round 19) block pool A's pop call hooked \
             (VICTORY_LEDGER_WIDE)"
        );
        // (`1`) Only with every producer in (the imports' among them: the slabs' copies go by `memcpy`; round 17:
        // the slab block pool's filler 0x143747670, whose inline stores nothing else tells).
        // (Round 19) And block pool A's filler 0x14374b700, the same: fail closed without its pop's hook.
        wide::hooks_in(clwb && rings == 2 && index && list && slot && slot_a && hooked == [true; 3] && w.gpu_sites_all());
        if !slot_a {
            tracing::warn!("ledger wide: block pool A's pop call (0x14374b765, round 19) not hooked: VICTORY_LEDGER_WIDE=1 stays off");
        }
        if !w.gpu_sites_all() {
            tracing::warn!("ledger wide: not all 6 GPU-output allocation sites found: VICTORY_LEDGER_WIDE=1 stays off");
        }
        if !clwb || rings != 2 || !index || !list || !slot || !slot_a {
            tracing::warn!("ledger wide: not every wide hook is in: what is not hooked is not told, and verify counts it missed");
        }
    }
    // (U2, `VICTORY_SUBRENDER_TELL=verify`) Subrender's call to its stub.
    if let Some((call, _)) = sub_call {
        let done = crate::pooltable::redirect_call(call, page + SUB_AT);
        tracing::info!(hooked = done, call = format_args!("+{:#x}", call - image), "ledger: Subrender's call to its stub (VICTORY_SUBRENDER_TELL=verify, U2 item 3)");
    }
    // (Round 17b) The palette filler's first copy to its stub.
    if let Some((call, _)) = palette {
        let done = crate::pooltable::redirect_call(call, page + PALETTE_AT);
        told::PALETTE_HOOKED.store(done, Relaxed);
        tracing::info!(
            hooked = done,
            call = format_args!("+{:#x}", call - image),
            "told: the wc palette filler's copies told at write (round 17b): the first memcpy (0x14429aa85) through a stub, \
             exactly after its bytes (noted, not asked); the second (0x14429aabc) from the first's registers, before its bytes"
        );
    }
    POOL_HOOKS.store(allocators.is_some() && redirected == 3 && hooked == [true; 3] && registered, Relaxed);
    if allocators.is_none() || redirected != 3 || hooked != [true; 3] {
        tracing::warn!(
            "ledger: not every hook found (3 allocator entries, 3 imports expected): what is not hooked is not told, \
             and verify counts it missed"
        );
    }
}
