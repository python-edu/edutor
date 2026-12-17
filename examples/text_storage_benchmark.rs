//! Reproducible verification of the actual production editor core.
//! Usage: cargo run --release --example text_storage_benchmark -- [--document | --commands] ROWS [WORK_DIR]
use edutor::{
    commands::{Command, CursorState, Direction, Motion, SelectionBehavior, WordKind, execute},
    document::{
        Document, DocumentId, HistoryLimits, Selection, SelectionAfter, SelectionSet, Transaction,
        ViewId,
    },
    text::{ByteOffset, ByteRange, Edit, LineIndex, TextBuffer},
};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

struct WorkDirectory(PathBuf);

impl WorkDirectory {
    fn new(parent: &Path) -> io::Result<Self> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let path = parent.join(format!("edutor-benchmark-{}-{nonce}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for WorkDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn generate(path: &Path, rows: u64) -> io::Result<()> {
    let mut out = BufWriter::with_capacity(1024 * 1024, File::create(path)?);
    for row in 0..rows {
        writeln!(
            out,
            "{row:08},123456.123456,234567.234567,345678.345678,456789.456789,567890.567890"
        )?;
    }
    out.flush()
}

fn peak_rss_kib() -> Option<u64> {
    let info = fs::read_to_string("/proc/self/status").ok()?;
    info.lines()
        .find(|line| line.starts_with("VmHWM:"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

fn range(start: u64, end: u64) -> ByteRange {
    ByteRange::from_bytes(start, end).unwrap()
}

fn verify(source: &Path, output: &Path, rows: u64, plan: &BTreeMap<u64, u64>) -> io::Result<()> {
    let mut input = BufReader::with_capacity(1024 * 1024, File::open(source)?);
    let mut actual = BufReader::with_capacity(1024 * 1024, File::open(output)?);
    let mut row = Vec::new();
    let mut expected = Vec::new();
    let mut observed = Vec::new();
    for i in 0..rows {
        row.clear();
        assert_ne!(input.read_until(b'\n', &mut row)?, 0);
        expected.clear();
        match plan.get(&i) {
            Some(0) => {
                expected.extend_from_slice("α,".as_bytes());
                expected.extend_from_slice(&row);
            }
            Some(1) => expected.extend_from_slice(&row[1..]),
            Some(2) => {
                expected.extend_from_slice(&row[..8]);
                expected.push(b'\n');
                expected.extend_from_slice(&row[8..]);
            }
            Some(3) => expected.extend_from_slice("zmiana,🙂\r\n".as_bytes()),
            Some(4) => {}
            _ => expected.extend_from_slice(&row),
        }
        observed.resize(expected.len(), 0);
        actual.read_exact(&mut observed)?;
        assert_eq!(observed, expected, "source row {i}");
    }
    assert!(input.fill_buf()?.is_empty());
    assert!(actual.fill_buf()?.is_empty());
    Ok(())
}

fn benchmark_commands(
    base: &TextBuffer,
    rows: u64,
    open_ms: u128,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut document = Document::new(DocumentId(1), base.clone(), HistoryLimits::default());
    let mut cursors = CursorState::default();
    let mut latency = Vec::with_capacity(4000);
    let elapsed = Instant::now();
    for i in 0..1000 {
        let row = (i * 104729) % (rows - 1);
        let start = row * 79;
        let next = start + 79;
        for (motion, behavior, count, anchor, head) in [
            (
                Motion::GoToLine(row),
                SelectionBehavior::Move,
                1,
                start,
                start,
            ),
            (
                Motion::Word {
                    kind: WordKind::Word,
                    direction: Direction::Forward,
                },
                SelectionBehavior::FromHead,
                1,
                start,
                start + 8,
            ),
            (
                Motion::Line(Direction::Forward),
                SelectionBehavior::Move,
                1,
                next + 8,
                next + 8,
            ),
            (
                Motion::Character(Direction::Forward),
                SelectionBehavior::Move,
                2,
                next + 10,
                next + 10,
            ),
        ] {
            let time = Instant::now();
            let version = document.version();
            let result = execute(
                &mut document,
                version,
                ViewId(1),
                &mut cursors,
                Command::Move {
                    motion,
                    behavior,
                    count,
                },
            )?;
            latency.push(time.elapsed().as_micros());
            assert!(result.document_change.is_none());
            assert_eq!(result.unmatched, 0);
            assert_eq!(
                cursors.selections().as_slice(),
                &[Selection::new(
                    ByteOffset::new(anchor),
                    ByteOffset::new(head)
                )]
            );
        }
    }
    let total_ms = elapsed.elapsed().as_millis();
    latency.sort_unstable();
    assert_eq!(document.version().revision.get(), 0);
    assert_eq!(document.undo_depth(), 0);
    assert!(!document.is_modified());
    let p95 = latency[latency.len() * 95 / 100 - 1];
    let max = latency.last().unwrap();
    let over_16ms = latency.iter().filter(|&&us| us > 16_000).count();
    println!(
        "rows={rows} input_bytes={} open_index_ms={open_ms} commands={} total_ms={total_ms} p95_us={p95} max_us={max} over_16ms={over_16ms} peak_rss_kib={} all_positions_match=true",
        base.byte_len(),
        latency.len(),
        peak_rss_kib().map_or_else(|| "unavailable".to_owned(), |n| n.to_string()),
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let first = args.next().ok_or("expected row count")?;
    let document_mode = first == "--document";
    let commands_mode = first == "--commands";
    let rows: u64 = if document_mode || commands_mode {
        args.next().ok_or("expected row count")?
    } else {
        first
    }
    .parse()?;
    // IDs stay fixed-width, fixture sizes and row offsets remain predictable.
    if !(1000..=99_999_999).contains(&rows) {
        return Err("row count must be between 1000 and 99999999".into());
    }
    if document_mode && rows < 10_000 {
        return Err("document trial needs at least 10000 rows for distinct selections".into());
    }
    let parent = args
        .next()
        .map(PathBuf::from)
        .unwrap_or(env::current_dir()?);
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let work = WorkDirectory::new(&parent)?;
    let source = work.0.join("source.csv");
    let output = work.0.join("output.csv");
    let cache = work.0.join("cache");
    fs::create_dir(&cache)?;
    generate(&source, rows)?;
    let input_bytes = fs::metadata(&source)?.len();
    assert_eq!(input_bytes, rows * 79);

    let t = Instant::now();
    let base = TextBuffer::snapshot(&source, &cache, |_| true)?;
    let open_ms = t.elapsed().as_millis();
    assert_eq!(base.byte_len(), input_bytes);
    assert_eq!(base.line_count(), rows + 1);

    if commands_mode {
        benchmark_commands(&base, rows, open_ms)?;
        drop(base);
        assert_eq!(fs::read_dir(&cache)?.count(), 0);
        println!("snapshot_cleanup=true");
        return Ok(());
    }

    let t = Instant::now();
    for i in 0..1000 {
        let index = (i * 104729) % rows;
        let line = base.read(base.line_range(LineIndex::new(index))?)?;
        assert!(line.starts_with(&format!("{index:08},")));
    }
    let reads_ms = t.elapsed().as_millis();

    let plan: BTreeMap<u64, u64> = (0..1000).map(|i| (i * rows / 1000, i % 5)).collect();
    let t = Instant::now();
    let mut edits = Vec::new();
    for (&line, &op) in &plan {
        let original = base.line_range(LineIndex::new(line))?;
        let start = original.start().get();
        edits.push(match op {
            0 => Edit::new(range(start, start), "α,"),
            1 => Edit::new(range(start, start + 1), ""),
            2 => Edit::new(range(start + 8, start + 8), "\n"),
            3 => Edit::new(original, "zmiana,🙂\r\n"),
            _ => Edit::new(original, ""),
        });
    }
    let mut undo_us = 0;
    let mut redo_us = 0;
    let mut undo_verified = false;
    let edited;
    let edits_ms;
    if document_mode {
        let mut document = Document::new(DocumentId(1), base.clone(), HistoryLimits::default());
        let view = ViewId(1);
        let selections = SelectionSet::new(
            document.text(),
            edits
                .iter()
                .map(|edit| Selection::new(edit.range.start(), edit.range.end()))
                .collect(),
            500,
        )?;
        assert_eq!(selections.as_slice().len(), 1000);
        let outcome = document.commit(Transaction {
            expected: document.version(),
            view,
            selections: selections.clone(),
            edits,
            after: SelectionAfter::ReplacementEnds,
            group: None,
        })?;
        edits_ms = t.elapsed().as_millis();
        assert_eq!(document.undo_depth(), 1);
        assert!(document.is_modified());
        assert_eq!(outcome.selections.as_slice().len(), 1000);
        let start = Instant::now();
        let undone = document.undo(document.version(), view)?.unwrap();
        undo_us = start.elapsed().as_micros();
        assert_eq!(undone.selections, selections);
        assert!(!document.is_modified());
        assert_eq!(document.text().byte_len(), input_bytes);
        let mut original = BufReader::with_capacity(1024 * 1024, File::open(&source)?);
        let mut bytes = Vec::new();
        document
            .text()
            .visit_chunks(range(0, input_bytes), |chunk| {
                bytes.resize(chunk.len(), 0);
                original.read_exact(&mut bytes)?;
                assert_eq!(bytes, chunk.as_bytes());
                Ok(())
            })?;
        assert!(original.fill_buf()?.is_empty());
        undo_verified = true;
        let start = Instant::now();
        let redone = document.redo(document.version(), view)?.unwrap();
        redo_us = start.elapsed().as_micros();
        assert_eq!(redone.selections, outcome.selections);
        assert!(document.is_modified());
        assert_eq!(document.version().revision.get(), 3);
        edited = document.text().clone();
    } else {
        edited = base.apply_edits(&edits)?;
        edits_ms = t.elapsed().as_millis();
    }
    assert_eq!(base.byte_len(), input_bytes);
    assert_eq!(base.line_count(), rows + 1);
    assert_eq!(edited.line_count(), rows + 1);

    let t = Instant::now();
    let mut out = BufWriter::with_capacity(1024 * 1024, File::create(&output)?);
    edited.write_to(&mut out)?;
    out.flush()?;
    drop(out);
    let save_ms = t.elapsed().as_millis();
    let t = Instant::now();
    verify(&source, &output, rows, &plan)?;
    let verify_ms = t.elapsed().as_millis();
    let output_bytes = fs::metadata(&output)?.len();
    assert_eq!(output_bytes, edited.byte_len());
    // Old and edited revisions share the private file. Only the last one
    // releases it; the original source is never used as editable backing.
    drop(base);
    assert_eq!(fs::read_dir(&cache)?.count(), 1);
    drop(edited);
    assert_eq!(fs::read_dir(&cache)?.count(), 0);
    if document_mode {
        println!(
            "document_mode=true selections=1000 undo_us={undo_us} redo_us={redo_us} undo_full_match={undo_verified}"
        );
    }
    println!(
        "rows={rows} input_bytes={input_bytes} output_bytes={output_bytes} open_index_ms={open_ms} reads_1000_ms={reads_ms} batch_1000_ms={edits_ms} save_ms={save_ms} verify_ms={verify_ms} peak_rss_kib={} full_output_match=true snapshot_cleanup=true",
        peak_rss_kib().map_or_else(|| "unavailable".to_owned(), |n| n.to_string())
    );
    Ok(())
}
