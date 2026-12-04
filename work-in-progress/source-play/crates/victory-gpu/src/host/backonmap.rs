//! (Engineer R2, `fault-sites\refresh-work.md` "R2"; the design is engineer C2's, `copy-back-investigation.md` §5
//! option 8 and §10) "Copy back on map": `VICTORY_BACK_ON_MAP=1|verify` (every build, default off; in diagnostics
//! builds `1` is live in a `VICTORY_AB` list).
//!
//! Today what shaders write into copies in the card's memory comes back into title memory: hash passes after the
//! sends, compare passes after the lists, fetches of the pieces that changed, their merge into title memory by the
//! relay; and the next refreshes find those landings written and send them up again. For the write-combined GPU
//! views (skinning, cloth and simulation, screen probes, ray-tracing buffers) that is 21-32 MiB a frame taken and sent,
//! 62-65 % of it unchanged (refresh-work.md §2-§3), plus the landings themselves. C2 showed (§8) that the title's own
//! code touches that memory only inside its lock windows (the inner lock 0x145121690, hooked by victory-hle's
//! `lockhook`), and the big classes never: no title read or write in ~370,000 sampled landed pages, both profiles,
//! both saves. So with `1`, for a CANDIDATE copy:
//!
//! - a declared shader write stays on the card, as `VICTORY_WC_NO_BACK` leaves it: no flight, snapshot, hash, compare,
//!   fetch or merge, and no card-unknown marks; the 64 KiB pieces it covers are noted "card ahead";
//! - when the title's inner lock returns a window (any mode) over a candidate, the copy's card-ahead pieces are landed
//!   there and then, before the title has its pointer (a card copy into memory of ours, waited for, merged as the
//!   relay merges: a byte the card changed against the CPU side goes into title memory and the CPU side, the title's
//!   other bytes stay), and the copy goes back to today's copy-back for good;
//! - a refresh about to take title memory over card-ahead pieces (the title, or someone, wrote a page the card wrote
//!   too) lands those pieces first in the same way, so what goes up is the card's bytes with the title's changes in.
//!
//! A candidate is a copy in the card's memory of a title buffer (not a window, not in place, not mapped), 256 KiB or
//! more (the readback rings keep today's copy-back), of write-combined title memory outside the write-combined arena
//! (the arena's GPU-written buffers are engineer P's: demand windows, in place), not the graphics buffer
//! (`VICTORY_GRAPHICS_NO_BACK` has it). The GPU views' pages are shown at the title's CPU views too: every such other
//! view must be write-combined as well (a CPU read of results there is uncached on the console too: titles read
//! results from cacheable memory), and no other title buffer and no placed texture's copy may lie over the copy or
//! over any other view of its pages (each would see what shaders wrote only through title memory). Windows and
//! mapping changes over the other views count as over the copy. A candidate is looked at again when title buffers,
//! placed textures or mappings changed since (at most once a frame, while shaders write it); one that stops being a
//! candidate has its card-ahead pieces landed first.
//!
//! With `verify`: today's copy-back as before, and the bookkeeping of `1` beside it (the same candidates, the same
//! card-ahead pieces; a window over a candidate hands it back as `1` would). At a window over card-ahead pieces the
//! card's bytes are fetched and compared with title memory (what the title sees today against what `1` lands then):
//! words that differ are counted.
//!
//! Line every 5 s: `copy back on map (VICTORY_BACK_ON_MAP ...)`.

use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use windows::Win32::Foundation::CloseHandle;

use super::*;
use crate::shadow::Shadow;

/// The unit of "card ahead".
pub(crate) const PIECE: usize = 64 << 10;

