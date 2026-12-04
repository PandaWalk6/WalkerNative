//! (Engineer T, `fault-sites\textures-told.md`) Textures told changed at the write, instead of discovered:
//! `VICTORY_TEX_TOLD` = unset/`0` off (as before), `verify`, `1`. Live in a `VICTORY_AB` list in diagnostics builds.
//!
//! **What is told.** Every writer of title memory whose range and moment we know exactly tells it here, after its
//! bytes are in: our DirectStorage (a page destination at every title address that shows the pages, a plain one at
//! its address: `crate::dstorage_wrote`, from the HLE at completion, before the status entry the title polls), every
//! writer of ours (`crate::pagekinds::ours`: kernel file reads, our copies and list copies, landings of shader
//! writes, mapping changes), the title's hooked writers (`crate::ledger::told::tell`: its memcpy/memmove/memset
//! imports, lock windows, allocator hand-outs), and the card's writes declared over the wc arena (landed). A tell
//! stamps a generation on each 4 KiB page of the range in a table that exists only where textures live (1 GiB
//! leaves made when a texture's staging buffer is made); a tell through an address whose 64 KiB page the title
//! also shows elsewhere (its CPU and GPU views of one physical page) is stamped at every such address.
//!
//! **What is asked.** A texture's refresh (`texture::Staging::refresh_timed`) asks [`look`]: the newest stamp over
//! its pages, against the generation it last read its bytes at. With `1`, a texture in view memory (where today
//! the guard is asked and a hash is taken every eighth frame, for its first 64 frames and when hot at every check)
//! is read only when told since: no guard asking, no turn, young or hot hash. Read on a tell it is hashed and
//! detiled as on a guard's word. A small safety net ([`net_turn`], `VICTORY_TEX_TOLD_NET_KB`, default 1024 KiB a
//! frame) hashes one texture in 64 frames by address and counts a change no tell named (must be 0); such a texture
//! goes back to the guard for good. Movie planes (linear R8, written by the title's video decoder every frame) and
//! textures in write-watched memory stay as they are.
//!
//! **`verify`.** The old path decides everything; where a tell says changed and the guard would not have looked,
//! the hash is taken too. Counted: every change the hash finds with no tell since the texture's last read (UNTOLD:
//! must be 0; named, with the title code that faulted on its pages' guards since), every tell the hash did not
//! confirm, and what `1` would have passed over. Also the writer census: changed textures and bytes by who told.
//!
//! Tells are recorded in every phase once the switch is set or named in `VICTORY_AB` (a phase change never loses
//! one); the told path decides only in the on phases.

use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering::{AcqRel, Acquire, Relaxed, Release}};
use std::sync::{Mutex, OnceLock};

// ---- the switch --------------------------------------------------------------------------------------------------

fn own() -> u8 {
    static M: OnceLock<u8> = OnceLock::new();
    *M.get_or_init(|| {
        let m = match std::env::var("VICTORY_TEX_TOLD").ok().as_deref().map(str::trim) {
            Some("1") => 1,
            Some("verify") => 2,
            _ => 0,
        };
        m
    })
}

#[cfg(feature = "diagnostics")]
fn ab_bit() -> Option<u32> {
    static B: OnceLock<Option<u32>> = OnceLock::new();
    *B.get_or_init(|| crate::ab::bit("VICTORY_TEX_TOLD"))
}

/// 0 off, 1 on, 2 verify, now (in a `VICTORY_AB` off phase: 0).
#[inline]
pub(crate) fn mode() -> u8 {
    #[cfg(feature = "diagnostics")]
    if let Some(bit) = ab_bit() {
        if !crate::ab::on(bit) {
            return 0;
        }
        return if own() != 0 { own() } else { 1 };
    }
    own()
}

/// Tells are recorded: the switch is set, or named in `VICTORY_AB`.
#[inline]
pub(crate) fn configured() -> bool {
    static C: OnceLock<bool> = OnceLock::new();
    *C.get_or_init(|| {
        #[cfg(feature = "diagnostics")]
        let named = ab_bit().is_some();
        #[cfg(not(feature = "diagnostics"))]
        let named = false;
        let on = own() != 0 || named;
        if on {
            tracing::warn!(
                "TEXTURES TOLD (engineer T): VICTORY_TEX_TOLD={}{}: texture writes told at the write (DirectStorage, ours, the title's hooked writers, mapping changes); line 'textures told ...' every meter period",
                ["0", "1", "verify"][own() as usize],
                if named { ", turned on and off by VICTORY_AB" } else { "" }
            );
        }
        on
    })
}

/// (`VICTORY_TEX_TOLD_RECORD=phase`, with the switch named in `VICTORY_AB`) Tells are recorded only in the on phases,
/// so that the off phases carry none of their cost: an A/B of everything the told path does. When recording
/// begins again, every texture read before counts as changed once ([`RESUMED`]).
fn phase_only() -> bool {
    static P: OnceLock<bool> = OnceLock::new();
    *P.get_or_init(|| {
        let on = std::env::var("VICTORY_TEX_TOLD_RECORD").is_ok_and(|v| v.trim() == "phase");
        if on {
            tracing::warn!("TEXTURES TOLD: VICTORY_TEX_TOLD_RECORD=phase: tells recorded only in the on phases");
        }
        on
    })
}

/// The generation recording last began again at (`phase_only`): a read before it holds no tell since.
static RESUMED: AtomicU64 = AtomicU64::new(0);
static RECORDING: AtomicBool = AtomicBool::new(false);

/// Tells are recorded now: [`configured`], and with `VICTORY_TEX_TOLD_RECORD=phase` only while [`mode`] is not 0.
#[inline]
pub(crate) fn recording() -> bool {
    if !configured() {
        return false;
    }
    if !phase_only() {
        return true;
    }
    let on = mode() != 0;
    if on != RECORDING.load(Acquire) && on != RECORDING.swap(on, AcqRel) && on {
        RESUMED.store(GEN.fetch_add(1, AcqRel) + 1, Release);
    }
    on
}

// ---- who told ----------------------------------------------------------------------------------------------------

pub(crate) const S_DS: u8 = 0;
pub(crate) const S_FILE: u8 = 1;
pub(crate) const S_OURS: u8 = 2;
pub(crate) const S_LAND: u8 = 3;
pub(crate) const S_MAP: u8 = 4;
pub(crate) const S_HOOK: u8 = 5;
pub(crate) const S_BEFORE: u8 = 6;
pub(crate) const S_CARD: u8 = 7;
const NSRC: usize = 8;
const SRC_NAMES: [&str; NSRC] =
    ["DirectStorage", "file reads", "our copies", "shader writes landed", "mapping changes", "title hooks", "title hooks (before)", "card (arena)"];

/// The `pagekinds::ours` writer kinds (`Ours as u8`), as sources.
pub(crate) fn of_ours(kind: u8) -> u8 {
    match kind {
        1 => S_MAP,
        2 => S_LAND,
        4 => S_FILE,
        5 => S_DS,
        _ => S_OURS,
    }
}

// ---- the table ---------------------------------------------------------------------------------------------------

const PAGE: usize = 4096;
const K64: usize = 64 << 10;
const LEAF_SHIFT: usize = 30;
const LEAF_PAGES: usize = 1 << (LEAF_SHIFT - 12);
const ROOTS: usize = 1 << (47 - LEAF_SHIFT);
/// An entry: the generation of the page's last tell (low 56 bits) and that tell's source + 1 (high 8; with [`VIA`]
/// when stamped through another view of the page).
const GEN_MASK: u64 = (1 << 56) - 1;
/// A source stamped through another address of its page.
const VIA: u8 = 0x10;

static ROOT: [AtomicPtr<AtomicU64>; ROOTS] = [const { AtomicPtr::new(std::ptr::null_mut()) }; ROOTS];
static LEAVES: AtomicU64 = AtomicU64::new(0);
/// The generation: one more for every tell.
static GEN: AtomicU64 = AtomicU64::new(1);

