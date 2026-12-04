//! (Critical-thread investigation, diagnostics only.)
//!
//! `VICTORY_CRIT_METER=1`: for the submitting thread's jobs (`queue::behind` `Job::go`) and the translating threads'
//! chunks (`list::thin` `Recording::run`), wall time against the thread's own on-processor time
//! (`QueryThreadCycleTime`), so a frame line says how much of "worked" / "in translation" the thread was not on a
//! processor (waiting, or ready and not run). One line a frame-rate line.
//!
//! Scheduling prototypes, each live through `VICTORY_AB` by its name (or `=1` for the whole run):
//! - `VICTORY_CRIT_PRIO`: ours that a frame waits for (the submitting thread, the translating threads, the relay,
//!   the wide helpers, the heap sync, the landing pools) at TIME_CRITICAL; the title's threads above HIGHEST are
//!   held at HIGHEST meanwhile (they went back when off), so no title thread outranks ours.
//! - `VICTORY_CRIT_MMCSS`: the submitting and translating threads join the system's "Games" multimedia class
//!   (`AvSetMmThreadCharacteristicsW`, priority high), each by itself at its next job.
//! - `VICTORY_CRIT_ISO` with `VICTORY_CRIT_ISO_MODE` = `iso1` | `iso5` | `iso5s`: processor masks. iso1: the
//!   submitting thread has the last physical core's first processor to itself, our helpers its second, the rest
//!   the other seven cores. iso5: as iso1, and each translating thread a core of its own (cores 3..6, both
//!   processors); the title and the rest cores 0..2. iso5s: as iso5 but the rest may also use the second
//!   processor of the translating threads' cores. Masks the threads had are given back when off.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryThreadCycleTime(thread: *mut core::ffi::c_void, cycles: *mut u64) -> i32;
    fn GetCurrentThread() -> *mut core::ffi::c_void;
}

pub(crate) fn meter_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CRIT_METER").is_some_and(|v| v == "1"))
}

/// The calling thread's processor cycles so far.
#[inline]
pub(crate) fn cycles() -> u64 {
    let mut c = 0u64;
    // SAFETY: the pseudo handle of the calling thread and a place for the count.
    unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut c) };
    c
}

/// Cycles a microsecond of a thread that runs all the while (measured once).
fn rate() -> f64 {
    static RATE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *RATE.get_or_init(|| {
        let mut best = 0f64;
        for _ in 0..3 {
            let (c0, t0) = (cycles(), std::time::Instant::now());
            while t0.elapsed().as_micros() < 4000 {
                std::hint::spin_loop();
            }
            let r = (cycles() - c0) as f64 / t0.elapsed().as_micros() as f64;
            best = best.max(r);
        }
        tracing::info!(cycles_per_us = best, "crit meter: thread cycles a microsecond (VICTORY_CRIT_METER)");
        best
    })
}

pub(crate) const SUB_WALL: usize = 0;
pub(crate) const SUB_CYC: usize = 1;
pub(crate) const SUB_JOBS: usize = 2;
pub(crate) const THIN_WALL: usize = 3;
pub(crate) const THIN_CYC: usize = 4;
pub(crate) const THIN_CHUNKS: usize = 5;
pub(crate) const SUB_IDLE: usize = 6;
pub(crate) const SUB_LOOP_CYC: usize = 7;
pub(crate) const SUB_LOOP_WALL: usize = 8;
pub(crate) const SUB_LOOPS: usize = 9;
static M: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];

#[inline]
pub(crate) fn add(at: usize, v: u64) {
    M[at].fetch_add(v, Relaxed);
}

/// A measured stretch: wall nanoseconds and cycles from here to [`Stretch::end`].
pub(crate) struct Stretch(std::time::Instant, u64);