/// Why a copy is not a candidate ([`Shadow::bom_refusal`]).
pub(crate) const R_NOT_CARD: usize = 0;
pub(crate) const R_PLACE: usize = 1;
pub(crate) const R_GRAPHICS: usize = 2;
pub(crate) const R_NOT_WC: usize = 3;
pub(crate) const R_ARENA: usize = 4;
pub(crate) const R_TWICE: usize = 5;
pub(crate) const R_OTHER: usize = 6;
pub(crate) const R_TEXTURE: usize = 7;
/// Under [`SMALLEST`]: the title's readback rings (8-128 KiB, read in its lock windows every frame) keep today's
/// copy-back as C2's design has it, with no landing at their first window.
pub(crate) const R_SMALL: usize = 8;
/// The title changed a mapping over it (`crate::watch::title_memory_remapping_in`).
const R_REMAP: usize = 9;
const REASONS: usize = 10;
const REASON_NAMES: [&str; REASONS] = [
    "not in the card's memory",
    "a window, in place or mapped",
    "the graphics buffer",
    "not write-combined",
    "in the wc arena",
    "a page shown in very many views, or another view not write-combined",
    "another title buffer over it",
    "a placed texture's copy over it",
    "under 256 KiB",
    "its memory remapped",
];
/// The smallest candidate.
pub(crate) const SMALLEST: u64 = 256 << 10;

/// 0 off, 1 on, 2 verify, as set.
fn configured() -> u8 {
    static SET: OnceLock<u8> = OnceLock::new();
    *SET.get_or_init(|| {
        let v = match std::env::var("VICTORY_BACK_ON_MAP").as_deref().map(str::trim) {
            Ok("1") => 1,
            Ok("verify") => 2,
            _ => 0,
        };
        if v != 0 {
            tracing::info!(
                mode = v,
                "copy back on map (VICTORY_BACK_ON_MAP, engineer R2): shader writes of candidate copies (write-combined title buffers in the card's memory, outside the wc arena, nothing else over them) {}; landed when the title's inner lock opens a window over them, or a refresh takes title memory over them",
                if v == 1 { "stay on the card" } else { "come back as before (verify: the bookkeeping beside it)" }
            );
        }
        v
    })
}

/// Whether the mode is set at all (the inner lock's hook is wanted: `crate::lockmeter::windows_wanted`).
pub(crate) fn on() -> bool {
    configured() != 0
}

/// 0 off (or an off phase of an A/B), 1 on, 2 verify.
pub(crate) fn mode() -> u8 {
    let set = configured();
    #[cfg(feature = "diagnostics")]
    if set == 1 && crate::ab::pick("VICTORY_BACK_ON_MAP") == Some(false) {
        return 0;
    }
    set
}

/// A candidate: its span (title addresses), the other views of its pages, the copy.
struct Candidate {
    span: (usize, usize),
    others: Vec<(usize, usize)>,
    copy: Weak<Shadow>,
}

impl Candidate {
    fn meets(&self, a: usize, b: usize) -> bool {
        (self.span.0 < b && a < self.span.1) || self.others.iter().any(|&(x, y)| x < b && a < y)
    }
}

static CANDIDATES: Mutex<Vec<Candidate>> = Mutex::new(Vec::new());

/// The change counts a candidate's look depends on: title buffers, placed textures, mappings.
fn stamp() -> u64 {
    crate::shadow::buffers_generation().wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ crate::resource::placed_generation().wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ crate::watch::changes().wrapping_mul(0x1656_67B1_9E37_79F9)
}

// Counters since the last line.
const N_KEPT: usize = 0; // bytes of declared shader writes kept on the card (1) / that would be (verify)
const N_DECLARES: usize = 1;
const N_NEW: usize = 2; // new candidates
const N_NEW_BYTES: usize = 3;
const N_WINDOWS: usize = 4; // lock windows seen
const N_WIN_OVER: usize = 5; // of them over a candidate
const N_WIN_AHEAD: usize = 6; // of those, with card-ahead pieces
const N_WIN_BYTES: usize = 7; // card-ahead bytes landed (or compared) at windows
const N_TAKES: usize = 8; // refresh takes over card-ahead pieces (1)
const N_TAKE_BYTES: usize = 9; // card-ahead bytes landed first
const N_GIVEN_UP: usize = 10; // candidates that stopped being ones
const N_GIVEN_BYTES: usize = 11;
const N_LAND_NS: usize = 12; // time in landings of ours (all three)
const N_PUT: usize = 13; // bytes put into title memory by them
const N_FAILED: usize = 14;
const N_V_WORDS: usize = 15; // verify: words compared at windows
const N_V_DIFFER: usize = 16; // verify: of them different (title memory against the card)
const N_CLEARED: usize = 17; // off phase: card-ahead bytes declared again (today's path lands them)
const N_LOOKS: usize = 18; // candidates looked at again
const N_LOOK_NS: usize = 19;
const NN: usize = 20;
static N: [AtomicU64; NN] = [const { AtomicU64::new(0) }; NN];
/// Refusals since the start, by reason: copies and bytes.
static REFUSED: [[AtomicU64; 2]; REASONS] = [const { [const { AtomicU64::new(0) }; 2] }; REASONS];
/// Candidates since the start, and their bytes; given up since the start.
static TOTAL: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// The first windows over candidates and the first takes, as said.
static SAID: AtomicU64 = AtomicU64::new(0);

