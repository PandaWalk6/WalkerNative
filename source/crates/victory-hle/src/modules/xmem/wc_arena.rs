//! Optional section backing for a fully committed write-combined arena.
//! Victory can land GPU writes through its own view while the game's view
//! stays under the existing CPU write guards.

use super::{
    BTreeMap, BOOL, CloseHandle, CreateFileMappingW, GetCurrentProcess, INVALID_HANDLE_VALUE, LazyLock, MEM_COMMIT,
    MEM_EXTENDED_PARAMETER, MEM_PRESERVE_PLACEHOLDER, MEM_RELEASE, MEM_REPLACE_PLACEHOLDER, MEM_RESERVE,
    MEM_RESERVE_PLACEHOLDER, MEM_WRITE_WATCH, MEMORY_MAPPED_VIEW_ADDRESS, MIB, MapViewOfFile3, Mutex, PAGE_NOACCESS,
    PAGE_READWRITE, SEC_COMMIT, UnmapViewOfFile2, VirtualAlloc2, VirtualFree, c_void,
};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, GetLastError, SetLastError};

/// Exact size of the fully committed arena to trial. Zero disables it.
static BYTES: LazyLock<usize> = LazyLock::new(|| {
    std::env::var("VICTORY_WC_ARENA_MB").ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .and_then(|mib| mib.checked_mul(MIB)).unwrap_or(0)
});
static HAS_VIEWS: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy)]
struct Shared {
    start: usize,
    size: usize,
    handle: usize,
}

struct Arena {
    size: usize,
    shared: Option<Shared>,
    private: [Option<(usize, usize)>; 2],
    default_backing: bool,
}

/// Publish and retire the views under Victory's mapping guard.
static ARENAS: Mutex<BTreeMap<usize, Arena>> = Mutex::new(BTreeMap::new());

/// A default allocation owns a private header prefix and a section starting
/// at physical offset zero. There can be only one live default backing, so a
/// relative demand request cannot select another identical allocation.
pub(super) fn map_default(bytes: usize, alignment: usize) -> std::io::Result<*mut c_void> {
    use super::{MEM_ADDRESS_REQUIREMENTS, MemExtendedParameterAddressRequirements};

    static DEFAULT_MAP: Mutex<()> = Mutex::new(());
    let _mapping = DEFAULT_MAP.lock().unwrap_or_else(|e| e.into_inner());
    if ARENAS.lock().unwrap_or_else(|e| e.into_inner()).values().any(|arena| arena.default_backing) {
        return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "default shared allocation already live"));
    }
    const PAGE: usize = 64 << 10;
    if bytes == 0 || !alignment.is_power_of_two() {
        return Err(invalid_window());
    }
    let prefix = alignment.max(PAGE);
    let rounded = bytes.checked_next_multiple_of(PAGE).ok_or_else(invalid_window)?;
    let total = prefix.checked_add(rounded).ok_or_else(invalid_window)?;
    let mut placement = MEM_ADDRESS_REQUIREMENTS {
        LowestStartingAddress: (1usize << 40) as *mut c_void,
        Alignment: prefix,
        ..Default::default()
    };
    let mut parameter = MEM_EXTENDED_PARAMETER::default();
    parameter.Anonymous1._bitfield = MemExtendedParameterAddressRequirements as u64;
    parameter.Anonymous2.Pointer = (&raw mut placement).cast();
    map_window_kind(total, prefix..total, &mut parameter, true)
}

pub(super) fn selected(bytes: usize) -> bool {
    bytes != 0 && bytes == *BYTES
}

pub(super) fn map(bytes: usize, address: &mut MEM_EXTENDED_PARAMETER) -> std::io::Result<*mut c_void> {
    let window = match std::env::var_os("VICTORY_WC_ARENA_WINDOW") {
        None => 0..bytes,
        Some(value) => {
            // Offset and size in hexadecimal bytes, without guest addresses.
            let Some((offset, length)) = value.to_str().and_then(|v| v.split_once(',')) else { return Err(invalid_window()) };
            let number = |v: &str| usize::from_str_radix(v.trim().trim_start_matches("0x"), 16).map_err(|_| invalid_window());
            let (offset, length) = (number(offset)?, number(length)?);
            offset..offset.checked_add(length).ok_or_else(invalid_window)?
        }
    };
    map_window(bytes, window, address)
}

fn invalid_window() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, "shared arena window must be 64 KiB aligned and inside the arena")
}