impl Stretch {
    #[inline]
    pub(crate) fn begin() -> Option<Stretch> {
        meter_on().then(|| Stretch(std::time::Instant::now(), cycles()))
    }
    #[inline]
    pub(crate) fn end(self, wall: usize, cyc: usize, count: usize) {
        add(wall, self.0.elapsed().as_nanos() as u64);
        add(cyc, cycles().wrapping_sub(self.1));
        add(count, 1);
    }
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    if !meter_on() || frames <= 0.0 {
        return;
    }
    let r = rate();
    let v: Vec<u64> = M.iter().map(|m| m.swap(0, Relaxed)).collect();
    let ms = |ns: u64| ns as f64 / 1e6 / frames;
    let cms = |c: u64| c as f64 / r / 1e3 / frames;
    tracing::info!(
        "crit meter per frame (VICTORY_CRIT_METER): submitting thread jobs {:.2} ms wall, {:.2} on a processor ({:.2} off), {:.1} jobs; \
         its whole loop {:.2} wall {:.2} on a processor, idle in the line {:.2}; translating chunks {:.2} thread-ms wall, {:.2} on a processor \
         ({:.2} off), {:.0} chunks",
        ms(v[SUB_WALL]),
        cms(v[SUB_CYC]),
        ms(v[SUB_WALL]) - cms(v[SUB_CYC]),
        v[SUB_JOBS] as f64 / frames,
        ms(v[SUB_LOOP_WALL]),
        cms(v[SUB_LOOP_CYC]),
        ms(v[SUB_IDLE]),
        ms(v[THIN_WALL]),
        cms(v[THIN_CYC]),
        ms(v[THIN_WALL]) - cms(v[THIN_CYC]),
        v[THIN_CHUNKS] as f64 / frames,
    );
}

// ---------------------------------------------------------------------------------------------------------------
// Scheduling prototypes.

fn wanted(name: &str) -> bool {
    if let Some(on) = crate::ab::pick(name) {
        return on;
    }
    if pack_on() && pack_has(name) {
        return true;
    }
    std::env::var_os(name).is_some_and(|v| v == "1")
}

/// (`VICTORY_CRIT_PACK`, live by name or `=1`) The package: the switches named in `VICTORY_CRIT_PACK_OF`
/// (default `VICTORY_CRIT_PRIO,VICTORY_CRIT_KICK,VICTORY_THIN_EXTRA`) all on together, for a package-against-baseline A/B.
pub(crate) fn pack_on() -> bool {
    if let Some(on) = crate::ab::pick(pack_bit_name()) {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CRIT_PACK").is_some_and(|v| v == "1"))
}

/// (`VICTORY_CRIT_PACK_BIT`, default `VICTORY_CRIT_PACK`) The `VICTORY_AB` switch whose bit the package follows, e.g.
/// `VICTORY_NATIVE_UPLOADS` so that one bit turns the port and the package on and off together.
pub(crate) fn pack_bit_name() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| std::env::var("VICTORY_CRIT_PACK_BIT").unwrap_or_else(|_| "VICTORY_CRIT_PACK".into()))
}

/// Whether the package changes while the title runs (its bit is in `VICTORY_AB`).
pub(crate) fn pack_live() -> bool {
    crate::ab::bit(pack_bit_name()).is_some()
}

pub(crate) fn pack_has(name: &str) -> bool {
    static OF: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    OF.get_or_init(|| {
        std::env::var("VICTORY_CRIT_PACK_OF")
            .unwrap_or_else(|_| "VICTORY_CRIT_PRIO,VICTORY_CRIT_KICK,VICTORY_THIN_EXTRA".into())
            .split(',')
            .map(|s| s.trim().to_string())
            .collect()
    })
    .iter()
    .any(|s| s == name)
}

/// Ours that a frame waits for.
const CHAIN: [&str; 9] = [
    "victory-submit",
    "victory-list",
    "victory-wide",
    "victory-relay",
    "victory-land",
    "victory-heap-sync",
    "victory-under",
    "victory-records",
    "victory-aside",
];

/// Generation of the MMCSS wish: odd when wanted. Threads compare at their next job.
static MMCSS_GEN: AtomicU64 = AtomicU64::new(0);

