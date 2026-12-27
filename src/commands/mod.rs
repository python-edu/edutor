//! Shared logical operations used by all future keymaps and command menus.
//! No terminal, modal profile, key codes, clipboard or rendering dependencies.
pub(crate) mod grapheme;
mod motion;
mod comment;
mod newline;
pub use newline::{IndentLanguage, LinePlacement};

use crate::{
    document::{
        Affinity, Document, DocumentError, DocumentVersion, Outcome, Selection, SelectionAfter,
        SelectionSet, Transaction, UndoGroup, ViewId,
    },
    text::{ByteOffset, Edit, TextError},
};
use grapheme::Graphemes;
use std::{
    collections::{BTreeMap, VecDeque},
    fmt,
};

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

/// A lexical text object, independent of the interaction profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextObject {
    Word(WordKind),
    Pair(char, char),
}

impl TextObject {
    pub fn from_key(key: char) -> Option<Self> {
        Some(match key {
            'w' => Self::Word(WordKind::Word),
            'W' => Self::Word(WordKind::Broad),
            '(' | ')' => Self::Pair('(', ')'),
            '[' | ']' => Self::Pair('[', ']'),
            '{' | '}' => Self::Pair('{', '}'),
            '<' | '>' => Self::Pair('<', '>'),
            '"' | '\'' | '`' => Self::Pair(key, key),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionBehavior {
    /// Move from the active endpoint without selecting.
    Move,
    /// Start a fresh selection at the old active endpoint.
    FromHead,
    /// Selection from the active displayed grapheme, with half-open storage.
    FromActive,
    /// Move from the active displayed grapheme without selecting.
    MoveFromActive,
    /// Retain the old anchor and move the active endpoint.
    Extend,
    /// Select additional graphemes forward; restart from a backward or linewise selection.
    ExtendForward,
    /// An inclusive character selection represented by half-open endpoints.
    Inclusive,
    /// Extend a character selection in the same direction; reverse from the active glyph.
    Horizontal,
    /// Select complete physical lines through a document boundary.
    LineBoundary,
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
    JumpBack,
    JumpForward,
    SelectObject { object: TextObject, around: bool },
    SelectLines {
        direction: Direction,
        count: u32,
    },
    SelectLineRange { first: u64, last: u64 },
    SelectAll,
    CancelSelection,
    CancelInclusiveSelection,
    BeforeSelection,
    AfterSelection,
    InsertText {
        text: String,
        group: Option<UndoGroup>,
    },
    ReplaceChars {
        character: char,
        count: u32,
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
    ToggleComment { prefix: &'static str },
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
        primary_caret: bool,
    },
    Redo {
        count: u32,
        primary_caret: bool,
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
            Self::JumpBack => "navigate.jump.back",
            Self::JumpForward => "navigate.jump.forward",
            Self::SelectObject { around: false, .. } => "navigate.selection.object_inside",
            Self::SelectObject { around: true, .. } => "navigate.selection.object_around",
            Self::SelectLines {
                direction: Direction::Forward,
                ..
            } => "navigate.selection.line_forward",
            Self::SelectLines {
                direction: Direction::Backward,
                ..
            } => "navigate.selection.line_backward",
            Self::SelectLineRange { .. } => "navigate.selection.line_forward",
            Self::SelectAll => "navigate.selection.all",
            Self::CancelSelection | Self::CancelInclusiveSelection => "navigate.selection.cancel",
            Self::BeforeSelection => "navigate.selection.before",
            Self::AfterSelection => "navigate.selection.after",
            Self::InsertText { .. } => "edit.text.insert",
            Self::ReplaceChars { .. } => "edit.text.replace_character",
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
            Self::ToggleComment { .. } => "edit.lines.comment",
            Self::DeleteMotion { .. } => "edit.text.delete_motion",
            Self::ChangeLines { .. } => "edit.lines.change",
            Self::DeleteLines { .. } => "edit.lines.delete",
            Self::Undo { .. } => "edit.history.undo",
            Self::Redo { .. } => "edit.history.redo",
        }
    }

    /// Motions that preserve an origin in the view's jump history.
    pub fn records_jump(&self) -> bool {
        matches!(self, Self::Move { motion: Motion::DocumentStart | Motion::DocumentEnd
            | Motion::GoToLine(_) | Motion::LineStartRelative(_), .. } | Self::SelectLineRange { .. })
    }

    pub(crate) fn primary_history_caret(&self) -> bool {
        matches!(self, Self::Undo { primary_caret: true, .. } | Self::Redo { primary_caret: true, .. })
    }

    fn validate_count(&self) -> Result<()> {
        match self {
            Self::Move { count: 0, .. }
            | Self::SelectLines { count: 0, .. }
            | Self::ReplaceChars { count: 0, .. }
            | Self::Delete { count: 0, .. }
            | Self::DeleteLines { count: 0 }
            | Self::DeleteMotion { count: 0, .. }
            | Self::ChangeLines { count: 0 }
            | Self::Undo { count: 0, .. }
            | Self::Redo { count: 0, .. } => Err(CommandError::ZeroCount),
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
    InvalidReplacement,
    InvalidSelectionMotion,
    InvalidLineRange,
    InvalidCommentPrefix,
}
pub type Result<T> = std::result::Result<T, CommandError>;

impl fmt::Display for CommandError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document(error) => write!(out, "{error}"),
            Self::ZeroCount => write!(out, "command count must be positive"),
            Self::GraphemeContext => write!(out, "unable to resolve Unicode grapheme context"),
            Self::InvalidNewline => write!(out, "newline must be LF or CRLF"),
            Self::InvalidReplacement => write!(out, "replacement must be a printable character"),
            Self::InvalidSelectionMotion => write!(out, "invalid selection motion"),
            Self::InvalidLineRange => write!(out, "line range must be within the document"),
            Self::InvalidCommentPrefix => write!(out, "unsupported line comment prefix"),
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

pub const JUMP_LIMIT: usize = 5;

#[derive(Clone, Copy, Debug)]
struct JumpPoint {
    id: u64,
    at: ByteOffset,
    // A mouse viewport can change while the caret stays at the same byte.
    mouse: bool,
}

/// Opaque identity lets a view associate its own scroll placement with a
/// logical jump without teaching the editing engine about screen geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumpEvent {
    Recorded(u64),
    Returned { id: u64, origin: u64 },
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
    jump_version: Option<DocumentVersion>,
    jumps: VecDeque<JumpPoint>,
    forward_jumps: VecDeque<JumpPoint>,
    next_jump_id: u64,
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
            jump_version: None,
            jumps: VecDeque::new(),
            forward_jumps: VecDeque::new(),
            next_jump_id: 0,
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
        self.preferred = vec![None; selections.as_slice().len()];
        self.selections = selections;
        self.last_till = None;
        self.inclusive_selection = false;
        self.linewise_selection = false;
    }

    /// EduSel Normal history must not reactivate multiple edit locations.
    /// Keep a single restored selection; collapse multiple selections as Escape does.
    pub(crate) fn set_history_selections(
        &mut self,
        text: &crate::text::TextBuffer,
        selections: SelectionSet,
        primary_caret: bool,
    ) {
        self.set_selections(selections);
        if primary_caret && self.selections.as_slice().len() > 1 {
            let head = self.display_head(text, true).unwrap_or(self.selections.primary().head);
            self.selections.retain_primary_as_caret(head);
            self.preferred.truncate(1);
        }
    }

    // Positions are only meaningful in a verified revision. Normal edits
    // remap them; external reloads and progressive coordinate changes reset
    // the history rather than guessing different-file coordinates.
    fn prepare_jumps(&mut self, version: DocumentVersion) {
        if self.jump_version != Some(version) {
            self.jumps.clear();
            self.forward_jumps.clear();
            self.jump_version = Some(version);
        }
    }

    fn jump_point(&mut self, at: ByteOffset, mouse: bool) -> JumpPoint {
        let id = self.next_jump_id;
        self.next_jump_id = self.next_jump_id.wrapping_add(1);
        JumpPoint { id, at, mouse }
    }

    /// The viewport cache retains only the positions still in either direction.
    pub(crate) fn has_jump(&self, id: u64) -> bool {
        self.jumps.iter().chain(&self.forward_jumps).any(|point| point.id == id)
    }

    fn remember_jump(
        &mut self,
        text: &crate::text::TextBuffer,
        origin: Option<ByteOffset>,
    ) -> Result<Option<JumpEvent>> {
        if let Some(origin) = origin
            && origin != self.display_head(text, true)?
        {
            // A new jump after going back starts a new branch of history.
            self.forward_jumps.clear();
            if self.jumps.back().is_some_and(|point| !point.mouse && point.at == origin) {
                return Ok(None);
            }
            return Ok(Some(self.push_jump(origin, false)));
        }
        Ok(None)
    }

    fn push_jump(&mut self, at: ByteOffset, mouse: bool) -> JumpEvent {
        self.forward_jumps.clear();
        if self.jumps.len() == JUMP_LIMIT {
            self.jumps.pop_front();
        }
        let point = self.jump_point(at, mouse);
        self.jumps.push_back(point);
        JumpEvent::Recorded(point.id)
    }

    /// The caller records one actual mouse navigation gesture, including
    /// scrolling without moving the caret.
    pub(crate) fn record_mouse_jump(&mut self, version: DocumentVersion, origin: ByteOffset) -> JumpEvent {
        self.prepare_jumps(version);
        self.push_jump(origin, true)
    }

    fn traverse_jump(
        &mut self, text: &crate::text::TextBuffer, forward: bool,
    ) -> Result<Option<JumpEvent>> {
        let current = self.display_head(text, true)?;
        loop {
            let point = if forward { self.forward_jumps.pop_back() } else { self.jumps.pop_back() };
            let Some(point) = point else { return Ok(None) };
            if point.at == current && !point.mouse { continue; }
            self.set_selections(SelectionSet::single(text, Selection::caret(point.at))?);
            let origin = self.jump_point(current, point.mouse);
            if forward {
                self.jumps.push_back(origin);
            } else {
                self.forward_jumps.push_back(origin);
            }
            return Ok(Some(JumpEvent::Returned { id: point.id, origin: origin.id }));
        }
    }

    fn remap_jumps(&mut self, change: &Outcome) {
        // Never fail an already committed edit due to navigation history.
        for history in [&mut self.jumps, &mut self.forward_jumps] {
            *history = history.iter()
                .map(|point| Ok(JumpPoint {
                    id: point.id,
                    at: change.changes.map(point.at, Affinity::After)?,
                    mouse: point.mouse,
                }))
                .collect::<crate::document::Result<VecDeque<_>>>()
                .unwrap_or_default();
        }
        self.jump_version = Some(change.version);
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
    /// Failed character searches or text-object lookups retain their original selection.
    pub unmatched: usize,
    /// Optional viewport association for a recorded or restored jump.
    pub jump: Option<JumpEvent>,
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
    cursors.prepare_jumps(expected);

    if !matches!(command, Command::Move { .. }) {
        cursors.last_till = None;
    }
    let origin = if command.records_jump() {
        Some(cursors.display_head(doc.text(), true)?)
    } else { None };
    let primary_history_caret = command.primary_history_caret();
    let mut jump = None;
    let outcome = match command {
        Command::JumpBack | Command::JumpForward => {
            jump = cursors.traverse_jump(doc.text(), matches!(command, Command::JumpForward))?;
            doc.break_group();
            None
        }
        Command::SelectObject { object, around } => {
            let text = doc.text();
            let mut g = Graphemes::new(text)?;
            let mut selections = Vec::new();
            let mut unmatched = 0;
            for &selection in cursors.selections.as_slice() {
                if let Some(next) = motion::text_object(text, &mut g, selection, object, around)? {
                    selections.push(next);
                } else {
                    selections.push(selection);
                    unmatched += 1;
                }
            }
            if unmatched < selections.len() {
                let normalized = SelectionSet::new(text, selections, cursors.selections.primary_index())?;
                cursors.set_selections(normalized);
                cursors.inclusive_selection = true;
            }
            doc.break_group();
            return Ok(CommandOutcome { unmatched, ..CommandOutcome::default() });
        }
        Command::InsertText { text, group } => {
            Some(doc.commit(Transaction::replace_selections(
                expected,
                view,
                cursors.selections.clone(),
                &text,
                group,
            ))?)
        }
        Command::ReplaceChars { character, count } => {
            Some(replace_characters(doc, view, cursors, character, count)?)
        }
        Command::ToggleComment { prefix } => {
            let edits = comment::plan(doc.text(), cursors.selections(), prefix)?;
            if edits.is_empty() { None } else {
                Some(doc.commit(Transaction {
                    expected, view,
                    selections: cursors.selections().clone(),
                    edits, after: SelectionAfter::Map, group: None,
                })?)
            }
        }
        Command::NewLine { placement, newline, language } => {
            let transaction = newline::plan(
                doc.text(), expected, view, &cursors.selections, placement, &newline, language,
            )?;
            Some(doc.commit(transaction)?)
        }
        Command::Undo { count, .. } | Command::Redo { count, .. } => {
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
            let mut g = Graphemes::new(doc.text())?;
            if behavior == SelectionBehavior::LineBoundary {
                let text = doc.text();
                let mut selections = Vec::new();
                for &selection in cursors.selections.as_slice() {
                    let range = if cursors.linewise_selection {
                        selection.range()
                    } else {
                        let head = motion::active_grapheme(text, &mut g, selection)?;
                        text.line_range(text.line_of(head)?)?
                    };
                    selections.push(match motion {
                        Motion::DocumentStart => Selection::new(range.end(), ByteOffset::new(0)),
                        Motion::DocumentEnd => Selection::new(
                            range.start(), ByteOffset::new(text.byte_len()),
                        ),
                        _ => return Err(CommandError::InvalidSelectionMotion),
                    });
                }
                let normalized = SelectionSet::new(
                    text, selections, cursors.selections.primary_index(),
                )?;
                cursors.set_selections(normalized);
                cursors.inclusive_selection = true;
                cursors.linewise_selection = true;
                jump = cursors.remember_jump(doc.text(), origin)?;
                doc.break_group();
                return Ok(CommandOutcome { jump, ..CommandOutcome::default() });
            }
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
                    if behavior == SelectionBehavior::Horizontal {
                        let Motion::LineCharacter { direction, .. } = motion else {
                            return Err(CommandError::InvalidSelectionMotion);
                        };
                        let text = doc.text();
                        let mut head = motion::active_grapheme(text, &mut g, selection)?;
                        let line = text.line_of(head)?;
                        let end = motion::line_content_end(text, line)?;
                        if head == end && text.line_start(line)? < end {
                            head = g.prev(end)?;
                        }
                        let continuing = !selection.is_caret()
                            && !cursors.linewise_selection
                            && selection.is_backward() == (direction == Direction::Backward);
                        let anchor = if continuing && selection.is_backward() {
                            g.prev(selection.anchor)?
                        } else if continuing {
                            selection.anchor
                        } else {
                            head
                        };
                        (anchor, head)
                    } else if behavior == SelectionBehavior::Inclusive && !selection.is_caret() {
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
                            SelectionBehavior::ExtendForward => {
                                let anchor = if selection.is_backward() || cursors.linewise_selection {
                                    selection.head
                                } else {
                                    selection.anchor
                                };
                                Selection::new(anchor, target)
                            }
                            SelectionBehavior::Horizontal if target == visual_head => selection,
                            SelectionBehavior::Inclusive | SelectionBehavior::Horizontal
                                if target >= visual_anchor => {
                                Selection::new(visual_anchor, g.next(target)?)
                            }
                            SelectionBehavior::Inclusive | SelectionBehavior::Horizontal => {
                                Selection::new(g.next(visual_anchor)?, target)
                            }
                            SelectionBehavior::LineBoundary => unreachable!("handled before cursor loop"),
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
            cursors.selections = normalized;
            cursors.preferred = preferred;
            cursors.last_till = if till && (unmatched == 0 || repeat_till) {
                Some(motion)
            } else {
                None
            };
            cursors.inclusive_selection = matches!(behavior, SelectionBehavior::FromActive | SelectionBehavior::Horizontal | SelectionBehavior::ExtendForward);
            cursors.linewise_selection = false;
            jump = cursors.remember_jump(doc.text(), origin)?;
            doc.break_group();
            return Ok(CommandOutcome {
                document_change: None,
                unmatched,
                jump,
            });
        }
        Command::SelectLineRange { first, last } => {
            let text = doc.text();
            let low = first.min(last);
            let high = first.max(last);
            if low == 0 || high > text.line_count() {
                return Err(CommandError::InvalidLineRange);
            }
            let start = text.line_start(crate::text::LineIndex::new(low - 1))?;
            let end = text.line_range(crate::text::LineIndex::new(high - 1))?.end();
            let selection = if first <= last { Selection::new(start, end) } else { Selection::new(end, start) };
            let selections = SelectionSet::single(text, selection)?;
            cursors.set_selections(selections);
            cursors.inclusive_selection = true;
            cursors.linewise_selection = true;
            jump = cursors.remember_jump(text, origin)?;
            doc.break_group();
            None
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
                // Normal-mode Escape returns to one primary cursor. Keep
                // all edit carets when leaving Insert (CancelSelection).
                // Otherwise x after a search/undo can select several rows
                // even though only the primary cursor is displayed.
                let source = if matches!(command, Command::CancelInclusiveSelection) {
                    let source = &cursors.selections.as_slice()[primary..=primary];
                    primary = 0;
                    source
                } else {
                    cursors.selections.as_slice()
                };
                for &selection in source {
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
                        Command::AfterSelection => Selection::caret(after_selection_position(doc.text(), selection)?),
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
        cursors.remap_jumps(change);
        cursors.set_history_selections(doc.text(), change.selections.clone(), primary_history_caret);
    }
    Ok(CommandOutcome {
        document_change: outcome,
        unmatched: 0,
        jump,
    })
}
/// A normal-mode bare caret represents the occupied grapheme. At a row
/// boundary or an empty line, append stays before the line separator.
fn after_selection_position(text: &crate::text::TextBuffer, selection: Selection) -> Result<ByteOffset> {
    let at = selection.range().end();
    if selection.is_caret() {
        let end = motion::line_content_end(text, text.line_of(at)?)?;
        if at < end {
            return Ok(Graphemes::new(text)?.next(at)?.min(end));
        }
    }
    Ok(at)
}

/// Replace occupied graphemes as one undoable edit. Counts on bare carets
/// are confined to the physical line; selections retain their line breaks.
fn replace_characters(
    doc: &mut Document, view: ViewId, cursors: &CursorState, character: char, count: u32,
) -> Result<Outcome> {
    use unicode_segmentation::UnicodeSegmentation;
    if character.is_control() {
        return Err(CommandError::InvalidReplacement);
    }
    let text = doc.text();
    let mut g = Graphemes::new(text)?;
    let mut ranges = Vec::new();
    for &selection in cursors.selections.as_slice() {
        let range = selection.range();
        let start = if g.is_boundary(range.start())? { range.start() } else { g.prev(range.start())? };
        let end = if selection.is_caret() {
            let limit = motion::line_content_end(text, text.line_of(range.start())?)?;
            let mut end = start;
            for _ in 0..count {
                if end >= limit {
                    // A count that does not fit leaves this caret unchanged.
                    end = start;
                    break;
                }
                end = g.next(end)?.min(limit);
            }
            end
        } else if g.is_boundary(range.end())? { range.end() } else { g.next(range.end())? };
        ranges.push(Selection::new(start, end));
    }
    let ranges = SelectionSet::new(text, ranges, cursors.selections.primary_index())?;
    let mut edits = Vec::new();
    let mut offsets = Vec::new();
    for selection in ranges.as_slice() {
        let range = selection.range();
        let source = text.read(range)?;
        let mut replacement = String::new();
        let mut last = 0;
        for grapheme in source.graphemes(true) {
            if matches!(grapheme, "\n" | "\r\n" | "\r") {
                replacement.push_str(grapheme);
            } else {
                last = replacement.len();
                replacement.push(character);
            }
        }
        edits.push(Edit::new(range, replacement));
        offsets.push(last);
    }
    Ok(doc.commit(Transaction {
        expected: doc.version(), view, selections: cursors.selections.clone(), edits,
        after: SelectionAfter::EditCarets { primary: ranges.primary_index(), offsets },
        group: None,
    })?)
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
    cursors.prepare_jumps(doc.version());
    let text = doc.text();
    let positions = cursors
        .selections
        .as_slice()
        .iter()
        .map(|&selection| {
            let at = if after { after_selection_position(text, selection)? } else { selection.range().start() };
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
    cursors.remap_jumps(&change);
    cursors.set_selections(change.selections);
    Ok(())
}

#[cfg(test)]
mod tests;