fn leaf(root: usize) -> Option<&'static [AtomicU64]> {
    let p = ROOT.get(root)?.load(Acquire);
    // SAFETY: a leaf made by `make_leaf`, never freed, `LEAF_PAGES` entries.
    (!p.is_null()).then(|| unsafe { std::slice::from_raw_parts(p.cast_const(), LEAF_PAGES) })
}

fn make_leaf(root: usize) {
    let Some(slot) = ROOT.get(root) else { return };
    if !slot.load(Acquire).is_null() {
        return;
    }
    let fresh: Box<[AtomicU64]> = (0..LEAF_PAGES).map(|_| AtomicU64::new(0)).collect();
    let p = Box::into_raw(fresh).cast::<AtomicU64>();
    if slot.compare_exchange(std::ptr::null_mut(), p, AcqRel, Acquire).is_err() {
        // SAFETY: ours, never published.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, LEAF_PAGES)) });
    } else {
        LEAVES.fetch_add(1, Relaxed);
    }
}

/// A texture's memory `[at, at + len)`: its pages are stamped from now on (made at its staging buffer).
pub(crate) fn cover(at: usize, len: usize) {
    if !configured() || len == 0 {
        return;
    }
    for root in at >> LEAF_SHIFT..=(at + len - 1) >> LEAF_SHIFT {
        make_leaf(root);
    }
}

/// Whether a leaf covers any of `[at, at + len)`.
fn has_leaf(at: usize, len: usize) -> bool {
    (at >> LEAF_SHIFT..=(at.saturating_add(len.max(1)) - 1) >> LEAF_SHIFT).any(|root| leaf(root).is_some())
}

/// Stamps generation `n` from `src` on the pages of `[at, at + len)` that have a leaf: whether any had.
fn stamp(at: usize, len: usize, n: u64, src: u8) -> bool {
    let end = at.saturating_add(len);
    let mut any = false;
    let mut page = at / PAGE;
    let last = end.div_ceil(PAGE);
    let value = n | (u64::from(src) + 1) << 56;
    while page < last {
        let root = page >> (LEAF_SHIFT - 12);
        let stop = ((root + 1) << (LEAF_SHIFT - 12)).min(last);
        if let Some(l) = leaf(root) {
            any = true;
            for p in page..stop {
                let e = &l[p & (LEAF_PAGES - 1)];
                let mut old = e.load(Relaxed);
                while old & GEN_MASK < n {
                    match e.compare_exchange_weak(old, value, Release, Relaxed) {
                        Ok(_) => break,
                        Err(now) => old = now,
                    }
                }
            }
        }
        page = stop;
    }
    any
}

/// Tells to expand to every address of their pages, when the title's views could not be looked at at once.
static PENDING: Mutex<Vec<(usize, usize, u8)>> = Mutex::new(Vec::new());
static ANY_PENDING: AtomicBool = AtomicBool::new(false);

/// `[at, at + len)` was written by `src`, its bytes are in. Stamped where textures live, and at every other address
/// of its 64 KiB pages.
#[inline]
pub(crate) fn told(at: usize, len: usize, src: u8) {
    if tracing_on() {
        trace(at, len, SRC_NAMES[src as usize & 7]);
    }
    if len == 0 || !recording() {
        return;
    }
    told_at(at, len, src, false);
}

/// As [`told`]; `all_views`: the caller tells every address of the pages itself (a DirectStorage page destination).
pub(crate) fn told_at(at: usize, len: usize, src: u8, all_views: bool) {
    if all_views && tracing_on() {
        trace(at, len, SRC_NAMES[src as usize & 7]);
    }
    if len == 0 || !recording() {
        return;
    }
    // One tell in 64 timed (thread-local count): the tells' own cost, which both phases of an A/B carry.
    thread_local! {
        static K: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    let k = K.get().wrapping_add(1);
    K.set(k);
    if k.is_multiple_of(64) {
        let t = std::time::Instant::now();
        told_inner(at, len, src, all_views);
        N[N_TELL_NS].fetch_add(t.elapsed().as_nanos() as u64 * 64, Relaxed);
        return;
    }
    told_inner(at, len, src, all_views);
}

fn told_inner(at: usize, len: usize, src: u8, all_views: bool) {
    // A generation only where a texture's leaf is (the title's hooked writers tell thousands of times a frame).
    let hit = has_leaf(at, len) && stamp(at, len, GEN.fetch_add(1, AcqRel) + 1, src);
    // (verify, T6) A tell over a page a wrong answer named: logged.
    if ANY_WATCHED.load(Relaxed) {
        watched_tell(at, len, src, GEN.load(Relaxed), hit);
    }
    count_tell(src, len, hit);
    if all_views || src == S_MAP {
        return;
    }
    let (first, last) = (at / K64, at.saturating_add(len).div_ceil(K64));
    if !crate::inplace::shown_twice(first, last) {
        return;
    }
    count_local(None, true, false);
    if !expand(at, len, src) {
        PENDING.lock().unwrap_or_else(|e| e.into_inner()).push((at, len, src));
        ANY_PENDING.store(true, Release);
        N[N_QUEUED].fetch_add(1, Relaxed);
    }
}

/// Stamps `[at, at + len)` at the other addresses of its pages; false if the title's views could not be looked at
/// now (held for a change).
fn expand(at: usize, len: usize, src: u8) -> bool {
    let end = at.saturating_add(len);
    let mut block = at / K64 * K64;
    let mut out: Vec<(usize, usize)> = Vec::new();
    while block < end {
        let Some(others) = others_of(block) else {
            return false;
        };
        let (lo, hi) = (at.max(block) - block, end.min(block + K64) - block);
        out.extend(others.into_iter().filter(|&a| has_leaf(a + lo, hi - lo)).map(|a| (a + lo, hi - lo)));
        block += K64;
    }
    if !out.is_empty() {
        let n = GEN.fetch_add(1, AcqRel) + 1;
        for (a, l) in out {
            if tracing_on() {
                trace(a, l, "told through another view of its page");
            }
            if stamp(a, l, n, src | VIA) {
                N[N_EXPANDED].fetch_add(1, Relaxed);
            }
        }
    }
    true
}

thread_local! {
    /// The other addresses of a 64 KiB page, as the title's views stood (`inplace::VIEWS_EPOCH`): a thread tells the
    /// same pages over and over (the title's rings).
    static OTHERS: std::cell::RefCell<std::collections::HashMap<usize, (u64, Vec<usize>)>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The other addresses that show the 64 KiB page at `block`; `None` if the views' record is held for a change now.
fn others_of(block: usize) -> Option<Vec<usize>> {
    let epoch = crate::inplace::VIEWS_EPOCH.load(Acquire);
    if let Some(v) = OTHERS.with_borrow(|c| c.get(&block).filter(|e| e.0 == epoch).map(|e| e.1.clone())) {
        return Some(v);
    }
    count_local(None, false, true);
    let others: Vec<usize> = crate::inplace::try_pages_of(block)?.into_iter().filter(|&a| a != block).collect();
    OTHERS.with_borrow_mut(|c| {
        if c.len() >= 4096 {
            c.clear();
        }
        c.insert(block, (epoch, others.clone()));
    });
    Some(others)
}

/// Held while queued tells are expanded; [`SETTLING`] says so before the queue is emptied.
static SETTLE: Mutex<()> = Mutex::new(());
static SETTLING: AtomicBool = AtomicBool::new(false);

/// Queued tells expanded, before any look: a look after this has them all (one that finds an expansion under way
/// waits for it). The queue's lock is never held while the title's views are read (a tell may come from inside a
/// change of them).
fn settle() {
    use std::sync::atomic::Ordering::SeqCst;
    if !ANY_PENDING.load(SeqCst) && !SETTLING.load(SeqCst) {
        return;
    }
    let _settle = SETTLE.lock().unwrap_or_else(|e| e.into_inner());
    SETTLING.store(true, SeqCst);
    let queued = {
        let mut q = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        ANY_PENDING.store(false, SeqCst);
        std::mem::take(&mut *q)
    };
    for (at, len, src) in queued {
        let end = at.saturating_add(len);
        let mut block = at / K64 * K64;
        let n = GEN.fetch_add(1, AcqRel) + 1;
        while block < end {
            let others = crate::inplace::pages_of(block);
            let (lo, hi) = (at.max(block) - block, end.min(block + K64) - block);
            for a in others.into_iter().filter(|&a| a != block) {
                stamp(a + lo, hi - lo, n, src | VIA);
            }
            block += K64;
        }
    }
    SETTLING.store(false, SeqCst);
}

/// The generation now: a texture whose bytes are read after this holds every tell up to it. Load it after the
/// read of title memory may begin (the mapping held) and before the bytes are read.
#[inline]
pub(crate) fn now() -> u64 {
    GEN.load(Acquire)
}

/// What the tells say of `[at, at + len)` since generation `since`.
#[derive(Clone, Copy, Default)]
pub(crate) struct Look {
    /// The newest tell over it.
    pub(crate) newest: u64,
    /// Sources of the pages told since `since` (a bit each).
    pub(crate) by: u8,
    /// Every page has a leaf (else nothing can be said: changed).
    pub(crate) whole: bool,
    /// A page told since was told at its own address (not only through another view of its page).
    pub(crate) direct: bool,
}

impl Look {
    pub(crate) fn changed(&self, since: u64) -> bool {
        !self.whole || self.newest > since || since < RESUMED.load(Acquire)
    }
}

/// The tells over a texture's memory.
pub(crate) fn look(at: usize, len: usize, since: u64) -> Look {
    settle();
    let mut out = Look { whole: true, ..Look::default() };
    if len == 0 {
        return out;
    }
    let (mut page, last) = (at / PAGE, (at + len).div_ceil(PAGE));
    while page < last {
        let root = page >> (LEAF_SHIFT - 12);
        let stop = ((root + 1) << (LEAF_SHIFT - 12)).min(last);
        match leaf(root) {
            Some(l) => {
                for p in page..stop {
                    let e = l[p & (LEAF_PAGES - 1)].load(Acquire);
                    let g = e & GEN_MASK;
                    if g > since {
                        let s = (e >> 56) as u8;
                        out.by |= 1 << ((s & 0xf).saturating_sub(1)).min(7);
                        out.direct |= s & VIA == 0;
                    }
                    out.newest = out.newest.max(g);
                }
            }
            None => {
                out.whole = false;
                make_leaf(root);
            }
        }
        page = stop;
    }
    out
}

// ---- host copies' held bytes (an upload's same-bytes look, `texture::unchanged`) --------------------------------

/// What a host copy holds, by the tells: the generation its bytes were read at; and, to name a wrong answer
/// ([`same_bytes_wrong`]), the frame it was noted in, the memory and first level it was read from, and (verify) the
/// digests of those bytes' pieces cut at 64 KiB addresses ([`pieces`]; `None`: not taken).
struct Held {
    generation: u64,
    frame: u64,
    at: usize,
    len: usize,
    from: u32,
    pieces: Option<Vec<u64>>,
    /// (T7) A page of the memory was shown at another address too when the bytes were held: the digest decides.
    twice: bool,
}

static HELD: Mutex<Option<std::collections::HashMap<u64, Held>>> = Mutex::new(None);

/// The host copy `serial` holds bytes of `[at, at + len)` (levels from `from` on) read at generation `generation`
/// (0: not known); `pieces`: their digests by 64 KiB piece (verify).
pub(crate) fn held(serial: u64, generation: u64, at: usize, len: usize, from: u32, pieces: Option<Vec<u64>>) {
    if !recording() {
        return;
    }
    let mut h = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let h = h.get_or_insert_with(Default::default);
    if generation == 0 {
        h.remove(&serial);
        return;
    }
    if h.len() >= 1 << 18 {
        h.clear();
    }
    let twice = shown_twice_at(at, len);
    h.insert(serial, Held { generation, frame: crate::frame::current(), at, len, from, pieces, twice });
}

/// (verify, and `1` with the audit) The digests of a held host copy's bytes are taken (a second read of its memory
/// when it is noted).
pub(crate) fn held_pieces() -> bool {
    mode() == 2 || mode() == 1 && audit()
}

/// (T6, `VICTORY_TEX_TOLD_AUDIT=1`, with `VICTORY_TEX_TOLD=1`; a diagnostic) The tells decide exactly as with `1`, and
/// every answer they give is checked all the same and a wrong one named: every same-bytes answer of an upload and of
/// the bake delta digested; a texture passed over hashed at its turn of eight frames (once named, a texture is named
/// again only if it changes again). Nothing it finds changes what is uploaded: the pictures are `1`'s.
pub(crate) fn audit() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_TEX_TOLD_AUDIT").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::warn!(
                "VICTORY_TEX_TOLD_AUDIT=1 (engineer T6): with VICTORY_TEX_TOLD=1 every answer of the tells is checked by a digest and a wrong one named; the tells still decide"
            );
        }
        on
    })
}