fn map_window(bytes: usize, window: Range<usize>, address: &mut MEM_EXTENDED_PARAMETER) -> std::io::Result<*mut c_void> {
    map_window_kind(bytes, window, address, false)
}

fn map_window_kind(bytes: usize, window: Range<usize>, address: &mut MEM_EXTENDED_PARAMETER, default_backing: bool) -> std::io::Result<*mut c_void> {
    const GRANULARITY: usize = 64 << 10;
    if window.is_empty() || window.end > bytes || ![window.start, window.end, bytes].iter().all(|n| n.is_multiple_of(GRANULARITY)) {
        return Err(invalid_window());
    }
    // SAFETY: this creates a new anonymous section covering only the window.
    let shared_bytes = window.len();
    let section = unsafe {
        CreateFileMappingW(
            INVALID_HANDLE_VALUE, std::ptr::null(), PAGE_READWRITE | SEC_COMMIT,
            (shared_bytes as u64 >> 32) as u32, shared_bytes as u32, std::ptr::null(),
        )
    };
    if section.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    // Reserve with the same address constraints as the private allocation.
    // The fixed replacement uses no extended address parameter.
    // SAFETY: the address parameter remains live through this reservation.
    let reserved = unsafe {
        VirtualAlloc2(GetCurrentProcess(), std::ptr::null(), bytes, MEM_RESERVE | MEM_RESERVE_PLACEHOLDER, PAGE_NOACCESS, address, 1)
    };
    if reserved.is_null() {
        let error = std::io::Error::last_os_error();
        // SAFETY: no view was created and this is our section handle.
        unsafe { CloseHandle(section) };
        return Err(error);
    }
    let base = reserved as usize;
    let Some(end) = base.checked_add(bytes) else {
        // SAFETY: neither the fresh placeholder nor the section was published.
        unsafe {
            VirtualFree(reserved, 0, MEM_RELEASE);
            CloseHandle(section);
        }
        return Err(invalid_window());
    };
    let mut placeholders = vec![(base, bytes)];
    let setup = (|| -> std::io::Result<Arena> {
        for cut in [window.start, window.end].into_iter().filter(|&cut| 0 < cut && cut < bytes) {
            let (start, size) = placeholders.last_mut().unwrap();
            let prefix = base + cut - *start;
            // SAFETY: each cut splits the remaining reserved placeholder.
            if unsafe { VirtualFree(*start as *mut _, prefix, MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let rest = *size - prefix;
            *size = prefix;
            placeholders.push((base + cut, rest));
        }
        let shared_at = base + window.start;
        let mut private = [None; 2];
        for (slot, &(at, size)) in placeholders.iter().filter(|&&(at, _)| at != shared_at).enumerate() {
            // SAFETY: replace the exact adjoining placeholder with ordinary
            // private memory and keep native write-watch for this range.
            let p = unsafe {
                VirtualAlloc2(
                    GetCurrentProcess(), at as *mut _, size, MEM_RESERVE | MEM_COMMIT | MEM_WRITE_WATCH | MEM_REPLACE_PLACEHOLDER,
                    PAGE_READWRITE, std::ptr::null_mut(), 0,
                )
            };
            if p.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            private[slot] = Some((at, size));
        }
        // SAFETY: replace the remaining placeholder with the new section.
        let mapped = unsafe {
            MapViewOfFile3(
                section, GetCurrentProcess(), shared_at as *mut _, 0, shared_bytes, MEM_REPLACE_PLACEHOLDER,
                PAGE_READWRITE, std::ptr::null_mut(), 0,
            ).Value
        };
        if mapped.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Arena { size: bytes, shared: Some(Shared { start: shared_at, size: shared_bytes, handle: section as usize }), private, default_backing })
    })();
    let arena = match setup {
        Ok(arena) => arena,
        Err(error) => {
            // SAFETY: the shared replacement failed or was never attempted.
            // Each recorded piece is a placeholder or a private allocation.
            unsafe {
                for (at, _) in placeholders {
                    VirtualFree(at as *mut _, 0, MEM_RELEASE);
                }
                CloseHandle(section);
            }
            return Err(error);
        }
    };
    let shared = arena.shared.unwrap();
    let mut arenas = ARENAS.lock().unwrap_or_else(|e| e.into_inner());
    let _mapping = victory_gpu::title_memory_remapping_in(&[(base, end)]);
    victory_gpu::title_memory_remapped(shared.start, shared.size);
    victory_gpu::title_memory_wc_section(shared.handle, shared.start, shared.start - base, shared.size);
    victory_gpu::title_memory_view(shared.start, shared.size, shared.handle, 0);
    arenas.insert(base, arena);
    HAS_VIEWS.store(true, Relaxed);
    tracing::info!(base = format_args!("{base:#x}"), bytes, shared_base = format_args!("{:#x}", shared.start), shared_bytes, "write-combined arena uses a shared section");
    Ok(reserved)
}

/// Handle release of a whole arena. The trial is for full-lifetime
/// allocations. Reject unsupported partial frees without changing the view.
pub(super) fn free(address: *mut c_void, size: usize, kind: u32) -> Option<BOOL> {
    if !HAS_VIEWS.load(Relaxed) {
        return None;
    }
    let at = address as usize;
    let mut arenas = ARENAS.lock().unwrap_or_else(|e| e.into_inner());
    let (&base, arena) = arenas.range_mut(..=at).next_back()?;
    if at - base >= arena.size {
        return None;
    }
    if at != base || size != 0 || kind != MEM_RELEASE {
        tracing::warn!(at = format_args!("{at:#x}"), size, kind, "unsupported partial free of shared write-combined arena");
        // SAFETY: sets the calling thread's error for this rejected request.
        unsafe { SetLastError(ERROR_INVALID_PARAMETER) };
        return Some(0);
    }
    let _mapping = victory_gpu::title_memory_remapping_in(&[(base, base + arena.size)]);
    if let Some(shared) = arena.shared {
        victory_gpu::title_memory_unmapping(shared.start, shared.size);
        // SAFETY: this is the original base of the registered live view.
        if unsafe { UnmapViewOfFile2(GetCurrentProcess(), MEMORY_MAPPED_VIEW_ADDRESS { Value: shared.start as *mut _ }, 0) } == 0 {
            // SAFETY: read the calling thread's status before publishing again.
            let error = unsafe { GetLastError() };
            victory_gpu::title_memory_remapped(shared.start, shared.size);
            victory_gpu::title_memory_view(shared.start, shared.size, shared.handle, 0);
            // SAFETY: restore the unmap error for this call's caller.
            unsafe { SetLastError(error) };
            return Some(0);
        }
        victory_gpu::title_memory_freed(shared.start, shared.size);
        victory_gpu::title_memory_section_gone(shared.handle);
        // SAFETY: removal above ends use of the section and we own its handle.
        unsafe { CloseHandle(shared.handle as _) };
        arena.shared = None;
    }
    for part in &mut arena.private {
        let Some((start, size)) = *part else { continue };
        victory_gpu::title_memory_freed(start, size);
        // SAFETY: each remaining part is a whole private allocation.
        if unsafe { VirtualFree(start as *mut _, 0, MEM_RELEASE) } == 0 {
            return Some(0);
        }
        *part = None;
    }
    arenas.remove(&base);
    HAS_VIEWS.store(!arenas.is_empty(), Relaxed);
    Some(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Memory::{
        FILE_MAP_WRITE, MEM_ADDRESS_REQUIREMENTS, MEM_COMMIT, MEM_DECOMMIT, MEM_FREE, MEM_MAPPED, MEM_PRIVATE,
        MEMORY_BASIC_INFORMATION, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
        MemExtendedParameterAddressRequirements, PAGE_READONLY, UnmapViewOfFile, VirtualProtect,
        VirtualQuery,
    };

    #[test]
    fn default_section_keeps_its_prefix_and_rejects_a_second_live_identity() {
        use super::super::{DefaultWatch, HEADER, SECTION_HEADER, WATCH_HEADER, XMemFreeDefault, alloc_default};

        const BLOCK: usize = 64 << 10;
        const BYTES: usize = 0x1420000;
        const ATTRIBUTES: u64 = 0x30808000;
        let watch = Some(DefaultWatch { bytes: BYTES, attributes: ATTRIBUTES });
        let read_header = |user: *mut c_void| {
            assert!(!user.is_null());
            // SAFETY: this allocation has a live two-word header.
            unsafe { ((user as usize - HEADER) as *const [usize; 2]).read() }
        };
        let memory_type = |address: *const c_void| {
            let mut info = MEMORY_BASIC_INFORMATION::default();
            // SAFETY: VirtualQuery only reads the address metadata.
            assert_ne!(unsafe { VirtualQuery(address, &mut info, size_of_val(&info)) }, 0);
            (info.State, info.Type)
        };

        assert!(map_default(usize::MAX, BLOCK).is_err());
        assert!(map_default(BLOCK, BLOCK - 1).is_err());
        let mut requirements = MEM_ADDRESS_REQUIREMENTS::default();
        let mut parameter = MEM_EXTENDED_PARAMETER::default();
        parameter.Anonymous1._bitfield = MemExtendedParameterAddressRequirements as u64;
        parameter.Anonymous2.Pointer = (&raw mut requirements).cast();
        let ordinary = map_window(BLOCK, 0..BLOCK, &mut parameter).unwrap();
        let user = alloc_default(BYTES, ATTRIBUTES, watch, true);
        let [base, mark] = read_header(user);
        assert_eq!((user as usize - base, mark), (BLOCK, SECTION_HEADER));
        assert_eq!(user as usize % BLOCK, 0);
        assert_eq!(memory_type(base as *const c_void), (MEM_COMMIT, MEM_PRIVATE));
        assert_eq!(memory_type(user), (MEM_COMMIT, MEM_MAPPED));
        let shared = ARENAS.lock().unwrap()[&base].shared.unwrap();
        assert_eq!((shared.start, shared.size), (user as usize, BYTES));

        // SAFETY: the section remains registered, and this view holds it
        // separately even after the original arena closes its handle.
        let alias = unsafe { MapViewOfFile(shared.handle as _, FILE_MAP_WRITE, 0, 0, BYTES).Value.cast::<u8>() };
        assert!(!alias.is_null());
        // SAFETY: these are inside both differently addressed writable views.
        unsafe {
            assert_eq!(alias.read(), 0);
            user.cast::<u8>().write(0x31);
            assert_eq!(alias.read(), 0x31);
            alias.add(BYTES - 1).write(0x56);
            assert_eq!(user.cast::<u8>().add(BYTES - 1).read(), 0x56);
        }
        assert_eq!(read_header(user), [base, SECTION_HEADER]);
        assert_eq!(free(user, 0, MEM_RELEASE), Some(0));
        let duplicate = alloc_default(BYTES, ATTRIBUTES, watch, true);
        assert_ne!(duplicate, user);
        assert_eq!(read_header(duplicate)[1], WATCH_HEADER);
        XMemFreeDefault(duplicate, ATTRIBUTES);

        XMemFreeDefault(user, ATTRIBUTES);
        assert!(!ARENAS.lock().unwrap().contains_key(&base));
        assert_eq!(memory_type(user).0, MEM_FREE);
        assert_eq!(memory_type(base as *const c_void).0, MEM_FREE);
        assert_eq!(memory_type(ordinary), (MEM_COMMIT, MEM_MAPPED));
        let fresh = alloc_default(BYTES, ATTRIBUTES, watch, true);
        assert_eq!(read_header(fresh)[1], SECTION_HEADER);
        // SAFETY: the old alias and the new allocation both have live sections.
        unsafe {
            assert_eq!(fresh.cast::<u8>().read(), 0);
            assert_eq!(alias.read(), 0x31);
            assert_ne!(UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: alias.cast() }), 0);
        }
        XMemFreeDefault(fresh, ATTRIBUTES);
        assert_eq!(free(ordinary, 0, MEM_RELEASE), Some(1));
    }

    #[test]
    fn section_alias_writes_survive_a_read_only_game_view() {
        let mut placement = MEM_ADDRESS_REQUIREMENTS {
            LowestStartingAddress: (1usize << 32) as *mut c_void,
            HighestEndingAddress: ((1usize << 40) - 1) as *mut c_void,
            Alignment: 2 * MIB,
        };
        let mut parameter = MEM_EXTENDED_PARAMETER::default();
        parameter.Anonymous1._bitfield = MemExtendedParameterAddressRequirements as u64;
        parameter.Anonymous2.Pointer = (&raw mut placement).cast();
        let bytes = 128 << 10;
        let title = map(bytes, &mut parameter).expect("address-constrained section view");
        let address = title as usize;
        assert!((1usize << 32..1usize << 40).contains(&address));
        assert!(address.is_multiple_of(2 * MIB));
        let handle = ARENAS.lock().unwrap()[&address].shared.unwrap().handle;
        let mut info = MEMORY_BASIC_INFORMATION::default();
        let mut old = 0;

        // SAFETY: both views are of the same committed test section. Only the
        // alias is written while the title view is protected.
        unsafe {
            assert_ne!(VirtualQuery(title, &mut info, size_of_val(&info)), 0);
            assert_eq!((info.State, info.Type), (MEM_COMMIT, MEM_MAPPED));
            let alias = MapViewOfFile(handle as _, FILE_MAP_WRITE, 0, 0, bytes).Value.cast::<u8>();
            assert!(!alias.is_null());
            title.cast::<u8>().write(17);
            assert_eq!(alias.read(), 17);
            assert_ne!(VirtualProtect(title, bytes, PAGE_READONLY, &mut old), 0);
            alias.add(4096).write(23);
            assert_eq!(title.cast::<u8>().add(4096).read(), 23);
            assert_ne!(VirtualQuery(title, &mut info, size_of_val(&info)), 0);
            assert_eq!(info.Protect, PAGE_READONLY);
            assert_ne!(UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: alias.cast() }), 0);
        }
        assert_eq!(free(title, 4096, MEM_DECOMMIT), Some(0));
        // SAFETY: a rejected partial release leaves both pages in the view.
        assert_eq!(unsafe { title.cast::<u8>().add(4096).read() }, 23);
        assert_ne!(super::super::title_virtual_free(title, 0, MEM_RELEASE), 0);
        assert!(!ARENAS.lock().unwrap().contains_key(&address));
        // SAFETY: VirtualQuery may inspect a free address without accessing it.
        assert_ne!(unsafe { VirtualQuery(title, &mut info, size_of_val(&info)) }, 0);
        assert_eq!(info.State, MEM_FREE);
    }

    /// A narrower shared view is useful only if the private blocks around
    /// it can retain their existing kernel write-watch behavior.
    #[test]
    fn split_placeholder_keeps_write_watch_on_a_private_block() {
        use windows_sys::Win32::System::Memory::GetWriteWatch;

        const BLOCK: usize = 64 << 10;
        let mut placement = MEM_ADDRESS_REQUIREMENTS::default();
        let mut parameter = MEM_EXTENDED_PARAMETER::default();
        parameter.Anonymous1._bitfield = MemExtendedParameterAddressRequirements as u64;
        parameter.Anonymous2.Pointer = (&raw mut placement).cast();
        let base = map_window(3 * BLOCK, BLOCK..2 * BLOCK, &mut parameter).expect("shared window inside private blocks");
        // SAFETY: the two ranges are the private parts of this test arena.
        unsafe {
            for offset in [0, 2 * BLOCK] {
                let private = base.cast::<u8>().add(offset);
                private.add(4096).write_volatile(17);
                let mut addresses = [std::ptr::null_mut(); 16];
                let (mut count, mut granularity) = (addresses.len(), 0);
                assert_eq!(GetWriteWatch(0, private.cast(), BLOCK, addresses.as_mut_ptr(), &mut count, &mut granularity), 0);
                assert_eq!(count, 1);
                assert_eq!(addresses[0] as usize, private as usize + 4096);
            }
            let center = base.cast::<u8>().add(BLOCK);
            let mut info = MEMORY_BASIC_INFORMATION::default();
            assert_ne!(VirtualQuery(center.cast(), &mut info, size_of_val(&info)), 0);
            assert_eq!(info.Type, MEM_MAPPED);
        }
        assert_ne!(super::super::title_virtual_free(base, 0, MEM_RELEASE), 0);
        // SAFETY: a query of a page's status does not access its contents.
        unsafe {
            for offset in [0, BLOCK, 2 * BLOCK] {
                let former = (base as usize + offset) as *const c_void;
                let mut info = MEMORY_BASIC_INFORMATION::default();
                assert_ne!(VirtualQuery(former, &mut info, size_of_val(&info)), 0);
                assert_eq!(info.State, MEM_FREE);
            }
        }
    }

    #[test]
    fn split_arena_write_watch_covers_both_buffer_ranges_and_alignment_phases() {
        use windows_sys::Win32::Foundation::ERROR_INVALID_ADDRESS;
        use windows_sys::Win32::System::Memory::GetWriteWatch;

        const BLOCK: usize = 64 << 10;
        const PAGE: usize = 4 << 10;
        const PHASE: usize = 16 << 20;
        const BUFFER_BYTES: usize = 0x2ae068;
        const BUFFER_OFFSETS: [usize; 2] = [0x1082c0, 0x3b6330];
        const WRITE_WATCH_FLAG_RESET: u32 = 1;

        struct Mapped(usize);
        impl Drop for Mapped {
            fn drop(&mut self) {
                if self.0 != 0 {
                    super::super::title_virtual_free(self.0 as *mut c_void, 0, MEM_RELEASE);
                }
            }
        }

        let ask = |range: Range<usize>, flags| {
            let mut count = range.len() / PAGE;
            let mut addresses = vec![std::ptr::null_mut::<c_void>(); count];
            let mut granularity = 0;
            // SAFETY: the output array has room for every possible 4 KiB page in the range.
            let status = unsafe {
                GetWriteWatch(flags, range.start as *const c_void, range.len(), addresses.as_mut_ptr(), &mut count, &mut granularity)
            };
            if status != 0 {
                return Err(status);
            }
            if flags == WRITE_WATCH_FLAG_RESET {
                assert_eq!(granularity, PAGE as u32);
            }
            addresses.truncate(count);
            let mut pages: Vec<_> = addresses.into_iter().map(|at| at as usize).collect();
            pages.sort_unstable();
            Ok(pages)
        };

        for (wanted, old_phase, new_phase) in [
            (0xd49400000, 0x010000, 0xc10000),
            (0xd4a000000, 0xc10000, 0x810000),
        ] {
            // Reduce the original prefix and both mapping sizes by multiples
            // of 16 MiB to preserve alignment phases and the 12 MiB growth.
            for (shared_bytes, suffix_phase) in [(10 * MIB, old_phase), (22 * MIB, new_phase)] {
                let window = 0x210000..0x210000 + shared_bytes;
                let bytes = window.end + 7 * MIB;
                let mut mapped = None;
                for attempt in 0..32 {
                    let base = wanted + attempt * 16 * PHASE;
                    let mut placement = MEM_ADDRESS_REQUIREMENTS {
                        LowestStartingAddress: base as *mut c_void,
                        HighestEndingAddress: (base + bytes - 1) as *mut c_void,
                        ..Default::default()
                    };
                    let mut parameter = MEM_EXTENDED_PARAMETER::default();
                    parameter.Anonymous1._bitfield = MemExtendedParameterAddressRequirements as u64;
                    parameter.Anonymous2.Pointer = (&raw mut placement).cast();
                    match map_window(bytes, window.clone(), &mut parameter) {
                        Ok(at) => {
                            mapped = Some(Mapped(at as usize));
                            break;
                        }
                        Err(error) if error.raw_os_error() == Some(ERROR_INVALID_ADDRESS as i32) => continue,
                        Err(error) => panic!("write-watch fixture at {base:#x}: {error}"),
                    }
                }
                let mut mapped = mapped.expect("one of the same-phase arena addresses is available");
                let suffix = mapped.0 + window.end;
                assert_eq!(mapped.0 % PHASE, wanted % PHASE);
                assert_eq!(suffix % PHASE, suffix_phase);
                let starts = BUFFER_OFFSETS.map(|offset| suffix + offset);
                let ranges = starts.map(|start| start / BLOCK * BLOCK..(start + BUFFER_BYTES).next_multiple_of(BLOCK));
                // The rounded asks share an edge block. Dirty a distinct
                // interior page for each buffer so reset order is immaterial.
                let dirty_pages = starts.map(|at| (at / BLOCK + 1) * BLOCK);
                let both = ranges[0].start..ranges[1].end;
                let dirty = || {
                    for at in dirty_pages {
                        // SAFETY: both locations are in our writable private suffix.
                        unsafe { (at as *mut u8).write_volatile(0x35) };
                    }
                };
                for _ in 0..2 {
                    dirty();
                    // Probe across the boundary without resetting any writes.
                    // The following exact asks must still account for both pages.
                    let _ = ask(suffix - BLOCK..both.end, 0);
                    for (range, page) in ranges.iter().zip(dirty_pages) {
                        assert_eq!(ask(range.clone(), WRITE_WATCH_FLAG_RESET), Ok(vec![page]), "exact range {range:?}");
                        assert_eq!(ask(range.clone(), WRITE_WATCH_FLAG_RESET), Ok(vec![]));
                    }
                    dirty();
                    assert_eq!(ask(both.clone(), WRITE_WATCH_FLAG_RESET), Ok(dirty_pages.to_vec()), "grouped range {both:?}");
                    assert_eq!(ask(both.clone(), WRITE_WATCH_FLAG_RESET), Ok(vec![]));
                }
                assert_ne!(super::super::title_virtual_free(mapped.0 as *mut c_void, 0, MEM_RELEASE), 0);
                mapped.0 = 0;
            }
        }
    }
}
