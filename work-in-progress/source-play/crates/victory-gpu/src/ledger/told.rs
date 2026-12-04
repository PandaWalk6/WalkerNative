//! (Round 9) Memory beside the graphics buffer whose writes could be told
//! instead of discovered (`fault-sites/streamed-memory-told-design.md`,
//! `fault-sites/re-descriptors-vertex-spec.md`): a census of the kernel's
//! askings, a verify of four classes, and mode 1 for one of them.
//!
//! - `VICTORY_ASK_CENSUS=1` (diagnostics builds): every kernel asking counted
//!   by the kind of memory it asks about, with the 4 KiB pages it found and,
//!   in the registered kinds, who wrote them where that is known.
//! - `VICTORY_TOLD_OWN=verify` (`1` is not built: it runs as verify): our own
//!   write-watched memory, the lists' upload arenas, the by-address directory
//!   and the by-address arenas (`crate::upload::reserve`'s callers).
//! - `VICTORY_TOLD_WC=verify`: the title's write-combined GPU arena
//!   (`victory-hle`'s `wc_arena::map`).
//! - `VICTORY_TOLD_VIEWS=verify`: the streaming CPU and GPU views (the title's
//!   globals at +0x9e1dac0, +0x9e1dac8, +0x9e1dad0, as `lockhook` reads them);
//!   the faults on the CPU view's alias guards by the kind of store and by
//!   whether the 4 KiB page lies in a copy's span.
//! - `VICTORY_TOLD_DESCRIPTORS=verify|1` (`1` needs `VICTORY_LEDGER=1`; in
//!   diagnostics builds `VICTORY_AB` may name it): regions A and B of the
//!   placed shader-visible view heap, `[placement, the pool's base)` from
//!   `descriptor::create_heap` and the pool. Every write there that counts is
//!   ours (`record`, `copy_simple`), mirrored when it is made. With `1` they
//!   are neither guarded nor asked nor noted (exempt memory, while the pool's
//!   mode is `1` and no host copy lies over them), and a net looks at a slice
//!   of their slots every second.
//!
//! Verify changes nothing the old path does. What is told is marked per part
//! (4 KiB; 64 KiB in the views and the descriptors): the drain that will
//! publish it. A part the kernel (or the guards) finds written is covered when
//! a tell came since the part was last looked at; one told before that but
//! within `hold()` drains is a late fill; anything else is a miss. The first
//! look at a part after it was registered is not judged.
//!
//! - (Round 15) `VICTORY_TOLD_VIEWS=1` (needs `VICTORY_LEDGER=1`, H-V1, the Bink flush and the three
//!   instance-record store stubs; A/B-able by name and by the umbrella): the views are journal-fed, as own
//!   and wc in `1`: neither guarded nor asked; their tells are noted at each drain; a rolling digest net over
//!   their physical slots counts and tells what nobody told.
//!
//! Producers: every write of ours (`ledger::ours`, the `pagekinds::ours`
//! chokepoint), the zeroing and the hand-out of each upload block, the
//! descriptor records and copies, and (with the wc or views verify) three
//! entry hooks of the title's: the Bink plane flush 0x14532f140, the buffer
//! unlock 0x144e8abe0 and the half-float fill 0x145384fe0.

use super::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU8};

// (Round 15) The told views' store stubs (machine code), shared with their native test.
include!("retstub.rs");

pub(crate) const OWN_UPLOAD: u8 = 0;
pub(crate) const OWN_DIRECTORY: u8 = 1;
pub(crate) const OWN_ARENA: u8 = 2;
pub(crate) const WC_ARENA: u8 = 3;
const VIEW_CPU: u8 = 4;
const VIEW_GPU: u8 = 5;
const DESC_AB: u8 = 6;
/// Kinds of region, and "other private" (asked, not registered).
const SUBS: [&str; 8] = [
    "upload arenas",
    "by-address directory",
    "by-address arena",
    "write-combined GPU arena",
    "CPU view",
    "GPU view",
    "descriptor regions A and B",
    "other private",
];
const OTHER: usize = 7;
const CLASS_OF: [usize; 7] = [0, 0, 0, 1, 2, 2, 3];
const NCLASS: usize = 4;
const CLASSES: [&str; NCLASS] = ["own", "wc", "views", "descriptors"];
const VIEWS_C: usize = 2;
const DESC_C: usize = 3;

/// Who told a part.
pub(crate) const SRC_OURS: u8 = 1;
pub(crate) const SRC_HANDOUT: u8 = 2;
pub(super) const SRC_HOOK: u8 = 3;
/// (Round 13, review 18) A hooked writer told at its entry, before its bytes (the half-float fill): held one
/// drain more, as ours are. (Round 32) Also `cachedw`'s entry hooks.
pub(super) const SRC_HOOK_BEFORE: u8 = 4;
/// (Round 13, `VICTORY_TOLD_OWN`) An upload block of a list at its submission: the title is done with it. Told
/// after its bytes, once; judged as a block handed out.
pub(crate) const SRC_SUBMITTED: u8 = 5;
/// (Round 17b) A hooked title writer told after its bytes, exactly (the palette filler's memcpys): in wc `2`
/// noted from the tell, as `1` notes, not asked of the kernel.
pub(crate) const SRC_EXACT: u8 = 6;

struct AskedT {
    classes: [u8; NCLASS],
    census: bool,
    /// (Round 13, `VICTORY_TOLD_WC=2`) wc is journal-fed by the kernel, asked only about the blocks told since the
    /// drain before (and the net), not by noting its tells.
    wc_ask: bool,
    /// (Round 26) `VICTORY_TOLD_WC=3` (ON: no kernel asking of wc but by the net, the sweep and the retained set's
    /// readers) or `VICTORY_TOLD_WC3=verify` with `2` (VERIFY: mode 2 runs, mode 3's notes are judged against its
    /// askings' finds). OFF otherwise.
    wc3: u8,
}

fn switch(name: &str, one: bool) -> u8 {
    // (Round 14) Through the umbrella (`VICTORY_NATIVE_UPLOADS`), which a switch's own variable overrides.
    match super::switch_env(name).as_deref().map(str::trim) {
        Some("verify") => VERIFY,
        Some("1") if one => ON,
        Some("1") => {
            tracing::warn!(name, "told: mode 1 is not built for this class: running as verify");
            VERIFY
        }
        _ => OFF,
    }
}

fn asked_t() -> &'static AskedT {
    static ASKED: OnceLock<AskedT> = OnceLock::new();
    ASKED.get_or_init(|| {
        let pool = super::asked();
        let pool_one = pool.mode == ON || pool.ab.is_some();
        let mut desc = switch("VICTORY_TOLD_DESCRIPTORS", true);
        if super::ab_bit("VICTORY_TOLD_DESCRIPTORS").is_some() {
            desc = ON;
        }
        if desc == ON && !pool_one {
            tracing::warn!("told: VICTORY_TOLD_DESCRIPTORS=1 needs VICTORY_LEDGER=1: running as verify");
            desc = VERIFY;
        }
        // (Round 10) Own and wc: `1` is the journal-fed mode, which needs the pool's `1` as well.
        let fed = |name: &str| {
            let mut v = switch(name, true);
            if super::ab_bit(name).is_some() {
                v = ON;
            }
            if v == ON && !pool_one {
                tracing::warn!(name, "told: mode 1 needs VICTORY_LEDGER=1: running as verify");
                v = VERIFY;
            }
            v
        };
        // (Round 13) `VICTORY_TOLD_WC=2`: as `1`, with the kernel asked about the told blocks instead of their tells noted.
        // (Round 14) Named in `VICTORY_AB` (or by the umbrella's bit) with no `1` asked for, it is the best mode, `2`.
        let wc_env = super::switch_env("VICTORY_TOLD_WC").map(|v| v.trim().to_string());
        // (Round 26) `3` is mode 2's machinery (the tells' blocks, the lock windows, the retained set, the net, the
        // sweep) with its drains' and readers' askings replaced by notes (see `feed`).
        let wc3_asked = wc_env.as_deref() == Some("3");
        let wc_ask = wc_env.as_deref() == Some("2") || wc3_asked || super::ab_bit("VICTORY_TOLD_WC").is_some() && wc_env.as_deref() != Some("1");
        let mut wc = if wc_ask { ON } else { fed("VICTORY_TOLD_WC") };
        let wc_ask = if wc_ask && !pool_one {
            tracing::warn!("told: VICTORY_TOLD_WC=2 needs VICTORY_LEDGER=1: running as verify");
            wc = VERIFY;
            false
        } else {
            wc_ask
        };
        // (Round 15) `VICTORY_TOLD_VIEWS=1` is built: journal-fed, as own and wc (named in `VICTORY_AB`, or by the
        // umbrella's bit, it is `1` in its phases).
        let views = fed("VICTORY_TOLD_VIEWS");
        let classes = [fed("VICTORY_TOLD_OWN"), wc, views, desc];
        #[cfg(feature = "diagnostics")]
        let census = std::env::var_os("VICTORY_ASK_CENSUS").is_some_and(|v| v == "1");
        #[cfg(not(feature = "diagnostics"))]
        let census = false;
        let wc3 = if !wc_ask {
            OFF
        } else if wc3_asked {
            ON
        } else if std::env::var("VICTORY_TOLD_WC3").is_ok_and(|v| v.trim() == "verify") {
            VERIFY
        } else {
            OFF
        };
        AskedT { classes, census, wc_ask, wc3 }
    })
}

/// Whether anything here is on (a load once it is known).
#[inline]
pub(crate) fn any() -> bool {
    static ANY: AtomicU8 = AtomicU8::new(2);
    match ANY.load(Relaxed) {
        0 => false,
        1 => true,
        _ => {
            let a = asked_t();
            let on = a.census || a.classes.iter().any(|&c| c != OFF) || view_slots() != OFF;
            ANY.store(u8::from(on), Relaxed);
            on
        }
    }
}

/// Whether a class's checks run (verify, or the descriptors' mode 1).
fn checking(class: usize) -> bool {
    asked_t().classes[class] != OFF
}

// ---- Regions: registered once each, before the count; per part, the drain
// that publishes its last tell, who told it, the drain it was last looked at;
// in the views and the descriptors, the last title fault in it since.

struct Region {
    start: usize,
    end: usize,
    sub: u8,
    shift: u32,
    told: Box<[AtomicU32]>,
    src: Box<[AtomicU8]>,
    checked: Box<[AtomicU32]>,
    fault: Box<[AtomicU64]>,
}

const MOST_T: usize = 64;
static REGIONS: [OnceLock<Region>; MOST_T] = [const { OnceLock::new() }; MOST_T];
static N_T: AtomicUsize = AtomicUsize::new(0);
static REGISTER_T: Mutex<()> = Mutex::new(());

#[inline]
fn region(at: usize) -> Option<&'static Region> {
    (0..N_T.load(Acquire)).filter_map(|i| REGIONS[i].get()).find(|r| (r.start..r.end).contains(&at))
}

/// (Round 34, `VICTORY_TOLD_CHECK_HOT=1`) The lock windows live now (records locked and not unlocked): (ptr, end).
#[cfg(feature = "diagnostics")]
pub(super) fn wc_windows_now() -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for s in LOCKS.iter() {
        let rec = s[0].load(Acquire);
        if rec <= 1 {
            continue;
        }
        let (mut ptr, mut bytes) = (s[3].load(Relaxed), s[4].load(Relaxed));
        if ptr == 0 || bytes == 0 {
            match read_record(rec) {
                Some(r) => (ptr, bytes) = r,
                None => continue,
            }
        }
        out.push((ptr, ptr + bytes));
    }
    out
}

/// (Round 34, `VICTORY_TOLD_CHECK_HOT=1`) The parts of `[a, b)` in the wc class that the told check compares whole at
/// every submission: told since the last drain, in a lock window open at it, or in one of `live` (live now). Round
/// 33's headless guard lived there: bytes the title wrote after the drain that only the readers' askings delivered.
/// Merged, in order; empty outside wc.
#[cfg(feature = "diagnostics")]
pub(super) fn wc_hot(a: usize, b: usize, live: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let Some(r) = region(a) else { return out };
    if CLASSES.get(CLASS_OF[r.sub as usize]) != Some(&"wc") {
        return out;
    }
    let now = TOLD_NO.load(Relaxed) as u32;
    let b = b.min(r.end);
    let g = 1usize << r.shift;
    let mut p = (a / g * g).max(r.start);
    while p < b {
        let told = r.told[(p - r.start) >> r.shift].load(Relaxed);
        let (x, y) = (p.max(a), (p + g).min(b));
        if told > now || open_block(p / BLOCK) || live.iter().any(|&(u, v)| u < y && x < v) {
            match out.last_mut() {
                Some(l) if l.1 >= x => l.1 = y,
                _ => out.push((x, y)),
            }
        }
        p += g;
    }
    out
}

/// (Round 31, `VICTORY_TOLD_FFX`) The told class whose region holds `at` ("own", "wc", "views"), fed or not.
pub(super) fn region_class(at: usize) -> Option<&'static str> {
    let class = CLASS_OF[region(at)?.sub as usize];
    (class < 3).then(|| CLASSES[class])
}

fn region_of_sub(sub: u8) -> Option<&'static Region> {
    (0..N_T.load(Acquire)).filter_map(|i| REGIONS[i].get()).find(|r| r.sub == sub)
}

/// The other streaming view of a view's region: the CPU and GPU views show the
/// same pages at the same offsets (both `VIEW_LEN` long). A write through one
/// is taken again through the other (the alias guards), so tells and faults
/// count at both.
#[inline]
fn partner(r: &Region) -> Option<&'static Region> {
    match r.sub {
        VIEW_CPU => region_of_sub(VIEW_GPU),
        VIEW_GPU => region_of_sub(VIEW_CPU),
        _ => None,
    }
}

/// `[start, start + len)` is memory of kind `sub` ([`OWN_UPLOAD`] and the others).
pub(crate) fn register(sub: u8, start: usize, len: usize) {
    if !any() || len == 0 || sub as usize >= CLASS_OF.len() {
        return;
    }
    let class = CLASS_OF[sub as usize];
    if !asked_t().census && !checking(class) {
        return;
    }
    let _one = REGISTER_T.lock().unwrap_or_else(|e| e.into_inner());
    let n = N_T.load(Acquire);
    let end = start.saturating_add(len);
    if n >= MOST_T || (0..n).filter_map(|i| REGIONS[i].get()).any(|r| r.start < end && start < r.end) {
        return;
    }
    let guarded = class == VIEWS_C || class == DESC_C;
    let shift = if guarded { 16 } else { 12 };
    let parts = len.div_ceil(1 << shift);
    let zeros32 = || -> Box<[AtomicU32]> { (0..parts).map(|_| AtomicU32::new(0)).collect() };
    let region = Region {
        start,
        end,
        sub,
        shift,
        told: zeros32(),
        src: (0..parts).map(|_| AtomicU8::new(0)).collect(),
        checked: zeros32(),
        fault: if guarded { (0..parts).map(|_| AtomicU64::new(0)).collect() } else { Box::new([]) },
    };
    if sub == WC_ARENA {
        let blocks = end.div_ceil(BLOCK) - start / BLOCK;
        let words = || -> Box<[AtomicU64]> { (0..blocks.div_ceil(64)).map(|_| AtomicU64::new(0)).collect() };
        let _ = WC_BITS.set((start / BLOCK, blocks, words(), words()));
        let _ = RETAINED.set(words());
        // (Round 18) The blocks of the lock windows open at the last drain.
        let _ = OPEN.set(words());
    }
    if REGIONS[n].set(region).is_ok() {
        N_T.store(n + 1, Release);
        sort_regions(n + 1);
        fed_changed();
        tracing::info!(what = SUBS[sub as usize], start = format_args!("{start:#x}"), end = format_args!("{end:#x}"), "told: region (VICTORY_TOLD_*, VICTORY_ASK_CENSUS)");
    }
}

/// (Round 15) The regions by start, each with its partner's index (`u16::MAX`: none): [`tell`] finds the regions
/// a range meets by a binary search. Round 14 walked every region at every tell, and looked a view's partner up by
/// another walk. Published whole; the tables it replaces are left (64 at most, a few hundred bytes each).
static SORTED: std::sync::atomic::AtomicPtr<Vec<(usize, usize, u16, u16)>> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

fn sort_regions(n: usize) {
    let mut v: Vec<(usize, usize, u16, u16)> = (0..n)
        .filter_map(|i| REGIONS[i].get().map(|r| (i, r)))
        .map(|(i, r)| {
            let twin = match r.sub {
                VIEW_CPU => Some(VIEW_GPU),
                VIEW_GPU => Some(VIEW_CPU),
                _ => None,
            };
            let partner = twin.and_then(|t| (0..n).find(|&k| REGIONS[k].get().is_some_and(|o| o.sub == t))).map_or(u16::MAX, |k| k as u16);
            (r.start, r.end, i as u16, partner)
        })
        .collect();
    v.sort_unstable();
    // A view registered before its twin gets the twin's index now.
    SORTED.store(Box::into_raw(Box::new(v)), Release);
}

/// (Each drain, until done) The streaming views, from the title's globals.
fn register_views() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Relaxed) || !checking(VIEWS_C) {
        return;
    }
    let image = crate::loadmeter::title_range().0;
    if image == 0 {
        return;
    }
    // SAFETY: the title's .data, mapped while it runs (the same reads as `lockhook`'s).
    let read = |rva: usize| unsafe { ((image + rva) as *const u64).read_unaligned() } as usize;
    let (cpu, len, gpu) = (read(0x09e1_dac0), read(0x09e1_dac8), read(0x09e1_dad0));
    if cpu == 0 || gpu == 0 || len == 0 || len > 64 << 30 {
        return;
    }
    DONE.store(true, Relaxed);
    register(VIEW_CPU, cpu, len);
    register(VIEW_GPU, gpu, len);
    tracing::info!(result = protect_4k_test(), "told: 4 KiB protection on a section view (a scratch view of our own)");
}

/// Whether `VirtualProtect` changes 4 KiB of a mapped section view on its own:
/// a 256 KiB page-file section of our own, mapped, its second 4 KiB made
/// read-only, the view's regions asked, then unmapped and closed.
fn protect_4k_test() -> &'static str {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_WRITE, MEMORY_BASIC_INFORMATION, MapViewOfFile, PAGE_READONLY, PAGE_READWRITE, UnmapViewOfFile, VirtualProtect,
        VirtualQuery,
    };
    const LEN: usize = 256 << 10;
    // SAFETY: a fresh section and view of our own, released before the return; nothing else sees them.
    unsafe {
        let section = CreateFileMappingW(INVALID_HANDLE_VALUE, std::ptr::null(), PAGE_READWRITE, 0, LEN as u32, std::ptr::null());
        if section.is_null() {
            return "no section could be made";
        }
        let view = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, LEN);
        let at = view.Value as usize;
        let answer = if at == 0 {
            "no view could be mapped"
        } else {
            let mut old = 0u32;
            let changed = VirtualProtect((at + 4096) as *const _, 4096, PAGE_READONLY, &mut old) != 0;
            let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            let asked = VirtualQuery((at + 4096) as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) != 0;
            let result = if !changed {
                "refused: VirtualProtect failed on 4 KiB of the view"
            } else if asked && info.Protect == PAGE_READONLY && info.RegionSize == 4096 && info.BaseAddress as usize == at + 4096 {
                "works: one 4 KiB page of the view changed alone"
            } else {
                "unclear: the view's regions did not split at 4 KiB"
            };
            UnmapViewOfFile(view);
            result
        };
        CloseHandle(section);
        answer
    }
}

// ---- (Descriptors) Regions A and B, from the heap and the pool.

static HEAP: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// (`1`) The exempt range, on 64 KiB lines, while on (0, 0: not exempt).
static DESC_EXEMPT: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static DESC_ON: AtomicBool = AtomicBool::new(false);

/// (`descriptor::create_heap`) The placed shader-visible view heap is `[start, start + len)`:
/// A, B and the pool C after them.
pub(crate) fn heap(start: usize, len: usize) {
    if any() && checking(DESC_C) && HEAP[1].load(Relaxed) == 0 {
        HEAP[0].store(start, Relaxed);
        HEAP[1].store(start + len, Release);
    }
}

/// (Each drain, until done) A and B: `[the heap, the pool's base)`.
fn register_descriptors() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Relaxed) || !checking(DESC_C) {
        return;
    }
    let (start, end) = (HEAP[0].load(Relaxed), HEAP[1].load(Acquire));
    let Some((base, _, _, _)) = crate::pooltable::pool() else {
        return;
    };
    if end == 0 {
        return;
    }
    DONE.store(true, Relaxed);
    if !(start < base && base < end) {
        tracing::warn!(heap = format_args!("{start:#x}..{end:#x}"), pool = format_args!("{base:#x}"), "told: the pool does not lie inside the placed view heap: no regions A and B");
        return;
    }
    register(DESC_AB, start, base - start);
    let (a, b) = (start.next_multiple_of(BLOCK), base / BLOCK * BLOCK);
    if a < b {
        DESC_EXEMPT[0].store(a, Relaxed);
        DESC_EXEMPT[1].store(b, Relaxed);
    }
}

/// (`1`) The exempt range of A and B while it is exempt.
#[inline]
fn exempt_now() -> Option<(usize, usize)> {
    DESC_ON.load(Relaxed).then(|| (DESC_EXEMPT[0].load(Relaxed), DESC_EXEMPT[1].load(Relaxed)))
}

#[inline]
pub(crate) fn exempt_meets(from: usize, to: usize) -> bool {
    exempt_now().is_some_and(|(a, b)| a < to && from < b)
}

#[inline]
pub(crate) fn exempt_block(block: usize) -> bool {
    exempt_now().is_some_and(|(a, b)| (a..b).contains(&block.wrapping_mul(BLOCK)))
}

#[inline]
pub(crate) fn exempt_contains(at: usize) -> bool {
    exempt_now().is_some_and(|(a, b)| (a..b).contains(&at))
}

/// The exempt range if it meets `[start, end)`.
#[inline]
pub(crate) fn first_meeting(start: usize, end: usize) -> Option<(usize, usize)> {
    exempt_now().filter(|&(a, b)| a < end && start < b)
}

/// Whether a host copy lies over A and B: then they stay tracked.
fn copy_over(a: usize, b: usize) -> Option<(u64, u64)> {
    crate::shadow::spans().into_iter().map(|(s, l, _)| (s, l)).find(|&(s, l)| (s as usize) < b && a < (s + l) as usize)
}

/// (`1`, at each drain, after the pool's mode) A and B are exempt while the
/// pool's mode is `1`, the phase asks for it and no host copy lies over them
/// (a copy would take nothing there: the journal has nothing of exempt memory).
/// Turning on gives their guards back; turning off leaves them unguarded and
/// not clean, so the next asking finds them written and `sync_heaps` looks at
/// their slots once.
pub(super) fn decide(pool_on: bool) {
    decide_fed(pool_on);
    if asked_t().classes[DESC_C] != ON {
        return;
    }
    let (a, b) = (DESC_EXEMPT[0].load(Relaxed), DESC_EXEMPT[1].load(Relaxed));
    let phase = super::ab_pick("VICTORY_TOLD_DESCRIPTORS").unwrap_or(true);
    let mut want = pool_on && a < b && phase;
    let was = DESC_ON.load(Relaxed);
    // (Round 13, review 7) Not only when turning on: a copy made over them since would take nothing there
    // (nothing of exempt memory is guarded or noted). When turning on, and every 64th drain while on (the list of
    // copies is long); a copy's refresh that meets them turns them back at once (`desc_copy_met`), which is what
    // keeps it exact in between.
    static LOOKS: AtomicU64 = AtomicU64::new(0);
    let look = !was || LOOKS.fetch_add(1, Relaxed) % 64 == 0;
    if want && look && let Some((s, l)) = copy_over(a, b) {
        static TOLD_ONCE: AtomicBool = AtomicBool::new(false);
        if !TOLD_ONCE.swap(true, Relaxed) {
            tracing::warn!(copy = format_args!("{s:#x}+{l:#x}"), "told: a host copy lies over descriptor regions A and B: they stay tracked");
        }
        want = false;
    }
    if want && !was {
        DESC_ON.store(true, SeqCst);
        crate::watch::exempt_opened(a, b);
        tracing::info!(start = format_args!("{a:#x}"), end = format_args!("{b:#x}"), "told: descriptor regions A and B exempt (VICTORY_TOLD_DESCRIPTORS=1)");
    } else if !want && was {
        DESC_ON.store(false, SeqCst);
        tracing::info!("told: descriptor regions A and B tracked again (VICTORY_TOLD_DESCRIPTORS=1)");
    }
}

/// (Round 13, review 7; `Shadow::update_exact`) A copy's refresh met exempt A and B: a copy lies over them,
/// so they are tracked again now, before it takes them (unguarded and not clean, the asking finds them
/// written), not at the next drain.
pub(crate) fn desc_copy_met() {
    if DESC_ON.swap(false, SeqCst) {
        tracing::info!("told: descriptor regions A and B tracked again: a copy's refresh met them (VICTORY_TOLD_DESCRIPTORS=1)");
    }
}

/// The 1 Hz net over A and B: the next 1 MiB of their 32-byte slots, each
/// slot's first dword one of ours (a record's tag), zero (never written) or a
/// free link (a slot index, or -1). Anything else is a write of another's.
fn net() {
    const VIEW_TAG: u32 = u32::from_le_bytes(*b"vVIE");
    const SLICE: usize = 1 << 20;
    static AT: AtomicUsize = AtomicUsize::new(0);
    let Some(r) = region_of_sub(DESC_AB) else {
        return;
    };
    let len = r.end - r.start;
    let from = AT.load(Relaxed) % len.max(1) / 32 * 32;
    let to = (from + SLICE).min(len);
    AT.store(if to >= len { 0 } else { to }, Relaxed);
    let slots = (len / 32) as u32;
    let (mut ours, mut zero, mut links, mut other) = (0u64, 0u64, 0u64, 0u64);
    let mut sample: Option<(usize, [u32; 3])> = None;
    for at in (r.start + from..r.start + to).step_by(32) {
        // SAFETY: the title's heap memory, mapped while the heap lives; read only.
        let first = unsafe { (at as *const [u32; 3]).read_volatile() };
        match first[0] {
            VIEW_TAG => ours += 1,
            0 => zero += 1,
            v if v < slots || v == u32::MAX => links += 1,
            _ => {
                other += 1;
                sample.get_or_insert((at, first));
            }
        }
    }
    let n = &NET;
    n[0].fetch_add(ours, Relaxed);
    n[1].fetch_add(zero, Relaxed);
    n[2].fetch_add(links, Relaxed);
    n[3].fetch_add(other, Relaxed);
    n[4].fetch_add((to - from) as u64, Relaxed);
    NATIVE_FED[4].fetch_add((to - from) as u64, Relaxed);
    if let Some((at, w)) = sample {
        tracing::warn!(at = format_args!("{at:#x}"), words = format_args!("{:08x} {:08x} {:08x}", w[0], w[1], w[2]), "told: a descriptor slot in A or B that no record of ours explains");
    }
}

static NET: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

// ---- Producers.

/// (Round 15) One tell in this many is timed (scaled back up in the self-check): round 14 read the clock twice at
/// every tell, on every telling thread.
const TELL_SAMPLE: u64 = 64;
/// (Round 15) Tells by who told (ours, the title's hooked writers, blocks handed out or submitted) and the sampled
/// ns of each, since the self-check line: which producers the tells' time is.
static TELL_BY: [[AtomicU64; 2]; 3] = [const { [const { AtomicU64::new(0) }; 2] }; 3];
thread_local! {
    /// (Round 15, `ledger::noted_by_caller`) This thread's tells of ours are noted by their caller (a landing beside
    /// the guards): the told views' feed leaves them out.
    pub(super) static NOTED_BY_CALLER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// (Round 15) The thread's tells since its last sample, and its counts of told ranges and bytes per class
    /// not yet added into `NT` (added every `TELL_SAMPLE` tells: the shared counters' cache lines moved between
    /// the telling threads at every tell).
    static TELL_LOCAL: std::cell::Cell<(u64, [(u32, u64); NCLASS])> = const { std::cell::Cell::new((0, [(0, 0); NCLASS])) };
}

#[inline]
fn tell_group(src: u8) -> usize {
    match src {
        SRC_OURS => 0,
        SRC_HOOK | SRC_HOOK_BEFORE | SRC_EXACT => 1,
        _ => 2,
    }
}

/// `[at, at + len)` was (or is being) written by `src`.
#[inline]
pub(crate) fn tell(at: usize, len: usize, src: u8) {
    // (Round 28B, `VICTORY_WC_TEXTURE_TELLS`) Textures in the wc arena are told of every tell there (with
    // `VICTORY_WC_INPLACE=1` the arena is no told region: this is all that is left of the class's tells).
    crate::wcinplace::told(at, len, usize::from(src == SRC_OURS));
    // (Engineer T, `VICTORY_TEX_TOLD`) And textures anywhere (ours come through `pagekinds::ours`).
    match src {
        SRC_OURS => {}
        SRC_HANDOUT | SRC_HOOK_BEFORE => crate::textold::told(at, len, crate::textold::S_BEFORE),
        _ => crate::textold::told(at, len, crate::textold::S_HOOK),
    }
    // (Round 28A, `VICTORY_TOLD_CACHED`) The title's hooked writers' tells that land in its cached GPU memory (the
    // buffer unlock's lock ranges: 0x140c169f0's lock, memcpy, unlock of buffers there), as `ledger::told_src`'s: ours
    // come through `ledger::ours`.
    if src != SRC_OURS && len != 0 {
        let hold = match src {
            SRC_HANDOUT => (super::hold().min(64) - 1) as u8,
            SRC_HOOK_BEFORE => 1,
            _ => 0,
        };
        super::wide::cached_hooked(at, len, hold);
    }
    let table = SORTED.load(Acquire);
    if table.is_null() || len == 0 {
        return;
    }
    // SAFETY: a table published whole by `sort_regions` and never freed.
    let table = unsafe { &*table };
    let end = at.saturating_add(len);
    let first = table.partition_point(|e| e.1 <= at);
    if first == table.len() || table[first].0 >= end {
        return;
    }
    let (n, mut local) = TELL_LOCAL.with(std::cell::Cell::get);
    let sampled = n % TELL_SAMPLE == 0;
    let began = sampled.then(std::time::Instant::now);
    let next = (TOLD_NO.load(Relaxed) + 1) as u32;
    for e in &table[first..] {
        if e.0 >= end {
            break;
        }
        let Some(r) = REGIONS[e.2 as usize].get() else {
            continue;
        };
        let (a, b) = (at.max(r.start), end.min(r.end));
        let other = if e.3 == u16::MAX { None } else { REGIONS[e.3 as usize].get() };
        // (Round 14) A part told again in the same drain by the same source is not written again (the cache line
        // stays shared between the telling threads).
        let set = |t: &AtomicU32, w: &AtomicU8| {
            if t.load(Relaxed) != next || w.load(Relaxed) != src {
                t.store(next, Relaxed);
                w.store(src, Relaxed);
            }
        };
        for p in (a - r.start) >> r.shift..=(b - 1 - r.start) >> r.shift {
            set(&r.told[p], &r.src[p]);
            if let Some(o) = other.filter(|o| p < o.told.len()) {
                set(&o.told[p], &o.src[p]);
            }
        }
        let class = CLASS_OF[r.sub as usize];
        local[class].0 += 1;
        local[class].1 += (b - a) as u64;
        // (Round 14, `VICTORY_TOLD_WC=2`) wc's tells coalesce in a bitmap of its blocks, no lock and no list: the
        // drain takes the bits.
        // (Round 17b) An exact tell after its bytes goes to the list below and is noted, not asked.
        // (Round 26) Mode 3: no bits (nothing is asked of the kernel for them); every tell goes to the list below and is
        // noted, exactly, by the drain; ours are noted at once too, if the journal is free. The verify keeps its own
        // list of the exact ranges, beside mode 2's bits.
        if class == 1 && FED_ON[1].load(Relaxed) && asked_t().wc3 != OFF {
            if wc3_on() {
                if src == SRC_OURS {
                    W3[if crate::watch::note_told_try(a, b - a) { W3_OURS_NOW } else { W3_OURS_LATER }].fetch_add((b - a).div_ceil(4096) as u64, Relaxed);
                }
            } else if asked_t().wc3 == VERIFY {
                V3_LIST.lock().unwrap_or_else(|e| e.into_inner()).push((a, b, src));
            }
        }
        // (Round 33, `VICTORY_TOLD_WC2_NOTE=1`) Ours and small hooked tells: to the list, noted by their range.
        let noted2 = class == 1 && src != SRC_EXACT && FED_ON[1].load(Relaxed) && asked_t().wc_ask && !wc3_on() && wc2_noted(src, len);
        if noted2 {
            WC2_N[0].fetch_add(1, Relaxed);
            WC2_N[1].fetch_add((b - a) as u64, Relaxed);
            if src == SRC_OURS {
                WC2_N[2].fetch_add(1, Relaxed);
            }
        }
        if !noted2 && class == 1 && src != SRC_EXACT && FED_ON[1].load(Relaxed) && asked_t().wc_ask && !wc3_on() && wc_bits_set(a, b, src == SRC_OURS || src == SRC_HOOK_BEFORE) {
            continue;
        }
        // (Round 10) Into the journal at the next drain, while the class is journal-fed. (Round 15) The views too,
        // at both of their addresses: the copies ask about the GPU view's, the title writes the CPU view's.
        if class < 3 && FED_ON[class].load(Relaxed) && !(class == VIEWS_C && NOTED_BY_CALLER.with(std::cell::Cell::get)) {
            let mut list = FED_LIST.lock().unwrap_or_else(|e| e.into_inner());
            list.push((a, b, src, class as u8));
            if let Some(o) = other {
                list.push((o.start + (a - r.start), o.start + (b - r.start), src, class as u8));
            }
        }
    }
    if n % TELL_SAMPLE == TELL_SAMPLE - 1 {
        let m = mode();
        for (c, v) in local.iter_mut().enumerate() {
            if v.0 != 0 {
                NT[m][c][T_TOLD].fetch_add(u64::from(v.0), Relaxed);
                NT[m][c][T_TOLD_BYTES].fetch_add(v.1, Relaxed);
                *v = (0, 0);
            }
        }
    }
    TELL_LOCAL.with(|l| l.set((n.wrapping_add(1), local)));
    if let Some(t) = began {
        let ns = t.elapsed().as_nanos() as u64 * TELL_SAMPLE;
        SELF_NS[3].fetch_add(ns, Relaxed);
        let g = &TELL_BY[tell_group(src)];
        g[0].fetch_add(TELL_SAMPLE, Relaxed);
        g[1].fetch_add(ns, Relaxed);
    }
}

#[inline]
fn read<T: Copy>(at: usize) -> T {
    // SAFETY: the caller's address lies in a live object of the title's, as its own code reads it.
    unsafe { (at as *const T).read_unaligned() }
}

