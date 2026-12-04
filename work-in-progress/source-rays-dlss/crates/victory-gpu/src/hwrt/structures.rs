//! (RT2, hardware ray tracing, step 1b) Host DXR structures built beside the title's own builder, behind
//! `VICTORY_HW_RT=1` (`fault-sites\ray-tracing-work.md`, RT2b H4c). Nothing reads them yet (step 1c lifts a trace
//! program onto them); the title's builder and the software walk run as before.
//!
//! - At each call of the builder (`bvhcalls`), after the real call: what the call asks is copied (build descs,
//!   geometry descs, a top level's instance descs) and put into the title's list at that place as an op of ours
//!   (`crate::list::host_op`: run now, or there when the thin stream is replayed), so it runs after the builder's own
//!   dispatches and after the skinning before them, in the title's order.
//! - Bottom levels: float vertices in title buffers (the characters, skinned every frame) are copied on the card into a
//!   buffer of ours by a pass that makes positions that are not finite or past 1e10 NaN (an inactive triangle);
//!   quantised vertices (format 16) are decoded on the CPU; indices (meshlet-packed 53, R16, R32) are decoded or read
//!   on the CPU, a triangle naming a vertex at or past `VertexCount` becoming `0,0,0`; decoded buffers are cached by
//!   address. A geometry that cannot be given stays in its place as an inactive one (3 NaN vertices), so geometry
//!   indices stay the title's. Refits (`PERFORM_UPDATE`) update the host structure in place when its shape is the
//!   same. Compaction copies name the same host structure at the copy's address.
//! - Top levels: the instance descs as the title passed them, each structure address replaced on the CPU by the host
//!   one; an instance whose host structure is not there, or was made less than [`READY`] frames ago, gets mask 0
//!   over a placeholder.
//! - Structures live in arenas of ours ([`ARENA`]); a region replaced or not named for [`IDLE`] frames goes back
//!   after [`AGAIN`] frames.
//!
//! The safety rules at each build (indices clamped, positions not finite or past 1e10 made NaN, an inactive geometry
//! kept in place, a placeholder for instances without a structure) are Darner's (`hwrt.rs`, after mrvdkpro/
//! VIctory-NativeRT and akimfomin/VIctory-NVIDIA-Lab; GPL-3.0); the meshlet and quantised layouts were checked in
//! `XboxBvhBuilder.dll` (`LoadTriangles`, ray-tracing-work.md H4c-0). Written anew for this tree.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Interface, s};

use super::{ALLOW_UPDATE, INSTANCE, MESHLET, PERFORM_UPDATE, QUANT24, Triangles, geometry_descs, triangles};
use crate::bvhcalls::{dword, qword};

/// (RT4, round 2u) `bvhcalls::title` timed: the part of our host work spent reading title memory (the working-set
/// check and the copy), wherever in this file it is read (Darner PR 23's question: is reading the title's BLAS inputs
/// what costs; theirs made host views, ours does not).
fn title(at: u64, len: usize) -> Option<Vec<u8>> {
    let started = std::time::Instant::now();
    let read = crate::bvhcalls::title(at, len);
    add(C_TITLE_US, started.elapsed().as_micros() as u64);
    read
}
use crate::host::HostList;

/// Whether everything is built now (see [`full`]): `VICTORY_HW_RT=1`, and in an A/B run (`VICTORY_AB=<s>,VICTORY_HW_RT`) only in
/// its phases with the switch on.
pub(crate) fn building() -> bool {
    super::on() && crate::ab::pick("VICTORY_HW_RT") != Some(false)
}

/// Bytes of one arena of structures; a structure past it gets one of its own size. (RT4, round 2p: 16 MB, was 64:
/// smaller arenas empty more often and go back to the card.)
const ARENA: u64 = 16 << 20;
/// (RT4, round 2p) Arena bytes beyond the held ones we keep before an arena is emptied by moving its structures.
const DRAIN_SLACK: u64 = 64 << 20;
/// (RT4, round 2r) Scans of an arena being emptied that find nothing to move before it is passed over (a region in it
/// that cannot move: shared by a copy of the title's, or the like): rt-hwx6-prison stuck on one for the whole run.
const DRAIN_IDLE_SCANS: u32 = 3;
/// (RT4, round 2s) Frames between two scans of the arena being emptied (was 16: rt-hwx9-prison moved 0.09 structures a
/// frame while 73 arenas of 16 MB held 333 MB).
const DRAIN_EVERY: u64 = 4;

/// (RT4, round 2r) `VICTORY_HW_RT_LOW_RESIDENCY=1` (default off): our arenas and pooled card buffers are made with the
/// lowest residency priority, so that near the card's budget the system moves ours out first, not the title's
/// (Series X: the title's card time went ~4x whenever the card came within ~100 MB of the budget, H8.22).
fn low_residency_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HW_RT_LOW_RESIDENCY").is_some_and(|v| v == "1"))
}

fn low_residency(device: &ID3D12Device, buffer: &ID3D12Resource) {
    if !low_residency_on() {
        return;
    }
    let (Ok(d1), Ok(pageable)) = (device.cast::<ID3D12Device1>(), buffer.cast::<ID3D12Pageable>()) else { return };
    let objects = [Some(pageable)];
    let priorities = [D3D12_RESIDENCY_PRIORITY_MINIMUM];
    // SAFETY: one live object and its priority.
    if unsafe { d1.SetResidencyPriority(1, objects.as_ptr(), priorities.as_ptr()) }.is_ok() {
        add(C_LOW_RESIDENCY, 1);
    }
}
/// A structure is named by top levels only once its first build is this many frames old (its list may not have run).
const READY: u64 = 3;
/// A region given back is used again only after this many frames.
const AGAIN: u64 = 8;
/// (RT4, round 2l) A pooled buffer given back is used again after this many frames (the list that used it keeps it
/// alive until its reset whatever the pool does), and one idle for POOL_IDLE frames goes.
const POOL_AGAIN: u64 = 4;
const POOL_IDLE: u64 = 300;
/// (RT4, round 2l) An op's scratch memory in runs of at most this many bytes: a build that would go past it waits for
/// a barrier and starts the run again at 0 (Prometheus 0.6 builds with one scratch buffer and a barrier between builds;
/// its idea, written anew). rt-hwx1-prison: the pool of op buffers grew to 1,004 MB, never trimmed, and the card went
/// over its budget the moment frames went from 57-77 ms to 250-400 ms.
const SCRATCH_RUN: u64 = 32 << 20;

/// (RT4, round 2l) `VICTORY_HW_RT_POOL_MB` (default 256): the card buffers of the pool (scratch, sanitised vertices)
/// kept at most; past it the free ones given back longest ago go, and a free one larger than four times the need is
/// taken rather than a new one made.
fn pool_most() -> u64 {
    static MOST: OnceLock<u64> = OnceLock::new();
    *MOST.get_or_init(|| {
        std::env::var("VICTORY_HW_RT_POOL_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(256) << 20
    })
}
/// A structure neither built nor named for this many frames is let go: never, for now. Run rt-hw1b4-prison let go
/// statics after 1,800 frames out of every top level (the title rehydrates them once), which top levels named again
/// later: 0.51 % of instances missing. A structure goes when the title builds another at its address.
const IDLE: u64 = u64::MAX / 4;
/// Decoded buffers kept, at most (then decoded for each op).
const CACHE_MOST: u64 = 768 << 20;
/// Alignment of structures and scratch memory.
const ALIGN: u64 = 256;
const NAN: u32 = 0x7FC0_0000;

// Counts since the last line.
const C_OPS: usize = 0;
const C_BUILT: usize = 1;
const C_UPDATED: usize = 2;
const C_UPDATE_REBUILT: usize = 3;
const C_TOP: usize = 4;
const C_INSTANCES: usize = 5;
const C_MAPPED: usize = 6;
const C_MISSING: usize = 7;
const C_NOT_READY: usize = 8;
const C_TITLE_MASK0: usize = 9;
const C_COPIES: usize = 10;
const C_COPY_UNKNOWN: usize = 11;
const C_GEOMETRIES: usize = 12;
const C_INACTIVE: usize = 13; // .. + I_N reasons
const I_BOXES: usize = 0;
const I_VFORMAT: usize = 1;
const I_VB_PLACE: usize = 2;
const I_VB_ALIGN: usize = 3;
const I_QUANT_HEADER: usize = 4;
const I_IFORMAT: usize = 5;
const I_IB_READ: usize = 6;
const I_TRANSFORM: usize = 7;
const I_N: usize = 8;
const INACTIVE_NAMES: [&str; I_N] = [
    "boxes",
    "vertex format",
    "vertices not in a title buffer",
    "vertices misaligned",
    "quantised header",
    "index format",
    "indices unreadable",
    "transform unreadable",
];
const C_SANITISED: usize = C_INACTIVE + I_N; // card passes over skinned vertices
const C_CLAMPED: usize = C_SANITISED + 1; // triangles made 0,0,0
const C_NAN_CPU: usize = C_CLAMPED + 1; // CPU-decoded positions made NaN
const C_FAR: usize = C_NAN_CPU + 1; // CPU-decoded positions past 1e5 (a check of the header's place)
const C_MESHLET_MATCH: usize = C_FAR + 1;
const C_MESHLET_MISMATCH: usize = C_MESHLET_MATCH + 1;
const C_FLIPPED: usize = C_MESHLET_MISMATCH + 1;
const C_FAILED: usize = C_FLIPPED + 1; // prebuild 0, no memory, no list
const C_MICROS: usize = C_FAILED + 1;
const C_TOP_WAITING: usize = C_MICROS + 1; // top levels left out until the placeholder is ready
const C_FREED_TITLE: usize = C_TOP_WAITING + 1; // structures in memory the title unmapped
const C_EVICTED: usize = C_FREED_TITLE + 1; // structures let go to keep under the budget
const C_REBUILT_AFTER: usize = C_EVICTED + 1; // builds at an address whose structure was let go
// (RT4, round 2) A build at an address whose region a copy (the title's compaction) also names: a region of its own
// (before 2026-12-03 such a region was built over in place, and the copy changed with it).
const C_SHARED_SPARED: usize = C_REBUILT_AFTER + 1;
// (RT4, round 2) Decoded-cache entries whose title bytes changed since they were decoded (decoded anew).
const C_CACHE_STALE: usize = C_SHARED_SPARED + 1;
// (RT4, round 2) Instances a top level left out (not ready or missing) whose title mask has bit 7, bit 6.
const C_EXCLUDED_80: usize = C_CACHE_STALE + 1;
const C_EXCLUDED_40: usize = C_EXCLUDED_80 + 1;
// (RT4, round 2b) Top-level instances whose descs changed between the builder call and the op (any byte; the mask,
// ID, flags or contribution; the bottom level's address).
const C_DESC_CHANGED: usize = C_EXCLUDED_40 + 1;
const C_DESC_CHANGED_MASK: usize = C_DESC_CHANGED + 1;
const C_DESC_CHANGED_BLAS: usize = C_DESC_CHANGED_MASK + 1;
// (RT4, round 2f) Refits the title asked that were built whole, by the first reason that holds, looked at as if
// in-place updates were on (they stay off): no structure there before, the one there is a top level or was built
// without ALLOW_UPDATE, another shape, not READY frames old, its region shared with a copy, the switch off.
const C_REFIT_NO_PREV: usize = C_DESC_CHANGED_BLAS + 1;
const C_REFIT_KIND: usize = C_REFIT_NO_PREV + 1;
const C_REFIT_SHAPE: usize = C_REFIT_KIND + 1;
const C_REFIT_READY: usize = C_REFIT_SHAPE + 1;
const C_REFIT_SHARED: usize = C_REFIT_READY + 1;
const C_REFIT_POLICY: usize = C_REFIT_SHARED + 1;
// (RT4, round 2f) Rehydrated bottom levels read back from their card copy: queued, without a size from the call or
// past READ_MOST, read-backs recorded, no card copy found (given up after 30 looks), replaced before the read, read
// and parsed, failed to parse; triangles of the title's structure, matched in ours with the same winding, the other
// winding, not in ours; ours not in the title's; bottom levels built from the title's own triangles.
const C_RD_WANTED: usize = C_REFIT_POLICY + 1;
const C_RD_NO_SIZE: usize = C_RD_WANTED + 1; // (2g) past READ_MOST by the header

const C_RD_ISSUED: usize = C_RD_NO_SIZE + 1;
const C_RD_NO_COPY: usize = C_RD_ISSUED + 1;
const C_RD_GONE: usize = C_RD_NO_COPY + 1;
const C_RD_OK: usize = C_RD_GONE + 1;
const C_RD_BAD: usize = C_RD_OK + 1;
const C_RD_TRI_TITLE: usize = C_RD_BAD + 1;
const C_RD_TRI_SAME: usize = C_RD_TRI_TITLE + 1;
const C_RD_TRI_REVERSED: usize = C_RD_TRI_SAME + 1;
const C_RD_TRI_TITLE_ONLY: usize = C_RD_TRI_REVERSED + 1;
const C_RD_TRI_OURS_ONLY: usize = C_RD_TRI_TITLE_ONLY + 1;
const C_RD_REBUILT: usize = C_RD_TRI_OURS_ONLY + 1;
// (RT4, round 2g) Read-backs whose header named more bytes than were read: queued again with that extent.
const C_RD_SECOND: usize = C_RD_REBUILT + 1;
// (RT4, round 2j) Read-backs walked from the root as the title's walk does ([`walk_title`]): structures, nodes
// reached, box nodes with no child, triangles reached, of them sound ([`sound`]); the reading in a row from header
// dword 13 ([`title_triangles`]): finite triangles, sound ones; the walked triangles against ours.
const C_RD_TREE: usize = C_RD_SECOND + 1;
const C_RD_TREE_NODES: usize = C_RD_TREE + 1;
const C_RD_TREE_EMPTY: usize = C_RD_TREE_NODES + 1;
const C_RD_TREE_TRIS: usize = C_RD_TREE_EMPTY + 1;
const C_RD_TREE_GOOD: usize = C_RD_TREE_TRIS + 1;
const C_RD_LIN_TRIS: usize = C_RD_TREE_GOOD + 1;
const C_RD_LIN_GOOD: usize = C_RD_LIN_TRIS + 1;
const C_RD_WALK_TITLE: usize = C_RD_LIN_GOOD + 1;
const C_RD_WALK_SAME: usize = C_RD_WALK_TITLE + 1;
const C_RD_WALK_REVERSED: usize = C_RD_WALK_SAME + 1;
const C_RD_WALK_TITLE_ONLY: usize = C_RD_WALK_REVERSED + 1;
const C_RD_WALK_OURS_ONLY: usize = C_RD_WALK_TITLE_ONLY + 1;
// (RT4, round 2k) Walked triangles in leaves whose vertices are all zero (left out of the triangles above); late
// reads ([`READ_LATE`]): structures read again, their triangles, of them in all-zero leaves, structures with fewer
// all-zero leaves than at their first read, late reads dropped (the structure gone or no longer rehydrated).
const C_RD_TREE_ZERO: usize = C_RD_WALK_OURS_ONLY + 1;
const C_RD_LATE: usize = C_RD_TREE_ZERO + 1;
const C_RD_LATE_TRIS: usize = C_RD_LATE + 1;
const C_RD_LATE_ZERO: usize = C_RD_LATE_TRIS + 1;
const C_RD_LATE_FILLED: usize = C_RD_LATE_ZERO + 1;
const C_RD_LATE_GONE: usize = C_RD_LATE_FILLED + 1;
// (RT4, round 2l) Pooled buffers made, and their bytes; let go idle; let go past the cap; scratch runs cut by a barrier.
const C_POOL_MADE: usize = C_RD_LATE_GONE + 1;
const C_POOL_MADE_BYTES: usize = C_POOL_MADE + 1;
const C_POOL_IDLE: usize = C_POOL_MADE_BYTES + 1;
const C_POOL_CAPPED: usize = C_POOL_IDLE + 1;
const C_SCRATCH_CUTS: usize = C_POOL_CAPPED + 1;
// (RT4, round 2m) Compaction of rehydrated statics: sizes read, compactions queued, copies recorded, structures moved
// to their compacted region, dropped (rebuilt or gone meanwhile), bytes saved; statics let go by the budget, statics
// built again from their kept descs when a top level named them.
const C_CP_SIZED: usize = C_SCRATCH_CUTS + 1;
const C_CP_QUEUED: usize = C_CP_SIZED + 1;
const C_CP_COPIED: usize = C_CP_QUEUED + 1;
const C_CP_SWAPPED: usize = C_CP_COPIED + 1;
const C_CP_DROPPED: usize = C_CP_SWAPPED + 1;
const C_CP_SAVED: usize = C_CP_DROPPED + 1;
const C_EVICT_STATIC: usize = C_CP_SAVED + 1;
const C_STATIC_REBUILT: usize = C_EVICT_STATIC + 1;
// (RT4, round 2n) Card time of our work, microseconds summed, and sections timed: 0 sanitise passes, 1 bottom-level
// builds, 2 compaction copies, 3 top-level builds, 4 the lifted program's dispatches.
const C_T_US: usize = C_STATIC_REBUILT + 1;
const C_T_N: usize = C_T_US + STAMP_KINDS;
// (RT4, round 2o, route C stage 1) Title refits of a structure no top level named since its last build (its last build
// was never traced: what a lazy update would skip), and bottom-level builds made PREFER_FAST_BUILD.
const C_REFIT_UNNAMED: usize = C_T_N + STAMP_KINDS;
const C_FAST_BUILDS: usize = C_REFIT_UNNAMED + 1;
// (RT4, round 2p) Arenas: made, given back to the card (empty), emptied by moving their structures (moves copied,
// moves done); bytes given back since the start.
const C_ARENA_MADE: usize = C_FAST_BUILDS + 1;
const C_ARENA_RELEASED: usize = C_ARENA_MADE + 1;
const C_MOVES: usize = C_ARENA_RELEASED + 1;
const C_MOVED: usize = C_MOVES + 1;
// (RT4, round 2r) Buffers of ours given the lowest residency priority; arenas passed over by the draining.
const C_LOW_RESIDENCY: usize = C_MOVED + 1;
const C_DRAIN_SKIPPED: usize = C_LOW_RESIDENCY + 1;
// (RT4, round 2s) Holes joined to a neighbour, bytes of holes given back to an arena's untouched end, and the time
// spent making card buffers of ours (arenas and the pool) in microseconds.
const C_HOLES_JOINED: usize = C_DRAIN_SKIPPED + 1;
const C_TAIL_BACK: usize = C_HOLES_JOINED + 1;
const C_MAKE_US: usize = C_TAIL_BACK + 1;
// (RT4, round 2t) The layer's alias copies recorded, and the bytes of one leg of them.
const C_ALIAS_N: usize = C_MAKE_US + 1;
const C_ALIAS_BYTES: usize = C_ALIAS_N + 1;
// (RT4, round 2u) Host work split (µs): at the title's call (capture), when the op runs (the list's translation), and
// of both the reading of title memory.
const C_CAPTURE_US: usize = C_ALIAS_BYTES + 1;
const C_RUN_US: usize = C_CAPTURE_US + 1;
const C_TITLE_US: usize = C_RUN_US + 1;
const C_N: usize = C_TITLE_US + 1;
static ARENA_RELEASED_TOTAL: AtomicU64 = AtomicU64::new(0);

/// (RT4, round 2o, route C stage 1) `VICTORY_HW_RT_FAST_BUILD=1`, default off: a bottom level the title allows to update
/// (a dynamic: skinned, refit every frame) is built PREFER_FAST_BUILD instead of PREFER_FAST_TRACE (the title sets both
/// preferences and `build_flags` keeps fast trace). Prometheus 0.6 builds dynamics so; their claim: the mirror's card
/// time 6.6 ms a frame against 36.6 with fast-trace builds (not measured here). Statics keep fast trace.
fn fast_build_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HW_RT_FAST_BUILD").is_some_and(|v| v == "1"))
}
/// (round 2q) Stamp kinds: 0-4 ours and the lifted program, 5.. the title's walk programs by family; (round 2t) the
/// last: the layer's alias copies ([`STAMP_ALIAS`]).
const STAMP_KINDS: usize = 6 + WALK_FAMILIES.len();
/// (RT4, round 2t) The stamp kind of the layer's alias copies (`crate::texture::alias`: a texture the title writes as
/// R32_UINT and reads as R9G9B9E5, copied texture -> buffer -> texture), timed whole (both legs and their barriers).
pub(crate) const STAMP_ALIAS: u8 = (5 + WALK_FAMILIES.len()) as u8;
const STAMP_NAMES: [&str; 5] = ["sanitise passes", "bottom-level builds", "compaction copies", "top-level builds", "the lifted shadow program"];
/// (RT4, round 2q) Families of the title's programs that walk its structures in software (H8.9's survey), by a part of
/// their names; the first that matches. The last catches the other walking programs of the survey.
const WALK_FAMILIES: [&str; 11] = [
    "IrradianceCache_ShadowTrace",
    "RTDistantShadowTrace",
    "LaserLightShadowRaytracing",
    "RaytraceVBuffer",
    "ScreenProbes_TraceRays",
    "GatherVBuffer",
    "TraceShadowRays",
    "RTShadowTrace32",
    "RaytraceShadows",
    "DeferredGather",
    "PPR_Raytrace|RTDistantLODLightShadow|CollisionRaytraced|ComputeClosestDepth",
];

