use super::*;
use crate::{
    document::{DocumentId, HistoryLimits},
    text::{ByteRange, TextBuffer},
};
use unicode_segmentation::UnicodeSegmentation;

const VIEW: ViewId = ViewId(4);
fn offset(n: u64) -> ByteOffset {
    ByteOffset::new(n)
}
fn caret(n: u64) -> Selection {
    Selection::caret(offset(n))
}
fn sel(a: u64, b: u64) -> Selection {
    Selection::new(offset(a), offset(b))
}
fn setup(text: &str, selections: Vec<Selection>, primary: usize) -> (Document, CursorState) {
    let doc = Document::new(
        DocumentId(1),
        TextBuffer::from(text),
        HistoryLimits::default(),
    );
    let cursors = CursorState::new(SelectionSet::new(doc.text(), selections, primary).unwrap());
    (doc, cursors)
}
fn run(doc: &mut Document, cursors: &mut CursorState, command: Command) -> CommandOutcome {
    execute(doc, doc.version(), VIEW, cursors, command).unwrap()
}
fn movement(motion: Motion, behavior: SelectionBehavior, count: u32) -> Command {
    Command::Move {
        motion,
        behavior,
        count,
    }
}
fn contents(doc: &Document) -> String {
    doc.text()
        .read(ByteRange::from_bytes(0, doc.text().byte_len()).unwrap())
        .unwrap()
}
fn selected(doc: &Document, cursors: &CursorState) -> String {
    doc.text()
        .read(cursors.selections().primary().range())
        .unwrap()
}
fn select_lines(direction: Direction, count: u32) -> Command {
    Command::SelectLines { direction, count }
}
fn delete(direction: Direction, count: u32) -> Command {
    Command::Delete {
        direction,
        count,
        group: None,
    }
}

#[test]
fn forward_character_selection_extends_by_whole_graphemes() {
    let source = "e\u{301}🇵🇱żx";
    let (mut doc, mut cursors) = setup(source, vec![caret(0)], 0);
    let select = |count| movement(
        Motion::Character(Direction::Forward), SelectionBehavior::ExtendForward, count,
    );
    for expected in ["e\u{301}", "e\u{301}🇵🇱", "e\u{301}🇵🇱ż"] {
        run(&mut doc, &mut cursors, select(1));
        assert_eq!(selected(&doc, &cursors), expected);
    }
    run(&mut doc, &mut cursors, Command::CancelInclusiveSelection);
    assert_eq!(cursors.selections().primary(), caret("e\u{301}🇵🇱".len() as u64));
    let (mut doc, mut cursors) = setup(source, vec![caret(0)], 0);
    run(&mut doc, &mut cursors, select(3));
    assert_eq!(selected(&doc, &cursors), "e\u{301}🇵🇱ż");
    run(&mut doc, &mut cursors, select(2));
    assert_eq!(selected(&doc, &cursors), source);
    assert_eq!(doc.undo_depth(), 0);

    // Reversing a backward selection starts forward at the active character.
    let (mut doc, mut cursors) = setup("abcd", vec![sel(4, 1)], 0);
    run(&mut doc, &mut cursors, select(1));
    assert_eq!(selected(&doc, &cursors), "b");
    run(&mut doc, &mut cursors, select(1));
    assert_eq!(selected(&doc, &cursors), "bc");
}

#[test]
fn grapheme_movement_does_not_split_combining_emoji_flags_or_crlf() {
    let source = "e\u{301}👨‍👩‍👧‍👦🇵🇱\r\nż";
    let (mut doc, mut cursors) = setup(source, vec![caret(0)], 0);
    let boundaries: Vec<_> = source
        .grapheme_indices(true)
        .map(|(i, _)| i as u64)
        .chain(std::iter::once(source.len() as u64))
        .collect();
    for &expected in &boundaries[1..] {
        run(
            &mut doc,
            &mut cursors,
            movement(
                Motion::Character(Direction::Forward),
                SelectionBehavior::Move,
                1,
            ),
        );
        assert_eq!(cursors.selections().primary(), caret(expected));
    }
    for &expected in boundaries[..boundaries.len() - 1].iter().rev() {
        run(
            &mut doc,
            &mut cursors,
            movement(
                Motion::Character(Direction::Backward),
                SelectionBehavior::Move,
                1,
            ),
        );
        assert_eq!(cursors.selections().primary(), caret(expected));
    }
    assert_eq!(doc.undo_depth(), 0);
    assert_eq!(doc.version().revision.get(), 0);
}

#[test]
fn chunked_grapheme_adapter_matches_contiguous_unicode_segmentation() {
    // Includes code points crossing the adapter window boundary, a very long
    // grapheme, regional indicator parity and ZWJ sequences spanning windows.
    let source = format!(
        "{}{}{}{}{}\r\n",
        "a".repeat(8190),
        "👨‍👩‍👧‍👦",
        "🇵🇱".repeat(3000),
        format_args!("a{}", "\u{301}".repeat(6000)),
        "e\u{301}".repeat(4000)
    );
    let text = TextBuffer::from(source.as_str());
    let mut g = Graphemes::new(&text).unwrap();
    let boundaries: Vec<_> = source
        .grapheme_indices(true)
        .map(|(i, _)| i as u64)
        .chain(std::iter::once(source.len() as u64))
        .collect();
    for i in (0..boundaries.len() - 1).step_by(113) {
        assert_eq!(
            g.next(offset(boundaries[i])).unwrap(),
            offset(boundaries[i + 1]),
            "next at {i}"
        );
        assert_eq!(
            g.prev(offset(boundaries[i + 1])).unwrap(),
            offset(boundaries[i]),
            "prev at {i}"
        );
        assert!(g.is_boundary(offset(boundaries[i])).unwrap());
    }
    // A count crosses multiple chunks with one GraphemeCursor.
    assert_eq!(
        g.advance(offset(0), Direction::Forward, (boundaries.len() - 1) as u32)
            .unwrap(),
        offset(source.len() as u64)
    );
    assert_eq!(
        g.advance(
            offset(source.len() as u64),
            Direction::Backward,
            (boundaries.len() - 1) as u32
        )
        .unwrap(),
        offset(0)
    );
    let long_start = source.find(&format!("a{}", "\u{301}".repeat(20))).unwrap() as u64;
    assert!(!g.is_boundary(offset(long_start + 1)).unwrap());
}

#[test]
fn plain_motion_fresh_selection_and_extension_have_one_identifier() {
    let (mut doc, mut cursors) = setup("abcd", vec![caret(1)], 0);
    let fresh = movement(
        Motion::Character(Direction::Forward),
        SelectionBehavior::FromHead,
        2,
    );
    let extend = movement(
        Motion::Character(Direction::Backward),
        SelectionBehavior::Extend,
        3,
    );
    let plain = movement(
        Motion::Character(Direction::Forward),
        SelectionBehavior::Move,
        1,
    );
    assert_eq!(fresh.id(), plain.id());
    run(&mut doc, &mut cursors, fresh);
    assert_eq!(cursors.selections().primary(), sel(1, 3));
    run(&mut doc, &mut cursors, extend);
    assert_eq!(cursors.selections().primary(), sel(1, 0));
    run(&mut doc, &mut cursors, plain);
    assert_eq!(cursors.selections().primary(), caret(1));
}

