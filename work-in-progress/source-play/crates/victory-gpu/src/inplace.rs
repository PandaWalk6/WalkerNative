//! Title memory as the card's own memory: a host heap opened on memory
//! the title already has, and a buffer placed in it, so that shaders read
//! and write the title's bytes themselves and no host copy stands between
//! (the console's one memory). This file holds the two openings Direct3D
//! has, a probe that says what this PC's driver makes of them
//! (`VICTORY_INPLACE_PROBE`), and a census of which title memory could be
//! opened.
//!
//! What the Direct3D runtime and the kernel answer, measured on this PC
//! with the software adapter (the rules are theirs, not the adapter's;
//! what the card's driver adds is what the probe is for):
//!
//! - `OpenExistingHeapFromAddress` takes the base address of a whole
//!   `VirtualAlloc` allocation and nothing inside it; every page must be
//!   committed and have one protection. Opening locks every page into the
//!   PC's memory at once (256 MiB never touched: 70 ms and 256 MB of
//!   working set).
//! - `OpenExistingHeapFromAddress1` (`ID3D12Device13`) takes any committed
//!   part of an allocation, with the same rule for its pages; parts may
//!   overlap, and the whole may be opened beside them. It also takes a
//!   committed view of a section.
//! - `OpenExistingHeapFromFileMapping` takes a section made with
//!   `SEC_COMMIT` and refuses one made with `SEC_RESERVE` (how `xmem`
//!   makes the title's page pool today). The heap is the section, not a
//!   view of it: views may be unmapped, mapped elsewhere or made
//!   read-only, and the section's handle closed, with the heap alive.
//!   Opening it locks nothing (256 MiB: 0.2 ms, no working set).
//! - The heap is a custom heap in the PC's memory (write-back pages, pool
//!   L0), shared and cross-adapter shared, 64 KiB aligned. A buffer in it
//!   must have `ALLOW_CROSS_ADAPTER`; unordered access beside it is taken.
//!   A texture must be row-major with one level. Tile mappings into such
//!   a heap are refused and REMOVE THE DEVICE: never call them.
//! - While a heap opened from an address stands, the title cannot
//!   decommit, release or protect the pages in it (`VirtualFree` and
//!   `VirtualProtect` fail with error 87), nor unmap a view in it. Pages
//!   outside the opened part are free to change.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(any(test, feature = "diagnostics"))]
mod shared_buffer;
#[cfg(feature = "diagnostics")]
pub(crate) use shared_buffer::{card as shared_vram_card, needs_split as shared_vram_needs_split, split as split_shared_vram};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{Interface, s};
use windows_sys::Win32::System::Memory as mem;

/// The unit heaps and placed buffers are cut on, and the console's page.
const K64: usize = 64 << 10;
/// The host's write watching (not in windows-sys' memory module).
const MEM_WRITE_WATCH: u32 = 0x20_0000;

/// `VICTORY_INPLACE_PROBE`: 0 (unset) nothing; 1 the probe on memory of
/// its own at the first sweep, and the census 30 and 150 seconds later;
/// 2 also opens one part of the title's own memory for a moment at the
/// first census.
pub(crate) fn probe_level() -> u8 {
    static LEVEL: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *LEVEL.get_or_init(|| std::env::var("VICTORY_INPLACE_PROBE").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
}

/// `VICTORY_SECTION_CENSUS=1` logs the title's page layout without running
/// the probes that open memory or submit GPU work.
fn census_only() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_SECTION_CENSUS").as_deref() == Ok("1"))
}

/// With diagnostics, `VICTORY_GRAPHICS_SECTION_PROBE=1` reads the shared
/// backing from a separate GPU queue at the second census.
fn graphics_section_probe_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(feature = "diagnostics") && *ON.get_or_init(|| std::env::var("VICTORY_GRAPHICS_SECTION_PROBE").as_deref() == Ok("1"))
}

/// Opt-in binding for the dedicated graphics allocation verified by the probe.
pub(crate) fn graphics_section_bind() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(feature = "diagnostics") && *ON.get_or_init(|| std::env::var("VICTORY_GRAPHICS_SECTION_BIND").as_deref() == Ok("1"))
}

pub(crate) const GRAPHICS_BYTES: u64 = 174 << 20;

static GRAPHICS_BINDING: std::sync::OnceLock<(u64, usize)> = std::sync::OnceLock::new();
static GRAPHICS_INVALID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn graphics_section_target(start: u64, len: u64) -> bool {
    len == GRAPHICS_BYTES && start != 0 && start <= (1 << 32) - len && start.is_multiple_of(K64 as u64)
}

/// The experimental binding is static for the life of the title. Existing
/// descriptors keep the imported buffer even if the guest changes its VA.
pub(crate) fn graphics_binding_invalid() -> bool {
    GRAPHICS_INVALID.load(Ordering::Acquire)
}

pub(crate) fn graphics_binding_overlaps(at: u64, len: u64) -> bool {
    GRAPHICS_BINDING.get().is_some_and(|&(start, _)| len != 0 && at < start + GRAPHICS_BYTES && start < at.saturating_add(len))
}

pub(crate) fn graphics_binding_changed(reason: &'static str, at: u64, len: u64) {
    if !GRAPHICS_INVALID.swap(true, Ordering::AcqRel) {
        tracing::error!(reason, at = format_args!("{at:#x}"), len, "graphics section no longer safe for direct bindings");
    }
}

/// `VICTORY_INPLACE`: 0 (unset) off. 1: a window of title memory outside
/// buffers that lies in private memory committed whole is not copied: a
/// part of the title's allocation is opened as a host heap and the window
/// is a buffer placed over it ([`place_for`]). 2: title buffers too,
/// except the big ones in the card's memory.
///
/// What stage 1 covers is private memory (`XMemVirtualAlloc`'s). View
/// memory (the page pool) is turned down here: its section is made
/// reserved, which the host refuses, and what a view shows changes when
/// the title maps pages.
///
/// What it assumes, for 2: nothing reads title memory that a submission
/// not yet run writes through such a buffer. With every submission waited
/// for (the default) that holds; with `VICTORY_LATE_WAIT` it does not,
/// since the flights' rules know shader writes only by the ranges copies
/// declare. Do not combine 2 with late wait.
///
/// shortcut: while a window is in place the title cannot decommit, free
/// or protect its pages (the call fails with error 87; the probe shows
/// it). The title's heaps are allocated once and kept, and nothing of the
/// kind was seen; [`title_memory_freeing`] is there for the runtime to
/// call before such a call once it takes them over.
pub(crate) fn level() -> u8 {
    static LEVEL: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *LEVEL.get_or_init(|| std::env::var("VICTORY_INPLACE").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
}

/// The most title memory in place at once, in bytes
/// (`VICTORY_INPLACE_MB`, 4096): opening locks the pages into the PC's
/// memory, also those the title never touched.
fn most() -> u64 {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| std::env::var("VICTORY_INPLACE_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(4096) << 20)
}

/// In place now: windows and their bytes, title buffers and their bytes;
/// then, since the start: asks turned down because the memory is a view
/// or not private memory committed whole, because the host refused,
/// because of [`most`]; and what was let go because its memory changed.
static STATS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

/// A buffer placed over title memory, and its heap.
pub(crate) struct Placed {
    pub(crate) buffer: ID3D12Resource,
    pub(crate) heap: ID3D12Heap,
    /// The host GPU address of the title memory's first byte.
    pub(crate) gpu: u64,
    /// Bytes from the buffer's first byte to the title memory's first.
    pub(crate) bias: u64,
}

/// Opens the 64 KiB pages that hold title memory `[start, start + len)`
/// as a heap of their own and places one buffer over all of them. `Err`
/// with nothing if the memory is not private memory committed whole
/// (nothing was asked of the host), with the host's error if it refused.
pub(crate) fn place_part(device: &ID3D12Device, start: u64, len: u64) -> Result<Placed, Option<windows::core::Error>> {
    let at = start & !(K64 as u64 - 1);
    let bytes = (start + len.max(1)).next_multiple_of(K64 as u64) - at;
    if !private_whole(at as usize, bytes as usize) {
        return Err(None);
    }
    let heap = open(device, From::Part(at as usize, bytes as usize)).map_err(Some)?;
    let buffer = place(device, &heap, 0, bytes).map_err(Some)?;
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() } + (start - at);
    Ok(Placed { buffer, heap, gpu, bias: start - at })
}

/// Title memory `[start, start + len)` in place, for a window outside
/// buffers or a title buffer, if [`level`] asks for it and the memory can
/// be opened; `None` leaves the caller to make a copy, as before.
pub(crate) fn place_for(start: u64, len: u64, window: bool) -> Option<Placed> {
    if level() < if window { 1 } else { 2 } {
        return None;
    }
    // View memory: known from the runtime without asking Windows.
    if cover(start as usize, len as usize) != Cover::None {
        STATS[4].fetch_add(1, Ordering::Relaxed);
        return None;
    }
    if STATS[1].load(Ordering::Relaxed) + STATS[3].load(Ordering::Relaxed) + len > most() {
        STATS[6].fetch_add(1, Ordering::Relaxed);
        return None;
    }
    let host = crate::host::host()?;
    match place_part(&host.device, start, len) {
        Ok(placed) => {
            let at = if window { 0 } else { 2 };
            STATS[at].fetch_add(1, Ordering::Relaxed);
            STATS[at + 1].fetch_add(len, Ordering::Relaxed);
            Some(placed)
        }
        Err(None) => {
            STATS[4].fetch_add(1, Ordering::Relaxed);
            None
        }
        Err(Some(e)) => {
            if STATS[5].fetch_add(1, Ordering::Relaxed) < 8 {
                tracing::warn!(start = format_args!("{start:#x}"), len, error = %e, "title memory not opened in place: a copy instead");
            }
            None
        }
    }
}

/// Opens the verified section for a renderer binding. The caller holds a
/// mapping read guard until it publishes the binding in the shadow table.
/// (Every build: the pool pull, `crate::host::pull`, opens it.)
pub(crate) fn place_graphics_section(start: u64) -> Option<(Placed, usize)> {
    use std::os::windows::io::AsRawHandle;

    let (handle, _, section) = graphics_section_handle(start)?;
    let host = crate::host::host()?;
    let opened = || -> windows::core::Result<Placed> {
        let heap = open(&host.device, From::Section(handle.as_raw_handle() as usize))?;
        let buffer = place(&host.device, &heap, 0, GRAPHICS_BYTES)?;
        // SAFETY: a live buffer over the verified section extent.
        let gpu = unsafe { buffer.GetGPUVirtualAddress() };
        if gpu == 0 || !gpu.is_multiple_of(256) {
            return Err(windows::core::Error::empty());
        }
        Ok(Placed { buffer, heap, gpu, bias: 0 })
    };
    match opened() {
        Ok(placed) => Some((placed, section)),
        Err(error) => {
            tracing::warn!(start = format_args!("{start:#x}"), %error, "graphics section binding refused");
            None
        }
    }
}

#[cfg(feature = "diagnostics")]
pub(crate) fn graphics_section_bound(start: u64, section: usize) -> bool {
    if GRAPHICS_BINDING.set((start, section)).is_err() {
        return false;
    }
    STATS[2].fetch_add(1, Ordering::Relaxed);
    STATS[3].fetch_add(GRAPHICS_BYTES, Ordering::Relaxed);
    tracing::info!(start = format_args!("{start:#x}"), bytes = GRAPHICS_BYTES, "renderer bound graphics buffer directly to its title section");
    true
}

/// What [`place_for`] gave is gone.
/// (Round 28B, `crate::wcinplace::placed_for`) A window or title buffer placed in the in-place wc arena: counted as
/// [`place_for`]'s are, so that [`gone`] balances.
pub(crate) fn counted(window: bool, bytes: u64) {
    let at = if window { 0 } else { 2 };
    STATS[at].fetch_add(1, Ordering::Relaxed);
    STATS[at + 1].fetch_add(bytes, Ordering::Relaxed);
}

pub(crate) fn gone(window: bool, bytes: u64) {
    let at = if window { 0 } else { 2 };
    STATS[at].fetch_sub(1, Ordering::Relaxed);
    STATS[at + 1].fetch_sub(bytes, Ordering::Relaxed);
}

/// Title memory `[at, at + len)` is about to show something else, or the
/// title is about to decommit, free or protect it: what is in place there
/// is let go (the tables forget it; its heap goes when the last list and
/// slot that hold it do). Called for memory the runtime maps anew; for
/// the runtime to call before the title's own `VirtualFree` once it takes
/// that call over.
pub fn title_memory_freeing(at: usize, len: usize) {
    if STATS[0].load(Ordering::Relaxed) + STATS[2].load(Ordering::Relaxed) == 0 {
        return;
    }
    let gone = crate::shadow::in_place_let_go(at as u64, len as u64);
    STATS[7].fetch_add(gone, Ordering::Relaxed);
}

/// The line of what is in place, every ten seconds while [`level`] is on.
fn say() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = crate::host::now_ms();
    let last = LAST.load(Ordering::Relaxed);
    if now < last + 10_000 || LAST.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    let s: Vec<u64> = STATS.iter().map(|s| s.load(Ordering::Relaxed)).collect();
    tracing::info!(
        "title memory in place: {} windows {} MB, {} title buffers {} MB (no copy, no refresh, no copy-back); turned down: {} view memory or not private memory committed whole, \
         {} refused by the host, {} over VICTORY_INPLACE_MB; {} let go because their memory changed",
        s[0],
        s[1] >> 20,
        s[2],
        s[3] >> 20,
        s[4],
        s[5],
        s[6],
        s[7]
    );
}

/// What a heap is opened on.
pub(crate) enum From {
    /// A whole `VirtualAlloc` allocation, by its base address.
    Region(usize),
    /// A committed part of one: address and bytes.
    Part(usize, usize),
    /// A section made with `SEC_COMMIT`, by its handle.
    Section(usize),
}

/// Opens a heap on memory the process has.
pub(crate) fn open(device: &ID3D12Device, from: From) -> windows::core::Result<ID3D12Heap> {
    // SAFETY: the calls take an address or a handle and check both
    // themselves; a refusal is an error code.
    unsafe {
        match from {
            From::Region(at) => device.cast::<ID3D12Device3>()?.OpenExistingHeapFromAddress(at as *const c_void),
            From::Part(at, bytes) => device.cast::<ID3D12Device13>()?.OpenExistingHeapFromAddress1(at as *const c_void, bytes),
            From::Section(handle) => device.cast::<ID3D12Device3>()?.OpenExistingHeapFromFileMapping(HANDLE(handle as *mut c_void)),
        }
    }
}

