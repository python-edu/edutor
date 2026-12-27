//! Frozen, bounded early editing regions. Use the same command engine and
//! replay effective transactions in chronological order on the stable base.
use super::{Frame, Opening, Prepared};
use crate::{
    commands::{self, Command, CursorState, Direction, Motion},
    document::{
        Affinity, ChangeSequence, Document, DocumentError, DocumentId, HistoryLimits,
        SelectionAfter, SelectionSet, Transaction, ViewId,
    },
    text::{ByteOffset, ByteRange, Edit, LineIndex, TextBuffer, TextError},
};
use std::{
    collections::BTreeMap,
    fmt,
    fs::OpenOptions,
    io::{self, BufWriter, Write},
    ops::Range,
    path::Path,
};

const MAX_REGIONS: usize = 64;
const MAX_CAPTURE_BYTES: u64 = 64 * 1024;
const MAX_REGION_BYTES: u64 = 1024 * 1024;
const MAX_JOURNAL_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_EARLY_ACTIONS: usize = 1000;

#[derive(Debug)]
pub enum EarlyError {
    Text(TextError),
    Document(DocumentError),
    Command(commands::CommandError),
    Invalid(&'static str),
    Conflict,
    Limit,
}
impl fmt::Display for EarlyError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(e) => write!(out, "{e}"),
            Self::Document(e) => write!(out, "{e}"),
            Self::Command(e) => write!(out, "{e}"),
            Self::Invalid(e) => write!(out, "{e}"),
            Self::Conflict => write!(out, "opening or captured source bytes no longer match"),
            Self::Limit => write!(out, "early edit resource limit; wait for stable document"),
        }
    }
}
impl std::error::Error for EarlyError {}
impl From<TextError> for EarlyError {
    fn from(value: TextError) -> Self {
        Self::Text(value)
    }
}
impl From<DocumentError> for EarlyError {
    fn from(value: DocumentError) -> Self {
        Self::Document(value)
    }
}
impl From<commands::CommandError> for EarlyError {
    fn from(value: commands::CommandError) -> Self {
        Self::Command(value)
    }
}
type Result<T> = std::result::Result<T, EarlyError>;

struct Region {
    original: String,
    current: TextBuffer,
    source_len: u64,
}

struct Action {
    anchor: u64,
    view: ViewId,
    before: TextBuffer,
    after: TextBuffer,
    before_selections: SelectionSet,
    after_selections: SelectionSet,
    edits: Vec<Edit>,
    changes: ChangeSequence,
    inserted_bytes: usize,
}

/// Only local status is returned: temporary region revision IDs must never
/// be mistaken for revisions of the adopted full document.
#[derive(Debug)]
pub struct EarlyCommandOutcome {
    pub changed: bool,
    pub unmatched: usize,
    /// Local effective edit ranges (never adopted document coordinates).
    pub changes: ChangeSequence,
}

/// Undo/Redo returns the actual region and directional selections. A caller
/// can restore that region's viewport and its local cursor state.
#[derive(Debug)]
pub struct EarlyOutcome {
    pub anchor: u64,
    pub view: ViewId,
    pub selections: SelectionSet,
}

/// Kept separately from the opening worker: cancellation, read failure or
/// source conflict cannot discard accepted user text. All offsets are local
/// to the region except its original source anchor.
pub struct EarlyEdits {
    opening: u64,
    regions: BTreeMap<u64, Region>,
    actions: Vec<Action>,
    applied: usize,
}

impl EarlyEdits {
    pub fn new(opening: &Opening) -> Self {
        Self {
            opening: opening.id,
            regions: BTreeMap::new(),
            actions: Vec::new(),
            applied: 0,
        }
    }

    /// Freeze consecutive *complete* physical rows from the exact published
    /// frame. Clipped previews are not editable. Revisit an existing region
    /// by its anchor; overlapping captures never replace prior user text.
    pub fn capture(&mut self, frame: &Frame, rows: Range<usize>) -> Result<u64> {
        if frame.opening != self.opening {
            return Err(EarlyError::Conflict);
        }
        let rows =
            frame
                .rows
                .get(rows)
                .filter(|rows| !rows.is_empty())
                .ok_or(EarlyError::Invalid(
                    "capture requires at least one visible row",
                ))?;
        let anchor = rows[0].start;
        let mut bytes = Vec::new();
        let mut end = anchor;
        for row in rows {
            if !row.complete || row.start != end {
                return Err(EarlyError::Invalid(
                    "capture requires contiguous complete rows",
                ));
            }
            end += row.bytes.len() as u64;
            if end - anchor > MAX_CAPTURE_BYTES {
                return Err(EarlyError::Limit);
            }
            bytes.extend_from_slice(&row.bytes);
        }
        let original =
            String::from_utf8(bytes).map_err(|error| TextError::InvalidUtf8(error.utf8_error()))?;
        if let Some(region) = self.regions.get(&anchor) {
            return if region.original == original {
                Ok(anchor)
            } else {
                Err(EarlyError::Invalid("reuse the existing captured region"))
            };
        }
        if self.regions.len() == MAX_REGIONS {
            return Err(EarlyError::Limit);
        }
        for (&other, region) in &self.regions {
            let other_end = other + region.original.len() as u64;
            // Ambiguous insertion-only anchors cannot touch another region.
            let overlaps = if other == other_end || anchor == end {
                other <= end && anchor <= other_end
            } else {
                anchor < other_end && other < end
            };
            if overlaps {
                return Err(EarlyError::Invalid(
                    "overlapping capture; reuse existing region",
                ));
            }
        }
        self.regions.insert(
            anchor,
            Region {
                current: TextBuffer::from(original.as_str()),
                original,
                source_len: frame.source_len,
            },
        );
        Ok(anchor)
    }