/// The copy's card-ahead pieces that meet `[from, to)` (offsets), as joined runs of pieces (offsets, cut to the copy);
/// with `clear`, those pieces are no longer card ahead.
fn pieces(copy: &Shadow, from: usize, to: usize, clear: bool) -> Vec<(usize, usize)> {
    let len = copy.span().1 as usize;
    let to = to.min(len);
    if from >= to {
        return Vec::new();
    }
    let bits = copy.bom_ahead();
    let (first, last) = (from / PIECE, (to - 1) / PIECE);
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut piece = first;
    while piece <= last {
        let word = piece / 64;
        let until = ((word + 1) * 64).min(last + 1);
        let mask = (u64::MAX >> (64 - (until - piece))) << (piece % 64);
        let Some(w) = bits.get(word) else {
            break;
        };
        let set = if clear { w.fetch_and(!mask, Relaxed) } else { w.load(Relaxed) } & mask;
        let mut m = set;
        while m != 0 {
            let p = word * 64 + m.trailing_zeros() as usize;
            m &= m - 1;
            let (a, b) = (p * PIECE, ((p + 1) * PIECE).min(len));
            match out.last_mut() {
                Some(last) if last.1 == a => last.1 = b,
                _ => out.push((a, b)),
            }
        }
        piece = until;
    }
    out
}

/// Marks `[from, to)` (offsets) card ahead.
fn mark(copy: &Shadow, from: usize, to: usize) {
    let bits = copy.bom_ahead();
    if from >= to {
        return;
    }
    let (first, last) = (from / PIECE, (to - 1) / PIECE);
    let mut piece = first;
    while piece <= last {
        let word = piece / 64;
        let until = ((word + 1) * 64).min(last + 1);
        let mask = (u64::MAX >> (64 - (until - piece))) << (piece % 64);
        if let Some(w) = bits.get(word)
            && w.load(Relaxed) & mask != mask
        {
            w.fetch_or(mask, Relaxed);
        }
        piece = until;
    }
}

/// Looks at `copy` (not looked at yet): a candidate or not.
fn decide(copy: &Arc<Shadow>) {
    let state = copy.bom_state();
    copy.bom_stamp().store(stamp(), Relaxed);
    match copy.bom_refusal() {
        Ok(others) => {
            if state.compare_exchange(0, 1, Relaxed, Relaxed).is_ok() {
                let (start, len) = copy.span();
                let other_bytes: usize = others.iter().map(|&(a, b)| b - a).sum();
                if SAID.fetch_add(1, Relaxed) < 16 {
                    tracing::info!(
                        start = format_args!("{start:#x}"),
                        len = format_args!("{len:#x}"),
                        other_views = others.len(),
                        other_bytes,
                        first_other = format_args!("{:#x}", others.first().map_or(0, |o| o.0)),
                        "copy back on map: a candidate"
                    );
                }
                CANDIDATES.lock().unwrap_or_else(|e| e.into_inner()).push(Candidate {
                    span: (start as usize, (start + len) as usize),
                    others,
                    copy: Arc::downgrade(copy),
                });
                N[N_NEW].fetch_add(1, Relaxed);
                N[N_NEW_BYTES].fetch_add(len, Relaxed);
                TOTAL[0].fetch_add(1, Relaxed);
                TOTAL[1].fetch_add(len, Relaxed);
            }
        }
        Err(why) => {
            if state.compare_exchange(0, 2, Relaxed, Relaxed).is_ok() {
                REFUSED[why][0].fetch_add(1, Relaxed);
                REFUSED[why][1].fetch_add(copy.span().1, Relaxed);
            }
        }
    }
    copy.bom_checked().store(crate::frame::current(), Relaxed);
}