/// (RT4, round 2q) The stamp kind of a title program by its pass-times name, if it is one of the walk families.
pub(crate) fn walk_kind(label: &str) -> Option<u8> {
    WALK_FAMILIES.iter().position(|f| f.split('|').any(|part| label.contains(part))).map(|i| (5 + i) as u8)
}

fn stamp_name(k: usize) -> String {
    if k < 5 {
        STAMP_NAMES[k].to_string()
    } else if k == STAMP_ALIAS as usize {
        "the layer's alias copies (R32_UINT -> R9G9B9E5)".to_string()
    } else {
        WALK_FAMILIES.get(k - 5).map_or("?".to_string(), |f| format!("title {f}"))
    }
}

/// (RT4, round 2t) An alias copy recorded (`crate::texture::alias`): `bytes` of one leg (the texture's footprints).
pub(crate) fn alias_copied(bytes: u64) {
    add(C_ALIAS_N, 1);
    add(C_ALIAS_BYTES, bytes);
}

/// (RT4, round 2n) `VICTORY_HW_RT_STAMPS=1`: the card time of our work (by section) and of the lifted program, from a
/// timestamp before and after each, in one ring of RING_STAMPS queries resolved into one mapped read-back buffer at the
/// same place, read when the list that recorded them resets (the pass-times facility's per-list heaps of 65,543
/// queries took 3.9 GB of the card in rt-hwx2-prison). A timestamp waits for the work before it on this card: what it
/// times runs alone, so the sums are each section's own and the frame is a little slower.
pub(crate) fn stamps_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HW_RT_STAMPS").is_some_and(|v| v == "1"))
}
const RING_STAMPS: u32 = 1 << 15;
struct Ring {
    heap: ID3D12QueryHeap,
    back: ID3D12Resource,
    data: *const u64,
    frequency: u64,
}
// SAFETY: the heap and buffer are free-threaded; the mapping is only read.
unsafe impl Send for Ring {}
// SAFETY: as above.
unsafe impl Sync for Ring {}
static RING: OnceLock<Option<Ring>> = OnceLock::new();
static RING_NEXT: AtomicU64 = AtomicU64::new(0);

fn ring() -> Option<&'static Ring> {
    if !stamps_on() {
        return None;
    }
    RING.get_or_init(|| {
        let host = crate::host::host()?;
        let frequency = host.timestamp_frequency();
        if frequency == 0 {
            return None;
        }
        let mut heap: Option<ID3D12QueryHeap> = None;
        // SAFETY: plain object creation.
        unsafe {
            host.device
                .CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: RING_STAMPS, NodeMask: 0 }, &mut heap)
                .ok()?;
        }
        let back = readback_buffer(&host.device, u64::from(RING_STAMPS) * 8)?;
        let mut data = std::ptr::null_mut();
        // SAFETY: a read-back buffer, mapped for the run.
        unsafe { back.Map(0, None, Some(&mut data)) }.ok()?;
        Some(Ring { heap: heap?, back, data: data.cast::<u64>().cast_const(), frequency })
    })
    .as_ref()
}

/// (round 2n) A timestamp before a section: its pair's index in the ring.
pub(crate) fn stamp_begin(l: &ID3D12GraphicsCommandList) -> Option<u32> {
    let r = ring()?;
    let i = (RING_NEXT.fetch_add(2, Relaxed) % u64::from(RING_STAMPS)) as u32;
    // SAFETY: an open list and our heap.
    unsafe { l.EndQuery(&r.heap, D3D12_QUERY_TYPE_TIMESTAMP, i) };
    Some(i)
}

/// (round 2n) The timestamp after the section of pair `i`, both resolved into the ring's read-back buffer.
pub(crate) fn stamp_end(l: &ID3D12GraphicsCommandList, i: u32) {
    let Some(r) = ring() else { return };
    // SAFETY: an open list, our heap and read-back buffer (always in COPY_DEST).
    unsafe {
        l.EndQuery(&r.heap, D3D12_QUERY_TYPE_TIMESTAMP, i + 1);
        l.ResolveQueryData(&r.heap, D3D12_QUERY_TYPE_TIMESTAMP, i, 2, &r.back, u64::from(i) * 8);
    }
}

/// (round 2n) The pairs a list recorded (section, index), read at its reset.
pub(crate) fn stamps_taken(list: &HostList, entries: Vec<(u8, u32)>) {
    let Some(r) = ring() else { return };
    if entries.is_empty() {
        return;
    }
    let marker = Build {
        dest: 0,
        top: false,
        flags: 0,
        geometries: Vec::new(),
        instances: Vec::new(),
        descs_at: 0,
        rehydrated: false,
        size: 0,
        title_tris: None,
        first_zero: None,
        sizes: None,
        stamps: Some(Arc::new(entries)),
    };
    list.rt_reads.lock().unwrap_or_else(|e| e.into_inner()).push((r.back.clone(), marker, crate::frame::current()));
}

fn stamps_read(entries: &[(u8, u32)], frame: u64) {
    let Some(r) = ring() else { return };
    static SAID: AtomicU64 = AtomicU64::new(0);
    for &(k, i) in entries {
        // SAFETY: inside the mapping; the list that resolved these has run.
        let (t0, t1) = unsafe { (r.data.add(i as usize).read_volatile(), r.data.add(i as usize + 1).read_volatile()) };
        if t1 > t0 && (k as usize) < STAMP_KINDS {
            let us = (t1 - t0).saturating_mul(1_000_000) / r.frequency;
            add(C_T_US + k as usize, us);
            add(C_T_N + k as usize, 1);
            // (round 2q) Each stamped dispatch of frames 3300-3800 (around the title's walk suite's first frames).
            if k >= 4 && k != STAMP_ALIAS && (3300..=3800).contains(&frame) && SAID.fetch_add(1, Relaxed) < 800 {
                tracing::info!("hardware ray tracing stamp (round 2q): frame {frame}, {} {:.3} ms", stamp_name(k as usize), us as f64 / 1000.0);
            }
        }
    }
}
/// (round 2m) Bytes compaction saved since the start.
static CP_SAVED_TOTAL: AtomicU64 = AtomicU64::new(0);
/// (round 2m) The structures budget taken from the system's figure (0: not yet known; [`budget`] then).
static EFFECTIVE: AtomicU64 = AtomicU64::new(0);

/// (RT4, round 2m) `VICTORY_HW_RT_COMPACT` (on unless `0`): rehydrated statics are built with ALLOW_COMPACTION, their
/// compacted size read back after the list ran, and copied into a region of that size; the structure moves there
/// READY frames after the copy (top levels are rebuilt every frame and pick the new address up), its old region goes
/// back. (Prometheus 0.6 compacts its statics after 12 frames: its idea, written anew.)
fn compact_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HW_RT_COMPACT").is_none_or(|v| v != "0"))
}

/// (RT4, round 2m) `VICTORY_HW_RT_OS_BUDGET` (on unless `0`): the structures budget follows the card's budget the
/// system reports: what is left of it after everything not ours, less the pool's cap and OS_MARGIN, never above
/// [`budget`] nor below 256 MB. Arenas do not shrink: the budget stops their growth (a structure let go leaves a hole
/// the next build fills). A static let go is built again from its kept descs when a top level names it.
fn os_budget_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HW_RT_OS_BUDGET").is_none_or(|v| v != "0"))
}
const OS_MARGIN: u64 = 384 << 20;

/// The structures budget now: the system's figure (round 2m) or [`budget`].
fn budget_now() -> u64 {
    match EFFECTIVE.load(Relaxed) {
        0 => budget(),
        e => e.min(budget()),
    }
}

/// (RT2, round 3) `VICTORY_HW_RT_MB`: the bytes of host structures kept at most; past it the least recently used
/// (not built or named in the last [`LRU_YOUNG`] frames) go, down to 90 %. Default 2,048 MiB on Series S, 1,280 MiB on
/// Series X (the title itself holds more of the card there). Run rt-hw1b5-prison peaked at 1,583 MB on S.
fn budget() -> u64 {
    static B: OnceLock<u64> = OnceLock::new();
    *B.get_or_init(|| {
        let mb = std::env::var("VICTORY_HW_RT_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).filter(|&mb| mb >= 64);
        mb.unwrap_or(match crate::console::current() {
            crate::console::Console::SeriesS => 2048,
            crate::console::Console::SeriesX => 1280,
        }) << 20
    })
}
/// A structure used in the last so many frames is never let go by the budget.
const LRU_YOUNG: u64 = 300;
static COUNTS: [AtomicU64; C_N] = [const { AtomicU64::new(0) }; C_N];

/// Bits seen since the start in the title's build flags, geometry flags and instance flags.
static SEEN: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// The title's build flags as D3D12 takes them: `ALLOW_UPDATE`, `PREFER_FAST_TRACE`, `PREFER_FAST_BUILD`,
/// `MINIMIZE_MEMORY` only (no compaction of ours; `PERFORM_UPDATE` is ours to set), and not both preferences.
/// (Run rt-hw1b-prison: the device was removed 17 s after the first host builds; the title's flags went through as
/// they were, and an update did not check that its flags were the first build's.)
fn build_flags(title: u32) -> u32 {
    SEEN[0].fetch_or(u64::from(title), Relaxed);
    let f = title & (ALLOW_UPDATE | 0x4 | 0x8 | 0x10);
    if f & 0xC == 0xC { f & !0x8 } else { f }
}

/// Whether this phase of an A/B builds everything; in the other phases structures are still made (builds that are
/// not refits, rehydrations, copies: rare once a scene stands), but no refits and no top levels.
fn full() -> bool {
    building()
}

/// `VICTORY_HW_RT_UPDATE=1`: a refit of the title's is a host update in place (of a structure at least [`READY`]
/// frames old). Off by default: run rt-hw1b3-prison (debug layer, DRED) hung the card in four of our bottom-level
/// builds right after the first refits; an update whose source was never built on the card (our map follows the
/// order lists are translated in, the card the order they are submitted in) can loop for ever. Off, a refit is a
/// full build into the same place, which reads nothing of what was there.
fn updates_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HW_RT_UPDATE").is_some_and(|v| v == "1"))
}

fn add(which: usize, n: u64) {
    COUNTS[which].fetch_add(n, Relaxed);
}

/// What one builder call asked, copied at the call.
pub(crate) struct Op {
    builds: Vec<Build>,
    copy: Option<(u64, u64, u32)>,
}

/// (RT4, round 2f: crate-visible for `HostList`'s read-backs, its fields stay private.)
#[derive(Clone)]
pub(crate) struct Build {
    dest: u64,
    top: bool,
    flags: u32,
    /// Bottom levels: each geometry (`None`: boxes or unreadable).
    geometries: Vec<Option<Triangles>>,
    /// Top levels: the instance descs.
    instances: Vec<u8>,
    /// (RT4, round 2b) Top levels: where the title's instance descs are (read again when the op runs).
    descs_at: u64,
    /// (RT4, round 2b) Bottom levels: made by a rehydration (the title's serialised statics).
    rehydrated: bool,
    /// (RT4, round 2f) Rehydrated bottom levels: the structure's bytes as the call's `sizes` array gives them (0:
    /// not given).
    size: u64,
    /// (RT4, round 2f) A rehydrated bottom level built from the title's own structure: its triangles (nine floats
    /// each, in the order the title's walk tests their vertices).
    title_tris: Option<Arc<Vec<u8>>>,
    /// (RT4, round 2k) A late read ([`READ_LATE`]): the first read's walked triangles in all-zero leaves, and all.
    first_zero: Option<(u64, u64)>,
    /// (RT4, round 2m) Not a structure: the compacted sizes of an op's statics (guest address, our build's frame,
    /// region bytes), read back through the same channel.
    sizes: Option<Arc<Vec<(u64, u64, u64)>>>,
    /// (RT4, round 2n) Not a structure: timestamp pairs (section, ring index) a list recorded.
    stamps: Option<Arc<Vec<(u8, u32)>>>,
}

fn bottom(dest: u64, inputs: &[u8]) -> Option<Build> {
    let descs = geometry_descs(inputs)?;
    Some(Build {
        dest,
        top: false,
        flags: dword(inputs, 4),
        geometries: descs.iter().map(|g| triangles(g)).collect(),
        instances: Vec::new(),
        descs_at: 0,
        rehydrated: false,
        size: 0,
        title_tris: None,
        first_zero: None,
        sizes: None,
        stamps: None,
    })
}

fn top(dest: u64, inputs: &[u8]) -> Option<Build> {
    let (count, pointers, descs) = (dword(inputs, 8) as usize, dword(inputs, 12) == 1, qword(inputs, 16));
    // shortcut: the array-of-pointers form is not taken (the census found none).
    if pointers || count > 1 << 20 {
        return None;
    }
    let instances = if count == 0 { Vec::new() } else { title(descs, INSTANCE * count)? };
    Some(Build { dest, top: true, flags: dword(inputs, 4), geometries: Vec::new(), instances, descs_at: descs, rehydrated: false, size: 0, title_tris: None, first_zero: None, sizes: None, stamps: None })
}

fn put(list: usize, op: Op, started: std::time::Instant) {
    if list != 0 && (!op.builds.is_empty() || op.copy.is_some()) {
        crate::list::host_op(list as crate::object::This, Box::new(op));
    }
    let us = started.elapsed().as_micros() as u64;
    add(C_MICROS, us);
    add(C_CAPTURE_US, us);
}

/// (`bvhcalls`, after the real batched build) Its elements (80 bytes each).
pub(crate) fn capture_batched(list: usize, elements: &[u8]) {
    let started = std::time::Instant::now();
    let full = full();
    let builds = elements
        .chunks_exact(80)
        .filter_map(|e| {
            let inputs = &e[8..8 + 24];
            let is_top = dword(inputs, 0) == 0;
            if !full && (is_top || dword(inputs, 4) & PERFORM_UPDATE != 0) {
                return None;
            }
            if is_top { top(qword(e, 0), inputs) } else { bottom(qword(e, 0), inputs) }
        })
        .collect();
    put(list, Op { builds, copy: None }, started);
}

/// (`bvhcalls`, after the real rehydration) `n` build descs at `descs`, their structures' bytes at `sizes` (one u64
/// each; RT4 round 2f).
pub(crate) fn capture_rehydrate(list: usize, n: usize, descs: u64, sizes: u64) {
    let started = std::time::Instant::now();
    let n = n.min(4096);
    let at = sizes;
    let sizes = title(sizes, 8 * n).unwrap_or_default();
    // (RT4, round 2g) rt-hwxv3-prison: every rehydrated structure's `sizes` value was 0 or past 32 MB: what it holds.
    static SAID: AtomicU64 = AtomicU64::new(0);
    if SAID.fetch_add(1, Relaxed) < 6 {
        let first: Vec<String> = sizes.chunks_exact(8).take(4).map(|c| format!("{:#x}", qword(c, 0))).collect();
        tracing::info!(
            "hardware ray tracing (round 2g): a rehydration of {n} structures: sizes at {at:#x} ({} bytes read), the first [{}]",
            sizes.len(),
            first.join(", ")
        );
    }
    let builds = title(descs, 48 * n)
        .map(|b| {
            b.chunks_exact(48)
                .enumerate()
                .filter_map(|(i, d)| bottom(qword(d, 0), &d[8..8 + 24]).map(|b| (i, b)))
                .map(|(i, mut b)| {
                    b.rehydrated = true;
                    b.size = if sizes.len() >= (i + 1) * 8 { qword(&sizes, i * 8) } else { 0 };
                    b
                })
                .collect()
        })
        .unwrap_or_default();
    put(list, Op { builds, copy: None }, started);
}

/// (`bvhcalls`, after the real copy).
pub(crate) fn capture_copy(list: usize, dest: u64, source: u64, mode: u32) {
    put(list, Op { builds: Vec::new(), copy: Some((dest, source, mode)) }, std::time::Instant::now());
}

/// A region of an arena.
struct Region {
    arena: usize,
    offset: u64,
    size: u64,
    va: u64,
}

/// A host structure at a guest address.
struct Host {
    region: Arc<Region>,
    top: bool,
    update: bool,
    shape: u64,
    ready: u64,
    built: AtomicU64,
    named: AtomicU64,
    /// (RT4, round 2; top levels) Instances left out of it (not ready or missing) whose title mask has bit 7, bit 6.
    excluded: [u32; 2],
    /// (RT4, round 2b; bottom levels) Per geometry where it came from ([`geo_info`]); bit 31 of the first: a copy.
    geos: Arc<Vec<u32>>,
    /// (RT4, round 2b; top levels) The instances as built.
    snapshot: Option<Arc<TopSnapshot>>,
    /// (RT4, round 2b; bottom levels) Made by a rehydration.
    rehydrated: bool,
}

/// (RT4, round 2b) A top level as built: the title's instance descs as the op read them, and what became of each
/// instance (0 mapped, 1 not ready, 2 missing).
pub(crate) struct TopSnapshot {
    pub(crate) descs: Vec<u8>,
    pub(crate) status: Vec<u8>,
}

/// (RT4, round 2b) A bottom level as the compare mode's samples name it: per geometry its [`geo_info`] word, whether
/// a copy or a rehydration made it, its age in frames.
pub(crate) fn bottom_info(guest: u64) -> Option<(Arc<Vec<u32>>, bool, bool, u64)> {
    let m = manager()?;
    let frame = crate::frame::current();
    let book = m.book.lock().unwrap_or_else(|e| e.into_inner());
    let h = book.map.get(&guest).filter(|h| !h.top)?;
    Some((h.geos.clone(), h.copied(), h.rehydrated, frame.saturating_sub(h.built.load(Relaxed))))
}

impl Host {
    fn copied(&self) -> bool {
        self.geos.first().is_some_and(|g| g & 1 << 31 != 0)
    }
}

/// (RT4, round 2b) One geometry's provenance: bits 0-2 the vertices (0 a title buffer on the card, 1 quantised from
/// the cache, 2 quantised decoded now, 3 floats read on the CPU, 4 inactive), bits 3-5 the indices (0 none, 1 meshlet,
/// 2 R16, 3 R32, 4 other), bit 6 a transform, bit 7 the title's OPAQUE flag, bit 8 winding flipped, bits 12-30 the
/// vertex count (at most 2^19 - 1).
fn geo_info(g: &Geometry, format: u32, flip: bool) -> u32 {
    let v = match &g.vertices {
        Vertices::Card(..) => 0,
        Vertices::Data(Data::Cached(_)) => 1,
        Vertices::Data(Data::Own(..)) => 2,
        Vertices::Inactive => 4,
    };
    let v = if format == 6 && matches!(g.vertices, Vertices::Data(_)) { 3 } else { v };
    let i = match (g.index.is_some(), format_code(g)) {
        (false, _) => 0,
        (true, c) => c,
    };
    v | i << 3 | u32::from(g.transform.is_some()) << 6 | (g.flags & 1) << 7 | u32::from(flip) << 8 | g.count.min((1 << 19) - 1) << 12
}

fn format_code(g: &Geometry) -> u32 {
    g.index_code
}

/// A decoded buffer, in one of the upload chunks.
#[derive(Clone, Copy)]
struct Decoded {
    va: u64,
    count: u32,
    /// (RT4, round 2) The title bytes it was decoded from, hashed ([`quick_hash`]): an entry whose bytes changed is
    /// decoded anew (the cache was keyed by address and counts alone; the title reuses its memory).
    source: u64,
}

#[derive(Default)]
struct Book {
    arenas: Vec<Option<(ID3D12Resource, u64, u64, u64)>>, // buffer, address, size, used to (round 2p: None = given back)
    /// (RT4, round 2p) Bytes of regions alive per arena (beside `arenas`).
    live: Vec<u64>,
    /// (round 2p) The arena being emptied (no region goes there), and the frame its last moves were picked.
    draining: Option<usize>,
    drain_scan: u64,
    /// (round 2r) Scans of the arena being emptied that found nothing to move; arenas passed over (until reused).
    drain_idle: u32,
    undrainable: HashSet<usize>,
    free: Vec<(usize, u64, u64, u64)>,             // arena, offset, size, frame given back
    map: BTreeMap<u64, Arc<Host>>,
    chunks: Vec<(ID3D12Resource, *mut u8, u64, u64, u64)>, // buffer, mapped, address, size, used
    cache: HashMap<(u64, u32, u32, u32), Decoded>,
    cache_bytes: u64,
    held: u64,
    /// Guest addresses top levels named that had no host structure, the last few.
    missing: Vec<u64>,
    /// Guest addresses whose structure the budget let go (a build there again is counted).
    evicted: HashSet<u64>,
    /// Buffers of ops (scratch, sanitised vertices, upload memory), used again [`AGAIN`] frames after an op gave
    /// them back (round 3: they were made for every op).
    pool: Vec<Pooled>,
    pooled: u64,
    /// (RT4, round 2f) Rehydrated bottom levels to read back from their card copy (oldest first).
    wanted: std::collections::VecDeque<Wanted>,
    /// (RT4, round 2f) Rehydrated bottom levels to build again from the title's own triangles.
    from_title: Vec<Build>,
    /// (RT4, round 2m) Rehydrated statics' builds (descs), kept to build one again after the budget let it go.
    statics: HashMap<u64, Build>,
    /// (round 2m) Statics queued to be built again (not twice).
    rebuilding: HashSet<u64>,
    /// (round 2m) Compactions to record: guest address, our build's frame, compacted bytes.
    compact: Vec<(u64, u64, u64)>,
    /// (round 2m) Compaction copies recorded: guest address, build frame, the compacted region, the frame of the copy;
    /// (round 2p) and whether it is a move out of a draining arena.
    swaps: Vec<(u64, u64, Arc<Region>, u64, bool)>,
}

