//! (`VICTORY_CB_PLACE`, engineer U2, the upload hooks' second class: `fault-sites/upload-hooks.md` 5) The title's
//! per-draw constants placed where a D3D12 constant view can name them, so they are bound in place instead of copied
//! a second time by the CPU ("fills").
//!
//! A console constant buffer needs a 16-byte base, a D3D12 CBV a 256-byte one. The title's constant uploaders ask its
//! page pool (pool C) for 16-byte aligned blocks, so nearly every constant the title binds is filled: copied by the
//! CPU into the list's upload memory at submission (17,400 a frame, 1.9 ms by the step meter in the city), although
//! pool C is told at its list's submission and pulled by the card already (`VICTORY_LEDGER_SUBMIT_TELL`,
//! `VICTORY_POOL_PULL`).
//!
//! The hook: at the 12 call sites of the pool's alloc+addref (0x144d9f3e0 arena A, 0x144e32420 arena B) whose
//! alignment argument is `mov r8d, 0x10` (found by `fault-sites/tools/up/cbsites.py`; every one of them, no other
//! site of those functions asks for 16), the immediate becomes 0x100. The pool's fast path aligns relative to its
//! base (`new = base + ((cursor - base - size) & ~(align - 1))`), which is page aligned: the block becomes 256-aligned
//! in title memory and in the pool's copy. Its size and contents do not change; the padding below it grows from 0-15
//! to 0-255 bytes, so the pool is used up faster (the title's `take_page` sleeps when no page is free: measured here).
//! The two changed bytes of each immediate are written in one atomic store where they share an aligned qword, else
//! the higher first (0x110 for a moment: still a valid, wider alignment), never 0.
//!
//! - unset or `0`: off.
//! - `verify`: the title's blocks 256-aligned; the layer binds them as today (the CPU fill), and every aligned
//!   constant of the pool also gets a card twin, copied out of the pool's copy in the list's prelude (round 28B's
//!   machinery, `host::cardfill`), compared with the fill when the list is reset: what binding in place would have
//!   read. Root views of the pool are kept on the fill too (today they bind in place when aligned). Lines every 5 s:
//!   aligned share, compared / same / DIFFERENT, and the pool's pages (taken a frame, the fewest free).
//! - `1`: the title's blocks 256-aligned; a constant of the pool aligned in its copy is bound on the copy (tables:
//!   `cardfill`'s aligned path; root views: the existing in-place path), refreshed as any bind of the pool; the rest
//!   keep the fill. Fail closed: no patch unless all 12 sites hold the expected bytes.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};

const PREFERRED: usize = 0x1_4000_0000;
/// The alignment immediates' static addresses (the 4 bytes of `mov r8d, imm32` after `41 B8`), and the call each
/// precedes: (immediate, call).
const SITES: [(usize, usize); 12] = [
    (0x1_4003_78df, 0x1_4003_78e5),
    (0x1_4004_c11f, 0x1_4004_c125),
    (0x1_404f_45a1, 0x1_404f_45a5),
    (0x1_4248_d6ef, 0x1_4248_d6f5),
    (0x1_4248_d79f, 0x1_4248_d7a5),
    (0x1_44d9_f225, 0x1_44d9_f22f),
    (0x1_44d9_f532, 0x1_44d9_f53b),
    (0x1_44e3_2367, 0x1_44e3_236e),
    (0x1_44e5_1ac7, 0x1_44e5_1ace),
    (0x1_44ee_cb65, 0x1_44ee_cb6f),
    (0x1_44ee_ccd2, 0x1_44ee_ccdb),
    (0x1_4555_e584, 0x1_4555_e58b),
];
/// The pool's alloc+addref, arena A and B.
const ALLOC_A: usize = 0x1_44d9_f3e0;
const ALLOC_B: usize = 0x1_44e3_2420;

const OFF: u8 = 0;
const ON: u8 = 1;
const VERIFY: u8 = 2;

fn asked() -> u8 {
    static ASKED: OnceLock<u8> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let v = match std::env::var("VICTORY_CB_PLACE").as_deref().map(str::trim) {
            Ok("verify") => VERIFY,
            Ok("1") => ON,
            _ => OFF,
        };
        if v != OFF {
            tracing::info!(mode = v, "constants at 256 (VICTORY_CB_PLACE, upload hooks U2 item 2; 1 on, 2 verify): asked");
        }
        v
    })
}

/// Whether the title's blocks are 256-aligned now (all 12 sites patched).
static PATCHED: AtomicBool = AtomicBool::new(false);

