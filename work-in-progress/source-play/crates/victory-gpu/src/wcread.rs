//! (Round 27) Who reads the title's write-combined ("wc") arena on the CPU, a frame:
//! `VICTORY_WC_READ_CENSUS=1` (diagnostics builds; default off; changes nothing the title or the card sees).
//!
//! Why: in card memory the CPU maps (a GPU upload heap through the BAR) a CPU read costs ~25 ns a byte with ordinary
//! loads (`fault-sites\zero-copy-feasibility.md` §9.2), so the arena can live there only if almost nothing reads it.
//!
//! What it counts:
//! - **Ours**, exactly: every read of title memory by the layer that goes through `host::read` (refreshes, takes,
//!   copies of title copies, texture detiles and hashes, checks: `copy_mapped`, `read_into`, ...), and the direct
//!   readers beside it (mode 3's compares, the in-place texture hash, the landings' merges, the descriptor records'
//!   compare), by call site (`#[track_caller]`: the first caller outside the track-caller chain), bytes that lie in
//!   the arena only.
//! - **The title**, sampled: once a second a rolling set of the arena's 64 KiB blocks (`VICTORY_WC_READ_CENSUS_MB`,
//!   default 160 MiB a round; the shared section window and the demand-readback windows are left out) gets
//!   `PAGE_GUARD` on top of its read-write protection for one frame (blocks the guards hold or leave alone are not
//!   touched; under the guards' lock). The first access to each 4 KiB page then raises a guard violation, which
//!   [`fault`] (first in `watch`'s vectored handler) notes: read or write, the thread, and 8 frames of the stack; the
//!   system has already dropped the guard bit, so the access goes on as if nothing happened. The first frame in the
//!   title's image or in ours decides who it was (frames in system modules and in hook stubs are skipped, so the
//!   title's `memcpy` is the title's). Kernel writes for the title disarm their blocks first ([`kernel_writing`]).
//!   Limits: one note per page per round (the first access); a page the title writes first and then reads in the
//!   same frame is a write.
//! - Per page read: what lies there (a title buffer and its size, a texture whose staging the layer made, else
//!   "other"), and whether shaders were declared to write its block ([`gpu_wrote`]): the title reading back what
//!   the card wrote.
//! - Textures whose memory lies in the arena ([`texture`]): count and MiB, where.
//!
//! Line every 5 s: `wc read census (VICTORY_WC_READ_CENSUS=1, round 27) ...`.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::{AcqRel, Acquire, Relaxed, Release}};
use std::sync::{Mutex, OnceLock, RwLock};

const BLOCK: usize = 64 << 10;
const PAGE: usize = 4 << 10;
const DEPTH: usize = 8;
const STATUS_GUARD_PAGE_VIOLATION: i32 = 0x8000_0001_u32 as i32;

/// `VICTORY_WC_READ_CENSUS=1`, diagnostics builds only.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    cfg!(feature = "diagnostics") && *ON.get_or_init(|| std::env::var("VICTORY_WC_READ_CENSUS").is_ok_and(|v| v.trim() == "1"))
}

/// Set once the arena is known and the census is on: the cheap test of every counter.
static LIVE: AtomicBool = AtomicBool::new(false);
/// The arena: start, end.
static ARENA: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
/// The shared section window in it: start, end.
static WINDOW: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

/// (`ledger::told_region`, victory-hle's `wc_arena::map`) The title's wc arena is `[start, start + len)`.
pub(crate) fn arena(start: usize, len: usize) {
    if len == 0 {
        return;
    }
    ARENA[1].store(start + len, Relaxed);
    ARENA[0].store(start, Release);
    if !on() {
        return;
    }
    let _ = GPU_BLOCKS.set((0..len.div_ceil(BLOCK).div_ceil(64)).map(|_| AtomicU64::new(0)).collect());
    LIVE.store(true, Release);
    // (Round 28B, `VICTORY_WC_INPLACE=1`) The arena is the card's memory: no guard can be set on it, so the title's
    // side is not sampled; ours are counted by call site as before.
    if crate::wcinplace::live() {
        tracing::info!(start = format_args!("{start:#x}"), len, "wc read census on (round 28B, the arena in place): our reads by call site only");
        return;
    }
    tracing::info!(
        start = format_args!("{start:#x}"),
        len,
        "wc read census on (VICTORY_WC_READ_CENSUS=1, round 27): our reads of the arena counted by call site; the title's \
         sampled with PAGE_GUARD on {} MiB of it a round for one frame, every {} ms after {} s; a measuring run, not a timing run",
        round_mb(),
        every_ms(),
        delay_s()
    );
    if let Err(e) = std::thread::Builder::new().name("victory-wc-census".into()).spawn(run) {
        tracing::warn!(error = %e, "wc read census: no thread for the title's reads");
    }
}

