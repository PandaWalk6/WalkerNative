//! Diagnostics: which host copies' bytes cross the bus, and which way: per
//! copy (title address, bytes) what was sent up and what shaders wrote that
//! was fetched, a frame; and how many different 64 KiB pieces of it. Every
//! five seconds, the eight that move most. A copy fetched every frame with
//! no uploads is worth checking for CPU accesses before deferring readback.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

/// Of a copy, each way (up, fetched): bytes, and the pieces (64 KiB).
#[derive(Default)]
struct Moved {
    bytes: [u64; 2],
    pieces: [HashSet<u32>; 2],
}

pub(super) const UP: usize = 0;
pub(super) const FETCHED: usize = 1;

static MOVED: Mutex<Option<HashMap<(u64, u64), Moved>>> = Mutex::new(None);

/// The common title-memory copy path, and the engine's observed locks.
#[repr(usize)]
pub(crate) enum CpuAccess {
    RuntimeRead,
    ReadLock,
    WriteLock,
}

#[derive(Default)]
struct Accessed {
    calls: u64,
    bytes: u64,
    pieces: HashSet<u32>,
    sites: HashMap<(&'static str, u32), (u64, u64)>,
}

impl Accessed {
    fn note(&mut self, (base, size): (u64, u64), address: u64, bytes: u64) -> u64 {
        let from = address.max(base);
        let to = address.saturating_add(bytes).min(base + size);
        if from >= to {
            return 0;
        }
        self.calls += 1;
        self.bytes += to - from;
        self.pieces.extend(((from - base) >> 16) as u32..=((to - base - 1) >> 16) as u32);
        to - from
    }
}

/// `VICTORY_BUFFER_TRACE_RANGE` selects an exact hexadecimal base and length.
/// Otherwise select a width in hexadecimal bytes (`VICTORY_BUFFER_TRACE_BYTES`)
/// or whole MiB (`VICTORY_BUFFER_TRACE_MB`). The first fetched copy is followed.
/// Records are diagnostic only and have 64 KiB overlap granularity.
static TRACE_SPAN: OnceLock<(u64, u64)> = OnceLock::new();
static CPU_ACCESS: Mutex<Option<[Accessed; 3]>> = Mutex::new(None);

fn parse_trace_range(value: &str) -> Option<(u64, u64)> {
    let (base, len) = value.split_once(',')?;
    let hex = |part: &str| u64::from_str_radix(part.trim().trim_start_matches("0x"), 16).ok();
    let (base, len) = (hex(base)?, hex(len)?);
    (len != 0 && base.checked_add(len).is_some()).then_some((base, len))
}

pub(crate) fn trace_matches((base, len): (u64, u64)) -> bool {
    static SELECTOR: OnceLock<Option<(Option<u64>, u64)>> = OnceLock::new();
    let selector = SELECTOR.get_or_init(|| {
        if let Ok(value) = std::env::var("VICTORY_BUFFER_TRACE_RANGE") {
            let range = parse_trace_range(&value);
            if range.is_none() {
                tracing::warn!("invalid VICTORY_BUFFER_TRACE_RANGE, expected hexadecimal base,length");
            }
            return range.map(|(base, len)| (Some(base), len));
        }
        if let Ok(value) = std::env::var("VICTORY_BUFFER_TRACE_BYTES") {
            let bytes = u64::from_str_radix(value.trim().trim_start_matches("0x"), 16).ok()?;
            return (bytes != 0).then_some((None, bytes));
        }
        let mib = std::env::var("VICTORY_BUFFER_TRACE_MB").ok()?.parse::<u64>().ok()?;
        Some((None, mib.checked_mul(1 << 20)?))
    });
    len != 0
        && base.checked_add(len).is_some()
        && selector.is_some_and(|(wanted_base, wanted_len)| {
            wanted_len == len && wanted_base.is_none_or(|at| at == base)
        })
}

pub(crate) fn trace_pages() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_BUFFER_TRACE_PAGES").is_some_and(|v| v == "1"))
}

