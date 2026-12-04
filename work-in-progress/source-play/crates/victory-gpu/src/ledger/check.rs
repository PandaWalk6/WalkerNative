//! (Round 16; round 17) `VICTORY_TOLD_CHECK=1` (diagnostics builds): the correctness gate of every told mode.
//!
//! At each submission, after its refreshes (the told paths have synced what they know of), every
//! `VICTORY_TOLD_CHECK_EVERY`-th range a draw of it binds (vertex, index, root views, tables, indirect arguments:
//! `crate::host::REFRESH_KINDS`) is compared byte for byte, title memory against its copy's CPU side, up to
//! `VICTORY_TOLD_CHECK_KB` KiB a submission (256 KiB of a range at most, at a rotating offset). A difference is a
//! range the GPU may read stale, unless:
//! - a shader write is pending there (the copy's CPU side is not the title's by design);
//! - shaders' writes landed in its page in the last 2 frames (a copy-back: the card holds them);
//! - the title's buffer copy of this submission writes it (the card's copy step brings it);
//! - its part was told since this submission's drain (written after the drain: the next drain takes it);
//!   (round 34) these "let-offs" are not stale by the count but **count against the gate**: the line `told check gate
//!   (round 34) ...: PASS|FAIL = stale ranges N + LET OFF M` (round 33's headless guard hid behind 27,688 of them);
//! - (round 17) it is the title's own bookkeeping, dead to the GPU (`super::dead_bytes`): a pool page's trailer,
//!   a freed slab slot's free link (the slot's in-use byte is 0), a block pool's free-list link.
//!
//! (Round 17) What is left is judged by its class:
//! - **Told classes** (wc, own, views: tells at lock windows' ends, at landings): counted at once. A late tell there
//!   is a stale bind (round 15's palette).
//! - **Ledger classes** (pool, D, E, the slabs; and the old path, the holes): their tells come after the write in the
//!   writer's own thread (the flush helper, memcpy, the list writer, the index builder) or at the allocation just
//!   before its fill, with the hold (the allocators, the ring, the slab slot pop). The drain of a submission runs on
//!   our thread after the title's submit call, so a write the title finished before that call was told before the
//!   drain and is taken by the refreshes. A difference after the refreshes is then a write that finished after
//!   them: memory the title is filling for a later list (the bound range is wider than what the draws read: a
//!   ring, a whole slab pool bound as one view), not a stale read, if a later drain takes it. So each such
//!   difference is **looked at again** `hold() + 2` drains later: taken by then, it was in flight (counted apart);
//!   still different with nothing to take, it is **stale** (counted, with its block's tell history, its ring
//!   allocation with `VICTORY_LEDGER_ALLOC_SITES=1`, and its slab slot).
//!
//! A wc difference puts its blocks into the wc retained set at once. Every 5 s: `told check (VICTORY_TOLD_CHECK=1,
//! round 17) ...: stale ranges N (0 is the goal) ...`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Acquire, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, Weak};

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_TOLD_CHECK").is_ok_and(|v| matches!(v.trim(), "1" | "all"));
        if on && all() {
            tracing::info!(
                relook_after_drains = relook_after(),
                "told: check on, every bound range (VICTORY_TOLD_CHECK=all, round 19): each submission's refreshed ranges merged per copy and compared whole, every one (no 1-in-N sampling, no per-submission budget, no 256 KiB cap), window copies too (round 18c left them out); slab runs judged by the pool that really holds them (round 19: block pools A and B known, no pool's map read past its end); slow on purpose: a gate, not for timing"
            );
        } else if on {
            tracing::info!(
                every = every(),
                kib_a_submission = budget() >> 10,
                relook_after_drains = relook_after(),
                "told: check on (VICTORY_TOLD_CHECK=1, round 17b: slab runs judged slot by slot at the check): bound ranges compared with the title's bytes after \
                 their submission's refreshes; the ledger classes' differences looked at again some drains later \
                 (taken by then: in flight; still different: stale); the line \"told check\" every 5 s, its stale \
                 ranges 0 is the goal"
            );
        }
        on
    })
}

/// (Round 19) `VICTORY_TOLD_CHECK=all`: every bound range, whole, windows too.
pub(crate) fn all() -> bool {
    static ALL: OnceLock<bool> = OnceLock::new();
    *ALL.get_or_init(|| std::env::var("VICTORY_TOLD_CHECK").is_ok_and(|v| v.trim() == "all"))
}

fn every() -> u64 {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_TOLD_CHECK_EVERY").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(4).max(1))
}

fn budget() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_TOLD_CHECK_KB").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(2048) << 10)
}

/// (Round 34) `VICTORY_TOLD_CHECK_HOT=1` (with the check; default off): every bound wc range's parts told since the
/// drain or in a lock window (open at the drain or live now) compared whole at every submission, beside the 1-in-N
/// sample. Round 33's headless guard was such bytes (the readers' askings delivered them; `LIVE_WINDOWS` and mode 3
/// did not), and the sample never met them in 70 windows.
fn hot() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_TOLD_CHECK_HOT").is_ok_and(|v| v.trim() == "1"))
}

/// (Round 34) Whether the submission should take the hot snapshots ([`hot_snapshot`]).
pub(crate) fn hot_wanted() -> bool {
    on() && hot()
}

/// (Round 34) The hot pieces of the submission being prepared, and the title's bytes in them just before (`0`) and
/// just after (`1`) its write-watch asking (`watch::ask_once`): (copy, from, to, offset into the snapshots).
struct Snap {
    pieces: Vec<(usize, usize, usize, usize)>,
    a: Vec<u8>,
    b: Vec<u8>,
    /// The budget cut the hot parts short (the rest not judged: the gate fails on wc let-offs then).
    truncated: bool,
    /// Pieces from here on are the headless guard's record ring (the named regression).
    ring_from: usize,
}
thread_local! {
    /// Per submitting thread: the check runs on the thread that took the snapshots.
    static SNAP: std::cell::RefCell<Option<Snap>> = const { std::cell::RefCell::new(None) };
}

/// (Round 34, `Host::submit`, `VICTORY_TOLD_CHECK_HOT=1`) `phase` 0 just before the submission's write-watch asking:
/// its bound wc ranges' hot parts found, the title's bytes there kept; 1 just after it: kept again. At the check a
/// difference whose bytes were the same in both and are unchanged now was in title memory before the asking and never
/// reached the copy: **stale, definitely** (the copy mode's contract: what is there at the asking is taken). One
/// written during or after the asking is the copy mode's own race with the title (let off, counted apart).
pub(crate) fn hot_snapshot(phase: u8, refreshes: &[(Arc<crate::shadow::Shadow>, usize, usize)]) {
    SNAP.with_borrow_mut(|g| hot_snapshot_in(g, phase, refreshes));
}