/// (`inplace::title_memory_wc_section`) The arena's shared section window.
pub(crate) fn window(start: usize, len: usize) {
    WINDOW[0].store(start, Relaxed);
    WINDOW[1].store(start + len, Relaxed);
}

/// The arena's shared section window (start, end); (0, 0) without one.
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(crate) fn window_span() -> (usize, usize) {
    (WINDOW[0].load(Relaxed), WINDOW[1].load(Relaxed))
}

/// The arena (start, end); (0, 0) before it is made.
pub(crate) fn span() -> (usize, usize) {
    (ARENA[0].load(Acquire), ARENA[1].load(Relaxed))
}

/// Bytes of `[at, at + len)` that lie in the arena.
#[inline]
fn overlap(at: usize, len: usize) -> usize {
    let (a, b) = span();
    let (from, to) = (at.max(a), at.saturating_add(len).min(b));
    to.saturating_sub(from)
}

fn number(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

fn round_mb() -> u64 {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| number("VICTORY_WC_READ_CENSUS_MB", 160).clamp(1, 1280))
}

fn every_ms() -> u64 {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| number("VICTORY_WC_READ_CENSUS_EVERY_MS", 1000).clamp(100, 60_000))
}

fn delay_s() -> u64 {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| number("VICTORY_WC_READ_CENSUS_DELAY_S", 20).min(3600))
}

// --- Ours, by call site ---

struct Site {
    key: AtomicUsize,
    calls: AtomicU64,
    bytes: AtomicU64,
}

const SITES: usize = 512;
static SITE_TABLE: [Site; SITES] =
    [const { Site { key: AtomicUsize::new(0), calls: AtomicU64::new(0), bytes: AtomicU64::new(0) } }; SITES];
/// Reads not counted by site for a full table (counted here).
static SITES_FULL: AtomicU64 = AtomicU64::new(0);

/// Our code read `[at, at + len)` of title memory: the bytes in the arena are counted for the caller's call site.
#[track_caller]
#[inline]
pub(crate) fn ours(at: usize, len: usize) {
    if !LIVE.load(Relaxed) {
        return;
    }
    let n = overlap(at, len);
    if n == 0 {
        return;
    }
    let key = std::panic::Location::caller() as *const std::panic::Location<'static> as usize;
    note_site(key, n as u64);
}

fn note_site(key: usize, n: u64) {
    let mut i = (key >> 3).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 55;
    for _ in 0..64 {
        let s = &SITE_TABLE[i % SITES];
        let k = s.key.load(Acquire);
        let mine = k == key
            || k == 0 && match s.key.compare_exchange(0, key, AcqRel, Acquire) {
                Ok(_) => true,
                Err(now) => now == key,
            };
        if mine {
            s.calls.fetch_add(1, Relaxed);
            s.bytes.fetch_add(n, Relaxed);
            return;
        }
        i += 1;
    }
    SITES_FULL.fetch_add(n, Relaxed);
}

