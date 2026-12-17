//! Simulated early editing on exact captured viewport bytes, with a persistent
//! snapshot prepared independently. A streaming oracle checks the entire result.
use edutor_early_edit::{Journal, Preparation, handoff};
use edutor_progressive_open::{Browser, Frame, Motion};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
    path::Path,
    thread,
    time::{Duration, Instant},
};

const ROW: u64 = 79;

fn generate(path: &Path, rows: u64) -> io::Result<()> {
    let mut out = BufWriter::with_capacity(
        1024 * 1024,
        OpenOptions::new().write(true).create_new(true).open(path)?,
    );
    for row in 0..rows {
        writeln!(
            out,
            "{row:08},123456.123456,234567.234567,345678.345678,456789.456789,567890.567890"
        )?;
    }
    out.flush()
}

fn frame(browser: &mut Browser, motion: Motion) -> io::Result<Frame> {
    let id = browser.request(motion)?;
    let start = Instant::now();
    loop {
        if let Some((request, result)) = browser.poll() {
            assert_eq!(request, id);
            return result;
        }
        if start.elapsed() > Duration::from_secs(5) {
            return Err(io::Error::other("viewport timeout"));
        }
        thread::sleep(Duration::from_micros(100));
    }
}

fn first_row(frame: &Frame) -> Vec<u8> {
    assert!(!frame.truncated);
    let mut bytes = frame.rows[0].clone();
    bytes.push(b'\n');
    assert_eq!(bytes.len() as u64, ROW);
    bytes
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

fn verify(source: &Path, output: &Path, rows: u64, far: u64) -> io::Result<()> {
    let mut input = BufReader::with_capacity(1024 * 1024, File::open(source)?);
    let mut actual = BufReader::with_capacity(1024 * 1024, File::open(output)?);
    let mut row = Vec::new();
    let mut expected = Vec::new();
    let mut bytes = Vec::new();
    for i in 0..rows {
        row.clear();
        assert_ne!(input.read_until(b'\n', &mut row)?, 0);
        expected.clear();
        if i == 0 {
            expected.extend_from_slice("α,".as_bytes());
            expected.extend(std::iter::repeat_n(b'x', 1000));
            expected.extend_from_slice(&row);
        } else if i == far {
            expected.extend_from_slice("zmiana,🙂\r\nnowy wiersz\n".as_bytes());
        } else {
            expected.extend_from_slice(&row);
        }
        bytes.resize(expected.len(), 0);
        actual.read_exact(&mut bytes)?;
        assert_eq!(bytes, expected, "row {i}");
    }
    assert!(input.fill_buf()?.is_empty());
    assert!(actual.fill_buf()?.is_empty());
    Ok(())
}

fn bench(source: &Path, snapshot: &Path, output: &Path, rows: u64) -> io::Result<()> {
    assert!(rows >= 100_000);
    let start = Instant::now();
    let mut browser = Browser::open(source, snapshot)?;
    let preparation = Preparation::start(&mut browser, snapshot)?;
    let mut journal = Journal::default();
    let visible = frame(&mut browser, Motion::Jump(0))?;
    let first_frame_us = start.elapsed().as_micros();
    assert_eq!(visible.anchor, 0);
    let original = first_row(&visible);
    journal.capture_visible(&browser, 0, &original)?;
    journal.replace(0, 0..0, "α,")?;
    let first_edit_us = start.elapsed().as_micros();
    let copied_first_edit = browser.copied_bytes();
    assert_eq!(journal.text(0)?.read_range(0..3)?, "α,".as_bytes());

    let edits_start = Instant::now();
    for i in 0..1000 {
        journal.replace(0, 3 + i..3 + i, "x")?;
    }
    let thousand_us = edits_start.elapsed().as_micros();
    assert_eq!(journal.text(0)?.len(), ROW + 1003);
    let far = rows - 100;
    let before_far = browser.copied_bytes();
    let far_start = Instant::now();
    let visible = frame(&mut browser, Motion::Jump(far * ROW))?;
    assert_eq!(visible.anchor, far * ROW);
    journal.capture_visible(&browser, visible.anchor, &first_row(&visible))?;
    journal.replace(visible.anchor, 0..ROW, "zmiana,🙂\r\nnowy wiersz\n")?;
    let far_edit_us = far_start.elapsed().as_micros();
    assert!(journal.undo());
    assert_eq!(journal.text(visible.anchor)?.len(), ROW);
    assert!(journal.redo());
    assert_eq!(journal.text(visible.anchor)?.read_range(0..6)?, b"zmiana");

    // Browse again, preserving pending text in both captured windows.
    let revisited = frame(&mut browser, Motion::Jump(0))?;
    journal.capture_visible(&browser, 0, &first_row(&revisited))?;
    assert_eq!(journal.text(0)?.len(), ROW + 1003);
    println!(
        "rows={rows} input_bytes={} first_frame_us={first_frame_us} first_edit_us={first_edit_us} copied_bytes_at_first_edit={copied_first_edit} local_edits_1000_us={thousand_us} far_edit_us={far_edit_us} far_anchor={} copied_before_far={before_far} revisit_preserved=true",
        browser.len,
        far * ROW
    );

    let base = loop {
        if let Some(result) = preparation.poll() {
            break result?;
        }
        thread::sleep(Duration::from_millis(1));
    };
    let ready_ms = start.elapsed().as_millis();
    assert_eq!(base.len(), rows * ROW);
    assert_eq!(base.line_count(), rows + 1);
    let t = Instant::now();
    let edited = handoff(&browser, &journal, &base)?;
    let handoff_us = t.elapsed().as_micros();
    assert_eq!(base.len(), rows * ROW); // the old revision remains unchanged
    assert_eq!(edited.line_count(), rows + 2);
    assert_eq!(base.read_range(0..ROW)?, original);

    let t = Instant::now();
    let mut out = BufWriter::with_capacity(
        1024 * 1024,
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(output)?,
    );
    edited.write_to(&mut out)?;
    out.flush()?;
    drop(out);
    let save_ms = t.elapsed().as_millis();
    verify(source, output, rows, far)?;
    println!(
        "prepared_ms={ready_ms} handoff_us={handoff_us} save_ms={save_ms} peak_rss_kib={} full_output_match=true old_revision_preserved=true",
        peak_rss_kib()
    );
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, input, rows] if cmd == "generate" => {
            generate(Path::new(input), rows.parse().map_err(io::Error::other)?)
        }
        [cmd, input, snapshot, output, rows] if cmd == "bench" => bench(
            Path::new(input),
            Path::new(snapshot),
            Path::new(output),
            rows.parse().map_err(io::Error::other)?,
        ),
        _ => Err(io::Error::other(
            "generate INPUT ROWS | bench INPUT SNAPSHOT OUTPUT ROWS",
        )),
    }
}
