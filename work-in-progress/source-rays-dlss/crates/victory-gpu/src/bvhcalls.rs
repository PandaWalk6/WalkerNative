//! (RT1, rays stage 2, W4) The title's calls to its ray-tracing structure builder (`XboxBvhBuilder.dll`), seen where
//! the title's imports of it are bound (`apps\victory\src\run.rs`), each behind its own switch, off by default:
//!
//! - `VICTORY_BVH_CALLS=1`: the four methods are bound to wrappers that call the builder's own with the title's
//!   arguments unchanged and count what each call asks for (a line every ten seconds, beside the memory line): batched
//!   builds and their elements (top and bottom levels, refits, triangles, compacted sizes asked), rehydrations, copies.
//! - `VICTORY_BVH_SIZE_ANSWER=1` (with `VICTORY_BVH_BUILDER=1`): a structure's compacted size is in its slot when the
//!   title reads it. The prebuild wrapper remembers the largest result the builder told the title for each input shape
//!   (kind, flags, counts and formats, not addresses); a batched build writes that size into every compacted-size slot
//!   it asks for, before the builder's call and again after it; the builder's own one-thread stage that would store the
//!   size into such a slot later (frames later, at the card) is left out ([`skip_size_store`]), so the slot keeps the
//!   answer whatever list reuses it. The title then allocates the builder's bound, not the compacted size: the
//!   structures stay whole, the title's state is not bit-exact (more memory).
//!
//! Idea: Prometheus 0.6-exp1 `dxr.rs` (`VICTORY_BVH_SIZE_ANSWER`, after trustno1 801070ae), where the late store is
//! kept out where shader writes land in title memory; here the store's stage is left out instead, which holds in
//! place too (the in-place arena has no copy-back to filter). Written anew for this tree. The formats are the PC
//! D3D12 ones the title passes (a batched element: the 48-byte build desc, at 48 the number of postbuild descs, at 56
//! their address, 80 bytes in all: the title's own code at 0x142490110 fills them so).

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

const BATCHED: &str = "?BuildRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList6@@IPEBUD3D12XBOX_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_BATCHED_DESC2@@@Z";
const PREBUILD: &str = "?GetRaytracingAccelerationStructurePrebuildInfo@XboxBvhBuilder@@QEAAXPEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS@@PEBUD3D12XBOX_XDXR_STREAM_DESC@@PEAUD3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO@@@Z";
const REHYDRATE: &str = "?RehydrateRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@QEAAJPEAUID3D12GraphicsCommandList8@@IPEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC@@PEB_K@Z";
const COPY: &str = "?CopyRaytracingAccelerationStructure@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList4@@_K1W4D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE@@@Z";

const DESC_BYTES: usize = 48;
const INPUTS_BYTES: usize = 24;
const ELEMENT_BYTES: usize = 80;
const GEOMETRY_BYTES: usize = 56;
const POSTBUILD_BYTES: usize = 16;
/// `D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_COMPACTED_SIZE`.
const COMPACTED: u32 = 0;
/// `D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PERFORM_UPDATE`.
const UPDATE: u32 = 0x20;
/// Elements of one batched call looked at, at most.
const ELEMENTS_MOST: usize = 4096;

fn one(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| v == "1")
}

/// `VICTORY_BVH_CALLS=1`.
pub(crate) fn counting() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| one("VICTORY_BVH_CALLS"))
}

/// `VICTORY_BVH_SIZE_ANSWER=1`, only with `VICTORY_BVH_BUILDER=1` (without the builder nothing stores a size).
pub(crate) fn answering() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| one("VICTORY_BVH_SIZE_ANSWER") && one("VICTORY_BVH_BUILDER"))
}

/// The builder's own methods: batched build, prebuild, rehydration, copy.
static REAL: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];

/// (`run.rs`, binding the title's imports of `XboxBvhBuilder.dll`) The address to bind instead of `real`, the
/// builder's export named `symbol`, when a switch above asks for it.
pub fn hook(symbol: &str, real: usize) -> Option<usize> {
    // (RT2, stage 1a) `VICTORY_HW_RT=1` binds them too, for its census (`crate::hwrt`).
    let seen = counting() || crate::hwrt::on();
    if real == 0 || !(seen || answering()) {
        return None;
    }
    let (which, wrapper) = match symbol {
        BATCHED => (0, batched as *const () as usize),
        PREBUILD => (1, prebuild as *const () as usize),
        REHYDRATE if seen => (2, rehydrate as *const () as usize),
        COPY if seen => (3, copy as *const () as usize),
        _ => return None,
    };
    REAL[which].store(real, Relaxed);
    tracing::info!(symbol, "the structure builder's method bound to RT1's wrapper (VICTORY_BVH_CALLS / VICTORY_BVH_SIZE_ANSWER)");
    Some(wrapper)
}