/// The sites' counts since the last line, taken: (file, line, calls, bytes), most bytes first.
fn sites_taken() -> Vec<(&'static str, u32, u64, u64)> {
    let mut out = Vec::new();
    for s in &SITE_TABLE {
        let key = s.key.load(Acquire);
        if key == 0 {
            continue;
        }
        let (calls, bytes) = (s.calls.swap(0, Relaxed), s.bytes.swap(0, Relaxed));
        if bytes == 0 {
            continue;
        }
        // SAFETY: every key is the address of a `&'static Location` taken in `ours`.
        let loc = unsafe { &*(key as *const std::panic::Location<'static>) };
        out.push((loc.file(), loc.line(), calls, bytes));
    }
    out.sort_by(|a, b| b.3.cmp(&a.3));
    out
}

// --- What shaders were declared to write, and the textures there ---

/// A bit per 64 KiB block of the arena: shaders were declared to write it (since the start).
static GPU_BLOCKS: OnceLock<Box<[AtomicU64]>> = OnceLock::new();
/// Bytes declared written in the arena since the last line.
static GPU_DECLARED: AtomicU64 = AtomicU64::new(0);

/// (`Shadow::gpu_writes`) Shaders may write `[at, at + len)`.
pub(crate) fn gpu_wrote(at: usize, len: usize) {
    if !LIVE.load(Relaxed) {
        return;
    }
    let n = overlap(at, len);
    if n == 0 {
        return;
    }
    GPU_DECLARED.fetch_add(n as u64, Relaxed);
    let (a, b) = span();
    let Some(bits) = GPU_BLOCKS.get() else { return };
    let (from, to) = (at.max(a), at.saturating_add(len).min(b));
    for block in (from - a) / BLOCK..(to - a).div_ceil(BLOCK) {
        if let Some(w) = bits.get(block / 64) {
            w.fetch_or(1 << (block % 64), Relaxed);
        }
    }
}

fn gpu_written(at: usize) -> bool {
    let (a, b) = span();
    if at < a || at >= b {
        return false;
    }
    let block = (at - a) / BLOCK;
    GPU_BLOCKS.get().and_then(|bits| bits.get(block / 64)).is_some_and(|w| w.load(Relaxed) >> (block % 64) & 1 != 0)
}

/// Textures whose memory lies in the arena, as the layer made their staging: start → end.
static TEXTURES: Mutex<BTreeMap<usize, usize>> = Mutex::new(BTreeMap::new());

/// (`texture::staging`) A texture's title memory is `[memory, memory + bytes)`.
pub(crate) fn texture(memory: usize, bytes: usize) {
    if !LIVE.load(Relaxed) || overlap(memory, bytes) == 0 {
        return;
    }
    TEXTURES.lock().unwrap_or_else(|e| e.into_inner()).insert(memory, memory + bytes);
}

fn texture_at(at: usize) -> Option<(usize, usize)> {
    let t = TEXTURES.lock().unwrap_or_else(|e| e.into_inner());
    t.range(..=at).next_back().filter(|&(_, &end)| end > at).map(|(&s, &e)| (s, e))
}

// --- The title's reads, sampled ---

/// Blocks armed this round (64 KiB block numbers, sorted).
static ARMED: RwLock<Vec<usize>> = RwLock::new(Vec::new());
static ARMED_ANY: AtomicBool = AtomicBool::new(false);

struct Hit {
    page: usize,
    write: bool,
    thread: u32,
    frames: [u64; DEPTH],
}

static HITS: Mutex<Vec<Hit>> = Mutex::new(Vec::new());
/// Guard violations in the arena outside the armed blocks (late), hits not kept (the list busy or full), blocks
/// disarmed early for a kernel write.
static ODD: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// The CONTEXT at the 16-byte alignment the unwind functions need.
#[repr(C, align(16))]
struct Aligned16(windows_sys::Win32::System::Diagnostics::Debug::CONTEXT);

/// (`watch`'s vectored handler, first) A guard violation in the arena: noted, and the access goes on (the system
/// dropped the page's guard bit before it told us). Any guard violation in the arena is taken while the census
/// runs: no other guard page lies there (the load-read meter's and the read probe's are not run with it).
///
/// # Safety
/// `info` is the exception being dispatched.
pub(crate) unsafe fn fault(info: *mut windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::{RtlLookupFunctionEntry, RtlVirtualUnwind, UNW_FLAG_NHANDLER};
    use windows_sys::Win32::System::Threading::{GetCurrentThreadId, GetCurrentThreadStackLimits};
    use windows_sys::Win32::System::Memory::{PAGE_GUARD, PAGE_READWRITE, VirtualProtect};
    if !LIVE.load(Relaxed) {
        return false;
    }
    // SAFETY: the caller's.
    let (r, context) = unsafe { (&*(*info).ExceptionRecord, (*info).ContextRecord) };
    // (Counting) The single step after a title read we let through: its page guarded again, the trap flag off.
    if r.ExceptionCode == STATUS_SINGLE_STEP {
        let page = REARM.with(|c| c.replace(0));
        if page == 0 {
            return false;
        }
        // SAFETY: the context the system passes, to go on from.
        unsafe { (*context).EFlags &= !0x100 };
        if let Ok(armed) = ARMED.try_read()
            && REARM_OK.load(Acquire)
            && armed.binary_search(&(page * PAGE / BLOCK)).is_ok()
        {
            let mut old = 0;
            // SAFETY: a page of a block the census guards this round; the guard bit back on it.
            unsafe { VirtualProtect((page * PAGE) as *const _, PAGE, PAGE_READWRITE | PAGE_GUARD, &mut old) };
        }
        return true;
    }
    if r.ExceptionCode != STATUS_GUARD_PAGE_VIOLATION || r.NumberParameters < 2 {
        return false;
    }
    let at = r.ExceptionInformation[1];
    let (a, b) = span();
    if at < a || at >= b {
        return false;
    }
    let armed = ARMED_ANY.load(Acquire) && ARMED.try_read().is_ok_and(|v| v.binary_search(&(at / BLOCK)).is_ok());
    if !armed {
        ODD[0].fetch_add(1, Relaxed);
        return true;
    }
    let mut frames = [0u64; DEPTH];
    // SAFETY: the context the system passes, copied; the unwind reads only this thread's stack within its limits.
    unsafe {
        let mut c = Aligned16(*context);
        let (mut low, mut high) = (0usize, 0usize);
        GetCurrentThreadStackLimits(&mut low, &mut high);
        frames[0] = c.0.Rip;
        for f in frames.iter_mut().skip(1) {
            let rsp = c.0.Rsp as usize;
            if rsp < low || rsp + 8 > high {
                break;
            }
            let mut image = 0;
            let entry = RtlLookupFunctionEntry(c.0.Rip, &mut image, std::ptr::null_mut());
            if entry.is_null() {
                c.0.Rip = (rsp as *const u64).read();
                c.0.Rsp += 8;
            } else {
                let (mut data, mut frame) = (std::ptr::null_mut(), 0);
                RtlVirtualUnwind(UNW_FLAG_NHANDLER, image, c.0.Rip, entry, &mut c.0, &mut data, &mut frame, std::ptr::null_mut());
            }
            if c.0.Rip == 0 {
                break;
            }
            *f = c.0.Rip;
        }
    }
    // SAFETY: plain query.
    let thread = unsafe { GetCurrentThreadId() };
    let write = r.ExceptionInformation[0] == 1;
    let mut kept = false;
    for _ in 0..64 {
        match HITS.try_lock() {
            Ok(mut hits) => {
                if hits.len() < hits.capacity() {
                    hits.push(Hit { page: at / PAGE, write, thread, frames });
                    kept = true;
                }
                break;
            }
            Err(_) => std::hint::spin_loop(),
        }
    }
    if !kept {
        ODD[1].fetch_add(1, Relaxed);
    }
    // (Counting, `VICTORY_WC_READ_CENSUS_COUNT=1`) A title load: let through by one instruction, then the page is
    // guarded again, so that every load of it this round faults (and is counted).
    let (t0, t1) = crate::loadmeter::title_range();
    if count_on() && !write && (t0..t1).contains(&(frames[0] as usize)) && REARM_OK.load(Acquire) && REARM_LEFT.fetch_sub(1, Relaxed) > 0 {
        REARM.with(|c| c.set(at / PAGE));
        // SAFETY: the context the system passes, to go on from.
        unsafe { (*context).EFlags |= 0x100 };
    }
    true
}

const STATUS_SINGLE_STEP: i32 = 0x8000_0004_u32 as i32;
/// (Counting) Whether pages may be guarded again from the handler (off before the round's blocks are unguarded).
static REARM_OK: AtomicBool = AtomicBool::new(false);
/// (Counting) Loads left to let through this round.
static REARM_LEFT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

thread_local! {
    /// (Counting) The page to guard again at this thread's next single step.
    static REARM: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `VICTORY_WC_READ_CENSUS_COUNT=1`: every load of the title's code from a sampled page is counted (a single step
/// after each), at most `VICTORY_WC_READ_CENSUS_COUNT_MOST` (50000) a round.
fn count_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_WC_READ_CENSUS_COUNT").is_ok_and(|v| v.trim() == "1"))
}

fn count_most() -> i64 {
    static N: OnceLock<i64> = OnceLock::new();
    *N.get_or_init(|| number("VICTORY_WC_READ_CENSUS_COUNT_MOST", 50_000) as i64)
}

/// (`watch::kernel_writing`) The kernel is about to write `[at, at + len)` for the title: armed blocks there lose
/// their guard bits first (a kernel write into a guard page fails instead of faulting).
pub(crate) fn kernel_writing(at: usize, len: usize) {
    if !ARMED_ANY.load(Acquire) || overlap(at, len) == 0 {
        return;
    }
    let (first, last) = (at / BLOCK, at.saturating_add(len).div_ceil(BLOCK));
    let blocks: Vec<usize> = {
        let armed = ARMED.read().unwrap_or_else(|e| e.into_inner());
        let from = armed.partition_point(|&b| b < first);
        armed[from..].iter().copied().take_while(|&b| b < last).collect()
    };
    if !blocks.is_empty() {
        ODD[2].fetch_add(blocks.len() as u64, Relaxed);
        crate::watch::census_unguard(&blocks);
    }
}

/// The demand-readback windows over the arena (`VICTORY_DEMAND_READBACK`'s `wc+offset,bytes` entries), as
/// [start, end) addresses: left out of the sampling (the demand side protects them itself).
fn demand_windows(base: usize) -> Vec<(usize, usize)> {
    let Ok(value) = std::env::var("VICTORY_DEMAND_READBACK") else { return Vec::new() };
    let hex = |s: &str| usize::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok();
    value
        .split('|')
        .filter_map(|entry| {
            let span = entry.trim().strip_prefix("wc+")?.split('@').next()?;
            let mut f = span.split(',');
            let (offset, bytes) = (hex(f.next()?)?, hex(f.next()?)?);
            Some((base + offset, base + offset + bytes))
        })
        .collect()
}

/// Our own image: start, end.
fn our_image() -> (usize, usize) {
    static OURS: OnceLock<(usize, usize)> = OnceLock::new();
    *OURS.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        // SAFETY: our own exe's handle; its PE headers are mapped.
        unsafe {
            let base = GetModuleHandleW(std::ptr::null()) as usize;
            if base == 0 {
                return (0, 0);
            }
            let lfanew = ((base + 0x3c) as *const u32).read_unaligned() as usize;
            (base, base + ((base + lfanew + 0x50) as *const u32).read_unaligned() as usize)
        }
    })
}

