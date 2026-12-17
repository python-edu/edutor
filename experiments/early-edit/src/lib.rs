//! Early editing of bounded frozen regions. Reuses the persistent text tree
//! and progressive viewport. No pending edit is applied to an unverified base.
use edutor_piece_experiment::Text;
use edutor_progressive_open::Browser;
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
    ops::Range,
    path::Path,
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

const MAX_CAPTURE: usize = 64 * 1024;
const MAX_REGIONS: usize = 64;
const MAX_EDITED_REGION: u64 = 1024 * 1024;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

struct Region {
    original: Arc<[u8]>,
    current: Text,
}

struct Change {
    anchor: u64,
    previous: Text,
}

/// The pending journal is independent of the live source. Anchors are original
/// byte coordinates; edits and history within a region use the ordinary Text.
#[derive(Default)]
pub struct Journal {
    regions: BTreeMap<u64, Region>,
    undo: Vec<Change>,
    redo: Vec<Change>,
}

impl Journal {
    pub fn capture(&mut self, anchor: u64, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > MAX_CAPTURE {
            return Err(invalid("capture too large"));
        }
        let end = anchor
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| invalid("offset overflow"))?;
        if let Some(region) = self.regions.get(&anchor) {
            if &*region.original == bytes {
                return Ok(()); // Revisit: keep local edits, never replace them with source data.
            }
            return Err(invalid("region already captured with different bytes"));
        }
        if self.regions.len() == MAX_REGIONS {
            return Err(invalid("pending region limit"));
        }
        // Reject intersecting intervals; adjacent nonempty intervals are valid.
        // Empty insertion anchors at a boundary are rejected to avoid ambiguous
        // ordering. A normal region's own endpoints remain editable.
        for (&start, region) in &self.regions {
            let other_end = start + region.original.len() as u64;
            let overlaps = if start == other_end || anchor == end {
                anchor <= other_end && start <= end
            } else {
                anchor < other_end && start < end
            };
            if overlaps {
                return Err(invalid(
                    "overlapping pending regions; reuse existing window",
                ));
            }
        }
        let original = std::str::from_utf8(bytes).map_err(io::Error::other)?;
        self.regions.insert(
            anchor,
            Region {
                original: Arc::from(bytes),
                current: Text::from_text(original),
            },
        );
        Ok(())
    }

    /// A frame supplies exact source bytes, not rendered/virtual padding.
    /// The caller can capture from the viewport worker; this convenience method
    /// performs bounded I/O synchronously in the experiment only.
    pub fn capture_visible(
        &mut self,
        browser: &Browser,
        anchor: u64,
        visible: &[u8],
    ) -> io::Result<()> {
        let end = anchor
            .checked_add(visible.len() as u64)
            .ok_or_else(|| invalid("offset overflow"))?;
        let captured = browser.capture(anchor..end)?;
        if captured != visible {
            return Err(io::Error::other("displayed and captured source differ"));
        }
        self.capture(anchor, &captured)
    }

    pub fn text(&self, anchor: u64) -> io::Result<&Text> {
        self.regions
            .get(&anchor)
            .map(|r| &r.current)
            .ok_or_else(|| invalid("unknown region"))
    }

    pub fn replace(&mut self, anchor: u64, range: Range<u64>, text: &str) -> io::Result<()> {
        let region = self
            .regions
            .get_mut(&anchor)
            .ok_or_else(|| invalid("unknown region"))?;
        if range.start > range.end || range.end > region.current.len() {
            return Err(invalid("range"));
        }
        let size = region.current.len() - (range.end - range.start) + text.len() as u64;
        if size > MAX_EDITED_REGION {
            return Err(invalid("pending region size limit"));
        }
        let updated = region.current.replace(range, text)?;
        let previous = std::mem::replace(&mut region.current, updated);
        self.undo.push(Change { anchor, previous });
        self.redo.clear();
        Ok(())
    }

    pub fn undo(&mut self) -> bool {
        Self::move_history(&mut self.regions, &mut self.undo, &mut self.redo)
    }

    pub fn redo(&mut self) -> bool {
        Self::move_history(&mut self.regions, &mut self.redo, &mut self.undo)
    }

    fn move_history(
        regions: &mut BTreeMap<u64, Region>,
        from: &mut Vec<Change>,
        to: &mut Vec<Change>,
    ) -> bool {
        let Some(change) = from.pop() else {
            return false;
        };
        let current = &mut regions.get_mut(&change.anchor).unwrap().current;
        let previous = std::mem::replace(current, change.previous);
        to.push(Change {
            anchor: change.anchor,
            previous,
        });
        true
    }

    /// Validate every original region before any replacement. Then apply in
    /// reverse original-coordinate order so earlier offsets cannot shift.
    /// On any failure, both the journal and the base remain unchanged.
    pub fn apply(&self, base: &Text) -> io::Result<Text> {
        for (&anchor, region) in &self.regions {
            let end = anchor + region.original.len() as u64;
            if base.read_range(anchor..end)?.as_slice() != region.original.as_ref() {
                return Err(io::Error::other("pending edit context no longer matches"));
            }
        }
        let mut revision = base.clone();
        for (&anchor, region) in self.regions.iter().rev() {
            let next = region.current.read_range(0..region.current.len())?;
            if next.as_slice() != region.original.as_ref() {
                let text = std::str::from_utf8(&next).map_err(io::Error::other)?;
                revision = revision.replace(anchor..anchor + region.original.len() as u64, text)?;
            }
        }
        Ok(revision)
    }

    /// Lossless length-prefixed UTF-8 recovery artifact of original and edited
    /// windows, not a full document and not an implicit rebase.
    pub fn write_recovery(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(out, "EDUTOR EARLY EDIT RECOVERY 1")?;
        writeln!(out, "{}", self.regions.len())?;
        for (&anchor, region) in &self.regions {
            writeln!(
                out,
                "{anchor} {} {}",
                region.original.len(),
                region.current.len()
            )?;
            out.write_all(&region.original)?;
            region.current.write_to(out)?;
            out.write_all(b"\n")?;
        }
        Ok(())
    }

    /// Explicit recovery file only; never overwrite an existing path.
    pub fn save_recovery(&self, path: &Path) -> io::Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut out = BufWriter::new(options.open(path)?);
        self.write_recovery(&mut out)?;
        out.flush()
    }

    /// Recover original coordinates and latest user text. Undo history is
    /// intentionally not serialized by this experiment.
    pub fn load_recovery(path: &Path) -> io::Result<Self> {
        fn header(reader: &mut impl BufRead) -> io::Result<String> {
            let mut line = String::new();
            reader.take(128).read_line(&mut line)?;
            if !line.ends_with('\n') {
                return Err(invalid("invalid recovery header"));
            }
            line.pop();
            Ok(line)
        }
        let mut reader = BufReader::new(File::open(path)?);
        if header(&mut reader)? != "EDUTOR EARLY EDIT RECOVERY 1" {
            return Err(invalid("unknown recovery format"));
        }
        let count: usize = header(&mut reader)?.parse().map_err(io::Error::other)?;
        if count > MAX_REGIONS {
            return Err(invalid("too many recovery regions"));
        }
        let mut journal = Self::default();
        for _ in 0..count {
            let line = header(&mut reader)?;
            let numbers: Vec<u64> = line
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()
                .map_err(io::Error::other)?;
            let [anchor, original_len, edited_len] = numbers[..] else {
                return Err(invalid("invalid recovery region"));
            };
            if original_len > MAX_CAPTURE as u64
                || edited_len > MAX_EDITED_REGION
                || journal.regions.contains_key(&anchor)
            {
                return Err(invalid("invalid recovery region limits"));
            }
            let mut original = vec![0; original_len as usize];
            let mut edited = vec![0; edited_len as usize];
            reader.read_exact(&mut original)?;
            reader.read_exact(&mut edited)?;
            let mut separator = [0];
            reader.read_exact(&mut separator)?;
            if separator[0] != b'\n' {
                return Err(invalid("invalid recovery separator"));
            }
            journal.capture(anchor, &original)?;
            journal.regions.get_mut(&anchor).unwrap().current =
                Text::from_text(std::str::from_utf8(&edited).map_err(io::Error::other)?);
        }
        if !reader.fill_buf()?.is_empty() {
            return Err(invalid("unexpected trailing recovery data"));
        }
        Ok(journal)
    }
}

