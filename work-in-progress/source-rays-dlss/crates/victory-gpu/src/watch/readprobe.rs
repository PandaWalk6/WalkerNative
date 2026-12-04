//! Samples the first CPU access to pages of the buffer selected by the traffic trace.
//! The renderer keeps making every readback. Only its already read-only mapped
//! views are sampled, so GPU data can still land through the other CPU mapping.

use super::{BLOCK, KERNEL_PAGE, PARTS, guards};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock};
use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
use windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_MAPPED, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_READONLY, PAGE_READWRITE, VirtualProtect, VirtualQuery,
};

const GUARDED: u32 = PAGE_READONLY | PAGE_GUARD;
const BLOCKS_PER_SAMPLE: usize = 128;
const GUARD_VIOLATION: i32 = 0x8000_0001_u32 as i32;

static SELECTED: OnceLock<(usize, usize)> = OnceLock::new();
static STATE: Mutex<State> = Mutex::new(State {
    blocks: BTreeMap::new(),
    ever_armed: BTreeSet::new(),
    next: 0,
    attempted: 0,
    armed: 0,
    counts: Counts { first: [0; 5], untouched: 0, canceled: 0, touched_blocks: BTreeSet::new() },
});

#[derive(Default)]
struct Counts {
    // Title read, title write, Victory read, Victory write, unknown owner.
    first: [usize; 5],
    untouched: usize,
    canceled: usize,
    touched_blocks: BTreeSet<u32>,
}

struct State {
    blocks: BTreeMap<usize, SampledBlock>,
    ever_armed: BTreeSet<usize>,
    next: usize,
    attempted: usize,
    armed: usize,
    counts: Counts,
}

struct SampledBlock {
    pending: u16,
    // A read-only page can fault on a write with the one-shot bit still set.
    // The write is counted, but the modifier needs to be cleared on retirement.
    write_faulted: u16,
    // (Copy-back investigation, `VICTORY_BACK_READ_PROBE`) The host copy whose
    // landing the block was sampled for, and whether it was plain read-write
    // (armed read-write + guard) rather than held read-only by the guards.
    span: (usize, usize),
    rw: bool,
}

/// (Copy-back investigation) `VICTORY_BACK_READ_PROBE=1` (diagnostics, default
/// off): the read probe samples the blocks every host copy landed in during the
/// last five seconds (not one traced buffer), read-only blocks as before and
/// plain read-write ones with `PAGE_READWRITE | PAGE_GUARD`; the first access
/// to each 4 KiB page is counted per copy, with the title function that read.
pub(crate) fn back_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("VICTORY_BACK_READ_PROBE").is_some_and(|v| v == "1") && !crate::loadmeter::on() && !crate::wcread::on()
    })
}

/// Blocks armed at most a five-second round in back mode (32 MiB); `VICTORY_BACK_READ_PROBE_BLOCKS` (C2).
fn back_blocks_per_sample() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_BACK_READ_PROBE_BLOCKS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(512))
}

/// `VICTORY_BACK_READ_PROBE_RW=1`: plain read-write blocks too (C2: only the pages wholly inside the copy).
fn rw_wanted() -> bool {
    static RW: OnceLock<bool> = OnceLock::new();
    *RW.get_or_init(|| std::env::var_os("VICTORY_BACK_READ_PROBE_RW").is_some_and(|v| v == "1"))
}

/// Per copy, since the start: pages armed, then first touches (title read,
/// title write, ours read, ours write, unknown), untouched, canceled; and
/// title reads by function (offset in the title's image).
#[derive(Default)]
struct BackSpan {
    armed: u64,
    first: [u64; 5],
    untouched: u64,
    canceled: u64,
    readers: std::collections::HashMap<usize, u64>,
    /// (C2) Touches by ours or an unknown module let through and the page guarded again after the instruction
    /// (so only the title's first touch ends a page's sample).
    rearmed: u64,
    /// (C2) The title's first touches (read or write) by where they fell: inside a lock window range ever opened
    /// for reading (mode 1 or 3), inside one only ever opened for writing (2, 4, 5), outside any lock window.
    title_in: [u64; 4],
    /// (C2) The title's readers outside any lock window, by RVA.
    readers_out: std::collections::HashMap<usize, u64>,
}

