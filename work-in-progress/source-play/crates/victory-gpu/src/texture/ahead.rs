//! First uploads of textures picked by index on a copy queue of their own
//! (`VICTORY_UPLOAD_AHEAD`): read, detiled and copied by threads of ours as
//! soon as the texture pass has made them, and the slots that wait for them
//! shown when the copy has run. Recorded into the pass's list, as every other
//! upload is, the copy ran with the frame that needs it, so a slot that shows
//! its texture only after its upload ([`crate::descriptor::host::show_after`])
//! was black or grey in that frame, and in the next.
//!
//! Only a texture that no list has used is taken: made in the last second,
//! in the common state, and never asked for an upload before
//! ([`crate::resource::HostTexture::ahead`]). It stays in the common state
//! (a copy queue's copies leave it there), from which the card's shaders read
//! it as any texture.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering::{AcqRel, Acquire, Relaxed, Release}};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use super::Staging;
use crate::object::This;
use crate::resource::HostTexture;

/// [`HostTexture::ahead`]: no upload was asked for yet; one is on its way
/// here; it has run; one was recorded into a list.
///
/// (U6) Who marks the staging buffer uploaded and clean (`uploaded`, `dirty`)
/// and notes what the host copy holds (`note_held`), by this state:
/// - [`NONE`], [`LISTED`], [`DONE`]: the lists (`super::upload_from`).
/// - [`PENDING`]: the upload on its way here; a list that comes waits for it
///   ([`listed`]), at most a second.
/// - [`LANDING`]: its completion, which marks now ([`finish`]); a list waits
///   until it is [`DONE`].
/// - [`TAKEN`]: the list that took the texture over (its wait timed out, or
///   it came after the asking and before the upload was on its way); the
///   upload's completion marks nothing and leaves it [`LISTED`].
///
/// A copy that did not run marks nothing either and leaves it [`LISTED`]: the
/// lists upload it. Nothing goes back to [`NONE`], and only `NONE -> PENDING`
/// asks for an upload, so a host copy has at most one upload ahead in its
/// life; a later one of the same title texture is for a new host copy (its own
/// serial and state), so a completion's state is always its own job's.
pub(crate) const NONE: u8 = 0;
const PENDING: u8 = 1;
const DONE: u8 = 2;
pub(crate) const LISTED: u8 = 3;
/// (U6) See above.
const TAKEN: u8 = 4;
/// (U6) See above.
const LANDING: u8 = 5;

/// Bytes of title memory on their way at most: past it uploads go into the
/// lists, as before.
const MOST: u64 = 96 << 20;
/// Bytes and textures of one submission at most.
const BATCH: (u64, usize) = (16 << 20, 64);

/// Whether it is on (`VICTORY_UPLOAD_AHEAD`; off).
pub(crate) fn on() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_UPLOAD_AHEAD") {
        return on;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_UPLOAD_AHEAD").is_some_and(|v| v != "0"))
}

/// An upload on its way.
pub(crate) struct Job {
    staging: Arc<Staging>,
    copy: Arc<HostTexture>,
    asked: std::time::Instant,
    /// What to do when it has run; `None`: it has.
    then: Mutex<Option<Vec<Box<dyn FnOnce() + Send>>>>,
}

impl Job {
    /// Calls `f` when the copy has run: now if it has.
    pub(crate) fn then(&self, f: impl FnOnce() + Send + 'static) {
        let mut then = self.then.lock().unwrap_or_else(|e| e.into_inner());
        match then.as_mut() {
            Some(then) => then.push(Box::new(f)),
            None => {
                drop(then);
                f();
            }
        }
    }
}

/// What a texture asked for here gets.
pub(crate) enum Taken {
    /// A job of its own, to be [`send`] once what follows it is added.
    New(Arc<Job>),
    /// One already on its way, or that has run.
    Known(Arc<Job>),
}

static QUEUE: (Mutex<VecDeque<Arc<Job>>>, Condvar) = (Mutex::new(VecDeque::new()), Condvar::new());
/// Those on their way, by host copy ([`HostTexture::serial`]).
static ON_THEIR_WAY: Mutex<Vec<(u64, Arc<Job>)>> = Mutex::new(Vec::new());
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
static LANDED: Condvar = Condvar::new();
static BYTES: AtomicU64 = AtomicU64::new(0);
/// Since the start: uploads, bytes, microseconds from the asking until the
/// copy had run, the longest; askings turned down; waits of lists.
static STATS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

/// (U6) Since the start, by index: lists' waits that timed out with the
/// upload still on its way; lists that took a texture over whose upload was
/// asked for and not on its way yet; completions after a take-over; copies
/// that did not run; drains that gave up with uploads still on their way.
/// In the line of [`finish`], and a warning at the first ones.
static OWN: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
const O_TIMED_OUT: usize = 0;
const O_GAP: usize = 1;
const O_STALE: usize = 2;
const O_FAILED: usize = 3;
const O_DRAIN: usize = 4;

