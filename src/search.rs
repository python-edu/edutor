//! Shared literal text search. No frontend or editing logic.
//! Scan immutable revisions in logical byte coordinates, not visual rows.
use crate::{
    commands::Direction,
    document::{self, Document, DocumentError, DocumentSnapshot, DocumentVersion, Selection, SelectionSet},
    text::{ByteOffset, ByteRange, TextError},
};

/// Original search scope, independent of subsequently created match selections.
#[derive(Clone, Debug)]
pub struct Scope {
    version: DocumentVersion,
    ranges: Vec<ByteRange>,
}

fn check_version(expected: DocumentVersion, actual: DocumentVersion) -> document::Result<()> {
    if expected.document != actual.document {
        Err(DocumentError::WrongDocument)
    } else if expected.revision != actual.revision {
        Err(DocumentError::StaleRevision)
    } else {
        Ok(())
    }
}

impl Scope {
    pub fn capture(snapshot: &DocumentSnapshot, selections: &SelectionSet) -> document::Result<Self> {
        selections.validate(snapshot.text())?;
        let mut ranges: Vec<ByteRange> = Vec::new();
        // SelectionSet guarantees sorted, normalized ranges. Adjacent ranges
        // form one continuous union; isolated carets contribute no bytes.
        for selection in selections.as_slice() {
            let range = selection.range();
            if range.is_empty() {
                continue;
            }
            if let Some(last) = ranges.last_mut()
                && last.end() == range.start()
            {
                *last = ByteRange::new(last.start(), range.end())?;
            } else {
                ranges.push(range);
            }
        }
        if ranges.is_empty() {
            ranges.push(ByteRange::from_bytes(0, snapshot.text().byte_len())?);
        }
        Ok(Self { version: snapshot.version(), ranges })
    }

