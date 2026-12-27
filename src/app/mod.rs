//! Buffer-local state and file lifecycle. Editor coordination, profile input,
//! Help, palette, keymap and file operations are shared by all frontends.
mod clipboard;
pub use clipboard::SystemClipboard;
mod editor;
mod file_io;
mod file_kind;
mod help;
mod history;
pub use editor::Editor;
mod input;
mod config_file;
mod opening;
mod palette;
mod paths;
mod preview;
mod status;
mod search_list;
mod text_search;
mod tutorial;

use crate::interaction::events::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crate::presentation::{frame, layout, menu};
use crate::interaction::settings::{Numbers, Ruler, ScrollOff, WrapPolicy};
use crate::{
    commands::{self, Command},
    document::{DocumentId, Selection, SelectionSet, ViewId},
    text::{ByteOffset, ByteRange, LineIndex, SourceStamp, TextBuffer},
};
use file_io::{Saved, Target, Watch};
use frame::Screen;
use input::{Input, Mode, Profile};
use layout::Size;
use opening::{OpeningView, Ready};
use std::{
    collections::VecDeque,
    fs::{self, OpenOptions},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::Arc,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

const MAX_DEFERRED_ACTIONS: usize = 4096;
const MAX_DEFERRED_BYTES: usize = 8 * 1024 * 1024;
type HandoffResult = std::result::Result<Ready, Box<OpeningView>>;

enum State {
    Opening(Box<OpeningView>),
    Handoff(Receiver<HandoffResult>),
    Ready(Box<Ready>),
}

fn navigation_only(command: &Command) -> bool {
    matches!(command, Command::Move { .. } | Command::JumpBack | Command::JumpForward | Command::SelectObject { .. } | Command::SelectLines { .. } | Command::SelectLineRange { .. } | Command::SelectAll |
        Command::CancelSelection | Command::CancelInclusiveSelection | Command::BeforeSelection | Command::AfterSelection)
}

enum Deferred {
    Command(Command, bool),
    Scroll(i64),
}
impl Deferred {
    fn navigation_only(&self) -> bool {
        match self {
            Self::Command(command, _) => navigation_only(command),
            Self::Scroll(_) => true,
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Self::Command(Command::InsertText { text, .. }, _) => text.len(),
            Self::Command(Command::NewLine { newline, .. }, _) => newline.len(),
            _ => 0,
        }
    }
}

enum Prompt {
    Quit,
    SaveAs(palette::Palette),
    ConfirmOverwrite(Arc<SourceStamp>),
    Recovery(String),
}

/// Opt-in measurements, emitted only when the buffer is closed. No per-frame
/// logging or disk writes on the interactive path.
struct Timing {
    started: Instant,
    first_frame_ms: Option<u128>,
    ready_ms: Option<u128>,
    save_started: Option<Instant>,
    save_ms: Option<u128>,
}
impl Timing {
    fn new() -> Self {
        Self { started: Instant::now(), first_frame_ms: None, ready_ms: None, save_started: None, save_ms: None }
    }
    fn report(&self, path: Option<&Path>) {
        let value = |n: Option<u128>| n.map_or_else(|| "-".into(), |n| n.to_string());
        eprintln!("edutor timing: file={:?} first_frame_ms={} ready_ms={} save_ms={}",
            path, value(self.first_frame_ms), value(self.ready_ms), value(self.save_ms));
    }
}

struct Buffer {
    state: Option<State>,
    timing: Option<Timing>,
    path: Option<PathBuf>,
    tutorial: bool,
    size: Size,
    numbers: Numbers,
    scrolloff: ScrollOff,
    wrap: WrapPolicy,
    wrap_width: u16,
    column: status::Column,
    newline: &'static str,
    message: String,
    prompt: Option<Prompt>,
    deferred: VecDeque<Deferred>,
    deferred_bytes: usize,
    deferred_failed: bool,
    export: Option<Receiver<std::result::Result<PathBuf, String>>>,
    save: Option<Receiver<std::result::Result<Saved, String>>>,
    watch: Option<Receiver<Watch>>,
    watch_next: Instant,
    discard_watch: bool,
    file_notice: String,
    orphaned: bool,
    quit_after_save: bool,
    dragging: bool,
    drag_jump_recorded: bool,
    last_mouse_scroll: Option<Instant>,
    running: bool,
}

impl Buffer {
    fn new(path: Option<PathBuf>, size: Size, id: DocumentId) -> layout::Result<Self> {
        let timing = std::env::var_os("EDUTOR_TIMING").is_some_and(|v| v == "1").then(Timing::new);
        let path = path.map(std::path::absolute).transpose()?;
        let state = match &path {
            Some(path) if !matches!(fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound) => {
                State::Opening(Box::new(OpeningView::start(path.clone(), id)?))
            }
            _ => State::Ready(Box::new(Ready::empty(id))),
        };
        Ok(Self {
            state: Some(state),
            timing,
            path,
            tutorial: false,
            size,
            numbers: Numbers::default(),
            scrolloff: ScrollOff::default(),
            wrap: WrapPolicy::default(),
            wrap_width: 0,
            column: status::Column::default(),
            newline: "\n",
            message: String::new(),
            prompt: None,
            deferred: VecDeque::new(),
            deferred_bytes: 0,
            deferred_failed: false,
            export: None,
            save: None,
            watch: None,
            watch_next: Instant::now(),
            discard_watch: false,
            file_notice: String::new(),
            orphaned: false,
            quit_after_save: false,
            dragging: false,
            drag_jump_recorded: false,
            last_mouse_scroll: None,
            running: true,
        })
    }

    fn set_tutorial(&mut self, text: &str) -> layout::Result<()> {
        let Some(State::Ready(ready)) = &mut self.state else {
            unreachable!("new scratch document is ready");
        };
        ready.document = crate::document::Document::new(
            ready.document.version().document,
            TextBuffer::from(text),
            crate::document::HistoryLimits::default(),
        );
        ready.view.set_caret(ready.document.text(), 0, false)?;
        self.tutorial = true;
        Ok(())
    }

    fn state(&self) -> &State {
        self.state.as_ref().expect("active app state")
    }
    fn opening_failed(&self) -> bool {
        matches!(self.state(), State::Opening(opening) if opening.failure.is_some())
    }

    fn dirty(&self) -> bool {
        !self.deferred.is_empty()
            || match self.state() {
                State::Ready(ready) => ready.document.is_modified(),
                State::Opening(opening) => opening.dirty(),
                State::Handoff(_) => true,
            }
    }

    fn name(&self) -> String {
        self.path.as_ref().map_or_else(
            || if self.tutorial { "[Tutorial]".into() } else { "[New file]".into() },
            |path| {
                path.file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned()
            },
        )
    }
    fn needs_decision(&self) -> bool {
        !self.tutorial && (self.dirty() || self.orphaned)
    }
    fn busy(&self) -> bool {
        matches!(self.state(), State::Handoff(_)) || self.export.is_some() || self.save.is_some()
    }
    fn idle(&self) -> bool {
        matches!(self.state(), State::Ready(_))
            && self.export.is_none()
            && self.save.is_none()
            && self.watch.is_none()
            && (self.deferred.is_empty() || self.deferred_failed)
    }

    fn defer(&mut self, action: Deferred) {
        let bytes = action.bytes();
        if self.deferred.len() >= MAX_DEFERRED_ACTIONS
            || self.deferred_bytes.saturating_add(bytes) > MAX_DEFERRED_BYTES
        {
            self.message = "Input queue full; action NOT accepted; retry after opening".into();
            return;
        }
        self.deferred_bytes += bytes;
        self.deferred.push_back(action);
        self.message = format!(
            "{} action(s) queued until opening finishes",
            self.deferred.len()
        );
    }

    fn ready_command(
        ready: &mut Ready,
        command: Command,
        size: Size,
        mut clipboard: Option<&mut clipboard::Clipboard>,
    ) -> layout::Result<Option<String>> {
        let context = clipboard::DeleteContext::from_command(
            &command, ready.view.cursors.selections(), ready.document.version().document, None,
        );
        if context.is_none() {
            if let Some(clipboard) = clipboard.as_deref_mut() { clipboard.break_delete_run(); }
        }
        let before = (clipboard.is_some() && clipboard::records_deletion(&command))
            .then(|| ready.document.text().clone());
        let returning = matches!(command, Command::JumpBack | Command::JumpForward);
        let selecting_object = matches!(command, Command::SelectObject { .. });
        let placement = if command.records_jump() || returning {
            ready.view.jump_placement(ready.document.text(), size).ok().flatten()
        } else { None };
        let version = ready.document.version();
        let outcome = commands::execute(
            &mut ready.document,
            version,
            ViewId(version.document.0),
            &mut ready.view.cursors,
            command,
        )?;
        let message = clipboard.zip(before.as_ref()).and_then(|(clipboard, before)| {
            clipboard.deleted(before, &outcome.document_change.as_ref()?.changes, context)
        });
        // A failed reveal is presentation failure, not a failed transaction.
        // Never retry an already-applied edit.
        if returning && outcome.jump.is_none() { return Ok(message); }
        let reveal = ready.view.reveal_after_command(ready.document.text(), size, outcome.jump, placement).err()
            .map(|error| format!("Edit applied; cursor reveal failed: {error}"));
        let object_notice = (selecting_object && outcome.unmatched != 0)
            .then(|| format!("No matching text object at {} selection(s)", outcome.unmatched));
        Ok(message.or(reveal).or(object_notice))
    }

    fn command(&mut self, mut command: Command, clipboard: Option<&mut clipboard::Clipboard>) -> layout::Result<()> {
        self.last_mouse_scroll = None;
        if let Command::NewLine { language, .. } = &mut command {
            *language = file_kind::FileKind::detect(self.path.as_deref()).indentation();
        }
        if let Command::ToggleComment { prefix } = &mut command {
            let Some(marker) = file_kind::line_comment(self.path.as_deref()) else {
                self.message = "No line comment syntax for this file type".into();
                return Ok(());
            };
            *prefix = marker;
        }
        let record = clipboard.is_some();
        if !self.deferred.is_empty() && !self.opening_failed() {
            self.defer(Deferred::Command(command, record));
            return Ok(());
        }
        let size = self.size;
        let (done, message) = match self.state.as_mut().unwrap() {
            State::Ready(ready) => (true, Self::ready_command(ready, command.clone(), size, clipboard)?),
            State::Opening(opening) => opening.command(&command, size, clipboard)?,
            State::Handoff(_) => (false, None),
        };
        if !done {
            self.defer(Deferred::Command(command, record));
        } else {
            self.message = message.unwrap_or_default();
        }
        Ok(())
    }

    fn scroll(&mut self, delta: i64) -> layout::Result<()> {
        if (!self.deferred.is_empty() && !self.opening_failed()) || matches!(self.state(), State::Handoff(_)) {
            self.defer(Deferred::Scroll(delta));
            return Ok(());
        }
        match self.state.as_mut().unwrap() {
            State::Ready(ready) => {
                let text = ready.document.text();
                let origin = ready.view.head(text)?;
                let placement = ready.view.raw_jump_placement();
                ready.view.scroll(text, delta, self.size)?;
                if placement != ready.view.raw_jump_placement() {
                    let now = Instant::now();
                    let continuing = self.last_mouse_scroll.is_some_and(|last|
                        now.duration_since(last) < Duration::from_millis(350));
                    if !continuing {
                        let event = ready.view.cursors.record_mouse_jump(ready.document.version(), origin);
                        ready.view.record_jump_placement(event, Some(placement));
                    }
                    self.last_mouse_scroll = Some(now);
                }
            }
            State::Opening(opening) => {
                if let Err(error) = opening.scroll(delta) {
                    if error.downcast_ref::<crate::text::TextError>().is_some_and(|e|
                        matches!(e, crate::text::TextError::Io(io) if io.kind() == std::io::ErrorKind::WouldBlock)) {
                        if self.opening_failed() { return Err(error); }
                        self.defer(Deferred::Scroll(delta));
                    } else { return Err(error); }
                }
            }
            State::Handoff(_) => unreachable!(),
        }
        Ok(())
    }

    fn finish_deferred(&mut self, clipboard: &mut clipboard::Clipboard) -> bool {
        if self.deferred_failed || self.deferred.is_empty() {
            return false;
        }
        let State::Ready(ready) = self.state.as_mut().unwrap() else {
            return false;
        };
        for _ in 0..128 {
            let Some(action) = self.deferred.pop_front() else {
                break;
            };
            self.deferred_bytes -= action.bytes();
            match action {
                Deferred::Command(command, record) => {
                    match Self::ready_command(ready, command.clone(), self.size, record.then_some(&mut *clipboard)) {
                        Ok(message) => {
                            if let Some(message) = message {
                                self.message = message;
                            }
                        }
                        Err(error) => {
                            // Retain action for explicit recovery; never continue
                            // later edits at a potentially incorrect cursor.
                            self.deferred_bytes += Deferred::Command(command.clone(), record).bytes();
                            self.deferred.push_front(Deferred::Command(command, record));
                            self.deferred_failed = true;
                            self.message =
                                format!("Deferred command failed: {error}. Ctrl+S recovery");
                            return true;
                        }
                    }
                }
                Deferred::Scroll(delta) => {
                    clipboard.break_delete_run();
                    if let Err(error) = ready.view.scroll(ready.document.text(), delta, self.size) {
                        self.message = error.to_string();
                        return true;
                    }
                }
            }
        }
        if self.deferred.is_empty() {
            self.message.clear();
        } else {
            self.message = format!("{} action(s) queued", self.deferred.len());
        }
        true
    }

    fn tick(&mut self, clipboard: &mut clipboard::Clipboard) -> layout::Result<bool> {
        let mut changed = false;
        match self.state.as_mut().unwrap() {
            State::Opening(opening) => {
                changed |= opening.tick(self.size)?;
                if let Some(newline) = opening.newline() {
                    self.newline = newline;
                }
            }
            State::Handoff(receiver) => match receiver.try_recv() {
                Ok(Ok(ready)) => {
                    self.newline = preferred_newline(ready.document.text())?;
                    self.state = Some(State::Ready(Box::new(ready)));
                    self.set_numbers(self.numbers);
                    self.set_scrolloff(self.scrolloff);
                    self.refresh_wrap();
                    self.finish_deferred(clipboard);
                    changed = true;
                }
                Ok(Err(opening)) => {
                    self.state = Some(State::Opening(opening));
                    self.set_numbers(self.numbers);
                    self.set_scrolloff(self.scrolloff);
                    self.refresh_wrap();
                    changed = true;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    return Err("handoff worker terminated unexpectedly".into());
                }
            },
            State::Ready(_) => {}
        }
        if matches!(self.state(), State::Opening(opening) if opening.can_adopt()) {
            let State::Opening(mut opening) = self.state.take().unwrap() else {
                unreachable!()
            };
            let size = self.size;
            let (send, receive) = mpsc::channel();
            thread::spawn(move || {
                let result = match opening.adopt(size) {
                    Ok(ready) => {
                        opening.shutdown();
                        Ok(ready)
                    }
                    Err(error) => {
                        opening.failure = Some(error.to_string());
                        Err(opening)
                    }
                };
                let _ = send.send(result);
            });
            self.state = Some(State::Handoff(receive));
            changed = true;
        }
        if self.opening_failed() && !self.deferred_failed {
            // Navigation alone is not a modification. Preserve the exact FIFO
            // if it contains an edit, since replay depends on its coordinates.
            self.deferred_failed = true;
            if self.deferred.iter().all(Deferred::navigation_only) {
                self.deferred.clear();
                self.deferred_bytes = 0;
            }
            self.message = if self.dirty() {
                "Pending edits retained; Ctrl+S recovery".into()
            } else { String::new() };
            changed = true;
        }
        changed |= self.finish_deferred(clipboard);
        if matches!(self.state(), State::Ready(_)) && self.deferred.is_empty()
            && let Some(timing) = &mut self.timing
        {
            let elapsed = timing.started.elapsed().as_millis();
            timing.ready_ms.get_or_insert(elapsed);
        }
        if let Some(receiver) = &self.export {
            match receiver.try_recv() {
                Ok(Ok(path)) => {
                    self.message = format!("Exported {} (original untouched)", path.display());
                    self.export = None;
                    changed = true;
                }
                Ok(Err(error)) => {
                    self.message = format!("Export failed: {error}");
                    self.export = None;
                    changed = true;
                }
                Err(TryRecvError::Disconnected) => {
                    self.message = "Export worker stopped".into();
                    self.export = None;
                    changed = true;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        changed |= self.file_tick()?;
        Ok(changed)
    }

    fn set_numbers(&mut self, numbers: Numbers) {
        self.numbers = numbers;
        let result = match self.state.as_mut().unwrap() {
            State::Ready(ready) if ready.view.numbers != numbers => {
                ready.view.numbers = numbers;
                ready.view.reveal(ready.document.text(), self.size)
            }
            State::Opening(opening) => opening.set_numbers(numbers, self.size),
            _ => Ok(()),
        };
        if let Err(error) = result { self.message = error.to_string(); }
    }

    fn set_scrolloff(&mut self, scrolloff: ScrollOff) {
        self.scrolloff = scrolloff;
        let result = match self.state.as_mut().unwrap() {
            State::Ready(ready) if ready.view.scrolloff != scrolloff => {
                ready.view.scrolloff = scrolloff;
                ready.view.reveal(ready.document.text(), self.size)
            }
            State::Opening(opening) => opening.set_scrolloff(scrolloff, self.size),
            _ => Ok(()),
        };
        if let Err(error) = result { self.message = error.to_string(); }
    }

    fn set_wrap_policy(&mut self, policy: WrapPolicy, width: u16) {
        self.wrap = policy;
        self.wrap_width = width;
        self.refresh_wrap();
    }

    fn refresh_wrap(&mut self) {
        let kind = file_kind::FileKind::detect(self.path.as_deref());
        let (mode, width) = kind.wrap(self.wrap, self.wrap_width);
        // The raw progressive preview has physical coordinates only.
        // Apply the resolved policy after stable document adoption.
        if let State::Ready(ready) = self.state.as_mut().unwrap() {
            if let Err(error) = ready.view.set_wrap_width(ready.document.text(), self.size, width)
                .and_then(|_| ready.view.set_wrap(ready.document.text(), self.size, mode)) {
                self.message = error.to_string();
            }
        }
    }

    fn set_cursor_policy(&mut self, inclusive: bool) {
        match self.state.as_mut().unwrap() {
            State::Ready(ready) => ready.view.inclusive_cursor = inclusive,
            State::Opening(opening) => opening.set_cursor_policy(inclusive),
            State::Handoff(_) => {}
        }
    }

    fn screen(
        &mut self,
        previous: &mut Screen,
        input: &Input,
        prefix: &str,
        keymap_error: &str,
        ruler: Ruler,
        clock: &str,
    ) -> layout::Result<()> {
        self.set_cursor_policy(input.mode != Mode::Insert && input.profile != Profile::Classic);
        previous.ruler = match self.state() {
            State::Ready(ready) => ruler.resolve(file_kind::FileKind::detect(self.path.as_deref()).ruler())
                .map(|column| column.saturating_sub(ready.view.left)),
            _ => None,
        };
        let (rows, gutter, status) = match self.state.as_ref().expect("active app state") {
            State::Opening(opening) => {
                if opening.waiting_for_frame() && !previous.rows.is_empty() {
                    // Previous frame remains visible at its original
                    // coordinates during asynchronous motion; input cannot
                    // hit-test it as if it were the requested frame.
                    (None, previous.gutter, opening.status())
                } else {
                    let (rows, gutter) = opening.rows(self.size)?;
                    (Some(rows), gutter, opening.status())
                }
            }
            State::Ready(ready) => {
                let text = ready.document.text();
                let position = self.column.position(&ready.document, ready.view.head(text)?)?;
                (
                    Some(ready.view.rows(text, self.size, Some(0))?),
                    ready.view.gutter(self.size, text.line_count()),
                    position,
                )
            }
            State::Handoff(_) => (
                None,
                previous.gutter,
                "Preparing final document…".to_owned(),
            ),
        };
        if let Some(rows) = rows {
            previous.rows = rows;
        }
        previous.gutter = gutter.min(self.size.width.saturating_sub(1));
        if !previous.rows.is_empty() && let Some(timing) = &mut self.timing {
            let elapsed = timing.started.elapsed().as_millis();
            timing.first_frame_ms.get_or_insert(elapsed);
        }
        let extra = if self.save.is_some() {
            "Saving…".to_owned()
        } else if self.export.is_some() {
            "Exporting recovery…".to_owned()
        } else {
            status::file_feedback(&self.file_notice, &self.message)
        };
        let extra = if self.opening_failed() && self.dirty() && !extra.contains("Ctrl+S recovery") {
            format!("Ctrl+S recovery    {extra}")
        } else { extra };
        let extra = if prefix.is_empty() {
            extra
        } else if extra.is_empty() {
            prefix.to_owned()
        } else {
            format!("{prefix}    {extra}")
        };
        let extra = if keymap_error.is_empty() {
            extra
        } else if extra.is_empty() {
            keymap_error.to_owned()
        } else {
            format!("{keymap_error}    {extra}")
        };
        let status = status::line(
            input,
            self.path.as_deref(),
            &status,
            &extra,
            self.size.width,
            clock,
        );
        previous.status = status.text;
        previous.mode_span = status.mode_span;
        previous.column_span = status.column_span;
        previous.clock_span = status.clock_span;
        previous.help_start = status.help_start;
        previous.overlay_input = None;
        previous.overlay_accent = None;
        previous.overlay_caret = None;
        previous.overlay_mnemonics = false;
        previous.overlay_spans.clear();
        previous.overlay = match &self.prompt {
            Some(Prompt::Quit) => {
                previous.overlay_mnemonics = true;
                let mut lines = vec![if self.orphaned {
                    "File removed; only local text remains".into()
                } else {
                    "Unsaved edits or queued input".into()
                }];
                menu::append_footer(&mut lines, ["save   discard   cancel (Esc)".into()]);
                Some(lines)
            }
            Some(Prompt::SaveAs(palette)) => {
                previous.overlay_input = Some((0, palette.label().len()));
                previous.overlay_accent = palette.accent();
                previous.overlay_caret = Some(palette.caret());
                Some(
                    palette
                        .lines(self.size)
                        .into_lines(&mut previous.overlay_spans),
                )
            }
            Some(Prompt::ConfirmOverwrite(stamp)) => {
                let mut lines = vec!["Replace existing file?".into(), stamp.path().display().to_string()];
                menu::append_footer(&mut lines, ["y Replace   Esc Cancel".into()]);
                Some(lines)
            }
            Some(Prompt::Recovery(path)) => {
                let mut lines = vec!["Export recovery to a new file".into(), format!("Path: {path}")];
                menu::append_footer(&mut lines, ["Enter Export   Esc Cancel".into()]);
                Some(lines)
            }
            None => None,
        };
        previous.suppress_cursor = matches!(self.state(), State::Handoff(_));
        Ok(())
    }

    fn quit(&mut self) {
        if matches!(self.state(), State::Handoff(_)) || self.export.is_some() || self.save.is_some()
        {
            self.message = "Wait for the background operation before quitting".into();
        } else if self.needs_decision() {
            self.prompt = Some(Prompt::Quit);
        } else {
            self.running = false;
        }
    }

    fn request_save(&mut self, as_new: bool) -> layout::Result<()> {
        if self.tutorial {
            return Err("Tutorial is for practice only; use a new document to save files".into());
        }
        if self.save.is_some() || self.export.is_some() {
            return Err("Wait for the background save".into());
        }
        let State::Ready(ready) = self.state() else {
            if matches!(self.state(), State::Opening(o) if o.failure.is_some() && self.dirty()) {
                self.prompt = Some(Prompt::Recovery(String::new()));
                self.quit_after_save = false;
                return Ok(());
            }
            if self.opening_failed() { return Err("Read-only: opening failed; original file unchanged".into()); }
            return Err("Wait for opening to finish, then save".into());
        };
        if !self.deferred.is_empty() {
            if self.deferred_failed {
                self.prompt = Some(Prompt::Recovery(String::new()));
                self.quit_after_save = false;
                return Ok(());
            }
            return Err("Wait for queued edits to finish, then save".into());
        }
        if as_new || self.path.is_none() || self.orphaned {
            self.prompt = Some(Prompt::SaveAs(palette::Palette::arguments(
                palette::Id::Save,
            )));
        } else if ready.source.is_some() && !self.dirty() {
            self.message = "Already saved".into();
            if std::mem::take(&mut self.quit_after_save) {
                self.running = false;
            }
        } else {
            let target = ready.source.as_ref().map_or_else(
                || Target::New(self.path.clone().unwrap()),
                |stamp| Target::Existing(stamp.clone()),
            );
            self.start_save(target)?;
        }
        Ok(())
    }

    fn choose_save_path(&mut self, path: PathBuf) -> layout::Result<()> {
        if self.tutorial {
            return Err("Tutorial is for practice only; use a new document to save files".into());
        }
        let path = std::path::absolute(path)?;
        let State::Ready(_) = self.state() else {
            return Err("No prepared document".into());
        };
        // Same named file must use the original opening stamp, not bypass
        // a conflict through the Save As confirmation path.
        if let Some(old) = &self.path {
            let same = path == *old
                || fs::canonicalize(&path)
                    .ok()
                    .zip(fs::canonicalize(old).ok())
                    .is_some_and(|(a, b)| a == b);
            if same {
                // A deleted name can be restored only through a deliberate
                // Save As and a no-clobber new-file publication.
                if self.orphaned {
                    return match fs::symlink_metadata(&path) {
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                            self.start_save(Target::New(path))
                        }
                        _ => Err(
                            "Original path exists again; choose another name or wait for reload"
                                .into(),
                        ),
                    };
                }
                return self.request_save(false);
            }
        }
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.start_save(Target::New(path))
            }
            Err(e) => Err(e.into()),
            Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {
                self.prompt = Some(Prompt::ConfirmOverwrite(Arc::new(SourceStamp::capture(
                    &path,
                )?)));
                Ok(())
            }
            Ok(_) => Err("Save As target is not a regular file".into()),
        }
    }

    fn start_save(&mut self, target: Target) -> layout::Result<()> {
        if self.save.is_some() || self.export.is_some() {
            return Err("Background save or export already running".into());
        }
        if !self.deferred.is_empty() {
            return Err("Wait for queued edits to finish, then save".into());
        }
        let State::Ready(ready) = self.state.as_mut().unwrap() else {
            return Err("Wait for the document to finish opening".into());
        };
        let snapshot = ready.document.snapshot_for_save();
        self.discard_watch = self.watch.is_some(); // retain worker until it finishes; never adopt its stale output
        if let Some(timing) = &mut self.timing {
            timing.save_started = Some(Instant::now());
            timing.save_ms = None;
        }
        let (send, receive) = mpsc::channel();
        thread::spawn(move || {
            let _ = send.send(file_io::save(target, snapshot));
        });
        self.save = Some(receive);
        self.message.clear();
        Ok(())
    }

    fn file_tick(&mut self) -> layout::Result<bool> {
        let mut changed = false;
        if let Some(receiver) = &self.save {
            match receiver.try_recv() {
                Ok(Ok(saved)) => {
                    let State::Ready(ready) = self.state.as_mut().unwrap() else {
                        unreachable!()
                    };
                    ready.document.mark_saved(&saved.snapshot)?;
                    self.path = Some(saved.source.path().to_owned());
                    ready.source = Some(saved.source);
                    self.save = None;
                    self.file_notice.clear();
                    self.orphaned = false;
                    self.message = "Saved".into();
                    if let Some(timing) = &mut self.timing {
                        timing.save_ms = timing.save_started.take().map(|t| t.elapsed().as_millis());
                    }
                    self.refresh_wrap();
                    self.watch_next = Instant::now();
                    if self.quit_after_save && !self.dirty() {
                        self.running = false;
                    }
                    self.quit_after_save = false;
                    changed = true;
                }
                Ok(Err(error)) => {
                    self.save = None;
                    self.quit_after_save = false;
                    self.message = format!("Save failed: {error}");
                    changed = true;
                }
                Err(TryRecvError::Disconnected) => {
                    self.save = None;
                    self.quit_after_save = false;
                    self.message = "Save worker stopped; document retained".into();
                    changed = true;
                }
                Err(TryRecvError::Empty) => return Ok(changed),
            }
        }
        if let Some(receiver) = &self.watch {
            let result = match receiver.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return Ok(changed),
                Err(TryRecvError::Disconnected) => Watch::Failed("watch worker stopped".into()),
            };
            self.watch = None;
            self.watch_next = Instant::now() + Duration::from_millis(500);
            let discarded = std::mem::take(&mut self.discard_watch);
            if !discarded {
                self.orphaned = matches!(result, Watch::Missing)
                    || self.orphaned && matches!(result, Watch::Failed(_));
            }
            let result = if discarded { Watch::Unchanged } else { result };
            let notice = match result {
                Watch::Unchanged => String::new(),
                Watch::Missing => "File removed; text retained".into(),
                Watch::Conflict => "Disk conflict: local text retained; Save As".into(),
                Watch::Failed(error) => format!("Reload unavailable: {error}"),
                Watch::Reloaded(text, stamp) => {
                    let State::Ready(ready) = self.state.as_mut().unwrap() else {
                        unreachable!()
                    };
                    if ready.document.is_modified() || !self.deferred.is_empty() {
                        "Disk conflict: local text retained; Save As".into()
                    } else {
                        // A newer source revision arriving while preparing is
                        // rejected by the next check; retain the prior buffer
                        // if cursor mapping itself fails.
                        match reload_ready(ready, text, stamp, self.size) {
                            Ok(()) => {
                                self.newline = preferred_newline(ready.document.text())?;
                                self.message = "Reloaded external change".into();
                                changed = true;
                                String::new()
                            }
                            Err(error) => format!("Reload unavailable: {error}"),
                        }
                    }
                }
            };
            changed |= self.file_notice != notice;
            self.file_notice = notice;
        }
        if self.watch.is_none()
            && self.save.is_none()
            && Instant::now() >= self.watch_next
            && let State::Ready(ready) = self.state()
            && let Some(source) = ready.source.clone()
        {
            let clean = !self.dirty();
            let (send, receive) = mpsc::channel();
            thread::spawn(move || {
                let _ = send.send(file_io::watch(source, clean));
            });
            self.watch = Some(receive);
        }
        Ok(changed)
    }

    fn export_copy(&mut self, path: PathBuf) -> layout::Result<()> {
        if self.export.is_some() {
            return Err("export already running".into());
        }
        let payload = match self.state() {
            State::Ready(ready) if self.deferred.is_empty() => {
                Payload::Text(ready.document.text().clone())
            }
            State::Opening(opening) if opening.has_early_history() || !self.deferred.is_empty() => {
                let mut bytes = opening.recovery()?;
                append_deferred(&mut bytes, &self.deferred)?;
                Payload::Bytes(bytes)
            }
            State::Ready(ready) => {
                let mut pending = Vec::new();
                append_deferred(&mut pending, &self.deferred)?;
                Payload::Recovery {
                    text: ready.document.text().clone(),
                    pending,
                }
            }
            _ => return Err("wait for stable document before exporting".into()),
        };
        let (send, receive) = mpsc::channel();
        thread::spawn(move || {
            let result = export_new(&path, payload)
                .map(|()| path)
                .map_err(|error| error.to_string());
            let _ = send.send(result);
        });
        self.export = Some(receive);
        self.message.clear();
        Ok(())
    }

    fn prompt_key(&mut self, key: KeyEvent) -> layout::Result<bool> {
        if key.kind == KeyEventKind::Release {
            return Ok(true);
        }
        let Some(prompt) = &mut self.prompt else {
            return Ok(false);
        };
        match prompt {
            Prompt::Quit => match key.code {
                KeyCode::Char('d' | 'D')
                    if key.kind == KeyEventKind::Press
                        && (key.modifiers - KeyModifiers::SHIFT).is_empty() =>
                {
                    self.running = false
                }
                KeyCode::Char('s' | 'S')
                    if key.kind == KeyEventKind::Press
                        && (key.modifiers - KeyModifiers::SHIFT).is_empty() =>
                {
                    self.prompt = None;
                    self.quit_after_save = true;
                    if let Err(error) = self.request_save(false) {
                        self.quit_after_save = false;
                        return Err(error);
                    }
                }
                KeyCode::Esc | KeyCode::Char('c' | 'C') => {
                    self.prompt = None;
                    self.quit_after_save = false;
                }
                _ => {}
            },
            Prompt::ConfirmOverwrite(stamp) => match key.code {
                KeyCode::Char('y' | 'Y') if key.kind == KeyEventKind::Press => {
                    let target = Target::Existing(stamp.clone());
                    self.prompt = None;
                    if let Err(error) = self.start_save(target) {
                        self.quit_after_save = false;
                        return Err(error);
                    }
                }
                KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                    self.prompt = None;
                    self.quit_after_save = false;
                }
                _ => {}
            },
            Prompt::SaveAs(_) => {} // handled by Editor using the common palette
            Prompt::Recovery(path) => match key.code {
                KeyCode::Esc => {
                    self.prompt = None;
                    self.quit_after_save = false;
                }
                KeyCode::Backspace => {
                    path.pop();
                }
                KeyCode::Tab if path.is_empty() => {
                    if let Some(current) = &self.path {
                        *path = current.to_string_lossy().into_owned();
                    }
                }
                KeyCode::Enter if !path.is_empty() => {
                    let path = PathBuf::from(std::mem::take(path));
                    self.prompt = None;
                    self.export_copy(path)?;
                }
                KeyCode::Char(c)
                    if !c.is_control() && !key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    path.push(c)
                }
                _ => {}
            },
        }
        Ok(true)
    }

    fn mouse(&mut self, event: MouseEvent, screen: &Screen) -> layout::Result<()> {
        if self.prompt.is_some() {
            return Ok(());
        }
        match event.kind {
            MouseEventKind::ScrollUp => self.scroll(-3)?,
            MouseEventKind::ScrollDown => self.scroll(3)?,
            MouseEventKind::Up(MouseButton::Left) => {
                self.dragging = false;
                self.drag_jump_recorded = false;
                self.last_mouse_scroll = None;
            }
            MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Drag(MouseButton::Left) => {
                self.last_mouse_scroll = None;
                if matches!(event.kind, MouseEventKind::Down(_)) || !self.dragging {
                    self.drag_jump_recorded = false;
                }
                if matches!(self.state(), State::Handoff(_)) || (!self.deferred.is_empty() && !self.opening_failed()) {
                    self.message = "Wait for opening before selecting with the mouse".into();
                    return Ok(());
                }
                let Some(row_index) = event.row.checked_sub(1) else {
                    return Ok(());
                };
                let Some(row) = screen.rows.get(row_index) else {
                    return Ok(());
                };
                let extend = matches!(event.kind, MouseEventKind::Drag(_)) && self.dragging
                    || event.modifiers.contains(KeyModifiers::SHIFT);
                let x = event.column.saturating_sub(screen.gutter);
                let byte = row.hit(x);
                match self.state.as_mut().unwrap() {
                    State::Ready(ready) => {
                        let text = ready.document.text();
                        let origin = ready.view.head(text)?;
                        let placement = ready.view.raw_jump_placement();
                        let before = ready.view.cursors.selections();
                        // A mouse selection replaces the old selection set with one range.
                        let previous = before.primary();
                        let count = before.as_slice().len();
                        ready.view.set_caret(text, byte, extend)?;
                        if !self.drag_jump_recorded && (count != 1
                            || previous != ready.view.cursors.selections().primary()) {
                            let event = ready.view.cursors.record_mouse_jump(ready.document.version(), origin);
                            ready.view.record_jump_placement(event, Some(placement));
                            self.drag_jump_recorded = true;
                        }
                        ready.document.break_group();
                    }
                    State::Opening(opening) => opening.click(
                        row_index,
                        if row.editable { byte } else { 0 },
                        extend,
                        self.size,
                    )?,
                    State::Handoff(_) => unreachable!(),
                }
                self.dragging = true;
            }
            _ => {}
        }
        Ok(())
    }

    fn event(&mut self, event: Event, screen: &Screen, input: &Input) -> layout::Result<()> {
        match event {
            Event::Resize(width, height) => {
                self.size = Size { width, height };
                if let State::Ready(ready) = self.state.as_mut().unwrap() {
                    ready.view.reveal(ready.document.text(), self.size)?;
                }
            }
            Event::Key(key) => {
                self.prompt_key(key)?;
            }
            Event::Paste(text) | Event::Text(text) => match &mut self.prompt {
                Some(Prompt::Recovery(path)) => {
                    path.extend(text.chars().filter(|c| !c.is_control()))
                }
                Some(_) => {}
                None => {
                    if input.profile == Profile::Classic || input.mode == input::Mode::Insert {
                        self.command(Command::InsertText { text, group: None }, None)?;
                    }
                }
            },
            Event::Mouse(mouse) => self.mouse(mouse, screen)?,
            _ => {}
        }
        Ok(())
    }

    fn shutdown(mut self) {
        if let Some(state) = self.state.take() {
            match state {
                State::Opening(opening) => opening.shutdown(),
                State::Handoff(receiver) => {
                    if let Ok(Err(opening)) = receiver.recv() {
                        opening.shutdown();
                    }
                }
                State::Ready(_) => {}
            }
        }
        if let Some(save) = self.save.take() {
            let _ = save.recv();
        }
        if let Some(watch) = self.watch.take() {
            let _ = watch.recv();
        }
        if let Some(export) = self.export.take() {
            let _ = export.recv();
        }
        if let Some(timing) = &self.timing { timing.report(self.path.as_deref()); }
    }
}

