//! (Engineer I3, diagnostics only) `VICTORY_DRIVER_SLOW_MS=<ms>`: times the D3D12 calls that can wait for the
//! system's video-memory work or for the card, through the runtime's own interface tables, so every caller is
//! timed without touching it: the device's `CreateHeap`, `CreateCommittedResource`, `CreatePlacedResource`,
//! `CreateReservedResource`, `MakeResident`, `Evict`, `OpenExistingHeapFromAddress` (and `...1`); the queues'
//! `ExecuteCommandLists`, `UpdateTileMappings`, `Signal`, `Wait`; the command allocators' `Reset`; the resources'
//! `Map`; the lists' `ResourceBarrier`.
//!
//! The one-second freezes of in place + pull (fault-sites\integration.md I3.1): for about a second our work sat
//! unfinished on the card while our submit thread was inside `ExecuteCommandLists` or a prelude's barriers and the
//! page pool's mapping thread inside `UpdateTileMappings`. A call that takes `ms` or longer is logged (WARN) with
//! its thread, the title's frame, what it was asked, the calls in flight on other threads at its end, and the
//! card's memory use and budget; every 5 s one line gives each kind's calls, time and longest. Cost: two clock reads
//! and three relaxed atomics a call (a few thousand calls a frame, most of them barriers). Unset or 0: nothing is
//! patched. Installs no hooks on title code.

use std::cell::Cell;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{GUID, HRESULT, Interface};

const NAMES: [&str; 15] = [
    "CreateHeap",
    "CreateCommittedResource",
    "CreatePlacedResource",
    "CreateReservedResource",
    "MakeResident",
    "Evict",
    "OpenExistingHeapFromAddress",
    "OpenExistingHeapFromAddress1",
    "ExecuteCommandLists",
    "UpdateTileMappings",
    "Signal",
    "Wait",
    "allocator Reset",
    "Map",
    "ResourceBarrier",
];
const HEAP: usize = 0;
const COMMITTED: usize = 1;
const PLACED: usize = 2;
const RESERVED: usize = 3;
const RESIDENT: usize = 4;
const EVICT: usize = 5;
const OPEN: usize = 6;
const OPEN1: usize = 7;
const EXECUTE: usize = 8;
const TILES: usize = 9;
const SIGNAL: usize = 10;
const WAIT: usize = 11;
const RESET: usize = 12;
const MAP: usize = 13;
const BARRIER: usize = 14;
const KINDS: usize = NAMES.len();

/// The threshold in ns (0: off).
fn slow_ns() -> u64 {
    static NS: OnceLock<u64> = OnceLock::new();
    *NS.get_or_init(|| {
        std::env::var("VICTORY_DRIVER_SLOW_MS").ok().and_then(|v| v.trim().parse::<f64>().ok()).map_or(0, |ms| (ms * 1e6) as u64)
    })
}

static START: OnceLock<std::time::Instant> = OnceLock::new();

fn now_ns() -> u64 {
    START.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
}

/// Per kind: calls, ns, the longest ns (since the last 5-s line).
static STATS: [[AtomicU64; 3]; KINDS] = [const { [const { AtomicU64::new(0) }; 3] }; KINDS];
static LAST_LINE: AtomicU64 = AtomicU64::new(0);

/// A thread's call in flight: its id, the kind + 1 (0: none), since when (ns).
struct Flight {
    tid: AtomicU32,
    kind: AtomicU32,
    since: AtomicU64,
}
const SLOTS: usize = 256;
static FLIGHTS: [Flight; SLOTS] =
    [const { Flight { tid: AtomicU32::new(0), kind: AtomicU32::new(0), since: AtomicU64::new(0) } }; SLOTS];
static NEXT_SLOT: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static SLOT: Cell<usize> = const { Cell::new(usize::MAX) };
}

