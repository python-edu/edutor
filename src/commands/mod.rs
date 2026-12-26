//! Shared logical operations used by all future keymaps and command menus.
//! No terminal, modal profile, key codes, clipboard or rendering dependencies.
pub(crate) mod grapheme;
mod motion;
mod newline;
pub use newline::{IndentLanguage, LinePlacement};

use crate::{
    document::{
        Document, DocumentError, DocumentVersion, Outcome, Selection, SelectionAfter, SelectionSet,
        Transaction, UndoGroup, ViewId,
    },
    text::{ByteOffset, Edit, TextError},
};
use grapheme::Graphemes;
use std::{collections::BTreeMap, fmt};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordKind {
    Word,
    Broad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionBehavior {
    /// Move from the active endpoint without selecting.
    Move,
    /// Start a fresh selection at the old active endpoint.
    FromHead,
    /// Selection from the active displayed grapheme, with half-open storage.
    FromActive,
    /// Move from the active displayed grapheme; document boundary motions
    /// also extend an existing whole-line selection.
    MoveFromActive,
    /// Retain the old anchor and move the active endpoint.
    Extend,
    /// An inclusive character selection represented by half-open endpoints.
    Inclusive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Character(Direction),
    /// Character movement constrained to the current physical row.
    LineCharacter {
        direction: Direction,
        allow_end: bool,
    },
    Line(Direction),
    /// Vertical movement between occupied character positions.
    LineCaret(Direction),
    /// Relative physical line jump to column one.
    LineStartRelative(Direction),
    LineLast,
    LastLineStart,
    WordOnLine,
    LineStart,
    LineEnd,
    FirstNonWhitespace,
    DocumentStart,
    DocumentEnd,
    GoToLine(u64),
    Word {
        kind: WordKind,
        direction: Direction,
    },
    WordEnd(WordKind),
    Find {
        target: char,
        direction: Direction,
        through: bool,
    },
}

#[derive(Clone, Debug)]
pub enum Command {
    Move {
        motion: Motion,
        behavior: SelectionBehavior,
        count: u32,
    },
    SelectLines {
        direction: Direction,
        count: u32,
    },
    SelectAll,
    CancelSelection,
    CancelInclusiveSelection,
    BeforeSelection,
    AfterSelection,
    InsertText {
        text: String,
        group: Option<UndoGroup>,
    },
    NewLine {
        placement: LinePlacement,
        newline: String,
        language: IndentLanguage,
    },
    Delete {
        direction: Direction,
        count: u32,
        group: Option<UndoGroup>,
    },
    DeleteToLineEnd,
    DeleteMotion {
        motion: Motion,
        count: u32,
    },
    ChangeLines {
        count: u32,
    },
    DeleteLines {
        count: u32,
    },
    Undo {
        count: u32,
    },
    Redo {
        count: u32,
    },
}

impl Command {
    /// Canonical operation identifiers. Selection behavior, count and text
    /// parameters are not separate implementations or profile-specific IDs.
    pub fn id(&self) -> &'static str {
        match self {
            Self::Move { motion, .. } => match motion {
                Motion::Character(Direction::Forward)
                | Motion::LineCharacter {
                    direction: Direction::Forward,
                    ..
                } => "navigate.character.right",
                Motion::Character(Direction::Backward)
                | Motion::LineCharacter {
                    direction: Direction::Backward,
                    ..
                } => "navigate.character.left",
                Motion::Line(Direction::Forward)
                | Motion::LineCaret(Direction::Forward)
                | Motion::LineStartRelative(Direction::Forward) => "navigate.line.down",
                Motion::Line(Direction::Backward)
                | Motion::LineCaret(Direction::Backward)
                | Motion::LineStartRelative(Direction::Backward) => "navigate.line.up",
                Motion::LineLast => "navigate.line.last_character",
                Motion::LastLineStart => "navigate.document.last_line_start",
                Motion::WordOnLine => "navigate.word.next_on_line",
                Motion::LineStart => "navigate.line.start",
                Motion::LineEnd => "navigate.line.end",
                Motion::FirstNonWhitespace => "navigate.line.first_non_whitespace",
                Motion::DocumentStart => "navigate.document.start",
                Motion::DocumentEnd => "navigate.document.end",
                Motion::GoToLine(_) => "navigate.line.goto",
                Motion::Word {
                    direction: Direction::Forward,
                    kind: WordKind::Word,
                } => "navigate.word.next",
                Motion::Word {
                    direction: Direction::Backward,
                    kind: WordKind::Word,
                } => "navigate.word.previous",
                Motion::Word {
                    direction: Direction::Forward,
                    kind: WordKind::Broad,
                } => "navigate.broad_word.next",
                Motion::Word {
                    direction: Direction::Backward,
                    kind: WordKind::Broad,
                } => "navigate.broad_word.previous",
                Motion::WordEnd(WordKind::Word) => "navigate.word.end",
                Motion::WordEnd(WordKind::Broad) => "navigate.broad_word.end",
                Motion::Find {
                    direction: Direction::Forward,
                    through: true,
                    ..
                } => "navigate.find.forward",
                Motion::Find {
                    direction: Direction::Backward,
                    through: true,
                    ..
                } => "navigate.find.backward",
                Motion::Find {
                    direction: Direction::Forward,
                    through: false,
                    ..
                } => "navigate.find.until_forward",
                Motion::Find {
                    direction: Direction::Backward,
                    through: false,
                    ..
                } => "navigate.find.until_backward",
            },
            Self::SelectLines {
                direction: Direction::Forward,
                ..
            } => "navigate.selection.line_forward",
            Self::SelectLines {
                direction: Direction::Backward,
                ..
            } => "navigate.selection.line_backward",
            Self::SelectAll => "navigate.selection.all",
            Self::CancelSelection | Self::CancelInclusiveSelection => "navigate.selection.cancel",
            Self::BeforeSelection => "navigate.selection.before",
            Self::AfterSelection => "navigate.selection.after",
            Self::InsertText { .. } => "edit.text.insert",
            Self::NewLine { placement, .. } => placement.id(),
            Self::Delete {
                direction: Direction::Forward,
                ..
            } => "edit.text.delete_forward",
            Self::Delete {
                direction: Direction::Backward,
                ..
            } => "edit.text.delete_backward",
            Self::DeleteToLineEnd => "edit.text.delete_to_line_end",
            Self::DeleteMotion { .. } => "edit.text.delete_motion",
            Self::ChangeLines { .. } => "edit.lines.change",
            Self::DeleteLines { .. } => "edit.lines.delete",
            Self::Undo { .. } => "edit.history.undo",
            Self::Redo { .. } => "edit.history.redo",
        }
    }

    fn validate_count(&self) -> Result<()> {
        match self {
            Self::Move { count: 0, .. }
            | Self::SelectLines { count: 0, .. }
            | Self::Delete { count: 0, .. }
            | Self::DeleteLines { count: 0 }
            | Self::DeleteMotion { count: 0, .. }
            | Self::ChangeLines { count: 0 }
            | Self::Undo { count: 0 }
            | Self::Redo { count: 0 } => Err(CommandError::ZeroCount),
            _ => Ok(()),
        }
    }
}

