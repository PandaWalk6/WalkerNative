//! (Processor-budget investigation, diagnostics) `VICTORY_THREAD_METER=1`: every thread of the process, per frame.
//!
//! Every `VICTORY_THREAD_METER_EVERY` frame-rate lines (10 unless given), one window: for each thread of this
//! process its processor time (`QueryThreadCycleTime`, at the rate `crit`/`poolmeter` measure), kernel time and
//! context switches (`NtQuerySystemInformation(SystemProcessInformation)`, the scheduler's own counts), its current
//! priority, its name (`GetThreadDescription`) and where it started (`ThreadQuerySetWin32StartAddress`, as
//! `module+rva`; the title's image as `title+rva`). Threads are put in groups: the title's job workers by pool (the
//! handles in its pool objects, as `poolmeter` reads them), named threads by name without the trailing number, the
//! rest by start address. One line per group and per busy thread, and a total line whose sum of all threads (those
//! that ended in the window included: their handles are kept until then) is checked against `GetProcessTimes`.
//!
//! The same lines carry what the title's job system did (`VICTORY_JOB_METER`, hooks in victory-hle `jobmeter`) and
//! how the title used the wait and sleep calls (`VICTORY_SYNC_METER`, victory-hle `synchmeter`): see [`JOB`],
//! [`SYNC`].

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

type Handle = *mut core::ffi::c_void;

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_THREAD_METER").is_some_and(|v| v == "1"))
}

fn every() -> u64 {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_THREAD_METER_EVERY").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(10).max(1))
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryThreadCycleTime(thread: Handle, cycles: *mut u64) -> i32;
    fn GetThreadId(thread: Handle) -> u32;
    fn OpenThread(access: u32, inherit: i32, tid: u32) -> Handle;
    fn CloseHandle(h: Handle) -> i32;
    fn GetCurrentProcessId() -> u32;
    fn GetCurrentThread() -> Handle;
    fn GetProcessTimes(process: isize, c: *mut u64, e: *mut u64, k: *mut u64, u: *mut u64) -> i32;
    fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    fn GetCurrentProcess() -> isize;
    fn GetThreadDescription(thread: Handle, text: *mut *mut u16) -> i32;
    fn LocalFree(p: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn GetModuleHandleExW(flags: u32, at: *const u16, module: *mut isize) -> i32;
    fn GetModuleFileNameW(module: isize, name: *mut u16, len: u32) -> u32;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: u32, info: *mut core::ffi::c_void, len: u32, ret: *mut u32) -> i32;
    fn NtQueryInformationThread(thread: Handle, class: u32, info: *mut core::ffi::c_void, len: u32, ret: *mut u32) -> i32;
}

/// Cycles a microsecond of a thread that runs all the while (best of three short spins, as `poolmeter`).
fn rate() -> f64 {
    static RATE: OnceLock<f64> = OnceLock::new();
    *RATE.get_or_init(|| {
        let cycles = || {
            let mut c = 0u64;
            // SAFETY: the calling thread's pseudo handle and a place for the count.
            unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut c) };
            c
        };
        let mut best = 0f64;
        for _ in 0..3 {
            let (c0, t0) = (cycles(), std::time::Instant::now());
            while t0.elapsed().as_micros() < 4000 {
                std::hint::spin_loop();
            }
            best = best.max((cycles() - c0) as f64 / t0.elapsed().as_micros() as f64);
        }
        best
    })
}

