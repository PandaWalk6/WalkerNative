//! The title's constant/skinning page pool, read from its own globals
//! (`fault-sites/pool-allocator-re.md`): `pool_init(base, count, page_size)`
//! in the title stores the pool's base, page count and size and a table of
//! 0x58-byte page records (+0x10 page address, +0x18 state: -1 free, -2
//! taken; +0x20 references). Found by the bytes of `pool_init`, so no
//! addresses of one build are written here.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Where the title keeps the pool's facts.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slots {
    base: usize,
    count: usize,
    size: usize,
    table: usize,
}

pub(crate) const RECORD: usize = 0x58;
const TAKEN: u64 = (-2i64) as u64;

/// `pool_init`'s first bytes; `None` = any byte (a rip-relative offset).
const PATTERN: &[Option<u8>] = &{
    const fn b(x: u8) -> Option<u8> {
        Some(x)
    }
    const N: Option<u8> = None;
    [
        b(0x56), b(0x57), b(0x53), b(0x48), b(0x83), b(0xec), b(0x20), b(0x44), b(0x89), b(0xc0),
        b(0x48), b(0x89), b(0x0d), N, N, N, N, // mov [base], rcx      (offset at 13)
        b(0x89), b(0x15), N, N, N, N, // mov [count], edx                (offset at 19)
        b(0x44), b(0x89), b(0x05), N, N, N, N, // mov [size], r8d        (offset at 26)
        b(0x48), b(0x89), b(0xce), b(0x44), b(0x89), b(0xc3), b(0x0f), b(0xaf), b(0xc2),
        b(0x48), b(0x89), b(0x05), N, N, N, N, b(0x89), b(0xd0), b(0x48), b(0x6b), b(0xf8), b(0x58),
    ]
};
/// The table's store, `mov [table], rax`, this far into `pool_init` (offset at +3).
const TABLE_STORE: usize = 0x55;

/// The address a rip-relative operand at `at + offset_at` names, for an
/// instruction ending at `at + end`.
pub(crate) fn rip(at: usize, offset_at: usize, end: usize) -> usize {
    // SAFETY: inside the title's mapped image (checked by the caller's scan).
    let d = unsafe { ((at + offset_at) as *const i32).read_unaligned() };
    (at + end).wrapping_add_signed(d as isize)
}

/// The slots, once the title's image is known and holds `pool_init`.
pub(crate) fn slots() -> Option<Slots> {
    static FOUND: OnceLock<Option<Slots>> = OnceLock::new();
    let (start, end) = crate::loadmeter::title_range();
    if start == 0 {
        return None;
    }
    *FOUND.get_or_init(|| {
        let found = scan(start, end);
        match found {
            Some(s) => tracing::info!(
                "title page pool found: pool_init at +{:#x}, slots base {:#x} count {:#x} size {:#x} table {:#x}",
                s.1 - start, s.0.base, s.0.count, s.0.size, s.0.table
            ),
            None => tracing::warn!("title page pool: pool_init not found in the title's image"),
        }
        found.map(|s| s.0)
    })
}

fn scan(start: usize, end: usize) -> Option<(Slots, usize)> {
    // The code section: after the headers, up to the image's end. Read through
    // a slice of the mapped image; sections that are not committed would
    // fault, so walk the PE section table and scan executable ones only.
    // SAFETY: the title's mapped PE headers.
    let sections = unsafe {
        let lfanew = ((start + 0x3c) as *const u32).read_unaligned() as usize;
        let nt = start + lfanew;
        let n = ((nt + 6) as *const u16).read_unaligned() as usize;
        let opt = ((nt + 20) as *const u16).read_unaligned() as usize;
        let first = nt + 24 + opt;
        (0..n)
            .map(|i| {
                let s = first + 40 * i;
                let vsize = ((s + 8) as *const u32).read_unaligned() as usize;
                let va = ((s + 12) as *const u32).read_unaligned() as usize;
                let flags = ((s + 36) as *const u32).read_unaligned();
                (start + va, vsize, flags)
            })
            .collect::<Vec<_>>()
    };
    for (at, len, flags) in sections {
        if flags & 0x2000_0000 == 0 || at + len > end {
            continue; // not IMAGE_SCN_MEM_EXECUTE
        }
        // SAFETY: an executable section of the mapped image, committed whole.
        let bytes = unsafe { std::slice::from_raw_parts(at as *const u8, len) };
        let first = PATTERN[0].unwrap();
        let mut i = 0;
        while let Some(k) = memchr(first, &bytes[i..]) {
            let p = i + k;
            if p + PATTERN.len() <= bytes.len()
                && PATTERN.iter().zip(&bytes[p..]).all(|(want, got)| want.is_none_or(|w| w == *got))
                && bytes.get(p + TABLE_STORE..p + TABLE_STORE + 3) == Some(&[0x48, 0x89, 0x05])
            {
                let f = at + p;
                let slots = Slots {
                    base: rip(f, 13, 17),
                    count: rip(f, 19, 23),
                    size: rip(f, 26, 30),
                    table: rip(f, TABLE_STORE + 3, TABLE_STORE + 7),
                };
                return Some((slots, f));
            }
            i = p + 1;
        }
    }
    None
}

