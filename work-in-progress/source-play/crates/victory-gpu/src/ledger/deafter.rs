//! (`VICTORY_DE_AFTER`, engineer U2, the upload hooks' first hook: `fault-sites/upload-hooks.md` 3) E's ring
//! allocations told after their bytes, not at the allocation.
//!
//! Without it an allocation of ring entries 1-3 (region E) is told by the ring stub before the title fills it and is
//! published for `hold()` submissions' drains (6), so every copy re-reads it six times to catch the fill; the tells
//! after the fill (the CLWB helper 0x144e4b670, the copy imports) that fall inside the thread's last block are left out
//! as covered by that hold. Yet the title writes back every byte of E it filled: its CLWB helper runs right after each
//! top's fill and once a frame over each entry's used bottom (job 0x142678250), and each write-back is told after its
//! bytes.
//!
//! - unset or `0`: off.
//! - `verify`: publication as off. Beside it, at each drain, E's ring allocations go into a set "allocated, not yet
//!   written back"; every tell after the bytes (or at the write) into E drained takes its bytes out of it, the ones
//!   left out inside the thread's last block too (pushed for this alone with [`ONLY`], never published). A run a wide
//!   take finds CHANGED in that set is a MISS: with `1` that copy would have kept the old bytes at that submission.
//!   Lines every 5 s: the misses (age of the allocation, how late its write-back came, samples with the allocation
//!   site with `VICTORY_LEDGER_ALLOC_SITES=1` and the copy), how soon allocations are written back. A take reads all
//!   of C, D and E that is told (one raw view), so the bytes of a frame still being filled are taken before the
//!   title's write-back at that frame's end; misses are split: in the used span of their entry's current copy (that
//!   frame still running), or AFTER THEIR FRAME (the copy flipped away, or outside the used span): the risk of `1`.
//! - `1`: E's ring allocations are not told (counted), so nothing holds them, and the tells after their bytes are
//!   never left out as inside the thread's last block (an allocation not told is never that block). The sites of
//!   `VICTORY_DE_AFTER_KEEP` ([`kept`]; by default the two the open-world verify found partly never written back) keep
//!   today's hold, and stay out of `verify`'s set, which then measures `1` as it is. With `VICTORY_AB`
//!   naming `VICTORY_DE_AFTER` (diagnostics builds) it goes by the phase.
//!
//! Only while D and E less their holes are told (`VICTORY_LEDGER_WIDE=1` on). Decided at each drain; the title's
//! threads read the mode at each allocation and tell.

use super::*;
use std::collections::{BTreeMap, HashMap};

/// An entry's second word (bit 55): pushed for `verify`'s set alone, never published (a tell after the bytes that
/// today is left out inside the thread's last block).
pub(super) const ONLY: u64 = 1 << 55;

fn asked() -> u8 {
    static ASKED: OnceLock<u8> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let v = if ab_bit("VICTORY_DE_AFTER").is_some() {
            ON
        } else {
            match switch_env("VICTORY_DE_AFTER").as_deref().map(str::trim) {
                Some("verify") => VERIFY,
                Some("1") => ON,
                _ => OFF,
            }
        };
        if v != OFF {
            tracing::info!(
                mode = v,
                "ledger: VICTORY_DE_AFTER asked (1 on, 2 verify; upload hooks, engineer U2): E's ring allocations told after their bytes, while D and E are told"
            );
        }
        v
    })
}

/// The mode until the next drain ([`decide`]).
static MODE: AtomicU8 = AtomicU8::new(OFF);

#[inline]
pub(super) fn on() -> bool {
    MODE.load(Relaxed) == ON
}

#[inline]
pub(super) fn verifying() -> bool {
    MODE.load(Relaxed) == VERIFY
}

/// At each drain, after D and E's mode: `wide_on`, whether D and E less their holes are told now.
pub(super) fn decide(wide_on: bool) {
    let asked = asked();
    if asked == OFF {
        return;
    }
    let want = if !wide_on {
        OFF
    } else if asked == VERIFY {
        VERIFY
    } else if ab_pick("VICTORY_DE_AFTER").unwrap_or(true) {
        ON
    } else {
        OFF
    };
    let was = MODE.swap(want, SeqCst);
    if was != want {
        tracing::info!(was, now = want, "ledger: VICTORY_DE_AFTER mode (0 off, 1 on, 2 verify)");
    }
}

