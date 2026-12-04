//! (Engineer D1, `VICTORY_TEX_AHEAD`, default off) The texture pass's recheck prints computed ahead
//! (`fault-sites\textures-ahead.md`).
//!
//! `draw.rs` `heap_textures` looks at a slot uploaded whole (or found holding the same bytes) again five times
//! (`RECHECK_FRAMES`): a print of up to 48 KiB of its title memory (`texture::fingerprint`) compared with the one
//! taken before. A print is a function of title memory alone. Here the prints of a chunk of due slots ([`CHUNK`])
//! are computed by helper threads and by the pass's own thread just before the pass walks that chunk; the walk is
//! today's, in today's order, with today's decisions, and takes a value only if the slot still names the same
//! memory (address and length) and the value is there. It never waits for a helper: a value not there yet is
//! computed by the walk itself, as today.
//!
//! - `VICTORY_TEX_AHEAD` unset or `0`: off (nothing here runs); `verify`: the helpers' prints are made and compared
//!   with the print the walk makes itself, which the walk uses (today's decisions); `1`: the helpers' prints used.
//!   Heap and early passes only: a bake's pass is never changed.
//! - `VICTORY_TEX_AHEAD_THREADS`: helpers (default 3, 1..8), at normal priority.
//! - `VICTORY_TEX_AHEAD_SPLIT=1` (any mode, also off): time per step of every pass over 10 ms, a line each.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Instant;

/// Due slots walked per chunk: the prints of a chunk are made at most one chunk's walk before their use.
pub(crate) const CHUNK: usize = 64;
/// A chunk with fewer recheck slots than this is left to the walk (helpers would cost more than they save).
const LEAST: usize = 8;

/// 0 off, 1 on, 2 verify.
pub(crate) fn mode() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("VICTORY_TEX_AHEAD").ok().as_deref().map(str::trim) {
        Some("1") => 1,
        Some(v) if v.eq_ignore_ascii_case("verify") => 2,
        _ => 0,
    })
}

fn threads() -> usize {
    static COUNT: OnceLock<usize> = OnceLock::new();
    *COUNT.get_or_init(|| {
        std::env::var("VICTORY_TEX_AHEAD_THREADS")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .unwrap_or(3)
            .clamp(1, 8)
    })
}

/// Microseconds since the first ask (the moments of reads, for verify).
fn now_us() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// Counters since the start (the 5-s line).
static C: [AtomicU64; 18] = [const { AtomicU64::new(0) }; 18];
const CHUNKS: usize = 0;
const POSTED: usize = 1;
const BY_HELPERS: usize = 2;
const BY_PASS: usize = 3;
const USED: usize = 4;
const NOT_READY: usize = 5;
const MOVED: usize = 6;
const UNPREPARED: usize = 7;
const COMPARED: usize = 8;
const VALUE_DIFF: usize = 9;
const VERDICT_DIFF: usize = 10;
const LATE_RISK: usize = 11;
const EARLY: usize = 12;
const THIRD_SAME: usize = 13;
const AGE_SUM: usize = 14;
const AGE_MAX: usize = 15;
const SMALL: usize = 16;
const HELPER_BATCHES: usize = 17;

/// The prints of one chunk.
struct Batch {
    spans: Vec<(u64, u64)>,
    /// 0: not made yet (a print is never 0).
    prints: Vec<AtomicU64>,
    /// When each was read (µs, [`now_us`]).
    read_at: Vec<AtomicU64>,
    next: AtomicUsize,
}

impl Batch {
    /// Makes prints until none is left to take; how many it made.
    fn work(&self) -> u64 {
        let mut made = 0;
        loop {
            let i = self.next.fetch_add(1, Ordering::AcqRel);
            let Some(&(at, len)) = self.spans.get(i) else {
                return made;
            };
            let when = now_us();
            let print = crate::texture::fingerprint(at, len);
            self.read_at[i].store(when, Ordering::Relaxed);
            self.prints[i].store(print, Ordering::Release);
            made += 1;
        }
    }

    fn exhausted(&self) -> bool {
        self.next.load(Ordering::Acquire) >= self.spans.len()
    }
}

