//! (Round 20) `VICTORY_CARD_CHECK=1` (diagnostics builds): what is ON THE CARD, read back, against the copy's CPU
//! side and the title's bytes.
//!
//! The told check (`VICTORY_TOLD_CHECK`) compares title memory with a copy's CPU side, and only over ranges draws
//! bind as buffers. Neither the card's own bytes nor memory a shader reaches by address are in it. This check reads
//! the card side of copies in the card's memory (the graphics buffer's) back, at each submission, right after the
//! sends of the submission are on the queue and before its lists (so what is read is what its draws start from):
//!
//! - **bound**: up to `VICTORY_CARD_CHECK_KB` KiB a submission (default 256) of the ranges the submission refreshed in
//!   copies in the card's memory, exempt D and E first, 64 KiB of a range at most at a rotating offset;
//! - **rolled**: `VICTORY_CARD_CHECK_ROLL_KB` KiB a submission (default 512) of exempt D and E (while
//!   `VICTORY_LEDGER_WIDE=1` is on), in a rolling walk, bound or not.
//!
//! Each piece's title bytes and CPU side are taken when its readback is recorded. When the card has run it (its own
//! fence, looked at the next submissions; nothing waits), each word is judged: `card`, `cpu` (the CPU side),
//! `title`:
//! - **K1** card != cpu, cpu == title: the card holds something else than the layer sent and the copy is current. A
//!   shader wrote it after the last send (H1: a GPU writer in that memory; under NO_BACK nothing brings it back), or a
//!   send was lost or mis-ranged (H3). Where the title rewrote the bytes since, it is the stale value a draw reads.
//! - **K2** card != cpu, cpu != title, card != title: both.
//! - **K3** card == cpu, cpu != title: the copy has not taken the title's bytes. With nothing told left to take in the
//!   piece (its view clean, exempt memory) that is an untold or late write (H2); otherwise told and not taken yet.
//! - **K4** card != cpu, card == title.
//!
//! Every piece is kept with its place (pool, exempt D/E/slabs, D/E hole, elsewhere), its ring entry and allocation
//! (`VICTORY_LEDGER_ALLOC_SITES=1`), its 64 KiB block's last tell and last send (path and drain), whether a declared
//! GPU write starts at or covers it in the last 4 frames (the census), and whether its view had anything left to take.
//! Line every 5 s: `card check (VICTORY_CARD_CHECK=1, round 20) ...`; the first 24 pieces with K1, K2 or K3-clean in
//! exempt memory logged in full as they land (`card check, a piece ...`).

use std::collections::BTreeMap;
use std::sync::Arc;

use super::*;
use crate::shadow::Shadow;

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_CARD_CHECK").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::info!(
                bound_kib_a_submission = bound_bytes() >> 10,
                rolled_kib_a_submission = roll_bytes() >> 10,
                "card check (VICTORY_CARD_CHECK=1, round 20): on; at each submission, after its sends and before its lists, \
                 bound ranges of copies in the card's memory (exempt D and E first) and a rolling slice of exempt D and E \
                 read back from the card and judged word by word against the CPU side and the title's bytes (K1 card != CPU \
                 side == title: a GPU write or a lost send; K3 card == CPU side != title: not taken); the line \"card check\" \
                 every 5 s"
            );
        }
        on
    })
}

fn kib(name: &str, default: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(default).min(16 << 10) << 10
}

fn bound_bytes() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| kib("VICTORY_CARD_CHECK_KB", 256))
}

fn roll_bytes() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| kib("VICTORY_CARD_CHECK_ROLL_KB", 512))
}

const PIECE: usize = 64 << 10;
const SLOTS: usize = 6;
const SHOWN_FULL: usize = 24;
const K: usize = 4;
const KNAMES: [&str; K] = ["K1 card != CPU side == title", "K2 all three differ", "K3 card == CPU side != title", "K4 card == title != CPU side"];

struct Piece {
    shadow: Arc<Shadow>,
    /// Title address and bytes.
    at: usize,
    len: usize,
    rolled: bool,
    title: Vec<u8>,
    held: Vec<u8>,
    mapped: bool,
    /// Exempt D/E: whether its view had nothing told left to take.
    clean: Option<bool>,
    /// Whether some of it was still in the copy's dirty list (not gone up yet).
    dirty: bool,
    /// Where it lies in the readback buffer.
    out: usize,
    /// (Round 20b) Per 64-byte line from the piece's first, at recording: the copy's card-unknown mark (the GPU
    /// write's drain, 0 none) and the line's last fresh tell (`crate::ledger::fresh_at`, `u32::MAX` not kept).
    marks: Vec<u32>,
    fresh: Vec<u32>,
}

