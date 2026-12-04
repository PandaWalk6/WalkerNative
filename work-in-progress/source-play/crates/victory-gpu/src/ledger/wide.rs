//! (`VICTORY_LEDGER_WIDE`) The ledger over the rest of the title's graphics
//! buffer, regions D and E beside the constants pool (C), after
//! `fault-sites/re-ring-hooks-spec.md` and `re-other-uploads.md`.
//!
//! - Unset or `0`: off, the pool alone (as before). Nothing is found or hooked.
//! - `verify`: D and E stay on the old path (guards, journal), and what it
//!   finds written there is checked against what was told, region by region
//!   (D, E, the slabs).
//! - `1` (needs `VICTORY_LEDGER=1`; in diagnostics builds `VICTORY_AB` may name
//!   `VICTORY_LEDGER_WIDE`): D and E less their holes are exempt memory as the
//!   pool is, while the pool's mode is `1`. The holes stay on the old path: the
//!   D fixed region, and every copy of sub-buffer entries 0 (CPU-only objects),
//!   4 and 5 (D's: the GPU's allocation sites all lie in entry 4, whose one copy
//!   gives the same bytes to the CPU one frame and to the GPU the next). What is
//!   told is published in segments of its own in both phases; the mode changes
//!   only at a drain ([`decide`]), and a copy's view of D and E begins at the
//!   switch with what the old path still owed it ([`sync`]): no whole take.
//!
//! What is tracked: D `[[0x1475df148], +[0x1475df170])` and E `[[0x1475df150],
//! +[0x1475df178])`, read where 0x145eb2480 copies them (found by its bytes),
//! less the D fixed region (`[0x1477ae380]`, `[0x1477ae388]`), which
//! 0x1450ebad0 writes cell by cell with nothing to tell of it: a hole. Regions:
//! D, E, and the slabs (E's slab region `[0x1477ae390]`, `[0x1477ae398]`, and
//! D's 48-byte slab `[0x1477ae2f8]`, `[0x1477ae300]`), each from its slot as
//! the game's layout (0x140cc8170) has them, found from the frame-end flush job
//! (0x142678250, by its bytes).
//!
//! Producers (besides the import stubs, whose test now covers C to E's end):
//! the game's flush helper 0x144e4b670 (`rcx` start, `rdx` bytes, told after
//! the write; its whole-slab-region flush at frame end left out), the ring
//! allocator's two wrappers (their call of the core redirected: told at
//! allocation, with the hold, but for the six allocation sites whose memory
//! the GPU writes, found by the bytes before their calls), the D index table
//! builder 0x144f3f640 (its one call site redirected: the 48-byte slot it
//! returns, told after its stores), and the list writer 0x144e4b690 (its one
//! call site redirected: the dwords it appended to `[obj+0x68]`, told after).

use super::*;
use std::collections::HashMap;
use std::sync::atomic::AtomicU32;

/// What `VICTORY_LEDGER_WIDE` asks for: `OFF`, `VERIFY` or `ON`.
pub(super) fn asked() -> u8 {
    static ASKED: OnceLock<u8> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let pool = super::asked();
        let pool_one = pool.mode == ON || pool.ab.is_some();
        let one = |how: &str| {
            if pool_one {
                ON
            } else {
                tracing::warn!(how, "ledger wide: VICTORY_LEDGER_WIDE=1 needs VICTORY_LEDGER=1: off");
                OFF
            }
        };
        // (Round 14) Or by the umbrella (`VICTORY_NATIVE_UPLOADS`), its variable or its A/B bit.
        if super::ab_bit("VICTORY_LEDGER_WIDE").is_some() {
            return one("VICTORY_AB");
        }
        match super::switch_env("VICTORY_LEDGER_WIDE").as_deref().map(str::trim) {
            Some("verify") => VERIFY,
            Some("1") => one("1"),
            _ => OFF,
        }
    })
}

/// (`1`) Whether this phase asks for it: always, but with `VICTORY_AB`.
fn phase_on() -> bool {
    super::ab_pick("VICTORY_LEDGER_WIDE").unwrap_or(true)
}

/// `VERIFY` once the ranges are registered; with `1`, `ON` while it is on
/// ([`decide`]), else `OFF`.
static MODE_WIDE: AtomicU8 = AtomicU8::new(OFF);

#[inline]
pub(super) fn verifying() -> bool {
    MODE_WIDE.load(Relaxed) == VERIFY
}

/// (`1`) Whether D and E less their holes are exempt memory now.
#[inline]
pub(super) fn on() -> bool {
    MODE_WIDE.load(Relaxed) == ON
}

/// Whether writes into D and E are told now: in verify, of the tracked ranges;
/// with `1` (in both phases), of the exempt ones.
#[inline]
pub(super) fn telling() -> bool {
    MODE_WIDE.load(Relaxed) == VERIFY || EXEMPT_W_N.load(Relaxed) != 0
}

/// The parts of `[at, at + len)` that are told ([`telling`]).
#[inline]
pub(super) fn each_told(at: usize, len: usize, f: impl FnMut(usize, usize)) {
    if MODE_WIDE.load(Relaxed) == VERIFY {
        each(at, len, f);
    } else {
        each_exempt(at, len, f);
    }
}

// ---- The tracked ranges, holes cut out: (start, end, region), set once.

const MOST: usize = 8;
static RANGES: [[AtomicUsize; 3]; MOST] = [const { [const { AtomicUsize::new(0) }; 3] }; MOST];
static RANGES_N: AtomicUsize = AtomicUsize::new(0);
const REGIONS: [&str; 3] = ["D", "E", "slabs"];
const R_D: usize = 0;
const R_E: usize = 1;
const R_SLABS: usize = 2;

#[inline]
fn range(i: usize) -> (usize, usize, usize) {
    (RANGES[i][0].load(Relaxed), RANGES[i][1].load(Relaxed), RANGES[i][2].load(Relaxed))
}

/// The parts of `[at, at + len)` in tracked ranges, each cut to its range.
#[inline]
pub(super) fn each(at: usize, len: usize, mut f: impl FnMut(usize, usize)) {
    let end = at.saturating_add(len);
    for i in 0..RANGES_N.load(Acquire) {
        let (a, b, _) = range(i);
        if a < end && at < b {
            f(at.max(a), end.min(b));
        }
    }
}

/// The region of a tracked address.
#[inline]
pub(super) fn region_of(at: usize) -> Option<usize> {
    (0..RANGES_N.load(Acquire)).map(range).find(|&(a, b, _)| (a..b).contains(&at)).map(|r| r.2)
}

/// (U2, `VICTORY_DE_AFTER`) Whether a tracked address is in region E.
#[inline]
pub(super) fn in_e(at: usize) -> bool {
    region_of(at) == Some(R_E)
}

/// (U2, `VICTORY_DE_AFTER`) Where `p` lies in the ring's copies: (entry, copy, offset, copy size, side), side 0 the
/// current copy's bottom (used this frame), 1 its top, 2 between its cursors (not used this frame), 3 a copy that is
/// not the entry's current one (its frame has flipped away).
pub(super) fn ring_place(p: usize) -> Option<(usize, usize, usize, usize, u8)> {
    let f = FOUND.get()?;
    if f.copies == 0 || f.counts == 0 || f.sizes == 0 {
        return None;
    }
    for e in 0..6 {
        let (n, size) = (read_u32(f.counts + 4 * e).min(4), read_u32(f.sizes + 4 * e));
        for k in 0..n {
            let base = read_u64(f.copies + 0x18 * e + 8 * k);
            if base == 0 || !(base..base + size).contains(&p) {
                continue;
            }
            let off = p - base;
            let side = if f.bases != 0 && f.cursors != 0 && read_u64(f.bases + 8 * e) == base {
                let cursor = read_u64(f.cursors + 8 * e);
                let (lo, hi) = (cursor & 0xffff_ffff, cursor >> 32);
                if off < lo {
                    0
                } else if off >= hi {
                    1
                } else {
                    2
                }
            } else {
                3
            };
            return Some((e, k, off, size, side));
        }
    }
    None
}

/// (U2, `VICTORY_DE_AFTER`) [`ring_place`] named: "entry N copy K +off of size (bottom|top|...)".
pub(super) fn ring_place_name(p: usize) -> String {
    match ring_place(p) {
        Some((e, k, off, size, side)) => {
            let side = ["bottom, current copy", "top, current copy", "between the current copy's cursors", "copy not current"][side as usize];
            format!("entry {e} copy {k} +{off:#x} of {size:#x} ({side})")
        }
        None => "in no ring copy (or no ring layout)".into(),
    }
}

#[inline]
pub(super) fn contains(at: usize) -> bool {
    region_of(at).is_some()
}

/// Whether 64 KiB block `block` meets a tracked range.
#[inline]
pub(super) fn block(block: usize) -> bool {
    let (a, b) = (block.wrapping_mul(BLOCK), block.wrapping_mul(BLOCK).wrapping_add(BLOCK));
    (0..RANGES_N.load(Acquire)).map(range).any(|(x, y, _)| x < b && a < y)
}

/// The outer bounds of the tracked ranges, for the stubs' test.
pub(super) fn bounds() -> Option<(usize, usize)> {
    let n = RANGES_N.load(Acquire);
    (n > 0).then(|| (0..n).map(range).fold((usize::MAX, 0), |(lo, hi), (a, b, _)| (lo.min(a), hi.max(b))))
}

// ---- (`1`) The exempt ranges: D and E less the holes, on 64 KiB lines, in
// order, apart; set once, before the count. Exempt memory while [`on`].

// (Round 20) 32, not 12: `VICTORY_LEDGER_WIDE_ONLY` and `VICTORY_LEDGER_WIDE_PRODUCERS=ring` cut more pieces.
const MOST_W: usize = 32;
static EXEMPT_W: [[AtomicUsize; 2]; MOST_W] = [const { [const { AtomicUsize::new(0) }; 2] }; MOST_W];
static EXEMPT_W_N: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn exempt_range(i: usize) -> (usize, usize) {
    (EXEMPT_W[i][0].load(Relaxed), EXEMPT_W[i][1].load(Relaxed))
}

/// The parts of `[at, at + len)` in the exempt ranges, in order.
#[inline]
pub(super) fn each_exempt(at: usize, len: usize, mut f: impl FnMut(usize, usize)) {
    let end = at.saturating_add(len);
    for i in 0..EXEMPT_W_N.load(Acquire) {
        let (a, b) = exempt_range(i);
        if a < end && at < b {
            f(at.max(a), end.min(b));
        }
    }
}

#[inline]
pub(super) fn exempt_meets(from: usize, to: usize) -> bool {
    (0..EXEMPT_W_N.load(Acquire)).map(exempt_range).any(|(a, b)| a < to && from < b)
}

#[inline]
pub(super) fn exempt_contains(at: usize) -> bool {
    (0..EXEMPT_W_N.load(Acquire)).map(exempt_range).any(|(a, b)| (a..b).contains(&at))
}

/// Whether 64 KiB block `block` is in an exempt range (whole or not at all).
#[inline]
pub(super) fn exempt_block(block: usize) -> bool {
    exempt_contains(block.wrapping_mul(BLOCK))
}

/// The lowest exempt range that meets `[start, end)`.
pub(super) fn first_meeting(start: usize, end: usize) -> Option<(usize, usize)> {
    (0..EXEMPT_W_N.load(Acquire)).map(exempt_range).find(|&(a, b)| a < end && start < b)
}

/// Bytes of `[from, to)` in the exempt ranges.
pub(super) fn exempt_bytes(from: usize, to: usize) -> usize {
    (0..EXEMPT_W_N.load(Acquire)).map(exempt_range).map(|(a, b)| to.min(b).saturating_sub(from.max(a))).sum()
}

// ---- What is found by its bytes (at `install`).

/// Slots (addresses of the game's globals) and hook points, 0 where not found.
#[derive(Default, Clone, Debug)]
pub(super) struct Found {
    d_base: usize,
    d_size: usize,
    e_base: usize,
    e_size: usize,
    slab_base: usize,
    slab_size: usize,
    cursors: usize,
    bases: usize,
    sizes: usize,
    /// (`1`) Each entry's copies' addresses (`+0x18·e + 8·k`) and how many it has (`+4·e`).
    copies: usize,
    counts: usize,
    d_slab_pool: usize,
    pub(super) clwb: usize,
    pub(super) ring_core: usize,
    /// The wrappers' calls of the ring core.
    pub(super) ring_calls: Vec<usize>,
    pub(super) index_fn: usize,
    pub(super) index_call: usize,
    /// The list writer 0x144e4b690 and its one call (in 0x144e4af00).
    pub(super) list_fn: usize,
    pub(super) list_call: usize,
    /// Return addresses of the allocation sites whose memory the GPU writes.
    gpu_sites: Vec<usize>,
    /// (Round 17) The slab-region block pool's pop 0x14204e710 (pool `[0x148f05d20]`: +0x10 base, +0x20 free
    /// count, +0x28 element, +0x30 free head) and its one call, in 0x143747670 (which fills the slot it returns
    /// with inline `vmovups` stores, 0x12c bytes, nobody telling them: round 6's verify writers +0x37476fe ..
    /// +0x374778c in the slabs).
    pub(super) slot_fn: usize,
    pub(super) slot_call: usize,
    slot_pool: usize,
    /// (Round 17) The E slab pools' table (0x148f23600: pool `i` at `+8 + 8·i`; a pool: +0 its in-use byte map,
    /// +0x10 base, +0x18 packed free head, +0x20 element), from 0x144f3f960's `lea r14`.
    e_pools: usize,
    /// (Round 19) Block pool A: the slab region holds, besides the 24 E pools, the extra regions the layout's
    /// per-pool callbacks carve right after pools 3, 6, 10 and 18 (0x140cc0f80, table 0x148f23a30). After pool 3,
    /// 0x145bfc550 makes the block pool `[0x148fca1f8]` (+0x10 base, +0x18 count, +0x28 element, +0x30 free head).
    /// Its one filler, 0x14374b700 (a virtual "update if dirty", no direct caller), pops a slot through the generic
    /// pop 0x1401377e0 at its one call (0x14374b765), then stores 16 records of 16 bytes into it with inline
    /// `vmovups` (0x14374b7c5 .. 0x14374ba6e). Nobody told them before round 19: the open world's untold live
    /// slab slots.
    pub(super) slot_a_fn: usize,
    pub(super) slot_a_call: usize,
    slot_a_pool: usize,
    /// (Round 19) Block pool B `[0x148fc3100]` (after E pool 18, filled by 0x144f3f8c0's memcpy: told), for the
    /// classifiers only.
    slot_b_pool: usize,
}

impl Found {
    /// The addresses of the slab region's base and size slots (0: not found).
    pub(super) fn slab_slots(&self) -> (usize, usize) {
        (self.slab_base, self.slab_size)
    }

    /// (Round 13, review 17) Whether all six GPU-output sites were found: `1` needs them (a site missed in a
    /// layout that put it in exempt memory would be told and compared, its shader output overwritten).
    pub(super) fn gpu_sites_all(&self) -> bool {
        self.gpu_sites.len() == GPU_SITES.len()
    }
}

static FOUND: OnceLock<Found> = OnceLock::new();

/// The six allocation sites whose memory the GPU writes, all in entry 4 (D):
/// the 12 bytes before each one's `call` of a ring wrapper, each unique among
/// the wrappers' 202 call sites in this build. Spec section 3's four strong
/// ones in D and its two candidates, whose blocks the CPU only hands to
/// binding calls (`[0x1487ba5c0]` to 0x140a71dd0 and 0x144d9dcc0, `[rsi+0x48]`
/// to nothing that stores through it). Not the fifth strong one, 0x144e31ddb
/// (E e1 top, 4·m at `[obj+0x68]`): the list writer 0x144e4b690 fills it later
/// (round 6's verify: its stores at +0x4e4b780, "late fills"), so it is told
/// at allocation and the writer's appends after it ([`list`]).
const GPU_SITES: [[u8; 12]; 6] = [
    [0x41, 0xb8, 0x04, 0x00, 0x00, 0x00, 0xc1, 0xe1, 0x02, 0x89, 0x4e, 0x60], // 0x144e31d9d, D e4 top 4·n
    [0x00, 0x00, 0x41, 0xb8, 0x04, 0x00, 0x00, 0x00, 0x48, 0x89, 0x46, 0x50], // 0x144e31db6, D e4 top 0x20
    [0x7d, 0x3b, 0x1b, 0x08, 0x89, 0x43, 0x14, 0xc5, 0xf8, 0x11, 0x73, 0x18], // 0x140b87e20, D e4 bottom 4·n
    [0x78, 0x11, 0x74, 0x24, 0x18, 0x41, 0x8b, 0x4f, 0x10, 0xc1, 0xe1, 0x02], // 0x1435d398e, D e4 bottom
    [0x00, 0xba, 0x05, 0x00, 0x00, 0x00, 0x41, 0xb9, 0x04, 0x00, 0x00, 0x00], // 0x1435c776d, D e4 bottom 4·n
    [0x04, 0x00, 0x00, 0x00, 0x8b, 0x3c, 0x81, 0x89, 0xf9, 0xc1, 0xe1, 0x04], // 0x1403de965, D e4 top 16·n
];

