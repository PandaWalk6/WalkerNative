//! (Serial-stages trace, `VICTORY_CRIT_TRACE`; diagnostics only) The title's frame-end wait for GPU token N-1, timed
//! from its call to its return on the render thread: the call at 0x1424747aa in the frame throttle 0x142474740
//! (`call 0x144fb0a50`, rcx = the token, dl = 1; `fault-sites\ghidra\ghidra-findings.md` Q3). Inside it the title
//! polls the token (MONITORX/MWAITX + `Sleep(0)`, `fault-sites\processor-budget.md` 3.2) until our layer has written
//! it. Installed only with the variable set; the call's bytes are checked first.

use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};

use victory_loader::callhook::{self, Regs};

const PREFERRED: usize = 0x1_4000_0000;
/// The call in the throttle, and what it calls (RVAs).
const SITE: usize = 0x0247_47aa;
const TARGET: usize = 0x04fb_0a50;

static AFTER: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Waits under way on this thread: the real return address, when it began, the token.
    static CALLS: RefCell<Vec<(u64, u64, u64)>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn entered(regs: *mut Regs) {
    // SAFETY: the thunk's saved registers; `ret` is the call's return address, which the stub takes.
    let regs = unsafe { &mut *regs };
    let t0 = victory_gpu::crittrace::ticks();
    CALLS.with(|c| c.borrow_mut().push((regs.ret, t0, regs.rcx)));
    regs.ret = AFTER.load(Ordering::Relaxed) as u64;
}

unsafe extern "C" fn returned(_rax: u64, slot: *mut u64) {
    let Some((ret, t0, token)) = CALLS.with(|c| c.borrow_mut().pop()) else {
        // Nowhere to return to: cannot happen (each stub return was pushed).
        std::process::abort();
    };
    // SAFETY: the stub's slot for the return address.
    unsafe { *slot = ret };
    victory_gpu::crittrace::stretch(victory_gpu::crittrace::k::TOKEN, t0, token, 0);
}

/// Installs the hook when `VICTORY_CRIT_TRACE` is set.
///
/// # Safety
/// `base` is the title's mapped image, and no title code runs yet.
pub unsafe fn install(base: usize) {
    if std::env::var_os("VICTORY_CRIT_TRACE").is_none_or(|v| v.is_empty() || v == "0") {
        return;
    }
    let stub = match callhook::after_stub(returned) {
        Ok(stub) => stub,
        Err(e) => {
            tracing::warn!(error = %e, "crit trace: no stub for the title's token wait; it is not timed");
            return;
        }
    };
    AFTER.store(stub, Ordering::Relaxed);
    // SAFETY: the caller's promise; `redirect_call` checks that the bytes are that call.
    match unsafe { callhook::redirect_call(base + SITE, base + TARGET, entered) } {
        Ok(()) => tracing::info!(at = format_args!("{:#x}", PREFERRED + SITE), "crit trace: the title's frame-end token wait is timed (VICTORY_CRIT_TRACE)"),
        Err(e) => tracing::warn!(error = %e, "crit trace: the title's token wait is not timed (the bytes differ: another build?)"),
    }
}
