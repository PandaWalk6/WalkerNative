//! (Serial-stages investigation, diagnostics only.) `VICTORY_CRIT_TRACE=<file>`: a per-frame critical-path trace of
//! every frame, for `fault-sites\tools\crittrace.py`, which walks the chain backwards from each present.
//!
//! What is recorded (each an event of 48 bytes: two times, three words, the thread, a kind):
//! - the title: each list's recording begun and closed, each piece of it handed to the translating threads, each
//!   submission put in the line (with its recordings), its present call and the wait in it, its waits for room in the
//!   line and for drains, its frame-pacing wait (`crate::frame::wait`), its frame-end wait for GPU token N-1
//!   (`victory_hle::crittrace_hook`, the call at 0x1424747aa in the throttle 0x142474740), and every value told to it
//!   (fences set, bottom-of-pipe writes);
//! - the translating threads: each piece translated, with the thread's processor cycles before and after;
//! - the submitting thread: each idle stretch with what the head of the line stood at, each job with cycles, each
//!   span of ours it runs (`crate::timeline::Span`, the "submit: ..." stages and what nests in them; the hot
//!   per-copy spans are left out), each ExecuteCommandLists with the fence value signalled behind it, and the
//!   system's busy processors at each present;
//! - the relay: its waits for the card and its landings.
//!
//! `VICTORY_CRIT_TRACE` also names a live switch for `VICTORY_AB` (bit on = recording), so one run can measure the
//! trace's own cost. Without the variable nothing is recorded and every hook is one load of a flag.
//!
//! The events go into one ring made ahead (a place costs one atomic addition); a thread of its own writes them to
//! `<file>` every 50 ms, and names (spans, threads, kinds, measured costs) to `<file>.names.txt`.

use std::cell::{Cell, UnsafeCell};
use std::collections::HashMap;
use std::io::Write;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering::*};

/// Kinds (the analyser's table is written beside the file).
pub mod k {
    pub const TEST: u16 = 0;
    pub const LIST_BEGIN: u16 = 1;
    pub const LIST_CLOSE: u16 = 2;
    pub const HAND: u16 = 3;
    pub const SUB_PUSH: u16 = 4;
    pub const SUB_REC: u16 = 5;
    pub const TPRESENT: u16 = 6;
    pub const ROOM: u16 = 7;
    pub const DRAIN: u16 = 8;
    pub const FRAME_WAIT: u16 = 9;
    pub const TOKEN: u16 = 10;
    pub const TOLD: u16 = 11;
    pub const FRAME: u16 = 12;
    pub const CHUNK: u16 = 20;
    pub const WIDE_JOB: u16 = 21;
    /// (Engineer R, `crate::refclass`) A part of a refresh: a = class | stage << 8 | carded << 12 | submitting thread
    /// << 13, b = bytes taken, c = bytes asked.
    pub const REF_PART: u16 = 22;
    /// (Engineer R) A submission's sends to copies in the card's memory of one class: a = class, b = bytes, c = runs |
    /// word pairs << 32.
    pub const CARD_CLASS: u16 = 23;
    /// (Engineer S1, `VICTORY_CRIT_PIECES`) What a piece just translated held (right after its CHUNK, same thread):
    /// a = recording, b = draws | dispatches << 16 | indirect executions << 32 | pipelines set << 48, c = tables and
    /// root arguments | copies << 16 | barriers << 32 | other calls << 48 (each at most 0xffff).
    pub const PIECE: u16 = 24;
    pub const IDLE: u16 = 30;
    pub const JOB: u16 = 32;
    pub const UNFOLD: u16 = 34;
    pub const SPAN: u16 = 35;
    pub const SENT: u16 = 36;
    pub const SYS: u16 = 37;
    pub const RELAY_WAIT: u16 = 40;
    pub const RELAY_LAND: u16 = 41;
    pub const MARK: u16 = 50;
    pub const NAMES: [(u16, &str); 27] = [
        (TEST, "test"),
        (LIST_BEGIN, "list_begin"),
        (LIST_CLOSE, "list_close"),
        (HAND, "hand"),
        (SUB_PUSH, "sub_push"),
        (SUB_REC, "sub_rec"),
        (TPRESENT, "title_present"),
        (ROOM, "room"),
        (DRAIN, "drain"),
        (FRAME_WAIT, "frame_wait"),
        (TOKEN, "token_wait"),
        (TOLD, "told"),
        (FRAME, "frame"),
        (CHUNK, "chunk"),
        (WIDE_JOB, "wide_job"),
        (REF_PART, "ref_part"),
        (CARD_CLASS, "card_class"),
        (PIECE, "piece"),
        (IDLE, "idle"),
        (JOB, "job"),
        (UNFOLD, "unfold"),
        (SPAN, "span"),
        (SENT, "sent"),
        (SYS, "sys"),
        (RELAY_WAIT, "relay_wait"),
        (RELAY_LAND, "relay_land"),
        (MARK, "mark"),
    ];
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Ev {
    t0: u64,
    t1: u64,
    a: u64,
    b: u64,
    c: u64,
    tid: u32,
    kind: u16,
    _pad: u16,
}

struct Slot {
    ev: UnsafeCell<Ev>,
    /// The place's number plus one once written.
    seq: AtomicU64,
}

const SLOTS: usize = 1 << 20;
static RING: AtomicPtr<Slot> = AtomicPtr::new(std::ptr::null_mut());
static NEXT: AtomicU64 = AtomicU64::new(0);
/// Recording now.
static ON: AtomicBool = AtomicBool::new(false);
/// Events lost (the ring lapped before the writer read them).
static LOST: AtomicU64 = AtomicU64::new(0);

fn wanted() -> Option<&'static std::path::PathBuf> {
    static FILE: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    FILE.get_or_init(|| std::env::var_os("VICTORY_CRIT_TRACE").filter(|v| !v.is_empty() && v != "0").map(Into::into)).as_ref()
}