/// Finds everything once; `None` if a hook point is missing (then nothing of
/// the wide hooks is installed).
pub(super) fn find() -> Option<&'static Found> {
    use crate::pooltable::{calls_to, find_all, rip};
    if FOUND.get().is_none() {
        let pats = [
            // 0: 0x145eb2480, copies D base, D size, E base, E size.
            "48 8B 05 ?? ?? ?? ?? 48 89 05 ?? ?? ?? ?? 48 8B 05 ?? ?? ?? ?? 48 89 05 ?? ?? ?? ?? 48 8B 05 ?? ?? ?? ?? 48 89 05 ?? ?? ?? ?? 48 8B 05 ?? ?? ?? ?? 48 89 05 ?? ?? ?? ?? 48 8B 05 ?? ?? ?? ?? 48 8B 40 18 48 2B 05 ?? ?? ?? ?? 48 C1 E8 05 89 05 ?? ?? ?? ?? C3",
            // 1: 0x142678250, the frame-end flush job.
            "48 83 EC 28 8B 15 ?? ?? ?? ?? 48 8B 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 8B 15 ?? ?? ?? ?? 48 8B 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 8B 15 ?? ?? ?? ??",
            // 2: 0x140031e30, the ring core.
            "41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 38 89 D5 44 89 C0 48 8D 15 ?? ?? ?? ?? 4C 89 CF 48 89 4C 24 20 4C 89 4C 24 28 48 8B 1C C2 4C 89 CA",
            // 3: 0x1426784b0, the frame flip.
            "0F B6 05 ?? ?? ?? ?? 31 D2 48 8D 0D ?? ?? ?? ?? FF C0 F7 35 ?? ?? ?? ?? 88 15 ?? ?? ?? ?? 81 E2 FF 00 00 00 48 8B 04 D1 31 D2",
            // 4: 0x144f3fad0, the D 48-byte slab pop.
            "41 56 56 57 53 48 83 EC 28 48 89 CE 48 8B 0D ?? ?? ?? ?? 48 BB 00 00 00 00 FC FF FF FF 49 BE 00 00 FE FF 03 00 00 00 48 8B 41 18 0F 1F 44 00 00",
            // 5: 0x144e4b670, the flush helper.
            "48 8D 44 0A FF 48 83 E1 C0 0F 1F 80 00 00 00 00 66 0F AE 31 48 83 C1 40 48 39 C1 76 F3 C3",
            // 6: 0x144e333d0, the ring bottom wrapper (its call of the core at +0x14).
            "48 83 EC 28 4C 89 C0 41 89 D0 44 89 4C 24 20 31 D2 49 89 C1 E8 ?? ?? ?? ?? 90 48 83 C4 28 C3",
            // 7: 0x144e319c0, the ring top wrapper (its call at +0x16).
            "48 83 EC 28 89 D0 44 89 44 24 20 41 B9 01 00 00 00 B2 01 41 89 C0 E8 ?? ?? ?? ?? 90 48 83 C4 28 C3",
            // 8: 0x144f3f640, the D index table builder.
            "41 56 56 57 53 48 83 EC 28 48 8B 41 10 48 85 C0 78 0F 25 FF FF 3F 00 48 83 C4 28 5B 5F 5E 41 5E C3",
            // 9: 0x144e4b690, the list writer (appends dwords to `[r9+0x68]` from index `[r9+0x14]`).
            "41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 68 41 F6 80 A4 00 00 00 08 0F 84 ?? ?? ?? ?? 4C 89 CE 4D 89 C6 48 89 D3 E8",
            // 10: (round 17) 0x14204e710, the slab-region block pool's pop (its pool global at +0x15).
            "56 57 48 83 EC 28 48 89 CE 48 8D 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 48 8B 0D ?? ?? ?? ?? 48 83 79 20 00 74 35 48 8B 51 28 E8 ?? ?? ?? ?? 48 8B 0D ?? ?? ?? ?? 48 89 C7 31 D2 48 2B 41 10 48 F7 71 28",
            // 11: (round 17) 0x144f3f960, the E slab pop (the pools' table at its `lea r14` +0xf).
            "41 57 41 56 41 54 56 57 53 48 83 EC 28 89 CB 4C 8D 35 ?? ?? ?? ?? 48 89 D6 49 BF 00 00 00 00 FC FF FF FF 49 BC 00 00 FE FF 03 00 00 00",
            // 12: (round 19) 0x14374b700, block pool A's filler: its pool global at +0x39, +0x5a and +0x6a (the same
            // one), its pop call (the generic 0x1401377e0) at +0x65.
            "56 57 53 48 81 EC 30 01 00 00 80 79 28 01 0F 85 ?? ?? ?? ?? 48 83 79 30 00 48 89 CE 0F 84 ?? ?? ?? ?? 8B 4E 20 83 F9 FF 74 0F C1 E9 04 E8 ?? ?? ?? ?? C7 46 20 FF FF FF FF 48 8B 05 ?? ?? ?? ?? 48 83 78 20 00 0F 84 ?? ?? ?? ?? 48 8D 1D ?? ?? ?? ?? 48 89 D9 E8 ?? ?? ?? ?? 48 8B 0D ?? ?? ?? ?? 48 8B 51 28 E8 ?? ?? ?? ?? 48 8B 0D ?? ?? ?? ?? 48 89 C7",
            // 13: (round 19) 0x144f3f8c0, block pool B's filler (a memcpy: told), its pool global at +0x34.
            "56 57 53 48 83 EC 20 F6 81 2C 02 00 00 02 75 08 48 83 C4 20 5B 5F 5E C3 48 89 CB 8B 89 C0 00 00 00 85 C9 79 ?? 48 8D 35 ?? ?? ?? ?? 48 89 F1 E8 ?? ?? ?? ?? 48 8B 0D ?? ?? ?? ?? 48 8B 51 28 E8",
        ];
        let hits = find_all(&pats);
        let one = |k: usize| -> usize { if hits[k].len() == 1 { hits[k][0] } else { 0 } };
        let mut f = Found::default();
        for (k, h) in hits.iter().enumerate() {
            if h.len() != 1 {
                tracing::warn!(pattern = k, hits = h.len(), "ledger wide: a pattern is not unique (or missing): its part is left out");
            }
        }
        let g = one(0);
        if g != 0 {
            (f.d_base, f.d_size, f.e_base, f.e_size) = (rip(g, 3, 7), rip(g + 14, 3, 7), rip(g + 28, 3, 7), rip(g + 42, 3, 7));
        }
        let j = one(1);
        if j != 0 {
            (f.slab_size, f.slab_base) = (rip(j + 0x3a, 3, 7), rip(j + 0x41, 3, 7));
        }
        let c = one(2);
        if c != 0 {
            f.ring_core = c;
            (f.bases, f.cursors, f.copies) = (rip(c + 0x89, 3, 7), rip(c + 0xb0, 3, 7), rip(c + 0x9e, 3, 7));
        }
        let fl = one(3);
        if fl != 0 {
            (f.sizes, f.counts) = (rip(fl + 0x69, 5, 9), rip(fl + 0x12, 2, 6));
        }
        let s = one(4);
        if s != 0 {
            f.d_slab_pool = rip(s + 0xc, 3, 7);
        }
        f.clwb = one(5);
        let (bottom, top) = (one(6), one(7));
        // The wrappers' calls must still go to the core.
        for at in [bottom.wrapping_add(0x14), top.wrapping_add(0x16)] {
            if at > 0x20 && c != 0 && rip(at, 1, 5) == c {
                f.ring_calls.push(at);
            }
        }
        f.index_fn = one(8);
        f.list_fn = one(9);
        f.slot_fn = one(10);
        if f.slot_fn != 0 {
            f.slot_pool = rip(f.slot_fn + 0x15, 3, 7);
        }
        let ep = one(11);
        if ep != 0 {
            f.e_pools = rip(ep + 0xf, 3, 7);
        }
        // (Round 19) Block pool A's filler: the three loads name one global, and the call goes to the generic pop,
        // byte for byte (`cmp [rcx+0x20],0 .. mov rax,[rcx+0x30]; mov rdx,[rax]; mov [rcx+0x30],rdx; dec [rcx+0x20]`),
        // or it is left out (and `1` stays off).
        const GENERIC_POP: [u8; 34] = [
            0x48, 0x83, 0x79, 0x20, 0x00, 0x75, 0x01, 0xcc, 0x48, 0x39, 0x51, 0x28, 0x73, 0x04, 0xcc, 0x31, 0xc0, 0xc3, 0x48, 0x8b,
            0x41, 0x30, 0x48, 0x8b, 0x10, 0x48, 0x89, 0x51, 0x30, 0x48, 0xff, 0x49, 0x20, 0xc3,
        ];
        let fa = one(12);
        if fa != 0 {
            let (g1, g2, g3) = (rip(fa + 0x39, 3, 7), rip(fa + 0x5a, 3, 7), rip(fa + 0x6a, 3, 7));
            let target = rip(fa + 0x65, 1, 5);
            // SAFETY: the title's code, at a call's target found in it.
            let pop = (target > 0x1000).then(|| unsafe { (target as *const [u8; 34]).read() });
            if g1 == g2 && g2 == g3 && pop == Some(GENERIC_POP) {
                (f.slot_a_fn, f.slot_a_call, f.slot_a_pool) = (target, fa + 0x65, g1);
            } else {
                tracing::warn!(
                    same_global = g1 == g2 && g2 == g3,
                    generic_pop = pop == Some(GENERIC_POP),
                    "ledger wide: block pool A's filler (0x14374b700) not of the expected shape: left out"
                );
            }
        }
        let fb = one(13);
        if fb != 0 {
            f.slot_b_pool = rip(fb + 0x34, 3, 7);
        }
        // Every call of the wrappers, for the GPU's allocation sites; and the index builder's and the
        // list writer's one call each.
        let wrappers: Vec<usize> = [bottom, top].into_iter().filter(|&w| w != 0).collect();
        let mut targets = wrappers.clone();
        targets.extend([f.index_fn, f.list_fn].into_iter().filter(|&t| t != 0));
        // (Round 17) The slot pop's one call, which must be the filler's: `test rax, rax; jz` and, 9 bytes on,
        // `mov ecx, [rdi]; test ecx, ecx; js` (0x1437476db..), or it is left out (and `1` stays off).
        if f.slot_fn != 0 {
            let slot_calls: Vec<usize> = calls_to(&[f.slot_fn]).into_iter().map(|c| c.0).collect();
            if let [at] = slot_calls[..] {
                // SAFETY: the title's code, just after a call found in it.
                let after = unsafe { ((at + 5) as *const [u8; 5]).read() };
                // SAFETY: as above.
                let later = unsafe { ((at + 14) as *const [u8; 6]).read() };
                if after == [0x48, 0x85, 0xc0, 0x0f, 0x84] && later == [0x8b, 0x0f, 0x85, 0xc9, 0x0f, 0x88] {
                    f.slot_call = at;
                }
            }
            if f.slot_call == 0 {
                tracing::warn!(calls = slot_calls.len(), "ledger wide: the slab block pool's pop has not one call of the expected shape: left out");
            }
        }
        let calls = calls_to(&targets);
        let index_calls: Vec<usize> = calls.iter().filter(|c| f.index_fn != 0 && c.1 == f.index_fn).map(|c| c.0).collect();
        if index_calls.len() == 1 {
            f.index_call = index_calls[0];
        }
        let list_calls: Vec<usize> = calls.iter().filter(|c| f.list_fn != 0 && c.1 == f.list_fn).map(|c| c.0).collect();
        if list_calls.len() == 1 {
            f.list_call = list_calls[0];
        }
        let index_calls: Vec<usize> = index_calls.into_iter().chain(list_calls).collect();
        for &(at, t) in &calls {
            if t == f.index_fn || t == f.list_fn || at < 12 {
                continue;
            }
            // SAFETY: the title's code, 12 bytes before a call found in it.
            let before = unsafe { (at as *const [u8; 12]).sub(1).read() };
            if GPU_SITES.contains(&before) {
                f.gpu_sites.push(at + 5);
            }
        }
        let image = crate::loadmeter::title_range().0;
        tracing::info!(
            d_base = format_args!("+{:#x}", f.d_base.saturating_sub(image)),
            e_base = format_args!("+{:#x}", f.e_base.saturating_sub(image)),
            slab_base = format_args!("+{:#x}", f.slab_base.saturating_sub(image)),
            cursors = format_args!("+{:#x}", f.cursors.saturating_sub(image)),
            sizes = format_args!("+{:#x}", f.sizes.saturating_sub(image)),
            d_slab_pool = format_args!("+{:#x}", f.d_slab_pool.saturating_sub(image)),
            clwb = format_args!("+{:#x}", f.clwb.saturating_sub(image)),
            ring_core = format_args!("+{:#x}", f.ring_core.saturating_sub(image)),
            ring_calls = f.ring_calls.len(),
            index_call = format_args!("+{:#x}", f.index_call.saturating_sub(image)),
            list_call = format_args!("+{:#x}", f.list_call.saturating_sub(image)),
            copies = format_args!("+{:#x}", f.copies.saturating_sub(image)),
            counts = format_args!("+{:#x}", f.counts.saturating_sub(image)),
            wrapper_calls = calls.len() - index_calls.len(),
            gpu_sites = f.gpu_sites.len(),
            slot_call = format_args!("+{:#x}", f.slot_call.saturating_sub(image)),
            slot_pool = format_args!("+{:#x}", f.slot_pool.saturating_sub(image)),
            e_pools = format_args!("+{:#x}", f.e_pools.saturating_sub(image)),
            slot_a_call = format_args!("+{:#x}", f.slot_a_call.saturating_sub(image)),
            slot_a_pool = format_args!("+{:#x}", f.slot_a_pool.saturating_sub(image)),
            slot_b_pool = format_args!("+{:#x}", f.slot_b_pool.saturating_sub(image)),
            "ledger wide: found by their bytes (6 GPU-output sites, 2 wrapper calls, 1 index call, 1 list call expected; \
             round 17: the slab block pool's one call +0x37476d6, its pool +0x8f05d20, the E slab pools' table +0x8f23600; \
             round 19: block pool A's pop call +0x374b765, its pool +0x8fca1f8, block pool B +0x8fc3100)"
        );
        let _ = FOUND.set(f);
    }
    FOUND.get()
}

#[inline]
fn read_u64(at: usize) -> usize {
    if at == 0 {
        return 0;
    }
    // SAFETY: a global of the title's image, found by its code's operands; read once.
    unsafe { (at as *const u64).read_volatile() as usize }
}

#[inline]
fn read_u32(at: usize) -> usize {
    if at == 0 {
        return 0;
    }
    // SAFETY: as `read_u64`.
    unsafe { (at as *const u32).read_volatile() as usize }
}

/// At each drain until it is done: the ranges, once the game has set up D and
/// E and their layout. Whether they are registered.
pub(super) fn register() -> bool {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Relaxed) {
        return true;
    }
    let Some(f) = FOUND.get() else {
        return false;
    };
    let (d, e) = ((read_u64(f.d_base), read_u64(f.d_size)), (read_u64(f.e_base), read_u64(f.e_size)));
    if d.0 == 0 || d.1 == 0 || e.0 == 0 || e.1 == 0 {
        return false;
    }
    // The layout (0x140cc8170) sets the slab and fixed slots; wait for it when they were found.
    let slab = (read_u64(f.slab_base), read_u64(f.slab_size));
    if f.slab_base != 0 && slab.0 == 0 {
        return false;
    }
    // (`1`) The same function sets the entries' copies: wait for entry 5's last one.
    if asked() == ON && f.copies != 0 && f.counts != 0 {
        let last = read_u32(f.counts + 4 * 5).clamp(1, 3) - 1;
        if read_u64(f.copies + 0x18 * 5 + 8 * last) == 0 {
            return false;
        }
    }
    let (d_end, e_end) = (d.0 + d.1, e.0 + e.1);
    let inside = |r: (usize, usize), lo: usize, hi: usize| r.0 != 0 && r.1 != 0 && lo <= r.0 && r.0.saturating_add(r.1) <= hi;
    // Beside the slab slots in the layout's block: the fixed region (-0x10, -0x8), the D slab (-0x98, -0x90).
    let at = |k: usize| f.slab_base.checked_sub(k).filter(|_| f.slab_base != 0).unwrap_or(0);
    let fixed = (read_u64(at(0x10)), read_u64(at(0x8)));
    let d_slab = (read_u64(at(0x98)), read_u32(at(0x90)));
    let slab = if inside(slab, e.0, e_end) { Some(slab) } else { None };
    let fixed = if inside(fixed, d.0, d_end) { Some(fixed) } else { None };
    let d_slab = if inside(d_slab, d.0, d_end) && fixed.is_none_or(|x| d_slab.0 + d_slab.1 <= x.0 || x.0 + x.1 <= d_slab.0) {
        Some(d_slab)
    } else {
        None
    };
    // D less the fixed region (a hole), the D slab its own region; E less the slab region, which is.
    let mut ranges: Vec<(usize, usize, usize)> = Vec::new();
    let mut cut = |lo: usize, hi: usize, region: usize, pieces: &[(usize, usize, Option<usize>)]| {
        let mut at = lo;
        let mut pieces: Vec<(usize, usize, Option<usize>)> = pieces.to_vec();
        pieces.sort_unstable();
        for (a, b, r) in pieces {
            if at < a {
                ranges.push((at, a, region));
            }
            if let Some(r) = r {
                ranges.push((a, b, r));
            }
            at = at.max(b);
        }
        if at < hi {
            ranges.push((at, hi, region));
        }
    };
    let mut d_pieces = Vec::new();
    if let Some(x) = fixed {
        d_pieces.push((x.0, x.0 + x.1, None));
    }
    if let Some(x) = d_slab {
        d_pieces.push((x.0, x.0 + x.1, Some(R_SLABS)));
    }
    cut(d.0, d_end, R_D, &d_pieces);
    let e_pieces: Vec<(usize, usize, Option<usize>)> = slab.iter().map(|x| (x.0, x.0 + x.1, Some(R_SLABS))).collect();
    cut(e.0, e_end, R_E, &e_pieces);
    ranges.retain(|r| r.0 < r.1);
    ranges.truncate(MOST);
    for (i, &(a, b, r)) in ranges.iter().enumerate() {
        RANGES[i][0].store(a, Relaxed);
        RANGES[i][1].store(b, Relaxed);
        RANGES[i][2].store(r, Relaxed);
    }
    let blocks = (e_end - d.0).div_ceil(BLOCK);
    let verify = asked() == VERIFY;
    if verify {
        *CHECK.lock().unwrap_or_else(|e| e.into_inner()) = Some(Check {
            lo: d.0,
            hi: e_end,
            told: vec![0; (e_end - d.0).div_ceil(PART)],
            prev: vec![0; blocks],
            fault: vec![(0, 0); blocks],
            faulted: vec![false; blocks],
            n: Default::default(),
            writers: HashMap::new(),
            recent: VecDeque::new(),
            held: Vec::new(),
            last: 0,
            entries: Default::default(),
        });
    }
    // A bit per 4 KiB part of D and E, for the parts a full ring cannot take.
    spill_over(d.0, e_end);
    RANGES_N.store(ranges.len(), Release);
    if verify {
        MODE_WIDE.store(VERIFY, SeqCst);
    } else {
        exempt_over(f, d, e, fixed, slab, d_slab);
    }
    DONE.store(true, Relaxed);
    super::bounds_changed();
    let list: Vec<String> = ranges.iter().map(|&(a, b, r)| format!("{a:#x}..{b:#x} {}", REGIONS[r])).collect();
    // The graphics buffer the layer knows: does a copy's span cover D and E?
    let covering = crate::shadow::spans().into_iter().find(|&(s, l, _)| s as usize <= d.0 && e_end <= (s + l) as usize);
    tracing::info!(
        d = format_args!("{:#x}+{:#x}", d.0, d.1),
        e = format_args!("{:#x}+{:#x}", e.0, e.1),
        contiguous = d_end == e.0,
        pool_end_is_d = super::count() > 0 && super::range(0).1 == d.0,
        fixed_region_hole = format_args!("{:x?}", fixed),
        slab = format_args!("{:x?}", slab),
        d_slab = format_args!("{:x?}", d_slab),
        graphics_buffer = format_args!("{:x?}", covering.map(|c| (c.0, c.1))),
        "ledger wide: tracked ranges [{}]",
        list.join(", ")
    );
    entries_line(f, d, e);
    true
}

/// (Round 28A) Every ring entry's copies as the layout's table has them, and where each lies (D, E, the title's
/// cached GPU memory, elsewhere): entry 0's one copy is an allocation of its own (0x140f83c30, round 7).
fn entries_line(f: &Found, d: (usize, usize), e: (usize, usize)) {
    if f.counts == 0 || f.sizes == 0 || f.copies == 0 {
        return;
    }
    let mut v: Vec<String> = Vec::new();
    for k in 0..6 {
        let (copies, size) = (read_u32(f.counts + 4 * k), read_u32(f.sizes + 4 * k));
        for c in 0..copies.min(3) {
            let at = read_u64(f.copies + 0x18 * k + 8 * c);
            let inside = |r: (usize, usize)| r.0 <= at && at + size <= r.0 + r.1;
            let place = if inside(d) {
                "D"
            } else if inside(e) {
                "E"
            } else if gpu_cached_contains(at) {
                "the title's cached GPU memory"
            } else {
                "elsewhere"
            };
            v.push(format!("entry {k} copy {c} {at:#x}+{size:#x} ({place})"));
            if k == 0 && c == 0 {
                super::told::entry0_copy(at, size);
            }
        }
    }
    tracing::info!("ledger wide: the ring's entries and their copies (round 28A): [{}]", v.join(", "));
}

/// (`1`) The exempt ranges: D and E less the fixed region and every copy of
/// entries 0, 4 and 5, each hole widened out to 64 KiB lines (what it takes
/// in stays on the old path, which is today's way), the rest cut in to them.
/// None if entry 4's copies cannot be read: the GPU's allocations would be in
/// exempt memory.
fn exempt_over(
    f: &Found, d: (usize, usize), e: (usize, usize), fixed: Option<(usize, usize)>, slab: Option<(usize, usize)>, d_slab: Option<(usize, usize)>,
) {
    let mut holes: Vec<(usize, usize, &'static str)> = Vec::new();
    if let Some(x) = fixed {
        holes.push((x.0, x.0 + x.1, "D fixed region"));
    }
    // (Round 19, `VICTORY_LEDGER_WIDE_SLABS=hole`) The slab regions on the old path too. (Round 20) Or by
    // `VICTORY_LEDGER_WIDE_PRODUCERS`: `slabs` (both), `index` (the D 48-byte slab the index builder writes).
    let dropped = producers_dropped();
    // (Round 20) Said at registration, not at the first take.
    let _ = send_mode();
    if slabs_hole() || dropped & P_SLABS != 0 {
        for (x, what) in [(slab, "E slab region"), (d_slab, "D 48-byte slab")] {
            if let Some(x) = x {
                holes.push((x.0, x.0 + x.1, what));
            }
        }
    } else if dropped & P_INDEX != 0
        && let Some(x) = d_slab
    {
        holes.push((x.0, x.0 + x.1, "D 48-byte slab"));
    }
    // (Round 20) The ring's own entries 1-3, as the layout's copy table has them: logged always (the bisect's
    // ranges), holes with `VICTORY_LEDGER_WIDE_PRODUCERS=ring`.
    if f.counts != 0 && f.sizes != 0 && f.copies != 0 {
        let mut ring: Vec<String> = Vec::new();
        let mut kept = ENTRIES.lock().unwrap_or_else(|e| e.into_inner());
        kept.clear();
        for k in 0..6usize {
            let (copies, size) = (read_u32(f.counts + 4 * k).min(3), read_u32(f.sizes + 4 * k));
            for c in 0..copies {
                let at = read_u64(f.copies + 0x18 * k + 8 * c);
                if at == 0 || size == 0 {
                    continue;
                }
                kept.push((at, at + size, k as u8, c as u8));
                let d_or_e = if d.0 <= at && at + size <= d.0 + d.1 {
                    "D"
                } else if e.0 <= at && at + size <= e.0 + e.1 {
                    "E"
                } else {
                    "apart"
                };
                ring.push(format!("entry {k} copy {c} {at:#x}..{:#x} ({d_or_e}, +{:#x} from D)", at + size, at.wrapping_sub(d.0)));
                if (1..=3).contains(&k) && dropped & P_RING != 0 && d_or_e != "apart" {
                    holes.push((at, at + size, "a ring entry 1-3 copy (PRODUCERS=ring)"));
                }
            }
        }
        drop(kept);
        tracing::info!(
            d = format_args!("{:#x}..{:#x}", d.0, d.0 + d.1),
            e = format_args!("{:#x}..{:#x}", e.0, e.0 + e.1),
            "ledger wide: the ring's entries as the layout's copy table has them (round 20): [{}]",
            ring.join(", ")
        );
    }
    // Each of the three entries has its copies found, or nothing is exempt. Entries 4 and 5 are carved
    // from D (the layout's loop over entries 1-5); entry 0's one copy is an allocation of its own
    // (0x140f83c30, stored before that loop: round 7's run had it outside D and E), a hole only if it
    // lies in them.
    let mut found = [false; 3];
    let mut seen: Vec<String> = Vec::new();
    let slots = f.counts != 0 && f.sizes != 0 && f.copies != 0;
    for (n, (k, what)) in [(0usize, "entry 0"), (4, "entry 4"), (5, "entry 5")].into_iter().enumerate() {
        if !slots {
            break;
        }
        let (copies, size) = (read_u32(f.counts + 4 * k).min(3), read_u32(f.sizes + 4 * k));
        for c in 0..copies {
            let at = read_u64(f.copies + 0x18 * k + 8 * c);
            let inside = |r: (usize, usize)| r.0 <= at && at + size <= r.0 + r.1;
            let meets = |r: (usize, usize)| at < r.0 + r.1 && r.0 < at + size;
            seen.push(format!("{what} copy {c} {at:#x}+{size:#x}"));
            if at == 0 || size == 0 {
                continue;
            }
            if inside(d) || inside(e) {
                holes.push((at, at + size, what));
                found[n] = true;
            } else if k == 0 && !meets(d) && !meets(e) {
                // Apart from D and E: nothing of it is exempt, no hole is needed.
                found[n] = true;
            }
        }
    }
    let entry4 = found == [true; 3];
    if !entry4 {
        tracing::warn!(copies = %seen.join(", "), found = ?found, "ledger wide: the copies of entries 0, 4 and 5 as read");
    }
    let line = |x: usize| x / BLOCK * BLOCK;
    let mut cut: Vec<(usize, usize)> = holes.iter().map(|&(a, b, _)| (line(a), b.next_multiple_of(BLOCK))).collect();
    cut.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (lo, hi) in [(d.0, d.0 + d.1), (e.0, e.0 + e.1)] {
        let (mut at, hi) = (lo.next_multiple_of(BLOCK), line(hi));
        for &(a, b) in &cut {
            if b <= at || a >= hi {
                continue;
            }
            if at < a {
                out.push((at, a));
            }
            at = at.max(b);
        }
        if at < hi {
            out.push((at, hi));
        }
    }
    // Joined where they touch (D's end is E's start).
    let mut joined: Vec<(usize, usize)> = Vec::new();
    for r in out.into_iter().filter(|r| r.0 < r.1) {
        match joined.last_mut() {
            Some(last) if last.1 == r.0 => last.1 = r.1,
            _ => joined.push(r),
        }
    }
    // (Round 20, `VICTORY_LEDGER_WIDE_ONLY`) Only these ranges stay exempt: the rest of D and E is a hole.
    let joined = match only_ranges(d.0, (e.0 + e.1).max(d.0 + d.1)) {
        None => joined,
        Some(only) => {
            let mut kept: Vec<(usize, usize)> = Vec::new();
            for &(a, b) in &joined {
                for &(x, y) in &only {
                    let (p, q) = (a.max(x), b.min(y));
                    if p < q {
                        kept.push((p, q));
                    }
                }
            }
            kept.sort_unstable();
            let mut out: Vec<(usize, usize)> = Vec::new();
            for r in kept {
                match out.last_mut() {
                    Some(last) if r.0 <= last.1 => last.1 = last.1.max(r.1),
                    _ => out.push(r),
                }
            }
            let shown: Vec<String> = only.iter().map(|&(a, b)| format!("{a:#x}..{b:#x} (+{:#x}..+{:#x} from D)", a - d.0, b - d.0)).collect();
            let left: Vec<String> = out.iter().map(|&(a, b)| format!("{a:#x}..{b:#x}")).collect();
            if out.is_empty() {
                tracing::warn!(
                    only = %shown.join(", "),
                    "ledger wide: VICTORY_LEDGER_WIDE_ONLY (round 20) leaves nothing of D and E exempt: all of D and E on the old path"
                );
            }
            tracing::info!(
                only = %shown.join(", "),
                "ledger wide: only these ranges are exempt (VICTORY_LEDGER_WIDE_ONLY, round 20): on; exempt now [{}], the rest of D and E \
                 a hole on the old path",
                left.join(", ")
            );
            out
        }
    };
    let list: Vec<String> = holes.iter().map(|&(a, b, w)| format!("{w} {a:#x}..{b:#x}")).collect();
    if !entry4 || joined.len() > MOST_W {
        tracing::warn!(
            holes = %list.join(", "),
            pieces = joined.len(),
            "ledger wide: the copies of entries 0, 4 and 5 not all found (or too many pieces): D and E stay on the old path \
             (VICTORY_LEDGER_WIDE=1)"
        );
        return;
    }
    for (i, &(a, b)) in joined.iter().enumerate() {
        EXEMPT_W[i][0].store(a, Relaxed);
        EXEMPT_W[i][1].store(b, Relaxed);
    }
    EXEMPT_W_N.store(joined.len(), Release);
    // (Round 13) The blocks' numbers over all of it.
    if let (Some(first), Some(last)) = (joined.first(), joined.last()) {
        super::blocks_over(super::B_WIDE, first.0, last.1);
    }
    let exempt: Vec<String> = joined.iter().map(|&(a, b)| format!("{a:#x}..{b:#x}")).collect();
    tracing::info!(
        holes = %list.join(", "),
        copies = %seen.join(", "),
        bytes = format_args!("{:#x}", joined.iter().map(|r| r.1 - r.0).sum::<usize>()),
        "ledger wide: exempt memory while VICTORY_LEDGER_WIDE=1 is on [{}]",
        exempt.join(", ")
    );
}

// ---- The spill bitmap over D and E: a bit per 4 KiB part, for parts told
// when the thread's ring is full. The drain takes them as blocks given.

static SPILL_W: OnceLock<(Box<[AtomicU64]>, usize, usize)> = OnceLock::new();

fn spill_over(a: usize, b: usize) {
    let words = (b - a).div_ceil(PART).div_ceil(64);
    let _ = SPILL_W.set(((0..words).map(|_| AtomicU64::new(0)).collect(), a, b));
}

/// `[a, b)` into the bitmap; false if it is not in D and E.
pub(super) fn spill(a: usize, b: usize) -> bool {
    match SPILL_W.get() {
        Some((bits, base, end)) if *base <= a && b <= *end && a < b => {
            // (Round 13, review 14) Release: an after-the-write tell's bytes are seen by the drain's AcqRel swap.
            for part in (a - base) / PART..=(b - 1 - base) / PART {
                bits[part / 64].fetch_or(1 << (part % 64), Release);
            }
            true
        }
        _ => false,
    }
}

/// The bitmap's parts, cleared, into `runs`.
pub(super) fn take_spill(runs: &mut Vec<(usize, usize)>) {
    let Some((bits, base, _)) = SPILL_W.get() else {
        return;
    };
    for (w, word) in bits.iter().enumerate() {
        if word.load(Relaxed) == 0 {
            continue;
        }
        let mut v = word.swap(0, AcqRel);
        while v != 0 {
            let part = w * 64 + v.trailing_zeros() as usize;
            v &= v - 1;
            runs.push((base + part * PART, base + (part + 1) * PART));
        }
    }
}

// ---- Producers.

/// Allocation bytes left untold because their site is the GPU's, by entry,
/// since the drain before.
static SKIPPED: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// (Round 28A) Bytes the ring gave out by entry since the last line: all, in the title's cached GPU memory.
static RING_BYTES: [[AtomicU64; 2]; 6] = [const { [const { AtomicU64::new(0) }; 2] }; 6];

/// (Round 28A, every 5 s with `VICTORY_TOLD_CACHED`) The ring's bytes by entry.
fn ring_bytes_line(frames: f64) {
    let v: Vec<String> = (0..6)
        .map(|k| {
            let (all, cached) = (RING_BYTES[k][0].swap(0, Relaxed), RING_BYTES[k][1].swap(0, Relaxed));
            format!("entry {k} {:.1} KiB ({:.1} in cached GPU memory)", all as f64 / 1024.0 / frames, cached as f64 / 1024.0 / frames)
        })
        .collect();
    tracing::info!("ledger wide: the ring's allocations a frame by entry (round 28A, told at allocation by the ring stub): {}", v.join(", "));
}

/// (The ring stub) The ring core gave `[at, at + size)` of entry `entry`, for
/// the allocation site returning to `site`.
pub(super) fn ring(at: usize, size: usize, site: usize, entry: u32) {
    alloc_note(at, size, site, entry);
    // (Round 28A) Bytes the ring gave out by entry, and of them in the title's cached GPU memory.
    if let Some(n) = RING_BYTES.get(entry as usize) {
        n[0].fetch_add(size as u64, Relaxed);
        if gpu_cached_contains(at) {
            n[1].fetch_add(size as u64, Relaxed);
        }
    }
    // (U2, `VICTORY_DE_AFTER=1`) An allocation of E (entries 1-3, all of it told memory) is not told: its bytes are
    // told after they are in, by the title's write-back (the CLWB helper) or its copies.
    // (U2, uploads-3) But for the kept sites (`VICTORY_DE_AFTER_KEEP`): partly never written back, they keep the hold.
    if super::deafter::on() && (1..=3).contains(&entry) && region_of(at) == Some(R_E) && exempt_bytes(at, at + size) == size {
        if !super::deafter::kept(site) {
            super::deafter::left_out(size);
            return;
        }
        super::deafter::kept_told(size);
    }
    if FOUND.get().is_some_and(|f| f.gpu_sites.contains(&site)) {
        if let Some(n) = SKIPPED.get(entry as usize) {
            n.fetch_add(size as u64, Relaxed);
        }
        // (`1`) Entry 4 is a hole: none of the GPU's blocks lies in exempt memory.
        if EXEMPT_W_N.load(Relaxed) != 0 && exempt_bytes(at, at + size) != 0 {
            nw(NW_GPU_IN_EXEMPT).fetch_add(1, Relaxed);
        }
        return;
    }
    told_src(at, size, ALLOC, SRC_RING);
}

/// (Round 16, `VICTORY_LEDGER_ALLOC_SITES=1`) The ring allocations of D and E by start: (end, the allocation site's
/// return address, the entry, the frame). Off by default (a lock per allocation on the title's threads). Capped: at
/// 1M entries it starts again.
static ALLOCS: Mutex<std::collections::BTreeMap<usize, (usize, usize, u32, u64)>> = Mutex::new(std::collections::BTreeMap::new());

fn alloc_sites() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_LEDGER_ALLOC_SITES").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::info!("ledger: D and E's ring allocations kept by address (VICTORY_LEDGER_ALLOC_SITES=1, round 16): the net's finds name their allocation site");
        }
        on
    })
}