#[test]
fn cancel_and_before_after_respect_backwards_selection() {
    let (mut doc, mut cursors) = setup("abcdef", vec![sel(5, 2)], 0);
    run(&mut doc, &mut cursors, Command::CancelSelection);
    assert_eq!(cursors.selections().primary(), caret(2));
    cursors.set_selections(SelectionSet::single(doc.text(), sel(5, 2)).unwrap());
    run(&mut doc, &mut cursors, Command::BeforeSelection);
    assert_eq!(cursors.selections().primary(), caret(2));
    cursors.set_selections(SelectionSet::single(doc.text(), sel(5, 2)).unwrap());
    run(&mut doc, &mut cursors, Command::AfterSelection);
    assert_eq!(cursors.selections().primary(), caret(5));
    assert_eq!(doc.undo_depth(), 0);
}

#[test]
fn append_after_caret_advances_one_grapheme_but_not_across_newline() {
    let source = "e\u{301}x\r\n\r\nend";
    for (start, expected) in [(0, 3), (3, 4), (4, 4), (6, 6), (11, 11)] {
        let (mut doc, mut cursors) = setup(source, vec![caret(start)], 0);
        run(&mut doc, &mut cursors, Command::AfterSelection);
        assert_eq!(cursors.selections().primary(), caret(expected));
        assert_eq!(contents(&doc), source);
        assert_eq!(doc.undo_depth(), 0);
    }
}

#[test]
fn replacement_is_grapheme_safe_and_undoable_with_multiple_cursors() {
    let source = "e\u{301}x\r\nyz";
    let (mut doc, mut cursors) = setup(source, vec![caret(0), sel(8, 6)], 0);
    run(&mut doc, &mut cursors, Command::ReplaceChars { character: ':', count: 1 });
    assert_eq!(contents(&doc), ":x\r\n::");
    assert_eq!(cursors.selections().as_slice(), &[caret(0), caret(5)]);
    assert_eq!(doc.undo_depth(), 1);
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(contents(&doc), source);
    assert_eq!(cursors.selections().as_slice(), &[caret(0), sel(8, 6)]);

    let (mut doc, mut cursors) = setup("ab\r\ncd", vec![sel(0, 6)], 0);
    run(&mut doc, &mut cursors, Command::ReplaceChars { character: 'ż', count: 1 });
    assert_eq!(contents(&doc), "żż\r\nżż");
    let (mut doc, mut cursors) = setup("ab\r\ncd", vec![caret(1)], 0);
    run(&mut doc, &mut cursors, Command::ReplaceChars { character: ':', count: 2 });
    assert_eq!(contents(&doc), "ab\r\ncd");
    assert_eq!(doc.undo_depth(), 0);
}

#[test]
fn counted_word_selection_never_includes_first_character_of_next_word() {
    let (mut doc, mut cursors) = setup("alpha  beta_gamma!  delta", vec![caret(0)], 0);
    let next = Motion::Word {
        kind: WordKind::Word,
        direction: Direction::Forward,
    };
    run(
        &mut doc,
        &mut cursors,
        movement(next, SelectionBehavior::FromHead, 1),
    );
    assert_eq!(selected(&doc, &cursors), "alpha  ");
    run(
        &mut doc,
        &mut cursors,
        movement(next, SelectionBehavior::FromHead, 1),
    );
    assert_eq!(selected(&doc, &cursors), "beta_gamma");
    run(
        &mut doc,
        &mut cursors,
        movement(next, SelectionBehavior::FromHead, 1),
    );
    assert_eq!(selected(&doc, &cursors), "!  ");
    let previous = Motion::Word {
        kind: WordKind::Word,
        direction: Direction::Backward,
    };
    run(
        &mut doc,
        &mut cursors,
        movement(previous, SelectionBehavior::FromHead, 2),
    );
    assert_eq!(selected(&doc, &cursors), "beta_gamma!  ");
    assert!(cursors.selections().primary().is_backward());
}

#[test]
fn broad_word_and_word_end_semantics() {
    let (mut doc, mut cursors) = setup("one.two  three!  four", vec![caret(0)], 0);
    let next = Motion::Word {
        kind: WordKind::Broad,
        direction: Direction::Forward,
    };
    run(
        &mut doc,
        &mut cursors,
        movement(next, SelectionBehavior::FromHead, 1),
    );
    assert_eq!(selected(&doc, &cursors), "one.two  ");
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::WordEnd(WordKind::Broad),
            SelectionBehavior::FromHead,
            1,
        ),
    );
    assert_eq!(selected(&doc, &cursors), "three!");
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::WordEnd(WordKind::Broad),
            SelectionBehavior::FromHead,
            1,
        ),
    );
    assert_eq!(selected(&doc, &cursors), "  four");
    assert_eq!(
        cursors.selections().primary().head.get(),
        doc.text().byte_len()
    );
}

#[test]
fn line_edges_first_nonwhitespace_and_go_to_line() {
    let (mut doc, mut cursors) = setup("  ż\r\n\nend", vec![caret(2)], 0);
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::LineStart, SelectionBehavior::FromHead, 1),
    );
    assert_eq!(selected(&doc, &cursors), "  ");
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::LineEnd, SelectionBehavior::FromHead, 1),
    );
    assert_eq!(selected(&doc, &cursors), "  ż");
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::FirstNonWhitespace, SelectionBehavior::Move, 1),
    );
    assert_eq!(cursors.selections().primary(), caret(2));
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::GoToLine(1), SelectionBehavior::Move, 1),
    );
    assert_eq!(cursors.selections().primary(), caret(6));
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::LineEnd, SelectionBehavior::Move, 1),
    );
    assert_eq!(cursors.selections().primary(), caret(6));
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::GoToLine(500), SelectionBehavior::Move, 1),
    );
    assert_eq!(cursors.selections().primary(), caret(7));
}

#[test]
fn vertical_logical_preferred_grapheme_column_survives_short_line() {
    let source = "a🙂cde\nβ\n123456\n";
    let (mut doc, mut cursors) = setup(source, vec![caret(7)], 0);
    // byte offset 7 = four logical graphemes from the start.
    let down = movement(Motion::Line(Direction::Forward), SelectionBehavior::Move, 1);
    run(&mut doc, &mut cursors, down.clone());
    assert_eq!(cursors.selections().primary(), caret(11)); // end of β
    run(&mut doc, &mut cursors, down);
    assert_eq!(cursors.selections().primary(), caret(16)); // column four
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::Line(Direction::Backward),
            SelectionBehavior::Move,
            2,
        ),
    );
    assert_eq!(cursors.selections().primary(), caret(7));
}

