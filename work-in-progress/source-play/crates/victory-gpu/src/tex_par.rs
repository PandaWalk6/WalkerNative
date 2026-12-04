//! (Engineer D2, `VICTORY_TEX_PASS_PAR`, default off) Two of the texture pass's per-texture steps made wide
//! (`fault-sites\textures-ahead.md`, D2 sections).
//!
//! In a long heap or early pass (never a bake's) the texture pass's helper threads (`tex_ahead`'s pool) do, for a
//! window of due slots ahead of the walk:
//! - **the host texture** a slot's first upload needs (`resource::host_resource`: on pages, a reserved texture and
//!   its pages; else a placed or committed resource), for a placed texture with no host copy yet; first the
//!   `want_level` the walk's own `placed_texture` would do for that view. Device creation calls are free-threaded,
//!   and `resource::hosted` is already called by every recording thread (it makes a copy under the texture's own
//!   lock; the page pool and the mapping thread have theirs). Nothing is recorded into a list.
//! - **the same-bytes look's read** (`texture::unchanged`: the held span read and digested) and, right after it, the
//!   print the recheck chain would start from, for a placed texture whose host copy holds bytes. Pure reads.
//!
//! The walk is today's, in today's order, with today's decisions; everything it records into the lists it records
//! itself, as today. At its host-texture step it finds the copy made (or makes it itself, as today); at its
//! same-bytes step it takes the digest made ahead only if it was read from the memory and bytes the look asks about
//! now, and compares it with what the host copy holds NOW. A job the walk reaches that no helper has started, the
//! walk takes back and does itself (today's code); one a helper is doing, the walk waits for. Jobs of slots the walk
//! went past, and all of them when the pass ends, are taken back; the pass waits for none but those under way.
//!
//! Not wide, and why: the upload (`readable` -> `upload_from` -> `record_upload`: staging, the copies and barriers
//! recorded into the list, in order) and every slot-state call and the budget (they decide what the list shows);
//! `f_host_copy` of the upload, which is not a copy but `texture::ahead::listed`'s WAIT for an upload ahead of the
//! lists on the copy queue (timed apart as `f_listed` now).
//!
//! - `VICTORY_TEX_PASS_PAR` unset or `0`: off (nothing here runs); `1`: on; `verify`: the helpers make the reads and
//!   only the PLANS of the host textures (`resource::host_plan`: what would be made, nothing made); the walk does
//!   today's work and compares: DIFFERENT counts a plan or a look's verdict that differs (it must be 0).
//! - `VICTORY_TEX_PASS_PAR_AFTER_US` (1000): a pass widens only once it has run that long: short passes pay nothing.
//! - `VICTORY_TEX_PASS_PAR_WINDOW` (32): due slots per window; the walk's window and the next one are prepared.
//! - `VICTORY_TEX_PASS_PAR_LEAST` (2): a window with fewer jobs goes to no helper (the walk does them, as today).
//! - `VICTORY_TEX_PASS_PAR_LOOK_MB` (16): larger same-bytes looks are left to the walk (a helper's read buffer).
//! - helpers: `VICTORY_TEX_AHEAD_THREADS` (3), shared with `VICTORY_TEX_AHEAD`.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crate::object::This;

pub(crate) const OFF: u8 = 0;
pub(crate) const ON: u8 = 1;
pub(crate) const VERIFY: u8 = 2;

fn asked() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| parse(std::env::var("VICTORY_TEX_PASS_PAR").ok().as_deref()))
}

fn parse(value: Option<&str>) -> u8 {
    match value.map(str::trim) {
        Some("1") => ON,
        Some(v) if v.eq_ignore_ascii_case("verify") => VERIFY,
        _ => OFF,
    }
}

/// The mode now: [`OFF`], [`ON`] or [`VERIFY`]; with `VICTORY_AB` naming the switch, off in its off phases.
pub(crate) fn mode() -> u8 {
    let m = asked();
    if m == OFF {
        return OFF;
    }
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_TEX_PASS_PAR") {
        return if on { m } else { OFF };
    }
    m
}