impl Work for Batch {
    fn help(&self) {
        let _working = crate::timeline::span("helper: texture prints ahead");
        let made = self.work();
        if made > 0 {
            C[BY_HELPERS].fetch_add(made, Ordering::Relaxed);
            C[HELPER_BATCHES].fetch_add(1, Ordering::Relaxed);
        }
    }

    fn exhausted(&self) -> bool {
        Batch::exhausted(self)
    }
}

/// Work for the texture pass's helper threads (the prints of [`prepare`]; `crate::tex_par`'s windows): taken
/// first come, first served, by every helper until it says it is exhausted.
pub(crate) trait Work: Send + Sync {
    /// Called by a helper: does what is left to take.
    fn help(&self);
    fn exhausted(&self) -> bool;
}

struct Pool {
    queue: Mutex<Vec<Arc<dyn Work>>>,
    more: Condvar,
}

fn pool() -> &'static Pool {
    static POOL: OnceLock<Pool> = OnceLock::new();
    static STARTED: std::sync::Once = std::sync::Once::new();
    let pool = POOL.get_or_init(|| Pool { queue: Mutex::new(Vec::new()), more: Condvar::new() });
    STARTED.call_once(|| {
        let helpers = threads();
        tracing::info!(
            helpers,
            mode = mode(),
            "texture pass helpers (VICTORY_TEX_AHEAD, VICTORY_TEX_PASS_PAR; VICTORY_TEX_AHEAD_THREADS)"
        );
        for i in 0..helpers {
            let _ = std::thread::Builder::new().name(format!("victory-tex-ahead-{i}")).spawn(move || {
                let pool = POOL.get().expect("made above");
                loop {
                    let work = {
                        let mut queue = pool.queue.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            queue.retain(|w| !w.exhausted());
                            if let Some(w) = queue.first() {
                                break w.clone();
                            }
                            queue = pool.more.wait(queue).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    work.help();
                }
            });
        }
    });
    pool
}

/// The helper threads (`VICTORY_TEX_AHEAD_THREADS`, default 3).
pub(crate) fn helpers() -> usize {
    threads()
}

/// `work` for the helpers, `wake` of them woken (at most all).
pub(crate) fn post(work: Arc<dyn Work>, wake: usize) {
    let pool = pool();
    pool.queue.lock().unwrap_or_else(|e| e.into_inner()).push(work);
    if wake >= threads() {
        pool.more.notify_all();
    } else {
        (0..wake).for_each(|_| pool.more.notify_one());
    }
}

/// `work` taken back: no helper starts on it from now on (one at it goes on until it is exhausted).
pub(crate) fn withdraw(work: &Arc<dyn Work>) {
    pool().queue.lock().unwrap_or_else(|e| e.into_inner()).retain(|w| !Arc::ptr_eq(w, work));
}

/// The prints made ahead for the chunk the walk is in.
#[derive(Default)]
pub(crate) struct Chunk {
    /// The chunk's first position in the pass's due list.
    from: usize,
    /// Per slot of the chunk (by position): the memory its print was made for, and its place in the batch.
    keys: Vec<Option<(u64, u64, usize)>>,
    batch: Option<Arc<Batch>>,
}

/// The prints of the recheck slots among `slots` (the due list from `from` on, at most [`CHUNK`]), made by the
/// helpers and this thread; returns when none is left to take (some may still be in a helper's hands).
pub(crate) fn prepare(host: &crate::descriptor::host::HostHeap, from: usize, slots: &[(u32, u64)]) -> Chunk {
    C[CHUNKS].fetch_add(1, Ordering::Relaxed);
    let mut keys = Vec::with_capacity(slots.len());
    let mut spans = Vec::new();
    for &(index, _) in slots {
        keys.push(host.texture_slot_checked(index).map(|(at, len, ..)| {
            spans.push((at, len));
            (at, len, spans.len() - 1)
        }));
    }
    if spans.len() < LEAST {
        C[SMALL].fetch_add(1, Ordering::Relaxed);
        return Chunk { from, keys: Vec::new(), batch: None };
    }
    C[POSTED].fetch_add(spans.len() as u64, Ordering::Relaxed);
    let n = spans.len();
    let batch = Arc::new(Batch {
        spans,
        prints: (0..n).map(|_| AtomicU64::new(0)).collect(),
        read_at: (0..n).map(|_| AtomicU64::new(0)).collect(),
        next: AtomicUsize::new(0),
    });
    // One helper per 8 prints beyond what this thread takes, at most all.
    let work: Arc<dyn Work> = batch.clone();
    post(work.clone(), (n / LEAST).min(threads()));
    let made = batch.work();
    C[BY_PASS].fetch_add(made, Ordering::Relaxed);
    withdraw(&work);
    Chunk { from, keys, batch: Some(batch) }
}