/// (The Bink plane flush's entry, 0x14532f140) `m` is the movie: while it
/// plays, the set of planes it is about to write back was decoded whole.
extern "system" fn bink_told(m: usize, _: usize, _: usize, _: usize) {
    let _ = std::panic::catch_unwind(|| {
        if m == 0 || read::<u8>(m + 0x198) != 0 || read::<u8>(m + 0x1c4) != 9 {
            return;
        }
        let (frames, n) = (read::<u32>(m + 0x58), read::<i32>(m + 0x6c));
        let textures = read::<u64>(m + 0x160) as usize;
        if n < 0 || n as u32 >= frames || frames > 16 || textures == 0 {
            return;
        }
        // (Round 14) Every set's planes, as the movie registered them (0x14442f760 locks each plane texture of each
        // set and unlocks it at once, keeping the pointer for Bink's decode threads, which then write the planes with no
        // lock or unlock): the wc net and the verifies judge a plane found written before its set's flush as pending.
        bink_planes(m, textures, frames as usize);
        let set = m + 0x70 + 0x50 * n as usize;
        for k in 0..5 {
            let plane = set + 0x10 * k;
            let (ptr, allocated) = (read::<u64>(plane) as usize, read::<u32>(plane + 8));
            let tex = read::<u64>(textures + 8 * (5 * n as usize + k)) as usize;
            if ptr == 0 || allocated == 0 || tex == 0 {
                continue;
            }
            let (w, h) = (read::<u16>(tex + 0x38) as usize, read::<u16>(tex + 0x3a) as usize);
            tell(ptr, ((w + 0xff) & !0xff) * h, SRC_HOOK);
        }
    });
}

/// (Round 14) The playing movies' planes: per movie, the frame of its last flush and its planes (start, end).
static BINK: Mutex<Vec<(usize, u64, Vec<(usize, usize)>)>> = Mutex::new(Vec::new());
static BINK_ANY: AtomicBool = AtomicBool::new(false);
/// A movie not flushed for this many frames has its planes forgotten.
const BINK_FORGET: u64 = 300;

fn bink_planes(m: usize, textures: usize, frames: usize) {
    let mut planes: Vec<(usize, usize)> = Vec::new();
    for n in 0..frames {
        let set = m + 0x70 + 0x50 * n;
        for k in 0..5 {
            let plane = set + 0x10 * k;
            let (ptr, allocated) = (read::<u64>(plane) as usize, read::<u32>(plane + 8));
            let tex = read::<u64>(textures + 8 * (5 * n + k)) as usize;
            if ptr == 0 || allocated == 0 || tex == 0 {
                continue;
            }
            let (w, h) = (read::<u16>(tex + 0x38) as usize, read::<u16>(tex + 0x3a) as usize);
            planes.push((ptr, ptr + ((w + 0xff) & !0xff) * h));
        }
    }
    planes.sort_unstable();
    let frame = crate::frame::current();
    let mut all = BINK.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|e| e.0 == m || frame.saturating_sub(e.1) < BINK_FORGET);
    match all.iter().position(|e| e.0 == m) {
        Some(i) => (all[i].1, all[i].2) = (frame, planes),
        None if all.len() < 16 => all.push((m, frame, planes)),
        None => {}
    }
    BINK_ANY.store(!all.is_empty(), Relaxed);
}

/// (Round 14) The playing movies' planes, sorted and merged. (Round 16) No longer used by the net: kept for the record.
#[allow(dead_code)]
fn bink_all() -> Vec<(usize, usize)> {
    if !BINK_ANY.load(Relaxed) {
        return Vec::new();
    }
    let frame = crate::frame::current();
    let mut v: Vec<(usize, usize)> = {
        let all = BINK.lock().unwrap_or_else(|e| e.into_inner());
        all.iter().filter(|e| frame.saturating_sub(e.1) < BINK_FORGET).flat_map(|e| e.2.iter().copied()).collect()
    };
    v.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(v.len());
    for (a, b) in v {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// (Round 14) Whether `[at, at + len)` meets a playing movie's plane.
fn bink_plane(at: usize, len: usize) -> bool {
    if !BINK_ANY.load(Relaxed) {
        return false;
    }
    let frame = crate::frame::current();
    let all = BINK.lock().unwrap_or_else(|e| e.into_inner());
    all.iter().filter(|e| frame.saturating_sub(e.1) < BINK_FORGET).any(|e| e.2.iter().any(|&(a, b)| a < at + len && at < b))
}

/// (Round 14, `VICTORY_TOLD_WC=2`) The wc arena's blocks told since the drain before, and those told at or before
/// their bytes (asked again at the drain after too): (first block, blocks, told bits, again bits).
static WC_BITS: OnceLock<(usize, usize, Box<[AtomicU64]>, Box<[AtomicU64]>)> = OnceLock::new();

/// The blocks of `[a, b)` into the bitmap; false if there is none for them.
#[inline]
fn wc_bits_set(a: usize, b: usize, again: bool) -> bool {
    let Some((first, blocks, told, more)) = WC_BITS.get() else {
        return false;
    };
    let (x, y) = (a / BLOCK, b.div_ceil(BLOCK));
    if x < *first || y > first + blocks {
        return false;
    }
    // (Round 16) Always a locked `fetch_or`, never "load, and set only if clear" (round 14). A plain load that sees
    // the bit already set orders nothing: on x86 the title's data stores before this tell may still sit in its
    // store buffer when the drain's `swap` takes the bit and asks the kernel. A locked RMW drains them first, and
    // the drain's `swap` is an RMW of the same word, so either this tell's bit is taken by a drain that asks after
    // the bytes are out, or it stays for the next drain.
    for k in x - first..y - first {
        let (w, bit) = (k / 64, 1u64 << (k % 64));
        told[w].fetch_or(bit, AcqRel);
        if again {
            more[w].fetch_or(bit, AcqRel);
        }
    }
    true
}

/// The bitmap's blocks, taken (told, again), in order.
fn wc_bits_take() -> (Vec<usize>, Vec<usize>) {
    let Some((first, _, told, more)) = WC_BITS.get() else {
        return (Vec::new(), Vec::new());
    };
    let take = |words: &[AtomicU64]| {
        let mut out = Vec::new();
        for (i, w) in words.iter().enumerate() {
            if w.load(Relaxed) == 0 {
                continue;
            }
            let mut v = w.swap(0, AcqRel);
            while v != 0 {
                out.push(first + i * 64 + v.trailing_zeros() as usize);
                v &= v - 1;
            }
        }
        out
    };
    (take(told), take(more))
}

// ---- (Round 16) The retained set: wc blocks asked of the kernel at EVERY drain (every submission), so what the
// title writes there is on the card before the submission that reads it runs. A block goes in when:
// - it holds the per-frame palette pool (`retained_seed`): locked once at the frame's start (0x142bd24f0, record
//   0x147be0330), written all frame through the kept pointer (0x144299dd0's memcpy and others), unlocked at the
//   frame's end (0x142bd2570). Its only tell is that unlock, after the frame's submissions have read it;
// - a kernel asking of the wc arena (told blocks, net, sweep) finds a page written with no tell since its last look
//   and its last tell older than the hold (a writer through a kept pointer, or a lock window open across
//   submissions: both must be asked at every submission);
// - `VICTORY_TOLD_CHECK=1` finds a bound wc range whose copy differs from the title's bytes.
// Blocks are never taken out (a freed buffer's block costs an asking a drain, nothing worse). Over
// `VICTORY_TOLD_WC_RETAINED_MAX` blocks (default 4096 = 256 MiB) the wc mode fails closed: it turns itself off.

/// A bit per wc block (the geometry of [`WC_BITS`]).
static RETAINED: OnceLock<Box<[AtomicU64]>> = OnceLock::new();
/// (Round 18) A bit per wc block in a lock window open at the last drain (`locks_rebuild`).
static OPEN: OnceLock<Box<[AtomicU64]>> = OnceLock::new();
/// Blocks in the set; of them from the palette seed; added since the line by the kernel askings, by the check.
static RETAINED_N: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
const R_ALL: usize = 0;
const R_SEED: usize = 1;
const R_FOUND: usize = 2;
const R_CHECK: usize = 3;
/// (Round 18) A lock window over wc not unlocked in `LOCK_EXPIRE_FRAMES` frames.
const R_LOCK: usize = 4;
/// Set when the wc mode must stop (the retained set over its cap, a block the kernel refuses alone).
static WC_FAIL: AtomicU8 = AtomicU8::new(0);
const WC_FAIL_CAP: u8 = 1;
const WC_FAIL_REFUSED: u8 = 2;
/// (Round 16) Kernel askings of wc blocks refused: runs (then asked block by block), blocks refused alone.
static WC_REFUSED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

fn retained_max() -> u64 {
    static MAX: OnceLock<u64> = OnceLock::new();
    *MAX.get_or_init(|| std::env::var("VICTORY_TOLD_WC_RETAINED_MAX").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(4096))
}

/// Puts the blocks of `[a, b)` (wc memory) into the retained set; `why` is one of `R_SEED`, `R_FOUND`, `R_CHECK`.
fn retained_add(a: usize, b: usize, why: usize) {
    let (Some((first, blocks, _, _)), Some(words)) = (WC_BITS.get(), RETAINED.get()) else {
        return;
    };
    let (x, y) = ((a / BLOCK).max(*first), b.div_ceil(BLOCK).min(first + blocks));
    for k in x.saturating_sub(*first)..y.saturating_sub(*first) {
        let (w, bit) = (k / 64, 1u64 << (k % 64));
        if words[w].fetch_or(bit, AcqRel) & bit == 0 {
            // (Round 19) The journal-fed pieces changed.
            fed_changed();
            let n = RETAINED_N[R_ALL].fetch_add(1, Relaxed) + 1;
            RETAINED_N[why].fetch_add(1, Relaxed);
            if n > retained_max() && WC_FAIL.fetch_or(WC_FAIL_CAP, Relaxed) & WC_FAIL_CAP == 0 {
                tracing::warn!(
                    blocks = n,
                    max = retained_max(),
                    "told: the wc retained set is over VICTORY_TOLD_WC_RETAINED_MAX: the wc mode fails closed (turned \
                     off at the next drain, asked of the kernel again)"
                );
            }
        }
    }
}

/// The retained blocks, in order.
fn retained_blocks() -> Vec<usize> {
    let (Some((first, _, _, _)), Some(words)) = (WC_BITS.get(), RETAINED.get()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let mut v = w.load(Acquire);
        while v != 0 {
            out.push(first + i * 64 + v.trailing_zeros() as usize);
            v &= v - 1;
        }
    }
    out
}

/// (Each drain, wc `2` on) The palette pool's instance locked now (the title's lock record at 0x147be0330: the CPU
/// pointer at +0, the bytes at +0x18), into the retained set. Over three frames all three instances are in.
/// (Round 17b) Since the line: 4 KiB parts noted from the palette filler's exact tells; the tells.
pub(super) static EXACT_N: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// (Round 17b) Whether the palette filler's two memcpy calls are hooked (`super::install`).
pub(super) static PALETTE_HOOKED: AtomicBool = AtomicBool::new(false);

/// (Round 17b, the palette stub) 0x144299dd0's first memcpy copied `len` bytes to `dst` (told after its bytes,
/// exactly). Its second, at 0x14429aabc when `[r12+0x1b0]` is set, copies `[[r12+0x1b0]+0xdc]` bytes to
/// `dst + ((edi + 7) & 0xfff8)` next, with no call between (`rdi`, `r12` the filler's own): told now, before its
/// bytes, so asked of the kernel at this drain and the next, as the half-float fill's.
pub(super) fn palette_copied(dst: usize, len: usize, rdi: usize, r12: usize) {
    EXACT_N[1].fetch_add(1, Relaxed);
    tell(dst, len, SRC_EXACT);
    if r12 != 0 {
        let obj = read::<u64>(r12 + 0x1b0) as usize;
        if obj != 0 {
            let n = read::<u32>(obj + 0xdc) as usize;
            let at = dst + ((rdi as u32).wrapping_add(7) & 0xfff8) as usize;
            if n != 0 && n < 1 << 24 {
                tell(at, n, SRC_HOOK_BEFORE);
            }
        }
    }
}

/// (Round 17b) `VICTORY_TOLD_WC_SEED=0`: no palette seed, when the palette filler's memcpys are hooked (its
/// blocks then join the retained set only if an asking finds them written untold). Default 1: seeded, as round 16.
fn seed_wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    let asked_off = *ON.get_or_init(|| std::env::var("VICTORY_TOLD_WC_SEED").is_ok_and(|v| v.trim() == "0"));
    if !asked_off {
        return true;
    }
    // (Round 18) Or the lock windows: the palette's lock (0x142bd24f0, through the generic lock) opens its window at the
    // frame's start, and its unlock at the frame's end closes it.
    let hooked = PALETTE_HOOKED.load(Relaxed) || LOCKS_HOOKED.load(Relaxed);
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        if hooked {
            tracing::info!(
                palette_filler = PALETTE_HOOKED.load(Relaxed),
                lock_windows = LOCKS_HOOKED.load(Relaxed),
                "told: wc palette seed off (VICTORY_TOLD_WC_SEED=0, round 17b/18): the palette filler's memcpys tell its \
                 writes exactly, and (round 18) its lock window is open from the frame's lock to its unlock"
            );
        } else {
            tracing::warn!("told: VICTORY_TOLD_WC_SEED=0 asked, but neither the palette filler's memcpys nor the lock windows are hooked: the seed stays");
        }
    }
    !hooked
}

fn retained_seed() {
    if !seed_wanted() {
        return;
    }
    static SAID: AtomicBool = AtomicBool::new(false);
    let image = crate::loadmeter::title_range().0;
    let Some((first, blocks, _, _)) = WC_BITS.get() else {
        return;
    };
    if image == 0 {
        return;
    }
    // SAFETY: the title's .data (the record is a global), mapped while it runs; read as its own code reads it.
    let (ptr, len) = unsafe { (((image + 0x07be_0330) as *const u64).read_volatile() as usize, ((image + 0x07be_0348) as *const u32).read_volatile() as usize) };
    let (lo, hi) = (first * BLOCK, (first + blocks) * BLOCK);
    if ptr == 0 || len == 0 || len > 64 << 20 || ptr < lo || ptr + len > hi {
        return;
    }
    retained_add(ptr, ptr + len, R_SEED);
    if !SAID.swap(true, Relaxed) {
        tracing::info!(
            at = format_args!("{ptr:#x}"),
            bytes = format_args!("{len:#x}"),
            "told: wc retained set seeded (round 16): the per-frame palette pool (lock record 0x147be0330, locked at the \
             frame's start 0x142bd24f0 and unlocked at its end 0x142bd2570, written in between through the kept \
             pointer by 0x144299dd0's memcpy) is asked of the kernel at every drain"
        );
    }
}

/// (Round 16) The wc arena's journal-fed pieces in blocks `[first, last)`: an asking never crosses from one to the
/// next (the arena is three allocations when `VICTORY_WC_ARENA_WINDOW` cuts a section view out of it, and the
/// kernel refuses an asking across two).
fn wc_pieces() -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = (0..N_T.load(Acquire))
        .filter_map(|i| REGIONS[i].get())
        .filter(|r| r.sub == WC_ARENA)
        .flat_map(pieces_of)
        .filter(|p| p.0 < p.1)
        .map(|(a, b)| (a.div_ceil(BLOCK), b / BLOCK))
        .filter(|p| p.0 < p.1)
        .collect();
    out.sort_unstable();
    out
}

/// (Round 16) Asks the kernel about `blocks` (sorted, distinct) in runs of adjacent blocks joined across `gap`, each
/// inside one piece of [`wc_pieces`] (blocks outside them are left out), each asked and noted at once. A refused
/// run is asked again block by block; a block refused alone stops the wc mode (fail closed). Pages found.
/// (Round 18b) A refused run is asked again by halves ([`ask_halving`]), and the border both halves answered is
/// learned ([`WC_CUTS`]): later runs are cut there before they are asked.
fn ask_wc(blocks: &[usize], gap: usize, pieces: &[(usize, usize)], each: impl FnMut(usize, usize)) -> usize {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for &(a, b) in pieces {
        let lo = blocks.partition_point(|&x| x < a);
        let hi = blocks.partition_point(|&x| x < b);
        each_run(&blocks[lo..hi], gap, |first, last| runs.push((first, last)));
    }
    ask_wc_runs(&runs, each)
}

/// (Round 18b) Asks the kernel about `runs` (block ranges, each inside one wc piece), each cut first at the learned
/// borders; `each` sees every run asked. Pages found.
fn ask_wc_runs(runs: &[(usize, usize)], mut each: impl FnMut(usize, usize)) -> usize {
    let mut found = 0;
    let cuts = WC_CUTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // (Round 18c) Every run clipped to wc's write-watched pieces first: nothing outside them is ever asked.
    let pieces = wc_pieces();
    let clipped: Vec<(usize, usize)> = runs
        .iter()
        .flat_map(|&(a, b)| pieces.iter().map(move |p| (a.max(p.0), b.min(p.1))))
        .filter(|r| r.0 < r.1)
        .collect();
    FED_ASKING.with(|f| f.set(true));
    for &(first, last) in &clipped {
        let mut at = first;
        let from = cuts.partition_point(|&c| c <= first);
        for &c in cuts[from..].iter().take_while(|&&c| c < last).chain(std::iter::once(&last)) {
            each(at, c);
            ask_halving(at, c, &mut found);
            at = c;
        }
    }
    FED_ASKING.with(|f| f.set(false));
    found
}

/// (Round 18b) Borders inside wc memory where an asking across was refused and both sides were answered (block
/// numbers, sorted): a run is cut there before it is asked. r18 refused ~3 wc runs a frame and asked each again
/// block by block (~230 askings a frame of the net's 291).
static WC_CUTS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// (Round 18b) Since the line: refused runs, askings spent asking them again (by halves), borders learned.
static CUT_N: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// (Round 18b) `[first, last)` asked and noted; if refused, by halves, down to single blocks. A border where both
/// halves answer is learned (an asking across it is refused: two allocations, or two kinds of region). A block
/// refused alone stops the wc mode (fail closed), as round 16. Also used by own's net (its refusals are learned
/// too; a refused own block only counts).
fn ask_halving(first: usize, last: usize, found: &mut usize) -> bool {
    match crate::watch::ask_kernel_noting_or_refused(first, last) {
        Ok(n) => {
            *found += n;
            true
        }
        Err(status) => {
            WC_REFUSED[0].fetch_add(1, Relaxed);
            CUT_N[0].fetch_add(1, Relaxed);
            if last - first == 1 {
                // (Round 18c) Only a block of wc's write-watched pieces (its private allocations, less the section
                // window) fails the mode closed: there a refusal is a write that cannot be found. Anywhere else (the
                // window's section view at arena+0x17d10000, own's memory, ...) nothing is lost: counted, said.
                let watched = wc_pieces().iter().any(|p| (p.0..p.1).contains(&first));
                if watched {
                    WC_REFUSED[1].fetch_add(1, Relaxed);
                } else {
                    UNWATCHED_N.fetch_add(1, Relaxed);
                }
                if UNWATCHED_SAID.fetch_add(1, Relaxed) < 8 {
                    tracing::info!(
                        block = format_args!("{:#x}", first * BLOCK),
                        status,
                        watched,
                        system = query(first * BLOCK),
                        "told: the kernel refused an asking of one block (round 18c): in wc's write-watched pieces it fails \
                         wc closed; outside them (watched=false) it is memory with no write-watch, and only counted"
                    );
                }
                if watched && WC_FAIL.fetch_or(WC_FAIL_REFUSED, Relaxed) & WC_FAIL_REFUSED == 0 {
                    tracing::warn!(
                        block = format_args!("{:#x}", first * BLOCK),
                        status,
                        system = query(first * BLOCK),
                        "told: the kernel refused an asking of one wc block: its writes cannot be found, \
                         the wc mode fails closed (turned off at the next drain)"
                    );
                }
                return false;
            }
            let mid = first + (last - first) / 2;
            CUT_N[1].fetch_add(2, Relaxed);
            let a = ask_halving(first, mid, found);
            let b = ask_halving(mid, last, found);
            if a && b {
                learn_cut(mid, status);
            }
            a && b
        }
    }
}

/// (Round 18c) Blocks refused alone outside wc's write-watched pieces (not a lost write), since the line; refusals said.
static UNWATCHED_N: AtomicU64 = AtomicU64::new(0);
static UNWATCHED_SAID: AtomicU64 = AtomicU64::new(0);

/// (Round 18c) What `VirtualQuery` says of `at`: allocation base and protection, region, state, protection, type.
fn query(at: usize) -> String {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut info = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: a query of metadata only, into our own structure.
    let got = unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
    if got == 0 {
        return "not queried".to_string();
    }
    format!(
        "allocation {:#x} (protect {:#x}) region {:#x}+{:#x} state {:#x} protect {:#x} type {:#x}",
        info.AllocationBase as usize,
        info.AllocationProtect,
        info.BaseAddress as usize,
        info.RegionSize,
        info.State,
        info.Protect,
        info.Type
    )
}

/// (Round 18b) A border learned at block `at`: kept, and the first 16 said with what the system says of both sides.
fn learn_cut(at: usize, status: u32) {
    let mut cuts = WC_CUTS.lock().unwrap_or_else(|e| e.into_inner());
    let i = cuts.partition_point(|&c| c < at);
    if cuts.get(i) == Some(&at) || cuts.len() >= 4096 {
        return;
    }
    cuts.insert(i, at);
    let n = cuts.len();
    drop(cuts);
    CUT_N[2].fetch_add(1, Relaxed);
    if n <= 16 {
        let q = query;
        tracing::info!(
            at = format_args!("{:#x}", at * BLOCK),
            status,
            before = q(at * BLOCK - 1),
            after = q(at * BLOCK),
            "told: a border learned (round 18b): an asking across it was refused and both sides were answered; runs \
             are cut there from now on"
        );
    }
}

/// (Round 14) For the umbrella's discovery-left line, since it last asked: wc's told-block askings and their 64 KiB
/// blocks, the wc net's askings and blocks, the descriptors' net bytes.
static NATIVE_FED: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

pub(super) fn native_fed() -> [u64; 5] {
    std::array::from_fn(|i| NATIVE_FED[i].swap(0, Relaxed))
}

/// (The buffer unlock's entry, 0x144e8abe0) `l` is the lock record: its
/// `[ptr, ptr + bytes)` was filled, unless it was a read-back lock.
extern "system" fn unlock_told(l: usize, _: usize, _: usize, _: usize) {
    let _ = std::panic::catch_unwind(|| {
        if l == 0 {
            return;
        }
        let (ptr, len, mode) = (read::<u64>(l) as usize, read::<u32>(l + 0x18) as usize, read::<u8>(l + 0x3c));
        // (Engineer T, `VICTORY_TEX_TOLD_TRACE`) The unlock as this hook reads it.
        if crate::textold::tracing_on() {
            crate::textold::trace(ptr, len.max(1), &format!("buffer unlock 0x144e8abe0 entered: bytes {len:#x}, mode {mode}"));
        }
        if ptr != 0 && len != 0 && mode != 1 {
            tell(ptr, len, SRC_HOOK);
        }
        // (Engineer T, `VICTORY_LOCK_TELL`) The window at `ptr` is closed.
        crate::lockmeter::lock_tell_closed(ptr as u64);
        // (Round 32, `VICTORY_PROBE_SPAN`) The big unlocks, for the told check's wc samples.
        #[cfg(feature = "diagnostics")]
        if len >= 0x10000 && crate::lockmeter::probe_span_width().is_some() {
            big_unlock_note(l, ptr, len, mode);
        }
        // (Round 18) Its lock window is closed (after the tell: the drain that sees it closed asks its blocks).
        lock_closed(l);
    });
}

/// (The half-float fill's entry, 0x145384fe0) It writes `2·((count+7) & !7)`
/// bytes at `dst` from the floats at `src`.
extern "system" fn half_told(_src: usize, count: usize, dst: usize, _: usize) {
    let _ = std::panic::catch_unwind(|| {
        let n = (count as u32).wrapping_add(7) & !7;
        if dst != 0 && n != 0 {
            tell(dst, 2 * n as usize, SRC_HOOK_BEFORE);
        }
    });
}

// ---- The entry hooks: one page of stubs of our own, near the image.

/// A stub the title's entry jumps to (a whole first instruction or more,
/// `original`, replaced by the jump): every argument and volatile register
/// (and `rax`) kept around a call of `[call]` with the same arguments, then `original`
/// and back behind it (`[resume]`). Placed `at` bytes into its page.
///
/// (Round 13, review 18) If `original` moves `rsp` (`framed`: Bink's pushes
/// and `sub`), the way back is `push [resume]; ret`, not `jmp [resume]`: an
/// unwind takes a `jmp [rip+x]` for the end of an epilogue wherever it is,
/// so at that jump it would take the replayed frame for gone; at the `ret`
/// the return address it finds is the function's own, just behind its
/// prologue, whose unwind information then does the rest.
pub(super) fn entry_stub(at: usize, call: usize, resume: usize, original: &[u8], framed: bool) -> Vec<u8> {
    // stub-bytes-begin: entry
    let mut code: Vec<u8> = vec![
        0x48, 0x81, 0xec, 0xb8, 0x00, 0x00, 0x00, // 00 sub rsp, 0xb8
        0x48, 0x89, 0x4c, 0x24, 0x20, // 07 mov [rsp+0x20], rcx
        0x48, 0x89, 0x54, 0x24, 0x28, // 0c mov [rsp+0x28], rdx
        0x4c, 0x89, 0x44, 0x24, 0x30, // 11 mov [rsp+0x30], r8
        0x4c, 0x89, 0x4c, 0x24, 0x38, // 16 mov [rsp+0x38], r9
        0x4c, 0x89, 0x54, 0x24, 0x40, // 1b mov [rsp+0x40], r10
        0x4c, 0x89, 0x5c, 0x24, 0x48, // 20 mov [rsp+0x48], r11
        0x0f, 0x11, 0x44, 0x24, 0x50, // 25 movups [rsp+0x50], xmm0
        0x0f, 0x11, 0x4c, 0x24, 0x60, // 2a movups [rsp+0x60], xmm1
        0x0f, 0x11, 0x54, 0x24, 0x70, // 2f movups [rsp+0x70], xmm2
        0x0f, 0x11, 0x9c, 0x24, 0x80, 0x00, 0x00, 0x00, // 34 movups [rsp+0x80], xmm3
        0x0f, 0x11, 0xa4, 0x24, 0x90, 0x00, 0x00, 0x00, // 3c movups [rsp+0x90], xmm4
        0x0f, 0x11, 0xac, 0x24, 0xa0, 0x00, 0x00, 0x00, // 44 movups [rsp+0xa0], xmm5
        0x48, 0x89, 0x84, 0x24, 0xb0, 0x00, 0x00, 0x00, // 4c mov [rsp+0xb0], rax (leaves with early returns keep it)
        0xff, 0x15, 0, 0, 0, 0, // 54 call [rip+call]
        0x48, 0x8b, 0x4c, 0x24, 0x20, // 5a mov rcx, [rsp+0x20]
        0x48, 0x8b, 0x54, 0x24, 0x28, // 5f mov rdx, [rsp+0x28]
        0x4c, 0x8b, 0x44, 0x24, 0x30, // 64 mov r8, [rsp+0x30]
        0x4c, 0x8b, 0x4c, 0x24, 0x38, // 69 mov r9, [rsp+0x38]
        0x4c, 0x8b, 0x54, 0x24, 0x40, // 6e mov r10, [rsp+0x40]
        0x4c, 0x8b, 0x5c, 0x24, 0x48, // 73 mov r11, [rsp+0x48]
        0x0f, 0x10, 0x44, 0x24, 0x50, // 78 movups xmm0, [rsp+0x50]
        0x0f, 0x10, 0x4c, 0x24, 0x60, // 7d movups xmm1, [rsp+0x60]
        0x0f, 0x10, 0x54, 0x24, 0x70, // 82 movups xmm2, [rsp+0x70]
        0x0f, 0x10, 0x9c, 0x24, 0x80, 0x00, 0x00, 0x00, // 87 movups xmm3, [rsp+0x80]
        0x0f, 0x10, 0xa4, 0x24, 0x90, 0x00, 0x00, 0x00, // 8f movups xmm4, [rsp+0x90]
        0x0f, 0x10, 0xac, 0x24, 0xa0, 0x00, 0x00, 0x00, // 97 movups xmm5, [rsp+0xa0]
        0x48, 0x8b, 0x84, 0x24, 0xb0, 0x00, 0x00, 0x00, // 9f mov rax, [rsp+0xb0]
        0x48, 0x81, 0xc4, 0xb8, 0x00, 0x00, 0x00, // a7 add rsp, 0xb8
    ];
    // stub-bytes-end
    code.extend_from_slice(original); // ae
    if framed {
        code.extend_from_slice(&[0xff, 0x35, 0, 0, 0, 0]); // push [rip+resume]
    } else {
        code.extend_from_slice(&[0xff, 0x25, 0, 0, 0, 0]); // jmp [rip+resume]
    }
    let jmp = code.len();
    if framed {
        code.push(0xc3); // ret
    }
    for (disp, next, word) in [(0x56, 0x5a, call), (jmp - 4, jmp, resume)] {
        let d = (crate::pooltable::STUB_PAGE + 8 * word) as i64 - (at + next) as i64;
        code[disp..disp + 4].copy_from_slice(&(d as i32).to_le_bytes());
    }
    code
}

/// [`entry_stub`]'s unwind information: `UWOP_ALLOC_LARGE` of 0xb8, its
/// prologue the first 7 bytes. (Round 13) It covers the stub's first
/// [`ENTRY_OWN`] bytes, to its `add rsp`; the replayed instructions after it
/// have their own.
pub(super) const ENTRY_UNWIND: [u8; 8] = [0x01, 0x07, 0x02, 0x00, 0x07, 0x01, 0xb8 / 8, 0x00];
/// The stub's own bytes, before the replayed instructions.
pub(super) const ENTRY_OWN: usize = 0xae;

