//! (Round 31, `VICTORY_TOLD_FFX=1`, default off) The title's AMD FidelityFX upscaler
//! (`amd_fidelityfx_upscaler_xbox.dll`, mapped by our loader as `victory-image-*.dll`) copies each dispatch's
//! constants with `memcpy` into its own committed upload buffer (800 KiB, the title's XMem memory above 40 bits, on
//! the old path: not watched, copied whole when a refresh takes it). Nothing told that write: the ledger hooks
//! `memcpy`/`memmove`/`memset` in the game exe's import table only.
//!
//! With the switch: the same copy stub (`super::copy_stub_words`, natively tested since round 2) at the FFX DLL's own
//! C runtime import slots (found by its export `ffxDispatch`, its import table read as the exe's is), its bounds the
//! whole address space (every copy of the DLL's is told: a few a dispatch). Each tell is noted by 64-byte line with
//! a number ([`told`]); the old path's copy over it then:
//! - never skips a refresh of a range the DLL ever told (`crate::host` `Batch::add`: the refresh-once and the
//!   refreshed-in-front skips), so a range bound again is taken whole as the old path takes this memory;
//! - is judged by the told check by when it was told: a difference told since its submission's drain is a write
//!   for a later list (the lists of a submission were recorded before its submit call, so before its drain): let
//!   off as written after the drain; looked at again and told since the check: in flight (its own bind takes it);
//!   told before the drain and still different, or never told: stale, as before.
//!
//! In a `VICTORY_AB` run the stubs stay in both phases and tell only in the ON phases.

// (The told check's queries are diagnostics only.)
#![cfg_attr(not(feature = "diagnostics"), allow(dead_code))]

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::AcqRel, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};
use std::sync::{Mutex, OnceLock};

const NAME: &str = "VICTORY_TOLD_FFX";
const LINE: usize = 64;
const PAGE: usize = 4096;

/// Whether the stubs go in (the switch, or in a `VICTORY_AB` list).
pub(crate) fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var(NAME).is_ok_and(|v| v.trim() == "1") || super::ab_bit(NAME).is_some())
}

/// Whether this phase tells (and routes the tells to the old path's copies).
#[inline]
pub(crate) fn on() -> bool {
    if !HOOKED.load(Relaxed) {
        return false;
    }
    static BIT: OnceLock<Option<u32>> = OnceLock::new();
    let Some(_bit) = *BIT.get_or_init(|| super::ab_bit(NAME)) else {
        return true;
    };
    #[cfg(feature = "diagnostics")]
    {
        crate::ab::on(_bit)
    }
    #[cfg(not(feature = "diagnostics"))]
    {
        true
    }
}

/// The tells' number: one a tell.
static GEN: AtomicU64 = AtomicU64::new(1);
/// [`GEN`] at the last submission's drain.
static AT_DRAIN: AtomicU64 = AtomicU64::new(0);
/// The told addresses' bounds (a quick no for everything else).
static LO: AtomicUsize = AtomicUsize::new(usize::MAX);
static HI: AtomicUsize = AtomicUsize::new(0);
/// (Engineer I2) The told 64 KiB blocks, as sorted runs, for the quick no inside `[LO, HI)`. `LO`..`HI` alone is one
/// span from the lowest to the highest address the DLL ever wrote: where its memory lies is decided per run by
/// allocation, and one tell below the title's buffers (`int-t2-off-s-ow`: LO 0x606d092d4, HI 0x161ed4775c0) put every
/// refresh inside it, so each `Batch::add` took `TOLD`'s lock and walked its pages (1.3 us a call, 45.7 ms a frame).
static SPAN_TABLE: SpanTable = SpanTable::new();
const BLOCK: usize = 64 << 10;
/// Runs kept, at most: past that the two nearest are joined (a superset: never a wrong no, only a slower yes).
const SPANS: usize = 256;
/// `VICTORY_TOLD_FFX_ONE_SPAN=1` (diagnostics, A/B-able): the quick no from `LO`..`HI` alone, as before.
const ONE_SPAN: &str = "VICTORY_TOLD_FFX_ONE_SPAN";

/// The told blocks as sorted, disjoint runs `[from, to)` (64 KiB-aligned byte addresses).
#[derive(Default)]
struct Spans {
    v: Vec<(usize, usize)>,
}