/// (`audit`) A texture passed over was hashed at its turn.
pub(crate) fn audit_looked() {
    N[N_AUDIT_LOOKS].fetch_add(1, Relaxed);
}

/// (`audit`) Textures the tells passed over and the audit found changed: address -> the digest found (named once each).
static AUDIT_NAMED: Mutex<Option<std::collections::HashMap<usize, u128>>> = Mutex::new(None);

/// (`audit`) A texture at `at` (`len` bytes, `shape`) the tells pass over (no tell since its read at `since`, frame
/// `since_frame`) holds other bytes than its last read (`found`: their digest): named, once for each change.
pub(crate) fn audit_passed(at: usize, len: usize, shape: &str, since: u64, since_frame: u64, found: u128) {
    N[N_AUDIT_STALE].fetch_add(1, Relaxed);
    {
        let mut m = AUDIT_NAMED.lock().unwrap_or_else(|e| e.into_inner());
        if m.get_or_insert_with(Default::default).insert(at, found) == Some(found) {
            return;
        }
    }
    if WRONG_LINES[2].fetch_add(1, Relaxed) >= 64 {
        return;
    }
    let cut = pieces(at, len);
    let named: Vec<String> = cut.iter().take(3).map(|&(o, n)| piece_text(at + o, n, since)).collect();
    let rips: Vec<String> = faulted_since(at, len, since_frame).into_iter().map(rip_text).collect();
    tracing::warn!(
        at = format_args!("{at:#x}"),
        len = format_args!("{len:#x}"),
        shape,
        read_generation = since,
        read_frame = since_frame,
        frame_now = crate::frame::current(),
        title_code_faulted_since = ?rips,
        "textures told (audit): a texture the tells PASS OVER holds other bytes than its last read (stale on the card with 1); the first pieces: {}",
        named.join(" | ")
    );
}

/// The pieces of `[at, at + len)` cut at 64 KiB addresses: (offset from `at`, bytes).
pub(crate) fn pieces(at: usize, len: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut a = at;
    let end = at.saturating_add(len);
    while a < end {
        let next = ((a / K64) + 1) * K64;
        let n = next.min(end) - a;
        out.push((a - at, n));
        a += n;
    }
    out
}

/// The newest stamp over `[at, at + len)` and its source, without making a leaf (`None`: no leaf there).
fn newest(at: usize, len: usize) -> Option<(u64, u8)> {
    let (mut page, last) = (at / PAGE, at.saturating_add(len.max(1)).div_ceil(PAGE));
    let mut best: Option<(u64, u8)> = None;
    while page < last {
        let root = page >> (LEAF_SHIFT - 12);
        let stop = ((root + 1) << (LEAF_SHIFT - 12)).min(last);
        let l = leaf(root)?;
        for p in page..stop {
            let e = l[p & (LEAF_PAGES - 1)].load(Acquire);
            let g = e & GEN_MASK;
            if best.is_none_or(|b| g > b.0) {
                best = Some((g, (e >> 56) as u8));
            }
        }
        page = stop;
    }
    best
}

/// A stamp's source by name (`-`: never told).
fn source_name(s: u8) -> String {
    if s == 0 {
        return "-".to_string();
    }
    let name = SRC_NAMES[usize::from((s & 0xf).saturating_sub(1)).min(NSRC - 1)];
    if s & VIA != 0 { format!("{name} (through another view)") } else { name.to_string() }
}

