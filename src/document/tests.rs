use super::*;
use crate::text::{ByteOffset, ByteRange};

const VIEW: ViewId = ViewId(7);
const OTHER: ViewId = ViewId(8);

fn offset(n: u64) -> ByteOffset {
    ByteOffset::new(n)
}
fn range(a: u64, b: u64) -> ByteRange {
    ByteRange::from_bytes(a, b).unwrap()
}
fn sel(anchor: u64, head: u64) -> Selection {
    Selection::new(offset(anchor), offset(head))
}
fn caret(at: u64) -> Selection {
    Selection::caret(offset(at))
}
fn document(text: &str) -> Document {
    Document::new(
        DocumentId(1),
        TextBuffer::from(text),
        HistoryLimits::default(),
    )
}
fn contents(text: &TextBuffer) -> String {
    text.read(range(0, text.byte_len())).unwrap()
}
fn set(doc: &Document, selections: Vec<Selection>, primary: usize) -> SelectionSet {
    SelectionSet::new(doc.text(), selections, primary).unwrap()
}
fn replace(
    doc: &mut Document,
    selections: SelectionSet,
    text: &str,
    group: Option<UndoGroup>,
) -> Outcome {
    doc.commit(Transaction::replace_selections(
        doc.version(),
        VIEW,
        selections,
        text,
        group,
    ))
    .unwrap()
}

#[test]
fn normalize_overlaps_duplicates_direction_and_primary() {
    let doc = document("0123456789");
    let selections = set(
        &doc,
        vec![
            sel(8, 4),
            caret(8),
            sel(2, 5),
            caret(0),
            caret(0),
            sel(8, 10),
        ],
        0,
    );
    assert_eq!(selections.as_slice(), &[caret(0), sel(8, 2), sel(8, 10)]);
    assert_eq!(selections.primary_index(), 1);
    assert!(selections.primary().is_backward());
    // Primary caret absorbed into a backward selection retains its identity.
    let selections = set(&doc, vec![caret(2), sel(4, 2)], 0);
    assert_eq!(selections.as_slice(), &[sel(4, 2)]);
    assert_eq!(selections.primary_index(), 0);
}

#[test]
fn reject_invalid_selection_sets_and_utf8_boundaries() {
    let doc = document("a🙂b");
    assert!(matches!(
        SelectionSet::new(doc.text(), vec![], 0),
        Err(DocumentError::InvalidSelections)
    ));
    assert!(matches!(
        SelectionSet::new(doc.text(), vec![caret(0)], 1),
        Err(DocumentError::InvalidSelections)
    ));
    assert!(matches!(
        SelectionSet::single(doc.text(), caret(2)),
        Err(DocumentError::Text(TextError::InvalidBoundary(_)))
    ));
    assert!(matches!(
        SelectionSet::single(doc.text(), caret(20)),
        Err(DocumentError::Text(TextError::OutOfBounds(_)))
    ));
}

#[test]
fn multi_selection_replacement_one_transaction_and_undo_redo() {
    let mut doc = document("abc def ghi");
    let before = set(&doc, vec![caret(8), sel(7, 4), sel(0, 3)], 1);
    let initial = doc.snapshot();
    let outcome = replace(&mut doc, before.clone(), "🙂", None);
    assert_eq!(contents(doc.text()), "🙂 🙂 🙂ghi");
    assert_eq!(
        outcome.selections.as_slice(),
        &[caret(4), caret(9), caret(14)]
    );
    assert_eq!(outcome.selections.primary_index(), 1);
    assert_eq!(outcome.changes.maps()[0].changes().len(), 3);
    assert_eq!(doc.undo_depth(), 1);
    assert_eq!(doc.version().revision.get(), 1);
    assert!(doc.is_modified());
    let undo = doc.undo(doc.version(), OTHER).unwrap().unwrap();
    assert_eq!(undo.view, OTHER);
    assert_eq!(undo.selections, before);
    assert_eq!(contents(doc.text()), "abc def ghi");
    assert!(!doc.is_modified());
    assert_eq!(doc.version().revision.get(), 2);
    let redo = doc.redo(doc.version(), VIEW).unwrap().unwrap();
    assert_eq!(redo.selections, outcome.selections);
    assert_eq!(contents(doc.text()), "🙂 🙂 🙂ghi");
    assert_eq!(doc.version().revision.get(), 3);
    assert_eq!(contents(initial.text()), "abc def ghi");
}

