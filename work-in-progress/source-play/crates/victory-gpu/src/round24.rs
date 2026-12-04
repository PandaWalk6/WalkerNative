//! (Round 24) Work taken off the one thread that paces the frame (`victory-submit`), from the copy-cost anatomy
//! (`fault-sites\copy-cost-anatomy.md`, section 6). Notes: `fault-sites\round24-refresh-notes.md`. Each change has its
//! own switch, off by default (nothing changes with it unset), A/B-able by name with `VICTORY_AB` in diagnostics builds.
//!
//! - `VICTORY_CLEAN_COUNT=1|verify` (anatomy change 3, "B1"): an O(1) "nothing new" answer for a host copy. Every copy
//!   the refreshes look at gets a [`Cell`]: per 4 MiB of its span, the number of the last event that may have changed
//!   what the old path would take ([`bump_block`]: every journal note and every guard bit cleared or written beside, via
//!   `watch::bump_block`; [`bump_range`]: remaps, unmaps, frees; [`Cell::bump_all`]: the copy's own shader writes,
//!   landings, copy-backs, merges, card-unknown marks). A refresh that found the range clean, or took everything stale in
//!   it, leaves a proof (the range and the number read before its look). The next refresh of a range inside a proof whose
//!   chunks have not moved since, of memory the old path would answer from the journal alone (journal-fed with the port
//!   on, guarded and published, or asked this submission), is clean with no lock of the journal, no walk, no ask. Fails
//!   closed: windows, mapped and in-place copies, views of other copies, exempt memory (the ledger's own views answer
//!   it), memory never taken, a mode or epoch change, and every refresh the old path would have to ask about, go the old
//!   way. `verify`: the old path decides everything; where the counter would have said clean and the old path took bytes,
//!   the bytes are compared first (MUST BE 0: bytes that differed).
//! - `VICTORY_REFRESH_TAIL=1` (anatomy change 1, parts a and b): a submission's front refreshes are started longest
//!   first, the longest cut into pieces of `VICTORY_REFRESH_TAIL_MB` (default 0: not cut; e.g. 16), and the submitting
//!   thread runs queued jobs while it waits for the last ones instead of sleeping on the condition variable.
//!
//! Meter lines `round24 ...` every 5 s for each switch that is set (to any value) or named in `VICTORY_AB`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::{Acquire, Relaxed, Release, SeqCst}};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// A switch: its name, the highest value it takes (1, or 2 for `verify`), its bit among the `VICTORY_AB` ones.
pub(crate) struct Switch {
    name: &'static str,
    most: u8,
    #[cfg(feature = "diagnostics")]
    bit: OnceLock<Option<u32>>,
    env: OnceLock<u8>,
}

impl Switch {
    const fn new(name: &'static str, most: u8) -> Switch {
        Switch {
            name,
            most,
            #[cfg(feature = "diagnostics")]
            bit: OnceLock::new(),
            env: OnceLock::new(),
        }
    }

    /// 0 off, 1 on, 2 verify (now: with `VICTORY_AB` naming it, 0 in its off phases, else its own value or 1).
    #[inline]
    pub(crate) fn mode(&'static self) -> u8 {
        #[cfg(feature = "diagnostics")]
        if let Some(bit) = *self.bit.get_or_init(|| crate::ab::bit(self.name)) {
            if !crate::ab::on(bit) {
                return 0;
            }
            let own = self.own();
            return if own != 0 { own } else { 1 };
        }
        self.own()
    }

    fn own(&'static self) -> u8 {
        *self.env.get_or_init(|| match std::env::var(self.name).ok().as_deref().map(str::trim) {
            Some("1") => 1,
            Some("verify") if self.most >= 2 => 2,
            _ => 0,
        })
    }

    /// Named in `VICTORY_AB` (diagnostics builds).
    fn switched(&'static self) -> bool {
        #[cfg(feature = "diagnostics")]
        if crate::ab::bit(self.name).is_some() {
            return true;
        }
        false
    }

    /// Set to a value that turns it on, or named in `VICTORY_AB`: it is in force in some phase of the run.
    pub(crate) fn configured(&'static self) -> bool {
        self.own() != 0 || self.switched()
    }