    pub fn ranges(&self) -> &[ByteRange] {
        &self.ranges
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LiteralOptions {
    /// Default is case-insensitive Unicode lowercase comparison.
    pub case_sensitive: bool,
}

fn equivalent(a: char, b: char, options: LiteralOptions) -> bool {
    if options.case_sensitive || a == b {
        return a == b;
    }
    if a.is_ascii() && b.is_ascii() {
        a.eq_ignore_ascii_case(&b)
    } else {
        a.to_lowercase().eq(b.to_lowercase())
    }
}

/// A compiled literal pattern. KMP maintains only pattern-sized state; its
/// comparison is per Unicode scalar (not normalization or full case folding).
pub struct Literal {
    pattern: Vec<char>,
    failure: Vec<usize>,
    options: LiteralOptions,
}

impl Literal {
    pub fn new(query: &str, options: LiteralOptions) -> Self {
        let pattern: Vec<_> = query.chars().collect();
        let mut failure = vec![0; pattern.len()];
        let mut matched = 0;
        for i in 1..pattern.len() {
            while matched > 0 && !equivalent(pattern[i], pattern[matched], options) {
                matched = failure[matched - 1];
            }
            if equivalent(pattern[i], pattern[matched], options) {
                matched += 1;
            }
            failure[i] = matched;
        }
        Self { pattern, failure, options }
    }

    /// Synchronous worker entry point. Returns nonoverlapping matches in
    /// source order, preserving UTF-8 byte ranges across piece boundaries.
    /// The caller supplies cancellation and a memory budget in match count.
    /// Never perform a long scan on the frontend event thread.
    pub fn collect(
        &self,
        snapshot: &DocumentSnapshot,
        scope: &Scope,
        max_matches: usize,
        mut cancelled: impl FnMut() -> bool,
    ) -> document::Result<Results> {
        check_version(scope.version, snapshot.version())?;
        let mut results = Results {
            version: snapshot.version(),
            matches: Vec::new(),
            state: ScanState::Complete,
        };
        if cancelled() {
            results.state = ScanState::Cancelled;
            return Ok(results);
        }
        if self.pattern.is_empty() {
            return Ok(results);
        }

        // Circular buffer of the last pattern.len() scalar start offsets.
        // This is needed even for case-insensitive matches of unequal UTF-8
        // byte lengths (e.g. Kelvin sign versus k).
        let mut starts = vec![0; self.pattern.len()];
        for &range in &scope.ranges {
            let mut matched = 0;
            let mut slot = 0;
            let mut base = range.start().get();
            let scanned = snapshot.text().visit_chunks(range, |chunk| {
                if cancelled() {
                    results.state = ScanState::Cancelled;
                    return Err(TextError::Cancelled);
                }
                for (offset, ch) in chunk.char_indices() {
                    starts[slot] = base + offset as u64;
                    slot = (slot + 1) % starts.len();
                    while matched > 0 && !equivalent(ch, self.pattern[matched], self.options) {
                        matched = self.failure[matched - 1];
                    }
                    if equivalent(ch, self.pattern[matched], self.options) {
                        matched += 1;
                    }
                    if matched == self.pattern.len() {
                        // Only report the limit if another actual match
                        // exists. Exactly max_matches can still be complete.
                        if results.matches.len() == max_matches {
                            results.state = ScanState::LimitReached;
                            return Err(TextError::Cancelled);
                        }
                        results.matches.push(ByteRange::from_bytes(
                            starts[slot], base + offset as u64 + ch.len_utf8() as u64,
                        )?);
                        // No overlapping edits or overlapping match selections.
                        matched = 0;
                    }
                }
                base += chunk.len() as u64;
                Ok(())
            });
            match scanned {
                Ok(()) => {}
                Err(TextError::Cancelled) if results.state != ScanState::Complete => break,
                Err(error) => return Err(error.into()),
            }
        }
        if results.state == ScanState::Complete && cancelled() {
            results.state = ScanState::Cancelled;
        }
        Ok(results)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanState {
    Complete,
    Cancelled,
    LimitReached,
}

/// A result belongs to one exact revision. Incomplete results may be previewed
/// but must not be used for all-match editing or cyclic navigation.
pub struct Results {
    version: DocumentVersion,
    matches: Vec<ByteRange>,
    state: ScanState,
}

impl Results {
    pub fn version(&self) -> DocumentVersion {
        self.version
    }

    pub fn matches(&self) -> &[ByteRange] {
        &self.matches
    }

    pub fn state(&self) -> ScanState {
        self.state
    }

    /// Strictly after/before the supplied match start (or cursor). Wrap at
    /// the first/last hit. The caller chooses the initial-match anchor.
    pub fn next(&self, document: &Document, offset: ByteOffset, direction: Direction)
        -> document::Result<Option<Selection>>
    {
        check_version(self.version, document.version())?;
        if self.state != ScanState::Complete || self.matches.is_empty() {
            return Ok(None);
        }
        let index = match direction {
            Direction::Forward => self.matches.partition_point(|r| r.start() <= offset) % self.matches.len(),
            Direction::Backward => {
                let i = self.matches.partition_point(|r| r.start() < offset);
                if i == 0 { self.matches.len() - 1 } else { i - 1 }
            }
        };
        let range = self.matches[index];
        Ok(Some(Selection::new(range.start(), range.end())))
    }

    /// Only complete, current results can become ordinary multi-selections.
    /// The editing engine handles any later replacement and its undo/redo.
    pub fn select_all(&self, document: &Document) -> document::Result<Option<SelectionSet>> {
        check_version(self.version, document.version())?;
        if self.state != ScanState::Complete || self.matches.is_empty() {
            return Ok(None);
        }
        let selections = self.matches.iter().map(|r| Selection::new(r.start(), r.end())).collect();
        Ok(Some(SelectionSet::new(document.text(), selections, 0)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::{DocumentId, HistoryLimits, Transaction, ViewId}, text::TextBuffer};

    fn document(text: &str) -> Document {
        Document::new(DocumentId(1), TextBuffer::from(text), HistoryLimits::default())
    }

    fn range(start: u64, end: u64) -> ByteRange {
        ByteRange::from_bytes(start, end).unwrap()
    }

    fn find(doc: &Document, query: &str, case_sensitive: bool, max: usize) -> Results {
        let snapshot = doc.snapshot();
        let scope = Scope::capture(&snapshot, &SelectionSet::default()).unwrap();
        Literal::new(query, LiteralOptions { case_sensitive })
            .collect(&snapshot, &scope, max, || false).unwrap()
    }

    #[test]
    fn literal_punctuation_case_and_multiline_keep_original_byte_coordinates() {
        let doc = document("Ą[0]\n ą[0]\r\nK k K");
        assert_eq!(find(&doc, "ą[0]", false, 10).matches(), &[range(0, 5), range(7, 12)]);
        assert_eq!(find(&doc, "ą[0]", true, 10).matches(), &[range(7, 12)]);
        assert_eq!(find(&doc, "\r\nK", true, 10).matches(), &[range(12, 17)]);
        assert_eq!(find(&doc, "k", false, 10).matches(), &[range(14, 17), range(18, 19), range(20, 21)]);
        assert!(find(&doc, "", false, 0).matches().is_empty());
    }

    #[test]
    fn frozen_union_does_not_cross_gaps_or_follow_later_selections() {
        let doc = document("ab ab ab ab");
        let snapshot = doc.snapshot();
        let selections = SelectionSet::new(doc.text(), vec![
            Selection::new(ByteOffset::new(0), ByteOffset::new(1)),
            Selection::new(ByteOffset::new(2), ByteOffset::new(1)),
            Selection::new(ByteOffset::new(4), ByteOffset::new(10)),
        ], 1).unwrap();
        let scope = Scope::capture(&snapshot, &selections).unwrap();
        assert_eq!(scope.ranges(), &[range(0, 2), range(4, 10)]);
        let query = Literal::new("ab", LiteralOptions::default());
        let results = query.collect(&snapshot, &scope, 10, || false).unwrap();
        assert_eq!(results.matches(), &[range(0, 2), range(6, 8)]);
        let query = Literal::new("ab ab", LiteralOptions::default());
        assert_eq!(query.collect(&snapshot, &scope, 10, || false).unwrap().matches(), &[]);
    }

    #[test]
    fn cross_piece_matches_nonoverlap_and_linear_repeated_prefixes() {
        let prefix = "x".repeat(65535);
        let doc = document(&format!("{prefix}AżB aaaaaa"));
        assert_eq!(find(&doc, "ażb", false, 10).matches(), &[range(65535, 65539)]);
        assert_eq!(find(&doc, "aaa", true, 10).matches(), &[range(65540, 65543), range(65543, 65546)]);
        let doc = document(&format!("{}b", "a".repeat(131072)));
        assert_eq!(find(&doc, "aaaaab", true, 10).matches(), &[range(131067, 131073)]);
    }

    #[test]
    fn limit_exact_completion_cancellation_and_stale_results_are_safe() {
        let mut doc = document("a a a");
        let partial = find(&doc, "a", true, 2);
        assert_eq!(partial.state(), ScanState::LimitReached);
        assert!(partial.select_all(&doc).unwrap().is_none());
        assert!(partial.next(&doc, ByteOffset::new(0), Direction::Forward).unwrap().is_none());
        let full = find(&doc, "a", true, 3);
        assert_eq!(full.state(), ScanState::Complete);
        let snapshot = doc.snapshot();
        let scope = Scope::capture(&snapshot, &SelectionSet::default()).unwrap();
        let cancelled = Literal::new("a", LiteralOptions::default())
            .collect(&snapshot, &scope, 3, || true).unwrap();
        assert_eq!(cancelled.state(), ScanState::Cancelled);
        assert!(cancelled.select_all(&doc).unwrap().is_none());
        let all = full.select_all(&doc).unwrap().unwrap();
        doc.commit(Transaction::replace_selections(doc.version(), ViewId(1), all, "ż", None)).unwrap();
        assert!(matches!(full.select_all(&doc), Err(DocumentError::StaleRevision)));
        assert!(matches!(Literal::new("a", LiteralOptions::default())
            .collect(&doc.snapshot(), &scope, 5, || false), Err(DocumentError::StaleRevision)));
        assert_eq!(doc.text().read(range(0, doc.text().byte_len())).unwrap(), "ż ż ż");
        doc.undo(doc.version(), ViewId(1)).unwrap().unwrap();
        assert_eq!(doc.text().read(range(0, 5)).unwrap(), "a a a");
        assert_eq!(doc.undo_depth(), 0);
    }

    #[test]
    fn cancellation_during_scan_and_document_identity_are_checked() {
        let doc = document(&"a".repeat(150_000));
        let snapshot = doc.snapshot();
        let scope = Scope::capture(&snapshot, &SelectionSet::default()).unwrap();
        let mut checks = 0;
        let result = Literal::new("a", LiteralOptions::default())
            .collect(&snapshot, &scope, 150_000, || {
                checks += 1;
                checks == 3 // initial check, first piece, then second piece
            }).unwrap();
        assert_eq!(result.state(), ScanState::Cancelled);
        assert!(!result.matches().is_empty());
        assert!(result.matches().len() < 150_000);
        assert!(result.select_all(&doc).unwrap().is_none());

        let other = Document::new(DocumentId(2), doc.text().clone(), HistoryLimits::default());
        assert!(matches!(result.select_all(&other), Err(DocumentError::WrongDocument)));
    }

    #[test]
    fn streaming_results_agree_with_independent_string_search() {
        let mut seed = 7_u64;
        for _ in 0..100 {
            let mut input = String::new();
            for _ in 0..250 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                input.push(['a', 'b', 'ą', '😀', '\n', 'A'][(seed >> 32) as usize % 6]);
            }
            let doc = document(&input);
            for query in ["a", "ab", "aa", "ą", "😀a", "\n", "bą", "A"] {
                let expected: Vec<_> = input.match_indices(query)
                    .map(|(at, matched)| range(at as u64, (at + matched.len()) as u64))
                    .collect();
                let result = find(&doc, query, true, 250);
                assert_eq!(result.state(), ScanState::Complete);
                assert_eq!(result.matches(), expected.as_slice());
            }
        }
    }

    #[test]
    fn cyclic_navigation_uses_match_starts() {
        let doc = document("a a a");
        let results = find(&doc, "a", true, 10);
        let next = |at, direction| results.next(&doc, ByteOffset::new(at), direction).unwrap().unwrap().range();
        assert_eq!(next(0, Direction::Forward), range(2, 3));
        assert_eq!(next(4, Direction::Forward), range(0, 1));
        assert_eq!(next(0, Direction::Backward), range(4, 5));
        assert_eq!(next(4, Direction::Backward), range(2, 3));
    }
}