/// The preferred base of the title's image (addresses are said at it).
const PREFERRED: u64 = 0x1_4000_0000;

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Who {
    /// The title's code: its first frame and the one after, at the preferred base.
    Title(u64, u64),
    /// Ours: our first two frames.
    Ours(u64, u64),
    Unknown,
}

fn who(frames: &[u64; DEPTH]) -> Who {
    let (t0, t1) = crate::loadmeter::title_range();
    let (o0, o1) = our_image();
    let title = |f: u64| (t0..t1).contains(&(f as usize));
    let ours = |f: u64| (o0..o1).contains(&(f as usize));
    let at = |f: u64| f - t0 as u64 + PREFERRED;
    let live: Vec<u64> = frames.iter().copied().take_while(|&f| f != 0).collect();
    for (i, &f) in live.iter().enumerate() {
        if title(f) {
            let next = live[i + 1..].iter().copied().find(|&g| title(g)).map_or(0, at);
            return Who::Title(at(f), next);
        }
        if ours(f) {
            let next = live[i + 1..].iter().copied().find(|&g| ours(g)).unwrap_or(0);
            return Who::Ours(f, next);
        }
    }
    Who::Unknown
}

/// What lies at a page that was read.
fn kind_at(at: usize) -> String {
    if let Some((s, e)) = texture_at(at) {
        return format!("texture {s:#x}+{:#x}", e - s);
    }
    match crate::shadow::in_buffer(at as u64, 1) {
        Some((s, n)) => format!("buffer {s:#x}+{n:#x}"),
        None => "no buffer".to_string(),
    }
}