fn memchr(b: u8, s: &[u8]) -> Option<usize> {
    s.iter().position(|&x| x == b)
}

/// The pool as the title set it up: base, page count, page size, table
/// (`None` before `pool_init` ran).
pub(crate) fn pool() -> Option<(usize, usize, usize, usize)> {
    let s = slots()?;
    // SAFETY: the title's own globals in its image; plain integers.
    unsafe {
        let base = (s.base as *const u64).read_volatile() as usize;
        let count = (s.count as *const u32).read_volatile() as usize;
        let size = (s.size as *const u32).read_volatile() as usize;
        let table = (s.table as *const u64).read_volatile() as usize;
        (base != 0 && count != 0 && size != 0 && table != 0).then_some((base, count, size, table))
    }
}

/// Page `i`'s state word and references.
///
/// # Safety
/// `table` and `i` from [`pool`].
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(crate) unsafe fn page(table: usize, i: usize) -> (u64, u32, u64) {
    let r = table + i * RECORD;
    // SAFETY: the caller's table; the title changes these words as it goes:
    // read each once.
    unsafe {
        (
            ((r + 0x18) as *const u64).read_volatile(),
            ((r + 0x20) as *const u32).read_volatile(),
            ((r + 0x48) as *const u64).read_volatile(),
        )
    }
}

/// Page `i`'s state word alone (one cache line of its record, not two).
///
/// # Safety
/// `table` and `i` from [`pool`].
pub(crate) unsafe fn state(table: usize, i: usize) -> u64 {
    // SAFETY: the caller's table; the title changes the word as it goes.
    unsafe { ((table + i * RECORD + 0x18) as *const u64).read_volatile() }
}

pub(crate) fn taken(state: u64) -> bool {
    state == TAKEN
}

/// Asks about memory in the pool (counted by `watch`).
pub(crate) static POOL_ASKS: AtomicU64 = AtomicU64::new(0);

/// (diagnostics, `VICTORY_POOL_METER=1`) Each frame: how many pool pages are
/// taken, how many were newly taken, how many had their record list change;
/// said every 5 seconds.
pub(crate) fn frame() {
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("VICTORY_POOL_METER").is_some_and(|v| v == "1")) {
        return;
    }
    struct Meter {
        last: Vec<(u64, u64)>,
        frames: u64,
        taken: u64,
        newly: u64,
        records: u64,
        max_taken: u64,
        since: std::time::Instant,
        asks: u64,
    }
    static METER: std::sync::Mutex<Option<Meter>> = std::sync::Mutex::new(None);
    let Some((base, count, size, table)) = pool() else { return };
    let mut guard = METER.lock().unwrap_or_else(|e| e.into_inner());
    let m = guard.get_or_insert_with(|| {
        tracing::info!(base = format_args!("{base:#x}"), count, size, bytes = count * size, "title page pool meter on");
        Meter { last: vec![(0, 0); count], frames: 0, taken: 0, newly: 0, records: 0, max_taken: 0, since: std::time::Instant::now(), asks: POOL_ASKS.load(Relaxed) }
    });
    let mut now_taken = 0;
    for i in 0..count {
        // SAFETY: from `pool`.
        let (_state, refs, records) = unsafe { page(table, i) };
        let (was, was_records) = m.last[i];
        if refs > 0 {
            now_taken += 1;
            if was == 0 {
                m.newly += 1;
            }
            if records != was_records {
                m.records += 1;
            }
        }
        m.last[i] = (refs as u64, records);
    }
    m.frames += 1;
    m.taken += now_taken;
    m.max_taken = m.max_taken.max(now_taken);
    if m.since.elapsed().as_secs() >= 5 {
        let f = m.frames.max(1) as f64;
        let asks = POOL_ASKS.load(Relaxed);
        tracing::info!(
            "title page pool: {:.0} pages taken a frame (most {}), {:.1} newly taken, {:.1} with new records, {:.1} pool asks a frame; page {} KiB, {} pages",
            m.taken as f64 / f, m.max_taken, m.newly as f64 / f, m.records as f64 / f, (asks - m.asks) as f64 / f, size >> 10, count
        );
        *m = Meter { last: std::mem::take(&mut m.last), frames: 0, taken: 0, newly: 0, records: 0, max_taken: 0, since: std::time::Instant::now(), asks };
    }
}

