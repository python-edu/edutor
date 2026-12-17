use super::*;
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

fn range(start: usize, end: usize) -> ByteRange {
    ByteRange::from_bytes(start as u64, end as u64).unwrap()
}

fn contents(text: &TextBuffer) -> String {
    text.read(ByteRange::from_bytes(0, text.byte_len()).unwrap())
        .unwrap()
}

fn assert_text(text: &TextBuffer, expected: &str) {
    assert_eq!(text.byte_len(), expected.len() as u64);
    assert_eq!(contents(text), expected);
    let starts: Vec<usize> = std::iter::once(0)
        .chain(
            expected
                .bytes()
                .enumerate()
                .filter(|&(_, b)| b == b'\n')
                .map(|(i, _)| i + 1),
        )
        .collect();
    assert_eq!(text.line_count(), starts.len() as u64);
    let stride = (starts.len() / 128).max(1);
    for (i, start) in starts.iter().enumerate().step_by(stride) {
        let line = LineIndex::new(i as u64);
        assert_eq!(text.line_start(line).unwrap().get(), *start as u64);
        let end = starts.get(i + 1).copied().unwrap_or(expected.len());
        assert_eq!(text.line_range(line).unwrap(), range(*start, end));
        assert_eq!(text.line_of(ByteOffset::new(*start as u64)).unwrap(), line);
    }
    assert_eq!(
        text.line_of(ByteOffset::new(text.byte_len()))
            .unwrap()
            .get(),
        text.line_count() - 1
    );
    if let Some(node) = &text.root {
        tree::assert_invariants(node);
    }
}

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "edutor-text-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn fixtures(&self) -> (PathBuf, PathBuf) {
        let cache = self.0.join("cache");
        fs::create_dir(&cache).unwrap();
        (self.0.join("source"), cache)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn empty_and_trailing_line_semantics() {
    let empty = TextBuffer::default();
    assert!(empty.is_empty());
    assert_text(&empty, "");
    let text = empty.replace(range(0, 0), "α🙂\r\nż\n").unwrap();
    assert_text(&text, "α🙂\r\nż\n");
    assert_text(
        &text
            .replace(range(0, text.byte_len() as usize), "")
            .unwrap(),
        "",
    );
    assert_text(&empty, "");
    assert!(matches!(
        text.line_start(LineIndex::new(text.line_count())),
        Err(TextError::InvalidLine(_))
    ));
}

#[test]
fn checked_ranges_offsets_and_boundaries() {
    let text = TextBuffer::from("a🙂\r\nβ");
    assert!(matches!(
        ByteRange::from_bytes(5, 1),
        Err(TextError::InvalidRange { .. })
    ));
    assert!(matches!(
        text.read(range(0, 100)),
        Err(TextError::OutOfBounds(_))
    ));
    assert!(
        matches!(text.replace(range(2, 2), "x"), Err(TextError::InvalidBoundary(offset)) if offset.get() == 2)
    );
    assert!(matches!(
        text.read(range(1, 3)),
        Err(TextError::InvalidBoundary(_))
    ));
    assert!(!text.is_boundary(ByteOffset::new(3)).unwrap());
    assert!(text.is_boundary(ByteOffset::new(5)).unwrap());
    // Byte positions do not pretend to be grapheme/display columns.
    assert_eq!(
        text.byte_position(ByteOffset::new(5)).unwrap(),
        BytePosition {
            line: LineIndex::new(0),
            byte_column: 5
        }
    );
    assert_eq!(
        text.byte_position(ByteOffset::new(7)).unwrap(),
        BytePosition {
            line: LineIndex::new(1),
            byte_column: 0
        }
    );
    assert_text(&text, "a🙂\r\nβ");
}