#[test]
fn adjacent_replacements_and_inverse_of_adjacent_deletions() {
    let mut doc = document("abcd");
    let before = set(&doc, vec![sel(0, 2), sel(4, 2)], 1);
    let outcome = replace(&mut doc, before.clone(), "X", None);
    assert_eq!(contents(doc.text()), "XX");
    assert_eq!(outcome.selections.as_slice(), &[caret(1), caret(2)]);
    doc.undo(doc.version(), VIEW).unwrap();
    let deletion = replace(&mut doc, before, "", None);
    assert_eq!(contents(doc.text()), "");
    assert_eq!(deletion.selections.as_slice(), &[caret(0)]);
    let undo = doc.undo(doc.version(), VIEW).unwrap().unwrap();
    assert_eq!(
        undo.changes.map(offset(0), Affinity::Before).unwrap(),
        offset(0)
    );
    assert_eq!(
        undo.changes.map(offset(0), Affinity::After).unwrap(),
        offset(4)
    );
    assert_eq!(contents(doc.text()), "abcd");
}

#[test]
fn duplicate_and_overlapping_selections_are_edited_only_once() {
    let mut doc = document("abcdef");
    let before = set(&doc, vec![sel(0, 3), sel(2, 5), caret(3), caret(3)], 2);
    let outcome = replace(&mut doc, before, "X", None);
    assert_eq!(contents(doc.text()), "Xf");
    assert_eq!(outcome.selections.as_slice(), &[caret(1)]);
    assert_eq!(outcome.changes.maps()[0].changes().len(), 1);
}

#[test]
fn stale_wrong_document_read_only_and_invalid_edits_are_atomic() {
    let mut doc = document("a🙂b");
    let before = set(&doc, vec![caret(0)], 0);
    let version = doc.version();
    let mut wrong = Transaction::replace_selections(version, VIEW, before.clone(), "x", None);
    wrong.expected.document = DocumentId(2);
    assert!(matches!(
        doc.commit(wrong),
        Err(DocumentError::WrongDocument)
    ));
    let invalid = Transaction {
        expected: version,
        view: VIEW,
        selections: before.clone(),
        edits: vec![
            Edit::new(range(0, 1), "changed"),
            Edit::new(range(2, 3), "x"),
        ],
        after: SelectionAfter::Map,
        group: None,
    };
    assert!(matches!(
        doc.commit(invalid),
        Err(DocumentError::Text(TextError::InvalidBoundary(_)))
    ));
    assert_eq!(contents(doc.text()), "a🙂b");
    assert_eq!(doc.version(), version);
    assert_eq!(doc.undo_depth(), 0);
    doc.set_read_only(true);
    assert!(matches!(
        doc.commit(Transaction::replace_selections(
            version,
            VIEW,
            before.clone(),
            "x",
            None
        )),
        Err(DocumentError::ReadOnly)
    ));
    assert!(matches!(
        doc.undo(version, VIEW),
        Err(DocumentError::ReadOnly)
    ));
    doc.set_read_only(false);
    replace(&mut doc, before.clone(), "x", None);
    assert!(matches!(
        doc.commit(Transaction::replace_selections(
            version, VIEW, before, "y", None
        )),
        Err(DocumentError::StaleRevision)
    ));
    doc.set_read_only(true);
    assert!(matches!(
        doc.undo(doc.version(), VIEW),
        Err(DocumentError::ReadOnly)
    ));
    assert_eq!(contents(doc.text()), "xa🙂b");
}