/// Whether events are recorded now.
#[inline(always)]
pub fn on() -> bool {
    ON.load(Relaxed)
}

/// The performance counter.
#[inline(always)]
pub fn ticks() -> u64 {
    crate::timeline::ticks()
}

#[inline]
fn tid() -> u32 {
    thread_local!(static ID: Cell<u32> = const { Cell::new(0) });
    ID.with(|id| {
        if id.get() == 0 {
            // SAFETY: a plain query.
            id.set(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() });
        }
        id.get()
    })
}

#[inline]
fn put(kind: u16, t0: u64, t1: u64, a: u64, b: u64, c: u64) {
    let ring = RING.load(Acquire);
    if ring.is_null() {
        return;
    }
    let at = NEXT.fetch_add(1, Relaxed);
    // SAFETY: inside the ring; the place is this call's until its number is published (a writer a whole ring later
    // would find it published and the reader counts it lost).
    unsafe {
        let slot = &*ring.add(at as usize & (SLOTS - 1));
        *slot.ev.get() = Ev { t0, t1, a, b, c, tid: tid(), kind, _pad: 0 };
        slot.seq.store(at + 1, Release);
    }
}

/// (Engineer R) An event with its own times and words, if recording.
#[inline]
pub(crate) fn put_raw(kind: u16, t0: u64, t1: u64, a: u64, b: u64, c: u64) {
    if on() {
        put(kind, t0, t1, a, b, c);
    }
}

/// An event now.
#[inline]
pub fn ev(kind: u16, a: u64, b: u64) {
    if on() {
        put(kind, ticks(), 0, a, b, 0);
    }
}

/// An event now, with this thread's processor cycles.
#[inline]
pub fn ev_cycles(kind: u16, a: u64, b: u64) {
    if on() {
        put(kind, ticks(), 0, a, b, cycles());
    }
}

/// A stretch from `t0` ([`ticks`]) to now.
#[inline]
pub fn stretch(kind: u16, t0: u64, a: u64, b: u64) {
    if on() && t0 != 0 {
        put(kind, t0, ticks(), a, b, 0);
    }
}

/// A stretch from `t0` to now, with this thread's cycles then (`c0`) and now: `c` is the difference.
#[inline]
pub fn stretch_cycles(kind: u16, t0: u64, c0: u64, a: u64, b: u64) {
    if on() && t0 != 0 {
        put(kind, t0, ticks(), a, b, cycles().wrapping_sub(c0));
    }
}

/// [`ticks`] if recording, else 0 (for [`stretch`]).
#[inline]
pub fn begin() -> u64 {
    if on() { ticks() } else { 0 }
}