pub(crate) fn page_ranges(pieces: impl IntoIterator<Item = u32>) -> String {
    let mut sorted: Vec<_> = pieces.into_iter().collect();
    sorted.sort_unstable();
    sorted.dedup();
    let mut ranges = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let first = sorted[i];
        let mut last = first;
        i += 1;
        while i < sorted.len() && sorted[i] - last == 1 {
            last = sorted[i];
            i += 1;
        }
        ranges.push(if first == last { first.to_string() } else { format!("{first}-{last}") });
    }
    ranges.join(",")
}

#[track_caller]
pub(crate) fn trace_cpu_access(kind: CpuAccess, address: u64, bytes: u64) {
    let Some(&(base, size)) = TRACE_SPAN.get() else { return };
    if bytes == 0 || address >= base + size || address.saturating_add(bytes) <= base {
        return;
    }
    let mut access = CPU_ACCESS.lock().unwrap_or_else(|e| e.into_inner());
    let kind = kind as usize;
    let entry = &mut access.get_or_insert_with(Default::default)[kind];
    let read = entry.note((base, size), address, bytes);
    if kind == CpuAccess::RuntimeRead as usize {
        let caller = std::panic::Location::caller();
        let (calls, total) = entry.sites.entry((caller.file(), caller.line())).or_default();
        *calls += 1;
        *total += read;
    }
}

/// Offsets `ranges` of the copy of `span` (title address, bytes) went `way`.
pub(super) fn moved(way: usize, span: (u64, u64), ranges: impl Iterator<Item = (usize, usize)>) {
    if way == FETCHED && TRACE_SPAN.get().is_none() && trace_matches(span) {
        let _ = TRACE_SPAN.set(span);
    }
    let mut all = MOVED.lock().unwrap_or_else(|e| e.into_inner());
    let m = all.get_or_insert_with(Default::default).entry(span).or_default();
    // (Thousands of runs lie in one piece, one after the other.)
    let mut last = u32::MAX;
    for (from, to) in ranges.filter(|r| r.0 < r.1) {
        m.bytes[way] += (to - from) as u64;
        let (first, end) = ((from >> 16) as u32, ((to - 1) >> 16) as u32);
        if (first, end) != (last, last) {
            m.pieces[way].extend(first..=end);
        }
        last = end;
    }
}