    /// Set to any value, or named in `VICTORY_AB`: its meter line is said.
    fn asked(&'static self) -> bool {
        self.switched() || std::env::var_os(self.name).is_some()
    }

    fn announce(&'static self) {
        let (mode, switched) = (self.own(), self.switched());
        if mode != 0 || switched {
            tracing::warn!(
                "ROUND 24 SWITCH ON: {}={}{} (round24.rs; meter lines 'round24 ...' every 5 s)",
                self.name,
                ["0", "1", "verify"][mode as usize],
                if switched { ", turned on and off by VICTORY_AB" } else { "" }
            );
        } else if std::env::var_os(self.name).is_some() {
            tracing::info!("round 24 switch {} is set but OFF (metered as the 'off' side)", self.name);
        }
    }
}

pub(crate) static CLEAN_COUNT: Switch = Switch::new("VICTORY_CLEAN_COUNT", 2);
pub(crate) static REFRESH_TAIL: Switch = Switch::new("VICTORY_REFRESH_TAIL", 1);

const ALL: [&Switch; 2] = [&CLEAN_COUNT, &REFRESH_TAIL];

// ---- VICTORY_CLEAN_COUNT -------------------------------------------------------------------------------------------

/// Bytes of title address space a chunk of a [`Cell`] and a bucket of the index cover.
pub(crate) const CHUNK: usize = 4 << 20;

/// `VICTORY_CLEAN_COUNT` now: 0 off, 1 on, 2 verify. A change of it (an A/B phase) begins every proof anew.
#[inline]
pub(crate) fn clean_count() -> u8 {
    static LAST: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    let mode = CLEAN_COUNT.mode();
    if LAST.load(Relaxed) != mode && LAST.swap(mode, Relaxed) != mode {
        EPOCH.fetch_add(1, SeqCst);
    }
    mode
}

/// Whether the counter's cells are bumped: `VICTORY_CLEAN_COUNT` is in force in some phase of the run (bumps go on in
/// its off phases too, so that a proof made before an off phase still sees what was noted in it).
#[inline]
pub(crate) fn clean_count_configured() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| CLEAN_COUNT.configured())
}

/// Numbers the bumps (and the looks: a proof holds the number read before its look). 0 is "none".
static SEQ: AtomicU64 = AtomicU64::new(1);
/// Begins every proof anew: a mode change of the counter. (The ledger's own mode and epoch are in [`epoch_now`].)
static EPOCH: AtomicU64 = AtomicU64::new(1);

/// The number a look about to begin is stamped with.
#[inline]
pub(crate) fn seq_now() -> u64 {
    SEQ.load(SeqCst)
}

/// What a proof must have been made under to stand: the counter's epoch and the ledger's mode and epoch.
#[inline]
pub(crate) fn epoch_now() -> (u64, u64) {
    (EPOCH.load(Acquire), crate::ledger::round24_key())
}

#[derive(Clone, Copy, Default)]
struct Proof {
    from: usize,
    to: usize,
    /// The number read before the look that found `[from, to)` current; 0: no proof.
    n: u64,
    epoch: (u64, u64),
}

/// A host copy's dirty generations and proofs (see the module's text).
pub(crate) struct Cell {
    start: usize,
    end: usize,
    /// Per 4 MiB chunk from `start / CHUNK`: the number of the last bump that met it.
    chunks: Box<[AtomicU64]>,
    /// The last proof made and the longest standing one.
    proofs: Mutex<[Proof; 2]>,
    live: AtomicBool,
}

impl Cell {
    fn new(start: usize, end: usize) -> Cell {
        let n = if end > start { (end - 1) / CHUNK - start / CHUNK + 1 } else { 1 };
        Cell { start, end, chunks: (0..n).map(|_| AtomicU64::new(0)).collect(), proofs: Mutex::new([Proof::default(); 2]), live: AtomicBool::new(true) }
    }

    /// The chunks of `[from, to)` (clipped to the span).
    #[inline]
    fn chunks_of(&self, from: usize, to: usize) -> std::ops::Range<usize> {
        let (a, b) = (from.max(self.start), to.min(self.end));
        if a >= b {
            return 0..0;
        }
        let base = self.start / CHUNK;
        a / CHUNK - base..(b - 1) / CHUNK - base + 1
    }

