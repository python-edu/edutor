//! Progressive, provisional browsing while an independent worker copies and
//! indexes the file. This is not a production editing backend.
use std::{
    collections::VecDeque,
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const CACHE: usize = 256 * 1024;
const LOOK_BEHIND: u64 = 64 * 1024;
const MAX_SCAN: u64 = 2 * 1024 * 1024;
const SCREEN_ROWS: usize = 40;
const PREVIEW_COLUMNS: usize = 160;
const INDEX_STRIDE: u64 = 256;

fn changed() -> io::Error {
    io::Error::other("source changed; provisional view invalidated")
}

fn same_file(a: &Metadata, b: &Metadata) -> io::Result<bool> {
    let same = a.len() == b.len() && a.modified()? == b.modified()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(same
            && a.dev() == b.dev()
            && a.ino() == b.ino()
            && a.ctime() == b.ctime()
            && a.ctime_nsec() == b.ctime_nsec())
    }
    #[cfg(not(unix))]
    Ok(same)
}

fn check_source(file: &File, path: &Path, initial: &Metadata) -> io::Result<()> {
    if !same_file(initial, &file.metadata()?)? || !same_file(initial, &fs::metadata(path)?)? {
        return Err(changed());
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub enum Motion {
    Scroll(i64),
    /// Seek to a byte position, then align to the next physical line.
    /// This does not pretend to know its logical line number.
    Jump(u64),
}

#[derive(Debug)]
pub struct Frame {
    pub request: u64,
    pub anchor: u64,
    pub known_line: Option<u64>,
    pub rows: Vec<Vec<u8>>,
    pub truncated: bool,
}

struct Reader {
    file: File,
    len: u64,
    start: u64,
    cache: Vec<u8>,
    anchor: u64,
    known_line: Option<u64>,
}

impl Reader {
    fn new(file: File, len: u64) -> Self {
        Self {
            file,
            len,
            start: 0,
            cache: Vec::new(),
            anchor: 0,
            known_line: Some(0),
        }
    }

    // One bounded window includes both forward read-ahead and backward scroll.
    // Refill only when the requested byte is outside the cached window.
    fn ensure(&mut self, pos: u64) -> io::Result<()> {
        if pos >= self.len {
            return Ok(());
        }
        if pos >= self.start && pos < self.start + self.cache.len() as u64 {
            return Ok(());
        }
        self.start = pos.saturating_sub(LOOK_BEHIND);
        self.cache
            .resize((self.len - self.start).min(CACHE as u64) as usize, 0);
        self.file.seek(SeekFrom::Start(self.start))?;
        self.file.read_exact(&mut self.cache)
    }

    fn byte(&mut self, pos: u64) -> io::Result<u8> {
        self.ensure(pos)?;
        Ok(self.cache[(pos - self.start) as usize])
    }

    // Scan only a bounded distance. Extremely long lines require a separate
    // horizontal/visual-segment policy; never block waiting for the whole line.
    fn next_line(&mut self, mut pos: u64, budget: &mut u64) -> io::Result<Option<u64>> {
        while pos < self.len && *budget > 0 {
            self.ensure(pos)?;
            let index = (pos - self.start) as usize;
            let count = (self.cache.len() - index).min(*budget as usize);
            let section = &self.cache[index..index + count];
            if let Some(n) = section.iter().position(|&b| b == b'\n') {
                *budget -= n as u64 + 1;
                return Ok(Some(pos + n as u64 + 1));
            }
            pos += count as u64;
            *budget -= count as u64;
        }
        if pos == self.len {
            Ok(None)
        } else {
            Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "line scan budget exhausted",
            ))
        }
    }

    fn previous_line(&mut self, anchor: u64, budget: &mut u64) -> io::Result<u64> {
        if anchor == 0 {
            return Ok(0);
        }
        // Exclude the LF directly before the present line.
        let mut end = anchor - 1;
        while end > 0 && *budget > 0 {
            self.ensure(end - 1)?;
            let index = (end - self.start) as usize;
            let count = index.min(*budget as usize);
            let section = &self.cache[index - count..index];
            if let Some(n) = section.iter().rposition(|&b| b == b'\n') {
                *budget -= (count - n) as u64;
                return Ok(end - count as u64 + n as u64 + 1);
            }
            end -= count as u64;
            *budget -= count as u64;
        }
        if end == 0 {
            Ok(0)
        } else {
            Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "line scan budget exhausted",
            ))
        }
    }

    fn motion(&mut self, motion: Motion) -> io::Result<()> {
        let mut budget = MAX_SCAN;
        match motion {
            Motion::Jump(offset) => {
                let pos = offset.min(self.len);
                let anchor = if pos == 0 {
                    0
                } else if self.byte(pos - 1)? == b'\n' {
                    pos
                } else if let Some(next) = self.next_line(pos, &mut budget)? {
                    next
                } else {
                    // EOF without a trailing LF: locate the final line.
                    self.previous_line(self.len, &mut budget)?
                };
                self.anchor = anchor;
                self.known_line = (anchor == 0).then_some(0);
            }
            Motion::Scroll(delta) => {
                // Commit the anchor only once the entire motion succeeds.
                let mut anchor = self.anchor;
                let mut known = self.known_line;
                for _ in 0..delta.unsigned_abs() {
                    let next = if delta > 0 {
                        self.next_line(anchor, &mut budget)?.unwrap_or(anchor)
                    } else {
                        self.previous_line(anchor, &mut budget)?
                    };
                    if next == anchor {
                        break;
                    }
                    anchor = next;
                    known = known.map(|n| {
                        if delta > 0 {
                            n + 1
                        } else {
                            n.saturating_sub(1)
                        }
                    });
                }
                self.anchor = anchor;
                self.known_line = if anchor == 0 { Some(0) } else { known };
            }
        }
        Ok(())
    }

    fn frame(&mut self, request: u64) -> io::Result<Frame> {
        let mut pos = self.anchor;
        let mut remaining = MAX_SCAN;
        let mut rows = Vec::new();
        let mut truncated = false;
        for _ in 0..SCREEN_ROWS {
            self.ensure(pos)?;
            // Read only the first PREVIEW_COLUMNS bytes; these are raw bytes,
            // not a grapheme/terminal-cell renderer.
            let mut line = Vec::new();
            for byte_pos in pos..self.len.min(pos + PREVIEW_COLUMNS as u64) {
                let byte = self.byte(byte_pos)?;
                if byte == b'\n' {
                    break;
                }
                line.push(byte);
            }
            rows.push(line);
            if pos == self.len {
                break;
            }
            match self.next_line(pos, &mut remaining) {
                Ok(Some(next)) => pos = next,
                Ok(None) => break,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    truncated = true;
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(Frame {
            request,
            anchor: self.anchor,
            known_line: self.known_line,
            rows,
            truncated,
        })
    }
}

type ViewResult = (u64, io::Result<Frame>);

#[derive(Default)]
struct Shared {
    result: Mutex<Option<ViewResult>>,
    latest: AtomicU64,
    completed: AtomicU64,
    cancel: AtomicBool,
    invalid: AtomicBool,
    copied: AtomicU64,
}

pub struct Browser {
    shared: Arc<Shared>,
    sender: Option<SyncSender<(u64, Motion)>>,
    worker: Option<JoinHandle<()>>,
    copy: Option<JoinHandle<io::Result<Index>>>,
    pub len: u64,
    source: PathBuf,
    initial: Metadata,
}

pub struct Index {
    pub offsets: Vec<u64>,
    pub lines: u64,
}

impl Browser {
    /// Source opening is measured separately from first frame; production must
    /// place even file open (possibly slow network storage) off the UI thread.
    pub fn open(source: &Path, snapshot: &Path) -> io::Result<Self> {
        let visible = File::open(source)?;
        let initial = visible.metadata()?;
        let copy_source = File::open(source)?;
        if !same_file(&initial, &copy_source.metadata()?)? {
            return Err(changed());
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let output = options.open(snapshot)?;
        let shared = Arc::new(Shared::default());
        let len = initial.len();
        let view_path = source.to_owned();
        let copy_path = view_path.clone();
        let snapshot_path = snapshot.to_owned();
        let view_initial = initial.clone();
        let view = Arc::clone(&shared);
        let (sender, receiver) = mpsc::sync_channel(2048);
        let worker = thread::spawn(move || {
            viewport_worker(
                Reader::new(visible, len),
                view_path,
                view_initial,
                view,
                receiver,
            );
        });
        let background = Arc::clone(&shared);
        let copy_initial = initial.clone();
        let copy = thread::spawn(move || {
            let result = copy_index(copy_source, output, &copy_path, &copy_initial, &background);
            if result.is_err() {
                let _ = fs::remove_file(snapshot_path);
            }
            result
        });
        Ok(Self {
            shared,
            sender: Some(sender),
            worker: Some(worker),
            copy: Some(copy),
            len,
            source: source.to_owned(),
            initial,
        })
    }

    /// Single UI producer. No file I/O, no blocking on a full queue.
    /// On WouldBlock the caller retains/merges the motion and retries.
    pub fn request(&mut self, motion: Motion) -> io::Result<u64> {
        if self.shared.invalid.load(Ordering::Acquire) {
            return Err(changed());
        }
        let id = self.shared.latest.load(Ordering::Relaxed) + 1;
        match self.sender.as_ref().unwrap().try_send((id, motion)) {
            Ok(()) => {
                self.shared.latest.store(id, Ordering::Release);
                Ok(id)
            }
            Err(TrySendError::Full(_)) => Err(io::Error::from(io::ErrorKind::WouldBlock)),
            Err(TrySendError::Disconnected(_)) => Err(io::Error::other("viewport worker stopped")),
        }
    }

    /// The UI never waits for the worker's result lock; stale frames are discarded.
    pub fn poll(&self) -> Option<(u64, io::Result<Frame>)> {
        let latest = self.shared.latest.load(Ordering::Acquire);
        if self.shared.invalid.load(Ordering::Acquire) {
            return Some((latest, Err(changed())));
        }
        let mut result = self.shared.result.try_lock().ok()?;
        result.take().filter(|(request, _)| *request == latest)
    }

    pub fn copied_bytes(&self) -> u64 {
        self.shared.copied.load(Ordering::Acquire)
    }

    pub fn invalidated(&self) -> bool {
        self.shared.invalid.load(Ordering::Acquire)
    }

    /// Capture a bounded exact byte range for local early editing. The caller
    /// must compare it with the bytes of its displayed view. This performs I/O,
    /// so the production UI must invoke it through the viewport worker.
    pub fn capture(&self, range: std::ops::Range<u64>) -> io::Result<Vec<u8>> {
        if range.start > range.end || range.end > self.len || range.end - range.start > 64 * 1024 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "capture range"));
        }
        if self.invalidated() {
            return Err(changed());
        }
        let mut file = File::open(&self.source)?;
        let result = (|| {
            check_source(&file, &self.source, &self.initial)?;
            file.seek(SeekFrom::Start(range.start))?;
            let mut bytes = vec![0; (range.end - range.start) as usize];
            file.read_exact(&mut bytes)?;
            check_source(&file, &self.source, &self.initial)?;
            Ok(bytes)
        })();
        if result.is_err() {
            self.shared.invalid.store(true, Ordering::Release);
        }
        result
    }

    /// Check the original before handing pending edits to a stable revision.
    /// This is deliberately best effort, not an atomic filesystem transaction.
    pub fn verify_source(&self) -> io::Result<()> {
        self.capture(0..0).map(|_| ())
    }

    /// Detach the join handle so a higher-level preparation worker can wait for
    /// the stable copy without blocking the viewport or UI thread.
    pub fn take_copy(&mut self) -> io::Result<JoinHandle<io::Result<Index>>> {
        self.copy
            .take()
            .ok_or_else(|| io::Error::other("copy already detached"))
    }

    pub fn finish_copy(&mut self) -> io::Result<Index> {
        self.take_copy()?
            .join()
            .map_err(|_| io::Error::other("copy worker panicked"))?
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.shared.cancel.store(true, Ordering::Release);
        drop(self.sender.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        if let Some(copy) = self.copy.take() {
            let _ = copy.join();
        }
    }
}

