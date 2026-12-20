//! Multi-buffer coordination. Buffers own their document, viewport, pending
//! opening, save and watch lifecycles; profile and command dispatch are global.
use super::{
    Buffer, Prompt, help,
    input::{Action, Input, Mode, Profile, normalized},
    layout::{self, Size},
    palette::{Id, Invocation, Outcome, Palette, Value},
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
    keymap_file: super::keymap_file::KeymapFile,
    keymap_error: String,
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
            keymap_file: super::keymap_file::KeymapFile::new(),
            keymap_error: String::new(),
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
        if let Some(result) = editor.keymap_file.initial() {
            editor.apply_keymap(result);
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
    fn apply_keymap(
        &mut self,
        result: Result<edutor::interaction::keymap::Keymap, String>,
    ) -> bool {
        match result {
            Ok(keymap) => {
                let recovered = !self.keymap_error.is_empty();
                self.keymap_error.clear();
                if self.input.keymap == keymap {
                    return recovered;
                }
                self.input.keymap = keymap;
                self.input.reset_sequence();
                self.prefix.clear();
                self.hint_visible = false;
                for buffer in &mut self.buffers {
                    if let Some(Prompt::Help(help)) = &mut buffer.prompt {
                        help.set_keymap(&self.input.keymap);
                    }
                }
                self.buffer_mut().message = "Keymaps updated".into();
                true
            }
            Err(error) => {
                self.keymap_error = error;
                true
            }
        }
    }
    fn tick(&mut self) -> layout::Result<bool> {
        let mut changed = false;
        if let Some(result) = self.keymap_file.tick() {
            changed |= self.apply_keymap(result);
        }
        for buf in &mut self.buffers {
            changed |= buf.tick()?;
        }
        let outcome = if let Some(palette) = &mut self.palette {
            let (redraw, outcome) = palette.tick();
            changed |= redraw;
            outcome
        } else if let Some(Prompt::SaveAs(palette)) = &mut self.buffer_mut().prompt {
            let (redraw, outcome) = palette.tick();
            changed |= redraw;
            outcome
        } else {
            Outcome::Stay
        };
        if !matches!(outcome, Outcome::Stay) {
            if let Err(error) = self.palette_outcome(outcome) {
                self.buffer_mut().message = error.to_string();
            }
            changed = true;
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
        self.buffers[self.active].screen(screen, &self.input, &self.prefix, &self.keymap_error)?;
        screen.tabs = self.tabs();
        if let Some(events) = &self.key_events {
            let mut rows = vec!["Terminal input test | Esc closes".to_owned()];
            rows.push("Press a shortcut; text and commands are not executed.".into());
            let capacity = super::terminal::overlay_capacity(self.size).saturating_sub(3);
            rows.extend(
                events
                    .iter()
                    .skip(events.len().saturating_sub(capacity))
                    .cloned(),
            );
            screen.overlay = Some(rows);
        } else if let Some(query) = &self.palette {
            screen.overlay = Some(query.lines(self.size).into_lines(&mut screen.overlay_spans));
            screen.overlay_input = Some((0, query.label().len()));
            screen.overlay_accent = query.accent();
            screen.overlay_caret = Some(query.caret());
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
                self.buffer_mut().prompt = Some(Prompt::Help(
                    help::Help::default().with_keymap(&self.input.keymap),
                ));
            }
            Action::Save => self.buffer_mut().request_save(false)?,
            Action::SaveAs => self.buffer_mut().request_save(true)?,
            Action::New => self.open(None)?,
            Action::Buffer(d) => self.cycle(d),
            Action::Palette => self.palette = Some(Palette::default()),
            Action::GoToLine => self.palette = Some(Palette::arguments(Id::Goto)),
            Action::Notice(msg) => self.buffer_mut().message = msg.into(),
        }
        Ok(())
    }
    fn run_help(&mut self, run: help::Run, count: Option<u32>) -> layout::Result<()> {
        self.input.reset_sequence();
        match run {
            help::Run::OpenPalette => self.dispatch(Action::Palette)?,
            help::Run::Profile => self.input.cycle(),
            help::Run::Palette(id, arguments) => {
                if !arguments && let Some(invocation) = super::palette::invocation(id) {
                    self.palette_execute(invocation)?;
                } else {
                    self.palette = Some(Palette::arguments(id));
                }
            }
            help::Run::Visual(_) if self.input.mode != Mode::Visual => {
                self.buffer_mut().message = "Select text in Visual mode first".into();
            }
            help::Run::Binding(id) => {
                let binding =
                    edutor::interaction::bindings::by_id(id).expect("registered operation");
                let sequence = self
                    .input
                    .keymap
                    .key(self.input.profile, binding)
                    .to_owned();
                let newline = self.buffer().newline;
                if let Some(action) =
                    self.input
                        .run_help(&sequence, count, self.size.rows(), newline)
                {
                    self.dispatch(action)?;
                }
            }
            help::Run::Keys(sequence) | help::Run::Visual(sequence) => {
                let newline = self.buffer().newline;
                if let Some(action) =
                    self.input
                        .run_help(sequence, count, self.size.rows(), newline)
                {
                    self.dispatch(action)?;
                }
            }
        }
        Ok(())
    }
    fn palette_outcome(&mut self, outcome: Outcome) -> layout::Result<()> {
        if matches!(outcome, Outcome::Stay) {
            return Ok(());
        }
        let save_prompt = matches!(self.buffer().prompt, Some(Prompt::SaveAs(_)));
        self.palette = None;
        if save_prompt {
            self.buffer_mut().prompt = None;
        }
        match outcome {
            Outcome::Cancel => {
                if save_prompt {
                    self.buffer_mut().quit_after_save = false;
                }
            }
            Outcome::Run(command) => {
                if let Err(error) = self.palette_execute(command) {
                    if save_prompt {
                        self.buffer_mut().quit_after_save = false;
                    }
                    return Err(error);
                }
            }
            Outcome::Stay => unreachable!(),
        }
        self.advance_exit();
        Ok(())
    }

    fn palette_execute(&mut self, command: Invocation) -> layout::Result<()> {
        use edutor::commands::{Motion, SelectionBehavior};
        match (command.id, command.value) {
            (Id::Save, Value::None) => self.dispatch(Action::Save)?,
            (Id::Save, Value::Path(path)) => {
                if !self.target_available(&path) {
                    return Err("Target already open in another buffer".into());
                }
                self.buffer_mut().choose_save_path(path)?;
            }
            (Id::SaveClose, _) => self.begin_exit(true, true),
            (Id::SaveQuit, _) => self.begin_exit(false, true),
            (Id::Goto, Value::Number(line)) => self.dispatch(Action::Command(Command::Move {
                motion: Motion::GoToLine(line - 1),
                behavior: SelectionBehavior::Move,
                count: 1,
            }))?,
            (Id::FirstNonblank, _) => self.dispatch(Action::Command(Command::Move {
                motion: Motion::FirstNonWhitespace,
                behavior: SelectionBehavior::Move,
                count: 1,
            }))?,
            (
                id @ (Id::SelectLines | Id::DeleteLines | Id::Up | Id::Down),
                Value::Number(count),
            ) => {
                let count = u32::try_from(count)?;
                let operation = match id {
                    Id::SelectLines => Command::SelectLines {
                        direction: Direction::Forward,
                        count,
                    },
                    Id::Up | Id::Down => Command::Move {
                        motion: Motion::LineStartRelative(if id == Id::Up {
                            Direction::Backward
                        } else {
                            Direction::Forward
                        }),
                        behavior: SelectionBehavior::MoveFromActive,
                        count,
                    },
                    _ => Command::DeleteLines { count },
                };
                self.dispatch(Action::Command(operation))?;
            }
            (Id::Shortcuts, _) => {
                self.buffer_mut().prompt = Some(Prompt::Help(
                    help::Help::full().with_keymap(&self.input.keymap),
                ));
            }
            (Id::Keys, _) => {
                self.input.reset_sequence();
                self.key_events = Some(VecDeque::new());
            }
            (Id::ForceClose, _) => self.force_exit(true),
            (Id::ForceQuit, _) => self.force_exit(false),
            (Id::Close, _) => self.dispatch(Action::Close)?,
            (Id::Quit, _) => self.dispatch(Action::Quit)?,
            (Id::New, _) => self.dispatch(Action::New)?,
            (Id::Open, Value::Path(path)) => self.open(Some(path))?,
            (Id::Open, Value::Paths(paths)) => {
                for path in paths { self.open(Some(path))?; }
            }
            (Id::Next, _) => self.dispatch(Action::Buffer(Direction::Forward))?,
            (Id::Previous, _) => self.dispatch(Action::Buffer(Direction::Backward))?,
            (Id::Profile, Value::Choice(name)) => {
                let p = match name.as_str() {
                    "classic" => Profile::Classic,
                    "edusel" => Profile::EduSel,
                    "vim" => Profile::Vim,
                    _ => unreachable!("validated palette choice"),
                };
                self.input.set_profile(p);
            }
            (Id::Hints, value) => {
                self.hints = match value {
                    Value::Choice(v) => v == "on",
                    _ => !self.hints,
                };
                self.buffer_mut().message =
                    format!("Hints {}", if self.hints { "on" } else { "off" });
            }
            _ => return Err("Invalid command argument".into()),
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
        let logical_key = match event {
            Event::Key(key) => Some(normalized(key)),
            _ => None,
        };
        if let (Event::Key(key), Some(logical)) = (&event, logical_key) {
            let allow_hint = self.buffer().prompt.is_none()
                && self.palette.is_none()
                && self.pending_exit.is_none();
            if self.input.observe_key(logical, allow_hint) {
                return Ok(());
            }
            if matches!(&self.buffer().prompt, Some(Prompt::Help(h)) if !h.choosing())
                && key.kind == KeyEventKind::Press
                && (key.code == KeyCode::Char(':')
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
            if matches!(&self.buffer().prompt, Some(Prompt::Help(h)) if !h.choosing())
                && self.input.recognizes_control(logical)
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
            if let Event::Mouse(mouse) = &event
                && matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
                && let Some((x, y, width, height)) = super::terminal::overlay_bounds(screen, self.size)
                && (x..x + width).contains(&usize::from(mouse.column))
                && (y..y + height).contains(&usize::from(mouse.row))
            {
                palette.click(usize::from(mouse.row) - y, self.size, mouse.modifiers);
                return Ok(());
            }
            let outcome = palette.event(event);
            self.palette_outcome(outcome)?;
            return Ok(());
        }
        if let Some(Prompt::SaveAs(palette)) = &mut self.buffer_mut().prompt {
            let outcome = palette.event(event);
            self.palette_outcome(outcome)?;
            return Ok(());
        }
        if let Event::Key(key) = event
            && key.kind == KeyEventKind::Press
            && key.code == KeyCode::F(4)
            && (self.buffer().prompt.is_none()
                || matches!(self.buffer().prompt, Some(Prompt::Help(_))))
            && self.pending_exit.is_none()
        {
            self.input.cycle();
            if let Some(Prompt::Help(help)) = &mut self.buffer_mut().prompt {
                help.reset_selection();
            }
            return Ok(());
        }
        let profile = self.input.profile;
        let size = self.size;
        if let Some(Prompt::Help(help)) = &mut self.buffer_mut().prompt {
            match help.event(event, profile, size) {
                help::Outcome::Stay => {}
                help::Outcome::Close => self.buffer_mut().prompt = None,
                help::Outcome::Run(run, count) => {
                    self.buffer_mut().prompt = None;
                    self.run_help(run, count)?;
                }
            }
            return Ok(());
        }
        if self.buffer().prompt.is_some() {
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
            Event::Key(_) => {
                let newline = self.buffer().newline;
                if let Some(action) =
                    self.input
                        .key(logical_key.expect("key event"), self.size.rows(), newline)
                {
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
            let loading = editor.palette.as_ref().is_some_and(Palette::loading)
                || matches!(&editor.buffer().prompt, Some(Prompt::SaveAs(p)) if p.loading());
            let timeout = if !loading
                && editor.buffers.iter().all(Buffer::idle)
                && editor.prefix.is_empty()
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