    /// The newest bump over `[from, to)`.
    #[inline]
    fn newest(&self, from: usize, to: usize) -> u64 {
        self.chunks_of(from, to).map(|i| self.chunks[i].load(SeqCst)).max().unwrap_or(0)
    }

    /// Bump number `n` over `[from, to)`.
    #[inline]
    fn bump(&self, from: usize, to: usize, n: u64) {
        for i in self.chunks_of(from, to) {
            self.chunks[i].fetch_max(n, SeqCst);
        }
    }

    /// (The copy's own events) Every chunk.
    pub(crate) fn bump_all(&self, why: usize) {
        let n = SEQ.fetch_add(1, SeqCst) + 1;
        for c in self.chunks.iter() {
            c.fetch_max(n, SeqCst);
        }
        count(why, 1);
    }

    /// Whether a proof stands for `[from, to)`.
    pub(crate) fn answers(&self, from: usize, to: usize) -> Answer {
        let epoch = epoch_now();
        let proofs = *self.proofs.lock().unwrap_or_else(|e| e.into_inner());
        let mut held = false;
        for p in proofs {
            if p.n == 0 || p.epoch != epoch || from < p.from || p.to < to {
                continue;
            }
            held = true;
            if self.newest(from, to) <= p.n {
                return Answer::Clean;
            }
        }
        if held { Answer::Moved } else { Answer::NoProof }
    }

    /// `[from, to)` was found current by a look that began at number `n`: a proof, if nothing over it moved since.
    pub(crate) fn prove(&self, from: usize, to: usize, n: u64) -> bool {
        if n == 0 || from >= to || self.newest(from, to) > n {
            return false;
        }
        let epoch = epoch_now();
        let new = Proof { from, to, n, epoch };
        let mut proofs = self.proofs.lock().unwrap_or_else(|e| e.into_inner());
        let standing = |p: &Proof| p.n != 0 && p.epoch == epoch && self.newest(p.from, p.to) <= p.n;
        let merged = merge_proofs(*proofs, new, standing);
        *proofs = merged;
        true
    }
}

/// The two proofs kept after `new` is made: one that meets or touches it and stands is joined to it (the joined range
/// holds as of the older number: both held, and nothing moved since the older); else `new` is the last, and the longest
/// standing one of the others and it stays.
fn merge_proofs(old: [Proof; 2], new: Proof, standing: impl Fn(&Proof) -> bool) -> [Proof; 2] {
    let mut new = new;
    let mut rest: Vec<Proof> = Vec::with_capacity(2);
    for p in old {
        if !standing(&p) {
            continue;
        }
        if p.from <= new.to && new.from <= p.to {
            new = Proof { from: p.from.min(new.from), to: p.to.max(new.to), n: p.n.min(new.n), epoch: new.epoch };
        } else {
            rest.push(p);
        }
    }
    let longest = rest.into_iter().max_by_key(|p| p.to - p.from).unwrap_or_default();
    [new, longest]
}

/// A counter's answer for a range.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Answer {
    Clean,
    /// A proof holds the range, but a bump met it since.
    Moved,
    NoProof,
}

/// Copies with a cell, by bucket of [`CHUNK`] bytes of title address space they meet.
static INDEX: RwLock<Option<std::collections::HashMap<usize, Vec<Arc<Cell>>>>> = RwLock::new(None);
static CELLS: AtomicU64 = AtomicU64::new(0);

/// A cell for the copy of `[start, end)`, put in the index before it is returned (so that a bump after this returns
/// reaches it: the caller reads [`seq_now`] only after).
pub(crate) fn cell_for(start: usize, end: usize) -> Arc<Cell> {
    let cell = Arc::new(Cell::new(start, end));
    let mut index = INDEX.write().unwrap_or_else(|e| e.into_inner());
    let index = index.get_or_insert_with(Default::default);
    if end > start {
        for b in start / CHUNK..=(end - 1) / CHUNK {
            index.entry(b).or_default().push(cell.clone());
        }
    }
    CELLS.fetch_add(1, Relaxed);
    cell
}

