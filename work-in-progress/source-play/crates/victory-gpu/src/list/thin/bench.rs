//! (Engineer TB1, `VICTORY_TBENCH`, diagnostics builds) The translation bench: one real frame's list calls
//! translated again, many times, on N threads, with the title held, to measure what translating them costs
//! (`fault-sites\translation-bench.md`).
//!
//! `VICTORY_TBENCH=<at>[,<seconds>[,<threads>[,<threads2>]]]`: `<at>` is a time on the pad route in seconds (`150`:
//! 150 s after the route's anchor, the first present after a frame of `VICTORY_PAD_ANCHOR_DRAWS` (1000) draws, as the
//! pad route counts it) or a frame (`f6000`); `<seconds>` the time the loops may take (12 unless given; the title's
//! watchdog ends a frame that takes 30 s); `<threads>` the threads that translate (`VICTORY_THIN_THREADS`, else 6);
//! `<threads2>`, if given, a second count every round also runs at (what sharing the cores costs a call).
//! `VICTORY_TBENCH_OUT=<folder>`: where the report goes (else `tbench` beside `VICTORY_DATA_DIR`).
//!
//! What it does. At the time asked for it arms: from then on a recording translated to its end keeps its pieces
//! (they do not go back to the pool) and the time its pieces took, and the recordings submitted for the frame after
//! the next one are listed. At that frame's present the title's thread is held here: once every listed recording
//! is translated and our threads are idle, the bench makes its own lists of ours and runs each recording's pieces
//! through [`super::run_one`], the very code `translate` runs for every call, loop after loop: a round is one loop
//! per phase of `VICTORY_AB`'s switches (one loop without it), the phase set here between loops; every fourth round
//! times every call by its kind (`rdtsc`) and, with engineer TP1's part timers (`crate::tprof`) on for that loop
//! only, the parts inside each kind. Between two lists a thread does, untimed, what the submitting thread does to a
//! list it sends and then sees run (`list::detach_parts`, `list::recycle`): the list's host list goes back to the
//! pool reset and the next list takes one from it, left open, as the game's translating threads find theirs. Then
//! it writes its report and ends the process.
//!
//! What a second translation of a stream changes, and how it is kept from changing what is measured:
//! - the list's own state (the draw state, its fresh tables, the table and root-view memos, its dynamic descriptor
//!   slots, the host list's queued refreshes, copies and value writes, texture states and twins, its upload scratch)
//!   is made anew by the stream's own first call, the reset, as when the title resets a list it never submitted:
//!   each loop starts from the same state. Nothing of it is ever submitted: queued work is dropped at the reset.
//! - upload blocks the title allocated in the list (`AllocateUpload`) went to the game's list: the bench leaves
//!   those calls out (counted).
//! - what translation makes once for the whole process (host descriptors mirrored from the title's records, host
//!   pipelines, textures due in the frame's texture passes, host copies of title memory) was made by the game's own
//!   translation of the frame: no loop makes it again. The per-list figures (bench time over the game's time for
//!   the same list) show what that leaves out.
//! - counters (draws, memo hits) count on; objects let go go to the line of retired objects, which no present
//!   drains while the title is held: the process's committed memory is read every round.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::{Inner, List, Plain, Recording, This, UPLOAD, held, run_one};

/// What was asked for.
struct Asked {
    at: At,
    seconds: f64,
    threads: usize,
    threads2: Option<usize>,
    out: Option<PathBuf>,
}

#[derive(Clone, Copy)]
enum At {
    Route(f64),
    Frame(u64),
}

fn parse(text: &str) -> Option<Asked> {
    let mut parts = text.split(',').map(str::trim);
    let first = parts.next()?;
    let at = match first.strip_prefix('f') {
        Some(n) => At::Frame(n.parse().ok()?),
        None => At::Route(first.parse().ok().filter(|s: &f64| *s >= 0.0)?),
    };
    let seconds = parts.next().and_then(|s| s.parse().ok()).filter(|s: &f64| *s > 0.5).unwrap_or(12.0).min(20.0);
    let threads = parts
        .next()
        .and_then(|s| s.parse().ok())
        .or_else(|| std::env::var("VICTORY_THIN_THREADS").ok().and_then(|v| v.trim().parse().ok()))
        .unwrap_or(6usize)
        .clamp(1, 32);
    let threads2 = parts.next().and_then(|s| s.parse().ok()).map(|n: usize| n.clamp(1, 32)).filter(|&n| n != threads);
    let out = std::env::var_os("VICTORY_TBENCH_OUT")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let data = PathBuf::from(std::env::var_os("VICTORY_DATA_DIR").filter(|v| !v.is_empty())?);
            Some(data.parent()?.join("tbench"))
        });
    Some(Asked { at, seconds, threads, threads2, out })
}

fn asked() -> Option<&'static Asked> {
    static ASKED: OnceLock<Option<Asked>> = OnceLock::new();
    ASKED
        .get_or_init(|| {
            let text = std::env::var("VICTORY_TBENCH").ok()?;
            let asked = parse(&text);
            if asked.is_none() {
                tracing::warn!(%text, "VICTORY_TBENCH not understood: <route seconds>|f<frame>[,<seconds>[,<threads>]]");
            }
            asked
        })
        .as_ref()
}

/// Whether the bench was asked for (`VICTORY_TBENCH`).
pub(crate) fn wanted() -> bool {
    asked().is_some()
}

/// Streams are kept (armed).
static KEEPING: AtomicBool = AtomicBool::new(false);
/// The presents made before the submissions of the frame kept (none: `u64::MAX`).
static TARGET: AtomicU64 = AtomicU64::new(u64::MAX);
/// The recordings submitted for that frame, in the title's order.
static FRAME: Mutex<Vec<Arc<Recording>>> = Mutex::new(Vec::new());
/// When the route's anchor was seen.
static ANCHOR: Mutex<Option<Instant>> = Mutex::new(None);
static HELD: AtomicBool = AtomicBool::new(false);

/// Whether recordings keep their streams now.
#[inline]
pub(super) fn keeping() -> bool {
    KEEPING.load(Ordering::Relaxed)
}

/// A recording translated to its end: its pieces are kept with it (and none go back to the pool) while the bench
/// keeps streams. What the caller gives back.
pub(super) fn keep(inner: &mut Inner, kept: Vec<Vec<u64>>) -> Vec<Vec<u64>> {
    if !keeping() {
        return kept;
    }
    inner.bench_kept = Some(kept);
    Vec::new()
}

/// The title submitted `recordings`.
pub(super) fn submitted(recordings: &[Arc<Recording>]) {
    if crate::queue::presented() == TARGET.load(Ordering::Relaxed) {
        held(&FRAME).extend(recordings.iter().cloned());
    }
}