/// The mode in force: `asked()` once the sites are patched, else off.
#[inline]
fn mode() -> u8 {
    if PATCHED.load(Relaxed) { asked() } else { OFF }
}

#[inline]
pub(crate) fn on() -> bool {
    mode() == ON
}

#[inline]
pub(crate) fn verifying() -> bool {
    mode() == VERIFY
}

/// The pool's bounds `[a, b)` (0, 0 until known).
static POOL: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

/// Whether `[address, address + len)` lies in pool C.
#[inline]
pub(crate) fn in_pool(address: u64, len: u64) -> bool {
    let (a, b) = (POOL[0].load(Relaxed), POOL[1].load(Relaxed));
    b != 0 && address as usize >= a && (address + len) as usize <= b
}

/// (The ledger's drain, at submissions) Patches the sites once the title's image and the pool are known; then the
/// pool's pages, for the line.
pub(crate) fn at_drain() {
    if asked() == OFF {
        return;
    }
    static TRIED: AtomicBool = AtomicBool::new(false);
    if !TRIED.load(Relaxed) {
        let base = crate::loadmeter::title_range().0;
        let Some((pool, count, size, _)) = crate::pooltable::pool() else {
            return;
        };
        if base == 0 {
            return;
        }
        TRIED.store(true, Relaxed);
        POOL[0].store(pool, Relaxed);
        POOL[1].store(pool + count * size, Relaxed);
        if pool % 256 != 0 {
            tracing::warn!(pool = format_args!("{pool:#x}"), "VICTORY_CB_PLACE: the pool's base is not 256-aligned: off");
            return;
        }
        let ok = patch_all(base);
        PATCHED.store(ok, Relaxed);
        if ok {
            tracing::info!(
                mode = asked(),
                "VICTORY_CB_PLACE: the 12 constant uploaders' alignment 16 -> 256 (pool C at {pool:#x}, {count} pages of {size:#x})"
            );
        } else {
            tracing::warn!("VICTORY_CB_PLACE: the sites do not hold the expected bytes: nothing patched, off");
        }
    }
    if PATCHED.load(Relaxed) {
        pages();
    }
}

/// Every site checked first (`41 B8 10 00 00 00`, then a call of the pool's alloc+addref), then each patched.
fn patch_all(base: usize) -> bool {
    let at = |s: usize| s - PREFERRED + base;
    for &(imm, call) in &SITES {
        // SAFETY: the title's own code, mapped and readable.
        let (pre, c) = unsafe { (((at(imm) - 2) as *const [u8; 6]).read_unaligned(), (at(call) as *const [u8; 5]).read_unaligned()) };
        if pre != [0x41, 0xb8, 0x10, 0, 0, 0] || c[0] != 0xe8 {
            tracing::warn!(site = format_args!("{imm:#x}"), bytes = ?pre, "VICTORY_CB_PLACE: unexpected bytes");
            return false;
        }
        let rel = i32::from_le_bytes([c[1], c[2], c[3], c[4]]) as i64;
        let target = (at(call) as i64 + 5 + rel) as usize;
        if target != at(ALLOC_A) && target != at(ALLOC_B) {
            tracing::warn!(site = format_args!("{call:#x}"), "VICTORY_CB_PLACE: the call is not the pool's alloc+addref");
            return false;
        }
    }
    SITES.iter().all(|&(imm, _)| {
        // SAFETY: checked above: the immediate of a `mov r8d` in the title's code.
        unsafe { patch_imm(at(imm)) }
    })
}

/// The immediate at `p` from 0x10 to 0x100: bytes `p` 0x10 -> 0x00 and `p + 1` 0x00 -> 0x01.
///
/// # Safety
/// `p` is the immediate of a `mov r8d, 0x10` in the title's code.
unsafe fn patch_imm(p: usize) -> bool {
    use std::sync::atomic::{AtomicU8, AtomicU64 as A64, Ordering::SeqCst};
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let from = p & !7;
    let mut old = 0u32;
    // SAFETY: as the caller says; the pages are made writable for the stores and put back.
    unsafe {
        if VirtualProtect(from as _, 16, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        let ok = if p + 1 < from + 8 {
            // Both bytes in one aligned qword: one store.
            let word = &*(from as *const A64);
            let was = word.load(SeqCst);
            let k = (p - from) * 8;
            if (was >> k) & 0xffff != 0x0010 {
                false
            } else {
                let new = (was & !(0xffff << k)) | (0x0100 << k);
                word.compare_exchange(was, new, SeqCst, SeqCst).is_ok()
            }
        } else {
            // Across two qwords: the higher byte first (0x110 meanwhile), then the lower.
            let (lo, hi) = (&*(p as *const AtomicU8), &*((p + 1) as *const AtomicU8));
            hi.compare_exchange(0x00, 0x01, SeqCst, SeqCst).is_ok() && lo.compare_exchange(0x10, 0x00, SeqCst, SeqCst).is_ok()
        };
        VirtualProtect(from as _, 16, old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), from as _, 16);
        ok
    }
}