/// (Once, with the wc or views verify) The three entries found by their bytes
/// and hooked.
fn install_hooks() {
    use windows_sys::Win32::System::Diagnostics::Debug::{FlushInstructionCache, IMAGE_RUNTIME_FUNCTION_ENTRY, RtlAddFunctionTable};
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    static DONE: AtomicBool = AtomicBool::new(false);
    // (Round 13) The three entry hooks with the wc or views verify (or wc's `1`); H-V1 with `VICTORY_VIEW_SLOTS`.
    let entries = checking(1) || checking(VIEWS_C);
    let slots = view_slots() != OFF;
    if !(entries || slots) || DONE.swap(true, Relaxed) {
        return;
    }
    let image = crate::loadmeter::title_range().0;
    if image == 0 {
        DONE.store(false, Relaxed);
        return;
    }
    type Told = extern "system" fn(usize, usize, usize, usize);
    // (name, pattern, the whole instructions the jump replaces, the Rust side, and (round 13, review 18) the
    // unwind information of those instructions as the stub replays them, after its own frame is gone: Bink's
    // pushes and `sub` as a prologue that runs to the end of its `push [resume]` (its `ret` is an epilogue),
    // the others leaves, whose `jmp [resume]` an unwind takes for a leaf's epilogue, rightly.)
    const LEAF: &[u8] = &[0x01, 0x00, 0x00, 0x00];
    const BINK_PROLOGUE: &[u8] = &[0x01, 7 + 6, 0x04, 0x00, 0x07, 0x32, 0x03, 0x30, 0x02, 0x70, 0x01, 0x60];
    // (Round 18) The generic lock's entry, 0x145121550 (`VICTORY_TOLD_WC_LOCKS`, wc `2`): its prologue is Bink's, byte
    // for byte (`push rsi; push rdi; push rbx; sub rsp, 0x20`), so its stub and replay are Bink's, at 0x700 with words
    // 12 and 13.
    let replay_unwind: [&[u8]; 4] = [BINK_PROLOGUE, LEAF, LEAF, BINK_PROLOGUE];
    let layout: [(usize, usize, usize, bool); 4] = [(0x000, 0, 1, true), (0x100, 2, 3, false), (0x200, 4, 5, false), (LOCK_STUB_AT, 12, 13, true)];
    let hooks: [(&str, &str, &[u8], Told); 4] = [
        (
            "Bink plane flush 0x14532f140",
            "56 57 53 48 83 EC 20 80 B9 98 01 00 00 00 0F 85 ?? ?? ?? ?? 8A 81 C4 01 00 00 48 89 CE 3C 09 0F 85 ?? ?? ?? ?? 48 63 5E 6C 48 8D 04 9B",
            &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20],
            bink_told,
        ),
        (
            "buffer unlock 0x144e8abe0",
            "49 89 C8 48 8B 49 10 48 85 C9 75 01 C3 49 8B 50 30 0F B7 42 10 41 89 C1 41 81 E1 80 1F 00 00 66 41 81 F9 80 09 75 19 0F B7 52 0E 66 81 FA 00 01",
            &[0x49, 0x89, 0xc8, 0x48, 0x8b, 0x49, 0x10],
            unlock_told,
        ),
        (
            "half-float fill 0x145384fe0",
            "83 C2 07 83 E2 F8 74 1D 89 D0 31 D2 0F 1F 40 00 C5 FC 10 04 91 C4 C3 7D 1D 04 50 03 48 83 C2 08 48 39 C2 72 EB C5 F8 77 C3",
            &[0x83, 0xc2, 0x07, 0x83, 0xe2, 0xf8],
            half_told,
        ),
        (
            "generic lock 0x145121550",
            LOCK_PATTERN,
            &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20],
            lock_told,
        ),
    ];
    let hits = crate::pooltable::find_all(&[hooks[0].1, hooks[1].1, hooks[2].1, CHUNKS_PATTERN, hooks[3].1]);
    let locks_wanted = locks_wanted();
    if !locks_wanted && asked_t().wc_ask {
        tracing::info!("told: wc lock windows off (VICTORY_TOLD_WC_LOCKS=0, round 18): a write found in a lock window is retained, as in round 17b");
    }
    let Some(page) = crate::pooltable::stub_pages(image) else {
        tracing::warn!("told: no memory for the entry stubs near the title's image: not hooked");
        return;
    };
    const UNWIND_AT: usize = 0x800;
    const TABLE_AT: usize = 0x900;
    const REPLAY_UNWIND_AT: usize = 0xa00;
    let words = page + crate::pooltable::STUB_PAGE;
    let mut code = vec![0xccu8; crate::pooltable::STUB_PAGE];
    let mut table: Vec<IMAGE_RUNTIME_FUNCTION_ENTRY> = Vec::new();
    let mut found: Vec<(usize, usize, usize, &str)> = Vec::new();
    for (k, (name, _, original, told)) in hooks.iter().enumerate() {
        if !entries {
            break;
        }
        if k == 3 && !locks_wanted {
            continue;
        }
        let h = if k == 3 { &hits[4] } else { &hits[k] };
        let at = if h.len() == 1 { h[0] } else { 0 };
        if at == 0 || at % 16 != 0 {
            // (Engineer T) An ERROR: every tell of that writer is missing for the run (e.g. another hook took its bytes
            // first: `VICTORY_LOCK_METER=1` on the unlock); its told and card checks are suspect.
            tracing::error!(hook = name, hits = h.len(), "told: an entry hook's bytes are not found once (or not 16 aligned): left out; ITS TELLS ARE MISSING FOR THE RUN");
            continue;
        }
        let (stub_at, call_w, resume_w, framed) = layout[k];
        // SAFETY: the words of the read-write page `stub_pages` just made.
        unsafe {
            ((words + 8 * call_w) as *mut u64).write(*told as usize as u64);
            ((words + 8 * resume_w) as *mut u64).write((at + original.len()) as u64);
        }
        let stub = entry_stub(stub_at, call_w, resume_w, original, framed);
        code[stub_at..stub_at + stub.len()].copy_from_slice(&stub);
        let info = UNWIND_AT + 8 * k;
        code[info..info + 8].copy_from_slice(&ENTRY_UNWIND);
        // (Round 13, review 18) The stub's own frame up to its `add rsp` (0xae); the replayed instructions and
        // the jump back with their own information.
        let mut f = IMAGE_RUNTIME_FUNCTION_ENTRY { BeginAddress: stub_at as u32, EndAddress: (stub_at + ENTRY_OWN) as u32, ..Default::default() };
        f.Anonymous.UnwindInfoAddress = info as u32;
        table.push(f);
        let replay = REPLAY_UNWIND_AT + 0x10 * k;
        code[replay..replay + replay_unwind[k].len()].copy_from_slice(replay_unwind[k]);
        let mut g = IMAGE_RUNTIME_FUNCTION_ENTRY { BeginAddress: (stub_at + ENTRY_OWN) as u32, EndAddress: (stub_at + stub.len()) as u32, ..Default::default() };
        g.Anonymous.UnwindInfoAddress = replay as u32;
        table.push(g);
        found.push((at, original.len(), page + stub_at, name));
    }
    // (Round 13, H-V1) The resource chunk allocator's success path, inside its frame: a stub of its own, whose
    // unwind information chains to the allocator's (found by `RtlLookupFunctionEntry`, fail closed).
    let mut chunks: Option<(usize, usize)> = None;
    if slots {
        let at = if hits[3].len() == 1 { hits[3][0] + CHUNKS_PATCH } else { 0 };
        // SAFETY: the title's code, where the pattern was found (it covers these bytes).
        let ok = at != 0 && at % 16 == 0 && unsafe { (at as *const [u8; 7]).read() } == CHUNKS_REPLACED;
        let parent = if ok { parent_function(at, page) } else { None };
        match parent {
            Some(parent) => {
                const AT: usize = 0x300;
                const CHAIN_AT: usize = 0xa40;
                // SAFETY: the words of the read-write page `stub_pages` just made.
                unsafe {
                    ((words + 8 * W_CHUNKS) as *mut u64).write(chunks_told as *const () as usize as u64);
                    ((words + 8 * W_CHUNKS_RESUME) as *mut u64).write((at + CHUNKS_REPLACED.len()) as u64);
                }
                let stub = chunks_stub(AT, W_CHUNKS, W_CHUNKS_RESUME);
                code[AT..AT + stub.len()].copy_from_slice(&stub);
                // Version 1, UNW_FLAG_CHAININFO, no prologue and no codes of its own; then the allocator's entry.
                code[CHAIN_AT..CHAIN_AT + 4].copy_from_slice(&[0x01 | 0x04 << 3, 0, 0, 0]);
                for (i, v) in parent.iter().enumerate() {
                    code[CHAIN_AT + 4 + 4 * i..CHAIN_AT + 8 + 4 * i].copy_from_slice(&v.to_le_bytes());
                }
                let mut f = IMAGE_RUNTIME_FUNCTION_ENTRY { BeginAddress: AT as u32, EndAddress: (AT + stub.len()) as u32, ..Default::default() };
                f.Anonymous.UnwindInfoAddress = CHAIN_AT as u32;
                table.push(f);
                chunks = Some((at, page + AT));
            }
            None => tracing::warn!(
                hits = hits[3].len(),
                found = ok,
                "told: the resource chunk allocator's success path (H-V1, 0x14014c800) is not found once, or not as expected, or \
                 has no function entry: not hooked (VICTORY_VIEW_SLOTS has no classes)"
            ),
        }
    }
    // (Round 15, `VICTORY_TOLD_VIEWS`) The instance-record stores of the streaming views (`re-view-writers.md`;
    // round 15's notes): three store stubs, no call and no frame (see `retstub.rs`), placed where each store is done
    // (two `ret`s and the half's `vcvtps2ph`). Each found once, with its bytes as expected, or left out.
    let mut stores: Vec<(usize, usize, usize, &str)> = Vec::new();
    if checking(VIEWS_C) {
        let sites: [(&str, &str, usize, usize, &StoreSite, usize); 3] = [
            (
                "instance transform leaf 0x144f14830, at its ret",
                "C4 E2 79 18 42 04 C5 F8 14 42 30 C5 F8 C6 02 84 C5 F8 C6 C0 72 C5 F8 29 01 C5 F8 28 42 10 C4 E3 79 21 42 34 30 C5 F8 29 41 10 C5 F8 28 42 20 C4 E3 79 21 42 38 30 C5 F8 29 41 20 C3 CC CC CC CC",
                0x3b,
                5,
                &SITE_MATRIX,
                0x400,
            ),
            (
                "instance hide offset 0x140a124e0 (lock cmpxchg), at its ret",
                "48 C1 E1 06 48 8D 4C 08 20 C5 F9 6E 49 0C C5 F9 7E C8 C5 F2 58 C8 C5 F9 7E CA F0 0F B1 51 0C C5 F9 6E C8 75 E9 C3 CC CC CC CC",
                0x25,
                5,
                &SITE_HIDE,
                0x500,
            ),
            (
                "instance half 0x1455c76f0 (vpextrw [rdx+rax+0x3c]), at its vcvtps2ph",
                "44 0F B7 82 98 00 00 00 41 39 C0 7E ?? 0F B7 89 88 00 00 00 48 8B 92 90 00 00 00 89 C0 48 C1 E0 06 C5 FA 2A C1 C4 E3 79 1D C0 03 C4 E3 79 15 44 02 3C 00 EB ??",
                0x25,
                6,
                &SITE_HALF,
                0x600,
            ),
        ];
        let hits = crate::pooltable::find_all(&[sites[0].1, sites[1].1, sites[2].1]);
        for (k, (name, _, off, len, site, stub_at)) in sites.iter().enumerate() {
            let at = if hits[k].len() == 1 { hits[k][0] + off } else { 0 };
            // The half's store is followed by a short jump to its function's `ret`: the stub returns for it.
            // SAFETY: the title's code, inside the pattern just found.
            let ok = at != 0
                && (k != 2 || unsafe {
                    let rel = ((at + 0xe + 1) as *const i8).read() as isize;
                    ((at + 0xe + 2).wrapping_add_signed(rel) as *const u8).read() == 0xc3
                });
            if !ok {
                tracing::warn!(store = name, hits = hits[k].len(), "told: a views store stub's bytes are not found once (or not as expected): left out (VICTORY_TOLD_VIEWS=1 stays off)");
                continue;
            }
            let stub = store_stub(site, page + stub_at, words);
            code[*stub_at..stub_at + stub.len()].copy_from_slice(&stub);
            stores.push((at, *len, page + stub_at, name));
        }
        // Length 0 until the bitmaps are made (`views_bits_arm`): the stubs mark nothing.
        // SAFETY: the words of the read-write page `stub_pages` just made.
        unsafe { ((words + 8 * RS_LEN) as *mut u64).write(0) };
        STORE_WORDS.store(words, Release);
    }
    if found.is_empty() && chunks.is_none() && stores.is_empty() {
        return;
    }
    // SAFETY: our page, read-write until the protection below; the table is plain data.
    let executable = unsafe {
        std::ptr::copy_nonoverlapping(table.as_ptr().cast::<u8>(), code.as_mut_ptr().add(TABLE_AT), table.len() * size_of::<IMAGE_RUNTIME_FUNCTION_ENTRY>());
        std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
        let mut old = 0u32;
        let ok = VirtualProtect(page as *const _, crate::pooltable::STUB_PAGE, PAGE_EXECUTE_READ, &mut old) != 0;
        FlushInstructionCache(GetCurrentProcess(), page as *const _, crate::pooltable::STUB_PAGE);
        ok && RtlAddFunctionTable((page + TABLE_AT) as *const IMAGE_RUNTIME_FUNCTION_ENTRY, table.len() as u32, page as u64)
    };
    if !executable {
        tracing::warn!("told: the entry stubs' page could not be made executable: not hooked");
        return;
    }
    if let Some((at, stub)) = chunks {
        let hooked = crate::pooltable::entry_jump(at, CHUNKS_REPLACED.len(), stub);
        CHUNKS_HOOKED.store(hooked, Relaxed);
        tracing::info!(
            at = format_args!("+{:#x}", at - image),
            hooked,
            "told: the resource chunk allocator's success path hooked (H-V1, VICTORY_VIEW_SLOTS): each resource's chunks, \
             virtual (CPU objects) or physical (GPU data), by 4 KiB slot of the streaming views"
        );
    }
    for (at, len, stub, name) in stores {
        let hooked = crate::pooltable::jump_at(at, len, stub);
        if hooked {
            VIEW_STORES.fetch_add(1, Relaxed);
        }
        tracing::info!(
            store = name,
            at = format_args!("+{:#x}", at - image),
            hooked,
            "told: a views store stub (round 15, VICTORY_TOLD_VIEWS): the instance records' writer marks the 4 KiB parts it wrote in a              bitmap of ours, taken at each drain"
        );
    }
    for (at, first, stub, name) in found {
        let hooked = crate::pooltable::entry_jump(at, first, stub);
        if hooked && (name.starts_with("buffer unlock") || name.starts_with("half-float")) {
            HOOKED_WC.fetch_add(1, Relaxed);
        }
        if hooked && name.starts_with("Bink") {
            BINK_HOOKED.store(true, Relaxed);
        }
        if hooked && name.starts_with("generic lock") {
            LOCKS_HOOKED.store(true, Release);
            tracing::info!(
                "told: wc lock windows on (VICTORY_TOLD_WC_LOCKS=1, round 18): the generic lock's entry (0x145121550, the \
                 92 callers of 0x144db7900) opens a window on its record, the unlock hook closes it; while open its wc blocks \
                 are asked as the retained set's, a write found there is no miss, and the drain after it closes asks them once"
            );
        }
        tracing::info!(
            hook = name,
            at = format_args!("+{:#x}", at - image),
            hooked,
            "told: an entry hook of the title's (told at its entry: the Bink flush and the unlock come after their bytes; the \
             half-float fill writes after its tell, which is held a drain more), for the wc and views verify and wc mode 1"
        );
    }
}

// ---- (Round 13, H-V1, `fault-sites/re-view-writers.md` section 3) The
// resource chunk allocator 0x14014c640 tells each streamed resource's chunks
// at its success path (0x14014c800): address, size and class. Chunks
// `0..V` of the resource map are virtual (CPU objects: vtables, refcounts,
// flags, page maps), `V..V+P` physical (vertex, index, texel data). Small
// chunks (at most 0xf001 bytes) share 64 KiB pages a 4 KiB slot each, which
// the page's mapping cannot tell apart; this can.
//
// `VICTORY_VIEW_SLOTS=verify`: the guards as today; faults in the CPU view are
// counted by their 4 KiB page's class, a fault in a page of virtual chunks
// only is metadata for the views verify, and a sized copy's span over a
// virtual slot is counted (0 expected). `1`: the CPU view's alias guards
// leave the 4 KiB pages of virtual chunks only writable
// (`crate::watch::protect_alias`): a refcount or flag write there no longer
// faults, and no copy takes that block again for it.

pub(crate) const SLOT_NONE: u8 = 0;
pub(crate) const SLOT_VIRTUAL: u8 = 1;
pub(crate) const SLOT_PHYSICAL: u8 = 2;

/// `VICTORY_VIEW_SLOTS`: OFF, VERIFY or ON.
pub(crate) fn view_slots() -> u8 {
    static V: OnceLock<u8> = OnceLock::new();
    // (Round 14) Through the umbrella, and A/B-able by name: named in `VICTORY_AB` it is `1` in its phases
    // ([`slots_now`]); round 13 read it once, so its A/B phases changed nothing.
    *V.get_or_init(|| {
        if super::ab_bit("VICTORY_VIEW_SLOTS").is_some() && super::switch_env("VICTORY_VIEW_SLOTS").as_deref().map(str::trim) != Some("verify") {
            return ON;
        }
        match super::switch_env("VICTORY_VIEW_SLOTS").as_deref().map(str::trim) {
            Some("verify") => VERIFY,
            Some("1") => ON,
            _ => OFF,
        }
    })
}

/// (Round 14) Whether `1`'s 4 KiB arming is in force now: `1`, and this A/B phase has it on. Its classes and
/// counts run in every phase; a phase that turns it off arms whole blocks again from their next guarding (pages left
/// writable before stay so until then: metadata only).
#[inline]
pub(crate) fn slots_now() -> bool {
    view_slots() == ON && super::ab_pick("VICTORY_VIEW_SLOTS").unwrap_or(true)
}

/// The streaming views: CPU view, GPU view, their length (0: not known yet).
static VIEW_GEO: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
/// Per 64 KiB page of the views: the 4 KiB slots of virtual chunks (bits 0-15) and of physical ones (16-31).
static SLOT_MASKS: OnceLock<Box<[AtomicU32]>> = OnceLock::new();
static CHUNKS_HOOKED: AtomicBool = AtomicBool::new(false);
/// Since the line: maps told, small virtual chunks, small physical, large virtual, large physical, chunks outside the
/// CPU view; pages cleared (unmapped or remapped); CPU-view write faults in a page of virtual chunks only, with a
/// physical slot, with no class; of those last two outside the title; (`1`) alias blocks armed in part, 4 KiB pages
/// left writable, alias blocks left writable whole.
static SLOT_N: [AtomicU64; 15] = [const { AtomicU64::new(0) }; 15];
/// (Round 14) Maps that kept the classes told just before them.
const SN_KEPT: usize = 14;
/// (Round 14) The frame of the last slots line (round 13 divided by the told lines' frames, which those had taken
/// already: its "per frame" figures were per five seconds).
static SLOT_FRAME_AT: AtomicU64 = AtomicU64::new(0);
const SN_MAPS: usize = 0;
const SN_CHUNKS: usize = 1;
const SN_OUTSIDE: usize = 5;
const SN_CLEARED: usize = 6;
const SN_FAULTS: usize = 7;
const SN_FAULTS_OUTSIDE: usize = 10;
const SN_PART: usize = 11;
const SN_WRITABLE: usize = 12;
const SN_WHOLE: usize = 13;
/// The runtime-view self-test's answer (`runtime_view`).
static RUNTIME_TEST: OnceLock<&'static str> = OnceLock::new();

/// (Each drain, until done, with `VICTORY_VIEW_SLOTS`) The views' geometry, from the title's globals.
fn register_slot_views() {
    if view_slots() == OFF || VIEW_GEO[2].load(Relaxed) != 0 {
        return;
    }
    let image = crate::loadmeter::title_range().0;
    if image == 0 {
        return;
    }
    // SAFETY: the title's .data, mapped while it runs (the same reads as `register_views`').
    let read = |rva: usize| unsafe { ((image + rva) as *const u64).read_unaligned() } as usize;
    let (cpu, len, gpu) = (read(0x09e1_dac0), read(0x09e1_dac8), read(0x09e1_dad0));
    if cpu == 0 || gpu == 0 || len == 0 || len > 64 << 30 || len % BLOCK != 0 {
        return;
    }
    let _ = SLOT_STAMPS.set((0..len / BLOCK).map(|_| std::array::from_fn(|_| AtomicU32::new(0))).collect());
    let _ = SLOT_MASKS.set((0..len / BLOCK).map(|_| AtomicU32::new(0)).collect());
    VIEW_GEO[0].store(cpu, Relaxed);
    VIEW_GEO[1].store(gpu, Relaxed);
    VIEW_GEO[2].store(len, Release);
    tracing::info!(
        cpu = format_args!("{cpu:#x}"),
        gpu = format_args!("{gpu:#x}"),
        len = format_args!("{len:#x}"),
        "told: the streaming views, for the resource chunks' slot classes (VICTORY_VIEW_SLOTS)"
    );
}

/// The 64 KiB page index in the views of `at` (CPU or GPU view), and its 4 KiB slot.
#[inline]
fn slot_of(at: usize) -> Option<(usize, u32)> {
    let len = VIEW_GEO[2].load(Acquire);
    if len == 0 {
        return None;
    }
    let (cpu, gpu) = (VIEW_GEO[0].load(Relaxed), VIEW_GEO[1].load(Relaxed));
    let off = if (cpu..cpu + len).contains(&at) {
        at - cpu
    } else if (gpu..gpu + len).contains(&at) {
        at - gpu
    } else {
        return None;
    };
    Some((off / BLOCK, (off % BLOCK / 4096) as u32))
}

/// The class of the 4 KiB page at `at` (either view): virtual chunks only, any physical chunk, or none told.
#[inline]
pub(crate) fn slot_class(at: usize) -> u8 {
    let Some(masks) = SLOT_MASKS.get() else {
        return SLOT_NONE;
    };
    let Some((page, k)) = slot_of(at) else {
        return SLOT_NONE;
    };
    let m = masks[page].load(Relaxed);
    if m >> (16 + k) & 1 != 0 {
        SLOT_PHYSICAL
    } else if m >> k & 1 != 0 {
        SLOT_VIRTUAL
    } else {
        SLOT_NONE
    }
}

/// (H-V1's stub, for machine code) The allocator placed the resource map `m`'s chunks.
extern "system" fn chunks_told(m: usize) {
    let _ = std::panic::catch_unwind(|| {
        if m == 0 {
            return;
        }
        SLOT_N[SN_MAPS].fetch_add(1, Relaxed);
        let (virt, phys) = (read::<u8>(m) as usize, read::<u8>(m + 1) as usize);
        for i in 0..virt + phys {
            let (dest, size) = (read::<u64>(m + 0x18 + 0x18 * i) as usize, read::<u64>(m + 0x20 + 0x18 * i) as usize);
            if dest == 0 || size == 0 {
                continue;
            }
            let physical = i >= virt;
            let large = size > 0xf001;
            SLOT_N[SN_CHUNKS + usize::from(large) * 2 + usize::from(physical)].fetch_add(1, Relaxed);
            // Small chunks take whole 4 KiB slots, large ones whole 64 KiB pages.
            let len = if large { size.next_multiple_of(BLOCK) } else { size.next_multiple_of(4096) };
            if !mark(dest, len, physical) {
                SLOT_N[SN_OUTSIDE].fetch_add(1, Relaxed);
            }
        }
    });
}

/// The 4 KiB slots of `[at, at + len)` are of a virtual (or physical) chunk now; false if not in the views.
/// (`1`) A slot of virtual chunks only that holds a physical chunk now may lie under an alias guard armed with it
/// left writable: that CPU-view block's guard is given back, so the next asking finds it written and arms it
/// anew, by the classes as they are now.
fn mark(at: usize, len: usize, physical: bool) -> bool {
    let Some(masks) = SLOT_MASKS.get() else {
        return false;
    };
    let mut done = false;
    let mut rearm: Option<usize> = None;
    let mut a = at;
    while a < at + len {
        let Some((page, k)) = slot_of(a) else {
            break;
        };
        let (set, clear) = if physical { (1u32 << (16 + k), 1u32 << k) } else { (1u32 << k, 1u32 << (16 + k)) };
        let was = masks[page].fetch_update(Relaxed, Relaxed, |m| Some(m & !clear | set)).unwrap_or(0);
        stamp_tell(page);
        if physical && was >> k & 1 != 0 && was >> (16 + k) & 1 == 0 && rearm != Some(page) && slots_now() {
            rearm = Some(page);
            let block = VIEW_GEO[0].load(Relaxed) + page * BLOCK;
            crate::watch::exempt_opened(block, block + BLOCK);
        }
        done = true;
        a += 4096;
    }
    done
}

/// (`crate::watch`, the runtime unmapping or remapping `[at, at + len)` of either view) Its pages' classes go:
/// what is mapped there next is told anew (a page's first slot maps it fresh).
pub(crate) fn view_unmapped(at: usize, len: usize, mapped: bool) {
    let (Some(masks), Some(stamps)) = (SLOT_MASKS.get(), SLOT_STAMPS.get()) else {
        return;
    };
    let frame = crate::frame::current() as u32;
    let mut a = at / BLOCK * BLOCK;
    while a < at.saturating_add(len) {
        if let Some((page, _)) = slot_of(a) {
            // (Round 14) The game queues its mapping commands (0x14221bad0 appends `kind<<29 | page<<8 | n-1` to a
            // list that is carried out later), so a page's map comes after the allocator's success path told its
            // chunks (H-V1). Round 13 cleared the classes at every map: a fresh page lost the classes it had just
            // been told, and its metadata faulted as "no class told". A map keeps a tell made since the page's last
            // map or unmapping, and recent (`SLOT_KEEP_FRAMES`); an unmapping clears.
            // Each view's own events: a page mapped "both views" comes as a map of each.
            let view = 1 + usize::from(!(VIEW_GEO[0].load(Relaxed)..VIEW_GEO[0].load(Relaxed) + VIEW_GEO[2].load(Relaxed)).contains(&a));
            let event = SLOT_CLOCK.fetch_add(1, Relaxed) + 1;
            let told = stamps[page][0].load(Relaxed);
            let last = stamps[page][view].swap(event, Relaxed);
            let recent = frame.wrapping_sub(stamps[page][3].load(Relaxed)) <= SLOT_KEEP_FRAMES;
            if mapped && told > last && recent {
                if masks[page].load(Relaxed) != 0 {
                    SLOT_N[SN_KEPT].fetch_add(1, Relaxed);
                }
            } else if masks[page].swap(0, Relaxed) != 0 {
                SLOT_N[SN_CLEARED].fetch_add(1, Relaxed);
            }
        }
        a += BLOCK;
    }
}

/// (Round 14) The slots' event clock: tells and mapping changes, in order.
static SLOT_CLOCK: AtomicU32 = AtomicU32::new(0);
/// (Round 14) Per 64 KiB page of the views: the clock at its last tell, at its last map or unmapping in the CPU view
/// and in the GPU view, and the frame of its last tell.
static SLOT_STAMPS: OnceLock<Box<[[AtomicU32; 4]]>> = OnceLock::new();
/// (Round 14) How many frames a tell waits for its page's queued map.
const SLOT_KEEP_FRAMES: u32 = 8;

#[inline]
fn stamp_tell(page: usize) {
    if let Some(stamps) = SLOT_STAMPS.get() {
        stamps[page][0].store(SLOT_CLOCK.fetch_add(1, Relaxed) + 1, Relaxed);
        stamps[page][3].store(crate::frame::current() as u32, Relaxed);
    }
}

/// (`VICTORY_VIEW_SLOTS=1`, `crate::watch::protect_alias`) Of 64 KiB block `block` of the CPU view, the 4 KiB
/// pages to leave writable (a bit each): those of virtual chunks only. 0 for any other block, or with the switch
/// anything else.
pub(crate) fn alias_writable(block: usize) -> u16 {
    if !slots_now() || !CHUNKS_HOOKED.load(Relaxed) {
        return 0;
    }
    let at = block.wrapping_mul(BLOCK);
    let (cpu, len) = (VIEW_GEO[0].load(Relaxed), VIEW_GEO[2].load(Acquire));
    if len == 0 || !(cpu..cpu + len).contains(&at) {
        return 0;
    }
    let Some(m) = SLOT_MASKS.get().map(|masks| masks[(at - cpu) / BLOCK].load(Relaxed)) else {
        return 0;
    };
    (m & 0xffff & !(m >> 16)) as u16
}

/// (`crate::watch::protect_alias`, `1`) Counted: an alias block armed with `writable` of its pages left so.
pub(crate) fn alias_armed(writable: u16) {
    if writable == 0xffff {
        SLOT_N[SN_WHOLE].fetch_add(1, Relaxed);
    } else if writable != 0 {
        SLOT_N[SN_PART].fetch_add(1, Relaxed);
    }
    SLOT_N[SN_WRITABLE].fetch_add(u64::from(writable.count_ones()), Relaxed);
}

/// (`ledger::faulted`) A title write fault at `at` by `writer` (a ring entry's second word): counted by its page's
/// class if it lies in the CPU view.
#[inline]
pub(crate) fn slots_fault(at: usize, writer: u64) {
    if view_slots() == OFF {
        return;
    }
    let (cpu, len) = (VIEW_GEO[0].load(Relaxed), VIEW_GEO[2].load(Acquire));
    if len == 0 || !(cpu..cpu + len).contains(&at) {
        return;
    }
    let class = slot_class(at) as usize;
    SLOT_N[SN_FAULTS + [2, 0, 1][class]].fetch_add(1, Relaxed);
    if class != SLOT_VIRTUAL as usize && writer & IN_TITLE == 0 {
        SLOT_N[SN_FAULTS_OUTSIDE].fetch_add(1, Relaxed);
    }
    if class == SLOT_NONE as usize {
        count_writer(2, writer);
    } else if class == SLOT_PHYSICAL as usize {
        count_writer(3, writer);
    }
}

/// Of the sized host copies (title buffers, not windows) over the views: 4 KiB pages of virtual chunks only they
/// cover (0 expected: no GPU access names a CPU object), and the first few.
fn spans_over_virtual() -> (u64, Vec<String>) {
    let len = VIEW_GEO[2].load(Acquire);
    let Some(masks) = SLOT_MASKS.get().filter(|_| len != 0) else {
        return (0, Vec::new());
    };
    let (cpu, gpu) = (VIEW_GEO[0].load(Relaxed), VIEW_GEO[1].load(Relaxed));
    let (mut pages, mut first) = (0u64, Vec::new());
    for (start, bytes, window) in crate::shadow::spans() {
        if window {
            continue;
        }
        let (s, e) = (start as usize, (start + bytes) as usize);
        for base in [cpu, gpu] {
            let (a, b) = (s.max(base), e.min(base + len));
            if a >= b {
                continue;
            }
            let mut at = a & !0xfff;
            while at < b {
                let off = at - base;
                let m = masks[off / BLOCK].load(Relaxed);
                let k = off % BLOCK / 4096;
                if m >> k & 1 != 0 && m >> (16 + k) & 1 == 0 {
                    pages += 1;
                    if first.len() < 4 {
                        first.push(format!("{at:#x} (copy {start:#x}+{bytes:#x})"));
                    }
                }
                at += 4096;
            }
        }
    }
    (pages, first)
}

/// The slots' line, every five seconds (with `VICTORY_VIEW_SLOTS`).
fn slots_line() {
    if view_slots() == OFF {
        return;
    }
    let v: [u64; 15] = std::array::from_fn(|i| SLOT_N[i].swap(0, Relaxed));
    let now = crate::frame::current();
    let frames = now.saturating_sub(SLOT_FRAME_AT.swap(now, Relaxed)).max(1) as f64;
    let classed = SLOT_MASKS.get().map_or(0, |m| m.iter().filter(|x| x.load(Relaxed) != 0).count());
    let (over, first) = spans_over_virtual();
    let writers = |t: usize| -> String {
        let w: Vec<String> = top(t).into_iter().take(8).map(|(w, k)| format!("{} x{k}", writer_name(w))).collect();
        if w.is_empty() { "none".to_string() } else { w.join(", ") }
    };
    tracing::info!(
        "view slots (VICTORY_VIEW_SLOTS={}, on in this phase {}, H-V1 hooked {}; round 14: per frame over {frames:.0} frames), last 5 s: {} resource          maps told; chunks small virtual {}, small physical {}, large virtual {}, large physical {}, outside the views {}; 64 KiB          view pages with a class now {}, cleared (unmapped, or mapped with no tell since) {}, kept by a queued map after their tell          {}; CPU-view write faults per frame in pages of virtual chunks only {:.1} (metadata), with a physical chunk {:.1}, with no          class told {:.1} (of these two, outside the title {:.1}); writers in pages of a physical chunk: {}; writers in pages with          no class: {}; sized copies' 4 KiB pages over virtual chunks only {} (0 expected){}; (1) alias blocks armed in part {},          whole blocks left writable {}, 4 KiB pages left writable {}; 4 KiB protection on a view of a runtime section: {}",
        if view_slots() == ON { "1" } else { "verify" },
        slots_now(),
        CHUNKS_HOOKED.load(Relaxed),
        v[SN_MAPS],
        v[SN_CHUNKS],
        v[SN_CHUNKS + 1],
        v[SN_CHUNKS + 2],
        v[SN_CHUNKS + 3],
        v[SN_OUTSIDE],
        classed,
        v[SN_CLEARED],
        v[SN_KEPT],
        v[SN_FAULTS] as f64 / frames,
        v[SN_FAULTS + 1] as f64 / frames,
        v[SN_FAULTS + 2] as f64 / frames,
        v[SN_FAULTS_OUTSIDE] as f64 / frames,
        writers(3),
        writers(2),
        over,
        if first.is_empty() { String::new() } else { format!(", e.g. {}", first.join(", ")) },
        v[SN_PART],
        v[SN_WHOLE],
        v[SN_WRITABLE],
        RUNTIME_TEST.get().copied().unwrap_or("not run (no runtime view seen yet)"),
    );
}