fn slot() -> Option<usize> {
    SLOT.with(|s| {
        if s.get() == usize::MAX {
            let n = NEXT_SLOT.fetch_add(1, Relaxed);
            if n >= SLOTS {
                s.set(usize::MAX - 1);
            } else {
                // SAFETY: plain query.
                FLIGHTS[n].tid.store(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }, Relaxed);
                s.set(n);
            }
        }
        let n = s.get();
        (n < SLOTS).then_some(n)
    })
}

/// The calls in flight now on every thread, for the hang watch's report ("-" when the meter is off or none).
pub(crate) fn in_flight() -> String {
    in_flight_but(usize::MAX, now_ns())
}

fn in_flight_but(mine: usize, now: u64) -> String {
    if slow_ns() == 0 {
        return "-".into();
    }
    let mut out = Vec::new();
    for (i, f) in FLIGHTS.iter().enumerate().take(NEXT_SLOT.load(Relaxed).min(SLOTS)) {
        let k = f.kind.load(Relaxed);
        if i == mine || k == 0 {
            continue;
        }
        let since = f.since.load(Relaxed);
        out.push(format!(
            "thread {} in {} for {:.1} ms",
            f.tid.load(Relaxed),
            NAMES[(k - 1) as usize],
            now.saturating_sub(since) as f64 / 1e6
        ));
    }
    if out.is_empty() { "none".into() } else { out.join("; ") }
}

/// Runs `f`, a driver call of `kind`, timed; `what` says what it was asked (only built when the call was slow).
#[inline]
fn timed<R>(kind: usize, what: impl FnOnce() -> String, f: impl FnOnce() -> R) -> R {
    timed_made(kind, None, what, f)
}

/// [`timed`] for a create: `made` is its heap type and buffer bytes (0: not a buffer), counted per site when
/// `VICTORY_CREATE_SITES=1`.
#[inline]
fn timed_made<R>(kind: usize, made: Option<(i32, u64)>, what: impl FnOnce() -> String, f: impl FnOnce() -> R) -> R {
    let slot = slot();
    let began = now_ns();
    let before = slot.map(|s| {
        let f = &FLIGHTS[s];
        (f.kind.swap(kind as u32 + 1, Relaxed), f.since.swap(began, Relaxed))
    });
    let result = f();
    let end = now_ns();
    if let (Some(s), Some((k, t))) = (slot, before) {
        FLIGHTS[s].kind.store(k, Relaxed);
        FLIGHTS[s].since.store(t, Relaxed);
    }
    let ns = end.saturating_sub(began);
    let st = &STATS[kind];
    st[0].fetch_add(1, Relaxed);
    st[1].fetch_add(ns, Relaxed);
    st[2].fetch_max(ns, Relaxed);
    let site = match made {
        Some((heap, bytes)) if sites::on() => sites::count(kind, heap, bytes, ns),
        _ => None,
    };
    if ns >= slow_ns() {
        slow(kind, ns, slot.unwrap_or(usize::MAX), end, what(), site);
    }
    let last = LAST_LINE.load(Relaxed);
    if end.saturating_sub(last) >= 5_000_000_000 && LAST_LINE.compare_exchange(last, end, Relaxed, Relaxed).is_ok() {
        summary();
        if sites::on() {
            sites::summary();
        }
    }
    result
}

fn slow(kind: usize, ns: u64, mine: usize, end: u64, what: String, site: Option<u32>) {
    let memory = crate::host::host().and_then(|h| h.video_memory_groups()).map_or_else(
        || "-".to_string(),
        |[own, shared]| {
            format!(
                "card {} of {} MB, shared {} of {} MB",
                own[1] >> 20,
                own[0] >> 20,
                shared[1] >> 20,
                shared[0] >> 20
            )
        },
    );
    let me = std::thread::current();
    tracing::warn!(
        "driver call took long (VICTORY_DRIVER_SLOW_MS): {} {:.1} ms on thread {} \"{}\" (frame {}): {}; in flight on other threads at its end: {}; {}{}",
        NAMES[kind],
        ns as f64 / 1e6,
        // SAFETY: plain query.
        unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() },
        me.name().unwrap_or("-"),
        crate::frame::current(),
        what,
        in_flight_but(mine, end),
        memory,
        site.map_or(String::new(), |s| format!("; create site s{s}"))
    );
}

