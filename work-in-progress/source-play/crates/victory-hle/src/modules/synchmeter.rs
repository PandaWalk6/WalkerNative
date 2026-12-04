//! (Processor-budget investigation, diagnostics, measuring only) `VICTORY_SYNC_METER=1`: how the title uses the
//! host's wait, sleep and lock calls.
//!
//! Without the switch none of this is registered and the title's synch imports bind to the host's kernel32 as
//! always (they are not ours: the shared API sets pass through). With it, these imports bind here, are counted
//! (`victory_gpu::threadmeter::SYNC`, written in the thread meter's window) and passed on unchanged:
//! `Sleep` by milliseconds asked; `WaitForSingleObject[Ex]` / `WaitForMultipleObjects` by timeout, time waited and
//! whether they timed out; `SetEvent` / `ReleaseSemaphore` / `ResetEvent`; `EnterCriticalSection` and
//! `AcquireSRWLockExclusive`, contended when a try first fails (the try is the only change of behaviour); the spin
//! counts critical sections are made with. Callers (the return address, by `RtlCaptureStackBackTrace`) are kept for
//! short sleeps, short-timeout waits and contended locks.
#![allow(non_snake_case)]

use std::ffi::c_void;
use std::sync::atomic::Ordering::Relaxed;

use victory_gpu::threadmeter::SYNC;
use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
use windows_sys::Win32::System::Threading as host;

use crate::{HleModule, hle_export};

pub fn on() -> bool {
    std::env::var_os("VICTORY_SYNC_METER").is_some_and(|v| v == "1")
}

fn now() -> u64 {
    // SAFETY: rdtsc has no preconditions.
    #[allow(unused_unsafe)]
    unsafe {
        core::arch::x86_64::_rdtsc()
    }
}

/// The caller of the export that calls this (one frame above it).
#[inline(never)]
fn caller() -> u64 {
    let mut frame: *mut c_void = std::ptr::null_mut();
    // SAFETY: one frame into our own slot. Skipped: this function and the export.
    unsafe { RtlCaptureStackBackTrace(2, 1, &mut frame, std::ptr::null_mut()) };
    frame as u64
}

fn wait_bucket(ms: u32) -> usize {
    match ms {
        0 => 0,
        1..=2 => 1,
        3..=100 => 2,
        u32::MAX => 4,
        _ => 3,
    }
}

fn waited(ms: u32, t0: u64, r: u32, who: u64) {
    let b = wait_bucket(ms);
    let dt = now().wrapping_sub(t0);
    SYNC.wait[b].fetch_add(1, Relaxed);
    SYNC.wait_ticks[b].fetch_add(dt, Relaxed);
    if r == 0x102 {
        SYNC.timed_out[b].fetch_add(1, Relaxed);
    }
    if b <= 1 {
        SYNC.pollers.add(who, 1, dt);
    }
}

pub extern "system" fn Sleep(ms: u32) {
    let b = match ms {
        0 => 0,
        1 => 1,
        2..=15 => 2,
        _ => 3,
    };
    let who = if b <= 1 { caller() } else { 0 };
    let t0 = now();
    // SAFETY: the title's own argument.
    unsafe { host::Sleep(ms) };
    let dt = now().wrapping_sub(t0);
    SYNC.sleep[b].fetch_add(1, Relaxed);
    SYNC.sleep_ticks[b].fetch_add(dt, Relaxed);
    if b <= 1 {
        SYNC.sleepers.add(who, 1, dt);
    }
}

pub extern "system" fn WaitForSingleObject(h: *mut c_void, ms: u32) -> u32 {
    let who = if ms <= 2 { caller() } else { 0 };
    let t0 = now();
    // SAFETY: the title's own arguments.
    let r = unsafe { host::WaitForSingleObject(h, ms) };
    waited(ms, t0, r, who);
    r
}

pub extern "system" fn WaitForSingleObjectEx(h: *mut c_void, ms: u32, alertable: i32) -> u32 {
    let who = if ms <= 2 { caller() } else { 0 };
    let t0 = now();
    // SAFETY: the title's own arguments.
    let r = unsafe { host::WaitForSingleObjectEx(h, ms, alertable) };
    waited(ms, t0, r, who);
    r
}

pub extern "system" fn WaitForMultipleObjects(n: u32, hs: *const *mut c_void, all: i32, ms: u32) -> u32 {
    let who = if ms <= 2 { caller() } else { 0 };
    let t0 = now();
    // SAFETY: the title's own arguments.
    let r = unsafe { host::WaitForMultipleObjects(n, hs, all, ms) };
    waited(ms, t0, r, who);
    r
}

pub extern "system" fn SetEvent(h: *mut c_void) -> i32 {
    SYNC.signal[0].fetch_add(1, Relaxed);
    // SAFETY: the title's own argument.
    unsafe { host::SetEvent(h) }
}

pub extern "system" fn ReleaseSemaphore(h: *mut c_void, n: i32, prev: *mut i32) -> i32 {
    SYNC.signal[1].fetch_add(1, Relaxed);
    // SAFETY: the title's own arguments.
    unsafe { host::ReleaseSemaphore(h, n, prev) }
}

pub extern "system" fn ResetEvent(h: *mut c_void) -> i32 {
    SYNC.signal[2].fetch_add(1, Relaxed);
    // SAFETY: the title's own argument.
    unsafe { host::ResetEvent(h) }
}

pub extern "system" fn EnterCriticalSection(cs: *mut host::CRITICAL_SECTION) {
    SYNC.locks[0].fetch_add(1, Relaxed);
    // SAFETY: the title's own critical section.
    if unsafe { host::TryEnterCriticalSection(cs) } != 0 {
        return;
    }
    SYNC.locks[1].fetch_add(1, Relaxed);
    let who = caller();
    let t0 = now();
    // SAFETY: as above.
    unsafe { host::EnterCriticalSection(cs) };
    SYNC.contended.add(who, 1, now().wrapping_sub(t0));
}

pub extern "system" fn AcquireSRWLockExclusive(lock: *mut host::SRWLOCK) {
    SYNC.locks[2].fetch_add(1, Relaxed);
    // SAFETY: the title's own lock.
    if unsafe { host::TryAcquireSRWLockExclusive(lock) } {
        return;
    }
    SYNC.locks[3].fetch_add(1, Relaxed);
    let who = caller();
    let t0 = now();
    // SAFETY: as above.
    unsafe { host::AcquireSRWLockExclusive(lock) };
    SYNC.contended.add(who, 1, now().wrapping_sub(t0));
}

pub extern "system" fn InitializeCriticalSectionAndSpinCount(cs: *mut host::CRITICAL_SECTION, spins: u32) -> i32 {
    SYNC.spin_counts.add(u64::from(spins), 1, 0);
    // SAFETY: the title's own arguments.
    unsafe { host::InitializeCriticalSectionAndSpinCount(cs, spins) }
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "synchmeter",
        dlls: &["kernel32.dll", "kernelbase.dll", "api-ms-win-core-synch-*"],
        exports: vec![
            hle_export!(Sleep),
            hle_export!(WaitForSingleObject),
            hle_export!(WaitForSingleObjectEx),
            hle_export!(WaitForMultipleObjects),
            hle_export!(SetEvent),
            hle_export!(ReleaseSemaphore),
            hle_export!(ResetEvent),
            hle_export!(EnterCriticalSection),
            hle_export!(AcquireSRWLockExclusive),
            hle_export!(InitializeCriticalSectionAndSpinCount),
        ],
    }
}
