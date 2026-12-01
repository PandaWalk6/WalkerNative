//! Caller-wall timing of merge_under_writes between guest presents.
//! The next guest present number is shared with the capture and list sampler.
//! The owning thread reports a frame on its first later merge call. The final
//! sample can remain unreported, and frames with no call produce no record.
//! A call crossing a present is charged to its entry frame and flagged.
use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;

#[derive(Clone, Copy)]
pub(super) enum Stage { Setup, Select, Lock, Compare, Publish }

#[derive(Clone, Copy)]
pub(super) enum Exit { Complete, Split, Empty, Untracked, NoJournal, NoReference, Budget }

#[derive(Default)]
struct Frame {
    number: u64,
    ns: [u64; 5],
    exits: [u64; 7],
    visited: usize,
    stale: usize,
    compared: usize,
    ranges: usize,
    crossings: usize,
}

thread_local! { static TOTAL: RefCell<Frame> = RefCell::default(); }

impl Frame {
    fn report(&self) {
        let [setup, select, lock, compare, publish] = self.ns.map(|ns| ns as f64 / 1e6);
        let [complete, split, empty, untracked, no_journal, no_reference, budget] = self.exits;
        tracing::info!("flight merge caller cost (VICTORY_FLIGHT_MERGE_COST): present frame {}, calls {}, stages ms: setup {setup:.3}, watch/stale {select:.3}, reference locks {lock:.3}, compare through join {compare:.3}, publish {publish:.3}; page visits {}, stale {}, successfully compared {}, changed ranges {}; exits complete {complete}, split {split}, empty {empty}, untracked {untracked}, no journal {no_journal}, no reference {no_reference}, budget {budget}; crossed present {}",
            self.number, self.exits.iter().sum::<u64>(), self.visited, self.stale, self.compared, self.ranges, self.crossings);
    }
}

pub(super) struct Call {
    frame: u64,
    last: Instant,
    stage: Stage,
    ns: [u64; 5],
    pub(super) exit: Exit,
    pub(super) visited: usize,
    pub(super) stale: usize,
    pub(super) compared: usize,
    pub(super) ranges: usize,
}

impl Call {
    pub(super) fn begin() -> Option<Self> {
        static ENABLED: OnceLock<bool> = OnceLock::new();
        if !*ENABLED.get_or_init(|| crate::switch::on("VICTORY_FLIGHT_MERGE_COST")) { return None; }
        let frame = crate::queue::presented() + 1;
        TOTAL.with_borrow_mut(|old| {
            if old.number != 0 && old.number != frame {
                old.report();
                *old = Frame::default();
            }
        });
        if frame < 3800 || frame % 8 != 3 { return None; }
        Some(Self {
            frame, last: Instant::now(), stage: Stage::Setup, ns: [0; 5], exit: Exit::Complete,
            visited: 0, stale: 0, compared: 0, ranges: 0,
        })
    }

    pub(super) fn next(&mut self, stage: Stage) {
        let now = Instant::now();
        self.ns[self.stage as usize] += (now - self.last).as_nanos() as u64;
        self.stage = stage;
        self.last = now;
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        self.next(self.stage);
        TOTAL.with_borrow_mut(|total| {
            total.number = self.frame;
            for (sum, ns) in total.ns.iter_mut().zip(self.ns) { *sum += ns; }
            total.exits[self.exit as usize] += 1;
            total.visited += self.visited;
            total.stale += self.stale;
            total.compared += self.compared;
            total.ranges += self.ranges;
            total.crossings += usize::from(crate::queue::presented() + 1 != self.frame);
        });
    }
}
