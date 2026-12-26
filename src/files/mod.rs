//! Opening lifecycle. Provisional browsing and early editing remain separate
//! from the immutable, verified production document.
mod pending;
mod viewport;

pub use pending::{EarlyCommandOutcome, EarlyEdits, EarlyError, EarlyOutcome, MAX_EARLY_ACTIONS};

use crate::text::{Result, SnapshotProgress, SourceStamp, TextBuffer, TextError};
use std::{
    collections::VecDeque,
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread,
    time::Duration,
};
use viewport::{RawLineIndex, Reader};

const QUEUE: usize = 2048;

#[derive(Clone, Copy, Debug)]
pub enum Motion {
    Scroll(i64),
    /// Seek by source byte, aligning to a physical line. An exact line
    /// number may not be available until the full index is prepared.
    Jump(u64),
}

#[derive(Debug)]
pub struct Row {
    start: u64,
    bytes: Vec<u8>,
    complete: bool,
}
impl Row {
    pub fn start(&self) -> u64 {
        self.start
    }
    /// May include LF/CRLF and, if clipped, a partial UTF-8 character.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn is_complete(&self) -> bool {
        self.complete
    }
}

#[derive(Debug)]
pub struct Frame {
    opening: u64,
    source_len: u64,
    request: u64,
    anchor: u64,
    known_line: Option<u64>,
    total_lines: Option<u64>,
    rows: Vec<Row>,
    truncated: bool,
}
impl Frame {
    pub fn request(&self) -> u64 {
        self.request
    }
    pub fn anchor(&self) -> u64 {
        self.anchor
    }
    pub fn known_line(&self) -> Option<u64> {
        self.known_line
    }
    pub fn total_lines(&self) -> Option<u64> { self.total_lines }
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
    /// A physical-line scan hit its bounded I/O budget.
    pub fn is_truncated(&self) -> bool {
        self.truncated
    }
}

/// A verified immutable snapshot, tied to the opening that supplied frames.
/// It deliberately cannot be constructed from an arbitrary TextBuffer.
#[derive(Clone)]
pub struct Prepared {
    opening: u64,
    source: Arc<SourceStamp>,
    text: TextBuffer,
}
impl Prepared {
    pub fn text(&self) -> &TextBuffer {
        &self.text
    }

    pub fn source_stamp(&self) -> Arc<SourceStamp> {
        self.source.clone()
    }
}

type FrameResult = (u64, Result<Frame>);

#[derive(Default)]
struct Shared {
    latest: AtomicU64,
    completed: AtomicU64,
    copied: AtomicU64,
    total: AtomicU64,
    cancelled: AtomicBool,
    invalid: AtomicBool,
    frame: Mutex<Option<FrameResult>>,
    prepared: Mutex<Option<Result<Prepared>>>,
    raw_index: Mutex<Option<RawLineIndex>>,
}

/// Single UI-side owner. Creation, requests, polling and Drop do not perform
/// disk I/O or wait for worker joins. The bounded queue rejects input when
/// full, so a caller can retain and retry rather than silently lose movement.
pub struct Opening {
    id: u64,
    shared: Arc<Shared>,
    sender: SyncSender<(u64, Motion)>,
    worker: Option<thread::JoinHandle<()>>,
}
// Preserve checked, non-wrapping allocation on the minimum Rust version
// (AtomicU64::try_update requires a newer compiler).
fn next_opening_id(counter: &AtomicU64) -> Result<u64> {
    let mut old = counter.load(Ordering::Relaxed);
    loop {
        let next = old.checked_add(1).ok_or(TextError::TooLarge)?;
        match counter.compare_exchange_weak(old, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(id) => return Ok(id),
            Err(current) => old = current,
        }
    }
}

