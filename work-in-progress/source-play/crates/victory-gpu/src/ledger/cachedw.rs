//! (Round 32, `VICTORY_TOLD_CACHED_WRITERS=<bits>`, default 0; spec 28A2) The title's last untold writers of GPU-read
//! data in its cached GPU memory, told at their entry, before their bytes (`told::SRC_HOOK_BEFORE`: held a drain more,
//! so the drain after the writes takes them), each by an entry stub of `told::entry_stub`'s template on a page of our
//! own near the image:
//! - bit 1: **0x144fe7080**, the 0x180-byte record (scaled 4x4 matrices; `rcx = base + i*0x180`, from 0x1439d9bb0):
//!   `[rcx, rcx + 0x180)`;
//! - bit 2: **0x140e81c80**, the lock-free pool's reset of its entries (stores 0x140e81eba/ec6/ee3): every record of
//!   the table `[0x1476b23b8]` (0x80 bytes each, their number the word at 0x1476b23c0), its four arrays (`[+0]` 8 bytes,
//!   `[+0x20]` 0x20, `[+0x30]` and `[+0x40]` 4 bytes an entry; the entries the word at `+8`);
//! - bit 4: **0x1401aa7f0** (its store 0x1401ab400, `vmovss [rsi + r15 + 0x10]`): the table `[0x1499aaab8]`, 0x70
//!   bytes a record, their number the dword at 0x1499aaab4.
//!
//! Each is found by its bytes (once, at the address expected from the image's base) or left out (warning). The
//! addresses of the globals are the preferred base's, moved by the image's base. Line at install: "told cached writers
//! (VICTORY_TOLD_CACHED_WRITERS, round 32): ... hooked"; every 5 s with the cached class's own lines: the tells a frame.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;

const PREFERRED: usize = 0x1_4000_0000;

const NAME: &str = "VICTORY_TOLD_CACHED_WRITERS";

/// (Round 32, item 2b) `VICTORY_TOLD_DYN_VERTS=1` (default off; may be named in `VICTORY_AB`): the dynamic-vertex
/// sub-allocator 0x14517a290 (82 call sites; rcx = the list context, edx = count, r8d = stride): its sub-blocks of the
/// cached block `[ctx+0x126b0]` (stride `[ctx+0x126d8]`, elements used `[ctx+0x126dc]`, room `[ctx+0x126a0]`) pass no
/// hooked allocator after the block's own allocation. Told at its entry as the pool cores' blocks are
/// (`victory_ledger_wrote`: the submit tell's window), the sub-block computed as the function will: `block + stride *
/// used`, `count * stride` bytes, when it fits; else the function takes a new block through the hooked core (told there).
const DYN: &str = "VICTORY_TOLD_DYN_VERTS";

/// The switch's bits (0: off); in a `VICTORY_AB` list with no value of its own: all three. Bit 8: [`DYN`].
fn bits() -> u32 {
    static B: OnceLock<u32> = OnceLock::new();
    *B.get_or_init(|| {
        let cached = match std::env::var(NAME).ok().and_then(|v| v.trim().parse::<u32>().ok()) {
            Some(b) => b & 7,
            None if super::ab_bit(NAME).is_some() => 7,
            None => 0,
        };
        let dyn_verts = std::env::var(DYN).is_ok_and(|v| v.trim() == "1") || super::ab_bit(DYN).is_some();
        cached | if dyn_verts { 8 } else { 0 }
    })
}

/// Whether this phase tells the dynamic vertices ([`DYN`] in a `VICTORY_AB` list).
#[inline]
fn dyn_live() -> bool {
    static BIT: OnceLock<Option<u32>> = OnceLock::new();
    let Some(_bit) = *BIT.get_or_init(|| super::ab_bit(DYN)) else {
        return true;
    };
    #[cfg(feature = "diagnostics")]
    {
        crate::ab::on(_bit)
    }
    #[cfg(not(feature = "diagnostics"))]
    {
        true
    }
}

/// (0x14517a290's entry) The sub-block it is about to hand out of its cached block.
extern "system" fn verts_told(ctx: usize, count: usize, stride: usize, _: usize) {
    let _ = std::panic::catch_unwind(|| {
        let (count, stride) = (count as u32 as usize, stride as u32 as usize);
        if ctx == 0 || count == 0 || stride == 0 || !dyn_live() {
            return;
        }
        // SAFETY: the list context the title passes (its fields read as the function reads them, on its thread).
        unsafe {
            let block: usize = read(ctx + 0x126b0);
            let (have, used, room) = (read::<u32>(ctx + 0x126d8) as usize, read::<u32>(ctx + 0x126dc) as usize, read::<u32>(ctx + 0x126a0) as usize);
            if block == 0 || have != stride || used + count > room {
                N[7].fetch_add(1, Relaxed);
                return;
            }
            let (at, len) = (block + stride * used, count * stride);
            N[6].fetch_add(1, Relaxed);
            N[8].fetch_add(len as u64, Relaxed);
            super::victory_ledger_wrote(at, len);
        }
    });
}

