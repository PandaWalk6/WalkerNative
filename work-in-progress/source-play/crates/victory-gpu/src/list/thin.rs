//! List calls that only write down their arguments (`VICTORY_THIN=1`); what
//! they mean is worked out by threads of ours, beside the title's.
//!
//! Why: the title makes 45,000 to 60,000 list calls a frame. Each was
//! translated inside the call, 3.5 us of it, 160 to 190 ms of processor time a
//! frame on the title's five recording threads; its own code between the calls
//! is a tenth of that. Nothing else of the title's frame could go on
//! meanwhile: recording took 55 of 65 ms, and behind it the card stood idle
//! for half the frame (timeline waits-3). On the console such a call writes a
//! few words into the list's memory and the card reads them when the list
//! runs. So it is here now: a call appends its arguments (and copies of what
//! they point at) to a stream of words; threads of ours run the stream, call
//! by call and in order, through the list methods there were before, on a list
//! of ours ([`Recording::back`]) that the title never sees. They begin while
//! the title still records (every [`CHUNK`] words are handed over), several
//! lists at a time. A submission goes into the line of submissions
//! (`crate::queue::behind`) as it was made, by the recordings' names; the
//! thread that serves the line goes on with it when they are translated.
//!
//! What may be looked at later than before, and why that is all right: all
//! that the card of the console looks at when the list runs (descriptor heaps,
//! constants, upload memory, indirect arguments): it must stay as it is until
//! the list has run, and no fence behind the list is set before. What D3D12
//! reads at the call is copied at the call: the arrays and structures passed,
//! and the render target and depth views, whose slots may be written again
//! right after. Objects named (pipelines, resources) must live until the list
//! has run; a recording the title resets or releases without submitting it is
//! not run any further.

use super::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use crate::descriptor::RtvRecord;
use crate::draw::{IndexView, TitleState, VertexView};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::D3D12_VIEWPORT;

/// (Engineer TB1, `VICTORY_TBENCH`, diagnostics) A frame's streams translated again, many times, with the title held:
/// what translation costs, call by call.
#[cfg(feature = "diagnostics")]
pub(crate) mod bench;

/// Words after which a stream is handed to the translating threads.
const CHUNK: usize = 1024;

fn chunk_words() -> usize {
    #[cfg(feature = "diagnostics")]
    {
        static WORDS: OnceLock<usize> = OnceLock::new();
        let words = *WORDS.get_or_init(|| {
            std::env::var("VICTORY_THIN_CHUNK_WORDS")
                .ok()
                .and_then(|value| value.parse().ok())
                .filter(|words| (256..=4096).contains(words))
                .unwrap_or(CHUNK)
        });
        if words != CHUNK && crate::ab::pick("VICTORY_THIN_CHUNK_WORDS") != Some(false) {
            return words;
        }
    }
    CHUNK
}

/// Whether list calls are only written down (`VICTORY_THIN=1`; needs the line
/// of submissions, which it turns on).
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        wanted() && crate::host::host().is_some() && crate::queue::line_on() && {
            start();
            true
        }
    })
}

/// Whether it is asked for.
pub(crate) fn wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_THIN").is_some_and(|v| v == "1"))
}

/// (Round 23, `VICTORY_THIN_BAKE`; port of foxhound v0.8 `list/thin.rs:55-91`, GPL-3.0-or-later, issue #17 there:
/// edsuuu VI-BR-PORT c354528, found by MrEjecutor; 2 by default there, off here) How a list that binds a pipeline of
/// the title's decoration bake is translated: 0 (unset), by our threads like any other, as before; 1, at the title's
/// calls from that bind on, until it binds another pipeline, once what was written of the list before is
/// translated; 2, as 1, and once all that any list handed over before is translated as well. A/B-able by name
/// (`crate::round23`): a phase turned off takes effect at the list's next pipeline bind.
///
/// Why (foxhound's notes): the pass ahead of a bake draw (`crate::draw` `State::early_textures`) uploads into the
/// bake's list every texture slot due at that moment, and a slot that is not due any more was taken by a list
/// recorded, and so submitted, before. That holds when each call is translated at the call. Translated later and
/// several lists at a time, a list recorded after the bake's (and submitted after it) could take a slot first: the
/// bake then sampled a texture whose upload had not run, blocks of coloured noise baked into clothes for the whole
/// scene. A frame has a handful of bake draws. (This tree also uploads a bake's slots that other lists took into a
/// list of its own, synchronously, before the bake draw: `draw::State::flush_for_bake`. The two do not conflict:
/// this one makes the order of translation the title's for those draws.)
fn in_order() -> u8 {
    crate::round23::thin_bake()
}

/// Whether a draw with `pipeline` bound is translated at the call ([`in_order`]). Known at the bind, by the shaders'
/// hashes only (`draw::bake_pipeline`; the draw's own check also looks at its targets, which a bind does not know).
fn bakes(pipeline: This) -> bool {
    in_order() > 0 && !pipeline.is_null() && crate::draw::bake_pipeline(pipeline)
}

/// What a title list keeps: the recording being written and the words of it
/// not handed over yet.
pub(super) struct Front {
    recording: Option<Arc<Recording>>,
    words: Vec<u64>,
    chunk_words: usize,
    closed: bool,
    submitted: bool,
    /// (Round 23, `VICTORY_THIN_BAKE`) Calls are translated here, at the call ([`in_order`]).
    here: bool,
}

impl Default for Front {
    fn default() -> Self {
        Self { recording: None, words: Vec::new(), chunk_words: CHUNK, closed: false, submitted: false, here: false }
    }
}

impl Drop for Front {
    fn drop(&mut self) {
        self.leave();
    }
}

impl Front {
    /// Lets go of the recording there is: one never submitted is not run any
    /// further.
    fn leave(&mut self) {
        if let Some(recording) = self.recording.take()
            && !self.submitted
        {
            recording.abandoned.store(true, Release);
        }
        self.words.clear();
    }

    /// Begins a recording, with `pipeline` bound.
    pub(super) fn begin(&mut self, kind: u32, pipeline: This) {
        self.leave();
        let recording = Arc::new(Recording::new(kind));
        // (Serial-stages trace) A list's recording begins on this thread.
        #[cfg(feature = "diagnostics")]
        crate::crittrace::ev(crate::crittrace::k::LIST_BEGIN, recording.trace_id, u64::from(kind));
        // (Round 23, `VICTORY_THIN_BAKE=2`) Known to the binds of a bake.
        if in_order() > 0 || crate::round23::THIN_BAKE.mode() != 0 || live_kept() {
            let mut live = held(&LIVE);
            if live.len() >= 256 && live.len().is_power_of_two() {
                live.retain(|r| r.strong_count() > 0);
            }
            live.push(Arc::downgrade(&recording));
        }
        self.recording = Some(recording);
        self.chunk_words = chunk_words();
        self.closed = false;
        self.submitted = false;
        self.here = false;
        self.bound(bakes(pipeline));
        self.put(RESET, &[pipeline as u64]);
    }

    /// (Round 23, `VICTORY_THIN_BAKE`; foxhound v0.8 `list/thin.rs:147-171`) A pipeline is bound: whether one of the
    /// bake's ([`in_order`]). From one on calls are translated at the call, once what is due before is translated;
    /// from another one on they are written down again.
    fn bound(&mut self, bakes: bool) {
        if bakes == self.here || self.closed {
            return;
        }
        if !bakes {
            self.here = false;
            return;
        }
        let Some(recording) = self.recording.clone() else { return };
        self.hand_over();
        let began = std::time::Instant::now();
        if in_order() >= 2 {
            let live: Vec<Arc<Recording>> = held(&LIVE).iter().filter_map(std::sync::Weak::upgrade).collect();
            for other in live.iter().filter(|r| !Arc::ptr_eq(r, &recording)) {
                other.caught_up();
            }
        }
        recording.caught_up();
        if crate::round23::meter() {
            crate::round23::add(crate::round23::TB_BINDS, 1);
            crate::round23::add(crate::round23::TB_NS_WAIT, began.elapsed().as_nanos() as u64);
        }
        self.here = true;
    }

    /// (Round 23) Translates what was written just now, here ([`Self::here`]).
    fn run_here(&mut self) {
        let Some(recording) = &self.recording else { return };
        let fresh = held(&WORDS).pop().unwrap_or_else(|| Vec::with_capacity(self.chunk_words + 256));
        let words = std::mem::replace(&mut self.words, fresh);
        let draw = words.first().is_some_and(|&w| {
            let op = w & 0xffff;
            op == Plain::DRAW as u64 || op == Plain::DRAW_INDEXED as u64 || op == Plain::EXECUTE_INDIRECT as u64
        });
        if crate::round23::meter() && draw {
            crate::round23::add(crate::round23::TB_DRAWS, 1);
        }
        recording.translate_one(words);
    }

    #[inline]
    fn put(&mut self, op: u64, args: &[u64]) {
        if self.closed || self.recording.is_none() {
            return;
        }
        self.words.push(op | (args.len() as u64) << 16);
        self.words.extend_from_slice(args);
        if self.here {
            self.run_here();
        } else if self.words.len() >= self.chunk_words {
            self.hand_over();
        }
    }

    /// [`Self::put`] of some words and then the bytes of some things.
    fn put_with(&mut self, op: u64, args: &[u64], blobs: &[&[u8]]) {
        if self.closed || self.recording.is_none() {
            return;
        }
        let at = self.words.len();
        self.words.push(0);
        self.words.extend_from_slice(args);
        for blob in blobs {
            let from = self.words.len();
            self.words.resize(from + blob.len().div_ceil(8), 0);
            // SAFETY: the words just made hold the bytes; plain data.
            unsafe {
                std::ptr::copy_nonoverlapping(blob.as_ptr(), self.words.as_mut_ptr().add(from).cast(), blob.len())
            };
        }
        let len = (self.words.len() - at - 1) as u64;
        self.words[at] = op | len << 16;
        if self.here {
            self.run_here();
        } else if self.words.len() >= self.chunk_words {
            self.hand_over();
        }
    }

    fn hand_over(&mut self) {
        let Some(recording) = &self.recording else { return };
        if self.words.is_empty() {
            return;
        }
        let fresh = held(&WORDS).pop().unwrap_or_else(|| Vec::with_capacity(self.chunk_words + 256));
        let words = std::mem::replace(&mut self.words, fresh);
        #[cfg(feature = "diagnostics")]
        let handed_words = words.len() as u64;
        CHUNKS.fetch_add(1, Relaxed);
        let schedule = {
            let mut inner = held(&recording.inner);
            inner.chunks.push_back(words);
            // (Round 23, `VICTORY_THIN_BAKE`) Counted for [`Recording::caught_up`].
            inner.handed += 1;
            // (Engineer B1, `VICTORY_SPLIT_BIG`) The last piece: the title closed the list.
            inner.title_closed |= self.closed;
            !std::mem::replace(&mut inner.scheduled, true)
        };
        // (Serial-stages trace) A piece handed over; whether that put the recording in the ready line.
        #[cfg(feature = "diagnostics")]
        crate::crittrace::ev(crate::crittrace::k::HAND, recording.trace_id, handed_words | u64::from(schedule) << 63);
        if schedule {
            let mut ready = held(&READY);
            // (`VICTORY_LINE_FIRST`) One the line waits for already goes behind the other wanted ones.
            if recording.wanted.load(Relaxed) {
                let at = wanted_at_front(&ready);
                ready.insert(at, recording.clone());
                WANTED_WAITING.store(wanted_at_front(&ready) as u64, Relaxed);
            } else {
                ready.push_back(recording.clone());
            }
            drop(ready);
            WORK.notify_one();
        }
    }

    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.put(CLOSE, &[]);
        self.closed = true;
        self.hand_over();
        #[cfg(feature = "diagnostics")]
        if let Some(recording) = &self.recording {
            crate::crittrace::ev(crate::crittrace::k::LIST_CLOSE, recording.trace_id, 0);
        }
    }
}

/// Streams' memory to use again.
static WORDS: Mutex<Vec<Vec<u64>>> = Mutex::new(Vec::new());
/// Recordings with words to translate.
static READY: Mutex<VecDeque<Arc<Recording>>> = Mutex::new(VecDeque::new());
static WORK: Condvar = Condvar::new();
/// Lists of ours nobody uses, closed.
static BACKS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// (Round 23, `VICTORY_THIN_BAKE`) The recordings begun, for [`Front::bound`] (some are gone).
static LIVE: Mutex<Vec<std::sync::Weak<Recording>>> = Mutex::new(Vec::new());

/// (Round 23) Whether recordings are kept in [`LIVE`]: once `VICTORY_THIN_BAKE` is named at all (set, or in
/// `VICTORY_AB`), so a phase turned on later finds every recording.
fn live_kept() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("VICTORY_THIN_BAKE").is_some()
            || std::env::var("VICTORY_AB").is_ok_and(|v| v.split(',').any(|s| s.trim() == "VICTORY_THIN_BAKE"))
    })
}
/// Since the last line of the log: streams handed over; calls translated and
/// the microseconds that took (all threads), recordings translated, and
/// recordings let go of in the middle.
static CHUNKS: AtomicU64 = AtomicU64::new(0);
static STATS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// (Engineer S1, `VICTORY_LINE_FIRST=1`, default off) The recordings the line waits for are translated first.
///
/// Why: in the city a fifth of the frames over 50 ms wait 9-28 ms for a tiny list (one piece, under a millisecond of
/// work) that is handed over and queued in [`READY`] while all six threads translate lists submitted after it or not
/// submitted yet, in short pieces (`fault-sites\the-line.md` 6). First handed, first taken knows nothing of what the
/// line needs. With the switch the line, when nothing it holds is free to go, names the recordings its waiting
/// submissions are made of ([`want`]); they move to the front of [`READY`], and a thread that finishes a piece of a
/// recording nobody waits for puts it back (behind the wanted ones) and takes the wanted one.
///
/// What it changes: only which recording a translating thread takes next. Each recording is still translated piece by
/// piece, in order, by one thread at a time (`Inner::scheduled` is untouched: a recording put back stays scheduled, so
/// no other thread can take it twice), and the line still sends in the title's order. The order in which DIFFERENT
/// lists are translated was never fixed (six threads, and a recording that runs dry goes to whichever thread takes it
/// next): every order this makes could happen before. It favours the lists submitted earlier, i.e. it moves the order
/// of translation towards the title's own (the hazard [`in_order`] guards bakes against is made rarer, not likelier).
fn first_on() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_LINE_FIRST") {
        return on;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_LINE_FIRST").is_ok_and(|v| v.trim() == "1"))
}