/// For the log, over `frames` frames.
pub(super) fn line(frames: f64) {
    let all = MOVED.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
    if let Some(&(start, size)) = TRACE_SPAN.get() {
        let taken = CPU_ACCESS.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
        let fetched = all.get(&(start, size)).map(|m| &m.pieces[FETCHED]);
        let fetched_pieces = fetched.map_or(0, HashSet::len);
        crate::watch::readprobe::sample(start as usize, size as usize, fetched);
        if trace_pages() {
            let cpu = page_ranges(taken.iter().flat_map(|a| a.pieces.iter().copied()));
            let up = page_ranges(all.get(&(start, size)).iter().flat_map(|m| m.pieces[UP].iter().copied()));
            let back = page_ranges(fetched.into_iter().flatten().copied());
            tracing::info!(
                "buffer page traffic {start:#x}+{size:#x}: frame={} cpu=[{cpu}] up=[{up}] fetched=[{back}]",
                crate::frame::current()
            );
        }
        for (kind, access) in ["runtime read requests", "engine read locks", "engine write locks"].into_iter().zip(taken) {
            let overlap = fetched.map_or(0, |pieces| access.pieces.intersection(pieces).count());
            tracing::info!(
                "buffer CPU access {start:#x}+{size:#x}: {kind}, {} calls / {} bytes across {} pieces, {overlap} of {fetched_pieces} fetched pieces also accessed",
                access.calls, access.bytes, access.pieces.len()
            );
            let mut sites: Vec<_> = access.sites.into_iter().collect();
            sites.sort_unstable_by_key(|&((file, line), (_, bytes))| (std::cmp::Reverse(bytes), file, line));
            for ((file, line), (calls, bytes)) in sites.into_iter().take(8) {
                tracing::info!("buffer CPU read site {start:#x}+{size:#x}: {file}:{line}, {calls} calls / {bytes} bytes");
            }
        }
    }
    // (Copy-back investigation, `VICTORY_BACK_READ_PROBE=1`) Every copy's landed blocks sampled.
    if crate::watch::readprobe::back_on() {
        let fetched: Vec<((usize, usize), Vec<u32>)> = all
            .iter()
            .filter(|(_, m)| !m.pieces[FETCHED].is_empty())
            .map(|(&(start, len), m)| ((start as usize, len as usize), m.pieces[FETCHED].iter().copied().collect()))
            .collect();
        crate::watch::readprobe::sample_all(&fetched);
    }
    let writers = census_on().then(|| DECLARED.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default());
    let mut all: Vec<_> = all.into_iter().collect();
    all.sort_by_key(|(_, m)| std::cmp::Reverse(m.bytes[0] + m.bytes[1]));
    let mb = |b: u64| b as f64 / 1e6 / frames.max(1.0);
    let sum = |way: usize| all.iter().map(|(_, m)| m.bytes[way]).sum::<u64>();
    // Copies that only move one way.
    let only = |way: usize| all.iter().filter(|(_, m)| m.bytes[1 - way] == 0).map(|(_, m)| m.bytes[way]).sum::<u64>();
    tracing::info!(
        "landings in title memory looked at by refreshes per frame (VICTORY_LAND_ECHO=0: sent up): {:.1} MB held already and left, \
         {:.1} MB the title's too",
        mb(crate::shadow::ECHO[0].swap(0, std::sync::atomic::Ordering::Relaxed)),
        mb(crate::shadow::ECHO[1].swap(0, std::sync::atomic::Ordering::Relaxed)),
    );
    tracing::info!(
        "bytes of host copies over the bus per frame: {:.1} MB up ({:.1} of copies nothing was fetched from), {:.1} MB fetched \
         ({:.1} of copies nothing was sent up to), {} copies; the most:",
        mb(sum(UP)),
        mb(only(UP)),
        mb(sum(FETCHED)),
        mb(only(FETCHED)),
        all.len()
    );
    for ((start, len), m) in all.iter().take(8) {
        let both = m.pieces[0].intersection(&m.pieces[1]).count();
        tracing::info!(
            "  {start:#x}+{len:#x}: {:.2} MB up in {} different pieces, {:.2} MB fetched in {}, {both} of them both ways",
            mb(m.bytes[0]),
            m.pieces[0].len(),
            mb(m.bytes[1]),
            m.pieces[1].len()
        );
    }
    // (Copy-back investigation, `VICTORY_BACK_CENSUS=1`) The copies fetched from most, with the passes that
    // declared shader writes into them (per frame: declarations, MB declared).
    let Some(writers) = writers else { return };
    let mut fetched: Vec<_> = all.iter().filter(|(_, m)| m.bytes[1] > 0).collect();
    fetched.sort_by_key(|(_, m)| std::cmp::Reverse(m.bytes[1]));
    let total: u64 = fetched.iter().map(|(_, m)| m.bytes[1]).sum();
    let mut text = Vec::new();
    for ((start, len), m) in fetched.iter().take(16) {
        let both = m.pieces[0].intersection(&m.pieces[1]).count();
        let mut by: Vec<(usize, (u64, u64))> =
            writers.get(&(*start, *len)).map(|w| w.iter().map(|(&p, &v)| (p, v)).collect()).unwrap_or_default();
        by.sort_unstable_by_key(|(_, (_, bytes))| std::cmp::Reverse(*bytes));
        let by: Vec<String> = by
            .iter()
            .take(4)
            .map(|&(p, (n, bytes))| {
                let name = match p {
                    0 => "(no pipeline known)".to_string(),
                    p => crate::pipeline::label(p as crate::object::This).to_string(),
                };
                format!("{name} {:.1}x {:.1} MB", n as f64 / frames.max(1.0), mb(bytes))
            })
            .collect();
        text.push(format!(
            "{start:#x}+{len:#x} fetched {:.2} MB in {} pieces (up {:.2} MB, {both} pieces both ways) by [{}]",
            mb(m.bytes[1]),
            m.pieces[1].len(),
            mb(m.bytes[0]),
            by.join("; ")
        ));
    }
    tracing::info!(
        "copy-back census (VICTORY_BACK_CENSUS=1) per frame: {:.2} MB fetched from {} copies; the most: {}",
        mb(total),
        fetched.len(),
        text.join(" | ")
    );
    // The title's maps against the copies fetched from: by mode; mode-1 (read) bytes; fetched bytes of copies
    // the title mapped for reading, and of copies it never did.
    let maps = std::mem::take(&mut *MAPS.lock().unwrap_or_else(|e| e.into_inner()));
    let inside = |at: usize| fetched.iter().position(|((s, l), _)| (*s as usize..(*s + *l) as usize).contains(&at));
    let mut modes: std::collections::BTreeMap<u32, (u64, u64)> = std::collections::BTreeMap::new();
    let mut read_copies: HashSet<usize> = HashSet::new();
    // (C2) Write-mode (2, 3, 4, 5) maps inside fetched copies, by copy: maps and bytes.
    let mut write_copies: HashMap<usize, (u64, u64, u8)> = HashMap::new();
    let (mut read_in, mut read_in_bytes) = (0u64, 0u64);
    for &(data, len, mode) in &maps {
        let e = modes.entry(mode).or_default();
        e.0 += 1;
        e.1 += u64::from(len);
        if let Some(i) = inside(data) {
            if mode == 1 {
                read_copies.insert(i);
                read_in += 1;
                read_in_bytes += u64::from(len);
            } else if (2..=5).contains(&mode) {
                let w = write_copies.entry(i).or_default();
                w.0 += 1;
                w.1 += u64::from(len);
                w.2 |= 1 << mode;
            }
        }
    }
    // (C2) And every lock window ever opened over a fetched copy (inner-lock hook and `Map`), by mode.
    let mut ever: Vec<String> = Vec::new();
    for ((s, l), m) in fetched.iter().take(16) {
        let (modes, by) = window_modes_over(*s as usize, *l as usize);
        if modes != 0 {
            ever.push(format!(
                "{s:#x}+{l:#x} ({:.2} MB fetched) modes {:#x} by [{}]",
                mb(m.bytes[1]),
                modes,
                by.iter().map(|c| format!("{c:#x}")).collect::<Vec<_>>().join(" ")
            ));
        }
    }
    let mut write_list: Vec<String> = write_copies
        .iter()
        .map(|(&i, &(n, b, m))| {
            format!(
                "{:#x}+{:#x} ({:.3} MB fetched): {:.2}x {:.1} KB modes {:#x}",
                fetched[i].0.0,
                fetched[i].0.1,
                mb(fetched[i].1.bytes[1]),
                n as f64 / frames.max(1.0),
                b as f64 / 1024.0 / frames.max(1.0),
                m
            )
        })
        .collect();
    write_list.sort();
    tracing::info!(
        "copy-back census (C2), write-mode maps (2-5) inside fetched copies per frame: [{}]; lock windows ever opened over \
         the 16 most fetched copies: [{}]",
        write_list.join(", "),
        ever.join(", ")
    );
    let fetched_read: u64 = read_copies.iter().map(|&i| fetched[i].1.bytes[1]).sum();
    let mut read_list: Vec<String> = read_copies
        .iter()
        .map(|&i| format!("{:#x}+{:#x} ({:.3} MB fetched)", fetched[i].0.0, fetched[i].0.1, mb(fetched[i].1.bytes[1])))
        .collect();
    read_list.sort();
    let modes: Vec<String> = modes
        .iter()
        .map(|(m, (n, b))| format!("mode {} {:.1}x {:.1} KB", if *m == u32::MAX { "?".to_string() } else { m.to_string() }, *n as f64 / frames.max(1.0), *b as f64 / 1024.0 / frames.max(1.0)))
        .collect();
    tracing::info!(
        "copy-back census, the title's maps per frame ({} kept): [{}]; mode-1 (read) maps inside fetched copies {:.1} ({:.1} KB); \
         fetched bytes of copies the title mapped for reading {:.2} MB, of copies it never did {:.2} MB; read-mapped copies: [{}]",
        maps.len(),
        modes.join(", "),
        read_in as f64 / frames.max(1.0),
        read_in_bytes as f64 / 1024.0 / frames.max(1.0),
        mb(fetched_read),
        mb(total - fetched_read),
        read_list.join(", ")
    );
}