#[test]
fn whole_line_repeat_count_direction_empty_line_and_eof() {
    let (mut doc, mut cursors) = setup("a\r\n\nb\nlast", vec![caret(1)], 0);
    run(&mut doc, &mut cursors, select_lines(Direction::Forward, 1));
    assert_eq!(selected(&doc, &cursors), "a\r\n");
    run(&mut doc, &mut cursors, select_lines(Direction::Forward, 1));
    assert_eq!(selected(&doc, &cursors), "a\r\n\n");
    run(&mut doc, &mut cursors, select_lines(Direction::Forward, 2));
    assert_eq!(selected(&doc, &cursors), "a\r\n\nb\nlast");
    run(&mut doc, &mut cursors, select_lines(Direction::Forward, 1));
    assert_eq!(selected(&doc, &cursors), "a\r\n\nb\nlast");
    cursors.set_selections(SelectionSet::single(doc.text(), caret(5)).unwrap());
    run(&mut doc, &mut cursors, select_lines(Direction::Backward, 2));
    assert_eq!(selected(&doc, &cursors), "\nb\n");
    assert!(cursors.selections().primary().is_backward());
    run(&mut doc, &mut cursors, select_lines(Direction::Backward, 1));
    assert_eq!(selected(&doc, &cursors), "a\r\n\nb\n");
}

#[test]
fn absolute_line_range_is_inclusive_replaces_selection_and_rejects_invalid_bounds() {
    let source = "one\r\ntwo\r\n\r\nthree\r\nlast";
    let (mut doc, mut cursors) = setup(source, vec![caret(0), caret(6)], 0);
    run(&mut doc, &mut cursors, Command::SelectLineRange { first: 2, last: 4 });
    assert_eq!(cursors.selections().as_slice().len(), 1);
    assert_eq!(selected(&doc, &cursors), "two\r\n\r\nthree\r\n");
    run(&mut doc, &mut cursors, Command::SelectLineRange { first: 4, last: 2 });
    assert!(cursors.selections().primary().is_backward());
    assert_eq!(selected(&doc, &cursors), "two\r\n\r\nthree\r\n");
    let before = cursors.selections().clone();
    for (first, last) in [(0, 3), (6, 2), (2, 6)] {
        let version = doc.version();
        let result = execute(&mut doc, version, VIEW, &mut cursors,
            Command::SelectLineRange { first, last });
        assert!(matches!(result, Err(CommandError::InvalidLineRange)));
        assert_eq!(cursors.selections(), &before);
    }
    run(&mut doc, &mut cursors, Command::SelectLineRange { first: 5, last: 5 });
    assert_eq!(selected(&doc, &cursors), "last");
    assert_eq!(contents(&doc), source);
}

#[test]
fn comment_toggle_preserves_indentation_blank_lines_endings_and_mixed_blocks() {
    let source = "#!/bin/sh\r\n  echo one\r\n\t# echo two\r\n  \r\nlast";
    let commented = "#!/bin/sh\r\n  # echo one\r\n\t# # echo two\r\n  \r\n# last";
    let (mut doc, mut cursors) = setup(source, vec![caret(0)], 0);
    run(&mut doc, &mut cursors, Command::SelectAll);
    run(&mut doc, &mut cursors, Command::ToggleComment { prefix: "#" });
    assert_eq!(contents(&doc), commented);
    run(&mut doc, &mut cursors, Command::ToggleComment { prefix: "#" });
    assert_eq!(contents(&doc), source);
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(contents(&doc), commented);
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(contents(&doc), source);
}

#[test]
fn comment_toggle_edits_disjoint_lines_once_even_with_multiple_carets() {
    let source = "ab\ncd\n\n ef";
    let (mut doc, mut cursors) = setup(source, vec![caret(0), caret(1), caret(8)], 1);
    run(&mut doc, &mut cursors, Command::ToggleComment { prefix: "//" });
    assert_eq!(contents(&doc), "// ab\ncd\n\n // ef");
    run(&mut doc, &mut cursors, Command::ToggleComment { prefix: "//" });
    assert_eq!(contents(&doc), source);
}

#[test]
fn history_primary_caret_prevents_counted_line_selection_from_expanding_at_old_carets() {
    let source = "a\nb\nc\nd\ne\nf\ng\n";
    let (mut doc, mut cursors) = setup(source, vec![caret(0), caret(2), caret(4), caret(6)], 0);
    for text in ["#", " "] {
        run(&mut doc, &mut cursors, Command::InsertText { text: text.into(), group: None });
    }
    assert_eq!(contents(&doc), "# a\n# b\n# c\n# d\ne\nf\ng\n");
    for _ in 0..2 {
        run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: true });
        assert_eq!(cursors.selections().as_slice().len(), 1);
    }
    assert_eq!(contents(&doc), source);
    run(&mut doc, &mut cursors, Command::Redo { count: 2, primary_caret: true });
    assert_eq!(contents(&doc), "# a\n# b\n# c\n# d\ne\nf\ng\n");
    assert_eq!(cursors.selections().as_slice().len(), 1);
    run(&mut doc, &mut cursors, Command::Undo { count: 2, primary_caret: true });
    assert_eq!(cursors.selections().as_slice(), &[caret(0)]);
    run(&mut doc, &mut cursors, select_lines(Direction::Forward, 4));
    assert_eq!(selected(&doc, &cursors), "a\nb\nc\nd\n");
    assert_eq!(contents(&doc), source);
}

#[test]
fn history_primary_caret_collapses_restored_text_ranges_to_active_primary() {
    let (mut doc, mut cursors) = setup("a\nb\n", vec![sel(0, 1), sel(2, 3)], 1);
    run(&mut doc, &mut cursors, Command::InsertText { text: "X".into(), group: None });
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: true });
    assert_eq!(cursors.selections().as_slice(), &[caret(2)]);
    assert_eq!(cursors.selections().primary_index(), 0);
    run(&mut doc, &mut cursors, Command::Redo { count: 1, primary_caret: true });
    assert_eq!(contents(&doc), "X\nX\n");
    assert_eq!(cursors.selections().as_slice(), &[caret(3)]);
}

#[test]
fn history_primary_caret_keeps_a_single_restored_selection() {
    let (mut doc, mut cursors) = setup("abc", vec![sel(0, 2)], 0);
    run(&mut doc, &mut cursors, delete(Direction::Forward, 1));
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: true });
    assert_eq!(contents(&doc), "abc");
    assert_eq!(cursors.selections().as_slice(), &[sel(0, 2)]);
}

#[test]
fn normal_escape_keeps_primary_before_selecting_a_single_line() {
    let source = "one\ntwo\nthree\n";
    let (mut doc, mut cursors) = setup(source, vec![caret(1), caret(5)], 1);
    // Multiple line selection is intentional when several carets exist.
    run(&mut doc, &mut cursors, select_lines(Direction::Forward, 1));
    assert_eq!(cursors.selections().as_slice(), &[sel(0, 4), sel(4, 8)]);
    run(&mut doc, &mut cursors, Command::CancelInclusiveSelection);
    assert_eq!(cursors.selections().as_slice(), &[caret(6)]);
    run(&mut doc, &mut cursors, select_lines(Direction::Forward, 1));
    assert_eq!(selected(&doc, &cursors), "two\n");
    run(&mut doc, &mut cursors, select_lines(Direction::Forward, 1));
    assert_eq!(selected(&doc, &cursors), "two\nthree\n");
}

