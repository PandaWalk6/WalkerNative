//! Hardware fixture for handing a GPU-owned page back to CPU code on access.

use super::*;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS,
    RemoveVectoredExceptionHandler,
};

const PAGES: usize = 2;
const BYTES: usize = PAGES * K64;
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Default)]
struct State {
    requests: [usize; PAGES],
    complete: [bool; PAGES],
    copies: usize,
    writers: [Option<(ID3D12Fence, u64)>; PAGES],
    first_copy: Option<(ID3D12Fence, u64)>,
}

struct Demand {
    view: usize,
    state: Mutex<State>,
    changed: Condvar,
}

static ACTIVE: Mutex<Option<Arc<Demand>>> = Mutex::new(None);

unsafe extern "system" fn access(info: *mut EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows dispatches a live exception record to its handler.
    let event = unsafe { &*(*info).ExceptionRecord };
    if event.ExceptionCode != EXCEPTION_ACCESS_VIOLATION || event.NumberParameters < 2 || event.ExceptionInformation[0] > 1 {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let Some(demand) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return EXCEPTION_CONTINUE_SEARCH;
    };
    let Some(offset) = event.ExceptionInformation[1].checked_sub(demand.view).filter(|&offset| offset < BYTES) else {
        return EXCEPTION_CONTINUE_SEARCH;
    };
    let page = offset / K64;
    let mut state = demand.state.lock().unwrap_or_else(|e| e.into_inner());
    state.requests[page] += 1;
    demand.changed.notify_all();
    let (state, _) = demand.changed.wait_timeout_while(state, TIMEOUT, |s| !s.complete[page]).unwrap_or_else(|e| e.into_inner());
    if state.complete[page] { EXCEPTION_CONTINUE_EXECUTION } else { EXCEPTION_CONTINUE_SEARCH }
}

struct Section {
    handle: windows_sys::Win32::Foundation::HANDLE,
    guest: mem::MEMORY_MAPPED_VIEW_ADDRESS,
    alias: mem::MEMORY_MAPPED_VIEW_ADDRESS,
}

impl Section {
    fn new() -> Self {
        // SAFETY: fresh test section and views. Its handle and any views are
        // kept by Section until the fixture's scoped threads have finished.
        unsafe {
            let handle = mem::CreateFileMappingW(
                windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE,
                std::ptr::null(), mem::PAGE_READWRITE | mem::SEC_COMMIT, 0, BYTES as u32, std::ptr::null(),
            );
            assert!(!handle.is_null());
            let guest = mem::MapViewOfFile(handle, mem::FILE_MAP_WRITE, 0, 0, BYTES);
            let alias = mem::MapViewOfFile(handle, mem::FILE_MAP_WRITE, 0, 0, BYTES);
            let section = Self { handle, guest, alias };
            assert!(!section.guest.Value.is_null() && !section.alias.Value.is_null());
            section
        }
    }
}

