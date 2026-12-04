//! (Fox port round 1) `VICTORY_ALLOC=mimalloc`: Rust's global allocator in
//! every crate of the process is mimalloc (MIT) instead of the process heap.
//!
//! The choice is read once, at the process's first allocation, before any
//! block is handed out, and never changes: a block goes back to the
//! allocator that made it (realloc too). Unset (or any other value): the
//! system's allocator, the process heap, exactly as before.
//!
//! Only Rust's global allocator changes. Memory Windows or COM hand us
//! (`LocalFree` of `GetThreadDescription`'s text and the like) is still
//! released the way the system says; nothing in the tree gives a Rust block
//! to `HeapFree`/`HeapSize` of the process heap.
//!
//! Release builds: [`Picked`] below is the global allocator. Diagnostics
//! builds keep round 19's counting allocator (`copystat.rs`, `Counting`),
//! whose base allocator learned `mimalloc` too, so its meters keep working.
//! Idea from foxhound v0.8 (`victory-gpu/src/heap.rs`, `VICTORY_ALLOCATOR`;
//! GPL-3.0-or-later), written anew here for our `VICTORY_ALLOC` modes.

/// Reads `VICTORY_ALLOC` without allocating: its value's first 32 bytes
/// (ASCII), and their number. (Diagnostics builds read it in `copystat.rs`.)
#[cfg(all(windows, not(feature = "diagnostics")))]
pub(crate) fn read_choice() -> ([u8; 32], usize) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetEnvironmentVariableW(name: *const u16, buffer: *mut u16, size: u32) -> u32;
    }
    let name = *b"VICTORY_ALLOC\0";
    let key: [u16; 14] = std::array::from_fn(|i| u16::from(name[i]));
    let mut value = [0u16; 32];
    // SAFETY: a nul-terminated name and a buffer of the length given; nothing is allocated.
    let n = unsafe { GetEnvironmentVariableW(key.as_ptr(), value.as_mut_ptr(), value.len() as u32) } as usize;
    // (A value too long for the buffer gives its length, not its text: then nothing matches.)
    let n = if n >= value.len() { 0 } else { n };
    (std::array::from_fn(|i| if i < n { value[i] as u8 } else { 0 }), n)
}

/// Whether the text of `VICTORY_ALLOC` names mimalloc (`mimalloc`, or with
/// the diagnostics build's thread cache, `mimalloc+cache`/`cache+mimalloc`).
pub(crate) fn names_mimalloc(text: &[u8]) -> bool {
    matches!(text, b"mimalloc" | b"mimalloc+cache" | b"cache+mimalloc")
}

#[cfg(all(windows, not(feature = "diagnostics")))]
mod release {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicU8, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};

    /// 0: not decided; 1: deciding; then [`DECIDED`] with [`MIMALLOC`] or not.
    static MODE: AtomicU8 = AtomicU8::new(0);
    const DECIDED: u8 = 0x80;
    const MIMALLOC: u8 = 1;

    #[inline]
    fn mode() -> u8 {
        let m = MODE.load(Acquire);
        if m & DECIDED != 0 {
            return m;
        }
        decide()
    }

    #[cold]
    fn decide() -> u8 {
        if MODE.compare_exchange(0, 1, Acquire, Relaxed).is_err() {
            // Another thread decides: wait for it (only at the process's first allocations).
            loop {
                let m = MODE.load(Acquire);
                if m & DECIDED != 0 {
                    return m;
                }
                std::hint::spin_loop();
            }
        }
        let (text, n) = super::read_choice();
        let m = DECIDED | if super::names_mimalloc(&text[..n]) { MIMALLOC } else { 0 };
        MODE.store(m, Release);
        m
    }

    pub(crate) fn mode_name() -> &'static str {
        if mode() & MIMALLOC != 0 { "mimalloc" } else { "system (unset: the process heap, as before)" }
    }

    /// The system's allocator, or mimalloc ([`super`]).
    pub(crate) struct Picked;

    // SAFETY: every call goes unchanged to one allocator, the same one for the
    // whole process (the mode is decided before the first block and never changes).
    unsafe impl GlobalAlloc for Picked {
        #[inline]
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: the caller's contract, passed on.
            unsafe { if mode() & MIMALLOC != 0 { mimalloc::MiMalloc.alloc(layout) } else { System.alloc(layout) } }
        }

        #[inline]
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            // SAFETY: as `alloc`.
            unsafe {
                if mode() & MIMALLOC != 0 { mimalloc::MiMalloc.alloc_zeroed(layout) } else { System.alloc_zeroed(layout) }
            }
        }

        #[inline]
        unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
            // SAFETY: as `alloc`: made by the same allocator.
            unsafe { if mode() & MIMALLOC != 0 { mimalloc::MiMalloc.dealloc(at, layout) } else { System.dealloc(at, layout) } }
        }

        #[inline]
        unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            // SAFETY: as `alloc`: made by the same allocator.
            unsafe {
                if mode() & MIMALLOC != 0 {
                    mimalloc::MiMalloc.realloc(at, layout, size)
                } else {
                    System.realloc(at, layout, size)
                }
            }
        }
    }

    #[global_allocator]
    static PICKED: Picked = Picked;
}

/// The allocator's name ([`announce`]).
#[cfg(windows)]
fn mode_name() -> &'static str {
    #[cfg(not(feature = "diagnostics"))]
    {
        release::mode_name()
    }
    #[cfg(feature = "diagnostics")]
    {
        crate::copystat::alloc_mode_name()
    }
}

/// Logs which allocator serves the process, once (called when logging is up:
/// `shader_cache::use_shader_cache`, at the run's start).
pub(crate) fn announce() {
    #[cfg(windows)]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::info!("allocator (VICTORY_ALLOC): on as {}", mode_name()));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_mimalloc_names_select_it() {
        assert!(super::names_mimalloc(b"mimalloc"));
        assert!(super::names_mimalloc(b"cache+mimalloc"));
        for other in [&b""[..], b"0", b"cache", b"private", b"private+cache", b"MIMALLOC", b"mimalloc "] {
            assert!(!super::names_mimalloc(other), "{other:?}");
        }
    }
}
