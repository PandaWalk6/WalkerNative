//! (Round 28B) Per-draw constants that lie in the wc arena, brought by the card instead of a CPU fill
//! (`VICTORY_FILL_FROM_CARD`). Notes: `fault-sites\wc-inplace-notes.md`, round 28B.
//!
//! The console's constant buffers need 16-byte bases, D3D12's 256, so a constant buffer the title names where a CBV
//! cannot is copied by the CPU into the list's upload memory at submission (`Step::Fill`, `Batch::fill`): 500-640 a
//! frame, 0.66-0.78 MiB, from the wc arena (round 27's census). In place that CPU read is of the card's memory
//! through the bus (~25 ns a byte): 17-20 ms a frame. Here instead:
//!
//! - **aligned** (the bytes' place in their copy, or in the in-place arena buffer, is 256-aligned): the CBV names
//!   the copy itself (the copy's range brought up to date by a refresh, as every other bind of it; in place, nothing
//!   to bring);
//! - **not aligned**: the list's own constant memory (system memory the card can write, [`CHUNK`] pieces) gets the
//!   bytes by a `CopyBufferRegion` out of the copy, recorded in the list's prelude (which runs right before the list,
//!   in the same call), between two full barriers; the CBV names that memory.
//!
//! What the draw reads is then what the card's copy holds when the list starts: the title's bytes as of the
//! submission (the refresh) and what earlier lists' shaders put there, as on the console. The CPU fill took the
//! title's bytes at submission (shader writes of earlier lists of the same submission were not in them). A list
//! that has recorded a title copy (or work that may write title memory) before the constant keeps the CPU fill: the
//! prelude runs before the whole list, the fill in the steps' order.
//!
//! `verify`: the CPU fill goes on as before and is what draws read; beside it every such constant of a descriptor
//! table is also copied by the card into the list's constant memory, and when the list is reset (its submissions
//! have run) the two are compared: same / different (bytes), aligned or not.
//!
//! Fail closed: no copy, a copy of another kind (a graphics-section view, a copy shared with another), no room, or a
//! range past the copy's end: the CPU fill, counted ("fell back").

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::*;
use crate::shadow::Shadow;

/// 0 off, 1 on, 2 verify.
pub(crate) fn mode() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| {
        // (Unset: on with `VICTORY_WC_INPLACE=1`.)
        let mode = crate::wcinplace::implied("VICTORY_FILL_FROM_CARD");
        if mode != 0 {
            tracing::info!(
                mode,
                "per-draw constants in the wc arena (round 28B, VICTORY_FILL_FROM_CARD): {}",
                if mode == 1 {
                    "bound on the copy where 256-aligned, else copied by the card into the list's constant memory; no CPU fill"
                } else {
                    "verify: CPU fills as before, the card's copy of each beside them compared when the list is reset"
                }
            );
        }
        mode
    })
}

/// The list's constant memory comes in pieces of this many bytes (a constant bigger takes a piece of its own).
const CHUNK: u64 = 64 << 10;

/// One constant the card copies: out of `shadow` at `offset` (the copy's buffer), `len` bytes, into piece `chunk` at
/// `at`; with verify, the upload memory the CPU fill writes (0: none known).
struct Copy {
    shadow: Arc<Shadow>,
    offset: u64,
    len: u64,
    chunk: usize,
    at: u64,
    cpu: usize,
    aligned: bool,
    /// (U2, `VICTORY_CB_PLACE=verify`) A twin of a pool C constant (compared into [`POOL_CMP`], whatever `mode()`).
    pool: bool,
}

/// (U2, `VICTORY_CB_PLACE=verify`) Pool C twins since the line: compared, same, different, bytes different.
static POOL_CMP: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// (U2) Those, taken for the line.
pub(crate) fn pool_compares() -> (u64, u64, u64, u64) {
    let v: Vec<u64> = POOL_CMP.iter().map(|x| x.swap(0, Relaxed)).collect();
    (v[0], v[1], v[2], v[3])
}