impl Chunk {
    /// The print made ahead for the slot at `pos` of the pass if it was made for (`at`, `len`), with when it was
    /// read; None: not prepared, the slot names other memory now, or not made yet.
    fn take(&self, pos: usize, at: u64, len: u64) -> Option<(u64, u64)> {
        let batch = self.batch.as_ref()?;
        let Some(&Some((was_at, was_len, i))) = pos.checked_sub(self.from).and_then(|k| self.keys.get(k)) else {
            C[UNPREPARED].fetch_add(1, Ordering::Relaxed);
            return None;
        };
        if (was_at, was_len) != (at, len) {
            C[MOVED].fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let print = batch.prints[i].load(Ordering::Acquire);
        if print == 0 {
            C[NOT_READY].fetch_add(1, Ordering::Relaxed);
            return None;
        }
        Some((print, batch.read_at[i].load(Ordering::Relaxed)))
    }
}

/// The recheck look's print of the slot at `pos` (`at`, `len`; `stored` the print it is compared with): with
/// `ahead` off, today's `fingerprint`; on, the one made ahead if there; verify, today's, compared with the one made
/// ahead.
pub(crate) fn print(chunk: &Chunk, ahead: bool, pos: usize, index: u32, at: u64, len: u64, stored: u64) -> u64 {
    if !ahead {
        return crate::texture::fingerprint(at, len);
    }
    let made = chunk.take(pos, at, len);
    if let Some((_, read_at)) = made {
        let age = now_us().saturating_sub(read_at);
        C[AGE_SUM].fetch_add(age, Ordering::Relaxed);
        C[AGE_MAX].fetch_max(age, Ordering::Relaxed);
    }
    if mode() == 1 {
        return match made {
            Some((print, _)) => {
                C[USED].fetch_add(1, Ordering::Relaxed);
                print
            }
            None => crate::texture::fingerprint(at, len),
        };
    }
    // Verify: today's look decides.
    let today = crate::texture::fingerprint(at, len);
    if let Some((helper, read_at)) = made {
        C[COMPARED].fetch_add(1, Ordering::Relaxed);
        if helper != today {
            let n = C[VALUE_DIFF].fetch_add(1, Ordering::Relaxed);
            let (helper_same, today_same) = (helper == stored, today == stored);
            if helper_same != today_same {
                C[VERDICT_DIFF].fetch_add(1, Ordering::Relaxed);
                C[if helper_same { LATE_RISK } else { EARLY }].fetch_add(1, Ordering::Relaxed);
            }
            // A third read: the same as today's says the memory was written between the two reads.
            let third = crate::texture::fingerprint(at, len);
            if third == today {
                C[THIRD_SAME].fetch_add(1, Ordering::Relaxed);
            }
            if n < 40 {
                tracing::warn!(
                    slot = index,
                    address = format_args!("{at:#x}"),
                    bytes = len,
                    helper_same,
                    today_same,
                    third_as_today = third == today,
                    helper_read_us_before = now_us().saturating_sub(read_at),
                    "texture prints ahead (verify): the print made ahead differs from today's"
                );
            }
        }
    }
    today
}

/// The counters' line, at most every 5 s.
pub(crate) fn line() {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = crate::host::now_ms();
    let next = NEXT.load(Ordering::Relaxed);
    if now < next || NEXT.compare_exchange(next, now + 5000, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    let c = |i: usize| C[i].load(Ordering::Relaxed);
    let taken = c(USED) + c(COMPARED);
    tracing::info!(
        "texture prints ahead (VICTORY_TEX_AHEAD={}), since the start: {} chunks ({} left to the walk as small), {} prints made \
         ahead ({} by the helpers in {} turns, {} by the pass's thread); taken by the walk: {} used, {} compared; made by \
         the walk: {} not made yet, {} slot names other memory now, {} not prepared; age of a taken print {:.2} ms on \
         average, {:.2} ms at most; verify: {} prints differ, {} verdicts differ ({} the helper's same and today's changed, \
         {} the other way), {} of the differing equal to a third read",
        match mode() {
            1 => "1",
            2 => "verify",
            _ => "0",
        },
        c(CHUNKS),
        c(SMALL),
        c(POSTED),
        c(BY_HELPERS),
        c(HELPER_BATCHES),
        c(BY_PASS),
        c(USED),
        c(COMPARED),
        c(NOT_READY),
        c(MOVED),
        c(UNPREPARED),
        c(AGE_SUM) as f64 / 1e3 / taken.max(1) as f64,
        c(AGE_MAX) as f64 / 1e3,
        c(VALUE_DIFF),
        c(VERDICT_DIFF),
        c(LATE_RISK),
        c(EARLY),
        c(THIRD_SAME)
    );
}

// ---- `VICTORY_TEX_AHEAD_SPLIT=1`: where a long pass spends its time (S1's "stage 0"), every step of the walk timed
// from the step before it (nothing left out), and inside "upload" (`draw::readable` -> `texture::upload_from` ->
// `record_upload`) the same, by a thread-local that only the pass's own thread turns on while it runs.

pub(crate) const UPKEEP: usize = 0;
/// From the last step of a slot to the next slot's start: the slot-state call and `continue` of a slot left early.
pub(crate) const TAIL: usize = 1;
pub(crate) const PREP: usize = 2;
pub(crate) const RECHECK: usize = 3;
pub(crate) const MAPPED: usize = 4;
pub(crate) const OBJECT: usize = 5;
pub(crate) const ROOM: usize = 6;
pub(crate) const SHOWS: usize = 7;
pub(crate) const VIEWS: usize = 8;
pub(crate) const MISC: usize = 9;
pub(crate) const SAME: usize = 10;
pub(crate) const SAME_SHOW: usize = 11;
pub(crate) const NEW_PRINT: usize = 12;
pub(crate) const UPLOAD: usize = 13;
pub(crate) const AFTER_SHOW: usize = 14;
pub(crate) const DIAG: usize = 15;
pub(crate) const STAGED: usize = 16;
pub(crate) const AFTER_UPLOAD: usize = 17;
/// The walk's `resource::host_resource`: the host texture found (or made: [`HOST_TEXTURE_NEW`]).
pub(crate) const HOST_TEXTURE: usize = 18;
pub(crate) const HOST_TEXTURE_NEW: usize = 19;
/// (Engineer D2, `VICTORY_TEX_PASS_PAR`) The windows of jobs for the helpers made; the walk waiting for a job a
/// helper is doing.
pub(crate) const PAR_PREP: usize = 20;
pub(crate) const PAR_WAIT: usize = 21;
const KINDS: usize = 22;
const KIND_NAMES: [&str; KINDS] = [
    "upkeep", "tail", "prep", "recheck", "mapped", "object", "room", "shows", "views", "misc", "same", "same_show",
    "new_print", "upload", "after_show", "diag", "staged", "after_upload", "host_texture", "host_texture_new",
    "par_prep", "par_wait",
];

// Inside "upload".
pub(crate) const R_METER: usize = 0;
pub(crate) const R_BUFFER: usize = 1;
pub(crate) const R_ALIAS: usize = 2;
pub(crate) const R_HOST_COPY: usize = 3;
pub(crate) const F_PRE: usize = 4;
pub(crate) const F_HOST_COPY: usize = 5;
pub(crate) const F_STAGING: usize = 6;
pub(crate) const F_CHECKS: usize = 7;
pub(crate) const F_DELTA: usize = 8;
pub(crate) const F_METER: usize = 9;
pub(crate) const REC_PRE: usize = 10;
pub(crate) const REC_PRED: usize = 11;
pub(crate) const REC_COPIES: usize = 12;
pub(crate) const F_AFTER: usize = 13;
pub(crate) const F_UNLAPPED: usize = 14;
pub(crate) const R_TWIN: usize = 15;
pub(crate) const R_STATE: usize = 16;
pub(crate) const R_REST: usize = 17;
/// (Engineer D2) `texture::ahead::listed` apart from `f_host_copy`: the wait for an upload ahead on its way.
pub(crate) const F_LISTED: usize = 18;
const SUBS: usize = 19;
const SUB_NAMES: [&str; SUBS] = [
    "r_meter", "r_buffer", "r_alias", "r_host_copy", "f_pre", "f_host_copy", "f_staging", "f_checks", "f_delta",
    "f_meter", "rec_pre", "rec_pred", "rec_copies", "f_after", "f_unlapped", "r_twin", "r_state", "r_rest",
    "f_listed",
];

// What `upload_from` did, and where its staging came from.
pub(crate) const O_HOST_WRITTEN: usize = 0;
pub(crate) const O_FIRST_USE: usize = 1;
pub(crate) const O_NO_COPY: usize = 2;
pub(crate) const O_NO_STAGING: usize = 3;
pub(crate) const O_BAKE_DELTA: usize = 4;
pub(crate) const O_PLANE: usize = 5;
pub(crate) const O_CLEAN: usize = 6;
pub(crate) const O_RECORDED: usize = 7;
pub(crate) const O_STG_TABLE: usize = 8;
pub(crate) const O_STG_PIECE: usize = 9;
pub(crate) const O_STG_MADE: usize = 10;
pub(crate) const O_STG_REFUSED: usize = 11;
pub(crate) const O_SUBS_COPIED: usize = 12;
pub(crate) const O_SUBS_LEFT_OUT: usize = 13;
pub(crate) const O_HOST_COPY_NEW: usize = 14;
// The same-bytes look's answers: same; read and differs; no bytes known for the host copy; no host copy; and every look
// that got past those two (`same_held`: of them, those neither same nor differs ended before the read).
pub(crate) const O_SAME_YES: usize = 15;
pub(crate) const O_SAME_DIFFERS: usize = 16;
pub(crate) const O_SAME_NO_HOLDS: usize = 17;
pub(crate) const O_SAME_NO_COPY: usize = 18;
pub(crate) const O_SAME_HELD: usize = 19;
/// (Engineer D2) `texture::ahead::listed` found an upload ahead of the copy on its way and waited for it.
pub(crate) const O_LISTED_WAIT: usize = 20;
const OUTS: usize = 21;
const OUT_NAMES: [&str; OUTS] = [
    "host_written", "first_use", "no_copy", "no_staging", "bake_delta", "plane", "clean", "recorded", "stg_table",
    "stg_piece", "stg_made", "stg_refused", "subs_copied", "subs_left_out", "host_copy_new", "same_yes",
    "same_differs", "same_no_holds", "same_no_copy", "same_held", "listed_wait",
];
const CAUSE_NAMES: [&str; 9] =
    ["bake", "made_again", "first", "partial", "changed", "other", "draw_changed", "draw_new", "bake_clean"];

fn split_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_TEX_AHEAD_SPLIT"))
}

struct Sub {
    last: Option<Instant>,
    ns: [u64; SUBS],
    n: [u32; SUBS],
    out: [u32; OUTS],
    cause: [(u32, u64); 9],
}

thread_local! {
    static SUB_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SUB: std::cell::RefCell<Sub> =
        const { std::cell::RefCell::new(Sub { last: None, ns: [0; SUBS], n: [0; SUBS], out: [0; OUTS], cause: [(0, 0); 9] }) };
}

/// Whether the pass's split runs on this thread.
#[inline]
pub(crate) fn sub_on() -> bool {
    SUB_ON.with(std::cell::Cell::get)
}

/// Inside "upload": the steps are timed from here.
#[inline]
pub(crate) fn sub_mark() {
    if sub_on() {
        SUB.with(|s| s.borrow_mut().last = Some(Instant::now()));
    }
}

/// Inside "upload": the time since the step before is `kind`'s.
#[inline]
pub(crate) fn sub_lap(kind: usize) {
    if sub_on() {
        SUB.with(|s| {
            let mut s = s.borrow_mut();
            let now = Instant::now();
            if let Some(last) = s.last {
                s.ns[kind] += now.duration_since(last).as_nanos() as u64;
                s.n[kind] += 1;
            }
            s.last = Some(now);
        });
    }
}

/// Inside "upload": what it did (`O_*`), `by` times.
#[inline]
pub(crate) fn sub_count(what: usize, by: u32) {
    if sub_on() {
        SUB.with(|s| s.borrow_mut().out[what] += by);
    }
}

/// Inside "upload": a recorded upload's cause (`texture::cause`'s index) and bytes.
#[inline]
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(crate) fn sub_cause(cause: usize, bytes: u64) {
    if sub_on() {
        SUB.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(c) = s.cause.get_mut(cause) {
                c.0 += 1;
                c.1 += bytes;
            }
        });
    }
}