fn reload_ready(
    ready: &mut Ready,
    text: TextBuffer,
    stamp: Arc<SourceStamp>,
    size: Size,
) -> layout::Result<()> {
    let old_text = ready.document.text();
    let map = |offset: ByteOffset| -> layout::Result<ByteOffset> {
        let pos = old_text.byte_position(offset)?;
        let line = LineIndex::new(pos.line.get().min(text.line_count() - 1));
        let range = text.line_range(line)?;
        let mut end = range.end().get();
        // Keep the cursor out of the physical line separator when the new
        // line is shorter. Only read the last two bytes, never the whole row.
        if line.get() + 1 < text.line_count() {
            end -= 1;
            if end > range.start().get()
                && text.is_boundary(ByteOffset::new(end - 1))?
                && text.read(ByteRange::from_bytes(end - 1, end)?)? == "\r"
            {
                end -= 1;
            }
        }
        let mut byte = range.start().get().saturating_add(pos.byte_column).min(end);
        while !text.is_boundary(ByteOffset::new(byte))? {
            byte -= 1;
        }
        Ok(ByteOffset::new(byte))
    };
    let old = ready.view.cursors.selections();
    let selections = old
        .as_slice()
        .iter()
        .map(|sel| Ok(Selection::new(map(sel.anchor)?, map(sel.head)?)))
        .collect::<layout::Result<Vec<_>>>()?;
    let mut view = ready.view.clone();
    view.cursors
        .set_selections(SelectionSet::new(&text, selections, old.primary_index())?);
    view.top = view.top.min(text.line_count().saturating_sub(1));
    view.clamp_after_reload(&text, size)?;
    // Keep the scroll location unless it is outside the new document.
    ready.document.reload_clean(text)?;
    ready.view = view;
    ready.source = Some(stamp);
    Ok(())
}

