//! (Processor-budget investigation, diagnostics, measuring only) `VICTORY_JOB_METER=1`: what the title's job
//! workers do with their time.
//!
//! The worker loop 0x14221c1f0 (`ghidra\out\0x14221c1f0.c`): pop a job (0x144d9d9f0, called at 0x14221c25c, at
//! 0x14221c38a for the second pool and at 0x14221c3a0 after the worker marked itself idle), run it (`call [rbx]` at
//! 0x14221c29a); a job that returns false is not done and goes back in a queue one level lower (0x144da41a0 at
//! 0x14221c34a, `rdx` = the job) to be popped again: a poll. A finished job may hand one ready dependant straight to
//! the same worker (0x14221c331, no pop): such a job is counted with the one before it. A finished job releases its dependants and asks for wake-ups (0x144da4200 at 0x14221c36b).
//! With nothing to pop the worker sleeps on its own auto-reset event (`WaitForSingleObject(INFINITE)` through
//! 0x1401784d0 at 0x14221c3bd) until 0x144da4240 sets it.
//!
//! Hooked (call-site redirects; the title runs the same code): the three pops (before: the previous job is done;
//! after: which job, by its function), the requeue (a poll, timed from its pop), the sleep (timed) and the wake
//! request. Times are the time-stamp counter's (wall time on the worker, preemption included). Counts go to
//! `victory_gpu::threadmeter::JOB`, written in the thread meter's window.

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use victory_gpu::threadmeter::{JOB, JobCounts};
use victory_loader::callhook::{self, Regs};

const PREFERRED: usize = 0x1_4000_0000;
const POP: usize = 0x144d9d9f0 - PREFERRED;
const POP_SITES: [usize; 3] = [0x14221c25c - PREFERRED, 0x14221c38a - PREFERRED, 0x14221c3a0 - PREFERRED];
const REQUEUE_SITE: usize = 0x14221c34a - PREFERRED;
const REQUEUE: usize = 0x144da41a0 - PREFERRED;
const SLEEP_SITE: usize = 0x14221c3bd - PREFERRED;
const SLEEP: usize = 0x1401784d0 - PREFERRED;
const WAKE_SITE: usize = 0x14221c36b - PREFERRED;
const WAKE: usize = 0x144da4200 - PREFERRED;

static BASE: AtomicUsize = AtomicUsize::new(0);
static POP_AFTER: AtomicUsize = AtomicUsize::new(0);
static SLEEP_AFTER: AtomicUsize = AtomicUsize::new(0);

struct Me {
    c: Arc<JobCounts>,
    /// The running job's function (0: none) and when it was popped.
    job: Cell<u64>,
    t0: Cell<u64>,
    pop_ret: Cell<u64>,
    sleep_ret: Cell<u64>,
    slept: Cell<u64>,
}

thread_local! {
    static ME: Me = Me {
        c: JOB.register(),
        job: Cell::new(0),
        t0: Cell::new(0),
        pop_ret: Cell::new(0),
        sleep_ret: Cell::new(0),
        slept: Cell::new(0),
    };
}

fn now() -> u64 {
    // SAFETY: rdtsc has no preconditions.
    #[allow(unused_unsafe)]
    unsafe {
        core::arch::x86_64::_rdtsc()
    }
}

fn key(f: u64) -> u64 {
    let base = BASE.load(Relaxed) as u64;
    if f >= base && f < base + 0x1000_0000 { f - base } else { f }
}

/// A job that was running is done (it was not queued again).
fn finish(me: &Me, t: u64) {
    let f = me.job.replace(0);
    if f != 0 {
        let dt = t.wrapping_sub(me.t0.get());
        me.c.done.fetch_add(1, Relaxed);
        me.c.done_ticks.fetch_add(dt, Relaxed);
        JOB.done_by.add(key(f), 1, dt);
    }
}

unsafe extern "C" fn pop_called(regs: *mut Regs) {
    // SAFETY: the thunk's saved registers.
    let regs = unsafe { &mut *regs };
    let t = now();
    ME.with(|me| {
        finish(me, t);
        me.pop_ret.set(regs.ret);
    });
    regs.ret = POP_AFTER.load(Relaxed) as u64;
}

