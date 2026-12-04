//! (Round 27) The title's write-combined ("wc") arena in the card's memory, read in place: `VICTORY_WC_INPLACE`.
//! Notes: `fault-sites\wc-inplace-notes.md`.
//!
//! The PC-native form of the console's shared memory: the arena (1277 MiB, made once by the title through
//! `XMemVirtualAlloc` at an address of the runtime's choice) would be a buffer in a GPU upload heap (resizable BAR),
//! the title's CPU writing the card's memory through the heap's `Map()` pointer and the card reading its bytes in
//! place: no discovery, no refresh, no copy, no copy-back for that class.
//!
//! - `verify` (built, the gate): the arena stays ordinary memory and the copy path stays the source of truth for
//!   drawing. Beside it:
//!   - **the allocation, tried at the arena's own allocation** ([`arena_allocation`]): the host device (made then
//!     if it is not yet: the title configures its graphics memory and allocates the arena before it creates its
//!     device), `D3D12_FEATURE_D3D12_OPTIONS16.GPUUploadHeapSupported`, the card's budget, a GPU upload heap of the
//!     arena's size with one buffer placed over all of it (shaders may write it), `Map()`, and the pointer's checks
//!     (64 KiB aligned, above 4 GiB, below 2^40 if ray tracing is on, `VirtualQuery` committed over the whole size);
//!     said, and given back (verify hands the title nothing);
//!   - **the routing, counted** ([`bound`]): every range a draw binds in the arena is what in place would be
//!     (the in-place buffer, offset = address - arena base): counted by bind kind, with what could not be bound so
//!     (a root CBV not 256-aligned: a per-draw fill, which in place reads the card's memory on the CPU; a range in the
//!     shared section window; past the arena's end);
//!   - **the compare** ([`submission`], [`card_done`]): of the ranges a submission binds in the arena (up to
//!     `VICTORY_WC_INPLACE_VERIFY_KB` KiB a submission, default 512, 64 KiB of a range at most at a rotating
//!     offset), the title's bytes are hashed after the submission's refreshes, with the copy's CPU side (what the
//!     card is given); when the card has run the submission, before the title is told of it (its fences, its
//!     bottom-of-pipe writes), the title's bytes are hashed again. In place the card reads the title's bytes when it
//!     runs, so a range the title changed in between is a range in place would have drawn with other bytes than
//!     the copy path did: **written after submit, the reuse hazard** (a buffer the title rewrote while the card had
//!     not run the work that reads it; conservative: a write after the draw but before the card's end counts too).
//!     Apart: ranges shaders may write (their landings change title memory), the copy already different at submit
//!     (the told path's matter, not in place's), ranges all zero (bound, never written).
//! - `1`: **refused this round, fail closed** (the arena is made as today, with a warning): the round-27 census
//!   says no-go as things stand (our CPU reads left in place: the texture readbacks' 3.7 MiB a frame, the per-draw
//!   CBV fills' 0.8 MiB, textures in the arena with no write watch to tell their changes; the title's own loads of
//!   the water maps). What `1` needs first is in the notes.
//!
//! Line every 5 s: `wc in place (VICTORY_WC_INPLACE=verify, round 27) ...`.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

/// 0 off, 1 `VICTORY_WC_INPLACE=1`, 2 `verify`.
pub(crate) fn mode() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("VICTORY_WC_INPLACE").as_deref().map(str::trim) {
        Ok("1") => 1,
        Ok("verify") => 2,
        _ => 0,
    })
}

const K64: u64 = 64 << 10;

/// What the trial made: the heap, the buffer over it, where the CPU sees it.
struct Trial {
    buffer: ID3D12Resource,
    heap: ID3D12Heap,
    cpu: usize,
    gpu: u64,
    bytes: u64,
}

impl Drop for Trial {
    fn drop(&mut self) {
        // SAFETY: our own mapping of our own buffer.
        unsafe { self.buffer.Unmap(0, None) };
        let _ = &self.heap;
    }
}

/// (victory-hle `XMemVirtualAlloc`, at the wc arena's allocation, `bytes` its size) The in-place arena: the CPU
/// address to hand the title, or `None` (the runtime makes the arena as today). This round verify tries it and gives
/// it back; `1` is refused (fail closed). Everything is checked before any pointer would leave.
pub fn arena_allocation(bytes: usize) -> Option<usize> {
    let mode = mode();
    if mode == 0 {
        return None;
    }
    if mode == 1 {
        return hand_out(bytes);
    }
    let began = std::time::Instant::now();
    let made_before = crate::host::host_made().is_some();
    let trial = make(bytes as u64);
    let ms = began.elapsed().as_secs_f64() * 1e3;
    match trial {
        Ok((trial, [budget, used_before, used_after])) => {
            let at = trial.cpu;
            tracing::info!(
                cpu = format_args!("{at:#x}"),
                gpu = format_args!("{:#x}", trial.gpu),
                bytes = trial.bytes,
                aligned_64k = at % K64 as usize == 0,
                above_2_40 = at >= 1 << 40,
                device_made_here = !made_before,
                ms = format_args!("{ms:.0}"),
                budget_mb = budget >> 20,
                used_mb_before = used_before >> 20,
                used_mb_after = used_after >> 20,
                "wc in place (round 27): the arena's card buffer made and mapped (a GPU upload heap, one buffer placed over \
                 it, shaders may write it), every check passed"
            );
            if mode == 1 {
                tracing::warn!(
                    "wc in place: VICTORY_WC_INPLACE=1 refused (round 27, fail closed): the census says no-go as things \
                     stand (our CPU reads that stay in place: texture readbacks, per-draw CBV fills, title copies, textures in \
                     the arena without write watch; the title's loads of the water maps); the arena is made as today. See \
                     fault-sites\\wc-inplace-notes.md"
                );
            } else {
                tracing::info!(
                    "wc in place: ON as verify (VICTORY_WC_INPLACE=verify, round 27): the trial buffer is given back, the arena \
                     stays ordinary memory and the copy path draws; binds resolved as in place counted, bound ranges compared \
                     after the card ran them (the line \"wc in place\" every 5 s)"
                );
            }
            drop(trial);
            None
        }
        Err(why) => {
            tracing::warn!(
                mode,
                ms = format_args!("{ms:.0}"),
                "wc in place: no card buffer for the arena ({why}); the arena is made as today"
            );
            None
        }
    }
}

/// (Round 28B, `=1`) As [`make`], with the mapping kept below 2^40: the title's own ray-tracing structure builder
/// (xboxbvhbuilder.dll, which runs with our builder off too) throws "DestAccelerationStructureData can not have more
/// than 40b of address set" for a structure in an arena above it (run r28b-on1-mandy: the title's C++ exception at
/// the scene's first frame). The driver maps a GPU upload heap bottom-up from the process's randomised base, which
/// lies above 2^40 (1.5-2.3 TiB in the probe); so for the moment of the heap's creation and mapping every free range of
/// the address space above 2^40 (and below 4 GiB) is reserved by us, and given back right after: the mapping can
/// only go where the title's limit is.
fn make_low(bytes: u64) -> Result<(Trial, [u64; 3], usize), String> {
    let top = below_bits();
    let held = hold_high_space(top);
    let made = make(bytes);
    let n = held.len();
    for &(at, _) in &held {
        // SAFETY: our own reservations.
        unsafe { windows_sys::Win32::System::Memory::VirtualFree(at as *mut _, 0, windows_sys::Win32::System::Memory::MEM_RELEASE) };
    }
    let (trial, memory) = made?;
    if trial.cpu as u64 + trial.bytes > 1 << top || trial.cpu < 1 << 32 {
        return Err(format!(
            "the mapping landed at {:#x}+{:#x} with {n} free ranges held: not inside 4 GiB..2^{top} (the title's builder refuses              addresses above 2^40; VICTORY_WC_INPLACE_BELOW asks for less)",
            trial.cpu, trial.bytes
        ));
    }
    Ok((trial, memory, n))
}

/// (Engineer I2, `VICTORY_WC_INPLACE_BELOW=<bits>`, 32 < bits <= 40, default 40) The arena's mapping is kept below
/// 2^bits. 37 puts it where the copy-mode arena lies and where title memory by address reaches (`memory.rs`: a
/// directory of `MEMORY_PAGES` = 2^21 pages of 64 KiB, and `memory::ready` takes 40-bit addresses whose high dword is
/// 1..=0x1F): at 0xff80000000 the ray-tracing programs' loads through arena addresses read 0 (the page 0x1fffff0000
/// noted every frame in every in-place run).
fn below_bits() -> u32 {
    static BITS: OnceLock<u32> = OnceLock::new();
    *BITS.get_or_init(|| {
        std::env::var("VICTORY_WC_INPLACE_BELOW").ok().and_then(|v| v.trim().parse::<u32>().ok()).filter(|b| (33..=40).contains(b)).unwrap_or(40)
    })
}

/// Every free range of the address space above 2^`top`, and from 64 KiB to 4 GiB, reserved: (address, bytes).
fn hold_high_space(top: u32) -> Vec<(usize, usize)> {
    use windows_sys::Win32::System::Memory::{MEM_FREE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_NOACCESS, VirtualAlloc, VirtualQuery};
    let mut held = Vec::new();
    for (from, to) in [(1usize << top, 0x7fff_ffff_0000usize), (0x1_0000, 1 << 32)] {
        let mut at = from;
        while at < to && held.len() < 65536 {
            let mut info = MEMORY_BASIC_INFORMATION::default();
            // SAFETY: a query of the address space.
            let n = unsafe { VirtualQuery(at as *const _, &mut info, size_of_val(&info)) };
            if n == 0 {
                break;
            }
            let base = info.BaseAddress as usize;
            let end = (base + info.RegionSize).min(to);
            if info.State == MEM_FREE {
                let a = at.max(base).next_multiple_of(K64 as usize);
                let b = end / K64 as usize * K64 as usize;
                if b > a {
                    // SAFETY: a reservation of free address space.
                    let got = unsafe { VirtualAlloc(a as *const _, b - a, MEM_RESERVE, PAGE_NOACCESS) };
                    if !got.is_null() {
                        held.push((got as usize, b - a));
                    }
                }
            }
            if end <= at {
                break;
            }
            at = end;
        }
    }
    held
}