/// (`VICTORY_LEDGER`, `crate::ledger`) The title's bump allocators, as the
/// ledger hooks them: the general core (`rcx` the allocator, `edx` the size,
/// `r8d` the alignment; `rax` the block or 0 when the page is used up, and the
/// slow path takes a page and calls it again), the one aligned to 16 (`edx`
/// the size), and their entries (`add rcx, imm32; jmp core; int3 x4`, 16
/// aligned bytes each) with the core each goes to. All found by their bytes
/// (`fault-sites/re-constants-upload.md`: two entries go to the general core,
/// one to the other; nothing else enters them).
pub(crate) struct Allocators {
    pub(crate) core: usize,
    /// 0: not found.
    pub(crate) core16: usize,
    pub(crate) entries: Vec<(usize, usize)>,
}

pub(crate) fn allocators() -> Option<Allocators> {
    let (start, end) = crate::loadmeter::title_range();
    let s = slots()?;
    let core = find_core(start, end, s.base)?;
    let core16 = find_core16(start, end, s.base).unwrap_or(0);
    let mut entries: Vec<(usize, usize)> = find_entries(start, end, core).into_iter().map(|(at, _)| (at, core)).collect();
    if core16 != 0 {
        entries.extend(find_entries(start, end, core16).into_iter().map(|(at, _)| (at, core16)));
    }
    Some(Allocators { core, core16, entries })
}

/// (Round 31, `VICTORY_TOLD_POOL_WRITERS` bit 1) A third allocator core of the same shape, not one of the pool's two:
/// 0x144d9f450, reached by the entry 0x144d9f410 (`add rcx, 0x12780; jmp core`; callers go through the thunk
/// 0x144d9f400 as `(allocator, size, align)`). It hands out the small records (0x18 bytes from 0x140188430, which links
/// them into a 0x58-stride table) that the re-bind probe found written in pool pages idle for the two cores' entries.
/// The core and its entries (by the entry pattern), or `None` if the bytes are not those.
pub(crate) fn third_core() -> Option<(usize, Vec<usize>)> {
    let (start, end) = crate::loadmeter::title_range();
    let entry = start + 0x4d9f410;
    if entry + 16 > end {
        return None;
    }
    // SAFETY: inside the title's mapped image (checked above), read only.
    let b = unsafe { std::slice::from_raw_parts(entry as *const u8, 12) };
    if b[..8] != [0x48, 0x81, 0xc1, 0x80, 0x27, 0x01, 0x00, 0xe9] {
        return None;
    }
    let core = (entry as i64 + 12 + i64::from(i32::from_le_bytes([b[8], b[9], b[10], b[11]]))) as usize;
    if core != start + 0x4d9f450 {
        return None;
    }
    let entries: Vec<usize> = find_entries(start, end, core).into_iter().map(|(at, _)| at).collect();
    (!entries.is_empty()).then_some((core, entries))
}