/// What the tells and the views say of the piece `[at, at + len)`: its newest stamp, where it lies, and the same of
/// each other address its 64 KiB page shows at (up to 3).
fn piece_text(at: usize, len: usize, held_gen: u64) -> String {
    let stamp = |a: usize, n: usize| match newest(a, n) {
        Some((g, s)) => format!("newest tell {g}{} by {}", if g > held_gen { " (AFTER the held read)" } else { "" }, source_name(s)),
        None => "no leaf (never stamped)".to_string(),
    };
    let block = at / K64 * K64;
    let within = at - block;
    let others: Vec<usize> = crate::inplace::pages_of(block).into_iter().filter(|&a| a != block).collect();
    let more = others.len().saturating_sub(3);
    let others: Vec<String> = others
        .into_iter()
        .take(3)
        .map(|o| format!("{:#x} [{}; {}]", o + within, crate::lockmeter::region_of((o + within) as u64).1, stamp(o + within, len)))
        .collect();
    format!(
        "{at:#x}+{len:#x} [{}; {}; shown also at {}{}]",
        crate::lockmeter::region_of(at as u64).1,
        stamp(at, len),
        if others.is_empty() { "no other address".to_string() } else { others.join(", ") },
        if more > 0 { format!(" and {more} more") } else { String::new() }
    )
}

thread_local! {
    /// (The texture pass) The same-bytes look asked now follows a recheck that found the texture's memory changed.
    pub(crate) static AFTER_RECHECK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Lines of [`same_bytes_wrong`] and [`changed_before_noted`] logged, at most 64 each a run.
static WRONG_LINES: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// (`texture::unchanged`) The tells said the host copy `serial` holds what `[at, at + len)` (levels from `from` on, of
/// the `first` asked; its shape `shape`) holds now, and the digest says it does not: everything that names the
/// texture and who wrote it. `now_pieces`: the digests of the bytes now by [`pieces`] (`None`: not taken).
/// `what`: the look (an upload's same-bytes look, or the bake delta's unwritten look).
#[allow(clippy::too_many_arguments)]
pub(crate) fn same_bytes_wrong(what: &str, serial: u64, at: usize, len: usize, from: u32, first: u32, shape: &str, now_pieces: Option<&[u64]>) {
    if WRONG_LINES[0].fetch_add(1, Relaxed) >= 64 {
        return;
    }
    let (held_gen, held_frame, held_at, held_len, held_from, held_pieces) = {
        let h = HELD.lock().unwrap_or_else(|e| e.into_inner());
        match h.as_ref().and_then(|h| h.get(&serial)) {
            Some(x) => (x.generation, x.frame, x.at, x.len, x.from, x.pieces.clone()),
            None => (0, 0, 0, 0, 0, None),
        }
    };
    let cut = pieces(at, len);
    let changed: Vec<usize> = match (held_pieces.as_deref(), now_pieces) {
        (Some(h), Some(n)) if h.len() == n.len() && h.len() == cut.len() => (0..cut.len()).filter(|&i| h[i] != n[i]).collect(),
        _ => Vec::new(),
    };
    let named: Vec<String> = if changed.is_empty() {
        cut.iter().take(2).map(|&(o, n)| piece_text(at + o, n, held_gen)).collect()
    } else {
        changed.iter().take(6).map(|&i| piece_text(at + cut[i].0, cut[i].1, held_gen)).collect()
    };
    let rips: Vec<String> = faulted_since(at, len, held_frame).into_iter().map(rip_text).collect();
    let whole = newest(at, len);
    // (verify) The changed pages are watched from now on: who writes them next is named.
    for &i in changed.iter().take(2) {
        watch_page((at + cut[i].0) / K64 * K64);
    }
    tracing::warn!(
        serial,
        at = format_args!("{at:#x}"),
        len = format_args!("{len:#x}"),
        from,
        first,
        shape,
        region = crate::lockmeter::region_of(at as u64).1,
        held_generation = held_gen,
        held_frame,
        held_same_extent = held_at == at && held_len == len && held_from == from,
        generation_now = now(),
        frame_now = crate::frame::current(),
        newest_tell = ?whole.map(|(g, s)| (g, source_name(s))),
        after_recheck = AFTER_RECHECK.get(),
        pieces = cut.len(),
        pieces_changed = %if held_pieces.is_some() && now_pieces.is_some() { format!("{} of {}", changed.len(), cut.len()) } else { "not known".to_string() },
        title_code_faulted_since = ?rips,
        "textures told: {what}: the tells said the same, the digest differs; the pieces (changed ones, else the first two): {}",
        named.join(" | ")
    );
}

// ---- (verify, T6) pages a wrong answer named, watched for the rest of the run ------------------------------------

/// A 64 KiB page a wrong same-bytes answer named: every address that shows it (the texture's first), its bytes at the
/// texture's address as last looked at, and the frame of that look.
struct Watched {
    addrs: Vec<usize>,
    bytes: Vec<u8>,
    frame: u64,
}

/// At most this many pages are watched.
const WATCH_MOST: usize = 8;
static WATCHED: Mutex<Vec<Watched>> = Mutex::new(Vec::new());
/// The addresses of the watched pages (64 KiB numbers), for the tells' and the faults' quick test.
static WATCHED_BLOCKS: std::sync::RwLock<Vec<usize>> = std::sync::RwLock::new(Vec::new());
static ANY_WATCHED: AtomicBool = AtomicBool::new(false);
/// Lines logged about watched pages (at most 400 a run).
static WATCH_LINES: AtomicU64 = AtomicU64::new(0);

fn watch_line() -> bool {
    WATCH_LINES.fetch_add(1, Relaxed) < 400
}

/// (verify) The page at `block` (64 KiB, at a texture's address) changed with no tell: from now on every tell over any
/// of its addresses is logged, every address of it is guarded (a store of the title's CPU faults and is named), and
/// at every meter period its bytes are compared with the last look (what changed, between which frames).
fn watch_page(block: usize) {
    if mode() != 2 && !(mode() == 1 && audit()) {
        return;
    }
    let mut w = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
    if w.len() >= WATCH_MOST || w.iter().any(|x| x.addrs.contains(&block)) {
        return;
    }
    let mut addrs = vec![block];
    addrs.extend(crate::inplace::pages_of(block).into_iter().filter(|&a| a != block));
    let mut bytes = vec![0u8; K64];
    crate::host::read_there(block as *const u8, &mut bytes);
    for &a in &addrs {
        let _ = crate::watch::writes(a, a + K64, true);
    }
    tracing::warn!(
        page = format_args!("{block:#x}"),
        addresses = ?addrs.iter().map(|a| format!("{a:#x}")).collect::<Vec<_>>(),
        frame = crate::frame::current(),
        "textures told (verify): the page is watched from now on (tells over it logged, guarded at every address, compared every meter period)"
    );
    WATCHED_BLOCKS.write().unwrap_or_else(|e| e.into_inner()).extend(addrs.iter().map(|a| a / K64));
    w.push(Watched { addrs, bytes, frame: crate::frame::current() });
    ANY_WATCHED.store(true, Release);
}

/// Whether `[at, at + len)` meets a watched page at any of its addresses.
fn meets_watched(at: usize, len: usize) -> bool {
    if !ANY_WATCHED.load(Relaxed) {
        return false;
    }
    let (first, last) = (at / K64, at.saturating_add(len.max(1)).div_ceil(K64));
    // (Never waits: a guard fault asks too.)
    WATCHED_BLOCKS.try_read().is_ok_and(|b| b.iter().any(|&b| (first..last).contains(&b)))
}

/// A tell (or a "before" tell) over a watched page: logged.
fn watched_tell(at: usize, len: usize, src: u8, generation: u64, stamped: bool) {
    if meets_watched(at, len) && watch_line() {
        tracing::info!(
            "textures told (verify): a tell over a watched page: {} {at:#x}+{len:#x}, generation {generation}{}, frame {}, thread {:?}",
            SRC_NAMES[src as usize & 7],
            if stamped { "" } else { " (no leaf here: stamped only through its other views)" },
            crate::frame::current(),
            std::thread::current().id()
        );
    }
}

/// At every meter period: the watched pages compared with their last look, and guarded again.
fn watched_look() {
    if !ANY_WATCHED.load(Relaxed) {
        return;
    }
    let frame = crate::frame::current();
    let mut w = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
    for x in w.iter_mut() {
        let block = x.addrs[0];
        let mut cur = vec![0u8; K64];
        crate::host::read_there(block as *const u8, &mut cur);
        if cur != x.bytes {
            let pages: Vec<String> = (0..K64 / PAGE)
                .filter(|&p| cur[p * PAGE..(p + 1) * PAGE] != x.bytes[p * PAGE..(p + 1) * PAGE])
                .map(|p| format!("+{:#x}{}", p * PAGE, if cur[p * PAGE..(p + 1) * PAGE].iter().all(|&b| b == 0) { " (now zeros)" } else { "" }))
                .collect();
            let rips: Vec<String> = faulted_since(block, K64, x.frame).into_iter().map(rip_text).collect();
            if watch_line() {
                tracing::warn!(
                    page = format_args!("{block:#x}"),
                    from_frame = x.frame,
                    to_frame = frame,
                    newest_tell = ?newest(block, K64).map(|(g, s)| (g, source_name(s))),
                    generation_now = now(),
                    title_code_faulted_since = ?rips,
                    "textures told (verify): a watched page CHANGED; its 4 KiB pages that changed: {}",
                    pages.join(" ")
                );
            }
            x.bytes = cur;
        }
        x.frame = frame;
        for &a in &x.addrs {
            let _ = crate::watch::writes(a, a + K64, true);
        }
    }
}

/// (verify, `texture::Staging::unwritten_since_filled`) The bake delta's look, which `1` answers by the tells: the tells
/// said unwritten, and the digest of the memory said `same`.
pub(crate) fn bake_look(same: bool) {
    N[N_BAKE_LOOKS].fetch_add(1, Relaxed);
    if !same {
        N[N_BAKE_WRONG].fetch_add(1, Relaxed);
    }
}

/// (verify, at a host copy's note) The bytes read for it are no longer in its memory when the upload is submitted:
/// told since (`told`: the next look sees it), or not (a writer no tell names, caught at once).
pub(crate) fn changed_before_noted(serial: u64, at: usize, len: usize, generation: u64) {
    let l = look(at, len, generation);
    let told = l.changed(generation);
    N[if told { N_NOTED_TOLD } else { N_NOTED_UNTOLD }].fetch_add(1, Relaxed);
    if told || WRONG_LINES[1].fetch_add(1, Relaxed) >= 64 {
        return;
    }
    let cut = pieces(at, len);
    let named: Vec<String> = cut.iter().take(2).map(|&(o, n)| piece_text(at + o, n, generation)).collect();
    tracing::warn!(
        serial,
        at = format_args!("{at:#x}"),
        len = format_args!("{len:#x}"),
        generation,
        region = crate::lockmeter::region_of(at as u64).1,
        "textures told (verify): a host copy's bytes changed between their read and the upload's submission with NO TELL since the read; the first pieces: {}",
        named.join(" | ")
    );
}

/// One call in `n` (a shared count): true.
pub(crate) fn sample(n: u64) -> bool {
    static K: AtomicU64 = AtomicU64::new(0);
    K.fetch_add(1, Relaxed).is_multiple_of(n)
}

/// Whether the host copy `serial` holds what `[at, at + len)` holds now by the tells: `Some(true)` no tell since its
/// bytes were read, `Some(false)` told since, `None` not known.
pub(crate) fn held_same(serial: u64, at: usize, len: usize) -> Option<bool> {
    if !recording() {
        return None;
    }
    let (g, twice) = {
        let h = HELD.lock().unwrap_or_else(|e| e.into_inner());
        let x = h.as_ref()?.get(&serial)?;
        (x.generation, x.twice)
    };
    // (Engineer T7) Memory a 64 KiB page of which the title shows at another address too (when the bytes were held or
    // now): the digest decides. In `tx-aud-s-city` every wrong answer (3 textures, 256x256 RGBA8, streaming-pool pages
    // shown at three addresses each) was such memory, changed through another view with no tell at any of the three
    // addresses and no guard fault at any of them (so not the title's CPU); `tx-v4-s-city`'s one texture the same.
    if twice || shown_twice_at(at, len) {
        N[N_HELD_TWICE].fetch_add(1, Relaxed);
        N[N_HELD_TWICE_BYTES].fetch_add(len as u64, Relaxed);
        return None;
    }
    Some(!look(at, len, g).changed(g))
}

/// Whether a 64 KiB page of `[at, at + len)` is shown at another address too (`inplace::shown_twice`).
fn shown_twice_at(at: usize, len: usize) -> bool {
    len != 0 && crate::inplace::shown_twice(at / K64, at.saturating_add(len).div_ceil(K64))
}

// ---- the title's texture Unmap (`VICTORY_UNMAP_TELL=1`, `resource::unmap`) --------------------------------------

/// Whether a texture's `Unmap` tells its written range (`VICTORY_UNMAP_TELL=1`, default off).
pub(crate) fn unmap_tell() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_UNMAP_TELL").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::warn!(
                "VICTORY_UNMAP_TELL=1 (engineer T): a texture's Unmap tells its written range (null: all of it) to the in-place arena's tells and the textures'"
            );
        }
        on
    })
}