/// A list's constant memory and what goes into it.
#[derive(Default)]
pub(crate) struct Fills {
    /// Pieces: buffer, its GPU address, its CPU pointer, bytes.
    chunks: Vec<(ID3D12Resource, u64, usize, u64)>,
    current: usize,
    used: u64,
    copies: Vec<Copy>,
    /// The same range asked again in the recording: where it landed (copy, address, bytes).
    known: std::collections::HashMap<(usize, u64, u64), (usize, u64), crate::host::AddressBuild>,
    /// The list's steps looked at for title writes so far, and whether one was found.
    scanned: usize,
    wrote: bool,
    /// (`VICTORY_WC_TEXTURE_TELLS`) Ranges of the wc arena the list's shaders may write, told to textures over them
    /// when the card has run the submission.
    gpu: Vec<(usize, usize)>,
    /// (`VICTORY_WC_INPLACE=verify`) What the list's draws read in the arena ([`crate::wcinplace::Extent`]).
    extents: Vec<crate::wcinplace::Extent>,
}

// SAFETY: the pointers are of our own mapped buffers, kept with them.
unsafe impl Send for Fills {}

/// Since the line: [0] constants from the arena seen, [1] their bytes, [2] bound on the copy (aligned), [3] copied by
/// the card, [4] their bytes, [5] fell back to the CPU fill; verify [6] compared, [7] same, [8] different, [9] bytes
/// different, [10] different among the aligned; [11] fell back for a title write earlier in the list, [12] asked
/// again (one copy), [13] root views counted in verify (no twin).
static N: [AtomicU64; 14] = [const { AtomicU64::new(0) }; 14];

/// Whether `[address, address + len)` lies in the wc arena.
fn in_arena(address: u64, len: u64) -> bool {
    let (a, b) = crate::wcread::span();
    b != 0 && address as usize >= a && (address + len) as usize <= b
}

impl HostList {
    /// (Draws, `VICTORY_FILL_FROM_CARD=1`) A constant buffer of `len` bytes at title `address` for a draw of this
    /// list: the buffer and GPU address a CBV names, if the card brings it; `None`: the CPU fill as before. With
    /// verify, always `None` (the twin is made by [`HostList::card_constant_twin`]).
    pub(crate) fn card_constant(&self, address: u64, len: u64, table: bool) -> Option<(ID3D12Resource, u64)> {
        // (U2, `VICTORY_CB_PLACE`) A constant of pool C: with `1`, bound on the pool's copy where 256-aligned there; else
        // the CPU fill as before (no card copies: they would be thousands a frame).
        if crate::cbplace::in_pool(address, len) && (crate::cbplace::on() || crate::cbplace::verifying()) {
            let shadow = usable(address, len);
            let aligned = shadow.as_ref().is_some_and(|s| s.gpu(address) % 256 == 0 && s.offset(address) + len.next_multiple_of(256) <= s.width());
            if table {
                crate::cbplace::count(crate::cbplace::N_TABLE);
                if aligned {
                    crate::cbplace::count(crate::cbplace::N_TABLE_ALIGNED);
                }
                if shadow.is_none() {
                    crate::cbplace::count(crate::cbplace::N_UNUSABLE);
                }
            }
            if !crate::cbplace::on() || !aligned {
                return None;
            }
            let shadow = shadow?;
            shadow.refresh(self, address, len);
            self.keep(&shadow.buffer);
            crate::cbplace::count(crate::cbplace::N_PLACED);
            return Some((shadow.buffer.clone(), shadow.gpu(address)));
        }
        if mode() != 1 || !in_arena(address, len) {
            return None;
        }
        N[0].fetch_add(1, Relaxed);
        N[1].fetch_add(len, Relaxed);
        let Some(shadow) = usable(address, len) else {
            N[5].fetch_add(1, Relaxed);
            return None;
        };
        let size = len.next_multiple_of(256);
        let gpu = shadow.gpu(address);
        if gpu % 256 == 0 && shadow.offset(address) + size <= shadow.width() {
            shadow.refresh(self, address, len);
            self.keep(&shadow.buffer);
            N[2].fetch_add(1, Relaxed);
            return Some((shadow.buffer.clone(), gpu));
        }
        // After a title copy (or work that may write title memory) recorded in the list: the card copies at this
        // place of the list (two full barriers), not in the prelude, which runs before the whole list.
        let here = self.title_write_before();
        if here {
            N[11].fetch_add(1, Relaxed);
        }
        let Some((buffer, gpu)) = self.card_copy(&shadow, address, len, 0, here, false) else {
            N[5].fetch_add(1, Relaxed);
            return None;
        };
        Some((buffer, gpu))
    }

