//! (Round 23) Ports from foxhound v0.8 (readmet3xt-lab/foxhound, head 4349ab5, GPL-3.0-or-later like this tree; its
//! source was read, never built or run) of work taken off the submit thread (`victory-submit`, which paces the frame:
//! `fault-sites\native-uploads-budget.md`) and of stability fixes. Each is behind its own switch, off by default, and
//! A/B-able by name with `VICTORY_AB` in diagnostics builds where it can change while the title runs (the switch's bit
//! is looked up once, then read as `crate::ab::pick` reads it). Notes: `fault-sites\fox-port-round2.md`.
//!
//! - `VICTORY_SPARE_BATCH=1` (foxhound `host.rs` `SPARE_BATCH`, always on there): the submission's `host::Batch`
//!   (its tables and lists) is emptied and kept on the submitting thread for its next submission, not made anew from
//!   nothing and freed ~28 times a frame.
//! - `VICTORY_FRESH_OPEN=1` (foxhound `VICTORY_FRESH_OPEN`, on there): the new host list a submitted title list gets
//!   is left open for the title's next reset (which then has nothing to undo), not closed at once on the submitting
//!   thread (~200 empty `Close` calls a frame) and reset again.
//! - `VICTORY_HEAP_SYNC_AT_SUBMIT=1` (foxhound `heap_marks.rs`, off there too): the heaps' records round is asked for
//!   at the title's submit, so it runs while the submission waits in the line (`crate::heap_marks`).
//! - `VICTORY_ASK_HOLD_PAGES=1` (foxhound `VICTORY_ASK_HOLD_ALL=0`, its default; that spelling works too): a
//!   submission's write-watch askings hold only the pages they ask about, not all memory (`crate::watch`).
//! - `VICTORY_BURY_ASIDE=1` (foxhound `VICTORY_BURY_ASIDE`, on there): retired objects are dropped by a thread of their
//!   own (`victory-bury`), not by the landing or submitting thread, while fewer than a bound wait.
//! - `VICTORY_PLANE_SAME=1` (round 1's port, `crate::texture`): now A/B-able and metered here.
//! - `VICTORY_SAMPLER_ORDER=1` (foxhound `pipeline/samplers.rs`, on there): static samplers made in one order in
//!   every process (`crate::pipeline::samplers`). Start-time only: the driver's table is the process's.
//! - `VICTORY_THIN_BAKE=1|2` (foxhound `VICTORY_THIN_BAKE`, 2 there): under THIN, lists that bind a pipeline of the
//!   title's decoration bake are translated at the title's calls from that bind on, once what was handed over before
//!   is translated (`crate::list::thin`).
//!
//! Meter lines `round23 ...` every 5 s for each switch that is set (to any value, `0` too, so an "off" run is metered
//! as well) or named in `VICTORY_AB`; `VICTORY_ROUND23_METER=1` says them all.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// A switch: its name, its bit among the `VICTORY_AB` ones, its own value.
pub(crate) struct Switch {
    name: &'static str,
    /// Another variable and the value of it that turns this on as `1` (foxhound's own spelling).
    alias: Option<(&'static str, &'static str)>,
    /// The highest value it takes (1, or 2 for `VICTORY_THIN_BAKE`).
    most: u8,
    /// Whether `VICTORY_AB` may change it while the title runs.
    #[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
    live: bool,
    #[cfg(feature = "diagnostics")]
    bit: OnceLock<Option<u32>>,
    env: OnceLock<u8>,
}

impl Switch {
    const fn new(name: &'static str, alias: Option<(&'static str, &'static str)>, most: u8, live: bool) -> Switch {
        Switch {
            name,
            alias,
            most,
            live,
            #[cfg(feature = "diagnostics")]
            bit: OnceLock::new(),
            env: OnceLock::new(),
        }
    }

    /// 0 off, else the mode.
    #[inline]
    pub(crate) fn mode(&'static self) -> u8 {
        // (Critical-thread investigation) Named in `VICTORY_CRIT_PACK_OF` with `VICTORY_CRIT_PACK` in `VICTORY_AB`:
        // on and off with the package's bit.
        #[cfg(all(windows, feature = "diagnostics"))]
        if self.live && crate::crit::pack_has(self.name) && crate::crit::pack_live() {
            return u8::from(crate::crit::pack_on());
        }
        #[cfg(feature = "diagnostics")]
        if self.live
            && let Some(bit) = *self.bit.get_or_init(|| crate::ab::bit(self.name))
        {
            if !crate::ab::on(bit) {
                return 0;
            }
            let own = self.own();
            return if own != 0 { own } else { self.most };
        }
        self.own()
    }

