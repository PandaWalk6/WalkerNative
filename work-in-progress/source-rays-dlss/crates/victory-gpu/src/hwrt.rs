//! (RT2, hardware ray tracing, stage 1a) `VICTORY_HW_RT=1`: the first step towards the title's rays on host DXR
//! (`fault-sites\ray-tracing-work.md`, section RT2b). Nothing the title or the card does changes yet; the title's own
//! builder keeps running (the software path stays the reference and the fallback):
//!
//! - once, at the first call of the structure builder: the host device's ray tracing tier (`OPTIONS5`), its highest
//!   shader model and whether it is an `ID3D12Device5` (inline ray queries need tier 1.1 and shader model 6.5);
//! - a census of what the title gives its builder, the inputs host structures would be built from, a line every ten
//!   seconds beside the memory line: bottom levels (refits, allowing update, allowing compaction), their geometries by
//!   kind, flags and vertex/index format, where vertex and index buffers lie (a title buffer's copy, the in-place wc
//!   arena, other committed title memory, memory that is not committed); top levels and the instances they name, and
//!   of those how many name a structure the title had built, rehydrated or copied before (a guest-to-host table can
//!   only map those); rehydrations; copies by mode. A line for each vertex/index format pair the first time it is seen.
//!
//! The formats the title uses beside the standard ones (vertex format 16: positions quantised 24-24-16, 8 bytes a
//! vertex, with a 32-byte header before the buffer; index format 53: meshlet-packed) are as Darner (`hwrt.rs`, ported
//! there from Leslie-d-a/VIctory-NVIDIA-HWRT, original dakisback2/VIctory-Nvidia-Linux; GPL-3.0) read them in
//! `XboxBvhBuilder.dll`: counted here, decoded in stage 1b. Written anew for this tree.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use crate::bvhcalls::{dword, qword, title};

// (RT2, step 1b) Host DXR structures beside the title's builder.
mod structures;
pub(crate) use structures::{
    Op, Reads, STAMP_ALIAS, alias_copied, capture_batched, capture_copy, capture_rehydrate, reads_done, run, stamp_begin, stamp_end,
    stamps_on, stamps_taken, title_memory_unmapped, walk_kind,
};
/// (RT3, step 1c) `VICTORY_HW_RT_TRACE`: lifted trace programs on hardware rays.
pub(crate) mod trace;
/// (RT4) `VICTORY_HW_RT_TRACE_VERIFY=1`: the compare mode's counters.
pub(crate) mod verify;

/// `VICTORY_HW_RT=1` (off).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HW_RT").is_some_and(|v| v == "1"))
}

/// The vertex format of the title's quantised positions, and the index format of its meshlet-packed indices.
const QUANT24: u32 = 16;
const MESHLET: u32 = 53;
/// `D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_*`.
const ALLOW_UPDATE: u32 = 0x1;
const ALLOW_COMPACTION: u32 = 0x2;
const PERFORM_UPDATE: u32 = 0x20;
/// `D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE`.
const OPAQUE: u32 = 0x1;
/// Bytes of a build desc, a geometry desc, an instance desc.
const DESC: usize = 48;
const GEOMETRY: usize = 56;
const INSTANCE: usize = 64;
/// Geometries of one bottom level and instances of one top level looked at, at most.
const GEOMETRIES_MOST: usize = 4096;
const INSTANCES_MOST: usize = 16384;
/// Structures remembered as built, at most (then the oldest half is forgotten).
const KNOWN_MOST: usize = 1 << 18;

/// Where title memory lies: 0 nowhere (address 0), 1 all of it in one title buffer (its host copy has a GPU address),
/// 2 the in-place wc arena (the card's memory itself), 3 other committed title memory, 4 not committed.
const PLACES: usize = 5;
const PLACE_NAMES: [&str; PLACES] = ["none", "title buffer", "in-place arena", "other committed", "not committed"];

fn place(at: u64, len: u64) -> usize {
    if at == 0 {
        return 0;
    }
    let len = len.max(1);
    if crate::wcinplace::contains(at as usize, len as usize) {
        2
    } else if crate::shadow::in_buffer(at, len).is_some() {
        1
    } else if crate::texture::committed(at as *const u8, len as usize) {
        3
    } else {
        4
    }
}

