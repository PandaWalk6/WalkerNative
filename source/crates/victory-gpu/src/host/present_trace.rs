use std::fs::OpenOptions;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Mutex, OnceLock, RwLock, TryLockError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

struct Event {
    sequence: u64,
    guest_frame: u64,
    chain: usize,
    qpc: i64,
    result: i32,
}

#[derive(Default, Debug)]
struct Receipt {
    rows: u64,
    last: Option<(u64, u64)>,
}

pub(super) struct Recorder {
    tx: RwLock<Option<SyncSender<Event>>>,
    sequence: AtomicU64,
    receipt: Mutex<Receiver<io::Result<Receipt>>>,
}

static RECORDER: OnceLock<Option<Recorder>> = OnceLock::new();

pub(super) fn recorder() -> Option<&'static Recorder> {
    RECORDER
        .get_or_init(|| {
            let folder = std::env::var_os("VICTORY_PRESENT_TRACE_DIR").filter(|v| !v.is_empty())?;
            Recorder::start(folder.into()).ok()
        })
        .as_ref()
}

pub fn finish_present_trace() {
    let Some(Some(trace)) = RECORDER.get() else {
        return;
    };
    match trace.finish(Duration::from_secs(2)) {
        Ok((attempts, receipt)) => tracing::info!(
            "native present trace flushed: attempts={attempts} rows={} missing={} last_sequence={:?} last_guest_frame={:?}",
            receipt.rows,
            attempts.saturating_sub(receipt.rows),
            receipt.last.map(|r| r.0),
            receipt.last.map(|r| r.1)
        ),
        Err(error) => tracing::warn!("native present trace final flush unconfirmed: {error}"),
    }
}

impl Recorder {
    fn start(folder: PathBuf) -> io::Result<Self> {
        let (tx, rx) = sync_channel(4096);
        let (done, receipt) = sync_channel(1);
        std::thread::Builder::new()
            .name("native-present-trace".into())
            .spawn(move || {
                let result = write_trace(folder, rx);
                if let Err(error) = &result {
                    tracing::warn!("native present trace: {error}");
                }
                let _ = done.send(result);
            })?;
        Ok(Self {
            tx: RwLock::new(Some(tx)),
            receipt: Mutex::new(receipt),
            sequence: AtomicU64::new(0),
        })
    }

    pub(super) fn returned(&self, chain: usize, guest_frame: u64, result: i32) {
        let mut qpc = 0;
        unsafe { QueryPerformanceCounter(&mut qpc) };
        // Only shutdown takes the write lock. Presents after its cutoff are ignored.
        let Ok(guard) = self.tx.try_read() else {
            return;
        };
        let Some(tx) = guard.as_ref() else { return };
        let sequence = self.sequence.fetch_add(1, Ordering::Relaxed);
        let _ = tx.try_send(Event {
            sequence,
            guest_frame,
            chain,
            qpc,
            result,
        });
    }

    fn finish(&self, budget: Duration) -> io::Result<(u64, Receipt)> {
        let deadline = Instant::now() + budget;
        loop {
            match self.tx.try_write() {
                Ok(mut tx) => {
                    // The worker drains buffered events before observing disconnect.
                    tx.take();
                    break;
                }
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(1))
                }
                Err(_) => return Err(io::Error::other("could not close the native present queue")),
            }
        }
        let rx = self
            .receipt
            .try_lock()
            .map_err(|_| io::Error::other("final flush already in progress"))?;
        let receipt = rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|e| io::Error::other(format!("writer acknowledgement: {e}")))??;
        Ok((self.sequence.load(Ordering::Relaxed), receipt))
    }
}

fn write_trace(folder: PathBuf, rx: Receiver<Event>) -> io::Result<Receipt> {
    let mut frequency = 0;
    if unsafe { QueryPerformanceFrequency(&mut frequency) } == 0 || frequency <= 0 {
        return Err(io::Error::last_os_error());
    }
    std::fs::create_dir_all(&folder)?;
    let pid = std::process::id();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = folder.join(format!("native-present-{pid}-{stamp}.csv"));
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)?;
    tracing::info!("native present trace: {}", path.display());
    let mut out = BufWriter::new(file);
    writeln!(
        out,
        "ProcessID,SwapChainAddress,NativePresentSequence,GuestFrame,ReturnQPC,QPCFrequency,HResult"
    )?;
    out.flush()?;
    let period = Duration::from_millis(250);
    let mut last_flush = Instant::now();
    let mut receipt = Receipt::default();
    loop {
        match rx.recv_timeout(period.saturating_sub(last_flush.elapsed())) {
            Ok(e) => {
                writeln!(
                    out,
                    "{pid},0x{:x},{},{},{},{},0x{:08X}",
                    e.chain, e.sequence, e.guest_frame, e.qpc, frequency, e.result as u32
                )?;
                receipt.rows += 1;
                receipt.last = Some((e.sequence, e.guest_frame));
            }
            Err(RecvTimeoutError::Disconnected) => {
                out.flush()?;
                out.get_ref().sync_data()?;
                return Ok(receipt);
            }
            Err(RecvTimeoutError::Timeout) => (),
        }
        if last_flush.elapsed() >= period {
            out.flush()?;
            last_flush = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_receipt_matches_last_csv_row_before_periodic_flush() {
        let folder = tempfile::tempdir().unwrap();
        let trace = Recorder::start(folder.path().into()).unwrap();
        for frame in 500..520 {
            trace.returned(123, frame, 0);
        }
        let (attempts, receipt) = trace.finish(Duration::from_secs(2)).unwrap();
        assert_eq!(
            (attempts, receipt.rows, receipt.last),
            (20, 20, Some((19, 519)))
        );
        trace.returned(123, 520, 0);
        assert_eq!(trace.sequence.load(Ordering::Relaxed), 20);
        let path = std::fs::read_dir(folder.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let csv = std::fs::read_to_string(path).unwrap();
        assert_eq!(csv.lines().count(), 21);
        assert_eq!(csv.lines().last().unwrap().split(',').nth(2), Some("19"));
        assert_eq!(csv.lines().last().unwrap().split(',').nth(3), Some("519"));
    }

    #[test]
    fn missing_acknowledgement_times_out() {
        let (tx, _rx) = sync_channel(1);
        let (_done, receipt) = sync_channel(1);
        let trace = Recorder {
            tx: RwLock::new(Some(tx)),
            sequence: AtomicU64::new(0),
            receipt: Mutex::new(receipt),
        };
        assert!(trace.finish(Duration::ZERO).is_err());
    }
}