fn anchor_draws() -> u32 {
    std::env::var("VICTORY_PAD_ANCHOR_DRAWS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(1000)
}

/// The title's present begins (on its thread).
pub(crate) fn at_present() {
    let Some(asked) = asked() else { return };
    let n = crate::queue::presented();
    let target = TARGET.load(Ordering::Relaxed);
    if target == u64::MAX {
        let (reached, route) = match asked.at {
            At::Frame(f) => (n + 1 >= f, None),
            At::Route(s) => {
                let mut anchor = held(&ANCHOR);
                if anchor.is_none() && crate::frame::PRESENTED_DRAWS.load(Ordering::Relaxed) >= anchor_draws() {
                    *anchor = Some(Instant::now());
                    tracing::info!(frame = n + 1, "tbench: the route's anchor (a frame of {} draws or more)", anchor_draws());
                }
                let at = anchor.map(|a| a.elapsed().as_secs_f64());
                (at.is_some_and(|t| t >= s), at)
            }
        };
        if reached {
            KEEPING.store(true, Ordering::Relaxed);
            TARGET.store(n + 2, Ordering::Relaxed);
            tracing::info!(
                route_s = route.map_or(-1.0, |r| (r * 10.0).round() / 10.0),
                kept_frame = n + 3,
                "tbench: armed; the lists submitted between presents {} and {} are kept, and the title is held at the present that follows them",
                n + 2,
                n + 3
            );
        }
        return;
    }
    if n == target && !HELD.swap(true, Ordering::Relaxed) {
        let route = held(&ANCHOR).map(|a| a.elapsed().as_secs_f64());
        bench(asked, n + 1, route);
    }
}

/// A stream kept: the recording's kind and pieces, its calls, and what the game's translation of it took.
struct Stream {
    kind: u32,
    pieces: Vec<Vec<u64>>,
    calls: u64,
    words: u64,
    uploads: u64,
    game_ns: u64,
    /// The processor cycles of the game's threads in them (`QueryThreadCycleTime`).
    game_cycles: u64,
    /// The game's time is of every piece (the recording was not begun before the bench armed).
    game_whole: bool,
    bytes: u64,
}

/// Rows of the table by kind of call: the stream's op (0..45), ExecuteIndirect by its argument kind ([`EI_ROW`]..+5),
/// and the time between calls ([`GAP`]), as engineer TP1's profile has them (`fault-sites\translation-profile.md`,
/// `tprof.rs`, `thin.rs` `tprof_name`), so the two tables can be laid side by side.
const KINDS: usize = 72;
const EI_ROW: usize = 64;
const GAP: usize = 70;

/// A row's name, as TP1's profile names it.
fn kind_name(row: usize) -> &'static str {
    const NAMES: [&str; 45] = [
        "topology",
        "stencil ref",
        "depth bounds",
        "compute table",
        "graphics table",
        "compute constant",
        "graphics constant",
        "compute root view",
        "graphics root view",
        "pipeline set",
        "Draw",
        "DrawIndexed",
        "Dispatch",
        "DispatchX",
        "DispatchMesh",
        "DispatchMeshX",
        "CopyBufferRegion",
        "CopyResource",
        "CopyResourceX",
        "CopyMemory",
        "Resolve",
        "ResolveQueries",
        "ExecuteIndirect (no kind noted)",
        "Write32",
        "Write64",
        "WaitValue",
        "WaitValue64",
        "Sync",
        "Reset",
        "Close",
        "upload block",
        "barriers",
        "barrier groups",
        "viewports",
        "scissors",
        "blend factor",
        "heaps",
        "compute constants",
        "graphics constants",
        "index buffer",
        "vertex buffers",
        "targets",
        "ClearRTV",
        "ClearDSV",
        "CopyTextureRegion",
    ];
    const _: () = assert!(Plain::END as u64 == 28 && super::COPY_TEXTURE == 44);
    match row {
        r if r < NAMES.len() => NAMES[r],
        r if r == EI_ROW => "ExecuteIndirect draw",
        r if r == EI_ROW + 1 => "ExecuteIndirect indexed draw",
        r if r == EI_ROW + 2 => "ExecuteIndirect dispatch",
        r if r == EI_ROW + 3 => "ExecuteIndirect mesh",
        r if r == EI_ROW + 4 => "ExecuteIndirect other/dropped",
        GAP => "(between calls: decode, loop)",
        _ => "?",
    }
}

/// The row of a call: its op, or for an ExecuteIndirect its argument kind (as `list::execute_indirect` reads it).
fn row_of(op: u64, w: &[u64]) -> usize {
    if op != Plain::EXECUTE_INDIRECT as u64 {
        return (op as usize).min(EI_ROW - 1);
    }
    let kind = w.first().and_then(|&signature| match crate::signature::layout(signature as This) {
        Some((_, [[kind, ..]])) => Some(*kind),
        _ => None,
    });
    EI_ROW
        + match kind {
            Some(0) => 0,
            Some(1) => 1,
            Some(2 | 105) => 2,
            Some(10) => 3,
            _ => 4,
        }
}

/// The ops of a stream, one at a time: `(op, words)`.
fn calls(stream: &[u64]) -> impl Iterator<Item = (usize, &[u64])> {
    let mut i = 0;
    std::iter::from_fn(move || {
        if i >= stream.len() {
            return None;
        }
        let (op, len) = ((stream[i] & 0xffff) as usize, (stream[i] >> 16) as usize);
        let w = &stream[(i + 1).min(stream.len())..(i + 1 + len).min(stream.len())];
        i += 1 + len;
        Some((op, w))
    })
}

#[inline(always)]
fn cycles() -> u64 {
    // SAFETY: reads the time-stamp counter; no memory is touched.
    unsafe { core::arch::x86_64::_rdtsc() }
}

const PARTS: usize = crate::tprof::PARTS;

/// Cycles and calls by kind; by kind the parts inside the calls (TP1's timers: ticks and counts); the timing's own
/// ticks outside the calls.
#[derive(Clone)]
struct Kinds {
    cycles: [u64; KINDS],
    calls: [u64; KINDS],
    pt: Vec<[u64; PARTS]>,
    pn: Vec<[u64; PARTS]>,
    meter: u64,
}

impl Default for Kinds {
    fn default() -> Self {
        Kinds { cycles: [0; KINDS], calls: [0; KINDS], pt: vec![[0; PARTS]; KINDS], pn: vec![[0; PARTS]; KINDS], meter: 0 }
    }
}