/// Since the line: texture unmaps, of them with a written range, empty ranges, told, bytes told, in the wc arena.
static UNMAPS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

/// (`resource::unmap`) The title unmapped a texture at `memory` (`total` bytes), saying it wrote `[lo, hi)` of it.
pub(crate) fn unmapped(memory: usize, total: usize, lo: usize, hi: usize) {
    if tracing_on() {
        trace(memory, total, &format!("texture Unmap (the title's write window closed), written {lo:#x}..{hi:#x}"));
    }
    if !unmap_tell() {
        return;
    }
    UNMAPS[0].fetch_add(1, Relaxed);
    if lo != 0 || hi != total {
        UNMAPS[1].fetch_add(1, Relaxed);
    }
    if hi <= lo {
        UNMAPS[2].fetch_add(1, Relaxed);
        return;
    }
    let (at, len) = (memory + lo, hi - lo);
    UNMAPS[3].fetch_add(1, Relaxed);
    UNMAPS[4].fetch_add(len as u64, Relaxed);
    if crate::wcinplace::contains(at, len) {
        UNMAPS[5].fetch_add(1, Relaxed);
    }
    crate::wcinplace::told(at, len, 0);
    told(at, len, S_HOOK);
}

/// Every meter period.
pub(crate) fn unmap_line(frames: f64) {
    if !unmap_tell() {
        return;
    }
    let v: [u64; 6] = std::array::from_fn(|i| UNMAPS[i].swap(0, Relaxed));
    let f = |i: usize| v[i] as f64 / frames.max(1.0);
    tracing::info!(
        "texture unmaps (VICTORY_UNMAP_TELL=1, engineer T), per frame: {:.2} (with a written range {:.2}, empty {:.2}); told {:.2} ({:.3} MiB), in the wc arena {:.2}",
        f(0),
        f(1),
        f(2),
        f(3),
        v[4] as f64 / frames.max(1.0) / (1 << 20) as f64,
        f(5)
    );
}

// ---- the address trace (`VICTORY_TEX_TOLD_TRACE=<address>,<bytes>`, hex; any build, any mode) -------------------

fn trace_range() -> Option<(usize, usize)> {
    static R: OnceLock<Option<(usize, usize)>> = OnceLock::new();
    *R.get_or_init(|| {
        let v = std::env::var("VICTORY_TEX_TOLD_TRACE").ok()?;
        let mut it = v.split(',').map(|x| usize::from_str_radix(x.trim().trim_start_matches("0x"), 16).ok());
        let (a, n) = (it.next()??, it.next()??);
        tracing::warn!("VICTORY_TEX_TOLD_TRACE (engineer T): every tell, title fault, lock window and arena texture read over {a:#x}+{n:#x} is logged");
        Some((a, n))
    })
}

/// A trace range is set.
#[inline]
pub(crate) fn tracing_on() -> bool {
    trace_range().is_some()
}