/// Whether this phase tells (the hooks stay in; an OFF phase of a `VICTORY_AB` list tells nothing).
#[inline]
fn live() -> bool {
    static BIT: OnceLock<Option<u32>> = OnceLock::new();
    let Some(_bit) = *BIT.get_or_init(|| super::ab_bit(NAME)) else {
        return true;
    };
    #[cfg(feature = "diagnostics")]
    {
        crate::ab::on(_bit)
    }
    #[cfg(not(feature = "diagnostics"))]
    {
        true
    }
}

/// Tells (calls, bytes) by hook; 6-8: the dynamic vertices' sub-blocks told, new blocks (left to the core), bytes.
static N: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];

/// # Safety
/// `at` is readable memory holding a `T` (the title's globals and tables, read as the title reads them).
unsafe fn read<T: Copy>(at: usize) -> T {
    // SAFETY: as the caller says.
    unsafe { (at as *const T).read_unaligned() }
}

fn image() -> usize {
    crate::loadmeter::title_range().0
}

fn tell(at: usize, len: usize, k: usize) {
    if at == 0 || len == 0 || !live() {
        return;
    }
    N[2 * k].fetch_add(1, Relaxed);
    N[2 * k + 1].fetch_add(len as u64, Relaxed);
    super::told::tell(at, len, super::told::SRC_HOOK_BEFORE);
}

/// (0x144fe7080's entry) The record at `rcx`.
extern "system" fn record_told(rcx: usize, _: usize, _: usize, _: usize) {
    let _ = std::panic::catch_unwind(|| tell(rcx, 0x180, 0));
}

/// (0x140e81c80's entry) The pool table's arrays.
extern "system" fn pool_told(_: usize, _: usize, _: usize, _: usize) {
    let _ = std::panic::catch_unwind(|| {
        let g = image() - PREFERRED;
        // SAFETY: the title's globals (in its image) and the records they point at, read as 0x140e81c80 reads them.
        unsafe {
            let table: usize = read(g + 0x1_476b_23b8);
            let n = usize::from(read::<u16>(g + 0x1_476b_23c0));
            if table == 0 {
                return;
            }
            for i in 0..n.min(4096) {
                let rec = table + i * 0x80;
                let m = usize::from(read::<u16>(rec + 8));
                if m == 0 {
                    continue;
                }
                for (off, each) in [(0x00, 8), (0x20, 0x20), (0x30, 4), (0x40, 4)] {
                    tell(read::<usize>(rec + off), m * each, 1);
                }
            }
        }
    });
}

/// (0x1401aa7f0's entry) The 0x70-byte records' table.
extern "system" fn table_told(_: usize, _: usize, _: usize, _: usize) {
    let _ = std::panic::catch_unwind(|| {
        let g = image() - PREFERRED;
        // SAFETY: the title's globals (in its image), read as 0x1401aa7f0 reads them.
        unsafe {
            let table: usize = read(g + 0x1_499a_aab8);
            let n = read::<u32>(g + 0x1_499a_aab4) as usize;
            if table != 0 && n != 0 {
                tell(table, n.min(1 << 20) * 0x70, 2);
            }
        }
    });
}

static DONE: AtomicBool = AtomicBool::new(false);
static HOOKED: AtomicU64 = AtomicU64::new(0);

/// (Each submission's drain) Hooked once the title's image is known.
pub(super) fn at_drain() {
    if bits() == 0 {
        return;
    }
    if !DONE.load(Relaxed) {
        install();
    }
    meter();
}