impl Spans {
    /// `[a, b)` told: its blocks joined to the runs. Whether the runs changed.
    fn insert(&mut self, a: usize, b: usize) -> bool {
        let a = a / BLOCK * BLOCK;
        let b = b.div_ceil(BLOCK).saturating_mul(BLOCK).max(a + 1);
        // The first run that ends at or after `a` (a run that only touches it is joined too).
        let i = self.v.partition_point(|s| s.1 < a);
        if i < self.v.len() && self.v[i].0 <= a && b <= self.v[i].1 {
            return false;
        }
        let (mut from, mut to, mut j) = (a, b, i);
        while j < self.v.len() && self.v[j].0 <= to {
            from = from.min(self.v[j].0);
            to = to.max(self.v[j].1);
            j += 1;
        }
        self.v.splice(i..j, [(from, to)]);
        while self.v.len() > SPANS {
            let k = (1..self.v.len()).min_by_key(|&k| self.v[k].0 - self.v[k - 1].1).unwrap_or(1);
            self.v[k - 1].1 = self.v[k].1;
            self.v.remove(k);
        }
        true
    }

    #[cfg(test)]
    fn meets(&self, a: usize, b: usize) -> bool {
        let i = self.v.partition_point(|s| s.0 < b);
        i > 0 && self.v[i - 1].1 > a
    }
}

/// [`Spans`] as the readers see it, without a lock: a sequence lock over fixed slots (written under `TOLD`'s lock, only
/// when a block is told for the first time).
struct SpanTable {
    seq: AtomicU64,
    n: AtomicUsize,
    from: [AtomicUsize; SPANS],
    to: [AtomicUsize; SPANS],
}

impl SpanTable {
    const fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            n: AtomicUsize::new(0),
            from: [const { AtomicUsize::new(0) }; SPANS],
            to: [const { AtomicUsize::new(0) }; SPANS],
        }
    }

    /// The writers are one at a time (under `TOLD`'s lock).
    fn publish(&self, v: &[(usize, usize)]) {
        let s = self.seq.load(Relaxed);
        self.seq.store(s + 1, Relaxed);
        std::sync::atomic::fence(Release);
        for (k, &(from, to)) in v.iter().take(SPANS).enumerate() {
            self.from[k].store(from, Relaxed);
            self.to[k].store(to, Relaxed);
        }
        self.n.store(v.len().min(SPANS), Relaxed);
        self.seq.store(s + 2, Release);
    }

    /// Whether a told block lies in `[a, b)`.
    fn meets(&self, a: usize, b: usize) -> bool {
        loop {
            let s = self.seq.load(Acquire);
            if s & 1 == 0 {
                let n = self.n.load(Relaxed).min(SPANS);
                let (mut lo, mut hi) = (0, n);
                while lo < hi {
                    let m = (lo + hi) / 2;
                    if self.from[m].load(Relaxed) < b {
                        lo = m + 1;
                    } else {
                        hi = m;
                    }
                }
                let yes = lo > 0 && self.to[lo - 1].load(Relaxed) > a;
                std::sync::atomic::fence(Acquire);
                if self.seq.load(Relaxed) == s {
                    return yes;
                }
            }
            std::hint::spin_loop();
        }
    }

    fn len(&self) -> usize {
        self.n.load(Relaxed)
    }
}

/// Whether this phase uses the old quick no (`LO`..`HI` alone): diagnostics only.
#[inline]
fn one_span() -> bool {
    #[cfg(feature = "diagnostics")]
    {
        static BIT: OnceLock<Option<u32>> = OnceLock::new();
        static ENV: OnceLock<bool> = OnceLock::new();
        if let Some(bit) = *BIT.get_or_init(|| crate::ab::bit(ONE_SPAN)) {
            return crate::ab::on(bit);
        }
        *ENV.get_or_init(|| std::env::var(ONE_SPAN).is_ok_and(|v| v.trim() == "1"))
    }
    #[cfg(not(feature = "diagnostics"))]
    {
        false
    }
}