/// (ticks, cycles) if recording, else zeros (for [`stretch_cycles`]).
#[inline]
pub fn begin_cycles() -> (u64, u64) {
    if on() { (ticks(), cycles()) } else { (0, 0) }
}

#[inline]
fn cycles() -> u64 {
    crate::crit::cycles()
}

thread_local! {
    /// This thread's spans of ours are recorded ([`spans_here`]).
    static SPANS: Cell<bool> = const { Cell::new(false) };
    /// (Engineer S1, `VICTORY_CRIT_PIECES`) This thread's spans are recorded when they last at least
    /// [`long_ticks`] (the translating threads: what inside a slow piece took the time).
    static LONG: Cell<bool> = const { Cell::new(false) };
}

/// This thread's spans are recorded (the submitting thread, the relay).
pub fn record_spans_here() {
    SPANS.with(|s| s.set(true));
}

/// (Engineer S1) `VICTORY_CRIT_PIECES=<microseconds>` (`1`: 250), with `VICTORY_CRIT_TRACE` only: each piece a
/// translating thread translates is followed by what it held ([`k::PIECE`]), a slow one is named in the log, and the
/// spans of ours on the translating threads that last at least that long are recorded. 0: none of it.
pub fn pieces_us() -> u64 {
    static US: OnceLock<u64> = OnceLock::new();
    *US.get_or_init(|| {
        if wanted().is_none() {
            return 0;
        }
        match std::env::var("VICTORY_CRIT_PIECES").ok().as_deref().map(str::trim) {
            Some("1") => 250,
            Some(v) => v.parse().unwrap_or(0),
            None => 0,
        }
    })
}

/// Whether [`pieces_us`] is on and recording now.
#[inline]
pub fn pieces() -> bool {
    on() && pieces_us() != 0
}

/// [`pieces_us`] in ticks.
fn long_ticks() -> u64 {
    static TICKS: OnceLock<u64> = OnceLock::new();
    *TICKS.get_or_init(|| {
        let mut freq = 0i64;
        // SAFETY: a valid out pointer.
        unsafe { windows_sys::Win32::System::Performance::QueryPerformanceFrequency(&mut freq) };
        pieces_us().saturating_mul(freq.max(1) as u64) / 1_000_000
    })
}

/// (Engineer S1) This thread's long spans are recorded ([`pieces_us`]): the translating threads.
pub fn record_long_spans_here() {
    if pieces_us() != 0 {
        LONG.with(|s| s.set(true));
    }
}

/// Spans too many and too short to keep (one per copy or texture looked at).
#[inline]
fn hot(name: &str) -> bool {
    matches!(name, "a copy's refresh" | "a texture's refresh" | "a step of ours" | "a fault looked at" | "a fence set")
}

/// Whether a span named `name` on this thread is recorded.
#[inline(always)]
pub fn spans_here(name: &'static str) -> bool {
    on() && ((SPANS.with(Cell::get) && !hot(name)) || LONG.with(Cell::get))
}

/// A span of ours ended (`crate::timeline::Span`).
#[inline]
pub fn span_closed(name: &'static str, t0: u64, t1: u64) {
    if !on() {
        return;
    }
    let kept = if SPANS.with(Cell::get) {
        !hot(name)
    } else {
        // (Engineer S1, `VICTORY_CRIT_PIECES`) A translating thread's span, kept when long.
        LONG.with(Cell::get) && t1.saturating_sub(t0) >= long_ticks()
    };
    if kept {
        put(k::SPAN, t0, t1, name.as_ptr() as u64, name.len() as u64, 0);
    }
}

/// Lists went to the card from `t0`: `fence` is signalled behind them.
#[inline]
pub fn sent(t0: u64, fence: u64) {
    if on() {
        put(k::SENT, t0, ticks(), fence, 0, 0);
    }
}

/// `value` is stored at `at`, where the title looks for it.
#[inline]
pub fn told(at: usize, value: u64) {
    if on() {
        put(k::TOLD, ticks(), 0, at as u64, value, 0);
    }
}

/// The system's processor times (idle, kernel + user), 100 ns units.
pub fn sys() {
    if !on() {
        return;
    }
    use windows_sys::Win32::Foundation::FILETIME;
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut idle, mut kernel, mut user) = (zero, zero, zero);
    // SAFETY: three valid out pointers.
    if unsafe { windows_sys::Win32::System::Threading::GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return;
    }
    let v = |f: FILETIME| u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime);
    // (Kernel time includes idle time.)
    put(k::SYS, ticks(), 0, v(idle), v(kernel) + v(user), 0);
}