#[test]
fn invalid_post_selection_rejects_complete_transaction() {
    let mut doc = document("abcdef");
    let before = set(&doc, vec![sel(0, 6)], 0);
    let outcome = set(&doc, vec![caret(5)], 0);
    let transaction = Transaction {
        expected: doc.version(),
        view: VIEW,
        selections: before,
        edits: vec![Edit::new(range(0, 6), "x")],
        after: SelectionAfter::Explicit(outcome),
        group: None,
    };
    assert!(matches!(
        doc.commit(transaction),
        Err(DocumentError::Text(TextError::OutOfBounds(_)))
    ));
    assert_eq!(contents(doc.text()), "abcdef");
    assert_eq!(doc.version().revision.get(), 0);
    assert_eq!(doc.undo_depth(), 0);
}

#[test]
fn unchanged_text_does_not_create_history_or_discard_redo() {
    let mut doc = document("abc");
    let before = set(&doc, vec![sel(0, 3)], 0);
    let outcome = replace(&mut doc, before.clone(), "abc", None);
    assert_eq!(outcome.selections.as_slice(), &[caret(3)]);
    assert_eq!(doc.version().revision.get(), 0);
    assert!(outcome.changes.maps().is_empty());
    assert!(!doc.is_modified());
    assert_eq!(doc.undo_depth(), 0);
    replace(&mut doc, before, "x", None);
    doc.undo(doc.version(), VIEW).unwrap();
    let before = set(&doc, vec![caret(0)], 0);
    replace(&mut doc, before, "", None);
    assert_eq!(doc.redo_depth(), 1);
    assert!(!doc.is_modified());
}

#[test]
fn grouped_typing_and_command_boundary_restore_selection_state() {
    let mut doc = document("");
    let initial = SelectionSet::default();
    let mut selections = initial.clone();
    for piece in ["a", "🙂", "\n"] {
        selections = replace(&mut doc, selections, piece, Some(UndoGroup(1))).selections;
    }
    assert_eq!(contents(doc.text()), "a🙂\n");
    assert_eq!(doc.undo_depth(), 1);
    doc.break_group();
    replace(&mut doc, selections.clone(), "x", Some(UndoGroup(1)));
    assert_eq!(doc.undo_depth(), 2);
    let undo = doc.undo(doc.version(), VIEW).unwrap().unwrap();
    assert_eq!(undo.selections, selections);
    let undo = doc.undo(doc.version(), VIEW).unwrap().unwrap();
    assert_eq!(undo.selections, initial);
    assert!(undo.changes.maps().len() == 3);
    assert_eq!(contents(doc.text()), "");
    assert_eq!(doc.redo_depth(), 2);
    doc.redo(doc.version(), VIEW).unwrap();
    doc.redo(doc.version(), VIEW).unwrap();
    assert_eq!(contents(doc.text()), "a🙂\nx");
}

#[test]
fn grouping_does_not_cross_views_or_cursor_movement() {
    let mut doc = document("");
    let first = replace(&mut doc, SelectionSet::default(), "a", Some(UndoGroup(1)));
    let transaction = Transaction::replace_selections(
        doc.version(),
        OTHER,
        first.selections,
        "b",
        Some(UndoGroup(1)),
    );
    doc.commit(transaction).unwrap();
    assert_eq!(doc.undo_depth(), 2);
    let moved = set(&doc, vec![caret(0)], 0);
    let transaction =
        Transaction::replace_selections(doc.version(), OTHER, moved, "x", Some(UndoGroup(1)));
    doc.commit(transaction).unwrap();
    assert_eq!(doc.undo_depth(), 3);
    assert_eq!(contents(doc.text()), "xab");
}