/// Time per step of one pass (nothing without `VICTORY_TEX_AHEAD_SPLIT=1`).
pub(crate) struct Split {
    began: Option<Instant>,
    last: Option<Instant>,
    ns: [u64; KINDS],
    n: [u32; KINDS],
}

impl Split {
    pub(crate) fn begin() -> Self {
        let began = split_on().then(Instant::now);
        if began.is_some() {
            SUB_ON.with(|on| on.set(true));
            SUB.with(|s| {
                *s.borrow_mut() = Sub { last: None, ns: [0; SUBS], n: [0; SUBS], out: [0; OUTS], cause: [(0, 0); 9] };
            });
        }
        Split { began, last: began, ns: [0; KINDS], n: [0; KINDS] }
    }

    /// The time since the step before is `kind`'s.
    #[inline]
    pub(crate) fn lap(&mut self, kind: usize) {
        if let Some(last) = self.last {
            let now = Instant::now();
            self.ns[kind] += now.duration_since(last).as_nanos() as u64;
            self.n[kind] += 1;
            self.last = Some(now);
        }
    }

    /// Two lines if the pass took 10 ms or more: the steps (name:ms:count), and inside "upload" the same, what it
    /// did and the causes (name:count:MB).
    /// `par`: `crate::tex_par`'s mode for the pass ("off", "on", "verify").
    pub(crate) fn end(&self, pass: &str, frame: u64, due: usize, walked: usize, ahead: bool, par: &str) {
        let Some(began) = self.began else {
            return;
        };
        let total = began.elapsed().as_nanos() as u64;
        if total < 10_000_000 {
            return;
        }
        use std::fmt::Write;
        let mut steps = String::new();
        for (k, name) in KIND_NAMES.iter().enumerate() {
            let _ = write!(steps, " {name}:{:.3}:{}", self.ns[k] as f64 / 1e6, self.n[k]);
        }
        tracing::info!(
            "texture pass split (VICTORY_TEX_AHEAD_SPLIT): {pass} frame {frame}, {:.1} ms, {walked} of {due} due slots \
             walked, prints ahead {}, par {par}; steps:{steps}",
            total as f64 / 1e6,
            if ahead { "on" } else { "off" }
        );
        let (mut subs, mut outs, mut causes) = (String::new(), String::new(), String::new());
        SUB.with(|s| {
            let s = s.borrow();
            for (k, name) in SUB_NAMES.iter().enumerate() {
                let _ = write!(subs, " {name}:{:.3}:{}", s.ns[k] as f64 / 1e6, s.n[k]);
            }
            for (k, name) in OUT_NAMES.iter().enumerate() {
                let _ = write!(outs, " {name}:{}", s.out[k]);
            }
            for (k, name) in CAUSE_NAMES.iter().enumerate() {
                let _ = write!(causes, " {name}:{}:{:.1}", s.cause[k].0, s.cause[k].1 as f64 / (1u64 << 20) as f64);
            }
        });
        tracing::info!(
            "texture pass split, inside upload (VICTORY_TEX_AHEAD_SPLIT): {pass} frame {frame}; steps:{subs}; did:{outs}; causes:{causes}"
        );
    }
}

impl Drop for Split {
    fn drop(&mut self) {
        if self.began.is_some() {
            SUB_ON.with(|on| on.set(false));
        }
    }
}