#[test]
fn edusel_whole_lines_extend_to_document_boundaries() {
    let source = "one\r\ntwo\r\nthree\r\nfour\r\nlast";
    let jump = |motion| movement(motion, SelectionBehavior::LineBoundary, 1);
    let (mut doc, mut cursors) = setup(source, vec![caret(5)], 0);
    run(&mut doc, &mut cursors, select_lines(Direction::Forward, 1));
    run(&mut doc, &mut cursors, jump(Motion::DocumentEnd));
    assert_eq!(selected(&doc, &cursors), "two\r\nthree\r\nfour\r\nlast");
    assert!(!cursors.selections().primary().is_backward());
    run(&mut doc, &mut cursors, delete(Direction::Forward, 1));
    assert_eq!(contents(&doc), "one\r\n");

    let (mut doc, mut cursors) = setup(source, vec![caret(10)], 0);
    run(&mut doc, &mut cursors, select_lines(Direction::Backward, 2));
    run(&mut doc, &mut cursors, jump(Motion::DocumentStart));
    assert_eq!(selected(&doc, &cursors), "one\r\ntwo\r\nthree\r\n");
    assert!(cursors.selections().primary().is_backward());
    run(&mut doc, &mut cursors, jump(Motion::DocumentEnd));
    assert_eq!(selected(&doc, &cursors), source);
    run(&mut doc, &mut cursors, Command::CancelSelection);
    run(&mut doc, &mut cursors, jump(Motion::DocumentStart));
    assert_eq!(selected(&doc, &cursors), source);

    // From any column, select the entire current line as well.
    cursors.set_selections(SelectionSet::single(doc.text(), caret(7)).unwrap());
    run(&mut doc, &mut cursors, jump(Motion::DocumentStart));
    assert_eq!(selected(&doc, &cursors), "one\r\ntwo\r\n");
    cursors.set_selections(SelectionSet::single(doc.text(), sel(5, 7)).unwrap());
    run(&mut doc, &mut cursors, jump(Motion::DocumentEnd));
    assert_eq!(selected(&doc, &cursors), "two\r\nthree\r\nfour\r\nlast");
    run(&mut doc, &mut cursors, Command::CancelInclusiveSelection);
    assert_eq!(cursors.selections().primary(), caret(source.len() as u64 - 1));

    // Counted gg remains an absolute line jump, even after x/X.
    run(&mut doc, &mut cursors, select_lines(Direction::Backward, 1));
    run(&mut doc, &mut cursors, movement(Motion::GoToLine(1), SelectionBehavior::MoveFromActive, 1));
    assert_eq!(cursors.selections().primary(), caret(5));

    // Ordinary document navigation remains non-selecting.
    run(&mut doc, &mut cursors, select_lines(Direction::Forward, 1));
    run(&mut doc, &mut cursors, movement(Motion::DocumentStart, SelectionBehavior::MoveFromActive, 1));
    assert_eq!(cursors.selections().primary(), caret(0));
}

#[test]
fn jump_back_restores_active_column_and_pops_document_and_relative_jumps() {
    use Direction::{Backward, Forward};
    let (mut doc, mut cursors) = setup("alpha\r\nbeta\r\ngamma\nlast", vec![caret(9)], 0);
    run(&mut doc, &mut cursors, movement(Motion::DocumentEnd, SelectionBehavior::LineBoundary, 1));
    assert_eq!(selected(&doc, &cursors), "beta\r\ngamma\nlast");
    run(&mut doc, &mut cursors, Command::JumpBack);
    assert_eq!(cursors.selections().primary(), caret(9));

    run(&mut doc, &mut cursors, movement(Motion::LineStartRelative(Forward), SelectionBehavior::MoveFromActive, 2));
    assert_eq!(cursors.selections().primary(), caret(19));
    run(&mut doc, &mut cursors, movement(Motion::LineStartRelative(Backward), SelectionBehavior::MoveFromActive, 2));
    assert_eq!(cursors.selections().primary(), caret(7));
    run(&mut doc, &mut cursors, movement(Motion::DocumentStart, SelectionBehavior::LineBoundary, 1));
    assert_eq!(cursors.selections().primary().head, offset(0));
    for origin in [7, 19, 9] {
        run(&mut doc, &mut cursors, Command::JumpBack);
        assert_eq!(cursors.selections().primary(), caret(origin));
    }
    run(&mut doc, &mut cursors, movement(Motion::Character(Backward), SelectionBehavior::MoveFromActive, 1));
    run(&mut doc, &mut cursors, Command::JumpBack);
    assert_eq!(cursors.selections().primary(), caret(8));

    // Counted gg also records its source, including the column.
    run(&mut doc, &mut cursors, movement(Motion::GoToLine(2), SelectionBehavior::MoveFromActive, 1));
    run(&mut doc, &mut cursors, Command::JumpBack);
    assert_eq!(cursors.selections().primary(), caret(8));
    assert_eq!(contents(&doc), "alpha\r\nbeta\r\ngamma\nlast");
}

#[test]
fn jump_back_remaps_through_edits_and_rejects_stale_reload_positions() {
    let (mut doc, mut cursors) = setup("one\nabc\nend", vec![caret(5)], 0);
    run(&mut doc, &mut cursors, movement(Motion::GoToLine(0), SelectionBehavior::MoveFromActive, 1));
    run(&mut doc, &mut cursors, Command::InsertText { text: "X".into(), group: None });
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    run(&mut doc, &mut cursors, Command::Redo { count: 1, primary_caret: false });
    run(&mut doc, &mut cursors, Command::JumpBack);
    assert_eq!(cursors.selections().primary(), caret(6));
    assert_eq!(contents(&doc), "Xone\nabc\nend");

    let (mut doc, mut cursors) = setup("one\nabc\nend", vec![caret(5)], 0);
    run(&mut doc, &mut cursors, movement(Motion::GoToLine(0), SelectionBehavior::MoveFromActive, 1));
    doc.reload_clean(TextBuffer::from("new")).unwrap();
    // Reload retains a valid caret but has no reliable old jump coordinate.
    run(&mut doc, &mut cursors, Command::JumpBack);
    assert_eq!(cursors.selections().primary(), caret(0));
}