fn preferred_newline(text: &TextBuffer) -> layout::Result<&'static str> {
    let line = text.line_range(crate::text::LineIndex::new(0))?;
    let end = line.end().get();
    if end >= 2
        && text.is_boundary(crate::text::ByteOffset::new(end - 2))?
        && text.read(crate::text::ByteRange::from_bytes(end - 2, end)?)? == "\r\n"
    {
        Ok("\r\n")
    } else {
        Ok("\n")
    }
}

enum Payload {
    Text(TextBuffer),
    Bytes(Vec<u8>),
    Recovery { text: TextBuffer, pending: Vec<u8> },
}

fn export_new(path: &Path, payload: Payload) -> layout::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    let mut out = BufWriter::new(file);
    let result: layout::Result<()> = (|| {
        match payload {
            Payload::Text(text) => text.write_to(&mut out)?,
            Payload::Bytes(bytes) => out.write_all(&bytes)?,
            Payload::Recovery { text, pending } => {
                writeln!(out, "EDUTOR FULL DOCUMENT RECOVERY 1\n{}", text.byte_len())?;
                text.write_to(&mut out)?;
                writeln!(out)?;
                out.write_all(&pending)?;
            }
        }
        out.flush()?;
        Ok(())
    })();
    result.map_err(|error| format!("{error}; new file may contain partial output").into())
}

