//! First interactive terminal frontend. One provisional Classic keymap,
//! independent cell layout, and asynchronous opening/handoff.
mod file_io;
mod input;
mod layout;
mod opening;
mod terminal;

use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use edutor::{
    commands::{self, Command},
    document::{Selection, SelectionSet},
    text::{ByteOffset, ByteRange, LineIndex, SourceStamp, TextBuffer},
};
use file_io::{Saved, Target, Watch};
use input::Action;
use layout::Size;
use opening::{OpeningView, Ready, VIEW_ID};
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
use terminal::{Screen, Terminal};

const MAX_DEFERRED_ACTIONS: usize = 4096;
const MAX_DEFERRED_BYTES: usize = 8 * 1024 * 1024;
type HandoffResult = std::result::Result<Ready, Box<OpeningView>>;

enum State {
    Opening(Box<OpeningView>),
    Handoff(Receiver<HandoffResult>),
    Ready(Box<Ready>),
}

enum Deferred {
    Command(Command),
    Scroll(i64),
}
impl Deferred {
    fn bytes(&self) -> usize {
        if let Self::Command(Command::InsertText { text, .. }) = self {
            text.len()
        } else {
            0
        }
    }
}

enum Prompt {
    Help { query: String, top: usize },
    Quit,
    SaveAs(String),
    ConfirmOverwrite(Arc<SourceStamp>),
    Recovery(String),
}

struct App {
    state: Option<State>,
    path: Option<PathBuf>,
    size: Size,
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
    running: bool,
}

impl App {
    fn new(path: Option<PathBuf>, size: Size) -> layout::Result<Self> {
        let path = path.map(std::path::absolute).transpose()?;
        let state = match &path {
            Some(path) if !matches!(fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound) => {
                State::Opening(Box::new(OpeningView::start(path.clone())?))
            }
            _ => State::Ready(Box::new(Ready::empty())),
        };
        Ok(Self {
            state: Some(state),
            path,
            size,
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
            running: true,
        })
    }

    fn state(&self) -> &State {
        self.state.as_ref().expect("active app state")
    }
    fn dirty(&self) -> bool {
        !self.deferred.is_empty()
            || match self.state() {
                State::Ready(ready) => ready.document.is_modified(),
                State::Opening(opening) => opening.dirty(),
                State::Handoff(_) => true,
            }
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
    ) -> layout::Result<Option<String>> {
        let version = ready.document.version();
        commands::execute(
            &mut ready.document,
            version,
            VIEW_ID,
            &mut ready.view.cursors,
            command,
        )?;
        // A failed reveal is presentation failure, not a failed transaction.
        // Never retry an already-applied edit.
        Ok(ready
            .view
            .reveal(ready.document.text(), size)
            .err()
            .map(|error| format!("Edit applied; cursor reveal failed: {error}")))
    }

    fn command(&mut self, command: Command) -> layout::Result<()> {
        if !self.deferred.is_empty() {
            self.defer(Deferred::Command(command));
            return Ok(());
        }
        let size = self.size;
        let (done, message) = match self.state.as_mut().unwrap() {
            State::Ready(ready) => (true, Self::ready_command(ready, command.clone(), size)?),
            State::Opening(opening) => (opening.command(&command, size)?, None),
            State::Handoff(_) => (false, None),
        };
        if !done {
            self.defer(Deferred::Command(command));
        } else {
            self.message = message.unwrap_or_default();
        }
        Ok(())
    }

    fn scroll(&mut self, delta: i64) -> layout::Result<()> {
        if !self.deferred.is_empty() || matches!(self.state(), State::Handoff(_)) {
            self.defer(Deferred::Scroll(delta));
            return Ok(());
        }
        match self.state.as_mut().unwrap() {
            State::Ready(ready) => ready.view.scroll(ready.document.text(), delta, self.size),
            State::Opening(opening) => {
                if let Err(error) = opening.scroll(delta) {
                    if error.downcast_ref::<edutor::text::TextError>().is_some_and(|e|
                        matches!(e, edutor::text::TextError::Io(io) if io.kind() == std::io::ErrorKind::WouldBlock)) {
                        self.defer(Deferred::Scroll(delta));
                    } else { return Err(error); }
                }
            }
            State::Handoff(_) => unreachable!(),
        }
        Ok(())
    }

