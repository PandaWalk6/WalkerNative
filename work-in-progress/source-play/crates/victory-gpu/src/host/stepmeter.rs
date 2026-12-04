//! (Submit work, diagnostics) "The lists' steps" by step kind: how many, the submitting thread's wall time in each
//! (and of it the refreshes and fills the step flushed first), and the bytes the CPU read and wrote in the in-place
//! wc arena (`VICTORY_WC_INPLACE=1`: card memory, uncached for reads). One line per frame-rate line, beside
//! `split_line`'s. The arms that already timed themselves (copies, fills) reuse that time; the others take two
//! clock reads a step (a few hundred steps a frame).

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

pub(super) const COPY: usize = 0;
pub(super) const FILL: usize = 1;
pub(super) const FILL_WIDE: usize = 2;
pub(super) const PLACED_CARD: usize = 3;
pub(super) const PLACED: usize = 4;
pub(super) const TITLE_COPY: usize = 5;
pub(super) const RUN: usize = 6;
pub(super) const HOST: usize = 7;
pub(super) const GPU_WRITE: usize = 8;
pub(super) const TEXTURE: usize = 9;
pub(super) const PLANE: usize = 10;
pub(super) const PRELUDE_FILLS: usize = 11;
pub(super) const PRELUDE: usize = 12;
/// The last fills and the fills' check after the lists' loop.
pub(super) const TAIL: usize = 13;
/// Every `run_deferred` call whole (wall), for what the kinds leave out.
pub(super) const ALL: usize = 14;
/// Textures brought up to date one by one (`Batch::refresh_textures`), wherever a flush asked for it.
pub(super) const TEXTURES_REFRESHED: usize = 15;
/// A prelude's driver calls: its allocator reset (or not, `VICTORY_PRELUDE_KEEP`), its list reset, its recording,
/// its close.
pub(super) const PRELUDE_ALLOCATOR_RESET: usize = 16;
pub(super) const PRELUDE_ALLOCATOR_KEPT: usize = 17;
pub(super) const PRELUDE_LIST_RESET: usize = 18;
pub(super) const PRELUDE_RECORD: usize = 19;
pub(super) const PRELUDE_CLOSE: usize = 20;
/// Timed in processor ticks (`rdtsc`, a few ns a read: there are ~30,000 a frame), converted with `run_deferred`'s own
/// ns/tick: refresh steps of host copies, of title memory in place (`Shadow::in_place`), those skipped
/// (`VICTORY_IP_SKIP_REFRESH`), the fills noted, `ledger::ffx_unskip` inside `Batch::add`.
pub(super) const T_REFRESH: usize = 21;
pub(super) const T_REFRESH_IP: usize = 22;
pub(super) const T_REFRESH_SKIPPED: usize = 23;
pub(super) const T_FILL_NOTED: usize = 24;
pub(super) const T_FFX_UNSKIP: usize = 25;
/// `run_deferred` whole, in ticks (the conversion).
pub(super) const T_ALL: usize = 26;
const KINDS: usize = 27;

const NAMES: [&str; KINDS] = [
    "copies on the CPU",
    "fills",
    "fills noted for the batch",
    "placed copies into the arena (card only)",
    "placed copies",
    "title copies of ours (deferred work)",
    "other deferred work",
    "host steps",
    "GPU writes (flush one, snapshot)",
    "texture steps",
    "planes",
    "preludes with card fills",
    "preludes without",
    "the tail (last fills, fills' check)",
    "run_deferred whole",
    "textures refreshed one by one",
    "prelude: allocator reset",
    "prelude: allocator kept",
    "prelude: list reset",
    "prelude: recording",
    "prelude: close",
    "refresh steps of host copies (batched)",
    "refresh steps of title memory in place (batched)",
    "refresh steps of title memory in place (skipped)",
    "fills noted (ticks)",
    "ledger::ffx_unskip in Batch::add",
    "run_deferred whole (ticks)",
];