struct Slot {
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    buffer: ID3D12Resource,
    data: usize,
    size: usize,
    /// The fence value it waits for (0: free).
    value: u64,
    pieces: Vec<Piece>,
    drain: u64,
}

#[derive(Default)]
struct Stats {
    checks: u64,
    pieces: [u64; 2],
    bytes: [u64; 2],
    skipped: u64,
    /// Words by place and class.
    words: BTreeMap<&'static str, [u64; K]>,
    /// Pieces by place and class (a piece counts in each class it has a word of).
    pieces_by: BTreeMap<&'static str, [u64; K]>,
    /// Of exempt pieces with K1: a declared GPU write near, its block told since the last send, neither.
    k1_gpu: u64,
    k1_told_since: u64,
    k1_bound: u64,
    k3_clean: u64,
    k3_pending: u64,
    /// (Round 20b) K1 words of exempt pieces by the card-unknown marks at recording: [GPU output, expected (marked,
    /// no fresh tell since the GPU write); told after the GPU write, its take still to come (view not clean); told
    /// after the GPU write and taken with no forced send, the tell holding the line whole: THE BUG; the same, the
    /// tell holding the line in part (a GPU output beside fresh bytes in one 64-byte line); unmarked (no GPU write
    /// declared since the card last got the title's bytes: an undeclared writer or a lost send)], and pieces.
    k1_by: [u64; 5],
    k1_by_pieces: [u64; 5],
    samples: Vec<String>,
    ns: u64,
}

struct State {
    fence: ID3D12Fence,
    value: u64,
    slots: Vec<Slot>,
    roll_at: usize,
    turn: usize,
    stats: Stats,
    since: std::time::Instant,
    frame: u64,
    shown: usize,
    broken: bool,
}

// SAFETY: D3D12 objects are free-threaded; the mappings are ours, used under the lock.
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// (`Host::submit`, right after `card_before` put the submission's sends on the queue) Reads back this submission's
/// pieces, and judges those of earlier submissions the card has run.
pub(super) fn submitted(host: &Host, runs: &[&HostList]) {
    // (Census) The title's buffer copies of this submission into exempt memory: done on the card or on the CPU,
    // the card's bytes there are the copy's.
    if crate::ledger::gpu_census_on() {
        for list in runs {
            for step in &list.deferred().copies {
                if let Step::Copy(dst, _, len) = step {
                    crate::ledger::gpu_census(*dst, *len, crate::ledger::GPU_COPY);
                }
            }
        }
    }
    if !on() {
        return;
    }
    let began = std::time::Instant::now();
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        // SAFETY: plain object creation.
        let Ok(fence) = (unsafe { host.device.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE) }) else {
            tracing::warn!("card check: no fence: off");
            return;
        };
        *guard = Some(State {
            fence,
            value: 0,
            slots: Vec::new(),
            roll_at: 0,
            turn: 0,
            stats: Stats::default(),
            since: std::time::Instant::now(),
            frame: crate::frame::current(),
            shown: 0,
            broken: false,
        });
    }
    let Some(st) = guard.as_mut() else { return };
    if st.broken {
        return;
    }
    judge_landed(st);
    let Some(i) = free_slot(host, st) else {
        st.stats.skipped += 1;
        line(st);
        return;
    };
    let pieces = gather(st, runs);
    if pieces.is_empty() {
        line(st);
        return;
    }
    let slot = &mut st.slots[i];
    let mut pieces = pieces;
    let mut out = 0;
    for p in &mut pieces {
        p.out = out;
        out += p.len.next_multiple_of(256);
    }
    if out > slot.size {
        pieces.retain(|p| p.out + p.len <= slot.size);
    }
    // SAFETY: our own allocator and list, whose last run has finished (the slot is free); live buffers, the ranges
    // in them (`gather` cut each piece to its copy).
    let recorded = unsafe {
        (|| -> windows::core::Result<()> {
            slot.allocator.Reset()?;
            slot.list.Reset(&slot.allocator, None)?;
            for p in &pieces {
                let offset = p.at - p.shadow.span().0 as usize;
                slot.list.CopyBufferRegion(&slot.buffer, p.out as u64, &p.shadow.buffer, p.shadow.card_offset(offset as u64), p.len as u64);
            }
            slot.list.Close()?;
            host.queue.ExecuteCommandLists(&[Some(slot.list.cast()?)]);
            st.value += 1;
            host.queue.Signal(&st.fence, st.value)
        })()
    };
    if let Err(e) = recorded {
        tracing::warn!(error = %e, "card check: a readback could not be recorded or sent: off from here");
        st.broken = true;
        return;
    }
    let slot = &mut st.slots[i];
    slot.value = st.value;
    slot.drain = crate::ledger::drain_no();
    for p in &pieces {
        st.stats.pieces[usize::from(p.rolled)] += 1;
        st.stats.bytes[usize::from(p.rolled)] += p.len as u64;
    }
    slot.pieces = pieces;
    st.stats.checks += 1;
    st.stats.ns += began.elapsed().as_nanos() as u64;
    line(st);
}