#[test]
fn batch_original_coordinates_atomicity_and_touching_ranges() {
    let original = TextBuffer::from("first\nsecond\nthird");
    let edits = [
        Edit::new(range(13, 18), "🙂\nlast"),
        Edit::new(range(0, 5), "α"),
        Edit::new(range(6, 12), "2"),
    ];
    let changed = original.apply_edits(&edits).unwrap();
    assert_text(&changed, "α\n2\n🙂\nlast");
    assert_text(&original, "first\nsecond\nthird");
    assert_text(&original.apply_edits(&[]).unwrap(), "first\nsecond\nthird");
    let touching = original
        .apply_edits(&[
            Edit::new(range(0, 2), "A"),
            Edit::new(range(2, 5), "B"),
            Edit::new(range(5, 5), "!"),
        ])
        .unwrap();
    assert_text(&touching, "AB!\nsecond\nthird");
    for invalid_edits in [
        vec![Edit::new(range(0, 5), "x"), Edit::new(range(2, 6), "y")],
        vec![Edit::new(range(0, 0), "x"), Edit::new(range(0, 0), "y")],
        vec![Edit::new(range(0, 5), "x"), Edit::new(range(50, 50), "y")],
    ] {
        assert!(original.apply_edits(&invalid_edits).is_err());
        assert_text(&original, "first\nsecond\nthird");
    }
}

#[test]
fn stream_crosses_chunks_without_splitting_utf8() {
    let expected = format!("{}🙂\r\n{}\n", "a".repeat(CHUNK - 1), "ż".repeat(CHUNK));
    let text = TextBuffer::from(expected.as_str());
    let mut rebuilt = String::new();
    let mut chunks = 0;
    text.visit_chunks(range(0, expected.len()), |chunk| {
        assert!(chunk.len() <= CHUNK + 3);
        chunks += 1;
        rebuilt.push_str(chunk);
        Ok(())
    })
    .unwrap();
    assert!(chunks > 1);
    assert_eq!(rebuilt, expected);
    let mut output = Vec::new();
    text.write_to(&mut output).unwrap();
    assert_eq!(output, expected.as_bytes());
    assert!(matches!(
        text.visit_chunks(range(0, expected.len()), |_| Err(TextError::Cancelled)),
        Err(TextError::Cancelled)
    ));
}

#[test]
fn large_multiline_replacement_crosses_multiple_leaves() {
    let expected = "aa\n".repeat(CHUNK * 4);
    let text = TextBuffer::from(expected.as_str());
    let inserted = "🙂\r\nż";
    let edited = text.replace(range(1000, CHUNK * 8 + 5), inserted).unwrap();
    let mut oracle = expected.clone();
    oracle.replace_range(1000..CHUNK * 8 + 5, inserted);
    assert_text(&edited, &oracle);
    assert_text(&text, &expected);
}

#[test]
fn randomized_edits_match_independent_string_and_tree_invariants() {
    let mut word = 177u64;
    let mut random = |bound: usize| {
        word = word.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((word >> 32) as usize) % bound
    };
    let mut oracle = "zą🙂\n".repeat(12_000);
    let mut text = TextBuffer::from(oracle.as_str());
    let old = text.clone();
    let old_expected = oracle.clone();
    for step in 0..3000 {
        let mut a = random(oracle.len() + 1);
        while !oracle.is_char_boundary(a) {
            a -= 1;
        }
        let mut b = (a + random(64)).min(oracle.len());
        while !oracle.is_char_boundary(b) {
            b -= 1;
        }
        let insertion = ["", "🙂", "abc", "\r\n", "ż\nww", "1234567890"][random(6)];
        text = text.replace(range(a, b), insertion).unwrap();
        oracle.replace_range(a..b, insertion);
        if step % 100 == 0 || step == 2999 {
            assert_text(&text, &oracle);
            // Check a random byte position against an independent LF count.
            let mut offset = random(oracle.len() + 1);
            while !oracle.is_char_boundary(offset) {
                offset -= 1;
            }
            let prefix = &oracle.as_bytes()[..offset];
            let line = prefix.iter().filter(|&&b| b == b'\n').count() as u64;
            let col = prefix
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(offset, |p| offset - p - 1);
            assert_eq!(
                text.byte_position(ByteOffset::new(offset as u64)).unwrap(),
                BytePosition {
                    line: LineIndex::new(line),
                    byte_column: col as u64
                }
            );
        }
    }
    assert_text(&old, &old_expected);
}