#[test]
fn jump_forward_traverses_remapped_positions_and_new_jump_discards_future() {
    let (mut doc, mut cursors) = setup("one\nabc\nend", vec![caret(5)], 0);
    run(&mut doc, &mut cursors, movement(Motion::GoToLine(2), SelectionBehavior::MoveFromActive, 1));
    run(&mut doc, &mut cursors, Command::JumpBack);
    assert_eq!(cursors.selections().primary(), caret(5));
    run(&mut doc, &mut cursors, Command::InsertText { text: "X".into(), group: None });
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    run(&mut doc, &mut cursors, Command::Redo { count: 1, primary_caret: false });
    run(&mut doc, &mut cursors, Command::JumpForward);
    assert_eq!(cursors.selections().primary(), caret(9));
    assert!(run(&mut doc, &mut cursors, Command::JumpForward).jump.is_none());
    run(&mut doc, &mut cursors, Command::JumpBack);
    assert_eq!(cursors.selections().primary(), caret(6));
    run(&mut doc, &mut cursors, movement(Motion::GoToLine(0), SelectionBehavior::MoveFromActive, 1));
    assert!(run(&mut doc, &mut cursors, Command::JumpForward).jump.is_none());
    assert_eq!(cursors.selections().primary(), caret(0));
    run(&mut doc, &mut cursors, Command::JumpBack);
    // External reload is permitted only after the edited document is saved.
    let saved = doc.snapshot_for_save();
    doc.mark_saved(&saved).unwrap();
    doc.reload_clean(TextBuffer::from("new")).unwrap();
    cursors.set_selections(SelectionSet::single(doc.text(), caret(0)).unwrap());
    assert!(run(&mut doc, &mut cursors, Command::JumpForward).jump.is_none());
}

#[test]
fn text_objects_select_full_words_and_balanced_pairs_from_inside() {
    let select = |key, around| Command::SelectObject {
        object: TextObject::from_key(key).unwrap(), around,
    };
    for (source, marker, key, inside, around) in [
        ("a żółty  box", "ół", 'w', "żółty", "żółty  "),
        ("a red-blue green", "blue", 'W', "red-blue", "red-blue "),
        ("red blue", "blue", 'w', "blue", " blue"),
        ("outer (first (żółć) second)", "ół", '(', "żółć", "(żółć)"),
        ("(outer [inner])", "inner", ']', "inner", "[inner]"),
        ("(one\r\ntwo)", "two", ')', "one\r\ntwo", "(one\r\ntwo)"),
        ("a {b} c", "b", '{', "b", "{b}"),
        ("a <tag> c", "tag", '<', "tag", "<tag>"),
        (r#"one "a\"b" "other""#, "b", '"', r#"a\"b"#, r#""a\"b""#),
        ("one 'two' three", "two", '\'', "two", "'two'"),
        ("one `a+b` three", "+", '`', "a+b", "`a+b`"),
        ("a () b", ")", '(', "", "()"),
    ] {
        let start = source.find(marker).unwrap() as u64;
        for (enclosing, wanted) in [(false, inside), (true, around)] {
            let (mut doc, mut cursors) = setup(source, vec![caret(start)], 0);
            let result = run(&mut doc, &mut cursors, select(key, enclosing));
            assert_eq!(result.unmatched, 0, "{source}");
            assert_eq!(selected(&doc, &cursors), wanted, "{source}");
            assert_eq!(contents(&doc), source);
            assert_eq!(doc.undo_depth(), 0);
        }
    }
    let (mut doc, mut cursors) = setup("(one (two) three)", vec![caret(7)], 0);
    run(&mut doc, &mut cursors, select('(', true));
    assert_eq!(selected(&doc, &cursors), "(two)");
    run(&mut doc, &mut cursors, select('(', true));
    assert_eq!(selected(&doc, &cursors), "(one (two) three)");
    run(&mut doc, &mut cursors, select('(', true));
    assert_eq!(selected(&doc, &cursors), "(one (two) three)");

    let (mut doc, mut cursors) = setup("((x))", vec![caret(2)], 0);
    for expected in ["x", "(x)", "(x)"] {
        run(&mut doc, &mut cursors, select('(', false));
        assert_eq!(selected(&doc, &cursors), expected);
    }

    // A missing object does not invent a pair or change the selection.
    let (mut doc, mut cursors) = setup("a (unfinished", vec![caret(4)], 0);
    assert_eq!(run(&mut doc, &mut cursors, select('(', false)).unmatched, 1);
    assert_eq!(cursors.selections().primary(), caret(4));
    let (mut doc, mut cursors) = setup("[one] [two]", vec![caret(2), caret(8)], 1);
    run(&mut doc, &mut cursors, select('[', false));
    assert_eq!(cursors.selections().as_slice(), &[sel(1,4), sel(7,10)]);
    assert_eq!(cursors.selections().primary_index(), 1);
}

#[test]
fn horizontal_selection_repeats_reverses_and_cancels_on_unicode() {
    use Direction::{Backward, Forward};
    let (mut doc, mut cursors) = setup("aé🙂z\r\n\nlast", vec![caret(0)], 0);
    let horizontal = |direction, count| movement(
        Motion::LineCharacter { direction, allow_end: false },
        SelectionBehavior::Horizontal,
        count,
    );
    run(&mut doc, &mut cursors, horizontal(Forward, 1));
    assert_eq!(selected(&doc, &cursors), "aé");
    run(&mut doc, &mut cursors, horizontal(Forward, 1));
    assert_eq!(selected(&doc, &cursors), "aé🙂");
    assert_eq!(cursors.display_head(doc.text(), true).unwrap(), offset(3));
    run(&mut doc, &mut cursors, horizontal(Backward, 1));
    assert_eq!(selected(&doc, &cursors), "é🙂");
    assert_eq!(cursors.selections().primary(), sel(7, 1));
    run(&mut doc, &mut cursors, horizontal(Backward, 1));
    assert_eq!(selected(&doc, &cursors), "aé🙂");
    run(&mut doc, &mut cursors, Command::CancelInclusiveSelection);
    assert_eq!(cursors.selections().primary(), caret(0));
    run(&mut doc, &mut cursors, horizontal(Forward, 100));
    assert_eq!(selected(&doc, &cursors), "aé🙂z");
    assert_eq!(cursors.display_head(doc.text(), true).unwrap(), offset(7));
    run(&mut doc, &mut cursors, horizontal(Backward, 1));
    assert_eq!(selected(&doc, &cursors), "🙂z");
    run(&mut doc, &mut cursors, Command::AfterSelection);
    assert_eq!(cursors.selections().primary(), caret(8));

    // Empty physical lines and line terminators are not selected horizontally.
    cursors.set_selections(SelectionSet::single(doc.text(), caret(10)).unwrap());
    run(&mut doc, &mut cursors, horizontal(Forward, 1));
    assert_eq!(cursors.selections().primary(), caret(10));
    assert_eq!(contents(&doc), "aé🙂z\r\n\nlast");
}

#[test]
fn find_through_until_count_direction_and_no_cross_line() {
    let (mut doc, mut cursors) = setup("ax🙂x!\nx", vec![caret(0)], 0);
    let find = |target, direction, through, count| {
        movement(
            Motion::Find {
                target,
                direction,
                through,
            },
            SelectionBehavior::FromHead,
            count,
        )
    };
    run(
        &mut doc,
        &mut cursors,
        find('x', Direction::Forward, true, 2),
    );
    assert_eq!(selected(&doc, &cursors), "ax🙂x");
    run(
        &mut doc,
        &mut cursors,
        find('x', Direction::Backward, false, 2),
    );
    assert_eq!(selected(&doc, &cursors), "🙂x");
    assert!(cursors.selections().primary().is_backward());
    let previous = cursors.selections().clone();
    let result = run(
        &mut doc,
        &mut cursors,
        find('z', Direction::Forward, true, 1),
    );
    assert_eq!(result.unmatched, 1);
    assert_eq!(cursors.selections(), &previous);
    cursors.set_selections(SelectionSet::single(doc.text(), caret(7)).unwrap());
    let result = run(
        &mut doc,
        &mut cursors,
        find('x', Direction::Forward, true, 1),
    );
    assert_eq!(result.unmatched, 1);
}

#[test]
fn delete_backspace_count_preserve_graphemes_and_original_selection_for_undo() {
    let (mut doc, mut cursors) = setup("e\u{301}🙂z", vec![caret(0)], 0);
    run(&mut doc, &mut cursors, delete(Direction::Forward, 2));
    assert_eq!(contents(&doc), "z");
    assert_eq!(cursors.selections().primary(), caret(0));
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(contents(&doc), "e\u{301}🙂z");
    assert_eq!(cursors.selections().primary(), caret(0));
    cursors.set_selections(SelectionSet::single(doc.text(), caret(1)).unwrap());
    run(&mut doc, &mut cursors, delete(Direction::Backward, 1));
    assert_eq!(contents(&doc), "🙂z"); // entire combining grapheme, not just base
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(cursors.selections().primary(), caret(1));
}

#[test]
fn multiple_deletions_merge_derived_ranges_without_losing_original_carets() {
    let (mut doc, mut cursors) = setup("abcdef", vec![caret(1), caret(2), caret(5)], 1);
    let before = cursors.selections().clone();
    run(&mut doc, &mut cursors, delete(Direction::Forward, 2));
    assert_eq!(contents(&doc), "ae");
    assert_eq!(cursors.selections().as_slice(), &[caret(1), caret(2)]);
    assert_eq!(doc.undo_depth(), 1);
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(cursors.selections(), &before);
    assert_eq!(contents(&doc), "abcdef");
}

#[test]
fn delete_to_line_end_uses_active_endpoint_not_selected_range() {
    let (mut doc, mut cursors) = setup("abcde\r\nnext", vec![sel(0, 2)], 0);
    run(&mut doc, &mut cursors, Command::DeleteToLineEnd);
    assert_eq!(contents(&doc), "a\r\nnext");
    assert_eq!(cursors.selections().primary(), caret(1));
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(contents(&doc), "abcde\r\nnext");
    assert_eq!(cursors.selections().primary(), sel(0, 2));
}

#[test]
fn delete_line_including_last_unterminated_line_or_final_empty_line() {
    for source in ["a\r\nb", "a\r\n"] {
        let (mut doc, mut cursors) = setup(source, vec![caret(source.len() as u64)], 0);
        run(&mut doc, &mut cursors, Command::DeleteLines { count: 1 });
        assert_eq!(contents(&doc), "a");
        run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
        assert_eq!(contents(&doc), source);
        assert_eq!(cursors.selections().primary(), caret(source.len() as u64));
    }
}

#[test]
fn counted_undo_redo_and_group_boundaries() {
    let (mut doc, mut cursors) = setup("", vec![caret(0)], 0);
    for text in ["a", "b"] {
        run(
            &mut doc,
            &mut cursors,
            Command::InsertText {
                text: text.to_string(),
                group: Some(UndoGroup(1)),
            },
        );
    }
    assert_eq!(doc.undo_depth(), 1);
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::DocumentEnd, SelectionBehavior::Move, 1),
    );
    run(
        &mut doc,
        &mut cursors,
        Command::InsertText {
            text: "c".into(),
            group: Some(UndoGroup(1)),
        },
    );
    assert_eq!(doc.undo_depth(), 2);
    let undo = run(&mut doc, &mut cursors, Command::Undo { count: 2, primary_caret: false })
        .document_change
        .unwrap();
    assert_eq!(undo.changes.maps().len(), 3);
    assert_eq!(contents(&doc), "");
    let redo = run(&mut doc, &mut cursors, Command::Redo { count: 20, primary_caret: false })
        .document_change
        .unwrap();
    assert_eq!(redo.changes.maps().len(), 3);
    assert_eq!(contents(&doc), "abc");
}