// Coalesce queued relative moves in the same direction but preserve direction
// reversals (clamping at a document boundary can make the order significant).
// A new absolute jump supersedes pending navigation.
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

fn viewport_worker(
    mut reader: Reader,
    path: PathBuf,
    initial: Metadata,
    shared: Arc<Shared>,
    receiver: Receiver<(u64, Motion)>,
) {
    while let Ok((mut request, first)) = receiver.recv() {
        if shared.cancel.load(Ordering::Acquire) {
            return;
        }
        let mut motions = VecDeque::from([first]);
        // Bounded drain: never let a continuous input stream starve a frame.
        for (id, motion) in receiver.try_iter().take(2047) {
            request = id;
            merge(&mut motions, motion);
        }
        let result = (|| {
            if let Err(error) = check_source(&reader.file, &path, &initial) {
                shared.invalid.store(true, Ordering::Release);
                return Err(error);
            }
            for motion in motions {
                reader.motion(motion)?;
            }
            let frame = reader.frame(request)?;
            if let Err(error) = check_source(&reader.file, &path, &initial) {
                shared.invalid.store(true, Ordering::Release);
                return Err(error);
            }
            Ok(frame)
        })();
        *shared.result.lock().unwrap() = Some((request, result));
        shared.completed.store(request, Ordering::Release);
    }
}