pub(crate) fn name(mode: u8) -> &'static str {
    match mode {
        ON => "on",
        VERIFY => "verify",
        _ => "off",
    }
}

fn knob(name: &str, default: u64, least: u64, most: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(default).clamp(least, most)
}

fn after() -> Duration {
    static US: OnceLock<u64> = OnceLock::new();
    Duration::from_micros(*US.get_or_init(|| knob("VICTORY_TEX_PASS_PAR_AFTER_US", 1000, 0, 1_000_000)))
}

fn width() -> usize {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| knob("VICTORY_TEX_PASS_PAR_WINDOW", 32, 4, 512)) as usize
}

fn least() -> usize {
    static N: OnceLock<u64> = OnceLock::new();
    *N.get_or_init(|| knob("VICTORY_TEX_PASS_PAR_LEAST", 2, 1, 512)) as usize
}

fn look_most() -> usize {
    static MB: OnceLock<u64> = OnceLock::new();
    (*MB.get_or_init(|| knob("VICTORY_TEX_PASS_PAR_LOOK_MB", 16, 1, 256)) as usize) << 20
}

/// How long the walk waits at most for a job a helper is doing (then it does the step itself, as today).
const WAIT_MOST: Duration = Duration::from_millis(50);

/// Microseconds since the first ask (the moments of reads).
fn now_us() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u64
}

// ---- The jobs of a window: each done once, by a helper (in order) or taken back by the walk.

const FREE: u8 = 0;
const TAKEN: u8 = 1;
/// Done by a helper, not asked for by the walk yet.
const DONE: u8 = 2;
const LEFT: u8 = 3;
/// Done by a helper and asked for.
const ASKED: u8 = 4;

/// Jobs, each done at most once: helpers take them in order ([`Line::work`]); the walk, coming to one, takes back a
/// job nobody started or waits for one under way ([`Line::get`]).
pub(crate) struct Line<J, R> {
    jobs: Vec<J>,
    state: Vec<AtomicU8>,
    out: Vec<OnceLock<R>>,
    next: AtomicUsize,
    stop: AtomicBool,
}

/// What the walk finds at a job.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Got<'a, R> {
    /// Done by a helper: its result (`None`: it found nothing to do).
    Done(Option<&'a R>),
    /// Nobody had started it, and nobody will: the walk does the step itself.
    Left,
    /// A helper is still at it after the wait: the walk does the step itself.
    Late,
}

impl<J, R> Line<J, R> {
    pub(crate) fn new(jobs: Vec<J>) -> Self {
        let n = jobs.len();
        Line {
            jobs,
            state: (0..n).map(|_| AtomicU8::new(FREE)).collect(),
            out: (0..n).map(|_| OnceLock::new()).collect(),
            next: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.jobs.len()
    }

    pub(crate) fn job(&self, i: usize) -> &J {
        &self.jobs[i]
    }

    /// A helper: runs the free jobs in order until none is left or the line is stopped; how many it ran.
    pub(crate) fn work(&self, run: impl Fn(&J) -> Option<R>) -> u64 {
        let mut ran = 0;
        loop {
            if self.stop.load(Ordering::Acquire) {
                return ran;
            }
            let i = self.next.fetch_add(1, Ordering::AcqRel);
            if i >= self.jobs.len() {
                return ran;
            }
            if self.state[i].compare_exchange(FREE, TAKEN, Ordering::AcqRel, Ordering::Acquire).is_err() {
                continue;
            }
            if let Some(r) = run(&self.jobs[i]) {
                let _ = self.out[i].set(r);
            }
            self.state[i].store(DONE, Ordering::Release);
            ran += 1;
        }
    }

    pub(crate) fn exhausted(&self) -> bool {
        self.stop.load(Ordering::Acquire) || self.next.load(Ordering::Acquire) >= self.jobs.len()
    }

    /// The walk at job `i`, waiting `most` at most for a helper at it; and whether it waited.
    pub(crate) fn get(&self, i: usize, most: Duration) -> (Got<'_, R>, bool) {
        match self.state[i].compare_exchange(FREE, LEFT, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) | Err(LEFT) => return (Got::Left, false),
            Err(DONE | ASKED) => {
                self.state[i].store(ASKED, Ordering::Release);
                return (Got::Done(self.out[i].get()), false);
            }
            Err(_) => {}
        }
        let began = Instant::now();
        let mut turns = 0u32;
        loop {
            if self.state[i].load(Ordering::Acquire) == DONE {
                self.state[i].store(ASKED, Ordering::Release);
                return (Got::Done(self.out[i].get()), true);
            }
            if began.elapsed() >= most {
                return (Got::Late, true);
            }
            if turns < 64 {
                for _ in 0..32 {
                    std::hint::spin_loop();
                }
            } else {
                std::thread::yield_now();
            }
            turns += 1;
        }
    }