/// `what` met `[at, at + len)`: logged if that meets the traced range (at most 400 lines a meter period).
pub(crate) fn trace(at: usize, len: usize, what: &str) {
    let Some((a, n)) = trace_range() else { return };
    if at >= a.saturating_add(n) || at.saturating_add(len.max(1)) <= a {
        return;
    }
    static LINES: AtomicU64 = AtomicU64::new(0);
    if N[N_TRACE_LINES].fetch_add(1, Relaxed) >= 400 {
        LINES.fetch_add(1, Relaxed);
        return;
    }
    tracing::info!(
        "texture trace (VICTORY_TEX_TOLD_TRACE): {what}: {at:#x}+{len:#x}, frame {}, thread {:?}",
        crate::frame::current(),
        std::thread::current().id()
    );
}

// ---- the safety net (`1`) ----------------------------------------------------------------------------------------

/// The safety net's turn for a texture at `at` (`len` bytes): one texture in 64 frames by address, within
/// `VICTORY_TEX_TOLD_NET_KB` a frame (the first one of a frame whatever its size); 0: no net.
pub(crate) fn net_turn(at: usize, len: usize) -> bool {
    const EVERY: u64 = 64;
    static KB: OnceLock<u64> = OnceLock::new();
    let kb = *KB.get_or_init(|| std::env::var("VICTORY_TEX_TOLD_NET_KB").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(1024));
    if kb == 0 {
        return false;
    }
    let frame = crate::frame::current();
    if !frame.wrapping_add((at >> 16) as u64).is_multiple_of(EVERY) {
        return false;
    }
    static SPENT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    if SPENT[0].swap(frame, Relaxed) != frame {
        SPENT[1].store(0, Relaxed);
    }
    SPENT[1].fetch_add(len as u64, Relaxed) < kb << 10
}

// ---- the title's faults on guarded pages (verify: who wrote an untold change) ------------------------------------

static FAULTS: Mutex<Option<std::collections::HashMap<usize, (usize, u64)>>> = Mutex::new(None);

/// The guard handler took the title's write at `at` from code at `rip` (never waits).
pub(crate) fn fault(at: usize, rip: usize) {
    if tracing_on() {
        trace(at, 1, &format!("the title's write faulted on a guard, code {}", rip_text(rip)));
    }
    if !configured() {
        return;
    }
    // (verify, T6) A store of the title's CPU into a page a wrong answer named: logged with its code.
    if meets_watched(at, 1) && watch_line() {
        tracing::warn!(
            at = format_args!("{at:#x}"),
            code = rip_text(rip),
            frame = crate::frame::current(),
            thread = ?std::thread::current().id(),
            "textures told (verify): the title's CPU wrote a watched page (a guard fault)"
        );
    }
    if let Ok(mut f) = FAULTS.try_lock() {
        let f = f.get_or_insert_with(Default::default);
        if f.len() >= 1 << 16 {
            f.clear();
        }
        f.insert(at / K64, (rip, crate::frame::current()));
        N[N_FAULTS].fetch_add(1, Relaxed);
    }
}

/// The title code that faulted on the pages of `[at, at + len)` (at any of their addresses) since `frame`.
fn faulted_since(at: usize, len: usize, frame: u64) -> Vec<usize> {
    let mut rips = Vec::new();
    let f = FAULTS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(f) = f.as_ref() else { return rips };
    let mut block = at / K64 * K64;
    while block < at + len {
        let mut addrs = crate::inplace::pages_of(block);
        addrs.push(block);
        for a in addrs {
            if let Some(&(rip, when)) = f.get(&(a / K64))
                && when + 1 >= frame
                && !rips.contains(&rip)
            {
                rips.push(rip);
            }
        }
        block += K64;
        if rips.len() >= 4 {
            break;
        }
    }
    rips
}

fn rip_text(rip: usize) -> String {
    let (lo, hi) = crate::loadmeter::title_range();
    if lo != 0 && (lo..hi).contains(&rip) {
        format!("title+{:#x} ({:#x})", rip - lo, rip - lo + 0x1_4000_0000)
    } else {
        format!("{rip:#x}")
    }
}

// ---- counters ----------------------------------------------------------------------------------------------------

const N_LOOKS: usize = 0;
const N_VIEW: usize = 1;
const N_WATCHED: usize = 2;
const N_HASHED: usize = 3;
const N_HASHED_BYTES: usize = 4;
const N_HASH_GUARD: usize = 5;
const N_HASH_BLIND: usize = 6;
const N_HASH_FORCED: usize = 7;
const N_HASH_PARTIAL: usize = 8;
const N_CHANGED: usize = 9;
const N_CHANGED_BYTES: usize = 10;
const N_UNTOLD: usize = 11;
const N_UNTOLD_BYTES: usize = 12;
const N_TOLD_SAME: usize = 13;
const N_TOLD_UNASKED: usize = 14;
const N_PASS_WOULD: usize = 15;
const N_PASS_WOULD_BYTES: usize = 16;
const N_PASSED: usize = 17;
const N_READ_TOLD: usize = 18;
const N_READ_TOLD_BYTES: usize = 19;
const N_NET: usize = 20;
const N_NET_BYTES: usize = 21;
const N_NET_FOUND: usize = 22;
const N_DEMOTED: usize = 23;
const N_EXPANDED: usize = 24;
const N_QUEUED: usize = 25;
const N_FAULTS: usize = 26;
const N_LOOK_NS: usize = 27;
const N_DS_BYTES: usize = 28;
const N_DS_TELLS: usize = 29;
const N_FIRST: usize = 30;
const N_MOVIE: usize = 31;
const N_GUARD_ASKED: usize = 32;
const N_UNCH_TOLD: usize = 33;
const N_UNCH_ASKED: usize = 34;
const N_UNCH_WRONG: usize = 35;
const N_UNCH_BYTES: usize = 36;
const N_EXPAND_TRIED: usize = 37;
const N_EXPAND_LOOKED: usize = 38;
const N_VIA_ONLY: usize = 39;
const N_TELL_NS: usize = 40;
const N_TRACE_LINES: usize = 41;
/// (verify) Host copies whose bytes were gone from their memory at their note: told since their read, or not.
const N_NOTED_TOLD: usize = 42;
const N_NOTED_UNTOLD: usize = 43;
/// (verify) The bake delta's looks the tells answered "unwritten", and of them the digest found changed.
const N_BAKE_LOOKS: usize = 44;
const N_BAKE_WRONG: usize = 45;
/// (`audit`) Textures passed over hashed at their turn, and of them found changed.
const N_AUDIT_LOOKS: usize = 46;
const N_AUDIT_STALE: usize = 47;
/// (T7) Same-bytes looks over memory shown at another address too, left to the digest; their bytes.
const N_HELD_TWICE: usize = 48;
const N_HELD_TWICE_BYTES: usize = 49;
const NN: usize = 50;
static N: [AtomicU64; NN] = [const { AtomicU64::new(0) }; NN];

/// Tells (that met a leaf) and their bytes, by source; tells in all, by source.
static TELLS: [[AtomicU64; 3]; NSRC] = [const { [const { AtomicU64::new(0) }; 3] }; NSRC];
/// Textures found changed (verify) / read on a tell (`1`), and their bytes, by the newest source told since.
static CHANGED_BY: [[AtomicU64; 2]; NSRC + 1] = [const { [const { AtomicU64::new(0) }; 2] }; NSRC + 1];
/// Textures read for the first time, and their bytes, by who last wrote their pages (no tell: written before the
/// table covered them, or by no writer that tells).
/// [0]: textures with a staging buffer kept (checked at every submission), [1]: textures read once alone (picked by
/// index for one upload).
static FIRST_BY: [[[AtomicU64; 2]; NSRC + 1]; 2] = [const { [const { [const { AtomicU64::new(0) }; 2] }; NSRC + 1] }; 2];

/// A texture's first read (`len` bytes): who wrote its pages ([`FIRST_BY`]).
pub(crate) fn first_read(len: usize, told: &Look, once: bool) {
    let w = writer(told.by);
    let f = &FIRST_BY[usize::from(once)][w];
    f[0].fetch_add(1, Relaxed);
    f[1].fetch_add(len as u64, Relaxed);
}