/// A frame ended (beside `chainprio::frame`).
pub(crate) fn frame() {
    static FRAMES: AtomicU64 = AtomicU64::new(0);
    static PRIO: AtomicUsize = AtomicUsize::new(0); // 0 never, 1 off, 2 on
    static ISO: AtomicUsize = AtomicUsize::new(0);
    let n = FRAMES.fetch_add(1, Relaxed);
    if n % 8 != 0 {
        return;
    }
    kick(wanted("VICTORY_CRIT_KICK"));
    let prio = wanted("VICTORY_CRIT_PRIO");
    let iso = wanted("VICTORY_CRIT_ISO");
    let render = wanted("VICTORY_CRIT_RENDER");
    let mm = wanted("VICTORY_CRIT_MMCSS");
    let g = MMCSS_GEN.load(Relaxed);
    if (g & 1 == 1) != mm {
        MMCSS_GEN.store(g + 1, Relaxed);
        tracing::info!(on = mm, "crit: MMCSS Games class for the submitting and translating threads (VICTORY_CRIT_MMCSS)");
    }
    static RENDER: AtomicUsize = AtomicUsize::new(0);
    for (state, on, which) in [(&PRIO, prio, 0u8), (&ISO, iso, 1u8), (&RENDER, render, 2u8)] {
        let s = state.load(Relaxed);
        if s == 0 && !on {
            continue;
        }
        let changed = s != if on { 2 } else { 1 };
        if !changed && (!on || n % 128 != 0) {
            continue;
        }
        state.store(if on { 2 } else { 1 }, Relaxed);
        let set = match which {
            0 => apply_prio(on),
            1 => apply_iso(on),
            _ => apply_render(on),
        };
        if changed {
            let what = ["VICTORY_CRIT_PRIO", "VICTORY_CRIT_ISO", "VICTORY_CRIT_RENDER"][which as usize];
            tracing::info!(on, threads = set, what, "crit: scheduling prototype");
        }
    }
}

/// Called by the submitting and translating threads at each job: joins or leaves the MMCSS class when asked.
#[inline]
pub(crate) fn tick() {
    thread_local! {
        static SEEN: std::cell::Cell<(u64, usize)> = const { std::cell::Cell::new((0, 0)) };
    }
    let g = MMCSS_GEN.load(Relaxed);
    SEEN.with(|seen| {
        let (had, handle) = seen.get();
        if had == g {
            return;
        }
        let handle = if g & 1 == 1 { mmcss_join().unwrap_or(0) } else {
            if handle != 0 {
                mmcss_leave(handle);
            }
            0
        };
        seen.set((g, handle));
    });
}

type AvSet = unsafe extern "system" fn(*const u16, *mut u32) -> isize;
type AvPrio = unsafe extern "system" fn(isize, i32) -> i32;
type AvRevert = unsafe extern "system" fn(isize) -> i32;

fn avrt() -> Option<(AvSet, AvPrio, AvRevert)> {
    static F: std::sync::OnceLock<Option<(usize, usize, usize)>> = std::sync::OnceLock::new();
    let f = F.get_or_init(|| {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
        // SAFETY: a system library and its exports by name.
        unsafe {
            let lib = LoadLibraryA(c"avrt.dll".as_ptr().cast());
            if lib.is_null() {
                return None;
            }
            let a = GetProcAddress(lib, c"AvSetMmThreadCharacteristicsW".as_ptr().cast())?;
            let b = GetProcAddress(lib, c"AvSetMmThreadPriority".as_ptr().cast())?;
            let c = GetProcAddress(lib, c"AvRevertMmThreadCharacteristics".as_ptr().cast())?;
            Some((a as usize, b as usize, c as usize))
        }
    });
    // SAFETY: the addresses are the named exports, of these types.
    f.map(|(a, b, c)| unsafe { (std::mem::transmute::<usize, AvSet>(a), std::mem::transmute::<usize, AvPrio>(b), std::mem::transmute::<usize, AvRevert>(c)) })
}

fn mmcss_join() -> Option<usize> {
    let (set, prio, _) = avrt()?;
    let task: Vec<u16> = "Games".encode_utf16().chain([0]).collect();
    let mut index = 0u32;
    // SAFETY: a task name the system knows and a place for its index; the calling thread joins.
    let h = unsafe { set(task.as_ptr(), &mut index) };
    if h == 0 {
        tracing::warn!(error = %std::io::Error::last_os_error(), "crit: AvSetMmThreadCharacteristics failed");
        return None;
    }
    // SAFETY: the handle just given; AVRT_PRIORITY_HIGH = 1.
    unsafe { prio(h, 1) };
    Some(h as usize)
}

fn mmcss_leave(h: usize) {
    if let Some((_, _, revert)) = avrt() {
        // SAFETY: the handle this thread was given.
        unsafe { revert(h as isize) };
    }
}

/// (Serial-stages trace) Each thread of this process: (id, name).
pub(crate) fn thread_names() -> Vec<(u32, String)> {
    threads()
}