    /// Job `i` taken back if nobody started it; the result of a helper that did it and that the walk never asked for.
    pub(crate) fn leave(&self, i: usize) -> Option<&R> {
        match self.state[i].compare_exchange(FREE, LEFT, Ordering::AcqRel, Ordering::Acquire) {
            Err(DONE) => self.out[i].get(),
            _ => None,
        }
    }

    /// No job is started from now on; every one nobody started is taken back.
    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        for s in &self.state {
            let _ = s.compare_exchange(FREE, LEFT, Ordering::AcqRel, Ordering::Acquire);
        }
    }

    /// Waits (`most` at most) until no helper is at a job; whether none is.
    pub(crate) fn idle(&self, most: Duration) -> bool {
        let began = Instant::now();
        while self.state.iter().any(|s| s.load(Ordering::Acquire) == TAKEN) {
            if began.elapsed() >= most {
                return false;
            }
            std::thread::yield_now();
        }
        true
    }
}

// ---- The texture pass's windows.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// The host texture made (verify: its plan).
    Make,
    /// The same-bytes look's read.
    Look,
}

#[derive(Debug)]
struct Job {
    kind: Kind,
    /// The slot's position in the pass's due list.
    pos: usize,
    resource: usize,
    first: u32,
}

#[derive(Debug, Default)]
struct Out {
    /// `resource::host_plan` at the helper's moment (on: just before it made the copy).
    plan: Option<(bool, u32)>,
    /// On: the helper made the host copy.
    made: bool,
    look: Option<crate::texture::LookAhead>,
    /// When the helper started (µs, [`now_us`]).
    at: u64,
}

struct Window {
    from: usize,
    to: usize,
    mode: u8,
    line: Line<Job, Out>,
    /// No more host textures made (the card has no room now).
    no_make: AtomicBool,
    look_most: usize,
    /// The walk's next job to look at (jobs before it it went past).
    passed: AtomicUsize,
}

impl Window {
    fn run(&self, job: &Job) -> Option<Out> {
        let r = job.resource as This;
        let at = now_us();
        match job.kind {
            Kind::Make if self.mode == VERIFY => {
                crate::resource::host_plan(r, Some(job.first)).map(|plan| Out { plan: Some(plan), at, ..Out::default() })
            }
            Kind::Make => {
                // As the walk: not without the card's room, nor past the commit reserve.
                if self.no_make.load(Ordering::Acquire)
                    || crate::residency::upload_refused()
                    || !crate::residency::admit_texture_pass(false)
                    || crate::resource::made_copy(r).is_some()
                {
                    return None;
                }
                // What the walk's `placed_texture` does for this view before its `host_resource`.
                crate::resource::want_level_unmade(r, job.first);
                let plan = crate::resource::host_plan(r, None);
                let made = crate::resource::host_resource(r).is_some();
                if made {
                    C[MADE_HELPER].fetch_add(1, Ordering::Relaxed);
                }
                Some(Out { plan, made, look: None, at })
            }
            Kind::Look => crate::texture::look_ahead(r, job.first, self.look_most)
                .map(|look| Out { look: Some(look), at, ..Out::default() }),
        }
    }