/// Rdtsc ticks a microsecond (the job and sync meters time with the time-stamp counter).
pub fn tsc_per_us() -> f64 {
    static RATE: OnceLock<f64> = OnceLock::new();
    *RATE.get_or_init(|| {
        let (c0, t0) = (unsafe { core::arch::x86_64::_rdtsc() }, std::time::Instant::now());
        std::thread::sleep(std::time::Duration::from_millis(20));
        // SAFETY: rdtsc has no preconditions.
        (unsafe { core::arch::x86_64::_rdtsc() } - c0) as f64 / t0.elapsed().as_micros() as f64
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Counters the title's hooks fill (victory-hle `jobmeter`, `synchmeter`).

/// A small lock-free table: key (an address) -> count and ticks. Full: the rest goes to slot "other" (key 1).
pub struct Hist {
    keys: [AtomicU64; 128],
    counts: [AtomicU64; 128],
    ticks: [AtomicU64; 128],
}

impl Hist {
    pub const fn new() -> Self {
        Self {
            keys: [const { AtomicU64::new(0) }; 128],
            counts: [const { AtomicU64::new(0) }; 128],
            ticks: [const { AtomicU64::new(0) }; 128],
        }
    }

    pub fn add(&self, key: u64, n: u64, ticks: u64) {
        let key = key.max(2);
        let mut i = (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 57) as usize;
        for _ in 0..127 {
            let k = self.keys[i].load(Relaxed);
            if k == key || (k == 0 && self.keys[i].compare_exchange(0, key, Relaxed, Relaxed).map_or_else(|now| now == key, |_| true)) {
                self.counts[i].fetch_add(n, Relaxed);
                self.ticks[i].fetch_add(ticks, Relaxed);
                return;
            }
            i = (i + 1) & 127;
        }
        // Full: counted under key 1 in slot 127's place is not possible without a key; drop to the first slot's "other".
        OTHER.fetch_add(n, Relaxed);
    }

    /// The top `n` by count since the last call (then cleared), as (key, count, ticks).
    fn take_top(&self, n: usize) -> Vec<(u64, u64, u64)> {
        let mut v: Vec<(u64, u64, u64)> = (0..128)
            .filter_map(|i| {
                let k = self.keys[i].load(Relaxed);
                let c = self.counts[i].swap(0, Relaxed);
                let t = self.ticks[i].swap(0, Relaxed);
                (k != 0 && c != 0).then_some((k, c, t))
            })
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.truncate(n);
        v
    }
}

impl Default for Hist {
    fn default() -> Self {
        Self::new()
    }
}

static OTHER: AtomicU64 = AtomicU64::new(0);

/// One title job worker's counts (written by that worker only).
#[derive(Default)]
pub struct JobCounts {
    /// Jobs popped and run.
    pub jobs: AtomicU64,
    /// Pops that found every queue empty.
    pub empty: AtomicU64,
    /// Jobs that returned "not done" and were queued again (polls), and the ticks they ran.
    pub polls: AtomicU64,
    pub poll_ticks: AtomicU64,
    /// Jobs that finished, and the ticks they ran (from the pop to the next pop: dependants' release included).
    pub done: AtomicU64,
    pub done_ticks: AtomicU64,
    /// Sleeps on the worker's event (`WaitForSingleObject(INFINITE)` at 0x14221c3bd) and the ticks asleep.
    pub sleeps: AtomicU64,
    pub sleep_ticks: AtomicU64,
    /// Wake requests made after a job freed dependants (0x14221c36b).
    pub wakes: AtomicU64,
}

pub struct Jobs {
    threads: Mutex<Vec<(u32, Arc<JobCounts>)>>,
    /// Polls by the job's function (title rva), ticks.
    pub polls_by: Hist,
    /// Finished jobs by the job's function, ticks.
    pub done_by: Hist,
}

pub static JOB: Jobs = Jobs { threads: Mutex::new(Vec::new()), polls_by: Hist::new(), done_by: Hist::new() };

impl Jobs {
    /// The calling worker's counters (registered once per thread by the caller's thread-local).
    pub fn register(&self) -> Arc<JobCounts> {
        let c = Arc::new(JobCounts::default());
        // SAFETY: no arguments.
        let tid = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
        self.threads.lock().unwrap_or_else(|e| e.into_inner()).push((tid, c.clone()));
        c
    }
}

/// The title's wait and sleep calls (victory-hle `synchmeter`). Buckets: see the line.
pub struct Sync {
    /// Sleep(ms): [0, 1, 2..15, 16+] calls.
    pub sleep: [AtomicU64; 4],
    /// Sleep's ticks asleep, by the same buckets.
    pub sleep_ticks: [AtomicU64; 4],
    /// Waits (WaitForSingleObject[Ex], WaitForMultipleObjects) by timeout: [0, 1..=2 ms, 3..=100, >100 finite, INFINITE].
    pub wait: [AtomicU64; 5],
    pub wait_ticks: [AtomicU64; 5],
    /// Of those, how many timed out.
    pub timed_out: [AtomicU64; 5],
    /// SetEvent, ReleaseSemaphore, ResetEvent calls.
    pub signal: [AtomicU64; 3],
    /// EnterCriticalSection calls, of them contended (TryEnter failed first); AcquireSRWLockExclusive, contended.
    pub locks: [AtomicU64; 4],
    /// Who sleeps with 0 or 1 ms, and who waits with a timeout of 0..=2 ms (title rvas of the return address).
    pub sleepers: Hist,
    pub pollers: Hist,
    /// Critical sections made with a spin count: by spin count.
    pub spin_counts: Hist,
    /// Contended critical sections and SRW locks by caller.
    pub contended: Hist,
}

pub static SYNC: Sync = Sync {
    sleep: [const { AtomicU64::new(0) }; 4],
    sleep_ticks: [const { AtomicU64::new(0) }; 4],
    wait: [const { AtomicU64::new(0) }; 5],
    wait_ticks: [const { AtomicU64::new(0) }; 5],
    timed_out: [const { AtomicU64::new(0) }; 5],
    signal: [const { AtomicU64::new(0) }; 3],
    locks: [const { AtomicU64::new(0) }; 4],
    sleepers: Hist::new(),
    pollers: Hist::new(),
    spin_counts: Hist::new(),
    contended: Hist::new(),
};

// ---------------------------------------------------------------------------------------------------------------

struct Thread {
    handle: Handle,
    name: String,
    start: String,
    cyc: u64,
    kt: i64,
    ut: i64,
    cs: u32,
    seen: bool,
}

struct State {
    threads: HashMap<u32, Thread>,
    lines: u64,
    frames: f64,
    at: std::time::Instant,
    proc_times: u64,
    sys: (u64, u64),
    jobs_last: HashMap<u32, [u64; 9]>,
}

// SAFETY: the handles are process-wide kernel handles, used under the mutex only.
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// (tid, kernel 100 ns, user 100 ns, context switches, priority) of each thread of this process.
fn snapshot() -> Vec<(u32, i64, i64, u32, i32)> {
    let mut buf: Vec<u64> = vec![0; 1 << 18];
    loop {
        let mut ret = 0u32;
        // SAFETY: our buffer and its size in bytes.
        let st = unsafe { NtQuerySystemInformation(5, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut ret) };
        if st == 0xC000_0004u32 as i32 {
            let want = (ret as usize / 8 + 4096).max(buf.len() * 2);
            buf = vec![0; want];
            continue;
        }
        if st < 0 {
            return Vec::new();
        }
        break;
    }
    // SAFETY: no arguments.
    let me = unsafe { GetCurrentProcessId() } as u64;
    let bytes = buf.as_ptr().cast::<u8>();
    let rd32 = |o: usize| unsafe { bytes.add(o).cast::<u32>().read_unaligned() };
    let rd64 = |o: usize| unsafe { bytes.add(o).cast::<u64>().read_unaligned() };
    let mut off = 0usize;
    loop {
        let n = rd32(off + 4) as usize;
        if rd64(off + 0x50) == me {
            return (0..n)
                .map(|i| {
                    let t = off + 0x100 + i * 0x50;
                    (rd64(t + 0x30) as u32, rd64(t) as i64, rd64(t + 8) as i64, rd32(t + 0x40), rd32(t + 0x3c) as i32)
                })
                .collect();
        }
        let next = rd32(off) as usize;
        if next == 0 {
            return Vec::new();
        }
        off += next;
    }
}

fn describe(h: Handle) -> String {
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: our handle and a place for the system's text, freed here.
    unsafe {
        if GetThreadDescription(h, &mut text) >= 0 && !text.is_null() {
            let len = (0..256).take_while(|&i| *text.add(i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            LocalFree(text.cast());
            return s;
        }
    }
    String::new()
}

fn start_of(h: Handle, title: (usize, usize)) -> String {
    let mut at = 0usize;
    // SAFETY: our handle; class 9 = ThreadQuerySetWin32StartAddress, a pointer-sized answer.
    let st = unsafe { NtQueryInformationThread(h, 9, (&raw mut at).cast(), 8, std::ptr::null_mut()) };
    if st < 0 || at == 0 {
        return "?".into();
    }
    if at >= title.0 && at < title.0 + title.1 {
        return format!("title+{:#x}", at - title.0);
    }
    let mut module = 0isize;
    // SAFETY: an address lookup, no reference taken (FROM_ADDRESS | UNCHANGED_REFCOUNT).
    if unsafe { GetModuleHandleExW(6, at as *const u16, &mut module) } != 0 && module != 0 {
        let mut name = [0u16; 260];
        // SAFETY: our buffer.
        let n = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), 260) } as usize;
        let full = String::from_utf16_lossy(&name[..n]);
        let base = full.rsplit(['\\', '/']).next().unwrap_or(&full).to_ascii_lowercase();
        return format!("{base}+{:#x}", at - module as usize);
    }
    format!("{at:#x}")
}

fn title_range() -> (usize, usize) {
    let base = crate::hlehooks::readback::image() as usize;
    if base == 0 {
        return (0, 0);
    }
    // SAFETY: the title's mapped image headers (DOS e_lfanew, then the optional header's SizeOfImage).
    let size = unsafe {
        let pe = std::ptr::read_volatile((base + 0x3c) as *const u32) as usize;
        std::ptr::read_volatile((base + pe + 0x18 + 0x38) as *const u32) as usize
    };
    (base, size)
}

/// tid -> pool of the title's job workers (as `poolmeter` finds them).
fn pools() -> HashMap<u32, usize> {
    let mut out = HashMap::new();
    let base = crate::hlehooks::readback::image() as usize;
    if base == 0 {
        return out;
    }
    for p in 0..4usize {
        let obj = base + 0x71bfd00 + p * 0x40;
        // SAFETY: the title's pool object in its .data; read as plain values.
        let (records, count) = unsafe { (std::ptr::read_volatile(obj as *const u64), std::ptr::read_volatile((obj + 0x14) as *const u32)) };
        if records < 0x1_0000 || records >> 47 != 0 || count > 64 {
            continue;
        }
        for i in 0..count as usize {
            // SAFETY: the title's worker records; `+0` an open thread handle.
            let h = unsafe { std::ptr::read_volatile((records as usize + i * 0x40) as *const u64) } as Handle;
            // SAFETY: a query on the title's handle.
            let tid = unsafe { GetThreadId(h) };
            if tid != 0 {
                out.insert(tid, p);
            }
        }
    }
    out
}

fn group_of(t: &Thread, pool: Option<usize>) -> String {
    if let Some(p) = pool {
        return format!("title job pool {p}");
    }
    if !t.name.is_empty() {
        let n = t.name.trim_end_matches(|c: char| c.is_ascii_digit());
        let n = n.trim_end_matches(['-', ' ', '_']);
        return format!("[{n}]");
    }
    format!("<{}>", t.start)
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    if !on() || frames <= 0.0 {
        return;
    }
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let st = guard.get_or_insert_with(|| State {
        threads: HashMap::new(),
        lines: 0,
        frames: 0.0,
        at: std::time::Instant::now(),
        proc_times: 0,
        sys: (0, 0),
        jobs_last: HashMap::new(),
    });
    st.lines += 1;
    st.frames += frames;
    if st.lines != 1 && st.lines % every() != 0 {
        return;
    }
    let first = st.lines == 1;
    let title = title_range();
    let snap = snapshot();
    let pools = pools();
    let r = rate();
    // Per-thread deltas: (tid, group, cycles, kernel, user, cs, prio, name/start).
    let mut rows: Vec<(u32, String, u64, i64, i64, u32, i32, String)> = Vec::new();
    for t in st.threads.values_mut() {
        t.seen = false;
    }
    let mut started = 0;
    for &(tid, kt, ut, cs, prio) in &snap {
        let t = st.threads.entry(tid).or_insert_with(|| {
            started += 1;
            // SAFETY: a thread of this process; THREAD_QUERY_INFORMATION | THREAD_QUERY_LIMITED_INFORMATION.
            let handle = unsafe { OpenThread(0x0040 | 0x0800, 0, tid) };
            let start = if handle.is_null() { "?".into() } else { start_of(handle, title) };
            Thread { handle, name: String::new(), start, cyc: 0, kt: 0, ut: 0, cs: 0, seen: false }
        });
        t.seen = true;
        if t.name.is_empty() && !t.handle.is_null() {
            t.name = describe(t.handle);
        }
        let mut cyc = t.cyc;
        if !t.handle.is_null() {
            // SAFETY: our open handle.
            unsafe { QueryThreadCycleTime(t.handle, &mut cyc) };
        }
        let d = (cyc.saturating_sub(t.cyc), kt - t.kt, ut - t.ut, cs.wrapping_sub(t.cs));
        (t.cyc, t.kt, t.ut, t.cs) = (cyc, kt, ut, cs);
        if !first {
            let label = if t.name.is_empty() { t.start.clone() } else { format!("{} ({})", t.name, t.start) };
            rows.push((tid, group_of(t, pools.get(&tid).copied()), d.0, d.1, d.2, d.3, prio, label));
        }
    }
    // Ended in the window: their last cycles through the kept handle, then let go.
    let ended: Vec<u32> = st.threads.iter().filter(|(_, t)| !t.seen).map(|(&tid, _)| tid).collect();
    for tid in &ended {
        if let Some(t) = st.threads.remove(tid) {
            if !t.handle.is_null() {
                let mut cyc = t.cyc;
                // SAFETY: our handle, still valid for an ended thread; closed here.
                unsafe {
                    QueryThreadCycleTime(t.handle, &mut cyc);
                    CloseHandle(t.handle);
                }
                if !first {
                    rows.push((*tid, format!("{} (ended)", group_of(&t, None)), cyc.saturating_sub(t.cyc), 0, 0, 0, 0, t.start.clone()));
                }
            }
        }
    }
    let (mut c, mut e, mut pk, mut pu) = (0u64, 0u64, 0u64, 0u64);
    // SAFETY: queries into our own values.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut pk, &mut pu) };
    let (mut idle, mut kern, mut user) = (0u64, 0u64, 0u64);
    // SAFETY: as above.
    unsafe { GetSystemTimes(&mut idle, &mut kern, &mut user) };
    let now = std::time::Instant::now();
    let wall = now.duration_since(st.at).as_secs_f64();
    let frames = st.frames;
    let proc_d = (pk + pu).saturating_sub(st.proc_times);
    let sys_busy = ((kern + user).saturating_sub(st.sys.0) as f64 - idle.saturating_sub(st.sys.1) as f64) / 1e7 / wall.max(1e-9);
    st.proc_times = pk + pu;
    st.sys = (kern + user, idle);
    st.at = now;
    st.frames = 0.0;
    let job_rows: Vec<(u32, [u64; 9])> = JOB
        .threads
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(tid, c)| {
            (*tid, [
                c.jobs.load(Relaxed),
                c.empty.load(Relaxed),
                c.polls.load(Relaxed),
                c.poll_ticks.load(Relaxed),
                c.done.load(Relaxed),
                c.done_ticks.load(Relaxed),
                c.sleeps.load(Relaxed),
                c.sleep_ticks.load(Relaxed),
                c.wakes.load(Relaxed),
            ])
        })
        .collect();
    let mut job_d: HashMap<u32, [u64; 9]> = HashMap::new();
    for (tid, now) in &job_rows {
        let last = st.jobs_last.insert(*tid, *now).unwrap_or([0; 9]);
        let mut d = [0u64; 9];
        for k in 0..9 {
            d[k] = now[k].saturating_sub(last[k]);
        }
        job_d.insert(*tid, d);
    }
    drop(guard);
    if first || frames <= 0.0 {
        return;
    }
    let ms = |cyc: u64| cyc as f64 / r / 1e3 / frames;
    let t100 = |t: i64| t as f64 / 1e4 / frames;
    let total: u64 = rows.iter().map(|r| r.2).sum();
    let frame_ms = wall * 1e3 / frames;
    tracing::info!(
        "thread meter (VICTORY_THREAD_METER) window: {:.0} frames, {:.2} ms a frame; all threads {:.1} processor-ms a frame ({:.2} processors), \
         GetProcessTimes {:.1} ms a frame; the machine {:.2} processors busy; {} threads alive, {} new, {} ended",
        frames,
        frame_ms,
        ms(total),
        ms(total) / frame_ms,
        proc_d as f64 / 1e4 / frames,
        sys_busy,
        snap.len(),
        started,
        ended.len(),
    );
    // Groups.
    let mut groups: HashMap<String, (usize, u64, i64, i64, u64, Vec<i32>)> = HashMap::new();
    for r in &rows {
        let g = groups.entry(r.1.clone()).or_default();
        g.0 += 1;
        g.1 += r.2;
        g.2 += r.3;
        g.3 += r.4;
        g.4 += u64::from(r.5);
        if !g.5.contains(&r.6) {
            g.5.push(r.6);
        }
    }
    let mut gs: Vec<_> = groups.into_iter().collect();
    gs.sort_by(|a, b| b.1.1.cmp(&a.1.1));
    let mut quiet = (0usize, 0u64, 0u64);
    for (name, (n, cyc, kt, ut, cs, mut prios)) in gs {
        if ms(cyc) < 0.05 && (cs as f64 / frames) < 2.0 {
            quiet.0 += n;
            quiet.1 += cyc;
            quiet.2 += cs;
            continue;
        }
        prios.sort_unstable();
        tracing::info!(
            "thread meter group: {name}: {n} threads, {:.2} ms a frame on a processor ({:.2} kernel, {:.2} user by the clock), \
             {:.1} context switches a frame, priority {prios:?}",
            ms(cyc),
            t100(kt),
            t100(ut),
            cs as f64 / frames,
        );
    }
    tracing::info!(
        "thread meter group: (quiet: < 0.05 ms and < 2 switches a frame each group): {} threads, {:.2} ms a frame, {:.1} context switches a frame",
        quiet.0,
        ms(quiet.1),
        quiet.2 as f64 / frames
    );
    // Busy threads one by one.
    rows.sort_by(|a, b| b.2.cmp(&a.2));
    for r in rows.iter().take(48) {
        if ms(r.2) < 0.2 {
            break;
        }
        let jobs = job_d.get(&r.0).map_or(String::new(), |d| {
            let tk = tsc_per_us() * 1e3 * frames;
            format!(
                "; jobs {:.0} a frame ({:.2} ms), polls {:.0} ({:.2} ms), empty pops {:.0}, sleeps {:.1} ({:.2} ms asleep), wakes asked {:.1}",
                d[4] as f64 / frames,
                d[5] as f64 / tk,
                d[2] as f64 / frames,
                d[3] as f64 / tk,
                d[1] as f64 / frames,
                d[6] as f64 / frames,
                d[7] as f64 / tk,
                d[8] as f64 / frames
            )
        });
        tracing::info!(
            "thread meter thread: {} {} [{}]: {:.2} ms a frame on a processor ({:.2} kernel), {:.1} switches a frame, priority {}{jobs}",
            r.0,
            r.7,
            r.1,
            ms(r.2),
            t100(r.3),
            r.5 as f64 / frames,
            r.6,
        );
    }
    job_line(frames, &job_d, &pools);
    sync_line(frames, title.0);
}

fn job_line(frames: f64, d: &HashMap<u32, [u64; 9]>, pools: &HashMap<u32, usize>) {
    if d.is_empty() {
        return;
    }
    let tk = tsc_per_us() * 1e3 * frames;
    let mut by = [[0u64; 9]; 5];
    for (tid, v) in d {
        let p = pools.get(tid).copied().unwrap_or(4);
        for k in 0..9 {
            by[p][k] += v[k];
        }
    }
    for (p, v) in by.iter().enumerate() {
        if v.iter().all(|&x| x == 0) {
            continue;
        }
        tracing::info!(
            "job meter (VICTORY_JOB_METER) pool {}: per frame jobs finished {:.0} ({:.2} ms from pop to next pop), polls (jobs queued again, not done) {:.0} \
             ({:.2} ms), empty pops {:.0}, sleeps {:.1} ({:.2} ms asleep, summed), wakes asked {:.1}",
            if p == 4 { "?".to_string() } else { p.to_string() },
            v[4] as f64 / frames,
            v[5] as f64 / tk,
            v[2] as f64 / frames,
            v[3] as f64 / tk,
            v[1] as f64 / frames,
            v[6] as f64 / frames,
            v[7] as f64 / tk,
            v[8] as f64 / frames,
        );
    }
    let fmt = |h: &Hist| {
        h.take_top(10)
            .iter()
            .map(|(k, c, t)| format!("{k:#x} {:.1}/frame {:.3} ms", *c as f64 / frames, *t as f64 / tk))
            .collect::<Vec<_>>()
            .join(", ")
    };
    tracing::info!("job meter: polls by job function (title rva): {}", fmt(&JOB.polls_by));
    tracing::info!("job meter: finished jobs by job function (title rva): {}", fmt(&JOB.done_by));
}

fn sync_line(frames: f64, title: usize) {
    let s = &SYNC;
    let take = |a: &[AtomicU64]| a.iter().map(|x| x.swap(0, Relaxed)).collect::<Vec<u64>>();
    let sleep = take(&s.sleep);
    let wait = take(&s.wait);
    if sleep.iter().chain(&wait).all(|&x| x == 0) {
        return;
    }
    let tk = tsc_per_us() * 1e3 * frames;
    let sleep_t = take(&s.sleep_ticks);
    let wait_t = take(&s.wait_ticks);
    let out = take(&s.timed_out);
    let sig = take(&s.signal);
    let locks = take(&s.locks);
    let f = |v: &[u64]| v.iter().map(|&x| format!("{:.1}", x as f64 / frames)).collect::<Vec<_>>().join("/");
    let t = |v: &[u64]| v.iter().map(|&x| format!("{:.2}", x as f64 / tk)).collect::<Vec<_>>().join("/");
    tracing::info!(
        "sync meter (VICTORY_SYNC_METER) per frame: Sleep(0/1/2-15/16+ ms) {} calls, {} ms asleep; waits by timeout (0/1-2 ms/3-100/>100/INFINITE) {} calls, \
         {} ms waited, {} timed out; SetEvent/ReleaseSemaphore/ResetEvent {}; EnterCriticalSection {:.0} ({:.1} contended), SRW exclusive {:.0} ({:.1} contended)",
        f(&sleep),
        t(&sleep_t),
        f(&wait),
        t(&wait_t),
        f(&out),
        f(&sig),
        locks[0] as f64 / frames,
        locks[1] as f64 / frames,
        locks[2] as f64 / frames,
        locks[3] as f64 / frames,
    );
    let fmt = |h: &Hist, rva: bool| {
        h.take_top(10)
            .iter()
            .map(|(k, c, t)| {
                let k = if rva && title != 0 && *k as usize >= title && (*k as usize) < title + 0x1000_0000 {
                    format!("title+{:#x}", *k as usize - title)
                } else {
                    format!("{k:#x}")
                };
                format!("{k} {:.1}/frame {:.3} ms", *c as f64 / frames, *t as f64 / tk)
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    tracing::info!("sync meter: Sleep(0|1) callers: {}", fmt(&s.sleepers, true));
    tracing::info!("sync meter: short-timeout waits (0-2 ms) callers: {}", fmt(&s.pollers, true));
    tracing::info!("sync meter: contended locks by caller: {}", fmt(&s.contended, true));
    tracing::info!("sync meter: critical sections made with a spin count, by count (since the last line): {}", fmt(&s.spin_counts, false));
}
