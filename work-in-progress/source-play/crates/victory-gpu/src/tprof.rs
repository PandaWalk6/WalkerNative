//! (Engineer TP1, 2026-12-03, diagnostics builds only) `VICTORY_TPROF=1`: where the translating threads' time goes,
//! by kind of list call (`fault-sites\translation-profile.md`). Unset or anything but `1`: every hook is one load of a
//! flag set once.
//!
//! - Per call (`list::thin::translate`): the processor's time-stamp counter read before and after the call; the
//!   difference goes to the call's kind in a table of the thread's own, added to shared totals once per piece (no
//!   shared counter is touched per call). ExecuteIndirect is split by its argument kind (noted by
//!   `list::execute_indirect`). The time between two calls (decoding the stream, the loop) is a row of its own, and
//!   so is a piece's bookkeeping outside `translate` (`Recording::run`).
//! - Parts inside the calls ([`part`]): `draw::State::bind` (`copystep::BindSplit`), `State::execute_indirect`
//!   (`copystep::EiSplit`), `State::tables` (`draw::TableSplit`), `prepare_for_once`, the D3D12 draw calls.
//! - Kernel time by kind: every 8th call of a kind that records host commands, the thread's kernel and user times
//!   (`GetThreadTimes`, charged a clock tick at a time: unbiased over many calls) before and after; an empty pair every
//!   16th piece gives what the two reads add themselves.
//! - Repeats from one frame to the next (`VICTORY_TPROF_CENSUS=<n>`, 64 unless given, 0 none): in the frame pairs
//!   (kn-1, kn) every call's keys are kept (its words; with the state the list's calls set before it; the same with
//!   root view addresses left out; with tables, root constants and the call's own words left out); a thread of its own
//!   (`victory-tprof`) matches each such frame's keys against the frame before's, one for one.
//!
//! Its own cost is metered: per call two counter reads (~10-20 ns); the kernel samples and the census are timed
//! outside the calls and reported as "meter".

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Rows: the stream's op codes (`list::thin`, below 64), then ExecuteIndirect by argument kind, then the rest.
pub(crate) const KINDS: usize = 72;
/// ExecuteIndirect: + 0 draw, 1 indexed draw, 2 dispatch, 3 mesh dispatch, 4 other or dropped.
pub(crate) const EI_ROW: usize = 64;
/// Between two calls: decoding the stream, the loop.
pub(crate) const GAP: usize = 70;
/// A piece's bookkeeping outside `translate` (`Recording::run`: taking the piece, handing back, notes).
pub(crate) const BOOK: usize = 71;

/// Parts inside calls ([`part`]), named in [`PART_NAMES`].
pub(crate) const PARTS: usize = 52;
pub(crate) const P_BIND: usize = 0; // + 0..7: copystep::BindSplit's parts
pub(crate) const P_BIND_N: usize = 7;
pub(crate) const P_EI: usize = 8; // + 0..7: copystep::EiSplit's parts
pub(crate) const P_EI_N: usize = 15;
pub(crate) const P_TABLES: usize = 16; // + 0..11: draw::TableSplit's parts
pub(crate) const P_TABLES_N: usize = 27; // + 0..8: draw::TableSplit's counts
pub(crate) const P_PREP_PIPE: usize = 35;
pub(crate) const P_PREP_BIND: usize = 36;
pub(crate) const P_PREP_BUFFERS: usize = 37;
pub(crate) const P_PREP_TARGETS: usize = 38;
pub(crate) const P_DRAW_CALL: usize = 39;
pub(crate) const P_DISPATCH_CALL: usize = 40;
pub(crate) const P_MESH_CALL: usize = 41;
pub(crate) const P_DISPATCH_BIND: usize = 42;
/// (The stutter engineer's two gates, `stutter-causes.md`: texture work inside a list's translation, and the wait for
/// a pipeline being made.) The decoration bake's synchronous texture uploads (`early_textures`' bake branch).
pub(crate) const P_TEX_BAKE: usize = 43;
/// The frame's early texture pass (`early_textures`, its `heap_textures`).
pub(crate) const P_TEX_EARLY: usize = 44;
/// The heap pass's textures (`heap_buffers` -> `heap_textures`).
pub(crate) const P_TEX_HEAP: usize = 45;
/// The whole heap pass (`heap_buffers` once a frame: its buffer views' refreshes begun, and its textures).
pub(crate) const P_HEAP_PASS: usize = 46;
/// `pipeline::make::wait`: a draw waits for a pipeline being made (the frame's budget, `VICTORY_PIPELINE_WAIT_MS`).
pub(crate) const P_PIPE_WAIT: usize = 47;
/// `host::aside::Coming::wait`: a list's close waits for the heap's views found beside it.
pub(crate) const P_ASIDE_WAIT: usize = 48;