/// Numbers for recordings and submissions (0: none).
static RECORDINGS: AtomicU64 = AtomicU64::new(0);
static SUBMISSIONS: AtomicU64 = AtomicU64::new(0);

pub fn recording_id() -> u64 {
    RECORDINGS.fetch_add(1, Relaxed) + 1
}

pub fn submission_id() -> u64 {
    SUBMISSIONS.fetch_add(1, Relaxed) + 1
}

/// The title's present ended (on its thread): starts the trace once, follows the live switch.
pub fn frame(frame: u64) {
    let Some(file) = wanted() else {
        return;
    };
    static STARTED: OnceLock<bool> = OnceLock::new();
    if !*STARTED.get_or_init(|| start(file)) {
        return;
    }
    let live = crate::ab::pick("VICTORY_CRIT_TRACE").unwrap_or(true);
    if live != ON.load(Relaxed) {
        if live {
            ON.store(true, Release);
            ev(k::MARK, 1, 0);
        } else {
            ev(k::MARK, 0, 0);
            ON.store(false, Release);
        }
    }
    ev(k::FRAME, frame, u64::from(crate::ab::bits()));
}

fn start(file: &std::path::Path) -> bool {
    let slots: Vec<Slot> = (0..SLOTS).map(|_| Slot { ev: UnsafeCell::new(Ev::default()), seq: AtomicU64::new(0) }).collect();
    let ring = Box::leak(slots.into_boxed_slice()).as_mut_ptr();
    RING.store(ring, Release);
    let out = match std::fs::File::create(file) {
        Ok(f) => f,
        Err(e) => {
            tracing::warn!(error = %e, file = %file.display(), "crit trace: cannot write the file (VICTORY_CRIT_TRACE)");
            return false;
        }
    };
    let names_file = {
        let mut n = file.as_os_str().to_owned();
        n.push(".names.txt");
        std::path::PathBuf::from(n)
    };
    let mut names = match std::fs::File::create(&names_file) {
        Ok(f) => std::io::BufWriter::new(f),
        Err(e) => {
            tracing::warn!(error = %e, "crit trace: cannot write the names file");
            return false;
        }
    };
    // What an event and a cycle count cost here, measured on this thread before recording begins (kind TEST).
    ON.store(true, Release);
    let n = 20_000u64;
    let t = std::time::Instant::now();
    for i in 0..n {
        ev(k::TEST, i, 0);
    }
    let emit_ns = t.elapsed().as_nanos() as f64 / n as f64;
    let t = std::time::Instant::now();
    let mut sum = 0u64;
    for _ in 0..n {
        sum = sum.wrapping_add(cycles());
    }
    let cycles_ns = t.elapsed().as_nanos() as f64 / n as f64;
    std::hint::black_box(sum);
    ON.store(false, Release);
    let rate = cycle_rate();
    let mut freq = 0i64;
    // SAFETY: a valid out pointer.
    unsafe { windows_sys::Win32::System::Performance::QueryPerformanceFrequency(&mut freq) };
    RATE.store(rate.to_bits(), Relaxed);
    FREQ.store(freq.max(1) as u64, Relaxed);
    let _ = writeln!(names, "F\t{freq}\t{rate:.3}\t{}", size_of::<Ev>());
    let _ = writeln!(names, "C\temit_ns\t{emit_ns:.1}\tcycles_ns\t{cycles_ns:.1}");
    for (kind, name) in k::NAMES {
        let _ = writeln!(names, "K\t{kind}\t{name}");
    }
    let _ = names.flush();
    tracing::info!(
        file = %file.display(),
        emit_ns = format_args!("{emit_ns:.1}"),
        cycles_ns = format_args!("{cycles_ns:.1}"),
        cycles_per_us = format_args!("{rate:.1}"),
        "crit trace: recording (VICTORY_CRIT_TRACE); an event costs this many ns, a cycle count that many"
    );
    let spawned = std::thread::Builder::new().name("victory-crit-trace".into()).spawn(move || writer(out, names));
    if spawned.is_err() {
        tracing::warn!("crit trace: no thread to write the file");
        return false;
    }
    true
}