/// A free slot, made if there are fewer than [`SLOTS`].
fn free_slot(host: &Host, st: &mut State) -> Option<usize> {
    if let Some(i) = st.slots.iter().position(|s| s.value == 0) {
        return Some(i);
    }
    if st.slots.len() >= SLOTS {
        return None;
    }
    let size = (bound_bytes() + roll_bytes() + 2 * PIECE).next_power_of_two().max(1 << 20);
    let (buffer, data) = host.shared_buffer(size as u64)?;
    name(&buffer, || "card check: bytes read back from the card".into());
    // SAFETY: plain object creation.
    let (allocator, list) = unsafe {
        let allocator: ID3D12CommandAllocator = host.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).ok()?;
        let list: ID3D12GraphicsCommandList = host.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).ok()?;
        list.Close().ok()?;
        (allocator, list)
    };
    st.slots.push(Slot { allocator, list, buffer, data: data as usize, size, value: 0, pieces: Vec::new(), drain: 0 });
    Some(st.slots.len() - 1)
}

/// This submission's pieces: bound ranges (exempt D and E first), then the rolling slice of exempt D and E.
fn gather(st: &mut State, runs: &[&HostList]) -> Vec<Piece> {
    let mut bound: Vec<(Arc<Shadow>, usize, usize)> = Vec::new();
    for list in runs {
        for step in &list.deferred().copies {
            if let Step::Refresh(shadow, address, len) = step
                && shadow.carded()
                && *len != 0
            {
                bound.push((shadow.clone(), *address, *len));
            }
        }
    }
    let exempt = crate::ledger::wide_exempt_now();
    let in_exempt = |a: usize, b: usize| exempt.iter().any(|&(x, y)| x < b && a < y);
    // Exempt first, the rest after; a rotating start in each.
    let (mut first, mut rest): (Vec<_>, Vec<_>) = bound.into_iter().partition(|(_, a, n)| in_exempt(*a, *a + *n));
    let turn = st.turn;
    st.turn = st.turn.wrapping_add(1);
    if !first.is_empty() {
        let k = turn % first.len();
        first.rotate_left(k);
    }
    if !rest.is_empty() {
        let k = turn % rest.len();
        rest.rotate_left(k);
    }
    let mut pieces: Vec<Piece> = Vec::new();
    let mut left = bound_bytes();
    let mut dirty_of: Vec<(u64, Vec<(usize, usize)>)> = Vec::new();
    for (shadow, address, len) in first.into_iter().chain(rest) {
        if left < 256 {
            break;
        }
        let (start, end) = (shadow.span().0 as usize, (shadow.span().0 + shadow.span().1) as usize);
        let (a, b) = (address.max(start), (address + len).min(end));
        if a >= b {
            continue;
        }
        // At most a piece of it, at a rotating offset; exempt bytes first.
        let (a, b) = exempt.iter().find(|&&(x, y)| x < b && a < y).map_or((a, b), |&(x, y)| (a.max(x), b.min(y)));
        let n = (b - a).min(PIECE).min(left);
        let room = b - a - n;
        let at = (a + if room == 0 { 0 } else { (turn.wrapping_mul(PIECE)) % room }) & !3;
        let n = n.min(b - at) & !3;
        if n == 0 {
            continue;
        }
        left -= n;
        // (C2) Not inside an active GPU-owned (demand) window: reading it would hand it back.
        if super::demand::owns(at, n) {
            continue;
        }
        pieces.push(piece(&shadow, at, n, false, &mut dirty_of));
    }
    // The rolling slice.
    if !exempt.is_empty() && roll_bytes() != 0 {
        let copies = crate::shadow::carded_copies();
        let covering = |a: usize, b: usize| {
            copies
                .iter()
                .filter(|s| s.span().0 as usize <= a && b <= (s.span().0 + s.span().1) as usize)
                .max_by_key(|s| s.span().1)
                .cloned()
        };
        let mut left = roll_bytes();
        let mut guard = 0;
        while left >= 256 && guard < 4096 {
            guard += 1;
            // The next exempt byte from the cursor (or the first, past the end).
            let at = st.roll_at;
            let next = exempt.iter().find(|&&(_, y)| y > at).map(|&(x, y)| (x.max(at), y)).unwrap_or(exempt[0]);
            let (a, y) = next;
            let n = (y - a).min(PIECE).min(left) & !3;
            if n == 0 {
                st.roll_at = y;
                continue;
            }
            st.roll_at = a + n;
            left -= n;
            if let Some(shadow) = covering(a, a + n)
                && !super::demand::owns(a, n)
            {
                pieces.push(piece(&shadow, a, n, true, &mut dirty_of));
            }
        }
    }
    pieces
}