    /// The job of the slot at `pos` of that kind and texture, if any.
    fn find(&self, pos: usize, kind: Kind, resource: usize) -> Option<usize> {
        let i = (0..self.line.len()).find(|&i| self.line.job(i).pos == pos)?;
        let job = self.line.job(i);
        (job.kind == kind && job.resource == resource).then_some(i)
    }

    /// The walk is at `pos`: jobs of slots before it are taken back.
    fn went_past(&self, pos: usize) {
        let mut i = self.passed.load(Ordering::Relaxed);
        while i < self.line.len() && self.line.job(i).pos < pos {
            if let Some(out) = self.line.leave(i)
                && out.made
            {
                C[MADE_UNASKED].fetch_add(1, Ordering::Relaxed);
            }
            i += 1;
        }
        self.passed.store(i, Ordering::Relaxed);
    }
}

impl crate::tex_ahead::Work for Window {
    fn help(&self) {
        let _working = crate::timeline::span("helper: texture pass wide");
        let ran = self.line.work(|job| self.run(job));
        C[BY_HELPERS].fetch_add(ran, Ordering::Relaxed);
    }

    fn exhausted(&self) -> bool {
        self.line.exhausted()
    }
}

/// One pass's windows.
pub(crate) struct Pass {
    mode: u8,
    windows: Vec<(Arc<Window>, Arc<dyn crate::tex_ahead::Work>)>,
    /// Where the next window starts in the due list.
    next: usize,
    /// The textures with a job in a live window (one job per texture).
    keys: std::collections::HashSet<usize>,
    room: bool,
    widened: bool,
    /// The look the walk took at its last same-bytes step, and whether its verdict came from it (for the print).
    look: Option<(crate::texture::LookAhead, bool)>,
}

impl Pass {
    /// A pass's; `eligible`: a heap or early pass (a bake's never widens).
    pub(crate) fn begin(eligible: bool) -> Pass {
        Pass {
            mode: if eligible { mode() } else { OFF },
            windows: Vec::new(),
            next: 0,
            keys: std::collections::HashSet::new(),
            room: true,
            widened: false,
            look: None,
        }
    }

    pub(crate) fn mode(&self) -> u8 {
        self.mode
    }

