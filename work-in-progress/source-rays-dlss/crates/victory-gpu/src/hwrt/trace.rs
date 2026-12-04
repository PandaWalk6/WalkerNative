//! (RT3, hardware ray tracing step 1c; `fault-sites\ray-tracing-work.md` H7) `VICTORY_HW_RT_TRACE=<program
//! hashes, comma-separated>|shadows` (default off): trace programs whose walks the translator lifted onto inline
//! ray queries (`victory_shader`'s `lower::rayquery`, a translation switch of the same name: such a program holds
//! both paths) trace on the card's ray-tracing units against our top levels (`structures::tlas`) when, at its
//! dispatch, the switch names it (`shadows`: every lifted program, all of them shadow traces in step 1c), the A/B
//! phase (`VICTORY_AB=<s>,VICTORY_HW_RT_TRACE`) has it on, and every top level it names has a host structure that
//! is ready; otherwise it walks the title's structures as before. Independent of `VICTORY_HW_RT` (which builds our
//! structures; without it every dispatch walks, "no structures").

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// What the switch names: every lifted program, or those whose hash starts with one of these.
enum Wanted {
    Off,
    All,
    Hashes(Vec<String>),
}

fn wanted() -> &'static Wanted {
    static W: OnceLock<Wanted> = OnceLock::new();
    W.get_or_init(|| match std::env::var("VICTORY_HW_RT_TRACE") {
        Ok(v) if v.trim().is_empty() || v.trim() == "0" => Wanted::Off,
        Ok(v) if v.trim().eq_ignore_ascii_case("shadows") => Wanted::All,
        Ok(v) => Wanted::Hashes(
            v.split([',', ' ']).map(|h| h.trim().to_ascii_lowercase()).filter(|h| !h.is_empty()).collect(),
        ),
        Err(_) => Wanted::Off,
    })
}

/// The switch is set.
pub(crate) fn on() -> bool {
    !matches!(wanted(), Wanted::Off)
}

const C_BINDS: usize = 0; // binds of a lifted program
const C_HARDWARE: usize = 1; // ... on hardware rays
const C_NOT_NAMED: usize = 2; // the switch does not name it
const C_AB_OFF: usize = 3; // an A/B phase with the switch off
const C_NO_STRUCTURES: usize = 4; // VICTORY_HW_RT off
const C_NO_VIEW: usize = 5; // the table has no buffer view where the program takes a top level
const C_MISSING: usize = 6; // no host top level at that address
const C_NOT_READY: usize = 7; // a host top level younger than its region's first build + READY frames
const C_PARTIAL: usize = 8; // (RT4, round 2) some top levels on hardware, not all (their walks walk the title's)
const C_N: usize = 9;
static COUNTS: [AtomicU64; C_N] = [const { AtomicU64::new(0) }; C_N];
static SEEN: OnceLock<Mutex<(HashSet<String>, Vec<u64>)>> = OnceLock::new();

fn seen() -> std::sync::MutexGuard<'static, (HashSet<String>, Vec<u64>)> {
    SEEN.get_or_init(|| Mutex::new((HashSet::new(), Vec::new()))).lock().unwrap_or_else(|e| e.into_inner())
}

/// (RT4, round 2) What the last bind of a lifted program on this thread gave each of its top levels: on hardware, the
/// host top level's age in frames, the instances it left out with mask bit 7 and bit 6 (the compare mode's buckets).
#[derive(Clone, Default)]
pub(crate) struct BindInfo {
    pub(crate) hardware: u8,
    pub(crate) age: [u32; 4],
    pub(crate) excluded: [[u32; 2]; 4],
    /// (round 2b) Each top level's instances as built (the compare mode's samples name an instance by its index).
    pub(crate) tops: [Option<std::sync::Arc<super::structures::TopSnapshot>>; 4],
}

thread_local! {
    static LAST: std::cell::RefCell<BindInfo> = std::cell::RefCell::new(BindInfo::default());
}

/// The last bind's [`BindInfo`] on this thread (its dispatch follows on the same thread).
pub(crate) fn last_bind() -> BindInfo {
    LAST.with_borrow(|b| b.clone())
}