fn make(bytes: u64) -> Result<(Trial, [u64; 3]), String> {
    let host = crate::host::host().ok_or("no host device")?;
    if !host.mapped_card_memory() {
        return Err("GPU upload heaps not supported (D3D12_FEATURE_D3D12_OPTIONS16.GPUUploadHeapSupported false)".into());
    }
    let size = bytes.next_multiple_of(K64);
    let memory = host.video_memory_groups().map(|g| g[0]);
    if let Some([budget, used, ..]) = memory
        && used + size > budget / 10 * 8
    {
        return Err(format!("the card's budget: {} MiB used of {} MiB, {} MiB more would pass 80 %", used >> 20, budget >> 20, size >> 20));
    }
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: plain creation with valid descriptions.
    unsafe {
        host.device.CreateHeap(
            &D3D12_HEAP_DESC {
                SizeInBytes: size,
                Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_GPU_UPLOAD, ..Default::default() },
                Alignment: 0,
                Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
            },
            &mut heap,
        )
    }
    .map_err(|e| format!("CreateHeap(GPU_UPLOAD, {} MiB): {e}", size >> 20))?;
    let heap = heap.ok_or("CreateHeap gave nothing")?;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: a buffer placed at the start of a live heap of its size.
    unsafe { host.device.CreatePlacedResource(&heap, 0, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut buffer) }
        .map_err(|e| format!("CreatePlacedResource: {e}"))?;
    let buffer = buffer.ok_or("CreatePlacedResource gave nothing")?;
    let mut cpu = std::ptr::null_mut();
    // The CPU only writes it: no range is read.
    let none = D3D12_RANGE { Begin: 0, End: 0 };
    // SAFETY: a buffer in a CPU-visible heap.
    unsafe { buffer.Map(0, Some(&none), Some(&mut cpu)) }.map_err(|e| format!("Map: {e}"))?;
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() };
    let trial = Trial { buffer, heap, cpu: cpu as usize, gpu, bytes: size };
    let at = trial.cpu;
    if at == 0 || at % K64 as usize != 0 {
        return Err(format!("the mapping at {at:#x} is not 64 KiB aligned"));
    }
    if at < 1 << 32 {
        return Err(format!("the mapping at {at:#x} is below 4 GiB (the arena has no 32-bit flag; kept above, as xmem does)"));
    }
    let ray_tracing = std::env::var("VICTORY_BVH_BUILDER").is_ok_and(|v| v.trim() == "1");
    if ray_tracing && at as u64 + size > 1 << 40 {
        return Err(format!("the mapping at {at:#x} lies above 2^40 and ray tracing is on (the title's BVH builder refuses it)"));
    }
    if gpu == 0 || gpu % 256 != 0 {
        return Err(format!("the buffer's GPU address {gpu:#x} is not 256-aligned"));
    }
    {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
        let mut info = MEMORY_BASIC_INFORMATION::default();
        // SAFETY: a query of our own mapping's state.
        let n = unsafe { VirtualQuery(at as *const _, &mut info, size_of_val(&info)) };
        if n == 0 || info.State != MEM_COMMIT || (info.RegionSize as u64) < size {
            return Err(format!(
                "VirtualQuery of the mapping: state {:#x} protect {:#x} region {:#x} (wanted committed over {size:#x})",
                info.State, info.Protect, info.RegionSize
            ));
        }
    }
    let after = host.video_memory_groups().map(|g| g[0]);
    let (budget, before) = memory.map_or((0, 0), |m| (m[0], m[1]));
    Ok((trial, [budget, before, after.map_or(0, |m| m[1])]))
}

// --- (Round 28B) `VICTORY_WC_INPLACE=1`: the arena handed to the title ---

const M4: usize = 4 << 20;

/// What the title was handed: the card buffer over the GPU upload heap, and where the title's arena lies in it.
struct Live {
    buffer: ID3D12Resource,
    heap: ID3D12Heap,
    /// The title's arena `[base, base + bytes)`, 4 MiB aligned, inside our mapping `[map, map + mapped)`; routed:
    /// `[base, base + routed)` (the arena rounded up to 4 MiB: windows of title memory are cut on that grid).
    base: usize,
    bytes: usize,
    routed: usize,
    map: usize,
    mapped: u64,
    /// The GPU address of `base`.
    gpu: u64,
}

// SAFETY: D3D12 objects are free-threaded; the rest is plain numbers.
unsafe impl Send for Live {}
// SAFETY: as above.
unsafe impl Sync for Live {}

static LIVE: OnceLock<Live> = OnceLock::new();
/// `[base, base + routed)` while live, for the cheap tests: (0, 0) otherwise.
static ROUTED: [std::sync::atomic::AtomicUsize; 2] = [const { std::sync::atomic::AtomicUsize::new(0) }; 2];

/// Whether the title holds the in-place arena.
#[inline]
pub(crate) fn live() -> bool {
    ROUTED[1].load(Relaxed) != 0
}

/// Whether `[at, at + len)` lies in the in-place arena (routed span) whole.
#[inline]
pub(crate) fn contains(at: usize, len: usize) -> bool {
    let end = ROUTED[1].load(Relaxed);
    end != 0 && at >= ROUTED[0].load(Relaxed) && at.saturating_add(len) <= end
}

/// Bytes of `[at, at + len)` in the in-place arena.
#[inline]
pub(crate) fn overlap(at: usize, len: usize) -> usize {
    let end = ROUTED[1].load(Relaxed);
    if end == 0 {
        return 0;
    }
    let (from, to) = (at.max(ROUTED[0].load(Relaxed)), at.saturating_add(len).min(end));
    to.saturating_sub(from)
}

/// Whether a switch of round 28B that `=1` needs is on by itself: `name` set to `1` (or `verify`), or unset with
/// `VICTORY_WC_INPLACE=1`. 0 off, 1 on, 2 verify.
pub(crate) fn implied(name: &str) -> u8 {
    match std::env::var(name).as_deref().map(str::trim) {
        Ok("1") => 1,
        Ok("verify") => 2,
        Ok(_) => 0,
        Err(_) if mode() == 1 => 1,
        Err(_) => 0,
    }
}

/// (`VICTORY_WC_INPLACE=1`, at the arena's allocation) The trial as in verify, kept: the title gets the mapped pointer
/// (4 MiB aligned inside a mapping 4 MiB bigger than the arena rounded up to 4 MiB), the arena's ranges are routed
/// to the card buffer from here on. Every check is done before the pointer leaves; any failure: `None` (the arena is
/// made as today).
fn hand_out(bytes: usize) -> Option<usize> {
    let began = std::time::Instant::now();
    let made_before = crate::host::host_made().is_some();
    let routed = bytes.next_multiple_of(M4);
    // The host device first (made here if the title has not made one yet), outside the address-space window.
    if crate::host::host().is_none() {
        tracing::warn!("wc in place: VICTORY_WC_INPLACE=1 not taken: no host device; the arena is made as today");
        return None;
    }
    let trial = make_low((routed + M4) as u64);
    let ms = began.elapsed().as_secs_f64() * 1e3;
    let (trial, [budget, used_before, used_after], held) = match trial {
        Ok(t) => t,
        Err(why) => {
            tracing::warn!(ms = format_args!("{ms:.0}"), "wc in place: VICTORY_WC_INPLACE=1 not taken: no card buffer for the arena ({why}); the arena is made as today");
            return None;
        }
    };
    let map = trial.cpu;
    let base = map.next_multiple_of(M4);
    if base + routed > map + trial.bytes as usize {
        tracing::warn!(map = format_args!("{map:#x}"), "wc in place: the arena does not fit the mapping 4 MiB aligned; the arena is made as today");
        return None;
    }
    let gpu = trial.gpu + (base - map) as u64;
    let mapped = trial.bytes;
    let live = Live { buffer: trial.buffer.clone(), heap: trial.heap.clone(), base, bytes, routed, map, mapped, gpu };
    crate::host::name(&live.buffer, || format!("the wc arena in place {base:#x}+{bytes:#x}"));
    if LIVE.set(live).is_err() {
        tracing::warn!("wc in place: a second arena asked for; the arena is made as today");
        return None;
    }
    // The mapping stays for the process (the title holds the pointer): never unmapped.
    std::mem::forget(trial);
    ROUTED[0].store(base, Relaxed);
    ROUTED[1].store(base + routed, Relaxed);
    // The span every other part names the arena by (the census, the fills, the routing count).
    crate::wcread::arena(base, bytes);
    tracing::info!(
        cpu = format_args!("{base:#x}"),
        map = format_args!("{map:#x}"),
        gpu = format_args!("{gpu:#x}"),
        bytes,
        mapped,
        above_2_40 = base >= 1 << 40,
        device_made_here = !made_before,
        ms = format_args!("{ms:.0}"),
        budget_mb = budget >> 20,
        used_mb_before = used_before >> 20,
        used_mb_after = used_after >> 20,
        free_ranges_held = held,
        "wc in place: ON (VICTORY_WC_INPLACE=1, round 28B): the title's write-combined arena IS the card's memory (a GPU \
         upload heap, one buffer over it); its buffers and windows are bound there in place: no copy, no refresh, no \
         asking, no copy-back; textures in it are told changed by the title's tells, our writes and the card's (line \"wc \
         in place\" every 5 s)"
    );
    Some(base)
}