/// `VICTORY_TOLD_FFX_FAKE=<hex address>` (diagnostics): once the DLL is hooked, one made-up tell of a line there, as if
/// the DLL's memory lay there: the way to show the old quick no's slow path on demand (`int-t2-off-s-ow` had it by
/// chance once in 143 runs).
fn fake_tell() {
    #[cfg(feature = "diagnostics")]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let Some(at) = std::env::var("VICTORY_TOLD_FFX_FAKE")
                .ok()
                .and_then(|v| usize::from_str_radix(v.trim().trim_start_matches("0x"), 16).ok())
                .filter(|&at| at != 0)
            else {
                return;
            };
            note(at, at + LINE);
            tracing::warn!(
                at = format_args!("{at:#x}"),
                "told FFX: a made-up tell (VICTORY_TOLD_FFX_FAKE, diagnostics): the told addresses now begin there, as when the DLL's memory lies low"
            );
        });
    }
}
/// The DLL's slots hooked.
static HOOKED: AtomicBool = AtomicBool::new(false);
/// The stubs, once `install` made them: the words page and each function's stub (0 `memcpy`, 1 `memmove`, 2 `memset`).
static WORDS: AtomicUsize = AtomicUsize::new(0);
static STUBS: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
static REAL_WORD: AtomicUsize = AtomicUsize::new(0);
static TRIES: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
struct Told {
    /// 64-byte line to the number of its last tell.
    lines: HashMap<usize, u64>,
    /// 4 KiB pages ever told.
    pages: HashSet<usize>,
    /// Their 64 KiB blocks, as runs (published in [`SPAN_TABLE`]).
    spans: Spans,
}

static TOLD: Mutex<Option<Told>> = Mutex::new(None);

/// Counters: tells, bytes, refresh skips refused, check lets-off (after the drain), relook in flight.
static N: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
const N_TELLS: usize = 0;
const N_BYTES: usize = 1;
const N_UNSKIPPED: usize = 2;
pub(crate) const N_AFTER_DRAIN: usize = 3;
pub(crate) const N_IN_FLIGHT: usize = 4;
const N_ZERO: usize = 5;
const N_CLASSED: usize = 6;

pub(crate) fn count(k: usize) {
    N[k].fetch_add(1, Relaxed);
}

/// (`install`) The stubs are in the page: `words` is the words page, `stubs` each function's stub, `real` the word
/// index of the first function's real address (`real + which`).
pub(super) fn stubs_ready(words: usize, stubs: [usize; 3], real: usize) {
    for (s, &v) in STUBS.iter().zip(&stubs) {
        s.store(v, Relaxed);
    }
    REAL_WORD.store(real, Relaxed);
    WORDS.store(words, Release);
}

/// The FFX DLLs: the loaded modules that hold an `ffxDispatch` export, as (base, end, the function, name). (Round 31:
/// two do, the title's small FidelityFX loader and the upscaler itself.)
fn find_modules() -> Vec<(usize, usize, usize, String)> {
    let mut found = Vec::new();
    #[repr(C)]
    struct ModuleInfo {
        base: usize,
        size: u32,
        entry: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32EnumProcessModules(process: isize, modules: *mut usize, bytes: u32, needed: *mut u32) -> i32;
        fn K32GetModuleInformation(process: isize, module: usize, info: *mut ModuleInfo, bytes: u32) -> i32;
        fn K32GetModuleBaseNameW(process: isize, module: usize, name: *mut u16, len: u32) -> u32;
        fn GetProcAddress(module: usize, name: *const u8) -> usize;
    }
    let mut modules = vec![0usize; 1024];
    let mut needed = 0u32;
    // SAFETY: plain queries of this process into buffers of ours, sized as passed.
    unsafe {
        let me = GetCurrentProcess();
        if K32EnumProcessModules(me, modules.as_mut_ptr(), (modules.len() * 8) as u32, &mut needed) == 0 {
            return found;
        }
        modules.truncate((needed as usize / 8).min(1024));
        for &m in &modules {
            let f = GetProcAddress(m, c"ffxDispatch".as_ptr().cast());
            if f == 0 {
                continue;
            }
            let mut info = ModuleInfo { base: 0, size: 0, entry: 0 };
            if K32GetModuleInformation(me, m, &mut info, size_of::<ModuleInfo>() as u32) == 0 {
                continue;
            }
            // (A module that forwards the export, the title's small loader shim: GetProcAddress follows the forward.
            // The DLL is the one that holds the function.)
            if !(info.base..info.base + info.size as usize).contains(&f) {
                continue;
            }
            let mut name = [0u16; 260];
            let n = K32GetModuleBaseNameW(me, m, name.as_mut_ptr(), name.len() as u32) as usize;
            found.push((info.base, info.base + info.size as usize, f, String::from_utf16_lossy(&name[..n.min(260)])));
        }
    }
    found
}