impl Kinds {
    fn add(&mut self, other: &Kinds) {
        for k in 0..KINDS {
            self.cycles[k] += other.cycles[k];
            self.calls[k] += other.calls[k];
            for p in 0..PARTS {
                self.pt[k][p] += other.pt[k][p];
                self.pn[k][p] += other.pn[k][p];
            }
        }
        self.meter += other.meter;
    }
}

/// A stream's calls made on `list` as the game's threads make them ([`run_one`]), each timed by its kind into
/// `kinds` if given: how many calls. `AllocateUpload` is left out (its block went to the game's list).
fn translate_again(list: This, stream: &[u64], mut kinds: Option<&mut Kinds>) -> u64 {
    let (mut i, mut n) = (0, 0);
    let calls_before: u64 = kinds.as_deref().map_or(0, |k| k.cycles.iter().sum());
    let meter_before = kinds.as_deref().map_or(0, |k| k.meter);
    let began = if kinds.is_some() { cycles() } else { 0 };
    while i < stream.len() {
        let (op, len) = (stream[i] & 0xffff, (stream[i] >> 16) as usize);
        let w = &stream[i + 1..i + 1 + len];
        i += 1 + len;
        n += 1;
        if op == UPLOAD {
            continue;
        }
        match kinds.as_deref_mut() {
            Some(k) => {
                let at = row_of(op, w);
                let t0 = cycles();
                run_one(list, op, w);
                let t1 = cycles();
                k.cycles[at] += t1.wrapping_sub(t0);
                k.calls[at] += 1;
                if let Some((pt, pn)) = crate::tprof::take_parts() {
                    for p in 0..PARTS {
                        k.pt[at][p] += pt[p];
                        k.pn[at][p] += pn[p];
                    }
                }
                k.meter += cycles().wrapping_sub(t1);
            }
            None => {
                run_one(list, op, w);
            }
        }
    }
    // (Timed loops) What the loop took besides the calls: decoding, the loop, the timing's own reads.
    if let Some(k) = kinds {
        let all = cycles().wrapping_sub(began);
        let in_calls = k.cycles.iter().sum::<u64>() - calls_before;
        k.cycles[GAP] += all.saturating_sub(in_calls).saturating_sub(k.meter - meter_before);
        k.calls[GAP] += 1;
    }
    n
}

/// What the loops share with the threads.
struct Job {
    streams: Vec<Stream>,
    next: AtomicUsize,
    /// The threads that work in this loop (the others wait it out).
    active: AtomicUsize,
    metered: AtomicBool,
    stop: AtomicBool,
    /// Per stream: nanoseconds, and the thread's processor cycles, in the loop under way.
    ns: Vec<AtomicU64>,
    cycles: Vec<AtomicU64>,
    kinds: Mutex<Kinds>,
    /// Per thread: processor time (user + kernel, microseconds) at its start and end.
    cpu: Mutex<Vec<(u64, u64)>>,
    /// Streams whose translation panicked (left out of later loops' work is not possible: counted).
    panics: AtomicU64,
}

/// A list of ours, closed, as `back_list` makes one.
fn our_list() -> This {
    let list: This = Box::into_raw(super::super::boxed(0, std::ptr::null(), false)).cast_const().cast();
    super::super::close(list);
    list
}

fn filetime_us(t: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) / 10
}

/// This thread's processor time so far, microseconds.
fn thread_cpu_us() -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut a, mut b, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own thread and four valid out pointers.
    unsafe { GetThreadTimes(GetCurrentThread(), &mut a, &mut b, &mut kernel, &mut user) };
    filetime_us(kernel) + filetime_us(user)
}

/// The process's processor time so far, microseconds.
fn process_cpu_us() -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut a, mut b, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own process and four valid out pointers.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut kernel, &mut user) };
    filetime_us(kernel) + filetime_us(user)
}

/// The whole machine's busy processor time so far (all processes), microseconds.
fn machine_busy_us() -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut idle, mut kernel, mut user) = (zero, zero, zero);
    // SAFETY: three valid out pointers.
    unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    (filetime_us(kernel) + filetime_us(user)).saturating_sub(filetime_us(idle))
}

/// What the game's submitting thread does to one of our lists once it is translated: its host side (and the parts
/// of a list cut at its waits) taken, a fresh host list from the pool left open in its place
/// (`list::detach_parts`), and, once that ran, the host lists reset and put back in the pool (`list::recycle`).
fn send_and_recycle(list: This) {
    for (_, taken, order) in super::super::detach_parts(&[list]) {
        super::super::recycle(taken, &order);
    }
}

fn worker(job: Arc<Job>, start: Arc<Barrier>, end: Arc<Barrier>, me: usize) {
    crate::cores::keep_many_on_fast_cores("victory-tbench");
    crate::queue::no_drain_here();
    let list = our_list();
    let cpu0 = thread_cpu_us();
    loop {
        start.wait();
        if job.stop.load(Ordering::Acquire) {
            break;
        }
        let metered = job.metered.load(Ordering::Acquire);
        let working = me < job.active.load(Ordering::Acquire);
        let mut kinds = (metered && working).then(Kinds::default);
        if kinds.is_some() {
            // What the part timers counted before this loop is not this loop's.
            let _ = crate::tprof::take_parts();
        }
        while working {
            let k = job.next.fetch_add(1, Ordering::Relaxed);
            let Some(s) = job.streams.get(k) else { break };
            // SAFETY: a list of ours that only this thread records into.
            unsafe { (*list.cast_mut().cast::<List>()).kind = s.kind };
            let (mut ns, mut cyc) = (0u64, 0u64);
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _retired = crate::host::RetireBatch::begin();
                for piece in &s.pieces {
                    let c0 = crate::crit::cycles();
                    let began = Instant::now();
                    translate_again(list, piece, kinds.as_mut());
                    ns += began.elapsed().as_nanos() as u64;
                    cyc += crate::crit::cycles().wrapping_sub(c0);
                    crate::host::retire_flush();
                }
            }));
            if ran.is_err() && job.panics.fetch_add(1, Ordering::Relaxed) == 0 {
                tracing::error!(list = k, "tbench: translating a list again panicked (counted; the bench goes on)");
            }
            job.ns[k].store(ns, Ordering::Relaxed);
            job.cycles[k].store(cyc, Ordering::Relaxed);
            // Untimed: the submitting thread's part (the list sent, run, recycled).
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| send_and_recycle(list)));
            if kinds.is_some() {
                let _ = crate::tprof::take_parts();
            }
        }
        if let Some(k) = kinds {
            held(&job.kinds).add(&k);
        }
        end.wait();
    }
    held(&job.cpu)[me] = (cpu0, thread_cpu_us());
    end.wait();
}