pub(crate) fn dword(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

pub(crate) fn qword(b: &[u8], at: usize) -> u64 {
    u64::from(dword(b, at)) | u64::from(dword(b, at + 4)) << 32
}

/// `len` bytes of committed title memory at `at`, copied.
pub(crate) fn title(at: u64, len: usize) -> Option<Vec<u8>> {
    if at == 0 || len == 0 || !crate::texture::committed(at as *const u8, len) {
        return None;
    }
    // SAFETY: committed memory, read while the title's thread is in the builder's call (it wrote what it passes).
    Some(unsafe { std::slice::from_raw_parts(at as *const u8, len) }.to_vec())
}

/// `D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS`: top level, flags, count, descs as pointers, descs.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Inputs {
    top: bool,
    flags: u32,
    count: u32,
    pointers: bool,
    descs: u64,
}

fn inputs(b: &[u8]) -> Option<Inputs> {
    if b.len() < INPUTS_BYTES || dword(b, 0) > 1 || dword(b, 12) > 1 {
        return None;
    }
    Some(Inputs { top: dword(b, 0) == 0, flags: dword(b, 4), count: dword(b, 8), pointers: dword(b, 12) == 1, descs: qword(b, 16) })
}

/// A geometry desc's part of the shape: kind, flags, formats, counts (triangles: index format, vertex format, index
/// count, vertex count; boxes: count). Its triangle count too.
fn geometry(b: &[u8]) -> Option<([u64; 5], u64)> {
    if b.len() < GEOMETRY_BYTES {
        return None;
    }
    match dword(b, 0) {
        0 => {
            let (index_format, indices, vertices) = (dword(b, 16), dword(b, 24), dword(b, 28));
            let triangles = u64::from(if index_format == 0 { vertices } else { indices } / 3);
            Some(([0, u64::from(dword(b, 4)), u64::from(index_format) << 32 | u64::from(dword(b, 20)), u64::from(indices), u64::from(vertices)], triangles))
        }
        1 => Some(([1, u64::from(dword(b, 4)), 0, qword(b, 8), 0], 0)),
        _ => None,
    }
}

/// The shape of `inputs` (what the builder's size bound follows from) and its triangles; `None` if its geometry
/// descs cannot be read.
fn shape(i: &Inputs) -> Option<(u64, u64)> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (i.top, i.flags, i.count).hash(&mut h);
    if i.top {
        return Some((h.finish(), 0));
    }
    let n = i.count as usize;
    if n == 0 || n > 4096 {
        return None;
    }
    let descs: Vec<Vec<u8>> = if i.pointers {
        let p = title(i.descs, 8 * n)?;
        (0..n).map(|k| title(qword(&p, 8 * k), GEOMETRY_BYTES)).collect::<Option<_>>()?
    } else {
        title(i.descs, GEOMETRY_BYTES * n)?.chunks_exact(GEOMETRY_BYTES).map(<[u8]>::to_vec).collect()
    };
    let mut triangles = 0;
    for d in &descs {
        let (key, t) = geometry(d)?;
        key.hash(&mut h);
        triangles += t;
    }
    Some((h.finish(), triangles))
}

/// The largest result the builder told the title, by shape (at most [`TOLD_MOST`], the oldest forgotten).
#[derive(Default)]
struct Told {
    sizes: HashMap<u64, u64>,
    order: VecDeque<u64>,
}
const TOLD_MOST: usize = 4096;
static TOLD: OnceLock<Mutex<Told>> = OnceLock::new();

fn told() -> std::sync::MutexGuard<'static, Told> {
    TOLD.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Calls of the prebuild method without and with a stream desc: asked again only in the form the title uses.
static STREAMS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Slots holding an answer of ours (8-byte aligned title addresses).
static ANSWERED: OnceLock<Mutex<HashSet<u64>>> = OnceLock::new();
const ANSWERED_MOST: usize = 1 << 16;

fn answered() -> std::sync::MutexGuard<'static, HashSet<u64>> {
    ANSWERED.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

