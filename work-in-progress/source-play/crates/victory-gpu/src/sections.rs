//! (Engineer R3, `fault-sites\sections-card-memory.md`) Card memory laid out like the title's physical memory.
//!
//! The title shows one physical page at several GPU-view addresses (`CopyPageMappingsBatchX`, victory-hle
//! `xmem::map_alias`): its transient memory reuse. Each title buffer has its own copy in the card's memory, so what
//! shaders write through one address reaches the others only through title memory (the relay's landings, then the
//! other copies' refreshes take them again: refresh-work.md R2.2).
//!
//! **Census** (`VICTORY_SECTION_CENSUS=1`, diagnostics builds; `crate::inplace` lists the sections at 30 s and 150 s
//! with the same switch): every 5 s the title's GPU-view mapping calls (pages mapped, unmapped, and how many now show
//! another physical page than before, of them under a copy in the card's memory); every
//! `VICTORY_SECTION_CENSUS_S` (30) s, on a thread of its own, the copies in the card's memory of title buffers whose
//! memory is views of physical pages, grouped by the pages they share (two copies that show one page are in one
//! group): per group the sections its pages are of, today's card bytes against its distinct pages (what one card
//! memory per physical page takes), what else shows its pages (other copies, texture copies, views with no copy), per
//! frame the binds, declared shader writes, bytes sent up and fetched (landings), the title's lock windows over any
//! view of its pages by mode, and the mapping changes under its copies (what tile mappings would have to follow).

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use crate::shadow::Shadow;

const K64: usize = 64 << 10;

/// `VICTORY_SECTION_CENSUS=1` (diagnostics builds).
pub fn census_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| cfg!(feature = "diagnostics") && std::env::var("VICTORY_SECTION_CENSUS").as_deref() == Ok("1"))
}

/// Seconds between the census's group lines.
fn every_s() -> u64 {
    static S: OnceLock<u64> = OnceLock::new();
    *S.get_or_init(|| std::env::var("VICTORY_SECTION_CENSUS_S").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(30).max(5))
}

// GPU-view mapping calls since the 5-s line.
const M_CALLS: usize = 0;
const M_PAGES: usize = 1;
const M_UNMAPPED: usize = 2;
const M_CHANGED: usize = 3;
const M_FIRST: usize = 4;
const M_UNDER: usize = 5;
static MAPS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// The same since the group line (for its per-frame figures).
static MAPS_LONG: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// The lowest and highest GPU-view address mapped since the start.
static EXTENT: [AtomicU64; 2] = [AtomicU64::new(u64::MAX), AtomicU64::new(0)];
/// The copies in the card's memory over views (start, end), sorted; set by the census.
static SPANS: RwLock<Vec<(usize, usize)>> = RwLock::new(Vec::new());
/// Since the group line: pages under a copy whose shown page changed, by the copy's start.
static UNDER: Mutex<Option<HashMap<usize, u64>>> = Mutex::new(None);
/// Since the group line: the title's lock windows (address, bytes, mode), at most [`WINDOWS_MOST`].
static WINDOWS: Mutex<Vec<(usize, usize, u8)>> = Mutex::new(Vec::new());
const WINDOWS_MOST: usize = 1 << 18;
static WINDOWS_LOST: AtomicU64 = AtomicU64::new(0);

/// (victory-hle `xmem::map_alias_in`, before the change) The GPU view is to show at `[to, to + len)` the pages shown
/// at `[from, from + len)` (`from` 0: nothing).
pub fn gpu_view_mapping(to: usize, from: usize, len: usize) {
    if !census_on() || len == 0 {
        return;
    }
    let pages = len.div_ceil(K64) as u64;
    for m in [&MAPS, &MAPS_LONG] {
        m[M_CALLS].fetch_add(1, Relaxed);
    }
    if from == 0 {
        for m in [&MAPS, &MAPS_LONG] {
            m[M_UNMAPPED].fetch_add(pages, Relaxed);
        }
        return;
    }
    EXTENT[0].fetch_min(to as u64, Relaxed);
    EXTENT[1].fetch_max((to + len) as u64, Relaxed);
    let (mut changed, mut first) = (0u64, 0u64);
    let mut under: Vec<usize> = Vec::new();
    {
        let spans = SPANS.read().unwrap_or_else(|e| e.into_inner());
        for k in 0..pages as usize {
            let at = to + k * K64;
            let was = crate::inplace::key_of(at);
            if was == crate::inplace::key_of(from + k * K64) {
                continue;
            }
            changed += 1;
            first += u64::from(was.is_none());
            let i = spans.partition_point(|s| s.0 <= at);
            if i > 0 && at < spans[i - 1].1 {
                under.push(spans[i - 1].0);
            }
        }
    }
    for m in [&MAPS, &MAPS_LONG] {
        m[M_PAGES].fetch_add(pages, Relaxed);
        m[M_CHANGED].fetch_add(changed, Relaxed);
        m[M_FIRST].fetch_add(first, Relaxed);
        m[M_UNDER].fetch_add(under.len() as u64, Relaxed);
    }
    if !under.is_empty() {
        let mut u = UNDER.lock().unwrap_or_else(|e| e.into_inner());
        let u = u.get_or_insert_with(Default::default);
        for start in under {
            *u.entry(start).or_default() += 1;
        }
    }
}

/// (`crate::lockmeter::locked`) The title's inner lock returned a window.
pub(crate) fn window(ptr: usize, bytes: usize, mode: u8) {
    let mut w = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
    if w.len() < WINDOWS_MOST {
        w.push((ptr, bytes, mode));
    } else {
        WINDOWS_LOST.fetch_add(1, Relaxed);
    }
}