/// (Engineer F, the one-second freezes; diagnostics only) `VICTORY_CREATE_SITES=1`, with the meter on: every
/// `CreateHeap`, `CreateCommittedResource` and `CreatePlacedResource` made once the title has begun a frame is
/// counted per site. A site is the chain of `DEPTH` return addresses above the hook (`RtlCaptureStackBackTrace`),
/// said once when first seen as offsets into the program (resolved offline against its pdb), with the thread, heap
/// type and size; a site seen on another thread is said once more. A slow call's line names its site; every 5 s one
/// line gives each site's creates, time and longest since the last line. Cost: one short stack walk and one lock a
/// create (a few hundred a second in play). Unset: nothing of this runs.
mod sites {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    const DEPTH: usize = 8;
    /// Sites kept apart; later new ones are counted together under the empty chain.
    const MOST: usize = 2048;

    pub(super) fn on() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| std::env::var("VICTORY_CREATE_SITES").is_ok_and(|v| v.trim() == "1"))
    }

    struct Site {
        id: u32,
        kind: usize,
        heap: i32,
        /// Since the last 5-s line: creates, ns, longest ns, smallest and largest buffer bytes.
        n: u64,
        ns: u64,
        max: u64,
        lo: u64,
        hi: u64,
        all: u64,
        threads: Vec<String>,
    }

    static SITES: Mutex<Option<HashMap<[usize; DEPTH], Site>>> = Mutex::new(None);

    /// Our own image (the module holding this code, not the process's main image, which the loader may point
    /// at the title): base and size.
    fn program() -> (usize, usize) {
        use windows_sys::Win32::System::LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleHandleExW,
        };
        static P: OnceLock<(usize, usize)> = OnceLock::new();
        *P.get_or_init(|| {
            // SAFETY: a plain query by an address of this module; then its mapped headers: e_lfanew at 0x3c,
            // SizeOfImage at +0x50 of the NT headers.
            unsafe {
                let mut module = std::ptr::null_mut();
                let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
                if GetModuleHandleExW(flags, program as fn() -> (usize, usize) as *const u16, &mut module) == 0 {
                    return (0, 0);
                }
                let base = module as usize;
                let nt = base + (base as *const u8).add(0x3c).cast::<u32>().read_unaligned() as usize;
                (base, (nt as *const u8).add(0x50).cast::<u32>().read_unaligned() as usize)
            }
        })
    }

    /// One return address: `+offset` in the program, else the module's file name and offset.
    fn place(at: usize) -> String {
        use windows_sys::Win32::System::LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
            GetModuleHandleExW,
        };
        let (base, size) = program();
        if at >= base && at < base + size {
            return format!("+{:#x}", at - base);
        }
        let mut module = std::ptr::null_mut();
        let mut path = [0u16; 260];
        // SAFETY: plain queries by address, no reference kept.
        unsafe {
            let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            if at == 0 || GetModuleHandleExW(flags, at as *const u16, &mut module) == 0 {
                return format!("{at:#x}");
            }
            let len = GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) as usize;
            let name = String::from_utf16_lossy(&path[..len]);
            format!("{}+{:#x}", name.rsplit('\\').next().unwrap_or("?"), at - module as usize)
        }
    }

    /// Counts a create of `kind` (`heap` type, `bytes` of a buffer) that took `ns`; its site's number, or None
    /// before the title's first frame.
    #[inline(never)]
    pub(super) fn count(kind: usize, heap: i32, bytes: u64, ns: u64) -> Option<u32> {
        if crate::frame::current() == 0 {
            return None;
        }
        let mut chain = [0usize; DEPTH];
        // SAFETY: room for DEPTH frames; skips this function.
        unsafe {
            windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace(
                1,
                DEPTH as u32,
                chain.as_mut_ptr().cast(),
                std::ptr::null_mut(),
            )
        };
        let me = std::thread::current();
        let thread = me.name().unwrap_or("-");
        let (id, new, new_thread) = {
            let mut guard = SITES.lock().unwrap_or_else(|e| e.into_inner());
            let map = guard.get_or_insert_with(HashMap::new);
            if map.len() >= MOST && !map.contains_key(&chain) {
                chain = [0; DEPTH];
            }
            let next = map.len() as u32;
            let mut new = false;
            let site = map.entry(chain).or_insert_with(|| {
                new = true;
                Site { id: next, kind, heap, n: 0, ns: 0, max: 0, lo: u64::MAX, hi: 0, all: 0, threads: Vec::new() }
            });
            site.n += 1;
            site.all += 1;
            site.ns += ns;
            site.max = site.max.max(ns);
            site.lo = site.lo.min(bytes);
            site.hi = site.hi.max(bytes);
            let new_thread = !site.threads.iter().any(|t| t == thread);
            if new_thread {
                site.threads.push(thread.to_string());
            }
            (site.id, new, new_thread)
        };
        if new {
            let chain: Vec<String> = chain.iter().map(|&a| place(a)).collect();
            tracing::info!(
                "create site s{id} (VICTORY_CREATE_SITES): {}, heap type {heap}, {bytes} bytes, first on thread \"{thread}\" at frame {}: chain {}",
                super::NAMES[kind],
                crate::frame::current(),
                chain.join(" < ")
            );
        } else if new_thread {
            tracing::info!("create site s{id} (VICTORY_CREATE_SITES): also on thread \"{thread}\" at frame {}", crate::frame::current());
        }
        Some(id)
    }

    /// The 5-s line: each site's creates since the last one, the most time first.
    pub(super) fn summary() {
        let mut rows = Vec::new();
        if let Some(map) = SITES.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            for s in map.values_mut() {
                if s.n != 0 {
                    rows.push((s.ns, s.id, s.kind, s.heap, s.n, s.max, s.lo, s.hi, s.all));
                    (s.n, s.ns, s.max, s.lo, s.hi) = (0, 0, 0, u64::MAX, 0);
                }
            }
        }
        if rows.is_empty() {
            return;
        }
        rows.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        let (n, ns) = rows.iter().fold((0, 0), |(n, ns), r| (n + r.4, ns + r.0));
        let parts: Vec<String> = rows
            .iter()
            .map(|&(ns, id, kind, heap, n, max, lo, hi, all)| {
                format!(
                    "s{id} {} heap {heap} {n} in {:.1} ms (longest {:.2}, bytes {lo}..{hi}, run total {all})",
                    super::NAMES[kind],
                    ns as f64 / 1e6,
                    max as f64 / 1e6
                )
            })
            .collect();
        tracing::info!(
            "creates by site in the last 5 s (VICTORY_CREATE_SITES) at frame {}: {n} in {:.1} ms: {}",
            crate::frame::current(),
            ns as f64 / 1e6,
            parts.join(", ")
        );
    }
}

