//! (Engineer T, `fault-sites\textures-told.md` 7c) `VICTORY_WC_TEXTURE_RACE=1` (diagnostics builds, default off):
//! two passive logs for the black marks of the in-place builds, on the textures in the in-place wc arena
//! (`texture::Staging::refresh_in_place`). Counters and log lines only: no hook, nothing the frame waits on.
//!
//! - **(A) uploads over card texels.** Every time an arena texture's bytes are read and detiled for an upload (its
//!   first read, a tell, the safety net), whether the texture's host copy may hold texels the card wrote that the
//!   arena's bytes never got: the resource was a copy or resolve destination (`texture::host_wrote`), its host copy is
//!   a render target, depth target or UAV (`texture::title_written` false), or the newest tell over its 64 KiB blocks
//!   came from the card's declared writes (`wcinplace::told` who 2). Named with the newest tell over its blocks
//!   (source, exact range, frame, and whether that range lies inside this texture or only in the same 64 KiB block).
//! - **(B) a tell counted before its bytes were visible.** Every read on a tell (not a first read, not the net) is
//!   hashed again one frame later (at most 64 waiting, 8 MiB a frame); a difference with no tell over the texture
//!   since that read means our read saw bytes that were not yet the title's final ones and nothing would read again.
//!
//! Line every meter period: `texture race (VICTORY_WC_TEXTURE_RACE=1, engineer T) ...`.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

const K64: usize = 64 << 10;

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("VICTORY_WC_TEXTURE_RACE").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::warn!(
                "VICTORY_WC_TEXTURE_RACE=1 (engineer T): arena texture uploads over card texels (A) and reads on a tell whose bytes changed a frame later with no newer tell (B) are counted and named"
            );
        }
        on
    })
}

/// The newest tell over each 64 KiB block of the arena: (generation, at, len, who, frame).
static LAST: Mutex<Option<std::collections::HashMap<usize, (u64, usize, usize, usize, u64)>>> = Mutex::new(None);

/// (`wcinplace::told`) A tell of `who` over `[at, at + len)` with generation `generation`.
pub(crate) fn told(at: usize, len: usize, who: usize, generation: u64) {
    if !on() || len == 0 {
        return;
    }
    let frame = crate::frame::current();
    let mut m = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let m = m.get_or_insert_with(Default::default);
    if m.len() > 1 << 16 {
        m.clear();
    }
    for block in at / K64..=(at + len - 1) / K64 {
        m.insert(block, (generation, at, len, who, frame));
    }
}

/// The newest tell over `[at, at + len)`'s blocks.
fn newest(at: usize, len: usize) -> Option<(u64, usize, usize, usize, u64)> {
    let m = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let m = m.as_ref()?;
    (at / K64..=(at + len.max(1) - 1) / K64).filter_map(|b| m.get(&b).copied()).max_by_key(|t| t.0)
}

const WHO: [&str; 3] = ["the title's hooked writers", "kernel or our writes", "the card's writes landed"];

/// Since the line: (A) uploads looked at, of them over possible card texels, of them caused by a card tell, by a tell
/// only in the same block (not inside the texture), first reads; (B) second looks taken, of them changed with no newer
/// tell, dropped (full or over budget).
static N: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];
static NAMED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn name(text: String) {
    let mut n = NAMED.lock().unwrap_or_else(|e| e.into_inner());
    if n.len() < 12 {
        n.push(text);
    }
}