/// Frames and the start of the census period.
static PERIOD: Mutex<(f64, u64)> = Mutex::new((0.0, 0));
static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Every 5 s (`Host`'s lines), over `frames` frames.
pub(crate) fn line(frames: f64) {
    card_line(frames);
    if !census_on() {
        return;
    }
    let f = frames.max(1.0);
    let m: [u64; 6] = std::array::from_fn(|i| MAPS[i].swap(0, Relaxed));
    tracing::info!(
        "section census (R3): the title's GPU-view mapping calls per frame {:.1}: pages mapped {:.1}, unmapped {:.1}, \
         showing another physical page than before {:.2} (first maps {:.2}), of them under a copy in the card's memory {:.3}",
        m[M_CALLS] as f64 / f,
        m[M_PAGES] as f64 / f,
        m[M_UNMAPPED] as f64 / f,
        m[M_CHANGED] as f64 / f,
        m[M_FIRST] as f64 / f,
        m[M_UNDER] as f64 / f,
    );
    let now = crate::host::now_ms();
    let frames_now = {
        let mut p = PERIOD.lock().unwrap_or_else(|e| e.into_inner());
        if p.1 == 0 {
            p.1 = now.max(1);
        }
        p.0 += frames;
        if now < p.1 + every_s() * 1000 || BUSY.load(Relaxed) {
            // The copies' spans for the mapping hook, at the period's first line (the group line sets them too).
            if p.0 <= frames {
                refresh_spans();
            }
            return;
        }
        let out = p.0;
        *p = (0.0, now);
        out
    };
    BUSY.store(true, Relaxed);
    std::thread::spawn(move || {
        groups(frames_now);
        BUSY.store(false, Relaxed);
    });
}

/// The copies in the card's memory over views of physical pages, not in the wc arena, not in place.
fn view_copies() -> Vec<Arc<Shadow>> {
    let arena = crate::wcread::span();
    crate::shadow::carded_copies()
        .into_iter()
        .filter(|c| !c.in_place())
        .filter(|c| {
            let (s, l) = c.span();
            let (a, b) = (s as usize, (s + l) as usize);
            !(arena.0 < arena.1 && arena.0 < b && a < arena.1) && crate::inplace::shown_bytes(a, l as usize) == Some(l)
        })
        .collect()
}

fn refresh_spans() {
    let mut spans: Vec<(usize, usize)> = view_copies()
        .iter()
        .map(|c| {
            let (s, l) = c.span();
            (s as usize, (s + l) as usize)
        })
        .collect();
    spans.sort_unstable();
    *SPANS.write().unwrap_or_else(|e| e.into_inner()) = spans;
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// One copy's figures for the line.
struct Member {
    start: usize,
    len: usize,
    /// Its 64 KiB pages' (section, offset), `None` where none is shown.
    pages: Vec<Option<(usize, u64)>>,
    /// Binds, declared, up, fetched since the last line.
    n: [u64; 4],
}

fn groups(frames: f64) {
    let f = frames.max(1.0);
    let mib = |b: f64| b / f / (1 << 20) as f64;
    let copies: Vec<Member> = view_copies()
        .iter()
        .map(|c| {
            let (s, l) = c.span();
            let (start, len) = (s as usize, l as usize);
            let first = start & !(K64 - 1);
            let pages = (first..start + len).step_by(K64).map(crate::inplace::key_of).collect();
            Member { start, len, pages, n: std::array::from_fn(|i| c.census()[i].swap(0, Relaxed)) }
        })
        .collect();
    {
        let mut spans: Vec<(usize, usize)> = copies.iter().map(|c| (c.start, c.start + c.len)).collect();
        spans.sort_unstable();
        *SPANS.write().unwrap_or_else(|e| e.into_inner()) = spans;
    }
    // Pages to the copies that show them; copies into groups by the pages they share.
    let mut owner: HashMap<(usize, u64), usize> = HashMap::new();
    let mut parent: Vec<usize> = (0..copies.len()).collect();
    for (i, c) in copies.iter().enumerate() {
        for key in c.pages.iter().flatten() {
            match owner.get(key) {
                Some(&j) => {
                    let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                    if a != b {
                        parent[a] = b;
                    }
                }
                None => {
                    owner.insert(*key, i);
                }
            }
        }
    }
    let mut by_root: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..copies.len() {
        let r = find(&mut parent, i);
        by_root.entry(r).or_default().push(i);
    }
    let mut groups: Vec<Vec<usize>> = by_root.into_values().collect();
    let bytes_of = |g: &[usize]| g.iter().map(|&i| copies[i].len.next_multiple_of(K64)).sum::<usize>();
    groups.sort_by_key(|g| std::cmp::Reverse(bytes_of(g)));
    let group_of: HashMap<usize, usize> = groups.iter().enumerate().flat_map(|(gi, g)| g.iter().map(move |&i| (i, gi))).collect();
    let page_group: HashMap<(usize, u64), usize> = owner.iter().map(|(&k, &i)| (k, group_of[&i])).collect();
    // The title's windows since the last line, over any view of a group's pages: read (1, 3) and write (2, 4, 5)
    // windows and bytes, by group.
    let windows = std::mem::take(&mut *WINDOWS.lock().unwrap_or_else(|e| e.into_inner()));
    let lost = WINDOWS_LOST.swap(0, Relaxed);
    let mut win: HashMap<usize, [u64; 4]> = HashMap::new();
    for &(ptr, bytes, mode) in &windows {
        let mut seen: Vec<usize> = Vec::new();
        for page in ((ptr & !(K64 - 1))..ptr + bytes).step_by(K64) {
            if let Some(key) = crate::inplace::key_of(page)
                && let Some(&g) = page_group.get(&key)
                && !seen.contains(&g)
            {
                seen.push(g);
                let w = win.entry(g).or_default();
                let at = if matches!(mode, 1 | 3) { 0 } else { 2 };
                w[at] += 1;
                w[at + 1] += bytes as u64;
            }
        }
    }
    let under = UNDER.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
    let start_index: HashMap<usize, usize> = copies.iter().enumerate().map(|(i, c)| (c.start, i)).collect();
    let mut churn: HashMap<usize, u64> = HashMap::new();
    for (start, n) in &under {
        if let Some(i) = start_index.get(start) {
            *churn.entry(group_of[i]).or_default() += n;
        }
    }
    let sections: HashMap<usize, (u64, bool)> = crate::inplace::sections_list().into_iter().map(|(h, b, c)| (h, (b, c))).collect();
    let ml: [u64; 6] = std::array::from_fn(|i| MAPS_LONG[i].swap(0, Relaxed));
    let today: usize = copies.iter().map(|c| c.len.next_multiple_of(K64)).sum();
    let distinct = owner.len() * K64;
    let (twins_bytes, card_bytes) = crate::shadow::card_bytes();
    let shared = groups.iter().filter(|g| g.len() > 1).count();
    tracing::info!(
        "section census (R3) over {frames:.0} frames: {} copies in the card's memory over views of physical pages ({} MiB, rounded to 64 KiB), \
         their distinct physical pages {} MiB; {} groups, {shared} of them of 2+ copies sharing pages; all copies in the card's memory {} MiB, \
         their before twins {} MiB; sections made {} ({} MiB in all); the GPU view mapped since the start {:#x}..{:#x}; GPU-view mapping per \
         frame: calls {:.1}, pages {:.1}, unmapped {:.1}, another page than before {:.2} (first maps {:.2}), under these copies {:.3}; windows {} (lost {lost})",
        copies.len(),
        today >> 20,
        distinct >> 20,
        groups.len(),
        card_bytes >> 20,
        twins_bytes >> 20,
        sections.len(),
        sections.values().map(|s| s.0).sum::<u64>() >> 20,
        EXTENT[0].load(Relaxed),
        EXTENT[1].load(Relaxed),
        ml[M_CALLS] as f64 / f,
        ml[M_PAGES] as f64 / f,
        ml[M_UNMAPPED] as f64 / f,
        ml[M_CHANGED] as f64 / f,
        ml[M_FIRST] as f64 / f,
        ml[M_UNDER] as f64 / f,
        windows.len(),
    );
    // The groups, the biggest first (those of one copy only as a total).
    let mut alone = (0usize, 0usize, [0u64; 4]);
    for (gi, g) in groups.iter().enumerate() {
        if g.len() < 2 {
            alone.0 += 1;
            alone.1 += bytes_of(g);
            for k in 0..4 {
                alone.2[k] += copies[g[0]].n[k];
            }
            continue;
        }
        let mut keys: Vec<(usize, u64)> = g.iter().flat_map(|&i| copies[i].pages.iter().flatten().copied()).collect();
        keys.sort_unstable();
        keys.dedup();
        let mut by_section: BTreeMap<usize, usize> = BTreeMap::new();
        for k in &keys {
            *by_section.entry(k.0).or_default() += 1;
        }
        // What else shows the group's pages: addresses outside its copies with another copy (or window) over them,
        // of them in the card's memory; texture copies; addresses with no copy at all.
        let spans: Vec<(usize, usize)> = g.iter().map(|&i| (copies[i].start, copies[i].start + copies[i].len)).collect();
        let (mut other_copy, mut textures, mut bare, mut twice) = (0usize, 0usize, 0usize, 0usize);
        // Pages a texture's copy shows (at any address, its own copies' included).
        let mut tex_keys: std::collections::HashSet<(usize, u64)> = std::collections::HashSet::new();
        for k in &keys {
            let Some(&first) = crate::inplace::views_of_section(k.0, k.1, K64).first() else {
                continue;
            };
            let all = crate::inplace::pages_of(first.0);
            twice += usize::from(all.len() >= 2);
            for at in all {
                let tex = crate::resource::texture_copy_meets(at as u64, (at + K64) as u64);
                if tex {
                    tex_keys.insert(*k);
                }
                if spans.iter().any(|&(a, b)| at < b && a < at + K64) {
                    continue;
                }
                if tex {
                    textures += 1;
                } else if crate::shadow::copy_over(at as u64) {
                    other_copy += 1;
                } else {
                    bare += 1;
                }
            }
        }
        let n: [u64; 4] = std::array::from_fn(|k| g.iter().map(|&i| copies[i].n[k]).sum());
        let w = win.get(&gi).copied().unwrap_or_default();
        let secs: Vec<String> = by_section
            .iter()
            .map(|(&s, &pages)| {
                let (bytes, committed) = sections.get(&s).copied().unwrap_or((0, false));
                let (shown, shown_twice) = crate::inplace::section_shown(s);
                format!(
                    "{s:#x} ({} MiB{}; pages shown {shown}, at 2+ addresses {shown_twice}): {pages} pages of the group",
                    bytes >> 20,
                    if committed { ", committed" } else { "" }
                )
            })
            .collect();
        // How many of the group's copies show each page.
        let mut shown_by: HashMap<(usize, u64), usize> = HashMap::new();
        for &i in g {
            let mut own: Vec<(usize, u64)> = copies[i].pages.iter().flatten().copied().collect();
            own.sort_unstable();
            own.dedup();
            for k in own {
                *shown_by.entry(k).or_default() += 1;
            }
        }
        let mut members: Vec<&usize> = g.iter().collect();
        members.sort_by_key(|&&i| std::cmp::Reverse(copies[i].len));
        let list: Vec<String> = members
            .iter()
            .take(24)
            .map(|&&i| {
                let c = &copies[i];
                let shared = c.pages.iter().flatten().filter(|k| shown_by.get(*k).is_some_and(|&n| n > 1)).count();
                let secs: std::collections::BTreeSet<usize> = c.pages.iter().flatten().map(|k| k.0).collect();
                let tex = c.pages.iter().flatten().filter(|k| tex_keys.contains(*k)).count();
                format!(
                    "{:#x}+{:#x} (pages {}, shared {shared}, texture pages {tex}, sections {}; binds {:.1}, declared {:.2}, up {:.2}, fetched {:.2} MiB)",
                    c.start,
                    c.len,
                    c.pages.len(),
                    secs.len(),
                    c.n[0] as f64 / f,
                    mib(c.n[1] as f64),
                    mib(c.n[2] as f64),
                    mib(c.n[3] as f64)
                )
            })
            .collect();
        tracing::info!(
            "section census (R3) group {}: {} copies, today {} MiB on the card, its distinct physical pages {} MiB ({} pages shown at 2+ \
             addresses, {} of them shown by a texture's copy too); sections [{}]; at addresses outside its copies the pages are shown by other copies {other_copy}, texture copies \
             {textures}, no copy {bare}; per frame: binds {:.1}, shader writes declared {:.2} MiB, sent up {:.2} MiB, fetched (landings) \
             {:.2} MiB; the title's lock windows over its pages since the last line: read {} ({} KiB), write {} ({} KiB); GPU-view \
             mapping changes under its copies {:.3} pages a frame; copies: {}",
            gi + 1,
            g.len(),
            bytes_of(g) >> 20,
            (keys.len() * K64) >> 20,
            twice,
            tex_keys.len(),
            secs.join("; "),
            n[0] as f64 / f,
            mib(n[1] as f64),
            mib(n[2] as f64),
            mib(n[3] as f64),
            w[0],
            w[1] >> 10,
            w[2],
            w[3] >> 10,
            churn.get(&gi).copied().unwrap_or(0) as f64 / f,
            list.join(" | ")
        );
        // (For the planes: engineer K5's ped draws pick a vertex place in one of two buffers by offset.) Of each copy of
        // 16 MiB or more in the group: its pages (64 KiB, numbered from its start) shown by another copy of the group, as
        // runs, each with the other copies' starts.
        let mut who: HashMap<(usize, u64), Vec<usize>> = HashMap::new();
        for &i in g {
            for k in copies[i].pages.iter().flatten() {
                let v = who.entry(*k).or_default();
                if !v.contains(&i) {
                    v.push(i);
                }
            }
        }
        for &&i in members.iter().filter(|&&&i| copies[i].len >= 16 << 20) {
            let c = &copies[i];
            let mut runs: Vec<(usize, usize, Vec<usize>)> = Vec::new();
            for (p, k) in c.pages.iter().enumerate() {
                let Some(k) = k else { continue };
                let mut others: Vec<usize> = who.get(k).into_iter().flatten().filter(|&&j| j != i).map(|&j| copies[j].start).collect();
                if others.is_empty() {
                    continue;
                }
                others.sort_unstable();
                match runs.last_mut() {
                    Some(r) if r.1 + 1 == p && r.2 == others => r.1 = p,
                    _ => runs.push((p, p, others)),
                }
            }
            let text: Vec<String> = runs
                .iter()
                .map(|(a, b, o)| {
                    let with: Vec<String> = o.iter().map(|s| format!("{s:#x}")).collect();
                    if a == b { format!("{a} (with {})", with.join(" ")) } else { format!("{a}-{b} (with {})", with.join(" ")) }
                })
                .collect();
            tracing::info!(
                "section census (R3) group {}: shared pages of {:#x}+{:#x} (64 KiB pages from its start, {} of {}): {}",
                gi + 1,
                c.start,
                c.len,
                runs.iter().map(|r| r.1 - r.0 + 1).sum::<usize>(),
                c.pages.len(),
                text.join(", ")
            );
        }
    }
    tracing::info!(
        "section census (R3) copies sharing no page with another: {} ({} MiB); per frame binds {:.1}, declared {:.2} MiB, up {:.2} MiB, fetched {:.2} MiB",
        alone.0,
        alone.1 >> 20,
        alone.2[0] as f64 / f,
        mib(alone.2[1] as f64),
        mib(alone.2[2] as f64),
        mib(alone.2[3] as f64)
    );
}

// =====================================================================================================================
// `VICTORY_SECTION_CARD=1|verify` (every build, default off), with `VICTORY_SECTION_CARD_AT=<hex address>[,...]`
// (or `size+<hex bytes>`, or `section+<MiB>`: the reserved section of that size, engineer R4).
//
// The CHOSEN sections are those whose pages the first copy in the card's memory made over a named address shows. From
// then on every copy in the card's memory that starts on a 64 KiB line and whose every 64 KiB page is a page of a
// chosen section is a MEMBER (a copy over the chosen sections that is not is counted: "partly").
//
// With `1` the members are one reserved buffer of ours, each at an offset of its own, and their 64 KiB tiles are mapped
// (`UpdateTileMappings`, on the host's queue) onto card memory of ours at ONE TILE PER PHYSICAL PAGE: two members that
// show one physical page are one card memory, as they are one memory on the console. What shaders write into a member
// stays on the card (no flight, compare, fetch or merge, no card-unknown marks): the page is AHEAD (title memory and
// the members' CPU sides hold older bytes) until a CPU reader needs it:
// - the title's inner lock opens a window over any view of an ahead page: the page lands first (the card's bytes
//   fetched and merged into title memory as the relay merges, before the title has the pointer);
// - (sections-9) a refresh of a member takes title memory over an ahead page: nothing lands; the dwords where title
//   memory differs from the members' CPU side (alike in every member showing the page: what last went up from title
//   memory) go up, the card keeps its bytes everywhere else (sections-7 landed first: a loop of fetches; sections-8
//   left the take out: the title's writes there were lost, r3-chk8);
// - the title changes a mapping over a member: its ahead pages land first, and its tiles follow the new pages.
// A landed page is put into every member's CPU side, so all of them hold title memory's bytes there.
//
// With `verify` the members keep their own card copies and today's copy-back; beside it the same bookkeeping, and what
// would differ is counted and named: (1) a member refreshed for its lists while another member's declared shader
// write over the same physical page is still in the air (not landed): today it reads the older bytes, with one card
// memory it reads the other's (by member pair, pages and bytes); (2) a member's shader writes declared in the same
// submission as another member's refresh over the same physical page (order in the submission unknown); (3) the
// title's lock windows over ahead pages (the card's bytes against title memory, words compared); (4) takes over ahead
// pages (re-takes of our landings: what `1` drops); (5) mapping changes under members; (6) copies over the chosen
// sections that are not members, and texture copies over members' pages.

use std::collections::HashSet;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

/// 0 off, 1 on, 2 verify.
pub(crate) fn card_mode() -> u8 {
    static SET: OnceLock<u8> = OnceLock::new();
    *SET.get_or_init(|| {
        let v = match std::env::var("VICTORY_SECTION_CARD").as_deref().map(str::trim) {
            Ok("1") => 1,
            Ok("verify") => 2,
            _ => 0,
        };
        if v != 0 && chosen_at().is_empty() {
            tracing::warn!("VICTORY_SECTION_CARD needs VICTORY_SECTION_CARD_AT=<hex address of a copy, size+<hex bytes>, or section+<MiB>>: off");
            return 0;
        }
        if v != 0 {
            tracing::info!(
                mode = if v == 1 { "on" } else { "verify" },
                at = ?chosen_at().iter().map(|a| match a { Chosen::At(a) => format!("{a:#x}"), Chosen::Size(s) => format!("size+{s:#x}"), Chosen::Section(m) => format!("section+{m} MiB reserved") }).collect::<Vec<_>>(),
                "card memory by section (VICTORY_SECTION_CARD, engineer R3): copies whose pages all lie in the sections of the named copies {}",
                if v == 1 { "share one card memory per physical page (reserved buffer, tiles on our heaps); their shader writes stay on the card until a CPU reader needs them" } else { "keep today's copies and copy-back; what one card memory per page would change is counted" }
            );
        }
        v
    })
}

/// What names the copy whose sections are chosen: an address in it, its exact size (`size+<hex>`), or (engineer R4)
/// the size in whole MiB of the RESERVED section every page of it lies in (`section+<decimal MiB>`, as the in-place
/// census prints it: "section 0x.. of N MB, reserved"): the group forms at the first card copy over that section.
#[derive(Debug, PartialEq)]
enum Chosen {
    At(usize),
    Size(usize),
    Section(u64),
}

fn chosen_at() -> &'static [Chosen] {
    static AT: OnceLock<Vec<Chosen>> = OnceLock::new();
    AT.get_or_init(|| parse_chosen(&std::env::var("VICTORY_SECTION_CARD_AT").unwrap_or_default()))
}

fn parse_chosen(v: &str) -> Vec<Chosen> {
    let hex = |s: &str| usize::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok();
    v.split(',')
        .filter_map(|s| match (s.trim().strip_prefix("size+"), s.trim().strip_prefix("section+")) {
            (Some(n), _) => hex(n).map(Chosen::Size),
            (_, Some(n)) => n.trim().parse().ok().map(Chosen::Section),
            _ => hex(s).map(Chosen::At),
        })
        .collect()
}

/// (No group yet) whether the copy `[start, start + len)`, whose 64 KiB pages show `keys`, names the group.
/// `made`: the sections the runtime made (handle, bytes, committed).
fn names_group(chosen: &[Chosen], start: usize, len: usize, keys: &[(usize, u64)], made: &[(usize, u64, bool)]) -> bool {
    chosen.iter().any(|c| match *c {
        Chosen::At(a) => (start..start + len).contains(&a),
        Chosen::Size(s) => s == len,
        Chosen::Section(mib) => {
            !keys.is_empty() && keys.iter().all(|k| made.iter().any(|&(h, bytes, committed)| h == k.0 && !committed && bytes >> 20 == mib))
        }
    })
}

/// The members' reserved buffer's bytes (its address space only).
const VIRT_BYTES: u64 = 2 << 30;
/// Tiles of one of our heaps (64 MiB).
const HEAP_TILES: u32 = 1024;

struct Mem {
    start: usize,
    len: usize,
    /// Its offset in the members' buffer (`1`).
    offset: u64,
    /// Its 64 KiB pages' (section, offset), in order.
    keys: Vec<(usize, u64)>,
    copy: std::sync::Weak<Shadow>,
}

#[derive(Default)]
struct Group {
    sections: Vec<usize>,
    resource: Option<ID3D12Resource>,
    next: u64,
    heaps: Vec<ID3D12Heap>,
    tiles: u32,
    key_tile: HashMap<(usize, u64), u32>,
    members: Vec<Mem>,
    by_key: HashMap<(usize, u64), Vec<usize>>,
    /// Pages whose card bytes title memory has not got (`1`), or would not have (verify).
    ahead: HashSet<(usize, u64)>,
    /// (verify) Per page, the member last brought up to date over it for its lists, and the submission.
    bound: HashMap<(usize, u64), (usize, u64)>,
    /// (verify) Lag pages of this submission, by (member, page): the submission.
    lag_now: HashMap<(usize, (usize, u64)), u64>,
    gave_up: Option<&'static str>,
}

static GROUP: Mutex<Option<Group>> = Mutex::new(None);

fn group() -> std::sync::MutexGuard<'static, Option<Group>> {
    GROUP.lock().unwrap_or_else(|e| e.into_inner())
}