/// (`crate::ledger`, `verify`) The title's functions that write its own
/// CPU-only records into the pool (`fault-sites/re-constants-upload.md` 1.5,
/// 3): the two page-take cores, which write a 0x18-byte trailer at a new
/// page's end (`mov r15d, [rip+size]; mov [r14], rax; test rbx, rbx; jz;
/// lea r14, [r15+rax-0x18]`), and the two writers of 0x18-byte fence records
/// (`mov edx, 0x18; mov r8d, 8; call alloc; mov rbx, rax; sub rax, [rip+base]`).
/// Each as `[start, end)` from the image's function table, with what it is.
pub(crate) fn bookkeeping() -> Vec<(usize, usize, &'static str)> {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlLookupFunctionEntry;
    let (start, end) = crate::loadmeter::title_range();
    let Some(s) = slots() else { return Vec::new() };
    let mut hits: Vec<(usize, &'static str)> = Vec::new();
    for bytes in executable(start, end) {
        let at0 = bytes.as_ptr() as usize;
        for p in 0..bytes.len().saturating_sub(40) {
            let b = &bytes[p..p + 40];
            if b[..3] == [0x44, 0x8b, 0x3d]
                && b[7..13] == [0x49, 0x89, 0x06, 0x48, 0x85, 0xdb]
                && b[13] == 0x74
                && b[15..20] == [0x4d, 0x8d, 0x74, 0x07, 0xe8]
                && rip(at0 + p, 3, 7) == s.size
            {
                hits.push((at0 + p, "page take: trailer"));
            }
            if b[..12] == [0xba, 0x18, 0, 0, 0, 0x41, 0xb8, 0x08, 0, 0, 0, 0xe8]
                && b[16..22] == [0x48, 0x89, 0xc3, 0x48, 0x2b, 0x05]
                && rip(at0 + p, 22, 26) == s.base
            {
                hits.push((at0 + p, "fence record"));
            }
            // (`VICTORY_LEDGER_WIDE`) The deferred slab free (`fault-sites/re-ring-hooks-spec.md` 6.3):
            // the free-list link it writes into a freed slot's first dword is no GPU data.
            if b[..16] == [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x20, 0x8b, 0x05]
                && b[20..22] == [0x8b, 0x0d]
                && b[26..29] == [0x48, 0x8d, 0x15]
                && b[29 + 4..29 + 4 + 3] == [0x4c, 0x8d, 0x15]
                && (at0 + p) % 16 == 0
            {
                hits.push((at0 + p, "slab free link"));
            }
        }
    }
    hits.into_iter()
        .filter_map(|(at, what)| {
            let mut base = 0u64;
            // SAFETY: a query of the function table; `at` is code of the title's image.
            let f = unsafe { RtlLookupFunctionEntry(at as u64, &mut base, std::ptr::null_mut()) };
            // SAFETY: null, or the image's own entry.
            let f = unsafe { f.as_ref() }?;
            Some((base as usize + f.BeginAddress as usize, base as usize + f.EndAddress as usize, what))
        })
        .collect()
}

/// A byte pattern: two hex digits a byte, `??` any byte, apart by spaces.
fn parse(pattern: &str) -> Vec<Option<u8>> {
    pattern.split_whitespace().map(|t| if t == "??" { None } else { u8::from_str_radix(t, 16).ok() }).collect()
}

/// (`VICTORY_LEDGER_WIDE`) Where each of `patterns` lies in the title's code,
/// all of them in one pass over its executable sections (each pattern begins
/// with a known byte).
pub(crate) fn find_all(patterns: &[&str]) -> Vec<Vec<usize>> {
    let (start, end) = crate::loadmeter::title_range();
    let parsed: Vec<Vec<Option<u8>>> = patterns.iter().map(|p| parse(p)).collect();
    let mut found: Vec<Vec<usize>> = vec![Vec::new(); patterns.len()];
    if start == 0 {
        return found;
    }
    let mut by_first: Vec<Vec<usize>> = vec![Vec::new(); 256];
    for (k, pat) in parsed.iter().enumerate() {
        if let Some(Some(first)) = pat.first() {
            by_first[*first as usize].push(k);
        }
    }
    for bytes in executable(start, end) {
        let at0 = bytes.as_ptr() as usize;
        for p in 0..bytes.len() {
            for &k in &by_first[bytes[p] as usize] {
                let pat = &parsed[k];
                if p + pat.len() <= bytes.len() && pat.iter().zip(&bytes[p..]).all(|(want, got)| want.is_none_or(|w| w == *got)) {
                    found[k].push(at0 + p);
                }
            }
        }
    }
    found
}

/// (`VICTORY_LEDGER_WIDE`) Every `call rel32` in the title's code to one of
/// `targets`: (the call's address, its target).
pub(crate) fn calls_to(targets: &[usize]) -> Vec<(usize, usize)> {
    let (start, end) = crate::loadmeter::title_range();
    let mut found = Vec::new();
    if start == 0 || targets.is_empty() {
        return found;
    }
    for bytes in executable(start, end) {
        let at0 = bytes.as_ptr() as usize;
        for p in 0..bytes.len().saturating_sub(5) {
            if bytes[p] == 0xe8 {
                let t = rip(at0 + p, 1, 5);
                if targets.contains(&t) {
                    found.push((at0 + p, t));
                }
            }
        }
    }
    found
}

/// (`VICTORY_LEDGER_WIDE`) The `call rel32` at `at` calls `to` instead. Its
/// operand must lie in one 16-aligned slot, which is replaced in one store.
pub(crate) fn redirect_call(at: usize, to: usize) -> bool {
    let Ok(rel) = i32::try_from(to as i64 - (at as i64 + 5)) else {
        return false;
    };
    let slot = (at + 1) & !15;
    if (at + 4) & !15 != slot {
        return false;
    }
    // SAFETY: the title's code: the 16 aligned bytes holding the call's operand.
    let mut patch = unsafe { (slot as *const [u8; 16]).read() };
    // SAFETY: as above; the byte before the operand.
    if unsafe { (at as *const u8).read() } != 0xe8 {
        return false;
    }
    let was = patch;
    let o = at + 1 - slot;
    patch[o..o + 4].copy_from_slice(&rel.to_le_bytes());
    // SAFETY: only the call's operand changes, to code that calls what it called.
    unsafe { replace16(slot, was, patch) }
}

/// (`VICTORY_LEDGER_WIDE`) The 16-aligned function at `at` begins with `jmp to`
/// in place of its first instruction, `first` bytes long (at least 5), which
/// `to` does in its stead before it jumps back behind it.
pub(crate) fn entry_jump(at: usize, first: usize, to: usize) -> bool {
    let Ok(rel) = i32::try_from(to as i64 - (at as i64 + 5)) else {
        return false;
    };
    if at % 16 != 0 || !(5..=16).contains(&first) {
        return false;
    }
    // SAFETY: the title's code, 16 aligned bytes at a function's start.
    let mut patch = unsafe { (at as *const [u8; 16]).read() };
    let was = patch;
    patch[0] = 0xe9;
    patch[1..5].copy_from_slice(&rel.to_le_bytes());
    for b in &mut patch[5..first] {
        *b = 0xcc;
    }
    // SAFETY: as above: the first instruction becomes a jump to code that does it.
    unsafe { replace16(at, was, patch) }
}

/// (Round 15, `VICTORY_TOLD_VIEWS`) As [`entry_jump`], at any `at` whose `first` bytes (whole instructions, 5 to
/// 16) lie inside one 16-aligned chunk: `jmp to` and `int3`s, the chunk written at once. False (nothing written) if
/// they do not fit, the jump does not reach, or the chunk changed.
pub(crate) fn jump_at(at: usize, first: usize, to: usize) -> bool {
    let Ok(rel) = i32::try_from(to as i64 - (at as i64 + 5)) else {
        return false;
    };
    let (chunk, off) = (at & !15, at & 15);
    if !(5..=16).contains(&first) || off + first > 16 {
        return false;
    }
    // SAFETY: the title's code, the 16 aligned bytes holding the instructions found.
    let mut patch = unsafe { (chunk as *const [u8; 16]).read() };
    let was = patch;
    patch[off] = 0xe9;
    patch[off + 1..off + 5].copy_from_slice(&rel.to_le_bytes());
    for b in &mut patch[off + 5..off + first] {
        *b = 0xcc;
    }
    // SAFETY: as above: those instructions become a jump to code that does their work.
    unsafe { replace16(chunk, was, patch) }
}

fn executable(start: usize, end: usize) -> Vec<&'static [u8]> {
    // SAFETY: the title's mapped PE headers; executable sections are committed whole.
    unsafe {
        let lfanew = ((start + 0x3c) as *const u32).read_unaligned() as usize;
        let nt = start + lfanew;
        let n = ((nt + 6) as *const u16).read_unaligned() as usize;
        let opt = ((nt + 20) as *const u16).read_unaligned() as usize;
        let first = nt + 24 + opt;
        (0..n)
            .filter_map(|i| {
                let s = first + 40 * i;
                let vsize = ((s + 8) as *const u32).read_unaligned() as usize;
                let va = ((s + 12) as *const u32).read_unaligned() as usize;
                let flags = ((s + 36) as *const u32).read_unaligned();
                (flags & 0x2000_0000 != 0 && start + va + vsize <= end)
                    .then(|| std::slice::from_raw_parts((start + va) as *const u8, vsize))
            })
            .collect()
    }
}

