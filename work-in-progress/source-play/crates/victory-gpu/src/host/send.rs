//! What goes up to copies in the card's memory goes up as it was when its
//! submission was prepared (`VICTORY_SEND_OWN`, on by default; `0`: as
//! before).
//!
//! The sends were copies out of the copies' CPU sides, which the card makes
//! when it comes to the submission. By then later submissions are prepared
//! (two frames of them with `VICTORY_RELAY`), and their refreshes have
//! written the same CPU sides: the earlier submission's shaders then read a
//! later one's bytes. For what the title's CPU writes that is as on the
//! console (it does not write what the card still reads). But the title's
//! own buffer copies are commands in its lists, and those are done by us
//! when a submission is prepared: "a value to a buffer, a draw that reads
//! it" in one submission and the same with another value in the next is
//! ordinary, and both draws read the second value.
//!
//! So each submission's bytes are taken out of the CPU sides into memory of
//! the submission's own when they are taken from the dirty lists, and the
//! card copies them from there. Runs of a few words, which a refresh that
//! sends only what changed makes many of, go as pairs of offset and value,
//! stored by one dispatch per copy; the others as a copy each.

use super::*;
use crate::shadow::Shadow;

pub(super) fn own() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_SEND_OWN").is_none_or(|v| v != "0"))
}

/// Runs up to this many bytes go as pairs.
const SHORT: usize = 256;

/// Whether a run of `len` bytes at offset `at` of a copy goes as pairs.
fn short(at: usize, len: usize) -> bool {
    len <= SHORT && at % 4 == 0 && len % 4 == 0
}

/// Whether a run of `len` bytes at offset `at` of a copy in the card's memory
/// is no copy command of its own, but pairs of one dispatch.
pub(crate) fn goes_as_words(at: usize, len: usize) -> bool {
    own() && short(at, len)
}

/// Whether the title's bytes that go in under flights' writes
/// (`Shadow::merge_under_writes`) go in by whole words
/// (`VICTORY_UNDER_WORDS=0`: by the bytes that changed, as before).
///
/// By bytes nearly every run (a float's three low bytes) was a copy command
/// of its own, and a submission with more than 4,096 of them stood until the
/// flights had landed: 4 to 14 ms of a steady frame (session play-1125-0203:
/// "more changed runs than a submission sends up"), for some 20 KB. Whole
/// words are pairs of one dispatch, and are not counted.
///
/// A word is taken to be the title's or the shaders', not shared: where the
/// title changed a byte of a word of which a flight's shader writes another
/// byte, that byte is as it was before the flight. The landing rests on the
/// same ([`crate::shadow::exact_back`]).
pub(crate) fn words_under() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| own() && std::env::var_os("VICTORY_UNDER_WORDS").is_none_or(|v| v != "0"))
}

const SCATTER: &str = r#"
#define RS "RootConstants(num32BitConstants=2, b0), SRV(t0), UAV(u0)"
cbuffer Part : register(b0) { uint at; uint count; };
ByteAddressBuffer pairs : register(t0);
RWByteAddressBuffer card : register(u0);
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= count) return;
    uint2 p = pairs.Load2(at + id.x * 8u);
    card.Store(p.x, p.y);
}
"#;

const SCATTER_BLOCKS: &str = r#"
#define RS "RootConstants(num32BitConstants=2, b0), SRV(t0), UAV(u0)"
cbuffer Part : register(b0) { uint at; uint count; };
ByteAddressBuffer uploadBytes : register(t0);
RWByteAddressBuffer card : register(u0);
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint3 group : SV_GroupID, uint lane : SV_GroupIndex) {
    if (group.x >= count) return;
    uint4 block = uploadBytes.Load4(at + group.x * 16u);
    uint vectors = block.z & ~15u;
    for (uint n = lane * 16u; n < vectors; n += 64u * 16u)
        card.Store4(block.y + n, uploadBytes.Load4(block.x + n));
    uint tail = vectors + lane * 4u;
    if (tail < block.z)
        card.Store(block.y + tail, uploadBytes.Load(block.x + tail));
}
"#;

struct Pass {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

fn pass(host: &Host) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| make_pass(host, SCATTER, "victory: changed words sent to the card")).as_ref()
}