// Counters since the 5-s line.
const C_MEMBERS: usize = 0;
const C_MEMBER_BYTES: usize = 1;
const C_PARTLY: usize = 2;
const C_KEPT: usize = 3; // bytes of declared shader writes kept on the card (1) / that would be (verify)
const C_DECLARES: usize = 4;
const C_WIN: usize = 5; // windows over ahead pages
const C_WIN_PAGES: usize = 6;
const C_TAKE: usize = 7; // takes over ahead pages
const C_TAKE_PAGES: usize = 8;
const C_LAND_NS: usize = 9;
const C_LANDED: usize = 10; // pages landed (1)
const C_REMAP: usize = 11; // mapping changes under members (pages)
const C_REPOINT: usize = 12; // tiles mapped anew
const C_LAG: usize = 13; // verify (1): refreshes of a member over pages another member's write is in the air over
const C_LAG_PAGES: usize = 14;
const C_SAME: usize = 15; // verify (2): same submission
const C_SAME_PAGES: usize = 16;
const C_V_WORDS: usize = 17; // verify (3)
const C_V_DIFFER: usize = 18;
const C_TEXTURE: usize = 19; // texture copies over members' pages
const C_MAP_NS: usize = 20;
const C_JOIN_AHEAD: usize = 21; // members made over pages already ahead
const C_LAG_OVER: usize = 22; // verify: of the lag pages, those the refreshed member itself declares a write over in that submission
const C_EXCLUDED: usize = 23; // copies refused for sharing a page with a refused copy
const C_CONTESTED: usize = 24; // members' pages a refused copy shows (0 is the goal)
const C_TEX: usize = 25; // texture refreshes over ahead pages
const C_TEX_PAGES: usize = 26;
const C_LAG_CHANGED: usize = 27; // verify: lag pages whose write in the air turned out to change bytes (fetched)
const C_LAG_SAME: usize = 28; // verify: lag pages whose write in the air changed nothing there (never fetched)
const CN: usize = 36;

/// (verify) Lag pages waiting for their writer's landing: (writer's start, the writer's title address of the page) ->
/// (pages counted, frame noted). A fetch of the writer's piece there confirms bytes changed; none within
/// [`LAG_FRAMES`] frames, that the write changed nothing there.
static PENDING_LAG: Mutex<Option<HashMap<(usize, usize), (u64, u64)>>> = Mutex::new(None);
/// (verify) The same for same-submission pages: (the writer's start, its title address of the page).
static PENDING_SAME: Mutex<Option<HashMap<(usize, usize), (u64, u64)>>> = Mutex::new(None);
const C_SAME_CHANGED: usize = 29;
const C_SAME_SAME: usize = 30;
const C_MERGE_BYTES: usize = 31; // (1) takes over ahead pages: bytes of the dwords title memory changed, sent up
const C_MERGE_RUNS: usize = 32;
const C_ALIKE: usize = 33; // (1) bytes put into other members' CPU sides to keep them alike ([`taken`])
const C_JOIN_REF: usize = 34; // (1) pages of a member made over ahead pages whose CPU side came from another member
const C_JOIN_NOREF: usize = 35; // (1) such pages no other member showed (CPU side from title memory)
const LAG_FRAMES: u64 = 16;
static C: [AtomicU64; CN] = [const { AtomicU64::new(0) }; CN];
/// Since the start.
static TOTAL: [AtomicU64; CN] = [const { AtomicU64::new(0) }; CN];
static SAID: AtomicU64 = AtomicU64::new(0);
/// (verify) The pairs that lag, by (refreshed member's start, writer's start): pages.
static LAG_PAIRS: Mutex<Option<HashMap<(usize, usize), u64>>> = Mutex::new(None);

fn count(k: usize, n: u64) {
    C[k].fetch_add(n, Relaxed);
    TOTAL[k].fetch_add(n, Relaxed);
}

fn said() -> bool {
    SAID.fetch_add(1, Relaxed) < 40
}

/// The members' reserved buffer, made at the first member (`1`).
fn reserved(device: &ID3D12Device) -> Option<ID3D12Resource> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: VIRT_BYTES,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation; the description lives through the call.
    match unsafe { device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made) } {
        Ok(()) => made,
        Err(e) => {
            tracing::warn!(error = %e, "card memory by section: the members' reserved buffer was refused");
            None
        }
    }
}