/// Copy completion and piece-tree indexing on a preparation worker.
/// The UI may keep scrolling and editing local regions while this runs.
pub struct Preparation {
    result: Receiver<io::Result<Text>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Preparation {
    pub fn start(browser: &mut Browser, snapshot: &Path) -> io::Result<Self> {
        let job = browser.take_copy()?;
        let path = snapshot.to_owned();
        let (sender, result) = mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            let prepared = job
                .join()
                .map_err(|_| io::Error::other("copy worker panicked"))
                .and_then(|result| result)
                .and_then(|_| Text::from_private_snapshot(&path));
            let _ = sender.send(prepared);
        });
        Ok(Self {
            result,
            worker: Some(worker),
        })
    }

    pub fn poll(&self) -> Option<io::Result<Text>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err(io::Error::other("preparation worker stopped")))
            }
        }
    }
}

impl Drop for Preparation {
    // Cleanup can wait; production disposal must run outside the UI thread.
    // The owner should cancel/drop Browser first if abandoning opening.
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Handoff is allowed only if the original still matches the opening baseline
/// and all captured bytes match the prepared base. No original file is written.
/// On conflict the pending journal remains available to export/review.
pub fn handoff(browser: &Browser, journal: &Journal, base: &Text) -> io::Result<Text> {
    browser.verify_source()?;
    if base.len() != browser.len {
        return Err(io::Error::other("snapshot size mismatch"));
    }
    let edited = journal.apply(base)?;
    browser.verify_source()?;
    Ok(edited)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
        time::{Duration, Instant},
    };

    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "edutor-early-edit-{}-{}",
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