fn alloc_note(at: usize, size: usize, site: usize, entry: u32) {
    if size == 0 || !alloc_sites() {
        return;
    }
    let mut m = ALLOCS.lock().unwrap_or_else(|e| e.into_inner());
    if m.len() >= 1 << 20 {
        m.clear();
    }
    let end = at + size;
    // Newer allocations over the same bytes replace the older ones.
    let stale: Vec<usize> = m.range(..end).rev().take_while(|(_, v)| v.0 > at).map(|(&k, _)| k).filter(|&k| k >= at).collect();
    for k in stale {
        m.remove(&k);
    }
    m.insert(at, (end, site, entry, crate::frame::current()));
}

/// (U2, `VICTORY_DE_AFTER=verify`) The allocation site's return address of the newest ring allocation kept holding
/// `p` (0: none, or `VICTORY_LEDGER_ALLOC_SITES=1` not set).
pub(super) fn alloc_site_raw(p: usize) -> usize {
    if !alloc_sites() {
        return 0;
    }
    let m = ALLOCS.lock().unwrap_or_else(|e| e.into_inner());
    m.range(..=p).next_back().filter(|(_, v)| v.0 > p).map_or(0, |(_, v)| v.1)
}

/// (U2) A raw return address as the title's static address ("title 0x14..."), or as it is.
pub(super) fn site_name(site: usize) -> String {
    let base = crate::loadmeter::title_range().0;
    if site == 0 {
        "unknown".into()
    } else if base != 0 && site >= base {
        format!("title {:#x}", site - base + 0x1_4000_0000)
    } else {
        format!("{site:#x}")
    }
}

/// (Round 16) The newest ring allocation holding `p`, named: "allocated by site 0x... (entry N, M frames ago, at+len)".
pub(super) fn alloc_site(p: usize) -> Option<String> {
    if !alloc_sites() {
        return None;
    }
    let m = ALLOCS.lock().unwrap_or_else(|e| e.into_inner());
    // (Round 17) Said when it is in none kept: round 16's samples printed nothing, which read as "off".
    let Some((&at, &(end, site, entry, frame))) = m.range(..=p).next_back().filter(|(_, v)| v.0 > p) else {
        return Some(format!("in no ring allocation kept ({} kept)", m.len()));
    };
    let base = crate::loadmeter::title_range().0;
    let site = if base != 0 && site >= base { format!("title {:#x}", site - base + 0x1_4000_0000) } else { format!("{site:#x}") };
    Some(format!(
        "allocated by {site} (entry {entry}, {} frames ago, {at:#x}+{:#x})",
        crate::frame::current().saturating_sub(frame),
        end - at
    ))
}

/// (The index stub) 0x144f3f640 returned `index`: its 48-byte table, in the D
/// slab, `[[pool]+0x10] + (index & 0x3fffff)·0x30`, is written.
pub(super) fn index(index: u32) {
    let Some(f) = FOUND.get() else {
        return;
    };
    let pool = read_u64(f.d_slab_pool);
    if pool == 0 {
        return;
    }
    let base = read_u64(pool + 0x10);
    if base != 0 {
        told_src(base + (index as usize & 0x3f_ffff) * 0x30, 0x30, AFTER, SRC_INDEX);
    }
}

/// (The list stub) 0x144e4b690 returned: it appended the dwords from index
/// `old` to `[obj+0x14]` of the array at `[obj+0x68]` (`obj` 0: its flag was
/// not set, and it wrote nothing).
pub(super) fn list(obj: usize, old: u32) {
    if obj == 0 {
        return;
    }
    let (new, array) = (read_u32(obj + 0x14), read_u64(obj + 0x68));
    if array != 0 && new > old as usize {
        told_src(array + 4 * old as usize, 4 * (new - old as usize), AFTER, SRC_LIST);
    }
}

/// (Round 17, the slot stub) The slab block pool's pop 0x14204e710 returned `at` to 0x143747670, which fills it
/// at once with 0x12c bytes (three 0x64-byte records) of inline stores, after the call: told at allocation, so
/// held as the ring's are (the stores follow within the same function, before the index reaches anything).
/// The length is the pool's element (`[[0x148f05d20]+0x28]`) when it is sane, else the 0x12c the filler writes.
pub(super) fn slot(at: usize) {
    if at == 0 {
        return;
    }
    let pool = FOUND.get().map_or(0, |f| read_u64(f.slot_pool));
    let elem = if pool != 0 { read_u64(pool + 0x28) } else { 0 };
    let len = if (SLOT_FILL..=0x1000).contains(&elem) { elem } else { SLOT_FILL };
    nw(NW_SLOTS).fetch_add(1, Relaxed);
    told_src(at, len, ALLOC, SRC_SLOT);
}

/// What 0x143747670 writes into a slot (its last store is the dword at +0x128).
const SLOT_FILL: usize = 0x12c;

/// (Round 19, the slot A stub) The generic pop 0x1401377e0 returned `at` to block pool A's filler 0x14374b700, which
/// stores 16 records of 16 bytes into it at once (inline `vmovups`, no wait between): told at the pop, held as the
/// ring's are. The length is the pool's element (`[[0x148fca1f8]+0x28]`) when it is sane, else the 0x100 the filler
/// writes. `VICTORY_LEDGER_WIDE_SLOT_A=0` (a test of the check only, never for play) leaves the tell out.
pub(super) fn slot_a(at: usize) {
    if at == 0 {
        return;
    }
    nw(NW_SLOTS_A).fetch_add(1, Relaxed);
    if !slot_a_telling() {
        return;
    }
    let pool = FOUND.get().map_or(0, |f| read_u64(f.slot_a_pool));
    let elem = if pool != 0 { read_u64(pool + 0x28) } else { 0 };
    let len = if (SLOT_A_FILL..=0x1000).contains(&elem) { elem } else { SLOT_A_FILL };
    told_src(at, len, ALLOC, SRC_SLOT_A);
}

/// What 0x14374b700 writes into a slot (16 `vmovups` of 16 bytes, the last at +0xf0).
const SLOT_A_FILL: usize = 0x100;

/// (Round 19) `VICTORY_LEDGER_WIDE_SLOT_A`: unset or anything but `0`, block pool A's pop is told (and `1` needs its
/// hook in, fail closed). `0`: hooked and counted but not told, and `1` is let on without it: round 18c's told path,
/// so that `VICTORY_TOLD_CHECK` can be shown to see its untold slots (stale, in "slabs", block pool A). Never for play.
pub(super) fn slot_a_telling() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let tell = std::env::var("VICTORY_LEDGER_WIDE_SLOT_A").map_or(true, |v| v.trim() != "0");
        if !tell {
            tracing::warn!(
                "ledger wide: block pool A's slots NOT told (VICTORY_LEDGER_WIDE_SLOT_A=0, round 19): round 18c's told path, \
                 for the check's proof only; the open world draws stray quads this way"
            );
        }
        tell
    })
}

/// (Round 19) `VICTORY_LEDGER_WIDE_SLABS=hole`: the slab region (E's and D's 48-byte slab) a hole of exempt memory,
/// on the old path as D's fixed region is, whatever is hooked (the fail-safe, and the bisect of the slabs). Unset or
/// anything else: exempt as before.
fn slabs_hole() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let hole = std::env::var("VICTORY_LEDGER_WIDE_SLABS").is_ok_and(|v| v.trim() == "hole");
        if hole {
            tracing::info!("ledger wide: the slab regions are holes on the old path (VICTORY_LEDGER_WIDE_SLABS=hole, round 19): on");
        }
        hole
    })
}

// ---- (Round 20) The bisect switches, the send mode, the ring's entries, the GPU writers' census.

/// (Round 20) `VICTORY_LEDGER_WIDE_ONLY=<lo>-<hi>[,<lo>-<hi>...]` (hex, `0x` optional): only these ranges of D and E
/// stay exempt, everything else in D and E is a hole on the old path (as the fixed region). A pair both below
/// D..E's length is offsets from D's start; otherwise absolute addresses. Each is widened out to 64 KiB lines and cut
/// to D..E. Unset: `None` (as before). Set but unreadable: `Some(empty)`, nothing exempt (fail closed), warned.
fn only_ranges(d0: usize, end: usize) -> Option<Vec<(usize, usize)>> {
    let v = std::env::var("VICTORY_LEDGER_WIDE_ONLY").ok()?;
    let hex = |s: &str| {
        let s = s.trim();
        usize::from_str_radix(s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s), 16).ok()
    };
    let mut out: Vec<(usize, usize)> = Vec::new();
    for item in v.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let parsed = item.split_once('-').and_then(|(a, b)| Some((hex(a)?, hex(b)?))).filter(|(a, b)| a < b);
        let Some((a, b)) = parsed else {
            tracing::warn!(item, value = %v, "ledger wide: VICTORY_LEDGER_WIDE_ONLY (round 20): an item is not <lo>-<hi> in hex: nothing of D and E exempt");
            return Some(Vec::new());
        };
        let (a, b) = if b <= end - d0 { (d0 + a, d0 + b) } else { (a, b) };
        let (a, b) = ((a / BLOCK * BLOCK).max(d0), b.next_multiple_of(BLOCK).min(end));
        if a < b {
            out.push((a, b));
        }
    }
    out.sort_unstable();
    Some(out)
}

/// (Round 20) `VICTORY_LEDGER_WIDE_PRODUCERS=<list>`: producers whose memory goes back to the old path, where their
/// memory is a range of its own: `ring` (every copy of the ring's entries 1-3, its allocations' memory), `slabs` (E's
/// slab region and D's 48-byte slab: the slab pops and slot fills, the E pools' copy-on-write, the index builder),
/// `index` (D's 48-byte slab alone). `flush`, `memcpy`, `memmove`, `memset` and `list` write into the ring's
/// entries and elsewhere, not a range of their own: not expressible as holes (left on, said so); cut those with
/// `VICTORY_LEDGER_WIDE_ONLY` and the entries' ranges the line "the ring's entries" gives.
const P_RING: u32 = 1;
const P_SLABS: u32 = 2;
const P_INDEX: u32 = 4;

fn producers_dropped() -> u32 {
    static P: OnceLock<u32> = OnceLock::new();
    *P.get_or_init(|| {
        let Ok(v) = std::env::var("VICTORY_LEDGER_WIDE_PRODUCERS") else {
            return 0;
        };
        let (mut bits, mut not, mut unknown) = (0u32, Vec::new(), Vec::new());
        for item in v.split([',', '+', ' ']).map(str::trim).filter(|s| !s.is_empty()) {
            match item {
                "ring" => bits |= P_RING,
                "slabs" | "slab" | "slot" | "slot_a" | "slots" => bits |= P_SLABS,
                "index" => bits |= P_INDEX,
                "flush" | "memcpy" | "memmove" | "memset" | "copy" | "list" => not.push(item.to_string()),
                _ => unknown.push(item.to_string()),
            }
        }
        tracing::info!(
            value = %v,
            ring = bits & P_RING != 0,
            slabs = bits & P_SLABS != 0,
            index = bits & P_INDEX != 0,
            not_expressible = %not.join(","),
            unknown = %unknown.join(","),
            "ledger wide: producers dropped to the old path, their memory a hole (VICTORY_LEDGER_WIDE_PRODUCERS, round 20): on \
             (not expressible as a hole, left as they are: flush, memcpy/memmove/memset, list: use VICTORY_LEDGER_WIDE_ONLY)"
        );
        bits
    })
}

/// (Round 20) `VICTORY_LEDGER_WIDE_SEND`: how a copy's told runs of exempt D and E go in and up.
/// - unset or `compare`: as before, compared with the CPU side, only the 64-byte lines that differ go up
///   ("compare-before-send").
/// - `whole`: every told byte goes in and up, compared or not (the old path's way with what it found written): a test
///   of compare-before-send (H1, H3).
/// - `block`: as `whole`, each told run first widened to its 64 KiB blocks (cut to the refreshed range and exempt
///   memory): a test of mis-ranged tells.
pub(crate) const SEND_COMPARE: u8 = 0;
pub(crate) const SEND_WHOLE: u8 = 1;
pub(crate) const SEND_BLOCK: u8 = 2;

pub(crate) fn send_mode() -> u8 {
    static M: OnceLock<u8> = OnceLock::new();
    *M.get_or_init(|| {
        let v = std::env::var("VICTORY_LEDGER_WIDE_SEND").ok();
        let m = match v.as_deref().map(str::trim) {
            Some("whole") => SEND_WHOLE,
            Some("block") => SEND_BLOCK,
            None | Some("" | "compare") => SEND_COMPARE,
            Some(other) => {
                tracing::warn!(value = other, "ledger wide: VICTORY_LEDGER_WIDE_SEND (round 20) is compare, whole or block: compare");
                SEND_COMPARE
            }
        };
        if m != SEND_COMPARE {
            tracing::info!(
                mode = if m == SEND_WHOLE { "whole" } else { "block" },
                "ledger wide: told runs of exempt D and E go up whole, not compared with the CPU side first (VICTORY_LEDGER_WIDE_SEND, \
                 round 20; block: widened to their 64 KiB blocks first): on"
            );
        }
        m
    })
}

/// (Round 20) The layout's entries as read at registration: (start, end, entry, copy).
static ENTRIES: Mutex<Vec<(usize, usize, u8, u8)>> = Mutex::new(Vec::new());

/// (Round 20b) The ring entry's copy holding `p`: (start, end).
pub(super) fn entry_range(p: usize) -> Option<(usize, usize)> {
    let e = ENTRIES.lock().unwrap_or_else(|e| e.into_inner());
    e.iter().find(|r| (r.0..r.1).contains(&p)).map(|r| (r.0, r.1))
}

/// (Round 20b) The newest ring allocation kept holding `p` (`VICTORY_LEDGER_ALLOC_SITES=1`): (start, end).
pub(super) fn alloc_range(p: usize) -> Option<(usize, usize)> {
    if !alloc_sites() {
        return None;
    }
    let m = ALLOCS.lock().unwrap_or_else(|e| e.into_inner());
    m.range(..=p).next_back().filter(|(_, v)| v.0 > p).map(|(&at, v)| (at, v.0))
}

#[cfg(feature = "diagnostics")]
/// (Round 20) Which ring entry's copy holds `p`, named.
pub(crate) fn entry_of(p: usize) -> Option<String> {
    let e = ENTRIES.lock().unwrap_or_else(|e| e.into_inner());
    e.iter().find(|r| (r.0..r.1).contains(&p)).map(|r| format!("entry {} copy {} +{:#x}", r.2, r.3, p - r.0))
}

#[cfg(feature = "diagnostics")]
/// (Round 20) The region of `p` against D and E, for the census and the card check.
pub(crate) fn place_of(p: usize) -> &'static str {
    if exempt_contains(p) {
        return match region_of(p) {
            Some(R_D) => "exempt D",
            Some(R_SLABS) => "exempt slabs",
            _ => "exempt E",
        };
    }
    if contains(p) || bounds().is_some_and(|(a, b)| (a..b).contains(&p)) {
        return "D/E hole";
    }
    if super::on() && super::exempt_any(p, p + 1) {
        return "pool";
    }
    "elsewhere"
}

#[cfg(feature = "diagnostics")]
/// (Round 20, `VICTORY_CARD_CHECK=1` or `VICTORY_LEDGER_GPU_CENSUS=1`, diagnostics) The GPU writers' census of exempt
/// D and E: what the lists declare shaders and the card's copies write ([`crate::shadow::Shadow::gpu_writes`]; under
/// `VICTORY_GRAPHICS_NO_BACK` those writes stay on the card, and nothing else keeps them), by how they are bound and
/// where they start. Kept: the last [`GPU_RECENT`] that start in or reach into exempt memory, for the card check's tags.
pub(crate) fn census_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = cfg!(feature = "diagnostics")
            && (std::env::var("VICTORY_LEDGER_GPU_CENSUS").is_ok_and(|v| v.trim() == "1")
                || std::env::var("VICTORY_CARD_CHECK").is_ok_and(|v| v.trim() == "1"));
        if on {
            tracing::info!(
                "ledger wide: the GPU writers' census of exempt D and E (VICTORY_LEDGER_GPU_CENSUS=1 or VICTORY_CARD_CHECK=1, round 20): \
                 on; every declared shader write and card copy into the graphics buffer counted by where it starts, the line \
                 \"GPU writers in exempt memory\" every 5 s"
            );
        }
        on
    })
}

#[cfg(feature = "diagnostics")]
const GPU_RECENT: usize = 4096;
#[cfg(feature = "diagnostics")]
/// Census counters: [kind][0 count starting in exempt, 1 KiB of exempt they declare, 2 count reaching in from
/// outside, 3 KiB of exempt those declare, 4 all of the kind].
const GK: usize = 4;
#[cfg(feature = "diagnostics")]
const GPU_KINDS: [&str; GK] = [
    "to the copy's end (root UAVs, length unknown)",
    "of a length of its own (table UAVs, copies' destinations)",
    "the title's buffer copies at submission (Step::Copy)",
    "other",
];
#[cfg(feature = "diagnostics")]
pub(crate) const GPU_ROOT: usize = 0;
#[cfg(feature = "diagnostics")]
pub(crate) const GPU_SIZED: usize = 1;
#[cfg(feature = "diagnostics")]
pub(crate) const GPU_COPY: usize = 2;
#[cfg(feature = "diagnostics")]
static GPU_N: [[AtomicU64; 5]; GK] = [const { [const { AtomicU64::new(0) }; 5] }; GK];
#[cfg(feature = "diagnostics")]
/// The recent ones that start in or reach into exempt memory: (start, end as declared cut to D..E, kind, frame).
static GPU_LAST: Mutex<(VecDeque<(usize, usize, u8, u64)>, Vec<String>, std::collections::BTreeMap<String, u64>)> =
    Mutex::new((VecDeque::new(), Vec::new(), std::collections::BTreeMap::new()));