// ---- Counters (title threads and the drain).

const C_LEFT: usize = 0;
const C_LEFT_BYTES: usize = 1;
const C_ONLY: usize = 2;
const C_ONLY_BYTES: usize = 3;
const C_ONLY_LOST: usize = 4;
const C_INTO: usize = 5;
const C_INTO_BYTES: usize = 6;
const C_MISS_BYTES: usize = 7;
const C_MISS_RUNS: usize = 8;
const C_MET: usize = 9;
const C_MET_BYTES: usize = 10;
const C_UNCHECKED: usize = 11;
const C_NEVER_BYTES: usize = 12;
const C_MISS_NEVER: usize = 13;
const C_AGED_BYTES: usize = 14;
const C_MISS_CUR_BYTES: usize = 15;
const C_MISS_CUR_RUNS: usize = 16;
const C_KEPT: usize = 17;
const C_KEPT_BYTES: usize = 18;
/// Missed pieces' bytes never written back (all sites outside the kept list).
const C_MISS_NEVER_BYTES: usize = 19;
const NC: usize = 20;
/// Buckets of drains: 0, 1, 2, 3, 4-6, 7-16, 17+.
const NB: usize = 7;
static C: [AtomicU64; NC] = [const { AtomicU64::new(0) }; NC];
/// Bytes written back, by drains since their allocation.
static BACK: [AtomicU64; NB] = [const { AtomicU64::new(0) }; NB];
/// Misses (runs), by the allocation's age in drains at the take.
static MISS_AGE: [AtomicU64; NB] = [const { AtomicU64::new(0) }; NB];
/// Missed allocations' pieces, by drains from the (first) miss to their write-back.
static MISS_LATE: [AtomicU64; NB] = [const { AtomicU64::new(0) }; NB];

fn bucket(d: u64) -> usize {
    match d {
        0..=3 => d as usize,
        4..=6 => 4,
        7..=16 => 5,
        _ => 6,
    }
}

#[inline]
fn c(i: usize, v: u64) {
    C[i].fetch_add(v, Relaxed);
}

/// (`1`, the ring stub) An allocation of E left untold.
pub(super) fn left_out(size: usize) {
    c(C_LEFT, 1);
    c(C_LEFT_BYTES, size as u64);
}

/// (`1`, the ring stub) An allocation of E from a kept site: told at the allocation and held, as today.
pub(super) fn kept_told(size: usize) {
    c(C_KEPT, 1);
    c(C_KEPT_BYTES, size as u64);
}

/// (U2, uploads-3) `VICTORY_DE_AFTER_KEEP`: the allocation sites (the title's static return addresses of the ring
/// wrappers' callers, comma-separated, `0x` hex) whose E allocations keep today's hold under `1` and stay out of
/// `verify`'s set. Unset: `0x1435a3d17,0x14325f24b,0x144e31ddb,0x1435a41e3`, the sites the verify runs found partly
/// never written back with changed bytes among them (city, open world, prison). `none`: no site kept.
fn keep_list() -> &'static [usize] {
    static LIST: OnceLock<Vec<usize>> = OnceLock::new();
    LIST.get_or_init(|| {
        // (U2) The list the verify runs proved for the city, the open world and the prison (upload-hooks.md 4.3, 4.4, 4.9).
        let v = std::env::var("VICTORY_DE_AFTER_KEEP").unwrap_or_else(|_| "0x1435a3d17,0x14325f24b,0x144e31ddb,0x1435a41e3".into());
        let list: Vec<usize> = v
            .split(',')
            .filter_map(|s| {
                let s = s.trim();
                usize::from_str_radix(s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s), 16).ok()
            })
            .collect();
        if asked() != OFF {
            let named: Vec<String> = list.iter().map(|s| format!("{s:#x}")).collect();
            tracing::info!(
                kept = %if named.is_empty() { "none".to_string() } else { named.join(",") },
                "ledger: VICTORY_DE_AFTER_KEEP: these allocation sites keep today's hold under 1 and stay out of verify's set"
            );
        }
        list
    })
}

