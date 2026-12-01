//! Gives isolated buffer ranges to the GPU until their first CPU access.
//! Each range restores its own shadow and write guards after a readback.

use super::*;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use windows::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
    PAGE_WRITECOPY, VirtualProtect, VirtualQuery,
};

#[derive(Clone, Copy)]
struct Window {
    start: usize,
    bytes: usize,
    frame: u64,
}

#[derive(Clone, Copy)]
struct Request {
    buffer: Window,
    part: Option<Window>,
}

impl Request {
    fn parse(value: &str) -> Option<Self> {
        Self::parse_span(value, false)
    }

    fn parse_span(value: &str, relative: bool) -> Option<Self> {
        let value = value.trim();
        let (span, frame) = value.split_once('@').unwrap_or((value, "2048"));
        let mut fields = span.split(',');
        let hex = |s: &str| usize::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok();
        let (start, bytes, frame) = (
            hex(fields.next()?)?,
            hex(fields.next()?)?,
            frame.parse().ok()?,
        );
        let page = crate::watch::PAGE;
        if (!relative && start == 0) || bytes == 0 || !start.is_multiple_of(page) {
            return None;
        }
        let end = start.checked_add(bytes)?;
        let buffer = Window {
            start,
            bytes,
            frame,
        };
        let part = if let Some(offset) = fields.next() {
            let start = start.checked_add(hex(offset)?)?;
            let bytes = hex(fields.next()?)?;
            if bytes == 0
                || !start.is_multiple_of(page)
                || !bytes.is_multiple_of(page)
                || start.checked_add(bytes)? > end
                || fields.next().is_some()
            {
                return None;
            }
            Some(Window {
                start,
                bytes,
                frame,
            })
        } else {
            if !bytes.is_multiple_of(page) {
                return None;
            }
            None
        };
        Some(Self { buffer, part })
    }

    fn at(self, base: usize) -> Option<Self> {
        base.checked_add(self.buffer.bytes)?;
        let part = match self.part {
            Some(p) => Some(Window {
                start: base.checked_add(p.start.checked_sub(self.buffer.start)?)?,
                ..p
            }),
            None => None,
        };
        Some(Self { buffer: Window { start: base, ..self.buffer }, part })
    }
}

enum RequestSource {
    Address(Request),
    /// Offset from the base of the write-combined arena, independent of where
    /// the OS placed it. An explicit slice can lie within a larger tagged section.
    Arena(Request),
    /// A unique registered buffer of this size whose first page maps to the
    /// given section offset. Only an explicitly named, contiguous slice is owned.
    Section(Request),
    /// (Copy-back investigation) `size+<bytes>[@frame]`: the one registered
    /// buffer of exactly this size, wherever it lies, whole (no slice): the
    /// Series X layout has no wc arena of `VICTORY_WC_ARENA_MB`'s size, so its
    /// 90 MiB never-read buffer cannot be named by `wc+`. Owned as an address
    /// request once found; nothing if no buffer, or more than one, has the size.
    Size(Request),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Address,
    Arena(crate::inplace::WcDemandWindow),
    Section { base: usize, section: usize, offset: u64 },
}

/// Count registered buffers before checking the physical mapping. An
/// additional registration of the same width makes the request ambiguous,
/// even if both registrations use the same address.
fn unique_buffer(spans: &[(u64, u64, bool)], bytes: usize) -> Option<usize> {
    let mut matches = spans.iter().filter(|&&(_, size, loose)| !loose && size == bytes as u64);
    let &(start, _, _) = matches.next()?;
    matches.next().is_none().then_some(start as usize)
}

impl RequestSource {
    fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        if let Some(spec) = value.strip_prefix("section+") {
            return Request::parse_span(spec, true).filter(|r| r.part.is_some()).map(Self::Section);
        }
        if let Some(spec) = value.strip_prefix("wc+") {
            return Request::parse_span(spec, true).map(Self::Arena);
        }
        if let Some(spec) = value.strip_prefix("size+") {
            let (bytes, frame) = spec.split_once('@').unwrap_or((spec, "2048"));
            let bytes = usize::from_str_radix(bytes.trim().trim_start_matches("0x"), 16).ok()?;
            if bytes == 0 || !bytes.is_multiple_of(crate::watch::PAGE) {
                return None;
            }
            let buffer = Window { start: 0, bytes, frame: frame.trim().parse().ok()? };
            return Some(Self::Size(Request { buffer, part: None }));
        }
        Request::parse(value).map(Self::Address)
    }

    fn request(&self) -> &Request {
        match self {
            Self::Address(r) | Self::Arena(r) | Self::Section(r) | Self::Size(r) => r,
        }
    }

    fn resolve(&self) -> Option<(Request, Origin)> {
        match *self {
            Self::Address(r) => Some((r, Origin::Address)),
            Self::Size(r) => {
                let base = unique_buffer(&crate::shadow::spans(), r.buffer.bytes)?;
                if !base.is_multiple_of(crate::watch::PAGE) {
                    return None;
                }
                Some((r.at(base)?, Origin::Address))
            }
            Self::Arena(r) => {
                let source = crate::inplace::wc_demand_window(r.buffer.start, r.buffer.bytes, r.part.map(|p| (p.start, p.bytes)))?;
                Some((r.at(source.arena_base.checked_add(r.buffer.start)?)?, Origin::Arena(source)))
            }
            Self::Section(r) => {
                let base = unique_buffer(&crate::shadow::spans(), r.buffer.bytes)?;
                let (section, offset) = crate::inplace::key_of(base)?;
                if !base.is_multiple_of(crate::watch::PAGE) || offset != r.buffer.start as u64 {
                    return None;
                }
                Some((r.at(base)?, Origin::Section { base, section, offset }))
            }
        }
    }
}