    /// (Draws, `VICTORY_FILL_FROM_CARD=verify`) A constant the CPU fills at `cpu` (upload memory, 0: not known: only
    /// counted) is also copied by the card, into the list's constant memory, for the compare at reset.
    pub(crate) fn card_constant_twin(&self, address: u64, len: u64, cpu: usize) {
        // (U2, `VICTORY_CB_PLACE=verify`) A pool C constant aligned in its copy: what binding it there would read, copied
        // out of the copy by the card in the prelude, compared with the CPU fill at the list's reset.
        if crate::cbplace::in_pool(address, len) {
            if !crate::cbplace::verifying() || cpu == 0 {
                return;
            }
            let Some(shadow) = usable(address, len) else {
                return;
            };
            if shadow.gpu(address) % 256 != 0 || shadow.offset(address) + len.next_multiple_of(256) > shadow.width() || self.title_write_before() {
                return;
            }
            if self.card_copy(&shadow, address, len, cpu, false, true).is_some() {
                crate::cbplace::count(crate::cbplace::N_TWINNED);
            }
            return;
        }
        if mode() != 2 || !in_arena(address, len) {
            return;
        }
        N[0].fetch_add(1, Relaxed);
        N[1].fetch_add(len, Relaxed);
        let Some(shadow) = usable(address, len) else {
            N[5].fetch_add(1, Relaxed);
            return;
        };
        if cpu == 0 {
            N[13].fetch_add(1, Relaxed);
            return;
        }
        if self.title_write_before() {
            N[5].fetch_add(1, Relaxed);
            N[11].fetch_add(1, Relaxed);
            return;
        }
        if shadow.gpu(address) % 256 == 0 {
            N[2].fetch_add(1, Relaxed);
        }
        if self.card_copy(&shadow, address, len, cpu, false, false).is_none() {
            N[5].fetch_add(1, Relaxed);
        }
    }

    /// Whether a step recorded so far in the list may write title memory (each looked at once): the prelude's
    /// copies run before the whole list, the CPU fill in the steps' order.
    fn title_write_before(&self) -> bool {
        let scanned = {
            let fills = self.card_fills.lock().unwrap_or_else(|e| e.into_inner());
            if fills.wrote {
                return true;
            }
            fills.scanned
        };
        let (n, wrote) = {
            let deferred = self.deferred();
            let steps = &deferred.copies;
            let from = scanned.min(steps.len());
            (steps.len(), steps[from..].iter().any(|s| matches!(s, Step::Copy(..) | Step::Placed(_) | Step::Run(_))))
        };
        let mut fills = self.card_fills.lock().unwrap_or_else(|e| e.into_inner());
        fills.scanned = n;
        fills.wrote |= wrote;
        fills.wrote
    }

    /// The card's copy of `len` bytes at `address` out of `shadow` into the list's constant memory (recorded in the
    /// prelude at submission; `here`: at this place of the list): where it lands.
    fn card_copy(&self, shadow: &Arc<Shadow>, address: u64, len: u64, cpu: usize, here: bool, pool: bool) -> Option<(ID3D12Resource, u64)> {
        let size = len.next_multiple_of(256);
        let offset = shadow.offset(address);
        if offset + len > shadow.width() {
            return None;
        }
        let host = host()?;
        let mut fills = self.card_fills.lock().unwrap_or_else(|e| e.into_inner());
        let key = (Arc::as_ptr(shadow) as usize, address, len);
        if cpu == 0
            && !here
            && let Some(&(chunk, at)) = fills.known.get(&key)
        {
            N[12].fetch_add(1, Relaxed);
            return Some((fills.chunks[chunk].0.clone(), fills.chunks[chunk].1 + at));
        }
        while fills.current < fills.chunks.len() && fills.used + size > fills.chunks[fills.current].3 {
            (fills.current, fills.used) = (fills.current + 1, 0);
        }
        if fills.current == fills.chunks.len() {
            let bytes = size.max(CHUNK);
            let (buffer, data) = host.shared_buffer(bytes)?;
            name(&buffer, || format!("list constants from the card {bytes:#x}"));
            // SAFETY: a live buffer.
            let gpu = unsafe { buffer.GetGPUVirtualAddress() };
            fills.chunks.push((buffer, gpu, data as usize, bytes));
            fills.used = 0;
        }
        let chunk = fills.current;
        let at = fills.used;
        fills.used += size;
        let aligned = shadow.gpu(address) % 256 == 0;
        if !here {
            fills.copies.push(Copy { shadow: shadow.clone(), offset, len, chunk, at, cpu, aligned, pool });
            if cpu == 0 {
                fills.known.insert(key, (chunk, at));
            }
        }
        let (buffer, gpu) = (fills.chunks[chunk].0.clone(), fills.chunks[chunk].1 + at);
        drop(fills);
        if here {
            // SAFETY: an open list; live buffers (the list holds the copy and its pieces until it is reset), ranges
            // inside them.
            unsafe {
                super::place::wait_for_all(host, &self.list);
                self.list.CopyBufferRegion(&buffer, gpu - fills_base(&buffer), &shadow.buffer, offset, len);
                super::place::wait_for_all(host, &self.list);
            }
        }
        // The copy's range brought up to date at submission, and the copy kept until the list is reset.
        shadow.refresh(self, address, len);
        if !pool {
            N[3].fetch_add(1, Relaxed);
            N[4].fetch_add(len, Relaxed);
        }
        Some((buffer, gpu))
    }

