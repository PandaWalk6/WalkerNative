//! (Lead, 2026-12-03) `VICTORY_STEP_CLOCK_MS=<milliseconds>` (33.3333 for a 30 fps title): a test clock. From the
//! first frame of the world on, the title's `QueryPerformanceCounter` advances by exactly this much for each frame
//! the title presents, whatever the frame really took.
//!
//! Why: the owner's recorded route could not be repeated. Replayed by the wall clock, his run, the first replay and
//! the second all ended in different places within a minute: frame times differ from run to run, the title's
//! simulation follows the clock, and nothing corrects the drift. With this clock the simulation's time is a count of
//! frames, and a pad route replayed by the same count (`victory-hle`'s `VICTORY_PAD_REPLAY`) gives the title the
//! same input at the same simulation moment in every run. If the title is then repeatable, frame N shows the same
//! scene in every run, and two builds can be compared frame for frame.
//!
//! What it costs: the game runs slower or faster than life (at 22 real frames a second, 0.73 of its speed); sound
//! and anything else that reads another clock keep the real one. A test tool: not for play.
//!
//! The world's first frame (the anchor): the first present of the title's after a frame in which it made
//! `VICTORY_STEP_ANCHOR_SUBMITS` (10) submissions or more. Counted on the title's own threads, so the frame is the
//! same one in every run (the host's draw count arrives a frame or two later, by another thread). Before the anchor
//! the clock is the real one; it never goes back: within a frame it follows the real clock up to one tick short of
//! the step.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering::*};

/// The step in ticks of the performance counter; 0: off.
fn step() -> i64 {
    static STEP: OnceLock<i64> = OnceLock::new();
    *STEP.get_or_init(|| {
        let ms = std::env::var("VICTORY_STEP_CLOCK_MS").ok().and_then(|v| v.trim().parse::<f64>().ok()).filter(|ms| ms.is_finite() && *ms > 0.0);
        let Some(ms) = ms else { return 0 };
        let ticks = (ms * frequency() as f64 / 1000.0).round() as i64;
        tracing::warn!(
            ms,
            ticks,
            anchor_submits = anchor_submits(),
            "TEST CLOCK (VICTORY_STEP_CLOCK_MS): from the world's first frame the title's clock steps by this much a frame it presents; the game does not run at its real speed"
        );
        ticks.max(2)
    })
}

/// Whether the test clock is asked for.
pub fn on() -> bool {
    step() != 0
}

fn anchor_submits() -> u64 {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_STEP_ANCHOR_SUBMITS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(10))
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryPerformanceCounter(count: *mut i64) -> i32;
    fn QueryPerformanceFrequency(frequency: *mut i64) -> i32;
}

#[cfg(windows)]
fn frequency() -> i64 {
    let mut f = 0i64;
    // SAFETY: a place for the answer.
    unsafe { QueryPerformanceFrequency(&mut f) };
    f.max(1)
}

#[cfg(windows)]
fn real_now() -> i64 {
    let mut t = 0i64;
    // SAFETY: a place for the answer.
    unsafe { QueryPerformanceCounter(&mut t) };
    t
}

#[cfg(not(windows))]
fn frequency() -> i64 {
    10_000_000
}

#[cfg(not(windows))]
fn real_now() -> i64 {
    0
}

/// The system's own `QueryPerformanceCounter`, as the title's import had it.
static REAL: AtomicUsize = AtomicUsize::new(0);
/// Odd while the three below change (readers look again).
static SEQ: AtomicU64 = AtomicU64::new(0);
/// The test clock and the real clock at the start of the title's current frame.
static VIRTUAL: AtomicI64 = AtomicI64::new(0);
static REAL_AT: AtomicI64 = AtomicI64::new(0);
static ANCHORED: AtomicBool = AtomicBool::new(false);
/// Frames the title presented since the anchor.
static FRAMES: AtomicU64 = AtomicU64::new(0);
/// Submissions of the title's in its current frame.
static SUBMITS: AtomicU64 = AtomicU64::new(0);

/// What the title's import of `name`, which the host has at `address`, is bound to.
pub fn import(name: &str, address: usize) -> usize {
    if name != "QueryPerformanceCounter" || !on() {
        return address;
    }
    REAL.store(address, Relaxed);
    counter as *const () as usize
}