/// The modules hooked (by base).
static DONE: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// (Each submission's drain) The number at the drain, the DLL's slots hooked once it is loaded (looked for every 16
/// drains, 512 times at most), and the meter.
pub(super) fn at_drain() {
    AT_DRAIN.store(GEN.load(Acquire), Release);
    if !asked() {
        return;
    }
    // Looked for every 16 drains for the first 8192 (a DLL loaded later is hooked then too).
    let t = TRIES.fetch_add(1, Relaxed);
    let words = WORDS.load(Acquire);
    if words != 0 && t % 16 == 0 && t < 16 * 512 {
        hook(words);
    } else if t == 16 * 512 && !HOOKED.load(Relaxed) {
        tracing::warn!("told FFX (VICTORY_TOLD_FFX=1, round 31): the FidelityFX DLL (holding ffxDispatch) was not found: nothing hooked");
    }
    if HOOKED.load(Relaxed) {
        meter();
    }
}

fn hook(words: usize) {
    for (base, end, f, name) in find_modules() {
        if DONE.lock().unwrap_or_else(|e| e.into_inner()).contains(&base) {
            continue;
        }
        DONE.lock().unwrap_or_else(|e| e.into_inner()).push(base);
        hook_module(words, base, end, f, &name);
    }
}

fn hook_module(words: usize, base: usize, end: usize, f: usize, name: &str) {
    let (slots, how) = super::import_slots(base, end);
    let real = REAL_WORD.load(Relaxed);
    let mut done = [false; 3];
    let mut hooked = 0;
    for import in &slots {
        let stub = STUBS[import.which].load(Relaxed);
        if stub == 0 || done[import.which] {
            tracing::info!(function = super::IMPORTED[import.which], dll = %import.dll, "told FFX: a second slot of this function, left alone");
            continue;
        }
        // SAFETY: an import table slot of the DLL's (`import_slots`), bound by our loader before the DLL ran.
        let bound = unsafe { (*(import.slot as *const AtomicUsize)).load(Acquire) };
        if bound == 0 {
            continue;
        }
        // SAFETY: the stubs' words, in a read-write page of ours that is never freed; the stub reads the word at each
        // call, so it is written before the slot. A second module bound to another function of that name is left.
        let word = unsafe { &*((words + 8 * (real + import.which)) as *const AtomicUsize) };
        if let Err(other) = word.compare_exchange(0, bound, AcqRel, Acquire)
            && other != bound
        {
            tracing::warn!(function = super::IMPORTED[import.which], module = name, "told FFX: bound to another function than the stub's: left alone");
            continue;
        }
        // SAFETY: the slot named that function, and the stub ends in a jump or a call to it.
        let ok = unsafe { super::put_slot(import.slot, stub) };
        done[import.which] = ok;
        hooked += usize::from(ok);
        tracing::info!(
            function = super::IMPORTED[import.which],
            dll = %import.dll,
            slot = format_args!("+{:#x}", import.slot - base),
            bound = format_args!("{bound:#x}"),
            hooked = ok,
            "told FFX: import slot"
        );
    }
    tracing::info!(
        module = %name,
        base = format_args!("{base:#x}"),
        end = format_args!("{end:#x}"),
        ffx_dispatch = format_args!("+{:#x}", f - base),
        imports_found = slots.len(),
        hooked,
        found = how,
        "told FFX (VICTORY_TOLD_FFX=1, round 31): the FidelityFX DLL's memcpy/memmove/memset imports hooked: each copy told \
         at its write and routed to the old path's copy over it (refreshes of it never skipped; the told check judges it \
         by when it was told)"
    );
    if hooked != 0 {
        HOOKED.store(true, Release);
        fake_tell();
    }
}

/// (The stub, after the copy) The DLL wrote `[at, at + len)`.
pub(crate) fn told(at: usize, len: usize) {
    if len == 0 {
        count(N_ZERO);
        return;
    }
    if !on() {
        return;
    }
    let end = at.saturating_add(len);
    N[N_TELLS].fetch_add(1, Relaxed);
    N[N_BYTES].fetch_add(len as u64, Relaxed);
    // (Round 31b) A copy into memory of a told class (the pool, D and E, the told regions: own, wc, views) is told as the
    // title's own `memcpy` is (`told_src`), and not routed to the old path: its class has its own path, and a refresh
    // kept from being skipped there only brings ranges into the told check that its class judges on its own terms.
    if let Some(class) = told_class(at, end) {
        N[N_CLASSED].fetch_add(1, Relaxed);
        super::told_src(at, len, super::AFTER, super::wide::SRC_COPY);
        let mut s = CLASSED.lock().unwrap_or_else(|e| e.into_inner());
        if s.len() < 8 && !s.iter().any(|&(b, _)| b == at >> 16) {
            s.push((at >> 16, class));
            tracing::info!(at = format_args!("{at:#x}"), len, class, "told FFX: a copy into a told class's memory, told as the title's memcpy (the first 8 64 KiB blocks)");
        }
        return;
    }
    note(at, end);
}