#[test]
fn async_saved_snapshot_dirty_state_and_save_group_boundary() {
    let mut doc = document("");
    let before = SelectionSet::default();
    let a = replace(&mut doc, before, "a", Some(UndoGroup(1)));
    let saved = doc.snapshot_for_save();
    let b = replace(&mut doc, a.selections, "b", Some(UndoGroup(1)));
    assert_eq!(doc.undo_depth(), 2);
    doc.mark_saved(&saved).unwrap();
    assert!(doc.is_modified());
    assert_eq!(contents(saved.text()), "a");
    let undo = doc.undo(doc.version(), VIEW).unwrap().unwrap();
    assert_eq!(contents(doc.text()), "a");
    assert!(!doc.is_modified());
    assert_ne!(undo.version, saved.version());
    let redo = doc.redo(doc.version(), VIEW).unwrap().unwrap();
    assert_eq!(redo.selections, b.selections);
    assert!(doc.is_modified());
    let latest = doc.snapshot_for_save();
    doc.mark_saved(&latest).unwrap();
    assert!(!doc.is_modified());
    assert_eq!(doc.undo_depth(), 2);
    let other_doc = Document::new(
        DocumentId(2),
        TextBuffer::from("other"),
        HistoryLimits::default(),
    );
    assert!(matches!(
        doc.mark_saved(&other_doc.snapshot()),
        Err(DocumentError::WrongDocument)
    ));
    assert!(!doc.is_modified());
}

#[test]
fn new_edit_after_undo_discards_redo() {
    let mut doc = document("");
    let first = replace(&mut doc, SelectionSet::default(), "a", None);
    replace(&mut doc, first.selections, "b", None);
    let undo = doc.undo(doc.version(), VIEW).unwrap().unwrap();
    replace(&mut doc, undo.selections, "x", None);
    assert_eq!(contents(doc.text()), "ax");
    assert_eq!(doc.redo_depth(), 0);
    assert!(doc.redo(doc.version(), VIEW).unwrap().is_none());
}

#[test]
fn forward_inverse_mapping_affinity_and_unaffected_view() {
    let mut doc = document("0123456789");
    let other = set(&doc, vec![sel(9, 7), caret(0)], 0);
    let tx = Transaction {
        expected: doc.version(),
        view: VIEW,
        selections: SelectionSet::default(),
        edits: vec![Edit::new(range(5, 6), ""), Edit::new(range(2, 2), "abc")],
        after: SelectionAfter::Map,
        group: None,
    };
    let outcome = doc.commit(tx).unwrap();
    assert_eq!(contents(doc.text()), "01abc2346789");
    assert_eq!(
        outcome.changes.map(offset(2), Affinity::Before).unwrap(),
        offset(2)
    );
    assert_eq!(
        outcome.changes.map(offset(2), Affinity::After).unwrap(),
        offset(5)
    );
    assert_eq!(
        outcome.changes.map(offset(6), Affinity::After).unwrap(),
        offset(8)
    );
    let mapped = outcome.changes.map_selections(&other, doc.text()).unwrap();
    assert_eq!(mapped.as_slice(), &[caret(0), sel(11, 9)]);
    assert!(mapped.primary().is_backward());
    let undo = doc.undo(doc.version(), VIEW).unwrap().unwrap();
    assert_eq!(
        undo.changes.map_selections(&mapped, doc.text()).unwrap(),
        other
    );
}

