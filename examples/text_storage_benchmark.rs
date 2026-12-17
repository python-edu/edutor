//! Reproducible, dependency-free verification of the actual production buffer.
//! Usage: cargo run --release --example text_storage_benchmark -- ROWS [WORK_DIR]
use edutor::text::{ByteRange, Edit, LineIndex, TextBuffer};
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let rows: u64 = args.next().ok_or("expected row count")?.parse()?;
    // IDs stay fixed-width, fixture sizes and row offsets remain predictable.
    if !(1000..=99_999_999).contains(&rows) {
        return Err("row count must be between 1000 and 99999999".into());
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
    let edited = base.apply_edits(&edits)?;
    let edits_ms = t.elapsed().as_millis();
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
    println!(
        "rows={rows} input_bytes={input_bytes} output_bytes={output_bytes} open_index_ms={open_ms} reads_1000_ms={reads_ms} batch_1000_ms={edits_ms} save_ms={save_ms} verify_ms={verify_ms} peak_rss_kib={} full_output_match=true snapshot_cleanup=true",
        peak_rss_kib().map_or_else(|| "unavailable".to_owned(), |n| n.to_string())
    );
    Ok(())
}