/// `VICTORY_BACK_CENSUS=1` (diagnostics, default off): the copies fetched
/// from, with the passes that declared shader writes into them.
pub(crate) fn census_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_BACK_CENSUS").is_some_and(|v| v == "1"))
}

/// (Copy-back investigation, `VICTORY_BACK_CENSUS=1`) The title's `ID3D12Resource::Map` calls since the last
/// line: (mapped address, the record's length u32 at `ppData+0x18`, its mode u32 at `ppData+0x3c`), at most 8192.
/// `ghidra-findings-2.md` Q3: the title's inner lock 0x145121690 passes its lock record R as `ppData`; mode 1 is
/// a read window. Read with ReadProcessMemory: other callers' `ppData` may be an 8-byte variable.
static MAPS: Mutex<Vec<(usize, u32, u32)>> = Mutex::new(Vec::new());
/// (C2) At most this many maps kept a 5-s window (8192 before: ~120 maps a frame overflowed it in ~70 frames).
const MAPS_MOST: usize = 1 << 17;

/// (C2, `VICTORY_BACK_CENSUS` / `VICTORY_BACK_READ_PROBE`) Every lock window the title opened since the start,
/// by address: start -> (bytes, the modes seen as a bit mask `1 << mode`, the last opener's RVA at the preferred
/// base, 0 for a `Map` call). From the inner lock's return (`lockmeter::locked`, victory-hle `lockhook`) and from
/// `Map` (whose `ppData` is the inner lock's record when the inner lock calls it). A window covers the whole buffer.
static WINDOWS: Mutex<std::collections::BTreeMap<usize, (usize, u8, u64)>> = Mutex::new(std::collections::BTreeMap::new());
/// (C2) The registry reached its size limit: a later window may be missing, so touches are not classed.
static WINDOWS_FULL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// (C2) The title opened a lock window `[ptr, ptr + bytes)` in `mode` (1 read, 2 write, 3 both, 4 discard, 5 no
/// overwrite); `caller` its opener (0: through `Map`).
pub(crate) fn lock_window(ptr: usize, bytes: usize, mode: u8, caller: u64) {
    if ptr == 0 || bytes == 0 || bytes > 1 << 30 || !(1..=5).contains(&mode) {
        return;
    }
    let mut w = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
    if w.len() >= 1 << 18 && !w.contains_key(&ptr) {
        WINDOWS_FULL.store(true, std::sync::atomic::Ordering::Relaxed);
        return;
    }
    let e = w.entry(ptr).or_insert((bytes, 0, caller));
    e.0 = e.0.max(bytes);
    e.1 |= 1 << mode;
    if caller != 0 {
        e.2 = caller;
    }
}