#[cfg(feature = "diagnostics")]
/// (Census) A write of `[at, at + len)` of kind `kind` ([`GPU_ROOT`] ...) into the graphics buffer was declared.
pub(crate) fn gpu_census(at: usize, len: usize, kind: usize) {
    if !census_on() || len == 0 {
        return;
    }
    let kind = kind.min(GK - 1);
    let Some((lo, hi)) = bounds() else {
        return;
    };
    let end = at.saturating_add(len);
    GPU_N[kind][4].fetch_add(1, Relaxed);
    if end <= lo || at >= hi || EXEMPT_W_N.load(Relaxed) == 0 {
        return;
    }
    let exempt = exempt_bytes(at, end);
    if exempt == 0 {
        return;
    }
    let starts_in = exempt_contains(at);
    let i = if starts_in { 0 } else { 2 };
    GPU_N[kind][i].fetch_add(1, Relaxed);
    GPU_N[kind][i + 1].fetch_add(exempt as u64, Relaxed);
    let frame = crate::frame::current();
    let mut g = GPU_LAST.lock().unwrap_or_else(|e| e.into_inner());
    if g.0.len() >= GPU_RECENT {
        g.0.pop_front();
    }
    g.0.push_back((at, end.min(hi), kind as u8, frame));
    if starts_in {
        // By where it starts (64 KiB) and kind, with its ring allocation and entry: the first of each place.
        let key = format!("{:#x} {kind}", at / BLOCK * BLOCK);
        let n = g.2.entry(key).or_insert(0);
        *n += 1;
        if *n == 1 && g.1.len() < 12 {
            let site = alloc_site(at).unwrap_or_else(|| "allocation sites off (VICTORY_LEDGER_ALLOC_SITES=1 names them)".into());
            let entry = entry_of(at).unwrap_or_else(|| "in no ring entry".into());
            g.1.push(format!("{at:#x}+{len:#x} ({}, {}, {entry}, {site})", GPU_KINDS[kind], place_of(at)));
        }
    }
}

#[cfg(feature = "diagnostics")]
/// (Census, the card check's tag) Whether a write declared in the last `frames` frames starts at or covers `p`
/// (a root UAV: from its start on, its length unknown, taken as up to 64 KiB for the tag). The kind if so.
pub(crate) fn gpu_written_near(p: usize, frames: u64) -> Option<&'static str> {
    let g = GPU_LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = crate::frame::current();
    g.0.iter().rev().take_while(|r| now.saturating_sub(r.3) <= frames).find_map(|&(a, b, k, _)| {
        let b = if k as usize == GPU_ROOT { b.min(a + BLOCK) } else { b };
        (a <= p && p < b).then_some(GPU_KINDS[k as usize])
    })
}

#[cfg(feature = "diagnostics")]
fn census_line() {
    if !census_on() {
        return;
    }
    let frames = FRAMES_W.iter().map(|f| f.load(Relaxed)).sum::<u64>().max(1) as f64;
    let mut parts: Vec<String> = Vec::new();
    for (k, name) in GPU_KINDS.iter().enumerate() {
        let v: Vec<u64> = (0..5).map(|i| GPU_N[k][i].swap(0, Relaxed)).collect();
        parts.push(format!(
            "{name}: {:.1} a frame of {:.1}, starting in exempt memory {:.1} ({:.0} KiB of exempt declared), reaching in from \
             outside {:.1} ({:.0} KiB)",
            v[0] as f64 / frames,
            v[4] as f64 / frames,
            v[0] as f64 / frames,
            v[1] as f64 / 1024.0 / frames,
            v[2] as f64 / frames,
            v[3] as f64 / 1024.0 / frames
        ));
    }
    let (first, places) = {
        let mut g = GPU_LAST.lock().unwrap_or_else(|e| e.into_inner());
        let places = g.2.len();
        g.2.clear();
        (std::mem::take(&mut g.1), places)
    };
    tracing::info!(
        "GPU writers in exempt memory (round 20, the census; H1 is live if any starts there): per frame [{}]; distinct 64 KiB \
         places they start at in exempt memory {places}; first: {}",
        parts.join("; "),
        if first.is_empty() { "none".to_string() } else { first.join("; ") }
    );
}

/// (Round 17, `VICTORY_TOLD_CHECK`, the net) Where `p` lies in a slab pool: (pool name, the slot's start, its
/// element, whether the slot is in use) for the 24 E pools and the D 48-byte slab, from their own in-use byte
/// maps (0x145244d50 clears a slot's byte, then writes the free link into its first dword: a freed slot is
/// dead for the GPU); or for the slab block pool (no map: `None` for in use).
#[cfg(feature = "diagnostics")]
pub(super) fn slab_slot(p: usize) -> Option<(String, usize, usize, Option<bool>)> {
    let (name, map, base, elem) = slab_pool(p)?;
    let slot = base + (p - base) / elem * elem;
    Some((name, slot, elem, slab_used(map, base, elem, slot)))
}

/// (Round 17b) The slab pool holding `p`: (name, its in-use byte map or 0, base, element). Only in the slab
/// regions.
///
/// (Round 19) Only inside a pool's own slots: an E pool or the D slab `[base, base + count·element)` (count at
/// +0x24, the slots the layout links), a block pool `[base, base + count·element)` (count at +0x18). Round 17b took the pool whose start was the nearest below `p`, so an address in an extra region the
/// layout carves after a pool (block pool A after E pool 3, the frame arrays after pool 6, block pool B after pool
/// 18) was called a slot of that pool, and its "in-use byte" was read past the end of that pool's map (heap bytes
/// of something else, mostly 0): block pool A's untold slots were judged dead, free slots' links, by the check and
/// the net. Block pools A and B are known now; an address in none of them is `None` (not dead).
pub(super) fn slab_pool(p: usize) -> Option<(String, usize, usize, usize)> {
    slab_pool_end(p).map(|(name, map, base, elem, _)| (name, map, base, elem))
}

/// (Round 19) [`slab_pool`] with the pool's end.
fn slab_pool_end(p: usize) -> Option<(String, usize, usize, usize, usize)> {
    // Only in the slab regions (E's and D's 48-byte slab): past them the last pool's start says nothing.
    if region_of(p) != Some(R_SLABS) {
        return None;
    }
    let f = FOUND.get()?;
    // (map, base, element, slots).
    let pool_at = |obj: usize| -> Option<(usize, usize, usize, usize)> {
        (obj != 0).then(|| (read_u64(obj), read_u64(obj + 0x10), read_u32(obj + 0x20), read_u32(obj + 0x24)))
    };
    let block_at = |obj: usize| -> Option<(usize, usize, usize, usize)> {
        (obj != 0).then(|| (0, read_u64(obj + 0x10), read_u64(obj + 0x28), read_u64(obj + 0x18)))
    };
    let inside = |(_, base, elem, slots): (usize, usize, usize, usize)| {
        base != 0 && (1..=0x10_0000).contains(&elem) && slots <= 1 << 22 && base <= p && p < base.saturating_add(slots * elem)
    };
    if f.e_pools != 0 {
        for i in 0..24 {
            if let Some(x) = pool_at(read_u64(f.e_pools + 8 + 8 * i)).filter(|&x| inside(x)) {
                return Some((format!("E slab pool {i}"), x.0, x.1, x.2, x.1 + x.3 * x.2));
            }
        }
    }
    if let Some(x) = pool_at(read_u64(f.d_slab_pool)).filter(|&x| inside(x)) {
        return Some(("D 48-byte slab".to_string(), x.0, x.1, x.2, x.1 + x.3 * x.2));
    }
    for (obj, name) in [
        (f.slot_pool, "the slab block pool (0x14204e710, filler 0x143747670)"),
        (f.slot_a_pool, "block pool A (filler 0x14374b700, round 19)"),
        (f.slot_b_pool, "block pool B (filler 0x144f3f8c0, memcpy)"),
    ] {
        if obj == 0 {
            continue;
        }
        if let Some(x) = block_at(read_u64(obj)).filter(|&x| inside(x)) {
            return Some((name.to_string(), 0, x.1, x.2, x.1 + x.3 * x.2));
        }
    }
    None
}

/// (Round 19, the check and the net) `[p, q)` of a slab pool cut at its slots to the bytes that differ in each (the
/// title's and the CPU side's bytes `title`/`held`, from `lo` on), each with its slot's in-use byte read now (`None`:
/// a block pool, no map) and the pool's name; elsewhere (not in a known pool) the run as it is, with `None` and no
/// name.
pub(super) fn slab_cut(p: usize, q: usize, lo: usize, title: &[u8], held: &[u8]) -> Vec<(usize, usize, Option<bool>, Option<String>)> {
    let Some((name, map, base, elem, end)) = slab_pool_end(p) else {
        return vec![(p, q, None, None)];
    };
    let mut out = Vec::new();
    let mut slot = base + (p - base) / elem * elem;
    while slot < q.min(end) && out.len() < 4096 {
        let (x, y) = (p.max(slot), q.min(slot + elem));
        let mut differ = (x..y).filter(|&i| title.get(i - lo) != held.get(i - lo));
        if let Some(f) = differ.next() {
            let l = differ.last().unwrap_or(f);
            out.push((f, l + 1, if map != 0 { slab_used(map, base, elem, slot) } else { None }, Some(name.clone())));
        }
        slot += elem;
    }
    // A run that goes on past this pool's slots (into the next region) is judged there, piece by piece.
    if q > end && end > p {
        out.extend(slab_cut(end, q, lo, title, held));
    }
    out
}

/// (Round 17b) Whether the slot at `slot` of a pool is in use, from its in-use byte map (`None`: the pool keeps
/// none). Read as title memory is (a page that is gone reads as 0).
pub(super) fn slab_used(map: usize, base: usize, elem: usize, slot: usize) -> Option<bool> {
    (map != 0).then(|| {
        let mut b = [0u8; 1];
        crate::host::copy_mapped(b.as_mut_ptr(), (map + (slot - base) / elem) as *const u8, 1, false);
        b[0] & 1 != 0
    })
}

/// (Round 17) The slab block pool's slot stub: called as 0x14204e710 is (one argument, `rcx`), it calls it,
/// tells `slotted(rax)`, and returns its `rax`. Shaped as [`index_stub`], with `mov rcx, rax`.
pub(super) fn slot_stub(at: usize) -> Vec<u8> {
    slot_stub_words(at, W_SLOT_FN, W_SLOTTED)
}

/// (Round 19) [`slot_stub`] calling the function in word `fn_word` and telling through word `told_word`: block pool
/// A's stub is this with its own words (the pop's `rcx` and `rdx` go through untouched: `call [fn]` is its first
/// call).
pub(super) fn slot_stub_words(at: usize, fn_word: usize, told_word: usize) -> Vec<u8> {
    // stub-bytes-begin: slot
    let mut code: Vec<u8> = vec![
        0x48, 0x83, 0xec, 0x28, // 00 sub rsp, 0x28
        0xff, 0x15, 0, 0, 0, 0, // 04 call [rip+slot_fn]
        0x48, 0x89, 0x44, 0x24, 0x20, // 0a mov [rsp+0x20], rax
        0x48, 0x89, 0xc1, // 0f mov rcx, rax
        0xff, 0x15, 0, 0, 0, 0, // 12 call [rip+slotted]
        0x48, 0x8b, 0x44, 0x24, 0x20, // 18 mov rax, [rsp+0x20]
        0x48, 0x83, 0xc4, 0x28, // 1d add rsp, 0x28
        0xc3, // 21 ret
    ];
    // stub-bytes-end
    fix(&mut code, at, &[(0x06, 0x0a, fn_word), (0x14, 0x18, told_word)]);
    code
}

/// [`slot_stub`]'s unwind information: `UWOP_ALLOC_SMALL` of 0x28 at 4.
pub(super) const SLOT_UNWIND: [u8; 8] = [0x01, 0x04, 0x01, 0x00, 0x04, 0x02 | ((0x28 - 8) / 8) << 4, 0x00, 0x00];

// ---- (`1`) Segments, the switch, and the copies' views of D and E.

/// The wide segments kept, oldest first (as the pool's, apart from them: a pool
/// view never reads one).
static STORE_W: RwLock<Store> = RwLock::new(Store { first: 1, segs: VecDeque::new(), drains: VecDeque::new() });
/// The number of the last wide segment published (0: none).
static SEQ_P: AtomicU64 = AtomicU64::new(0);
/// Views of an older number begin anew, at the handover ([`sync`]).
static EPOCH_W: AtomicU64 = AtomicU64::new(1);

/// (Round 17, `VICTORY_TOLD_CHECK`) The number of the last wide segment published.
#[cfg(feature = "diagnostics")]
pub(super) fn seq_now() -> u64 {
    SEQ_P.load(Acquire)
}
/// The last wide segment published before the drain that turned it on.
static SWITCH_SEQ: AtomicU64 = AtomicU64::new(0);
/// What earlier drains took, each with the submissions' drains it is still to
/// be published by: blocks given `hold() - 1`, what was written at its telling
/// 1; what was told after its write is published once.
static HELD_W: Mutex<Vec<(Vec<(usize, usize)>, usize)>> = Mutex::new(Vec::new());
/// The next address of the exempt ranges whose guards are still to be given
/// back (`usize::MAX`: none).
static OPEN_AT: AtomicUsize = AtomicUsize::new(usize::MAX);
/// (`1`) Whether every producer of D's and E's writes is hooked ([`hooks_in`]).
static HOOKS_IN: AtomicBool = AtomicBool::new(false);

/// (`install`) Whether every wide hook and every import is in: `1` turns on only then.
pub(super) fn hooks_in(all: bool) {
    HOOKS_IN.store(all, Relaxed);
    if asked() == ON && !all {
        tracing::warn!("ledger wide: not every producer of D's and E's writes is hooked: VICTORY_LEDGER_WIDE=1 stays off");
    }
}

fn publish_w(runs: Vec<(usize, usize)>) {
    let mut store = STORE_W.write().unwrap_or_else(|e| e.into_inner());
    let seq = store.first + store.segs.len() as u64;
    // (Round 13) Its blocks' numbers before its own.
    super::published(super::B_WIDE, &runs, seq);
    store.segs.push_back(runs.into());
    store.drains.push_back(DRAIN_NO.load(Relaxed));
    while store.segs.len() > KEEP {
        store.segs.pop_front();
        store.drains.pop_front();
        store.first += 1;
    }
    SEQ_P.store(seq, Release);
}

/// (`1`, in both phases) A drain's wide segment: what it took with what is
/// held, as the pool's.
fn publish_drain(submission: bool, mut new: Vec<(usize, usize)>, mut now: Vec<(usize, usize)>, mut after: Vec<(usize, usize)>) {
    // (Round 20b) This drain's own tells (not the hold's), by line, before they are joined across gaps.
    let drain = DRAIN_NO.load(Relaxed);
    super::fresh_note(&new, drain);
    super::fresh_note(&now, drain);
    super::fresh_note(&after, drain);
    join(&mut new, READ_GAP);
    join(&mut now, READ_GAP);
    join(&mut after, READ_GAP);
    let mut held = HELD_W.lock().unwrap_or_else(|e| e.into_inner());
    let mut segment: Vec<(usize, usize)> = Vec::with_capacity(new.len() + now.len() + after.len() + held.iter().map(|h| h.0.len()).sum::<usize>());
    segment.extend_from_slice(&new);
    segment.extend_from_slice(&now);
    segment.extend_from_slice(&after);
    for (h, _) in held.iter() {
        segment.extend_from_slice(h);
    }
    join(&mut segment, READ_GAP);
    if submission {
        for (_, left) in held.iter_mut() {
            *left -= 1;
        }
        held.retain(|(_, left)| *left > 0);
    }
    if hold() > 1 && !new.is_empty() {
        held.push((new, hold() - 1));
    }
    if !now.is_empty() {
        held.push((now, 1));
    }
    drop(held);
    nw(NW_SEG_RUNS).fetch_add(segment.len() as u64, Relaxed);
    nw(NW_SEG_BYTES).fetch_add(segment.iter().map(|r| (r.1 - r.0) as u64).sum(), Relaxed);
    if !segment.is_empty() {
        publish_w(segment);
    }
}

/// (`1`) A write of ours into exempt D or E memory, published at once (and
/// told as written at the telling, for the drains after).
pub(super) fn publish_ours(mut runs: Vec<(usize, usize)>) {
    normalize(&mut runs);
    publish_w(runs);
}

/// (`1`, at each drain, after the pool's mode) On while the pool's mode is `1`,
/// the ranges are registered and the phase asks for it.
///
/// Turning on: the old path's own asking of the exempt ranges first, so that
/// the journal has all the kernel and the guards know of them (blocks written
/// since their last asking are noted then); then the mode. From here on their
/// notes are left out of the journal and nothing asks of them, so what each
/// copy's view begins with ([`sync`]) is what the old path owed that copy at
/// this moment: the pages noted after it last took them. What is written after
/// the asking is told, in this drain's segment or a later one, and a view reads
/// from this drain's segment on (it has what is held, from earlier drains).
/// The guards are given back a slice a drain ([`open_some`]): a write into a
/// block not given back yet faults and is let through, as any.
///
/// Turning off: the exempt blocks are neither guarded nor clean, so the old
/// path's first asking of each finds it written and every copy takes it whole.
pub(super) fn decide(pool_on: bool) {
    if asked() != ON {
        return;
    }
    let want = pool_on && EXEMPT_W_N.load(Acquire) != 0 && HOOKS_IN.load(Relaxed) && phase_on();
    let was = on();
    if want && !was {
        let began = std::time::Instant::now();
        for i in 0..EXEMPT_W_N.load(Acquire) {
            let (a, b) = exempt_range(i);
            let _ = crate::watch::writes(a, b, true);
        }
        SWITCH_SEQ.store(SEQ_P.load(Acquire), Release);
        EPOCH_W.fetch_add(1, SeqCst);
        OPEN_AT.store(exempt_range(0).0, Relaxed);
        MODE_WIDE.store(ON, SeqCst);
        // (Round 13, review 2) The journal has nothing of D and E from here on: every block counts as written once.
        super::stamp_all(super::B_WIDE);
        tracing::info!(
            asked_ms = format_args!("{:.2}", began.elapsed().as_secs_f64() * 1e3),
            from_segment = SWITCH_SEQ.load(Relaxed) + 1,
            "ledger wide: on (VICTORY_LEDGER_WIDE=1): D and E less the holes are exempt memory"
        );
    } else if !want && was {
        MODE_WIDE.store(OFF, SeqCst);
        OPEN_AT.store(usize::MAX, Relaxed);
        tracing::info!("ledger wide: off (VICTORY_LEDGER_WIDE=1): D and E on the old path, which finds them all written once");
    }
    if on() {
        open_some();
    }
}

/// Up to 32 MiB of the exempt ranges' guards given back, from [`OPEN_AT`] on.
fn open_some() {
    const SLICE: usize = 32 << 20;
    let at = OPEN_AT.load(Relaxed);
    if at == usize::MAX {
        return;
    }
    let (mut left, mut next) = (SLICE, usize::MAX);
    for i in 0..EXEMPT_W_N.load(Acquire) {
        let (a, b) = exempt_range(i);
        if b <= at {
            continue;
        }
        let from = a.max(at);
        if left == 0 {
            next = from;
            break;
        }
        let to = b.min(from + left);
        crate::watch::exempt_opened(from, to);
        left -= to - from;
        if to < b {
            next = to;
            break;
        }
    }
    OPEN_AT.store(next, Relaxed);
}

/// What the old path owed a copy of `[a, b)` (exempt memory inside it): the
/// pages, cut to it, that it would take now.
pub(super) type Pending<'a> = &'a dyn Fn(usize, usize) -> Vec<(usize, usize)>;

/// A copy's view of D and E (`state`) brought up to the last wide segment. A
/// view of an older number begins with what the old path owed the copy at the
/// switch (`pending`, of each exempt part of its `span`, to be taken whole) and
/// reads every wide segment from the switch's drain on; without `pending` (a
/// question whether it is clean) it cannot begin: false. One that fell behind
/// the segments kept, or has too much pending, takes all of its exempt memory
/// whole.
fn sync(st: &mut ViewState, span: (usize, usize), pending: Option<Pending<'_>>) -> bool {
    let epoch = EPOCH_W.load(Acquire);
    let now = SEQ_P.load(Acquire);
    if st.epoch != epoch {
        let Some(pending) = pending else {
            return false;
        };
        st.epoch = epoch;
        st.told.clear();
        st.whole.clear();
        each_exempt(span.0, span.1.saturating_sub(span.0), |a, b| st.whole.extend(pending(a, b)));
        st.whole.sort_unstable();
        st.seen = SWITCH_SEQ.load(Acquire);
        nw(NW_HANDOVERS).fetch_add(1, Relaxed);
        nw(NW_HANDOVER_BYTES).fetch_add(st.whole.iter().map(|r| (r.1 - r.0) as u64).sum(), Relaxed);
    }
    if st.seen >= now {
        return true;
    }
    let store = STORE_W.read().unwrap_or_else(|e| e.into_inner());
    if st.seen + 1 < store.first {
        drop(store);
        // (Round 13, review 9) The blocks told since it last looked, not all of its exempt memory.
        if super::behind(super::B_WIDE, st, span, &|at, len, f| each_exempt(at, len, |a, b| f(a, b))) {
            nw(NW_BEHIND).fetch_add(1, Relaxed);
            st.seen = now;
            return true;
        }
        all_whole(st, span, now);
        return true;
    }
    let mut add: Vec<(usize, usize)> = Vec::new();
    for seq in st.seen + 1..=now {
        let Some(runs) = store.get(seq) else {
            continue;
        };
        let i = runs.partition_point(|r| r.1 <= span.0);
        for &(a, b) in &runs[i..] {
            if a >= span.1 {
                break;
            }
            add.push((a.max(span.0), b.min(span.1)));
        }
    }
    drop(store);
    st.seen = now;
    if !add.is_empty() {
        add.sort_unstable();
        st.told = merged(&st.told, &add, READ_GAP);
    }
    if st.told.len() > PENDING_MOST {
        all_whole(st, span, now);
    }
    true
}

fn all_whole(st: &mut ViewState, span: (usize, usize), now: u64) {
    nw(NW_RESETS).fetch_add(1, Relaxed);
    st.seen = now;
    st.told.clear();
    st.whole.clear();
    each_exempt(span.0, span.1.saturating_sub(span.0), |a, b| st.whole.push((a, b)));
}