    fn content(text: &Text) -> Vec<u8> {
        text.read_range(0..text.len()).unwrap()
    }

    fn wait(prep: &Preparation) -> io::Result<Text> {
        let start = Instant::now();
        loop {
            if let Some(result) = prep.poll() {
                return result;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_micros(100));
        }
    }

    #[test]
    fn disjoint_regions_unicode_insert_delete_and_global_undo() {
        let base = Text::from_text("αbc\nxyz\n");
        let mut journal = Journal::default();
        journal.capture(0, "αbc\n".as_bytes()).unwrap();
        journal.capture(5, b"xyz\n").unwrap();
        journal.replace(0, 0..2, "🙂").unwrap();
        journal.replace(5, 0..2, "ż\n").unwrap();
        assert_eq!(
            content(&journal.apply(&base).unwrap()),
            "🙂bc\nż\nz\n".as_bytes()
        );
        assert!(journal.undo());
        assert_eq!(
            content(&journal.apply(&base).unwrap()),
            "🙂bc\nxyz\n".as_bytes()
        );
        assert!(journal.undo());
        assert_eq!(content(&journal.apply(&base).unwrap()), content(&base));
        assert!(journal.redo());
        assert!(journal.redo());
        assert!(!journal.redo());
        assert_eq!(
            content(&journal.apply(&base).unwrap()),
            "🙂bc\nż\nz\n".as_bytes()
        );
        assert_eq!(content(&base), "αbc\nxyz\n".as_bytes());
    }

    #[test]
    fn revisit_preserves_edits_and_rejects_overlap_bad_range_invalid_utf8() {
        let mut journal = Journal::default();
        journal.capture(0, "αbc".as_bytes()).unwrap();
        journal.replace(0, 0..2, "new").unwrap();
        journal.capture(0, "αbc".as_bytes()).unwrap();
        assert_eq!(content(journal.text(0).unwrap()), b"newbc");
        assert!(journal.capture(2, b"other").is_err());
        assert!(journal.capture(0, b"changed").is_err());
        assert!(journal.capture(10, &[0xff]).is_err());
        assert!(journal.replace(0, 20..20, "!").is_err());
        assert!(journal.capture(u64::MAX, b"x").is_err());
        assert_eq!(content(journal.text(0).unwrap()), b"newbc");
    }

    #[test]
    fn conflicting_base_rejects_entire_handoff_and_recovery_contains_both_texts() {
        let mut journal = Journal::default();
        journal.capture(0, b"abc").unwrap();
        journal.capture(4, b"xyz").unwrap();
        journal.replace(0, 0..3, "new").unwrap();
        journal.replace(4, 1..3, "🙂").unwrap();
        let base = Text::from_text("abc\nXyz\n");
        assert!(journal.apply(&base).is_err());
        assert_eq!(content(&base), b"abc\nXyz\n");
        assert_eq!(content(journal.text(0).unwrap()), b"new");
        let mut recovery = Vec::new();
        journal.write_recovery(&mut recovery).unwrap();
        assert_eq!(
            recovery,
            b"EDUTOR EARLY EDIT RECOVERY 1\n2\n0 3 3\nabcnew\n4 3 5\nxyzx\xf0\x9f\x99\x82\n"
        );
    }