/// (C2, the read probe's fault handler) The lock window ranges that hold `at`: the modes seen (bit mask), 0 if
/// none ever held it. `try_lock` only (a fault handler): `None` if busy.
pub(crate) fn window_modes_at(at: usize) -> Option<u8> {
    // (A full registry may miss a window: no answer then, as when busy.)
    if WINDOWS_FULL.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    // Busy only for an insert's few instructions: a short spin before giving up.
    let w = (0..4096).find_map(|_| WINDOWS.try_lock().ok().or_else(|| {
        std::hint::spin_loop();
        None
    }))?;
    // Windows may nest (a buffer inside a bigger one): look back over a few starts.
    Some(w.range(..=at).rev().take(16).filter(|(s, (b, _, _))| at < **s + *b).fold(0u8, |m, (_, (_, modes, _))| m | modes))
}

/// (C2) The modes of the lock windows that overlap `[at, at + len)` (bit mask), and their openers.
pub(crate) fn window_modes_over(at: usize, len: usize) -> (u8, Vec<u64>) {
    let w = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
    let end = at.saturating_add(len);
    let mut modes = 0u8;
    let mut by = Vec::new();
    // Starts before `at` reach in only if long; walk all of them below `end` but stop early for the common case.
    for (s, (b, m, c)) in w.range(..end).rev() {
        if *s + *b > at {
            modes |= m;
            if !by.contains(c) && by.len() < 6 {
                by.push(*c);
            }
        }
        if *s + (1 << 30) < at {
            break;
        }
    }
    (modes, by)
}

