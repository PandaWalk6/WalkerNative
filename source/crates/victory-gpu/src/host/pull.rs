//! (Engineer R, `fault-sites\refresh-work.md`) `VICTORY_POOL_PULL=1|verify` (every build, default off; live in a
//! `VICTORY_AB` list in diagnostics builds; engineer R2 gave it its release path): the pool's told bytes go to the
//! graphics buffer's copy in the card's memory straight out of the title's own memory, copied by the card; nothing is
//! read, compared or copied on the CPU for them.
//!
//! Pool C (the constant pool and the per-draw descriptor tables in the 174 MiB graphics buffer) is told exactly: each
//! block once, at its list's submission (`VICTORY_LEDGER_SUBMIT_TELL`), when its bytes are final (the title writes a
//! block only before it closes the list, and reuses its page only after our fence for the submissions that read it,
//! which is told only once the card has run them). Until now such a block went title memory -> the copy's CPU side
//! (read and compared line by line: 99.6 % of the lines differ) -> the submission's send memory (a memcpy) -> the card
//! side (a card copy): three copies, two of them on the CPU, on the submitting thread's critical path. A native PC
//! renderer writes those bytes once.
//!
//! With `1`: the graphics buffer's committed section (the title's own memory, `crate::inplace::place_graphics_section`)
//! is opened as a heap once and a buffer placed over it; a refresh of the graphics buffer's copy that takes told pool
//! runs (`Shadow::update_exact`) hands those runs here instead of reading them; the submission's send list
//! (`Host::card_before`) copies them on the card from the title's memory into the card side, after the sends it already
//! has (so a send of the same bytes out of the CPU side cannot overwrite them). The card reads the bytes when the list
//! runs, as the console's card does: for told-at-submit blocks those are the final bytes. The copy's CPU side keeps
//! what it had for those runs (it is no longer the card side's reference there): nothing reads it for pool bytes but
//! the told check, which lets pulled ranges off by name, and a later compare of a run told again (it then finds the
//! title's bytes different and sends them: correct, only more).
//!
//! With `verify`: the CPU path as before, and the same runs also copied by the card out of the title's memory into a
//! verify buffer; when the submission has run, each pulled byte is compared with what the CPU path took at preparing
//! (snapshotted when the list is recorded). A difference is a byte the title changed between our preparing and the
//! card's run: the race this mode trades. Line every 5 s: `pool pull (VICTORY_POOL_PULL ...)`.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use super::*;
use crate::shadow::Shadow;

/// 0 off, 1 on, 2 verify; live through `VICTORY_AB`.
pub(crate) fn mode() -> u8 {
    static SET: OnceLock<u8> = OnceLock::new();
    let set = *SET.get_or_init(|| {
        let v = match std::env::var("VICTORY_POOL_PULL").as_deref().map(str::trim) {
            Ok("1") => 1,
            Ok("verify") => 2,
            _ => 0,
        };
        if v != 0 {
            tracing::info!(mode = v, "pool pull (VICTORY_POOL_PULL, engineer R): told pool runs go to the card side by card copies out of the title's own memory{}", if v == 2 { " (verify: as well as the CPU path, compared)" } else { "" });
        }
        v
    });
    if set == 0 {
        return 0;
    }
    #[cfg(feature = "diagnostics")]
    if crate::ab::pick("VICTORY_POOL_PULL") == Some(false) {
        return 0;
    }
    set
}

/// The graphics buffer's section, opened, and a buffer over it.
struct Source {
    start: usize,
    placed: crate::inplace::Placed,
}

// SAFETY: a D3D12 heap and buffer (free-threaded).
unsafe impl Send for Source {}
unsafe impl Sync for Source {}

static SOURCE: OnceLock<Option<Source>> = OnceLock::new();

/// The source for the copy starting at `start`, opened at the first ask; `None` if it cannot be (logged once).
fn source(start: usize) -> Option<&'static Source> {
    let s = SOURCE.get_or_init(|| match crate::inplace::place_graphics_section(start as u64) {
        Some((placed, _section)) => {
            tracing::info!(start = format_args!("{start:#x}"), gpu = format_args!("{:#x}", placed.gpu), "pool pull: the graphics buffer's section opened as a heap, a buffer over it");
            Some(Source { start, placed })
        }
        None => {
            tracing::warn!(start = format_args!("{start:#x}"), "pool pull: the graphics buffer's section could not be opened: the CPU path stays");
            None
        }
    });
    s.as_ref().filter(|s| s.start == start)
}