    /// (`HostList::prelude`) Records the card's copies of constants into `list` (the prelude, open): a full barrier,
    /// the copies, a full barrier. Whether there were any.
    pub(super) fn record_card_fills(&self, host: &Host, list: &ID3D12GraphicsCommandList) -> bool {
        let fills = self.card_fills.lock().unwrap_or_else(|e| e.into_inner());
        if fills.copies.is_empty() {
            return false;
        }
        // SAFETY: an open list; live buffers (the list holds the copies and the pieces until it is reset), ranges
        // inside them.
        unsafe {
            super::place::wait_for_all(host, list);
            for c in &fills.copies {
                list.CopyBufferRegion(&fills.chunks[c.chunk].0, c.at, &c.shadow.buffer, c.offset, c.len);
            }
            super::place::wait_for_all(host, list);
        }
        true
    }

    /// (`Shadow::gpu_writes`, in place) The list's shaders may write `[address, address + len)` of the arena.
    pub(crate) fn note_arena_gpu_write(&self, address: usize, len: usize) {
        let mut fills = self.card_fills.lock().unwrap_or_else(|e| e.into_inner());
        if fills.gpu.contains(&(address, len)) {
            return;
        }
        if fills.gpu.len() < 4096 {
            fills.gpu.push((address, len));
        } else {
            // (Round 34) Full: one range over all of them and this one (wider, never fewer bytes: the flights' guard
            // and the tells fail closed; round 28B dropped the rest).
            let from = fills.gpu.iter().map(|r| r.0).min().unwrap_or(address).min(address);
            let to = fills.gpu.iter().map(|r| r.0 + r.1).max().unwrap_or(address + len).max(address + len);
            fills.gpu = vec![(from, to - from)];
        }
    }

    /// (Submit) Those ranges.
    pub(super) fn arena_gpu_writes(&self) -> Vec<(usize, usize)> {
        self.card_fills.lock().unwrap_or_else(|e| e.into_inner()).gpu.clone()
    }

    /// (Draws, `VICTORY_WC_INPLACE=verify`) A draw of the list reads `extent`.
    pub(crate) fn note_extent(&self, extent: crate::wcinplace::Extent) {
        let mut fills = self.card_fills.lock().unwrap_or_else(|e| e.into_inner());
        if fills.extents.len() < 1 << 16 {
            fills.extents.push(extent);
        }
    }

    /// (Submit) The extents its draws read.
    pub(super) fn extents(&self) -> Vec<crate::wcinplace::Extent> {
        self.card_fills.lock().unwrap_or_else(|e| e.into_inner()).extents.clone()
    }

    /// Whether the list has card fills for its prelude.
    pub(super) fn has_card_fills(&self) -> bool {
        !self.card_fills.lock().unwrap_or_else(|e| e.into_inner()).copies.is_empty()
    }