/// (U6) Counts one of [`OWN`]: a warning at the first eight and then at each
/// power of two.
fn note(what: usize) {
    const SAID: [&str; 5] = [
        "uploads ahead: a list's wait timed out (1 s) with the upload still on its way; the list uploads the texture",
        "uploads ahead: a list came after the asking and before the upload was on its way; the list took the texture over and the upload was given up",
        "uploads ahead: a completion arrived after a list took its texture over; the list's marks of the staging buffer were left as they were",
        "uploads ahead: a copy did not run; its texture was not recorded as uploaded, the lists upload it",
        "uploads ahead: a bake's wait gave up after 2 s with uploads still on their way",
    ];
    let n = OWN[what].fetch_add(1, Relaxed) + 1;
    if n <= 8 || n.is_power_of_two() {
        tracing::warn!(n, "{}", SAID[what]);
    }
}

/// (U6) Whether an upload of a host copy in `state` is on its way here (its
/// copy may not have run yet, or its completion is marking).
fn moving(state: u8) -> bool {
    matches!(state, PENDING | TAKEN | LANDING)
}

/// (U6) Whether an upload of `copy` is on its way here.
pub(crate) fn on_its_way(copy: &HostTexture) -> bool {
    moving(copy.ahead.load(Relaxed))
}

/// Takes the first upload of `resource`'s levels from `first` on, `there` of
/// whose bytes are mapped (`u64::MAX`: not known). `None`: the list's.
pub(crate) fn take(resource: This, first: u32, there: u64) -> Option<Taken> {
    if on() { claim(resource, first, there) } else { None }
}

fn claim(resource: This, first: u32, there: u64) -> Option<Taken> {
    workers()?;
    let turned_down = || {
        STATS[4].fetch_add(1, Relaxed);
        None
    };
    let copy = crate::resource::host_copy(resource)?;
    // (U6) Also one a list took over, or whose completion marks now: as before, when those were `PENDING`.
    if on_its_way(&copy) {
        let way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
        return way.iter().find(|(serial, _)| *serial == copy.serial).map(|(_, job)| Taken::Known(job.clone()));
    }
    let most = if crate::residency::limited_host_ram() { 32 << 20 } else { MOST };
    if !crate::residency::allow_staging_growth(false)
        || BYTES.load(Relaxed) >= most
        || copy.flags() & 0x7 != 0
        || copy.state.load(Relaxed) != 0
        || copy.grown.load(Relaxed)
        || copy.tiled.is_some()
        || copy.holds.lock().unwrap_or_else(|e| e.into_inner()).is_some()
        || !crate::pool::fresh(&copy.texture)
        || super::host_wrote(resource as usize)
        || crate::resource::alias_of(resource).is_some()
    {
        return turned_down();
    }
    if copy.ahead.compare_exchange(NONE, PENDING, Relaxed, Relaxed).is_err() {
        return turned_down();
    }
    super::PICKING.set(Some(there));
    let staging = super::staging(resource, &copy, first);
    super::PICKING.set(None);
    let Some(staging) = staging.filter(|s| {
        !s.on_demand && s.first == s.level0 && !s.uploaded.load(Relaxed) && s.once.load(Relaxed)
    }) else {
        copy.ahead.store(LISTED, Relaxed);
        return turned_down();
    };
    if super::no_wait() && super::fill_unlocked() {
        staging.expected.store(if there == u64::MAX { super::mapped_bytes(staging.memory, staging.read) } else { there }, Relaxed);
    }
    let job = Arc::new(Job { staging, copy, asked: std::time::Instant::now(), then: Mutex::new(Some(Vec::new())) });
    {
        let mut way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
        // (U6) A list came since the asking above, found nothing on its way to wait for and took the texture over
        // ([`listed`], under this lock): the upload is the list's.
        if !registered(&job.copy.ahead) {
            return turned_down();
        }
        BYTES.fetch_add(job.staging.read as u64, Relaxed);
        way.push((job.copy.serial, job.clone()));
        IN_FLIGHT.store(way.len(), std::sync::atomic::Ordering::Release);
    }
    Some(Taken::New(job))
}

/// Sends a job of [`take`] on its way.
pub(crate) fn send(job: &Arc<Job>) {
    QUEUE.0.lock().unwrap_or_else(|e| e.into_inner()).push_back(job.clone());
    QUEUE.1.notify_one();
}