fn overlaps(a: Window, b: Window) -> bool {
    a.start < b.start + b.bytes && b.start < a.start + a.bytes
}

struct OwnedLayout {
    buffer_start: usize,
    window: Window,
    mapping: crate::inplace::DemandLayout,
}

struct Owner {
    source: RequestSource,
    id: AtomicU64,
    last_attempt: AtomicU64,
    retired: AtomicBool,
    verification_started: AtomicBool,
    skipped: AtomicU64,
    transfer: Mutex<Option<Transfer>>,
    owned: OnceLock<OwnedLayout>,
}

impl Owner {
    fn new(source: RequestSource) -> Self {
        Self {
            source,
            id: AtomicU64::new(0),
            last_attempt: AtomicU64::new(u64::MAX),
            retired: AtomicBool::new(false),
            verification_started: AtomicBool::new(false),
            skipped: AtomicU64::new(0),
            transfer: Mutex::new(None),
            owned: OnceLock::new(),
        }
    }

    fn active(&self) -> Option<&OwnedLayout> {
        if self.id.load(Ordering::Acquire) == 0 {
            return None;
        }
        self.owned.get()
    }

    fn due(&self, frame: u64) -> bool {
        let last = self.last_attempt.load(Ordering::Relaxed);
        frame >= self.source.request().buffer.frame
            && !self.retired.load(Ordering::Relaxed)
            && self.id.load(Ordering::Acquire) == 0
            && (last == u64::MAX || frame.saturating_sub(last) >= 60)
    }
}

struct Configuration {
    owners: Box<[Owner]>,
    physical: bool,
}

fn parse_requests(value: &str) -> Option<Vec<RequestSource>> {
    let mut requests = Vec::<RequestSource>::new();
    for spec in value.split('|') {
        let request = RequestSource::parse(spec)?;
        if requests.iter().any(|other| match (&request, other) {
            (RequestSource::Address(a), RequestSource::Address(b))
            | (RequestSource::Arena(a), RequestSource::Arena(b))
            | (RequestSource::Section(a), RequestSource::Section(b)) => overlaps(a.buffer, b.buffer),
            (RequestSource::Size(a), RequestSource::Size(b)) => a.buffer.bytes == b.buffer.bytes,
            _ => false,
        }) {
            return None;
        }
        requests.push(request);
    }
    Some(requests)
}

fn configuration() -> &'static Configuration {
    static CONFIG: OnceLock<Configuration> = OnceLock::new();
    CONFIG.get_or_init(|| {
        let requests = std::env::var("VICTORY_DEMAND_READBACK")
            .ok()
            .and_then(|v| {
                let requests = parse_requests(&v);
                if requests.is_none() {
                    tracing::warn!("invalid VICTORY_DEMAND_READBACK buffer list");
                }
                requests
            })
            .unwrap_or_default();
        let physical = requests.iter().any(|r| r.request().part.is_some());
        let owners = requests.into_iter().map(Owner::new).collect();
        Configuration { owners, physical }
    })
}

static ACTIVE_COUNT: AtomicUsize = AtomicUsize::new(0);
static RETIRED_ANY: AtomicBool = AtomicBool::new(false);
static SUBMISSIONS: Mutex<()> = Mutex::new(());
static PHYSICAL_ACCESS: std::sync::RwLock<()> = std::sync::RwLock::new(());

struct Transfer {
    window: Window,
    shadow: Arc<crate::shadow::Shadow>,
    alias: usize,
    data: usize,
    _dst: ID3D12Resource,
    _allocator: ID3D12CommandAllocator,
    copy: ID3D12CommandList,
    fence: ID3D12Fence,
    event: usize,
}

impl Drop for Transfer {
    fn drop(&mut self) {
        // SAFETY: the event was created for this transfer.
        unsafe {
            let _ = CloseHandle(HANDLE(self.event as *mut _));
        }
    }
}

impl Transfer {
    fn prepare(
        host: &Host,
        window: Window,
        shadow: Arc<crate::shadow::Shadow>,
        alias: usize,
    ) -> Option<Self> {
        let (dst, data) = host.shared_buffer(window.bytes as u64)?;
        let (allocator, list) = host.make_prelude()?;
        // SAFETY: our prelude is closed. The two buffers remain live until
        // the transfer has finished, and their full range is in bounds.
        unsafe {
            list.Reset(&allocator, None).ok()?;
            let offset = shadow.offset(window.start as u64);
            list.CopyBufferRegion(&dst, 0, &shadow.buffer, offset, window.bytes as u64);
            list.Close().ok()?;
            let copy = list.cast().ok()?;
            let fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).ok()?;
            let event = CreateEventW(None, false, false, None).ok()?.0 as usize;
            Some(Self {
                window,
                shadow,
                alias,
                data: data as usize,
                _dst: dst,
                _allocator: allocator,
                copy,
                fence,
                event,
            })
        }
    }

    fn read(&self, host: &Host) -> bool {
        let event = HANDLE(self.event as *mut _);
        // SAFETY: the same queue orders this copy after the GPU writes
        // already submitted. Its fence and event belong to this transfer.
        unsafe {
            host.queue.ExecuteCommandLists(&[Some(self.copy.clone())]);
            if host.queue.Signal(&self.fence, 1).is_err()
                || self.fence.SetEventOnCompletion(1, event).is_err()
                || WaitForSingleObject(event, 10_000).0 != 0
                || host.device.GetDeviceRemovedReason().is_err()
            {
                return false;
            }
            let offset = self.window.start - self.shadow.span().0 as usize;
            self.shadow.demand_landed(
                offset,
                self.window.bytes,
                self.data as *const u8,
                self.alias as *mut u8,
            );
        }
        true
    }
}