/// Each thread of this process: (id, name), names from the system.
fn threads() -> Vec<(u32, String)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, LocalFree};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next};
    use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetThreadDescription, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};
    let mut out = Vec::new();
    // SAFETY: as in `chainprio::apply`.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let me = GetCurrentProcessId();
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snap, &mut entry);
        while more != 0 {
            if entry.th32OwnerProcessID == me {
                let thread = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, entry.th32ThreadID);
                let mut name = String::new();
                if !thread.is_null() {
                    let mut text: *mut u16 = std::ptr::null_mut();
                    if GetThreadDescription(thread, &mut text) >= 0 && !text.is_null() {
                        let len = (0..256).take_while(|&i| *text.add(i) != 0).count();
                        name = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
                        LocalFree(text.cast());
                    }
                    CloseHandle(thread);
                }
                out.push((entry.th32ThreadID, name));
            }
            more = Thread32Next(snap, &mut entry);
        }
        CloseHandle(snap);
    }
    out
}

fn with_thread<T>(tid: u32, f: impl FnOnce(*mut core::ffi::c_void) -> T) -> Option<T> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenThread, THREAD_QUERY_INFORMATION, THREAD_SET_INFORMATION};
    // SAFETY: a thread of this process, opened and closed here.
    unsafe {
        let h = OpenThread(THREAD_QUERY_INFORMATION | THREAD_SET_INFORMATION, 0, tid);
        if h.is_null() {
            return None;
        }
        let r = f(h);
        CloseHandle(h);
        Some(r)
    }
}

/// Priorities the title's threads had before [`apply_prio`] held them down.
static HELD: Mutex<Option<HashMap<u32, i32>>> = Mutex::new(None);

fn apply_prio(on: bool) -> usize {
    use windows_sys::Win32::System::Threading::{GetThreadPriority, SetThreadPriority, THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_TIME_CRITICAL};
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let held = held.get_or_insert_with(HashMap::new);
    let mut set = 0;
    let raised: Vec<u32> = RENDER_HELD.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|m| m.keys().copied().collect()).unwrap_or_default();
    for (tid, name) in threads() {
        if raised.contains(&tid) {
            continue;
        }
        let ours = CHAIN.iter().any(|n| name.starts_with(n));
        with_thread(tid, |h| {
            // SAFETY: a thread handle opened with the rights to read and set its priority.
            unsafe {
                if ours {
                    let p = if on {
                        THREAD_PRIORITY_TIME_CRITICAL
                    } else if name.starts_with("victory-submit") {
                        windows_sys::Win32::System::Threading::THREAD_PRIORITY_ABOVE_NORMAL
                    } else {
                        windows_sys::Win32::System::Threading::THREAD_PRIORITY_NORMAL
                    };
                    SetThreadPriority(h, p);
                    set += 1;
                } else if !name.starts_with("victory") {
                    if on {
                        let p = GetThreadPriority(h);
                        if p > THREAD_PRIORITY_HIGHEST && p != 0x7fffffff {
                            held.entry(tid).or_insert(p);
                            SetThreadPriority(h, THREAD_PRIORITY_HIGHEST);
                            set += 1;
                        }
                    } else if let Some(p) = held.remove(&tid) {
                        SetThreadPriority(h, p);
                        set += 1;
                    }
                }
            }
        });
    }
    if !on {
        held.clear();
    }
    set
}

/// The physical cores of processor group 0: each one's mask of logical processors, in order.
fn cores() -> Vec<usize> {
    use windows_sys::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX};
    let mut len = 0u32;
    // SAFETY: a size query, then the call into a buffer of that size; records walked by their own sizes.
    unsafe {
        GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
        if GetLogicalProcessorInformationEx(RelationProcessorCore, buf.as_mut_ptr().cast(), &mut len) == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut at = 0usize;
        while at < len as usize {
            let rec = &*(buf.as_ptr().cast::<u8>().add(at).cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>());
            if rec.Size == 0 {
                break;
            }
            let p = &rec.Anonymous.Processor;
            if p.GroupCount >= 1 && p.GroupMask[0].Group == 0 {
                out.push(p.GroupMask[0].Mask);
            }
            at += rec.Size as usize;
        }
        out.sort_by_key(|m| m.trailing_zeros());
        out
    }
}

/// Masks threads had before [`apply_iso`].
static MASKS: Mutex<Option<HashMap<u32, usize>>> = Mutex::new(None);