/// Whether nothing of `[from, to)` (exempt D or E memory) is to be taken.
pub(super) fn clean(lock: &RwLock<ViewState>, from: usize, to: usize, span: (usize, usize)) -> bool {
    let answer = |st: &ViewState| !meets(&st.whole, from, to) && !meets(&st.told, from, to);
    {
        let st = lock.read().unwrap_or_else(|e| e.into_inner());
        if st.epoch != EPOCH_W.load(Acquire) {
            return false;
        }
        if st.seen >= SEQ_P.load(Acquire) {
            return answer(&st);
        }
    }
    let mut st = lock.write().unwrap_or_else(|e| e.into_inner());
    sync(&mut st, span, None) && answer(&st)
}

/// Of `[from, to)` (exempt D or E memory inside the copy's `span`): what to
/// take now, whole (owed by the old path, or never taken) and told, both taken
/// out of the view.
pub(super) fn take(lock: &RwLock<ViewState>, from: usize, to: usize, span: (usize, usize), pending: Pending<'_>) -> (Vec<(usize, usize)>, Vec<(usize, usize)>) {
    let mut st = lock.write().unwrap_or_else(|e| e.into_inner());
    sync(&mut st, span, Some(pending));
    let whole = cut(&mut st.whole, from, to);
    let told = cut(&mut st.told, from, to);
    (whole, told)
}

// ---- The meter (per mode: 0 off, 1 on, 2 verify).

pub(super) const SOURCES: usize = 8;
/// Who told an entry (its bits from [`SRC_SHIFT`]).
pub(super) const SRC_OTHER: u64 = 0;
pub(super) const SRC_FLUSH: u64 = 1;
pub(super) const SRC_RING: u64 = 2;
pub(super) const SRC_COPY: u64 = 3;
pub(super) const SRC_INDEX: u64 = 4;
pub(super) const SRC_LIST: u64 = 5;
/// (Round 17) The slab block pool's slot fill (0x143747670), told at its slot's pop.
pub(super) const SRC_SLOT: u64 = 6;
/// (Round 19) Block pool A's slot fill (0x14374b700), told at its slot's pop.
pub(super) const SRC_SLOT_A: u64 = 7;
const SRC_NAMES: [&str; SOURCES] = [
    "others",
    "the flush helper",
    "the ring",
    "memcpy/memmove/memset",
    "the index builder",
    "the list writer",
    "the slab slot fill (round 17)",
    "block pool A's slot fill (round 19)",
];

const NW_TOLD: usize = 0;
const NW_TOLD_BYTES: usize = NW_TOLD + SOURCES;
const NW_DRAINS: usize = NW_TOLD_BYTES + SOURCES;
const NW_DRAIN_NS: usize = NW_DRAINS + 1;
const NW_SEG_RUNS: usize = NW_DRAINS + 2;
const NW_SEG_BYTES: usize = NW_DRAINS + 3;
const NW_TAKES: usize = NW_DRAINS + 4;
const NW_WHOLE_BYTES: usize = NW_DRAINS + 5;
const NW_READ: usize = NW_DRAINS + 6;
const NW_CHANGED: usize = NW_DRAINS + 7;
const NW_SENT_RUNS: usize = NW_DRAINS + 8;
const NW_COPY_NS: usize = NW_DRAINS + 9;
const NW_SUBMIT_NS: usize = NW_DRAINS + 10;
const NW_HANDOVERS: usize = NW_DRAINS + 11;
const NW_HANDOVER_BYTES: usize = NW_DRAINS + 12;
const NW_RESETS: usize = NW_DRAINS + 13;
/// Refreshes of copies wholly in exempt memory, straddling it, outside it; then the copies themselves.
const NW_REFRESH: usize = NW_DRAINS + 14;
const NW_COPIES: usize = NW_REFRESH + 3;
const NW_GPU_IN_EXEMPT: usize = NW_COPIES + 3;
const NW_SPILLED: usize = NW_GPU_IN_EXEMPT + 1;
/// (Round 13) Views that fell behind and took only the blocks told since.
const NW_BEHIND: usize = NW_SPILLED + 1;
/// (Round 17) Slots the slab block pool's pop gave the filler (told at the pop).
const NW_SLOTS: usize = NW_BEHIND + 1;
/// (Round 19) Slots block pool A's pop gave its filler (counted whether told or not).
const NW_SLOTS_A: usize = NW_SLOTS + 1;
const NWC: usize = NW_SLOTS_A + 1;
static NW: [[AtomicU64; NWC]; 3] = [const { [const { AtomicU64::new(0) }; NWC] }; 3];
static FRAMES_W: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static LAST_FRAME: AtomicU64 = AtomicU64::new(0);
/// The meter's window (a line every five seconds): copies are counted once a window.
static WINDOW: AtomicU64 = AtomicU64::new(1);

#[inline]
fn mode_now() -> usize {
    (MODE_WIDE.load(Relaxed) as usize).min(2)
}

#[inline]
fn nw(i: usize) -> &'static AtomicU64 {
    &NW[mode_now()][i]
}

/// (Each drain) The frames since the drain before, to the mode in force then.
pub(super) fn frames(frame: u64) {
    let last = LAST_FRAME.swap(frame, Relaxed);
    if last != 0 {
        FRAMES_W[mode_now()].fetch_add(frame.saturating_sub(last), Relaxed);
    }
}

/// Parts a full ring left to the bitmap, taken by a drain.
pub(super) fn spilled(parts: u64) {
    nw(NW_SPILLED).fetch_add(parts, Relaxed);
}

/// What a copy took of D and E in one refresh, as [`super::copied`]: whole,
/// told runs read, of them changed, the runs they went up in, the ns; and
/// whether on the submitting thread.
pub(crate) fn copied(whole: usize, read: usize, changed: usize, runs: usize, ns: u64, submitting: bool) {
    nw(NW_TAKES).fetch_add(1, Relaxed);
    nw(NW_WHOLE_BYTES).fetch_add(whole as u64, Relaxed);
    nw(NW_READ).fetch_add(read as u64, Relaxed);
    nw(NW_CHANGED).fetch_add(changed as u64, Relaxed);
    nw(NW_SENT_RUNS).fetch_add(runs as u64, Relaxed);
    nw(NW_COPY_NS).fetch_add(ns, Relaxed);
    if submitting {
        nw(NW_SUBMIT_NS).fetch_add(ns, Relaxed);
    }
}

/// (`1`) A refresh of a copy over `span`, with `window` its view's mark: counted
/// by where the copy lies (wholly in exempt memory, the pool's or D's and E's,
/// across its edge, outside), and the copy once a window.
pub(super) fn refreshed(window: &AtomicU64, span: (usize, usize), exempt: usize) {
    let class = if exempt == 0 {
        2
    } else if exempt >= span.1.saturating_sub(span.0) {
        0
    } else {
        1
    };
    nw(NW_REFRESH + class).fetch_add(1, Relaxed);
    let w = WINDOW.load(Relaxed);
    if window.swap(w, Relaxed) != w {
        nw(NW_COPIES + class).fetch_add(1, Relaxed);
    }
}

/// The meter's lines, one for each mode that had drains since the last ones.
fn meter_lines() {
    WINDOW.fetch_add(1, Relaxed);
    for mode in 0..3 {
        let v: [u64; NWC] = std::array::from_fn(|i| NW[mode][i].swap(0, Relaxed));
        let frames = FRAMES_W[mode].swap(0, Relaxed);
        if v[NW_DRAINS] == 0 {
            continue;
        }
        let f = frames.max(1) as f64;
        let kib = |b: u64| b as f64 / 1024.0 / f;
        let ms = |ns: u64| ns as f64 / 1e6 / f;
        let told: Vec<String> = (0..SOURCES)
            .map(|s| format!("{} {:.0} ({:.1} KiB)", SRC_NAMES[s], v[NW_TOLD + s] as f64 / f, kib(v[NW_TOLD_BYTES + s])))
            .collect();
        tracing::info!(
            "ledger wide mode {mode} (0 off, 1 on, 2 verify), {frames} frames, per frame: ranges told by {}; {:.1} parts \
             spilled; segments {:.0} runs a drain ({:.1} KiB), {:.3} ms a frame publishing; copies: {:.0} refreshes took, \
             {:.1} KiB read as told, {:.1} KiB of it differed and went up in {:.0} runs, {:.1} KiB taken whole (at the \
             switch, owed by the old path: {:.1} KiB in {} views; {} views begun anew; {} fell behind and took only the \
             blocks told since), {:.2} ms in the copies' ledger \
             path (all threads), submitting thread {:.2} ms (with diagnostics); refreshes of copies wholly in exempt \
             memory {:.0}, straddling it {:.0}, outside {:.0} (copies {}, {}, {}); {} allocations of the GPU's sites in \
             exempt memory (0 expected); (round 19) block pool A's pops {:.1} a frame, told {}",
            told.join(", "),
            v[NW_SPILLED] as f64 / f,
            v[NW_SEG_RUNS] as f64 / v[NW_DRAINS] as f64,
            v[NW_SEG_BYTES] as f64 / 1024.0 / v[NW_DRAINS] as f64,
            ms(v[NW_DRAIN_NS]),
            v[NW_TAKES] as f64 / f,
            kib(v[NW_READ]),
            kib(v[NW_CHANGED]),
            v[NW_SENT_RUNS] as f64 / f,
            kib(v[NW_WHOLE_BYTES]),
            v[NW_HANDOVER_BYTES] as f64 / 1024.0,
            v[NW_HANDOVERS],
            v[NW_RESETS],
            v[NW_BEHIND],
            ms(v[NW_COPY_NS]),
            ms(v[NW_SUBMIT_NS] + v[NW_DRAIN_NS]),
            v[NW_REFRESH] as f64 / f,
            v[NW_REFRESH + 1] as f64 / f,
            v[NW_REFRESH + 2] as f64 / f,
            v[NW_COPIES],
            v[NW_COPIES + 1],
            v[NW_COPIES + 2],
            v[NW_GPU_IN_EXEMPT],
            v[NW_SLOTS_A] as f64 / f,
            slot_a_telling(),
        );
    }
}

// ---- (Round 8) Where the old path still works: the title's write faults,
// blocks made read-only and 64 KiB pages asked of the kernel, by class of
// memory and by 16 MiB of address, per mode (0 off, 1 on), with any
// `VICTORY_LEDGER_WIDE`.

pub(crate) const W_FAULTS: usize = 0;
pub(crate) const W_READ_ONLY: usize = 1;
pub(crate) const W_KERNEL: usize = 2;
/// (Round 10) Kernel askings, by class only.
pub(crate) const W_ASKINGS: usize = 3;
/// (Round 18) 4 KiB pages the kernel found written, by class only.
pub(crate) const W_FOUND: usize = 4;
/// (Round 18b) 4 KiB pages our own writers wrote (landings, file reads, mappings, ...: `ledger::ours`), by class only.
pub(crate) const W_OURS: usize = 5;
const NCL: usize = 10;
const CLASSES: [&str; NCL] = [
    "C (pool)",
    "D/E exempt",
    "D/E holes",
    "32 MiB below the buffer",
    "elsewhere",
    "own (told class)",
    "wc arena (told class)",
    "streaming views (told class)",
    "descriptors A+B (told class)",
    "title GPU memory, cached (xmem 0x2000, not write-combined)",
];

/// (Round 15) The title's cached GPU memory (`XMemVirtualAlloc` with the console's GPU bit 0x2000 and not
/// write-combined: 0x900000000 and 0x998800000 in the runs so far), write-watched and asked of the kernel as any
/// private memory: its own class in the where-meter, which round 14 counted as "elsewhere".
const GPU_CACHED_MOST: usize = 16;
static GPU_CACHED: [[std::sync::atomic::AtomicUsize; 2]; GPU_CACHED_MOST] =
    [const { [const { std::sync::atomic::AtomicUsize::new(0) }; 2] }; GPU_CACHED_MOST];
static GPU_CACHED_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(super) fn gpu_cached(start: usize, len: usize) {
    let n = GPU_CACHED_N.fetch_add(1, Relaxed);
    if n >= GPU_CACHED_MOST {
        return;
    }
    GPU_CACHED[n][0].store(start, Relaxed);
    GPU_CACHED[n][1].store(start.saturating_add(len), Relaxed);
    // (Round 26) `VICTORY_TOLD_CACHED=verify` (or its probe): a told and a found stamp per 4 KiB page.
    // (Round 28A) And a stamp of the title's hooked writers, a "bound" stamp (the refreshes' own ranges) and a
    // pending mark (found unknown outside them), so the verify can say which unknown pages the card reads.
    if cached_mode() != 0 {
        let pages = len.div_ceil(4096);
        let zeros = || -> Box<[AtomicU32]> { (0..pages).map(|_| AtomicU32::new(0)).collect() };
        let _ = CACHED_V[n].set(CachedV {
            start,
            told: zeros(),
            checked: zeros(),
            hooked: zeros(),
            bound: zeros(),
            sized: zeros(),
            pend: (0..pages).map(|_| AtomicU8::new(0)).collect(),
        });
        tracing::info!(
            start = format_args!("{start:#x}"),
            bytes = format_args!("{len:#x}"),
            probe = cached_probe(),
            "told cached GPU memory (VICTORY_TOLD_CACHED=verify, round 26; round 28A: by bound ranges): on for this allocation: every 4 KiB page the kernel finds written is judged against our own writers' tells (ledger::ours) and the title's hooked writers' (the ring, the copy and flush stubs) since it was last found; an unknown page is GPU-relevant if a refresh's own range holds it (now, or later before it is written again), else CPU-side{}",
            if cached_probe() { "; VICTORY_TOLD_CACHED_PROBE=1: the GPU-relevant unknown pages are made read-only for a frame by the writer probe (F23 probe lines name the writers)" } else { "" }
        );
    }
}

// ---- (Round 26) `VICTORY_TOLD_CACHED=verify` and `VICTORY_TOLD_CACHED_PROBE=1`: the title's cached GPU memory (xmem
// 0x22004: the engine's GPU heaps 0 and 4, 0x141e1cf60) judged page by page against our own writers' tells, and the
// writers of the rest named by the writer probe.
// (Round 28A) Judged also against the title's hooked writers (`ledger::told_src`: the ring, the copy and flush stubs,
// the slot fills) and split by whether a refresh's own range (what a submission's lists read: `watch::ask_ahead`'s
// ranges, `watch::writes`' range) holds the page: the kernel is asked about whole 64 KiB blocks joined across 8 MiB
// gaps, so most of what it finds lies between the ranges the card reads.

/// 0 off, 1 verify (the probe implies it), 2 on (round 28A).
fn cached_mode() -> u8 {
    static M: OnceLock<u8> = OnceLock::new();
    *M.get_or_init(|| {
        let v = super::switch_env("VICTORY_TOLD_CACHED").map(|v| v.trim().to_string()).unwrap_or_default();
        // (Round 28A) `1` is built: journal-fed (`cached_drain`).
        if v == "1" {
            2
        } else {
            u8::from(v == "verify" || cached_probe())
        }
    })
}

fn cached_probe() -> bool {
    static P: OnceLock<bool> = OnceLock::new();
    *P.get_or_init(|| std::env::var("VICTORY_TOLD_CACHED_PROBE").is_ok_and(|v| v.trim() == "1"))
}

/// Per cached allocation: its start; per 4 KiB page the drain of our last tell there, the drain the kernel last found
/// it, (round 28A) the drain of the title's hooked writers' last tell, the refresh epoch that last held it, and whether
/// it was found unknown outside every refresh's range since it was last held by one.
struct CachedV {
    start: usize,
    told: Box<[AtomicU32]>,
    checked: Box<[AtomicU32]>,
    hooked: Box<[AtomicU32]>,
    bound: Box<[AtomicU32]>,
    /// (Round 28A) The frame a sized range a list reads last held the page (`Shadow::refresh`).
    sized: Box<[AtomicU32]>,
    pend: Box<[AtomicU8]>,
}

/// (Round 28A) Root views' tails (no size: from the address to the buffer's end) declared over cached memory, this
/// frame and the one before: (frame, the ranges).
static TAILS: Mutex<[(u64, Vec<(usize, usize)>); 2]> = Mutex::new([(0, Vec::new()), (0, Vec::new())]);

/// (Round 28A, `Shadow::refresh`) A list reads `[at, at + len)`: a sized range's pages stamped with the frame, a tail
/// kept by range (deduplicated) for the frame.
pub(super) fn cached_declared(at: usize, len: usize, tail: bool) {
    if cached_mode() == 0 || len == 0 || !cached_meets(at, at.saturating_add(len)) {
        return;
    }
    let frame = crate::frame::current();
    if tail {
        let mut t = TAILS.lock().unwrap_or_else(|e| e.into_inner());
        if t[0].0 != frame {
            let old = std::mem::take(&mut t[0]);
            t[1] = old;
            t[0].0 = frame;
        }
        let r = (at, at + len);
        if t[0].1.len() < 4096 && !t[0].1.contains(&r) {
            t[0].1.push(r);
        }
    }
    let stamp = frame as u32;
    // A sized range: at most 16 MiB of it stamped (a view of a whole heap is a tail in all but name). A root view's
    // first 64 KiB counts as sized (what a shader most likely reads of a view with no size), the rest as its tail.
    let end = at.saturating_add(len.min(if tail { BLOCK } else { 16 << 20 }));
    let mut q = at / 4096;
    while q < end.div_ceil(4096) {
        let Some((v, i)) = cached_at(q * 4096) else {
            q += 1;
            continue;
        };
        let run = (end.div_ceil(4096) - q).min(v.told.len() - i);
        for k in i..i + run {
            if v.sized[k].load(Relaxed) != stamp {
                v.sized[k].store(stamp, Relaxed);
            }
        }
        q += run;
    }
}

/// (Round 28A) How the lists read the page at `at` lately (this frame or the one before): 2 a sized range, 1 only a root
/// view's tail, 0 neither.
fn cached_read_by(v: &CachedV, i: usize, at: usize) -> usize {
    let frame = crate::frame::current() as u32;
    if frame.wrapping_sub(v.sized[i].load(Relaxed)) <= 1 {
        return 2;
    }
    let t = TAILS.lock().unwrap_or_else(|e| e.into_inner());
    usize::from(t.iter().any(|(_, r)| r.iter().any(|&(a, b)| (a..b).contains(&at))))
}
static CACHED_V: [OnceLock<CachedV>; GPU_CACHED_MOST] = [const { OnceLock::new() }; GPU_CACHED_MOST];
/// Since the line: pages found, of them ours, first looks, unknown; (round 28A) unknown inside the asking's own
/// ranges, unknown outside them, pending ones held by a later refresh (GPU-relevant, late), pending ones written again
/// unread, told by the title's hooked writers; pages held by refreshes (marked).
const CN: usize = 10;
static CACHED_N: [AtomicU64; CN] = [const { AtomicU64::new(0) }; CN];
/// (Round 28A) The GPU-relevant unknown pages by how the lists read them (neither lately, only a root view's tail, a
/// sized range): found now 0..3, held later 3..6.
static CACHED_K: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
type ByMap = Mutex<Option<std::collections::HashMap<usize, (u64, usize)>>>;
/// Since the line: unknown pages by 16 MiB (count, a sample); (round 28A) the GPU-relevant ones apart.
static CACHED_BY: ByMap = Mutex::new(None);
static CACHED_BY_GPU: ByMap = Mutex::new(None);
/// (Round 28A) The refreshes' epochs: one a call of [`cached_bound`]; the thread's current one.
static EPOCH: AtomicU32 = AtomicU32::new(1);
thread_local! {
    static EPOCH_TL: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// (Round 28A) `watch::writes`' caller on this thread, while it asks.
    static ASKER_TL: std::cell::Cell<Option<&'static std::panic::Location<'static>>> = const { std::cell::Cell::new(None) };
}
/// (Round 28A) The GPU-relevant unknown pages found now, by the asking's caller and how the lists read them.
static BY_ASKER: Mutex<Option<std::collections::HashMap<(&'static str, u32, usize), u64>>> = Mutex::new(None);

#[inline]
pub(super) fn cached_asker(at: Option<&'static std::panic::Location<'static>>) {
    if cached_mode() == 1 {
        ASKER_TL.with(|a| a.set(at));
    }
}

fn cached_at(at: usize) -> Option<(&'static CachedV, usize)> {
    (0..GPU_CACHED_N.load(Relaxed).min(GPU_CACHED_MOST)).find_map(|n| {
        let v = CACHED_V[n].get()?;
        let i = at.checked_sub(v.start)? / 4096;
        (i < v.told.len()).then_some((v, i))
    })
}

#[inline]
fn cached_meets(at: usize, end: usize) -> bool {
    at < end
        && (0..GPU_CACHED_N.load(Relaxed).min(GPU_CACHED_MOST))
            .any(|i| GPU_CACHED[i][0].load(Relaxed) < end && at < GPU_CACHED[i][1].load(Relaxed))
}

/// (Round 26, `ledger::ours`) Our own writers wrote `[at, at + len)`: stamped in the cached allocations it meets.
pub(super) fn cached_ours(at: usize, len: usize) {
    if cached_mode() == 0 || len == 0 || !cached_meets(at, at.saturating_add(len)) {
        return;
    }
    let next = super::told::drain_now() + 1;
    for q in at / 4096..at.saturating_add(len).div_ceil(4096) {
        if let Some((v, i)) = cached_at(q * 4096) {
            v.told[i].store(next, Relaxed);
        }
    }
    // (Round 28A, mode 1) Noted at the next drain and the one after.
    cached_tell(at, len, 1, true);
}

/// (Round 28A, `ledger::told_src`) A hooked title writer told `[at, at + len)`: stamped where it meets cached memory.
#[inline]
pub(super) fn cached_hooked(at: usize, len: usize, hold: u8) {
    if cached_mode() == 0 || len == 0 || !cached_meets(at, at.saturating_add(len)) {
        return;
    }
    let next = super::told::drain_now() + 1;
    for q in at / 4096..at.saturating_add(len).div_ceil(4096) {
        if let Some((v, i)) = cached_at(q * 4096) {
            v.hooked[i].store(next, Relaxed);
        }
    }
    // (Mode 1) Noted at the next drain, held `hold` drains more.
    cached_tell(at, len, hold, false);
}

/// (Round 28A, `watch::ask_ahead` and `watch::writes`) A refresh is about to ask about `ranges` (exact, what the
/// lists read): a new epoch for this thread, every cached page they hold stamped with it; a page found unknown
/// outside every range since it was last held is GPU-relevant now (counted, probed).
pub(super) fn cached_bound(ranges: &mut dyn Iterator<Item = (usize, usize)>) {
    // (Mode 1 keeps the net's last look in `bound`; its readers ask nothing.)
    if cached_mode() != 1 || GPU_CACHED_N.load(Relaxed) == 0 {
        return;
    }
    let epoch = EPOCH.fetch_add(1, Relaxed) + 1;
    EPOCH_TL.with(|e| e.set(epoch));
    let (mut marked, mut late) = (0u64, 0u64);
    for (a, b) in ranges {
        if !cached_meets(a, b) {
            continue;
        }
        let mut q = a / 4096;
        let last = b.div_ceil(4096);
        while q < last {
            let Some((v, i)) = cached_at(q * 4096) else {
                q += 1;
                continue;
            };
            let run = (last - q).min(v.told.len() - i);
            for k in i..i + run {
                v.bound[k].store(epoch, Relaxed);
                if v.pend[k].load(Relaxed) != 0 && v.pend[k].swap(0, Relaxed) != 0 {
                    late += 1;
                    let by = cached_read_by(v, k, v.start + k * 4096);
                    CACHED_K[3 + by].fetch_add(1, Relaxed);
                    if by == 2 && cached_probe() {
                        crate::lockmeter::probe_also(v.start + k * 4096, 4096);
                    }
                }
            }
            marked += run as u64;
            q += run;
        }
    }
    if marked != 0 {
        CACHED_N[9].fetch_add(marked, Relaxed);
    }
    if late != 0 {
        CACHED_N[6].fetch_add(late, Relaxed);
    }
}

/// (Round 26, `told::kernel_found`) The kernel found the 4 KiB page at `at` written (drain `now`).
pub(super) fn cached_found(at: usize, now: u32) {
    if cached_mode() == 0 {
        return;
    }
    let Some((v, i)) = cached_at(at) else {
        return;
    };
    CACHED_N[0].fetch_add(1, Relaxed);
    let prev = v.checked[i].swap(now, Relaxed);
    // (Round 28A, mode 1) The net's finds.
    if NET_TL.with(std::cell::Cell::get) {
        let covered = prev != 0 && (v.told[i].load(Relaxed) > prev || v.hooked[i].load(Relaxed) > prev);
        cached_net_judge(v, i, at, !covered);
        return;
    }
    if prev == 0 {
        CACHED_N[2].fetch_add(1, Relaxed);
    } else if v.told[i].load(Relaxed) > prev {
        CACHED_N[1].fetch_add(1, Relaxed);
    } else if v.hooked[i].load(Relaxed) > prev {
        CACHED_N[8].fetch_add(1, Relaxed);
    } else {
        CACHED_N[3].fetch_add(1, Relaxed);
        let now_bound = v.bound[i].load(Relaxed) == EPOCH_TL.with(std::cell::Cell::get);
        let tally = |m: &ByMap| {
            let mut by = m.lock().unwrap_or_else(|e| e.into_inner());
            let e = by.get_or_insert_with(Default::default).entry(at >> 24).or_insert((0, at));
            e.0 += 1;
        };
        tally(&CACHED_BY);
        if now_bound {
            CACHED_N[4].fetch_add(1, Relaxed);
            // (Round 28A) Read by a sized range, or only by a root view's tail.
            let by = cached_read_by(v, i, at);
            CACHED_K[by].fetch_add(1, Relaxed);
            let who = ASKER_TL.with(std::cell::Cell::get).map_or(("the submission's asking ahead (or buffer_writes)", 0), |l| (l.file(), l.line()));
            *BY_ASKER.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).entry((who.0, who.1, by)).or_insert(0) += 1;
            if by == 2 {
                tally(&CACHED_BY_GPU);
                if cached_probe() {
                    crate::lockmeter::probe_also(at & !4095, 4096);
                }
            }
        } else {
            CACHED_N[5].fetch_add(1, Relaxed);
            if v.pend[i].swap(1, Relaxed) != 0 {
                CACHED_N[7].fetch_add(1, Relaxed);
            }
        }
    }
}