fn piece(shadow: &Arc<Shadow>, at: usize, len: usize, rolled: bool, dirty_of: &mut Vec<(u64, Vec<(usize, usize)>)>) -> Piece {
    let start = shadow.span().0 as usize;
    let offset = at - start;
    let mut title = vec![0u8; len];
    let mapped = read_into(at as *const u8, &mut title);
    let held = shadow.card_held(offset, len);
    let clean = shadow.wide_clean(at, at + len);
    if !dirty_of.iter().any(|(id, _)| *id == shadow.id()) {
        dirty_of.push((shadow.id(), shadow.card_dirty_now()));
    }
    let dirty = dirty_of.iter().find(|(id, _)| *id == shadow.id()).is_some_and(|(_, d)| d.iter().any(|&(a, b)| a < offset + len && offset < b));
    let line = crate::ledger::LINE;
    let (l0, l1) = (offset / line, (offset + len.max(1) - 1) / line);
    let marks = (l0..=l1).map(|k| shadow.card_unknown_at(k * line).unwrap_or(0)).collect();
    let fresh = (l0..=l1).map(|k| crate::ledger::fresh_at(start + k * line).unwrap_or(u32::MAX)).collect();
    Piece { shadow: shadow.clone(), at, len, rolled, title, held, mapped, clean, dirty, out: 0, marks, fresh }
}

/// Judges every slot the card has run.
fn judge_landed(st: &mut State) {
    // SAFETY: our fence.
    let done = unsafe { st.fence.GetCompletedValue() };
    if done == u64::MAX {
        tracing::warn!("card check: the device is lost: off");
        st.broken = true;
        return;
    }
    for i in 0..st.slots.len() {
        let slot = &mut st.slots[i];
        if slot.value == 0 || slot.value > done {
            continue;
        }
        slot.value = 0;
        let pieces = std::mem::take(&mut slot.pieces);
        let (data, drain) = (slot.data, slot.drain);
        for p in &pieces {
            // SAFETY: the readback buffer's mapping; the card's copy into it has run (its fence passed).
            let card = unsafe { std::slice::from_raw_parts((data + p.out) as *const u8, p.len) };
            judge(st, p, card, drain);
        }
    }
}