fn apply_iso(on: bool) -> usize {
    use windows_sys::Win32::System::Threading::SetThreadAffinityMask;
    let mode = std::env::var("VICTORY_CRIT_ISO_MODE").unwrap_or_else(|_| "iso1".into());
    let cores = cores();
    if cores.len() < 8 {
        return 0;
    }
    let all: usize = cores.iter().fold(0, |a, m| a | m);
    let lo = |m: usize| m & m.wrapping_neg();
    let last = cores[cores.len() - 1];
    let sub = lo(last);
    let helper_lp = last & !sub;
    let five = mode.starts_with("iso5");
    let thin_core = |i: usize| cores[cores.len() - 5 + (i % 4)];
    let thin_all: usize = if five { (0..4).map(thin_core).fold(0, |a, m| a | m) } else { 0 };
    let mut pool = all & !last & !thin_all;
    if mode == "iso5s" {
        pool |= (0..4).map(|i| thin_core(i) & !lo(thin_core(i))).fold(0, |a, m| a | m);
    }
    let helpers = pool | helper_lp;
    let mut masks = MASKS.lock().unwrap_or_else(|e| e.into_inner());
    let masks = masks.get_or_insert_with(HashMap::new);
    let mut set = 0;
    for (tid, name) in threads() {
        let target = if !on {
            match masks.remove(&tid) {
                Some(m) => m,
                None => continue,
            }
        } else if name.starts_with("victory-submit") {
            sub
        } else if five && name.starts_with("victory-list-") {
            let i: usize = name["victory-list-".len()..].parse().unwrap_or(0);
            thin_core(i)
        } else if CHAIN.iter().any(|n| name.starts_with(n)) || name.starts_with("victory") {
            helpers
        } else {
            pool
        };
        let r = with_thread(tid, |h| {
            // SAFETY: a thread handle opened with the right to set its mask.
            let prev = unsafe { SetThreadAffinityMask(h, target) };
            if on && prev != 0 {
                masks.entry(tid).or_insert(prev);
                // A title thread kept to some processors keeps to those of them it may have.
                if !name.starts_with("victory") && prev & target != 0 && prev & target != target {
                    // SAFETY: as above.
                    unsafe { SetThreadAffinityMask(h, prev & target) };
                }
            }
            prev
        });
        if r.is_some_and(|p| p != 0) {
            set += 1;
        }
    }
    if !on {
        masks.clear();
    } else {
        tracing::info!(mode, sub = format_args!("{sub:#x}"), thin = format_args!("{thin_all:#x}"), pool = format_args!("{pool:#x}"), helpers = format_args!("{helpers:#x}"), "crit: processor masks");
    }
    set
}

// ---------------------------------------------------------------------------------------------------------------
// (`VICTORY_CRIT_KICK`, live by name; `VICTORY_CRIT_KICK_N`, default 0x80) The title's per-batch kick threshold
// (`rea-game-levers.md` B.2, lever 1): it submits its main graphics context whenever >= 0x20 lists are pending at the
// end of a recorded batch (`cmp eax,0x20` at 0x1402a451d, imm8 at 0x1402a451f). Those kicks carry no fence and no
// read-back, so raising the immediate gives fewer, larger submissions with the same lists in the same order.

/// The address of the immediate in the loaded title image, found once by its bytes (0: not found / not unique).
fn kick_site() -> usize {
    static AT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *AT.get_or_init(|| {
        let (lo, hi) = crate::loadmeter::title_range();
        if lo == 0 || hi <= lo {
            return 0;
        }
        // c1 e1 08  shl ecx,8 / 01 c8  add eax,ecx / 83 f8 ??  cmp eax,imm8 / 0f 93 c0  setae al
        const PAT: [Option<u8>; 11] = [Some(0xc1), Some(0xe1), Some(0x08), Some(0x01), Some(0xc8), Some(0x83), Some(0xf8), None, Some(0x0f), Some(0x93), Some(0xc0)];
        let mut found = Vec::new();
        let mut at = lo;
        while at < hi {
            let mut mbi: windows_sys::Win32::System::Memory::MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            // SAFETY: a query of our own address space.
            if unsafe { windows_sys::Win32::System::Memory::VirtualQuery(at as *const _, &mut mbi, size_of_val(&mbi)) } == 0 {
                break;
            }
            let end = (mbi.BaseAddress as usize + mbi.RegionSize).min(hi);
            let exec = mbi.Protect & 0xf0 != 0 && mbi.State == windows_sys::Win32::System::Memory::MEM_COMMIT;
            if exec {
                // SAFETY: committed executable memory of the title image, read only.
                let bytes = unsafe { std::slice::from_raw_parts(at as *const u8, end - at) };
                for (i, w) in bytes.windows(PAT.len()).enumerate() {
                    if PAT.iter().zip(w).all(|(p, b)| p.is_none_or(|p| p == *b)) && w[7] == 0x20 {
                        found.push(at + i + 7);
                    }
                }
            }
            at = end;
        }
        let rva = found.first().map(|a| a - lo);
        tracing::info!(found = found.len(), rva = format_args!("{:#x}", rva.unwrap_or(0)), "crit: the title's batch kick threshold (VICTORY_CRIT_KICK)");
        if found.len() == 1 { found[0] } else { 0 }
    })
}