/// (`shadow::lookup`, `shadow::loose`) Title memory `[start, start + len)` in the in-place arena: the arena's buffer
/// at its place, as `crate::inplace` would give it; `None` outside (or straddling) it.
pub(crate) fn placed_for(start: u64, len: u64, window: bool) -> Option<crate::inplace::Placed> {
    if !live() {
        return None;
    }
    let l = LIVE.get()?;
    let (s, n) = (start as usize, len.max(1) as usize);
    if !contains(s, n) {
        if overlap(s, n) != 0 {
            IP[IP_STRADDLE].fetch_add(1, Relaxed);
            once_warn(start, len);
        }
        return None;
    }
    crate::inplace::counted(window, len);
    IP[if window { IP_WINDOWS } else { IP_BUFFERS }].fetch_add(1, Relaxed);
    IP[if window { IP_WINDOW_BYTES } else { IP_BUFFER_BYTES }].fetch_add(len, Relaxed);
    Some(crate::inplace::Placed {
        buffer: l.buffer.clone(),
        heap: l.heap.clone(),
        gpu: l.gpu + (s - l.base) as u64,
        bias: (s - l.map) as u64,
    })
}

fn once_warn(start: u64, len: u64) {
    static N: AtomicU64 = AtomicU64::new(0);
    if N.fetch_add(1, Relaxed) < 4 {
        tracing::warn!(
            start = format_args!("{start:#x}"),
            len,
            "wc in place: a range straddles the in-place arena's edge: a copy (fallback, counted)"
        );
    }
}

/// The in-place arena's buffer, and the offset in it of title address `at` (for copies on the card).
pub(crate) fn buffer_at(at: usize) -> Option<(ID3D12Resource, u64)> {
    let l = LIVE.get()?;
    contains(at, 1).then(|| (l.buffer.clone(), (at - l.map) as u64))
}

/// (victory-hle) Whether `at` lies in the in-place arena the title was handed, and the arena (base, bytes).
pub fn owns(at: usize) -> Option<(usize, usize)> {
    let l = LIVE.get()?;
    (at >= l.base && at < l.base + l.bytes).then_some((l.base, l.bytes))
}

// The counters of `=1` (since the line).
const IP_BUFFERS: usize = 0;
const IP_BUFFER_BYTES: usize = 1;
const IP_WINDOWS: usize = 2;
const IP_WINDOW_BYTES: usize = 3;
const IP_STRADDLE: usize = 4;
/// Our CPU reads of in-place memory through `host::read`: bytes, ns.
const IP_READ_BYTES: usize = 5;
const IP_READ_NS: usize = 6;
// (7, 8: free.)
/// Title buffer copies with an in-place side: on the card; on the CPU (fallback) and its bytes.
const IP_COPY_CARD: usize = 9;
const IP_COPY_CPU: usize = 10;
const IP_COPY_CPU_BYTES: usize = 11;
/// Textures in the arena: refreshes asked, passed over (no tell since), read (changed or first), bytes read, the
/// safety net's hashes, its finds (a change no tell named), bytes it read.
const IP_TEX_ASKED: usize = 12;
const IP_TEX_SAME: usize = 13;
const IP_TEX_READ: usize = 14;
const IP_TEX_BYTES: usize = 15;
const IP_TEX_NET: usize = 16;
const IP_TEX_NET_FOUND: usize = 17;
const IP_TEX_NET_BYTES: usize = 18;
/// Tells into the arena (marks): title hooks, kernel and our writes, GPU writes landed.
const IP_TELL_TITLE: usize = 19;
const IP_TELL_OURS: usize = 20;
const IP_TELL_GPU: usize = 21;
/// The frame throttle: waits, ns, timed out.
const IP_WAITS: usize = 22;
const IP_WAIT_NS: usize = 23;
const IP_WAIT_LATE: usize = 24;
/// Directory pages named in place.
const IP_DIRECTORY: usize = 25;
const IP_N: usize = 26;
static IP: [AtomicU64; IP_N] = [const { AtomicU64::new(0) }; IP_N];

/// (`host::read`, the chokepoint of our reads of title memory) `len` bytes at `at` were read, taking `ns`; counted if
/// they lie in the in-place arena.
#[inline]
pub(crate) fn read_by_us(at: usize, len: usize, ns: u64) {
    let n = overlap(at, len);
    if n != 0 {
        IP[IP_READ_BYTES].fetch_add(n as u64, Relaxed);
        IP[IP_READ_NS].fetch_add(ns, Relaxed);
    }
}

/// Whether `[at, at + len)` touches the in-place arena (the reader times its read for [`read_by_us`]).
#[inline]
pub(crate) fn touches(at: usize, len: usize) -> bool {
    overlap(at, len) != 0
}

/// (A read that is not through `host::read`) Counted as ours.
pub(crate) fn read_direct(at: usize, len: usize, ns: u64) {
    read_by_us(at, len, ns);
}

/// (`=1`) A title buffer copy with a side in the arena: done on the card (`true`) or on the CPU.
pub(crate) fn title_copy(card: bool, len: usize) {
    if card {
        IP[IP_COPY_CARD].fetch_add(1, Relaxed);
    } else {
        IP[IP_COPY_CPU].fetch_add(1, Relaxed);
        IP[IP_COPY_CPU_BYTES].fetch_add(len as u64, Relaxed);
    }
}

/// (`memory.rs`) A directory page named in place.
pub(crate) fn directory_page() {
    IP[IP_DIRECTORY].fetch_add(1, Relaxed);
}

// --- (Round 28B) Textures in the arena told changed ---

/// `VICTORY_WC_TEXTURE_TELLS`: 1 (implied by `=1`) textures in the in-place arena are read only when a tell says
/// their memory changed (and by a slow rotating safety net); `verify` (copy path): the write watch decides as before,
/// and what the tells would have said is compared with it.
pub(crate) fn tells_mode() -> u8 {
    static M: OnceLock<u8> = OnceLock::new();
    *M.get_or_init(|| implied("VICTORY_WC_TEXTURE_TELLS"))
}

const BLOCK: usize = 64 << 10;

/// Per 64 KiB block of the arena: the generation of its last tell (0: none since the start).
static GEN: OnceLock<Vec<AtomicU64>> = OnceLock::new();
static GENERATION: AtomicU64 = AtomicU64::new(1);

fn gens() -> Option<&'static [AtomicU64]> {
    if tells_mode() == 0 {
        return None;
    }
    let (a, b) = crate::wcread::span();
    if b == 0 {
        return None;
    }
    Some(GEN.get_or_init(|| (0..(b - a).div_ceil(BLOCK) + 1).map(|_| AtomicU64::new(0)).collect()))
}

/// Who told: 0 the title's hooks, 1 kernel or our writes, 2 the card's writes landed.
pub(crate) fn told(at: usize, len: usize, who: usize) {
    if len == 0 {
        return;
    }
    // (Engineer T, `VICTORY_TEX_TOLD_TRACE`) A tell over the traced range.
    if crate::textold::tracing_on() {
        crate::textold::trace(at, len, ["arena tell: the title's hooked writers", "arena tell: kernel or our writes", "arena tell: the card's writes landed"][who.min(2)]);
    }
    let (a, b) = crate::wcread::span();
    let (from, to) = (at.max(a), at.saturating_add(len).min(b));
    if from >= to {
        return;
    }
    let Some(g) = gens() else { return };
    let n = GENERATION.fetch_add(1, Relaxed) + 1;
    // (Engineer T, `VICTORY_WC_TEXTURE_RACE=1`) The newest tell over each block, for (A).
    #[cfg(feature = "diagnostics")]
    crate::texrace::told(from, to - from, who, n);
    for block in (from - a) / BLOCK..=(to - 1 - a) / BLOCK {
        if let Some(x) = g.get(block) {
            x.fetch_max(n, Relaxed);
        }
        #[cfg(feature = "diagnostics")]
        if let Some(w) = who_table(g.len()).get(block) {
            w.store(who.min(2) as u8 + 1, Relaxed);
        }
    }
    IP[IP_TELL_TITLE + who.min(2)].fetch_add(1, Relaxed);
}

/// The latest tell over `[at, at + len)` (`None`: not in the arena or tells off).
pub(crate) fn told_since(at: usize, len: usize) -> Option<u64> {
    let (a, b) = crate::wcread::span();
    if at < a || at.saturating_add(len) > b || len == 0 {
        return None;
    }
    let g = gens()?;
    Some((((at - a) / BLOCK)..=((at + len - 1 - a) / BLOCK)).filter_map(|i| g.get(i)).map(|x| x.load(Relaxed)).max().unwrap_or(0))
}

/// The generation now (a texture read after this has every tell up to it).
pub(crate) fn generation_now() -> u64 {
    GENERATION.load(Relaxed)
}

/// (texture.rs, an in-place texture's refresh) Counted.
pub(crate) fn texture_asked(read: Option<usize>) {
    IP[IP_TEX_ASKED].fetch_add(1, Relaxed);
    match read {
        None => IP[IP_TEX_SAME].fetch_add(1, Relaxed),
        Some(n) => {
            IP[IP_TEX_BYTES].fetch_add(n as u64, Relaxed);
            IP[IP_TEX_READ].fetch_add(1, Relaxed)
        }
    };
}

/// (texture.rs) The safety net hashed `n` bytes; `found` a change no tell named.
pub(crate) fn texture_net(n: usize, found: bool) {
    IP[IP_TEX_NET].fetch_add(1, Relaxed);
    IP[IP_TEX_NET_BYTES].fetch_add(n as u64, Relaxed);
    if found {
        IP[IP_TEX_NET_FOUND].fetch_add(1, Relaxed);
    }
}

/// The safety net's turn for a texture at `at` (one texture in `NET_EVERY` frames by address) and the frame's
/// budget of its reads (`VICTORY_WC_TEXTURE_NET_KB` a frame, default 256; 0: no net).
pub(crate) fn net_turn(at: usize, len: usize) -> bool {
    const NET_EVERY: u64 = 64;
    static KB: OnceLock<u64> = OnceLock::new();
    let kb = *KB.get_or_init(|| std::env::var("VICTORY_WC_TEXTURE_NET_KB").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(256));
    if kb == 0 {
        return false;
    }
    let frame = crate::frame::current();
    if !frame.wrapping_add((at >> 16) as u64).is_multiple_of(NET_EVERY) {
        return false;
    }
    static SPENT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    if SPENT[0].swap(frame, Relaxed) != frame {
        SPENT[1].store(0, Relaxed);
    }
    SPENT[1].fetch_add(len as u64, Relaxed) + len as u64 <= kb << 10
}