const PART_NAMES: [&str; PARTS] = [
    "bind: early textures (picked by index)",
    "bind: heaps, depth, root signature",
    "bind: pipeline, half places, picks",
    "bind: descriptor tables",
    "bind: memory by address, user data",
    "bind: root views",
    "bind: twins written",
    "(binds)",
    "indirect: pipeline and checks",
    "indirect: arguments' host copies",
    "indirect: signature",
    "indirect: refresh/batch/window/clamp",
    "indirect: prepare (bind etc.)",
    "indirect: ExecuteIndirect (D3D12)",
    "indirect: after",
    "(indirect executions run)",
    "tables: groups (needs_snapshot, halves)",
    "tables: direct entries",
    "tables: fresh tables taken whole",
    "tables: fresh tables made readable again",
    "tables: keys hashed and new tables' slots found",
    "tables: (unused)",
    "tables: the rest",
    "tables: new slots: a view made before copied (make_listed)",
    "tables: new slots: made readable (or known ready)",
    "tables: new slots: slot notes",
    "tables: new slots: made from the title's view (make_at, constants, nulls)",
    "(tables calls)",
    "(direct entries)",
    "(fresh tables taken whole)",
    "(fresh tables made readable again)",
    "(new tables)",
    "(new tables' slots)",
    "(slots copied from a view made before in the list)",
    "(new tables with the same descriptors as one made before at another address)",
    "prepare: host pipeline looked up",
    "prepare: bind",
    "prepare: vertex and index buffers (refresh, IASet)",
    "prepare: targets and depth to their states",
    "DrawInstanced / DrawIndexedInstanced (D3D12)",
    "Dispatch (D3D12)",
    "DispatchMesh (D3D12, with its scissor sets and notes)",
    "dispatch: bind (and its notes)",
    "TEXTURES: the decoration bake's synchronous uploads",
    "TEXTURES: the frame's early texture pass",
    "TEXTURES: the heap pass's textures",
    "the heap pass, whole (buffer views begun + its textures)",
    "PIPELINE WAIT: a draw waits for a pipeline being made",
    "a list's close waits for the heap's views (aside)",
    "",
    "",
    "",
];

/// Times a part from its making to its drop ([`part`], counted once).
pub(crate) struct Guard(usize, u64);

impl Guard {
    #[inline]
    pub(crate) fn new(id: usize) -> Self {
        Guard(id, if on() { tsc() } else { 0 })
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if self.1 != 0 {
            part(self.0, tsc().wrapping_sub(self.1), true);
        }
    }
}

/// Whether the meter is on (`VICTORY_TPROF=1`). (Engineer TB1) The translation bench (`list::thin::bench`) turns it
/// on for the loops whose calls it times and off for the others ([`bench_set`]): one load either way.
#[inline]
pub(crate) fn on() -> bool {
    match ON.load(Relaxed) {
        0 => false,
        1 => true,
        _ => {
            let on = std::env::var("VICTORY_TPROF").is_ok_and(|v| v.trim() == "1");
            if on {
                let _ = start();
            }
            ON.store(u8::from(on), Relaxed);
            on
        }
    }
}