fn meter() {
    static LAST: std::sync::Mutex<Option<(std::time::Instant, u64)>> = std::sync::Mutex::new(None);
    let frame = crate::frame::current();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let (since, f0) = *last.get_or_insert((std::time::Instant::now(), frame));
    if since.elapsed().as_secs() < 5 {
        return;
    }
    *last = Some((std::time::Instant::now(), frame));
    drop(last);
    let frames = frame.saturating_sub(f0).max(1) as f64;
    let v: Vec<u64> = N.iter().map(|n| n.swap(0, Relaxed)).collect();
    tracing::info!(
        "told cached writers (VICTORY_TOLD_CACHED_WRITERS={}, round 32), per frame: hooked {:#b}; the record 0x144fe7080 {:.1} tells \
         ({:.1} KiB), the pool reset 0x140e81c80 {:.1} ({:.1} KiB), the table 0x1401aa7f0 {:.1} ({:.1} KiB); (VICTORY_TOLD_DYN_VERTS, \
         bit 8) the dynamic vertices' sub-blocks {:.1} told ({:.1} KiB), {:.1} calls taking a new block (told by the core)",
        bits() & 7,
        HOOKED.load(Relaxed),
        v[0] as f64 / frames,
        v[1] as f64 / 1024.0 / frames,
        v[2] as f64 / frames,
        v[3] as f64 / 1024.0 / frames,
        v[4] as f64 / frames,
        v[5] as f64 / 1024.0 / frames,
        v[6] as f64 / frames,
        v[8] as f64 / 1024.0 / frames,
        v[7] as f64 / frames,
    );
}

/// The replayed first instructions' unwind information (after the stub's own frame is gone): their pushes as a
/// prologue that runs to the end of the stub's `push [resume]` (its `ret` is an epilogue), as Bink's in `told`.
const PUSH3: &[u8] = &[0x01, 6 + 6, 0x03, 0x00, 0x06, 0xd0, 0x04, 0xe0, 0x02, 0xf0, 0x00, 0x00];
const PUSH5: &[u8] = &[0x01, 7 + 6, 0x05, 0x00, 0x07, 0x30, 0x06, 0x70, 0x05, 0x60, 0x04, 0xe0, 0x02, 0xf0, 0x00, 0x00];