/// (`victory-hle`'s physical memory, `ledger::runtime_view`) The runtime mapped section `handle` at `offset` into
/// a view: once, with `VICTORY_VIEW_SLOTS`, a view of our own of the same 64 KiB of the same section, mapped as
/// the runtime maps (over a placeholder), has its second 4 KiB made read-only and its regions asked, then goes.
/// Nothing the title sees changes (its own views are not touched).
pub(crate) fn runtime_view(handle: usize, offset: u64) {
    use windows_sys::Win32::System::Memory::{
        MEM_PRESERVE_PLACEHOLDER, MEM_RELEASE, MEM_REPLACE_PLACEHOLDER, MEM_RESERVE, MEM_RESERVE_PLACEHOLDER, MEMORY_BASIC_INFORMATION,
        MapViewOfFile3, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE, UnmapViewOfFile2, VirtualAlloc2, VirtualFree, VirtualProtect,
        VirtualQuery,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if view_slots() == OFF || RUNTIME_TEST.get().is_some() || handle == 0 {
        return;
    }
    // SAFETY: a placeholder and a view of our own, released before the return; the section's pages are only read
    // about (`VirtualQuery`).
    let answer = unsafe {
        let process = GetCurrentProcess();
        let place = VirtualAlloc2(process, std::ptr::null(), BLOCK, MEM_RESERVE | MEM_RESERVE_PLACEHOLDER, PAGE_NOACCESS, std::ptr::null_mut(), 0);
        if place.is_null() {
            "no placeholder could be made"
        } else {
            let view = MapViewOfFile3(handle as _, process, place, offset / BLOCK as u64 * BLOCK as u64, BLOCK, MEM_REPLACE_PLACEHOLDER, PAGE_READWRITE, std::ptr::null_mut(), 0);
            let at = view.Value as usize;
            if at == 0 {
                VirtualFree(place, 0, MEM_RELEASE);
                "no view of the runtime's section could be mapped"
            } else {
                let mut old = 0u32;
                let changed = VirtualProtect((at + 4096) as *const _, 4096, PAGE_READONLY, &mut old) != 0;
                let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
                let asked = VirtualQuery((at + 4096) as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) != 0;
                let result = if !changed {
                    "refused: VirtualProtect failed on 4 KiB of the view"
                } else if asked && info.Protect == PAGE_READONLY && info.RegionSize == 4096 && info.BaseAddress as usize == at + 4096 {
                    "works: one 4 KiB page of the view changed alone"
                } else {
                    "unclear: the view's regions did not split at 4 KiB"
                };
                UnmapViewOfFile2(process, view, MEM_PRESERVE_PLACEHOLDER);
                VirtualFree(place, 0, MEM_RELEASE);
                result
            }
        }
    };
    if RUNTIME_TEST.set(answer).is_ok() {
        tracing::info!(result = answer, "told: 4 KiB protection on a view of the runtime's own physical section (VICTORY_VIEW_SLOTS)");
    }
}

/// H-V1: the pattern (48 bytes, one hit at 0x14014c7e5 in this build), the patch's offset in it, and the
/// instructions it replaces there: `mov [rsi+8], rax; mov sil, 1` (7 bytes; the jumps nearby land at
/// 0x14014c7fc and 0x14014c807, outside them).
const CHUNKS_PATTERN: &str =
    "48 8B 05 ?? ?? ?? ?? 48 39 05 ?? ?? ?? ?? 73 07 48 89 05 ?? ?? ?? ?? 48 8B 46 18 48 89 46 08 40 B6 01 48 8D 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 89 F0";
const CHUNKS_PATCH: usize = 0x1b;
const CHUNKS_REPLACED: [u8; 7] = [0x48, 0x89, 0x46, 0x08, 0x40, 0xb6, 0x01];
/// The words of the told page H-V1's stub uses (after the entry hooks' six).
const W_CHUNKS: usize = 6;
const W_CHUNKS_RESUME: usize = 7;

/// H-V1's stub (`0x14014c800` jumps here, inside the allocator's frame: `rsp` 16-aligned, its 0x20 home area
/// free, the volatile registers dead after the patch): the replaced `mov [rsi+8], rax`, `told(rsi)` (the resource
/// map), the replaced `mov sil, 1`, and back by `push [resume]; ret` (not `jmp [resume]`, which an unwind takes for
/// a leaf's epilogue; at the `ret` the return address it finds is the allocator's own, behind the patch). Its unwind
/// information has no codes and chains to the allocator's. Placed `at` bytes into the page.
pub(super) fn chunks_stub(at: usize, call: usize, resume: usize) -> Vec<u8> {
    // stub-bytes-begin: chunks
    let mut code: Vec<u8> = vec![
        0x48, 0x89, 0x46, 0x08, // 00 mov [rsi+8], rax
        0x48, 0x89, 0xf1, // 04 mov rcx, rsi
        0xff, 0x15, 0, 0, 0, 0, // 07 call [rip+call]
        0x40, 0xb6, 0x01, // 0d mov sil, 1
        0xff, 0x35, 0, 0, 0, 0, // 10 push [rip+resume]
        0xc3, // 16 ret
    ];
    // stub-bytes-end
    for (disp, next, word) in [(0x09, 0x0d, call), (0x12, 0x16, resume)] {
        let d = (crate::pooltable::STUB_PAGE + 8 * word) as i64 - (at + next) as i64;
        code[disp..disp + 4].copy_from_slice(&(d as i32).to_le_bytes());
    }
    code
}

/// The function entry holding `at` in the title's image, as (begin, end, unwind information) relative to `base`
/// (our stub page, below the image), for a chained entry; `None` if there is none or it does not fit.
fn parent_function(at: usize, base: usize) -> Option<[u32; 3]> {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlLookupFunctionEntry;
    let mut image = 0u64;
    // SAFETY: a lookup in the loaded images' function tables; nothing is written but `image`.
    let entry = unsafe { RtlLookupFunctionEntry(at as u64, &mut image, std::ptr::null_mut()) };
    if entry.is_null() || image == 0 {
        return None;
    }
    // SAFETY: the entry the lookup returned, in the image's exception directory.
    let (begin, end, unwind) = unsafe { ((*entry).BeginAddress as usize, (*entry).EndAddress as usize, (*entry).Anonymous.UnwindInfoAddress as usize) };
    let image = image as usize;
    if !(image + begin <= at && at < image + end) || image + begin < base {
        return None;
    }
    let rel = |rva: usize| u32::try_from(image + rva - base).ok();
    Some([rel(begin)?, rel(end)?, rel(unwind)?])
}

// ---- The checks.

const T_TOLD: usize = 0;
const T_TOLD_BYTES: usize = 1;
const T_FOUND: usize = 2;
const T_FIRST: usize = 3;
const T_OURS: usize = 4;
const T_HANDOUT: usize = 5;
const T_HOOK: usize = 6;
const T_LATE_IN_HOLD: usize = 7;
const T_LATE: usize = 8;
const T_MISSED: usize = 9;
const T_RENOTED: usize = 10;
const T_FAULTS: usize = 11;
const T_FAULTS_OURS: usize = 12;
/// (Round 13, `VICTORY_VIEW_SLOTS`) View faults in a 4 KiB page that holds only resource virtual chunks (CPU
/// objects): metadata, not set as the block's fault.
const T_META: usize = 13;
/// (Round 13, `VICTORY_VIEW_SLOTS`) Missed view blocks whose last writer lies outside the title (Bink's decode):
/// their tell is the plane flush's, pending, not counted missed.
const T_PENDING: usize = 14;
const TC: usize = 15;
/// Per mode (D and E's: 0 off, 1 on) and class.
static NT: [[[AtomicU64; TC]; NCLASS]; 2] = [const { [const { [const { AtomicU64::new(0) }; TC] }; NCLASS] }; 2];
/// The census: per mode and kind of memory, calls, 64 KiB pages asked, 4 KiB pages found.
static CENSUS: [[[AtomicU64; 3]; 8]; 2] = [const { [const { [const { AtomicU64::new(0) }; 3] }; 8] }; 2];
static FRAMES_T: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static LAST_FRAME_T: AtomicU64 = AtomicU64::new(0);

#[inline]
fn mode() -> usize {
    usize::from(wide::on())
}

/// What a look at part `p` of `r` at drain `now` finds: its counter, or `None` for a miss.
fn judge(r: &Region, p: usize, now: u32) -> Option<usize> {
    let prev = r.checked[p].swap(now, Relaxed);
    if prev == 0 {
        return Some(T_FIRST);
    }
    let told = r.told[p].load(Relaxed);
    if told > prev {
        return Some(match r.src[p].load(Relaxed) {
            SRC_HANDOUT | SRC_SUBMITTED => T_HANDOUT,
            SRC_HOOK | SRC_HOOK_BEFORE | SRC_EXACT => T_HOOK,
            _ => T_OURS,
        });
    }
    if told != 0 && now <= told + hold() as u32 {
        return Some(T_LATE_IN_HOLD);
    }
    None
}

/// Misses, per class: by 16 MiB of address (count, a sample address).
static MISSES: Mutex<[Option<HashMap<usize, (u64, usize)>>; NCLASS]> = Mutex::new([None, None, None, None]);
/// (Views, descriptors) Missed blocks with a title fault since their last look, by class and writer.
static WRITERS: Mutex<Option<HashMap<(usize, u64), u64>>> = Mutex::new(None);

fn missed(class: usize, at: usize, late: bool) {
    NT[mode()][class][if late { T_LATE } else { T_MISSED }].fetch_add(1, Relaxed);
    let mut m = MISSES.lock().unwrap_or_else(|e| e.into_inner());
    let e = m[class].get_or_insert_with(HashMap::new).entry(at >> 24).or_insert((0, at));
    e.0 += 1;
}

/// (`crate::watch::kernel_written`) The kernel was asked about `[start, start + len)`
/// and found the 4 KiB pages at `found` written.
pub(crate) fn kernel_found(start: usize, len: usize, found: &[usize]) {
    let began = std::time::Instant::now();
    let m = mode();
    let kind = region(start).map_or(OTHER, |r| r.sub as usize);
    let c = &CENSUS[m][kind];
    c[0].fetch_add(1, Relaxed);
    c[1].fetch_add((len >> 16) as u64, Relaxed);
    c[2].fetch_add(found.len() as u64, Relaxed);
    let now = TOLD_NO.load(Relaxed) as u32;
    let mut last: Option<&'static Region> = None;
    for &at in found {
        let r = match last.filter(|r| (r.start..r.end).contains(&at)) {
            Some(r) => r,
            None => match region(at) {
                Some(r) => {
                    last = Some(r);
                    r
                }
                None => {
                    // (Round 26, `VICTORY_TOLD_CACHED=verify`) The title's cached GPU memory: judged against our tells.
                    super::wide::cached_found(at, now);
                    continue;
                }
            },
        };
        let class = CLASS_OF[r.sub as usize];
        if r.shift != 12 {
            continue;
        }
        let p = (at - r.start) >> r.shift;
        NT[m][class][T_FOUND].fetch_add(1, Relaxed);
        // (Round 26, `VICTORY_TOLD_WC3=verify`) What mode 3 would have noted, against what this asking found.
        if class == 1 && asked_t().wc3 == VERIFY {
            v3_judge(at, now);
        }
        // (Round 13) The journal-fed classes' own askings (their net, `VICTORY_TOLD_WC=2`'s): judged apart too.
        let fed = FED_ASKING.with(std::cell::Cell::get);
        match judge(r, p, now) {
            Some(k) => {
                NT[m][class][k].fetch_add(1, Relaxed);
                if fed {
                    let v = match k {
                        T_FIRST => 0,
                        T_OURS => 1,
                        T_HANDOUT => 2,
                        T_HOOK => 3,
                        _ => 4,
                    };
                    FED_V[m][v].fetch_add(1, Relaxed);
                }
            }
            // (Round 14) A playing movie's plane, written by Bink's decode before its set's flush tells it: pending.
            None if class == 1 && bink_plane(at, 4096) => {
                NT[m][class][T_PENDING].fetch_add(1, Relaxed);
                if fed {
                    FED_V[m][7].fetch_add(1, Relaxed);
                }
            }
            // (Round 33, `VICTORY_TOLD_WC_LIVE_WINDOWS=1`) In a lock window open now (read live): the unlock tells it.
            None if class == 1 && live_windows() && window_live(at) => {
                LOCK_N[L_FOUND_OPEN].fetch_add(1, Relaxed);
                LIVE_N[usize::from(FED_ASKING.with(std::cell::Cell::get))].fetch_add(1, Relaxed);
            }
            None => {
                let told = r.told[p].load(Relaxed);
                missed(class, at, told != 0);
                late_seen(class, at, r.src[p].load(Relaxed), now.saturating_sub(told), told != 0);
                if fed {
                    FED_V[m][if told != 0 { 5 } else { 6 }].fetch_add(1, Relaxed);
                }
                // (Round 16) Written with no tell since its last look: a kept-pointer writer or a lock window open
                // across submissions. From now on its block is asked at every drain.
                // (Round 18) With the retained set asked by the submissions that bind it, any asking's find counts
                // (a submission's asking joined across wc memory resets it too: the drain would never see it). A find
                // in a lock window open now (or one the drain asks as it closes) is no miss: the window's blocks are
                // asked while it is open, its unlock tells them, and the drain after asks them once.
                let binders = binders_mode() && FED_ON[1].load(Relaxed) && ask_cause() == CAUSE_OLD;
                // (Round 26) Mode 3: the net's and the sweep's misses (0 is the goal), by their cause.
                if class == 1 && fed && wc3_on() {
                    W3[W3_NET_MISS].fetch_add(1, Relaxed);
                    if told != 0 {
                        W3[W3_NET_MISS_TOLD].fetch_add(1, Relaxed);
                    }
                    miss_sample(at);
                }
                if class == 1 && asked_t().wc_ask && (fed || binders) {
                    if CLOSE_ASKING.with(std::cell::Cell::get) || open_block(at / BLOCK) {
                        LOCK_N[L_FOUND_OPEN].fetch_add(1, Relaxed);
                    } else {
                        probe_wanted(at);
                        retained_add(at, at + 1, R_FOUND);
                    }
                }
            }
        }
    }
    // (Round 11) Only with the census: its VirtualQuery walks the page tables to the region's end (round
    // 10's regression: ~8 ms an asking inside the title's big allocations, 160 ms a frame).
    if kind == OTHER && asked_t().census {
        by_allocation(start, len, found.len());
    }
    SELF_NS[0].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
}

/// (Round 11) The self-check: ns in told code since the last line (kernel_found, guard_found, the
/// drain's told work, tells), all threads.
static SELF_NS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// (`crate::watch::guard`) The guards found `blocks` (64 KiB numbers) written.
pub(crate) fn guard_found(blocks: &[usize]) {
    if N_T.load(Acquire) == 0 {
        return;
    }
    let began = std::time::Instant::now();
    let _timed = Timed(&SELF_NS[1], began);
    let (m, now) = (mode(), TOLD_NO.load(Relaxed) as u32);
    for &b in blocks {
        let at = b.wrapping_mul(BLOCK);
        let Some(r) = region(at).filter(|r| r.shift == 16) else {
            continue;
        };
        let class = CLASS_OF[r.sub as usize];
        let p = (at - r.start) >> r.shift;
        let fault = r.fault[p].swap(0, Relaxed);
        NT[m][class][T_FOUND].fetch_add(1, Relaxed);
        match judge(r, p, now) {
            Some(k) => {
                NT[m][class][k].fetch_add(1, Relaxed);
            }
            None if fault == 0 => {
                // Not clean with no write seen since: a block resting open, or opened through another view.
                NT[m][class][T_RENOTED].fetch_add(1, Relaxed);
            }
            // (Round 13, `VICTORY_VIEW_SLOTS`) Written last by code outside the title (Bink's decode threads): its
            // tell is the plane flush's, after the decode; pending, not missed.
            None if class == VIEWS_C && (view_slots() != OFF && fault & IN_TITLE == 0 || bink_plane(at, BLOCK)) => {
                NT[m][class][T_PENDING].fetch_add(1, Relaxed);
            }
            None => {
                missed(class, at, r.told[p].load(Relaxed) != 0);
                *WRITERS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).entry((class, fault)).or_insert(0) += 1;
            }
        }
    }
}

/// Faults by writer, open addressing (the writer with bit 61 set, count):
/// the CPU view's, and the descriptors'.
const WRITER_SLOTS: usize = 1024;
/// (Round 13) A third table: the CPU view's faults outside virtual chunks (`VICTORY_VIEW_SLOTS`).
/// (Round 14) Table 2 holds the faults in pages with no class told, table 3 those in pages of a physical chunk.
static FAULT_WRITERS: [[[AtomicU64; 2]; WRITER_SLOTS]; 4] = [const { [const { [AtomicU64::new(0), AtomicU64::new(0)] }; WRITER_SLOTS] }; 4];
static WRITERS_FULL: AtomicU64 = AtomicU64::new(0);
/// The 4 KiB pages of the last CPU-view faults (their GPU-view twins'), for
/// whether a copy's span holds them.
const PAGE_SAMPLES: usize = 4096;
static FAULT_PAGES: [[AtomicU64; 2]; PAGE_SAMPLES] = [const { [AtomicU64::new(0), AtomicU64::new(0)] }; PAGE_SAMPLES];
static FAULT_PAGE_AT: AtomicUsize = AtomicUsize::new(0);

fn count_writer(table: usize, writer: u64) {
    let key = writer | 1 << 61;
    let mut i = (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 54) as usize % WRITER_SLOTS;
    for _ in 0..16 {
        let slot = &FAULT_WRITERS[table][i];
        match slot[0].compare_exchange(0, key, Relaxed, Relaxed) {
            Ok(_) => {
                slot[1].fetch_add(1, Relaxed);
                return;
            }
            Err(k) if k == key => {
                slot[1].fetch_add(1, Relaxed);
                return;
            }
            Err(_) => i = (i + 1) % WRITER_SLOTS,
        }
    }
    WRITERS_FULL.fetch_add(1, Relaxed);
}

/// (`ledger::faulted`, the fault handler) A title write fault at `at` by
/// `writer` (a ring entry's second word), in a view or the descriptors: noted
/// in its block (and the other view's), counted by writer. Atomics only.
#[inline]
pub(crate) fn fault(at: usize, writer: u64) {
    if N_T.load(Acquire) == 0 {
        return;
    }
    let Some(r) = region(at).filter(|r| r.shift == 16) else {
        return;
    };
    let class = CLASS_OF[r.sub as usize];
    let p = (at - r.start) >> r.shift;
    let other = partner(r);
    // (Round 15, `VICTORY_TOLD_VIEWS=1`) A guard fault in the told views: a guard left from before the switch (or
    // armed by a path that missed the switch). The write is told, held a drain, so the journal has it.
    if class == VIEWS_C && FED_ON[2].load(Relaxed) {
        VIEWS_N[V_FAULTS].fetch_add(1, Relaxed);
        tell(at & !(BLOCK - 1), BLOCK, SRC_OURS);
    }
    // (Round 13, `VICTORY_VIEW_SLOTS`) A write into a page of resource virtual chunks (CPU objects) is
    // metadata by construction: counted, not the block's fault.
    if class == VIEWS_C && slot_class(at) == SLOT_VIRTUAL {
        NT[mode()][class][T_META].fetch_add(1, Relaxed);
    } else {
        r.fault[p].store(writer, Relaxed);
        if let Some(o) = other.filter(|o| p < o.fault.len()) {
            o.fault[p].store(writer, Relaxed);
        }
    }
    NT[mode()][class][if writer & IN_TITLE != 0 { T_FAULTS } else { T_FAULTS_OURS }].fetch_add(1, Relaxed);
    // (Round 28A) In ring entry 0's copy: told within the hold (the ring stub's allocation tells), or not.
    if (E0_COPY[0].load(Relaxed)..E0_COPY[1].load(Relaxed)).contains(&at) {
        E0_N[2].fetch_add(1, Relaxed);
        let told = r.told[p].load(Relaxed) as u64;
        let now = TOLD_NO.load(Relaxed);
        E0_N[if told != 0 && told + super::hold() as u64 > now { 3 } else { 4 }].fetch_add(1, Relaxed);
    }
    if r.sub == VIEW_CPU {
        count_writer(0, writer);
        let twin = other.map_or(0, |o| o.start + (at - r.start));
        let i = FAULT_PAGE_AT.fetch_add(1, Relaxed) % PAGE_SAMPLES;
        FAULT_PAGES[i][0].store((at & !0xfff) as u64, Relaxed);
        FAULT_PAGES[i][1].store((twin & !0xfff) as u64, Relaxed);
    } else if class == DESC_C && writer & IN_TITLE != 0 {
        count_writer(1, writer);
    }
}

const KINDS: [&str; 6] = [
    "atomic (lock or xchg)",
    "plain store at a small offset",
    "plain store",
    "data (SIMD or rep)",
    "other",
    "outside the title",
];

/// The kind of store at `writer` (a ring entry's second word), from its bytes.
fn store_kind(writer: u64) -> usize {
    if writer & IN_TITLE == 0 {
        return 5;
    }
    let (image, end) = crate::loadmeter::title_range();
    let at = image + (writer & 0xffff_ffff) as usize;
    if at + 16 > end {
        return 4;
    }
    // SAFETY: the title's code, inside its image.
    let b: [u8; 16] = unsafe { (at as *const [u8; 16]).read_unaligned() };
    let (mut i, mut lock, mut rep) = (0, false, false);
    while i < 6 {
        match b[i] {
            0xf0 => lock = true,
            0xf2 | 0xf3 => rep = true,
            0x66 | 0x2e | 0x36 | 0x3e | 0x26 | 0x64 | 0x65 | 0x67 | 0x40..=0x4f => {}
            _ => break,
        }
        i += 1;
    }
    let op = b[i];
    if lock || op == 0x86 || op == 0x87 {
        return 0;
    }
    if rep && matches!(op, 0xa4 | 0xa5 | 0xaa | 0xab) || matches!(op, 0xc4 | 0xc5 | 0x62) {
        return 3;
    }
    if op == 0x0f {
        return if matches!(b[i + 1], 0x11 | 0x13 | 0x17 | 0x29 | 0x2b | 0x7f | 0xd6 | 0xe7 | 0xc3) { 3 } else { 4 };
    }
    if matches!(op, 0x88 | 0x89 | 0xc6 | 0xc7) {
        let modrm = b[i + 1];
        let rm = modrm & 7;
        let disp_at = i + 2 + usize::from(rm == 4 && modrm >> 6 != 3);
        let small = match modrm >> 6 {
            0 => rm != 5,
            1 => b[disp_at] < 0x80,
            2 => u32::from_le_bytes([b[disp_at], b[disp_at + 1], b[disp_at + 2], b[disp_at + 3]]) < 0x100,
            _ => false,
        };
        return if small { 1 } else { 2 };
    }
    4
}

/// (Each drain, before anything else of the ledger's) The frames since the
/// drain before, the registrations and hooks, the net, and the lines every
/// five seconds.
/// (Round 14) The told classes' own drain number, counted at every drain ([`tick`]). Round 13 read the ledger's
/// `DRAIN_NO`, which does not move without `VICTORY_LEDGER`: every look then took drain 0 for its stamp, so the views
/// verify (run with no ledger) judged every block it found as a first look.
static TOLD_NO: AtomicU64 = AtomicU64::new(0);

/// (Round 26) The drain number now (tells stamp the next one).
pub(super) fn drain_now() -> u32 {
    TOLD_NO.load(Relaxed) as u32
}

pub(super) fn tick(frame: u64) {
    if !any() {
        return;
    }
    TOLD_NO.fetch_add(1, Relaxed);
    let _timed = Timed(&SELF_NS[2], std::time::Instant::now());
    let last = LAST_FRAME_T.swap(frame, Relaxed);
    if last != 0 {
        FRAMES_T[mode()].fetch_add(frame.saturating_sub(last), Relaxed);
    }
    register_views();
    register_slot_views();
    register_descriptors();
    install_hooks();
    // (Round 15) The views store stubs' bitmaps, and what they marked (told before `feed` notes the tells).
    views_bits_arm();
    views_bits_drain();
    feed(frame);
    static TIMES: Mutex<Option<(std::time::Instant, std::time::Instant)>> = Mutex::new(None);
    let mut times = TIMES.lock().unwrap_or_else(|e| e.into_inner());
    let (lines_at, net_at) = times.get_or_insert_with(|| (std::time::Instant::now(), std::time::Instant::now()));
    let (due_lines, due_net) = (lines_at.elapsed().as_secs() >= 5, net_at.elapsed().as_secs() >= 1);
    if due_lines {
        *lines_at = std::time::Instant::now();
    }
    if due_net {
        *net_at = std::time::Instant::now();
    }
    drop(times);
    if due_net && checking(DESC_C) {
        net();
    }
    if due_lines {
        lines();
        slots_line();
    }
}

/// (Round 15) The loaded module (and offset) holding an address whose low 32 bits are `low`, if exactly one does.
fn module_of_low32(low: u32) -> Option<String> {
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
    }
    let mut modules = vec![0usize; 1024];
    let mut needed = 0u32;
    // SAFETY: plain queries of this process into buffers of ours, sized as passed.
    unsafe {
        let me = GetCurrentProcess();
        if K32EnumProcessModules(me, modules.as_mut_ptr(), (modules.len() * 8) as u32, &mut needed) == 0 {
            return None;
        }
        modules.truncate((needed as usize / 8).min(1024));
        let mut hits = Vec::new();
        for &m in &modules {
            let mut info = ModuleInfo { base: 0, size: 0, entry: 0 };
            if K32GetModuleInformation(me, m, &mut info, size_of::<ModuleInfo>() as u32) == 0 {
                continue;
            }
            let (a, b) = (info.base, info.base + info.size as usize);
            for hi in [a >> 32, (a >> 32) + 1] {
                let at = hi << 32 | low as usize;
                if (a..b).contains(&at) {
                    hits.push((m, at - a));
                }
            }
        }
        if hits.len() != 1 {
            return None;
        }
        let (m, off) = hits[0];
        let mut name = [0u16; 260];
        let n = K32GetModuleBaseNameW(me, m, name.as_mut_ptr(), name.len() as u32) as usize;
        Some(format!("{}+{off:#x}", String::from_utf16_lossy(&name[..n.min(260)])))
    }
}

fn writer_name(writer: u64) -> String {
    let w = writer & 0xffff_ffff;
    if writer & IN_TITLE == 0 {
        // (Round 15) With the module it lies in, where one loaded module holds an address with those low 32 bits
        // (the rings keep 32 bits of a writer outside the title).
        match module_of_low32(w as u32) {
            Some(name) => format!("outside the title ({w:#x}: {name})"),
            None => format!("outside the title ({w:#x})"),
        }
    } else if w == 0x4fb_05b8 {
        "+0x4fb05b8 (the A free list's link, bookkeeping)".to_string()
    } else {
        format!("+{w:#x}")
    }
}

fn top(table: usize) -> Vec<(u64, u64)> {
    let mut all: Vec<(u64, u64)> = Vec::new();
    for slot in &FAULT_WRITERS[table] {
        let k = slot[1].swap(0, Relaxed);
        if k != 0 {
            all.push((slot[0].load(Relaxed) & !(1 << 61), k));
        }
    }
    all.sort_unstable_by(|a, b| b.1.cmp(&a.1));
    all
}

/// Of the sampled CPU-view fault pages: (on pages a copy's span holds, CPU or GPU side; on pages none holds).
fn pages_covered() -> (u64, u64) {
    let n = FAULT_PAGE_AT.swap(0, Relaxed).min(PAGE_SAMPLES);
    if n == 0 {
        return (0, 0);
    }
    let mut spans: Vec<(u64, u64)> = crate::shadow::spans().into_iter().map(|(s, l, _)| (s, s + l)).collect();
    spans.sort_unstable();
    // Their union, apart and in order.
    let mut union: Vec<(u64, u64)> = Vec::with_capacity(spans.len());
    for (a, b) in spans {
        match union.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => union.push((a, b)),
        }
    }
    let held = |page: u64| page != 0 && {
        let i = union.partition_point(|s| s.0 < page + 4096);
        i > 0 && union[i - 1].1 > page
    };
    let (mut yes, mut no) = (0, 0);
    for slot in &FAULT_PAGES[..n] {
        if held(slot[0].load(Relaxed)) || held(slot[1].load(Relaxed)) {
            yes += 1;
        } else {
            no += 1;
        }
    }
    (yes, no)
}

/// The lines, every five seconds: the census, and one a class checked.
fn lines() {
    fed_lines();
    // (Round 26) wc mode 3's line, or its verify's.
    wc3_line();
    let mut cpu_all = top(0);
    let mut desc_all = top(1);
    let (covered, uncovered) = pages_covered();
    let net: [u64; 5] = std::array::from_fn(|i| NET[i].swap(0, Relaxed));
    for m in 0..2 {
        let frames = FRAMES_T[m].swap(0, Relaxed);
        let f = frames.max(1) as f64;
        let census: [[u64; 3]; 8] = std::array::from_fn(|k| std::array::from_fn(|i| CENSUS[m][k][i].swap(0, Relaxed)));
        let n: [[u64; TC]; NCLASS] = std::array::from_fn(|c| std::array::from_fn(|i| NT[m][c][i].swap(0, Relaxed)));
        if frames == 0 && census.iter().flatten().all(|&v| v == 0) {
            continue;
        }
        if asked_t().census {
            let kinds: Vec<String> = (0..8)
                .filter(|&k| census[k][0] != 0)
                .map(|k| format!("{} {:.1} askings, {:.1} MiB, {:.0} pages found", SUBS[k], census[k][0] as f64 / f, census[k][1] as f64 / 16.0 / f, census[k][2] as f64 / f))
                .collect();
            let who: Vec<String> = (0..2)
                .map(|c| {
                    format!(
                        "{} found {:.0} (ours {:.0}, the title in blocks handed to it {:.0}, through a hooked writer {:.0}, unknown {:.0}, \
                         first looks {:.0})",
                        CLASSES[c],
                        n[c][T_FOUND] as f64 / f,
                        n[c][T_OURS] as f64 / f,
                        n[c][T_HANDOUT] as f64 / f,
                        n[c][T_HOOK] as f64 / f,
                        (n[c][T_MISSED] + n[c][T_LATE] + n[c][T_LATE_IN_HOLD]) as f64 / f,
                        n[c][T_FIRST] as f64 / f
                    )
                })
                .collect();
            tracing::info!(
                "ask census (D and E's mode {m}), {frames} frames, per frame: {}; who wrote the pages found: {}",
                if kinds.is_empty() { "none".to_string() } else { kinds.join("; ") },
                who.join("; ")
            );
        }
        let mut misses = MISSES.lock().unwrap_or_else(|e| e.into_inner());
        let writers: Vec<((usize, u64), u64)> =
            if frames != 0 { WRITERS.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default().into_iter().collect() } else { Vec::new() };
        for c in 0..NCLASS {
            if !checking(c) {
                continue;
            }
            let mut by: Vec<(usize, (u64, usize))> = misses[c].take().unwrap_or_default().into_iter().collect();
            by.sort_unstable_by(|a, b| b.1.0.cmp(&a.1.0));
            let most: Vec<String> = by.iter().take(8).map(|(_, (k, at))| format!("{:#x}+16 MiB x{k} (e.g. {at:#x})", at >> 24 << 24)).collect();
            let relevant = n[c][T_MISSED] + n[c][T_LATE];
            let unit = if c >= VIEWS_C { "64 KiB blocks found written by the guards" } else { "4 KiB pages found written by the kernel" };
            let mut extra = String::new();
            if c >= VIEWS_C {
                let mut mine: Vec<(u64, u64)> = writers.iter().filter(|w| w.0.0 == c).map(|w| (w.0.1, w.1)).collect();
                mine.sort_unstable_by(|a, b| b.1.cmp(&a.1));
                let top_missed: Vec<String> = mine.iter().take(10).map(|&(w, k)| format!("{} x{k}", writer_name(w))).collect();
                extra = format!(
                    "; {:.1} blocks re-noted with no fault since (resting or opened through another view); title write faults {:.1}, \
                     ours {:.1}; top missed writers: {}; (VICTORY_VIEW_SLOTS) faults in pages of virtual chunks only (metadata, \
                     not the block's) {:.1}, missed blocks written last outside the title (Bink: its tell is the plane flush, \
                     pending) {:.1}",
                    n[c][T_RENOTED] as f64 / f,
                    n[c][T_FAULTS] as f64 / f,
                    n[c][T_FAULTS_OURS] as f64 / f,
                    if top_missed.is_empty() { "none".to_string() } else { top_missed.join(", ") },
                    n[c][T_META] as f64 / f,
                    n[c][T_PENDING] as f64 / f,
                );
            }
            if c == 1 {
                extra = format!("; pending (round 14: a playing movie's plane found before its set's flush) {:.1}", n[c][T_PENDING] as f64 / f);
            }
            if c == VIEWS_C && frames != 0 {
                let cpu: Vec<(u64, u64, usize)> = std::mem::take(&mut cpu_all).into_iter().map(|(w, k)| (w, k, store_kind(w))).collect();
                let mut by_kind = [0u64; 6];
                for &(_, k, kind) in &cpu {
                    by_kind[kind] += k;
                }
                let kinds: Vec<String> = (0..6).filter(|&i| by_kind[i] != 0).map(|i| format!("{} {:.1}", KINDS[i], by_kind[i] as f64 / f)).collect();
                let cpu_top: Vec<String> = cpu.iter().take(10).map(|&(w, k, kind)| format!("{} x{k} ({})", writer_name(w), KINDS[kind])).collect();
                let sampled = (covered + uncovered).max(1) as f64;
                extra += &format!(
                    "; CPU-view faults by kind of store, per frame: {}; their top writers: {}; of {} sampled CPU-view fault pages, {} lie \
                     in a copy's span (CPU or GPU side: buffers and windows, not textures) and {} in none ({:.0} %: what 4 KiB arming \
                     would leave unguarded){}",
                    if kinds.is_empty() { "none".to_string() } else { kinds.join(", ") },
                    if cpu_top.is_empty() { "none".to_string() } else { cpu_top.join(", ") },
                    covered + uncovered,
                    covered,
                    uncovered,
                    uncovered as f64 * 100.0 / sampled,
                    match WRITERS_FULL.swap(0, Relaxed) {
                        0 => String::new(),
                        k => format!(" ({k} faults found the writers' table full)"),
                    }
                );
            }
            if c == DESC_C && frames != 0 {
                let desc: Vec<String> = std::mem::take(&mut desc_all).into_iter().take(10).map(|(w, k)| format!("{} x{k}", writer_name(w))).collect();
                extra += &format!(
                    "; title writers faulting there: {}; exempt now: {}; the 1 Hz net over the slots (last 5 s, {:.1} MiB looked at): \
                     records of ours {}, never written {}, free links {}, none of these {}",
                    if desc.is_empty() { "none".to_string() } else { desc.join(", ") },
                    DESC_ON.load(Relaxed),
                    net[4] as f64 / (1 << 20) as f64,
                    net[0],
                    net[1],
                    net[2],
                    net[3],
                );
            }
            tracing::info!(
                "told verify {} (D and E's mode {m}), {frames} frames, per frame: misses {:.1} of {:.1} {unit} ({:.2} %); \
                 covered by a tell {:.1} (ours {:.1}, blocks handed to the title {:.1}, hooked writers {:.1}), late within the \
                 hold ({} drains) {:.1}, missed {:.1} (of them told once, longer ago than the hold: {:.1}), first looks {:.1}; \
                 told {:.0} ranges ({:.1} KiB); misses by 16 MiB: {}{extra}",
                CLASSES[c],
                relevant as f64 / f,
                n[c][T_FOUND] as f64 / f,
                if n[c][T_FOUND] == 0 { 0.0 } else { relevant as f64 * 100.0 / n[c][T_FOUND] as f64 },
                (n[c][T_OURS] + n[c][T_HANDOUT] + n[c][T_HOOK]) as f64 / f,
                n[c][T_OURS] as f64 / f,
                n[c][T_HANDOUT] as f64 / f,
                n[c][T_HOOK] as f64 / f,
                hold(),
                n[c][T_LATE_IN_HOLD] as f64 / f,
                relevant as f64 / f,
                n[c][T_LATE] as f64 / f,
                n[c][T_FIRST] as f64 / f,
                n[c][T_TOLD] as f64 / f,
                n[c][T_TOLD_BYTES] as f64 / 1024.0 / f,
                if most.is_empty() { "none".to_string() } else { most.join(", ") },
            );
        }
    }
}

// ---- (Round 10) Own and wc journal-fed (`VICTORY_TOLD_OWN=1`, `VICTORY_TOLD_WC=1`):
// their memory is asked of the kernel no more (`ledger::outside`, `ledger::untracked`):
// what is told of it is noted in the old path's journal at each drain, as an
// asking that found those 4 KiB parts written, and its copies take them from
// there as they took what the kernel found. A net asks the kernel about the
// pages told in the last 64 drains, every `VICTORY_TOLD_NET` frames (1 unless
// given; 0: none), for writes after their tell's hold.

static FED_ON: [AtomicBool; 3] = [const { AtomicBool::new(false) }; 3];
/// The unlock and half-float hooks in (2: wc may be journal-fed).
static HOOKED_WC: AtomicUsize = AtomicUsize::new(0);
/// What was told of the journal-fed classes since the drain before: (start, end, who told it, class).
static FED_LIST: Mutex<Vec<(usize, usize, u8, u8)>> = Mutex::new(Vec::new());
/// (`VICTORY_TOLD_WC=2`) The blocks told at or before their bytes at the drain before: asked again at this one.
static WC_AGAIN: Mutex<Vec<usize>> = Mutex::new(Vec::new());
thread_local! {
    /// (Round 13) The kernel askings of the journal-fed classes' own (`feed`): their finds judged apart.
    static FED_ASKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// (Round 13) Per mode: the journal-fed classes' askings' 4 KiB pages found, by verdict: first looks, covered
/// by ours, by a block handed out, by a hooked writer, late within the hold, missed (told once, longer ago than
/// the hold), missed (never told).
static FED_V: [[AtomicU64; 8]; 2] = [const { [const { AtomicU64::new(0) }; 8] }; 2];
/// (Round 14) ns in the journal-fed classes' kernel askings: the told blocks' (`2`), the net's.
static ASK_NS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// (Round 14) Blocks the wc net left out: asked at the same drain, or a playing movie's planes.
static NET_LEFT_OUT: AtomicU64 = AtomicU64::new(0);
/// (Round 14, `2`) Told blocks joined into one asking across this many blocks between them. (Round 16) 0 again, as
/// in round 13: a join asked blocks nobody told, and could reach into the section window (refused whole).
/// (Round 17) `VICTORY_TOLD_WC_GAP=<blocks>` (default 0, as round 16): since round 16 no run crosses from one
/// allocation of the arena to the next (`ask_wc` joins inside `wc_pieces()` only), so a gap can no longer be
/// refused whole; what a joined run finds in the blocks between is noted as any asking's. r16's umbrella asked
/// about 1000 told-block runs a frame (round 14, with 3: about 220).
fn wc_gap() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| {
        let n = std::env::var("VICTORY_TOLD_WC_GAP").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0).min(16);
        if n != 0 {
            tracing::info!(gap = n, "told: wc told blocks asked in runs joined across up to this many blocks, inside one allocation (VICTORY_TOLD_WC_GAP, round 17)");
        }
        n
    })
}
/// (Round 13, `VICTORY_TOLD_WC=2`) Per mode: blocks asked at drains, their askings.
static WC_ASK_N: [[AtomicU64; 2]; 2] = [const { [const { AtomicU64::new(0) }; 2] }; 2];
static FED_HELD: Mutex<Vec<(Vec<(usize, usize)>, usize)>> = Mutex::new(Vec::new());
/// The 64 KiB pages told in each of the last 64 drains.
static RECENT: Mutex<VecDeque<Vec<usize>>> = Mutex::new(VecDeque::new());
/// Per mode (D and E's): parts noted, of them held ones, net askings, net 64 KiB pages asked, net pages found.
static FED_N: [[AtomicU64; 5]; 2] = [const { [const { AtomicU64::new(0) }; 5] }; 2];

/// The pieces of a journal-fed region: the wc arena less its section window
/// (`VICTORY_WC_ARENA_WINDOW=<offset>,<bytes>`: view memory, guarded).
fn pieces_of(r: &Region) -> [(usize, usize); 2] {
    if r.sub == WC_ARENA {
        static W: OnceLock<(usize, usize)> = OnceLock::new();
        let (off, len) = *W.get_or_init(|| {
            let v = std::env::var("VICTORY_WC_ARENA_WINDOW").unwrap_or_default();
            let n = |t: &str| usize::from_str_radix(t.trim().trim_start_matches("0x"), 16).unwrap_or(0);
            v.split_once(',').map_or((0, 0), |(a, b)| (n(a), n(b)))
        });
        let (a, b) = (r.start + off, r.start + off + len);
        if len != 0 && r.start <= a && b <= r.end {
            return [(r.start, a / BLOCK * BLOCK), (b.next_multiple_of(BLOCK), r.end)];
        }
    }
    [(r.start, r.end), (0, 0)]
}