    fn own(&'static self) -> u8 {
        *self.env.get_or_init(|| {
            let value = std::env::var(self.name).ok();
            match value.as_deref().map(str::trim) {
                Some("1") => 1,
                Some("2") if self.most >= 2 => 2,
                _ => match self.alias {
                    Some((name, on)) if std::env::var(name).ok().as_deref().map(str::trim) == Some(on) => 1,
                    _ => 0,
                },
            }
        })
    }

    fn switched(&'static self) -> bool {
        #[cfg(feature = "diagnostics")]
        if self.live && crate::ab::bit(self.name).is_some() {
            return true;
        }
        false
    }

    /// Set to any value (or its alias), or named in `VICTORY_AB`: its meter line is said.
    fn asked(&'static self) -> bool {
        self.switched()
            || std::env::var_os(self.name).is_some()
            || self.alias.is_some_and(|(name, _)| std::env::var_os(name).is_some())
            || all_meters()
    }

    /// Its "on" line, once (at the first meter line, or by the caller).
    pub(crate) fn announce(&'static self) {
        let (mode, switched) = (self.own(), self.switched());
        if mode != 0 || switched {
            tracing::warn!(
                "ROUND 23 SWITCH ON: {}={}{} (round23.rs; meter lines 'round23 ...' every 5 s)",
                self.name,
                mode,
                if switched { ", turned on and off by VICTORY_AB" } else { "" }
            );
        } else if std::env::var_os(self.name).is_some() {
            tracing::info!("round 23 switch {} is set but OFF (metered as the 'off' side)", self.name);
        }
    }
}

pub(crate) static SPARE_BATCH: Switch = Switch::new("VICTORY_SPARE_BATCH", None, 1, true);
pub(crate) static FRESH_OPEN: Switch = Switch::new("VICTORY_FRESH_OPEN", None, 1, true);
pub(crate) static HEAP_SYNC_AT_SUBMIT: Switch = Switch::new("VICTORY_HEAP_SYNC_AT_SUBMIT", None, 1, true);
pub(crate) static ASK_HOLD_PAGES: Switch = Switch::new("VICTORY_ASK_HOLD_PAGES", Some(("VICTORY_ASK_HOLD_ALL", "0")), 1, true);
pub(crate) static BURY_ASIDE: Switch = Switch::new("VICTORY_BURY_ASIDE", None, 1, true);
pub(crate) static PLANE_SAME: Switch = Switch::new("VICTORY_PLANE_SAME", None, 1, true);
pub(crate) static SAMPLER_ORDER: Switch = Switch::new("VICTORY_SAMPLER_ORDER", None, 1, false);
pub(crate) static THIN_BAKE: Switch = Switch::new("VICTORY_THIN_BAKE", None, 2, true);

const ALL: [&Switch; 8] =
    [&SPARE_BATCH, &FRESH_OPEN, &HEAP_SYNC_AT_SUBMIT, &ASK_HOLD_PAGES, &BURY_ASIDE, &PLANE_SAME, &SAMPLER_ORDER, &THIN_BAKE];

/// `VICTORY_SPARE_BATCH=1`.
#[inline]
pub(crate) fn spare_batch() -> bool {
    SPARE_BATCH.mode() != 0
}

/// `VICTORY_FRESH_OPEN=1`.
#[inline]
pub(crate) fn fresh_open() -> bool {
    FRESH_OPEN.mode() != 0
}

/// `VICTORY_HEAP_SYNC_AT_SUBMIT=1`.
#[inline]
pub(crate) fn heap_sync_at_submit() -> bool {
    HEAP_SYNC_AT_SUBMIT.mode() != 0
}

/// `VICTORY_ASK_HOLD_PAGES=1` (or foxhound's `VICTORY_ASK_HOLD_ALL=0`).
#[inline]
pub(crate) fn ask_hold_pages() -> bool {
    ASK_HOLD_PAGES.mode() != 0
}