/// One loop: its round, phase, whether it timed calls, its time from start to the last thread's end, and each
/// stream's nanoseconds.
struct Loop {
    round: u32,
    phase: u32,
    threads: usize,
    metered: bool,
    wall_ns: u64,
    /// Draws and dispatches run on the host lists in the loop (`draw::drawn`): fewer means some were dropped.
    drawn: u64,
    ns: Vec<u64>,
    cycles: Vec<u64>,
}

impl Loop {
    fn thread_ms(&self) -> f64 {
        self.ns.iter().sum::<u64>() as f64 / 1e6
    }
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

/// Mean, standard deviation, minimum, maximum.
fn spread(v: &[f64]) -> (f64, f64, f64, f64) {
    if v.is_empty() {
        return (f64::NAN, f64::NAN, f64::NAN, f64::NAN);
    }
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let var = if v.len() > 1 { v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0) } else { 0.0 };
    let (lo, hi) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &x| (a.min(x), b.max(x)));
    (mean, var.sqrt(), lo, hi)
}

fn phase_name(names: &[String], phase: u32) -> String {
    if names.is_empty() {
        return "as run".into();
    }
    names
        .iter()
        .enumerate()
        .map(|(b, s)| format!("{}={}", s.trim_start_matches("VICTORY_"), u32::from(phase >> b & 1 != 0)))
        .collect::<Vec<_>>()
        .join(",")
}

/// The title is held at the present of `frame` (its thread): the bench, then the end of the process.
fn bench(asked: &Asked, frame: u64, route: Option<f64>) {
    let held_at = Instant::now();
    let game_bits = crate::ab::bits();
    let recordings = std::mem::take(&mut *held(&FRAME));
    tracing::info!(frame, lists = recordings.len(), "tbench: the title is held at the present of the frame kept");
    // Every list of the frame translated by the game's threads.
    let waited = Instant::now();
    while recordings.iter().any(|r| !r.done()) && waited.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(2));
    }
    let undone = recordings.iter().filter(|r| !r.done()).count();
    // Our threads idle: nothing waits to be translated nor to be sent, nothing handed over for a while.
    let quiet = Instant::now();
    let mut last = (super::CHUNKS.load(Ordering::Relaxed), Instant::now());
    while quiet.elapsed() < Duration::from_secs(4) {
        let chunks = super::CHUNKS.load(Ordering::Relaxed);
        if chunks != last.0 {
            last = (chunks, Instant::now());
        }
        let idle = held(&super::READY).is_empty() && crate::queue::queued() == 0;
        if idle && last.1.elapsed() > Duration::from_millis(300) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let settle_ms = held_at.elapsed().as_secs_f64() * 1000.0;
    // The streams.
    let (mut streams, mut lost, mut split) = (Vec::new(), 0, 0);
    let mut frame_kinds = Kinds::default();
    for r in &recordings {
        if r.first.is_some() {
            split += 1;
            continue;
        }
        let mut inner = held(&r.inner);
        if inner.halves.is_some() {
            split += 1;
        }
        let Some(pieces) = inner.bench_kept.take() else {
            lost += 1;
            continue;
        };
        let game_whole = inner.bench_pieces == pieces.len();
        let mut s = Stream { kind: r.kind, pieces, calls: 0, words: 0, uploads: 0, game_ns: inner.bench_ns, game_cycles: inner.bench_cycles, game_whole, bytes: 0 };
        for p in &s.pieces {
            s.words += p.len() as u64;
            s.bytes += (p.capacity() * 8) as u64;
            for (op, w) in calls(p) {
                s.calls += 1;
                s.uploads += u64::from(op as u64 == UPLOAD);
                frame_kinds.calls[row_of(op as u64, w)] += 1;
            }
        }
        streams.push(s);
    }
    drop(recordings);
    let calls: u64 = streams.iter().map(|s| s.calls).sum();
    let game_ms: f64 = streams.iter().map(|s| s.game_ns as f64).sum::<f64>() / 1e6;
    let kept_mb = streams.iter().map(|s| s.bytes).sum::<u64>() as f64 / 1048576.0;
    tracing::info!(
        frame,
        lists = streams.len(),
        calls,
        game_thread_ms = format_args!("{game_ms:.1}"),
        lost,
        split,
        undone,
        settle_ms = format_args!("{settle_ms:.0}"),
        kept_mb = format_args!("{kept_mb:.1}"),
        "tbench: the frame's streams (lost: closed before the bench armed; split: VICTORY_SPLIT_BIG parts, left out)"
    );
    // The process at rest: what our other threads and the title's use meanwhile.
    let (cpu0, machine_rest0, rest0) = (process_cpu_us(), machine_busy_us(), Instant::now());
    std::thread::sleep(Duration::from_millis(300));
    let rest_us = rest0.elapsed().as_micros() as f64;
    let rest_ours = process_cpu_us() - cpu0;
    let rest_cores = rest_ours as f64 / rest_us;
    let rest_elsewhere = machine_busy_us().saturating_sub(machine_rest0).saturating_sub(rest_ours) as f64 / rest_us;
    let names = crate::ab::names();
    let phases: u32 = 1 << names.len().min(4);
    let threads = asked.threads;
    let most = asked.threads2.map_or(threads, |t| t.max(threads));
    let job = Arc::new(Job {
        ns: (0..streams.len()).map(|_| AtomicU64::new(0)).collect(),
        cycles: (0..streams.len()).map(|_| AtomicU64::new(0)).collect(),
        streams,
        next: AtomicUsize::new(0),
        active: AtomicUsize::new(threads),
        metered: AtomicBool::new(false),
        stop: AtomicBool::new(false),
        kinds: Mutex::new(Kinds::default()),
        cpu: Mutex::new(vec![(0, 0); most]),
        panics: AtomicU64::new(0),
    });
    let (start, end) = (Arc::new(Barrier::new(most + 1)), Arc::new(Barrier::new(most + 1)));
    let mut handles = Vec::new();
    for me in 0..most {
        let (job, start, end) = (job.clone(), start.clone(), end.clone());
        match std::thread::Builder::new().name(format!("victory-tbench-{me}")).spawn(move || worker(job, start, end, me)) {
            Ok(h) => handles.push(h),
            Err(e) => {
                tracing::error!(error = %e, "tbench: no thread; the process ends");
                end_process();
            }
        }
    }
    let mem0 = crate::copystat::process_memory().1;
    let mut mem_most = mem0;
    let (tsc0, clock0) = (cycles(), Instant::now());
    let (cpu_all0, machine0) = (process_cpu_us(), machine_busy_us());
    let mut loops: Vec<Loop> = Vec::new();
    let budget = Duration::from_secs_f64(asked.seconds);
    let mut round = 0u32;
    // Kinds by phase: metered rounds only.
    let mut kinds_by_phase = vec![Kinds::default(); phases as usize];
    let mut metered_loops = vec![0u32; phases as usize];
    let tprof_was = crate::tprof::on();
    while round < 8 || (clock0.elapsed() < budget && round < 2000) {
        let metered = round % 4 == 3;
        let order: Vec<u32> = if round % 2 == 0 { (0..phases).collect() } else { (0..phases).rev().collect() };
        // The second thread count (if asked for) in every round that times nothing, before or after by turns.
        let counts: Vec<usize> = match asked.threads2 {
            Some(t2) if !metered && round % 4 == 1 => vec![t2, threads],
            Some(t2) if !metered => vec![threads, t2],
            _ => vec![threads],
        };
        for count in counts {
            for &phase in &order {
                if phases > 1 {
                    crate::ab::set_bits(phase);
                }
                // TP1's part timers only in the loops that time every call.
                crate::tprof::bench_set(metered);
                job.next.store(0, Ordering::Relaxed);
                job.active.store(count, Ordering::Release);
                job.metered.store(metered, Ordering::Release);
                *held(&job.kinds) = Kinds::default();
                let drawn0 = crate::draw::drawn();
                let t0 = Instant::now();
                start.wait();
                end.wait();
                let wall_ns = t0.elapsed().as_nanos() as u64;
                let drawn = crate::draw::drawn().wrapping_sub(drawn0);
                let ns = job.ns.iter().map(|a| a.load(Ordering::Relaxed)).collect();
                let cycles = job.cycles.iter().map(|a| a.load(Ordering::Relaxed)).collect();
                if metered {
                    kinds_by_phase[phase as usize].add(&held(&job.kinds));
                    metered_loops[phase as usize] += 1;
                }
                loops.push(Loop { round, phase, threads: count, metered, wall_ns, drawn, ns, cycles });
            }
        }
        mem_most = mem_most.max(crate::copystat::process_memory().1);
        round += 1;
    }
    crate::tprof::bench_set(tprof_was);
    let bench_s = clock0.elapsed().as_secs_f64();
    let tsc_hz = cycles().wrapping_sub(tsc0) as f64 / bench_s;
    let cpu_all = process_cpu_us() - cpu_all0;
    let machine = machine_busy_us().saturating_sub(machine0);
    job.stop.store(true, Ordering::Release);
    start.wait();
    end.wait();
    for h in handles {
        let _ = h.join();
    }
    let bench_cpu: u64 = held(&job.cpu).iter().map(|&(a, b)| b.saturating_sub(a)).sum();
    let others_cores = cpu_all.saturating_sub(bench_cpu) as f64 / (bench_s * 1e6);
    let elsewhere_cores = machine.saturating_sub(cpu_all) as f64 / (bench_s * 1e6);
    let mem1 = crate::copystat::process_memory().1;
    if phases > 1 {
        crate::ab::set_bits(game_bits);
    }
    let report = Report {
        frame,
        route,
        streams: &job.streams,
        loops: &loops,
        names: &names,
        phases,
        game_bits,
        frame_kinds: &frame_kinds,
        kinds_by_phase: &kinds_by_phase,
        metered_loops: &metered_loops,
        tsc_hz,
        threads,
        bench_s,
        settle_ms,
        rest_cores,
        others_cores,
        elsewhere_cores,
        rest_elsewhere,
        threads2: asked.threads2,
        mem: (mem0, mem_most, mem1),
        lost,
        split,
        undone,
        kept_mb,
        panics: job.panics.load(Ordering::Relaxed),
    };
    let text = report.text();
    for line in text.lines() {
        tracing::info!("tbench| {line}");
    }
    if let Some(dir) = &asked.out {
        let written = std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(dir.join("tbench-report.txt"), &text))
            .and_then(|()| std::fs::write(dir.join("tbench-loops.csv"), report.loops_csv()))
            .and_then(|()| std::fs::write(dir.join("tbench-lists.csv"), report.lists_csv()))
            .and_then(|()| std::fs::write(dir.join("tbench-kinds.csv"), report.kinds_csv()))
            .and_then(|()| std::fs::write(dir.join("tbench-parts.csv"), report.parts_csv()));
        match written {
            Ok(()) => tracing::info!(folder = %dir.display(), "tbench: report written"),
            Err(e) => tracing::warn!(folder = %dir.display(), error = %e, "tbench: report not written"),
        }
    }
    tracing::info!(held_s = format_args!("{:.1}", held_at.elapsed().as_secs_f64()), "tbench: done; the process ends (exit code 0)");
    end_process();
}