#[derive(Debug)]
pub enum CommandError {
    Document(DocumentError),
    ZeroCount,
    GraphemeContext,
    InvalidNewline,
}
pub type Result<T> = std::result::Result<T, CommandError>;

impl fmt::Display for CommandError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document(error) => write!(out, "{error}"),
            Self::ZeroCount => write!(out, "command count must be positive"),
            Self::GraphemeContext => write!(out, "unable to resolve Unicode grapheme context"),
            Self::InvalidNewline => write!(out, "newline must be LF or CRLF"),
        }
    }
}
impl std::error::Error for CommandError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Document(error) => Some(error),
            _ => None,
        }
    }
}
impl From<DocumentError> for CommandError {
    fn from(value: DocumentError) -> Self {
        Self::Document(value)
    }
}
impl From<TextError> for CommandError {
    fn from(value: TextError) -> Self {
        DocumentError::Text(value).into()
    }
}

/// View-owned cursor state; preferred columns are logical grapheme columns,
/// not display columns. The later visual-layout layer will supply cell mapping.
#[derive(Clone, Debug, Default)]
pub struct CursorState {
    selections: SelectionSet,
    preferred: Vec<Option<u64>>,
    last_till: Option<Motion>,
    inclusive_selection: bool,
    linewise_selection: bool,
}