/// The test clock at the real time `real`.
fn at(real: i64) -> i64 {
    if !ANCHORED.load(Acquire) {
        return real;
    }
    loop {
        let seq = SEQ.load(Acquire);
        if seq & 1 == 0 {
            let (v, r) = (VIRTUAL.load(Relaxed), REAL_AT.load(Relaxed));
            if SEQ.load(Acquire) == seq {
                return v + (real - r).clamp(0, step() - 1);
            }
        }
        std::hint::spin_loop();
    }
}

/// The title's `QueryPerformanceCounter`.
unsafe extern "system" fn counter(out: *mut i64) -> i32 {
    let real = REAL.load(Relaxed);
    // SAFETY: the function the title's import named, with a place of ours for its answer.
    let real: unsafe extern "system" fn(*mut i64) -> i32 = unsafe { std::mem::transmute(real) };
    if out.is_null() {
        // SAFETY: the caller's own call.
        return unsafe { real(out) };
    }
    let mut now = 0i64;
    // SAFETY: as above.
    let ok = unsafe { real(&mut now) };
    // SAFETY: the caller's place for the answer, not null.
    unsafe { *out = at(now) };
    ok
}

/// The title made a submission (its own thread).
#[inline]
pub(crate) fn title_submitted() {
    if on() {
        SUBMITS.fetch_add(1, Relaxed);
    }
}

/// The title called its present (its own thread): the clock steps.
pub(crate) fn title_presented() {
    if !on() {
        return;
    }
    let submits = SUBMITS.swap(0, Relaxed);
    let now = real_now();
    if !ANCHORED.load(Relaxed) {
        if submits < anchor_submits() {
            return;
        }
        SEQ.fetch_add(1, AcqRel);
        VIRTUAL.store(now, Relaxed);
        REAL_AT.store(now, Relaxed);
        SEQ.fetch_add(1, AcqRel);
        ANCHORED.store(true, Release);
        tracing::warn!(submits, "TEST CLOCK: the anchor (the world's first frame): the title's clock steps a frame from here");
        return;
    }
    SEQ.fetch_add(1, AcqRel);
    VIRTUAL.fetch_add(step(), Relaxed);
    REAL_AT.store(now, Relaxed);
    FRAMES.fetch_add(1, Relaxed);
    SEQ.fetch_add(1, AcqRel);
}

/// Microseconds of the test clock since the anchor, counted in whole frames; `None` before the anchor or with the
/// clock off. (What a pad route is recorded and replayed by.)
pub fn micros() -> Option<u64> {
    if !on() || !ANCHORED.load(Acquire) {
        return None;
    }
    Some((FRAMES.load(Relaxed) as u128 * step() as u128 * 1_000_000 / frequency() as u128) as u64)
}

/// Frames the title presented since the anchor (`None` as [`micros`]).
pub fn frames() -> Option<u64> {
    (on() && ANCHORED.load(Acquire)).then(|| FRAMES.load(Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_never_goes_back_and_steps_a_frame() {
        // (The statics are this test's alone: nothing else in the tests touches them.)
        let step = 1000i64;
        let read = |real: i64| {
            let (v, r) = (VIRTUAL.load(Relaxed), REAL_AT.load(Relaxed));
            v + (real - r).clamp(0, step - 1)
        };
        VIRTUAL.store(50_000, Relaxed);
        REAL_AT.store(50_000, Relaxed);
        // Within a frame: the real clock, up to one tick short of the step.
        assert_eq!(read(50_000), 50_000);
        assert_eq!(read(50_400), 50_400);
        assert_eq!(read(53_000), 50_999);
        // The frame took three steps of real time: the clock stepped once.
        VIRTUAL.fetch_add(step, Relaxed);
        REAL_AT.store(53_000, Relaxed);
        assert_eq!(read(53_000), 51_000);
        assert_eq!(read(53_100), 51_100);
        // A short frame: still one step.
        VIRTUAL.fetch_add(step, Relaxed);
        REAL_AT.store(53_200, Relaxed);
        assert_eq!(read(53_200), 52_000);
    }
}