#[derive(Default)]
struct Acc {
    rounds: u64,
    /// Σ blocks armed.
    armed: u64,
    /// Σ blocks armed × frame numbers held, and the ms held.
    block_frames: u64,
    held_ms: f64,
    frames_held: u64,
    /// Pages: title read, title write, ours read, ours write, unknown read, unknown write.
    pages: [u64; 6],
    /// Pages read in blocks shaders were declared to write: by the title, by us.
    gpu_read: [u64; 2],
    /// Reads by who (title / ours code), pages.
    readers: HashMap<Who, u64>,
    writers: HashMap<Who, u64>,
    /// Pages read by what lies there.
    kinds: HashMap<String, u64>,
    /// Title pages read by 16 MiB of the arena.
    regions: BTreeMap<usize, u64>,
    /// Samples of title reads: page address, who, kind.
    samples: Vec<(usize, Who, String, bool)>,
    /// (Counting) The title's loads from sampled pages, all of them, and by who.
    loads: u64,
    loads_by: HashMap<Who, u64>,
}

/// (Round 27) The title's globals the study asked for, read once a round: the fence-wait skip flag
/// `[0x1475e7620] & 1` (rounds it was seen set, rounds read), and the palette's lock record 0x147be0330 (its
/// pointers seen, and bytes).
static FLAG: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static PALETTE: Mutex<Vec<(u64, u32)>> = Mutex::new(Vec::new());