/// `mov r10, [rcx+0x90]; mov r11, [rip+base]; mov eax, edx; mov r9d, [rcx+0x98]; dec r8d`.
fn find_core(start: usize, end: usize, base_slot: usize) -> Option<usize> {
    const HEAD: [u8; 10] = [0x4c, 0x8b, 0x91, 0x90, 0, 0, 0, 0x4c, 0x8b, 0x1d];
    const TAIL: [u8; 12] = [0x89, 0xd0, 0x44, 0x8b, 0x89, 0x98, 0, 0, 0, 0x41, 0xff, 0xc8];
    for bytes in executable(start, end) {
        let at0 = bytes.as_ptr() as usize;
        for p in 0..bytes.len().saturating_sub(26) {
            if bytes[p] == HEAD[0] && bytes[p..p + 10] == HEAD && bytes[p + 14..p + 26] == TAIL {
                let f = at0 + p;
                if rip(f, 10, 14) == base_slot {
                    return Some(f);
                }
            }
        }
    }
    None
}

/// The core aligned to 16: `mov r9, [rcx+0x90]; mov r10, [rip+base]; mov edx, edx;
/// mov r8d, [rcx+0x98]; add rdx, r10; mov rax, r9; sub rax, rdx; and rax, -16`.
fn find_core16(start: usize, end: usize, base_slot: usize) -> Option<usize> {
    const HEAD: [u8; 10] = [0x4c, 0x8b, 0x89, 0x90, 0, 0, 0, 0x4c, 0x8b, 0x15];
    const TAIL: [u8; 22] = [
        0x89, 0xd2, 0x44, 0x8b, 0x81, 0x98, 0, 0, 0, 0x4c, 0x01, 0xd2, 0x4c, 0x89, 0xc8, 0x48, 0x29, 0xd0, 0x48, 0x83, 0xe0, 0xf0,
    ];
    for bytes in executable(start, end) {
        let at0 = bytes.as_ptr() as usize;
        for p in 0..bytes.len().saturating_sub(36) {
            if bytes[p] == HEAD[0] && bytes[p..p + 10] == HEAD && bytes[p + 14..p + 36] == TAIL {
                let f = at0 + p;
                if rip(f, 10, 14) == base_slot {
                    return Some(f);
                }
            }
        }
    }
    None
}