thread_local! {
    /// This thread's counts not yet added to the shared ones (the title's threads tell tens of thousands of times a
    /// frame: a shared counter each time moved its cache line between them): tells in all by source, tells through
    /// a page shown twice, the views looked up for them.
    static LOCAL: std::cell::Cell<([u32; NSRC], u32, u32, u32)> = const { std::cell::Cell::new(([0; NSRC], 0, 0, 0)) };
}

/// Adds to this thread's counts (`src`: a tell in all; `twice`, `looked`), and every 1024 calls to the shared ones.
fn count_local(src: Option<u8>, twice: bool, looked: bool) {
    let (mut all, mut tw, mut lk, mut k) = LOCAL.get();
    if let Some(s) = src {
        all[s as usize & 7] += 1;
    }
    tw += u32::from(twice);
    lk += u32::from(looked);
    k += 1;
    if k >= 1024 {
        for (i, n) in all.iter_mut().enumerate() {
            if *n != 0 {
                TELLS[i][2].fetch_add(u64::from(*n), Relaxed);
                *n = 0;
            }
        }
        N[N_EXPAND_TRIED].fetch_add(u64::from(tw), Relaxed);
        N[N_EXPAND_LOOKED].fetch_add(u64::from(lk), Relaxed);
        (tw, lk, k) = (0, 0, 0);
    }
    LOCAL.set((all, tw, lk, k));
}

fn count_tell(src: u8, len: usize, hit: bool) {
    count_local(Some(src), false, false);
    if hit {
        let s = &TELLS[src as usize & 7];
        s[0].fetch_add(1, Relaxed);
        s[1].fetch_add(len as u64, Relaxed);
    }
}

/// (HLE) DirectStorage finished a request of `bytes` (all destinations: the census's whole).
pub(crate) fn ds_done(bytes: usize) {
    if configured() {
        N[N_DS_TELLS].fetch_add(1, Relaxed);
        N[N_DS_BYTES].fetch_add(bytes as u64, Relaxed);
    }
}

/// The writer a change is put down to: the lowest source bit told since (DirectStorage first), or none.
fn writer(by: u8) -> usize {
    if by == 0 { NSRC } else { by.trailing_zeros() as usize }
}

/// Untold changes named since the last line: address -> (bytes, times, partial, faulting code).
static UNTOLD: Mutex<Option<std::collections::HashMap<usize, (usize, u64, bool, Vec<usize>)>>> = Mutex::new(None);

/// What a texture's look was, for the line.
pub(crate) enum Seen {
    /// Its first read (nothing to compare).
    First,
    /// A movie plane (stays as it was).
    Movie,
    /// In write-watched memory (stays as it was).
    Watched,
    /// In view memory.
    View,
}

pub(crate) fn seen(s: Seen, ns: u64) {
    N[N_LOOKS].fetch_add(1, Relaxed);
    N[N_LOOK_NS].fetch_add(ns, Relaxed);
    N[match s {
        Seen::First => N_FIRST,
        Seen::Movie => N_MOVIE,
        Seen::Watched => N_WATCHED,
        Seen::View => N_VIEW,
    }]
    .fetch_add(1, Relaxed);
}

/// Why discovery hashed (verify).
#[derive(Clone, Copy)]
pub(crate) enum Why {
    /// The guard (or the write watch) said written.
    Guard,
    /// Its turn, young or hot: the guard said nothing.
    Blind,
    /// Only because a tell said changed (`verify` looks where the guard would not have).
    Forced,
    /// Partly mapped: read for what is there.
    Partial,
}

/// (verify) Discovery hashed a texture at `at` (`len` bytes) for `why`, and found it `changed`; `told` is what the
/// tells said since its last read (at frame `frame`).
pub(crate) fn verified(at: usize, len: usize, why: Why, changed: bool, told: &Look, since: u64, frame: u64, partial: bool) {
    N[N_HASHED].fetch_add(1, Relaxed);
    N[N_HASHED_BYTES].fetch_add(len as u64, Relaxed);
    N[match why {
        Why::Guard => N_HASH_GUARD,
        Why::Blind => N_HASH_BLIND,
        Why::Forced => N_HASH_FORCED,
        Why::Partial => N_HASH_PARTIAL,
    }]
    .fetch_add(1, Relaxed);
    let was_told = told.changed(since);
    if changed && was_told && !told.direct && told.whole {
        N[N_VIA_ONLY].fetch_add(1, Relaxed);
    }
    if changed {
        N[N_CHANGED].fetch_add(1, Relaxed);
        N[N_CHANGED_BYTES].fetch_add(len as u64, Relaxed);
        let w = if was_told { writer(told.by) } else { NSRC };
        CHANGED_BY[w][0].fetch_add(1, Relaxed);
        CHANGED_BY[w][1].fetch_add(len as u64, Relaxed);
        if !was_told {
            N[N_UNTOLD].fetch_add(1, Relaxed);
            N[N_UNTOLD_BYTES].fetch_add(len as u64, Relaxed);
            let rips = faulted_since(at, len, frame);
            let mut u = UNTOLD.lock().unwrap_or_else(|e| e.into_inner());
            let u = u.get_or_insert_with(Default::default);
            let e = u.entry(at).or_insert((len, 0, partial, Vec::new()));
            e.1 += 1;
            for r in rips {
                if !e.3.contains(&r) && e.3.len() < 4 {
                    e.3.push(r);
                }
            }
        }
    } else if was_told {
        N[N_TOLD_SAME].fetch_add(1, Relaxed);
    } else {
        N[N_PASS_WOULD].fetch_add(1, Relaxed);
        N[N_PASS_WOULD_BYTES].fetch_add(len as u64, Relaxed);
    }
}

/// (verify) Discovery did not look (the guard said unwritten, not its turn), and the tells said nothing either.
pub(crate) fn not_asked(told_changed: bool) {
    N[N_GUARD_ASKED].fetch_add(1, Relaxed);
    if told_changed {
        N[N_TOLD_UNASKED].fetch_add(1, Relaxed);
    }
}

/// (`1`) Passed over: no tell since its last read.
pub(crate) fn passed() {
    N[N_PASSED].fetch_add(1, Relaxed);
}

/// (`1`) Read on a tell (`len` bytes, the bytes `changed`), by the tells `told`.
pub(crate) fn read_on_tell(len: usize, changed: bool, told: &Look) {
    N[N_READ_TOLD].fetch_add(1, Relaxed);
    N[N_READ_TOLD_BYTES].fetch_add(len as u64, Relaxed);
    if changed {
        let w = writer(told.by);
        CHANGED_BY[w][0].fetch_add(1, Relaxed);
        CHANGED_BY[w][1].fetch_add(len as u64, Relaxed);
        N[N_CHANGED].fetch_add(1, Relaxed);
        N[N_CHANGED_BYTES].fetch_add(len as u64, Relaxed);
    } else {
        N[N_TOLD_SAME].fetch_add(1, Relaxed);
    }
}

/// (`1`) The safety net hashed `len` bytes at `at`; `found`: a change no tell named (the texture goes back to the
/// guard for good).
pub(crate) fn net(at: usize, len: usize, found: bool, frame: u64) {
    N[N_NET].fetch_add(1, Relaxed);
    N[N_NET_BYTES].fetch_add(len as u64, Relaxed);
    if found {
        N[N_NET_FOUND].fetch_add(1, Relaxed);
        N[N_DEMOTED].fetch_add(1, Relaxed);
        let rips = faulted_since(at, len, frame);
        let rips: Vec<String> = rips.into_iter().map(rip_text).collect();
        tracing::error!(
            at = format_args!("{at:#x}"),
            len,
            since_frame = frame,
            code = ?rips,
            "textures told (VICTORY_TEX_TOLD=1): THE SAFETY NET FOUND A TEXTURE CHANGED THAT NO TELL NAMED; it goes back to the guard for good"
        );
    }
}