fn summary() {
    let mut parts = Vec::new();
    for (k, st) in STATS.iter().enumerate() {
        let n = st[0].swap(0, Relaxed);
        let ns = st[1].swap(0, Relaxed);
        let max = st[2].swap(0, Relaxed);
        if n != 0 {
            parts.push(format!("{} {n} in {:.1} ms (longest {:.2})", NAMES[k], ns as f64 / 1e6, max as f64 / 1e6));
        }
    }
    tracing::info!("driver calls in the last 5 s (VICTORY_DRIVER_SLOW_MS): {}", parts.join(", "));
}

/// The interface table of a COM object, as a raw pointer (the runtime's memory, never a Rust reference).
///
/// # Safety
/// `V` is the table type of `object`'s interface (or of one it starts with).
unsafe fn table<V>(object: &impl Interface) -> *mut V {
    // SAFETY: a COM object's first word is its table.
    unsafe { *object.as_raw().cast::<*mut V>() }
}

/// Writes `hook` into a table slot, returning what was there.
///
/// # Safety
/// `at` is a slot of a live interface table whose entries have type `F`.
unsafe fn patch<F: Copy>(at: *mut F, hook: F) -> Option<F> {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let mut old = 0;
    // SAFETY: the slot lies in the runtime's table (read-only data); it is made writable for the one store.
    unsafe {
        if VirtualProtect(at.cast(), size_of::<F>(), PAGE_READWRITE, &mut old) == 0 {
            return None;
        }
        let was = std::ptr::read_volatile(at);
        std::ptr::write_volatile(at, hook);
        let mut back = 0;
        VirtualProtect(at.cast(), size_of::<F>(), old, &mut back);
        Some(was)
    }
}