fn buffer_desc(size: u64, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    }
}

/// A buffer of `size` bytes at `offset` (a multiple of 64 KiB) of an
/// opened heap, which shaders may read and write, in the common state.
pub(crate) fn place(device: &ID3D12Device, heap: &ID3D12Heap, offset: u64, size: u64) -> windows::core::Result<ID3D12Resource> {
    let mut placed: Option<ID3D12Resource> = None;
    // The heap is cross-adapter shared, so the buffer must say so too.
    let flags = D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
    // SAFETY: plain creation in a live heap.
    unsafe { device.CreatePlacedResource(heap, offset, &buffer_desc(size, flags), D3D12_RESOURCE_STATE_COMMON, None, &mut placed)? };
    placed.ok_or_else(windows::core::Error::empty)
}

// The title's views of its physical pages, as the runtime maps them: the
// census needs them to say which view memory is one run of a section (one
// placed buffer could show it) and which is scattered pages.

struct Views {
    /// By address: bytes, the section's handle, the offset in it.
    views: BTreeMap<usize, (usize, usize, u64)>,
    /// By section and byte offset of a 64 KiB page: the address of that
    /// page in every view that shows it. A write through one view of a
    /// page is a write of the bytes every other view shows
    /// (`crate::watch` guards them all).
    pages: BTreeMap<(usize, u64), Vec<usize>>,
    /// Of those, how many are shown more than once.
    pages_twice: usize,
    /// Sections by handle: bytes, and whether made committed.
    sections: Vec<(usize, u64, bool)>,
    /// Only the HLE allocator can tag its shared window. The original title
    /// address and offset in the arena distinguish it from other sections.
    wc_windows: BTreeMap<usize, ArenaWindow>,
    /// Our own view of a whole section, by its handle (0: the host gave
    /// none), made when first asked for ([`beside`]) and kept.
    whole: Vec<(usize, usize)>,
}

/// Read by many threads at once (write faults, landings), changed when the
/// runtime maps or unmaps.
static VIEWS: std::sync::RwLock<Views> = std::sync::RwLock::new(Views {
    views: BTreeMap::new(),
    pages: BTreeMap::new(),
    pages_twice: 0,
    sections: Vec::new(),
    wc_windows: BTreeMap::new(),
    whole: Vec::new(),
});

struct ArenaWindow {
    start: usize,
    arena_offset: usize,
    bytes: usize,
    generation: u64,
}

fn views() -> std::sync::RwLockReadGuard<'static, Views> {
    VIEWS.read().unwrap_or_else(|e| e.into_inner())
}

fn views_mut() -> std::sync::RwLockWriteGuard<'static, Views> {
    VIEWS.write().unwrap_or_else(|e| e.into_inner())
}

/// The runtime made a section of `bytes` for physical pages; `committed`
/// if with `SEC_COMMIT` (only such a section can be opened as a heap).
pub fn title_memory_section(section: usize, bytes: u64, committed: bool) {
    register_section(&mut views_mut(), section, bytes, committed);
}

/// Register the original shared section of a committed write-combined arena.
pub fn title_memory_wc_section(section: usize, start: usize, arena_offset: usize, bytes: usize) {
    // (Round 27, `VICTORY_WC_READ_CENSUS`) The window is left out of the census's sampling.
    crate::wcread::window(start, bytes);
    let mut v = views_mut();
    register_section(&mut v, section, bytes as u64, true);
    // (Submit work) In release builds too: `VICTORY_DEMAND_READBACK`'s `wc+` windows are found by it.
    {
        static GENERATION: AtomicU64 = AtomicU64::new(0);
        let generation = GENERATION.fetch_add(1, Ordering::Relaxed);
        v.wc_windows.insert(section, ArenaWindow { start, arena_offset, bytes, generation });
    }
}

fn register_section(v: &mut Views, section: usize, bytes: u64, committed: bool) {
    v.sections.retain(|s| s.0 != section);
    // A handle's number given out again: the view was of the section that
    // had it before (it stays mapped: someone may be writing through it).
    v.whole.retain(|w| w.0 != section);
    v.wc_windows.remove(&section);
    v.sections.push((section, bytes, committed));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WcDemandWindow {
    pub(crate) arena_base: usize,
    pub(crate) section: usize,
    pub(crate) section_offset: u64,
    generation: u64,
}

/// Finds the original tagged view. A whole-buffer request must match the
/// tag exactly. An explicit slice can select pages inside that view.
pub(crate) fn wc_demand_window(arena_offset: usize, bytes: usize, part: Option<(usize, usize)>) -> Option<WcDemandWindow> {
    let buffer_end = arena_offset.checked_add(bytes)?;
    let (start, len) = part.unwrap_or((arena_offset, bytes));
    let end = start.checked_add(len)?;
    if len == 0 || !start.is_multiple_of(K64) || !len.is_multiple_of(K64) || start < arena_offset || end > buffer_end {
        return None;
    }
    let v = views();
    let mut matches = v.wc_windows.iter().filter(|(_, w)| {
        if part.is_some() {
            w.arena_offset < end && start < w.arena_offset.saturating_add(w.bytes)
        } else {
            (w.arena_offset, w.bytes) == (arena_offset, bytes)
        }
    });
    let (&section, window) = matches.next()?;
    let offset = start.checked_sub(window.arena_offset)?;
    let section_end = offset.checked_add(len)?;
    if matches.next().is_some()
        || section_end > window.bytes
        || v.views.get(&window.start) != Some(&(window.bytes, section, 0))
    {
        return None;
    }
    if part.is_some() {
        let view_end = window.start.checked_add(window.bytes)?;
        let previous_overlaps = v.views.range(..window.start)
            .any(|(&at, &(len, ..))| len > window.start - at);
        if previous_overlaps || v.views.range(window.start + 1..view_end).next().is_some() {
            return None;
        }
        for offset in (offset..section_end).step_by(K64) {
            let at = window.start.checked_add(offset)?;
            if v.pages.get(&(section, offset as u64))?.as_slice() != [at] {
                return None;
            }
        }
    }
    Some(WcDemandWindow {
        arena_base: window.start.checked_sub(window.arena_offset)?,
        section,
        section_offset: offset as u64,
        generation: window.generation,
    })
}

/// The runtime lets go of a section, and of its handle: no view the title
/// sees is of it any more, and [`beside`]'s view goes.
pub fn title_memory_section_gone(section: usize) {
    crate::host::demand::resolve_section(section, 0, usize::MAX, "physical section released");
    let whole = {
        let mut v = views_mut();
        #[cfg(feature = "diagnostics")]
        shared_buffer::before_release(section);
        v.sections.retain(|s| s.0 != section);
        v.wc_windows.remove(&section);
        let at = v.whole.iter().position(|w| w.0 == section);
        at.map(|i| v.whole.swap_remove(i).1)
    };
    if let Some(base) = whole.filter(|&base| base != 0) {
        // SAFETY: a view of ours. Who writes through it found the section
        // in a view the title saw and holds off its unmapping
        // (`crate::watch::title_memory_reading`), which came before this.
        unsafe { mem::UnmapViewOfFile(mem::MEMORY_MAPPED_VIEW_ADDRESS { Value: base as *mut c_void }) };
    }
}

/// The runtime mapped `[at, at + len)` as a view of `section` from
/// `offset` on. Call after [`crate::title_memory_remapped`] of the range.
pub fn title_memory_view(at: usize, len: usize, section: usize, offset: u64) {
    crate::host::demand::resolve_section(section, offset, len, "new physical view");
    let _notes = crate::watch::NotesTimed::new();
    let _timed = crate::framelog::Timed::new(crate::framelog::T::RemapNotesNs);
    {
        let mut v = views_mut();
        #[cfg(feature = "diagnostics")]
        if v.views.get(&at) != Some(&(len, section, offset)) {
            shared_buffer::before_remap(at, len);
        }
        if let Some(&(start, original)) = GRAPHICS_BINDING.get()
            && ((section == original && len != 0 && offset < GRAPHICS_BYTES && at as u64 != start.saturating_add(offset))
                || graphics_binding_overlaps(at as u64, len as u64))
        {
            graphics_binding_changed("new mapped view", at as u64, len as u64);
        }
        v.views.insert(at, (len, section, offset));
        // (Engineer T) Who shows which page changed.
        VIEWS_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Release);
        for k in 0..len.div_ceil(K64) {
            let shown = v.pages.entry((section, offset + (k * K64) as u64)).or_default();
            shown.push(at + k * K64);
            let twice = shown.len() == 2;
            // (coder K, `VICTORY_GPU_ONLY=1`) Every address of a page shown more than once.
            if shown.len() >= 2 {
                for &a in shown.iter() {
                    TWICE.set(a / K64);
                }
            }
            v.pages_twice += usize::from(twice);
        }
    }
    // This view is writable from now on: a guard over the same bytes at
    // another view must look at them again, and the pages are noted written
    // there (`crate::watch`).
    crate::watch::views_mapped(section, offset, len);
    // (Engineer R3, `VICTORY_SECTION_CARD`) Members' tiles follow the pages they show now.
    crate::sections::view_mapped(at, len, section, offset);
}

/// What `[at, at + len)` showed is gone ([`crate::title_memory_remapped`]):
/// the views that touch it are forgotten (the runtime tells again those it
/// maps anew).
pub(crate) fn views_gone(at: usize, len: usize) {
    let mut v = views_mut();
    #[cfg(feature = "diagnostics")]
    shared_buffer::before_remap(at, len);
    if graphics_binding_overlaps(at as u64, len as u64) {
        graphics_binding_changed("title view unmapped or replaced", at as u64, len as u64);
    }
    if v.views.is_empty() {
        return;
    }
    let end = at.saturating_add(len);
    let first = v.views.range(..=at).next_back().filter(|(base, view)| *base + view.0 > at).map(|(base, _)| *base);
    let gone: Vec<usize> = first.into_iter().chain(v.views.range(at.saturating_add(1)..end).map(|(base, _)| *base)).collect();
    for base in gone {
        let Some((bytes, section, offset)) = v.views.remove(&base) else {
            continue;
        };
        // (Engineer T) As above.
        VIEWS_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Release);
        #[cfg(feature = "diagnostics")]
        shared_buffer::before_remap(base, bytes);
        if v.wc_windows.get(&section).is_some_and(|window| window.start == base) {
            v.wc_windows.remove(&section);
        }
        for k in 0..bytes.div_ceil(K64) {
            let key = (section, offset + (k * K64) as u64);
            if let Some(pages) = v.pages.get_mut(&key) {
                let page = base + k * K64;
                let before = pages.len();
                pages.retain(|&shown| shown != page);
                let after = pages.len();
                TWICE.clear(page / K64);
                if after == 1 {
                    TWICE.clear(pages[0] / K64);
                }
                if after == 0 {
                    v.pages.remove(&key);
                }
                v.pages_twice = v.pages_twice.saturating_sub(usize::from(before >= 2 && after < 2));
            }
        }
    }
}

/// (coder K, `VICTORY_GPU_ONLY=1`) The 64 KiB blocks of addresses whose page the title shows at another
/// address too (a write through that one would change it unseen): never exempt from tracking.
static TWICE: crate::watch::Bits = crate::watch::Bits::new();

/// Whether a block of `[first, last)` (64 KiB blocks) shows a page shown elsewhere too.
pub(crate) fn shown_twice(first: usize, last: usize) -> bool {
    TWICE.any(first, last)
}

/// (Engineer R3, `crate::sections`) The sections the runtime made: (handle, bytes, committed).
pub(crate) fn sections_list() -> Vec<(usize, u64, bool)> {
    views().sections.clone()
}

/// (Engineer R3) Of `section`: its 64 KiB pages shown in any view, and of them those shown at two addresses or more.
pub(crate) fn section_shown(section: usize) -> (usize, usize) {
    let v = views();
    v.pages.range((section, 0)..=(section, u64::MAX)).fold((0, 0), |n, (_, at)| (n.0 + 1, n.1 + usize::from(at.len() >= 2)))
}

/// (coder K) What the record says `at` shows: section and the 64 KiB page's offset in it.
/// (Engineer R3, from a fault handler) [`key_of`] if the views' record is free now: never waits.
pub(crate) fn key_of_now(at: usize) -> Option<(usize, u64)> {
    let v = VIEWS.try_read().ok()?;
    let (&base, &(bytes, section, offset)) = v.views.range(..=at).next_back()?;
    let within = at.wrapping_sub(base);
    (within < bytes).then(|| (section, offset + (within / K64 * K64) as u64))
}

pub(crate) fn key_of(at: usize) -> Option<(usize, u64)> {
    let v = views();
    let (&base, &(bytes, section, offset)) = v.views.range(..=at).next_back()?;
    let within = at.wrapping_sub(base);
    (within < bytes).then(|| (section, offset + (within / K64 * K64) as u64))
}

/// (coder K) The other addresses the record says show the page at `page` (64 KiB aligned), each with whether
/// the record's view there really shows that page now (`false`: a stale entry).
pub(crate) fn other_views(page: usize) -> Vec<(usize, bool)> {
    let v = views();
    let key_at = |at: usize| -> Option<(usize, u64)> {
        let (&base, &(bytes, section, offset)) = v.views.range(..=at).next_back()?;
        let within = at.wrapping_sub(base);
        (within < bytes).then(|| (section, offset + (within / K64 * K64) as u64))
    };
    let Some(key) = key_at(page) else {
        return Vec::new();
    };
    v.pages
        .get(&key)
        .map(|shown| shown.iter().filter(|&&a| a != page).map(|&a| (a, key_at(a) == Some(key))).collect())
        .unwrap_or_default()
}

/// The 64 KiB pages of `[start, end)` that the title shows at other
/// addresses too, in address order, each with those; not the ones it shows
/// in very many views (`crate::watch::MANY_VIEWS`).
pub(crate) fn shown_elsewhere(start: usize, end: usize) -> Vec<(usize, Vec<usize>)> {
    let v = views();
    let mut out = Vec::new();
    if start >= end || v.pages_twice == 0 {
        return out;
    }
    let first = v.views.range(..=start).next_back().filter(|(base, view)| *base + view.0 > start).map(|(base, _)| *base);
    for (&base, &(bytes, section, offset)) in v.views.range(first.unwrap_or(start)..end) {
        let from = start.max(base) & !(K64 - 1);
        for page in (from..end.min(base + bytes)).step_by(K64) {
            let Some(shown) = v.pages.get(&(section, offset + (page - base) as u64)) else {
                continue;
            };
            if (2..=crate::watch::MANY_VIEWS).contains(&shown.len()) {
                out.push((page, shown.iter().copied().filter(|&at| at != page).collect()));
            }
        }
    }
    out
}