/// Whether the allocation site (a return address in the running title) is a kept one.
#[inline]
pub(super) fn kept(site: usize) -> bool {
    let list = keep_list();
    if list.is_empty() {
        return false;
    }
    let base = crate::loadmeter::title_range().0;
    base != 0 && site >= base && list.contains(&(site - base + 0x1_4000_0000))
}

/// (`verify`, `told_src`) A tell after the bytes (or at the write) left out inside the thread's last block: its parts
/// in E pushed with [`ONLY`], for the set alone.
pub(super) fn covered(at: usize, len: usize, kind: u64, src: u64) {
    wide::each_told(at, len, |a, b| {
        if !wide::in_e(a) {
            return;
        }
        if push(a, (b - a).min(u32::MAX as usize) as u64 | kind | ONLY | src << SRC_SHIFT) {
            c(C_ONLY, 1);
            c(C_ONLY_BYTES, (b - a) as u64);
        } else {
            // A full ring: kept aside for the next drain (a lost one would read as never written back).
            c(C_ONLY_LOST, 1);
            let mut v = ONLY_ASIDE.lock().unwrap_or_else(|e| e.into_inner());
            if v.len() < 1 << 18 {
                v.push((a, b));
            }
        }
    });
}

/// (`verify`) Tells for the set that found their thread's ring full.
static ONLY_ASIDE: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

// ---- (`verify`) By allocation site (`VICTORY_LEDGER_ALLOC_SITES=1`), bytes since the last line.

const S_ALLOC: usize = 0;
/// Superseded or aged out, never written back.
const S_NEVER: usize = 1;
/// Bytes that differed at a take (misses).
const S_MISS: usize = 2;
/// Of them after their frame.
const S_MISS_AFTER: usize = 3;
/// Missed pieces' bytes: never written back.
const S_MISS_NEVER: usize = 4;
/// Missed pieces' bytes: written back later, and of them 7 or more drains after the miss.
const S_MISS_BACK: usize = 5;
const S_MISS_BACK7: usize = 6;
const NS: usize = 7;
static SITES: Mutex<Option<HashMap<usize, [u64; NS]>>> = Mutex::new(None);

fn site_add(site: usize, i: usize, v: u64) {
    let mut g = SITES.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashMap::new).entry(site).or_default()[i] += v;
}

// ---- `verify`: the set of E's ring allocations not yet written back.

/// A piece of an allocation not yet written back: its end, the drain that took its allocation, the drain of its
/// first miss + 1 (0: none), and its allocation site's return address (0: unknown).
struct Piece {
    end: usize,
    drain: u64,
    missed: AtomicU64,
    site: usize,
}

#[derive(Default)]
struct Set {
    pieces: BTreeMap<usize, Piece>,
    /// The tells after the bytes of the drain before (sorted, joined): an allocation drained one drain after its
    /// write-back (its thread's ring read before its push, the writer's after) is taken out by them too.
    before: Vec<(usize, usize)>,
}

static SET: RwLock<Option<Set>> = RwLock::new(None);

/// Drains a piece is kept at most before it counts as never written back (about 25 frames).
const AGE_MOST: u64 = 400;

/// Why a piece leaves the set.
#[derive(Clone, Copy, PartialEq)]
enum Out {
    Written,
    Superseded,
    Aged,
}

fn out(drain: u64, now: u64, missed: u64, site: usize, bytes: usize, why: Out) {
    match why {
        Out::Written => {
            BACK[bucket(now.saturating_sub(drain))].fetch_add(bytes as u64, Relaxed);
            if missed != 0 {
                let late = now.saturating_sub(missed - 1);
                MISS_LATE[bucket(late)].fetch_add(1, Relaxed);
                site_add(site, S_MISS_BACK, bytes as u64);
                if late >= 7 {
                    site_add(site, S_MISS_BACK7, bytes as u64);
                }
            }
        }
        Out::Superseded | Out::Aged => {
            c(if why == Out::Aged { C_AGED_BYTES } else { C_NEVER_BYTES }, bytes as u64);
            site_add(site, S_NEVER, bytes as u64);
            if missed != 0 {
                c(C_MISS_NEVER, 1);
                c(C_MISS_NEVER_BYTES, bytes as u64);
                site_add(site, S_MISS_NEVER, bytes as u64);
            }
        }
    }
}

