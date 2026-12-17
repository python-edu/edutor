//! An isolated storage experiment, not the editor's production buffer.

use ropey::Rope;
use std::collections::BTreeMap;
use std::env;
use std::fs::{File, read_to_string};
use std::io::{self, BufRead, BufReader, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Instant;

const INDEX_STRIDE: usize = 256;
const OPERATIONS: usize = 1_000;
const NEEDLE: &str = "ground";

/// Generate variable-width UTF-8 measurement records.
fn generate(path: &Path, rows: usize) -> io::Result<()> {
    let mut output = BufWriter::new(File::create(path)?);
    writeln!(
        output,
        "id,easting,northing,elevation,intensity,class,description"
    )?;
    for id in 1..rows {
        let class = if id % 3 == 0 { "ground" } else { "vegetation" };
        let description = if id % 7 == 0 {
            "Łąka, źródło"
        } else {
            "reference measurement"
        };
        writeln!(
            output,
            "{id},{:.4},{:.4},{:.3},{},{class},\"{description}\"",
            500_000.0 + (id % 9_973) as f64 / 10.0,
            5_500_000.0 + (id % 8_191) as f64 / 10.0,
            100.0 + (id % 1_013) as f64 / 100.0,
            id % 65_536
        )?;
    }
    output.flush()
}

/// A read-only original file, sparse row offsets and a map of edited rows.
/// The original file must remain stable during this experiment.
/// This model deliberately does not implement arbitrary multiline edits.
struct FileRows {
    source: BufReader<File>,
    index: Vec<u64>,
    edits: BTreeMap<usize, String>,
    rows: usize,
}

impl FileRows {
    fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            source: BufReader::new(File::open(path)?),
            index: Vec::new(),
            edits: BTreeMap::new(),
            rows: 0,
        })
    }

    fn preview(&mut self, count: usize) -> io::Result<()> {
        self.source.seek(SeekFrom::Start(0))?;
        let mut line = String::new();
        for _ in 0..count {
            line.clear();
            if self.source.read_line(&mut line)? == 0 {
                break;
            }
            std::hint::black_box(line.bytes().fold(0u64, |sum, byte| sum + u64::from(byte)));
        }
        Ok(())
    }

    fn build_index(&mut self) -> io::Result<()> {
        self.source.seek(SeekFrom::Start(0))?;
        self.index.clear();
        self.rows = 0;
        let mut offset = 0u64;
        let mut line = String::new();
        loop {
            line.clear();
            let bytes = self.source.read_line(&mut line)?;
            if bytes == 0 {
                break;
            }
            if self.rows.is_multiple_of(INDEX_STRIDE) {
                self.index.push(offset);
            }
            offset += bytes as u64;
            self.rows += 1;
        }
        Ok(())
    }

    fn line(&mut self, row: usize) -> io::Result<String> {
        if row >= self.rows {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "row out of range",
            ));
        }
        if let Some(edited) = self.edits.get(&row) {
            return Ok(edited.clone());
        }
        self.source
            .seek(SeekFrom::Start(self.index[row / INDEX_STRIDE]))?;
        let mut line = String::new();
        for _ in 0..=row % INDEX_STRIDE {
            line.clear();
            if self.source.read_line(&mut line)? == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "source changed",
                ));
            }
        }
        Ok(line)
    }

    fn edit(&mut self, row: usize) -> io::Result<()> {
        let line = self.line(row)?;
        self.edits.insert(row, format!("EDITED,{line}"));
        Ok(())
    }

    fn visit_rows(&mut self, mut visit: impl FnMut(&str) -> io::Result<()>) -> io::Result<()> {
        self.source.seek(SeekFrom::Start(0))?;
        let mut line = String::new();
        let mut row = 0;
        loop {
            line.clear();
            if self.source.read_line(&mut line)? == 0 {
                break;
            }
            let text = self.edits.get(&row).map(String::as_str).unwrap_or(&line);
            visit(text)?;
            row += 1;
        }
        Ok(())
    }
}

/// Identical deterministic row sequence for both storage strategies.
fn positions(rows: usize) -> Vec<usize> {
    let mut state = 17u64;
    let mut result = vec![0, rows / 2, rows - 1];
    while result.len() < OPERATIONS {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        result.push((state % rows as u64) as usize);
    }
    result
}

fn peak_rss_kib() -> io::Result<u64> {
    let status = read_to_string("/proc/self/status")?;
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|value| value.split_whitespace().next())
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| io::Error::other("VmHWM is unavailable"))
}

fn report_time(label: &str, start: Instant) {
    println!("{label}_ms={:.3}", start.elapsed().as_secs_f64() * 1_000.0);
}