/// (Engineer T, `crate::textold`) One more whenever a view is recorded or forgotten (under the record's lock): what
/// [`pages_of`] answered is good while it stands.
pub(crate) static VIEWS_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// (Engineer T, `crate::textold`) [`pages_of`], if the record can be read at once (`None`: a change holds it; the
/// caller asks again later, never waiting here: a tell may come from inside a change).
pub(crate) fn try_pages_of(page: usize) -> Option<Vec<usize>> {
    let v = match VIEWS.try_read() {
        Ok(v) => v,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return None,
    };
    Some(pages_in(&v, page))
}

fn pages_in(v: &Views, page: usize) -> Vec<usize> {
    let Some((&base, &(bytes, section, offset))) = v.views.range(..=page).next_back() else {
        return Vec::new();
    };
    let within = page.wrapping_sub(base);
    if within >= bytes || !within.is_multiple_of(K64) {
        return Vec::new();
    }
    v.pages.get(&(section, offset + within as u64)).cloned().unwrap_or_default()
}

/// The address of the 64 KiB page shown at `page` in every title view that
/// shows it, `page`'s own address included; empty if `page` is not a view.
pub(crate) fn pages_of(page: usize) -> Vec<usize> {
    let v = views();
    let Some((&base, &(bytes, section, offset))) = v.views.range(..=page).next_back() else {
        return Vec::new();
    };
    let within = page.wrapping_sub(base);
    if within >= bytes || !within.is_multiple_of(K64) {
        return Vec::new();
    }
    v.pages.get(&(section, offset + within as u64)).cloned().unwrap_or_default()
}

/// The title views that show any of the physical bytes `[offset, offset +
/// len)` of `section`, as `(address, bytes)` ranges in address order; not
/// those of a page shown in very many views (`MANY_VIEWS`).
pub(crate) fn views_of_section(section: usize, offset: u64, len: usize) -> Vec<(usize, usize)> {
    if len == 0 {
        return Vec::new();
    }
    let v = views();
    let end = offset.saturating_add(len as u64);
    let mut pages: Vec<usize> = Vec::new();
    let mut at = offset - offset % K64 as u64;
    while at < end {
        if let Some(shown) = v.pages.get(&(section, at))
            && shown.len() <= crate::watch::MANY_VIEWS
        {
            pages.extend(shown.iter().copied());
        }
        match at.checked_add(K64 as u64) {
            Some(next) => at = next,
            None => break,
        }
    }
    pages.sort_unstable();
    pages.dedup();
    let mut runs: Vec<(usize, usize)> = Vec::with_capacity(pages.len());
    for page in pages {
        match runs.last_mut() {
            Some((first, bytes)) if *first + *bytes == page => *bytes += K64,
            _ => runs.push((page, K64)),
        }
    }
    runs
}

/// How many bytes of `[at, at + len)` views of physical pages show; `None`
/// if no view touches it (nothing is mapped there, or memory of another
/// kind). The runtime's own record of what it mapped: no question to the
/// host.
pub(crate) fn shown_bytes(at: usize, len: usize) -> Option<u64> {
    let end = at.saturating_add(len);
    let v = views();
    let first = v.views.range(..=at).next_back();
    let rest = v.views.range(at.saturating_add(1)..end.max(at.saturating_add(1)));
    let (mut there, mut any) = (0u64, false);
    for (&base, view) in first.into_iter().chain(rest) {
        let (from, to) = (base.max(at), base.saturating_add(view.0).min(end));
        if from < to {
            there += (to - from) as u64;
            any = true;
        }
    }
    any.then_some(there)
}

/// What of `[at, at + len)` views of physical pages show, in order, pieces
/// that touch as one: (address, bytes). Empty: nothing, or memory of another
/// kind.
pub(crate) fn shown_runs(at: usize, len: usize) -> Vec<(usize, usize)> {
    let end = at.saturating_add(len);
    let v = views();
    let first = v.views.range(..=at).next_back();
    let rest = v.views.range(at.saturating_add(1)..end.max(at.saturating_add(1)));
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (&base, view) in first.into_iter().chain(rest) {
        let (from, to) = (base.max(at), base.saturating_add(view.0).min(end));
        if from >= to {
            continue;
        }
        match runs.last_mut() {
            Some((run, bytes)) if *run + *bytes == from => *bytes += to - from,
            _ => runs.push((from, to - from)),
        }
    }
    runs
}

/// How the views cover `[at, at + len)`.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Cover {
    /// No view holds its first byte.
    None,
    /// Views hold a part of it only.
    Holes,
    /// Views hold all of it, from more than one place.
    Scattered,
    /// All of it is one run of one section: the section and the offset of
    /// `at` in it.
    Run(usize, u64),
}

fn cover_in(views: &BTreeMap<usize, (usize, usize, u64)>, at: usize, len: usize) -> Cover {
    let end = at + len.max(1);
    let Some((&base, &(bytes, section, offset))) = views.range(..=at).next_back().filter(|(base, view)| *base + view.0 > at) else {
        return Cover::None;
    };
    let first = (section, offset + (at - base) as u64);
    let (mut reached, mut one) = (base + bytes, true);
    while reached < end {
        let Some(&(bytes, s, o)) = views.get(&reached) else {
            return Cover::Holes;
        };
        one &= s == first.0 && o == first.1 + (reached - at) as u64;
        reached += bytes;
    }
    if one { Cover::Run(first.0, first.1) } else { Cover::Scattered }
}

/// [`Cover`] of `[at, at + len)` by the title's views as they are now.
pub(crate) fn cover(at: usize, len: usize) -> Cover {
    cover_in(&views().views, at, len)
}

/// Another address of the title memory `[at, at + len)`, if it is a view of
/// the title's pages, all of it one run of a section: in a view of ours of
/// the whole section, which is never guarded (`crate::watch`) nor changed.
///
/// The section's pages are reserved and the runtime commits each before it
/// shows it, which holds for every view of the section. The caller holds
/// `crate::watch::title_memory_reading`: until it lets go the title sees
/// the same pages at `at`.
pub(crate) fn beside(at: usize, len: usize) -> Option<usize> {
    crate::host::demand::resolve(at, len, "runtime access through another mapping");
    let known = {
        let v = views();
        let Cover::Run(section, offset) = cover_in(&v.views, at, len) else {
            return None;
        };
        v.whole.iter().find(|w| w.0 == section).map(|w| (w.1, offset))
    };
    if let Some((base, offset)) = known {
        return (base != 0).then(|| base + offset as usize);
    }
    let mut v = views_mut();
    let Cover::Run(section, offset) = cover_in(&v.views, at, len) else {
        return None;
    };
    let base = match v.whole.iter().find(|w| w.0 == section) {
        Some(w) => w.1,
        None => {
            let &(_, bytes, _) = v.sections.iter().find(|s| s.0 == section)?;
            // SAFETY: the whole of a section the runtime made; a view the
            // title sees is of it, so its handle is open.
            let base = unsafe { mem::MapViewOfFile(section as _, mem::FILE_MAP_WRITE, 0, 0, bytes as usize) }.Value as usize;
            if base == 0 {
                tracing::warn!(error = %std::io::Error::last_os_error(), "no view of the title's pages beside its own");
            }
            v.whole.push((section, base));
            base
        }
    };
    (base != 0).then(|| base + offset as usize)
}

/// Our own address of the 64 KiB page the title sees at `page` ([`beside`]),
/// and every address the title sees it at (0: no more); `None` if the page is
/// in no view of a section, or in very many. While the caller holds
/// `crate::watch::title_memory_reading`.
pub(crate) fn beside_page(page: usize) -> Option<(usize, [usize; 8])> {
    crate::host::demand::resolve(page, K64, "runtime access through another page view");
    for asked in [false, true] {
        {
            let v = views();
            let (&base, &(bytes, section, offset)) = v.views.range(..=page).next_back()?;
            let within = page.wrapping_sub(base);
            if within >= bytes || !within.is_multiple_of(K64) {
                return None;
            }
            let offset = offset + within as u64;
            if let Some(whole) = v.whole.iter().find(|w| w.0 == section) {
                let mut shown = [0; 8];
                let all = v.pages.get(&(section, offset))?;
                shown.get_mut(..all.len())?.copy_from_slice(all);
                return (whole.1 != 0).then(|| (whole.1 + offset as usize, shown));
            }
        }
        if asked || beside(page, K64).is_none() {
            return None;
        }
    }
    None
}

/// The whole section must be shown to the title once, at the target address.
pub(crate) fn isolated_demand_alias(at: usize, len: usize) -> Option<usize> {
    {
        let v = views();
        let &(bytes, section, offset) = v.views.get(&at)?;
        if bytes != len || offset != 0 || !v.sections.iter().any(|&(key, size, committed)| key == section && size == len as u64 && committed) {
            return None;
        }
        for offset in (0..len).step_by(K64) {
            let shown = v.pages.get(&(section, offset as u64))?;
            if shown.as_slice() != [at + offset] {
                return None;
            }
        }
    }
    beside(at, len)
}

/// All title addresses for one contiguous range of physical pages. A run
/// stops at an OS view boundary so VirtualProtect can change it in one call.
pub(crate) struct DemandLayout {
    pub section: usize,
    pub offset: u64,
    pub views: Vec<std::ops::Range<usize>>,
    pub ram: usize,
    pub other_first: Option<usize>,
}

pub(crate) struct DemandConflicts {
    pub ranges: Vec<std::ops::Range<usize>>,
    pub copies: Vec<DemandConflictCopy>,
}

pub(crate) struct DemandConflictCopy {
    pub span: (u64, u64, bool),
    pub first_alias: usize,
    pub pages: usize,
}

#[cfg(feature = "diagnostics")]
pub(crate) fn trace_shared_buffer_layout(buffers: [(usize, usize); 2]) {
    shared_buffer::trace(buffers);
}

/// Return the primary pages that also back a different renderer copy in any
/// view. A conflict on a secondary address belongs to the same physical page.
pub(crate) fn demand_conflicts(
    at: usize,
    len: usize,
    others: &[(u64, u64, bool)],
    detail: bool,
) -> Option<DemandConflicts> {
    let v = views();
    let Cover::Run(section, offset) = cover_in(&v.views, at, len) else { return None };
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut copies = BTreeMap::<_, (DemandConflictCopy, Option<usize>)>::new();
    for i in (0..len).step_by(K64) {
        let shown = v.pages.get(&(section, offset + i as u64))?;
        let mut conflict = false;
        'aliases: for &alias in shown {
            let start = alias as u64;
            for &span in others {
                let (other, bytes, _) = span;
                if other >= start + K64 as u64 || other.saturating_add(bytes) <= start {
                    continue;
                }
                conflict = true;
                if !detail {
                    break 'aliases;
                }
                let (copy, last_page) = copies.entry(span).or_insert((
                    DemandConflictCopy { span, first_alias: alias, pages: 0 },
                    None,
                ));
                if *last_page != Some(i) {
                    copy.pages += 1;
                    *last_page = Some(i);
                }
            }
        }
        if conflict {
            let start = at + i;
            match ranges.last_mut() {
                Some(last) if last.end == start => last.end += K64,
                _ => ranges.push(start..start + K64),
            }
        }
    }
    let mut copies: Vec<_> = copies.into_values().map(|(copy, _)| copy).collect();
    copies.sort_unstable_by_key(|copy| (std::cmp::Reverse(copy.pages), copy.span));
    Some(DemandConflicts { ranges, copies })
}

pub(crate) fn demand_layout(at: usize, len: usize) -> Option<DemandLayout> {
    let (section, offset, runs, other_first) = {
        let v = views();
        let Cover::Run(section, offset) = cover_in(&v.views, at, len) else { return None };
        // (OS view base, title address). Distinct virtual views of the same
        // physical bytes may be contiguous in either address space.
        let mut pages = Vec::new();
        let other_first = v.pages.get(&(section, offset))?.iter().copied().find(|&address| address != at);
        for i in (0..len).step_by(K64) {
            let key = (section, offset + i as u64);
            let addresses = v.pages.get(&key)?;
            if !addresses.contains(&(at + i)) {
                return None;
            }
            for &address in addresses {
                let (&base, &(bytes, target, start)) = v.views.range(..=address).next_back()?;
                let within = address - base;
                if within + K64 > bytes || (target, start + within as u64) != key {
                    return None;
                }
                pages.push((base, address));
            }
        }
        pages.sort_unstable();
        pages.dedup();
        let mut runs: Vec<std::ops::Range<usize>> = Vec::new();
        let mut last_view = usize::MAX;
        for (base, address) in pages {
            if let Some(last) = runs.last_mut()
                && base == last_view
                && last.end == address
            {
                last.end += K64;
            } else {
                runs.push(address..address + K64);
            }
            last_view = base;
        }
        (section, offset, runs, other_first)
    };
    Some(DemandLayout { section, offset, views: runs, ram: beside(at, len)?, other_first })
}

/// Whether `[at, at + len)` is private memory, all committed and
/// read-write: what [`From::Part`] takes. One question to Windows (it
/// walks the page tables to the end of the pages that share the first
/// one's state: a millisecond in the title's big blocks, so ask when a
/// copy is made, not when it is used).
pub(crate) fn private_whole(at: usize, len: usize) -> bool {
    // SAFETY: plain data filled in by the query.
    let mut info: mem::MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    let n = unsafe { mem::VirtualQuery(at as *const c_void, &mut info, size_of_val(&info)) };
    n != 0
        && info.State == mem::MEM_COMMIT
        && info.Type == mem::MEM_PRIVATE
        && info.Protect == mem::PAGE_READWRITE
        && (info.BaseAddress as usize).saturating_add(info.RegionSize) >= at.saturating_add(len)
}

fn hr<T>(result: &windows::core::Result<T>) -> String {
    match result {
        Ok(_) => "ok".to_owned(),
        Err(e) => format!("REFUSED {:#010x} ({})", e.code().0, e.message().trim()),
    }
}