    pub fn text(&self, anchor: u64) -> Result<&TextBuffer> {
        self.regions
            .get(&anchor)
            .map(|r| &r.current)
            .ok_or(EarlyError::Invalid("unknown captured region"))
    }
    pub fn undo_depth(&self) -> usize {
        self.applied
    }
    pub fn redo_depth(&self) -> usize {
        self.actions.len() - self.applied
    }

    /// Invoke the actual shared command core within frozen local coordinates.
    /// No source I/O. Reject document-wide or boundary-ambiguous operations
    /// until preparation is complete, rather than perform a partial edit.
    /// Each accepted editing command is one early Undo step.
    pub fn execute(
        &mut self,
        anchor: u64,
        view: ViewId,
        cursors: &mut CursorState,
        command: Command,
    ) -> Result<EarlyCommandOutcome> {
        let region = self
            .regions
            .get_mut(&anchor)
            .ok_or(EarlyError::Invalid("unknown captured region"))?;
        if matches!(
            command,
            Command::Undo { .. }
                | Command::Redo { .. }
                | Command::JumpBack
                | Command::JumpForward
                | Command::SelectObject { .. }
                | Command::SelectAll
                | Command::SelectLineRange { .. }
                | Command::ToggleComment { .. }
                | Command::DeleteLines { .. }
                | Command::DeleteMotion { .. }
                | Command::ReplaceChars { .. }
                | Command::ChangeLines { .. }
                | Command::Move {
                    motion: Motion::DocumentStart
                        | Motion::DocumentEnd
                        | Motion::LastLineStart
                        | Motion::GoToLine(_)
                        | Motion::LineStartRelative(_),
                    ..
                }
        ) {
            return Err(EarlyError::Invalid(
                "command needs the complete document or early history",
            ));
        }
        let source_end = anchor + region.original.len() as u64;
        let left_edge = anchor > 0;
        let right_edge = source_end < region.source_len;
        let before = region.current.clone();
        let len = before.byte_len();

        // The entire local file is a normal immutable buffer. Its artificial
        // ends are not actual document boundaries. A caret at the right edge
        // belongs to the next physical line, except for a genuine EOF.
        let uses_head = matches!(
            command,
            Command::Move { .. } | Command::DeleteToLineEnd | Command::SelectLines { .. } | Command::NewLine { .. }
        );
        if right_edge
            && cursors
                .selections()
                .as_slice()
                .iter()
                .any(|s| s.head.get() == len && (s.is_caret() || uses_head))
        {
            return Err(EarlyError::Invalid(
                "capture the next region or wait for opening",
            ));
        }
        if let Command::InsertText { text, .. } = &command
            && text
                .len()
                .saturating_mul(cursors.selections().as_slice().len())
                > MAX_REGION_BYTES as usize
        {
            return Err(EarlyError::Limit);
        }
        if left_edge
            && matches!(
                command,
                Command::Delete {
                    direction: Direction::Backward,
                    ..
                }
            )
            && cursors
                .selections()
                .as_slice()
                .iter()
                .any(|s| s.is_caret() && s.head.get() == 0)
        {
            return Err(EarlyError::Invalid("deletion needs an uncaptured region"));
        }
        let mut work = Document::new(
            DocumentId(self.opening),
            before.clone(),
            HistoryLimits::default(),
        );
        let before_selections = cursors.selections().clone();
        let mut next = cursors.clone();
        let version = work.version();
        let result = commands::execute(&mut work, version, view, &mut next, command.clone())?;
        let editing = result
            .document_change
            .as_ref()
            .is_some_and(|o| !o.changes.maps().is_empty());

        // Motions needing context across artificial edges cannot use a
        // clipped result as a complete motion. A finished local line/range
        // operation may legitimately land at a physical row boundary.
        if !editing {
            let directional = matches!(
                command,
                Command::Move {
                    motion: Motion::Character(_)
                        | Motion::Line(_)
                        | Motion::LineCaret(_)
                        | Motion::Word { .. }
                        | Motion::WordEnd(_),
                    ..
                } | Command::SelectLines { .. }
            );
            if directional
                && next.selections().as_slice().iter().any(|s| {
                    (left_edge && s.head.get() == 0) || (right_edge && s.head.get() == len)
                })
            {
                return Err(EarlyError::Invalid("motion reaches an uncaptured region"));
            }
            *cursors = next;
            return Ok(EarlyCommandOutcome {
                changed: false,
                unmatched: result.unmatched,
                changes: ChangeSequence::default(),
            });
        }
        // A non-final region must keep its outer LF. Removing it would
        // change the physical-line context of the next uncaptured/adjacent
        // region and make subsequent local line commands ambiguous.
        if right_edge {
            let text = work.text();
            if text.is_empty()
                || text
                    .line_start(LineIndex::new(text.line_count() - 1))?
                    .get()
                    != text.byte_len()
            {
                return Err(EarlyError::Invalid("edit would join an uncaptured region"));
            }
        }
        if work.text().byte_len() > MAX_REGION_BYTES || self.applied >= MAX_EARLY_ACTIONS {
            return Err(EarlyError::Limit);
        }
        let map = &result.document_change.as_ref().unwrap().changes.maps()[0];
        let mut edits = Vec::new();
        let mut inserted_bytes = 0usize;
        for change in map.changes() {
            if let Command::Delete { direction, .. } = command
                && before_selections.as_slice().iter().any(|s| s.is_caret())
                && ((left_edge
                    && direction == Direction::Backward
                    && change.old.start().get() == 0)
                    || (right_edge
                        && direction == Direction::Forward
                        && change.old.end().get() == len))
            {
                return Err(EarlyError::Invalid(
                    "deletion may cross an uncaptured region",
                ));
            }
            let text = work.text().read(change.new)?;
            inserted_bytes += text.len();
            edits.push(Edit::new(change.old, text));
        }
        let stored: usize = self.actions[..self.applied]
            .iter()
            .map(|a| a.inserted_bytes)
            .sum();
        if stored.saturating_add(inserted_bytes) > MAX_JOURNAL_BYTES {
            return Err(EarlyError::Limit);
        }
        self.actions.truncate(self.applied);
        self.actions.push(Action {
            anchor,
            view,
            before,
            after: work.text().clone(),
            before_selections,
            after_selections: next.selections().clone(),
            edits,
            changes: result.document_change.as_ref().unwrap().changes.clone(),
            inserted_bytes,
        });
        self.applied += 1;
        region.current = work.text().clone();
        *cursors = next;
        Ok(EarlyCommandOutcome {
            changed: true,
            unmatched: result.unmatched,
            changes: result.document_change.unwrap().changes,
        })
    }