/// (RT4, round 2f) A rehydrated bottom level waiting for its read-back: its build, the frame we built it, looks so far.
struct Wanted {
    build: Build,
    frame: u64,
    tries: u32,
    /// (round 2k) Frames after `frame` before it is read: READ_AFTER, or READ_LATE for a late read.
    wait: u64,
}

struct Pooled {
    buffer: ID3D12Resource,
    at: *mut u8,
    size: u64,
    kind: u8,
    busy: bool,
    free_at: u64,
    npsr: bool,
}

/// A pooled buffer taken: kind 0 scratch and 1 sanitised vertices (default heap, unordered access; 1 is in
/// NON_PIXEL_SHADER_RESOURCE if `npsr`), 2 upload memory (`at` its mapping).
struct Taken {
    buffer: ID3D12Resource,
    at: *mut u8,
    npsr: bool,
}

struct Manager {
    device: ID3D12Device,
    device5: ID3D12Device5,
    root: ID3D12RootSignature,
    sanitise: ID3D12PipelineState,
    /// (RT4, round 2f) 16 bytes a thread from a root SRV to a root UAV (the read-back of a title structure).
    copy: ID3D12PipelineState,
    /// Three NaN vertices (an inactive triangle).
    inactive: (ID3D12Resource, u64),
    /// A structure of one inactive triangle for instances without one of theirs: its region, once built.
    placeholder: Mutex<Option<(Arc<Region>, u64)>>,
    book: Mutex<Book>,
}
// SAFETY: D3D12 objects are free-threaded; the mapped pointers are only used under the book's mutex.
unsafe impl Send for Manager {}
// SAFETY: as above.
unsafe impl Sync for Manager {}

const SANITISE: &str = r#"
#define RS "RootConstants(num32BitConstants=2, b0), SRV(t0), UAV(u0)"
cbuffer Set : register(b0) { uint count; uint stride; };
ByteAddressBuffer source : register(t0);
RWByteAddressBuffer dest : register(u0);
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void sanitise(uint3 id : SV_DispatchThreadID) {
    uint i = id.x;
    if (i >= count) return;
    uint3 w = source.Load3(i * stride);
    float3 p = asfloat(w);
    bool bad = any(!isfinite(p)) || any(abs(p) > 1e10);
    dest.Store3(i * 12, bad ? uint3(0x7FC00000, 0x7FC00000, 0x7FC00000) : w);
}
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void copy16(uint3 id : SV_DispatchThreadID) {
    uint i = id.x;
    if (i >= count) return;
    dest.Store4(i * 16, source.Load4(i * 16));
}
"#;

static M: OnceLock<Option<Manager>> = OnceLock::new();

/// (RT2, round 3; `host.rs`, the runtime's real unmappings of title memory, from `victory-hle`'s XMem unmapping
/// through `hlehooks::title_memory_unmapped`) Host structures at guest addresses in `[at, at + len)` go (Darner's
/// `title_memory_freed` idea, written anew); top levels then give their instances mask 0.
pub(crate) fn title_memory_unmapped(at: u64, len: u64) {
    let Some(m) = M.get().and_then(Option::as_ref) else { return };
    let frame = crate::frame::current();
    let mut book = m.book.lock().unwrap_or_else(|e| e.into_inner());
    let gone: Vec<u64> = book.map.range(at..at.saturating_add(len)).map(|(&k, _)| k).collect();
    for k in gone {
        if let Some(h) = book.map.remove(&k) {
            let r = Arc::clone(&h.region);
            drop(h);
            book.give_back(r, frame);
            add(C_FREED_TITLE, 1);
        }
    }
}

fn manager() -> Option<&'static Manager> {
    M.get_or_init(|| {
        let made = (|| -> windows::core::Result<Manager> {
            let host = crate::host::host().ok_or_else(windows::core::Error::empty)?;
            let device = host.device.clone();
            let device5: ID3D12Device5 = device.cast()?;
            let code = crate::host::compile(SANITISE, s!("sanitise"), s!("cs_5_1"))?;
            // SAFETY: the root signature is inside the shader; plain creations.
            let (root, sanitise) = unsafe {
                let root: ID3D12RootSignature = device.CreateRootSignature(0, &code)?;
                let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                    ..Default::default()
                };
                let pso: ID3D12PipelineState = device.CreateComputePipelineState(&desc)?;
                (root, pso)
            };
            // (RT4, round 2f) The copy pass, same root signature.
            let code2 = crate::host::compile(SANITISE, s!("copy16"), s!("cs_5_1"))?;
            // SAFETY: plain creation with the root signature above.
            let copy = unsafe {
                let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code2.as_ptr().cast(), BytecodeLength: code2.len() },
                    ..Default::default()
                };
                device.CreateComputePipelineState(&desc)?
            };
            let (buffer, at) = host.upload_buffer(64).ok_or_else(windows::core::Error::empty)?;
            // SAFETY: 64 mapped bytes of ours.
            unsafe { std::slice::from_raw_parts_mut(at.cast::<u32>(), 16) }.fill(NAN);
            // SAFETY: a live buffer.
            let va = unsafe { buffer.GetGPUVirtualAddress() };
            Ok(Manager {
                device,
                device5,
                root,
                sanitise,
                copy,
                inactive: (buffer, va),
                placeholder: Mutex::new(None),
                book: Mutex::new(Book::default()),
            })
        })();
        match made {
            Ok(m) => {
                tracing::info!("hardware ray tracing (VICTORY_HW_RT=1, step 1b): host structures are built beside the title's builder");
                Some(m)
            }
            Err(e) => {
                tracing::warn!(error = %e, "hardware ray tracing (VICTORY_HW_RT=1, step 1b): could not start; no host structures");
                None
            }
        }
    })
    .as_ref()
}

fn buffer(device: &ID3D12Device, size: u64, state: D3D12_RESOURCE_STATES) -> Option<ID3D12Resource> {
    let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(ALIGN),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation.
    unsafe { device.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }.ok()?;
    made
}

fn uav_barrier(list: &ID3D12GraphicsCommandList) {
    let barrier = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }),
        },
    };
    // SAFETY: an open list; a barrier that names no resource.
    unsafe { list.ResourceBarrier(&[barrier]) };
}

fn transition(list: &ID3D12GraphicsCommandList, resource: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES) {
    let barrier = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: a borrowed pointer for the call only (not released).
                pResource: unsafe { std::mem::transmute_copy(resource) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    };
    // SAFETY: an open list.
    unsafe { list.ResourceBarrier(&[barrier]) };
}

/// (RT4, round 2s, [`Book::tidy`]) Holes (arena, offset, size, frame given back) at least AGAIN frames old join the old
/// holes they touch; an old hole that ends at its arena's used end (`ends`, None for an arena given back) lowers that
/// end. Gives the holes joined and the bytes given back to arenas' ends.
fn tidy_holes(free: &mut Vec<(usize, u64, u64, u64)>, ends: &mut [Option<u64>], frame: u64) -> (u64, u64) {
    let old = |f: &(usize, u64, u64, u64)| f.3 + AGAIN <= frame;
    free.sort_unstable_by_key(|f| (f.0, f.1));
    let mut out: Vec<(usize, u64, u64, u64)> = Vec::with_capacity(free.len());
    let mut joined = 0u64;
    for f in free.drain(..) {
        if let Some(last) = out.last_mut()
            && last.0 == f.0
            && last.1 + last.2 == f.1
            && old(last)
            && old(&f)
        {
            last.2 += f.2;
            last.3 = last.3.max(f.3);
            joined += 1;
            continue;
        }
        out.push(f);
    }
    let mut back = 0u64;
    out.retain(|f| {
        if !old(f) {
            return true;
        }
        match ends.get_mut(f.0) {
            Some(Some(end)) if f.1 + f.2 == *end => {
                *end = f.1;
                back += f.2;
                false
            }
            _ => true,
        }
    });
    *free = out;
    (joined, back)
}

impl Book {
    /// A region of `size` bytes for a structure.
    fn region(&mut self, device: &ID3D12Device, size: u64, frame: u64) -> Option<Arc<Region>> {
        let size = size.next_multiple_of(ALIGN);
        if self.held + size > budget_now() {
            self.evict_to(budget_now() / 10 * 9, frame);
        }
        let draining = self.draining;
        // (RT4, round 2s) The smallest hole that fits (was the first one), then the arena whose untouched end fits
        // most tightly: a large hole stays whole for a large structure.
        let best = self
            .free
            .iter()
            .enumerate()
            .filter(|(_, f)| f.2 >= size && f.3 + AGAIN <= frame && Some(f.0) != draining)
            .min_by_key(|(_, f)| f.2)
            .map(|(i, _)| i);
        if let Some(i) = best {
            let (arena, offset, have, _) = self.free.swap_remove(i);
            if have > size {
                self.free.push((arena, offset + size, have - size, 0));
            }
            let va = self.arenas[arena].as_ref()?.1 + offset;
            self.held += size;
            self.live[arena] += size;
            return Some(Arc::new(Region { arena, offset, size, va }));
        }
        let fits = self
            .arenas
            .iter()
            .enumerate()
            .filter_map(|(i, a)| a.as_ref().filter(|a| Some(i) != draining && a.2 - a.3 >= size).map(|a| (i, a.2 - a.3)))
            .min_by_key(|&(_, room)| room)
            .map(|(i, _)| i);
        let arena = match fits {
            Some(i) => i,
            None => {
                let bytes = size.max(ARENA);
                let started = std::time::Instant::now();
                let made = buffer(device, bytes, D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE);
                add(C_MAKE_US, started.elapsed().as_micros() as u64);
                let made = made?;
                low_residency(device, &made);
                // SAFETY: a live buffer.
                let va = unsafe { made.GetGPUVirtualAddress() };
                add(C_ARENA_MADE, 1);
                // (round 2p) The slot of an arena given back, else a new one.
                match self.arenas.iter().position(Option::is_none) {
                    Some(i) => {
                        self.arenas[i] = Some((made, va, bytes, 0));
                        self.live[i] = 0;
                        self.undrainable.remove(&i);
                        i
                    }
                    None => {
                        self.arenas.push(Some((made, va, bytes, 0)));
                        self.live.push(0);
                        self.arenas.len() - 1
                    }
                }
            }
        };
        let a = self.arenas[arena].as_mut()?;
        let offset = a.3;
        a.3 += size;
        let va = a.1 + offset;
        self.held += size;
        self.live[arena] += size;
        Some(Arc::new(Region { arena, offset, size, va }))
    }

    /// The least recently used structures go until `target` bytes are held (none used in the last [`LRU_YOUNG`]
    /// frames goes); an instance that names one gets mask 0.
    fn evict_to(&mut self, target: u64, frame: u64) {
        let last = |h: &Host| h.built.load(Relaxed).max(h.named.load(Relaxed));
        let mut old: Vec<(u64, u64)> =
            self.map.iter().filter(|(_, h)| last(h) + LRU_YOUNG < frame).map(|(&k, h)| (last(h), k)).collect();
        old.sort_unstable();
        for (_, k) in old {
            if self.held <= target {
                break;
            }
            if let Some(h) = self.map.remove(&k) {
                if h.rehydrated {
                    add(C_EVICT_STATIC, 1);
                }
                let r = Arc::clone(&h.region);
                drop(h);
                self.give_back(r, frame);
                add(C_EVICTED, 1);
                if self.evicted.len() < 1 << 16 {
                    self.evicted.insert(k);
                }
            }
        }
    }

    /// A pooled buffer of at least `need` bytes (see [`Taken`]), free for [`AGAIN`] frames, else a new one.
    fn take(&mut self, device: &ID3D12Device, kind: u8, need: u64, frame: u64) -> Option<Taken> {
        let need = need.max(1);
        // (round 2l) At the cap a free card buffer of any larger size is taken.
        let at_cap = kind != 2 && self.card_pooled() >= pool_most();
        if let Some(p) = self
            .pool
            .iter_mut()
            .filter(|p| {
                p.kind == kind
                    && !p.busy
                    && p.size >= need
                    && (at_cap || p.size <= need.max(1 << 16) * 4)
                    && p.free_at + POOL_AGAIN <= frame
            })
            .min_by_key(|p| p.size)
        {
            p.busy = true;
            return Some(Taken { buffer: p.buffer.clone(), at: p.at, npsr: p.npsr });
        }
        // (round 2m) Not a power of two: 64 KiB steps up to 1 MiB, then 1 MiB steps.
        let size = if need <= 1 << 20 { need.max(1 << 16).next_multiple_of(1 << 16) } else { need.next_multiple_of(1 << 20) };
        self.trim(frame, if kind == 2 { 0 } else { size });
        add(C_POOL_MADE, 1);
        add(C_POOL_MADE_BYTES, size);
        let started = std::time::Instant::now();
        let made = if kind == 2 {
            crate::host::host().and_then(|h| h.upload_buffer(size))
        } else {
            buffer(device, size, D3D12_RESOURCE_STATE_UNORDERED_ACCESS).map(|b| {
                low_residency(device, &b);
                (b, std::ptr::null_mut())
            })
        };
        add(C_MAKE_US, started.elapsed().as_micros() as u64);
        let (made, at) = made?;
        self.pool.push(Pooled { buffer: made.clone(), at, size, kind, busy: true, free_at: 0, npsr: false });
        self.pooled += size;
        Some(Taken { buffer: made, at, npsr: false })
    }

    /// A pooled buffer an op took goes back (`npsr`: the state it was left in).
    fn give(&mut self, raw: usize, frame: u64, npsr: bool) {
        if let Some(p) = self.pool.iter_mut().find(|p| p.busy && p.buffer.as_raw() as usize == raw) {
            p.busy = false;
            p.free_at = frame;
            p.npsr = npsr;
        }
        self.trim(frame, 0);
    }

    /// (RT4, round 2l) Bytes of the pool's card buffers (scratch and sanitised vertices; upload memory is the PC's).
    fn card_pooled(&self) -> u64 {
        self.pool.iter().filter(|p| p.kind != 2).map(|p| p.size).sum()
    }

    /// (RT4, round 2l) Free buffers idle for POOL_IDLE frames go; with `adding` card bytes to come, free card buffers
    /// go, those given back longest ago first, until the card's part fits [`pool_most`]. A list that used one keeps it
    /// alive until its reset, so letting go of ours never frees memory a list still uses.
    fn trim(&mut self, frame: u64, adding: u64) {
        let mut freed = 0u64;
        let before = self.pool.len();
        self.pool.retain(|p| {
            let go = !p.busy && p.free_at + POOL_IDLE <= frame;
            if go {
                freed += p.size;
            }
            !go
        });
        add(C_POOL_IDLE, (before - self.pool.len()) as u64);
        if adding > 0 {
            let most = pool_most();
            let mut card = self.card_pooled();
            while card + adding > most {
                let Some(i) = self.pool.iter().enumerate().filter(|(_, p)| p.kind != 2 && !p.busy).min_by_key(|(_, p)| p.free_at).map(|(i, _)| i)
                else {
                    break;
                };
                let p = self.pool.swap_remove(i);
                card -= p.size;
                freed += p.size;
                add(C_POOL_CAPPED, 1);
            }
        }
        self.pooled = self.pooled.saturating_sub(freed);
    }

    /// `region` goes back unless another guest address names it.
    fn give_back(&mut self, region: Arc<Region>, frame: u64) {
        if let Ok(r) = Arc::try_unwrap(region) {
            self.held -= r.size;
            if let Some(l) = self.live.get_mut(r.arena) {
                *l = l.saturating_sub(r.size);
            }
            self.free.push((r.arena, r.offset, r.size, frame));
        }
    }

    /// (RT4, round 2p) Bytes of the arenas on the card.
    fn arena_bytes(&self) -> u64 {
        self.arenas.iter().flatten().map(|a| a.2).sum()
    }

    /// (RT4, round 2p) Arenas with no region alive whose holes are all AGAIN frames old go back to the card (a list
    /// that used one keeps it until its reset), while the arenas hold more than the held bytes and DRAIN_SLACK.
    fn release_empty(&mut self, frame: u64) {
        self.tidy(frame);
        for i in 0..self.arenas.len() {
            if self.arena_bytes() <= self.held + DRAIN_SLACK / 2 {
                break;
            }
            if self.arenas[i].is_none() || self.live[i] != 0 || self.free.iter().any(|f| f.0 == i && f.3 + AGAIN > frame) {
                continue;
            }
            self.free.retain(|f| f.0 != i);
            if let Some(a) = self.arenas[i].take() {
                add(C_ARENA_RELEASED, 1);
                ARENA_RELEASED_TOTAL.fetch_add(a.2, Relaxed);
            }
            if self.draining == Some(i) {
                self.draining = None;
            }
        }
    }

    /// (RT4, round 2s) Holes given back AGAIN frames ago or more join the old holes they touch, and an old hole that
    /// reaches its arena's used end gives its bytes back to the untouched end. rt-hwx9-prison: 73 arenas of 16 MB on
    /// the card for 333 MB held; holes were never joined and the first that fitted was cut, so freed runs of small
    /// structures never took a large one, which went to an arena's end or a new arena. An arena whose structures are
    /// all gone becomes one untouched arena again (or goes back to the card, [`Book::release_empty`]).
    fn tidy(&mut self, frame: u64) {
        if self.free.is_empty() {
            return;
        }
        let mut ends: Vec<Option<u64>> = self.arenas.iter().map(|a| a.as_ref().map(|a| a.3)).collect();
        let (joined, back) = tidy_holes(&mut self.free, &mut ends, frame);
        for (a, end) in self.arenas.iter_mut().zip(ends) {
            if let (Some(a), Some(end)) = (a.as_mut(), end) {
                a.3 = end;
            }
        }
        add(C_HOLES_JOINED, joined);
        add(C_TAIL_BACK, back);
    }

    /// (RT4, round 2s) Holes and their bytes, and the arenas' untouched ends.
    fn holes(&self) -> (usize, u64, u64) {
        let room = self.arenas.iter().flatten().map(|a| a.2 - a.3).sum();
        (self.free.len(), self.free.iter().map(|f| f.2).sum(), room)
    }

    /// `bytes` of upload memory (16-byte aligned) that stay: the address and where to write.
    fn upload(&mut self, bytes: u64) -> Option<(u64, *mut u8)> {
        let bytes = bytes.next_multiple_of(16);
        if !self.chunks.last().is_some_and(|c| c.3 - c.4 >= bytes) {
            let size = bytes.max(16 << 20);
            let (b, at) = crate::host::host()?.upload_buffer(size)?;
            // SAFETY: a live buffer.
            let va = unsafe { b.GetGPUVirtualAddress() };
            self.chunks.push((b, at, va, size, 0));
        }
        let c = self.chunks.last_mut()?;
        let off = c.4;
        c.4 += bytes;
        // SAFETY: inside the chunk's mapping.
        Some((c.2 + off, unsafe { c.1.add(off as usize) }))
    }
}

/// Upload memory of one op (let go with its list).
struct Scratchpad {
    bytes: Vec<u8>,
}

/// What a decode gives: kept in the cache's chunks, or written into the op's own upload memory.
enum Data {
    Cached(Decoded),
    Own(usize, u32), // offset in the op's upload bytes, count
}

fn put_bytes(book: &mut Book, pad: &mut Scratchpad, key: (u64, u32, u32, u32), bytes: &[u8], count: u32, cache: Option<u64>) -> Option<Data> {
    if let Some(source) = cache
        && book.cache_bytes + bytes.len() as u64 <= CACHE_MOST
    {
        let (va, at) = book.upload(bytes.len() as u64)?;
        // SAFETY: `bytes.len()` mapped bytes handed out above.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, bytes.len()) };
        book.cache_bytes += bytes.len() as u64;
        let d = Decoded { va, count, source };
        book.cache.insert(key, d);
        return Some(Data::Cached(d));
    }
    let off = pad.bytes.len().next_multiple_of(16);
    pad.bytes.resize(off, 0);
    pad.bytes.extend_from_slice(bytes);
    Some(Data::Own(off, count))
}

/// A triangle's three indices into `out` as u16 or u32, `0,0,0` if one is at or past `vertices`.
fn push_triangle(out: &mut Vec<u8>, wide: bool, mut t: [u32; 3], vertices: u32, flip: bool) {
    if t.iter().any(|&i| i >= vertices) {
        add(C_CLAMPED, 1);
        t = [0; 3];
    } else if flip {
        t.swap(0, 2);
    }
    for i in t {
        if wide {
            out.extend_from_slice(&i.to_le_bytes());
        } else {
            out.extend_from_slice(&(i as u16).to_le_bytes());
        }
    }
}

