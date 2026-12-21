//! Document identity, selection-independent text state, transactions and
//! per-document history. A view owns its selections; this module returns
//! selection consequences and position maps, not UI or keymap state.

mod change;
mod selection;

pub use change::{Affinity, Change, ChangeMap, ChangeSequence};
pub use selection::{Selection, SelectionSet};

use crate::text::{ByteRange, Edit, TextBuffer, TextError};
use std::{collections::VecDeque, fmt};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DocumentId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Revision(u64);
impl Revision {
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// The owning application allocates unique document and view IDs. A version
/// stamps worker requests; it changes on each edit, Undo and Redo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocumentVersion {
    pub document: DocumentId,
    pub revision: Revision,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UndoGroup(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryLimits {
    pub entries: usize,
    pub steps_per_group: usize,
}
impl Default for HistoryLimits {
    fn default() -> Self {
        Self {
            entries: 1000,
            steps_per_group: 1024,
        }
    }
}

#[derive(Debug)]
pub enum DocumentError {
    Text(TextError),
    WrongDocument,
    StaleRevision,
    RevisionExhausted,
    ReadOnly,
    ModifiedDocument,
    InvalidSelections,
    InvalidSelectionOutcome,
}
pub type Result<T> = std::result::Result<T, DocumentError>;

impl fmt::Display for DocumentError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(error) => write!(out, "{error}"),
            Self::WrongDocument => write!(out, "operation targets a different document"),
            Self::StaleRevision => write!(out, "operation targets an outdated revision"),
            Self::RevisionExhausted => write!(out, "document revision counter exhausted"),
            Self::ReadOnly => write!(out, "document is read-only"),
            Self::ModifiedDocument => write!(out, "unsaved changes prevent external reload"),
            Self::InvalidSelections => {
                write!(out, "a selection set needs one valid primary selection")
            }
            Self::InvalidSelectionOutcome => {
                write!(out, "selection outcome does not match the edit plan")
            }
        }
    }
}

impl std::error::Error for DocumentError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Text(error) => Some(error),
            _ => None,
        }
    }
}
impl From<TextError> for DocumentError {
    fn from(error: TextError) -> Self {
        Self::Text(error)
    }
}

/// What the initiating view receives after the transaction.
#[derive(Clone, Debug)]
pub enum SelectionAfter {
    /// Remap existing selections with documented affinities.
    Map,
    /// Exactly one replacement per normalized selection; collapse to the
    /// corresponding replacement end, not the end of an adjacent edit.
    ReplacementEnds,
    /// Collapse to the end of each sorted edit range while retaining the
    /// initiating view's original selection state for Undo. The primary
    /// index is in sorted edit order, not original view-selection order.
    EditEnds { primary: usize },
    /// One caret inside each sorted replacement, at a UTF-8 byte boundary
    /// relative to its inserted text. Retain the original selections for Undo.
    EditCarets { primary: usize, offsets: Vec<usize> },
    /// A command may intentionally produce selected text in post-edit coordinates.
    Explicit(SelectionSet),
}

#[derive(Clone, Debug)]
pub struct Transaction {
    pub expected: DocumentVersion,
    pub view: ViewId,
    pub selections: SelectionSet,
    pub edits: Vec<Edit>,
    pub after: SelectionAfter,
    pub group: Option<UndoGroup>,
}

impl Transaction {
    /// Common operation for typing, paste, deletion or replacement at every
    /// normalized selection. It still uses the general transaction path.
    pub fn replace_selections(
        expected: DocumentVersion,
        view: ViewId,
        selections: SelectionSet,
        replacement: &str,
        group: Option<UndoGroup>,
    ) -> Self {
        let edits = selections
            .as_slice()
            .iter()
            .map(|selection| Edit::new(selection.range(), replacement))
            .collect();
        Self {
            expected,
            view,
            selections,
            edits,
            after: SelectionAfter::ReplacementEnds,
            group,
        }
    }
}