/// (Engineer I2, `VICTORY_WC_TEXTURE_AUDIT=1`, diagnostics) The audit's turn for a texture at `at` that a refresh is
/// about to pass over: each texture once in 16 frames by address, any size, up to 16 MiB of reads a frame.
#[cfg(feature = "diagnostics")]
pub(crate) fn audit_turn(at: usize, len: usize) -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| {
        let on = std::env::var("VICTORY_WC_TEXTURE_AUDIT").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::info!("wc in place AUDIT on (VICTORY_WC_TEXTURE_AUDIT=1): textures in the arena that a refresh passes over (no tell since the last read) are hashed again in turn, any size; a change is a writer no tell names");
        }
        on
    }) {
        return false;
    }
    let frame = crate::frame::current();
    if !frame.wrapping_add((at >> 16) as u64).is_multiple_of(16) {
        return false;
    }
    static SPENT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    if SPENT[0].swap(frame, Relaxed) != frame {
        SPENT[1].store(0, Relaxed);
    }
    SPENT[1].fetch_add(len as u64, Relaxed) + len as u64 <= 16 << 20
}

/// (Engineer I2, diagnostics) Per 64 KiB block of the arena, who told last: 0 none, 1 the title's hooks, 2 kernel or
/// our writes, 3 the card's writes landed.
#[cfg(feature = "diagnostics")]
fn who_table(n: usize) -> &'static [std::sync::atomic::AtomicU8] {
    static WHO: OnceLock<Vec<std::sync::atomic::AtomicU8>> = OnceLock::new();
    WHO.get_or_init(|| (0..n).map(|_| std::sync::atomic::AtomicU8::new(0)).collect())
}

/// Who told last over `[at, at + len)` (the newest block's), as a word.
#[cfg(feature = "diagnostics")]
fn last_who(at: usize, len: usize) -> &'static str {
    let (a, b) = crate::wcread::span();
    let Some(g) = gens() else { return "tells off" };
    if at < a || at.saturating_add(len) > b || len == 0 {
        return "outside";
    }
    let who = who_table(g.len());
    let best = (((at - a) / BLOCK)..=((at + len - 1 - a) / BLOCK))
        .filter_map(|i| Some((g.get(i)?.load(Relaxed), who.get(i)?.load(Relaxed))))
        .max_by_key(|x| x.0)
        .map_or(0, |x| x.1);
    ["none", "the title's hooks", "kernel or ours", "the card's writes"][usize::from(best.min(3))]
}

/// (Engineer I2, `VICTORY_WC_TEXTURE_AUDIT=1`) Textures the audit found stale: address -> frame found.
#[cfg(feature = "diagnostics")]
static STALE: Mutex<Option<HashMap<usize, u64>>> = Mutex::new(None);
/// Reads after a tell or a hash: [reads asked by a tell, of them same bytes, stale ones re-read].
#[cfg(feature = "diagnostics")]
static REREAD: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// (texture.rs, an in-place texture read) `by_tell` a read that was not the first (a tell or the net asked);
/// `same` its bytes were those of the last read. A texture the audit found stale is named with when it came back.
#[cfg(feature = "diagnostics")]
pub(crate) fn audit_reread(at: usize, by_tell: bool, same: bool) {
    if by_tell {
        REREAD[0].fetch_add(1, Relaxed);
        if same {
            REREAD[1].fetch_add(1, Relaxed);
        }
    }
    let mut s = STALE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = s.as_mut().and_then(|m| m.remove(&at)) {
        REREAD[2].fetch_add(1, Relaxed);
        let now = crate::frame::current();
        tracing::warn!(
            at = format_args!("{at:#x}"),
            found_at_frame = found,
            reread_at_frame = now,
            stale_frames = now.saturating_sub(found),
            told_by = last_who(at, 1),
            "wc in place AUDIT: a stale arena texture read again (a tell named it at last)"
        );
    }
}

/// (Engineer I2, `VICTORY_WC_TEXTURE_AUDIT=1`) One audit: `found` the memory differs from our last read;
/// `read_gen` the tells' generation at that read, `told` the latest tell over the texture's blocks (0: never).
#[cfg(feature = "diagnostics")]
pub(crate) fn audit(at: usize, len: usize, found: bool, read_gen: u64, told: u64, shape: String) {
    static N: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    N[0].fetch_add(1, Relaxed);
    N[2].fetch_add(len as u64, Relaxed);
    static FOUND: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    if found {
        N[1].fetch_add(1, Relaxed);
        let mut f = FOUND.lock().unwrap_or_else(|e| e.into_inner());
        STALE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).entry(at).or_insert(crate::frame::current());
        if !f.contains(&at) {
            f.push(at);
            N[3].fetch_add(1, Relaxed);
            if f.len() <= 64 {
                tracing::warn!(
                    at = format_args!("{at:#x}"),
                    bytes = len,
                    shape = %shape,
                    over_net_budget = len > 256 << 10,
                    read_gen,
                    told,
                    never_told = told == 0,
                    last_told_by = last_who(at, len),
                    lock_window = ?crate::lockmeter::write_window_over(at as u64, len as u64)
                        .map(|(s, e, last, open)| format!("{s:#x}..{e:#x} last lock/unlock frame {last}, open {open}")),
                    now = generation_now(),
                    frame = crate::frame::current(),
                    "wc in place AUDIT: a texture in the arena changed with no tell since our last read: it is drawn from stale texels (VICTORY_WC_TEXTURE_AUDIT)"
                );
            }
        }
    }
    static SINCE: Mutex<Option<(std::time::Instant, [u64; 4])>> = Mutex::new(None);
    let mut s = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    let now: [u64; 4] = std::array::from_fn(|k| N[k].load(Relaxed));
    let (t, was) = *s.get_or_insert((std::time::Instant::now(), now));
    if t.elapsed().as_secs() >= 5 {
        *s = Some((std::time::Instant::now(), now));
        tracing::info!(
            "wc in place AUDIT (VICTORY_WC_TEXTURE_AUDIT=1), last 5 s: {} textures hashed again ({:.1} MiB), {} changed with no tell; {} distinct such textures since the start, {} of them stale now; since the start: reads asked by a tell {}, of them the same bytes {}, stale textures read again {}",
            now[0] - was[0],
            (now[2] - was[2]) as f64 / (1 << 20) as f64,
            now[1] - was[1],
            now[3],
            STALE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |m| m.len()),
            REREAD[0].load(Relaxed),
            REREAD[1].load(Relaxed),
            REREAD[2].load(Relaxed)
        );
    }
}

/// Reads `len` bytes of in-place memory at `at` into `to` with streaming loads (MOVNTDQA: write-combined memory
/// read through the bus at ~2 ns a byte instead of ~25), counted as ours. Plain copy where the CPU lacks SSE4.1.
pub(crate) fn stream_read(to: &mut [u8], at: *const u8) {
    let began = std::time::Instant::now();
    let len = to.len();
    // SAFETY: the caller's committed memory, `len` bytes; `to` ours.
    unsafe { stream_copy(to.as_mut_ptr(), at, len) };
    read_direct(at as usize, len, began.elapsed().as_nanos() as u64);
}