/// The copy is let go.
pub(crate) fn cell_gone(cell: &Cell) {
    cell.live.store(false, Release);
    CELLS.fetch_sub(1, Relaxed);
}

/// Bumps every live cell over `[from, to)` with one new number.
fn bump_over(from: usize, to: usize, why: usize) {
    if from >= to {
        return;
    }
    let n = SEQ.fetch_add(1, SeqCst) + 1;
    let index = INDEX.read().unwrap_or_else(|e| e.into_inner());
    let Some(index) = index.as_ref() else {
        return;
    };
    let mut met = 0;
    for b in from / CHUNK..=(to - 1) / CHUNK {
        if let Some(cells) = index.get(&b) {
            for cell in cells {
                if cell.start < to && from < cell.end && cell.live.load(Relaxed) {
                    cell.bump(from.max(b * CHUNK), to.min((b + 1) * CHUNK), n);
                    met += 1;
                }
            }
        }
    }
    count(why, 1);
    if met != 0 {
        count(B_MET, met);
    }
}

/// (`crate::watch::bump_block`) 64 KiB block `block` changed in what the old path reads of it: a journal note, a guard's
/// bit cleared, a write beside a guard.
#[inline]
pub(crate) fn bump_block(block: usize) {
    if clean_count_configured() {
        let at = block.wrapping_mul(crate::watch::PAGE);
        bump_over(at, at.saturating_add(crate::watch::PAGE), B_JOURNAL);
    }
}

/// (`crate::watch`'s remaps, unmaps, frees, splits) What title memory shows at `[at, at + len)` changed.
#[inline]
pub(crate) fn bump_range(at: usize, len: usize) {
    if clean_count_configured() && len != 0 {
        bump_over(at, at.saturating_add(len), B_REMAP);
    }
}

/// Cells let go, out of the index (with the meter line).
fn sweep() {
    let mut index = INDEX.write().unwrap_or_else(|e| e.into_inner());
    if let Some(index) = index.as_mut() {
        index.retain(|_, cells| {
            cells.retain(|c| c.live.load(Relaxed));
            !cells.is_empty()
        });
    }
}

// Counters.
pub(crate) const B_JOURNAL: usize = 0;
pub(crate) const B_REMAP: usize = 1;
pub(crate) const B_SHADER: usize = 2;
pub(crate) const B_LANDED: usize = 3;
pub(crate) const B_CARD_UNKNOWN: usize = 4;
pub(crate) const B_MERGE: usize = 5;
const B_MET: usize = 6;
/// Looks of the counter (eligible refreshes), in `nothing_new` and in the refresh before its walk.
pub(crate) const L_LOOKS: usize = 7;
pub(crate) const L_CLEAN: usize = 8;
pub(crate) const L_MOVED: usize = 9;
pub(crate) const L_NO_PROOF: usize = 10;
pub(crate) const L_NOT_ANSWERED: usize = 11;
/// Not eligible, by why.
pub(crate) const N_WINDOW: usize = 12;
pub(crate) const N_OTHER_COPY: usize = 13;
pub(crate) const N_EXEMPT: usize = 14;
pub(crate) const N_MODES: usize = 15;
pub(crate) const N_NOT_WATCHED: usize = 16;
/// Answered clean, by what the old path would have answered from (journal-fed, published, asked this submission).
pub(crate) const A_FED: usize = 17;
pub(crate) const A_PUBLISHED: usize = 18;
pub(crate) const A_AHEAD: usize = 19;
pub(crate) const P_LOOK: usize = 20;
pub(crate) const P_WALK: usize = 21;
pub(crate) const P_LATE: usize = 22;
/// Verify: the counter said clean, and the old path: found clean, took nothing, took bytes all equal, took bytes that
/// differed (MUST BE 0), those bytes.
pub(crate) const V_AGREE: usize = 23;
pub(crate) const V_TOOK_EQUAL: usize = 24;
pub(crate) const V_DIFFERED: usize = 25;
pub(crate) const V_DIFFERED_BYTES: usize = 26;
pub(crate) const V_TOOK_EQUAL_BYTES: usize = 27;
/// Refreshes answered in the refresh itself (before its walk), not by `nothing_new`.
pub(crate) const L_IN_REFRESH: usize = 28;
/// Refreshes with port on / off at the look.
pub(crate) const L_PORT_ON: usize = 29;
pub(crate) const L_CLEAN_PORT_ON: usize = 30;
// VICTORY_REFRESH_TAIL
pub(crate) const T_FRONTS: usize = 31;
pub(crate) const T_CUT: usize = 32;
pub(crate) const T_PIECES: usize = 33;
pub(crate) const T_STOLEN: usize = 34;
pub(crate) const T_WAIT_NS: usize = 35;
pub(crate) const T_WAITS: usize = 36;
const NC: usize = 37;
static C: [AtomicU64; NC] = [const { AtomicU64::new(0) }; NC];
/// The disagreements' samples (verify).
static SAMPLES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static DIFFERED_ALL: AtomicU64 = AtomicU64::new(0);

