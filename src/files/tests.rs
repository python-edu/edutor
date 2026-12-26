use super::*;
use crate::{
    commands::{self, Command, CursorState, Direction, Motion as EditMotion, SelectionBehavior},
    document::{DocumentId, HistoryLimits, Selection, SelectionSet, ViewId},
    text::{ByteOffset, ByteRange},
};
use std::{
    fs,
    path::Path,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[test]
fn opening_ids_are_unique_and_do_not_wrap() {
    let counter = AtomicU64::new(1);
    let mut ids = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..4).map(|_| scope.spawn(|| {
            (0..32).map(|_| next_opening_id(&counter).unwrap()).collect::<Vec<_>>()
        })).collect();
        handles.into_iter().flat_map(|handle| handle.join().unwrap()).collect::<Vec<_>>()
    });
    ids.sort_unstable();
    assert_eq!(ids, (1..=128).collect::<Vec<u64>>());
    let exhausted = AtomicU64::new(u64::MAX - 1);
    assert_eq!(next_opening_id(&exhausted).unwrap(), u64::MAX - 1);
    assert!(matches!(next_opening_id(&exhausted), Err(TextError::TooLarge)));
    assert_eq!(exhausted.load(Ordering::Relaxed), u64::MAX);
}

struct Fixture {
    dir: PathBuf,
    source: PathBuf,
    cache: PathBuf,
}
impl Fixture {
    fn new(bytes: &[u8]) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("edutor-opening-{}-{time}-{id}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let source = dir.join("source.txt");
        fs::write(&source, bytes).unwrap();
        let cache = dir.join("cache");
        fs::create_dir(&cache).unwrap();
        Self { dir, source, cache }
    }
    fn open(&self) -> Opening {
        Opening::start(self.source.clone(), self.cache.clone()).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}
fn until<T>(mut poll: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(result) = poll() {
            return result;
        }
        assert!(Instant::now() < end, "opening worker timeout");
        thread::sleep(Duration::from_micros(100));
    }
}
fn frame(task: &Opening, id: u64) -> Frame {
    let (observed, result) = until(|| task.poll_frame());
    assert_eq!(observed, id);
    result.unwrap()
}
fn prepared(task: &Opening) -> Prepared {
    until(|| task.poll_prepared()).unwrap()
}
fn content(text: &TextBuffer) -> String {
    text.read(ByteRange::from_bytes(0, text.byte_len()).unwrap())
        .unwrap()
}
fn select(text: &TextBuffer, a: u64, b: u64) -> CursorState {
    CursorState::new(
        SelectionSet::new(
            text,
            vec![Selection::new(ByteOffset::new(a), ByteOffset::new(b))],
            0,
        )
        .unwrap(),
    )
}
fn insert(text: &str) -> Command {
    Command::InsertText {
        text: text.to_owned(),
        group: None,
    }
}
const VIEW: ViewId = ViewId(7);
const ID: DocumentId = DocumentId(13);

#[test]
fn first_frame_scroll_and_distant_jumps_preserve_source_coordinates() {
    // Includes real LF, CRLF, ordinary UTF-8 and an unterminated final line.
    let f = Fixture::new("zero\r\nżółw\nlast".as_bytes());
    let mut task = f.open();
    let first = frame(&task, 0);
    assert_eq!(first.anchor(), 0);
    assert_eq!(first.known_line(), Some(0));
    assert_eq!(first.rows()[0].bytes(), b"zero\r\n");
    assert_eq!(first.rows()[1].start(), 6);
    assert_eq!(first.rows()[1].bytes(), "żółw\n".as_bytes());
    assert!(first.rows().iter().all(Row::is_complete));

    let request = task.request(Motion::Scroll(1)).unwrap();
    let next = frame(&task, request);
    assert_eq!(next.anchor(), 6);
    assert_eq!(next.known_line(), Some(1));

    let request = task.request(Motion::Jump(7)).unwrap();
    let next = frame(&task, request);
    assert_eq!(next.rows()[0].bytes(), b"last");
    assert_eq!(next.anchor(), 14);
    assert_eq!(next.known_line(), None);
    let request = task.request(Motion::Jump(u64::MAX)).unwrap();
    assert_eq!(frame(&task, request).anchor(), 14);
    assert_eq!(content(prepared(&task).text()), "zero\r\nżółw\nlast");
}