/// `[at, end)` told on the old path: its number, its lines and pages, the bounds and the told blocks.
fn note(at: usize, end: usize) {
    let len = end - at;
    let g = GEN.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
    LO.fetch_min(at, Relaxed);
    HI.fetch_max(end, Relaxed);
    let mut t = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    let t = t.get_or_insert_with(Told::default);
    // (Engineer I2) The blocks before the pages: a reader that finds a block told waits for this lock, then the pages.
    if t.spans.insert(at, end) {
        SPAN_TABLE.publish(&t.spans.v);
    }
    if t.lines.len() > 1 << 18 {
        t.lines.clear();
    }
    for l in at / LINE..end.div_ceil(LINE) {
        t.lines.insert(l, g);
    }
    for p in at / PAGE..end.div_ceil(PAGE) {
        if t.pages.insert(p) && t.pages.len() <= 4 {
            tracing::info!(page = format_args!("{:#x}", p * PAGE), len, "told FFX: a first tell into this page (of the first 4 pages)");
        }
    }
}

/// (Round 31b) The told class over `[at, end)`, if any.
fn told_class(at: usize, end: usize) -> Option<&'static str> {
    if let Some(c) = super::told::region_class(at).or_else(|| super::told::region_class(end - 1)) {
        return Some(c);
    }
    if super::on() && super::exempt_any(at, end) {
        return Some("pool");
    }
    if super::wide::on() && super::wide::first_meeting(at, end).is_some() {
        return Some("D/E");
    }
    None
}