#[cfg(test)]
pub(crate) fn hardware_host() -> &'static crate::host::Host {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory2, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter1, IDXGIFactory4,
    };
    let host = crate::host::host().expect("a D3D12 adapter");
    // SAFETY: read-only queries on the live device and its factory.
    let adapter = unsafe {
        let factory = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        factory.EnumAdapterByLuid::<IDXGIAdapter1>(host.device.GetAdapterLuid()).unwrap().GetDesc1().unwrap()
    };
    assert_eq!(adapter.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32, 0, "requires a hardware adapter");
    eprintln!("adapter {}", String::from_utf16_lossy(&adapter.Description).trim_end_matches('\0'));
    host
}

/// A queue, a list and a fence of the probe's own on `device`: nothing of
/// the host's submissions is touched.
pub(crate) struct Rig {
    device: ID3D12Device,
    pub(crate) queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    done: u64,
    event: HANDLE,
}

impl Drop for Rig {
    fn drop(&mut self) {
        // SAFETY: our event.
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.event);
        }
    }
}

impl Rig {
    pub(crate) fn new(device: &ID3D12Device) -> windows::core::Result<Rig> {
        Self::new_on(device, D3D12_COMMAND_LIST_TYPE_DIRECT)
    }

    fn new_on(device: &ID3D12Device, kind: D3D12_COMMAND_LIST_TYPE) -> windows::core::Result<Rig> {
        // SAFETY: plain creation of objects of our own.
        unsafe {
            let queue: ID3D12CommandQueue =
                device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: kind, ..Default::default() })?;
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(kind)?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, kind, &allocator, None)?;
            list.Close()?;
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
            let event = CreateEventW(None, false, false, None)?;
            Ok(Rig { device: device.clone(), queue, allocator, list, fence, done: 0, event })
        }
    }

    /// Records with `record`, runs it and waits (ten seconds at most).
    fn run(&mut self, record: impl FnOnce(&ID3D12GraphicsCommandList)) -> windows::core::Result<()> {
        self.enqueue(record)?;
        self.wait()
    }

    fn enqueue(&mut self, record: impl FnOnce(&ID3D12GraphicsCommandList)) -> windows::core::Result<()> {
        // SAFETY: our own list and queue, one run at a time.
        unsafe {
            self.allocator.Reset()?;
            self.list.Reset(&self.allocator, None)?;
            record(&self.list);
            self.list.Close()?;
            self.queue.ExecuteCommandLists(&[Some(self.list.cast()?)]);
            self.done += 1;
            self.queue.Signal(&self.fence, self.done)
        }
    }

    fn wait(&self) -> windows::core::Result<()> {
        // SAFETY: this rig owns the event and serializes its waits.
        unsafe {
            self.fence.SetEventOnCompletion(self.done, self.event)?;
            if WaitForSingleObject(self.event, 10_000).0 != 0 {
                return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL));
            }
            self.device.GetDeviceRemovedReason()
        }
    }

    fn committed(&self, kind: D3D12_HEAP_TYPE, size: u64, state: D3D12_RESOURCE_STATES) -> windows::core::Result<ID3D12Resource> {
        let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
        let mut buffer: Option<ID3D12Resource> = None;
        // SAFETY: plain creation.
        unsafe {
            self.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &buffer_desc(size, D3D12_RESOURCE_FLAG_NONE), state, None, &mut buffer)?
        };
        buffer.ok_or_else(windows::core::Error::empty)
    }

    /// What the GPU reads of `size` bytes of `resource` from `offset`.
    pub(crate) fn fetch(&mut self, resource: &ID3D12Resource, offset: u64, size: usize) -> windows::core::Result<Vec<u8>> {
        let back = self.committed(D3D12_HEAP_TYPE_READBACK, size as u64, D3D12_RESOURCE_STATE_COPY_DEST)?;
        // SAFETY: two live buffers, the range inside both.
        self.run(|list| unsafe { list.CopyBufferRegion(&back, 0, resource, offset, size as u64) })?;
        let mut data = std::ptr::null_mut();
        // SAFETY: the mapping holds `size` bytes until unmapped.
        unsafe {
            back.Map(0, None, Some(&mut data))?;
            let bytes = std::slice::from_raw_parts(data.cast::<u8>(), size).to_vec();
            back.Unmap(0, None);
            Ok(bytes)
        }
    }

    /// The GPU writes `bytes` at `offset` of `resource` (a copy).
    pub(crate) fn store(&mut self, resource: &ID3D12Resource, offset: u64, bytes: &[u8]) -> windows::core::Result<()> {
        let up = self.committed(D3D12_HEAP_TYPE_UPLOAD, bytes.len() as u64, D3D12_RESOURCE_STATE_GENERIC_READ)?;
        let mut data = std::ptr::null_mut();
        // SAFETY: the mapping holds the buffer's bytes until unmapped.
        unsafe {
            up.Map(0, None, Some(&mut data))?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data.cast::<u8>(), bytes.len());
            up.Unmap(0, None);
        }
        // SAFETY: two live buffers, the range inside both.
        self.run(|list| unsafe { list.CopyBufferRegion(resource, offset, &up, 0, bytes.len() as u64) })
    }

    /// A compute shader stores, through a root unordered-access view at
    /// `gpu`, the sum of the buffer's first two words in its third.
    fn shade(&mut self, gpu: u64, atomic: bool) -> windows::core::Result<()> {
        let (root, pso) = self.shade_pipeline(atomic)?;
        // SAFETY: an open list of ours; the view names a live buffer.
        self.run(|list| unsafe {
            list.SetComputeRootSignature(&root);
            list.SetPipelineState(&pso);
            list.SetComputeRootUnorderedAccessView(0, gpu);
            list.Dispatch(1, 1, 1);
        })
    }

    fn shade_pipeline(&self, atomic: bool) -> windows::core::Result<(ID3D12RootSignature, ID3D12PipelineState)> {
        const SOURCE: &str = "#define RS \"UAV(u0)\"\nRWByteAddressBuffer b : register(u0);\n[RootSignature(RS)]\n[numthreads(1, 1, 1)]\nvoid main() { b.Store(8, b.Load(0) + b.Load(4)); }\n";
        const ATOMIC: &str = "#define RS \"UAV(u0)\"\nRWByteAddressBuffer b : register(u0);\n[RootSignature(RS)]\n[numthreads(8, 1, 1)]\nvoid main() { uint old; b.InterlockedAdd(8, b.Load(0) + b.Load(4), old); }\n";
        let source = if atomic { ATOMIC } else { SOURCE };
        let mut code: Option<ID3DBlob> = None;
        // SAFETY: the source and names live through the call; then the
        // blob's own bytes, which hold the root signature too.
        unsafe {
            D3DCompile(source.as_ptr().cast(), source.len(), s!("inplace"), None, None, s!("main"), s!("cs_5_1"), 0, 0, &mut code, None)?;
            let code = code.ok_or_else(windows::core::Error::empty)?;
            let bytes = std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize());
            let root: ID3D12RootSignature = self.device.CreateRootSignature(0, bytes)?;
            let pso = self.device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() },
                ..Default::default()
            })?;
            Ok((root, pso))
        }
    }

    /// Milliseconds the card takes to copy `bytes` of `from` into its own
    /// memory, the best of three.
    fn copy_ms(&mut self, from: &ID3D12Resource, bytes: u64) -> windows::core::Result<f64> {
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut to: Option<ID3D12Resource> = None;
        // SAFETY: plain creation.
        unsafe {
            self.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &buffer_desc(bytes, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COMMON, None, &mut to)?
        };
        let to = to.ok_or_else(windows::core::Error::empty)?;
        let mut best = f64::MAX;
        for _ in 0..3 {
            let started = std::time::Instant::now();
            // SAFETY: two live buffers of `bytes` bytes or more.
            self.run(|list| unsafe { list.CopyBufferRegion(&to, 0, from, 0, bytes) })?;
            best = best.min(started.elapsed().as_secs_f64() * 1000.0);
        }
        Ok(best)
    }
}

#[cfg(test)]
mod demand_fixture;

fn fill(at: *mut u8, len: usize, seed: u8) {
    for i in 0..len {
        // SAFETY: the caller's own committed memory of `len` bytes.
        unsafe { at.add(i).write((i as u8).wrapping_mul(31).wrapping_add(seed)) };
    }
}

fn same(at: *const u8, bytes: &[u8]) -> bool {
    // SAFETY: the caller's own committed memory of that length.
    unsafe { std::slice::from_raw_parts(at, bytes.len()) == bytes }
}

/// The process's working set in MB.
fn working_set_mb() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    let mut counters = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    // SAFETY: our own process and a sized structure.
    unsafe { K32GetProcessMemoryInfo(windows_sys::Win32::System::Threading::GetCurrentProcess(), &mut counters, counters.cb) };
    counters.WorkingSetSize as u64 >> 20
}

/// What the probe found. The lines are the whole account; the flags are
/// what the stages build on.
#[derive(Default)]
pub(crate) struct Probe {
    pub(crate) lines: Vec<String>,
    /// A part of private, write-watched memory opens, a buffer in it shows
    /// the memory's bytes to the GPU, also those the CPU wrote afterwards.
    pub(crate) part_reads: bool,
    /// What the GPU writes there (a copy, and a shader through unordered
    /// access) the CPU reads at the memory's address.
    pub(crate) part_writes: bool,
    /// The same two for a committed section, through a view of it.
    pub(crate) section_reads: bool,
    pub(crate) section_writes: bool,
    /// The section's heap outlives the view: the GPU's write with no view
    /// mapped shows in a view mapped afterwards.
    pub(crate) section_outlives_views: bool,
    /// GPU atomics reached the selected backing pages after a CPU remap.
    pub(crate) section_atomic_remap: bool,
    /// A section made with `SEC_RESERVE` (as `xmem` makes the page pool)
    /// was refused.
    pub(crate) reserved_section_refused: bool,
}

/// Tries the openings on memory of the probe's own, made the way `xmem`
/// makes title memory, with a queue of its own on `device`; `memory`
/// gives the card's memory account (`Host::video_memory`) where there is
/// one. Nothing of the title's is touched. `mb` is the size of the cost
/// measurement (0 leaves it out).
pub(crate) fn probe(device: &ID3D12Device, memory: &dyn Fn() -> Option<[u64; 4]>, mb: usize) -> Probe {
    let mut p = Probe::default();
    let mut rig = match Rig::new(device) {
        Ok(rig) => rig,
        Err(e) => {
            p.lines.push(format!("no queue of its own: {e}"));
            return p;
        }
    };
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    // SAFETY: a plain query that fills our structure.
    let _ = unsafe { device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, (&raw mut options).cast(), size_of_val(&options) as u32) };
    p.lines.push(format!(
        "the device: ID3D12Device3 {}, ID3D12Device13 {} (parts of an allocation); cross-adapter row-major textures {}; heap tier {}",
        device.cast::<ID3D12Device3>().is_ok(),
        device.cast::<ID3D12Device13>().is_ok(),
        options.CrossAdapterRowMajorTextureSupported.as_bool(),
        options.ResourceHeapTier.0
    ));
    // SAFETY: memory of the probe's own, made and released here; every
    // address used lies inside it.
    unsafe {
        private(&mut p, &mut rig);
        section(&mut p, &mut rig);
        if mb > 0 {
            cost(&mut p, &mut rig, memory, mb);
        }
    }
    p.lines.push(format!(
        "VERDICT: private memory in place: reads {}, writes {}; the page pool's section in place: reads {}, writes {}, whatever the views do {}; \
         a reserved section is refused {} (the pool must be made committed to be opened)",
        p.part_reads, p.part_writes, p.section_reads, p.section_writes, p.section_outlives_views, p.reserved_section_refused
    ));
    p
}

fn describe(heap: &ID3D12Heap) -> String {
    // SAFETY: a plain query.
    let d = unsafe { heap.GetDesc() };
    format!(
        "heap of {} KiB: type {} (4 = custom), CPU pages {} (3 = write-back), pool {} (1 = the PC's memory), alignment {}, flags {:#x} (0x1 shared, 0x20 cross-adapter, 0x200 write watch, 0x400 shader atomics)",
        d.SizeInBytes >> 10,
        d.Properties.Type.0,
        d.Properties.CPUPageProperty.0,
        d.Properties.MemoryPoolPreference.0,
        d.Alignment,
        d.Flags.0
    )
}

/// Private memory, reserved as `xmem` reserves the title's heaps
/// (committed, read-write, write-watched): a part of it opened.
unsafe fn private(p: &mut Probe, rig: &mut Rig) {
    const SIZE: usize = 64 * K64;
    // SAFETY (the whole function): the allocation below, `SIZE` bytes.
    unsafe {
        let base = mem::VirtualAlloc(std::ptr::null(), SIZE, mem::MEM_RESERVE | mem::MEM_COMMIT | MEM_WRITE_WATCH, mem::PAGE_READWRITE).cast::<u8>();
        if base.is_null() {
            p.lines.push("private memory: none to try with".to_owned());
            return;
        }
        // The part: 16 pages from the 16th on.
        let (at, bytes) = (base.add(16 * K64), 16 * K64);
        let whole = open(&rig.device, From::Region(base as usize));
        p.lines.push(format!("private memory, the whole allocation (OpenExistingHeapFromAddress): {}", hr(&whole)));
        drop(whole);
        let opened = open(&rig.device, From::Part(at as usize, bytes));
        p.lines.push(format!("private memory, a part of it (OpenExistingHeapFromAddress1): {}", hr(&opened)));
        if let Ok(heap) = &opened {
            p.lines.push(format!("  {}", describe(heap)));
            let placed = place(&rig.device, heap, K64 as u64, 4 * K64 as u64);
            p.lines.push(format!("  a buffer placed in it (cross-adapter, unordered access): {}", hr(&placed)));
            if let Ok(buffer) = &placed {
                let memory = at.add(K64);
                fill(memory, 4 * K64, 1);
                let first = rig.fetch(buffer, 0, 4 * K64).is_ok_and(|got| same(memory, &got));
                fill(memory, 4 * K64, 77);
                let second = rig.fetch(buffer, 0, 4 * K64).is_ok_and(|got| same(memory, &got));
                p.part_reads = first && second;
                p.lines.push(format!("  the GPU reads the memory's bytes: {first}; and those the CPU wrote afterwards, with no call in between: {second}"));
                mem::ResetWriteWatch(base.cast(), SIZE);
                let new: Vec<u8> = (0..K64).map(|i| (i as u8) ^ 0x5a).collect();
                let copied = rig.store(buffer, 4096, &new).is_ok() && same(memory.add(4096), &new);
                let (mut found, mut count, mut granularity) = ([0usize; 64], 64usize, 0u32);
                let watched = mem::GetWriteWatch(0, base.cast(), SIZE, found.as_mut_ptr().cast(), &mut count, &mut granularity) == 0;
                memory.cast::<[u32; 3]>().write([40, 2, 0]);
                let shaded = rig.shade(buffer.GetGPUVirtualAddress(), false);
                let shader = shaded.is_ok() && memory.cast::<[u32; 3]>().read()[2] == 42;
                p.part_writes = copied && shader;
                p.lines.push(format!(
                    "  the CPU reads at the memory's address what the GPU wrote: by a copy {copied}; by a shader through unordered access {shader} ({}); \
                     write watching saw {} of the copy's 16 pages{}",
                    hr(&shaded),
                    if watched { count } else { 0 },
                    if watched { "" } else { " (the asking failed)" }
                ));
            }
            // What the title can still do with the pages while the heap stands.
            let mut old = 0;
            let protect_in = mem::VirtualProtect(at.add(8 * K64).cast(), K64, mem::PAGE_READONLY, &mut old) != 0;
            if protect_in {
                mem::VirtualProtect(at.add(8 * K64).cast(), K64, mem::PAGE_READWRITE, &mut old);
            }
            let decommit_in = mem::VirtualFree(at.add(9 * K64).cast(), K64, mem::MEM_DECOMMIT) != 0;
            let decommit_out = mem::VirtualFree(base.add(40 * K64).cast(), K64, mem::MEM_DECOMMIT) != 0;
            p.lines.push(format!(
                "  with the heap standing, the title's own calls: read-only inside the part {protect_in}, decommit inside {decommit_in}, decommit outside {decommit_out} \
                 (false inside means the heap must go before the title frees or guards those pages)"
            ));
            drop(placed);
        }
        drop(opened);
        let freed = mem::VirtualFree(base.cast(), 0, mem::MEM_RELEASE) != 0;
        p.lines.push(format!("  released after the heap went: {freed}"));
    }
}