fn copy_index(
    mut input: File,
    mut output: File,
    path: &Path,
    initial: &Metadata,
    shared: &Shared,
) -> io::Result<Index> {
    let mut buffer = vec![0; CACHE];
    let mut offsets = vec![0];
    let mut lines = 0u64;
    let mut copied = 0u64;
    while copied < initial.len() {
        // Yield at every bounded chunk to interactive requests. A system call
        // already in progress cannot be preempted by this policy.
        while shared.latest.load(Ordering::Acquire) != shared.completed.load(Ordering::Acquire)
            && !shared.cancel.load(Ordering::Acquire)
        {
            thread::sleep(Duration::from_micros(250));
        }
        if shared.cancel.load(Ordering::Acquire) || shared.invalid.load(Ordering::Acquire) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "opening cancelled",
            ));
        }
        let count = (initial.len() - copied).min(buffer.len() as u64) as usize;
        input.read_exact(&mut buffer[..count])?;
        output.write_all(&buffer[..count])?;
        for (i, &byte) in buffer[..count].iter().enumerate() {
            if byte == b'\n' {
                lines += 1;
                if lines.is_multiple_of(INDEX_STRIDE) {
                    offsets.push(copied + i as u64 + 1);
                }
            }
        }
        copied += count as u64;
        shared.copied.store(copied, Ordering::Release);
    }
    if let Err(error) = check_source(&input, path, initial) {
        shared.invalid.store(true, Ordering::Release);
        return Err(error);
    }
    output.flush()?;
    Ok(Index {
        offsets,
        lines: lines + 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::atomic::AtomicUsize, time::Instant};

    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "edutor-progressive-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn await_frame(browser: &Browser, id: u64) -> io::Result<Frame> {
        let start = Instant::now();
        loop {
            if let Some((request, frame)) = browser.poll() {
                assert_eq!(request, id);
                return frame;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_micros(100));
        }
    }

    #[test]
    fn scroll_across_cache_and_both_directions() {
        let dir = Temp::new();
        let file = dir.0.join("original");
        let copy = dir.0.join("snapshot");
        let data = "000000000000000\n".repeat(75_000);
        fs::write(&file, &data).unwrap();
        let mut browser = Browser::open(&file, &copy).unwrap();
        let id = browser.request(Motion::Scroll(20_000)).unwrap();
        let frame = await_frame(&browser, id).unwrap();
        assert_eq!(frame.anchor, 320_000);
        assert_eq!(frame.known_line, Some(20_000));
        let id = browser.request(Motion::Scroll(-19_999)).unwrap();
        assert_eq!(await_frame(&browser, id).unwrap().anchor, 16);
        let id = browser.request(Motion::Jump(17)).unwrap();
        let frame = await_frame(&browser, id).unwrap();
        assert_eq!(frame.anchor, 32);
        assert_eq!(frame.known_line, None);
        let id = browser.request(Motion::Scroll(-100)).unwrap();
        assert_eq!(await_frame(&browser, id).unwrap().known_line, Some(0));
        let index = browser.finish_copy().unwrap();
        assert_eq!(index.lines, 75_001);
        assert_eq!(index.offsets[1], 256 * 16);
        assert_eq!(fs::read(copy).unwrap(), data.as_bytes());
    }

    #[test]
    fn burst_preserves_scroll_and_latest_jump() {
        let dir = Temp::new();
        let file = dir.0.join("original");
        fs::write(&file, "row\n".repeat(30_000)).unwrap();
        let mut browser = Browser::open(&file, &dir.0.join("copy")).unwrap();
        let mut id = 0;
        for _ in 0..1000 {
            id = browser.request(Motion::Scroll(20)).unwrap();
        }
        let frame = await_frame(&browser, id).unwrap();
        assert_eq!(frame.anchor, 80_000);
        for i in 0..1000 {
            id = browser.request(Motion::Jump(i * 4)).unwrap();
        }
        let frame = await_frame(&browser, id).unwrap();
        assert_eq!(frame.anchor, 3996);
    }

    #[test]
    fn source_modification_invalidates_provisional_view() {
        let dir = Temp::new();
        let file = dir.0.join("original");
        fs::write(&file, "aaa\nbbb\n").unwrap();
        let mut browser = Browser::open(&file, &dir.0.join("copy")).unwrap();
        browser.finish_copy().unwrap();
        let id = browser.request(Motion::Jump(0)).unwrap();
        assert_eq!(await_frame(&browser, id).unwrap().rows[0], b"aaa");
        fs::write(&file, "changed").unwrap();
        let id = browser.request(Motion::Scroll(1)).unwrap();
        assert!(await_frame(&browser, id).is_err());
        assert!(browser.invalidated());
        assert!(browser.request(Motion::Jump(0)).is_err());
    }

    #[test]
    fn empty_and_unterminated_final_line() {
        let dir = Temp::new();
        let file = dir.0.join("file");
        fs::write(&file, "").unwrap();
        let mut browser = Browser::open(&file, &dir.0.join("copy")).unwrap();
        let id = browser.request(Motion::Scroll(100)).unwrap();
        assert_eq!(
            await_frame(&browser, id).unwrap().rows,
            vec![Vec::<u8>::new()]
        );
        drop(browser);
        fs::write(&file, "a\nbbb").unwrap();
        let mut browser = Browser::open(&file, &dir.0.join("copy2")).unwrap();
        let id = browser.request(Motion::Jump(5)).unwrap();
        assert_eq!(await_frame(&browser, id).unwrap().rows[0], b"bbb");
    }

    #[test]
    fn huge_single_line_is_bounded_and_reported() {
        let dir = Temp::new();
        let file = dir.0.join("file");
        fs::write(&file, vec![b'x'; 5 * 1024 * 1024]).unwrap();
        let mut browser = Browser::open(&file, &dir.0.join("copy")).unwrap();
        let id = browser.request(Motion::Jump(0)).unwrap();
        let frame = await_frame(&browser, id).unwrap();
        assert!(frame.truncated);
        assert_eq!(frame.rows[0].len(), PREVIEW_COLUMNS);
        let id = browser.request(Motion::Scroll(1)).unwrap();
        assert_eq!(
            await_frame(&browser, id).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn existing_snapshot_is_never_overwritten() {
        let dir = Temp::new();
        let file = dir.0.join("file");
        let copy = dir.0.join("copy");
        fs::write(&file, "source").unwrap();
        fs::write(&copy, "existing").unwrap();
        assert!(Browser::open(&file, &copy).is_err());
        assert_eq!(fs::read(&copy).unwrap(), b"existing");
    }
}
