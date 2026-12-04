//! Textures shaders write that the title's own code then reads on the CPU.
//! On the console the CPU and the GPU share memory, so what a compute pass
//! stores into a texture is in title memory for the CPU to read. Here it stays
//! in the texture's host copy. The title's ocean is one: its wave passes write
//! a 256x256 height map (R32_FLOAT) and a displacement map (R32G32_FLOAT), and
//! its CPU code samples both, which is what boats float on; it read memory
//! nothing had written (run rw1, `VICTORY_READ_WATCH=1`: about 30 places in
//! the title read those two kinds), and boats sank.
//!
//! For textures of the kinds in `VICTORY_TEXTURE_BACK` (comma-separated
//! `<width>x<height>f<format>`; unset or `1`: the four water formats found by
//! the upstream trace; `0`: none), a list in which shaders write one copies it
//! into a read-back buffer of ours when it closes, and once the list has run
//! the texels are tiled into the texture's title memory in the console's
//! layout, as the console's GPU would have left them.
//!
//! shortcut: by kind, not by texture: textures of those kinds the title never
//! reads are copied back too (about a megabyte per such list). The copy shows
//! what the list's last write left; a title read in between sees the frame
//! before, as it would before the console's GPU has run.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use windows::Win32::Graphics::Direct3D12::*;

use crate::object::This;

/// The kinds copied back: (width, height, format).
fn kinds() -> &'static [(u64, u32, u32)] {
    static KINDS: OnceLock<Vec<(u64, u32, u32)>> = OnceLock::new();
    KINDS.get_or_init(|| {
        const DEFAULT: &str = "256x256f41,256x256f16,64x64f16,128x128f36";
        let list = match std::env::var("VICTORY_TEXTURE_BACK").as_deref() {
            Ok("1") | Err(_) => DEFAULT.to_owned(),
            Ok(spec) => spec.to_owned(),
        };
        let kinds: Vec<(u64, u32, u32)> = list
            .split(',')
            .filter_map(|k| {
                let (size, format) = k.trim().split_once('f')?;
                let (w, h) = size.split_once('x')?;
                Some((w.parse().ok()?, h.parse().ok()?, format.parse().ok()?))
            })
            .collect();
        if !kinds.is_empty() {
            tracing::info!(?kinds, "textures of these kinds that shaders write are copied back into title memory (VICTORY_TEXTURE_BACK)");
        }
        kinds
    })
}

/// Whether title texture `resource` is of a kind copied back.
pub(crate) fn wanted(resource: This) -> bool {
    let kinds = kinds();
    !kinds.is_empty()
        && crate::resource::texture_kind(resource).is_some_and(|k| kinds.contains(&k))
}

/// An outstanding write to a specific allocation. Mapping and resource
/// changes invalidate only the writes that could touch the replaced memory.
struct Ticket {
    owner: usize,
    at: usize,
    end: usize,
    valid: AtomicBool,
}

static TICKETS: Mutex<Vec<Weak<Ticket>>> = Mutex::new(Vec::new());
static TRACKING: AtomicBool = AtomicBool::new(false);

fn track(owner: usize, at: usize, end: usize) -> Arc<Ticket> {
    let ticket = Arc::new(Ticket { owner, at, end, valid: AtomicBool::new(true) });
    let mut tickets = TICKETS.lock().unwrap_or_else(|e| e.into_inner());
    tickets.retain(|weak| weak.strong_count() != 0);
    tickets.push(Arc::downgrade(&ticket));
    TRACKING.store(true, Ordering::Relaxed);
    ticket
}

fn invalidate(matches: impl Fn(&Ticket) -> bool) {
    if !TRACKING.load(Ordering::Relaxed) {
        return;
    }
    TICKETS.lock().unwrap_or_else(|e| e.into_inner()).retain(|weak| {
        let Some(ticket) = weak.upgrade() else { return false };
        if matches(&ticket) {
            ticket.valid.store(false, Ordering::Release);
        }
        true
    });
}

pub(crate) fn released(owner: usize) {
    invalidate(|ticket| ticket.owner == owner);
}

pub(crate) fn replaced(at: usize) {
    invalidate(|ticket| ticket.at == at);
}