/// (`texture::unchanged`, an upload's look whether the host copy holds the bytes) `told`: the tells' answer
/// (`Some(same)`), `same`: the digest's.
pub(crate) fn unchanged_look(told: Option<bool>, same: bool, bytes: usize) {
    N[N_UNCH_ASKED].fetch_add(1, Relaxed);
    N[N_UNCH_BYTES].fetch_add(bytes as u64, Relaxed);
    if let Some(t) = told {
        N[N_UNCH_TOLD].fetch_add(1, Relaxed);
        if t && !same {
            // (Named by the caller: `same_bytes_wrong`.)
            N[N_UNCH_WRONG].fetch_add(1, Relaxed);
        }
    }
}

/// Every meter period.
pub(crate) fn line(frames: f64) {
    N[N_TRACE_LINES].store(0, Relaxed);
    if !configured() || frames <= 0.0 {
        return;
    }
    // (verify, T6) The watched pages looked at again.
    watched_look();
    let n: [u64; NN] = std::array::from_fn(|i| N[i].swap(0, Relaxed));
    let f = |i: usize| n[i] as f64 / frames;
    let mib = |i: usize| n[i] as f64 / frames / (1 << 20) as f64;
    let tells: Vec<String> = (0..NSRC)
        .filter_map(|s| {
            let v: [u64; 3] = std::array::from_fn(|k| TELLS[s][k].swap(0, Relaxed));
            (v[2] != 0).then(|| {
                format!(
                    "{} {:.1} ({:.2} MiB where textures live; {:.0} in all)",
                    SRC_NAMES[s],
                    v[0] as f64 / frames,
                    v[1] as f64 / frames / (1 << 20) as f64,
                    v[2] as f64 / frames
                )
            })
        })
        .collect();
    let by: Vec<String> = (0..=NSRC)
        .filter_map(|s| {
            let v: [u64; 2] = std::array::from_fn(|k| CHANGED_BY[s][k].swap(0, Relaxed));
            (v[0] != 0).then(|| {
                format!(
                    "{} {:.2} ({:.2} MiB)",
                    if s == NSRC { "NO TELL" } else { SRC_NAMES[s] },
                    v[0] as f64 / frames,
                    v[1] as f64 / frames / (1 << 20) as f64
                )
            })
        })
        .collect();
    let firsts = |once: usize| -> Vec<String> {
        (0..=NSRC)
            .filter_map(|s| {
                let v: [u64; 2] = std::array::from_fn(|k| FIRST_BY[once][s][k].swap(0, Relaxed));
                (v[0] != 0).then(|| {
                    format!(
                        "{} {:.2} ({:.2} MiB)",
                        if s == NSRC { "no tell" } else { SRC_NAMES[s] },
                        v[0] as f64 / frames,
                        v[1] as f64 / frames / (1 << 20) as f64
                    )
                })
            })
            .collect()
    };
    let first = firsts(0);
    let once = firsts(1);
    let mut named: Vec<(usize, (usize, u64, bool, Vec<usize>))> =
        UNTOLD.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default().into_iter().collect();
    named.sort_by_key(|t| std::cmp::Reverse(t.1.0 as u64 * t.1.1));
    let named: Vec<String> = named
        .iter()
        .take(10)
        .map(|(at, (len, k, partial, rips))| {
            let rips: Vec<String> = rips.iter().map(|&r| rip_text(r)).collect();
            format!("{at:#x}+{len:#x} x{k}{} code [{}]", if *partial { " partly mapped" } else { "" }, rips.join(" "))
        })
        .collect();
    let m = mode();
    tracing::info!(
        "textures told (VICTORY_TEX_TOLD, engineer T), mode {m}, per frame: looks {:.1} (first reads {:.1} by who wrote their pages [{}], read once alone by who wrote their pages [{}], movie planes {:.1}, watched {:.1}, view {:.1}; {:.3} ms on the tells' look); \
         HASHED {:.1} ({:.2} MiB: the guard said written {:.1}, its turn/young/hot {:.1}, forced by a tell {:.1}, partly mapped {:.1}); \
         CHANGED {:.2} ({:.2} MiB) by who told: [{}] (told through another view of the page only {:.2}); UNTOLD {:.3} ({:.3} MiB) [{}]; told but the same {:.2}; told while discovery did not look {:.3} (of {:.1} not looked at); \
         `1` would pass over {:.1} hashed for nothing ({:.2} MiB); `1`: passed over {:.1}, read on a tell {:.2} ({:.2} MiB), safety net {:.2} ({:.2} MiB) FOUND {}, back to the guard {}; \
         uploads' same-bytes looks {:.1} ({:.2} MiB; the tells could answer {:.1}, of them wrong {}; shown at another address, the digest decides {:.1} ({:.2} MiB); held bytes gone by their note: told {}, UNTOLD {}); bake delta's looks the tells call unwritten {:.2}, of them WRONG {}; audit of the passed over {:.1}, STALE {}; \
         tells a frame by source: [{}]; DirectStorage requests {:.1} ({:.2} MiB in all); tells through a page shown twice {:.1} (views looked up {:.1}, stamped at other views {:.1}, queued {:.2}); title faults noted {:.1}; leaves {}; the tells' own time ~{:.3} thread-ms (one in 64 timed)",
        f(N_LOOKS),
        f(N_FIRST),
        first.join(", "),
        once.join(", "),
        f(N_MOVIE),
        f(N_WATCHED),
        f(N_VIEW),
        n[N_LOOK_NS] as f64 / frames / 1e6,
        f(N_HASHED),
        mib(N_HASHED_BYTES),
        f(N_HASH_GUARD),
        f(N_HASH_BLIND),
        f(N_HASH_FORCED),
        f(N_HASH_PARTIAL),
        f(N_CHANGED),
        mib(N_CHANGED_BYTES),
        by.join(", "),
        f(N_VIA_ONLY),
        f(N_UNTOLD),
        mib(N_UNTOLD_BYTES),
        named.join(", "),
        f(N_TOLD_SAME),
        f(N_TOLD_UNASKED),
        f(N_GUARD_ASKED),
        f(N_PASS_WOULD),
        mib(N_PASS_WOULD_BYTES),
        f(N_PASSED),
        f(N_READ_TOLD),
        mib(N_READ_TOLD_BYTES),
        f(N_NET),
        mib(N_NET_BYTES),
        n[N_NET_FOUND],
        n[N_DEMOTED],
        f(N_UNCH_ASKED),
        mib(N_UNCH_BYTES),
        f(N_UNCH_TOLD),
        n[N_UNCH_WRONG],
        f(N_HELD_TWICE),
        mib(N_HELD_TWICE_BYTES),
        n[N_NOTED_TOLD],
        n[N_NOTED_UNTOLD],
        f(N_BAKE_LOOKS),
        n[N_BAKE_WRONG],
        f(N_AUDIT_LOOKS),
        n[N_AUDIT_STALE],
        tells.join(", "),
        f(N_DS_TELLS),
        mib(N_DS_BYTES),
        f(N_EXPAND_TRIED),
        f(N_EXPAND_LOOKED),
        f(N_EXPANDED),
        f(N_QUEUED),
        f(N_FAULTS),
        LEAVES.load(Relaxed),
        n[N_TELL_NS] as f64 / frames / 1e6,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_are_newest_first_and_name_their_source() {
        let at = 0x7e00_0000_0000usize - (64 << 20);
        // No leaf: nothing stamped, and a look says it cannot tell (changed).
        assert!(!stamp(at, 4096, 5, S_DS));
        make_leaf(at >> LEAF_SHIFT);
        let before = now();
        let l = look(at, 3 * 4096, before);
        assert!(l.whole && !l.changed(before));
        assert!(stamp(at + 4096, 10, before + 10, S_MAP));
        assert!(stamp(at + 4096, 10, before + 5, S_DS)); // older: does not replace
        let l = look(at, 3 * 4096, before);
        assert!(l.changed(before));
        assert_eq!(l.newest, before + 10);
        assert_eq!(l.by, 1 << S_MAP);
        assert!(!look(at, 3 * 4096, before + 10).changed(before + 10));
        assert!(!look(at + 2 * 4096, 4096, before).changed(before));
    }
}