    #[test]
    fn recovery_roundtrip_is_lossless_and_refuses_overwrite() {
        let dir = Temp::new();
        let recovery = dir.0.join("recovery");
        let mut journal = Journal::default();
        journal.capture(0, b"old\n").unwrap();
        journal.capture(8, b"abc").unwrap();
        journal.replace(0, 0..4, "🙂\nnew\n").unwrap();
        journal.replace(8, 1..3, "ż").unwrap();
        journal.save_recovery(&recovery).unwrap();
        assert!(journal.save_recovery(&recovery).is_err());
        let restored = Journal::load_recovery(&recovery).unwrap();
        let base = Text::from_text("old\n    abc");
        assert_eq!(
            content(&restored.apply(&base).unwrap()),
            content(&journal.apply(&base).unwrap())
        );
        assert_eq!(content(restored.text(0).unwrap()), "🙂\nnew\n".as_bytes());
        fs::write(
            &recovery,
            b"EDUTOR EARLY EDIT RECOVERY 1\n1\n0 999999999 0\n",
        )
        .unwrap();
        assert!(Journal::load_recovery(&recovery).is_err());
    }

    #[test]
    fn empty_document_and_utf8_boundaries() {
        let mut journal = Journal::default();
        journal.capture(0, b"").unwrap();
        journal.replace(0, 0..0, "🙂\n").unwrap();
        assert!(journal.replace(0, 1..2, "x").is_err());
        assert_eq!(
            content(&journal.apply(&Text::default()).unwrap()),
            "🙂\n".as_bytes()
        );
    }

    #[test]
    fn no_second_copy_and_handoff_keeps_old_revision() {
        let dir = Temp::new();
        let file = dir.0.join("file");
        let copy = dir.0.join("copy");
        fs::write(&file, "first\nsecond\n").unwrap();
        let mut browser = Browser::open(&file, &copy).unwrap();
        let prep = Preparation::start(&mut browser, &copy).unwrap();
        let mut journal = Journal::default();
        journal.capture_visible(&browser, 0, b"first\n").unwrap();
        journal.replace(0, 0..5, "edited").unwrap();
        let base = wait(&prep).unwrap();
        let edited = handoff(&browser, &journal, &base).unwrap();
        assert_eq!(content(&edited), b"edited\nsecond\n");
        assert_eq!(content(&base), b"first\nsecond\n");
        assert_eq!(fs::read(&file).unwrap(), content(&base));
        assert_eq!(fs::read(&copy).unwrap(), content(&base));
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
    }

    #[test]
    fn external_replacement_after_snapshot_refuses_handoff_and_keeps_user_text() {
        let dir = Temp::new();
        let file = dir.0.join("file");
        let copy = dir.0.join("copy");
        fs::write(&file, "baseline").unwrap();
        let mut browser = Browser::open(&file, &copy).unwrap();
        let prep = Preparation::start(&mut browser, &copy).unwrap();
        let mut journal = Journal::default();
        journal.capture_visible(&browser, 0, b"baseline").unwrap();
        journal.replace(0, 0..8, "my edits").unwrap();
        let base = wait(&prep).unwrap();
        fs::write(dir.0.join("replacement"), "external").unwrap();
        fs::rename(dir.0.join("replacement"), &file).unwrap();
        assert!(handoff(&browser, &journal, &base).is_err());
        assert!(browser.invalidated());
        assert_eq!(content(journal.text(0).unwrap()), b"my edits");
        assert_eq!(content(&base), b"baseline");
        assert_eq!(fs::read(&file).unwrap(), b"external");
        let mut recover = Vec::new();
        journal.write_recovery(&mut recover).unwrap();
        assert!(recover.ends_with(b"baselinemy edits\n"));
    }

    #[test]
    fn original_changes_while_preparing_never_discard_pending_regions() {
        let dir = Temp::new();
        let file = dir.0.join("file");
        let copy = dir.0.join("copy");
        let mut output = fs::File::create(&file).unwrap();
        output.write_all(b"first\n").unwrap();
        output.set_len(32 * 1024 * 1024).unwrap();
        drop(output);
        let mut browser = Browser::open(&file, &copy).unwrap();
        let prep = Preparation::start(&mut browser, &copy).unwrap();
        let mut journal = Journal::default();
        journal.capture_visible(&browser, 0, b"first\n").unwrap();
        journal.replace(0, 0..5, "typed").unwrap();
        fs::write(&file, b"external\n").unwrap();
        // Copy may have won the race; either a failed preparation or refused
        // handoff is acceptable. The pending user region must survive both.
        if let Ok(base) = wait(&prep) {
            assert!(handoff(&browser, &journal, &base).is_err());
        }
        assert_eq!(content(journal.text(0).unwrap()), b"typed\n");
        assert_eq!(fs::read(&file).unwrap(), b"external\n");
    }
}
