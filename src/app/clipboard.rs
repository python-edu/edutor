//! Shared explicit clipboard operations. The OS service is provided by a host.
use super::{Buffer, State, history::{History, Source}, layout};
use crate::{
    commands::{self, Command, Direction},
    document::{ChangeSequence, DocumentId, SelectionSet, ViewId},
    text::{ByteOffset, ByteRange, TextBuffer},
};
use std::{hash::{DefaultHasher, Hash, Hasher}, sync::Arc, time::{Duration, Instant}};

/// Maximum materialized text per explicit operation, including replication
/// across selections. Do not truncate a clipboard payload or a cut.
pub(super) const LIMIT: usize = 64 * 1024 * 1024;

pub trait SystemClipboard {
    fn get_text(&mut self) -> Result<String, String>;
    fn set_text(&mut self, text: &str) -> Result<(), String>;
}

/// Only adjacent one-grapheme deletions from one caret may be combined.
/// The coordinate space distinguishes stable documents and early regions.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct DeleteContext {
    document: DocumentId,
    region: Option<u64>,
    direction: Direction,
}
impl DeleteContext {
    pub fn from_command(command: &Command, selections: &SelectionSet, document: DocumentId, region: Option<u64>) -> Option<Self> {
        match command {
            Command::Delete { direction, count: 1, .. }
                if selections.as_slice().len() == 1 && selections.primary().is_caret() =>
                Some(Self { document, region, direction: *direction }),
            _ => None,
        }
    }
}

struct DeleteRun {
    context: DeleteContext,
    next: ByteOffset,
    at: Instant,
}
const DELETE_RUN_PAUSE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct Clipboard {
    pub internal: Option<Arc<str>>,
    pub history: History,
    pub system: Option<Box<dyn SystemClipboard>>,
    delete_run: Option<DeleteRun>,
    // Remember the observed value even when its history entry is removed;
    // do not retain another large payload or resurrect cleared entries.
    last_system: Option<(usize, u64)>,
}

impl Clipboard {
    pub fn break_delete_run(&mut self) {
        self.delete_run = None;
    }

    fn current_system(&mut self) -> Result<String, String> {
        let text = self
            .system
            .as_mut()
            .ok_or("System clipboard unavailable")?
            .get_text()?;
        if text.len() > LIMIT {
            return Err("System clipboard text exceeds 64 MiB".into());
        }
        Ok(text)
    }

    fn fingerprint(text: &str) -> (usize, u64) {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        (text.len(), hasher.finish())
    }

    pub fn read_system(&mut self) -> Result<String, String> {
        let text = self.current_system()?;
        self.observe_system(&text);
        Ok(text)
    }

    /// An intentional history opening imports the latest OS value without
    /// pasting or modifying either clipboard. Native failures must not
    /// prevent access to the editor's existing history (e.g. SSH).
    pub fn refresh_history(&mut self) {
        if let Ok(text) = self.current_system() {
            if self.last_system != Some(Self::fingerprint(&text)) {
                self.observe_system(&text);
            }
        }
    }

    pub fn observe_system(&mut self, text: &str) {
        self.break_delete_run();
        if text.len() <= LIMIT {
            self.last_system = Some(Self::fingerprint(text));
            self.history.record(Arc::from(text), Source::System);
        } else {
            self.history.notice = "System clipboard exceeds history limit".into();
        }
    }

    pub fn copy(&mut self, value: String, cut: bool) -> String {
        self.break_delete_run();
        let value: Arc<str> = value.into();
        self.internal = Some(value.clone());
        self.history.record(value, if cut { Source::Cut } else { Source::Copy });
        let text = self.internal.as_deref().unwrap();
        let verb = if cut { "Cut" } else { "Copied" };
        let mut message = match self.system.as_mut() {
            Some(system) => match system.set_text(text) {
                Ok(()) => {
                    self.last_system = Some(Self::fingerprint(text));
                    format!("{verb} to both clipboards")
                },
                Err(error) => format!("{verb} internally; system clipboard: {error}"),
            },
            None => format!("{verb} internally; system clipboard unavailable"),
        };
        if !self.history.notice.is_empty() {
            message.push_str("; ");
            message.push_str(&self.history.notice);
        }
        message
    }