/// Immutable worker/save snapshot. Its private state identity refers to actual
/// retained contents rather than the monotonic analysis revision.
#[derive(Clone)]
pub struct DocumentSnapshot {
    version: DocumentVersion,
    state: State,
}
impl DocumentSnapshot {
    pub fn version(&self) -> DocumentVersion {
        self.version
    }
    pub fn text(&self) -> &TextBuffer {
        &self.state.text
    }
}

#[derive(Clone)]
struct State {
    identity: Revision,
    text: TextBuffer,
}

struct HistoryEntry {
    before: State,
    after: State,
    view: ViewId,
    before_selections: SelectionSet,
    after_selections: SelectionSet,
    changes: ChangeSequence,
    group: Option<UndoGroup>,
}

/// The view owner applies `selections` to `view`, remaps other views through
/// `changes`, and notifies analysis using the new version. No-op edits return
/// the same version and an empty sequence. Evictions are explicit feedback.
#[derive(Debug)]
pub struct Outcome {
    pub version: DocumentVersion,
    pub view: ViewId,
    pub selections: SelectionSet,
    pub changes: ChangeSequence,
    pub history_evicted: usize,
    pub group_split: bool,
}

pub struct Document {
    id: DocumentId,
    revision: Revision,
    current: State,
    saved: Revision,
    read_only: bool,
    limits: HistoryLimits,
    undo: VecDeque<HistoryEntry>,
    redo: Vec<HistoryEntry>,
}

impl Document {
    pub fn new(id: DocumentId, text: TextBuffer, limits: HistoryLimits) -> Self {
        let revision = Revision(0);
        Self {
            id,
            revision,
            current: State {
                identity: revision,
                text,
            },
            saved: revision,
            read_only: false,
            limits,
            undo: VecDeque::new(),
            redo: Vec::new(),
        }
    }

    pub fn version(&self) -> DocumentVersion {
        DocumentVersion {
            document: self.id,
            revision: self.revision,
        }
    }
    pub fn text(&self) -> &TextBuffer {
        &self.current.text
    }
    pub fn snapshot(&self) -> DocumentSnapshot {
        DocumentSnapshot {
            version: self.version(),
            state: self.current.clone(),
        }
    }
    /// Saving creates an undo group boundary at capture time, not only after
    /// a possibly asynchronous write completes.
    pub fn snapshot_for_save(&mut self) -> DocumentSnapshot {
        self.break_group();
        self.snapshot()
    }

    /// Adopt a verified disk revision only while clean. Keep document
    /// identity and monotonic revisions, but clear old history at this
    /// explicit external replacement boundary.
    pub fn reload_clean(&mut self, text: TextBuffer) -> Result<()> {
        if self.is_modified() {
            return Err(DocumentError::ModifiedDocument);
        }
        let revision = self.next_revision()?;
        self.current = State {
            identity: revision,
            text,
        };
        self.revision = revision;
        self.saved = revision;
        self.undo.clear();
        self.redo.clear();
        Ok(())
    }