/// [`on`]: 0 off, 1 on, 2 not read yet.
static ON: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);

/// (Engineer TB1, `VICTORY_TBENCH`) The bench, with the title held, turns the part timers on or off; what they were.
pub(crate) fn bench_set(on_now: bool) -> bool {
    let was = on();
    if on_now {
        let _ = start();
    }
    ON.store(u8::from(on_now), Relaxed);
    was
}

/// (Engineer TB1, `VICTORY_TBENCH`) The calling thread's part times and counts since the last take ([`part`],
/// [`count`]), taken: they do not reach the shared totals.
pub(crate) fn take_parts() -> Option<([u64; PARTS], [u64; PARTS])> {
    with(|l| (std::mem::replace(&mut l.pt, [0; PARTS]), std::mem::replace(&mut l.pn, [0; PARTS])))
}

/// (Engineer TB1) A part's name.
pub(crate) fn part_name(id: usize) -> &'static str {
    PART_NAMES.get(id).copied().unwrap_or("")
}

/// Frames between census pairs (`VICTORY_TPROF_CENSUS`, 64 unless given; 0 none).
fn census_every() -> u64 {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_TPROF_CENSUS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(64))
}

/// The time-stamp counter.
#[inline(always)]
#[allow(unused_unsafe)]
pub(crate) fn tsc() -> u64 {
    // SAFETY: reads the counter; every x86-64 processor has it.
    unsafe { core::arch::x86_64::_rdtsc() }
}

/// When the meter began: the clock and the counter, for the counter's rate.
fn start() -> &'static (std::time::Instant, u64) {
    static START: OnceLock<(std::time::Instant, u64)> = OnceLock::new();
    START.get_or_init(|| (std::time::Instant::now(), tsc()))
}

/// Counter ticks a millisecond, from the meter's start to now.
fn ticks_per_ms() -> f64 {
    let (at, t0) = *start();
    let ms = at.elapsed().as_secs_f64() * 1000.0;
    if ms < 1.0 { 3.4e6 } else { tsc().wrapping_sub(t0) as f64 / ms }
}

/// This thread's (kernel, user) times so far, 100-ns units (charged a clock tick at a time).
fn thread_times() -> (u64, u64) {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own thread and four valid out pointers.
    unsafe { GetThreadTimes(GetCurrentThread(), &mut created, &mut exited, &mut kernel, &mut user) };
    let v = |f: FILETIME| u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime);
    (v(kernel), v(user))
}

/// One call kept for the census: its row, its ticks, its four keys.
#[derive(Clone, Copy)]
struct Rec {
    kind: u8,
    ticks: u32,
    keys: [u64; 4],
}

/// What a thread adds up between two flushes.
struct Local {
    n: [u64; KINDS],
    t: [u64; KINDS],
    /// Kernel samples: calls sampled, kernel and user 100-ns units in them.
    kn: [u64; KINDS],
    kk: [u64; KINDS],
    ku: [u64; KINDS],
    pn: [u64; PARTS],
    pt: [u64; PARTS],
    /// The meter's own extra work (kernel samples, census), ticks.
    meter: u64,
    /// Heavy calls seen (every 8th is sampled).
    heavy: u64,
    /// The last ExecuteIndirect's argument row offset (`ei_kind`), 4 if none noted.
    ei: usize,
    /// Census: this piece's frame (0: not counted), the list's state, the calls kept.
    census_frame: u64,
    list: Option<Box<ListState>>,
    recs: Vec<Rec>,
    pieces: u64,
}

impl Local {
    const fn new() -> Self {
        Local {
            n: [0; KINDS],
            t: [0; KINDS],
            kn: [0; KINDS],
            kk: [0; KINDS],
            ku: [0; KINDS],
            pn: [0; PARTS],
            pt: [0; PARTS],
            meter: 0,
            heavy: 0,
            ei: 4,
            census_frame: 0,
            list: None,
            recs: Vec::new(),
            pieces: 0,
        }
    }
}