/// (`Shadow::gpu_writes`, first) Shaders of a list may write `[at, at + len)` of `copy` (title addresses, cut to the
/// copy). True: the write stays on the card (`1`, a candidate) and the caller does nothing more for it.
pub(crate) fn keep_on_card(copy: &Arc<Shadow>, at: usize, len: usize) -> bool {
    if configured() == 0 || len == 0 {
        return false;
    }
    let state = copy.bom_state();
    match state.load(Relaxed) {
        2 => return false,
        0 => decide(copy),
        _ => {
            // At most once a frame, when title buffers, placed textures or mappings changed: still one?
            let now = crate::frame::current();
            let st = stamp();
            if copy.bom_checked().load(Relaxed) != now && copy.bom_stamp().load(Relaxed) != st {
                copy.bom_checked().store(now, Relaxed);
                copy.bom_stamp().store(st, Relaxed);
                let began = std::time::Instant::now();
                let looked = copy.bom_refusal();
                N[N_LOOKS].fetch_add(1, Relaxed);
                N[N_LOOK_NS].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
                match looked {
                    Err(why) => {
                        give_up(copy, why);
                        return false;
                    }
                    Ok(others) => {
                        let mut all = CANDIDATES.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(c) = all.iter_mut().find(|c| std::ptr::eq(c.copy.as_ptr(), Arc::as_ptr(copy))) {
                            c.others = others;
                        }
                    }
                }
            }
        }
    }
    if state.load(Relaxed) != 1 {
        return false;
    }
    let start = copy.span().0 as usize;
    let (from, to) = (at - start, at - start + len);
    match mode() {
        0 => {
            // An off phase of an A/B: today's path lands this write; its pieces will be current.
            let n: usize = pieces(copy, from, to, true).iter().map(|&(a, b)| b - a).sum();
            N[N_CLEARED].fetch_add(n as u64, Relaxed);
            false
        }
        m => {
            mark(copy, from, to);
            N[N_KEPT].fetch_add(len as u64, Relaxed);
            N[N_DECLARES].fetch_add(1, Relaxed);
            m == 1
        }
    }
}

/// A candidate stops being one (`why`): its card-ahead pieces are landed, and it goes back to today's copy-back.
fn give_up(copy: &Arc<Shadow>, why: usize) {
    if copy.bom_state().compare_exchange(1, 2, Relaxed, Relaxed).is_err() {
        return;
    }
    let ahead = pieces(copy, 0, usize::MAX, true);
    let bytes: usize = ahead.iter().map(|&(a, b)| b - a).sum();
    N[N_GIVEN_UP].fetch_add(1, Relaxed);
    N[N_GIVEN_BYTES].fetch_add(bytes as u64, Relaxed);
    TOTAL[2].fetch_add(1, Relaxed);
    if SAID.fetch_add(1, Relaxed) < 16 {
        let (start, len) = copy.span();
        tracing::info!(start = format_args!("{start:#x}"), len = format_args!("{len:#x}"), why = REASON_NAMES[why], ahead = bytes, "copy back on map: a candidate is one no more; its card-ahead pieces landed, today's copy-back from now on");
    }
    if configured() == 1 && !ahead.is_empty() {
        land(copy, &ahead);
    }
}

/// (`crate::watch::title_memory_remapping_in`, before the mapping lock) The title is about to change mappings over
/// `ranges` (start, end): candidates there land what the card wrote first, through the view that still shows it (the
/// physical pages keep the bytes, as on the console, wherever they are shown next), and go back to today's copy-back.
pub(crate) fn remapping(ranges: &[(usize, usize)]) {
    if configured() == 0 {
        return;
    }
    let under: Vec<Arc<Shadow>> = {
        let all = CANDIDATES.lock().unwrap_or_else(|e| e.into_inner());
        all.iter()
            .filter(|c| ranges.iter().any(|&(x, y)| c.meets(x, y)))
            .filter_map(|c| c.copy.upgrade())
            .filter(|c| c.bom_state().load(Relaxed) == 1)
            .collect()
    };
    for copy in under {
        give_up(&copy, R_REMAP);
    }
}