fn append_deferred(output: &mut Vec<u8>, deferred: &VecDeque<Deferred>) -> std::io::Result<()> {
    if deferred.is_empty() {
        return Ok(());
    }
    writeln!(output, "EDUTOR DEFERRED ACTIONS 1\n{}", deferred.len())?;
    for action in deferred {
        match action {
            Deferred::Command(Command::InsertText { text, .. }, _) => {
                writeln!(output, "insert {}", text.len())?;
                output.write_all(text.as_bytes())?;
                writeln!(output)?;
            }
            Deferred::Command(command, _) => writeln!(output, "{command:?}")?,
            Deferred::Scroll(delta) => writeln!(output, "scroll {delta}")?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod failed_open_tests {
    use super::*;
    use crate::commands::{Direction, Motion, SelectionBehavior};

    fn fixture() -> (PathBuf, Vec<u8>) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "edutor-invalid-utf8-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let bytes = b"abc\xff def\n".repeat(200);
        fs::write(&path, &bytes).unwrap();
        (path, bytes)
    }

    fn wait_page(buffer: &mut Buffer, clipboard: &mut clipboard::Clipboard, number: u64) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            buffer.tick(clipboard).unwrap();
            if let State::Opening(opening) = buffer.state() {
                let (rows, _) = opening.rows(buffer.size).unwrap();
                if opening.failure.is_some() && rows.first().is_some_and(|r| r.number == Some(number))
                    && rows.iter().any(|r| r.cursor_x.is_some()) {
                    return;
                }
            }
            assert!(Instant::now() < until, "read-only page {number} did not arrive");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn invalid_utf8_remains_browsable_and_rejects_writes_without_queuing() {
        let (path, bytes) = fixture();
        let size = Size { width: 80, height: 12 };
        let mut buffer = Buffer::new(Some(path.clone()), size, DocumentId(500)).unwrap();
        let mut clipboard = clipboard::Clipboard::default();
        buffer.set_numbers(Numbers::Absolute);
        buffer.defer(Deferred::Scroll(3));
        wait_page(&mut buffer, &mut clipboard, 1);
        assert!(buffer.deferred.is_empty());
        assert!(!buffer.dirty());
        buffer.command(Command::Move {
            motion: Motion::Character(Direction::Forward), count: 2,
            behavior: SelectionBehavior::Extend,
        }, None).unwrap();
        assert_eq!(buffer.selected_text().unwrap().as_deref(), Some("ab"));
        let State::Opening(opening) = buffer.state() else { panic!("preview adopted") };
        assert!(opening.rows(size).unwrap().0[0].glyphs.iter().any(|g| g.selected));
        buffer.scroll(5).unwrap();
        wait_page(&mut buffer, &mut clipboard, 6);
        assert!(buffer.command(Command::InsertText { text: "bad".into(), group: None }, None).is_err());
        assert!(buffer.request_save(false).is_err());
        assert!(buffer.deferred.is_empty());
        assert!(!buffer.dirty());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        buffer.shutdown();
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn indexed_preview_restores_exact_numbers_after_end_jump() {
        let (path, _) = fixture();
        let size = Size { width: 100, height: 12 };
        let mut buffer = Buffer::new(Some(path.clone()), size, DocumentId(502)).unwrap();
        let mut clipboard = clipboard::Clipboard::default();
        buffer.set_numbers(Numbers::Absolute);
        wait_page(&mut buffer, &mut clipboard, 1);
        buffer.command(Command::Move {
            motion: Motion::Character(Direction::Forward), count: 2,
            behavior: SelectionBehavior::Extend,
        }, None).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            buffer.tick(&mut clipboard).unwrap();
            let State::Opening(opening) = buffer.state() else { panic!("preview adopted") };
            if opening.status().contains("Ln 1/201 Col 3") { break; }
            assert!(Instant::now() < until, "index did not arrive: {}", opening.status());
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(buffer.selected_text().unwrap().as_deref(), Some("ab"));
        let mut screen = Screen::default();
        buffer.screen(&mut screen, &Input::default(), "", "", Ruler::Column(0), "").unwrap();
        let before = screen.rows[0].number;
        buffer.command(Command::Move {
            motion: Motion::DocumentEnd, count: 1, behavior: SelectionBehavior::Move,
        }, None).unwrap();
        // Without polling the worker, keep the old frame rather than blanking
        // or relabeling it with the requested end position.
        buffer.screen(&mut screen, &Input::default(), "", "", Ruler::Column(0), "").unwrap();
        assert_eq!(screen.rows[0].number, before);
        wait_page(&mut buffer, &mut clipboard, 201);
        let State::Opening(opening) = buffer.state() else { panic!("preview adopted") };
        assert!(opening.status().contains("Ln 201/201 Col 1"));
        buffer.shutdown();
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn failed_open_preserves_queued_edits_but_never_extends_recovery_queue() {
        let (path, bytes) = fixture();
        let size = Size { width: 80, height: 12 };
        let mut buffer = Buffer::new(Some(path.clone()), size, DocumentId(501)).unwrap();
        let mut clipboard = clipboard::Clipboard::default();
        buffer.set_numbers(Numbers::Absolute);
        buffer.defer(Deferred::Scroll(1));
        buffer.defer(Deferred::Command(Command::InsertText { text: "accepted".into(), group: None }, false));
        wait_page(&mut buffer, &mut clipboard, 1);
        assert!(buffer.dirty());
        assert_eq!(buffer.deferred.len(), 2);
        buffer.scroll(2).unwrap();
        wait_page(&mut buffer, &mut clipboard, 3);
        assert!(buffer.command(Command::DeleteLines { count: 1 }, None).is_err());
        assert_eq!(buffer.deferred.len(), 2);
        buffer.request_save(false).unwrap();
        assert!(matches!(buffer.prompt, Some(Prompt::Recovery(_))));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        buffer.shutdown();
        fs::remove_file(path).unwrap();
    }
}