    // Only successful forward edits call this, never Undo, Redo or clipboard
    // paste/cut. Read precisely the effective original ranges, not inferred
    // cursor movement. Failure to capture never rolls back an accepted edit.
    pub fn deleted(&mut self, before: &TextBuffer, changes: &ChangeSequence, context: Option<DeleteContext>) -> Option<String> {
        let previous = self.delete_run.take();
        let map = changes.maps().first()?;
        match read_ranges(before, map.changes().iter().map(|change| change.old)) {
            Ok(Some(value)) => {
                let value: Arc<str> = value.into();
                // p/P still read the last actual command, not the coalesced
                // history entry. Only the history presentation is grouped.
                self.internal = Some(value.clone());
                let now = Instant::now();
                let next_run = context.and_then(|context| {
                    let [change] = map.changes() else { return None };
                    if change.old.is_empty() || !change.new.is_empty() { return None; }
                    Some((DeleteRun { context, next: change.new.start(), at: now }, change.old))
                });
                let joined = next_run.as_ref().is_some_and(|(next, old)| {
                    previous.as_ref().is_some_and(|last| {
                        let adjacent = if next.context.direction == Direction::Backward {
                            old.end()
                        } else {
                            old.start()
                        };
                        last.context == next.context
                            && now.saturating_duration_since(last.at) <= DELETE_RUN_PAUSE
                            && last.next == adjacent
                    }) && self.history.extend_delete(&value, next.context.direction == Direction::Backward)
                });
                let recorded = joined || self.history.record(value, Source::Delete);
                if recorded { self.delete_run = next_run.map(|(run, _)| run); }
                (!self.history.notice.is_empty()).then(|| self.history.notice.clone())
            }
            Ok(None) => None,
            Err(error) => {
                self.internal = None;
                let message = format!("Edit applied; deleted text not captured: {error}");
                self.history.notice = message.clone();
                Some(message)
            }
        }
    }
}

// One materialization rule for selections and accepted deletion ranges.
fn read_ranges(text: &TextBuffer, ranges: impl Iterator<Item = ByteRange>) -> layout::Result<Option<String>> {
    let mut result = String::new();
    for range in ranges.filter(|range| !range.is_empty()) {
        let separator = usize::from(!result.is_empty());
        if range.len() > LIMIT.saturating_sub(result.len()).saturating_sub(separator) as u64
            || result.len() + separator > LIMIT {
            return Err("Selection exceeds 64 MiB clipboard limit".into());
        }
        if separator != 0 { result.push('\n'); }
        result.push_str(&text.read(range)?);
    }
    Ok((!result.is_empty()).then_some(result))
}

pub(super) fn records_deletion(command: &commands::Command) -> bool {
    use commands::Command::*;
    matches!(command, InsertText { .. } | NewLine { placement: commands::LinePlacement::AtSelection, .. } | Delete { .. } | DeleteToLineEnd |
        DeleteMotion { .. } | DeleteLines { .. } | ChangeLines { .. })
}

impl Buffer {
    fn clipboard_ready(&self) -> layout::Result<&super::opening::Ready> {
        if let State::Ready(ready) = self.state()
            && self.deferred.is_empty()
        {
            Ok(ready)
        } else if self.opening_failed() {
            Err("Read-only: cannot modify this file".into())
        } else {
            Err("Wait for opening before using the clipboard".into())
        }
    }

    pub(super) fn selected_text(&self) -> layout::Result<Option<String>> {
        let ready = match self.state() {
            State::Opening(opening) => opening.read_only_page().ok_or("Wait for a readable preview")?,
            _ => self.clipboard_ready()?,
        };
        read_ranges(ready.document.text(), ready.view.cursors.selections().as_slice().iter().map(|s| s.range()))
    }

    pub(super) fn clipboard_replace(&mut self, value: String) -> layout::Result<()> {
        self.check_paste_size(&value)?;
        self.command(commands::Command::InsertText {
            text: value,
            group: None,
        }, None)
    }

    fn check_paste_size(&self, value: &str) -> layout::Result<()> {
        let ready = self.clipboard_ready()?;
        if value
            .len()
            .saturating_mul(ready.view.cursors.selections().as_slice().len())
            > LIMIT
        {
            return Err("Paste exceeds 64 MiB transaction limit".into());
        }
        Ok(())
    }

    pub(super) fn clipboard_relative(&mut self, value: &str, after: bool) -> layout::Result<()> {
        self.check_paste_size(value)?;
        let size = self.size;
        let State::Ready(ready) = self.state.as_mut().unwrap() else {
            unreachable!()
        };
        let view = ViewId(ready.document.version().document.0);
        commands::insert_at_selection_edges(
            &mut ready.document,
            view,
            &mut ready.view.cursors,
            value,
            after,
        )?;
        self.message = ready
            .view
            .reveal(ready.document.text(), size)
            .err()
            .map(|error| format!("Paste applied; cursor reveal failed: {error}"))
            .unwrap_or_default();
        Ok(())
    }
}