// Counts since the last line.
const C_BOTTOM: usize = 0;
const C_REFIT: usize = 1;
const C_DYNAMIC: usize = 2;
const C_COMPACT: usize = 3;
const C_GEOMETRIES: usize = 4;
const C_BOXES: usize = 5;
const C_OPAQUE: usize = 6;
const C_TRANSFORM: usize = 7;
const C_TRIANGLES: usize = 8;
const C_VB: usize = 9; // .. + PLACES
const C_DYN_VB: usize = C_VB + PLACES;
const C_IB: usize = C_DYN_VB + PLACES;
const C_QUANT_HEADER: usize = C_IB + PLACES;
const C_TOP: usize = C_QUANT_HEADER + 1;
const C_INSTANCES: usize = C_TOP + 1;
const C_INST_DESCS: usize = C_INSTANCES + 1; // .. + PLACES: where a top level's instance descs lie
const C_INST_READ: usize = C_INST_DESCS + PLACES;
const C_INST_KNOWN: usize = C_INST_READ + 1;
const C_INST_UNKNOWN: usize = C_INST_KNOWN + 1;
const C_INST_NULL: usize = C_INST_UNKNOWN + 1;
const C_INST_MASK0: usize = C_INST_NULL + 1;
const C_REHYDRATE: usize = C_INST_MASK0 + 1;
const C_REHYDRATED: usize = C_REHYDRATE + 1;
const C_REHYDRATE_GEOMETRIES: usize = C_REHYDRATED + 1;
const C_COPY: usize = C_REHYDRATE_GEOMETRIES + 1; // .. + 6: modes 0-4, other
const C_COPY_SOURCE_KNOWN: usize = C_COPY + 6;
const C_UNREAD: usize = C_COPY_SOURCE_KNOWN + 1;
const C_N: usize = C_UNREAD + 1;
static COUNTS: [AtomicU64; C_N] = [const { AtomicU64::new(0) }; C_N];

fn add(which: usize, n: u64) {
    COUNTS[which].fetch_add(n, Relaxed);
}

/// Geometries a window by (vertex format, index format); pairs seen since the start (a line the first time).
#[derive(Default)]
struct Formats {
    window: HashMap<(u32, u32), u64>,
    seen: HashSet<(u32, u32)>,
}
static FORMATS: OnceLock<Mutex<Formats>> = OnceLock::new();

fn formats() -> std::sync::MutexGuard<'static, Formats> {
    FORMATS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Guest addresses of structures the title had built, rehydrated or copied into.
static KNOWN: OnceLock<Mutex<HashSet<u64>>> = OnceLock::new();

fn known() -> std::sync::MutexGuard<'static, HashSet<u64>> {
    KNOWN.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn remember(dest: u64) {
    if dest == 0 {
        return;
    }
    let mut k = known();
    if k.len() >= KNOWN_MOST {
        // shortcut: forgets all, not the oldest half (a census, not a table that maps).
        k.clear();
    }
    k.insert(dest);
}

/// A triangle geometry desc's fields: flags, transform, index format, vertex format, index count, vertex count,
/// index buffer, vertex buffer, stride.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Triangles {
    flags: u32,
    transform: u64,
    index_format: u32,
    vertex_format: u32,
    indices: u32,
    vertices: u32,
    ib: u64,
    vb: u64,
    stride: u64,
}

/// `None` for a geometry of boxes (kind 1) or one that is not a geometry desc.
fn triangles(g: &[u8]) -> Option<Triangles> {
    (g.len() >= GEOMETRY && dword(g, 0) == 0).then(|| Triangles {
        flags: dword(g, 4),
        transform: qword(g, 8),
        index_format: dword(g, 16),
        vertex_format: dword(g, 20),
        indices: dword(g, 24),
        vertices: dword(g, 28),
        ib: qword(g, 32),
        vb: qword(g, 40),
        stride: qword(g, 48),
    })
}

/// The bytes a vertex buffer spans. The quantised format's stride may carry bits above 0x7FFF (Darner masks them);
/// it takes 8 bytes a vertex at least.
fn vertex_bytes(t: &Triangles) -> u64 {
    let stride = if t.vertex_format == QUANT24 { (t.stride & 0x7FFF).max(8) } else { t.stride.max(1) };
    u64::from(t.vertices.max(1)) * stride
}

/// The bytes an index buffer spans (1 for the meshlet-packed form, whose length is in its own header).
fn index_bytes(t: &Triangles) -> u64 {
    match t.index_format {
        0 => 0,
        MESHLET => 1,
        // DXGI R32_UINT (42), R32_TYPELESS (39); the rest taken as 16-bit.
        39 | 42 => u64::from(t.indices) * 4,
        _ => u64::from(t.indices) * 2,
    }
}