pub(crate) fn active() -> bool {
    ACTIVE_COUNT.load(Ordering::Acquire) != 0
}

/// (C2) Whether `[at, at + bytes)` touches an active GPU-owned window. The told check and the card check leave
/// such ranges out: while armed nothing on the CPU writes there (the first CPU access hands the window back), so
/// there is nothing to check, and their reads were what handed S's windows back ("runtime read",
/// `cb-s-prison-probe2`), so checked runs measured S without them.
pub(crate) fn owns(at: usize, bytes: usize) -> bool {
    active()
        && bytes != 0
        && configuration().owners.iter().any(|owner| owner.active().is_some_and(|owned| touches(&owned.mapping.views, at, bytes)))
}

/// (C2) As [`resolve`], with the caller named in the line if a window is handed back.
pub(crate) fn resolve_by(at: usize, bytes: usize, reason: &'static str, by: &'static std::panic::Location<'static>) -> bool {
    if !owns(at, bytes) {
        return false;
    }
    tracing::info!(at = format_args!("{at:#x}"), bytes, reason, by = %by, "GPU-owned window touched by a reader of ours");
    resolve(at, bytes, reason)
}

/// A host queue submission may modify the current backing. Hold this only
/// across enqueueing, never while preparing lists or touching title memory.
pub(super) fn queue_submission() -> Option<std::sync::MutexGuard<'static, ()>> {
    (!configuration().owners.is_empty())
        .then(|| SUBMISSIONS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Pages covered by another shadow retain normal readback. Keep the longest
/// contiguous interval left after clipping away those complete pages.
fn isolate(window: Window, mut overlaps: Vec<Range<usize>>) -> Option<Window> {
    overlaps.sort_unstable_by_key(|span| span.start);
    let end = window.start + window.bytes;
    let mut at = window.start;
    let mut best = Window { bytes: 0, ..window };
    for span in overlaps.into_iter().chain(std::iter::once(end..end)) {
        let free = span.start.saturating_sub(at);
        if free > best.bytes {
            best.start = at;
            best.bytes = free;
        }
        at = at.max(span.end);
    }
    (best.bytes != 0).then_some(best)
}

/// Called under the submit lock. Settle older flights only if the read-only
/// eligibility check finds an available window; publication rechecks the aliases.
pub(super) fn arm(host: &Host, late: bool, settle: impl FnOnce()) {
    if !late || !relay_exact() {
        return;
    }
    let frame = crate::frame::current();
    let mut settle = Some(settle);
    for owner in &configuration().owners {
        if owner.due(frame) {
            let first = owner.last_attempt.swap(frame, Ordering::Relaxed) == u64::MAX;
            let Some((request, source)) = owner.source.resolve() else {
                if first && let RequestSource::Section(r) = owner.source {
                    tracing::info!(bytes = r.buffer.bytes, section_offset = r.buffer.start,
                        "no unique registered buffer at the requested physical section offset");
                }
                if first && let RequestSource::Size(r) = owner.source {
                    tracing::info!(bytes = r.buffer.bytes, "no unique registered buffer of the requested size (size+)");
                }
                continue;
            };
            if first && let RequestSource::Size(_) = owner.source {
                tracing::info!(
                    start = format_args!("{:#x}", request.buffer.start),
                    bytes = request.buffer.bytes,
                    "GPU-owned window selected by size (size+)"
                );
            }
            if source != Origin::Address && configuration().owners.iter().any(|other| {
                match (&other.source, source) {
                    (RequestSource::Address(r), _) => overlaps(r.buffer, request.buffer),
                    (RequestSource::Arena(_), Origin::Section { .. }) =>
                        other.source.resolve().is_some_and(|(r, _)| overlaps(r.buffer, request.buffer)),
                    _ => false,
                }
            }) {
                continue;
            }
            if let Some(window) = eligible_window(&request, first) {
                if let Some(settle) = settle.take() {
                    tracing::info!(
                        frame,
                        "settling older flights for an eligible GPU-owned window"
                    );
                    settle();
                }
                arm_window(host, owner, &request, source, window);
            }
        }
    }
}

fn eligible_window(request: &Request, first: bool) -> Option<Window> {
    let buffer = request.buffer;
    let search = request.part.unwrap_or(buffer);
    let search_end = search.start + search.bytes;
    let page = crate::watch::PAGE;
    let mut exact = 0;
    let mut overlaps = Vec::new();
    let mut spans = crate::shadow::spans();
    for &(at, bytes, loose) in &spans {
        let (at, bytes) = (at as usize, bytes as usize);
        if !loose && at == buffer.start && bytes == buffer.bytes {
            exact += 1;
        } else if at < search_end && at.saturating_add(bytes) > search.start {
            let lo = (at / page * page).max(search.start);
            let hi = at
                .saturating_add(bytes)
                .min(search_end)
                .next_multiple_of(page);
            overlaps.push(lo..hi);
        }
    }
    if exact != 1 {
        tracing::info!(exact, "GPU-owned window needs one exact registered buffer");
        return None;
    }
    if request.part.is_some() {
        spans.retain(|&(at, bytes, loose)| {
            loose || (at, bytes) != (buffer.start as u64, buffer.bytes as u64)
        });
        let conflicts =
            crate::inplace::demand_conflicts(search.start, search.bytes, &spans, first)?;
        let conflict_bytes: usize = conflicts.ranges.iter().map(Range::len).sum();
        if conflict_bytes != 0 {
            tracing::info!(
                target = format_args!("{:#x}+{:#x}", search.start, search.bytes),
                conflict_bytes,
                detailed_copies = conflicts.copies.len(),
                "GPU-owned window excluded pages shared with another renderer copy"
            );
        }
        for copy in conflicts.copies.into_iter().take(24) {
            let (at, len, loose) = copy.span;
            let backing = crate::shadow::demand_copy_kind(at, len, loose);
            tracing::info!(
                target = format_args!("{:#x}", search.start),
                conflicting = format_args!("{at:#x}+{len:#x}"),
                alias = format_args!("{:#x}", copy.first_alias),
                pages = copy.pages,
                kind = if loose { "window" } else { "buffer" },
                backing,
                "renderer copy shares physical pages with a GPU-owned candidate"
            );
            // (Diagnostics: the shared-buffer tracer is not in release builds.)
            #[cfg(feature = "diagnostics")]
            if !loose && backing == "VRAM" {
                crate::inplace::trace_shared_buffer_layout([
                    (buffer.start, buffer.bytes),
                    (at as usize, len as usize),
                ]);
            }
        }
        overlaps.extend(conflicts.ranges);
    }
    let Some(window) = isolate(search, overlaps) else {
        tracing::info!(
            target = format_args!("{:#x}", search.start),
            "other host copies cover the whole GPU-owned window"
        );
        return None;
    };
    Some(window)
}

fn arm_window(host: &Host, owner: &Owner, request: &Request, source: Origin, window: Window) {
    let buffer = request.buffer;
    let start = window.start;
    let end = start + window.bytes;
    let Some(shadow) = crate::shadow::find(buffer.start as u64, buffer.bytes as u64) else {
        return;
    };
    if !shadow.carded()
        || shadow.span() != (buffer.start as u64, buffer.bytes as u64)
        || shadow.writes_pending()
    {
        tracing::info!("GPU-owned window's exact shadow is still in use or lacks a card backing");
        return;
    }
    shadow.update(start, window.bytes);
    let clean_since = crate::watch::block_seq_now();
    if shadow
        .card_dirty_now()
        .iter()
        .any(|&(lo, hi)| buffer.start + lo < end && buffer.start + hi > start)
        || !shadow.nothing_new(start, window.bytes)
    {
        tracing::info!("GPU-owned window's CPU writes still need refresh");
        return;
    }
    // An explicit slice may share pages with views outside the buffer. Pin the
    // whole mapping catalogue while checking and establishing those guards.
    let mapping = if request.part.is_some() {
        crate::watch::title_memory_reading_now()
    } else {
        crate::watch::title_memory_reading_now_in(buffer.start, buffer.bytes)
    };
    let Some(_mapping) = mapping else {
        return;
    };
    // Recheck the selected address and backing while remapping is held.
    if source != Origin::Address && owner.source.resolve().map(|(_, origin)| origin) != Some(source)
    {
        return;
    }
    let _physical = if request.part.is_some() {
        let Ok(guard) = PHYSICAL_ACCESS.try_write() else {
            return;
        };
        Some(guard)
    } else {
        None
    };
    let layout = if request.part.is_some() {
        crate::inplace::demand_layout(start, window.bytes)
    } else {
        crate::inplace::isolated_demand_alias(buffer.start, buffer.bytes).and_then(|base| {
            let (section, offset) = crate::inplace::key_of(start)?;
            Some(crate::inplace::DemandLayout {
                section,
                offset,
                views: vec![start..end],
                ram: base + start - buffer.start,
                other_first: None,
            })
        })
    };
    let Some(layout) = layout else {
        tracing::info!("GPU-owned window cannot validate the backing and its aliases");
        return;
    };
    let expected = match source {
        Origin::Address => None,
        Origin::Arena(w) => Some((w.section, w.section_offset, request.part.unwrap_or(buffer).start)),
        Origin::Section { base, section, offset } => Some((section, offset, base)),
    };
    if expected.is_some_and(|(section, offset, base)| {
        section != layout.section || offset.checked_add((start - base) as u64) != Some(layout.offset)
    }) {
        return;
    }
    if configuration()
        .owners
        .iter()
        .any(|other| {
            other.id.load(Ordering::Acquire) == shadow.id() || other.active().is_some_and(|owned| {
                owned.mapping.section == layout.section
                    && layout.offset < owned.mapping.offset + owned.window.bytes as u64
                    && owned.mapping.offset < layout.offset + window.bytes as u64
            })
        })
    {
        tracing::info!("GPU-owned window overlaps another active physical range");
        return;
    }
    let mut guarded = false;
    crate::watch::with_demand_guard(start, end, &layout.views, || guarded = true);
    if !guarded {
        tracing::info!("GPU-owned window is not fully write-guarded");
        return;
    }
    let Some(transfer) = Transfer::prepare(host, window, shadow.clone(), layout.ram) else {
        return;
    };
    let mut armed = false;
    crate::shadow::with_demand_spans(&shadow, |spans| {
        let exact = |&&(at, bytes, loose): &&(u64, u64, bool)| {
            !loose && (at, bytes) == (buffer.start as u64, buffer.bytes as u64)
        };
        if matches!(source, Origin::Section { .. }) && unique_buffer(spans, buffer.bytes) != Some(buffer.start) {
            tracing::info!("section-selected buffer became ambiguous before publication");
            return;
        }
        if spans.iter().filter(exact).count() != 1
            || spans
                .iter()
                .filter(|span| !exact(span))
                .any(|&(at, bytes, _)| {
                    layout.views.iter().any(|view| {
                        at < view.end as u64 && at.saturating_add(bytes) > view.start as u64
                    })
                })
        {
            tracing::info!("GPU-owned window overlaps a renderer copy at publication");
            return;
        }
        crate::watch::with_demand_guard(start, end, &layout.views, || {
            if !crate::watch::blocks_unchanged_since(start, end, clean_since) {
                return;
            }
            let mut active = owner.transfer.lock().unwrap_or_else(|e| e.into_inner());
            if owner.owned.get().is_some() {
                return;
            }
            let owned = owner.owned.get_or_init(|| OwnedLayout {
                buffer_start: buffer.start,
                window,
                mapping: crate::inplace::DemandLayout {
                    section: layout.section,
                    offset: layout.offset,
                    views: layout.views.clone(),
                    ram: layout.ram,
                    other_first: layout.other_first,
                },
            });
            let id = transfer.shadow.id();
            *active = Some(transfer);
            owner.id.store(id, Ordering::Release);
            ACTIVE_COUNT.fetch_add(1, Ordering::Release);
            for (i, view) in owned.mapping.views.iter().enumerate() {
                if !protect(view.start, view.len(), PAGE_NOACCESS) {
                    if !restore_protection(&owned.mapping.views[..i]) {
                        fail(format_args!(
                            "GPU-owned window could not roll back alias protection"
                        ));
                    }
                    owner.retire();
                    *active = None;
                    return;
                }
            }
            armed = true;
        });
    });
    if armed {
        tracing::info!(
            start = format_args!("{start:#x}"),
            bytes = window.bytes,
            excluded = buffer.bytes - window.bytes,
            views = layout.views.len(),
            section = format_args!("{:#x}", layout.section),
            section_offset = format_args!("{:#x}", layout.offset),
            buffer_start = format_args!("{:#x}", buffer.start),
            arena_window = matches!(source, Origin::Arena(_)),
            section_selected = matches!(source, Origin::Section { .. }),
            "GPU-owned window armed"
        );
    } else {
        tracing::info!("GPU-owned window could not set the required protection");
    }
}

fn restore_protection(views: &[Range<usize>]) -> bool {
    views
        .iter()
        .all(|view| protect(view.start, view.len(), PAGE_READONLY))
}

fn touches(views: &[Range<usize>], at: usize, bytes: usize) -> bool {
    let end = at.saturating_add(bytes);
    let (Some(first), Some(last)) = (views.first(), views.last()) else {
        return false;
    };
    if bytes == 0 || at >= last.end || end <= first.start {
        return false;
    }
    if views.len() == 1 {
        return true;
    }
    let next = views.partition_point(|view| view.end <= at);
    views.get(next).is_some_and(|view| view.start < end)
}

pub(crate) fn resolve_section(section: usize, offset: u64, bytes: usize, reason: &'static str) {
    if !active() || bytes == 0 {
        return;
    }
    for owner in &configuration().owners {
        if let Some(owned) = owner.active()
            && section == owned.mapping.section
            && offset < owned.mapping.offset + owned.window.bytes as u64
            && offset.saturating_add(bytes as u64) > owned.mapping.offset
        {
            owner.resolve(owned, owned.window.start, reason);
        }
    }
}

/// DirectStorage writes through a private section view, bypassing CPU address
/// faults. Pin this access through the actual write before ownership can arm.
pub fn physical_access() -> Option<std::sync::RwLockReadGuard<'static, ()>> {
    configuration()
        .physical
        .then(|| PHYSICAL_ACCESS.read().unwrap_or_else(|e| e.into_inner()))
}