/// `VICTORY_BURY_ASIDE=1`.
#[inline]
pub(crate) fn bury_aside() -> bool {
    BURY_ASIDE.mode() != 0
}

/// `VICTORY_PLANE_SAME=1`.
#[inline]
pub(crate) fn plane_same() -> bool {
    PLANE_SAME.mode() != 0
}

/// `VICTORY_SAMPLER_ORDER=1` (read once; not changed by `VICTORY_AB`).
#[inline]
pub(crate) fn sampler_order() -> bool {
    SAMPLER_ORDER.mode() != 0
}

/// `VICTORY_THIN_BAKE`: 0 off, 1 or 2.
#[inline]
pub(crate) fn thin_bake() -> u8 {
    THIN_BAKE.mode()
}

fn all_meters() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_ROUND23_METER"))
}

/// Whether the round's counters count: any of its switches set (to any value) or named in `VICTORY_AB`.
#[inline]
pub(crate) fn meter() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| ALL.iter().any(|s| s.asked()))
}

// --- counters (indices into [`C`]) -------------------------------------------------------------------------------
// VICTORY_SPARE_BATCH
pub(crate) const SB_REUSED: usize = 0;
pub(crate) const SB_NEW: usize = 1;
pub(crate) const SB_NS_END: usize = 2;
pub(crate) const SB_ALLOCS: usize = 3;
pub(crate) const SB_KEPT_BYTES: usize = 4;
// VICTORY_FRESH_OPEN
pub(crate) const FO_CLOSED_AT_ONCE: usize = 5;
pub(crate) const FO_NS_CLOSE: usize = 6;
pub(crate) const FO_LEFT_OPEN: usize = 7;
pub(crate) const FO_KEPT: usize = 8;
pub(crate) const FO_CLOSED_AFTER: usize = 9;
pub(crate) const FO_RESETS: usize = 10;
pub(crate) const FO_NS_RESETS: usize = 11;
// VICTORY_HEAP_SYNC_AT_SUBMIT: the submission's wait for the heaps' records, either way
pub(crate) const HS_WAITS: usize = 12;
pub(crate) const HS_NS: usize = 13;
// VICTORY_ASK_HOLD_PAGES
pub(crate) const AK_SUB_ALL: usize = 14;
pub(crate) const AK_SUB_PAGES: usize = 15;
pub(crate) const AK_SUB_RANGES: usize = 16;
pub(crate) const AK_SUB_WAITS: usize = 17;
pub(crate) const AK_SUB_NS: usize = 18;
pub(crate) const AK_OTHER_HOLDS: usize = 19;
pub(crate) const AK_OTHER_WAITS: usize = 20;
pub(crate) const AK_OTHER_NS: usize = 21;
// VICTORY_BURY_ASIDE: per call site (land, settle, submit): calls, objects, ns dropping on the caller
pub(crate) const BU_CALLS: usize = 22;
pub(crate) const BU_OBJECTS: usize = 25;
pub(crate) const BU_NS_CALLER: usize = 28;
pub(crate) const BU_ASIDE: usize = 31;
pub(crate) const BU_ASIDE_OBJECTS: usize = 32;
pub(crate) const BU_NS_ASIDE: usize = 33;
pub(crate) const BU_OVER: usize = 34;
// VICTORY_SAMPLER_ORDER
pub(crate) const SO_PRIMED: usize = 35;
pub(crate) const SO_ADDED: usize = 36;
pub(crate) const SO_NS_ROOTS: usize = 37;
pub(crate) const SO_PIPES: usize = 38;
pub(crate) const SO_NS_PIPES: usize = 39;
// VICTORY_THIN_BAKE
pub(crate) const TB_BINDS: usize = 40;
pub(crate) const TB_NS_WAIT: usize = 41;
pub(crate) const TB_DRAWS: usize = 42;
pub(crate) const TB_CALLS: usize = 43;
pub(crate) const TB_NS_HERE: usize = 44;
// VICTORY_PLANE_SAME (`crate::texture` counts; the fills' time on the submit thread here)
pub(crate) const PS_NS_FILL: usize = 45;
pub(crate) const PS_FILLS: usize = 46;
const N: usize = 47;

pub(crate) static C: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];

/// Adds `n` to counter `i` (with the meter on).
#[inline]
pub(crate) fn add(i: usize, n: u64) {
    C[i].fetch_add(n, Relaxed);
}