impl Group {
    /// The tile of page `key`, a new one if it has none.
    fn tile(&mut self, device: &ID3D12Device, key: (usize, u64)) -> Option<u32> {
        if let Some(&t) = self.key_tile.get(&key) {
            return Some(t);
        }
        let t = self.tiles;
        if t / HEAP_TILES >= self.heaps.len() as u32 {
            let desc = D3D12_HEAP_DESC {
                SizeInBytes: u64::from(HEAP_TILES) * K64 as u64,
                Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                Alignment: 0,
                Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
            };
            let mut heap: Option<ID3D12Heap> = None;
            // SAFETY: plain creation.
            if let Err(e) = unsafe { device.CreateHeap(&desc, &mut heap) } {
                tracing::warn!(error = %e, "card memory by section: no heap for more tiles");
                return None;
            }
            self.heaps.push(heap?);
        }
        self.tiles += 1;
        self.key_tile.insert(key, t);
        Some(t)
    }

    /// Maps the members' buffer's tiles from byte `offset` on onto the tiles of `keys`, in one call per heap.
    fn map(&mut self, device: &ID3D12Device, queue: &ID3D12CommandQueue, offset: u64, keys: &[(usize, u64)]) -> Option<()> {
        let resource = self.resource.clone()?;
        let began = std::time::Instant::now();
        let first = (offset / K64 as u64) as u32;
        let mut pairs: Vec<(u32, u32)> = Vec::with_capacity(keys.len());
        for (i, &k) in keys.iter().enumerate() {
            pairs.push((first + i as u32, self.tile(device, k)?));
        }
        let mut by_heap: BTreeMap<u32, Vec<(u32, u32)>> = BTreeMap::new();
        for (v, t) in pairs {
            by_heap.entry(t / HEAP_TILES).or_default().push((v, t % HEAP_TILES));
        }
        for (h, pairs) in by_heap {
            let (mut coords, mut sizes, mut starts, mut counts) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            let mut i = 0;
            while i < pairs.len() {
                let (v0, t0) = pairs[i];
                let mut n = 1u32;
                while i + (n as usize) < pairs.len() && pairs[i + n as usize] == (v0 + n, t0 + n) {
                    n += 1;
                }
                coords.push(D3D12_TILED_RESOURCE_COORDINATE { X: v0, ..Default::default() });
                sizes.push(D3D12_TILE_REGION_SIZE { NumTiles: n, ..Default::default() });
                starts.push(t0);
                counts.push(n);
                i += n as usize;
            }
            let heap = self.heaps.get(h as usize)?;
            // SAFETY: our live reserved buffer and heap; the arrays hold one entry per run and live through the call.
            unsafe {
                queue.UpdateTileMappings(
                    &resource,
                    coords.len() as u32,
                    Some(coords.as_ptr()),
                    Some(sizes.as_ptr()),
                    heap,
                    starts.len() as u32,
                    None,
                    Some(starts.as_ptr()),
                    Some(counts.as_ptr()),
                    D3D12_TILE_MAPPING_FLAG_NONE,
                );
            }
        }
        count(C_MAP_NS, began.elapsed().as_nanos() as u64);
        Some(())
    }
}

/// (`crate::shadow`'s lookup, before the shadow table is locked) A copy in the card's memory is about to be made for
/// title buffer `[start, start + len)`, `size` bytes: with `1`, a member's place in the members' buffer (the buffer and
/// the byte offset). With verify a member is noted, and `None` (its own card copy, as today).
pub(crate) fn card_for(host: &crate::host::Host, start: u64, len: u64, size: u64) -> Option<(ID3D12Resource, u64)> {
    let m = card_mode();
    if m == 0 {
        return None;
    }
    let (start, len) = (start as usize, len as usize);
    if len == 0 || !start.is_multiple_of(K64) || size % K64 as u64 != 0 {
        return None;
    }
    let keys: Option<Vec<(usize, u64)>> = (start..start + len).step_by(K64).map(crate::inplace::key_of).collect();
    let keys = keys?;
    let made = if CHOSEN.get().is_none() { crate::inplace::sections_list() } else { Vec::new() };
    let mut g = group();
    if g.is_none() {
        if !names_group(chosen_at(), start, len, &keys, &made) {
            return None;
        }
        let mut sections: Vec<usize> = keys.iter().map(|k| k.0).collect();
        sections.sort_unstable();
        sections.dedup();
        let resource = if m == 1 { Some(reserved(&host.device)?) } else { None };
        tracing::info!(
            start = format_args!("{start:#x}"),
            len = format_args!("{len:#x}"),
            sections = ?sections.iter().map(|s| format!("{s:#x}")).collect::<Vec<_>>(),
            bytes = ?sections.iter().map(|s| made.iter().find(|m| m.0 == *s).map(|m| format!("{:#x}{}", m.1, if m.2 { " committed" } else { " reserved" }))).collect::<Vec<_>>(),
            "card memory by section: the chosen sections"
        );
        let _ = CHOSEN.set(sections.clone());
        *g = Some(Group { sections, resource, ..Default::default() });
    }
    let g = g.as_mut()?;
    if g.gave_up.is_some() {
        return None;
    }
    if !keys.iter().all(|k| g.sections.contains(&k.0)) {
        if keys.iter().any(|k| g.sections.contains(&k.0)) {
            count(C_PARTLY, 1);
            if said() {
                tracing::info!(start = format_args!("{start:#x}"), len = format_args!("{len:#x}"), "card memory by section: a copy over the chosen sections that is not a member (pages elsewhere too)");
            }
        }
        return None;
    }
    // A texture's copy over its pages (here or at another view): a member all the same; its ahead pages land before
    // the texture is brought up to date ([`before_texture`]), as today's landings reach it. Counted.
    let views: Vec<(usize, usize)> = keys.iter().flat_map(|k| crate::inplace::views_of_section(k.0, k.1, K64)).collect();
    if crate::resource::texture_copy_meets(start as u64, (start + len) as u64)
        || views.iter().any(|&(a, b)| crate::resource::texture_copy_meets(a as u64, (a + b) as u64))
    {
        count(C_TEXTURE, 1);
        if said() {
            tracing::info!(start = format_args!("{start:#x}"), len = format_args!("{len:#x}"), "card memory by section: a member with a texture's copy over its pages (they land before the texture's refreshes)");
        }
    }
    let ahead = keys.iter().filter(|k| g.ahead.contains(k)).count();
    if ahead != 0 {
        count(C_JOIN_AHEAD, 1);
    }
    let offset = g.next;
    if m == 1 {
        if offset + size > VIRT_BYTES {
            return None;
        }
        g.map(&host.device, host.queue(), offset, &keys)?;
    }
    g.next += size;
    let index = g.members.len();
    for &k in &keys {
        g.by_key.entry(k).or_default().push(index);
    }
    count(C_MEMBERS, 1);
    count(C_MEMBER_BYTES, size);
    if said() {
        tracing::info!(
            start = format_args!("{start:#x}"),
            len = format_args!("{len:#x}"),
            offset = format_args!("{offset:#x}"),
            pages = keys.len(),
            shared = keys.iter().filter(|k| g.by_key.get(k).is_some_and(|v| v.len() > 1)).count(),
            ahead,
            "card memory by section: a member"
        );
    }
    g.members.push(Mem { start, len, offset, keys, copy: std::sync::Weak::new() });
    g.resource.clone().map(|r| (r, offset))
}

/// (`crate::shadow`'s lookup) The copy of `[start, start + len)` is made: a member gets its number (`Shadow::sec`).
pub(crate) fn joined(copy: &Arc<Shadow>) {
    if card_mode() == 0 {
        return;
    }
    let (s, l) = copy.span();
    // (`1`) Its ahead pages' CPU side from another member showing them (other member, its offset, this one's offset,
    // bytes): the lookup put title memory there, which may hold the title's bytes not yet on the card (a take
    // compares title memory with the CPU side: they would never go up).
    let mut from_others: Vec<(Arc<Shadow>, usize, usize, usize)> = Vec::new();
    let mut alone = 0u64;
    {
        let mut g = group();
        let Some(g) = g.as_mut() else { return };
        let Some(i) = g.members.iter().position(|m| m.start == s as usize && m.len == l as usize && m.copy.strong_count() == 0) else {
            return;
        };
        g.members[i].copy = Arc::downgrade(copy);
        copy.sec().store(i as u32 + 1, Relaxed);
        let len = g.members[i].len;
        for (p, k) in g.members[i].keys.iter().enumerate() {
            if !g.ahead.contains(k) {
                continue;
            }
            copy.sec_ahead()[p / 64].fetch_or(1 << (p % 64), Relaxed);
            if card_mode() != 1 {
                continue;
            }
            let other = g.by_key.get(k).into_iter().flatten().filter(|&&j| j != i).find_map(|&j| {
                let o = &g.members[j];
                let q = o.keys.iter().position(|x| x == k)?;
                o.copy.upgrade().map(|c| (c, q * K64, (K64.min(len - p * K64)).min(o.len - q * K64)))
            });
            match other {
                Some((c, q, n)) => from_others.push((c, q, p * K64, n)),
                None => alone += 1,
            }
        }
    }
    for (c, from, to, n) in &from_others {
        copy.cpu_side_from(*to, c, *from, *n);
    }
    count(C_JOIN_REF, from_others.len() as u64);
    count(C_JOIN_NOREF, alone);
}

/// The member a copy is, if any (index).
fn member_of(copy: &Shadow) -> Option<usize> {
    match copy.sec().load(Relaxed) {
        0 => None,
        i => Some(i as usize - 1),
    }
}

/// (`Shadow::gpu_writes`, first) Shaders of a list may write `[at, at + len)` of member `copy` (cut to it): its pages are
/// ahead. True with `1`: the write stays on the card and the caller does nothing more for it.
pub(crate) fn keep_on_card(copy: &Shadow, at: usize, len: usize) -> bool {
    let Some(i) = member_of(copy) else { return false };
    let m = card_mode();
    if GAVE_UP.load(Relaxed) {
        return false;
    }
    // Most declarations are over pages ahead already: the member's own bits answer without the group's lock.
    {
        let (start, mlen) = copy.span();
        let (a, b) = (at.saturating_sub(start as usize), (at + len).saturating_sub(start as usize).min(mlen as usize));
        if a < b && all_set(copy, a / K64, (b - 1) / K64) {
            count(C_KEPT, (b - a) as u64);
            count(C_DECLARES, 1);
            return m == 1;
        }
    }
    let mut g = group();
    let Some(g) = g.as_mut() else { return false };
    if g.gave_up.is_some() {
        return false;
    }
    let mem = &g.members[i];
    let (a, b) = (at.saturating_sub(mem.start), (at + len).saturating_sub(mem.start).min(mem.len));
    if a >= b {
        return false;
    }
    let keys: Vec<(usize, u64)> = mem.keys[a / K64..=(b - 1) / K64].to_vec();
    for k in keys {
        g.ahead.insert(k);
        bits(g, k, true);
    }
    count(C_KEPT, (b - a) as u64);
    count(C_DECLARES, 1);
    m == 1
}