    fn finish_deferred(&mut self) -> bool {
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
                Deferred::Command(command) => {
                    match Self::ready_command(ready, command.clone(), self.size) {
                        Ok(message) => {
                            if let Some(message) = message {
                                self.message = message;
                            }
                        }
                        Err(error) => {
                            // Retain action for explicit recovery; never continue
                            // later edits at a potentially incorrect cursor.
                            self.deferred_bytes += Deferred::Command(command.clone()).bytes();
                            self.deferred.push_front(Deferred::Command(command));
                            self.deferred_failed = true;
                            self.message =
                                format!("Deferred command failed: {error}. Ctrl+S recovery");
                            return true;
                        }
                    }
                }
                Deferred::Scroll(delta) => {
                    ready.view.scroll(ready.document.text(), delta, self.size)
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

    fn tick(&mut self) -> layout::Result<bool> {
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
                    self.finish_deferred();
                    changed = true;
                }
                Ok(Err(opening)) => {
                    self.state = Some(State::Opening(opening));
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
        changed |= self.finish_deferred();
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

    fn screen(&self, previous: &mut Screen) -> layout::Result<()> {
        let (rows, gutter, status) = match self.state() {
            State::Opening(opening) => {
                let (rows, gutter) = opening.rows(self.size)?;
                (Some(rows), gutter, opening.status())
            }
            State::Ready(ready) => {
                let text = ready.document.text();
                let pos = text.byte_position(ready.view.cursors.selections().primary().head)?;
                (
                    Some(ready.view.rows(text, self.size, Some(0))?),
                    self.size.gutter(text.line_count()),
                    format!(
                        "Classic | Ln {} / {} | byte {}",
                        pos.line.get() + 1,
                        text.line_count(),
                        pos.byte_column + 1
                    ),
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
        let name = self.path.as_ref().map_or_else(
            || "[New file]".to_owned(),
            |path| {
                path.file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned()
            },
        );
        let mark = if self.dirty() { " *" } else { "" };
        let name = layout::fit(&name, self.size.width.saturating_sub(mark.len() + 2));
        previous.title = format!(" {name}{mark}");
        let extra = if self.save.is_some() {
            "Saving…".to_owned()
        } else if self.export.is_some() {
            "Exporting recovery…".to_owned()
        } else if self.file_notice.is_empty() {
            self.message.clone()
        } else if self.message.is_empty() {
            self.file_notice.clone()
        } else {
            format!("{} | {}", self.file_notice, self.message)
        };
        previous.status = if extra.is_empty() {
            format!(" F1 Help | {status}")
        } else {
            format!(" F1 Help | {extra} | {status}")
        };
        previous.overlay = match &self.prompt {
            Some(Prompt::Help { query, top }) => Some(help_lines(query, *top, self.size)),
            Some(Prompt::Quit) => Some(vec![
                if self.orphaned {
                    "File removed; only local text remains".into()
                } else {
                    "Unsaved edits or queued input".into()
                },
                "s Save   y Discard   Esc Cancel".into(),
            ]),
            Some(Prompt::SaveAs(path)) => Some(vec![
                "Save As".into(),
                format!("Path: {path}"),
                "Enter Save   Tab current name   Esc Cancel".into(),
            ]),
            Some(Prompt::ConfirmOverwrite(stamp)) => Some(vec![
                "Replace existing file?".into(),
                stamp.path().display().to_string(),
                "y Replace   Esc Cancel".into(),
            ]),
            Some(Prompt::Recovery(path)) => Some(vec![
                "Export recovery to a new file".into(),
                format!("Path: {path}"),
                "Enter Export   Esc Cancel".into(),
            ]),
            None => None,
        };
        previous.suppress_cursor = matches!(self.state(), State::Handoff(_));
        Ok(())
    }

    fn quit(&mut self) {
        if matches!(self.state(), State::Handoff(_)) || self.export.is_some() || self.save.is_some()
        {
            self.message = "Wait for the background operation before quitting".into();
        } else if self.dirty() || self.orphaned {
            self.prompt = Some(Prompt::Quit);
        } else {
            self.running = false;
        }
    }

    fn request_save(&mut self, as_new: bool) -> layout::Result<()> {
        if self.save.is_some() || self.export.is_some() {
            return Err("Wait for the background save".into());
        }
        let State::Ready(ready) = self.state() else {
            if matches!(self.state(), State::Opening(o) if o.failure.is_some() && self.dirty()) {
                self.prompt = Some(Prompt::Recovery(String::new()));
                self.quit_after_save = false;
                return Ok(());
            }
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
            self.prompt = Some(Prompt::SaveAs(String::new()));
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
        if self.save.is_some() {
            return Err("Save already running".into());
        }
        let State::Ready(ready) = self.state.as_mut().unwrap() else {
            return Err("Wait for the document to finish opening".into());
        };
        let snapshot = ready.document.snapshot_for_save();
        self.discard_watch = self.watch.is_some(); // retain worker until it finishes; never adopt its stale output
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
            Prompt::Help { query, top } => match key.code {
                KeyCode::F(1) | KeyCode::Esc => self.prompt = None,
                KeyCode::Up => *top = top.saturating_sub(1),
                KeyCode::Down => *top = (*top + 1).min(help_max_top(query, self.size)),
                KeyCode::PageUp => {
                    *top = top.saturating_sub(terminal::overlay_capacity(self.size).max(1))
                }
                KeyCode::PageDown => {
                    *top = (*top + terminal::overlay_capacity(self.size))
                        .min(help_max_top(query, self.size))
                }
                KeyCode::Backspace => {
                    query.pop();
                    *top = 0;
                }
                KeyCode::Char(c)
                    if !c.is_control() && !key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    query.push(c);
                    *top = 0;
                }
                _ => {}
            },
            Prompt::Quit => match key.code {
                KeyCode::Char('y' | 'Y') if key.kind == KeyEventKind::Press => self.running = false,
                KeyCode::Char('s' | 'S') if key.kind == KeyEventKind::Press => {
                    self.prompt = None;
                    self.quit_after_save = true;
                    if let Err(error) = self.request_save(false) {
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
            Prompt::ConfirmOverwrite(stamp) => match key.code {
                KeyCode::Char('y' | 'Y') if key.kind == KeyEventKind::Press => {
                    let target = Target::Existing(stamp.clone());
                    self.prompt = None;
                    self.start_save(target)?;
                }
                KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                    self.prompt = None;
                    self.quit_after_save = false;
                }
                _ => {}
            },
            Prompt::SaveAs(path) | Prompt::Recovery(path) => match key.code {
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
                    let recovery = matches!(&self.prompt, Some(Prompt::Recovery(_)));
                    self.prompt = None;
                    if recovery {
                        self.export_copy(path)?;
                    } else if let Err(error) = self.choose_save_path(path) {
                        self.quit_after_save = false;
                        return Err(error);
                    }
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
        if let Some(prompt) = &mut self.prompt {
            if let Prompt::Help { query, top } = prompt {
                match event.kind {
                    MouseEventKind::ScrollUp => *top = top.saturating_sub(3),
                    MouseEventKind::ScrollDown => {
                        *top = (*top + 3).min(help_max_top(query, self.size))
                    }
                    _ => {}
                }
            }
            return Ok(());
        }
        if matches!(event.kind, MouseEventKind::Down(MouseButton::Left))
            && usize::from(event.row) == self.size.height.saturating_sub(1)
            && event.column <= 7
        {
            self.prompt = Some(Prompt::Help {
                query: String::new(),
                top: 0,
            });
            return Ok(());
        }
        match event.kind {
            MouseEventKind::ScrollUp => self.scroll(-3)?,
            MouseEventKind::ScrollDown => self.scroll(3)?,
            MouseEventKind::Up(MouseButton::Left) => self.dragging = false,
            MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Drag(MouseButton::Left) => {
                if matches!(self.state(), State::Handoff(_)) || !self.deferred.is_empty() {
                    self.message = "Wait for opening before selecting with the mouse".into();
                    return Ok(());
                }
                let Some(row_index) = usize::from(event.row).checked_sub(1) else {
                    return Ok(());
                };
                let Some(row) = screen.rows.get(row_index) else {
                    return Ok(());
                };
                let extend = matches!(event.kind, MouseEventKind::Drag(_)) && self.dragging
                    || event.modifiers.contains(KeyModifiers::SHIFT);
                let x = usize::from(event.column).saturating_sub(screen.gutter);
                let byte = row.hit(x);
                match self.state.as_mut().unwrap() {
                    State::Ready(ready) => {
                        ready.view.set_caret(ready.document.text(), byte, extend)?;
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

    fn event(&mut self, event: Event, screen: &Screen) -> layout::Result<()> {
        match event {
            Event::Resize(width, height) => {
                self.size = Size {
                    width: usize::from(width),
                    height: usize::from(height),
                };
                if let State::Ready(ready) = self.state.as_mut().unwrap() {
                    ready.view.reveal(ready.document.text(), self.size)?;
                }
            }
            Event::Key(key) => {
                if self.prompt_key(key)? {
                    return Ok(());
                }
                match input::key(key, self.size.rows(), self.newline) {
                    Some(Action::Command(command)) => self.command(command)?,
                    Some(Action::Quit) => self.quit(),
                    Some(Action::Help) => {
                        self.prompt = Some(Prompt::Help {
                            query: String::new(),
                            top: 0,
                        })
                    }
                    Some(Action::Save) => self.request_save(false)?,
                    Some(Action::SaveAs) => self.request_save(true)?,
                    None => {}
                }
            }
            Event::Paste(text) => match &mut self.prompt {
                Some(Prompt::SaveAs(path) | Prompt::Recovery(path)) => {
                    path.extend(text.chars().filter(|c| !c.is_control()))
                }
                Some(_) => {}
                None => {
                    if let Action::Command(command) = input::paste(text) {
                        self.command(command)?;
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
    }
}

const HELP: &[&str] = &[
    "Arrows, Home/End, PgUp/PgDn  Move",
    "Ctrl+Left/Right  Word; Ctrl+Home/End  Document",
    "Shift+movement / mouse drag  Select",
    "Ctrl+A  Select all; Esc  Deselect",
    "Type / Enter / Tab / Backspace / Delete  Edit",
    "Ctrl+Z / Ctrl+Y  Undo / Redo",
    "Mouse wheel  Scroll; left click  Move caret",
    "Ctrl+S  Save",
    "Ctrl+Shift+S / F2 (temporary)  Save As",
    "Ctrl+Q  Quit",
];

fn help_matches(query: &str) -> Vec<&'static str> {
    let query = query.to_lowercase();
    HELP.iter()
        .copied()
        .filter(|line| line.to_lowercase().contains(&query))
        .collect()
}
fn help_max_top(query: &str, size: Size) -> usize {
    help_matches(query)
        .len()
        .saturating_sub(terminal::overlay_capacity(size).saturating_sub(2).max(1))
}
fn help_lines(query: &str, top: usize, size: Size) -> Vec<String> {
    let matches = help_matches(query);
    let capacity = terminal::overlay_capacity(size).saturating_sub(2).max(1);
    let top = top.min(help_max_top(query, size));
    let mut lines = vec![format!("Edutor — Classic (preview) | Search: {query}")];
    lines.extend(
        matches
            .iter()
            .skip(top)
            .take(capacity)
            .map(|line| (*line).to_owned()),
    );
    if matches.is_empty() {
        lines.push("No matching commands".into());
    }
    lines.push("Type to filter   ↑↓ Scroll   Esc Close".into());
    lines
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
    view.top = view
        .top
        .min(text.line_count().saturating_sub(size.rows().max(1) as u64));
    // Keep the scroll location unless it is outside the new document.
    ready.document.reload_clean(text)?;
    ready.view = view;
    ready.source = Some(stamp);
    Ok(())
}

fn preferred_newline(text: &TextBuffer) -> layout::Result<&'static str> {
    let line = text.line_range(edutor::text::LineIndex::new(0))?;
    let end = line.end().get();
    if end >= 2
        && text.is_boundary(edutor::text::ByteOffset::new(end - 2))?
        && text.read(edutor::text::ByteRange::from_bytes(end - 2, end)?)? == "\r\n"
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
            Deferred::Command(Command::InsertText { text, .. }) => {
                writeln!(output, "insert {}", text.len())?;
                output.write_all(text.as_bytes())?;
                writeln!(output)?;
            }
            Deferred::Command(command) => writeln!(output, "{command:?}")?,
            Deferred::Scroll(delta) => writeln!(output, "scroll {delta}")?,
        }
    }
    Ok(())
}

pub(crate) fn run(path: Option<PathBuf>) -> layout::Result<()> {
    let mut terminal = Terminal::enter()?;
    let mut app = App::new(path, Terminal::size()?)?;
    let mut screen = Screen::default();
    let result: layout::Result<()> = (|| {
        let mut redraw = true;
        while app.running {
            redraw |= app.tick()?;
            if !app.running {
                break;
            }
            if redraw {
                if let Err(error) = app.screen(&mut screen) {
                    screen.rows.clear();
                    screen.status = format!("F1 Help | View unavailable: {error}");
                    screen.suppress_cursor = true;
                }
                terminal.draw(&screen, app.size)?;
                redraw = false;
            }
            let timeout = if matches!(app.state(), State::Ready(_))
                && app.export.is_none()
                && app.save.is_none()
                && app.watch.is_none()
                && (app.deferred.is_empty() || app.deferred_failed)
            {
                Duration::from_millis(100)
            } else {
                Duration::from_millis(5)
            };
            if event::poll(timeout)? {
                for index in 0..128 {
                    if index != 0 && !event::poll(Duration::from_millis(1))? {
                        break;
                    }
                    let event = event::read()?;
                    if redraw
                        && matches!(
                            event,
                            Event::Mouse(MouseEvent {
                                kind: MouseEventKind::Down(_) | MouseEventKind::Drag(_),
                                ..
                            })
                        )
                    {
                        if let Err(error) = app.screen(&mut screen) {
                            screen.rows.clear();
                            screen.status = format!("F1 Help | View unavailable: {error}");
                        }
                        terminal.draw(&screen, app.size)?;
                    }
                    if let Err(error) = app.event(event, &screen) {
                        app.message = error.to_string();
                    }
                    redraw = true;
                    if !app.running {
                        break;
                    }
                }
            }
        }
        Ok(())
    })();
    // In particular, never remain in raw mode while waiting for disk workers.
    drop(terminal);
    app.shutdown();
    result
}