pub fn physical_pages_used(section: usize, offset: u64, bytes: usize) {
    resolve_section(section, offset, bytes, "physical pages accessed or mapped");
}

fn protect(start: usize, bytes: usize, flags: u32) -> bool {
    let mut old = 0;
    // SAFETY: the exact mapped view is pinned by the arm/restore protocol.
    unsafe { VirtualProtect(start as *const _, bytes, flags, &mut old) != 0 }
}

pub(crate) fn owned_part(
    shadow: &crate::shadow::Shadow,
    at: usize,
    bytes: usize,
) -> Option<Range<usize>> {
    let (_, window) = matching_owner(shadow)?;
    let lo = at.max(window.start);
    let hi = at.saturating_add(bytes).min(window.start + window.bytes);
    (lo < hi).then_some(lo..hi)
}

fn matching_owner(shadow: &crate::shadow::Shadow) -> Option<(&'static Owner, Window)> {
    if !active() {
        return None;
    }
    let id = shadow.id();
    configuration().owners.iter().find_map(|owner| {
        if owner.id.load(Ordering::Acquire) == id {
            Some((owner, owner.owned.get()?.window))
        } else {
            None
        }
    })
}

pub(super) fn defer(shadow: &crate::shadow::Shadow, at: usize, bytes: usize) -> bool {
    let Some((owner, window)) = matching_owner(shadow) else {
        return false;
    };
    if at < window.start || at.saturating_add(bytes) > window.start + window.bytes {
        return false;
    }
    let total = owner.skipped.fetch_add(bytes as u64, Ordering::Relaxed);
    if total / (1 << 30) != (total + bytes as u64) / (1 << 30) {
        tracing::info!(
            start = format_args!("{:#x}", window.start),
            bytes = total + bytes as u64,
            "GPU-owned window readback deferred"
        );
    }
    true
}