#[test]
fn navigation_is_allowed_read_only_but_stale_zero_count_or_edit_is_rejected() {
    let (mut doc, mut cursors) = setup("abc", vec![caret(0)], 0);
    doc.set_read_only(true);
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::Character(Direction::Forward),
            SelectionBehavior::Move,
            1,
        ),
    );
    assert_eq!(cursors.selections().primary(), caret(1));
    let version = doc.version();
    assert!(matches!(
        execute(
            &mut doc,
            version,
            VIEW,
            &mut cursors,
            delete(Direction::Forward, 1)
        ),
        Err(CommandError::Document(DocumentError::ReadOnly))
    ));
    assert!(matches!(
        execute(
            &mut doc,
            version,
            VIEW,
            &mut cursors,
            movement(Motion::DocumentEnd, SelectionBehavior::Move, 0)
        ),
        Err(CommandError::ZeroCount)
    ));
    assert_eq!(contents(&doc), "abc");
    doc.set_read_only(false);
    run(
        &mut doc,
        &mut cursors,
        Command::InsertText {
            text: "x".into(),
            group: None,
        },
    );
    assert!(matches!(
        execute(&mut doc, version, VIEW, &mut cursors, Command::SelectAll),
        Err(CommandError::Document(DocumentError::StaleRevision))
    ));
}

#[test]
fn select_all_replaces_multiple_selections_without_mutating_text() {
    let (mut doc, mut cursors) = setup("a\nβ", vec![caret(0), caret(2)], 1);
    run(&mut doc, &mut cursors, Command::SelectAll);
    assert_eq!(selected(&doc, &cursors), "a\nβ");
    assert_eq!(cursors.selections().as_slice().len(), 1);
    assert_eq!(doc.undo_depth(), 0);
    assert!(!doc.is_modified());
}

#[test]
fn shared_operator_and_line_change_are_atomic() {
    let source = "alpha βeta\r\nsecond\r\nthird";
    let (mut doc, mut cursors) = setup(source, vec![caret(0)], 0);
    run(
        &mut doc,
        &mut cursors,
        Command::DeleteMotion {
            motion: Motion::Word {
                kind: WordKind::Word,
                direction: Direction::Forward,
            },
            count: 1,
        },
    );
    assert_eq!(contents(&doc), "βeta\r\nsecond\r\nthird");
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(contents(&doc), source);
    run(&mut doc, &mut cursors, Command::ChangeLines { count: 2 });
    assert_eq!(contents(&doc), "\r\nthird");
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(contents(&doc), source);
}