#[inline]
fn fed_regions() -> impl Iterator<Item = &'static Region> {
    let on = [FED_ON[0].load(Relaxed), FED_ON[1].load(Relaxed), FED_ON[2].load(Relaxed)];
    (0..if on[0] || on[1] || on[2] { N_T.load(Acquire) } else { 0 })
        .filter_map(|i| REGIONS[i].get())
        .filter(move |r| CLASS_OF[r.sub as usize] < 3 && on[CLASS_OF[r.sub as usize]])
}

/// (Round 19) The journal-fed pieces now (wc's less its retained set and open lock windows with `bound`), sorted,
/// apart and joined where they touch: built once per generation and answered by halving. Round 18c built them anew
/// for every range a kernel asking was about (`fed_outside`: the pieces, a walk of wc's bitmaps block by block, two
/// vectors a range; with `ledger::outside`'s flattened collect 4.3-4.7 ms a frame on the submitting thread).
pub(crate) struct FedSet {
    key: u64,
    runs: Vec<(usize, usize)>,
}

impl FedSet {
    /// Whether `[a, b)` meets a journal-fed piece.
    #[inline]
    pub(crate) fn meets(&self, a: usize, b: usize) -> bool {
        let i = self.runs.partition_point(|r| r.1 <= a);
        self.runs.get(i).is_some_and(|r| r.0 < b) && a < b
    }

    /// The lowest journal-fed piece meeting `[a, b)`.
    #[inline]
    pub(crate) fn first_meeting(&self, a: usize, b: usize) -> Option<(usize, usize)> {
        let i = self.runs.partition_point(|r| r.1 <= a);
        self.runs.get(i).filter(|r| r.0 < b && a < b).copied()
    }

    /// `[from, to)` with the journal-fed pieces cut out, pushed onto `out` (nothing for an empty range).
    #[inline]
    pub(crate) fn cut_into(&self, from: usize, to: usize, out: &mut Vec<(usize, usize)>) {
        if from >= to {
            return;
        }
        let mut at = from;
        let mut i = self.runs.partition_point(|r| r.1 <= from);
        while let Some(&(a, b)) = self.runs.get(i) {
            if a >= to {
                break;
            }
            if at < a {
                out.push((at, a));
            }
            at = at.max(b);
            i += 1;
        }
        if at < to {
            out.push((at, to));
        }
    }
}

/// (Round 19) Bumped whenever what the journal-fed pieces are made of changes: a region registered, a class on or
/// off, a block into wc's retained set, a lock window's blocks open or closed.
static FED_GEN: AtomicU64 = AtomicU64::new(1);
static FED_SET: Mutex<Option<std::sync::Arc<FedSet>>> = Mutex::new(None);
thread_local! {
    static FED_TLS: std::cell::RefCell<Option<std::sync::Arc<FedSet>>> = const { std::cell::RefCell::new(None) };
}
/// (Round 19) The sets built, for the cost line.
static FED_BUILT: AtomicU64 = AtomicU64::new(0);

/// (Round 19) The journal-fed sets built since the start.
#[cfg(feature = "diagnostics")]
pub(crate) fn fed_built() -> u64 {
    FED_BUILT.load(Relaxed)
}

#[inline]
pub(crate) fn fed_changed() {
    FED_GEN.fetch_add(1, Release);
}

/// The key of the set: the generation and everything [`fed_regions`] and [`binders_ask`] read.
#[inline]
fn fed_key() -> u64 {
    let on = [FED_ON[0].load(Relaxed), FED_ON[1].load(Relaxed), FED_ON[2].load(Relaxed)];
    (FED_GEN.load(Acquire) << 16)
        | (N_T.load(Acquire) as u64 & 0xff) << 8
        | u64::from(on[0])
        | u64::from(on[1]) << 1
        | u64::from(on[2]) << 2
        | u64::from(binders_ask()) << 3
        | u64::from(wc3_on()) << 4
        | u64::from(super::wide::cached_live()) << 5
}

fn fed_build(key: u64) -> FedSet {
    FED_BUILT.fetch_add(1, Relaxed);
    let binders = binders_ask();
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for r in fed_regions() {
        for (a, b) in pieces_of(r) {
            if a >= b {
                continue;
            }
            if binders && r.sub == WC_ARENA {
                let mut x = a;
                while let Some((p, q)) = fed_run(x, b) {
                    runs.push((p.max(x), q.min(b)));
                    x = q;
                }
            } else {
                runs.push((a, b));
            }
        }
    }
    // (Round 28A, `VICTORY_TOLD_CACHED=1`, live) The title's cached GPU memory: journal-fed as a whole.
    runs.extend(super::wide::cached_pieces());
    runs.sort_unstable();
    let mut joined: Vec<(usize, usize)> = Vec::with_capacity(runs.len());
    for r in runs {
        match joined.last_mut() {
            Some(last) if r.0 <= last.1 => last.1 = last.1.max(r.1),
            _ => joined.push(r),
        }
    }
    FedSet { key, runs: joined }
}

/// (Round 19) `f` with the journal-fed pieces now (`None` while no journal-fed class is on), from this thread's copy
/// of the set while its key holds, else the shared one, else built.
#[inline]
pub(crate) fn with_fed<R>(f: impl FnOnce(Option<&FedSet>) -> R) -> R {
    if !(FED_ON[0].load(Relaxed) || FED_ON[1].load(Relaxed) || FED_ON[2].load(Relaxed) || super::wide::cached_live()) {
        return f(None);
    }
    let key = fed_key();
    FED_TLS.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().is_none_or(|s| s.key != key) {
            let mut shared = FED_SET.lock().unwrap_or_else(|e| e.into_inner());
            if shared.as_ref().is_none_or(|s| s.key != key) {
                *shared = Some(std::sync::Arc::new(fed_build(key)));
            }
            *c = shared.clone();
        }
        f(c.as_deref())
    })
}

/// (`ledger::untracked`) The lowest journal-fed piece meeting `[start, end)`.
/// (Round 19) From the set ([`with_fed`]).
#[inline]
pub(crate) fn fed_meeting(start: usize, end: usize) -> Option<(usize, usize)> {
    with_fed(|s| s.and_then(|s| s.first_meeting(start, end)))
}

/// (Round 18c's, kept for `VICTORY_TOLD_FED_CHECK=1`'s comparison) The lowest journal-fed piece meeting `[start, end)`.
#[allow(dead_code)]
pub(crate) fn fed_meeting_walk(start: usize, end: usize) -> Option<(usize, usize)> {
    // (Round 18, `VICTORY_TOLD_WC_RETAINED=bound`) In wc, the journal-fed part is the piece less the blocks of the
    // retained set and the open lock windows: those are asked by whoever reads them, as the old path asks.
    let binders = binders_ask();
    fed_regions()
        .flat_map(|r| pieces_of(r).map(|p| (p, binders && r.sub == WC_ARENA)))
        .filter(|&((a, b), _)| a < b && a < end && start < b)
        .filter_map(|((a, b), cut)| if cut { fed_run(a.max(start), b.min(end)).map(|(x, y)| (x.max(a), y.min(b))) } else { Some((a, b)) })
        .min()
}

/// (`ledger::outside`, round 18c's; round 19 keeps it for `VICTORY_TOLD_FED_CHECK=1`, which compares it with the
/// set's answer) `[from, to)` with the journal-fed pieces cut out.
#[allow(dead_code)]
pub(crate) fn fed_outside_walk((from, to): (usize, usize)) -> Vec<(usize, usize)> {
    // (Round 18) In wc (`bound`), only the runs of blocks outside the retained set and the open lock windows.
    let binders = binders_ask();
    let mut pieces: Vec<(usize, usize)> = Vec::new();
    for r in fed_regions() {
        for (a, b) in pieces_of(r) {
            if !(a < b && a < to && from < b) {
                continue;
            }
            if binders && r.sub == WC_ARENA {
                let (mut x, y) = (a.max(from), b.min(to));
                while let Some((p, q)) = fed_run(x, y) {
                    pieces.push((p.max(x), q.min(y)));
                    x = q;
                }
            } else {
                pieces.push((a, b));
            }
        }
    }
    pieces.sort_unstable();
    let (mut out, mut at) = (Vec::new(), from);
    for (a, b) in pieces {
        if at < a {
            out.push((at, a));
        }
        at = at.max(b);
    }
    if at < to {
        out.push((at, to));
    }
    out
}

/// (`decide`) Own and wc on while the pool's mode is `1`, their memory is
/// registered (wc: and its two hooks are in: fail closed) and the phase asks
/// for it. Turning on: the mode first (what is told from here on is noted),
/// then one asking of the kernel about all of it (what was written since its
/// last asking, noted as any asking's). Turning off: the kernel has every
/// page written meanwhile, for the next asking.
fn decide_fed(pool_on: bool) {
    decide_views(pool_on);
    for c in 0..2 {
        if asked_t().classes[c] != ON {
            continue;
        }
        let phase = super::ab_pick(["VICTORY_TOLD_OWN", "VICTORY_TOLD_WC"][c]).unwrap_or(true);
        let registered = (0..N_T.load(Acquire)).filter_map(|i| REGIONS[i].get()).any(|r| CLASS_OF[r.sub as usize] == c);
        // (Round 16) wc fails closed for good once its retained set is over the cap or the kernel refused a block.
        let failed = c == 1 && WC_FAIL.load(Relaxed) != 0;
        let want = pool_on && registered && (c == 0 || HOOKED_WC.load(Relaxed) == 2) && phase && !failed;
        let was = FED_ON[c].load(Relaxed);
        if want && !was {
            let began = std::time::Instant::now();
            FED_ON[c].store(true, SeqCst);
            let mut found = 0;
            // (Round 18) Under a cause of its own: what it finds is what was written before, never a miss to retain.
            with_cause(CAUSE_ON, || {
                for r in (0..N_T.load(Acquire)).filter_map(|i| REGIONS[i].get()).filter(|r| CLASS_OF[r.sub as usize] == c) {
                    for (a, b) in pieces_of(r).into_iter().filter(|p| p.0 < p.1) {
                        found += crate::watch::ask_kernel_noting(a / BLOCK, b.div_ceil(BLOCK));
                    }
                }
            });
            tracing::info!(
                class = CLASSES[c],
                pages_found = found,
                ms = format_args!("{:.2}", began.elapsed().as_secs_f64() * 1e3),
                "told: on, journal-fed: not asked of the kernel (VICTORY_TOLD_OWN=1 / VICTORY_TOLD_WC=1; wc with \
                 VICTORY_TOLD_WC=2 is asked about its told blocks, coalesced by the tells, round 14)"
            );
            if c == 1 {
                tracing::info!(
                    mode = if asked_t().wc_ask {
                        "2 (round 16: the told blocks and the retained set asked of the kernel at every drain, each run \
                         inside one allocation and noted at once; a net per frame; a sweep of the whole arena)"
                    } else {
                        "1 (the tells noted)"
                    },
                    a_b = super::ab_bit("VICTORY_TOLD_WC").is_some(),
                    retained = RETAINED_N[R_ALL].load(Relaxed),
                    "told: wc arena on (VICTORY_TOLD_WC)"
                );
                if asked_t().wc_ask {
                    if binders_mode() {
                        tracing::info!(
                            lock_windows = LOCKS_HOOKED.load(Relaxed),
                            "told: wc retained set asked by the submissions that bind it (VICTORY_TOLD_WC_RETAINED=bound, \
                             round 18): the retained set and the open lock windows are asked of the kernel by each submission \
                             and texture refresh that reads them, as the old path asks (ledger::outside and ledger::untracked \
                             leave them in), no longer by every drain; VICTORY_TOLD_WC_RETAINED=drain asks them at every drain \
                             (round 16)"
                        );
                    } else {
                        tracing::info!("told: wc retained set asked at every drain (VICTORY_TOLD_WC_RETAINED=drain, round 16)");
                    }
                }
            }
        } else if !want && was {
            FED_ON[c].store(false, SeqCst);
            FED_HELD.lock().unwrap_or_else(|e| e.into_inner()).clear();
            tracing::info!(class = CLASSES[c], failed, "told: off, journal-fed no more: asked of the kernel again");
        }
    }
}

/// (Each drain) What was told of the journal-fed classes since the drain
/// before, with what is held, into the journal; and the net.
fn feed(frame: u64) {
    // (Round 15) The views net first: what it finds is told now, and noted by this drain.
    if FED_ON[2].load(Relaxed) {
        views_net();
    }
    if !(FED_ON[0].load(Relaxed) || FED_ON[1].load(Relaxed) || FED_ON[2].load(Relaxed)) {
        return;
    }
    let m = mode();
    let all = std::mem::take(&mut *FED_LIST.lock().unwrap_or_else(|e| e.into_inner()));
    // (Round 13, `VICTORY_TOLD_WC=2`) wc's tells are not noted: their blocks are asked of the kernel below.
    let wc_ask = asked_t().wc_ask && FED_ON[1].load(Relaxed);
    // (Round 26) Mode 3 turns live once the lock windows are hooked (fail closed: mode 2 until then, or for good).
    if wc_ask {
        wc3_decide();
    }
    let wc3 = wc_ask && wc3_on();
    // (Round 17b) But for exact tells after their bytes (`SRC_EXACT`): noted, held no drain.
    // (Round 26) In mode 3 nothing is asked: every tell is noted, but for wc's hooked tells of `compare_min()` bytes or
    // more (a lock's whole range, told at its unlock after the bytes), compared by page with what we saw there last.
    // (Round 33, `VICTORY_TOLD_WC2_NOTE=1`) Ours and small hooked tells are noted (to `fresh`), not asked; a tell listed
    // in the other phase of an A/B is asked (the safe side).
    let (asked_of, fresh): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|r| wc_ask && !wc3 && r.3 == 1 && r.2 != SRC_EXACT && !wc2_noted(r.2, r.1 - r.0));
    let (cmp_hooks, fresh): (Vec<_>, Vec<_>) = fresh.into_iter().partition(|r| wc3 && r.3 == 1 && r.2 == SRC_HOOK && r.1 - r.0 >= compare_min());
    let cmp_hooks: Vec<(usize, usize)> = cmp_hooks.into_iter().map(|r| (r.0, r.1)).collect();
    if wc3 {
        let whole: usize = fresh.iter().filter(|r| r.3 == 1 && r.2 == SRC_HOOK).map(|r| r.1 - r.0).sum();
        W3[W3_HOOK_WHOLE_KB].fetch_add((whole >> 10) as u64, Relaxed);
    }
    let exact_parts: u64 = fresh.iter().filter(|r| r.2 == SRC_EXACT).map(|r| (r.1 - r.0).div_ceil(4096) as u64).sum();
    EXACT_N[0].fetch_add(exact_parts, Relaxed);
    let mut runs: Vec<(usize, usize)> = fresh.iter().map(|r| (r.0, r.1)).collect();
    let mut held = FED_HELD.lock().unwrap_or_else(|e| e.into_inner());
    let mut held_parts = 0u64;
    for (h, _) in held.iter() {
        runs.extend_from_slice(h);
        held_parts += h.iter().map(|r| (r.1 - r.0).div_ceil(4096) as u64).sum::<u64>();
    }
    for (_, left) in held.iter_mut() {
        *left -= 1;
    }
    held.retain(|h| h.1 > 0);
    // Ours (written at the telling or just before) one drain more; blocks handed out `hold() - 1`
    // more; what a hooked writer told after its bytes, none.
    let ours: Vec<(usize, usize)> = fresh.iter().filter(|r| r.2 == SRC_OURS || r.2 == SRC_HOOK_BEFORE).map(|r| (r.0, r.1)).collect();
    let handed: Vec<(usize, usize)> = fresh.iter().filter(|r| r.2 == SRC_HANDOUT).map(|r| (r.0, r.1)).collect();
    if !ours.is_empty() {
        held.push((ours, 1));
    }
    if !handed.is_empty() && hold() > 1 {
        held.push((handed, hold() - 1));
    }
    drop(held);
    // (Round 19) The parts as a sorted vector merged in place, not a map with a node per page (round 18c: a
    // `BTreeMap` built and dropped every drain, 61 % of it held parts noted again).
    let mut pages: Vec<(usize, u16)> = Vec::with_capacity(runs.len() * 2);
    for (a, b) in runs {
        let (first, last) = (a / 4096, b.div_ceil(4096));
        let mut part = first;
        while part < last {
            let block = part * 4096 / BLOCK;
            let block_end = ((block + 1) * BLOCK / 4096).min(last);
            let mut mask = 0u16;
            for p in part..block_end {
                mask |= 1 << (p * 4096 % BLOCK / 4096);
            }
            pages.push((block, mask));
            part = block_end;
        }
    }
    pages.sort_unstable_by_key(|p| p.0);
    pages.dedup_by(|later, kept| {
        if later.0 == kept.0 {
            kept.1 |= later.1;
            true
        } else {
            false
        }
    });
    FED_N[m][0].fetch_add(pages.iter().map(|p| p.1.count_ones() as u64).sum(), Relaxed);
    FED_N[m][1].fetch_add(held_parts, Relaxed);
    crate::watch::note_told(&pages);
    // (Round 15) The views' pages noted: counted, and (`VICTORY_REMAP_MARKS`) a placed texture on them looked at by
    // the next texture pass, as the guards' opening of a written page does. They are no part of the kernel net.
    let views = views_ranges();
    let in_views = |b: usize| views.iter().any(|&(x, y)| (x..y).contains(&(b * BLOCK)));
    if FED_ON[2].load(Relaxed) {
        let marks = crate::watch::remap_marks() != 0;
        let mut n = 0u64;
        for p in pages.iter().filter(|p| in_views(p.0)) {
            n += u64::from(p.1.count_ones());
            if marks && (views[1].0..views[1].1).contains(&(p.0 * BLOCK)) {
                for other in crate::inplace::pages_of(p.0 * BLOCK) {
                    crate::descriptor::host::marked(other & !(BLOCK - 1), BLOCK);
                }
            }
        }
        VIEWS_N[V_NOTED].fetch_add(n, Relaxed);
    }
    let mut told_blocks: Vec<usize> = pages.iter().map(|p| p.0).filter(|&b| !in_views(b)).collect();
    // (`VICTORY_TOLD_WC=2`) The blocks told since the drain before, and those told at or before their bytes at
    // the drain before, asked of the kernel now: what it finds is noted, exactly as an asking of the old path's.
    // (Round 14) The blocks come from the tells' bitmap (coalesced by the producers, no list), are asked in runs
    // joined across `WC_GAP` blocks, and what all the runs find is noted at once (one journal lock a drain).
    // (Round 16) Reverted from round 14: runs are joined across no gap (`WC_GAP`, 3, asked blocks nobody told and
    // could join a run into the section window, which the kernel refuses whole), each run is asked and noted at
    // once (round 14 noted a drain's runs together, after the last one: up to 1-2 ms between a page's reset and its
    // note), and no run crosses from one allocation of the arena to the next. Added: the retained set, asked at
    // every drain.
    let pieces = if wc_ask { wc_pieces() } else { Vec::new() };
    if wc_ask {
        // (Round 26) Mode 3: the palette pool is a lock window (its filler's memcpys tell it exactly): not seeded into the
        // retained set, which its readers ask of the kernel.
        if !(asked_t().wc3 == ON && LOCKS_HOOKED.load(Acquire)) {
            retained_seed();
        }
        // (Round 18) The lock windows open now (their blocks set in `OPEN` first), and the blocks of those that closed
        // since the drain before (asked below, apart, then taken out of `OPEN`).
        let closing = if LOCKS_HOOKED.load(Acquire) { locks_rebuild() } else { Vec::new() };
        // (Round 26) Mode 3 (or its verify): the hooked tells kept for a compare, the windows open now and those that
        // closed, compared by 4 KiB page with what we last saw there; mode 3 notes what changed, the verify stamps it.
        if wc3 || asked_t().wc3 == VERIFY {
            let now = TOLD_NO.load(Relaxed) as u32;
            if wc3 {
                let noted: Vec<usize> = pages.iter().filter(|p| region(p.0 * BLOCK).is_some_and(|r| r.sub == WC_ARENA)).flat_map(|p| parts_4k(p.0, p.1)).collect();
                let found = wc3_compares(&cmp_hooks, &noted, now);
                if !found.is_empty() {
                    let found64 = pages_64k(&found);
                    crate::watch::note_told(&found64);
                    stamp_found(&found, now);
                    told_blocks.extend(found64.iter().map(|p| p.0));
                }
                // The net looks at every window compared, as at every block told.
                told_blocks.extend(WINDOWS.lock().unwrap_or_else(|e| e.into_inner()).0.iter().flat_map(|w| w.0 / BLOCK..w.1.div_ceil(BLOCK)));
            }
        }
        let (bits, again_bits) = wc_bits_take();
        // (Round 26b) The verify's notes after the bits are taken: every tell whose bits this drain asks is in its list
        // (`tell` lists before it sets a bit). r26-wc3-verify took the list first and judged tells that came during its
        // compares as misses.
        if asked_t().wc3 == VERIFY {
            v3_drain(TOLD_NO.load(Relaxed) as u32);
        }
        let mut blocks: Vec<usize> = asked_of.iter().flat_map(|r| r.0 / BLOCK..r.1.div_ceil(BLOCK)).collect();
        let mut again: Vec<usize> =
            asked_of.iter().filter(|r| r.2 == SRC_OURS || r.2 == SRC_HOOK_BEFORE).flat_map(|r| r.0 / BLOCK..r.1.div_ceil(BLOCK)).collect();
        blocks.extend_from_slice(&bits);
        again.extend_from_slice(&again_bits);
        blocks.extend(std::mem::replace(&mut *WC_AGAIN.lock().unwrap_or_else(|e| e.into_inner()), again));
        // (Round 18, `VICTORY_TOLD_WC_RETAINED=bound`) The retained set and the open lock windows are asked by the
        // submissions (and texture refreshes) that read them, not here: their told blocks are left to those too.
        // `drain`: asked here at every drain, as round 16 asked the retained set.
        let bound = binders_mode();
        let mut kept: Vec<usize> = Vec::new();
        if bound {
            blocks.retain(|&b| !binder_block(b));
        } else {
            kept = retained_blocks();
            kept.extend(open_blocks());
            kept.sort_unstable();
            kept.dedup();
            RETAINED_ASKED.fetch_add(kept.len() as u64, Relaxed);
        }
        blocks.sort_unstable();
        blocks.dedup();
        if !closing.is_empty() {
            blocks.retain(|b| closing.binary_search(b).is_err());
            kept.retain(|b| closing.binary_search(b).is_err());
        }
        told_blocks.extend_from_slice(&blocks);
        told_blocks.extend_from_slice(&kept);
        told_blocks.extend_from_slice(&closing);
        let _timed = Timed(&ASK_NS[0], std::time::Instant::now());
        let (mut n_runs, mut n_blocks) = (0u64, 0u64);
        with_cause(CAUSE_DRAIN, || {
            ask_wc(&blocks, wc_gap(), &pieces, |first, last| {
                n_runs += 1;
                n_blocks += (last - first) as u64;
            })
        });
        if !kept.is_empty() {
            with_cause(CAUSE_RETAINED, || {
                ask_wc(&kept, wc_gap(), &pieces, |first, last| {
                    n_runs += 1;
                    n_blocks += (last - first) as u64;
                })
            });
        }
        // (Round 26) Mode 3: the closed windows were compared above, not asked.
        if !closing.is_empty() && !wc3 {
            CLOSE_ASKING.with(|c| c.set(true));
            with_cause(CAUSE_CLOSE, || {
                ask_wc(&closing, wc_gap(), &pieces, |first, last| {
                    LOCK_N[L_CLOSE_ASKED].fetch_add((last - first) as u64, Relaxed);
                    n_runs += 1;
                    n_blocks += (last - first) as u64;
                })
            });
            CLOSE_ASKING.with(|c| c.set(false));
            // Asked: now journal-fed again (or still open in another window, set again by the next drain).
            locks_closed_clear(&closing);
        } else if !closing.is_empty() {
            locks_closed_clear(&closing);
        }
        WC_ASK_N[m][0].fetch_add(n_blocks, Relaxed);
        WC_ASK_N[m][1].fetch_add(n_runs, Relaxed);
        NATIVE_FED[0].fetch_add(n_runs, Relaxed);
        NATIVE_FED[1].fetch_add(n_blocks, Relaxed);
    }
    let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
    recent.push_back(told_blocks);
    while recent.len() > 64 {
        recent.pop_front();
    }
    // The net, every so many frames.
    static NET_FRAMES: OnceLock<u64> = OnceLock::new();
    static LAST_NET: AtomicU64 = AtomicU64::new(0);
    let every = *NET_FRAMES.get_or_init(|| std::env::var("VICTORY_TOLD_NET").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(1));
    if every == 0 || frame < LAST_NET.load(Relaxed) + every {
        return;
    }
    LAST_NET.store(frame, Relaxed);
    let mut blocks: Vec<usize> = recent.iter().flatten().copied().collect();
    drop(recent);
    blocks.sort_unstable();
    blocks.dedup();
    // (Round 16) Round 14 left out of the net the blocks this drain had just asked and a playing movie's planes. Both
    // are back in: the first costs nothing more than a longer run, and a write into a plane by anyone but Bink's
    // decode was caught by nobody. `NET_LEFT_OUT` stays 0.
    let _timed = Timed(&ASK_NS[1], std::time::Instant::now());
    if wc_ask {
        // The wc blocks: each run inside one allocation of the arena, a refused run asked again block by block.
        let (wc, other): (Vec<usize>, Vec<usize>) = blocks.iter().partition(|&&b| pieces.iter().any(|p| (p.0..p.1).contains(&b)));
        // (Round 18c) Not the wc region's blocks outside its pieces (the section window at arena+0x17d10000: a view, no
        // write-watch, guarded; r18 asked ~230 of them a frame block by block, every one refused, and 18b's halving
        // took such a refusal for a lost write and turned wc off).
        blocks = other.into_iter().filter(|&b| region(b * BLOCK).is_none_or(|r| r.sub != WC_ARENA)).collect();
        // (Round 18b) The net's runs, joined across 16 blocks inside a piece as before, then joined further across their
        // smallest gaps (never across a piece's end or a learned border) to at most `VICTORY_TOLD_NET_RUNS` runs (default
        // 16), while the blocks added stay within `VICTORY_TOLD_NET_EXTRA` times the net's own (default 1): a few
        // askings a frame, each a superset of what it joined (nothing the net looked at is left out).
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for &(a, b) in &pieces {
            let lo = wc.partition_point(|&x| x < a);
            let hi = wc.partition_point(|&x| x < b);
            each_run(&wc[lo..hi], 16, |first, last| runs.push((first, last)));
        }
        let before = runs.len();
        let runs = {
            let cuts = WC_CUTS.lock().unwrap_or_else(|e| e.into_inner());
            // Apart: a piece ends, or a learned border lies, between the one run's end and the next one's start.
            let apart = |x: usize, y: usize| pieces.iter().any(|p| x <= p.1 && p.1 <= y) || {
                let i = cuts.partition_point(|&c| c < x);
                cuts.get(i).is_some_and(|&c| c <= y)
            };
            merge_runs(runs, net_runs(), (wc.len() as f64 * net_extra()) as usize, apart)
        };
        NET_MERGED.fetch_add(before.saturating_sub(runs.len()) as u64, Relaxed);
        let found = with_cause(CAUSE_NET, || {
            ask_wc_runs(&runs, |first, last| {
                NATIVE_FED[2].fetch_add(1, Relaxed);
                NATIVE_FED[3].fetch_add((last - first) as u64, Relaxed);
                FED_N[m][2].fetch_add(1, Relaxed);
                FED_N[m][3].fetch_add((last - first) as u64, Relaxed);
            })
        });
        FED_N[m][4].fetch_add(found as u64, Relaxed);
        // (Round 16) The sweep: `VICTORY_TOLD_WC_SWEEP_MB` a frame (default 32) of the whole arena, in a rolling walk,
        // for writes into blocks nobody told in the last 64 drains (the net never looks there). What it finds is noted
        // (so the copies take it) and judged; a block written with no tell joins the retained set.
        let sweep = sweep_blocks();
        if sweep != 0 && !pieces.is_empty() {
            let total: usize = pieces.iter().map(|p| p.1 - p.0).sum();
            let from = SWEEP_AT.load(Relaxed) % total;
            let mut walk: Vec<usize> = Vec::with_capacity(sweep.min(total));
            for k in 0..sweep.min(total) {
                let mut at = (from + k) % total;
                for p in &pieces {
                    if at < p.1 - p.0 {
                        walk.push(p.0 + at);
                        break;
                    }
                    at -= p.1 - p.0;
                }
            }
            SWEEP_AT.store((from + sweep.min(total)) % total, Relaxed);
            walk.sort_unstable();
            walk.dedup();
            let before = RETAINED_N[R_FOUND].load(Relaxed);
            let found = with_cause(CAUSE_SWEEP, || ask_wc(&walk, 0, &pieces, |_, _| {}));
            SWEEP_N[0].fetch_add(walk.len() as u64, Relaxed);
            SWEEP_N[1].fetch_add(found as u64, Relaxed);
            SWEEP_N[2].fetch_add(RETAINED_N[R_FOUND].load(Relaxed).saturating_sub(before), Relaxed);
        }
    }
    // (Round 18) Own's net off (`VICTORY_TOLD_OWN_NET=0`): own's blocks are left out of it.
    // (Round 18c) Only blocks of registered own regions (write-watched allocations of ours) are asked here.
    blocks.retain(|&b| region(b * BLOCK).is_some_and(|r| CLASS_OF[r.sub as usize] == 0));
    if !own_net() {
        blocks.clear();
    }
    // (Round 18) The runs are cut where a registered region ends: own's upload arenas are allocations of their own,
    // side by side, and a run joined across 16 blocks from one into the next was refused whole and asked again block
    // by block (r17b: ~5 runs a frame, ~175 askings of one block; most of own's 186).
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut last_region: Option<(usize, usize)> = None;
    each_run_cut(&blocks, 16, |b| {
        let at = b * BLOCK;
        if let Some((s, _)) = last_region.filter(|&(s, e)| (s..e).contains(&at)) {
            return s;
        }
        match region(at) {
            Some(r) => {
                last_region = Some((r.start, r.end));
                r.start
            }
            None => usize::MAX,
        }
    }, |first, last| runs.push((first, last)));
    with_cause(CAUSE_NET, || {
        for (first, last) in runs {
            NATIVE_FED[2].fetch_add(1, Relaxed);
            NATIVE_FED[3].fetch_add((last - first) as u64, Relaxed);
            FED_N[m][2].fetch_add(1, Relaxed);
            FED_N[m][3].fetch_add((last - first) as u64, Relaxed);
            FED_ASKING.with(|f| f.set(true));
            // (Round 16) A run joined across 16 blocks can reach from one of our allocations into the next (own's upload
            // arenas are allocations of their own): the kernel refuses it whole, and round 10-15 dropped it unseen.
            // Asked again block by block.
            // (Round 18b) Again by halves, as wc's: a border is learned, not asked block by block.
            let mut found = 0;
            ask_halving(first, last, &mut found);
            FED_N[m][4].fetch_add(found as u64, Relaxed);
            FED_ASKING.with(|f| f.set(false));
        }
    });
}

/// (Round 18b) `VICTORY_TOLD_NET_RUNS` (default 16, at least 1): the wc net's askings a frame it joins down to.
fn net_runs() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_TOLD_NET_RUNS").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(16).max(1))
}

/// (Round 18b) `VICTORY_TOLD_NET_EXTRA` (default 1.0): the blocks the wc net may add by joining, as a multiple of its own.
fn net_extra() -> f64 {
    static N: OnceLock<f64> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_TOLD_NET_EXTRA").ok().and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(1.0).clamp(0.0, 64.0))
}

/// (Round 18b) Since the line: the wc net's runs joined away.
static NET_MERGED: AtomicU64 = AtomicU64::new(0);

/// (Round 18b) `runs` (sorted, apart) joined across their smallest gaps, smallest first, until at most `most` are left
/// or the next join would take the blocks added past `budget`; never two runs `apart` says lie apart.
fn merge_runs(runs: Vec<(usize, usize)>, most: usize, budget: usize, apart: impl Fn(usize, usize) -> bool) -> Vec<(usize, usize)> {
    if runs.len() <= most {
        return runs;
    }
    let mut gaps: Vec<(usize, usize)> = (1..runs.len())
        .filter(|&i| !apart(runs[i - 1].1, runs[i].0))
        .map(|i| (runs[i].0 - runs[i - 1].1, i))
        .collect();
    gaps.sort_unstable();
    let mut join = vec![false; runs.len()];
    let (mut left, mut added) = (runs.len(), 0usize);
    for (gap, i) in gaps {
        if left <= most || added + gap > budget {
            break;
        }
        join[i] = true;
        added += gap;
        left -= 1;
    }
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(left);
    for (i, r) in runs.into_iter().enumerate() {
        match out.last_mut() {
            Some(last) if join[i] => last.1 = r.1,
            _ => out.push(r),
        }
    }
    out
}

/// (Round 16, `VICTORY_TOLD_CHECK=1`) The journal-fed class at `at` while it is on ("own", "wc", "views"), and
/// the drains since its part was last told: `Some(0)` if told since this drain (written after it: the next drain
/// takes it), `None` if never told.
#[cfg(feature = "diagnostics")]
pub(super) fn check_class(at: usize) -> Option<(&'static str, Option<u32>)> {
    let r = region(at)?;
    let class = CLASS_OF[r.sub as usize];
    if class >= 3 || !FED_ON[class].load(Relaxed) {
        return None;
    }
    let told = r.told[(at - r.start) >> r.shift].load(Relaxed);
    let now = TOLD_NO.load(Relaxed) as u32;
    Some((CLASSES[class], (told != 0).then(|| now.saturating_sub(told).saturating_add(u32::from(told <= now)))))
}

/// (Round 16, `VICTORY_TOLD_CHECK=1`) A bound wc range whose copy differed from the title's bytes after its
/// submission's refreshes: its blocks join the retained set.
#[cfg(feature = "diagnostics")]
pub(super) fn check_found_wc(a: usize, b: usize) {
    // (Round 17b) The palette seed off: what the check finds is retained as before (the fail-safe).
    if asked_t().wc_ask {
        retained_add(a, b, R_CHECK);
    }
}

// ---- (Round 18) Who asks the kernel about the wc retained set, and the title's lock windows.
//
// - `VICTORY_TOLD_WC_RETAINED=bound` (default): the retained set's blocks (and those of the lock windows open now) are
//   no longer journal-fed. `fed_meeting` and `fed_outside` leave them out of wc's fed pieces, so every reader asks the
//   kernel about the ones it reads, as the old path does for any memory: each submission's one asking of what its draws
//   bind (`watch::ask_once`), each texture refresh (`watch::writes`). Round 16 asked all of them (476 blocks in r17b) at
//   every drain, ~17 a frame: 8074 block-askings a frame for the few each submission reads. `drain`: round 16.
// - The lock windows (`VICTORY_TOLD_WC_LOCKS`, default 1, wc `2`): the generic lock 0x145121550 (behind the thunk
//   0x144db7900, 92 callers) is hooked at its entry. Its record (`rdx`; +0 the CPU pointer and +0x18 the bytes, which
//   the inner lock fills) is open from there until the unlock hook sees it. At each drain the records open now give the
//   wc blocks of `OPEN`. While open, a block is asked by its readers (as the retained set's; `drain`: by every drain),
//   and a write found there is no miss: r17b's 356 "found" blocks are such windows, asked by a drain of another thread
//   while 0x1416ef290, 0x140b5c7b0 or 0x14550c7c0 held them locked (their unlock tells the bytes after the fact). The
//   drain after a window closes asks its blocks once, with or without a tell. A record not unlocked for
//   `LOCK_EXPIRE_FRAMES` frames is forgotten; a table full leaves a window untracked: both fail safe (a find there is
//   retained, as before).