// Counts since the last line.
const C_BATCHED: usize = 0;
const C_BOTTOM: usize = 1;
const C_TOP: usize = 2;
const C_REFITS: usize = 3;
const C_TRIANGLES: usize = 4;
const C_INSTANCES: usize = 5;
const C_SIZES_ASKED: usize = 6;
const C_ANSWERED: usize = 7;
const C_UNANSWERED: usize = 8;
const C_REHYDRATE: usize = 9;
const C_REHYDRATED: usize = 10;
const C_COPIES: usize = 11;
const C_SKIPPED: usize = 12;
const C_PREBUILDS: usize = 13;
const C_UNREAD: usize = 14;
const C_N: usize = 15;
static COUNTS: [AtomicU64; C_N] = [const { AtomicU64::new(0) }; C_N];

fn add(which: usize, n: u64) {
    COUNTS[which].fetch_add(n, Relaxed);
}

type Prebuild = extern "system" fn(*mut c_void, *const c_void, *const c_void, *mut u64);

/// `GetRaytracingAccelerationStructurePrebuildInfo(inputs, stream desc, info)`.
extern "system" fn prebuild(this: *mut c_void, inputs_at: *const c_void, stream: *const c_void, info: *mut u64) {
    let real = REAL[1].load(Relaxed);
    if real == 0 {
        return;
    }
    // SAFETY: the builder's method with the title's arguments.
    let real: Prebuild = unsafe { std::mem::transmute(real) };
    real(this, inputs_at, stream, info);
    add(C_PREBUILDS, 1);
    STREAMS[usize::from(!stream.is_null())].fetch_add(1, Relaxed);
    if !answering() {
        return;
    }
    let read = title(inputs_at as u64, INPUTS_BYTES).as_deref().and_then(inputs);
    let size = title(info as u64, 8).map(|b| qword(&b, 0));
    if let (Some(i), Some(size)) = (read, size)
        && let Some((key, _)) = shape(&i)
        && size != 0
    {
        let mut t = told();
        if t.sizes.insert(key, size).is_none() {
            t.order.push_back(key);
            if t.order.len() > TOLD_MOST
                && let Some(old) = t.order.pop_front()
            {
                t.sizes.remove(&old);
            }
        }
    }
}

/// The bound for `inputs` (at `at` in title memory): as the builder told the title, else asked again in the form the
/// title uses (only the stream-less one is asked again).
fn bound(this: *mut c_void, i: &Inputs, at: u64) -> Option<u64> {
    let (key, _) = shape(i)?;
    if let Some(&size) = told().sizes.get(&key) {
        return Some(size);
    }
    let real = REAL[1].load(Relaxed);
    if real == 0 || STREAMS[0].load(Relaxed) == 0 || STREAMS[1].load(Relaxed) != 0 {
        return None;
    }
    let mut info = [0u64; 3];
    // SAFETY: the builder's method with the inputs the title passed to its batched build, and three qwords of ours.
    let real: Prebuild = unsafe { std::mem::transmute(real) };
    real(this, at as *const c_void, std::ptr::null(), info.as_mut_ptr());
    (info[0] != 0 && info[0] < 1 << 32).then_some(info[0])
}

fn put(slot: u64, size: u64) {
    let bytes = size.to_le_bytes();
    crate::host::write_mapped(slot as *mut u8, bytes.as_ptr(), 8);
}