/// (Engineer S1) The cycle rate and tick frequency measured at the start, for [`ticks_ms`] and [`cycles_ms`].
static RATE: AtomicU64 = AtomicU64::new(0);
static FREQ: AtomicU64 = AtomicU64::new(10_000_000);

/// Ticks ([`ticks`]) in milliseconds.
pub fn ticks_ms(ticks: u64) -> f64 {
    ticks as f64 * 1000.0 / FREQ.load(Relaxed).max(1) as f64
}

/// A thread's cycles in milliseconds on a processor (0 before the trace started).
pub fn cycles_ms(cycles: u64) -> f64 {
    let rate = f64::from_bits(RATE.load(Relaxed));
    if rate > 0.0 { cycles as f64 / rate / 1000.0 } else { 0.0 }
}

/// Cycles a microsecond of a thread that runs all the while.
fn cycle_rate() -> f64 {
    let mut best = 0f64;
    for _ in 0..3 {
        let (c0, t0) = (cycles(), std::time::Instant::now());
        while t0.elapsed().as_micros() < 4000 {
            std::hint::spin_loop();
        }
        best = best.max((cycles() - c0) as f64 / t0.elapsed().as_micros() as f64);
    }
    best
}

fn writer(file: std::fs::File, mut names: std::io::BufWriter<std::fs::File>) {
    let mut out = std::io::BufWriter::with_capacity(1 << 20, file);
    let _ = out.write_all(b"CRTRACE1");
    let mut read = 0u64;
    let mut spans: HashMap<(u64, u64), ()> = HashMap::new();
    let mut threads: HashMap<u32, String> = HashMap::new();
    let mut last_threads = std::time::Instant::now() - std::time::Duration::from_secs(10);
    let mut bytes: Vec<u8> = Vec::with_capacity(1 << 20);
    let mut written = 0u64;
    let mut last_log = std::time::Instant::now();
    loop {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let ring = RING.load(Acquire);
        let end = NEXT.load(Acquire);
        bytes.clear();
        while read < end {
            // SAFETY: inside the ring.
            let slot = unsafe { &*ring.add(read as usize & (SLOTS - 1)) };
            let mut seq = slot.seq.load(Acquire);
            let mut tries = 0;
            while seq < read + 1 && tries < 20_000 {
                std::hint::spin_loop();
                tries += 1;
                seq = slot.seq.load(Acquire);
            }
            if seq != read + 1 {
                LOST.fetch_add(1, Relaxed);
                read += 1;
                continue;
            }
            // SAFETY: published; a writer a ring later would change `seq`, checked again below.
            let ev = unsafe { *slot.ev.get() };
            if slot.seq.load(Acquire) != read + 1 {
                LOST.fetch_add(1, Relaxed);
                read += 1;
                continue;
            }
            read += 1;
            if ev.kind == k::SPAN && spans.insert((ev.a, ev.b), ()).is_none() {
                // SAFETY: the pointer and length of a `&'static str`.
                let name = unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(ev.a as *const u8, ev.b as usize)) };
                let _ = writeln!(names, "S\t{:x}\t{}\t{name}", ev.a, ev.b);
            }
            if !threads.contains_key(&ev.tid) {
                threads.insert(ev.tid, String::new());
            }
            // SAFETY: plain data of its size.
            bytes.extend_from_slice(unsafe { std::slice::from_raw_parts((&raw const ev).cast::<u8>(), size_of::<Ev>()) });
        }
        if !bytes.is_empty() {
            let _ = out.write_all(&bytes);
            let _ = out.flush();
            written += (bytes.len() / size_of::<Ev>()) as u64;
        }
        if last_threads.elapsed().as_secs() >= 2 {
            last_threads = std::time::Instant::now();
            for (id, name) in crate::crit::thread_names() {
                if threads.get(&id).is_none_or(String::is_empty) && !name.is_empty() {
                    let _ = writeln!(names, "T\t{id}\t{name}");
                    threads.insert(id, name);
                }
            }
            let _ = names.flush();
        }
        if last_log.elapsed().as_secs() >= 30 {
            last_log = std::time::Instant::now();
            tracing::info!(written, lost = LOST.load(Relaxed), "crit trace: events written so far (VICTORY_CRIT_TRACE)");
        }
    }
}
