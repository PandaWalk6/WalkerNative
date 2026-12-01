//! (Round 32, `VICTORY_TOLD_WC_SLOTS=1`, default off; diagnostics builds may name it in `VICTORY_AB`) The 0x2e000-byte
//! wc buffer of 128 records of 0x5c0 bytes (the told check's intermittent wc difference, rounds 31-32), told at the
//! write instead of only at the frame end's unlock:
//! - 0x14501ea20 (frame start, its one caller 0x140164474) locks two buffers with the generic lock and keeps their
//!   records as globals all frame: B (record 0x14ab1a6c8: `+0` the pointer, `+0x18` the bytes) and A (record
//!   0x14ab1a688, an index table it fills with 0xff, 6000 bytes); then rewrites every record of B from `+0xa0` (a fresh
//!   random u32 at `+0xa8`, -1s, 1.0 vectors, a 0x400 memset);
//! - 0x1403aef50 (cl = the slot, < 0x80; called from 0x1403ae4f1, 0x1435b4464, 0x144eeb434) has 0x1403afa00 fill that
//!   slot's record `[B] + slot*0x5c0` (and A's entries for it);
//! - 0x14527ace0 (frame end) unlocks both: the only tell before this round.
//!
//! Each call site's `call` is redirected (its operand only) to a copy stub of `ledger::copy_stub_words`' bytes (bounds
//! the whole address space, so every call is called through) on a page of our own: the function runs as it was called,
//! then [`after_start`] / [`after_slot`] tell what it wrote (`told::SRC_HOOK`, after the bytes: wc's mode 2 asks those
//! blocks at the next drain). Each site is checked by its bytes (a `call` to the expected function) or left out.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;

const PREFERRED: usize = 0x1_4000_0000;
const NAME: &str = "VICTORY_TOLD_WC_SLOTS";
const REC_B: usize = 0x1_4ab1_a6c8;
const REC_A: usize = 0x1_4ab1_a688;
const A_BYTES: usize = 6000;

fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var(NAME).is_ok_and(|v| v.trim() == "1") || super::ab_bit(NAME).is_some())
}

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

/// Calls and bytes told: after 0x14501ea20, after 0x1403aef50.
static N: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static HOOKED: AtomicU64 = AtomicU64::new(0);

fn image() -> usize {
    crate::loadmeter::title_range().0
}

/// The record's pointer and bytes (`+0x18`, as the unlock hook reads it), the bytes at most 16 MiB.
fn record(rec: usize) -> (usize, usize) {
    // SAFETY: a global of the title's image (its lock record), read as the unlock hook reads its records.
    unsafe { ((rec as *const usize).read_volatile(), ((rec + 0x18) as *const u32).read_volatile() as usize) }
}

fn tell(at: usize, len: usize, k: usize) {
    if at == 0 || len == 0 || len > 16 << 20 {
        return;
    }
    N[2 * k].fetch_add(1, Relaxed);
    N[2 * k + 1].fetch_add(len as u64, Relaxed);
    super::told::tell(at, len, super::told::SRC_HOOK);
}

/// (After 0x14501ea20) Both buffers as locked and filled.
extern "system" fn after_start(_: usize, _: usize) {
    let _ = std::panic::catch_unwind(|| {
        if !live() {
            return;
        }
        let g = image() - PREFERRED;
        let (b, n) = record(g + REC_B);
        tell(b, n, 0);
        let (a, _) = record(g + REC_A);
        tell(a, A_BYTES, 0);
    });
}

/// (After 0x1403aef50, `rcx` its slot as it was called) The slot's record, and A.
extern "system" fn after_slot(rcx: usize, _: usize) {
    let _ = std::panic::catch_unwind(|| {
        let slot = rcx as u8;
        if !live() || slot >= 0x80 {
            return;
        }
        let g = image() - PREFERRED;
        let (b, n) = record(g + REC_B);
        if b != 0 && (usize::from(slot) + 1) * 0x5c0 <= n {
            tell(b + usize::from(slot) * 0x5c0, 0x5c0, 1);
        }
        let (a, _) = record(g + REC_A);
        tell(a, A_BYTES, 1);
    });
}