#[test]
fn sequential_end_insertions_keep_tree_balanced() {
    let mut text = TextBuffer::default();
    for i in 0..10_000 {
        let offset = if i % 2 == 0 { 0 } else { text.byte_len() };
        text = text
            .replace(ByteRange::at(ByteOffset::new(offset)), "x")
            .unwrap();
    }
    assert_text(&text, &"x".repeat(10_000));
}

#[test]
fn disk_snapshot_lifetime_and_external_source_change() {
    let dir = Temp::new();
    let (source, cache) = dir.fixtures();
    let expected = format!("{}🙂\r\n{}\n", "a".repeat(CHUNK - 1), "ż".repeat(CHUNK));
    fs::write(&source, &expected).unwrap();
    let mut progress = Vec::new();
    let text = TextBuffer::snapshot(&source, &cache, |p| {
        progress.push(p);
        true
    })
    .unwrap();
    assert_eq!(progress.first().unwrap().copied_bytes, 0);
    assert_eq!(progress.last().unwrap().copied_bytes, expected.len() as u64);
    assert!(
        progress
            .windows(2)
            .all(|p| p[0].copied_bytes < p[1].copied_bytes)
    );
    assert_text(&text, &expected);
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 1);
    let edited = text.replace(range(CHUNK - 1, CHUNK + 3), "new\n").unwrap();
    fs::write(&source, "external change").unwrap();
    fs::rename(&source, dir.0.join("renamed")).unwrap();
    let mut oracle = expected.clone();
    oracle.replace_range(CHUNK - 1..CHUNK + 3, "new\n");
    assert_text(&edited, &oracle);
    assert_text(&text, &expected);
    drop(text);
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 1);
    drop(edited);
    assert_eq!(fs::read_dir(cache).unwrap().count(), 0);
}

#[test]
fn disk_snapshot_cancellation_conflict_and_invalid_utf8_cleanup() {
    let dir = Temp::new();
    let (source, cache) = dir.fixtures();
    fs::write(&source, "a".repeat(CHUNK * 2)).unwrap();
    assert!(matches!(
        TextBuffer::snapshot(&source, &cache, |_| false),
        Err(TextError::Cancelled)
    ));
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
    assert!(matches!(
        TextBuffer::snapshot(&source, &cache, |p| p.copied_bytes == 0),
        Err(TextError::Cancelled)
    ));
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
    let result = TextBuffer::snapshot(&source, &cache, |p| {
        if p.copied_bytes > 0 {
            fs::write(&source, "external").unwrap();
        }
        true
    });
    assert!(matches!(result, Err(TextError::SourceChanged)));
    assert_eq!(fs::read(&source).unwrap(), b"external");
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
    fs::write(&source, [0xff]).unwrap();
    assert!(matches!(
        TextBuffer::snapshot(&source, &cache, |_| true),
        Err(TextError::InvalidUtf8(_))
    ));
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
    fs::write(&source, [0xf0, 0x9f]).unwrap(); // truncated UTF-8 at EOF
    assert!(matches!(
        TextBuffer::snapshot(&source, &cache, |_| true),
        Err(TextError::InvalidUtf8(_))
    ));
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
    fs::write(&source, "").unwrap();
    let empty = TextBuffer::snapshot(&source, &cache, |_| true).unwrap();
    assert_text(&empty, "");
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
}