/// The title's meshlet-packed indices (format 53) as R16 (checked in `XboxBvhBuilder.dll`'s `LoadTriangles`).
fn decode_meshlet(ib: u64, triangles: u32, vertices: u32, flip: bool) -> Option<Vec<u8>> {
    let head = title(ib, 12)?;
    let (meshlets, packed) = (dword(&head, 0) & 0x1_FFFF, dword(&head, 4));
    if packed == triangles {
        add(C_MESHLET_MATCH, 1);
    } else {
        add(C_MESHLET_MISMATCH, 1);
    }
    let packed_at = 12 + u64::from(meshlets) * 16;
    let indices_at = packed_at + u64::from(packed) * 4;
    let headers = title(ib + 12, meshlets as usize * 16)?;
    let tris = title(ib + packed_at, triangles.min(packed) as usize * 4)?;
    let mut most = 0u64;
    let fields = |p: u32| ((p >> 21) & 0x7FF, [p & 0x7F, (p >> 7) & 0x7F, (p >> 14) & 0x7F]);
    for p in tris.chunks_exact(4).map(|c| dword(c, 0)) {
        let (m, loc) = fields(p);
        if m < meshlets {
            let base = ((dword(&headers, m as usize * 16) << 2) & 0x1_0000) | (dword(&headers, m as usize * 16 + 4) & 0xFFFF);
            most = most.max(u64::from(base + loc.iter().max().copied().unwrap_or(0)) + 1);
        }
    }
    let table = title(ib + indices_at, (most * 2) as usize)?;
    let mut out = Vec::with_capacity(triangles as usize * 6);
    for k in 0..triangles as usize {
        let mut t = [u32::MAX; 3];
        if k * 4 + 4 <= tris.len() {
            let (m, loc) = fields(dword(&tris, k * 4));
            if m < meshlets {
                let base = ((dword(&headers, m as usize * 16) << 2) & 0x1_0000) | (dword(&headers, m as usize * 16 + 4) & 0xFFFF);
                for (to, l) in t.iter_mut().zip(loc) {
                    let at = (base + l) as usize * 2;
                    *to = u32::from(u16::from_le_bytes([table[at], table[at + 1]]));
                }
            }
        }
        push_triangle(&mut out, false, t, vertices, flip);
    }
    Some(out)
}

/// Plain indices (R16 or R32), read from title memory and checked.
fn read_indices(ib: u64, count: u32, wide: bool, vertices: u32, flip: bool) -> Option<Vec<u8>> {
    let step = if wide { 4 } else { 2 };
    let raw = title(ib, count as usize * step)?;
    let at = |k: usize| if wide { dword(&raw, k * 4) } else { u32::from(u16::from_le_bytes([raw[k * 2], raw[k * 2 + 1]])) };
    let mut out = Vec::with_capacity(raw.len());
    for k in 0..count as usize / 3 {
        push_triangle(&mut out, wide, [at(k * 3), at(k * 3 + 1), at(k * 3 + 2)], vertices, flip);
    }
    Some(out)
}

/// A position as given to a build: not finite or past 1e10 becomes NaN.
fn sane(p: [f32; 3]) -> [f32; 3] {
    if p.iter().all(|c| c.is_finite() && c.abs() <= 1e10) {
        if p.iter().any(|c| c.abs() > 1e5) {
            add(C_FAR, 1);
        }
        p
    } else {
        add(C_NAN_CPU, 1);
        [f32::from_bits(NAN); 3]
    }
}