/// Copies `len` bytes of (write-combined) memory at `at` to `to` with streaming loads where 16-aligned (the head
/// and tail with plain loads); plain copy where the CPU lacks SSE4.1. Not counted (the caller counts).
///
/// # Safety
/// `len` committed bytes at `at`, `len` writable bytes at `to`.
pub(crate) unsafe fn stream_copy(to: *mut u8, at: *const u8, len: usize) {
    #[cfg(target_arch = "x86_64")]
    {
        if len >= 32 && std::arch::is_x86_feature_detected!("sse4.1") {
            let head = (16 - (at as usize) % 16) % 16;
            // SAFETY: the caller's ranges; `at + head` 16-aligned.
            unsafe {
                std::ptr::copy_nonoverlapping(at, to, head);
                stream(to.add(head), at.add(head), len - head);
            }
            return;
        }
    }
    // SAFETY: the caller's.
    unsafe { std::ptr::copy_nonoverlapping(at, to, len) };
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse4.1")]
unsafe fn stream(to: *mut u8, at: *const u8, len: usize) {
    use std::arch::x86_64::{__m128i, _mm_stream_load_si128, _mm_storeu_si128};
    let mut i = 0;
    while i + 64 <= len {
        // SAFETY: inside both ranges; `at + i` 16-aligned.
        unsafe {
            let a = _mm_stream_load_si128(at.add(i) as *const __m128i);
            let b = _mm_stream_load_si128(at.add(i + 16) as *const __m128i);
            let c = _mm_stream_load_si128(at.add(i + 32) as *const __m128i);
            let d = _mm_stream_load_si128(at.add(i + 48) as *const __m128i);
            _mm_storeu_si128(to.add(i) as *mut __m128i, a);
            _mm_storeu_si128(to.add(i + 16) as *mut __m128i, b);
            _mm_storeu_si128(to.add(i + 32) as *mut __m128i, c);
            _mm_storeu_si128(to.add(i + 48) as *mut __m128i, d);
        }
        i += 64;
    }
    while i + 16 <= len {
        // SAFETY: as above.
        unsafe { _mm_storeu_si128(to.add(i) as *mut __m128i, _mm_stream_load_si128(at.add(i) as *const __m128i)) };
        i += 16;
    }
    if i < len {
        // SAFETY: the rest, inside both ranges.
        unsafe { std::ptr::copy_nonoverlapping(at.add(i), to.add(i), len - i) };
    }
}

/// (Texture tells, verify, copy path) The write watch's answer for a texture in the arena against the tells': the
/// watch saw a change the tells did not name (a miss), the tells named one the watch did not see (over).
static TV: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

pub(crate) fn tells_verify(watch_changed: bool, tells_changed: bool) {
    TV[0].fetch_add(1, Relaxed);
    match (watch_changed, tells_changed) {
        (true, false) => TV[1].fetch_add(1, Relaxed),
        (false, true) => TV[2].fetch_add(1, Relaxed),
        (true, true) => TV[3].fetch_add(1, Relaxed),
        _ => 0,
    };
}

// --- The card's writes into the arena, told when the card has run them ---

/// Submission number, ranges its lists' shaders declare in the in-place arena (or, verify of the tells, in the
/// arena).
static GPU_PENDING: Mutex<VecDeque<(u64, Vec<(usize, usize)>)>> = Mutex::new(VecDeque::new());

/// (Submit) The ranges a submission's shaders may write in the arena.
pub(crate) fn gpu_writes_submitted(number: u64, ranges: Vec<(usize, usize)>) {
    if ranges.is_empty() || tells_mode() == 0 {
        return;
    }
    let mut p = GPU_PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if p.len() > 4096 {
        // The card far behind: told now (early, so a texture over them is read again later too).
        for (_, r) in p.drain(..) {
            for (a, n) in r {
                told(a, n, 2);
            }
        }
    }
    p.push_back((number, ranges));
}

fn gpu_writes_landed(number: u64) {
    let due: Vec<(u64, Vec<(usize, usize)>)> = {
        let mut p = GPU_PENDING.lock().unwrap_or_else(|e| e.into_inner());
        let n = p.iter().take_while(|(s, _)| *s <= number).count();
        p.drain(..n).collect()
    };
    for (_, r) in due {
        for (a, n) in r {
            told(a, n, 2);
        }
    }
}

// --- The frame throttle ---

/// The highest submission the card has run (told by the landings).
static DONE: AtomicU64 = AtomicU64::new(0);
/// Submissions started when each of the last two frames began: [frame F-1's, frame F's].
static BEGUN: Mutex<[u64; 2]> = Mutex::new([0; 2]);

/// (`frame`, a frame begins, `=1`) The title may not begin frame F+1 before the card has run frame F-1 (the palette's
/// three instances, the 3 × 0x2e000 buffer: frame-paced reuse with N = 3): waited for here, counted (expected never).
pub(crate) fn frame_begins(started: u64) {
    if !live() {
        return;
    }
    // At the begin of frame F+1: `b[1]` is what had started when frame F began, i.e. all of frame F-1's.
    let need = {
        let mut b = BEGUN.lock().unwrap_or_else(|e| e.into_inner());
        let need = b[1];
        *b = [b[1], started];
        need
    };
    if need == 0 || DONE.load(Relaxed) >= need {
        return;
    }
    let began = std::time::Instant::now();
    IP[IP_WAITS].fetch_add(1, Relaxed);
    while DONE.load(Relaxed) < need && crate::host::anything_flying() {
        if began.elapsed() > std::time::Duration::from_millis(50) {
            IP[IP_WAIT_LATE].fetch_add(1, Relaxed);
            break;
        }
        std::thread::sleep(std::time::Duration::from_micros(200));
    }
    IP[IP_WAIT_NS].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
}

/// The CPU-read budget (`VICTORY_WC_INPLACE_READ_MS`, ms a frame of our reads of in-place memory, default 4): over
/// it for 3 lines in a row the line says so as an error, and the safety net stops (fail closed: what reads the card's
/// memory is not to be paid for silently).
fn read_budget_ms() -> f64 {
    static MS: OnceLock<f64> = OnceLock::new();
    *MS.get_or_init(|| std::env::var("VICTORY_WC_INPLACE_READ_MS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(4.0))
}
static OVER: AtomicU64 = AtomicU64::new(0);

/// Whether our reads are over the budget (the optional readers stop).
pub(crate) fn over_budget() -> bool {
    OVER.load(Relaxed) >= 3
}

/// (Round 34) The flights' guard: flights seen, of them declaring arena writes, ranges, bytes.
static FG: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// (Round 34) `VICTORY_WC_INPLACE_FLIGHTS` (default on with `=1`; `0` off): each flight's shader writes in the in-place
/// arena join the flights' written ranges (`host::arena_flight_writes`). Round 28B's placed copies declared none: under
/// late waits and the relay (sibling commit 4c56dd1's point) our CPU reads of the arena at a later submission (title
/// copies out of it, texture reads on a tell) and waits for a memory value there did not wait for a flight's shaders.
pub(crate) fn flights_guard() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    live() && *ON.get_or_init(|| !std::env::var("VICTORY_WC_INPLACE_FLIGHTS").is_ok_and(|v| v.trim() == "0"))
}

/// (Round 34) Counted per flight.
pub(crate) fn flights_guard_count(ranges: &[(usize, usize)]) {
    FG[0].fetch_add(1, Relaxed);
    if !ranges.is_empty() {
        FG[1].fetch_add(1, Relaxed);
        FG[2].fetch_add(ranges.len() as u64, Relaxed);
        FG[3].fetch_add(ranges.iter().map(|r| (r.1 - r.0) as u64).sum(), Relaxed);
    }
}

/// Every 5 s (`=1`).
fn line_live(frames: f64) {
    let ip: Vec<u64> = IP.iter().map(|x| x.swap(0, Relaxed)).collect();
    let tv: Vec<u64> = TV.iter().map(|x| x.swap(0, Relaxed)).collect();
    let binds: Vec<[u64; 2]> = BINDS.iter().map(|k| [k[0].swap(0, Relaxed), k[1].swap(0, Relaxed)]).collect();
    let kinds: Vec<String> = binds
        .iter()
        .enumerate()
        .filter(|(_, k)| k[0] != 0)
        .map(|(i, k)| format!("{} {:.0} ({:.1} MiB)", KINDS[i], k[0] as f64 / frames, k[1] as f64 / frames / 1048576.0))
        .collect();
    let all_binds: u64 = binds.iter().map(|k| k[0]).sum();
    let all_bytes: u64 = binds.iter().map(|k| k[1]).sum();
    let read_ms = ip[IP_READ_NS] as f64 / 1e6 / frames;
    let over = read_ms > read_budget_ms();
    let o = if over { OVER.fetch_add(1, Relaxed) + 1 } else { OVER.store(0, Relaxed); 0 };
    let l = LIVE.get();
    let text = format!(
        "wc in place (VICTORY_WC_INPLACE=1, round 28B), per frame: IN PLACE {:.0} MiB (the arena {:#x}+{:#x}, routed/mapped {:#x}); binds in place \
         {:.0} ({:.1} MiB bound, nothing copied or asked), by kind: [{}]; copies made in place since the line: title buffers \
         {}, windows {} ({:.1} MiB); fallbacks: ranges straddling the arena's edge {}; CPU READS OF IN-PLACE MEMORY {:.0} \
         bytes in {:.2} ms (goal ~0; budget {:.1} ms{}); title copies with a side in the arena: on the card {:.1}, on the CPU \
         {:.1} ({:.0} bytes); textures in the arena: refreshes {:.1}, passed over (no tell) {:.1}, read {:.1} ({:.0} bytes), \
         safety net {:.2} ({:.0} bytes, changes no tell named {}); tells: title {:.1}, kernel and ours {:.1}, the card's \
         {:.1}; directory pages in place {}; frame throttle: waits {} ({:.2} ms a frame), timed out {}",
        l.map_or(0, |l| l.bytes) as f64 / 1048576.0,
        l.map_or(0, |l| l.base),
        l.map_or(0, |l| l.bytes),
        l.map_or(0, |l| l.routed.max(l.mapped as usize)),
        all_binds as f64 / frames,
        all_bytes as f64 / frames / 1048576.0,
        kinds.join("; "),
        ip[IP_BUFFERS],
        ip[IP_WINDOWS],
        (ip[IP_BUFFER_BYTES] + ip[IP_WINDOW_BYTES]) as f64 / 1048576.0,
        ip[IP_STRADDLE],
        ip[IP_READ_BYTES] as f64 / frames,
        read_ms,
        read_budget_ms(),
        if o >= 3 { ", OVER IT 3 lines in a row: the safety net stops" } else if over { ", over it" } else { "" },
        ip[IP_COPY_CARD] as f64 / frames,
        ip[IP_COPY_CPU] as f64 / frames,
        ip[IP_COPY_CPU_BYTES] as f64 / frames,
        ip[IP_TEX_ASKED] as f64 / frames,
        ip[IP_TEX_SAME] as f64 / frames,
        ip[IP_TEX_READ] as f64 / frames,
        ip[IP_TEX_BYTES] as f64 / frames,
        ip[IP_TEX_NET] as f64 / frames,
        ip[IP_TEX_NET_BYTES] as f64 / frames,
        ip[IP_TEX_NET_FOUND],
        ip[IP_TELL_TITLE] as f64 / frames,
        ip[IP_TELL_OURS] as f64 / frames,
        ip[IP_TELL_GPU] as f64 / frames,
        ip[IP_DIRECTORY],
        ip[IP_WAITS],
        ip[IP_WAIT_NS] as f64 / 1e6 / frames,
        ip[IP_WAIT_LATE],
    );
    if o >= 3 {
        tracing::error!("{text}");
    } else {
        tracing::info!("{text}");
    }
    let fg: Vec<u64> = FG.iter().map(|x| x.swap(0, Relaxed)).collect();
    tracing::info!(
        "wc in place, flights (round 34, VICTORY_WC_INPLACE_FLIGHTS {}): flights declaring shader writes in the arena {:.1} a frame of {:.1}, \
         {:.1} ranges ({:.2} MiB) a frame joined into the flights' written ranges (our CPU steps and memory-value waits over them wait \
         for the card, as for any copy's pending writes); the frame throttle (title rewrites of frame-paced rings) above",
        if flights_guard() { "on" } else { "OFF: in-place shader writes not declared to the flights (round 28B)" },
        fg[1] as f64 / frames,
        fg[0] as f64 / frames,
        fg[2] as f64 / frames,
        fg[3] as f64 / frames / 1048576.0,
    );
    if tv[0] != 0 {
        tracing::info!("wc texture tells: {} looks, missed {}, over {}, both {}", tv[0], tv[1], tv[2], tv[3]);
    }
}

/// (Texture tells verify, copy path) Every 5 s.
fn line_tells_verify(frames: f64) {
    let tv: Vec<u64> = TV.iter().map(|x| x.swap(0, Relaxed)).collect();
    let ip: Vec<u64> = [IP_TELL_TITLE, IP_TELL_OURS, IP_TELL_GPU].iter().map(|&i| IP[i].swap(0, Relaxed)).collect();
    tracing::info!(
        "wc texture tells (VICTORY_WC_TEXTURE_TELLS=verify, round 28B), per frame: textures in the arena whose write watch \
         was asked {:.1}: the watch saw a change THE TELLS DID NOT NAME (a miss: 0 is the goal) {:.2}, the tells named one \
         the watch did not see (over) {:.2}, both {:.2}; tells: title {:.1}, kernel and ours {:.1}, the card's {:.1}",
        tv[0] as f64 / frames,
        tv[1] as f64 / frames,
        tv[2] as f64 / frames,
        tv[3] as f64 / frames,
        ip[0] as f64 / frames,
        ip[1] as f64 / frames,
        ip[2] as f64 / frames,
    );
}

// --- The routing, counted (verify) ---

/// Per refresh kind (`host::REFRESH_KINDS`, 10): binds, bytes; then the binds in place could not take:
/// root CBVs not 256-aligned (a per-draw fill), in the window, past the arena's end.
static BINDS: [[AtomicU64; 2]; 10] = [const { [const { AtomicU64::new(0) }; 2] }; 10];
static NOT_IN_PLACE: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// `host::REFRESH_KINDS` (diagnostics builds only there).
const KINDS: [&str; 10] = [
    "root views (CBV, SRV as descriptor)",
    "vertex buffers",
    "index buffers",
    "root UAVs",
    "root SRVs as one-view tables",
    "buffers picked from the heap",
    "indirect arguments and counts",
    "table buffer views",
    "title memory by address",
    "other",
];

/// (`HostList::defer_refresh`, a new refresh, verify) A draw binds `[address, address + len)` of a copy as `kind`.
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(crate) fn bound(copy: usize, address: usize, len: usize, kind: u8) {
    let m = mode();
    if m == 0 || m == 1 && !live() {
        return;
    }
    let (a, b) = crate::wcread::span();
    if address < a || address >= b {
        return;
    }
    let k = usize::from(kind).min(9);
    // (Round 28B, `=1`) Binds in place: counted, nothing else.
    if m == 1 {
        BINDS[k][0].fetch_add(1, Relaxed);
        BINDS[k][1].fetch_add(len as u64, Relaxed);
        return;
    }
    {
        let mut m = BOUND.lock().unwrap_or_else(|e| e.into_inner());
        if m.len() >= 1 << 18 {
            m.clear();
        }
        m.insert((copy, address, len), kind);
    }
    BINDS[k][0].fetch_add(1, Relaxed);
    BINDS[k][1].fetch_add(len as u64, Relaxed);
    let (w0, w1) = crate::wcread::window_span();
    if address.saturating_add(len) > b {
        NOT_IN_PLACE[2].fetch_add(1, Relaxed);
    } else if address < w1 && w0 < address + len {
        NOT_IN_PLACE[1].fetch_add(1, Relaxed);
    } else if k == 0 && (address - a) % 256 != 0 {
        NOT_IN_PLACE[0].fetch_add(1, Relaxed);
    }
}

/// What bound each refresh queued (copy, address, bytes) to its kind, for the compare's classes.
static BOUND: std::sync::LazyLock<Mutex<HashMap<(usize, usize, usize), u8>>> = std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// CPU fills of constants from the arena (per-draw snapshots into upload memory): fills, bytes, and those whose
/// source is 256-aligned in the arena (a CBV could name the in-place buffer there).
static FILLS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// (`HostList::defer_fill`, `defer_constants`, verify) `len` bytes of title memory at `src` go into upload memory by a
/// CPU copy at submission.
pub(crate) fn filled(src: usize, len: usize) {
    if mode() != 2 {
        return;
    }
    let (a, b) = crate::wcread::span();
    if src < a || src >= b {
        return;
    }
    FILLS[0].fetch_add(1, Relaxed);
    FILLS[1].fetch_add(len as u64, Relaxed);
    if (src - a) % 256 == 0 {
        FILLS[2].fetch_add(1, Relaxed);
    }
}

// --- (Round 28B) The draw-extent compare (verify) ---
//
// Round 27's compare took the ranges a submission binds (whole views); a draw reads only part of them. Here, beside
// it, what each draw can read where that is known from the draw itself: its indices (first index, count, format), the
// vertices those indices name (their least and greatest, read from the indices at submission, plus the base vertex,
// times each bound stream's stride; with the instances' range besides, as a stream may be per instance), a
// non-indexed draw's vertices (first, count) and instances, a table's constant buffer (its view's size), a root
// constant buffer (64 KiB or to its copy's end, as the layer binds it). Views a shader indexes as it likes (structured
// and raw buffers, typed buffers, UAVs) have no extent but the view: they stay in round 27's compare, apart.

/// What a draw reads, noted while its list is recorded.
#[derive(Clone)]
pub(crate) enum Extent {
    /// Title memory `[at, at + len)` read as `kind` ([`XKINDS`]).
    Range(u64, u64, u8),
    /// An indexed draw: index buffer (address, bytes, bytes an index), first index, count, base vertex, the bound
    /// vertex streams (address, bytes, stride), first instance, instances.
    Indexed { ib: (u64, u32, u32), first: u32, count: u32, base: i32, vbs: Vec<(u64, u32, u32)>, first_instance: u32, instances: u32 },
}

pub(crate) const X_INDEX: u8 = 0;
pub(crate) const X_VERTEX: u8 = 1;
pub(crate) const X_VERTEX_INDEXED: u8 = 2;
pub(crate) const X_TABLE_CBV: u8 = 3;
pub(crate) const X_ROOT_CBV: u8 = 4;
const XKINDS: [&str; 5] = ["indices", "vertices (draw counts)", "vertices (the indices' range)", "table constant buffers", "root constant buffers (64 KiB)"];

/// Whether draws note their extents (`VICTORY_WC_INPLACE=verify`, the arena known).
pub(crate) fn extents_on() -> bool {
    mode() == 2 && crate::wcread::span().1 != 0
}

/// Whether `[at, at + len)` touches the arena (verify's: the told arena).
pub(crate) fn in_arena_any(at: u64, len: u64) -> bool {
    let (a, b) = crate::wcread::span();
    b != 0 && (at as usize) < b && (at + len.max(1)) as usize > a
}

fn extent_budget() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_WC_INPLACE_EXTENT_KB").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1024) << 10)
}

struct XPending {
    number: u64,
    frame: u64,
    at: usize,
    len: usize,
    hash: u64,
    bytes: Vec<u8>,
    kind: u8,
}

static XPENDING: Mutex<VecDeque<XPending>> = Mutex::new(VecDeque::new());

#[derive(Default)]
struct XState {
    /// Since the line: ranges, bytes taken; indexed draws resolved, their indices read (bytes).
    taken: [u64; 4],
    /// By kind: compared, same, changed over live bytes, changed into zeros, shaders' (landed), gone.
    by_kind: [[u64; 6]; 5],
    over_budget: u64,
    samples: Vec<String>,
    ms: f64,
}

static XSTATE: Mutex<Option<XState>> = Mutex::new(None);

fn clip(at: u64, len: u64) -> Option<(usize, usize)> {
    let (a, b) = crate::wcread::span();
    let (from, to) = ((at as usize).max(a), (at.saturating_add(len) as usize).min(b));
    (from < to).then_some((from, to - from))
}

/// (Submit, verify) The extents a submission's draws read, hashed now (the copy path's moment), compared when the card
/// has run it.
pub(crate) fn extents_submitted(number: u64, extents: Vec<Extent>) {
    if extents.is_empty() || !extents_on() {
        return;
    }
    let began = std::time::Instant::now();
    let frame = crate::frame::current();
    let mut ranges: Vec<(usize, usize, u8)> = Vec::new();
    let (mut indexed, mut index_bytes) = (0u64, 0u64);
    let mut buf = Vec::new();
    for e in extents {
        match e {
            Extent::Range(at, len, kind) => {
                if let Some((a, n)) = clip(at, len) {
                    ranges.push((a, n, kind));
                }
            }
            Extent::Indexed { ib, first, count, base, vbs, first_instance, instances } => {
                let (ib_at, ib_size, isize) = ib;
                let isize = u64::from(isize.max(2));
                let from = u64::from(first) * isize;
                let len = (u64::from(count) * isize).min(u64::from(ib_size).saturating_sub(from)).min(4 << 20);
                if len == 0 {
                    continue;
                }
                if let Some((a, n)) = clip(ib_at + from, len) {
                    ranges.push((a, n, X_INDEX));
                }
                // The vertices the indices name.
                buf.resize(len as usize, 0);
                if !crate::host::read_into((ib_at + from) as *const u8, &mut buf[..len as usize]) {
                    continue;
                }
                indexed += 1;
                index_bytes += len;
                let (mut lo, mut hi) = (u64::MAX, 0u64);
                if isize == 2 {
                    for c in buf[..len as usize].chunks_exact(2) {
                        let i = u64::from(u16::from_le_bytes([c[0], c[1]]));
                        if i != 0xffff {
                            (lo, hi) = (lo.min(i), hi.max(i));
                        }
                    }
                } else {
                    for c in buf[..len as usize].chunks_exact(4) {
                        let i = u64::from(u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
                        if i != 0xffff_ffff {
                            (lo, hi) = (lo.min(i), hi.max(i));
                        }
                    }
                }
                if lo > hi {
                    continue;
                }
                let (lo, hi) = ((lo as i64 + i64::from(base)).max(0) as u64, (hi as i64 + i64::from(base)).max(0) as u64);
                for (at, size, stride) in vbs {
                    if !in_arena_any(at, u64::from(size)) {
                        continue;
                    }
                    let stride = u64::from(stride);
                    let size = u64::from(size);
                    let span = |a: u64, b: u64| (a.min(size), b.min(size));
                    let (a, b) = if stride == 0 { (0, size) } else { span(lo * stride, (hi + 1) * stride) };
                    if let Some((x, n)) = clip(at + a, b.saturating_sub(a)) {
                        ranges.push((x, n, X_VERTEX_INDEXED));
                    }
                    if stride != 0 {
                        let (a, b) = span(u64::from(first_instance) * stride, u64::from(first_instance + instances.max(1)) * stride);
                        if let Some((x, n)) = clip(at + a, b.saturating_sub(a)) {
                            ranges.push((x, n, X_VERTEX_INDEXED));
                        }
                    }
                }
            }
        }
    }
    ranges.sort_unstable();
    ranges.dedup_by(|x, y| x.0 == y.0 && x.1 == y.1);
    let mut guard = XSTATE.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(XState::default);
    st.taken[2] += indexed;
    st.taken[3] += index_bytes;
    let mut left = extent_budget();
    for (at, len, kind) in ranges {
        if len > left {
            st.over_budget += 1;
            continue;
        }
        let Some(hash) = title_hash(at, len, &mut buf) else { continue };
        left -= len;
        st.taken[0] += 1;
        st.taken[1] += len as u64;
        let mut pending = XPENDING.lock().unwrap_or_else(|e| e.into_inner());
        if pending.len() >= 1 << 17 {
            DROPPED.fetch_add(1, Relaxed);
            continue;
        }
        pending.push_back(XPending { number, frame, at, len, hash, bytes: buf[..len].to_vec(), kind });
    }
    st.ms += began.elapsed().as_secs_f64() * 1e3;
}

/// (`card_done`, verify) The extents of submissions up to `number`, hashed again.
fn extents_done(number: u64) {
    let began = std::time::Instant::now();
    let frame = crate::frame::current();
    let due: Vec<XPending> = {
        let mut pending = XPENDING.lock().unwrap_or_else(|e| e.into_inner());
        let n = pending.iter().take_while(|p| p.number <= number).count();
        pending.drain(..n).collect()
    };
    if due.is_empty() {
        return;
    }
    let mut buf = Vec::new();
    let mut by_kind = [[0u64; 6]; 5];
    let mut samples = Vec::new();
    for p in &due {
        let k = usize::from(p.kind).min(4);
        by_kind[k][0] += 1;
        let lag = frame.saturating_sub(p.frame);
        let Some(now) = title_hash(p.at, p.len, &mut buf) else {
            by_kind[k][5] += 1;
            continue;
        };
        if now == p.hash {
            by_kind[k][1] += 1;
            continue;
        }
        if crate::watch::landed_lately(p.at, p.len, lag + 2) {
            by_kind[k][4] += 1;
            continue;
        }
        let (old, new) = (&p.bytes[..], &buf[..p.len]);
        let first = old.iter().zip(new).position(|(a, b)| a != b).unwrap_or(0);
        let last = old.iter().zip(new).rposition(|(a, b)| a != b).unwrap_or(first);
        let into_zero = old[first..=last].iter().all(|&x| x == 0);
        by_kind[k][if into_zero { 3 } else { 2 }] += 1;
        if samples.len() < 4 && !into_zero {
            let extent = crate::shadow::in_buffer(p.at as u64, p.len as u64).unwrap_or((p.at as u64, p.len as u64));
            samples.push(format!(
                "{} {:#x}+{:#x} (buffer {:#x}+{:#x}): changed at +{:#x}..+{:#x} of the extent, {} bytes; {} frames later",
                XKINDS[k],
                p.at,
                p.len,
                extent.0,
                extent.1,
                first,
                last + 1,
                old.iter().zip(new).filter(|(a, b)| a != b).count(),
                lag
            ));
        }
    }
    let mut guard = XSTATE.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(XState::default);
    for k in 0..5 {
        for i in 0..6 {
            st.by_kind[k][i] += by_kind[k][i];
        }
    }
    for s in samples {
        if st.samples.len() < 6 {
            st.samples.push(s);
        }
    }
    st.ms += began.elapsed().as_secs_f64() * 1e3;
}

fn extents_line(frames: f64) {
    let st = std::mem::take(XSTATE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(XState::default));
    let live: u64 = st.by_kind.iter().map(|k| k[2]).sum();
    let kinds: Vec<String> = st
        .by_kind
        .iter()
        .enumerate()
        .filter(|(_, k)| k[0] != 0)
        .map(|(i, k)| {
            format!(
                "{} {:.1}: same {:.1}, OVER LIVE {:.2}, into zeros {:.2}, shaders' {:.2}, gone {:.2}",
                XKINDS[i],
                k[0] as f64 / frames,
                k[1] as f64 / frames,
                k[2] as f64 / frames,
                k[3] as f64 / frames,
                k[4] as f64 / frames,
                k[5] as f64 / frames
            )
        })
        .collect();
    tracing::info!(
        "wc in place DRAW-EXTENT verify (VICTORY_WC_INPLACE=verify, round 28B), per frame: extents taken {:.1} ({:.2} MiB;          indexed draws resolved {:.1}, their indices read {:.2} MiB), over the budget {:.1}; CHANGED AFTER SUBMIT OVER LIVE          BYTES {:.3} (the gate: 0) ({} in the 5 s); by kind: [{}]; {} waiting; {:.2} ms a frame; samples: [{}]",
        st.taken[0] as f64 / frames,
        st.taken[1] as f64 / frames / 1048576.0,
        st.taken[2] as f64 / frames,
        st.taken[3] as f64 / frames / 1048576.0,
        st.over_budget as f64 / frames,
        live as f64 / frames,
        live,
        kinds.join("; "),
        XPENDING.lock().unwrap_or_else(|e| e.into_inner()).len(),
        st.ms / frames,
        st.samples.join(" | "),
    );
}

// --- The compare (verify) ---

fn budget() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("VICTORY_WC_INPLACE_VERIFY_KB").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(512) << 10
    })
}