thread_local! {
    static L: RefCell<Local> = const { RefCell::new(Local::new()) };
}

#[inline]
fn with<R>(f: impl FnOnce(&mut Local) -> R) -> Option<R> {
    L.try_with(|l| l.try_borrow_mut().ok().map(|mut l| f(&mut l))).ok().flatten()
}

/// Shared totals since the last line: per row calls, ticks, kernel-sampled calls, their kernel and user time.
static TOT: [[AtomicU64; 5]; KINDS] = [const { [const { AtomicU64::new(0) }; 5] }; KINDS];
static PTOT: [[AtomicU64; 2]; PARTS] = [const { [const { AtomicU64::new(0) }; 2] }; PARTS];
/// Meter ticks, pieces, empty kernel pairs (count, kernel, user).
static MISC: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// (`list::execute_indirect`) The argument kind of the ExecuteIndirect being run (PC numbering: 0 draw, 1 indexed,
/// 2 dispatch, 10 mesh); `None`: dropped or another.
#[inline]
pub(crate) fn ei_kind(kind: Option<u32>) {
    if !on() {
        return;
    }
    let row = match kind {
        Some(0) => 0,
        Some(1) => 1,
        Some(2) => 2,
        Some(10) => 3,
        _ => 4,
    };
    let _ = with(|l| l.ei = row);
}

/// The row of an ExecuteIndirect just run (and forgets it).
pub(crate) fn take_ei_row() -> usize {
    EI_ROW + with(|l| std::mem::replace(&mut l.ei, 4)).unwrap_or(4)
}

/// A part inside a call took `ticks` (count it once if `count`).
#[inline]
pub(crate) fn part(id: usize, ticks: u64, count: bool) {
    let _ = with(|l| {
        if id < PARTS {
            l.pt[id] += ticks;
            l.pn[id] += u64::from(count);
        }
    });
}

/// One more of a counted thing (`(binds)`, `(new tables)` ...).
#[inline]
pub(crate) fn count(id: usize, by: u64) {
    let _ = with(|l| {
        if id < PARTS {
            l.pn[id] += by;
        }
    });
}

/// A timer of a part: [`Part::lap`] adds the time since the last lap to a part.
pub(crate) struct Part(u64);

impl Part {
    #[inline]
    pub(crate) fn begin() -> Self {
        Part(if on() { tsc() } else { 0 })
    }
    #[inline]
    pub(crate) fn lap(&mut self, id: usize) {
        if self.0 == 0 {
            return;
        }
        let now = tsc();
        part(id, now.wrapping_sub(self.0), true);
        self.0 = now;
    }
}

/// A piece is about to be translated: of the recording begun in frame `frame`, whose census state is `state`.
/// Returns the piece's start (0 when off).
pub(crate) fn piece_begin(frame: u64, state: &Mutex<Option<Box<ListState>>>) -> u64 {
    if !on() {
        return 0;
    }
    let now = tsc();
    let every = census_every();
    let counted = every > 0 && frame > 0 && (frame % every == 0 || frame % every == every - 1);
    let taken = if counted { state.lock().unwrap_or_else(|e| e.into_inner()).take().or_else(|| Some(Box::default())) } else { None };
    let empty = with(|l| {
        l.census_frame = if counted { frame } else { 0 };
        l.list = taken;
        l.pieces += 1;
        l.pieces % 16 == 0
    })
    .unwrap_or(false);
    if empty {
        // What two reads of the thread's times add by themselves.
        let a = thread_times();
        let b = thread_times();
        MISC[2].fetch_add(1, Relaxed);
        MISC[3].fetch_add(b.0.wrapping_sub(a.0), Relaxed);
        MISC[4].fetch_add(b.1.wrapping_sub(a.1), Relaxed);
    }
    let end = tsc();
    let _ = with(|l| l.meter += end.wrapping_sub(now));
    now
}