/// (Round 26, every 5 s) The cached verify's line.
fn cached_line() {
    if cached_mode() == 0 {
        return;
    }
    static LAST: AtomicU64 = AtomicU64::new(0);
    let frame = crate::frame::current();
    let frames = frame.saturating_sub(LAST.swap(frame, Relaxed)).max(1) as f64;
    // (Round 28A) Mode 1's own line (the verify's counters hold only what other askings find).
    if cached_mode() == 2 {
        cached_on_line(frames);
        ring_bytes_line(frames);
        return;
    }
    let n: [u64; CN] = std::array::from_fn(|k| CACHED_N[k].swap(0, Relaxed));
    let most = |m: &ByMap| -> String {
        let mut by: Vec<(usize, (u64, usize))> = m.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default().into_iter().collect();
        by.sort_unstable_by(|a, b| b.1.0.cmp(&a.1.0));
        let v: Vec<String> = by.iter().take(8).map(|(k, (c, at))| format!("{:#x}+16 MiB x{c} (e.g. {at:#x})", k << 24)).collect();
        if v.is_empty() { "none".to_string() } else { v.join(", ") }
    };
    let f = |k: usize| n[k] as f64 / frames;
    let kk: [f64; 6] = std::array::from_fn(|k| CACHED_K[k].swap(0, Relaxed) as f64 / frames);
    ring_bytes_line(frames);
    tracing::info!(
        "told cached GPU memory (round 28A), the GPU-relevant unknown pages a frame by how the lists read them (Shadow::refresh, this frame or the one before): found now: in a SIZED range {:.1}, only in a root view's tail (no size: to the buffer's end) {:.1}, neither {:.1}; held later: sized {:.1}, tail only {:.1}, neither {:.1}; found now by the asking's caller (sized/tail/neither): {}",
        kk[2], kk[1], kk[0], kk[5], kk[4], kk[3],
        {
            let mut v: Vec<((&str, u32, usize), u64)> = BY_ASKER.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default().into_iter().collect();
            v.sort_unstable_by(|a, b| b.1.cmp(&a.1));
            let names = ["neither", "tail", "SIZED"];
            let w: Vec<String> = v.iter().take(10).map(|((f, l, k), n)| format!("{f}:{l} {} {:.1}", names[*k], *n as f64 / frames)).collect();
            if w.is_empty() { "none".to_string() } else { w.join(", ") }
        }
    );
    tracing::info!(
        "told cached GPU memory (VICTORY_TOLD_CACHED, round 26; round 28A), per frame over {frames:.0} frames: 4 KiB pages the kernel found written {:.1}: written by our own writers since their last look {:.1}, by the title's hooked writers {:.1}, first looks {:.1}, UNKNOWN {:.1}: GPU-relevant (a refresh's own range held it at the asking that found it) {:.1}, CPU-side (between the ranges the card reads: the asking is joined over 64 KiB blocks and 8 MiB gaps) {:.1}, of which held by a later refresh before written again (GPU-relevant, late) {:.1}, written again unread {:.1}; GPU-RELEVANT UNKNOWN {:.1} (0 is the goal); pages held by refreshes {:.1}; probe {}; unknown by 16 MiB: {}; GPU-relevant unknown by 16 MiB: {}",
        f(0), f(1), f(8), f(2), f(3), f(4), f(5), f(6), f(7), f(4) + f(6), f(9),
        if cached_probe() { "on: F23 probe lines (GPU-relevant pages only)" } else { "off (VICTORY_TOLD_CACHED_PROBE=1 names them)" },
        most(&CACHED_BY),
        most(&CACHED_BY_GPU)
    );
}

// ---- (Round 28A) `VICTORY_TOLD_CACHED=1`: the title's cached GPU memory journal-fed. Live once the pool's mode is `1`
// and the allocations are registered (`cached_drain`): the readers ask nothing of the kernel there (`told::with_fed`
// holds the allocations, so `ledger::outside` and `ledger::untracked` leave them to the journal); what is told is noted
// at each drain: our own writers (`ledger::ours`, held a drain more), the title's hooked writers that land there
// (`ledger::told_src`: an allocation held `hold()` drains, a tell at the write a drain more, one after its bytes once).
// A page nobody tells is never noted, so never taken again: the CPU-side pages (between and beside what the lists
// read, the verify's 90 %) cost nothing. The net (`VICTORY_TOLD_CACHED_NET_MB` a frame, default 16; `0` off) asks the
// kernel about the allocations in turn, notes what it finds (a repair) and judges it: a page told since its last look
// is covered; one a sized range of the lists read since its last look and nobody told is a MISS (counted, sampled,
// probed; the first fails the class closed unless `VICTORY_TOLD_CACHED_FAIL=0`), the rest is CPU-side.

static CACHED_LIVE: AtomicBool = AtomicBool::new(false);
/// Failed closed (the net's first miss): never on again.
static CACHED_FAILED: AtomicBool = AtomicBool::new(false);

#[inline]
pub(super) fn cached_live() -> bool {
    CACHED_LIVE.load(Relaxed)
}

/// The allocations while live (the journal-fed set's pieces).
pub(super) fn cached_pieces() -> Vec<(usize, usize)> {
    if !cached_live() {
        return Vec::new();
    }
    cached_allocations()
}

fn cached_allocations() -> Vec<(usize, usize)> {
    (0..GPU_CACHED_N.load(Relaxed).min(GPU_CACHED_MOST))
        .map(|i| (GPU_CACHED[i][0].load(Relaxed), GPU_CACHED[i][1].load(Relaxed)))
        .filter(|r| r.0 < r.1)
        .collect()
}

/// Tells since the drain before: (start, end, drains held after the first note).
static CACHED_TELLS: Mutex<Vec<(usize, usize, u8)>> = Mutex::new(Vec::new());
/// Held tells: (the runs, drains left).
static CACHED_HELD: Mutex<Vec<(Vec<(usize, usize)>, u8)>> = Mutex::new(Vec::new());
/// Mode 1's counters since the line.
const M1_OURS: usize = 0;
const M1_OURS_KB: usize = 1;
const M1_HOOK: usize = 2;
const M1_HOOK_KB: usize = 3;
const M1_NOTED: usize = 4;
const M1_HELD: usize = 5;
const M1_NET_ASKINGS: usize = 6;
const M1_NET_MB16: usize = 7;
const M1_NET_FOUND: usize = 8;
const M1_NET_COVERED: usize = 9;
const M1_NET_MISS: usize = 10;
const M1_NET_TAIL: usize = 11;
const M1_NET_CPU: usize = 12;
const M1_NET_FIRST: usize = 13;
const M1N: usize = 14;
static M1: [AtomicU64; M1N] = [const { AtomicU64::new(0) }; M1N];
/// The net's misses since the start (the discovery line's "their finds").
static M1_MISSES_ALL: AtomicU64 = AtomicU64::new(0);
/// The first misses (address, frame), for the line.
static M1_SAMPLES: Mutex<Vec<(usize, u64)>> = Mutex::new(Vec::new());
thread_local! {
    /// (The net) This thread's kernel asking is the net's: its finds are judged by what the lists read since.
    static NET_TL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// (Mode 1, live) `[at, at + len)` told: noted at the next drain and held `hold` drains more.
fn cached_tell(at: usize, len: usize, hold: u8, ours: bool) {
    if !cached_live() || len == 0 {
        return;
    }
    let end = at.saturating_add(len);
    let mut t = CACHED_TELLS.lock().unwrap_or_else(|e| e.into_inner());
    for i in 0..GPU_CACHED_N.load(Relaxed).min(GPU_CACHED_MOST) {
        let (a, b) = (GPU_CACHED[i][0].load(Relaxed), GPU_CACHED[i][1].load(Relaxed));
        let (p, q) = (at.max(a), end.min(b));
        if p < q {
            t.push((p, q, hold));
            let (n, kb) = if ours { (M1_OURS, M1_OURS_KB) } else { (M1_HOOK, M1_HOOK_KB) };
            M1[n].fetch_add(1, Relaxed);
            M1[kb].fetch_add(((q - p) >> 10) as u64, Relaxed);
        }
    }
}

fn net_mb() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| std::env::var("VICTORY_TOLD_CACHED_NET_MB").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(16).min(1024))
}

fn fail_closed() -> bool {
    static F: OnceLock<bool> = OnceLock::new();
    *F.get_or_init(|| std::env::var("VICTORY_TOLD_CACHED_FAIL").map_or(true, |v| v.trim() != "0"))
}

/// (`ledger::drain`, every drain) Mode 1: on or off (fail closed), the tells into the journal, and the net once a frame.
pub(super) fn cached_drain(pool_on: bool) {
    if cached_mode() != 2 {
        return;
    }
    let allocations = cached_allocations();
    let want = pool_on && !allocations.is_empty() && !CACHED_FAILED.load(Relaxed);
    let was = CACHED_LIVE.load(Relaxed);
    if want && !was {
        let began = std::time::Instant::now();
        // The mode first (what is told from here on is noted), then one asking about all of it: what was written
        // since its last asking, noted as any asking's.
        CACHED_LIVE.store(true, SeqCst);
        super::told::fed_changed();
        let mut found = 0;
        super::told::with_cause(super::told::CAUSE_ON, || {
            for &(a, b) in &allocations {
                found += crate::watch::ask_kernel_noting(a / BLOCK, b.div_ceil(BLOCK));
            }
        });
        tracing::info!(
            allocations = allocations.len(),
            mib = allocations.iter().map(|r| (r.1 - r.0) >> 20).sum::<usize>(),
            pages_found = found,
            ms = format_args!("{:.2}", began.elapsed().as_secs_f64() * 1e3),
            net_mb_a_frame = net_mb(),
            fail_closed = fail_closed(),
            "told cached GPU memory: ON (VICTORY_TOLD_CACHED=1, round 28A): journal-fed, not asked of the kernel by its readers; \
             noted: our own writers' tells and the title's hooked writers' that land there; the pages nobody tells (CPU-side) \
             are never taken again; the net asks the kernel about the allocations in turn and fails the class closed at its \
             first miss (a page a sized range read since its last look, written untold)"
        );
    } else if !want && was {
        CACHED_LIVE.store(false, SeqCst);
        super::told::fed_changed();
        CACHED_HELD.lock().unwrap_or_else(|e| e.into_inner()).clear();
        CACHED_TELLS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        tracing::warn!(failed = CACHED_FAILED.load(Relaxed), "told cached GPU memory: OFF (VICTORY_TOLD_CACHED=1, round 28A): asked of the kernel again (the old path)");
    }
    if !CACHED_LIVE.load(Relaxed) {
        return;
    }
    // The tells into the journal, with what is held.
    let fresh = std::mem::take(&mut *CACHED_TELLS.lock().unwrap_or_else(|e| e.into_inner()));
    let mut runs: Vec<(usize, usize)> = fresh.iter().map(|r| (r.0, r.1)).collect();
    {
        let mut held = CACHED_HELD.lock().unwrap_or_else(|e| e.into_inner());
        let mut held_parts = 0u64;
        for (h, left) in held.iter_mut() {
            runs.extend_from_slice(h);
            held_parts += h.iter().map(|r| (r.1 - r.0).div_ceil(4096) as u64).sum::<u64>();
            *left -= 1;
        }
        held.retain(|h| h.1 > 0);
        for k in 1..=u8::MAX {
            let these: Vec<(usize, usize)> = fresh.iter().filter(|r| r.2 == k).map(|r| (r.0, r.1)).collect();
            if !these.is_empty() {
                held.push((these, k));
            }
            if !fresh.iter().any(|r| r.2 > k) {
                break;
            }
        }
        M1[M1_HELD].fetch_add(held_parts, Relaxed);
    }
    let mut pages: Vec<(usize, u16)> = Vec::with_capacity(runs.len() * 2);
    for (a, b) in runs {
        let (first, last) = (a / 4096, b.div_ceil(4096));
        let mut part = first;
        while part < last {
            let block = part * 4096 / BLOCK;
            let block_end = ((block + 1) * BLOCK / 4096).min(last);
            let mut mask = 0u16;
            for p in part..block_end {
                mask |= 1 << (p * 4096 % BLOCK / 4096);
            }
            pages.push((block, mask));
            part = block_end;
        }
    }
    pages.sort_unstable_by_key(|p| p.0);
    pages.dedup_by(|later, kept| {
        if later.0 == kept.0 {
            kept.1 |= later.1;
            true
        } else {
            false
        }
    });
    M1[M1_NOTED].fetch_add(pages.iter().map(|p| u64::from(p.1.count_ones())).sum(), Relaxed);
    crate::watch::note_told(&pages);
    // The net, once a frame: the next `net_mb()` MiB of the allocations, asked and noted (a repair), judged.
    static NET_FRAME: AtomicU64 = AtomicU64::new(0);
    static NET_AT: AtomicUsize = AtomicUsize::new(0);
    let frame = crate::frame::current();
    if net_mb() == 0 || NET_FRAME.swap(frame, Relaxed) == frame {
        return;
    }
    let total: usize = allocations.iter().map(|r| r.1 - r.0).sum();
    let mut left = (net_mb() << 20).min(total);
    let mut at = NET_AT.load(Relaxed) % total.max(1);
    NET_TL.with(|n| n.set(true));
    super::told::with_cause(super::told::CAUSE_NET, || {
        while left > 0 {
            // `at` as an offset into the allocations laid end to end.
            let mut off = at;
            let Some(&(a, b)) = allocations.iter().find(|r| {
                if off < r.1 - r.0 {
                    true
                } else {
                    off -= r.1 - r.0;
                    false
                }
            }) else {
                break;
            };
            let from = (a + off) / BLOCK * BLOCK;
            let to = (from + left).min(b).next_multiple_of(BLOCK).min(b.next_multiple_of(BLOCK));
            if from >= to {
                break;
            }
            M1[M1_NET_ASKINGS].fetch_add(1, Relaxed);
            M1[M1_NET_MB16].fetch_add(((to - from) / BLOCK) as u64, Relaxed);
            let _ = crate::watch::ask_kernel_noting_or_refused(from / BLOCK, to / BLOCK);
            let done = (to - from).min(left);
            left -= done;
            at = (at + (to - (a + off)).max(BLOCK)) % total.max(1);
        }
    });
    NET_TL.with(|n| n.set(false));
    NET_AT.store(at, Relaxed);
}

/// (`cached_found`, the net's asking) The page `(v, i)` found unknown by the net: a sized range read it since its last
/// look (a MISS), or only a root view's tail lately, or neither (CPU-side). Its last look's frame is kept in `bound`.
fn cached_net_judge(v: &CachedV, i: usize, at: usize, unknown: bool) {
    let frame = crate::frame::current() as u32;
    let last = v.bound[i].swap(frame, Relaxed);
    M1[M1_NET_FOUND].fetch_add(1, Relaxed);
    if !unknown {
        M1[M1_NET_COVERED].fetch_add(1, Relaxed);
        return;
    }
    let sized = v.sized[i].load(Relaxed);
    if last == 0 {
        M1[M1_NET_FIRST].fetch_add(1, Relaxed);
    } else if sized != 0 && sized >= last {
        M1[M1_NET_MISS].fetch_add(1, Relaxed);
        M1_MISSES_ALL.fetch_add(1, Relaxed);
        let mut s = M1_SAMPLES.lock().unwrap_or_else(|e| e.into_inner());
        if s.len() < 8 {
            s.push((at, crate::frame::current()));
        }
        drop(s);
        if cached_probe() {
            crate::lockmeter::probe_also(at & !4095, 4096);
        }
        if fail_closed() && !CACHED_FAILED.swap(true, Relaxed) {
            tracing::warn!(
                page = format_args!("{at:#x}"),
                "told cached GPU memory (VICTORY_TOLD_CACHED=1, round 28A): the net found a page a sized range read since its \
                 last look written with no tell: FAILED CLOSED, the class goes back to the old path at the next drain \
                 (VICTORY_TOLD_CACHED_FAIL=0 keeps it on, the net repairing)"
            );
        }
    } else if cached_read_by(v, i, at) == 1 {
        M1[M1_NET_TAIL].fetch_add(1, Relaxed);
    } else {
        M1[M1_NET_CPU].fetch_add(1, Relaxed);
    }
}

/// (Round 28A) The net's misses since the start, and whether mode 1 is live (the discovery line).
pub(super) fn cached_net_misses() -> (u64, bool) {
    (M1_MISSES_ALL.load(Relaxed), cached_live())
}

/// (Round 28A, every 5 s, mode 1) Its line.
fn cached_on_line(frames: f64) {
    let n: [u64; M1N] = std::array::from_fn(|k| M1[k].swap(0, Relaxed));
    let f = |k: usize| n[k] as f64 / frames;
    let samples: Vec<String> = std::mem::take(&mut *M1_SAMPLES.lock().unwrap_or_else(|e| e.into_inner()))
        .into_iter()
        .map(|(at, frame)| format!("{at:#x} (frame {frame})"))
        .collect();
    tracing::info!(
        "told cached GPU memory (VICTORY_TOLD_CACHED=1, round 28A), per frame over {frames:.0} frames: {}; tells noted: ours {:.1} ({:.1} KiB), the title's hooked writers {:.1} ({:.1} KiB); 4 KiB parts noted {:.1} (held parts {:.1}); the readers' kernel askings 0 by design; the net (the nets, not discovery): {:.1} askings, {:.1} MiB, pages found {:.1}: told since their last look {:.1}, first looks {:.1}, CPU-side {:.1}, only a root view's tail read them {:.1}, MISSES {:.2} (a sized range read them since their last look; 0 is the goal; {} since the start){}",
        if cached_live() { "on" } else if CACHED_FAILED.load(Relaxed) { "FAILED CLOSED (the old path)" } else { "not on yet" },
        f(M1_OURS),
        f(M1_OURS_KB),
        f(M1_HOOK),
        f(M1_HOOK_KB),
        f(M1_NOTED),
        f(M1_HELD),
        f(M1_NET_ASKINGS),
        f(M1_NET_MB16) / 16.0,
        f(M1_NET_FOUND),
        f(M1_NET_COVERED),
        f(M1_NET_FIRST),
        f(M1_NET_CPU),
        f(M1_NET_TAIL),
        f(M1_NET_MISS),
        M1_MISSES_ALL.load(Relaxed),
        if samples.is_empty() { String::new() } else { format!("; first misses {}", samples.join(", ")) }
    );
}

fn gpu_cached_contains(at: usize) -> bool {
    (0..GPU_CACHED_N.load(Relaxed).min(GPU_CACHED_MOST)).any(|i| (GPU_CACHED[i][0].load(Relaxed)..GPU_CACHED[i][1].load(Relaxed)).contains(&at))
}
const BUCKETS: usize = 4096;
const BUCKET_SHIFT: u32 = 24;
static WHERE: [[[AtomicU32; BUCKETS]; 3]; 2] = [const { [const { [const { AtomicU32::new(0) }; BUCKETS] }; 3] }; 2];
static WHERE_CLASS: [[[AtomicU64; NCL]; 6]; 2] = [const { [const { [const { AtomicU64::new(0) }; NCL] }; 6] }; 2];
/// (Round 18) Kernel askings and their 64 KiB blocks, per mode, class and cause (`told::CAUSES`).
const NCAUSE: usize = 7;
static WHERE_CAUSE: [[[[AtomicU64; 2]; NCAUSE]; NCL]; 2] = [const { [const { [const { [const { AtomicU64::new(0) }; 2] }; NCAUSE] }; NCL] }; 2];

/// The class of title memory at `at`.
pub(super) fn class_of(at: usize) -> usize {
    // (Round 10) The told classes' regions first, where they are registered.
    if let Some(c) = super::told::class_at(at) {
        return 5 + c;
    }
    let pool = if super::count() > 0 { super::range(0) } else { (0, 0) };
    if (pool.0..pool.1).contains(&at) {
        0
    } else if exempt_contains(at) {
        1
    } else if bounds().is_some_and(|(a, b)| (a..b).contains(&at)) {
        // In D or E and not exempt now: a hole (the fixed region, entries 4 and 5), or all of them while off.
        2
    } else if pool.0 != 0 && (pool.0.saturating_sub(32 << 20)..pool.0).contains(&at) {
        3
    } else if gpu_cached_contains(at) {
        9
    } else {
        4
    }
}