/// (`Shadow::update`, verify; at a submission's preparing) Member `copy` is brought up to date over `[from, to)` for
/// its lists: its pages that another member's declared shader write of an earlier submission is still in the air over
/// (that member's flights not landed: today this one reads the older bytes, with one card memory it reads the
/// other's), by pair.
pub(crate) fn refreshing(copy: &Shadow, from: usize, to: usize) {
    let Some(i) = member_of(copy) else { return };
    if card_mode() != 2 {
        return;
    }
    let submission = crate::shadow::prepared();
    // Per page of the range shown by other members: (other member's copy, its title address of the page, the page).
    let mut others: Vec<(Arc<Shadow>, usize, (usize, u64))> = Vec::new();
    {
        let mut g = group();
        let Some(g) = g.as_mut() else { return };
        let (start, len) = (g.members[i].start, g.members[i].len);
        let (a, b) = (from.saturating_sub(start), to.saturating_sub(start).min(len));
        if a >= b {
            return;
        }
        let keys: Vec<(usize, u64)> = g.members[i].keys[a / K64..=(b - 1) / K64].to_vec();
        for k in keys {
            g.bound.insert(k, (i, submission));
            for &j in g.by_key.get(&k).into_iter().flatten() {
                if j == i {
                    continue;
                }
                let o = &g.members[j];
                if let Some(q) = o.keys.iter().position(|x| *x == k)
                    && let Some(c) = o.copy.upgrade()
                {
                    others.push((c, o.start + q * K64, k));
                }
            }
        }
    }
    let mut lagging: HashSet<(usize, u64)> = HashSet::new();
    let mut pairs: HashMap<usize, u64> = HashMap::new();
    let frame = crate::frame::current();
    for (c, at, k) in others {
        if c.pending_over(at, at + K64) {
            if lagging.insert(k) {
                let mut pl = PENDING_LAG.lock().unwrap_or_else(|e| e.into_inner());
                let e = pl.get_or_insert_with(Default::default).entry((c.span().0 as usize, at)).or_insert((0, frame));
                e.0 += 1;
            }
            *pairs.entry(c.span().0 as usize).or_default() += 1;
        }
    }
    let pages = lagging.len() as u64;
    if pages != 0 {
        if let Some(g) = group().as_mut() {
            for k in lagging {
                g.lag_now.insert((i, k), submission);
            }
        }
        count(C_LAG, 1);
        count(C_LAG_PAGES, pages);
        let mut lp = LAG_PAIRS.lock().unwrap_or_else(|e| e.into_inner());
        let lp = lp.get_or_insert_with(Default::default);
        for (w, n) in pairs {
            *lp.entry((copy.span().0 as usize, w)).or_default() += n;
        }
    }
}

/// (`Shadow::writing`, verify; at a submission's preparing, after its refreshes) Member `copy`'s shaders of this
/// submission may write `[at, at + len)`: pages another member was brought up to date over for this same submission
/// (if its list comes after this one's, today it reads the older bytes, with one card memory this one's).
pub(crate) fn declared(copy: &Shadow, at: usize, len: usize) {
    let Some(i) = member_of(copy) else { return };
    if card_mode() != 2 {
        return;
    }
    let submission = crate::shadow::prepared();
    let mut g = group();
    let Some(g) = g.as_mut() else { return };
    let (start, mlen) = (g.members[i].start, g.members[i].len);
    let (a, b) = (at.saturating_sub(start), (at + len).saturating_sub(start).min(mlen));
    if a >= b {
        return;
    }
    let keys: Vec<(usize, u64)> = g.members[i].keys[a / K64..=(b - 1) / K64].to_vec();
    let same_pages: Vec<usize> = keys
        .iter()
        .enumerate()
        .filter(|(_, k)| g.bound.get(*k).is_some_and(|&(j, s)| j != i && s == submission))
        .map(|(p, _)| start + (a / K64 + p) * K64)
        .collect();
    let same = same_pages.len() as u64;
    if same != 0 {
        count(C_SAME, 1);
        count(C_SAME_PAGES, same);
        // Confirmed later if this write's piece there is fetched (it changed bytes).
        let frame = crate::frame::current();
        let mut ps = PENDING_SAME.lock().unwrap_or_else(|e| e.into_inner());
        let ps = ps.get_or_insert_with(Default::default);
        for at in same_pages {
            ps.entry((start, at)).or_insert((0, frame)).0 += 1;
        }
    }
    // Lag pages of this member it declares a write over itself in the same submission.
    if !g.lag_now.is_empty() {
        let over = keys.iter().filter(|&&k| g.lag_now.remove(&(i, k)) == Some(submission)).count() as u64;
        count(C_LAG_OVER, over);
    }
}

/// (The relay's fetch planning, verify) The pieces `[lo, hi)` (offsets) of `copy` changed on the card and are fetched:
/// lag pages waiting on them are confirmed different.
pub(crate) fn fetched(copy: &Shadow, lo: usize, hi: usize) {
    if card_mode() != 2 || copy.sec().load(Relaxed) == 0 || hi <= lo {
        return;
    }
    let start = copy.span().0 as usize;
    for (map, k) in [(&PENDING_LAG, C_LAG_CHANGED), (&PENDING_SAME, C_SAME_CHANGED)] {
        let mut pl = map.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pl) = pl.as_mut() else { continue };
        if pl.is_empty() {
            continue;
        }
        for page in (((start + lo) & !(K64 - 1))..start + hi).step_by(K64) {
            if let Some((n, _)) = pl.remove(&(start, page)) {
                count(k, n);
            }
        }
    }
}

/// The ahead pages of member `i` among its offsets `[a, b)`, cleared (with `1`), as runs of offsets in the member.
fn take_ahead(g: &mut Group, i: usize, a: usize, b: usize, clear: bool) -> Vec<(usize, usize)> {
    let mem = &g.members[i];
    let b = b.min(mem.len);
    if a >= b {
        return Vec::new();
    }
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut hit: Vec<(usize, u64)> = Vec::new();
    for p in a / K64..=(b - 1) / K64 {
        let k = mem.keys[p];
        if g.ahead.contains(&k) {
            hit.push(k);
            let (x, y) = (p * K64, ((p + 1) * K64).min(mem.len));
            match runs.last_mut() {
                Some(last) if last.1 == x => last.1 = y,
                _ => runs.push((x, y)),
            }
        }
    }
    if clear {
        for k in hit {
            g.ahead.remove(&k);
            bits(g, k, false);
        }
    }
    runs
}

/// Since a give-up no write is kept on the card (the lock-free path's look).
static GAVE_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Every member's bit of page `k` set or cleared.
fn bits(g: &Group, k: (usize, u64), on: bool) {
    for &j in g.by_key.get(&k).into_iter().flatten() {
        let m = &g.members[j];
        let Some(c) = m.copy.upgrade() else { continue };
        for (p, _) in m.keys.iter().enumerate().filter(|(_, x)| **x == k) {
            let w = &c.sec_ahead()[p / 64];
            if on {
                w.fetch_or(1 << (p % 64), Relaxed);
            } else {
                w.fetch_and(!(1 << (p % 64)), Relaxed);
            }
        }
    }
}

/// Whether every page `[p0, p1]` of member `copy` is ahead.
fn all_set(copy: &Shadow, p0: usize, p1: usize) -> bool {
    let w = copy.sec_ahead();
    let mut p = p0;
    while p <= p1 {
        let word = p / 64;
        let until = ((word + 1) * 64).min(p1 + 1);
        let mask = (u64::MAX >> (64 - (until - p))) << (p % 64);
        if w.get(word).is_none_or(|x| x.load(Relaxed) & mask != mask) {
            return false;
        }
        p = until;
    }
    true
}

/// Lands `runs` (offsets) of member `i` (`copy`): the card's bytes into title memory and its CPU side, then into every
/// other member's CPU side that shows those pages.
fn land(copy: &Shadow, i: usize, runs: &[(usize, usize)]) {
    let began = std::time::Instant::now();
    crate::host::backonmap::land_runs(copy, runs);
    let pages: u64 = runs.iter().map(|&(a, b)| (b - a).div_ceil(K64) as u64).sum();
    count(C_LANDED, pages);
    // Every other member's CPU side.
    let others: Vec<(Arc<Shadow>, usize, usize, usize)> = {
        let g = group();
        let Some(g) = g.as_ref() else { return };
        let mem = &g.members[i];
        let mut out = Vec::new();
        for &(a, b) in runs {
            for p in a / K64..=(b - 1) / K64 {
                let k = mem.keys[p];
                for &j in g.by_key.get(&k).into_iter().flatten() {
                    if j == i {
                        continue;
                    }
                    let o = &g.members[j];
                    let Some(q) = o.keys.iter().position(|x| *x == k) else { continue };
                    let Some(c) = o.copy.upgrade() else { continue };
                    let n = K64.min(mem.len - p * K64).min(o.len - q * K64);
                    out.push((c, p * K64, q * K64, n));
                }
            }
        }
        out
    };
    for (c, from, to, n) in others {
        c.cpu_side_from(to, copy, from, n);
    }
    count(C_LAND_NS, began.elapsed().as_nanos() as u64);
}

/// (The told check's samples) What the card memory by section knows of title address `at`: "" if nothing.
pub(crate) fn describe(at: usize) -> String {
    if card_mode() == 0 {
        return String::new();
    }
    // (The group's lock only for this part: the views' names below take it again.)
    let (s, k) = {
        let g = group();
        let Some(g) = g.as_ref() else { return String::new() };
        let Some((i, m)) = g.members.iter().enumerate().find(|(_, m)| m.start <= at && at < m.start + m.len) else {
            return "; not a member of the chosen sections".to_string();
        };
        let k = m.keys[(at - m.start) / K64];
        let s = format!(
            "; R3: member #{i} {:#x}+{:#x}, its page {} (section {:#x}+{:#x}, shown by {} members), pages landed since the start {}",
            m.start,
            m.len,
            if g.ahead.contains(&k) { "AHEAD (the card holds newer bytes)" } else { "not ahead" },
            k.0,
            k.1,
            g.by_key.get(&k).map_or(0, Vec::len),
            TOTAL[C_LANDED].load(Relaxed)
        );
        (s, k)
    };
    let (our, stored) = {
        let w = WRITERS.lock().unwrap_or_else(|e| e.into_inner());
        w.as_ref().map_or((None, None), |w| (w.0.get(&k).copied(), w.1.get(&k).copied()))
    };
    let frame = crate::frame::current();
    format!(
        "{s}; our last write over the page: {}; the title's last caught store there: {}; the page's views: [{}]",
        our.map_or("none".to_string(), |o| format!("{} at {:#x}, {} frames ago", WRITER_NAMES[o.0 as usize], o.2, frame.saturating_sub(o.1))),
        stored.map_or("none".to_string(), |s| format!("at {:#x} on thread {}, {} frames ago", s.0, s.2, frame.saturating_sub(s.3))),
        views_named(at)
    )
}

