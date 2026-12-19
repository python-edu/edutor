//! Multi-buffer coordination. Buffers own their document, viewport, pending
//! opening, save and watch lifecycles; profile and command dispatch are global.
use super::{
    Buffer, Prompt, help,
    input::{Action, Input, Mode, Profile},
    layout::{self, Size},
    palette::Palette,
    terminal::{Screen, Tab, Terminal},
};
use crossterm::event::{
    self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use edutor::{
    commands::{Command, Direction},
    document::DocumentId,
};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use unicode_width::UnicodeWidthStr;

enum PendingExit {
    Close,
    Quit {
        remaining: VecDeque<usize>,
        save: bool,
    },
}

struct Editor {
    buffers: Vec<Buffer>,
    active: usize,
    next_id: u64,
    size: Size,
    input: Input,
    palette: Option<Palette>,
    key_events: Option<VecDeque<String>>,
    pending_exit: Option<PendingExit>,
    cleanup: Vec<thread::JoinHandle<()>>,
    running: bool,
    prefix: String,
    prefix_at: Instant,
    hint_visible: bool,
    hints: bool,
    screen_buffer: usize,
}
fn same_path(a: &Path, b: &Path) -> bool {
    if a == b
        || std::path::absolute(a)
            .ok()
            .zip(std::path::absolute(b).ok())
            .is_some_and(|(a, b)| a == b)
        || std::fs::canonicalize(a)
            .ok()
            .zip(std::fs::canonicalize(b).ok())
            .is_some_and(|(a, b)| a == b)
    {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let Some((a, b)) = std::fs::metadata(a).ok().zip(std::fs::metadata(b).ok()) {
            return a.dev() == b.dev() && a.ino() == b.ino();
        }
    }
    false
}
impl Editor {
    fn new(paths: Vec<PathBuf>, size: Size) -> layout::Result<Self> {
        let mut editor = Self {
            buffers: Vec::new(),
            active: 0,
            next_id: 1,
            size,
            input: Input::default(),
            palette: None,
            key_events: None,
            pending_exit: None,
            cleanup: Vec::new(),
            running: true,
            prefix: String::new(),
            prefix_at: Instant::now(),
            hint_visible: false,
            hints: true,
            screen_buffer: usize::MAX,
        };
        if paths.is_empty() {
            editor.open(None)?;
        } else {
            for path in paths {
                editor.open(Some(path))?;
            }
            editor.active = 0;
        }
        Ok(editor)
    }
    fn open(&mut self, path: Option<PathBuf>) -> layout::Result<()> {
        if let Some(path) = &path
            && let Some(index) = self
                .buffers
                .iter()
                .position(|b| b.path.as_ref().is_some_and(|p| same_path(p, path)))
        {
            self.switch(index);
            return Ok(());
        }
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or("document identity exhausted")?;
        self.buffers
            .push(Buffer::new(path, self.size, DocumentId(id))?);
        self.switch(self.buffers.len() - 1);
        Ok(())
    }
    fn buffer(&self) -> &Buffer {
        &self.buffers[self.active]
    }
    fn buffer_mut(&mut self) -> &mut Buffer {
        &mut self.buffers[self.active]
    }
    fn switch(&mut self, index: usize) {
        if index >= self.buffers.len() {
            return;
        }
        self.active = index;
        self.input.reset_sequence();
        if self.input.profile != Profile::Classic {
            self.input.mode = Mode::Normal;
        }
        self.screen_buffer = usize::MAX;
    }
    fn cycle(&mut self, direction: Direction) {
        let n = self.buffers.len();
        self.switch(if direction == Direction::Forward {
            (self.active + 1) % n
        } else {
            (self.active + n - 1) % n
        });
    }
    fn target_available(&self, path: &Path) -> bool {
        !self
            .buffers
            .iter()
            .enumerate()
            .any(|(i, b)| i != self.active && b.path.as_ref().is_some_and(|p| same_path(p, path)))
    }
    fn finish_buffer(&mut self, save: bool) {
        if save {
            let buffer = self.buffer_mut();
            buffer.quit_after_save = true;
            if let Err(error) = buffer.request_save(false) {
                buffer.quit_after_save = false;
                buffer.message = error.to_string();
            }
        } else {
            self.buffer_mut().quit();
        }
    }
    fn begin_exit(&mut self, close: bool, save: bool) {
        if close && self.buffers.len() > 1 {
            if self.buffer().busy() {
                self.buffer_mut().message =
                    "Wait for the background operation before closing".into();
                return;
            }
            self.pending_exit = Some(PendingExit::Close);
            self.finish_buffer(save);
            self.advance_exit();
            return;
        }
        if self.buffers.iter().any(Buffer::busy) {
            self.buffer_mut().message = "Wait for background operations before quitting".into();
            return;
        }
        let mut dirty: VecDeque<_> = (0..self.buffers.len())
            .map(|n| (self.active + n) % self.buffers.len())
            .filter(|&i| close && save || self.buffers[i].needs_decision())
            .collect();
        if let Some(index) = dirty.pop_front() {
            self.switch(index);
            self.pending_exit = Some(PendingExit::Quit {
                remaining: dirty,
                save,
            });
            self.finish_buffer(save);
            self.advance_exit();
        } else {
            self.running = false;
        }
    }
    /// Force is explicit, never inferred from a search result; do not interrupt a save.
    fn force_exit(&mut self, close: bool) {
        if close && self.buffers.len() > 1 {
            if self.buffer().busy() {
                self.buffer_mut().message = "Wait for background operations before closing".into();
                return;
            }
            self.pending_exit = Some(PendingExit::Close);
            self.buffer_mut().running = false;
            self.advance_exit();
        } else if self.buffers.iter().any(Buffer::busy) {
            self.buffer_mut().message = "Wait for background operations before quitting".into();
        } else {
            self.running = false;
        }
    }
    fn advance_exit(&mut self) {
        if self.pending_exit.is_none() {
            return;
        }
        if self.buffer().running {
            if self.buffer().prompt.is_none() && !self.buffer().quit_after_save {
                self.pending_exit = None; // Escape or failed Save; retain all buffers
            }
            return;
        }
        match self.pending_exit.take().unwrap() {
            PendingExit::Close => {
                let old = self.buffers.remove(self.active);
                self.cleanup.push(thread::spawn(move || old.shutdown()));
                self.switch(self.active.min(self.buffers.len() - 1));
            }
            PendingExit::Quit {
                mut remaining,
                save,
            } => {
                self.buffer_mut().running = true;
                self.buffer_mut().prompt = None;
                if let Some(index) = remaining.pop_front() {
                    self.switch(index);
                    self.pending_exit = Some(PendingExit::Quit { remaining, save });
                    self.finish_buffer(save);
                } else {
                    self.running = false;
                }
            }
        }
    }
    fn tick(&mut self) -> layout::Result<bool> {
        let mut changed = false;
        for buf in &mut self.buffers {
            changed |= buf.tick()?;
        }
        self.advance_exit();
        let pending = self.input.pending();
        if self.prefix != pending {
            self.prefix = pending;
            self.prefix_at = Instant::now();
            self.hint_visible = false;
            changed = true;
        }
        let visible = self.hints
            && !self.input.continuations().is_empty()
            && self.prefix_at.elapsed() >= Duration::from_millis(250);
        if visible != self.hint_visible {
            self.hint_visible = visible;
            changed = true;
        }
        Ok(changed)
    }
    fn tabs(&self) -> Vec<Tab> {
        let n = self.buffers.len();
        let available = self.size.width.saturating_sub(1);
        if available == 0 {
            return Vec::new();
        }
        // Keep the active buffer visible, even when many names overflow.
        let visible = n.min((available / 8).max(1));
        let start = self.active.saturating_sub(visible - 1).min(n - visible);
        let mut tabs = Vec::new();
        let mut x = 0;
        for (index, b) in self.buffers.iter().enumerate().skip(start).take(visible) {
            let limit = (available - x) / (start + visible - index);
            let mark = if b.dirty() { " *" } else { "" };
            let name = layout::fit(&b.name(), limit.saturating_sub(3 + mark.len()));
            let text = layout::fit(&format!(" {name}{mark}  "), limit);
            if text.is_empty() {
                break;
            }
            let width = UnicodeWidthStr::width(text.as_str());
            tabs.push(Tab {
                index,
                x,
                text,
                active: index == self.active,
            });
            x += width;
        }
        tabs
    }
    fn screen(&mut self, screen: &mut Screen) -> layout::Result<()> {
        if self.screen_buffer != self.active {
            screen.rows.clear();
            screen.gutter = 0;
            self.screen_buffer = self.active;
        }
        self.buffers[self.active].screen(screen, &self.input)?;
        screen.tabs = self.tabs();
        if !self.prefix.is_empty() {
            screen.status = format!("{}    {}", screen.status, self.prefix);
        }
        if let Some(events) = &self.key_events {
            let mut rows = vec!["Terminal input test | Esc closes".to_owned()];
            rows.push("Press a shortcut; text and commands are not executed.".into());
            let capacity = help::capacity(self.size).saturating_sub(1);
            rows.extend(
                events
                    .iter()
                    .skip(events.len().saturating_sub(capacity))
                    .cloned(),
            );
            screen.overlay = Some(rows);
        } else if let Some(query) = &self.palette {
            screen.overlay = Some(query.lines(self.size));
            screen.overlay_input = Some((0, "Command: ".len()));
        } else if screen.overlay.is_none() && self.hint_visible {
            screen.overlay = Some(help::prefix(
                &self.prefix,
                self.input.continuations(),
                self.size,
            ));
        }
        Ok(())
    }
    fn dispatch(&mut self, action: Action) -> layout::Result<()> {
        match action {
            Action::Command(command) => {
                let inclusive =
                    self.input.mode != Mode::Insert && self.input.profile != Profile::Classic;
                self.buffer_mut().set_cursor_policy(inclusive);
                self.buffer_mut().command(command)?;
            }
            Action::Quit => self.begin_exit(false, false),
            Action::Close => self.begin_exit(true, false),
            Action::Help => {
                self.buffer_mut().prompt = Some(Prompt::Help {
                    query: String::new(),
                    top: 0,
                });
            }
            Action::Save => self.buffer_mut().request_save(false)?,
            Action::SaveAs => self.buffer_mut().request_save(true)?,
            Action::New => self.open(None)?,
            Action::Buffer(d) => self.cycle(d),
            Action::Palette => self.palette = Some(Palette::default()),
            Action::GoToLine => self.palette = Some(Palette::with_input("goto ")),
            Action::Notice(msg) => self.buffer_mut().message = msg.into(),
        }
        Ok(())
    }
    fn palette_execute(&mut self, command: String) -> layout::Result<()> {
        if command == "w " {
            return self.dispatch(Action::SaveAs);
        }
        let command = command.trim();
        let (name, arg) = command
            .split_once(' ')
            .map_or((command, ""), |(a, b)| (a, b.trim()));
        match name {
            "w" if arg.is_empty() => self.dispatch(Action::Save)?,
            "w" if !arg.is_empty() => {
                let path = PathBuf::from(arg);
                if !self.target_available(&path) {
                    return Err("Target already open in another buffer".into());
                }
                self.buffer_mut().choose_save_path(path)?;
            }
            "wq" if arg.is_empty() => self.begin_exit(true, true),
            "wqa" if arg.is_empty() => self.begin_exit(false, true),
            "goto" => {
                let line = arg
                    .parse::<u64>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or("Enter a positive line number")?;
                self.dispatch(Action::Command(Command::Move {
                    motion: edutor::commands::Motion::GoToLine(line - 1),
                    behavior: edutor::commands::SelectionBehavior::Move,
                    count: 1,
                }))?;
            }
            "first-nonblank" if arg.is_empty() => {
                self.dispatch(Action::Command(Command::Move {
                    motion: edutor::commands::Motion::FirstNonWhitespace,
                    behavior: edutor::commands::SelectionBehavior::Move,
                    count: 1,
                }))?
            }
            "select-lines" | "delete-lines" | "move-up" | "move-down" => {
                let count = if arg.is_empty() {
                    1
                } else {
                    arg.parse::<u32>()
                        .ok()
                        .filter(|n| (1..=100_000).contains(n))
                        .ok_or("Count must be an integer from 1 to 100000")?
                };
                let operation = match name {
                    "select-lines" => Command::SelectLines {
                        direction: Direction::Forward,
                        count,
                    },
                    "move-up" | "move-down" => Command::Move {
                        motion: edutor::commands::Motion::LineStartRelative(if name == "move-up" {
                            Direction::Backward
                        } else {
                            Direction::Forward
                        }),
                        behavior: edutor::commands::SelectionBehavior::MoveFromActive,
                        count,
                    },
                    _ => Command::DeleteLines { count },
                };
                self.dispatch(Action::Command(operation))?;
            }
            "keys" if arg.is_empty() => {
                self.input.reset_sequence();
                self.key_events = Some(VecDeque::new());
            }
            "q!" if arg.is_empty() => self.force_exit(true),
            "qa!" if arg.is_empty() => self.force_exit(false),
            "q" | "bd" if arg.is_empty() => self.dispatch(Action::Close)?,
            "qa" if arg.is_empty() => self.dispatch(Action::Quit)?,
            "new" | "enew" => self.dispatch(Action::New)?,
            "o" | "e" if !arg.is_empty() => self.open(Some(PathBuf::from(arg)))?,
            "bn" | "bnext" => self.dispatch(Action::Buffer(Direction::Forward))?,
            "bp" | "bprevious" => self.dispatch(Action::Buffer(Direction::Backward))?,
            "profile" => {
                let p = match arg.to_ascii_lowercase().as_str() {
                    "classic" => Profile::Classic,
                    "edusel" | "select" | "helix2" => Profile::EduSel,
                    "vim" => Profile::Vim,
                    _ => return Err("profile classic | edusel | vim".into()),
                };
                self.input.set_profile(p);
            }
            "hints" => {
                self.hints = match arg {
                    "on" => true,
                    "off" => false,
                    "" => !self.hints,
                    _ => return Err("hints on | off".into()),
                };
                self.buffer_mut().message =
                    format!("Hints {}", if self.hints { "on" } else { "off" });
            }
            "" => {}
            _ => return Err("Unknown or not yet implemented command".into()),
        }
        Ok(())
    }
    fn event(&mut self, event: Event, screen: &Screen) -> layout::Result<()> {
        // Observe decoded terminal events without dispatching shortcuts or
        // inserting pasted content. Never expose the contents of the clipboard.
        if self.key_events.is_some() && !matches!(event, Event::Resize(..)) {
            if matches!(event, Event::Key(key) if key.code == KeyCode::Esc && key.kind == KeyEventKind::Press)
            {
                self.key_events = None;
                self.input.reset_sequence();
            } else {
                let description = match event {
                    Event::Key(key) => Some(format!(
                        "{:?}: {:?} {:?}",
                        key.kind, key.code, key.modifiers
                    )),
                    Event::Paste(text) => {
                        Some(format!("Paste: {} bytes (not inserted)", text.len()))
                    }
                    _ => None,
                };
                if let Some(description) = description {
                    let events = self.key_events.as_mut().unwrap();
                    if events.len() == 8 {
                        events.pop_front();
                    }
                    events.push_back(description);
                }
            }
            return Ok(());
        }
        if matches!(event, Event::FocusLost) {
            self.input.reset_sequence();
            return Ok(());
        }
        // Non-key editing or a new caret location cancels a pending count
        // or chord instead of silently applying it to a later command.
        if matches!(
            &event,
            Event::Paste(_)
                | Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(_),
                    ..
                })
        ) {
            self.input.reset_sequence();
        }
        if let Event::Key(key) = event {
            let allow_hint = self.buffer().prompt.is_none()
                && self.palette.is_none()
                && self.pending_exit.is_none();
            if self.input.observe_key(key, allow_hint) {
                return Ok(());
            }
            if matches!(self.buffer().prompt, Some(Prompt::Help { .. }))
                && self.input.profile == Profile::Classic
                && key.kind == KeyEventKind::Press
                && (key.code == KeyCode::F(3)
                    || key.code == KeyCode::Char(':')
                        && !key.modifiers.intersects(
                            KeyModifiers::ALT
                                | KeyModifiers::SUPER
                                | KeyModifiers::META
                                | KeyModifiers::HYPER,
                        ))
            {
                // In help only, a bare colon is a safe fallback for terminals
                // which drop the Control modifier of a shifted colon.
                self.buffer_mut().prompt = None;
                self.input.reset_sequence();
                self.dispatch(Action::Palette)?;
                return Ok(());
            }
            if matches!(self.buffer().prompt, Some(Prompt::Help { .. }))
                && self.input.recognizes_control(key)
            {
                self.buffer_mut().prompt = None;
                self.input.reset_sequence();
                // Fall through to the ordinary key dispatcher; never duplicate
                // commands in the help implementation.
            }
        }
        if let Event::Resize(w, h) = event {
            self.size = Size {
                width: usize::from(w),
                height: usize::from(h),
            };
            for b in &mut self.buffers {
                b.event(Event::Resize(w, h), screen, &self.input)?;
            }
            return Ok(());
        }
        if let Some(palette) = &mut self.palette {
            let mut edited = false;
            match event {
                Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                    KeyCode::Esc => self.palette = None,
                    KeyCode::Backspace => {
                        palette.edit(|input| {
                            input.pop();
                        });
                        edited = true;
                    }
                    KeyCode::Enter => {
                        let cmd = self.palette.take().unwrap().input;
                        self.palette_execute(cmd)?;
                    }
                    KeyCode::Tab
                        if palette.save_as_tab()
                            && !key.modifiers.contains(KeyModifiers::SHIFT) =>
                    {
                        self.palette = None;
                        self.dispatch(Action::SaveAs)?;
                    }
                    KeyCode::Tab | KeyCode::BackTab => palette.complete(
                        key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT),
                    ),
                    KeyCode::Char(c)
                        if !c.is_control() && !key.modifiers.contains(KeyModifiers::CONTROL) =>
                    {
                        palette.edit(|input| input.push(c));
                        edited = true;
                    }
                    _ => {}
                },
                Event::Paste(text) => {
                    palette.edit(|input| input.extend(text.chars().filter(|c| !c.is_control())));
                    edited = true;
                }
                _ => {}
            }
            if edited
                && let Some(path) = self
                    .palette
                    .as_ref()
                    .and_then(|p| p.input.strip_prefix("w "))
            {
                let path = path.to_owned();
                self.palette = None;
                self.dispatch(Action::SaveAs)?;
                if let Some(Prompt::SaveAs(value)) = &mut self.buffer_mut().prompt {
                    *value = path;
                }
            }
            return Ok(());
        }
        if let Event::Key(key) = event
            && key.kind == KeyEventKind::Press
            && key.code == KeyCode::F(4)
            && (self.buffer().prompt.is_none()
                || matches!(self.buffer().prompt, Some(Prompt::Help { .. })))
            && self.pending_exit.is_none()
        {
            self.input.cycle();
            if let Some(Prompt::Help { top, .. }) = &mut self.buffer_mut().prompt {
                *top = 0;
            }
            return Ok(());
        }
        if self.buffer().prompt.is_some() {
            if let Event::Key(key) = event
                && key.code == KeyCode::Enter
                && key.kind != KeyEventKind::Release
                && let Some(Prompt::SaveAs(path)) = &self.buffer().prompt
                && !path.is_empty()
                && !self.target_available(Path::new(path))
            {
                return Err("Target already open in another buffer".into());
            }
            let active = self.active;
            self.buffers[active].event(event, screen, &self.input)?;
            self.advance_exit();
            return Ok(());
        }
        if self.pending_exit.is_some() {
            return Ok(());
        }
        if let Event::Mouse(mouse) = event
            && mouse.row == 0
            && matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
        {
            if let Some(tab) = screen.tabs.iter().find(|t| {
                usize::from(mouse.column) >= t.x && usize::from(mouse.column) < t.x + t.width()
            }) {
                self.switch(tab.index);
            }
            return Ok(());
        }
        match event {
            Event::Key(key) => {
                let newline = self.buffer().newline;
                if let Some(action) = self.input.key(key, self.size.rows(), newline) {
                    self.dispatch(action)?;
                }
            }
            other => {
                let active = self.active;
                self.buffers[active].event(other, screen, &self.input)?;
            }
        }
        Ok(())
    }
    fn shutdown(self) {
        // Restore terminal before waiting on any background cleanup.
        for b in self.buffers {
            b.shutdown();
        }
        for handle in self.cleanup {
            let _ = handle.join();
        }
    }
}
pub(crate) fn run(paths: Vec<PathBuf>) -> layout::Result<()> {
    let mut terminal = Terminal::enter()?;
    let mut editor = Editor::new(paths, Terminal::size()?)?;
    let mut screen = Screen::default();
    let result: layout::Result<()> = (|| {
        let mut redraw = true;
        while editor.running {
            redraw |= editor.tick()?;
            if !editor.running {
                break;
            }
            if redraw {
                if let Err(error) = editor.screen(&mut screen) {
                    screen.rows.clear();
                    screen.status = format!("F1 Help    View unavailable: {error}");
                    screen.mode_span = None;
                    screen.suppress_cursor = true;
                }
                terminal.draw(&screen, editor.size)?;
                redraw = false;
            }
            let timeout = if editor.buffers.iter().all(Buffer::idle) && editor.prefix.is_empty() {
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
                        editor.screen(&mut screen)?;
                        terminal.draw(&screen, editor.size)?;
                    }
                    if let Err(error) = editor.event(event, &screen) {
                        editor.buffer_mut().message = error.to_string();
                    }
                    redraw = true;
                    if !editor.running {
                        break;
                    }
                }
            }
        }
        Ok(())
    })();
    drop(terminal);
    editor.shutdown();
    result
}