fn block_pass(host: &Host) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| make_pass(host, SCATTER_BLOCKS, "victory: buffer ranges sent to the card")).as_ref()
}

fn make_pass(host: &Host, source: &str, label: &str) -> Option<Pass> {
    let code = compile(source, windows::core::s!("main"), windows::core::s!("cs_5_1")).ok()?;
    // SAFETY: the code lives through the calls and contains the root signature.
    unsafe {
        let root: ID3D12RootSignature = host.device.CreateRootSignature(0, &code).ok()?;
        let pso: ID3D12PipelineState = host
            .device
            .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            })
            .ok()?;
        name(&pso, || label.into());
        Some(Pass { root, pso })
    }
}

/// Memory a submission's sends come from, mapped.
pub(super) struct Memory {
    buffer: ID3D12Resource,
    data: usize,
    size: u64,
    /// (Fox F) When it was last given back ([`now_ms`], ms).
    given: u64,
}

/// (Fox F, memory audit item 2) Send memory alive and its bytes (spare or
/// held by a submission).
static ALIVE: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

impl Drop for Memory {
    fn drop(&mut self) {
        ALIVE[0].fetch_sub(1, Ordering::Relaxed);
        ALIVE[1].fetch_sub(self.size, Ordering::Relaxed);
    }
}

/// (Fox F) For the holders line: send buffers alive and their bytes, of them
/// spare and their bytes, the spare's oldest idle time (ms), and the most
/// kept spare ([`kept`]).
#[cfg(feature = "diagnostics")]
pub(crate) fn meter() -> [u64; 6] {
    let spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
    let now = now_ms();
    let oldest = spare.iter().map(|m| now.saturating_sub(m.given)).max().unwrap_or(0);
    [
        ALIVE[0].load(Ordering::Relaxed),
        ALIVE[1].load(Ordering::Relaxed),
        spare.len() as u64,
        spare.iter().map(|m| m.size).sum(),
        oldest,
        kept(),
    ]
}

// SAFETY: a D3D12 object (free-threaded) and its mapping, with one owner.
unsafe impl Send for Memory {}

/// What submissions that have run gave back.
static SPARE: Mutex<Vec<Memory>> = Mutex::new(Vec::new());

/// At most this much is kept (of the card's memory, with [`on_card`]).
///
/// (Fox F, memory audit item 2) `VICTORY_SEND_SPARE_MB=<n>`: at most n MiB
/// kept (unset: 768 MiB, 256 with [`on_card`], as cool_fox; sized for a big
/// PC). A/B candidate on a 32 GB PC: 128 (a submission sends 73-93 MB a frame
/// at most, run card-3: what is kept covers one; a bigger send makes its
/// buffer anew, an upload buffer of 8-128 MiB).
fn kept() -> u64 {
    static MOST: OnceLock<Option<u64>> = OnceLock::new();
    let most = *MOST.get_or_init(|| {
        let mb = std::env::var("VICTORY_SEND_SPARE_MB").ok().and_then(|v| v.trim().parse::<u64>().ok());
        if let Some(mb) = mb {
            tracing::info!(mb, "send buffers: at most {mb} MiB kept spare (VICTORY_SEND_SPARE_MB)");
        }
        mb.map(|mb| mb << 20)
    });
    most.unwrap_or(if on_card() { 256 << 20 } else { 768 << 20 })
}

/// Whether the memory lies in the card's memory, written by the CPU through
/// the bus (`VICTORY_SEND_BAR=1`): the copies on the card's drawing queue, which
/// nothing overlaps, then cross no bus. In a captured frame they took 5.4 ms of
/// the card's 30 (342 copies), and take 0.4 this way; but filling it takes the
/// submitting thread 8-9 ms a frame instead of 3 (73-93 MB, run card-3 against
/// card-1), so it is a loss while the card waits for that thread: off by
/// default.
fn on_card() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_SEND_BAR").is_some_and(|v| v == "1"))
}