/// ([`first_on`]) Wanted recordings waiting in [`READY`]; changed only under its lock, read anywhere as a hint.
static WANTED_WAITING: AtomicU64 = AtomicU64::new(0);
/// ([`first_on`]) Since the last line: recordings wanted, moved to the front of [`READY`], put back by a thread for a
/// wanted one.
static FIRST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// (`VICTORY_LINE_FIRST`) The line waits for these recordings (one submission's, in its order): each not translated yet
/// is wanted from now on, and goes to the front of [`READY`] if it waits there.
pub(crate) fn want(recordings: &[Arc<Recording>]) {
    if !first_on() {
        return;
    }
    let mut fresh = false;
    for r in recordings {
        if !r.done() && !r.wanted.swap(true, AcqRel) {
            FIRST[0].fetch_add(1, Relaxed);
            fresh = true;
        }
        // (Engineer B1, `VICTORY_SPLIT_BIG=1`) Its second part with it.
        if !r.done()
            && let Some(second) = held(&r.inner).second.clone()
            && !second.wanted.swap(true, AcqRel)
        {
            fresh = true;
        }
    }
    if !fresh {
        return;
    }
    let mut ready = held(&READY);
    let moved = to_front(&mut ready);
    WANTED_WAITING.store(wanted_at_front(&ready) as u64, Relaxed);
    drop(ready);
    if moved > 0 {
        FIRST[1].fetch_add(moved as u64, Relaxed);
        WORK.notify_one();
    }
}

/// Moves the wanted recordings of `ready` to its front, keeping their order and the others'; how many moved.
fn to_front(ready: &mut VecDeque<Arc<Recording>>) -> usize {
    let lead = wanted_at_front(ready);
    let mut moved = 0;
    let mut at = lead;
    let mut i = lead;
    while i < ready.len() {
        if ready[i].wanted.load(Relaxed) {
            if let Some(r) = ready.remove(i) {
                ready.insert(at, r);
                moved += 1;
            }
            at += 1;
        }
        i += 1;
    }
    moved
}

/// How many recordings at the front of `ready` are wanted.
fn wanted_at_front(ready: &VecDeque<Arc<Recording>>) -> usize {
    ready.iter().take_while(|r| r.wanted.load(Relaxed)).count()
}

/// One recording of a title list: what was written of it and not translated
/// yet, and the list of ours it goes to.
pub(crate) struct Recording {
    kind: u32,
    #[cfg(feature = "diagnostics")]
    pass_record_frame: Option<u64>,
    /// (Serial-stages trace) Its number.
    #[cfg(feature = "diagnostics")]
    trace_id: u64,
    /// (Engineer S1, `VICTORY_CRIT_PIECES`) The title pipeline its translated pieces set last (0: none yet).
    #[cfg(feature = "diagnostics")]
    last_pipeline: std::sync::atomic::AtomicUsize,
    /// (Warped planes, diagnostics) The frame being built when the title began the list (`crate::capture::op`).
    #[cfg(feature = "diagnostics")]
    op_frame: u64,
    /// (Engineer TP1, `VICTORY_TPROF=1`) The list's state as its calls set it, for the census of repeats.
    #[cfg(feature = "diagnostics")]
    tprof: Mutex<Option<Box<crate::tprof::ListState>>>,
    inner: Mutex<Inner>,
    /// Translated to its end.
    done: AtomicBool,
    moved: Condvar,
    abandoned: AtomicBool,
    /// (Engineer S1, `VICTORY_LINE_FIRST`) The line waits for it ([`want`]).
    wanted: AtomicBool,
    /// (Engineer B1, `VICTORY_SPLIT_BIG=1`) Of a second part: the recording it is the second part of.
    first: Option<std::sync::Weak<Recording>>,
}

#[derive(Default)]
struct Inner {
    chunks: VecDeque<Vec<u64>>,
    /// Streams translated (commands may name places in them until the end).
    kept: Vec<Vec<u64>>,
    /// It is among [`READY`] or being translated.
    scheduled: bool,
    /// The list of ours (0: none yet).
    back: usize,
    /// That list was closed by the stream.
    closed: bool,
    /// (Round 23, `VICTORY_THIN_BAKE`) Streams handed over, and of them translated (in order); threads waiting in
    /// [`Recording::caught_up`].
    handed: u64,
    translated: u64,
    waiters: u32,
    /// (Engineer B1, `VICTORY_SPLIT_BIG`) The title closed the list: all of it is handed over.
    title_closed: bool,
    /// Looked at for a split (once the title closed it and two pieces are translated).
    split_looked: bool,
    /// (`verify`) Where it would split: the piece's number among those handed over, the word in it, and the title's
    /// state there, rebuilt from the words before.
    would_split: Option<(u64, usize, TitleState)>,
    /// (`=1`) What both parts share; of the first part, the second (a recording of its own).
    halves: Option<Arc<Halves>>,
    second: Option<Arc<Recording>>,
    /// (`=1`, a second part) Its starting state is on its list, and what it was (checked at the join).
    seeded: bool,
    seed: Option<TitleState>,
    /// (Engineer TB1, `VICTORY_TBENCH`) While the bench keeps streams ([`bench::keeping`]): the recording's pieces,
    /// kept at its close instead of going back to [`WORDS`], and the nanoseconds (and the thread's processor cycles)
    /// its pieces took here.
    #[cfg(feature = "diagnostics")]
    bench_kept: Option<Vec<Vec<u64>>>,
    #[cfg(feature = "diagnostics")]
    bench_ns: u64,
    #[cfg(feature = "diagnostics")]
    bench_cycles: u64,
    #[cfg(feature = "diagnostics")]
    bench_pieces: usize,
}