    pub fn undo(&mut self) -> Option<EarlyOutcome> {
        let index = self.applied.checked_sub(1)?;
        let action = &self.actions[index];
        self.regions.get_mut(&action.anchor).unwrap().current = action.before.clone();
        self.applied = index;
        Some(EarlyOutcome {
            anchor: action.anchor,
            view: action.view,
            selections: action.before_selections.clone(),
        })
    }

    pub fn redo(&mut self) -> Option<EarlyOutcome> {
        let action = self.actions.get(self.applied)?;
        self.regions.get_mut(&action.anchor).unwrap().current = action.after.clone();
        self.applied += 1;
        Some(EarlyOutcome {
            anchor: action.anchor,
            view: action.view,
            selections: action.after_selections.clone(),
        })
    }

    /// Translate the captured region's local selections into the adopted
    /// document. Length differences in earlier regions shift later anchors.
    pub fn document_selections(
        &self,
        document: &Document,
        anchor: u64,
        selections: &SelectionSet,
    ) -> Result<SelectionSet> {
        selections.validate(self.text(anchor)?)?;
        let mut start = i128::from(anchor);
        for (_, region) in self.regions.range(..anchor) {
            start += i128::from(region.current.byte_len()) - region.original.len() as i128;
        }
        let shifted = selections.shifted(u64::try_from(start).map_err(|_| TextError::TooLarge)?)?;
        shifted.validate(document.text())?;
        Ok(shifted)
    }