/// (`Shadow::take` and `Shadow::copy`, of a candidate) A refresh is about to read title memory `[from, to)` (title
/// addresses) into the copy's CPU side and send it up: card-ahead pieces there are landed first (`1`).
pub(crate) fn before_take(copy: &Shadow, from: usize, to: usize) {
    if mode() != 1 {
        return;
    }
    let start = copy.span().0 as usize;
    let ahead = pieces(copy, from.saturating_sub(start), to.saturating_sub(start), true);
    if ahead.is_empty() {
        return;
    }
    let bytes: usize = ahead.iter().map(|&(a, b)| b - a).sum();
    N[N_TAKES].fetch_add(1, Relaxed);
    N[N_TAKE_BYTES].fetch_add(bytes as u64, Relaxed);
    if SAID.fetch_add(1, Relaxed) < 16 {
        tracing::info!(
            start = format_args!("{start:#x}"),
            from = format_args!("{from:#x}"),
            to = format_args!("{to:#x}"),
            bytes,
            "copy back on map: a refresh takes title memory over card-ahead pieces (written by the title too?): landed first"
        );
    }
    land(copy, &ahead);
}

/// (`crate::lockmeter::locked`, the title's inner lock returned a window `[ptr, ptr + bytes)` in `lock_mode`, on the
/// title's thread, before it has the pointer.) Candidates under it are landed (`1`) or compared (verify) and go back
/// to today's copy-back.
pub(crate) fn window_opened(ptr: usize, bytes: usize, lock_mode: u8, caller: u64) {
    let set = configured();
    if set == 0 || bytes == 0 {
        return;
    }
    N[N_WINDOWS].fetch_add(1, Relaxed);
    let end = ptr.saturating_add(bytes);
    let under: Vec<Arc<Shadow>> = {
        let mut all = CANDIDATES.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|c| c.copy.strong_count() > 0);
        all.iter().filter(|c| c.meets(ptr, end)).filter_map(|c| c.copy.upgrade()).filter(|c| c.bom_state().load(Relaxed) == 1).collect()
    };
    for copy in under {
        N[N_WIN_OVER].fetch_add(1, Relaxed);
        if copy.bom_state().compare_exchange(1, 2, Relaxed, Relaxed).is_err() {
            continue;
        }
        TOTAL[2].fetch_add(1, Relaxed);
        let ahead = pieces(&copy, 0, usize::MAX, true);
        let n: usize = ahead.iter().map(|&(a, b)| b - a).sum();
        if SAID.fetch_add(1, Relaxed) < 16 {
            let (start, len) = copy.span();
            tracing::info!(
                start = format_args!("{start:#x}"),
                len = format_args!("{len:#x}"),
                window = format_args!("{ptr:#x}+{bytes:#x}"),
                lock_mode,
                caller = format_args!("{caller:#x}"),
                ahead = n,
                "copy back on map: the title's lock opened a window over a candidate: {}",
                if set == 1 { "its card-ahead pieces landed, today's copy-back from now on" } else { "verify: compared, today's copy-back from now on" }
            );
        }
        if ahead.is_empty() {
            continue;
        }
        N[N_WIN_AHEAD].fetch_add(1, Relaxed);
        N[N_WIN_BYTES].fetch_add(n as u64, Relaxed);
        if set == 1 {
            land(&copy, &ahead);
        } else {
            compare(&copy, &ahead);
        }
    }
}

/// The card's bytes of `pieces` (offsets) of `copy`, fetched into memory of ours: waits for the card.
struct Fetched {
    _buffer: ID3D12Resource,
    data: *const u8,
}

/// At most this much a fetch.
const FETCH_MOST: usize = 32 << 20;