/// The title's quantised positions (format 16) as float3 (checked in `LoadTriangles`; the header's place at VB-0x20
/// is Darner's reading, checked here by the count of positions past 1e5).
fn decode_quantised(vb: u64, vertices: u32, stride: u64) -> Option<Vec<u8>> {
    let stride = (stride & 0x7FFF).max(8);
    let head = title(vb.checked_sub(0x20)?, 0x20)?;
    let f = |k: usize| f32::from_bits(dword(&head, k * 4));
    let (bias, swizzle, scale) = ([f(0), f(1), f(2)], dword(&head, 12), [f(4), f(5), f(6)]);
    if !bias.iter().chain(&scale).all(|c| c.is_finite()) {
        return None;
    }
    let raw = title(vb, (u64::from(vertices.saturating_sub(1)) * stride + 8) as usize)?;
    let mut out = Vec::with_capacity(vertices as usize * 12);
    for i in 0..vertices as usize {
        let at = i * stride as usize;
        let (w0, w1) = (dword(&raw, at), dword(&raw, at + 4));
        let q = [w0 >> 8, ((w1 & 0xFFFF) << 8) | (w0 & 0xFF), w1 >> 16];
        let [a, b, c] = [0, 1, 2].map(|k| scale[k].mul_add(q[k] as f32, bias[k]));
        let p = sane(match swizzle {
            0 => [c, b, a],
            1 => [b, c, a],
            _ => [a, b, c],
        });
        for v in p {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    Some(out)
}

/// Float3 positions from title memory on the CPU (vertices outside title buffers).
fn read_floats(vb: u64, vertices: u32, stride: u64) -> Option<Vec<u8>> {
    let stride = (stride & 0x7FFF).max(12);
    let raw = title(vb, (u64::from(vertices.saturating_sub(1)) * stride + 12) as usize)?;
    let mut out = Vec::with_capacity(vertices as usize * 12);
    for i in 0..vertices as usize {
        let at = i * stride as usize;
        for v in sane([0, 1, 2].map(|k| f32::from_bits(dword(&raw, at + k * 4)))) {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    Some(out)
}

/// Where a geometry's vertices come from.
enum Vertices {
    /// A title buffer's copy on the card: (address, stride), sanitised into the op's buffer at this offset.
    Card(u64, u64, u64),
    Data(Data),
    Inactive,
}

struct Geometry {
    vertices: Vertices,
    count: u32,
    index: Option<(Data, bool)>,
    transform: Option<usize>,
    flags: u32,
    /// (RT4, round 2b) The provenance word ([`geo_info`]).
    info: u32,
    /// (RT4, round 2b) The index format as [`geo_info`] names it.
    index_code: u32,
}

/// (RT4, round 2) A fast hash of title bytes (not cryptographic: it tells changed bytes from the same).
fn quick_hash(bytes: &[u8], seed: u64) -> u64 {
    let mut h = seed ^ 0x9E37_79B9_7F4A_7C15 ^ (bytes.len() as u64).wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    let mut words = bytes.chunks_exact(8);
    for w in &mut words {
        let x = u64::from_le_bytes(w.try_into().unwrap_or([0; 8]));
        h = (h ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
    }
    for &b in words.remainder() {
        h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3);
    }
    h ^ (h >> 31)
}

/// (RT4, round 2) The quantised positions' title bytes (header and vertices), hashed.
fn quantised_source(vb: u64, vertices: u32, stride: u64) -> Option<u64> {
    let stride = (stride & 0x7FFF).max(8);
    let head = title(vb.checked_sub(0x20)?, 0x20)?;
    let raw = title(vb, (u64::from(vertices.saturating_sub(1)) * stride + 8) as usize)?;
    Some(quick_hash(&raw, quick_hash(&head, 2)))
}

/// (RT4, round 2) The meshlet-packed indices' title bytes (header, meshlet headers, packed triangles, the index
/// table as far as [`decode_meshlet`] reads it), hashed.
fn meshlet_source(ib: u64, triangles: u32) -> Option<u64> {
    let head = title(ib, 12)?;
    let (meshlets, packed) = (dword(&head, 0) & 0x1_FFFF, dword(&head, 4));
    let packed_at = 12 + u64::from(meshlets) * 16;
    let indices_at = packed_at + u64::from(packed) * 4;
    let headers = title(ib + 12, meshlets as usize * 16)?;
    let tris = title(ib + packed_at, triangles.min(packed) as usize * 4)?;
    let mut most = 0u64;
    for p in tris.chunks_exact(4).map(|c| dword(c, 0)) {
        let (m, loc) = ((p >> 21) & 0x7FF, [p & 0x7F, (p >> 7) & 0x7F, (p >> 14) & 0x7F]);
        if m < meshlets {
            let base = ((dword(&headers, m as usize * 16) << 2) & 0x1_0000) | (dword(&headers, m as usize * 16 + 4) & 0xFFFF);
            most = most.max(u64::from(base + loc.iter().max().copied().unwrap_or(0)) + 1);
        }
    }
    let table = title(ib + indices_at, (most * 2) as usize)?;
    Some(quick_hash(&table, quick_hash(&tris, quick_hash(&headers, quick_hash(&head, 3)))))
}

/// (RT4, round 2) A cached decode still stands for the title's bytes (counted when not).
fn fresh(d: &Decoded, source: Option<u64>) -> bool {
    let same = source.is_some_and(|s| s == d.source);
    if !same {
        add(C_CACHE_STALE, 1);
    }
    same
}

/// (RT4, round 2f) `VICTORY_HW_RT_REHYD_READ` (on unless `0`): a rehydrated bottom level's own structure (the
/// title's prebuilt blob, unpacked by the title on the card after the rehydration; its CPU copy stays packed, run
/// rt-hwxv2-prison) is read back from its card copy READ_AFTER frames after our build, parsed and compared with what
/// we built from its descs: counted, the first structures logged.
fn rehyd_read() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HW_RT_REHYD_READ").is_none_or(|v| v != "0"))
}

/// (RT4, round 2f) `VICTORY_HW_RT_REHYD_TITLE=1` (off until proven): a rehydrated bottom level read back and parsed
/// is built again from the title's own triangles (one geometry, its vertices in the order the title's walk tests
/// them), so its triangle set and winding are the title's. A read-back that fails changes nothing.
fn rehyd_title() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HW_RT_REHYD_TITLE").is_some_and(|v| v == "1"))
}

/// Frames after our build before a structure is read back (the title's unpacking has run on the card by then).
const READ_AFTER: u64 = 4;
/// The largest structure read back (round 2h: 4 MB, 64 page passes at most).
const READ_MOST: u64 = 4 << 20;
/// (RT4, round 2k) A structure read and walked is read once more this many frames after our build (the first
/// [`LATE_MOST`] structures): whether leaves with all-zero vertices are filled later (by a refit or a later stage).
const READ_LATE: u64 = 300;
const LATE_MOST: u64 = 512;
/// (RT4, round 2g) The first read of a structure: its header and, for small ones, all of it.
const READ_FIRST: u64 = 64 << 10;
/// Read-backs recorded and not yet read, at most.
const READS_IN_FLIGHT: u64 = 16;
/// Read-backs recorded by one op, at most.
const READS_AN_OP: usize = 2;
/// Structures waiting for a read-back, at most (more are not queued).
const WANTED_MOST: usize = 4096;
static IN_FLIGHT: AtomicU64 = AtomicU64::new(0);
/// (RT4, round 2f) Read-backs read and parsed since the start (exact; the line's rates round).
static READS_OK: AtomicU64 = AtomicU64::new(0);

/// What a list's ops read back: the read-back buffer, the build, the frame we built it.
pub(crate) type Reads = Mutex<Vec<(ID3D12Resource, Build, u64)>>;

/// A position on a 1 cm grid.
fn cell(p: [f32; 3]) -> (i32, i32, i32) {
    let q = |c: f32| (c * 100.0).round().clamp(-2.0e9, 2.0e9) as i32;
    (q(p[0]), q(p[1]), q(p[2]))
}

/// (RT4, round 2f) The triangles of a title bottom level read back whole: header dword 0 version 6 with the marks in
/// the high half (0x8000 a bottom level, 0x100 still packed), dword 3 the leaves, dword 13 their byte offset (RT1's
/// `leafcensus.py` reading); a leaf of 64 bytes holds the vertices, triangle 0 = vertices 0,1,2 and, when dword 12
/// bit 7 is set, triangle 1 = 1,3,2 (`victory_shader::bvh::TRIANGLE_VERTICES`, the walk's own reading). Nine floats a
/// triangle; a triangle with a coordinate not finite is left out. (triangles, leaves, marks) or why not.
fn title_triangles(bytes: &[u8]) -> Result<(Vec<u8>, usize, u32), &'static str> {
    if bytes.len() < 64 {
        return Err("shorter than a header");
    }
    let (version, marks) = (dword(bytes, 0) & 0xFFFF, dword(bytes, 0) >> 16);
    if version != 6 {
        return Err("not version 6");
    }
    if marks & 0x8000 == 0 {
        return Err("not a bottom level");
    }
    if marks & 0x100 != 0 {
        return Err("still packed on the card");
    }
    let (leaves, at) = (dword(bytes, 12) as usize, dword(bytes, 52) as usize);
    if leaves == 0 || at % 64 != 0 || at < 64 || at.saturating_add(leaves.saturating_mul(64)) > bytes.len() {
        return Err("leaves out of range");
    }
    let mut out = Vec::with_capacity(leaves * 72);
    for leaf in bytes[at..at + leaves * 64].chunks_exact(64) {
        let v = |k: usize| [0, 1, 2].map(|c| f32::from_bits(dword(leaf, (k * 3 + c) * 4)));
        let mut tris = vec![[v(0), v(1), v(2)]];
        if dword(leaf, 48) & 0x80 != 0 {
            tris.push([v(1), v(3), v(2)]);
        }
        for t in tris {
            if t.iter().flatten().all(|c| c.is_finite()) {
                for c in t.iter().flatten() {
                    out.extend_from_slice(&c.to_le_bytes());
                }
            }
        }
    }
    if out.is_empty() {
        return Err("no finite triangle");
    }
    Ok((out, leaves, marks))
}

/// Nine floats (36 bytes) as a triangle.
fn tri_at(t: &[u8]) -> [[f32; 3]; 3] {
    let f = |k: usize| f32::from_bits(dword(t, k * 4));
    [[f(0), f(1), f(2)], [f(3), f(4), f(5)], [f(6), f(7), f(8)]]
}

/// A title bottom level's bounds (header dwords 4-9: minimum x y z, maximum x y z).
fn header_bounds(bytes: &[u8]) -> ([f32; 3], [f32; 3]) {
    let f = |k: usize| f32::from_bits(dword(bytes, k * 4));
    ([f(4), f(5), f(6)], [f(7), f(8), f(9)])
}

/// (RT4, round 2j) A triangle a ray can hit sensibly: finite, with an area, inside the structure's bounds (1 % of
/// their size and 1 cm to spare; not tested when the bounds are not finite).
fn sound(t: &[[f32; 3]; 3], lo: [f32; 3], hi: [f32; 3]) -> bool {
    if !t.iter().flatten().all(|c| c.is_finite()) {
        return false;
    }
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let (e0, e1) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let n = [e0[1] * e1[2] - e0[2] * e1[1], e0[2] * e1[0] - e0[0] * e1[2], e0[0] * e1[1] - e0[1] * e1[0]];
    if n[0] * n[0] + n[1] * n[1] + n[2] * n[2] <= 1e-12 {
        return false;
    }
    let bounded = lo.iter().chain(&hi).all(|c| c.is_finite()) && (0..3).all(|a| lo[a] <= hi[a]);
    !bounded
        || (0..3).all(|a| {
            let pad = 0.01 * (hi[a] - lo[a]) + 0.01;
            t.iter().all(|p| p[a] >= lo[a] - pad && p[a] <= hi[a] + pad)
        })
}

/// (RT4, round 2j) What the title's walk finds in a bottom level read back: nodes reached by kind, box nodes with no
/// child, pointers past the bytes, the triangles reached and how many are [`sound`].
#[derive(Default)]
struct Walked {
    reached: [u64; 8],
    empty: u64,
    past: u64,
    tris: Vec<[[f32; 3]; 3]>,
    good: u64,
    /// (round 2k) Triangles in leaves whose twelve vertex dwords are all zero (not in `tris`).
    zero: u64,
}

/// (RT4, round 2k) The title's leaves hold their vertices in a frame of the structure's own: per axis a, the value
/// is (position - offset) * 2^(e - 127), e = header dword 15 byte a; the offset is the bounds' centre on an axis whose
/// bounds do not span 0 when byte 3 has bit 0x40, else 0 (found in rt-hwxv7-prison's dump: with it, 1,107 of 1,111
/// matched triangles of 24 structures had our winding). Per axis (scale back, offset).
fn leaf_frame(bytes: &[u8]) -> [(f32, f32); 3] {
    let (lo, hi) = header_bounds(bytes);
    let d15 = dword(bytes, 60);
    let centred = d15 >> 24 & 0x40 != 0;
    std::array::from_fn(|a| {
        let e = (d15 >> (8 * a)) & 0xFF;
        let back = (2f64).powi(127 - e as i32) as f32;
        let offset = if centred && (lo[a] > 0.0 || hi[a] < 0.0) { (lo[a] + hi[a]) * 0.5 } else { 0.0 };
        (back, offset)
    })
}

/// (RT4, round 2j) A title bottom level read back, walked as the title's walk does (`CS_RaytraceShadows_Mixed`'s
/// loops: after an instance node the walk goes on at the pointer in the instance's dword 14 from the base in its
/// dword 15; the builder puts the bottom level's root pointer in header dword 12): from header dword 12, a node
/// pointer (kind in bits 2:0, the node at `(pointer >> 3) << 6` from the structure's start, as
/// `victory_shader::bvh::node_address` with the structure as the base), through box nodes (kind 4: 64 bytes, 5: 128;
/// child pointers in dwords 0-3, `0xffff_ffff` none) to triangle nodes (kinds 0-3: triangle k of the node, the
/// input triangle's vertices in its own order by `bvh::triangle_vertices`). Each pointer once.
/// The reading in a row from dword 13 ([`title_triangles`]) is Prometheus 0.6's (its decode pass, read only; written
/// anew); RT1's census found it 99.8 % unsound in our Series S dump, and round 2h's read-backs matched none of ours.
fn walk_title(bytes: &[u8]) -> Walked {
    let mut w = Walked::default();
    if bytes.len() < 64 {
        return w;
    }
    let (lo, hi) = header_bounds(bytes);
    let frame = leaf_frame(bytes);
    let mut stack = vec![dword(bytes, 48)];
    let mut seen: HashSet<u32> = HashSet::new();
    let mut tested: HashSet<(usize, u32)> = HashSet::new();
    while let Some(p) = stack.pop() {
        if seen.len() >= 1 << 20 || !seen.insert(p) {
            continue;
        }
        let kind = (p & 7) as usize;
        w.reached[kind] += 1;
        let at = ((p & !7) as usize) << 3;
        let len = if kind == 5 { 128 } else { 64 };
        let Some(node) = bytes.get(at..at + len) else {
            w.past += 1;
            continue;
        };
        match kind {
            4 | 5 => {
                let before = stack.len();
                stack.extend((0..4).map(|c| dword(node, c * 4)).filter(|&c| c != u32::MAX));
                if stack.len() == before {
                    w.empty += 1;
                }
            }
            0..=3 => {
                let mut words = [0u32; 28];
                for (i, x) in words.iter_mut().take(16).enumerate() {
                    *x = dword(node, i * 4);
                }
                // (round 2k) The walk's pair (its code after the node test: a node reached as triangle 0 whose dword 12
                // has bit 7 tests triangle 1 too); dword 12 is then the title's own, not a fifth vertex.
                let mut ks = vec![kind as u32];
                if kind == 0 && words[12] & 0x80 != 0 {
                    ks.push(1);
                }
                let zero = words[..12].iter().all(|&x| x == 0);
                for k in ks {
                    if !tested.insert((at, k)) {
                        continue;
                    }
                    if zero {
                        w.zero += 1;
                        continue;
                    }
                    let t: [[f32; 3]; 3] = victory_shader::bvh::triangle_vertices(&words, k)
                        .map(|p| std::array::from_fn(|a| p[a] * frame[a].0 + frame[a].1));
                    if sound(&t, lo, hi) {
                        w.good += 1;
                    }
                    w.tris.push(t);
                }
            }
            _ => {}
        }
    }
    w
}

/// (RT4, round 2f) The triangles we build for a bottom level from its descs (vertices decoded on the CPU, indices as
/// we give them, winding flips included, the geometry's transform applied): per triangle its geometry and corners.
fn our_triangles(b: &Build) -> Vec<(usize, [[f32; 3]; 3])> {
    let mut out = Vec::new();
    for (gi, g) in b.geometries.iter().enumerate() {
        let Some(t) = g else { continue };
        let flip = t.stride & 0x8000 != 0;
        let positions = match t.vertex_format {
            QUANT24 => decode_quantised(t.vb, t.vertices, t.stride),
            6 => read_floats(t.vb, t.vertices, t.stride),
            _ => None,
        };
        let Some(positions) = positions else { continue };
        let n = positions.len() / 12;
        let at = |k: usize| [0, 1, 2].map(|c| f32::from_bits(dword(&positions, k * 12 + c * 4)));
        let indices: Vec<u32> = match t.index_format {
            0 => (0..n as u32).collect(),
            MESHLET => decode_meshlet(t.ib, t.indices / 3, t.vertices, flip)
                .map(|d| d.chunks_exact(2).map(|c| u32::from(u16::from_le_bytes([c[0], c[1]]))).collect())
                .unwrap_or_default(),
            57 => read_indices(t.ib, t.indices, false, t.vertices, flip)
                .map(|d| d.chunks_exact(2).map(|c| u32::from(u16::from_le_bytes([c[0], c[1]]))).collect())
                .unwrap_or_default(),
            39 | 42 => read_indices(t.ib, t.indices, true, t.vertices, flip)
                .map(|d| d.chunks_exact(4).map(|c| dword(c, 0)).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let m = if t.transform == 0 { None } else { title(t.transform, 48) };
        let place = |p: [f32; 3]| match &m {
            None => p,
            Some(m) => {
                let r = |row: usize| {
                    let e = |c: usize| f32::from_bits(dword(m, (row * 4 + c) * 4));
                    e(0) * p[0] + e(1) * p[1] + e(2) * p[2] + e(3)
                };
                [r(0), r(1), r(2)]
            }
        };
        for tri in indices.chunks_exact(3) {
            if tri.iter().any(|&i| i as usize >= n) {
                continue;
            }
            out.push((gi, [place(at(tri[0] as usize)), place(at(tri[1] as usize)), place(at(tri[2] as usize))]));
        }
    }
    out
}

/// A triangle's corners on the 1 cm grid, sorted, and whether its order is an odd turn of the sorted one (its
/// winding); `None` when two corners share a cell.
fn tri_key(t: &[[f32; 3]; 3]) -> Option<([(i32, i32, i32); 3], bool)> {
    let c = [cell(t[0]), cell(t[1]), cell(t[2])];
    if c[0] == c[1] || c[1] == c[2] || c[0] == c[2] {
        return None;
    }
    let mut sorted = c;
    sorted.sort_unstable();
    let inversions = usize::from(c[0] > c[1]) + usize::from(c[0] > c[2]) + usize::from(c[1] > c[2]);
    Some((sorted, inversions % 2 == 1))
}

/// (RT4, round 2f) The title's triangles of a structure against ours: counted; the first 40 structures and those
/// that differ by more than 1 % (200 lines at most) logged with each of our geometries.
fn compare(b: &Build, title_tris: &[u8], leaves: usize, marks: u32, walked: bool) {
    // (round 2j) The reading in a row from dword 13, or the walk from the root ([`walk_title`]): their own counters.
    static LOGGED_ROW: AtomicU64 = AtomicU64::new(0);
    static LOGGED_WALK: AtomicU64 = AtomicU64::new(0);
    let (logged, counters, how) = if walked {
        (&LOGGED_WALK, [C_RD_WALK_TITLE, C_RD_WALK_SAME, C_RD_WALK_REVERSED, C_RD_WALK_TITLE_ONLY, C_RD_WALK_OURS_ONLY], "walked from its root")
    } else {
        (&LOGGED_ROW, [C_RD_TRI_TITLE, C_RD_TRI_SAME, C_RD_TRI_REVERSED, C_RD_TRI_TITLE_ONLY, C_RD_TRI_OURS_ONLY], "its leaves in a row")
    };
    let ours = our_triangles(b);
    let mut map: HashMap<[(i32, i32, i32); 3], (usize, bool)> = HashMap::with_capacity(ours.len());
    let mut per_geo: Vec<[u64; 3]> = vec![[0; 3]; b.geometries.len()]; // ours, same, reversed
    for (g, t) in &ours {
        if let Some((k, odd)) = tri_key(t) {
            per_geo[*g][0] += 1;
            map.insert(k, (*g, odd));
        }
    }
    let (mut total, mut same, mut reversed, mut only) = (0u64, 0u64, 0u64, 0u64);
    for t in title_tris.chunks_exact(36) {
        let Some((k, odd)) = tri_key(&tri_at(t)) else { continue };
        total += 1;
        match map.remove(&k) {
            Some((g, o)) if o == odd => {
                same += 1;
                per_geo[g][1] += 1;
            }
            Some((g, _)) => {
                reversed += 1;
                per_geo[g][2] += 1;
            }
            None => only += 1,
        }
    }
    let ours_only = map.len() as u64;
    add(counters[0], total);
    add(counters[1], same);
    add(counters[2], reversed);
    add(counters[3], only);
    add(counters[4], ours_only);
    let off = reversed + only + ours_only;
    let n = logged.load(Relaxed);
    if n < 40 || (off * 100 > total.max(1) && n < 200) {
        logged.fetch_add(1, Relaxed);
        let geos: Vec<String> = b
            .geometries
            .iter()
            .zip(&per_geo)
            .enumerate()
            .map(|(i, (g, c))| {
                let v = g.as_ref().map_or(0, |t| t.vertices);
                format!("{i} ({v} vertices): {} triangles, same {}, reversed {}, not in the title's {}", c[0], c[1], c[2], c[0] - c[1] - c[2])
            })
            .collect();
        tracing::info!(
            "hardware ray tracing (round 2f): rehydrated bottom level {:#x} read back from its card copy ({} bytes, marks \
             {marks:#x}, {leaves} leaves), {how}: the title's triangles {total}: same winding in ours {same}, the other \
             {reversed}, not in ours {only}; ours not in the title's {ours_only}; our geometries: {}",
            b.dest,
            b.size,
            geos.join("; ")
        );
    }
}

/// (RT4, round 2f) One geometry of the title's own triangles (non-indexed, opaque), its vertices cached by address and
/// content; `None` when they cannot be placed (then the build is made from the descs as before).
fn title_geometry(book: &mut Book, pad: &mut Scratchpad, dest: u64, tris: &[u8]) -> Option<Geometry> {
    let count = (tris.len() / 12) as u32;
    if count < 3 {
        return None;
    }
    let key = (dest, count, 0, 0x7E00_0000);
    let source = quick_hash(tris, 5);
    let data = match book.cache.get(&key).copied().filter(|d| d.source == source) {
        Some(d) => Data::Cached(d),
        None => put_bytes(book, pad, key, tris, count, Some(source))?,
    };
    Some(Geometry {
        vertices: Vertices::Data(data),
        count,
        index: None,
        transform: None,
        flags: 1,
        info: 1 << 9 | count.min((1 << 19) - 1) << 12,
        index_code: 0,
    })
}

fn readback_buffer(device: &ID3D12Device, size: u64) -> Option<ID3D12Resource> {
    let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(256),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation.
    unsafe { device.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made) }.ok()?;
    made
}

/// (RT4, round 2f) At the end of an op: at most READS_AN_OP waiting structures READ_AFTER frames old, still ours and
/// still rehydrated, with a card copy of all their bytes, are copied by a pass of ours (the card copy read as a root
/// view, as the vertex pass does) into a pooled buffer and from there into a read-back buffer the list keeps until
/// its reset ([`reads_done`]). Asynchronous and bounded (READS_IN_FLIGHT). Whether it bound our pipeline.
fn issue_reads(list: &HostList, m: &Manager, frame: u64) -> bool {
    if !rehyd_read() {
        return false;
    }
    let mut todo: Vec<(Build, u64, Vec<(u64, u64, ID3D12Resource)>)> = Vec::new();
    {
        let mut book = m.book.lock().unwrap_or_else(|e| e.into_inner());
        let looks = book.wanted.len().min(8);
        for _ in 0..looks {
            let Some(mut w) = book.wanted.pop_front() else { break };
            // (The frame counter may move between the op's start and the queueing: a frame either way.)
            // (round 2k) A late read asks only that the structure is still ours and rehydrated (a refit the title asked
            // builds it again).
            let same = book.map.get(&w.build.dest).is_some_and(|h| {
                !h.top && h.rehydrated && (w.build.first_zero.is_some() || h.built.load(Relaxed).abs_diff(w.frame) <= 1)
            });
            if !same {
                add(if w.build.first_zero.is_some() { C_RD_LATE_GONE } else { C_RD_GONE }, 1);
                continue;
            }
            if w.frame + w.wait > frame || todo.len() >= READS_AN_OP || IN_FLIGHT.load(Relaxed) + todo.len() as u64 >= READS_IN_FLIGHT {
                book.wanted.push_back(w);
                continue;
            }
            // The call's size may be the packed one: read up to twice it (64 KiB more at least), never past the
            // card copy's end (a root view is not bounded) nor past READ_MOST.
            // (round 2g) 0: a first read of READ_FIRST bytes; else the extent named (round 2h: by the packed header).
            // (round 2h) A structure lies in title memory outside buffer objects: its pages are the memory module's
            // arena pages, one 64 KiB page anywhere on the card each (`memory::card_pages`).
            let read = if w.build.size == 0 { READ_FIRST } else { w.build.size.next_multiple_of(16) };
            let Some(pages) = crate::memory::card_pages(w.build.dest, read) else {
                w.tries += 1;
                if w.tries < 30 {
                    book.wanted.push_back(w);
                } else {
                    add(C_RD_NO_COPY, 1);
                }
                continue;
            };
            let mut b = w.build;
            b.size = read;
            todo.push((b, w.frame, pages));
        }
    }
    if todo.is_empty() {
        return false;
    }
    let l = &list.list;
    let mut bound = false;
    for (b, built, pages) in todo {
        let size = b.size;
        let Some(back) = readback_buffer(&m.device, size) else { continue };
        let Some(ours) = m.book.lock().unwrap_or_else(|e| e.into_inner()).take(&m.device, 0, size, frame) else { continue };
        // SAFETY: a live buffer.
        let ours_va = unsafe { ours.buffer.GetGPUVirtualAddress() };
        let count = (size / 16) as u32;
        let _ = count;
        // SAFETY: an open list; each page's card copy holds its 64 KiB (the memory module's arena page), ours and
        // the read-back buffer hold at least `size`; all kept by the list.
        unsafe {
            l.SetComputeRootSignature(&m.root);
            l.SetPipelineState(&m.copy);
            for (page, va, _) in &pages {
                // The part of [dest, dest + size) on this page.
                let from = b.dest.max(*page);
                let to = (b.dest + size).min(page + (1 << 16));
                if to <= from {
                    continue;
                }
                let n = ((to - from) / 16) as u32;
                let words = [n, 0u32];
                l.SetComputeRoot32BitConstants(0, 2, words.as_ptr().cast(), 0);
                l.SetComputeRootShaderResourceView(1, va + (from - page));
                l.SetComputeRootUnorderedAccessView(2, ours_va + (from - b.dest));
                l.Dispatch(n.div_ceil(64), 1, 1);
            }
            uav_barrier(l);
            transition(l, &ours.buffer, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
            l.CopyBufferRegion(&back, 0, &ours.buffer, 0, size);
            transition(l, &ours.buffer, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        }
        bound = true;
        list.keep(&ours.buffer);
        for (_, _, buffer) in &pages {
            list.keep(buffer);
        }
        list.keep(&back);
        m.book.lock().unwrap_or_else(|e| e.into_inner()).give(ours.buffer.as_raw() as usize, frame, false);
        IN_FLIGHT.fetch_add(1, Relaxed);
        add(C_RD_ISSUED, 1);
        list.rt_reads.lock().unwrap_or_else(|e| e.into_inner()).push((back, b, built));
    }
    bound
}

/// (RT4, round 2m) After an op's bottom levels (and a barrier): the compacted size of each static built for compaction
/// into a pooled buffer, copied into a read-back buffer the list keeps; read at its reset ([`sizes_read`]).
/// `statics`: guest address, region address, region bytes.
fn emit_sizes(list: &HostList, l4: &ID3D12GraphicsCommandList4, m: &Manager, statics: &[(u64, u64, u64)], frame: u64) {
    if statics.is_empty() {
        return;
    }
    let bytes = (statics.len() * 8) as u64;
    let Some(back) = readback_buffer(&m.device, bytes) else { return };
    let Some(t) = m.book.lock().unwrap_or_else(|e| e.into_inner()).take(&m.device, 0, bytes, frame) else { return };
    let l = &list.list;
    // SAFETY: a live buffer.
    let va = unsafe { t.buffer.GetGPUVirtualAddress() };
    // SAFETY: an open list; the structures were built before the barrier the caller recorded; our buffers are kept.
    unsafe {
        for (i, (_, at, _)) in statics.iter().enumerate() {
            l4.EmitRaytracingAccelerationStructurePostbuildInfo(
                &D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC {
                    DestBuffer: va + 8 * i as u64,
                    InfoType: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_COMPACTED_SIZE,
                },
                &[*at],
            );
        }
        uav_barrier(l);
        transition(l, &t.buffer, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
        l.CopyBufferRegion(&back, 0, &t.buffer, 0, bytes);
        transition(l, &t.buffer, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
    }
    list.keep(&t.buffer);
    list.keep(&back);
    m.book.lock().unwrap_or_else(|e| e.into_inner()).give(t.buffer.as_raw() as usize, frame, false);
    let entries: Vec<(u64, u64, u64)> = statics.iter().map(|&(dest, _, size)| (dest, frame, size)).collect();
    let marker = Build {
        dest: 0,
        top: false,
        flags: 0,
        geometries: Vec::new(),
        instances: Vec::new(),
        descs_at: 0,
        rehydrated: false,
        size: bytes,
        title_tris: None,
        first_zero: None,
        sizes: Some(Arc::new(entries)),
        stamps: None,
    };
    list.rt_reads.lock().unwrap_or_else(|e| e.into_inner()).push((back, marker, frame));
}

/// (RT4, round 2m) Compacted sizes read back: a static whose compacted size is at least 4 KiB smaller is queued.
fn sizes_read(entries: &[(u64, u64, u64)], bytes: &[u8]) {
    let Some(m) = manager() else { return };
    let mut book = m.book.lock().unwrap_or_else(|e| e.into_inner());
    for (i, &(dest, built, size)) in entries.iter().enumerate() {
        if bytes.len() < i * 8 + 8 {
            break;
        }
        add(C_CP_SIZED, 1);
        let compacted = qword(bytes, i * 8).next_multiple_of(ALIGN);
        if compacted > 0 && compacted + 4096 <= size && book.compact.len() < 1 << 16 {
            book.compact.push((dest, built, compacted));
            add(C_CP_QUEUED, 1);
        }
    }
}

/// (RT4, round 2m) At an op's start: structures whose compaction copy is READY frames old move to their compacted
/// region (if still the same build and alone in their region), the old region goes back; then up to 64 queued
/// compactions get a region and their copy is recorded.
fn compaction_step(list: &HostList, l4: &ID3D12GraphicsCommandList4, book: &mut Book, m: &Manager, frame: u64) {
    let due: Vec<(u64, u64, Arc<Region>, u64, bool)> = {
        let (due, wait): (Vec<_>, Vec<_>) = std::mem::take(&mut book.swaps).into_iter().partition(|s| s.3 + READY <= frame);
        book.swaps = wait;
        due
    };
    for (dest, built, region, _, moving) in due {
        let same = book.map.get(&dest).filter(|h| !h.top && h.built.load(Relaxed) == built && Arc::strong_count(&h.region) == 1).cloned();
        match same {
            Some(h) => {
                let moved = Arc::new(Host {
                    region: region.clone(),
                    top: false,
                    update: h.update,
                    shape: h.shape,
                    ready: h.ready,
                    built: AtomicU64::new(built),
                    named: AtomicU64::new(h.named.load(Relaxed)),
                    excluded: h.excluded,
                    geos: h.geos.clone(),
                    snapshot: None,
                    rehydrated: h.rehydrated,
                });
                let saved = h.region.size.saturating_sub(region.size);
                let old = Arc::clone(&h.region);
                drop(h);
                if let Some(prev) = book.map.insert(dest, moved) {
                    drop(prev);
                }
                book.give_back(old, frame);
                if moving {
                    add(C_MOVED, 1);
                } else {
                    add(C_CP_SWAPPED, 1);
                    add(C_CP_SAVED, saved);
                    CP_SAVED_TOTAL.fetch_add(saved, Relaxed);
                }
            }
            None => {
                book.give_back(region, frame);
                add(C_CP_DROPPED, 1);
            }
        }
    }
    // (round 2p) Empty arenas go back; an arena with few bytes alive is emptied by moving its structures out.
    book.release_empty(frame);
    let mut copies: Vec<(u64, u64, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE)> = Vec::new();
    let placeholder_arena = m.placeholder.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|p| p.0.arena);
    if book.draining.is_none() && book.arena_bytes() > book.held + DRAIN_SLACK {
        book.draining = (0..book.arenas.len())
            .filter(|&i| book.arenas[i].is_some() && book.live[i] > 0 && Some(i) != placeholder_arena && !book.undrainable.contains(&i))
            .min_by_key(|&i| book.live[i]);
        book.drain_scan = 0;
        book.drain_idle = 0;
    }
    if let Some(d) = book.draining
        && frame >= book.drain_scan + DRAIN_EVERY
    {
        book.drain_scan = frame;
        let moving: std::collections::HashSet<u64> = book.swaps.iter().map(|s| s.0).collect();
        let picked: Vec<(u64, u64, u64, u64)> = book
            .map
            .iter()
            .filter(|(k, h)| {
                !h.top && h.region.arena == d && Arc::strong_count(&h.region) == 1 && h.ready <= frame && !moving.contains(*k)
            })
            .take(64)
            .map(|(&k, h)| (k, h.built.load(Relaxed), h.region.size, h.region.va))
            .collect();
        // (round 2r) Nothing to move while bytes stay alive there (and no move of it is pending): after
        // DRAIN_IDLE_SCANS such scans the arena is passed over and another is picked.
        if picked.is_empty() && !book.swaps.iter().any(|s| s.4 && s.2.arena != d && book.map.get(&s.0).is_some_and(|h| h.region.arena == d)) {
            book.drain_idle += 1;
            if book.drain_idle >= DRAIN_IDLE_SCANS {
                book.undrainable.insert(d);
                book.draining = None;
                add(C_DRAIN_SKIPPED, 1);
            }
        } else {
            book.drain_idle = 0;
        }
        for (dest, built, size, from) in picked {
            let Some(r) = book.region(&m.device, size, frame) else { break };
            copies.push((r.va, from, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE_CLONE));
            book.swaps.push((dest, built, r, frame, true));
            add(C_MOVES, 1);
        }
    }
    let n = if compact_on() { book.compact.len().min(64) } else { 0 };
    let todo: Vec<(u64, u64, u64)> = book.compact.drain(..n).collect();
    for (dest, built, size) in todo {
        let Some(old_va) =
            book.map.get(&dest).filter(|h| !h.top && h.built.load(Relaxed) == built && Arc::strong_count(&h.region) == 1).map(|h| h.region.va)
        else {
            add(C_CP_DROPPED, 1);
            continue;
        };
        let Some(r) = book.region(&m.device, size, frame) else { continue };
        copies.push((r.va, old_va, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE_COMPACT));
        book.swaps.push((dest, built, r, frame, false));
    }
    if copies.is_empty() {
        return;
    }
    for a in book.arenas.iter().flatten() {
        list.keep(&a.0);
    }
    #[cfg(feature = "diagnostics")]
    list.pass_begin(crate::host::passtimes::Kind::Layer, || Arc::from("hwrt:HW_RT_Compact"));
    let stamp = stamp_begin(&list.list);
    // SAFETY: an open list; both regions lie in our arenas (kept); the sources were built frames ago.
    unsafe {
        for (to, from, mode) in &copies {
            l4.CopyRaytracingAccelerationStructure(*to, *from, *mode);
        }
        uav_barrier(&list.list);
    }
    if let Some(i) = stamp {
        stamp_end(&list.list, i);
        stamps_taken(list, vec![(2, i)]);
    }
    #[cfg(feature = "diagnostics")]
    list.pass_end();
    add(C_CP_COPIED, copies.iter().filter(|c| c.2 == D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE_COMPACT).count() as u64);
}

/// (RT4, round 2i) `VICTORY_HW_RT_REHYD_DUMP=<folder>`: the first 24 structures read back are written there for a
/// look offline (round 2h's parse found the right triangle counts for one geometry at most and no corner matching
/// ours): `<dest>.bin` the bytes read from the card, `<dest>-ours.bin` our triangles (geometry index as u32, then nine
/// floats each), `<dest>.txt` each geometry desc (vertex and index format, counts, stride, buffers, transform) and our
/// decode's first eight positions.
fn dump_read(b: &Build, bytes: &[u8]) {
    static FOLDER: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    static DONE: AtomicU64 = AtomicU64::new(0);
    let Some(folder) = FOLDER.get_or_init(|| std::env::var_os("VICTORY_HW_RT_REHYD_DUMP").map(std::path::PathBuf::from)) else {
        return;
    };
    if DONE.fetch_add(1, Relaxed) >= 24 {
        return;
    }
    let _ = std::fs::create_dir_all(folder);
    let name = format!("{:x}", b.dest);
    let _ = std::fs::write(folder.join(format!("{name}.bin")), bytes);
    // (round 2j) What title memory holds there (the packed structure the title streamed in), as far as it reads.
    if let Some(cpu) = [b.size.min(1 << 20) as usize, 1 << 16, 1 << 12].into_iter().find_map(|n| title(b.dest, n)) {
        let _ = std::fs::write(folder.join(format!("{name}-cpu.bin")), cpu);
    }
    let mut ours = Vec::new();
    for (g, t) in our_triangles(b) {
        ours.extend_from_slice(&(g as u32).to_le_bytes());
        for c in t.iter().flatten() {
            ours.extend_from_slice(&c.to_le_bytes());
        }
    }
    let _ = std::fs::write(folder.join(format!("{name}-ours.bin")), ours);
    let mut text = String::new();
    for (i, g) in b.geometries.iter().enumerate() {
        match g {
            None => text += &format!("geometry {i}: not triangles\n"),
            Some(t) => {
                text += &format!(
                    "geometry {i}: flags {:#x} vertex format {} vertices {} stride {:#x} vb {:#x} index format {} indices {} ib {:#x} transform {:#x}\n",
                    t.flags, t.vertex_format, t.vertices, t.stride, t.vb, t.index_format, t.indices, t.ib, t.transform
                );
                let p = match t.vertex_format {
                    QUANT24 => decode_quantised(t.vb, t.vertices, t.stride),
                    6 => read_floats(t.vb, t.vertices, t.stride),
                    _ => None,
                };
                if let Some(p) = p {
                    let first: Vec<String> = p
                        .chunks_exact(12)
                        .take(8)
                        .map(|c| format!("({:.3},{:.3},{:.3})", f32::from_bits(dword(c, 0)), f32::from_bits(dword(c, 4)), f32::from_bits(dword(c, 8))))
                        .collect();
                    text += &format!("  first positions {}\n", first.join(" "));
                }
                if t.vertex_format == QUANT24
                    && let Some(head) = t.vb.checked_sub(0x20).and_then(|at| title(at, 0x40))
                {
                    let w: Vec<String> = head.chunks_exact(4).map(|c| format!("{:08x}", dword(c, 0))).collect();
                    text += &format!("  32 bytes before vb and 32 from it: {}\n", w.join(" "));
                }
            }
        }
    }
    let _ = std::fs::write(folder.join(format!("{name}.txt")), text);
}

/// (RT4, round 2f; `HostList`'s reset: every submission of the list has run) The structures its ops read back:
/// parsed, compared with ours; with `VICTORY_HW_RT_REHYD_TITLE=1` queued to be built again from their triangles
/// when still ours. A read-back that does not parse is counted and changes nothing.
pub(crate) fn reads_done(taken: &Reads) {
    let list = std::mem::take(&mut *taken.lock().unwrap_or_else(|e| e.into_inner()));
    for (back, b, built) in list {
        // (round 2n) Timestamp pairs: read from the ring's mapping.
        if let Some(entries) = &b.stamps {
            stamps_read(entries, built);
            continue;
        }
        if b.sizes.is_none() {
            IN_FLIGHT.fetch_sub(1, Relaxed);
        }
        let mut data = std::ptr::null_mut();
        // SAFETY: a read-back buffer the finished list copied into.
        if unsafe { back.Map(0, None, Some(&mut data)) }.is_err() {
            add(C_RD_BAD, 1);
            continue;
        }
        // SAFETY: the mapping holds at least `b.size` bytes.
        let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), b.size as usize) }.to_vec();
        let empty = D3D12_RANGE { Begin: 0, End: 0 };
        // SAFETY: mapped above; nothing written.
        unsafe { back.Unmap(0, Some(&empty)) };
        // (round 2m) The compacted sizes of an op's statics.
        if let Some(entries) = &b.sizes {
            sizes_read(entries, &bytes);
            continue;
        }
        // (round 2k) A late read: walked, counted against its first read, nothing else.
        if let Some((zero_before, tris_before)) = b.first_zero {
            let sound_header = bytes.len() >= 64 && dword(&bytes, 0) & 0xFFFF == 6 && (dword(&bytes, 0) >> 16) & 0x8100 == 0x8000;
            if !sound_header {
                add(C_RD_LATE_GONE, 1);
                continue;
            }
            let w = walk_title(&bytes);
            add(C_RD_LATE, 1);
            add(C_RD_LATE_TRIS, w.tris.len() as u64 + w.zero);
            add(C_RD_LATE_ZERO, w.zero);
            if w.zero < zero_before {
                add(C_RD_LATE_FILLED, 1);
            }
            static SAID_LATE: AtomicU64 = AtomicU64::new(0);
            if SAID_LATE.fetch_add(1, Relaxed) < 24 {
                tracing::info!(
                    "hardware ray tracing (round 2k): rehydrated bottom level {:#x} read again {} frames after our build: \
                     triangles in all-zero leaves {} of {} (at the first read {zero_before} of {tris_before}), sound {}",
                    b.dest,
                    crate::frame::current().saturating_sub(built),
                    w.zero,
                    w.tris.len() as u64 + w.zero,
                    w.good
                );
            }
            continue;
        }
        dump_read(&b, &bytes);
        // (round 2g) The header names more bytes than were read: read again with that extent (if not past READ_MOST).
        let need = (bytes.len() >= 64 && dword(&bytes, 0) & 0xFFFF == 6 && (dword(&bytes, 0) >> 16) & 0x8100 == 0x8000)
            .then(|| u64::from(dword(&bytes, 52)) + u64::from(dword(&bytes, 12)) * 64)
            .filter(|&n| n > bytes.len() as u64 && n > 64);
        if let Some(need) = need {
            if need > READ_MOST {
                add(C_RD_NO_SIZE, 1);
            } else if let Some(m) = manager() {
                add(C_RD_SECOND, 1);
                let mut book = m.book.lock().unwrap_or_else(|e| e.into_inner());
                if book.wanted.len() < WANTED_MOST {
                    let mut again = b;
                    again.size = need;
                    book.wanted.push_front(Wanted { build: again, frame: built, tries: 0, wait: READ_AFTER });
                }
            }
            continue;
        }
        // (round 2j) Walked from the root as the title's walk does, whatever the reading in a row finds.
        if bytes.len() >= 64 && dword(&bytes, 0) & 0xFFFF == 6 && (dword(&bytes, 0) >> 16) & 0x8100 == 0x8000 {
            let w = walk_title(&bytes);
            add(C_RD_TREE, 1);
            add(C_RD_TREE_NODES, w.reached.iter().sum());
            add(C_RD_TREE_EMPTY, w.empty);
            add(C_RD_TREE_TRIS, w.tris.len() as u64);
            add(C_RD_TREE_GOOD, w.good);
            add(C_RD_TREE_ZERO, w.zero);
            // (round 2k) Read once more later (the first LATE_MOST structures).
            static LATE: AtomicU64 = AtomicU64::new(0);
            if LATE.load(Relaxed) < LATE_MOST
                && let Some(m) = manager()
            {
                let mut book = m.book.lock().unwrap_or_else(|e| e.into_inner());
                if book.wanted.len() < WANTED_MOST {
                    LATE.fetch_add(1, Relaxed);
                    let mut again = b.clone();
                    again.first_zero = Some((w.zero, w.zero + w.tris.len() as u64));
                    book.wanted.push_back(Wanted { build: again, frame: built, tries: 0, wait: READ_LATE });
                }
            }
            static SAID_WALK: AtomicU64 = AtomicU64::new(0);
            if SAID_WALK.fetch_add(1, Relaxed) < 24 {
                let (lo, hi) = header_bounds(&bytes);
                tracing::info!(
                    "hardware ray tracing (round 2j): rehydrated bottom level {:#x} ({} bytes read; header nodes {}, \
                     leaves {} at {:#x}, their end {:#x}, root {:#x}, bounds {lo:?}-{hi:?}) walked from its root: nodes \
                     reached by kind {:?}, box nodes with no child {}, pointers past the bytes {}, triangles {}, sound {}, \
                     in all-zero leaves {}",
                    b.dest,
                    bytes.len(),
                    dword(&bytes, 4),
                    dword(&bytes, 12),
                    dword(&bytes, 52),
                    dword(&bytes, 40),
                    dword(&bytes, 48),
                    w.reached,
                    w.empty,
                    w.past,
                    w.tris.len(),
                    w.good,
                    w.zero
                );
            }
            let mut tb = Vec::with_capacity(w.tris.len() * 36);
            for c in w.tris.iter().flatten().flatten() {
                tb.extend_from_slice(&c.to_le_bytes());
            }
            compare(&b, &tb, w.tris.len(), dword(&bytes, 0) >> 16, true);
        }
        match title_triangles(&bytes) {
            Err(why) => {
                add(C_RD_BAD, 1);
                static SAID: AtomicU64 = AtomicU64::new(0);
                if SAID.fetch_add(1, Relaxed) < 24 {
                    let d = |k: usize| if bytes.len() >= k * 4 + 4 { dword(&bytes, k * 4) } else { 0 };
                    tracing::info!(
                        "hardware ray tracing (round 2f): rehydrated bottom level {:#x}: its card copy did not parse ({why}; \
                         {} bytes read; dword 0 {:#x}, leaves {}, their offset {:#x})",
                        b.dest,
                        bytes.len(),
                        d(0),
                        d(3),
                        d(13)
                    );
                }
            }
            Ok((tris, leaves, marks)) => {
                READS_OK.fetch_add(1, Relaxed);
                add(C_RD_OK, 1);
                let (lo, hi) = header_bounds(&bytes);
                add(C_RD_LIN_TRIS, (tris.len() / 36) as u64);
                add(C_RD_LIN_GOOD, tris.chunks_exact(36).filter(|t| sound(&tri_at(t), lo, hi)).count() as u64);
                compare(&b, &tris, leaves, marks, false);
                if rehyd_title()
                    && let Some(m) = manager()
                {
                    let mut book = m.book.lock().unwrap_or_else(|e| e.into_inner());
                    let same = book.map.get(&b.dest).is_some_and(|h| !h.top && h.rehydrated && h.built.load(Relaxed).abs_diff(built) <= 1);
                    if same && book.from_title.len() < 256 {
                        let mut again = b;
                        again.title_tris = Some(Arc::new(tris));
                        book.from_title.push(again);
                    }
                }
            }
        }
    }
}

/// A bottom level's geometries prepared (under the book's mutex).
fn prepare(book: &mut Book, pad: &mut Scratchpad, card_bytes: &mut u64, b: &Build) -> Vec<Geometry> {
    let mut out = Vec::with_capacity(b.geometries.len());
    // (RT4, round 2f) A rehydrated bottom level: built from the title's own triangles once they were read back
    // (`VICTORY_HW_RT_REHYD_TITLE=1`); else from its descs, and queued for a read-back and a comparison.
    if let Some(tris) = &b.title_tris {
        if let Some(g) = title_geometry(book, pad, b.dest, tris) {
            add(C_GEOMETRIES, 1);
            add(C_RD_REBUILT, 1);
            out.push(g);
            return out;
        }
    } else if b.rehydrated && rehyd_read() {
        // (round 2g) The call's `sizes` are not the structures' extents (rt-hwxv3-prison): the first read takes
        // READ_FIRST bytes, the header names the rest ([`reads_done`] queues it again).
        if book.wanted.len() < WANTED_MOST {
            add(C_RD_WANTED, 1);
            let mut b = b.clone();
            // (round 2h) The packed header in title memory names the unpacked size: version 6, marks 0x8100 (a
            // bottom level, packed), dword 1 its nodes of 64 bytes but the last (`memory::packed_len`'s reading).
            b.size = title(b.dest, 8)
                .filter(|h| dword(h, 0) & 0xFFFF == 6 && (dword(h, 0) >> 16) & 0x8100 == 0x8100 && dword(h, 4) > 0)
                .map_or(0, |h| (u64::from(dword(&h, 4)) + 1) * 64);
            if b.size > READ_MOST {
                add(C_RD_NO_SIZE, 1);
            } else {
                book.wanted.push_back(Wanted { build: b, frame: crate::frame::current(), tries: 0, wait: READ_AFTER });
            }
        }
    }
    for g in &b.geometries {
        add(C_GEOMETRIES, 1);
        let inactive = |why: usize| {
            add(C_INACTIVE + why, 1);
            Geometry { vertices: Vertices::Inactive, count: 3, index: None, transform: None, flags: 0, info: 4, index_code: 0 }
        };
        let Some(t) = g else {
            out.push(inactive(I_BOXES));
            continue;
        };
        SEEN[1].fetch_or(u64::from(t.flags), Relaxed);
        let flip = t.stride & 0x8000 != 0;
        if flip {
            add(C_FLIPPED, 1);
        }
        let vertices = match t.vertex_format {
            6 => {
                let stride = (t.stride & 0x7FFF).max(12);
                let len = u64::from(t.vertices.max(1)) * stride;
                match crate::shadow::in_buffer(t.vb, len).and_then(|_| crate::shadow::find(t.vb, len)) {
                    Some(shadow) if shadow.offset_in(t.vb).is_some() && shadow.left(t.vb) >= len => {
                        // SAFETY: a live buffer.
                        let va = unsafe { shadow.buffer.GetGPUVirtualAddress() } + shadow.offset(t.vb);
                        if va % 4 != 0 || stride % 4 != 0 {
                            out.push(inactive(I_VB_ALIGN));
                            continue;
                        }
                        let at = *card_bytes;
                        *card_bytes += (u64::from(t.vertices) * 12).next_multiple_of(ALIGN);
                        Vertices::Card(va, stride, at)
                    }
                    _ => match read_floats(t.vb, t.vertices, t.stride).and_then(|d| put_bytes(book, pad, (0, 0, 0, 0), &d, t.vertices, None)) {
                        Some(d) => Vertices::Data(d),
                        None => {
                            out.push(inactive(I_VB_PLACE));
                            continue;
                        }
                    },
                }
            }
            QUANT24 => {
                let key = (t.vb, t.vertices, t.stride as u32, 16);
                let source = quantised_source(t.vb, t.vertices, t.stride);
                match book.cache.get(&key).copied().filter(|d| fresh(d, source)) {
                    Some(d) => Vertices::Data(Data::Cached(d)),
                    None => match decode_quantised(t.vb, t.vertices, t.stride).and_then(|d| put_bytes(book, pad, key, &d, t.vertices, source)) {
                        Some(d) => Vertices::Data(d),
                        None => {
                            out.push(inactive(I_QUANT_HEADER));
                            continue;
                        }
                    },
                }
            }
            _ => {
                out.push(inactive(I_VFORMAT));
                continue;
            }
        };
        let index = match t.index_format {
            0 => None,
            MESHLET | 57 | 39 | 42 => {
                let wide = matches!(t.index_format, 39 | 42);
                let key = (t.ib, t.indices, t.vertices, t.index_format | u32::from(flip) << 31);
                let source = if t.index_format == MESHLET {
                    meshlet_source(t.ib, t.indices / 3)
                } else {
                    title(t.ib, t.indices as usize * if wide { 4 } else { 2 }).map(|raw| quick_hash(&raw, 1))
                };
                let data = match book.cache.get(&key).copied().filter(|d| fresh(d, source)) {
                    Some(d) => Some(Data::Cached(d)),
                    None => {
                        let decoded = if t.index_format == MESHLET {
                            decode_meshlet(t.ib, t.indices / 3, t.vertices, flip)
                        } else {
                            read_indices(t.ib, t.indices, wide, t.vertices, flip)
                        };
                        decoded.and_then(|d| put_bytes(book, pad, key, &d, t.indices / 3 * 3, source))
                    }
                };
                match data {
                    Some(d) => Some((d, wide)),
                    None => {
                        out.push(inactive(I_IB_READ));
                        continue;
                    }
                }
            }
            _ => {
                out.push(inactive(I_IFORMAT));
                continue;
            }
        };
        let transform = if t.transform == 0 {
            None
        } else {
            match title(t.transform, 48).and_then(|m| put_bytes(book, pad, (0, 0, 0, 0), &m, 0, None)) {
                Some(Data::Own(off, _)) => Some(off),
                _ => {
                    out.push(inactive(I_TRANSFORM));
                    continue;
                }
            }
        };
        let index_code = match t.index_format {
            0 => 0,
            MESHLET => 1,
            57 => 2,
            39 | 42 => 3,
            _ => 4,
        };
        let mut g = Geometry { vertices, count: t.vertices, index, transform, flags: t.flags, info: 0, index_code };
        g.info = geo_info(&g, t.vertex_format, flip);
        out.push(g);
    }
    out
}

/// The shape a host update must keep: counts, formats, flags, transforms.
fn shape(g: &[Geometry]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for x in g {
        (x.count, x.flags, x.transform.is_some(), matches!(x.vertices, Vertices::Inactive)).hash(&mut h);
        let index = x.index.as_ref().map(|(d, wide)| {
            (
                *wide,
                match d {
                    Data::Cached(c) => c.count,
                    Data::Own(_, n) => *n,
                },
            )
        });
        index.hash(&mut h);
    }
    h.finish()
}

/// (`crate::list`, at the op's place in the title's list) Runs `op` on `list`. Whether it bound a pipeline and root
/// signature of its own (the list's state for the title's next dispatch is then forgotten).
pub(crate) fn run(list: &HostList, op: Op) -> bool {
    let started = std::time::Instant::now();
    add(C_OPS, 1);
    let bound = run_op(list, op).unwrap_or_else(|| {
        add(C_FAILED, 1);
        false
    });
    let us = started.elapsed().as_micros() as u64;
    add(C_MICROS, us);
    add(C_RUN_US, us);
    bound
}

fn run_op(list: &HostList, op: Op) -> Option<bool> {
    let m = manager()?;
    let l = &list.list;
    let l4: ID3D12GraphicsCommandList4 = l.cast().ok()?;
    let frame = crate::frame::current();
    let mut book = m.book.lock().unwrap_or_else(|e| e.into_inner());
    compaction_step(list, &l4, &mut book, m, frame);
    if let Some((dest, source, _mode)) = op.copy {
        add(C_COPIES, 1);
        match book.map.get(&source).cloned() {
            Some(h) => {
                let copied = Arc::new(Host {
                    region: h.region.clone(),
                    top: h.top,
                    update: h.update,
                    shape: h.shape,
                    ready: h.ready,
                    built: AtomicU64::new(frame),
                    named: AtomicU64::new(0),
                    excluded: h.excluded,
                    geos: Arc::new({
                        let mut g = h.geos.as_ref().clone();
                        if let Some(f) = g.first_mut() {
                            *f |= 1 << 31;
                        } else {
                            g.push(1 << 31);
                        }
                        g
                    }),
                    snapshot: h.snapshot.clone(),
                    rehydrated: h.rehydrated,
                });
                if let Some(old) = book.map.insert(dest, copied) {
                    let region = Arc::clone(&old.region);
                    drop(old);
                    book.give_back(region, frame);
                }
            }
            None => add(C_COPY_UNKNOWN, 1),
        }
    }
    if op.builds.is_empty() {
        return Some(false);
    }
    // The bottom levels first: prepare (decode, places), then size, then record.
    let mut pad = Scratchpad { bytes: Vec::new() };
    let mut card_bytes = 0u64;
    // (RT4, round 2f) Rehydrated bottom levels to build again from the title's own triangles.
    let again = std::mem::take(&mut book.from_title);
    let bottoms: Vec<(&Build, Vec<Geometry>)> = op
        .builds
        .iter()
        .chain(again.iter())
        .filter(|b| !b.top)
        .map(|b| (b, prepare(&mut book, &mut pad, &mut card_bytes, b)))
        .collect();
    // The op's own upload memory (decoded data not cached, transforms, instances).
    let instance_bytes: usize = op.builds.iter().filter(|b| b.top).map(|b| b.instances.len()).sum();
    let pad_len = pad.bytes.len().next_multiple_of(16);
    let own = if pad_len + instance_bytes > 0 {
        Some(book.take(&m.device, 2, (pad_len + instance_bytes) as u64, frame).map(|t| (t.buffer, t.at))?)
    } else {
        None
    };
    let own_va = own.as_ref().map_or(0, |(b, _)| {
        // SAFETY: a live buffer.
        unsafe { b.GetGPUVirtualAddress() }
    });
    if let Some((b, at)) = &own {
        // SAFETY: the mapping holds `pad_len + instance_bytes`.
        unsafe { std::ptr::copy_nonoverlapping(pad.bytes.as_ptr(), *at, pad.bytes.len()) };
        list.keep(b);
    }
    let data_va = |d: &Data| match d {
        Data::Cached(c) => c.va,
        Data::Own(off, _) => own_va + *off as u64,
    };
    // Geometry descs and inputs of each bottom level.
    let mut descs: Vec<Vec<D3D12_RAYTRACING_GEOMETRY_DESC>> = Vec::new();
    let (card, card_npsr) = if card_bytes > 0 {
        let t = book.take(&m.device, 1, card_bytes, frame)?;
        (Some(t.buffer), t.npsr)
    } else {
        (None, false)
    };
    let card_va = card.as_ref().map_or(0, |b| {
        // SAFETY: a live buffer.
        unsafe { b.GetGPUVirtualAddress() }
    });
    for (_, geometries) in &bottoms {
        descs.push(
            geometries
                .iter()
                .map(|g| {
                    let vb = match &g.vertices {
                        Vertices::Card(_, _, at) => card_va + at,
                        Vertices::Data(d) => data_va(d),
                        Vertices::Inactive => m.inactive.1,
                    };
                    let (ib, ifmt, icount) = match &g.index {
                        Some((d, wide)) => (
                            data_va(d),
                            if *wide { DXGI_FORMAT_R32_UINT } else { DXGI_FORMAT_R16_UINT },
                            match d {
                                Data::Cached(c) => c.count,
                                Data::Own(_, n) => *n,
                            },
                        ),
                        None => (0, DXGI_FORMAT_UNKNOWN, 0),
                    };
                    D3D12_RAYTRACING_GEOMETRY_DESC {
                        Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
                        // `OPAQUE` and `NO_DUPLICATE_ANYHIT_INVOCATION` only.
                        Flags: D3D12_RAYTRACING_GEOMETRY_FLAGS((g.flags & 0x3) as i32),
                        Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
                            Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                                Transform3x4: g.transform.map_or(0, |off| own_va + off as u64),
                                IndexFormat: ifmt,
                                VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                                IndexCount: icount,
                                VertexCount: g.count,
                                IndexBuffer: ib,
                                VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE { StartAddress: vb, StrideInBytes: 12 },
                            },
                        },
                    }
                })
                .collect(),
        );
    }
    struct Plan {
        inputs: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS,
        region: Arc<Region>,
        source: u64,
        scratch: u64,
        /// (round 2l) A barrier before it: its scratch run starts again at 0.
        barrier: bool,
        /// (round 2m) A static built for compaction: its guest address.
        compact: Option<u64>,
    }
    let mut plans: Vec<Plan> = Vec::new();
    // (round 2l) The scratch run's end; `scratch_bytes` is the op's scratch buffer (the longest run).
    let mut run_at = 0u64;
    let mut scratch_bytes = 0u64;
    for ((b, geometries), d) in bottoms.iter().zip(&descs) {
        if d.is_empty() {
            continue;
        }
        let mut base = build_flags(b.flags);
        // (round 2o) A dynamic built for speed of building (switch).
        if fast_build_on() && base & ALLOW_UPDATE != 0 {
            base = (base & !0x4) | 0x8;
            add(C_FAST_BUILDS, 1);
        }
        // The shape an update must keep, the build flags with it (an update's inputs are its build's).
        let sh = shape(geometries) ^ u64::from(base) << 56;
        let existing = book.map.get(&b.dest).cloned();
        let update = updates_on()
            && b.flags & PERFORM_UPDATE != 0
            && existing.as_ref().is_some_and(|h| !h.top && h.update && h.shape == sh && h.ready <= frame && Arc::strong_count(&h.region) == 1);
        // (round 2m) A rehydrated static (built once, never refit) is built for compaction.
        let compact = compact_on() && b.rehydrated && b.title_tris.is_none() && !update && base & ALLOW_UPDATE == 0;
        let flags = base | (if update { PERFORM_UPDATE } else { 0 }) | (if compact { 0x2 } else { 0 });
        if b.rehydrated && b.title_tris.is_none() {
            book.rebuilding.remove(&b.dest);
            if book.statics.len() < 1 << 17 {
                book.statics.insert(b.dest, (*b).clone());
            }
        }
        let inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
            Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
            Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAGS(flags as i32),
            NumDescs: d.len() as u32,
            DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
            Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { pGeometryDescs: d.as_ptr() },
        };
        let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
        // SAFETY: valid inputs (the descs live through the call) and out pointer.
        unsafe { m.device5.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info) };
        if info.ResultDataMaxSizeInBytes == 0 {
            add(C_FAILED, 1);
            continue;
        }
        // (round 2o) A refit of a structure no top level named since its last build.
        if b.flags & PERFORM_UPDATE != 0 && existing.as_ref().is_some_and(|h| h.named.load(Relaxed) < h.built.load(Relaxed)) {
            add(C_REFIT_UNNAMED, 1);
        }
        if b.flags & PERFORM_UPDATE != 0 && !update {
            add(C_UPDATE_REBUILT, 1);
            // (RT4, round 2f) Why: the first reason that holds, as if in-place updates were on (they stay off).
            let why = match &existing {
                None => C_REFIT_NO_PREV,
                Some(h) if h.top || !h.update => C_REFIT_KIND,
                Some(h) if h.shape != sh => C_REFIT_SHAPE,
                Some(h) if h.ready > frame => C_REFIT_READY,
                Some(h) if Arc::strong_count(&h.region) > 1 => C_REFIT_SHARED,
                Some(_) => C_REFIT_POLICY,
            };
            add(why, 1);
        }
        let (region, source) = match (&existing, update) {
            (Some(h), true) => (h.region.clone(), h.region.va),
            // (RT4, round 2) Built over in place only when no other address names the region: a copy (the title's
            // compaction) shares its source's region, and building over it changed the copy too (the guard was `<= 2`).
            (Some(h), false)
                if h.region.size >= info.ResultDataMaxSizeInBytes
                    && Arc::strong_count(&h.region) == 1
                    && Some(h.region.arena) != book.draining =>
            {
                (h.region.clone(), 0)
            }
            (Some(h), false) if h.region.size >= info.ResultDataMaxSizeInBytes && Arc::strong_count(&h.region) > 1 => {
                add(C_SHARED_SPARED, 1);
                match book.region(&m.device, info.ResultDataMaxSizeInBytes, frame) {
                    Some(r) => (r, 0),
                    None => {
                        add(C_FAILED, 1);
                        continue;
                    }
                }
            }
            _ => match book.region(&m.device, info.ResultDataMaxSizeInBytes, frame) {
                Some(r) => (r, 0),
                None => {
                    add(C_FAILED, 1);
                    continue;
                }
            },
        };
        let same = existing.as_ref().is_some_and(|h| Arc::ptr_eq(&h.region, &region));
        let host = Arc::new(Host {
            region: region.clone(),
            top: false,
            update: flags & ALLOW_UPDATE != 0,
            shape: sh,
            ready: if same { existing.as_ref().map_or(frame + READY, |h| h.ready) } else { frame + READY },
            built: AtomicU64::new(frame),
            named: AtomicU64::new(existing.as_ref().map_or(0, |h| h.named.load(Relaxed))),
            excluded: [0; 2],
            geos: Arc::new(geometries.iter().map(|g| g.info & !(1 << 31)).collect()),
            snapshot: None,
            rehydrated: b.rehydrated,
        });
        // (The old host structure's last other holder, so its region can go back below.)
        drop(existing);
        if book.evicted.remove(&b.dest) {
            add(C_REBUILT_AFTER, 1);
        }
        if let Some(old) = book.map.insert(b.dest, host) {
            let r = Arc::clone(&old.region);
            drop(old);
            if !Arc::ptr_eq(&r, &region) {
                book.give_back(r, frame);
            }
        }
        add(if update { C_UPDATED } else { C_BUILT }, 1);
        let need = if update { info.UpdateScratchDataSizeInBytes } else { info.ScratchDataSizeInBytes };
        let need = need.max(1).next_multiple_of(ALIGN);
        let barrier = run_at > 0 && run_at + need > SCRATCH_RUN;
        if barrier {
            run_at = 0;
            add(C_SCRATCH_CUTS, 1);
        }
        plans.push(Plan { inputs, region, source, scratch: run_at, barrier, compact: compact.then_some(b.dest) });
        run_at += need;
        scratch_bytes = scratch_bytes.max(run_at);
    }
    // The placeholder, once.
    let mut placeholder_build: Option<(D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS, Arc<Region>, u64)> = None;
    let placeholder_desc = [D3D12_RAYTRACING_GEOMETRY_DESC {
        Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
        Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_NONE,
        Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
            Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                Transform3x4: 0,
                IndexFormat: DXGI_FORMAT_UNKNOWN,
                VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                IndexCount: 0,
                VertexCount: 3,
                IndexBuffer: 0,
                VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE { StartAddress: m.inactive.1, StrideInBytes: 12 },
            },
        },
    }];
    {
        let mut p = m.placeholder.lock().unwrap_or_else(|e| e.into_inner());
        if p.is_none() {
            let inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
                Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
                Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_NONE,
                NumDescs: 1,
                DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
                Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { pGeometryDescs: placeholder_desc.as_ptr() },
            };
            let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
            // SAFETY: as above.
            unsafe { m.device5.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info) };
            if let Some(r) = book.region(&m.device, info.ResultDataMaxSizeInBytes.max(ALIGN), frame) {
                *p = Some((r.clone(), frame + READY));
                // (round 2l) Built after a barrier, its scratch from 0.
                placeholder_build = Some((inputs, r, 0));
                scratch_bytes = scratch_bytes.max(info.ScratchDataSizeInBytes.max(1).next_multiple_of(ALIGN));
            }
        }
    }
    // Top levels: instances remapped now (the bottom levels this op builds are in the map already; they get mask 0
    // until they are READY frames old).
    let placeholder = m.placeholder.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|p| p.1 <= frame).map(|p| p.0.va);
    let mut tops: Vec<(D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS, Arc<Region>, u64, bool)> = Vec::new();
    // (round 2l) Top levels are built after a barrier: their scratch runs from 0 again.
    let mut top_at = 0u64;
    let mut instance_at = pad_len;
    for b in op.builds.iter().filter(|b| b.top) {
        if placeholder.is_none() {
            // No instance may name a null structure (run rt-hw1b-prison): no top level before the placeholder is ready.
            add(C_TOP_WAITING, 1);
            continue;
        }
        add(C_TOP, 1);
        let n = b.instances.len() / INSTANCE;
        // (RT4, round 2b) The descs as the title's memory holds them now (the op runs later than the call: when the
        // list is replayed); instances whose bytes changed since the call are counted, the bytes of now are used.
        let mut descs = match title(b.descs_at, b.instances.len()) {
            Some(now) if b.descs_at != 0 && now.len() == b.instances.len() => {
                for (a, c) in now.chunks_exact(INSTANCE).zip(b.instances.chunks_exact(INSTANCE)) {
                    if a != c {
                        add(C_DESC_CHANGED, 1);
                        if a[48..52] != c[48..52] || a[52..56] != c[52..56] {
                            add(C_DESC_CHANGED_MASK, 1);
                        }
                        if a[56..64] != c[56..64] {
                            add(C_DESC_CHANGED_BLAS, 1);
                        }
                    }
                }
                now
            }
            _ => b.instances.clone(),
        };
        let original = descs.clone();
        let mut status = vec![0u8; n];
        let mut excluded = [0u32; 2];
        for (i, d) in descs.chunks_exact_mut(INSTANCE).enumerate() {
            add(C_INSTANCES, 1);
            let guest = qword(d, 56);
            // D3D12's four instance flags only.
            SEEN[2].fetch_or(u64::from(d[55]), Relaxed);
            d[55] &= 0x0F;
            if dword(d, 48) >> 24 == 0 {
                add(C_TITLE_MASK0, 1);
            }
            let found = book.map.get(&guest).filter(|h| !h.top).cloned();
            let found_ready = found.is_some();
            let va = match found {
                Some(h) if h.ready <= frame => {
                    h.named.store(frame, Relaxed);
                    add(C_MAPPED, 1);
                    Some(h.region.va)
                }
                Some(h) => {
                    h.named.store(frame, Relaxed);
                    add(C_NOT_READY, 1);
                    None
                }
                None => {
                    add(C_MISSING, 1);
                    if book.missing.len() < 8 && !book.missing.contains(&guest) {
                        book.missing.push(guest);
                    }
                    // (round 2m) A static the budget let go: built again from its kept descs (next op).
                    if !book.rebuilding.contains(&guest)
                        && let Some(again) = book.statics.get(&guest).cloned()
                    {
                        book.rebuilding.insert(guest);
                        book.from_title.push(again);
                        add(C_STATIC_REBUILT, 1);
                    }
                    None
                }
            };
            if va.is_none() {
                status[i] = if found_ready { 1 } else { 2 };
                let mask = d[51];
                for (k, bit) in [0x80u8, 0x40].into_iter().enumerate() {
                    if mask & bit != 0 {
                        excluded[k] += 1;
                        add([C_EXCLUDED_80, C_EXCLUDED_40][k], 1);
                    }
                }
            }
            match va.or(placeholder) {
                Some(v) if va.is_some() => d[56..64].copy_from_slice(&v.to_le_bytes()),
                Some(v) => {
                    d[51] = 0;
                    d[56..64].copy_from_slice(&v.to_le_bytes());
                }
                // No placeholder yet: a null structure with mask 0 (inactive).
                None => {
                    d[51] = 0;
                    d[56..64].fill(0);
                }
            }
        }
        if let Some((_, at)) = &own {
            // SAFETY: inside the op's upload memory (sized for every top level's instances).
            unsafe { std::ptr::copy_nonoverlapping(descs.as_ptr(), at.add(instance_at), descs.len()) };
        }
        let inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
            Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
            Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE,
            NumDescs: n as u32,
            DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
            Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { InstanceDescs: own_va + instance_at as u64 },
        };
        instance_at += descs.len();
        let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
        // SAFETY: as above.
        unsafe { m.device5.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info) };
        let existing = book.map.get(&b.dest).cloned();
        let region = match &existing {
            Some(h)
                if h.top
                    && h.region.size >= info.ResultDataMaxSizeInBytes
                    && Arc::strong_count(&h.region) == 1
                    && Some(h.region.arena) != book.draining =>
            {
                h.region.clone()
            }
            _ => match book.region(&m.device, info.ResultDataMaxSizeInBytes.max(ALIGN), frame) {
                Some(r) => r,
                None => {
                    add(C_FAILED, 1);
                    continue;
                }
            },
        };
        // (RT3, step 1c) A top level rebuilt in its own region every frame stays ready: its region has held a whole
        // structure since its first build there (`tlas`). A new region is ready READY frames on, as a bottom level.
        let same = existing.as_ref().is_some_and(|h| h.top && Arc::ptr_eq(&h.region, &region));
        let host = Arc::new(Host {
            region: region.clone(),
            top: true,
            update: false,
            shape: 0,
            ready: if same { existing.as_ref().map_or(frame + READY, |h| h.ready) } else { frame + READY },
            built: AtomicU64::new(frame),
            named: AtomicU64::new(frame),
            excluded,
            geos: Arc::new(Vec::new()),
            snapshot: Some(Arc::new(TopSnapshot { descs: original, status })),
            rehydrated: false,
        });
        drop(existing);
        if book.evicted.remove(&b.dest) {
            add(C_REBUILT_AFTER, 1);
        }
        if let Some(old) = book.map.insert(b.dest, host) {
            let r = Arc::clone(&old.region);
            drop(old);
            if !Arc::ptr_eq(&r, &region) {
                book.give_back(r, frame);
            }
        }
        let need = info.ScratchDataSizeInBytes.max(1).next_multiple_of(ALIGN);
        let barrier = top_at > 0 && top_at + need > SCRATCH_RUN;
        if barrier {
            top_at = 0;
            add(C_SCRATCH_CUTS, 1);
        }
        tops.push((inputs, region, top_at, barrier));
        top_at += need;
        scratch_bytes = scratch_bytes.max(top_at);
    }
    let arenas: Vec<ID3D12Resource> = book.arenas.iter().flatten().map(|a| a.0.clone()).collect();
    drop(book);
    // Recording. Our arenas live as long as the run; per-op buffers are kept by the list.
    let scratch = if scratch_bytes > 0 {
        Some(m.book.lock().unwrap_or_else(|e| e.into_inner()).take(&m.device, 0, scratch_bytes, frame)?.buffer)
    } else {
        None
    };
    let scratch_va = scratch.as_ref().map_or(0, |b| {
        // SAFETY: a live buffer.
        unsafe { b.GetGPUVirtualAddress() }
    });
    if let Some(s) = &scratch {
        list.keep(s);
    }
    for a in &arenas {
        list.keep(a);
    }
    let mut bound = false;
    // (round 2n) Timestamp pairs of this op (section, ring index).
    let mut stamped: Vec<(u8, u32)> = Vec::new();
    // SAFETY: an open list of ours; every address below is a buffer it keeps, an arena, a cached chunk or a title
    // buffer's copy that covers the range read.
    unsafe {
        // What the title's skinning (and anything else before) wrote is seen.
        uav_barrier(l);
        if let Some(c) = &card {
            list.keep(c);
            if card_npsr {
                transition(l, c, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            }
            l.SetComputeRootSignature(&m.root);
            l.SetPipelineState(&m.sanitise);
            bound = true;
            #[cfg(feature = "diagnostics")]
            list.pass_begin(crate::host::passtimes::Kind::Layer, || Arc::from("hwrt:HW_RT_Sanitise"));
            if let Some(i) = stamp_begin(l) {
                stamped.push((0, i));
            }
            for (_, geometries) in &bottoms {
                for g in geometries {
                    if let Vertices::Card(va, stride, at) = g.vertices {
                        let words = [g.count, stride as u32];
                        l.SetComputeRoot32BitConstants(0, 2, words.as_ptr().cast(), 0);
                        l.SetComputeRootShaderResourceView(1, va);
                        l.SetComputeRootUnorderedAccessView(2, card_va + at);
                        l.Dispatch(g.count.div_ceil(64).max(1), 1, 1);
                        add(C_SANITISED, 1);
                    }
                }
            }
            if let Some(&(0, i)) = stamped.last() {
                stamp_end(l, i);
            }
            #[cfg(feature = "diagnostics")]
            list.pass_end();
            transition(l, c, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
        }
        #[cfg(feature = "diagnostics")]
        if !plans.is_empty() {
            list.pass_begin(crate::host::passtimes::Kind::Layer, || Arc::from("hwrt:HW_RT_BottomBuilds"));
        }
        let bottoms_stamp = if plans.is_empty() { None } else { stamp_begin(l) };
        for p in &plans {
            if p.barrier {
                uav_barrier(l);
            }
            l4.BuildRaytracingAccelerationStructure(
                &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                    DestAccelerationStructureData: p.region.va,
                    Inputs: p.inputs,
                    SourceAccelerationStructureData: p.source,
                    ScratchAccelerationStructureData: scratch_va + p.scratch,
                },
                None,
            );
        }
        if let Some((inputs, r, at)) = &placeholder_build {
            uav_barrier(l);
            l4.BuildRaytracingAccelerationStructure(
                &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                    DestAccelerationStructureData: r.va,
                    Inputs: *inputs,
                    SourceAccelerationStructureData: 0,
                    ScratchAccelerationStructureData: scratch_va + at,
                },
                None,
            );
        }
        if let Some(i) = bottoms_stamp {
            stamp_end(l, i);
            stamped.push((1, i));
        }
        #[cfg(feature = "diagnostics")]
        if !plans.is_empty() {
            list.pass_end();
        }
        uav_barrier(l);
        // (round 2m) The compacted sizes of the statics just built, read back after the list ran.
        emit_sizes(list, &l4, m, &plans.iter().filter_map(|p| p.compact.map(|d| (d, p.region.va, p.region.size))).collect::<Vec<_>>(), frame);
        #[cfg(feature = "diagnostics")]
        if !tops.is_empty() {
            list.pass_begin(crate::host::passtimes::Kind::Layer, || Arc::from("hwrt:HW_RT_TopBuilds"));
        }
        let tops_stamp = if tops.is_empty() { None } else { stamp_begin(l) };
        for (inputs, r, at, barrier) in &tops {
            if *barrier {
                uav_barrier(l);
            }
            l4.BuildRaytracingAccelerationStructure(
                &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
                    DestAccelerationStructureData: r.va,
                    Inputs: *inputs,
                    SourceAccelerationStructureData: 0,
                    ScratchAccelerationStructureData: scratch_va + at,
                },
                None,
            );
        }
        if let Some(i) = tops_stamp {
            stamp_end(l, i);
            stamped.push((3, i));
        }
        #[cfg(feature = "diagnostics")]
        if !tops.is_empty() {
            list.pass_end();
        }
        if !tops.is_empty() {
            uav_barrier(l);
        }
    }
    drop(descs);
    stamps_taken(list, stamped);
    // The op's pooled buffers go back (used again AGAIN frames from now, when its list has run).
    {
        let mut b = m.book.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((o, _)) = &own {
            b.give(o.as_raw() as usize, frame, false);
        }
        if let Some(c) = &card {
            b.give(c.as_raw() as usize, frame, true);
        }
        if let Some(sc) = &scratch {
            b.give(sc.as_raw() as usize, frame, false);
        }
    }
    // (RT4, round 2f) Read-backs of rehydrated title structures, a few an op.
    let read = issue_reads(list, m, frame);
    Some(bound || read)
}