/// `add rcx, imm32; jmp core; int3 x4` at 16 aligned bytes: (address, imm32).
fn find_entries(start: usize, end: usize, core: usize) -> Vec<(usize, u32)> {
    let mut found = Vec::new();
    for bytes in executable(start, end) {
        let at0 = bytes.as_ptr() as usize;
        let mut p = (16 - at0 % 16) % 16;
        while p + 16 <= bytes.len() {
            let b = &bytes[p..p + 16];
            if b[..3] == [0x48, 0x81, 0xc1] && b[7] == 0xe9 && b[12..] == [0xcc; 4] && rip(at0 + p, 8, 12) == core {
                found.push((at0 + p, u32::from_le_bytes([b[3], b[4], b[5], b[6]])));
            }
            p += 16;
        }
    }
    found
}

/// The stub for the entries of one core (run after the entry's `add rcx`, by
/// its `jmp`, so with a return address on the stack as for the core): it calls
/// the core with the registers as they came, and when the core gave a block
/// (`rax` not 0) calls `wrote(rax, size)` (the Windows x64 way: 32 bytes of
/// room above a 16-aligned stack), then returns the core's `rax`, every other
/// register as the core left it (the volatile ones too, and `xmm0`-`xmm5`), and
/// the stack as it came. Placed `at` bytes into a page whose next page holds
/// eight-byte words, the core's address in word `core` and `wrote`'s in word
/// `wrote`.
///
/// Unwind codes for it: [`STUB_UNWIND`]. Disassembled and checked when written
/// (`fault-sites/ledger-implementation-notes.md`).
pub(crate) fn make_stub(at: usize, core: usize, wrote: usize) -> Vec<u8> {
    // stub-bytes-begin: alloc
    let mut code: Vec<u8> = vec![
        0x48, 0x81, 0xec, 0xc8, 0x00, 0x00, 0x00, // 00 sub rsp, 0xc8
        0x48, 0x89, 0x54, 0x24, 0x20, // 07 mov [rsp+0x20], rdx (the size)
        0xff, 0x15, 0, 0, 0, 0, // 0c call [rip+core]
        0x48, 0x89, 0x44, 0x24, 0x28, // 12 mov [rsp+0x28], rax
        0x48, 0x85, 0xc0, // 17 test rax, rax
        0x0f, 0x84, 0xa2, 0x00, 0x00, 0x00, // 1a jz 0xc2
        0x48, 0x89, 0x4c, 0x24, 0x30, // 20 mov [rsp+0x30], rcx
        0x48, 0x89, 0x54, 0x24, 0x38, // 25 mov [rsp+0x38], rdx
        0x4c, 0x89, 0x44, 0x24, 0x40, // 2a mov [rsp+0x40], r8
        0x4c, 0x89, 0x4c, 0x24, 0x48, // 2f mov [rsp+0x48], r9
        0x4c, 0x89, 0x54, 0x24, 0x50, // 34 mov [rsp+0x50], r10
        0x4c, 0x89, 0x5c, 0x24, 0x58, // 39 mov [rsp+0x58], r11
        0x0f, 0x11, 0x44, 0x24, 0x60, // 3e movups [rsp+0x60], xmm0
        0x0f, 0x11, 0x4c, 0x24, 0x70, // 43 movups [rsp+0x70], xmm1
        0x0f, 0x11, 0x94, 0x24, 0x80, 0x00, 0x00, 0x00, // 48 movups [rsp+0x80], xmm2
        0x0f, 0x11, 0x9c, 0x24, 0x90, 0x00, 0x00, 0x00, // 50 movups [rsp+0x90], xmm3
        0x0f, 0x11, 0xa4, 0x24, 0xa0, 0x00, 0x00, 0x00, // 58 movups [rsp+0xa0], xmm4
        0x0f, 0x11, 0xac, 0x24, 0xb0, 0x00, 0x00, 0x00, // 60 movups [rsp+0xb0], xmm5
        0x48, 0x89, 0xc1, // 68 mov rcx, rax
        0x8b, 0x54, 0x24, 0x20, // 6b mov edx, [rsp+0x20]
        0xff, 0x15, 0, 0, 0, 0, // 6f call [rip+wrote]
        0x48, 0x8b, 0x4c, 0x24, 0x30, // 75 mov rcx, [rsp+0x30]
        0x48, 0x8b, 0x54, 0x24, 0x38, // 7a mov rdx, [rsp+0x38]
        0x4c, 0x8b, 0x44, 0x24, 0x40, // 7f mov r8, [rsp+0x40]
        0x4c, 0x8b, 0x4c, 0x24, 0x48, // 84 mov r9, [rsp+0x48]
        0x4c, 0x8b, 0x54, 0x24, 0x50, // 89 mov r10, [rsp+0x50]
        0x4c, 0x8b, 0x5c, 0x24, 0x58, // 8e mov r11, [rsp+0x58]
        0x0f, 0x10, 0x44, 0x24, 0x60, // 93 movups xmm0, [rsp+0x60]
        0x0f, 0x10, 0x4c, 0x24, 0x70, // 98 movups xmm1, [rsp+0x70]
        0x0f, 0x10, 0x94, 0x24, 0x80, 0x00, 0x00, 0x00, // 9d movups xmm2, [rsp+0x80]
        0x0f, 0x10, 0x9c, 0x24, 0x90, 0x00, 0x00, 0x00, // a5 movups xmm3, [rsp+0x90]
        0x0f, 0x10, 0xa4, 0x24, 0xa0, 0x00, 0x00, 0x00, // ad movups xmm4, [rsp+0xa0]
        0x0f, 0x10, 0xac, 0x24, 0xb0, 0x00, 0x00, 0x00, // b5 movups xmm5, [rsp+0xb0]
        0x48, 0x8b, 0x44, 0x24, 0x28, // bd mov rax, [rsp+0x28]
        0x48, 0x81, 0xc4, 0xc8, 0x00, 0x00, 0x00, // c2 add rsp, 0xc8
        0xc3, // c9 ret
    ];
    // stub-bytes-end
    // The two operands in the data page: (where the displacement is, where
    // the instruction ends, the word).
    for (disp, next, word) in [(0x0e, 0x12, core), (0x71, 0x75, wrote)] {
        let d = (STUB_PAGE + 8 * word) as i64 - (at + next) as i64;
        code[disp..disp + 4].copy_from_slice(&(d as i32).to_le_bytes());
    }
    code
}