/// `[a, b)` taken out of the set.
fn remove(s: &mut BTreeMap<usize, Piece>, a: usize, b: usize, now: u64, why: Out) {
    if a >= b {
        return;
    }
    // A piece that begins below `a` and reaches into it: cut at `a`.
    let left = s.range(..a).next_back().filter(|(_, p)| p.end > a).map(|(&k, p)| (k, p.end, p.drain, p.missed.load(Relaxed), p.site));
    if let Some((k, end, drain, missed, site)) = left {
        if let Some(p) = s.get_mut(&k) {
            p.end = a;
        }
        out(drain, now, missed, site, end.min(b) - a, why);
        if end > b {
            s.insert(b, Piece { end, drain, missed: AtomicU64::new(missed), site });
        }
    }
    let inside: Vec<usize> = s.range(a..b).map(|(&k, _)| k).collect();
    for k in inside {
        if let Some(p) = s.remove(&k) {
            let missed = p.missed.load(Relaxed);
            out(p.drain, now, missed, p.site, p.end.min(b) - k, why);
            if p.end > b {
                s.insert(b, Piece { end: p.end, drain: p.drain, missed: AtomicU64::new(missed), site: p.site });
            }
        }
    }
}

/// (`verify`, the drain) Its E ring allocations (`alloc`, as told, each with its site) into the set, then the tells
/// after the bytes or at the write into E (`after`, with those of the drain before and those kept aside) out of it.
pub(super) fn drained(now: u64, mut alloc: Vec<(usize, usize)>, mut after: Vec<(usize, usize)>) {
    after.append(&mut ONLY_ASIDE.lock().unwrap_or_else(|e| e.into_inner()));
    alloc.retain(|r| r.0 < r.1);
    alloc.sort_unstable();
    join(&mut after, 0);
    let sites: Vec<usize> = alloc.iter().map(|r| wide::alloc_site_raw(r.0)).collect();
    let mut guard = SET.write().unwrap_or_else(|e| e.into_inner());
    let set = guard.get_or_insert_with(Set::default);
    for (&(a, b), &site) in alloc.iter().zip(&sites) {
        // (uploads-3) A kept site's allocation keeps the hold under `1`: it cannot be missed there.
        if kept(site) {
            kept_told(b - a);
            continue;
        }
        c(C_INTO, 1);
        c(C_INTO_BYTES, (b - a) as u64);
        site_add(site, S_ALLOC, (b - a) as u64);
        remove(&mut set.pieces, a, b, now, Out::Superseded);
        set.pieces.insert(a, Piece { end: b, drain: now, missed: AtomicU64::new(0), site });
    }
    if !alloc.is_empty() {
        let before = std::mem::take(&mut set.before);
        for &(a, b) in &before {
            remove(&mut set.pieces, a, b, now, Out::Written);
        }
    }
    for &(a, b) in &after {
        remove(&mut set.pieces, a, b, now, Out::Written);
    }
    set.before = after;
    if now % 64 == 0 {
        let old: Vec<(usize, usize)> = set.pieces.iter().filter(|(_, p)| now.saturating_sub(p.drain) > AGE_MOST).map(|(&k, p)| (k, p.end)).collect();
        for (a, b) in old {
            remove(&mut set.pieces, a, b, now, Out::Aged);
        }
    }
}

