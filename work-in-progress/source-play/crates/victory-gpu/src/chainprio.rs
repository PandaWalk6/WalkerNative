//! (`VICTORY_CHAIN_PRIORITY=1`) The threads of ours that a frame waits for
//! (the submitting thread and those it shares its work with, the relay, the
//! landing pools) run above the title's own: the timeline shows them woken
//! and not running for 0.3 to 1.6 ms at a time, 4.5 ms of a frame's chain.
//! Looked at each frame's end; threads are found by their names, new ones
//! every 64 frames.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const NAMES: [&str; 10] = [
    "victory-list",
    "victory-submit",
    "victory-wide",
    "victory-relay",
    "victory-land",
    "victory-under",
    "victory-records",
    "victory-views",
    "victory-heap-sync",
    "victory-aside",
];

fn wanted() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_CHAIN_PRIORITY") {
        return on;
    }
    level() != 0
}

/// `VICTORY_CHAIN_PRIORITY`: 0 off; 1 ours at HIGHEST (as before); 2 (critical-thread investigation, the release
/// form of `VICTORY_CRIT_PRIO`): ours, the translating threads (`victory-list`) among them, at TIME_CRITICAL, and
/// the title's threads above HIGHEST (its TIME_CRITICAL job worker) held at HIGHEST while on, so that no title
/// thread outranks them. Through `VICTORY_AB` the level named here is the "on" side (1 if none).
fn level() -> u8 {
    static LEVEL: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *LEVEL.get_or_init(|| match std::env::var("VICTORY_CHAIN_PRIORITY").ok().as_deref().map(str::trim) {
        Some("1") => 1,
        Some("2") => 2,
        _ => 0,
    })
}

/// `VICTORY_CHAIN_PRIORITY_SCAN`: how often the repeated scan runs (frames) and whether on a thread of its own.
fn scan() -> (u64, bool) {
    static SCAN: std::sync::OnceLock<(u64, bool)> = std::sync::OnceLock::new();
    *SCAN.get_or_init(|| match std::env::var("VICTORY_CHAIN_PRIORITY_SCAN").ok().as_deref().map(str::trim) {
        Some("aside") => (64, true),
        Some(v) => (v.parse().unwrap_or(64), false),
        None => (64, false),
    })
}

/// A frame ended.
pub(crate) fn frame() {
    // 0: never set; 1: normal; 2: raised.
    static STATE: AtomicU64 = AtomicU64::new(0);
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    let on = wanted();
    let state = STATE.load(Relaxed);
    let n = FRAMES.fetch_add(1, Relaxed);
    if state == 0 && !on {
        return;
    }
    let changed = state != if on { 2 } else { 1 };
    // (Lead, 2026-12-03, `VICTORY_CHAIN_PRIORITY_SCAN`) The repeated scan (every 64 frames: a snapshot of the
    // system's threads, handles opened, priorities set again) ran here on the presenting path: the frame ending
    // at guest frame % 64 == 2 had a median of 58.6 ms against 33.5 (all-t2-on1-s-city; 72 against 37 on Series X).
    // Found by the owner's outside review of our present traces. `aside`: the repeat runs on a thread of its own;
    // a number: every that many frames (0: never again after the first); unset: as before.
    let (every, aside) = scan();
    if !changed && (!on || every == 0 || n % every != 0) {
        return;
    }
    STATE.store(if on { 2 } else { 1 }, Relaxed);
    WANT.store(on, Relaxed);
    if !changed && aside {
        // One worker for the run's life, woken here; it applies the state wanted when it holds `APPLYING`, so a
        // repeat begun before a change of mode can never leave the older mode's priorities behind (lead-cs-*: the
        // hitch at frame % 64 == 2 went with the scan off the presenting path; a thread per repeat could race).
        static WORKER: std::sync::OnceLock<Option<std::thread::Thread>> = std::sync::OnceLock::new();
        let worker = WORKER.get_or_init(|| {
            std::thread::Builder::new()
                .name("victory-chainprio".into())
                .spawn(|| {
                    loop {
                        std::thread::park();
                        let _one = APPLYING.lock().unwrap_or_else(|e| e.into_inner());
                        apply(WANT.load(Relaxed));
                    }
                })
                .ok()
                .map(|made| made.thread().clone())
        });
        if let Some(worker) = worker {
            worker.unpark();
            return;
        }
    }
    let _one = APPLYING.lock().unwrap_or_else(|e| e.into_inner());
    let set = apply(on);
    if changed {
        tracing::info!(on, threads = set, "the chain's threads' priority (VICTORY_CHAIN_PRIORITY)");
    }
}

/// The state `frame()` last asked for (raised or not), read by the worker when it applies.
static WANT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// One `apply` at a time: the worker's repeat and a change of mode on the presenting path.
static APPLYING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Priorities the title's threads had before level 2 held them at HIGHEST.
static HELD: std::sync::Mutex<Vec<(u32, i32)>> = std::sync::Mutex::new(Vec::new());

fn apply(on: bool) -> usize {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, LocalFree};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next};
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, GetThreadDescription, GetThreadPriority, OpenThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
        THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_NORMAL, THREAD_PRIORITY_TIME_CRITICAL, THREAD_QUERY_INFORMATION,
        THREAD_QUERY_LIMITED_INFORMATION, THREAD_SET_INFORMATION,
    };
    let mut set = 0;
    // SAFETY: a snapshot of the system's threads, walked with a record of the right size; each of
    // our threads opened, named by the system into memory we free, and closed.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return 0;
        }
        let me = GetCurrentProcessId();
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snap, &mut entry);
        while more != 0 {
            if entry.th32OwnerProcessID == me {
                let thread = OpenThread(THREAD_QUERY_INFORMATION | THREAD_QUERY_LIMITED_INFORMATION | THREAD_SET_INFORMATION, 0, entry.th32ThreadID);
                if !thread.is_null() {
                    let mut text: *mut u16 = std::ptr::null_mut();
                    if GetThreadDescription(thread, &mut text) >= 0 && !text.is_null() {
                        let len = (0..256).take_while(|&i| *text.add(i) != 0).count();
                        let name = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
                        LocalFree(text.cast());
                        let two = level().max(1) == 2;
                        if NAMES.iter().any(|n| name.starts_with(n)) && (two || !name.starts_with("victory-list")) {
                            let up = if two { THREAD_PRIORITY_TIME_CRITICAL } else { THREAD_PRIORITY_HIGHEST };
                            let down = if name.starts_with("victory-submit") { THREAD_PRIORITY_ABOVE_NORMAL } else { THREAD_PRIORITY_NORMAL };
                            SetThreadPriority(thread, if on { up } else { down });
                            set += 1;
                        } else if two && !name.starts_with("victory") {
                            let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
                            if on {
                                let p = GetThreadPriority(thread);
                                if p > THREAD_PRIORITY_HIGHEST && p != 0x7fff_ffff {
                                    if !held.iter().any(|h| h.0 == entry.th32ThreadID) {
                                        held.push((entry.th32ThreadID, p));
                                    }
                                    SetThreadPriority(thread, THREAD_PRIORITY_HIGHEST);
                                    set += 1;
                                }
                            } else if let Some(i) = held.iter().position(|h| h.0 == entry.th32ThreadID) {
                                SetThreadPriority(thread, held.swap_remove(i).1);
                                set += 1;
                            }
                        }
                    }
                    CloseHandle(thread);
                }
            }
            more = Thread32Next(snap, &mut entry);
        }
        CloseHandle(snap);
    }
    set
}
