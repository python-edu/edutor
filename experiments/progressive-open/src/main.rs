//! Simulated UI pressure: submissions never wait for the copy/index worker.
use edutor_progressive_open::{Browser, Frame, Motion};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Read, Write},
    path::Path,
    thread,
    time::{Duration, Instant},
};

const ROW_BYTES: u64 = 79;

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

fn wait_frame(browser: &Browser, id: u64, deadline: Instant) -> io::Result<Option<Frame>> {
    loop {
        if let Some((request, result)) = browser.poll() {
            assert_eq!(request, id);
            return result.map(Some);
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        thread::sleep(Duration::from_micros(100));
    }
}

fn verify_frame(frame: &Frame, row: u64, rows: u64) {
    assert_eq!(frame.anchor, row * ROW_BYTES);
    assert!(!frame.truncated);
    let count = (rows - row + 1).min(40);
    assert_eq!(frame.rows.len() as u64, count);
    for (index, actual) in frame.rows.iter().enumerate() {
        let number = row + index as u64;
        if number == rows {
            assert!(actual.is_empty());
        } else {
            let expected = format!(
                "{number:08},123456.123456,234567.234567,345678.345678,456789.456789,567890.567890"
            );
            assert_eq!(actual, expected.as_bytes());
        }
    }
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

fn equal_files(a: &Path, b: &Path) -> io::Result<()> {
    let mut a = File::open(a)?;
    let mut b = File::open(b)?;
    let n = a.metadata()?.len();
    assert_eq!(n, b.metadata()?.len());
    let mut x = vec![0; 1024 * 1024];
    let mut y = vec![0; 1024 * 1024];
    let mut left = n;
    while left > 0 {
        let count = left.min(x.len() as u64) as usize;
        a.read_exact(&mut x[..count])?;
        b.read_exact(&mut y[..count])?;
        assert_eq!(&x[..count], &y[..count]);
        left -= count as u64;
    }
    Ok(())
}

struct Stats {
    timely_us: Vec<u128>,
    request_us_max: u128,
    missed: usize,
    before_copy: usize,
    beyond_frontier: usize,
}

fn exercise(
    browser: &mut Browser,
    rows: u64,
    row: &mut u64,
    motions: impl Iterator<Item = Motion>,
    interval: Duration,
) -> io::Result<()> {
    let mut stats = Stats {
        timely_us: Vec::new(),
        request_us_max: 0,
        missed: 0,
        before_copy: 0,
        beyond_frontier: 0,
    };
    let mut last_id = 0;
    for motion in motions {
        *row = match motion {
            Motion::Scroll(delta) => row.saturating_add_signed(delta).min(rows),
            Motion::Jump(offset) => offset.div_ceil(ROW_BYTES).min(rows),
        };
        let start = Instant::now();
        last_id = browser.request(motion)?;
        stats.request_us_max = stats.request_us_max.max(start.elapsed().as_micros());
        let deadline = start + interval;
        let frontier = browser.copied_bytes();
        if frontier < browser.len {
            stats.before_copy += 1;
            if *row * ROW_BYTES >= frontier {
                stats.beyond_frontier += 1;
            }
        }
        if let Some(frame) = wait_frame(browser, last_id, deadline)? {
            let latency = start.elapsed().as_micros();
            verify_frame(&frame, *row, rows);
            if latency <= interval.as_micros() {
                stats.timely_us.push(latency);
            } else {
                stats.missed += 1;
            }
        } else {
            stats.missed += 1;
        }
        thread::sleep(deadline.saturating_duration_since(Instant::now()));
    }
    // A missed frame must not mean a lost relative scroll operation.
    if last_id != 0
        && let Some(frame) =
            wait_frame(browser, last_id, Instant::now() + Duration::from_millis(30))?
    {
        verify_frame(&frame, *row, rows);
    }
    // Force a final no-op view and verify cumulative scroll correctness.
    let id = browser.request(Motion::Scroll(0))?;
    let frame = wait_frame(browser, id, Instant::now() + Duration::from_secs(5))?
        .ok_or_else(|| io::Error::other("final frame timeout"))?;
    verify_frame(&frame, *row, rows);
    stats.timely_us.sort_unstable();
    let timely = stats.timely_us.len();
    let p95 = if timely == 0 {
        0
    } else {
        stats.timely_us[(timely * 95).div_ceil(100) - 1]
    };
    println!(
        "period_us={} requests={} timely_frames={timely} missed_or_superseded={} timely_p95_us={p95} timely_max_us={} submit_max_us={} requests_before_copy_complete={} requests_beyond_frontier={} final_anchor={} exact=true",
        interval.as_micros(),
        timely + stats.missed,
        stats.missed,
        stats.timely_us.last().copied().unwrap_or(0),
        stats.request_us_max,
        stats.before_copy,
        stats.beyond_frontier,
        frame.anchor
    );
    Ok(())
}

fn bench(source: &Path, snapshot: &Path, rows: u64) -> io::Result<()> {
    assert!(rows >= 100_000);
    let start = Instant::now();
    let mut browser = Browser::open(source, snapshot)?;
    assert_eq!(browser.len, rows * ROW_BYTES);
    let id = browser.request(Motion::Jump(0))?;
    let frame = wait_frame(&browser, id, Instant::now() + Duration::from_secs(5))?
        .ok_or_else(|| io::Error::other("initial frame timeout"))?;
    let first_us = start.elapsed().as_micros();
    verify_frame(&frame, 0, rows);
    println!(
        "rows={rows} input_bytes={} first_frame_us={first_us} copied_bytes_at_first_frame={}",
        browser.len,
        browser.copied_bytes()
    );

    // Immediately seek near EOF, while the initial copy/index is still young.
    let target = rows - 100;
    let frontier = browser.copied_bytes();
    let jump_start = Instant::now();
    let id = browser.request(Motion::Jump(target * ROW_BYTES))?;
    let frame = wait_frame(&browser, id, Instant::now() + Duration::from_secs(5))?
        .ok_or_else(|| io::Error::other("early jump timeout"))?;
    verify_frame(&frame, target, rows);
    println!(
        "early_jump_target_byte={} frontier_before_jump={frontier} early_jump_us={} exact=true",
        frame.anchor,
        jump_start.elapsed().as_micros()
    );
    let id = browser.request(Motion::Jump(0))?;
    verify_frame(
        &wait_frame(&browser, id, Instant::now() + Duration::from_secs(5))?.unwrap(),
        0,
        rows,
    );
    let mut row = 0;
    // 120 Hz, 100 physical rows per input event; reversal exercises backward cache.
    let motions =
        (0..360).map(|i| Motion::Scroll(if (160..240).contains(&i) { -100 } else { 100 }));
    exercise(
        &mut browser,
        rows,
        &mut row,
        motions,
        Duration::from_micros(8333),
    )?;
    // 60 Hz jumps to byte positions distributed over the entire input, including
    // positions far beyond the cumulative index frontier.
    let motions = (0..120).map(|i| {
        let target = (i * 104729 + rows / 2) % (rows - 40);
        Motion::Jump(target * ROW_BYTES)
    });
    exercise(
        &mut browser,
        rows,
        &mut row,
        motions,
        Duration::from_micros(16667),
    )?;

    // Burst: 1,000 queued events without waiting for intermediate frames.
    let burst_start = Instant::now();
    // Reset so the burst never clamps at EOF.
    let mut id = browser.request(Motion::Jump(0))?;
    for _ in 0..1000 {
        id = browser.request(Motion::Scroll(20))?;
    }
    let submit_us = burst_start.elapsed().as_micros();
    let frame = wait_frame(&browser, id, Instant::now() + Duration::from_secs(5))?
        .ok_or_else(|| io::Error::other("burst frame timeout"))?;
    verify_frame(&frame, 20_000, rows);
    println!(
        "burst_requests=1000 burst_submit_us={submit_us} burst_final_us={} burst_anchor={} exact=true",
        burst_start.elapsed().as_micros(),
        frame.anchor
    );

    let index = browser.finish_copy()?;
    let total_ms = start.elapsed().as_millis();
    assert_eq!(index.lines, rows + 1);
    assert_eq!(index.offsets.len() as u64, rows / 256 + 1);
    for (i, &offset) in index.offsets.iter().enumerate() {
        assert_eq!(offset, i as u64 * 256 * ROW_BYTES);
    }
    equal_files(source, snapshot)?;
    println!(
        "snapshot_join_elapsed_ms={total_ms} indexed_rows={} peak_rss_kib={} full_snapshot_match=true",
        index.lines - 1,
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
        [cmd, input, snapshot, rows] if cmd == "bench" => bench(
            Path::new(input),
            Path::new(snapshot),
            rows.parse().map_err(io::Error::other)?,
        ),
        _ => Err(io::Error::other(
            "generate INPUT ROWS | bench INPUT SNAPSHOT ROWS",
        )),
    }
}