/// The geometry descs of a bottom level's inputs (24 bytes: kind, flags, count, layout, descs), copied.
fn geometry_descs(inputs: &[u8]) -> Option<Vec<Vec<u8>>> {
    let (count, pointers, descs) = (dword(inputs, 8) as usize, dword(inputs, 12) == 1, qword(inputs, 16));
    if count == 0 || count > GEOMETRIES_MOST {
        return None;
    }
    if pointers {
        let p = title(descs, 8 * count)?;
        (0..count).map(|k| title(qword(&p, 8 * k), GEOMETRY)).collect()
    } else {
        Some(title(descs, GEOMETRY * count)?.chunks_exact(GEOMETRY).map(<[u8]>::to_vec).collect())
    }
}

/// A bottom level's geometries counted (`rehydrate`: of a rehydration).
fn census_bottom(inputs: &[u8], dynamic: bool, rehydrate: bool) {
    let Some(descs) = geometry_descs(inputs) else {
        add(C_UNREAD, 1);
        return;
    };
    let mut fresh = Vec::new();
    {
        let mut f = formats();
        for g in &descs {
            add(C_GEOMETRIES, 1);
            if rehydrate {
                add(C_REHYDRATE_GEOMETRIES, 1);
            }
            let Some(t) = triangles(g) else {
                add(C_BOXES, 1);
                continue;
            };
            if t.flags & OPAQUE != 0 {
                add(C_OPAQUE, 1);
            }
            if t.transform != 0 {
                add(C_TRANSFORM, 1);
            }
            add(C_TRIANGLES, u64::from(if t.index_format == 0 { t.vertices } else { t.indices } / 3));
            let vb = place(t.vb, vertex_bytes(&t));
            add(C_VB + vb, 1);
            if dynamic {
                add(C_DYN_VB + vb, 1);
            }
            add(C_IB + place(t.ib, index_bytes(&t)), 1);
            if t.vertex_format == QUANT24 && t.vb >= 0x20 && crate::texture::committed((t.vb - 0x20) as *const u8, 0x20) {
                add(C_QUANT_HEADER, 1);
            }
            let key = (t.vertex_format, t.index_format);
            *f.window.entry(key).or_default() += 1;
            if f.seen.len() < 64 && f.seen.insert(key) {
                fresh.push((t, vb));
            }
        }
    }
    for (t, vb) in fresh {
        tracing::info!(
            vertex_format = t.vertex_format,
            index_format = t.index_format,
            stride = format_args!("{:#x}", t.stride),
            vertices = t.vertices,
            indices = t.indices,
            flags = format_args!("{:#x}", t.flags),
            vb = format_args!("{:#x}", t.vb),
            vb_place = PLACE_NAMES[vb],
            ib = format_args!("{:#x}", t.ib),
            ib_place = PLACE_NAMES[place(t.ib, index_bytes(&t))],
            dynamic,
            rehydrate,
            "hardware ray tracing census (stage 1a): a geometry format pair seen for the first time"
        );
    }
}

/// An instance desc's mask and structure address (`D3D12_RAYTRACING_INSTANCE_DESC`: the 3x4 transform, then
/// `InstanceID:24 | InstanceMask:8`, `ContributionToHitGroupIndex:24 | Flags:8`, the structure's address).
fn instance(d: &[u8]) -> (u32, u64) {
    (dword(d, 48) >> 24, qword(d, 56))
}

/// A top level's instances counted.
fn census_top(inputs: &[u8]) {
    let (count, pointers, descs) = (dword(inputs, 8) as usize, dword(inputs, 12) == 1, qword(inputs, 16));
    add(C_INSTANCES, count as u64);
    let n = count.min(INSTANCES_MOST);
    add(C_INST_DESCS + place(descs, (INSTANCE * n) as u64), 1);
    if n == 0 || pointers {
        // shortcut: the array-of-pointers form is not read (counted as unread if the title uses it).
        if pointers {
            add(C_UNREAD, 1);
        }
        return;
    }
    let Some(bytes) = title(descs, INSTANCE * n) else { return };
    let k = known();
    for d in bytes.chunks_exact(INSTANCE) {
        add(C_INST_READ, 1);
        let (mask, at) = instance(d);
        if mask == 0 {
            add(C_INST_MASK0, 1);
        }
        if at == 0 {
            add(C_INST_NULL, 1);
        } else if k.contains(&at) {
            add(C_INST_KNOWN, 1);
        } else {
            add(C_INST_UNKNOWN, 1);
        }
    }
}