    pub fn is_modified(&self) -> bool {
        self.current.identity != self.saved
    }
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }
    pub fn set_read_only(&mut self, value: bool) {
        self.read_only = value;
        self.break_group();
    }
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }
    pub fn redo_depth(&self) -> usize {
        self.redo.len()
    }

    /// Called only after the actual save of this snapshot succeeds. A stale
    /// saved snapshot does not falsely mark newer edits clean. The file layer
    /// must serialize saves and report their true completion order.
    pub fn mark_saved(&mut self, snapshot: &DocumentSnapshot) -> Result<()> {
        if snapshot.version.document != self.id {
            return Err(DocumentError::WrongDocument);
        }
        self.saved = snapshot.state.identity;
        self.break_group();
        Ok(())
    }

    /// Movement, command boundaries, typing pause and save can break grouping.
    /// Time policy belongs to the event/command layer.
    pub fn break_group(&mut self) {
        if let Some(last) = self.undo.back_mut() {
            last.group = None;
        }
    }

    fn check(&self, expected: DocumentVersion) -> Result<()> {
        if expected.document != self.id {
            return Err(DocumentError::WrongDocument);
        }
        if expected.revision != self.revision {
            return Err(DocumentError::StaleRevision);
        }
        if self.read_only {
            return Err(DocumentError::ReadOnly);
        }
        Ok(())
    }

    fn next_revision(&self) -> Result<Revision> {
        self.revision
            .0
            .checked_add(1)
            .map(Revision)
            .ok_or(DocumentError::RevisionExhausted)
    }

    pub fn commit(&mut self, mut transaction: Transaction) -> Result<Outcome> {
        self.check(transaction.expected)?;
        transaction.selections.validate(self.text())?;
        transaction
            .edits
            .sort_unstable_by_key(|edit| (edit.range.start(), edit.range.end()));
        validate_edits(self.text(), &transaction.edits)?;
        if matches!(&transaction.after, SelectionAfter::ReplacementEnds)
            && (transaction.edits.len() != transaction.selections.as_slice().len()
                || transaction
                    .edits
                    .iter()
                    .zip(transaction.selections.as_slice())
                    .any(|(edit, selection)| edit.range != selection.range()))
        {
            return Err(DocumentError::InvalidSelectionOutcome);
        }

        let edit_ends = match &transaction.after {
            SelectionAfter::ReplacementEnds => Some((
                transaction
                    .edits
                    .iter()
                    .map(|edit| edit.range)
                    .collect::<Vec<_>>(),
                transaction.selections.primary_index(),
            )),
            SelectionAfter::EditEnds { primary } => {
                if *primary >= transaction.edits.len() {
                    return Err(DocumentError::InvalidSelectionOutcome);
                }
                Some((
                    transaction.edits.iter().map(|edit| edit.range).collect(),
                    *primary,
                ))
            }
            _ => None,
        };

        let edit_carets = if let SelectionAfter::EditCarets { primary, offsets } = &transaction.after {
            if *primary >= transaction.edits.len() || offsets.len() != transaction.edits.len() {
                return Err(DocumentError::InvalidSelectionOutcome);
            }
            let mut old_end = 0u64;
            let mut new_end = 0u64;
            let mut carets = Vec::with_capacity(offsets.len());
            for (edit, &offset) in transaction.edits.iter().zip(offsets) {
                if !edit.text.is_char_boundary(offset) {
                    return Err(DocumentError::InvalidSelectionOutcome);
                }
                let start = new_end.checked_add(edit.range.start().get() - old_end)
                    .ok_or(TextError::TooLarge)?;
                new_end = start.checked_add(edit.text.len() as u64).ok_or(TextError::TooLarge)?;
                old_end = edit.range.end().get();
                carets.push(Selection::caret(crate::text::ByteOffset::new(start + offset as u64)));
            }
            Some((carets, *primary))
        } else {
            None
        };

        // Omit unchanged replacements without changing the original selection
        // plan. This prevents phantom dirty state, maps or undo entries.
        let mut effective = Vec::new();
        for edit in transaction.edits {
            if !unchanged(self.text(), &edit)? {
                effective.push(edit);
            }
        }
        let map = ChangeMap::from_edits(self.text().byte_len(), &effective)?;
        let changes = if effective.is_empty() {
            ChangeSequence::default()
        } else {
            ChangeSequence(vec![map.clone()])
        };
        let updated = self.text().apply_edits(&effective)?;
        let selections = match transaction.after {
            SelectionAfter::Map => changes.map_selections(&transaction.selections, &updated)?,
            SelectionAfter::Explicit(next) => {
                next.validate(&updated)?;
                next
            }
            SelectionAfter::EditCarets { .. } => {
                let (carets, primary) = edit_carets.expect("validated edit carets");
                SelectionSet::new(&updated, carets, primary)?
            }
            SelectionAfter::ReplacementEnds | SelectionAfter::EditEnds { .. } => {
                let (ranges, primary) = edit_ends.expect("validated edit-end plan");
                let carets = ranges
                    .into_iter()
                    .map(|range| {
                        let end = if range.is_empty() {
                            map.map(range.start(), Affinity::After)?
                        } else {
                            // Before excludes a separate edit starting at this end.
                            map.map(range.end(), Affinity::Before)?
                        };
                        Ok(Selection::caret(end))
                    })
                    .collect::<Result<Vec<_>>>()?;
                SelectionSet::new(&updated, carets, primary)?
            }
        };
        let mut history_evicted = 0;
        let mut group_split = false;
        if !effective.is_empty() {
            let revision = self.next_revision()?;
            let next = State {
                identity: revision,
                text: updated,
            };
            let contiguous = self.redo.is_empty()
                && self.undo.back().is_some_and(|last| {
                    transaction.group.is_some()
                        && last.group == transaction.group
                        && last.view == transaction.view
                        && last.after_selections == transaction.selections
                });
            let join_group = contiguous
                && self.undo.back().unwrap().changes.0.len() < self.limits.steps_per_group.max(1);
            group_split = contiguous && !join_group;
            self.redo.clear();
            if join_group {
                let last = self.undo.back_mut().unwrap();
                last.after = next.clone();
                last.after_selections = selections.clone();
                last.changes.0.extend(changes.0.iter().cloned());
            } else {
                self.undo.push_back(HistoryEntry {
                    before: self.current.clone(),
                    after: next.clone(),
                    view: transaction.view,
                    before_selections: transaction.selections,
                    after_selections: selections.clone(),
                    changes: changes.clone(),
                    group: transaction.group,
                });
            }
            while self.undo.len() > self.limits.entries {
                self.undo.pop_front();
                history_evicted += 1;
            }
            self.revision = revision;
            self.current = next;
        }
        Ok(Outcome {
            version: self.version(),
            view: transaction.view,
            selections,
            changes,
            history_evicted,
            group_split,
        })
    }

    pub fn undo(&mut self, expected: DocumentVersion, active: ViewId) -> Result<Option<Outcome>> {
        self.check(expected)?;
        if self.undo.is_empty() {
            return Ok(None);
        }
        let revision = self.next_revision()?;
        let mut entry = self.undo.pop_back().unwrap();
        entry.group = None;
        self.current = entry.before.clone();
        self.revision = revision;
        let outcome = Outcome {
            version: self.version(),
            view: active,
            selections: entry.before_selections.clone(),
            changes: entry.changes.inverse(),
            history_evicted: 0,
            group_split: false,
        };
        self.redo.push(entry);
        self.break_group();
        Ok(Some(outcome))
    }

    pub fn redo(&mut self, expected: DocumentVersion, active: ViewId) -> Result<Option<Outcome>> {
        self.check(expected)?;
        if self.redo.is_empty() {
            return Ok(None);
        }
        let revision = self.next_revision()?;
        let mut entry = self.redo.pop().unwrap();
        entry.group = None;
        self.current = entry.after.clone();
        self.revision = revision;
        let outcome = Outcome {
            version: self.version(),
            view: active,
            selections: entry.after_selections.clone(),
            changes: entry.changes.clone(),
            history_evicted: 0,
            group_split: false,
        };
        self.undo.push_back(entry);
        Ok(Some(outcome))
    }
}

fn validate_edits(text: &TextBuffer, edits: &[Edit]) -> Result<()> {
    let mut previous: Option<ByteRange> = None;
    for edit in edits {
        for offset in [edit.range.start(), edit.range.end()] {
            if !text.is_boundary(offset)? {
                return Err(TextError::InvalidBoundary(offset).into());
            }
        }
        if let Some(prev) = previous
            && (prev.start() == edit.range.start() || prev.end() > edit.range.start())
        {
            return Err(TextError::OverlappingEdits.into());
        }
        previous = Some(edit.range);
    }
    Ok(())
}

fn unchanged(text: &TextBuffer, edit: &Edit) -> Result<bool> {
    if edit.range.len() != edit.text.len() as u64 {
        return Ok(false);
    }
    let mut rest = edit.text.as_bytes();
    let mut equal = true;
    text.visit_chunks(edit.range, |chunk| {
        let count = chunk.len();
        equal &= chunk.as_bytes() == &rest[..count];
        rest = &rest[count..];
        Ok(())
    })?;
    Ok(equal)
}

#[cfg(test)]
mod tests;