/// Waits until every upload currently on its way here has finished copying
/// and run its completion callbacks (queuing slot flips into `FLIPS`).
/// Returns how many jobs were waited for.
pub(crate) fn drain() -> usize {
    if IN_FLIGHT.load(std::sync::atomic::Ordering::Acquire) == 0 {
        return 0;
    }
    let mut way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
    let waiting = way.len();
    let started = std::time::Instant::now();
    while !way.is_empty() && started.elapsed().as_millis() < 2000 {
        way = LANDED
            .wait_timeout(way, std::time::Duration::from_millis(50))
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
    // (U6) Their slots are flipped when they land, after the bake that wanted them.
    if !way.is_empty() {
        note(O_DRAIN);
    }
    waiting
}

/// A list is about to record an upload into `copy`: one on its way here runs
/// first, and no other is taken after it.
///
/// (U6) If it is still on its way after a second, or was asked for and is not
/// on its way yet, the list takes the texture over ([`TAKEN`]): the upload's
/// completion then leaves the staging buffer's marks to the list.
pub(crate) fn listed(copy: &HostTexture) {
    wait_or_take(&copy.ahead, copy.serial);
}

/// [`listed`] of a host copy's state and serial.
fn wait_or_take(ahead: &AtomicU8, serial: u64) {
    if !matches!(ahead.compare_exchange(NONE, LISTED, Acquire, Acquire), Err(state) if moving(state)) {
        return;
    }
    STATS[5].fetch_add(1, Relaxed);
    // (Engineer D2, `VICTORY_TEX_AHEAD_SPLIT`) Counted when the texture pass's own thread waits here.
    crate::tex_ahead::sub_count(crate::tex_ahead::O_LISTED_WAIT, 1);
    let mut way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
    let started = std::time::Instant::now();
    let mut timed_out = false;
    while way.iter().any(|(s, _)| *s == serial) {
        if started.elapsed().as_millis() >= 1000 {
            timed_out = true;
            break;
        }
        way = LANDED.wait_timeout(way, std::time::Duration::from_millis(50)).unwrap_or_else(|e| e.into_inner()).0;
    }
    // (U6) Under the lock `claim` registers its job under. One whose copy has run and whose completion marks now
    // is waited for a moment longer (the marks take no lock a list here holds).
    loop {
        match take_over(ahead) {
            Ok(()) => {
                if !timed_out {
                    note(O_GAP);
                }
                break;
            }
            Err(LANDING) if started.elapsed().as_millis() < 2000 => {
                way = LANDED
                    .wait_timeout(way, std::time::Duration::from_millis(50))
                    .unwrap_or_else(|e| e.into_inner())
                    .0;
            }
            Err(_) => break,
        }
    }
    drop(way);
    if timed_out {
        note(O_TIMED_OUT);
    }
}

/// (U6) A list takes the texture over from an upload on its way ([`PENDING`]
/// to [`TAKEN`]), with `ON_THEIR_WAY` locked. `Err`: the state it found
/// instead.
fn take_over(ahead: &AtomicU8) -> Result<(), u8> {
    ahead.compare_exchange(PENDING, TAKEN, Acquire, Acquire).map(|_| ())
}

/// (U6) With `ON_THEIR_WAY` locked: whether a job that was just asked for may
/// go on its way. Not if a list took its texture over meanwhile, which is then
/// the lists' ([`LISTED`]).
fn registered(ahead: &AtomicU8) -> bool {
    if ahead.load(Acquire) == PENDING {
        return true;
    }
    let _ = ahead.compare_exchange(TAKEN, LISTED, Relaxed, Relaxed);
    false
}

/// (U6) A finished job's completion, by the state of its host copy: whether
/// it marks the staging buffer uploaded and notes what the host copy holds
/// (its copy ran, `ran`, and no list took the texture over: [`LANDING`], to
/// be [`landed`]). If not, the texture is the lists' ([`LISTED`]), and a
/// completion after a take-over or of a copy that did not run is counted.
fn landing(ahead: &AtomicU8, ran: bool) -> bool {
    if ran && ahead.compare_exchange(PENDING, LANDING, Acquire, Acquire).is_ok() {
        return true;
    }
    let mut was = ahead.load(Acquire);
    while was == PENDING || was == TAKEN {
        match ahead.compare_exchange(was, LISTED, AcqRel, Acquire) {
            Ok(_) => break,
            Err(now) => was = now,
        }
    }
    if was == TAKEN {
        note(O_STALE);
    }
    if !ran {
        note(O_FAILED);
    }
    false
}

/// (U6) The marks of a [`landing`] completion are made.
fn landed(ahead: &AtomicU8) {
    ahead.store(DONE, Release);
}

/// (U6) A finished job's completion: `mark` (the staging buffer uploaded and
/// clean, what the host copy holds noted) only if it owns its texture
/// ([`landing`]). Whether it did.
fn land(ahead: &AtomicU8, ran: bool, mark: impl FnOnce()) -> bool {
    if !landing(ahead, ran) {
        return false;
    }
    mark();
    landed(ahead);
    true
}

/// (U6) Takes the finished jobs `done` out of `way`: each by itself, not by
/// its host copy's serial.
fn forget<T>(way: &mut Vec<(u64, Arc<T>)>, done: &[Arc<T>]) {
    way.retain(|(_, job)| !done.iter().any(|d| Arc::ptr_eq(d, job)));
}

/// (Warped planes) A list is about to record a host copy into `copy` (the bake's compressed tiles into a
/// character's texture, `crate::list` copy): an upload of title memory on its way here could land on the card
/// after that copy has run and overwrite it, so it lands first ([`listed`]), and none is taken after it.
pub(crate) fn copied_into(copy: &HostTexture) {
    if on_its_way(copy) {
        let n = STATS_COPIED_INTO.fetch_add(1, Relaxed) + 1;
        if n <= 8 || n.is_power_of_two() {
            tracing::info!(waits = n, "a host copy into a texture waits for its upload ahead to land first");
        }
    }
    listed(copy);
}

/// (Warped planes) Host copies [`copied_into`] found an upload ahead on its way for.
static STATS_COPIED_INTO: AtomicU64 = AtomicU64::new(0);

/// The copy queue and its threads, made on first use.
fn workers() -> Option<&'static ID3D12CommandQueue> {
    /// Free-threaded.
    struct Queue(ID3D12CommandQueue);
    // SAFETY: a command queue is free-threaded.
    unsafe impl Send for Queue {}
    // SAFETY: as above.
    unsafe impl Sync for Queue {}
    static WORKERS: OnceLock<Option<Queue>> = OnceLock::new();
    WORKERS
        .get_or_init(|| {
            let host = crate::host::host()?;
            // SAFETY: plain object creation.
            let queue: ID3D12CommandQueue = unsafe {
                host.device
                    .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                        Type: D3D12_COMMAND_LIST_TYPE_COPY,
                        ..Default::default()
                    })
                    .ok()?
            };
            for n in 0..2 {
                let worker = Worker::new(&host.device, queue.clone()).ok()?;
                std::thread::Builder::new().name(format!("uploads ahead {n}")).spawn(move || worker.work()).ok()?;
            }
            Some(Queue(queue))
        })
        .as_ref()
        .map(|q| &q.0)
}