pub(crate) fn remapped(at: usize, len: usize) {
    let end = at.saturating_add(len);
    invalidate(|ticket| at < ticket.end && ticket.at < end);
}

pub(crate) struct Target {
    pub(crate) copy: Arc<crate::resource::HostTexture>,
    layout: victory_formats::texture::Layout,
    ticket: Arc<Ticket>,
}

impl Target {
    pub(crate) fn new(resource: This) -> Option<Self> {
        // Keep the host copy independently of the title's resource lifetime.
        let copy = crate::resource::host_copy(resource)?;
        let _mapping = crate::watch::title_memory_reading();
        let (layout, at, size) = crate::resource::title_texture(resource)?;
        let end = at.checked_add(size).filter(|&end| at != 0 && end > at)?;
        let ticket = track(resource as usize, at, end);
        Some(Self { copy, layout, ticket })
    }

    pub(crate) fn owner(&self) -> usize { self.ticket.owner }
}

/// The readback resources and the allocation the pixels belong to.
pub(crate) struct Back {
    buffer: ID3D12Resource,
    footprints: Vec<D3D12_PLACED_SUBRESOURCE_FOOTPRINT>,
    rows: Vec<u32>,
    mips: u32,
    layout: victory_formats::texture::Layout,
    ticket: Arc<Ticket>,
}

impl Back {
    pub(crate) fn range(&self) -> (usize, usize) {
        (self.ticket.at, self.ticket.end)
    }
}

/// Records a host copy from a texture already in COPY_SOURCE.
pub(crate) fn record(list: &ID3D12GraphicsCommandList, target: Target) -> Option<Back> {
    if !target.ticket.valid.load(Ordering::Acquire) {
        return None;
    }
    let host = crate::host::host()?;
    let texture = &target.copy.texture;
    // SAFETY: a live texture kept through the command list's state tracking.
    let desc = unsafe { texture.GetDesc() };
    let mips = u32::from(desc.MipLevels.max(1));
    let subresources = mips * u32::from(desc.DepthOrArraySize.max(1));
    let n = subresources as usize;
    let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); n];
    let mut rows = vec![0u32; n];
    let mut total = 0u64;
    // SAFETY: out arrays of `n` entries.
    unsafe {
        host.device.GetCopyableFootprints(
            &desc,
            0,
            subresources,
            0,
            Some(footprints.as_mut_ptr()),
            Some(rows.as_mut_ptr()),
            None,
            Some(&mut total),
        )
    };
    // The last footprint's advertised extent can omit row-end padding.
    // The tiler reads a pitched slice, so the mapped buffer must include it.
    for (footprint, &rows) in footprints.iter().zip(&rows) {
        let format = footprint.Footprint;
        let pitched = u64::from(format.RowPitch)
            .checked_mul(u64::from(rows))?
            .checked_mul(u64::from(format.Depth))?;
        total = total.max(footprint.Offset.checked_add(pitched)?);
    }
    let buffer = host.read_back_buffer(total)?;
    for (i, footprint) in footprints.iter().enumerate() {
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(&buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: *footprint },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: i as u32 },
        };
        // SAFETY: an open list; the texture is in the copy-source state.
        unsafe { list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
    }
    Some(Back { buffer, footprints, rows, mips, layout: target.layout, ticket: target.ticket })
}

/// (Round 28B) `VICTORY_TEXBACK_CARD`: 0 off (the readback reads the whole title allocation to keep the bytes the
/// subresources do not cover, then tiles the texels in: 3.7 MiB a frame of title reads in the open world, the water
/// maps); 1 the texels are tiled into zeros and only the bytes they cover are written (no title byte read); 2
/// (`verify`) as 0, and the image 1 would leave compared with it.
pub(crate) fn card_mode() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| {
        // (Unset: on with `VICTORY_WC_INPLACE=1`.)
        let mode = crate::wcinplace::implied("VICTORY_TEXBACK_CARD");
        if mode != 0 {
            tracing::info!(
                mode,
                "texture readbacks (round 28B, VICTORY_TEXBACK_CARD): {}",
                if mode == 1 {
                    "only the bytes the texels cover are written, no title byte is read"
                } else {
                    "verify: read and tiled as before, the covered-only image compared"
                }
            );
        }
        mode
    })
}