    /// The walk at the slot at `pos` of `due`, the pass having run `ran`, the card with `room` or not: windows
    /// prepared as the walk comes to them.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn at(
        &mut self,
        pos: usize,
        due: &[(u32, u64)],
        heap: &crate::descriptor::Heap,
        host: &crate::descriptor::host::HostHeap,
        ran: Duration,
        room: bool,
    ) {
        if self.mode == OFF || (self.windows.is_empty() && ran < after()) {
            return;
        }
        if self.room && !room {
            for (w, _) in &self.windows {
                w.no_make.store(true, Ordering::Release);
            }
        }
        self.room = room;
        // Windows the walk is past.
        while let Some((w, _)) = self.windows.first()
            && w.to <= pos
        {
            let (w, work) = self.windows.remove(0);
            self.retire(&w, &work);
        }
        if let Some((w, _)) = self.windows.first() {
            w.went_past(pos);
        }
        if self.windows.is_empty() {
            self.next = self.next.max(pos);
        }
        while self.windows.len() < 2 && self.next < due.len() {
            let from = self.next;
            let to = due.len().min(from + width());
            self.next = to;
            let w = Arc::new(self.prepare(from, to, due, heap, host));
            let jobs = w.line.len();
            let work: Arc<dyn crate::tex_ahead::Work> = w.clone();
            if jobs > 0 {
                crate::tex_ahead::post(work.clone(), jobs.min(crate::tex_ahead::helpers()));
            }
            self.windows.push((w, work));
        }
        if !self.widened {
            self.widened = true;
            C[PASSES].fetch_add(1, Ordering::Relaxed);
        }
    }

    fn prepare(
        &mut self,
        from: usize,
        to: usize,
        due: &[(u32, u64)],
        heap: &crate::descriptor::Heap,
        host: &crate::descriptor::host::HostHeap,
    ) -> Window {
        use crate::descriptor::View;
        C[WINDOWS].fetch_add(1, Ordering::Relaxed);
        let mut jobs = Vec::new();
        for (pos, &(index, _)) in due.iter().enumerate().take(to).skip(from) {
            // A slot with a recheck look: the walk's print decides first, and mostly ends the slot.
            if host.texture_slot_checked(index).is_some() {
                continue;
            }
            let Some(View::Placed(false, words, desc)) = heap.handle(index).and_then(crate::descriptor::view) else {
                continue;
            };
            const BUFFER: u32 = 1;
            if words[0] == BUFFER {
                continue;
            }
            // The texture object the walk's `placed_texture` names (made now if it is the first ask: the same
            // object that ask makes; no host copy, no level wanted).
            let address = u64::from(desc[10]) | u64::from(desc[11]) << 32;
            let Some(texture) = crate::resource::texture_at(address, &words) else {
                continue;
            };
            if !crate::resource::title_fills(texture) || self.keys.contains(&(texture as usize)) {
                continue;
            }
            let kind = match crate::resource::made_copy(texture) {
                None if self.room => Kind::Make,
                None => continue,
                Some(copy) => {
                    let holds = copy.holds.lock().unwrap_or_else(|e| e.into_inner()).is_some();
                    if !holds || !crate::texture::same_looks() || crate::texture::is_staged(texture) {
                        continue;
                    }
                    Kind::Look
                }
            };
            // Only a texture all mapped (one away or in part is the walk's own case, before these steps).
            let first = crate::resource::first_mip(&desc);
            let len = crate::resource::placed_bytes_from(&words, first).unwrap_or(1);
            if crate::texture::mapped_bytes(address as *const u8, len as usize) < len {
                continue;
            }
            self.keys.insert(texture as usize);
            jobs.push(Job { kind, pos, resource: texture as usize, first });
        }
        if jobs.len() < least() {
            C[SMALL].fetch_add(1, Ordering::Relaxed);
            for job in &jobs {
                self.keys.remove(&job.resource);
            }
            jobs.clear();
        }
        for job in &jobs {
            C[if job.kind == Kind::Make { JOBS_MAKE } else { JOBS_LOOK }].fetch_add(1, Ordering::Relaxed);
        }
        Window {
            from,
            to,
            mode: self.mode,
            line: Line::new(jobs),
            no_make: AtomicBool::new(!self.room),
            look_most: look_most(),
            passed: AtomicUsize::new(0),
        }
    }

    fn retire(&mut self, w: &Window, work: &Arc<dyn crate::tex_ahead::Work>) {
        w.went_past(w.to);
        w.line.stop();
        crate::tex_ahead::withdraw(work);
        for i in 0..w.line.len() {
            self.keys.remove(&w.line.job(i).resource);
        }
    }

    /// The window and job of the slot at `pos` of that kind and texture.
    fn job(&self, pos: usize, kind: Kind, resource: usize) -> Option<(&Window, usize)> {
        let (w, _) = self.windows.iter().find(|(w, _)| w.from <= pos && pos < w.to)?;
        w.find(pos, kind, resource).map(|i| (&**w, i))
    }

    fn take<'a>(w: &'a Window, i: usize) -> Option<&'a Out> {
        let began = Instant::now();
        let (got, waited) = w.line.get(i, WAIT_MOST);
        if waited {
            C[WAITS].fetch_add(1, Ordering::Relaxed);
            C[WAIT_NS].fetch_add(began.elapsed().as_nanos() as u64, Ordering::Relaxed);
        }
        match got {
            Got::Done(out) => {
                if out.is_none() {
                    C[NOTHING].fetch_add(1, Ordering::Relaxed);
                }
                out
            }
            Got::Left => {
                C[TAKEN_BACK].fetch_add(1, Ordering::Relaxed);
                None
            }
            Got::Late => {
                C[LATE].fetch_add(1, Ordering::Relaxed);
                None
            }
        }
    }

    /// The walk's host-texture step for the slot at `pos`, just before its `resource::host_resource(resource)`:
    /// the copy a helper is making is waited for; verify (and on, for a copy a helper made): what the walk would
    /// make now compared with the helper's plan.
    pub(crate) fn before_host(&mut self, pos: usize, resource: This) {
        if self.mode == OFF {
            return;
        }
        let Some((w, i)) = self.job(pos, Kind::Make, resource as usize) else {
            return;
        };
        let new = crate::resource::made_copy(resource).is_none();
        let Some(out) = Self::take(w, i) else {
            return;
        };
        let compare = match self.mode {
            VERIFY => new,
            _ => out.made,
        };
        if let (true, Some(ahead)) = (compare, out.plan) {
            let today = crate::resource::host_plan(resource, None);
            C[CMP_PLAN].fetch_add(1, Ordering::Relaxed);
            if today != Some(ahead) {
                let n = C[DIFF_PLAN].fetch_add(1, Ordering::Relaxed);
                if n < 20 {
                    tracing::warn!(
                        ?resource,
                        ahead = ?ahead,
                        today = ?today,
                        helper_us_before = now_us().saturating_sub(out.at),
                        "texture pass wide: DIFFERENT host texture plan (on pages/levels, first level): the helper's \
                         and the walk's"
                    );
                }
            }
        }
    }

    /// The walk's same-bytes look for the slot at `pos` (`texture::unchanged(resource, first)`): on, with the read a
    /// helper made where it applies; verify, today's, compared with the read made ahead.
    pub(crate) fn same(&mut self, pos: usize, resource: This, first: u32) -> bool {
        use crate::texture::{Ahead, unchanged, unchanged_with};
        self.look = None;
        if self.mode == OFF {
            return unchanged(resource, first);
        }
        let look = self
            .job(pos, Kind::Look, resource as usize)
            .and_then(|(w, i)| Self::take(w, i))
            .and_then(|out| out.look.map(|l| (l, out.at)));
        let Some((look, at)) = look else {
            return unchanged(resource, first);
        };
        let age = now_us().saturating_sub(at);
        C[AGE_SUM].fetch_add(age, Ordering::Relaxed);
        C[AGE_MAX].fetch_max(age, Ordering::Relaxed);
        if self.mode == ON {
            let (same, used) = unchanged_with(resource, first, Ahead::Use(&look)).unwrap_or((false, false));
            C[if used { LOOK_USED } else { LOOK_AGAIN }].fetch_add(1, Ordering::Relaxed);
            self.look = Some((look, used));
            return same;
        }
        let today = unchanged(resource, first);
        if let Some((ahead, true)) = unchanged_with(resource, first, Ahead::Only(&look)) {
            C[CMP_LOOK].fetch_add(1, Ordering::Relaxed);
            if ahead != today {
                let n = C[DIFF_LOOK].fetch_add(1, Ordering::Relaxed);
                C[if ahead { LATE_RISK } else { EARLY }].fetch_add(1, Ordering::Relaxed);
                if n < 40 {
                    tracing::warn!(
                        ?resource,
                        first,
                        ahead_same = ahead,
                        today_same = today,
                        helper_read_us_before = age,
                        "texture pass wide (verify): DIFFERENT same-bytes verdict: the read made ahead and today's"
                    );
                }
            }
        }
        self.look = Some((look, false));
        today
    }

    /// The print that starts the recheck chain of a slot the look found the same (`at`, `len`: its span): on, the
    /// print a helper read right after the bytes the verdict came from; else today's (verify: compared).
    pub(crate) fn print(&mut self, at: u64, len: u64) -> u64 {
        let look = self.look.take();
        if self.mode == ON
            && let Some((look, true)) = look
            && look.span == Some((at, len))
            && look.print != 0
        {
            C[PRINT_USED].fetch_add(1, Ordering::Relaxed);
            return look.print;
        }
        let today = crate::texture::fingerprint(at, len);
        if self.mode == VERIFY
            && let Some((look, _)) = look
            && look.span == Some((at, len))
            && look.print != 0
        {
            C[CMP_PRINT].fetch_add(1, Ordering::Relaxed);
            if look.print != today {
                C[DIFF_PRINT].fetch_add(1, Ordering::Relaxed);
            }
        }
        today
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        if self.mode == OFF {
            return;
        }
        for (w, work) in std::mem::take(&mut self.windows) {
            self.retire(&w, &work);
            if !w.line.idle(WAIT_MOST) {
                C[LATE].fetch_add(1, Ordering::Relaxed);
            }
        }
        line();
    }
}