struct Worker {
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
}

// SAFETY: a worker's objects are its thread's own; the queue is free-threaded.
unsafe impl Send for Worker {}

impl Worker {
    fn new(device: &ID3D12Device, queue: ID3D12CommandQueue) -> windows::core::Result<Worker> {
        // SAFETY: plain object creation.
        unsafe {
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COPY)?;
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_COPY, &allocator, None)?;
            list.Close()?;
            Ok(Worker { queue, allocator, list, fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)? })
        }
    }

    fn work(self) {
        let mut value = 0;
        loop {
            let mut jobs = Vec::new();
            {
                let mut queue = QUEUE.0.lock().unwrap_or_else(|e| e.into_inner());
                while queue.is_empty() {
                    queue = QUEUE.1.wait(queue).unwrap_or_else(|e| e.into_inner());
                }
                let mut bytes = 0;
                while bytes < BATCH.0 && jobs.len() < BATCH.1
                    && let Some(job) = queue.pop_front()
                {
                    bytes += job.staging.read as u64;
                    jobs.push(job);
                }
            }
            value += 1;
            // (U6) Not recorded as uploaded if not.
            let ran = match self.copy(&jobs, value) {
                Ok(()) => true,
                Err(e) => {
                    tracing::warn!(error = %e, "uploads ahead did not run");
                    false
                }
            };
            finish(jobs, ran);
        }
    }

    fn copy(&self, jobs: &[Arc<Job>], value: u64) -> windows::core::Result<()> {
        for job in jobs {
            job.staging.refresh();
        }
        // SAFETY: this worker's allocator and list, whose last submission has
        // run; the jobs hold what the list names until after the wait.
        unsafe {
            self.allocator.Reset()?;
            self.list.Reset(&self.allocator, None)?;
            for job in jobs {
                job.record(&self.list);
            }
            self.list.Close()?;
            // (Fox V, `VICTORY_PAGE_POOL`) Copies on pages have their tiles
            // mapped on the host's queue: this queue waits for that first.
            crate::pool::pages_ready(&self.queue);
            self.queue.ExecuteCommandLists(&[Some(self.list.cast()?)]);
            self.queue.Signal(&self.fence, value)?;
            // (Without an event: this waits.)
            self.fence.SetEventOnCompletion(value, windows::Win32::Foundation::HANDLE::default())?;
        }
        Ok(())
    }
}

impl Job {
    /// # Safety
    /// `list` is an open copy list, and the job lives until it has run.
    unsafe fn record(&self, list: &ID3D12GraphicsCommandList) {
        let (s, texture) = (&self.staging, &self.copy.texture);
        for (i, footprint) in s.footprints.iter().enumerate() {
            let to = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrowed pointer the location never releases.
                pResource: unsafe { std::mem::transmute_copy(texture) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: s.first - s.level0 + i as u32 },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above.
                pResource: unsafe { std::mem::transmute_copy(&s.buffer) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: s.base + footprint.Offset, ..*footprint },
                },
            };
            // SAFETY: the caller's.
            unsafe { list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
        }
    }
}