fn fetch(host: &Host, copy: &Shadow, pieces: &[(usize, usize)]) -> Option<Fetched> {
    let total: usize = pieces.iter().map(|&(a, b)| b - a).sum();
    let (buffer, data) = host.shared_buffer(total as u64)?;
    name(&buffer, || "copy back on map: card bytes fetched".into());
    let prelude = host.make_prelude()?;
    let (allocator, list) = &prelude;
    // SAFETY: an idle (or new) list of ours, closed; the two buffers live until the wait below has passed; the ranges
    // lie inside them. The same queue runs this copy after every list already sent, so the card side holds what
    // they wrote.
    let ok = unsafe {
        (|| -> windows::core::Result<bool> {
            allocator.Reset()?;
            list.Reset(allocator, None)?;
            let mut at = 0u64;
            for &(a, b) in pieces {
                list.CopyBufferRegion(&buffer, at, &copy.buffer, copy.card_offset(a as u64), (b - a) as u64);
                at += (b - a) as u64;
            }
            list.Close()?;
            let fence: ID3D12Fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
            let event = CreateEventW(None, false, false, None)?;
            host.queue.ExecuteCommandLists(&[Some(list.cast()?)]);
            let ok = host.queue.Signal(&fence, 1).is_ok()
                && fence.SetEventOnCompletion(1, event).is_ok()
                && WaitForSingleObject(event, 10_000).0 == 0
                && host.device.GetDeviceRemovedReason().is_ok();
            let _ = CloseHandle(event);
            Ok(ok)
        })()
    };
    match ok {
        Ok(true) => {
            let mut idle = PRELUDE_IDLE.lock().unwrap_or_else(|e| e.into_inner());
            if idle.len() < max_preludes() {
                idle.push(prelude);
            }
            Some(Fetched { _buffer: buffer, data })
        }
        _ => {
            N[N_FAILED].fetch_add(1, Relaxed);
            tracing::warn!("copy back on map: the card's bytes could not be fetched");
            None
        }
    }
}

/// Splits `pieces` into fetches of at most [`FETCH_MOST`] and calls `each` with every piece's card bytes.
fn fetched(copy: &Shadow, pieces: &[(usize, usize)], mut each: impl FnMut(usize, &[u8])) {
    let Some(host) = super::host() else {
        return;
    };
    let mut i = 0;
    while i < pieces.len() {
        let mut j = i;
        let mut total = 0;
        while j < pieces.len() && (j == i || total + pieces[j].1 - pieces[j].0 <= FETCH_MOST) {
            total += pieces[j].1 - pieces[j].0;
            j += 1;
        }
        if let Some(f) = fetch(host, copy, &pieces[i..j]) {
            let mut at = 0;
            for &(a, b) in &pieces[i..j] {
                // SAFETY: the fetch's memory, written by the card, which has run the copy.
                each(a, unsafe { std::slice::from_raw_parts(f.data.add(at), b - a) });
                at += b - a;
            }
        }
        i = j;
    }
}

/// Lands `pieces` (offsets) of `copy`: the card's bytes merged into title memory and the CPU side.
fn land(copy: &Shadow, pieces: &[(usize, usize)]) {
    let began = std::time::Instant::now();
    let mut put = 0;
    fetched(copy, pieces, |a, now| put += copy.bom_land(a, now));
    N[N_PUT].fetch_add(put as u64, Relaxed);
    N[N_LAND_NS].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
}

/// (Engineer R3, `crate::sections`) [`land`] for a member of the chosen sections' copies.
pub(crate) fn land_runs(copy: &Shadow, pieces: &[(usize, usize)]) {
    land(copy, pieces);
}

/// (Engineer R3, `crate::sections` verify) `pieces` (offsets) of `copy`: the card's bytes against title memory, word by
/// word: (words, words different).
pub(crate) fn compare_runs(copy: &Shadow, pieces: &[(usize, usize)]) -> (u64, u64) {
    let start = copy.span().0 as usize;
    let mut title = Vec::new();
    let (mut words, mut differ) = (0u64, 0u64);
    fetched(copy, pieces, |a, now| {
        title.resize(now.len(), 0);
        crate::host::copy_mapped(title.as_mut_ptr(), (start + a) as *const u8, now.len(), false);
        words += (now.len() / 4) as u64;
        differ += now.chunks_exact(4).zip(title.chunks_exact(4)).filter(|(x, y)| x != y).count() as u64;
    });
    (words, differ)
}