type CreateHeapFn = unsafe extern "system" fn(*mut c_void, *const D3D12_HEAP_DESC, *const GUID, *mut *mut c_void) -> HRESULT;
type CommittedFn = unsafe extern "system" fn(
    *mut c_void,
    *const D3D12_HEAP_PROPERTIES,
    D3D12_HEAP_FLAGS,
    *const D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_STATES,
    *const D3D12_CLEAR_VALUE,
    *const GUID,
    *mut *mut c_void,
) -> HRESULT;
type PlacedFn = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    u64,
    *const D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_STATES,
    *const D3D12_CLEAR_VALUE,
    *const GUID,
    *mut *mut c_void,
) -> HRESULT;
type ReservedFn = unsafe extern "system" fn(
    *mut c_void,
    *const D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_STATES,
    *const D3D12_CLEAR_VALUE,
    *const GUID,
    *mut *mut c_void,
) -> HRESULT;
type PageablesFn = unsafe extern "system" fn(*mut c_void, u32, *const *mut c_void) -> HRESULT;
type OpenFn = unsafe extern "system" fn(*mut c_void, *const c_void, *const GUID, *mut *mut c_void) -> HRESULT;
type Open1Fn = unsafe extern "system" fn(*mut c_void, *const c_void, usize, *const GUID, *mut *mut c_void) -> HRESULT;
type ExecuteFn = unsafe extern "system" fn(*mut c_void, u32, *const *mut c_void);
type TilesFn = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    u32,
    *const D3D12_TILED_RESOURCE_COORDINATE,
    *const D3D12_TILE_REGION_SIZE,
    *mut c_void,
    u32,
    *const D3D12_TILE_RANGE_FLAGS,
    *const u32,
    *const u32,
    D3D12_TILE_MAPPING_FLAGS,
);
type FenceFn = unsafe extern "system" fn(*mut c_void, *mut c_void, u64) -> HRESULT;
type ResetFn = unsafe extern "system" fn(*mut c_void) -> HRESULT;
type MapFn = unsafe extern "system" fn(*mut c_void, u32, *const D3D12_RANGE, *mut *mut c_void) -> HRESULT;
type BarrierFn = unsafe extern "system" fn(*mut c_void, u32, *const D3D12_RESOURCE_BARRIER);

static O_HEAP: OnceLock<CreateHeapFn> = OnceLock::new();
static O_COMMITTED: OnceLock<CommittedFn> = OnceLock::new();
static O_PLACED: OnceLock<PlacedFn> = OnceLock::new();
static O_RESERVED: OnceLock<ReservedFn> = OnceLock::new();
static O_RESIDENT: OnceLock<PageablesFn> = OnceLock::new();
static O_EVICT: OnceLock<PageablesFn> = OnceLock::new();
static O_OPEN: OnceLock<OpenFn> = OnceLock::new();
static O_OPEN1: OnceLock<Open1Fn> = OnceLock::new();
static O_EXECUTE: OnceLock<ExecuteFn> = OnceLock::new();
static O_TILES: OnceLock<TilesFn> = OnceLock::new();
static O_SIGNAL: OnceLock<FenceFn> = OnceLock::new();
static O_WAIT: OnceLock<FenceFn> = OnceLock::new();
static O_RESET: OnceLock<ResetFn> = OnceLock::new();
static O_MAP: OnceLock<MapFn> = OnceLock::new();
static O_BARRIER: OnceLock<BarrierFn> = OnceLock::new();