/// A section and a view of it in a placeholder, as `xmem` maps physical
/// pages: reserved (as it is made today) and committed.
unsafe fn section(p: &mut Probe, rig: &mut Rig) {
    const SIZE: usize = 32 * K64;
    // SAFETY (the whole function): the sections, placeholder and views
    // made below.
    unsafe {
        let process = windows_sys::Win32::System::Threading::GetCurrentProcess();
        let invalid = windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        let reserved = mem::CreateFileMappingW(invalid, std::ptr::null(), mem::PAGE_READWRITE | mem::SEC_RESERVE, 0, SIZE as u32, std::ptr::null());
        if !reserved.is_null() {
            let opened = open(&rig.device, From::Section(reserved as usize));
            p.reserved_section_refused = opened.is_err();
            p.lines.push(format!("a section made reserved, as the page pool is today (OpenExistingHeapFromFileMapping): {}", hr(&opened)));
            drop(opened);
            windows_sys::Win32::Foundation::CloseHandle(reserved);
        }
        let handle = mem::CreateFileMappingW(invalid, std::ptr::null(), mem::PAGE_READWRITE | mem::SEC_COMMIT, 0, SIZE as u32, std::ptr::null());
        let hole = mem::VirtualAlloc2(process, std::ptr::null(), SIZE, mem::MEM_RESERVE | mem::MEM_RESERVE_PLACEHOLDER, mem::PAGE_NOACCESS, std::ptr::null_mut(), 0).cast::<u8>();
        if handle.is_null() || hole.is_null() {
            p.lines.push("a committed section: none to try with".to_owned());
            return;
        }
        // Pages 4..12 of the section at the placeholder's start.
        mem::VirtualFree(hole.cast(), 8 * K64, mem::MEM_RELEASE | mem::MEM_PRESERVE_PLACEHOLDER);
        let view = mem::MapViewOfFile3(handle, process, hole.cast(), (4 * K64) as u64, 8 * K64, mem::MEM_REPLACE_PLACEHOLDER, mem::PAGE_READWRITE, std::ptr::null_mut(), 0);
        let opened = open(&rig.device, From::Section(handle as usize));
        p.lines.push(format!("a section made committed (OpenExistingHeapFromFileMapping): {}", hr(&opened)));
        let mut unmapped = false;
        if let (Ok(heap), false) = (&opened, view.Value.is_null()) {
            p.lines.push(format!("  {}", describe(heap)));
            // The section's page 5 is the view's second page.
            let placed = place(&rig.device, heap, 5 * K64 as u64, 2 * K64 as u64);
            p.lines.push(format!("  a buffer placed at the section's offset of a view's pages: {}", hr(&placed)));
            if let Ok(buffer) = &placed {
                let memory = hole.add(K64);
                fill(memory, 2 * K64, 3);
                p.section_reads = rig.fetch(buffer, 0, 2 * K64).is_ok_and(|got| same(memory, &got));
                let new: Vec<u8> = (0..K64).map(|i| (i as u8) ^ 0x33).collect();
                p.section_writes = rig.store(buffer, 0, &new).is_ok() && same(memory, &new);
                // The guard of `watch.rs`: the view read-only.
                let mut old = 0;
                let guarded = mem::VirtualProtect(memory.cast(), K64, mem::PAGE_READONLY, &mut old) != 0;
                let new: Vec<u8> = (0..K64).map(|i| (i as u8) ^ 0x44).collect();
                let through = rig.store(buffer, 0, &new).is_ok() && same(memory, &new);
                // The view goes; the GPU writes; another view shows it.
                unmapped = mem::UnmapViewOfFile2(process, view, mem::MEM_PRESERVE_PLACEHOLDER) != 0;
                let new: Vec<u8> = (0..K64).map(|i| (i as u8) ^ 0x55).collect();
                let stored = rig.store(buffer, 0, &new).is_ok();
                let other = mem::MapViewOfFile(handle, mem::FILE_MAP_WRITE, 0, (5 * K64) as u32, K64);
                p.section_outlives_views = unmapped && stored && !other.Value.is_null() && same(other.Value.cast(), &new);
                p.lines.push(format!(
                    "  the GPU reads the view's bytes {}; the CPU reads through the view what the GPU wrote {}; the view made read-only under the heap {guarded}, \
                     and the GPU writes it all the same {through}; the view unmapped under the heap {unmapped}, the GPU's write then shows in a view mapped afterwards {}",
                    p.section_reads, p.section_writes, p.section_outlives_views
                ));
                if p.section_outlives_views {
                    // Reuse the original CPU address for different section
                    // pages. The original GPU buffer and both CPU aliases of
                    // page 5 retain their old backing.
                    let alias = mem::MapViewOfFile(handle, mem::FILE_MAP_WRITE, 0, (5 * K64) as u32, K64);
                    let remapped = mem::MapViewOfFile3(handle, process, hole.cast(), (12 * K64) as u64, 8 * K64, mem::MEM_REPLACE_PLACEHOLDER, mem::PAGE_READWRITE, std::ptr::null_mut(), 0);
                    let new_buffer = place(&rig.device, heap, (13 * K64) as u64, (2 * K64) as u64);
                    if let (Ok(new_buffer), false, false) = (new_buffer, alias.Value.is_null(), remapped.Value.is_null()) {
                        let old = other.Value.cast::<[u32; 3]>();
                        let alias_words = alias.Value.cast::<[u32; 3]>();
                        let new = hole.add(K64).cast::<[u32; 3]>();
                        old.write([40, 2, 0]);
                        new.write([50, 4, 0]);
                        let old_sum = rig.shade(buffer.GetGPUVirtualAddress(), true);
                        let isolated = old_sum.is_ok() && old.read()[2] == 336 && alias_words.read()[2] == 336 && new.read()[2] == 0;
                        let new_sum = rig.shade(new_buffer.GetGPUVirtualAddress(), true);
                        p.section_atomic_remap = isolated && new_sum.is_ok() && new.read()[2] == 432 && alias_words.read()[2] == 336;
                        p.lines.push(format!(
                            "  committed section after reusing the same CPU address: old GPU atomic tally on both aliases {}, new GPU atomic tally on new pages {}; dispatch results {}, {}",
                            isolated, p.section_atomic_remap, hr(&old_sum), hr(&new_sum),
                        ));
                    }
                    if !alias.Value.is_null() {
                        mem::UnmapViewOfFile(alias);
                    }
                    if !remapped.Value.is_null() {
                        mem::UnmapViewOfFile2(process, remapped, mem::MEM_PRESERVE_PLACEHOLDER);
                    }
                }
                if !other.Value.is_null() {
                    mem::UnmapViewOfFile(other);
                }
            }
        }
        drop(opened);
        if !unmapped && !view.Value.is_null() {
            mem::UnmapViewOfFile2(process, view, mem::MEM_PRESERVE_PLACEHOLDER);
        }
        windows_sys::Win32::Foundation::CloseHandle(handle);
        // The placeholder was split in two: each half is released.
        mem::VirtualFree(hole.cast(), 0, mem::MEM_RELEASE);
        mem::VirtualFree(hole.add(8 * K64).cast(), 0, mem::MEM_RELEASE);
    }
}

/// What opening costs, on `mb` MB each of private memory never touched
/// and of a committed section never touched: the time, the working set,
/// the card's account of the PC's memory shared with it; and how fast the
/// card copies out of such a heap against a shared buffer of today's kind.
unsafe fn cost(p: &mut Probe, rig: &mut Rig, memory: &dyn Fn() -> Option<[u64; 4]>, mb: usize) {
    let bytes = mb << 20;
    let shared = || memory().map_or(0, |m| m[3] >> 20);
    let ms = |speed: Option<f64>| speed.map_or("?".to_owned(), |ms| format!("{ms:.1}"));
    // SAFETY (the whole function): the allocation and the section below.
    unsafe {
        let base = mem::VirtualAlloc(std::ptr::null(), bytes, mem::MEM_RESERVE | mem::MEM_COMMIT | MEM_WRITE_WATCH, mem::PAGE_READWRITE).cast::<u8>();
        if !base.is_null() {
            let (set, account, started) = (working_set_mb(), shared(), std::time::Instant::now());
            let opened = open(&rig.device, From::Part(base as usize, bytes));
            let took = started.elapsed().as_secs_f64() * 1000.0;
            let placed = opened.as_ref().ok().and_then(|heap| place(&rig.device, heap, 0, bytes as u64).ok());
            let speed = placed.as_ref().and_then(|buffer| rig.copy_ms(buffer, bytes as u64).ok());
            p.lines.push(format!(
                "cost, {mb} MB of private memory never touched: {}; opened in {took:.1} ms; working set {set} -> {} MB; shared with the card {account} -> {} MB; \
                 the card copies it out in {} ms",
                hr(&opened),
                working_set_mb(),
                shared(),
                ms(speed)
            ));
            drop((placed, opened));
            mem::VirtualFree(base.cast(), 0, mem::MEM_RELEASE);
        }
        let invalid = windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        let handle = mem::CreateFileMappingW(invalid, std::ptr::null(), mem::PAGE_READWRITE | mem::SEC_COMMIT, (bytes as u64 >> 32) as u32, bytes as u32, std::ptr::null());
        if !handle.is_null() {
            let (set, account, started) = (working_set_mb(), shared(), std::time::Instant::now());
            let opened = open(&rig.device, From::Section(handle as usize));
            let took = started.elapsed().as_secs_f64() * 1000.0;
            let (set_opened, account_opened) = (working_set_mb(), shared());
            let placed = opened.as_ref().ok().and_then(|heap| place(&rig.device, heap, 0, bytes as u64).ok());
            let speed = placed.as_ref().and_then(|buffer| rig.copy_ms(buffer, bytes as u64).ok());
            p.lines.push(format!(
                "cost, {mb} MB of a committed section never touched: {}; opened in {took:.1} ms; working set {set} -> {set_opened} -> after the card read all of it {} MB; \
                 shared with the card {account} -> {account_opened} -> {} MB; the card copies it out in {} ms",
                hr(&opened),
                working_set_mb(),
                shared(),
                ms(speed)
            ));
            drop((placed, opened));
            windows_sys::Win32::Foundation::CloseHandle(handle);
        }
        // Today's kind of host copy, for the comparison.
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_CUSTOM,
            CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
            MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
            ..Default::default()
        };
        let mut buffer: Option<ID3D12Resource> = None;
        let made = rig.device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &buffer_desc(bytes as u64, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
            D3D12_RESOURCE_STATE_COMMON,
            None,
            &mut buffer,
        );
        if let (Ok(()), Some(buffer)) = (made, buffer) {
            let speed = rig.copy_ms(&buffer, bytes as u64).ok();
            p.lines.push(format!("cost, for comparison: the card copies {mb} MB out of a shared buffer of today's kind in {} ms", ms(speed)));
        }
    }
}

// The census: which of the title memory that has host copies today could
// be opened, and by which opening.

/// Counts and bytes by kind, in the order of [`KINDS`].
#[derive(Default, Clone, Copy)]
struct Tally([(u64, u64); 6]);

const KINDS: [&str; 6] = [
    "private, committed whole (a part can be opened)",
    "view memory, one run of a section (one placed buffer)",
    "view memory, scattered pages",
    "view memory with unmapped pages",
    "private but not committed whole, or guarded",
    "other",
];

fn kind_of(at: usize, len: usize, known: &mut Vec<(usize, usize)>) -> usize {
    match cover(at, len) {
        Cover::Run(..) => return 1,
        Cover::Scattered => return 2,
        Cover::Holes => return 3,
        Cover::None => {}
    }
    let end = at + len;
    if known.iter().any(|&(from, to)| from <= at && end <= to) {
        return 0;
    }
    // SAFETY: plain data filled in by the query.
    let mut info: mem::MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    let n = unsafe { mem::VirtualQuery(at as *const c_void, &mut info, size_of_val(&info)) };
    if n == 0 {
        return 5;
    }
    let reach = (info.BaseAddress as usize).saturating_add(info.RegionSize);
    if info.Type == mem::MEM_PRIVATE && info.State == mem::MEM_COMMIT && info.Protect == mem::PAGE_READWRITE {
        known.push((info.BaseAddress as usize, reach));
        return if reach >= end { 0 } else { 4 };
    }
    match info.Type {
        mem::MEM_PRIVATE => 4,
        mem::MEM_MAPPED => 3,
        _ => 5,
    }
}