/// `BuildRaytracingAccelerationStructureBatched2X(list, n, elements)`.
extern "system" fn batched(this: *mut c_void, list: *mut c_void, n: u32, descs: *const c_void) {
    let n = n as usize;
    let elements = title(descs as u64, ELEMENT_BYTES * n.min(ELEMENTS_MOST));
    if crate::hwrt::on()
        && let Some(bytes) = &elements
    {
        crate::hwrt::batched(bytes);
    }
    let mut answers: Vec<(u64, u64)> = Vec::new();
    add(C_BATCHED, 1);
    match &elements {
        None => add(C_UNREAD, n as u64),
        Some(bytes) => {
            for (k, e) in bytes.chunks_exact(ELEMENT_BYTES).enumerate() {
                let Some(i) = inputs(&e[8..8 + INPUTS_BYTES]) else {
                    add(C_UNREAD, 1);
                    continue;
                };
                if i.top {
                    add(C_TOP, 1);
                    add(C_INSTANCES, u64::from(i.count));
                } else {
                    add(C_BOTTOM, 1);
                    if counting()
                        && let Some((_, t)) = shape(&i)
                    {
                        add(C_TRIANGLES, t);
                    }
                }
                if i.flags & UPDATE != 0 {
                    add(C_REFITS, 1);
                }
                let posts = dword(e, 48) as usize;
                if !(1..=8).contains(&posts) {
                    continue;
                }
                let Some(p) = title(qword(e, 56), POSTBUILD_BYTES * posts) else { continue };
                for post in p.chunks_exact(POSTBUILD_BYTES) {
                    let (slot, kind) = (qword(post, 0), dword(post, 8));
                    if kind != COMPACTED {
                        // A slot asked for other information is the builder's again.
                        answered().remove(&(slot & !7));
                        continue;
                    }
                    add(C_SIZES_ASKED, 1);
                    if !answering() {
                        continue;
                    }
                    let at = descs as u64 + (k * ELEMENT_BYTES + 8) as u64;
                    match bound(this, &i, at).filter(|_| slot.is_multiple_of(8) && title(slot, 8).is_some()) {
                        Some(size) => {
                            let mut a = answered();
                            if a.len() < ANSWERED_MOST || a.contains(&slot) {
                                a.insert(slot);
                                drop(a);
                                put(slot, size);
                                answers.push((slot, size));
                                add(C_ANSWERED, 1);
                            } else {
                                add(C_UNANSWERED, 1);
                            }
                        }
                        None => {
                            answered().remove(&slot);
                            add(C_UNANSWERED, 1);
                        }
                    }
                }
            }
        }
    }
    let real = REAL[0].load(Relaxed);
    if real != 0 {
        // SAFETY: the builder's method with the title's arguments.
        let real: extern "system" fn(*mut c_void, *mut c_void, u32, *const c_void) = unsafe { std::mem::transmute(real) };
        real(this, list, n as u32, descs);
    }
    // What the builder may have written meanwhile: ours again.
    for (slot, size) in answers {
        if title(slot, 8).is_some_and(|b| qword(&b, 0) != size) {
            put(slot, size);
        }
    }
    // (RT2, step 1b) Host structures, at this place of the list: after the builder's own dispatches.
    if crate::hwrt::on()
        && let Some(bytes) = &elements
    {
        crate::hwrt::capture_batched(list as usize, bytes);
    }
}

type Plain = extern "system" fn(*mut c_void, usize, usize, usize, usize) -> isize;

/// `RehydrateRaytracingAccelerationStructureBatched2X(list, n, descs, sizes)`: an `HRESULT`, passed back.
extern "system" fn rehydrate(this: *mut c_void, list: usize, n: usize, descs: usize, sizes: usize) -> isize {
    add(C_REHYDRATE, 1);
    add(C_REHYDRATED, u64::from(n as u32));
    if crate::hwrt::on() {
        crate::hwrt::rehydrate(n, descs as u64);
    }
    let real = REAL[2].load(Relaxed);
    if real == 0 {
        return 0;
    }
    // SAFETY: the builder's method with the title's arguments.
    let real: Plain = unsafe { std::mem::transmute(real) };
    let result = real(this, list, n, descs, sizes);
    // (RT2, step 1b) Host structures of the statics, after the builder's own dispatches.
    if crate::hwrt::on() {
        crate::hwrt::capture_rehydrate(list, n, descs as u64, sizes as u64);
    }
    result
}

/// `CopyRaytracingAccelerationStructure(list, dest, source, mode)`.
extern "system" fn copy(this: *mut c_void, list: usize, dest: usize, source: usize, mode: usize) -> isize {
    add(C_COPIES, 1);
    if crate::hwrt::on() {
        crate::hwrt::copy(dest as u64, source as u64, mode as u32);
    }
    let real = REAL[3].load(Relaxed);
    if real == 0 {
        return 0;
    }
    // SAFETY: the builder's method with the title's arguments (it returns nothing; the register is not read).
    let real: Plain = unsafe { std::mem::transmute(real) };
    let result = real(this, list, dest, source, mode);
    if crate::hwrt::on() {
        crate::hwrt::capture_copy(list, dest as u64, source as u64, mode as u32);
    }
    result
}