/// (`Shadow::take` and `Shadow::copy`, of a member, `1`) A refresh is about to read title memory `[from, to)` (title
/// addresses) into member `copy`'s CPU side and send it up: if pages of it are ahead, the parts between them (taken as
/// before) and the ahead parts (title addresses both), which the caller takes by the dwords title memory changed
/// (`Shadow::take_merged`): the card holds newer bytes there than title memory where shaders wrote, and title memory
/// newer bytes than the card's where the title wrote since (r3-chk8: it does, through some view, with no lock window:
/// sections-8 left these takes out and lost those writes). Landing the pages first instead (sections-7) made a loop: a
/// landing writes title memory, every other member showing the page then takes it, and lands it again (30 pages and
/// 21 ms of fetches a frame).
pub(crate) fn take_split(copy: &Shadow, from: usize, to: usize) -> Option<(Vec<(usize, usize)>, Vec<(usize, usize)>)> {
    if card_mode() != 1 || GAVE_UP.load(Relaxed) || from >= to {
        return None;
    }
    let start = copy.span().0 as usize;
    let (a, b) = (from.saturating_sub(start), to.saturating_sub(start));
    if a >= b {
        return None;
    }
    let bits = copy.sec_ahead();
    let is_ahead = |p: usize| bits.get(p / 64).is_some_and(|w| w.load(Relaxed) >> (p % 64) & 1 != 0);
    let (p0, p1) = (a / K64, (b - 1) / K64);
    if !(p0..=p1).any(is_ahead) {
        return None;
    }
    let (mut gaps, mut ahead): (Vec<(usize, usize)>, Vec<(usize, usize)>) = (Vec::new(), Vec::new());
    let mut pages = 0u64;
    for p in p0..=p1 {
        let (x, y) = ((start + p * K64).max(from), (start + (p + 1) * K64).min(to));
        let runs = if is_ahead(p) {
            pages += 1;
            &mut ahead
        } else {
            &mut gaps
        };
        match runs.last_mut() {
            Some(last) if last.1 == x => last.1 = y,
            _ => runs.push((x, y)),
        }
    }
    count(C_TAKE, 1);
    count(C_TAKE_PAGES, pages);
    Some((gaps, ahead))
}

/// (`Shadow::take_merged`) Of takes over ahead pages: the bytes of the dwords title memory changed that went up, and
/// their runs.
pub(crate) fn merged(bytes: u64, runs: u64) {
    count(C_MERGE_BYTES, bytes);
    count(C_MERGE_RUNS, runs);
}

// ---------------------------------------------------------------------------------------------------------------------
// Who writes title memory of the chosen sections' pages (`1`; the lead's question after r3-chk8): per physical page,
// the last write of ours over it through any view (`crate::pagekinds::ours`: buffer copies at submission, mapping
// changes, shader writes landing, our copies / dstorage, kernel reads, dstorage pages) and the last store of the
// title's that a guard caught (`crate::watch`'s handler: the address, the instruction, the thread). A take over an
// ahead page that finds title memory changed is put down to the later of the two, or to neither ("no writer seen": a
// store through a view nobody guards or watches).

/// Our writers' names, as `crate::pagekinds::Ours` numbers them; then the title's guarded store, and neither.
const WRITER_NAMES: [&str; 8] = [
    "buffer copies at submission (ours)",
    "mapping changes (ours)",
    "shader writes landing (ours)",
    "our copies / dstorage (ours)",
    "kernel reads (ours)",
    "dstorage pages (ours)",
    "a title store a guard caught",
    "NO WRITER SEEN (a store through a view nobody guards or watches?)",
];
/// The chosen sections, once known (read without the group's lock).
static CHOSEN: OnceLock<Vec<usize>> = OnceLock::new();
/// Per physical page: our last write (writer, frame, address) and the title's last caught store (address,
/// instruction, thread, frame).
type Ours = HashMap<(usize, u64), (u8, u64, usize)>;
type Stores = HashMap<(usize, u64), (usize, usize, u32, u64)>;
static WRITERS: Mutex<Option<(Ours, Stores)>> = Mutex::new(None);
/// Bytes merged onto the card by takes over ahead pages, by the writer they are put down to: since the line, since
/// the start.
static BY_WRITER: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
static BY_WRITER_TOTAL: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
static MERGE_SAID: AtomicU64 = AtomicU64::new(0);

/// The physical page `at` shows, if it is one of the chosen sections'.
fn chosen_key(at: usize) -> Option<(usize, u64)> {
    let chosen = CHOSEN.get()?;
    crate::inplace::key_of(at & !(K64 - 1)).filter(|k| chosen.contains(&k.0))
}

/// (`crate::pagekinds::ours`) Our writer `kind` wrote, or is about to write, title memory `[at, at + len)`.
pub(crate) fn ours(kind: u8, at: usize, len: usize) {
    if CHOSEN.get().is_none() || len == 0 || card_mode() != 1 {
        return;
    }
    let frame = crate::frame::current();
    let keys: Vec<((usize, u64), usize)> =
        ((at & !(K64 - 1))..at.saturating_add(len)).step_by(K64).filter_map(|p| chosen_key(p).map(|k| (k, p.max(at)))).collect();
    if keys.is_empty() {
        return;
    }
    let mut w = WRITERS.lock().unwrap_or_else(|e| e.into_inner());
    let w = w.get_or_insert_with(Default::default);
    for (k, p) in keys {
        w.0.insert(k, (kind, frame, p));
    }
}

/// (`crate::watch`'s fault handler, on the faulting thread, not our code) The title stored to `at` (a guarded block)
/// by the instruction at `rip`.
pub(crate) fn store(at: usize, rip: usize) {
    if CHOSEN.get().is_none() || card_mode() != 1 {
        return;
    }
    // (Never waits: the views' record busy, the store goes uncounted.)
    let Some(k) = crate::inplace::key_of_now(at & !(K64 - 1)).filter(|k| CHOSEN.get().is_some_and(|c| c.contains(&k.0))) else {
        return;
    };
    // SAFETY: plain call.
    let thread = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    // (A fault handler: never wait for the lock.)
    if let Ok(mut w) = WRITERS.try_lock() {
        w.get_or_insert_with(Default::default).1.insert(k, (at, rip, thread, crate::frame::current()));
    }
}