#[test]
fn line_local_character_word_and_vertical_motion_never_split_crlf() {
    let source = "abc\r\nż\r\nlong word\r\n";
    let (mut doc, mut cursors) = setup(source, vec![caret(0)], 0);
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::LineCharacter {
                direction: Direction::Forward,
                allow_end: false,
            },
            SelectionBehavior::Move,
            99,
        ),
    );
    assert_eq!(cursors.selections().primary(), caret(2));
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::LineCaret(Direction::Forward),
            SelectionBehavior::Move,
            1,
        ),
    );
    assert_eq!(cursors.selections().primary(), caret(5));
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::LineCaret(Direction::Forward),
            SelectionBehavior::Move,
            1,
        ),
    );
    assert_eq!(cursors.selections().primary(), caret(11)); // preferred column 2
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::DocumentStart, SelectionBehavior::Move, 1),
    );
    run(
        &mut doc,
        &mut cursors,
        Command::DeleteMotion {
            motion: Motion::WordOnLine,
            count: 99,
        },
    );
    assert_eq!(contents(&doc), "\r\nż\r\nlong word\r\n");
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(contents(&doc), source);
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::LineLast, SelectionBehavior::Move, 1),
    );
    assert_eq!(cursors.selections().primary(), caret(2));
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::LineCharacter {
                direction: Direction::Forward,
                allow_end: true,
            },
            SelectionBehavior::Move,
            1,
        ),
    );
    assert_eq!(cursors.selections().primary(), caret(3)); // before CRLF
    run(
        &mut doc,
        &mut cursors,
        Command::DeleteMotion {
            motion: Motion::LineCharacter {
                direction: Direction::Forward,
                allow_end: true,
            },
            count: 1,
        },
    );
    assert_eq!(contents(&doc), source);
}

#[test]
fn characterwise_selection_cancel_and_last_occupied_line() {
    let (mut doc, mut cursors) = setup("abc\r\nż\r\n", vec![sel(0, 2)], 0);
    run(&mut doc, &mut cursors, Command::CancelInclusiveSelection);
    assert_eq!(cursors.selections().primary(), caret(1));
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::LastLineStart, SelectionBehavior::Move, 1),
    );
    assert_eq!(cursors.selections().primary(), caret(5));
}

#[test]
fn edusel_motions_select_real_graphemes_and_preserve_line_endings() {
    use Direction::{Backward, Forward};
    use SelectionBehavior::FromActive;
    for ending in ["\n", "\r\n"] {
        let source = format!("alpha beta gamma{ending}next{ending}");
        let (mut doc, mut cursors) = setup(&source, vec![caret(0)], 0);
        run(
            &mut doc,
            &mut cursors,
            movement(Motion::WordEnd(WordKind::Word), FromActive, 1),
        );
        assert_eq!(selected(&doc, &cursors), "alpha");
        assert_eq!(cursors.display_head(doc.text(), true).unwrap(), offset(4));
        run(
            &mut doc,
            &mut cursors,
            movement(Motion::WordEnd(WordKind::Word), FromActive, 1),
        );
        assert_eq!(selected(&doc, &cursors), "beta");
        assert_eq!(cursors.display_head(doc.text(), true).unwrap(), offset(9));
        run(
            &mut doc,
            &mut cursors,
            movement(
                Motion::Word {
                    kind: WordKind::Word,
                    direction: Backward,
                },
                FromActive,
                1,
            ),
        );
        assert_eq!(selected(&doc, &cursors), "beta");
        assert_eq!(cursors.display_head(doc.text(), true).unwrap(), offset(6));
        let (mut doc, mut cursors) = setup(&source, vec![caret(16)], 0);
        run(
            &mut doc,
            &mut cursors,
            movement(Motion::LineEnd, FromActive, 1),
        );
        assert_eq!(selected(&doc, &cursors), "a");
        assert_eq!(cursors.display_head(doc.text(), true).unwrap(), offset(15));
        run(&mut doc, &mut cursors, delete(Forward, 1));
        assert_eq!(
            contents(&doc),
            format!("alpha beta gamm{ending}next{ending}")
        );
    }
    let (mut doc, mut cursors) = setup("ab-cd  e", vec![caret(0)], 0);
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::WordEnd(WordKind::Broad), FromActive, 1),
    );
    assert_eq!(selected(&doc, &cursors), "ab-cd");
    assert_eq!(cursors.display_head(doc.text(), true).unwrap(), offset(4));
}

#[test]
fn edusel_find_and_till_have_inclusive_visual_endpoints() {
    use Direction::{Backward, Forward};
    let text = "aéé-x\r\nnext";
    for (start, direction, through, target, expected, head) in [
        (0, Forward, true, 'é', "aé", 1),
        (0, Forward, false, 'é', "a", 0),
        (5, Backward, true, 'é', "é-", 3),
        (5, Backward, false, 'é', "-", 5),
    ] {
        let (mut doc, mut cursors) = setup(text, vec![caret(start)], 0);
        run(
            &mut doc,
            &mut cursors,
            movement(
                Motion::Find {
                    target,
                    direction,
                    through,
                },
                SelectionBehavior::FromActive,
                1,
            ),
        );
        assert_eq!(selected(&doc, &cursors), expected);
        assert_eq!(
            cursors.display_head(doc.text(), true).unwrap(),
            offset(head)
        );
    }
}

#[test]
fn counted_line_start_jumps() {
    use Direction::{Backward, Forward};
    let (mut doc, mut cursors) = setup("abcde\nabcde\n \nsecond\nthird\n\nlast", vec![caret(3)], 0);
    run(
        &mut doc,
        &mut cursors,
        movement(Motion::Line(Forward), SelectionBehavior::MoveFromActive, 1),
    );
    assert_eq!(cursors.selections().primary(), caret(9));
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::LineStartRelative(Forward),
            SelectionBehavior::MoveFromActive,
            2,
        ),
    );
    assert_eq!(cursors.selections().primary(), caret(14));
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::LineStartRelative(Backward),
            SelectionBehavior::MoveFromActive,
            2,
        ),
    );
    assert_eq!(cursors.selections().primary(), caret(6));
}