/// `VICTORY_TEXBACK_CARD=1`: landings, bytes written, bytes of the allocations left alone (not covered), fallbacks to
/// the read (no coverage).
static CARD: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// verify: landings compared, bytes the covered-only image differs in (0 is the goal), texel bytes outside the
/// coverage (0), bytes covered, bytes in all.
static VERIFY: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

/// The byte runs `[from, to)` of the allocation the subresources' texels cover (as `layout.tile` puts them), per
/// allocation and texture; `None` if the tiler refused.
fn covered(back: &Back, size: usize) -> Option<Arc<Vec<(usize, usize)>>> {
    type Runs = std::collections::HashMap<(usize, usize, usize, usize), Arc<Vec<(usize, usize)>>>;
    static RUNS: Mutex<Option<Runs>> = Mutex::new(None);
    let key = (back.ticket.owner, back.ticket.at, size, back.footprints.len());
    if let Some(r) = RUNS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).get(&key) {
        return Some(r.clone());
    }
    let mut mask = vec![0u8; size];
    for (i, (footprint, &rows)) in back.footprints.iter().zip(&back.rows).enumerate() {
        let (mip, slice) = (i as u32 % back.mips, i as u32 / back.mips);
        let f = footprint.Footprint;
        let pitch = f.RowPitch as usize;
        let len = pitch * rows as usize * f.Depth as usize;
        let ones = vec![0xffu8; len];
        back.layout.tile(&mut mask, mip, slice, &ones, pitch, pitch * rows as usize).ok()?;
    }
    let mut runs = Vec::new();
    let mut i = 0;
    while i < size {
        if mask[i] == 0 {
            i += 1;
            continue;
        }
        let from = i;
        while i < size && mask[i] != 0 {
            i += 1;
        }
        runs.push((from, i));
    }
    let runs = Arc::new(runs);
    let mut all = RUNS.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_with(Default::default);
    if all.len() > 4096 {
        all.clear();
    }
    all.insert(key, runs.clone());
    Some(runs)
}

/// The read-back buffer mapped (for the verify's second tiling).
fn map(back: &Back) -> Option<*const u8> {
    let mut data = std::ptr::null_mut();
    // SAFETY: our read-back buffer, written by the list that has run.
    unsafe { back.buffer.Map(0, None, Some(&mut data)) }.ok()?;
    (!data.is_null()).then_some(data.cast::<u8>().cast_const())
}

/// (Engineer T) The landings' waits for the mapping lock (`title_memory_reading`, every remap anywhere): on the
/// submitting thread and on others, ns and count since the line; the submitting thread's sum in the frame being
/// counted, and its per-frame sums since the line.
static LAND_WAIT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static LAND_FRAMES: Mutex<(u64, u64, Vec<u64>)> = Mutex::new((0, 0, Vec::new()));

fn land_waited(ns: u64) {
    let submit = crate::refclass::on_submit_thread();
    let i = if submit { 0 } else { 2 };
    LAND_WAIT[i].fetch_add(ns, Ordering::Relaxed);
    LAND_WAIT[i + 1].fetch_add(1, Ordering::Relaxed);
    if submit {
        let frame = crate::frame::current();
        let mut f = LAND_FRAMES.lock().unwrap_or_else(|e| e.into_inner());
        if f.0 != frame {
            let done = f.1;
            if f.0 != 0 {
                f.2.push(done);
            }
            (f.0, f.1) = (frame, 0);
        }
        f.1 += ns;
    }
}

/// Every meter period: the landings' waits for the mapping lock.
fn land_wait_line(frames: f64) {
    let w: Vec<u64> = LAND_WAIT.iter().map(|x| x.swap(0, Ordering::Relaxed)).collect();
    if w[1] + w[3] == 0 {
        return;
    }
    let mut per = std::mem::take(&mut LAND_FRAMES.lock().unwrap_or_else(|e| e.into_inner()).2);
    per.sort_unstable_by(|a, b| b.cmp(a));
    let worst: Vec<String> = per.iter().take(3).map(|ns| format!("{:.2}", *ns as f64 / 1e6)).collect();
    tracing::info!(
        "texture readbacks' wait for the mapping lock (every remap anywhere; engineer T), per frame: submitting thread {:.3} ms in {:.1} waits (frames with a landing {}, the worst [{}] ms), other threads {:.3} ms in {:.1}",
        w[0] as f64 / frames / 1e6,
        w[1] as f64 / frames,
        per.len(),
        worst.join(", "),
        w[2] as f64 / frames / 1e6,
        w[3] as f64 / frames,
    );
}