fn memory(host: &Host, size: u64) -> Option<Memory> {
    {
        let mut spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
        let fit = spare.iter().enumerate().filter(|(_, m)| m.size >= size).min_by_key(|(_, m)| m.size).map(|(i, _)| i);
        if let Some(i) = fit {
            return Some(spare.swap_remove(i));
        }
    }
    // By doubles, so that the next of about this size finds it: what
    // submissions send differs from frame to frame.
    let size = size.max(8 << 20).next_power_of_two();
    let mapped = if on_card() { host.mapped_card_buffer(size, false) } else { None };
    let (buffer, data) = match mapped {
        Some(made) => made,
        None => host.upload_buffer(size)?,
    };
    name(&buffer, || "bytes a submission sends up".into());
    ALIVE[0].fetch_add(1, Ordering::Relaxed);
    ALIVE[1].fetch_add(size, Ordering::Relaxed);
    Some(Memory {
        buffer,
        data: data as usize,
        size,
        given: 0,
    })
}

/// The submission has run.
pub(super) fn give_back(mut memory: Memory) {
    memory.given = now_ms();
    let mut spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
    spare.push(memory);
    spare.sort_by_key(|m| std::cmp::Reverse(m.size));
    while spare.iter().map(|m| m.size).sum::<u64>() > kept() {
        spare.remove(0);
    }
}

/// Since the last frame-rate line: bytes copied, runs copied, words stored,
/// microseconds of taking them out of the CPU sides, then runs and bytes
/// moved by the block shader.
pub(super) static STATS: [std::sync::atomic::AtomicU64; 6] = [const { std::sync::atomic::AtomicU64::new(0) }; 6];

struct Run {
    destination: usize,
    source: u64,
    len: usize,
    shader: bool,
}

const BLOCK_BYTES: usize = 4 << 10;
const MAX_BLOCK_RUN: usize = 16 << 10;

fn block_rows(runs: &[Run]) -> impl Iterator<Item = [u32; 4]> + '_ {
    runs.iter().filter(|r| r.shader).flat_map(|r| {
        (0..r.len).step_by(BLOCK_BYTES).map(|offset| {
            [
                (r.source + offset as u64) as u32,
                (r.destination + offset) as u32,
                (r.len - offset).min(BLOCK_BYTES) as u32,
                0,
            ]
        })
    })
}

fn blocks_enabled() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_SEND_BLOCKS") {
        return on;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_SEND_BLOCKS"))
}

/// Upload-buffer positions and counts for one destination buffer.
struct Copy {
    runs: Vec<Run>,
    pairs: (u64, u32),
    blocks: (u64, u32),
}

/// Where a submission's bytes are taken to.
pub(super) struct Own {
    memory: Memory,
    copies: Vec<Copy>,
}

/// Runs whose pairs are one piece of work.
const RUNS_AT_A_TIME: usize = 4096;

type ByteMove = (usize, usize, usize);
type WordWork<'a> = (usize, &'a [(usize, usize)], usize);

fn parallel_pack() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_SEND_PACK_PARALLEL") {
        return on;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_SEND_PACK_PARALLEL").is_some_and(|value| value == "1"))
}

fn pack_words((from, ranges, to): WordWork<'_>) {
    let mut to = to as *mut [u32; 2];
    for &(a, b) in ranges.iter().filter(|&&(a, b)| short(a, b - a)) {
        for offset in (a..b).step_by(4) {
            // SAFETY: each job reads the live CPU side and owns exactly the
            // pairs reserved for its short runs in the submission's upload.
            unsafe {
                let word = ((from + offset) as *const u32).read_unaligned();
                to.write([offset as u32, word]);
                to = to.add(1);
            }
        }
    }
}