/// The census lines for `spans` (start, bytes, whether a window outside
/// buffers).
fn census_of(spans: &[(u64, u64, bool)]) -> Vec<String> {
    let mut known = Vec::new();
    let (mut buffers, mut windows) = (Tally::default(), Tally::default());
    for &(start, len, window) in spans {
        let kind = kind_of(start as usize, len as usize, &mut known);
        let tally = if window { &mut windows } else { &mut buffers };
        tally.0[kind].0 += 1;
        tally.0[kind].1 += len;
    }
    let mut lines = Vec::new();
    for (name, tally) in [("title buffers", buffers), ("windows outside buffers", windows)] {
        let all = tally.0.iter().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        lines.push(format!("census, {name}: {} of {} MB", all.0, all.1 >> 20));
        for (kind, &(n, bytes)) in KINDS.iter().zip(&tally.0) {
            if n > 0 {
                lines.push(format!("census,   {kind}: {n} of {} MB", bytes >> 20));
            }
        }
    }
    let v = views();
    let (count, bytes) = (v.views.len(), v.views.values().map(|view| view.0 as u64).sum::<u64>());
    let pages = v.views.values().filter(|view| view.0 == K64).count();
    let big = v.views.values().map(|view| view.0).max().unwrap_or(0);
    lines.push(format!(
        "census, the title's views of physical pages: {count} of {} MB; {pages} of them one 64 KiB page; the longest {} MB",
        bytes >> 20,
        big >> 20
    ));
    for &(section, bytes, committed) in &v.sections {
        lines.push(format!(
            "census, section {section:#x} of {} MB, {}",
            bytes >> 20,
            if committed { "committed: it can be opened as one heap" } else { "reserved: refused as a heap until it is made with SEC_COMMIT" }
        ));
    }
    for &(start, len, window) in spans {
        #[cfg(feature = "diagnostics")]
        let traced = crate::host::traffic::trace_matches((start, len));
        #[cfg(not(feature = "diagnostics"))]
        let traced = false;
        if window || (len < 64 << 20 && !traced) {
            continue;
        }
        large_buffer_layout(&v, start as usize, len as usize, &mut lines);
        let overlaps = spans.iter().filter(|&&(other, other_len, _)| other < start + len && start < other + other_len);
        let (mut buffers, mut windows) = (0, 0);
        for &(_, _, window) in overlaps {
            if window { windows += 1; } else { buffers += 1; }
        }
        lines.push(format!("census, buffer {start:#x}+{len:#x}: {} other overlapping title buffers and {windows} windows", buffers - 1));
    }
    lines
}

/// Count distinct physically contiguous runs, clipping the first and last
/// views to the requested buffer. Count pages with other virtual aliases.
fn large_buffer_layout(v: &Views, start: usize, len: usize, lines: &mut Vec<String>) {
    let end = start + len;
    let first = v.views.range(..=start).next_back().map_or(start, |(&at, _)| at);
    let mut runs: Vec<(usize, usize, usize, u64)> = Vec::new();
    let (mut mapped, mut aliases, mut backwards) = (0, 0, 0);
    for (&base, &(size, section, section_offset)) in v.views.range(first..end) {
        let (from, to) = (base.max(start), (base + size).min(end));
        if from >= to {
            continue;
        }
        let offset = section_offset + (from - base) as u64;
        let bytes = to - from;
        mapped += bytes;
        let page = offset & !(K64 as u64 - 1);
        aliases += v.pages.range((section, page)..(section, offset + bytes as u64)).filter(|(_, addresses)| addresses.len() > 1).count();
        if let Some((last_start, last_end, last_section, last_offset)) = runs.last_mut() {
            let last_bytes = *last_end - *last_start;
            if *last_section == section {
                if *last_end == from && *last_offset + last_bytes as u64 == offset {
                    *last_end = to;
                    continue;
                }
                backwards += usize::from(offset < *last_offset + last_bytes as u64);
            }
        }
        runs.push((from, to, section, offset));
    }
    let cover = cover_in(&v.views, start, len);
    lines.push(format!(
        "census, buffer {start:#x}+{len:#x}: {cover:?}; mapped={mapped:#x}, unmapped={:#x}, runs={}, backwards={backwards}, aliased page appearances={aliases}",
        len - mapped,
        runs.len(),
    ));
    for &(from, to, section, offset) in runs.iter().take(12) {
        lines.push(format!("census,   VA {from:#x}+{:#x} -> section {section:#x}+{offset:#x}", to - from));
    }
    if runs.len() > 12 {
        lines.push(format!("census,   {} more physical runs", runs.len() - 12));
    }
}

/// With [`probe_level`] 2: one part of the title's own private memory
/// (the start of the biggest such title buffer, 4 MiB at most) is opened
/// for a moment, a buffer placed, 64 KiB read by the GPU and compared
/// with what the CPU reads there (the title may be writing it meanwhile:
/// the count of equal bytes is given), and all of it released. While the
/// heap stands (milliseconds) a `VirtualFree` of the title's on those
/// pages would fail.
fn real_part(spans: &[(u64, u64, bool)]) -> Vec<String> {
    let Some(host) = crate::host::host() else {
        return Vec::new();
    };
    let mut known = Vec::new();
    let found = spans
        .iter()
        .filter(|s| !s.2 && s.1 >= 2 * K64 as u64)
        .filter(|s| kind_of(s.0 as usize, s.1 as usize, &mut known) == 0)
        .max_by_key(|s| s.1);
    let Some(&(start, len, _)) = found else {
        return vec!["the title's memory: no title buffer in private, committed memory to try".to_owned()];
    };
    let at = (start as usize).next_multiple_of(K64);
    let bytes = ((start + len) as usize).saturating_sub(at).min(4 << 20) & !(K64 - 1);
    if bytes == 0 || !private_whole(at, bytes) {
        return vec!["the title's memory: the buffer found holds no whole 64 KiB page that is still committed".to_owned()];
    }
    let mut lines = Vec::new();
    let (set, started) = (working_set_mb(), std::time::Instant::now());
    let opened = open(&host.device, From::Part(at, bytes));
    lines.push(format!(
        "the title's memory, {} KiB at {at:#x} (of the title buffer {start:#x}+{len:#x}): {}; in {:.1} ms; working set {set} -> {} MB",
        bytes >> 10,
        hr(&opened),
        started.elapsed().as_secs_f64() * 1000.0,
        working_set_mb()
    ));
    if let Ok(heap) = &opened {
        let placed = place(&host.device, heap, 0, bytes as u64);
        lines.push(format!("  a buffer placed over it: {}", hr(&placed)));
        if let (Ok(buffer), Ok(mut rig)) = (&placed, Rig::new(&host.device)) {
            let mut before = vec![0u8; K64];
            crate::host::copy_mapped(before.as_mut_ptr(), at as *const u8, K64, false);
            let got = rig.fetch(buffer, 0, K64);
            let mut after = vec![0u8; K64];
            crate::host::copy_mapped(after.as_mut_ptr(), at as *const u8, K64, false);
            match got {
                Ok(got) => {
                    let equal = (0..K64).filter(|&i| got[i] == before[i] || got[i] == after[i]).count();
                    let zeros = got.iter().filter(|&&b| b == 0).count();
                    lines.push(format!(
                        "  the GPU read 64 KiB of the title's own bytes: {equal} of {K64} equal to what the CPU read just before or just after ({zeros} of them zero)"
                    ));
                }
                Err(e) => lines.push(format!("  the GPU's read failed: {e}")),
            }
        }
    }
    lines
}

/// Duplicates the live handle while the mapping registry pins its identity.
/// No D3D call runs while the registry is locked.
fn graphics_section_handle(start: u64) -> Option<(std::os::windows::io::OwnedHandle, u64, usize)> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let v = views();
    let cover = cover_in(&v.views, start as usize, GRAPHICS_BYTES as usize);
    let Cover::Run(section, 0) = cover else {
        tracing::info!(start = format_args!("{start:#x}"), ?cover, "graphics section: expected a contiguous run at section offset zero");
        return None;
    };
    let Some(&(_, section_bytes, true)) = v.sections.iter().find(|&&(handle, bytes, _)| handle == section && bytes == 185 << 20) else {
        tracing::info!(section = format_args!("{section:#x}"), "graphics section: dedicated committed section unavailable");
        return None;
    };
    if v.pages.range((section, 0)..(section, GRAPHICS_BYTES)).any(|(_, addresses)| addresses.len() != 1) {
        tracing::info!(start = format_args!("{start:#x}"), "graphics section: overlapping title aliases");
        return None;
    }
    let mut duplicate = std::ptr::null_mut();
    // SAFETY: section closure removes its registration under VIEWS before closing its handle.
    unsafe {
        let process = GetCurrentProcess();
        if DuplicateHandle(process, section as *mut c_void, process, &mut duplicate, 0, 0, DUPLICATE_SAME_ACCESS) == 0 {
            tracing::warn!(error = %std::io::Error::last_os_error(), "graphics section: section duplication failed");
            return None;
        }
        Some((OwnedHandle::from_raw_handle(duplicate), section_bytes, section))
    }
}

#[cfg(feature = "diagnostics")]
fn graphics_section_probe(spans: &[(u64, u64, bool)]) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    const BYTES: usize = GRAPHICS_BYTES as usize;
    const SAMPLE: usize = 4 << 10;
    const OFFSETS: [usize; 6] = [0, 1 << 20, 32 << 20, 87 << 20, 128 << 20, BYTES - K64];

    // The title relocates this buffer between launches. Its span is unique.
    let mut targets = spans.iter().filter(|&&(start, len, window)| !window && graphics_section_target(start, len));
    let Some(&(start, _, _)) = targets.next().filter(|_| targets.next().is_none()) else {
        tracing::info!("graphics section probe: expected one 174 MiB title buffer below 4 GiB");
        return;
    };
    let Some((handle, section_bytes, _)) = graphics_section_handle(start) else { return };
    let Some(host) = crate::host::host() else {
        tracing::info!("graphics section probe: no host device");
        return;
    };
    struct Alias(mem::MEMORY_MAPPED_VIEW_ADDRESS);
    impl Drop for Alias {
        fn drop(&mut self) {
            // SAFETY: the probe owns this view.
            unsafe { mem::UnmapViewOfFile(self.0) };
        }
    }
    let read = || -> windows::core::Result<()> {
        // SAFETY: the owned duplicate covers the full requested range.
        let view = unsafe { mem::MapViewOfFile(handle.as_raw_handle(), mem::FILE_MAP_READ, 0, 0, BYTES) };
        if view.Value.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        let alias = Alias(view);
        let heap = open(&host.device, From::Section(handle.as_raw_handle() as usize))?;
        let buffer = place(&host.device, &heap, 0, BYTES as u64)?;
        let mut rig = Rig::new(&host.device)?;
        for offset in OFFSETS {
            let snapshot = || -> windows::core::Result<[u8; SAMPLE]> {
                let mut bytes = [0; SAMPLE];
                // SAFETY: the OS copies a fixed sample from our live view to a writable buffer.
                let ok = unsafe {
                    ReadProcessMemory(
                        GetCurrentProcess(),
                        alias.0.Value.cast::<u8>().add(offset).cast(),
                        bytes.as_mut_ptr().cast(),
                        SAMPLE,
                        std::ptr::null_mut(),
                    )
                };
                if ok == 0 { Err(windows::core::Error::from_thread()) } else { Ok(bytes) }
            };
            let before = snapshot()?;
            let gpu = rig.fetch(&buffer, offset as u64, SAMPLE)?;
            let after = snapshot()?;
            let (mut stable, mut stable_mismatches, mut stable_nonzero_matches) = (0, 0, 0);
            for i in 0..SAMPLE {
                if before[i] == after[i] {
                    stable += 1;
                    stable_mismatches += usize::from(gpu[i] != before[i]);
                    stable_nonzero_matches += usize::from(gpu[i] != 0 && gpu[i] == before[i]);
                }
            }
            let gpu_nonzero = gpu.iter().filter(|&&byte| byte != 0).count();
            tracing::info!(offset = format_args!("{offset:#x}"), bytes = SAMPLE, stable, stable_mismatches, stable_nonzero_matches, gpu_nonzero, "graphics section probe: sample");
        }
        Ok(())
    };
    let result = read();
    // SAFETY: the host device remains live through this check.
    let status = unsafe { host.device.GetDeviceRemovedReason() };
    tracing::info!(start = format_args!("{start:#x}"), bytes = BYTES, section_bytes, read = %hr(&result), device = %hr(&status), "graphics section probe: finished");
}