/// The piece begun at `began` ended; `top` when the thread's turn for it began (taking the piece), `translated` when
/// its `translate` ended (the rest is bookkeeping). Flushes this thread's table into the shared totals, and the
/// census calls into the frame's.
pub(crate) fn piece_end(top: u64, began: u64, translated: u64, state: &Mutex<Option<Box<ListState>>>) {
    if began == 0 || top == 0 || translated == 0 {
        return;
    }
    let now = tsc();
    let mut keep: Option<(u64, Vec<Rec>)> = None;
    let mut back: Option<Box<ListState>> = None;
    let _ = with(|l| {
        l.n[BOOK] += 1;
        l.t[BOOK] += now.wrapping_sub(translated) + began.saturating_sub(top);
        for k in 0..KINDS {
            if l.n[k] != 0 || l.t[k] != 0 {
                let row = &TOT[k];
                row[0].fetch_add(std::mem::take(&mut l.n[k]), Relaxed);
                row[1].fetch_add(std::mem::take(&mut l.t[k]), Relaxed);
            }
            if l.kn[k] != 0 {
                let row = &TOT[k];
                row[2].fetch_add(std::mem::take(&mut l.kn[k]), Relaxed);
                row[3].fetch_add(std::mem::take(&mut l.kk[k]), Relaxed);
                row[4].fetch_add(std::mem::take(&mut l.ku[k]), Relaxed);
            }
        }
        for k in 0..PARTS {
            if l.pn[k] != 0 || l.pt[k] != 0 {
                PTOT[k][0].fetch_add(std::mem::take(&mut l.pn[k]), Relaxed);
                PTOT[k][1].fetch_add(std::mem::take(&mut l.pt[k]), Relaxed);
            }
        }
        if l.census_frame != 0 && !l.recs.is_empty() {
            keep = Some((l.census_frame, std::mem::take(&mut l.recs)));
        }
        back = l.list.take();
        l.census_frame = 0;
        MISC[0].fetch_add(std::mem::take(&mut l.meter), Relaxed);
    });
    MISC[1].fetch_add(1, Relaxed);
    if let Some(b) = back {
        *state.lock().unwrap_or_else(|e| e.into_inner()) = Some(b);
    }
    if let Some((frame, recs)) = keep {
        let mut c = CENSUS.lock().unwrap_or_else(|e| e.into_inner());
        c.entry(frame).or_default().extend_from_slice(&recs);
        drop(c);
        // The vector's room back for the next piece.
        let mut recs = recs;
        recs.clear();
        let _ = with(|l| {
            if l.recs.capacity() < recs.capacity() {
                l.recs = recs;
            }
        });
    }
    let end = tsc();
    MISC[0].fetch_add(end.wrapping_sub(now), Relaxed);
}

/// What a call is for the census ([`Calls::after`]): a state setter's slot (its op and which slot), how its value is
/// left out of the looser keys (0 never, 1 a root view's address, 2 a table or root constants), whether it empties
/// the list's state (a reset).
#[derive(Clone, Copy, Default)]
pub(crate) struct Shape {
    pub(crate) slot: Option<u64>,
    pub(crate) mask: u8,
    pub(crate) reset: bool,
    /// Not kept at all (an upload block: its words name a block made for it).
    pub(crate) skip: bool,
}

/// A list's state as its calls set it, for the census keys: per slot the value's hash in each key's variant, and
/// the sums of (slot, value) hashes.
#[derive(Default)]
pub(crate) struct ListState {
    slots: HashMap<u64, [u64; 3]>,
    sums: [u64; 3],
}

#[inline]
fn mix(h: u64, x: u64) -> u64 {
    (h ^ x).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(29) ^ (x >> 17)
}

fn hash_words(row: usize, words: &[u64]) -> u64 {
    words.iter().fold(mix(0xcbf2_9ce4_8422_2325, row as u64), |h, &w| mix(h, w))
}

/// The calls of one translation of a piece (`list::thin::translate`).
pub(crate) struct Calls {
    on: bool,
    prev: u64,
    t0: u64,
    kern: Option<(u64, u64)>,
    census: bool,
}