fn judge(st: &mut State, p: &Piece, card: &[u8], drain: u64) {
    let n = p.len.min(p.held.len()).min(p.title.len()) & !3;
    let mut counts = [0u64; K];
    let mut k1_classes = [0u64; 5];
    let mut first: [Option<(usize, u32, u32, u32)>; K] = [None; K];
    let (mut low, mut high) = (usize::MAX, 0usize);
    for o in (0..n).step_by(4) {
        let w = |b: &[u8]| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let (c, h, t) = (w(card), w(&p.held), w(&p.title));
        let k = if c != h && h == t {
            0
        } else if c != h && c != t {
            1
        } else if c == h && h != t {
            2
        } else if c != h {
            3
        } else {
            continue;
        };
        counts[k] += 1;
        first[k].get_or_insert((o, c, h, t));
        if k == 0 && crate::ledger::wide_place_of(p.at).starts_with("exempt") {
            let line = crate::ledger::LINE;
            let off = p.at - p.shadow.span().0 as usize;
            let i = (off + o) / line - off / line;
            let (g, f) = (p.marks.get(i).copied().unwrap_or(0), p.fresh.get(i).copied().unwrap_or(u32::MAX));
            let class = if g == 0 {
                4
            } else if f != u32::MAX && f & crate::ledger::FRESH_DRAIN <= g {
                0
            } else if p.clean != Some(true) {
                1
            } else if f != u32::MAX && f & crate::ledger::FRESH_PART != 0 {
                3
            } else {
                2
            };
            k1_classes[class] += 1;
        }
        (low, high) = (low.min(o), high.max(o + 4));
    }
    let place = crate::ledger::wide_place_of(p.at);
    // (Engineer R3, `VICTORY_SECTION_CARD`) The chosen sections' members by themselves (K1 is their ahead pages).
    let place = if p.shadow.sec().load(std::sync::atomic::Ordering::Relaxed) != 0 { "section members" } else { place };
    let place: &'static str = match (place, p.rolled) {
        ("section members", _) => "section members (R3, bound)",
        ("exempt D", true) => "exempt D (rolled)",
        ("exempt E", true) => "exempt E (rolled)",
        ("exempt slabs", true) => "exempt slabs (rolled)",
        ("exempt D", false) => "exempt D (bound)",
        ("exempt E", false) => "exempt E (bound)",
        ("exempt slabs", false) => "exempt slabs (bound)",
        ("pool", _) => "pool (bound)",
        ("D/E hole", true) => "D/E hole (rolled)",
        ("D/E hole", false) => "D/E hole (bound)",
        (_, _) => "elsewhere (bound)",
    };
    let w = st.stats.words.entry(place).or_default();
    for k in 0..K {
        w[k] += counts[k];
    }
    let pc = st.stats.pieces_by.entry(place).or_default();
    for k in 0..K {
        pc[k] += u64::from(counts[k] != 0);
    }
    for c in 0..5 {
        st.stats.k1_by[c] += k1_classes[c];
        st.stats.k1_by_pieces[c] += u64::from(k1_classes[c] != 0);
    }
    if counts.iter().all(|&c| c == 0) {
        return;
    }
    let exempt = place.starts_with("exempt");
    let gpu = counts[0] + counts[1] + counts[3] != 0;
    let at_first = first.iter().flatten().map(|f| f.0).min().unwrap_or(0);
    let p_first = p.at + at_first;
    let near = crate::ledger::gpu_written_near(p_first, 4);
    let (class, history) = crate::ledger::card_tags(p_first);
    let sent = p.shadow.sent_at(p_first - p.shadow.span().0 as usize);
    if exempt && counts[0] != 0 {
        if near.is_some() {
            st.stats.k1_gpu += 1;
        }
        if !p.rolled {
            st.stats.k1_bound += 1;
        }
        // Its block told since its last send: the title wrote there after the bytes the card has went up.
        if history.contains("last told") && sent.is_some() {
            st.stats.k1_told_since += 1;
        }
    }
    if exempt && counts[2] != 0 {
        if p.clean == Some(true) {
            st.stats.k3_clean += 1;
        } else {
            st.stats.k3_pending += 1;
        }
    }
    // (Round 20b) A GPU output where expected is no sample worth showing in full.
    let worth = exempt && (counts[1] + counts[3] != 0 || k1_classes[1..].iter().any(|&n| n != 0) || (counts[2] != 0 && p.clean == Some(true)));
    let _ = gpu;
    let text = || {
        let firsts: Vec<String> = (0..K)
            .filter_map(|k| first[k].map(|(o, c, h, t)| format!("{} {} words, first +{o:#x}: card {c:#x}, CPU {h:#x}, title {t:#x}", KNAMES[k], counts[k])))
            .collect();
        format!(
            "{:#x}+{:#x} (copy {:#x}+{:#x}; {place}, {class}; differing {:#x}..{:#x}; {}; K1 by the marks (round 20b) [expected {}, to \
             come {}, THE BUG {}, a shared line {}, unmarked {}]; view {}; {}; last send {}; this check's drain {drain}, now {}; GPU write \
             declared near in 4 frames: {}; {}{}{})",
            p.at,
            p.len,
            p.shadow.span().0,
            p.at - p.shadow.span().0 as usize,
            p.at + low,
            p.at + high,
            firsts.join("; "),
            k1_classes[0],
            k1_classes[1],
            k1_classes[2],
            k1_classes[3],
            k1_classes[4],
            match p.clean {
                Some(true) => "clean (nothing told left to take)",
                Some(false) => "with told runs left to take",
                None => "not exempt D/E",
            },
            crate::ledger::wide_entry_of(p_first).unwrap_or_else(|| "in no ring entry".into()),
            sent.map_or_else(|| "none stamped".to_string(), |(d, via)| format!("at drain {d} by {via}")),
            crate::ledger::drain_no(),
            near.unwrap_or("none"),
            if p.dirty { "still in the dirty list, " } else { "" },
            if p.mapped { "" } else { "title not all mapped, " },
            history.trim_start_matches(", "),
        )
    };
    if worth && st.shown < SHOWN_FULL {
        st.shown += 1;
        tracing::warn!("card check, a piece ({}/{SHOWN_FULL}, round 20): {}", st.shown, text());
    }
    if st.stats.samples.len() < 8 && (worth || st.stats.samples.len() < 2) {
        st.stats.samples.push(text());
    }
}