impl Recording {
    fn new(kind: u32) -> Self {
        Recording {
            kind,
            #[cfg(feature = "diagnostics")]
            pass_record_frame: crate::host::passtimes::thin_record_frame(),
            #[cfg(feature = "diagnostics")]
            trace_id: crate::crittrace::recording_id(),
            #[cfg(feature = "diagnostics")]
            last_pipeline: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(feature = "diagnostics")]
            op_frame: crate::queue::presented() + 1,
            #[cfg(feature = "diagnostics")]
            tprof: Mutex::new(None),
            inner: Mutex::default(),
            done: AtomicBool::new(false),
            moved: Condvar::new(),
            abandoned: AtomicBool::new(false),
            wanted: AtomicBool::new(false),
            first: None,
        }
    }

    pub(crate) fn done(&self) -> bool {
        self.done.load(Acquire)
    }

    /// (Serial-stages trace) Its number.
    #[cfg(feature = "diagnostics")]
    pub(crate) fn trace_id(&self) -> u64 {
        self.trace_id
    }

    /// Waits until it is translated.
    pub(crate) fn wait(&self) {
        let mut inner = held(&self.inner);
        while !self.done() {
            inner = self.moved.wait(inner).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// The list of ours it went to (null: it was never begun).
    pub(crate) fn back(&self) -> This {
        held(&self.inner).back as This
    }

    /// (Round 23, `VICTORY_THIN_BAKE`; foxhound v0.8 `list/thin.rs:350-372`) Waits until all that was handed over of
    /// it by now is translated.
    fn caught_up(&self) {
        let mut inner = held(&self.inner);
        let target = inner.handed;
        inner.waiters += 1;
        while inner.translated < target {
            inner = self.moved.wait(inner).unwrap_or_else(|e| e.into_inner());
        }
        inner.waiters -= 1;
    }

    /// (Round 23) Translates `words` here, on the title's thread: nothing of it is handed over nor being translated
    /// elsewhere ([`Front::here`]); what was handed over before is translated ([`Recording::caught_up`]).
    fn translate_one(&self, words: Vec<u64>) {
        let back = {
            let mut inner = held(&self.inner);
            if inner.back == 0 {
                inner.back = back_list(self.kind) as usize;
            }
            inner.back as This
        };
        let began = std::time::Instant::now();
        #[cfg(feature = "diagnostics")]
        let (trace_t0, trace_c0) = crate::crittrace::begin_cycles();
        let translate = || translate(back, &words, || self.abandoned.load(Acquire));
        #[cfg(feature = "diagnostics")]
        let translate = || crate::capture::with_op_frame(self.op_frame, translate);
        #[cfg(feature = "diagnostics")]
        let (calls, closed) = crate::host::passtimes::with_source_frame(self.pass_record_frame, translate);
        #[cfg(not(feature = "diagnostics"))]
        let (calls, closed) = translate();
        // (Serial-stages trace) A piece translated at the title's call (bit 62).
        #[cfg(feature = "diagnostics")]
        crate::crittrace::stretch_cycles(
            crate::crittrace::k::CHUNK,
            trace_t0,
            trace_c0,
            self.trace_id,
            calls | (words.len() as u64) << 32 | 1 << 62 | u64::from(closed) << 63,
        );
        STATS[0].fetch_add(calls, Relaxed);
        STATS[1].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
        if crate::round23::meter() {
            crate::round23::add(crate::round23::TB_CALLS, calls);
            crate::round23::add(crate::round23::TB_NS_HERE, began.elapsed().as_nanos() as u64);
        }
        crate::host::retire_flush();
        let mut inner = held(&self.inner);
        inner.kept.push(words);
        if closed {
            inner.closed = true;
            let kept = std::mem::take(&mut inner.kept);
            // (Engineer TB1, `VICTORY_TBENCH`) Kept for the bench while it keeps streams.
            #[cfg(feature = "diagnostics")]
            let kept = bench::keep(&mut inner, kept);
            self.done.store(true, Release);
            self.moved.notify_all();
            drop(inner);
            give_back(kept);
            STATS[2].fetch_add(1, Relaxed);
            crate::queue::line_moved();
        }
    }

    /// Translates what there is.
    fn run(self: &Arc<Self>) {
        // (Round 22, `VICTORY_RETIRE_BATCH=1`) What the slot holds let go on
        // this thread goes into the line of retired objects once a chunk (and
        // when this goes, whatever way the run ends).
        let _retired = crate::host::RetireBatch::begin();
        // (Engineer B1, `VICTORY_SPLIT_BIG=1`) A second part holds the recording it is the second part of while it
        // runs: that one's words hold its starting state and the render-target records it names. Gone: the title let
        // go of the list before it was submitted; nothing of it is translated.
        let first_part = self.first.as_ref().map(std::sync::Weak::upgrade);
        if matches!(first_part, Some(None)) {
            let mut inner = held(&self.inner);
            inner.chunks.clear();
            inner.closed = true;
            inner.scheduled = false;
            return;
        }
        let first_part = first_part.flatten();
        let left = || self.abandoned.load(Acquire) || first_part.as_ref().is_some_and(|f| f.abandoned.load(Acquire));
        let mut first_piece = true;
        loop {
            // (Engineer TP1, `VICTORY_TPROF=1`) This turn's start: taking the piece is bookkeeping.
            #[cfg(feature = "diagnostics")]
            let tp_top = if crate::tprof::on() { crate::tprof::tsc() } else { 0 };
            let (chunk, back, at, second) = {
                let mut inner = held(&self.inner);
                // (Engineer B1, `VICTORY_SPLIT_BIG`) Between two pieces of a list the title has closed: split it, or
                // note where it would be split. (Engineer B2) Decided once per list, here, by the switch as it is now
                // (`VICTORY_AB` phases); what follows a split goes by the list's own parts, never by the switch.
                if !inner.split_looked
                    && inner.title_closed
                    && inner.translated >= SPLIT_AFTER
                    && inner.back != 0
                    && self.first.is_none()
                    && split_mode() != 0
                {
                    inner.split_looked = true;
                    let mode = split_now();
                    if mode != 0
                        && let Some(second) = self.plan_split(&mut inner, mode)
                    {
                        drop(inner);
                        ready_second(second);
                        inner = held(&self.inner);
                    }
                }
                if inner.chunks.is_empty() {
                    inner.scheduled = false;
                    // (`VICTORY_SPLIT_BIG=1`) The first part is translated to the split point.
                    let split = inner.halves.is_some() && self.first.is_none();
                    drop(inner);
                    if split {
                        self.first_part_done();
                    }
                    return;
                }
                // (`VICTORY_LINE_FIRST`) Between two pieces: the line waits for a recording no thread has taken, and
                // nobody waits for this one: it goes back (still scheduled: only this thread could take its pieces
                // until then, and only the thread that takes it from `READY` can after) and this thread takes that one.
                if !first_piece
                    && WANTED_WAITING.load(Relaxed) > 0
                    && !self.wanted.load(Relaxed)
                    && first_on()
                {
                    drop(inner);
                    let mut ready = held(&READY);
                    let at = wanted_at_front(&ready);
                    ready.insert(at, self.clone());
                    drop(ready);
                    FIRST[2].fetch_add(1, Relaxed);
                    WORK.notify_one();
                    return;
                }
                let Some(chunk) = inner.chunks.pop_front() else {
                    inner.scheduled = false;
                    return;
                };
                first_piece = false;
                if inner.back == 0 {
                    inner.back = back_list(self.kind) as usize;
                }
                // (`VICTORY_SPLIT_BIG=verify`) The piece the split point is in, or one after it.
                let seq = inner.translated;
                let (at, after) = match &inner.would_split {
                    Some((piece, word, t)) if *piece == seq => (Some((*word, t.clone())), false),
                    Some((piece, ..)) => (None, seq > *piece),
                    None => (None, false),
                };
                let second = match &inner.halves {
                    Some(h) if self.first.is_some() => Second::Real(h.clone()),
                    _ if after => Second::Would,
                    _ => Second::No,
                };
                (chunk, inner.back as This, at, second)
            };
            // (`VICTORY_SPLIT_BIG=1`) A second part's first piece: its starting state first.
            if let Some(first) = &first_part
                && !held(&self.inner).seeded
            {
                self.start_second(back, first);
            }
            let in_second = !matches!(second, Second::No);
            set_second(second);
            #[cfg(feature = "diagnostics")]
            let tp_began = crate::tprof::piece_begin(self.op_frame, &self.tprof);
            let began = std::time::Instant::now();
            // (Engineer TB1, `VICTORY_TBENCH`) The thread's processor cycles too, while the bench keeps streams.
            #[cfg(feature = "diagnostics")]
            let bench_c0 = if bench::keeping() { crate::crit::cycles() } else { 0 };
            #[cfg(feature = "diagnostics")]
            crate::crit::tick();
            #[cfg(feature = "diagnostics")]
            let crit = crate::crit::Stretch::begin();
            #[cfg(feature = "diagnostics")]
            let allocs = crate::copystat::made_here();
            #[cfg(feature = "diagnostics")]
            let (trace_t0, trace_c0) = crate::crittrace::begin_cycles();
            let second_calls = std::cell::Cell::new(0u64);
            let translate = || match &at {
                // (`VICTORY_SPLIT_BIG=verify`) Up to the split point; the state there against the one rebuilt; on.
                Some((word, seed)) => {
                    let word = (*word).min(chunk.len());
                    let (a, closed_a) = translate(back, &chunk[..word], &left);
                    check_seed(back, seed);
                    set_second(Second::Would);
                    let (b, closed_b) = translate(back, &chunk[word..], &left);
                    second_calls.set(b);
                    (a + b, closed_a || closed_b)
                }
                None => translate(back, &chunk, &left),
            };
            #[cfg(feature = "diagnostics")]
            let translate = || crate::capture::with_op_frame(self.op_frame, translate);
            #[cfg(feature = "diagnostics")]
            let (calls, closed) = crate::host::passtimes::with_source_frame(self.pass_record_frame, translate);
            #[cfg(not(feature = "diagnostics"))]
            let (calls, closed) = translate();
            #[cfg(feature = "diagnostics")]
            let tp_done = if tp_began != 0 { crate::tprof::tsc() } else { 0 };
            set_second(Second::No);
            if split_mode() != 0 {
                SPLIT[S_SECOND_CALLS].fetch_add(if in_second { calls } else { second_calls.get() }, Relaxed);
            }
            // (Serial-stages trace) A piece translated: calls, words, whether it closed the list.
            #[cfg(feature = "diagnostics")]
            crate::crittrace::stretch_cycles(
                crate::crittrace::k::CHUNK,
                trace_t0,
                trace_c0,
                self.trace_id,
                calls | (chunk.len() as u64) << 32 | u64::from(closed) << 63,
            );
            // (Engineer S1, `VICTORY_CRIT_PIECES`) What the piece held; a slow one named in the log.
            #[cfg(feature = "diagnostics")]
            if trace_t0 != 0 && crate::crittrace::pieces() {
                piece_said(self, &chunk, trace_t0, trace_c0, calls);
            }
            STATS[0].fetch_add(calls, Relaxed);
            STATS[1].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
            // (Engineer TB1, `VICTORY_TBENCH`) The piece's time as the line above counts it, for the bench's
            // comparison list by list (only while it keeps streams).
            #[cfg(feature = "diagnostics")]
            let (bench_ns, bench_cycles) = if bench_c0 != 0 {
                (began.elapsed().as_nanos() as u64, crate::crit::cycles().wrapping_sub(bench_c0))
            } else {
                (0, 0)
            };
            #[cfg(feature = "diagnostics")]
            if let Some(c) = crit {
                c.end(crate::crit::THIN_WALL, crate::crit::THIN_CYC, crate::crit::THIN_CHUNKS);
            }
            // (Round 22) The chunk for the meter: calls, time, blocks asked of
            // the allocator; and what it retired, put in line.
            #[cfg(feature = "diagnostics")]
            if crate::round22::meter() {
                crate::round22::chunk(calls, began.elapsed().as_nanos() as u64, crate::copystat::made_here().wrapping_sub(allocs));
            }
            crate::host::retire_flush();
            // (Engineer TP1, `VICTORY_TPROF=1`) The piece into the shared totals.
            #[cfg(feature = "diagnostics")]
            crate::tprof::piece_end(tp_top, tp_began, tp_done, &self.tprof);
            let mut inner = held(&self.inner);
            inner.kept.push(chunk);
            #[cfg(feature = "diagnostics")]
            if bench_ns != 0 {
                inner.bench_ns += bench_ns;
                inner.bench_cycles += bench_cycles;
                inner.bench_pieces += 1;
            }
            // (Round 23, `VICTORY_THIN_BAKE`) One more of those handed over is translated.
            inner.translated += 1;
            if inner.waiters > 0 {
                self.moved.notify_all();
            }
            if closed {
                inner.closed = true;
                let kept = std::mem::take(&mut inner.kept);
                // (`VICTORY_SPLIT_BIG=1`) A second part is translated to the title's close: joined with its first
                // part by whichever ends last; the recording is done then.
                if self.first.is_some() {
                    let halves = inner.halves.clone();
                    drop(inner);
                    give_back(kept);
                    if let (Some(h), Some(first)) = (halves, &first_part) {
                        {
                            let mut done = held(&h.done);
                            done[1] = true;
                            h.moved.notify_all();
                        }
                        join(first, &h, self);
                    }
                    continue;
                }
                // (Engineer TB1, `VICTORY_TBENCH`) Kept for the bench while it keeps streams.
                #[cfg(feature = "diagnostics")]
                let kept = bench::keep(&mut inner, kept);
                self.done.store(true, Release);
                self.moved.notify_all();
                drop(inner);
                give_back(kept);
                STATS[2].fetch_add(1, Relaxed);
                crate::queue::line_moved();
            }
        }
    }

    /// (Engineer B1, `VICTORY_SPLIT_BIG`) A graphics list the title has closed, two pieces of it translated: where its
    /// second part would begin (the first pipeline bind in the second half of what is left), unless it holds what is
    /// never split across. `verify`: noted, with the title's state there rebuilt from the words before; `1`: split,
    /// and the second part (a recording of its own) comes back, for [`READY`]. `mode`: [`split_now`] as the list was
    /// looked at.
    fn plan_split(self: &Arc<Self>, inner: &mut Inner, mode: u8) -> Option<Arc<Recording>> {
        if self.kind != 0 {
            return None;
        }
        SPLIT[S_LOOKED].fetch_add(1, Relaxed);
        if in_order() > 0 || live_kept() || super::cut_list(inner.back as This) {
            SPLIT[S_CUT].fetch_add(1, Relaxed);
            return None;
        }
        if inner.chunks.len() < SPLIT_LEFT {
            SPLIT[S_FEW].fetch_add(1, Relaxed);
            return None;
        }
        if inner.chunks.iter().any(|c| never_split(c)) {
            SPLIT[S_NEVER].fetch_add(1, Relaxed);
            return None;
        }
        let Some((m, word)) = split_at(&inner.chunks) else {
            SPLIT[S_NO_BIND].fetch_add(1, Relaxed);
            return None;
        };
        SPLIT[S_SPLIT].fetch_add(1, Relaxed);
        if mode == 2 {
            let began = std::time::Instant::now();
            let mut t = TitleState::default();
            for c in inner.kept.iter().chain(inner.chunks.iter().take(m)) {
                seed_more(&mut t, c);
            }
            seed_more(&mut t, &inner.chunks[m][..word]);
            SPLIT[S_SEED_US].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
            inner.would_split = Some((inner.translated + m as u64, word, t));
            return None;
        }
        // The second part's pieces: the piece the bind is in from the bind on (the words before it stay, in place),
        // and those after it. What stays is translated by this thread, up to the split point.
        let tail: VecDeque<Vec<u64>> = if word == 0 {
            inner.chunks.drain(m..).collect()
        } else {
            let mut tail = VecDeque::from([inner.chunks[m].split_off(word)]);
            tail.extend(inner.chunks.drain(m + 1..));
            tail
        };
        // The words before the split point stay where they are until the recording is done ([`Inner::kept`]; a piece
        // is not written after it is handed over).
        let before = inner.kept.iter().chain(inner.chunks.iter()).map(|c| (c.as_ptr() as usize, c.len())).collect();
        let halves = Arc::new(Halves { before, done: Mutex::new([false; 3]), moved: Condvar::new() });
        let second = Arc::new(Recording::second_of(self, tail, halves.clone()));
        inner.halves = Some(halves);
        inner.second = Some(second.clone());
        Some(second)
    }

    /// (Engineer B1, `VICTORY_SPLIT_BIG=1`) The second part of `first`, from `chunks` on: a recording of its own (and
    /// a list of ours of its own), scheduled; numbered as `first` in the trace.
    fn second_of(first: &Arc<Recording>, chunks: VecDeque<Vec<u64>>, halves: Arc<Halves>) -> Recording {
        let mut r = Recording::new(first.kind);
        #[cfg(feature = "diagnostics")]
        {
            r.pass_record_frame = first.pass_record_frame;
            r.trace_id = first.trace_id;
        }
        r.first = Some(Arc::downgrade(first));
        r.wanted = AtomicBool::new(first.wanted.load(Relaxed));
        let inner = r.inner.get_mut().unwrap_or_else(|e| e.into_inner());
        inner.chunks = chunks;
        inner.scheduled = true;
        inner.title_closed = true;
        inner.split_looked = true;
        inner.halves = Some(halves);
        r
    }

    /// (Engineer B1, `VICTORY_SPLIT_BIG=1`) A second part's list, before its first piece: reset as the title's list
    /// was, with what the title had set before the split point (rebuilt from the first part's words, which `first`
    /// keeps) put on its host list ([`crate::draw::State::replay`]).
    fn start_second(&self, back: This, first: &Recording) {
        let before = held(&self.inner).halves.as_ref().map(|h| h.before.clone()).unwrap_or_default();
        let _alive = first;
        let began = std::time::Instant::now();
        let mut t = TitleState::default();
        for &(at, len) in &before {
            // SAFETY: pieces of `first`, which is alive, kept until it is done and not written after their hand-over.
            seed_more(&mut t, unsafe { std::slice::from_raw_parts(at as *const u64, len) });
        }
        SPLIT[S_SEED_US].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
        let allocator: This = std::ptr::NonNull::<u64>::dangling().as_ptr().cast_const().cast();
        let _ = super::reset(back, allocator, t.pipeline() as This);
        if let Some(host) = super::host_list(back) {
            // SAFETY: a list of ours that only this thread records into.
            let mut state = held(unsafe { &(*back.cast::<List>()).state });
            state.set_title(t.clone());
            state.replay(host);
        }
        let mut inner = held(&self.inner);
        inner.seeded = true;
        inner.seed = Some(t);
    }

    /// (Engineer B1, `VICTORY_SPLIT_BIG=1`) The first part is translated to the split point: its host list closes
    /// there; the second part, if no thread has taken it yet, is translated here; whichever part ends last joins.
    fn first_part_done(self: &Arc<Self>) {
        let (halves, second, back) = {
            let inner = held(&self.inner);
            (inner.halves.clone(), inner.second.clone(), inner.back)
        };
        let (Some(h), Some(second)) = (halves, second) else {
            return;
        };
        if held(&h.done)[0] {
            return;
        }
        let _ = super::close(back as This);
        {
            let mut done = held(&h.done);
            done[0] = true;
            h.moved.notify_all();
        }
        let taken = {
            let mut ready = held(&READY);
            let taken = ready.iter().position(|r| Arc::ptr_eq(r, &second)).and_then(|i| ready.remove(i));
            if taken.as_ref().is_some_and(|r| r.wanted.load(Relaxed)) {
                WANTED_WAITING.store(wanted_at_front(&ready) as u64, Relaxed);
            }
            taken
        };
        if let Some(r) = taken {
            SPLIT[S_BY_FIRST].fetch_add(1, Relaxed);
            r.run();
        }
        join(self, &h, &second);
    }
}

/// (Engineer B1, `VICTORY_SPLIT_BIG`, default off) A big list is translated in two parts on two threads.
///
/// Why: in the city the line's longest waits for one list are the deferred geometry and shadow passes, graphics lists
/// of ~6,000 calls (~1,100 indirect executions) that the title records in ~6 ms and one of our threads translates in
/// ~25 ms, 90 % of it after the title's close (`fault-sites\big-lists.md`). Its pieces are translated by one thread
/// because they go onto one host list with one draw state; the code already continues a list on a new host list at a
/// wait ([`super::cut`]). So: once the title has closed a graphics list, two pieces are translated and six or more
/// are left, the list is cut at the first pipeline bind in the second half of what is left. The pieces from there on
/// are a recording of their own on a list of ours of its own: it starts from the title's state at the split point,
/// rebuilt from the words before it ([`seed_more`], no host list), put on its host list as after a cut, and another
/// thread translates it while this one translates up to the split point. When both are done, the first part's host
/// list (closed at the split point) runs right before the second's, in the same batch ([`super::join_split`]): the
/// title's calls reach D3D12 in their order. Never split: lists with a wait, copies, resolves, writes or a bake
/// pipeline after the split, lists cut already, and with the bake order on. The frame's two texture passes, which
/// take slots for the whole frame, wait in a second part for its first ([`texture_pass`]). `verify`: no split; the
/// state rebuilt for the split point is compared with the list's own when its translation gets there.
///
/// What the run asked for: `1`, `verify` (2) or nothing (0); read once. (Engineer B2) Named in `VICTORY_AB`, the switch
/// is `1` (or `verify` if its variable says so) in the phases that have its bit and off in the others, decided per list
/// when it is looked at ([`split_now`]); this stays non-zero all run, so that a list split in an "on" phase finishes the
/// same way in an "off" one (its second part, the texture-pass gate, the join, the counters).
fn split_mode() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| {
        let asked = match std::env::var("VICTORY_SPLIT_BIG").as_deref().map(str::trim) {
            Ok("1") => 1,
            Ok("verify") => 2,
            _ => 0,
        };
        #[cfg(feature = "diagnostics")]
        let in_ab = crate::ab::bit("VICTORY_SPLIT_BIG").is_some();
        #[cfg(not(feature = "diagnostics"))]
        let in_ab = false;
        split_asked(asked, in_ab)
    })
}