    /// (`HostList::reset`: every submission of the list has run) With verify, the compare; then the copies go and the
    /// pieces are kept for the next recording.
    pub(super) fn card_fills_reset(&self) {
        let mut fills = self.card_fills.lock().unwrap_or_else(|e| e.into_inner());
        (fills.scanned, fills.wrote) = (0, false);
        fills.gpu.clear();
        fills.extents.clear();
        if fills.copies.is_empty() && fills.used == 0 {
            return;
        }
        // (U2, `VICTORY_CB_PLACE=verify`) Pool C twins, whatever the wc arena's mode.
        for c in fills.copies.iter().filter(|c| c.pool && c.cpu != 0) {
            let base = fills.chunks[c.chunk].2;
            // SAFETY: as below.
            let (card, cpu) = unsafe {
                (
                    std::slice::from_raw_parts((base + c.at as usize) as *const u8, c.len as usize),
                    std::slice::from_raw_parts(c.cpu as *const u8, c.len as usize),
                )
            };
            let n = card.iter().zip(cpu).filter(|(a, b)| a != b).count() as u64;
            POOL_CMP[0].fetch_add(1, Relaxed);
            POOL_CMP[if n == 0 { 1 } else { 2 }].fetch_add(1, Relaxed);
            POOL_CMP[3].fetch_add(n, Relaxed);
        }
        if mode() == 2 {
            let (mut compared, mut same, mut differ, mut bytes, mut aligned) = (0u64, 0u64, 0u64, 0u64, 0u64);
            for c in &fills.copies {
                if c.cpu == 0 || c.pool {
                    continue;
                }
                let base = fills.chunks[c.chunk].2;
                // SAFETY: our own mapped buffers: the piece (system memory the card wrote; its list has run) and the
                // upload memory the CPU fill wrote (the list's scratch, kept until this reset is done with it).
                let (card, cpu) = unsafe {
                    (
                        std::slice::from_raw_parts((base + c.at as usize) as *const u8, c.len as usize),
                        std::slice::from_raw_parts(c.cpu as *const u8, c.len as usize),
                    )
                };
                compared += 1;
                let n = card.iter().zip(cpu).filter(|(a, b)| a != b).count() as u64;
                if n == 0 {
                    same += 1;
                } else {
                    differ += 1;
                    bytes += n;
                    aligned += u64::from(c.aligned);
                }
            }
            N[6].fetch_add(compared, Relaxed);
            N[7].fetch_add(same, Relaxed);
            N[8].fetch_add(differ, Relaxed);
            N[9].fetch_add(bytes, Relaxed);
            N[10].fetch_add(aligned, Relaxed);
        }
        fills.copies.clear();
        fills.known.clear();
        (fills.current, fills.used) = (0, 0);
    }
}

/// A piece's GPU address (its offsets are from there).
fn fills_base(buffer: &ID3D12Resource) -> u64 {
    // SAFETY: a live buffer.
    unsafe { buffer.GetGPUVirtualAddress() }
}

/// The copy that holds `[address, address + len)` whole, if the card can copy out of it.
fn usable(address: u64, len: u64) -> Option<Arc<Shadow>> {
    let shadow = crate::shadow::find(address, len)?;
    if shadow.graphics_shared() || shadow.shared_card() || shadow.left(address) < len {
        return None;
    }
    Some(shadow)
}

/// Every 5 s with the host's lines.
pub(crate) fn line(frames: f64) {
    let mode = mode();
    if mode == 0 {
        return;
    }
    let frames = frames.max(1.0);
    let n: Vec<u64> = N.iter().map(|x| x.swap(0, Relaxed)).collect();
    tracing::info!(
        "constants from the card (VICTORY_FILL_FROM_CARD={}, round 28B), per frame: constants in the wc arena {:.1} ({:.3} MiB), bound \
         on their copy (256-aligned there) {:.1}, copied by the card into the list's constant memory {:.1} ({:.3} MiB; asked again, \
         one copy {:.1}; at their place in the list, after a title write in it {:.2}), fell back to the CPU fill {:.2}; verify: compared {:.1}, \
         same {:.1}, DIFFERENT {:.2} ({:.0} bytes; of them aligned {:.2}); root views not twinned {:.1}",
        if mode == 1 { "1" } else { "verify" },
        n[0] as f64 / frames,
        n[1] as f64 / frames / 1048576.0,
        n[2] as f64 / frames,
        n[3] as f64 / frames,
        n[4] as f64 / frames / 1048576.0,
        n[12] as f64 / frames,
        n[11] as f64 / frames,
        n[5] as f64 / frames,
        n[6] as f64 / frames,
        n[7] as f64 / frames,
        n[8] as f64 / frames,
        n[9] as f64 / frames,
        n[10] as f64 / frames,
        n[13] as f64 / frames,
    );
}