/// (Round 12) Whether the where-meter counts: opt-in (`VICTORY_DISCOVERY_LEFT=1`), and always under the umbrella.
/// One load once known.
#[inline]
fn where_on() -> bool {
    static ON: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);
    match ON.load(Relaxed) {
        0 => false,
        1 => true,
        _ => {
            // (Round 14) And always under the umbrella: its "discovery left" line needs it.
            let on = std::env::var_os("VICTORY_DISCOVERY_LEFT").is_some_and(|v| v == "1") || super::native_asked();
            ON.store(u8::from(on), Relaxed);
            on
        }
    }
}

/// (Round 18, `ledger::asked_kernel`) A kernel asking of `blocks` 64 KiB blocks at `at`, for `cause`.
#[inline]
pub(crate) fn count_cause(at: usize, blocks: u64, cause: usize) {
    if !where_on() || cause >= NCAUSE {
        return;
    }
    let c = &WHERE_CAUSE[usize::from(on())][class_of(at)][cause];
    c[0].fetch_add(1, Relaxed);
    c[1].fetch_add(blocks, Relaxed);
}

/// `n` of `kind` at `at` (from `crate::watch`: the fault handler, `protect`, the kernel's asking).
#[inline]
pub(crate) fn count_where(kind: usize, at: usize, n: u64) {
    // (Round 12) Opt-in: `VICTORY_DISCOVERY_LEFT=1`. Otherwise one load, on every fault, asking and protection.
    if !where_on() {
        return;
    }
    let mode = usize::from(on());
    if kind < 3 {
        WHERE[mode][kind][(at >> BUCKET_SHIFT).min(BUCKETS - 1)].fetch_add(n as u32, Relaxed);
    }
    WHERE_CLASS[mode][kind][class_of(at)].fetch_add(n, Relaxed);
}

/// One line for each mode that had any: per frame by class, and the 8 busiest 16 MiB.
fn where_lines() {
    // (Round 26) The cached verify's line.
    cached_line();
    // (Round 28A) The title's hooked tells into the views (ring entry 0) and entry 0's faults in the views' verify.
    {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let frame = crate::frame::current();
        let frames = frame.saturating_sub(LAST.swap(frame, Relaxed)).max(1) as f64;
        super::told::entry0_line(frames);
    }
    for mode in 0..2 {
        let frames = FRAMES_W[mode].load(Relaxed).max(1) as f64;
        let c: [[u64; NCL]; 6] = std::array::from_fn(|k| std::array::from_fn(|x| WHERE_CLASS[mode][k][x].swap(0, Relaxed)));
        // (Round 18) By cause too (taken here for both modes; the umbrella's line prints mode 1's).
        let by_cause: [[[u64; 2]; NCAUSE]; NCL] =
            std::array::from_fn(|x| std::array::from_fn(|k| std::array::from_fn(|i| WHERE_CAUSE[mode][x][k][i].swap(0, Relaxed))));
        let mut buckets: Vec<(usize, [u64; 3])> = (0..BUCKETS)
            .filter_map(|b| {
                let v: [u64; 3] = std::array::from_fn(|k| WHERE[mode][k][b].swap(0, Relaxed) as u64);
                (v.iter().sum::<u64>() != 0).then_some((b, v))
            })
            .collect();
        if c.iter().flatten().sum::<u64>() == 0 {
            continue;
        }
        buckets.sort_unstable_by(|a, b| (b.1[0] + b.1[1] + b.1[2] / 16).cmp(&(a.1[0] + a.1[1] + a.1[2] / 16)));
        let per = |v: u64| v as f64 / frames;
        let classes: Vec<String> = (0..NCL)
            .filter(|&x| c[W_FAULTS][x] + c[W_READ_ONLY][x] + c[W_KERNEL][x] != 0)
            .map(|x| format!("{} {:.0}/{:.0}/{:.1}", CLASSES[x], per(c[W_FAULTS][x]), per(c[W_READ_ONLY][x]), per(c[W_KERNEL][x]) / 16.0))
            .collect();
        // (Round 10) Discovery left: one number each, then by class.
        let total = |k: usize| c[k].iter().sum::<u64>();
        let left: Vec<String> = (0..NCL)
            .filter(|&x| (0..4).any(|k| c[k][x] != 0))
            .map(|x| {
                format!(
                    "{} {:.1} askings / {:.1} MiB / {:.1} faults / {:.1} blocks",
                    CLASSES[x],
                    per(c[W_ASKINGS][x]),
                    per(c[W_KERNEL][x]) / 16.0,
                    per(c[W_FAULTS][x]),
                    per(c[W_READ_ONLY][x])
                )
            })
            .collect();
        // (Round 14) The umbrella's line: per told class, what discovery is left with it on, against the nets'.
        if super::native_asked() && mode == 1 {
            native_left(&c, &by_cause, frames);
        }
        tracing::info!(
            "discovery left (D and E's mode {mode}), per frame: {:.1} kernel askings, {:.1} MiB asked, {:.1} title write faults,              {:.1} blocks made read-only (guard waits: the host's asking line); by class: {}",
            per(total(W_ASKINGS)),
            per(total(W_KERNEL)) / 16.0,
            per(total(W_FAULTS)),
            per(total(W_READ_ONLY)),
            if left.is_empty() { "none".to_string() } else { left.join("; ") }
        );
        let most: Vec<String> = buckets
            .iter()
            .take(8)
            .map(|&(b, v)| {
                let at = b << BUCKET_SHIFT;
                let mut kinds: Vec<&str> = (0..16).map(|i| CLASSES[class_of(at + (i << 20))]).collect();
                kinds.dedup();
                format!("{at:#x}+16 MiB ({}) {:.0}/{:.0}/{:.1}", kinds.join(", "), per(v[0]), per(v[1]), per(v[2]) / 16.0)
            })
            .collect();
        tracing::info!(
            "ledger wide mode {mode} (0 off, 1 on): where the old path still works, per frame (title write faults / blocks \
             made read-only / MiB asked of the kernel): {}; the busiest: {}",
            classes.join(", "),
            most.join("; ")
        );
    }
}

/// (Round 14, `VICTORY_NATIVE_UPLOADS`) "discovery left": per class, the kernel askings, MiB asked, title write
/// faults and blocks made read-only a frame that still happen with the told modes on (D and E's mode 1), with what
/// the nets and the told askings account for. The goal is 0 outside the nets.
fn native_left(c: &[[u64; NCL]; 6], by_cause: &[[[u64; 2]; NCAUSE]; NCL], frames: f64) {
    use super::told::{CAUSE_NET, CAUSE_OLD, CAUSE_RETAINED, CAUSE_SWEEP, CAUSES};
    let per = |v: u64| v as f64 / frames;
    let class = |xs: &[usize]| -> [u64; 6] { std::array::from_fn(|k| xs.iter().map(|&x| c[k][x]).sum()) };
    // (Round 18) Per class, the askings by cause: the readers' (the old path) are discovery left; the told blocks' and
    // closed windows' are asked because told; the net's and the sweep's are the nets.
    let cause = |xs: &[usize], k: usize| -> [u64; 2] { std::array::from_fn(|i| xs.iter().map(|&x| by_cause[x][k][i]).sum()) };
    let netted = |k: usize| k == CAUSE_NET || k == CAUSE_SWEEP;
    let outside = |k: usize| k == CAUSE_OLD || k == CAUSE_RETAINED;
    let causes = |xs: &[usize]| -> String {
        let v: Vec<String> = (0..NCAUSE)
            .filter_map(|k| {
                let n = cause(xs, k);
                (n[0] != 0).then(|| format!("{} {:.1} ({:.1} MiB)", CAUSES[k], per(n[0]), per(n[1]) / 16.0))
            })
            .collect();
        if v.is_empty() { "none".to_string() } else { v.join(", ") }
    };
    // The nets since the last line: the ledger's compare net (pool, D and E), the descriptors' 1 Hz net.
    let net_mib = super::NET_BYTES_ALL.swap(0, Relaxed) as f64 / (1 << 20) as f64 / frames;
    let fed = super::told::native_fed();
    let say = |name: &str, xs: &[usize], nets: String| {
        let v = class(xs);
        let asked = v[W_ASKINGS] != 0;
        format!(
            "{name}: {:.1} kernel askings / {:.1} MiB asked / {:.1} 4 KiB pages found written (round 18b: our own writers \
             wrote {:.1} pages there) / {:.1} guard faults / {:.1} blocks made read-only{}{nets}",
            per(v[W_ASKINGS]),
            per(v[W_KERNEL]) / 16.0,
            per(v[W_FOUND]),
            per(v[W_OURS]),
            per(v[W_FAULTS]),
            per(v[W_READ_ONLY]),
            if asked { format!(" (askings by cause: {})", causes(xs)) } else { String::new() },
        )
    };
    // (Round 18) The goal at a glance: discovery outside the nets, 0 when every class is told. The D/E holes are the
    // old path by design and said apart.
    let all: Vec<usize> = (0..NCL).collect();
    let out_ask: [u64; 2] = (0..NCAUSE).filter(|&k| outside(k)).fold([0, 0], |a, k| {
        let n = cause(&all, k);
        [a[0] + n[0], a[1] + n[1]]
    });
    let not_holes: Vec<usize> = (0..NCL).filter(|&x| x != 2).collect();
    let faults = class(&not_holes);
    let by_class: Vec<String> = [("wc", &[6usize][..]), ("own", &[5][..]), ("cached GPU memory", &[9][..]), ("pool", &[0][..]), ("D/E", &[1][..]), ("views", &[7][..]), ("descriptors", &[8][..]), ("elsewhere", &[3, 4][..])]
        .iter()
        .filter_map(|&(name, xs)| {
            let n = (0..NCAUSE).filter(|&k| outside(k)).fold(0, |a, k| a + cause(xs, k)[0]);
            let f = class(xs)[W_FAULTS];
            (n + f != 0).then(|| format!("{name} {:.1} askings / {:.1} faults", per(n), per(f)))
        })
        .collect();
    let nets: [u64; 2] = (0..NCAUSE).filter(|&k| netted(k)).fold([0, 0], |a, k| {
        let n = cause(&all, k);
        [a[0] + n[0], a[1] + n[1]]
    });
    let told_asked: [u64; 2] = (0..NCAUSE).filter(|&k| !netted(k) && !outside(k)).fold([0, 0], |a, k| {
        let n = cause(&all, k);
        [a[0] + n[0], a[1] + n[1]]
    });
    let goal = format!(
        "GOAL 0 outside the nets: now {:.1} kernel askings ({:.1} MiB) and {:.1} guard faults / {:.1} blocks made read-only \
         outside the nets [{}]; D/E holes (the old path by design) {:.1} faults; asked because told {:.1} ({:.1} MiB); the nets \
         {:.1} ({:.1} MiB)",
        per(out_ask[0]),
        per(out_ask[1]) / 16.0,
        per(faults[W_FAULTS]),
        per(faults[W_READ_ONLY]),
        if by_class.is_empty() { "none: goal met".to_string() } else { by_class.join(", ") },
        per(class(&[2])[W_FAULTS]),
        per(told_asked[0]),
        per(told_asked[1]) / 16.0,
        per(nets[0]),
        per(nets[1]) / 16.0,
    );
    let views = super::told::views_native();
    let parts = [
        goal,
        say("pool", &[0], format!(" (the net compares {net_mib:.2} MiB a frame over pool, D and E)")),
        say("D/E", &[1], String::new()),
        say("D/E holes (the old path by design)", &[2], String::new()),
        say("descriptors", &[8], format!(" (its 1 Hz net reads {:.2} MiB a frame)", fed[4] as f64 / (1 << 20) as f64 / frames)),
        say("wc", &[6], String::new()),
        say("own", &[5], String::new()),
        {
            // (Round 15) The views: told (`VICTORY_TOLD_VIEWS=1`, journal-fed) or guarded, and their net.
            let (on, net) = views;
            say(
                if on { "views (VICTORY_TOLD_VIEWS=1, on: journal-fed)" } else { "views (guarded: VICTORY_TOLD_VIEWS off now, or not asked)" },
                &[7],
                format!(" (its digest net hashes {:.2} MiB a frame, finds {:.3} a frame)", net[0] as f64 / (1 << 20) as f64 / frames, net[1] as f64 / frames),
            )
        },
        say(
            "title GPU memory, cached (xmem 0x22004: the engine's GPU heaps 0 and 4 made by 0x141e1cf60; not a told class)",
            &[9],
            String::new(),
        ),
        say("elsewhere (not a told class)", &[3, 4], String::new()),
    ];
    tracing::info!("discovery left (VICTORY_NATIVE_UPLOADS=1, round 18), per frame with the told modes on: {}", parts.join("; "));
    // (Round 26) The scoreboard: kernel askings (every cause but the nets'), MiB asked, guard faults and blocks made
    // read-only, per class and in all, against the compare-walks (the nets' and the told modes' compares) and the nets'
    // finds. The goal: 0 askings and 0 faults outside the nets, and the nets' finds 0.
    let (wc3_mode, wc3_mib, wc3_found, wc3_net_miss, wc3_v_miss, wc3_ms) = super::told::wc3_score(frames);
    let rows: Vec<(&str, &[usize])> = vec![
        ("wc", &[6usize][..]),
        ("cached GPU memory", &[9usize][..]),
        ("own", &[5usize][..]),
        ("D/E holes", &[2usize][..]),
        ("pool", &[0usize][..]),
        ("D/E", &[1usize][..]),
        ("views", &[7usize][..]),
        ("descriptors", &[8usize][..]),
        ("elsewhere", &[3usize, 4usize][..]),
    ];
    let non_net = |xs: &[usize]| -> [u64; 2] {
        (0..NCAUSE).filter(|&k| !netted(k)).fold([0, 0], |a, k| {
            let n = cause(xs, k);
            [a[0] + n[0], a[1] + n[1]]
        })
    };
    let net_of = |xs: &[usize]| -> [u64; 2] {
        (0..NCAUSE).filter(|&k| netted(k)).fold([0, 0], |a, k| {
            let n = cause(xs, k);
            [a[0] + n[0], a[1] + n[1]]
        })
    };
    let mut total = [0u64; 4];
    let cells: Vec<String> = rows
        .iter()
        .map(|&(name, xs)| {
            let a = non_net(xs);
            let v = class(xs);
            total[0] += a[0];
            total[1] += a[1];
            total[2] += v[W_FAULTS];
            total[3] += v[W_READ_ONLY];
            format!("{name} {:.1}/{:.1}/{:.1}/{:.1}", per(a[0]), per(a[1]) / 16.0, per(v[W_FAULTS]), per(v[W_READ_ONLY]))
        })
        .collect();
    let nets = net_of(&all);
    let walks = [
        ("the ledger net (pool, D, E)", net_mib),
        ("the views' digest", views.1[0] as f64 / (1 << 20) as f64 / frames),
        ("the descriptors' net", fed[4] as f64 / (1 << 20) as f64 / frames),
        (if wc3_mode == 3 { "wc mode 3's compares" } else { "wc mode 3 verify's compares" }, wc3_mib),
    ];
    let walk_all: f64 = walks.iter().map(|w| w.1).sum();
    // (Round 28A) The cached net's misses since the line (`VICTORY_TOLD_CACHED=1`).
    let (cached_all, cached_on) = cached_net_misses();
    static CACHED_SEEN: AtomicU64 = AtomicU64::new(0);
    let cached_miss = cached_all.saturating_sub(CACHED_SEEN.swap(cached_all, Relaxed)) as f64 / frames;
    let met = total[0] == 0 && total[2] == 0 && total[3] == 0 && wc3_net_miss == 0.0 && views.1[1] == 0 && cached_miss == 0.0;
    tracing::info!(
        "discovery (round 26), per frame over {frames:.0} frames, GOAL 0 kernel askings and 0 guard faults outside the nets and          the nets' finds 0 ({}): kernel askings {:.1} ({:.1} MiB asked), guard faults {:.1}, blocks made read-only {:.1}; by class          (askings / MiB / faults / blocks): {}; the nets (not counted above): {:.1} kernel askings ({:.1} MiB), their finds: wc's          misses {:.1}{}, the views' digest {:.3}, cached GPU memory's net misses {cached_miss:.2} (round 28A: mode 1 {}); compare-walks {walk_all:.2} MiB a frame: {}; wc {} (pages its compares found          {wc3_found:.1}){}",
        if met { "met" } else { "not met" },
        per(total[0]),
        per(total[1]) / 16.0,
        per(total[2]),
        per(total[3]),
        cells.join(", "),
        per(nets[0]),
        per(nets[1]) / 16.0,
        wc3_net_miss,
        if wc3_mode == 3 { "" } else { " (mode 3 off: mode 2's own misses are the round-16 lines')" },
        views.1[1] as f64 / frames,
        if cached_on { "on" } else { "off" },
        // (Round 26b) With the told compares' ms (the nets' own ms are in their lines).
        walks.iter().map(|w| if w.0.starts_with("wc mode 3") { format!("{} {:.2} MiB in {wc3_ms:.2} ms on the drain thread", w.0, w.1) } else { format!("{} {:.2}", w.0, w.1) }).collect::<Vec<_>>().join(", "),
        match wc3_mode {
            3 => "mode 3 (VICTORY_TOLD_WC=3)",
            1 => "mode 2 with mode 3's verify (VICTORY_TOLD_WC3=verify)",
            _ => "mode 2 (or off)",
        },
        if wc3_mode == 1 { format!("; mode 3 verify's misses {wc3_v_miss:.1} a frame (0 is the goal)") } else { String::new() },
    );
}

// ---- The check (verify).

/// A sub-buffer entry, for the cursor cross-check.
#[derive(Default)]
struct Entry {
    base: usize,
    lo: usize,
    hi: usize,
    size: usize,
    seen: bool,
    /// Runs told this frame, inside the entry's copy.
    told: Vec<(usize, usize)>,
    skipped: u64,
    /// Since the last line: frames finished, bytes used, used and untold,
    /// skipped (the GPU's).
    frames: u64,
    used: u64,
    untold: u64,
    skipped_all: u64,
}

struct Check {
    lo: usize,
    hi: usize,
    /// Per 4 KiB part from `lo`: the last wide segment that told any of it.
    told: Vec<u64>,
    /// Per 64 KiB block from `lo`: the wide segment number when the journal last
    /// noted it, its last title write fault, whether one came since.
    prev: Vec<u64>,
    fault: Vec<(usize, u64)>,
    faulted: Vec<bool>,
    n: [Counts; 3],
    writers: HashMap<(usize, u64), Writer>,
    /// The last [`LOOK_BACK`] segments: (number, drain, runs).
    recent: VecDeque<(u64, u64, Arc<[(usize, usize)]>)>,
    held: Vec<(Vec<(usize, usize)>, usize)>,
    last: u64,
    entries: [Entry; 6],
}

static CHECK: Mutex<Option<Check>> = Mutex::new(None);
static SEQ_W: AtomicU64 = AtomicU64::new(0);
/// Journal notes of tracked blocks since the last drain: (block, parts, the
/// last wide segment's number then).
static REPORTS: Mutex<Vec<(usize, u16, u64)>> = Mutex::new(Vec::new());

/// (`crate::watch`'s journal, with its lock held) A tracked block is noted.
pub(super) fn report(block: usize, parts: u16) {
    let mut r = REPORTS.lock().unwrap_or_else(|e| e.into_inner());
    if r.len() < 1 << 20 {
        r.push((block, parts, SEQ_W.load(Acquire)));
    }
}

/// At a drain: what it took of the tracked ranges (blocks given, written at
/// the telling, told after the write), as the next wide segment with what is
/// held; then the faults and notes since, and the cursors.
pub(super) fn drain(
    drain_no: u64, submission: bool, mut new: Vec<(usize, usize)>, mut now: Vec<(usize, usize)>, mut after: Vec<(usize, usize)>,
    faults: &[(usize, u64)], sources: &[[u64; 2]; SOURCES],
) {
    let mode = mode_now();
    for (i, s) in sources.iter().enumerate() {
        NW[mode][NW_TOLD + i].fetch_add(s[0], Relaxed);
        NW[mode][NW_TOLD_BYTES + i].fetch_add(s[1], Relaxed);
    }
    NW[mode][NW_DRAINS].fetch_add(1, Relaxed);
    if asked() == ON {
        let began = std::time::Instant::now();
        publish_drain(submission, new, now, after);
        NW[mode][NW_DRAIN_NS].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
        return;
    }
    let mut guard = CHECK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(c) = guard.as_mut() else {
        return;
    };
    join(&mut new, READ_GAP);
    join(&mut now, READ_GAP);
    join(&mut after, READ_GAP);
    let mut fresh: Vec<(usize, usize)> = Vec::with_capacity(new.len() + now.len() + after.len());
    fresh.extend_from_slice(&new);
    fresh.extend_from_slice(&now);
    fresh.extend_from_slice(&after);
    join(&mut fresh, 0);
    let mut segment = fresh.clone();
    for (held, _) in &c.held {
        segment.extend_from_slice(held);
    }
    join(&mut segment, READ_GAP);
    // As the pool's: blocks given `hold()` submissions' drains, what was written at its telling two,
    // what was told after the write one.
    if submission {
        for (_, left) in &mut c.held {
            *left -= 1;
        }
        c.held.retain(|(_, left)| *left > 0);
    }
    if hold() > 1 && !new.is_empty() {
        c.held.push((new, hold() - 1));
    }
    if !now.is_empty() {
        c.held.push((now, 1));
    }
    let last = c.last;
    if !segment.is_empty() {
        let seq = SEQ_W.fetch_add(1, AcqRel) + 1;
        for &(a, b) in &segment {
            let (a, b) = (a.max(c.lo), b.min(c.hi));
            if a < b {
                for part in (a - c.lo) / PART..=(b - 1 - c.lo) / PART {
                    c.told[part] = seq;
                }
            }
        }
        c.recent.push_back((seq, drain_no, segment.into()));
        while c.recent.len() > LOOK_BACK as usize {
            c.recent.pop_front();
        }
    }
    c.last = SEQ_W.load(Acquire);
    check_faults(c, drain_no, last, faults);
    check_reports(c);
    check_cursors(c, &fresh);
}

fn check_faults(c: &mut Check, drain: u64, last: u64, faults: &[(usize, u64)]) {
    for &(at, info) in faults {
        let Some(region) = region_of(at) else {
            continue;
        };
        if !(c.lo..c.hi).contains(&at) {
            continue;
        }
        let b = (at - c.lo) / BLOCK;
        let n = &mut c.n[region];
        n.faults += 1;
        c.fault[b] = (at, info);
        c.faulted[b] = true;
        if c.recent.iter().filter(|(s, _, _)| *s > last).any(|(_, _, runs)| contains_run(runs, at)) {
            c.n[region].faults_covered += 1;
            continue;
        }
        let late = c.recent.iter().rev().find(|(s, _, runs)| *s <= last && contains_run(runs, at)).map(|&(_, d, _)| drain.saturating_sub(d).max(1));
        let class = if bookkeeping(info) {
            KNOWN
        } else if late.is_some() {
            LATE
        } else {
            NEVER
        };
        let n = &mut c.n[region];
        n.faults_missed[class] += 1;
        if class == LATE {
            n.faults_late[late_bucket(late.unwrap_or(1))] += 1;
        }
        tally(c, region, info, class, late);
    }
}

fn contains_run(runs: &[(usize, usize)], at: usize) -> bool {
    super::contains(runs, at)
}