#[inline]
pub(crate) fn count(i: usize, n: u64) {
    C[i].fetch_add(n, Relaxed);
}

thread_local! {
    /// (Verify) This thread's refresh is one the counter called clean: what its walk takes is compared first.
    static CLAIMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// (Verify) Runs `f` with this thread's refresh marked as one the counter called clean.
pub(crate) fn claimed<T>(f: impl FnOnce() -> T) -> T {
    let was = CLAIMED.with(|c| c.replace(true));
    let out = f();
    CLAIMED.with(|c| c.set(was));
    out
}

/// (Verify) Whether this thread's refresh is one the counter called clean.
#[inline]
pub(crate) fn is_claimed() -> bool {
    CLAIMED.with(std::cell::Cell::get)
}

/// (Verify, the walk of a claimed refresh) Bytes it takes, `equal` of them as the copy held them, `differed` not.
pub(crate) fn claimed_took(copy: u64, from: usize, to: usize, took: usize, differed: usize, first: Option<usize>) {
    if differed == 0 {
        count(V_TOOK_EQUAL, 1);
        count(V_TOOK_EQUAL_BYTES, took as u64);
        return;
    }
    count(V_DIFFERED, 1);
    count(V_DIFFERED_BYTES, differed as u64);
    let all = DIFFERED_ALL.fetch_add(1, Relaxed) + 1;
    let mut s = SAMPLES.lock().unwrap_or_else(|e| e.into_inner());
    if s.len() < 8 {
        s.push(format!(
            "copy {copy:#x} [{from:#x}, {to:#x}) took {took} bytes, {differed} differed (first at {:#x}); ledger on {}",
            first.unwrap_or(0),
            crate::ledger::on()
        ));
    }
    if all <= 16 || all.is_power_of_two() {
        tracing::warn!(
            copy = format_args!("{copy:#x}"), from = format_args!("{from:#x}"), to = format_args!("{to:#x}"), took, differed,
            first = format_args!("{:#x}", first.unwrap_or(0)), all,
            "round24 clean count (verify): the counter called a range clean and the old path took bytes that DIFFERED"
        );
    }
}

/// `VICTORY_REFRESH_TAIL` now.
#[inline]
pub(crate) fn refresh_tail() -> bool {
    REFRESH_TAIL.mode() != 0
}

/// `VICTORY_REFRESH_TAIL_MB` (with `VICTORY_REFRESH_TAIL=1`): front refreshes longer than this are cut into pieces of
/// it (64 KiB lines; 0, the default: not cut; 4 at least).
pub(crate) fn refresh_tail_piece() -> usize {
    static BYTES: OnceLock<usize> = OnceLock::new();
    *BYTES.get_or_init(|| {
        let mb = std::env::var("VICTORY_REFRESH_TAIL_MB").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
        if mb == 0 { 0 } else { mb.max(4) << 20 }
    })
}

thread_local! {
    /// (`VICTORY_REFRESH_TAIL=1`) This thread waits for a front's refreshes: it runs queued jobs while any of its own
    /// are left, rather than sleeping.
    static STEAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with this thread stealing queued jobs while it waits in `shadow::wide`.
pub(crate) fn stealing<T>(f: impl FnOnce() -> T) -> T {
    let was = STEAL.with(|c| c.replace(true));
    let out = f();
    STEAL.with(|c| c.set(was));
    out
}

#[inline]
pub(crate) fn steals() -> bool {
    STEAL.with(std::cell::Cell::get)
}

/// `[from, to)` cut into pieces of `piece` bytes at most, on 64 KiB lines (the first and last may be shorter).
pub(crate) fn pieces(from: usize, to: usize, piece: usize) -> Vec<(usize, usize)> {
    let line = crate::watch::PAGE;
    if piece == 0 || to - from <= piece {
        return vec![(from, to)];
    }
    let piece = piece.next_multiple_of(line);
    let mut out = Vec::with_capacity((to - from) / piece + 2);
    let mut at = from;
    while at < to {
        let next = ((at / line * line) + piece).min(to);
        out.push((at, next));
        at = next;
    }
    out
}

// ---- The meter ------------------------------------------------------------------------------------------------------

fn meter() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| ALL.iter().any(|s| s.asked()))
}