impl Opening {
    pub fn start(source: PathBuf, cache_root: PathBuf) -> Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = next_opening_id(&NEXT)?;
        let shared = Arc::new(Shared::default());
        let (sender, receiver) = mpsc::sync_channel(QUEUE);
        let worker = shared.clone();
        let handle = thread::Builder::new()
            .name("edutor-viewport".into())
            .spawn(move || {
                if let Err(error) = open_worker(id, source, cache_root, &worker, receiver) {
                    let latest = worker.latest.load(Ordering::Acquire);
                    *worker.frame.lock().unwrap() =
                        Some((latest, Err(io::Error::other(error.to_string()).into())));
                    *worker.prepared.lock().unwrap() = Some(Err(error));
                }
            })?;
        Ok(Self {
            id,
            shared,
            sender,
            worker: Some(handle),
        })
    }

    pub fn request(&mut self, motion: Motion) -> Result<u64> {
        if self.shared.invalid.load(Ordering::Acquire) {
            return Err(TextError::SourceChanged);
        }
        if self.shared.cancelled.load(Ordering::Acquire) {
            return Err(TextError::Cancelled);
        }
        let id = self
            .shared
            .latest
            .load(Ordering::Relaxed)
            .checked_add(1)
            .ok_or(TextError::TooLarge)?;
        match self.sender.try_send((id, motion)) {
            Ok(()) => {
                self.shared.latest.store(id, Ordering::Release);
                Ok(id)
            }
            Err(TrySendError::Full(_)) => Err(io::Error::from(io::ErrorKind::WouldBlock).into()),
            Err(TrySendError::Disconnected(_)) => {
                Err(io::Error::other("opening worker stopped").into())
            }
        }
    }

    /// Initial frame is request 0. Never return an obsolete queued frame
    /// labeled as the latest position.
    pub fn poll_frame(&self) -> Option<FrameResult> {
        let latest = self.shared.latest.load(Ordering::Acquire);
        if self.invalidated() {
            return Some((latest, Err(TextError::SourceChanged)));
        }
        self.shared
            .frame
            .try_lock()
            .ok()?
            .take()
            .filter(|(id, _)| *id == latest)
    }

    /// Read once when available. Browsing can continue until the owner
    /// adopts the snapshot and disposes of the opening. The caller must
    /// transfer the latest completed frame's anchor at handoff.
    pub fn poll_prepared(&self) -> Option<Result<Prepared>> {
        if self.invalidated() {
            return Some(Err(TextError::SourceChanged));
        }
        let result = self.shared.prepared.try_lock().ok()?.take()?;
        if self.shared.cancelled.load(Ordering::Acquire) {
            Some(Err(TextError::Cancelled))
        } else {
            Some(result)
        }
    }

    pub fn progress(&self) -> SnapshotProgress {
        SnapshotProgress {
            copied_bytes: self.shared.copied.load(Ordering::Acquire),
            total_bytes: self.shared.total.load(Ordering::Acquire),
        }
    }

    pub fn invalidated(&self) -> bool {
        self.shared.invalid.load(Ordering::Acquire)
    }

    pub fn cancel(&self) {
        self.shared.cancelled.store(true, Ordering::Release);
    }

    /// Wait for both workers to release partial snapshots. Do this only off
    /// the UI thread, or after the terminal has been restored on process exit.
    pub fn shutdown(mut self) {
        self.cancel();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
impl Drop for Opening {
    fn drop(&mut self) {
        self.cancel();
        // Dropping sender wakes the viewport worker; never join on the UI.
        // Partial snapshots are released by their owning preparation worker.
    }
}

fn merge(pending: &mut VecDeque<Motion>, motion: Motion) {
    match motion {
        Motion::Jump(_) => {
            pending.clear();
            pending.push_back(motion);
        }
        Motion::Scroll(delta) => {
            if let Some(Motion::Scroll(old)) = pending.back_mut()
                && old.signum() == delta.signum()
            {
                *old = old.saturating_add(delta);
            } else {
                pending.push_back(motion);
            }
        }
    }
}

fn verified_frame(
    reader: &mut Reader,
    source: &SourceStamp,
    shared: &Shared,
    opening: u64,
    request: u64,
    motions: VecDeque<Motion>,
) -> Result<Frame> {
    let check = |reader: &Reader| {
        source.verify(&reader.file).inspect_err(|_| {
            shared.invalid.store(true, Ordering::Release);
        })
    };
    check(reader)?;
    let result = (|| {
        for motion in motions {
            reader.motion(motion)?;
        }
        reader.frame(opening, request)
    })();
    check(reader)?;
    Ok(result?)
}

fn open_worker(
    id: u64,
    path: PathBuf,
    cache: PathBuf,
    shared: &Arc<Shared>,
    receiver: Receiver<(u64, Motion)>,
) -> Result<()> {
    let (source, visible) = SourceStamp::open(&path)?;
    let source = Arc::new(source);
    shared.total.store(source.len(), Ordering::Release);
    let mut reader = Reader::new(visible, source.len());

    // Publish a useful initial viewport before starting bulk preparation.
    let first = verified_frame(&mut reader, &source, shared, id, 0, VecDeque::new())?;
    *shared.frame.lock().unwrap() = Some((0, Ok(first)));

    let copy_source = source.clone();
    let copy = shared.clone();
    let copy_worker = thread::Builder::new()
        .name("edutor-prepare".into())
        .spawn(move || {
            let result = (|| {
                let input = copy_source.reopen()?;
                TextBuffer::snapshot_verified(&copy_source, input, &cache, |progress| {
                    copy.copied.store(progress.copied_bytes, Ordering::Release);
                    // Give viewport requests priority between bounded copy chunks.
                    while copy.latest.load(Ordering::Acquire)
                        != copy.completed.load(Ordering::Acquire)
                        && !copy.cancelled.load(Ordering::Acquire)
                        && !copy.invalid.load(Ordering::Acquire)
                    {
                        thread::sleep(Duration::from_micros(250));
                    }
                    !copy.cancelled.load(Ordering::Acquire) && !copy.invalid.load(Ordering::Acquire)
                })
            })();
            let invalid_utf8 = matches!(&result, Err(TextError::InvalidUtf8(_)));
            if matches!(result, Err(TextError::SourceChanged)) {
                copy.invalid.store(true, Ordering::Release);
            }
            let result = if copy.invalid.load(Ordering::Acquire) {
                Err(TextError::SourceChanged)
            } else if copy.cancelled.load(Ordering::Acquire) {
                Err(TextError::Cancelled)
            } else {
                result.map(|text| Prepared {
                    opening: id,
                    source: copy_source.clone(),
                    text,
                })
            };
            *copy.prepared.lock().unwrap() = Some(result);
            // Preserve fast first preview: the index is a separate, read-only
            // pass only on encoding failure, with the same viewport priority.
            if invalid_utf8 {
                let index = RawLineIndex::scan(&copy_source, || {
                    while copy.latest.load(Ordering::Acquire) != copy.completed.load(Ordering::Acquire)
                        && !copy.cancelled.load(Ordering::Acquire) && !copy.invalid.load(Ordering::Acquire) {
                        thread::sleep(Duration::from_micros(250));
                    }
                    !copy.cancelled.load(Ordering::Acquire) && !copy.invalid.load(Ordering::Acquire)
                });
                match index {
                    Ok(index) => *copy.raw_index.lock().unwrap() = Some(index),
                    Err(TextError::SourceChanged) => copy.invalid.store(true, Ordering::Release),
                    Err(_) => {} // Preview stays usable with unknown coordinates.
                }
            }
        })?;

    while !shared.cancelled.load(Ordering::Acquire) && !shared.invalid.load(Ordering::Acquire) {
        let new_index = shared.raw_index.lock().unwrap().take();
        let refresh = new_index.is_some();
        if let Some(index) = new_index { reader.install_index(index); }
        let (mut request, first) = match receiver.recv_timeout(Duration::from_millis(20)) {
            Ok(item) => item,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if refresh {
                    let request = shared.completed.load(Ordering::Acquire);
                    let result = verified_frame(&mut reader, &source, shared, id, request, VecDeque::new());
                    *shared.frame.lock().unwrap() = Some((request, result));
                }
                continue;
            },
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let mut motions = VecDeque::from([first]);
        for (next, motion) in receiver.try_iter().take(QUEUE - 1) {
            request = next;
            merge(&mut motions, motion);
        }
        let result = verified_frame(&mut reader, &source, shared, id, request, motions);
        *shared.frame.lock().unwrap() = Some((request, result));
        shared.completed.store(request, Ordering::Release);
    }
    let _ = copy_worker.join();
    Ok(())
}

#[cfg(test)]
mod tests;