// ---- Counters since the start, a line every 5 s.

static C: [AtomicU64; 27] = [const { AtomicU64::new(0) }; 27];
const PASSES: usize = 0;
const WINDOWS: usize = 1;
const SMALL: usize = 2;
const JOBS_MAKE: usize = 3;
const JOBS_LOOK: usize = 4;
const BY_HELPERS: usize = 5;
const NOTHING: usize = 6;
const TAKEN_BACK: usize = 7;
const WAITS: usize = 8;
const WAIT_NS: usize = 9;
const LATE: usize = 10;
const MADE_HELPER: usize = 11;
const MADE_UNASKED: usize = 12;
const LOOK_USED: usize = 13;
const LOOK_AGAIN: usize = 14;
const PRINT_USED: usize = 15;
const AGE_SUM: usize = 16;
const AGE_MAX: usize = 17;
const CMP_PLAN: usize = 18;
const DIFF_PLAN: usize = 19;
const CMP_LOOK: usize = 20;
const DIFF_LOOK: usize = 21;
const LATE_RISK: usize = 22;
const EARLY: usize = 23;
const CMP_PRINT: usize = 24;
const DIFF_PRINT: usize = 25;

fn line() {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = crate::host::now_ms();
    let next = NEXT.load(Ordering::Relaxed);
    if now < next || NEXT.compare_exchange(next, now + 5000, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    let c = |i: usize| C[i].load(Ordering::Relaxed);
    let taken = c(LOOK_USED) + c(LOOK_AGAIN) + c(CMP_LOOK);
    tracing::info!(
        "texture pass wide (VICTORY_TEX_PASS_PAR={}), since the start: {} passes widened, {} windows ({} with too few \
         jobs); jobs: {} host textures, {} same-bytes looks; {} done by the helpers ({} found nothing to do), {} \
         taken back by the walk; the walk waited for a helper {} times, {:.1} ms in all, {} too long; host copies made \
         by the helpers {} ({} for a slot the walk then went past); looks: {} answered by the read made ahead, {} read \
         again (memory or bytes moved), {} prints taken; age of a look's read {:.2} ms on average, {:.2} at most; \
         compared: {} plans, {} looks, {} prints; DIFFERENT {} ({} plans, {} looks: {} ahead same and today changed, \
         {} the other way); prints differ {}",
        name(asked()),
        c(PASSES),
        c(WINDOWS),
        c(SMALL),
        c(JOBS_MAKE),
        c(JOBS_LOOK),
        c(BY_HELPERS),
        c(NOTHING),
        c(TAKEN_BACK),
        c(WAITS),
        c(WAIT_NS) as f64 / 1e6,
        c(LATE),
        c(MADE_HELPER),
        c(MADE_UNASKED),
        c(LOOK_USED),
        c(LOOK_AGAIN),
        c(PRINT_USED),
        c(AGE_SUM) as f64 / 1e3 / taken.max(1) as f64,
        c(AGE_MAX) as f64 / 1e3,
        c(CMP_PLAN),
        c(CMP_LOOK),
        c(CMP_PRINT),
        c(DIFF_PLAN) + c(DIFF_LOOK),
        c(DIFF_PLAN),
        c(DIFF_LOOK),
        c(LATE_RISK),
        c(EARLY),
        c(DIFF_PRINT)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_reads_its_values() {
        assert_eq!(parse(None), OFF);
        assert_eq!(parse(Some("0")), OFF);
        assert_eq!(parse(Some(" 1 ")), ON);
        assert_eq!(parse(Some("Verify")), VERIFY);
        assert_eq!(parse(Some("yes")), OFF);
        assert_eq!(name(VERIFY), "verify");
    }

    /// Every job is done exactly once, by the helpers or taken back by the walk, whatever the order they meet in;
    /// what a helper made is what the walk gets.
    #[test]
    fn each_job_once_by_a_helper_or_the_walk() {
        for round in 0..50 {
            let n = 200;
            let line = Line::new((0..n).collect::<Vec<usize>>());
            let ran: Vec<AtomicU64> = (0..n).map(|_| AtomicU64::new(0)).collect();
            let mut walk_did = 0;
            let mut from_helpers = 0;
            std::thread::scope(|s| {
                for _ in 0..3 {
                    s.spawn(|| {
                        line.work(|&j| {
                            ran[j].fetch_add(1, Ordering::Relaxed);
                            if j % 7 == 0 { None } else { Some(j * 10) }
                        })
                    });
                }
                for i in 0..n {
                    if (i + round) % 5 == 0 {
                        std::thread::yield_now();
                    }
                    match line.get(i, Duration::from_secs(5)).0 {
                        Got::Done(Some(&v)) => {
                            assert_eq!(v, i * 10);
                            from_helpers += 1;
                        }
                        Got::Done(None) => assert_eq!(i % 7, 0),
                        Got::Left => {
                            ran[i].fetch_add(1, Ordering::Relaxed);
                            walk_did += 1;
                        }
                        Got::Late => panic!("a helper took 5 s"),
                    }
                }
            });
            assert!(ran.iter().all(|r| r.load(Ordering::Relaxed) == 1), "round {round}: a job done twice or never");
            assert!(walk_did + from_helpers <= n);
        }
    }

    /// A stopped line starts nothing more; what nobody started is taken back, and a later `get` says so.
    #[test]
    fn a_stopped_line_starts_nothing() {
        let line = Line::new(vec![1u32, 2, 3, 4]);
        assert_eq!(line.get(0, Duration::ZERO).0, Got::Left);
        line.stop();
        assert!(line.exhausted());
        assert_eq!(line.work(|_| -> Option<u32> { panic!("ran after the stop") }), 0);
        for i in 0..4 {
            assert_eq!(line.get(i, Duration::ZERO).0, Got::Left);
        }
        assert!(line.idle(Duration::ZERO));
    }

    /// A job the walk went past is taken back (a helper never starts it); one a helper did and the walk never asked
    /// for is reported once, one it asked for is not.
    #[test]
    fn jobs_gone_past_are_taken_back() {
        let line = Line::new(vec![0usize, 1, 2]);
        assert_eq!(line.work(|&j| Some(j + 100)), 3);
        assert_eq!(line.get(1, Duration::ZERO).0, Got::Done(Some(&101)));
        assert_eq!(line.get(1, Duration::ZERO).0, Got::Done(Some(&101)), "asked again: the same");
        assert_eq!(line.leave(0), Some(&100), "done, never asked for");
        assert_eq!(line.leave(1), None, "asked for");
        let fresh = Line::new(vec![5usize, 6]);
        assert_eq!(fresh.leave(0), None);
        assert_eq!(fresh.work(|&j| Some(j)), 1, "only the job not taken back runs");
        assert_eq!(fresh.get(1, Duration::ZERO).0, Got::Done(Some(&6)));
        assert_eq!(fresh.get(0, Duration::ZERO).0, Got::Left);
    }

    /// The walk waits for a job under way, and gives up after its wait.
    #[test]
    fn the_walk_waits_for_a_job_under_way() {
        let line = Line::new(vec![0usize]);
        let started = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                line.work(|_| {
                    started.store(true, Ordering::Release);
                    std::thread::sleep(Duration::from_millis(30));
                    Some(7usize)
                })
            });
            while !started.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            let (got, waited) = line.get(0, Duration::from_secs(5));
            assert!(waited);
            assert_eq!(got, Got::Done(Some(&7)));
        });
        let slow = Line::new(vec![0usize]);
        let started = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                slow.work(|_| {
                    started.store(true, Ordering::Release);
                    std::thread::sleep(Duration::from_millis(60));
                    Some(1usize)
                })
            });
            while !started.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            assert_eq!(slow.get(0, Duration::from_millis(5)), (Got::Late, true));
            assert!(slow.idle(Duration::from_secs(5)));
        });
    }
}