impl Drop for Section {
    fn drop(&mut self) {
        // SAFETY: both views and the handle are owned by this fixture.
        unsafe {
            if !self.guest.Value.is_null() {
                mem::UnmapViewOfFile(self.guest);
            }
            if !self.alias.Value.is_null() {
                mem::UnmapViewOfFile(self.alias);
            }
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

struct Handler(*mut c_void);

impl Handler {
    fn install(demand: Arc<Demand>) -> Self {
        // SAFETY: this callback lives until the end of the process and is
        // removed by this fixture before its section is unmapped.
        let token = unsafe { AddVectoredExceptionHandler(1, Some(access)) };
        assert!(!token.is_null());
        *ACTIVE.lock().unwrap() = Some(demand);
        Self(token)
    }
}

impl Drop for Handler {
    fn drop(&mut self) {
        *ACTIVE.lock().unwrap() = None;
        // SAFETY: the token belongs to this fixture's installed handler.
        unsafe { RemoveVectoredExceptionHandler(self.0) };
    }
}

fn protect(at: usize, len: usize, protection: u32) {
    let mut old = 0;
    // SAFETY: the range belongs to the fixture's live game-facing view.
    assert_ne!(unsafe { mem::VirtualProtect(at as *const _, len, protection, &mut old) }, 0);
}

#[test]
fn demand_layout_covers_each_title_view_of_one_physical_page() {
    let section = Section::new();
    let key = section.handle as usize;
    let first = section.guest.Value as usize;
    let second = section.alias.Value as usize;
    title_memory_section(key, BYTES as u64, true);
    title_memory_view(first, BYTES, key, 0);
    title_memory_view(second, BYTES, key, 0);
    let layout = demand_layout(first + K64, K64).unwrap();
    let mut expected = vec![first + K64..first + BYTES, second + K64..second + BYTES];
    expected.sort_unstable_by_key(|view| view.start);
    assert_eq!(layout.views, expected);
    assert_eq!((layout.section, layout.offset, layout.other_first), (key, K64 as u64, Some(second + K64)));
    let spans = [(second as u64 + K64 as u64 + 17, 1, false)];
    let conflicts = demand_conflicts(first, BYTES, &spans, true).unwrap();
    assert_eq!(conflicts.ranges, vec![first + K64..first + BYTES]);
    let [copy] = conflicts.copies.as_slice() else { panic!("expected one alias conflict") };
    assert_eq!((copy.span, copy.first_alias, copy.pages), (spans[0], second + K64, 1));
    let fast = demand_conflicts(first, BYTES, &spans, false).unwrap();
    assert_eq!(fast.ranges, conflicts.ranges);
    assert!(fast.copies.is_empty());
    for range in &layout.views {
        protect(range.start, range.len(), mem::PAGE_NOACCESS);
    }
    // SAFETY: the separate writable view shares only the selected physical
    // page with these two inaccessible aliases in this test.
    unsafe { (layout.ram as *mut u8).write_volatile(0x4d) };
    for range in &layout.views {
        protect(range.start, range.len(), mem::PAGE_READWRITE);
        // SAFETY: both title views are readable again.
        assert_eq!(unsafe { (range.start as *const u8).read_volatile() }, 0x4d);
    }
    // SAFETY: the first page was outside this ownership range.
    assert_eq!(unsafe { (first as *const u8).read_volatile() }, 0);
    views_gone(first, BYTES);
    views_gone(second, BYTES);
    title_memory_section_gone(key);
}

#[test]
#[ignore = "requires a hardware D3D12 adapter and exclusive use of this fault fixture"]
fn protected_cpu_access_fetches_latest_vram_once_per_page() {
    let device = &hardware_host().device;

    let section = Section::new();
    let view = section.guest.Value as usize;
    let alias = section.alias.Value as usize;
    // SAFETY: initialize the CPU backing before publishing the slot.
    unsafe { (alias as *mut u8).write_bytes(0x31, BYTES) };
    let demand = Arc::new(Demand { view, state: Mutex::new(State::default()), changed: Condvar::new() });
    let _handler = Handler::install(demand.clone());
    protect(view, BYTES, mem::PAGE_NOACCESS);

    let mut producer = Rig::new(device).unwrap();
    let buffer = producer.committed(D3D12_HEAP_TYPE_DEFAULT, BYTES as u64, D3D12_RESOURCE_STATE_COMMON).unwrap();
    producer.store(&buffer, 0, &vec![0x52; BYTES]).unwrap();
    let upload = producer.committed(D3D12_HEAP_TYPE_UPLOAD, BYTES as u64, D3D12_RESOURCE_STATE_GENERIC_READ).unwrap();
    let mut data = std::ptr::null_mut();
    // SAFETY: the upload buffer holds two pages and is live until the writer fence.
    unsafe {
        upload.Map(0, None, Some(&mut data)).unwrap();
        data.cast::<u8>().write_bytes(0xa7, K64);
        data.cast::<u8>().add(K64).write_bytes(0xcf, K64);
        upload.Unmap(0, None);
    }
    // SAFETY: ordered queue operations and live buffers. The test holds the
    // latest writer back until both read faults have reached the handler.
    let gate: ID3D12Fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();
    unsafe { producer.queue.Wait(&gate, 1) }.unwrap();
    producer.enqueue(|list| unsafe { list.CopyBufferRegion(&buffer, 0, &upload, 0, BYTES as u64) }).unwrap();
    let latest = producer.done;
    let fence = &producer.fence;
    demand.state.lock().unwrap().writers[0] = Some((fence.clone(), latest));
    let source = &buffer;

    std::thread::scope(|scope| {
        let worker_demand = demand.clone();
        let worker = scope.spawn(move || {
            let mut consumer = Rig::new_on(device, D3D12_COMMAND_LIST_TYPE_COPY).unwrap();
            let readback = consumer.committed(D3D12_HEAP_TYPE_READBACK, K64 as u64, D3D12_RESOURCE_STATE_COPY_DEST).unwrap();
            for _ in 0..PAGES {
                let mut state = worker_demand.state.lock().unwrap();
                let waiting = |s: &State| (0..PAGES).find(|&i| s.requests[i] != 0 && !s.complete[i] && s.writers[i].is_some());
                state = worker_demand.changed.wait_timeout_while(state, TIMEOUT, |s| waiting(s).is_none()).unwrap().0;
                let page = waiting(&state).expect("one CPU demand per page");
                let (writer, latest) = state.writers[page].take().unwrap();
                drop(state);
                // SAFETY: the copy waits for this page's latest producer.
                unsafe { consumer.queue.Wait(&writer, latest) }.unwrap();
                let offset = page * K64;
                consumer.enqueue(|list| unsafe { list.CopyBufferRegion(&readback, 0, source, offset as u64, K64 as u64) }).unwrap();
                if page == 0 {
                    worker_demand.state.lock().unwrap().first_copy = Some((consumer.fence.clone(), consumer.done));
                    worker_demand.changed.notify_all();
                }
                consumer.wait().unwrap();
                let mut data = std::ptr::null_mut();
                // SAFETY: the copy is complete and the alias is writable while
                // game threads are waiting on the protected view.
                unsafe {
                    readback.Map(0, None, Some(&mut data)).unwrap();
                    std::ptr::copy_nonoverlapping(data.cast::<u8>(), (alias + offset) as *mut u8, K64);
                    readback.Unmap(0, None);
                }
                let mut state = worker_demand.state.lock().unwrap();
                protect(view + offset, K64, mem::PAGE_READWRITE);
                state.copies += 1;
                state.complete[page] = true;
                worker_demand.changed.notify_all();
            }
        });
        let read = move |offset| {
            // SAFETY: inside the fixture's live view. Its handler fills the
            // backing before either blocked read can complete.
            unsafe { ((view + offset) as *const u8).read_volatile() }
        };
        let first = scope.spawn(move || read(0));
        let second = scope.spawn(move || read(K64 - 1));
        let state = demand.state.lock().unwrap();
        let (mut state, _) = demand.changed.wait_timeout_while(state, TIMEOUT, |s| s.requests[0] < 2 || s.first_copy.is_none()).unwrap();
        let before = (state.requests, state.copies);
        // SAFETY: the producer is live and its first submission is still gated.
        let still_pending = unsafe { fence.GetCompletedValue() } < latest;
        let old = unsafe { (alias as *const u8).read_volatile() };
        let first_copy = state.first_copy.take();
        // SAFETY: a fresh direct list. The later GPU write reuses the same
        // graphics queue but has its own allocator while the first is busy.
        let allocator: ID3D12CommandAllocator = unsafe { device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }.unwrap();
        let later_list: ID3D12GraphicsCommandList = unsafe {
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
        }.unwrap();
        let later: ID3D12Fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();
        if let Some((first_copy, value)) = first_copy {
            // SAFETY: the resources remain live. Order the later writer after
            // the first copy and write a different value to both pages.
            unsafe {
                later_list.CopyBufferRegion(&buffer, 0, &upload, K64 as u64, K64 as u64);
                later_list.CopyBufferRegion(&buffer, K64 as u64, &upload, 0, K64 as u64);
                later_list.Close().unwrap();
                producer.queue.Wait(&first_copy, value).unwrap();
                producer.queue.ExecuteCommandLists(&[Some(later_list.cast().unwrap())]);
                producer.queue.Signal(&later, 1).unwrap();
            }
            state.writers[1] = Some((later.clone(), 1));
        }
        unsafe { gate.Signal(1) }.unwrap();
        let later_submitted = state.writers[1].is_some();
        drop(state);
        assert!(still_pending);
        assert!(later_submitted, "the later write was queued behind the first copy");
        assert_eq!(before, ([2, 0], 0));
        assert_eq!(old, 0x31);
        assert_eq!(first.join().unwrap(), 0xa7);
        assert_eq!(second.join().unwrap(), 0xa7);
        assert_eq!(demand.state.lock().unwrap().copies, 1);
        // SAFETY: the second page was untouched and its alias still holds the old value.
        assert_eq!(unsafe { ((alias + K64) as *const u8).read_volatile() }, 0x31);
        // SAFETY: a first CPU write faults and preserves the other GPU bytes
        // of the page before retrying the store.
        unsafe { ((view + K64 + 8) as *mut u8).write_volatile(0x2a) };
        worker.join().unwrap();
        assert_eq!(read(K64 + 7), 0xa7);
        assert_eq!(read(K64 + 8), 0x2a);
        assert_eq!(read(K64 + 9), 0xa7);
        assert_eq!(read(0), 0xa7, "the first CPU snapshot keeps its fenced version");
        let state = demand.state.lock().unwrap();
        assert_eq!(state.requests, [2, 1]);
        assert_eq!(state.copies, 2);
        eprintln!("two blocked reads shared one 64 KiB copy before the later GPU write; the untouched page copied the later value on its first CPU write");
    });
    producer.wait().unwrap();
}