/// (Round 18) `VICTORY_TOLD_WC_RETAINED`: false only for `drain`.
fn binders_mode() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_TOLD_WC_RETAINED").map_or(true, |v| v.trim() != "drain"))
}

/// (Round 18) Whether wc's retained set and open lock windows are asked by their readers now.
#[inline]
fn binders_ask() -> bool {
    binders_mode() && FED_ON[1].load(Relaxed) && asked_t().wc_ask
}

/// (Round 18) Whether wc block `b` (a 64 KiB number) is retained or in an open lock window.
#[inline]
fn binder_block(b: usize) -> bool {
    let (Some((first, blocks, _, _)), Some(ret), Some(open)) = (WC_BITS.get(), RETAINED.get(), OPEN.get()) else {
        return false;
    };
    if b < *first || b >= first + blocks {
        return false;
    }
    let (w, bit) = ((b - first) / 64, 1u64 << ((b - first) % 64));
    // (Round 26) Mode 3: open windows are compared at the drains (journal-fed); only the retained set is its readers'.
    let open_w = if wc3_on() { 0 } else { open[w].load(Relaxed) };
    (ret[w].load(Relaxed) | open_w) & bit != 0
}

/// (Round 18) Whether wc block `b` is in a lock window open at the last drain.
#[inline]
fn open_block(b: usize) -> bool {
    let (Some((first, blocks, _, _)), Some(open)) = (WC_BITS.get(), OPEN.get()) else {
        return false;
    };
    b >= *first && b < first + blocks && open[(b - first) / 64].load(Relaxed) & 1u64 << ((b - first) % 64) != 0
}

/// (Round 18) The blocks in open lock windows, in order.
fn open_blocks() -> Vec<usize> {
    let (Some((first, _, _, _)), Some(open)) = (WC_BITS.get(), OPEN.get()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (i, w) in open.iter().enumerate() {
        let mut v = w.load(Acquire);
        while v != 0 {
            out.push(first + i * 64 + v.trailing_zeros() as usize);
            v &= v - 1;
        }
    }
    out
}

/// (Round 18) The first block in `[from, to)` whose bit (retained or open) is `want`; `to` if none. Blocks outside
/// the bitmap have none.
fn binder_next(from: usize, to: usize, want: bool) -> usize {
    let (Some((first, blocks, _, _)), Some(ret), Some(open)) = (WC_BITS.get(), RETAINED.get(), OPEN.get()) else {
        return if want { to } else { from.min(to) };
    };
    let (first, end) = (*first, first + blocks);
    // (Round 26) Mode 3: the retained set only (see `binder_block`).
    let wc3 = wc3_on();
    let mut k = from;
    while k < to {
        if k < first {
            if !want {
                return k;
            }
            k = first;
            continue;
        }
        if k >= end {
            return if want { to } else { k };
        }
        let i = k - first;
        let mut v = ret[i / 64].load(Relaxed) | if wc3 { 0 } else { open[i / 64].load(Relaxed) };
        if !want {
            v = !v;
        }
        v &= !0u64 << (i % 64);
        if v != 0 {
            return (first + i / 64 * 64 + v.trailing_zeros() as usize).min(to);
        }
        k = first + (i / 64 + 1) * 64;
    }
    to
}

/// (Round 18) The first run of `[x, y)` (bytes, in the wc arena) on blocks neither retained nor in an open lock
/// window: journal-fed.
fn fed_run(x: usize, y: usize) -> Option<(usize, usize)> {
    if x >= y {
        return None;
    }
    let (bx, by) = (x / BLOCK, y.div_ceil(BLOCK));
    let p = binder_next(bx, by, false);
    if p >= by {
        return None;
    }
    let q = binder_next(p + 1, by, true);
    Some(((p * BLOCK).max(x), (q * BLOCK).min(y)))
}

/// (Round 18) The generic lock's entry: 0x145121550 (one caller, the thunk 0x144db7900). Unique in the exe.
/// (Round 18b) Its `mov r8, gs:[0x58]` (`65 4C 8B 04 25 58 00 00 00`) is any 9 bytes: the loader rewrites every
/// TLS-array load of the image as `call thunk; nop4` (`victory-loader` `tls.rs`, 53,246 of them) before we scan, so
/// r18's pattern, which spelled it out, had no hit in the loaded image. `fault-sites/tools/ledger_patterns.py` scans
/// every pattern of ours against the exe as the loader leaves it.
const LOCK_PATTERN: &str = "56 57 53 48 83 EC 20 8B 05 ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? 8B 79 18 48 89 D6 49 8B 04 C0 80 B8 08 00 00 00 00 74";
/// (Round 18) Where its stub goes on the told stubs' page (its words: 12 and 13).
const LOCK_STUB_AT: usize = 0x700;
/// (Round 18) The table of open records: slots, linear probes from a record's hash.
const LOCK_SLOTS: usize = 512;
const LOCK_PROBES: usize = 8;
/// A record not unlocked for this many frames is forgotten (a lock that failed, a pointer kept for good).
const LOCK_EXPIRE_FRAMES: usize = 4;
/// A window over more than this is not taken (a stale or misread record).
const LOCK_MOST: usize = 64 << 20;
/// A window held over `LOCK_EXPIRE_FRAMES` joins the retained set only if it is at most this long (a misread record
/// must not fill the set).
const LOCK_RETAIN_MOST: usize = 16 << 20;
/// (Round 18) Per slot: the record (0 free, 1 gone), the frame it was (re)locked in, the buffer object, and the pointer
/// and bytes the drain before read in it (a held window's are the same at two drains; a stale stack slot's change).
static LOCKS: [[AtomicUsize; 5]; LOCK_SLOTS] = [const { [const { AtomicUsize::new(0) }; 5] }; LOCK_SLOTS];
static LOCKS_HOOKED: AtomicBool = AtomicBool::new(false);
/// (Round 18) Since the line: locks entered, windows closed by the unlock hook, locks not tracked (no slot), records
/// forgotten (expired), open windows over wc counted at drains, their blocks, finds in open or closing windows (not
/// retained), closing blocks asked by the drains, drains that looked.
static LOCK_N: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];
const L_ENTERED: usize = 0;
const L_CLOSED: usize = 1;
const L_FULL: usize = 2;
const L_EXPIRED: usize = 3;
const L_OPEN: usize = 4;
const L_OPEN_BLOCKS: usize = 5;
const L_FOUND_OPEN: usize = 6;
const L_CLOSE_ASKED: usize = 7;
const L_DRAINS: usize = 8;
/// Records read by the drains (most by `ReadProcessMemory`: those on the title's stacks).
const L_READS: usize = 9;
/// (Round 18) The blocks open at the drain before (sorted).
static OPEN_BEFORE: Mutex<Vec<usize>> = Mutex::new(Vec::new());

thread_local! {
    /// (Round 18) Why this thread asks the kernel now: one of `CAUSE_*` (the discovery line's split by cause).
    static ASK_CAUSE: std::cell::Cell<u8> = const { std::cell::Cell::new(CAUSE_OLD as u8) };
    /// (Round 18) The drain asks the blocks of lock windows closed since the drain before: no find is a miss.
    static CLOSE_ASKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// (Round 18) Causes of a kernel asking: the readers' (the old path: a submission's asking of what it binds, a texture
/// refresh, any `watch::writes`), the told blocks at the drains, the retained set and open windows at every drain
/// (`drain` mode), closed lock windows, the net, the sweep, a class turned on.
pub(crate) const CAUSES: [&str; 7] = [
    "readers (the old path: submissions' askings of what they bind, texture refreshes)",
    "told blocks at the drains",
    "the retained set and open lock windows at every drain (VICTORY_TOLD_WC_RETAINED=drain)",
    "lock windows closed since the drain before",
    "the net",
    "the sweep",
    "a class turned on",
];
pub(crate) const CAUSE_OLD: usize = 0;
const CAUSE_DRAIN: usize = 1;
pub(crate) const CAUSE_RETAINED: usize = 2;
const CAUSE_CLOSE: usize = 3;
pub(crate) const CAUSE_NET: usize = 4;
pub(crate) const CAUSE_SWEEP: usize = 5;
pub(super) const CAUSE_ON: usize = 6;

/// (Round 18) This thread's asking cause now.
#[inline]
pub(crate) fn ask_cause() -> usize {
    ASK_CAUSE.with(std::cell::Cell::get) as usize
}

pub(super) fn with_cause<T>(cause: usize, f: impl FnOnce() -> T) -> T {
    let was = ASK_CAUSE.with(|c| c.replace(cause as u8));
    let out = f();
    ASK_CAUSE.with(|c| c.set(was));
    out
}

/// (Round 18) `VICTORY_TOLD_WC_LOCKS` (default 1) with wc `2` asked for.
fn locks_wanted() -> bool {
    asked_t().wc_ask && std::env::var("VICTORY_TOLD_WC_LOCKS").map_or(true, |v| v.trim() != "0")
}

#[inline]
fn lock_slot(record: usize) -> usize {
    ((record >> 3).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40) % LOCK_SLOTS
}

/// (Round 18, the generic lock's entry 0x145121550) `buffer` is about to be locked into `record`: its window opens.
extern "system" fn lock_told(buffer: usize, record: usize, _: usize, _: usize) {
    if record < 0x10000 {
        return;
    }
    LOCK_N[L_ENTERED].fetch_add(1, Relaxed);
    let frame = crate::frame::current() as usize;
    let h = lock_slot(record);
    for i in 0..LOCK_PROBES {
        let s = &LOCKS[(h + i) % LOCK_SLOTS];
        if s[0].load(Acquire) == record {
            s[1].store(frame, Relaxed);
            s[2].store(buffer, Relaxed);
            s[3].store(0, Relaxed);
            #[cfg(feature = "diagnostics")]
            LOCK_AT[(h + i) % LOCK_SLOTS].store(TOLD_NO.load(Relaxed), Relaxed);
            return;
        }
    }
    for i in 0..LOCK_PROBES {
        let s = &LOCKS[(h + i) % LOCK_SLOTS];
        let v = s[0].load(Relaxed);
        if v <= 1 {
            // The frame first: the drain never sees this record with an older occupant's frame.
            s[1].store(frame, Relaxed);
            s[2].store(buffer, Relaxed);
            s[3].store(0, Relaxed);
            #[cfg(feature = "diagnostics")]
            LOCK_AT[(h + i) % LOCK_SLOTS].store(TOLD_NO.load(Relaxed), Relaxed);
            if s[0].compare_exchange(v, record, AcqRel, Relaxed).is_ok() {
                return;
            }
        }
    }
    LOCK_N[L_FULL].fetch_add(1, Relaxed);
}

/// (Round 18, the unlock hook) `record`'s window is closed.
#[inline]
fn lock_closed(record: usize) {
    if !LOCKS_HOOKED.load(Relaxed) {
        return;
    }
    let h = lock_slot(record);
    for i in 0..LOCK_PROBES {
        let s = &LOCKS[(h + i) % LOCK_SLOTS];
        if s[0].load(Acquire) == record {
            if s[0].compare_exchange(record, 1, AcqRel, Relaxed).is_ok() {
                LOCK_N[L_CLOSED].fetch_add(1, Relaxed);
            }
            return;
        }
    }
}

/// (Round 18) The record's pointer and bytes, read safely (a record on a stack that has since moved on is read as
/// it is: a window over what it says is asked more, never less).
fn read_record(record: usize) -> Option<(usize, usize)> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let (lo, hi) = crate::loadmeter::title_range();
    let mut head = [0u8; 0x20];
    if lo != 0 && record >= lo && record + 0x20 <= hi {
        // SAFETY: the title's image, mapped while it runs.
        unsafe { std::ptr::copy_nonoverlapping(record as *const u8, head.as_mut_ptr(), 0x20) };
    } else {
        let mut done = 0usize;
        // SAFETY: reads into our buffer; the kernel reports memory that is not readable.
        let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), record as *const _, head.as_mut_ptr().cast(), 0x20, &mut done) } != 0;
        if !ok || done != 0x20 {
            return None;
        }
    }
    let ptr = u64::from_le_bytes(head[0..8].try_into().ok()?) as usize;
    let bytes = u32::from_le_bytes(head[0x18..0x1c].try_into().ok()?) as usize;
    Some((ptr, bytes))
}

/// (Round 18, each drain, wc `2`) The open records' wc blocks into `OPEN` (set before anything is asked), forgotten
/// records dropped; the blocks open at the drain before and not now, to ask once (then [`locks_closed_clear`]).
fn locks_rebuild() -> Vec<usize> {
    let (Some((first, blocks, _, _)), Some(open)) = (WC_BITS.get(), OPEN.get()) else {
        return Vec::new();
    };
    let (lo, hi) = (first * BLOCK, (first + blocks) * BLOCK);
    let frame = crate::frame::current() as usize;
    let mut now: Vec<usize> = Vec::new();
    let mut ranges: Vec<(usize, usize, usize)> = Vec::new();
    let mut windows = 0u64;
    for s in &LOCKS {
        let rec = s[0].load(Acquire);
        if rec <= 1 {
            continue;
        }
        let read = read_record(rec);
        LOCK_N[L_READS].fetch_add(1, Relaxed);
        let window = read.filter(|&(ptr, bytes)| ptr >= lo && ptr < hi && bytes != 0 && bytes <= LOCK_MOST && ptr + bytes <= hi);
        let stable = read.is_some_and(|(ptr, bytes)| s[3].load(Relaxed) == ptr && s[4].load(Relaxed) == bytes);
        if let Some((ptr, bytes)) = read {
            s[3].store(ptr, Relaxed);
            s[4].store(bytes, Relaxed);
        }
        if frame.saturating_sub(s[1].load(Relaxed)) > LOCK_EXPIRE_FRAMES {
            if s[0].compare_exchange(rec, 1, AcqRel, Relaxed).is_ok() {
                LOCK_N[L_EXPIRED].fetch_add(1, Relaxed);
                // A window over wc held this long (the same at two drains) is a kept pointer: its blocks join the
                // retained set (fail safe: never journal-fed while the title may still write through it).
                if let Some((ptr, bytes)) = window.filter(|w| stable && w.1 <= LOCK_RETAIN_MOST) {
                    retained_add(ptr, ptr + bytes, R_LOCK);
                }
            }
            continue;
        }
        let Some((ptr, bytes)) = window else {
            continue;
        };
        windows += 1;
        now.extend(ptr / BLOCK..(ptr + bytes).div_ceil(BLOCK));
        ranges.push((ptr, ptr + bytes, rec));
    }
    // (Round 26) The windows' byte ranges, for mode 3's compares (now, and the drain before's).
    {
        let mut w = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        w.1 = std::mem::replace(&mut w.0, ranges);
    }
    now.sort_unstable();
    now.dedup();
    for &b in &now {
        let k = b - first;
        // (Round 19) A window's block newly open: the journal-fed pieces changed.
        if open[k / 64].fetch_or(1u64 << (k % 64), AcqRel) & 1u64 << (k % 64) == 0 {
            fed_changed();
        }
    }
    LOCK_N[L_OPEN].fetch_add(windows, Relaxed);
    LOCK_N[L_OPEN_BLOCKS].fetch_add(now.len() as u64, Relaxed);
    LOCK_N[L_DRAINS].fetch_add(1, Relaxed);
    let mut before = OPEN_BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    let closing: Vec<usize> = before.iter().copied().filter(|b| now.binary_search(b).is_err()).collect();
    *before = now;
    closing
}

// ---- (Round 33) `VICTORY_TOLD_WC_LIVE_WINDOWS=1` (default off): a wc page an asking finds written with no tell, inside a
// lock window open at that moment, is no miss.
//
// The lock windows are taken from the open records at each drain (`locks_rebuild`). A window the title opens after that
// rebuild is in nobody's `OPEN` bits, so an asking that meets it before its unlock (the net and the sweep at this drain,
// another thread's drain or reader) finds its pages written with no tell since their last look: counted as a miss,
// retained (asked by its readers from then on) and probed. `r33-m3probe1-prison`'s F23 probe named the writers of the
// misses: about 1,400 of 1,531 probed pages were written inside 0x1416ef290's window (the generic lock at 0x1416ef8f1, the
// hooked unlock at 0x1416f0421: 0x140292719, 0x1416ef941, 0x14326569a, 0x140075885, 0x1416efec0, ...) and
// 0x140b5c7b0's (generic lock, memcpy, hooked unlock). Their unlock tells the window's whole range after its bytes, and
// the drain after it notes or compares (mode 3) or asks (mode 2) it, so such a find is no untold write. With the switch,
// a find whose page lies in a window whose record was locked this frame or the last and is not unlocked (the record read
// now: its CPU pointer and bytes) is counted as found in an open window (as mode 2 counts finds in `OPEN`): noted (the
// asking found it), not a miss, not retained, not probed. Windows of the inner lock 0x145121690 called directly (17
// functions) are not in the table and stay misses. A record forgotten or reused (a stack record after a lost unlock)
// would excuse wrongly: windows of more than 16 MiB and records locked over a frame ago are not taken.
// NOT SAFE (round 33): a retained block is asked by its readers at each refresh, which also delivers what a window wrote
// after the drain and before the refresh (the title writes concurrently with its submissions). `r33-h1-prison` (this
// switch with `VICTORY_TOLD_WC2_NOTE=1`): the guard in the cell's doorway drawn with no head for ~30 s (frames 3450-3950;
// with a head in the control `r33-base1-prison` and in `r33-note1-prison`, the note switch alone), and the told check
// let off 27,688 differences in 70 windows as "written after the drain (told since it)" (the control: 0; the note switch
// alone: 87): the card read older bytes than the title's. Kept, default off, for the record; part of no package.

fn live_windows() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    // (A/B) With `VICTORY_TOLD_WC2_NOTE` named in `VICTORY_AB` it goes by that switch's phase: the round's package.
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_TOLD_WC_LIVE_WINDOWS").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::warn!(
                "told: wc finds in lock windows open now are no misses (VICTORY_TOLD_WC_LIVE_WINDOWS=1, round 33): the records \
                 locked this frame or the last and not unlocked are read at the find; their unlock tells them. NOT SAFE \
                 (round 33): the blocks those finds retained were asked by their readers at each refresh, which delivered \
                 what the windows wrote after the drain; r33-h1-prison lost a guard's head for 30 s and the told check let \
                 off 27,688 differences as written after the drain (the baseline and VICTORY_TOLD_WC2_NOTE alone: 0 and 87)"
            );
        }
        on
    }) && super::ab_pick(WC2_NOTE).unwrap_or(true)
}

/// (Round 33) Finds excused by a live window: by the others' askings (readers, drains), by the net and the sweep.
static LIVE_N: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// (Round 33) Whether `at` lies in a lock window open now: a record locked this frame or the last, not unlocked, its
/// pointer and bytes read now.
fn window_live(at: usize) -> bool {
    let frame = crate::frame::current() as usize;
    LOCKS.iter().any(|s| {
        let rec = s[0].load(Acquire);
        rec > 1
            && frame.saturating_sub(s[1].load(Relaxed)) <= 1
            && read_record(rec).is_some_and(|(p, n)| n != 0 && n <= LOCK_RETAIN_MOST && p <= at && at < p.saturating_add(n))
    })
}

/// (Round 18) The closed windows' blocks, asked: out of `OPEN`.
fn locks_closed_clear(closing: &[usize]) {
    let (Some((first, _, _, _)), Some(open)) = (WC_BITS.get(), OPEN.get()) else {
        return;
    };
    for &b in closing {
        let k = b - first;
        if open[k / 64].fetch_and(!(1u64 << (k % 64)), AcqRel) & 1u64 << (k % 64) != 0 {
            fed_changed();
        }
    }
}

/// (Round 18) [`each_run`], with no run across two values of `key` (a block's registered region).
fn each_run_cut(blocks: &[usize], gap: usize, mut key: impl FnMut(usize) -> usize, mut f: impl FnMut(usize, usize)) {
    let mut run: Option<(usize, usize, usize)> = None;
    for &b in blocks {
        let k = key(b);
        match run {
            Some((first, last, rk)) if rk == k && b <= last + gap => run = Some((first, b + 1, rk)),
            Some((first, last, _)) => {
                f(first, last);
                run = Some((b, b + 1, k));
            }
            None => run = Some((b, b + 1, k)),
        }
    }
    if let Some((first, last, _)) = run {
        f(first, last);
    }
}

/// (Round 18) `VICTORY_TOLD_OWN_NET=0`: own's blocks out of the told net. Own's writes are all told: ours at the
/// write, upload blocks at their hand-out and at their list's submission (`SRC_SUBMITTED`, after the bytes); its verify
/// has found no miss since round 13 (r17b: 0 of 51.4 pages a frame). Default 1: in the net, as before.
fn own_net() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let off = std::env::var("VICTORY_TOLD_OWN_NET").is_ok_and(|v| v.trim() == "0");
        if off {
            tracing::info!(
                "told: own net off (VICTORY_TOLD_OWN_NET=0, round 18): own's memory is asked of the kernel by nobody; its \
                 tells (ours at the write, upload blocks at their hand-out and at their list's submission) are all"
            );
        }
        !off
    })
}

/// (Round 16) The sweep's 64 KiB blocks a frame (`VICTORY_TOLD_WC_SWEEP_MB`, default 32 MiB; 0: none).
fn sweep_blocks() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_TOLD_WC_SWEEP_MB").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(32) * (1 << 20) / BLOCK)
}
static SWEEP_AT: AtomicUsize = AtomicUsize::new(0);
/// (Round 16) Since the line: blocks swept, pages they found, blocks that joined the retained set from the sweep.
static SWEEP_N: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// (Round 16) Since the line: retained blocks asked at the drains.
static RETAINED_ASKED: AtomicU64 = AtomicU64::new(0);

/// (Round 13, `VICTORY_TOLD_WC_PROBE=1`) A wc page the journal-fed classes' askings found written with no tell
/// since its last look: its 64 KiB block is made read-only for a frame by `crate::lockmeter`'s writer probe
/// (once a second, 16 blocks at most), which logs who writes it ("F23 probe").
fn probe_wanted(at: usize) {
    static ON: OnceLock<bool> = OnceLock::new();
    if *ON.get_or_init(|| std::env::var("VICTORY_TOLD_WC_PROBE").is_ok_and(|v| v.trim() == "1")) {
        crate::lockmeter::probe_also(at / BLOCK * BLOCK, BLOCK);
    }
}

/// Sorted, distinct `blocks` in runs `[first, last)`, joined across `gap` blocks or fewer.
fn each_run(blocks: &[usize], gap: usize, mut f: impl FnMut(usize, usize)) {
    let mut run: Option<(usize, usize)> = None;
    for &b in blocks {
        match run {
            Some((first, last)) if b <= last + gap => run = Some((first, b + 1)),
            Some((first, last)) => {
                f(first, last);
                run = Some((b, b + 1));
            }
            None => run = Some((b, b + 1)),
        }
    }
    if let Some((first, last)) = run {
        f(first, last);
    }
}

// ---- (Round 15) `VICTORY_TOLD_VIEWS=1`: the streaming views journal-fed. Their tells (ours: DirectStorage and
// file reads, landings, mappings; the Bink plane flush; the instance records' three store stubs, taken from their
// bitmaps at each drain) are noted in the journal at each drain, at both views' addresses; `crate::watch` asks
// neither the guards nor the kernel about them (`ledger::untracked`, `ledger::outside`) and arms no guard there.
// Turning on: the blocks the guards hold as written and not yet taken are noted (at that drain and the next),
// then every guard over the views is given back. Turning off: the views are guarded again, each block found
// written once. A rolling digest net over the physical slots (H-V1) counts and tells what nobody told.

/// The store stubs hooked (3: all), the Bink flush hooked, the stubs' words page.
static VIEW_STORES: AtomicUsize = AtomicUsize::new(0);
static BINK_HOOKED: AtomicBool = AtomicBool::new(false);
static STORE_WORDS: AtomicUsize = AtomicUsize::new(0);
/// The stubs' bitmaps over the CPU view: its start, its length, a bit per 4 KiB part, a bit per 64 KiB block.
static VIEW_BITS: OnceLock<(usize, usize, Box<[AtomicU64]>, Box<[AtomicU64]>)> = OnceLock::new();
/// 1: turned on at the drain before; its guards are given back at this one.
static VIEWS_SWITCH: AtomicU8 = AtomicU8::new(0);
/// Since the line: 4 KiB parts of the views noted; parts the store stubs marked; guard faults in the views while
/// on; the net's bytes hashed, ns, blocks looked at, first looks, finds, changed and told, blocks with no physical
/// slot passed over; blocks noted at the switch on, guarded blocks given back.
static VIEWS_N: [AtomicU64; 12] = [const { AtomicU64::new(0) }; 12];
const V_NOTED: usize = 0;
const V_STUB: usize = 1;
const V_FAULTS: usize = 2;
const V_NET_BYTES: usize = 3;
const V_NET_NS: usize = 4;
const V_NET_BLOCKS: usize = 5;
const V_NET_FIRST: usize = 6;
const V_NET_FINDS: usize = 7;
const V_NET_TOLD: usize = 8;
const V_NET_PASSED: usize = 9;
const V_SWITCH_NOTED: usize = 10;
const V_SWITCH_OPENED: usize = 11;
/// The net's first find (address), since the line.
static VIEWS_FIRST_FIND: AtomicUsize = AtomicUsize::new(0);

/// The CPU view's and the GPU view's regions, `(0, 0)` while not registered.
fn views_ranges() -> [(usize, usize); 2] {
    let of = |sub: u8| region_of_sub(sub).map_or((0, 0), |r| (r.start, r.end));
    [of(VIEW_CPU), of(VIEW_GPU)]
}

/// (Round 28A, `ledger::told_src`) A hooked title writer (the ring stub: entry 0's allocations; the flush helper, the
/// copy stubs) told `[at, at + len)`, which meets neither exempt memory nor D and E: told to the views where it meets
/// them (an allocation as a block handed out, a tell at the write as ours are, else after its bytes). Counted.
pub(crate) fn hooked_elsewhere(at: usize, len: usize, alloc: bool, at_write: bool) {
    let end = at.saturating_add(len);
    if len == 0 || !views_ranges().iter().any(|&(a, b)| a < b && a < end && at < b) {
        return;
    }
    let src = if alloc { SRC_HANDOUT } else if at_write { SRC_HOOK_BEFORE } else { SRC_HOOK };
    tell(at, len, src);
    E0_N[0].fetch_add(1, Relaxed);
    E0_N[1].fetch_add(len as u64, Relaxed);
}

/// (Round 28A) The title's hooked tells into the views (`hooked_elsewhere`): tells, bytes; and (`fault`, the views'
/// verify) guard faults in ring entry 0's copy: all, with a tell of their 64 KiB part within the hold, without.
static E0_N: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
/// (Round 28A) Ring entry 0's copy (`wide::entries_line`).
static E0_COPY: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

pub(crate) fn entry0_copy(at: usize, len: usize) {
    E0_COPY[0].store(at, Relaxed);
    E0_COPY[1].store(at.saturating_add(len), Relaxed);
}

/// (Round 28A, every 5 s with the views registered) The hooked tells into the views and entry 0's faults.
pub(crate) fn entry0_line(frames: f64) {
    let n: [u64; 5] = std::array::from_fn(|k| E0_N[k].swap(0, Relaxed));
    // Host copies over entry 0's copy, at its CPU-view address or at the GPU view's (the views are 16 GiB apart).
    let (a, b) = (E0_COPY[0].load(Relaxed), E0_COPY[1].load(Relaxed));
    let [cpu, gpu] = views_ranges();
    let twin = (cpu.0 <= a && b <= cpu.1 && gpu.0 != 0).then(|| (a - cpu.0 + gpu.0, b - cpu.0 + gpu.0));
    let spans = crate::shadow::spans();
    let over = |r: (usize, usize)| spans.iter().filter(|s| (s.0 as usize) < r.1 && r.0 < (s.0 + s.1) as usize).count();
    let (on_cpu, on_gpu) = (if a < b { over((a, b)) } else { 0 }, twin.map_or(0, over));
    tracing::info!(
        "told views, the title's hooked tells into them (round 28A: ring entry 0's allocations, {:#x}..{:#x}; host copies over it {} at the CPU view, {} at the GPU view's twin {}), per frame: {:.1} tells, {:.1} KiB; with the views' verify, guard faults in entry 0's copy {:.2}: with a tell of their 64 KiB part within the hold {:.2}, WITHOUT {:.2} (0 is the goal)",
        a,
        b,
        on_cpu,
        on_gpu,
        twin.map_or("none".to_string(), |t| format!("{:#x}..{:#x}", t.0, t.1)),
        n[0] as f64 / frames,
        n[1] as f64 / 1024.0 / frames,
        n[2] as f64 / frames,
        n[3] as f64 / frames,
        n[4] as f64 / frames
    );
}

/// (`ledger::views_told_meets`) Whether `[start, end)` meets the views while they are told.
#[inline]
pub(crate) fn views_fed_meets(start: usize, end: usize) -> bool {
    FED_ON[2].load(Relaxed) && views_ranges().iter().any(|&(a, b)| a < end && start < b)
}

/// (`ledger::views_told_block`) Whether 64 KiB block `block` is of the views while they are told.
#[inline]
pub(crate) fn views_fed_block(block: usize) -> bool {
    let at = block.wrapping_mul(BLOCK);
    FED_ON[2].load(Relaxed) && views_ranges().iter().any(|&(a, b)| (a..b).contains(&at))
}

/// Whether the 64 KiB page at `at` (either view) holds a slot of a resource's chunk (H-V1).
fn classed(at: usize) -> bool {
    SLOT_MASKS.get().zip(slot_of(at)).is_some_and(|(m, (page, _))| m[page].load(Relaxed) != 0)
}

/// (`decide`) On while the pool's mode is `1`, the views are registered, H-V1, the Bink flush and all three store
/// stubs are in (fail closed), and the phase asks for it.
fn decide_views(pool_on: bool) {
    if asked_t().classes[VIEWS_C] != ON {
        return;
    }
    let phase = super::ab_pick("VICTORY_TOLD_VIEWS").unwrap_or(true);
    let v = views_ranges();
    let registered = v[0].0 < v[0].1 && v[1].0 < v[1].1;
    let (chunks, bink, stores, bits) =
        (CHUNKS_HOOKED.load(Relaxed), BINK_HOOKED.load(Relaxed), VIEW_STORES.load(Relaxed), VIEW_BITS.get().is_some());
    let hooks = chunks && bink && stores == 3 && bits;
    static SAID: AtomicBool = AtomicBool::new(false);
    if registered && !hooks && TOLD_NO.load(Relaxed) > 64 && !SAID.swap(true, Relaxed) {
        tracing::warn!(
            h_v1 = chunks,
            bink_flush = bink,
            store_stubs = stores,
            bitmaps = bits,
            "told: VICTORY_TOLD_VIEWS=1 asked, but a producer it needs is not hooked: the views stay guarded (the old path)"
        );
    }
    let want = pool_on && registered && hooks && phase;
    let was = FED_ON[2].load(Relaxed);
    if want && !was {
        FED_ON[2].store(true, SeqCst);
        VIEWS_SWITCH.store(1, SeqCst);
        let noted = crate::watch::views_told_note(&v, &classed);
        VIEWS_N[V_SWITCH_NOTED].fetch_add(noted as u64, Relaxed);
        tracing::info!(
            noted,
            a_b = super::ab_bit("VICTORY_TOLD_VIEWS").is_some(),
            "told: views on (VICTORY_TOLD_VIEWS=1, round 15): journal-fed, neither guarded nor asked; the blocks the guards held as \
             written and not yet taken noted; their guards are given back at the next drain"
        );
    } else if want && was && VIEWS_SWITCH.load(Relaxed) == 1 {
        // Faults that were in the handler at the switch have made their blocks not clean by now: noted again.
        let noted = crate::watch::views_told_note(&v, &classed);
        let opened = crate::watch::views_told_open(&v);
        VIEWS_SWITCH.store(0, SeqCst);
        VIEWS_N[V_SWITCH_NOTED].fetch_add(noted as u64, Relaxed);
        VIEWS_N[V_SWITCH_OPENED].fetch_add(opened as u64, Relaxed);
        tracing::info!(noted, opened, "told: views' guards given back (VICTORY_TOLD_VIEWS=1): from now on the views go by their tells");
    } else if !want && was {
        FED_ON[2].store(false, SeqCst);
        VIEWS_SWITCH.store(0, SeqCst);
        tracing::info!("told: views off (VICTORY_TOLD_VIEWS=1): guarded again, each block found written once at its next asking");
    }
}

/// (Each drain, until made) The store stubs' bitmaps, once the CPU view is registered and the stubs are in;
/// their length is written last (the stubs mark nothing before).
fn views_bits_arm() {
    let words = STORE_WORDS.load(Acquire);
    if VIEW_BITS.get().is_some() || words == 0 {
        return;
    }
    let Some(r) = region_of_sub(VIEW_CPU) else {
        return;
    };
    let len = r.end - r.start;
    let zeros = |n: usize| -> Box<[AtomicU64]> { (0..n).map(|_| AtomicU64::new(0)).collect() };
    if VIEW_BITS.set((r.start, len, zeros(len.div_ceil(4096).div_ceil(64)), zeros(len.div_ceil(BLOCK).div_ceil(64)))).is_err() {
        return;
    }
    let Some((lo, len, parts, blocks)) = VIEW_BITS.get() else {
        return;
    };
    let word = |i: usize| -> &'static AtomicU64 {
        // SAFETY: the stubs' words page (read-write, ours, never freed), 8-aligned.
        unsafe { &*((words + 8 * i) as *const AtomicU64) }
    };
    word(RS_PARTS).store(parts.as_ptr() as u64, Relaxed);
    word(RS_BLOCKS).store(blocks.as_ptr() as u64, Relaxed);
    word(RS_LO).store(*lo as u64, Relaxed);
    word(RS_LEN).store(*len as u64, Release);
    tracing::info!(
        start = format_args!("{lo:#x}"),
        len = format_args!("{len:#x}"),
        stubs = VIEW_STORES.load(Relaxed),
        "told: the views store stubs mark from now on (round 15, VICTORY_TOLD_VIEWS)"
    );
}