#[test]
fn coalesced_burst_lands_on_exact_row_and_jump_supersedes_old_requests() {
    let f = Fixture::new(&b"0123456789\n".repeat(2200));
    let mut task = f.open();
    frame(&task, 0);
    let mut id = 0;
    for _ in 0..1000 {
        id = task.request(Motion::Scroll(1)).unwrap();
    }
    let final_frame = frame(&task, id);
    assert_eq!(final_frame.anchor(), 11_000);
    assert_eq!(final_frame.known_line(), Some(1000));
    // Reversal at beginning cannot be merged as a signed arithmetic sum.
    task.request(Motion::Jump(0)).unwrap();
    task.request(Motion::Scroll(-100)).unwrap();
    let request = task.request(Motion::Scroll(4)).unwrap();
    assert_eq!(frame(&task, request).anchor(), 44);
}

#[test]
fn early_shared_commands_and_chronological_history_survive_handoff() {
    let f = Fixture::new(b"abc\nsecond\nthird\n");
    let mut task = f.open();
    let first = frame(&task, 0);
    let mut early = EarlyEdits::new(&task);
    let a = early.capture(&first, 0..1).unwrap();
    let b = early.capture(&first, 2..3).unwrap();
    assert_eq!(a, 0);
    assert_eq!(b, 11);
    let mut ca = select(early.text(a).unwrap(), 1, 1);
    let mut cb = select(early.text(b).unwrap(), 0, 5);
    assert!(
        early
            .execute(a, VIEW, &mut ca, insert("λ"))
            .unwrap()
            .changed
    );
    let replacement = early.execute(b, ViewId(8), &mut cb, insert("三")).unwrap();
    let changes = replacement.changes.maps()[0].changes();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].old, ByteRange::from_bytes(0, 5).unwrap());
    early.execute(a, VIEW, &mut ca, insert("!")).unwrap();
    assert_eq!(content(early.text(a).unwrap()), "aλ!bc\n");
    assert_eq!(content(early.text(b).unwrap()), "三\n");
    // Revisit never overwrites the edited text.
    assert_eq!(early.capture(&first, 0..1).unwrap(), a);
    let undone = early.undo().unwrap();
    assert_eq!(undone.anchor, a);
    assert_eq!(
        undone.selections.primary(),
        Selection::caret(ByteOffset::new(3))
    );
    ca.set_selections(undone.selections);

    let request = task.request(Motion::Jump(b)).unwrap();
    let last_frame = frame(&task, request);
    let base = prepared(&task);
    let mut document = early.adopt(&base, ID, HistoryLimits::default()).unwrap();
    assert_eq!(document.version().document, ID);
    assert_eq!(content(document.text()), "aλbc\nsecond\n三\n");
    assert_eq!(document.undo_depth(), 2);
    assert_eq!(document.redo_depth(), 1);
    assert_eq!(
        early
            .document_frame_anchor(&document, &last_frame)
            .unwrap()
            .get(),
        b + 2
    );
    assert!(document.is_modified());
    let translated = early
        .document_selections(&document, b, cb.selections())
        .unwrap();
    assert_eq!(translated.primary().head.get(), b + 2 + 3);
    assert_eq!(fs::read(&f.source).unwrap(), b"abc\nsecond\nthird\n");

    let outcome = document.redo(document.version(), VIEW).unwrap().unwrap();
    assert_eq!(outcome.selections.primary().head.get(), 4);
    assert_eq!(content(document.text()), "aλ!bc\nsecond\n三\n");
    document.undo(document.version(), VIEW).unwrap();
    let outcome = document
        .undo(document.version(), ViewId(8))
        .unwrap()
        .unwrap();
    assert_eq!(
        outcome.selections.primary().range(),
        ByteRange::from_bytes(13, 18).unwrap()
    );
    assert_eq!(content(document.text()), "aλbc\nsecond\nthird\n");
    document.undo(document.version(), VIEW).unwrap();
    assert_eq!(content(document.text()), "abc\nsecond\nthird\n");
    assert!(!document.is_modified());
    // Normal shared operations continue on the adopted full document.
    let mut cursors = CursorState::default();
    let version = document.version();
    commands::execute(&mut document, version, VIEW, &mut cursors, insert("x")).unwrap();
    assert_eq!(document.redo_depth(), 0);
    assert_eq!(content(document.text()), "xabc\nsecond\nthird\n");
}

#[test]
fn empty_document_accepts_early_unicode_and_normal_undo() {
    let f = Fixture::new(b"");
    let task = f.open();
    let first = frame(&task, 0);
    assert!(first.rows()[0].is_complete());
    let mut early = EarlyEdits::new(&task);
    let anchor = early.capture(&first, 0..1).unwrap();
    let mut cursors = CursorState::default();
    early
        .execute(anchor, VIEW, &mut cursors, insert("e\u{301}👩‍🔬"))
        .unwrap();
    early
        .execute(
            anchor,
            VIEW,
            &mut cursors,
            Command::Delete {
                direction: Direction::Backward,
                count: 1,
                group: None,
            },
        )
        .unwrap();
    assert_eq!(content(early.text(anchor).unwrap()), "e\u{301}");
    let mut doc = early
        .adopt(&prepared(&task), ID, HistoryLimits::default())
        .unwrap();
    assert_eq!(content(doc.text()), "e\u{301}");
    doc.undo(doc.version(), VIEW).unwrap();
    assert_eq!(content(doc.text()), "e\u{301}👩‍🔬");
    doc.undo(doc.version(), VIEW).unwrap();
    assert!(doc.text().is_empty());
    assert!(!doc.is_modified());
}

