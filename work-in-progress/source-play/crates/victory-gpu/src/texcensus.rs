//! (Engineer R2, `fault-sites\refresh-work.md` "R2", item 3) `VICTORY_TEX_CENSUS=1` (diagnostics builds): the texture
//! refreshes that read title memory (`HostTexture::refresh_timed`), by where the texture lies (the wc arena, view
//! memory, other) and by the way it is read (write-watched memory: read whole when the watch says written; view memory:
//! hashed), with what the read found: the same bytes as the last read (the watch or the guard said written, nothing
//! changed), changed after a landing of ours in the last frames (what shaders wrote, coming back), or changed with no
//! landing of ours (the title's CPU, the kernel, a stream). The first textures of the last kind are named with their
//! sizes: the writers to find. Line every 5 s: `texture census (VICTORY_TEX_CENSUS=1 ...)`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_TEX_CENSUS").is_ok_and(|v| v.trim() == "1"))
}

const CLASSES: usize = 3;
const CLASS_NAMES: [&str; CLASSES] = ["wc arena", "view memory", "other"];
const PATHS: usize = 3;
const PATH_NAMES: [&str; PATHS] = ["watched, read whole", "hashed, the guard saw a write", "hashed, the guard saw none (its turn, young or hot)"];
const OUTCOMES: usize = 3;
const OUTCOME_NAMES: [&str; OUTCOMES] = ["the same", "changed after a landing of ours", "changed, no landing of ours"];

/// [class][path][outcome]: reads and bytes.
static N: [[[[AtomicU64; 2]; OUTCOMES]; PATHS]; CLASSES] = [const { [const { [const { [const { AtomicU64::new(0) }; 2] }; OUTCOMES] }; PATHS] }; CLASSES];

/// The last read's hash of each texture read whole (the watched way keeps none).
static HASHES: OnceLock<Mutex<HashMap<usize, u64>>> = OnceLock::new();
/// Textures changed with no landing of ours since the last line: address -> (bytes, times).
static WRITTEN: OnceLock<Mutex<HashMap<usize, (usize, u64)>>> = OnceLock::new();

fn class(at: usize, len: usize) -> usize {
    let (a, b) = crate::wcread::span();
    if a < b && a <= at && at < b {
        0
    } else if crate::inplace::cover(at, len) != crate::inplace::Cover::None {
        1
    } else {
        2
    }
}

fn hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for c in bytes.chunks(8) {
        let mut w = [0u8; 8];
        w[..c.len()].copy_from_slice(c);
        h = (h ^ u64::from_le_bytes(w)).wrapping_mul(0x0100_0000_01b3).rotate_left(29);
    }
    h
}

/// A texture at `at` (`len` bytes) was read whole from write-watched memory (`bytes`, as read).
pub(crate) fn read_whole(at: usize, bytes: &[u8]) {
    let h = hash(bytes);
    let was = HASHES.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner()).insert(at, h);
    note(at, bytes.len(), 0, was != Some(h));
}

/// A texture at `at` (`len` bytes) was hashed in view memory; `changed`: the hash was another; `blind`: the guard saw
/// no write since its last look (hashed for its turn, or young, or hot).
pub(crate) fn hashed(at: usize, len: usize, changed: bool, blind: bool) {
    note(at, len, if blind { 2 } else { 1 }, changed);
}

fn note(at: usize, len: usize, path: usize, changed: bool) {
    let c = class(at, len);
    let outcome = if !changed {
        0
    } else if crate::watch::landed_lately(at, len, 3) {
        1
    } else {
        2
    };
    N[c][path][outcome][0].fetch_add(1, Relaxed);
    N[c][path][outcome][1].fetch_add(len as u64, Relaxed);
    if outcome == 2 {
        let mut w = WRITTEN.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        let e = w.entry(at).or_insert((len, 0));
        e.1 += 1;
    }
}

/// Every 5 s.
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    let mut parts = Vec::new();
    for c in 0..CLASSES {
        for p in 0..PATHS {
            let v: Vec<(u64, u64)> = (0..OUTCOMES).map(|o| (N[c][p][o][0].swap(0, Relaxed), N[c][p][o][1].swap(0, Relaxed))).collect();
            if v.iter().all(|x| x.0 == 0) {
                continue;
            }
            let each: Vec<String> = (0..OUTCOMES)
                .map(|o| format!("{} {:.2} ({:.2} MiB)", OUTCOME_NAMES[o], v[o].0 as f64 / frames, v[o].1 as f64 / frames / (1 << 20) as f64))
                .collect();
            parts.push(format!("[{} / {}] {}", CLASS_NAMES[c], PATH_NAMES[p], each.join(", ")));
        }
    }
    let mut top: Vec<(usize, (usize, u64))> =
        std::mem::take(&mut *WRITTEN.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())).into_iter().collect();
    top.sort_by_key(|t| std::cmp::Reverse(t.1.1 * t.1.0 as u64));
    let named: Vec<String> = top.iter().take(12).map(|(at, (len, n))| format!("{at:#x}+{len:#x} x{n}")).collect();
    tracing::info!(
        "texture census (VICTORY_TEX_CENSUS=1, engineer R2), per frame: {}; changed with no landing of ours, the most read: {}",
        if parts.is_empty() { "none".into() } else { parts.join("; ") },
        if named.is_empty() { "none".into() } else { named.join(", ") }
    );
}