impl CursorState {
    pub fn new(selections: SelectionSet) -> Self {
        let preferred = vec![None; selections.as_slice().len()];
        Self {
            selections,
            preferred,
            last_till: None,
            inclusive_selection: false,
            linewise_selection: false,
        }
    }
    pub fn selections(&self) -> &SelectionSet {
        &self.selections
    }
    /// Character-position display shares exactly the same endpoint conversion
    /// as modal movement. The logical half-open selection is never changed.
    pub fn display_head(
        &self,
        text: &crate::text::TextBuffer,
        inclusive: bool,
    ) -> Result<ByteOffset> {
        let selection = self.selections.primary();
        if (inclusive || self.inclusive_selection)
            && !selection.is_caret()
            && !selection.is_backward()
        {
            return motion::active_grapheme(text, &mut Graphemes::new(text)?, selection);
        }
        Ok(selection.head)
    }
    pub fn set_selections(&mut self, selections: SelectionSet) {
        *self = Self::new(selections);
    }
    /// A document jump from a whole-line selection needs stable full-document
    /// coordinates, not only the currently loaded page.
    pub fn extends_lines_to_boundary(&self, motion: Motion, behavior: SelectionBehavior) -> bool {
        self.linewise_selection
            && behavior == SelectionBehavior::MoveFromActive
            && matches!(motion, Motion::DocumentStart | Motion::DocumentEnd)
    }

    /// Transfer selections to the same document after progressive loading.
    pub fn with_mapped_selections(&self, selections: SelectionSet) -> Self {
        let mut mapped = Self::new(selections);
        mapped.inclusive_selection = self.inclusive_selection;
        mapped.linewise_selection = self.linewise_selection;
        mapped
    }
}

#[derive(Debug, Default)]
pub struct CommandOutcome {
    /// None for navigation, selection or an unavailable Undo/Redo.
    pub document_change: Option<Outcome>,
    /// Failed character searches keep their original selection.
    pub unmatched: usize,
}

