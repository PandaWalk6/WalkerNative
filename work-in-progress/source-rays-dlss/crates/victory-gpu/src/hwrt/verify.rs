//! (RT4, hardware ray tracing; `fault-sites\ray-tracing-work.md` H8) `VICTORY_HW_RT_TRACE_VERIFY=1` with
//! `VICTORY_HW_RT_TRACE`: the compare mode. The translator (`victory_shader`'s `lower::rayquery`) keeps a lifted
//! program's walks and traces each walk's ray on the card first (as lifted and in variants); at the walk's exit each
//! lane that took the walk compares the walk's hit with ours and the wave's sums go to a buffer of ours
//! (`victory_shader::emit::SLOT_RT_VERIFY`). After each dispatch of such a program the list copies the counters to a
//! read-back buffer of its own and clears them (as `host::walk` does); the copy is read at the list's reset (every
//! submission of it has run) and summed; the 10-s line names, per walk: rays compared, the walk's hits, ours, the
//! disagreements and what explains them. The picture stays the title's walk's.
//!
//! What it costs: nine ray queries per ray of a lifted walk, a few wave sums and sixteen atomics per wave at its exit,
//! two 8 KiB copies per dispatch. Not for timing.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

use victory_shader::emit::{RT_VERIFY_COUNTERS, RT_VERIFY_DWORDS, RT_VERIFY_SAMPLES, RT_VERIFY_SAMPLE_AT};

const BYTES: u64 = RT_VERIFY_DWORDS as u64 * 4;

/// `VICTORY_HW_RT_TRACE_VERIFY=1` (the translator reads the same switch).
pub(crate) fn on() -> bool {
    victory_shader::emit::verify_switch()
}

/// The buffer shaders count in, and the buffer of zeros that clears it.
struct Buffers {
    counts: ID3D12Resource,
    zeros: ID3D12Resource,
}

// SAFETY: free-threaded objects.
unsafe impl Send for Buffers {}
// SAFETY: as above.
unsafe impl Sync for Buffers {}

fn buffer(device: &ID3D12Device, heap: D3D12_HEAP_TYPE, uav: bool, state: D3D12_RESOURCE_STATES) -> Option<ID3D12Resource> {
    let props = D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: BYTES,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: if uav { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS } else { D3D12_RESOURCE_FLAG_NONE },
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation; committed buffers start zeroed.
    unsafe { device.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }.ok()?;
    made
}

fn buffers() -> Option<&'static Buffers> {
    static MADE: OnceLock<Option<Buffers>> = OnceLock::new();
    MADE.get_or_init(|| {
        let device = &crate::host::host()?.device;
        let made = Buffers {
            counts: buffer(device, D3D12_HEAP_TYPE_DEFAULT, true, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?,
            zeros: buffer(device, D3D12_HEAP_TYPE_DEFAULT, false, D3D12_RESOURCE_STATE_COMMON)?,
        };
        tracing::info!(
            "hardware ray trace compare mode on (VICTORY_HW_RT_TRACE_VERIFY=1): lifted walks run as the title's, our ray \
             queries beside them, the answers compared; the picture is the title's walk's; not for timing"
        );
        Some(made)
    })
    .as_ref()
}

/// Where the shaders count (its GPU address), for the root UAV.
pub(crate) fn address() -> Option<u64> {
    // SAFETY: a live buffer.
    buffers().map(|b| unsafe { b.counts.GetGPUVirtualAddress() })
}

/// Read-back buffers no list holds.
static SPARE: Mutex<Vec<ID3D12Resource>> = Mutex::new(Vec::new());

/// What a list copied, to read at its reset.
pub(crate) type Taken = Mutex<Vec<(ID3D12Resource, super::trace::BindInfo)>>;