// ---- The pool's pages, at each submission's drain.

static PAGES: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const P_DRAINS: usize = 0;
const P_TAKEN_SUM: usize = 1;
const P_FEWEST_FREE: usize = 2;
const P_NEWLY: usize = 3;
static LAST_TAKEN: std::sync::Mutex<Vec<bool>> = std::sync::Mutex::new(Vec::new());

fn pages() {
    let Some((_, count, _, table)) = crate::pooltable::pool() else {
        return;
    };
    let mut last = LAST_TAKEN.lock().unwrap_or_else(|e| e.into_inner());
    last.resize(count, false);
    let (mut taken, mut newly) = (0u64, 0u64);
    for (i, was) in last.iter_mut().enumerate() {
        // SAFETY: `table` and `i` from `pooltable::pool`.
        let t = crate::pooltable::taken(unsafe { crate::pooltable::state(table, i) });
        taken += u64::from(t);
        newly += u64::from(t && !*was);
        *was = t;
    }
    let free = count as u64 - taken;
    PAGES[P_DRAINS].fetch_add(1, Relaxed);
    PAGES[P_TAKEN_SUM].fetch_add(taken, Relaxed);
    PAGES[P_NEWLY].fetch_add(newly, Relaxed);
    let _ = PAGES[P_FEWEST_FREE].fetch_update(Relaxed, Relaxed, |f| (f == 0 || free + 1 < f).then_some(free + 1));
}

// ---- Counters (the binds) and the line.

static N: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
/// Table constants of the pool seen, of them aligned.
pub(crate) const N_TABLE: usize = 0;
pub(crate) const N_TABLE_ALIGNED: usize = 1;
/// Root constant views of the pool seen, of them aligned.
pub(crate) const N_ROOT: usize = 2;
pub(crate) const N_ROOT_ALIGNED: usize = 3;
/// (`1`) Bound on the pool's copy; (verify) twinned.
pub(crate) const N_PLACED: usize = 4;
pub(crate) const N_TWINNED: usize = 5;
/// Table constants of the pool whose copy the card cannot name or copy out of (`cardfill::usable`).
pub(crate) const N_UNUSABLE: usize = 6;

#[inline]
pub(crate) fn count(i: usize) {
    N[i].fetch_add(1, Relaxed);
}

/// Every 5 s with the host's lines (`frames` since the last).
pub(crate) fn line(frames: f64) {
    if asked() == OFF {
        return;
    }
    let f = frames.max(1.0);
    let n: Vec<u64> = N.iter().map(|x| x.swap(0, Relaxed)).collect();
    let p: Vec<u64> = PAGES.iter().map(|x| x.swap(0, Relaxed)).collect();
    let (_, count, size, _) = crate::pooltable::pool().unwrap_or((0, 0, 0, 0));
    let (twin, same, differ, bytes) = crate::host::cardfill::pool_compares();
    tracing::info!(
        "constants at 256 (VICTORY_CB_PLACE, U2 item 2; mode {}, patched {}), per frame: pool constants in tables {:.0} (256-aligned in \
         their copy {:.0}; no usable copy {:.0}), root constant views {:.0} (aligned {:.0}); bound on the pool's copy {:.0}; verify: twinned {:.0}, compared {:.0}, \
         same {:.0}, DIFFERENT {:.2} ({} bytes over the 5 s); the pool's pages ({count} of {size:#x}): taken a frame {:.1}, in use \
         {:.0} on average at the submissions' drains, the FEWEST FREE {}",
        asked(),
        PATCHED.load(Relaxed),
        n[N_TABLE] as f64 / f,
        n[N_TABLE_ALIGNED] as f64 / f,
        n[N_UNUSABLE] as f64 / f,
        n[N_ROOT] as f64 / f,
        n[N_ROOT_ALIGNED] as f64 / f,
        n[N_PLACED] as f64 / f,
        n[N_TWINNED] as f64 / f,
        twin as f64 / f,
        same as f64 / f,
        differ as f64 / f,
        bytes,
        p[P_NEWLY] as f64 / f,
        p[P_TAKEN_SUM] as f64 / p[P_DRAINS].max(1) as f64,
        p[P_FEWEST_FREE].saturating_sub(1),
    );
}