#[test]
fn conflict_after_snapshot_does_not_discard_accepted_text_or_modify_source() {
    let f = Fixture::new(b"original\nother\n");
    let mut task = f.open();
    let first = frame(&task, 0);
    let mut early = EarlyEdits::new(&task);
    let a = early.capture(&first, 0..1).unwrap();
    let mut cursors = CursorState::default();
    early
        .execute(a, VIEW, &mut cursors, insert("my edit "))
        .unwrap();
    let base = prepared(&task);
    fs::write(&f.source, b"external revision\n").unwrap();
    assert!(early.adopt(&base, ID, HistoryLimits::default()).is_err());
    let request = task.request(Motion::Scroll(1)).unwrap();
    let (id, result) = until(|| task.poll_frame());
    assert_eq!(id, request);
    assert!(matches!(result, Err(TextError::SourceChanged)));
    assert!(task.invalidated());
    assert_eq!(content(early.text(a).unwrap()), "my edit original\n");
    let mut recovery = Vec::new();
    early.write_recovery(&mut recovery).unwrap();
    assert_eq!(
        recovery,
        b"EDUTOR EARLY EDIT RECOVERY 1\n1\n0 9 17\noriginal\nmy edit original\n\n"
    );
    let path = f.dir.join("recovery.txt");
    early.save_recovery(&path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), recovery);
    assert_eq!(
        early.save_recovery(&path).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&path).unwrap(), recovery);
    assert_eq!(fs::read(&f.source).unwrap(), b"external revision\n");
}

#[test]
fn invalid_source_and_clipped_or_overlapping_captures_are_rejected() {
    let s = format!("one\ntwo\n{}\nlast", "x".repeat(700));
    let f = Fixture::new(s.as_bytes());
    let task = f.open();
    let first = frame(&task, 0);
    assert!(!first.rows()[2].is_complete());
    assert_eq!(first.rows()[2].bytes().len(), 512);
    assert!(first.rows()[3].is_complete());
    let mut early = EarlyEdits::new(&task);
    assert!(early.capture(&first, 2..3).is_err());
    assert!(early.capture(&first, 0..2).is_ok());
    assert!(early.capture(&first, 1..2).is_err());
    assert!(early.capture(&first, 3..4).is_ok());
    let other = f.open();
    let other_frame = frame(&other, 0);
    assert!(early.capture(&other_frame, 0..1).is_err());
    assert!(
        early
            .adopt(&prepared(&other), ID, HistoryLimits::default())
            .is_err()
    );

    let invalid = Fixture::new(b"\xff\n");
    let task = invalid.open();
    let frame = frame(&task, 0);
    assert!(EarlyEdits::new(&task).capture(&frame, 0..1).is_err());
    assert!(matches!(
        until(|| task.poll_prepared()),
        Err(TextError::InvalidUtf8(_))
    ));
}

#[test]
fn boundary_ambiguity_and_limits_do_not_mutate_cursors_or_history() {
    let f = Fixture::new(b"first\nsecond\nlast\n");
    let task = f.open();
    let first = frame(&task, 0);
    let mut early = EarlyEdits::new(&task);
    let anchor = early.capture(&first, 1..2).unwrap();
    let mut cursors = CursorState::default();
    assert!(
        early
            .execute(
                anchor,
                VIEW,
                &mut cursors,
                Command::Delete {
                    direction: Direction::Backward,
                    count: 1,
                    group: None,
                }
            )
            .is_err()
    );
    assert!(
        early
            .execute(
                anchor,
                VIEW,
                &mut cursors,
                Command::Move {
                    motion: EditMotion::DocumentEnd,
                    behavior: SelectionBehavior::Move,
                    count: 1,
                }
            )
            .is_err()
    );
    assert!(
        early
            .execute(
                anchor,
                VIEW,
                &mut cursors,
                insert(&"x".repeat(1024 * 1024 + 1))
            )
            .is_err()
    );
    assert_eq!(
        cursors.selections().primary(),
        Selection::caret(ByteOffset::new(0))
    );
    assert_eq!(early.undo_depth(), 0);
    let mut full_row = select(early.text(anchor).unwrap(), 0, 7);
    assert!(
        early
            .execute(anchor, VIEW, &mut full_row, insert("no LF"))
            .is_err()
    );
    assert_eq!(content(early.text(anchor).unwrap()), "second\n");
    assert_eq!(early.undo_depth(), 0);

    early
        .execute(anchor, VIEW, &mut cursors, insert("x"))
        .unwrap();
    let undone = early.undo().unwrap();
    cursors.set_selections(undone.selections);
    assert_eq!(early.redo_depth(), 1);
    early
        .execute(anchor, VIEW, &mut cursors, insert("y"))
        .unwrap();
    assert_eq!(early.redo_depth(), 0);
    assert_eq!(content(early.text(anchor).unwrap()), "ysecond\n");
}