/// A dispatch of a program in the compare mode was recorded into `list`: the counters go to a read-back buffer and
/// are cleared; what its bind gave its top levels (`trace::last_bind`, same thread) goes with them.
pub(crate) fn after(taken: &Taken, list: &ID3D12GraphicsCommandList) {
    let Some(b) = buffers() else { return };
    let back = SPARE.lock().unwrap_or_else(|e| e.into_inner()).pop().or_else(|| {
        let device = &crate::host::host()?.device;
        buffer(device, D3D12_HEAP_TYPE_READBACK, false, D3D12_RESOURCE_STATE_COPY_DEST)
    });
    let Some(back) = back else { return };
    let transition = |before, after| D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: borrowed for the call; no reference is taken.
                pResource: unsafe { std::mem::transmute_copy(&b.counts) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    };
    // SAFETY: an open list; our buffers, in the states named.
    unsafe {
        list.ResourceBarrier(&[transition(D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        list.CopyResource(&back, &b.counts);
        list.ResourceBarrier(&[transition(D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
        list.CopyResource(&b.counts, &b.zeros);
        list.ResourceBarrier(&[transition(D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
    }
    taken.lock().unwrap_or_else(|e| e.into_inner()).push((back, super::trace::last_bind()));
}

/// Per walk (program `p`, walk `l`: `p * 4 + l`) since the last line: the counters of dispatches whose top level for
/// the walk was complete (no instance with the walk's mask bit left out) and of the others; dispatches each, and by
/// the top level's age in frames (0, 1, 2 or more).
#[derive(Clone, Default)]
struct Walk {
    complete: [u64; RT_VERIFY_COUNTERS as usize],
    incomplete: [u64; RT_VERIFY_COUNTERS as usize],
    dispatches: [u64; 2],
    excluded: u64,
    age: [u64; 3],
}

/// The sums since the last line, and dispatches read.
static SUMS: Mutex<Option<(Vec<Walk>, u64)>> = Mutex::new(None);

/// Every submission of the list has run: what it copied is read.
pub(crate) fn reset(taken: &Taken) {
    let list = std::mem::take(&mut *taken.lock().unwrap_or_else(|e| e.into_inner()));
    if list.is_empty() {
        return;
    }
    let layout = victory_shader::emit::verify_layout();
    for (back, bind) in list {
        let mut data = std::ptr::null_mut();
        // SAFETY: a read-back buffer the finished list copied into.
        if unsafe { back.Map(0, None, Some(&mut data)) }.is_ok() {
            // SAFETY: the mapping holds RT_VERIFY_DWORDS dwords.
            let counts = unsafe { std::slice::from_raw_parts(data.cast::<u32>(), RT_VERIFY_DWORDS as usize) };
            let mut sums = SUMS.lock().unwrap_or_else(|e| e.into_inner());
            let s = sums.get_or_insert_with(|| (vec![Walk::default(); (RT_VERIFY_SAMPLE_AT / RT_VERIFY_COUNTERS) as usize], 0));
            s.1 += 1;
            for (p, (_, loops)) in layout.iter().enumerate() {
                for (l, &(_, mask, _, k)) in loops.iter().enumerate() {
                    let at = p * 4 + l;
                    let base = at * RT_VERIFY_COUNTERS as usize;
                    let c = &counts[base..base + RT_VERIFY_COUNTERS as usize];
                    if c[C_RAYS] == 0 {
                        continue;
                    }
                    let w = &mut s.0[at];
                    let k = k.min(3);
                    let left_out = bind.excluded[k][if mask == 0x80 { 0 } else { 1 }];
                    let i = usize::from(left_out > 0);
                    let sums = if i == 0 { &mut w.complete } else { &mut w.incomplete };
                    for (a, &x) in sums.iter_mut().zip(c) {
                        *a += u64::from(x);
                    }
                    w.dispatches[i] += 1;
                    w.excluded += u64::from(left_out);
                    w.age[(bind.age[k] as usize).min(2)] += 1;
                }
            }
            drop(sums);
            samples(counts, &bind, &layout);
            let empty = D3D12_RANGE { Begin: 0, End: 0 };
            // SAFETY: mapped above; nothing written.
            unsafe { back.Unmap(0, Some(&empty)) };
        }
        SPARE.lock().unwrap_or_else(|e| e.into_inner()).push(back);
    }
}

/// (round 2b) One kind of disagreement as the samples saw it: how many, and one example's details.
#[derive(Default)]
struct Seen {
    n: u64,
    example: String,
    tmin: f32,
    tmax: f32,
}

/// (round 2b) Samples by (kind, bottom level, geometry), since the last line; and samples taken, kept.
static SAMPLES: Mutex<Option<(HashMap<(u32, u64, u32), Seen>, u64, u64)>> = Mutex::new(None);

/// (round 2b) The samples of one dispatch: an extra blocker named by the host instance (the title's desc as the top
/// level was built: its bottom level, mask, flags, transform's translation) and geometry (where its triangles came
/// from); a missed one by the walk's hit value only.
fn samples(counts: &[u32], bind: &super::trace::BindInfo, layout: &[(&'static str, Vec<(&'static str, u32, u8, usize)>)]) {
    let taken = counts[RT_VERIFY_SAMPLE_AT as usize];
    if taken == 0 {
        return;
    }
    let mut all = SAMPLES.lock().unwrap_or_else(|e| e.into_inner());
    let (map, n_taken, n_kept) = all.get_or_insert_with(|| (HashMap::new(), 0, 0));
    *n_taken += u64::from(taken);
    for i in 0..taken.min(RT_VERIFY_SAMPLES) as usize {
        let at = (RT_VERIFY_SAMPLE_AT + 8) as usize + i * 8;
        let d = &counts[at..at + 8];
        if d[0] & 0x8000_0000 == 0 {
            continue;
        }
        *n_kept += 1;
        let (kind, l, p) = (d[0] & 0xF, (d[0] >> 4 & 0xF) as usize, (d[0] >> 8 & 0xFF) as usize);
        let k = layout.get(p).and_then(|(_, loops)| loops.get(l)).map_or(0, |w| w.3).min(3);
        let t = f32::from_bits(d[4]);
        // (round 2e) A missed lane names what our "anything" trace (mask 0xff, no culling, ends widened) hit, if it
        // hit (else all ones), the walk's hit value beside it.
        let instance = if kind == 1 { d[1] } else { d[5] };
        if kind != 1 && instance == u32::MAX {
            let e = map.entry((kind, 0, 0)).or_default();
            e.n += 1;
            if e.example.is_empty() {
                e.example = format!("walk {l}, the walk's hit value {:#x}, nothing hit even by the anything trace", d[1]);
            }
            continue;
        }
        let front = d[2] >> 31;
        let instance = instance as usize;
        let snap = bind.tops[k].as_ref();
        let desc = snap.and_then(|s| s.descs.get(instance * 64..instance * 64 + 64));
        let (guest, text) = match desc {
            Some(x) => {
                let w = |o: usize| u32::from_le_bytes(x[o..o + 4].try_into().unwrap_or([0; 4]));
                let f = |o: usize| f32::from_bits(w(o));
                let guest = u64::from(w(56)) | u64::from(w(60)) << 32;
                let status = snap.and_then(|s| s.status.get(instance)).copied().unwrap_or(9);
                (
                    guest,
                    format!(
                        "instance {instance} (id {:#x}, mask {:#x}, flags {:#x}, status {status}, at {:.1},{:.1},{:.1}, x-axis {:.2},{:.2},{:.2})",
                        w(48) & 0xFF_FFFF,
                        x[51],
                        x[55],
                        f(12),
                        f(28),
                        f(44),
                        f(0),
                        f(16),
                        f(32)
                    ),
                )
            }
            None => (0, format!("instance {instance} (not in the top level's snapshot)")),
        };
        let geo = d[2] & 0x7FFF_FFFF;
        let e = map.entry((kind, guest, geo)).or_default();
        if e.n == 0 {
            let blas = match super::structures::bottom_info(guest) {
                Some((geos, copied, rehydrated, age)) => {
                    let g = geos.get(geo as usize).copied().unwrap_or(u32::MAX);
                    format!(
                        "geometry {geo} of {} (vertices {}, indices {}, transform {}, opaque {}, flipped {}, {} vertices),                          primitive {}, copy {copied}, rehydrated {rehydrated}, built {age} frames ago",
                        geos.len(),
                        ["card", "quantised cached", "quantised now", "CPU floats", "inactive", "?", "?", "?"][(g & 7) as usize],
                        ["none", "meshlet", "R16", "R32", "other", "?", "?", "?"][(g >> 3 & 7) as usize],
                        g >> 6 & 1,
                        g >> 7 & 1,
                        g >> 8 & 1,
                        g >> 12 & 0x7_FFFF,
                        d[3]
                    )
                }
                None => format!("geometry {geo}, primitive {}, bottom level not in the book now", d[3]),
            };
            e.example = format!(
                "{}bottom level {guest:#x} {blas}; {text}; front face {front}",
                if kind == 1 { String::new() } else { format!("walk's hit value {:#x}; ours by the anything trace: ", d[1]) }
            );
            e.tmin = t;
            e.tmax = t;
        }
        e.n += 1;
        e.tmin = e.tmin.min(t);
        e.tmax = e.tmax.max(t);
    }
}

/// (round 2b) The samples' line.
fn sample_line(frames: f64) {
    let Some((map, taken, kept)) = SAMPLES.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let mut rows: Vec<_> = map.into_iter().collect();
    rows.sort_by(|a, b| b.1.n.cmp(&a.1.n));
    let extra: u64 = rows.iter().filter(|r| r.0.0 == 1).map(|r| r.1.n).sum();
    let missed: u64 = rows.iter().filter(|r| r.0.0 != 1).map(|r| r.1.n).sum();
    let distinct = rows.iter().filter(|r| r.0.0 == 1).map(|r| r.0.1).collect::<HashSet<_>>().len();
    let top: Vec<String> = rows
        .iter()
        .take(8)
        .map(|((kind, _, _), s)| {
            format!("[{} x{:.1}/frame, t {:.2}-{:.2}: {}]", if *kind == 1 { "EXTRA" } else { "MISSED" }, s.n as f64 / frames, s.tmin, s.tmax, s.example)
        })
        .collect();
    tracing::info!(
        "hardware ray trace compare samples (round 2b): taken {:.1} a frame, kept {:.1}: extra {:.1} on {} bottom \
         levels, missed {:.1}; the most: {}",
        taken as f64 / frames,
        kept as f64 / frames,
        extra as f64 / frames,
        distinct,
        missed as f64 / frames,
        top.join(" ")
    );
}

/// The counters' order (`lower::rayquery::lift_verify_count`, round 2). True misses: rays - the first three.
const C_RAYS: usize = 0;
const C_BOTH: usize = 1;
const C_MISSED: usize = 2;
const C_EXTRA: usize = 3;
const C_AGREE_CULL1: usize = 4;
const C_AGREE_CULL2: usize = 5;
const C_AGREE_MASK_OTHER: usize = 6;
const C_AGREE_MASK_ALL: usize = 7;
const C_AGREE_OPAQUE_ONLY: usize = 8;
const C_MISSED_MASK_ALL: usize = 9;
const C_MISSED_ANY: usize = 10;
const C_MISSED_WIDE: usize = 11;
const C_EXTRA_NON_OPAQUE: usize = 12;
const C_EXTRA_NEAR_START: usize = 13;
const C_EXTRA_NEAR_END: usize = 14;
const C_MISSED_CULL: usize = 15;

fn cull_name(c: u8) -> &'static str {
    match c {
        0 => "none",
        1 => "back",
        _ => "?",
    }
}

/// One bucket of a walk as text.
fn bucket(c: &[u64], f: f64, alt: (&str, &str), other: u32) -> String {
    let rays = c[C_RAYS] as f64;
    let pct = |x: u64| 100.0 * x as f64 / rays.max(1.0);
    let title_hits = c[C_BOTH] + c[C_MISSED];
    let ours = c[C_BOTH] + c[C_EXTRA];
    let true_misses = c[C_RAYS].saturating_sub(c[C_BOTH] + c[C_MISSED] + c[C_EXTRA]);
    format!(
        "rays {:.0}: true hits {:.1}, true misses {:.1}, MISSED {:.2} ({:.4} %), EXTRA {:.2} ({:.4} %), agree {:.4} % \
         (title hits {:.3} %, recall {:.4} %, precision {:.4} %); missed with mask 0xff {:.2}, anything {:.2}, ends \
         widened {:.2}, other culling {:.2}; extra not opaque {:.2}, near tmin {:.2}, near tmax {:.2}; agree if culling \
         {} {:.4} %, {} {:.4} %, mask {other:#x} {:.4} %, mask 0xff {:.4} %, non-opaque culled {:.4} %",
        rays / f,
        c[C_BOTH] as f64 / f,
        true_misses as f64 / f,
        c[C_MISSED] as f64 / f,
        pct(c[C_MISSED]),
        c[C_EXTRA] as f64 / f,
        pct(c[C_EXTRA]),
        100.0 - pct(c[C_MISSED] + c[C_EXTRA]),
        pct(title_hits),
        if title_hits > 0 { 100.0 * c[C_BOTH] as f64 / title_hits as f64 } else { 100.0 },
        if ours > 0 { 100.0 * c[C_BOTH] as f64 / ours as f64 } else { 100.0 },
        c[C_MISSED_MASK_ALL] as f64 / f,
        c[C_MISSED_ANY] as f64 / f,
        c[C_MISSED_WIDE] as f64 / f,
        c[C_MISSED_CULL] as f64 / f,
        c[C_EXTRA_NON_OPAQUE] as f64 / f,
        c[C_EXTRA_NEAR_START] as f64 / f,
        c[C_EXTRA_NEAR_END] as f64 / f,
        alt.0,
        pct(c[C_AGREE_CULL1]),
        alt.1,
        pct(c[C_AGREE_CULL2]),
        pct(c[C_AGREE_MASK_OTHER]),
        pct(c[C_AGREE_MASK_ALL]),
        pct(c[C_AGREE_OPAQUE_ONLY]),
    )
}

/// (`hwrt::trace::report`, every ten seconds) The line, per walk with rays.
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    let Some((sums, dispatches)) = SUMS.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        tracing::info!("hardware ray trace compare per frame (VICTORY_HW_RT_TRACE_VERIFY): no dispatch read");
        return;
    };
    let f = frames.max(1.0);
    let layout = victory_shader::emit::verify_layout();
    let mut parts = Vec::new();
    for (p, (name, loops)) in layout.iter().enumerate() {
        for (l, &(label, mask, cull, k)) in loops.iter().enumerate() {
            let w = &sums[p * 4 + l];
            if w.complete[C_RAYS] + w.incomplete[C_RAYS] == 0 {
                continue;
            }
            let alt = if cull == 0 { ("back", "front") } else { ("none", "front") };
            let other = if mask == 0x80 { 0x40 } else { 0x80 };
            let mut all = w.complete;
            for (a, b) in all.iter_mut().zip(&w.incomplete) {
                *a += b;
            }
            let mut text = format!(
                "{} walk {label} (mask {mask:#x}, culling {}, top level {k}): dispatches {:.2} (top level complete {:.2}, \
                 instances with the walk's bit left out {:.2} a dispatch elsewhere; top level age 0/1/2+ frames {:.2}/{:.2}/{:.2}); ALL {}",
                name.split(' ').next().unwrap_or(name),
                cull_name(cull),
                (w.dispatches[0] + w.dispatches[1]) as f64 / f,
                w.dispatches[0] as f64 / f,
                w.excluded as f64 / w.dispatches[1].max(1) as f64,
                w.age[0] as f64 / f,
                w.age[1] as f64 / f,
                w.age[2] as f64 / f,
                bucket(&all, f, alt, other),
            );
            if w.incomplete[C_RAYS] > 0 && w.complete[C_RAYS] > 0 {
                text += &format!(
                    "; COMPLETE top level {}; INCOMPLETE {}",
                    bucket(&w.complete, f, alt, other),
                    bucket(&w.incomplete, f, alt, other)
                );
            }
            parts.push(text);
        }
    }
    tracing::info!(
        "hardware ray trace compare per frame (VICTORY_HW_RT_TRACE_VERIFY, round 2): {:.2} dispatches read; {}",
        dispatches as f64 / f,
        if parts.is_empty() { "no ray compared".to_owned() } else { parts.join("; ") }
    );
    sample_line(f);
}