/// Runs (offsets in the copy) to copy on the card at the next send, and the copy.
struct Pending {
    copy: Option<Weak<Shadow>>,
    runs: Vec<(usize, usize)>,
    verify: bool,
}

static PENDING: Mutex<Pending> = Mutex::new(Pending { copy: None, runs: Vec::new(), verify: false });

// Counters since the last line: runs and bytes pulled (or verified), submissions; verify: bytes compared, differing,
// runs differing; refused (no source), the told check's let-offs.
static N: [AtomicU64; 12] = [const { AtomicU64::new(0) }; 12];
const PULL_RUNS: usize = 0;
const PULL_BYTES: usize = 1;
const SUBMISSIONS: usize = 2;
const V_BYTES: usize = 3;
const V_DIFFER: usize = 4;
const V_RUNS_DIFFER: usize = 5;
const REFUSED: usize = 6;
const LET_OFF: usize = 7;
const V_SKIPPED: usize = 8;
const RECORD_NS: usize = 9;
const MARKS_SKIPPED: usize = 10;
const CPU_SIDE_RUNS: usize = 11;

/// Whether the pulled runs are copied by the card into the copy's CPU side too (`VICTORY_POOL_PULL_CPU=0`: not; on by
/// default with the pull). Without it the CPU side keeps older bytes there, and the ledger's net, which compares exempt
/// memory with the copies' CPU sides, finds them all different (+0.75 ms a frame of its drain in `ref-ab4-s-prison`).
fn cpu_side_too() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_POOL_PULL_CPU").is_none_or(|v| v != "0"))
}

/// Whether `shadow` is the copy pulled into: the graphics buffer's, in the card's memory, alone on its resource.
fn target(shadow: &Shadow) -> bool {
    shadow.carded() && !shadow.shared_card() && shadow.span().1 == crate::inplace::GRAPHICS_BYTES
}

/// (`Shadow::update_exact`, the pool's told runs `told` (title addresses) of `shadow`.) 0: not pulled (the CPU path
/// takes them as before); 1: pulled (the caller does not read them); 2: verify (the caller takes them as before too).
pub(crate) fn told(shadow: &Shadow, told: &[(usize, usize)]) -> u8 {
    let m = mode();
    if m == 0 || told.is_empty() || !target(shadow) {
        return 0;
    }
    let start = shadow.span().0 as usize;
    if source(start).is_none() {
        N[REFUSED].fetch_add(1, Relaxed);
        return 0;
    }
    let Some(me) = shadow.card_me() else {
        return 0;
    };
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if p.copy.as_ref().is_some_and(|w| !std::ptr::eq(w.as_ptr(), Arc::as_ptr(&me))) {
        // Another copy (a new graphics buffer): what was pending goes the CPU way? It was not read: take it whole.
        p.runs.clear();
    }
    p.copy = Some(Arc::downgrade(&me));
    p.verify = m == 2;
    let bytes: usize = told.iter().map(|&(a, b)| b - a).sum();
    p.runs.extend(told.iter().map(|&(a, b)| (a - start, b - start)));
    N[PULL_RUNS].fetch_add(told.len() as u64, Relaxed);
    N[PULL_BYTES].fetch_add(bytes as u64, Relaxed);
    m
}

/// What a submission's send list copies on the card (taken by [`Host::card_before`]).
pub(super) struct Taken {
    pub(super) copy: Arc<Shadow>,
    runs: Vec<(usize, usize)>,
    verify: bool,
}

/// (`Host::card_before`, after the refreshes) What is pending, if any.
pub(super) fn take() -> Option<Taken> {
    let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if p.runs.is_empty() {
        return None;
    }
    let runs = std::mem::take(&mut p.runs);
    let copy = p.copy.as_ref()?.upgrade()?;
    // Joined: sorted, touching runs one.
    let mut runs = runs;
    runs.sort_unstable();
    let mut joined: Vec<(usize, usize)> = Vec::with_capacity(runs.len());
    for (a, b) in runs {
        match joined.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => joined.push((a, b)),
        }
    }
    N[SUBMISSIONS].fetch_add(1, Relaxed);
    Some(Taken { copy, runs: joined, verify: p.verify })
}