/// [`make_stub`]'s unwind information (version 1, a prologue of 7 bytes, two
/// slots: `UWOP_ALLOC_LARGE` of 0xc8 bytes at offset 7).
pub(crate) const STUB_UNWIND: [u8; 8] = [0x01, 0x07, 0x02, 0x00, 0x07, 0x01, 0xc8 / 8, 0x00];

/// The bytes from a stub page's code to its words.
pub(crate) const STUB_PAGE: usize = 0x1000;

/// Two pages of our own within a jump's reach below the title's image
/// (`image`): the first for code, the second for its words.
pub(crate) fn stub_pages(image: usize) -> Option<usize> {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
    (1..0x4000usize).find_map(|k| {
        let want = image.checked_sub(k << 16)?;
        // SAFETY: a fresh allocation of our own at an address that was free.
        let at = unsafe { VirtualAlloc(want as _, 2 * STUB_PAGE, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) } as usize;
        (at != 0).then_some(at)
    })
}

/// The entry at `at` (from [`allocators`]) jumps to `to` instead of its core.
pub(crate) fn redirect(at: usize, to: usize) -> bool {
    let Ok(rel) = i32::try_from(to as i64 - (at as i64 + 12)) else {
        return false;
    };
    // SAFETY: the entry's 16 aligned bytes (checked by `find_entries`); only its jump's
    // offset changes, to code that calls the core the jump went to.
    let mut patch = unsafe { (at as *const [u8; 16]).read() };
    if patch[..3] != [0x48, 0x81, 0xc1] || patch[7] != 0xe9 {
        return false;
    }
    let was = patch;
    patch[8..12].copy_from_slice(&rel.to_le_bytes());
    // SAFETY: as above.
    unsafe { replace16(at, was, patch) }
}

/// The 16 aligned bytes at `at`, `was` as the patch was made from them, replaced in one store; false (and
/// nothing changed) if they are not `was` now (round 13, review 12: another patcher came between).
///
/// # Safety
/// `at` is 16 aligned code of the title's that `patch` does the work of.
unsafe fn replace16(at: usize, was: [u8; 16], patch: [u8; 16]) -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if at % 16 != 0 || !std::is_x86_feature_detected!("cmpxchg16b") {
        return false;
    }
    let word = at as *mut u128;
    let mut old = 0u32;
    // SAFETY: as the caller says; the page is made writable for the store and put back.
    unsafe {
        if VirtualProtect(word.cast(), 16, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        let was = u128::from_le_bytes(was);
        let there = std::arch::x86_64::cmpxchg16b(word, was, u128::from_le_bytes(patch), SeqCst, SeqCst);
        VirtualProtect(word.cast(), 16, old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), word.cast(), 16);
        there == was
    }
}