/// (`resource.rs` `map`) The title mapped `data` with `ppData` = `record`.
pub(crate) fn mapped(data: usize, record: usize) {
    if !(census_on() || crate::watch::readprobe::back_on()) || record == 0 {
        return;
    }
    let mut words = [0u32; 10];
    let mut read = 0usize;
    // SAFETY: reads 40 bytes of our own process into a local; a failure leaves `read` short.
    let ok = unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory(
            windows_sys::Win32::System::Threading::GetCurrentProcess(),
            (record + 0x18) as *const _,
            words.as_mut_ptr().cast(),
            40,
            &mut read,
        )
    } != 0
        && read == 40;
    let (len, mode) = if ok { (words[0], words[9]) } else { (0, u32::MAX) };
    if mode <= 5 {
        lock_window(data, len as usize, mode as u8, 0);
    }
    let mut maps = MAPS.lock().unwrap_or_else(|e| e.into_inner());
    if maps.len() < MAPS_MOST {
        maps.push((data, len, mode));
    }
}

/// Per copy (title address, bytes): by pipeline, declarations and bytes.
static DECLARED: Mutex<Option<HashMap<(u64, u64), HashMap<usize, (u64, u64)>>>> = Mutex::new(None);

thread_local! {
    /// The pipeline whose bindings this thread is preparing (`draw.rs`).
    static PIPELINE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// (`draw.rs`) The bindings of `pipeline` are being prepared on this thread.
pub(crate) fn set_pipeline(pipeline: usize) {
    if census_on() {
        PIPELINE.set(pipeline);
    }
}

/// (`Shadow::gpu_writes`) Shaders of this thread's pipeline may write `bytes`
/// of the copy `span`, and it is to be compared and copied back.
pub(crate) fn declared(span: (u64, u64), bytes: u64) {
    if !census_on() {
        return;
    }
    let pipeline = PIPELINE.get();
    let mut all = DECLARED.lock().unwrap_or_else(|e| e.into_inner());
    let e = all.get_or_insert_with(Default::default).entry(span).or_default().entry(pipeline).or_default();
    e.0 += 1;
    e.1 += bytes;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_trace_accepts_partial_mib_and_rejects_invalid_ranges() {
        assert_eq!(parse_trace_range("0x1000d60000,0x708000"), Some((0x1000d60000, 0x708000)));
        assert_eq!(parse_trace_range("0xffffffffffffffff,0x1"), None);
        assert_eq!(parse_trace_range("0x20000,0"), None);
        assert_eq!(parse_trace_range("0x20000,0x10000,0x30000"), None);
    }

    #[test]
    fn trace_clips_requests_to_the_selected_buffer() {
        let mut accessed = Accessed::default();
        let span = (0x10_0000, 0x4_0000);
        accessed.note(span, 0x0f_fff0, 20);
        accessed.note(span, 0x11_ffff, 2);
        accessed.note(span, 0x13_fff0, u64::MAX);
        accessed.note(span, 0x14_0000, 1);
        accessed.note(span, 0x12_0000, 0);
        assert_eq!(accessed.calls, 3);
        assert_eq!(accessed.bytes, 22);
        assert_eq!(accessed.pieces, HashSet::from([0, 1, 2, 3]));
    }

    #[test]
    fn page_ranges_keep_gaps() {
        assert_eq!(page_ranges([2, 1, 1, 3, 7, 9, 8, 12]), "1-3,7-9,12");
        assert_eq!(page_ranges([]), "");
    }
}