/// The views of the page title address `page` shows, each named (for the logs).
fn views_named(page: usize) -> String {
    let members: Vec<(usize, usize)> = group().as_ref().map_or_else(Vec::new, |g| g.members.iter().map(|m| (m.start, m.len)).collect());
    crate::inplace::pages_of(page & !(K64 - 1))
        .into_iter()
        .map(|v| {
            let member = members.iter().position(|&(s, l)| s <= v && v < s + l);
            format!(
                "{v:#x} ({}{})",
                crate::pagekinds::view_kind(v),
                member.map_or(String::new(), |i| format!(", member #{i}"))
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// (`Shadow::take_merged`) A take of member `copy` over its ahead page at title address `page` found `bytes` of title
/// memory changed (in `runs` runs; the first at `first`, title's value `now`, the CPU side's `was`): put down to a
/// writer, counted, and the first ones said with the page's views.
pub(crate) fn merged_page(copy: &Shadow, page: usize, bytes: u64, runs: u64, first: usize, now: u32, was: u32) {
    let Some(k) = chosen_key(page) else { return };
    let frame = crate::frame::current();
    let (our, stored) = {
        let w = WRITERS.lock().unwrap_or_else(|e| e.into_inner());
        w.as_ref().map_or((None, None), |w| (w.0.get(&k).copied(), w.1.get(&k).copied()))
    };
    // The later of the two, if either is from the last 64 frames.
    let recent = |f: u64| frame.saturating_sub(f) <= 64;
    let writer = match (our.filter(|o| recent(o.1)), stored.filter(|s| recent(s.3))) {
        (Some(o), Some(s)) if s.3 > o.1 => 6,
        (Some(o), _) => o.0 as usize,
        (None, Some(_)) => 6,
        (None, None) => 7,
    };
    BY_WRITER[writer].fetch_add(bytes, Relaxed);
    BY_WRITER_TOTAL[writer].fetch_add(bytes, Relaxed);
    let n = MERGE_SAID.fetch_add(1, Relaxed);
    if n < 40 || n.is_multiple_of(500) {
        let base = crate::loadmeter::title_range().0;
        tracing::info!(
            "card memory by section (R3): title memory of an AHEAD page differs from the members' CPU side, merged onto the card \
             ({bytes} bytes in {runs} runs; the first at {first:#x}: title {now:#010x}, CPU side {was:#010x}): member {:#x}+{:#x}, page {page:#x} \
             = section {:#x}+{:#x}; put down to: {}; our last write over the page: {}; the title's last caught store there: {}; \
             the page's views: [{}] (event {n})",
            copy.span().0,
            copy.span().1,
            k.0,
            k.1,
            WRITER_NAMES[writer],
            our.map_or("none".to_string(), |o| format!("{} at {:#x}, {} frames ago", WRITER_NAMES[o.0 as usize], o.2, frame.saturating_sub(o.1))),
            stored.map_or("none".to_string(), |s| format!(
                "at {:#x} by title+{:#x} on thread {}, {} frames ago",
                s.0,
                s.1.wrapping_sub(base),
                s.2,
                frame.saturating_sub(s.3)
            )),
            views_named(page),
        );
    }
}

/// (`Shadow::take`, `Shadow::copy`, `Shadow::take_merged`, of a member, `1`) Member `copy`'s CPU side over title
/// `[from, to)` holds what went up from title memory there: every other member showing those pages gets the same
/// bytes into its CPU side. So the CPU sides of the members showing one physical page are alike, and hold what the
/// card got from title memory: the reference a take over an ahead page compares title memory with (what differs is
/// the title's, not on the card yet). Left to itself a member's CPU side would keep an older title value that another
/// member sent long ago, and a take of it later would send that value over a shader's newer bytes.
pub(crate) fn taken(copy: &Shadow, from: usize, to: usize) {
    if card_mode() != 1 || from >= to {
        return;
    }
    let Some(i) = member_of(copy) else { return };
    let start = copy.span().0 as usize;
    // (other member, its offset, this member's offset, bytes)
    let others: Vec<(Arc<Shadow>, usize, usize, usize)> = {
        let g = group();
        let Some(g) = g.as_ref() else { return };
        let Some(mem) = g.members.get(i) else { return };
        let (a, b) = (from.saturating_sub(start), to.saturating_sub(start).min(mem.len));
        if a >= b {
            return;
        }
        let mut out = Vec::new();
        for p in a / K64..=(b - 1) / K64 {
            let k = mem.keys[p];
            let Some(js) = g.by_key.get(&k).filter(|js| js.len() > 1) else { continue };
            let (x, y) = ((p * K64).max(a), ((p + 1) * K64).min(b));
            for &j in js {
                if j == i {
                    continue;
                }
                let o = &g.members[j];
                let Some(c) = o.copy.upgrade() else { continue };
                for (q, _) in o.keys.iter().enumerate().filter(|(_, z)| **z == k) {
                    let to = q * K64 + (x - p * K64);
                    let n = (y - x).min(o.len.saturating_sub(to));
                    if n > 0 {
                        out.push((c.clone(), to, x, n));
                    }
                }
            }
        }
        out
    };
    let mut bytes = 0u64;
    for (c, to, from, n) in others {
        c.cpu_side_from(to, copy, from, n);
        bytes += n as u64;
    }
    count(C_ALIKE, bytes);
}

/// (`Shadow::take` and `Shadow::copy`, of a member) A refresh is about to read title memory `[from, to)` into member
/// `copy`'s CPU side and send it up: ahead pages there land first (`1`); counted (verify: re-takes).
pub(crate) fn before_take(copy: &Shadow, from: usize, to: usize) {
    let Some(i) = member_of(copy) else { return };
    let m = card_mode();
    let runs = {
        let mut g = group();
        let Some(g) = g.as_mut() else { return };
        // (After giving up too: what is ahead still lands before a take.)
        let start = g.members[i].start;
        take_ahead(g, i, from.saturating_sub(start), to.saturating_sub(start), m == 1)
    };
    if runs.is_empty() {
        return;
    }
    let pages: u64 = runs.iter().map(|&(a, b)| (b - a).div_ceil(K64) as u64).sum();
    count(C_TAKE, 1);
    count(C_TAKE_PAGES, pages);
    if m == 1 {
        if said() {
            tracing::info!(start = format_args!("{:#x}", copy.span().0), from = format_args!("{from:#x}"), to = format_args!("{to:#x}"), pages, "card memory by section: a refresh takes title memory over ahead pages (written by the title too?): landed first");
        }
        land(copy, i, &runs);
    }
}

/// (`crate::lockmeter::locked`, on the title's thread before it has the pointer) The title's inner lock opened a
/// window: ahead pages under any view of it land first (`1`); compared (verify).
pub(crate) fn window_card(ptr: usize, bytes: usize, mode: u8) {
    if card_mode() == 0 {
        return;
    }
    let mut todo: Vec<(Arc<Shadow>, usize, Vec<(usize, usize)>)> = Vec::new();
    {
        let mut g = group();
        let Some(g) = g.as_mut() else { return };
        if g.ahead.is_empty() {
            return;
        }
        for page in ((ptr & !(K64 - 1))..ptr.saturating_add(bytes)).step_by(K64) {
            let Some(k) = crate::inplace::key_of(page) else { continue };
            if !g.ahead.contains(&k) {
                continue;
            }
            let Some(&i) = g.by_key.get(&k).and_then(|v| v.iter().find(|&&j| g.members[j].copy.strong_count() > 0)) else { continue };
            let p = g.members[i].keys.iter().position(|x| *x == k).unwrap_or(0);
            if card_mode() == 1 {
                g.ahead.remove(&k);
                bits(g, k, false);
            }
            let Some(c) = g.members[i].copy.upgrade() else { continue };
            let run = (p * K64, ((p + 1) * K64).min(g.members[i].len));
            match todo.iter_mut().find(|t| t.1 == i) {
                Some(t) => t.2.push(run),
                None => todo.push((c, i, vec![run])),
            }
        }
    }
    if todo.is_empty() {
        return;
    }
    count(C_WIN, 1);
    for (c, i, runs) in todo {
        count(C_WIN_PAGES, runs.len() as u64);
        if said() {
            tracing::info!(window = format_args!("{ptr:#x}+{bytes:#x}"), mode, member = format_args!("{:#x}", c.span().0), pages = runs.len(), "card memory by section: the title's lock opened a window over ahead pages: {}", if card_mode() == 1 { "landed first" } else { "verify: compared" });
        }
        if card_mode() == 1 {
            land(&c, i, &runs);
        } else {
            let (w, d) = crate::host::backonmap::compare_runs(&c, &runs);
            count(C_V_WORDS, w);
            count(C_V_DIFFER, d);
        }
    }
}

/// (`crate::texture`'s refresh, before it asks the write watch) A texture's copy over title memory `[start, start +
/// size)` is to be brought up to date: ahead pages under it land first (`1`: as today's landings reach the texture, its
/// refresh then finds them written); counted (verify).
pub(crate) fn before_texture(start: usize, size: usize) {
    if card_mode() == 0 || size == 0 {
        return;
    }
    // Most textures lie elsewhere (the streaming pool): one look at the first page's section.
    {
        let Some(first) = crate::inplace::key_of(start) else { return };
        let g = group();
        let Some(g) = g.as_ref() else { return };
        if g.ahead.is_empty() || !g.sections.contains(&first.0) {
            return;
        }
    }
    let m = card_mode();
    let mut todo: Vec<(Arc<Shadow>, usize, Vec<(usize, usize)>)> = Vec::new();
    let mut pages = 0u64;
    {
        let mut g = group();
        let Some(g) = g.as_mut() else { return };
        for page in ((start & !(K64 - 1))..start.saturating_add(size)).step_by(K64) {
            let Some(k) = crate::inplace::key_of(page) else { continue };
            if !g.ahead.contains(&k) {
                continue;
            }
            pages += 1;
            if m != 1 {
                continue;
            }
            let Some(&i) = g.by_key.get(&k).and_then(|v| v.iter().find(|&&j| g.members[j].copy.strong_count() > 0)) else { continue };
            let p = g.members[i].keys.iter().position(|x| *x == k).unwrap_or(0);
            g.ahead.remove(&k);
            bits(g, k, false);
            let Some(c) = g.members[i].copy.upgrade() else { continue };
            let run = (p * K64, ((p + 1) * K64).min(g.members[i].len));
            match todo.iter_mut().find(|t| t.1 == i) {
                Some(t) => t.2.push(run),
                None => todo.push((c, i, vec![run])),
            }
        }
    }
    if pages == 0 {
        return;
    }
    count(C_TEX, 1);
    count(C_TEX_PAGES, pages);
    for (c, i, runs) in todo {
        if said() {
            tracing::info!(texture = format_args!("{start:#x}+{size:#x}"), member = format_args!("{:#x}", c.span().0), pages = runs.len(), "card memory by section: a texture's refresh over ahead pages: landed first");
        }
        land(&c, i, &runs);
    }
}

/// (`crate::watch::title_memory_remapping_in`, before the mapping lock) The title is about to change mappings over
/// `ranges` (start, end): members there land their ahead pages first (`1`) and their pages are looked up again when
/// mapped ([`view_mapped`]).
pub(crate) fn remapping(ranges: &[(usize, usize)]) {
    if card_mode() == 0 {
        return;
    }
    let mut todo: Vec<(Arc<Shadow>, usize, Vec<(usize, usize)>)> = Vec::new();
    {
        let mut g = group();
        let Some(g) = g.as_mut() else { return };
        for i in 0..g.members.len() {
            let (s, e) = (g.members[i].start, g.members[i].start + g.members[i].len);
            for &(x, y) in ranges {
                if x < e && s < y {
                    let (a, b) = (x.max(s) - s, y.min(e) - s);
                    count(C_REMAP, (b - a).div_ceil(K64) as u64);
                    let runs = take_ahead(g, i, a, b, card_mode() == 1);
                    if !runs.is_empty()
                        && let Some(c) = g.members[i].copy.upgrade()
                    {
                        todo.push((c, i, runs));
                    }
                }
            }
        }
    }
    for (c, i, runs) in todo {
        if said() {
            tracing::info!(member = format_args!("{:#x}", c.span().0), pages = runs.len(), "card memory by section: a mapping change over a member's ahead pages: {}", if card_mode() == 1 { "landed first" } else { "verify: counted" });
        }
        if card_mode() == 1 {
            land(&c, i, &runs);
        }
    }
}

/// (`crate::inplace::title_memory_view`) `[at, at + len)` shows `section` from `offset` on now: members' pages there
/// follow (`1`: their tiles are mapped onto the new pages' tiles).
pub(crate) fn view_mapped(at: usize, len: usize, section: usize, offset: u64) {
    if card_mode() == 0 {
        return;
    }
    let Some(host) = crate::host::host() else { return };
    let mut g = group();
    let Some(g) = g.as_mut() else { return };
    for i in 0..g.members.len() {
        let (s, e) = (g.members[i].start, g.members[i].start + g.members[i].len);
        if !(at < e && s < at + len) {
            continue;
        }
        let mut changed: Vec<(usize, (usize, u64))> = Vec::new();
        for page in (at.max(s)..(at + len).min(e)).step_by(K64) {
            let p = (page - s) / K64;
            let now = (section, offset + (page - at) as u64);
            if g.members[i].keys.get(p) != Some(&now) {
                changed.push((p, now));
            }
        }
        for (p, now) in changed {
            let was = g.members[i].keys[p];
            if let Some(v) = g.by_key.get_mut(&was) {
                v.retain(|&j| j != i);
            }
            g.by_key.entry(now).or_default().push(i);
            g.members[i].keys[p] = now;
            count(C_REPOINT, 1);
            if card_mode() == 1 {
                let off = g.members[i].offset + (p * K64) as u64;
                if g.map(&host.device, host.queue(), off, &[now]).is_none() {
                    GAVE_UP.store(true, Relaxed);
                    g.gave_up = Some("a tile could not follow a mapping change");
                    tracing::warn!("card memory by section: GAVE UP: a tile could not follow a mapping change");
                }
            }
        }
    }
}

/// Every 5 s, from [`line`].
fn card_line(frames: f64) {
    if card_mode() == 0 {
        return;
    }
    let f = frames.max(1.0);
    let v: [u64; CN] = std::array::from_fn(|i| C[i].swap(0, Relaxed));
    let t = |i: usize| TOTAL[i].load(Relaxed);
    let (members, live, ahead, tiles, heaps, sections, gave_up) = {
        let g = group();
        match g.as_ref() {
            Some(g) => (
                g.members.len(),
                g.members.iter().filter(|m| m.copy.strong_count() > 0).count(),
                g.ahead.len(),
                g.tiles,
                g.heaps.len(),
                g.sections.len(),
                g.gave_up,
            ),
            None => (0, 0, 0, 0, 0, 0, None),
        }
    };
    // How the members' memory is watched: not watched (every refresh copies it whole, and with `1` lands its ahead
    // pages first), guarded by us, or asked of the kernel.
    let (unwatched, guarded) = group().as_ref().map_or((0, 0), |g| {
        let alive: Vec<Arc<Shadow>> = g.members.iter().filter_map(|m| m.copy.upgrade()).collect();
        (alive.iter().filter(|c| c.unwatched()).count(), alive.iter().filter(|c| c.is_guarded()).count())
    });
    if let Some(g) = group().as_mut() {
        let now = crate::shadow::prepared();
        g.lag_now.retain(|_, s| *s + 64 > now);
    }
    for (map, k) in [(&PENDING_LAG, C_LAG_SAME), (&PENDING_SAME, C_SAME_SAME)] {
        let frame = crate::frame::current();
        let mut pl = map.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pl) = pl.as_mut() {
            let mut same = 0;
            pl.retain(|_, (n, at)| {
                let keep = *at + LAG_FRAMES > frame;
                if !keep {
                    same += *n;
                }
                keep
            });
            count(k, same);
        }
    }
    let pairs: Vec<String> = {
        let mut lp = LAG_PAIRS.lock().unwrap_or_else(|e| e.into_inner());
        let mut all: Vec<((usize, usize), u64)> = lp.take().unwrap_or_default().into_iter().collect();
        all.sort_by_key(|x| std::cmp::Reverse(x.1));
        all.iter().take(6).map(|((b, a), n)| format!("{b:#x} read while {a:#x} wrote: {n} pages")).collect()
    };
    let mib = |x: u64| x as f64 / f / (1 << 20) as f64;
    // Bytes merged by takes over ahead pages, by the writer they are put down to: a frame, and since the start.
    let by_writer: String = (0..WRITER_NAMES.len())
        .filter_map(|i| {
            let (now, all) = (BY_WRITER[i].swap(0, Relaxed), BY_WRITER_TOTAL[i].load(Relaxed));
            (all != 0).then(|| format!("{} {:.2} KiB a frame, {} KiB since the start", WRITER_NAMES[i], now as f64 / f / 1024.0, all >> 10))
        })
        .collect::<Vec<_>>()
        .join("; ");
    tracing::info!(
        "card memory by section (VICTORY_SECTION_CARD={}, engineer R3), per frame: members {members} ({live} alive, not write-watched {unwatched}, guarded {guarded}, {} MiB, sections {sections}, \
         new {:.2}, partly over the chosen sections {:.2}, with a texture's copy over their pages {:.2}, refused for sharing pages with a refused copy {:.2}, MEMBERS' PAGES A REFUSED COPY SHOWS {} since the start, made over ahead pages {} \
         (their CPU side there from another member's: {} pages since the start, from title memory for want of one: {})); card tiles {tiles} ({} MiB in {heaps} heaps; \
         mapped in {:.3} ms); shader writes declared into members {:.2} MiB in {:.1} declarations ({}); ahead pages now {ahead} ({} MiB); \
         the title's lock windows over ahead pages {:.2} ({:.2} pages{}); texture refreshes over ahead pages {:.2} ({:.2} pages{}); refresh takes over ahead pages {:.2} ({:.2} pages; {}: \
         DWORDS SENT BY TAKES {:.2} KiB in {:.1} runs; since the start {} KiB; put down to [{}]; other members' CPU sides kept alike {:.1} KiB); pages landed {:.2} \
         ({:.3} ms); mapping changes under members {:.2} pages, tiles following {:.2}; VERIFY: refreshes of a member while another member's write over \
         the same physical page is in the air {:.2} ({:.2} pages, of them written by that member itself in the same submission {:.2}; BYTES CHANGED by the write in the air (its piece fetched) {:.2} pages, changed nothing there {:.2}) [{}], writes and refreshes of two members over one page in one submission {:.2} \
         ({:.2} pages; the write CHANGED BYTES there {:.2} pages, changed nothing {:.2}), window words compared {} DIFFERENT {}; since the start: lag pages {}, same-submission pages {}, takes over ahead pages {}, \
         windows over ahead pages {}, remapped pages {}; {}",
        card_mode(),
        t(C_MEMBER_BYTES) >> 20,
        v[C_MEMBERS] as f64 / f,
        v[C_PARTLY] as f64 / f,
        v[C_TEXTURE] as f64 / f,
        v[C_EXCLUDED] as f64 / f,
        t(C_CONTESTED),
        t(C_JOIN_AHEAD),
        t(C_JOIN_REF),
        t(C_JOIN_NOREF),
        (u64::from(tiles) * K64 as u64) >> 20,
        v[C_MAP_NS] as f64 / f / 1e6,
        mib(v[C_KEPT]),
        v[C_DECLARES] as f64 / f,
        if card_mode() == 1 { "kept on the card" } else { "verify: copied back as before" },
        (ahead * K64) >> 20,
        v[C_WIN] as f64 / f,
        v[C_WIN_PAGES] as f64 / f,
        if card_mode() == 1 { ", landed first" } else { "" },
        v[C_TEX] as f64 / f,
        v[C_TEX_PAGES] as f64 / f,
        if card_mode() == 1 { ", landed first" } else { ": 1 lands them" },
        v[C_TAKE] as f64 / f,
        v[C_TAKE_PAGES] as f64 / f,
        if card_mode() == 1 { "the dwords title memory changed go up, the card keeps the rest" } else { "verify: re-takes of today's landings" },
        v[C_MERGE_BYTES] as f64 / f / 1024.0,
        v[C_MERGE_RUNS] as f64 / f,
        t(C_MERGE_BYTES) >> 10,
        by_writer,
        v[C_ALIKE] as f64 / f / 1024.0,
        v[C_LANDED] as f64 / f,
        v[C_LAND_NS] as f64 / f / 1e6,
        v[C_REMAP] as f64 / f,
        v[C_REPOINT] as f64 / f,
        v[C_LAG] as f64 / f,
        v[C_LAG_PAGES] as f64 / f,
        v[C_LAG_OVER] as f64 / f,
        v[C_LAG_CHANGED] as f64 / f,
        v[C_LAG_SAME] as f64 / f,
        pairs.join("; "),
        v[C_SAME] as f64 / f,
        v[C_SAME_PAGES] as f64 / f,
        v[C_SAME_CHANGED] as f64 / f,
        v[C_SAME_SAME] as f64 / f,
        v[C_V_WORDS],
        v[C_V_DIFFER],
        t(C_LAG_PAGES),
        t(C_SAME_PAGES),
        t(C_TAKE_PAGES),
        t(C_WIN_PAGES),
        t(C_REMAP),
        gave_up.map_or("going".to_string(), |w| format!("GAVE UP: {w}")),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (Engineer R4) The group is named by an address in a copy, a copy's exact size, or the reserved section of a size
    /// in MiB: then the first card copy wholly over that section names it, and nothing else does.
    #[test]
    fn the_group_is_named_by_address_size_or_reserved_section() {
        let parsed = parse_chosen("size+0x1800000, section+297,0xaa5e70000,section+x");
        assert_eq!(parsed, [Chosen::Size(0x1800000), Chosen::Section(297), Chosen::At(0xaa5e70000)]);
        // S prison's sections: the transient GPU memory (297 MiB and a little, reserved), the streaming pool,
        // two committed ones.
        let made: [(usize, u64, bool); 4] =
            [(0xe7c, 297 << 20 | 0x30000, false), (0x1244, 3977 << 20, false), (0xe54, 220 << 20, true), (0x11b4, 185 << 20, true)];
        let keys = |s: usize, n: u64| (0..n).map(|p| (s, p << 16)).collect::<Vec<_>>();
        let by_section = parse_chosen("section+297");
        assert!(names_group(&by_section, 0xa826b0000, 1 << 16, &keys(0xe7c, 1), &made), "any copy wholly over it");
        assert!(!names_group(&by_section, 0x10340900000, 0x1800000, &keys(0x1244, 384), &made), "a chooser size elsewhere");
        let mut mixed = keys(0xe7c, 2);
        mixed.push((0x1244, 0));
        assert!(!names_group(&by_section, 0xa76460000, 3 << 16, &mixed, &made), "partly over it");
        assert!(!names_group(&parse_chosen("section+220"), 0, 1 << 16, &keys(0xe54, 1), &made), "a committed section");
        assert!(!names_group(&parse_chosen("section+710"), 0, 1 << 16, &keys(0xe7c, 1), &made), "an unknown size: off");
        // The size and address forms as before: any section.
        let by_size = parse_chosen("size+0x1800000,size+0x3200000");
        assert!(names_group(&by_size, 0x10340900000, 0x1800000, &keys(0x1244, 384), &made));
        assert!(!names_group(&by_size, 0xa826b0000, 1 << 16, &keys(0xe7c, 1), &made));
        assert!(names_group(&parse_chosen("0xaa5e70000"), 0xaa5e70000, 0x1800000, &keys(0xe7c, 384), &made));
    }

    /// Two members at their own offsets of the members' buffer, sharing two physical pages in another order: what is
    /// written through one is read through the other, and three pages take three tiles.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter with reserved buffers"]
    fn hardware_members_share_one_tile_per_page() {
        let host = crate::inplace::hardware_host();
        let mut rig = crate::inplace::Rig::new(&host.device).unwrap();
        let mut g = Group { resource: reserved(&host.device), ..Default::default() };
        let k = |p: u64| (7usize, p * K64 as u64);
        let a = [k(0), k(1), k(2)];
        let b = [k(2), k(0)];
        let queue = rig.queue.clone();
        g.map(&host.device, &queue, 0, &a).unwrap();
        g.map(&host.device, &queue, 3 * K64 as u64, &b).unwrap();
        assert_eq!(g.tiles, 3);
        let r = g.resource.clone().unwrap();
        rig.store(&r, 0, &vec![0x11; K64]).unwrap();
        rig.store(&r, K64 as u64, &vec![0x33; K64]).unwrap();
        rig.store(&r, 2 * K64 as u64, &vec![0x22; K64]).unwrap();
        assert_eq!(rig.fetch(&r, 3 * K64 as u64 + 8, 4).unwrap(), [0x22; 4]);
        assert_eq!(rig.fetch(&r, 4 * K64 as u64 + 8, 4).unwrap(), [0x11; 4]);
        rig.store(&r, 4 * K64 as u64 + 16, &[0x5a; 4]).unwrap();
        assert_eq!(rig.fetch(&r, 16, 4).unwrap(), [0x5a; 4]);
        assert_eq!(rig.fetch(&r, K64 as u64 + 16, 4).unwrap(), [0x33; 4]);
        // A tile that follows a mapping change: B's first page now shows page 1.
        g.map(&host.device, &queue, 3 * K64 as u64, &[k(1)]).unwrap();
        assert_eq!(rig.fetch(&r, 3 * K64 as u64 + 8, 4).unwrap(), [0x33; 4]);
        eprintln!("members share one tile per physical page; a tile follows a mapping change");
    }
}