/// Every 1 s with the frame-rate line (`host.rs`); says its lines every 5 s.
pub(crate) fn line(frames: f64) {
    if !meter() {
        return;
    }
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        for s in ALL {
            s.announce();
        }
        if CLEAN_COUNT.configured() {
            tracing::warn!(
                windows = windows_too(),
                "round24 clean count (VICTORY_CLEAN_COUNT, round 24): on; cells per copy of 4 MiB chunks, bumped by the journal's \
                 notes, guard bits, remaps and the copies' own shader writes, landings, merges and card-unknown marks"
            );
        }
        if REFRESH_TAIL.configured() {
            tracing::warn!(
                piece_mb = refresh_tail_piece() >> 20,
                "round24 refresh tail (VICTORY_REFRESH_TAIL, round 24): on; front refreshes longest first, cut at VICTORY_REFRESH_TAIL_MB \
                 (0: not cut), the submitting thread runs queued jobs while it waits"
            );
        }
    });
    static WINDOW: Mutex<Option<(std::time::Instant, f64, [u8; 2], bool)>> = Mutex::new(None);
    let modes: [u8; 2] = std::array::from_fn(|i| ALL[i].mode());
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
    let c: [u64; NC] = std::array::from_fn(|i| C[i].swap(0, Relaxed));
    let per = |i: usize| c[i] as f64 / f;
    let mode_name = |m: u8| ["0", "1", "verify"][m as usize];
    if CLEAN_COUNT.asked() {
        sweep();
        let samples = std::mem::take(&mut *SAMPLES.lock().unwrap_or_else(|e| e.into_inner()));
        tracing::info!(
            "round24 clean count (VICTORY_CLEAN_COUNT={}{}), per frame over {:.0} frames: looks {:.0} (port on at {:.0}), \
             answered clean {:.0} (port on {:.0}; in the refresh before its walk {:.0}; by what the old path would answer from: \
             journal-fed {:.0}, published {:.0}, asked this submission {:.0}), proof moved {:.0}, no proof {:.0}, not answerable by \
             the journal alone {:.0}; not eligible: windows/mapped {:.0}, in place or a view of another copy {:.0}, exempt part \
             {:.0}, other modes {:.0}, not watched {:.0}; proofs made by a clean look {:.0}, after a walk {:.0}, refused (moved \
             during the look) {:.0}; bumps: journal/guard bits {:.0} (cells met {:.0}), remaps {:.0}, shader writes {:.0}, \
             landings/copy-backs {:.0}, card unknown {:.0}, merges {:.0}; cells {}; verify: agreed {:.0}, old path took equal \
             bytes {:.0} ({:.1} KiB), MUST BE 0: took bytes that DIFFERED {:.0} ({:.1} KiB), since the start {}{}",
            mode_name(CLEAN_COUNT.mode()),
            if mixed { " (mode changed in this window)" } else { "" },
            f,
            per(L_LOOKS),
            per(L_PORT_ON),
            per(L_CLEAN),
            per(L_CLEAN_PORT_ON),
            per(L_IN_REFRESH),
            per(A_FED),
            per(A_PUBLISHED),
            per(A_AHEAD),
            per(L_MOVED),
            per(L_NO_PROOF),
            per(L_NOT_ANSWERED),
            per(N_WINDOW),
            per(N_OTHER_COPY),
            per(N_EXEMPT),
            per(N_MODES),
            per(N_NOT_WATCHED),
            per(P_LOOK),
            per(P_WALK),
            per(P_LATE),
            per(B_JOURNAL),
            per(B_MET),
            per(B_REMAP),
            per(B_SHADER),
            per(B_LANDED),
            per(B_CARD_UNKNOWN),
            per(B_MERGE),
            CELLS.load(Relaxed),
            per(V_AGREE),
            per(V_TOOK_EQUAL),
            c[V_TOOK_EQUAL_BYTES] as f64 / 1024.0 / f,
            per(V_DIFFERED),
            c[V_DIFFERED_BYTES] as f64 / 1024.0 / f,
            DIFFERED_ALL.load(Relaxed),
            if samples.is_empty() { String::new() } else { format!("; samples: {}", samples.join(" | ")) },
        );
    }
    if REFRESH_TAIL.asked() {
        tracing::info!(
            "round24 refresh tail (VICTORY_REFRESH_TAIL={}{}), per frame over {:.0} frames: fronts {:.1}, refreshes cut {:.1} into \
             {:.1} pieces (VICTORY_REFRESH_TAIL_MB={}), queued jobs run by the waiting thread {:.1}, waits for others' last jobs \
             {:.1} in {:.3} ms",
            mode_name(REFRESH_TAIL.mode()),
            if mixed { " (mode changed in this window)" } else { "" },
            f,
            per(T_FRONTS),
            per(T_CUT),
            per(T_PIECES),
            refresh_tail_piece() >> 20,
            per(T_STOLEN),
            per(T_WAITS),
            c[T_WAIT_NS] as f64 / 1e6 / f,
        );
    }
}