/// The jobs' copies have run (`ran`; not: they were not submitted, or the
/// wait for them failed).
fn finish(jobs: Vec<Arc<Job>>, ran: bool) {
    for job in &jobs {
        // (U6) Only a completion that still owns its texture marks it: not one a list took over (whose marks may
        // stand for newer bytes than this copy brought), and not one whose copy did not run.
        land(&job.copy.ahead, ran, || {
            job.staging.uploaded.store(true, Relaxed);
            job.staging.dirty.store(false, Relaxed);
            job.staging.note_held();
        });
        BYTES.fetch_sub(job.staging.read as u64, Relaxed);
    }
    for job in &jobs {
        let us = job.asked.elapsed().as_micros() as u64;
        let n = STATS[0].fetch_add(1, Relaxed) + 1;
        let bytes = STATS[1].fetch_add(job.staging.read as u64, Relaxed) + job.staging.read as u64;
        let all = STATS[2].fetch_add(us, Relaxed) + us;
        let most = STATS[3].fetch_max(us, Relaxed).max(us);
        if n == 1 || n.is_multiple_of(5000) {
            tracing::info!(
                "textures uploaded ahead of the lists (VICTORY_UPLOAD_AHEAD=1), since the start: {n}, {} MB, {:.1} ms from the asking until they were there, the longest {:.0}; {} turned down, {} waited for by lists; ownership: {} list waits timed out, {} taken over before on their way, {} completions after a take-over, {} copies that did not run, {} drains given up",
                bytes >> 20,
                all as f64 / n as f64 / 1e3,
                most as f64 / 1e3,
                STATS[4].load(Relaxed),
                STATS[5].load(Relaxed),
                OWN[O_TIMED_OUT].load(Relaxed),
                OWN[O_GAP].load(Relaxed),
                OWN[O_STALE].load(Relaxed),
                OWN[O_FAILED].load(Relaxed),
                OWN[O_DRAIN].load(Relaxed)
            );
        }
        let then = job.then.lock().unwrap_or_else(|e| e.into_inner()).take();
        for f in then.into_iter().flatten() {
            f();
        }
    }
    // Remove from `ON_THEIR_WAY` only after `job.then` callbacks have queued
    // their `FLIPS` entries so `drain()` observes every flip ready to apply.
    {
        let mut way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
        forget(&mut way, &jobs);
        IN_FLIGHT.store(way.len(), std::sync::atomic::Ordering::Release);
        LANDED.notify_all();
    }
    crate::descriptor::host::flip_now();
}

/// Whether `resource`'s host copy was filled here: no list still brings what
/// it shows.
pub(crate) fn there(resource: This) -> bool {
    crate::resource::made_copy(resource).is_some_and(|copy| copy.ahead.load(Relaxed) == DONE)
}