impl Calls {
    #[inline]
    pub(crate) fn begin() -> Self {
        if !on() {
            return Calls { on: false, prev: 0, t0: 0, kern: None, census: false };
        }
        let census = with(|l| l.census_frame != 0).unwrap_or(false);
        Calls { on: true, prev: tsc(), t0: 0, kern: None, census }
    }

    /// Before a call; `heavy`: one that records host commands (sampled for kernel time).
    #[inline]
    pub(crate) fn before(&mut self, heavy: bool) {
        if !self.on {
            return;
        }
        let now = tsc();
        let sample = with(|l| {
            l.t[GAP] += now.wrapping_sub(self.prev);
            l.n[GAP] += 1;
            if heavy {
                l.heavy += 1;
                l.heavy % 8 == 0
            } else {
                false
            }
        })
        .unwrap_or(false);
        if sample {
            self.kern = Some(thread_times());
            let t = tsc();
            let _ = with(|l| l.meter += t.wrapping_sub(now));
            self.t0 = t;
        } else {
            self.t0 = now;
        }
    }

    /// After a call of row `row` with `words`, shaped `shape` for the census.
    #[inline]
    pub(crate) fn after(&mut self, row: impl FnOnce() -> usize, words: &[u64], shape: impl FnOnce() -> Shape) {
        if !self.on {
            return;
        }
        let t1 = tsc();
        let ticks = t1.wrapping_sub(self.t0);
        let kern = self.kern.take().map(|a| {
            let b = thread_times();
            (b.0.wrapping_sub(a.0), b.1.wrapping_sub(a.1))
        });
        let row = row().min(KINDS - 1);
        let census = self.census;
        let _ = with(|l| {
            l.n[row] += 1;
            l.t[row] += ticks;
            if let Some((k, u)) = kern {
                l.kn[row] += 1;
                l.kk[row] += k;
                l.ku[row] += u;
            }
            if census {
                census_call(l, row, words, ticks, shape());
            }
        });
        if kern.is_some() || census {
            let end = tsc();
            let _ = with(|l| l.meter += end.wrapping_sub(t1));
            self.prev = end;
        } else {
            self.prev = t1;
        }
    }
}

fn census_call(l: &mut Local, row: usize, words: &[u64], ticks: u64, shape: Shape) {
    if shape.skip {
        return;
    }
    let Some(state) = l.list.as_mut() else { return };
    if shape.reset {
        state.slots.clear();
        state.sums = [0; 3];
    }
    let full = hash_words(row, words);
    if let Some(slot) = shape.slot {
        // The value in each variant: the words; without a root view's address; without tables and root constants.
        let v = [full, if shape.mask == 1 { mix(row as u64, 1) } else { full }, if shape.mask >= 1 { mix(row as u64, 2) } else { full }];
        let new: [u64; 3] = std::array::from_fn(|i| mix(slot, v[i]));
        let old = state.slots.insert(slot, new);
        for i in 0..3 {
            if let Some(o) = old {
                state.sums[i] = state.sums[i].wrapping_sub(o[i]);
            }
            state.sums[i] = state.sums[i].wrapping_add(new[i]);
        }
    }
    let shape_only = if shape.slot.is_some() { mix(row as u64, 3) } else { mix(row as u64, 4) };
    let keys = [
        full,
        mix(full, state.sums[0]),
        mix(if shape.mask == 1 { mix(row as u64, 1) } else { full }, state.sums[1]),
        mix(shape_only, state.sums[2]),
    ];
    l.recs.push(Rec { kind: row as u8, ticks: ticks.min(u64::from(u32::MAX)) as u32, keys });
}

/// The census calls by frame, until matched.
static CENSUS: Mutex<std::collections::BTreeMap<u64, Vec<Rec>>> = Mutex::new(std::collections::BTreeMap::new());