static CLASSED: Mutex<Vec<(usize, &'static str)>> = Mutex::new(Vec::new());

/// The quick no: whether a told block may lie in `[a, b)` (never a wrong no).
#[inline]
fn meets(a: usize, b: usize) -> bool {
    a < HI.load(Relaxed) && LO.load(Relaxed) < b && (one_span() || SPAN_TABLE.meets(a, b))
}

/// Whether the DLL ever told a byte of a page of `[a, b)` (this phase telling).
pub(crate) fn told_ever(a: usize, b: usize) -> bool {
    if !meets(a, b) || !on() {
        return false;
    }
    let t = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    t.as_ref().is_some_and(|t| (a / PAGE..b.div_ceil(PAGE)).any(|p| t.pages.contains(&p)))
}

/// (`Batch::add`) A refresh of `[a, b)` that a skip would leave out: not left out where the DLL told.
pub(crate) fn unskip(a: usize, b: usize) -> bool {
    let yes = told_ever(a, b);
    if yes {
        count(N_UNSKIPPED);
    }
    yes
}

/// The number of the last tell over `[a, b)`, if any line of it was told.
pub(crate) fn last(a: usize, b: usize) -> Option<u64> {
    if !meets(a, b) || !on() {
        return None;
    }
    let t = TOLD.lock().unwrap_or_else(|e| e.into_inner());
    let t = t.as_ref()?;
    (a / LINE..b.div_ceil(LINE)).filter_map(|l| t.lines.get(&l).copied()).max()
}

/// The tells' number at the last submission's drain.
pub(crate) fn drain_gen() -> u64 {
    AT_DRAIN.load(Acquire)
}

/// Whether `[a, b)` was told since the last submission's drain.
pub(crate) fn since_drain(a: usize, b: usize) -> bool {
    last(a, b).is_some_and(|g| g > AT_DRAIN.load(Acquire))
}

fn meter() {
    static SINCE: Mutex<Option<(std::time::Instant, u64, [u64; 7])>> = Mutex::new(None);
    let mut s = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let frame = crate::frame::current();
    let now: [u64; 7] = std::array::from_fn(|k| N[k].load(Relaxed));
    let (at, f0, was) = *s.get_or_insert((std::time::Instant::now(), frame, now));
    if at.elapsed().as_secs() < 5 {
        return;
    }
    *s = Some((std::time::Instant::now(), frame, now));
    let frames = frame.saturating_sub(f0).max(1) as f64;
    let d = |k: usize| now[k].saturating_sub(was[k]);
    let pages = TOLD.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |t| t.pages.len());
    tracing::info!(
        "told FFX (VICTORY_TOLD_FFX=1, round 31), last {} frames: {:.1} tells ({:.2} KiB) a frame at the FidelityFX DLL's \
         copies (into a told class's memory, told as the title's memcpy: {:.1}), {} old-path pages told in all in [{:#x}, \
         {:#x}) in {} runs of 64 KiB blocks (the quick no: {}); refreshes not skipped for it {:.1} a frame; the told \
         check: let off as told since its drain {}, looked at again and taken (in flight) {}; empty copies {}; phase {}",
        frames as u64,
        d(N_TELLS) as f64 / frames,
        d(N_BYTES) as f64 / frames / 1024.0,
        d(N_CLASSED) as f64 / frames,
        pages,
        LO.load(Relaxed),
        HI.load(Relaxed),
        SPAN_TABLE.len(),
        if one_span() { "the one span, VICTORY_TOLD_FFX_ONE_SPAN" } else { "the told blocks" },
        d(N_UNSKIPPED) as f64 / frames,
        d(N_AFTER_DRAIN),
        d(N_IN_FLIGHT),
        d(N_ZERO),
        if on() { "ON" } else { "OFF" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `int-t2-off-s-ow`'s layout: one low tell and the DLL's upload buffer far above. A range between them (the title's
    /// buffers, the in-place arena) is no told block: the quick no holds, in the runs and in the published table.
    #[test]
    fn a_low_tell_does_not_cover_everything_up_to_the_high_one() {
        let (low, high) = (0x6_06d0_92d4usize, 0x15d_e525_0000usize);
        let mut s = Spans::default();
        assert!(s.insert(low, low + 0x100));
        assert!(s.insert(high, high + 0x2_0000));
        let table = Box::new(SpanTable::new());
        table.publish(&s.v);
        for (a, len, want) in [
            (0x5_cf71_0000usize, 0x1_0000usize, false), // title buffers (copy lines of that run)
            (0xb_7184_0000, 0x320_0000, false),
            (0xff_8000_0000, 0x1000, false), // the in-place arena
            (0x6_06d0_9000, 0x1000, true),   // the low tell's page
            (0x6_06d0_0000, 8, true),        // its 64 KiB block
            (0x15d_e525_8000, 8, true),      // inside the upload buffer
            (0x15d_e526_ffff, 1, true),
            (0x15d_e527_0000, 0x1000, false), // just past it
        ] {
            assert_eq!(s.meets(a, a + len), want, "runs, {a:#x}+{len:#x}");
            assert_eq!(table.meets(a, a + len), want, "table, {a:#x}+{len:#x}");
        }
    }

    #[test]
    fn touching_blocks_join_and_a_covered_tell_changes_nothing() {
        let mut s = Spans::default();
        assert!(s.insert(0x10_0000, 0x10_0040));
        assert!(s.insert(0x11_0000, 0x11_0040));
        assert_eq!(s.v, vec![(0x10_0000, 0x12_0000)]);
        assert!(!s.insert(0x10_8000, 0x11_8000));
        assert!(s.insert(0x30_0000, 0x30_0001));
        assert!(s.insert(0x12_0000, 0x2f_ffff));
        assert_eq!(s.v, vec![(0x10_0000, 0x31_0000)]);
    }

    /// More scattered tells than slots: the nearest runs are joined, every told range still meets, the runs stay sorted
    /// and apart, and the table agrees with them everywhere it is asked.
    #[test]
    fn many_tells_coarsen_to_a_superset() {
        let mut s = Spans::default();
        let mut told = Vec::new();
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..3000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let a = (x % (1 << 41)) as usize;
            let len = 1 + (x >> 50) as usize % 0x3_0000;
            s.insert(a, a + len);
            told.push((a, a + len));
        }
        assert!(s.v.len() <= SPANS);
        assert!(s.v.windows(2).all(|w| w[0].1 < w[1].0 && w[0].0 < w[0].1));
        let table = Box::new(SpanTable::new());
        table.publish(&s.v);
        for &(a, b) in &told {
            assert!(s.meets(a, b) && table.meets(a, b), "told {a:#x}..{b:#x} lost");
        }
        for k in 0..20_000usize {
            let a = k.wrapping_mul(0x9e37_79b9_7f4a_7c15) % (1 << 42);
            assert_eq!(s.meets(a, a + 0x1000), table.meets(a, a + 0x1000), "{a:#x}");
        }
    }
}