/// Samples of misses since the last line: after their frame (up to 8), and in their frame's used span (up to 3).
static SAMPLES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static SAMPLES_CUR: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// (`verify`, a wide take's compare) `[at, at + title.len())` read (`title`) against the copy's CPU side before the
/// put (`held`); `runs` (offset, length) what differs. The bytes that really differ inside the set are misses.
pub(crate) fn compared(at: usize, title: &[u8], held: &[u8], runs: &[(usize, usize)], copy: (usize, usize)) {
    let guard = SET.read().unwrap_or_else(|e| e.into_inner());
    let Some(set) = guard.as_ref() else {
        return;
    };
    if set.pieces.is_empty() {
        return;
    }
    let now = DRAIN_NO.load(Relaxed);
    for &(o, len) in runs {
        let (x, y) = (at + o, at + o + len);
        let first = set.pieces.range(..x).next_back().filter(|(_, p)| p.end > x).map(|(&k, _)| k).unwrap_or(x);
        for (&k, p) in set.pieces.range(first..y) {
            let (p0, p1) = (k.max(x), p.end.min(y));
            if p0 >= p1 {
                continue;
            }
            c(C_MET, 1);
            c(C_MET_BYTES, (p1 - p0) as u64);
            let differ = (p0..p1).filter(|&i| title.get(i - at) != held.get(i - at)).count();
            if differ == 0 {
                continue;
            }
            let age = now.saturating_sub(p.drain);
            c(C_MISS_BYTES, differ as u64);
            c(C_MISS_RUNS, 1);
            MISS_AGE[bucket(age)].fetch_add(1, Relaxed);
            // In the used span of its entry's current copy: its frame is still being filled (the title writes it back at
            // its end); elsewhere: its copy's frame has flipped away, or it lies outside this frame's used span.
            let current = matches!(wide::ring_place(p0), Some((_, _, _, _, 0 | 1)));
            if current {
                c(C_MISS_CUR_BYTES, differ as u64);
                c(C_MISS_CUR_RUNS, 1);
            }
            site_add(p.site, S_MISS, differ as u64);
            if !current {
                site_add(p.site, S_MISS_AFTER, differ as u64);
            }
            let _ = p.missed.compare_exchange(0, now + 1, Relaxed, Relaxed);
            let mut s = (if current { &SAMPLES_CUR } else { &SAMPLES }).lock().unwrap_or_else(|e| e.into_inner());
            if s.len() < if current { 3 } else { 8 } {
                s.push(format!(
                    "{}{p0:#x}+{:#x} ({differ} B differ) in {}, allocated {age} drains ago, {}; copy {:#x}+{:#x}",
                    if current { "[frame still filled] " } else { "[AFTER ITS FRAME] " },
                    p1 - p0,
                    wide::ring_place_name(p0),
                    wide::alloc_site(p0).unwrap_or_else(|| "site: VICTORY_LEDGER_ALLOC_SITES=1 names it".into()),
                    copy.0,
                    copy.1 - copy.0,
                ));
            }
        }
    }
}

/// (`verify`, a wide take with no compare: a copy taken whole, mapped or a section member) Its runs' bytes in the set
/// cannot be judged: counted.
pub(crate) fn unchecked(runs: &[(usize, usize)]) {
    let guard = SET.read().unwrap_or_else(|e| e.into_inner());
    let Some(set) = guard.as_ref() else {
        return;
    };
    for &(x, y) in runs {
        let first = set.pieces.range(..x).next_back().filter(|(_, p)| p.end > x).map(|(&k, _)| k).unwrap_or(x);
        for (&k, p) in set.pieces.range(first..y) {
            c(C_UNCHECKED, p.end.min(y).saturating_sub(k.max(x)) as u64);
        }
    }
}

static LAST_FRAME: AtomicU64 = AtomicU64::new(0);