/// Adds the nanoseconds since `began` to counter `i` and one to counter `n`, if timed.
#[inline]
pub(crate) fn timed(began: Option<std::time::Instant>, ns: usize, n: usize) {
    if let Some(began) = began {
        C[ns].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
        C[n].fetch_add(1, Relaxed);
    }
}

/// An `Instant` if the meter is on.
#[inline]
pub(crate) fn clock() -> Option<std::time::Instant> {
    meter().then(std::time::Instant::now)
}

/// (`VICTORY_BURY_ASIDE`) Objects handed to the thread that drops them and not dropped yet; the most there were.
pub(crate) static BURY_WAITING: AtomicU64 = AtomicU64::new(0);
pub(crate) static BURY_MOST_SEEN: AtomicU64 = AtomicU64::new(0);

fn ratio(a: f64, b: f64) -> f64 {
    if b > 0.0 { a / b } else { 0.0 }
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
    });
    static WINDOW: std::sync::Mutex<Option<(std::time::Instant, f64, [u8; 8], bool)>> = std::sync::Mutex::new(None);
    let modes: [u8; 8] = std::array::from_fn(|i| ALL[i].mode());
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
    let c: [f64; N] = std::array::from_fn(|i| C[i].swap(0, Relaxed) as f64);
    let window = if mixed { " (A/B: a switch changed inside this window)" } else { "" };
    let now = |m: u8| if m == 0 { "off".to_string() } else { format!("ON({m})") };
    let ms = |ns: f64| ns / 1e6 / f;
    if SPARE_BATCH.asked() {
        let batches = c[SB_REUSED] + c[SB_NEW];
        tracing::info!(
            "round23 spare-batch (VICTORY_SPARE_BATCH {} now) per frame over {f:.0} frames{window}: submissions' batches {:.1} (reused {:.1}, made \
             anew {:.1}); their end on the submitting thread {:.3} ms (emptied and kept, or dropped as before); allocator blocks asked by the \
             submitting thread while a batch lived {:.0} ({:.0} a submission; diagnostics builds only); KB kept by a reused batch {:.0}",
            now(modes[0]),
            batches / f,
            c[SB_REUSED] / f,
            c[SB_NEW] / f,
            ms(c[SB_NS_END]),
            c[SB_ALLOCS] / f,
            ratio(c[SB_ALLOCS], batches),
            ratio(c[SB_KEPT_BYTES] / 1024.0, c[SB_REUSED]),
        );
    }
    if FRESH_OPEN.asked() {
        tracing::info!(
            "round23 fresh-open (VICTORY_FRESH_OPEN {} now) per frame{window}: new host lists of submitted lists CLOSED AT ONCE on the submitting \
             thread {:.1} ({:.3} ms), LEFT OPEN {:.1}; resets that found one so and skipped the allocator's and list's Reset {:.1}, closed after \
             all (submitted again without a reset, or recorded into) {:.2}; Resets that ran {:.1} ({:.3} ms, title or THIN threads)",
            now(modes[1]),
            c[FO_CLOSED_AT_ONCE] / f,
            ms(c[FO_NS_CLOSE]),
            c[FO_LEFT_OPEN] / f,
            c[FO_KEPT] / f,
            c[FO_CLOSED_AFTER] / f,
            c[FO_RESETS] / f,
            ms(c[FO_NS_RESETS]),
        );
    }
    if HEAP_SYNC_AT_SUBMIT.asked() {
        tracing::info!(
            "round23 heap-sync-at-submit (VICTORY_HEAP_SYNC_AT_SUBMIT {} now) per frame{window}: the submitting thread WAITED FOR THE HEAPS' \
             RECORDS {:.3} ms in {:.1} submissions; {}",
            now(modes[2]),
            ms(c[HS_NS]),
            c[HS_WAITS] / f,
            crate::heap_marks::line_text(f),
        );
    }
    if ASK_HOLD_PAGES.asked() {
        tracing::info!(
            "round23 ask-hold-pages (VICTORY_ASK_HOLD_PAGES {} now) per frame{window}: the submission's askings holding ALL memory {:.1}, holding \
             their pages {:.1} ({:.1} ranges each); they waited {:.1} times, {:.3} ms; other threads' askings (copies, textures, heaps) {:.0}, \
             WAITED {:.1} times, {:.3} ms",
            now(modes[3]),
            c[AK_SUB_ALL] / f,
            c[AK_SUB_PAGES] / f,
            ratio(c[AK_SUB_RANGES], c[AK_SUB_PAGES]),
            c[AK_SUB_WAITS] / f,
            ms(c[AK_SUB_NS]),
            c[AK_OTHER_HOLDS] / f,
            c[AK_OTHER_WAITS] / f,
            ms(c[AK_OTHER_NS]),
        );
    }
    if BURY_ASIDE.asked() {
        tracing::info!(
            "round23 bury-aside (VICTORY_BURY_ASIDE {} now) per frame{window}: retired objects DROPPED BY THE CALLER: landing {:.0} in {:.1} \
             ({:.3} ms), settle (mostly the submitting thread) {:.0} in {:.1} ({:.3} ms), submit (submitting thread) {:.0} in {:.1} ({:.3} ms); handed to \
             victory-bury {:.0} in {:.1} ({:.3} ms dropping there); caller dropped its own as more than the bound waited {:.2}; waiting now {}, \
             at most {}",
            now(modes[4]),
            c[BU_OBJECTS] / f,
            c[BU_CALLS] / f,
            ms(c[BU_NS_CALLER]),
            c[BU_OBJECTS + 1] / f,
            c[BU_CALLS + 1] / f,
            ms(c[BU_NS_CALLER + 1]),
            c[BU_OBJECTS + 2] / f,
            c[BU_CALLS + 2] / f,
            ms(c[BU_NS_CALLER + 2]),
            c[BU_ASIDE_OBJECTS] / f,
            c[BU_ASIDE] / f,
            ms(c[BU_NS_ASIDE]),
            c[BU_OVER] / f,
            BURY_WAITING.load(Relaxed),
            BURY_MOST_SEEN.load(Relaxed),
        );
    }
    if PLANE_SAME.asked() {
        let [uploaded, left_out, mb_left, mb_up] = crate::texture::plane_counts();
        tracing::info!(
            "round23 plane-same (VICTORY_PLANE_SAME {} now) per frame{window}: linear planes the CPU writes UPLOADED {:.1} ({:.2} MB; their \
             fills on the submitting thread {:.1}, {:.3} ms), LEFT OUT as unchanged {:.1} ({:.2} MB)",
            now(modes[5]),
            uploaded as f64 / f,
            mb_up as f64 / 1e6 / f,
            c[PS_FILLS] / f,
            ms(c[PS_NS_FILL]),
            left_out as f64 / f,
            mb_left as f64 / 1e6 / f,
        );
    }
    if SAMPLER_ORDER.asked() {
        tracing::info!(
            "round23 sampler-order (VICTORY_SAMPLER_ORDER {}) in 5 s: static samplers made from the cache's list {:.0}, added to it {:.0} \
             ({:.2} ms of root signatures); PIPELINES WITH STATIC SAMPLERS made or loaded {:.0} in {:.1} ms (pipeline threads; the driver's \
             disk cache found again makes this short from the second run on)",
            now(modes[6]),
            c[SO_PRIMED],
            c[SO_ADDED],
            c[SO_NS_ROOTS] / 1e6,
            c[SO_PIPES],
            c[SO_NS_PIPES] / 1e6,
        );
    }
    if THIN_BAKE.asked() {
        tracing::info!(
            "round23 thin-bake (VICTORY_THIN_BAKE {} now) per frame{window}: binds of a bake pipeline that turned to translating at the call \
             {:.2} (the title waited {:.3} ms for what was handed over before), calls translated at the call {:.1} ({:.3} ms), draws among them \
             {:.2}",
            now(modes[7]),
            c[TB_BINDS] / f,
            ms(c[TB_NS_WAIT]),
            c[TB_CALLS] / f,
            ms(c[TB_NS_HERE]),
            c[TB_DRAWS] / f,
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn unset_switches_are_off() {
        static S: super::Switch = super::Switch::new("VICTORY_ROUND23_NONE_SUCH", None, 2, false);
        assert_eq!(S.own_for_test(), 0);
    }
}

#[cfg(test)]
impl Switch {
    fn own_for_test(&'static self) -> u8 {
        self.own()
    }
}