/// (Each drain) What the store stubs marked, told (after their bytes: the stubs run at the stores' end).
fn views_bits_drain() {
    let Some((lo, _, parts, blocks)) = VIEW_BITS.get() else {
        return;
    };
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, w) in blocks.iter().enumerate() {
        if w.load(Relaxed) == 0 {
            continue;
        }
        let mut v = w.swap(0, AcqRel);
        while v != 0 {
            let block = i * 64 + v.trailing_zeros() as usize;
            v &= v - 1;
            let (pw, shift) = (block / 4, (block % 4) * 16);
            let Some(word) = parts.get(pw) else {
                continue;
            };
            let m = word.fetch_and(!(0xffff_u64 << shift), AcqRel) >> shift & 0xffff;
            for k in 0..16 {
                if m >> k & 1 == 0 {
                    continue;
                }
                let a = lo + block * BLOCK + k * 4096;
                match runs.last_mut() {
                    Some(last) if last.1 == a => last.1 = a + 4096,
                    _ => runs.push((a, a + 4096)),
                }
            }
        }
    }
    for (a, b) in runs {
        VIEWS_N[V_STUB].fetch_add(((b - a) / 4096) as u64, Relaxed);
        tell(a, b - a, SRC_HOOK);
    }
}

/// (`VICTORY_TOLD_VIEWS_NET_KB`, KiB a frame; default 1024, as the pool's net; 0: no net) The views net's budget.
fn views_net_kb() -> usize {
    static KB: OnceLock<usize> = OnceLock::new();
    *KB.get_or_init(|| std::env::var("VICTORY_TOLD_VIEWS_NET_KB").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(1024))
}

/// The net's walk: its next block, and per CPU-view block the digest of its physical slots at its last look (the
/// low 16 bits: those slots) and the told drain of that look.
struct ViewsNet {
    at: usize,
    digest: Box<[u64]>,
    looked: Box<[u32]>,
}
static VIEWS_NET: Mutex<Option<ViewsNet>> = Mutex::new(None);

/// 64-bit digest of `words` (four lanes, multiply and fold).
fn digest_words(words: &[u64], seed: u64) -> u64 {
    const K: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut h = [seed ^ K, seed.rotate_left(17) ^ 0xc2b2_ae3d_27d4_eb4f, seed.rotate_left(31) ^ 0x1656_67b1_9e37_79f9, seed ^ 0x27d4_eb2f_1656_67c5];
    let mut chunks = words.chunks_exact(4);
    for c in &mut chunks {
        for l in 0..4 {
            h[l] = (h[l] ^ c[l]).wrapping_mul(K).rotate_left(29);
        }
    }
    for (l, &w) in chunks.remainder().iter().enumerate() {
        h[l] = (h[l] ^ w).wrapping_mul(K).rotate_left(29);
    }
    (h[0] ^ h[1].rotate_left(13) ^ h[2].rotate_left(27) ^ h[3].rotate_left(41)).wrapping_mul(K)
}

/// (Each drain while on) The rolling digest net: the next CPU-view blocks with a physical slot, up to a sixteenth
/// of the frame's budget. A block whose physical slots' digest changed since its last look, with no tell of it
/// (either view) since, was written by nobody who told: a find, counted and told (the copies take it at this drain).
/// Its slots are read with `crate::safecopy::copy`, which fails instead of faulting on a page gone meanwhile.
fn views_net() {
    let kb = views_net_kb();
    let (Some(masks), Some(cpu)) = (SLOT_MASKS.get(), region_of_sub(VIEW_CPU)) else {
        return;
    };
    if kb == 0 {
        return;
    }
    let gpu = region_of_sub(VIEW_GPU);
    let began = std::time::Instant::now();
    let n = masks.len().min(cpu.told.len()).max(1);
    let mut guard = VIEWS_NET.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(|| ViewsNet { at: 0, digest: vec![0; n].into_boxed_slice(), looked: vec![0; n].into_boxed_slice() });
    let now = TOLD_NO.load(Relaxed) as u32;
    let mut budget = (kb << 10) / 16;
    let mut buf = vec![0u64; 512];
    let (mut bytes, mut blocks, mut passed, mut first, mut finds, mut covered) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let mut steps = 0;
    while budget > 0 && steps < 8192 {
        steps += 1;
        let b = st.at % n;
        st.at = (b + 1) % n;
        let phys = (masks[b].load(Relaxed) >> 16) as u16;
        if phys == 0 {
            passed += 1;
            continue;
        }
        blocks += 1;
        let base = cpu.start + b * BLOCK;
        let mut h = u64::from(phys);
        let mut whole = true;
        for k in (0..16).filter(|k| phys >> k & 1 != 0) {
            // SAFETY: our buffer of 4 KiB; the title's view page, read by a copy that fails if it is gone.
            if !unsafe { crate::safecopy::copy(buf.as_mut_ptr().cast(), (base + k * 4096) as *const u8, 4096) } {
                whole = false;
                break;
            }
            h = digest_words(&buf, h ^ k as u64);
        }
        let cost = phys.count_ones() as usize * 4096;
        budget = budget.saturating_sub(cost);
        bytes += cost as u64;
        if !whole {
            st.digest[b] = 0;
            continue;
        }
        let key = h & !0xffff | u64::from(phys);
        let (old, last) = (std::mem::replace(&mut st.digest[b], key), std::mem::replace(&mut st.looked[b], now));
        if old == 0 || old & 0xffff != u64::from(phys) {
            first += 1;
            continue;
        }
        if old == key {
            continue;
        }
        let told_since = cpu.told[b].load(Relaxed) > last || gpu.is_some_and(|g| g.told.get(b).is_some_and(|t| t.load(Relaxed) > last));
        if told_since {
            covered += 1;
        } else {
            finds += 1;
            let _ = VIEWS_FIRST_FIND.compare_exchange(0, base, Relaxed, Relaxed);
            for k in (0..16).filter(|k| phys >> k & 1 != 0) {
                tell(base + k * 4096, 4096, SRC_HOOK);
            }
        }
    }
    drop(guard);
    let v = &VIEWS_N;
    v[V_NET_BYTES].fetch_add(bytes, Relaxed);
    v[V_NET_BLOCKS].fetch_add(blocks, Relaxed);
    v[V_NET_PASSED].fetch_add(passed, Relaxed);
    v[V_NET_FIRST].fetch_add(first, Relaxed);
    v[V_NET_FINDS].fetch_add(finds, Relaxed);
    v[V_NET_TOLD].fetch_add(covered, Relaxed);
    v[V_NET_NS].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
}

/// (For the umbrella's line) The views net's bytes hashed and finds, since it last asked.
static VIEWS_NATIVE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

pub(super) fn views_native() -> (bool, [u64; 2]) {
    (FED_ON[2].load(Relaxed), std::array::from_fn(|i| VIEWS_NATIVE[i].swap(0, Relaxed)))
}

/// (Every 5 s, with the views told or verified) The views' told line.
fn views_line(frames: f64) {
    if !checking(VIEWS_C) {
        return;
    }
    let v: [u64; 12] = std::array::from_fn(|i| VIEWS_N[i].swap(0, Relaxed));
    VIEWS_NATIVE[0].fetch_add(v[V_NET_BYTES], Relaxed);
    VIEWS_NATIVE[1].fetch_add(v[V_NET_FINDS], Relaxed);
    let per = |x: u64| x as f64 / frames.max(1.0);
    let find = VIEWS_FIRST_FIND.swap(0, Relaxed);
    tracing::info!(
        "told views (VICTORY_TOLD_VIEWS={}, round 15), per frame: on now {}; 4 KiB parts noted in the journal {:.1} (of them marked by the \
         instance-record store stubs {:.1}, {} of 3 hooked); guard faults in the views while on {:.2} (0 expected after the switch); \
         the digest net (VICTORY_TOLD_VIEWS_NET_KB={}): {:.2} MiB hashed, {:.3} ms, {:.1} blocks with a physical slot looked at ({:.1} \
         without passed over), first looks {:.1}, changed and told since {:.2}, finds {:.3} (written, never told, now told: 0 is the \
         goal){}; at the switches: {} blocks noted, {} guarded blocks given back",
        if asked_t().classes[VIEWS_C] == ON { "1" } else { "verify" },
        FED_ON[2].load(Relaxed),
        per(v[V_NOTED]),
        per(v[V_STUB]),
        VIEW_STORES.load(Relaxed),
        per(v[V_FAULTS]),
        views_net_kb(),
        per(v[V_NET_BYTES]) / f64::from(1 << 20),
        per(v[V_NET_NS]) / 1e6,
        per(v[V_NET_BLOCKS]),
        per(v[V_NET_PASSED]),
        per(v[V_NET_FIRST]),
        per(v[V_NET_TOLD]),
        per(v[V_NET_FINDS]),
        if find != 0 { format!("; first find {find:#x}") } else { String::new() },
        v[V_SWITCH_NOTED],
        v[V_SWITCH_OPENED],
    );
}

// ---- (Round 10) The own and wc misses: who told the page last and how long
// ago; whether a copy reads them.

const AGES: [&str; 5] = ["7-16", "17-64", "65-256", "257-4096", "more"];
static LATE_BY: [[[AtomicU64; 5]; 4]; 2] = [const { [const { [const { AtomicU64::new(0) }; 5] }; 4] }; 2];
static LATE_SAMPLES: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn late_seen(class: usize, at: usize, src: u8, age: u32, told: bool) {
    if class >= 2 {
        return;
    }
    let bucket = match age {
        0..=16 => 0,
        17..=64 => 1,
        65..=256 => 2,
        257..=4096 => 3,
        _ => 4,
    };
    let who = match src {
        SRC_OURS => 1,
        SRC_HANDOUT | SRC_SUBMITTED => 2,
        _ => 3,
    };
    LATE_BY[class][if told { who } else { 0 }][bucket].fetch_add(1, Relaxed);
    let mut s = LATE_SAMPLES.lock().unwrap_or_else(|e| e.into_inner());
    if s.len() < 1024 {
        s.push(at);
    }
}

// ---- (Round 10) "Other private" memory by allocation: the kernel's askings of it.

static ALLOCATIONS: Mutex<Option<HashMap<usize, [u64; 5]>>> = Mutex::new(None);

/// (Round 11) The allocation of each 16 MiB asked about, looked up once a five seconds' window.
static ALLOC_OF: Mutex<Option<HashMap<usize, (usize, u32)>>> = Mutex::new(None);

fn by_allocation(start: usize, len: usize, found: usize) {
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    let known = ALLOC_OF.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&(start >> 24)).copied());
    let (base, protect) = match known {
        Some(k) => k,
        None => {
            // SAFETY: plain data filled in by the query.
            let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            // SAFETY: a valid out pointer of the right size; nothing is touched.
            if unsafe { VirtualQuery(start as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
                return;
            }
            let k = (info.AllocationBase as usize, info.AllocationProtect);
            ALLOC_OF.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(start >> 24, k);
            k
        }
    };
    let mut a = ALLOCATIONS.lock().unwrap_or_else(|e| e.into_inner());
    let e = a.get_or_insert_with(HashMap::new).entry(base).or_insert([0, 0, 0, 0, 0]);
    e[0] += 1;
    e[1] += (len >> 16) as u64;
    e[2] += found as u64;
    e[3] = u64::from(protect);
    e[4] = e[4].max((start + len).saturating_sub(base) as u64);
}

/// (Every five seconds) The journal-fed classes, the misses by who told them,
/// and the allocations.
// ---- (Round 33) `VICTORY_TOLD_WC2_NOTE=1` (default off; A/B-able by `VICTORY_AB`): wc mode 2 notes what it is told
// exactly, instead of asking the kernel about its blocks.
//
// Mode 2 asks the kernel (at the drain, on the submitting thread) about every 64 KiB block a wc tell named since the
// drain before: 167 askings a frame on the prison save (`r32-gate3-prison`: "told blocks at the drains"), most of row A.
// Of the pages they find, ours (our landings into the arena, told at our write) were 1005 a frame and the title's hooked
// writers 583; 22.8 were written with no tell at all. With this switch three kinds of tell are noted by their exact
// range at the drain, as mode 1 and mode 3 note them, and their blocks are not asked:
// - ours (`SRC_OURS`, any length: we wrote exactly those bytes; held a drain more, as mode 1 holds them);
// - a hooked writer's tell after its bytes (`SRC_HOOK`) of at most `VICTORY_TOLD_WC2_NOTE_KB` (default 64): a lock
//   window's unlock (its whole lock range), the palette filler's memcpys, the 0x2e000 buffer's writers
//   (`VICTORY_TOLD_WC_SLOTS`), the FidelityFX copies; noted whole (a superset of what was written there);
// - a hooked writer's tell before its bytes (`SRC_HOOK_BEFORE`) of at most that length: noted, and again at the next drain.
// Bigger hooked tells (a big lock's whole range at its unlock), the closed windows and the hand-outs are asked as before.
// What this gives up: an untold title write in a block that only such tells named was found by mode 2's asking of the
// block at the next drain; now it is found by the net (each frame, over the blocks told in the last 64 drains) or the
// sweep, a frame later at most, and its block joins the retained set (asked by its readers) as any miss does. The told
// check (`VICTORY_TOLD_CHECK=1`) is the gate for that; mode 2's own misses line counts what the net finds.
// Measured (round 33, `r33-note1-prison` against the control `r33-base1-prison`): askings 167 against 333 a frame, kernel
// 2.40 against 2.50 ms, `told::tick and feed` 2.77 against 2.93 ms; told check 0 stale, card check THE BUG 0, the guard's
// face right; but 87 differences let off as "written after the drain (told since it)" against 0: by my reading (not
// proven) writes of windows the lock table does not see (the inner lock 0x145121690 called directly) that the asking of
// a neighbouring told block used to bring in before the submission read them.

const WC2_NOTE: &str = "VICTORY_TOLD_WC2_NOTE";

fn wc2_note_asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var(WC2_NOTE).is_ok_and(|v| v.trim() == "1") || super::ab_bit(WC2_NOTE).is_some();
        if on {
            tracing::info!(
                kb = wc2_note_kb() >> 10,
                a_b = super::ab_bit(WC2_NOTE).is_some(),
                "told: wc mode 2 notes its exact tells (VICTORY_TOLD_WC2_NOTE=1, round 33): ours, and the hooked writers' tells \
                 of at most VICTORY_TOLD_WC2_NOTE_KB, are noted by their range at the drain (held a drain more when told before \
                 the bytes), not asked of the kernel; bigger hooked tells, closed windows and hand-outs are asked as before"
            );
        }
        on
    })
}

fn wc2_note_kb() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| env_usize("VICTORY_TOLD_WC2_NOTE_KB", 64) << 10)
}

/// (Round 33) Whether a wc tell of `len` bytes by `src` is noted, not asked, now (mode 2, the switch on in this phase).
#[inline]
fn wc2_noted(src: u8, len: usize) -> bool {
    let kind = match src {
        SRC_OURS => true,
        SRC_HOOK | SRC_HOOK_BEFORE => len <= wc2_note_kb(),
        _ => false,
    };
    kind && wc2_note_asked() && super::ab_pick(WC2_NOTE).unwrap_or(true)
}

/// (Round 33) Since the line: tells noted instead of asked (count, KiB), and of them ours.
static WC2_N: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn fed_lines() {
    if live_windows() {
        let n: [u64; 2] = std::array::from_fn(|i| LIVE_N[i].swap(0, Relaxed));
        static LAST: AtomicU64 = AtomicU64::new(0);
        let frame = crate::frame::current();
        let f = frame.saturating_sub(LAST.swap(frame, Relaxed)).max(1) as f64;
        tracing::info!(
            "told wc live windows (VICTORY_TOLD_WC_LIVE_WINDOWS=1, round 33), per frame over {f:.0} frames: pages found written \
             with no tell inside a lock window open at the find (no miss: its unlock tells it) {:.1} by the readers' askings \
             (the old path), {:.1} by wc's own askings (the drains', the net's, the sweep's)",
            n[0] as f64 / f,
            n[1] as f64 / f,
        );
    }
    if wc2_note_asked() {
        let n: [u64; 3] = std::array::from_fn(|i| WC2_N[i].swap(0, Relaxed));
        static LAST: AtomicU64 = AtomicU64::new(0);
        let frame = crate::frame::current();
        let f = frame.saturating_sub(LAST.swap(frame, Relaxed)).max(1) as f64;
        tracing::info!(
            "told wc mode 2 exact notes (VICTORY_TOLD_WC2_NOTE=1, round 33), per frame over {f:.0} frames: phase {}; {:.1} tells \
             ({:.0} KiB) noted by their range instead of their blocks asked, of them ours {:.1}",
            if super::ab_pick(WC2_NOTE).unwrap_or(true) { "ON" } else { "OFF" },
            n[0] as f64 / f,
            n[1] as f64 / f / 1024.0,
            n[2] as f64 / f,
        );
    }
    let frames: [u64; 2] = [FRAMES_T[0].load(Relaxed), FRAMES_T[1].load(Relaxed)];
    let f_all = (frames[0] + frames[1]).max(1) as f64;
    *ALLOC_OF.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let ns: [u64; 4] = std::array::from_fn(|i| SELF_NS[i].swap(0, Relaxed));
    let ask: [u64; 2] = std::array::from_fn(|i| ASK_NS[i].swap(0, Relaxed));
    // (Round 15) The tells by producer: count and ms a frame (one in `TELL_SAMPLE` timed, scaled up).
    let by: [[u64; 2]; 3] = std::array::from_fn(|g| std::array::from_fn(|k| TELL_BY[g][k].swap(0, Relaxed)));
    // (Round 16) The wc retained set, the refusals and the sweep.
    if asked_t().wc_ask {
        let sweep: [u64; 3] = std::array::from_fn(|i| SWEEP_N[i].swap(0, Relaxed));
        tracing::info!(
            "told wc (VICTORY_TOLD_WC=2, round 16), per frame: on now {}; retained set {} blocks of 64 KiB (seeded by the \
             palette pool {}, from askings that found writes with no tell {}, from VICTORY_TOLD_CHECK {}: asked as the \
             round-18 line says), {:.1} retained blocks asked a frame by the drains; askings refused: runs {} (then asked block by block), \
             blocks alone {} (0 expected; any: the mode fails closed); the sweep (VICTORY_TOLD_WC_SWEEP_MB): {:.1} MiB a \
             frame, {:.1} pages found a frame, {} blocks joined the retained set; failed closed: {}; (round 17b) the palette \
             filler's memcpys hooked {}, their exact tells {:.1} a frame, {:.1} parts of 4 KiB noted from them a frame (not \
             asked), the palette seed {}",
            FED_ON[1].load(Relaxed),
            RETAINED_N[R_ALL].load(Relaxed),
            RETAINED_N[R_SEED].load(Relaxed),
            RETAINED_N[R_FOUND].load(Relaxed),
            RETAINED_N[R_CHECK].load(Relaxed),
            RETAINED_ASKED.swap(0, Relaxed) as f64 / f_all,
            WC_REFUSED[0].swap(0, Relaxed),
            WC_REFUSED[1].swap(0, Relaxed),
            sweep[0] as f64 * (BLOCK as f64 / 1048576.0) / f_all,
            sweep[1] as f64 / f_all,
            sweep[2],
            match WC_FAIL.load(Relaxed) {
                0 => "no",
                WC_FAIL_CAP => "yes (retained set over its cap)",
                WC_FAIL_REFUSED => "yes (a block the kernel refused)",
                _ => "yes (cap and refusal)",
            },
            PALETTE_HOOKED.load(Relaxed),
            EXACT_N[1].swap(0, Relaxed) as f64 / f_all,
            EXACT_N[0].swap(0, Relaxed) as f64 / f_all,
            if seed_wanted() { "on" } else { "off (VICTORY_TOLD_WC_SEED=0)" },
        );
        let l: [u64; 10] = std::array::from_fn(|i| LOCK_N[i].swap(0, Relaxed));
        let drains = l[L_DRAINS].max(1) as f64;
        tracing::info!(
            "told wc (round 18), per frame: the retained set and the open lock windows asked by {}; lock windows \
             (VICTORY_TOLD_WC_LOCKS, the generic lock 0x145121550 hooked {}): {:.1} locks entered, {:.1} closed by the unlock \
             hook, open at a drain {:.1} windows over wc ({:.1} blocks of 64 KiB), {} records forgotten (not unlocked in {} \
             frames: a window over wc then joins the retained set) and {} locks not tracked (table full: finds there are \
             retained) since the last line, {:.1} \
             pages found written in an open or closing window (not retained: a drain of another thread asked inside the \
             window), {:.1} blocks of closed windows asked by the drains, {:.1} records read a drain; retained blocks from              lock windows held over {} frames {}; (round 18b) askings refused {} since the line, askings asking them again by              halves {}, borders learned {} (in all {}: runs are cut there before they are asked), the wc net's runs joined              away {:.1} a frame (VICTORY_TOLD_NET_RUNS={}, VICTORY_TOLD_NET_EXTRA={}); (round 18c) blocks refused alone outside \
             wc's write-watched pieces {} since the line (no lost write; 0 expected: nothing is asked there now)",
            if binders_mode() { "their readers (VICTORY_TOLD_WC_RETAINED=bound: each submission's asking of what it binds, each texture refresh)" } else { "every drain (VICTORY_TOLD_WC_RETAINED=drain)" },
            LOCKS_HOOKED.load(Relaxed),
            l[L_ENTERED] as f64 / f_all,
            l[L_CLOSED] as f64 / f_all,
            l[L_OPEN] as f64 / drains,
            l[L_OPEN_BLOCKS] as f64 / drains,
            l[L_EXPIRED],
            LOCK_EXPIRE_FRAMES,
            l[L_FULL],
            l[L_FOUND_OPEN] as f64 / f_all,
            l[L_CLOSE_ASKED] as f64 / f_all,
            l[L_READS] as f64 / drains,
            LOCK_EXPIRE_FRAMES,
            RETAINED_N[R_LOCK].load(Relaxed),
            CUT_N[0].swap(0, Relaxed),
            CUT_N[1].swap(0, Relaxed),
            CUT_N[2].swap(0, Relaxed),
            WC_CUTS.lock().unwrap_or_else(|e| e.into_inner()).len(),
            NET_MERGED.swap(0, Relaxed) as f64 / f_all,
            net_runs(),
            net_extra(),
            UNWATCHED_N.swap(0, Relaxed),
        );
    }
    tracing::info!(
        "told self-check, ms a frame in told code (all threads): kernel askings' checks {:.3}, guard askings' checks {:.3}, \
         the drains' told work (registration, hooks, journal feed, net, lines) {:.3} (round 14: of it the kernel askings of \
         the told wc blocks {:.3} and of the wc net {:.3}), tells {:.3} (round 15: one in {} timed; by producer, tells meeting a \
         region a frame and ms: ours (our threads: landings, file and DirectStorage reads, mappings, descriptor records) {:.0} \
         {:.3}, the title's hooked writers (title threads; the views store stubs' marks are told by the drain) {:.0} {:.3}, \
         blocks handed out or submitted {:.0} {:.3})",
        ns[0] as f64 / 1e6 / f_all,
        ns[1] as f64 / 1e6 / f_all,
        ns[2] as f64 / 1e6 / f_all,
        ask[0] as f64 / 1e6 / f_all,
        ask[1] as f64 / 1e6 / f_all,
        ns[3] as f64 / 1e6 / f_all,
        TELL_SAMPLE,
        by[0][0] as f64 / f_all,
        by[0][1] as f64 / 1e6 / f_all,
        by[1][0] as f64 / f_all,
        by[1][1] as f64 / 1e6 / f_all,
        by[2][0] as f64 / f_all,
        by[2][1] as f64 / 1e6 / f_all
    );
    views_line(f_all);
    for m in 0..2 {
        let v: [u64; 5] = std::array::from_fn(|i| FED_N[m][i].swap(0, Relaxed));
        let verdict: [u64; 8] = std::array::from_fn(|i| FED_V[m][i].swap(0, Relaxed));
        let asked: [u64; 2] = std::array::from_fn(|i| WC_ASK_N[m][i].swap(0, Relaxed));
        if v.iter().chain(&asked).all(|&x| x == 0) {
            continue;
        }
        let f = frames[m].max(1) as f64;
        // (Round 13) What the net (and `VICTORY_TOLD_WC=2`'s askings) found, judged as the verify judges a part:
        // pages written and told since their last look are not misses; until round 12 every page found was
        // printed as "written after its tell's hold".
        tracing::info!(
            "told journal-fed (D and E's mode {m}), per frame: {:.0} parts of 4 KiB noted (of them {:.0} held from drains \
             before); the net: {:.1} askings, {:.1} MiB, {:.1} pages of 4 KiB found written; (VICTORY_TOLD_WC=2) {:.1} told \
             blocks asked at the drains in {:.1} askings; of the pages those askings found: first looks {:.1}, told since \
             their last look {:.1} (ours {:.1}, blocks handed out {:.1}, hooked writers {:.1}), late within the hold {:.1}, \
             missed {:.1} (told once, longer ago than the hold {:.1}, never told {:.1}: written with no tell since their \
             last look, 0 is the goal), pending (round 14: a playing movie's plane before its set's flush) {:.1}; the net \
             left out {:.0} blocks (asked at the same drain, or a movie's planes); on now: own {}, wc {}{}",
            v[0] as f64 / f,
            v[1] as f64 / f,
            v[2] as f64 / f,
            v[3] as f64 / 16.0 / f,
            v[4] as f64 / f,
            asked[0] as f64 / f,
            asked[1] as f64 / f,
            verdict[0] as f64 / f,
            (verdict[1] + verdict[2] + verdict[3]) as f64 / f,
            verdict[1] as f64 / f,
            verdict[2] as f64 / f,
            verdict[3] as f64 / f,
            verdict[4] as f64 / f,
            (verdict[5] + verdict[6]) as f64 / f,
            verdict[5] as f64 / f,
            verdict[6] as f64 / f,
            verdict[7] as f64 / f,
            NET_LEFT_OUT.swap(0, Relaxed),
            FED_ON[0].load(Relaxed),
            FED_ON[1].load(Relaxed),
            if asked_t().wc_ask { " (wc: VICTORY_TOLD_WC=2)" } else { "" },
        );
    }
    let samples = std::mem::take(&mut *LATE_SAMPLES.lock().unwrap_or_else(|e| e.into_inner()));
    if !samples.is_empty() {
        let mut spans: Vec<(u64, u64)> = crate::shadow::spans().into_iter().map(|(s, l, _)| (s, s + l)).collect();
        spans.sort_unstable();
        let mut union: Vec<(u64, u64)> = Vec::with_capacity(spans.len());
        for (a, b) in spans {
            match union.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => union.push((a, b)),
            }
        }
        let held = |at: u64| {
            let i = union.partition_point(|s| s.0 <= at);
            i > 0 && union[i - 1].1 > at
        };
        let read = samples.iter().filter(|&&at| held(at as u64)).count();
        for c in 0..2 {
            let by: [[u64; 5]; 4] = std::array::from_fn(|s| std::array::from_fn(|b| LATE_BY[c][s][b].swap(0, Relaxed)));
            if by.iter().flatten().all(|&x| x == 0) {
                continue;
            }
            let who = ["never told", "ours", "a block handed to the title", "a hooked writer"];
            let parts: Vec<String> = (0..4)
                .filter(|&s| by[s].iter().any(|&x| x != 0))
                .map(|s| {
                    let ages: Vec<String> =
                        (0..5).filter(|&b| by[s][b] != 0).map(|b| format!("{} drains ago {:.1}", AGES[b], by[s][b] as f64 / f_all)).collect();
                    format!("{}: {}", who[s], ages.join(", "))
                })
                .collect();
            tracing::info!(
                "told verify {}: the misses per frame, by who told the page last and how long ago: {}; of {} sampled misses \
                 (own and wc), {} lie in a host copy's span (buffers and windows)",
                CLASSES[c],
                parts.join("; "),
                samples.len(),
                read
            );
        }
    }
    let mut all: Vec<(usize, [u64; 5])> = ALLOCATIONS.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default().into_iter().collect();
    if !all.is_empty() {
        all.sort_unstable_by(|a, b| (b.1[2], b.1[1]).cmp(&(a.1[2], a.1[1])));
        let top: Vec<String> = all
            .iter()
            .take(8)
            .map(|(base, v)| {
                format!(
                    "{base:#x} (at least {:.1} MiB asked into, protection {:#x}): {:.1} askings, {:.1} MiB, {:.1} pages found",
                    v[4] as f64 / (1 << 20) as f64,
                    v[3],
                    v[0] as f64 / f_all,
                    v[1] as f64 / 16.0 / f_all,
                    v[2] as f64 / f_all
                )
            })
            .collect();
        tracing::info!(
            "ask census, other private memory by allocation, per frame (the 8 with the most pages found; the title's are \
             write-watched by victory-hle's XMemVirtualAlloc, ours are the registered kinds): {}",
            top.join("; ")
        );
    }
}

// ---- (Round 26) `VICTORY_TOLD_WC=3`: the wc arena with no kernel asking at the drains or by the open windows' readers.
//
// Mode 2's machinery stays (the lock windows, the retained set, the net, the sweep); what it asked is noted instead:
// - every tell is noted by its exact range at the drain (ours and the tells before their bytes at the next drain too, as
//   mode 1 holds them); ours are noted at the write as well when the journal is free (`watch::note_told_try`);
// - a hooked tell of `compare_min()` bytes or more (a lock's whole range at its unlock), every lock window open at the
//   drain and every window closed since the drain before are compared by 4 KiB page with a baseline (a copy of the
//   bytes we last saw there, kept in `SNAPS`); pages that changed, or that have no baseline, are noted. Pages any tell
//   notes have their baseline brought up to date first. Bytes past the drain's budget are noted whole, not compared;
// - the palette pool's window (record 0x147be0330; its filler's memcpys tell it exactly, round 17b) is not compared at
//   the drains: its unlock's compare counts what changed there with no tell (0 is the goal; any: compared at every
//   drain from then on, fail closed);
// - the retained set is asked by its readers as in mode 2 (its blocks had writes nobody told: the old path); the net and
//   the sweep ask as before and every miss they find is counted (0 is the goal) and retained.
// The compares are compare-walks, counted as such. `VICTORY_TOLD_WC3=verify` (with `2`) does the same bookkeeping beside
// mode 2 with nothing noted, and judges every wc page mode 2's askings find against it: a page found written that mode 3
// would not have noted since its last look is a miss (0 is the goal).

static WC3_LIVE: AtomicBool = AtomicBool::new(false);

/// (Round 26) Whether wc runs as mode 3 now.
#[inline]
pub(crate) fn wc3_on() -> bool {
    WC3_LIVE.load(Relaxed) && FED_ON[1].load(Relaxed)
}

/// (Round 26) `VICTORY_TOLD_WC=3`: live once the generic lock and the unlock are hooked (until then mode 2 runs: fail
/// closed); off for good once wc fails closed.
fn wc3_decide() {
    if asked_t().wc3 != ON || WC3_LIVE.load(Relaxed) {
        if WC3_LIVE.load(Relaxed) && WC_FAIL.load(Relaxed) != 0 {
            WC3_LIVE.store(false, SeqCst);
            fed_changed();
        }
        return;
    }
    static SAID: AtomicBool = AtomicBool::new(false);
    if LOCKS_HOOKED.load(Acquire) && HOOKED_WC.load(Relaxed) == 2 && WC_FAIL.load(Relaxed) == 0 {
        WC3_LIVE.store(true, SeqCst);
        fed_changed();
        tracing::info!(
            compare_kb = compare_min() >> 10,
            drain_budget_mb = drain_budget() >> 20,
            baselines_mb = snap_cap() * 4096 >> 20,
            palette = if palette_compare() { "compared at every drain (VICTORY_TOLD_WC3_PALETTE=compare)" } else { "told by its filler's memcpys, compared at its unlock" },
            "told: wc mode 3 on (VICTORY_TOLD_WC=3, round 26): no kernel asking of wc at the drains, the closed windows or \
             the open windows' readers; tells noted exactly (ours at the write too), big hooked tells and the lock windows \
             compared by 4 KiB page with what we last saw there; the retained set is still asked by its readers, the net \
             and the sweep still ask (their finds: 0 is the goal)"
        );
    } else if TOLD_NO.load(Relaxed) > 64 && !SAID.swap(true, Relaxed) {
        tracing::warn!(
            lock_hooked = LOCKS_HOOKED.load(Relaxed),
            unlock_hooked = HOOKED_WC.load(Relaxed) == 2,
            failed = WC_FAIL.load(Relaxed) != 0,
            "told: VICTORY_TOLD_WC=3 asked, but the lock windows or the unlock are not hooked (or wc failed closed): \
             wc runs as mode 2"
        );
    }
}

fn env_usize(name: &str, default: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(default)
}

/// (Round 26) `VICTORY_TOLD_WC3_COMPARE_KB` (default 64): hooked tells this long or longer are compared, not noted whole.
fn compare_min() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| env_usize("VICTORY_TOLD_WC3_COMPARE_KB", 64).max(4) << 10)
}

/// (Round 26) `VICTORY_TOLD_WC3_DRAIN_MB` (default 16): bytes compared a drain at most; the rest is noted whole.
fn drain_budget() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| env_usize("VICTORY_TOLD_WC3_DRAIN_MB", 16).clamp(1, 1024) << 20)
}

/// (Round 26) `VICTORY_TOLD_WC3_SNAP_MB` (default 128): baselines kept at most, in 4 KiB pages.
fn snap_cap() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| (env_usize("VICTORY_TOLD_WC3_SNAP_MB", 128).clamp(4, 4096) << 20) / 4096)
}

/// (Round 26) The palette's window compared at every drain: asked (`VICTORY_TOLD_WC3_PALETTE=compare`), its filler not
/// hooked, or forced by an untold change found at its unlock.
static PALETTE_FORCED: AtomicBool = AtomicBool::new(false);
fn palette_compare() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| std::env::var("VICTORY_TOLD_WC3_PALETTE").is_ok_and(|v| v.trim() == "compare"))
        || !PALETTE_HOOKED.load(Relaxed)
        || PALETTE_FORCED.load(Relaxed)
}

/// (Round 26) The lock windows over wc open at the last drain and at the one before: (start, end, record).
static WINDOWS: Mutex<(Vec<(usize, usize, usize)>, Vec<(usize, usize, usize)>)> = Mutex::new((Vec::new(), Vec::new()));
/// (Round 26) Baselines: per 4 KiB page number, the bytes we last saw there and the drain that last used them.
static SNAPS: Mutex<Option<HashMap<usize, (Box<[u8]>, u32)>>> = Mutex::new(None);
/// (Round 26, verify) The exact wc tells since the drain before (start, end, who), and ours / the tells before their
/// bytes held from it.
static V3_LIST: Mutex<Vec<(usize, usize, u8)>> = Mutex::new(Vec::new());
static V3_HELD: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());
/// (Round 26, verify) Per 4 KiB page of the wc region: the drain mode 3 would last have noted it, the drain the kernel
/// last found it (0: never).
static V3: OnceLock<(usize, Box<[AtomicU32]>, Box<[AtomicU32]>)> = OnceLock::new();
/// (Round 26) Up to 8 sample addresses of the misses since the line.
static W3_SAMPLES: Mutex<Vec<usize>> = Mutex::new(Vec::new());

const W3_LEN: usize = 31;
static W3: [AtomicU64; W3_LEN] = [const { AtomicU64::new(0) }; W3_LEN];
/// (Round 33, `VICTORY_TOLD_WC3_TAKE_GUARD=1`) Bytes our reads took from pages with a baseline and compared with it;
/// pages whose taken bytes were not the baseline's (noted again at the next drain); ns in the guard; pages the next
/// drain noted for it.
const W3_TAKE_CMP_BYTES: usize = 27;
const W3_TAKE_DIFF: usize = 28;
const W3_TAKE_NS: usize = 29;
const W3_TAKE_FORCED: usize = 30;