fn end_process() -> ! {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    std::thread::sleep(Duration::from_millis(300));
    // SAFETY: ends our own process.
    unsafe { TerminateProcess(GetCurrentProcess(), 0) };
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

struct Report<'a> {
    frame: u64,
    route: Option<f64>,
    streams: &'a [Stream],
    loops: &'a [Loop],
    names: &'a [String],
    phases: u32,
    game_bits: u32,
    frame_kinds: &'a Kinds,
    kinds_by_phase: &'a [Kinds],
    metered_loops: &'a [u32],
    tsc_hz: f64,
    threads: usize,
    bench_s: f64,
    settle_ms: f64,
    rest_cores: f64,
    others_cores: f64,
    elsewhere_cores: f64,
    rest_elsewhere: f64,
    threads2: Option<usize>,
    mem: (u64, u64, u64),
    lost: usize,
    split: usize,
    undone: usize,
    kept_mb: f64,
    panics: u64,
}

impl Report<'_> {
    fn calls(&self) -> u64 {
        self.streams.iter().map(|s| s.calls).sum()
    }

    /// The loops that count: plain ones after round 0, of `phase`, at the base thread count.
    fn plain(&self, phase: u32) -> impl Iterator<Item = &Loop> {
        self.loops.iter().filter(move |l| l.round > 0 && !l.metered && l.phase == phase && l.threads == self.threads)
    }

    /// Per stream, its median nanoseconds over the plain loops of `phase`.
    fn list_median(&self, phase: u32) -> Vec<f64> {
        (0..self.streams.len())
            .map(|k| {
                let mut v: Vec<f64> = self.plain(phase).map(|l| l.ns[k] as f64).collect();
                median(&mut v)
            })
            .collect()
    }

    /// Per stream, its median processor cycles over the plain loops of `phase`.
    fn list_cycles(&self, phase: u32) -> Vec<f64> {
        (0..self.streams.len())
            .map(|k| {
                let mut v: Vec<f64> = self.plain(phase).map(|l| l.cycles[k] as f64).collect();
                median(&mut v)
            })
            .collect()
    }

    fn text(&self) -> String {
        use std::fmt::Write as _;
        let mut o = String::new();
        let calls = self.calls();
        let game_ms = self.streams.iter().map(|s| s.game_ns as f64).sum::<f64>() / 1e6;
        let uploads: u64 = self.streams.iter().map(|s| s.uploads).sum();
        let _ = writeln!(
            o,
            "TRANSLATION BENCH (VICTORY_TBENCH): frame {} (route {}), {} lists, {} calls ({} AllocateUpload left out), {} threads, {:.1} s of loops; title held {:.0} ms before the loops; process at rest {:.2} cores; during the loops: our other threads {:.2} cores; the machine busy outside our process {:.2} cores during the loops, {:.2} at rest just before (a rise of more than ~0.3: disturbed)",
            self.frame,
            self.route.map_or("-".into(), |r| format!("{r:.1} s")),
            self.streams.len(),
            calls,
            uploads,
            self.threads,
            self.bench_s,
            self.settle_ms,
            self.rest_cores,
            self.others_cores,
            self.elsewhere_cores,
            self.rest_elsewhere
        );
        let _ = writeln!(
            o,
            "streams kept {:.1} MB; lists lost (closed before arming) {}, split parts left out {}, not translated when held {}, panics in the loops {}; committed memory {:.0} MB before the loops, {:.0} most, {:.0} after",
            self.kept_mb,
            self.lost,
            self.split,
            self.undone,
            self.panics,
            self.mem.0 as f64 / 1048576.0,
            self.mem.1 as f64 / 1048576.0,
            self.mem.2 as f64 / 1048576.0
        );
        let game_cpu_ms = self.streams.iter().map(|s| s.game_cycles as f64).sum::<f64>() / self.tsc_hz * 1000.0;
        let _ = writeln!(
            o,
            "THE GAME, same lists (its own translation of this frame, as its 'list calls translated' line counts it): {:.1} thread-ms, {:.2} us a call, of it on a processor {:.1} ms ({:.2} us a call); switches then: {}",
            game_ms,
            game_ms * 1000.0 / calls.max(1) as f64,
            game_cpu_ms,
            game_cpu_ms * 1000.0 / calls.max(1) as f64,
            phase_name(self.names, self.game_bits)
        );
        if let Some(l0) = self.loops.first() {
            let _ = writeln!(
                o,
                "LOOP 0 (the first translation again; phase {}): {:.1} thread-ms, {:.2} us a call, {:.1} ms from start to the last thread",
                phase_name(self.names, l0.phase),
                l0.thread_ms(),
                l0.thread_ms() * 1000.0 / calls.max(1) as f64,
                l0.wall_ns as f64 / 1e6
            );
        }
        let _ = writeln!(o, "LATER LOOPS (rounds 1.., untimed calls), by phase:");
        let _ = writeln!(o, "  phase | loops | thread-ms median | mean +- sd (rel) | min..max | us/call | ms start..last thread (median)");
        let mut medians = Vec::new();
        for phase in 0..self.phases {
            let mut t: Vec<f64> = self.plain(phase).map(Loop::thread_ms).collect();
            let mut w: Vec<f64> = self.plain(phase).map(|l| l.wall_ns as f64 / 1e6).collect();
            let (mean, sd, lo, hi) = spread(&t);
            let med = median(&mut t);
            medians.push(med);
            let _ = writeln!(
                o,
                "  {} | {} | {:.2} | {:.2} +- {:.2} ({:.2} %) | {:.2}..{:.2} | {:.3} | {:.2}",
                phase_name(self.names, phase),
                t.len(),
                med,
                mean,
                sd,
                100.0 * sd / mean,
                lo,
                hi,
                med * 1000.0 / calls.max(1) as f64,
                median(&mut w)
            );
            // Drift over the loops, and the draws the loops ran (fewer in one phase: draws dropped there).
            let t: Vec<f64> = self.plain(phase).map(Loop::thread_ms).collect();
            let half = t.len() / 2;
            let mut a = t[..half].to_vec();
            let mut b = t[half..].to_vec();
            let mut d: Vec<f64> = self.plain(phase).map(|l| l.drawn as f64).collect();
            let _ = writeln!(
                o,
                "    first half of its loops {:.2}, second half {:.2} thread-ms (medians); draws and dispatches run on host lists a loop {:.0}",
                median(&mut a),
                median(&mut b),
                median(&mut d)
            );
        }
        // The second thread count: the same loops on more (or fewer) threads, paired within rounds.
        if let Some(t2) = self.threads2 {
            for phase in 0..self.phases {
                let mut pairs = Vec::new();
                let mut walls = (Vec::new(), Vec::new());
                for l in self.loops.iter().filter(|l| l.round > 0 && !l.metered && l.phase == phase && l.threads == t2) {
                    if let Some(base) = self.plain(phase).find(|b| b.round == l.round) {
                        pairs.push((l.thread_ms(), base.thread_ms()));
                        walls.0.push(l.wall_ns as f64 / 1e6);
                        walls.1.push(base.wall_ns as f64 / 1e6);
                    }
                }
                let mut r: Vec<f64> = pairs.iter().map(|(a, b)| a / b).collect();
                let mut x: Vec<f64> = pairs.iter().map(|p| p.0).collect();
                let _ = writeln!(
                    o,
                    "THREADS {t2} against {} (phase {}, {} rounds): thread-ms {:.2} (median), {:.3} times the base count's per call (median of the rounds' ratios); start to the last thread {:.2} against {:.2} ms",
                    self.threads,
                    phase_name(self.names, phase),
                    pairs.len(),
                    median(&mut x),
                    median(&mut r),
                    median(&mut walls.0),
                    median(&mut walls.1)
                );
            }
        }
        // Each switch: its loops on against off, paired within rounds.
        for (b, name) in self.names.iter().enumerate().take(4) {
            let rounds: Vec<u32> = {
                let mut r: Vec<u32> = self.loops.iter().filter(|l| l.round > 0 && !l.metered && l.threads == self.threads).map(|l| l.round).collect();
                r.dedup();
                r
            };
            let mut diffs = Vec::new();
            for r in rounds {
                let side = |on: bool| {
                    let v: Vec<f64> = self
                        .loops
                        .iter()
                        .filter(|l| l.round == r && !l.metered && l.threads == self.threads && (l.phase >> b & 1 != 0) == on)
                        .map(Loop::thread_ms)
                        .collect();
                    (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
                };
                if let (Some(on), Some(off)) = (side(true), side(false)) {
                    diffs.push((on - off, off));
                }
            }
            let d: Vec<f64> = diffs.iter().map(|x| x.0).collect();
            let base = diffs.iter().map(|x| x.1).sum::<f64>() / diffs.len().max(1) as f64;
            let (mean, sd, _, _) = spread(&d);
            let ci = 1.96 * sd / (d.len().max(1) as f64).sqrt();
            let _ = writeln!(
                o,
                "A/B {name}: on minus off, paired in {} rounds: {:+.2} thread-ms ({:+.2} %), 95 % interval {:+.2}..{:+.2} ms; per call {:+.3} us",
                d.len(),
                mean,
                100.0 * mean / base,
                mean - ci,
                mean + ci,
                mean * 1000.0 / calls.max(1) as f64
            );
        }
        // Kinds.
        for phase in 0..self.phases {
            let n = self.metered_loops[phase as usize];
            if n == 0 {
                continue;
            }
            let k = &self.kinds_by_phase[phase as usize];
            let total_cycles: u64 = k.cycles.iter().sum();
            let total_ms = total_cycles as f64 / self.tsc_hz * 1000.0 / f64::from(n);
            let _ = writeln!(
                o,
                "BY KIND OF CALL (phase {}, {} timed loops, every call timed: {:.1} thread-ms a loop with the timing):",
                phase_name(self.names, phase),
                n,
                total_ms
            );
            let _ = writeln!(o, "  kind | calls a frame | us a call | thread-ms a frame | share");
            let mut order: Vec<usize> = (0..KINDS).filter(|&i| self.frame_kinds.calls[i] > 0 || k.cycles[i] > 0).collect();
            order.sort_by(|&a, &b| k.cycles[b].cmp(&k.cycles[a]));
            for i in order {
                let ms = k.cycles[i] as f64 / self.tsc_hz * 1000.0 / f64::from(n);
                let per = if k.calls[i] > 0 { k.cycles[i] as f64 / self.tsc_hz * 1e6 / k.calls[i] as f64 } else { 0.0 };
                let _ = writeln!(
                    o,
                    "  {} | {} | {:.3} | {:.2} | {:.1} %",
                    kind_name(i),
                    self.frame_kinds.calls[i],
                    per,
                    ms,
                    100.0 * ms / total_ms
                );
            }
            // Inside the heaviest kinds: TP1's parts (nested: the bind's parts are also inside "indirect: prepare"
            // and "prepare: bind"; names in parentheses are counts, given a call).
            let mut heavy: Vec<usize> = (0..KINDS).filter(|&i| i != GAP && k.calls[i] > 0).collect();
            heavy.sort_by(|&a, &b| k.cycles[b].cmp(&k.cycles[a]));
            for &i in heavy.iter().take(8) {
                let row_us = k.cycles[i] as f64 / self.tsc_hz * 1e6 / k.calls[i] as f64;
                let _ = writeln!(o, "  INSIDE {} ({:.3} us a call): part | us a call | share of the call | count a call", kind_name(i), row_us);
                for p in 0..PARTS {
                    if k.pt[i][p] == 0 && k.pn[i][p] == 0 {
                        continue;
                    }
                    let us = k.pt[i][p] as f64 / self.tsc_hz * 1e6 / k.calls[i] as f64;
                    let _ = writeln!(
                        o,
                        "    {} | {:.3} | {:.1} % | {:.2}",
                        crate::tprof::part_name(p),
                        us,
                        100.0 * us / row_us,
                        k.pn[i][p] as f64 / k.calls[i] as f64
                    );
                }
            }
        }
        // Lists: the bench against the game, in the game's phase.
        let phase = self.game_bits.min(self.phases - 1);
        let med = self.list_median(phase);
        let med_cycles = self.list_cycles(phase);
        let (mut bench_cyc, mut game_cyc) = (0.0, 0.0);
        let mut ratios: Vec<f64> = Vec::new();
        let (mut bench_sum, mut game_sum) = (0.0, 0.0);
        let partial = self.streams.iter().filter(|s| !s.game_whole).count();
        for (k, s) in self.streams.iter().enumerate() {
            if s.game_whole && s.game_ns > 0 && med[k].is_finite() {
                bench_sum += med[k];
                game_sum += s.game_ns as f64;
                bench_cyc += med_cycles[k];
                game_cyc += s.game_cycles as f64;
                if s.game_ns > 100_000 {
                    ratios.push(med[k] / s.game_ns as f64);
                }
            }
        }
        let mut r = ratios.clone();
        r.sort_by(f64::total_cmp);
        let q = |f: f64| if r.is_empty() { f64::NAN } else { r[((r.len() - 1) as f64 * f) as usize] };
        let _ = writeln!(
            o,
            "FIDELITY, list by list (bench median in the game's phase over the game's own time for the same list; {} lists begun before the bench armed left out): all lists {:.3} ({:.1} of {:.1} thread-ms); lists over 0.1 ms ({}): median {:.3}, tenth {:.3}, ninetieth {:.3}",
            partial,
            bench_sum / game_sum,
            bench_sum / 1e6,
            game_sum / 1e6,
            r.len(),
            q(0.5),
            q(0.1),
            q(0.9)
        );
        let _ = writeln!(
            o,
            "FIDELITY on a processor (thread cycles, QueryThreadCycleTime: the game's time off the processor left out): bench {:.1} ms over game {:.1} ms = {:.3}; the game's lists were on a processor {:.0} % of their time, the bench's {:.0} %",
            bench_cyc / self.tsc_hz * 1000.0,
            game_cyc / self.tsc_hz * 1000.0,
            bench_cyc / game_cyc,
            100.0 * (game_cyc / self.tsc_hz * 1e9) / game_sum,
            100.0 * (bench_cyc / self.tsc_hz * 1e9) / bench_sum
        );
        let longest = (0..self.streams.len()).max_by_key(|&k| self.streams[k].calls);
        let slowest = (0..self.streams.len()).max_by_key(|&k| self.streams[k].game_ns);
        for (what, k) in [("most calls", longest), ("longest in the game", slowest)] {
            if let Some(k) = k {
                let s = &self.streams[k];
                let _ = writeln!(
                    o,
                    "the list with the {what}: #{k} kind {} {} calls, game {:.2} ms, bench {:.2} ms",
                    s.kind,
                    s.calls,
                    s.game_ns as f64 / 1e6,
                    med[k] / 1e6
                );
            }
        }
        let mut by_game: Vec<usize> = (0..self.streams.len()).collect();
        by_game.sort_by(|&a, &b| self.streams[b].game_ns.cmp(&self.streams[a].game_ns));
        let _ = writeln!(o, "  list | kind | calls | game ms | bench ms | bench/game | game on-CPU ms | bench on-CPU ms | bench/game on-CPU | whole");
        for &k in by_game.iter().take(15) {
            let s = &self.streams[k];
            let _ = writeln!(
                o,
                "  #{k} | {} | {} | {:.2} | {:.2} | {:.3} | {:.2} | {:.2} | {:.3} | {}",
                s.kind,
                s.calls,
                s.game_ns as f64 / 1e6,
                med[k] / 1e6,
                med[k] / s.game_ns.max(1) as f64,
                s.game_cycles as f64 / self.tsc_hz * 1000.0,
                med_cycles[k] / self.tsc_hz * 1000.0,
                med_cycles[k] / s.game_cycles.max(1) as f64,
                u8::from(s.game_whole)
            );
        }
        let _ = medians;
        o
    }

    fn loops_csv(&self) -> String {
        let mut o = String::from("loop,round,phase,threads,metered,thread_ms,cpu_ms,wall_ms,calls,drawn\n");
        for (i, l) in self.loops.iter().enumerate() {
            o += &format!(
                "{i},{},{},{},{},{:.4},{:.4},{:.4},{},{}\n",
                l.round,
                phase_name(self.names, l.phase).replace(',', ";"),
                l.threads,
                u8::from(l.metered),
                l.thread_ms(),
                l.cycles.iter().sum::<u64>() as f64 / self.tsc_hz * 1000.0,
                l.wall_ns as f64 / 1e6,
                self.calls(),
                l.drawn
            );
        }
        o
    }

    fn lists_csv(&self) -> String {
        let meds: Vec<Vec<f64>> = (0..self.phases).map(|p| self.list_median(p)).collect();
        let cyc: Vec<Vec<f64>> = (0..self.phases).map(|p| self.list_cycles(p)).collect();
        let mut o = String::from("list,kind,calls,words,uploads,game_whole,game_us,game_cpu_us");
        for p in 0..self.phases {
            o += &format!(",bench_us[{}]", phase_name(self.names, p).replace(',', ";"));
        }
        for p in 0..self.phases {
            o += &format!(",bench_cpu_us[{}]", phase_name(self.names, p).replace(',', ";"));
        }
        o += ",loop0_us\n";
        for (k, s) in self.streams.iter().enumerate() {
            o += &format!(
                "{k},{},{},{},{},{},{:.1},{:.1}",
                s.kind,
                s.calls,
                s.words,
                s.uploads,
                u8::from(s.game_whole),
                s.game_ns as f64 / 1e3,
                s.game_cycles as f64 / self.tsc_hz * 1e6
            );
            for m in &meds {
                o += &format!(",{:.1}", m[k] / 1e3);
            }
            for c in &cyc {
                o += &format!(",{:.1}", c[k] / self.tsc_hz * 1e6);
            }
            o += &format!(",{:.1}\n", self.loops.first().map_or(0.0, |l| l.ns[k] as f64 / 1e3));
        }
        o
    }

    fn parts_csv(&self) -> String {
        let mut o = String::from("phase,kind,calls_timed,part,us_per_call,count_per_call\n");
        for phase in 0..self.phases {
            let k = &self.kinds_by_phase[phase as usize];
            for i in (0..KINDS).filter(|&i| k.calls[i] > 0) {
                for p in (0..PARTS).filter(|&p| k.pt[i][p] > 0 || k.pn[i][p] > 0) {
                    o += &format!(
                        "{},{},{},{},{:.4},{:.4}\n",
                        phase_name(self.names, phase).replace(',', ";"),
                        kind_name(i),
                        k.calls[i],
                        crate::tprof::part_name(p).replace(',', ";"),
                        k.pt[i][p] as f64 / self.tsc_hz * 1e6 / k.calls[i] as f64,
                        k.pn[i][p] as f64 / k.calls[i] as f64
                    );
                }
            }
        }
        o
    }

    fn kinds_csv(&self) -> String {
        let mut o = String::from("phase,kind,op,calls_per_frame,timed_calls,us_per_call,thread_ms_per_frame\n");
        for phase in 0..self.phases {
            let n = self.metered_loops[phase as usize];
            if n == 0 {
                continue;
            }
            let k = &self.kinds_by_phase[phase as usize];
            for i in (0..KINDS).filter(|&i| self.frame_kinds.calls[i] > 0 || k.cycles[i] > 0) {
                let ms = k.cycles[i] as f64 / self.tsc_hz * 1000.0 / f64::from(n);
                let per = if k.calls[i] > 0 { k.cycles[i] as f64 / self.tsc_hz * 1e6 / k.calls[i] as f64 } else { 0.0 };
                o += &format!(
                    "{},{},{i},{},{},{:.4},{:.4}\n",
                    phase_name(self.names, phase).replace(',', ";"),
                    kind_name(i),
                    self.frame_kinds.calls[i],
                    k.calls[i],
                    per,
                    ms
                );
            }
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asked_reads_route_frame_seconds_and_threads() {
        let a = parse("150").unwrap();
        assert!(matches!(a.at, At::Route(s) if s == 150.0));
        assert_eq!(a.seconds, 12.0);
        let a = parse("f6000,8,4").unwrap();
        assert!(matches!(a.at, At::Frame(6000)));
        assert_eq!((a.seconds, a.threads), (8.0, 4));
        assert!(parse("x").is_none());
        assert_eq!(parse("10,99").unwrap().seconds, 20.0);
        let a = parse("225,12,6,12").unwrap();
        assert_eq!((a.threads, a.threads2), (6, Some(12)));
        assert_eq!(parse("225,12,6,6").unwrap().threads2, None);
    }

    #[test]
    fn a_stream_is_read_call_by_call() {
        let s = [3u64 | 2 << 16, 7, 8, 5, 9 | 1 << 16, 4];
        let v: Vec<(usize, Vec<u64>)> = calls(&s).map(|(op, w)| (op, w.to_vec())).collect();
        assert_eq!(v, vec![(3, vec![7, 8]), (5, vec![]), (9, vec![4])]);
    }

    #[test]
    fn medians_and_spreads() {
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&mut [4.0, 1.0, 2.0, 3.0]), 2.5);
        let (mean, sd, lo, hi) = spread(&[1.0, 2.0, 3.0]);
        assert_eq!((mean, sd, lo, hi), (2.0, 1.0, 1.0, 3.0));
        assert_eq!(phase_name(&["VICTORY_TABLE_MEMO".into(), "VICTORY_X".into()], 1), "TABLE_MEMO=1,X=0");
    }
}