#[test]
fn map_matches_independent_linear_reference_for_many_ranges_and_inverses() {
    fn reference(
        changes: &[Change],
        old_len: u64,
        new_len: u64,
        position: u64,
        affinity: Affinity,
    ) -> u64 {
        // Independent, straightforward scan: handle the first intersecting
        // change and any immediately adjacent zero-width changes.
        for (i, c) in changes.iter().enumerate() {
            let from = c.old;
            if position < from.start().get() {
                return c.new.start().get() - (from.start().get() - position);
            }
            if position < from.end().get() || (from.is_empty() && position == from.start().get()) {
                return match affinity {
                    Affinity::Before => c.new.start().get(),
                    Affinity::After => {
                        let mut result = c.new.end().get();
                        for following in &changes[i + 1..] {
                            if following.old.start().get() > position {
                                break;
                            }
                            result = following.new.end().get();
                        }
                        result
                    }
                };
            }
        }
        new_len - (old_len - position)
    }
    let mut seed = 1234567u64;
    let mut random = |bound: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) % bound
    };
    for _ in 0..500 {
        let old_len = 64;
        let mut edits = Vec::new();
        let mut pos = 0;
        while pos < old_len {
            let start = (pos + random(5)).min(old_len);
            let end = (start + random(5)).min(old_len);
            let inserted = "x".repeat(random(6) as usize);
            edits.push(Edit::new(range(start, end), inserted));
            pos = if end == start { end + 1 } else { end };
        }
        let map = ChangeMap::from_edits(old_len, &edits).unwrap();
        for current in [map.clone(), map.inverse()] {
            for pos in 0..=current.old_len {
                for affinity in [Affinity::Before, Affinity::After] {
                    assert_eq!(
                        current.map(offset(pos), affinity).unwrap().get(),
                        reference(
                            current.changes(),
                            current.old_len,
                            current.new_len,
                            pos,
                            affinity
                        )
                    );
                }
            }
        }
    }
}

#[test]
fn grouped_maps_invert_in_reverse_order() {
    let mut doc = document("abc");
    let other = set(&doc, vec![caret(3)], 0);
    let initial = set(&doc, vec![caret(0)], 0);
    let first = replace(&mut doc, initial, "x", Some(UndoGroup(1)));
    let mapped = first.changes.map_selections(&other, doc.text()).unwrap();
    let second = replace(&mut doc, first.selections, "🙂", Some(UndoGroup(1)));
    let mapped = second.changes.map_selections(&mapped, doc.text()).unwrap();
    assert_eq!(mapped.as_slice(), &[caret(8)]);
    let undo = doc.undo(doc.version(), VIEW).unwrap().unwrap();
    assert_eq!(undo.changes.maps().len(), 2);
    assert_eq!(
        undo.changes.map_selections(&mapped, doc.text()).unwrap(),
        other
    );
}

#[test]
fn history_limits_and_group_split_are_reported() {
    let mut doc = Document::new(
        DocumentId(1),
        TextBuffer::default(),
        HistoryLimits {
            entries: 2,
            steps_per_group: 2,
        },
    );
    let first = replace(&mut doc, SelectionSet::default(), "a", Some(UndoGroup(1)));
    let second = replace(&mut doc, first.selections, "b", Some(UndoGroup(1)));
    let third = replace(&mut doc, second.selections, "c", Some(UndoGroup(1)));
    assert!(third.group_split);
    assert_eq!(doc.undo_depth(), 2);
    let fourth = replace(&mut doc, third.selections, "d", None);
    assert_eq!(fourth.history_evicted, 1);
    assert_eq!(doc.undo_depth(), 2);
    assert_eq!(contents(doc.text()), "abcd");
    doc.undo(doc.version(), VIEW).unwrap();
    doc.undo(doc.version(), VIEW).unwrap();
    assert_eq!(contents(doc.text()), "ab");
    assert!(doc.undo(doc.version(), VIEW).unwrap().is_none());
}

#[test]
fn revision_exhaustion_cannot_apply_partial_edit() {
    let mut doc = document("abc");
    doc.revision = Revision(u64::MAX);
    let before = set(&doc, vec![caret(0)], 0);
    assert!(matches!(
        doc.commit(Transaction::replace_selections(
            doc.version(),
            VIEW,
            before,
            "x",
            None
        )),
        Err(DocumentError::RevisionExhausted)
    ));
    assert_eq!(contents(doc.text()), "abc");
    assert_eq!(doc.undo_depth(), 0);
}