fn globals() {
    let (t0, t1) = crate::loadmeter::title_range();
    if t0 == 0 || t1 < t0 + 0x7be_0350 {
        return;
    }
    // SAFETY: the title's image is mapped whole; these are its .data globals, read as the told path reads them.
    let (flag, ptr, bytes) = unsafe {
        (
            ((t0 + 0x75e_7620) as *const u8).read_volatile(),
            ((t0 + 0x7be_0330) as *const u64).read_volatile(),
            ((t0 + 0x7be_0348) as *const u32).read_volatile(),
        )
    };
    FLAG[0].fetch_add(u64::from(flag & 1), Relaxed);
    FLAG[1].fetch_add(1, Relaxed);
    let mut p = PALETTE.lock().unwrap_or_else(|e| e.into_inner());
    if ptr != 0 && !p.iter().any(|e| e.0 == ptr) && p.len() < 16 {
        p.push((ptr, bytes));
    }
}

static ACC: Mutex<Option<Acc>> = Mutex::new(None);

/// The census thread: a round a second.
fn run() {
    std::thread::sleep(std::time::Duration::from_secs(delay_s()));
    let (base, end) = span();
    let (w0, w1) = (WINDOW[0].load(Relaxed), WINDOW[1].load(Relaxed));
    let demand = demand_windows(base);
    let left_out = |block: usize| {
        let (s, e) = (block * BLOCK, block * BLOCK + BLOCK);
        (s < w1 && w0 < e) || demand.iter().any(|&(a, b)| s < b && a < e)
    };
    let all: Vec<usize> = (base / BLOCK..end / BLOCK).filter(|&b| !left_out(b)).collect();
    if all.is_empty() {
        return;
    }
    tracing::info!(
        blocks = all.len(),
        left_out = (end - base) / BLOCK - all.len(),
        demand_windows = demand.len(),
        "wc read census: sampling the title's reads (round 27)"
    );
    let per_round = (round_mb() as usize * 16).min(all.len());
    let mut cursor = 0usize;
    loop {
        let blocks: Vec<usize> = {
            let mut v: Vec<usize> = (0..per_round).map(|i| all[(cursor + i) % all.len()]).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        cursor = (cursor + per_round) % all.len();
        {
            let mut h = HITS.lock().unwrap_or_else(|e| e.into_inner());
            h.clear();
            h.reserve(if count_on() { 1 << 17 } else { 16384 });
        }
        // Known to the handler before any is guarded.
        *ARMED.write().unwrap_or_else(|e| e.into_inner()) = blocks.clone();
        ARMED_ANY.store(true, Release);
        REARM_LEFT.store(count_most(), Relaxed);
        REARM_OK.store(true, Release);
        let armed = crate::watch::census_guard(&blocks);
        globals();
        let frame = crate::frame::current();
        let began = std::time::Instant::now();
        // One frame: until the frame number has moved on twice, at most 250 ms.
        while crate::frame::current() < frame + 2 && began.elapsed() < std::time::Duration::from_millis(250) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let held_ms = began.elapsed().as_secs_f64() * 1e3;
        let frames_held = crate::frame::current().saturating_sub(frame);
        // No page guarded again from the handler after this (it re-guards only holding the read lock).
        {
            let _quiet = ARMED.write().unwrap_or_else(|e| e.into_inner());
            REARM_OK.store(false, Release);
        }
        crate::watch::census_unguard(&armed);
        ARMED_ANY.store(false, Release);
        ARMED.write().unwrap_or_else(|e| e.into_inner()).clear();
        let hits = std::mem::take(&mut *HITS.lock().unwrap_or_else(|e| e.into_inner()));
        account(&hits, armed.len(), frames_held, held_ms, base);
        let spent = began.elapsed();
        std::thread::sleep(std::time::Duration::from_millis(every_ms()).saturating_sub(spent));
    }
}

fn account(hits: &[Hit], armed: usize, frames_held: u64, held_ms: f64, base: usize) {
    let mut acc = ACC.lock().unwrap_or_else(|e| e.into_inner());
    let acc = acc.get_or_insert_with(Acc::default);
    acc.rounds += 1;
    acc.armed += armed as u64;
    acc.block_frames += armed as u64 * frames_held.max(1);
    acc.held_ms += held_ms;
    acc.frames_held += frames_held;
    let mut seen = std::collections::HashSet::new();
    for h in hits {
        let w = who(&h.frames);
        // (Counting) Every title load; only a page's first touch goes on to the classes below.
        if !h.write && matches!(w, Who::Title(..)) {
            acc.loads += 1;
            *acc.loads_by.entry(w.clone()).or_default() += 1;
        }
        if !seen.insert(h.page) {
            continue;
        }
        let slot = match (&w, h.write) {
            (Who::Title(..), false) => 0,
            (Who::Title(..), true) => 1,
            (Who::Ours(..), false) => 2,
            (Who::Ours(..), true) => 3,
            (Who::Unknown, false) => 4,
            (Who::Unknown, true) => 5,
        };
        acc.pages[slot] += 1;
        let at = h.page * PAGE;
        if h.write {
            *acc.writers.entry(w).or_default() += 1;
            continue;
        }
        if gpu_written(at) {
            acc.gpu_read[usize::from(!matches!(w, Who::Title(..)))] += 1;
        }
        let kind = kind_at(at);
        if !matches!(w, Who::Ours(..)) {
            *acc.regions.entry((at - base) >> 24).or_default() += 1;
            *acc.kinds.entry(kind.clone()).or_default() += 1;
            if acc.samples.len() < 12 && !acc.samples.iter().any(|s| s.1 == w) {
                acc.samples.push((at, w.clone(), kind, gpu_written(at)));
            }
        }
        let _ = h.thread;
        *acc.readers.entry(w).or_default() += 1;
    }
}

fn name(w: &Who) -> String {
    match *w {
        Who::Title(a, b) => format!("title {a:#x} < {b:#x}"),
        Who::Ours(a, b) => format!("ours {} < {}", crate::lockmeter::code_name_of(a), crate::lockmeter::code_name_of(b)),
        Who::Unknown => "unknown (no title or layer frame in 8)".to_string(),
    }
}

/// Every 5 s, with the host's other lines.
pub(crate) fn line(frames: f64) {
    if !LIVE.load(Relaxed) {
        return;
    }
    let frames = frames.max(1.0);
    let sites = sites_taken();
    let full = SITES_FULL.swap(0, Relaxed);
    let total: u64 = sites.iter().map(|s| s.3).sum::<u64>() + full;
    let mib = |b: u64| b as f64 / frames / (1 << 20) as f64;
    let top: Vec<String> = sites
        .iter()
        .take(16)
        .map(|&(file, line, calls, bytes)| {
            let file = file.rsplit(['\\', '/']).take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("/");
            format!("{file}:{line} {:.2} MiB in {:.0} calls", mib(bytes), calls as f64 / frames)
        })
        .collect();
    let (tex_n, tex_bytes, tex_lo, tex_hi) = {
        let t = TEXTURES.lock().unwrap_or_else(|e| e.into_inner());
        let bytes: usize = t.iter().map(|(s, e)| e - s).sum();
        (t.len(), bytes, t.keys().next().copied().unwrap_or(0), t.values().last().copied().unwrap_or(0))
    };
    let base = span().0;
    tracing::info!(
        "wc read census (VICTORY_WC_READ_CENSUS=1, round 27), OURS per frame: {:.2} MiB read from the arena ({:.1} ms at BAR \
         speed, 25 ns a byte), by call site: [{}]{}; shaders declared to write {:.2} MiB of the arena; textures whose memory \
         lies in the arena: {tex_n}, {:.1} MiB, at arena offsets {:#x}..{:#x}",
        mib(total),
        total as f64 / frames * 25e-6,
        top.join("; "),
        if full > 0 { format!(" (+{:.2} MiB not by site: table full)", mib(full)) } else { String::new() },
        mib(GPU_DECLARED.swap(0, Relaxed)),
        tex_bytes as f64 / (1 << 20) as f64,
        tex_lo.saturating_sub(base),
        tex_hi.saturating_sub(base),
    );
    let Some(acc) = ACC.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let (a, b) = span();
    let arena_blocks = ((b - a) / BLOCK) as f64;
    // Block-frames sampled against the whole arena for one frame.
    let scale = arena_blocks / acc.block_frames.max(1) as f64;
    let per_frame = |pages: u64| pages as f64 * scale;
    let list = |m: &HashMap<Who, u64>| {
        let mut v: Vec<(&Who, &u64)> = m.iter().collect();
        v.sort_by(|x, y| y.1.cmp(x.1));
        v.iter().take(10).map(|(w, n)| format!("{} {n}", name(w))).collect::<Vec<_>>().join("; ")
    };
    let mut kinds: Vec<(&String, &u64)> = acc.kinds.iter().collect();
    kinds.sort_by(|x, y| y.1.cmp(x.1));
    let kinds: Vec<String> = kinds.iter().take(10).map(|(k, n)| format!("{k} {n}")).collect();
    let regions: Vec<String> = acc.regions.iter().map(|(r, n)| format!("+{:#x}: {n}", r << 24)).collect();
    if count_on() {
        tracing::info!(
            "wc read census (VICTORY_WC_READ_CENSUS_COUNT=1, round 27), the TITLE's loads from sampled pages (each let through by a single step, then guarded again): {} in {} rounds, scaled to the whole arena {:.0} loads a frame ({:.2}-{:.1} ms a frame at 1.0-2.4 us an uncached load); by function: [{}]",
            acc.loads,
            acc.rounds,
            per_frame(acc.loads),
            per_frame(acc.loads) * 1.0e-3,
            per_frame(acc.loads) * 2.4e-3,
            list(&acc.loads_by)
        );
    }
    {
        let p = PALETTE.lock().unwrap_or_else(|e| e.into_inner());
        let pal: Vec<String> = p.iter().map(|(at, n)| format!("{at:#x}+{n:#x}")).collect();
        tracing::info!(
            "wc read census (round 27), the title's globals: fence-wait skip flag [0x1475e7620]&1 set in {} of {} rounds read; the palette's lock record 0x147be0330 showed {} pointers: [{}]",
            FLAG[0].load(Relaxed),
            FLAG[1].load(Relaxed),
            p.len(),
            pal.join(", ")
        );
    }
    let samples: Vec<String> = acc
        .samples
        .iter()
        .map(|(at, w, k, g)| format!("{at:#x} ({}, {k}{})", name(w), if *g { ", GPU-written block" } else { "" }))
        .collect();
    tracing::info!(
        "wc read census (VICTORY_WC_READ_CENSUS=1, round 27), TITLE sampled: {} rounds, {:.0} blocks of 64 KiB armed a round \
         ({:.1} % of the arena) for {:.1} frame numbers / {:.0} ms each; 4 KiB pages first touched: by the title read {} \
         written {}, by ours read {} written {}, unknown read {} written {}; scaled to the whole arena, per frame: title reads \
         {:.1} pages ({:.1}-{:.0} KiB: one line to all of each page), ours {:.1}; pages read in blocks shaders were declared to \
         write: title {} ours {}; readers (pages): [{}]; writers (pages): [{}]; title reads by what lies there: [{}]; by 16 MiB \
         of the arena: [{}]; samples: [{}]; odd: late guard faults {}, hits not kept {}, blocks disarmed for kernel writes {}",
        acc.rounds,
        acc.armed as f64 / acc.rounds.max(1) as f64,
        acc.armed as f64 / acc.rounds.max(1) as f64 / arena_blocks * 100.0,
        acc.frames_held as f64 / acc.rounds.max(1) as f64,
        acc.held_ms / acc.rounds.max(1) as f64,
        acc.pages[0],
        acc.pages[1],
        acc.pages[2],
        acc.pages[3],
        acc.pages[4],
        acc.pages[5],
        per_frame(acc.pages[0] + acc.pages[4]),
        per_frame(acc.pages[0] + acc.pages[4]) * 64.0 / 1024.0,
        per_frame(acc.pages[0] + acc.pages[4]) * 4.0,
        per_frame(acc.pages[2]),
        acc.gpu_read[0],
        acc.gpu_read[1],
        list(&acc.readers),
        list(&acc.writers),
        kinds.join("; "),
        regions.join(", "),
        samples.join(" | "),
        ODD[0].swap(0, Relaxed),
        ODD[1].swap(0, Relaxed),
        ODD[2].swap(0, Relaxed),
    );
}