const RANGE_MOST: usize = 64 << 10;

struct Pending {
    number: u64,
    frame: u64,
    at: usize,
    len: usize,
    hash: u64,
    /// The title's bytes at submit (to say where they changed).
    bytes: Vec<u8>,
    /// What bound it (`KINDS`).
    kind: u8,
    /// The copy may be written by shaders (its landings change title memory).
    gpu: bool,
    shadow: std::sync::Weak<crate::shadow::Shadow>,
}

/// Ranges taken at submit, in submission order, until the card has run them.
static PENDING: Mutex<VecDeque<Pending>> = Mutex::new(VecDeque::new());

#[derive(Default)]
struct State {
    /// Rotating offset into long ranges, and the rotating first range of a submission.
    turn: usize,
    rot: usize,
    /// Since the line: ranges and bytes taken at submit; then by outcome at the card's end: same, the hazard,
    /// shaders' ranges, gone (the copy let go of / unreadable).
    taken: [u64; 2],
    outcome: [u64; 5],
    /// The live-byte rewrites by what bound the range.
    by_kind: [u64; 10],
    /// At submit: the copy's CPU side already different from the title's bytes; all zero; over the budget.
    at_submit: [u64; 3],
    /// Frames from submit to the card's end: sum, most, count.
    lag: [u64; 3],
    /// Samples of the hazard: address, bytes, frames between, the buffer.
    samples: Vec<String>,
    /// Hazards by buffer (start, len) and pages.
    by_buffer: HashMap<(u64, u64), u64>,
    ms: f64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// Ranges lost to a full queue (the card far behind).
static DROPPED: AtomicU64 = AtomicU64::new(0);

fn digest(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ bytes.len() as u64;
    let mut chunks = bytes.chunks_exact(8);
    for c in &mut chunks {
        h = (h ^ u64::from_le_bytes(c.try_into().unwrap())).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(29);
    }
    for &b in chunks.remainder() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn title_hash(at: usize, len: usize, buf: &mut Vec<u8>) -> Option<u64> {
    buf.resize(len, 0);
    crate::host::read_into(at as *const u8, &mut buf[..len]).then(|| digest(&buf[..len]))
}

/// (`Host` submit, after the submission's refreshes, before its lists go to the card; verify) What it binds in
/// the arena, sampled: the title's bytes hashed, and the copy's CPU side against them.
pub(crate) fn submission(number: u64, refreshes: &[(Arc<crate::shadow::Shadow>, usize, usize)]) {
    if mode() != 2 {
        return;
    }
    let (a, b) = crate::wcread::span();
    if b == 0 {
        return;
    }
    let began = std::time::Instant::now();
    let frame = crate::frame::current();
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(State::default);
    let mut left = budget();
    let mut buf = Vec::new();
    // From a rotating first range on, so that the budget does not always take the first lists' ranges.
    let first = if refreshes.is_empty() { 0 } else { st.rot % refreshes.len() };
    st.rot = st.rot.wrapping_add(7919);
    for (shadow, address, len) in refreshes.iter().cycle().skip(first).take(refreshes.len()) {
        let (s, n) = shadow.span();
        let (from, to) = ((*address).max(s as usize).max(a), (*address + *len).min((s + n) as usize).min(b));
        if from >= to {
            continue;
        }
        if left == 0 {
            st.at_submit[2] += 1;
            continue;
        }
        // At most 256 KiB of a range, at a rotating offset; within the budget.
        let mut n = (to - from).min(RANGE_MOST).min(left);
        let mut at = from;
        if to - from > n {
            st.turn = st.turn.wrapping_add(0x1_3000);
            at = from + (st.turn % (to - from - n + 1)) / 64 * 64;
            n = n.min(to - at);
        }
        let Some(hash) = title_hash(at, n, &mut buf) else { continue };
        left -= n;
        st.taken[0] += 1;
        st.taken[1] += n as u64;
        if buf[..n].iter().all(|&x| x == 0) {
            st.at_submit[1] += 1;
        }
        if shadow.held_digest(at, n, digest).is_some_and(|h| h != hash) {
            st.at_submit[0] += 1;
        }
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        if pending.len() >= 1 << 16 {
            DROPPED.fetch_add(1, Relaxed);
            continue;
        }
        let kind = BOUND.lock().unwrap_or_else(|e| e.into_inner()).remove(&(Arc::as_ptr(shadow) as usize, *address, *len)).unwrap_or(9);
        pending.push_back(Pending { number, frame, at, len: n, hash, bytes: buf[..n].to_vec(), kind, gpu: shadow.written(), shadow: Arc::downgrade(shadow) });
    }
    st.ms += began.elapsed().as_secs_f64() * 1e3;
}

/// (The landing of flights, a settle, a submission waited for; verify) The card has run every submission up to
/// `number`, and the title has not been told of them yet: their ranges hashed again.
pub(crate) fn card_done(number: u64) {
    // (Round 28B) The frame throttle's mark, and the card's writes into the arena told.
    DONE.fetch_max(number, Relaxed);
    if tells_mode() != 0 {
        gpu_writes_landed(number);
    }
    if mode() != 2 {
        return;
    }
    // (Round 28B) The draw-extent compare.
    extents_done(number);
    let began = std::time::Instant::now();
    let frame = crate::frame::current();
    let due: Vec<Pending> = {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        let n = pending.iter().take_while(|p| p.number <= number).count();
        pending.drain(..n).collect()
    };
    if due.is_empty() {
        return;
    }
    let mut buf = Vec::new();
    let mut outcome = [0u64; 5];
    let mut by_kind = [0u64; 10];
    let (mut lag_sum, mut lag_most) = (0u64, 0u64);
    let mut samples = Vec::new();
    let mut by_buffer: HashMap<(u64, u64), u64> = HashMap::new();
    for p in &due {
        let lag = frame.saturating_sub(p.frame);
        lag_sum += lag;
        lag_most = lag_most.max(lag);
        if p.shadow.upgrade().is_none() {
            outcome[3] += 1;
            continue;
        }
        let Some(now) = title_hash(p.at, p.len, &mut buf) else {
            outcome[3] += 1;
            continue;
        };
        if now == p.hash {
            outcome[0] += 1;
        } else if p.gpu || crate::watch::landed_lately(p.at, p.len, lag + 2) {
            outcome[2] += 1;
        } else {
            // Where they changed, and whether what changed was zero at submit (memory the title had not filled yet:
            // no draw of the copy path read anything else there either).
            let (old, new) = (&p.bytes[..], &buf[..p.len]);
            let first = old.iter().zip(new).position(|(a, b)| a != b).unwrap_or(0);
            let last = old.iter().zip(new).rposition(|(a, b)| a != b).unwrap_or(first);
            let differing = old.iter().zip(new).filter(|(a, b)| a != b).count();
            let into_zero = old[first..=last].iter().all(|&x| x == 0);
            outcome[if into_zero { 4 } else { 1 }] += 1;
            if !into_zero {
                by_kind[usize::from(p.kind).min(9)] += 1;
            }
            let extent = crate::shadow::in_buffer(p.at as u64, p.len as u64).unwrap_or((p.at as u64, p.len as u64));
            if !into_zero {
                *by_buffer.entry(extent).or_default() += 1;
            }
            if samples.len() < 4 {
                samples.push(format!(
                    "{} {} {:#x}+{:#x} (arena +{:#x}, buffer {:#x}+{:#x}: changed at buffer offsets {:#x}..{:#x}, {differing} bytes; submission {} done {lag} frames later)",
                    if into_zero { "into zeros" } else { "OVER LIVE BYTES" },
                    KINDS[usize::from(p.kind).min(9)],
                    p.at,
                    p.len,
                    p.at - crate::wcread::span().0,
                    extent.0,
                    extent.1,
                    p.at as u64 + first as u64 - extent.0,
                    p.at as u64 + last as u64 + 1 - extent.0,
                    p.number
                ));
            }
        }
    }
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(State::default);
    for i in 0..5 {
        st.outcome[i] += outcome[i];
    }
    for i in 0..10 {
        st.by_kind[i] += by_kind[i];
    }
    st.lag[0] += lag_sum;
    st.lag[1] = st.lag[1].max(lag_most);
    st.lag[2] += due.len() as u64;
    for s in samples {
        if st.samples.len() < 6 {
            st.samples.push(s);
        }
    }
    for (k, v) in by_buffer {
        *st.by_buffer.entry(k).or_default() += v;
    }
    st.ms += began.elapsed().as_secs_f64() * 1e3;
}

/// Every 5 s, with the host's other lines.
pub(crate) fn line(frames: f64) {
    if mode() == 1 && live() {
        line_live(frames.max(1.0));
        return;
    }
    if tells_mode() == 2 {
        line_tells_verify(frames.max(1.0));
    }
    if mode() != 2 {
        return;
    }
    let frames = frames.max(1.0);
    extents_line(frames);
    let (a, b) = crate::wcread::span();
    let binds: Vec<[u64; 2]> = BINDS.iter().map(|k| [k[0].swap(0, Relaxed), k[1].swap(0, Relaxed)]).collect();
    let all: u64 = binds.iter().map(|k| k[0]).sum();
    let bytes: u64 = binds.iter().map(|k| k[1]).sum();
    let not: Vec<u64> = NOT_IN_PLACE.iter().map(|x| x.swap(0, Relaxed)).collect();
    let kinds: Vec<String> = binds
        .iter()
        .enumerate()
        .filter(|(_, k)| k[0] != 0)
        .map(|(i, k)| format!("{} {:.0} ({:.1} MiB)", KINDS[i], k[0] as f64 / frames, k[1] as f64 / frames / 1048576.0))
        .collect();
    // The counters since the last line (the rotating offset goes on).
    let st = {
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let st = guard.get_or_insert_with(State::default);
        let (turn, rot) = (st.turn, st.rot);
        let taken = std::mem::take(st);
        (st.turn, st.rot) = (turn, rot);
        taken
    };
    let mut buffers: Vec<((u64, u64), u64)> = st.by_buffer.into_iter().collect();
    buffers.sort_by(|x, y| y.1.cmp(&x.1));
    let buffers: Vec<String> = buffers.iter().take(6).map(|((s, n), c)| format!("{s:#x}+{n:#x} (arena +{:#x}) {c}", (*s as usize).saturating_sub(a))).collect();
    let pending = PENDING.lock().unwrap_or_else(|e| e.into_inner()).len();
    tracing::info!(
        "wc in place (VICTORY_WC_INPLACE=verify, round 27), per frame: in place 0 MiB (verify: the arena {:.0} MiB stays \
         ordinary memory, the copy path draws); binds of the arena that would resolve in place (the arena's card buffer, \
         offset from its base) {:.0} of {:.0} ({:.1} MiB bound, refreshes and askings in place would not make), by kind: [{}]; \
         not in place: root CBVs not 256-aligned (a per-draw fill reading card memory on the CPU) {:.1}, in the shared \
         section window {:.1}, past the arena's end {:.1}; constants filled by the CPU from the arena (per-draw \
         snapshots: in place a CPU read of card memory, or a card copy) {:.1} ({:.2} MiB), of them 256-aligned (a CBV \
         could name the in-place buffer) {:.1}; COMPARE (title bytes after the refreshes against the same \
         when the card has run the submission, before the title is told): {:.1} ranges / {:.2} MiB a frame taken; same \
         {:.1}, WRITTEN AFTER SUBMIT OVER LIVE BYTES (the reuse hazard: 0 is the goal) {:.2}, written after submit into \
         bytes that were zero at submit (filled ahead) {:.2}, ranges shaders may write {:.1}, gone or \
         unreadable {:.1}; at submit: the copy already different (the told path's) {:.2}, all zero {:.1}, over the budget \
         {:.1}; frames from submit to the card's end mean {:.2} most {}; {} waiting, {} dropped; {:.2} ms a frame; hazards by \
         buffer: [{}]; by what bound them: [{}]; samples: [{}]",
        b.saturating_sub(a) as f64 / 1048576.0,
        (all - not.iter().sum::<u64>()) as f64 / frames,
        all as f64 / frames,
        bytes as f64 / frames / 1048576.0,
        kinds.join("; "),
        not[0] as f64 / frames,
        not[1] as f64 / frames,
        not[2] as f64 / frames,
        FILLS[0].swap(0, Relaxed) as f64 / frames,
        FILLS[1].swap(0, Relaxed) as f64 / frames / 1048576.0,
        FILLS[2].swap(0, Relaxed) as f64 / frames,
        st.taken[0] as f64 / frames,
        st.taken[1] as f64 / frames / 1048576.0,
        st.outcome[0] as f64 / frames,
        st.outcome[1] as f64 / frames,
        st.outcome[4] as f64 / frames,
        st.outcome[2] as f64 / frames,
        st.outcome[3] as f64 / frames,
        st.at_submit[0] as f64 / frames,
        st.at_submit[1] as f64 / frames,
        st.at_submit[2] as f64 / frames,
        st.lag[0] as f64 / st.lag[2].max(1) as f64,
        st.lag[1],
        pending,
        DROPPED.swap(0, Relaxed),
        st.ms / frames,
        buffers.join(", "),
        st.by_kind.iter().enumerate().filter(|&(_, &n)| n != 0).map(|(i, n)| format!("{} {n}", KINDS[i])).collect::<Vec<_>>().join("; "),
        st.samples.join(" | "),
    );
}