#[derive(Clone, Copy)]
enum VerifyBuffer {
    Address(usize),
    ArenaOffset(usize),
    SectionOffset(usize),
}

impl VerifyBuffer {
    fn matches(self, source: &RequestSource, buffer_start: usize) -> bool {
        match self {
            Self::Address(at) => buffer_start == at,
            Self::ArenaOffset(offset) => {
                matches!(source, RequestSource::Arena(r) if r.buffer.start == offset)
            }
            Self::SectionOffset(offset) => matches!(source, RequestSource::Section(r) if r.buffer.start == offset),
        }
    }
}

fn parse_verification(value: &str) -> Option<(u64, Option<VerifyBuffer>)> {
    let Some((frame, selector)) = value.split_once('@') else {
        return Some((value.parse().ok()?, None));
    };
    let hex = |s: &str| usize::from_str_radix(s.trim_start_matches("0x"), 16).ok();
    let select = if let Some(offset) = selector.strip_prefix("wc+") {
        VerifyBuffer::ArenaOffset(hex(offset)?)
    } else if let Some(offset) = selector.strip_prefix("section+") {
        VerifyBuffer::SectionOffset(hex(offset)?)
    } else {
        VerifyBuffer::Address(hex(selector)?)
    };
    Some((frame.parse().ok()?, Some(select)))
}

