//! Coordinate verified provisional frames, early edit regions and stable
//! document handoff. No terminal event handling or rendering.
use super::layout::{self, Row, Size, View};
use crate::{
    commands::{Command, Direction, Motion, SelectionBehavior},
    document::{Document, DocumentId, HistoryLimits, Selection, SelectionSet, ViewId},
    files::{EarlyEdits, EarlyError, Frame, Motion as FileMotion, Opening, Prepared},
    text::{ByteOffset, LineIndex, SourceStamp, TextBuffer, TextError},
};
use std::{io, path::PathBuf, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;
use crate::interaction::settings::{Numbers, ScrollOff};

/// Snapshots can be several gigabytes: prefer persistent user-local storage
/// to the system temporary directory (which may be a small RAM filesystem).
pub(super) fn cache_directory() -> io::Result<PathBuf> {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Edutor").join("cache"));
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|p| p.join("Library").join("Caches").join("Edutor"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|p| p.join(".cache"))
        })
        .map(|p| p.join("edutor"));
    #[cfg(not(any(unix, windows)))]
    let base: Option<PathBuf> = None;
    let path = std::env::var_os("EDUTOR_CACHE_DIR")
        .map(PathBuf::from)
        .or(base)
        .unwrap_or_else(std::env::temp_dir);
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&path)?;
    Ok(path)
}

pub(crate) struct Ready {
    pub document: Document,
    pub view: View,
    pub source: Option<Arc<SourceStamp>>,
}

impl Ready {
    pub fn empty(id: DocumentId) -> Self {
        Self {
            document: Document::new(id, TextBuffer::default(), HistoryLimits::default()),
            view: View::default(),
            source: None,
        }
    }
}

struct Region {
    anchor: u64,
    view: View,
}

pub(crate) struct OpeningView {
    id: DocumentId,
    task: Opening,
    journal: EarlyEdits,
    frame: Option<Frame>,
    latest: u64,
    waiting: bool,
    active: Option<Region>,
    prepared: Option<Prepared>,
    pub failure: Option<String>,
    encoding_preview: bool,
    read_only_page: Option<Ready>,
    viewport_error: Option<String>,
    last_percent: u64,
    inclusive_cursor: bool,
    numbers: Numbers,
    scrolloff: ScrollOff,
}

impl OpeningView {
    pub fn start(source: PathBuf, id: DocumentId) -> layout::Result<Self> {
        let task = Opening::start(source, cache_directory()?)?;
        let journal = EarlyEdits::new(&task);
        Ok(Self {
            id,
            task,
            journal,
            frame: None,
            latest: 0,
            waiting: true,
            active: None,
            prepared: None,
            failure: None,
            encoding_preview: false,
            read_only_page: None,
            viewport_error: None,
            last_percent: u64::MAX,
            inclusive_cursor: false,
            numbers: Numbers::default(),
            scrolloff: ScrollOff::default(),
        })
    }

    pub fn set_cursor_policy(&mut self, inclusive: bool) {
        self.inclusive_cursor = inclusive;
        if let Some(page) = &mut self.read_only_page {
            page.view.inclusive_cursor = inclusive;
        }
        if let Some(region) = &mut self.active {
            region.view.inclusive_cursor = inclusive;
        }
    }

    pub fn set_numbers(&mut self, numbers: Numbers, size: Size) -> layout::Result<()> {
        self.numbers = numbers;
        if let Some(page) = &mut self.read_only_page {
            page.view.numbers = numbers;
            page.view.reveal(page.document.text(), size)?;
        }
        if let Some(region) = &mut self.active {
            region.view.numbers = numbers;
            region.view.reveal(self.journal.text(region.anchor)?, size)?;
        }
        Ok(())
    }

    pub fn set_scrolloff(&mut self, scrolloff: ScrollOff, size: Size) -> layout::Result<()> {
        self.scrolloff = scrolloff;
        if let Some(page) = &mut self.read_only_page {
            page.view.scrolloff = scrolloff;
            page.view.reveal(page.document.text(), size)?;
        }
        if let Some(region) = &mut self.active {
            region.view.scrolloff = scrolloff;
            region.view.reveal(self.journal.text(region.anchor)?, size)?;
        }
        Ok(())
    }