/// Materialize byte runs and word pairs in one worker wave. Byte jobs are
/// grouped by byte count so one large contiguous run can use several workers.
fn pack_parallel(moves: &[(usize, usize, usize)], words: &[WordWork<'_>]) {
    const JOB_BYTES: usize = 512 << 10;
    let mut jobs: Vec<Vec<ByteMove>> = Vec::new();
    let mut remaining = 0;
    for &(mut from, mut to, mut len) in moves {
        while len != 0 {
            if remaining == 0 {
                jobs.push(Vec::new());
                remaining = JOB_BYTES;
            }
            let bytes = remaining.min(len);
            jobs.last_mut().unwrap().push((from, to, bytes));
            from += bytes;
            to += bytes;
            len -= bytes;
            remaining -= bytes;
        }
    }
    crate::land::each_under(words.len() + jobs.len(), &|i| {
        if let Some(&work) = words.get(i) {
            pack_words(work);
        } else {
            for &(from, to, bytes) in &jobs[i - words.len()] {
                // SAFETY: the layout allocated disjoint upload ranges for
                // byte copies and word pairs, and sources live through the wave.
                unsafe { std::ptr::copy_nonoverlapping(from as *const u8, to as *mut u8, bytes) };
            }
        }
    });
}

/// Takes what `dirty` sends up out of the CPU sides.
pub(super) fn take(host: &Host, dirty: &[(std::sync::Arc<Shadow>, Vec<(usize, usize)>)]) -> Option<Own> {
    let began = std::time::Instant::now();
    pass(host)?;
    // Runs of whole words of the copy: only those are pairs. (A byte beside
    // them in a word may be the card's.)
    let short = |&(a, b): &(usize, usize)| short(a, b - a);
    let use_blocks = blocks_enabled() && block_pass(host).is_some();
    let mut at = 0u64;
    let mut copies = Vec::with_capacity(dirty.len());
    for (shadow, ranges) in dirty {
        let mut runs = Vec::new();
        let shared = shadow.shared_card();
        let mut blocks = 0usize;
        // Use just the copy state while uploading into either view of the
        // shared resource. It has one state even when both views are dirty.
        for &(a, b) in ranges.iter().filter(|r| shared || !short(r)) {
            let len = b - a;
            let shader = use_blocks
                && !shared
                && len <= MAX_BLOCK_RUN
                && a % 4 == 0
                && b % 4 == 0
                && b <= u32::MAX as usize
                && at + len as u64 <= u64::from(u32::MAX);
            if shader {
                blocks += len.div_ceil(BLOCK_BYTES);
            }
            runs.push(Run { destination: a, source: at, len, shader });
            at += (len as u64).next_multiple_of(16);
        }
        let words: usize = if shared { 0 } else { ranges.iter().filter(|r| short(r)).map(|r| (r.1 - r.0) / 4).sum() };
        let pairs = (at, words as u32);
        at += (words as u64 * 8).next_multiple_of(16);
        if blocks != 0 && at + blocks as u64 * 16 > u64::from(u32::MAX) {
            // The raw buffer shader addresses bytes with 32-bit offsets.
            for run in &mut runs {
                run.shader = false;
            }
            blocks = 0;
        }
        copies.push(Copy { runs, pairs, blocks: (at, blocks as u32) });
        at += blocks as u64 * 16;
    }
    if at == 0 {
        return None;
    }
    let memory = memory(host, at)?;
    let mut moves: Vec<ByteMove> = Vec::new();
    let mut work: Vec<WordWork<'_>> = Vec::new();
    let (mut shader_runs, mut shader_bytes) = (0u64, 0u64);
    for ((shadow, ranges), copy) in dirty.iter().zip(&copies) {
        let from = shadow.card_data() as usize;
        moves.extend(copy.runs.iter().map(|r| (from + r.destination, memory.data + r.source as usize, r.len)));
        if copy.blocks.1 > 0 {
            for run in copy.runs.iter().filter(|r| r.shader) {
                shader_runs += 1;
                shader_bytes += run.len as u64;
            }
            let to = (memory.data + copy.blocks.0 as usize) as *mut [u32; 4];
            for (i, row) in block_rows(&copy.runs).enumerate() {
                // SAFETY: this copy reserved a row for every piece. The
                // table is 16-byte aligned and disjoint from the uploaded data.
                unsafe { to.add(i).write(row) };
            }
        }
        if copy.pairs.1 == 0 {
            continue;
        }
        // (80,000 runs of some words a frame: in pieces of work.)
        let mut to = memory.data + copy.pairs.0 as usize;
        for ranges in ranges.chunks(RUNS_AT_A_TIME) {
            let words: usize = ranges.iter().filter(|r| short(r)).map(|r| (r.1 - r.0) / 4).sum();
            if words > 0 {
                work.push((from, ranges, to));
                to += words * 8;
            }
        }
    }
    let bytes: u64 = moves.iter().map(|m| m.2 as u64).sum();
    STATS[0].fetch_add(bytes, Ordering::Relaxed);
    STATS[1].fetch_add(moves.len() as u64, Ordering::Relaxed);
    STATS[2].fetch_add(copies.iter().map(|c| u64::from(c.pairs.1)).sum(), Ordering::Relaxed);
    if parallel_pack() && bytes >= 1 << 20 {
        for &(from, _, len) in &moves {
            crate::chunks::refreshed(from, from + len);
        }
        pack_parallel(&moves, &work);
    } else {
        crate::land::each_under(work.len(), &|i| pack_words(work[i]));
        crate::shadow::copy_all(moves);
    }
    STATS[3].fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
    if shader_runs != 0 {
        STATS[4].fetch_add(shader_runs, Ordering::Relaxed);
        STATS[5].fetch_add(shader_bytes, Ordering::Relaxed);
    }
    Some(Own { memory, copies })
}

impl Own {
    /// Records the sends into `list`; the copies that `looked` says are in
    /// `COPY_DEST`, the others in the common state. Those with a "before" are
    /// left readable by compute shaders.
    ///
    /// # Safety
    /// An open list of ours, whose compute state is set anew behind this.
    pub(super) unsafe fn record(
        &self,
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        dirty: &[(std::sync::Arc<Shadow>, Vec<(usize, usize)>)],
        looked: impl Fn(&Shadow) -> bool,
    ) {
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let dest = D3D12_RESOURCE_STATE_COPY_DEST;
        let (mut first, mut last) = (Vec::new(), Vec::new());
        let mut transitioned_shared = Vec::new();
        let mut uploaded_shared = Vec::new();
        for ((shadow, _), copy) in dirty.iter().zip(&self.copies) {
            use windows::core::Interface;
            let shared = shadow.shared_card().then(|| shadow.buffer.as_raw());
            if let Some(raw) = shared && !copy.runs.is_empty() {
                if uploaded_shared.contains(&raw) {
                    // Distinct virtual ranges can refer to the same physical
                    // tile. Order the two uploads before writing through it again.
                    unsafe { super::place::wait_for_all(host, list) };
                } else {
                    uploaded_shared.push(raw);
                }
            }
            let mut copied = false;
            for r in copy.runs.iter().filter(|r| !r.shader) {
                // SAFETY: the caller's; live buffers, ranges inside them.
                unsafe {
                    list.CopyBufferRegion(
                        &shadow.buffer,
                        shadow.card_offset(r.destination as u64),
                        &self.memory.buffer,
                        r.source,
                        r.len as u64,
                    )
                };
                copied = true;
            }
            let mut state = (looked(shadow) || copied).then_some(dest);
            if let Some(raw) = shared {
                if state.is_some() && !transitioned_shared.contains(&raw) {
                    last.push(transition(&shadow.buffer, dest, read));
                    transitioned_shared.push(raw);
                }
                continue;
            }
            let dispatched = copy.pairs.1 > 0 || copy.blocks.1 > 0;
            if dispatched {
                if let Some(was) = state {
                    first.push(transition(&shadow.buffer, was, write));
                }
                state = Some(write);
            }
            let hashed = shadow.card_sides().is_some_and(|(_, before, _)| before.is_some());
            if let Some(was) = state
                && hashed
                && (copied || dispatched)
            {
                last.push(transition(&shadow.buffer, was, read));
            }
        }
        // SAFETY: the caller's; live objects.
        unsafe {
            if !first.is_empty() {
                list.ResourceBarrier(&first);
            }
            if let Some(pass) = pass(host)
                && self.copies.iter().any(|c| c.pairs.1 > 0)
            {
                list.SetComputeRootSignature(&pass.root);
                list.SetPipelineState(&pass.pso);
                list.SetComputeRootShaderResourceView(1, self.memory.buffer.GetGPUVirtualAddress());
                for ((shadow, _), copy) in dirty.iter().zip(&self.copies).filter(|(_, c)| c.pairs.1 > 0) {
                    list.SetComputeRootUnorderedAccessView(2, shadow.gpu(shadow.span().0));
                    const MOST: u32 = 64 * D3D12_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION;
                    let (at, words) = copy.pairs;
                    let mut done = 0;
                    while done < words {
                        let n = (words - done).min(MOST);
                        let constants = [at as u32 + done * 8, n];
                        list.SetComputeRoot32BitConstants(0, 2, constants.as_ptr().cast(), 0);
                        list.Dispatch(n.div_ceil(64), 1, 1);
                        done += n;
                    }
                }
            }
            if self.copies.iter().any(|c| c.blocks.1 > 0) {
                let pass = block_pass(host).expect("block uploads were planned with this pipeline");
                list.SetComputeRootSignature(&pass.root);
                list.SetPipelineState(&pass.pso);
                list.SetComputeRootShaderResourceView(1, self.memory.buffer.GetGPUVirtualAddress());
                for ((shadow, _), copy) in dirty.iter().zip(&self.copies).filter(|(_, c)| c.blocks.1 > 0) {
                    list.SetComputeRootUnorderedAccessView(2, shadow.gpu(shadow.span().0));
                    dispatch_blocks(list, copy.blocks);
                }
                static FIRST: OnceLock<()> = OnceLock::new();
                FIRST.get_or_init(|| tracing::info!("uploading buffer ranges with a compute scatter (VICTORY_SEND_BLOCKS)"));
            }
            if !last.is_empty() {
                list.ResourceBarrier(&last);
            }
        }
    }

    /// (Engineer R, `crate::host::pull`) The state `record` leaves the card side of `dirty[i]` in (`None`: common).
    pub(super) fn end_state(&self, i: usize, hashed: bool) -> Option<D3D12_RESOURCE_STATES> {
        let copy = self.copies.get(i)?;
        let copied = copy.runs.iter().any(|r| !r.shader);
        let dispatched = copy.pairs.1 > 0 || copy.blocks.1 > 0;
        let mut state = copied.then_some(D3D12_RESOURCE_STATE_COPY_DEST);
        if dispatched {
            state = Some(D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        }
        if hashed && (copied || dispatched) {
            state = Some(D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
        }
        state
    }

    /// The memory, to be kept until the submission has run.
    pub(super) fn memory(self) -> Memory {
        self.memory
    }
}

/// Records the rows in a bound raw upload buffer and disjoint target ranges.
unsafe fn dispatch_blocks(list: &ID3D12GraphicsCommandList, blocks: (u64, u32)) {
    let (at, count) = blocks;
    let mut done = 0;
    while done < count {
        let groups = (count - done).min(D3D12_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION);
        let constants = [at as u32 + done * 16, groups];
        // SAFETY: the caller has bound the block shader and its live buffers.
        unsafe {
            list.SetComputeRoot32BitConstants(0, 2, constants.as_ptr().cast(), 0);
            list.Dispatch(groups, 1, 1);
        }
        done += groups;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_pack_keeps_byte_runs_and_word_pairs_disjoint() {
        const WORDS: usize = 300_000;
        let source: Vec<u32> = (0..WORDS).map(|i| (i as u32).wrapping_mul(0x91e7_510d)).collect();
        let from = source.as_ptr() as usize;
        let mut actual = vec![0x7654_3210u32; WORDS + 64];
        let mut expected = actual.clone();
        let to = actual.as_mut_ptr() as usize;
        let runs = [(20, 23, 513_999), (514_019, 514_028, 673_928)];
        let moves = runs.map(|(src, dst, len)| (from + src, to + dst, len));
        let first = [(0, 8), (20, 20 + 513_999)];
        let last = [(12, 16)];
        pack_parallel(&moves, &[(from, &first, to + WORDS * 4), (from, &last, to + WORDS * 4 + 16)]);

        for (src, dst, len) in runs {
            // SAFETY: each reference copy is within these distinct vectors.
            unsafe {
                std::ptr::copy_nonoverlapping(source.as_ptr().cast::<u8>().add(src), expected.as_mut_ptr().cast::<u8>().add(dst), len);
            }
        }
        expected[WORDS..WORDS + 6].copy_from_slice(&[0, source[0], 4, source[1], 12, source[3]]);
        assert_eq!(actual, expected);
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter"]
    fn hardware_block_upload_matches_byte_copies() {
        const OUTPUT: usize = 16 << 10;
        const TABLE: usize = 32 << 10;
        const WORD_PAIR: usize = TABLE + 128;
        const WORD_DST: u32 = 14000;
        let host = super::super::host().expect("a D3D12 adapter");
        let words = pass(host).expect("the word upload pipeline");
        let blocks = block_pass(host).expect("the block upload pipeline");
        let (upload, data) = host.upload_buffer((TABLE + 256) as u64).unwrap();
        let gpu = host.uav_buffer(OUTPUT as u64).unwrap();
        let direct = host.uav_buffer(OUTPUT as u64).unwrap();
        let (readback, result) = host.shared_buffer((OUTPUT * 2) as u64).unwrap();
        let runs = [
            Run { destination: 4, source: OUTPUT as u64, len: BLOCK_BYTES + 4, shader: true },
            Run { destination: 8196, source: 24576, len: 780, shader: true },
            Run { destination: 14593, source: 28672, len: 67, shader: false },
        ];
        let mut rows = 0u32;
        // SAFETY: the source data, the initial zeroes and the block table
        // occupy separate ranges of this newly mapped upload buffer.
        unsafe {
            std::ptr::write_bytes(data, 0, OUTPUT);
            for (i, run) in runs.iter().enumerate() {
                for n in 0..run.len {
                    data.add(run.source as usize + n).write((n.wrapping_mul(13) ^ (i * 91)) as u8);
                }
            }
            for row in block_rows(&runs) {
                data.add(TABLE + rows as usize * 16).cast::<[u32; 4]>().write(row);
                rows += 1;
            }
            data.add(WORD_PAIR).cast::<[u32; 2]>().write([WORD_DST, 0xac12e547]);
        }
        assert_eq!(rows, 3);
        super::super::upcheck::run(host, |list| {
            // SAFETY: uploads and readback fit their buffers. The destination
            // is explicitly transitioned between copy and unordered writes.
            unsafe {
                list.CopyBufferRegion(&gpu, 0, &upload, 0, OUTPUT as u64);
                list.CopyBufferRegion(&direct, 0, &upload, 0, OUTPUT as u64);
                for run in &runs {
                    list.CopyBufferRegion(&direct, run.destination as u64, &upload, run.source, run.len as u64);
                    if !run.shader {
                        list.CopyBufferRegion(&gpu, run.destination as u64, &upload, run.source, run.len as u64);
                    }
                }
                list.CopyBufferRegion(&direct, u64::from(WORD_DST), &upload, (WORD_PAIR + 4) as u64, 4);
                list.ResourceBarrier(&[transition(&gpu, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
                list.SetComputeRootSignature(&words.root);
                list.SetPipelineState(&words.pso);
                list.SetComputeRootShaderResourceView(1, upload.GetGPUVirtualAddress());
                list.SetComputeRootUnorderedAccessView(2, gpu.GetGPUVirtualAddress());
                let constants = [WORD_PAIR as u32, 1];
                list.SetComputeRoot32BitConstants(0, 2, constants.as_ptr().cast(), 0);
                list.Dispatch(1, 1, 1);
                list.SetComputeRootSignature(&blocks.root);
                list.SetPipelineState(&blocks.pso);
                list.SetComputeRootShaderResourceView(1, upload.GetGPUVirtualAddress());
                list.SetComputeRootUnorderedAccessView(2, gpu.GetGPUVirtualAddress());
                dispatch_blocks(list, (TABLE as u64, rows));
                list.ResourceBarrier(&[
                    transition(&gpu, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE),
                    transition(&direct, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE),
                ]);
                list.CopyBufferRegion(&readback, 0, &gpu, 0, OUTPUT as u64);
                list.CopyBufferRegion(&readback, OUTPUT as u64, &direct, 0, OUTPUT as u64);
            }
        })
        .unwrap();
        // SAFETY: the fence has completed and both readbacks fit the mapping.
        let values = unsafe { std::slice::from_raw_parts(result, OUTPUT * 2) };
        assert_eq!(&values[..OUTPUT], &values[OUTPUT..]);
        assert!(values[..OUTPUT].iter().any(|&v| v != 0));
    }
}