/// Census results since the start, per row: calls and ticks of the counted frames, and per key the calls and ticks
/// matched in the frame before; frame pairs matched.
struct Matched {
    n: [u64; KINDS],
    t: [u64; KINDS],
    mn: [[u64; KINDS]; 4],
    mt: [[u64; KINDS]; 4],
    pairs: u64,
}

static MATCHED: Mutex<Matched> =
    Mutex::new(Matched { n: [0; KINDS], t: [0; KINDS], mn: [[0; KINDS]; 4], mt: [[0; KINDS]; 4], pairs: 0 });

/// The census thread: matches each counted frame's calls against the frame before's once both are translated.
fn start_census() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if census_every() == 0 {
        return;
    }
    STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new().name("victory-tprof".into()).spawn(|| {
            loop {
                std::thread::sleep(std::time::Duration::from_millis(500));
                census_pass();
            }
        });
    });
}

fn census_pass() {
    let every = census_every();
    let now = crate::queue::presented();
    let ready: Vec<(u64, Vec<Rec>, Vec<Rec>)> = {
        let mut c = CENSUS.lock().unwrap_or_else(|e| e.into_inner());
        let frames: Vec<u64> = c.keys().copied().collect();
        let mut out = Vec::new();
        for f in frames {
            if f == 0 || f % every != 0 || f + 4 > now {
                continue;
            }
            let (Some(cur), Some(before)) = (c.remove(&f), c.remove(&(f - 1))) else { continue };
            out.push((f, cur, before));
        }
        // Frames that will never be matched (their pair is gone or old).
        c.retain(|&f, _| f + 64 > now);
        out
    };
    for (_, cur, before) in ready {
        let mut m = Matched { n: [0; KINDS], t: [0; KINDS], mn: [[0; KINDS]; 4], mt: [[0; KINDS]; 4], pairs: 1 };
        for v in 0..4 {
            let mut seen: HashMap<u64, u32> = HashMap::with_capacity(before.len());
            for r in &before {
                *seen.entry(r.keys[v]).or_insert(0) += 1;
            }
            for r in &cur {
                let k = usize::from(r.kind);
                if v == 0 {
                    m.n[k] += 1;
                    m.t[k] += u64::from(r.ticks);
                }
                if let Some(c) = seen.get_mut(&r.keys[v])
                    && *c > 0
                {
                    *c -= 1;
                    m.mn[v][k] += 1;
                    m.mt[v][k] += u64::from(r.ticks);
                }
            }
        }
        let mut all = MATCHED.lock().unwrap_or_else(|e| e.into_inner());
        all.pairs += 1;
        for k in 0..KINDS {
            all.n[k] += m.n[k];
            all.t[k] += m.t[k];
            for v in 0..4 {
                all.mn[v][k] += m.mn[v][k];
                all.mt[v][k] += m.mt[v][k];
            }
        }
    }
}