#[test]
fn same_length_external_replacement_rejected_at_handoff() {
    let dir = Temp::new();
    let (source, cache) = dir.fixtures();
    fs::write(&source, "old\n").unwrap();
    let replacement = dir.0.join("replacement");
    fs::write(&replacement, "new\n").unwrap();
    // Rename over source at final progress callback, before final verification.
    #[cfg(unix)]
    {
        let result = TextBuffer::snapshot(&source, &cache, |p| {
            if p.copied_bytes == p.total_bytes {
                fs::rename(&replacement, &source).unwrap();
            }
            true
        });
        assert!(matches!(result, Err(TextError::SourceChanged)));
        assert_eq!(fs::read(&source).unwrap(), b"new\n");
        assert_eq!(fs::read_dir(cache).unwrap().count(), 0);
    }
    // Windows replacement semantics require a dedicated platform test.
    #[cfg(not(unix))]
    let _ = (cache, replacement);
}

#[test]
fn streamed_io_errors_do_not_modify_revision() {
    struct Fails;
    impl Write for Fails {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("deliberate output failure"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let text = TextBuffer::from("a\r\nβ\n");
    assert!(matches!(text.write_to(&mut Fails), Err(TextError::Io(_))));
    assert_text(&text, "a\r\nβ\n");
}

#[test]
fn snapshots_across_threads_share_immutable_data() {
    let dir = Temp::new();
    let (source, cache) = dir.fixtures();
    let input = "α🙂\n".repeat(100_000);
    fs::write(&source, &input).unwrap();
    let text = TextBuffer::snapshot(&source, &cache, |_| true).unwrap();
    let edit = text.replace(range(0, 2), "changed").unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| assert_eq!(text.read(range(0, 6)).unwrap(), "α🙂"));
        scope.spawn(|| assert_eq!(edit.read(range(0, 7)).unwrap(), "changed"));
        scope.spawn(|| assert_eq!(text.line_count(), 100_001));
    });
    assert_text(&text, &input);
}

#[test]
fn single_multi_megabyte_line_has_correct_byte_coordinates() {
    let dir = Temp::new();
    let (source, cache) = dir.fixtures();
    let expected = format!("{}🙂", "x".repeat(5 * 1024 * 1024));
    fs::write(&source, &expected).unwrap();
    let text = TextBuffer::snapshot(&source, &cache, |_| true).unwrap();
    assert_eq!(text.line_count(), 1);
    assert_eq!(
        text.line_range(LineIndex::new(0)).unwrap().len(),
        expected.len() as u64
    );
    let at = ByteOffset::new((expected.len() - 4) as u64);
    assert_eq!(
        text.byte_position(at).unwrap(),
        BytePosition {
            line: LineIndex::new(0),
            byte_column: at.get()
        }
    );
    assert_eq!(
        text.read(ByteRange::new(at, ByteOffset::new(text.byte_len())).unwrap())
            .unwrap(),
        "🙂"
    );
    let edited = text.replace(ByteRange::at(at), "\n").unwrap();
    assert_eq!(edited.line_count(), 2);
    assert_eq!(
        edited
            .read(edited.line_range(LineIndex::new(1)).unwrap())
            .unwrap(),
        "🙂"
    );
}

#[test]
fn batch_rejects_non_character_boundary_without_partial_changes() {
    let text = TextBuffer::from("a🙂b");
    let result = text.apply_edits(&[
        Edit::new(range(0, 1), "changed"),
        Edit::new(range(2, 3), "x"),
    ]);
    assert!(matches!(result, Err(TextError::InvalidBoundary(offset)) if offset.get() == 2));
    assert_text(&text, "a🙂b");
}

#[test]
fn invalid_cache_root_does_not_modify_source() {
    let dir = Temp::new();
    let (source, cache) = dir.fixtures();
    fs::write(&source, "original").unwrap();
    assert!(
        matches!(TextBuffer::snapshot(&dir.0, &cache, |_| true), Err(TextError::Io(e)) if e.kind() == io::ErrorKind::InvalidInput)
    );
    fs::remove_dir(&cache).unwrap();
    assert!(matches!(
        TextBuffer::snapshot(&source, &cache, |_| true),
        Err(TextError::Io(_))
    ));
    assert_eq!(fs::read(source).unwrap(), b"original");
    assert!(!cache.exists());
}
