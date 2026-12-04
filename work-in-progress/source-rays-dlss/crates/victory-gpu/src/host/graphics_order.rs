//! Recorded-order overlap counts for the title's 174 MiB graphics buffer.

use std::fmt::Write;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use super::{HostList, Step, card_steps::FillTo};

const PAGE: usize = 1 << 16;
const BYTES: usize = 174 << 20;
static TARGET: AtomicUsize = AtomicUsize::new(0);

pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_GRAPHICS_ORDER").is_some_and(|v| v == "1"))
}

pub(crate) fn register(start: u64, len: u64) {
    static COPY_BOUNDARIES: OnceLock<bool> = OnceLock::new();
    if len == BYTES as u64
        && (1..=(1 << 32) - len).contains(&start)
        && (on() || super::place::ordered_graphics_constants() || super::graphics_direct_constants()
            || *COPY_BOUNDARIES.get_or_init(|| std::env::var_os("VICTORY_GRAPHICS_COPY_BOUNDARIES").is_some_and(|v| v == "1")))
    {
        TARGET.store(start as usize, Relaxed);
    }
}

pub(crate) fn overlaps(address: usize, len: usize) -> bool {
    let target = TARGET.load(Relaxed);
    target != 0 && len != 0 && address < target + BYTES && address.saturating_add(len) > target
}