fn cache_empty(cache: &Path) {
    until(|| (fs::read_dir(cache).unwrap().count() == 0).then_some(()));
}
#[test]
fn successful_snapshot_lifetime_and_cancelled_open_cleanup() {
    let f = Fixture::new(&b"one\n".repeat(100_000));
    let task = f.open();
    frame(&task, 0);
    let completed = prepared(&task);
    let doc = EarlyEdits::new(&task)
        .adopt(&completed, ID, HistoryLimits::default())
        .unwrap();
    drop(completed);
    drop(task);
    assert_eq!(fs::read_dir(&f.cache).unwrap().count(), 1);
    drop(doc);
    cache_empty(&f.cache);

    let task = f.open();
    frame(&task, 0);
    task.cancel();
    let result = until(|| task.poll_prepared());
    assert!(matches!(result, Err(TextError::Cancelled)));
    drop(task);
    cache_empty(&f.cache);
    assert_eq!(fs::metadata(&f.source).unwrap().len(), 400_000);
}

#[test]
fn preparation_failure_keeps_frozen_edit_and_source_unchanged() {
    let f = Fixture::new(b"first\nsecond\n");
    let task = Opening::start(f.source.clone(), f.dir.join("missing-cache")).unwrap();
    let first = frame(&task, 0);
    let mut early = EarlyEdits::new(&task);
    let anchor = early.capture(&first, 0..1).unwrap();
    let mut cursor = CursorState::default();
    early
        .execute(anchor, VIEW, &mut cursor, insert("typed "))
        .unwrap();
    assert!(matches!(
        until(|| task.poll_prepared()),
        Err(TextError::Io(_))
    ));
    assert_eq!(content(early.text(anchor).unwrap()), "typed first\n");
    assert_eq!(fs::read(&f.source).unwrap(), b"first\nsecond\n");
}

#[test]
fn long_physical_line_preview_has_bounded_scan_and_recovers_on_jump() {
    let mut bytes = vec![b'x'; 2 * 1024 * 1024 + 30];
    bytes.extend_from_slice(b"\nlast\n");
    let f = Fixture::new(&bytes);
    let mut task = f.open();
    let initial = frame(&task, 0);
    assert!(initial.is_truncated());
    assert!(!initial.rows()[0].is_complete());
    let id = task.request(Motion::Scroll(1)).unwrap();
    let (observed, result) = until(|| task.poll_frame());
    assert_eq!(observed, id);
    assert!(matches!(result, Err(TextError::Io(ref e)) if e.kind() == io::ErrorKind::WouldBlock));
    let id = task.request(Motion::Jump(bytes.len() as u64 - 5)).unwrap();
    let next = frame(&task, id);
    assert_eq!(next.rows()[0].bytes(), b"last\n");
}

#[test]
fn raw_index_resolves_end_and_previous_lines_across_stride_boundaries() {
    // Invalid bytes, multiple index blocks, an unterminated final line.
    let mut bytes = b"abc\xff\n".repeat(500_000);
    bytes.extend_from_slice(b"tail");
    let f = Fixture::new(&bytes);
    let mut task = f.open();
    frame(&task, 0);
    assert!(matches!(until(|| task.poll_prepared()), Err(TextError::InvalidUtf8(_))));
    let request = task.request(Motion::Jump(u64::MAX)).unwrap();
    let last = until(|| {
        let (id, result) = task.poll_frame()?;
        assert_eq!(id, request);
        let frame = result.unwrap();
        frame.total_lines().is_some().then_some(frame)
    });
    assert_eq!(last.anchor(), 2_500_000);
    assert_eq!(last.known_line(), Some(500_000));
    assert_eq!(last.total_lines(), Some(500_001));
    let request = task.request(Motion::Scroll(-2)).unwrap();
    let previous = frame(&task, request);
    assert_eq!(previous.anchor(), 2_499_990);
    assert_eq!(previous.known_line(), Some(499_998));
    assert_eq!(previous.total_lines(), Some(500_001));
    task.shutdown();
}