/// (Verify) `pieces` of `copy`: the card's bytes against title memory, word by word.
fn compare(copy: &Shadow, pieces: &[(usize, usize)]) {
    let began = std::time::Instant::now();
    let start = copy.span().0 as usize;
    let mut title = Vec::new();
    fetched(copy, pieces, |a, now| {
        title.resize(now.len(), 0);
        crate::host::copy_mapped(title.as_mut_ptr(), (start + a) as *const u8, now.len(), false);
        let words = now.len() / 4;
        let differ = now.chunks_exact(4).zip(title.chunks_exact(4)).filter(|(x, y)| x != y).count();
        N[N_V_WORDS].fetch_add(words as u64, Relaxed);
        N[N_V_DIFFER].fetch_add(differ as u64, Relaxed);
    });
    N[N_LAND_NS].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
}

/// Every 5 s.
pub(crate) fn line(frames: f64) {
    if configured() == 0 {
        return;
    }
    let v: [u64; NN] = std::array::from_fn(|i| N[i].swap(0, Relaxed));
    let f = |x: u64| x as f64 / frames;
    let mib = |x: u64| x as f64 / frames / (1 << 20) as f64;
    let (alive, ahead, alive_bytes, with_others) = {
        let all = CANDIDATES.lock().unwrap_or_else(|e| e.into_inner());
        let with_others = all.iter().filter(|c| !c.others.is_empty() && c.copy.strong_count() > 0).count();
        let live: Vec<Arc<Shadow>> = all.iter().filter_map(|c| c.copy.upgrade()).filter(|c| c.bom_state().load(Relaxed) == 1).collect();
        let ahead: usize = live.iter().map(|c| pieces(c, 0, usize::MAX, false).iter().map(|&(a, b)| b - a).sum::<usize>()).sum();
        let bytes: u64 = live.iter().map(|c| c.span().1).sum();
        (live.len(), ahead, bytes, with_others)
    };
    let refused: Vec<String> = (0..REASONS)
        .filter(|&r| REFUSED[r][0].load(Relaxed) != 0)
        .map(|r| format!("{} {} ({} MiB)", REASON_NAMES[r], REFUSED[r][0].load(Relaxed), REFUSED[r][1].load(Relaxed) >> 20))
        .collect();
    tracing::info!(
        "copy back on map (VICTORY_BACK_ON_MAP={}, engineer R2), per frame: shader writes declared into candidates {:.2} MiB in {:.0} declarations ({}); candidates now {alive} ({} MiB, {with_others} with other views), {:.1} MiB card ahead, looked at again {:.2} ({:.3} ms), new {:.2} ({:.2} MiB), since the start {} ({} MiB), given back {}; refused since the start: {}; the title's lock windows {:.1}, over a candidate {:.2}, of them with card-ahead pieces {:.2} ({:.3} MiB); refresh takes over card-ahead pieces {:.2} ({:.3} MiB) landed first; candidates that stopped being ones {:.2} ({:.3} MiB); landings of ours {:.3} ms, {:.3} MiB put into title memory, failed fetches {}; off phase: {:.2} MiB card ahead declared again (today's path lands it); VERIFY at windows: {:.0} words compared, {:.0} DIFFERENT (title memory against the card)",
        mode(),
        mib(v[N_KEPT]),
        f(v[N_DECLARES]),
        if configured() == 1 { "kept on the card" } else { "verify: landed as before" },
        alive_bytes >> 20,
        ahead as f64 / (1 << 20) as f64,
        f(v[N_LOOKS]),
        f(v[N_LOOK_NS]) / 1e6,
        f(v[N_NEW]),
        mib(v[N_NEW_BYTES]),
        TOTAL[0].load(Relaxed),
        TOTAL[1].load(Relaxed) >> 20,
        TOTAL[2].load(Relaxed),
        if refused.is_empty() { "none".into() } else { refused.join(", ") },
        f(v[N_WINDOWS]),
        f(v[N_WIN_OVER]),
        f(v[N_WIN_AHEAD]),
        mib(v[N_WIN_BYTES]),
        f(v[N_TAKES]),
        mib(v[N_TAKE_BYTES]),
        f(v[N_GIVEN_UP]),
        mib(v[N_GIVEN_BYTES]),
        f(v[N_LAND_NS]) / 1e6,
        mib(v[N_PUT]),
        v[N_FAILED],
        mib(v[N_CLEARED]),
        v[N_V_WORDS] as f64,
        v[N_V_DIFFER] as f64,
    );
}
