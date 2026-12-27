//! Multi-buffer coordination. Buffers own their document, viewport, pending
//! opening, save and watch lifecycles; profile and command dispatch are global.
use super::{
    Buffer, Prompt,
    clipboard::Clipboard,
    config_file::ConfigFile,
    frame::{Home, HomeItem, Screen, Tab, overlay_capacity, overlay_geometry},
    help, history, preview, text_search, State,
    input::{Action, Input, Mode, Profile},
    layout::{self, Size},
    palette::{Id, Invocation, Outcome, Palette, Value},
};
use crate::interaction::clipboard::ClipboardOp;
use crate::presentation::theme::ThemeName;
use crate::interaction::settings::{Change as SettingChange, Numbers, Ruler, ScrollOff, Snapshot, WrapPolicy};
use crate::interaction::events::{
    Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crate::{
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

pub struct Editor {
    buffers: Vec<Buffer>,
    active: usize,
    next_id: u64,
    size: Size,
    input: Input,
    keymap_file: ConfigFile<crate::interaction::keymap::Keymap>,
    config_file: ConfigFile<Snapshot>,
    config_error: String,
    keymap_error: String,
    clipboard: Clipboard,
    history_picker: Option<history::Picker>,
    palette: Option<Palette>,
    help: Option<help::Help>,
    empty_message: String,
    home_focus: usize,
    key_events: Option<VecDeque<String>>,
    pending_exit: Option<PendingExit>,
    cleanup: Vec<thread::JoinHandle<()>>,
    running: bool,
    prefix: String,
    prefix_at: Instant,
    hint_visible: bool,
    hints: bool,
    numbers: Numbers,
    scrolloff: ScrollOff,
    wrap: WrapPolicy,
    wrap_width: u16,
    ruler: Ruler,
    theme: ThemeName,
    screen_buffer: usize,
    clock: super::status::Clock,
    preview: preview::Preview,
    search: text_search::Search,
    change_group: Option<crate::document::UndoGroup>,
    change_group_counter: u64,
    adjacent_change: Option<crate::document::DocumentVersion>,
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
    pub fn new(paths: Vec<PathBuf>, size: Size) -> layout::Result<Self> {
        Self::with_configuration(paths, size, ConfigFile::new(), ConfigFile::new())
    }

    fn with_configuration(
        paths: Vec<PathBuf>,
        size: Size,
        keymap_file: ConfigFile<crate::interaction::keymap::Keymap>,
        config_file: ConfigFile<Snapshot>,
    ) -> layout::Result<Self> {
        let mut editor = Self {
            buffers: Vec::new(),
            active: 0,
            next_id: 1,
            size,
            input: Input::default(),
            keymap_file,
            config_file,
            config_error: String::new(),
            keymap_error: String::new(),
            clipboard: Clipboard::default(),
            history_picker: None,
            palette: None,
            help: None,
            empty_message: String::new(),
            home_focus: 0,
            key_events: None,
            pending_exit: None,
            cleanup: Vec::new(),
            running: true,
            prefix: String::new(),
            prefix_at: Instant::now(),
            hint_visible: false,
            hints: Snapshot::default().hints,
            numbers: Snapshot::default().numbers,
            scrolloff: Snapshot::default().scrolloff,
            wrap: Snapshot::default().wrap,
            wrap_width: Snapshot::default().wrap_width,
            ruler: Snapshot::default().ruler,
            theme: Snapshot::default().theme,
            screen_buffer: usize::MAX,
            clock: super::status::Clock::new(),
            preview: preview::Preview::default(),
            search: text_search::Search::default(),
            change_group: None,
            change_group_counter: 0,
            adjacent_change: None,
        };
        if let Some(result) = editor.config_file.initial() {
            editor.apply_config(result);
        }
        for path in paths {
            editor.open(Some(path))?;
        }
        editor.active = 0;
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
        let mut buffer = Buffer::new(path, self.size, DocumentId(id))?;
        buffer.set_numbers(self.numbers);
        buffer.set_scrolloff(self.scrolloff);
        buffer.set_wrap_policy(self.wrap, self.wrap_width);
        self.buffers.push(buffer);
        self.switch(self.buffers.len() - 1);
        Ok(())
    }
    fn open_tutorial(&mut self) -> layout::Result<()> {
        self.open(None)?;
        // Do not parse, align, translate or remap the bundled document.
        self.buffer_mut().set_tutorial(super::tutorial::TEXT)
    }

    fn home(&self) -> Home {
        let profile = self.input.profile;
        let keymap = &self.input.keymap;
        let invoke = |id, arg| super::tutorial::invocation(profile, keymap, id, arg);
        let new = super::tutorial::file_action(profile, keymap, Id::New, false);
        Home {
            items: [
                HomeItem::new("Open file", invoke(Id::Open, true)),
                HomeItem::new("New file", new),
                HomeItem::new("Tutorial", invoke(Id::Tutorial, false)),
                HomeItem::new("Help", "F1"),
                HomeItem::new("Change profile", "F4"),
            ],
            focused: self.home_focus,
        }
    }

    fn cycle_profile(&mut self) {
        self.clipboard.break_delete_run();
        self.input.cycle();
        self.change_group = None;
        self.adjacent_change = None;
        self.prefix.clear();
        self.hint_visible = false;
    }

    fn activate_home(&mut self) -> layout::Result<()> {
        self.input.reset_sequence();
        self.prefix.clear();
        self.hint_visible = false;
        match self.home_focus {
            0 => self.palette = Some(Palette::arguments(Id::Open)),
            1 => self.dispatch(Action::New)?,
            2 => self.open_tutorial()?,
            3 => self.dispatch(Action::Help)?,
            4 => self.cycle_profile(),
            _ => unreachable!("home item"),
        }
        Ok(())
    }

    fn buffer(&self) -> &Buffer {
        &self.buffers[self.active]
    }
    fn buffer_mut(&mut self) -> &mut Buffer {
        &mut self.buffers[self.active]
    }
    fn prompt(&self) -> Option<&Prompt> {
        self.buffers
            .get(self.active)
            .and_then(|b| b.prompt.as_ref())
    }
    fn prompt_mut(&mut self) -> Option<&mut Prompt> {
        self.buffers
            .get_mut(self.active)
            .and_then(|b| b.prompt.as_mut())
    }
    fn newline(&self) -> &'static str {
        self.buffers.get(self.active).map_or("\n", |b| b.newline)
    }
    pub fn message(&mut self, message: impl Into<String>) {
        if let Some(buffer) = self.buffers.get_mut(self.active) {
            buffer.message = message.into();
        } else {
            self.empty_message = message.into();
        }
    }
    fn switch(&mut self, index: usize) {
        if index >= self.buffers.len() {
            return;
        }
        self.active = index;
        self.search.clear();
        self.change_group = None;
        self.adjacent_change = None;
        self.clipboard.break_delete_run();
        self.input.reset_sequence();
        if self.input.profile != Profile::Classic {
            self.input.mode = Mode::Normal;
        }
        self.screen_buffer = usize::MAX;
        self.empty_message.clear();
    }
    fn cycle(&mut self, direction: Direction) {
        let n = self.buffers.len();
        if n == 0 {
            return;
        }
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
        if self.buffers.is_empty() {
            if save && close {
                self.message("No active document");
            } else {
                self.running = false;
            }
            return;
        }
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
    fn apply_keymap(&mut self, result: Result<crate::interaction::keymap::Keymap, String>) -> bool {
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
                if let Some(help) = &mut self.help {
                    help.set_keymap(&self.input.keymap);
                }
                self.message("Keymaps updated");
                true
            }
            Err(error) => {
                self.keymap_error = error;
                true
            }
        }
    }
    fn settings(&self) -> Snapshot {
        Snapshot { hints: self.hints, profile: self.input.profile, numbers: self.numbers, wrap: self.wrap, wrap_width: self.wrap_width, ruler: self.ruler, theme: self.theme, scrolloff: self.scrolloff }
    }

    fn apply_settings(&mut self, settings: Snapshot) {
        if self.input.profile != settings.profile {
            self.input.set_profile(settings.profile);
            self.prefix.clear();
            self.hint_visible = false;
        }
        self.hints = settings.hints;
        if !self.hints { self.hint_visible = false; }
        if self.numbers != settings.numbers {
            self.numbers = settings.numbers;
            for buffer in &mut self.buffers { buffer.set_numbers(self.numbers); }
            // Discard a frozen frame during a handoff, rather than relabel
            // rows for which stable coordinates are not yet available.
            self.screen_buffer = usize::MAX;
        }
        if self.wrap != settings.wrap || self.wrap_width != settings.wrap_width {
            self.wrap = settings.wrap;
            self.wrap_width = settings.wrap_width;
            for buffer in &mut self.buffers {
                buffer.set_wrap_policy(self.wrap, self.wrap_width);
            }
            self.screen_buffer = usize::MAX;
        }
        if self.scrolloff != settings.scrolloff {
            self.scrolloff = settings.scrolloff;
            for buffer in &mut self.buffers { buffer.set_scrolloff(self.scrolloff); }
            self.screen_buffer = usize::MAX;
        }
        self.ruler = settings.ruler;
        self.theme = settings.theme;
        if let Some(palette) = &mut self.palette { palette.update_settings(settings); }
    }

    fn apply_config(&mut self, result: Result<Snapshot, String>) -> bool {
        match result {
            Ok(settings) => {
                self.config_error.clear();
                self.apply_settings(settings);
            }
            Err(error) => self.config_error = error,
        }
        true
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// Native window-close requests use the same guarded quit workflow.
    /// Do not replace a pending save, overwrite, recovery or quit decision.
    pub fn request_quit(&mut self) {
        if self.pending_exit.is_some() || self.prompt().is_some() {
            return;
        }
        self.palette = None;
        self.help = None;
        self.history_picker = None;
        self.key_events = None;
        self.search.clear();
        self.change_group = None;
        self.adjacent_change = None;
        self.input.reset_sequence();
        self.begin_exit(false, false);
    }

    /// The host may enable an input method only for text-entry contexts.
    pub fn accepts_text_input(&self) -> bool {
        self.key_events.is_none()
            && self.pending_exit.is_none()
            && (self.palette.is_some()
                || self.history_picker.is_some()
                || self.help.is_some()
                || self.search.editing()
                || matches!(self.prompt(), Some(Prompt::SaveAs(_) | Prompt::Recovery(_)))
                || (!self.buffers.is_empty()
                    && self.help.is_none()
                    && self.prompt().is_none()
                    && (self.input.profile == Profile::Classic || self.input.mode == Mode::Insert)))
    }

    pub fn set_system_clipboard(&mut self, system: Box<dyn super::SystemClipboard>) {
        self.clipboard.system = Some(system);
    }

    pub fn diagnostic_active(&self) -> bool {
        self.key_events.is_some()
    }

    fn column_pending(&self) -> bool {
        self.buffers.get(self.active).is_some_and(|buffer|
            matches!(buffer.state(), crate::app::State::Ready(_)) && buffer.column.pending())
    }

    /// The host can sleep this long before checking background work again.
    pub fn poll_interval(&self) -> Duration {
        let loading = self.search.loading() || self.preview.loading() || self.palette.as_ref().is_some_and(Palette::loading)
            || matches!(self.prompt(), Some(Prompt::SaveAs(p)) if p.loading());
        if !loading && !self.column_pending() && self.buffers.iter().all(Buffer::idle) && self.prefix.is_empty() {
            Duration::from_millis(100)
        } else {
            Duration::from_millis(5)
        }
    }

    // Path equality here is lexical, not a blocking filesystem lookup.
    // Ready buffers share immutable text roots with the preview worker.
    fn preview_target(&self) -> Option<(preview::Key, preview::Source)> {
        let palette = self.palette.as_ref()?;
        palette.preview_width(self.size)?;
        let path = palette.preview_path()?;
        let (version, source) = self.buffers.iter().find(|b| b.path.as_ref() == Some(&path))
            .map_or((None, preview::Source::Disk), |buffer| match buffer.state() {
                State::Ready(ready) => (Some(ready.document.version()),
                    preview::Source::Snapshot(ready.document.text().clone())),
                _ => (None, preview::Source::Opening),
            });
        let opening = matches!(&source, preview::Source::Opening);
        Some((preview::Key { path, version, opening }, source))
    }

    pub fn tick(&mut self) -> layout::Result<bool> {
        let mut changed = self.clock.tick();
        if let Some(result) = self.keymap_file.tick() {
            changed |= self.apply_keymap(result);
        }
        if let Some(result) = self.config_file.tick() {
            changed |= self.apply_config(result);
        }
        for buf in &mut self.buffers {
            changed |= buf.tick(&mut self.clipboard)?;
        }
        let outcome = if let Some(palette) = &mut self.palette {
            let (redraw, outcome) = palette.tick();
            changed |= redraw;
            outcome
        } else if let Some(Prompt::SaveAs(palette)) = self.prompt_mut() {
            let (redraw, outcome) = palette.tick();
            changed |= redraw;
            outcome
        } else {
            Outcome::Stay
        };
        if !matches!(outcome, Outcome::Stay) {
            if let Err(error) = self.palette_outcome(outcome) {
                self.message(error.to_string());
            }
            changed = true;
        }
        let target = self.preview_target();
        changed |= self.preview.request(target);
        changed |= self.preview.tick();
        self.advance_exit();
        let version = self.search_version();
        changed |= self.search.validate(version);
        changed |= self.search.tick();
        if let Some(select) = self.search.ready_to_accept() {
            if let Err(error) = self.accept_search(select) { self.message(error.to_string()); }
            changed = true;
        }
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
        Ok(changed || self.column_pending())
    }
    fn tabs(&self, gutter: usize) -> Vec<Tab> {
        let n = self.buffers.len();
        let available = self.size.width.saturating_sub(1);
        if n == 0 || available == 0 {
            return Vec::new();
        }
        // Align the filename strip with half the actual shared gutter.
        let margin = (gutter / 2).min(available.saturating_sub(1));
        // Keep the active buffer visible, even when many names overflow.
        let visible = n.min(((available - margin) / 8).max(1));
        let start = self.active.saturating_sub(visible - 1).min(n - visible);
        let mut tabs = Vec::new();
        let mut x = margin;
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
    pub fn screen(&mut self, screen: &mut Screen) -> layout::Result<()> {
        if self.screen_buffer != self.active {
            screen.rows.clear();
            screen.gutter = 0;
            self.screen_buffer = self.active;
        }
        if self.buffers.is_empty() {
            *screen = Screen::default();
            let notice = [&self.keymap_error, &self.config_error, &self.prefix, &self.empty_message]
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("    ");
            let status = super::status::line(&self.input, None, "", &notice, self.size.width, self.clock.value());
            screen.status = status.text;
            screen.mode_span = status.mode_span;
            screen.column_span = status.column_span;
            screen.clock_span = status.clock_span;
            screen.help_start = status.help_start;
            screen.suppress_cursor = true;
            screen.home = Some(self.home());
        } else {
            screen.home = None;
            let errors = [&self.keymap_error, &self.config_error].into_iter()
                .filter(|s| !s.is_empty()).map(String::as_str).collect::<Vec<_>>().join("    ");
            self.buffers[self.active].screen(
                screen,
                &self.input,
                &self.prefix,
                &errors,
                self.ruler,
                self.clock.value(),
            )?;
        }
        screen.theme = self.palette.as_ref().and_then(Palette::preview_theme).unwrap_or(self.theme).palette();
        screen.tabs = self.tabs(screen.gutter);
        screen.overlay_fixed_width = None;
        screen.overlay_preview = None;
        screen.overlay_selected_input = false;
        screen.search_matches.clear();
        if let Some(version) = self.search_version() {
            let hits = self.search.matches(version);
            // Copy only results intersecting the visible row span, not the
            // complete result collection. Glyphs retain logical byte ranges.
            for row in &screen.rows {
                if let Some((a, b)) = row.glyphs.first().zip(row.glyphs.last()) {
                    let first = hits.partition_point(|r| r.end().get() <= a.start);
                    let last = hits.partition_point(|r| r.start().get() < b.end);
                    for &hit in hits.get(first..last).unwrap_or_default() {
                        if screen.search_matches.last() != Some(&hit) {
                            screen.search_matches.push(hit);
                        }
                    }
                }
            }
            screen.search_matches.sort_unstable_by_key(|r| r.start());
            screen.search_matches.dedup();
        }
        if self.search.editing() {
            screen.overlay = Some(self.search.lines());
            screen.overlay_input = Some((0, text_search::Search::LABEL.len()));
            screen.overlay_caret = Some(self.search.caret());
            screen.overlay_selected_input = self.search.field_selected();
        } else if let Some(events) = &self.key_events {
            let mut rows = vec!["Terminal input test | Esc closes".to_owned()];
            rows.push("Press a shortcut; text and commands are not executed.".into());
            let capacity = overlay_capacity(self.size).saturating_sub(3);
            rows.extend(
                events
                    .iter()
                    .skip(events.len().saturating_sub(capacity))
                    .cloned(),
            );
            screen.overlay = Some(rows);
        } else if let Some(picker) = &self.history_picker {
            screen.overlay = Some(picker.lines(&self.clipboard.history, self.size).into_lines(&mut screen.overlay_spans));
            screen.overlay_input = Some((0, history::Picker::LABEL.len()));
            screen.overlay_caret = Some(picker.caret());
        } else if let Some(query) = &self.palette {
            screen.overlay_fixed_width = query.fixed_width(self.size);
            screen.overlay = Some(query.lines(self.size).into_lines(&mut screen.overlay_spans));
            screen.overlay_input = Some((0, query.label().len()));
            screen.overlay_accent = query.accent();
            screen.overlay_caret = Some(query.caret());
            if query.preview_width(self.size).is_some() {
                let key = self.preview_target().map(|(key, _)| key);
                screen.overlay_preview = Some(super::frame::PreviewPane {
                    lines: self.preview.lines(key.as_ref()),
                    result_height: query.result_capacity(self.size),
                });
            }
        } else if let Some(help) = &self.help {
            screen.overlay_fixed_width = Some(help::width(self.size));
            screen.overlay_input = Some((0, help.label(self.input.profile).len()));
            screen.overlay_caret = Some(help.caret());
            screen.overlay = Some(
                help.lines(self.input.profile, self.size)
                    .into_lines(&mut screen.overlay_spans),
            );
        } else if screen.overlay.is_none() && self.hint_visible {
            screen.overlay = Some(help::prefix(
                &self.prefix,
                self.input.continuations(),
                self.size,
            ));
        }
        Ok(())
    }
    fn clipboard_operation(&mut self, op: ClipboardOp) -> layout::Result<()> {
        use ClipboardOp::*;
        self.clipboard.break_delete_run();
        if op == History {
            self.clipboard.refresh_history();
            self.palette = None;
            self.help = None;
            self.history_picker = Some(history::Picker::default());
            self.input.reset_sequence();
            return Ok(());
        }
        if self.buffers.is_empty() {
            self.message("No active document");
            return Ok(());
        }
        if matches!(op, Copy | Cut) {
            let Some(value) = self.buffer().selected_text()? else {
                self.message("No text selected");
                return Ok(());
            };
            if op == Cut {
                // Commit first: a rejected cut must not replace either clipboard.
                self.buffer_mut().clipboard_replace(String::new())?;
            }
            let message = self.clipboard.copy(value, op == Cut);
            self.message(message);
            if op == Cut && self.input.mode == Mode::Visual {
                self.input.mode = Mode::Normal;
            }
            return Ok(());
        }
        let value = match op {
            SystemReplace | SystemAfter | SystemBefore => self.clipboard.read_system()?,
            _ => self
                .clipboard
                .internal
                .as_deref()
                .map(str::to_owned)
                .ok_or("Internal clipboard empty")?,
        };
        if value.is_empty() {
            return Ok(());
        }
        match op {
            SystemReplace | InternalReplace => self.buffer_mut().clipboard_replace(value)?,
            SystemAfter | InternalAfter => self.buffer_mut().clipboard_relative(&value, true)?,
            SystemBefore | InternalBefore => self.buffer_mut().clipboard_relative(&value, false)?,
            _ => unreachable!(),
        }
        if self.input.mode == Mode::Visual {
            self.input.mode = Mode::Normal;
        }
        Ok(())
    }

    fn search_version(&self) -> Option<crate::document::DocumentVersion> {
        match self.buffers.get(self.active)?.state() {
            State::Ready(ready) => Some(ready.document.version()),
            _ => None,
        }
    }

    fn open_search(&mut self, select: bool) -> layout::Result<()> {
        let Some(buffer) = self.buffers.get(self.active) else {
            self.message("No active document"); return Ok(());
        };
        let State::Ready(ready) = buffer.state() else {
            self.message("Wait until the document is ready"); return Ok(());
        };
        self.search.open(&ready.document, ready.view.cursors.selections(), select)?;
        self.input.reset_sequence();
        self.prefix.clear();
        self.hint_visible = false;
        self.change_group = None;
        Ok(())
    }

    fn select_search(&mut self, direction: Option<Direction>) -> layout::Result<()> {
        let version = self.search_version();
        self.search.validate(version);
        if !self.search.active() { return self.open_search(direction.is_none()); }
        let Some(buffer) = self.buffers.get_mut(self.active) else { return Ok(()); };
        let State::Ready(ready) = buffer.state.as_mut().unwrap() else { return Ok(()); };
        if let Some(selections) = self.search.selections(&ready.document, ready.view.cursors.selections(), direction)? {
            ready.document.break_group();
            ready.view.cursors.set_selections(selections);
            ready.view.inclusive_cursor = self.input.profile != Profile::Classic;
            ready.view.reveal(ready.document.text(), buffer.size)?;
            buffer.message = self.search.notice();
        } else {
            buffer.message = self.search.notice();
        }
        Ok(())
    }

    fn accept_search(&mut self, select: bool) -> layout::Result<()> {
        let version = self.search_version();
        if self.search.validate(version) { return Ok(()); }
        self.search.accept();
        self.message(self.search.notice());
        if select && self.search.active() { self.select_search(None)?; }
        Ok(())
    }

    fn dispatch(&mut self, mut action: Action) -> layout::Result<()> {
        if let Some(version) = self.adjacent_change.take() {
            if Some(version) == self.search_version() {
                match &action {
                    Action::Command(Command::InsertText { text, .. }) if !text.is_empty() => {}
                    Action::Command(Command::NewLine { .. }) => {}
                    Action::Command(Command::CancelSelection | Command::CancelInclusiveSelection) => {
                        // Esc before typing completes an empty replacement.
                        let group = self.change_group;
                        let buffer = &mut self.buffers[self.active];
                        buffer.command(Command::Delete { direction: Direction::Forward, count: 1, group },
                            Some(&mut self.clipboard))?;
                    }
                    Action::Command(Command::Delete { .. } | Command::InsertText { .. }) => {
                        self.adjacent_change = Some(version);
                        self.message("Type replacement text, or Esc to delete the matches");
                        return Ok(());
                    }
                    _ => self.change_group = None,
                }
            } else { self.change_group = None; }
        }
        if let Some(change) = self.change_group {
            match &mut action {
                Action::Command(Command::Delete { group, .. } | Command::InsertText { group, .. })
                    if self.input.mode == Mode::Insert => *group = Some(change),
                _ => self.change_group = None,
            }
        }
        let version = self.search_version();
        self.search.validate(version);
        if !matches!(&action, Action::Command(Command::Delete { count: 1, .. })) {
            self.clipboard.break_delete_run();
        }
        if self.buffers.is_empty()
            && matches!(
                &action,
                Action::Command(_) | Action::Save | Action::SaveAs | Action::GoToLine
            )
        {
            self.message("No active document");
            return Ok(());
        }
        match action {
            Action::Command(command) => {
                if matches!(command, Command::CancelSelection | Command::CancelInclusiveSelection)
                    && self.input.mode == Mode::Normal && self.search.active()
                    && matches!(self.buffer().state(), State::Ready(ready) if ready.view.cursors.selections().as_slice().iter().all(|s| s.is_caret()))
                {
                    self.search.clear();
                }
                let inclusive =
                    self.input.mode != Mode::Insert && self.input.profile != Profile::Classic;
                let buffer = &mut self.buffers[self.active];
                buffer.set_cursor_policy(inclusive);
                buffer.command(command, Some(&mut self.clipboard))?;
            }
            Action::Quit => self.begin_exit(false, false),
            Action::Close => self.begin_exit(true, false),
            Action::Help => {
                self.input.reset_sequence();
                self.prefix.clear();
                self.hint_visible = false;
                self.help = Some(help::Help::default().with_keymap(&self.input.keymap));
            }
            Action::Save => self.buffer_mut().request_save(false)?,
            Action::SaveAs => self.buffer_mut().request_save(true)?,
            Action::New => self.open(None)?,
            Action::Buffer(d) => self.cycle(d),
            Action::Search => self.open_search(false)?,
            Action::SearchNext(d) => self.select_search(Some(d))?,
            Action::SearchAll => self.select_search(None)?,
            Action::Palette => self.palette = Some(Palette::with_settings(self.settings())),
            Action::GoToLine => self.palette = Some(Palette::arguments(Id::Goto)),
            Action::Notice(msg) => self.message(msg),
            Action::Clipboard(op) => self.clipboard_operation(op)?,
        }
        let version = self.search_version();
        self.search.validate(version);
        Ok(())
    }
    fn palette_outcome(&mut self, outcome: Outcome) -> layout::Result<()> {
        if matches!(outcome, Outcome::Stay) {
            return Ok(());
        }
        let save_prompt = matches!(self.prompt(), Some(Prompt::SaveAs(_)));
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
        use crate::commands::{Motion, SelectionBehavior};
        match (command.id, command.value) {
            (Id::History, Value::None) => self.dispatch(Action::Clipboard(ClipboardOp::History))?,
            (Id::Save, Value::None) => self.dispatch(Action::Save)?,
            (Id::Save, Value::Path(path)) => {
                if self.buffers.is_empty() {
                    self.message("No active document");
                    return Ok(());
                }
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
            (Id::Keys, _) => {
                self.input.reset_sequence();
                self.key_events = Some(VecDeque::new());
            }
            (Id::ForceClose, _) => self.force_exit(true),
            (Id::ForceQuit, _) => self.force_exit(false),
            (Id::Close, _) => self.dispatch(Action::Close)?,
            (Id::Quit, _) => self.dispatch(Action::Quit)?,
            (Id::New, _) => self.dispatch(Action::New)?,
            (Id::Tutorial, Value::None) => self.open_tutorial()?,
            (Id::Open, Value::Path(path)) => self.open(Some(path))?,
            (Id::Open, Value::Paths(paths)) => {
                for path in paths {
                    self.open(Some(path))?;
                }
            }
            (Id::Next, _) => self.dispatch(Action::Buffer(Direction::Forward))?,
            (Id::Previous, _) => self.dispatch(Action::Buffer(Direction::Backward))?,
            (Id::Set, Value::Setting(change)) => {
                let mut settings = self.settings();
                settings.apply(change);
                match self.config_file.persist(change) {
                    Ok(merged) => {
                        self.config_error.clear();
                        self.apply_settings(merged.unwrap_or(settings));
                    }
                    Err(error) => {
                        self.apply_settings(settings);
                        self.config_error = format!("Config: setting applied for this session only; save failed: {error}");
                    }
                }
                if matches!(change, SettingChange::WrapWidth(_)) && self.wrap == WrapPolicy::Auto {
                    self.message("Wrap width saved for manual wrapping modes");
                }
                if let SettingChange::Hints(enabled) = change {
                    self.message(format!("Hints {}", if enabled { "on" } else { "off" }));
                }
            }
            _ => return Err("Invalid command argument".into()),
        }
        Ok(())
    }
    /// Handle one normalized event. A host may supply the actual reported
    /// key description for the explicit diagnostic, but never clipboard text.
    pub fn event(
        &mut self,
        event: Event,
        screen: &Screen,
        reported_key: Option<&str>,
    ) -> layout::Result<()> {
        // Observe decoded host events without dispatching shortcuts or
        // inserting pasted content. Never expose the contents of the clipboard.
        if self.key_events.is_some() && !matches!(event, Event::Resize(..)) {
            if matches!(event, Event::Key(key) if key.code == KeyCode::Esc && key.kind == KeyEventKind::Press)
            {
                self.key_events = None;
                self.input.reset_sequence();
            } else {
                let description = match event {
                    Event::Key(key) => Some(reported_key.map_or_else(
                        || format!("{:?}: {:?} {:?}", key.kind, key.code, key.modifiers),
                        str::to_owned,
                    )),
                    Event::Paste(text) => {
                        Some(format!("Paste: {} bytes (not inserted)", text.len()))
                    }
                    Event::Text(text) => {
                        Some(format!("Text input: {} bytes (not inserted)", text.len()))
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
        // Help owns every non-resize event while it is open. In
        // particular no clipboard access, profile change, command dispatch
        // or mouse interaction with the document can leak through.
        if self.help.is_some() && !matches!(&event, Event::Resize(..)) {
            let outcome = self.help.as_mut().unwrap().event(event, self.input.profile, self.size);
            if matches!(outcome, help::Outcome::Close) {
                self.help = None;
            }
            return Ok(());
        }
        // A system paste into a transient text field or modal Insert mode
        // is text input, never a sequence of shortcuts. Normal-mode and
        // Classic document operations remain registered bindings.
        let event = if self.accepts_text_input()
            && (self.palette.is_some()
                || self.history_picker.is_some()
                || self.search.editing()
                || self.prompt().is_some()
                || self.input.profile != Profile::Classic && self.input.mode == Mode::Insert)
            && matches!(&event, Event::Key(key) if key.code == KeyCode::Char('v')
                && key.kind == KeyEventKind::Press && key.modifiers == KeyModifiers::CONTROL)
        {
            let text = self.clipboard.read_system()?;
            if (self.palette.is_some() || self.history_picker.is_some() || self.search.editing() || self.prompt().is_some())
                && text.len() > 16 * 1024
            {
                return Err("Clipboard text exceeds 16 KiB text-field limit".into());
            }
            Event::Paste(text)
        } else {
            event
        };
        // Native/terminal paste events already contain the imported text.
        // Observe only explicit paste input, never background OS polling.
        if let Event::Paste(text) = &event {
            self.clipboard.observe_system(text);
        }
        if self.search.editing() && !matches!(&event, Event::Resize(..)) {
            let version = self.search_version();
            if self.search.validate(version) { return Ok(()); }
            match self.search.event(event) {
                text_search::Outcome::Cancel => self.search.cancel(),
                text_search::Outcome::Accept { select } => self.accept_search(select)?,
                text_search::Outcome::Stay => {}
            }
            self.search.tick();
            if let Some(select) = self.search.ready_to_accept() { self.accept_search(select)?; }
            return Ok(());
        }
        if matches!(event, Event::FocusLost) {
            self.change_group = None;
            self.adjacent_change = None;
            self.clipboard.break_delete_run();
            self.input.reset_sequence();
            return Ok(());
        }
        // Non-key editing or a new caret location cancels a pending count
        // or chord instead of silently applying it to a later command.
        if matches!(
            &event,
            Event::Paste(_) | Event::Text(_)
                | Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(_),
                    ..
                })
        ) {
            self.clipboard.break_delete_run();
            self.input.reset_sequence();
        }
        let logical_key = match event {
            Event::Key(key) => Some(key),
            _ => None,
        };
        if let Some(logical) = logical_key {
            let allow_hint = self.prompt().is_none()
                && self.palette.is_none()
                && self.history_picker.is_none()
                && !self.search.editing()
                && self.pending_exit.is_none();
            if self.input.observe_key(logical, allow_hint) {
                return Ok(());
            }
        }
        if let Event::Resize(w, h) = event {
            self.size = Size {
                width: w,
                height: h,
            };
            for b in &mut self.buffers {
                b.event(Event::Resize(w, h), screen, &self.input)?;
            }
            return Ok(());
        }
        if let Some(picker) = &mut self.history_picker {
            if let Event::Mouse(mouse) = &event
                && matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
                && let Some((x, y, width, height)) =
                    overlay_geometry(screen, self.size).map(|geometry| geometry.content_bounds())
                && (x..x + width).contains(&mouse.column)
                && (y..y + height).contains(&mouse.row)
            {
                picker.click(mouse.row - y, self.size, &self.clipboard.history);
                return Ok(());
            }
            match picker.event(event, &mut self.clipboard.history, self.size) {
                history::Outcome::Stay => {}
                history::Outcome::Close => self.history_picker = None,
                history::Outcome::Paste(value) => {
                    if self.buffers.is_empty() {
                        self.message("No active document");
                        return Ok(());
                    }
                    if self.input.profile == Profile::Classic || self.input.mode == Mode::Insert {
                        self.buffer_mut().clipboard_replace(value.to_string())?;
                    } else {
                        self.buffer_mut().clipboard_relative(&value, true)?;
                    }
                    if self.input.mode == Mode::Visual { self.input.mode = Mode::Normal; }
                    self.history_picker = None;
                }
            }
            return Ok(());
        }
        if let Some(palette) = &mut self.palette {
            if let Event::Mouse(mouse) = &event
                && matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
                && let Some((x, y, width, height)) =
                    overlay_geometry(screen, self.size).map(|geometry| geometry.content_bounds())
                && (x..x + width).contains(&mouse.column)
                && (y..y + height).contains(&mouse.row)
            {
                let in_preview = screen.overlay_preview.as_ref().is_some_and(|pane|
                    (1..=pane.result_height).contains(&(mouse.row - y))
                    && overlay_geometry(screen, self.size).is_some_and(|g| mouse.column >= g.preview_x()));
                if !in_preview {
                    palette.click(mouse.row - y, self.size, mouse.modifiers);
                }
                return Ok(());
            }
            let outcome = palette.event(event, self.size);
            self.palette_outcome(outcome)?;
            return Ok(());
        }
        let size = self.size;
        if let Some(Prompt::SaveAs(palette)) = self.prompt_mut() {
            let outcome = palette.event(event, size);
            self.palette_outcome(outcome)?;
            return Ok(());
        }
        if let Event::Key(key) = event
            && key.kind == KeyEventKind::Press
            && key.code == KeyCode::F(4)
            && self.prompt().is_none()
            && self.pending_exit.is_none()
        {
            self.cycle_profile();
            return Ok(());
        }
        if self.prompt().is_some() {
            let active = self.active;
            self.buffers[active].event(event, screen, &self.input)?;
            self.advance_exit();
            return Ok(());
        }
        if self.pending_exit.is_some() {
            return Ok(());
        }
        if self.buffers.is_empty() {
            if let Some(key) = logical_key
                && key.kind != KeyEventKind::Release
            {
                let backwards = match (key.code, key.modifiers) {
                    (KeyCode::Up, KeyModifiers::NONE)
                    | (KeyCode::BackTab, KeyModifiers::NONE | KeyModifiers::SHIFT)
                    | (KeyCode::Tab, KeyModifiers::SHIFT) => Some(true),
                    (KeyCode::Down | KeyCode::Tab, KeyModifiers::NONE) => Some(false),
                    _ => None,
                };
                if let Some(backwards) = backwards {
                    self.input.reset_sequence();
                    self.prefix.clear();
                    self.hint_visible = false;
                    self.home_focus = crate::interaction::selection::cycle_index(
                        Some(self.home_focus), 5, backwards,
                    ).unwrap();
                    return Ok(());
                }
                if key.code == KeyCode::Enter && key.modifiers == KeyModifiers::NONE {
                    if key.kind == KeyEventKind::Press {
                        self.activate_home()?;
                    }
                    return Ok(());
                }
            }
            if let Event::Mouse(mouse) = &event
                && mouse.kind == MouseEventKind::Down(MouseButton::Left)
                && let Some(index) = screen.home.as_ref().and_then(|home|
                    home.hit(self.size, mouse.column, mouse.row))
            {
                self.home_focus = index;
                self.activate_home()?;
                return Ok(());
            }
        }
        if let Event::Mouse(mouse) = event
            && mouse.row == 0
            && matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
        {
            if let Some(tab) = screen
                .tabs
                .iter()
                .find(|t| mouse.column >= t.x && mouse.column < t.x + t.width())
            {
                self.switch(tab.index);
            }
            return Ok(());
        }
        if let Event::Mouse(mouse) = &event
            && matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
            && mouse.row == self.size.height.saturating_sub(1)
            && (screen.help_start..screen.help_start + "F1 Help".len()).contains(&mouse.column)
        {
            self.dispatch(Action::Help)?;
            return Ok(());
        }
        match event {
            Event::Key(_) => {
                let newline = self.newline();
                let before_mode = self.input.mode;
                if let Some(action) =
                    self.input
                        .key(logical_key.expect("key event"), self.size.rows(), newline)
                {
                    // A change is one undo group across its deletion and
                    // subsequent typing, including multi-selection replacement.
                    if self.input.profile == Profile::EduSel && before_mode == Mode::Normal
                        && self.input.mode == Mode::Insert
                        && matches!(&action, Action::Command(Command::Delete { .. }))
                    {
                        self.change_group_counter = self.change_group_counter.wrapping_add(1);
                        self.change_group = Some(crate::document::UndoGroup(self.change_group_counter));
                        // Deleting touching ranges before inserting would
                        // merge their carets. Replace directly on first input
                        // instead, preserving one replacement per match.
                        let touching = match self.buffers.get(self.active).map(Buffer::state) {
                            Some(State::Ready(ready)) => ready.view.cursors.selections().as_slice()
                                .windows(2).any(|pair| !pair[0].is_caret() && !pair[1].is_caret()
                                    && pair[0].range().end() == pair[1].range().start()),
                            _ => false,
                        };
                        if touching {
                            self.adjacent_change = self.search_version();
                            self.message("Type replacement text, or Esc to delete the matches");
                            return Ok(());
                        }
                    }
                    self.dispatch(action)?;
                }
                // A document-specific mode cannot survive in an empty window.
                if self.buffers.is_empty() && self.input.profile != Profile::Classic {
                    self.input.mode = Mode::Normal;
                }
            }
            Event::Text(text) => {
                if self.input.profile == Profile::Classic || self.input.mode == Mode::Insert {
                    self.dispatch(Action::Command(Command::InsertText { text, group: None }))?;
                }
            }
            Event::Paste(text) if self.change_group.is_some() && self.input.mode == Mode::Insert => {
                self.dispatch(Action::Command(Command::InsertText { text, group: None }))?;
            }
            other => {
                if matches!(other, Event::Mouse(_)) { self.change_group = None; self.adjacent_change = None; }
                if let Some(buffer) = self.buffers.get_mut(self.active) {
                    buffer.event(other, screen, &self.input)?;
                }
            }
        }
        Ok(())
    }
    pub fn shutdown(mut self) {
        self.search.clear();
        // The host releases its own resources before waiting on background cleanup.
        for b in self.buffers {
            b.shutdown();
        }
        for handle in self.cleanup {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interaction::events::KeyEvent;

    fn empty_editor() -> Editor {
        Editor::with_configuration(
            Vec::new(),
            Size {
                width: 80,
                height: 24,
            },
            ConfigFile::disabled(),
            ConfigFile::disabled(),
        )
        .unwrap()
    }

    fn send(editor: &mut Editor, screen: &mut Screen, event: Event) {
        editor.event(event, screen, None).unwrap();
        editor.screen(screen).unwrap();
    }

    fn key(editor: &mut Editor, screen: &mut Screen, code: KeyCode, modifiers: KeyModifiers) {
        send(editor, screen, Event::Key(KeyEvent::new(code, modifiers)));
    }

    fn wait_search(editor: &mut Editor, screen: &mut Screen) {
        let start = Instant::now();
        loop {
            editor.tick().unwrap();
            if !editor.search.loading() { break; }
            assert!(start.elapsed() < Duration::from_secs(5), "search worker timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
        editor.screen(screen).unwrap();
    }

    #[test]
    fn modal_append_and_replace_colon_use_real_editor_events() {
        for profile in [Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.input.set_profile(profile);
            editor.open(None).unwrap();
            let mut screen = Screen::default();
            key(&mut editor, &mut screen, KeyCode::Char('i'), KeyModifiers::NONE);
            send(&mut editor, &mut screen, Event::Paste("ab".into()));
            key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
            let Some(State::Ready(ready)) = &mut editor.buffer_mut().state else { panic!("ready"); };
            ready.view.set_caret(ready.document.text(), 0, false).unwrap();
            key(&mut editor, &mut screen, KeyCode::Char('a'), KeyModifiers::NONE);
            key(&mut editor, &mut screen, KeyCode::Char('!'), KeyModifiers::NONE);
            key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
            let contents = |editor: &Editor| {
                let State::Ready(ready) = editor.buffer().state() else { panic!("ready"); };
                let text = ready.document.text();
                text.read(crate::text::ByteRange::from_bytes(0, text.byte_len()).unwrap()).unwrap()
            };
            assert_eq!(contents(&editor), "a!b");
            let Some(State::Ready(ready)) = &mut editor.buffer_mut().state else { panic!("ready"); };
            ready.view.set_caret(ready.document.text(), 1, false).unwrap();
            key(&mut editor, &mut screen, KeyCode::Char('r'), KeyModifiers::NONE);
            key(&mut editor, &mut screen, KeyCode::Char(':'), KeyModifiers::SHIFT);
            assert!(editor.palette.is_none());
            assert_eq!(editor.input.mode, Mode::Normal);
            assert_eq!(contents(&editor), "a:b");
            key(&mut editor, &mut screen, KeyCode::Char('u'), KeyModifiers::NONE);
            assert_eq!(contents(&editor), "a!b");
        }
    }

    #[test]
    fn start_screen_is_keyboard_first_and_tutorial_is_a_clean_scratch_copy() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.input.set_profile(profile);
            let mut screen = Screen::default();
            editor.screen(&mut screen).unwrap();
            assert!(screen.rows.is_empty() && screen.tabs.is_empty());
            assert!(screen.suppress_cursor);
            let home = screen.home.as_ref().unwrap();
            let palette = if profile == Profile::Classic { "Ctrl+: " } else { ":" };
            assert!(home.items[0].shortcut.contains(&format!("{palette}o Tab")));
            assert!(home.items[2].shortcut.contains(&format!("{palette}tutorial Enter")));
            assert_eq!(home.focused, 0);

            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert!(editor.palette.is_some());
            assert!(editor.buffers.is_empty());
            key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
            assert!(editor.palette.is_none());

            key(&mut editor, &mut screen, KeyCode::Tab, KeyModifiers::NONE);
            assert_eq!(screen.home.as_ref().unwrap().focused, 1);
            key(&mut editor, &mut screen, KeyCode::BackTab, KeyModifiers::SHIFT);
            assert_eq!(screen.home.as_ref().unwrap().focused, 0);
            key(&mut editor, &mut screen, KeyCode::Down, KeyModifiers::NONE);
            key(&mut editor, &mut screen, KeyCode::Down, KeyModifiers::NONE);
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert!(screen.home.is_none());
            assert_eq!(editor.buffer().name(), "[Tutorial]");
            assert!(editor.buffer().path.is_none());
            assert!(!editor.buffer().dirty());
            let State::Ready(ready) = editor.buffer().state() else { panic!("ready tutorial"); };
            let text = ready.document.text();
            let original = text.read(crate::text::ByteRange::from_bytes(0, text.byte_len()).unwrap()).unwrap();
            assert_eq!(original.as_bytes(), crate::app::tutorial::TEXT.as_bytes());
            assert_eq!(ready.view.cursors.selections().primary().head.get(), 0);

            if profile != Profile::Classic {
                key(&mut editor, &mut screen, KeyCode::Char('i'), KeyModifiers::NONE);
            }
            send(&mut editor, &mut screen, Event::Paste("EDITED ".into()));
            assert!(editor.buffer().dirty());
            key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
            let modifiers = if profile == Profile::Classic { KeyModifiers::CONTROL } else { KeyModifiers::NONE };
            key(&mut editor, &mut screen, KeyCode::Char(':'), modifiers);
            for ch in "tutorial".chars() {
                key(&mut editor, &mut screen, KeyCode::Char(ch), KeyModifiers::NONE);
            }
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert_eq!(editor.buffers.len(), 2);
            assert!(!editor.buffer().dirty());
            assert!(editor.buffers[0].dirty());
            let State::Ready(ready) = editor.buffer().state() else { panic!("ready tutorial"); };
            let text = ready.document.text();
            assert_eq!(text.read(crate::text::ByteRange::from_bytes(0, text.byte_len()).unwrap()).unwrap(), original);
        }
    }

    #[test]
    fn edusel_tutorial_first_lessons_follow_real_editor_commands() {
        let mut editor = empty_editor();
        editor.input.set_profile(Profile::EduSel);
        editor.open_tutorial().unwrap();
        let mut screen = Screen::default();
        let run = |editor: &mut Editor, screen: &mut Screen, sequence: &str| {
            for ch in sequence.chars() {
                let code = if ch == '\u{1b}' { KeyCode::Esc } else { KeyCode::Char(ch) };
                key(editor, screen, code, KeyModifiers::NONE);
            }
        };
        let position = |editor: &Editor| {
            let State::Ready(ready) = editor.buffer().state() else { panic!("ready tutorial"); };
            let text = ready.document.text();
            let cursors = &ready.view.cursors;
            let head = cursors.display_head(text, true).unwrap();
            let selection = cursors.selections().primary();
            (text.line_of(head).unwrap().get() + 1, text.read(selection.range()).unwrap())
        };
        // Use the same command sequences as the tutorial, including local
        // returns and counted transitions instead of resetting every exercise.
        let tutorial = crate::app::tutorial::TEXT;
        let row = |needle: &str| {
            tutorial.lines().position(|line| line.contains(needle)).unwrap() as u64 + 1
        };
        let go = |editor: &mut Editor, screen: &mut Screen, destination: u64| {
            let keys = format!("{destination}gg");
            assert!(tutorial.contains(&format!("Press {keys}")));
            run(editor, screen, &keys);
            assert_eq!(position(editor), (destination, String::new()));
        };
        let next = |editor: &mut Editor, screen: &mut Screen, heading: &str, count: u64| {
            let destination = row(heading) + 2;
            assert_eq!(destination - position(editor).0, count, "{heading}");
            let keys = format!("{count}j");
            assert!(tutorial.contains(&keys));
            run(editor, screen, &keys);
            assert_eq!(position(editor), (destination, String::new()));
        };
        let column = |editor: &Editor| {
            let State::Ready(ready) = editor.buffer().state() else { panic!("ready tutorial"); };
            let text = ready.document.text();
            let head = ready.view.cursors.display_head(text, true).unwrap();
            head.get() - text.line_start(text.line_of(head).unwrap()).unwrap().get()
        };

        run(&mut editor, &mut screen, "j");
        assert_eq!(position(&editor).0, 2);
        let doc = row("The road is long. Keep going.");
        go(&mut editor, &mut screen, doc);
        run(&mut editor, &mut screen, "gg");
        let prefix: String = tutorial.split_inclusive('\n').take(doc as usize).collect();
        assert_eq!(position(&editor), (1, prefix));
        run(&mut editor, &mut screen, "gb");
        assert_eq!(position(&editor), (doc, String::new()));
        run(&mut editor, &mut screen, "ge");
        let suffix: String = tutorial.split_inclusive('\n').skip(doc as usize - 1).collect();
        assert_eq!(position(&editor).1, suffix);
        run(&mut editor, &mut screen, "gb");
        assert_eq!(position(&editor), (doc, String::new()));
        next(&mut editor, &mut screen, "1.2 BASIC CURSOR MOVEMENT", 5);

        let practice = row("A calm cat naps on a warm mat.");
        let last = row("A blue boat is on the lake.");
        go(&mut editor, &mut screen, practice);
        run(&mut editor, &mut screen, "5l");
        assert_eq!(position(&editor), (practice, "A calm".into()));
        run(&mut editor, &mut screen, "2h");
        assert_eq!(position(&editor), (practice, "alm".into()));
        run(&mut editor, &mut screen, "10j");
        assert_eq!(position(&editor), (last, String::new()));
        run(&mut editor, &mut screen, "5l");
        assert_eq!(position(&editor), (last, "A blue".into()));
        next(&mut editor, &mut screen, "1.3 MOVEMENT WITHIN A LINE", 5);

        let line = row("    A red box: it is small.");
        go(&mut editor, &mut screen, line);
        for (keys, expected) in [
            ("8lgh\u{1b}", 0), ("8lgs\u{1b}", 4), ("gl\u{1b}", 26),
        ] {
            run(&mut editor, &mut screen, keys);
            assert_eq!(position(&editor), (line, String::new()), "{keys}");
            assert_eq!(column(&editor), expected, "{keys}");
        }
        for (keys, range) in [
            ("gh\u{1b}f:", "    A red box:"),
            ("gh\u{1b}t:", "    A red box"),
            ("gl\u{1b}F:", ": it is small."),
            ("gl\u{1b}T:", " it is small."),
        ] {
            run(&mut editor, &mut screen, keys);
            assert_eq!(position(&editor), (line, range.to_owned()), "{keys}");
        }
        run(&mut editor, &mut screen, "\u{1b}");
        next(&mut editor, &mut screen, "1.4 WORD MOTIONS: w W b B e E", 5);

        let word = row("red-blue green blue+yellow");
        go(&mut editor, &mut screen, word);
        for (keys, range) in [
            ("w", "red"), ("w", "-"), ("w", "blue "),
            ("ghW", "red-blue "), ("ghe", "red"),
            ("ghE", "red-blue"), ("gh7lb", "blue"),
            ("gh7lB", "red-blue"),
        ] {
            run(&mut editor, &mut screen, keys);
            assert_eq!(position(&editor), (word, range.to_owned()), "{keys}");
        }
        let second_word = row("cat/dog  \"hi!\"");
        run(&mut editor, &mut screen, "jw");
        assert_eq!(position(&editor), (second_word, "cat".into()));
        run(&mut editor, &mut screen, "ghW");
        assert_eq!(position(&editor), (second_word, "cat/dog  ".into()));
        run(&mut editor, &mut screen, "wwW");
        assert_eq!(position(&editor), (second_word, "!\"  ".into()));
        next(&mut editor, &mut screen, "1.5 SELECTING CHARACTERS AND LINES", 5);

        let first = row("One apple on the table.");
        go(&mut editor, &mut screen, first);
        for (keys, range) in [("v", "O"), ("v", "On"), ("v", "One"), ("gh\u{1b}3v", "One")] {
            run(&mut editor, &mut screen, keys);
            assert_eq!(position(&editor), (first, range.to_owned()));
        }
        run(&mut editor, &mut screen, "xx");
        let two = "One apple on the table.\nTwo cups by the window.\n";
        assert_eq!(position(&editor).1, two);
        run(&mut editor, &mut screen, "k2x");
        assert_eq!(position(&editor).1, two);
        run(&mut editor, &mut screen, "j2X");
        assert_eq!(position(&editor).1, "Two cups by the window.\nThree books on the shelf.\n");
        run(&mut editor, &mut screen, "\u{1b}");
        next(&mut editor, &mut screen, "2.1 REPLACING, UNDO AND REDO", 9);
        assert!(!editor.buffer().dirty());

        go(&mut editor, &mut screen, row("A cax naps on a warm max."));
        run(&mut editor, &mut screen, "fx\u{1b}rtfx\u{1b}rtfx\u{1b}ra");
        let practice_text = |editor: &Editor, line: u64| {
            document_text(editor).lines().nth(line as usize - 1).unwrap().to_owned()
        };
        let replace_row = row("A cax naps on a warm max.");
        let result = "A cat naps on a warm mat. The dog runs in the grass.";
        let original = "A cax naps on a warm max. The dog runs in the grxss.";
        assert_eq!(practice_text(&editor, replace_row), result);
        run(&mut editor, &mut screen, "uu");
        assert_eq!(practice_text(&editor, replace_row), "A cat naps on a warm max. The dog runs in the grxss.");
        run(&mut editor, &mut screen, "UU");
        assert_eq!(practice_text(&editor, replace_row), result);
        run(&mut editor, &mut screen, "3u");
        assert_eq!(practice_text(&editor, replace_row), original);
        run(&mut editor, &mut screen, "3U");
        assert_eq!(practice_text(&editor, replace_row), result);
        next(&mut editor, &mut screen, "2.2 DELETION", 8);

        let deletion = row("A small cqat sits on a mbat.");
        go(&mut editor, &mut screen, deletion);
        run(&mut editor, &mut screen, "fq\u{1b}dfb\u{1b}d");
        assert_eq!(practice_text(&editor, deletion), "A small cat sits on a mat.");
        run(&mut editor, &mut screen, "jghfW\u{1b}D");
        assert_eq!(practice_text(&editor, deletion + 1), "The dog is here.");
        next(&mut editor, &mut screen, "2.3 INSERTING AND CHANGING TEXT", 9);

        let insert = row("Thecat sleeps");
        go(&mut editor, &mut screen, insert);
        run(&mut editor, &mut screen, "2l\u{1b}a \u{1b}");
        run(&mut editor, &mut screen, "ghwwcbird \u{1b}A.\u{1b}");
        assert_eq!(practice_text(&editor, insert), "The bird sleeps.");
        next(&mut editor, &mut screen, "2.4 COPYING AND PASTING", 5);

        let copy = row("apple and orange");
        go(&mut editor, &mut screen, copy);
        run(&mut editor, &mut screen, "eyglpu");
        assert_eq!(practice_text(&editor, copy), "apple and orange");
        next(&mut editor, &mut screen, "3.1 FINDING AND CHANGING MATCHES", 8);

        let search = row("A pear and a banana.");
        go(&mut editor, &mut screen, search);
        run(&mut editor, &mut screen, "2x/pear");
        wait_search(&mut editor, &mut screen);
        key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
        run(&mut editor, &mut screen, "nNscplum\u{1b}");
        assert_eq!(practice_text(&editor, search), "A plum and a banana.");
        assert_eq!(practice_text(&editor, search + 1), "A plum and another plum.");
        run(&mut editor, &mut screen, "u");
        assert_eq!(practice_text(&editor, search), "A pear and a banana.");
        assert_eq!(practice_text(&editor, search + 1), "A pear and another pear.");
        go(&mut editor, &mut screen, row("4.1 SAVING AND EXITING") + 2);
    }

    #[test]
    fn edusel_jump_back_restores_five_viewport_origins() {
        let mut editor = empty_editor();
        editor.input.set_profile(Profile::EduSel);
        editor.open_tutorial().unwrap();
        let mut screen = Screen::default();
        let run = |editor: &mut Editor, screen: &mut Screen, keys: &str| {
            for ch in keys.chars() {
                key(editor, screen, KeyCode::Char(ch), KeyModifiers::NONE);
            }
        };
        let position = |editor: &Editor| {
            let State::Ready(ready) = editor.buffer().state() else { panic!("ready"); };
            let head = ready.view.head(ready.document.text()).unwrap();
            let line = ready.document.text().line_of(head).unwrap().get();
            (line + 1, ready.view.top)
        };
        let mut expected = Vec::new();
        for line in [30u64, 60, 90, 120, 150, 180, 210] {
            run(&mut editor, &mut screen, &format!("{line}gg"));
            assert_eq!(position(&editor).0, line);
            // Put each origin at a different visible screen row.
            let top = line - 1 - (5 + line / 30);
            let State::Ready(ready) = editor.buffer_mut().state.as_mut().unwrap() else { panic!("ready"); };
            ready.view.top = top;
            if line < 210 { expected.push((line, top)); }
        }
        for origin in expected.iter().rev().take(5) {
            run(&mut editor, &mut screen, "gb");
            assert_eq!(position(&editor), *origin);
        }
        run(&mut editor, &mut screen, "gb");
        assert_eq!(position(&editor), expected[1]);
    }

    #[test]
    fn tutorial_is_verbatim_even_with_custom_keymaps() {
        let mut editor = empty_editor();
        editor.input.set_profile(Profile::EduSel);
        editor.input.keymap = crate::interaction::keymap::Keymap::parse(
            "[edusel.normal]\n\"navigate.word.next\" = \"z z\"\n",
        ).unwrap();
        editor.open_tutorial().unwrap();
        let State::Ready(ready) = editor.buffer().state() else { panic!("ready tutorial"); };
        let text = ready.document.text();
        let copy = text.read(crate::text::ByteRange::from_bytes(0, text.byte_len()).unwrap()).unwrap();
        assert_eq!(copy.as_bytes(), &include_bytes!("../../runtime/tutorial/tutorial.txt")[..]);
        assert!(!editor.buffer().dirty());
        assert_eq!(ready.view.cursors.selections().primary().head.get(), 0);
    }

    #[test]
    fn home_updates_keys_and_supports_mouse_and_small_windows() {
        let mut editor = empty_editor();
        editor.input.set_profile(Profile::EduSel);
        editor.input.keymap = crate::interaction::keymap::Keymap::parse(
            "[edusel.normal]\n\"ui.palette\" = \";\"\n",
        ).unwrap();
        let mut screen = Screen::default();
        editor.screen(&mut screen).unwrap();
        assert!(screen.home.as_ref().unwrap().items[0].shortcut.contains("; o Tab"));
        assert!(screen.home.as_ref().unwrap().items[2].shortcut.contains("; tutorial Enter"));
        let size = editor.size();
        let geometry = screen.home.as_ref().unwrap().geometry(size);
        send(&mut editor, &mut screen, Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            row: geometry.item_row(4).unwrap(), column: geometry.x, modifiers: KeyModifiers::NONE,
        }));
        assert_eq!(editor.input.profile, Profile::Vim);
        assert!(screen.home.as_ref().unwrap().items[2].shortcut.contains(":tutorial Enter"));
        send(&mut editor, &mut screen, Event::Resize(20, 4));
        let geometry = screen.home.as_ref().unwrap().geometry(editor.size());
        assert_eq!(geometry.count, 2);
        assert_eq!(geometry.first, 3);
        key(&mut editor, &mut screen, KeyCode::Up, KeyModifiers::NONE);
        key(&mut editor, &mut screen, KeyCode::Up, KeyModifiers::NONE);
        key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(editor.buffer().name(), "[Tutorial]");
        assert!(screen.home.is_none());

        let mut editor = empty_editor();
        editor.screen(&mut screen).unwrap();
        key(&mut editor, &mut screen, KeyCode::Down, KeyModifiers::NONE);
        key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(editor.buffer().name(), "[New file]");
    }

    #[test]
    fn edusel_search_navigation_scope_cancel_and_replace_undo() {
        let mut editor = empty_editor();
        editor.input.set_profile(Profile::EduSel);
        let mut screen = Screen::default();
        insert_and_select(&mut editor, "one ONE two one", &mut screen);
        let press = |editor: &mut Editor, screen: &mut Screen, ch| {
            key(editor, screen, KeyCode::Char(ch), KeyModifiers::NONE);
        };
        press(&mut editor, &mut screen, '/');
        send(&mut editor, &mut screen, Event::Text("one".into()));
        wait_search(&mut editor, &mut screen);
        assert_eq!(screen.search_matches.len(), 3);
        key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
        assert!(!editor.search.editing());
        press(&mut editor, &mut screen, 'n');
        let State::Ready(ready) = editor.buffer().state() else { panic!("ready") };
        assert_eq!(ready.view.cursors.selections().primary().range().start().get(), 0);
        press(&mut editor, &mut screen, 'N');
        let State::Ready(ready) = editor.buffer().state() else { panic!("ready") };
        assert_eq!(ready.view.cursors.selections().primary().range().start().get(), 12);
        // Reopening uses current selection as scope and selects old query
        // text. Escape restores the prior search and selection.
        press(&mut editor, &mut screen, '/');
        assert!(screen.overlay_selected_input);
        send(&mut editor, &mut screen, Event::Text("two".into()));
        wait_search(&mut editor, &mut screen);
        assert!(screen.search_matches.is_empty());
        key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(screen.search_matches.len(), 3);
        press(&mut editor, &mut screen, 's');
        let State::Ready(ready) = editor.buffer().state() else { panic!("ready") };
        assert_eq!(ready.view.cursors.selections().as_slice().len(), 3);
        press(&mut editor, &mut screen, 'c');
        press(&mut editor, &mut screen, 'x');
        press(&mut editor, &mut screen, 'y');
        key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(document_text(&editor), "xy xy two xy");
        press(&mut editor, &mut screen, 'u');
        assert_eq!(document_text(&editor), "one ONE two one");
        editor.shutdown();
    }

    #[test]
    fn adjacent_search_matches_each_receive_replacement() {
        let mut editor = empty_editor();
        editor.input.set_profile(Profile::EduSel);
        let mut screen = Screen::default();
        insert_and_select(&mut editor, "aaaa", &mut screen);
        for ch in ['s', 'a'] {
            key(&mut editor, &mut screen, KeyCode::Char(ch), KeyModifiers::NONE);
        }
        key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
        wait_search(&mut editor, &mut screen);
        let State::Ready(ready) = editor.buffer().state() else { panic!("ready") };
        assert_eq!(ready.view.cursors.selections().as_slice().len(), 4);
        for ch in ['c', 'X', 'Y'] {
            key(&mut editor, &mut screen, KeyCode::Char(ch), KeyModifiers::NONE);
        }
        key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(document_text(&editor), "XYXYXYXY");
        key(&mut editor, &mut screen, KeyCode::Char('u'), KeyModifiers::NONE);
        assert_eq!(document_text(&editor), "aaaa");
        editor.shutdown();
    }

    #[test]
    fn tab_offset_tracks_half_the_gutter_and_preserves_a_small_window() {
        let mut editor = empty_editor();
        editor.dispatch(Action::Palette).unwrap();
        let mut screen = Screen::default();
        send(&mut editor, &mut screen, Event::Text("new".into()));
        key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(screen.tabs[0].x, screen.gutter / 2);
        assert_eq!(editor.tabs(0)[0].x, 0);
        editor.size.width = 3;
        let tabs = editor.tabs(7);
        assert_eq!(tabs.len(), 1);
        assert!(tabs[0].x + tabs[0].width() < editor.size.width);
        editor.shutdown();
    }

    #[test]
    fn headless_application_uses_shared_help_palette_and_editing_in_each_profile() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.input.set_profile(profile);
            let mut screen = Screen::default();
            editor.screen(&mut screen).unwrap();
            assert!(screen.tabs.is_empty());
            assert!(screen.rows.is_empty());
            key(&mut editor, &mut screen, KeyCode::F(1), KeyModifiers::NONE);
            assert!(screen.overlay.is_some());
            let initial = overlay_geometry(&screen, editor.size()).unwrap();
            for ch in [':', 'o', 'p'] {
                key(&mut editor, &mut screen, KeyCode::Char(ch), KeyModifiers::NONE);
                assert!(editor.help.is_some() && editor.palette.is_none());
                assert_eq!(overlay_geometry(&screen, editor.size()).unwrap(), initial);
            }
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert!(editor.help.is_some() && editor.palette.is_none());
            assert!(editor.buffers.is_empty());
            assert_eq!(overlay_geometry(&screen, editor.size()).unwrap(), initial);
            key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
            assert!(screen.overlay.is_none());
            assert!(screen.tabs.is_empty());

            let mods = if profile == Profile::Classic {
                KeyModifiers::CONTROL
            } else {
                KeyModifiers::NONE
            };
            key(&mut editor, &mut screen, KeyCode::Char(':'), mods);
            assert!(screen.overlay.is_some());
            for ch in "new".chars() {
                key(
                    &mut editor,
                    &mut screen,
                    KeyCode::Char(ch),
                    KeyModifiers::NONE,
                );
            }
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert_eq!(screen.tabs.len(), 1);
            assert!(screen.overlay.is_none());
            if profile != Profile::Classic {
                key(
                    &mut editor,
                    &mut screen,
                    KeyCode::Char('i'),
                    KeyModifiers::NONE,
                );
                assert_eq!(editor.input.mode, Mode::Insert);
            }
            send(&mut editor, &mut screen, Event::Paste("Zażółć".into()));
            assert_eq!(
                screen.rows[0]
                    .glyphs
                    .iter()
                    .map(|g| g.text.as_str())
                    .collect::<String>(),
                "Zażółć"
            );
            send(&mut editor, &mut screen, Event::Resize(64, 18));
            assert_eq!(editor.size().width, 64);
            assert_eq!(editor.size().height, 18);
            editor.shutdown();
        }
    }

    #[test]
    fn command_list_geometry_and_focus_are_stable_in_each_profile() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.input.set_profile(profile);
            let mut screen = Screen::default();
            editor.screen(&mut screen).unwrap();
            let modifiers = if profile == Profile::Classic {
                KeyModifiers::CONTROL
            } else {
                KeyModifiers::NONE
            };
            key(&mut editor, &mut screen, KeyCode::Char(':'), modifiers);
            let initial = overlay_geometry(&screen, editor.size()).unwrap();
            for code in [KeyCode::Char('s'), KeyCode::Char('a'), KeyCode::Tab,
                KeyCode::Down, KeyCode::Char('🧪'), KeyCode::Backspace] {
                key(&mut editor, &mut screen, code, KeyModifiers::NONE);
                assert!(editor.palette.is_some() && editor.help.is_none());
                assert_eq!(overlay_geometry(&screen, editor.size()).unwrap(), initial);
                assert!(editor.buffers.is_empty());
            }
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert!(editor.palette.is_some());
            assert!(editor.buffers.is_empty());
            key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
            assert!(screen.overlay.is_none());
            editor.shutdown();
        }
    }

    #[test]
    fn theme_preview_is_temporary_and_commit_is_shared_in_all_profiles() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.input.set_profile(profile);
            let mut screen = Screen::default();
            editor.screen(&mut screen).unwrap();
            let original = screen.theme;
            editor.dispatch(Action::Palette).unwrap();
            send(&mut editor, &mut screen, Event::Text("set theme ".into()));
            assert_eq!(screen.theme, original);
            key(&mut editor, &mut screen, KeyCode::Down, KeyModifiers::NONE);
            assert_ne!(screen.theme, original);
            assert_eq!(editor.settings().theme, ThemeName::EduDark);
            key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
            assert_eq!(screen.theme, original);
            editor.dispatch(Action::Palette).unwrap();
            send(&mut editor, &mut screen, Event::Text("set theme edu_light".into()));
            assert_eq!(screen.theme, ThemeName::EduLight.palette());
            assert_eq!(editor.settings().theme, ThemeName::EduDark);
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert_eq!(editor.settings().theme, ThemeName::EduLight);
            assert_eq!(screen.theme, ThemeName::EduLight.palette());
            assert!(editor.palette.is_none());
            assert_eq!(editor.input.profile, profile);
            editor.shutdown();
        }
    }

    #[test]
    fn settings_palette_uses_live_editor_values_in_all_profiles() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.input.set_profile(profile);
            let mut screen = Screen::default();
            editor.screen(&mut screen).unwrap();
            let modifiers = if profile == Profile::Classic {
                KeyModifiers::CONTROL
            } else {
                KeyModifiers::NONE
            };
            key(&mut editor, &mut screen, KeyCode::Char(':'), modifiers);
            send(&mut editor, &mut screen, Event::Text("set hints off".into()));
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert!(!editor.hints);
            assert!(editor.palette.is_none());
            assert_eq!(editor.input.profile, profile);
            key(&mut editor, &mut screen, KeyCode::Char(':'), modifiers);
            send(&mut editor, &mut screen, Event::Text("set".into()));
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            let rows = screen.overlay.as_ref().unwrap();
            assert!(rows.iter().any(|r| r.starts_with("hints") && r.contains("off")));
            assert!(rows.iter().any(|r| r.starts_with("profile")
                && r.contains(profile.name().to_ascii_lowercase().as_str())));
            key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
            key(&mut editor, &mut screen, KeyCode::Char(':'), modifiers);
            send(&mut editor, &mut screen, Event::Text("set profile edusel".into()));
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert_eq!(editor.input.profile, Profile::EduSel);
            assert!(editor.palette.is_none());
            assert!(editor.buffers.is_empty());
            editor.shutdown();
        }
    }

    #[test]
    fn help_has_no_palette_entry_point() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.input.set_profile(profile);
            let mut screen = Screen::default();
            editor.screen(&mut screen).unwrap();
            let modifiers = if profile == Profile::Classic {
                KeyModifiers::CONTROL
            } else {
                KeyModifiers::NONE
            };
            key(&mut editor, &mut screen, KeyCode::Char(':'), modifiers);
            send(&mut editor, &mut screen, Event::Text("shortcuts".into()));
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert!(editor.help.is_none() && editor.palette.is_some());
            assert!(screen.overlay.as_ref().unwrap().iter().any(|row|
                row.contains("Unknown or not yet implemented command")));
            key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
            key(&mut editor, &mut screen, KeyCode::F(1), KeyModifiers::NONE);
            assert!(editor.help.is_some() && editor.palette.is_none());
            send(&mut editor, &mut screen, Event::Text("shortcuts".into()));
            assert!(!screen.overlay.as_ref().unwrap().iter().any(|row|
                row.contains("Show all shortcuts")));
            key(&mut editor, &mut screen, KeyCode::F(1), KeyModifiers::NONE);
            assert!(editor.help.is_none());
            editor.shutdown();
        }
    }

    #[test]
    fn headless_key_diagnostic_accepts_host_description_without_inserting_paste() {
        let mut editor = empty_editor();
        let mut screen = Screen::default();
        editor.key_events = Some(VecDeque::new());
        editor.screen(&mut screen).unwrap();
        editor
            .event(
                Event::Key(KeyEvent::new(KeyCode::Other, KeyModifiers::NONE)),
                &screen,
                Some("Press: Insert KeyModifiers(0x0)"),
            )
            .unwrap();
        send(&mut editor, &mut screen, Event::Paste("secret".into()));
        let rows = screen.overlay.as_ref().unwrap();
        assert!(
            rows.iter()
                .any(|line| line == "Press: Insert KeyModifiers(0x0)")
        );
        assert!(
            rows.iter()
                .any(|line| line == "Paste: 6 bytes (not inserted)")
        );
        assert!(!rows.iter().any(|line| line.contains("secret")));
        assert!(screen.tabs.is_empty());
        key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
        assert!(screen.overlay.is_none());
        assert!(!editor.diagnostic_active());
        editor.shutdown();
    }

    #[test]
    fn native_close_requests_keep_dirty_documents_until_confirmation() {
        let mut editor = empty_editor();
        let mut screen = Screen::default();
        editor.dispatch(Action::New).unwrap();
        editor.screen(&mut screen).unwrap();
        send(&mut editor, &mut screen, Event::Paste("unsaved".into()));
        editor.request_quit();
        assert!(editor.running());
        assert!(matches!(editor.prompt(), Some(Prompt::Quit)));
        editor.request_quit();
        assert!(matches!(editor.prompt(), Some(Prompt::Quit)));
        key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
        assert!(editor.running());
        assert!(editor.prompt().is_none());
        assert!(editor.buffer().dirty());
        editor.request_quit();
        key(
            &mut editor,
            &mut screen,
            KeyCode::Char('d'),
            KeyModifiers::NONE,
        );
        assert!(!editor.running());
        editor.shutdown();
    }

    #[derive(Clone, Default)]
    struct FakeClipboard(std::rc::Rc<std::cell::RefCell<String>>);
    impl crate::app::SystemClipboard for FakeClipboard {
        fn get_text(&mut self) -> Result<String, String> {
            Ok(self.0.borrow().clone())
        }
        fn set_text(&mut self, text: &str) -> Result<(), String> {
            self.0.replace(text.to_owned());
            Ok(())
        }
    }

    fn document_text(editor: &Editor) -> String {
        let crate::app::State::Ready(ready) = editor.buffer().state() else {
            panic!("ready document");
        };
        let text = ready.document.text();
        text.read(crate::text::ByteRange::from_bytes(0, text.byte_len()).unwrap())
            .unwrap()
    }

    fn insert_and_select(editor: &mut Editor, value: &str, screen: &mut Screen) {
        editor.dispatch(Action::New).unwrap();
        editor
            .dispatch(Action::Command(Command::InsertText {
                text: value.into(),
                group: None,
            }))
            .unwrap();
        editor
            .dispatch(Action::Command(Command::SelectAll))
            .unwrap();
        editor.screen(screen).unwrap();
    }

    #[test]
    fn help_cannot_execute_commands_or_open_another_overlay() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.input.set_profile(profile);
            let mut screen = Screen::default();
            insert_and_select(&mut editor, "unsaved text", &mut screen);
            let crate::app::State::Ready(ready) = editor.buffer().state() else { panic!("ready document"); };
            let before = ready.view.cursors.selections().clone();
            let version = ready.document.version();
            let mode = editor.input.mode;
            key(&mut editor, &mut screen, KeyCode::F(1), KeyModifiers::NONE);
            for query in [":", ":q!", ":qa!", "d", "u", "Space h", "F4", "Ctrl+s"] {
                key(&mut editor, &mut screen, KeyCode::Delete, KeyModifiers::NONE);
                send(&mut editor, &mut screen, Event::Text(query.into()));
                for code in [KeyCode::Tab, KeyCode::Enter, KeyCode::Enter] {
                    key(&mut editor, &mut screen, code, KeyModifiers::NONE);
                }
                assert!(editor.help.is_some());
                assert!(editor.palette.is_none() && editor.history_picker.is_none());
            }
            for (code, mods) in [
                (KeyCode::Char(':'), KeyModifiers::CONTROL),
                (KeyCode::Char('v'), KeyModifiers::CONTROL),
                (KeyCode::Char('s'), KeyModifiers::CONTROL),
                (KeyCode::Char('q'), KeyModifiers::CONTROL),
                (KeyCode::F(4), KeyModifiers::NONE),
            ] {
                key(&mut editor, &mut screen, code, mods);
                assert!(editor.help.is_some());
                assert_eq!(editor.input.profile, profile);
                assert_eq!(editor.input.mode, mode);
            }
            key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
            assert!(screen.overlay.is_none());
            assert_eq!(editor.buffers.len(), 1);
            assert!(editor.running());
            assert_eq!(document_text(&editor), "unsaved text");
            let crate::app::State::Ready(ready) = editor.buffer().state() else { panic!("ready document"); };
            assert_eq!(ready.document.version(), version);
            assert_eq!(ready.view.cursors.selections(), &before);
            assert!(editor.buffer().dirty());
        }
    }

    #[test]
    fn open_line_keys_and_enter_work_in_all_profiles() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.input.set_profile(profile);
            let mut screen = Screen::default();
            insert_and_select(&mut editor, "  alpha", &mut screen);
            editor.dispatch(Action::Command(Command::BeforeSelection)).unwrap();
            let classic = profile == Profile::Classic;
            let (below, mods) = if classic {
                (KeyCode::Enter, KeyModifiers::CONTROL)
            } else {
                (KeyCode::Char('o'), KeyModifiers::NONE)
            };
            key(&mut editor, &mut screen, below, mods);
            assert_eq!(document_text(&editor), "  alpha\n  ");
            assert!(classic || editor.input.mode == Mode::Insert);
            key(&mut editor, &mut screen, KeyCode::Char('x'), KeyModifiers::NONE);
            if !classic {
                key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
            }
            let (above, mods) = if classic {
                (KeyCode::Enter, KeyModifiers::CONTROL | KeyModifiers::SHIFT)
            } else {
                (KeyCode::Char('O'), KeyModifiers::SHIFT)
            };
            key(&mut editor, &mut screen, above, mods);
            assert_eq!(document_text(&editor), "  alpha\n  \n  x");
            assert!(classic || editor.input.mode == Mode::Insert);
            key(&mut editor, &mut screen, KeyCode::Char('y'), KeyModifiers::NONE);
            assert_eq!(document_text(&editor), "  alpha\n  y\n  x");
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert_eq!(document_text(&editor), "  alpha\n  y\n  \n  x");
        }
    }

    #[test]
    fn both_clipboards_and_system_paste_use_shared_profile_bindings() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let fake = FakeClipboard::default();
            let mut editor = empty_editor();
            editor.set_system_clipboard(Box::new(fake.clone()));
            editor.input.set_profile(profile);
            let mut screen = Screen::default();
            insert_and_select(&mut editor, "ąβ", &mut screen);
            let (code, mods) = if profile == Profile::Classic {
                (KeyCode::Char('c'), KeyModifiers::CONTROL)
            } else {
                (KeyCode::Char('y'), KeyModifiers::NONE)
            };
            key(&mut editor, &mut screen, code, mods);
            assert_eq!(fake.0.borrow().as_str(), "ąβ");
            assert_eq!(editor.clipboard.internal.as_deref(), Some("ąβ"));
            fake.0.replace("外".into()); // an external application copied new text
            if profile == Profile::Classic {
                key(
                    &mut editor,
                    &mut screen,
                    KeyCode::Char('v'),
                    KeyModifiers::CONTROL,
                );
                assert_eq!(document_text(&editor), "外");
            } else {
                key(
                    &mut editor,
                    &mut screen,
                    KeyCode::Char(' '),
                    KeyModifiers::NONE,
                );
                key(
                    &mut editor,
                    &mut screen,
                    KeyCode::Char('p'),
                    KeyModifiers::NONE,
                );
                assert_eq!(document_text(&editor), "ąβ外");
            }
            assert_eq!(editor.clipboard.internal.as_deref(), Some("ąβ"));
            editor
                .dispatch(Action::Command(Command::Undo { count: 1 }))
                .unwrap();
            assert_eq!(document_text(&editor), "ąβ");
            editor.shutdown();
        }
    }

    #[test]
    fn edusel_mouse_selection_y_publishes_to_both_clipboards() {
        let fake = FakeClipboard::default();
        let mut editor = empty_editor();
        editor.set_system_clipboard(Box::new(fake.clone()));
        editor.input.set_profile(Profile::EduSel);
        let mut screen = Screen::default();
        insert_and_select(&mut editor, "apple and orange", &mut screen);
        let x = screen.gutter;
        for (kind, column) in [
            (MouseEventKind::Down(MouseButton::Left), x),
            (MouseEventKind::Drag(MouseButton::Left), x + 5),
            (MouseEventKind::Up(MouseButton::Left), x + 5),
        ] {
            send(&mut editor, &mut screen, Event::Mouse(MouseEvent {
                kind, column, row: 1, modifiers: KeyModifiers::NONE,
            }));
        }
        assert_eq!(editor.buffer().selected_text().unwrap().as_deref(), Some("apple"));
        key(&mut editor, &mut screen, KeyCode::Char('y'), KeyModifiers::NONE);
        assert_eq!(editor.clipboard.internal.as_deref(), Some("apple"));
        assert_eq!(fake.0.borrow().as_str(), "apple");
        assert_eq!(editor.buffer().message, "Copied to both clipboards");
        send(&mut editor, &mut screen, Event::FocusLost);
        send(&mut editor, &mut screen, Event::FocusGained);
        key(&mut editor, &mut screen, KeyCode::Char('p'), KeyModifiers::NONE);
        assert_eq!(document_text(&editor), "appleapple and orange");
        key(&mut editor, &mut screen, KeyCode::Char('u'), KeyModifiers::NONE);
        assert_eq!(document_text(&editor), "apple and orange");
        assert_eq!(fake.0.borrow().as_str(), "apple");
    }

    #[test]
    fn edusel_copy_recovers_after_a_transient_native_failure() {
        struct FailOnce {
            fail: bool,
            inner: FakeClipboard,
        }
        impl crate::app::SystemClipboard for FailOnce {
            fn get_text(&mut self) -> Result<String, String> {
                crate::app::SystemClipboard::get_text(&mut self.inner)
            }
            fn set_text(&mut self, text: &str) -> Result<(), String> {
                if std::mem::replace(&mut self.fail, false) {
                    Err("temporarily unavailable".into())
                } else {
                    crate::app::SystemClipboard::set_text(&mut self.inner, text)
                }
            }
        }
        let fake = FakeClipboard::default();
        let mut editor = empty_editor();
        editor.set_system_clipboard(Box::new(FailOnce { fail: true, inner: fake.clone() }));
        editor.input.set_profile(Profile::EduSel);
        let mut screen = Screen::default();
        insert_and_select(&mut editor, "apple", &mut screen);
        key(&mut editor, &mut screen, KeyCode::Char('y'), KeyModifiers::NONE);
        assert!(editor.buffer().message.contains("temporarily unavailable"));
        assert_eq!(editor.clipboard.internal.as_deref(), Some("apple"));
        assert!(fake.0.borrow().is_empty());
        key(&mut editor, &mut screen, KeyCode::Char('y'), KeyModifiers::NONE);
        assert_eq!(editor.buffer().message, "Copied to both clipboards");
        assert_eq!(fake.0.borrow().as_str(), "apple");
    }

    #[test]
    fn cut_and_internal_paste_work_without_a_native_clipboard() {
        let mut editor = empty_editor();
        let mut screen = Screen::default();
        insert_and_select(&mut editor, "selected", &mut screen);
        key(
            &mut editor,
            &mut screen,
            KeyCode::Char('x'),
            KeyModifiers::CONTROL,
        );
        assert_eq!(document_text(&editor), "");
        assert_eq!(editor.clipboard.internal.as_deref(), Some("selected"));
        editor
            .dispatch(Action::Clipboard(ClipboardOp::InternalReplace))
            .unwrap();
        assert_eq!(document_text(&editor), "selected");
        assert!(
            editor
                .dispatch(Action::Clipboard(ClipboardOp::SystemReplace))
                .is_err()
        );
        assert_eq!(document_text(&editor), "selected");
        editor
            .dispatch(Action::Command(Command::Undo { count: 1 }))
            .unwrap();
        assert_eq!(document_text(&editor), "");
        editor
            .dispatch(Action::Command(Command::Undo { count: 1 }))
            .unwrap();
        assert_eq!(document_text(&editor), "selected");
        assert_eq!(editor.clipboard.internal.as_deref(), Some("selected"));
        editor.shutdown();
    }

    #[test]
    fn relative_paste_keeps_graphemes_and_is_one_undo_step() {
        let mut editor = empty_editor();
        let mut screen = Screen::default();
        insert_and_select(&mut editor, "a\u{301}b", &mut screen);
        editor
            .dispatch(Action::Command(Command::BeforeSelection))
            .unwrap();
        editor.clipboard.internal = Some("X".into());
        editor
            .dispatch(Action::Clipboard(ClipboardOp::InternalAfter))
            .unwrap();
        assert_eq!(document_text(&editor), "a\u{301}Xb");
        editor
            .dispatch(Action::Command(Command::Undo { count: 1 }))
            .unwrap();
        assert_eq!(document_text(&editor), "a\u{301}b");
        editor
            .dispatch(Action::Clipboard(ClipboardOp::InternalBefore))
            .unwrap();
        assert_eq!(document_text(&editor), "Xa\u{301}b");
        editor.shutdown();
    }

    #[test]
    fn opening_history_imports_external_content_once_without_paste_or_internal_change() {
        let fake = FakeClipboard::default();
        let mut editor = empty_editor();
        editor.set_system_clipboard(Box::new(fake.clone()));
        let mut screen = Screen::default();
        insert_and_select(&mut editor, "internal", &mut screen);
        editor.dispatch(Action::Clipboard(ClipboardOp::Copy)).unwrap();
        fake.0.replace("from browser".into());
        assert_eq!(editor.clipboard.history.texts(), ["internal"]);
        editor.dispatch(Action::Clipboard(ClipboardOp::History)).unwrap();
        editor.screen(&mut screen).unwrap();
        assert!(screen.overlay.as_ref().unwrap().iter().any(|r| r.contains("from browser")));
        assert_eq!(editor.clipboard.history.texts(), ["from browser", "internal"]);
        assert_eq!(document_text(&editor), "internal");
        assert_eq!(editor.clipboard.internal.as_deref(), Some("internal"));
        assert_eq!(fake.0.borrow().as_str(), "from browser");
        key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
        editor.dispatch(Action::Clipboard(ClipboardOp::History)).unwrap();
        editor.screen(&mut screen).unwrap();
        assert_eq!(editor.clipboard.history.texts(), ["from browser", "internal"]);
        // Clearing/removing an entry does not immediately re-import it.
        key(&mut editor, &mut screen, KeyCode::Char('k'), KeyModifiers::CONTROL);
        assert!(editor.clipboard.history.texts().is_empty());
        key(&mut editor, &mut screen, KeyCode::Esc, KeyModifiers::NONE);
        editor.dispatch(Action::Clipboard(ClipboardOp::History)).unwrap();
        assert!(editor.clipboard.history.texts().is_empty());
        fake.0.replace("next external".into());
        editor.dispatch(Action::Clipboard(ClipboardOp::History)).unwrap();
        assert_eq!(editor.clipboard.history.texts(), ["next external"]);
        assert_eq!(document_text(&editor), "internal");
        editor.shutdown();
    }

    #[test]
    fn ruler_resolves_for_active_file_and_global_override_is_independent_of_wrap() {
        let mut editor = empty_editor();
        let root = std::env::temp_dir().join(format!("edutor-ruler-{}-{:?}",
            std::process::id(), std::thread::current().id()));
        editor.open(Some(root.join("script.py"))).unwrap();
        editor.open(Some(root.join("guide.md"))).unwrap();
        editor.open(Some(root.join("data.csv"))).unwrap();
        let mut screen = Screen::default();
        for (index, expected) in [(0, Some(79)), (1, Some(120)), (2, None)] {
            editor.switch(index);
            editor.screen(&mut screen).unwrap();
            assert_eq!(screen.ruler, expected);
        }
        editor.apply_config(Ok(Snapshot { ruler: Ruler::Column(83), ..Snapshot::default() }));
        editor.screen(&mut screen).unwrap();
        assert_eq!(screen.ruler, Some(83));
        editor.apply_config(Ok(Snapshot { ruler: Ruler::Column(0), ..Snapshot::default() }));
        editor.screen(&mut screen).unwrap();
        assert_eq!(screen.ruler, None);
        editor.shutdown();
    }

    #[test]
    fn auto_wrap_resolves_each_buffer_and_manual_override_is_reversible() {
        use crate::interaction::settings::WrapMode;
        let mut editor = empty_editor();
        let root = std::env::temp_dir().join(format!("edutor-auto-{}-{:?}",
            std::process::id(), std::thread::current().id()));
        editor.apply_config(Ok(Snapshot { wrap: WrapPolicy::Auto, wrap_width: 79, ..Snapshot::default() }));
        editor.open(Some(root.join("script.py"))).unwrap();
        editor.open(Some(root.join("guide.md"))).unwrap();
        editor.open(Some(root.join("data.csv"))).unwrap();
        let resolved = |editor: &Editor| {
            editor.buffers.iter().map(|buffer| {
                let crate::app::State::Ready(ready) = buffer.state() else { panic!("expected ready new buffer"); };
                (ready.view.wrap, ready.view.wrap_width)
            }).collect::<Vec<_>>()
        };
        let automatic = [(WrapMode::Off, 0), (WrapMode::Word, 120), (WrapMode::Off, 0)];
        assert_eq!(resolved(&editor), automatic);
        let mut screen = Screen::default();
        editor.dispatch(Action::Palette).unwrap();
        send(&mut editor, &mut screen, Event::Text("set wrap char".into()));
        key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(resolved(&editor), [(WrapMode::Char, 79); 3]);
        editor.dispatch(Action::Palette).unwrap();
        send(&mut editor, &mut screen, Event::Text("set wrap auto".into()));
        key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(resolved(&editor), automatic);
        // The same reclassification used after a successful Save As.
        editor.buffers[0].path = Some(root.join("script.txt"));
        editor.buffers[0].refresh_wrap();
        assert_eq!(resolved(&editor)[0], (WrapMode::Word, 120));
        editor.shutdown();
    }

    #[test]
    fn wrap_setting_uses_shared_screen_in_every_profile_and_new_buffer() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.apply_config(Ok(Snapshot { profile, ..Snapshot::default() }));
            let mut screen = Screen::default();
            let source = "alpha beta gamma\nend";
            insert_and_select(&mut editor, source, &mut screen);
            editor.dispatch(Action::Command(Command::Move {
                motion: crate::commands::Motion::GoToLine(0),
                behavior: crate::commands::SelectionBehavior::Move,
                count: 1,
            })).unwrap();
            send(&mut editor, &mut screen, Event::Resize(11, 8));
            assert_eq!(screen.rows.len(), 2);
            editor.dispatch(Action::Palette).unwrap();
            send(&mut editor, &mut screen, Event::Text("set wrap word".into()));
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert_eq!(editor.wrap, WrapPolicy::Word);
            assert_eq!(screen.rows.len(), 4);
            assert_eq!(screen.rows.iter().map(|r| r.number).collect::<Vec<_>>(),
                [Some(1), None, None, Some(1)]);
            assert_eq!(document_text(&editor), source);
            insert_and_select(&mut editor, source, &mut screen);
            assert_eq!(screen.rows.len(), 4);
            editor.dispatch(Action::Palette).unwrap();
            send(&mut editor, &mut screen, Event::Text("set wrap off".into()));
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert_eq!(editor.wrap, WrapPolicy::Off);
            assert_eq!(screen.rows.len(), 2);
            assert_eq!(document_text(&editor), source);
            editor.shutdown();
        }
    }

    #[test]
    fn configuration_and_set_share_number_policy_across_buffers_and_profiles() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.apply_config(Ok(Snapshot { profile, ..Snapshot::default() }));
            let mut screen = Screen::default();
            insert_and_select(&mut editor, "a\nb\nc\nd", &mut screen);
            let goto = Action::Command(Command::Move {
                motion: crate::commands::Motion::GoToLine(2),
                behavior: crate::commands::SelectionBehavior::Move,
                count: 1,
            });
            editor.dispatch(goto).unwrap();
            editor.screen(&mut screen).unwrap();
            assert_eq!(screen.rows.iter().map(|r| r.number).collect::<Vec<_>>(),
                [Some(2), Some(1), Some(3), Some(1)]);
            editor.dispatch(Action::Palette).unwrap();
            send(&mut editor, &mut screen, Event::Text("set numbers off".into()));
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert_eq!(editor.numbers, Numbers::Off);
            assert_eq!(screen.gutter, 0);
            assert!(screen.rows.iter().all(|r| r.number.is_none()));
            assert_eq!(document_text(&editor), "a\nb\nc\nd");
            assert!(screen.rows[2].cursor_x.is_some());
            editor.dispatch(Action::New).unwrap();
            editor.screen(&mut screen).unwrap();
            assert_eq!(screen.gutter, 0);
            assert_eq!(screen.rows[0].number, None);
            editor.apply_config(Err("invalid config".into()));
            assert_eq!(editor.numbers, Numbers::Off);
            assert_eq!(editor.settings().profile, profile);
            editor.apply_config(Ok(Snapshot { profile, numbers: Numbers::Absolute, ..Snapshot::default() }));
            editor.switch(0);
            editor.screen(&mut screen).unwrap();
            assert_eq!(screen.rows.iter().map(|r| r.number).collect::<Vec<_>>(),
                [Some(1), Some(2), Some(3), Some(4)]);
            assert_eq!(document_text(&editor), "a\nb\nc\nd");
            assert!(editor.config_error.is_empty());
            editor.shutdown();
        }
    }

    #[test]
    fn deleted_ranges_and_external_reads_share_history_without_touching_system_or_undo() {
        let fake = FakeClipboard::default();
        let mut editor = empty_editor();
        editor.set_system_clipboard(Box::new(fake.clone()));
        let mut screen = Screen::default();
        insert_and_select(&mut editor, "A", &mut screen);
        editor.dispatch(Action::Clipboard(ClipboardOp::Copy)).unwrap();
        fake.0.replace("B".into());
        insert_and_select(&mut editor, "C", &mut screen);
        editor.dispatch(Action::Command(Command::Delete {
            direction: Direction::Forward, count: 1, group: None,
        })).unwrap();
        assert_eq!(document_text(&editor), "");
        assert_eq!(editor.clipboard.internal.as_deref(), Some("C"));
        assert_eq!(fake.0.borrow().as_str(), "B");
        assert_eq!(editor.clipboard.history.texts(), vec!["C", "A"]);
        editor.dispatch(Action::Command(Command::Undo { count: 1 })).unwrap();
        assert_eq!(document_text(&editor), "C");
        assert_eq!(editor.clipboard.history.texts(), vec!["C", "A"]);
        editor.dispatch(Action::Clipboard(ClipboardOp::SystemReplace)).unwrap();
        assert_eq!(document_text(&editor), "B");
        assert_eq!(editor.clipboard.internal.as_deref(), Some("C"));
        assert_eq!(editor.clipboard.history.texts(), vec!["B", "C", "A"]);
        editor.shutdown();
    }

    #[test]
    fn consecutive_single_caret_deletions_join_history_in_source_order_only() {
        for (direction, go_to, expected, last) in [
            (Direction::Backward, Command::AfterSelection, "aβ🙂", "a"),
            (Direction::Forward, Command::BeforeSelection, "aβ🙂", "🙂"),
        ] {
            let fake = FakeClipboard::default();
            fake.0.replace("external".into());
            let mut editor = empty_editor();
            editor.set_system_clipboard(Box::new(fake.clone()));
            let mut screen = Screen::default();
            insert_and_select(&mut editor, "aβ🙂", &mut screen);
            editor.dispatch(Action::Command(go_to)).unwrap();
            for _ in 0..3 {
                editor.dispatch(Action::Command(Command::Delete {
                    direction, count: 1, group: None,
                })).unwrap();
            }
            assert_eq!(document_text(&editor), "");
            assert_eq!(editor.clipboard.history.texts(), vec![expected]);
            assert_eq!(editor.clipboard.internal.as_deref(), Some(last));
            assert_eq!(fake.0.borrow().as_str(), "external");
            // Undo is not coalesced with clipboard history, nor does it
            // allow a later delete to extend the former run.
            editor.dispatch(Action::Command(Command::Undo { count: 1 })).unwrap();
            editor.dispatch(Action::Command(Command::Delete {
                direction, count: 1, group: None,
            })).unwrap();
            assert_eq!(editor.clipboard.history.texts(), vec![last, expected]);
            editor.shutdown();
        }
    }

    #[test]
    fn navigation_and_explicit_selection_break_the_deletion_run() {
        let mut editor = empty_editor();
        let mut screen = Screen::default();
        insert_and_select(&mut editor, "abcd", &mut screen);
        editor.dispatch(Action::Command(Command::BeforeSelection)).unwrap();
        let delete = || Action::Command(Command::Delete {
            direction: Direction::Forward, count: 1, group: None,
        });
        editor.dispatch(delete()).unwrap();
        editor.dispatch(Action::Command(Command::CancelSelection)).unwrap();
        editor.dispatch(delete()).unwrap();
        assert_eq!(editor.clipboard.history.texts(), vec!["b", "a"]);
        editor.dispatch(Action::Command(Command::SelectAll)).unwrap();
        editor.dispatch(delete()).unwrap();
        assert_eq!(editor.clipboard.history.texts(), vec!["cd", "b", "a"]);
        editor.shutdown();
    }

    #[test]
    fn history_picker_uses_same_keyboard_and_retrieves_exact_text_in_all_profiles() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut editor = empty_editor();
            editor.input.set_profile(profile);
            let mut screen = Screen::default();
            insert_and_select(&mut editor, "old\n界", &mut screen);
            editor.dispatch(Action::Clipboard(ClipboardOp::Copy)).unwrap();
            insert_and_select(&mut editor, "new", &mut screen);
            editor.dispatch(Action::Clipboard(ClipboardOp::Copy)).unwrap();
            editor.dispatch(Action::Clipboard(ClipboardOp::Cut)).unwrap();
            assert_eq!(document_text(&editor), "");
            if profile == Profile::Classic {
                editor.dispatch(Action::Palette).unwrap();
                for c in "history".chars() {
                    key(&mut editor, &mut screen, KeyCode::Char(c), KeyModifiers::NONE);
                }
                key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            } else {
                key(&mut editor, &mut screen, KeyCode::Char(' '), KeyModifiers::NONE);
                key(&mut editor, &mut screen, KeyCode::Char('h'), KeyModifiers::NONE);
            }
            assert!(editor.history_picker.is_some());
            for c in "old".chars() {
                key(&mut editor, &mut screen, KeyCode::Char(c), KeyModifiers::NONE);
            }
            key(&mut editor, &mut screen, KeyCode::Char('p'), KeyModifiers::CONTROL);
            key(&mut editor, &mut screen, KeyCode::Char('k'), KeyModifiers::CONTROL);
            assert_eq!(editor.clipboard.history.texts(), vec!["old\n界"]);
            key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
            assert!(editor.history_picker.is_none());
            assert_eq!(document_text(&editor), "old\n界");
            editor.dispatch(Action::Command(Command::Undo { count: 1 })).unwrap();
            assert_eq!(document_text(&editor), "");
            assert_eq!(editor.clipboard.history.texts(), vec!["old\n界"]);
            editor.shutdown();
        }
    }

    #[test]
    fn history_captures_counted_delete_and_replacement_but_not_unchanged_or_rejected_edits() {
        let mut editor = empty_editor();
        let mut screen = Screen::default();
        insert_and_select(&mut editor, "aβ🙂z", &mut screen);
        editor.dispatch(Action::Command(Command::BeforeSelection)).unwrap();
        editor.dispatch(Action::Command(Command::Delete {
            direction: Direction::Forward, count: 3, group: None,
        })).unwrap();
        assert_eq!(document_text(&editor), "z");
        assert_eq!(editor.clipboard.internal.as_deref(), Some("aβ🙂"));
        editor.dispatch(Action::Command(Command::SelectAll)).unwrap();
        editor.dispatch(Action::Command(Command::InsertText { text: "z".into(), group: None })).unwrap();
        assert_eq!(editor.clipboard.history.texts(), vec!["aβ🙂"]);
        editor.dispatch(Action::Command(Command::SelectAll)).unwrap();
        editor.dispatch(Action::Command(Command::InsertText { text: "x".into(), group: None })).unwrap();
        assert_eq!(editor.clipboard.history.texts(), vec!["z", "aβ🙂"]);
        let crate::app::State::Ready(ready) = editor.buffer_mut().state.as_mut().unwrap() else { panic!("ready") };
        ready.document.set_read_only(true);
        assert!(editor.dispatch(Action::Command(Command::Delete {
            direction: Direction::Backward, count: 1, group: None,
        })).is_err());
        assert_eq!(editor.clipboard.history.texts(), vec!["z", "aβ🙂"]);
        editor.shutdown();
    }

    #[test]
    fn native_committed_text_is_not_mistaken_for_external_clipboard_content() {
        let mut editor = empty_editor();
        let mut screen = Screen::default();
        insert_and_select(&mut editor, "old", &mut screen);
        send(&mut editor, &mut screen, Event::Text("界🙂".into()));
        assert_eq!(document_text(&editor), "界🙂");
        assert_eq!(editor.clipboard.history.texts(), vec!["old"]);
        send(&mut editor, &mut screen, Event::Text("abc".into()));
        assert_eq!(document_text(&editor), "界🙂abc");
        assert_eq!(editor.clipboard.history.texts(), vec!["old"]);
        editor.shutdown();
    }

    #[test]
    fn system_paste_into_palette_is_text_not_an_editor_command() {
        let fake = FakeClipboard::default();
        fake.0.replace("new".into());
        let mut editor = empty_editor();
        editor.set_system_clipboard(Box::new(fake));
        let mut screen = Screen::default();
        editor.dispatch(Action::Palette).unwrap();
        editor.screen(&mut screen).unwrap();
        key(
            &mut editor,
            &mut screen,
            KeyCode::Char('v'),
            KeyModifiers::CONTROL,
        );
        assert!(screen.tabs.is_empty());
        key(&mut editor, &mut screen, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(screen.tabs.len(), 1);
        editor.shutdown();
    }
}