fn install() {
    use windows_sys::Win32::System::Diagnostics::Debug::{FlushInstructionCache, IMAGE_RUNTIME_FUNCTION_ENTRY, RtlAddFunctionTable};
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let image = image();
    if image == 0 || DONE.swap(true, Relaxed) {
        return;
    }
    type Told = extern "system" fn(usize, usize, usize, usize);
    // (bit, name, the function's address at the preferred base, its pattern, the whole instructions the jump replaces,
    // their replay's unwind information, the Rust side)
    let hooks: [(u32, &str, usize, &str, &[u8], &[u8], Told); 4] = [
        (
            1,
            "record 0x144fe7080",
            0x1_44fe_7080,
            "41 57 41 56 41 55 41 54 56 57 55 53 48 81 EC 68 01 00 00 C5 78 29 9C 24 50 01 00 00 C5 78 29 94 24 40 01 00 00 C5 78 29 8C 24 30 01 00 00 C5 78 29 84 24 20 01 00 00 C5 F8 29 BC 24 10 01 00 00 C5 F8 29 B4 24 00 01 00 00 4C 8B 1A 4C 8B 6A 10 48 8B 72 18 4D 89 C4 48 89 D3 48 89 CF 4C 89 5C",
            &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55],
            PUSH3,
            record_told,
        ),
        (
            2,
            "pool reset 0x140e81c80",
            0x1_40e8_1c80,
            "41 57 41 56 56 57 53 48 83 EC 30 8B 05 47 0A 83 06 49 BE 00 00 00 00 FF FF FF FF 49 BF 00 00 00 00 01 00 00 00 48 8D 35 3C 0A 83 06",
            &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53],
            PUSH5,
            pool_told,
        ),
        (
            4,
            "table 0x1401aa7f0",
            0x1_401a_a7f0,
            "41 57 41 56 41 55 41 54 56 57 55 53 48 81 EC 88 02 00 00 C5 78 29 BC 24 70 02 00 00 C5 78 29 B4 24 60 02 00 00 C5 78 29 AC 24 50 02 00 00 C5 78 29 A4 24 40 02 00 00 C5 78 29 9C 24 30 02 00 00 C5 78 29 94 24 20 02 00 00 C5 78 29 8C 24 10 02 00 00 C5 78 29 84 24 00 02 00 00 C5 F8 29 BC 24 F0 01 00 00 C5 F8 29 B4 24 E0 01 00 00 83 3D 50 02 80 09 00 0F 84 4A 11 00 00",
            &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55],
            PUSH3,
            table_told,
        ),
        (
            8,
            "dynamic vertices 0x14517a290",
            0x1_4517_a290,
            "41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 28 48 83 B9 B0 26 01 00 00 4C 8B 25 09 4F 46 02 4C 89 CB 44 89 C7 41 89 D6 48 89 CE 4C 8D B9 98 26",
            &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55],
            PUSH3,
            verts_told,
        ),
    ];
    let wanted: Vec<usize> = (0..hooks.len()).filter(|&k| bits() & hooks[k].0 != 0).collect();
    if wanted.is_empty() {
        return;
    }
    let hits = crate::pooltable::find_all(&hooks.iter().map(|h| h.3).collect::<Vec<_>>());
    let Some(page) = crate::pooltable::stub_pages(image) else {
        tracing::warn!("told cached writers: no memory for the entry stubs near the title's image: not hooked");
        return;
    };
    const UNWIND_AT: usize = 0x800;
    const TABLE_AT: usize = 0x900;
    const REPLAY_UNWIND_AT: usize = 0xa00;
    let words = page + crate::pooltable::STUB_PAGE;
    let mut code = vec![0xccu8; crate::pooltable::STUB_PAGE];
    let mut table: Vec<IMAGE_RUNTIME_FUNCTION_ENTRY> = Vec::new();
    let mut found: Vec<(usize, usize, usize, &str, u32)> = Vec::new();
    for &k in &wanted {
        let (bit, name, preferred, _, original, replay_unwind, told) = hooks[k];
        let expect = image + (preferred - PREFERRED);
        let at = if hits[k].len() == 1 { hits[k][0] } else { 0 };
        if at != expect || at % 16 != 0 {
            tracing::warn!(hook = name, hits = hits[k].len(), at = format_args!("{at:#x}"), expect = format_args!("{expect:#x}"), "told cached writers: a hook's bytes are not found once where expected: left out");
            continue;
        }
        let (stub_at, call_w, resume_w) = (0x100 * k, 2 * k, 2 * k + 1);
        // SAFETY: the words of the read-write page `stub_pages` just made.
        unsafe {
            ((words + 8 * call_w) as *mut u64).write(told as usize as u64);
            ((words + 8 * resume_w) as *mut u64).write((at + original.len()) as u64);
        }
        let stub = super::told::entry_stub(stub_at, call_w, resume_w, original, true);
        code[stub_at..stub_at + stub.len()].copy_from_slice(&stub);
        let info = UNWIND_AT + 8 * k;
        code[info..info + 8].copy_from_slice(&super::told::ENTRY_UNWIND);
        let mut f = IMAGE_RUNTIME_FUNCTION_ENTRY { BeginAddress: stub_at as u32, EndAddress: (stub_at + super::told::ENTRY_OWN) as u32, ..Default::default() };
        f.Anonymous.UnwindInfoAddress = info as u32;
        table.push(f);
        let replay = REPLAY_UNWIND_AT + 0x10 * k;
        code[replay..replay + replay_unwind.len()].copy_from_slice(replay_unwind);
        let mut g = IMAGE_RUNTIME_FUNCTION_ENTRY {
            BeginAddress: (stub_at + super::told::ENTRY_OWN) as u32,
            EndAddress: (stub_at + stub.len()) as u32,
            ..Default::default()
        };
        g.Anonymous.UnwindInfoAddress = replay as u32;
        table.push(g);
        found.push((at, original.len(), page + stub_at, name, bit));
    }
    if found.is_empty() {
        return;
    }
    // SAFETY: our page, read-write until the protection below; the table is plain data.
    let executable = unsafe {
        std::ptr::copy_nonoverlapping(table.as_ptr().cast::<u8>(), code.as_mut_ptr().add(TABLE_AT), table.len() * size_of::<IMAGE_RUNTIME_FUNCTION_ENTRY>());
        std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
        let mut old = 0u32;
        let ok = VirtualProtect(page as *const _, crate::pooltable::STUB_PAGE, PAGE_EXECUTE_READ, &mut old) != 0;
        FlushInstructionCache(GetCurrentProcess(), page as *const _, crate::pooltable::STUB_PAGE);
        ok && RtlAddFunctionTable((page + TABLE_AT) as *const IMAGE_RUNTIME_FUNCTION_ENTRY, table.len() as u32, page as u64)
    };
    if !executable {
        tracing::warn!("told cached writers: the stubs' page could not be made executable: not hooked");
        return;
    }
    for (at, first, stub, name, bit) in found {
        let hooked = crate::pooltable::entry_jump(at, first, stub);
        if hooked {
            HOOKED.fetch_or(u64::from(bit), Relaxed);
        }
        tracing::info!(
            hook = name,
            at = format_args!("+{:#x}", at - image),
            hooked,
            "told cached writers (VICTORY_TOLD_CACHED_WRITERS, round 32): an entry hook of the title's, told before its bytes \
             (held a drain more) into its cached GPU memory"
        );
    }
}
