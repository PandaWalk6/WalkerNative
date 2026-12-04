//! Host copies of title buffers (decision 0007, step 3 and "Copies of title
//! memory"). Title buffers are title memory, which the host GPU cannot
//! read, so a buffer a draw uses gets a persistent host buffer of its size
//! on first use (system memory shaders may also write), and the ranges each
//! submission reads (vertex, index and constant data, buffer views) are
//! brought up to date from title memory before it runs: the 64 KiB pages
//! the title wrote since they were last copied ([`crate::watch`]: write
//! watching, or read-only guards on physical-page views), all of it where
//! neither works. A title GPU address inside the buffer is the same offset
//! in its copy. Ranges shaders write go back to title memory after the
//! submission ([`Shadow::gpu_writes`]).
//!
//! shortcut: only the ranges draws are known to read are brought up to
//! date (vertex and index buffer views, constant buffers in tables, root
//! descriptors, buffer views in tables); buffers read through directly
//! indexed heaps keep what their first use copied.

#[cfg(feature = "diagnostics")]
mod flight_cost;
#[cfg(feature = "diagnostics")]
mod dirty_mask;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use crate::host::{HostList, host};
use crate::watch::PAGE;

#[derive(Clone, Copy, Default)]
struct CleanStamp {
    shader_writes: u64,
    block_sequence: u64,
    from: usize,
    to: usize,
}

impl CleanStamp {
    /// One tracked block has one publication state and one change sequence.
    /// Larger queries can span concurrent writes while the block scan runs.
    fn single_block(from: usize, to: usize) -> bool {
        from < to && from / PAGE == (to - 1) / PAGE
    }

    fn invalidate(&mut self) {
        self.shader_writes = self.shader_writes.wrapping_add(1);
        self.block_sequence = 0;
    }

    fn covers(&self, from: usize, to: usize) -> bool {
        self.block_sequence != 0
            && self.from <= from
            && to <= self.to
            && crate::watch::known_by_bits(from, to)
            && crate::watch::blocks_unchanged_since(from, to, self.block_sequence)
    }

    fn remember(&mut self, shader_writes: u64, block_sequence: u64, from: usize, to: usize) {
        // A shader declaration can invalidate the old proof while another
        // thread is checking the journal. Never publish across that declaration.
        if self.shader_writes == shader_writes && !self.covers(from, to) {
            self.block_sequence = block_sequence;
            self.from = from;
            self.to = to;
        }
    }
}

#[cfg(test)]
mod clean_stamp_tests {
    use super::{CleanStamp, PAGE};

    #[test]
    fn only_one_tracked_block_can_supply_a_fast_answer() {
        assert!(CleanStamp::single_block(PAGE, 2 * PAGE));
        assert!(CleanStamp::single_block(PAGE + 15, PAGE + 16));
        assert!(!CleanStamp::single_block(2 * PAGE - 1, 2 * PAGE + 1));
        assert!(!CleanStamp::single_block(PAGE, PAGE));
    }

    #[test]
    fn shader_write_between_check_and_publication_invalidates_the_proof() {
        let mut stamp = CleanStamp::default();
        let before = stamp.shader_writes;
        stamp.remember(before, 7, 0x10000, 0x20000);
        stamp.invalidate();
        stamp.remember(before, 8, 0x10000, 0x20000);
        assert_eq!(stamp.block_sequence, 0);
        stamp.remember(stamp.shader_writes, 9, 0x10000, 0x20000);
        assert_eq!(stamp.block_sequence, 9);
    }
}

/// A title buffer's host copy.
pub(crate) struct Shadow {
    /// Title memory's pages of 4 KiB (from the one `start` lies in on), a bit
    /// each, that what shaders wrote was put into since a refresh last looked
    /// at them ([`Shadow::take_landed`]); empty until then.
    landings: Mutex<Vec<u64>>,
    /// Whether any is.
    landing: std::sync::atomic::AtomicBool,
    /// The bytes of `buffer`, once asked.
    width: std::sync::OnceLock<u64>,
    pub(crate) buffer: ID3D12Resource,
    data: *mut u8,
    gpu: u64,
    /// Start of this card copy within a resource shared with another copy.
    card_bias: u64,
    shared_card: bool,
    /// Where the title buffer starts and how long it is.
    start: u64,
    len: u64,
    /// Per page of title memory from `start`'s on: the write-watch asking
    /// after which it was last copied (0: never).
    copied: Mutex<Vec<u64>>,
    /// Two ranges of title memory taken whole, the last one and the longest,
    /// and the asking after which each was ([`Shadow::copy_stale`]). A page
    /// a range holds in part cannot say so in `copied`. Locked inside
    /// `copied`'s lock.
    ranged: Mutex<[(usize, usize, u64); 2]>,
    /// Whether the memory is write-watched: unknown, yes, no.
    watched: AtomicU8,
    /// Ranges shaders of a submission not yet copied back may be writing:
    /// title memory there is older than the copy.
    pending: Mutex<Vec<(usize, usize)>>,
    /// A range proved current by the journal and per-page copy records.
    clean: Mutex<CleanStamp>,
    /// (Coder W, `VICTORY_REFRESH_STALE`) The copy's stale pages (a bit per 64 KiB page from the
    /// copy's first) and where it read the note log to, per region; `None` before its first use.
    stale: Mutex<Option<(Vec<u64>, std::collections::HashMap<usize, u64>)>>,
    /// With [`relay`]: how many submissions not yet copied back declared
    /// each range of `pending` ([`Flights`]). Locked inside `pending`'s
    /// lock.
    flights: Mutex<Flights>,
    /// The copy's bytes before the submission ran, for the ranges its
    /// shaders write (`pending`), each at its offset in the copy: what the
    /// GPU wrote differs. Room for the whole copy; only those ranges' bytes
    /// are set (and read).
    before: Mutex<Option<Vec<u8>>>,
    /// Held shared while pieces of the copy are landed (`crate::land`), each
    /// its own bytes of it on several threads, and alone while title bytes
    /// go in under shader writes ([`Shadow::merge_under_writes`]), which
    /// takes `before`'s lock too. Taken ahead of that one.
    merging: RwLock<()>,
    /// With snapshots kept ([`keeps`]): which 64 KiB pieces of the snapshot
    /// hold the copy's bytes as they are now, and whether the snapshot is
    /// counted in [`KEPT_BYTES`].
    kept: Mutex<(Vec<bool>, bool)>,
    /// When the copy was last asked for (`crate::host::moment`): a window
    /// outside buffers nothing asked for in a while, and nothing holds, is
    /// let go ([`let_go_idle`]).
    used: AtomicU64,
    /// The lowest and highest title address asked for in the copy (a
    /// window is 4 MiB whatever was asked: measured for the memory line).
    asked: [AtomicU64; 2],
    /// Asks for the copy that gave no length (root views: they read from
    /// their address to the copy's end, whatever lies there).
    unsized_asks: AtomicU64,
    /// Whether shaders were ever declared to write it.
    written: std::sync::atomic::AtomicBool,
    /// (R2, `crate::host::backonmap`) Copy back on map: 0 not looked at, 1 a candidate (its shader writes stay on the
    /// card), 2 not one; the frame it was last looked at; its 64 KiB pieces card ahead, a bit each.
    bom: AtomicU8,
    bom_checked: AtomicU64,
    /// (R2) What the buffers', textures' and mappings' change counts were at its last look.
    bom_stamp: AtomicU64,
    bom_ahead: std::sync::OnceLock<Box<[AtomicU64]>>,
    /// A number no other copy has had. Its address is no name for a copy:
    /// one let go and another made may share it.
    id: u64,
    /// With [`cards`], for a big title buffer: `buffer` is in the card's
    /// own memory, and this is the rest of the copy.
    card: Option<Card>,
    /// A window of title memory outside buffers, not a title buffer's copy.
    window: bool,
    /// Of a copy with two sides: only the dwords the title changed go up,
    /// as with [`send_changed`] ([`by_address`]).
    changes_only: std::sync::atomic::AtomicBool,
    /// Whether its title memory is write-combined ([`Shadow::write_combined`]):
    /// 0 not known yet, 1 no, 2 yes.
    wc: AtomicU8,
    /// A window in card memory the CPU maps ([`window_mapped_for`]).
    mapped: bool,
    /// With `crate::inplace`: not a copy at all. `buffer` is placed in a
    /// heap opened on the title memory itself, so shaders read and write
    /// the title's own bytes and nothing is copied either way. The heap,
    /// and the bytes from the buffer's first byte to `start` (the heap
    /// begins on a 64 KiB line; a title buffer need not).
    place: Option<(windows::Win32::Graphics::Direct3D12::ID3D12Heap, u64)>,
    graphics_shared: bool,
    graphics_view_source: Option<Arc<Shadow>>,
    /// (`VICTORY_LEDGER=1`) What of exempt memory the copy has still to take.
    ledger: crate::ledger::View,
    /// (Round 20b) Card unknown: the lines of the card side a declared GPU write may have changed since the card last
    /// got the title's bytes there ([`Shadow::card_unknown_mark`]).
    unknown: Unknown,
    /// (Round 24, `VICTORY_CLEAN_COUNT`) The copy's dirty generations and clean proofs, made at its first look.
    cc: std::sync::OnceLock<Arc<crate::round24::Cell>>,
    /// (Engineer R3, `crate::sections`, `VICTORY_SECTION_CENSUS=1`) Since the census last took them: binds (refresh
    /// asks), bytes of declared shader writes, bytes sent up to the card side, bytes fetched from it (landings).
    census: [AtomicU64; 4],
    /// (Engineer R3, `VICTORY_SECTION_CARD`) Its number as a member of the chosen sections' copies, plus one (0: none).
    sec: std::sync::atomic::AtomicU32,
    /// (Engineer R3) A member's 64 KiB pages ahead (the card wrote them, title memory has not got them), a bit each.
    sec_ahead: std::sync::OnceLock<Box<[AtomicU64]>>,
}

/// (Round 20b) Per 64-byte line of a copy ([`crate::ledger::LINE`]): the drain number of the last submission whose
/// lists declared a GPU write over it (0: none since the card last got the title's bytes there). Made at the first
/// mark, for copies in the card's memory only (the others' CPU side is what shaders write).
#[derive(Default)]
struct Unknown {
    lines: std::sync::OnceLock<Box<[std::sync::atomic::AtomicU32]>>,
    marked: AtomicU64,
}

/// What a copy in the card's memory ([`cards`]) has beside the buffer
/// shaders see.
struct Card {
    /// The CPU's side, in the PC's memory: what `data` maps. Title memory
    /// is copied into it as into any copy, and what changed in it goes to
    /// the card's side before the next submission.
    staging: ID3D12Resource,
    /// The card side's bytes as they were when the submission's shaders
    /// started, in the card's memory too: made when shader writes are
    /// first declared for the copy, and compared with the card's side, on
    /// the card, after each submission that declares some.
    before: Mutex<Option<ID3D12Resource>>,
    /// Offsets of the copy whose bytes changed on the CPU's side and have
    /// not gone to the card's side yet.
    dirty: Mutex<Vec<(usize, usize)>>,
    /// With [`relay`]: the offsets that went from `dirty` to the card's
    /// side, each with the number of the send that took it
    /// ([`card_dirty`]), kept until a fetch sent after it has been merged.
    /// Locked inside `dirty`'s lock.
    sent: Mutex<SentRuns>,
    /// Whether something was put into `dirty` since it was last taken.
    touched: std::sync::atomic::AtomicBool,
    /// The copy itself, set once it is in an `Arc` ([`carded`]): put on
    /// [`TOUCHED`] when `touched` is set.
    me: std::sync::OnceLock<std::sync::Weak<Shadow>>,
    /// The buffers' bytes (the title buffer's, rounded up to 64 KiB).
    size: u64,
}

/// Whether the host copies of big title buffers are in the card's own
/// memory (on by default since run 75 showed it holds: the BVH skinning
/// list went from 50.5 to 4.5 ms on the card; `VICTORY_CARD_BUFFERS=0`
/// keeps every copy in the PC's memory, as before. Read when a copy is
/// made, so it takes a fresh start).
///
/// Every host copy was a buffer in the PC's memory that the card reads
/// and writes over the bus, so that our code can fill it and compare it.
/// The title's shaders read almost all their buffer data from a few big
/// title buffers (in the gameplay frame of run 69, 190-330 MB of distinct
/// ranges of the 174 MB heap per list against 0-13 MB elsewhere), and a
/// skinning dispatch of ONE group of 32 threads took 1.8 ms on the card
/// (run 70): the time of some 170 loads one after the other, not of the
/// arithmetic.
///
/// With the switch, a title buffer of [`card_limits`]' size or more has two
/// sides. Shaders see `Shadow::buffer`, in the card's memory. The CPU's
/// side (`Card::staging`, what `Shadow::data` maps) takes title memory as
/// before, and the ranges that changed in it are copied to the card's side
/// before each submission (`Host::card_before`). What shaders wrote is
/// found on the card: after the submission's lists a compute pass of ours
/// compares each declared range, by 64 KiB piece, with the card side's
/// bytes from before (`Card::before`), and only the pieces that differ are
/// fetched and merged into title memory, byte by byte as
/// [`Shadow::copy_back`] does (`Host::card_back`, [`Shadow::card_merge`]).
/// No snapshot is taken and nothing is compared on the CPU for such a copy.
///
/// What it assumes is what [`keeps`] assumes: shaders write a copy only in
/// ranges declared as written. A write outside them is seen by later
/// shaders, as before, and goes back to the title the next time a declared
/// range holds its piece (before: never).
pub(crate) fn cards() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CARD_BUFFERS").is_none_or(|v| v != "0"))
}

/// Default `(min_mb, max_mb)` for [`card_limits`] chosen from the adapter's
/// local VRAM budget (`DXGI_QUERY_VIDEO_MEMORY_INFO.Budget`), in bytes.
///
/// - Unknown (`None`, e.g. WARP) or `<= 12 GiB` (8–12 GB cards, whose WDDM
///   budget is below 12 GiB): `(16, 512)` MiB, matching the 12 GB baseline.
/// - `> 12 GiB` and `< 20 GiB` (16 GB cards, whose WDDM budget is typically
///   ~13.5–15.2 GiB): `(4, 2048)` MiB.
/// - `>= 20 GiB` (24–32+ GB cards): `(1, (budget_mb / 4).min(8192))` MiB,
///   capping at 25% of local budget (at most 8 GiB) so "before" twins (up to 2x)
///   still leave headroom for textures and render targets.
fn default_card_limits_mb(local_vram_budget: Option<u64>) -> (u64, u64) {
    let Some(budget_bytes) = local_vram_budget else {
        return (16, 512);
    };
    let budget_mb = budget_bytes >> 20;
    const TWELVE_GIB_MB: u64 = 12 * 1024;
    const TWENTY_GIB_MB: u64 = 20 * 1024;
    if budget_mb <= TWELVE_GIB_MB {
        (16, 512)
    } else if budget_mb < TWENTY_GIB_MB {
        (4, 2048)
    } else {
        (1, (budget_mb / 4).min(8192))
    }
}

/// Resolve `(min_bytes, max_bytes)` from the adapter's local VRAM budget and
/// optional explicit MiB overrides from `VICTORY_CARD_BUFFERS_MIN_MB` /
/// `VICTORY_CARD_BUFFERS_MB`.
fn resolve_card_limits(
    local_vram_budget: Option<u64>,
    min_mb_override: Option<u64>,
    max_mb_override: Option<u64>,
) -> (u64, u64) {
    const MIB: u64 = 1 << 20;
    let (default_min_mb, default_max_mb) = default_card_limits_mb(local_vram_budget);
    let min_bytes = min_mb_override.unwrap_or(default_min_mb).saturating_mul(MIB).max(MIB);
    let max_bytes = max_mb_override.unwrap_or(default_max_mb).saturating_mul(MIB);
    (min_bytes, max_bytes)
}

/// The smallest title buffer whose copy goes to the card's memory, and the
/// most bytes of such copies (their "before" twins not counted: a copy
/// shaders write takes its size twice), both in bytes:
/// `VICTORY_CARD_BUFFERS_MIN_MB` and `VICTORY_CARD_BUFFERS_MB`.
/// Defaults scale with the adapter's local VRAM budget (16 MiB / 512 MiB on
/// `<= 12 GiB` budgets, 4 MiB / 2048 MiB on 16 GB cards, 1 MiB / up to 8192 MiB
/// on `>= 20 GiB` budgets), and explicit env vars always override.
fn card_limits() -> (u64, u64) {
    static LIMITS: std::sync::OnceLock<(u64, u64)> = std::sync::OnceLock::new();
    *LIMITS.get_or_init(|| {
        let env_mb = |name: &str| std::env::var(name).ok().and_then(|v| v.trim().parse::<u64>().ok());
        let vram_budget = crate::host::host().and_then(|h| h.video_memory()).map(|[budget, ..]| budget);
        let (mut min_bytes, max_bytes) = resolve_card_limits(
            vram_budget,
            env_mb("VICTORY_CARD_BUFFERS_MIN_MB"),
            env_mb("VICTORY_CARD_BUFFERS_MB"),
        );
        // `VICTORY_CARD_BUFFERS_MIN_KB` (after fxceless c36971b2) says the
        // least size in KiB, so that it can go under 1 MiB: 64 is every title
        // buffer. Copies under 1 MiB are nearly all there are and few bytes;
        // in the PC's memory every load, store and atomic a shader does on
        // them crosses the bus.
        if let Some(kib) = std::env::var("VICTORY_CARD_BUFFERS_MIN_KB").ok().and_then(|v| v.trim().parse::<u64>().ok())
            && kib > 0
        {
            min_bytes = kib << 10;
        }
        if card_all() {
            min_bytes = 0;
        }
        tracing::info!(
            vram_budget_mb = vram_budget.map(|b| b >> 20),
            card_buffers_min_kb = min_bytes >> 10,
            card_buffers_max_mb = max_bytes >> 20,
            "card buffer limits"
        );
        (min_bytes, max_bytes)
    })
}

/// Bytes alive of copies' card sides, and of their "before" twins.
static CARD_BYTES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Whether the texture queue leaves room on the card for the card copies
/// of title buffers that are not made yet
/// (`VICTORY_CARD_ROOM_FOR_BUFFERS=1`; off by default).
///
/// The copies are made in one burst when the world loads (run 189: 94 of
/// its 95 within two seconds, right before the first world frame), and
/// [`card_for`] makes one only while the card is under eight tenths of its
/// budget. That held as long as the textures picked by index filled the
/// card after the burst. Since the texture queue keeps packed neighbours
/// (52b8060) it fills the card while the world loads: 85% and more at the
/// burst in runs 190 to 192, so one copy of 95 was made, the CPU looked
/// for shader writes in 600 to 720 MB a frame where it had been 30, and
/// the frame went from about 240 to 370-470 ms.
///
/// With the switch, the texture queue's rule (`resource::room`) counts the
/// part of [`card_limits`]' second number that no copy has taken yet as
/// used, and a copy may be made up to nine tenths of the budget: the room
/// it takes was kept for it. After the burst what is kept is what the
/// burst left of the limit (87 MB of 1,024 in run 189).
///
/// On by default from the build after run 199
/// (`VICTORY_CARD_ROOM_FOR_BUFFERS=0`: off, as before). Run 193 had it on and still made 31 copies of 95: the copies
/// and the world's render targets (+1,603 MB) arrive in the same first
/// world frame and raced for the 448 MB left under the line, and a copy
/// turned down is not asked for again (`lookup` asks once), while its room
/// went on being kept (616 MB to the end of the run). So now: the texture
/// queue also keeps room for the targets (`resource::targets_room_kept`),
/// a copy is made up to 97 hundredths of the budget (its room was kept),
/// and the room of a copy turned down is given up ([`CARD_REFUSED`]).
fn card_room_kept_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CARD_ROOM_FOR_BUFFERS").is_none_or(|v| v != "0"))
}

/// Title buffers big enough for a copy in the card's memory that were
/// turned down for want of room, since the start, and their bytes: their
/// copies stay in the PC's memory for as long as the title keeps the
/// buffers, so no room is kept for them any more.
static CARD_REFUSED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The bytes of the card's memory the texture queue leaves free for card
/// copies of title buffers not made yet ([`card_room_kept_on`]): 0 with
/// the switch off or without card copies.
pub(crate) fn card_room_kept() -> u64 {
    if !card_room_kept_on() || !cards() {
        return 0;
    }
    // Not more than such copies came to in any session, whatever they may
    // come to: on a card of 24 GB a quarter of its budget was kept for them,
    // 5 GB that never came (941 MB in 97 copies after fifteen minutes), and
    // no texture was made any more with 5 GB of the card free (session
    // play-1125-0127: 1,453 passes refused, the ground and people black).
    const SEEN: u64 = 1 << 30;
    card_limits().1.min(SEEN).saturating_sub(CARD_BYTES[0].load(Ordering::Relaxed) + CARD_REFUSED[1].load(Ordering::Relaxed))
}

/// The copies in the card's memory.
static CARDED: Mutex<Vec<std::sync::Weak<Shadow>>> = Mutex::new(Vec::new());

/// The copies in the card's memory whose `touched` was set since
/// [`card_dirty`] last took them (a copy may be on it twice). Before, each
/// submission looked at every copy (some 3,900 in the first gameplay area,
/// about 28 submissions a frame) to find the few dozen with changes.
static TOUCHED: Mutex<Vec<std::sync::Weak<Shadow>>> = Mutex::new(Vec::new());

/// `shadow`, just made with a card side, is noted among the copies in the
/// card's memory; the copies let go are dropped from the list once it has
/// doubled since that was last done.
fn carded(shadow: &Arc<Shadow>) {
    static KEPT: AtomicUsize = AtomicUsize::new(0);
    let Some(card) = &shadow.card else {
        return;
    };
    let _ = card.me.set(Arc::downgrade(shadow));
    let mut carded = CARDED.lock().unwrap_or_else(|e| e.into_inner());
    carded.push(Arc::downgrade(shadow));
    if carded.len() >= 2 * KEPT.load(Ordering::Relaxed).max(1024) {
        carded.retain(|weak| weak.strong_count() > 0);
        KEPT.store(carded.len(), Ordering::Relaxed);
    }
}

/// Since the last frame line: bytes copied to card sides and the ranges
/// they were; pieces compared on the card, pieces fetched and their
/// bytes; the waits for the card the fetches added and their microseconds.
pub(crate) static CARD_STATS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];

/// (Engineer R3, `crate::sections`) Bytes alive of copies' "before" twins, and of their card sides.
pub(crate) fn card_bytes() -> (u64, u64) {
    (CARD_BYTES[1].load(Ordering::Relaxed), CARD_BYTES[0].load(Ordering::Relaxed))
}

/// (Engineer R3, `crate::sections`) The submissions prepared so far.
pub(crate) fn prepared() -> u64 {
    PREPARED.load(Ordering::Relaxed)
}

pub(crate) fn live_span_bytes() -> u64 {
    CARD_BYTES[0].load(Ordering::Relaxed)
        + WINDOW_CARD_BYTES.load(Ordering::Relaxed)
        + WINDOW_MAPPED_BYTES.load(Ordering::Relaxed)
}

/// [`CARD_STATS`], taken; then the copies in the card's memory, their
/// bytes and their "before" twins' bytes.
pub(crate) fn card_stats() -> [u64; 10] {
    let mut out = [0u64; 10];
    for (i, stat) in CARD_STATS.iter().enumerate() {
        out[i] = stat.swap(0, Ordering::Relaxed);
    }
    out[7] = CARDED.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|w| w.strong_count() > 0).count() as u64;
    out[8] = CARD_BYTES[0].load(Ordering::Relaxed)
        + WINDOW_CARD_BYTES.load(Ordering::Relaxed)
        + WINDOW_MAPPED_BYTES.load(Ordering::Relaxed);
    out[9] = CARD_BYTES[1].load(Ordering::Relaxed);
    out
}

/// The bytes of the hashes kept on the card for a copy of `size` bytes: 16
/// for each 64 KiB piece (a copy that does not start on a piece boundary
/// has one piece more).
pub(crate) fn card_hash_bytes(size: u64) -> u64 {
    (size.div_ceil(card_piece_bytes() as u64) + 1) * 16
}

/// A buffer of `size` bytes in the card's memory for a title buffer's
/// copy, if the copy is to be there: [`cards`] is on, the size is within
/// [`card_limits`] and below 1 GiB (the compare counts in 32 bits), and the
/// host has what it takes (`Host::card_ready`).
fn card_for(size: u64) -> Option<ID3D12Resource> {
    let there = card_room_for(size);
    if there.is_some() || !card_all() || size >= 1 << 30 {
        return there;
    }
    // Two sides all the same, the card's in the PC's memory.
    let host = host()?;
    if !cards() || !host.card_ready() {
        return None;
    }
    let (buffer, _) = host.shared_buffer(size)?;
    CARD_BYTES[0].fetch_add(size, Ordering::Relaxed);
    Some(buffer)
}

/// Whether every title buffer's copy has two sides, however small
/// (`VICTORY_CARD_ALL=1`; off by default).
///
/// A copy with one side, in the PC's memory, is what the card reads while
/// our refreshes write it: a submission that is prepared changes it under
/// the ones in the air ahead of it. The title's CPU does not write what they
/// still read, but its own buffer copies are done by us at preparing
/// (`crate::host::send` has the order of those right for copies with two
/// sides), and so are the bytes put in beside shaders' writes.
fn card_all() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CARD_ALL").is_some_and(|v| v == "1"))
}

/// [`card_for`] in the card's own memory.
fn card_room_for(size: u64) -> Option<ID3D12Resource> {
    if !cards() {
        return None;
    }
    let (least, most) = card_limits();
    if size < least || size >= 1 << 30 {
        return None;
    }
    let host = host()?;
    if !host.card_ready() {
        return None;
    }
    // Only while the card has room: with this copy on it, a fifth of the
    // budget the system gives us must still be free. Copies are made when
    // the world loads, before the textures fill the card; the texture
    // queue's own rule (`resource::room`: nine tenths of the budget) counts
    // them, so the card's use stays where it was and the textures' share
    // shrinks by the copies' bytes, at most `card_limits`' second number.
    // (With `card_room_kept_on` the texture queue kept this copy's room
    // free, and the copy may go up to the queue's own line.)
    let hundredths = if card_room_kept_on() { 97 } else { 80 };
    if let Some([budget, used, ..]) = host.video_memory()
        && used + size > budget / 100 * hundredths
    {
        // Said, with the numbers it was decided by: run 193 made 31 copies
        // of 95 and no line named the others. The first 64, then every
        // 32nd.
        let n = CARD_REFUSED[0].fetch_add(1, Ordering::Relaxed) + 1;
        let bytes = CARD_REFUSED[1].fetch_add(size, Ordering::Relaxed) + size;
        if n <= 64 || n.is_multiple_of(32) {
            tracing::info!(
                "no card copy for a title buffer of {} KiB: the card has {} MB in use of a budget of {} MB and a copy is made up to \
                 {} MB; the copies made hold {} MB of at most {} MB; {} buffers turned down so far ({} MB), frame {}",
                size >> 10,
                used >> 20,
                budget >> 20,
                (budget / 100 * hundredths) >> 20,
                CARD_BYTES[0].load(Ordering::Relaxed) >> 20,
                most >> 20,
                n,
                bytes >> 20,
                crate::frame::current()
            );
        }
        return None;
    }
    if CARD_BYTES[0].fetch_add(size, Ordering::Relaxed) + size > most {
        CARD_BYTES[0].fetch_sub(size, Ordering::Relaxed);
        return None;
    }
    let buffer = host.uav_buffer(size);
    if buffer.is_none() {
        CARD_BYTES[0].fetch_sub(size, Ordering::Relaxed);
    }
    buffer
}

/// The most bytes of windows outside buffers whose copies go to the card's
/// memory (`VICTORY_CARD_WINDOWS_MB`; 0, the default, none).
///
/// Windows are two thirds of the PC memory the card shares (run 104: 861
/// windows, 3,552 MB of 5,400), and every draw that takes vertices, indices
/// or constants from the title's own allocator reads them over the bus.
/// Shaders write none of them (run 91: "0.0 MB compared in 0 ranges of
/// windows"), so a window on the card needs only what a card copy has
/// already: the CPU's side takes title memory as before, and what changed
/// in it goes up before each submission. No hashes, no compare, no fetch,
/// unless a shader does declare a write to it one day.
///
/// A window goes to the card while there is room under this number and
/// while a fifth of the card's budget is free, as title buffers do
/// (`card_for`): textures keep their room, and once they have filled the
/// card later windows stay where they are. The CPU's side stays in the PC's
/// memory, so the memory shared with the card does not shrink by this
/// alone; what moves is what shaders read.
fn window_card_most() -> u64 {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| {
        std::env::var("VICTORY_CARD_WINDOWS_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0) << 20
    })
}

/// Bytes alive of windows' card sides ([`window_card_most`]).
static WINDOW_CARD_BYTES: AtomicU64 = AtomicU64::new(0);

/// A buffer in the card's memory for a window of `size` bytes, if it is to
/// be there ([`window_card_most`]).
fn window_card_for(size: u64) -> Option<ID3D12Resource> {
    let there = window_room_for(size);
    if there.is_some() || !windows_own() || !cards() {
        return there;
    }
    // Two sides all the same, the card's in the PC's memory.
    let host = host()?;
    if !host.card_ready() {
        return None;
    }
    let (buffer, _) = host.shared_buffer(size)?;
    WINDOW_CARD_BYTES.fetch_add(size, Ordering::Relaxed);
    Some(buffer)
}

/// The most bytes of windows outside buffers that lie in the card's memory
/// and are filled by the CPU through the bus (`VICTORY_WINDOWS_BAR_MB`; 0, the
/// default, none): one buffer (`D3D12_HEAP_TYPE_GPU_UPLOAD`), no CPU's side, no
/// copy to send and no list of changes, unlike [`window_card_most`]. The CPU
/// only writes them, as no shader is declared to write a window; if one were,
/// its snapshot and compare would read through the bus, right but slow. In a
/// captured frame the lists take 26 ms of the card instead of 29, the frame 32
/// instead of 36; filling them costs the CPU what it did.
///
/// Windows go there while a fifth of the card's budget is free, as with
/// [`window_room_for`], which this comes before.
fn window_mapped_most() -> u64 {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| {
        std::env::var("VICTORY_WINDOWS_BAR_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0) << 20
    })
}

/// Bytes alive of windows in card memory the CPU maps.
static WINDOW_MAPPED_BYTES: AtomicU64 = AtomicU64::new(0);

#[cfg(feature = "diagnostics")]
pub(crate) fn mapped_window_usage() -> Option<(u64, u64)> {
    let limit = window_mapped_most();
    (limit != 0).then(|| (WINDOW_MAPPED_BYTES.load(Ordering::Relaxed), limit))
}

/// A buffer for a window of `size` bytes in card memory the CPU maps, if it is
/// to be there ([`window_mapped_most`]).
fn window_mapped_for(size: u64) -> Option<(ID3D12Resource, *mut u8)> {
    let most = window_mapped_most();
    if most == 0 {
        return None;
    }
    let host = host()?;
    if let Some([budget, used, ..]) = host.video_memory()
        && used + size > budget / 10 * 8
    {
        return None;
    }
    if WINDOW_MAPPED_BYTES.fetch_add(size, Ordering::Relaxed) + size > most {
        WINDOW_MAPPED_BYTES.fetch_sub(size, Ordering::Relaxed);
        return None;
    }
    let made = host.mapped_card_buffer(size, true);
    if made.is_none() {
        WINDOW_MAPPED_BYTES.fetch_sub(size, Ordering::Relaxed);
    }
    made
}

/// Whether windows outside buffers have two sides too, so that submissions
/// in the air read the bytes they were prepared with (`VICTORY_WINDOWS_OWN=1`;
/// off by default: it takes the windows' bytes again, 3.3 GB in capture
/// replay2, and what changes in them under submissions in the air is what the
/// title's CPU writes, which it does not while they read it).
fn windows_own() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WINDOWS_OWN").is_some_and(|v| v == "1"))
}

/// [`window_card_for`] in the card's own memory.
fn window_room_for(size: u64) -> Option<ID3D12Resource> {
    let most = window_card_most();
    if most == 0 || !cards() {
        return None;
    }
    let host = host()?;
    if !host.card_ready() {
        return None;
    }
    if let Some([budget, used, ..]) = host.video_memory()
        && used + size > budget / 10 * 8
    {
        return None;
    }
    if WINDOW_CARD_BYTES.fetch_add(size, Ordering::Relaxed) + size > most {
        WINDOW_CARD_BYTES.fetch_sub(size, Ordering::Relaxed);
        return None;
    }
    let buffer = host.uav_buffer(size);
    if buffer.is_none() {
        WINDOW_CARD_BYTES.fetch_sub(size, Ordering::Relaxed);
    }
    buffer
}

/// What went up, by send: its number, and the offsets, in order and joined
/// (a refresh sends thousands of runs of a few words).
#[derive(Default)]
struct SentRuns(Vec<(u64, Vec<(usize, usize)>)>);

impl SentRuns {
    #[cfg(test)]
    fn note(&mut self, number: u64, ranges: Vec<(usize, usize)>) {
        self.note_joined(number, joined(ranges));
    }

    /// `ranges` are in order and joined.
    fn note_joined(&mut self, number: u64, ranges: Vec<(usize, usize)>) {
        if ranges.is_empty() {
            return;
        }
        match self.0.iter_mut().find(|s| s.0 == number) {
            Some((_, all)) => *all = joined([std::mem::take(all), ranges].concat()),
            None => self.0.push((number, ranges)),
        }
    }

    /// Sends up to `number` are of no use any more.
    fn forget(&mut self, number: u64) {
        self.0.retain(|s| s.0 > number);
    }

    /// Adds to `out` what sends after `number` took of `[from, to)`.
    fn near(&self, number: u64, from: usize, to: usize, out: &mut Vec<(usize, usize)>) {
        for (_, ranges) in self.0.iter().filter(|s| s.0 > number) {
            let first = ranges.partition_point(|r| r.1 <= from);
            out.extend(ranges[first..].iter().take_while(|r| r.0 < to).copied());
        }
    }

    #[cfg(test)]
    fn of(all: &[(usize, usize, u64)]) -> SentRuns {
        let mut sent = SentRuns::default();
        for &(a, b, number) in all {
            sent.note(number, vec![(a, b)]);
        }
        sent
    }
}

/// The copies in the card's memory whose CPU side changed since they were
/// last asked: each with the changed offsets, in order and joined where
/// they touch. The ranges are taken: the caller copies them to the card's
/// side (`Host::card_before`).
///
/// With [`relay`], `sent_as` is the number of the send that takes them
/// (`crate::host`'s order of the queue): each range is noted with it, in
/// the same lock that took it, so that a merge of pieces fetched before
/// that send knows the card did not hold these bytes yet
/// ([`Shadow::card_merge_relay`]). Notes of sends that every fetch still to
/// be merged came after are dropped.
pub(crate) fn card_dirty(sent_as: u64) -> Vec<(Arc<Shadow>, Vec<(usize, usize)>)> {
    let mut out: Vec<(Arc<Shadow>, Vec<(usize, usize)>)> = Vec::new();
    let mut touched = std::mem::take(&mut *TOUCHED.lock().unwrap_or_else(|e| e.into_inner()));
    touched.sort_unstable_by_key(|weak| weak.as_ptr() as usize);
    touched.dedup_by(|a, b| a.ptr_eq(b));
    let fetched = RELAY_FETCHED.load(Ordering::Acquire);
    for weak in touched {
        let Some(shadow) = weak.upgrade() else {
            continue;
        };
        let ranges = shadow
            .card
            .as_ref()
            .filter(|c| c.touched.swap(false, Ordering::AcqRel))
            .map(|c| {
                let mut dirty = c.dirty.lock().unwrap_or_else(|e| e.into_inner());
                let ranges = joined(std::mem::take(&mut *dirty));
                if relay() {
                    let mut sent = c.sent.lock().unwrap_or_else(|e| e.into_inner());
                    sent.forget(fetched);
                    sent.note_joined(sent_as, ranges.clone());
                }
                ranges
            })
            .unwrap_or_default();
        if !ranges.is_empty() {
            out.push((shadow, ranges));
        }
    }
    out
}

/// Diagnostics (`crate::host::upcheck`, nothing in the air): copies whose
/// pages the write watch and the guards hold for unchanged since they were
/// taken, compared with title memory, `most` bytes a call in turn. `say` gets
/// the copy, the title address of a page that is not the same, the words that
/// differ and the first of them (its address, the copy's value, title
/// memory's). Returns the bytes compared.
pub(crate) fn stale_pages(most: usize, say: &mut dyn FnMut(&Shadow, usize, usize, (usize, u32, u32))) -> usize {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut all: Vec<Arc<Shadow>> = buffers_read().values().filter_map(|e| e.shadow.clone()).collect();
    all.extend(LOOSE.write().unwrap_or_else(|e| e.into_inner()).values().cloned());
    all.retain(|s| s.place.is_none() && s.watched.load(Ordering::Relaxed) == 1);
    all.sort_by_key(|s| s.id);
    let next = NEXT.load(Ordering::Relaxed);
    let turn = all.partition_point(|s| s.id < next);
    let mut done = 0;
    let mut title = vec![0u8; PAGE];
    for shadow in all[turn..].iter().chain(&all[..turn]) {
        if done >= most {
            NEXT.store(shadow.id, Ordering::Relaxed);
            break;
        }
        let (start, end) = (shadow.start as usize, (shadow.start + shadow.len) as usize);
        // (What it finds written stays noted for the next refresh.)
        let Some((_, written)) = crate::watch::writes(start, end, true) else {
            continue;
        };
        let written: std::collections::HashMap<usize, u64> = written.into_iter().collect();
        let copied = shadow.copied.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for (i, &at) in copied.iter().enumerate() {
            let page = start / PAGE + i;
            if at == 0 || written.get(&page).is_some_and(|&w| w > at) {
                continue;
            }
            let (lo, hi) = ((page * PAGE).max(start), ((page + 1) * PAGE).min(end));
            let title = &mut title[..hi - lo];
            if !crate::host::read_into(lo as *const u8, title) {
                continue;
            }
            done += hi - lo;
            // SAFETY: inside the mapping; nothing is in the air and the
            // submission lock is held.
            let held = unsafe { std::slice::from_raw_parts(shadow.data.add(lo - start).cast_const(), hi - lo) };
            if held == title {
                continue;
            }
            let word = |b: &[u8], k: usize| u32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]);
            let differ: Vec<usize> = (0..(hi - lo) & !3).step_by(4).filter(|&k| word(held, k) != word(title, k)).collect();
            // Written meanwhile: not stale, and the next refresh sees it.
            let again = crate::watch::writes(lo, hi, true).is_none_or(|(_, w)| w.iter().any(|&(p, w)| p == page && w > at));
            if let Some(&k) = differ.first()
                && !again
            {
                say(shadow, lo, differ.len(), (lo + k, word(held, k), word(title, k)));
            }
        }
    }
    done
}

/// Copies of memory (from, to, bytes: apart), on several threads if they are
/// many.
pub(crate) fn copy_all(copies: Vec<(usize, usize, usize)>) {
    // (Fox port C, F21 chunk meter, `VICTORY_CHUNK_METER`) What our
    // refreshes take from the title's chunk segment.
    for &(src, _, len) in &copies {
        crate::chunks::refreshed(src, src + len);
    }
    let bytes: usize = copies.iter().map(|c| c.2).sum();
    if bytes > 4 << 20 {
        wide(copy_jobs(copies));
        return;
    }
    for (src, dst, len) in copies {
        // SAFETY: the caller's ranges.
        unsafe { std::ptr::copy_nonoverlapping(src as *const u8, dst as *mut u8, len) };
    }
}

/// A title buffer copy was done on the CPU into `[dst, dst + len)`: all of it
/// goes up to the copies in the card's memory that hold it, whether their
/// CPU side held the same before or not. Left out is what shaders in the air
/// may be writing (such a copy waits for them, or is done on the card).
pub(crate) fn send_copied(dst: usize, len: usize) {
    #[cfg(feature = "diagnostics")]
    let _via = SentVia::set(VIA_COPIED);
    for shadow in carded_copies() {
        let (start, end) = (shadow.start as usize, (shadow.start + shadow.len) as usize);
        let (from, to) = (dst.max(start), (dst + len).min(end));
        if from >= to {
            continue;
        }
        let busy: Vec<(usize, usize)> =
            shadow.pending.lock().unwrap_or_else(|e| e.into_inner()).iter().copied().filter(|&(a, b)| a < to && b > from).collect();
        for (a, b) in outside(from, to, busy) {
            shadow.copy(a, b);
        }
    }
}

// ---- (Round 20, `VICTORY_CARD_CHECK=1`, diagnostics) Send stamps: per 64 KiB block of the graphics buffer's copy,
// the drain (`crate::ledger::drain_no`) and the path of the last range that went into its dirty list.

#[cfg(feature = "diagnostics")]
const VIA_OLD: u8 = 0;
#[cfg(feature = "diagnostics")]
const VIA_WIDE: u8 = 1;
#[cfg(feature = "diagnostics")]
const VIA_POOL: u8 = 2;
#[cfg(feature = "diagnostics")]
const VIA_COPIED: u8 = 3;
#[cfg(feature = "diagnostics")]
const VIA_NAMES: [&str; 4] = [
    "the old path (or another of ours)",
    "the told path of D and E",
    "the pool's told path",
    "a title buffer copy done on the CPU",
];

#[cfg(feature = "diagnostics")]
thread_local! {
    static VIA: std::cell::Cell<u8> = const { std::cell::Cell::new(VIA_OLD) };
}

/// The path that sends from here until it is dropped (on this thread).
#[cfg(feature = "diagnostics")]
struct SentVia(u8);

#[cfg(feature = "diagnostics")]
impl SentVia {
    fn set(via: u8) -> SentVia {
        SentVia(VIA.replace(via))
    }
}

#[cfg(feature = "diagnostics")]
impl Drop for SentVia {
    fn drop(&mut self) {
        VIA.set(self.0);
    }
}

/// (copy id, per 64 KiB block: drain << 4 | path).
#[cfg(feature = "diagnostics")]
static SENT: Mutex<Option<(u64, Vec<u64>)>> = Mutex::new(None);

#[cfg(feature = "diagnostics")]
fn sent_stamp(id: u64, len: usize, runs: &[(usize, usize)]) {
    let v = (crate::ledger::drain_no() << 4) | u64::from(VIA.get());
    let mut s = SENT.lock().unwrap_or_else(|e| e.into_inner());
    if s.as_ref().is_none_or(|(i, _)| *i != id) {
        *s = Some((id, vec![0; (len >> 16) + 1]));
    }
    let Some((_, blocks)) = s.as_mut() else {
        return;
    };
    for &(a, b) in runs {
        for k in a >> 16..=(b.max(a + 1) - 1) >> 16 {
            if let Some(x) = blocks.get_mut(k) {
                *x = v;
            }
        }
    }
}

/// The copies in the card's memory (diagnostics: `crate::host::upcheck`).
pub(crate) fn carded_copies() -> Vec<Arc<Shadow>> {
    CARDED.lock().unwrap_or_else(|e| e.into_inner()).iter().filter_map(std::sync::Weak::upgrade).collect()
}

/// Ranges in order, those that overlap or touch as one.
fn joined(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    // (The sort that finds what is in order already: they come as a few
    // stretches of tens of thousands in order, put behind one another.)
    ranges.sort();
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for (from, to) in ranges {
        match out.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

/// Runs of pieces to hash again (`Host::card_before`), those that overlap
/// or touch as one, in order: every piece of `runs` is in the result once
/// and no other piece is. Ranges sent up lie close together (514 a frame
/// for 87 MB in run 102), and each had a pass of its own over its pieces,
/// so a piece that held several ranges was hashed once for each.
pub(crate) fn joined_piece_runs(mut runs: Vec<CardSpan>) -> Vec<CardSpan> {
    runs.sort_unstable_by_key(|r| r.first);
    let mut out: Vec<CardSpan> = Vec::new();
    for run in runs {
        match out.last_mut() {
            Some(last) if run.first <= last.first + last.pieces => {
                last.pieces = last.pieces.max(run.first + run.pieces - last.first);
                last.to = last.to.max(run.to);
            }
            _ => out.push(run),
        }
    }
    out
}

/// A declared range of a copy in the card's memory, as the compare on the
/// card takes it: its offsets in the copy, its first compare piece, how
/// many pieces hold it, and where the copy starts in piece 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CardSpan {
    pub(crate) from: u32,
    pub(crate) to: u32,
    pub(crate) first: u32,
    pub(crate) pieces: u32,
    pub(crate) skew: u32,
}

/// [`CardSpan`] for offsets `[from, to)` (`from < to`) of a copy of title
/// memory from `start` on.
fn card_span_of(start: usize, from: usize, to: usize, piece_bytes: usize) -> CardSpan {
    let pieces = pieces_of(start, from, to, piece_bytes);
    CardSpan {
        from: from as u32,
        to: to as u32,
        first: pieces.start as u32,
        pieces: pieces.len() as u32,
        skew: (start % piece_bytes) as u32,
    }
}

/// The offsets of piece `i` of `span` that lie in the span, for a copy of
/// `len` bytes of title memory from `start` on: what is fetched and merged
/// of a piece the compare found differing.
fn card_piece_of(start: usize, len: usize, span: &CardSpan, i: u32, piece_bytes: usize) -> (usize, usize) {
    let (lo, hi) = piece_at(start, len, (span.first + i) as usize, piece_bytes);
    (lo.max(span.from as usize), hi.min(span.to as usize))
}

/// The offsets [`Shadow::card_hashed`] gives, for a card's buffer of `size`
/// bytes for title memory from `start` on.
fn card_hashed_of(start: usize, size: usize, piece: usize, piece_bytes: usize) -> (usize, usize) {
    let (lo, hi) = piece_at(start, size, piece, piece_bytes);
    (lo & !15, hi.next_multiple_of(16))
}

#[cfg(test)]
mod card_tests {
    use super::{CardSpan, PIECE, card_hashed_of, card_piece_of, card_span_of, joined, joined_piece_runs};

    /// Joined runs hold every piece of the runs given, once, and no other.
    #[test]
    fn piece_runs_join_without_losing_or_adding_pieces() {
        let run = |first: u32, pieces: u32| CardSpan {
            from: first * 65536,
            to: (first + pieces) * 65536,
            first,
            pieces,
            skew: 7,
        };
        let runs = vec![run(40, 1), run(3, 2), run(4, 1), run(5, 3), run(40, 1), run(9, 1), run(41, 2), run(100, 1)];
        let mut wanted: Vec<u32> = runs.iter().flat_map(|r| r.first..r.first + r.pieces).collect();
        wanted.sort_unstable();
        wanted.dedup();
        let joined = joined_piece_runs(runs);
        let got: Vec<u32> = joined.iter().flat_map(|r| r.first..r.first + r.pieces).collect();
        assert_eq!(got, wanted);
        assert_eq!(joined.iter().map(|r| (r.first, r.pieces)).collect::<Vec<_>>(), [(3, 5), (9, 1), (40, 3), (100, 1)]);
        assert!(joined.iter().all(|r| r.skew == 7));
        assert!(joined_piece_runs(Vec::new()).is_empty());
    }

    /// The offsets the compare's shader takes for a piece (`CARD_COMPARE`
    /// in host.rs), before it widens them to 16 bytes.
    fn shader_piece(span: &CardSpan, i: u32, piece_bytes: u32) -> (u32, u32) {
        let piece = span.first + i;
        let lo = piece * piece_bytes;
        let lo = if lo > span.skew { lo - span.skew } else { 0 };
        let hi = (piece + 1) * piece_bytes - span.skew;
        (lo.max(span.from), hi.min(span.to))
    }

    /// The pieces of a span cover it without gaps, and the shader's
    /// arithmetic names the same bytes as ours.
    #[test]
    fn the_shader_and_the_merge_cut_the_same_pieces() {
        for piece_bytes in [8 << 10, 16 << 10, 32 << 10, PIECE] {
            for start in [0usize, 4096, PIECE - 16, PIECE, 3 * PIECE + 0x1f00, 0xd_b790_df00] {
                let len = 5 * PIECE + 4096;
                for (from, to) in [(0, len), (0, 1), (16, PIECE), (PIECE - 4, PIECE + 4), (2 * PIECE, len), (12345, 4 * PIECE + 7)] {
                    let span = card_span_of(start, from, to, piece_bytes);
                    let mut at = from;
                    for i in 0..span.pieces {
                        let (lo, hi) = card_piece_of(start, len, &span, i, piece_bytes);
                        assert_eq!(lo, at, "{start:#x} {from} {to} piece {i}");
                        assert!(hi > lo && (start + lo) / PIECE == (start + hi - 1) / PIECE);
                        assert_eq!(shader_piece(&span, i, piece_bytes as u32), (lo as u32, hi as u32));
                        at = hi;
                    }
                    assert_eq!(at, to, "{start:#x} {from} {to}");
                }
            }
        }
    }

    /// Changed ranges are joined where they overlap or touch, and only there.
    /// What is fetched of a piece to hash it is what the shader hashes.
    #[test]
    fn a_piece_is_hashed_here_as_on_the_card() {
        for piece_bytes in [8 << 10, 16 << 10, 32 << 10, PIECE] {
            for start in [0usize, 0x10_0000, 0xd_5edb_c780, 0x12_3456_7008] {
                for size in [1usize << 16, 5 << 16, 0x20_0000] {
                    let span = card_span_of(start, 0, size, piece_bytes);
                    for i in 0..span.pieces {
                        let (lo, hi) = shader_piece(&span, i, piece_bytes as u32);
                        let shader = (lo & !15, (hi + 15) & !15);
                        let here = card_hashed_of(start, size, (span.first + i) as usize, piece_bytes);
                        assert_eq!((here.0 as u32, here.1 as u32), shader, "start {start:#x} size {size:#x} piece {i}");
                    }
                }
            }
        }
    }

    #[test]
    fn ranges_join_where_they_touch() {
        assert_eq!(joined(vec![(8, 12), (0, 4), (4, 6), (10, 20), (30, 31)]), [(0, 6), (8, 20), (30, 31)]);
        assert!(joined(Vec::new()).is_empty());
    }
}

/// Whether the copy-back of what shaders wrote runs on a thread of its own,
/// beside the submitting thread and outside the submission lock
/// (`VICTORY_RELAY=1` or `2`; off by default; not with kept snapshots,
/// [`keeps`]). `crate::host::relay` says what it does; here it changes
/// what a copy keeps:
///
/// - the ranges shaders may be writing are counted per submission
///   ([`Flights`]): a range two flights declared stays closed to refreshes
///   until both have been copied back;
/// - the merge of what the card wrote never stores into memory the card
///   may be writing ([`merge_piece`]): what it learns goes into title
///   memory and into the copy's reference (the snapshot, or the CPU's side
///   of a copy in the card's memory), under that reference's lock;
/// - what goes up to a copy in the card's memory is numbered
///   ([`card_dirty`]), so that a merge can tell the title's bytes the card
///   had not received from bytes the card wrote.
pub(crate) fn relay() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // On by default (stage 2, `crate::host::relay_exact`); `VICTORY_RELAY=0`
    // turns it off, `=1` asks for the first stage.
    // The crate's own tests run without it unless they ask: several of
    // them look at title memory right after a submission, which the
    // relay's landing thread may still be writing.
    *ON.get_or_init(|| std::env::var("VICTORY_RELAY").map_or(!cfg!(test), |v| v == "1" || v == "2") && !keeps())
}

/// The submission being prepared (its number among those started): what
/// [`Shadow::writing`] counts a declared range for ([`Flights`]).
static PREPARED: AtomicU64 = AtomicU64::new(0);

/// A submission's preparing begins (`crate::host`, under the submission
/// lock).
pub(crate) fn preparing(number: u64) {
    PREPARED.store(number, Ordering::Relaxed);
}

/// With [`relay`]: the number of the last send of changed ranges to the
/// card (`crate::host`'s order of the queue) that every fetch still to be
/// merged came after. Notes of sends up to it are of no use any more.
static RELAY_FETCHED: AtomicU64 = AtomicU64::new(0);

/// A fetch sent after send `number` is the oldest one that may still be
/// merged ([`RELAY_FETCHED`]).
pub(crate) fn relay_fetched(number: u64) {
    RELAY_FETCHED.fetch_max(number, Ordering::AcqRel);
}

/// With [`relay`]: how many submissions that are not copied back yet
/// declared each range shaders may be writing (range, count, the last
/// submission that declared it).
///
/// Without it a range declared by two flights was one entry, and the end
/// of the first flight's copy-back removed it while the second was still
/// writing: the next refresh would have put title bytes over what the
/// second flight's shaders were writing.
#[derive(Default)]
struct Flights(std::collections::HashMap<(usize, usize), (u32, u64)>);

impl Flights {
    /// Submission `number` declares `range`: counted once for it, however
    /// often it declares it.
    fn declare(&mut self, range: (usize, usize), number: u64) {
        let f = self.0.entry(range).or_insert((0, number));
        if f.0 == 0 || f.1 != number {
            *f = (f.0 + 1, number);
        }
    }

    /// One submission that declared `ranges` (each once) is copied back:
    /// the ranges no other submission still holds, in order.
    fn done(&mut self, ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
        let mut free = Vec::new();
        for range in ranges {
            match self.0.get_mut(range) {
                Some(f) if f.0 > 1 => f.0 -= 1,
                Some(_) => {
                    self.0.remove(range);
                    free.push(*range);
                }
                // Not counted (declared before anything counted): free.
                None => free.push(*range),
            }
        }
        free.sort_unstable();
        free
    }
}

/// The relay's merge of a stretch of a copy ([`relay`]). `now` is what the
/// card's memory holds, read once; `held` is the copy's reference for the
/// stretch (its snapshot, or the CPU's side of a copy in the card's
/// memory): what the card's memory held when it was last looked at;
/// `title` is title memory as just read. Every byte the card changed
/// (`now` differs from `held`) goes into `title` and into `held`; every
/// other byte of both stays as it is, so a byte the title wrote and the
/// card did not keeps the title's value. Whether `title` changed.
///
/// Nothing is stored into `now`'s source: the card may be writing it for a
/// later flight at this moment, and a store there, even of the value just
/// read, could undo that write. (The merge of a waited-for submission
/// stores every byte of a differing stretch back into the copy.)
fn merge_piece(now: &[u8], held: &mut [u8], title: &mut [u8]) -> bool {
    let mut differs = 0u8;
    for ((n, h), t) in now.iter().zip(held.iter_mut()).zip(title.iter_mut()) {
        let wrote = if *n != *h { 0xffu8 } else { 0 };
        let merged = (*t & !wrote) | (*n & wrote);
        differs |= merged ^ *t;
        *t = merged;
        *h = (*h & !wrote) | (*n & wrote);
    }
    differs != 0
}

/// `[from, to)` without the ranges of `skip`, in order.
fn outside(from: usize, to: usize, mut skip: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    skip.sort_unstable();
    let mut out = Vec::new();
    let mut at = from;
    for (a, b) in skip {
        if b <= at {
            continue;
        }
        if a >= to {
            break;
        }
        if a > at {
            out.push((at, a));
        }
        at = at.max(b);
    }
    if at < to {
        out.push((at, to));
    }
    out
}

#[cfg(test)]
mod relay_tests {
    use super::{Flights, changed_runs, merge_piece, outside};

    /// A range two flights declared is free only when both are done, in
    /// either order; a submission that declares it many times counts once.
    #[test]
    fn a_range_stays_closed_until_every_flight_that_declared_it_is_done() {
        let (a, b) = ((0x1000, 0x2000), (0x1800, 0x3000));
        let mut flights = Flights::default();
        for _ in 0..3 {
            flights.declare(a, 7);
        }
        flights.declare(b, 7);
        flights.declare(a, 8);
        // Flight 7 lands: `a` is still flight 8's, `b` was only flight 7's.
        assert_eq!(flights.done(&[a, b]), vec![b]);
        // Declared again meanwhile by a third.
        flights.declare(a, 9);
        assert_eq!(flights.done(&[a]), vec![]);
        assert_eq!(flights.done(&[a]), vec![a]);
        assert!(flights.0.is_empty());
        // The later flight first: the same.
        flights.declare(a, 1);
        flights.declare(a, 2);
        assert_eq!(flights.done(&[a]), vec![]);
        assert_eq!(flights.done(&[a]), vec![a]);
        // A range never counted is free at once.
        assert_eq!(flights.done(&[b]), vec![b]);
    }

    /// The merge moves exactly the bytes the card changed, into title
    /// memory and into the reference, and stores nothing else.
    #[test]
    fn the_merge_stores_only_what_the_card_changed() {
        let held0: Vec<u8> = (0..200u32).map(|i| (i * 5 + 1) as u8).collect();
        let mut now = held0.clone();
        for at in [0usize, 3, 4, 5, 64, 199] {
            now[at] ^= 0x33;
        }
        // The title wrote other bytes meanwhile, and one the card wrote too.
        let mut title = held0.clone();
        for at in [1usize, 5, 100] {
            title[at] = 0xee;
        }
        let title0 = title.clone();
        let mut held = held0.clone();
        assert!(merge_piece(&now, &mut held, &mut title));
        for at in 0..200 {
            if now[at] != held0[at] {
                assert_eq!((title[at], held[at]), (now[at], now[at]), "the card's byte at {at}");
            } else {
                assert_eq!((title[at], held[at]), (title0[at], held0[at]), "untouched at {at}");
            }
        }
        // Again with nothing new: nothing changes and nothing is reported.
        let (title1, held1) = (title.clone(), held.clone());
        assert!(!merge_piece(&now, &mut held, &mut title));
        assert_eq!((title, held), (title1, held1));
    }

    #[test]
    fn ranges_are_cut_out() {
        assert_eq!(outside(10, 50, vec![]), vec![(10, 50)]);
        assert_eq!(outside(10, 50, vec![(0, 10), (50, 60)]), vec![(10, 50)]);
        assert_eq!(outside(10, 50, vec![(30, 35), (0, 12), (34, 40), (48, 99)]), vec![(12, 30), (40, 48)]);
        assert_eq!(outside(10, 50, vec![(0, 99)]), vec![]);
    }

    /// A model of a copy in the PC's memory under the relay: the card
    /// writes `copy` directly; `snap` is the snapshot; `title` is title
    /// memory. Flight A and flight B declare overlapping ranges and both
    /// are in the air; the title's CPU writes in between and its bytes are
    /// put in beside the flights' (`merge_under_writes`: into the copy and
    /// the snapshot); A lands while B is still writing; then B lands.
    #[test]
    fn two_flights_overlapping_ranges_and_a_cpu_write_in_between() {
        const N: usize = 64;
        let base: Vec<u8> = (0..N as u32).map(|i| i as u8).collect();
        let (mut copy, mut title) = (base.clone(), base.clone());
        // A declares [0, 40), B declares [24, 64): each byte's snapshot is
        // taken when the first range that holds it is declared.
        let (a, b) = ((0usize, 40usize), (24usize, 64usize));
        let mut snap = base.clone();
        // The card runs A: writes 4..12 and 30..34.
        for at in (4..12).chain(30..34) {
            copy[at] = 0xa0;
        }
        // The title's CPU writes 8..10 (over A's bytes), 20 and 50, after
        // A's refresh: the next submission's preparing finds them against
        // the snapshot and puts them in, into the copy and the snapshot.
        for at in [8usize, 9, 20, 50] {
            title[at] = 0x77;
        }
        for (at, n) in changed_runs(&title, &snap) {
            copy[at..at + n].copy_from_slice(&title[at..at + n]);
            snap[at..at + n].copy_from_slice(&title[at..at + n]);
        }
        // The card starts B: it has written 32..36 so far, over A's 32..34.
        for at in 32..36 {
            copy[at] = 0xb0;
        }
        // A lands (B still on the card): its range is merged. The copy is
        // read once and not written.
        let seen = copy.clone();
        {
            let mut t = title[a.0..a.1].to_vec();
            assert!(merge_piece(&seen[a.0..a.1], &mut snap[a.0..a.1], &mut t));
            title[a.0..a.1].copy_from_slice(&t);
        }
        assert_eq!(copy, seen, "the merge stores nothing into the copy");
        // A's bytes are in title memory, except where the title wrote
        // after A's shaders did (8, 9: the title's); B's first bytes came
        // along; nothing of B's range beyond A's was touched.
        for at in (4..8).chain(10..12).chain(30..32) {
            assert_eq!(title[at], 0xa0, "A's byte at {at}");
        }
        assert_eq!((title[8], title[9], title[20], title[50]), (0x77, 0x77, 0x77, 0x77));
        for at in 32..36 {
            assert_eq!(title[at], 0xb0, "B's byte so far at {at}");
        }
        // The card finishes B: 36..44.
        for at in 36..44 {
            copy[at] = 0xb1;
        }
        // The title's CPU writes 40 after B's shader did: found against
        // the snapshot at the next preparing, which is before B lands.
        title[40] = 0x55;
        for (at, n) in changed_runs(&title[b.0..b.1], &snap[b.0..b.1]) {
            let at = at + b.0;
            copy[at..at + n].copy_from_slice(&title[at..at + n]);
            snap[at..at + n].copy_from_slice(&title[at..at + n]);
        }
        // B lands.
        let seen = copy.clone();
        {
            let mut t = title[b.0..b.1].to_vec();
            assert!(merge_piece(&seen[b.0..b.1], &mut snap[b.0..b.1], &mut t));
            title[b.0..b.1].copy_from_slice(&t);
        }
        // B's results are there, never replaced by A's older ones.
        for at in 32..36 {
            assert_eq!(title[at], 0xb0);
        }
        for at in (36..40).chain(41..44) {
            assert_eq!(title[at], 0xb1, "B's byte at {at}");
        }
        assert_eq!(title[40], 0x55, "the title wrote it last");
        // In the declared ranges the copy, the snapshot and title memory
        // now agree byte for byte: nothing is left to hand back, and
        // nothing was lost.
        assert_eq!(copy[a.0..b.1], title[a.0..b.1]);
        assert_eq!(snap[a.0..b.1], title[a.0..b.1]);
        // A third merge finds nothing.
        let mut t = title.clone();
        assert!(!merge_piece(&copy, &mut snap, &mut t));
    }

    /// A model of a copy in the card's memory under the relay: `card` is
    /// the card's side, `cpu` the CPU's side, `title` title memory. The
    /// title's changed bytes go into the CPU's side at once and up to the
    /// card with a later send; pieces fetched before that send must not
    /// take the card's older bytes there for something the card wrote.
    #[test]
    fn title_bytes_not_yet_on_the_card_are_not_taken_for_shader_writes() {
        const N: usize = 48;
        let base: Vec<u8> = (0..N as u32).map(|i| (i + 100) as u8).collect();
        let (mut card, mut cpu, mut title) = (base.clone(), base.clone(), base.clone());
        // Flight A's shaders write 10..14 on the card.
        for at in 10..14 {
            card[at] = 0xa0;
        }
        // The title's CPU writes 12 (over A's) and 30; the preparing of
        // the next submission puts both into the CPU's side and notes them
        // to go up (send 5). They are not on the card yet.
        title[12] = 0x77;
        title[30] = 0x78;
        let mut noted = Vec::new();
        for (at, n) in changed_runs(&title, &cpu) {
            cpu[at..at + n].copy_from_slice(&title[at..at + n]);
            noted.push((at, at + n, 5u64));
        }
        // A's pieces are fetched after send 4, before send 5: the fetch
        // holds A's bytes and the card's old bytes at 12 and 30.
        let fetched = card.clone();
        let fetched_after = 4u64;
        // Send 5 goes up behind it.
        for &(a, b, _) in &noted {
            card[a..b].copy_from_slice(&cpu[a..b]);
        }
        // The merge leaves out what went up after the fetch.
        let skip: Vec<(usize, usize)> = noted.iter().filter(|s| s.2 > fetched_after).map(|s| (s.0, s.1)).collect();
        let mut changed = false;
        for (a, b) in outside(0, N, skip) {
            let mut t = title[a..b].to_vec();
            changed |= merge_piece(&fetched[a..b], &mut cpu[a..b], &mut t);
            title[a..b].copy_from_slice(&t);
        }
        assert!(changed);
        // A's bytes arrived; the title's two writes stand, in title memory
        // and on both sides of the copy.
        for at in [10usize, 11, 13] {
            assert_eq!((title[at], cpu[at]), (0xa0, 0xa0));
        }
        assert_eq!((title[12], cpu[12], card[12]), (0x77, 0x77, 0x77));
        assert_eq!((title[30], cpu[30], card[30]), (0x78, 0x78, 0x78));
        assert_eq!(card, cpu);
        assert_eq!(card, title);
        // Without the leaving out, the card's old byte at 30 would have
        // been taken for a shader write and put over the title's.
        let mut wrong_title = title.clone();
        let mut wrong_cpu = cpu.clone();
        merge_piece(&fetched, &mut wrong_cpu, &mut wrong_title);
        assert_eq!(wrong_title[30], base[30]);
    }
}

/// Snapshot memory kept for reuse (already touched, so no page faults).
static POOL: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

/// An empty buffer with room for `n` bytes, from the pool if it has one
/// of about that size: a small copy's snapshot took the 174 MB buffer kept
/// for the big heap's, which then got another, until eight of them were
/// reserved (1.4 GB in run 24).
fn pooled(n: usize) -> Vec<u8> {
    let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let most = n.saturating_mul(4).max(1 << 20);
    let fit = pool
        .iter()
        .enumerate()
        .filter(|(_, v)| v.capacity() >= n && v.capacity() <= most)
        .min_by_key(|(_, v)| v.capacity())
        .map(|(i, _)| i);
    let mut v = match fit {
        Some(i) => pool.swap_remove(i),
        None => Vec::with_capacity(n),
    };
    v.clear();
    v
}

/// How many snapshot buffers are kept (`VICTORY_SNAPSHOT_POOL`; `8`: as
/// before).
///
/// A frame gives some 330 ranges of copies in the PC's memory to shaders, and
/// most are of copies of their own; with two or three frames in the air eight
/// buffers were the eight largest, and every other snapshot was memory fresh
/// from the kernel and given back to it: 11 % of the submitting thread in the
/// opening (profile cpu-1: `NtAllocateVirtualMemory` under
/// [`Shadow::writing`]), and the page faults of filling it.
fn snapshots_kept() -> usize {
    static MOST: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| std::env::var("VICTORY_SNAPSHOT_POOL").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(1024))
}

/// Returns a snapshot buffer to the pool: at most [`snapshots_kept`] kept,
/// the largest, and of those the largest one and the next ones up to `KEPT`
/// bytes in all.
fn give_back(v: Vec<u8>) {
    const KEPT: usize = 512 << 20;
    let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
    pool.push(v);
    pool.sort_by_key(|v| std::cmp::Reverse(v.capacity()));
    let (mut kept, mut total) = (0, 0usize);
    for v in pool.iter().take(snapshots_kept()) {
        total = total.saturating_add(v.capacity());
        if kept > 0 && total > KEPT {
            break;
        }
        kept += 1;
    }
    // (Given back to the kernel without the lock: milliseconds.)
    let gone = pool.split_off(kept);
    drop(pool);
    drop(gone);
}

const NOT_WATCHED: u8 = 2;
/// Watched, not by the kernel but by the guards, when last asked about.
const GUARDED: u8 = 3;

// Fixed-size equality compiles to two SIMD comparisons on Windows x64.
// Only the first or last unequal chunk needs a byte-wise search.
const DIFF_CHUNK: usize = 32;

/// Where `a` and `b` first differ within their common length.
fn first_difference(a: &[u8], b: &[u8]) -> Option<usize> {
    let len = a.len().min(b.len());
    let (a_chunks, a_tail) = a[..len].as_chunks::<DIFF_CHUNK>();
    let (b_chunks, b_tail) = b[..len].as_chunks::<DIFF_CHUNK>();
    let (offset, a, b) = match a_chunks.iter().zip(b_chunks).position(|(x, y)| x != y) {
        Some(i) => (i * DIFF_CHUNK, &a_chunks[i][..], &b_chunks[i][..]),
        None => (len - a_tail.len(), a_tail, b_tail),
    };
    a.iter().zip(b).position(|(x, y)| x != y).map(|i| offset + i)
}

/// Where `a` and `b` last differ within their common length.
fn last_difference(a: &[u8], b: &[u8]) -> Option<usize> {
    let len = a.len().min(b.len());
    let (a_chunks, a_tail) = a[..len].as_chunks::<DIFF_CHUNK>();
    let (b_chunks, b_tail) = b[..len].as_chunks::<DIFF_CHUNK>();
    if let Some(i) = a_tail.iter().zip(b_tail).rposition(|(x, y)| x != y) {
        return Some(len - a_tail.len() + i);
    }
    let chunk = a_chunks.iter().zip(b_chunks).rposition(|(x, y)| x != y)?;
    a_chunks[chunk]
        .iter()
        .zip(&b_chunks[chunk])
        .rposition(|(x, y)| x != y)
        .map(|i| chunk * DIFF_CHUNK + i)
}

#[cfg(test)]
mod difference_tests {
    use super::{PIECE, Shadow, first_difference, last_difference};

    /// The chunk searches agree with a byte-wise scan across chunk boundaries.
    #[test]
    fn differences_are_found_as_byte_by_byte() {
        let base: Vec<u8> = (0..98u32).map(|i| (i * 7 + 3) as u8).collect();
        for len in [0, 1, 31, 32, 33, 63, 64, 65, 97] {
            let a = &base[1..1 + len];
            let same = a.to_vec();
            assert_eq!(first_difference(&same, a), None);
            assert_eq!(last_difference(&same, a), None);
            for at in 0..len {
                for other in at..len {
                    let mut b = a.to_vec();
                    b[at] ^= 0x80;
                    b[other] ^= 0x01;
                    let first = a.iter().zip(&b).position(|(x, y)| x != y);
                    let last = a.iter().zip(&b).rposition(|(x, y)| x != y);
                    assert_eq!(first_difference(a, &b), first, "{len} {at} {other}");
                    assert_eq!(last_difference(a, &b), last, "{len} {at} {other}");
                }
            }
        }
    }

    #[test]
    fn differences_ignore_bytes_past_the_shorter_slice() {
        let a = [0; 65];
        let mut b = [0; 67];
        b[65] = 1;
        assert_eq!(first_difference(&a, &b), None);
        assert_eq!(last_difference(&b, &a), None);
        b[32] = 1;
        b[64] = 1;
        assert_eq!(first_difference(&b, &a), Some(32));
        assert_eq!(last_difference(&a, &b), Some(64));
    }

    #[test]
    fn a_big_compare_keeps_the_first_misaligned_piece() {
        let len = 48 << 20;
        let skew = PIECE / 2;
        let before = vec![0; len];
        let mut after = before.clone();
        for at in [0, 100, skew, PIECE, 3 << 20, 20 << 20, 40 << 20, len - 1] {
            after[at] = 1;
        }
        let shadow = Shadow::unbacked(skew as u64, after.as_mut_ptr(), len as u64, false);
        let expected = vec![
            (0, skew),
            (skew, PIECE),
            ((3 << 20) - skew, PIECE),
            ((20 << 20) - skew, PIECE),
            ((40 << 20) - skew, PIECE),
            (len - skew, skew),
        ];
        assert_eq!(shadow.differing(0, len, &before), expected);
    }
}

/// The unit shader writes are looked for and put back in.
const PIECE: usize = 64 << 10;

/// Size of a piece compared on the GPU before readback. Pieces stay within
/// one 64 KiB title page so each landing job can still own that page.
pub(crate) fn card_piece_bytes() -> usize {
    static BYTES: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *BYTES.get_or_init(|| match std::env::var("VICTORY_CARD_COMPARE_KB").as_deref() {
        Ok("8") => 8 << 10,
        Ok("16") => 16 << 10,
        Ok("32") => 32 << 10,
        _ => PIECE,
    })
}

/// Calls `f` with `[from, to)` cut at multiples of [`PIECE`].
fn for_pieces_of(from: usize, to: usize, mut f: impl FnMut(usize, usize)) {
    let mut at = from;
    while at < to {
        let next = ((at / PIECE + 1) * PIECE).min(to);
        f(at, next);
        at = next;
    }
}

/// Copies `len` bytes, on several threads if they are many: a snapshot of
/// the world's big heap is 100-170 MB per submission, 2-4 GB a frame, and
/// one thread copies some 8 GB/s.
///
/// # Safety
/// Both ranges are valid for `len` bytes and do not overlap.
unsafe fn copy_wide(src: *const u8, dst: *mut u8, len: usize) {
    const PER_THREAD: usize = 16 << 20;
    let threads = (len / PER_THREAD).clamp(1, 6);
    if threads == 1 {
        // SAFETY: the caller's.
        unsafe { std::ptr::copy_nonoverlapping(src, dst, len) };
        return;
    }
    let (src, dst, each) = (src as usize, dst as usize, len.div_ceil(threads));
    std::thread::scope(|s| {
        for i in 0..threads {
            let at = (i * each).min(len);
            let n = each.min(len - at);
            s.spawn(move || {
                // SAFETY: a part of the caller's ranges.
                unsafe { std::ptr::copy_nonoverlapping((src + at) as *const u8, (dst + at) as *mut u8, n) };
            });
        }
    });
}

/// Whether the snapshots of a submission's shader-written ranges, and the
/// compare that finds what the shaders wrote, run on several threads
/// across ranges (`VICTORY_WIDE_BACK=1`; off by default).
///
/// Both ran range by range on the submitting thread, a range on several
/// threads only if it was 16 MiB or more. The ranges left on the CPU's side
/// since the big buffers went to the card are small and many: in run 86,
/// 7,024 declared ranges a frame, 375 MB of them compared after the card
/// ran in 563 pieces of work, none of 16 MiB: 51 ms a frame of snapshots
/// and 35 ms of comparing, one thread, bound by one core's memory speed.
///
/// With the switch a submission's snapshots are noted as it is prepared
/// and taken together when its refreshes are done, just before it goes to
/// the card ([`take_snapshots`]), and the compares of everything declared
/// run together after the card ([`find_all`]), both cut into pieces of
/// work of about 1 MiB for a few threads that are kept ([`wide`]). The
/// bytes taken and the bytes compared are the same ones: a range's bytes
/// cannot change between the moment it is declared and the end of the
/// preparing (a declared range is left alone by every refresh, the title's
/// own copies write title memory and not the copy, and the card runs the
/// lists only afterwards).
pub(crate) fn wide_back() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // On by default; `VICTORY_WIDE_BACK=0` turns it off.
    *ON.get_or_init(|| std::env::var_os("VICTORY_WIDE_BACK").is_none_or(|v| v != "0"))
}

type Job = Box<dyn FnOnce() + Send>;

/// Threads kept for [`wide`]: what they are to do, and the word that there
/// is something.
struct Workers {
    /// (The caller's tag beside each job: the address of its batch's count, for the serial-stages trace.)
    jobs: Mutex<std::collections::VecDeque<(usize, Job)>>,
    more: std::sync::Condvar,
    /// How many jobs there are, for [`spin`].
    there: std::sync::atomic::AtomicUsize,
}

/// Waits awake until `there` says so, `VICTORY_WIDE_SPIN` microseconds at
/// most (0, the default: not at all): asleep, a thread is woken in 50 us and
/// more, 95 times a frame.
fn spin(there: impl Fn() -> bool) {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let most = *MOST.get_or_init(|| std::env::var("VICTORY_WIDE_SPIN").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0));
    if most == 0 {
        return;
    }
    #[cfg(feature = "diagnostics")]
    if crate::ab::pick("VICTORY_WIDE_SPIN") == Some(false) {
        return;
    }
    let began = std::time::Instant::now();
    while !there() && (began.elapsed().as_micros() as u64) < most {
        for _ in 0..16 {
            std::hint::spin_loop();
        }
    }
}

/// Let a caller start one piece of its own batch before helping the queue.
fn wide_local_first() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_WIDE_LOCAL_FIRST") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_WIDE_LOCAL_FIRST"))
}

/// Helpers shared by submission preparation and copy-back (`VICTORY_WIDE_THREADS=2..24`).
fn wide_threads() -> usize {
    static COUNT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *COUNT.get_or_init(|| {
        std::env::var("VICTORY_WIDE_THREADS")
            .ok()
            .and_then(|value| value.trim().parse::<usize>().ok())
            .map_or_else(
                || std::thread::available_parallelism().map_or(4, |n| n.get() / 4).clamp(2, 6),
                |count| count.clamp(2, 24),
            )
    })
}

fn workers() -> &'static Workers {
    static WORKERS: std::sync::OnceLock<Workers> = std::sync::OnceLock::new();
    static STARTED: std::sync::Once = std::sync::Once::new();
    let workers = WORKERS.get_or_init(|| Workers {
        jobs: Mutex::new(std::collections::VecDeque::new()),
        more: std::sync::Condvar::new(),
        there: std::sync::atomic::AtomicUsize::new(0),
    });
    STARTED.call_once(|| {
        let helpers = wide_threads();
        tracing::info!(helpers, "shared refresh and copy-back helpers (VICTORY_WIDE_THREADS)");
        for i in 0..helpers {
            let _ = std::thread::Builder::new().name(format!("victory-wide-{i}")).spawn(move || {
                use windows_sys::Win32::System::Threading::{
                    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_NORMAL,
                };
                crate::cores::keep_helper_on_fast_cores("victory-wide");
                let raise_priority = crate::switch::on("VICTORY_WIDE_HELPER_PRIORITY");
                #[cfg(feature = "diagnostics")]
                let priority_arm = crate::ab::bit("VICTORY_WIDE_HELPER_PRIORITY");
                let mut raised = false;
                let workers = WORKERS.get().expect("made above");
                loop {
                    let job = {
                        // A little while awake first: the next work comes
                        // within microseconds more often than not.
                        spin(|| workers.there.load(Ordering::Acquire) > 0);
                        let mut jobs = workers.jobs.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if let Some(job) = jobs.pop_front() {
                                workers.there.fetch_sub(1, Ordering::AcqRel);
                                break job;
                            }
                            jobs = workers.more.wait(jobs).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    #[cfg(feature = "diagnostics")]
                    let (trace_t0, trace_c0) = crate::crittrace::begin_cycles();
                    let (tag, job) = job;
                    let _ = tag;
                    #[cfg(feature = "diagnostics")]
                    let raise_priority = priority_arm.map_or(raise_priority, crate::ab::on);
                    if raise_priority != raised {
                        let priority = if raise_priority { THREAD_PRIORITY_ABOVE_NORMAL } else { THREAD_PRIORITY_NORMAL };
                        // SAFETY: changes only this worker's priority.
                        let changed = unsafe { SetThreadPriority(GetCurrentThread(), priority) };
                        if changed == 0 {
                            tracing::warn!(error = %std::io::Error::last_os_error(), "refresh helper priority change failed");
                        }
                        raised = raise_priority;
                    }
                    let _working = crate::timeline::span("a job for another thread");
                    job();
                    // (Serial-stages trace) A helper's job, with its cycles and the caller's tag.
                    #[cfg(feature = "diagnostics")]
                    crate::crittrace::stretch_cycles(crate::crittrace::k::WIDE_JOB, trace_t0, trace_c0, tag as u64, 0);
                }
            });
        }
    });
    workers
}

/// Runs `jobs` on the kept threads and on this one, and returns when all
/// of them are done. The jobs copy and compare memory; they do not panic.
fn wide(jobs: Vec<Job>) {
    if jobs.len() < 2 {
        for job in jobs {
            job();
        }
        return;
    }
    let workers = workers();
    let _wide = crate::timeline::span("work spread over threads");
    let local_first = wide_local_first();
    // Helpers woken: one for each job beyond the one this thread takes
    // first, at most all of them. All were woken for every call (4 for 2
    // jobs), and those that found nothing went back to sleep; a helper busy
    // meanwhile looks at the queue before it sleeps again, and this thread
    // takes what nobody took.
    let wake = (jobs.len() - 1).min(wide_threads());
    let mut jobs = jobs.into_iter();
    // Keep this caller's first piece beside its own batch. A simultaneous
    // caller can have work queued ahead of ours, including on the relay.
    let local = if local_first { jobs.next() } else { None };
    let left = Arc::new(std::sync::atomic::AtomicUsize::new(jobs.len()));
    let tag = Arc::as_ptr(&left) as usize;
    let done = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    {
        let mut queue = workers.jobs.lock().unwrap_or_else(|e| e.into_inner());
        for job in jobs {
            let left = left.clone();
            let done = done.clone();
            workers.there.fetch_add(1, Ordering::AcqRel);
            queue.push_back((tag, Box::new(move || {
                job();
                if left.fetch_sub(1, Ordering::AcqRel) == 1 {
                    *done.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
                    done.1.notify_all();
                }
            })));
        }
    }
    if wake >= wide_threads() {
        workers.more.notify_all();
    } else {
        (0..wake).for_each(|_| workers.more.notify_one());
    }
    if let Some(job) = local {
        let _here = crate::timeline::span("work spread: a job of its own, run here");
        job();
    }
    // Once our batch finishes, let workers and the other caller finish
    // their jobs. The submit thread can continue sending its lists.
    while !local_first || left.load(Ordering::Acquire) != 0 {
        let job = workers.jobs.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
        match job {
            Some((theirs, job)) => {
                workers.there.fetch_sub(1, Ordering::AcqRel);
                // (Serial-stages trace) Whose job this thread runs: its own batch's, or another caller's.
                let _here = crate::timeline::span(if theirs == tag {
                    "work spread: a job of its own, run here"
                } else {
                    "work spread: another caller's job, run here"
                });
                job()
            }
            None => break,
        }
    }
    // (Round 24, `VICTORY_REFRESH_TAIL=1`) A front's refreshes: while jobs of ours run elsewhere, this thread runs what
    // is queued (the long refreshes' takes cut into parts, others' jobs) and does not sleep on the condition variable.
    if crate::round24::steals() {
        steal_until(workers, &left);
        return;
    }
    spin(|| left.load(Ordering::Acquire) == 0);
    if left.load(Ordering::Acquire) > 0 {
        let _waiting = crate::timeline::span("work spread: waiting for the helpers");
        let mut finished = done.0.lock().unwrap_or_else(|e| e.into_inner());
        while !*finished {
            finished = done.1.wait(finished).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// (Round 24, `VICTORY_REFRESH_TAIL=1`) Until `left` is 0: queued jobs run here; with none queued, a short spin, then
/// the processor given up for a moment, and the queue looked at again.
fn steal_until(workers: &Workers, left: &std::sync::atomic::AtomicUsize) {
    use crate::round24::{T_STOLEN, T_WAITS, T_WAIT_NS, count};
    let mut began = None;
    let mut idle = 0u32;
    while left.load(Ordering::Acquire) != 0 {
        let job = if workers.there.load(Ordering::Acquire) > 0 {
            workers.jobs.lock().unwrap_or_else(|e| e.into_inner()).pop_front().map(|(_, job)| job)
        } else {
            None
        };
        if let Some(job) = job {
            workers.there.fetch_sub(1, Ordering::AcqRel);
            count(T_STOLEN, 1);
            job();
            idle = 0;
            continue;
        }
        began.get_or_insert_with(std::time::Instant::now);
        idle = idle.saturating_add(1);
        if idle < 256 {
            for _ in 0..16 {
                std::hint::spin_loop();
            }
        } else {
            std::thread::yield_now();
        }
    }
    if let Some(began) = began {
        count(T_WAITS, 1);
        count(T_WAIT_NS, began.elapsed().as_nanos() as u64);
    }
}

/// [`wide`], for the host's own work on host copies (a submission's
/// refreshes, the merge of what shaders wrote to card copies).
pub(crate) fn wide_run(jobs: Vec<Box<dyn FnOnce() + Send>>) {
    wide(jobs);
}

/// Calls `work` with every number under `n`, on the kept threads and on
/// this one, the next number to whichever is free: for thousands of small
/// pieces of work, where a job each ([`wide`]) is mostly the jobs' queue.
pub(crate) fn wide_each(n: usize, work: impl Fn(usize) + Send + Sync + 'static) {
    let next = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let work = Arc::new(work);
    let threads = (wide_threads() + 1).min(n);
    let jobs = (0..threads)
        .map(|_| {
            let (next, work) = (next.clone(), work.clone());
            Box::new(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n {
                        break;
                    }
                    work(i);
                }
            }) as Job
        })
        .collect();
    wide(jobs);
}

/// About this many bytes to a piece of work for [`wide`].
const WIDE_JOB: usize = 1 << 20;

/// With [`wide_back`]: the snapshots noted while a submission is prepared
/// (from, to, bytes), taken by [`take_snapshots`].
static SNAPS: Mutex<Vec<(usize, usize, usize)>> = Mutex::new(Vec::new());

/// With [`wide_back`], when a submission's refreshes are done and before
/// its lists go to the card: takes the snapshots [`Shadow::writing`] noted.
/// Nothing to do without the switch.
pub(crate) fn take_snapshots() {
    let snaps = std::mem::take(&mut *SNAPS.lock().unwrap_or_else(|e| e.into_inner()));
    if snaps.is_empty() {
        return;
    }
    wide(copy_jobs(snaps));
}

/// `copies` (from, to, bytes) as pieces of work of about [`WIDE_JOB`]
/// bytes each: long ones cut, short ones together.
fn copy_jobs(copies: Vec<(usize, usize, usize)>) -> Vec<Job> {
    let mut jobs: Vec<Job> = Vec::new();
    let mut group: Vec<(usize, usize, usize)> = Vec::new();
    let mut bytes = 0;
    let flush = |group: &mut Vec<(usize, usize, usize)>, jobs: &mut Vec<Job>| {
        let group = std::mem::take(group);
        if !group.is_empty() {
            jobs.push(Box::new(move || {
                for (src, dst, len) in group {
                    // SAFETY: the caller's ranges: a host copy's mapping and
                    // its snapshot, which do not overlap.
                    unsafe { std::ptr::copy_nonoverlapping(src as *const u8, dst as *mut u8, len) };
                }
            }));
        }
    };
    for (src, dst, len) in copies {
        let mut at = 0;
        while at < len {
            let n = (WIDE_JOB - bytes).min(len - at);
            group.push((src + at, dst + at, n));
            at += n;
            bytes += n;
            if bytes >= WIDE_JOB {
                flush(&mut group, &mut jobs);
                bytes = 0;
            }
        }
    }
    flush(&mut group, &mut jobs);
    jobs
}

/// With [`wide_back`]: for each of `work` (a copy not in the card's memory
/// and a range `[address, end)` its shaders may have written, declared and
/// not yet done), the 64 KiB pieces that differ from the snapshot, as
/// [`Shadow::copy_back_with`] takes them; found on several threads.
pub(crate) fn find_all(work: &[(Arc<Shadow>, usize, usize)]) -> Vec<Vec<(usize, usize)>> {
    let scans = work
        .iter()
        .map(|(shadow, address, end)| {
            let (from, to) = shadow.inside(*address, end.saturating_sub(*address));
            // The snapshot's memory stays until the range is done with
            // (`copy_back_done`), which comes after this.
            match shadow.before.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                Some(before) => (shadow.data as usize, before.as_ptr() as usize, shadow.start as usize, from, to),
                None => (0, 0, 0, 0, 0),
            }
        })
        .collect();
    find_pieces(scans)
}

/// For each of `scans` (where a copy's bytes are, where its snapshot's
/// are, the title address the copy starts at, offsets from and to): the
/// 64 KiB pieces (cut at multiples of 64 KiB of title memory, as
/// [`Shadow::differing`] cuts them) of `[from, to)` whose bytes differ, as
/// (offset, bytes) in order. On several threads ([`wide`]), in pieces of
/// work of about [`WIDE_JOB`] bytes that hold whole pieces.
fn find_pieces(scans: Vec<(usize, usize, usize, usize, usize)>) -> Vec<Vec<(usize, usize)>> {
    // What a job finds: (which scan, its place among that scan's jobs, the
    // pieces).
    type Found = Vec<(usize, usize, Vec<(usize, usize)>)>;
    // A job's part of a scan: the scan, then which and place.
    type Part = (usize, usize, usize, usize, usize, usize, usize);
    let found: Arc<Mutex<Found>> = Arc::default();
    let mut jobs: Vec<Job> = Vec::new();
    let mut group: Vec<Part> = Vec::new();
    let mut bytes = 0;
    let flush = |group: &mut Vec<Part>, jobs: &mut Vec<Job>| {
        let group = std::mem::take(group);
        if group.is_empty() {
            return;
        }
        let found = found.clone();
        jobs.push(Box::new(move || {
            let mut mine: Found = Vec::with_capacity(group.len());
            for (data, before, start, from, to, which, place) in group {
                let mut pieces = Vec::new();
                let mut at = from;
                while at < to {
                    let n = (PIECE - (start + at) % PIECE).min(to - at);
                    // SAFETY: inside the copy's mapping and its snapshot
                    // (which holds the copy's bytes at the copy's offsets);
                    // nothing writes either while a submission's results
                    // are compared.
                    let (now, old) = unsafe {
                        (
                            std::slice::from_raw_parts((data + at) as *const u8, n),
                            std::slice::from_raw_parts((before + at) as *const u8, n),
                        )
                    };
                    if now != old {
                        pieces.push((at, n));
                    }
                    at += n;
                }
                mine.push((which, place, pieces));
            }
            found.lock().unwrap_or_else(|e| e.into_inner()).extend(mine);
        }));
    };
    let count = scans.len();
    for (which, (data, before, start, from, to)) in scans.into_iter().enumerate() {
        let (mut at, mut place) = (from, 0);
        while at < to {
            // Cut where pieces end, so that every job sees whole pieces.
            let room = (WIDE_JOB - bytes).max(PIECE);
            let mut next = (at + room).min(to);
            if next < to {
                next -= (start + next) % PIECE;
                if next <= at {
                    next = (at + PIECE - (start + at) % PIECE).min(to);
                }
            }
            group.push((data, before, start, at, next, which, place));
            bytes += next - at;
            place += 1;
            at = next;
            if bytes >= WIDE_JOB {
                flush(&mut group, &mut jobs);
                bytes = 0;
            }
        }
    }
    flush(&mut group, &mut jobs);
    wide(jobs);
    let mut found = std::mem::take(&mut *found.lock().unwrap_or_else(|e| e.into_inner()));
    found.sort_unstable_by_key(|f| (f.0, f.1));
    let mut out = vec![Vec::new(); count];
    for (which, _, pieces) in found {
        out[which].extend(pieces);
    }
    out
}

/// Since the last frame-rate line, of the shader-written ranges looked for
/// on the CPU (copies not in the card's memory): bytes snapshotted in
/// windows outside buffers and in title buffers' copies; bytes compared in
/// windows, in buffers' copies, and of those in copies of 1 MiB or more;
/// ranges compared in windows and in buffers' copies.
static BACK_CLASS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];

/// For the frame-rate line: where the CPU's search for shader writes goes
/// (per frame). A copy of a title buffer can go to the card's memory,
/// where the card does the search (`VICTORY_CARD_BUFFERS_MIN_MB`); a
/// window outside buffers cannot as the code stands.
pub(crate) fn back_line(frames: f64) {
    #[cfg(feature = "diagnostics")]
    dirty_mask::report();
    if under_fused() {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let now = MERGED_FUSED.load(Ordering::Relaxed);
        let was = LAST.swap(now, Ordering::Relaxed);
        tracing::info!(
            "title bytes under flights compared and put in in one pass (VICTORY_UNDER_FUSED=1): {:.1} pages a frame",
            (now - was) as f64 / frames
        );
    }
    let c: Vec<f64> = BACK_CLASS.iter().map(|c| c.swap(0, Ordering::Relaxed) as f64 / frames).collect();
    if c.iter().all(|&v| v == 0.0) {
        return;
    }
    let mb = |v: f64| v / (1 << 20) as f64;
    tracing::info!(
        "shader writes looked for on the CPU per frame: {:.1} MB compared in {:.0} ranges of windows outside buffers ({:.1} MB \
         snapshotted), {:.1} MB in {:.0} ranges of title buffers' copies ({:.1} MB snapshotted), of them {:.1} MB in copies \
         of 1 MiB or more (VICTORY_CARD_BUFFERS_MIN_MB=1 would have the card look there)",
        mb(c[2]),
        c[5],
        mb(c[0]),
        mb(c[3]),
        c[6],
        mb(c[1]),
        mb(c[4]),
    );
}

#[cfg(test)]
mod wide_tests {
    use super::{Job, PIECE, WIDE_JOB, copy_jobs, find_pieces, wide};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Every job runs once, however many there are, and `wide` returns
    /// only when all have.
    #[test]
    fn all_jobs_run_before_wide_returns() {
        for n in [0usize, 1, 2, 7, 300] {
            let ran = Arc::new(AtomicUsize::new(0));
            let jobs: Vec<Job> = (0..n)
                .map(|i| {
                    let ran = ran.clone();
                    Box::new(move || {
                        ran.fetch_add(i + 1, Ordering::Relaxed);
                    }) as Job
                })
                .collect();
            wide(jobs);
            assert_eq!(ran.load(Ordering::Relaxed), n * (n + 1) / 2, "{n} jobs");
        }
    }

    /// Copies cut into jobs copy every byte once: long ones, short ones
    /// and empty ones.
    #[test]
    fn copies_cut_into_jobs_copy_the_same_bytes() {
        let len = 3 * WIDE_JOB + 12345;
        let src: Vec<u8> = (0..len).map(|i| (i * 31 + i / 977) as u8).collect();
        let mut dst = vec![0u8; len];
        let (s, d) = (src.as_ptr() as usize, dst.as_mut_ptr() as usize);
        // Ranges of the buffer, each to the same offsets of the other.
        let cuts = [0, 1, 1, 4096, 70_000, WIDE_JOB + 3, 2 * WIDE_JOB + 3, 2 * WIDE_JOB + 9, len];
        let copies: Vec<(usize, usize, usize)> = cuts.windows(2).map(|w| (s + w[0], d + w[0], w[1] - w[0])).collect();
        let jobs = copy_jobs(copies);
        assert!(jobs.len() >= 3);
        wide(jobs);
        assert!(src == dst);
    }

    /// The pieces found on several threads are the ones a walk piece by
    /// piece finds, for copies that start anywhere in a 64 KiB piece of
    /// title memory and ranges that start and end anywhere.
    #[test]
    fn pieces_found_wide_are_those_found_one_by_one() {
        let len = 5 * WIDE_JOB / 2 + 777;
        let old: Vec<u8> = (0..len).map(|i| (i * 7 + i / 513) as u8).collect();
        let mut now = old.clone();
        // Changes: single bytes at piece edges, a run across two pieces,
        // the last byte, and nothing in between.
        for at in [0usize, 1, PIECE - 1, PIECE, 3 * PIECE + 5, WIDE_JOB - 1, WIDE_JOB, WIDE_JOB + PIECE / 2, 2 * WIDE_JOB + 9, len - 1] {
            now[at] ^= 0x5a;
        }
        for byte in &mut now[9 * PIECE - 40..9 * PIECE + 40] {
            *byte ^= 0x01;
        }
        let (data, before) = (now.as_ptr() as usize, old.as_ptr() as usize);
        let mut scans = Vec::new();
        let mut wanted = Vec::new();
        for start in [0usize, 4096, PIECE - 16, 0xd_b790_df00] {
            for (from, to) in [(0, len), (0, 1), (1, 2), (PIECE - 1, PIECE + 1), (3 * PIECE, 3 * PIECE), (12345, len - 1), (WIDE_JOB - 3, 2 * WIDE_JOB + 10)] {
                scans.push((data, before, start, from, to));
                let mut pieces = Vec::new();
                let mut at = from;
                while at < to {
                    let n = (PIECE - (start + at) % PIECE).min(to - at);
                    if now[at..at + n] != old[at..at + n] {
                        pieces.push((at, n));
                    }
                    at += n;
                }
                wanted.push(pieces);
            }
        }
        // A scan of nothing (a range whose snapshot is gone).
        scans.push((0, 0, 0, 0, 0));
        wanted.push(Vec::new());
        assert_eq!(find_pieces(scans), wanted);
    }
}

/// What [`Shadow::copy_back`] does with a piece that differs from the
/// snapshot: `host` is the copy's bytes there, `old` the snapshot's. From
/// the first byte that differs to the last, title memory is read into
/// `title` (scratch, sized to that stretch) by `read` (the stretch's offset
/// in the piece, where to), the GPU's bytes are put in and `host` takes the
/// result. The stretch's offset in the piece and its length if that changed
/// title memory; none if nothing differs or title memory is not there.
/// `runs` takes the runs of the stretch (offsets into `title`, lengths)
/// whose bytes are the GPU's and differ from the title's as read: only
/// those are to be written, so a title write that lands between the read
/// and the write elsewhere in the stretch stays (upstream VIctory #2009).
/// `mask` is scratch.
fn back_piece(
    host: &mut [u8],
    old: &[u8],
    title: &mut Vec<u8>,
    mask: &mut Vec<u8>,
    runs: &mut Vec<(usize, usize)>,
    read: impl FnOnce(usize, &mut [u8]) -> bool,
) -> Option<(usize, usize)> {
    runs.clear();
    // From the first byte that differs to the last: title memory is read
    // and written there only (a shader that sets a few words of a piece
    // cost a read, a walk and a write of all 64 KiB of it).
    let first = first_difference(host, old)?;
    let last = last_difference(host, old).unwrap_or(first);
    let n = last + 1 - first;
    let (host, old) = (&mut host[first..=last], &old[first..=last]);
    title.clear();
    title.resize(n, 0);
    if !read(first, title) {
        return None;
    }
    // Title memory with the GPU's bytes put in; the copy takes the title's
    // bytes in turn.
    // Without a branch, so the loop runs many bytes at a time: the GPU's
    // byte where the copy's byte is not what it was before the submission
    // and the title left its byte as it was, else the title's. (With the
    // two searches above this was 44 ms a frame for 970 pieces.)
    // Where the shader and the title both changed a byte while the GPU ran,
    // the title's stays: the shader computed its byte from the copy's older
    // data (one cleared a bit of a record the title had already replaced,
    // and copying it back broke the title's object: an access violation
    // through 0xffffffff00000000; PalmVIDev e0b70476, VIctory f39c6c2).
    mask.clear();
    mask.resize(n, 0);
    let mut differs = 0u8;
    for (((t, h), o), m) in title.iter_mut().zip(host.iter_mut()).zip(old).zip(mask.iter_mut()) {
        let gpu = if (*h != *o) & (*t == *o) { 0xffu8 } else { 0 };
        let merged = (*t & !gpu) | (*h & gpu);
        *m = merged ^ *t;
        differs |= *m;
        *t = merged;
        *h = merged;
    }
    if differs == 0 {
        return None;
    }
    let mut i = 0;
    while i < n {
        while i < n && mask[i] == 0 {
            i += 1;
        }
        let start = i;
        while i < n && mask[i] != 0 {
            i += 1;
        }
        if i > start {
            runs.push((start, i - start));
        }
    }
    Some((first, n))
}

/// Since the last frame-rate line, of [`Shadow::merge_under_writes`]: pages
/// compared, changed runs put in, and their bytes.
static MERGED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// Why [`Shadow::merge_under_writes`] last left the caller to wait.
static STALE_WHY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn note_stale(why: usize) {
    STALE_WHY.store(why, Ordering::Relaxed);
}

/// [`STALE_WHY`] in words (diagnostics).
#[cfg(feature = "diagnostics")]
pub(crate) fn stale_why() -> &'static str {
    const WHY: [&str; 4] = [
        "the memory is not watched",
        "the journal does not say what was written",
        "more changed runs than a submission sends up",
        "no snapshot",
    ];
    WHY[STALE_WHY.load(Ordering::Relaxed).min(3)]
}

/// [`MERGED`], taken.
pub(crate) fn merged_stats() -> [u64; 3] {
    [0, 1, 2].map(|i| MERGED[i].swap(0, Ordering::Relaxed))
}

/// The runs of bytes where `now` differs from `was` (of one length), as
/// (offset, bytes) in order: every differing byte is in a run and no equal
/// byte is.
fn changed_runs(now: &[u8], was: &[u8]) -> Vec<(usize, usize)> {
    let n = now.len().min(was.len());
    let mut runs = Vec::new();
    let mut i = 0;
    while i < n {
        // Equal bytes, many at a time while they last (a page looked at
        // under a flight's writes hardly ever differs at all).
        while i + 512 <= n && now[i..i + 512] == was[i..i + 512] {
            i += 512;
        }
        while i + 8 <= n && now[i..i + 8] == was[i..i + 8] {
            i += 8;
        }
        while i < n && now[i] == was[i] {
            i += 1;
        }
        if i >= n {
            break;
        }
        let first = i;
        while i < n && now[i] != was[i] {
            i += 1;
        }
        runs.push((first, i - first));
    }
    runs
}

/// The kernel's page.
const KERNEL_PAGE: usize = 4096;

/// Whether a refresh looks if what counts as written is only what a landing
/// put there, and then sends nothing of it up (`VICTORY_LAND_ECHO=0`: it copies
/// and sends it, as before).
///
/// What shaders wrote comes down, goes into title memory and into the CPU's
/// side of the copy alike. In memory the kernel watches that is a write like
/// any other (it cannot be told as the guards' blocks can, `crate::land`), and
/// the next refresh of it copied the pages and sent them up again: in the dorm
/// 14.4 MB a frame of one copy of 90 MB whose 263 pieces were all fetched and
/// all sent, 28 of 72 MB over the bus in all (run submit-2). Only pages a
/// landing was noted in are compared, 4 KiB at a time: a page that is not the
/// same goes up whole, as before, and so does every other.
fn land_echo() -> bool {
    crate::toggled!("VICTORY_LAND_ECHO")
}

/// Since the last frame-rate line: bytes found to be a landing's alone, and
/// bytes a landing was noted in that were the title's too.
pub(crate) static ECHO: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Title memory the title asked for write-combined (the console's 0x400
/// protection bit), as `[start, end)` ([`title_memory_write_combined`]).
static WRITE_COMBINED: RwLock<Vec<(u64, u64)>> = RwLock::new(Vec::new());

/// The title asked for `[at, at + len)` write-combined: its CPU writes the
/// memory and does not read it (reads of such memory are uncached on the
/// console, the GDK's read-back memory is cacheable).
pub fn title_memory_write_combined(at: usize, len: usize) {
    if len == 0 {
        return;
    }
    let mut all = WRITE_COMBINED.write().unwrap_or_else(|e| e.into_inner());
    all.push((at as u64, (at + len) as u64));
}

/// The title let go of `[at, at + len)` (`len` 0: of the allocation at `at`):
/// write-combined regions in it are forgotten.
pub(crate) fn write_combined_freed(at: usize, len: usize) {
    let (at, end) = (at as u64, at.saturating_add(len) as u64);
    let mut all = WRITE_COMBINED.write().unwrap_or_else(|e| e.into_inner());
    all.retain(|&(from, to)| {
        if len == 0 {
            from != at
        } else {
            to <= at || from >= end
        }
    });
}

/// Whether all of `[start, start + len)` lies in write-combined title memory
/// (in one region the title asked for so: regions are hundreds of MB to GB).
fn is_write_combined(start: u64, len: u64) -> bool {
    let all = WRITE_COMBINED.read().unwrap_or_else(|e| e.into_inner());
    all.iter()
        .any(|&(from, to)| from <= start && start + len <= to)
}

/// Whether what shaders write into copies in the card's memory of
/// write-combined title memory stays on the card and is not compared,
/// fetched and merged into title memory (`VICTORY_WC_NO_BACK=1`; off by
/// default: an experiment).
///
/// The write-back of shader writes (`Shadow::gpu_writes`: hashes after
/// sends, compare passes after the lists, fetches of the pieces that differ
/// and their merge into title memory) keeps title memory the newest for the
/// title's CPU. Of what the gameplay frame compared (log
/// coolfox-20261126-184458), seven of the eight largest ranges, about 360 of
/// 730 MB a frame, lie in the title's write-combined memory (protection
/// 0x2404: 2.2 and 3.2 GB), and 36 MB a frame of it came back.
///
/// What it risks, and why it may hold:
/// - The title's CPU reading what shaders wrote there reads older bytes.
///   Write-combined memory is what the CPU writes and the GPU reads; read
///   back it is uncached on the console too, and results the CPU reads go
///   to cacheable memory.
/// - A page the CPU writes goes up whole from title memory (as before) and
///   so takes back what shaders wrote in the same 4 KiB page since: mixed
///   pages lose the shaders' bytes (with the write-back they were in title
///   memory). Not the dwords alone (`send_changed`): the title writing a
///   value it wrote before (a counter set to 0 again) would not go up.
/// - Another host copy of the same bytes (a texture placed there) does not
///   see what shaders wrote through title memory.
/// Whether the 170-180 MiB graphics buffer keeps its shader writes on the card
/// (`VICTORY_GRAPHICS_NO_BACK`; off by default; switchable live through `VICTORY_AB`).
fn graphics_no_back() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_GRAPHICS_NO_BACK") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_GRAPHICS_NO_BACK").is_some_and(|v| v == "1"))
}

/// Bytes of shader writes [`graphics_no_back`] left on the card, since the start.
static GRAPHICS_LEFT: AtomicU64 = AtomicU64::new(0);

fn wc_no_back() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WC_NO_BACK").is_some_and(|v| v == "1"))
}

/// The smallest copy whose shader writes [`wc_no_back`] leaves on the card,
/// in bytes (`VICTORY_WC_NO_BACK_MIN_KB`, 0 unset: all). With every copy
/// left, the 4070 SUPER's cutscenes went near black (run xd-wcnoback,
/// 2026-11-26: small results the title reads back, such as exposure, came
/// back stale) while most of the saving is in a few ranges of hundreds of MB.
fn wc_no_back_min() -> u64 {
    static MIN: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MIN.get_or_init(|| {
        std::env::var("VICTORY_WC_NO_BACK_MIN_KB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(0) * 1024
    })
}

/// Bytes shaders were declared to write in write-combined copies and that
/// were left on the card ([`wc_no_back`]), since the last frame-rate line.
pub(crate) static WC_LEFT: AtomicU64 = AtomicU64::new(0);

/// Whether a title buffer in write-combined memory gets one copy, in card
/// memory the CPU maps (`D3D12_HEAP_TYPE_GPU_UPLOAD`: a resizable BAR, this
/// PC's 4070 SUPER has a 16 GiB one) instead of two sides
/// (`VICTORY_WC_BAR=1`; off by default: an experiment).
///
/// Refreshes write title memory into the mapping through the bus (as they
/// write a CPU's side now); shaders read and write the card's memory; there
/// is no CPU's side, no send of what changed (a copy on the card before each
/// submission), no hashes and no compare, and what shaders write stays
/// there as with [`wc_no_back`], whose risks it takes: the CPU reading the
/// mapping would cross the bus a few bytes at a time, so nothing of ours
/// reads it for shader writes. A refresh writes whole pages, so a page the
/// title writes takes back what shaders wrote in it.
///
/// What it costs: the same card memory as the card's side of a copy with
/// two sides, counted with them ([`card_limits`]) and made only while a
/// fifth of the budget is free; the PC's memory of the CPU's side is saved.
/// Copies already made, or turned down for room, keep their two sides or
/// stay in the PC's memory.
fn wc_bar() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WC_BAR").is_some_and(|v| v == "1"))
}

/// A buffer of `size` bytes in card memory the CPU maps, for [`wc_bar`],
/// counted with the card sides of copies ([`card_limits`]).
fn wc_mapped_for(size: u64) -> Option<(ID3D12Resource, *mut u8)> {
    let (_, most) = card_limits();
    if size >= 1 << 30 {
        return None;
    }
    let host = host()?;
    if let Some([budget, used, ..]) = host.video_memory()
        && used + size > budget / 10 * 8
    {
        return None;
    }
    if CARD_BYTES[0].fetch_add(size, Ordering::Relaxed) + size > most {
        CARD_BYTES[0].fetch_sub(size, Ordering::Relaxed);
        return None;
    }
    let made = host.mapped_card_buffer(size, true);
    if made.is_none() {
        CARD_BYTES[0].fetch_sub(size, Ordering::Relaxed);
    }
    made
}

/// Whether a refresh of a copy in the card's memory takes, and sends up,
/// the dwords that title memory changed and no others
/// (`VICTORY_SEND_CHANGED=1`; off: the 64 KiB pages written since it last
/// took them, whole). Off since run tile1-0: the room lost its indirect light
/// and geometry exploded; run bis1-0, the same but for this, was right.
///
/// A page that counts as written is mostly not the title's doing, or not all
/// of it: a word the title wrote, and around it what shaders wrote and the
/// title never touched; or only what the relay put into title memory, which
/// the card and the CPU's side hold already ([`Shadow::card_merge_relay`]).
/// Sent up whole, such a page goes over whatever the card holds there that
/// did not come back yet, or never will (a write through a view nobody
/// declared): what stood on the card, newer, was gone.
///
/// What it rests on: the CPU's side is what the card's side was last known
/// to hold, for every range no shader may be writing (no refresh touches
/// the others). So a dword goes up only if title memory holds another value
/// of it than the CPU's side, which then holds it too; title memory is read
/// once, what is compared is what is stored and sent. Dwords, not bytes:
/// no shader writes less, and the title's bytes beside a changed one in its
/// dword are those the CPU's side holds.
///
/// A page never taken goes up whole as long as no shader's write was ever
/// declared for the copy. After that it is compared as any other: the CPU's
/// side and the card's began as zeros, both.
///
/// What it cannot know: that the title wrote a value over the same value.
/// Where a shader wrote in between, through a view nobody declared, the
/// shader's stays.
fn send_changed() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        #[cfg(feature = "diagnostics")]
        if crate::copystat::mode() != 0 {
            return false;
        }
        std::env::var_os("VICTORY_SEND_CHANGED").is_some_and(|v| v != "0")
    })
}

/// Since the last frame-rate line, of pages taken into copies in the
/// card's memory ([`send_changed`]): bytes compared, those of pages that
/// held the same, bytes to go up, and the runs they are.
static SEND: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// [`SEND`], taken.
#[cfg(feature = "diagnostics")]
pub(crate) fn send_stats() -> [u64; 4] {
    [0, 1, 2, 3].map(|i| SEND[i].swap(0, Ordering::Relaxed))
}

/// Whether what shaders wrote goes into title memory run by run
/// ([`put_changed`]; on by default, `VICTORY_EXACT_BACK=0` writes the whole
/// stretch from the first changed byte to the last, as before).
pub(crate) fn exact_back() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_EXACT_BACK").is_none_or(|v| v != "0"))
}

/// Since the last frame-rate line: pieces put back by [`put_changed`], the
/// writes they took, the bytes written, and the pieces whose runs were
/// joined over bytes that had not changed.
pub(crate) static PUT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// The dwords (of title memory from `at` on) where `merged` differs from
/// `title`, as (offset, bytes) in order, joined where at most `gap` bytes
/// lie between.
fn dword_runs(at: usize, title: &[u8], merged: &[u8], gap: usize) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (from, n) in changed_runs(merged, title) {
        // Shaders write dwords: the whole of each.
        let lo = ((at + from) & !3).max(at) - at;
        let hi = ((at + from + n + 3) & !3).min(at + title.len()) - at;
        match runs.last_mut() {
            Some((a, len)) if lo <= *a + *len + gap => *len = (*len).max(hi - *a),
            _ => runs.push((lo, hi - lo)),
        }
    }
    runs
}

/// [`dword_runs`] with no gap, the fast way where it can be: a frame compares
/// 12 MB this way and finds 80,000 runs.
fn word_runs(at: usize, title: &[u8], held: &[u8]) -> Vec<(usize, usize)> {
    #[cfg(target_arch = "x86_64")]
    if at % 4 == 0 && title.len() % 4 == 0 && title.len() == held.len() && std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has AVX2, and the lengths are the same.
        return unsafe { word_runs_avx2(title, held) };
    }
    dword_runs(at, title, held, 0)
}

/// # Safety
/// AVX2, and two slices of one length, whole words.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn word_runs_avx2(title: &[u8], held: &[u8]) -> Vec<(usize, usize)> {
    use std::arch::x86_64::*;
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut push = |from: usize, len: usize| match runs.last_mut() {
        Some((a, n)) if *a + *n == from => *n += len,
        _ => runs.push((from, len)),
    };
    let n = title.len();
    let mut i = 0;
    while i + 256 <= n {
        let mut differ = 0u64;
        for k in 0..8 {
            // SAFETY: inside both slices (`i + 256 <= n`).
            let same = unsafe {
                _mm256_cmpeq_epi32(
                    _mm256_loadu_si256(title.as_ptr().add(i + 32 * k).cast()),
                    _mm256_loadu_si256(held.as_ptr().add(i + 32 * k).cast()),
                )
            };
            differ |= u64::from(!_mm256_movemask_ps(_mm256_castsi256_ps(same)) as u8) << (8 * k);
        }
        while differ != 0 {
            let first = differ.trailing_zeros();
            let count = (differ >> first).trailing_ones();
            push(i + 4 * first as usize, 4 * count as usize);
            if first + count >= 64 {
                break;
            }
            differ &= u64::MAX << (first + count);
        }
        i += 256;
    }
    while i + 4 <= n {
        if title[i..i + 4] != held[i..i + 4] {
            push(i, 4);
        }
        i += 4;
    }
    runs
}

/// (C3, from another-victory-fork 6f3ede5) `VICTORY_UNDER_FUSED=1`, default
/// off: [`Shadow::merge_under_writes`] puts the title's bytes into the CPU's
/// side of a copy in the card's memory as it compares, a block of 32 bytes
/// where one of its words differs (off: the runs are found first and copied
/// one by one afterwards, as before). The same bytes end up there: the words
/// of a block that do not differ are equal. Their session: 190,000 runs in
/// 400 pages a frame, each a copy of a few bytes of its own. Counter: the
/// "pages fused" count in [`MERGED_FUSED`].
fn under_fused() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_UNDER_FUSED") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_UNDER_FUSED").is_ok_and(|v| v.trim() == "1"))
}

/// Have page workers prepare exact dirty ranges for bulk insertion in page order.
fn under_bulk_runs() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_UNDER_BULK_RUNS") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_UNDER_BULK_RUNS"))
}

/// A page comparison returns strictly separated runs in increasing order. Only
/// the previous dirty tail can coalesce with their prefix. After the first
/// disjoint run, inserting the suffix together matches inserting it one by one,
/// even when the previous tail was at a higher address than this page.
fn append_page_ranges(dirty: &mut Vec<(usize, usize)>, ranges: &[(usize, usize)]) {
    let mut remaining = ranges;
    if let Some(last) = dirty.last_mut() {
        while let Some((&(from, to), rest)) = remaining.split_first() {
            if from > last.1 || to < last.0 {
                break;
            }
            last.0 = last.0.min(from);
            last.1 = last.1.max(to);
            remaining = rest;
        }
    }
    dirty.extend_from_slice(remaining);
}

/// Pages compared and put in in one pass ([`under_fused`]) since the start.
pub(crate) static MERGED_FUSED: AtomicU64 = AtomicU64::new(0);

/// [`word_runs`], and every 32-byte block of `held` in which a word differs
/// takes `title`'s bytes (the words of the tail that differ, one by one):
/// `held` is `title` afterwards.
fn word_runs_put(at: usize, title: &[u8], held: &mut [u8]) -> Vec<(usize, usize)> {
    #[cfg(target_arch = "x86_64")]
    if at % 4 == 0 && title.len() % 4 == 0 && title.len() == held.len() && std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has AVX2, and the lengths are the same.
        return unsafe { word_runs_put_avx2(title, held) };
    }
    let runs = dword_runs(at, title, held, 0);
    for &(r, m) in &runs {
        held[r..r + m].copy_from_slice(&title[r..r + m]);
    }
    runs
}

/// # Safety
/// AVX2, and two slices of one length, whole words.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn word_runs_put_avx2(title: &[u8], held: &mut [u8]) -> Vec<(usize, usize)> {
    use std::arch::x86_64::*;
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut push = |from: usize, len: usize| match runs.last_mut() {
        Some((a, n)) if *a + *n == from => *n += len,
        _ => runs.push((from, len)),
    };
    let n = title.len();
    let mut i = 0;
    while i + 256 <= n {
        let mut differ = 0u64;
        for k in 0..8 {
            let at = i + 32 * k;
            // SAFETY: inside both slices (`i + 256 <= n`).
            unsafe {
                let now = _mm256_loadu_si256(title.as_ptr().add(at).cast());
                let old = _mm256_loadu_si256(held.as_ptr().add(at).cast());
                let block = !_mm256_movemask_ps(_mm256_castsi256_ps(_mm256_cmpeq_epi32(now, old))) as u8;
                if block != 0 {
                    _mm256_storeu_si256(held.as_mut_ptr().add(at).cast(), now);
                }
                differ |= u64::from(block) << (8 * k);
            }
        }
        while differ != 0 {
            let first = differ.trailing_zeros();
            let count = (differ >> first).trailing_ones();
            push(i + 4 * first as usize, 4 * count as usize);
            if first + count >= 64 {
                break;
            }
            differ &= u64::MAX << (first + count);
        }
        i += 256;
    }
    while i + 4 <= n {
        if title[i..i + 4] != held[i..i + 4] {
            held[i..i + 4].copy_from_slice(&title[i..i + 4]);
            push(i, 4);
        }
        i += 4;
    }
    runs
}

/// Whether the pages of [`Shadow::merge_under_writes`] are compared on several
/// threads (`VICTORY_UNDER_WIDE=0`: on the submitting one).
fn under_wide() -> bool {
    crate::toggled!("VICTORY_UNDER_WIDE")
}

/// What shaders wrote goes into title memory from `at` on: `title` is what
/// was read there, `merged` the same with their bytes put in. Only the
/// dwords that differ are written. The whole stretch from the first changed
/// byte to the last was: between the read and the write the title's own
/// threads, or data streamed in, may have written the bytes between (a heap
/// holds what shaders write beside what the CPU does), and those writes were
/// undone. Beside running title threads (the relay) that is a piece of
/// memory going back in time now and then: runs pool1, blame1 and seriess2
/// ended in the title decoding garbage.
///
/// shortcut: a piece with very many runs has them joined over small gaps,
/// where the old race is left.
fn put_changed(at: usize, title: &[u8], merged: &[u8]) -> usize {
    let put = put_changed_noted(at, title, merged);
    // (Coder J, `VICTORY_KNOWN_WRITES`) Noted again once the bytes are in:
    // `watch::landing` notes before them.
    crate::knownwrites::landed(at, title.len());
    put
}

fn put_changed_noted(at: usize, title: &[u8], merged: &[u8]) -> usize {
    crate::watch::landing(at, title.len());
    if !exact_back() {
        crate::host::write_mapped(at as *mut u8, merged.as_ptr(), merged.len());
        return merged.len();
    }
    if crate::safecopy::on() {
        PUT[0].fetch_add(1, Ordering::Relaxed);
        PUT[2].fetch_add(merged.len() as u64, Ordering::Relaxed);
        let since = crate::watch::changes();
        // SAFETY: title memory; a page of it that is not there fails the
        // put, and the rest is put page by page.
        if unsafe { crate::safecopy::put_changed(at as *mut u8, title, merged) } {
            return merged.len();
        }
        let mut from = 0;
        while from < merged.len() {
            let n = (4096 - (at + from) % 4096).min(merged.len() - from);
            let (was, now) = (&title[from..from + n], &merged[from..from + n]);
            // SAFETY: as above.
            let put = || unsafe { crate::safecopy::put_changed((at + from) as *mut u8, was, now) };
            // A page that is away only while the runtime changes a mapping
            // beside it gets its bytes when that is done.
            if !put() && !crate::watch::again_after_change(since, put) {
                crate::watch::lost("what shaders wrote", at + from, n);
            }
            from += n;
        }
        return merged.len();
    }
    let mut runs = dword_runs(at, title, merged, 0);
    if runs.len() > 64 {
        runs = dword_runs(at, title, merged, 32);
        PUT[3].fetch_add(1, Ordering::Relaxed);
    }
    let mut written = 0;
    for &(from, n) in &runs {
        crate::host::write_mapped((at + from) as *mut u8, merged[from..].as_ptr(), n);
        written += n;
    }
    PUT[0].fetch_add(1, Ordering::Relaxed);
    PUT[1].fetch_add(runs.len() as u64, Ordering::Relaxed);
    PUT[2].fetch_add(written as u64, Ordering::Relaxed);
    written
}

/// (`VICTORY_LEDGER=1`, [`Shadow::take_told`]) Of `title`, title memory from
/// address `at`, against `held`: the 64-byte lines of the address that differ,
/// as (offset, bytes) runs joined across gaps of up to `gap` bytes. Equal
/// stretches are passed over a kilobyte line at a time. Coarser than
/// [`dword_runs`], and as right: every byte of a line put in is the title's.
/// (Round 20b) Runs (offset, length) of two lists, in order, joined where they meet or overlap.
fn merge_runs(mut runs: Vec<(usize, usize)>, forced: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    runs.extend(forced);
    runs.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(runs.len());
    for (o, n) in runs {
        match out.last_mut() {
            Some(last) if o <= last.0 + last.1 => last.1 = last.1.max(o + n - last.0),
            _ => out.push((o, n)),
        }
    }
    out
}

fn lines_changed(at: usize, held: &[u8], title: &[u8], gap: usize) -> Vec<(usize, usize)> {
    const LINE: usize = 64;
    const WIDE: usize = 1024;
    let n = title.len().min(held.len());
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < n {
        let wide = (((at + i) / WIDE + 1) * WIDE - at).min(n);
        if title[i..wide] == held[i..wide] {
            i = wide;
            continue;
        }
        while i < wide {
            let j = (((at + i) / LINE + 1) * LINE - at).min(wide);
            if title[i..j] != held[i..j] {
                match runs.last_mut() {
                    Some((a, len)) if i <= *a + *len + gap => *len = j - *a,
                    _ => runs.push((i, j - i)),
                }
            }
            i = j;
        }
    }
    runs
}

/// For `crate::land`'s measurement: a piece as [`Shadow::card_merge_relay`]
/// lands it without `VICTORY_LAND`: `n` bytes at `now`, `held` what the CPU's
/// side held, both the caller's alone.
#[cfg(test)]
pub(crate) fn land_as_before(start: usize, now: usize, held: usize, n: usize, title: &mut Vec<u8>) {
    // SAFETY: the caller's.
    let (gpu, held) = unsafe { (std::slice::from_raw_parts(now as *const u8, n), std::slice::from_raw_parts_mut(held as *mut u8, n)) };
    let Some(first) = first_difference(gpu, held) else {
        return;
    };
    let last = last_difference(gpu, held).unwrap_or(first);
    let n = last + 1 - first;
    title.clear();
    title.resize(n, 0);
    assert!(crate::host::read_into((start + first) as *const u8, title));
    let was = title.clone();
    if merge_piece(&gpu[first..=last], &mut held[first..=last], title) {
        put_changed(start + first, &was, title);
    }
}

#[cfg(test)]
mod merge_tests {
    use super::{PAGE, PIECE, back_piece, changed_runs, dword_runs, put_changed, word_runs, word_runs_put};

    #[test]
    fn bulk_page_ranges_preserve_the_dirty_queue() {
        let page = [(4, 8), (12, 20), (24, 28), (32, 40)];
        for count in 0..=page.len() {
            for from in 0..45 {
                for to in from + 1..46 {
                    let mut expected = vec![(80, 100), (from, to)];
                    let mut bulk = expected.clone();
                    for &(a, b) in &page[..count] {
                        let last = expected.last_mut().unwrap();
                        if a <= last.1 && b >= last.0 {
                            *last = (a.min(last.0), b.max(last.1));
                        } else {
                            expected.push((a, b));
                        }
                    }
                    super::append_page_ranges(&mut bulk, &page[..count]);
                    assert_eq!(bulk, expected);
                }
            }
        }
        let mut empty = Vec::new();
        super::append_page_ranges(&mut empty, &page);
        assert_eq!(empty.as_slice(), &page[..]);
    }

    /// (C3, from another-victory-fork 6f3ede5) The fused pass finds the same
    /// runs as [`word_runs`] and leaves the title's bytes in `held`.
    #[test]
    fn word_runs_put_finds_the_word_runs_and_puts_the_title_in() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for round in 0..300 {
            let n = [PAGE, 4096, 256, 260, 4, 0, 1000][round % 7];
            let held: Vec<u8> = (0..n).map(|_| next() as u8).collect();
            let mut title = held.clone();
            let changes = (next() % 600) as usize;
            for _ in 0..changes.min(n) {
                let at = (next() as usize) % n.max(1);
                let len = [1, 3, 4, 40, 300][(next() % 5) as usize].min(n - at);
                for b in &mut title[at..at + len] {
                    *b = b.wrapping_add(1 + (next() % 255) as u8);
                }
            }
            let want = word_runs(0, &title, &held);
            let mut merged = held.clone();
            let runs = word_runs_put(0, &title, &mut merged);
            assert_eq!(runs, want, "round {round}");
            assert_eq!(merged, title, "round {round}");
            assert!(runs.iter().filter(|r| r.1 > 256).count() <= n / 260 + 1, "round {round}");
        }
    }

    /// A piece put back takes the GPU's bytes where the copy changed and
    /// the title's everywhere else, reads and writes title memory only from
    /// the first change to the last, and its scratch holds that stretch and
    /// no more: not the 64 KiB per range it once was.
    #[test]
    fn a_piece_put_back_reads_only_its_stretch() {
        let old: Vec<u8> = (0..PIECE).map(|i| (i * 7 + i / 251) as u8).collect();
        // The title wrote 7 and 40,000 since the snapshot; the GPU wrote 5,
        // 9 and 40,000 (the GPU's byte wins where both wrote).
        let mut title_memory = old.clone();
        title_memory[7] ^= 0x11;
        title_memory[40_000] ^= 0x22;
        let mut host = old.clone();
        for at in [5, 9] {
            host[at] ^= 0x33;
        }
        let gpu = host.clone();
        let mut scratch = Vec::new();
        let (mut mask, mut runs) = (Vec::new(), Vec::new());
        let mut asked = None;
        let read = |first: usize, into: &mut [u8]| {
            asked = Some((first, into.len()));
            into.copy_from_slice(&title_memory[first..first + into.len()]);
            true
        };
        assert_eq!(back_piece(&mut host, &old, &mut scratch, &mut mask, &mut runs, read), Some((5, 5)));
        assert_eq!(asked, Some((5, 5)));
        let mut wanted = title_memory[5..10].to_vec();
        wanted[0] = gpu[5];
        wanted[4] = gpu[9];
        assert_eq!(scratch, wanted);
        assert_eq!(host[5..10], wanted);
        // Only the GPU's two bytes are written back (upstream #2009).
        assert_eq!(runs, [(0, 1), (4, 1)]);
        // The copy outside the stretch is left as it was.
        assert!(host[..5] == gpu[..5] && host[10..] == gpu[10..]);
        assert!(scratch.capacity() < PIECE / 2, "scratch of {} bytes for a stretch of 5", scratch.capacity());

        // Nothing differs: title memory is not read.
        let mut same = old.clone();
        assert_eq!(back_piece(&mut same, &old, &mut scratch, &mut mask, &mut runs, |_, _| unreachable!()), None);
        // Title memory not there: nothing to write, the copy unchanged.
        let mut host = gpu.clone();
        assert_eq!(back_piece(&mut host, &old, &mut scratch, &mut mask, &mut runs, |_, _| false), None);
        assert!(host == gpu);
        // The GPU wrote what the title holds already: nothing to write.
        let mut title_memory = old.clone();
        title_memory[5] = gpu[5];
        title_memory[9] = gpu[9];
        let mut host = gpu.clone();
        let read = |first: usize, into: &mut [u8]| {
            into.copy_from_slice(&title_memory[first..first + into.len()]);
            true
        };
        assert_eq!(back_piece(&mut host, &old, &mut scratch, &mut mask, &mut runs, read), None);
        // A whole piece changed: the scratch grows to it.
        let mut host: Vec<u8> = old.iter().map(|b| !b).collect();
        assert_eq!(back_piece(&mut host, &old, &mut scratch, &mut mask, &mut runs, |_, into| into.len() == PIECE), Some((0, PIECE)));
        assert_eq!(scratch.len(), PIECE);
    }

    /// A byte the shader and the title both changed while the GPU ran keeps
    /// the title's (the shader computed it from the copy's older data); a
    /// byte only the shader changed goes back, and only such bytes are in
    /// the runs to write (PalmVIDev e0b70476, upstream #2009).
    #[test]
    fn a_byte_both_changed_keeps_the_titles_and_only_gpu_bytes_are_written() {
        let old = vec![1u8, 2, 3, 4, 5, 6];
        let mut host = old.clone();
        host[1] = 20; // the GPU alone
        host[3] = 40; // both
        host[4] = 50; // the GPU alone
        let mut title_memory = old.clone();
        title_memory[3] = 44;
        title_memory[5] = 66; // the title alone
        let (mut scratch, mut mask, mut runs) = (Vec::new(), Vec::new(), Vec::new());
        let read = |first: usize, into: &mut [u8]| {
            into.copy_from_slice(&title_memory[first..first + into.len()]);
            true
        };
        assert_eq!(back_piece(&mut host, &old, &mut scratch, &mut mask, &mut runs, read), Some((1, 4)));
        assert_eq!(scratch, [20, 3, 44, 50], "the title's byte where both changed");
        assert_eq!(host[1..5], [20, 3, 44, 50], "the copy takes the result");
        assert_eq!(runs, [(0, 1), (3, 1)], "the GPU's bytes only");
    }


    /// What shaders wrote reaches a page that is away only while the runtime
    /// changes a mapping; a page that stays away loses it, and nothing else.
    #[test]
    fn a_put_waits_for_a_change_of_mapping() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_NOACCESS, PAGE_READWRITE, VirtualAlloc, VirtualFree,
        };
        // SAFETY: a reservation of ours, nothing of it committed.
        let at = unsafe { VirtualAlloc(std::ptr::null(), 1 << 16, MEM_RESERVE, PAGE_NOACCESS) } as usize;
        assert_ne!(at, 0);
        put_changed(at, &[0; 64], &[3; 64]);
        let (began, wait) = std::sync::mpsc::channel();
        let change = std::thread::spawn(move || {
            let _changing = crate::watch::title_memory_remapping();
            began.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(50));
            // SAFETY: the reservation's first page.
            assert!(!unsafe { VirtualAlloc(at as _, 4096, MEM_COMMIT, PAGE_READWRITE) }.is_null());
        });
        wait.recv().unwrap();
        put_changed(at, &[0; 64], &[1; 64]);
        change.join().unwrap();
        // SAFETY: committed by now.
        assert_eq!(unsafe { std::slice::from_raw_parts(at as *const u8, 64) }, [1; 64]);
        // SAFETY: our reservation.
        unsafe { VirtualFree(at as _, 0, MEM_RELEASE) };
    }

    /// Whole dwords around every changed byte and no other, whatever the
    /// alignment; small gaps joined only when asked.
    #[test]
    fn dword_runs_hold_the_dwords_that_changed() {
        let title: Vec<u8> = (0..200u32).map(|i| (i * 7 + 3) as u8).collect();
        for at in [0x1000usize, 0x1001, 0x1002, 0x1003] {
            for changes in [vec![0], vec![199], vec![5, 6], vec![8, 12, 40, 41, 43, 120]] {
                let mut merged = title.clone();
                for &c in &changes {
                    merged[c] ^= 0x55;
                }
                let runs = dword_runs(at, &title, &merged, 0);
                let held: Vec<usize> = runs.iter().flat_map(|&(a, n)| a..a + n).collect();
                let mut expect: Vec<usize> = (0..200).filter(|i| changes.iter().any(|c| (at + c) / 4 == (at + i) / 4)).collect();
                expect.dedup();
                assert_eq!(held, expect, "{at:#x} {changes:?}");
                let joined = dword_runs(at, &title, &merged, 32);
                assert!(joined.len() <= runs.len());
                assert!(runs.iter().all(|r| joined.iter().any(|j| j.0 <= r.0 && r.0 + r.1 <= j.0 + j.1)));
            }
        }
        assert!(dword_runs(0, &title, &title, 0).is_empty());
    }

    /// The runs hold exactly the bytes that differ: putting them into the
    /// old bytes gives the new ones, and no run holds an equal byte.
    /// What looking at a page that did not change costs, against the look
    /// eight bytes at a time that it was (a frame has some 250 of them, on
    /// the submitting thread). Run with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn runs_of_equal_pages() {
        let (a, b) = (vec![7u8; 64 << 10], vec![7u8; 64 << 10]);
        let eights = || {
            let (now, was) = (std::hint::black_box(&a), std::hint::black_box(&b));
            let mut i = 0;
            while i + 8 <= now.len() && now[i..i + 8] == was[i..i + 8] {
                i += 8;
            }
            std::hint::black_box(i);
        };
        let best = |f: &dyn Fn()| {
            (0..500)
                .map(|_| {
                    let t = std::time::Instant::now();
                    f();
                    t.elapsed().as_secs_f64() * 1e6
                })
                .fold(f64::MAX, f64::min)
        };
        let runs = || drop(std::hint::black_box(changed_runs(std::hint::black_box(&a), std::hint::black_box(&b))));
        println!("64 KiB that are the same: {:.1} us by eights, {:.1} us now", best(&eights), best(&runs));
    }

    #[test]
    fn word_runs_are_the_dword_runs() {
        let mut seed = 7u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed >> 8
        };
        for round in 0..200 {
            let n = 4 * (random() as usize % 400);
            let was: Vec<u8> = (0..n).map(|_| random() as u8).collect();
            let mut now = was.clone();
            for _ in 0..random() % 200 {
                if n == 0 {
                    break;
                }
                let at = random() as usize % n;
                let len = (random() as usize % 24).min(n - at);
                for b in &mut now[at..at + len] {
                    *b = random() as u8;
                }
            }
            assert_eq!(word_runs(0x1000, &now, &was), dword_runs(0x1000, &now, &was, 0), "round {round}");
        }
    }

    #[test]
    fn changed_runs_are_exactly_the_bytes_that_differ() {
        let was: Vec<u8> = (0..300u32).map(|i| (i * 13 + 5) as u8).collect();
        for changes in [vec![], vec![0], vec![299], vec![7, 8, 9], vec![7, 9], vec![15, 16, 17, 23, 24, 64, 65, 66, 67, 68, 69, 70, 71, 72, 298, 299]] {
            let mut now = was.clone();
            for &at in &changes {
                now[at] ^= 0x41;
            }
            let runs = changed_runs(&now, &was);
            let mut put = was.clone();
            let mut held = Vec::new();
            for &(at, n) in &runs {
                assert!(n > 0);
                put[at..at + n].copy_from_slice(&now[at..at + n]);
                held.extend(at..at + n);
            }
            assert_eq!(put, now, "{changes:?}");
            assert_eq!(held, changes, "{changes:?}");
            // Runs do not touch: two that did would be one.
            assert!(runs.windows(2).all(|w| w[0].0 + w[0].1 < w[1].0), "{changes:?}");
        }
        assert!(changed_runs(&[], &[]).is_empty());
    }
}

/// Host copies alive (also those only a list, a descriptor pass or a
/// snapshot still holds) and the bytes of title memory they copy.
static LIVE: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

impl Drop for Shadow {
    fn drop(&mut self) {
        // (Round 24) Its cell is bumped no more.
        if let Some(cell) = self.cc.get() {
            crate::round24::cell_gone(cell);
        }
        if self.place.is_some() {
            // Never counted with the copies (`Shadow::placed`).
            crate::inplace::gone(self.window, self.len);
            return;
        }
        LIVE[0].fetch_sub(1, Ordering::Relaxed);
        LIVE[1].fetch_sub(self.len, Ordering::Relaxed);
        if self.kept.get_mut().unwrap_or_else(|e| e.into_inner()).1 {
            KEPT_BYTES.fetch_sub(self.len, Ordering::Relaxed);
        }
        let window = self.window;
        if self.mapped && window {
            WINDOW_MAPPED_BYTES.fetch_sub(self.len, Ordering::Relaxed);
        } else if self.mapped {
            // A write-combined buffer's (`wc_bar`), counted with card sides.
            CARD_BYTES[0].fetch_sub(self.width(), Ordering::Relaxed);
        }
        if let Some(card) = &mut self.card {
            if window {
                WINDOW_CARD_BYTES.fetch_sub(card.size, Ordering::Relaxed);
            } else {
                CARD_BYTES[0].fetch_sub(card.size, Ordering::Relaxed);
            }
            if card.before.get_mut().unwrap_or_else(|e| e.into_inner()).is_some() {
                CARD_BYTES[1].fetch_sub(card_hash_bytes(card.size), Ordering::Relaxed);
            }
        }
    }
}

/// Whether a copy's snapshot is kept from one submission to the next and
/// only the pieces that changed in between are taken again
/// (`VICTORY_KEEP_SNAPSHOTS=1`; off by default).
///
/// A snapshot is the copy's bytes before a submission, to find what its
/// shaders wrote. Taken anew for every submission it is 1,050 MB of copying
/// a frame (72-86 ms in gameplay, runs 61 and 62) for buffers of which
/// 100 MB changed. Kept, a piece of it is taken again only after something
/// changed the copy there: a refresh from title memory ([`Shadow::copy`]),
/// shader writes found after a submission, or the bytes put back then
/// ([`Shadow::copy_back`]).
///
/// What it assumes, and why it is not on by default: that nothing else
/// writes a copy. A shader that writes a buffer through a view we did not
/// declare as written (we declare the unordered-access views of shaders
/// that can store) changes the copy unseen; with a fresh snapshot that
/// write is simply never put back, with a kept one it would be taken for a
/// write of a later submission and put back then, over whatever the title
/// wrote there since.
fn keeps() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_KEEP_SNAPSHOTS").is_some_and(|v| v == "1"))
}

/// Bytes of the snapshots kept, and the most that may be.
static KEPT_BYTES: AtomicU64 = AtomicU64::new(0);
/// `VICTORY_KEEP_SNAPSHOTS_MB`, 256 unless set (it was 768: run 80, with
/// kept snapshots beside copies in the card's memory, ran the PC out of
/// memory in 27 s; kept snapshots are the PC's memory, all of it resident).
fn kept_most() -> u64 {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| {
        std::env::var("VICTORY_KEEP_SNAPSHOTS_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(256) << 20
    })
}

/// The 64 KiB pieces, cut at multiples of 64 KiB of title memory, that
/// hold offsets `[from, to)` of a copy of memory from `start` on
/// (`from < to`); piece 0 holds offset 0.
fn pieces_of(start: usize, from: usize, to: usize, piece_bytes: usize) -> std::ops::Range<usize> {
    let first = start / piece_bytes;
    (start + from) / piece_bytes - first..(start + to - 1) / piece_bytes - first + 1
}

/// The offsets that piece `piece` holds of a copy of `len` bytes of memory
/// from `start` on.
fn piece_at(start: usize, len: usize, piece: usize, piece_bytes: usize) -> (usize, usize) {
    let first = start / piece_bytes;
    let lo = ((first + piece) * piece_bytes).saturating_sub(start);
    let hi = ((first + piece + 1) * piece_bytes - start).min(len);
    (lo, hi)
}

#[cfg(test)]
mod piece_tests {
    use super::{PIECE, piece_at, pieces_of};

    /// The pieces cover a copy without gaps, each cut where the compare
    /// cuts (at multiples of 64 KiB of title memory).
    #[test]
    fn pieces_cover_the_copy_as_the_compare_cuts_it() {
        for start in [0usize, 1, 4096, PIECE - 1, PIECE, PIECE + 77, 5 * PIECE + 12345] {
            for len in [1usize, 100, PIECE - 1, PIECE, PIECE + 1, 3 * PIECE + 500] {
                let count = pieces_of(start, 0, len, PIECE).end;
                let mut at = 0;
                for piece in 0..count {
                    let (lo, hi) = piece_at(start, len, piece, PIECE);
                    assert_eq!(lo, at, "{start} {len} {piece}");
                    // As `Shadow::differing` cuts: to the next multiple.
                    let n = (PIECE - (start + at) % PIECE).min(len - at);
                    assert_eq!(hi, at + n, "{start} {len} {piece}");
                    assert_eq!(pieces_of(start, lo, hi, PIECE), piece..piece + 1);
                    assert_eq!(pieces_of(start, hi - 1, hi, PIECE), piece..piece + 1);
                    at = hi;
                }
                assert_eq!(at, len, "{start} {len}");
                assert_eq!(pieces_of(start, 0, len, PIECE), 0..count);
            }
        }
    }
}

/// The pages of `[a, e)` (title addresses, `a < e`) that a copy whose
/// first page is `base` must take from title memory before it holds the
/// title's bytes: those it never took (`copied` 0), whether or not the
/// title wrote them since tracking began, and those `written` (as
/// `crate::watch::writes` gives it, by page in order) shows written after
/// the copy took them. As [`Shadow::copy_stale`] decides it.
///
/// [`Shadow::stale_under_writes`] and [`Shadow::merge_under_writes`] looked
/// at `written` alone, so a page of a range shaders may be writing that the
/// copy never took, and the title had not written lately, was neither
/// merged nor a reason to settle; the refresh leaves such ranges alone, and
/// shaders read zeros there (fxceless/victory-fork#206: missing geometry
/// with `VICTORY_LATE_WAIT`/`VICTORY_RELAY`).
fn stale_pages_in(base: usize, copied: &[u64], a: usize, e: usize, written: &[(usize, u64)]) -> Vec<usize> {
    (a / PAGE..e.div_ceil(PAGE))
        .filter(|&page| page >= base)
        .filter(|&page| match copied.get(page - base) {
            None => false,
            Some(0) => true,
            Some(&at) => written
                .binary_search_by_key(&page, |&(p, _)| p)
                .is_ok_and(|i| written[i].1 > at),
        })
        .collect()
}

/// `runs` (from, to, whether the copy held it before), cut in those of pages
/// held before (`pages`: page number and asking, in order) to the parts of
/// each page that were written since (`parts`: a bit for each 4 KiB).
fn by_parts(runs: Vec<(usize, usize, bool)>, pages: &[(usize, u64)], parts: &[u16]) -> Vec<(usize, usize, bool)> {
    const PART: usize = PAGE / 16;
    if parts.iter().all(|&p| p == u16::MAX) {
        return runs;
    }
    let mut out: Vec<(usize, usize, bool)> = Vec::with_capacity(runs.len() + pages.len());
    let mut pages = pages.iter().zip(parts).peekable();
    for (from, to, known) in runs {
        if !known {
            out.push((from, to, known));
            continue;
        }
        while let Some((&(page, _), &parts)) = pages.next_if(|((page, _), _)| page * PAGE < to) {
            for k in (0..16).filter(|k| parts >> k & 1 != 0) {
                let (a, b) = ((page * PAGE + k * PART).max(from), (page * PAGE + (k + 1) * PART).min(to));
                if a >= b {
                    continue;
                }
                match out.last_mut() {
                    Some((_, end, true)) if *end == a => *end = b,
                    _ => out.push((a, b, true)),
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod landing_tests {
    use super::{KERNEL_PAGE, Shadow};

    /// A page that only a landing wrote is not sent up again; one the title
    /// wrote too is, and so is every page no landing was noted in.
    #[test]
    fn what_a_landing_wrote_is_not_sent_up_again() {
        const PAGES: usize = 6;
        let room = vec![7u8; (PAGES + 1) * KERNEL_PAGE];
        let title = room.as_ptr() as usize;
        let title = title.next_multiple_of(KERNEL_PAGE);
        let mut side = vec![7u8; PAGES * KERNEL_PAGE];
        let copy = Shadow::unbacked(title as u64, side.as_mut_ptr(), side.len() as u64, true);
        let write = |page: usize| {
            // SAFETY: in `room`.
            unsafe { ((title + page * KERNEL_PAGE + 9) as *mut u8).write_volatile(8) }
        };
        let page = |from: usize, to: usize| (title + from * KERNEL_PAGE, title + to * KERNEL_PAGE);
        copy.note_landing(KERNEL_PAGE, 4 * KERNEL_PAGE);
        // Page 2: the title's too.
        write(2);
        let (from, to) = page(0, 6);
        copy.take_landed(from, to);
        let mut dirty = copy.take_dirty();
        dirty.sort_unstable();
        let part = |a: usize, b: usize| (a * KERNEL_PAGE, b * KERNEL_PAGE);
        assert_eq!(super::joined(dirty), [part(0, 1), part(2, 3), part(4, 6)]);
        assert_eq!(side[2 * KERNEL_PAGE + 9], 8);
        // Looked at: from here on as any other.
        let (from, to) = page(1, 2);
        copy.take_landed(from, to);
        assert_eq!(copy.take_dirty(), [part(1, 2)]);
        // In part: looked at again when the rest is.
        copy.note_landing(3 * KERNEL_PAGE, 3 * KERNEL_PAGE + 1);
        let (from, to) = page(3, 4);
        copy.take_landed(from, from + 100);
        copy.take_landed(from, to);
        assert_eq!(copy.take_dirty(), []);
        drop(room);
    }
}

#[cfg(test)]
mod parts_tests {
    use super::{PAGE, by_parts};

    #[test]
    fn runs_are_cut_to_the_parts_written() {
        const P: usize = PAGE / 16;
        let at = |page: usize, part: usize| page * PAGE + part * P;
        // Pages 10 and 11 again (from the middle of 10's part 1 on), 12
        // never taken, 14 again.
        let runs = vec![
            (at(10, 1) + 100, at(12, 0), true),
            (at(12, 0), at(13, 0), false),
            (at(14, 0), at(14, 9) + 7, true),
        ];
        let pages = [(10, 5), (11, 5), (14, 6)];
        assert_eq!(by_parts(runs.clone(), &pages, &[u16::MAX; 3]), runs);
        assert_eq!(
            by_parts(runs, &pages, &[0b1000_0000_0000_0011, 0b11, 0b10_0000_0000]),
            [
                (at(10, 1) + 100, at(10, 2), true),
                (at(10, 15), at(11, 2), true),
                (at(12, 0), at(13, 0), false),
                (at(14, 9), at(14, 9) + 7, true),
            ]
        );
    }
}

#[cfg(test)]
mod stale_tests {
    use super::*;

    #[test]
    fn pages_never_taken_are_stale_written_or_not() {
        let base = 0x100;
        let copied = [5, 0, 5, 5];
        let at = |page: usize| page * PAGE;
        // Page 0x101 was never taken; page 0x102 was written after it was
        // taken, page 0x103 before.
        let written = [(0x102, 6), (0x103, 4)];
        assert_eq!(stale_pages_in(base, &copied, at(0x100), at(0x104), &written), [0x101, 0x102]);
        // Part of a page counts as the page; pages outside the copy do not.
        assert_eq!(stale_pages_in(base, &copied, at(0x101) + 8, at(0x101) + 16, &[]), [0x101]);
        assert!(stale_pages_in(base, &copied, at(0x104), at(0x106), &[(0x104, 9)]).is_empty());
    }
}

/// Copies of windows outside buffers let go since the start, and their
/// bytes.
static LET_GO: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// (Fox port C) For the housekeeping line: windows alive (each once) and
/// their bytes.
pub(crate) fn windows_alive() -> [u64; 2] {
    let loose = LOOSE.read().unwrap_or_else(|e| e.into_inner());
    let mut seen = std::collections::HashSet::new();
    let bytes: u64 = loose.values().filter(|s| seen.insert(Arc::as_ptr(s) as usize)).map(|s| s.len).sum();
    [seen.len() as u64, bytes]
}

/// (Fox port C) For the housekeeping line: windows let go since the start
/// and their bytes.
pub(crate) fn windows_let_go() -> [u64; 2] {
    [LET_GO[0].load(Ordering::Relaxed), LET_GO[1].load(Ordering::Relaxed)]
}

/// For the memory line: the windows let go since the start and their
/// bytes, and of the bytes of the windows alive, how many lie between the
/// lowest and the highest address ever asked for in each.
#[cfg(feature = "diagnostics")]
pub(crate) fn windows() -> [u64; 3] {
    let asked: u64 = {
        let loose = LOOSE.write().unwrap_or_else(|e| e.into_inner());
        loose
            .values()
            .map(|s| {
                let low = s.asked[0].load(Ordering::Relaxed);
                let high = s.asked[1].load(Ordering::Relaxed);
                high.saturating_sub(low)
            })
            .sum()
    };
    [LET_GO[0].load(Ordering::Relaxed), LET_GO[1].load(Ordering::Relaxed), asked]
}

/// For the memory line, of the windows alive: the bytes of their pages
/// ever copied from title memory (the rest of each window is memory the
/// host zeroed and nothing read: what a window made no bigger than what is
/// read would not hold); the windows a descriptor slot shows and their
/// bytes (they stay until the title writes the slot again); the windows a
/// list or a pass over the heap holds and their bytes; the windows asked
/// for without a length (root views, which keep the 4 MiB grid) and their
/// bytes; and the window grid in bytes ([`window`]).
#[cfg(feature = "diagnostics")]
pub(crate) fn window_use() -> [u64; 8] {
    let mut out = [0u64; 8];
    let loose = LOOSE.write().unwrap_or_else(|e| e.into_inner());
    for s in loose.values() {
        let copied = s.copied.lock().unwrap_or_else(|e| e.into_inner());
        let pages = copied.iter().filter(|&&at| at != 0).count() as u64;
        out[0] += (pages * PAGE as u64).min(s.len);
        if crate::host::references(&s.buffer) > 1 {
            out[1] += 1;
            out[2] += s.len;
        }
        if Arc::strong_count(s) > 1 {
            out[3] += 1;
            out[4] += s.len;
        }
        if s.unsized_asks.load(Ordering::Relaxed) > 0 {
            out[5] += 1;
            out[6] += s.len;
        }
    }
    out[7] = window();
    out
}

/// Lets go of the copies of windows outside buffers that nothing names any
/// more. They were never freed, and the world's streaming keeps asking for
/// new ones: 648 windows (2.8 GB) when the cutscene began, 974 (4.3 GB)
/// eight minutes later (run 24). A window goes when
/// - only the table of windows holds its copy: no list not yet reset reads
///   or writes it, no pass over the heap keeps its range, no submission is
///   comparing it;
/// - only the copy holds its host buffer: no descriptor slot views it (a
///   slot keeps the buffer it views, `HostHeap::kept`), so no draw can read
///   it through a slot made earlier;
/// - nothing asked for it for `IDLE_MS` and `IDLE_FRAMES` frames.
///
/// The next read of that memory makes a new copy and copies the window
/// again. Called before a submission starts, by the thread that submits.
pub(crate) fn let_go_idle() {
    const IDLE_FRAMES: u64 = 4;
    // (Fox port C, `VICTORY_WINDOW_UNMAP`) Windows under memory the title
    // unmapped go first.
    let_go_unmapped();
    let gone: Vec<Arc<Shadow>> = {
        // Held from the look to the removal: `loose` hands a copy out
        // under the same lock, so none is handed out in between.
        let mut map = loose_write();
        if map.is_empty() {
            return;
        }
        let idle_ms = crate::host::ram_idle_ms(crate::host::available_physical_ram());
        // (Fox F, `VICTORY_WINDOW_COVERED=1`) Windows that lie wholly in
        // another alive one: no ask takes them again while it lives.
        let covered = if window_covered() && fine() { covered_windows(map.keys().copied()) } else { Default::default() };
        let idle: Vec<(u64, u64)> = map
            .iter()
            .filter(|(key, s)| {
                Arc::strong_count(s) == 1
                    && crate::host::long_ago(
                        s.used.load(Ordering::Relaxed),
                        // (A covered window `find` still names by its ask
                        // is made again: those used in the last second stay.)
                        if covered.contains(*key) { idle_ms.min(1000) } else { idle_ms },
                        IDLE_FRAMES,
                    )
                    && crate::host::references(&s.buffer) == 1
            })
            .map(|(key, _)| *key)
            .collect();
        COVERED_LET_GO.fetch_add(idle.iter().filter(|k| covered.contains(*k)).count() as u64, Ordering::Relaxed);
        idle.into_iter().filter_map(|key| map.remove(&key)).collect()
    };
    if !gone.is_empty() {
        let (went, bytes) = (gone.len(), gone.iter().map(|s| s.len).sum::<u64>());
        crate::host::trail(|| {
            format!("sweep: {went} host copies of windows of title memory let go ({} KiB), held by no list and no slot", bytes >> 10)
        });
    }
    for shadow in gone {
        LET_GO[0].fetch_add(1, Ordering::Relaxed);
        LET_GO[1].fetch_add(shadow.len, Ordering::Relaxed);
        // Nothing runs now and nothing names it: freed at once unless a
        // submission is running after all.
        crate::host::retire(shadow);
    }
}

/// (Fox F, memory audit item 3; `VICTORY_WINDOW_COVERED=1`, default off) With
/// finer windows or tails ([`fine`]), a window that lies wholly inside another
/// alive window goes at the next sweep once nothing holds it, not after the
/// idle time: an ask takes the longest window that holds its range
/// ([`holder`], [`longest_tail`]), so the covered one is never handed out
/// again while the other lives. Run-128 (1 MiB grid, tails): 2,966 MB of
/// windows over 1,982 MB of title memory.
pub(crate) fn window_covered() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WINDOW_COVERED").is_some_and(|v| v == "1"))
}

/// Windows let go as covered since the start ([`window_covered`]).
pub(crate) static COVERED_LET_GO: AtomicU64 = AtomicU64::new(0);

/// Of `windows` (start, bytes; in order), those wholly inside another that
/// an ask of theirs would take instead: one that begins in the same 4 MiB
/// cell at or below it ([`holder`] passes over those of a cell below), and
/// for one that ends where its cell ends (a tail, perhaps) one that ends
/// there too ([`longest_tail`] takes only those).
fn covered_windows(windows: impl Iterator<Item = (u64, u64)>) -> std::collections::HashSet<(u64, u64)> {
    let keys: Vec<(u64, u64)> = windows.collect();
    let mut out = std::collections::HashSet::new();
    // Of the earlier windows of the cell: the furthest end, and whether one
    // ends where the cell ends.
    let (mut cell_at, mut reach, mut tail) = (u64::MAX, 0u64, false);
    for (i, &(start, len)) in keys.iter().enumerate() {
        let (end, cell) = (start + len, start & !(WINDOW - 1));
        if cell != cell_at {
            (cell_at, reach, tail) = (cell, 0, false);
        }
        let cell_end = cell + WINDOW;
        let covered = if end == cell_end {
            tail
        } else {
            reach >= end || keys.get(i + 1).is_some_and(|&(s, _)| s == start)
        };
        if covered {
            out.insert((start, len));
        }
        reach = reach.max(end);
        tail |= end == cell_end;
    }
    out
}

/// (Fox port C, from victory-dev) Whether windows of title memory outside
/// buffers go at the next sweep once the title unmapped all memory under
/// them (`VICTORY_WINDOW_UNMAP=1`; default 0 = cool_fox's behaviour, only
/// by idle time; A/B candidate). Run-98 let 1,270 windows (6.5 GB) go this way; cool_fox
/// keeps them for the idle time (10 s here, 5 min on a PC with 12 GiB free)
/// whether or not anything is mapped under them.
pub(crate) fn window_unmap() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WINDOW_UNMAP").is_some_and(|v| v == "1"))
}

/// Title memory unmapped since the last sweep, kept as
/// `crate::resource::keep_exact` keeps it; and the windows found unmapped
/// that something still held, by key, looked at again at each sweep.
static WINDOW_UNMAPPED: Mutex<(Vec<(u64, u64)>, Vec<(u64, u64)>)> = Mutex::new((Vec::new(), Vec::new()));

/// The most windows looked at again ([`WINDOW_UNMAPPED`]'s second list).
const PENDING_MOST: usize = 1 << 14;

/// Windows let go because the title unmapped all memory under them, since
/// the start, and their bytes.
pub(crate) static UNMAP_LET_GO: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The runtime unmaps `[at, at + len)`: recorded for the next sweep
/// ([`let_go_unmapped`]); one lock, no walk.
pub(crate) fn note_window_unmapped(at: u64, len: u64) {
    if !window_unmap() || len == 0 {
        return;
    }
    let mut u = WINDOW_UNMAPPED.lock().unwrap_or_else(|e| e.into_inner());
    crate::resource::keep_exact(&mut u.0, at, len, 1024);
}

/// Of `keys` (start, bytes; sorted, none longer than `longest`) the windows
/// that share a byte with one of `ranges` (start, bytes).
fn windows_under(keys: &[(u64, u64)], ranges: &[(u64, u64)], longest: u64) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    for &(start, len) in ranges {
        let end = start.saturating_add(len);
        let from = keys.partition_point(|k| k.0 < start.saturating_sub(longest));
        out.extend(keys[from..].iter().take_while(|k| k.0 < end).filter(|k| k.0 + k.1 > start).copied());
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// [`window_unmap`]: lets go of the windows outside buffers under memory
/// the title unmapped of which no page is mapped now
/// (`crate::resource::mapped_now`), when nothing holds them (as
/// [`let_go_idle`] asks: only the table holds the copy, no slot views its
/// buffer), through `crate::host::retire`. A held window is looked at again
/// at the next sweep; one mapped again stays.
fn let_go_unmapped() {
    if !window_unmap() {
        return;
    }
    let (ranges, pending) = std::mem::take(&mut *WINDOW_UNMAPPED.lock().unwrap_or_else(|e| e.into_inner()));
    if ranges.is_empty() && pending.is_empty() {
        return;
    }
    let mut keys: Vec<(u64, u64)> = {
        let map = LOOSE.read().unwrap_or_else(|e| e.into_inner());
        let all: Vec<(u64, u64)> = map.iter().filter(|(_, s)| s.place.is_none()).map(|(key, _)| *key).collect();
        let longest = all.iter().map(|k| k.1).max().unwrap_or(0);
        let mut keys = windows_under(&all, &ranges, longest);
        keys.extend(pending.into_iter().filter(|key| map.contains_key(key)));
        keys
    };
    keys.sort_unstable();
    keys.dedup();
    let free = |s: &Arc<Shadow>| Arc::strong_count(s) == 1 && crate::host::references(&s.buffer) == 1;
    let mut gone: Vec<Arc<Shadow>> = Vec::new();
    let mut again: Vec<(u64, u64)> = Vec::new();
    for key in keys {
        // Out of the windows' lock: this takes the mapping hold (without
        // waiting) and the views' lock.
        match crate::resource::mapped_now(key.0, key.1) {
            Some(true) => continue,
            None => {
                again.push(key);
                continue;
            }
            Some(false) => {}
        }
        let mut map = loose_write();
        match map.get(&key).map(free) {
            Some(true) => gone.extend(map.remove(&key)),
            Some(false) => again.push(key),
            None => {}
        }
    }
    if !again.is_empty() {
        let mut u = WINDOW_UNMAPPED.lock().unwrap_or_else(|e| e.into_inner());
        u.1.extend(again);
        u.1.sort_unstable();
        u.1.dedup();
        u.1.truncate(PENDING_MOST);
    }
    if gone.is_empty() {
        return;
    }
    let bytes: u64 = gone.iter().map(|s| s.len).sum();
    UNMAP_LET_GO[0].fetch_add(gone.len() as u64, Ordering::Relaxed);
    UNMAP_LET_GO[1].fetch_add(bytes, Ordering::Relaxed);
    let went = gone.len();
    crate::host::trail(|| {
        format!("sweep: {went} host copies of windows of title memory let go ({} KiB): the title unmapped all memory under them", bytes >> 10)
    });
    for shadow in gone {
        LET_GO[0].fetch_add(1, Ordering::Relaxed);
        LET_GO[1].fetch_add(shadow.len, Ordering::Relaxed);
        crate::host::retire(shadow);
    }
}

/// For the memory line: host copies alive and their bytes, of them the
/// windows of memory outside buffers and their bytes, and the snapshot
/// buffers kept for reuse and the bytes they reserve.
#[cfg(feature = "diagnostics")]
pub(crate) fn memory() -> [u64; 6] {
    let (windows, window_bytes) = {
        let loose = LOOSE.write().unwrap_or_else(|e| e.into_inner());
        // Each copy once: a window may stand under several keys.
        let mut seen = std::collections::HashSet::new();
        let bytes: u64 = loose
            .values()
            .filter(|s| seen.insert(Arc::as_ptr(s) as usize))
            .map(|s| s.len)
            .sum();
        (seen.len() as u64, bytes)
    };
    let (kept, kept_bytes) = {
        let pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        (pool.len() as u64, pool.iter().map(|v| v.capacity() as u64).sum::<u64>())
    };
    [
        LIVE[0].load(Ordering::Relaxed),
        LIVE[1].load(Ordering::Relaxed),
        windows,
        window_bytes,
        kept,
        kept_bytes,
    ]
}

// SAFETY: D3D12 resources are free-threaded; `data` is a persistent mapping
// written only on the submitting thread.
unsafe impl Send for Shadow {}
// SAFETY: as above.
unsafe impl Sync for Shadow {}

impl Shadow {
    /// The host GPU address of a title address inside the buffer.
    pub(crate) fn gpu(&self, address: u64) -> u64 {
        self.gpu + (address - self.start)
    }

    /// The title memory the copy is of: its start and length.
    pub(crate) fn span(&self) -> (u64, u64) {
        (self.start, self.len)
    }

    /// The offset of a title address in the copy, if it lies in it.
    pub(crate) fn offset_in(&self, address: u64) -> Option<u64> {
        address.checked_sub(self.start).filter(|&at| at < self.len)
    }

    /// Bytes from a title address to the buffer's end.
    pub(crate) fn left(&self, address: u64) -> u64 {
        (self.start + self.len).saturating_sub(address)
    }

    /// Whether the memory behind the copy turned out not to be write-watched:
    /// every refresh then copies its whole range.
    pub(crate) fn unwatched(&self) -> bool {
        self.watched.load(Ordering::Relaxed) == NOT_WATCHED
    }

    /// Whether a submission asks the kernel about the copy's ranges ahead:
    /// not of memory that is not watched, nor of view memory, which the
    /// kernel would refuse (and with it the ranges asked about together).
    pub(crate) fn asked_ahead(&self) -> bool {
        let watched = self.watched.load(Ordering::Relaxed);
        watched != NOT_WATCHED && (watched != GUARDED || !crate::watch::light())
    }

    /// Whether the copy is view memory guarded by us (not asked of the kernel ahead).
    pub(crate) fn is_guarded(&self) -> bool {
        self.watched.load(Ordering::Relaxed) == GUARDED
    }

    /// The copy's own number (see the field).
    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    /// Whether it is no copy but title memory in place (`crate::inplace`).
    pub(crate) fn in_place(&self) -> bool {
        self.place.is_some()
    }

    /// The shader and the title CPU use the same physical section.
    pub(crate) fn graphics_shared(&self) -> bool {
        self.graphics_shared
    }

    /// Offset of a title address from the buffer's start.
    pub(crate) fn offset(&self, address: u64) -> u64 {
        self.card_offset(address - self.start) + self.place.as_ref().map_or(0, |place| place.1)
    }

    /// Offset in the GPU resource from an offset in this copy's CPU staging.
    pub(crate) fn card_offset(&self, offset: u64) -> u64 {
        self.card_bias + offset
    }

    pub(crate) fn shared_card(&self) -> bool {
        self.shared_card
    }

    /// Title memory `[start, start + len)` in place: `placed` is a buffer
    /// over it in a heap opened on it. Shaped as a copy so that everything
    /// that binds, views or keeps a copy works on it unchanged; what
    /// copies does nothing ([`Shadow::update`], [`Shadow::gpu_writes`]).
    fn placed(placed: crate::inplace::Placed, start: u64, len: u64, window: bool) -> Shadow {
        crate::host::demand::resolve(start as usize, len as usize, "new placed host copy");
        // (Round 28B) The in-place wc arena's one buffer keeps its own name.
        if !crate::wcinplace::contains(start as usize, len as usize) {
            crate::host::name(&placed.buffer, || format!("title memory {start:#x}+{len:#x} in place"));
        }
        let mut shadow = Shadow::new(placed.buffer, start as *mut u8, placed.gpu, start, len);
        // Not a copy: not counted with them, and nothing asks what the
        // title wrote there.
        LIVE[0].fetch_sub(1, Ordering::Relaxed);
        LIVE[1].fetch_sub(len, Ordering::Relaxed);
        *shadow.watched.get_mut() = NOT_WATCHED;
        shadow.window = window;
        shadow.place = Some((placed.heap, placed.bias));
        shadow
    }

    /// Brings `len` bytes at `address` up to date when `list` is submitted,
    /// and keeps the copy alive until the list is reset.
    pub(crate) fn refresh(self: &Arc<Self>, list: &HostList, address: u64, len: u64) {
        if let Some(source) = &self.graphics_view_source {
            list.refresh_graphics_view(source, self);
            return;
        }
        let len = len.min(self.start + self.len - address);
        // (Round 28A, `VICTORY_TOLD_CACHED`) What the lists read of the title's cached GPU memory: a sized range, or a
        // root view's tail (no size: to the buffer's end).
        crate::ledger::cached_declared(address as usize, len as usize, address + len >= self.start + self.len);
        if crate::sections::census_on() {
            self.census[0].fetch_add(1, Ordering::Relaxed);
        }
        list.defer_refresh(self, address as usize, len as usize);
    }

    /// The bytes of the host buffer.
    pub(crate) fn width(&self) -> u64 {
        // (Engineer R3, `VICTORY_SECTION_CARD=1`) A copy at an offset in a buffer it shares with others: its own part
        // ends where its card side would (views and copies past it are judged as for a buffer of its own).
        if self.shared_card
            && let Some(card) = &self.card
        {
            return self.card_bias + card.size;
        }
        // SAFETY: a live buffer.
        *self.width.get_or_init(|| unsafe { self.buffer.GetDesc() }.Width)
    }

    fn new(buffer: ID3D12Resource, data: *mut u8, gpu: u64, start: u64, len: u64) -> Shadow {
        Self::new_with_graphics_view(buffer, data, gpu, start, len, None)
    }

    fn new_with_graphics_view(
        buffer: ID3D12Resource, data: *mut u8, gpu: u64, start: u64, len: u64, graphics_view_source: Option<Arc<Shadow>>,
    ) -> Shadow {
        crate::host::demand::resolve(start as usize, len as usize, "new host copy");
        if graphics_view_source.is_none() && !crate::inplace::graphics_section_target(start, len)
            && crate::inplace::graphics_binding_overlaps(start, len)
        {
            crate::inplace::graphics_binding_changed("new overlapping shadow", start, len);
        }
        let pages = (start + len).div_ceil(PAGE as u64) - start / PAGE as u64;
        LIVE[0].fetch_add(1, Ordering::Relaxed);
        LIVE[1].fetch_add(len, Ordering::Relaxed);
        Shadow {
            landings: Mutex::default(),
            landing: Default::default(),
            width: Default::default(),
            buffer,
            data,
            gpu,
            card_bias: 0,
            shared_card: false,
            start,
            len,
            copied: Mutex::new(vec![0; pages as usize]),
            ranged: Mutex::default(),
            watched: AtomicU8::new(0),
            pending: Mutex::default(),
            clean: Mutex::default(),
            stale: Mutex::new(None),
            flights: Mutex::default(),
            before: Mutex::default(),
            merging: RwLock::default(),
            kept: Mutex::default(),
            used: AtomicU64::new(crate::host::moment()),
            asked: [AtomicU64::new(u64::MAX), AtomicU64::new(0)],
            unsized_asks: AtomicU64::new(0),
            written: Default::default(),
            bom: AtomicU8::new(0),
            bom_checked: AtomicU64::new(0),
            bom_stamp: AtomicU64::new(0),
            bom_ahead: std::sync::OnceLock::new(),
            id: {
                static NEXT: AtomicU64 = AtomicU64::new(1);
                NEXT.fetch_add(1, Ordering::Relaxed)
            },
            card: None,
            window: false,
            changes_only: Default::default(),
            wc: AtomicU8::new(0),
            mapped: false,
            place: None,
            graphics_shared: false,
            graphics_view_source,
            ledger: Default::default(),
            unknown: Unknown::default(),
            cc: std::sync::OnceLock::new(),
            census: [const { AtomicU64::new(0) }; 4],
            sec: std::sync::atomic::AtomicU32::new(0),
            sec_ahead: std::sync::OnceLock::new(),
        }
    }

    /// (Engineer R3, `crate::sections`) A member's ahead pages, a bit per 64 KiB page from its first.
    pub(crate) fn sec_ahead(&self) -> &[AtomicU64] {
        self.sec_ahead.get_or_init(|| (0..(self.len as usize).div_ceil(64 << 10).div_ceil(64)).map(|_| AtomicU64::new(0)).collect())
    }

    /// (Engineer R3, `crate::sections`) Its member number plus one (0: not a member).
    pub(crate) fn sec(&self) -> &std::sync::atomic::AtomicU32 {
        &self.sec
    }

    /// (Engineer R3, `crate::sections`) Whether shaders of a submission not yet copied back may write `[a, b)` (title
    /// addresses).
    pub(crate) fn pending_over(&self, a: usize, b: usize) -> bool {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|&(x, y)| x < b && a < y)
    }

    /// (Engineer R3, `crate::sections`) `n` bytes of `src`'s CPU side from offset `from` into this copy's CPU side at
    /// offset `to` (a landed page of one member put into another's). Both are copies with a CPU side in the PC's
    /// memory (not a window the CPU maps in the card's memory).
    pub(crate) fn cpu_side_from(&self, to: usize, src: &Shadow, from: usize, n: usize) {
        if self.mapped || src.mapped || self.place.is_some() || src.place.is_some() || n == 0 {
            return;
        }
        let room = |s: &Shadow| s.card.as_ref().map_or(0, |c| c.size as usize).max(s.len as usize);
        if to + n > room(self) || from + n > room(src) {
            return;
        }
        let _merging = self.merging.read().unwrap_or_else(|e| e.into_inner());
        // SAFETY: both inside their CPU sides' mappings (checked above); two different copies.
        unsafe { std::ptr::copy_nonoverlapping(src.data.add(from), self.data.add(to), n) };
    }

    /// (Engineer R3, `crate::sections`) The census counters: binds, declared shader-write bytes, bytes sent up, bytes
    /// fetched.
    pub(crate) fn census(&self) -> &[AtomicU64; 4] {
        &self.census
    }

    /// `[address, address + len)` cut to the buffer, as offsets in the copy.
    fn inside(&self, address: usize, len: usize) -> (usize, usize) {
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let from = address.clamp(start, end);
        (from - start, (address + len).clamp(from, end) - start)
    }

    /// Shaders of `list` may write `[address, address + len)` of the copy
    /// (unordered access): after the list's submission has run, the range
    /// is copied back into title memory, where the title reads it; until
    /// then no refresh copies title memory over it. Call after the
    /// [`Shadow::refresh`] that gives the shaders the title's data.
    ///
    /// shortcut: what shaders wrote is found by keeping the range's bytes
    /// before the submission (a copy per declared range and submission);
    /// a GPU-side dirty mask would save that if big ranges make it slow.
    pub(crate) fn gpu_writes(self: &Arc<Self>, list: &HostList, address: u64, len: u64) {
        // (Round 27, `VICTORY_WC_READ_CENSUS`) Blocks of the wc arena shaders may write.
        crate::wcread::gpu_wrote(address as usize, len.min(self.left(address)) as usize);
        // (Round 24) Shaders may write it: no clean proof of it stands.
        self.cc_bump(crate::round24::B_SHADER);
        // (Round 20, diagnostics) The GPU writers' census of exempt D and E: every declared write counted where it
        // starts, before the ways below that keep nothing of it (NO_BACK). One reaching the copy's end is a root
        // UAV's (its length unknown); one of a length of its own a table view's or a copy's.
        #[cfg(feature = "diagnostics")]
        if crate::ledger::gpu_census_on() {
            let n = len.min(self.left(address));
            let kind = if address + n >= self.start + self.len { crate::ledger::GPU_ROOT } else { crate::ledger::GPU_SIZED };
            crate::ledger::gpu_census(address as usize, n as usize, kind);
        }
        // (Engineer R3, `VICTORY_SECTION_CENSUS=1`) Declared shader writes, per copy.
        if crate::sections::census_on() {
            self.census[1].fetch_add(len.min(self.left(address)), Ordering::Relaxed);
        }
        // (Engineer R3, `VICTORY_SECTION_CARD=1`) A member's shader writes stay on the card, which the other members
        // that show the same physical pages share (`crate::sections`).
        if self.card.is_some() && self.place.is_none() && self.sec.load(Ordering::Relaxed) != 0 {
            let n = len.min(self.left(address));
            if n != 0 && crate::sections::keep_on_card(self, address as usize, n as usize) {
                self.written.store(true, Ordering::Relaxed);
                return;
            }
        }
        // (R2, `VICTORY_BACK_ON_MAP=1`) A candidate's shader writes stay on the card until the title maps them
        // (`crate::host::backonmap`): no card-unknown marks, nothing to copy back.
        if self.card.is_some() && self.place.is_none() && self.bom.load(Ordering::Relaxed) != 2 {
            let n = len.min(self.left(address));
            if n != 0 && crate::host::backonmap::keep_on_card(self, address as usize, n as usize) {
                self.written.store(true, Ordering::Relaxed);
                return;
            }
        }
        // (Round 20b) A copy in the card's memory: the write's lines are card unknown once its submission is prepared.
        if self.card.is_some() && self.place.is_none() && crate::ledger::card_unknown_on() {
            let n = len.min(self.left(address));
            if n != 0 {
                list.defer_card_unknown(self, address as usize, n as usize, address + n >= self.start + self.len);
            }
        }
        if self.graphics_view_source.is_some() {
            crate::inplace::graphics_binding_changed("misaligned graphics view requires shader write-back", address, len);
            return;
        }
        // In place the shaders write title memory itself: no snapshot, no
        // compare, nothing to copy back, and no wait on its account.
        // shortcut: another host copy of the same bytes (a title buffer
        // inside this one with a copy of its own, a texture in it) is not
        // told: the card's writes are not seen by write watching.
        if self.place.is_some() {
            if self.graphics_shared {
                self.written.store(true, Ordering::Relaxed);
                let bytes = len.min(self.left(address));
                if bytes != 0 {
                    list.defer_gpu_write(self, address as usize, bytes as usize);
                }
            }
            // (Round 28B, `VICTORY_WC_INPLACE=1`) In the in-place wc arena: textures over it are told when the card
            // has run the submission.
            if crate::wcinplace::contains(address as usize, 1) && crate::wcinplace::tells_mode() != 0 {
                list.note_arena_gpu_write(address as usize, len.min(self.left(address)) as usize);
            }
            return;
        }
        // (Round 28B, `VICTORY_WC_TEXTURE_TELLS=verify`, the copy path) In the wc arena: the same note, for the verify.
        if crate::wcinplace::tells_mode() == 2 {
            let (a, b) = crate::wcread::span();
            if (address as usize) >= a && (address as usize) < b {
                list.note_arena_gpu_write(address as usize, len.min(self.left(address)) as usize);
            }
        }
        // The title's 174 MiB constants-and-skinning buffer (a copy on the card
        // of 170-180 MiB; its address changes from run to run): what shaders
        // write there (skinning output) stays on the card, as for
        // write-combined memory, so it is never hashed, compared, fetched or
        // merged into title memory (`VICTORY_GRAPHICS_NO_BACK=1`, or live with
        // `VICTORY_AB=<s>,VICTORY_GRAPHICS_NO_BACK`). Holds only if the title's
        // CPU never reads those bytes back: wrong skinning shows if it does.
        if self.card.is_some() && graphics_no_back() && (170u64 << 20..=180u64 << 20).contains(&self.len) {
            self.written.store(true, Ordering::Relaxed);
            let bytes = len.min(self.left(address));
            WC_LEFT.fetch_add(bytes, Ordering::Relaxed);
            if GRAPHICS_LEFT.fetch_add(bytes, Ordering::Relaxed) == 0 {
                tracing::info!(
                    start = format_args!("{:#x}", self.start),
                    len = format_args!("{:#x}", self.len),
                    "graphics buffer: shader writes stay on the card (VICTORY_GRAPHICS_NO_BACK)"
                );
            }
            return;
        }
        // Write-combined title memory, which the title's CPU does not read
        // (`VICTORY_WC_NO_BACK`, and always for `VICTORY_WC_BAR`'s copies,
        // which the CPU would read through the bus): what shaders write stays
        // on the card.
        if (self.card.is_some() && wc_no_back() && self.len >= wc_no_back_min() || self.mapped && !self.window)
            && self.write_combined()
        {
            self.written.store(true, Ordering::Relaxed);
            WC_LEFT.fetch_add(len.min(self.left(address)), Ordering::Relaxed);
            return;
        }
        self.written.store(true, Ordering::Relaxed);
        let len = len.min(self.left(address));
        // (Copy-back investigation, `VICTORY_BACK_CENSUS=1`) Who declares what is compared and copied back.
        #[cfg(feature = "diagnostics")]
        crate::host::traffic::declared(self.span(), len);
        list.defer_gpu_write(self, address as usize, len as usize);
    }

    /// Whether all of the copy's title memory was asked for write-combined
    /// ([`title_memory_write_combined`]); found once.
    fn write_combined(&self) -> bool {
        // 0 unknown, 1 no, 2 yes.
        match self.wc.load(Ordering::Relaxed) {
            1 => false,
            2 => true,
            _ => {
                let wc = is_write_combined(self.start, self.len);
                self.wc.store(if wc { 2 } else { 1 }, Ordering::Relaxed);
                if wc {
                    tracing::info!(
                        start = format_args!("{:#x}", self.start),
                        len = format_args!("{:#x}", self.len),
                        "write-combined title memory: what shaders write in its copy is not copied back (VICTORY_WC_NO_BACK)"
                    );
                }
                wc
            }
        }
    }

    /// At submission, after the range's refresh: a submitted list's shaders
    /// write this range. Its bytes are kept to tell later what the GPU wrote:
    /// one snapshot per copy and submission, each byte taken once, when the
    /// first range holding it is declared (the world declares overlapping
    /// views of its 174 MB heap dozens of times, from different offsets: a
    /// snapshot grown to cover each was copied whole every time), in reused
    /// memory (fresh snapshots cost ~2.3 million page faults per world
    /// frame).
    pub(crate) fn writing(&self, address: usize, len: usize) {
        if self.place.is_some() {
            return;
        }
        // (Engineer R3, `VICTORY_SECTION_CARD=verify`) A member's write declared at its submission's preparing.
        if self.sec.load(Ordering::Relaxed) != 0 {
            crate::sections::declared(self, address, len);
        }
        let range = (address, address + len);
        // (Round 24) As in `gpu_writes`.
        self.cc_bump(crate::round24::B_SHADER);
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        // (Coder W) Shaders may write it now: what was found clean is not known any more.
        self.clean.lock().unwrap_or_else(|e| e.into_inner()).invalidate();
        // With the copy-back on its own thread: counted for this submission
        // (once), whether or not an earlier one still holds the range.
        if relay() {
            self.flights.lock().unwrap_or_else(|e| e.into_inner()).declare(range, PREPARED.load(Ordering::Relaxed));
        }
        // Dispatches declare the same ranges thousands of times.
        if pending.contains(&range) {
            return;
        }
        // In the card's memory: no snapshot. What shaders wrote is found on
        // the card (`Host::card_before` reads the declared ranges from the
        // lists).
        if self.card.is_some() {
            pending.push(range);
            return;
        }
        // The parts no declared range holds yet: their bytes are taken now,
        // just after the range's refresh (a part declared earlier has not
        // been refreshed since, and keeps the bytes taken then).
        let mut parts = vec![self.inside(address, len)];
        for &(a, e) in pending.iter() {
            let (a, e) = self.inside(a, e - a);
            let mut rest = Vec::with_capacity(parts.len() + 1);
            for (from, to) in parts {
                if e <= from || a >= to {
                    rest.push((from, to));
                    continue;
                }
                if from < a {
                    rest.push((from, a));
                }
                if e < to {
                    rest.push((e, to));
                }
            }
            parts = rest;
        }
        pending.push(range);
        let taken: usize = parts.iter().map(|&(from, to)| to.saturating_sub(from)).sum();
        BACK_CLASS[usize::from(!self.window)].fetch_add(taken as u64, Ordering::Relaxed);
        let total = self.len as usize;
        let mut before = self.before.lock().unwrap_or_else(|e| e.into_inner());
        let snapshot = before.get_or_insert_with(|| pooled(total));
        if keeps() {
            // Piece by piece, and only the pieces not known current. A
            // piece the part holds whole is current from now on; of a
            // piece it holds partly only the part's bytes are taken, as
            // without the switch, and it is taken again next time (the
            // rest of it may belong to a range declared earlier, whose
            // bytes stay as they were taken).
            let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
            if kept.0.is_empty() {
                kept.0 = vec![false; self.pieces(0, total.max(1)).end];
            }
            for (from, to) in parts {
                if from >= to {
                    continue;
                }
                for piece in self.pieces(from, to) {
                    if kept.0[piece] {
                        continue;
                    }
                    let (lo, hi) = self.piece(piece);
                    let whole = from <= lo && hi <= to;
                    let (lo, hi) = (lo.max(from), hi.min(to));
                    // SAFETY: as below; `hi <= total`.
                    unsafe {
                        std::ptr::copy_nonoverlapping(self.data.add(lo), snapshot.as_mut_ptr().add(lo), hi - lo);
                    }
                    kept.0[piece] = whole;
                }
            }
            return;
        }
        if wide_back() {
            // Noted, and taken with the submission's other snapshots when
            // its refreshes are done (`take_snapshots`): the range is
            // declared from here on, so nothing changes its bytes before
            // then. The snapshot's memory stays where it is until the
            // range is done with (`copy_back_done`).
            let mut snaps = SNAPS.lock().unwrap_or_else(|e| e.into_inner());
            let (data, snapshot) = (self.data as usize, snapshot.as_mut_ptr() as usize);
            snaps.extend(parts.into_iter().filter(|&(from, to)| from < to).map(|(from, to)| (data + from, snapshot + from, to - from)));
            return;
        }
        for (from, to) in parts {
            if from < to {
                // SAFETY: the copy's mapping and the snapshot's allocation
                // (`pooled`) both hold `total` bytes, and `to <= total`.
                unsafe {
                    copy_wide(self.data.add(from), snapshot.as_mut_ptr().add(from), to - from);
                }
            }
        }
    }

    /// After the submission ran: copies the bytes its shaders wrote back
    /// into title memory (unmapped pages left alone), and only those: the
    /// title's threads write the same buffers while the GPU runs (its
    /// command memory shares the big GPU heap with what shaders write), and
    /// putting back the copy's older bytes there broke the title's own
    /// records (a fence list read as -1, title+0x4e9b54a). Returns the bytes
    /// written. The range must lie in ranges declared with
    /// [`Shadow::writing`] and not yet done: `Host::execute` passes the
    /// union of a submission's ranges, each byte once, then calls
    /// [`Shadow::copy_back_done`].
    pub(crate) fn copy_back(&self, address: usize, len: usize) -> usize {
        self.copy_back_with(address, len, None)
    }

    /// [`Shadow::copy_back`]; `found`, if given, is the pieces of the range
    /// that differ from the snapshot, found beforehand ([`find_all`]).
    pub(crate) fn copy_back_with(&self, address: usize, len: usize, found: Option<Vec<(usize, usize)>>) -> usize {
        // (Round 24) What shaders wrote goes into title memory: no clean proof of the copy stands.
        self.cc_bump(crate::round24::B_LANDED);
        if self.place.is_some() {
            return 0;
        }
        let snapshot = self.before.lock().unwrap_or_else(|e| e.into_inner());
        let mut written = 0;
        let (from, to) = self.inside(address, len);
        let start = self.start as usize;
        self.compared(from, to);
        if let Some(before) = &*snapshot
            && from < to
        {
            // SAFETY: `writing` set the snapshot's bytes of every declared
            // range, at the copy's offsets.
            let before = unsafe { std::slice::from_raw_parts(before.as_ptr().add(from), to - from) };
            // By 64 KiB piece: the copy compared with its bytes before the
            // submission (on several threads: gigabytes a frame, bound by
            // memory speed), title memory read only where the GPU wrote.
            #[cfg(feature = "diagnostics")]
            let scanning = std::time::Instant::now();
            let differing = match found {
                Some(found) => found,
                None => self.differing(from, to, before),
            };
            #[cfg(feature = "diagnostics")]
            let syncing = {
                use crate::copystat::{C, add};
                add(C::BackScanUs, scanning.elapsed().as_micros() as u64);
                add(C::BackDiffer, differing.len() as u64);
                std::time::Instant::now()
            };
            // Where the copy changes (the GPU wrote, and below the title's
            // bytes come in), a kept snapshot is no longer current.
            for &(at, n) in &differing {
                self.changed(at, at + n);
            }
            // Sized to each stretch read (`back_piece`): a zeroed 64 KiB per
            // range, most of whose ranges differ nowhere, was most of the
            // work for small ranges.
            let (mut title, mut mask, mut runs) = (Vec::new(), Vec::new(), Vec::new());
            for (at, n) in differing {
                // SAFETY: inside the mapping; only the submitting thread
                // writes it.
                let host = unsafe { std::slice::from_raw_parts_mut(self.data.add(at), n) };
                let old = &before[at - from..at - from + n];
                let read = |first: usize, title: &mut [u8]| crate::host::read_into((start + at + first) as *const u8, title);
                let Some((first, n)) = back_piece(host, old, &mut title, &mut mask, &mut runs, read) else {
                    continue;
                };
                // Title memory as read, beside it with the card's bytes put
                // in: only the dwords that differ are written.
                let was: Vec<u8> = title.iter().zip(&mask).map(|(now, changed)| now ^ changed).collect();
                if !runs.is_empty() {
                    written += put_changed(start + at + first, &was[..n], &title[..n]);
                }
            }
            // Our write shows as a title write at the copy's next refresh,
            // which copies those pages once more (some dozens of MB a
            // frame). Asking about the whole range here, to note them
            // current, cost more: 19-31 askings a frame over 110-174 MB of
            // view memory, each a walk of its guards.
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::BackSyncUs, syncing.elapsed().as_micros() as u64);
        }
        written
    }

    /// Offsets `[from, to)` of the copy are compared with the snapshot: for
    /// the frame line's counts.
    fn compared(&self, from: usize, to: usize) {
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::BackCompared, (to - from) as u64);
        let (bytes, ranges) = if self.window { (2, 5) } else { (3, 6) };
        BACK_CLASS[bytes].fetch_add((to - from) as u64, Ordering::Relaxed);
        BACK_CLASS[ranges].fetch_add(1, Ordering::Relaxed);
        if !self.window && self.len >= 1 << 20 {
            BACK_CLASS[4].fetch_add((to - from) as u64, Ordering::Relaxed);
        }
    }

    /// [`relay`]: the declared range `[address, address + len)` of a copy
    /// in the PC's memory is about to be looked through
    /// (`crate::shadow::find_all`) by the thread that settles: counted as
    /// [`Shadow::copy_back_with`] counts it.
    pub(crate) fn relay_compared(&self, address: usize, len: usize) {
        let (from, to) = self.inside(address, len);
        self.compared(from, to);
    }

    /// [`relay`], for a copy in the PC's memory: offsets `[at, at + n)`
    /// are a 64 KiB piece of a declared range that differed from the
    /// snapshot when it was looked through. What the card wrote there
    /// since the snapshot was last brought up goes into title memory, from
    /// the first to the last such byte, and into the snapshot, so that the
    /// next flight's merge finds only what the card writes from now on.
    /// The copy is read once and never written: a later flight's shaders
    /// may be writing it at this moment. Under the snapshot's lock, which
    /// [`Shadow::merge_under_writes`] holds while it reads title memory
    /// and puts the title's bytes into the copy and the snapshot: the two
    /// never see each other half done. `now` and `title` are scratch
    /// memory. Returns the bytes written to title memory.
    pub(crate) fn relay_merge(&self, at: usize, n: usize, now: &mut Vec<u8>, title: &mut Vec<u8>) -> usize {
        // (Round 24) As in `merge_under_writes`.
        self.cc_bump(crate::round24::B_MERGE);
        let start = self.start as usize;
        if self.card.is_some() || n == 0 || at + n > self.len as usize {
            return 0;
        }
        let mut snapshot = self.before.lock().unwrap_or_else(|e| e.into_inner());
        let Some(before) = snapshot.as_mut() else {
            return 0;
        };
        now.clear();
        now.reserve(n);
        // SAFETY: inside the copy's mapping (checked above), read into
        // room just reserved; the card may write the mapping meanwhile, and
        // each byte read is one it held at some moment.
        unsafe {
            std::ptr::copy_nonoverlapping(self.data.add(at), now.as_mut_ptr(), n);
            now.set_len(n);
        }
        // SAFETY: the snapshot's allocation holds the copy's length
        // (`writing`), and these offsets are in a range declared and not
        // done with, whose bytes it holds; nothing else touches them
        // without the lock held here.
        let held = unsafe { std::slice::from_raw_parts_mut(before.as_mut_ptr().add(at), n) };
        let Some(first) = first_difference(now, held) else {
            return 0;
        };
        let last = last_difference(now, held).unwrap_or(first);
        let (at, n) = (at + first, last + 1 - first);
        let (now, held) = (&now[first..=last], &mut held[first..=last]);
        title.clear();
        title.resize(n, 0);
        // Title memory not there: looked at again when the next flight
        // that declared the range lands (the snapshot stays as it is).
        if !crate::host::read_into((start + at) as *const u8, title) {
            return 0;
        }
        let was = title.clone();
        if !merge_piece(now, held, title) {
            return 0;
        }
        put_changed(start + at, &was, title)
    }

    /// The 64 KiB pieces (cut at multiples of 64 KiB of title memory) of
    /// `[from, to)` of the copy that differ from `before` (the bytes from
    /// `from` on), as (offset, bytes) in order; compared on several threads
    /// when the range is big.
    fn differing(&self, from: usize, to: usize, before: &[u8]) -> Vec<(usize, usize)> {
        let (start, data) = (self.start as usize, self.data as usize);
        let scan = |a: usize, b: usize| -> Vec<(usize, usize)> {
            let mut found = Vec::new();
            let mut at = a;
            while at < b {
                let n = (PIECE - (start + at) % PIECE).min(b - at);
                // SAFETY: inside the mapping, which nothing writes while a
                // submission's results are compared.
                let host = unsafe { std::slice::from_raw_parts((data + at) as *const u8, n) };
                if host != &before[at - from..at - from + n] {
                    found.push((at, n));
                }
                at += n;
            }
            found
        };
        const PER_THREAD: usize = 16 << 20;
        let threads = ((to - from) / PER_THREAD).clamp(1, 8);
        if threads == 1 {
            return scan(from, to);
        }
        // Cut on piece boundaries, so that every thread sees whole pieces.
        let cut = |i: usize| {
            if i == threads {
                return to;
            }
            let at = from + (to - from) / threads * i;
            // The first piece may start before this copy (fxceless #1407).
            at.saturating_sub((start + at) % PIECE).max(from)
        };
        let scan = &scan;
        std::thread::scope(|s| {
            let parts: Vec<_> = (0..threads)
                .map(|i| {
                    let (a, b) = (cut(i), cut(i + 1));
                    s.spawn(move || scan(a, b))
                })
                .collect();
            parts
                .into_iter()
                .flat_map(|part| match part.join() {
                    Ok(found) => found,
                    Err(panic) => std::panic::resume_unwind(panic),
                })
                .collect()
        })
    }

    /// After [`Shadow::copy_back`] of a submission's ranges: every submitted
    /// step that declared one of `ranges` (`(address, end)`, as declared) is
    /// done with it (one submission runs at a time), and the snapshot with
    /// the last range.
    ///
    /// With [`relay`] several submissions may hold a range: `ranges` are
    /// those of one of them (each once), and a range is done with when the
    /// last submission that declared it is ([`Flights`]).
    pub(crate) fn copy_back_done(&self, ranges: &[(usize, usize)]) {
        // (Round 24) As in `copy_back_with`.
        self.cc_bump(crate::round24::B_LANDED);
        if self.place.is_some() {
            return;
        }
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if relay() {
            let free = self.flights.lock().unwrap_or_else(|e| e.into_inner()).done(ranges);
            pending.retain(|r| free.binary_search(r).is_err());
        } else {
            pending.retain(|r| !ranges.contains(r));
        }
        if !pending.is_empty() || self.card.is_some() {
            return;
        }
        if keeps() {
            // Kept for the next submission, if it is worth it (a megabyte
            // or more) and there is room.
            let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
            if !kept.1 && self.len >= 1 << 20 {
                if KEPT_BYTES.fetch_add(self.len, Ordering::Relaxed) + self.len <= kept_most() {
                    kept.1 = true;
                } else {
                    KEPT_BYTES.fetch_sub(self.len, Ordering::Relaxed);
                }
            }
            if kept.1 {
                return;
            }
            // Given back: nothing of it is current next time. (The lock
            // on the pieces ends here: `copy_back` takes it while it holds
            // the snapshot's.)
            kept.0.clear();
        }
        if let Some(bytes) = self.before.lock().unwrap_or_else(|e| e.into_inner()).take() {
            give_back(bytes);
        }
    }

    /// The 64 KiB pieces (cut at multiples of 64 KiB of title memory, as
    /// [`Shadow::differing`] cuts them) that hold offsets `[from, to)` of
    /// the copy; `from < to`.
    fn pieces(&self, from: usize, to: usize) -> std::ops::Range<usize> {
        pieces_of(self.start as usize, from, to, PIECE)
    }

    /// The offsets in the copy that piece `piece` holds.
    fn piece(&self, piece: usize) -> (usize, usize) {
        piece_at(self.start as usize, self.len as usize, piece, PIECE)
    }

    /// The copy's bytes at offsets `[from, to)` change: a kept snapshot is
    /// not current there any more.
    fn changed(&self, from: usize, to: usize) {
        if !keeps() || from >= to {
            return;
        }
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        if kept.0.is_empty() {
            return;
        }
        for piece in self.pieces(from, to) {
            kept.0[piece] = false;
        }
    }

    /// Whether shaders of a submission not yet copied back may be writing
    /// the copy.
    pub(crate) fn writes_pending(&self) -> bool {
        !self.pending.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }

    /// Whether one of those submissions may be writing in title memory
    /// `[from, to)`.
    pub(crate) fn writes_pending_in(&self, from: usize, to: usize) -> bool {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|&(a, e)| a < to && e > from)
    }

    /// Whether [`Shadow::update`] of `[address, address + len)` would leave
    /// title bytes behind: a range shaders may be writing holds a page the
    /// title wrote since the copy last took it. The answer comes from the
    /// write-watch journal alone, as the submission's one asking left it
    /// (`crate::watch::asked`); where the journal cannot say (memory not
    /// write-watched, a range not asked about) it is yes. A page the copy
    /// never took whole counts as written if the title ever wrote it.
    ///
    /// For submissions sent to the card without a wait
    /// (`crate::host::late`): the ranges are those of flights in the air,
    /// which are then settled before this refresh.
    pub(crate) fn stale_under_writes(&self, address: usize, len: usize) -> bool {
        if let Some(owned) = crate::host::demand::owned_part(self, address, len) {
            let end = address + len;
            return (address < owned.start && self.stale_under_writes(address, owned.start - address))
                || (owned.end < end && self.stale_under_writes(owned.end, end - owned.end));
        }
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (from, to) = (address.max(start), (address + len).min(end));
        if from >= to {
            return false;
        }
        let busy: Vec<(usize, usize)> = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|&&(a, e)| a < to && e > from)
            .map(|&(a, e)| (a.max(from), e.min(to)))
            .collect();
        // (`VICTORY_LEDGER=1`) Exempt memory under them: stale if something told is still to be taken there.
        let Ok(busy) = crate::ledger::cut_busy(busy, |a, e| !self.ledger.clean(a, e, (start, end))) else {
            return true;
        };
        if busy.is_empty() {
            return false;
        }
        if self.watched.load(Ordering::Relaxed) == NOT_WATCHED {
            return true;
        }
        let base = start / PAGE;
        let copied = self.copied.lock().unwrap_or_else(|e| e.into_inner());
        busy.into_iter().any(|(a, e)| match crate::watch::asked(a, e) {
            Some((_, written)) => !stale_pages_in(base, &copied, a, e, &written).is_empty(),
            None => true,
        })
    }

    /// Where [`Shadow::stale_under_writes`] says yes: puts the bytes the
    /// title changed into the copy, in the ranges shaders may be writing,
    /// and only those bytes, so that what the shaders write beside them
    /// stays (`crate::host::late_exact`). For each page of such a range
    /// that the title wrote since the copy last took it, title memory as
    /// it is now is compared with what the copy held when the range was
    /// given to the shaders: the copy's CPU side for a copy in the card's
    /// memory (the changed runs go up before the next submission, each a
    /// copy of its own bytes, `runs_left` of them at most), the snapshot
    /// for the others (the changed bytes go into the copy and into the
    /// snapshot, so the compare after the card ran takes them for the
    /// title's and not the shaders').
    ///
    /// Whether the caller must still settle the flights: the journal
    /// cannot say what was written, a snapshot is missing, or `runs_left`
    /// ran out. Pages done before that stay done.
    pub(crate) fn merge_under_writes(&self, address: usize, len: usize, runs_left: &mut usize) -> bool {
        // (Round 24) Title bytes go in under shader writes: no clean proof of the copy stands.
        self.cc_bump(crate::round24::B_MERGE);
        #[cfg(feature = "diagnostics")]
        use flight_cost::{Exit, Stage};
        #[cfg(feature = "diagnostics")]
        let mut meter = flight_cost::Call::begin();
        if let Some(owned) = crate::host::demand::owned_part(self, address, len) {
            #[cfg(feature = "diagnostics")]
            if let Some(mut m) = meter.take() { m.exit = Exit::Split; }
            let end = address + len;
            return (address < owned.start && self.merge_under_writes(address, owned.start - address, runs_left))
                || (owned.end < end && self.merge_under_writes(owned.end, end - owned.end, runs_left));
        }
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (from, to) = (address.max(start), (address + len).min(end));
        if from >= to {
            #[cfg(feature = "diagnostics")]
            if let Some(m) = meter.as_mut() { m.exit = Exit::Empty; }
            return false;
        }
        let busy: Vec<(usize, usize)> = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|&&(a, e)| a < to && e > from)
            .map(|&(a, e)| (a.max(from), e.min(to)))
            .collect();
        // (`VICTORY_LEDGER=1`) Exempt memory under them with something told still to be taken: the
        // flights are settled (the journal knows nothing of exempt memory to merge by).
        let Ok(busy) = crate::ledger::cut_busy(busy, |a, e| !self.ledger.clean(a, e, (start, end))) else {
            #[cfg(feature = "diagnostics")]
            if let Some(m) = meter.as_mut() { m.exit = Exit::NoJournal; }
            note_stale(1);
            return true;
        };
        if busy.is_empty() {
            #[cfg(feature = "diagnostics")]
            if let Some(m) = meter.as_mut() { m.exit = Exit::Empty; }
            return false;
        }
        if self.watched.load(Ordering::Relaxed) == NOT_WATCHED {
            #[cfg(feature = "diagnostics")]
            if let Some(m) = meter.as_mut() { m.exit = Exit::Untracked; }
            note_stale(0);
            return true;
        }
        // The declared ranges overlap (views of the title's whole heap from
        // dozens of offsets): as one range each page is asked about and
        // compared once. Every byte of it is in a declared range, and of a
        // copy in the PC's memory in the snapshot.
        let busy = if crate::watch::light() { joined(busy) } else { busy };
        let base = start / PAGE;
        for (a, e) in busy {
            #[cfg(feature = "diagnostics")]
            if let Some(m) = meter.as_mut() { m.next(Stage::Select); }
            // As the refresh itself asks (`update_free`): the journal if
            // the submission's asking covered the range, else the kernel,
            // else the guards. The journal alone said nothing for copies
            // of view memory, which is guarded and not write-watched, and
            // those were all of run 99's cases: the flights were settled
            // 4-5 times a frame for "0 pages looked at".
            let Some((now, written)) = crate::watch::writes(a, e, true) else {
                #[cfg(feature = "diagnostics")]
                if let Some(m) = meter.as_mut() { m.exit = Exit::NoJournal; }
                note_stale(1);
                return true;
            };
            let stale: Vec<usize> = {
                let copied = self.copied.lock().unwrap_or_else(|e| e.into_inner());
                stale_pages_in(base, &copied, a, e, &written)
            };
            #[cfg(feature = "diagnostics")]
            if let Some(m) = meter.as_mut() { m.visited += e.div_ceil(PAGE) - a / PAGE; m.stale += stale.len(); }
            if stale.is_empty() {
                continue;
            }
            // The lock of the copy's reference (the snapshot, or the
            // CPU's side of a copy in the card's memory), from before
            // title memory is read until the title's bytes are in: with
            // the copy-back on its own thread ([`relay`]) that thread
            // puts what the card wrote into title memory and into the
            // reference under the same lock, and a page read before
            // such a merge and compared after it would take the card's
            // bytes for the title's.
            #[cfg(feature = "diagnostics")]
            if let Some(m) = meter.as_mut() { m.next(Stage::Lock); }
            let merging = self.merging.write().unwrap_or_else(|e| e.into_inner());
            let mut before = self.before.lock().unwrap_or_else(|e| e.into_inner());
            #[cfg(feature = "diagnostics")]
            if let Some(m) = meter.as_mut() { m.next(Stage::Compare); }
            let held = if self.card.is_some() {
                self.data as usize
            } else {
                before.as_mut().map_or(0, |snapshot| snapshot.as_mut_ptr() as usize)
            };
            if held == 0 {
                #[cfg(feature = "diagnostics")]
                if let Some(m) = meter.as_mut() { m.exit = Exit::NoReference; }
                note_stale(3);
                return true;
            }
            // A page's part in the range, compared and put in: the runs it
            // changed; none for a page that is not there (left as it is, and
            // looked at again next time) or that had too many.
            enum PageRuns {
                Local(Vec<(usize, usize)>),
                Card { ranges: Vec<(usize, usize)>, bytes: u64 },
            }
            type Done = Option<PageRuns>;
            let bulk_card = self.card.as_ref().filter(|_| under_bulk_runs());
            let left = std::sync::atomic::AtomicI64::new(*runs_left as i64);
            let over = std::sync::atomic::AtomicBool::new(false);
            let done: Vec<Mutex<Done>> = stale.iter().map(|_| Mutex::new(None)).collect();
            let page_of = |i: usize| -> (usize, usize) { ((stale[i] * PAGE).max(a), ((stale[i] + 1) * PAGE).min(e)) };
            let one = |i: usize| {
                let (lo, hi) = page_of(i);
                if lo < hi && !over.load(Ordering::Relaxed) {
                    // SAFETY: the reference holds the copy's bytes at the
                    // copy's offsets, and these are in a declared range; the
                    // locks held above keep out what else writes them, and
                    // no two pages are the same.
                    let runs = unsafe { self.merge_page_under_writes(lo, hi - lo, held as *mut u8, &left) };
                    match runs {
                        Ok(Some(mut runs)) => {
                            let page = if bulk_card.is_some() {
                                let mut bytes = 0;
                                for run in &mut runs {
                                    let (offset, len) = *run;
                                    bytes += len as u64;
                                    let from = lo - start + offset;
                                    *run = (from, from + len);
                                }
                                PageRuns::Card { ranges: runs, bytes }
                            } else {
                                PageRuns::Local(runs)
                            };
                            *done[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(page);
                        }
                        Ok(None) => {}
                        Err(()) => over.store(true, Ordering::Relaxed),
                    }
                }
            };
            // (Not on the threads of `wide`: the thread that waits there
            // takes whatever work comes, and a landing's takes the lock.)
            if stale.len() > 2 && under_wide() {
                crate::land::each_under(stale.len(), &one);
            } else {
                (0..stale.len()).for_each(one);
            }
            #[cfg(feature = "diagnostics")]
            if let Some(m) = meter.as_mut() { m.next(Stage::Publish); }
            *runs_left = left.into_inner().max(0) as usize;
            let mut taken = Vec::new();
            for (i, runs) in done.into_iter().enumerate() {
                let Some(runs) = runs.into_inner().unwrap_or_else(|e| e.into_inner()) else {
                    continue;
                };
                let (lo, hi) = ((stale[i] * PAGE).max(a), ((stale[i] + 1) * PAGE).min(e));
                #[cfg(feature = "diagnostics")]
                if let Some(m) = meter.as_mut() { m.compared += 1; m.ranges += match &runs { PageRuns::Card { ranges, .. } => ranges.len(), PageRuns::Local(r) => r.len() }; }
                match runs {
                    PageRuns::Card { ranges, bytes } => {
                        MERGED[1].fetch_add(ranges.len() as u64, Ordering::Relaxed);
                        MERGED[2].fetch_add(bytes, Ordering::Relaxed);
                        if let Some(card) = bulk_card.filter(|_| !ranges.is_empty()) {
                            let mut dirty = card.dirty.lock().unwrap_or_else(|e| e.into_inner());
                            append_page_ranges(&mut dirty, &ranges);
                            Self::touch_card(card);
                        }
                    }
                    PageRuns::Local(runs) => {
                        MERGED[1].fetch_add(runs.len() as u64, Ordering::Relaxed);
                        MERGED[2].fetch_add(runs.iter().map(|r| r.1 as u64).sum(), Ordering::Relaxed);
                        self.card_changed_runs(runs.into_iter().map(|(r, m)| (lo - start + r, lo - start + r + m)));
                    }
                }
                // Taken, if the range holds all of the page that is in the
                // copy; else the rest of it is the refresh's, which notes
                // only whole pages, and the page is looked at again.
                if lo < hi && (stale[i] * PAGE).max(start) >= a && ((stale[i] + 1) * PAGE).min(end) <= e {
                    taken.push(stale[i]);
                }
            }
            drop(before);
            drop(merging);
            {
                let mut copied = self.copied.lock().unwrap_or_else(|e| e.into_inner());
                for page in taken {
                    if let Some(at) = copied.get_mut(page - base) {
                        *at = now;
                    }
                }
            }
            if over.into_inner() {
                #[cfg(feature = "diagnostics")]
                if let Some(m) = meter.as_mut() { m.exit = Exit::Budget; }
                note_stale(2);
                return true;
            }
        }
        false
    }

    /// Of [`Shadow::merge_under_writes`]: title memory `[lo, lo + n)`, in one
    /// page, compared with the reference, which begins at `held`, and put in.
    /// The runs that changed, none if it cannot be read, and an error if
    /// there were more to copy one by one than `left`.
    ///
    /// # Safety
    /// The reference holds the copy's length, and nothing else writes these
    /// bytes of it during the call.
    unsafe fn merge_page_under_writes(
        &self,
        lo: usize,
        n: usize,
        held: *mut u8,
        left: &std::sync::atomic::AtomicI64,
    ) -> Result<Option<Vec<(usize, usize)>>, ()> {
        thread_local! {
            static TITLE: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        TITLE.with_borrow_mut(|title| {
            title.resize(PAGE, 0);
            let title = &mut title[..n];
            if !crate::host::read_into(lo as *const u8, title) {
                return Ok(None);
            }
            MERGED[0].fetch_add(1, Ordering::Relaxed);
            let at = lo - self.start as usize;
            // SAFETY: the caller's.
            let held = unsafe { std::slice::from_raw_parts_mut(held.add(at), n) };
            if self.card.is_some() {
                // This path returns the same relative dirty runs to publication.
                // Its reservation precedes any write into the shared staging mirror.
                #[cfg(feature = "diagnostics")]
                if dirty_mask::enabled()
                    && n == PAGE && lo.is_multiple_of(PAGE) && at.is_multiple_of(PAGE)
                    && !self.window && !self.shared_card && self.place.is_none() && !self.graphics_shared
                    && crate::inplace::graphics_section_target(self.start, self.len)
                    && crate::host::words_under() && crate::host::goes_as_words(at, 4)
                    && !crate::host::upcheck::on()
                    && let Some(runs) = dirty_mask::measured_ranges(title, held, left)
                {
                    return Ok(Some(runs));
                }
                // Whole words go up as pairs, all of them in one
                // dispatch: only what is a copy of its own counts.
                // (C3, [`under_fused`]) Compared and put in, in one pass,
                // where the most copies of their own the page can have are
                // left to take: taken first, what is not used given back.
                // (Whole words at word offsets of the copy: a copy of its own
                // is a run of more than 256 bytes, at most n / 260 + 1.)
                let most = (n / 260 + 1) as i64;
                let fused = crate::host::words_under()
                    && under_fused()
                    // (Runs of 256 bytes or less go as words only when
                    // our own sends are on: else each run is a copy.)
                    && crate::host::goes_as_words(0, 4)
                    && !crate::host::upcheck::on()
                    && at % 4 == 0
                    && lo % 4 == 0
                    && n % 4 == 0
                    && {
                        if left.fetch_sub(most, Ordering::Relaxed) >= most {
                            true
                        } else {
                            left.fetch_add(most, Ordering::Relaxed);
                            false
                        }
                    };
                if fused {
                    let runs = word_runs_put(lo, title, held);
                    let own = |&&(r, m): &&(usize, usize)| !crate::host::goes_as_words(at + r, m);
                    let copies = runs.iter().filter(own).count() as i64;
                    left.fetch_add(most - copies.min(most), Ordering::Relaxed);
                    MERGED_FUSED.fetch_add(1, Ordering::Relaxed);
                    return Ok(Some(runs));
                }
                let runs = if crate::host::words_under() { word_runs(lo, title, held) } else { changed_runs(title, held) };
                let own = |&&(r, m): &&(usize, usize)| !crate::host::words_under() || !crate::host::goes_as_words(at + r, m);
                let copies = runs.iter().filter(own).count() as i64;
                if copies > 0 && left.fetch_sub(copies, Ordering::Relaxed) < copies {
                    return Err(());
                }
                let was = (!runs.is_empty() && crate::host::upcheck::on()).then(|| held.to_vec());
                for &(r, m) in &runs {
                    held[r..r + m].copy_from_slice(&title[r..r + m]);
                }
                if let Some(was) = was {
                    crate::host::upcheck::note(self.id, at, &was, held);
                }
                return Ok(Some(runs));
            }
            let runs = changed_runs(title, held);
            for &(r, m) in &runs {
                // SAFETY: inside the copy's mapping. The card may be
                // writing the copy beside these bytes; they are
                // written here and nothing around them.
                unsafe { std::ptr::copy_nonoverlapping(title.as_ptr().add(r), self.data.add(at + r), m) };
                held[r..r + m].copy_from_slice(&title[r..r + m]);
            }
            Ok(Some(runs))
        })
    }

    /// At submission: copies what changed of `[address, address + len)`
    /// since it was last copied (all of it if the memory is not
    /// write-watched). Returns the bytes copied.
    pub(crate) fn update(&self, address: usize, len: usize) -> usize {
        if let Some(owned) = crate::host::demand::owned_part(self, address, len) {
            let end = address + len;
            return self.update(address, owned.start - address) + self.update(owned.end, end - owned.end);
        }
        // In place: the card reads title memory itself.
        if self.place.is_some() {
            // (Engineer R, `VICTORY_REFCLASS=1`) Counted as a refresh that took nothing.
            crate::refclass::part(crate::refclass::begin(), address, address + len, 0, false);
            return 0;
        }
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (from, to) = (address.max(start), (address + len).min(end));
        if from >= to {
            return 0;
        }
        // (Engineer R3, `VICTORY_SECTION_CARD=verify`) A member brought up to date for its lists.
        if self.sec.load(Ordering::Relaxed) != 0 {
            crate::sections::refreshing(self, from, to);
        }
        let mut busy: Vec<(usize, usize)> = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .copied()
            .filter(|&(a, e)| a < to && e > from)
            .collect();
        if !busy.is_empty() {
            // Around ranges shaders are writing: the gaps, each as below
            // (in the world most submissions have such ranges; copying the
            // gaps whole cost ~1 s per frame).
            busy.sort_unstable();
            let (mut at, mut bytes) = (from, 0);
            for (a, e) in busy {
                if a > at {
                    bytes += self.update_free(at, a);
                }
                at = at.max(e);
            }
            if at < to {
                bytes += self.update_free(at, to);
            }
            return bytes;
        }
        self.update_free(from, to)
    }

    /// Whether [`Shadow::update`] of `[address, address + len)` would copy
    /// nothing, and knows it without asking anything
    /// ([`crate::watch::copy_freshness`]). `false` if it would have to ask.
    pub(crate) fn nothing_new(&self, address: usize, len: usize) -> bool {
        if let Some(owned) = crate::host::demand::owned_part(self, address, len) {
            let end = address + len;
            return self.nothing_new(address, owned.start - address) && self.nothing_new(owned.end, end - owned.end);
        }
        if self.place.is_some() {
            return true;
        }
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (from, to) = (address.max(start), (address + len).min(end));
        if from >= to {
            return true;
        }
        // (`VICTORY_LEDGER=1`) Exempt memory is clean while nothing told of it is still to be taken.
        if let Some(parts) = crate::ledger::split(from, to) {
            return parts
                .into_iter()
                .all(|(a, b, exempt)| if exempt { self.ledger.clean(a, b, (start, end)) } else { self.nothing_new(a, b - a) });
        }
        if !matches!(self.watched.load(Ordering::Relaxed), 1 | GUARDED) {
            return false;
        }
        // (Round 24, `VICTORY_CLEAN_COUNT=1|verify`) A proof of the range that nothing has moved since, of memory the
        // journal alone answers: clean, with no journal walk and no lock of the page notes. Around ranges shaders are
        // writing it does not answer (the look below says no). The number for a proof by the look below is read here,
        // before it.
        let cc = crate::round24::clean_count();
        let mut cc_n = 0;
        let mut cc_said = false;
        if cc != 0 && !self.pending.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|&(a, e)| a < to && e > from) {
            let (clean, n) = self.cc_look(from, to);
            if clean && cc == 1 {
                return true;
            }
            cc_n = n;
            // (Verify) The old look decides; counted with its answer below.
            cc_said = clean;
        }
        // (Coder W, `VICTORY_CLEAN_STAMP=1|verify`) Found clean before, and nothing it rests
        // on changed since: clean, with no other lock, no walk.
        let stamp = crate::copystep::clean_stamp();
        let can_stamp = stamp != 0 && CleanStamp::single_block(from, to);
        let (proof, generation, stamped) = if can_stamp {
            let proof = self.clean.lock().unwrap_or_else(|e| e.into_inner());
            (*proof, crate::watch::block_seq_now(), proof.covers(from, to))
        } else {
            (CleanStamp::default(), 0, false)
        };
        if stamped && stamp == 1 {
            crate::copystep::stamp_count(crate::copystep::S_HIT, 1);
            return true;
        }
        let looked = std::time::Instant::now();
        // Around ranges shaders are writing the refresh asks gap by gap.
        let pending = self.pending.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|&(a, e)| a < to && e > from);
        if pending {
            #[cfg(feature = "diagnostics")]
            if stamped {
                self.note_stamp_disagreement(proof, from, to, "pending shader write");
            }
            crate::copystep::stamp_looked(stamped, false, looked);
            return false;
        }
        let copied = self.copied.lock().unwrap_or_else(|e| e.into_inner());
        let (same, cacheable) = crate::watch::copy_freshness(from, to, start / PAGE, &copied, self.ranged(from, to), can_stamp, stamp == 2);
        drop(copied);
        #[cfg(feature = "diagnostics")]
        if stamped && !same {
            self.note_stamp_disagreement(proof, from, to, "full memory check");
        }
        crate::copystep::stamp_looked(stamped, same, looked);
        if cacheable {
            self.clean.lock().unwrap_or_else(|e| e.into_inner()).remember(proof.shader_writes, generation, from, to);
        }
        #[cfg(feature = "diagnostics")]
        if same {
            use crate::copystat::{C, add};
            add(C::Checked, (to - from) as u64);
            add(C::Unchanged, (to - from) as u64);
        }
        // (Round 24) Found clean: a proof as of the number read before the look.
        if cc_n != 0 && same {
            if cc_said {
                crate::round24::count(crate::round24::V_AGREE, 1);
            }
            let made = self.cc_cell().prove(from, to, cc_n);
            crate::round24::count(if made { crate::round24::P_LOOK } else { crate::round24::P_LATE }, 1);
        }
        same
    }

    /// (Round 24, `VICTORY_CLEAN_COUNT`) Why the counter cannot answer `[from, to)` of this copy (a `round24::N_`
    /// counter), or `None`: windows and mapped copies (unless `VICTORY_CLEAN_COUNT_WINDOWS=1` for windows that are not
    /// mapped), in place or a view of another copy, memory not known to be tracked (the first look, whole copies), a
    /// range with exempt memory in it (the ledger's views answer that), and the modes that take pages another way.
    fn cc_ineligible(&self, from: usize, to: usize) -> Option<usize> {
        use crate::round24::{N_EXEMPT, N_MODES, N_NOT_WATCHED, N_OTHER_COPY, N_WINDOW};
        if self.place.is_some() || self.graphics_view_source.is_some() {
            return Some(N_OTHER_COPY);
        }
        if self.mapped || self.window && !crate::round24::windows_too() {
            return Some(N_WINDOW);
        }
        if !matches!(self.watched.load(Ordering::Relaxed), 1 | GUARDED) {
            return Some(N_NOT_WATCHED);
        }
        if !crate::watch::light() || crate::knownwrites::filter_on() || crate::watch::stalelog::mode() != 0 {
            return Some(N_MODES);
        }
        if crate::ledger::split(from, to).is_some() {
            return Some(N_EXEMPT);
        }
        None
    }

    /// (Round 24) The copy's cell, made (and in the bumps' index) at the first call.
    fn cc_cell(&self) -> &Arc<crate::round24::Cell> {
        self.cc.get_or_init(|| crate::round24::cell_for(self.start as usize, (self.start + self.len) as usize))
    }

    /// (Round 24) The copy's own event: every proof of it ends (nothing before its first look).
    #[inline]
    fn cc_bump(&self, why: usize) {
        if let Some(cell) = self.cc.get() {
            cell.bump_all(why);
        }
    }

    /// (Round 24, `VICTORY_CLEAN_COUNT`) The counter's answer for `[from, to)` (inside the buffer, no shader write
    /// pending over it): whether it is clean, and the number a look beginning now proves with (0: not eligible). The
    /// cell is made, and in the index, before the number is read.
    fn cc_look(&self, from: usize, to: usize) -> (bool, u64) {
        use crate::round24::{A_AHEAD, A_FED, A_PUBLISHED, Answer, L_CLEAN, L_CLEAN_PORT_ON, L_LOOKS, L_MOVED, L_NOT_ANSWERED, L_NO_PROOF, L_PORT_ON, count};
        if let Some(why) = self.cc_ineligible(from, to) {
            count(why, 1);
            return (false, 0);
        }
        let cell = self.cc_cell();
        let n = crate::round24::seq_now();
        let port = crate::ledger::on();
        count(L_LOOKS, 1);
        if port {
            count(L_PORT_ON, 1);
        }
        let kind = crate::watch::journal_answers(from, to);
        if kind == 0 {
            count(L_NOT_ANSWERED, 1);
            return (false, n);
        }
        match cell.answers(from, to) {
            Answer::Clean => {
                count(L_CLEAN, 1);
                if port {
                    count(L_CLEAN_PORT_ON, 1);
                }
                count([A_FED, A_PUBLISHED, A_AHEAD][kind as usize - 1], 1);
                (true, n)
            }
            Answer::Moved => {
                count(L_MOVED, 1);
                (false, n)
            }
            Answer::NoProof => {
                count(L_NO_PROOF, 1);
                (false, n)
            }
        }
    }

    /// (Round 24, `VICTORY_CLEAN_COUNT=verify`) A refresh the counter called clean is taking `runs`: their bytes
    /// compared with the copy's first (title memory that cannot be read counts as differing).
    fn cc_claimed_runs(&self, from: usize, to: usize, runs: &[(usize, usize, bool)]) {
        let start = self.start as usize;
        let (mut took, mut differed, mut first) = (0usize, 0usize, None::<usize>);
        let mut title: Vec<u8> = Vec::new();
        for &(a, b, _) in runs {
            if a >= b {
                continue;
            }
            took += b - a;
            title.clear();
            title.resize(b - a, 0);
            if !crate::host::read_into(a as *const u8, &mut title) {
                differed += b - a;
                first.get_or_insert(a);
                continue;
            }
            // SAFETY: inside the copy's CPU side (the runs lie in the refreshed range, inside the buffer); read only,
            // before the take.
            let held = unsafe { std::slice::from_raw_parts(self.data.add(a - start).cast_const(), b - a) };
            if let Some(i) = first_difference(held, &title) {
                first.get_or_insert(a + i);
                differed += held.iter().zip(&title).filter(|(x, y)| x != y).count();
            }
        }
        crate::round24::claimed_took(self.start, from, to, took, differed, first);
    }

    #[cfg(feature = "diagnostics")]
    fn note_stamp_disagreement(&self, proof: CleanStamp, from: usize, to: usize, reason: &'static str) {
        static STABLE: AtomicU64 = AtomicU64::new(0);
        static CHANGED: AtomicU64 = AtomicU64::new(0);
        let writes = self.clean.lock().unwrap_or_else(|e| e.into_inner()).shader_writes;
        let stable = writes == proof.shader_writes && proof.covers(from, to);
        let count = (if stable { &STABLE } else { &CHANGED }).fetch_add(1, Ordering::Relaxed) + 1;
        if count <= 8 || count.is_power_of_two() {
            let copied = self.copied.lock().unwrap_or_else(|e| e.into_inner());
            let ranged = self.ranged(from, to);
            let (detail, page, taken, write) = crate::watch::explain_copy_check(from, to, self.start as usize / PAGE, &copied, ranged);
            tracing::info!(stable, count, reason, buffer = format_args!("{:#x}", self.start),
                from = format_args!("{from:#x}"), to = format_args!("{to:#x}"), detail,
                page = format_args!("{:#x}", page * PAGE), taken, write, ranged,
                "clean stamp disagreed with full check");
        }
    }

    /// The latest asking after which a range that holds `[from, to)` was
    /// taken whole (0: none is known). The caller holds `copied`'s lock.
    fn ranged(&self, from: usize, to: usize) -> u64 {
        let ranged = self.ranged.lock().unwrap_or_else(|e| e.into_inner());
        ranged.iter().filter(|r| r.0 <= from && to <= r.1).map(|r| r.2).max().unwrap_or(0)
    }

    /// [`Shadow::update`] of `[from, to)` (inside the buffer) where no
    /// shader writes.
    fn update_free(&self, from: usize, to: usize) -> usize {
        // (`VICTORY_LEDGER_WIDE=1`) Counted by where the copy lies against exempt memory.
        crate::ledger::refreshed(&self.ledger, (self.start as usize, (self.start + self.len) as usize));
        // (`VICTORY_LEDGER=1`) Exempt memory takes what was told of it; the rest as before.
        // (Engineer R, `VICTORY_REFCLASS=1`) Each part counted by its class.
        let carded = self.card.is_some();
        if let Some(parts) = crate::ledger::split(from, to) {
            return parts
                .into_iter()
                .map(|(a, b, exempt)| {
                    let t0 = crate::refclass::begin();
                    let took = if exempt { self.update_exact(a, b) } else { self.update_tracked(a, b) };
                    crate::refclass::part(t0, a, b, took, carded);
                    took
                })
                .sum();
        }
        let t0 = crate::refclass::begin();
        let took = self.update_tracked(from, to);
        crate::refclass::part(t0, from, to, took, carded);
        took
    }

    /// (`VICTORY_LEDGER=1`) [`Shadow::update_free`] of exempt memory `[from,
    /// to)`: the byte ranges told written since the copy last looked, each
    /// copied as it is (`copy_mapped` copies bytes and the card's side takes
    /// byte runs: no rounding), and what the copy never took (or takes anew:
    /// its view fell behind, or the ledger began again) taken as a page held
    /// before is ([`Shadow::take`]). Nothing is asked of the kernel or the
    /// guards, and the journal's stamps of these pages are left alone.
    fn update_exact(&self, from: usize, to: usize) -> usize {
        // (`VICTORY_LEDGER_WIDE=1`) A piece of D or E: its own view.
        if crate::ledger::wide_piece(from) {
            return self.update_wide(from, to);
        }
        // (`VICTORY_TOLD_DESCRIPTORS=1`) Descriptor regions A and B are exempt only while no copy lies over
        // them; one made since takes them as tracked memory. (Round 13, review 7) They are tracked again first,
        // so that the asking finds them written (the journal has nothing of them while exempt).
        if crate::ledger::told_piece(from) {
            crate::ledger::told_piece_met();
            return self.update_tracked(from, to);
        }
        let began = std::time::Instant::now();
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        // (Round 8) Nothing to take, seen under the view's read lock: the workers refreshing other
        // pieces of the same copy do not wait on its write lock.
        if self.ledger.clean(from, to, (start, end)) {
            return 0;
        }
        let (whole, told) = self.ledger.take(from, to, (start, end));
        if whole.is_empty() && told.is_empty() {
            return 0;
        }
        #[cfg(feature = "diagnostics")]
        let _via = SentVia::set(VIA_POOL);
        let mut taken = 0;
        for (a, b) in whole {
            // Held before if any page of it was taken the tracked way.
            let known = {
                let pages = self.copied.lock().unwrap_or_else(|e| e.into_inner());
                (a / PAGE..b.div_ceil(PAGE)).any(|page| pages.get(page - start / PAGE).is_some_and(|&at| at != 0))
            };
            taken += self.take(a, b, known);
        }
        // (Engineer R, `VICTORY_POOL_PULL=1`) The pool's told runs of the graphics buffer's copy: copied on the card out
        // of the title's own memory at the submission's send, not read here.
        let pulled = crate::host::pull::told(self, &told);
        let (read, changed, runs) = if pulled == 1 {
            (told.iter().map(|&(a, b)| b - a).sum(), 0, 0)
        } else {
            self.take_told(&told, false, false)
        };
        crate::ledger::copied(taken, read, changed, runs, began.elapsed().as_nanos() as u64);
        taken + changed
    }

    /// (`VICTORY_LEDGER_WIDE=1`) [`Shadow::update_exact`] of an exempt piece of
    /// D or E: as the pool's, from the view of D and E, which begins with what
    /// the old path still owed this copy when D and E were made exempt
    /// ([`Shadow::old_owed`]), taken whole as the old path would have.
    fn update_wide(&self, from: usize, to: usize) -> usize {
        let began = std::time::Instant::now();
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        // (Round 8) As the pool's: clean under the read lock first (a view that has to begin is not).
        if self.ledger.clean(from, to, (start, end)) {
            return 0;
        }
        let (whole, told) = self.ledger.take_wide(from, to, (start, end), &|a, b| self.old_owed(a, b));
        if whole.is_empty() && told.is_empty() {
            return 0;
        }
        // (Round 20, the card check's send stamps) What goes up from here was sent by the told path of D and E.
        #[cfg(feature = "diagnostics")]
        let _via = SentVia::set(VIA_WIDE);
        let mut taken = 0;
        for (a, b) in whole {
            let known = {
                let pages = self.copied.lock().unwrap_or_else(|e| e.into_inner());
                (a / PAGE..b.div_ceil(PAGE)).any(|page| pages.get(page - start / PAGE).is_some_and(|&at| at != 0))
            };
            taken += self.take(a, b, known);
        }
        // (Round 20, `VICTORY_LEDGER_WIDE_SEND`) `whole`: told runs go up whole, not compared first; `block`: widened
        // to their 64 KiB blocks first (cut to this exempt piece, which `split` gave whole).
        let mode = crate::ledger::wide_send_mode();
        let told = if mode == crate::ledger::WIDE_SEND_BLOCK {
            let block = 64 << 10;
            let mut wide: Vec<(usize, usize)> = told.iter().map(|&(a, b)| ((a / block * block).max(from), b.next_multiple_of(block).min(to))).collect();
            wide.sort_unstable();
            crate::ledger::joined(&wide, 0)
        } else {
            told
        };
        let (read, changed, runs) = self.take_told(&told, mode != crate::ledger::WIDE_SEND_COMPARE, true);
        crate::ledger::copied_wide(taken, read, changed, runs, began.elapsed().as_nanos() as u64);
        taken + changed
    }

    /// (`VICTORY_LEDGER_WIDE=1`) Of `[a, b)` (inside the buffer), the pages the
    /// old path would take into this copy now, cut to it: never taken, or noted
    /// written in the journal after the asking it was last taken after (as
    /// [`Shadow::take_stale`] judges). Exempt memory is noted no more and its
    /// pages' takes are not stamped, so this is what was owed when it became
    /// exempt.
    fn old_owed(&self, a: usize, b: usize) -> Vec<(usize, usize)> {
        let start = self.start as usize;
        let pages: Vec<usize> = (a / PAGE..b.div_ceil(PAGE)).collect();
        let written = crate::watch::last_written(&pages);
        let copied = self.copied.lock().unwrap_or_else(|e| e.into_inner());
        let mut owed: Vec<(usize, usize)> = Vec::new();
        for (&page, &write) in pages.iter().zip(&written) {
            let (x, y) = ((page * PAGE).max(a), ((page + 1) * PAGE).min(b));
            let taken = copied.get(page - start / PAGE).copied().unwrap_or(0).max(self.ranged(x, y));
            if taken != 0 && write <= taken {
                continue;
            }
            match owed.last_mut() {
                Some(last) if last.1 == x => last.1 = y,
                _ => owed.push((x, y)),
            }
        }
        owed
    }

    /// (`VICTORY_LEDGER=1`) Told runs of exempt memory (sorted, apart, inside
    /// the buffer): read in spans joined across gaps of up to
    /// `ledger::READ_GAP` bytes, each compared with the CPU side, and only the
    /// 64-byte lines that differ go in ([`lines_changed`]), and up to the card in runs joined across gaps
    /// of up to `ledger::SEND_GAP` bytes, in one call to the dirty list. The
    /// hold tells most runs again in later drains; a repeat whose bytes did not
    /// change costs its read and compare, and sends nothing. What is read and
    /// put between told runs is title memory as it is, which the copy should
    /// hold anyway (no shader writes the pool). A window the CPU maps in the
    /// card's memory (`mapped`) is not read back: its spans are copied whole.
    /// More than a megabyte to read is read in pieces on the wide workers.
    /// (bytes read, bytes changed, runs sent). (Round 20) `whole` (`VICTORY_LEDGER_WIDE_SEND=whole|block`, D and E
    /// only): every told byte goes in and up, compared or not.
    /// (U2, `VICTORY_DE_AFTER=verify`) `de`: a take of D and E, its compare checked for misses.
    fn take_told(&self, told: &[(usize, usize)], whole: bool, de: bool) -> (usize, usize, usize) {
        /// At least this much to read, and it is read in pieces on the wide
        /// workers, this long each at most (as [`Shadow::take_all`] cuts runs).
        /// (Round 19) `VICTORY_TOLD_WIDE_KB` (default 1024, as before; 64 at least): the threshold, for an A/B of
        /// moving more of the told copies' compare off the submitting thread (pieces of a quarter of it, 64 KiB at
        /// least, 256 KiB at most).
        static LONG_KB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let long_kb = *LONG_KB.get_or_init(|| {
            let kb = std::env::var("VICTORY_TOLD_WIDE_KB").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1024).max(64);
            if kb != 1024 {
                tracing::info!(kb, "told: the told copies' compare goes to the wide workers from this many KiB a take (VICTORY_TOLD_WIDE_KB, round 19): on");
            }
            kb
        });
        let long = long_kb << 10;
        let part = (long / 4).clamp(64 << 10, 256 << 10);
        if told.is_empty() {
            return (0, 0, 0);
        }
        let spans = crate::ledger::joined(told, crate::ledger::READ_GAP);
        let de = de && crate::ledger::de_after_verifying();
        // (U2) Taken with no compare below: what of it lies in the check's set cannot be judged.
        if de && (self.mapped || (self.sec.load(Ordering::Relaxed) != 0 && crate::sections::card_mode() == 1)) {
            crate::ledger::de_after_unchecked(&spans);
        }
        // (Engineer R3, `VICTORY_SECTION_CARD=1`) A member's told runs go as its other takes: over ahead pages by the
        // dwords title memory changed, nothing joined across bytes that did not, and the other members alike.
        if self.sec.load(Ordering::Relaxed) != 0 && crate::sections::card_mode() == 1 {
            let bytes: usize = spans.iter().map(|&(a, b)| self.take(a, b, true)).sum();
            crate::refclass::told(bytes, bytes);
            return (bytes, bytes, spans.len());
        }
        if self.mapped {
            let bytes: usize = spans.iter().map(|&(a, b)| self.copy(a, b)).sum();
            crate::refclass::told(bytes, bytes);
            return (bytes, bytes, spans.len());
        }
        let total: usize = spans.iter().map(|&(a, b)| b - a).sum();
        let mut sent: Vec<(usize, usize)> = Vec::new();
        let (mut read, mut changed) = (0, 0);
        if total >= long && crate::watch::light() {
            // A submission's hold reads megabytes of one copy: one worker for all
            // of it stood the submitting thread a millisecond a refresh (round 4).
            let mut pieces: Vec<(usize, usize)> = Vec::with_capacity(total / part + spans.len());
            for (a, b) in spans {
                let mut at = a;
                while at < b {
                    let next = (at + part).min(b);
                    pieces.push((at, next));
                    at = next;
                }
            }
            let pieces = Arc::new(pieces);
            let found: Arc<Mutex<Vec<(usize, usize, Vec<(usize, usize)>)>>> = Arc::new(Mutex::new(Vec::new()));
            let this = std::ptr::from_ref(self) as usize;
            let (all, out) = (pieces.clone(), found.clone());
            wide_each(pieces.len(), move |i| {
                // SAFETY: `wide_each` returns when every piece is done, before
                // the borrow of `self` ends. The pieces lie apart.
                let this = unsafe { &*(this as *const Shadow) };
                let piece = this.compare_in(all[i].0, all[i].1, whole, de);
                out.lock().unwrap_or_else(|e| e.into_inner()).push(piece);
            });
            let found = std::mem::take(&mut *found.lock().unwrap_or_else(|e| e.into_inner()));
            for (r, c, runs) in found {
                read += r;
                changed += c;
                sent.extend(runs);
            }
            sent.sort_unstable();
        } else {
            for (a, b) in spans {
                let (r, c, runs) = self.compare_in(a, b, whole, de);
                read += r;
                changed += c;
                sent.extend(runs);
            }
        }
        for &(a, b) in &sent {
            self.changed(a, b);
        }
        let runs = sent.len();
        self.card_changed_runs(sent.into_iter());
        crate::refclass::told(read, changed);
        (read, changed, runs)
    }

    /// Of [`Shadow::take_told`]: title memory `[a, b)` (inside the buffer)
    /// read, compared with the CPU side, and what differs put in. (bytes read,
    /// bytes changed, the copy's offsets of what changed, joined across gaps of
    /// up to `ledger::SEND_GAP` bytes.)
    fn compare_in(&self, a: usize, b: usize, whole: bool, de: bool) -> (usize, usize, Vec<(usize, usize)>) {
        thread_local! {
            /// Title memory as read.
            static TITLE: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        let start = self.start as usize;
        let n = b - a;
        let mut changed = 0;
        let mut sent: Vec<(usize, usize)> = Vec::new();
        TITLE.with_borrow_mut(|title| {
            if title.len() < n {
                title.resize(n, 0);
            }
            let title = &mut title[..n];
            // (Pages that are not there read as zeros.)
            crate::host::copy_mapped(title.as_mut_ptr(), a as *const u8, n, false);
            // SAFETY: inside the mapping of the copy's CPU side (the span lies in
            // the refreshed range, inside the buffer), which nothing else reads
            // or writes there: no shader's range holds it, and the pieces of a
            // refresh lie apart.
            let held = unsafe { std::slice::from_raw_parts_mut(self.data.add(a - start), n) };
            // (Round 11, review 3) Where the old path sends only the dwords that changed (a copy shaders store in,
            // `VICTORY_SEND_CHANGED`), so does this, with nothing joined across unchanged bytes.
            let exact = self.changes_only.load(Ordering::Relaxed) || send_changed();
            let runs = if whole {
                vec![(0, n)]
            } else if exact {
                dword_runs(a, held, title, 0)
            } else {
                lines_changed(a, held, title, crate::ledger::SEND_GAP)
            };
            // (U2, `VICTORY_DE_AFTER=verify`) What differs, before it goes in, against E's allocations not yet written
            // back: the misses.
            if de {
                crate::ledger::de_after_compared(a, title, held, &runs, (start, start + self.len as usize));
            }
            // (Round 20b) Lines a GPU write may have changed on the card and the title told since: whole, not compared.
            let forced = self.forced_lines(a, b, true);
            let runs = if forced.is_empty() || whole { runs } else { merge_runs(runs, forced) };
            let gap = if exact { 0 } else { crate::ledger::SEND_GAP };
            for (o, len) in runs {
                held[o..o + len].copy_from_slice(&title[o..o + len]);
                changed += len;
                let at = a - start + o;
                match sent.last_mut() {
                    Some(last) if at <= last.1 + gap => last.1 = last.1.max(at + len),
                    _ => sent.push((at, at + len)),
                }
            }
        });
        (n, changed, sent)
    }

    /// [`Shadow::update_free`] of memory the write watch or the guards track.
    /// (Round 24, `VICTORY_CLEAN_COUNT=1|verify`) The counter first: a range it calls clean is not asked or walked
    /// (`1`); with `verify` it is, the walk comparing what it takes ([`Shadow::cc_claimed_runs`]). A walk that took
    /// everything stale with nothing moving over the range meanwhile leaves a proof.
    fn update_tracked(&self, from: usize, to: usize) -> usize {
        let cc = crate::round24::clean_count();
        if cc == 0 {
            return self.update_tracked_old(from, to, 0);
        }
        let (clean, n) = self.cc_look(from, to);
        if !clean {
            return self.update_tracked_old(from, to, n);
        }
        if cc == 1 {
            crate::round24::count(crate::round24::L_IN_REFRESH, 1);
            return 0;
        }
        let copied = crate::round24::claimed(|| self.update_tracked_old(from, to, 0));
        if copied == 0 {
            crate::round24::count(crate::round24::V_AGREE, 1);
        }
        copied
    }

    /// [`Shadow::update_tracked`] as before round 24; `cc_n` (not 0): the number to prove the range clean with after
    /// its walk.
    fn update_tracked_old(&self, from: usize, to: usize, cc_n: u64) -> usize {
        let filter = crate::knownwrites::filter_on();
        if self.watched.load(Ordering::Relaxed) != NOT_WATCHED {
            // (Coder J, `VICTORY_KNOWN_WRITES=1`) Pages the ledger answers are left out of the asking.
            // (Merge foxM) Order of evaluation when both features are on, per refresh of a watched copy:
            //   1. KNOWN_WRITES (`update_filtered`): pages event-covered and unmarked since their take are
            //      spared here, never asked (its diag safety compare samples them first);
            //   2. the rest go to `watch::writes` in runs; there `VICTORY_GPU_ONLY=1` answers a run lying
            //      wholly on GPU-only pages from the journal (no write-watch ask, no guard; its safety net
            //      and `pagekinds::known` notes stand as without KNOWN_WRITES);
            //   3. anything else: today's write-watch / guard tracking.
            // A page spared by EITHER rule is not asked. Every GPU_ONLY journal note (`watch::note_known`)
            // also marks the KNOWN_WRITES ledger, so step 1 never spares what step 2 calls written and its
            // verify does not count those notes as misses.
            if filter {
                crate::knownwrites::count(crate::knownwrites::F_OFFERED, 1);
                if let Some(copied) = self.update_filtered(from, to) {
                    return copied;
                }
            }
            // (Coder W, `VICTORY_REFRESH_STALE=1`) A range the journal alone answers: only its stale
            // pages are looked at (one refresh in 64 goes today's way, its pages checked).
            if crate::watch::stalelog::mode() == 1 {
                static N: AtomicU64 = AtomicU64::new(0);
                if N.fetch_add(1, Ordering::Relaxed) % 64 != 0
                    && let Some(now) = crate::watch::journal_answer(from, to)
                {
                    let began = std::time::Instant::now();
                    let copied = self.take_stale(from, to, now);
                    crate::copystep::rsplit(crate::copystep::R_FAST, began, 0);
                    self.refresh_check(from, to);
                    return copied;
                }
            }
            let asking = filter.then(std::time::Instant::now);
            // (Coder W, `VICTORY_REFRESH_ACCOUNT=1`) Per copy: time, bytes taken, why pages were taken again.
            let accounted = crate::copystep::account_on().then(std::time::Instant::now);
            // A stamp for the entire range also covers its partial edge pages.
            // Keep it with the answer in case a concurrent refresh replaces the range stamp.
            let covered_since = if crate::watch::cold_spans()
                && to - from >= crate::watch::CHUNK_PAGES * PAGE
                && crate::watch::light()
                && !crate::knownwrites::on()
                && crate::watch::stalelog::mode() == 0
            {
                self.ranged(from, to)
            } else {
                0
            };
            let asked_at = std::time::Instant::now();
            let answer = crate::watch::buffer_writes(self.span(), from, to, covered_since);
            crate::copystep::rsplit(crate::copystep::R_OLD_ASK, asked_at, 0);
            if let Some(asking) = asking {
                crate::knownwrites::count(crate::knownwrites::F_BASE_ASKS, 1);
                crate::knownwrites::count(crate::knownwrites::F_BASE_NS, asking.elapsed().as_nanos() as u64);
            }
            if let Some((now, written)) = answer {
                // (A range whose blocks rest after a write has no guard now.)
                let guarded = crate::watch::guarded(from, to) || self.watched.load(Ordering::Relaxed) == GUARDED;
                self.watched.store(if guarded { GUARDED } else { 1 }, Ordering::Relaxed);
                let walked_at = std::time::Instant::now();
                let copied = self.copy_stale(from, to, now, &written, covered_since);
                crate::copystep::rsplit(crate::copystep::R_OLD_WALK, walked_at, 0);
                // (Round 24) Everything stale in the range is taken: current as of `cc_n` unless something moved.
                if cc_n != 0 {
                    let made = self.cc_cell().prove(from, to, cc_n);
                    crate::round24::count(if made { crate::round24::P_WALK } else { crate::round24::P_LATE }, 1);
                }
                self.refresh_check(from, to);
                if let Some(at) = accounted {
                    crate::copystep::refreshed(self.start, self.len, (to - from) as u64, copied as u64, at.elapsed().as_nanos() as u64);
                }
                #[cfg(feature = "diagnostics")]
                {
                    use crate::copystat::{C, add};
                    add(C::Checked, (to - from) as u64);
                    add(C::Unchanged, (to - from).saturating_sub(copied) as u64);
                }
                return copied;
            }
            self.watched.store(NOT_WATCHED, Ordering::Relaxed);
        } else if filter {
            crate::knownwrites::count(crate::knownwrites::F_OFFERED, 1);
            crate::knownwrites::not_filtered(crate::knownwrites::NOT_WATCHED);
        }
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::WholeBytes, (to - from) as u64);
        crate::lockmeter::whole(from, to);
        crate::refclass::whole(to - from);
        #[cfg(feature = "diagnostics")]
        let started = std::time::Instant::now();
        self.copy(from, to);
        #[cfg(feature = "diagnostics")]
        crate::copystat::whole(from, to - from, started.elapsed().as_micros() as u64);
        to - from
    }

    /// (Coder J, `VICTORY_KNOWN_WRITES=1`) [`Shadow::update_free`] of a
    /// watched range with the ledger as a filter: pages taken before that the
    /// ledger has event-covered and unmarked since their take are not written
    /// (`knownwrites::spared`) and are neither asked about nor taken; the
    /// rest, in runs (spared gaps of up to 8 pages inside a run are asked
    /// with it), go the usual way. With diagnostics a spared page is now and
    /// then compared with the copy (safety compare): one that differs is
    /// taken and its copy watched whole from then on. `None`: nothing spared
    /// (the usual path follows).
    fn update_filtered(&self, from: usize, to: usize) -> Option<usize> {
        // Standing aside (cost limit) or windows overflowed: counted, today's tracking.
        if !crate::knownwrites::gate() {
            return None;
        }
        let gap = crate::knownwrites::gap();
        let base = self.start as usize / PAGE;
        let (first, last) = (from / PAGE, (to - 1) / PAGE);
        let pages: Vec<(usize, u64)> = {
            let copied = self.copied.lock().unwrap_or_else(|e| e.into_inner());
            let ranged = if crate::watch::light() { self.ranged(from, to) } else { 0 };
            let (start, end) = (self.start as usize, (self.start + self.len) as usize);
            (first..=last)
                .map(|page| {
                    // Only whole pages of the copy are noted as taken.
                    let whole = (page * PAGE).max(start) >= from && ((page + 1) * PAGE).min(end) <= to;
                    let taken = copied.get(page - base).copied().unwrap_or(0).max(ranged);
                    (page, if whole { taken } else { 0 })
                })
                .collect()
        };
        let mut spared = crate::knownwrites::spared(&pages, from, to);
        // (Its reason is counted there.)
        if !spared.iter().any(|&s| s) {
            return None;
        }
        use crate::knownwrites::{F_ASK_NS, F_ASKS, F_BYTES, F_GAP, F_NO_ASK, F_PAGES, F_REFRESHES, count};
        count(F_REFRESHES, 1);
        let clip = |page: usize| ((page * PAGE).max(from), ((page + 1) * PAGE).min(to));
        // The safety compare (diagnostics): spared pages that differ from the copy are taken.
        let mut stale: Vec<(usize, usize)> = Vec::new();
        #[cfg(feature = "diagnostics")]
        {
            let start = self.start as usize;
            let kind = crate::lockmeter::kind(self.window, self.mapped, self.card.is_some());
            for (k, &(page, _)) in pages.iter().enumerate() {
                if !spared[k] {
                    continue;
                }
                let (a, b) = clip(page);
                if !crate::knownwrites::safety_due((b - a) as u64) {
                    continue;
                }
                let mut title = vec![0u8; b - a];
                if !crate::host::read_into(a as *const u8, &mut title) {
                    continue;
                }
                // SAFETY: inside the copy's CPU side (the page lies in the
                // refreshed range, inside the buffer); read only.
                let held = unsafe { std::slice::from_raw_parts(self.data.add(a - start).cast_const(), b - a) };
                if held != &title[..] {
                    crate::knownwrites::stale(self.id, kind, self.start, self.len, page, (b - a) as u64);
                    spared[k] = false;
                    stale.push((a, b));
                }
            }
        }
        // Runs of pages to ask about: (first index, last index), spared gaps of up to `gap` pages joined.
        let runs = ask_runs(&spared, gap);
        // Spared pages asked anyway, in a run.
        count(F_GAP, runs.iter().map(|&(i, j)| spared[i..=j].iter().filter(|&&s| s).count() as u64).sum());
        // Spared in the end: in no run.
        let mut kept = vec![true; pages.len()];
        for &(i, j) in &runs {
            kept[i..=j].fill(false);
        }
        let spared_bytes: usize = kept.iter().zip(&pages).filter(|(s, _)| **s).map(|(_, &(p, _))| clip(p).1 - clip(p).0).sum();
        count(F_PAGES, kept.iter().filter(|&&s| s).count() as u64);
        count(F_BYTES, spared_bytes as u64);
        if runs.is_empty() {
            count(F_NO_ASK, 1);
        }
        let mut bytes = 0;
        for &(a, b) in &stale {
            bytes += self.copy(a, b);
        }
        for (i, j) in runs {
            let (a, b) = (clip(pages[i].0).0, clip(pages[j].0).1);
            count(F_ASKS, 1);
            let asking = std::time::Instant::now();
            let answer = crate::watch::buffer_writes(self.span(), a, b, 0);
            count(F_ASK_NS, asking.elapsed().as_nanos() as u64);
            match answer {
                Some((now, written)) => {
                    let guarded = crate::watch::guarded(a, b) || self.watched.load(Ordering::Relaxed) == GUARDED;
                    self.watched.store(if guarded { GUARDED } else { 1 }, Ordering::Relaxed);
                    let copied = self.copy_stale(a, b, now, &written, 0);
                    self.refresh_check(a, b);
                    #[cfg(feature = "diagnostics")]
                    {
                        use crate::copystat::{C, add};
                        add(C::Checked, (b - a) as u64);
                        add(C::Unchanged, (b - a).saturating_sub(copied) as u64);
                    }
                    bytes += copied;
                }
                None => {
                    // Not watched (any more): this run whole, the next refresh the usual way.
                    self.watched.store(NOT_WATCHED, Ordering::Relaxed);
                    crate::lockmeter::whole(a, b);
                    bytes += self.copy(a, b);
                }
            }
        }
        #[cfg(feature = "diagnostics")]
        {
            use crate::copystat::{C, add};
            add(C::Checked, spared_bytes as u64);
            add(C::Unchanged, spared_bytes as u64);
        }
        Some(bytes)
    }

    /// Diagnostic (`VICTORY_REFRESH_CHECK=1`; off by default): after a
    /// refresh of `[from, to)` that trusted the write watch or the guards,
    /// the first 256 bytes of every 64 KiB block of it are read from title
    /// memory and compared with the copy. A block that differs on three
    /// refreshes in a row was changed with nothing to tell of it (a write
    /// through another view of its pages, as DirectStorage's page
    /// destinations make) and the card reads old bytes there: said with
    /// the copy and the address. One that differs once is a write of the
    /// title's that arrived between the refresh and the look.
    fn refresh_check(&self, from: usize, to: usize) {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var_os("VICTORY_REFRESH_CHECK").is_some_and(|v| v == "1")) {
            return;
        }
        const SAMPLE: usize = 256;
        // Blocks found differing: how many refreshes in a row.
        static DIFFERING: Mutex<Option<std::collections::HashMap<usize, u32>>> = Mutex::new(None);
        static SAID: AtomicU64 = AtomicU64::new(0);
        let start = self.start as usize;
        let mut title = [0u8; SAMPLE];
        let mut at = from;
        while at < to {
            let n = SAMPLE.min(to - at);
            if crate::host::read_into(at as *const u8, &mut title[..n]) {
                // SAFETY: `[from, to)` lies inside the buffer (`update`),
                // so these bytes are inside the copy's mapping.
                let copy = unsafe { std::slice::from_raw_parts(self.data.add(at - start).cast_const(), n) };
                let mut map = DIFFERING.lock().unwrap_or_else(|e| e.into_inner());
                let map = map.get_or_insert_with(Default::default);
                if copy == &title[..n] {
                    map.remove(&at);
                } else {
                    let times = map.entry(at).or_insert(0);
                    *times += 1;
                    if *times == 3 {
                        let said = SAID.fetch_add(1, Ordering::Relaxed) + 1;
                        if said <= 64 || said.is_power_of_two() {
                            tracing::warn!(
                                said,
                                copy = self.id,
                                copy_start = format_args!("{start:#x}"),
                                copy_bytes = self.len,
                                address = format_args!("{at:#x}"),
                                refreshed = format_args!("{from:#x}..{to:#x}"),
                                on_the_card = self.card.is_some(),
                                window = self.window,
                                "a host copy of title memory is stale after its refresh, three times in a row:                                  the memory changed with nothing to tell of it (VICTORY_REFRESH_CHECK=1)"
                            );
                        }
                    }
                }
            }
            // The first bytes of the next 64 KiB block.
            at = (at / PAGE + 1) * PAGE;
        }
    }

    /// Copies the pages of `[from, to)` written after their last copy
    /// (`written`: last writes by page, in page order; `now`: this
    /// asking), whole pages within the buffer.
    fn copy_stale(&self, from: usize, to: usize, now: u64, written: &[(usize, u64)], covered_since: u64) -> usize {
        // (Fox port C, F21 chunk meter) What our refreshes take from the title's chunk segment.
        crate::chunks::refreshed(from, to);
        let base = self.start as usize / PAGE;
        let mut copied = self.copied.lock().unwrap_or_else(|e| e.into_inner());
        // Pages the range holds in part are never noted in `copied`, and
        // were copied again at every refresh of the range, written or not:
        // of the heap's buffer views alone two ends for each of 4,400
        // copies, every frame. A range that was taken whole, and not written
        // since, is as it was.
        let ranged = if crate::watch::light() { self.ranged(from, to).max(covered_since) } else { 0 };
        let (mut runs, mut run) = (Vec::new(), None::<(usize, usize, bool)>);
        // Pages taken before and written since: in the order of their runs.
        let mut again_at: Vec<(usize, u64)> = Vec::new();
        // (Coder J, `VICTORY_KNOWN_WRITES`) Every page taken before, with the old tracking's answer.
        let known_writes = crate::knownwrites::on();
        let mut seen: Vec<(usize, u64, u64)> = Vec::new();
        let last = (to - 1) / PAGE;
        let first_page = from / PAGE;
        let (dense, sparse) = if covered_since == 0 { (first_page..last + 1, &[][..]) } else { (first_page..first_page, written) };
        let mut writes = written.iter().copied().peekable();
        let pages = dense.map(|page| (page, writes.next_if(|&(p, _)| p == page).map_or(0, |(_, stamp)| stamp)));
        for (page, write) in pages.chain(sparse.iter().copied()) {
            let at = &mut copied[page - base];
            let taken = (*at).max(ranged);
            if known_writes && taken != 0 {
                seen.push((page, taken, write));
            }
            if taken == 0 || write > taken {
                // A page only partly in the range is copied in part: it
                // stays stale for the rest.
                let (start, end) = (self.start as usize, (self.start + self.len) as usize);
                if (page * PAGE).max(start) >= from && ((page + 1) * PAGE).min(end) <= to {
                    *at = now;
                }
                // Cut where pages taken before meet pages never taken.
                let again = taken != 0;
                if again {
                    again_at.push((page, taken));
                }
                if let Some((first, end, known)) = run
                    && (end != page || known != again)
                {
                    runs.push(((first * PAGE).max(from), (end * PAGE).min(to), known));
                    run = None;
                }
                let first = run.map_or(page, |(first, _, _)| first);
                run = Some((first, page + 1, again));
            } else if let Some((first, end, known)) = run.take() {
                runs.push(((first * PAGE).max(from), (end * PAGE).min(to), known));
            }
        }
        // Cut to the range: next to it shaders may be writing the copy.
        if let Some((first, end, known)) = run {
            runs.push(((first * PAGE).max(from), (end * PAGE).min(to), known));
        }
        let parts = crate::watch::parts_written(&again_at);
        // (Coder W, diagnostics) Pages walked against pages taken: what a stale set could save.
        #[cfg(feature = "diagnostics")]
        crate::copystep::walked(
            if covered_since == 0 { last + 1 - first_page } else { written.len() },
            runs.iter().map(|r| (r.1 - r.0).div_ceil(PAGE)).sum::<usize>(),
            written.len(),
        );
        if crate::copystep::account_on() {
            let first = runs.iter().filter(|r| !r.2).map(|r| (r.1 - r.0).div_ceil(PAGE) as u64).sum();
            crate::copystep::found(&again_at, first);
        }
        if known_writes && !seen.is_empty() {
            let seen: Vec<crate::knownwrites::Seen> = seen
                .into_iter()
                .map(|(page, taken, write)| {
                    let parts = again_at.binary_search_by_key(&page, |a| a.0).map_or(0, |i| parts[i]);
                    crate::knownwrites::Seen { page, taken, write, parts }
                })
                .collect();
            // (Mapped windows too: every filter miss is to be classed.)
            let start = self.start as usize;
            let compare = |a: usize, b: usize| -> Option<bool> {
                let mut title = vec![0u8; b - a];
                if !crate::host::read_into(a as *const u8, &mut title) {
                    return None;
                }
                // SAFETY: inside the copy's CPU side (the pages lie in the
                // refreshed range, inside the buffer); read only, before the take.
                let held = unsafe { std::slice::from_raw_parts(self.data.add(a - start).cast_const(), b - a) };
                Some(held != &title[..])
            };
            let kind = crate::lockmeter::kind(self.window, self.mapped, self.card.is_some());
            crate::knownwrites::verify(self.id, kind, self.start, self.len, from, to, &seen, &compare);
        }
        let runs = by_parts(runs, &again_at, &parts);
        // (Coder W, `VICTORY_REFRESH_STALE=verify`) Today's pages against the stale set's, then
        // the stale pages wholly in the range are current.
        if crate::watch::stalelog::mode() != 0 {
            // Everything noted up to now, this refresh's own asking's finds too; what came after
            // its answer (`now`) stays stale.
            let later = self.stale_pull(now);
            let mut truth: Vec<usize> = Vec::new();
            for &(a, b, _) in &runs {
                truth.extend(a / PAGE..b.div_ceil(PAGE));
            }
            let stale = self.stale_pages(from, to);
            crate::stalecheck::verify(self.id, self.start, self.len, from, to, &truth, &stale);
            self.stale_taken(from, to);
            self.stale_mark(&later);
        }
        // (Coder H, F23, `VICTORY_LOCK_METER=1`) What the watch found written, classed.
        if crate::lockmeter::on() {
            let kind = crate::lockmeter::kind(self.window, self.mapped, self.card.is_some());
            let check = crate::lockmeter::found(self.id, self.start, self.len, kind, &runs, &again_at);
            // Whether those bytes really changed since the copy took them.
            let start = self.start as usize;
            for (a, b, class) in check {
                if self.mapped {
                    crate::lockmeter::not_compared((b - a) as u64);
                    continue;
                }
                let mut title = vec![0u8; b - a];
                if crate::host::read_into(a as *const u8, &mut title) {
                    // SAFETY: inside the copy's CPU side (the runs lie in the
                    // buffer); read only, before the take below.
                    let held = unsafe { std::slice::from_raw_parts(self.data.add(a - start).cast_const(), b - a) };
                    crate::lockmeter::compared(class, (b - a) as u64, crate::lockmeter::changed_bytes(held, &title));
                }
            }
        }
        // (Round 24, `VICTORY_CLEAN_COUNT=verify`) A refresh the counter called clean: what it takes, compared first.
        if crate::round24::is_claimed() && !runs.is_empty() {
            self.cc_claimed_runs(from, to, &runs);
        }
        let took = std::time::Instant::now();
        let bytes = self.take_all(runs);
        crate::copystep::rsplit(crate::copystep::R_OLD_TAKE, took, bytes);
        if crate::watch::light() {
            // All of the range is in the copy as of this asking.
            let mut ranged = self.ranged.lock().unwrap_or_else(|e| e.into_inner());
            ranged[0] = (from, to, now);
            if to - from >= ranged[1].1 - ranged[1].0 {
                ranged[1] = (from, to, now);
            }
        }
        bytes
    }

    /// [`Shadow::take`] of `runs` (from, to, known), on several threads if
    /// they are long: the big heap's copy has some 4 MB of them in each of
    /// 14 refreshes a frame, on one thread while the others had nothing.
    fn take_all(&self, runs: Vec<(usize, usize, bool)>) -> usize {
        const LONG: usize = 1 << 20;
        const PART: usize = 256 << 10;
        let bytes = runs.iter().map(|r| r.1 - r.0).sum();
        if bytes < LONG || !crate::watch::light() {
            for (from, to, known) in runs {
                self.take(from, to, known);
            }
            return bytes;
        }
        let mut parts = Vec::with_capacity(bytes / PART + runs.len());
        for (from, to, known) in runs {
            let mut at = from;
            while at < to {
                // Whole pages to a part.
                let next = ((at / PAGE) * PAGE + PART).min(to);
                parts.push((at, next, known));
                at = next;
            }
        }
        let this = std::ptr::from_ref(self) as usize;
        wide_each(parts.len(), move |i| {
            // SAFETY: `wide_each` returns when every part is done, before
            // the borrow of `self` ends. The parts lie apart.
            let this = unsafe { &*(this as *const Shadow) };
            let (from, to, known) = parts[i];
            this.take(from, to, known);
        });
        bytes
    }

    /// What shaders wrote in `[from, to)` (offsets) was put into title memory.
    fn note_landing(&self, from: usize, to: usize) {
        // (Round 24) As in `copy_back_with`.
        self.cc_bump(crate::round24::B_LANDED);
        let first = self.start as usize / KERNEL_PAGE;
        let pages = (self.start as usize + from) / KERNEL_PAGE - first..(self.start as usize + to).div_ceil(KERNEL_PAGE) - first;
        let mut bits = self.landings.lock().unwrap_or_else(|e| e.into_inner());
        if bits.is_empty() {
            let all = (self.start + self.len).div_ceil(KERNEL_PAGE as u64) as usize - first;
            bits.resize(all.div_ceil(64), 0);
        }
        for page in pages {
            bits[page / 64] |= 1 << (page % 64);
        }
        self.landing.store(true, Ordering::Release);
    }

    /// [`Shadow::take`] of `[from, to)`, which the copy held before and which
    /// is written since: where it may be only the landing that wrote it, the
    /// 4 KiB that title memory and the CPU's side have alike are left as they
    /// are, and nothing of them is sent ([`land_echo`]).
    fn take_landed(&self, from: usize, to: usize) -> usize {
        thread_local! {
            static TITLE: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        let start = self.start as usize;
        let first = start / KERNEL_PAGE;
        // Runs of pages noted, and not noted (any more).
        let mut runs: Vec<(usize, usize, bool)> = Vec::new();
        {
            let mut bits = self.landings.lock().unwrap_or_else(|e| e.into_inner());
            let mut at = from;
            while at < to {
                let next = ((at / KERNEL_PAGE + 1) * KERNEL_PAGE).min(to);
                let page = at / KERNEL_PAGE - first;
                let noted = bits.get(page / 64).is_some_and(|word| word >> (page % 64) & 1 != 0);
                // (A page looked at in part is looked at again.)
                if noted && next - at == KERNEL_PAGE {
                    bits[page / 64] &= !(1 << (page % 64));
                }
                match runs.last_mut() {
                    Some(last) if last.2 == noted && next - last.0 <= PAGE => last.1 = next,
                    _ => runs.push((at, next, noted)),
                }
                at = next;
            }
        }
        TITLE.with_borrow_mut(|title| {
            for (from, to, noted) in runs {
                if !noted {
                    self.copy(from, to);
                    continue;
                }
                title.resize(to - from, 0);
                // (Pages that are not there read as zeros.)
                crate::host::copy_mapped(title.as_mut_ptr(), from as *const u8, to - from, false);
                let mut at = from;
                while at < to {
                    let next = ((at / KERNEL_PAGE + 1) * KERNEL_PAGE).min(to);
                    let title = &title[at - from..next - from];
                    // SAFETY: inside the mapping of the copy's CPU side, which
                    // nothing else reads or writes there: no shader's range
                    // holds it, and the parts of a refresh lie apart.
                    let held = unsafe { std::slice::from_raw_parts_mut(self.data.add(at - start), next - at) };
                    if title == held {
                        ECHO[0].fetch_add((next - at) as u64, Ordering::Relaxed);
                    } else {
                        ECHO[1].fetch_add((next - at) as u64, Ordering::Relaxed);
                        held.copy_from_slice(title);
                        self.changed(at - start, next - start);
                        self.card_changed(at - start, next - start);
                    }
                    at = next;
                }
            }
        });
        to - from
    }

    /// Copies title memory `[from, to)` (inside the buffer) into the copy;
    /// `known`: the copy held it before ([`send_changed`]).
    fn take(&self, from: usize, to: usize, known: bool) -> usize {
        // (Engineer R3, `VICTORY_SECTION_CARD=1`) A member's ahead pages go up by the dwords title memory changed
        // ([`Shadow::take_merged`]: the card holds the shaders' newer bytes there); the rest as before.
        if self.sec.load(Ordering::Relaxed) != 0
            && let Some((gaps, ahead)) = crate::sections::take_split(self, from, to)
        {
            let mut n: usize = gaps.into_iter().map(|(a, b)| self.take(a, b, known)).sum();
            for (a, b) in ahead {
                n += self.take_merged(a, b);
                crate::sections::taken(self, a, b);
            }
            return n;
        }
        // (R2, `VICTORY_BACK_ON_MAP=1`) What the card wrote there and title memory has not got lands first.
        if self.bom.load(Ordering::Relaxed) == 1 {
            crate::host::backonmap::before_take(self, from, to);
        }
        // (Engineer R3, `VICTORY_SECTION_CARD`) A member's ahead pages land first.
        if self.sec.load(Ordering::Relaxed) != 0 {
            crate::sections::before_take(self, from, to);
        }
        thread_local! {
            /// A page of title memory, as read.
            static TITLE: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        let Some(card) = self.card.as_ref().filter(|_| self.changes_only.load(Ordering::Relaxed) || send_changed()) else {
            if known && self.card.is_some() && self.landing.load(Ordering::Acquire) && land_echo() && !crate::host::upcheck::on() {
                return self.take_landed(from, to);
            }
            return self.copy(from, to);
        };
        let whole = !known && card.before.lock().unwrap_or_else(|e| e.into_inner()).is_none();
        let start = self.start as usize;
        TITLE.with_borrow_mut(|title| {
            title.resize(PAGE, 0);
            let mut at = from;
            while at < to {
                let n = (PAGE - at % PAGE).min(to - at);
                let title = &mut title[..n];
                // (Pages that are not there read as zeros.)
                crate::host::copy_mapped(title.as_mut_ptr(), at as *const u8, n, false);
                // SAFETY: inside the mapping of the copy's CPU side, which
                // nothing else reads or writes there (the card copies from
                // it): no shader's range holds it, and the parts of a
                // refresh lie apart.
                let held = unsafe { std::slice::from_raw_parts_mut(self.data.add(at - start), n) };
                let was = crate::host::upcheck::on().then(|| held.to_vec());
                let runs = if whole { vec![(0, n)] } else { dword_runs(at, held, title, 0) };
                // (Round 20b) A compare here too (`VICTORY_SEND_CHANGED`, a copy of changes only): what the old path
                // found written goes up whole where a GPU write may have changed the card.
                let forced = self.forced_lines(at, at + n, false);
                let runs = if forced.is_empty() || whole { runs } else { merge_runs(runs, forced) };
                for &(a, len) in &runs {
                    held[a..a + len].copy_from_slice(&title[a..a + len]);
                    self.changed(at - start + a, at - start + a + len);
                }
                self.card_changed_runs(runs.iter().map(|&(a, len)| (at - start + a, at - start + a + len)));
                if let Some(was) = was {
                    crate::host::upcheck::note(self.id, at - start, &was, held);
                }
                SEND[0].fetch_add(n as u64, Ordering::Relaxed);
                if runs.is_empty() {
                    SEND[1].fetch_add(n as u64, Ordering::Relaxed);
                }
                SEND[2].fetch_add(runs.iter().map(|r| r.1 as u64).sum(), Ordering::Relaxed);
                SEND[3].fetch_add(runs.len() as u64, Ordering::Relaxed);
                at += n;
            }
        });
        // (Engineer R3, `VICTORY_SECTION_CARD=1`) The other members showing these pages hold the same bytes.
        if self.sec.load(Ordering::Relaxed) != 0 {
            crate::sections::taken(self, from, to);
        }
        to - from
    }

    /// (Engineer R3, `VICTORY_SECTION_CARD=1`) [`Shadow::take`] of title `[from, to)`, all of it over ahead pages of a
    /// member: the card holds bytes there that title memory has not got (shaders' writes, kept on the card), and title
    /// memory may hold bytes the card has not got (written since by the title, or by one of our writers, through any
    /// view of the page). The members' CPU sides hold what last went up from title memory, alike in every member
    /// showing the page ([`crate::sections::taken`]): the dwords where title memory differs from that are the ones
    /// written since, and only they go up; the card keeps the shaders' bytes everywhere else. Nothing is fetched.
    ///
    /// What it can get wrong: a dword the shaders wrote on the card AND title memory got since that page's last take.
    /// Here title memory's value goes up, at the next take, before the next submission that binds the member. On the
    /// console the later write stays: the title's if it wrote after the shaders' write finished (as it must to read or
    /// write that memory safely), the shaders' if they wrote after the title. The second goes wrong here only if this
    /// take comes after such a later shader write, that is when the title's write is found late (through a view that
    /// is neither guarded nor watched). After the take the card, the CPU side and title memory agree, so neither check
    /// sees it then; before it the card check counts such dwords as K2 (all three differ).
    fn take_merged(&self, from: usize, to: usize) -> usize {
        thread_local! {
            /// A page of title memory, as read.
            static TITLE: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        let start = self.start as usize;
        let (mut bytes, mut count) = (0u64, 0u64);
        TITLE.with_borrow_mut(|title| {
            title.resize(PAGE, 0);
            let mut at = from;
            while at < to {
                let n = (PAGE - at % PAGE).min(to - at);
                let title = &mut title[..n];
                // (Pages that are not there read as zeros.)
                crate::host::copy_mapped(title.as_mut_ptr(), at as *const u8, n, false);
                // SAFETY: inside the mapping of the copy's CPU side, as in `take`.
                let held = unsafe { std::slice::from_raw_parts_mut(self.data.add(at - start), n) };
                let runs = word_runs(at, title, held);
                if let Some(&(a, _)) = runs.first() {
                    let word = |b: &[u8]| {
                        let mut w = [0u8; 4];
                        let k = (b.len() - a).min(4);
                        w[..k].copy_from_slice(&b[a..a + k]);
                        u32::from_le_bytes(w)
                    };
                    let changed: u64 = runs.iter().map(|r| r.1 as u64).sum();
                    crate::sections::merged_page(self, at, changed, runs.len() as u64, at + a, word(title), word(held));
                }
                for &(a, len) in &runs {
                    held[a..a + len].copy_from_slice(&title[a..a + len]);
                    self.changed(at - start + a, at - start + a + len);
                    bytes += len as u64;
                }
                count += runs.len() as u64;
                self.card_changed_runs(runs.iter().map(|&(a, len)| (at - start + a, at - start + a + len)));
                at += n;
            }
        });
        crate::sections::merged(bytes, count);
        to - from
    }

    /// Copies title memory `[from, to)`, cut to the buffer, into the copy.
    fn copy(&self, from: usize, to: usize) -> usize {
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (from, to) = (from.max(start), to.min(end));
        // (Engineer R3, `VICTORY_SECTION_CARD=1`) As in `take`: a member's ahead pages go up by the dwords title memory
        // changed.
        if self.sec.load(Ordering::Relaxed) != 0
            && from < to
            && let Some((gaps, ahead)) = crate::sections::take_split(self, from, to)
        {
            let mut n: usize = gaps.into_iter().map(|(a, b)| self.copy(a, b)).sum();
            for (a, b) in ahead {
                n += self.take_merged(a, b);
                crate::sections::taken(self, a, b);
            }
            return n;
        }
        // (R2, `VICTORY_BACK_ON_MAP=1`) As in `take`.
        if self.bom.load(Ordering::Relaxed) == 1 && from < to {
            crate::host::backonmap::before_take(self, from, to);
        }
        // (Engineer R3) As in `take`.
        if self.sec.load(Ordering::Relaxed) != 0 && from < to {
            crate::sections::before_take(self, from, to);
        }
        // SAFETY: inside the mapping (`from` and `to` are within the buffer).
        let at = unsafe { self.data.add(from - start) };
        // (Engineer R, `VICTORY_REFCLASS=1`, sampled) What the take copies, against what the copy held: the same?
        // Never for a window the CPU maps in the card's memory (reading it is slow).
        if !self.mapped && from < to && crate::refclass::sample_take() {
            thread_local! {
                static TITLE: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
            }
            TITLE.with_borrow_mut(|title| {
                title.resize(to - from, 0);
                crate::host::copy_mapped(title.as_mut_ptr(), from as *const u8, to - from, false);
                // SAFETY: inside the mapping, read only, before the copy below.
                let held = unsafe { std::slice::from_raw_parts(at.cast_const(), to - from) };
                crate::refclass::compared(held, title);
            });
        }
        if self.card.is_some() && from < to && crate::host::upcheck::on() {
            for_pieces_of(from - start, to - start, |a, b| {
                let was = self.card_held(a, b - a);
                // SAFETY: inside the mapping, as above.
                crate::host::copy_mapped(unsafe { self.data.add(a) }, (start + a) as *const u8, b - a, false);
                crate::host::upcheck::note(self.id, a, &was, &self.card_held(a, b - a));
            });
        } else {
            crate::host::copy_mapped(at, from as *const u8, to - from, false);
        }
        // After the bytes are in: a snapshot taken meanwhile is not current.
        self.changed(from - start, to - start);
        self.card_changed(from - start, to - start);
        // (Engineer R3, `VICTORY_SECTION_CARD=1`) The other members showing these pages hold the same bytes.
        if self.sec.load(Ordering::Relaxed) != 0 && from < to {
            crate::sections::taken(self, from, to);
        }
        to - from
    }

    /// (Coder W, `VICTORY_REFRESH_STALE=1`) [`Shadow::copy_stale`] of a range the journal alone
    /// answers at asking `now`, over its stale pages only: a page not stale has no note since the
    /// copy last took it (`=verify` showed today's look takes none of them).
    fn take_stale(&self, from: usize, to: usize, now: u64) -> usize {
        crate::chunks::refreshed(from, to);
        let later = self.stale_pull(now);
        let pages = self.stale_pages(from, to);
        let written = crate::watch::last_written(&pages);
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let base = start / PAGE;
        let ranged = if crate::watch::light() { self.ranged(from, to) } else { 0 };
        let mut copied = self.copied.lock().unwrap_or_else(|e| e.into_inner());
        let (mut runs, mut again_at): (Vec<(usize, usize, bool)>, Vec<(usize, u64)>) = (Vec::new(), Vec::new());
        for (&page, &write) in pages.iter().zip(&written) {
            let Some(at) = copied.get_mut(page - base) else {
                continue;
            };
            let taken = (*at).max(ranged);
            if taken != 0 && write <= taken {
                continue;
            }
            let (a, b) = ((page * PAGE).max(from), ((page + 1) * PAGE).min(to));
            if a >= b {
                continue;
            }
            if (page * PAGE).max(start) >= from && ((page + 1) * PAGE).min(end) <= to {
                *at = now;
            }
            let known = taken != 0;
            if known {
                again_at.push((page, taken));
            }
            match runs.last_mut() {
                Some(last) if last.1 == a && last.2 == known => last.1 = b,
                _ => runs.push((a, b, known)),
            }
        }
        let parts = crate::watch::parts_written(&again_at);
        let runs = by_parts(runs, &again_at, &parts);
        #[cfg(feature = "diagnostics")]
        crate::copystep::stale_walked(to.div_ceil(PAGE) - from / PAGE, pages.len(), runs.iter().map(|r| (r.1 - r.0).div_ceil(PAGE)).sum());
        let took = std::time::Instant::now();
        let bytes = self.take_all(runs);
        crate::copystep::rsplit(crate::copystep::R_FAST_TAKE, took, bytes);
        if crate::watch::light() {
            let mut ranged = self.ranged.lock().unwrap_or_else(|e| e.into_inner());
            ranged[0] = (from, to, now);
            if to - from >= ranged[1].1 - ranged[1].0 {
                ranged[1] = (from, to, now);
            }
        }
        drop(copied);
        self.stale_taken(from, to);
        self.stale_mark(&later);
        bytes
    }

    /// (Coder W, `VICTORY_REFRESH_STALE`) Reads the note log over the copy's span into its stale
    /// pages (all pages stale at the first read).
    fn stale_pull(&self, now: u64) -> Vec<usize> {
        let first = self.start as usize / PAGE;
        let last = ((self.start + self.len) as usize).div_ceil(PAGE);
        let mut st = self.stale.lock().unwrap_or_else(|e| e.into_inner());
        let (bits, pos) = st.get_or_insert_with(|| (vec![u64::MAX; (last - first).div_ceil(64)], std::collections::HashMap::new()));
        crate::watch::stalelog::pull(first, last, pos, bits, now)
    }

    /// (Coder W, `VICTORY_REFRESH_STALE`) `pages` are stale again.
    fn stale_mark(&self, pages: &[usize]) {
        if pages.is_empty() {
            return;
        }
        let first = self.start as usize / PAGE;
        let mut st = self.stale.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((bits, _)) = st.as_mut() {
            for &p in pages {
                let i = p - first;
                if let Some(w) = bits.get_mut(i / 64) {
                    *w |= 1 << (i % 64);
                }
            }
        }
    }

    /// (Coder W, `VICTORY_REFRESH_STALE`) The 64 KiB pages of `[from, to)` the stale path would
    /// take now (marked stale since the copy last took them).
    pub(crate) fn stale_pages(&self, from: usize, to: usize) -> Vec<usize> {
        let first = self.start as usize / PAGE;
        let st = self.stale.lock().unwrap_or_else(|e| e.into_inner());
        let Some((bits, _)) = st.as_ref() else {
            return (from / PAGE..to.div_ceil(PAGE)).collect();
        };
        (from / PAGE..to.div_ceil(PAGE))
            .filter(|&p| p >= first && bits.get((p - first) / 64).is_none_or(|w| w >> ((p - first) % 64) & 1 != 0))
            .collect()
    }

    /// (Coder W, `VICTORY_REFRESH_STALE`) `[from, to)` was brought up to date: its pages wholly in
    /// it (and in the copy) are not stale.
    fn stale_taken(&self, from: usize, to: usize) {
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let first = start / PAGE;
        let mut st = self.stale.lock().unwrap_or_else(|e| e.into_inner());
        let Some((bits, _)) = st.as_mut() else {
            return;
        };
        for p in from / PAGE..to.div_ceil(PAGE) {
            if (p * PAGE).max(start) >= from && ((p + 1) * PAGE).min(end) <= to {
                let i = p - first;
                if let Some(w) = bits.get_mut(i / 64) {
                    *w &= !(1 << (i % 64));
                }
            }
        }
    }

    /// Whether shaders read and write this copy in the card's own memory
    /// ([`cards`]).
    pub(crate) fn carded(&self) -> bool {
        self.card.is_some()
    }

    /// (R2, `crate::host::backonmap`) Its copy-back-on-map state: 0 not looked at, 1 a candidate, 2 not one.
    pub(crate) fn bom_state(&self) -> &AtomicU8 {
        &self.bom
    }

    /// (R2) The frame it was last looked at as a candidate.
    pub(crate) fn bom_checked(&self) -> &AtomicU64 {
        &self.bom_checked
    }

    /// (R2) The change counts at its last look.
    pub(crate) fn bom_stamp(&self) -> &AtomicU64 {
        &self.bom_stamp
    }

    /// (R2) Its pieces (`backonmap::PIECE`) whose bytes the card wrote and title memory has not got, a bit each.
    pub(crate) fn bom_ahead(&self) -> &[AtomicU64] {
        self.bom_ahead.get_or_init(|| {
            let pieces = (self.len as usize).div_ceil(crate::host::backonmap::PIECE);
            (0..pieces.div_ceil(64)).map(|_| AtomicU64::new(0)).collect()
        })
    }

    /// (R2, `crate::host::backonmap`) Whether the copy can keep its shader writes on the card until the title maps
    /// them: `Ok` with the other title views of its pages (address ranges, joined; the GPU views' pages are the
    /// title's CPU views' too), `Err` with why not (`backonmap::R_*`). Each other view must be write-combined memory
    /// (the CPU does not read results there: uncached on the console too), and no other title buffer and no placed
    /// texture's copy may lie over the copy or over another view of its pages.
    pub(crate) fn bom_refusal(&self) -> Result<Vec<(usize, usize)>, usize> {
        use crate::host::backonmap as bom;
        if self.card.is_none() {
            return Err(bom::R_NOT_CARD);
        }
        if self.window || self.mapped || self.place.is_some() || self.graphics_shared || self.graphics_view_source.is_some() {
            return Err(bom::R_PLACE);
        }
        if (170u64 << 20..=180u64 << 20).contains(&self.len) {
            return Err(bom::R_GRAPHICS);
        }
        if self.len < bom::SMALLEST {
            return Err(bom::R_SMALL);
        }
        if !self.write_combined() {
            return Err(bom::R_NOT_WC);
        }
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let arena = crate::wcread::span();
        let in_arena = |a: usize, b: usize| arena.0 < arena.1 && arena.0 < b && a < arena.1;
        if in_arena(start, end) {
            return Err(bom::R_ARENA);
        }
        let k64 = 64 << 10;
        let mut others: Vec<(usize, usize)> = Vec::new();
        if crate::inplace::shown_twice(start / k64, end.div_ceil(k64)) {
            let elsewhere = crate::inplace::shown_elsewhere(start, end);
            // A page shown in very many views (`watch::MANY_VIEWS`) is not in the answer: not followed.
            let twice = (start / k64..end.div_ceil(k64)).filter(|&b| crate::inplace::shown_twice(b, b + 1)).count();
            if elsewhere.len() < twice {
                return Err(bom::R_TWICE);
            }
            let mut all: Vec<usize> = elsewhere.into_iter().flat_map(|(_, at)| at).map(|a| a & !(k64 - 1)).collect();
            all.sort_unstable();
            all.dedup();
            for a in all {
                match others.last_mut() {
                    Some(last) if last.1 == a => last.1 = a + k64,
                    _ => others.push((a, a + k64)),
                }
            }
        }
        if let Some(o) = other_over(Some(self), self.start, self.start + self.len) {
            bom_said_other(self, (self.start, self.start + self.len), o);
            return Err(bom::R_OTHER);
        }
        if crate::resource::texture_copy_meets(self.start, self.start + self.len) {
            return Err(bom::R_TEXTURE);
        }
        for &(a, b) in &others {
            if !is_write_combined(a as u64, (b - a) as u64) || in_arena(a, b) {
                return Err(bom::R_TWICE);
            }
            if let Some(o) = other_over(None, a as u64, b as u64) {
                bom_said_other(self, (a as u64, b as u64), o);
                return Err(bom::R_OTHER);
            }
            if crate::resource::texture_copy_meets(a as u64, b as u64) {
                return Err(bom::R_TEXTURE);
            }
        }
        Ok(others)
    }

    /// (R2, `crate::host::backonmap`) The card's bytes of `[offset, offset + now.len())` (offsets in the copy), just
    /// fetched, into title memory and the CPU side as the relay's landings merge theirs ([`merge_piece`]): a byte the
    /// card changed against the CPU side goes into both, the title's other bytes stay. Returns the bytes put into
    /// title memory.
    pub(crate) fn bom_land(&self, offset: usize, now: &[u8]) -> usize {
        let _merging = self.merging.read().unwrap_or_else(|e| e.into_inner());
        let start = self.start as usize;
        let end = (self.len as usize).min(offset + now.len());
        let mut title = vec![0u8; KERNEL_PAGE];
        let mut put = 0;
        let mut at = offset;
        while at < end {
            let next = ((at / KERNEL_PAGE + 1) * KERNEL_PAGE).min(end);
            let n = next - at;
            let title = &mut title[..n];
            crate::host::copy_mapped(title.as_mut_ptr(), (start + at) as *const u8, n, false);
            let was = title.to_vec();
            // SAFETY: inside the mapping of the copy's CPU side.
            let held = unsafe { std::slice::from_raw_parts_mut(self.data.add(at), n) };
            if merge_piece(&now[at - offset..next - offset], held, title) {
                put += put_changed(start + at, &was, title);
            }
            at = next;
        }
        put
    }

    /// (Engineer R) Of a copy in the card's memory, the copy itself (its `Arc`).
    pub(crate) fn card_me(&self) -> Option<Arc<Shadow>> {
        self.card.as_ref()?.me.get()?.upgrade()
    }

    /// Shaders store in it what is not declared: from here on only the dwords
    /// the title changes go up ([`by_address`]).
    pub(crate) fn keep_stores(&self) {
        self.changes_only.store(true, Ordering::Relaxed);
    }

    /// Offsets `[from, to)` go up again whole, as the CPU's side has them.
    pub(crate) fn resend(&self, from: usize, to: usize) {
        self.card_changed(from, to);
    }

    /// The CPU side's bytes at offsets `[from, to)` changed: they go to the
    /// card's side before the next submission.
    fn card_changed(&self, from: usize, to: usize) {
        self.card_changed_runs(std::iter::once((from, to)));
    }

    /// [`Shadow::card_changed`] of each of `runs`.
    fn card_changed_runs(&self, runs: impl Iterator<Item = (usize, usize)>) {
        let Some(card) = &self.card else {
            return;
        };
        let mut runs = runs.filter(|r| r.0 < r.1).peekable();
        if runs.peek().is_none() {
            return;
        }
        // (Round 20, `VICTORY_CARD_CHECK=1`) Per 64 KiB block of the graphics buffer's copy: the drain and the path of its
        // last send, for the card check's samples.
        #[cfg(feature = "diagnostics")]
        let stamps = crate::host::card_check_on() && (170u64 << 20..=180u64 << 20).contains(&self.len);
        #[cfg(feature = "diagnostics")]
        let mut stamped: Vec<(usize, usize)> = Vec::new();
        let mut dirty = card.dirty.lock().unwrap_or_else(|e| e.into_inner());
        for (from, to) in runs {
            #[cfg(feature = "diagnostics")]
            if stamps {
                stamped.push((from, to));
            }
            match dirty.last_mut() {
                Some(last) if from <= last.1 && to >= last.0 => *last = (last.0.min(from), last.1.max(to)),
                _ => dirty.push((from, to)),
            }
        }
        Self::touch_card(card);
        drop(dirty);
        #[cfg(feature = "diagnostics")]
        if stamps && !stamped.is_empty() {
            sent_stamp(self.id, self.len as usize, &stamped);
        }
    }

    /// (Round 20, the card check) The drain and the path of the last send into the 64 KiB block at `offset` of this
    /// copy (the graphics buffer's), if stamped.
    #[cfg(feature = "diagnostics")]
    pub(crate) fn sent_at(&self, offset: usize) -> Option<(u64, &'static str)> {
        let s = SENT.lock().unwrap_or_else(|e| e.into_inner());
        let (id, blocks) = s.as_ref()?;
        let v = *blocks.get(offset >> 16).filter(|_| *id == self.id)?;
        (v != 0).then(|| (v >> 4, VIA_NAMES[(v & 15) as usize % VIA_NAMES.len()]))
    }

    /// (Round 20, the card check) Of an exempt piece of D or E: whether its view has nothing told left to take
    /// (`None`: not exempt D or E memory now).
    #[cfg(feature = "diagnostics")]
    pub(crate) fn wide_clean(&self, from: usize, to: usize) -> Option<bool> {
        let span = (self.start as usize, (self.start + self.len) as usize);
        crate::ledger::wide_piece(from).then(|| self.ledger.clean(from, to, span))
    }

    /// (Round 20b, `Host::submit` after the submission's refreshes) A list of the submission numbered by drain
    /// `drain` declared a GPU write over title memory `[from, to)` of this copy: its lines whose sends compare with the
    /// CPU side (exempt memory of the told paths; all of a copy that sends only what changed) are card unknown from
    /// here on. Bytes marked.
    pub(crate) fn card_unknown_mark(&self, from: usize, to: usize, drain: u64) -> usize {
        // (Round 24) A GPU write over it was declared: no clean proof of the copy stands.
        self.cc_bump(crate::round24::B_CARD_UNKNOWN);
        if self.card.is_none() || !crate::ledger::card_unknown_on() {
            return 0;
        }
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (from, to) = (from.max(start), to.min(end));
        if from >= to {
            return 0;
        }
        let pieces: Vec<(usize, usize)> = if self.changes_only.load(Ordering::Relaxed) || send_changed() {
            vec![(from, to)]
        } else {
            match crate::ledger::split(from, to) {
                Some(parts) => parts.into_iter().filter(|p| p.2).map(|p| (p.0, p.1)).collect(),
                None => return 0,
            }
        };
        // (Engineer R, `VICTORY_POOL_PULL=1`) The pool's lines of the pulled copy are not marked: every told run of them
        // goes up whole, out of the title's memory, so no compare needs to know them unknown (54 MiB of lines a frame
        // were marked there by the root UAVs over the pool).
        let pieces: Vec<(usize, usize)> = if crate::host::pull::skips_marks(self) {
            let pool = crate::ledger::pool_range();
            let mut out = Vec::with_capacity(pieces.len());
            for (a, b) in pieces {
                if b <= pool.0 || pool.1 <= a {
                    out.push((a, b));
                    continue;
                }
                if a < pool.0 {
                    out.push((a, pool.0));
                }
                if pool.1 < b {
                    out.push((pool.1, b));
                }
                crate::host::pull::mark_skipped(b.min(pool.1) - a.max(pool.0));
            }
            out
        } else {
            pieces
        };
        if pieces.is_empty() {
            return 0;
        }
        let line = crate::ledger::LINE;
        let lines = self
            .unknown
            .lines
            .get_or_init(|| (0..(self.len as usize).div_ceil(line)).map(|_| std::sync::atomic::AtomicU32::new(0)).collect());
        let g = drain.max(1) as u32;
        let (mut bytes, mut new) = (0, 0);
        for (a, b) in pieces {
            bytes += b - a;
            for k in (a - start) / line..=(b - 1 - start) / line {
                if let Some(x) = lines.get(k)
                    && x.swap(g, Ordering::Relaxed) == 0
                {
                    new += 1;
                }
            }
            crate::ledger::card_unknown_count(crate::ledger::CU_MARKED, a, (b - a) as u64);
        }
        self.unknown.marked.fetch_add(new, Ordering::Relaxed);
        bytes
    }

    /// (Round 20b) Of title memory `[a, b)` about to be taken: the card-unknown lines to send whole, as runs of
    /// offsets from `a`. A told path's (`told`): a line marked by the submission of drain g goes up whole when a
    /// tell newer than g covers it (`crate::ledger::fresh_at`: published fresh, not a hold's re-publication); the
    /// old path's take: always (it takes what was found written). A line wholly sent is no longer card unknown.
    fn forced_lines(&self, a: usize, b: usize, told: bool) -> Vec<(usize, usize)> {
        let Some(lines) = self.unknown.lines.get() else {
            return Vec::new();
        };
        if self.unknown.marked.load(Ordering::Relaxed) == 0 || a >= b {
            return Vec::new();
        }
        let line = crate::ledger::LINE;
        let start = self.start as usize;
        let mut out: Vec<(usize, usize)> = Vec::new();
        let mut cleared: u64 = 0;
        for k in (a - start) / line..=(b - 1 - start) / line {
            let Some(x) = lines.get(k) else {
                break;
            };
            let g = x.load(Ordering::Relaxed);
            if g == 0 {
                continue;
            }
            let (la, lb) = (start + k * line, start + (k + 1) * line);
            // Fail closed: a line no fresh tell is kept for goes up whole.
            if told && crate::ledger::fresh_at(la).is_some_and(|t| t & crate::ledger::FRESH_DRAIN <= g) {
                continue;
            }
            let (p, q) = (la.max(a), lb.min(b));
            match out.last_mut() {
                Some(last) if last.0 + last.1 == p - a => last.1 += q - p,
                _ => out.push((p - a, q - p)),
            }
            // Wholly sent: the card gets the title's bytes after the GPU write was declared (a later one marks anew).
            if la >= a && lb <= b && x.compare_exchange(g, 0, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
                cleared += 1;
            }
        }
        if cleared != 0 {
            let _ = self.unknown.marked.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |m| Some(m.saturating_sub(cleared)));
        }
        if !out.is_empty() {
            let bytes: usize = out.iter().map(|r| r.1).sum();
            let class = if told { crate::ledger::CU_FORCED } else { crate::ledger::CU_FORCED_OLD };
            crate::ledger::card_unknown_count(class, a, bytes as u64);
            crate::ledger::card_unknown_count(crate::ledger::CU_CLEARED, a, cleared * line as u64);
        }
        out
    }

    /// (Round 20b, the card check) The card-unknown mark of the line at `offset` of the copy (the drain of the GPU
    /// write's submission), if any.
    #[cfg(feature = "diagnostics")]
    pub(crate) fn card_unknown_at(&self, offset: usize) -> Option<u32> {
        let v = self.unknown.lines.get()?.get(offset / crate::ledger::LINE)?.load(Ordering::Relaxed);
        (v != 0).then_some(v)
    }

    fn touch_card(card: &Card) {
        // Under the dirty lock: what takes the list sees it or finds it set.
        if !card.touched.swap(true, Ordering::AcqRel)
            && let Some(me) = card.me.get()
        {
            TOUCHED.lock().unwrap_or_else(|e| e.into_inner()).push(me.clone());
        }
    }

    /// Whether shaders were ever declared to write it.
    pub(crate) fn written(&self) -> bool {
        self.written.load(Ordering::Relaxed)
    }

    /// `bytes` were put into title memory at `address`, and the submission
    /// being prepared copies the same to the copy at that copy's place in its
    /// list: the reference (the CPU's side of a copy in the card's memory, the
    /// snapshot) takes them and nothing is sent. What the card makes of them
    /// is then what differs from them when the submission has run. The range
    /// is declared written by it, and its sends are taken.
    pub(crate) fn placed_copy(&self, address: usize, bytes: &[u8]) {
        // (Round 24) As in `merge_under_writes`.
        self.cc_bump(crate::round24::B_MERGE);
        crate::host::demand::resolve(address, bytes.len(), "placed buffer copy");
        let (from, to) = self.inside(address, bytes.len());
        if from >= to || self.place.is_some() {
            return;
        }
        let bytes = &bytes[self.start as usize + from - address..][..to - from];
        let _merging = self.merging.write().unwrap_or_else(|e| e.into_inner());
        if self.card.is_some() {
            // SAFETY: inside the mapping of the CPU's side, in a range no
            // refresh writes; the lock keeps the landing out.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.data.add(from), bytes.len()) };
        } else if let Some(snapshot) = self.before.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            // SAFETY: the snapshot's allocation holds the copy's length.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), snapshot.as_mut_ptr().add(from), bytes.len()) };
        }
        self.changed(from, to);
    }

    /// (Round 27, `VICTORY_WC_INPLACE=verify`) A digest of what the copy holds for title memory `[address, address +
    /// len)` on its CPU side (a copy in the card's memory: what went up; else the buffer the card reads), all inside
    /// the copy; `None` for what has no such side (in place, mapped card memory, a view of another copy).
    pub(crate) fn held_digest(&self, address: usize, len: usize, digest: impl Fn(&[u8]) -> u64) -> Option<u64> {
        if self.place.is_some() || self.mapped || self.graphics_view_source.is_some() || self.data.is_null() {
            return None;
        }
        let (from, to) = self.inside(address, len);
        if from >= to || to - from != len {
            return None;
        }
        // SAFETY: inside the mapping of the copy's CPU side; read while the submission is prepared, as the told
        // check reads it.
        Some(digest(unsafe { std::slice::from_raw_parts(self.data.add(from).cast_const(), to - from) }))
    }

    /// Of a copy in the card's memory: where its CPU side is.
    pub(crate) fn card_data(&self) -> *const u8 {
        self.data
    }

    /// Diagnostics: of a copy in the card's memory, what its CPU side holds
    /// at offsets `[at, at + len)` (cut to the copy).
    pub(crate) fn card_held(&self, at: usize, len: usize) -> Vec<u8> {
        let to = (at + len).min(self.len as usize);
        if self.card.is_none() || at >= to {
            return Vec::new();
        }
        // SAFETY: inside the mapping; the caller holds the submission lock,
        // under which it is written but for what is being landed.
        unsafe { std::slice::from_raw_parts(self.data.add(at).cast_const(), to - at) }.to_vec()
    }

    /// Diagnostics: the offsets whose bytes have not gone to the card's side
    /// yet.
    pub(crate) fn card_dirty_now(&self) -> Vec<(usize, usize)> {
        self.card.as_ref().map_or_else(Vec::new, |c| c.dirty.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }

    /// Of a copy in the card's memory: the CPU's side (PC memory), the
    /// card side's bytes from before if made yet, and their size.
    pub(crate) fn card_sides(&self) -> Option<(&ID3D12Resource, Option<ID3D12Resource>, u64)> {
        let card = self.card.as_ref()?;
        let before = card.before.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Some((&card.staging, before, card.size))
    }

    /// Shader writes are declared for a copy in the card's memory: makes
    /// its "before" twin with `make` (bytes to buffer) if it has none.
    /// Whether one was made now: the caller fills it, whole, from the
    /// card's side before the submission's lists run. Without one (no
    /// memory) every piece of a declared range is fetched.
    pub(crate) fn card_make_before(&self, make: impl FnOnce(u64) -> Option<ID3D12Resource>) -> bool {
        let Some(card) = &self.card else {
            return false;
        };
        let mut before = card.before.lock().unwrap_or_else(|e| e.into_inner());
        if before.is_some() {
            return false;
        }
        *before = make(card.size);
        if before.is_some() {
            CARD_BYTES[1].fetch_add(card_hash_bytes(card.size), Ordering::Relaxed);
        }
        before.is_some()
    }

    /// The declared range `[address, end)` as the compare on the card
    /// takes it; `None` if none of it lies in the copy.
    pub(crate) fn card_span(&self, address: usize, end: usize) -> Option<CardSpan> {
        let (from, to) = self.inside(address, end.saturating_sub(address));
        (from < to).then(|| card_span_of(self.start as usize, from, to, card_piece_bytes()))
    }

    /// The pieces that hold offsets `[from, to)` of the copy (cut to it),
    /// as the card's hashing takes them.
    pub(crate) fn card_run(&self, from: usize, to: usize) -> CardSpan {
        let to = to.min(self.len as usize);
        card_span_of(self.start as usize, from.min(to.saturating_sub(1)), to, card_piece_bytes())
    }

    /// The offsets of piece `i` of `span` that lie in the span.
    pub(crate) fn card_piece(&self, span: &CardSpan, i: u32) -> (usize, usize) {
        card_piece_of(self.start as usize, self.len as usize, span, i, card_piece_bytes())
    }

    /// The piece that holds offset `at`.
    pub(crate) fn card_piece_of(&self, at: usize) -> u32 {
        pieces_of(self.start as usize, at, at + 1, card_piece_bytes()).start as u32
    }

    /// The offsets the compare on the card hashes of a piece: what lies of
    /// it in the card's buffer (which may be longer than the copy), widened
    /// to 16 bytes.
    pub(crate) fn card_hashed(&self, piece: u32) -> (usize, usize) {
        let size = self.card_hash_size() as usize;
        card_hashed_of(self.start as usize, size, piece as usize, card_piece_bytes())
    }

    /// The bytes of the copy the card's hashes cover: the title buffer's own,
    /// rounded up to the hash's 16-byte step. The card's buffer is the title
    /// buffer rounded up to 64 KiB, of which a title buffer of 288 bytes can
    /// give nothing back but those (after fxceless c36971b2).
    /// `VICTORY_CARD_HASH_LEN=0`: the whole buffer.
    pub(crate) fn card_hash_size(&self) -> u64 {
        static OWN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let size = self.card.as_ref().map_or(self.len, |c| c.size);
        if *OWN.get_or_init(|| std::env::var_os("VICTORY_CARD_HASH_LEN").is_none_or(|v| v != "0")) {
            self.len.next_multiple_of(16).min(size)
        } else {
            size
        }
    }

    /// The walls trace (`crate::host::walls_trace`): a piece of `fetched`
    /// bytes of this copy came back from the card and `written` of them
    /// went into title memory. Summed per buffer and logged once a frame:
    /// which shader-written buffers the title's CPU could see fresh in
    /// that frame, and how much of each changed.
    pub(crate) fn walls_merged(&self, fetched: usize, written: usize) {
        if !crate::host::walls_trace() {
            return;
        }
        static SEEN: Mutex<(u64, BTreeMap<u64, (u64, u32, u64, u64)>)> = Mutex::new((0, BTreeMap::new()));
        let frame = crate::frame::current();
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if seen.0 != frame {
            let buffers: Vec<String> = seen
                .1
                .iter()
                .map(|(at, v)| format!("{at:#x}+{:#x}: {} pieces, {} fetched, {} written", v.0, v.1, v.2, v.3))
                .take(32)
                .collect();
            if !buffers.is_empty() {
                tracing::info!(
                    frame = seen.0,
                    count = seen.1.len(),
                    buffers = ?buffers,
                    "walls trace: shader-written card buffers merged into title memory in this frame"
                );
            }
            seen.1.clear();
            seen.0 = frame;
        }
        let entry = seen.1.entry(self.start).or_insert((self.len, 0, 0, 0));
        entry.1 += 1;
        entry.2 += fetched as u64;
        entry.3 += written as u64;
    }

    /// After a submission, for a copy in the card's memory: `gpu` is what
    /// the card's side holds at offset `at` on, in a piece the compare
    /// found differing. The bytes shaders wrote (those that differ from the
    /// CPU's side, which is what the card's side held when they started)
    /// go into title memory, from the first to the last of them, as
    /// [`Shadow::copy_back`] puts them; the CPU's side takes the result and
    /// sends it up before the next submission. `title` is scratch memory.
    /// Returns the bytes written to title memory.
    pub(crate) fn card_merge(&self, at: usize, gpu: &[u8], title: &mut Vec<u8>) -> usize {
        // (Round 24) As in `merge_under_writes`.
        self.cc_bump(crate::round24::B_MERGE);
        let start = self.start as usize;
        if self.card.is_none() || at + gpu.len() > self.len as usize {
            return 0;
        }
        // SAFETY: inside the mapping (checked above); only the submitting
        // thread writes it.
        let old = unsafe { std::slice::from_raw_parts_mut(self.data.add(at), gpu.len()) };
        let Some(first) = first_difference(gpu, old) else {
            return 0;
        };
        let last = last_difference(gpu, old).unwrap_or(first);
        let (at, n) = (at + first, last + 1 - first);
        let (gpu, old) = (&gpu[first..=last], &mut old[first..=last]);
        title.clear();
        title.resize(n, 0);
        let mut written = 0;
        if crate::host::read_into((start + at) as *const u8, title) {
            // The stretch as read: what the card did not change is the
            // title's, and may have been written again since.
            // As in `copy_back`: the card's byte where it is not what it
            // was before the submission, else the title's.
            let mut differs = 0u8;
            let was = title.clone();
            for ((t, g), o) in title.iter_mut().zip(gpu).zip(old.iter_mut()) {
                let wrote = if *g != *o { 0xffu8 } else { 0 };
                let merged = (*t & !wrote) | (*g & wrote);
                differs |= merged ^ *t;
                *t = merged;
                *o = merged;
            }
            if differs != 0 {
                written = put_changed(start + at, &was, title);
            }
        } else {
            // Title memory is not mapped there: the copy keeps what the
            // card wrote, as before.
            old.copy_from_slice(gpu);
        }
        // The card's side and its "before" take the result.
        self.card_changed(at, at + n);
        written
    }

    /// [`relay`], for a copy in the card's memory: `gpu` is what the
    /// card's side held at offset `at` on when a fetch sent after send
    /// `fetched_after` (`crate::host`'s order of the queue) ran, in a piece
    /// the compare found differing. The bytes that differ from the CPU's
    /// side are what shaders wrote; they go into title memory, from the
    /// first to the last of them, and into the CPU's side. Nothing is sent
    /// up afterwards (the card holds these bytes or newer ones: sending
    /// them up could undo a later flight's write), and the title's other
    /// bytes are left to the refresh.
    ///
    /// Left out: bytes of the CPU's side that hold title bytes the card
    /// had not received when the fetch ran, those still to go up and those
    /// that went up with a later send. There the card's side is the older
    /// one, and taking it for a shader's write would put it over what the
    /// title wrote. Under the CPU side's lock (the snapshot's, which such
    /// a copy has no other use for), as [`Shadow::merge_under_writes`].
    /// `title` is scratch memory. Returns the bytes written to title
    /// memory.
    pub(crate) fn card_merge_relay(&self, at: usize, gpu: &[u8], fetched_after: u64, title: &mut Vec<u8>) -> usize {
        // (Round 24) As in `merge_under_writes`.
        self.cc_bump(crate::round24::B_MERGE);
        let start = self.start as usize;
        let Some(card) = &self.card else {
            return 0;
        };
        if at + gpu.len() > self.len as usize {
            return 0;
        }
        let _side = self.before.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: inside the mapping (checked above). The offsets are in a
        // range declared and not done with, which no refresh writes; what
        // does write it (the title's bytes put in under shader writes)
        // holds the lock held here.
        let held = unsafe { std::slice::from_raw_parts_mut(self.data.add(at), gpu.len()) };
        let Some(first) = first_difference(gpu, held) else {
            return 0;
        };
        let last = last_difference(gpu, held).unwrap_or(first);
        let (at, n) = (at + first, last + 1 - first);
        let (gpu, held) = (&gpu[first..=last], &mut held[first..=last]);
        let skip: Vec<(usize, usize)> = {
            let dirty = card.dirty.lock().unwrap_or_else(|e| e.into_inner());
            let sent = card.sent.lock().unwrap_or_else(|e| e.into_inner());
            let mut skip: Vec<(usize, usize)> = dirty.iter().copied().filter(|&(a, b)| a < at + n && b > at).collect();
            sent.near(fetched_after, at, at + n, &mut skip);
            skip
        };
        let whole = [(at, at + n)];
        let uncovered = (!skip.is_empty()).then(|| outside(at, at + n, skip));
        let ranges = uncovered.as_deref().unwrap_or(&whole);
        if ranges.is_empty() {
            return 0;
        }
        // fxceless#1350: reuse scratch buffer; skip fully superseded reads.
        if title.len() < n {
            title.resize(n, 0);
        }
        let title = &mut title[..n];
        let mapped = crate::host::read_into((start + at) as *const u8, title);
        let was = title.to_vec();
        let mut changed = false;
        for &(a, b) in ranges {
            let (a, b) = (a - at, b - at);
            // Title memory that is not mapped: the CPU's side keeps what
            // the card wrote, as before; `title` is scratch then.
            changed |= merge_piece(&gpu[a..b], &mut held[a..b], &mut title[a..b]);
        }
        if !mapped || !changed {
            return 0;
        }
        put_changed(start + at, &was, title)
    }
}

/// (Coder J, `VICTORY_KNOWN_WRITES=1`) The runs of pages a filtered refresh
/// asks about, as (first index, last index) into `spared`: every page not
/// spared is in one; spared gaps of up to `gap` pages between two are asked
/// with them (one ask instead of two).
fn ask_runs(spared: &[bool], gap: usize) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (k, &s) in spared.iter().enumerate() {
        if s {
            continue;
        }
        match runs.last_mut() {
            Some(r) if k - r.1 <= gap + 1 => r.1 = k,
            _ => runs.push((k, k)),
        }
    }
    runs
}

/// For tests: copies with no host buffer behind them.
#[cfg(test)]
impl Shadow {
    /// A copy at `data` of title memory `[start, start + len)`, with a card
    /// side if `card`. It is never let go: there is no buffer to release.
    pub(crate) fn unbacked(start: u64, data: *mut u8, len: u64, card: bool) -> Arc<Shadow> {
        // SAFETY: an interface pointer nothing calls.
        let none = || unsafe { std::mem::transmute::<usize, ID3D12Resource>(8) };
        let mut shadow = Shadow::new(none(), data, 0, start, len);
        if card {
            shadow.card = Some(Card {
                staging: none(),
                before: Mutex::default(),
                dirty: Mutex::default(),
                sent: Mutex::default(),
                touched: Default::default(),
                me: std::sync::OnceLock::new(),
                size: len.next_multiple_of(PIECE as u64),
            });
        }
        let shadow = Arc::new(shadow);
        std::mem::forget(shadow.clone());
        shadow
    }

    /// What shaders wrote goes into title memory ([`put_changed`]).
    pub(crate) fn put(at: usize, title: &[u8], merged: &[u8]) {
        put_changed(at, title, merged);
    }

    /// What is to go up to the card, noted as sent with `number`, as
    /// [`card_dirty`] does; notes of sends up to `merged` go.
    pub(crate) fn send_up(&self, number: u64, merged: u64) -> Vec<(usize, usize)> {
        let card = self.card.as_ref().unwrap();
        let mut dirty = card.dirty.lock().unwrap();
        let ranges = std::mem::take(&mut *dirty);
        let mut sent = card.sent.lock().unwrap();
        sent.forget(merged);
        sent.note(number, ranges.clone());
        ranges
    }

    /// What is to go up to the card, taken.
    pub(crate) fn take_dirty(&self) -> Vec<(usize, usize)> {
        std::mem::take(&mut *self.card.as_ref().unwrap().dirty.lock().unwrap())
    }
}

impl Shadow {
    /// Restore the CPU mirror and the game-facing RAM through its writable alias.
    ///
    /// # Safety
    /// The caller owns the given range and its alias, and the GPU copy into
    /// `data` has completed. No CPU refresh can use those bytes until handoff.
    pub(crate) unsafe fn demand_landed(&self, offset: usize, len: usize, data: *const u8, alias: *mut u8) {
        // SAFETY: all three ranges are distinct, live and have `len` bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(data, self.data.add(offset), len);
            std::ptr::copy_nonoverlapping(data, alias, len);
        }
    }

    /// [`Shadow::card_merge_relay`] of several pieces, each within one
    /// 64 KiB block of title memory: from and to (offsets in the copy), and
    /// where the fetched bytes are. On any thread: several may land pieces
    /// of one copy, no two the same bytes. Returns the bytes put into title
    /// memory.
    ///
    /// What is left out is as there, asked once for all of them: the notes
    /// of bytes that went up (or are to go up) behind the fetch only move
    /// from `dirty` to `sent`, with a later number, and grow only by
    /// [`Shadow::merge_under_writes`], which the lock held here keeps out.
    ///
    /// # Safety
    /// The third of each piece is the address of its bytes, which stay as
    /// they are during the call.
    pub(crate) unsafe fn land_card(&self, pieces: &[(usize, usize, usize)], fetched_after: u64, notes: &mut crate::land::Notes) -> u64 {
        let Some(card) = &self.card else {
            return 0;
        };
        let waiting = std::time::Instant::now();
        let _merging = self.merging.read().unwrap_or_else(|e| e.into_inner());
        crate::land::spent(crate::land::stat::LOCK, waiting);
        let (from, to) = pieces.iter().fold((usize::MAX, 0), |(a, b), p| (a.min(p.0), b.max(p.1)));
        let skip: Vec<(usize, usize)> = {
            let dirty = card.dirty.lock().unwrap_or_else(|e| e.into_inner());
            let sent = card.sent.lock().unwrap_or_else(|e| e.into_inner());
            let mut skip: Vec<(usize, usize)> = dirty.iter().copied().filter(|&(a, b)| a < to && b > from).collect();
            sent.near(fetched_after, from, to, &mut skip);
            skip
        };
        let mut put = 0;
        for &(lo, hi, now) in pieces {
            if lo >= hi || hi > self.len as usize {
                continue;
            }
            let near: Vec<(usize, usize)> = skip.iter().copied().filter(|&(a, b)| a < hi && b > lo).collect();
            let parts: Vec<(usize, usize)> = outside(lo, hi, near).into_iter().map(|(a, b)| (a - lo, b - lo)).collect();
            // SAFETY: inside the mapping (checked above), in a range
            // declared and not done with, which no refresh writes; the
            // title's bytes are kept out by the lock; the caller's.
            // Where title memory is not mapped the CPU's side keeps what
            // the card wrote, as before.
            let merged =
                unsafe { crate::land::piece(self.start as usize + lo, now as *const u8, self.data.add(lo), &parts, true, notes, self) };
            self.walls_merged(hi - lo, merged as usize);
            if merged > 0 {
                self.note_landing(lo, hi);
            }
            put += merged;
        }
        put
    }

    /// [`Shadow::relay_merge`] of a piece `[at, at + n)` (within one 64 KiB
    /// block of title memory) of a copy in the PC's memory; on any thread,
    /// as [`Shadow::land_card`]. The copy is read once and never written.
    /// Returns the bytes put into title memory.
    pub(crate) fn land_back(&self, at: usize, n: usize, notes: &mut crate::land::Notes) -> u64 {
        // (Round 24) As in `copy_back_with`.
        self.cc_bump(crate::round24::B_LANDED);
        if self.card.is_some() || n == 0 || at + n > self.len as usize {
            return 0;
        }
        let waiting = std::time::Instant::now();
        let _merging = self.merging.read().unwrap_or_else(|e| e.into_inner());
        crate::land::spent(crate::land::stat::LOCK, waiting);
        // The snapshot's memory stays where it is until the range is done
        // with (`copy_back_done`), which comes after this.
        let Some(held) = self.before.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(Vec::as_mut_ptr) else {
            return 0;
        };
        // SAFETY: inside the copy's mapping (checked above), which only the
        // card writes there, and inside the snapshot's allocation, which
        // holds the copy's length (`writing`): these offsets are in a range
        // declared and not done with, whose bytes it holds, and the lock
        // keeps out what else writes them. Title memory that is not there
        // is looked at again when the next flight that declared the range
        // lands.
        unsafe { crate::land::piece(self.start as usize + at, self.data.add(at), held.add(at), &[(0, n)], false, notes, self) }
    }

    /// What shaders wrote in 64 KiB block `block` (of title memory) of this
    /// copy was put into title memory beside the guard, which was noted as a
    /// write with number `now`, `before` the number of the block's last write
    /// before. If the copy held title memory's bytes of the block ahead of
    /// that it holds them still, and is noted to ([`crate::land`] says why);
    /// whether it was.
    ///
    /// That it did: it took the whole block after that write, and no other
    /// came that is not noted yet. Looked at after the note, whatever comes
    /// later has a number above it: a write of the title's takes the block's
    /// bit, until an asking has noted it.
    pub(crate) fn landed(&self, block: usize, before: u64, now: u64) -> bool {
        let Some(page) = block.checked_sub(self.start as usize / PAGE) else {
            return false;
        };
        let mut copied = self.copied.lock().unwrap_or_else(|e| e.into_inner());
        let Some(at) = copied.get_mut(page) else {
            return false;
        };
        let held = *at != 0 && *at >= before && crate::watch::block_published(block);
        if held {
            *at = (*at).max(now);
        }
        held
    }
}

#[cfg(test)]
mod land_tests {
    use super::{Card, PIECE, Shadow};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    /// A copy in the card's memory of title memory at `title` (its card side
    /// is never looked at here), all bytes 0 on the CPU's side.
    fn copy_of(title: usize, len: usize) -> Option<Shadow> {
        let (buffer, data) = crate::host::host()?.shared_buffer(len as u64)?;
        // SAFETY: the mapping, `len` bytes.
        unsafe { std::ptr::write_bytes(data, 0, len) };
        let mut shadow = Shadow::new(buffer.clone(), data, 0, title as u64, len as u64);
        shadow.card = Some(Card {
            staging: buffer,
            before: Mutex::default(),
            dirty: Mutex::default(),
            sent: Mutex::default(),
                touched: Default::default(),
                me: std::sync::OnceLock::new(),
            size: len as u64,
        });
        Some(shadow)
    }

    /// Memory that stays (`crate::watch` knows its addresses): private, or a
    /// view noted as the runtime notes the title's.
    fn memory(len: usize, view: bool) -> usize {
        use windows_sys::Win32::System::Memory as mem;
        // SAFETY: plain allocations of our own.
        unsafe {
            if !view {
                return mem::VirtualAlloc(std::ptr::null(), len, mem::MEM_RESERVE | mem::MEM_COMMIT, mem::PAGE_READWRITE) as usize;
            }
            let section = mem::CreateFileMappingW(-1isize as _, std::ptr::null(), mem::PAGE_READWRITE, 0, len as u32, std::ptr::null());
            let at = mem::MapViewOfFile(section, mem::FILE_MAP_WRITE, 0, 0, len).Value as usize;
            crate::inplace::title_memory_section(section as usize, len as u64, true);
            crate::title_memory_remapped(at, len);
            crate::inplace::title_memory_view(at, len, section as usize, 0);
            at
        }
    }

    fn random(seed: &mut u64) -> usize {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        (*seed >> 8) as usize
    }

    /// [`Shadow::land_card`] leaves title memory and the CPU's side as
    /// [`Shadow::card_merge_relay`] does, with title bytes that went up
    /// behind the fetch, or have not gone up, left out.
    #[test]
    fn pieces_land_as_the_merge_one_by_one_lands_them() {
        assert!(crate::safecopy::on());
        const LEN: usize = 3 * PIECE;
        let mut seed = 0x1234_5678_9abcu64;
        for view in [false, true] {
            let (a, b) = (memory(LEN, view), memory(LEN, view));
            let (Some(one), Some(many)) = (copy_of(a, LEN), copy_of(b, LEN)) else {
                return; // no host GPU
            };
            // SAFETY: the two memories and the two mappings.
            let bytes = |at: usize| unsafe { std::slice::from_raw_parts_mut(at as *mut u8, LEN) };
            for round in 0..40u32 {
                let base: Vec<u8> = (0..LEN).map(|_| random(&mut seed) as u8).collect();
                let (mut held, mut title, mut now) = (base.clone(), base.clone(), base);
                let (mut dirty, mut sent) = (Vec::new(), Vec::new());
                for k in 0..120 {
                    let at = random(&mut seed) % LEN / 4 * 4;
                    let n = (random(&mut seed) % 900 / 4 * 4).min(LEN - at);
                    match k % 4 {
                        0 | 1 => now[at..at + n].fill(random(&mut seed) as u8),
                        2 => title[at..at + n].fill(random(&mut seed) as u8),
                        // Title bytes put into the CPU's side meanwhile.
                        _ => {
                            let byte = random(&mut seed) as u8;
                            held[at..at + n].fill(byte);
                            title[at..at + n].fill(byte);
                            if k % 8 == 3 {
                                dirty.push((at, at + n));
                            } else {
                                sent.push((at, at + n, u64::from(round % 3) + (k as u64 / 16)));
                            }
                        }
                    }
                }
                let after = 4u64;
                for (shadow, at) in [(&one, a), (&many, b)] {
                    crate::watch::writing(at, LEN);
                    bytes(at).copy_from_slice(&title);
                    bytes(shadow.data as usize).copy_from_slice(&held);
                    let card = shadow.card.as_ref().expect("made with one");
                    *card.dirty.lock().unwrap() = dirty.clone();
                    *card.sent.lock().unwrap() = super::SentRuns::of(&sent);
                }
                let pieces: Vec<(usize, usize)> = (0..3).map(|p| (p * PIECE + 16, (p + 1) * PIECE - 4)).collect();
                let mut scratch = Vec::new();
                for &(lo, hi) in &pieces {
                    one.card_merge_relay(lo, &now[lo..hi], after, &mut scratch);
                }
                let addressed: Vec<(usize, usize, usize)> =
                    pieces.iter().map(|&(lo, hi)| (lo, hi, now.as_ptr() as usize + lo)).collect();
                let mut notes = crate::land::Notes::default();
                // SAFETY: the fetched bytes are `now`'s.
                unsafe { many.land_card(&addressed, after, &mut notes) };
                notes.flush();
                assert!(bytes(a) == bytes(b), "title memory, round {round}");
                assert!(bytes(one.data as usize) == bytes(many.data as usize), "the CPU's side, round {round}");
            }
        }
    }

    /// Landings of one copy on several threads, the title writing dwords of
    /// the same blocks, and the title's bytes put into the CPU's side under
    /// the shaders' writes ([`Shadow::merge_under_writes`]), all at once. The
    /// card has never received the title's bytes: what is fetched holds older
    /// ones there, which must not be taken for shaders' writes.
    #[test]
    fn landings_and_title_bytes_going_in_keep_each_others_bytes() {
        assert!(crate::safecopy::on());
        const BLOCKS: usize = 16;
        const LEN: usize = BLOCKS * PIECE;
        let title = memory(LEN, true);
        let Some(shadow) = copy_of(title, LEN) else {
            return; // no host GPU
        };
        shadow.pending.lock().unwrap().push((title, title + LEN));
        // SAFETY: committed, aligned; touched as atomics or by the landing's
        // stores of whole dwords.
        let dword = |i: usize| unsafe { &*((title + i * 4) as *const AtomicU32) };
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            let writer = s.spawn(|| {
                let mut value = 1u32;
                while !stop.load(Ordering::Relaxed) {
                    for i in (1..LEN / 4).step_by(4 * 331) {
                        assert_eq!(dword(i).swap(value, Ordering::Relaxed), value - 1, "dword {i}: undone");
                    }
                    value += 1;
                    std::thread::sleep(std::time::Duration::from_micros(200));
                }
                value - 1
            });
            s.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    let mut runs = usize::MAX;
                    assert!(!shadow.merge_under_writes(title, LEN, &mut runs));
                    // Sent up, as the preparing of a submission would: noted
                    // with a number behind the fetches'.
                    let card = shadow.card.as_ref().expect("made with one");
                    let mut dirty = card.dirty.lock().unwrap();
                    let mut sent = card.sent.lock().unwrap();
                    sent.note(9, std::mem::take(&mut *dirty));
                }
            });
            let mut now = vec![0u8; LEN];
            for round in 1..200u32 {
                for block in (0..BLOCKS).filter(|b| (*b as u32 * 5 + round) % 3 != 0) {
                    for i in (block * PIECE / 4 + 3..(block + 1) * PIECE / 4).step_by(4) {
                        now[i * 4..i * 4 + 4].copy_from_slice(&(round << 20 | i as u32).to_le_bytes());
                    }
                }
                let at = now.as_ptr() as usize;
                crate::land::each(BLOCKS, &|b| {
                    let mut notes = crate::land::Notes::default();
                    let (lo, hi) = (b * PIECE, (b + 1) * PIECE);
                    // SAFETY: the fetched bytes are `now`'s; each block once.
                    unsafe { shadow.land_card(&[(lo, hi, at + lo)], 8, &mut notes) };
                    notes.flush();
                });
                for i in (3..LEN / 4).step_by(4 * 53) {
                    let expect = u32::from_le_bytes(now[i * 4..i * 4 + 4].try_into().expect("four"));
                    assert_eq!(dword(i).load(Ordering::Relaxed), expect, "round {round} dword {i}");
                }
            }
            stop.store(true, Ordering::Relaxed);
            let last = writer.join().expect("nothing undone");
            assert!((1..LEN / 4).step_by(4 * 331).all(|i| dword(i).load(Ordering::Relaxed) == last));
        });
    }
}

struct Entry {
    end: u64,
    shadow: Option<Arc<Shadow>>,
}

/// (R2, `crate::host::backonmap`) Whether a title buffer lies over any of `[a, b)` other than `me`'s own: one whose
/// copy is another, or whose span is another (its copy, once made, would be another).
fn others_over(me: Option<&Shadow>, a: u64, b: u64) -> bool {
    other_over(me, a, b).is_some()
}

/// [`others_over`]'s first such buffer: its start, end, whether its copy is made, whether that copy is in the card's
/// memory and was declared written by shaders.
fn other_over(me: Option<&Shadow>, a: u64, b: u64) -> Option<(u64, u64, bool, bool, bool)> {
    let map = buffers_read();
    let meets = |k: &(u64, usize), e: &Entry| {
        let same = me.is_some_and(|me| {
            (k.0, e.end) == (me.start, me.start + me.len) && e.shadow.as_ref().is_none_or(|s| std::ptr::eq(Arc::as_ptr(s), me))
        });
        k.0 < b && e.end > a && !same
    };
    let said = |k: &(u64, usize), e: &Entry| {
        let s = e.shadow.as_ref();
        (k.0, e.end, s.is_some(), s.is_some_and(|s| s.card.is_some()), s.is_some_and(|s| s.written.load(Ordering::Relaxed)))
    };
    if let Some((k, e)) = map.range((a.saturating_sub(NET_SHORT), 0)..(b, 0)).find(|(k, e)| meets(k, e)) {
        return Some(said(k, e));
    }
    let long = LONG_BUFFERS.lock().unwrap_or_else(|e| e.into_inner());
    long.iter()
        .filter(|k| k.0 < a.saturating_sub(NET_SHORT))
        .find_map(|k| map.get(k).filter(|e| meets(k, e)).map(|e| said(k, e)))
}

/// (R2) The first refusals for another title buffer, said with what lies there.
static BOM_SAID: AtomicU64 = AtomicU64::new(0);
fn bom_said_other(me: &Shadow, view: (u64, u64), other: (u64, u64, bool, bool, bool)) {
    if BOM_SAID.fetch_add(1, Ordering::Relaxed) < 40 {
        tracing::info!(
            copy = format_args!("{:#x}+{:#x}", me.start, me.len),
            view = format_args!("{:#x}..{:#x}{}", view.0, view.1, if view.0 == me.start { " (its own)" } else { " (another view of its pages)" }),
            other = format_args!("{:#x}..{:#x}", other.0, other.1),
            nested = other.0 >= view.0 && other.1 <= view.1,
            copy_made = other.2,
            in_card = other.3,
            shader_written = other.4,
            "copy back on map: refused, another title buffer over it"
        );
    }
}

/// Title buffers by (start address, resource), with their copy once made.
///
/// Read by every view a draw names, on all recording threads at once, and
/// written when a buffer comes, goes or gets its copy: readers share it.
static BUFFERS: std::sync::RwLock<BTreeMap<(u64, usize), Entry>> = std::sync::RwLock::new(BTreeMap::new());

fn buffers() -> std::sync::RwLockWriteGuard<'static, BTreeMap<(u64, usize), Entry>> {
    let map = BUFFERS.write().unwrap_or_else(|e| e.into_inner());
    // What threads remember of it ([`FOUND`]) is of before.
    BUFFERS_CHANGED.fetch_add(1, Ordering::SeqCst);
    map
}

/// How often [`BUFFERS`] was taken to be changed.
static BUFFERS_CHANGED: AtomicU64 = AtomicU64::new(1);

/// (R2, `crate::host::backonmap`) [`BUFFERS_CHANGED`].
pub(crate) fn buffers_generation() -> u64 {
    BUFFERS_CHANGED.load(Ordering::Relaxed)
}

/// Answers a thread remembers.
const FOUND_MOST: usize = 1024;

/// An ask (address, bytes), the count of changes it was answered at, and the
/// answer.
type Found = (u64, u64, u64, std::sync::Weak<Shadow>);

thread_local! {
    /// The last answers of [`lookup`] out of [`BUFFERS`], by a hash of the
    /// ask: the same buffers are asked about draw after draw, from five
    /// threads, each time through the map's lock and a dozen of its nodes
    /// (7 % of the recording threads' time, profile waits-1).
    static FOUND: std::cell::RefCell<Vec<Found>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Whether [`FOUND`] is kept (`VICTORY_QUICK_FIND=0`: not).
fn quick_find() -> bool {
    crate::toggled!("VICTORY_QUICK_FIND")
}

fn found_at(address: u64, len: u64) -> usize {
    let h = (address ^ len.rotate_left(32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    (h >> 54) as usize % FOUND_MOST
}

/// What this thread remembers of an ask, if nothing changed since.
fn found(address: u64, len: u64) -> Option<Arc<Shadow>> {
    let changed = BUFFERS_CHANGED.load(Ordering::SeqCst);
    let shadow = FOUND.with(|f| {
        let f = f.borrow();
        let (a, n, at, shadow) = f.get(found_at(address, len))?;
        ((*a, *n, *at) == (address, len, changed)).then(|| shadow.upgrade()).flatten()
    })?;
    // Whoever takes the map to let a copy go that nobody holds finds it held
    // now, or had counted before: then it is not handed out.
    std::sync::atomic::fence(Ordering::SeqCst);
    (BUFFERS_CHANGED.load(Ordering::SeqCst) == changed).then_some(shadow)
}

/// Remembers an answer given while `changed` was the count.
fn remember(address: u64, len: u64, changed: u64, shadow: &Arc<Shadow>) {
    FOUND.with(|f| {
        let mut f = f.borrow_mut();
        if f.is_empty() {
            f.resize_with(FOUND_MOST, || (0, 0, 0, std::sync::Weak::new()));
        }
        f[found_at(address, len)] = (address, len, changed, Arc::downgrade(shadow));
    });
}

fn buffers_read() -> std::sync::RwLockReadGuard<'static, BTreeMap<(u64, usize), Entry>> {
    BUFFERS.read().unwrap_or_else(|e| e.into_inner())
}

/// A title buffer exists at `start` (`len` bytes).
pub(crate) fn register(resource: usize, start: u64, len: u64) {
    #[cfg(feature = "diagnostics")]
    crate::host::graphics_order::register(start, len);
    if crate::inplace::graphics_binding_overlaps(start, len) {
        crate::inplace::graphics_binding_changed("overlapping title buffer registered", start, len);
    }
    let mut map = buffers();
    crate::host::demand::resolve(start as usize, len as usize, "title buffer registration");
    // (Round 14) The long ones also by themselves, for `net_compare`'s range walk (inside the map's lock).
    {
        let mut long = LONG_BUFFERS.lock().unwrap_or_else(|e| e.into_inner());
        long.remove(&(start, resource));
        if len > NET_SHORT {
            long.insert((start, resource));
        }
    }
    map.insert(
        (start, resource),
        Entry {
            end: start + len,
            shadow: None,
        },
    );
}

/// The title released it; lists that still hold its copy keep it alive.
pub(crate) fn unregister(resource: usize, start: u64) {
    let mut map = buffers();
    LONG_BUFFERS.lock().unwrap_or_else(|e| e.into_inner()).remove(&(start, resource));
    map.remove(&(start, resource));
}

/// (Round 14) Title buffers longer than this are kept in [`LONG_BUFFERS`] too: every buffer that meets
/// `[a, b)` either starts in `(a - NET_SHORT, b)` or is one of them.
const NET_SHORT: u64 = 1 << 20;

/// (Round 14) The keys of [`BUFFERS`] whose buffer is longer than [`NET_SHORT`]; changed only under
/// [`BUFFERS`]'s write lock.
static LONG_BUFFERS: Mutex<std::collections::BTreeSet<(u64, usize)>> = Mutex::new(std::collections::BTreeSet::new());

/// (Round 14) The title buffers' table: entries, and the long ones, for the net's line.
pub(crate) fn buffers_count() -> (usize, usize) {
    let map = buffers_read();
    let long = LONG_BUFFERS.lock().unwrap_or_else(|e| e.into_inner()).len();
    (map.len(), long)
}

/// The title buffer holding `address`, as (start, length), without making
/// its copy (diagnostics: which buffer a dropped program's root view names).
#[cfg(feature = "diagnostics")]
pub(crate) fn extent(address: u64) -> Option<(u64, u64)> {
    buffers()
        .range(..=(address, usize::MAX))
        .rev()
        .take(64)
        .find(|(_, e)| e.end > address)
        .map(|(k, e)| (k.0, e.end - k.0))
}

/// Title memory `[at, at + len)` is about to show something else or be
/// given up: what is in place there (`crate::inplace`) is taken out of the
/// tables, so that the next ask makes a copy or opens the memory anew, and
/// goes when no list and no slot holds it any more. Returns how many.
pub(crate) fn in_place_let_go(at: u64, len: u64) -> u64 {
    let end = at.saturating_add(len);
    let mut gone: Vec<Arc<Shadow>> = Vec::new();
    {
        let mut map = loose_write();
        let keys: Vec<(u64, u64)> = map
            .range((at.saturating_sub(WINDOW), 0)..(end, 0))
            .filter(|(key, shadow)| shadow.place.is_some() && key.0 + key.1 > at)
            .map(|(key, _)| *key)
            .collect();
        gone.extend(keys.into_iter().filter_map(|key| map.remove(&key)));
    }
    {
        // As `lookup` finds a buffer: among the 256 that start below.
        let mut map = buffers();
        for (_, entry) in map.range_mut(..(end, 0)).rev().take(256) {
            if entry.end > at && entry.shadow.as_ref().is_some_and(|s| s.place.is_some()) {
                gone.extend(entry.shadow.take());
            }
        }
    }
    let n = gone.len() as u64;
    for shadow in gone {
        crate::host::retire(shadow);
    }
    n
}

/// (Round 13, review 5, `VICTORY_LEDGER=1`, from the submitting thread's drain, before the submission's
/// refreshes) The ledger's net over exempt memory `[a, b)`: for each title buffer's copy over it (with a CPU
/// side of its own: not in place, not a mapped window), the runs where title memory differs from the CPU side
/// and nothing told of them is still to be taken (the copy's view is clean over them; no shader range of it
/// pending), joined across 64 bytes. With `only`, that copy alone. (bytes compared, copies looked at, runs as
/// (copy id, start, end), at most `most`.) Under `VICTORY_GRAPHICS_NO_BACK` a copy's CPU side holds what the
/// title last wrote there as the copy took it, so a difference with nothing to take is a write nobody told.
pub(crate) fn net_compare(a: usize, b: usize, only: Option<u64>, most: usize) -> (usize, usize, Vec<(u64, usize, usize)>) {
    // (Round 14) The buffers that meet `[a, b)`, by a range of the table and the long ones, not a walk of the
    // whole table under its lock (rounds 13's 2.5-7 ms a frame, growing with the table, for 1 MiB compared).
    let keep = |s: &Arc<Shadow>| {
        // Not a copy whose CPU side holds what is not title memory's by design: the structure builder's stores
        // (`keep_stores`) and by-address windows send only the dwords the title changed.
        !s.mapped && s.place.is_none() && !s.window && !s.changes_only.load(Ordering::Relaxed) && only.is_none_or(|id| s.id == id)
    };
    let copies: Vec<Arc<Shadow>> = {
        let map = buffers_read();
        let (a64, b64) = (a as u64, b as u64);
        let mut copies: Vec<Arc<Shadow>> = map
            .range((a64.saturating_sub(NET_SHORT), 0)..(b64, 0))
            .filter(|(key, entry)| entry.end - key.0 <= NET_SHORT && a64 < entry.end)
            .filter_map(|(_, entry)| entry.shadow.clone())
            .filter(keep)
            .collect();
        let long = LONG_BUFFERS.lock().unwrap_or_else(|e| e.into_inner());
        for key in long.range(..(b64, 0)) {
            if let Some(entry) = map.get(key)
                && entry.end - key.0 > NET_SHORT
                && a64 < entry.end
                && let Some(s) = entry.shadow.as_ref().filter(|s| keep(s))
            {
                copies.push(s.clone());
            }
        }
        copies
    };
    let (mut compared, mut found) = (0usize, Vec::new());
    // (Round 17) The two compare buffers are kept per thread, not taken from the process heap at every call: two
    // 64 KiB blocks a drain, on a heap that fragments over a run (the round-14 sampler's `RtlpFindEntry`), cost the
    // net more the longer the run (50 us a drain at the start, 230-350 us after ten minutes in r14, r15 and r16,
    // with bytes compared, copies looked at and the table's size flat).
    let (mut title, mut held) = NET_SCRATCH.with(|c| std::mem::take(&mut *c.borrow_mut()));
    for s in &copies {
        let (start, end) = (s.start as usize, (s.start + s.len) as usize);
        let (x, y) = (a.max(start), b.min(end));
        if x >= y || found.len() >= most {
            continue;
        }
        let n = y - x;
        title.resize(n, 0);
        held.resize(n, 0);
        crate::host::copy_mapped(title.as_mut_ptr(), x as *const u8, n, false);
        // SAFETY: inside the copy's CPU side (`x..y` lies in its buffer); read through the layer's copy, as
        // title memory is: nothing of the copy is refreshed at a drain, and a byte caught mid-change is looked
        // at again before it counts.
        crate::host::copy_mapped(held.as_mut_ptr(), unsafe { s.data.add(x - start) }, n, false);
        compared += n;
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut o = 0;
        while o < n {
            let k = (n - o).min(1024);
            if title[o..o + k] != held[o..o + k] {
                for i in o..o + k {
                    if title[i] != held[i] {
                        match runs.last_mut() {
                            Some(last) if x + i <= last.1 + 64 => last.1 = x + i + 1,
                            _ => runs.push((x + i, x + i + 1)),
                        }
                    }
                }
            }
            o += k;
        }
        if runs.is_empty() {
            continue;
        }
        let pending = s.pending.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for (p, q) in runs {
            if found.len() >= most {
                break;
            }
            if pending.iter().any(|&(u, v)| u < q && p < v) || !s.ledger.clean(p, q, (start, end)) {
                continue;
            }
            found.push((s.id, p, q));
        }
    }
    NET_SCRATCH.with(|c| *c.borrow_mut() = (title, held));
    (compared, copies.len(), found)
}

/// (Round 19, the ledger's net and check) Title memory `[a, b)` and copy `id`'s CPU side over it, read into `title`
/// and `held` (reused), through the buffer table as [`net_compare`] finds copies; false if no such copy holds it.
pub(crate) fn net_read(id: u64, a: usize, b: usize, title: &mut Vec<u8>, held: &mut Vec<u8>) -> bool {
    let copy: Option<Arc<Shadow>> = {
        let map = buffers_read();
        let (a64, b64) = (a as u64, b as u64);
        let short = map
            .range((a64.saturating_sub(NET_SHORT), 0)..(b64, 0))
            .filter(|(key, entry)| entry.end - key.0 <= NET_SHORT && a64 < entry.end)
            .filter_map(|(_, entry)| entry.shadow.clone())
            .find(|s| s.id == id);
        short.or_else(|| {
            let long = LONG_BUFFERS.lock().unwrap_or_else(|e| e.into_inner());
            long.range(..(b64, 0))
                .filter_map(|key| map.get(key))
                .filter(|entry| a64 < entry.end)
                .filter_map(|entry| entry.shadow.clone())
                .find(|s| s.id == id)
        })
    };
    let Some(s) = copy.filter(|s| !s.mapped && s.place.is_none()) else {
        return false;
    };
    let (start, end) = (s.start as usize, (s.start + s.len) as usize);
    if a < start || b > end || a >= b {
        return false;
    }
    let n = b - a;
    title.resize(n, 0);
    held.resize(n, 0);
    crate::host::copy_mapped(title.as_mut_ptr(), a as *const u8, n, false);
    // SAFETY: inside the copy's CPU side (`a..b` lies in its buffer), read as `net_compare` reads it.
    crate::host::copy_mapped(held.as_mut_ptr(), unsafe { s.data.add(a - start) }, n, false);
    true
}

thread_local! {
    /// (Round 17) [`net_compare`]'s title and CPU-side buffers, reused.
    static NET_SCRATCH: std::cell::RefCell<(Vec<u8>, Vec<u8>)> = const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
}

/// (Round 16, `VICTORY_TOLD_CHECK=1`) What the check found in `[at, at + len)` of a copy after its submission's
/// refreshes: `Err` names why the copy is not compared (its CPU side is not the title's bytes by design); `Ok` gives
/// the bytes compared, the runs where the title's bytes and the copy's CPU side differ (joined across 64 bytes),
/// whether a run was left out for a pending shader write, and whether the ledger still has told pieces to take there.
#[cfg(feature = "diagnostics")]
pub(crate) struct CheckDiff {
    pub(crate) compared: usize,
    pub(crate) runs: Vec<(usize, usize, bool)>,
    pub(crate) shader: usize,
}

#[cfg(feature = "diagnostics")]
impl Shadow {
    /// (Round 19) `windows`: a window copy (title memory outside buffers) is compared too (`VICTORY_TOLD_CHECK=all`,
    /// and every look again): its CPU side holds the title's bytes as it last took them, as a buffer's copy does.
    pub(crate) fn told_check(&self, at: usize, len: usize, title: &mut Vec<u8>, held: &mut Vec<u8>, windows: bool) -> Result<CheckDiff, &'static str> {
        if self.mapped {
            return Err("mapped");
        }
        // (Engineer R, `VICTORY_POOL_PULL=1`) Pool bytes the card copies out of the title's memory: the CPU side is not
        // their reference (the card check judges the card side).
        if crate::host::pull::lets_off(self, at, len) {
            return Err("pool pulled by the card (VICTORY_POOL_PULL)");
        }
        if self.place.is_some() {
            return Err("in place");
        }
        if self.window && !windows {
            return Err("window");
        }
        if self.changes_only.load(Ordering::Relaxed) {
            return Err("changes only");
        }
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (x, y) = (at.max(start), (at + len).min(end));
        if x >= y {
            return Err("outside");
        }
        let n = y - x;
        title.resize(n, 0);
        held.resize(n, 0);
        crate::host::copy_mapped(title.as_mut_ptr(), x as *const u8, n, false);
        // SAFETY: `x..y` lies in the copy's CPU side; read through the layer's copy as title memory is.
        crate::host::copy_mapped(held.as_mut_ptr(), unsafe { self.data.add(x - start) }, n, false);
        let mut runs: Vec<(usize, usize)> = Vec::new();
        let mut o = 0;
        while o < n {
            let k = (n - o).min(1024);
            if title[o..o + k] != held[o..o + k] {
                for i in o..o + k {
                    if title[i] != held[i] {
                        match runs.last_mut() {
                            Some(last) if x + i <= last.1 + 64 => last.1 = x + i + 1,
                            _ => runs.push((x + i, x + i + 1)),
                        }
                    }
                }
            }
            o += k;
        }
        let pending = self.pending.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut out = CheckDiff { compared: n, runs: Vec::new(), shader: 0 };
        for (p, q) in runs {
            if pending.iter().any(|&(u, v)| u < q && p < v) {
                out.shader += 1;
                continue;
            }
            out.runs.push((p, q, !self.ledger.clean(p, q, (start, end))));
        }
        Ok(out)
    }
}

/// For the in-place census (`crate::inplace`): the title buffers (start,
/// bytes, false) and the windows outside buffers that have a copy (start,
/// bytes, true).
pub(crate) fn spans() -> Vec<(u64, u64, bool)> {
    let mut spans: Vec<(u64, u64, bool)> = buffers_read().iter().map(|(key, entry)| (key.0, entry.end - key.0, false)).collect();
    let loose = LOOSE.read().unwrap_or_else(|e| e.into_inner());
    spans.extend(loose.keys().map(|&(start, len)| (start, len, true)));
    spans
}

/// Inspect an overlapping copy without creating one for the census.
pub(crate) fn demand_copy_kind(start: u64, len: u64, loose: bool) -> &'static str {
    let kind = |shadow: &Shadow| {
        if shadow.place.is_some() { "in place" }
        else if shadow.carded() { "VRAM" }
        else { "RAM" }
    };
    if loose {
        let windows = LOOSE.read().unwrap_or_else(|e| e.into_inner());
        return windows.get(&(start, len)).map_or("gone", |shadow| kind(shadow));
    }
    let buffers = buffers_read();
    buffers.range((start, 0)..=(start, usize::MAX))
        .filter(|(_, entry)| entry.end - start == len)
        .find_map(|(_, entry)| entry.shadow.as_deref().map(kind))
        .unwrap_or("no copy")
}

/// Freeze new renderer copies while the demand owner publishes its views.
pub(crate) fn with_demand_spans(expected: &Arc<Shadow>, f: impl FnOnce(&[(u64, u64, bool)])) {
    let buffers = buffers_read();
    // The same address and length can be registered again during preparation.
    // Publish only if the exact shadow retained by the transfer is still live.
    let (start, bytes) = expected.span();
    if !buffers.range((start, 0)..=(start, usize::MAX)).any(|(_, entry)| {
        entry.end - start == bytes && entry.shadow.as_ref().is_some_and(|s| Arc::ptr_eq(s, expected))
    }) {
        return;
    }
    let loose = LOOSE.read().unwrap_or_else(|e| e.into_inner());
    let mut spans: Vec<_> = buffers.iter().map(|(key, entry)| (key.0, entry.end - key.0, false)).collect();
    spans.extend(loose.keys().map(|&(start, len)| (start, len, true)));
    f(&spans)
}

/// The copy of the innermost title buffer holding `[address, address +
/// len)`, made on first use. A `len` of 0 or 1 is an ask without a length
/// (a root view: the caller reads on to the copy's end).
pub(crate) fn find(address: u64, len: u64) -> Option<Arc<Shadow>> {
    lookup(address, len, false)
}

/// As [`find`], for an ask that is done with the copy when its list has
/// run (a draw's vertex and index buffers, indirect arguments): outside
/// buffer objects it takes a window that is there already and holds the
/// range ([`holder`]), and makes one of its own only if none does.
///
/// [`find`] names a window by the ask alone, which a descriptor slot needs
/// (the slot shows the window its view found when it was made, and the
/// pass that brings it up to date must find the same one). A draw needs no
/// such thing: it binds the copy it found and brings that copy up to date.
/// Named by the ask alone, every draw's range was a window of its own
/// wherever the windows are cut finer than 4 MiB: draws that bind
/// different ranges of the same memory then each copied their range, and
/// windows nothing asked for again for ten seconds were let go and made
/// (and copied) anew. Run 71, on a 256 KiB grid: 350 MB copied per frame
/// against 120 MB, 7,087 write-watch askings against 2,600, and 5,263
/// windows (4.5 GB) let go in two minutes against 393 in a whole run.
pub(crate) fn find_any(address: u64, len: u64) -> Option<Arc<Shadow>> {
    // With whole windows (the default) there is one window to a cell and
    // nothing to choose: exactly `find`.
    if !fine() {
        return find(address, len);
    }
    lookup(address, len, true)
}

/// (coder K, `VICTORY_PAGE_KINDS` touch sampling) Whether a copy of a title buffer, or a window, covers `at`.
pub(crate) fn copy_over(at: u64) -> bool {
    peek(at, 1).is_some() || {
        let loose = LOOSE.read().unwrap_or_else(|e| e.into_inner());
        loose.range(..=(at, u64::MAX)).rev().take(64).any(|(&(s, l), _)| s <= at && s + l > at)
    }
}

/// The copy [`find`] gives for a range inside a title buffer, if it was made.
pub(crate) fn peek(address: u64, len: u64) -> Option<Arc<Shadow>> {
    let end = address.checked_add(len.max(1))?;
    buffers_read().range(..=(address, usize::MAX)).rev().take(64).find(|(_, e)| e.end >= end).and_then(|(_, e)| e.shadow.clone())
}

fn lookup(address: u64, len: u64, any: bool) -> Option<Arc<Shadow>> {
    let quick = quick_find();
    if quick && let Some(shadow) = found(address, len) {
        return Some(shadow);
    }
    let end = address.checked_add(len.max(1))?;
    let _candidate = {
        let map = buffers_read();
        match map.range(..=(address, usize::MAX)).rev().take(64).find(|(_, e)| e.end >= end) {
            // The copy is made already (nearly always).
            Some((_, Entry { shadow: Some(shadow), .. })) => {
                if quick {
                    // (Nobody changes the map while this lock is held.)
                    remember(address, len, BUFFERS_CHANGED.load(Ordering::SeqCst), shadow);
                }
                return Some(shadow.clone());
            }
            Some((&key, entry)) => Some((key, entry.end - key.0)),
            None => {
                drop(map);
                return loose(address, end, len <= 1, any);
            }
        }
    };
    // Remaps take the mapping lock before the shadow table. Acquire the
    // read guard in the same order and keep it through first publication.
    #[cfg(feature = "diagnostics")]
    let prepared = _candidate.and_then(|(key, len)| {
        if !crate::inplace::graphics_section_bind() || !crate::inplace::graphics_section_target(key.0, len) {
            return None;
        }
        let guard = crate::watch::title_memory_reading_now_in(key.0 as usize, crate::inplace::GRAPHICS_BYTES as usize)?;
        let (placed, section) = crate::inplace::place_graphics_section(key.0)?;
        Some((key, guard, placed, section))
    });
    // (Engineer R3, `VICTORY_SECTION_CARD`) A member's place in the members' buffer, before the shadow table is
    // locked (as the mapping lock comes before it).
    let section_card = _candidate.and_then(|(key, len)| {
        let host = host()?;
        if !cards() || !host.card_ready() || wc_bar() || crate::sections::card_mode() == 0 {
            return None;
        }
        let size = len.next_multiple_of(1 << 16);
        if size < card_limits().0 && !card_all() {
            return None;
        }
        let card = crate::sections::card_for(host, key.0, len, size);
        Some((key, len, card))
    });
    #[cfg(feature = "diagnostics")]
    let shared = _candidate.and_then(|(key, len)| {
        let host = host()?;
        if !cards() || !host.card_ready() || wc_bar() {
            return None;
        }
        let (resource, bias) = crate::inplace::shared_vram_card(host, key.0, len)?;
        Some((key, len, resource, bias))
    });
    let mut map = buffers();
    let key = map
        .range(..=(address, usize::MAX))
        .rev()
        .take(64)
        .find(|(_, e)| e.end >= end)
        .map(|(k, _)| *k);
    let Some(key) = key else {
        drop(map);
        return loose(address, end, len <= 1, any);
    };
    #[cfg(feature = "diagnostics")]
    if let Some((candidate, _guard, placed, section)) = prepared
        && candidate == key
        && map.get(&key).is_some_and(|entry| entry.shadow.is_none() && crate::inplace::graphics_section_target(key.0, entry.end - key.0))
    {
        let end = key.0 + crate::inplace::GRAPHICS_BYTES;
        let loose = LOOSE.read().unwrap_or_else(|e| e.into_inner());
        let other_buffer = map.range(..(end, 0)).any(|(&other, entry)| other != key && entry.end > key.0);
        let window = loose.range(..(end, 0)).any(|(&(start, len), _)| start.saturating_add(len) > key.0);
        if !other_buffer && !window && crate::inplace::graphics_section_bound(key.0, section) {
            let mut shadow = Shadow::placed(placed, key.0, crate::inplace::GRAPHICS_BYTES, false);
            shadow.graphics_shared = true;
            let shadow = Arc::new(shadow);
            // Ordinary descriptor records can outlive this application's view.
            // Keep the one validated backing through the experiment.
            static PINNED: std::sync::OnceLock<Arc<Shadow>> = std::sync::OnceLock::new();
            let _ = PINNED.set(shadow.clone());
            map.get_mut(&key)?.shadow = Some(shadow.clone());
            return Some(shadow);
        }
        tracing::warn!(other_buffer, window, "graphics section binding fell back before first use");
    }
    let entry = map.get_mut(&key)?;
    if entry.shadow.is_none() {
        let len = entry.end - key.0;
        // Rounded up so that views ending in the buffer's last 256 bytes fit.
        // Shaders write some buffers (unordered access), so not upload memory.
        let size = len.next_multiple_of(1 << 16);
        // In place, if asked for and the memory can be opened
        // (`crate::inplace::place_for`): the buffer is the title's own
        // memory. Not the big ones `cards` puts in the card's memory: those
        // are read too often to stay in the PC's.
        let big = cards() && (size >= card_limits().0 || card_all());
        // (Round 28B, `VICTORY_WC_INPLACE=1`) In the in-place wc arena: the arena's card buffer at its place, whatever
        // the size (the title's own memory is the card's).
        if let Some(placed) = crate::wcinplace::placed_for(key.0, len, false) {
            entry.shadow = Some(Arc::new(Shadow::placed(placed, key.0, len, false)));
            return entry.shadow.clone();
        }
        if !big && let Some(placed) = crate::inplace::place_for(key.0, len, false) {
            entry.shadow = Some(Arc::new(Shadow::placed(placed, key.0, len, false)));
            return entry.shadow.clone();
        }
        // Write-combined memory with `VICTORY_WC_BAR`: one buffer in the card's
        // memory that the CPU maps, no CPU's side, nothing sent, and what
        // shaders write stays there ([`wc_bar`]).
        if wc_bar()
            && is_write_combined(key.0, len)
            && let Some((buffer, data)) = wc_mapped_for(size)
        {
            crate::host::name(&buffer, || {
                format!("title buffer {:#x}+{len:#x} mapped on the card", key.0)
            });
            tracing::info!(
                start = format_args!("{:#x}", key.0),
                len,
                "a write-combined buffer's host copy is in card memory the CPU maps"
            );
            // SAFETY: a live buffer.
            let gpu = unsafe { buffer.GetGPUVirtualAddress() };
            let mut shadow = Shadow::new(buffer, data, gpu, key.0, len);
            shadow.mapped = true;
            *shadow.wc.get_mut() = 2;
            entry.shadow = Some(Arc::new(shadow));
            return entry.shadow.clone();
        }
        let (buffer, data) = host()?.shared_buffer(size)?;
        crate::host::name(&buffer, || format!("title buffer {:#x}+{len:#x}", key.0));
        // (Engineer R3) A member: its CPU side holds title memory from the start (the reference a landing merges
        // against, if its pages are ahead already).
        let section_card = section_card.filter(|(candidate, bytes, _)| *candidate == key && *bytes == len);
        if section_card.is_some() {
            crate::host::copy_mapped(data, key.0 as *const u8, len as usize, false);
        }
        let section_card = section_card.and_then(|(_, _, card)| card);
        // A big one, with `cards`: shaders get a buffer in the card's own
        // memory, and the one just made is the CPU's side.
        #[cfg(feature = "diagnostics")]
        let shared = shared.filter(|(candidate, bytes, _, _)| *candidate == key && *bytes == len)
            .map(|(_, _, resource, bias)| (resource, bias));
        #[cfg(not(feature = "diagnostics"))]
        let shared: Option<(ID3D12Resource, u64)> = None;
        let on_card = if let Some((resource, bias)) = section_card.or(shared) {
            CARD_BYTES[0].fetch_add(size, Ordering::Relaxed);
            Some((resource, bias, true))
        } else {
            card_for(size).map(|resource| (resource, 0, false))
        };
        let (buffer, card, card_bias, shared_card) = match on_card {
            Some((on_card, bias, shared)) => {
                if !shared {
                    crate::host::name(&on_card, || format!("title buffer {:#x}+{len:#x} on the card", key.0));
                }
                tracing::info!(
                    start = format_args!("{:#x}", key.0),
                    len,
                    "a buffer's host copy is in the card's memory"
                );
                let card = Card {
                    staging: buffer,
                    before: Mutex::default(),
                    dirty: Mutex::default(),
                    sent: Mutex::default(),
                touched: Default::default(),
                me: std::sync::OnceLock::new(),
                    size,
                };
                (on_card, Some(card), bias, shared)
            }
            None => (buffer, None, 0, false),
        };
        // SAFETY: a live buffer.
        let gpu = unsafe { buffer.GetGPUVirtualAddress() } + card_bias;
        if len >= 16 << 20 {
            tracing::info!(
                start = format_args!("{:#x}", key.0),
                len,
                "large buffer copied to the host"
            );
        } else {
            tracing::debug!(
                start = format_args!("{:#x}", key.0),
                len,
                "buffer copied to the host"
            );
        }
        let mut shadow = Shadow::new(buffer, data, gpu, key.0, len);
        shadow.card = card;
        shadow.card_bias = card_bias;
        shadow.shared_card = shared_card;
        let shadow = Arc::new(shadow);
        if shadow.card.is_some() {
            carded(&shadow);
            crate::sections::joined(&shadow);
        }
        entry.shadow = Some(shadow);
    }
    entry.shadow.clone()
}

/// Titles also use memory outside any buffer object as GPU memory (
/// the title's interface vertices, from its own allocator). Such memory
/// gets copies of the aligned windows it touches.
/// A window nothing names any more is let go ([`let_go_idle`]).
/// shortcut: a window is 4 MiB however little of it is read (the memory
/// line says how much was ever asked for, and how much was ever copied);
/// [`window`] cuts the windows of asks that give a length on a finer grid.
const WINDOW: u64 = 4 << 20;

/// The grid the windows of asks with a length are cut on, in bytes: 4 MiB
/// unless `VICTORY_WINDOW_KB` names a smaller power of two (64 at least).
/// A window is the PC's memory, all of it, however little of it is read:
/// 803 windows held 3.3 GB in run 60's gameplay, and all that was ever
/// asked for in them lay within 1.6 GB. On a grid of 1 MiB or 256 KiB a
/// window ends nearer to what is read. An ask without a length keeps the
/// 4 MiB grid whatever is set: a root view reads from its address to its
/// window's end, and mesh streams bound that way reach megabytes.
/// shortcut: the default stays 4 MiB until a run with the memory line's
/// window counts has shown what the finer grids give; the same memory
/// asked for with different ranges then lies in more than one window.
fn window() -> u64 {
    static GRID: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *GRID.get_or_init(|| {
        let kb = std::env::var("VICTORY_WINDOW_KB").ok().and_then(|v| v.trim().parse::<u64>().ok());
        grid(kb)
    })
}

/// The window grid in bytes for a setting in KiB: a power of two from
/// 64 KiB to 4 MiB, 4 MiB for anything else.
fn grid(kb: Option<u64>) -> u64 {
    match kb {
        Some(kb) if kb.is_power_of_two() && (64..=4096).contains(&kb) => kb << 10,
        _ => WINDOW,
    }
}

/// The window (start, bytes) of title memory for an ask of `[address,
/// end)` on a grid of `grid` bytes.
fn window_of(address: u64, end: u64, grid: u64) -> (u64, u64) {
    let start = address & !(grid - 1);
    (start, end.next_multiple_of(grid) - start)
}

/// Whether the window of an ask without a length begins at the ask instead
/// of at the 4 MiB line below it. Such an ask (a root view) reads from its
/// address to the end of its 4 MiB cell; what lies below the lowest
/// address ever asked for in the cell is memory the host zeroed and nothing
/// reads (513 of run 65's 782 windows were asked for that way, 2,052 MB;
/// of all windows' 3,236 MB, 1,988 MB were ever copied). With this on, the
/// window is the cell's tail from the ask's step on ([`TAIL_STEP`]); an ask
/// lower in the cell later makes a longer tail, which every ask from then
/// on takes, and the shorter one goes when nothing holds it any more.
/// shortcut: off unless `VICTORY_WINDOW_TAILS=1`. A longer tail is another
/// host buffer than the shorter one: what was bound to the shorter stays
/// right only because every list brings up to date the copy it bound
/// (`draw.rs` keeps a root view's copy with its slot). It pays only
/// together with `VICTORY_WINDOW_KB` below 4096: on the 4 MiB grid an ask
/// with a length in the same cell makes the whole cell's window, and the
/// tail is that.
fn tails() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WINDOW_TAILS").is_some_and(|v| v == "1"))
}

/// Tails begin on multiples of this. A longer tail is a new host buffer,
/// filled from title memory from its first byte to its last: begun on the
/// 64 KiB page of each ask, a cell whose asks came from the top down made
/// up to 63 of them, one after the other (part of run 71's copies). On
/// this step it is 15 at most, and a tail holds up to 192 KiB it did not
/// need.
const TAIL_STEP: u64 = 256 << 10;

/// The window (start, bytes) a tail ask at `address` makes: from the ask's
/// step ([`TAIL_STEP`]) to the end of its 4 MiB cell.
fn tail_of(address: u64, end: u64) -> (u64, u64) {
    let (cell, len) = window_of(address, end, WINDOW);
    let start = address & !(TAIL_STEP - 1);
    (start, cell + len - start)
}

/// Of `windows` (start, bytes), the one an ask of `[address, end)` that
/// may take any window takes ([`find_any`]): the longest that holds the
/// whole range.
fn holder(windows: impl Iterator<Item = (u64, u64)>, address: u64, end: u64) -> Option<(u64, u64)> {
    windows
        .filter(|&(start, bytes)| start <= address && start + bytes >= end)
        .max_by_key(|&(start, bytes)| (bytes, std::cmp::Reverse(start)))
}

/// Whether windows may be smaller than their 4 MiB cell (a finer grid, or
/// tails): only then is there more than one window to choose from.
fn fine() -> bool {
    tails() || window() < WINDOW
}

/// For the memory line: the bytes of title memory the windows alive lie
/// over (each byte once), beside the windows' own bytes in
/// [`memory`]: the difference is memory that is in more than one window,
/// which is copied once for each.
#[cfg(feature = "diagnostics")]
pub(crate) fn window_cover() -> u64 {
    let loose = LOOSE.write().unwrap_or_else(|e| e.into_inner());
    cover(loose.keys().copied())
}

/// The bytes `windows` (start, bytes; in order of start) lie over, each
/// byte once.
#[cfg_attr(not(any(test, feature = "diagnostics")), allow(dead_code))]
fn cover(windows: impl Iterator<Item = (u64, u64)>) -> u64 {
    let (mut covered, mut reached) = (0, 0);
    for (start, bytes) in windows {
        let end = start + bytes;
        if end > reached {
            covered += end - start.max(reached);
            reached = end;
        }
    }
    covered
}

/// Of `windows` (start, bytes; in order), the longest tail a tail ask at
/// `address` can take: the first that begins in the ask's cell at or below
/// the ask's page and ends where the cell ends.
fn longest_tail(windows: impl Iterator<Item = (u64, u64)>, address: u64, end: u64) -> Option<(u64, u64)> {
    let (cell, len) = window_of(address, end, WINDOW);
    let step = address & !(TAIL_STEP - 1);
    windows
        .filter(|&(start, bytes)| start >= cell && start <= step && start + bytes == cell + len)
        .min()
}

/// Whether `[address, address + len)` lies in one title buffer.
pub(crate) fn in_buffer(address: u64, len: u64) -> Option<(u64, u64)> {
    let end = address.checked_add(len)?;
    let map = buffers_read();
    let found = map.range(..=(address, usize::MAX)).rev().take(64).find(|(_, e)| e.end >= end);
    found.map(|(k, e)| (k.0, e.end - k.0))
}

/// Whether a title buffer of at most `most` bytes lies in `[address, address
/// + len)`, all of it or in part.
pub(crate) fn small_buffer_in(address: u64, len: u64, most: u64) -> bool {
    let map = buffers_read();
    map.range((address.saturating_sub(most), 0)..(address + len, 0))
        .any(|(key, entry)| entry.end > address && entry.end - key.0 <= most)
}

/// A copy of the memory `[start, start + len)` (an arena of
/// [`crate::memory`]'s, its directory, title memory around a small buffer)
/// for the programs that find memory by address, on the card: the structures
/// rays are traced through, read with every step of every ray.
///
/// What shaders write there by address is not brought back, so the copy is
/// the only place that has it. The CPU's side holds the bytes as they were
/// last taken, and only dwords that changed since go up.
pub(crate) fn by_address(start: u64, len: u64) -> Option<Arc<Shadow>> {
    let host = host()?;
    if !cards() || !host.card_ready() {
        return None;
    }
    // At most so much on the card's own memory (4 GiB unless
    // `VICTORY_MEMORY_CARD_MB` says otherwise), and while it has room; past
    // that the side shaders see is in the PC's memory.
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    static USED: AtomicU64 = AtomicU64::new(0);
    let most = *MOST.get_or_init(|| {
        let mb = std::env::var("VICTORY_MEMORY_CARD_MB").ok().and_then(|v| v.trim().parse::<u64>().ok());
        mb.unwrap_or(4096) << 20
    });
    let room = host.video_memory().is_none_or(|[budget, used, ..]| used + len < budget / 100 * 97);
    let (staging, data) = host.shared_buffer(len)?;
    let on_card = if room && USED.fetch_add(len, Ordering::Relaxed) + len <= most {
        host.uav_buffer(len)
    } else {
        None
    };
    let buffer = match on_card {
        Some(buffer) => buffer,
        None => host.shared_buffer(len)?.0,
    };
    crate::host::name(&staging, || format!("title memory {start:#x}+{len:#x} by address, the CPU's side"));
    crate::host::name(&buffer, || format!("title memory {start:#x}+{len:#x} by address"));
    // (Counted down with the windows' on the card when it goes.)
    WINDOW_CARD_BYTES.fetch_add(len, Ordering::Relaxed);
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() };
    let mut shadow = Shadow::new(buffer, data, gpu, start, len);
    shadow.window = true;
    shadow.changes_only.store(true, Ordering::Relaxed);
    shadow.card = Some(Card {
        staging,
        before: Mutex::default(),
        dirty: Mutex::default(),
        sent: Mutex::default(),
        touched: Default::default(),
        me: std::sync::OnceLock::new(),
        size: len,
    });
    let shadow = Arc::new(shadow);
    carded(&shadow);
    Some(shadow)
}

/// (Fox F, memory audit item 3) Windows made since the start and their bytes:
/// with finer windows or tails, how often one is made again.
pub(crate) static WINDOWS_MADE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Copies of title memory outside buffers, by (start, length).
static LOOSE: std::sync::RwLock<BTreeMap<(u64, u64), Arc<Shadow>>> = std::sync::RwLock::new(BTreeMap::new());

/// (Round 22) How often [`LOOSE`] was taken to be changed: counted when its
/// writers' lock is taken to change it ([`loose_write`]), before anything is
/// looked at or changed under it, as [`BUFFERS_CHANGED`] is for [`BUFFERS`].
static LOOSE_CHANGED: AtomicU64 = AtomicU64::new(1);

/// [`LOOSE`] taken to be changed.
fn loose_write() -> std::sync::RwLockWriteGuard<'static, BTreeMap<(u64, u64), Arc<Shadow>>> {
    let map = LOOSE.write().unwrap_or_else(|e| e.into_inner());
    LOOSE_CHANGED.fetch_add(1, Ordering::SeqCst);
    map
}

/// (Round 22, `VICTORY_BUFFER_VIEW_CACHE`) The counts of changes of the two
/// tables [`find`] answers from ([`BUFFERS`], [`LOOSE`]): while neither moved
/// since an answer, [`find`] gives the same copy for the same ask. Read after
/// the copy is held (and a `SeqCst` fence), as [`found`] does: whoever lets a
/// copy go that nobody holds counts a change first, or finds it held.
pub(crate) fn find_epoch() -> (u64, u64) {
    (BUFFERS_CHANGED.load(Ordering::SeqCst), LOOSE_CHANGED.load(Ordering::SeqCst))
}

/// (Round 22, `VICTORY_BUFFER_VIEW_CACHE`) What [`find`] of `[address,
/// address + len)` notes on the window it hands out (`loose`'s `note`: when
/// it was used, the range asked for), for an answer given again without
/// asking. Copies of buffers note nothing.
pub(crate) fn found_again(shadow: &Shadow, address: u64, len: u64) {
    if !shadow.window {
        return;
    }
    let Some(end) = address.checked_add(len.max(1)) else { return };
    let now = crate::host::moment();
    if shadow.used.load(Ordering::Relaxed) != now {
        shadow.used.store(now, Ordering::Relaxed);
    }
    if shadow.asked[0].load(Ordering::Relaxed) > address {
        shadow.asked[0].fetch_min(address, Ordering::Relaxed);
    }
    if shadow.asked[1].load(Ordering::Relaxed) < end {
        shadow.asked[1].fetch_max(end, Ordering::Relaxed);
    }
    if len <= 1 {
        shadow.unsized_asks.fetch_add(1, Ordering::Relaxed);
    }
}

fn loose(address: u64, end: u64, unsized_ask: bool, any: bool) -> Option<Arc<Shadow>> {
    let (cell, _) = window_of(address, end, WINDOW);
    let named = window_of(address, end, if unsized_ask { WINDOW } else { window() });
    // Under the lock, with the handing out: see `let_go_idle`.
    let note = |shadow: &Shadow| {
        // (Read first: the lines are shared by all recording threads.)
        let now = crate::host::moment();
        if shadow.used.load(Ordering::Relaxed) != now {
            shadow.used.store(now, Ordering::Relaxed);
        }
        if shadow.asked[0].load(Ordering::Relaxed) > address {
            shadow.asked[0].fetch_min(address, Ordering::Relaxed);
        }
        if shadow.asked[1].load(Ordering::Relaxed) < end {
            shadow.asked[1].fetch_max(end, Ordering::Relaxed);
        }
        if unsized_ask {
            shadow.unsized_asks.fetch_add(1, Ordering::Relaxed);
        }
    };
    // The window is there already (nearly always): readers share the lock.
    if !(unsized_ask && tails()) && !(any && fine() && !unsized_ask) {
        let map = LOOSE.read().unwrap_or_else(|e| e.into_inner());
        if let Some(shadow) = map.get(&named) {
            note(shadow);
            return Some(shadow.clone());
        }
    }
    let pick = |map: &BTreeMap<(u64, u64), Arc<Shadow>>| -> (u64, u64) {
        if unsized_ask && tails() {
            let there = map.range((cell, 0)..=(address, u64::MAX)).map(|(key, _)| *key);
            longest_tail(there, address, end).unwrap_or_else(|| tail_of(address, end))
        } else if any && fine() && !unsized_ask {
            // The windows that begin in the ask's cell at or below the ask (one
            // that begins in a cell below and reaches this far is passed over:
            // the ask then makes its own).
            let there = map.range((cell, 0)..=(address, u64::MAX)).map(|(key, _)| *key);
            holder(there, address, end).unwrap_or(named)
        } else {
            named
        }
    };
    // (Fox F, memory audit item 3) With finer windows or tails the window is
    // chosen among several: chosen under the shared lock first, and the
    // writers' lock taken only to make one (before, every such ask took it:
    // recording threads waited on each other).
    if fine() {
        let map = LOOSE.read().unwrap_or_else(|e| e.into_inner());
        if let Some(shadow) = map.get(&pick(&map)) {
            note(shadow);
            return Some(shadow.clone());
        }
    }
    let mut map = loose_write();
    let (start, len) = pick(&map);
    if let Some(shadow) = map.get(&(start, len)) {
        note(shadow);
        return Some(shadow.clone());
    }
    // In place, if asked for and the window's memory can be opened: the
    // window is the title's own memory, with nothing to copy. (Round 28B)
    // So is a window in the in-place wc arena.
    if let Some(placed) = crate::wcinplace::placed_for(start, len, true).or_else(|| crate::inplace::place_for(start, len, true)) {
        let shadow = Arc::new(Shadow::placed(placed, start, len, true));
        note(&shadow);
        map.insert((start, len), shadow.clone());
        WINDOWS_MADE[0].fetch_add(1, Ordering::Relaxed);
        WINDOWS_MADE[1].fetch_add(len, Ordering::Relaxed);
        return Some(shadow);
    }
    // One buffer in the card's memory, filled by the CPU through the bus.
    if let Some((buffer, data)) = window_mapped_for(len) {
        crate::host::name(&buffer, || format!("title memory {start:#x}+{len:#x} mapped on the card"));
        // SAFETY: a live buffer.
        let gpu = unsafe { buffer.GetGPUVirtualAddress() };
        let mut shadow = Shadow::new(buffer, data, gpu, start, len);
        shadow.window = true;
        shadow.mapped = true;
        let shadow = Arc::new(shadow);
        note(&shadow);
        map.insert((start, len), shadow.clone());
        WINDOWS_MADE[0].fetch_add(1, Ordering::Relaxed);
        WINDOWS_MADE[1].fetch_add(len, Ordering::Relaxed);
        return Some(shadow);
    }
    let (buffer, data) = host()?.shared_buffer(len)?;
    crate::host::name(&buffer, || format!("title memory {start:#x}+{len:#x}"));
    // With room for windows on the card (`window_card_most`): shaders get a
    // buffer there, and the one just made is the CPU's side.
    let (buffer, card) = match window_card_for(len) {
        Some(on_card) => {
            crate::host::name(&on_card, || format!("title memory {start:#x}+{len:#x} on the card"));
            let card = Card {
                staging: buffer,
                before: Mutex::default(),
                dirty: Mutex::default(),
                sent: Mutex::default(),
                touched: Default::default(),
                me: std::sync::OnceLock::new(),
                size: len,
            };
            (on_card, Some(card))
        }
        None => (buffer, None),
    };
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() };
    tracing::debug!(
        start = format_args!("{start:#x}"),
        len,
        "loose memory copied to the host"
    );
    let mut shadow = Shadow::new(buffer, data, gpu, start, len);
    shadow.window = true;
    shadow.card = card;
    let shadow = Arc::new(shadow);
    if shadow.card.is_some() {
        carded(&shadow);
    }
    note(&shadow);
    map.insert((start, len), shadow.clone());
    WINDOWS_MADE[0].fetch_add(1, Ordering::Relaxed);
    WINDOWS_MADE[1].fetch_add(len, Ordering::Relaxed);
    Some(shadow)
}

/// Copies of single buffer views' own bytes ([`exact`]), by (start,
/// bytes), each with the asking that last took it; and the askings so far.
#[allow(clippy::type_complexity)]
static EXACT: Mutex<(u64, BTreeMap<(u64, u64), (Arc<Shadow>, u64)>)> = Mutex::new((0, BTreeMap::new()));

/// Since the last frame line: askings for such copies, and copies made.
static EXACT_STATS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// A copy of the title memory `[address, address + len)` that starts at
/// `address` itself: for a buffer view whose bytes do not start on an
/// element of the copy its buffer has (`descriptor/host.rs` `view_home`).
/// A host view counts its first element from its buffer's start; a console
/// view starts at any address, and the title places views at ring
/// positions inside its big GPU heap. Such a view was refused and its slot
/// read zeros ("buffer view not on an element of its host copy", in every
/// run; upstream VIctory 86a5ed6 found its meshlet culling constants and
/// colour-bake parameter blocks among them and gives each a copy of its
/// own bytes, as here).
///
/// The copy is brought up to date and written back like any other (a list
/// refreshes the copy its view's slot shows, `buffer_copy`). Kept by
/// (start, bytes) for as long as a list or a slot holds it; of the others,
/// those not asked for lately go once there are many (ring positions
/// change every frame).
pub(crate) fn exact(address: u64, len: u64, parent: &Arc<Shadow>) -> Option<Arc<Shadow>> {
    /// Copies kept before the idle ones are looked for, and the askings an
    /// idle one stays for.
    const MANY: usize = 256;
    const LATELY: u64 = 512;
    /// The largest, and no view the title made on purpose: off its dwords.
    const MOST: u64 = 64 << 20;
    if len == 0 || len > MOST || !address.is_multiple_of(4) {
        return None;
    }
    EXACT_STATS[0].fetch_add(1, Ordering::Relaxed);
    let mut guard = EXACT.lock().unwrap_or_else(|e| e.into_inner());
    let (tick, map) = &mut *guard;
    *tick += 1;
    let now = *tick;
    if let Some((shadow, used)) = map.get_mut(&(address, len)) {
        if parent.graphics_shared() && shadow.graphics_view_source.is_none() {
            crate::inplace::graphics_binding_changed("earlier exact view has a separate backing", address, len);
        }
        *used = now;
        shadow.used.store(crate::host::moment(), Ordering::Relaxed);
        return Some(shadow.clone());
    }
    if map.len() >= MANY {
        // Held by the map alone (no list), its buffer by the copy alone (no
        // slot shows it), and not asked for lately.
        map.retain(|_, (shadow, used)| {
            Arc::strong_count(shadow) > 1 || crate::host::references(&shadow.buffer) > 1 || *used + LATELY > now
        });
    }
    let source = (parent.graphics_shared() && parent.left(address) >= len && address >= parent.start).then(|| parent.clone());
    let (buffer, data) = if source.is_some() {
        (host()?.uav_buffer(len.next_multiple_of(256))?, std::ptr::null_mut())
    } else {
        host()?.shared_buffer(len.next_multiple_of(256))?
    };
    crate::host::name(&buffer, || format!("title view {address:#x}+{len:#x}"));
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() };
    let shadow = Arc::new(Shadow::new_with_graphics_view(buffer, data, gpu, address, len, source));
    map.insert((address, len), (shadow.clone(), now));
    EXACT_STATS[1].fetch_add(1, Ordering::Relaxed);
    OWN_MADE.fetch_add(1, Ordering::Relaxed);
    Some(shadow)
}

/// Copies of single views' bytes made since the start.
pub(crate) static OWN_MADE: AtomicU64 = AtomicU64::new(0);

/// With the frame line: the buffer views that got a copy of their own
/// bytes ([`exact`]), per frame over `frames`, and the copies kept now.
/// Nothing while there are none.
pub(crate) fn exact_line(frames: f64) {
    let [asked, made] = [0, 1].map(|i| EXACT_STATS[i].swap(0, Ordering::Relaxed));
    if asked == 0 {
        return;
    }
    let kept = EXACT.lock().unwrap_or_else(|e| e.into_inner()).1.len();
    tracing::info!(
        "buffer views off their copy's elements (they were refused and read zeros; VICTORY_VIEW_BYTES=0 refuses them again): \
         {:.1} asked for per frame, {:.1} copies of their own bytes made per frame, {kept} kept",
        asked as f64 / frames,
        made as f64 / frames
    );
}

#[cfg(test)]
mod write_combined_tests {
    use super::{is_write_combined, title_memory_write_combined, write_combined_freed};

    /// A copy counts as write-combined only inside one such region, and not
    /// after the region is let go (part of it or the whole allocation).
    #[test]
    fn write_combined_regions() {
        // Addresses of their own: other tests share the registry.
        let base = 0x7f00_0000_0000usize;
        title_memory_write_combined(base, 0x100_0000);
        assert!(is_write_combined(base as u64, 0x1000));
        assert!(is_write_combined(base as u64 + 0xff_f000, 0x1000));
        assert!(
            !is_write_combined(base as u64 + 0xff_f000, 0x2000),
            "past its end"
        );
        assert!(
            !is_write_combined(base as u64 - 0x1000, 0x2000),
            "before its start"
        );
        write_combined_freed(base + 0x10_0000, 0x1000);
        assert!(
            !is_write_combined(base as u64, 0x1000),
            "part of it decommitted"
        );
        let other = base + 0x1000_0000;
        title_memory_write_combined(other, 0x10_0000);
        write_combined_freed(other, 0);
        assert!(
            !is_write_combined(other as u64, 0x1000),
            "the allocation released"
        );
    }
}

#[cfg(test)]
mod window_tests {
    use super::{
        WINDOW, cover, default_card_limits_mb, grid, holder, longest_tail, resolve_card_limits,
        tail_of, window_of,
    };

    #[test]
    fn card_limits_scale_with_local_vram_budget() {
        const GIB: u64 = 1 << 30;
        const MIB: u64 = 1 << 20;

        // Unknown (WARP / query failure) and <= 12 GiB keep the 12 GB baseline.
        assert_eq!(default_card_limits_mb(None), (16, 512));
        assert_eq!(default_card_limits_mb(Some(8 * GIB)), (16, 512));
        assert_eq!(default_card_limits_mb(Some(11 * GIB)), (16, 512));
        assert_eq!(default_card_limits_mb(Some(12 * GIB)), (16, 512));

        // 16 GB tier (> 12 GiB, < 20 GiB), including WDDM budgets around 13.5–15 GiB.
        assert_eq!(default_card_limits_mb(Some(13 * GIB)), (4, 2048));
        assert_eq!(default_card_limits_mb(Some(14 * GIB)), (4, 2048));
        assert_eq!(default_card_limits_mb(Some(15 * GIB)), (4, 2048));
        assert_eq!(default_card_limits_mb(Some(16 * GIB)), (4, 2048));

        // 24–32+ GB tier (>= 20 GiB): 1 MiB min, 25% of budget capped at 8192 MiB.
        assert_eq!(default_card_limits_mb(Some(20 * GIB)), (1, 5120));
        assert_eq!(default_card_limits_mb(Some(24 * GIB)), (1, 6144));
        assert_eq!(default_card_limits_mb(Some(32 * GIB)), (1, 8192));
        assert_eq!(default_card_limits_mb(Some(48 * GIB)), (1, 8192));

        // Explicit env overrides always win, clamp min to >= 1 MiB, and saturate on overflow.
        assert_eq!(resolve_card_limits(Some(32 * GIB), Some(8), Some(4096)), (8 * MIB, 4096 * MIB));
        assert_eq!(resolve_card_limits(Some(12 * GIB), Some(0), Some(1024)), (MIB, 1024 * MIB));
        assert_eq!(resolve_card_limits(None, Some(u64::MAX), Some(u64::MAX)), (u64::MAX, u64::MAX));
        assert_eq!(resolve_card_limits(None, None, None), (16 * MIB, 512 * MIB));
    }

    /// An ask that may take any window takes the longest that holds all of
    /// it, and none that holds only a part.
    #[test]
    fn an_ask_takes_the_longest_window_that_holds_it() {
        let cell = 0xd_1200_0000u64;
        let (ask, end) = (cell + 0x9_0000, cell + 0xb_0000);
        assert_eq!(holder([].into_iter(), ask, end), None);
        let there = [
            (cell, 0x4_0000),            // ends below the ask
            (cell + 0x8_0000, 0x2_0000), // holds its first half only
            (cell + 0x8_0000, 0x4_0000), // holds it
            (cell + 0x4_0000, 0x10_0000), // holds it, longer
            (cell + 0xa_0000, 0x40_0000), // begins above it
        ];
        assert_eq!(holder(there.into_iter(), ask, end), Some((cell + 0x4_0000, 0x10_0000)));
        // Of two as long, the one that begins lower.
        let two = [(cell + 0x8_0000, 0x8_0000), (cell + 0x4_0000, 0x8_0000)];
        assert_eq!(holder(two.into_iter(), ask, end), Some((cell + 0x4_0000, 0x8_0000)));
    }

    /// What windows lie over counts each byte once.
    #[test]
    fn overlapping_windows_cover_their_memory_once() {
        assert_eq!(cover([].into_iter()), 0);
        let apart = [(0x10_0000u64, 0x4_0000u64), (0x20_0000, 0x4_0000)];
        assert_eq!(cover(apart.into_iter()), 0x8_0000);
        // One inside another, one overlapping its end, one touching.
        let over = [
            (0x10_0000u64, 0x10_0000u64),
            (0x14_0000, 0x4_0000),
            (0x1c_0000, 0x8_0000),
            (0x24_0000, 0x4_0000),
        ];
        assert_eq!(cover(over.into_iter()), 0x18_0000);
    }

    /// A tail runs from the ask's page to the end of its 4 MiB cell, and an
    /// ask takes the longest tail there is that holds it.
    #[test]
    fn covered_windows_are_found() {
        // Cell 0: a whole cell, a window in it, a tail. Cell 1: two with one
        // start; one reaching in from cell 1 into cell 2, a window in cell 2.
        let keys = [
            (0, 0x40_0000),
            (0x10_0000, 0x10_0000),
            (0x30_0000, 0x10_0000),
            (0x40_0000, 0x10_0000),
            (0x40_0000, 0x20_0000),
            (0x70_0000, 0x20_0000),
            (0x80_0000, 0x10_0000),
        ];
        let c = super::covered_windows(keys.into_iter());
        assert!(c.contains(&(0x10_0000, 0x10_0000)));
        assert!(c.contains(&(0x30_0000, 0x10_0000)), "a tail under a whole cell");
        assert!(c.contains(&(0x40_0000, 0x10_0000)));
        assert!(!c.contains(&(0, 0x40_0000)));
        assert!(!c.contains(&(0x40_0000, 0x20_0000)));
        assert!(!c.contains(&(0x70_0000, 0x20_0000)));
        assert!(!c.contains(&(0x80_0000, 0x10_0000)), "a cover from the cell below is not taken");
        // A tail under a window that does not end at the cell's end stays.
        let c = super::covered_windows([(0, 0x50_0000), (0x30_0000, 0x10_0000)].into_iter());
        assert!(!c.contains(&(0x30_0000, 0x10_0000)));
    }

    #[test]
    fn tails_run_to_the_cells_end_and_the_longest_is_taken() {
        let cell = 0xd_1200_0000u64;
        let ask = cell + 0x12_3456;
        assert_eq!(tail_of(ask, ask + 1), (cell + 0x10_0000, WINDOW - 0x10_0000));
        // The cell's first page: the whole cell, the window there always was.
        assert_eq!(tail_of(cell + 0xffff, cell + 0x1_0000), (cell, WINDOW));
        let end = cell + WINDOW;
        let tail = |from: u64| (cell + from, WINDOW - from);
        // Nothing there, or only tails that begin above the ask.
        assert_eq!(longest_tail([].into_iter(), ask, ask + 1), None);
        assert_eq!(longest_tail([tail(0x20_0000)].into_iter(), ask, ask + 1), None);
        // The longest of those that hold the ask; windows that do not reach
        // the cell's end (cut on a finer grid for asks with a length) and
        // windows of other cells are not tails.
        let there = [
            (cell - WINDOW, WINDOW),
            (cell, 0x4_0000),
            tail(0x8_0000),
            tail(0x10_0000),
            (cell + 0x10_0000, 0x4_0000),
            tail(0x20_0000),
        ];
        assert_eq!(longest_tail(there.into_iter(), ask, ask + 1), Some(tail(0x8_0000)));
        let (start, bytes) = tail(0x8_0000);
        assert!(start <= ask && start + bytes == end);
        // The whole cell's window is the longest tail of all.
        let with_whole = [(cell, WINDOW), tail(0x8_0000)];
        assert_eq!(longest_tail(with_whole.into_iter(), ask, ask + 1), Some((cell, WINDOW)));
    }

    /// The setting takes powers of two from 64 KiB to 4 MiB; anything else
    /// leaves the grid as it was.
    #[test]
    fn the_grid_is_a_power_of_two_or_the_default() {
        assert_eq!(grid(None), WINDOW);
        assert_eq!(grid(Some(4096)), WINDOW);
        assert_eq!(grid(Some(1024)), 1 << 20);
        assert_eq!(grid(Some(256)), 256 << 10);
        assert_eq!(grid(Some(64)), 64 << 10);
        for bad in [0, 32, 100, 1000, 8192] {
            assert_eq!(grid(Some(bad)), WINDOW, "{bad}");
        }
    }

    /// A window holds its ask and is cut on the grid; on the default grid
    /// it is the window there always was.
    #[test]
    fn windows_hold_their_ask_on_the_grid() {
        let (address, end) = (0xd_1234_5678u64, 0xd_1234_5678u64 + 0x9000);
        assert_eq!(window_of(address, end, WINDOW), (0xd_1200_0000, 4 << 20));
        assert_eq!(window_of(address, end, 1 << 20), (0xd_1230_0000, 1 << 20));
        assert_eq!(window_of(address, end, 256 << 10), (0xd_1234_0000, 256 << 10));
        // An ask across a grid line takes both cells.
        let end = address + 0x4_0000;
        assert_eq!(window_of(address, end, 256 << 10), (0xd_1234_0000, 512 << 10));
        for g in [64u64 << 10, 256 << 10, 1 << 20, WINDOW] {
            let (start, len) = window_of(address, end, g);
            assert!(start <= address && start + len >= end);
            assert!(start % g == 0 && len % g == 0);
        }
    }
}

/// For device-removed reports: the copy of title memory whose host range
/// starts closest below host GPU address `va`, and where `va` is in it.
pub(crate) fn near(va: u64) -> String {
    let mut all: Vec<(u64, u64, u64)> = buffers()
        .values()
        .filter_map(|e| e.shadow.as_deref().map(|s| (s.gpu, s.start, s.len)))
        .collect();
    all.extend(
        LOOSE
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(|s| (s.gpu, s.start, s.len)),
    );
    let below = all.iter().filter(|c| c.0 <= va).max();
    let above = all.iter().filter(|c| c.0 > va).min();
    let mut text = match below {
        Some(&(gpu, start, len)) => format!(
            "; the nearest title memory copy below it: {start:#x}+{len:#x} at host {gpu:#x}, offset {:#x}",
            va - gpu
        ),
        None => "; no title memory copy below it".into(),
    };
    if let Some(&(gpu, start, len)) = above {
        text.push_str(&format!(
            "; the nearest above: {start:#x}+{len:#x} at host {gpu:#x} ({} copies in all)",
            all.len()
        ));
    }
    text
}

/// (Coder J, `VICTORY_KNOWN_WRITES=1`) The filter engaged on a copy of
/// write-watched memory.
#[cfg(test)]
mod known_writes_tests {
    use super::{PAGE, Shadow, ask_runs};
    use crate::knownwrites::test_hooks as hooks;
    use std::sync::Arc;
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};

    const PAGES: usize = 8;
    const LEN: usize = PAGES * PAGE;
    const MEM_WRITE_WATCH: u32 = 0x20_0000;

    /// The mode `=1` for the test, the safety compare off; off again after.
    struct On(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);
    impl On {
        fn new() -> On {
            let l = hooks::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            hooks::set_mode(2);
            hooks::stand_aside(false);
            hooks::no_safety_compare();
            On(l)
        }
    }
    impl Drop for On {
        fn drop(&mut self) {
            hooks::stand_aside(false);
            hooks::set_mode(0);
        }
    }

    /// A copy of fresh write-watched title memory (never given back), taken
    /// once, its pages then event-covered with no mark.
    fn taken() -> (Arc<Shadow>, usize, *mut u8) {
        // SAFETY: plain allocations.
        let (region, data) = unsafe {
            (
                VirtualAlloc(std::ptr::null(), LEN, MEM_RESERVE | MEM_COMMIT | MEM_WRITE_WATCH, PAGE_READWRITE) as usize,
                VirtualAlloc(std::ptr::null(), LEN, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE).cast::<u8>(),
            )
        };
        assert!(region != 0 && !data.is_null());
        // SAFETY: the test's own memory.
        unsafe { std::ptr::write_bytes(region as *mut u8, 1, LEN) };
        let copy = Shadow::unbacked(region as u64, data, LEN as u64, false);
        assert_eq!(copy.update(region, LEN), LEN, "never taken: all of it");
        hooks::cover(region, LEN);
        (copy, region, data)
    }

    fn write(region: usize, page: usize, value: u8) {
        // SAFETY: the test's own memory.
        unsafe { ((region + page * PAGE + 8) as *mut u8).write_volatile(value) };
    }

    fn held(data: *mut u8, page: usize) -> u8 {
        // SAFETY: the copy's own bytes.
        unsafe { data.add(page * PAGE + 8).read_volatile() }
    }

    /// Event-covered pages with no mark get no ask (a write there with no
    /// event is not taken: the filter's trust); a marked page is asked and
    /// its write taken.
    #[test]
    fn covered_clean_pages_get_no_ask_and_marked_ones_do() {
        let _on = On::new();
        let (copy, region, data) = taken();
        write(region, 3, 7);
        write(region, 6, 9);
        crate::knownwrites::note(crate::knownwrites::SRC_OUR_COPY, region + 6 * PAGE, 16);
        let (asks, pages) = (hooks::f_count(crate::knownwrites::F_ASKS), hooks::f_count(crate::knownwrites::F_PAGES));
        assert!(copy.update(region, LEN) > 0);
        assert_eq!(held(data, 6), 9, "the marked page was asked and taken");
        assert_eq!(held(data, 3), 1, "the unmarked event-covered page was not asked");
        assert_eq!(hooks::f_count(crate::knownwrites::F_ASKS) - asks, 1, "one ask: the marked page's run");
        assert_eq!(hooks::f_count(crate::knownwrites::F_PAGES) - pages, (PAGES - 1) as u64);
    }

    /// A landing in flight keeps its pages asked until its bytes are in.
    #[test]
    fn a_landing_in_flight_keeps_its_pages_asked() {
        let _on = On::new();
        let (copy, region, data) = taken();
        crate::knownwrites::landing(region + 2 * PAGE, PAGE);
        write(region, 2, 5);
        assert!(copy.update(region, LEN) > 0);
        assert_eq!(held(data, 2), 5, "in flight: asked");
        crate::knownwrites::landed(region + 2 * PAGE, PAGE);
    }

    /// Standing aside (cost limit), today's tracking takes the refresh: a
    /// write on an unmarked event-covered page is found and taken.
    #[test]
    fn standing_aside_falls_back_to_the_old_tracking() {
        let _on = On::new();
        let (copy, region, data) = taken();
        hooks::stand_aside(true);
        let aside = hooks::not_count(crate::knownwrites::NOT_ASIDE);
        write(region, 4, 3);
        assert!(copy.update(region, LEN) > 0);
        assert_eq!(held(data, 4), 3, "asked the usual way");
        assert_eq!(hooks::not_count(crate::knownwrites::NOT_ASIDE), aside + 1);
    }

    /// Runs to ask: every page not spared in one, spared gaps up to `gap` joined.
    #[test]
    fn ask_runs_join_short_gaps() {
        let s = |v: &str| v.bytes().map(|b| b == b'.').collect::<Vec<bool>>();
        assert_eq!(ask_runs(&s("........"), 8), []);
        assert_eq!(ask_runs(&s("x..x...."), 2), [(0, 3)]);
        assert_eq!(ask_runs(&s("x...x..x"), 2), [(0, 0), (4, 7)]);
        assert_eq!(ask_runs(&s("xx"), 0), [(0, 1)]);
        assert_eq!(ask_runs(&s("x.x"), 0), [(0, 0), (2, 2)]);
    }
}