/// (C2) Access violations on a guarded page of a sampled block: guard taken off, the access retried. Logged
/// (protection, type) the first few times: the cause of cb-s-prison-probe's crash.
static ODD_AV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// (C2) Touches by ours re-armed after one instruction, by the trap flag / by a breakpoint after a `rep` string
/// instruction; re-arms refused (the page changed hands meanwhile).
static REARMS: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];
const STATUS_SINGLE_STEP: i32 = 0x8000_0004_u32 as i32;
/// `CONTEXT_DEBUG_REGISTERS` (AMD64).
const CONTEXT_DEBUG_REGISTERS: u32 = 0x0010_0010;

thread_local! {
    /// (C2) Pages this thread let through for ours, to guard again at its next single step: (page, the
    /// protection to see there, the guarded protection to put back); and whether a breakpoint (DR0) was set.
    static REARM: std::cell::RefCell<(Vec<(usize, u32, u32)>, bool)> = const { std::cell::RefCell::new((Vec::new(), false)) };
}

/// (C2) If the instruction at `rip` is a `rep`/`repne` string instruction: its length (prefixes + opcode).
fn rep_string_len(rip: usize) -> Option<usize> {
    let mut rep = false;
    for i in 0..8 {
        // SAFETY: the faulting instruction's bytes, in mapped code.
        let b = unsafe { ((rip + i) as *const u8).read() };
        match b {
            0xf2 | 0xf3 => rep = true,
            0x66 | 0x67 | 0x2e | 0x3e | 0x26 | 0x36 | 0x64 | 0x65 | 0x40..=0x4f => {}
            0xa4..=0xa7 | 0xaa..=0xaf => return rep.then_some(i + 1),
            _ => return None,
        }
    }
    None
}

static BACK_SPANS: Mutex<Option<std::collections::HashMap<(usize, usize), BackSpan>>> = Mutex::new(None);
/// Rounds sampled, and blocks wanted but not armable (protection neither plain
/// read-write nor held read-only; demand windows, unmapped, the guards' own).
static BACK_ROUNDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static BACK_UNARMABLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static BACK_LIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn back_note(span: (usize, usize), f: impl FnOnce(&mut BackSpan)) {
    let mut all = BACK_SPANS.lock().unwrap_or_else(|e| e.into_inner());
    f(all.get_or_insert_with(Default::default).entry(span).or_default());
}

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn query(at: usize) -> MEMORY_BASIC_INFORMATION {
    // SAFETY: a valid output buffer for VirtualQuery.
    unsafe {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        VirtualQuery(at as *const _, &mut info, size_of_val(&info));
        info
    }
}

fn protect(at: usize, len: usize, protection: u32) -> Option<u32> {
    let mut old = 0;
    // SAFETY: the caller holds the write-guards lock and checked the view.
    (unsafe { VirtualProtect(at as *const _, len, protection, &mut old) } != 0).then_some(old)
}

impl State {
    fn arm(&mut self, block: usize) {
        let at = block * BLOCK;
        let info = query(at);
        if info.State != MEM_COMMIT || info.Type != MEM_MAPPED || info.Protect != PAGE_READONLY
            || (info.BaseAddress as usize).saturating_add(info.RegionSize) < at + BLOCK
        {
            return;
        }
        if protect(at, BLOCK, GUARDED).is_some() {
            self.armed += PARTS;
            self.ever_armed.insert(block);
            self.blocks.insert(block, SampledBlock { pending: u16::MAX, write_faulted: 0, span: (0, 0), rw: false });
        }
    }

