//! (RT1, rays stage 2, W4) Two precise fixes for the title's dynamic ray-tracing structures landing on each other,
//! each behind its own switch, off by default. Notes: `fault-sites\ray-tracing-work.md`.
//!
//! The title builds a structure with its builder (`XboxBvhBuilder.dll`, translated), has a one-thread stage store the
//! structure's compacted size into a small slot, copies the slot into memory it reads back, and a frame or two later
//! takes memory of that size and has the structure cloned there. A size that is not this structure's (an older one, or
//! one read before the stage that builds the header had stored its node count) makes the clone run over the
//! structures behind its target.
//!
//! - `VICTORY_BVH_BARRIER=1` ([`builder_barrier`]): a global unordered-access barrier before every dispatch of the
//!   builder, and before the first other dispatch after the builder's in the same list. A stage reads what the stage
//!   before it stored, and the console's wait between them may not be a call we see (our `sync` is a barrier only where
//!   the title calls it). Idea: Prometheus 0.6-exp1 `VICTORY_BVH_BARRIER` (`draw.rs`), after Whiplash AMD #66; written
//!   anew here (per recording thread, not one global per process).
//! - `VICTORY_SLOT_COPY_LATE=1` ([`slot_copies_late`]): the slots the builder is asked compacted sizes into are noted,
//!   and the title's copy out of one is made once its list has run (a bottom-of-pipe write of the slot's bytes), not
//!   on the CPU at submission, before the stage that stores the size has run. Idea: Prometheus 0.6-exp1
//!   `VICTORY_SLOT_COPY_LATE` (`memory.rs`, `list.rs`), after Whiplash AMD #66.
//!
//! Their claim for both together [T, another fork]: clones longer than their target 165 of 1,543 -> 56 of 975 (the
//! barrier) -> 0 (both). Ours to measure (`VICTORY_BVH_TRACE=1`, its summary line).
//!
//! A line every ten seconds (with the memory-by-address line) counts what each did.

use std::cell::Cell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{OnceLock, RwLock};

use windows::Win32::Graphics::Direct3D12::*;

use crate::host::HostList;

fn one(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| v == "1")
}

/// `VICTORY_BVH_BARRIER=1` (off).
pub(crate) fn builder_barrier() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| one("VICTORY_BVH_BARRIER"))
}

/// `VICTORY_SLOT_COPY_LATE=1` (off).
pub(crate) fn slot_copies_late() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| one("VICTORY_SLOT_COPY_LATE"))
}

thread_local! {
    /// The host list (by address) whose last dispatch recorded on this thread was the builder's: its next other
    /// dispatch waits for it too.
    static AFTER_BUILDER: Cell<usize> = const { Cell::new(0) };
}

/// Barriers put in, late slot copies made, size slots noted (since the last line).
static COUNTS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
const BARRIERS: usize = 0;
const LATE_COPIES: usize = 1;
const SLOTS_NOTED: usize = 2;

/// (`draw.rs`, right before a dispatch is recorded) With [`builder_barrier`]: a global unordered-access barrier before
/// a dispatch of the builder (`builder`) and before the first other dispatch after one in the same list.
pub(crate) fn before_dispatch(list: &HostList, builder: bool) {
    if !builder_barrier() {
        return;
    }
    let key = std::ptr::from_ref(list) as usize;
    let after = AFTER_BUILDER.with(Cell::get) == key;
    if !builder && !after {
        return;
    }
    let barrier = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }),
        },
    };
    // SAFETY: an open list; a barrier that names no resource.
    unsafe { list.list.ResourceBarrier(&[barrier]) };
    AFTER_BUILDER.with(|a| a.set(if builder { key } else { 0 }));
    COUNTS[BARRIERS].fetch_add(1, Relaxed);
}

/// Slots (8-byte aligned title addresses) the builder was asked compacted sizes into.
static SIZE_SLOTS: RwLock<Option<HashSet<u64>>> = RwLock::new(None);
/// Most slots remembered: the title uses a ring of them in a small buffer.
const SLOTS_MOST: usize = 1 << 16;

/// (`memory::ready`, a dispatch of the builder's one-thread size stage, mode 1: the compacted size) With
/// [`slot_copies_late`]: `slot` is noted.
pub(crate) fn note_size_slot(slot: u64) {
    if !slot_copies_late() {
        return;
    }
    let mut set = SIZE_SLOTS.write().unwrap_or_else(|e| e.into_inner());
    let set = set.get_or_insert_with(HashSet::new);
    if set.len() >= SLOTS_MOST {
        set.clear();
    }
    if set.insert(slot & !7) {
        COUNTS[SLOTS_NOTED].fetch_add(1, Relaxed);
    }
}

/// (`list.rs`, a title copy of `len` bytes out of `at`) Whether it holds a noted size slot: then the copy is made once
/// its list has run ([`late_copy_made`]).
pub(crate) fn is_size_slot(at: u64, len: u64) -> bool {
    if len == 0 || len > 4096 || !slot_copies_late() {
        return false;
    }
    let set = SIZE_SLOTS.read().unwrap_or_else(|e| e.into_inner());
    let Some(set) = set.as_ref() else { return false };
    (at & !7..at + len).step_by(8).any(|a| set.contains(&a))
}

