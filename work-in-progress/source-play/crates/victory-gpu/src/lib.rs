//! D3D12.X on host D3D12.
//!
//! D3D12.X records commands from code inlined into the title, which writes
//! packets into the command list while its put pointer is below a limit and
//! calls the list's method otherwise. Our lists keep the limits at zero, so
//! every command arrives here as a call, to be run on host D3D12. The
//! title's GPU addresses are CPU addresses (console memory is unified).
//!
//! [`device`] is the device object titles create, [`dxgi`] its adapter side,
//! [`resource`] heaps and resources, [`fence`] fences, [`queue`] command
//! queues, [`list`] command allocators and lists, [`descriptor`]
//! descriptor heaps, [`root`] root signatures, [`query`] query heaps,
//! [`signature`] command signatures, [`pipeline`] pipeline states,
//! [`frame`] frame pacing, [`object`] what all console graphics objects
//! share, [`console`] which console model the title sees. Planned:
//! `present` (swap chain).

#[cfg(windows)]
mod ambient;
#[cfg(all(windows, feature = "frame-capture"))]
mod capture;
#[cfg(windows)]
mod compose;
pub mod console;
#[cfg(all(windows, feature = "diagnostics"))]
mod copystat;
mod alloc_pick; // (fox port round 1) VICTORY_ALLOC=mimalloc, release and diagnostics builds
mod copystep; // (coder W) VICTORY_REFRESH_ACCOUNT=1 (per-copy refresh account)
#[cfg(all(windows, feature = "diagnostics"))]
mod faultbook;
#[cfg(windows)]
mod chainprio; // VICTORY_CHAIN_PRIORITY
#[cfg(all(windows, feature = "diagnostics"))]
mod crit; // critical-thread investigation: VICTORY_CRIT_METER, VICTORY_CRIT_PRIO/MMCSS/ISO
#[cfg(all(windows, feature = "diagnostics"))]
pub mod crittrace; // serial-stages investigation: VICTORY_CRIT_TRACE (per-frame critical-path trace)
// (Engineer R) VICTORY_REFCLASS=1: the refreshes and the card copies by class of title memory (diagnostics builds).
#[cfg(windows)]
mod refclass;
// (R2) VICTORY_TEX_CENSUS=1: texture refreshes that read title memory, by memory and outcome (diagnostics builds).
#[cfg(all(windows, feature = "diagnostics"))]
mod texcensus;
#[cfg(all(windows, feature = "diagnostics"))]
pub mod threadmeter; // processor budget: VICTORY_THREAD_METER (every thread), job/sync meter counters
#[cfg(all(windows, feature = "diagnostics"))]
mod tprof; // (engineer TP1) VICTORY_TPROF=1: the translating threads' time by kind of list call
#[cfg(windows)]
mod pooltable; // the title's constant page pool, read from its own globals
// (U2, upload hooks item 2) VICTORY_CB_PLACE=verify|1: the title's constant blocks 256-aligned, bound in place.
#[cfg(windows)]
mod cbplace;
#[cfg(windows)]
pub mod ledger; // VICTORY_LEDGER=verify|1: exempt memory told by its writers, not guarded or asked
#[cfg(windows)]
mod cores;
pub mod descriptor;
pub mod device;
// (Engineer DL1) VICTORY_DLSS=quality: NVIDIA DLSS Super Resolution in place of the title's FidelityFX upscaling.
#[cfg(windows)]
pub mod dlss;
#[cfg(windows)]
mod draw;
pub mod dxgi;
pub mod fence;
pub mod frame;
pub mod stepclock; // (lead) VICTORY_STEP_CLOCK_MS: a test clock that steps a frame the title presents
pub mod chunks; // (fox port A) F21 arena chunk meter (VICTORY_CHUNK_METER)
#[cfg(windows)] pub mod framelog; // (fox port A) frame log, VICTORY_FRAME_LOG
pub mod hangwatch; // (fox port A) VICTORY_HANG_WATCH_S
#[cfg(all(windows, feature = "diagnostics"))]
mod drvmeter; // (engineer I3) VICTORY_DRIVER_SLOW_MS: slow D3D12 calls, timed through the runtime's tables
mod listpool; // (engineer F) VICTORY_LIST_BUFFER_POOL: a list's per-copy buffers kept by size, not made each frame
pub mod lockmeter; // (coder H) F23 engine buffer lock meter (VICTORY_LOCK_METER)
pub mod knownwrites; // (coder J) own dirty ledger for buffer copies (VICTORY_KNOWN_WRITES=verify|1)
pub mod hlehooks; // (fox port A) runtime notes with no fox GPU function yet (title_memory_unmapped)
#[cfg(windows)] pub mod shell; // (fox port A) caption text and the game's logo icons
#[cfg(all(windows, feature = "diagnostics"))]
mod book;
#[cfg(all(windows, feature = "diagnostics"))]
mod holders; // (fox F) VICTORY_HOLDERS: which buffer of ours lies where in the PC's memory
#[cfg(windows)]
mod host;
#[cfg(windows)]
mod indirect;
#[cfg(windows)]
mod inplace;
#[cfg(windows)]
mod land;
pub mod list;
pub mod object;
pub mod pipeline;
#[cfg(windows)]
mod picked;
#[cfg(windows)]
mod pool;
#[cfg(all(windows, feature = "diagnostics"))]
mod popwatch;
#[cfg(windows)]
mod primitive;
pub mod query;
pub mod queue;
#[cfg(all(windows, feature = "diagnostics"))]
pub mod replay;
#[cfg(windows)]
mod residency;
pub mod resource;
pub mod root;
#[cfg(windows)]
mod safecopy;
#[cfg(windows)]
mod sampler;
#[cfg(windows)]
pub mod shader_cache;
#[cfg(windows)]
mod memory;
#[cfg(windows)]
mod shadow;
#[cfg(windows)]
pub mod sections; // (engineer R3) card memory by physical section: VICTORY_SECTION_CENSUS, VICTORY_SECTION_CARD
// (Fox T) VICTORY_REFRESH_STALE=verify: the stale-page refresh's verify harness (W's hook calls it)
mod stalecheck;
// (Fox T) VICTORY_NAN_METER=1: NaNs and infinities counted per program where they are stored
#[cfg(feature = "diagnostics")]
mod nanmeter;
#[cfg(windows)]
mod tiles;
pub mod signature;
mod switch;
#[cfg(all(windows, feature = "diagnostics"))]
mod ab;
// (Round 22) VICTORY_THIN_KEEP, VICTORY_HASH_WORDS, VICTORY_BUFFER_VIEW_CACHE, VICTORY_RETIRE_BATCH and their meters.
#[cfg(windows)]
mod round22;
// (Round 23) Fox ports, round 2: VICTORY_SPARE_BATCH, VICTORY_FRESH_OPEN, VICTORY_HEAP_SYNC_AT_SUBMIT,
// VICTORY_ASK_HOLD_PAGES, VICTORY_BURY_ASIDE, VICTORY_SAMPLER_ORDER, VICTORY_THIN_BAKE and their meters.
#[cfg(windows)]
mod round23;
// (Round 24) VICTORY_CLEAN_COUNT, VICTORY_REFRESH_TAIL and their meters (fault-sitesound24-refresh-notes.md).
mod round24;
// (Round 23, foxhound heap_marks.rs) VICTORY_HEAP_SYNC_AT_SUBMIT.
#[cfg(windows)]
mod heap_marks;
#[cfg(windows)]
mod tdr;
#[cfg(windows)]
mod texture;
// (Engineer D1) VICTORY_TEX_AHEAD: the texture pass's recheck prints made ahead; VICTORY_TEX_AHEAD_SPLIT.
#[cfg(windows)]
mod tex_ahead;
// (Engineer D2) VICTORY_TEX_PASS_PAR: the texture pass's host textures and same-bytes reads made by its helpers.
#[cfg(windows)]
mod tex_par;
pub mod timeline;
#[cfg(windows)]
pub mod titlewrite;
#[cfg(windows)]
mod upload;
#[cfg(windows)]
mod watch;
// (Round 27) VICTORY_WC_READ_CENSUS=1: who reads the wc arena on the CPU (diagnostics builds).
#[cfg(windows)]
mod wcread;
// (Round 27) VICTORY_WC_INPLACE=verify|1: the wc arena in the card's memory (verify built; 1 refused, fail closed).
#[cfg(windows)]
mod wcinplace;
#[cfg(windows)]
pub use wcinplace::arena_allocation as wc_inplace_arena;
// (Round 28B) Whether an address lies in the in-place arena handed to the title (`VICTORY_WC_INPLACE=1`).
#[cfg(windows)]
pub use wcinplace::owns as wc_inplace_owns;
#[cfg(windows)]
pub mod loadmeter; // (coder G) VICTORY_LOAD_READ_METER
#[cfg(windows)]
pub mod pagekinds; // (coder G) VICTORY_PAGE_KINDS (F24/F25)
#[cfg(windows)]
mod texback;
// (Engineer T) VICTORY_TEX_TOLD=verify|1: textures told changed at the write, not discovered.
#[cfg(windows)]
mod textold;
// (Engineer T) VICTORY_WC_TEXTURE_RACE=1: the in-place arena's uploads over card texels and reads ahead of their bytes.
#[cfg(all(windows, feature = "diagnostics"))]
mod texrace;