#[test]
fn explicit_post_selection_is_directional_and_restored_by_history() {
    let mut doc = document("abc");
    let before = set(&doc, vec![sel(0, 3)], 0);
    let future = TextBuffer::from("🙂x");
    let after = SelectionSet::single(&future, sel(5, 0)).unwrap();
    let tx = Transaction {
        expected: doc.version(),
        view: VIEW,
        selections: before.clone(),
        edits: vec![Edit::new(range(0, 3), "🙂x")],
        after: SelectionAfter::Explicit(after.clone()),
        group: None,
    };
    let outcome = doc.commit(tx).unwrap();
    assert_eq!(outcome.selections, after);
    assert_eq!(
        doc.undo(doc.version(), VIEW).unwrap().unwrap().selections,
        before
    );
    assert_eq!(
        doc.redo(doc.version(), VIEW).unwrap().unwrap().selections,
        after
    );
}

#[test]
fn disabled_history_explicitly_reports_eviction() {
    let mut doc = Document::new(
        DocumentId(1),
        TextBuffer::default(),
        HistoryLimits {
            entries: 0,
            steps_per_group: 0,
        },
    );
    let outcome = replace(&mut doc, SelectionSet::default(), "a", Some(UndoGroup(1)));
    assert_eq!(outcome.history_evicted, 1);
    assert_eq!(doc.undo_depth(), 0);
    assert!(doc.is_modified());
    assert_eq!(contents(doc.text()), "a");
    assert!(doc.undo(doc.version(), VIEW).unwrap().is_none());
}

#[test]
fn randomized_multiselection_transactions_and_history_match_string_oracle() {
    let mut doc = document("aβ🙂\n".repeat(80).as_str());
    let mut oracle = contents(doc.text());
    let mut seed = 891u64;
    let mut random = |bound: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((seed >> 32) as usize) % bound
    };
    for _ in 0..300 {
        let old = oracle.clone();
        let boundaries: Vec<_> = old
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(old.len()))
            .collect();
        let mut selections = Vec::new();
        for _ in 0..(1 + random(8)) {
            let at = random(boundaries.len());
            let other = (at + random(4)).min(boundaries.len() - 1);
            let (a, b) = (boundaries[at] as u64, boundaries[other] as u64);
            selections.push(if random(2) == 0 { sel(a, b) } else { sel(b, a) });
        }
        let primary = random(selections.len());
        let before = set(&doc, selections, primary);
        let insertion = ["", "α", "🙂", "\r\n", "text"][random(5)];
        for selection in before.as_slice().iter().rev() {
            let r = selection.range();
            oracle.replace_range(r.start().get() as usize..r.end().get() as usize, insertion);
        }
        let version = doc.version();
        let result = replace(&mut doc, before.clone(), insertion, None);
        assert_eq!(contents(doc.text()), oracle);
        if oracle != old {
            assert_ne!(doc.version(), version);
            assert_eq!(
                doc.undo(doc.version(), VIEW).unwrap().unwrap().selections,
                before
            );
            assert_eq!(contents(doc.text()), old);
            assert_eq!(
                doc.redo(doc.version(), VIEW).unwrap().unwrap().selections,
                result.selections
            );
            assert_eq!(contents(doc.text()), oracle);
        } else {
            // Different ranges can in principle produce identical full content.
            // A true no-op contains no effective edits.
            if result.changes.maps().is_empty() {
                assert_eq!(doc.version(), version);
            }
        }
    }
}

#[test]
fn external_reload_preserves_identity_advances_revision_and_rejects_dirty() {
    let mut doc = Document::new(
        DocumentId(42),
        TextBuffer::from("first"),
        HistoryLimits::default(),
    );
    let before = doc.version();
    doc.reload_clean(TextBuffer::from("other")).unwrap();
    assert_eq!(doc.version().document, before.document);
    assert_ne!(doc.version().revision, before.revision);
    assert!(!doc.is_modified());
    let selections =
        SelectionSet::single(doc.text(), Selection::caret(ByteOffset::new(0))).unwrap();
    let tx = Transaction::replace_selections(doc.version(), VIEW, selections, "X", None);
    doc.commit(tx).unwrap();
    assert!(matches!(
        doc.reload_clean(TextBuffer::from("external")),
        Err(DocumentError::ModifiedDocument)
    ));
    assert!(doc.is_modified());
}