/// `VICTORY_CLEAN_COUNT_WINDOWS=1`: windows of title memory outside buffers (not mapped ones) are answered too.
pub(crate) fn windows_too() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_CLEAN_COUNT_WINDOWS"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests share the epoch and the index: one at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn one() -> std::sync::MutexGuard<'static, ()> {
        SERIAL.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn a_proof_stands_until_a_bump_meets_its_chunks() {
        let _one = one();
        let cell = Cell::new(0x1000_0000, 0x1000_0000 + 3 * CHUNK);
        let n = SEQ.fetch_add(1, SeqCst) + 1;
        assert!(cell.prove(0x1000_0000, 0x1000_0000 + CHUNK, n));
        assert_eq!(cell.answers(0x1000_0000 + 0x100, 0x1000_0000 + 0x200), Answer::Clean);
        // Outside the proof: no answer.
        assert_eq!(cell.answers(0x1000_0000, 0x1000_0000 + 2 * CHUNK), Answer::NoProof);
        // A bump in another chunk leaves it standing.
        cell.bump(0x1000_0000 + 2 * CHUNK, 0x1000_0000 + 2 * CHUNK + 1, SEQ.fetch_add(1, SeqCst) + 1);
        assert_eq!(cell.answers(0x1000_0000, 0x1000_0000 + CHUNK), Answer::Clean);
        // A bump in its chunk: moved.
        cell.bump(0x1000_0000 + 5, 0x1000_0000 + 6, SEQ.fetch_add(1, SeqCst) + 1);
        assert_eq!(cell.answers(0x1000_0000, 0x1000_0000 + CHUNK), Answer::Moved);
    }

    #[test]
    fn a_look_that_a_bump_overtook_makes_no_proof() {
        let _one = one();
        let cell = Cell::new(0x2000_0000, 0x2000_0000 + CHUNK);
        let n = seq_now();
        cell.bump(0x2000_0000, 0x2000_0001, SEQ.fetch_add(1, SeqCst) + 1);
        assert!(!cell.prove(0x2000_0000, 0x2000_0000 + CHUNK, n));
        assert_eq!(cell.answers(0x2000_0000, 0x2000_0000 + 16), Answer::NoProof);
    }

    #[test]
    fn the_copys_own_events_move_every_proof() {
        let _one = one();
        let cell = Cell::new(0x3000_0000, 0x3000_0000 + 2 * CHUNK);
        assert!(cell.prove(0x3000_0000, 0x3000_0000 + 2 * CHUNK, seq_now()));
        assert_eq!(cell.answers(0x3000_0000, 0x3000_0000 + 2 * CHUNK), Answer::Clean);
        cell.bump_all(B_SHADER);
        assert_eq!(cell.answers(0x3000_0000, 0x3000_0000 + 2 * CHUNK), Answer::Moved);
    }

    #[test]
    fn proofs_join_where_they_meet_at_the_older_number() {
        let _one = one();
        let p = |from, to, n| Proof { from, to, n, epoch: (1, 1) };
        let all = |q: &Proof| q.n != 0;
        let out = merge_proofs([p(0, 10, 5), Proof::default()], p(10, 20, 7), all);
        assert_eq!((out[0].from, out[0].to, out[0].n), (0, 20, 5));
        // Apart: the new one first, the longest other kept.
        let out = merge_proofs([p(0, 10, 5), p(100, 300, 6)], p(50, 60, 7), all);
        assert_eq!((out[0].from, out[0].to), (50, 60));
        assert_eq!((out[1].from, out[1].to), (100, 300));
        // One that does not stand is dropped, not joined.
        let out = merge_proofs([p(0, 10, 5), Proof::default()], p(10, 20, 7), |q: &Proof| q.from != 0);
        assert_eq!((out[0].from, out[0].to, out[0].n), (10, 20, 7));
        assert_eq!(out[1].n, 0);
    }

    #[test]
    fn an_epoch_change_ends_every_proof() {
        let _one = one();
        let cell = Cell::new(0x4000_0000, 0x4000_0000 + CHUNK);
        assert!(cell.prove(0x4000_0000, 0x4000_0000 + CHUNK, seq_now()));
        assert_eq!(cell.answers(0x4000_0000, 0x4000_0000 + 64), Answer::Clean);
        EPOCH.fetch_add(1, SeqCst);
        assert_eq!(cell.answers(0x4000_0000, 0x4000_0000 + 64), Answer::NoProof);
    }

    #[test]
    fn bumps_through_the_index_reach_every_copy_over_the_memory() {
        let _one = one();
        let a = cell_for(0x5000_0000, 0x5000_0000 + 2 * CHUNK);
        let b = cell_for(0x5000_0000 + CHUNK + 0x1000, 0x5000_0000 + CHUNK + 0x2000);
        assert!(a.prove(0x5000_0000, 0x5000_0000 + 2 * CHUNK, seq_now()));
        assert!(b.prove(0x5000_0000 + CHUNK + 0x1000, 0x5000_0000 + CHUNK + 0x2000, seq_now()));
        bump_over(0x5000_0000 + CHUNK + 0x1800, 0x5000_0000 + CHUNK + 0x1900, B_JOURNAL);
        assert_eq!(a.answers(0x5000_0000 + CHUNK, 0x5000_0000 + CHUNK + 16), Answer::Moved);
        assert_eq!(a.answers(0x5000_0000, 0x5000_0000 + 16), Answer::Clean);
        assert_eq!(b.answers(0x5000_0000 + CHUNK + 0x1000, 0x5000_0000 + CHUNK + 0x1010), Answer::Moved);
        cell_gone(&a);
        cell_gone(&b);
        sweep();
    }

    #[test]
    fn pieces_cut_on_lines_and_cover_the_range() {
        let _one = one();
        let line = crate::watch::PAGE;
        let (from, to) = (3 * line + 100, 3 * line + 100 + 40 * line + 7);
        let p = pieces(from, to, 16 * line);
        assert_eq!(p.first().unwrap().0, from);
        assert_eq!(p.last().unwrap().1, to);
        for w in p.windows(2) {
            assert_eq!(w[0].1, w[1].0);
            assert_eq!(w[0].1 % line, 0);
        }
        assert!(p.iter().all(|&(a, b)| b - a <= 16 * line));
        assert_eq!(pieces(0, line, 0), vec![(0, line)]);
    }
}