pub(super) fn contains(address: u64, len: u64) -> bool {
    let target = TARGET.load(Relaxed) as u64;
    target != 0 && address >= target && address.saturating_add(len) <= target + BYTES as u64
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Stamp {
    submission: u64,
    list: usize,
    frame: u64,
}

#[derive(Clone, Copy, Default)]
struct Page {
    gpu_read: Stamp,
    gpu_write: Stamp,
    declared_write: Stamp,
}

#[derive(Clone, Copy, Default)]
struct Count {
    steps: u64,
    bytes: u64,
    /// Closest earlier matching touch for each step.
    after: [u64; 4],
    after_declared_write: [u64; 4],
}

const REFRESH: usize = 0;
const GPU_WRITE: usize = 1;
const CONSTANT: usize = 2;
const FILL: usize = 3;
const TEXTURE_FILL: usize = 4;
const CARD_FILL: usize = 5;
const TEXTURE: usize = 6;
const COPY_READ: usize = 7;
const COPY_WRITE: usize = 8;
const RUN_COPY_READ: usize = 9;
const RUN_COPY_WRITE: usize = 10;
const CARD_COPY_READ: usize = 11;
const CARD_COPY_WRITE: usize = 12;
const PLACED_READ: usize = 13;
const PLACED_WRITE: usize = 14;
const HOST_READ: usize = 15;
const PLANE_READ: usize = 16;
const OPAQUE_RUN: usize = 17;

const NAMES: [&str; 18] = [
    "refresh", "gpu_write", "table_constant_fill", "generic_fill", "texture_fill", "card_fill", "texture_stage_read", "cpu_copy_read",
    "cpu_copy_write", "cpu_run_copy_read", "cpu_run_copy_write", "card_copy_read", "card_copy_write", "placed_read", "placed_write", "host_read",
    "plane_read", "opaque_run",
];

#[derive(Default)]
struct Counts([Count; NAMES.len()]);

impl Counts {
    fn note(&mut self, kind: usize, bytes: usize, previous: Stamp, declared: Stamp, now: Stamp) {
        let count = &mut self.0[kind];
        count.steps += 1;
        count.bytes += bytes as u64;
        for (previous, counts) in [(previous, &mut count.after), (declared, &mut count.after_declared_write)] {
            if previous.submission != 0 {
                let scope = if previous.submission == now.submission {
                    usize::from(previous.list != now.list)
                } else if previous.frame == now.frame {
                    2
                } else {
                    3
                };
                counts[scope] += 1;
            }
        }
    }

    fn line(&self, scope: &str, frame: u64, target: usize) {
        let mut counts = String::new();
        for (name, count) in NAMES.iter().zip(&self.0).filter(|(_, count)| count.steps != 0) {
            let _ = write!(counts, " {name}={}/{}:{:?}", count.steps, count.bytes, count.after);
            if count.after_declared_write != [0; 4] {
                let _ = write!(counts, "/declared_gpu_write:{:?}", count.after_declared_write);
            }
        }
        if !counts.is_empty() {
            tracing::info!(scope, frame, target = format_args!("{target:#x}"), "graphics order, recorded steps/bytes:[same list, earlier list, earlier submission this frame, earlier frame], 64 KiB pages:{counts}");
        }
    }
}

struct Seen {
    target: usize,
    pages: Vec<Page>,
    last_gpu: Stamp,
    frame: u64,
    frame_counts: Counts,
    interval_at: u64,
    interval_counts: Counts,
}

impl Seen {
    fn clip(&self, address: usize, len: usize) -> Option<(Range<usize>, usize)> {
        let from = address.max(self.target);
        let to = address.saturating_add(len).min(self.target + BYTES);
        (from < to).then(|| ((from - self.target) / PAGE..(to - self.target).div_ceil(PAGE), to - from))
    }

    fn note(&mut self, kind: usize, bytes: usize, previous: Stamp, declared: Stamp, now: Stamp) {
        self.frame_counts.note(kind, bytes, previous, declared, now);
        self.interval_counts.note(kind, bytes, previous, declared, now);
    }

    fn read(&mut self, kind: usize, address: usize, len: usize, gpu: bool, now: Stamp) {
        let Some((pages, bytes)) = self.clip(address, len) else {
            return;
        };
        let mut previous = Stamp::default();
        let mut declared = Stamp::default();
        for page in &self.pages[pages.clone()] {
            previous = previous.max(page.gpu_write);
            declared = declared.max(page.declared_write);
        }
        self.note(kind, bytes, previous, declared, now);
        if gpu {
            self.last_gpu = now;
            for page in &mut self.pages[pages] {
                page.gpu_read = now;
            }
        }
    }

    fn write(&mut self, kind: usize, address: usize, len: usize, gpu: bool, now: Stamp) {
        let Some((pages, bytes)) = self.clip(address, len) else {
            return;
        };
        let previous = self.pages[pages.clone()].iter().map(|p| p.gpu_write.max(p.gpu_read)).max().unwrap_or_default();
        self.note(kind, bytes, previous, Stamp::default(), now);
        if gpu {
            self.last_gpu = now;
            for page in &mut self.pages[pages] {
                page.gpu_write = now;
                if kind == GPU_WRITE {
                    page.declared_write = now;
                }
            }
        }
    }

    fn copy(&mut self, kinds: (usize, usize), dst: usize, src: usize, len: usize, gpu: bool, now: Stamp) {
        // Both sides must be compared with the steps before this copy.
        self.read(kinds.0, src, len, false, now);
        self.write(kinds.1, dst, len, false, now);
        if gpu {
            if let Some((pages, _)) = self.clip(src, len) {
                self.last_gpu = now;
                for page in &mut self.pages[pages] {
                    page.gpu_read = now;
                }
            }
            if let Some((pages, _)) = self.clip(dst, len) {
                self.last_gpu = now;
                for page in &mut self.pages[pages] {
                    page.gpu_write = now;
                }
            }
        }
    }
}

pub(super) fn submission(submission: u64, runs: &[&HostList], taken: impl Fn(&HostList, usize) -> bool) {
    if TARGET.load(Relaxed) == 0 {
        for list in runs {
            for step in &list.deferred().copies {
                if let Step::Refresh(shadow, ..) | Step::GpuWrite(shadow, ..) = step {
                    let (start, len) = shadow.span();
                    register(start, len);
                }
            }
            if TARGET.load(Relaxed) != 0 {
                break;
            }
        }
    }
    let target = TARGET.load(Relaxed);
    if target == 0 {
        return;
    }
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let mut state = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let frame = crate::frame::current();
    let time = super::now_ms();
    if state.as_ref().is_none_or(|s| s.target != target) {
        tracing::info!(target = format_args!("{target:#x}"), "graphics order: recorded/coalesced ranges and page overlap estimates, without execution timing or opaque Run addresses");
        *state = Some(Seen {
            target,
            pages: vec![Page::default(); BYTES.div_ceil(PAGE) + 1],
            last_gpu: Stamp::default(),
            frame,
            frame_counts: Counts::default(),
            interval_at: time,
            interval_counts: Counts::default(),
        });
    }
    let Some(seen) = state.as_mut() else { return };
    if seen.frame != frame {
        std::mem::take(&mut seen.frame_counts).line("frame", seen.frame, target);
        seen.frame = frame;
    }
    if time.saturating_sub(seen.interval_at) >= 5000 {
        std::mem::take(&mut seen.interval_counts).line("interval", frame, target);
        seen.interval_at = time;
    }
    for (list, commands) in runs.iter().enumerate() {
        let now = Stamp { submission, list, frame };
        let deferred = commands.deferred();
        for (i, step) in deferred.copies.iter().enumerate() {
            match step {
                &Step::Refresh(_, at, len) => seen.read(REFRESH, at, len, true, now),
                &Step::GpuWrite(_, at, len) => seen.write(GPU_WRITE, at, len, true, now),
                Step::Fill(dst, src, len, to) => {
                    let card = taken(commands, i);
                    let kind = if card {
                        CARD_FILL
                    } else if matches!(to, Some(FillTo::Slot(..))) {
                        CONSTANT
                    } else if deferred.texture_fills.contains(dst) {
                        TEXTURE_FILL
                    } else {
                        FILL
                    };
                    seen.read(kind, *src, *len, card, now);
                }
                Step::Texture(staging) => {
                    let (at, len) = staging.memory();
                    seen.read(TEXTURE, at, len, false, now);
                }
                &Step::Copy(dst, src, len) => {
                    let card = taken(commands, i);
                    let kinds = if card { (CARD_COPY_READ, CARD_COPY_WRITE) } else { (COPY_READ, COPY_WRITE) };
                    seen.copy(kinds, dst, src, len, card, now);
                }
                Step::Placed(p) => {
                    seen.copy((PLACED_READ, PLACED_WRITE), p.dst, p.src, p.len, true, now);
                }
                &Step::Host(_, (from, to)) => seen.read(HOST_READ, from, to.saturating_sub(from), false, now),
                &Step::Plane((at, len), _) => seen.read(PLANE_READ, at, len, false, now),
                Step::Run(run) => {
                    if let Some((dst, src, len)) = run.title_copy {
                        seen.copy((RUN_COPY_READ, RUN_COPY_WRITE), dst, src, len, false, now);
                    } else {
                        seen.note(OPAQUE_RUN, 0, seen.last_gpu, Stamp::default(), now);
                    }
                }
            }
        }
    }
}