    pub fn dirty(&self) -> bool {
        self.journal.undo_depth() != 0
    }
    pub fn has_early_history(&self) -> bool {
        self.journal.undo_depth() != 0 || self.journal.redo_depth() != 0
    }

    pub fn progress(&self) -> u64 {
        let p = self.task.progress();
        if p.total_bytes == 0 {
            0
        } else {
            ((u128::from(p.copied_bytes) * 100) / u128::from(p.total_bytes)) as u64
        }
    }

    pub fn newline(&self) -> Option<&'static str> {
        let frame = self.frame.as_ref()?;
        if frame.anchor() != 0 {
            return None;
        }
        frame.rows().first().filter(|r| r.is_complete()).map(|r| {
            if r.bytes().ends_with(b"\r\n") {
                "\r\n"
            } else {
                "\n"
            }
        })
    }

    pub(super) fn read_only_page(&self) -> Option<&Ready> { self.read_only_page.as_ref() }

    pub(super) fn waiting_for_frame(&self) -> bool { self.waiting && self.viewport_error.is_none() && (self.failure.is_none() || self.encoding_preview) }

    fn preview_position(&self) -> Option<String> {
        let page = self.read_only_page.as_ref()?;
        let frame = self.frame.as_ref()?;
        let text = page.document.text();
        let head = page.view.head(text).ok()?;
        let position = text.byte_position(head).ok()?;
        let start = ByteOffset::new(head.get() - position.byte_column);
        let prefix = text.read(crate::text::ByteRange::new(start, head).ok()?).ok()?;
        let col = prefix.graphemes(true).count() + 1;
        let line = frame.known_line().map_or_else(|| "?".into(), |base| (base + position.line.get() + 1).to_string());
        let total = frame.total_lines().map_or_else(|| "?".into(), |n| n.to_string());
        Some(format!("Ln {line}/{total} Col {col}"))
    }

    pub fn status(&self) -> String {
        if self.encoding_preview {
            let position = self.frame.as_ref().map_or(0, |f| f.anchor());
            let state = if self.waiting { "Loading page" } else if self.viewport_error.is_some() {
                "Page unavailable"
            } else { "Read-only preview" };
            if let Some(position) = self.preview_position() {
                return format!("{state}: invalid UTF-8 | {position}");
            }
            return format!("{state}: invalid UTF-8 | byte {position}");
        }
        if let Some(error) = &self.failure {
            return format!("Opening failed: {error}");
        }
        if let Some(error) = &self.viewport_error {
            return format!("Viewport unavailable: {error}");
        }
        let status = if self.waiting {
            "Loading viewport"
        } else if self.active.is_some() {
            "Early edit"
        } else {
            "Opening preview"
        };
        format!("{status} {}%", self.progress())
    }

    /// The caller must not relabel an old frame as the newly requested one.
    pub fn rows(&self, size: Size) -> layout::Result<(Vec<Row>, usize)> {
        if self.encoding_preview {
            if let Some(page) = &self.read_only_page {
                let text = page.document.text();
                let base = self.frame.as_ref().and_then(Frame::known_line);
                return Ok((page.view.rows(text, size, base)?,
                    page.view.gutter(size, base.unwrap_or(0).saturating_add(text.line_count()))));
            }
            return Ok((Vec::new(), 0));
        }
        if (self.waiting || self.viewport_error.is_some()) && self.failure.is_none() {
            return Ok((Vec::new(), if self.numbers == Numbers::Off { 0 } else { size.gutter(1) }));
        }
        if let Some(region) = &self.active {
            let text = self.journal.text(region.anchor)?;
            // Before edits, captured coordinates still exactly match source.
            let base = if self.has_early_history() { None } else {
                self.frame.as_ref().and_then(|frame| {
                    let i = frame.rows().iter().position(|row| row.start() == region.anchor)?;
                    Some(frame.known_line()? + i as u64)
                })
            };
            return Ok((
                region.view.rows(text, size, base)?,
                region.view.gutter(size, base.unwrap_or(0).saturating_add(text.line_count())),
            ));
        }
        let Some(frame) = &self.frame else {
            return Ok((Vec::new(), 0));
        };
        // Provisional row numbers are exact only while there are no edits and
        // the worker knows the original line number.
        let known = (!self.has_early_history())
            .then_some(frame.known_line())
            .flatten();
        let gutter = if self.numbers == Numbers::Off { 0 } else { size.gutter(known.unwrap_or(0) + frame.rows().len() as u64) };
        let width = size.width.saturating_sub(gutter);
        let mut rows = Vec::new();
        for (i, row) in frame.rows().iter().take(size.rows()).enumerate() {
            // No stable cursor in the raw preview; use known absolute source rows.
            let number = if self.numbers == Numbers::Off { None } else { known.map(|n| n + i as u64 + 1) };
            if self.has_early_history() && self.journal.captured_position(row.start())?.is_some() {
                // Don't present original bytes as current text after a region
                // has been edited. Clicking this row opens its frozen version.
                let mut marker = layout::raw_row(b"[captured region]", number, width, true);
                marker.editable = false;
                rows.push(marker);
            } else {
                rows.push(layout::raw_row(
                    row.bytes(),
                    number,
                    width,
                    row.is_complete(),
                ));
            }
        }
        Ok((rows, gutter))
    }

    /// The page is a display-only, bounded UTF-8 approximation of source
    /// bytes. Its offsets must never reach the early journal or save engine.
    fn build_read_only_page(&mut self) {
        self.read_only_page = self.frame.as_ref().filter(|_| !self.waiting && self.viewport_error.is_none()).map(|frame| {
            let mut display = String::new();
            for (i, row) in frame.rows().iter().enumerate() {
                if i != 0 { display.push('\n'); }
                let bytes = row.bytes();
                let body = bytes.strip_suffix(b"\n").map_or(bytes, |b| b.strip_suffix(b"\r").unwrap_or(b));
                display.push_str(&String::from_utf8_lossy(body));
                if !row.is_complete() { display.push_str(" …"); }
            }
            let mut document = Document::new(self.id, TextBuffer::from(display.as_str()), HistoryLimits::default());
            document.set_read_only(true);
            Ready {
                document,
                view: View { inclusive_cursor: self.inclusive_cursor, numbers: self.numbers, scrolloff: self.scrolloff, ..View::default() },
                source: None,
            }
        });
    }

    fn preview_command(&mut self, command: &Command, size: Size) -> layout::Result<(bool, Option<String>)> {
        if !super::navigation_only(command) {
            return Err("Read-only preview: source is not UTF-8".into());
        }
        if matches!(command, Command::SelectObject { .. }) {
            return Err("Text objects require a verified document".into());
        }
        if matches!(command, Command::JumpBack | Command::JumpForward | Command::SelectLineRange { .. } | Command::SelectAll | Command::Move { motion: Motion::GoToLine(_), .. }) {
            return Err("Whole-file selection and exact line jumps require a verified document".into());
        }
        if let Command::Move { motion, behavior, count } = command
            && matches!(behavior, SelectionBehavior::Move | SelectionBehavior::MoveFromActive)
        {
            let request = match motion {
                Motion::DocumentStart => Some(FileMotion::Jump(0)),
                Motion::DocumentEnd | Motion::LastLineStart => Some(FileMotion::Jump(u64::MAX)),
                Motion::Line(direction) | Motion::LineCaret(direction) | Motion::LineStartRelative(direction) => {
                    let delta = i64::from(*count) * if *direction == Direction::Forward { 1 } else { -1 };
                    if let Some(page) = &self.read_only_page {
                        let text = page.document.text();
                        let line = text.line_of(page.view.head(text)?)?.get() as i64;
                        let target = line.saturating_add(delta);
                        (target < 0 || target >= text.line_count() as i64).then_some(FileMotion::Scroll(target))
                    } else { Some(FileMotion::Scroll(delta)) }
                }
                _ => None,
            };
            if let Some(request) = request {
                self.request(request)?;
                return Ok((true, None));
            }
        }
        if matches!(command, Command::Move { motion: Motion::DocumentStart | Motion::DocumentEnd | Motion::LastLineStart, .. }) {
            return Err("Selection across pages is unavailable in read-only preview".into());
        }
        let page = self.read_only_page.as_mut().ok_or("Loading preview page; retry")?;
        let version = page.document.version();
        crate::commands::execute(&mut page.document, version, ViewId(self.id.0), &mut page.view.cursors, command.clone())?;
        page.view.reveal(page.document.text(), size)?;
        Ok((true, None))
    }

    fn select_region(&mut self, anchor: u64, position: u64, size: Size) -> layout::Result<()> {
        let text = self.journal.text(anchor)?;
        let mut view = View {
            inclusive_cursor: self.inclusive_cursor,
            numbers: self.numbers,
            scrolloff: self.scrolloff,
            ..View::default()
        };
        view.set_caret(text, position, false)?;
        view.top = text.line_of(ByteOffset::new(position))?.get();
        view.reveal(text, size)?;
        self.active = Some(Region { anchor, view });
        Ok(())
    }

    /// Capture contiguous complete rows around the hit; existing edits are
    /// revisited by original offset, not overwritten with live source bytes.
    fn activate(&mut self, row_idx: usize, byte: u64, size: Size) -> layout::Result<()> {
        let frame = self.frame.as_ref().ok_or("waiting for first viewport")?;
        let row = frame.rows().get(row_idx).ok_or("row not available")?;
        if let Some((anchor, position)) = self.journal.captured_position(row.start())? {
            return self.select_region(anchor, position.get(), size);
        }
        if !row.is_complete() || std::str::from_utf8(row.bytes()).is_err() {
            return Err("row is clipped or invalid; wait for stable document".into());
        }
        let mut first = row_idx;
        while first > 0 {
            let previous = &frame.rows()[first - 1];
            if !previous.is_complete()
                || self.journal.captured_position(previous.start())?.is_some()
                || std::str::from_utf8(previous.bytes()).is_err()
            {
                break;
            }
            first -= 1;
        }
        let mut end = row_idx + 1;
        while let Some(next) = frame.rows().get(end) {
            if !next.is_complete()
                || self.journal.captured_position(next.start())?.is_some()
                || std::str::from_utf8(next.bytes()).is_err()
            {
                break;
            }
            end += 1;
        }
        let position = row.start() - frame.rows()[first].start() + byte;
        let anchor = self.journal.capture(frame, first..end)?;
        self.select_region(anchor, position, size)
    }

    pub fn click(&mut self, row: usize, byte: u64, extend: bool, size: Size) -> layout::Result<()> {
        if self.encoding_preview {
            let page = self.read_only_page.as_mut().ok_or("Loading preview page; retry")?;
            return page.view.set_caret(page.document.text(), byte, extend);
        }
        if self.waiting || self.viewport_error.is_some() || self.failure.is_some() {
            return Err("viewport not ready".into());
        }
        if let Some(region) = &mut self.active {
            return region
                .view
                .set_caret(self.journal.text(region.anchor)?, byte, extend);
        }
        self.activate(row, byte, size)
    }

    pub fn scroll(&mut self, delta: i64) -> layout::Result<()> {
        self.request(FileMotion::Scroll(delta))
    }

    fn request(&mut self, motion: FileMotion) -> layout::Result<()> {
        if self.failure.is_some() && !self.encoding_preview {
            return Err("Opening failed".into());
        }
        self.latest = self.task.request(motion)?;
        self.waiting = true;
        self.viewport_error = None;
        self.active = None;
        self.read_only_page = None;
        Ok(())
    }

    /// Return false if the command requires stable document coordinates.
    /// The owner retains it and all subsequent commands in FIFO order.
    pub fn command(&mut self, command: &Command, size: Size, mut clipboard: Option<&mut super::clipboard::Clipboard>) -> layout::Result<(bool, Option<String>)> {
        if !matches!(command, Command::Delete { count: 1, .. }) {
            if let Some(clipboard) = clipboard.as_deref_mut() { clipboard.break_delete_run(); }
        }
        if self.encoding_preview {
            return self.preview_command(command, size);
        }
        if self.failure.is_some() {
            return Err("Opening failed".into());
        }
        if matches!(command, Command::JumpBack | Command::JumpForward | Command::SelectObject { .. } | Command::SelectLineRange { .. } | Command::ToggleComment { .. }) {
            return Ok((false, None));
        }
        if let Command::Undo { .. } | Command::Redo { .. } = command {
            if self.waiting {
                return Ok((false, None));
            }
            let result = if matches!(command, Command::Undo { .. }) {
                self.journal.undo()
            } else {
                self.journal.redo()
            };
            if let Some(outcome) = result {
                let text = self.journal.text(outcome.anchor)?;
                let mut view = View {
                    inclusive_cursor: self.inclusive_cursor,
                    numbers: self.numbers,
                    scrolloff: self.scrolloff,
                    ..View::default()
                };
                view.cursors.set_history_selections(
                    text, outcome.selections, command.primary_history_caret(),
                );
                view.reveal(text, size)?;
                self.active = Some(Region {
                    anchor: outcome.anchor,
                    view,
                });
            }
            return Ok((true, None));
        }
        // Raw preview movement uses the original file worker; no full index.
        if let Command::Move {
                motion,
                behavior,
                count,
            } = command
            && matches!(behavior, SelectionBehavior::Move | SelectionBehavior::MoveFromActive)
        {
            let motion = match motion {
                Motion::Line(direction) | Motion::LineCaret(direction) if self.active.is_none() => Some(FileMotion::Scroll(
                    i64::from(*count)
                        * if *direction == Direction::Forward {
                            1
                        } else {
                            -1
                        },
                )),
                Motion::DocumentStart if self.active.is_none() || !self.has_early_history() => Some(FileMotion::Jump(0)),
                Motion::DocumentEnd | Motion::LastLineStart if self.active.is_none() || !self.has_early_history() => Some(FileMotion::Jump(u64::MAX)),
                _ => None,
            };
            if let Some(motion) = motion {
                match self.request(motion) {
                    Ok(()) => return Ok((true, None)),
                    Err(error) if error.downcast_ref::<TextError>().is_some_and(|e| matches!(e, TextError::Io(io) if io.kind() == std::io::ErrorKind::WouldBlock)) => return Ok((false, None)),
                    Err(error) => return Err(error),
                }
            }
        }
        if self.waiting || self.viewport_error.is_some() {
            return Ok((false, None));
        }
        if self.active.is_none() && self.activate(0, 0, size).is_err() {
            return Ok((false, None));
        }
        let region = self.active.as_mut().expect("activated region");
        let context = super::clipboard::DeleteContext::from_command(
            command, region.view.cursors.selections(), self.id, Some(region.anchor),
        );
        if context.is_none() {
            if let Some(clipboard) = clipboard.as_deref_mut() { clipboard.break_delete_run(); }
        }
        let before = if clipboard.is_some() && super::clipboard::records_deletion(command) {
            Some(self.journal.text(region.anchor)?.clone())
        } else { None };
        match self.journal.execute(
            region.anchor,
            ViewId(self.id.0),
            &mut region.view.cursors,
            command.clone(),
        ) {
            Ok(outcome) => {
                let message = clipboard.zip(before.as_ref()).and_then(|(clipboard, before)| {
                    clipboard.deleted(before, &outcome.changes, context)
                });
                let reveal = region.view.reveal(self.journal.text(region.anchor)?, size)
                    .err().map(|error| format!("Edit applied; cursor reveal failed: {error}"));
                Ok((true, message.or(reveal)))
            }
            Err(EarlyError::Invalid(_) | EarlyError::Limit) => Ok((false, None)),
            Err(error) => Err(error.into()),
        }
    }

    pub fn tick(&mut self, size: Size) -> layout::Result<bool> {
        if self.failure.is_some() && !self.encoding_preview {
            return Ok(false);
        }
        let mut changed = false;
        if let Some((id, result)) = self.task.poll_frame()
            && id == self.latest
        {
            self.waiting = false;
            match result {
                Ok(frame) => {
                    if self.encoding_preview {
                        // Index completion refreshes metadata for the same
                        // page/request. Preserve its cursor and selection.
                        let same_page = self.frame.as_ref().is_some_and(|old|
                            old.request() == frame.request() && old.anchor() == frame.anchor());
                        self.frame = Some(frame);
                        if !same_page || self.read_only_page.is_none() {
                            self.build_read_only_page();
                        }
                    } else {
                        let position = self.journal.captured_position(frame.anchor())?;
                        self.frame = Some(frame);
                        if let Some((anchor, offset)) = position {
                            self.select_region(anchor, offset.get(), size)?;
                        } else if id == 0 && self.active.is_none() {
                            // Make the first complete, valid span interactive
                            // without waiting for the whole-file snapshot.
                            let _ = self.activate(0, 0, size);
                        }
                    }
                }
                Err(error) => {
                    // A failed bounded motion isn't an invalidated source.
                    // Do not display the previous viewport as the new one.
                    self.viewport_error = Some(error.to_string());
                    self.active = None;
                    self.read_only_page = None;
                    if self.task.invalidated() {
                        self.encoding_preview = false;
                        self.frame = None;
                        self.failure = Some(error.to_string());
                    }
                }
            }
            changed = true;
        }
        if self.failure.is_none() && self.prepared.is_none()
            && let Some(result) = self.task.poll_prepared()
        {
            match result {
                Ok(prepared) => self.prepared = Some(prepared),
                Err(error) => {
                    self.encoding_preview = matches!(&error, TextError::InvalidUtf8(_));
                    self.failure = Some(error.to_string());
                    if self.encoding_preview {
                        self.active = None;
                        self.build_read_only_page();
                    }
                }
            }
            changed = true;
        }
        let progress = self.progress();
        if self.last_percent != progress {
            self.last_percent = progress;
            changed = true;
        }
        Ok(changed)
    }

    pub fn can_adopt(&self) -> bool {
        !self.waiting && self.prepared.is_some() && self.failure.is_none()
    }

    /// Called only on a worker; on failure the original journal is returned.
    pub fn adopt(&mut self, size: Size) -> layout::Result<Ready> {
        let prepared = self.prepared.as_ref().ok_or("snapshot not ready")?;
        let document = self
            .journal
            .adopt(prepared, self.id, HistoryLimits::default())?;
        let text = document.text();
        let mut view = View {
            inclusive_cursor: self.inclusive_cursor,
            numbers: self.numbers,
            scrolloff: self.scrolloff,
            ..View::default()
        };
        if let Some(region) = &self.active {
            let local = self.journal.text(region.anchor)?;
            let local_top =
                local.line_start(LineIndex::new(region.view.top.min(local.line_count() - 1)))?;
            let local_top = SelectionSet::new(local, vec![Selection::caret(local_top)], 0)?;
            let top = self
                .journal
                .document_selections(&document, region.anchor, &local_top)?
                .primary()
                .head;
            let selections = self.journal.document_selections(
                &document,
                region.anchor,
                region.view.cursors.selections(),
            )?;
            view.top = text.line_of(top)?.get();
            view.left = region.view.left;
            view.cursors = region.view.cursors.with_mapped_selections(selections);
            view.reveal(text, size)?;
        } else if let Some(frame) = &self.frame {
            let anchor = self.journal.document_frame_anchor(&document, frame)?;
            view.top = text.line_of(anchor)?.get();
            view.set_caret(text, anchor.get(), false)?;
        }
        Ok(Ready {
            document,
            view,
            source: Some(prepared.source_stamp()),
        })
    }

    pub fn recovery(&self) -> layout::Result<Vec<u8>> {
        let mut output = Vec::new();
        self.journal.write_recovery(&mut output)?;
        Ok(output)
    }

    pub fn shutdown(self) {
        self.task.shutdown();
    }
}