fn rope_bench(input: &Path, output: &Path, rows: usize) -> io::Result<()> {
    let start = Instant::now();
    let mut rope = Rope::from_reader(BufReader::new(File::open(input)?))?;
    report_time("open_index", start);
    let first_screen_start = start;
    for line in rope.lines().take(40) {
        std::hint::black_box(
            line.chunks()
                .flat_map(str::bytes)
                .fold(0u64, |sum, byte| sum + u64::from(byte)),
        );
    }
    report_time("first_screen", first_screen_start);
    let positions = positions(rows);
    let start = Instant::now();
    let mut read_bytes = 0;
    let mut read_checksum = 0u64;
    for &row in &positions {
        let line = rope.line(row);
        read_bytes += line.len_bytes();
        read_checksum += line
            .chunks()
            .flat_map(str::bytes)
            .map(u64::from)
            .sum::<u64>();
    }
    report_time("random_reads", start);
    let start = Instant::now();
    for &row in &positions {
        let offset = rope.line_to_char(row);
        rope.insert(offset, "EDITED,");
    }
    report_time("edits", start);
    let start = Instant::now();
    let matches = rope
        .lines()
        .filter(|line| match line.as_str() {
            Some(text) => text.contains(NEEDLE),
            None => line.to_string().contains(NEEDLE),
        })
        .count();
    report_time("search", start);
    let start = Instant::now();
    let mut writer = BufWriter::new(File::create(output)?);
    rope.write_to(&mut writer)?;
    writer.flush()?;
    report_time("save", start);
    println!("read_bytes={read_bytes}\nread_checksum={read_checksum}\nmatches={matches}");
    Ok(())
}

fn file_bench(input: &Path, output: &Path, rows: usize) -> io::Result<()> {
    let start = Instant::now();
    let mut storage = FileRows::open(input)?;
    storage.preview(40)?;
    report_time("first_screen", start);
    let start = Instant::now();
    storage.build_index()?;
    report_time("open_index", start);
    if storage.rows != rows {
        return Err(io::Error::other("unexpected fixture row count"));
    }
    let positions = positions(rows);
    let start = Instant::now();
    let mut read_bytes = 0;
    let mut read_checksum = 0u64;
    for &row in &positions {
        let line = storage.line(row)?;
        read_bytes += line.len();
        read_checksum += line.bytes().map(u64::from).sum::<u64>();
    }
    report_time("random_reads", start);
    let start = Instant::now();
    for &row in &positions {
        storage.edit(row)?;
    }
    report_time("edits", start);
    let start = Instant::now();
    let mut matches = 0;
    storage.visit_rows(|line| {
        if line.contains(NEEDLE) {
            matches += 1;
        }
        Ok(())
    })?;
    report_time("search", start);
    let start = Instant::now();
    let mut writer = BufWriter::new(File::create(output)?);
    storage.visit_rows(|line| writer.write_all(line.as_bytes()))?;
    writer.flush()?;
    report_time("save", start);
    println!("read_bytes={read_bytes}\nread_checksum={read_checksum}\nmatches={matches}");
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [mode, input, rows] if mode == "generate" => generate(Path::new(input), rows.parse()?)?,
        [mode, input, output, rows] if mode == "rope" || mode == "file" => {
            let rows = rows.parse()?;
            if rows == 0 {
                return Err("row count must be positive".into());
            }
            if mode == "rope" {
                rope_bench(Path::new(input), Path::new(output), rows)?;
            } else {
                file_bench(Path::new(input), Path::new(output), rows)?;
            }
            println!("peak_rss_kib={}", peak_rss_kib()?);
        }
        _ => {
            return Err(
                "usage: edutor-storage-bench generate INPUT ROWS | rope|file INPUT OUTPUT ROWS"
                    .into(),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn file_index_and_edits_preserve_unicode_and_line_endings() -> io::Result<()> {
        let path = env::temp_dir().join(format!("edutor-storage-test-{}.txt", std::process::id()));
        fs::write(&path, "first\r\nŁąka\nlast")?;
        let result = (|| {
            let mut rows = FileRows::open(&path)?;
            rows.build_index()?;
            assert_eq!(rows.rows, 3);
            assert_eq!(rows.line(0)?, "first\r\n");
            assert_eq!(rows.line(1)?, "Łąka\n");
            assert_eq!(rows.line(2)?, "last");
            rows.edit(1)?;
            assert_eq!(rows.line(1)?, "EDITED,Łąka\n");
            let mut output = String::new();
            rows.visit_rows(|line| {
                output.push_str(line);
                Ok(())
            })?;
            assert_eq!(output, "first\r\nEDITED,Łąka\nlast");
            Ok(())
        })();
        fs::remove_file(path)?;
        result
    }
}