/// The verify buffer: CPU-readable memory the card copies the pulled bytes into, a ring.
struct VerifyRing {
    buffer: ID3D12Resource,
    data: usize,
    size: u64,
    at: u64,
}

// SAFETY: a D3D12 buffer and its mapping, used under the mutex.
unsafe impl Send for VerifyRing {}

static RING: Mutex<Option<VerifyRing>> = Mutex::new(None);
const RING_BYTES: u64 = 64 << 20;
/// At most this much verified a submission.
const VERIFY_MOST: usize = 8 << 20;

/// A submission's verify: where in the ring each run went and what the CPU path took.
pub(super) struct Verify {
    pieces: Vec<(usize, usize, usize)>,
    taken: Vec<u8>,
    data: usize,
}

impl Taken {
    /// Records the card copies into `list` (an open list of ours, after the sends to the copy). `state`: the copy's
    /// card side's state there (`None`: common).
    ///
    /// # Safety
    /// An open list of ours; the copy's card side is live.
    pub(super) unsafe fn record(&self, host: &Host, list: &ID3D12GraphicsCommandList, state: Option<D3D12_RESOURCE_STATES>) -> Option<Verify> {
        let began = std::time::Instant::now();
        let start = self.copy.span().0 as usize;
        let src = source(start)?;
        let src_bias = src.placed.bias;
        let out = if self.verify {
            self.record_verify(host, list, &src.placed.buffer, src_bias)
        } else {
            // SAFETY: the caller's.
            unsafe {
                let back = state.filter(|&was| was != D3D12_RESOURCE_STATE_COPY_DEST);
                if let Some(was) = back {
                    list.ResourceBarrier(&[transition(&self.copy.buffer, was, D3D12_RESOURCE_STATE_COPY_DEST)]);
                }
                for &(a, b) in &self.runs {
                    list.CopyBufferRegion(&self.copy.buffer, self.copy.card_offset(a as u64), &src.placed.buffer, src_bias + a as u64, (b - a) as u64);
                }
                // (R2) Back to the state the sends left it in: the hash passes that follow in this list read the card
                // side (pieces a send and a pulled run share), and must see the pulled bytes (the barrier orders the
                // copies before them).
                if let Some(was) = back {
                    list.ResourceBarrier(&[transition(&self.copy.buffer, D3D12_RESOURCE_STATE_COPY_DEST, was)]);
                }
                // The copy's CPU side too, by the card (it is GPU-writable memory of ours): what reads it (the ledger's
                // net, a later compare, the told check of later submissions) finds the title's bytes there once the
                // list has run, as when the CPU took them. No CPU work.
                if cpu_side_too()
                    && let Some((staging, _, _)) = self.copy.card_sides()
                {
                    for &(a, b) in &self.runs {
                        list.CopyBufferRegion(staging, a as u64, &src.placed.buffer, src_bias + a as u64, (b - a) as u64);
                    }
                    N[CPU_SIDE_RUNS].fetch_add(self.runs.len() as u64, Relaxed);
                }
            }
            None
        };
        N[RECORD_NS].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
        out
    }

    fn record_verify(&self, host: &Host, list: &ID3D12GraphicsCommandList, src: &ID3D12Resource, src_bias: u64) -> Option<Verify> {
        let mut ring = RING.lock().unwrap_or_else(|e| e.into_inner());
        if ring.is_none() {
            let (buffer, data) = host.shared_buffer(RING_BYTES)?;
            name(&buffer, || "pool pull: verify ring".into());
            *ring = Some(VerifyRing { buffer, data: data as usize, size: RING_BYTES, at: 0 });
        }
        let ring = ring.as_mut()?;
        let mut pieces = Vec::new();
        let mut taken = Vec::new();
        let mut budget = VERIFY_MOST;
        let held = self.copy.card_data() as usize;
        for &(a, b) in &self.runs {
            let n = (b - a).min(budget);
            if n == 0 {
                N[V_SKIPPED].fetch_add((b - a) as u64, Relaxed);
                continue;
            }
            if ring.at + n as u64 > ring.size {
                ring.at = 0;
            }
            let at = ring.at;
            ring.at += (n as u64).next_multiple_of(256);
            // SAFETY: an open list of ours; the source and the ring are live, the ranges inside them.
            unsafe { list.CopyBufferRegion(&ring.buffer, at, src, src_bias + a as u64, n as u64) };
            // What the CPU path took (its CPU side, as its refresh left it).
            let from = taken.len();
            // SAFETY: inside the copy's CPU side.
            taken.extend_from_slice(unsafe { std::slice::from_raw_parts((held + a) as *const u8, n) });
            pieces.push((at as usize, from, n));
            budget -= n;
            if n < b - a {
                N[V_SKIPPED].fetch_add((b - a - n) as u64, Relaxed);
            }
        }
        Some(Verify { pieces, taken, data: ring.data })
    }
}