/// Every 5 s with the host's lines.
pub(crate) fn line(frames: f64) {
    land_wait_line(frames.max(1.0));
    let mode = card_mode();
    if mode == 0 {
        return;
    }
    let frames = frames.max(1.0);
    let c: Vec<u64> = CARD.iter().map(|x| x.swap(0, Ordering::Relaxed)).collect();
    let v: Vec<u64> = VERIFY.iter().map(|x| x.swap(0, Ordering::Relaxed)).collect();
    tracing::info!(
        "texture readbacks (VICTORY_TEXBACK_CARD={}, round 28B), per frame: written without reading title memory {:.1} \
         ({:.3} MiB written, {:.3} MiB of the allocations not covered and left alone), fallbacks to the read {:.2}; \
         verify: compared {:.1}, bytes the covered-only image differs in {} (0 is the goal), texel bytes outside the \
         coverage {} (0), covered {:.3} of {:.3} MiB a frame",
        if mode == 1 { "1" } else { "verify" },
        c[0] as f64 / frames,
        c[1] as f64 / frames / 1048576.0,
        c[2] as f64 / frames / 1048576.0,
        c[3] as f64 / frames,
        v[0] as f64 / frames,
        v[1],
        v[2],
        v[3] as f64 / frames / 1048576.0,
        v[4] as f64 / frames / 1048576.0,
    );
}