/// All commands use checked original document coordinates and the shared
/// transaction boundary. Navigation is permitted in read-only documents.
/// The UI owns view state and remaps other views through document_change.
pub fn execute(
    doc: &mut Document,
    expected: DocumentVersion,
    view: ViewId,
    cursors: &mut CursorState,
    command: Command,
) -> Result<CommandOutcome> {
    if expected.document != doc.version().document {
        return Err(DocumentError::WrongDocument.into());
    }
    if expected.revision != doc.version().revision {
        return Err(DocumentError::StaleRevision.into());
    }
    command.validate_count()?;
    cursors.selections.validate(doc.text())?;

    if !matches!(command, Command::Move { .. }) {
        cursors.last_till = None;
    }
    let outcome = match command {
        Command::InsertText { text, group } => {
            Some(doc.commit(Transaction::replace_selections(
                expected,
                view,
                cursors.selections.clone(),
                &text,
                group,
            ))?)
        }
        Command::NewLine { placement, newline, language } => {
            let transaction = newline::plan(
                doc.text(), expected, view, &cursors.selections, placement, &newline, language,
            )?;
            Some(doc.commit(transaction)?)
        }
        Command::Undo { count } | Command::Redo { count } => {
            let undo = matches!(command, Command::Undo { .. });
            let available = if undo {
                doc.undo_depth()
            } else {
                doc.redo_depth()
            };
            let steps = available.min(count as usize);
            doc.version()
                .revision
                .get()
                .checked_add(steps as u64)
                .ok_or(DocumentError::RevisionExhausted)?;
            // Each history step is one logical command. Combine its maps in
            // execution order so other views can remap once through all steps.
            let mut combined: Option<Outcome> = None;
            for _ in 0..steps {
                let next = if undo {
                    doc.undo(doc.version(), view)?
                } else {
                    doc.redo(doc.version(), view)?
                }
                .expect("available history entry");
                if let Some(previous) = &mut combined {
                    previous.version = next.version;
                    previous.selections = next.selections;
                    previous.changes.append(next.changes);
                } else {
                    combined = Some(next);
                }
            }
            combined
        }
        Command::Delete { .. }
        | Command::DeleteToLineEnd
        | Command::DeleteLines { .. }
        | Command::DeleteMotion { .. }
        | Command::ChangeLines { .. } => {
            let text = doc.text();
            let mut g = Graphemes::new(text)?;
            let mut ranges = Vec::new();
            for &selection in cursors.selections.as_slice() {
                let next = match command {
                    Command::Delete {
                        direction, count, ..
                    } => motion::delete_chars(&mut g, selection, direction, count)?,
                    Command::DeleteToLineEnd => {
                        let head = motion::active_grapheme(text, &mut g, selection)?;
                        let end = motion::line_content_end(text, text.line_of(head)?)?;
                        // D starts at the visible active character.
                        let start = if head < end && !g.is_boundary(head)? {
                            g.prev(head)?
                        } else {
                            head
                        };
                        Selection::new(start, start.max(end))
                    }
                    Command::DeleteLines { count } => motion::delete_lines(text, selection, count)?,
                    Command::DeleteMotion { motion, count } => {
                        let head = selection.head;
                        let end = motion::target(text, &mut g, head, motion, count, None)?
                            .map_or(head, |(at, _)| at);
                        Selection::new(head, end)
                    }
                    Command::ChangeLines { count } => {
                        let selected = motion::select_lines(
                            text,
                            selection,
                            Direction::Forward,
                            count,
                            false,
                        )?;
                        let range = selected.range();
                        let mut last = text.line_of(range.end())?.get();
                        if !range.is_empty()
                            && range.end() == text.line_start(crate::text::LineIndex::new(last))?
                        {
                            last -= 1;
                        }
                        Selection::new(
                            range.start(),
                            motion::line_content_end(text, crate::text::LineIndex::new(last))?,
                        )
                    }
                    _ => unreachable!(),
                };
                ranges.push(next);
            }
            let normalized = SelectionSet::new(text, ranges, cursors.selections.primary_index())?;
            let group = match command {
                Command::Delete { group, .. } => group,
                _ => None,
            };
            Some(
                doc.commit(Transaction {
                    expected,
                    view,
                    selections: cursors.selections.clone(),
                    edits: normalized
                        .as_slice()
                        .iter()
                        .map(|selection| Edit::new(selection.range(), ""))
                        .collect(),
                    after: SelectionAfter::EditEnds {
                        primary: normalized.primary_index(),
                    },
                    group,
                })?,
            )
        }
        Command::Move {
            motion,
            behavior,
            count,
        } => {
            if cursors.extends_lines_to_boundary(motion, behavior) {
                let selections = cursors.selections.as_slice().iter().map(|selection| {
                    let range = selection.range();
                    match motion {
                        Motion::DocumentStart => Selection::new(range.end(), ByteOffset::new(0)),
                        Motion::DocumentEnd => Selection::new(
                            range.start(), ByteOffset::new(doc.text().byte_len()),
                        ),
                        _ => unreachable!(),
                    }
                }).collect();
                let normalized = SelectionSet::new(
                    doc.text(), selections, cursors.selections.primary_index(),
                )?;
                cursors.set_selections(normalized);
                cursors.inclusive_selection = true;
                cursors.linewise_selection = true;
                doc.break_group();
                return Ok(CommandOutcome::default());
            }
            let mut g = Graphemes::new(doc.text())?;
            let mut selections = Vec::new();
            let mut columns = BTreeMap::new();
            let mut unmatched = 0;
            let till = matches!(motion, Motion::Find { through: false, .. })
                && behavior == SelectionBehavior::FromActive;
            let repeat_till = till && cursors.last_till == Some(motion);
            let primary = cursors.selections.primary_index();
            for (index, &selection) in cursors.selections.as_slice().iter().enumerate() {
                let preferred = cursors.preferred.get(index).copied().flatten();
                if behavior == SelectionBehavior::FromActive
                    && let Some(next) =
                        motion::word_selection(doc.text(), &mut g, selection, motion, count)?
                {
                    selections.push(next);
                    continue;
                }
                let (visual_anchor, visual_head) =
                    if behavior == SelectionBehavior::Inclusive && !selection.is_caret() {
                        if selection.is_backward() {
                            (g.prev(selection.anchor)?, selection.head)
                        } else {
                            (selection.anchor, g.prev(selection.head)?)
                        }
                    } else if matches!(
                        behavior,
                        SelectionBehavior::MoveFromActive | SelectionBehavior::FromActive
                    ) {
                        let head = if behavior == SelectionBehavior::FromActive
                            && matches!(motion, Motion::Character(Direction::Forward))
                            && !selection.is_caret()
                            && !selection.is_backward()
                        {
                            selection.head
                        } else {
                            motion::active_grapheme(doc.text(), &mut g, selection)?
                        };
                        (selection.anchor, head)
                    } else {
                        (selection.anchor, selection.head)
                    };
                // On an insertion boundary at the physical line end, gl
                // still selects the last actual character, not the newline.
                let visual_head =
                    if behavior == SelectionBehavior::FromActive && motion == Motion::LineEnd {
                        let line = doc.text().line_of(visual_head)?;
                        let end = motion::line_content_end(doc.text(), line)?;
                        if visual_head == end && doc.text().line_start(line)? < end {
                            g.prev(end)?
                        } else {
                            visual_head
                        }
                    } else {
                        visual_head
                    };
                // A till selection stops just before/after the found grapheme.
                // Repeating the same till must search past that grapheme,
                // starting the new selection there instead of reselecting it.
                let visual_head = if repeat_till && !selection.is_caret() {
                    match motion {
                        Motion::Find {
                            direction: Direction::Forward,
                            ..
                        } if !selection.is_backward() => selection.head,
                        Motion::Find {
                            direction: Direction::Backward,
                            ..
                        } if selection.is_backward() => g.prev(selection.head)?,
                        _ => visual_head,
                    }
                } else {
                    visual_head
                };
                let (next, column) = match motion::target(
                    doc.text(),
                    &mut g,
                    visual_head,
                    motion,
                    count,
                    preferred,
                )? {
                    Some((target, column)) => {
                        let next = match behavior {
                            SelectionBehavior::Move | SelectionBehavior::MoveFromActive => {
                                Selection::caret(target)
                            }
                            SelectionBehavior::FromActive => {
                                // Backward ranges include the origin glyph too,
                                // but never introduce a line ending at the origin.
                                let origin = if (target < visual_head
                                    || target == visual_head
                                        && matches!(
                                            motion,
                                            Motion::Find {
                                                direction: Direction::Backward,
                                                ..
                                            }
                                        ))
                                    && visual_head
                                        < motion::line_content_end(
                                            doc.text(),
                                            doc.text().line_of(visual_head)?,
                                        )? {
                                    g.next(visual_head)?
                                } else {
                                    visual_head
                                };
                                Selection::new(origin, target)
                            }
                            SelectionBehavior::FromHead => Selection::new(selection.head, target),
                            SelectionBehavior::Extend => Selection::new(selection.anchor, target),
                            SelectionBehavior::Inclusive if target >= visual_anchor => {
                                Selection::new(visual_anchor, g.next(target)?)
                            }
                            SelectionBehavior::Inclusive => {
                                Selection::new(g.next(visual_anchor)?, target)
                            }
                        };
                        (next, column)
                    }
                    None => {
                        unmatched += 1;
                        (selection, None)
                    }
                };
                if index == primary {
                    columns.insert((next.anchor, next.head), column);
                } else {
                    columns.entry((next.anchor, next.head)).or_insert(column);
                }
                selections.push(next);
            }
            let normalized = SelectionSet::new(doc.text(), selections, primary)?;
            let preferred = normalized
                .as_slice()
                .iter()
                .map(|s| columns.get(&(s.anchor, s.head)).copied().flatten())
                .collect();
            *cursors = CursorState {
                selections: normalized,
                preferred,
                last_till: if till && (unmatched == 0 || repeat_till) {
                    Some(motion)
                } else {
                    None
                },
                inclusive_selection: behavior == SelectionBehavior::FromActive,
                linewise_selection: false,
            };
            doc.break_group();
            return Ok(CommandOutcome {
                document_change: None,
                unmatched,
            });
        }
        Command::SelectAll
        | Command::SelectLines { .. }
        | Command::CancelSelection
        | Command::CancelInclusiveSelection
        | Command::BeforeSelection
        | Command::AfterSelection => {
            let mut selections = Vec::new();
            let mut primary = cursors.selections.primary_index();
            if matches!(command, Command::SelectAll) {
                selections.push(Selection::new(
                    ByteOffset::new(0),
                    ByteOffset::new(doc.text().byte_len()),
                ));
                primary = 0;
            } else {
                for &selection in cursors.selections.as_slice() {
                    selections.push(match command {
                        Command::SelectLines { direction, count } => {
                            motion::select_lines(doc.text(), selection, direction, count, true)?
                        }
                        Command::CancelSelection if !cursors.inclusive_selection => {
                            Selection::caret(selection.head)
                        }
                        Command::CancelSelection | Command::CancelInclusiveSelection => {
                            let head = motion::active_grapheme(
                                doc.text(),
                                &mut Graphemes::new(doc.text())?,
                                selection,
                            )?;
                            Selection::caret(head)
                        }
                        Command::BeforeSelection => Selection::caret(selection.range().start()),
                        Command::AfterSelection => Selection::caret(selection.range().end()),
                        _ => unreachable!(),
                    });
                }
            }
            let selections = SelectionSet::new(doc.text(), selections, primary)?;
            cursors.set_selections(selections);
            // Whole-line selection has the same active grapheme and Escape
            // semantics in Classic as in the selection-first profile.
            cursors.inclusive_selection = matches!(command, Command::SelectLines { .. });
            cursors.linewise_selection = cursors.inclusive_selection;
            doc.break_group();
            None
        }
    };
    if let Some(change) = &outcome {
        cursors.set_selections(change.selections.clone());
    }
    Ok(CommandOutcome {
        document_change: outcome,
        unmatched: 0,
    })
}
/// Insert at the start/end of each original selection. A bare caret in
/// characterwise After mode advances over its occupied grapheme, not a
/// newline. The single transaction retains the original ranges for Undo.
pub fn insert_at_selection_edges(
    doc: &mut Document,
    view: ViewId,
    cursors: &mut CursorState,
    value: &str,
    after: bool,
) -> Result<()> {
    let text = doc.text();
    let mut graphemes = Graphemes::new(text)?;
    let positions = cursors
        .selections
        .as_slice()
        .iter()
        .map(|selection| {
            let range = selection.range();
            let mut at = if after { range.end() } else { range.start() };
            if after && range.is_empty() {
                let end = motion::line_content_end(text, text.line_of(at)?)?;
                if at < end {
                    at = graphemes.next(at)?.min(end);
                }
            }
            Ok(Selection::caret(at))
        })
        .collect::<Result<Vec<_>>>()?;
    let positions = SelectionSet::new(text, positions, cursors.selections.primary_index())?;
    let change = doc.commit(Transaction {
        expected: doc.version(),
        view,
        selections: cursors.selections.clone(),
        edits: positions
            .as_slice()
            .iter()
            .map(|selection| Edit::new(selection.range(), value))
            .collect(),
        after: SelectionAfter::EditEnds {
            primary: positions.primary_index(),
        },
        group: None,
    })?;
    cursors.set_selections(change.selections);
    Ok(())
}

#[cfg(test)]
mod tests;