#[test]
fn edusel_word_steps_have_exact_nonoverlapping_ranges_and_deletion() {
    use Direction::{Backward, Forward};
    let word = |direction| Motion::Word {
        kind: WordKind::Word,
        direction,
    };
    for ending in ["\n", "\r\n"] {
        let source = format!("alpha beta gamma{ending}next");
        let (mut doc, mut cursors) = setup(&source, vec![caret(0)], 0);
        let step = |m| movement(m, SelectionBehavior::FromActive, 1);
        for (m, expected, head) in [
            (word(Forward), "alpha ", 5),
            (word(Forward), "beta ", 10),
            (word(Forward), "gamma", 15),
        ] {
            run(&mut doc, &mut cursors, step(m));
            assert_eq!(selected(&doc, &cursors), expected);
            assert_eq!(
                cursors.display_head(doc.text(), true).unwrap(),
                offset(head)
            );
        }
        run(&mut doc, &mut cursors, Command::CancelInclusiveSelection);
        run(&mut doc, &mut cursors, step(word(Backward)));
        assert_eq!(selected(&doc, &cursors), "gamma");
        run(&mut doc, &mut cursors, step(word(Backward)));
        assert_eq!(selected(&doc, &cursors), "beta ");
        assert_eq!(cursors.display_head(doc.text(), true).unwrap(), offset(6));
        run(&mut doc, &mut cursors, delete(Forward, 1));
        assert_eq!(contents(&doc), format!("alpha gamma{ending}next"));
        let (mut doc, mut cursors) = setup(&source, vec![caret(0)], 0);
        for (expected, head) in [
            ("alpha", 4),
            ("beta", 9),
            ("gamma", 15),
            ("next", source.len() as u64 - 1),
        ] {
            run(
                &mut doc,
                &mut cursors,
                step(Motion::WordEnd(WordKind::Word)),
            );
            assert_eq!(selected(&doc, &cursors), expected);
            assert_eq!(
                cursors.display_head(doc.text(), true).unwrap(),
                offset(head)
            );
        }
    }
    let source = "alpha  beta   gamma";
    let (mut doc, mut cursors) = setup(source, vec![caret(0)], 0);
    run(
        &mut doc,
        &mut cursors,
        movement(word(Forward), SelectionBehavior::FromActive, 2),
    );
    assert_eq!(selected(&doc, &cursors), "alpha  beta   ");
    run(&mut doc, &mut cursors, delete(Forward, 1));
    assert_eq!(contents(&doc), "gamma");
    let (mut doc, mut cursors) = setup("zażółć  gęślą jaźń", vec![caret(0)], 0);
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::Word {
                kind: WordKind::Broad,
                direction: Forward,
            },
            SelectionBehavior::FromActive,
            1,
        ),
    );
    assert_eq!(selected(&doc, &cursors), "zażółć  ");
    run(
        &mut doc,
        &mut cursors,
        movement(
            Motion::WordEnd(WordKind::Broad),
            SelectionBehavior::FromActive,
            1,
        ),
    );
    assert_eq!(selected(&doc, &cursors), "gęślą");
    run(
        &mut doc,
        &mut cursors,
        movement(word(Backward), SelectionBehavior::FromActive, 1),
    );
    assert_eq!(selected(&doc, &cursors), "gęślą");
}

#[test]
fn repeated_till_advances_past_previous_target_in_both_directions() {
    use Direction::{Backward, Forward};
    let text = "a22b2c2z\r\n2";
    for (start, direction, expected) in [
        (0, Forward, ["a", "2", "2b", "2c"]),
        (7, Backward, ["z", "c2", "b2", "2"]),
    ] {
        let (mut doc, mut cursors) = setup(text, vec![caret(start)], 0);
        let cmd = || {
            movement(
                Motion::Find {
                    target: '2',
                    direction,
                    through: false,
                },
                SelectionBehavior::FromActive,
                1,
            )
        };
        for value in expected {
            assert_eq!(run(&mut doc, &mut cursors, cmd()).unmatched, 0);
            assert_eq!(selected(&doc, &cursors), value);
        }
        let before = cursors.selections().primary();
        assert_eq!(run(&mut doc, &mut cursors, cmd()).unmatched, 1);
        assert_eq!(cursors.selections().primary(), before);
        run(&mut doc, &mut cursors, delete(Forward, 1));
        assert_eq!(
            contents(&doc),
            if direction == Forward {
                "a22b2z\r\n2"
            } else {
                "a2b2c2z\r\n2"
            }
        );
    }
}

fn newline(placement: LinePlacement, newline: &str, language: IndentLanguage) -> Command {
    Command::NewLine { placement, newline: newline.into(), language }
}

#[test]
fn open_lines_preserve_crlf_indentation_and_undo() {
    let source = "  alpha\r\n  beta";
    let (mut doc, mut cursors) = setup(source, vec![caret(3)], 0);
    run(&mut doc, &mut cursors, newline(LinePlacement::Below, "\r\n", IndentLanguage::Plain));
    assert_eq!(contents(&doc), "  alpha\r\n  \r\n  beta");
    assert_eq!(cursors.selections().primary(), caret(11));
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(contents(&doc), source);
    assert_eq!(cursors.selections().primary(), caret(3));
    run(&mut doc, &mut cursors, newline(LinePlacement::Above, "\r\n", IndentLanguage::Plain));
    assert_eq!(contents(&doc), "  \r\n  alpha\r\n  beta");
    assert_eq!(cursors.selections().primary(), caret(2));
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(contents(&doc), source);
    assert_eq!(cursors.selections().primary(), caret(3));
}

#[test]
fn newline_language_fallback_and_selection_replacement() {
    for (source, language, expected) in [
        ("if ready: # note", IndentLanguage::Python, "\n    "),
        ("print(':')", IndentLanguage::Python, "\n"),
        ("    value = 'a#b'", IndentLanguage::Python, "\n    "),
        ("[settings]", IndentLanguage::Toml, "\n"),
        ("values = [", IndentLanguage::Toml, "\n    "),
        ("\ttext", IndentLanguage::Plain, "\n\t"),
        ("if x:\n  if y:", IndentLanguage::Python, "\n    "),
    ] {
        let (mut doc, mut cursors) = setup(source, vec![caret(source.len() as u64)], 0);
        run(&mut doc, &mut cursors, newline(LinePlacement::AtSelection, "\n", language));
        assert_eq!(contents(&doc), format!("{source}{expected}"));
        assert_eq!(cursors.selections().primary(), caret((source.len() + expected.len()) as u64));
    }
    let (mut doc, mut cursors) = setup("  alpha", vec![sel(2, 7)], 0);
    run(&mut doc, &mut cursors, newline(LinePlacement::AtSelection, "\n", IndentLanguage::Plain));
    assert_eq!(contents(&doc), "  \n  ");
    assert_eq!(cursors.selections().primary(), caret(5));
}

#[test]
fn open_lines_deduplicate_same_row_and_restore_original_carets() {
    let (mut doc, mut cursors) = setup("a b\n  c", vec![caret(0), caret(2), caret(6)], 1);
    let initial = cursors.selections().clone();
    run(&mut doc, &mut cursors, newline(LinePlacement::Above, "\n", IndentLanguage::Plain));
    assert_eq!(contents(&doc), "\na b\n  \n  c");
    assert_eq!(cursors.selections().as_slice(), &[caret(0), caret(7)]);
    assert_eq!(cursors.selections().primary(), caret(0));
    run(&mut doc, &mut cursors, Command::Undo { count: 1, primary_caret: false });
    assert_eq!(contents(&doc), "a b\n  c");
    assert_eq!(cursors.selections(), &initial);
}