pub(super) fn verify_return() {
    if !active() {
        return;
    }
    static VERIFY: OnceLock<Option<(u64, Option<VerifyBuffer>)>> = OnceLock::new();
    let Some((at_frame, select)) = *VERIFY.get_or_init(|| {
        let value = std::env::var("VICTORY_DEMAND_VERIFY_FRAME").ok()?;
        parse_verification(&value)
    }) else {
        return;
    };
    let frame = crate::frame::current();
    if frame < at_frame {
        return;
    }
    let Some((owner, owned)) = configuration()
        .owners
        .iter()
        .filter_map(|owner| Some((owner, owner.active()?)))
        .find(|(owner, owned)| select.is_none_or(|s| s.matches(&owner.source, owned.buffer_start)))
    else {
        return;
    };
    if !owner.verification_started.swap(true, Ordering::Relaxed) {
        let ready = Arc::new(std::sync::Barrier::new(2));
        let start = owned.window.start;
        let other = owned.mapping.other_first.unwrap_or(start);
        for (reader, at) in [start, other].into_iter().enumerate() {
            let ready = ready.clone();
            std::thread::spawn(move || {
                ready.wait();
                // SAFETY: the test uses an armed, live mapping in the cell.
                // The handler must materialize the bytes and retry the load.
                let byte = unsafe { std::ptr::read_volatile(at as *const u8) };
                if !owner.retired.load(Ordering::Acquire) {
                    fail(format_args!(
                        "verification read did not return the GPU-owned window to RAM"
                    ));
                }
                tracing::info!(
                    at = format_args!("{at:#x}"),
                    reader,
                    byte,
                    frame,
                    "GPU-owned window verification read completed"
                );
            });
        }
    }
}

pub(crate) fn cpu_fault(at: usize, write: bool) -> bool {
    if resolve(at, 1, "CPU page access") {
        return true;
    }
    // A concurrent read may have faulted before handoff and entered its
    // handler after handoff. Retry only if the page is already readable.
    if write
        || !RETIRED_ANY.load(Ordering::Acquire)
        || !configuration().owners.iter().any(|owner| {
            owner.retired.load(Ordering::Acquire)
                && owner
                    .owned
                    .get()
                    .is_some_and(|owned| touches(&owned.mapping.views, at, 1))
        })
    {
        return false;
    }
    let mut info = std::mem::MaybeUninit::<MEMORY_BASIC_INFORMATION>::uninit();
    // SAFETY: VirtualQuery fills the memory information on success.
    unsafe {
        VirtualQuery(
            at as *const _,
            info.as_mut_ptr(),
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        ) != 0
            && {
                let info = info.assume_init();
                info.State == MEM_COMMIT
                    && matches!(
                        info.Protect,
                        PAGE_READONLY | PAGE_READWRITE | PAGE_WRITECOPY
                    )
            }
    }
}

/// The backing is made current before any CPU path is allowed to see it.
/// This takes neither the submission/queue-order mutexes nor the guards lock.
pub(crate) fn resolve(at: usize, bytes: usize, reason: &'static str) -> bool {
    if !active() || bytes == 0 {
        return false;
    }
    let mut restored = false;
    for owner in &configuration().owners {
        if let Some(owned) = owner.active()
            && touches(&owned.mapping.views, at, bytes)
        {
            restored |= owner.resolve(owned, at, reason);
        }
    }
    restored
}