/// A bind of a lifted program (`hash`, as logged), whose top level `k` is the title's structure at guest address
/// `tops[k]` (0: no view there): the host top levels to bind at `SLOT_TLAS - k`, and per top level whether the
/// program's walks on it trace on hardware (bit `k`; RT4 round 2: each top level on its own: a walk takes the
/// hardware path only when its own top level is ready, the program's other walks keep theirs).
pub(crate) fn decide(hash: &str, tops: &[u64]) -> ([u64; 4], u8) {
    let mut vas = [0u64; 4];
    let mut info = BindInfo::default();
    COUNTS[C_BINDS].fetch_add(1, Relaxed);
    {
        let mut s = seen();
        if !s.0.contains(hash) {
            s.0.insert(hash.to_owned());
        }
    }
    let named = match wanted() {
        Wanted::Off => false,
        Wanted::All => true,
        Wanted::Hashes(h) => h.iter().any(|w| hash.starts_with(w.as_str())),
    };
    let why = if !named {
        Some(C_NOT_NAMED)
    } else if crate::ab::pick("VICTORY_HW_RT_TRACE") == Some(false) {
        Some(C_AB_OFF)
    } else if !super::on() {
        Some(C_NO_STRUCTURES)
    } else {
        None
    };
    let mut hardware = 0u8;
    let mut first_why = why;
    if why.is_none() {
        for (k, &guest) in tops.iter().enumerate().take(4) {
            if guest == 0 {
                first_why.get_or_insert(C_NO_VIEW);
                continue;
            }
            match super::structures::tlas(guest) {
                Ok((va, age, excluded, snapshot)) => {
                    vas[k] = va;
                    hardware |= 1 << k;
                    info.age[k] = age.min(u64::from(u32::MAX)) as u32;
                    info.excluded[k] = excluded;
                    if super::verify::on() {
                        info.tops[k] = snapshot;
                    }
                }
                Err(found) => {
                    first_why.get_or_insert(if found { C_NOT_READY } else { C_MISSING });
                    if !found {
                        let mut s = seen();
                        if s.1.len() < 6 && !s.1.contains(&guest) {
                            s.1.push(guest);
                        }
                    }
                }
            }
        }
    }
    info.hardware = hardware;
    LAST.with_borrow_mut(|b| *b = info);
    let all = ((1u16 << tops.len().min(4)) - 1) as u8;
    if hardware == all && first_why.is_none() {
        COUNTS[C_HARDWARE].fetch_add(1, Relaxed);
    } else {
        if hardware != 0 {
            COUNTS[C_PARTIAL].fetch_add(1, Relaxed);
        }
        if let Some(c) = first_why {
            COUNTS[c].fetch_add(1, Relaxed);
        }
    }
    (vas, hardware)
}

/// (`hwrt::report`, every ten seconds) The line.
pub(crate) fn report(frames: f64) {
    if !on() {
        return;
    }
    // (RT4) The compare mode's line.
    super::verify::line(frames);
    let c: Vec<u64> = COUNTS.iter().map(|x| x.swap(0, Relaxed)).collect();
    let per = |k: usize| c[k] as f64 / frames;
    let (lifted, refused, last) = victory_shader::emit::lift_report();
    let (programs, missing) = {
        let s = seen();
        let mut p: Vec<&String> = s.0.iter().collect();
        p.sort();
        (p.iter().map(|h| h.as_str()).collect::<Vec<_>>().join(" "), s.1.iter().map(|a| format!("{a:#x}")).collect::<Vec<_>>().join(" "))
    };
    tracing::info!(
        "hardware ray traces per frame (VICTORY_HW_RT_TRACE, step 1c): binds of lifted programs {:.2}: on hardware rays \
         {:.2}, on the title's walk {:.2} (not named {:.2}, A/B off {:.2}, no structures {:.2}, no view {:.2}, top level \
         missing {:.2}, not ready {:.2}; binds with only some top levels on hardware {:.2}); programs lifted by the translator {lifted}, refused {refused}{}; lifted programs \
         bound [{programs}]; top levels missing [{missing}]",
        per(C_BINDS),
        per(C_HARDWARE),
        per(C_BINDS) - per(C_HARDWARE),
        per(C_NOT_NAMED),
        per(C_AB_OFF),
        per(C_NO_STRUCTURES),
        per(C_NO_VIEW),
        per(C_MISSING),
        per(C_NOT_READY),
        per(C_PARTIAL),
        last.map_or(String::new(), |(name, why)| format!(" (last: {name}: {why})")),
    );
}
