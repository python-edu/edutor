//! Reproducible large-file trial. Input generation is separate from measurement.
use edutor_piece_experiment::Text;
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
    path::Path,
    time::Instant,
};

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

fn peak_rss_kib() -> u64 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|line| line.starts_with("VmHWM:"))
                .and_then(|line| line.split_whitespace().nth(1)?.parse().ok())
        })
        .unwrap_or(0)
}

fn run(source: &Path, snapshot: &Path, output: &Path, rows: u64) -> io::Result<()> {
    if rows < 1_000 {
        return Err(io::Error::other("need >= 1000 rows"));
    }
    let bytes = fs::metadata(source)?.len();
    let t = Instant::now();
    let old = Text::snapshot_file(source, snapshot)?;
    let open_ms = t.elapsed().as_millis();
    assert_eq!(old.line_count(), rows + 1);
    let mut text = old.clone();
    let t = Instant::now();
    let mut total_read = 0;
    for i in 0..1000 {
        let line = (i * 104729) % rows;
        total_read += text.read_range(text.line_range(line)?)?.len();
    }
    let reads_ms = t.elapsed().as_millis();
    assert!(total_read > 0);
    // Distinct, evenly spread original rows. Descending order preserves earlier offsets.
    let plan: BTreeMap<u64, u64> = (0..1000).map(|i| (i * rows / 1000, i % 5)).collect();
    let t = Instant::now();
    for (&line, &op) in plan.iter().rev() {
        let range = text.line_range(line)?;
        text = match op {
            0 => text.replace(range.start..range.start, "α,")?,
            1 => text.replace(range.start..range.start + 1, "")?,
            2 => text.replace(range.start + 8..range.start + 8, "\n")?,
            3 => text.replace(range, "zmiana,🙂\r\n")?,
            _ => text.replace(range, "")?,
        };
    }
    let edits_ms = t.elapsed().as_millis();
    assert_eq!(text.line_count(), rows + 1);
    assert_eq!(old.len(), bytes);
    assert_eq!(old.line_count(), rows + 1);

    let t = Instant::now();
    let mut out = BufWriter::with_capacity(1024 * 1024, File::create(output)?);
    text.write_to(&mut out)?;
    out.flush()?;
    drop(out);
    let save_ms = t.elapsed().as_millis();
    assert_eq!(fs::metadata(output)?.len(), text.len());

    // Verify every byte against an independent streaming row-based oracle.
    let t = Instant::now();
    let mut original = BufReader::with_capacity(1024 * 1024, File::open(source)?);
    let mut actual = BufReader::with_capacity(1024 * 1024, File::open(output)?);
    let mut row = Vec::new();
    let mut expected = Vec::new();
    let mut observed = Vec::new();
    for i in 0..rows {
        row.clear();
        assert_ne!(original.read_until(b'\n', &mut row)?, 0);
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
        assert_eq!(observed, expected, "row {i}");
    }
    assert!(original.fill_buf()?.is_empty());
    assert!(actual.fill_buf()?.is_empty());
    let verify_ms = t.elapsed().as_millis();
    println!(
        "rows={rows} input_bytes={bytes} output_bytes={} logical_lines={} open_ms={open_ms} reads_1000_ms={reads_ms} edits_1000_ms={edits_ms} save_ms={save_ms} verify_ms={verify_ms} peak_rss_kib={} full_output_match=true",
        text.len(),
        text.line_count(),
        peak_rss_kib()
    );
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, path, rows] if cmd == "generate" => {
            generate(Path::new(path), rows.parse().map_err(io::Error::other)?)
        }
        [cmd, source, snapshot, output, rows] if cmd == "bench" => run(
            Path::new(source),
            Path::new(snapshot),
            Path::new(output),
            rows.parse().map_err(io::Error::other)?,
        ),
        _ => Err(io::Error::other(
            "generate INPUT ROWS | bench INPUT SNAPSHOT OUTPUT ROWS",
        )),
    }
}