impl Owner {
    fn retire(&self) {
        self.retired.store(true, Ordering::Release);
        RETIRED_ANY.store(true, Ordering::Release);
        self.id.store(0, Ordering::Release);
        ACTIVE_COUNT.fetch_sub(1, Ordering::Release);
    }

    fn resolve(&self, owned: &OwnedLayout, at: usize, reason: &'static str) -> bool {
        let mut active = self.transfer.lock().unwrap_or_else(|e| e.into_inner());
        let Some(transfer) = active.as_ref() else {
            // A simultaneous CPU fault waited for the same handoff.
            return self.retired.load(Ordering::Acquire);
        };
        let began = std::time::Instant::now();
        // Serialize the snapshot with graphics submissions. Earlier relay
        // work can retire while the queue reaches this fence.
        let submissions = SUBMISSIONS.lock().unwrap_or_else(|e| e.into_inner());
        if !host().is_some_and(|host| transfer.read(host))
            || !restore_protection(&owned.mapping.views)
        {
            fail(format_args!(
                "GPU-owned window could not restore {:#x} for {reason}",
                owned.window.start
            ));
        }
        self.retire();
        drop(submissions);
        *active = None;
        tracing::info!(
            start = format_args!("{:#x}", owned.window.start),
            at = format_args!("{at:#x}"),
            reason,
            restored = owned.window.bytes,
            skipped = self.skipped.load(Ordering::Relaxed),
            ms = began.elapsed().as_secs_f64() * 1000.0,
            "GPU-owned window returned to normal readback"
        );
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::PAGE;

    #[test]
    fn section_selection_requires_one_registered_buffer_and_an_explicit_slice() {
        let width = 0x3200000;
        let first = (0x10000000, width as u64, false);
        let second = (0x90000000, width as u64, false);
        let loose = (0x20000000, width as u64, true);
        let smaller = (0x30000000, 0x10000, false);
        assert_eq!(unique_buffer(&[loose, smaller], width), None);
        assert_eq!(unique_buffer(&[smaller, first, loose], width), Some(first.0 as usize));
        assert_eq!(unique_buffer(&[first, second], width), None);
        assert_eq!(unique_buffer(&[first, first], width), None);

        let source = RequestSource::parse("section+0xfcb0000,0x3200000,0x30000,0x1f0000@2050").unwrap();
        let moved = source.request().at(second.0 as usize).unwrap();
        let part = moved.part.unwrap();
        assert_eq!((moved.buffer.start, moved.buffer.bytes), (second.0 as usize, width));
        assert_eq!((part.start, part.bytes, part.frame), (second.0 as usize + 0x30000, 0x1f0000, 2050));
        assert!(source.request().at(usize::MAX - 0x10000).is_none());
        assert!(RequestSource::parse("section+0xfcb0000,0x3200000").is_none());
        assert!(parse_requests("section+0,0x30000,0,0x10000|section+0x10000,0x20000,0,0x10000").is_none());
        let (_, verify) = parse_verification("5100@section+0xfcb0000").unwrap();
        assert!(verify.unwrap().matches(&source, second.0 as usize));
        let (_, wrong) = parse_verification("5100@wc+0xfcb0000").unwrap();
        assert!(!wrong.unwrap().matches(&source, second.0 as usize));
    }

    #[test]
    fn verification_can_select_one_relocated_arena_buffer() {
        let arena = RequestSource::parse("wc+0x10000,0x20000").unwrap();
        let other = RequestSource::parse("wc+0x17d10000,0x20000").unwrap();
        let address = RequestSource::parse("0x10000,0x20000").unwrap();
        let (frame, select) = parse_verification("4200@wc+0x10000").unwrap();
        let select = select.unwrap();
        assert_eq!(frame, 4200);
        assert!(select.matches(&arena, 0x88010000));
        assert!(!select.matches(&other, 0x88010000));
        assert!(!select.matches(&address, 0x10000));
        let (_, at) = parse_verification("4200@0x88010000").unwrap();
        assert!(at.unwrap().matches(&arena, 0x88010000));
        assert!(!at.unwrap().matches(&address, 0x10000));
        assert!(matches!(parse_verification("4200"), Some((4200, None))));
        for invalid in ["4200@wc+", "4200@", "4200@wc+abcd@1", "x@wc+0"] {
            assert!(parse_verification(invalid).is_none());
        }
    }

    #[test]
    fn combined_request_preserves_each_buffer_slice_and_start_frame() {
        let requests =
            parse_requests("0x10000,0x20000@1800|0x80000,0x40000,0x10000,0x20000").unwrap();
        let [RequestSource::Address(first), RequestSource::Address(second)] = requests.as_slice() else {
            panic!("expected two address requests")
        };
        assert_eq!(
            (first.buffer.start, first.buffer.bytes, first.buffer.frame),
            (PAGE, 2 * PAGE, 1800)
        );
        assert!(first.part.is_none());
        let part = second.part.unwrap();
        assert_eq!(
            (part.start, part.bytes, part.frame),
            (9 * PAGE, 2 * PAGE, 2048)
        );
        assert!(parse_requests("0x10000,0x20000|0x20000,0x40000").is_none());
        assert!(parse_requests("0x10000,0x20000|").is_none());
        assert!(parse_requests("0x10000,0x20000,0x10000,0x20000").is_none());
    }

    #[test]
    fn arena_request_is_relative_and_requires_a_whole_aligned_window() {
        let specs = parse_requests("wc+0x22210000,0x5a00000@2070|0xfb2600000,0x3200000,0,0x8a0000@2048").unwrap();
        assert!(matches!(specs.as_slice(), [
            RequestSource::Arena(Request { buffer: Window { start: 0x22210000, bytes: 0x5a00000, frame: 2070 }, part: None }),
            RequestSource::Address(Request { part: Some(_), .. })
        ]));
        assert!(RequestSource::parse("wc+0,0x10000").is_some());
        for spec in [
            "wc+0x12,0x10000", "wc+0x10000,0x1", "wc+0,0",
            "wc+0xffffffffffff0000,0x10000", "wc+0,0x10000@x", "wc+0,0x10000|wc+0,0x10000",
        ] {
            assert!(parse_requests(spec).is_none(), "{spec}");
        }
    }

    #[test]
    fn size_request_names_a_whole_page_multiple_and_one_owner_per_size() {
        let specs = parse_requests("size+0x5a00000@2100|wc+0x10000,0x1412200,0,0x1410000@2048").unwrap();
        assert!(matches!(specs.as_slice(), [
            RequestSource::Size(Request { buffer: Window { start: 0, bytes: 0x5a00000, frame: 2100 }, part: None }),
            RequestSource::Arena(_)
        ]));
        assert!(matches!(RequestSource::parse("size+0x10000"), Some(RequestSource::Size(Request { buffer: Window { frame: 2048, .. }, .. }))));
        for spec in ["size+0", "size+0x1001", "size+0x10000@x", "size+0x10000|size+0x10000"] {
            assert!(parse_requests(spec).is_none(), "{spec}");
        }
    }

    #[test]
    fn allocator_relative_explicit_slices_keep_exact_spans_and_allow_adjacent_owners() {
        let requests = parse_requests("wc+0x22210000,0x5a00000,0,0x5a00000@2048|wc+0x27c10000,0xc042c0,0,0xc00000@2048").unwrap();
        let [RequestSource::Arena(first), RequestSource::Arena(second)] = requests.as_slice() else {
            panic!("expected two allocator-relative requests")
        };
        assert_eq!((first.buffer.start, first.part.unwrap().bytes), (0x22210000, 0x5a00000));
        assert_eq!((second.buffer.start, second.buffer.bytes), (0x27c10000, 0xc042c0));
        assert_eq!((second.part.unwrap().start, second.part.unwrap().bytes), (0x27c10000, 0xc00000));
        assert!(RequestSource::parse("wc+0,0x10000,0,0x10000").is_some());
        for spec in [
            "wc+0,0x20000,0,0x10000|wc+0x10000,0x20000,0,0x10000",
            "wc+0x27c10000,0xc042c0,0,0xc10000",
            "wc+0x27c10000,0xc042c0,0,0xc042c0",
            "wc+0x27c10000,0xc042c0,1,0xc00000",
            "wc+0,0x20000,0xffffffffffff0000,0x10000",
        ] {
            assert!(parse_requests(spec).is_none(), "{spec}");
        }
    }

    #[test]
    fn partial_last_page_requires_an_explicit_whole_page_slice() {
        assert!(Request::parse("0x1000d60000,0x708000").is_none());
        assert!(Request::parse("0x1000d60000,0x708000,0x1d0000,0x538000").is_none());
        assert!(Request::parse("0x1000d60000,0x708000,0x1d0000,0x540000").is_none());
        let request = Request::parse("0x1000d60000,0x708000,0x1d0000,0x530000").unwrap();
        assert_eq!(request.buffer.bytes, 0x708000);
        let part = request.part.unwrap();
        assert_eq!((part.start, part.bytes), (0x1000f30000, 0x530000));
    }

    #[test]
    fn overlap_leaves_longest_exclusive_interval() {
        let window = Window {
            start: PAGE,
            bytes: 11 * PAGE,
            frame: 2048,
        };
        let kept = isolate(
            window,
            vec![6 * PAGE..8 * PAGE, 3 * PAGE..5 * PAGE, 4 * PAGE..7 * PAGE],
        )
        .unwrap();
        assert_eq!(
            (kept.start, kept.bytes, kept.frame),
            (8 * PAGE, 4 * PAGE, 2048)
        );
    }

    #[test]
    fn fully_overlapped_window_keeps_ordinary_readback() {
        let window = Window {
            start: PAGE,
            bytes: 4 * PAGE,
            frame: 2048,
        };
        assert!(isolate(window, vec![2 * PAGE..5 * PAGE, PAGE..3 * PAGE]).is_none());
    }

    #[test]
    fn address_lookup_handles_aliases_and_gaps() {
        let views = [PAGE..3 * PAGE, 7 * PAGE..8 * PAGE, 10 * PAGE..11 * PAGE];
        assert!(touches(&views, PAGE, 1));
        assert!(touches(&views, 6 * PAGE, PAGE + 1));
        assert!(!touches(&views, 6 * PAGE, PAGE));
        assert!(!touches(&views, 7 * PAGE, 0));
        assert!(!touches(&views, 11 * PAGE, 1));
        assert!(touches(&views[..1], PAGE - 1, 2));
        assert!(!touches(&views[..1], PAGE - 1, 1));
        assert!(!touches(&[], PAGE, 1));
    }
}