unsafe extern "C" fn pop_returned(rax: u64, slot: *mut u64) {
    let ret = ME.with(|me| {
        if rax == 0 {
            me.c.empty.fetch_add(1, Relaxed);
        } else {
            me.c.jobs.fetch_add(1, Relaxed);
            // SAFETY: a job record the title just popped; `+0` its function.
            me.job.set(unsafe { std::ptr::read_volatile(rax as *const u64) }.max(1));
            me.t0.set(now());
        }
        me.pop_ret.get()
    });
    // SAFETY: the stub's slot for the return address.
    unsafe { *slot = ret };
}

unsafe extern "C" fn requeue_called(regs: *mut Regs) {
    // SAFETY: the thunk's saved registers; rdx = the job being queued again.
    let regs = unsafe { &*regs };
    let t = now();
    // SAFETY: the job record (rdx), `+0` its function.
    let f = unsafe { std::ptr::read_volatile(regs.rdx as *const u64) };
    ME.with(|me| {
        let running = me.job.replace(0);
        let dt = t.wrapping_sub(me.t0.get());
        if running != 0 {
            me.c.polls.fetch_add(1, Relaxed);
            me.c.poll_ticks.fetch_add(dt, Relaxed);
            JOB.polls_by.add(key(f), 1, dt);
        }
    });
}

unsafe extern "C" fn sleep_called(regs: *mut Regs) {
    // SAFETY: the thunk's saved registers.
    let regs = unsafe { &mut *regs };
    let t = now();
    ME.with(|me| {
        finish(me, t);
        me.sleep_ret.set(regs.ret);
        me.slept.set(t);
    });
    regs.ret = SLEEP_AFTER.load(Relaxed) as u64;
}

unsafe extern "C" fn sleep_returned(_rax: u64, slot: *mut u64) {
    let ret = ME.with(|me| {
        me.c.sleeps.fetch_add(1, Relaxed);
        me.c.sleep_ticks.fetch_add(now().wrapping_sub(me.slept.get()), Relaxed);
        me.sleep_ret.get()
    });
    // SAFETY: the stub's slot for the return address.
    unsafe { *slot = ret };
}

unsafe extern "C" fn wake_called(_regs: *mut Regs) {
    ME.with(|me| me.c.wakes.fetch_add(1, Relaxed));
}

pub fn on() -> bool {
    std::env::var_os("VICTORY_JOB_METER").is_some_and(|v| v == "1")
}

/// Installs the hooks if `VICTORY_JOB_METER=1`.
///
/// # Safety
/// `base` is the title's mapped image, and no title code runs yet.
pub unsafe fn install(base: usize) {
    if !on() {
        return;
    }
    BASE.store(base, Relaxed);
    let (Ok(pop_after), Ok(sleep_after)) = (callhook::after_stub(pop_returned), callhook::after_stub(sleep_returned)) else {
        tracing::warn!("job meter: not installed: no stub");
        return;
    };
    POP_AFTER.store(pop_after, Relaxed);
    SLEEP_AFTER.store(sleep_after, Relaxed);
    let _ = victory_gpu::threadmeter::tsc_per_us();
    let mut hooked = 0;
    let mut sites: Vec<(usize, usize, callhook::Before)> = POP_SITES.iter().map(|&s| (s, POP, pop_called as callhook::Before)).collect();
    sites.push((REQUEUE_SITE, REQUEUE, requeue_called));
    sites.push((SLEEP_SITE, SLEEP, sleep_called));
    sites.push((WAKE_SITE, WAKE, wake_called));
    for (site, target, before) in sites {
        // SAFETY: the caller's promise; `redirect_call` checks each call's bytes.
        match unsafe { callhook::redirect_call(base + site, base + target, before) } {
            Ok(()) => hooked += 1,
            Err(e) => tracing::warn!(site = format_args!("{:#x}", site + PREFERRED), error = %e, "job meter: a site not hooked (another build?)"),
        }
    }
    tracing::info!(hooked, of = 6, "job meter: the title's job worker loop 0x14221c1f0 hooked: pops, requeues, sleeps, wakes (VICTORY_JOB_METER)");
}