static TRIED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// (Each submission's drain) Hooked once the image is known; the meter.
pub(super) fn at_drain() {
    if !asked() {
        return;
    }
    if !TRIED.load(Relaxed) && image() != 0 {
        TRIED.store(true, Relaxed);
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
        "told wc slots (VICTORY_TOLD_WC_SLOTS=1, round 32), per frame: call sites hooked {} of 4; after 0x14501ea20 {:.1} \
         tells ({:.0} KiB), after 0x1403aef50 {:.1} ({:.0} KiB)",
        HOOKED.load(Relaxed),
        v[0] as f64 / frames,
        v[1] as f64 / 1024.0 / frames,
        v[2] as f64 / frames,
        v[3] as f64 / 1024.0 / frames,
    );
}

fn install() {
    use windows_sys::Win32::System::Diagnostics::Debug::{FlushInstructionCache, IMAGE_RUNTIME_FUNCTION_ENTRY, RtlAddFunctionTable};
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let image = image();
    let g = image - PREFERRED;
    // (stub, the function called, its call sites, the Rust side)
    type After = extern "system" fn(usize, usize);
    let stubs: [(usize, usize, &[usize], After); 2] = [
        (0x000, 0x1_4501_ea20, &[0x1_4016_4474], after_start),
        (0x080, 0x1_403a_ef50, &[0x1_403a_e4f1, 0x1_435b_4464, 0x1_44ee_b434], after_slot),
    ];
    let Some(page) = crate::pooltable::stub_pages(image) else {
        tracing::warn!("told wc slots: no memory for the stubs near the title's image: not hooked");
        return;
    };
    let words = page + crate::pooltable::STUB_PAGE;
    // Words: 0 lo (0), 1 hi (all), then per stub its function and its Rust side.
    const W_LO: usize = 0;
    const W_HI: usize = 1;
    const UNWIND_AT: usize = 0x800;
    const TABLE_AT: usize = 0x900;
    let mut code = vec![0xccu8; crate::pooltable::STUB_PAGE];
    let mut table: Vec<IMAGE_RUNTIME_FUNCTION_ENTRY> = Vec::new();
    // SAFETY: the words of the read-write page `stub_pages` just made.
    unsafe {
        ((words + 8 * W_LO) as *mut u64).write(0);
        ((words + 8 * W_HI) as *mut u64).write(u64::MAX);
    }
    let mut sites: Vec<(usize, usize)> = Vec::new();
    for (k, &(at, func, calls, after)) in stubs.iter().enumerate() {
        let (real_w, after_w) = (2 + 2 * k, 3 + 2 * k);
        // SAFETY: as above.
        unsafe {
            ((words + 8 * real_w) as *mut u64).write((g + func) as u64);
            ((words + 8 * after_w) as *mut u64).write(after as usize as u64);
        }
        let stub = super::copy_stub_words(at, real_w, W_LO, W_HI, after_w);
        code[at..at + stub.len()].copy_from_slice(&stub);
        code[UNWIND_AT + 8 * k..UNWIND_AT + 8 * k + 8].copy_from_slice(&super::COPY_UNWIND);
        let mut f = IMAGE_RUNTIME_FUNCTION_ENTRY { BeginAddress: at as u32, EndAddress: (at + stub.len()) as u32, ..Default::default() };
        f.Anonymous.UnwindInfoAddress = (UNWIND_AT + 8 * k) as u32;
        table.push(f);
        for &c in calls {
            let site = g + c;
            // SAFETY: the title's code: a call instruction's 5 bytes at the site expected.
            let ok = unsafe {
                (site as *const u8).read() == 0xe8 && site.wrapping_add(5).wrapping_add_signed((((site + 1) as *const i32).read_unaligned()) as isize) == g + func
            };
            if ok {
                sites.push((site, page + at));
            } else {
                tracing::warn!(site = format_args!("{c:#x}"), "told wc slots: a call site's bytes are not a call of the expected function: left out");
            }
        }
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
        tracing::warn!("told wc slots: the stubs' page could not be made executable: not hooked");
        return;
    }
    for (site, to) in sites {
        let hooked = crate::pooltable::redirect_call(site, to);
        if hooked {
            HOOKED.fetch_add(1, Relaxed);
        }
        tracing::info!(
            site = format_args!("+{:#x}", site - image),
            hooked,
            "told wc slots (VICTORY_TOLD_WC_SLOTS=1, round 32): a call site redirected through a copy stub: the 0x2e000 wc \
             buffer (and its index table) told after the function's writes"
        );
    }
}