/// (`bvhcalls`, a batched build) Its elements (80 bytes each: the 48-byte build desc first).
pub(crate) fn batched(elements: &[u8]) {
    device_check();
    for e in elements.chunks_exact(80) {
        let inputs = &e[8..8 + 24];
        let flags = dword(inputs, 4);
        if dword(inputs, 0) == 0 {
            add(C_TOP, 1);
            census_top(inputs);
        } else {
            add(C_BOTTOM, 1);
            if flags & PERFORM_UPDATE != 0 {
                add(C_REFIT, 1);
            }
            if flags & ALLOW_UPDATE != 0 {
                add(C_DYNAMIC, 1);
            }
            if flags & ALLOW_COMPACTION != 0 {
                add(C_COMPACT, 1);
            }
            census_bottom(inputs, flags & (ALLOW_UPDATE | PERFORM_UPDATE) != 0, false);
        }
        remember(qword(e, 0));
    }
}

/// (`bvhcalls`, a batched rehydration) `n` build descs at `descs`.
pub(crate) fn rehydrate(n: usize, descs: u64) {
    device_check();
    add(C_REHYDRATE, 1);
    add(C_REHYDRATED, n as u64);
    let Some(bytes) = title(descs, DESC * n.min(4096)) else {
        add(C_UNREAD, 1);
        return;
    };
    for d in bytes.chunks_exact(DESC) {
        census_bottom(&d[8..8 + 24], false, true);
        remember(qword(d, 0));
    }
}

/// (`bvhcalls`, a copy) `mode`: 0 clone, 1 compact, 2 visualisation, 3 serialise, 4 deserialise.
pub(crate) fn copy(dest: u64, source: u64, mode: u32) {
    device_check();
    add(C_COPY + (mode as usize).min(5), 1);
    if known().contains(&source) {
        add(C_COPY_SOURCE_KNOWN, 1);
    }
    remember(dest);
}

/// Once: what the host device offers for ray tracing.
fn device_check() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Some(host) = crate::host::host() else {
            tracing::warn!("hardware ray tracing (VICTORY_HW_RT=1): no host device to ask");
            return;
        };
        let mut o5 = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
        // SAFETY: the query writes its own structure of the given size.
        let ok5 = unsafe {
            host.device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS5, (&raw mut o5).cast(), size_of_val(&o5) as u32)
        }
        .is_ok();
        // The highest model the runtime knows of these (it refuses one it does not know).
        let mut model = 0;
        for want in [0x69, 0x68, 0x67, 0x66, 0x65] {
            let mut m = D3D12_FEATURE_DATA_SHADER_MODEL { HighestShaderModel: D3D_SHADER_MODEL(want) };
            // SAFETY: as above.
            if unsafe {
                host.device.CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, (&raw mut m).cast(), size_of_val(&m) as u32)
            }
            .is_ok()
            {
                model = m.HighestShaderModel.0;
                break;
            }
        }
        let device5 = host.device.cast::<ID3D12Device5>().is_ok();
        let ready = ok5 && o5.RaytracingTier.0 >= D3D12_RAYTRACING_TIER_1_1.0 && model >= 0x65 && device5;
        tracing::info!(
            options5 = ok5,
            raytracing_tier = o5.RaytracingTier.0,
            shader_model = format_args!("{model:#x}"),
            device5,
            ready,
            "hardware ray tracing (VICTORY_HW_RT=1, stage 1a): the host device (inline ray queries need raytracing tier \
             11 = 1.1, and shader model 0x65 = 6.5)"
        );
    });
}