fn tally(c: &mut Check, region: usize, writer: u64, class: usize, late: Option<u64>) {
    let w = c.writers.entry((region, writer & !FAULT)).or_default();
    w.count += 1;
    w.class[class] += 1;
    if let Some(late) = late
        && w.late.len() < 256
    {
        w.late.push(late);
    }
}

fn check_reports(c: &mut Check) {
    let reports = std::mem::take(&mut *REPORTS.lock().unwrap_or_else(|e| e.into_inner()));
    for (block, parts, stamp) in reports {
        let start = block * BLOCK;
        let Some(b) = start.checked_sub(c.lo).map(|o| o / BLOCK).filter(|&b| b < c.prev.len()) else {
            continue;
        };
        let prev = c.prev[b];
        let faulted = std::mem::take(&mut c.faulted[b]);
        let (fault_at, writer) = c.fault[b];
        let first = (start - c.lo) / PART;
        let units: Vec<(usize, usize)> = if parts == WHOLE {
            vec![(first, (first + BLOCK / PART).min(c.told.len()))]
        } else {
            (0..BLOCK / PART).filter(|k| parts >> k & 1 != 0).map(|k| (first + k, (first + k + 1).min(c.told.len()))).collect()
        };
        // The block's region: its fault's, or its first tracked part's.
        let region = if faulted { region_of(fault_at) } else { None }.or_else(|| (0..BLOCK / PART).find_map(|k| region_of(start + k * PART)));
        let Some(region) = region else {
            c.prev[b] = stamp;
            continue;
        };
        if parts == WHOLE {
            c.n[region].whole += 1;
        }
        for (p0, p1) in units {
            if p0 >= p1 {
                continue;
            }
            c.n[region].units += 1;
            let newest = c.told[p0..p1].iter().copied().max().unwrap_or(0);
            if newest > prev {
                c.n[region].covered += 1;
                continue;
            }
            if !faulted && stamp == prev {
                c.n[region].renoted += 1;
                continue;
            }
            let writer = if faulted { writer } else { 0 };
            if faulted {
                c.n[region].missed_faulted += 1;
            }
            let early = (newest != 0).then(|| prev + 1 - newest);
            let class = if bookkeeping(writer) {
                KNOWN
            } else if early.is_some() {
                LATE
            } else {
                NEVER
            };
            c.n[region].missed[class] += 1;
            if class == LATE {
                if early == Some(1) {
                    c.n[region].late_one += 1;
                } else {
                    c.n[region].late_more += 1;
                }
            }
            tally(c, region, writer, class, early);
        }
        c.prev[b] = stamp;
    }
}

/// The bytes of `used` (sorted, apart) that no run of `told` (sorted, apart) covers.
fn uncovered(used: &[(usize, usize)], told: &[(usize, usize)]) -> u64 {
    let mut left = 0u64;
    for &(a, b) in used {
        let mut at = a;
        let i = told.partition_point(|r| r.1 <= a);
        for &(x, y) in &told[i..] {
            if x >= b {
                break;
            }
            if x > at {
                left += (x - at) as u64;
            }
            at = at.max(y);
            if at >= b {
                break;
            }
        }
        if at < b {
            left += (b - at) as u64;
        }
    }
    left
}

/// Each entry's used span this frame (`[base, base+lo) ∪ [base+hi, base+size)`)
/// against what was told of it since its frame began; a frame is over when its
/// copy changes or its cursor goes back.
fn check_cursors(c: &mut Check, fresh: &[(usize, usize)]) {
    let Some(f) = FOUND.get() else {
        return;
    };
    if f.bases == 0 || f.cursors == 0 || f.sizes == 0 {
        return;
    }
    for (k, e) in c.entries.iter_mut().enumerate() {
        // The flip stores bases and cursors one after the other: read until two looks agree.
        let mut look = (read_u64(f.bases + 8 * k), read_u64(f.cursors + 8 * k));
        for _ in 0..4 {
            let again = (read_u64(f.bases + 8 * k), read_u64(f.cursors + 8 * k));
            if again == look {
                break;
            }
            look = again;
        }
        let (base, cursor) = look;
        let size = read_u32(f.sizes + 4 * k);
        let (lo, hi) = (cursor & 0xffff_ffff, cursor >> 32);
        if base == 0 || size == 0 || hi > size || lo > hi {
            continue;
        }
        let flip = !e.seen || base != e.base || lo < e.lo || hi > e.hi;
        if flip && e.seen {
            let used = [(e.base, e.base + e.lo), (e.base + e.hi, e.base + e.size)];
            let used: Vec<(usize, usize)> = used.into_iter().filter(|r| r.0 < r.1).collect();
            e.frames += 1;
            e.used += used.iter().map(|r| (r.1 - r.0) as u64).sum::<u64>();
            e.untold += uncovered(&used, &e.told);
            e.skipped_all += e.skipped;
        }
        if flip {
            e.told.clear();
            e.skipped = 0;
        }
        (e.base, e.lo, e.hi, e.size, e.seen) = (base, lo, hi, size, true);
        let mine: Vec<(usize, usize)> = fresh.iter().filter(|r| r.0 < base + size && base < r.1).map(|r| (r.0.max(base), r.1.min(base + size))).collect();
        if !mine.is_empty() {
            e.told = merged(&e.told, &mine, 0);
        }
        e.skipped += SKIPPED[k].swap(0, Relaxed);
    }
}

/// The wide verify lines, every five seconds (from the drain): one a region,
/// the missing writers, the cursors.
pub(super) fn lines() {
    where_lines();
    // (Round 20) Before the meter, which takes the frame counts.
    #[cfg(feature = "diagnostics")]
    census_line();
    meter_lines();
    let mut guard = CHECK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(c) = guard.as_mut() else {
        return;
    };
    let n = std::mem::take(&mut c.n);
    for (region, n) in n.iter().enumerate() {
        if n.faults == 0 && n.units == 0 {
            continue;
        }
        let relevant = n.faults_missed[LATE] + n.faults_missed[NEVER];
        tracing::info!(
            "ledger wide verify, region {}, last 5 s (hold {} drains): GPU-relevant misses (b+c): {} of {} faults ({:.2} %); \
             {} old-path written parts ({} whole 64 KiB blocks), {} covered, {} told written again with nothing written since \
             (not checked), {} missed: (a) bookkeeping {}, (b) late fills {} ({} by one segment, {} by more), (c) never told {} \
             [{} with a title write fault in the block since its last note]; {} title write faults, {} covered, {} missed: \
             (a) bookkeeping {}, (b) late fills {} (late by 1 drain: {}, 2: {}, 3: {}, 4: {}, 5-8: {}, 9+: {}), \
             (c) not told in the last {} segments {}",
            REGIONS[region],
            hold(),
            relevant,
            n.faults,
            if n.faults == 0 { 0.0 } else { relevant as f64 * 100.0 / n.faults as f64 },
            n.units,
            n.whole,
            n.covered,
            n.renoted,
            n.missed.iter().sum::<u64>(),
            n.missed[KNOWN],
            n.missed[LATE],
            n.late_one,
            n.late_more,
            n.missed[NEVER],
            n.missed_faulted,
            n.faults,
            n.faults_covered,
            n.faults_missed.iter().sum::<u64>(),
            n.faults_missed[KNOWN],
            n.faults_missed[LATE],
            n.faults_late[0],
            n.faults_late[1],
            n.faults_late[2],
            n.faults_late[3],
            n.faults_late[4],
            n.faults_late[5],
            LOOK_BACK,
            n.faults_missed[NEVER],
        );
    }
    let mut writers: Vec<((usize, u64), Writer)> = std::mem::take(&mut c.writers).into_iter().collect();
    writers.sort_unstable_by(|a, b| b.1.count.cmp(&a.1.count).then(a.0.cmp(&b.0)));
    let top: Vec<String> = writers.iter_mut().take(10).map(|((r, writer), w)| format!("[{}] {}", REGIONS[*r], describe(*writer, w, None))).collect();
    writers.sort_unstable_by(|a, b| b.1.class[NEVER].cmp(&a.1.class[NEVER]).then(a.0.cmp(&b.0)));
    let never: Vec<String> = writers
        .iter_mut()
        .filter(|(_, w)| w.class[NEVER] != 0)
        .take(5)
        .map(|((r, writer), w)| format!("[{}] {}", REGIONS[*r], describe(*writer, w, Some(NEVER))))
        .collect();
    tracing::info!(
        "ledger wide verify, last 5 s: top missing writers: {}; top never-told writers (c): {}",
        if top.is_empty() { "none".to_string() } else { top.join("; ") },
        if never.is_empty() { "none".to_string() } else { never.join("; ") }
    );
    let entries: Vec<String> = c
        .entries
        .iter_mut()
        .enumerate()
        .filter(|(_, e)| e.frames != 0)
        .map(|(k, e)| {
            let f = e.frames as f64;
            let s = format!(
                "entry {k} ({}): {} frames, used {:.1} KiB a frame, untold {:.1} KiB a frame, of it {:.1} KiB in allocations left to the GPU",
                // (Round 28A) Where its copy lies: entry 0's is apart (the streaming CPU view), its tells go to the views.
                match region_of(e.base) {
                    Some(R_D) => "D",
                    Some(_) => "E",
                    None => "apart from D and E (round 28A: the views; its allocations are told to them, not counted here)",
                },
                e.frames,
                e.used as f64 / 1024.0 / f,
                e.untold as f64 / 1024.0 / f,
                (e.skipped_all as f64 / 1024.0 / f).min(e.untold as f64 / 1024.0 / f),
            );
            (e.frames, e.used, e.untold, e.skipped_all) = (0, 0, 0, 0);
            s
        })
        .collect();
    if !entries.is_empty() {
        tracing::info!("ledger wide verify, cursors (used span against what was told, a frame each): {}", entries.join("; "));
    }
}

// ---- The stubs.

/// The flush helper's stub, entered by the `jmp` that took the place of its
/// first instruction (`lea rax, [rdx+rcx-1]`), with the caller's return address
/// on the stack: a range `[rcx, rcx+rdx)` that meets `[lo, hi)` and is not the
/// whole slab region (`rcx == [slab base]` and `rdx == [slab size]`, the
/// frame-end flush) is told (`flushed(rcx, rdx)`, with `rcx`, `rdx`, `r8`-`r11`
/// and `xmm0`-`xmm5` kept: the helper is a leaf that leaves them alone). Then
/// the first instruction, and back behind it. Placed `at` bytes into the page.
pub(super) fn clwb_stub(at: usize) -> Vec<u8> {
    // stub-bytes-begin: clwb
    let mut code: Vec<u8> = vec![
        0x48, 0x3b, 0x0d, 0, 0, 0, 0, // 00 cmp rcx, [rip+hi]
        0x73, 0x25, // 07 jae 0x2e
        0x48, 0x8d, 0x04, 0x11, // 09 lea rax, [rcx+rdx]
        0x48, 0x3b, 0x05, 0, 0, 0, 0, // 0d cmp rax, [rip+lo]
        0x76, 0x18, // 14 jbe 0x2e
        0x48, 0x8b, 0x05, 0, 0, 0, 0, // 16 mov rax, [rip+slab base slot]
        0x48, 0x3b, 0x08, // 1d cmp rcx, [rax]
        0x75, 0x17, // 20 jne 0x39
        0x48, 0x8b, 0x05, 0, 0, 0, 0, // 22 mov rax, [rip+slab size slot]
        0x48, 0x3b, 0x10, // 29 cmp rdx, [rax]
        0x75, 0x0b, // 2c jne 0x39
        0x48, 0x8d, 0x44, 0x0a, 0xff, // 2e lea rax, [rdx+rcx-1]
        0xff, 0x25, 0, 0, 0, 0, // 33 jmp [rip+resume]
        0x48, 0x81, 0xec, 0xb8, 0x00, 0x00, 0x00, // 39 sub rsp, 0xb8
        0x48, 0x89, 0x4c, 0x24, 0x20, // 40 mov [rsp+0x20], rcx
        0x48, 0x89, 0x54, 0x24, 0x28, // 45 mov [rsp+0x28], rdx
        0x4c, 0x89, 0x44, 0x24, 0x30, // 4a mov [rsp+0x30], r8
        0x4c, 0x89, 0x4c, 0x24, 0x38, // 4f mov [rsp+0x38], r9
        0x4c, 0x89, 0x54, 0x24, 0x40, // 54 mov [rsp+0x40], r10
        0x4c, 0x89, 0x5c, 0x24, 0x48, // 59 mov [rsp+0x48], r11
        0x0f, 0x11, 0x44, 0x24, 0x50, // 5e movups [rsp+0x50], xmm0
        0x0f, 0x11, 0x4c, 0x24, 0x60, // 63 movups [rsp+0x60], xmm1
        0x0f, 0x11, 0x54, 0x24, 0x70, // 68 movups [rsp+0x70], xmm2
        0x0f, 0x11, 0x9c, 0x24, 0x80, 0x00, 0x00, 0x00, // 6d movups [rsp+0x80], xmm3
        0x0f, 0x11, 0xa4, 0x24, 0x90, 0x00, 0x00, 0x00, // 75 movups [rsp+0x90], xmm4
        0x0f, 0x11, 0xac, 0x24, 0xa0, 0x00, 0x00, 0x00, // 7d movups [rsp+0xa0], xmm5
        0xff, 0x15, 0, 0, 0, 0, // 85 call [rip+flushed]
        0x48, 0x8b, 0x4c, 0x24, 0x20, // 8b mov rcx, [rsp+0x20]
        0x48, 0x8b, 0x54, 0x24, 0x28, // 90 mov rdx, [rsp+0x28]
        0x4c, 0x8b, 0x44, 0x24, 0x30, // 95 mov r8, [rsp+0x30]
        0x4c, 0x8b, 0x4c, 0x24, 0x38, // 9a mov r9, [rsp+0x38]
        0x4c, 0x8b, 0x54, 0x24, 0x40, // 9f mov r10, [rsp+0x40]
        0x4c, 0x8b, 0x5c, 0x24, 0x48, // a4 mov r11, [rsp+0x48]
        0x0f, 0x10, 0x44, 0x24, 0x50, // a9 movups xmm0, [rsp+0x50]
        0x0f, 0x10, 0x4c, 0x24, 0x60, // ae movups xmm1, [rsp+0x60]
        0x0f, 0x10, 0x54, 0x24, 0x70, // b3 movups xmm2, [rsp+0x70]
        0x0f, 0x10, 0x9c, 0x24, 0x80, 0x00, 0x00, 0x00, // b8 movups xmm3, [rsp+0x80]
        0x0f, 0x10, 0xa4, 0x24, 0x90, 0x00, 0x00, 0x00, // c0 movups xmm4, [rsp+0x90]
        0x0f, 0x10, 0xac, 0x24, 0xa0, 0x00, 0x00, 0x00, // c8 movups xmm5, [rsp+0xa0]
        0x48, 0x8d, 0x44, 0x0a, 0xff, // d0 lea rax, [rdx+rcx-1]
        0x48, 0x81, 0xc4, 0xb8, 0x00, 0x00, 0x00, // d5 add rsp, 0xb8
        0xff, 0x25, 0, 0, 0, 0, // dc jmp [rip+resume]
    ];
    // stub-bytes-end
    let fixups =
        [(0x03, 0x07, W_HI), (0x10, 0x14, W_LO), (0x19, 0x1d, W_SLAB_BASE_SLOT), (0x25, 0x29, W_SLAB_SIZE_SLOT), (0x35, 0x39, W_CLWB_RESUME), (0x87, 0x8b, W_FLUSHED), (0xde, 0xe2, W_CLWB_RESUME)];
    fix(&mut code, at, &fixups);
    code
}

/// [`clwb_stub`]'s unwind information: the prologue runs to the end of its
/// `sub rsp` at 0x40 (the test and the quick way out before it leave the stack
/// alone); `UWOP_ALLOC_LARGE` of 0xb8.
pub(super) const CLWB_UNWIND: [u8; 8] = [0x01, 0x40, 0x02, 0x00, 0x40, 0x01, 0xb8 / 8, 0x00];

/// The stub the ring wrappers' call of the core goes to: called with the
/// core's arguments (`rcx` size, `dl`, `r8d`, `r9`, the fifth, the entry, at
/// `[rsp+0x28]`), and the allocation site's return address at `[rsp+0x30]`
/// (the wrapper's own). It calls the core with the same, the fifth copied into
/// its own frame, and tells `ringed(rax, size, site, entry)`; it returns the
/// core's `rax`. (The wrappers are plain functions whose callers keep nothing
/// in volatile registers across them.)
pub(super) fn ring_stub(at: usize) -> Vec<u8> {
    // stub-bytes-begin: ring
    let mut code: Vec<u8> = vec![
        0x48, 0x83, 0xec, 0x38, // 00 sub rsp, 0x38
        0x48, 0x8b, 0x44, 0x24, 0x60, // 04 mov rax, [rsp+0x60] (the entry)
        0x48, 0x89, 0x44, 0x24, 0x20, // 09 mov [rsp+0x20], rax
        0x48, 0x89, 0x4c, 0x24, 0x28, // 0e mov [rsp+0x28], rcx (the size)
        0xff, 0x15, 0, 0, 0, 0, // 13 call [rip+core]
        0x48, 0x89, 0x44, 0x24, 0x30, // 19 mov [rsp+0x30], rax
        0x48, 0x85, 0xc0, // 1e test rax, rax
        0x74, 0x1d, // 21 jz 0x40
        0x48, 0x89, 0xc1, // 23 mov rcx, rax
        0x48, 0x8b, 0x54, 0x24, 0x28, // 26 mov rdx, [rsp+0x28]
        0x4c, 0x8b, 0x44, 0x24, 0x68, // 2b mov r8, [rsp+0x68] (the site)
        0x44, 0x8b, 0x4c, 0x24, 0x60, // 30 mov r9d, [rsp+0x60] (the entry)
        0xff, 0x15, 0, 0, 0, 0, // 35 call [rip+ringed]
        0x48, 0x8b, 0x44, 0x24, 0x30, // 3b mov rax, [rsp+0x30]
        0x48, 0x83, 0xc4, 0x38, // 40 add rsp, 0x38
        0xc3, // 44 ret
    ];
    // stub-bytes-end
    fix(&mut code, at, &[(0x15, 0x19, W_RING_CORE), (0x37, 0x3b, W_RINGED)]);
    code
}

/// [`ring_stub`]'s unwind information: `UWOP_ALLOC_SMALL` of 0x38 at 4.
pub(super) const RING_UNWIND: [u8; 8] = [0x01, 0x04, 0x01, 0x00, 0x04, 0x02 | ((0x38 - 8) / 8) << 4, 0x00, 0x00];

/// The stub the index table builder's one call goes to: calls it as it was
/// called (one argument, `rcx`), tells `indexed(eax)`, returns its `rax`.
pub(super) fn index_stub(at: usize) -> Vec<u8> {
    // stub-bytes-begin: index
    let mut code: Vec<u8> = vec![
        0x48, 0x83, 0xec, 0x28, // 00 sub rsp, 0x28
        0xff, 0x15, 0, 0, 0, 0, // 04 call [rip+index]
        0x48, 0x89, 0x44, 0x24, 0x20, // 0a mov [rsp+0x20], rax
        0x89, 0xc1, // 0f mov ecx, eax
        0xff, 0x15, 0, 0, 0, 0, // 11 call [rip+indexed]
        0x48, 0x8b, 0x44, 0x24, 0x20, // 17 mov rax, [rsp+0x20]
        0x48, 0x83, 0xc4, 0x28, // 1c add rsp, 0x28
        0xc3, // 20 ret
    ];
    // stub-bytes-end
    fix(&mut code, at, &[(0x06, 0x0a, W_INDEX_FN), (0x13, 0x17, W_INDEXED)]);
    code
}

/// [`index_stub`]'s unwind information: `UWOP_ALLOC_SMALL` of 0x28 at 4.
pub(super) const INDEX_UNWIND: [u8; 8] = [0x01, 0x04, 0x01, 0x00, 0x04, 0x02 | ((0x28 - 8) / 8) << 4, 0x00, 0x00];

/// The stub the list writer's one call goes to: called with its four
/// arguments (none on the stack). The writer stores nothing unless bit 3 of
/// `byte [r8+0xa4]` is set (its first test, before it reads `r9`); then the
/// array index it starts from is `[r9+0x14]`. The stub notes `r9` and that
/// index (`r9` as 0 when the bit is clear: nothing of it is read), calls the
/// writer, and tells `listed(obj, old)`; it returns the writer's `rax`.
pub(super) fn list_stub(at: usize) -> Vec<u8> {
    // stub-bytes-begin: list
    let mut code: Vec<u8> = vec![
        0x48, 0x83, 0xec, 0x38, // 00 sub rsp, 0x38
        0x31, 0xc0, // 04 xor eax, eax
        0x48, 0x89, 0x44, 0x24, 0x20, // 06 mov [rsp+0x20], rax
        0x41, 0xf6, 0x80, 0xa4, 0x00, 0x00, 0x00, 0x08, // 0b test byte [r8+0xa4], 8
        0x74, 0x0e, // 13 jz 0x23
        0x4c, 0x89, 0x4c, 0x24, 0x20, // 15 mov [rsp+0x20], r9
        0x41, 0x8b, 0x41, 0x14, // 1a mov eax, [r9+0x14]
        0x48, 0x89, 0x44, 0x24, 0x28, // 1e mov [rsp+0x28], rax
        0xff, 0x15, 0, 0, 0, 0, // 23 call [rip+list]
        0x48, 0x89, 0x44, 0x24, 0x30, // 29 mov [rsp+0x30], rax
        0x48, 0x8b, 0x4c, 0x24, 0x20, // 2e mov rcx, [rsp+0x20]
        0x8b, 0x54, 0x24, 0x28, // 33 mov edx, [rsp+0x28]
        0xff, 0x15, 0, 0, 0, 0, // 37 call [rip+listed]
        0x48, 0x8b, 0x44, 0x24, 0x30, // 3d mov rax, [rsp+0x30]
        0x48, 0x83, 0xc4, 0x38, // 42 add rsp, 0x38
        0xc3, // 46 ret
    ];
    // stub-bytes-end
    fix(&mut code, at, &[(0x25, 0x29, W_LIST_FN), (0x39, 0x3d, W_LISTED)]);
    code
}

/// [`list_stub`]'s unwind information: `UWOP_ALLOC_SMALL` of 0x38 at 4.
pub(super) const LIST_UNWIND: [u8; 8] = [0x01, 0x04, 0x01, 0x00, 0x04, 0x02 | ((0x38 - 8) / 8) << 4, 0x00, 0x00];

/// The rip-relative operands of a stub placed `at` bytes into its page: (where
/// the displacement is, where the instruction ends, the word).
/// (U2) [`fix`], for stubs made in `ledger.rs`.
pub(super) fn fix_words(code: &mut [u8], at: usize, fixups: &[(usize, usize, usize)]) {
    fix(code, at, fixups);
}

fn fix(code: &mut [u8], at: usize, fixups: &[(usize, usize, usize)]) {
    for &(disp, next, word) in fixups {
        let d = (crate::pooltable::STUB_PAGE + 8 * word) as i64 - (at + next) as i64;
        code[disp..disp + 4].copy_from_slice(&(d as i32).to_le_bytes());
    }
}