fn kick(on: bool) {
    static STATE: AtomicUsize = AtomicUsize::new(0); // 0 never, 1 off, 2 on
    let s = STATE.load(Relaxed);
    if s == 0 && !on {
        return;
    }
    if s == if on { 2 } else { 1 } {
        return;
    }
    STATE.store(if on { 2 } else { 1 }, Relaxed);
    let at = kick_site();
    if at == 0 {
        return;
    }
    let n: u8 = std::env::var("VICTORY_CRIT_KICK_N")
        .ok()
        .and_then(|v| {
            let v = v.trim();
            v.strip_prefix("0x").map_or_else(|| v.parse().ok(), |h| u8::from_str_radix(h, 16).ok())
        })
        .unwrap_or(0x80)
        .clamp(0x08, 0xc0);
    let value = if on { n } else { 0x20 };
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    let mut old = 0u32;
    // SAFETY: one byte of the title's code, an instruction's immediate (either value is a whole instruction);
    // protection set writable around the write and put back.
    unsafe {
        if VirtualProtect(at as *const _, 1, PAGE_EXECUTE_READWRITE, &mut old) != 0 {
            std::ptr::write_volatile(at as *mut u8, value);
            let mut back = 0u32;
            VirtualProtect(at as *const _, 1, old, &mut back);
            windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache(
                windows_sys::Win32::System::Threading::GetCurrentProcess(),
                at as *const _,
                1,
            );
        }
    }
    tracing::info!(on, value, "crit: the title's batch kick threshold set (VICTORY_CRIT_KICK)");
}

// ---------------------------------------------------------------------------------------------------------------
// (`VICTORY_CRIT_RENDER`, live) The title's own feeding threads (`rea-game-levers.md` D.2): its render thread (entry
// 0x1423cefb0, made at BELOW_NORMAL) and its submitting thread (0x142481e90, ABOVE_NORMAL) at TIME_CRITICAL, so that
// with `VICTORY_CRIT_PRIO` they are not the lowest busy threads of the process.

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationThread(thread: *mut core::ffi::c_void, class: u32, info: *mut core::ffi::c_void, len: u32, ret: *mut u32) -> i32;
}

const RENDER_RVAS: [usize; 2] = [0x23cefb0, 0x2481e90];

/// The title's thread that presents through us (its submitting thread), seen at each present.
static PRESENTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// At the title's present, on its thread.
#[inline]
pub(crate) fn presenter() {
    // SAFETY: no arguments.
    let me = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    PRESENTER.store(me, Relaxed);
}

static RENDER_HELD: Mutex<Option<HashMap<u32, i32>>> = Mutex::new(None);

fn apply_render(on: bool) -> usize {
    use windows_sys::Win32::System::Threading::{GetThreadPriority, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
    let (lo, _) = crate::loadmeter::title_range();
    if lo == 0 {
        return 0;
    }
    let mut held = RENDER_HELD.lock().unwrap_or_else(|e| e.into_inner());
    let held = held.get_or_insert_with(HashMap::new);
    let mut set = 0;
    for (tid, name) in threads() {
        if name.starts_with("victory") {
            continue;
        }
        with_thread(tid, |h| {
            let mut start = 0usize;
            // SAFETY: ThreadQuerySetWin32StartAddress (9) into a pointer-sized place.
            let st = unsafe { NtQueryInformationThread(h, 9, (&raw mut start).cast(), size_of::<usize>() as u32, std::ptr::null_mut()) };
            let by_entry = st >= 0 && RENDER_RVAS.iter().any(|&r| start == lo + r);
            if !by_entry && tid != PRESENTER.load(Relaxed) {
                return;
            }
            // SAFETY: a handle opened with the rights to read and set its priority.
            unsafe {
                if on {
                    held.entry(tid).or_insert(GetThreadPriority(h));
                    SetThreadPriority(h, THREAD_PRIORITY_TIME_CRITICAL);
                    set += 1;
                } else if let Some(p) = held.remove(&tid) {
                    SetThreadPriority(h, p);
                    set += 1;
                }
            }
        });
    }
    set
}