/// For the frame-rate line (`list::thin::line`): `frames` since the last; `name` names a row.
pub(crate) fn line(frames: f64, name: impl Fn(usize) -> &'static str) {
    if !on() {
        return;
    }
    start_census();
    let f = frames.max(1.0);
    let tpm = ticks_per_ms();
    let rows: Vec<[u64; 5]> = TOT.iter().map(|r| std::array::from_fn(|i| r[i].swap(0, Relaxed))).collect();
    let parts: Vec<[u64; 2]> = PTOT.iter().map(|r| std::array::from_fn(|i| r[i].swap(0, Relaxed))).collect();
    let misc: [u64; 5] = std::array::from_fn(|i| MISC[i].swap(0, Relaxed));
    let total: u64 = rows.iter().map(|r| r[1]).sum();
    let mut order: Vec<usize> = (0..KINDS).filter(|&k| rows[k][0] != 0).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(rows[k][1]));
    let ms = |t: u64| t as f64 / tpm;
    let text: Vec<String> = order
        .iter()
        .map(|&k| {
            let r = rows[k];
            let kern = if r[2] > 0 {
                format!(" [kernel {:.2} user {:.2} us/call of {}]", r[3] as f64 / 10.0 / r[2] as f64, r[4] as f64 / 10.0 / r[2] as f64, r[2])
            } else {
                String::new()
            };
            format!("{} {:.0}/f {:.2} us {:.2} ms{}", name(k), r[0] as f64 / f, ms(r[1]) * 1000.0 / r[0] as f64, ms(r[1]) / f, kern)
        })
        .collect();
    tracing::info!(
        "TPROF calls by kind per frame (counter {:.0} MHz): all {:.2} ms in {:.0} calls, pieces {:.1}; meter's own {:.2} ms; empty kernel pairs {} ({:.3} kernel {:.3} user us each); {}",
        tpm / 1000.0,
        ms(total) / f,
        rows.iter().take(GAP).map(|r| r[0]).sum::<u64>() as f64 / f,
        misc[1] as f64 / f,
        ms(misc[0]) / f,
        misc[2],
        misc[3] as f64 / 10.0 / misc[2].max(1) as f64,
        misc[4] as f64 / 10.0 / misc[2].max(1) as f64,
        text.join("; ")
    );
    let ptext: Vec<String> = (0..PARTS)
        .filter(|&k| parts[k][0] != 0 || parts[k][1] != 0)
        .map(|k| {
            let p = parts[k];
            if p[1] == 0 {
                format!("{} {:.0}/f", PART_NAMES[k], p[0] as f64 / f)
            } else {
                format!("{} {:.0}/f {:.2} us {:.2} ms", PART_NAMES[k], p[0] as f64 / f, ms(p[1]) * 1000.0 / p[0].max(1) as f64, ms(p[1]) / f)
            }
        })
        .collect();
    tracing::info!("TPROF parts per frame: {}", ptext.join("; "));
    let m = MATCHED.lock().unwrap_or_else(|e| e.into_inner());
    if m.pairs > 0 {
        let mut order: Vec<usize> = (0..KINDS).filter(|&k| m.n[k] != 0).collect();
        order.sort_by_key(|&k| std::cmp::Reverse(m.t[k]));
        let pct = |a: u64, b: u64| 100.0 * a as f64 / b.max(1) as f64;
        let all_t: u64 = m.t.iter().sum();
        let all_n: u64 = m.n.iter().sum();
        let sum = |v: usize, t: bool| if t { m.mt[v].iter().sum::<u64>() } else { m.mn[v].iter().sum::<u64>() };
        let text: Vec<String> = order
            .iter()
            .take(24)
            .map(|&k| {
                format!(
                    "{} {:.0}/f time {:.1}/{:.1}/{:.1}/{:.1} % calls {:.1}/{:.1}/{:.1}/{:.1} %",
                    name(k),
                    m.n[k] as f64 / m.pairs as f64,
                    pct(m.mt[0][k], m.t[k]),
                    pct(m.mt[1][k], m.t[k]),
                    pct(m.mt[2][k], m.t[k]),
                    pct(m.mt[3][k], m.t[k]),
                    pct(m.mn[0][k], m.n[k]),
                    pct(m.mn[1][k], m.n[k]),
                    pct(m.mn[2][k], m.n[k]),
                    pct(m.mn[3][k], m.n[k]),
                )
            })
            .collect();
        tracing::info!(
            "TPROF repeats against the frame before (since the start, {} frame pairs; keys: words / + state / + state without root view addresses / kind + state without tables, constants, views and own words): all time {:.1}/{:.1}/{:.1}/{:.1} % calls {:.1}/{:.1}/{:.1}/{:.1} %; {}",
            m.pairs,
            pct(sum(0, true), all_t),
            pct(sum(1, true), all_t),
            pct(sum(2, true), all_t),
            pct(sum(3, true), all_t),
            pct(sum(0, false), all_n),
            pct(sum(1, false), all_n),
            pct(sum(2, false), all_n),
            pct(sum(3, false), all_n),
            text.join("; ")
        );
    }
}