/// A copy out of a size slot was deferred to its list's end.
pub(crate) fn late_copy_made() {
    COUNTS[LATE_COPIES].fetch_add(1, Relaxed);
}

/// (`memory.rs` report, every ten seconds) The line, when either switch is on.
pub(crate) fn report(frames: f64) {
    if !builder_barrier() && !slot_copies_late() {
        return;
    }
    let [b, l, s] = [BARRIERS, LATE_COPIES, SLOTS_NOTED].map(|i| COUNTS[i].swap(0, Relaxed));
    tracing::info!(
        "rays stage 2 (W4): per frame {:.1} barriers around the structure builder (VICTORY_BVH_BARRIER={}), {:.2} copies out \
         of compacted-size slots made once their list had run (VICTORY_SLOT_COPY_LATE={}), {:.2} size slots noted",
        b as f64 / frames,
        u8::from(builder_barrier()),
        l as f64 / frames,
        u8::from(slot_copies_late()),
        s as f64 / frames
    );
}

/// (RT2, `VICTORY_FAULT_FAR=1`, `victory_shader::emit::fault_far`) Reads by address at or past the directory's end:
/// the programs translated that read title memory by address, by their tag ([`victory_shader::emit::program_tag`];
/// a fault note carries its low byte), and the reads seen since the last line, by unclamped page and tag byte.
#[derive(Default)]
struct Far {
    programs: std::collections::HashMap<u32, String>,
    seen: std::collections::HashMap<(u32, u32), u64>,
    said: u32,
    all: u64,
}

static FAR: std::sync::Mutex<Option<Far>> = std::sync::Mutex::new(None);

fn far<R>(f: impl FnOnce(&mut Far) -> R) -> R {
    f(FAR.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Far::default))
}

impl Far {
    /// The programs whose tag has the low byte `tag` (a byte matches about one program in 256).
    fn named(&self, tag: u32) -> String {
        let mut names: Vec<&str> = self.programs.iter().filter(|(t, _)| *t & 0xFF == tag).map(|(_, n)| n.as_str()).collect();
        names.sort_unstable();
        if names.is_empty() {
            return "none known".into();
        }
        names.join(" | ")
    }
}

/// (`pipeline.rs`, a shader translated, with the switch on) A program that reads title memory by address (its
/// translation notes faults): its tag and how to name it.
pub(crate) fn far_program(container: &[u8], label: impl FnOnce() -> String) {
    if !victory_shader::emit::fault_far() {
        return;
    }
    let tag = victory_shader::emit::program_tag(container);
    far(|f| {
        f.programs.entry(tag).or_insert_with(label);
    });
}

/// (`memory.rs` `take_faults`) A note of a page at or past the directory's last entry: the unclamped page and the
/// reading program's tag byte. The first 24 get a line each.
pub(crate) fn far_read(page: u32, tag: u32, frame: u64) {
    far(|f| {
        *f.seen.entry((page, tag)).or_insert(0) += 1;
        f.all += 1;
        if f.said < 24 {
            f.said += 1;
            tracing::warn!(
                frame,
                "title memory by address: a read at or past the directory's end (VICTORY_FAULT_FAR): address {:#x} (page {page:#x}), by a program with tag byte {tag:02x}: {}",
                u64::from(page) << 16,
                f.named(tag)
            );
        }
    });
}

/// (`memory.rs` report, every ten seconds, with the switch on) The reads past the directory's end since the last line,
/// the most frequent first.
pub(crate) fn far_report() {
    if !victory_shader::emit::fault_far() {
        return;
    }
    far(|f| {
        let mut seen: Vec<_> = f.seen.drain().collect();
        seen.sort_unstable_by(|a, b| b.1.cmp(&a.1));
        let most: Vec<String> = seen
            .iter()
            .take(6)
            .map(|((page, tag), n)| format!("{:#x} x{n} by tag byte {tag:02x} ({})", u64::from(*page) << 16, f.named(*tag)))
            .collect();
        tracing::info!(
            "title memory by address, reads at or past the directory's end (VICTORY_FAULT_FAR): {} pairs of page and tag byte since the last line, {} notes since the start, {} programs read by address; most: {}",
            seen.len(),
            f.all,
            f.programs.len(),
            most.join("; ")
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slot noted is found by any copy that holds one of its 8 bytes' qword, and by none that does not.
    #[test]
    fn a_copy_out_of_a_noted_slot_is_found() {
        // (The switch is read from the environment; with it off nothing is noted or found.)
        if !slot_copies_late() {
            assert!(!is_size_slot(0x1000, 8));
            return;
        }
        note_size_slot(0x5_0000_1008);
        assert!(is_size_slot(0x5_0000_1008, 8));
        assert!(is_size_slot(0x5_0000_1000, 16));
        assert!(!is_size_slot(0x5_0000_1010, 8));
        assert!(!is_size_slot(0x5_0000_1008, 0));
    }
}