fn hot_snapshot_in(g: &mut Option<Snap>, phase: u8, refreshes: &[(Arc<crate::shadow::Shadow>, usize, usize)]) {
    if phase == 0 {
        let live = super::told::wc_windows_now();
        let mut pieces: Vec<(usize, usize, usize, usize)> = Vec::new();
        let mut seen: std::collections::HashSet<(usize, usize, usize)> = std::collections::HashSet::new();
        let mut total = 0usize;
        let mut truncated = false;
        'all: for (s, at, len) in refreshes {
            if super::told::region_class(*at) != Some("wc") {
                continue;
            }
            for (x, y) in super::told::wc_hot(*at, *at + *len, &live) {
                if seen.insert((Arc::as_ptr(s) as usize, x, y)) {
                    let n = (y - x).min(hot_budget() - total);
                    if n < y - x {
                        truncated = true;
                    }
                    if n == 0 {
                        break 'all;
                    }
                    pieces.push((Arc::as_ptr(s) as usize, x, x + n, total));
                    total += n;
                }
            }
        }
        // (Round 34, the named regression) Round 33's headless guard: the job tree's 0x74-byte records (0x1416ef290;
        // Ghidra findings 2 Q1, checked in the exe: 0x1416ef933 stores the base in [0x1484063d8], 0x1416ef93a the u16
        // count in [0x14840d918]). Its written part `[base, base + count * 0x74)`, where this submission binds it, is
        // compared at every submission, hot or not, and counted apart.
        let ring_from = pieces.len();
        let (t0, t1) = crate::loadmeter::title_range();
        if t0 != 0 && t1 > t0 + 0x840_d920 {
            // SAFETY: the title's image is mapped whole; .data globals, read as the told path reads its own.
            let (base, count) = unsafe { (((t0 + 0x840_63d8) as *const u64).read_volatile() as usize, ((t0 + 0x840_d918) as *const u16).read_volatile() as usize) };
            let (u, v) = (base, base + count * 0x74);
            if base != 0 && count != 0 {
                for (s, at, len) in refreshes {
                    let (x, y) = ((*at).max(u), (*at + *len).min(v));
                    if x < y && seen.insert((Arc::as_ptr(s) as usize, x, y | 1 << 63)) {
                        pieces.push((Arc::as_ptr(s) as usize, x, y, total));
                        total += y - x;
                    }
                }
            }
        }
        let mut a = vec![0u8; total];
        for &(_, x, y, o) in &pieces {
            crate::host::copy_mapped(a[o..].as_mut_ptr(), x as *const u8, y - x, false);
        }
        *g = Some(Snap { pieces, a, b: Vec::new(), truncated, ring_from });
    } else if let Some(s) = g.as_mut() {
        s.b = vec![0u8; s.a.len()];
        for &(_, x, y, o) in &s.pieces {
            crate::host::copy_mapped(s.b[o..].as_mut_ptr(), x as *const u8, y - x, false);
        }
    }
}

/// (Round 34) `VICTORY_TOLD_CHECK_HOT_KB` (default 16384): the hot compares' bytes a submission at most.
fn hot_budget() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_TOLD_CHECK_HOT_KB").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(16384) << 10)
}

/// (Round 17) Drains before a ledger class's difference is looked at again: past the hold, so that a tell at
/// allocation still held has been taken, plus two.
fn relook_after() -> u64 {
    super::hold() as u64 + 2
}

const STEP_MOST: usize = 256 << 10;
const KINDS: usize = 10;
/// (Round 17) Differences waiting to be looked at again, at most. (Round 19) More with `all`.
const RELOOK_MOST: usize = 2048;
const RELOOK_MOST_ALL: usize = 1 << 16;
/// (Round 32) Drains before a wc difference let off as written after the drain is looked at again: past its lock
/// window's unlock (the frame-start lock is held about a frame, ~17 drains on the prison save).
const WC_RELOOK_AFTER: u64 = 32;

/// What bound each refresh queued while the check is on: (copy, address, bytes) to its kind.
static BOUND: Mutex<Option<HashMap<(usize, usize, usize), u8>>> = Mutex::new(None);
const BOUND_MOST: usize = 1 << 18;

/// (`HostList::defer_refresh`, a new refresh) `kind` bound `[at, at + len)` of copy `copy`.
pub(crate) fn bound(copy: usize, at: usize, len: usize, kind: u8) {
    // (Round 32, `VICTORY_PROBE_SPAN`) What binds a range of the probed width with no kind ("other"): our stack, once.
    if crate::lockmeter::probe_span_width() == Some(len as u64) && kind >= 9 {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::info!(
                at = format_args!("{at:#x}"),
                len = format_args!("{len:#x}"),
                stack = %std::backtrace::Backtrace::force_capture(),
                "told check: a range of the probed width bound with no kind (\"other\"), our stack (VICTORY_PROBE_SPAN, round 32)"
            );
        }
    }
    let mut m = BOUND.lock().unwrap_or_else(|e| e.into_inner());
    let m = m.get_or_insert_with(HashMap::new);
    if m.len() >= BOUND_MOST {
        m.clear();
    }
    m.insert((copy, at, len), kind);
}

/// (Round 17) A ledger class's difference, to be looked at again.
struct Relook {
    /// The copy, by id and span. (Round 19) Held weakly and looked at again itself (`Shadow::told_check`), windows
    /// too: round 17's look through the buffer table found no window, and a copy let go of meanwhile is not read.
    copy: Weak<crate::shadow::Shadow>,
    id: u64,
    span: (u64, u64),
    p: usize,
    q: usize,
    drain: u64,
    class: &'static str,
    kind: u8,
    /// The title's bytes' digest at the check.
    digest: u64,
    /// The last segment that told its block, at the check.
    seq: Option<u64>,
    /// (Round 17b) Its slab slot's in-use byte at the check (`None`: not in a slab pool with a map).
    used_at_check: Option<bool>,
    /// (Round 30b) The bound range the difference was found in.
    bound: (usize, usize),
    /// (Round 30b) The ledger's drain at the check, and whether this is the second look.
    ledger_drain: u64,
    again: bool,
    /// (Round 31, `VICTORY_TOLD_FFX`) The FidelityFX DLL's last tell over the difference at the check, and the tells'
    /// number at the submission's drain.
    ffx: (Option<u64>, u64),
}

/// (Round 17b) A run in a slab pool with an in-use map, cut at its slots to the bytes that differ in each, with each
/// slot's in-use byte read now, at the check. (Round 19) `super::wide::slab_cut`: only inside a pool's own slots, block
/// pools A and B known (round 17b judged block pool A's slots by E pool 3's map, read past its end: dead).
fn slab_pieces(p: usize, q: usize, lo: usize, title: &[u8], held: &[u8]) -> Vec<(usize, usize, Option<bool>)> {
    super::wide::slab_cut(p, q, lo, title, held).into_iter().map(|(a, b, used, _)| (a, b, used)).collect()
}