impl Verify {
    /// (`Host::card_done`) The submission has run: the pulled bytes against what the CPU path took.
    pub(super) fn judge(self) {
        let (mut bytes, mut differ, mut runs) = (0u64, 0u64, 0u64);
        for &(at, from, n) in &self.pieces {
            // SAFETY: the ring's mapping, written by the card, which has run the submission.
            let card = unsafe { std::slice::from_raw_parts((self.data + at) as *const u8, n) };
            let cpu = &self.taken[from..from + n];
            bytes += n as u64;
            let d = card.iter().zip(cpu).filter(|(x, y)| x != y).count() as u64;
            if d != 0 {
                differ += d;
                runs += 1;
            }
        }
        N[V_BYTES].fetch_add(bytes, Relaxed);
        N[V_DIFFER].fetch_add(differ, Relaxed);
        N[V_RUNS_DIFFER].fetch_add(runs, Relaxed);
    }
}

/// (`Shadow::card_unknown_mark`) Whether the pool's lines of `shadow` are left unmarked: its told pool runs are pulled
/// whole (mode 1), so no compare needs them. A line marked before stays marked (an off phase's compare forces it whole).
pub(crate) fn skips_marks(shadow: &Shadow) -> bool {
    mode() == 1 && target(shadow) && SOURCE.get().is_some_and(Option::is_some)
}

/// Bytes of pool lines not marked card unknown.
pub(crate) fn mark_skipped(bytes: usize) {
    N[MARKS_SKIPPED].fetch_add(bytes as u64, Relaxed);
}

/// (The told check) `[at, at + len)` of `shadow` is pool memory pulled by the card: its CPU side is not the reference.
#[cfg(feature = "diagnostics")]
pub(crate) fn lets_off(shadow: &Shadow, at: usize, len: usize) -> bool {
    if mode() != 1 || !target(shadow) || SOURCE.get().is_none_or(Option::is_none) {
        return false;
    }
    let pool = crate::ledger::pool_range();
    let off = pool.0 < at + len && at < pool.1;
    if off {
        N[LET_OFF].fetch_add(1, Relaxed);
    }
    off
}

/// Every 5 s.
pub(crate) fn line(frames: f64) {
    let v: [u64; 12] = std::array::from_fn(|i| N[i].swap(0, Relaxed));
    if v.iter().all(|&x| x == 0) {
        return;
    }
    let f = |x: u64| x as f64 / frames;
    tracing::info!(
        "pool pull (VICTORY_POOL_PULL={}, engineer R), per frame: {:.0} runs, {:.2} MiB pulled by the card out of the title's memory in {:.1} submissions (recorded in {:.3} ms); refused (no source) {:.1}; told check let-offs {:.1}; pool lines left unmarked (card unknown) {:.1} MiB; runs copied into the CPU side too {:.0}; VERIFY: {:.2} MiB compared, BYTES DIFFERENT {:.1} in {:.2} runs (0 is the goal: the title changed them between our preparing and the card's run), {:.2} MiB over the budget",
        mode(),
        f(v[PULL_RUNS]),
        f(v[PULL_BYTES]) / (1 << 20) as f64,
        f(v[SUBMISSIONS]),
        f(v[RECORD_NS]) / 1e6,
        f(v[REFUSED]),
        f(v[LET_OFF]),
        f(v[MARKS_SKIPPED]) / (1 << 20) as f64,
        f(v[CPU_SIDE_RUNS]),
        f(v[V_BYTES]) / (1 << 20) as f64,
        f(v[V_DIFFER]),
        f(v[V_RUNS_DIFFER]),
        f(v[V_SKIPPED]) / (1 << 20) as f64,
    );
}