    /// (`VICTORY_BACK_READ_PROBE`) As [`State::arm`], for a block `span`
    /// landed in: held read-only by the guards (as `arm`), or plain read-write
    /// and not the guards' (`PAGE_READWRITE | PAGE_GUARD`). The caller holds
    /// the guards' lock (`g`).
    fn arm_back(&mut self, g: &super::Guards, block: usize, span: (usize, usize)) -> bool {
        if self.blocks.contains_key(&block) {
            return false;
        }
        let at = block * BLOCK;
        let info = query(at);
        if info.State != MEM_COMMIT
            || !(info.Type == MEM_MAPPED || info.Type == windows_sys::Win32::System::Memory::MEM_PRIVATE)
            || (info.BaseAddress as usize).saturating_add(info.RegionSize) < at + BLOCK
        {
            return false;
        }
        let held = g.protected.contains(block);
        // Plain read-write blocks only with `VICTORY_BACK_READ_PROBE_RW=1`: run cb-s-prison-probe
        // (copyback-1, read-write blocks armed too, during loading) ended in a title access
        // violation 85 ms after the first round armed 364 blocks.
        let rw_ok = rw_wanted();
        let rw = if info.Protect == PAGE_READONLY && held {
            false
        } else if rw_ok && info.Protect == PAGE_READWRITE && !held && !super::PROTECTED.any(block, block + 1) && !g.left_alone(block) {
            true
        } else {
            return false;
        };
        let guarded = if rw { PAGE_READWRITE | PAGE_GUARD } else { GUARDED };
        // (C2) Only the 4 KiB pages wholly inside the copy: what a landing wrote. The crash of cb-s-prison-probe was
        // the title's half-float fill (0x145384fe0, its store at 0x145384ff5) writing CPU data past a copy's end in
        // the same block (0x963936600.. after 0x963410000+0x5265c0 ended at 0x9639365c0).
        let (lo, hi) = (span.0.max(at), (span.0 + span.1).min(at + BLOCK));
        let (first, last) = (lo.div_ceil(KERNEL_PAGE) * KERNEL_PAGE, hi / KERNEL_PAGE * KERNEL_PAGE);
        if span == (0, 0) || first >= last {
            return false;
        }
        if protect(first, last - first, guarded).is_none() {
            return false;
        }
        let parts = (last - first) / KERNEL_PAGE;
        let mask = (((1u32 << parts) - 1) << ((first - at) / KERNEL_PAGE)) as u16;
        self.armed += parts;
        self.ever_armed.insert(block);
        self.blocks.insert(block, SampledBlock { pending: mask, write_faulted: 0, span, rw });
        back_note(span, |b| b.armed += parts as u64);
        true
    }

    fn finish(&mut self, block: usize, sample: SampledBlock, canceled: bool) {
        let (base, guarded) = if sample.rw { (PAGE_READWRITE, PAGE_READWRITE | PAGE_GUARD) } else { (PAGE_READONLY, GUARDED) };
        let (mut untouched, mut gone) = (0u64, 0u64);
        for part in (0..PARTS).filter(|part| (sample.pending | sample.write_faulted) & (1 << part) != 0) {
            let at = block * BLOCK + part * KERNEL_PAGE;
            let info = query(at);
            let still_armed = info.State == MEM_COMMIT
                && (info.Type == MEM_MAPPED || sample.rw && info.Type == windows_sys::Win32::System::Memory::MEM_PRIVATE)
                && info.Protect == guarded
                && protect(at, KERNEL_PAGE, base) == Some(guarded);
            if sample.pending & (1 << part) == 0 {
                continue;
            }
            if still_armed && !canceled {
                self.counts.untouched += 1;
                untouched += 1;
            } else {
                self.counts.canceled += 1;
                gone += 1;
            }
        }
        if sample.span != (0, 0) {
            back_note(sample.span, |b| {
                b.untouched += untouched;
                b.canceled += gone;
            });
        }
    }
}

/// Called after taking the traffic counters. Rotate through 64 KiB blocks
/// fetched in the preceding interval, up to 8 MiB per sample window.
pub(crate) fn sample(base: usize, size: usize, fetched: Option<&HashSet<u32>>) {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var_os("VICTORY_BUFFER_READ_PROBE").is_some_and(|v| v == "1")
        && !crate::loadmeter::on()) || !base.is_multiple_of(BLOCK)
    {
        return;
    }
    let _ = SELECTED.set((base / BLOCK, size / BLOCK));
    super::install();
    let mut candidates: Vec<_> = fetched.into_iter().flatten().map(|&piece| piece as usize)
        .filter(|&piece| piece < size / BLOCK).collect();
    candidates.sort_unstable();
    let (attempted, armed, counts) = {
        let g = guards();
        let mut s = state();
        for (block, pending) in std::mem::take(&mut s.blocks) {
            s.finish(block, pending, false);
        }
        let prior = (s.attempted, s.armed, std::mem::take(&mut s.counts));
        let count = candidates.len().min(BLOCKS_PER_SAMPLE);
        let start = candidates.partition_point(|&piece| piece < s.next);
        s.attempted = count * PARTS;
        s.armed = 0;
        for &piece in candidates.iter().cycle().skip(start).take(count) {
            s.next = piece + 1;
            let block = base / BLOCK + piece;
            if g.protected.contains(block) {
                s.arm(block);
            }
        }
        prior
    };
    if attempted != 0 {
        let [title_read, title_write, runtime_read, runtime_write, unknown] = counts.first;
        tracing::info!(
            "buffer first CPU access {base:#x}+{size:#x}: {armed}/{attempted} pages armed, title read {title_read}, \
             title write {title_write}, runtime read {runtime_read}, runtime write {runtime_write}, unknown {unknown}, \
             untouched {}, canceled {}",
            counts.untouched, counts.canceled,
        );
        if crate::host::traffic::trace_pages() {
            let touched = crate::host::traffic::page_ranges(counts.touched_blocks);
            tracing::info!(
                "buffer probe page traffic {base:#x}+{size:#x}: frame={} observed=[{touched}]",
                crate::frame::current()
            );
        }
    }
}