#[derive(Default)]
struct State {
    since: Option<(std::time::Instant, u64)>,
    counter: u64,
    steps: u64,
    sampled: u64,
    bytes: u64,
    ns: u64,
    skipped: HashMap<&'static str, u64>,
    shader: u64,
    landed: u64,
    copied_into: u64,
    after: u64,
    differ: u64,
    untaken: u64,
    by_class: HashMap<&'static str, (u64, u64)>,
    by_kind: [u64; KINDS],
    by_age: [u64; 5],
    samples: Vec<String>,
    /// (Round 32, `VICTORY_PROBE_SPAN`) The starts of the copies of the probed span seen (named once each).
    span_seen: Vec<(u64, u64)>,
    /// (Round 32, `VICTORY_PROBE_SPAN`) Per wc stale field (address): the title's and the copy's 4 bytes when first and
    /// last seen, and the times seen (whether the title's bytes move while the copy's stay).
    wc_fields: HashMap<usize, ([u8; 4], [u8; 4], [u8; 4], [u8; 4], u32)>,
    /// (Round 32, `VICTORY_PROBE_SPAN`) wc differences looked at again `relook_after()` drains on: (copy, p, q, the
    /// check's drain, the title's bytes' digest at the check).
    /// (Round 32) Also every wc difference let off as written after the drain (the last field `true`), looked at
    /// [`WC_RELOOK_AFTER`] drains on. The fourth field: the drain it is due at.
    wc_relook: Vec<(Weak<crate::shadow::Shadow>, usize, usize, u64, u64, bool)>,
    /// (Round 32) Of them: taken by the copy since, still different with the title's bytes as they were (lost), the
    /// title wrote them again, not looked at (copy gone or not comparable); `[1]`: of the let-off ones.
    wc_again: [[u64; 4]; 2],
    /// (Round 32) wc differences at the check in a lock window locked since the last drain, in one locked before it,
    /// in none.
    wc_window: [u64; 3],
    /// (Round 34) Differences let off as "written after the drain" (told since it: a told class's block told since
    /// this submission's drain, FFX's tell since it, a wc lock window locked since it), by why. They are bound by this
    /// submission and its copy did not hold the title's bytes after its refreshes; nothing of ours writes the copy's
    /// sends for it after the check (the check runs before them, on the same thread), so the card reads the older
    /// bytes unless its draws do not read these. That is not provable from a bound view: **each counts against the
    /// gate** (round 33: 27,688 of them hid the headless guard in `r33-h1-prison`; the control 0). Each is also looked
    /// at again [`WC_RELOOK_AFTER`] drains on (`wc_relook`, last field `true`; `wc_again[1]`): whether the copy took
    /// the bytes by then at all (still different with the title's bytes as they were: lost for later readers too).
    let_off: u64,
    let_off_by: HashMap<&'static str, u64>,
    /// (Round 34, `VICTORY_TOLD_CHECK_HOT=1`) wc hot pieces compared whole, their bytes, pieces left (budget), and the
    /// stale or let-off ranges they found.
    hot: [u64; 4],
    /// (Round 34) Hot differences written during or after the asking (the copy mode's race; not failing).
    hot_race: u64,
    /// (Round 34, the named regression) The headless guard's record ring: pieces compared, STALE (definite), written
    /// during or after the asking, bytes compared.
    ring: [u64; 4],
    /// (Round 17) The title's bookkeeping in dead bytes, by what.
    dead: HashMap<&'static str, u64>,
    /// (Round 17) Ledger classes' differences queued, taken by the time they were looked at again (in flight),
    /// told and still to be taken then (in flight too), dropped (too many queued), and by class those in flight.
    queued: u64,
    in_flight: u64,
    dropped: u64,
    in_flight_by: HashMap<&'static str, u64>,
    /// (Round 17) Of the stale: the title's bytes changed since the check (an untold writer still at it), and
    /// their blocks told since the check (told, but not these bytes).
    rewritten: u64,
    told_since: u64,
    /// (Round 30, `VICTORY_LEDGER_SUBMIT_TELL`) Of the stale: in a pool part told at its list's submission (or by the
    /// bound guard) before the check, so written after that submission (the title rewriting after submit: a hazard of
    /// its own, counted apart and not let off).
    after_submit: u64,
    /// (Round 30b) Of the stale: found in a bound range wider than a pool page (128 KiB).
    wide_bound: u64,
    /// (Round 30b) Differences looked at once more: their part was told at a list's submission since the check.
    again: u64,
    /// (Round 17) Kept across submissions: the differences to look at again, and the compare buffers.
    relook: Vec<Relook>,
    subs: u64,
    title: Vec<u8>,
    held: Vec<u8>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn age_bucket(age: Option<u32>) -> usize {
    match age {
        None => 4,
        Some(0..=1) => 0,
        Some(2..=6) => 1,
        Some(7..=64) => 2,
        Some(_) => 3,
    }
}

const AGES: [&str; 5] = ["told at the drain before it (taken by it)", "2-6 drains/segments", "7-64", "more", "never told / not kept"];

/// The class at `p`, and the drains since its part's last tell where a told class keeps it.
fn class_at(p: usize) -> (&'static str, Option<u32>) {
    if let Some(c) = super::told::check_class(p) {
        return c;
    }
    if super::on() && (0..super::count()).map(super::range).any(|(a, b)| (a..b).contains(&p)) {
        return ("pool", None);
    }
    if super::wide::on() && super::wide::first_meeting(p, p + 1).is_some() {
        return match super::wide::region_of(p) {
            Some(0) => ("D", None),
            Some(2) => ("slabs", None),
            _ => ("E", None),
        };
    }
    // (Round 17) The holes apart from the rest of the old path: D's fixed region and entries 0, 4 and 5 stay on
    // the old path by design (guards and the kernel at each submission).
    if super::wide::bounds().is_some_and(|(a, b)| (a..b).contains(&p)) {
        return ("D/E hole (old path by design)", None);
    }
    // (Round 31, `VICTORY_TOLD_FFX=1`) A page the FidelityFX DLL's copies told.
    if super::ffx::told_ever(p, p + 1) {
        return (FFX_CLASS, None);
    }
    ("old path", None)
}

/// (Round 31) The class of the FidelityFX DLL's told pages (the old path's copies, its copies told).
const FFX_CLASS: &str = "FFX upload (old path, told)";

/// Whether a class is a ledger class (its differences are looked at again before they count).
fn ledger_class(class: &str) -> bool {
    !matches!(class, "wc" | "own" | "views")
}

/// (Round 17) The last segment that told `p`'s 64 KiB block, and the last segment now, for the pool's and D's and
/// E's blocks.
fn block_seq(p: usize) -> Option<(u64, u64)> {
    let k = if super::on() && super::exempt_any(p, p + 1) { super::B_POOL } else if super::wide::exempt_contains(p) { super::B_WIDE } else { return None };
    let bl = super::BLOCKS[k].get()?;
    if !(bl.base..bl.end).contains(&p) {
        return None;
    }
    let now = if k == super::B_POOL { super::SEQ.load(Acquire) } else { super::wide::seq_now() };
    Some((bl.seq[(p - bl.base) / super::BLOCK].load(Acquire), now))
}

fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// (Round 17) Where a stale range came from, for its sample: its block's tell history, its ring allocation (with
/// `VICTORY_LEDGER_ALLOC_SITES=1`) and its slab slot.
fn history(p: usize, seq_then: Option<u64>) -> String {
    let mut out = String::new();
    if let Some((seq, now)) = block_seq(p) {
        if seq == 0 {
            out.push_str(", its block never told");
        } else {
            out.push_str(&format!(", its block last told {} segments before", now.saturating_sub(seq)));
        }
        if seq_then.is_some_and(|t| seq > t) {
            out.push_str(" (told since the check: not these bytes)");
        }
    }
    if let Some(site) = super::wide::alloc_site(p) {
        out.push_str(&format!(", {site}"));
    }
    if let Some((pool, slot, elem, used)) = super::wide::slab_slot(p) {
        out.push_str(&format!(
            ", {pool} slot {slot:#x}+{elem:#x} (+{:#x} in it){}",
            p - slot,
            match used {
                Some(true) => ", in use",
                Some(false) => ", free",
                None => "",
            }
        ));
    }
    out
}

/// (Round 20, the card check) The class of `p` and its history, as a stale sample names them.
pub(super) fn tags(p: usize) -> (&'static str, String) {
    (class_at(p).0, history(p, None))
}

/// (Round 34) A difference let off as written after the drain: counted against the gate ([`State::let_off`]), named
/// in the samples, and queued to be looked at again [`WC_RELOOK_AFTER`] drains on.
#[allow(clippy::too_many_arguments)]
fn let_off_note(st: &mut State, s: &Arc<crate::shadow::Shadow>, p: usize, q: usize, lo: usize, title: &[u8], drain: u64, why: &'static str) {
    st.let_off += 1;
    *st.let_off_by.entry(why).or_insert(0) += 1;
    let o = p.saturating_sub(lo);
    let dg = digest(title.get(o..o + (q - p)).unwrap_or(&[]));
    if st.wc_relook.len() < 4096 {
        st.wc_relook.push((Arc::downgrade(s), p, q, drain + WC_RELOOK_AFTER, dg, true));
    }
    if st.samples.len() < 8 {
        st.samples.push(format!("{p:#x}+{:#x} LET OFF ({why}; copy #{} {:#x}+{:#x}; counts against the gate)", q - p, s.id(), s.span().0, s.span().1));
    }
}

/// (`Host::submit`, after the last refreshes) The submission's refreshes, and the title memory its buffer copies
/// write (`Step::Copy` destinations).
pub(crate) fn submission(refreshes: &[(Arc<crate::shadow::Shadow>, usize, usize)], copies_into: &[(usize, usize)]) {
    let began = std::time::Instant::now();
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(State::default);
    let frame = crate::frame::current();
    // (Round 17) The check's own clock: one a submission (each has its drain), so that it runs without the ledger
    // too (the old path's control run).
    st.subs += 1;
    let drain = st.subs;
    let since = *st.since.get_or_insert((began, frame));
    let kinds: Vec<u8> = {
        let mut m = BOUND.lock().unwrap_or_else(|e| e.into_inner());
        let m = m.get_or_insert_with(HashMap::new);
        refreshes.iter().map(|(s, a, l)| m.remove(&(Arc::as_ptr(s) as usize, *a, *l)).unwrap_or(9)).collect()
    };
    // (Round 32, `VICTORY_PROBE_SPAN=<bytes>`) The copies of exactly that span: named once each (where the title put
    // them, in which order), the first 4 kept in the F23 writer probe (every round: who writes them).
    if let Some(w) = crate::lockmeter::probe_span_width() {
        for ((s, a, l), &k) in refreshes.iter().zip(&kinds) {
            let (start, len) = s.span();
            if len != w || st.span_seen.iter().any(|e| e.1 == s.id()) || st.span_seen.len() >= 64 {
                continue;
            }
            let new_start = !st.span_seen.iter().any(|e| e.0 == start);
            st.span_seen.push((start, s.id()));
            let kept = new_start && st.span_seen.len() <= 4 && crate::lockmeter::probe_span_arm();
            if kept {
                crate::lockmeter::probe_keep(start as usize, len as usize);
            }
            tracing::info!(
                copy = s.id(),
                start = format_args!("{start:#x}"),
                len = format_args!("{len:#x}"),
                bound = format_args!("{a:#x}+{l:#x}"),
                kind = crate::host::REFRESH_KINDS[usize::from(k).min(KINDS - 1)],
                class = class_at(start as usize).0,
                frame,
                drain,
                kept,
                "told check: a copy of the probed span (VICTORY_PROBE_SPAN, round 32; kept: in the F23 writer probe every round)"
            );
        }
    }
    let (mut title, mut held) = (std::mem::take(&mut st.title), std::mem::take(&mut st.held));
    // (Round 17) The differences due: looked at again.
    let mut due: Vec<Relook> = Vec::new();
    let after = relook_after();
    let mut i = 0;
    while i < st.relook.len() {
        if st.relook[i].drain + after <= drain {
            due.push(st.relook.swap_remove(i));
        } else {
            i += 1;
        }
    }
    for r in due {
        // Still different with nothing to take (the copy's view clean there, no shader range pending)?
        let Some(copy) = r.copy.upgrade() else {
            *st.skipped.entry("let go of before it was looked at again").or_insert(0) += 1;
            continue;
        };
        let again: Vec<(usize, usize)> = match copy.told_check(r.p, r.q - r.p, &mut title, &mut held, true) {
            Ok(d) => {
                st.bytes += d.compared as u64;
                d.runs.into_iter().filter(|x| !x.2).map(|x| (x.0, x.1)).collect()
            }
            Err(why) => {
                *st.skipped.entry(why).or_insert(0) += 1;
                continue;
            }
        };
        drop(copy);
        let still: Vec<(usize, usize)> = again
            .iter()
            // (Round 17b) A slot in use at the check is not let off by being free now (freed after a stale read).
            .filter(|&&(p, q)| !crate::watch::landed_lately(p, q - p, 2) && (r.used_at_check == Some(true) || super::dead_bytes(p, q).is_none()))
            .copied()
            .collect();
        if still.is_empty() {
            st.in_flight += 1;
            *st.in_flight_by.entry(r.class).or_insert(0) += 1;
            if r.class == FFX_CLASS {
                super::ffx::count(super::ffx::N_IN_FLIGHT);
            }
            continue;
        }
        // Stale: still different with nothing to take, `after` drains on.
        let (p, q) = (still[0].0, still[still.len() - 1].1);
        // (Round 30) A pool block whose list is not submitted yet: told at its submission, which has not come (a
        // binding wider than what the draws read, or a list read before the block's own went: the guard took it then).
        if super::submit::open(p, q) {
            st.in_flight += 1;
            *st.in_flight_by.entry("pool, its list not submitted yet (round 30)").or_insert(0) += 1;
            continue;
        }
        // (Round 30b) Its part told at a list's submission since the check: that tell is in a ring, not yet drained
        // (the block was unsubmitted at the check: a binding wider than what is read, e.g. the whole graphics buffer
        // as one table buffer view). Looked at once more, `after` drains on, once it has been published; judged then.
        if !r.again && super::submit::told_at(p).is_some_and(|d| d >= r.ledger_drain) {
            st.again += 1;
            st.relook.push(Relook { drain, again: true, ..r });
            continue;
        }
        let after_submit = super::submit::told_at(p).map(|d| super::DRAIN_NO.load(Acquire).saturating_sub(d));
        st.after_submit += u64::from(after_submit.is_some());
        st.wide_bound += u64::from(r.bound.1 > 128 << 10);
        // (Round 30b) Who writes it next (`VICTORY_TOLD_CACHED_PROBE=1`: the writer probe's F23 lines), pool only.
        if r.class == "pool" {
            // (Round 31, `VICTORY_PROBE_REBIND=2`) The stale range's own page (the probe arms the first page of a run).
            if super::submit::probe_rebind_mode() == 2 {
                crate::lockmeter::probe_also(p & !0xfff, 0x1000);
            } else {
                crate::lockmeter::probe_also(p / (64 << 10) * (64 << 10), 64 << 10);
            }
        }
        title.resize(r.q - r.p, 0);
        crate::host::copy_mapped(title.as_mut_ptr(), r.p as *const u8, r.q - r.p, false);
        let rewritten = digest(&title[..r.q - r.p]) != r.digest;
        let seq_now = block_seq(r.p);
        let told_since = matches!((seq_now, r.seq), (Some((s, _)), Some(t)) if s > t);
        st.differ += 1;
        st.rewritten += u64::from(rewritten);
        st.told_since += u64::from(told_since);
        let e = st.by_class.entry(r.class).or_insert((0, 0));
        e.0 += 1;
        e.1 += still.iter().map(|r| (r.1 - r.0) as u64).sum::<u64>();
        st.by_kind[usize::from(r.kind).min(KINDS - 1)] += 1;
        st.by_age[match seq_now {
            Some((s, now)) if s != 0 => age_bucket(Some(now.saturating_sub(s).min(u64::from(u32::MAX)) as u32)),
            _ => 4,
        }] += 1;
        if st.samples.len() < 8 {
            st.samples.push(format!(
                "{p:#x}+{:#x} ({}, bound as {}, copy #{} {:#x}+{:#x}; stale {} drains after the check{}{}{}{}{})",
                q - p,
                r.class,
                crate::host::REFRESH_KINDS[usize::from(r.kind).min(KINDS - 1)],
                r.id,
                r.span.0,
                r.span.1,
                drain.saturating_sub(r.drain),
                if rewritten { ", the title's bytes changed since" } else { ", the title's bytes as they were" },
                match r.used_at_check {
                    Some(true) => ", its slot in use at the check",
                    Some(false) => ", its slot free at the check",
                    None => "",
                },
                history(p, r.seq),
                match after_submit {
                    Some(_) => super::submit::history(p),
                    None => String::new(),
                },
                format_args!(
                    "; in the bound range {:#x}+{:#x}{}{}",
                    r.bound.0,
                    r.bound.1,
                    crate::sections::describe(p),
                    match r.ffx {
                        (Some(g), d) if r.class == FFX_CLASS => format!("; FFX last told {} tells before the check's drain", d.saturating_sub(g)),
                        (None, _) if r.class == FFX_CLASS => "; these lines never told by FFX".to_string(),
                        _ => String::new(),
                    }
                ),
            ));
        }
    }
    // (Round 32, `VICTORY_PROBE_SPAN`) The wc differences due: taken since, lost, or written again?
    let mut k = 0;
    while k < st.wc_relook.len() {
        if st.wc_relook[k].3 > drain {
            k += 1;
            continue;
        }
        let (w, p, q, _, then, let_off) = st.wc_relook.swap_remove(k);
        let a = &mut st.wc_again[usize::from(let_off)];
        let Some(copy) = w.upgrade() else {
            a[3] += 1;
            continue;
        };
        match copy.told_check(p, q - p, &mut title, &mut held, true) {
            Ok(d) if d.runs.is_empty() && d.shader == 0 => a[0] += 1,
            Ok(_) => a[if digest(&title[..(q - p).min(title.len())]) == then { 1 } else { 2 }] += 1,
            Err(_) => a[3] += 1,
        }
    }
    let mut left = budget();
    // (Round 19, `all`) Every refreshed range, merged per copy (each byte compared once a submission), whole.
    let all = all();
    let work: Vec<(&Arc<crate::shadow::Shadow>, usize, usize, u8)> = if all {
        let mut v: Vec<(usize, usize, usize, u8, usize)> =
            refreshes.iter().zip(&kinds).enumerate().map(|(i, ((s, at, len), &k))| (Arc::as_ptr(s) as usize, *at, *at + *len, k, i)).collect();
        v.sort_unstable();
        let mut out: Vec<(&Arc<crate::shadow::Shadow>, usize, usize, u8)> = Vec::new();
        let mut last: usize = 0;
        for (ptr, a, b, k, i) in v {
            match out.last_mut() {
                Some(o) if last == ptr && a <= o.1 + o.2 => o.2 = o.2.max(b - o.1),
                _ => out.push((&refreshes[i].0, a, b - a, k)),
            }
            last = ptr;
        }
        st.steps += refreshes.len() as u64;
        // In pieces of 4 MiB at most (the compare buffers stay that size).
        const PIECE: usize = 4 << 20;
        let mut pieces = Vec::with_capacity(out.len());
        for (s, a, n, k) in out {
            let mut o = 0;
            while o < n {
                pieces.push((s, a + o, (n - o).min(PIECE), k));
                o += PIECE;
            }
        }
        pieces
    } else {
        refreshes.iter().zip(&kinds).map(|((s, at, len), &k)| (s, *at, *len, k)).collect()
    };
    // (Round 34, `VICTORY_TOLD_CHECK_HOT=1`) Beside the sample: every bound wc range's hot parts (told since the drain,
    // in a lock window open at it or live now), compared whole at every submission, within `VICTORY_TOLD_CHECK_HOT_KB`.
    let hot_from = work.len();
    let mut work = work;
    // The pieces come from the snapshots taken around the asking ([`hot_snapshot`]), with their offsets there.
    let snap = if hot() { SNAP.with_borrow_mut(|g| g.take()) } else { None };
    // No snapshots for this submission (no asking of its own): its wc let-offs are not judged.
    st.hot[2] += u64::from(hot() && snap.as_ref().is_none_or(|s| s.b.len() != s.a.len()));
    let mut snap_at: Vec<(usize, bool)> = Vec::new();
    if let Some(sn) = &snap {
        st.hot[2] += u64::from(sn.truncated);
        for (j, &(ptr, x, y, o)) in sn.pieces.iter().enumerate() {
            if let Some(((s, _, _), &k)) = refreshes.iter().zip(&kinds).find(|((s, _, _), _)| Arc::as_ptr(s) as usize == ptr) {
                work.push((s, x, y - x, k));
                snap_at.push((o, j >= sn.ring_from));
            }
        }
    }
    let mut hot_left = hot_budget();
    for (i, (s, at, len, kind)) in work.into_iter().enumerate() {
        let forced = i >= hot_from;
        let ring = forced && snap_at.get(i - hot_from).is_some_and(|r| r.1);
        let (at, len) = (&at, &len);
        if ring {
            st.ring[0] += 1;
        } else if forced {
            if hot_left == 0 {
                st.hot[2] += 1;
                continue;
            }
            st.hot[0] += 1;
        } else if !all {
            st.steps += 1;
            st.counter += 1;
            if st.counter % every() != 0 || left == 0 || *len == 0 {
                continue;
            }
        } else if *len == 0 {
            continue;
        }
        st.sampled += u64::from(!forced);
        let n = if ring {
            *len
        } else if forced {
            (*len).min(hot_left)
        } else if all {
            *len
        } else {
            (*len).min(STEP_MOST).min(left)
        };
        let off = if *len > n && !forced { (st.counter as usize * 4096) % (*len - n + 1) & !63 } else { 0 };
        let a = *at + off;
        // (C2) An active GPU-owned (demand) window: no CPU access while armed, nothing to check; reading it would
        // hand it back.
        if crate::host::demand::owns(a, n) {
            *st.skipped.entry("an active GPU-owned window (C2)").or_insert(0) += 1;
            continue;
        }
        if ring {
            st.ring[3] += n as u64;
        } else if forced {
            hot_left = hot_left.saturating_sub(n);
            st.hot[1] += n as u64;
        } else {
            left = left.saturating_sub(n);
        }
        let differ_before = st.differ + st.let_off;
        let diff = match s.told_check(a, n, &mut title, &mut held, all) {
            Ok(d) => d,
            Err(why) => {
                *st.skipped.entry(why).or_insert(0) += 1;
                continue;
            }
        };
        st.bytes += diff.compared as u64;
        st.shader += diff.shader as u64;
        let lo = a.max(s.span().0 as usize);
        for (p, q, untaken) in diff.runs {
            if copies_into.iter().any(|&(u, v)| u < q && p < v) {
                st.copied_into += 1;
                continue;
            }
            if crate::watch::landed_lately(p, q - p, 2) {
                st.landed += 1;
                continue;
            }
            // (Round 34, `VICTORY_TOLD_CHECK_HOT=1`) A hot piece: judged by the snapshots around the asking. A byte the
            // same just before and just after the asking and now, which the copy lacks, was in title memory when the
            // submission asked and never reached the copy: stale. Otherwise written during or after the asking: the
            // copy mode's race with the title (the console's card would read it if it came before the card did).
            if forced && let (Some(sn), Some(&(so, _))) = (&snap, snap_at.get(i - hot_from)) {
                let (o, n, so) = (p - lo, q - p, so + (p - *at));
                let definite = (0..n).any(|k| {
                    let (t, h) = (title.get(o + k), held.get(o + k));
                    let (x, y) = (sn.a.get(so + k), sn.b.get(so + k));
                    x.is_some() && x == y && y == t && h != t
                });
                if !definite {
                    st.hot_race += 1;
                    st.ring[2] += u64::from(ring);
                    continue;
                }
                st.differ += 1;
                st.ring[1] += u64::from(ring);
                let e = st
                    .by_class
                    .entry(if ring { "wc (the headless guard's record ring: in title memory before the asking, not in the copy)" } else { "wc (hot: in title memory before the asking, unchanged, not in the copy)" })
                    .or_insert((0, 0));
                e.0 += 1;
                e.1 += n as u64;
                st.by_kind[usize::from(kind).min(KINDS - 1)] += 1;
                if st.samples.len() < 8 {
                    st.samples.push(format!(
                        "{p:#x}+{n:#x} STALE (wc hot, before the asking; copy #{} {:#x}+{:#x}, bound as {}; lock window now {})",
                        s.id(),
                        s.span().0,
                        s.span().1,
                        crate::host::REFRESH_KINDS[usize::from(kind).min(KINDS - 1)],
                        match super::told::wc_window_at(p) {
                            Some((rec, a, n, d, op)) => format!("rec {rec:#x} {a:#x}+{n:#x} locked {d} drains ago, open at the last drain {op}"),
                            None => "none".to_string(),
                        }
                    ));
                }
                continue;
            }
            // (Round 31, `VICTORY_TOLD_FFX=1`) Told by the FidelityFX DLL since this submission's drain: written after
            // the drain (this submission's lists were recorded before its submit call): a write for a later list.
            if super::ffx::since_drain(p, q) {
                st.after += 1;
                super::ffx::count(super::ffx::N_AFTER_DRAIN);
                let_off_note(st, s, p, q, lo, &title, drain, "FFX told since the drain");
                continue;
            }
            let (class, age) = class_at(p);
            if age == Some(0) {
                st.after += 1;
                let_off_note(
                    st,
                    s,
                    p,
                    q,
                    lo,
                    &title,
                    drain,
                    match class {
                        "wc" => "wc block told since the drain",
                        "own" => "own block told since the drain",
                        "views" => "views block told since the drain",
                        _ => "a told block told since the drain",
                    },
                );
                continue;
            }
            // (Round 17) The title's own bookkeeping, dead to the GPU. (Round 17b) A run in a slab pool is cut at its
            // slots to the bytes that differ in each, each slot judged by its in-use byte read now, at the check.
            if ledger_class(class) {
                for (pp, qq, used) in slab_pieces(p, q, lo, &title, &held) {
                    if used == Some(false) {
                        *st.dead.entry("a slab slot free at the check (its free link, 0x145244d50)").or_insert(0) += 1;
                        continue;
                    }
                    if used.is_none()
                        && let Some(why) = super::dead_bytes(pp, qq)
                    {
                        *st.dead.entry(why).or_insert(0) += 1;
                        continue;
                    }
                    // (Told and not taken there means told after the refreshes: in flight too, looked at again.)
                    st.queued += 1;
                    if st.relook.len() >= if all { RELOOK_MOST_ALL } else { RELOOK_MOST } {
                        st.dropped += 1;
                        continue;
                    }
                    let o = pp - lo;
                    st.relook.push(Relook {
                        copy: Arc::downgrade(s),
                        id: s.id(),
                        span: s.span(),
                        p: pp,
                        q: qq,
                        drain,
                        class,
                        kind,
                        digest: digest(title.get(o..o + (qq - pp)).unwrap_or(&[])),
                        seq: block_seq(pp).map(|b| b.0),
                        used_at_check: used,
                        bound: (*at, *len),
                        ledger_drain: super::DRAIN_NO.load(Acquire),
                        again: false,
                        ffx: (super::ffx::last(pp, qq), super::ffx::drain_gen()),
                    });
                }
                continue;
            }
            if let Some(why) = super::dead_bytes(p, q) {
                *st.dead.entry(why).or_insert(0) += 1;
                continue;
            }
            // (Round 32) A wc difference inside a lock window whose record the title locked after the last drain (so
            // after this submission's drain, and not open at it): the title writing that buffer's next use after these
            // lists were drained (r32-noarm1-prison: all 0x2e000 differences of rounds 31-32 are these, the frame-start
            // lock 0x14501ea20 of record 0x14ab1a6c8). Written after the drain, as the ledger classes' tells since it:
            // not stale for this submission; its unlock tells it for the lists that follow. Looked at again later.
            if class == "wc"
                && let Some((.., 0, false)) = super::told::wc_window_at(p)
            {
                st.after += 1;
                st.wc_window[0] += 1;
                let_off_note(st, s, p, q, lo, &title, drain, "wc lock window locked since the drain");
                continue;
            }
            // Told classes (and told, not taken): stale now.
            st.differ += 1;
            st.untaken += u64::from(untaken);
            let e = st.by_class.entry(class).or_insert((0, 0));
            e.0 += 1;
            e.1 += (q - p) as u64;
            st.by_kind[usize::from(kind).min(KINDS - 1)] += 1;
            st.by_age[age_bucket(age)] += 1;
            // (Round 32, `VICTORY_PROBE_SPAN`) The bytes: the title's and the copy's (4 at the run's start) and wc mode
            // 3's baseline of the page (what it last saw there: equal to the title's and not the copy's = the compare
            // will not note the page again).
            let four = |v: &[u8]| {
                let mut f = [0u8; 4];
                for (i, b) in v.iter().skip(p.saturating_sub(lo)).take(4).enumerate() {
                    f[i] = *b;
                }
                f
            };
            let (t4, h4) = (four(&title), four(&held));
            let probing = crate::lockmeter::probe_span_width().is_some();
            if class == "wc" {
                super::told::check_found_wc(p, q);
                if probing {
                    if st.wc_fields.len() < 4096 || st.wc_fields.contains_key(&p) {
                        let e = st.wc_fields.entry(p).or_insert((t4, h4, t4, h4, 0));
                        (e.2, e.3) = (t4, h4);
                        e.4 += 1;
                    }
                    if crate::lockmeter::probe_span_arm() {
                        crate::lockmeter::probe_also(p & !0xfff, 0x1000);
                    }
                    st.wc_window[if super::told::wc_window_at(p).is_some() { 1 } else { 2 }] += 1;
                    if st.wc_relook.len() < 4096 {
                        let o = p - lo;
                        let dg = digest(title.get(o..o + (q - p)).unwrap_or(&[]));
                        st.wc_relook.push((Arc::downgrade(s), p, q, drain + after, dg, false));
                    }
                }
            }
            if st.samples.len() < 8 {
                st.samples.push(format!(
                    "{p:#x}+{:#x} ({class}, bound as {}, copy #{} {:#x}+{:#x}, last told {}{}; at the check{})",
                    q - p,
                    crate::host::REFRESH_KINDS[usize::from(kind).min(KINDS - 1)],
                    s.id(),
                    s.span().0,
                    s.span().1,
                    age.map_or("never / unknown".to_string(), |k| format!("{k} drains ago")),
                    if untaken { ", told and not taken" } else { "" },
                    if probing {
                        format!(
                            "; title {:02x?} copy {:02x?} wc3 baseline {}; {}",
                            t4,
                            h4,
                            match super::told::wc3_baseline4(p) {
                                Some(b) if b == t4 && b != h4 => format!("{b:02x?} (= the title's: not noted again)"),
                                Some(b) => format!("{b:02x?}"),
                                None => "none".to_string(),
                            },
                            if class == "wc" {
                                format!(
                                    "{}; lock window now {}",
                                    super::told::wc_stale_info(p),
                                    match super::told::wc_window_at(p) {
                                        Some((rec, a, n, d, o)) => format!("rec {rec:#x} {a:#x}+{n:#x} locked {d} drains ago, open at the last drain {o}"),
                                        None => "none".to_string(),
                                    }
                                )
                            } else {
                                String::new()
                            }
                        )
                    } else {
                        String::new()
                    },
                ));
            }
        }
        if forced && !ring {
            st.hot[3] += (st.differ + st.let_off) - differ_before;
        }
    }
    (st.title, st.held) = (title, held);
    let ns = began.elapsed().as_nanos() as u64;
    st.ns += ns;
    // (Round 19) Into the told cost line (the check runs on the submitting thread).
    super::cost_add(super::TC_CHECK, ns);
    if since.0.elapsed().as_secs() < 5 {
        return;
    }
    let frames = frame.saturating_sub(since.1).max(1) as f64;
    static SAID: AtomicBool = AtomicBool::new(false);
    let first = !SAID.swap(true, Relaxed);
    let list = |m: &HashMap<&'static str, u64>| {
        let mut v: Vec<String> = m.iter().map(|(c, n)| format!("{c} {n}")).collect();
        v.sort();
        v.join(", ")
    };
    let mut by_class: Vec<String> = st.by_class.iter().map(|(c, (n, b))| format!("{c} {n} ({b} B)")).collect();
    by_class.sort();
    // (Round 34) The gate in one place: stale and let off both count; a let-off is not proven fine (see `let_off`).
    let la = st.wc_again[1];
    // With the hot snapshots on and not cut short, wc's let-offs are judged there (the definite stale among them is
    // in "stale"); otherwise every let-off fails the gate, as do the other classes' always.
    let wc_let: u64 = st.let_off_by.iter().filter(|(w, _)| w.starts_with("wc ")).map(|(_, n)| *n).sum();
    let judged = hot() && st.hot[2] == 0;
    let fail = st.differ != 0 || st.let_off - wc_let != 0 || (wc_let != 0 && !judged);
    tracing::info!(
        "told check gate (round 34), last {:.0} frames: {} = stale ranges {} + LET OFF {} (written after the drain, bound by \
         the submission: its copy's sends were fixed at the check, so not proven fine; fails the gate unless wc's and judged \
         by the hot snapshots; by why [{}]; looked at again {} drains on: taken by the copy by then {}, still different with \
         the title's bytes as they were {}, the title wrote them again {}, not looked at {}); wc hot parts compared whole \
         (VICTORY_TOLD_CHECK_HOT {}): {:.1} pieces {:.2} MiB a frame, cut by the budget {}, STALE (in title memory before the \
         asking, unchanged, not in the copy) {}, written during or after the asking (the copy mode's race, not failing) {};          REGRESSION the headless guard's ring [[0x1484063d8], +u16[0x14840d918]*0x74) (round 33): {:.1} pieces {:.3} MiB a frame          compared, STALE {} (0 is a pass), written during or after the asking {}",
        frames,
        if fail { "FAIL" } else { "PASS" },
        st.differ,
        st.let_off,
        list(&st.let_off_by),
        WC_RELOOK_AFTER,
        la[0],
        la[1],
        la[2],
        la[3],
        if hot() { "on" } else { "off" },
        st.hot[0] as f64 / frames,
        st.hot[1] as f64 / frames / 1048576.0,
        st.hot[2],
        st.hot[3],
        st.hot_race,
        st.ring[0] as f64 / frames,
        st.ring[3] as f64 / frames / 1048576.0,
        st.ring[1],
        st.ring[2],
    );
    let by_kind: Vec<String> = (0..KINDS).filter(|&k| st.by_kind[k] != 0).map(|k| format!("{} {}", crate::host::REFRESH_KINDS[k], st.by_kind[k])).collect();
    let by_age: Vec<String> = (0..5).filter(|&k| st.by_age[k] != 0).map(|k| format!("{} {}", AGES[k], st.by_age[k])).collect();
    tracing::info!(
        "told check (VICTORY_TOLD_CHECK={}, round 19{}), last {:.0} frames: bound ranges {} ({:.0} a frame), sampled {} (1 in {}), \
         {:.2} MiB a frame compared in {:.2} ms a frame (submitting thread); stale ranges {} (0 is the goal; {:.2} a frame: \
         the told classes' at once, the ledger classes' still different {} drains after the check with nothing to take; of \
         them told and not taken {}, the title's bytes changed since {}, their block told since {}; round 30: in a pool part          told at its list's submission before, so WRITTEN AFTER THE SUBMISSION THAT TOLD IT {}; round 30b: found in a bound range \
         wider than 128 KiB {}; looked at once more, their part told at a list's submission since the check {}): by class [{}], bound \
         as [{}], their block's last tell [{}]; not counted: in flight at the check (round 17: a ledger class's \
         difference taken by a later drain, written after the refreshes, or told and still to take then) {} of {} queued (by class [{}]), \
         still waiting {}, dropped {}; the title's bookkeeping in dead bytes [{}]; a pending shader \
         write {}, shaders' writes landed lately {}, the submission's own buffer copy writes it {}, written after the \
         drain (told since it) {}; copies not compared [{}]; first: {}",
        if all { "all" } else { "1" },
        if first { ", first line" } else { "" },
        frames,
        st.steps,
        st.steps as f64 / frames,
        st.sampled,
        if all { 1 } else { every() },
        st.bytes as f64 / 1048576.0 / frames,
        st.ns as f64 / 1e6 / frames,
        st.differ,
        st.differ as f64 / frames,
        after,
        st.untaken,
        st.rewritten,
        st.told_since,
        st.after_submit,
        st.wide_bound,
        st.again,
        by_class.join(", "),
        by_kind.join(", "),
        by_age.join(", "),
        st.in_flight,
        st.queued,
        list(&st.in_flight_by),
        st.relook.len(),
        st.dropped,
        list(&st.dead),
        st.shader,
        st.landed,
        st.copied_into,
        st.after,
        list(&st.skipped),
        if st.samples.is_empty() { "none".to_string() } else { st.samples.join("; ") },
    );
    // (Round 32, `VICTORY_PROBE_SPAN`) The probed copies: what the told side knows of each (its first page), and the
    // big unlocks over them (clean runs and stale runs alike).
    if let Some(w) = crate::lockmeter::probe_span_width() {
        let lines: Vec<String> = st
            .span_seen
            .iter()
            .take(8)
            .map(|&(a, id)| format!("{a:#x} (copy #{id}): {} | unlocks [{}]", super::told::wc_stale_info(a as usize), super::told::big_unlocks_over(a as usize, (a + w) as usize)))
            .collect();
        if !lines.is_empty() {
            tracing::info!("told check, the probed copies (VICTORY_PROBE_SPAN, round 32): {}", lines.join(" || "));
        }
    }
    // (Round 32) The wc differences let off as written after the drain, and what became of those looked at again.
    if st.wc_window[0] != 0 || st.wc_again[1].iter().any(|&n| n != 0) {
        let a = st.wc_again[1];
        tracing::info!(
            "told check, wc written after the drain (round 32): {} differences let off this window (in a lock window whose \
             record was locked after the last drain, not open at it: the title writing the buffer's next use); looked at \
             again {} drains on: taken by the copy since {}, STILL DIFFERENT WITH THE TITLE'S BYTES AS THEY WERE {} (0 is \
             the goal), the title wrote them again {}, not looked at {}",
            st.wc_window[0],
            WC_RELOOK_AFTER,
            a[0],
            a[1],
            a[2],
            a[3]
        );
    }
    // (Round 32, `VICTORY_PROBE_SPAN`) The wc stale fields since the run began: do the title's bytes move?
    if !st.wc_fields.is_empty() {
        let moved_t = st.wc_fields.values().filter(|e| e.0 != e.2).count();
        let moved_h = st.wc_fields.values().filter(|e| e.1 != e.3).count();
        let mut v: Vec<(&usize, &([u8; 4], [u8; 4], [u8; 4], [u8; 4], u32))> = st.wc_fields.iter().collect();
        v.sort_unstable_by_key(|e| *e.0);
        let s: Vec<String> =
            v.iter().take(6).map(|(p, e)| format!("{:#x}: title {:02x?}->{:02x?}, copy {:02x?}->{:02x?} ({} times)", p, e.0, e.2, e.1, e.3, e.4)).collect();
        tracing::info!(
            "told check, wc stale fields since the start (VICTORY_PROBE_SPAN, round 32): {} fields; the title's bytes moved in {}, \
             the copy's in {}; this window's wc differences let off (locked since the last drain) {}, stale ones in a lock window locked \
             before it {}, in none {}; looked at again {} drains on: taken by the copy since {}, STILL DIFFERENT WITH THE \
             TITLE'S BYTES AS THEY WERE {}, the title wrote them again {}, not looked at {}; first: {}",
            st.wc_fields.len(),
            moved_t,
            moved_h,
            st.wc_window[0],
            st.wc_window[1],
            st.wc_window[2],
            after,
            st.wc_again[0][0],
            st.wc_again[0][1],
            st.wc_again[0][2],
            st.wc_again[0][3],
            s.join("; ")
        );
    }
    let (relook, title, held) = (std::mem::take(&mut st.relook), std::mem::take(&mut st.title), std::mem::take(&mut st.held));
    let (span_seen, wc_fields, wc_relook) = (std::mem::take(&mut st.span_seen), std::mem::take(&mut st.wc_fields), std::mem::take(&mut st.wc_relook));
    *st = State {
        since: Some((std::time::Instant::now(), frame)),
        counter: st.counter,
        subs: st.subs,
        relook,
        title,
        held,
        span_seen,
        wc_fields,
        wc_relook,
        ..State::default()
    };
}