/// (`bvhcalls::report`, every ten seconds) The line.
pub(crate) fn report(frames: f64) {
    trace::report(frames);
    if !on() {
        return;
    }
    structures::report(frames);
    let c: Vec<f64> = COUNTS.iter().map(|x| x.swap(0, Relaxed) as f64 / frames).collect();
    let places = |from: usize| {
        (0..PLACES).filter(|&p| c[from + p] > 0.0).map(|p| format!("{} {:.1}", PLACE_NAMES[p], c[from + p])).collect::<Vec<_>>().join(", ")
    };
    let mut pairs: Vec<((u32, u32), u64)> = formats().window.drain().collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1));
    let pairs: Vec<String> =
        pairs.iter().take(8).map(|((v, i), n)| format!("{v}/{i}: {:.1}", *n as f64 / frames)).collect();
    tracing::info!(
        "hardware ray tracing census per frame (VICTORY_HW_RT=1, stage 1a): bottom levels {:.1} ({:.1} refits, {:.1} \
         allowing update, {:.1} allowing compaction), geometries {:.1} ({:.1} of boxes, {:.1} opaque, {:.1} with a \
         transform), {:.0} triangles; vertex buffers [{}], of dynamic levels [{}]; index buffers [{}]; quantised \
         headers readable {:.1}; formats vertex/index [{}]; top levels {:.2} with {:.0} instances (descs [{}]; read \
         {:.0}: known {:.0}, unknown {:.0}, null {:.0}, mask 0 {:.0}); rehydrations {:.2} ({:.1} structures, {:.1} \
         geometries); copies clone {:.2}, compact {:.2}, other {:.2} (source known {:.2}); unread {:.2}; structures \
         known {}",
        c[C_BOTTOM],
        c[C_REFIT],
        c[C_DYNAMIC],
        c[C_COMPACT],
        c[C_GEOMETRIES],
        c[C_BOXES],
        c[C_OPAQUE],
        c[C_TRANSFORM],
        c[C_TRIANGLES],
        places(C_VB),
        places(C_DYN_VB),
        places(C_IB),
        c[C_QUANT_HEADER],
        pairs.join(", "),
        c[C_TOP],
        c[C_INSTANCES],
        places(C_INST_DESCS),
        c[C_INST_READ],
        c[C_INST_KNOWN],
        c[C_INST_UNKNOWN],
        c[C_INST_NULL],
        c[C_INST_MASK0],
        c[C_REHYDRATE],
        c[C_REHYDRATED],
        c[C_REHYDRATE_GEOMETRIES],
        c[C_COPY],
        c[C_COPY + 1],
        c[C_COPY + 2] + c[C_COPY + 3] + c[C_COPY + 4] + c[C_COPY + 5],
        c[C_COPY_SOURCE_KNOWN],
        c[C_UNREAD],
        known().len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry(vertex_format: u32, index_format: u32, stride: u64) -> Vec<u8> {
        let mut g = vec![0u8; GEOMETRY];
        g[4..8].copy_from_slice(&OPAQUE.to_le_bytes());
        g[16..20].copy_from_slice(&index_format.to_le_bytes());
        g[20..24].copy_from_slice(&vertex_format.to_le_bytes());
        g[24..28].copy_from_slice(&300u32.to_le_bytes());
        g[28..32].copy_from_slice(&100u32.to_le_bytes());
        g[32..40].copy_from_slice(&0x7_0000_0000u64.to_le_bytes());
        g[40..48].copy_from_slice(&0x7_1000_0020u64.to_le_bytes());
        g[48..56].copy_from_slice(&stride.to_le_bytes());
        g
    }

    /// A geometry desc's fields sit where D3D12 puts them; the quantised stride is masked and at least 8; index
    /// spans follow the format; boxes are not triangles.
    #[test]
    fn geometry_fields_and_spans() {
        let t = triangles(&geometry(QUANT24, MESHLET, 0x8008)).unwrap();
        assert_eq!((t.vertex_format, t.index_format, t.indices, t.vertices), (QUANT24, MESHLET, 300, 100));
        assert_eq!((t.ib, t.vb, t.flags & OPAQUE), (0x7_0000_0000, 0x7_1000_0020, OPAQUE));
        assert_eq!(vertex_bytes(&t), 100 * 8);
        assert_eq!(index_bytes(&t), 1);
        let f = triangles(&geometry(6, 42, 12)).unwrap();
        assert_eq!((vertex_bytes(&f), index_bytes(&f)), (1200, 1200));
        let mut boxes = geometry(6, 57, 12);
        boxes[0] = 1;
        assert!(triangles(&boxes).is_none());
        assert_eq!(place(0, 16), 0);
    }

    /// An instance desc's mask is the top byte of its fifth dword from the transform's end; the structure address
    /// its last qword.
    #[test]
    fn instance_fields() {
        let mut d = vec![0u8; INSTANCE];
        d[48..52].copy_from_slice(&(0xFFu32 << 24 | 7).to_le_bytes());
        d[56..64].copy_from_slice(&0xd_6000_0100u64.to_le_bytes());
        assert_eq!(instance(&d), (0xFF, 0xd_6000_0100));
    }
}