thread_local! {
    /// Set by `memory::ready` for the builder dispatch being bound on this thread: it is the size stage of a slot that
    /// holds our answer, and is not recorded ([`take_skip`]).
    static SKIP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// (`memory::ready`) Whether the builder dispatch being bound is left out.
pub(crate) fn note_skip(skip: bool) {
    SKIP.with(|s| s.set(skip));
}

/// (`draw.rs`, a builder dispatch bound) Whether to leave it out; clears the note.
pub(crate) fn take_skip() -> bool {
    SKIP.with(|s| s.replace(false))
}

/// (`memory::ready`, a dispatch of the builder's one-thread size stage storing into `slot`) Whether its store is left
/// out: the slot holds our answer ([`answering`]).
pub(crate) fn skip_size_store(slot: u64) -> bool {
    if !answering() {
        return false;
    }
    let skip = answered().contains(&(slot & !7));
    if skip {
        add(C_SKIPPED, 1);
    }
    skip
}

/// (`memory.rs`, the BVH trace) Whether `slot` holds our answer (nothing counted).
pub(crate) fn holds_answer(slot: u64) -> bool {
    answering() && answered().contains(&(slot & !7))
}

/// (`memory.rs` report, every ten seconds) The line.
pub(crate) fn report(frames: f64) {
    crate::hwrt::report(frames);
    if !counting() && !answering() {
        return;
    }
    let c: Vec<f64> = COUNTS.iter().map(|x| x.swap(0, Relaxed) as f64 / frames).collect();
    tracing::info!(
        "structure builder calls per frame (VICTORY_BVH_CALLS={}, VICTORY_BVH_SIZE_ANSWER={}): {:.1} batched builds, {:.1} \
         bottom levels ({:.0} triangles), {:.1} top levels ({:.0} instances), {:.1} refits, {:.2} unread; {:.2} compacted \
         sizes asked, {:.2} answered, {:.2} not answered, {:.2} size stages left out; {:.1} prebuild asks; {:.2} \
         rehydrations ({:.1} structures), {:.2} copies",
        u8::from(counting()),
        u8::from(answering()),
        c[C_BATCHED],
        c[C_BOTTOM],
        c[C_TRIANGLES],
        c[C_TOP],
        c[C_INSTANCES],
        c[C_REFITS],
        c[C_UNREAD],
        c[C_SIZES_ASKED],
        c[C_ANSWERED],
        c[C_UNANSWERED],
        c[C_SKIPPED],
        c[C_PREBUILDS],
        c[C_REHYDRATE],
        c[C_REHYDRATED],
        c[C_COPIES]
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(dest: u64, top: bool, flags: u32, count: u32, descs: u64) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(dest.to_le_bytes());
        b.extend(u32::from(!top).to_le_bytes());
        b.extend(flags.to_le_bytes());
        b.extend(count.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(descs.to_le_bytes());
        b.extend([0u8; 16]);
        assert_eq!(b.len(), DESC_BYTES);
        b
    }

    fn triangles(index_format: u32, indices: u32, vertices: u32) -> Vec<u8> {
        let mut b = vec![0u8; GEOMETRY_BYTES];
        b[4..8].copy_from_slice(&1u32.to_le_bytes());
        b[16..20].copy_from_slice(&index_format.to_le_bytes());
        b[20..24].copy_from_slice(&6u32.to_le_bytes());
        b[24..28].copy_from_slice(&indices.to_le_bytes());
        b[28..32].copy_from_slice(&vertices.to_le_bytes());
        b
    }

    /// The inputs sit at byte 8 of a build desc; a shape follows counts and formats, not addresses; triangles are
    /// indices / 3, or vertices / 3 without an index buffer.
    #[test]
    fn a_shape_follows_counts_not_addresses() {
        let g1 = triangles(57, 300, 120);
        let g2 = triangles(57, 300, 120);
        let g3 = triangles(57, 303, 120);
        let g4 = triangles(0, 0, 90);
        let e1 = element(0xd_6000_0100, false, 0xa, 1, g1.as_ptr() as u64);
        let e2 = element(0xd_7000_0100, false, 0xa, 1, g2.as_ptr() as u64);
        let e3 = element(0xd_6000_0100, false, 0xa, 1, g3.as_ptr() as u64);
        let e4 = element(0xd_6000_0100, false, 0xa, 1, g4.as_ptr() as u64);
        let [i1, i2, i3, i4] = [&e1, &e2, &e3, &e4].map(|e| inputs(&e[8..8 + INPUTS_BYTES]).unwrap());
        assert!(!i1.top && i1.count == 1 && i1.flags == 0xa && !i1.pointers);
        let (s1, t1) = shape(&i1).unwrap();
        assert_eq!(shape(&i2).unwrap(), (s1, 100));
        assert_eq!(t1, 100);
        assert_ne!(shape(&i3).unwrap().0, s1);
        assert_eq!(shape(&i4).unwrap().1, 30);
        let top = element(0xd_8000_0000, true, 0, 7, 0x6_0000_0000);
        assert!(inputs(&top[8..8 + INPUTS_BYTES]).unwrap().top);
        assert!(inputs(&[2u8; INPUTS_BYTES]).is_none());
    }
}