/// Every 5 s from the drain.
pub(super) fn line() {
    if asked() == OFF {
        return;
    }
    let frame = crate::frame::current();
    let frames = frame.saturating_sub(LAST_FRAME.swap(frame, Relaxed)).max(1) as f64;
    let v: [u64; NC] = std::array::from_fn(|i| C[i].swap(0, Relaxed));
    let take = |a: &[AtomicU64; NB]| -> [u64; NB] { std::array::from_fn(|i| a[i].swap(0, Relaxed)) };
    let (back, age, late) = (take(&BACK), take(&MISS_AGE), take(&MISS_LATE));
    let kib = |b: u64| b as f64 / 1024.0 / frames;
    let list = |h: &[u64; NB], f: &dyn Fn(u64) -> String| -> String {
        ["0", "1", "2", "3", "4-6", "7-16", "17+"].iter().zip(h).map(|(n, &x)| format!("{n} {}", f(x))).collect::<Vec<_>>().join(", ")
    };
    // By allocation site: the 16 with the most bytes never written back (missed or not) or missed, all in bytes over
    // these 5 s: "site <name> alloc A never N miss M missafter F missnever MN missback MB missback7 M7".
    let sites = SITES.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
    let mut sites: Vec<(usize, [u64; NS])> = sites.into_iter().collect();
    sites.sort_unstable_by_key(|(_, s)| (std::cmp::Reverse(s[S_MISS_NEVER]), std::cmp::Reverse(s[S_NEVER] + s[S_MISS])));
    let by_site: Vec<String> = sites
        .iter()
        .take(16)
        .map(|(site, s)| {
            format!(
                "site {} alloc {} never {} miss {} missafter {} missnever {} missback {} missback7 {}",
                wide::site_name(*site),
                s[S_ALLOC],
                s[S_NEVER],
                s[S_MISS],
                s[S_MISS_AFTER],
                s[S_MISS_NEVER],
                s[S_MISS_BACK],
                s[S_MISS_BACK7]
            )
        })
        .collect();
    if !by_site.is_empty() {
        tracing::info!(
            "ledger DE_AFTER verify by allocation site, last 5 s, {frames:.0} frames ({} sites; bytes): {}",
            sites.len(),
            by_site.join("; ")
        );
    }
    let sub = super::subrender_counts();
    let mut samples = std::mem::take(&mut *SAMPLES.lock().unwrap_or_else(|e| e.into_inner()));
    samples.extend(std::mem::take(&mut *SAMPLES_CUR.lock().unwrap_or_else(|e| e.into_inner())));
    let (pieces, held) = {
        let guard = SET.read().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().map_or((0, 0), |s| (s.pieces.len(), s.pieces.iter().map(|(&k, p)| p.end - k).sum::<usize>()))
    };
    tracing::info!(
        "ledger DE_AFTER (mode {}; 1 on, 2 verify), last 5 s, {frames:.0} frames: MISSES {} B in {} runs (allocation age at the take, drains: {}); \
         of them in the used span of their entry's current copy (its frame still being filled) {} B in {} runs, the rest (AFTER ITS FRAME: \
         copy flipped away or outside the used span) {} B in {} runs; \
         missed pieces later written back after (drains from the miss): {}; never written back {}; the takes' changed runs that met the set {} \
         ({} B compared byte by byte); runs not checkable (taken without a compare) {} B; E ring allocations into the set {:.0} a frame \
         ({:.1} KiB); written back (KiB a frame) after drains {}; superseded unwritten {:.1} KiB a frame, aged out ({} drains) {:.1}; set now \
         {} pieces ({:.1} KiB); tells after the bytes left out inside the thread's last block, pushed for this check {:.0} a frame ({:.1} KiB, \
         {} lost to a full ring); MISSED THEN NEVER WRITTEN BACK {} B; kept sites (VICTORY_DE_AFTER_KEEP, held as today, out of \
         the set) {:.0} a frame ({:.1} KiB); `1`: E ring allocations not told {:.0} a frame ({:.1} KiB); Subrender told at its return \
         (VICTORY_SUBRENDER_TELL=verify) {:.0} calls a frame, block 1 with its record {:.1} KiB, second block {:.1} KiB; samples: {}",
        MODE.load(Relaxed),
        v[C_MISS_BYTES],
        v[C_MISS_RUNS],
        list(&age, &|x| x.to_string()),
        v[C_MISS_CUR_BYTES],
        v[C_MISS_CUR_RUNS],
        v[C_MISS_BYTES] - v[C_MISS_CUR_BYTES].min(v[C_MISS_BYTES]),
        v[C_MISS_RUNS] - v[C_MISS_CUR_RUNS].min(v[C_MISS_RUNS]),
        list(&late, &|x| x.to_string()),
        v[C_MISS_NEVER],
        v[C_MET],
        v[C_MET_BYTES],
        v[C_UNCHECKED],
        v[C_INTO] as f64 / frames,
        kib(v[C_INTO_BYTES]),
        list(&back, &|x| format!("{:.1}", kib(x))),
        kib(v[C_NEVER_BYTES]),
        AGE_MOST,
        kib(v[C_AGED_BYTES]),
        pieces,
        held as f64 / 1024.0,
        v[C_ONLY] as f64 / frames,
        kib(v[C_ONLY_BYTES]),
        v[C_ONLY_LOST],
        v[C_MISS_NEVER_BYTES],
        v[C_KEPT] as f64 / frames,
        kib(v[C_KEPT_BYTES]),
        v[C_LEFT] as f64 / frames,
        kib(v[C_LEFT_BYTES]),
        sub.0 as f64 / frames,
        kib(sub.1),
        kib(sub.2),
        if samples.is_empty() { "none".to_string() } else { samples.join("; ") },
    );
}