fn line(st: &mut State) {
    if st.since.elapsed() < std::time::Duration::from_secs(5) {
        return;
    }
    let now = crate::frame::current();
    let frames = now.saturating_sub(st.frame).max(1) as f64;
    let s = std::mem::take(&mut st.stats);
    let words: Vec<String> = s
        .words
        .iter()
        .map(|(place, w)| {
            let pc = s.pieces_by.get(place).copied().unwrap_or_default();
            format!("{place} [{}]", (0..K).map(|k| format!("{} {} in {} pieces", &KNAMES[k][..2], w[k], pc[k])).collect::<Vec<_>>().join(", "))
        })
        .collect();
    tracing::info!(
        "card check (VICTORY_CARD_CHECK=1, round 20), last {frames:.0} frames: {} readbacks ({:.1} a frame), bound {:.1} pieces / \
         {:.0} KiB a frame, rolled {:.1} / {:.0} KiB a frame, skipped (every slot in the air) {}, {:.2} ms a frame on the \
         submitting thread; words that differ, by place: {}; exempt pieces with K1 (the card not what was sent, the copy \
         current: H1 or H3): bound {}, a declared GPU write near {}, its block told and a send stamped {}; exempt pieces \
         with K3 (not taken): nothing told left to take (H2: untold or late) {}, told and still to take {}; (round 20b) K1 words of \
         exempt pieces by the card-unknown marks: GPU output, expected {} (in {} pieces); told after the GPU write, its take still \
         to come {} ({}); told after the GPU write and taken with no forced send (THE BUG, 0 is the goal) {} ({}); the same on a \
         line a tell held in part (a GPU output beside fresh bytes) {} ({}); unmarked (no GPU write declared since: an undeclared \
         writer or a lost send) {} ({}); samples: {}",
        s.checks,
        s.checks as f64 / frames,
        s.pieces[0] as f64 / frames,
        s.bytes[0] as f64 / 1024.0 / frames,
        s.pieces[1] as f64 / frames,
        s.bytes[1] as f64 / 1024.0 / frames,
        s.skipped,
        s.ns as f64 / 1e6 / frames,
        if words.is_empty() { "none".to_string() } else { words.join("; ") },
        s.k1_bound,
        s.k1_gpu,
        s.k1_told_since,
        s.k3_clean,
        s.k3_pending,
        s.k1_by[0],
        s.k1_by_pieces[0],
        s.k1_by[1],
        s.k1_by_pieces[1],
        s.k1_by[2],
        s.k1_by_pieces[2],
        s.k1_by[3],
        s.k1_by_pieces[3],
        s.k1_by[4],
        s.k1_by_pieces[4],
        if s.samples.is_empty() { "none".to_string() } else { s.samples.join(" | ") },
    );
    st.since = std::time::Instant::now();
    st.frame = now;
}