// ---- (Round 33) `VICTORY_TOLD_WC3_TAKE_GUARD=1` (default off): the baselines' race of round 26 guarded.
//
// The race: mode 3 notes a page of a compared range (an open lock window, a big hooked tell) when its bytes differ from
// its baseline, the bytes the drain last saw there. A copy takes a noted page at its refresh, after the drain. If the
// title writes the page between the drain's look (value A, now the baseline) and the copy's take (the copy gets B), and
// then writes A back before the next drain, that drain's compare finds A = A and notes nothing: the copy keeps B for
// good (mode 2's write-watch, reset at the drain, saw both writes). Nothing in the title rules this out (a lock window's
// field set and reset within one drain interval), so it is guarded, not argued away.
// The guard: every read of ours that takes title bytes (`host::read`: the copies' refreshes and takes, the texture
// refreshes' reads; the in-place texture hash at its end) compares what it took, page by page, with the page's baseline
// when the page has one (a bitmap says which, no lock otherwise). Different: the title wrote the page after the drain's
// look, and the page is noted at the next drain whatever its compare says (its baseline brought up to date there).
// Why that closes it: every change of a baseline comes with a note of its page at that drain (a compare that differs, a
// page with no baseline, a told page brought up to date, a forced page), so after each drain every copy either takes the
// page again or holds the baseline's bytes; a take that does not get the baseline's bytes forces the next note. So at
// any compare, a copy's bytes of a compared page are the baseline's or the page is noted then: equal bytes there mean
// the copy holds the title's bytes. The compare and the note are under the baselines' lock, as the drain's compares.
// What it does not cover: a page with no baseline (never compared: told exactly, or the net's), an in-place reader whose
// bytes change while it reads (the texture hash: its end is compared, a change and change back inside the hash itself is
// not seen), and readers that bypass `host::read` (the landings' merges, which write the card's bytes into the title).

/// (Round 33) The take guard, asked for and mode 3 live.
fn take_guard() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_TOLD_WC3_TAKE_GUARD").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::info!(
                "told: wc mode 3 take guard on (VICTORY_TOLD_WC3_TAKE_GUARD=1, round 33): our reads of pages with a baseline are \
                 compared with it; a page taken with other bytes is noted at the next drain (the baselines' race of round 26)"
            );
        }
        on
    })
}

/// (Round 33) A bit per 4 KiB page of the wc region: the page has a baseline in `SNAPS` (set and cleared under its lock).
static SNAP_BITS: OnceLock<(usize, Box<[AtomicU64]>)> = OnceLock::new();
/// (Round 33) Pages a take found with bytes other than their baseline's: noted at the next drain (pushed and taken
/// under `SNAPS`'s lock).
static TAKE_FORCE: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn snap_bits() -> Option<&'static (usize, Box<[AtomicU64]>)> {
    if let Some(b) = SNAP_BITS.get() {
        return Some(b);
    }
    let (start, end) = region_of_sub(WC_ARENA).map(|r| (r.start, r.end))?;
    let pages = (end - start).div_ceil(4096);
    Some(SNAP_BITS.get_or_init(|| (start / 4096, (0..pages.div_ceil(64)).map(|_| AtomicU64::new(0)).collect())))
}

fn snap_bit(q: usize, set: bool) {
    let Some((first, words)) = snap_bits() else {
        return;
    };
    let Some(i) = q.checked_sub(*first).filter(|&i| i / 64 < words.len()) else {
        return;
    };
    if set {
        words[i / 64].fetch_or(1 << (i % 64), Relaxed);
    } else {
        words[i / 64].fetch_and(!(1 << (i % 64)), Relaxed);
    }
}

fn snap_bit_get(q: usize) -> bool {
    let Some((first, words)) = SNAP_BITS.get() else {
        return false;
    };
    q.checked_sub(*first).filter(|&i| i / 64 < words.len()).is_some_and(|i| words[i / 64].load(Relaxed) & 1 << (i % 64) != 0)
}

/// (Round 33) After eviction: the bitmap set again from the baselines kept.
fn snap_bits_rebuild(snaps: &HashMap<usize, (Box<[u8]>, u32)>) {
    let Some((_, words)) = snap_bits() else {
        return;
    };
    for w in words.iter() {
        w.store(0, Relaxed);
    }
    for &q in snaps.keys() {
        snap_bit(q, true);
    }
}

/// (Round 33, `VICTORY_TOLD_WC3_TAKE_GUARD=1`) Our read took `len` bytes of title memory at `src` into `taken`: pages
/// with a baseline whose bytes taken differ from it are noted at the next drain.
pub(crate) fn wc3_taken(src: usize, taken: *const u8, len: usize) {
    if len == 0 || !wc3_on() || !take_guard() {
        return;
    }
    let Some((first, words)) = SNAP_BITS.get() else {
        return;
    };
    let (lo, hi) = (*first * 4096, (*first + words.len() * 64) * 4096);
    let (a, b) = (src.max(lo), src.saturating_add(len).min(hi));
    if a >= b {
        return;
    }
    let (qa, qb) = (a / 4096, b.div_ceil(4096));
    if !(qa..qb).any(snap_bit_get) {
        return;
    }
    let began = std::time::Instant::now();
    // (Round 33b) Never waits for a drain's compares (r33-m3probe1-prison: 5.3 ms a frame in the guard, most of it
    // waiting on the baselines' lock from the copy threads): busy, every page of the range with a baseline is noted at
    // the next drain unseen (the safe side).
    let snaps = match SNAPS.try_lock() {
        Ok(s) => s,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            let pages: Vec<usize> = (qa..qb).filter(|&q| snap_bit_get(q)).collect();
            W3[W3_TAKE_DIFF].fetch_add(pages.len() as u64, Relaxed);
            TAKE_FORCE.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&pages);
            W3[W3_TAKE_NS].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
            return;
        }
    };
    let Some(map) = snaps.as_ref() else {
        return;
    };
    let mut diff: Vec<usize> = Vec::new();
    let mut bytes = 0u64;
    for q in qa..qb {
        if !snap_bit_get(q) {
            continue;
        }
        let Some((base, _)) = map.get(&q) else {
            continue;
        };
        let (pa, pb) = ((q * 4096).max(a), ((q + 1) * 4096).min(b));
        // SAFETY: `taken` holds the `len` bytes our read just copied from `src`.
        let got = unsafe { std::slice::from_raw_parts(taken.add(pa - src), pb - pa) };
        bytes += (pb - pa) as u64;
        if got != &base[pa - q * 4096..pb - q * 4096] {
            diff.push(q);
        }
    }
    if !diff.is_empty() {
        W3[W3_TAKE_DIFF].fetch_add(diff.len() as u64, Relaxed);
        TAKE_FORCE.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&diff);
    }
    drop(snaps);
    W3[W3_TAKE_CMP_BYTES].fetch_add(bytes, Relaxed);
    W3[W3_TAKE_NS].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
}
/// Bytes compared; pages found changed against a baseline; pages with no baseline (noted); hooked tells compared
/// instead of noted whole, and their KiB; hooked tells noted whole, KiB; window ranges compared (open and closed).
const W3_CMP_BYTES: usize = 0;
const W3_CMP_FOUND: usize = 1;
const W3_CMP_NEW: usize = 2;
const W3_HOOK_CMP: usize = 3;
const W3_HOOK_CMP_KB: usize = 4;
const W3_HOOK_WHOLE_KB: usize = 5;
const W3_WINDOWS: usize = 6;
/// Ours noted at the write (4 KiB pages), left to the drain (the journal busy).
const W3_OURS_NOW: usize = 7;
const W3_OURS_LATER: usize = 8;
/// Baselines dropped (the cap).
const W3_EVICT: usize = 9;
/// Verify: pages found covered, missed (of them by the readers' askings), first looks.
const W3_V_COVERED: usize = 10;
const W3_V_MISS: usize = 11;
const W3_V_FIRST: usize = 12;
/// Mode 3: the net's and the sweep's misses (of them in pages told once, longer ago).
const W3_NET_MISS: usize = 13;
const W3_NS: usize = 14;
/// The palette's pages changed at its unlock with no tell since their baseline.
const W3_PAL_UNTOLD: usize = 15;
/// KiB noted whole past the drain's compare budget; KiB not readable (left out).
const W3_OVER_BUDGET_KB: usize = 16;
const W3_UNREADABLE_KB: usize = 17;
const W3_V_MISS_READERS: usize = 18;
const W3_DRAINS: usize = 19;
const W3_NET_MISS_TOLD: usize = 20;
/// Verify: pages mode 3 would have stamped (whole and compared).
const W3_V_STAMPED: usize = 21;
/// Verify: misses in blocks of the retained set now.
const W3_V_MISS_RETAINED: usize = 22;
/// Verify: pages found written whose bytes equal mode 3's baseline (same-value writes; not counted as misses).
const W3_V_SAME: usize = 23;
/// (Round 26b) ns of the compares of hooked tells, of open windows; verify: pages told during the drain that found them.
const W3_NS_HOOKS: usize = 24;
const W3_NS_WINDOWS: usize = 25;
const W3_V_DURING: usize = 26;

/// (Round 26b) The told stamp of the 4 KiB part at `at` (0: none, or not a 4 KiB told region).
fn told_stamp(at: usize) -> u32 {
    region(at).filter(|r| r.shift == 12).map_or(0, |r| r.told[(at - r.start) >> 12].load(Relaxed))
}

fn miss_sample(at: usize) {
    let mut s = W3_SAMPLES.lock().unwrap_or_else(|e| e.into_inner());
    if s.len() < 8 {
        s.push(at);
    }
    drop(s);
    probe_wanted(at);
}

/// The 4 KiB page numbers of a journal page `page64` (a 64 KiB number) with `parts` (a bit per 4 KiB).
fn parts_4k(page64: usize, parts: u16) -> impl Iterator<Item = usize> {
    (0..16).filter(move |k| parts & (1 << k) != 0).map(move |k| page64 * (BLOCK / 4096) + k)
}

/// Sorted 4 KiB page numbers as journal pages: (64 KiB number, a bit per 4 KiB).
fn pages_64k(pages: &[usize]) -> Vec<(usize, u16)> {
    let mut out: Vec<(usize, u16)> = Vec::new();
    for &q in pages {
        let (page, bit) = (q * 4096 / BLOCK, 1u16 << (q * 4096 % BLOCK / 4096));
        match out.last_mut() {
            Some((p, parts)) if *p == page => *parts |= bit,
            _ => out.push((page, bit)),
        }
    }
    out
}

/// The told stamps of the found 4 KiB pages, as a hooked writer's (the net then judges them covered).
fn stamp_found(pages: &[usize], now: u32) {
    let mut last: Option<&'static Region> = None;
    for &q in pages {
        let at = q * 4096;
        let r = match last.filter(|r| (r.start..r.end).contains(&at)) {
            Some(r) => r,
            None => match region(at) {
                Some(r) => {
                    last = Some(r);
                    r
                }
                None => continue,
            },
        };
        let p = (at - r.start) >> r.shift;
        r.told[p].store(now, Relaxed);
        r.src[p].store(SRC_HOOK, Relaxed);
    }
}

/// The runs of `[a, b)` (4 KiB-aligned) inside wc's write-watched pieces (`pieces`, bytes, sorted): committed
/// read-write by `wc_arena` at its mapping and released only with the whole arena. (Round 26b) Round 26 asked
/// `VirtualQuery` per range: inside the arena's one big region it walks to the region's end (round 11: 0.5-8 ms a
/// call), most of r26-wc3-verify's 147 ms a frame.
fn readable_runs(pieces: &[(usize, usize)], a: usize, b: usize, mut f: impl FnMut(usize, usize)) {
    let (a, b) = (a & !4095, b.div_ceil(4096) * 4096);
    for &(pa, pb) in pieces {
        let (x, y) = (a.max(pa), b.min(pb));
        if x < y {
            f(x, y);
        }
    }
}

/// (Round 26, each drain, mode 3 or its verify) Baselines brought up to date for the 4 KiB pages `noted` (the drain's
/// tells), then the hooked tells kept for a compare (`hooks`), the windows open now (the palette's only if
/// [`palette_compare`]) and those closed since the drain before compared with them by 4 KiB page. The pages that
/// changed, or have no baseline, or lie past the drain's budget, sorted.
fn wc3_compares(hooks: &[(usize, usize)], noted: &[usize], now: u32) -> Vec<usize> {
    let began = std::time::Instant::now();
    W3[W3_DRAINS].fetch_add(1, Relaxed);
    let image = crate::loadmeter::title_range().0;
    let palette = if image != 0 { image + 0x07be_0330 } else { usize::MAX };
    let (open_now, closed): (Vec<(usize, usize, usize)>, Vec<(usize, usize, usize)>) = {
        let w = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        let closed = w.1.iter().copied().filter(|b| !w.0.iter().any(|o| o.2 == b.2 && o.0 == b.0)).collect();
        (w.0.clone(), closed)
    };
    // The palette's record is one global for its three instances: its unlock's tell is the instance it held (the
    // window of the drain before, when the next frame's lock has already taken the record again).
    let is_pal = |a: usize, b: usize| open_now.iter().chain(closed.iter()).any(|w| w.2 == palette && (w.0, w.1) == (a, b));
    let pal_each = palette_compare();
    let pieces: Vec<(usize, usize)> = wc_pieces().into_iter().map(|(a, b)| (a * BLOCK, b * BLOCK)).collect();
    // (range, the palette's at its unlock: changes there are untold)
    let mut ranges: Vec<(usize, usize, bool, bool)> = Vec::new();
    for &(a, b) in hooks {
        let pal = !pal_each && is_pal(a, b);
        ranges.push((a, b, pal, true));
        W3[W3_HOOK_CMP].fetch_add(1, Relaxed);
        W3[W3_HOOK_CMP_KB].fetch_add(((b - a) >> 10) as u64, Relaxed);
    }
    // (Round 26b) Not the windows closed since the drain before: the hooked unlock tells each one's range, compared (or
    // noted whole) above; a forgotten record's window joins the retained set (`locks_rebuild`).
    for w in open_now.iter().filter(|w| w.2 != palette || pal_each) {
        ranges.push((w.0, w.1, false, false));
        W3[W3_WINDOWS].fetch_add(1, Relaxed);
    }
    let mut snaps = SNAPS.lock().unwrap_or_else(|e| e.into_inner());
    let snaps = snaps.get_or_insert_with(HashMap::new);
    let mut out: Vec<usize> = Vec::new();
    // (Round 33, `VICTORY_TOLD_WC3_TAKE_GUARD=1`) Pages a take found with bytes other than their baseline's: noted now,
    // their baseline brought up to date (under this lock, as the guard pushed them).
    let forced = std::mem::take(&mut *TAKE_FORCE.lock().unwrap_or_else(|e| e.into_inner()));
    if !forced.is_empty() {
        W3[W3_TAKE_FORCED].fetch_add(forced.len() as u64, Relaxed);
        for &q in &forced {
            readable_runs(&pieces, q * 4096, q * 4096 + 4096, |a, b| {
                for p in a / 4096..b / 4096 {
                    if let Some((base, used)) = snaps.get_mut(&p) {
                        // SAFETY: committed, readable title memory (inside the arena's pieces); read as the copies read it.
                        unsafe { std::ptr::copy_nonoverlapping((p * 4096) as *const u8, base.as_mut_ptr(), 4096) };
                        crate::wcread::ours(p * 4096, 4096);
                        *used = now;
                    }
                }
            });
            out.push(q);
        }
    }
    // The tells' pages first: what they noted is what the copies take; a later compare starts from it.
    let mut i = 0;
    while i < noted.len() {
        let mut j = i + 1;
        while j < noted.len() && noted[j] == noted[j - 1] + 1 {
            j += 1;
        }
        if noted[i..j].iter().any(|q| snaps.contains_key(q)) {
            readable_runs(&pieces, noted[i] * 4096, noted[j - 1] * 4096 + 4096, |a, b| {
                for q in a / 4096..b / 4096 {
                    if let Some((base, used)) = snaps.get_mut(&q) {
                        // SAFETY: committed, readable title memory (just queried); read as the copies read it.
                        unsafe { std::ptr::copy_nonoverlapping((q * 4096) as *const u8, base.as_mut_ptr(), 4096) };
                        crate::wcread::ours(q * 4096, 4096);
                        *used = now;
                    }
                }
            });
        }
        i = j;
    }
    let mut budget = drain_budget();
    let mut untold: Vec<usize> = Vec::new();
    let guard = take_guard();
    for (a, b, pal, hook) in ranges {
        let range_at = std::time::Instant::now();
        {
            readable_runs(&pieces, a, b, |s, e| {
                for q in s / 4096..e / 4096 {
                    if budget < 4096 {
                        W3[W3_OVER_BUDGET_KB].fetch_add(4, Relaxed);
                        out.push(q);
                        continue;
                    }
                    budget -= 4096;
                    W3[W3_CMP_BYTES].fetch_add(4096, Relaxed);
                    // (Round 33) Compared in place, copied only when it differs (round 26 copied every page first:
                    // twice the memory traffic for the pages that did not change, most of them). A write between
                    // the compare and the copy lands in the baseline too: the page is noted either way.
                    // SAFETY: committed, readable title memory (inside the arena's pieces); read as the copies read it.
                    let title = unsafe { std::slice::from_raw_parts((q * 4096) as *const u8, 4096) };
                    crate::wcread::ours(q * 4096, 4096);
                    match snaps.get_mut(&q) {
                        Some((base, used)) => {
                            *used = now;
                            if base[..] != title[..] {
                                base.copy_from_slice(title);
                                W3[W3_CMP_FOUND].fetch_add(1, Relaxed);
                                out.push(q);
                                // (Round 26b) A page told during this drain is no untold change: its tell is
                                // noted at the next drain.
                                if pal && told_stamp(q * 4096) != now + 1 {
                                    untold.push(q);
                                }
                            }
                        }
                        None => {
                            if snaps.len() >= snap_cap() {
                                let before = snaps.len();
                                snaps.retain(|_, v| now.wrapping_sub(v.1) < 256);
                                if snaps.len() >= snap_cap() {
                                    snaps.clear();
                                }
                                W3[W3_EVICT].fetch_add((before - snaps.len()) as u64, Relaxed);
                                if guard {
                                    snap_bits_rebuild(snaps);
                                }
                            }
                            snaps.insert(q, (title.to_vec().into_boxed_slice(), now));
                            if guard {
                                snap_bit(q, true);
                            }
                            W3[W3_CMP_NEW].fetch_add(1, Relaxed);
                            out.push(q);
                        }
                    }
                }
            });
        }
        W3[if hook { W3_NS_HOOKS } else { W3_NS_WINDOWS }].fetch_add(range_at.elapsed().as_nanos() as u64, Relaxed);
    }
    if !untold.is_empty() {
        W3[W3_PAL_UNTOLD].fetch_add(untold.len() as u64, Relaxed);
        for &q in untold.iter().take(4) {
            miss_sample(q * 4096);
        }
        if !PALETTE_FORCED.swap(true, Relaxed) {
            tracing::warn!(
                pages = untold.len(),
                first = format_args!("{:#x}", untold[0] * 4096),
                "told: wc mode 3 (round 26): the palette pool's unlock found pages changed that its filler's memcpys did \
                 not tell: its window is compared at every drain from now on (fail closed)"
            );
        }
    }
    out.sort_unstable();
    out.dedup();
    W3[W3_NS].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
    out
}

/// (Round 26, `VICTORY_TOLD_WC3=verify`, each drain before its askings) What mode 3 would note now: the exact tells
/// (ours and the tells before their bytes again at the next drain), the compares. Stamped per 4 KiB page.
fn v3_drain(now: u32) {
    let v = V3.get_or_init(|| {
        let (start, end) = region_of_sub(WC_ARENA).map_or((0, 0), |r| (r.start, r.end));
        let n = (end - start).div_ceil(4096);
        (start, (0..n).map(|_| AtomicU32::new(0)).collect(), (0..n).map(|_| AtomicU32::new(0)).collect())
    });
    let list = std::mem::take(&mut *V3_LIST.lock().unwrap_or_else(|e| e.into_inner()));
    let mut whole = std::mem::take(&mut *V3_HELD.lock().unwrap_or_else(|e| e.into_inner()));
    let (mut hooks, mut held) = (Vec::new(), Vec::new());
    for (a, b, src) in list {
        if src == SRC_HOOK && b - a >= compare_min() {
            hooks.push((a, b));
        } else {
            if src == SRC_HOOK {
                W3[W3_HOOK_WHOLE_KB].fetch_add(((b - a) >> 10) as u64, Relaxed);
            }
            whole.push((a, b));
            if src == SRC_OURS || src == SRC_HOOK_BEFORE {
                held.push((a, b));
            }
        }
    }
    *V3_HELD.lock().unwrap_or_else(|e| e.into_inner()) = held;
    let stamp = |q: usize| {
        if let Some(i) = (q * 4096).checked_sub(v.0).map(|o| o / 4096).filter(|&i| i < v.1.len()) {
            v.1[i].store(now, Relaxed);
            W3[W3_V_STAMPED].fetch_add(1, Relaxed);
        }
    };
    let mut noted: Vec<usize> = whole.iter().flat_map(|&(a, b)| a / 4096..b.div_ceil(4096)).collect();
    noted.sort_unstable();
    noted.dedup();
    for &q in &noted {
        stamp(q);
    }
    for q in wc3_compares(&hooks, &noted, now) {
        stamp(q);
    }
}

/// (Round 32, diagnostics) Per lock slot: the told number (drains) when its record was last locked.
#[cfg(feature = "diagnostics")]
static LOCK_AT: [AtomicU64; LOCK_SLOTS] = [const { AtomicU64::new(0) }; LOCK_SLOTS];

/// (Round 32, the told check's wc differences) A lock window open now (its record locked and not unlocked) over `p`:
/// (record, ptr, bytes, the drains between its lock and now: 0 = locked since the last drain, whether the last
/// drain's rebuild had `p`'s block open).
#[cfg(feature = "diagnostics")]
pub(super) fn wc_window_at(p: usize) -> Option<(usize, usize, usize, u64, bool)> {
    let now = TOLD_NO.load(Relaxed);
    for (i, s) in LOCKS.iter().enumerate() {
        let rec = s[0].load(Acquire);
        if rec <= 1 {
            continue;
        }
        // The pointer and bytes the drain last read (no record read here: cheap), else the record itself.
        let (mut ptr, mut bytes) = (s[3].load(Relaxed), s[4].load(Relaxed));
        if ptr == 0 || bytes == 0 {
            match read_record(rec) {
                Some(r) => (ptr, bytes) = r,
                None => continue,
            }
        }
        if ptr <= p && p < ptr + bytes {
            return Some((rec, ptr, bytes, now.saturating_sub(LOCK_AT[i].load(Relaxed)), open_block(p / BLOCK)));
        }
    }
    None
}

/// (Round 32, `VICTORY_PROBE_SPAN`) The unlocks of 64 KiB or more: (record, ptr, bytes, mode, how many, the told
/// number at the last).
#[cfg(feature = "diagnostics")]
static BIG_UNLOCKS: Mutex<Vec<(usize, usize, usize, u8, u64, u64)>> = Mutex::new(Vec::new());

#[cfg(feature = "diagnostics")]
fn big_unlock_note(l: usize, ptr: usize, len: usize, mode: u8) {
    let Ok(mut v) = BIG_UNLOCKS.try_lock() else {
        return;
    };
    let now = TOLD_NO.load(Relaxed);
    if let Some(e) = v.iter_mut().find(|e| e.0 == l && e.1 == ptr && e.2 == len) {
        e.3 = mode;
        e.4 += 1;
        e.5 = now;
    } else if v.len() < 256 {
        v.push((l, ptr, len, mode, 1, now));
    }
}

/// (Round 32, the told check's wc samples) What the told side knows of wc address `p`: its 64 KiB block retained,
/// open (a lock window at the last drain), inside the journal-fed pieces (what mode 3 compares); the big unlocks over it.
#[cfg(feature = "diagnostics")]
pub(super) fn wc_stale_info(p: usize) -> String {
    let b = p / BLOCK;
    let retained = match (WC_BITS.get(), RETAINED.get()) {
        (Some((first, blocks, _, _)), Some(ret)) if b >= *first && b < first + blocks => {
            ret[(b - first) / 64].load(Relaxed) & 1u64 << ((b - first) % 64) != 0
        }
        _ => false,
    };
    let fed = wc_pieces().iter().any(|&(x, y)| (x..y).contains(&b));
    let now = TOLD_NO.load(Relaxed);
    let unlocks: Vec<String> = BIG_UNLOCKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|e| e.1 <= p && p < e.1 + e.2)
        .take(4)
        .map(|e| format!("rec {:#x} {:#x}+{:#x} mode {} x{} last {} drains ago", e.0, e.1, e.2, e.3, e.4, now.saturating_sub(e.5)))
        .collect();
    format!(
        "block retained {retained}, open {}, in the arena's compare pieces {fed}, wc3 {}; big unlocks over it [{}]",
        open_block(b),
        wc3_on(),
        unlocks.join(", ")
    )
}

/// (Round 32, `VICTORY_PROBE_SPAN`) The big unlocks' list for the told check's line: the ones over `[a, b)`.
#[cfg(feature = "diagnostics")]
pub(super) fn big_unlocks_over(a: usize, b: usize) -> String {
    let now = TOLD_NO.load(Relaxed);
    let v: Vec<String> = BIG_UNLOCKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|e| e.1 < b && a < e.1 + e.2)
        .take(12)
        .map(|e| format!("rec {:#x} {:#x}+{:#x} mode {} x{} last {} drains ago", e.0, e.1, e.2, e.3, e.4, now.saturating_sub(e.5)))
        .collect();
    v.join(", ")
}

/// (Round 32, the told check's wc samples) Mode 3's baseline of the 4 bytes at `at` (what it last saw there), if it
/// keeps one for the page.
#[cfg(feature = "diagnostics")]
pub(super) fn wc3_baseline4(at: usize) -> Option<[u8; 4]> {
    let o = at % 4096;
    if o > 4092 {
        return None;
    }
    let snaps = SNAPS.lock().unwrap_or_else(|e| e.into_inner());
    let (base, _) = snaps.as_ref()?.get(&(at / 4096))?;
    Some([base[o], base[o + 1], base[o + 2], base[o + 3]])
}

/// (Round 26, verify) A wc page an asking found written: covered if mode 3 would have noted it since the kernel last
/// found it, else a miss.
fn v3_judge(at: usize, now: u32) {
    let Some(v) = V3.get() else {
        return;
    };
    let Some(i) = at.checked_sub(v.0).map(|o| o / 4096).filter(|&i| i < v.1.len()) else {
        return;
    };
    let prev = v.2[i].swap(now, Relaxed);
    if prev == 0 {
        W3[W3_V_FIRST].fetch_add(1, Relaxed);
    } else if v.1[i].load(Relaxed) > prev {
        W3[W3_V_COVERED].fetch_add(1, Relaxed);
    } else if bink_plane(at, 4096) {
        // A playing movie's plane before its set's flush: pending, as mode 2 judges it.
        W3[W3_V_COVERED].fetch_add(1, Relaxed);
    } else if told_stamp(at) == now + 1 {
        // (Round 26b) Told during this drain (after its submit call began): both modes deliver it for the next
        // submission (mode 2 now only when its asking happens to come after the write). Not a miss.
        W3[W3_V_DURING].fetch_add(1, Relaxed);
    } else if SNAPS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&(at / 4096))).is_some_and(|(base, _)| {
        // Written, but its bytes are what mode 3 last saw there: a write of the same values (mode 3's compare skips it;
        // harmless unless a copy took the page between that look and this one). Counted apart.
        let mut page = [0u8; 4096];
        // SAFETY: the kernel just found this page written: committed title memory, read as the copies read it.
        unsafe { std::ptr::copy_nonoverlapping((at & !4095) as *const u8, page.as_mut_ptr(), 4096) };
        crate::wcread::ours(at & !4095, 4096);
        base[..] == page[..]
    }) {
        W3[W3_V_SAME].fetch_add(1, Relaxed);
    } else {
        W3[W3_V_MISS].fetch_add(1, Relaxed);
        if ask_cause() == CAUSE_OLD {
            W3[W3_V_MISS_READERS].fetch_add(1, Relaxed);
        }
        // In a block of the retained set: mode 3 asks it of its readers too (where a fresh mode-3 run has it retained).
        let b = at / BLOCK;
        if let (Some((first, blocks, _, _)), Some(ret)) = (WC_BITS.get(), RETAINED.get())
            && b >= *first
            && b < first + blocks
            && ret[(b - first) / 64].load(Relaxed) & 1u64 << ((b - first) % 64) != 0
        {
            W3[W3_V_MISS_RETAINED].fetch_add(1, Relaxed);
        }
        miss_sample(at);
    }
}

/// (Round 26) Per frame since the scoreboard last asked: wc's compare-walk MiB, pages they found, the net's and the
/// sweep's misses, the verify's misses, and the mode (0 off, 1 verify, 3 on).
pub(crate) fn wc3_score(frames: f64) -> (u8, f64, f64, f64, f64, f64) {
    static SEEN: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
    let take = |k: usize, w: usize| {
        let v = W3[w].load(Relaxed);
        v.saturating_sub(SEEN[k].swap(v, Relaxed)) as f64 / frames
    };
    let mode = if wc3_on() {
        3
    } else if asked_t().wc3 == VERIFY {
        1
    } else {
        0
    };
    (mode, take(0, W3_CMP_BYTES) / (1 << 20) as f64, take(1, W3_CMP_FOUND) + take(2, W3_CMP_NEW), take(3, W3_NET_MISS), {
        let v = W3[W3_V_MISS].load(Relaxed);
        static SEEN_V: AtomicU64 = AtomicU64::new(0);
        v.saturating_sub(SEEN_V.swap(v, Relaxed)) as f64 / frames
    }, take(4, W3_NS) / 1e6)
}

/// (Round 26, every 5 s) wc mode 3's line (or its verify's).
fn wc3_line() {
    if asked_t().wc3 == OFF {
        return;
    }
    static LAST: AtomicU64 = AtomicU64::new(0);
    let frame = crate::frame::current();
    let frames = frame.saturating_sub(LAST.swap(frame, Relaxed)).max(1) as f64;
    static SEEN: [AtomicU64; W3_LEN] = [const { AtomicU64::new(0) }; W3_LEN];
    let d: [f64; W3_LEN] = std::array::from_fn(|k| {
        let v = W3[k].load(Relaxed);
        v.saturating_sub(SEEN[k].swap(v, Relaxed)) as f64 / frames
    });
    let samples: Vec<String> = std::mem::take(&mut *W3_SAMPLES.lock().unwrap_or_else(|e| e.into_inner())).iter().map(|a| format!("{a:#x}")).collect();
    let snaps = SNAPS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, HashMap::len);
    let common = format!(
        "compares (compare-walks, not kernel askings) {:.2} MiB a frame in {:.2} ms a frame on the drain thread (round 26b: hooked tells {:.2} ms, open windows {:.2} ms), {:.1} pages of 4 KiB \
         changed and {:.1} with no baseline (noted), {:.1} window ranges and {:.1} hooked tells ({:.0} KiB) compared, {:.0} KiB of \
         hooked tells noted whole (under VICTORY_TOLD_WC3_COMPARE_KB), {:.0} KiB noted whole past the drain's budget, {:.0} KiB not \
         readable (left out); baselines {snaps} pages ({:.1} dropped a frame); the palette's untold changes at its unlock {:.1} \
         (0 is the goal; palette {}); (round 33) the take guard {}: {:.2} MiB taken compared with their baseline in {:.2} ms, \
         {:.1} pages taken with other bytes than the baseline's (the race of round 26: noted again), {:.1} noted for it",
        d[W3_CMP_BYTES] / (1 << 20) as f64,
        d[W3_NS] / 1e6,
        d[W3_NS_HOOKS] / 1e6,
        d[W3_NS_WINDOWS] / 1e6,
        d[W3_CMP_FOUND],
        d[W3_CMP_NEW],
        d[W3_WINDOWS],
        d[W3_HOOK_CMP],
        d[W3_HOOK_CMP_KB],
        d[W3_HOOK_WHOLE_KB],
        d[W3_OVER_BUDGET_KB],
        d[W3_UNREADABLE_KB],
        d[W3_EVICT],
        d[W3_PAL_UNTOLD],
        if palette_compare() { "compared at every drain" } else { "told by its filler, compared at its unlock" },
        if take_guard() { "on (VICTORY_TOLD_WC3_TAKE_GUARD=1)" } else { "off" },
        d[W3_TAKE_CMP_BYTES] / (1 << 20) as f64,
        d[W3_TAKE_NS] / 1e6,
        d[W3_TAKE_DIFF],
        d[W3_TAKE_FORCED],
    );
    if wc3_on() {
        tracing::info!(
            "told wc mode 3 (VICTORY_TOLD_WC=3, round 26), per frame over {frames:.0} frames: on; ours noted at the write {:.1} \
             pages (left to the drain, the journal busy: {:.1}); {common}; the net's and the sweep's misses {:.1} (of them \
             in pages told once, longer ago {:.1}; 0 is the goal: retained, probed); samples [{}]",
            d[W3_OURS_NOW],
            d[W3_OURS_LATER],
            d[W3_NET_MISS],
            d[W3_NET_MISS_TOLD],
            samples.join(", ")
        );
    } else if asked_t().wc3 == VERIFY {
        tracing::info!(
            "told wc mode 3 verify (VICTORY_TOLD_WC3=verify, round 26; mode 2 runs), per frame over {frames:.0} frames: pages \
             mode 2's askings found written {:.1}: covered by what mode 3 would have noted {:.1}, MISSED {:.1} (0 is the goal; \
             of them found by the readers' askings {:.1}, in blocks of the retained set {:.1}), written with the bytes mode 3 last saw there (its compare skips them: not misses) {:.1}, told during the drain that found them (round 26b: for the next submission in both modes, not misses) {:.1}, first looks {:.1}; pages mode 3 would have noted {:.1}; {common}; \
             miss samples [{}]",
            d[W3_V_COVERED] + d[W3_V_MISS] + d[W3_V_SAME] + d[W3_V_DURING] + d[W3_V_FIRST],
            d[W3_V_COVERED],
            d[W3_V_MISS],
            d[W3_V_MISS_READERS],
            d[W3_V_MISS_RETAINED],
            d[W3_V_SAME],
            d[W3_V_DURING],
            d[W3_V_FIRST],
            d[W3_V_STAMPED],
            samples.join(", ")
        );
    } else {
        tracing::info!("told wc mode 3 (round 26): asked, not live (wc is mode 2 or off now)");
    }
}

/// (The where-meter) The told class of `at`, if it lies in a registered region.
pub(crate) fn class_at(at: usize) -> Option<usize> {
    region(at).map(|r| CLASS_OF[r.sub as usize])
}

/// (Round 11) Adds the time from `.1` to its drop into `.0`.
struct Timed(&'static AtomicU64, std::time::Instant);

impl Drop for Timed {
    fn drop(&mut self) {
        self.0.fetch_add(self.1.elapsed().as_nanos() as u64, Relaxed);
    }
}