/// The processor's tick counter (for the hot steps).
#[inline(always)]
pub(super) fn tsc() -> u64 {
    // SAFETY: rdtsc has no preconditions on x86-64.
    unsafe { core::arch::x86_64::_rdtsc() }
}

/// A hot step of `kind` took `ticks`.
#[inline(always)]
pub(super) fn tick(kind: usize, ticks: u64) {
    N[kind][0].fetch_add(1, Relaxed);
    N[kind][1].fetch_add(ticks, Relaxed);
}

/// Per kind: steps, wall ns, of it ns in refreshes/fills flushed first, arena bytes read by the CPU, arena bytes
/// written by the CPU, bytes the step moved.
static N: [[AtomicU64; 6]; KINDS] = [const { [const { AtomicU64::new(0) }; 6] }; KINDS];

/// The refresh and fill clocks of `host.rs` (SPLIT 6 + 7) now: what a step flushed is the difference.
#[inline]
pub(super) fn flushed_ns() -> u64 {
    super::SPLIT[6].load(Relaxed) + super::SPLIT[7].load(Relaxed)
}

/// A step of `kind` took `ns`, `nested` of it in flushes; it read `read` and wrote `wrote` bytes of the arena and
/// moved `bytes`.
#[inline]
pub(super) fn add(kind: usize, ns: u64, nested: u64, read: u64, wrote: u64, bytes: u64) {
    let n = &N[kind];
    n[0].fetch_add(1, Relaxed);
    n[1].fetch_add(ns, Relaxed);
    if nested != 0 {
        n[2].fetch_add(nested, Relaxed);
    }
    if read != 0 {
        n[3].fetch_add(read, Relaxed);
    }
    if wrote != 0 {
        n[4].fetch_add(wrote, Relaxed);
    }
    if bytes != 0 {
        n[5].fetch_add(bytes, Relaxed);
    }
}

/// Bytes of `[at, at + len)` in the in-place arena (0 when it is not live).
#[inline]
pub(super) fn arena(at: usize, len: usize) -> u64 {
    crate::wcinplace::overlap(at, len) as u64
}

/// The line (per frame), counters zeroed.
pub(super) fn line(frames: f64) {
    if frames <= 0.0 {
        return;
    }
    let mut parts = Vec::new();
    let all: Vec<Vec<u64>> = N.iter().map(|k| k.iter().map(|c| c.swap(0, Relaxed)).collect()).collect();
    // ns a tick: run_deferred's wall ns over its ticks.
    let per_tick = if all[T_ALL][1] != 0 { all[ALL][1] as f64 / all[T_ALL][1] as f64 } else { 0.0 };
    for (kind, name) in NAMES.iter().enumerate() {
        let v = &all[kind];
        if v[0] == 0 || kind == T_ALL {
            continue;
        }
        if (T_REFRESH..T_ALL).contains(&kind) {
            parts.push(format!(
                "{name}: {:.1} in {:.2} ms",
                v[0] as f64 / frames,
                v[1] as f64 * per_tick / 1e6 / frames
            ));
            continue;
        }
        if kind == TEXTURES_REFRESHED {
            parts.push(format!(
                "{name}: {:.1} times, {:.1} textures, in {:.2} ms",
                v[0] as f64 / frames,
                v[5] as f64 / frames,
                v[1] as f64 / 1e6 / frames
            ));
            continue;
        }
        parts.push(format!(
            "{name}: {:.1} in {:.2} ms (refreshes/fills first {:.2}), arena read {:.1} KB written {:.1} KB, moved {:.1} KB",
            v[0] as f64 / frames,
            v[1] as f64 / 1e6 / frames,
            v[2] as f64 / 1e6 / frames,
            v[3] as f64 / 1024.0 / frames,
            v[4] as f64 / 1024.0 / frames,
            v[5] as f64 / 1024.0 / frames,
        ));
    }
    tracing::info!("the lists' steps by kind per frame (VICTORY submit work): {}", parts.join("; "));
}