fn desc_text(d: *const D3D12_RESOURCE_DESC) -> String {
    // SAFETY: the caller's description, read for the log only.
    match unsafe { d.as_ref() } {
        Some(d) => format!("dimension {} {}x{}x{} mips {} format {}", d.Dimension.0, d.Width, d.Height, d.DepthOrArraySize, d.MipLevels, d.Format.0),
        None => "-".into(),
    }
}

/// A buffer's bytes (0: not a buffer, or none).
fn buffer_bytes(d: *const D3D12_RESOURCE_DESC) -> u64 {
    // SAFETY: the caller's description, read only.
    unsafe { d.as_ref() }.filter(|d| d.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER).map_or(0, |d| d.Width)
}

unsafe extern "system" fn h_heap(this: *mut c_void, d: *const D3D12_HEAP_DESC, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    let what = || match unsafe { d.as_ref() } {
        Some(d) => format!("{} MiB, heap type {}, flags {:#x}", d.SizeInBytes >> 20, d.Properties.Type.0, d.Flags.0),
        None => "-".into(),
    };
    let made = unsafe { d.as_ref() }.map(|d| (d.Properties.Type.0, d.SizeInBytes));
    // SAFETY: the original, with the caller's arguments.
    timed_made(HEAP, made, what, || unsafe { (O_HEAP.get().unwrap())(this, d, riid, out) })
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn h_committed(
    this: *mut c_void,
    p: *const D3D12_HEAP_PROPERTIES,
    flags: D3D12_HEAP_FLAGS,
    d: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
    clear: *const D3D12_CLEAR_VALUE,
    riid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    let what = || {
        let kind = unsafe { p.as_ref() }.map_or(-1, |p| p.Type.0);
        format!("heap type {kind}, flags {:#x}, {}", flags.0, desc_text(d))
    };
    let made = Some((unsafe { p.as_ref() }.map_or(-1, |p| p.Type.0), buffer_bytes(d)));
    // SAFETY: as above.
    timed_made(COMMITTED, made, what, || unsafe { (O_COMMITTED.get().unwrap())(this, p, flags, d, state, clear, riid, out) })
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn h_placed(
    this: *mut c_void,
    heap: *mut c_void,
    at: u64,
    d: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
    clear: *const D3D12_CLEAR_VALUE,
    riid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    let what = || format!("heap {heap:p} at {at:#x}, {}", desc_text(d));
    // SAFETY: as above.
    timed_made(PLACED, Some((-1, buffer_bytes(d))), what, || unsafe { (O_PLACED.get().unwrap())(this, heap, at, d, state, clear, riid, out) })
}

unsafe extern "system" fn h_reserved(
    this: *mut c_void,
    d: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
    clear: *const D3D12_CLEAR_VALUE,
    riid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: as above.
    timed(RESERVED, || desc_text(d), || unsafe { (O_RESERVED.get().unwrap())(this, d, state, clear, riid, out) })
}

unsafe extern "system" fn h_resident(this: *mut c_void, n: u32, objects: *const *mut c_void) -> HRESULT {
    // SAFETY: as above.
    timed(RESIDENT, || format!("{n} objects"), || unsafe { (O_RESIDENT.get().unwrap())(this, n, objects) })
}

unsafe extern "system" fn h_evict(this: *mut c_void, n: u32, objects: *const *mut c_void) -> HRESULT {
    // SAFETY: as above.
    timed(EVICT, || format!("{n} objects"), || unsafe { (O_EVICT.get().unwrap())(this, n, objects) })
}

unsafe extern "system" fn h_open(this: *mut c_void, at: *const c_void, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    // SAFETY: as above.
    timed(OPEN, || format!("at {at:p}"), || unsafe { (O_OPEN.get().unwrap())(this, at, riid, out) })
}

unsafe extern "system" fn h_open1(this: *mut c_void, at: *const c_void, bytes: usize, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    // SAFETY: as above.
    timed(OPEN1, || format!("at {at:p}, {} KiB", bytes >> 10), || unsafe { (O_OPEN1.get().unwrap())(this, at, bytes, riid, out) })
}

unsafe extern "system" fn h_execute(this: *mut c_void, n: u32, lists: *const *mut c_void) {
    // SAFETY: as above.
    timed(EXECUTE, || format!("queue {this:p}, {n} lists"), || unsafe { (O_EXECUTE.get().unwrap())(this, n, lists) })
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn h_tiles(
    this: *mut c_void,
    resource: *mut c_void,
    regions: u32,
    coords: *const D3D12_TILED_RESOURCE_COORDINATE,
    sizes: *const D3D12_TILE_REGION_SIZE,
    heap: *mut c_void,
    ranges: u32,
    flags: *const D3D12_TILE_RANGE_FLAGS,
    starts: *const u32,
    counts: *const u32,
    mapping: D3D12_TILE_MAPPING_FLAGS,
) {
    let what = || {
        // SAFETY: the caller's arrays of `ranges` counts, read for the log only.
        let tiles: u64 = if counts.is_null() { 0 } else { (0..ranges as usize).map(|i| u64::from(unsafe { *counts.add(i) })).sum() };
        format!("queue {this:p}, resource {resource:p}, {regions} regions, heap {heap:p}, {ranges} ranges, {tiles} tiles")
    };
    // SAFETY: as above.
    timed(TILES, what, || unsafe {
        (O_TILES.get().unwrap())(this, resource, regions, coords, sizes, heap, ranges, flags, starts, counts, mapping)
    })
}

unsafe extern "system" fn h_signal(this: *mut c_void, fence: *mut c_void, value: u64) -> HRESULT {
    // SAFETY: as above.
    timed(SIGNAL, || format!("queue {this:p}, fence {fence:p}, value {value}"), || unsafe { (O_SIGNAL.get().unwrap())(this, fence, value) })
}

unsafe extern "system" fn h_wait(this: *mut c_void, fence: *mut c_void, value: u64) -> HRESULT {
    // SAFETY: as above.
    timed(WAIT, || format!("queue {this:p}, fence {fence:p}, value {value}"), || unsafe { (O_WAIT.get().unwrap())(this, fence, value) })
}

unsafe extern "system" fn h_reset(this: *mut c_void) -> HRESULT {
    // SAFETY: as above.
    timed(RESET, || format!("allocator {this:p}"), || unsafe { (O_RESET.get().unwrap())(this) })
}

unsafe extern "system" fn h_map(this: *mut c_void, sub: u32, range: *const D3D12_RANGE, out: *mut *mut c_void) -> HRESULT {
    // SAFETY: as above.
    timed(MAP, || format!("resource {this:p}, subresource {sub}"), || unsafe { (O_MAP.get().unwrap())(this, sub, range, out) })
}

unsafe extern "system" fn h_barrier(this: *mut c_void, n: u32, barriers: *const D3D12_RESOURCE_BARRIER) {
    // SAFETY: as above.
    timed(BARRIER, || format!("list {this:p}, {n} barriers"), || unsafe { (O_BARRIER.get().unwrap())(this, n, barriers) })
}

/// Patches the tables (once), when `VICTORY_DRIVER_SLOW_MS` is set: called with the host's device and first queue.
pub(crate) fn install(device: &ID3D12Device, queue: &ID3D12CommandQueue) {
    if slow_ns() == 0 {
        return;
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = START.get_or_init(std::time::Instant::now);
        let mut done = Vec::new();
        // SAFETY: each slot is of the live table of its object and is written once with a hook of the same type;
        // the original is stored for its hook before the slot is written, so no call through a hook finds none.
        unsafe {
            macro_rules! put {
                ($slot:expr, $hook:expr, $orig:expr, $name:expr) => {{
                    let at = $slot;
                    let _ = $orig.set(std::ptr::read_volatile(at));
                    if patch(at, $hook).is_some() {
                        done.push($name);
                    }
                }};
            }
            let d: *mut ID3D12Device_Vtbl = table(device);
            put!(&raw mut (*d).CreateHeap, h_heap as CreateHeapFn, O_HEAP, "CreateHeap");
            put!(&raw mut (*d).CreateCommittedResource, h_committed as CommittedFn, O_COMMITTED, "CreateCommittedResource");
            put!(&raw mut (*d).CreatePlacedResource, h_placed as PlacedFn, O_PLACED, "CreatePlacedResource");
            put!(&raw mut (*d).CreateReservedResource, h_reserved as ReservedFn, O_RESERVED, "CreateReservedResource");
            put!(&raw mut (*d).MakeResident, h_resident as PageablesFn, O_RESIDENT, "MakeResident");
            put!(&raw mut (*d).Evict, h_evict as PageablesFn, O_EVICT, "Evict");
            if let Ok(d3) = device.cast::<ID3D12Device3>() {
                let t: *mut ID3D12Device3_Vtbl = table(&d3);
                put!(&raw mut (*t).OpenExistingHeapFromAddress, h_open as OpenFn, O_OPEN, "OpenExistingHeapFromAddress");
            }
            if let Ok(d13) = device.cast::<ID3D12Device13>() {
                let t: *mut ID3D12Device13_Vtbl = table(&d13);
                put!(&raw mut (*t).OpenExistingHeapFromAddress1, h_open1 as Open1Fn, O_OPEN1, "OpenExistingHeapFromAddress1");
            }
            let q: *mut ID3D12CommandQueue_Vtbl = table(queue);
            put!(&raw mut (*q).ExecuteCommandLists, h_execute as ExecuteFn, O_EXECUTE, "ExecuteCommandLists");
            put!(&raw mut (*q).UpdateTileMappings, h_tiles as TilesFn, O_TILES, "UpdateTileMappings");
            put!(&raw mut (*q).Signal, h_signal as FenceFn, O_SIGNAL, "Signal");
            put!(&raw mut (*q).Wait, h_wait as FenceFn, O_WAIT, "Wait");
            if let Ok(allocator) = device.CreateCommandAllocator::<ID3D12CommandAllocator>(D3D12_COMMAND_LIST_TYPE_DIRECT) {
                let a: *mut ID3D12CommandAllocator_Vtbl = table(&allocator);
                put!(&raw mut (*a).Reset, h_reset as ResetFn, O_RESET, "allocator Reset");
                if let Ok(list) = device.CreateCommandList::<_, _, ID3D12GraphicsCommandList>(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None) {
                    let l: *mut ID3D12GraphicsCommandList_Vtbl = table(&list);
                    put!(&raw mut (*l).ResourceBarrier, h_barrier as BarrierFn, O_BARRIER, "ResourceBarrier");
                    let _ = list.Close();
                }
            }
            let mut buffer: Option<ID3D12Resource> = None;
            if device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                        Width: 256,
                        Height: 1,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                        ..Default::default()
                    },
                    D3D12_RESOURCE_STATE_GENERIC_READ,
                    None,
                    &mut buffer,
                )
                .is_ok()
                && let Some(b) = &buffer
            {
                let r: *mut ID3D12Resource_Vtbl = table(b);
                put!(&raw mut (*r).Map, h_map as MapFn, O_MAP, "Map");
            }
        }
        tracing::info!(
            ms = slow_ns() as f64 / 1e6,
            create_sites = sites::on(),
            "driver call meter on (VICTORY_DRIVER_SLOW_MS): {} patched",
            done.join(", ")
        );
    });
}