    /// If this source position belongs to a frozen region, map it through
    /// accepted local edits. Half-open regions keep adjacent captures distinct.
    pub fn captured_position(&self, source: u64) -> Result<Option<(u64, ByteOffset)>> {
        let Some((&anchor, region)) = self.regions.range(..=source).next_back() else {
            return Ok(None);
        };
        let len = region.original.len() as u64;
        if source >= anchor + len && !(len == 0 && source == anchor) {
            return Ok(None);
        }
        let mut local = ByteOffset::new(source - anchor);
        for action in self.actions[..self.applied]
            .iter()
            .filter(|a| a.anchor == anchor)
        {
            local = action.changes.map(local, Affinity::Before)?;
        }
        Ok(Some((anchor, local)))
    }

    /// Transfer the latest completed provisional frame anchor into the
    /// adopted document, following early changes before/inside its region.
    /// Call immediately after adoption, before subsequent normal edits.
    pub fn document_frame_anchor(&self, document: &Document, frame: &Frame) -> Result<ByteOffset> {
        if frame.opening != self.opening {
            return Err(EarlyError::Conflict);
        }
        let original = frame.anchor;
        let mut base = i128::from(original);
        for (&anchor, region) in self.regions.range(..=original) {
            let len = region.original.len() as u64;
            if original >= anchor + len && len != 0 {
                base += i128::from(region.current.byte_len()) - i128::from(len);
            } else {
                let mut local = ByteOffset::new(original - anchor);
                for action in self.actions[..self.applied]
                    .iter()
                    .filter(|a| a.anchor == anchor)
                {
                    local = action.changes.map(local, Affinity::Before)?;
                }
                base += i128::from(local.get()) - i128::from(original - anchor);
                break;
            }
        }
        let byte = ByteOffset::new(u64::try_from(base).map_err(|_| TextError::TooLarge)?);
        Ok(document.text().line_start(document.text().line_of(byte)?)?)
    }

    /// Replay all accepted actions, then restore the redo position. The
    /// frozen journal survives *every* error and can be exported for review.
    /// This performs disk I/O; run on a handoff worker, not the UI thread.
    pub fn adopt(
        &self,
        prepared: &Prepared,
        id: DocumentId,
        limits: HistoryLimits,
    ) -> Result<Document> {
        if prepared.opening != self.opening {
            return Err(EarlyError::Conflict);
        }
        if self.actions.len() > limits.entries {
            return Err(EarlyError::Limit);
        }
        let source = prepared.source.reopen()?;
        for (&anchor, region) in &self.regions {
            let range = ByteRange::from_bytes(anchor, anchor + region.original.len() as u64)?;
            if prepared.text.read(range)? != region.original {
                return Err(EarlyError::Conflict);
            }
        }
        let mut doc = Document::new(id, prepared.text.clone(), limits);
        let mut lengths: BTreeMap<u64, u64> = self
            .regions
            .iter()
            .map(|(&anchor, region)| (anchor, region.original.len() as u64))
            .collect();
        for action in &self.actions {
            let mut start = i128::from(action.anchor);
            for (&anchor, &length) in lengths.range(..action.anchor) {
                start += i128::from(length) - self.regions[&anchor].original.len() as i128;
            }
            let start = u64::try_from(start).map_err(|_| TextError::TooLarge)?;
            let shift =
                |offset: ByteOffset| offset.get().checked_add(start).ok_or(TextError::TooLarge);
            let edits = action
                .edits
                .iter()
                .map(|edit| {
                    Ok(Edit::new(
                        ByteRange::from_bytes(
                            shift(edit.range.start())?,
                            shift(edit.range.end())?,
                        )?,
                        &edit.text,
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            doc.commit(Transaction {
                expected: doc.version(),
                view: action.view,
                selections: action.before_selections.shifted(start)?,
                edits,
                after: SelectionAfter::Explicit(action.after_selections.shifted(start)?),
                group: None,
            })?;
            lengths.insert(action.anchor, action.after.byte_len());
        }
        for action in self.actions[self.applied..].iter().rev() {
            doc.undo(doc.version(), action.view)?
                .ok_or(EarlyError::Conflict)?;
        }
        prepared.source.verify(&source)?;
        Ok(doc)
    }

    /// Explicit non-destructive recovery format: captured original bytes and
    /// current user text, length-prefixed. The caller chooses a new file.
    /// History is not serialized; no implicit save or rebase is performed.
    pub fn save_recovery(&self, path: &Path) -> io::Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut out = BufWriter::new(options.open(path)?);
        self.write_recovery(&mut out)?;
        out.flush()
    }

    pub fn write_recovery(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(out, "EDUTOR EARLY EDIT RECOVERY 1")?;
        writeln!(out, "{}", self.regions.len())?;
        for (&anchor, region) in &self.regions {
            writeln!(
                out,
                "{anchor} {} {}",
                region.original.len(),
                region.current.byte_len()
            )?;
            out.write_all(region.original.as_bytes())?;
            region.current.write_to(out).map_err(io::Error::other)?;
            out.write_all(b"\n")?;
        }
        Ok(())
    }
}