/// (`VICTORY_SPLIT_BIG`, engineer B2) The run's mode from its variable and whether `VICTORY_AB` names the switch.
fn split_asked(asked: u8, in_ab: bool) -> u8 {
    if in_ab { asked.max(1) } else { asked }
}

/// (`VICTORY_SPLIT_BIG`, engineer B2) The mode a list looked at now goes by: the run's, or off in a `VICTORY_AB` phase
/// without the switch.
fn split_now() -> u8 {
    split_in_phase(split_mode(), split_phase())
}

/// (`VICTORY_SPLIT_BIG`) Whether the switch is on in the `VICTORY_AB` phase under way, if it is named there.
fn split_phase() -> Option<bool> {
    #[cfg(feature = "diagnostics")]
    return crate::ab::pick("VICTORY_SPLIT_BIG");
    #[cfg(not(feature = "diagnostics"))]
    None
}

fn split_in_phase(mode: u8, phase: Option<bool>) -> u8 {
    if phase == Some(false) { 0 } else { mode }
}

/// (`VICTORY_SPLIT_BIG`) Pieces translated before a list is looked at, and pieces left at least.
const SPLIT_AFTER: u64 = 2;
const SPLIT_LEFT: usize = 6;
/// Since the last line: lists looked at, split (or would be); not split: an op never split across, no bind in the
/// second half, too few pieces left, cut or bake order; microseconds rebuilding states; states compared, different;
/// second parts about to take the early / heap texture pass; waits of a second part for its first, their
/// microseconds, given up; second parts translated by their first part's thread; joins, joins without a new list for
/// the second part's; calls in second parts.
static SPLIT: [AtomicU64; 18] = [const { AtomicU64::new(0) }; 18];
const S_LOOKED: usize = 0;
const S_SPLIT: usize = 1;
const S_NEVER: usize = 2;
const S_NO_BIND: usize = 3;
const S_FEW: usize = 4;
const S_CUT: usize = 5;
const S_SEED_US: usize = 6;
const S_CHECKED: usize = 7;
const S_DIFFERENT: usize = 8;
const S_PASS: usize = 9;
const S_WAITS: usize = 11;
const S_WAIT_US: usize = 12;
const S_GIVEN_UP: usize = 13;
const S_BY_FIRST: usize = 14;
const S_JOINED: usize = 15;
const S_NO_LIST: usize = 16;
const S_SECOND_CALLS: usize = 17;
/// (`VICTORY_SPLIT_BIG`) Since the last line: states that differed, by the first field that did.
static DIFFERENT: Mutex<Vec<(&'static str, u64)>> = Mutex::new(Vec::new());

/// (`VICTORY_SPLIT_BIG=1`) What the two parts of a split recording share.
struct Halves {
    /// The words before the split point, in order (address, words): the first part's, kept until it is done.
    before: Vec<(usize, usize)>,
    /// The first part translated to the split point, the second to the title's close, the two joined.
    done: Mutex<[bool; 3]>,
    moved: Condvar,
}

/// (`VICTORY_SPLIT_BIG`) What the piece this thread translates is: not a second part, one in `verify` (after the
/// point where it would split), or one (`=1`).
enum Second {
    No,
    Would,
    Real(Arc<Halves>),
}

thread_local! {
    static SECOND: std::cell::RefCell<Second> = const { std::cell::RefCell::new(Second::No) };
}

fn set_second(second: Second) {
    SECOND.with_borrow_mut(|s| *s = second);
}

/// (`VICTORY_SPLIT_BIG`) The frame's early texture pass (`kind` 0) or heap pass (1), which take the frame's due
/// texture slots into the list that runs them, is about to be run by this thread: in a second part it first waits
/// (at most 50 ms) until the first part is translated, so that a draw of the first part that samples a slot finds it
/// due as it would unsplit. Counted (`verify`: what would wait).
pub(super) fn texture_pass(kind: usize) {
    if split_mode() == 0 {
        return;
    }
    let halves = SECOND.with_borrow(|s| match s {
        Second::No => None,
        Second::Would => {
            SPLIT[S_PASS + kind.min(1)].fetch_add(1, Relaxed);
            None
        }
        Second::Real(h) => Some(h.clone()),
    });
    let Some(h) = halves else {
        return;
    };
    SPLIT[S_PASS + kind.min(1)].fetch_add(1, Relaxed);
    let mut done = held(&h.done);
    if done[0] {
        return;
    }
    let began = std::time::Instant::now();
    SPLIT[S_WAITS].fetch_add(1, Relaxed);
    let most = std::time::Duration::from_millis(50);
    while !done[0] {
        let Some(left) = most.checked_sub(began.elapsed()) else {
            SPLIT[S_GIVEN_UP].fetch_add(1, Relaxed);
            break;
        };
        done = h.moved.wait_timeout(done, left).unwrap_or_else(|e| e.into_inner()).0;
    }
    SPLIT[S_WAIT_US].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
}

/// (`VICTORY_SPLIT_BIG=1`) A second part goes into [`READY`] behind the wanted ones (among them if it is wanted).
fn ready_second(second: Arc<Recording>) {
    let mut ready = held(&READY);
    let at = wanted_at_front(&ready);
    ready.insert(at, second);
    WANTED_WAITING.store(wanted_at_front(&ready) as u64, Relaxed);
    drop(ready);
    WORK.notify_one();
}

/// (`VICTORY_SPLIT_BIG=1`) Both parts are translated: the recording's list of ours runs the first part's host list
/// before the second's ([`super::join_split`]) and the recording is done. Once, by whichever part ended last.
fn join(first: &Arc<Recording>, h: &Halves, second: &Recording) {
    {
        let mut done = held(&h.done);
        if !(done[0] && done[1]) || done[2] {
            return;
        }
        done[2] = true;
    }
    let first_back = held(&first.inner).back;
    let (second_back, seed) = {
        let mut inner = held(&second.inner);
        (inner.back, inner.seed.take())
    };
    // (Check) What the first part left set is what the second part started from.
    if let Some(seed) = seed {
        check_seed(first_back as This, &seed);
    }
    if !super::join_split(first_back as This, second_back as This) {
        // Its list has no host list for a next use: not given back (`Recording::drop`).
        held(&second.inner).back = 0;
        SPLIT[S_NO_LIST].fetch_add(1, Relaxed);
    }
    SPLIT[S_JOINED].fetch_add(1, Relaxed);
    let kept = {
        let mut inner = held(&first.inner);
        inner.closed = true;
        let kept = std::mem::take(&mut inner.kept);
        first.done.store(true, Release);
        first.moved.notify_all();
        kept
    };
    give_back(kept);
    STATS[2].fetch_add(1, Relaxed);
    crate::queue::line_moved();
}

/// (`VICTORY_SPLIT_BIG`) The title's state rebuilt for a split point against the state list `back` has there.
fn check_seed(back: This, seed: &TitleState) {
    // SAFETY: a list of ours that only this thread records into now.
    let live = held(unsafe { &(*back.cast::<List>()).state }).title();
    SPLIT[S_CHECKED].fetch_add(1, Relaxed);
    let Some(field) = seed.differs(&live) else {
        return;
    };
    SPLIT[S_DIFFERENT].fetch_add(1, Relaxed);
    {
        let mut d = held(&DIFFERENT);
        match d.iter_mut().find(|(f, _)| *f == field) {
            Some(e) => e.1 += 1,
            None => d.push((field, 1)),
        }
    }
    static SAID: AtomicU64 = AtomicU64::new(0);
    if SAID.fetch_add(1, Relaxed) < 8 {
        tracing::warn!(field, rebuilt = ?seed, live = ?live, "VICTORY_SPLIT_BIG: the state rebuilt for a list's second part is not the list's own at the split point");
    }
}

/// (`VICTORY_SPLIT_BIG`) Where a list's second part begins: the first pipeline bind in the pieces of the second half
/// of `chunks` (the piece, the word); none without one.
fn split_at(chunks: &VecDeque<Vec<u64>>) -> Option<(usize, usize)> {
    for m in chunks.len() / 2..chunks.len() {
        let c = &chunks[m];
        let mut i = 0;
        while i < c.len() {
            if c[i] & 0xffff == Plain::SET_PIPELINE as u64 {
                return Some((m, i));
            }
            i += 1 + (c[i] >> 16) as usize;
        }
    }
    None
}

/// (`VICTORY_SPLIT_BIG`) Whether `stream` holds a call a list is never split across: a wait for a memory value (a
/// cut of its own), a copy, a resolve, a write of a value, a reset, a bind of a bake pipeline.
fn never_split(stream: &[u64]) -> bool {
    const NEVER: [u64; 10] = [
        Plain::WAIT_VALUE as u64,
        Plain::WAIT_VALUE64 as u64,
        Plain::COPY_BUFFER as u64,
        Plain::COPY_RESOURCE as u64,
        Plain::COPY_RESOURCE_X as u64,
        Plain::COPY_MEMORY as u64,
        Plain::RESOLVE as u64,
        Plain::RESOLVE_QUERIES as u64,
        Plain::WRITE32 as u64,
        Plain::WRITE64 as u64,
    ];
    let mut i = 0;
    while i < stream.len() {
        let (op, len) = (stream[i] & 0xffff, (stream[i] >> 16) as usize);
        let first = stream.get(i + 1).copied().unwrap_or(0);
        i += 1 + len;
        if op == RESET
            || op == COPY_TEXTURE
            || op == EXTERNAL
            || NEVER.contains(&op)
            || (op == Plain::SET_PIPELINE as u64 && first != 0 && crate::draw::bake_pipeline(first as This))
        {
            return true;
        }
    }
    false
}

/// `count` things at `items`, or none.
fn items_of<'a, T>(items: *const T, count: usize) -> &'a [T] {
    if items.is_null() || count == 0 {
        return &[];
    }
    // SAFETY: in the stream, `count` of them.
    unsafe { std::slice::from_raw_parts(items, count) }
}

/// (`VICTORY_SPLIT_BIG`) `t` after the calls of `stream`, as [`translate`] makes them, the title's state alone
/// ([`TitleState`]): what [`translate`] passes to the list methods, decoded the same way.
fn seed_more(t: &mut TitleState, stream: &[u64]) {
    let mut i = 0;
    while i < stream.len() {
        let (op, len) = (stream[i] & 0xffff, (stream[i] >> 16) as usize);
        let w = &stream[(i + 1).min(stream.len())..(i + 1 + len).min(stream.len())];
        i += 1 + len;
        let a = |k: usize| w.get(k).copied().unwrap_or(0);
        let n = a(0) as usize;
        match op {
            RESET => t.reset(a(0) as This),
            x if x == Plain::SET_PIPELINE as u64 => t.set_pipeline(a(0) as This),
            x if x == Plain::TOPOLOGY as u64 => t.set_topology(a(0) as u32),
            x if x == Plain::STENCIL_REF as u64 => t.set_stencil_ref(a(0) as u32),
            x if x == Plain::DEPTH_BOUNDS as u64 => t.set_depth_bounds(<f32 as Word>::unword(a(0)), <f32 as Word>::unword(a(1))),
            x if x == Plain::COMPUTE_TABLE as u64 => t.set_table(true, a(0) as u32, a(1)),
            x if x == Plain::GRAPHICS_TABLE as u64 => t.set_table(false, a(0) as u32, a(1)),
            x if x == Plain::COMPUTE_CONSTANT as u64 => t.set_constants(true, a(0) as u32, &[a(1) as u32], a(2) as u32),
            x if x == Plain::GRAPHICS_CONSTANT as u64 => t.set_constants(false, a(0) as u32, &[a(1) as u32], a(2) as u32),
            x if x == Plain::COMPUTE_VIEW as u64 => t.set_view(true, a(0) as u32, a(1)),
            x if x == Plain::GRAPHICS_VIEW as u64 => t.set_view(false, a(0) as u32, a(1)),
            VIEWPORTS => t.set_viewports(items_of(at(w, 1, n), n)),
            SCISSORS => t.set_scissors(items_of(at(w, 1, n), n)),
            // SAFETY: four floats in the stream, or null.
            BLEND_FACTOR => t.set_blend_factor(unsafe { at::<[f32; 4]>(w, 1, n).as_ref() }),
            HEAPS => t.set_heaps(items_of(at(w, 1, n), n)),
            COMPUTE_CONSTANTS | GRAPHICS_CONSTANTS => {
                let count = a(1) as usize;
                t.set_constants(op == COMPUTE_CONSTANTS, a(0) as u32, items_of(at(w, 2, count), count), (a(0) >> 32) as u32);
            }
            // SAFETY: a view in the stream, or null.
            INDEX_BUFFER => t.set_index_buffer(unsafe { at::<IndexView>(w, 1, n).as_ref() }),
            VERTEX_BUFFERS => {
                let (start, count) = (a(0) as u32, (a(0) >> 32) as u32);
                if a(1) != 0 {
                    t.set_vertex_buffers(start, items_of(at_or::<VertexView>(w, 2), count as usize));
                } else {
                    t.clear_vertex_buffers(start, count);
                }
            }
            TARGETS => {
                let place = |k: usize| w[3 + k * RECORD..].as_ptr() as u64;
                let mut handles = [0u64; 8];
                for (k, h) in handles.iter_mut().enumerate().take(n) {
                    if a(1) >> k & 1 != 0 {
                        *h = place(k);
                    }
                }
                let depth = if a(2) != 0 { place(n) } else { 0 };
                t.set_targets(&handles[..n.min(8)], depth);
            }
            _ => {}
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let inner = self.inner.get_mut().unwrap_or_else(|e| e.into_inner());
        give_back(inner.chunks.drain(..).chain(std::mem::take(&mut inner.kept)).collect());
        if inner.back != 0 {
            if !inner.closed {
                // Left in the middle.
                STATS[3].fetch_add(1, Relaxed);
                super::close(inner.back as This);
            }
            held(&BACKS).push(inner.back);
        }
    }
}

fn give_back(streams: Vec<Vec<u64>>) {
    let mut words = held(&WORDS);
    for mut s in streams {
        if words.len() < 1024 && s.capacity() <= 16 * CHUNK {
            s.clear();
            words.push(s);
        }
    }
}

/// (Engineer S1, `VICTORY_CRIT_PIECES`, diagnostics) What the piece `stream` of `recording` just translated held,
/// as an event after its CHUNK ([`crate::crittrace::k::PIECE`]); when it took at least
/// `VICTORY_CRIT_PIECES_LOG_MS` (4 unless given) a line in the log with the programs it ran (the pipelines it set, and
/// the one set before it). Reads the words again; translates nothing.
#[cfg(feature = "diagnostics")]
fn piece_said(recording: &Recording, stream: &[u64], t0: u64, c0: u64, calls: u64) {
    let (mut i, mut n) = (0usize, [0u64; 8]);
    let mut set: Vec<u64> = Vec::new();
    let before = recording.last_pipeline.load(Relaxed) as u64;
    while i < stream.len() {
        let (op, len) = (stream[i] & 0xffff, (stream[i] >> 16) as usize);
        let first = stream.get(i + 1).copied().unwrap_or(0);
        i += 1 + len;
        let class = match op {
            x if x == Plain::DRAW as u64 || x == Plain::DRAW_INDEXED as u64 => 0,
            x if x == Plain::DISPATCH as u64
                || x == Plain::DISPATCH_X as u64
                || x == Plain::DISPATCH_MESH as u64
                || x == Plain::DISPATCH_MESH_X as u64 =>
            {
                1
            }
            x if x == Plain::EXECUTE_INDIRECT as u64 => 2,
            x if x == Plain::SET_PIPELINE as u64 => {
                if set.len() < 4 && !set.contains(&first) {
                    set.push(first);
                }
                recording.last_pipeline.store(first as usize, Relaxed);
                3
            }
            x if x == Plain::COMPUTE_TABLE as u64
                || x == Plain::GRAPHICS_TABLE as u64
                || x == Plain::COMPUTE_CONSTANT as u64
                || x == Plain::GRAPHICS_CONSTANT as u64
                || x == Plain::COMPUTE_VIEW as u64
                || x == Plain::GRAPHICS_VIEW as u64
                || x == COMPUTE_CONSTANTS
                || x == GRAPHICS_CONSTANTS
                || x == INDEX_BUFFER
                || x == VERTEX_BUFFERS
                || x == HEAPS =>
            {
                4
            }
            x if x == Plain::COPY_BUFFER as u64
                || x == Plain::COPY_RESOURCE as u64
                || x == Plain::COPY_RESOURCE_X as u64
                || x == Plain::COPY_MEMORY as u64
                || x == Plain::RESOLVE as u64
                || x == Plain::RESOLVE_QUERIES as u64
                || x == COPY_TEXTURE =>
            {
                5
            }
            x if x == BARRIER || x == BARRIER_GROUPS || x == Plain::SYNC as u64 => 6,
            RESET => {
                if first != 0 {
                    recording.last_pipeline.store(first as usize, Relaxed);
                }
                7
            }
            _ => 7,
        };
        n[class] += 1;
    }
    let w = |k: usize| n[k].min(0xffff);
    crate::crittrace::ev(
        crate::crittrace::k::PIECE,
        recording.trace_id,
        w(0) | w(1) << 16 | w(2) << 32 | w(3) << 48,
    );
    // (The event's third word: put the rest in a second event of the same kind with the recording's bit 63 set.)
    crate::crittrace::ev(
        crate::crittrace::k::PIECE,
        recording.trace_id | 1 << 63,
        w(4) | w(5) << 16 | w(6) << 32 | w(7) << 48,
    );
    let wall_ms = crate::crittrace::ticks_ms(crate::crittrace::ticks().saturating_sub(t0));
    let log_ms = {
        static MS: OnceLock<f64> = OnceLock::new();
        *MS.get_or_init(|| std::env::var("VICTORY_CRIT_PIECES_LOG_MS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(4.0))
    };
    if wall_ms < log_ms {
        return;
    }
    let cpu_ms = crate::crittrace::cycles_ms(crate::crit::cycles().wrapping_sub(c0));
    let name = |p: u64| crate::pipeline::label(p as usize as This).to_string();
    let programs: Vec<String> = set.iter().map(|&p| name(p)).collect();
    tracing::info!(
        "slow piece (VICTORY_CRIT_PIECES): recording {} kind {}, {:.1} ms, {:.1} on a processor, {} calls ({} words): draws {}, dispatches {}, indirect {}, pipelines set {}, tables and root arguments {}, copies {}, barriers {}, other {}; set before it: {}; set in it: {:?}",
        recording.trace_id,
        recording.kind,
        wall_ms,
        cpu_ms,
        calls,
        stream.len(),
        n[0],
        n[1],
        n[2],
        n[3],
        n[4],
        n[5],
        n[6],
        n[7],
        if before != 0 { name(before) } else { "none".into() },
        programs
    );
}

/// A list of ours, closed.
fn back_list(kind: u32) -> This {
    if let Some(back) = held(&BACKS).pop() {
        // SAFETY: a list of ours nobody uses.
        unsafe { (*(back as *mut List)).kind = kind };
        return back as This;
    }
    let list: This = Box::into_raw(super::boxed(kind, std::ptr::null(), false)).cast_const().cast();
    super::close(list);
    list
}

/// Whether the extra translating threads work ([`start`]; `VICTORY_THIN_EXTRA`).
fn extra_on() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_THIN_EXTRA") {
        return on;
    }
    // (Critical-thread investigation) `VICTORY_CRIT_PACK` decides the extras when the package names them.
    #[cfg(feature = "diagnostics")]
    if crate::crit::pack_has("VICTORY_THIN_EXTRA") && crate::crit::pack_live() {
        return crate::crit::pack_on();
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_THIN_EXTRA").is_none_or(|v| v != "0"))
}

fn start() {
    let threads = std::env::var("VICTORY_THIN_THREADS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(8usize).clamp(1, 32);
    // (`VICTORY_THIN_BASE`, 4 unless given) Threads past this many are extras:
    // they translate only while `VICTORY_THIN_EXTRA` is on (on unless given; live
    // through `VICTORY_AB`), so one run can compare both counts.
    let base = std::env::var("VICTORY_THIN_BASE").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(4usize);
    for i in 0..threads {
        let extra = i >= base;
        let worker = move || {
            crate::cores::keep_many_on_fast_cores("victory-list");
            crate::queue::no_drain_here();
            // (Engineer S1, `VICTORY_CRIT_PIECES`) Long spans of ours on this thread go into the trace.
            #[cfg(feature = "diagnostics")]
            crate::crittrace::record_long_spans_here();
            loop {
                if extra && !extra_on() {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                    continue;
                }
                let recording = {
                    let mut ready = held(&READY);
                    let mut taken = None;
                    loop {
                        if extra && !extra_on() {
                            // Stood aside: the wake-up goes on to a thread that works.
                            drop(ready);
                            WORK.notify_one();
                            break;
                        }
                        match ready.pop_front() {
                            Some(r) => {
                                // (`VICTORY_LINE_FIRST`) A wanted one taken leaves the count of those waiting.
                                if r.wanted.load(Relaxed) {
                                    WANTED_WAITING.store(wanted_at_front(&ready) as u64, Relaxed);
                                }
                                taken = Some(r);
                                break;
                            }
                            None => ready = WORK.wait(ready).unwrap_or_else(|e| e.into_inner()),
                        }
                    }
                    match taken {
                        Some(r) => r,
                        None => continue,
                    }
                };
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| recording.run())).is_err() {
                    crate::host::fail(format_args!("a thread that translates lists panicked"));
                }
            }
        };
        if let Err(e) = std::thread::Builder::new().name(format!("victory-list-{i}")).spawn(worker) {
            tracing::warn!(error = %e, "a thread less to translate lists");
        }
    }
    tracing::info!(threads, "list calls are written down and translated by threads of ours (VICTORY_THIN=1)");
}

/// The recordings of submitted lists, in order (one that was not begun is left
/// out).
pub(crate) fn submitted(lists: &[This]) -> Arc<[Arc<Recording>]> {
    let recordings: Arc<[Arc<Recording>]> = lists
        .iter()
        .filter(|l| !l.is_null())
        .filter_map(|&l| {
            // SAFETY: the title passes its lists, which nobody records into now.
            let front = unsafe { &mut (*l.cast_mut().cast::<List>()).thin };
            front.close();
            front.submitted = true;
            front.recording.clone()
        })
        .collect();
    // (Engineer TB1, `VICTORY_TBENCH`) The lists of the frame the bench translates again.
    #[cfg(feature = "diagnostics")]
    if bench::keeping() {
        bench::submitted(&recordings);
    }
    recordings
}

/// For the frame-rate line.
pub(crate) fn line(frames: f64) {
    if !wanted() || !on() {
        return;
    }
    // (Engineer TP1, `VICTORY_TPROF=1`) The translation profile's lines.
    #[cfg(feature = "diagnostics")]
    crate::tprof::line(frames, tprof_name);
    let s: Vec<f64> = STATS.iter().map(|s| s.swap(0, Relaxed) as f64 / frames).collect();
    tracing::info!(
        "list calls translated by threads of ours per frame (VICTORY_THIN): {:.0} in {:.1} ms (all threads), {:.1} lists, {:.1} pieces; left in the middle {:.2}",
        s[0],
        s[1] / 1000.0,
        s[2],
        CHUNKS.swap(0, Relaxed) as f64 / frames,
        s[3]
    );
    let mode = split_mode();
    if mode != 0 {
        let v: [u64; 18] = SPLIT.each_ref().map(|c| c.swap(0, Relaxed));
        let f = frames.max(1.0);
        let per = |i: usize| v[i] as f64 / f;
        let different: String = std::mem::take(&mut *held(&DIFFERENT)).iter().map(|(k, n)| format!(", {k} {n}")).collect();
        tracing::info!(
            "big lists in two parts (VICTORY_SPLIT_BIG={}) per frame: graphics lists looked at {:.2}, {} {:.2} (calls in second parts {:.0}); not split: a call never split across {:.2}, no pipeline bind in the second half {:.2}, under 6 pieces left {:.2}, cut at a wait or bake order on {:.2}; states rebuilt in {:.3} ms a frame, compared with the list's own {}, DIFFERENT {}{}; second parts about to take the frame's early texture pass {:.2}, heap pass {:.2}; second parts waited for their first {:.2} ({:.3} ms a frame, given up after 50 ms {}); second parts translated by their first part's thread {:.2}; joined {:.2}, without a new list {}",
            format!(
                "{}{}",
                if mode == 2 { "verify" } else { "1" },
                match split_phase() {
                    Some(true) => "; A/B phase on now",
                    Some(false) => "; A/B phase off now",
                    None => "",
                }
            ),
            per(S_LOOKED),
            if mode == 2 { "would be split" } else { "split" },
            per(S_SPLIT),
            per(S_SECOND_CALLS),
            per(S_NEVER),
            per(S_NO_BIND),
            per(S_FEW),
            per(S_CUT),
            v[S_SEED_US] as f64 / 1000.0 / f,
            v[S_CHECKED],
            v[S_DIFFERENT],
            different,
            per(S_PASS),
            per(S_PASS + 1),
            per(S_WAITS),
            v[S_WAIT_US] as f64 / 1000.0 / f,
            v[S_GIVEN_UP],
            per(S_BY_FIRST),
            per(S_JOINED),
            v[S_NO_LIST]
        );
    }
    if first_on() {
        let [wanted, moved, put_back] = FIRST.each_ref().map(|c| c.swap(0, Relaxed) as f64 / frames);
        tracing::info!(
            "the line's lists first (VICTORY_LINE_FIRST) per frame: {wanted:.1} recordings the line waited for, {moved:.1} of them moved to the front of the ready ones, {put_back:.1} recordings put back between two pieces for one of them"
        );
    }
}

#[inline]
fn front<'a>(this: This) -> &'a mut Front {
    // SAFETY: the title passes one of our lists; a list is recorded by one
    // thread at a time.
    unsafe { &mut (*this.cast_mut().cast::<List>()).thin }
}

/// An argument as a word.
trait Word: Copy {
    fn word(self) -> u64;
    fn unword(w: u64) -> Self;
}
macro_rules! words {
    ($($t:ty),*) => { $(impl Word for $t {
        #[inline]
        fn word(self) -> u64 { self as u64 }
        #[inline]
        fn unword(w: u64) -> Self { w as $t }
    })* };
}
words!(u8, u32, i32, u64, This);
impl Word for f32 {
    #[inline]
    fn word(self) -> u64 {
        u64::from(self.to_bits())
    }
    #[inline]
    fn unword(w: u64) -> Self {
        f32::from_bits(w as u32)
    }
}

/// The methods whose arguments are all plain values: the one the title calls,
/// and the call made of it later.
macro_rules! plain {
    ($($op:ident $name:ident = $was:path, ($($a:ident: $t:ty),*);)*) => {
        #[allow(clippy::upper_case_acronyms, non_camel_case_types)]
        #[repr(u64)]
        enum Plain { $($op),* , END }
        $(extern "system" fn $name(this: This $(, $a: $t)*) {
            front(this).put(Plain::$op as u64, &[$(Word::word($a)),*]);
        })*
        /// Whether `op` was one of them; done on `list`.
        #[inline]
        fn run_plain(op: u64, list: This, w: &[u64]) -> bool {
            match op {
                $(n if n == Plain::$op as u64 => {
                    let mut words = w.iter();
                    $(let $a: $t = Word::unword(words.next().copied().unwrap_or(0));)*
                    let _ = words;
                    $was(list $(, $a)*);
                })*
                _ => return false,
            }
            true
        }
    };
}

plain! {
    TOPOLOGY topology = state::topology, (v: u32);
    STENCIL_REF stencil_ref = state::stencil_ref, (v: u32);
    DEPTH_BOUNDS depth_bounds = state::depth_bounds, (min: f32, max: f32);
    COMPUTE_TABLE compute_table = state::compute_table, (slot: u32, handle: u64);
    GRAPHICS_TABLE graphics_table = state::graphics_table, (slot: u32, handle: u64);
    COMPUTE_CONSTANT compute_constant = state::compute_constant, (slot: u32, value: u32, offset: u32);
    GRAPHICS_CONSTANT graphics_constant = state::graphics_constant, (slot: u32, value: u32, offset: u32);
    COMPUTE_VIEW compute_view = state::compute_view, (slot: u32, address: u64);
    GRAPHICS_VIEW graphics_view = state::graphics_view, (slot: u32, address: u64);
    SET_PIPELINE put_pipeline = super::set_pipeline, (pipeline: This);
    DRAW draw = state::draw, (vertices: u32, instances: u32, first: u32, first_instance: u32);
    DRAW_INDEXED draw_indexed = state::draw_indexed, (indices: u32, instances: u32, first: u32, base: i32, first_instance: u32);
    DISPATCH dispatch = state::dispatch, (x: u32, y: u32, z: u32);
    DISPATCH_X dispatch_x = super::dispatch_x, (x: u32, y: u32, z: u32, flags: u32);
    DISPATCH_MESH dispatch_mesh = state::dispatch_mesh, (x: u32, y: u32, z: u32);
    DISPATCH_MESH_X dispatch_mesh_x = state::dispatch_mesh_x, (x: u32, flags: u64, indirect: u64, payload: u64);
    COPY_BUFFER copy_buffer_region = super::copy_buffer_region, (dst: This, dst_offset: u64, src: This, src_offset: u64, len: u64);
    COPY_RESOURCE copy_resource = super::copy_resource, (dst: This, src: This);
    COPY_RESOURCE_X copy_resource_x = super::copy_resource_x, (dst: This, src: This, flags: u32);
    COPY_MEMORY copy_memory = super::copy_memory, (dst: u64, src: u64, len: u64, flags: u32);
    RESOLVE resolve = super::resolve, (dst: This, dst_sub: u32, src: This, src_sub: u32, format: u32);
    RESOLVE_QUERIES resolve_queries = super::resolve_queries, (heap: This, kind: u32, first: u32, count: u32, buffer: This, offset: u64);
    EXECUTE_INDIRECT execute_indirect = super::execute_indirect, (signature: This, max: u32, arguments: This, offset: u64, count: This, count_offset: u64);
    WRITE32 write32 = super::write32, (address: u64, value: u32, flush: u32, flags: u32);
    WRITE64 write64 = super::write64, (address: u64, value: u64, flush: u32, flags: u32);
    WAIT_VALUE wait_value = super::wait_value, (address: u64, comparison: u32, reference: u64);
    WAIT_VALUE64 wait_value64 = super::wait_value64, (address: u64, comparison: u32, reference: u64);
    SYNC sync = super::sync, (flags: u32, control: u32, address: u64, size: u64);
}

const fn after(n: u64) -> u64 {
    Plain::END as u64 + n
}
const RESET: u64 = after(0);
const CLOSE: u64 = after(1);
const UPLOAD: u64 = after(2);
const BARRIER: u64 = after(3);
const BARRIER_GROUPS: u64 = after(4);
const VIEWPORTS: u64 = after(5);
const SCISSORS: u64 = after(6);
const BLEND_FACTOR: u64 = after(7);
const HEAPS: u64 = after(8);
const COMPUTE_CONSTANTS: u64 = after(9);
const GRAPHICS_CONSTANTS: u64 = after(10);
const INDEX_BUFFER: u64 = after(11);
const VERTEX_BUFFERS: u64 = after(12);
const TARGETS: u64 = after(13);
const CLEAR_RTV: u64 = after(14);
const CLEAR_DSV: u64 = after(15);
const COPY_TEXTURE: u64 = after(16);
/// (Engineer DL1, `VICTORY_DLSS`) Work of ours (`super::external`), boxed: the word is the box's address, taken out
/// once by [`translate`]. (A recording let go of before it is translated leaves its box unfreed: a few words.)
const EXTERNAL: u64 = after(17);

/// (Engineer DL1) Writes down work of ours at this place of a title list's stream ([`super::external`]); gives it
/// back where the list's calls are not written down. (After Darner's `thin::put_external`, GPL-3.0.)
pub(super) fn put_external(this: This, work: super::External) -> Result<(), super::External> {
    if !on() {
        return Err(work);
    }
    let front = front(this);
    if front.closed || front.recording.is_none() {
        return Err(work);
    }
    front.put(EXTERNAL, &[Box::into_raw(Box::new(work)) as u64]);
    Ok(())
}

/// The bytes of `count` things at `items` (none if null).
fn bytes_of<'a, T>(items: *const T, count: usize) -> &'a [u8] {
    if items.is_null() || count == 0 {
        return &[];
    }
    // SAFETY: the title passes `count` items.
    unsafe { std::slice::from_raw_parts(items.cast(), count * size_of::<T>()) }
}

/// Where the things are in a stream (null for none).
fn at<T>(w: &[u64], from: usize, count: usize) -> *const T {
    if count == 0 || from >= w.len() { std::ptr::null() } else { w[from..].as_ptr().cast() }
}

/// [`at`] where an empty array is not null.
fn at_or<T>(w: &[u64], from: usize) -> *const T {
    // SAFETY: at most one past the end.
    unsafe { w.as_ptr().add(from.min(w.len())).cast() }
}

/// A view's record as it is now (zeros for no view), so that its slot may be
/// written again: the copy stands for the handle.
fn record(handle: u64) -> [u64; RECORD] {
    let mut words = [0u64; RECORD];
    if handle != 0 {
        // SAFETY: a descriptor slot the title passes (they are larger).
        unsafe {
            std::ptr::copy_nonoverlapping(handle as *const u8, words.as_mut_ptr().cast(), size_of::<RtvRecord>())
        };
    }
    words
}
const RECORD: usize = size_of::<RtvRecord>().div_ceil(8);

/// (Round 23, `VICTORY_THIN_BAKE`; foxhound v0.8 `list/thin.rs:683-687`) Before it is written down: the bind is the
/// first call translated at the call, or the first written down again ([`in_order`]).
extern "system" fn set_pipeline(this: This, pipeline: This) {
    front(this).bound(bakes(pipeline));
    put_pipeline(this, pipeline);
}
extern "system" fn list_close(this: This) -> HRESULT {
    // (Round 30, `VICTORY_LEDGER_SUBMIT_TELL`) The title's close, on its thread.
    super::submit_close(this);
    front(this).close();
    S_OK
}
extern "system" fn list_reset(this: This, allocator: This, pipeline: This) -> HRESULT {
    if allocator.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: the title passes one of our lists.
    let list = unsafe { &*this.cast::<List>() };
    // (Round 30) Blocks of a recording closed and never submitted go to the hold.
    super::submit_reset(this);
    // The allocations made outside the command stream belong to this
    // title list until reset, as on the regular recording path.
    held(&list.uploads).clear();
    let kind = list.kind;
    front(this).begin(kind, pipeline);
    S_OK
}
extern "system" fn list_reset_x(this: This, allocator: This, pipeline: This, _flags: u32) -> HRESULT {
    list_reset(this, allocator, pipeline)
}
extern "system" fn allocate_upload(this: This, size: u64, alignment: u64) -> *mut u8 {
    let align = usize::try_from(alignment).unwrap_or(0).max(16);
    let Some(len) = usize::try_from(size).ok().and_then(|s| s.checked_add(align)) else {
        return std::ptr::null_mut();
    };
    if this.is_null() || !align.is_power_of_two() {
        return std::ptr::null_mut();
    }
    let front = front(this);
    if front.closed || front.recording.is_none() {
        // This API allocates title-writable memory even when the list has
        // no open recording. No command may be added to a closed stream.
        static FIRST: OnceLock<()> = OnceLock::new();
        FIRST.get_or_init(|| tracing::info!(size, alignment, closed = front.closed, "allocating an upload on a thin list outside its command stream"));
        return super::allocate_upload(this, size, alignment);
    }
    let Some(mut block) = Upload::new(len) else {
        return std::ptr::null_mut();
    };
    let start = block.start();
    // SAFETY: the offset is below `align`, so `size` bytes fit after it.
    let place = unsafe { start.add(start.align_offset(align)) };
    front.put(UPLOAD, &[Box::into_raw(Box::new(block)) as u64]);
    place
}
extern "system" fn barrier(this: This, count: u32, barriers: *const Barrier) -> u32 {
    if !barriers.is_null() {
        front(this).put_with(BARRIER, &[u64::from(count)], &[bytes_of(barriers, count as usize)]);
    }
    0
}
extern "system" fn barrier_groups(this: This, count: u32, _groups: *const u8) {
    front(this).put(BARRIER_GROUPS, &[u64::from(count)]);
}
extern "system" fn viewports(this: This, count: u32, items: *const D3D12_VIEWPORT) {
    let count = if items.is_null() { 0 } else { count };
    front(this).put_with(VIEWPORTS, &[u64::from(count)], &[bytes_of(items, count as usize)]);
}
extern "system" fn scissors(this: This, count: u32, items: *const RECT) {
    let count = if items.is_null() { 0 } else { count };
    front(this).put_with(SCISSORS, &[u64::from(count)], &[bytes_of(items, count as usize)]);
}
extern "system" fn blend_factor(this: This, factor: *const [f32; 4]) {
    let given = !factor.is_null();
    front(this).put_with(BLEND_FACTOR, &[u64::from(given)], &[bytes_of(factor, usize::from(given))]);
}
extern "system" fn heaps(this: This, count: u32, items: *const This) {
    let count = if items.is_null() { 0 } else { count };
    front(this).put_with(HEAPS, &[u64::from(count)], &[bytes_of(items, count as usize)]);
}
fn constants(this: This, op: u64, slot: u32, count: u32, values: *const u32, offset: u32) {
    let count = if values.is_null() { 0 } else { count };
    front(this).put_with(
        op,
        &[u64::from(slot) | u64::from(offset) << 32, u64::from(count)],
        &[bytes_of(values, count as usize)],
    );
}
extern "system" fn compute_constants(this: This, slot: u32, count: u32, values: *const u32, offset: u32) {
    constants(this, COMPUTE_CONSTANTS, slot, count, values, offset);
}
extern "system" fn graphics_constants(this: This, slot: u32, count: u32, values: *const u32, offset: u32) {
    constants(this, GRAPHICS_CONSTANTS, slot, count, values, offset);
}
extern "system" fn index_buffer(this: This, view: *const IndexView) {
    let given = !view.is_null();
    front(this).put_with(INDEX_BUFFER, &[u64::from(given)], &[bytes_of(view, usize::from(given))]);
}
extern "system" fn vertex_buffers(this: This, start: u32, count: u32, views: *const VertexView) {
    let given = !views.is_null();
    front(this).put_with(
        VERTEX_BUFFERS,
        &[u64::from(start) | u64::from(count) << 32, u64::from(given)],
        &[bytes_of(views, count as usize)],
    );
}
extern "system" fn targets(this: This, count: u32, handles: *const u64, one_range: i32, depth: *const u64) {
    let count = if handles.is_null() { 0 } else { (count as usize).min(8) };
    // SAFETY: the title passes a handle or null.
    let depth = unsafe { depth.as_ref() }.copied().unwrap_or(0);
    let mut records = [0u64; RECORD * 9];
    let mut present = 0u64;
    for i in 0..count {
        // SAFETY: the title passes `count` handles, or the first of a range
        // of views of 128 bytes.
        let handle = unsafe { if one_range != 0 { *handles + 128 * i as u64 } else { *handles.add(i) } };
        present |= u64::from(handle != 0) << i;
        records[i * RECORD..(i + 1) * RECORD].copy_from_slice(&record(handle));
    }
    records[count * RECORD..(count + 1) * RECORD].copy_from_slice(&record(depth));
    let records = &records[..(count + 1) * RECORD];
    front(this).put_with(
        TARGETS,
        &[count as u64, present, u64::from(depth != 0)],
        &[bytes_of(records.as_ptr(), records.len())],
    );
}
extern "system" fn clear_rtv(this: This, handle: u64, color: *const [f32; 4], count: u32, rects: *const Rect) {
    if handle == 0 || color.is_null() {
        return;
    }
    let count = if rects.is_null() { 0 } else { count };
    let view = record(handle);
    front(this).put_with(
        CLEAR_RTV,
        &[u64::from(count)],
        &[bytes_of(view.as_ptr(), RECORD), bytes_of(color, 1), bytes_of(rects, count as usize)],
    );
}
extern "system" fn clear_dsv(
    this: This,
    handle: u64,
    flags: u32,
    depth: f32,
    stencil: u8,
    count: u32,
    rects: *const Rect,
) {
    if handle == 0 {
        return;
    }
    let count = if rects.is_null() { 0 } else { count };
    let view = record(handle);
    front(this).put_with(
        CLEAR_DSV,
        &[u64::from(count), u64::from(flags) | u64::from(stencil) << 32, Word::word(depth)],
        &[bytes_of(view.as_ptr(), RECORD), bytes_of(rects, count as usize)],
    );
}
extern "system" fn copy_texture_region(
    this: This,
    dst: *const CopyLocation,
    x: u32,
    y: u32,
    z: u32,
    src: *const CopyLocation,
    source_box: *const [u32; 6],
) {
    if dst.is_null() || src.is_null() {
        return;
    }
    let boxed = !source_box.is_null();
    front(this).put_with(
        COPY_TEXTURE,
        &[u64::from(x) | u64::from(y) << 32, u64::from(z) | u64::from(boxed) << 32],
        &[bytes_of(dst, 1), bytes_of(src, 1), bytes_of(source_box, usize::from(boxed))],
    );
}
#[allow(clippy::too_many_arguments)] // the method's own arguments
extern "system" fn copy_texture_region_x(
    this: This,
    dst: *const CopyLocation,
    x: u32,
    y: u32,
    z: u32,
    src: *const CopyLocation,
    source_box: *const [u32; 6],
    _flags: u32,
) {
    copy_texture_region(this, dst, x, y, z, src, source_box);
}

/// Makes the calls of a stream on `list`: how many, and whether the last one
/// closed it. Once `left` says so only what must not be lost is done.
fn translate(list: This, stream: &[u64], left: impl Fn() -> bool) -> (u64, bool) {
    let (mut i, mut calls, mut closed) = (0, 0, false);
    let mut skip = left();
    // (Engineer TP1, `VICTORY_TPROF=1`) Each call timed by its kind.
    #[cfg(feature = "diagnostics")]
    let mut tp = crate::tprof::Calls::begin();
    while i < stream.len() {
        let (op, len) = (stream[i] & 0xffff, (stream[i] >> 16) as usize);
        let w = &stream[i + 1..i + 1 + len];
        i += 1 + len;
        calls += 1;
        if calls % 64 == 0 {
            skip = left();
        }
        #[cfg(feature = "diagnostics")]
        tp.before(tprof_heavy(op));
        one_call(list, op, w, skip, &mut closed);
        #[cfg(feature = "diagnostics")]
        tp.after(|| tprof_row(op), w, || tprof_shape(op, w));
    }
    (calls, closed)
}

/// One call of a stream (`op` and its words `w`) made on `list`: whether it closed the list. (Engineer TB1,
/// `VICTORY_TBENCH`) What the bench makes of each call it times ([`bench`]): [`one_call`], as [`translate`] makes it.
#[cfg(feature = "diagnostics")]
#[inline(always)]
fn run_one(list: This, op: u64, w: &[u64]) -> bool {
    let mut closed = false;
    one_call(list, op, w, false, &mut closed);
    closed
}

/// (Engineer TP1) Kinds of call that record host commands: their kernel time is sampled (`crate::tprof`).
#[cfg(feature = "diagnostics")]
fn tprof_heavy(op: u64) -> bool {
    !(op == Plain::COMPUTE_TABLE as u64
        || op == Plain::GRAPHICS_TABLE as u64
        || op == Plain::COMPUTE_CONSTANT as u64
        || op == Plain::GRAPHICS_CONSTANT as u64
        || op == Plain::COMPUTE_VIEW as u64
        || op == Plain::GRAPHICS_VIEW as u64
        || op == Plain::SET_PIPELINE as u64
        || op == COMPUTE_CONSTANTS
        || op == GRAPHICS_CONSTANTS
        || op == HEAPS
        || op == INDEX_BUFFER
        || op == VERTEX_BUFFERS
        || op == UPLOAD)
}

/// (Engineer TP1) A call's row in the profile: its op, ExecuteIndirect by its argument kind.
#[cfg(feature = "diagnostics")]
fn tprof_row(op: u64) -> usize {
    if op == Plain::EXECUTE_INDIRECT as u64 { crate::tprof::take_ei_row() } else { (op as usize).min(63) }
}

/// (Engineer TP1) What a call is for the census of repeats: the slot of the list's state it sets, if any.
#[cfg(feature = "diagnostics")]
fn tprof_shape(op: u64, w: &[u64]) -> crate::tprof::Shape {
    let a = |k: usize| w.get(k).copied().unwrap_or(0);
    let slot = |ident: u64| Some(op.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ ident.rotate_left(17));
    let (slot, mask) = match op {
        x if x == Plain::COMPUTE_TABLE as u64 || x == Plain::GRAPHICS_TABLE as u64 => (slot(a(0)), 2),
        x if x == Plain::COMPUTE_VIEW as u64 || x == Plain::GRAPHICS_VIEW as u64 => (slot(a(0)), 1),
        x if x == Plain::COMPUTE_CONSTANT as u64 || x == Plain::GRAPHICS_CONSTANT as u64 => (slot(a(0) | a(2) << 32), 2),
        COMPUTE_CONSTANTS | GRAPHICS_CONSTANTS => (slot(a(0)), 2),
        VERTEX_BUFFERS => (slot(a(0)), 0),
        x if x == Plain::TOPOLOGY as u64
            || x == Plain::STENCIL_REF as u64
            || x == Plain::DEPTH_BOUNDS as u64
            || x == Plain::SET_PIPELINE as u64
            || x == VIEWPORTS
            || x == SCISSORS
            || x == BLEND_FACTOR
            || x == HEAPS
            || x == INDEX_BUFFER
            || x == TARGETS =>
        {
            (slot(0), 0)
        }
        _ => (None, 0),
    };
    crate::tprof::Shape { slot, mask, reset: op == RESET, skip: op == UPLOAD }
}

/// (Engineer TP1) A profile row's name.
#[cfg(feature = "diagnostics")]
fn tprof_name(row: usize) -> &'static str {
    const NAMES: [&str; 45] = [
        "topology",
        "stencil ref",
        "depth bounds",
        "compute table",
        "graphics table",
        "compute constant",
        "graphics constant",
        "compute root view",
        "graphics root view",
        "pipeline set",
        "Draw",
        "DrawIndexed",
        "Dispatch",
        "DispatchX",
        "DispatchMesh",
        "DispatchMeshX",
        "CopyBufferRegion",
        "CopyResource",
        "CopyResourceX",
        "CopyMemory",
        "Resolve",
        "ResolveQueries",
        "ExecuteIndirect (no kind noted)",
        "Write32",
        "Write64",
        "WaitValue",
        "WaitValue64",
        "Sync",
        "Reset",
        "Close",
        "upload block",
        "barriers",
        "barrier groups",
        "viewports",
        "scissors",
        "blend factor",
        "heaps",
        "compute constants",
        "graphics constants",
        "index buffer",
        "vertex buffers",
        "targets",
        "ClearRTV",
        "ClearDSV",
        "CopyTextureRegion",
    ];
    const _: () = assert!(Plain::END as u64 == 28 && COPY_TEXTURE == 44);
    match row {
        r if r < NAMES.len() => NAMES[r],
        r if r == crate::tprof::EI_ROW => "ExecuteIndirect draw",
        r if r == crate::tprof::EI_ROW + 1 => "ExecuteIndirect indexed draw",
        r if r == crate::tprof::EI_ROW + 2 => "ExecuteIndirect dispatch",
        r if r == crate::tprof::EI_ROW + 3 => "ExecuteIndirect mesh",
        r if r == crate::tprof::EI_ROW + 4 => "ExecuteIndirect other/dropped",
        r if r == crate::tprof::GAP => "(between calls: decode, loop)",
        r if r == crate::tprof::BOOK => "(piece bookkeeping outside translate)",
        _ => "?",
    }
}

/// One call of a stream on `list` ([`translate`]); `closed` set by a close.
#[inline(always)]
fn one_call(list: This, op: u64, w: &[u64], skip: bool, closed: &mut bool) {
    {
        if op == UPLOAD {
            // SAFETY: made by `allocate_upload`, named once.
            let block = *unsafe { Box::from_raw(w[0] as *mut Upload) };
            // SAFETY: a list of ours.
            let uploads = unsafe { &(*list.cast::<List>()).uploads };
            held(uploads).push(block);
            return;
        }
        if op == EXTERNAL {
            // SAFETY: made by `put_external`, taken out once here.
            let work = *unsafe { Box::from_raw(w[0] as *mut super::External) };
            // (A recording let go of drops it unrun.)
            if !skip {
                super::run_external(list, work);
            }
            return;
        }
        if skip && op != CLOSE && op != RESET {
            return;
        }
        if run_plain(op, list, w) {
            return;
        }
        let n = w.first().map_or(0, |&n| n as usize);
        match op {
            RESET => {
                // (Only whether there is an allocator is looked at.)
                let allocator: This = std::ptr::NonNull::<u64>::dangling().as_ptr().cast_const().cast();
                super::reset(list, allocator, w[0] as This);
            }
            CLOSE => {
                super::close(list);
                *closed = true;
            }
            BARRIER => {
                super::barrier(list, n as u32, at_or(w, 1));
            }
            BARRIER_GROUPS => super::barrier_groups(list, n as u32, std::ptr::null()),
            VIEWPORTS => state::viewports(list, n as u32, at(w, 1, n)),
            SCISSORS => state::scissors(list, n as u32, at(w, 1, n)),
            BLEND_FACTOR => state::blend_factor(list, at(w, 1, n)),
            HEAPS => state::heaps(list, n as u32, at(w, 1, n)),
            COMPUTE_CONSTANTS => {
                state::compute_constants(list, w[0] as u32, w[1] as u32, at(w, 2, w[1] as usize), (w[0] >> 32) as u32)
            }
            GRAPHICS_CONSTANTS => {
                state::graphics_constants(list, w[0] as u32, w[1] as u32, at(w, 2, w[1] as usize), (w[0] >> 32) as u32)
            }
            INDEX_BUFFER => state::index_buffer(list, at(w, 1, n)),
            VERTEX_BUFFERS => {
                let views = if w[1] != 0 { at_or(w, 2) } else { std::ptr::null() };
                state::vertex_buffers(list, w[0] as u32, (w[0] >> 32) as u32, views);
            }
            TARGETS => {
                let mut handles = [0u64; 8];
                let place = |k: usize| w[3 + k * RECORD..].as_ptr() as u64;
                for (k, h) in handles.iter_mut().enumerate().take(n) {
                    if w[1] >> k & 1 != 0 {
                        *h = place(k);
                    }
                }
                let depth = if w[2] != 0 { place(n) } else { 0 };
                state::targets(list, n as u32, handles.as_ptr(), 0, &depth);
            }
            CLEAR_RTV => {
                super::clear_rtv(
                    list,
                    w[1..].as_ptr() as u64,
                    at_or(w, 1 + RECORD),
                    n as u32,
                    at(w, 1 + RECORD + 2, n),
                );
            }
            CLEAR_DSV => {
                super::clear_dsv(
                    list,
                    w[3..].as_ptr() as u64,
                    w[1] as u32,
                    Word::unword(w[2]),
                    (w[1] >> 32) as u8,
                    n as u32,
                    at(w, 3 + RECORD, n),
                );
            }
            COPY_TEXTURE => {
                let step = size_of::<CopyLocation>().div_ceil(8);
                let boxed = (w[1] >> 32) as usize;
                super::copy_texture_region(
                    list,
                    at_or(w, 2),
                    w[0] as u32,
                    (w[0] >> 32) as u32,
                    w[1] as u32,
                    at_or(w, 2 + step),
                    at(w, 2 + 2 * step, boxed),
                );
            }
            _ => {}
        }
    }
}

/// The table of a list whose calls are written down: that of the others with
/// the methods that record replaced (slots as in [`super::METHODS`]).
pub(super) const fn table(newer: bool) -> [*const (); 160] {
    let mut f = super::list_table(newer);
    let mut i = 0;
    while i < MINE.len() {
        let (slot, method) = MINE[i];
        f[if newer { newer_slot(slot) } else { slot }] = method;
        i += 1;
    }
    if newer {
        f[146] = barrier_groups as *const ();
        f[148] = allocate_upload as *const ();
    }
    f
}

const MINE: [(usize, *const ()); 50] = [
    (9, list_close as *const ()),
    (10, list_reset as *const ()),
    (12, draw as *const ()),
    (13, draw_indexed as *const ()),
    (14, dispatch as *const ()),
    (15, copy_buffer_region as *const ()),
    (16, copy_texture_region as *const ()),
    (17, copy_resource as *const ()),
    (19, resolve as *const ()),
    (20, topology as *const ()),
    (21, viewports as *const ()),
    (22, scissors as *const ()),
    (23, blend_factor as *const ()),
    (24, stencil_ref as *const ()),
    (25, set_pipeline as *const ()),
    (26, barrier as *const ()),
    (30, resolve_queries as *const ()),
    (32, heaps as *const ()),
    (35, compute_table as *const ()),
    (36, graphics_table as *const ()),
    (37, compute_constant as *const ()),
    (38, graphics_constant as *const ()),
    (39, compute_constants as *const ()),
    (40, graphics_constants as *const ()),
    (41, compute_view as *const ()),
    (42, graphics_view as *const ()),
    (43, compute_view as *const ()),
    (44, graphics_view as *const ()),
    (45, compute_view as *const ()),
    (46, graphics_view as *const ()),
    (47, index_buffer as *const ()),
    (48, vertex_buffers as *const ()),
    (50, targets as *const ()),
    (51, clear_dsv as *const ()),
    (52, clear_rtv as *const ()),
    (59, execute_indirect as *const ()),
    (60, copy_memory as *const ()),
    (68, depth_bounds as *const ()),
    (69, write32 as *const ()),
    (70, write64 as *const ()),
    (71, wait_value as *const ()),
    (72, wait_value64 as *const ()),
    (78, dispatch_x as *const ()),
    (83, copy_texture_region_x as *const ()),
    (84, copy_resource_x as *const ()),
    (98, dispatch_mesh_x as *const ()),
    (127, dispatch_mesh as *const ()),
    (129, sync as *const ()),
    (130, sync as *const ()),
    (137, list_reset_x as *const ()),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every method of the tables that records is written down too: what is
    /// left in both tables alike records nothing.
    #[test]
    fn every_recording_method_is_written_down() {
        const NOTHING: [usize; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 28, 29, 33, 34, 73, 99, 124];
        let mine: Vec<usize> = MINE.iter().map(|m| m.0).collect();
        for (slot, _) in METHODS.iter().chain(MORE_METHODS.iter()) {
            assert!(mine.contains(slot) != NOTHING.contains(slot), "slot {slot}");
        }
        for &slot in &mine {
            assert!(
                METHODS.iter().chain(MORE_METHODS.iter()).any(|m| m.0 == slot),
                "slot {slot} is written down and not there"
            );
        }
    }

    /// (Engineer DL1) Work of ours written into a stream is taken out of it exactly once: dropped unrun where there
    /// is no host list or the recording was let go of; the calls around it come out as they went in.
    #[test]
    fn external_work_is_taken_out_once() {
        struct Counted(Arc<AtomicU64>);
        impl Drop for Counted {
            fn drop(&mut self) {
                self.0.fetch_add(1, Relaxed);
            }
        }
        let dropped = Arc::new(AtomicU64::new(0));
        let ran = Arc::new(AtomicU64::new(0));
        let work = || -> super::super::External {
            let guard = Counted(dropped.clone());
            let ran = ran.clone();
            Box::new(move |_| {
                let _kept = &guard;
                ran.fetch_add(1, Relaxed);
                true
            })
        };
        let mut f = Front::default();
        f.recording = Some(Arc::new(Recording::new(0)));
        f.put(EXTERNAL, &[Box::into_raw(Box::new(work())) as u64]);
        f.put(Plain::TOPOLOGY as u64, &[4]);
        f.put(EXTERNAL, &[Box::into_raw(Box::new(work())) as u64]);
        let s = std::mem::take(&mut f.words);
        assert_eq!((s[0] & 0xffff, s[0] >> 16), (EXTERNAL, 1));
        assert_eq!((s[2] & 0xffff, s[3]), (Plain::TOPOLOGY as u64, 4));
        // A list let go of: every call skipped, the work dropped unrun.
        assert_eq!(super::translate(std::ptr::null(), &s, || true), (3, false));
        assert_eq!((ran.load(Relaxed), dropped.load(Relaxed)), (0, 2));
        // No host list behind the list: dropped unrun as well.
        f.put(EXTERNAL, &[Box::into_raw(Box::new(work())) as u64]);
        let s = std::mem::take(&mut f.words);
        assert_eq!(super::translate(std::ptr::null(), &s, || false), (1, false));
        assert_eq!((ran.load(Relaxed), dropped.load(Relaxed)), (0, 3));
        // Never split across.
        assert!(super::never_split(&[EXTERNAL | 1 << 16, 0]));
        f.recording = None;
    }

    /// Arguments come out of a stream as they went in.
    #[test]
    fn a_stream_gives_back_what_was_written() {
        let mut f = Front::default();
        f.recording = Some(Arc::new(Recording::new(0)));
        f.put(Plain::DRAW_INDEXED as u64, &[3, 1, 0, Word::word(-7i32), 5]);
        let viewport = [1.0f32, 2.0, 3.0, 4.0, 0.0, 1.0];
        f.put_with(VIEWPORTS, &[1], &[bytes_of(viewport.as_ptr(), 6)]);
        f.put_with(COMPUTE_CONSTANTS, &[4 | 2 << 32, 3], &[bytes_of([7u32, 8, 9].as_ptr(), 3)]);
        let s = std::mem::take(&mut f.words);
        assert_eq!((s[0] & 0xffff, s[0] >> 16), (Plain::DRAW_INDEXED as u64, 5));
        assert_eq!(<i32 as Word>::unword(s[4]), -7);
        let w = &s[6..];
        assert_eq!((w[0] & 0xffff, w[0] >> 16, w[1]), (VIEWPORTS, 4, 1));
        // SAFETY: what was written just now.
        assert_eq!(unsafe { *at::<[f32; 6]>(&w[1..], 1, 1) }, viewport);
        let w = &w[5..];
        assert_eq!((w[0] & 0xffff, w[0] >> 16), (COMPUTE_CONSTANTS, 4));
        // SAFETY: as above.
        assert_eq!(unsafe { *at::<[u32; 3]>(&w[1..], 2, 3) }, [7, 8, 9]);
        assert!(at::<u32>(&w[1..], 2, 0).is_null());
    }

    /// (`VICTORY_LINE_FIRST`) The recordings the line waits for go to the front of the ready ones, in their order,
    /// behind those already wanted there; the others keep their order behind them.
    #[test]
    fn wanted_recordings_go_to_the_front_in_order() {
        let all: Vec<Arc<Recording>> = (0..6).map(|_| Arc::new(Recording::new(0))).collect();
        let at = |r: &Arc<Recording>| all.iter().position(|x| Arc::ptr_eq(x, r)).unwrap();
        // 0 is wanted already and at the front; 2 and 5 are wanted now.
        let mut ready: VecDeque<Arc<Recording>> = all.iter().cloned().collect();
        for i in [0, 2, 5] {
            all[i].wanted.store(true, Relaxed);
        }
        assert_eq!(wanted_at_front(&ready), 1);
        assert_eq!(to_front(&mut ready), 2);
        assert_eq!(ready.iter().map(at).collect::<Vec<_>>(), [0, 2, 5, 1, 3, 4]);
        assert_eq!(wanted_at_front(&ready), 3);
        // Nothing more to move.
        assert_eq!(to_front(&mut ready), 0);
        assert_eq!(ready.iter().map(at).collect::<Vec<_>>(), [0, 2, 5, 1, 3, 4]);
        // None wanted: nothing moves.
        let mut plain: VecDeque<Arc<Recording>> = (0..3).map(|_| Arc::new(Recording::new(0))).collect();
        assert_eq!((wanted_at_front(&plain), to_front(&mut plain)), (0, 0));
    }

    /// A view's record is the one at the call, also if its slot is written
    /// again right after.
    #[test]
    fn a_target_is_the_one_at_the_call() {
        let mut slot = [0x5256_5476u64, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let kept = record(slot.as_ptr() as u64);
        slot[1] = 99;
        assert_eq!(kept[1], 2);
        assert_eq!(record(0), [0; RECORD]);
    }

    /// (`VICTORY_SPLIT_BIG`) The state rebuilt from a stream is what the title's calls set, in the order made.
    #[test]
    fn a_rebuilt_state_is_what_the_calls_set() {
        let mut list = super::super::boxed(0, std::ptr::null(), true);
        let this: This = std::ptr::from_mut(list.as_mut()).cast();
        let allocator = std::ptr::from_ref(&list.kind).cast();
        assert_eq!(list_reset(this, allocator, 0x1000 as This), S_OK);
        graphics_table(this, 2, 0xa000);
        compute_table(this, 1, 0xb000);
        graphics_constant(this, 0, 7, 3);
        let values = [1u32, 2, 3];
        compute_constants(this, 4, 3, values.as_ptr(), 1);
        graphics_constants(this, 0, 1, [11u32].as_ptr(), 0);
        graphics_view(this, 5, 0xc000);
        compute_view(this, 6, 0xd000);
        graphics_table(this, 5, 0xa100);
        // SAFETY: plain data of the same size (address, size, format / stride).
        let ib: IndexView = unsafe { std::mem::transmute([0x5000u64, 64 | 42 << 32]) };
        let vb: [VertexView; 2] = unsafe { std::mem::transmute([0x6000u64, 96 | 16 << 32, 0x7000, 48 | 12 << 32]) };
        index_buffer(this, &ib);
        vertex_buffers(this, 0, 2, vb.as_ptr());
        vertex_buffers(this, 1, 1, std::ptr::null());
        topology(this, 4);
        let vp = [D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 1.0, Width: 640.0, Height: 360.0, MinDepth: 0.0, MaxDepth: 1.0 }];
        viewports(this, 1, vp.as_ptr());
        let sc = [RECT { left: 1, top: 2, right: 3, bottom: 4 }, RECT { left: 5, top: 6, right: 7, bottom: 8 }];
        scissors(this, 2, sc.as_ptr());
        let bf = [0.5f32, 0.25, 1.0, 0.0];
        blend_factor(this, &bf);
        stencil_ref(this, 9);
        depth_bounds(this, 0.1, 0.9);
        set_pipeline(this, 0x2000 as This);
        let slots = [[0x5256_5476u64; 16]; 3];
        let handles = [slots[0].as_ptr() as u64, slots[1].as_ptr() as u64];
        let depth = slots[2].as_ptr() as u64;
        targets(this, 2, handles.as_ptr(), 0, &depth);
        let words = std::mem::take(&mut list.thin.words);
        let mut rebuilt = TitleState::default();
        seed_more(&mut rebuilt, &words);
        let mut t = TitleState::default();
        t.reset(0x1000 as This);
        t.set_table(false, 2, 0xa000);
        t.set_table(true, 1, 0xb000);
        t.set_constants(false, 0, &[7], 3);
        t.set_constants(true, 4, &values, 1);
        t.set_constants(false, 0, &[11], 0);
        t.set_view(false, 5, 0xc000);
        t.set_view(true, 6, 0xd000);
        t.set_table(false, 5, 0xa100);
        t.set_index_buffer(Some(&ib));
        t.set_vertex_buffers(0, &vb);
        t.clear_vertex_buffers(1, 1);
        t.set_topology(4);
        t.set_viewports(&vp);
        t.set_scissors(&sc);
        t.set_blend_factor(Some(&bf));
        t.set_stencil_ref(9);
        t.set_depth_bounds(0.1, 0.9);
        t.set_pipeline(0x2000 as This);
        // The targets are the records' places in the stream.
        let mut i = 0;
        while words[i] & 0xffff != TARGETS {
            i += 1 + (words[i] >> 16) as usize;
        }
        let place = |k: usize| words[i + 1 + 3 + k * RECORD..].as_ptr() as u64;
        t.set_targets(&[place(0), place(1)], place(2));
        assert_eq!(rebuilt, t);
        assert_eq!(rebuilt.differs(&t), None);
        // Split anywhere: the words before give the state there.
        let mut half = TitleState::default();
        let mut j = 0;
        while j < words.len() / 2 {
            j += 1 + (words[j] >> 16) as usize;
        }
        seed_more(&mut half, &words[..j]);
        seed_more(&mut half, &words[j..]);
        assert_eq!(half, t);
        t.set_stencil_ref(8);
        assert_eq!(rebuilt.differs(&t), Some("stencil reference"));
        t.set_table(true, 1, 0xb008);
        assert_eq!(rebuilt.differs(&t), Some("compute root arguments"));
    }

    /// (`VICTORY_SPLIT_BIG`) The draw state's setters and the rebuilt state's agree, and a state takes a rebuilt one
    /// whole.
    #[test]
    fn the_draw_state_and_the_rebuilt_state_agree() {
        let mut s = crate::draw::State::default();
        let mut t = TitleState::default();
        s.reset(0x10 as This);
        t.reset(0x10 as This);
        for (compute, slot, handle) in [(false, 3, 0x40), (true, 0, 0x48), (false, 1, 0x50)] {
            s.set_table(compute, slot, handle);
            t.set_table(compute, slot, handle);
        }
        for (slot, values, offset) in [(1u32, &[5u32, 6][..], 2u32), (1u32, &[9u32][..], 0u32), (4u32, &[1u32, 2, 3][..], 0u32)] {
            s.set_constants(false, slot, values, offset);
            t.set_constants(false, slot, values, offset);
        }
        s.set_view(true, 2, 0x99);
        t.set_view(true, 2, 0x99);
        s.set_table(false, 1, 0x58);
        t.set_table(false, 1, 0x58);
        // SAFETY: plain data of the same size.
        let vb: [VertexView; 1] = unsafe { std::mem::transmute([0x6000u64, 96 | 16 << 32]) };
        s.set_vertex_buffers(3, &vb);
        t.set_vertex_buffers(3, &vb);
        s.clear_vertex_buffers(3, 1);
        t.clear_vertex_buffers(3, 1);
        s.set_vertex_buffers(31, &vb);
        t.set_vertex_buffers(31, &vb);
        s.set_index_buffer(None);
        t.set_index_buffer(None);
        s.set_pipeline(0x20 as This);
        t.set_pipeline(0x20 as This);
        assert_eq!(s.title(), t);
        t.set_topology(5);
        t.set_viewports(&[D3D12_VIEWPORT { TopLeftX: -0.0, TopLeftY: 1.5, Width: 2.0, Height: 3.0, MinDepth: 0.25, MaxDepth: 1.0 }]);
        t.set_scissors(&[RECT { left: -1, top: 2, right: 300, bottom: 400 }]);
        t.set_blend_factor(Some(&[0.1, 0.2, 0.3, 0.4]));
        t.set_stencil_ref(3);
        t.set_depth_bounds(0.0, 0.5);
        t.set_targets(&[0x100, 0, 0x300], 0x400);
        let mut fresh = crate::draw::State::default();
        fresh.set_title(t.clone());
        assert_eq!(fresh.title(), t);
    }

    /// (`VICTORY_SPLIT_BIG`) A list splits at the first pipeline bind in the second half of what is left, and not
    /// across a wait.
    #[test]
    fn a_list_splits_at_a_bind_in_its_second_half() {
        let piece = |bind: bool, wait: bool| {
            let mut f = Front::default();
            f.recording = Some(Arc::new(Recording::new(0)));
            f.put(Plain::GRAPHICS_TABLE as u64, &[1, 0x100]);
            if bind {
                f.put(Plain::SET_PIPELINE as u64, &[0]);
            }
            if wait {
                f.put(Plain::WAIT_VALUE as u64, &[0x10, 3, 1]);
            }
            f.put(Plain::DRAW as u64, &[3, 1, 0, 0]);
            std::mem::take(&mut f.words)
        };
        let mut chunks: VecDeque<Vec<u64>> = (0..8).map(|k| piece(k == 1 || k == 5, false)).collect();
        // The bind in piece 1 is in the first half; the one in piece 5 after the table call (three words).
        assert_eq!(split_at(&chunks), Some((5, 3)));
        assert!(!chunks.iter().any(|c| never_split(c)));
        chunks[6] = piece(false, true);
        assert!(chunks.iter().any(|c| never_split(c)));
        chunks[5] = piece(false, false);
        assert_eq!(split_at(&chunks), None);
    }

    /// (`VICTORY_SPLIT_BIG` in `VICTORY_AB`, engineer B2) Named there, the switch is open all run (`1` unless its
    /// variable says `verify`) and a list looked at in an "off" phase is not split; without A/B the variable decides.
    #[test]
    fn the_split_follows_the_ab_phase_per_list() {
        assert_eq!([split_asked(0, true), split_asked(1, true), split_asked(2, true)], [1, 1, 2]);
        assert_eq!([split_asked(0, false), split_asked(1, false), split_asked(2, false)], [0, 1, 2]);
        assert_eq!([split_in_phase(1, Some(true)), split_in_phase(1, Some(false)), split_in_phase(1, None)], [1, 0, 1]);
        assert_eq!([split_in_phase(2, Some(true)), split_in_phase(2, Some(false)), split_in_phase(0, None)], [2, 0, 0]);
    }

    #[test]
    fn a_closed_thin_list_keeps_upload_storage_until_reset() {
        let mut list = super::super::boxed(0, std::ptr::null(), true);
        list.thin.recording = Some(Arc::new(Recording::new(0)));
        list.thin.closed = true;
        let this = std::ptr::from_mut(list.as_mut()).cast();
        let upload = allocate_upload(this, 96, 32);
        assert!(!upload.is_null());
        assert_eq!(upload.align_offset(32), 0);
        assert_eq!(held(&list.uploads).len(), 1);
        assert!(list.thin.words.is_empty());
        // SAFETY: the closed list owns an aligned 96-byte CPU allocation.
        unsafe {
            upload.add(95).write(0x46);
            assert_eq!(upload.add(95).read(), 0x46);
        }
        let allocator = std::ptr::from_ref(&list.kind).cast();
        assert_eq!(list_reset(this, allocator, std::ptr::null()), S_OK);
        assert!(held(&list.uploads).is_empty());
    }
}