/// (RT3, step 1c, `hwrt::trace`) The host top level standing for the title's top level at `guest`: its address when
/// its region has held a built structure for [`READY`] frames (a guess that the list of its first build has run, as
/// for bottom levels: no submission-aware table yet); `Err(true)` when there is one not ready yet, `Err(false)` when
/// there is none (or the address holds a bottom level).
pub(crate) fn tlas(guest: u64) -> Result<(u64, u64, [u32; 2], Option<Arc<TopSnapshot>>), bool> {
    let m = manager().ok_or(false)?;
    let frame = crate::frame::current();
    let book = m.book.lock().unwrap_or_else(|e| e.into_inner());
    match book.map.get(&guest) {
        Some(h) if h.top && h.ready <= frame => {
            h.named.store(frame, Relaxed);
            // (RT4, round 2) With its age in frames and the instances it left out, for the compare line.
            Ok((h.region.va, frame.saturating_sub(h.built.load(Relaxed)), h.excluded, h.snapshot.clone()))
        }
        Some(h) if h.top => Err(true),
        _ => Err(false),
    }
}

/// (`hwrt::report`, every ten seconds) The line; and structures idle for [`IDLE`] frames let go.
pub(crate) fn report(frames: f64) {
    if !super::on() {
        return;
    }
    let c: Vec<u64> = COUNTS.iter().map(|x| x.swap(0, Relaxed)).collect();
    let per = |k: usize| c[k] as f64 / frames;
    // (RT4, round 2l) The card's memory against the budget the system gives us, and what of it is ours.
    {
        static LINES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
        let (arena_count, draining, holes) = manager().map_or((0, None, (0, 0, 0)), |m| {
            let b = m.book.lock().unwrap_or_else(|e| e.into_inner());
            (b.arenas.iter().flatten().count(), b.draining, b.holes())
        });
        let (pool_card, pool_upload, buffers, arenas, held, kinds, decoded, statics) = match manager() {
            Some(m) => {
                let b = m.book.lock().unwrap_or_else(|e| e.into_inner());
                let card = b.card_pooled();
                let kinds: [u64; 3] = std::array::from_fn(|k| b.pool.iter().filter(|p| p.kind as usize == k).map(|p| p.size).sum());
                (
                    card,
                    b.pooled.saturating_sub(card),
                    b.pool.len(),
                    b.arena_bytes(),
                    b.held,
                    kinds,
                    b.cache_bytes,
                    b.statics.len(),
                )
            }
            None => (0, 0, 0, 0, 0, [0; 3], 0, 0),
        };
        let vm = crate::host::host().and_then(|h| h.video_memory());
        // (round 2m) The structures budget from the system's figure: its budget less what is not ours, the pool's
        // cap and a margin.
        if os_budget_on()
            && let Some(v) = vm
        {
            let others = v[1].saturating_sub(arenas + pool_card);
            let room = v[0].saturating_sub(others + pool_most() + OS_MARGIN);
            EFFECTIVE.store(room.clamp(256 << 20, budget()), Relaxed);
        }
        let over = vm.is_some_and(|v| v[1] > v[0]);
        LINES[0].fetch_add(1, Relaxed);
        if over {
            LINES[1].fetch_add(1, Relaxed);
        }
        let (card_budget, used, shared) = vm.map_or((0, 0, 0), |v| (v[0] >> 20, v[1] >> 20, v[3] >> 20));
        tracing::info!(
            "hardware ray tracing memory (round 2l): margin to the budget {:+} MB (round 2r); the card's memory in use {used} MB of a budget of {card_budget} MB ({}{} MB), \
             the PC's memory shared with the card in use {shared} MB; lines over the budget so far {} of {}; ours on the card: \
             structure arenas {} MB (held {} MB of {} MB), pooled op buffers {} MB (cap {} MB; upload memory {} MB, {} \
             buffers); per frame: buffers made {:.2} ({:.1} MB), let go idle {:.2}, let go past the cap {:.2}, scratch runs \
             cut by a barrier {:.2}; (round 2m) by kind: scratch {} MB, sanitised vertices {} MB, upload {} MB (the PC's), \
             decoded cache {} MB (the PC's); structures budget now {} MB (the system's figure less what is not ours, the \
             pool's cap and {} MB; never above {} MB); compaction per frame: sizes read {:.2}, queued {:.2}, copied {:.2}, \
             moved {:.2}, dropped {:.2}, saved {:.2} MB (since the start {} MB); statics let go by the budget {:.2}, built \
             again when named {:.2} ({} statics' descs kept); (round 2n) card time a frame: {}; (round 2o) title refits of \
             a structure no top level named since its last build {:.2}, bottom levels built PREFER_FAST_BUILD {:.2}{}; (round 2p) \
             arenas of {} MB: {} on the card, made {:.2} a frame, given back {:.2} a frame ({} MB since the start), \
             emptying arena {}, structures moved out of it {:.2} a frame (copied {:.2}); (round 2r) arenas passed over by \
             the emptying {:.2} a frame, buffers given the lowest residency priority {:.2} a frame{}; (round 2s) holes {} \
             ({} MB), arenas' untouched ends {} MB, holes joined {:.2} a frame, hole bytes given back to an arena's end \
             {:.2} MB a frame, making card buffers of ours {:.3} ms a frame; (round 2t) the layer's alias copies \
             (R32_UINT -> R9G9B9E5, texture -> buffer -> texture) {:.2} a frame, {:.1} MB a frame one leg (card time: \
             with the stamps above)",
            card_budget as i64 - used as i64,
            if used > card_budget { "over by " } else { "under by " },
            used.abs_diff(card_budget),
            LINES[1].load(Relaxed),
            LINES[0].load(Relaxed),
            arenas >> 20,
            held >> 20,
            budget() >> 20,
            pool_card >> 20,
            pool_most() >> 20,
            pool_upload >> 20,
            buffers,
            per(C_POOL_MADE),
            per(C_POOL_MADE_BYTES) / (1u64 << 20) as f64,
            per(C_POOL_IDLE),
            per(C_POOL_CAPPED),
            per(C_SCRATCH_CUTS),
            kinds[0] >> 20,
            kinds[1] >> 20,
            kinds[2] >> 20,
            decoded >> 20,
            budget_now() >> 20,
            OS_MARGIN >> 20,
            budget() >> 20,
            per(C_CP_SIZED),
            per(C_CP_QUEUED),
            per(C_CP_COPIED),
            per(C_CP_SWAPPED),
            per(C_CP_DROPPED),
            per(C_CP_SAVED) / (1u64 << 20) as f64,
            CP_SAVED_TOTAL.load(Relaxed) >> 20,
            per(C_EVICT_STATIC),
            per(C_STATIC_REBUILT),
            statics,
            if stamps_on() {
                (0..STAMP_KINDS)
                    .filter(|&k| k < 5 || c[C_T_N + k] > 0)
                    .map(|k| format!("{} {:.2} ms ({:.2} timed)", stamp_name(k), per(C_T_US + k) / 1000.0, per(C_T_N + k)))
                    .collect::<Vec<_>>()
                    .join(", ")
            } else {
                "off (VICTORY_HW_RT_STAMPS)".to_string()
            },
            per(C_REFIT_UNNAMED),
            per(C_FAST_BUILDS),
            if fast_build_on() { "" } else { " (VICTORY_HW_RT_FAST_BUILD off)" },
            ARENA >> 20,
            arena_count,
            per(C_ARENA_MADE),
            per(C_ARENA_RELEASED),
            ARENA_RELEASED_TOTAL.load(Relaxed) >> 20,
            draining.map_or("none".to_string(), |d| format!("{d}")),
            per(C_MOVED),
            per(C_MOVES),
            per(C_DRAIN_SKIPPED),
            per(C_LOW_RESIDENCY),
            if low_residency_on() { "" } else { " (VICTORY_HW_RT_LOW_RESIDENCY off)" },
            holes.0,
            holes.1 >> 20,
            holes.2 >> 20,
            per(C_HOLES_JOINED),
            per(C_TAIL_BACK) / (1u64 << 20) as f64,
            per(C_MAKE_US) / 1000.0,
            per(C_ALIAS_N),
            per(C_ALIAS_BYTES) / (1u64 << 20) as f64,
        );
        // (RT4, round 2t) Who waits on the host's settles, and how long (`host::settlemeter`).
        #[cfg(feature = "diagnostics")]
        if stamps_on() {
            tracing::info!("settles by caller (RT4 round 2t, the five that waited longest): {}", crate::host::settle_meter_line(frames));
        }
    }
    let frame = crate::frame::current();
    let (arenas, held, cache, structures, missing, let_go) = match manager() {
        Some(m) => {
            let mut book = m.book.lock().unwrap_or_else(|e| e.into_inner());
            let idle: Vec<u64> = book
                .map
                .iter()
                .filter(|(_, h)| h.built.load(Relaxed).max(h.named.load(Relaxed)) + IDLE < frame)
                .map(|(&k, _)| k)
                .collect();
            for k in &idle {
                if let Some(h) = book.map.remove(k) {
                    let r = Arc::clone(&h.region);
                    drop(h);
                    book.give_back(r, frame);
                }
            }
            let missing = std::mem::take(&mut book.missing);
            let arenas: u64 = book.arena_bytes();
            (arenas, book.held, book.cache_bytes, book.map.len(), missing, idle.len())
        }
        None => (0, 0, 0, 0, Vec::new(), 0),
    };
    let inactive: Vec<String> =
        (0..I_N).filter(|&k| c[C_INACTIVE + k] > 0).map(|k| format!("{} {:.2}", INACTIVE_NAMES[k], per(C_INACTIVE + k))).collect();
    let missing: Vec<String> = missing.iter().map(|a| format!("{a:#x}")).collect();
    tracing::info!(
        "hardware ray tracing structures per frame (VICTORY_HW_RT=1, step 1b{}): ops {:.1}; bottom levels built {:.1}, \
         updated {:.1} (refits rebuilt because the shape changed {:.2}); geometries {:.1}, given inactive [{}]; skinned \
         vertex passes {:.1}; triangles clamped {:.1}; CPU positions made NaN {:.1}, past 1e5 {:.1}; meshlet headers \
         matching the title's count {:.2}, not {:.2}; winding flips {:.1}; top levels {:.2}, instances {:.0}: mapped \
         {:.0}, missing {:.1}, not ready {:.1} (title's mask 0 {:.1}); copies {:.2} (of unknown {:.2}); failed {:.2}; \
         host work {:.2} ms (round 2u: at the title's calls {:.2}, when ops run {:.2}; of both reading title memory \
         {:.2}); card memory: arenas {} MB, structures {} MB, decoded {} MB; host structures {}, let go \
         {}; top levels waiting for the placeholder {:.2}; flags seen: build {:#x}, geometry {:#x}, instance {:#x}; \
         held {} MB of a budget of {} MB, freed by the title {:.2}, let go by the budget {:.2}, built again after that \
         {:.2}, pooled buffers {} MB; missing guest addresses {:?}; (round 2) builds given their own region because a copy \
         shares theirs {:.2}, decoded entries whose title bytes changed {:.2}, instances left out with mask bit 7 {:.1}, \
         bit 6 {:.1}; (round 2b) instances whose descs changed between the call and the op {:.2} (mask/ID/flags {:.2}, \
         bottom level {:.2}); (round 2f) refits built whole by reason: no structure before {:.2}, top level or \
         built without ALLOW_UPDATE {:.2}, another shape {:.2}, not ready {:.2}, region shared {:.2}, updates off {:.2}; \
         rehydrated read-backs: queued {:.2}, past 4 MB {:.2}, recorded {:.2}, no card copy {:.2}, replaced \
         {:.2}, read {:.2} (so far {}), failed {:.2}, read again with the extent the header names {:.2}; (round 2j) walked from the \
         root: structures {:.2}, nodes reached {:.1}, box nodes with no child {:.1}, triangles {:.1}, sound {:.1}, in all-zero leaves {:.1} (round \
         2k: read again {READ_LATE} frames later {:.2}, their triangles {:.1}, in all-zero leaves {:.1}, structures with \
         fewer all-zero leaves than before {:.2}, dropped {:.2}); in a row \
         from dword 13: finite triangles {:.1}, sound {:.1}; walked against ours: the title's {:.0}, same winding {:.0}, \
         the other {:.0}, not in ours {:.0}, ours not in the title's {:.0}; in a row against ours: the title's triangles {:.0}: same winding in ours {:.0}, the other \
         {:.0}, not in ours {:.0}; ours not in the title's {:.0}; built from the title's triangles {:.2}; waiting {}, \
         in flight {}",
        if crate::ab::pick("VICTORY_HW_RT").is_some() { ", A/B" } else { "" },
        per(C_OPS),
        per(C_BUILT),
        per(C_UPDATED),
        per(C_UPDATE_REBUILT),
        per(C_GEOMETRIES),
        inactive.join(", "),
        per(C_SANITISED),
        per(C_CLAMPED),
        per(C_NAN_CPU),
        per(C_FAR),
        per(C_MESHLET_MATCH),
        per(C_MESHLET_MISMATCH),
        per(C_FLIPPED),
        per(C_TOP),
        per(C_INSTANCES),
        per(C_MAPPED),
        per(C_MISSING),
        per(C_NOT_READY),
        per(C_TITLE_MASK0),
        per(C_COPIES),
        per(C_COPY_UNKNOWN),
        per(C_FAILED),
        c[C_MICROS] as f64 / 1000.0 / frames,
        c[C_CAPTURE_US] as f64 / 1000.0 / frames,
        c[C_RUN_US] as f64 / 1000.0 / frames,
        c[C_TITLE_US] as f64 / 1000.0 / frames,
        arenas >> 20,
        held >> 20,
        cache >> 20,
        structures,
        let_go,
        per(C_TOP_WAITING),
        SEEN[0].load(Relaxed),
        SEEN[1].load(Relaxed),
        SEEN[2].load(Relaxed),
        held >> 20,
        budget() >> 20,
        per(C_FREED_TITLE),
        per(C_EVICTED),
        per(C_REBUILT_AFTER),
        M.get().and_then(Option::as_ref).map_or(0, |m| m.book.lock().unwrap_or_else(|e| e.into_inner()).pooled >> 20),
        missing,
        per(C_SHARED_SPARED),
        per(C_CACHE_STALE),
        per(C_EXCLUDED_80),
        per(C_EXCLUDED_40),
        per(C_DESC_CHANGED),
        per(C_DESC_CHANGED_MASK),
        per(C_DESC_CHANGED_BLAS),
        per(C_REFIT_NO_PREV),
        per(C_REFIT_KIND),
        per(C_REFIT_SHAPE),
        per(C_REFIT_READY),
        per(C_REFIT_SHARED),
        per(C_REFIT_POLICY),
        per(C_RD_WANTED),
        per(C_RD_NO_SIZE),
        per(C_RD_ISSUED),
        per(C_RD_NO_COPY),
        per(C_RD_GONE),
        per(C_RD_OK),
        READS_OK.load(Relaxed),
        per(C_RD_BAD),
        per(C_RD_SECOND),
        per(C_RD_TREE),
        per(C_RD_TREE_NODES),
        per(C_RD_TREE_EMPTY),
        per(C_RD_TREE_TRIS),
        per(C_RD_TREE_GOOD),
        per(C_RD_TREE_ZERO),
        per(C_RD_LATE),
        per(C_RD_LATE_TRIS),
        per(C_RD_LATE_ZERO),
        per(C_RD_LATE_FILLED),
        per(C_RD_LATE_GONE),
        per(C_RD_LIN_TRIS),
        per(C_RD_LIN_GOOD),
        per(C_RD_WALK_TITLE),
        per(C_RD_WALK_SAME),
        per(C_RD_WALK_REVERSED),
        per(C_RD_WALK_TITLE_ONLY),
        per(C_RD_WALK_OURS_ONLY),
        per(C_RD_TRI_TITLE),
        per(C_RD_TRI_SAME),
        per(C_RD_TRI_REVERSED),
        per(C_RD_TRI_TITLE_ONLY),
        per(C_RD_TRI_OURS_ONLY),
        per(C_RD_REBUILT),
        M.get().and_then(Option::as_ref).map_or(0, |m| m.book.lock().unwrap_or_else(|e| e.into_inner()).wanted.len()),
        IN_FLIGHT.load(Relaxed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (RT4, round 2s) Old holes that touch join; a young one waits; an old hole at an arena's end lowers the end; a
    /// hole in an arena given back stays as it is; an arena whose holes all join and reach the end is untouched again.
    #[test]
    fn holes_join_and_give_back_the_end() {
        let frame = 100;
        let young = frame - AGAIN + 1;
        let mut free = vec![(0, 80, 20, 0), (0, 10, 10, 0), (1, 0, 16, 0), (0, 0, 10, 0), (0, 40, 10, young)];
        let mut ends = vec![Some(100), None];
        assert_eq!(tidy_holes(&mut free, &mut ends, frame), (1, 20));
        assert_eq!(free, vec![(0, 0, 20, 0), (0, 40, 10, young), (1, 0, 16, 0)]);
        assert_eq!(ends, vec![Some(80), None]);
        free.push((0, 20, 20, 0));
        free.push((0, 50, 30, 0));
        assert_eq!(tidy_holes(&mut free, &mut ends, frame + AGAIN), (3, 80));
        assert_eq!(free, vec![(1, 0, 16, 0)]);
        assert_eq!(ends, vec![Some(0), None]);
    }

    /// A triangle naming a vertex past the count becomes 0,0,0; a flip swaps the first and last index.
    #[test]
    fn triangles_checked_and_flipped() {
        let mut out = Vec::new();
        push_triangle(&mut out, false, [1, 2, 3], 4, true);
        push_triangle(&mut out, false, [1, 2, 4], 4, false);
        push_triangle(&mut out, true, [5, 6, 7], 8, false);
        let u16s: Vec<u16> = out[..12].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!(u16s, [3, 2, 1, 0, 0, 0]);
        assert_eq!(dword(&out, 12), 5);
        assert_eq!(dword(&out, 20), 7);
    }

    /// (RT4, round 2f) A title bottom level read back: two triangles from a leaf with dword 12 bit 7 (0,1,2 and
    /// 1,3,2), a packed one or one whose leaves lie past the bytes refused; a triangle's winding is told apart from
    /// the other winding and kept under a turn of its corners.
    #[test]
    fn title_leaves_parsed_and_windings_told_apart() {
        let mut blob = vec![0u8; 128];
        blob[0..4].copy_from_slice(&(6u32 | 0x8002 << 16).to_le_bytes());
        blob[12..16].copy_from_slice(&1u32.to_le_bytes());
        blob[52..56].copy_from_slice(&64u32.to_le_bytes());
        let v: [[f32; 3]; 4] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]];
        for (k, p) in v.iter().enumerate() {
            for (c, x) in p.iter().enumerate() {
                let at = 64 + (k * 3 + c) * 4;
                blob[at..at + 4].copy_from_slice(&x.to_le_bytes());
            }
        }
        blob[64 + 48..64 + 52].copy_from_slice(&0x80u32.to_le_bytes());
        let (tris, leaves, marks) = title_triangles(&blob).expect("parses");
        assert_eq!((tris.len() / 36, leaves, marks), (2, 1, 0x8002));
        let f = |t: usize, k: usize| f32::from_bits(dword(&tris, t * 36 + k * 4));
        assert_eq!([f(1, 0), f(1, 1), f(1, 3), f(1, 4), f(1, 6), f(1, 7)], [1.0, 0.0, 1.0, 1.0, 0.0, 1.0]);
        let mut packed = blob.clone();
        packed[0..4].copy_from_slice(&(6u32 | 0x8102 << 16).to_le_bytes());
        assert!(title_triangles(&packed).is_err());
        assert!(title_triangles(&blob[..100]).is_err());
        let t = [v[0], v[1], v[2]];
        let (k, odd) = tri_key(&t).expect("key");
        assert_eq!(tri_key(&[v[1], v[2], v[0]]), Some((k, odd)));
        assert_eq!(tri_key(&[v[0], v[2], v[1]]), Some((k, !odd)));
    }

    /// (RT4, round 2j) A bottom level walked from its root: a box node naming triangles 0 and 1 of a triangle node
    /// gives both, each in its input order (vertices 0,1,2 and 1,3,2 with I, J naming the second and third), sound;
    /// an empty root gives none; a triangle outside the bounds or with no area is not sound.
    #[test]
    fn title_walked_from_the_root() {
        let mut blob = vec![0u8; 192];
        let put = |blob: &mut Vec<u8>, at: usize, x: u32| blob[at..at + 4].copy_from_slice(&x.to_le_bytes());
        put(&mut blob, 0, 6 | 0x8002 << 16);
        for (k, x) in [0.0f32, 0.0, 0.0, 1.0, 1.0, 0.0].iter().enumerate() {
            put(&mut blob, 16 + k * 4, x.to_bits());
        }
        // The leaves' frame: scale 1 on every axis, no offset.
        put(&mut blob, 60, 0x007F_7F7F);
        put(&mut blob, 48, (64 >> 3) | 4);
        for (c, x) in [(128 >> 3) as u32, (128 >> 3) | 1, u32::MAX, u32::MAX].iter().enumerate() {
            put(&mut blob, 64 + c * 4, *x);
        }
        let v: [[f32; 3]; 4] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]];
        for (k, p) in v.iter().enumerate() {
            for (c, x) in p.iter().enumerate() {
                put(&mut blob, 128 + (k * 3 + c) * 4, x.to_bits());
            }
        }
        // Per triangle: I names vertex 1 of the triangle, J vertex 2 (id 1 | 2 << 2).
        put(&mut blob, 128 + 60, 9 | 9 << 8);
        let w = walk_title(&blob);
        assert_eq!((w.reached[4], w.reached[0], w.reached[1], w.empty, w.past, w.good), (1, 1, 1, 0, 0, 2));
        assert!(w.tris.contains(&[v[0], v[1], v[2]]) && w.tris.contains(&[v[1], v[3], v[2]]));
        let mut empty = blob.clone();
        for c in 0..4 {
            put(&mut empty, 64 + c * 4, u32::MAX);
        }
        let w = walk_title(&empty);
        assert_eq!((w.empty, w.tris.len()), (1, 0));
        // (round 2k) Triangle 0 alone named, dword 12 bit 7: the pair gives triangle 1 too; all-zero vertices count apart.
        let mut pair = blob.clone();
        put(&mut pair, 68, u32::MAX);
        put(&mut pair, 128 + 48, 0x80);
        let w = walk_title(&pair);
        assert_eq!((w.tris.len(), w.zero), (2, 0));
        assert!(w.tris.contains(&[v[1], v[3], v[2]]));
        let mut zero = pair.clone();
        for k in 0..12 {
            put(&mut zero, 128 + k * 4, 0);
        }
        let w = walk_title(&zero);
        assert_eq!((w.tris.len(), w.zero), (0, 2));
        // A frame: x scaled by 2^16 and centred (bounds x 1..3, flag 0x40), y and z by 1.
        let mut framed = pair.clone();
        put(&mut framed, 16, 1f32.to_bits());
        put(&mut framed, 28, 3f32.to_bits());
        put(&mut framed, 60, 0x407F_7F8F);
        for k in 0..4 {
            put(&mut framed, 128 + k * 12, (v[k][0] * 65536.0).to_bits());
        }
        let w = walk_title(&framed);
        assert!(w.tris.contains(&[[2.0, 0.0, 0.0], [3.0, 0.0, 0.0], [2.0, 1.0, 0.0]]), "{:?}", w.tris);
        let (lo, hi) = header_bounds(&blob);
        assert!(!sound(&[[0.0; 3], [5.0, 0.0, 0.0], [0.0, 1.0, 0.0]], lo, hi));
        assert!(!sound(&[[0.0; 3], [1.0, 0.0, 0.0], [0.5, 0.0, 0.0]], lo, hi));
    }

    /// Positions past 1e10 or not finite become NaN; others stay.
    #[test]
    fn positions_made_sane() {
        assert_eq!(sane([1.0, -2.0, 3.0]), [1.0, -2.0, 3.0]);
        assert!(sane([f32::INFINITY, 0.0, 0.0]).iter().all(|c| c.to_bits() == NAN));
        assert!(sane([0.0, 2e10, 0.0]).iter().all(|c| c.to_bits() == NAN));
        assert!(SANITISE.contains("0x7FC00000"));
    }
}