/// (Engineer T, `VICTORY_TEX_TOLD`) DirectStorage put a request's bytes at `[at, at + len)` (they are in; the status
/// entry the title polls is not written yet); `all_views`: the caller tells every address that shows them.
#[cfg(windows)]
pub fn dstorage_wrote(at: usize, len: usize, all_views: bool) {
    textold::told_at(at, len, textold::S_DS, all_views);
}

/// (Engineer T) DirectStorage finished a request of `bytes` (its destination's size), for the census.
#[cfg(windows)]
pub fn dstorage_done(bytes: usize) {
    textold::ds_done(bytes);
}
// (Fox port C2) F11 texture detail meter (VICTORY_TEXTURE_DETAIL, off by default).
#[cfg(all(windows, feature = "diagnostics"))]
mod texdetail;

#[cfg(windows)]
pub use host::{finish_present_trace, on_failure};

/// Whether `switch` is on now, if it is one of those `VICTORY_AB` turns on and
/// off while the title runs (`ab`).
#[cfg(all(windows, feature = "diagnostics"))]
pub fn switched(switch: &str) -> Option<bool> {
    ab::pick(switch)
}

/// What the frame is at (`copystat::phase`), for the sampling profiler.
#[cfg(all(windows, feature = "diagnostics"))]
pub fn frame_phase() -> u32 {
    copystat::phase()
}
#[cfg(windows)]
pub use inplace::{title_memory_freeing, title_memory_section, title_memory_section_gone, title_memory_view, title_memory_wc_section};
pub use host::demand::{physical_access as demand_physical_access, physical_pages_used as demand_physical_pages_used};
#[cfg(windows)]
pub use shadow::title_memory_write_combined;
#[cfg(windows)]
pub use watch::{
    kernel_writing, title_memory_allocated, title_memory_freed, title_memory_reading, title_memory_remapped,
    Remapping, title_memory_remapping, title_memory_remapping_in, remap_notes_take, title_memory_splitting, title_memory_unmapping, title_memory_written,
};
// (V2, `VICTORY_SOFT_VIEWS`) Views of the page-mapping copies kept in the runtime's books alone.
#[cfg(windows)]
pub use watch::{
    SOFT_BY_OUR_FAULT, SOFT_BY_OUR_WRITE, SOFT_BY_TITLE_CALL, SOFT_BY_TITLE_FAULT, SoftViews, soft_make_real, soft_view_counts,
    soft_view_gone, soft_view_noted, soft_view_real, soft_view_would, use_soft_views,
};
#[cfg(windows)]
pub use lockmeter::kernel_will_write; // (coder H) watch::writing, noted for the F23 meter first