/// (A) An arena texture at `at` (`len` bytes, `shape`) of `resource` is read for an upload: `first` its first read,
/// `net` the safety net's, else on a tell.
pub(crate) fn upload(at: usize, len: usize, resource: usize, first: bool, net: bool, shape: &str) {
    if !on() {
        return;
    }
    N[0].fetch_add(1, Relaxed);
    let copied = resource != 0 && crate::texture::host_wrote(resource);
    let target = resource != 0
        && crate::resource::host_copy(resource as crate::object::This).is_some_and(|t| !crate::texture::title_written(&t.texture));
    let tell = newest(at, len);
    let card_tell = tell.is_some_and(|t| t.3 == 2);
    if !(copied || target || card_tell) {
        return;
    }
    N[1].fetch_add(1, Relaxed);
    if card_tell {
        N[2].fetch_add(1, Relaxed);
    }
    let inside = tell.is_some_and(|t| t.1 < at + len && t.1 + t.2 > at);
    if tell.is_some() && !inside {
        N[3].fetch_add(1, Relaxed);
    }
    if first {
        N[4].fetch_add(1, Relaxed);
    }
    name(format!(
        "(A) {at:#x}+{len:#x} {shape} resource {resource:#x}: {}{}{}; read as {}; newest tell over its blocks: {}",
        if copied { "copy/resolve destination " } else { "" },
        if target { "render/depth target or UAV " } else { "" },
        if card_tell { "card tell " } else { "" },
        if first { "its first read" } else if net { "the safety net" } else { "a tell" },
        tell.map_or_else(
            || "none".into(),
            |t| format!("{} {:#x}+{:#x} frame {} ({})", WHO[t.3.min(2)], t.1, t.2, t.4, if inside { "inside the texture" } else { "only in the same 64 KiB block" })
        )
    ));
}

/// (B) Reads on a tell waiting for their second look: (at, len, digest of the read, generation of the read, frame).
static SECOND: Mutex<Vec<(usize, usize, crate::texture::Digest, u64, u64)>> = Mutex::new(Vec::new());

/// (B) An arena texture was read on a tell (`digest` of what was read, at tells' generation `generation`).
pub(crate) fn told_read(at: usize, len: usize, digest: crate::texture::Digest, generation: u64) {
    if !on() {
        return;
    }
    let mut s = SECOND.lock().unwrap_or_else(|e| e.into_inner());
    if s.len() >= 64 {
        N[8].fetch_add(1, Relaxed);
        return;
    }
    s.push((at, len, digest, generation, crate::frame::current()));
}

/// (B) Before a refresh in the arena: second looks a frame old are taken (8 MiB a frame at most).
pub(crate) fn tick() {
    if !on() {
        return;
    }
    static FRAME: AtomicU64 = AtomicU64::new(0);
    let frame = crate::frame::current();
    if FRAME.load(Relaxed) == frame || FRAME.swap(frame, Relaxed) == frame {
        return;
    }
    let due: Vec<_> = {
        let mut s = SECOND.lock().unwrap_or_else(|e| e.into_inner());
        let (due, keep): (Vec<_>, Vec<_>) = s.drain(..).partition(|e| e.4 < frame);
        *s = keep;
        due
    };
    let mut spent = 0usize;
    for (at, len, was, generation, read_frame) in due {
        if spent + len > 8 << 20 {
            N[8].fetch_add(1, Relaxed);
            continue;
        }
        spent += len;
        N[5].fetch_add(1, Relaxed);
        let mut buf = vec![0u8; len];
        crate::wcinplace::stream_read(&mut buf, at as *const u8);
        if crate::texture::digest(&buf) == was {
            continue;
        }
        let told = crate::wcinplace::told_since(at, len).unwrap_or(u64::MAX);
        if told > generation {
            continue;
        }
        N[6].fetch_add(1, Relaxed);
        name(format!(
            "(B) {at:#x}+{len:#x} read on a tell at frame {read_frame} (generation {generation}) changed by frame {frame} with no newer tell"
        ));
    }
}

/// Every meter period.
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    let v: [u64; 9] = std::array::from_fn(|i| N[i].swap(0, Relaxed));
    let f = |i: usize| v[i] as f64 / frames.max(1.0);
    let named = std::mem::take(&mut *NAMED.lock().unwrap_or_else(|e| e.into_inner()));
    tracing::info!(
        "texture race (VICTORY_WC_TEXTURE_RACE=1, engineer T), per frame: (A) arena uploads {:.2}, OVER POSSIBLE CARD TEXELS {:.3} (a card tell {:.3}, a tell only in the same block {:.3}, first reads {:.3}); (B) second looks {:.2}, CHANGED WITH NO NEWER TELL {} (dropped {}); [{}]",
        f(0),
        f(1),
        f(2),
        f(3),
        f(4),
        f(5),
        v[6],
        v[8],
        named.join("; ")
    );
}