/// Once the list has run, tile its texels back into the same title allocation.
pub(crate) fn land(back: &Back) {
    static COPIED: AtomicU64 = AtomicU64::new(0);
    static STALE: AtomicU64 = AtomicU64::new(0);
    // (Engineer T, for the coordinator: megafork item 3) The wait for every remap anywhere, timed.
    let waited = std::time::Instant::now();
    let _mapping = crate::watch::title_memory_reading();
    land_waited(waited.elapsed().as_nanos() as u64);
    let _ticket_guard = TICKETS.lock().unwrap_or_else(|e| e.into_inner());
    if !back.ticket.valid.load(Ordering::Acquire) {
        let skipped = STALE.fetch_add(1, Ordering::Relaxed) + 1;
        if skipped.is_power_of_two() {
            tracing::info!(skipped, "skipping texture readbacks whose title allocation changed");
        }
        return;
    }
    let (at, end) = back.range();
    let size = end - at;
    let mut tiled = vec![0u8; size];
    // (Round 28B, `VICTORY_TEXBACK_CARD`) 1: no read of title memory: the texels are tiled into zeros and only the
    // bytes the subresources cover are written ([`covered`]); verify: as before, and the covered-only image compared.
    let card = card_mode();
    // Keep title bytes the subresources do not cover.
    if card != 1 && !crate::host::read_into(at as *const u8, &mut tiled) {
        return;
    }
    let runs = if card != 0 { covered(back, size) } else { None };
    // (verify) The title's bytes as read, before the texels go over them.
    let orig = (card == 2 && runs.is_some()).then(|| tiled.clone());
    if card == 1 && runs.is_none() {
        // Fail closed: the coverage could not be made; read as before.
        CARD[3].fetch_add(1, Ordering::Relaxed);
        if !crate::host::read_into(at as *const u8, &mut tiled) {
            return;
        }
    }
    let mut data = std::ptr::null_mut();
    // SAFETY: our read-back buffer, written by the list that has run.
    unsafe {
        if back.buffer.Map(0, None, Some(&mut data)).is_err() || data.is_null() {
            return;
        }
    }
    for (i, (footprint, &rows)) in back.footprints.iter().zip(&back.rows).enumerate() {
        let (mip, slice) = (i as u32 % back.mips, i as u32 / back.mips);
        let f = footprint.Footprint;
        let pitch = f.RowPitch as usize;
        let len = pitch * rows as usize * f.Depth as usize;
        // SAFETY: the subresource's part of the mapped buffer.
        let linear = unsafe { std::slice::from_raw_parts(data.cast::<u8>().add(footprint.Offset as usize), len) };
        if let Err(e) = back.layout.tile(&mut tiled, mip, slice, linear, pitch, pitch * rows as usize) {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| tracing::warn!(?e, mip, slice, "a texture copied back could not be tiled"));
            // SAFETY: mapped above.
            unsafe { back.buffer.Unmap(0, None) };
            return;
        }
    }
    // SAFETY: mapped above.
    unsafe { back.buffer.Unmap(0, None) };
    match (card, runs) {
        (1, Some(runs)) => {
            // Only what the card's texels cover: no title byte is read.
            let mut written = 0u64;
            for &(from, to) in runs.iter() {
                crate::host::copy_mapped((at + from) as *mut u8, tiled[from..].as_ptr(), to - from, true);
                written += (to - from) as u64;
            }
            CARD[0].fetch_add(1, Ordering::Relaxed);
            CARD[1].fetch_add(written, Ordering::Relaxed);
            CARD[2].fetch_add(size as u64 - written, Ordering::Relaxed);
        }
        (2, Some(runs)) => {
            // Verify: the image `1` would leave (title bytes outside the runs, the texels inside) against this one,
            // which was tiled over the title's bytes; and whether the texels write anything outside the runs.
            let orig = orig.unwrap_or_default();
            let mut own = vec![0u8; size];
            let mut inside = vec![false; size];
            for &(from, to) in runs.iter() {
                inside[from..to].fill(true);
            }
            let mut retiled = vec![0u8; size];
            let mut ok = true;
            if let Some(data) = map(back) {
                for (i, (footprint, &rows)) in back.footprints.iter().zip(&back.rows).enumerate() {
                    let (mip, slice) = (i as u32 % back.mips, i as u32 / back.mips);
                    let f = footprint.Footprint;
                    let pitch = f.RowPitch as usize;
                    let len = pitch * rows as usize * f.Depth as usize;
                    // SAFETY: the subresource's part of the mapped buffer.
                    let linear = unsafe { std::slice::from_raw_parts(data.add(footprint.Offset as usize), len) };
                    ok &= back.layout.tile(&mut retiled, mip, slice, linear, pitch, pitch * rows as usize).is_ok();
                }
                // SAFETY: mapped by `map`.
                unsafe { back.buffer.Unmap(0, None) };
            } else {
                ok = false;
            }
            if ok && orig.len() == size {
                for i in 0..size {
                    own[i] = if inside[i] { retiled[i] } else { orig[i] };
                }
                let differ = own.iter().zip(&tiled).filter(|(a, b)| a != b).count() as u64;
                let outside_written = retiled.iter().zip(&inside).filter(|&(&b, &inn)| !inn && b != 0).count() as u64;
                VERIFY[0].fetch_add(1, Ordering::Relaxed);
                VERIFY[1].fetch_add(differ, Ordering::Relaxed);
                VERIFY[2].fetch_add(outside_written, Ordering::Relaxed);
                VERIFY[3].fetch_add(inside.iter().filter(|&&x| x).count() as u64, Ordering::Relaxed);
                VERIFY[4].fetch_add(size as u64, Ordering::Relaxed);
            }
            crate::host::copy_mapped(at as *mut u8, tiled.as_ptr(), size, true);
        }
        _ => crate::host::copy_mapped(at as *mut u8, tiled.as_ptr(), size, true),
    }
    let copied = COPIED.fetch_add(1, Ordering::Relaxed) + 1;
    if copied == 1 || copied.is_multiple_of(128) {
        tracing::info!(copied, bytes = size, "texture readback landed");
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_readbacks_for_changed_allocations_are_invalidated() {
        let first = track(91, 0x1000, 0x2000);
        let next = track(92, 0x2000, 0x3000);
        let far = track(93, 0x4000, 0x5000);

        remapped(0x0f00, 0x200);
        assert!(!first.valid.load(Ordering::Acquire));
        assert!(next.valid.load(Ordering::Acquire));
        replaced(0x2000);
        assert!(!next.valid.load(Ordering::Acquire));
        assert!(far.valid.load(Ordering::Acquire));

        released(93);
        assert!(!far.valid.load(Ordering::Acquire));
        assert!(track(94, 0x2000, 0x3000).valid.load(Ordering::Acquire));
    }
}