/// Called once a second by the thread that submits, before a submission
/// (`host::sweep`): the optional probe at the first call, and the census
/// (on a thread of its own: it asks Windows about every copy) 30 and 150
/// seconds later when any of the memory diagnostics are enabled.
pub(crate) fn tick() {
    if level() > 0 {
        say();
    }
    let level = probe_level();
    if level == 0 && !census_only() && !graphics_section_probe_on() {
        return;
    }
    static STARTED: AtomicU64 = AtomicU64::new(0);
    static DONE: AtomicU64 = AtomicU64::new(0);
    let now = crate::host::now_ms().max(1);
    let started = match STARTED.compare_exchange(0, now, Ordering::Relaxed, Ordering::Relaxed) {
        Ok(_) if level > 0 => {
            let Some(host) = crate::host::host() else {
                return;
            };
            let mb = std::env::var("VICTORY_INPLACE_PROBE_MB").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(64usize);
            let took = std::time::Instant::now();
            let probe = probe(&host.device, &|| host.video_memory(), mb.min(1024));
            for line in &probe.lines {
                tracing::info!("in place probe: {line}");
            }
            tracing::info!("in place probe: took {:.0} ms", took.elapsed().as_secs_f64() * 1000.0);
            now
        }
        Ok(_) => now,
        Err(started) => started,
    };
    let due = match DONE.load(Ordering::Relaxed) {
        0 => now >= started + 30_000,
        1 => now >= started + 150_000,
        _ => false,
    };
    if due {
        let which = DONE.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            let spans = crate::shadow::spans();
            #[cfg(feature = "diagnostics")]
            if which == 1 && graphics_section_probe_on() {
                graphics_section_probe(&spans);
            }
            for line in census_of(&spans) {
                tracing::info!("in place {line}");
            }
            if which == 0 && probe_level() >= 2 {
                for line in real_part(&spans) {
                    tracing::info!("in place probe: {line}");
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two buffer views use different GPU addresses and map the same VRAM
    /// pages in opposite orders. Writes must follow the backing page.
    fn check_shared_vram_pages(device: &ID3D12Device) {
        use std::mem::ManuallyDrop;

        const PAGE: u64 = 64 << 10;
        let mut rig = Rig::new(device).unwrap();
        let heap_desc = D3D12_HEAP_DESC {
            SizeInBytes: 3 * PAGE,
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
            ..Default::default()
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: the heap description and output are live for the call.
        unsafe { device.CreateHeap(&heap_desc, &mut heap) }.unwrap();
        let heap = heap.unwrap();
        let make_buffer = |pages: [u32; 2]| {
            let mut buffer = None;
            let desc = buffer_desc(2 * PAGE, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
            let first = D3D12_TILED_RESOURCE_COORDINATE::default();
            let tiles = D3D12_TILE_REGION_SIZE { NumTiles: 2, ..Default::default() };
            // SAFETY: both tile indices lie in the live heap. The queue owns
            // the mapping and runs the copies after it in submission order.
            unsafe {
                device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut buffer).unwrap();
                let buffer: ID3D12Resource = buffer.unwrap();
                rig.queue.UpdateTileMappings(
                    &buffer,
                    1,
                    Some(&first),
                    Some(&tiles),
                    &heap,
                    pages.len() as u32,
                    None,
                    Some(pages.as_ptr()),
                    Some([1u32, 1].as_ptr()),
                    D3D12_TILE_MAPPING_FLAG_NONE,
                );
                buffer
            }
        };
        let first = make_buffer([0, 2]);
        let second = make_buffer([2, 0]);
        // SAFETY: both objects are live throughout the fixture.
        let (first_va, second_va) = unsafe { (first.GetGPUVirtualAddress(), second.GetGPUVirtualAddress()) };
        assert_ne!(first_va, second_va);

        let switch = |rig: &mut Rig, before: Option<&ID3D12Resource>, after: &ID3D12Resource| {
            let mut barrier = D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_ALIASING,
                Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                Anonymous: D3D12_RESOURCE_BARRIER_0 {
                    Aliasing: ManuallyDrop::new(D3D12_RESOURCE_ALIASING_BARRIER {
                        pResourceBefore: ManuallyDrop::new(before.cloned()),
                        pResourceAfter: ManuallyDrop::new(Some(after.clone())),
                    }),
                },
            };
            let result = rig.run(|list| {
                // SAFETY: the list and alias resources are live.
                unsafe { list.ResourceBarrier(std::slice::from_ref(&barrier)) };
            });
            // SAFETY: the active union member is Aliasing. Release only the
            // two references cloned for the barrier.
            unsafe {
                let alias = &mut *barrier.Anonymous.Aliasing;
                ManuallyDrop::drop(&mut alias.pResourceBefore);
                ManuallyDrop::drop(&mut alias.pResourceAfter);
            }
            result.unwrap();
        };

        switch(&mut rig, None, &first);
        let mut initial = vec![0x53; 2 * PAGE as usize];
        initial[PAGE as usize..].fill(0x27);
        rig.store(&first, 0, &initial).unwrap();
        rig.shade(first_va + PAGE, false).unwrap();
        switch(&mut rig, Some(&first), &second);
        let written = rig.fetch(&second, 0, 12).unwrap();
        assert_eq!(written[..8], [0x27; 8]);
        assert_eq!(written[8..], [0x4e; 4]);
        assert_eq!(rig.fetch(&second, PAGE, 12).unwrap(), [0x53; 12]);
        rig.shade(second_va + PAGE, false).unwrap();
        switch(&mut rig, Some(&second), &first);
        assert_eq!(rig.fetch(&first, 8, 4).unwrap(), [0xa6; 4]);
        assert_eq!(rig.fetch(&first, PAGE + 8, 4).unwrap(), [0x4e; 4]);
        eprintln!("shader writes followed shared VRAM pages through both buffer addresses");
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter with reserved buffers"]
    fn hardware_buffer_views_share_reordered_vram_pages() {
        check_shared_vram_pages(&hardware_host().device);
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter with sparse reserved buffers"]
    fn hardware_single_reserved_buffer_shares_distant_tiles() {
        const PAGE: u64 = 64 << 10;
        const FAR: u64 = 64 << 30;
        let host = crate::host::host().expect("a D3D12 adapter");
        let device = &host.device;
        let mut rig = Rig::new(device).unwrap();
        let mut limits = D3D12_FEATURE_DATA_GPU_VIRTUAL_ADDRESS_SUPPORT::default();
        let heap_desc = D3D12_HEAP_DESC {
            SizeInBytes: 2 * PAGE,
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
            ..Default::default()
        };
        let desc = buffer_desc(FAR + PAGE, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        let mut heap: Option<ID3D12Heap> = None;
        let mut buffer: Option<ID3D12Resource> = None;
        // SAFETY: the query and creation outputs live through each call; the
        // large buffer reserves virtual space and has only two physical tiles.
        unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_GPU_VIRTUAL_ADDRESS_SUPPORT,
                (&raw mut limits).cast(),
                size_of_val(&limits) as u32,
            ).unwrap();
            eprintln!(
                "GPU virtual address bits: {} per resource, {} per process",
                limits.MaxGPUVirtualAddressBitsPerResource, limits.MaxGPUVirtualAddressBitsPerProcess,
            );
            device.CreateHeap(&heap_desc, &mut heap).unwrap();
            device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut buffer).unwrap();
        }
        let (heap, buffer) = (heap.unwrap(), buffer.unwrap());
        let positions = [0, 1, (FAR / PAGE) as u32]
            .map(|x| D3D12_TILED_RESOURCE_COORDINATE { X: x, ..Default::default() });
        let sizes = [D3D12_TILE_REGION_SIZE { NumTiles: 1, ..Default::default() }; 3];
        let physical = [0, 1, 0];
        let counts = [1, 1, 1];
        // SAFETY: all three virtual tiles are in the reserved buffer. Both
        // physical tiles and the mapping arrays live through the call.
        let address = unsafe {
            rig.queue.UpdateTileMappings(
                &buffer, 3, Some(positions.as_ptr()), Some(sizes.as_ptr()), &heap,
                3, None, Some(physical.as_ptr()), Some(counts.as_ptr()), D3D12_TILE_MAPPING_FLAG_NONE,
            );
            buffer.GetGPUVirtualAddress()
        };
        rig.store(&buffer, 0, &vec![0x27; PAGE as usize]).unwrap();
        rig.store(&buffer, PAGE, &vec![0x53; PAGE as usize]).unwrap();
        rig.shade(address + FAR, false).unwrap();
        assert_eq!(rig.fetch(&buffer, 8, 4).unwrap(), [0x4e; 4]);
        assert_eq!(rig.fetch(&buffer, PAGE + 8, 4).unwrap(), [0x53; 4]);
        rig.store(&buffer, FAR, &vec![0x31; PAGE as usize]).unwrap();
        rig.shade(address, false).unwrap();
        assert_eq!(rig.fetch(&buffer, FAR + 8, 4).unwrap(), [0x62; 4]);
        // SAFETY: prior work is complete. Map the distant offset to the
        // other live tile and order later shader work behind the remap.
        unsafe {
            rig.queue.UpdateTileMappings(
                &buffer, 1, Some(&positions[2]), Some(&sizes[2]), &heap,
                1, None, Some(&1u32), Some(&1u32), D3D12_TILE_MAPPING_FLAG_NONE,
            );
        }
        rig.shade(address + FAR, false).unwrap();
        assert_eq!(rig.fetch(&buffer, PAGE + 8, 4).unwrap(), [0xa6; 4]);
        assert_eq!(rig.fetch(&buffer, 8, 4).unwrap(), [0x62; 4]);
        eprintln!("shader writes followed both offsets 64 GiB apart, then the remapped tile, with 128 KiB of VRAM backing");
    }

    #[cfg(feature = "diagnostics")]
    #[test]
    fn demand_arena_follows_allocator_identity_across_relocation_and_handle_reuse() {
        use super::{
            K64, isolated_demand_alias, title_memory_section, title_memory_section_gone,
            title_memory_view, title_memory_wc_section, views_gone, wc_demand_window,
        };
        let (a, b, alias) = (0x7fd0_1000_0000, 0x7fd0_2000_0000, 0x7fd0_3000_0000);
        let (key, duplicate) = (0x71c5, 0x71c6);
        let (offset, size) = (37 * K64, 3 * K64);
        let locate = || wc_demand_window(offset, size, None).map(|w| (w.arena_base + offset, w.section));

        title_memory_section(key, size as u64, true);
        title_memory_view(a, size, key, 0);
        assert_eq!(locate(), None);
        views_gone(a, size);
        title_memory_section_gone(key);

        title_memory_wc_section(key, a, offset, size);
        assert_eq!(locate(), None);
        title_memory_view(a, size, key, 0);
        assert_eq!(locate(), Some((a, key)));
        assert_eq!(wc_demand_window(offset + K64, size, None), None);
        title_memory_wc_section(duplicate, b, offset, size);
        title_memory_view(b, size, duplicate, 0);
        assert_eq!(locate(), None);
        views_gone(a, size);
        title_memory_section_gone(key);
        assert_eq!(locate(), Some((b, duplicate)));

        title_memory_view(alias, size, duplicate, 0);
        assert!(isolated_demand_alias(b, size).is_none());
        views_gone(alias, size);
        views_gone(b, size);
        title_memory_view(b, size - K64, duplicate, K64 as u64);
        assert_eq!(locate(), None);
        views_gone(b, size - K64);
        title_memory_view(b, size, duplicate, 0);
        title_memory_section(duplicate, size as u64, true);
        assert_eq!(locate(), None);
        views_gone(b, size);
        title_memory_section_gone(duplicate);
    }

    #[cfg(feature = "diagnostics")]
    #[test]
    fn demand_arena_slices_use_the_original_view_and_exclude_aliases() {
        const AT: usize = 0x7fd1_1000_0000;
        const OTHER: usize = 0x7fd1_2000_0000;
        const SECTION: usize = 0x71c7;
        const DUPLICATE: usize = 0x71c8;
        const OFFSET: usize = 53 * K64;
        let prefix = || wc_demand_window(OFFSET, 2 * K64, Some((OFFSET, 2 * K64)));
        let sibling = || wc_demand_window(OFFSET + 2 * K64, K64 + 4, Some((OFFSET + 2 * K64, K64)));
        title_memory_wc_section(SECTION, AT, OFFSET, 3 * K64);
        title_memory_view(AT, 3 * K64, SECTION, 0);
        let first = prefix().unwrap();
        assert_eq!((first.arena_base + OFFSET, first.section_offset), (AT, 0));
        let second = sibling().unwrap();
        assert_eq!((second.section, second.section_offset), (SECTION, (2 * K64) as u64));
        assert_eq!(wc_demand_window(OFFSET, 2 * K64, None), None);

        title_memory_view(OTHER, K64, SECTION, (2 * K64) as u64);
        assert_eq!(sibling(), None);
        assert_eq!(prefix(), Some(first));
        views_gone(OTHER, K64);
        title_memory_wc_section(DUPLICATE, OTHER, OFFSET + 2 * K64, K64);
        title_memory_view(OTHER, K64, DUPLICATE, 0);
        assert_eq!(sibling(), None);
        views_gone(OTHER, K64);
        title_memory_section_gone(DUPLICATE);

        views_gone(AT + K64, K64);
        title_memory_view(AT, 2 * K64, SECTION, 0);
        title_memory_view(AT + 2 * K64, K64, SECTION, (2 * K64) as u64);
        assert_eq!(prefix(), None);
        assert_eq!(sibling(), None);
        views_gone(AT, 3 * K64);
        title_memory_view(AT, 3 * K64, SECTION, 0);
        assert_eq!(prefix(), None);
        views_gone(AT, 3 * K64);
        title_memory_section_gone(SECTION);

        title_memory_wc_section(SECTION, AT, OFFSET, 3 * K64);
        title_memory_view(AT, 3 * K64, SECTION, 0);
        assert_ne!(prefix().unwrap(), first);
        views_gone(AT, 3 * K64);
        title_memory_section_gone(SECTION);
    }

    /// Views as the runtime tells them: a range inside one view, or over
    /// views that continue each other in one section, is one run; over
    /// views from elsewhere it is scattered; over a gap it has holes.
    #[test]
    fn the_views_say_how_much_of_a_range_is_there() {
        const K64: usize = 64 << 10;
        // Addresses nothing has: only the record is asked.
        let at = 0x7ff1_0000_0000_usize;
        for (block, blocks) in [(0, 1), (1, 1), (4, 2)] {
            super::title_memory_view(at + block * K64, blocks * K64, 7, 0);
        }
        let shown = |from: usize, len: usize| super::shown_bytes(at + from, len);
        assert_eq!(shown(0, 8 * K64), Some(4 * K64 as u64));
        assert_eq!(shown(100, K64), Some(K64 as u64));
        assert_eq!(shown(K64 + 100, 2 * K64), Some(K64 as u64 - 100));
        assert_eq!(shown(5 * K64 + 1, 10), Some(10));
        assert_eq!(shown(2 * K64, 2 * K64), None);
        assert_eq!(shown(6 * K64, 2 * K64), None);
        // The same as runs: views that touch are one, cut to the range.
        let runs = |from: usize, len: usize| super::shown_runs(at + from, len);
        assert_eq!(runs(0, 8 * K64), vec![(at, 2 * K64), (at + 4 * K64, 2 * K64)]);
        assert_eq!(runs(100, K64), vec![(at + 100, K64)]);
        assert_eq!(runs(5 * K64 + 1, 10), vec![(at + 5 * K64 + 1, 10)]);
        assert_eq!(runs(2 * K64, 2 * K64), vec![]);
        super::views_gone(at + K64, K64);
        assert_eq!(shown(0, 2 * K64), Some(K64 as u64));
        assert_eq!(runs(0, 2 * K64), vec![(at, K64)]);
        super::views_gone(at, 8 * K64);
        assert_eq!(shown(0, 8 * K64), None);
    }

    /// (coder K) A page shown at two addresses is shown twice at both until one view goes.
    #[test]
    fn pages_shown_twice_are_known_at_every_address() {
        const K64: usize = 64 << 10;
        let (a, b) = (0x7ff2_0000_0000_usize, 0x7ff3_0000_0000_usize);
        super::title_memory_view(a, 2 * K64, 4242, 0);
        assert!(!super::shown_twice(a / K64, a / K64 + 2));
        super::title_memory_view(b, K64, 4242, K64 as u64);
        assert!(!super::shown_twice(a / K64, a / K64 + 1));
        assert!(super::shown_twice(a / K64 + 1, a / K64 + 2) && super::shown_twice(b / K64, b / K64 + 1));
        super::views_gone(b, K64);
        assert!(!super::shown_twice(a / K64, a / K64 + 2) && !super::shown_twice(b / K64, b / K64 + 1));
        super::views_gone(a, 2 * K64);
    }

    #[test]
    fn views_say_what_one_placed_buffer_could_show() {
        let mut views = BTreeMap::new();
        let at = 0x7_0000_0000usize;
        views.insert(at, (4 * K64, 9, 16 * K64 as u64));
        // Continues the first in the section.
        views.insert(at + 4 * K64, (2 * K64, 9, 20 * K64 as u64));
        // Follows in address, from elsewhere in the section.
        views.insert(at + 6 * K64, (K64, 9, 3 * K64 as u64));
        // After a gap of one page.
        views.insert(at + 8 * K64, (K64, 9, 4 * K64 as u64));
        assert_eq!(cover_in(&views, at + K64, 2 * K64), Cover::Run(9, 17 * K64 as u64));
        assert_eq!(cover_in(&views, at + K64, 5 * K64), Cover::Run(9, 17 * K64 as u64));
        assert_eq!(cover_in(&views, at, 7 * K64), Cover::Scattered);
        assert_eq!(cover_in(&views, at + 6 * K64, 3 * K64), Cover::Holes);
        assert_eq!(cover_in(&views, at + 7 * K64, K64), Cover::None);
        assert_eq!(cover_in(&views, at - K64, 2 * K64), Cover::None);
    }

    /// What the runtime forgets when memory is mapped anew.
    #[test]
    fn remapped_memory_forgets_its_views() {
        let at = 0x7_4000_0000usize;
        title_memory_view(at, 4 * K64, 77, 0);
        title_memory_view(at + 4 * K64, K64, 77, 4 * K64 as u64);
        assert_eq!(cover(at, 5 * K64), Cover::Run(77, 0));
        // One page inside the first view goes: the whole view is forgotten
        // (the runtime maps and tells again what stays of it).
        views_gone(at + K64, K64);
        assert_eq!(cover(at, K64), Cover::None);
        assert_eq!(cover(at + 4 * K64, K64), Cover::Run(77, 4 * K64 as u64));
        views_gone(at + 4 * K64, K64);
        assert_eq!(cover(at + 4 * K64, K64), Cover::None);
    }

    /// Only private memory committed whole, read-write, is taken for a part.
    #[test]
    fn only_private_memory_committed_whole_is_a_part() {
        // SAFETY: an allocation of the test's own.
        unsafe {
            let base = mem::VirtualAlloc(std::ptr::null(), 8 * K64, mem::MEM_RESERVE, mem::PAGE_NOACCESS).cast::<u8>();
            assert!(!base.is_null());
            assert!(!private_whole(base as usize, K64), "reserved only");
            mem::VirtualAlloc(base.cast(), 4 * K64, mem::MEM_COMMIT, mem::PAGE_READWRITE);
            assert!(private_whole(base as usize, 4 * K64));
            assert!(private_whole(base as usize + K64, 2 * K64));
            assert!(!private_whole(base as usize, 5 * K64), "reaches into the reserved half");
            let mut old = 0;
            mem::VirtualProtect(base.cast(), K64, mem::PAGE_READONLY, &mut old);
            assert!(!private_whole(base as usize, 2 * K64), "a guarded page");
            mem::VirtualFree(base.cast(), 0, mem::MEM_RELEASE);
        }
    }

    pub(crate) fn warp() -> Option<ID3D12Device> {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Dxgi::*;
        // SAFETY: plain DXGI queries and device creation on the software
        // adapter; a card is never opened.
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
            let adapter: IDXGIAdapter = factory.EnumWarpAdapter().ok()?;
            let desc = adapter.cast::<IDXGIAdapter1>().ok()?.GetDesc1().ok()?;
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0 {
                return None;
            }
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).ok()?;
            device
        }
    }

    /// See whether a single heap can pin adjacent views of out-of-order
    /// section offsets. The title could keep its own mappings while a GPU
    /// buffer uses such an alias, without moving or copying its pages.
    fn probe_scattered_view_import(device: &ID3D12Device) {
        let mut rig = Rig::new(device).unwrap();
        const OFFSETS: [usize; 3] = [5 * K64, K64, 9 * K64];
        const BYTES: usize = OFFSETS.len() * K64;
        // SAFETY: all views, offsets and placeholder ranges below are our own.
        unsafe {
            let process = windows_sys::Win32::System::Threading::GetCurrentProcess();
            let handle = mem::CreateFileMappingW(
                windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE,
                std::ptr::null(),
                mem::PAGE_READWRITE | mem::SEC_RESERVE,
                0,
                (10 * K64) as u32,
                std::ptr::null(),
            );
            assert!(!handle.is_null(), "create the reserved section");
            let base = mem::VirtualAlloc2(
                process,
                std::ptr::null(),
                BYTES,
                mem::MEM_RESERVE | mem::MEM_RESERVE_PLACEHOLDER,
                mem::PAGE_NOACCESS,
                std::ptr::null_mut(),
                0,
            ).cast::<u8>();
            assert!(!base.is_null(), "reserve the adjacent view addresses");
            for (i, offset) in OFFSETS.into_iter().enumerate() {
                let at = base.add(i * K64).cast();
                if i + 1 < OFFSETS.len() {
                    assert_ne!(mem::VirtualFree(at, K64, mem::MEM_RELEASE | mem::MEM_PRESERVE_PLACEHOLDER), 0);
                }
                let view = mem::MapViewOfFile3(handle, process, at, offset as u64, K64, mem::MEM_REPLACE_PLACEHOLDER, mem::PAGE_READWRITE, std::ptr::null_mut(), 0);
                assert_eq!(view.Value, at, "map page at section offset {offset:#x}");
                assert_eq!(mem::VirtualAlloc(at, K64, mem::MEM_COMMIT, mem::PAGE_READWRITE), at, "commit the viewed page");
                std::ptr::write_bytes(base.add(i * K64), (i + 1) as u8, K64);
            }
            let single = open(device, From::Part(base as usize, K64));
            eprintln!("reserved section, single mapped view: {}", hr(&single));
            if let Ok(heap) = &single {
                let resource = place(device, heap, 0, K64 as u64).unwrap();
                assert_eq!(rig.fetch(&resource, 0, 4).unwrap(), [1; 4]);
            }
            drop(single);
            let adjacent = open(device, From::Part(base as usize, BYTES));
            eprintln!("reserved section, three adjacent views of scattered pages: {}", hr(&adjacent));
            if let Ok(heap) = &adjacent {
                let resource = place(device, heap, 0, BYTES as u64).unwrap();
                let read = rig.fetch(&resource, 0, BYTES).unwrap();
                for (i, page) in read.chunks_exact(K64).enumerate() {
                    assert!(page.iter().all(|&b| b == (i + 1) as u8), "GPU read from scattered view {i}");
                }
                rig.store(&resource, (2 * K64 - 4) as u64, &[0x3d; 8]).unwrap();
                for offset in OFFSETS[1..].iter().copied() {
                    let alias = mem::MapViewOfFile(handle, mem::FILE_MAP_READ, 0, offset as u32, K64);
                    assert!(!alias.Value.is_null());
                    let offset_in_view = if offset == OFFSETS[1] { K64 - 4 } else { 0 };
                    assert!(same(alias.Value.cast::<u8>().add(offset_in_view), &[0x3d; 4]));
                    assert_ne!(mem::UnmapViewOfFile(alias), 0);
                }
                eprintln!("scattered GPU reads and a write across the view boundary matched both CPU aliases");
            }
            drop(adjacent);
            device.GetDeviceRemovedReason().expect("device remained available after the view import");
            for i in 0..OFFSETS.len() {
                assert_ne!(mem::UnmapViewOfFile(mem::MEMORY_MAPPED_VIEW_ADDRESS { Value: base.add(i * K64).cast() }), 0);
            }
            assert_ne!(windows_sys::Win32::Foundation::CloseHandle(handle), 0);
        }
    }

    /// The probe, whole, on the software adapter: the same calls the card
    /// gets. The runtime's and the kernel's rules hold there; the card's
    /// driver is what a run with `VICTORY_INPLACE_PROBE=1` adds.
    #[test]
    fn warp_probe_opens_title_like_memory_and_the_gpu_sees_its_bytes() {
        let _turn = crate::indirect::tests::warp_turn();
        let Some(device) = warp() else { return };
        if device.cast::<ID3D12Device13>().is_err() {
            eprintln!("no ID3D12Device13 here: parts of an allocation cannot be opened");
            return;
        }
        let probe = probe(&device, &|| None, 4);
        for line in &probe.lines {
            eprintln!("in place probe: {line}");
        }
        assert!(probe.part_reads, "the GPU reads private memory in place");
        assert!(probe.part_writes, "GPU writes land in private memory");
        assert!(probe.section_reads && probe.section_writes, "a committed section in place");
        assert!(probe.section_outlives_views, "the section's heap does not depend on views");
        assert!(probe.section_atomic_remap, "a remapped view keeps shader atomics on the selected backing pages");
        assert!(probe.reserved_section_refused, "a reserved section is refused");
        probe_scattered_view_import(&device);
    }

    /// Runs the same synthetic mapping checks on the selected hardware.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter"]
    fn hardware_probe_title_like_memory() {
        let host = crate::host::host().expect("a D3D12 adapter");
        let result = probe(&host.device, &|| host.video_memory(), 4);
        for line in result.lines {
            eprintln!("in place probe: {line}");
        }
        // SAFETY: queries the state of the live device without modifying it.
        unsafe { host.device.GetDeviceRemovedReason() }.expect("device remained available after the mapping probe");
        if result.section_outlives_views {
            assert!(result.section_atomic_remap, "committed-section GPU atomics must distinguish the two mappings");
        }
        if host.device.cast::<ID3D12Device13>().is_ok() {
            probe_scattered_view_import(&host.device);
        }
    }

    /// Stage 1's own call on the software adapter: a title buffer that
    /// begins and ends off the 64 KiB lines is placed over its pages, the
    /// GPU reads the buffer's bytes at the offset the views use, and its
    /// write lands at the title's address. Memory that is not committed
    /// whole is turned down without asking the host.
    #[test]
    fn warp_a_title_buffer_in_place_shows_its_bytes_at_its_offset() {
        let _turn = crate::indirect::tests::warp_turn();
        let Some(device) = warp() else { return };
        if device.cast::<ID3D12Device13>().is_err() {
            return;
        }
        // SAFETY: an allocation of the test's own.
        unsafe {
            let base = mem::VirtualAlloc(std::ptr::null(), 8 * K64, mem::MEM_RESERVE | mem::MEM_COMMIT | MEM_WRITE_WATCH, mem::PAGE_READWRITE).cast::<u8>();
            let (start, len) = (base as u64 + K64 as u64 + 0x1230, 2 * K64 as u64 + 5);
            let placed = place_part(&device, start, len).unwrap_or_else(|e| panic!("not placed: {e:?}"));
            assert_eq!(placed.bias, 0x1230);
            assert_eq!(placed.gpu, placed.buffer.GetGPUVirtualAddress() + 0x1230);
            assert_eq!(placed.buffer.GetDesc().Width, 3 * K64 as u64, "the pages that hold the buffer");
            let mut rig = Rig::new(&device).unwrap();
            fill(start as *mut u8, len as usize, 7);
            let got = rig.fetch(&placed.buffer, placed.bias, len as usize).unwrap();
            assert!(same(start as *const u8, &got), "the GPU reads the title buffer's bytes");
            rig.store(&placed.buffer, placed.bias + 16, &[0xa5; 64]).unwrap();
            assert!(same((start + 16) as *const u8, &[0xa5; 64]), "the GPU's write is at the title's address");
            drop(placed);
            // Half of it decommitted: turned down, the host not asked.
            // The heap lets go of the pages a moment after its last
            // reference, if the adapter is busy with other tests' work.
            let gone = (0..500).any(|_| {
                let done = mem::VirtualFree(base.add(2 * K64).cast(), K64, mem::MEM_DECOMMIT) != 0;
                if !done {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                done
            });
            assert!(gone, "the heap keeps the pages");
            assert!(matches!(place_part(&device, start, len), Err(None)));
            mem::VirtualFree(base.cast(), 0, mem::MEM_RELEASE);
        }
    }

    /// The census names each kind of memory.
    #[test]
    fn census_tells_private_memory_from_views() {
        // SAFETY: an allocation of the test's own.
        unsafe {
            let base = mem::VirtualAlloc(std::ptr::null(), 8 * K64, mem::MEM_RESERVE | mem::MEM_COMMIT, mem::PAGE_READWRITE) as u64;
            let view = 0x7_8000_0000u64;
            title_memory_view(view as usize, 2 * K64, 5, 0);
            title_memory_view(view as usize + 2 * K64, K64, 5, 9 * K64 as u64);
            let lines = census_of(&[(base, 2 * K64 as u64, false), (base + 4 * K64 as u64, K64 as u64, true), (view, K64 as u64, true), (view, 3 * K64 as u64, false)]);
            let text = lines.join("\n");
            assert!(text.contains("census, title buffers: 2 of"), "{text}");
            assert!(text.contains("census,   private, committed whole (a part can be opened): 1 of"), "{text}");
            assert!(text.contains("census,   view memory, scattered pages: 1 of"), "{text}");
            assert!(text.contains("census,   view memory, one run of a section (one placed buffer): 1 of"), "{text}");
            let mut layout = Vec::new();
            large_buffer_layout(&views(), view as usize + K64 / 2, 2 * K64, &mut layout);
            assert!(layout[0].contains("Scattered; mapped=0x20000, unmapped=0x0, runs=2"), "{layout:?}");
            assert!(layout[1].ends_with("+0x18000 -> section 0x5+0x8000"), "{layout:?}");
            assert!(layout[2].ends_with("+0x8000 -> section 0x5+0x90000"), "{layout:?}");
            views_gone(view as usize, 3 * K64);
            mem::VirtualFree(base as *mut c_void, 0, mem::MEM_RELEASE);
        }
    }
}