/// (`VICTORY_BACK_READ_PROBE`) Called after taking the traffic counters, with
/// every copy's fetched pieces (64 KiB offsets in the copy) of the last five
/// seconds: the blocks sampled last time are retired (their untouched pages
/// counted), and up to [`BACK_BLOCKS_PER_SAMPLE`] blocks those landings wrote
/// are armed for the next five seconds, in turn over all of them. Then the
/// line, per copy since the start.
pub(crate) fn sample_all(fetched: &[((usize, usize), Vec<u32>)]) {
    // Not while loading: from frame 2400 (after the demand windows arm at 2048).
    if !back_on() || crate::frame::current() < 2400 {
        return;
    }
    super::install();
    let mut candidates: Vec<(usize, (usize, usize))> = Vec::new();
    for &((start, len), ref pieces) in fetched {
        for &piece in pieces {
            let from = start + (piece as usize) * BLOCK;
            let to = (from + BLOCK).min(start + len);
            for block in from / BLOCK..to.div_ceil(BLOCK) {
                candidates.push((block, (start, len)));
            }
        }
    }
    candidates.sort_unstable();
    candidates.dedup_by_key(|c| c.0);
    {
        let g = guards();
        let mut s = state();
        let old: Vec<(usize, SampledBlock)> =
            std::mem::take(&mut s.blocks).into_iter().collect();
        for (block, sample) in old {
            s.finish(block, sample, false);
        }
        s.counts = Counts::default();
        let count = candidates.len().min(back_blocks_per_sample());
        let begin = candidates.partition_point(|c| c.0 < s.next);
        let mut armed = 0;
        for &(block, span) in candidates.iter().cycle().skip(begin).take(count) {
            s.next = block + 1;
            if s.arm_back(&g, block, span) {
                armed += 1;
            } else {
                BACK_UNARMABLE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
        BACK_LIVE.store(armed > 0 || !s.ever_armed.is_empty(), std::sync::atomic::Ordering::Release);
    }
    BACK_ROUNDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let all = BACK_SPANS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(all) = all.as_ref() else { return };
    let mut rows: Vec<(&(usize, usize), &BackSpan)> = all.iter().collect();
    rows.sort_unstable_by_key(|(_, b)| std::cmp::Reverse(b.armed));
    let sum = |i: usize| rows.iter().map(|(_, b)| b.first[i]).sum::<u64>();
    let readers = |b: &BackSpan| {
        let mut v: Vec<(&usize, &u64)> = b.readers.iter().collect();
        v.sort_unstable_by_key(|(_, n)| std::cmp::Reverse(**n));
        v.iter().take(6).map(|(rva, n)| format!("title+{rva:#x} {n}")).collect::<Vec<_>>().join(", ")
    };
    let r = |i: usize| REARMS[i].load(std::sync::atomic::Ordering::Relaxed);
    tracing::info!(
        "back read probe (VICTORY_BACK_READ_PROBE=1, C2), since the start: {} rounds, {} copies, pages armed {}, touched by the \
         title read {} write {} (in read-window ranges {}, in write-only window ranges {}, OUTSIDE any lock window {}, not classed {}), \
         touched by ours read {} write {}, unknown {} (ours/unknown let through and guarded again: {} by single step, {} \
         after rep strings, {} not again); untouched {}, canceled {}; blocks not armable {}; access violations on guarded \
         pages fixed {}; read-write blocks {}",
        BACK_ROUNDS.load(std::sync::atomic::Ordering::Relaxed),
        rows.len(),
        rows.iter().map(|(_, b)| b.armed).sum::<u64>(),
        sum(0),
        sum(1),
        rows.iter().map(|(_, b)| b.title_in[0]).sum::<u64>(),
        rows.iter().map(|(_, b)| b.title_in[1]).sum::<u64>(),
        rows.iter().map(|(_, b)| b.title_in[2]).sum::<u64>(),
        rows.iter().map(|(_, b)| b.title_in[3]).sum::<u64>(),
        sum(2),
        sum(3),
        sum(4),
        r(0),
        r(1),
        r(2),
        rows.iter().map(|(_, b)| b.untouched).sum::<u64>(),
        rows.iter().map(|(_, b)| b.canceled).sum::<u64>(),
        BACK_UNARMABLE.load(std::sync::atomic::Ordering::Relaxed),
        ODD_AV.load(std::sync::atomic::Ordering::Relaxed),
        if rw_wanted() { "armed" } else { "not armed (VICTORY_BACK_READ_PROBE_RW=1 arms them)" },
    );
    let outside = |b: &BackSpan| {
        let mut v: Vec<(&usize, &u64)> = b.readers_out.iter().collect();
        v.sort_unstable_by_key(|(_, n)| std::cmp::Reverse(**n));
        v.iter()
            .take(6)
            .map(|(rva, n)| format!("{} title+{:#x} {n}", if **rva >> 63 != 0 { "write" } else { "read" }, **rva & !(1 << 63)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    // (C2) The 24 most armed, and every copy the title touched.
    for ((start, len), b) in rows.into_iter().enumerate().filter(|(i, (_, b))| *i < 24 || b.first[0] + b.first[1] != 0).map(|(_, r)| r) {
        tracing::info!(
            "back read probe   {start:#x}+{len:#x}: pages armed {}, title read {} write {} (read-window {}, write-window {}, \
             outside {}, not classed {}), ours read {} write {}, unknown {} (re-armed {}), untouched {}, canceled {}; title readers: [{}]; \
             outside any window: [{}]",
            b.armed,
            b.first[0],
            b.first[1],
            b.title_in[0],
            b.title_in[1],
            b.title_in[2],
            b.title_in[3],
            b.first[2],
            b.first[3],
            b.first[4],
            b.rearmed,
            b.untouched,
            b.canceled,
            readers(b),
            outside(b)
        );
    }
}

/// (`VICTORY_BACK_READ_PROBE`, `watch::kernel_writing`) The kernel is about to
/// write `[at, at + len)` for the title: sampled blocks there lose their guard
/// bits first (a kernel write into a guard page fails instead of faulting).
pub(super) fn kernel_writing(at: usize, len: usize) {
    if !BACK_LIVE.load(std::sync::atomic::Ordering::Acquire) || len == 0 {
        return;
    }
    let (first, last) = (at / BLOCK, at.saturating_add(len).div_ceil(BLOCK));
    let _g = guards();
    let mut s = state();
    let hit: Vec<usize> = s.blocks.range(first..last).map(|(&b, _)| b).collect();
    for block in hit {
        if let Some(sample) = s.blocks.remove(&block) {
            s.finish(block, sample, true);
        }
    }
}

/// (C2) The guards are about to make blocks `[first, last)` read-only. Their protect reads the old protection of
/// a block's first page and, when it is not plain read-write or read-only (ours: `PAGE_READWRITE | PAGE_GUARD`),
/// puts that value back over the whole block: a guard bit on pages nobody armed, and on these write-watched pages
/// a guarded write is an access violation, not a guard violation (the crashes of cb-s-prison-probe and
/// cb2-s-prison-probe: the title's half-float fill, then VCRUNTIME's memcpy). So the samples there end first.
/// The caller holds the write-guards lock.
pub(super) fn before_protect(first: usize, last: usize) {
    if !BACK_LIVE.load(std::sync::atomic::Ordering::Acquire) || first >= last {
        return;
    }
    let mut s = state();
    let hit: Vec<usize> = s.blocks.range(first..last).map(|(&b, _)| b).collect();
    for block in hit {
        if let Some(sample) = s.blocks.remove(&block) {
            s.finish(block, sample, true);
        }
    }
}

/// Remove our one-shot modifiers before the normal write guard is opened or
/// unmapped. The caller holds the write-guards lock.
pub(super) fn cancel(blocks: &[usize]) {
    if BACK_LIVE.load(std::sync::atomic::Ordering::Acquire) {
        let mut s = state();
        for block in blocks {
            if let Some(pending) = s.blocks.remove(block) {
                s.finish(*block, pending, true);
            }
        }
        return;
    }
    let Some(&(base, count)) = SELECTED.get() else { return };
    if !blocks.iter().any(|&block| (base..base + count).contains(&block)) {
        return;
    }
    let mut s = state();
    for block in blocks {
        if let Some(pending) = s.blocks.remove(block) {
            s.finish(*block, pending, true);
        }
    }
}

/// Called first in the vectored handler. Continue one-shot faults and leave
/// read-only write faults for the existing write guard to handle.
pub(super) unsafe fn fault(info: *mut EXCEPTION_POINTERS) -> bool {
    if BACK_LIVE.load(std::sync::atomic::Ordering::Acquire) {
        // SAFETY: the caller's.
        return unsafe { fault_back(info) };
    }
    let Some(&(base, count)) = SELECTED.get() else { return false };
    // SAFETY: the exception being dispatched remains live for this callback.
    let record = unsafe { &*(*info).ExceptionRecord };
    if record.NumberParameters < 2 {
        return false;
    }
    let one_shot = record.ExceptionCode == GUARD_VIOLATION;
    let write = record.ExceptionInformation[0] == 1;
    let denied_write = record.ExceptionCode == EXCEPTION_ACCESS_VIOLATION && write;
    if !(one_shot || denied_write) {
        return false;
    }
    let at = record.ExceptionInformation[1];
    let block = at / BLOCK;
    if !(base..base + count).contains(&block) {
        return false;
    }
    let mut s = state();
    let bit = 1 << (at % BLOCK / KERNEL_PAGE);
    let Some(sample) = s.blocks.get_mut(&block) else {
        // The old exception may be in flight when a sample closes.
        return one_shot && s.ever_armed.contains(&block);
    };
    if sample.pending & bit == 0 {
        if one_shot {
            sample.write_faulted &= !bit;
        }
        return one_shot;
    }
    if denied_write {
        if query(at).Protect != GUARDED {
            return false;
        }
        sample.write_faulted |= bit;
    }
    sample.pending &= !bit;
    // SAFETY: the context belongs to the exception being dispatched.
    let owner = crate::loadmeter::fault_owner(record.ExceptionAddress as usize, unsafe { &*(*info).ContextRecord });
    let category = match owner {
        Some((true, _)) => usize::from(write),
        Some((false, _)) => 2 + usize::from(write),
        None => 4,
    };
    s.counts.first[category] += 1;
    if crate::host::traffic::trace_pages() {
        s.counts.touched_blocks.insert((block - base) as u32);
    }
    one_shot
}

/// (C2) The single step (or `rep` breakpoint) after a touch of ours let through: the pages guarded again, if
/// still sampled and as they were, and the trap flag / breakpoint off.
unsafe fn rearm_after(info: *mut EXCEPTION_POINTERS) -> bool {
    let Some((pages, dr)) = REARM.with_borrow_mut(|r| (!r.0.is_empty()).then(|| (std::mem::take(&mut r.0), std::mem::take(&mut r.1))))
    else {
        return false;
    };
    // SAFETY: the context the system passes, to go on from.
    let context = unsafe { &mut *(*info).ContextRecord };
    context.EFlags &= !0x100;
    if dr {
        context.Dr7 = 0;
        context.Dr6 = 0;
        context.ContextFlags |= CONTEXT_DEBUG_REGISTERS;
    }
    let s = state();
    for (page, base, guarded) in pages {
        let block = page / BLOCK;
        let bit = 1u16 << (page % BLOCK / KERNEL_PAGE);
        let ok = s.blocks.get(&block).is_some_and(|b| b.pending & bit != 0) && query(page).Protect == base;
        if ok && protect(page, KERNEL_PAGE, guarded) == Some(base) {
            continue;
        }
        REARMS[2].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    true
}

/// [`fault`] in back mode: any block of `State::blocks`, whatever copy.
unsafe fn fault_back(info: *mut EXCEPTION_POINTERS) -> bool {
    // SAFETY: the exception being dispatched remains live for this callback.
    let record = unsafe { &*(*info).ExceptionRecord };
    if record.ExceptionCode == STATUS_SINGLE_STEP {
        // SAFETY: the caller's.
        return unsafe { rearm_after(info) };
    }
    if record.NumberParameters < 2 {
        return false;
    }
    let one_shot = record.ExceptionCode == GUARD_VIOLATION;
    let write = record.ExceptionInformation[0] == 1;
    let denied = record.ExceptionCode == EXCEPTION_ACCESS_VIOLATION && record.ExceptionInformation[0] <= 1;
    let denied_write = denied && write;
    if !(one_shot || denied) {
        return false;
    }
    let at = record.ExceptionInformation[1];
    let block = at / BLOCK;
    let mut s = state();
    let bit = 1 << (at % BLOCK / KERNEL_PAGE);
    let Some(sample) = s.blocks.get_mut(&block) else {
        // A late one-shot fault of a block sampled before.
        if one_shot {
            return s.ever_armed.contains(&block);
        }
        // (C2) An access violation on a guard bit left in a block sampled before (no other guard pages are made
        // while the probe runs): the bit off, retried.
        if denied && s.ever_armed.contains(&block) {
            let info_at = query(at);
            if info_at.Protect & PAGE_GUARD != 0 {
                let fixed = protect(at / KERNEL_PAGE * KERNEL_PAGE, KERNEL_PAGE, info_at.Protect & !PAGE_GUARD).is_some();
                let n = ODD_AV.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                drop(s);
                if n < 16 {
                    tracing::warn!(
                        at = format_args!("{at:#x}"),
                        write,
                        protect = format_args!("{:#x}", info_at.Protect),
                        rip = format_args!("{:#x}", record.ExceptionAddress as usize),
                        fixed,
                        "back read probe (C2): an access violation on a guard bit left in a block no longer sampled; taken off, retried"
                    );
                }
                return fixed;
            }
        }
        return false;
    };
    // (C2) An access violation on a page of a sampled block that still has our guard bit, other than the read-only
    // write the guards own: the guard taken off, the access retried (then it is whoever's protection it is).
    if denied && !(denied_write && !sample.rw && query(at).Protect == GUARDED) {
        let info_at = query(at);
        if info_at.Protect & PAGE_GUARD == 0 {
            return false;
        }
        let page = at / KERNEL_PAGE * KERNEL_PAGE;
        let fixed = protect(page, KERNEL_PAGE, info_at.Protect & !PAGE_GUARD).is_some();
        sample.pending &= !bit;
        sample.write_faulted &= !bit;
        let n = ODD_AV.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        drop(s);
        if n < 8 {
            tracing::warn!(
                at = format_args!("{at:#x}"),
                write,
                rw_sample = sample_rw_hint(block),
                protect = format_args!("{:#x}", info_at.Protect),
                kind = format_args!("{:#x}", info_at.Type),
                allocation = format_args!("{:#x}", info_at.AllocationProtect),
                rip = format_args!("{:#x}", record.ExceptionAddress as usize),
                fixed,
                "back read probe (C2): an access violation on a guarded sampled page; guard taken off, retried"
            );
        }
        return fixed;
    }
    if sample.pending & bit == 0 {
        if one_shot {
            sample.write_faulted &= !bit;
        }
        return one_shot;
    }
    // SAFETY: the context belongs to the exception being dispatched.
    let owner = crate::loadmeter::fault_owner(record.ExceptionAddress as usize, unsafe { &*(*info).ContextRecord });
    // (C2) Ours (or a module neither ours nor the title's): let through for one instruction and guarded again, so
    // that a later title touch of the page in this round is still seen. A write into a read-only held block goes
    // to the guards as before (they open it; the sample ends there).
    if one_shot && !matches!(owner, Some((true, _))) {
        let span = sample.span;
        let (base, guarded) = if sample.rw { (PAGE_READWRITE, PAGE_READWRITE | PAGE_GUARD) } else { (PAGE_READONLY, GUARDED) };
        drop(s);
        let page = at / KERNEL_PAGE * KERNEL_PAGE;
        let rip = record.ExceptionAddress as usize;
        // SAFETY: the context the system passes, to go on from.
        let context = unsafe { &mut *(*info).ContextRecord };
        let rep = rep_string_len(rip);
        REARM.with_borrow_mut(|r| {
            if !r.0.iter().any(|p| p.0 == page) {
                r.0.push((page, base, guarded));
            }
            if let Some(len) = rep {
                // A `rep` string instruction single-steps each element: a breakpoint after it instead (DR0,
                // execute, local; nothing else uses the debug registers here).
                context.Dr0 = (rip + len) as u64;
                context.Dr6 = 0;
                context.Dr7 = 1;
                context.ContextFlags |= CONTEXT_DEBUG_REGISTERS;
                r.1 = true;
            } else {
                context.EFlags |= 0x100;
            }
        });
        REARMS[usize::from(rep.is_some())].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let category = if owner.is_some() { 2 + usize::from(write) } else { 4 };
        back_note(span, |b| {
            b.rearmed += 1;
            b.first[category] += 1;
        });
        return true;
    }
    if denied_write {
        if sample.rw || query(at).Protect != GUARDED {
            return false;
        }
        sample.write_faulted |= bit;
    }
    sample.pending &= !bit;
    let span = sample.span;
    let category = match owner {
        Some((true, _)) => usize::from(write),
        Some((false, _)) => 2 + usize::from(write),
        None => 4,
    };
    s.counts.first[category] += 1;
    drop(s);
    // (C2) Where the title's touch fell: a lock window range opened for reading, one only for writing, or none.
    // (Not classed, 3: the window registry was busy or full; such a touch is not counted as outside.)
    let class = if matches!(owner, Some((true, _))) {
        Some(match crate::host::traffic::window_modes_at(at) {
            None => 3,
            Some(modes) if modes & (1 << 1 | 1 << 3) != 0 => 0,
            Some(0) => 2,
            Some(_) => 1,
        })
    } else {
        None
    };
    back_note(span, |b| {
        b.first[category] += 1;
        if let Some(c) = class {
            b.title_in[c] += 1;
        }
        if let Some((true, rva)) = owner {
            if !write {
                *b.readers.entry(rva).or_default() += 1;
            }
            if class == Some(2) {
                *b.readers_out.entry(rva | usize::from(write) << 63).or_default() += 1;
            }
        }
    });
    one_shot
}

/// For the warning only.
fn sample_rw_hint(block: usize) -> Option<bool> {
    STATE.try_lock().ok().and_then(|s| s.blocks.get(&block).map(|b| b.rw))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch;
    use windows_sys::Win32::System::Memory::PAGE_READWRITE;

    #[test]
    fn sampled_reads_and_writes_preserve_the_underlying_write_guard() {
        let (section, view, alias) = watch::tests::two_views(BLOCK);
        watch::install();
        assert_eq!(watch::guard(view, view + BLOCK), Some(vec![view / BLOCK]));
        assert!(SELECTED.set((view / BLOCK, 1)).is_ok());
        {
            let _guards = guards();
            state().arm(view / BLOCK);
        }
        assert_eq!(query(view).Protect, GUARDED);
        assert_eq!(query(alias).Protect & PAGE_GUARD, 0);
        // SAFETY: a byte of the live section view.
        assert_eq!(unsafe { ((view + KERNEL_PAGE) as *const u8).read_volatile() }, 0);
        assert_eq!(query(view + KERNEL_PAGE).Protect, PAGE_READONLY);
        assert_eq!(query(view).Protect, GUARDED);
        // SAFETY: a read-only write guard installed by Victory's handler.
        // The first write opens the view and cancels its remaining samples.
        unsafe { (view as *mut u8).write_volatile(7) };
        assert_eq!(query(view).Protect, PAGE_READWRITE);
        assert_eq!(query(view + 2 * KERNEL_PAGE).Protect, PAGE_READWRITE);
        // SAFETY: the other live view of the same section.
        assert_eq!(unsafe { (alias as *const u8).read_volatile() }, 7);
        let s = state();
        assert_eq!(s.counts.first, [0, 0, 1, 1, 0]);
        assert_eq!(s.counts.canceled, PARTS - 2);
        assert!(s.blocks.is_empty());
        drop(s);
        assert_eq!(watch::guard(view, view + BLOCK), Some(vec![view / BLOCK]));
        watch::tests::drop_views(section, &[view, alias], BLOCK);
    }
}