/// The state of [`HostTexture::ahead`] of a new host copy.
pub(crate) fn fresh() -> AtomicU8 {
    AtomicU8::new(NONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (U6) The tests here one at a time: they share the jobs on their way
    /// (`drain` counts them all) and the counters.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    fn alone() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The texels of a placed texture arrive by the copy queue, all levels of
    /// them, and what waits for them is called then; a second asking finds the
    /// first on its way, and a later one is the list's.
    #[test]
    fn a_placed_texture_is_filled_ahead_of_the_lists() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        let _alone = alone();
        let Some(host) = crate::host::host() else { return };
        // 256x256 BC7, nine levels.
        let desc = [3u32, 0, 0, 0, 256, 0, 256, 0x9_0001, 98, 1, 0, 0x105, 0, 0];
        let whole = crate::resource::placed_bytes(&desc).unwrap() as usize;
        // SAFETY: memory of our own that stays.
        let at = unsafe { VirtualAlloc(std::ptr::null(), whole, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) }.cast::<u8>();
        // SAFETY: as above.
        unsafe { (0..whole).for_each(|i| at.add(i).write((i * 13 + i / 509) as u8)) };
        let texture = crate::resource::texture_at(at as u64, &desc).unwrap();
        crate::resource::want_level(texture, 0);
        let copy = crate::resource::host_copy(texture).unwrap();
        if !crate::pool::fresh(&copy.texture) {
            return;
        }
        assert!(!there(texture));
        let Some(Taken::New(job)) = claim(texture, 0, u64::MAX) else { panic!("not taken") };
        let (told, heard) = std::sync::mpsc::channel();
        let also = told.clone();
        let Some(Taken::Known(same)) = claim(texture, 0, u64::MAX) else { panic!("not known") };
        assert!(Arc::ptr_eq(&job, &same));
        job.then(move || told.send(1).unwrap());
        same.then(move || also.send(2).unwrap());
        send(&job);
        let wait = std::time::Duration::from_secs(20);
        assert_eq!((heard.recv_timeout(wait), heard.recv_timeout(wait)), (Ok(1), Ok(2)));
        assert!(there(texture) && claim(texture, 0, u64::MAX).is_none());
        // Level 0 as the card has it, and as the layout says.
        let layout = crate::resource::texture_memory(texture)
            .and_then(|(_, d)| crate::resource::texture_layout(&d).map(|t| t.planes[0].layout.clone()))
            .unwrap();
        let (pitch, rows) = (1024usize, 64usize);
        let mut expected = vec![0u8; pitch * rows];
        // SAFETY: the memory above.
        let tiled = unsafe { std::slice::from_raw_parts(at, whole) };
        layout.detile(tiled, 0, 0, &mut expected, pitch, pitch * rows).unwrap();
        let back = host.read_back_buffer((pitch * rows) as u64).unwrap();
        let list = host.new_list().unwrap();
        list.close();
        list.reset();
        let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: 0,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT(98),
                Width: 256,
                Height: 256,
                Depth: 1,
                RowPitch: pitch as u32,
            },
        };
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(&back) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(&copy.texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        // SAFETY: an open list, live resources; the mapping spans the buffer.
        unsafe {
            list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            list.close();
            host.execute(&[&list]);
            let mut data = std::ptr::null_mut();
            back.Map(0, None, Some(&mut data)).unwrap();
            let seen = std::slice::from_raw_parts(data.cast::<u8>(), pitch * rows);
            assert!(seen == expected.as_slice(), "level 0's blocks");
            back.Unmap(0, None);
        }
    }

    #[test]
    fn drain_waits_until_then_callbacks_have_run() {
        use std::sync::atomic::AtomicBool;
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        let _alone = alone();
        let Some(_host) = crate::host::host() else { return };
        let desc = [3u32, 0, 0, 0, 128, 0, 128, 0x8_0001, 98, 1, 0, 0x105, 0, 0];
        let whole = crate::resource::placed_bytes(&desc).unwrap() as usize;
        // SAFETY: memory of our own that stays for the test.
        let at = unsafe { VirtualAlloc(std::ptr::null(), whole, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) }.cast::<u8>();
        // SAFETY: as above.
        unsafe { std::ptr::write_bytes(at, 0x5a, whole) };
        let texture = crate::resource::texture_at(at as u64, &desc).unwrap();
        crate::resource::want_level(texture, 0);
        let copy = crate::resource::host_copy(texture).unwrap();
        if !crate::pool::fresh(&copy.texture) {
            return;
        }
        let Some(Taken::New(job)) = claim(texture, 0, u64::MAX) else { panic!("not taken") };
        let ran = Arc::new(AtomicBool::new(false));
        let flag = ran.clone();
        job.then(move || flag.store(true, std::sync::atomic::Ordering::Release));
        send(&job);
        assert!(drain() >= 1);
        assert!(ran.load(std::sync::atomic::Ordering::Acquire), "job.then callback must run before drain() returns");
        assert_eq!(drain(), 0);
    }

    // (U6) Who marks a texture's staging buffer when its upload ahead finishes. The first six without a device: the
    // states and the completion's marks as `finish` makes them (`land`), on a stand-in for the staging buffer.

    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    /// What a completion marks, as a staging buffer has it: uploaded, dirty,
    /// and how many times what the host copy holds was noted.
    struct Marks(AtomicBool, AtomicBool, AtomicU64);

    impl Marks {
        /// As a staging buffer is made: not uploaded, due.
        fn due() -> Marks {
            Marks(AtomicBool::new(false), AtomicBool::new(true), AtomicU64::new(0))
        }

        /// What [`finish`] marks.
        fn mark(&self) {
            self.0.store(true, Relaxed);
            self.1.store(false, Relaxed);
            self.2.fetch_add(1, Relaxed);
        }

        fn get(&self) -> (bool, bool, u64) {
            (self.0.load(Relaxed), self.1.load(Relaxed), self.2.load(Relaxed))
        }
    }

    /// A serial no host copy has: nothing of it is on its way.
    const NO_COPY: u64 = u64::MAX - 0x55;

    fn owned() -> [u64; 5] {
        std::array::from_fn(|i| OWN[i].load(Relaxed))
    }

    /// [`registered`], as `claim` asks it.
    fn registers(ahead: &AtomicU8) -> bool {
        let _way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
        registered(ahead)
    }

    /// A completion that still owns its texture marks it, and no list takes it
    /// over while it marks; a list after it neither waits nor takes it over.
    #[test]
    fn a_completion_that_owns_its_texture_marks_it() {
        let _alone = alone();
        let before = owned();
        let (ahead, marks) = (fresh(), Marks::due());
        assert!(ahead.compare_exchange(NONE, PENDING, Relaxed, Relaxed).is_ok(), "the asking");
        assert!(registers(&ahead));
        assert!(land(&ahead, true, || {
            assert_eq!(ahead.load(Relaxed), LANDING);
            assert_eq!(take_over(&ahead), Err(LANDING), "no take-over while it marks");
            marks.mark();
        }));
        assert_eq!(ahead.load(Relaxed), DONE);
        assert_eq!(marks.get(), (true, false, 1));
        let started = Instant::now();
        wait_or_take(&ahead, NO_COPY);
        assert!(started.elapsed() < Duration::from_millis(500));
        assert_eq!(ahead.load(Relaxed), DONE);
        assert_eq!(owned(), before, "nothing counted");
    }

    /// A list's wait timed out and it took the texture over, recorded its own
    /// upload (marked uploaded at its submission), and a refresh since found
    /// the memory changed (due again). The old upload's completion arrives
    /// then: it leaves those marks be and notes nothing held, and the texture
    /// is the lists' for good.
    #[test]
    fn a_completion_after_a_take_over_marks_nothing() {
        let _alone = alone();
        let before = owned();
        let (ahead, marks) = (AtomicU8::new(PENDING), Marks::due());
        {
            let _way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
            assert_eq!(take_over(&ahead), Ok(()));
        }
        assert_eq!(ahead.load(Relaxed), TAKEN);
        assert!(moving(TAKEN), "still on its way: lists wait for it, pages are not moved under it");
        marks.0.store(true, Relaxed);
        marks.1.store(true, Relaxed);
        assert!(!land(&ahead, true, || marks.mark()));
        assert_eq!(marks.get(), (true, true, 0), "the newer bytes stay due");
        assert_eq!(ahead.load(Relaxed), LISTED);
        let after = owned();
        assert_eq!((after[O_STALE], after[O_FAILED]), (before[O_STALE] + 1, before[O_FAILED]));
        assert!(ahead.compare_exchange(NONE, PENDING, Relaxed, Relaxed).is_err(), "no other upload ahead of it");
        let started = Instant::now();
        wait_or_take(&ahead, NO_COPY);
        assert!(started.elapsed() < Duration::from_millis(500));
        assert_eq!(ahead.load(Relaxed), LISTED);
    }

    /// A copy that did not run is never recorded as uploaded, whether a list
    /// took its texture over or not: the lists upload it.
    #[test]
    fn a_copy_that_did_not_run_marks_nothing() {
        let _alone = alone();
        let before = owned();
        let marks = Marks::due();
        let ahead = AtomicU8::new(PENDING);
        assert!(!land(&ahead, false, || marks.mark()));
        assert_eq!(marks.get(), (false, true, 0));
        assert_eq!(ahead.load(Relaxed), LISTED);
        let taken = AtomicU8::new(PENDING);
        assert_eq!(take_over(&taken), Ok(()));
        assert!(!land(&taken, false, || marks.mark()));
        assert_eq!(marks.get(), (false, true, 0));
        assert_eq!(taken.load(Relaxed), LISTED);
        let after = owned();
        assert_eq!((after[O_FAILED], after[O_STALE]), (before[O_FAILED] + 2, before[O_STALE] + 1));
    }

    /// A list took a texture over; its host copy was then made again and the
    /// new one's upload asked for (here, the worst case, on the same staging
    /// buffer and under the same serial among those on their way); then the
    /// OLD upload's completion arrives. It marks nothing, leaves the new one's
    /// state alone and takes only itself out of those on their way; the new
    /// one's completion marks.
    #[test]
    fn an_old_completion_after_a_take_over_and_a_new_job() {
        let _alone = alone();
        let before = owned();
        let marks = Marks::due();
        let (old, old_job, new_job) = (AtomicU8::new(PENDING), Arc::new(1u8), Arc::new(2u8));
        let mut way = vec![(7u64, old_job.clone())];
        assert_eq!(take_over(&old), Ok(()));
        assert!(old.compare_exchange(NONE, PENDING, Relaxed, Relaxed).is_err(), "never a second job of a host copy");
        let new = fresh();
        assert!(new.compare_exchange(NONE, PENDING, Relaxed, Relaxed).is_ok());
        assert!(registers(&new));
        way.push((7, new_job.clone()));
        assert!(!land(&old, true, || marks.mark()));
        forget(&mut way, std::slice::from_ref(&old_job));
        assert_eq!(marks.get(), (false, true, 0));
        assert_eq!((old.load(Relaxed), new.load(Relaxed)), (LISTED, PENDING));
        assert!(way.len() == 1 && Arc::ptr_eq(&way[0].1, &new_job), "the new one is still on its way");
        assert!(land(&new, true, || marks.mark()));
        forget(&mut way, std::slice::from_ref(&new_job));
        assert!(way.is_empty());
        assert_eq!(marks.get(), (true, false, 1));
        assert_eq!(new.load(Relaxed), DONE);
        assert_eq!(owned()[O_STALE], before[O_STALE] + 1);
    }

    /// A list that comes after the asking and before the job is on its way
    /// finds nothing to wait for: it takes the texture over at once, and the
    /// asking, registering after it, gives the upload up.
    #[test]
    fn a_list_between_the_asking_and_the_registering_takes_over() {
        let _alone = alone();
        let before = owned();
        let ahead = fresh();
        assert!(ahead.compare_exchange(NONE, PENDING, Relaxed, Relaxed).is_ok(), "the asking");
        let started = Instant::now();
        wait_or_take(&ahead, NO_COPY);
        assert!(started.elapsed() < Duration::from_millis(500), "no wait for what is not on its way");
        assert_eq!(ahead.load(Relaxed), TAKEN);
        assert!(!registers(&ahead));
        assert_eq!(ahead.load(Relaxed), LISTED);
        let after = owned();
        assert_eq!((after[O_GAP], after[O_TIMED_OUT]), (before[O_GAP] + 1, before[O_TIMED_OUT]));
    }

    /// A list that finds a completion marking waits until it is done, and
    /// takes nothing over.
    #[test]
    fn a_list_waits_for_a_completion_that_marks() {
        let _alone = alone();
        let before = owned();
        let ahead = Arc::new(AtomicU8::new(LANDING));
        let marking = ahead.clone();
        let done = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            landed(&marking);
            LANDED.notify_all();
        });
        let started = Instant::now();
        wait_or_take(&ahead, NO_COPY);
        let waited = started.elapsed();
        done.join().unwrap();
        assert!(waited >= Duration::from_millis(100) && waited < Duration::from_millis(1500), "{waited:?}");
        assert_eq!(ahead.load(Relaxed), DONE);
        assert_eq!(owned(), before);
    }

    /// A placed 128x128 BC7 texture of eight levels in memory of our own
    /// filled with `byte`, its host copy, if that is one an upload ahead may
    /// fill.
    fn placed(byte: u8) -> Option<(This, Arc<HostTexture>)> {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        crate::host::host()?;
        let desc = [3u32, 0, 0, 0, 128, 0, 128, 0x8_0001, 98, 1, 0, 0x105, 0, 0];
        let whole = crate::resource::placed_bytes(&desc).unwrap() as usize;
        // SAFETY: memory of our own that stays.
        let at = unsafe { VirtualAlloc(std::ptr::null(), whole, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) }.cast::<u8>();
        // SAFETY: as above.
        unsafe { std::ptr::write_bytes(at, byte, whole) };
        let texture = crate::resource::texture_at(at as u64, &desc).unwrap();
        crate::resource::want_level(texture, 0);
        let copy = crate::resource::host_copy(texture).unwrap();
        crate::pool::fresh(&copy.texture).then_some((texture, copy))
    }

    /// With a device: a list's wait for an upload ahead times out (the job is
    /// held back here), the list takes the texture over and marks it due again;
    /// then the old upload runs on the copy queue and its completion arrives.
    /// The marks stay the list's, the host copy is not said to hold anything,
    /// the texture is the lists', and no other upload ahead is taken for it.
    #[test]
    fn a_late_completion_leaves_the_lists_marks_be() {
        let _alone = alone();
        let Some((texture, copy)) = placed(0x3c) else { return };
        let Some(Taken::New(job)) = claim(texture, 0, u64::MAX) else { panic!("not taken") };
        let before = owned();
        let started = Instant::now();
        listed(&copy);
        assert!(started.elapsed() >= Duration::from_millis(1000), "the list waited its second");
        assert_eq!(copy.ahead.load(Relaxed), TAKEN);
        job.staging.uploaded.store(true, Relaxed);
        job.staging.dirty.store(true, Relaxed);
        let (told, heard) = std::sync::mpsc::channel();
        job.then(move || told.send(()).unwrap());
        send(&job);
        heard.recv_timeout(Duration::from_secs(20)).expect("the old upload's completion");
        assert!(job.staging.dirty.load(Relaxed), "the newer bytes stay due");
        assert!(job.staging.uploaded.load(Relaxed));
        assert!(copy.holds.lock().unwrap_or_else(|e| e.into_inner()).is_none(), "nothing noted as held");
        assert_eq!(copy.ahead.load(Relaxed), LISTED);
        assert!(!there(texture));
        drain();
        assert!(claim(texture, 0, u64::MAX).is_none(), "no other upload ahead");
        let after = owned();
        assert_eq!((after[O_TIMED_OUT], after[O_STALE]), (before[O_TIMED_OUT] + 1, before[O_STALE] + 1));
    }

    /// With a device: an upload whose copy never ran (as when the worker's
    /// submission fails) is waited for by a bake's drain until it gives up,
    /// then finished: its waiters are called and it leaves those on their way,
    /// but its texture is not recorded as uploaded nor its contents as held,
    /// and the lists upload it without waiting.
    #[test]
    fn a_copy_that_did_not_run_is_not_recorded_as_uploaded() {
        let _alone = alone();
        let Some((texture, copy)) = placed(0xa7) else { return };
        let Some(Taken::New(job)) = claim(texture, 0, u64::MAX) else { panic!("not taken") };
        let before = owned();
        let called = Arc::new(AtomicBool::new(false));
        let flag = called.clone();
        job.then(move || flag.store(true, Release));
        assert_eq!(drain(), 1);
        assert!(owned()[O_DRAIN] > before[O_DRAIN], "the drain gave up");
        finish(vec![job.clone()], false);
        assert!(called.load(Acquire), "its waiters are called");
        assert!(!job.staging.uploaded.load(Relaxed));
        assert!(copy.holds.lock().unwrap_or_else(|e| e.into_inner()).is_none());
        assert_eq!(copy.ahead.load(Relaxed), LISTED);
        assert!(!there(texture));
        assert_eq!(drain(), 0, "no longer on its way");
        let started = Instant::now();
        listed(&copy);
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(claim(texture, 0, u64::MAX).is_none());
        assert_eq!(owned()[O_FAILED], before[O_FAILED] + 1);
    }
}
