//! One palette state machine and command catalog. Command text is distinct
//! from arguments; completion never implicitly executes a search match.
use super::{
    frame::overlay_capacity,
    layout::Size,
    menu,
    paths,
    search_list::{self, Browse},
};
use crate::interaction::events::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use crate::matching::{natural_cmp, rank};
use crate::presentation::theme::ThemeName;
use crate::interaction::selection::{cycle_index, visible_start};
use crate::interaction::settings::{Change as SettingChange, Setting, Snapshot};
use std::path::PathBuf;

use crate::interaction::palette::{Arg, ENTRIES, Entry, entry, lookup};
pub(super) use crate::interaction::palette::{Id, description, description_aliases, family, name};
use Id::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CommandRow {
    id: Id,
    argument_variant: bool,
}
type SearchRow = search_list::Row<CommandRow>;

fn command_search(query: &str) -> (Vec<SearchRow>, &str) {
    let entries = ENTRIES.iter().flat_map(|e| {
        let row = |syntax: &'static str, description: &'static str, argument_variant: bool| {
            search_list::Entry::new(description, syntax, CommandRow { id: e.id, argument_variant })
                .with_family(family(e.id, argument_variant))
                .with_aliases(description_aliases(e.id))
        };
        std::iter::once(row(e.syntax, e.description, false))
            .chain(e.argument_usage.map(|(syntax, description)| row(syntax, description, true)))
    }).collect();
    search_list::search(entries, query.trim(), None,
        |e| search_list::action_order(e.description), |_| false)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Value {
    None,
    Path(PathBuf),
    Paths(Vec<PathBuf>),
    Number(u64),
    Setting(SettingChange),
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Invocation {
    pub id: Id,
    pub value: Value,
}
pub(super) enum Outcome {
    Stay,
    Cancel,
    Run(Invocation),
}

struct Cycle {
    query: String,
    index: usize,
}
#[derive(Default)]
pub(super) struct Palette {
    input: String,
    command: Option<Id>,
    cycle: Option<Cycle>,
    browse: Browse,
    listing: Option<paths::Listing>,
    pending_tabs: Vec<bool>,
    fixed_command: bool,
    caret: usize,
    pending_enter: bool,
    error: String,
    selection: crate::interaction::selection::ListSelection,
    settings: Snapshot,
}
impl Palette {
    pub fn with_settings(settings: Snapshot) -> Self {
        Self { settings, ..Self::default() }
    }

    /// Use the same candidate as Enter, without applying or persisting it.
    pub fn preview_theme(&self) -> Option<ThemeName> {
        if self.command != Some(Set) { return None; }
        let (setting, value) = setting_parts(&self.input)?;
        if let SettingChange::Theme(theme) = setting.parse(value.trim())? {
            Some(theme)
        } else { None }
    }

    pub fn update_settings(&mut self, settings: Snapshot) {
        self.settings = settings;
    }

    pub fn arguments(id: Id) -> Self {
        let mut p = Self::default();
        p.begin_arguments(id);
        p.fixed_command = true;
        p
    }
    fn begin_arguments(&mut self, id: Id) {
        self.selection = Default::default();
        self.command = Some(id);
        self.input.clear();
        self.caret = 0;
        self.cycle = None;
        self.browse.reset();
        self.pending_tabs.clear();
        self.pending_enter = false;
        self.error.clear();
        self.update_listing();
    }
    fn update_listing(&mut self) {
        if self
            .command
            .is_some_and(|id| matches!(entry(id).arg, Arg::Path { .. }))
        {
            paths::Listing::update(&mut self.listing, &self.input);
        }
    }
    fn changed(&mut self) {
        self.selection = Default::default();
        self.cycle = None;
        self.browse.reset();
        self.pending_tabs.clear();
        self.pending_enter = false;
        self.error.clear();
        self.update_listing();
    }
    fn type_char(&mut self, ch: char) {
        if ch == ' '
            && self.caret == self.input.len()
            && self.command.is_none()
            && self.browse.focus.is_none()
            && let Some(e) = lookup(&self.input)
            && e.arg != Arg::None
        {
            self.begin_arguments(e.id);
            return;
        }
        self.input.insert(self.caret, ch);
        self.caret += ch.len_utf8();
        self.changed();
    }
    fn query(&self) -> &str {
        self.cycle.as_ref().map_or(&self.input, |c| &c.query)
    }
    fn values(&self) -> Vec<String> {
        let q = self.query();
        let Some(id) = self.command else {
            return Vec::new();
        };
        match entry(id).arg {
            Arg::Path { .. } => self
                .listing
                .as_ref()
                .map_or_else(Vec::new, |l| l.candidates(q)),
            Arg::Settings => setting_values(q),
            _ => Vec::new(),
        }
    }
    fn setting_values_for(&mut self, setting: Setting) {
        self.input = format!("{} ", setting.name());
        self.caret = self.input.len();
        self.changed();
    }

    fn next_index(&self, len: usize, backwards: bool) -> usize {
        cycle_index(self.cycle.as_ref().map(|c| c.index), len, backwards).unwrap_or(0)
    }
    fn navigate_commands(&mut self, size: Size, amount: usize, backwards: bool, wrap: bool) {
        let len = command_search(&self.input).0.len();
        self.error.clear();
        self.browse.navigate(len, search_list::capacity(size), amount, backwards, wrap);
    }
    fn complete(&mut self, backwards: bool, size: Size) {
        if self.command.is_none() {
            // Preserve explicit argument shortcuts (o Tab, w Tab, etc.).
            if self.browse.focus.is_none()
                && let Some(e) = lookup(self.input.trim())
                && e.arg != Arg::None
            {
                self.begin_arguments(e.id);
                return;
            }
            self.navigate_commands(size, 1, backwards, true);
        } else {
            self.complete_arguments(backwards);
        }
    }
    fn complete_arguments(&mut self, backwards: bool) {
        self.error.clear();
        // An exact setting name moves to its value list without applying it.
        if self.command == Some(Set) && self.cycle.is_none()
            && !self.input.ends_with(' ')
            && let Some(setting) = Setting::lookup(self.input.trim())
        {
            self.setting_values_for(setting);
            return;
        }
        if self.cycle.is_none() {
            self.update_listing();
        }
        if self.listing.as_ref().is_some_and(paths::Listing::loading) {
            if self.pending_tabs.len() < 128 {
                self.pending_tabs.push(backwards);
            }
            return;
        }
        let query = self.query().to_owned();
        let values = self.values();
        if values.is_empty() {
            return;
        }
        let index = self.next_index(values.len(), backwards);
        self.input = values[index].clone();
        self.caret = self.input.len();
        self.cycle = Some(Cycle { query, index });
    }
    pub fn tick(&mut self) -> (bool, Outcome) {
        let mut changed = false;
        if self.listing.as_mut().is_some_and(paths::Listing::tick) {
            changed = true;
            let pending = std::mem::take(&mut self.pending_tabs);
            for backwards in pending {
                self.complete_arguments(backwards);
            }
            if std::mem::take(&mut self.pending_enter) {
                return (true, self.enter_arguments());
            }
        }
        (changed, Outcome::Stay)
    }
    fn focus_file(&mut self, index: usize, toggle: bool, extend: bool) {
        let values = self.values();
        let Some(value) = values.get(index) else {
            return;
        };
        let query = self.query().to_owned();
        if extend && self.selection.indices().next().is_none() {
            let previous = self.cycle.as_ref().map_or(0, |c| c.index);
            self.selection.choose(previous, false, false);
        }
        self.selection.choose(index, toggle, extend);
        self.input = value.clone();
        self.caret = self.input.len();
        self.cycle = Some(Cycle {
            query,
            index,
        });
    }
    fn visible_start(&self, size: Size, len: usize) -> usize {
        let capacity = self.result_capacity(size);
        visible_start(self.cycle.as_ref().map_or(0, |c| c.index), len, capacity)
    }
    pub fn click(&mut self, row: usize, size: Size, modifiers: KeyModifiers) {
        if row == 0 { return; }
        if self.command.is_none() {
            let len = command_search(&self.input).0.len();
            let cap = search_list::capacity(size);
            let index = self.browse.viewport_top(len, cap) + row - 1;
            if row <= cap && index < len {
                self.error.clear();
                self.browse.set_focus(index, len, cap);
            }
            return;
        }
        if self.command == Some(Set) {
            let values = self.values();
            let index = self.visible_start(size, values.len()) + row - 1;
            let cap = overlay_capacity(size).saturating_sub(
                3 + usize::from(!self.error.is_empty())).max(1);
            if row <= cap && let Some(value) = values.get(index) {
                let query = self.query().to_owned();
                self.input = value.clone();
                self.caret = self.input.len();
                self.cycle = Some(Cycle { query, index });
                self.error.clear();
            }
            return;
        }
        if self.command != Some(Open) { return; }
        let values = self.values();
        let capacity = self.result_capacity(size);
        if row > capacity {
            return;
        }
        let index = self.visible_start(size, values.len()) + row - 1;
        if let Some(value) = values.get(index) {
            if value.ends_with('/') {
                if modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SHIFT) {
                    return;
                }
                self.selection = Default::default();
                self.input = value.clone();
                self.caret = self.input.len();
                self.changed();
            } else {
                self.focus_file(
                    index,
                    modifiers.contains(KeyModifiers::CONTROL),
                    modifiers.contains(KeyModifiers::SHIFT),
                );
            }
        }
    }
    fn run_command(&mut self, id: Id, argument_variant: bool) -> Outcome {
        let e = entry(id);
        if argument_variant || e.arg.required() {
            self.begin_arguments(id);
            return Outcome::Stay;
        }
        match parse(e, "", false) {
            Ok(invocation) => Outcome::Run(invocation),
            Err(error) => { self.error = error.into(); Outcome::Stay }
        }
    }

    fn enter_command(&mut self, size: Size) -> Outcome {
        if let Some(index) = self.browse.focus {
            let selected = command_search(&self.input).0.get(index).map(|row| row.entry.identity);
            if let Some(row) = selected {
                return self.run_command(row.id, row.argument_variant);
            }
        }
        if self.input.trim().is_empty() { return Outcome::Cancel; }
        if let Some(e) = lookup(self.input.trim()) {
            return self.run_command(e.id, false);
        }
        let (rows, effective) = command_search(&self.input);
        // A typo keeps the visual ranking, but cannot activate a command
        // implicitly. Even a complete descriptive match first focuses a row.
        if effective == self.input.trim()
            && rows.first().is_some_and(|r| r.match_rank.is_some())
        {
            self.browse.set_focus(0, rows.len(), search_list::capacity(size));
            self.error.clear();
        } else {
            self.error = "Unknown or not yet implemented command".into();
        }
        Outcome::Stay
    }

    fn enter(&mut self, size: Size) -> Outcome {
        if self.command.is_none() { return self.enter_command(size); }
        self.enter_arguments()
    }
    fn enter_arguments(&mut self) -> Outcome {
        if !self.pending_tabs.is_empty() {
            self.pending_enter = true;
            return Outcome::Stay;
        }
        if self.command == Some(Open) {
            let values = self.values();
            let selected: Vec<_> = self
                .selection
                .indices()
                .filter_map(|i| values.get(i))
                .filter(|value| !value.ends_with('/'))
                .map(|value| paths::expand(value))
                .collect();
            if !selected.is_empty() {
                return Outcome::Run(Invocation {
                    id: Open,
                    value: Value::Paths(selected),
                });
            }
        }
        let e = entry(self.command.unwrap());
        if e.id == Set && let Some(setting) = Setting::lookup(self.input.trim()) {
            self.setting_values_for(setting);
            return Outcome::Stay;
        }
        if matches!(e.arg, Arg::Path { .. }) {
            if self.input.is_empty() {
                self.error = "Enter a file path".into();
                return Outcome::Stay;
            }
            if let Some(dir) = paths::directory_input(&self.input) {
                self.input = dir;
                self.caret = self.input.len();
                self.changed();
                return Outcome::Stay;
            }
        }
        let result = parse(e, &self.input, true);
        match result {
            Ok(invocation) => Outcome::Run(invocation),
            Err(error) => {
                self.error = error.into();
                Outcome::Stay
            }
        }
    }
    pub fn event(&mut self, event: Event, size: Size) -> Outcome {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                KeyCode::Esc => return Outcome::Cancel,
                KeyCode::Enter if key.kind == KeyEventKind::Press => return self.enter(size),
                KeyCode::Tab | KeyCode::BackTab => self.complete(
                    key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT), size,
                ),
                KeyCode::Down | KeyCode::Up
                    if self.command == Some(Open)
                        && key.modifiers.contains(KeyModifiers::SHIFT) =>
                {
                    let len = self.values().len();
                    if len > 0 {
                        let current = self.cycle.as_ref().map_or(0, |c| c.index);
                        let index = if key.code == KeyCode::Up {
                            current.saturating_sub(1)
                        } else {
                            (current + 1).min(len - 1)
                        };
                        self.focus_file(index, false, true);
                    }
                }
                // In the Open picker, focus and marking are independent.
                // Before navigating results, Space remains ordinary path input.
                KeyCode::Char(' ')
                    if self.command == Some(Open)
                        && self.cycle.is_some()
                        && key.modifiers.is_empty() =>
                {
                    if key.kind == KeyEventKind::Press {
                        let index = self.cycle.as_ref().unwrap().index;
                        if self
                            .values()
                            .get(index)
                            .is_some_and(|value| !value.ends_with('/'))
                        {
                            self.focus_file(index, true, false);
                        }
                    }
                }
                KeyCode::Down | KeyCode::Up if self.command.is_none() =>
                    self.navigate_commands(size, 1, key.code == KeyCode::Up, true),
                KeyCode::PageUp | KeyCode::PageDown if self.command.is_none() =>
                    self.navigate_commands(size, search_list::capacity(size), key.code == KeyCode::PageUp, false),
                KeyCode::Down => self.complete_arguments(false),
                KeyCode::Up => self.complete_arguments(true),
                KeyCode::Left => self.caret = self.previous(),
                KeyCode::Right => self.caret = self.next(),
                KeyCode::Home => self.caret = 0,
                KeyCode::End => self.caret = self.input.len(),
                KeyCode::Delete => {
                    let end = self.next();
                    self.input.drain(self.caret..end);
                    self.changed();
                }
                KeyCode::Backspace => {
                    if self.input.is_empty() && self.command.is_some() && !self.fixed_command
                    {
                        self.input = entry(self.command.take().unwrap()).name.into();
                        self.caret = self.input.len();
                        self.listing = None;
                    } else {
                        let start = self.previous();
                        self.input.drain(start..self.caret);
                        self.caret = start;
                    }
                    self.changed();
                }
                KeyCode::Char(c)
                    if !c.is_control() && !key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    self.type_char(c)
                }
                _ => {}
            },
            Event::Paste(text) | Event::Text(text) => {
                for ch in text.chars().filter(|c| !c.is_control()) {
                    self.type_char(ch);
                }
            }
            Event::Mouse(mouse) if self.command.is_none() => match mouse.kind {
                MouseEventKind::ScrollUp => self.navigate_commands(size, 3, true, false),
                MouseEventKind::ScrollDown => self.navigate_commands(size, 3, false, false),
                _ => {}
            },
            _ => {}
        }
        Outcome::Stay
    }
    pub fn loading(&self) -> bool {
        self.listing.as_ref().is_some_and(paths::Listing::loading)
    }
    pub fn caret(&self) -> usize {
        self.caret
    }
    fn previous(&self) -> usize {
        use unicode_segmentation::UnicodeSegmentation;
        self.input
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .take_while(|i| *i < self.caret)
            .last()
            .unwrap_or(0)
    }
    fn next(&self) -> usize {
        use unicode_segmentation::UnicodeSegmentation;
        self.input
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .find(|i| *i > self.caret)
            .unwrap_or(self.input.len())
    }
    pub fn label(&self) -> String {
        match self.command {
            None => "Command: ".into(),
            Some(Goto) => "Go to line: ".into(),
            Some(id) => format!("Command {}: ", entry(id).name),
        }
    }
    pub fn accent(&self) -> Option<std::ops::Range<usize>> {
        self.command.filter(|id| *id != Goto).map(|id| 8..8 + entry(id).name.len())
    }
    pub fn preview_width(&self, size: Size) -> Option<usize> {
        (self.command == Some(Open)).then(|| super::frame::preview_width(size)).flatten()
    }

    pub fn preview_path(&self) -> Option<PathBuf> {
        if self.command == Some(Open) && self.cycle.is_some() && !self.input.ends_with('/') {
            std::path::absolute(paths::expand(&self.input)).ok()
        } else {
            None
        }
    }

    pub fn result_capacity(&self, size: Size) -> usize {
        let notice = self.listing.as_ref().map_or("", paths::Listing::notice);
        overlay_capacity(size).saturating_sub(3 + usize::from(!notice.is_empty())
            + usize::from(!self.error.is_empty())).max(1)
    }

    pub fn fixed_width(&self, size: Size) -> Option<usize> {
        self.preview_width(size).or_else(||
            (self.command.is_none() || self.command == Some(Set)).then(|| search_list::width(size)))
    }
    fn command_lines(&self, size: Size) -> menu::Rows {
        let (entries, effective) = command_search(&self.input);
        let mut rows = menu::Rows::default();
        rows.push(format!("{}{}", self.label(), self.input));
        let cap = search_list::capacity(size);
        let top = self.browse.viewport_top(entries.len(), cap);
        search_list::append_rows(&mut rows, &entries, effective, None, size, top, cap, self.browse.focus);
        // Preserve the full height and column order even on errors or no match.
        let footer = if !self.error.is_empty() {
            format!("{}  Esc: cancel", self.error)
        } else if effective != self.input.trim() && !effective.is_empty() {
            format!("Match: {}  Tab/↑↓: choose  Enter: run  Esc: cancel", super::layout::fit(effective, 24))
        } else if effective.is_empty() && !self.input.trim().is_empty() {
            "No matches  Tab/↑↓: choose  Enter: run  Esc: cancel".into()
        } else {
            "Tab/↑↓: choose  Enter: run  Esc: cancel".into()
        };
        rows.footer([footer]);
        rows
    }
    pub fn lines(&self, size: Size) -> menu::Rows {
        if self.command.is_none() { return self.command_lines(size); }
        let mut rows = menu::Rows::default();
        rows.push(format!("{}{}", self.label(), self.input));
        let notice = self.listing.as_ref().map_or("", paths::Listing::notice);
        let capacity = self.result_capacity(size);
        let selected = self.cycle.as_ref().map_or(0, |c| c.index);
        let query = self.query();
        if self.command.is_some() {
            let values = self.values();
            let start = visible_start(selected, values.len(), capacity);
            for (i, value) in values.into_iter().enumerate().skip(start).take(capacity) {
                let (offset, fragment) = if self.listing.is_some() {
                    let (prefix, fragment) = paths::split(query);
                    (prefix.len(), fragment)
                } else {
                    (0, query)
                };
                let marked = self.command == Some(Open)
                    && self.selection.contains(i)
                    && !value.ends_with('/');
                let len = value.len();
                let focused = self.cycle.is_some() && i == selected;
                if self.command == Some(Set) {
                    let (display, start, fragment) = setting_row(&value, query, self.settings);
                    rows.picker_result(
                        display,
                        start..len,
                        if self.cycle.is_some() { "" } else { fragment },
                        focused,
                        false,
                    );
                } else if self.command == Some(Open) {
                    rows.picker_result(
                        value,
                        offset.min(len)..len,
                        if self.cycle.is_some() { "" } else { fragment },
                        focused,
                        marked,
                    );
                } else {
                    rows.result(
                        value,
                        offset.min(len)..len,
                        if self.cycle.is_some() { "" } else { fragment },
                        focused,
                    );
                }
            }
            if self.preview_width(size).is_some() {
                rows.lines.resize(capacity + 1, String::new());
            }
            if !notice.is_empty() {
                rows.push(notice.into());
            }
        }
        if !self.error.is_empty() {
            rows.push(self.error.clone());
        }
        let enter = if self
            .command
            .is_some_and(|id| matches!(entry(id).arg, Arg::Path { .. }))
        {
            if self.input.ends_with('/') || cfg!(windows) && self.input.ends_with('\\') {
                "open directory"
            } else if self.command == Some(Id::Save) {
                "save"
            } else {
                "open"
            }
        } else if self.command == Some(Set) && setting_parts(self.query()).is_none() {
            "choose setting"
        } else if self.command == Some(Set) {
            "apply"
        } else {
            "run"
        };
        if self.preview_width(size).is_some() && rows.lines.last().is_some_and(String::is_empty) {
            rows.push(String::new());
        }
        rows.footer([if self.command == Some(Open) {
            "Space: mark  Shift+↑↓: range  Enter: open  Esc: cancel".into()
        } else {
            format!("Tab: complete   Enter: {enter}   Esc: cancel")
        }]);
        rows
    }
}

/// A setting path consists of a key and a value, not another command name.
fn setting_parts(query: &str) -> Option<(Setting, &str)> {
    let (name, value) = query.trim_start().split_once(' ')?;
    Some((Setting::lookup(name)?, value.trim_start()))
}

fn setting_values(query: &str) -> Vec<String> {
    let mut ranked = Vec::new();
    if let Some((setting, fragment)) = setting_parts(query) {
        for value in setting.choices() {
            if let Some(r) = rank(value, fragment) {
                ranked.push((r, format!("{} {value}", setting.name())));
            }
        }
    } else {
        for setting in Setting::ALL {
            if let Some(r) = rank(setting.name(), query.trim()) {
                ranked.push((r, setting.name().to_owned()));
            }
        }
    }
    ranked.sort_by(|(ar, a), (br, b)| ar.cmp(br).then_with(|| natural_cmp(a, b)));
    ranked.into_iter().map(|(_, value)| value).collect()
}

fn setting_row<'a>(value: &str, query: &'a str, snapshot: Snapshot) -> (String, usize, &'a str) {
    if let Some((setting, choice)) = setting_parts(value) {
        let marker = if choice == setting.current(snapshot) { "   (current)" } else { "" };
        let fragment = setting_parts(query).map_or("", |(_, fragment)| fragment);
        (format!("{value}{marker}"), setting.name().len() + 1, fragment)
    } else {
        let setting = Setting::lookup(value).expect("setting candidate");
        (format!("{value:<12} {:<12} {}", setting.current(snapshot), setting.description()), 0, query.trim())
    }
}

fn parse(e: &Entry, input: &str, argument: bool) -> Result<Invocation, &'static str> {
    let value = match e.arg {
        Arg::None => Value::None,
        Arg::Path { .. } if argument => Value::Path(paths::expand(input)),
        Arg::Path { .. } => Value::None,
        Arg::Line => Value::Number(
            input
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .ok_or("Enter a positive line number")?,
        ),
        Arg::Settings => {
            let (setting, value) = setting_parts(input).ok_or("Choose a setting and value")?;
            Value::Setting(setting.parse(value.trim()).ok_or(if setting == Setting::WrapWidth { "Enter a column count from 0 to 10000 (0 = window)" } else if setting == Setting::Ruler { "Choose auto, off or a column count from 0 to 10000" } else if setting == Setting::ScrollOff { "Choose center, lower-third or a row count from 0 to 10000" } else { "Choose one of the listed values" })?)
        }
    };
    Ok(Invocation { id: e.id, value })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interaction::events::KeyEvent;
    use crate::presentation::theme::{EDU_DARK, MENU_MATCH, PICKER_FOCUS};
    const SIZE: Size = Size { width: 140, height: 60 };

    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    fn send(p: &mut Palette, code: KeyCode) -> Outcome {
        p.event(key(code), SIZE)
    }
    fn type_query(q: &str) -> Palette {
        let mut p = Palette::default();
        p.event(Event::Text(q.into()), SIZE);
        p
    }
    fn focused(p: &Palette) -> String {
        command_search(&p.input).0[p.browse.focus.unwrap()].label.clone()
    }
    fn promoted(q: &str) -> Vec<String> {
        command_search(q).0.into_iter().filter(|r| r.match_rank.is_some())
            .map(|r| r.label).collect()
    }
    fn labels(q: &str) -> Vec<String> {
        command_search(q).0.into_iter().map(|r| r.label).collect()
    }
    fn assert_focus(p: &Palette, size: Size, expected: &str) {
        let rows = p.lines(size);
        let focus: Vec<_> = rows.spans.iter().filter(|s| s.role == menu::Role::PickerFocus).collect();
        assert_eq!(focus.len(), 1);
        let row = focus[0].row;
        assert!(rows.lines[row].trim_start().starts_with(format!("{expected} ").as_str()));
        let spans = rows.spans.iter().filter(|s| s.row == row).collect::<Vec<_>>();
        assert_eq!(menu::row_background(&EDU_DARK, &spans), PICKER_FOCUS);
        for span in spans.iter().filter(|s| s.role == menu::Role::Match) {
            assert_eq!(menu::text_color(&EDU_DARK, &spans, span.range.clone()), MENU_MATCH);
        }
        assert!(!rows.spans.iter().any(|s| s.role == menu::Role::Selected));
    }

    #[test]
    fn command_palette_empty_search_and_visible_keyboard_focus() {
        let initial = Palette::default().lines(SIZE);
        let mut p = type_query("🧪");
        let rows = p.lines(SIZE);
        assert_eq!(rows.lines.len(), initial.lines.len());
        assert_eq!(&rows.lines[1..rows.lines.len()-1], &initial.lines[1..initial.lines.len()-1]);
        assert!(rows.lines.last().unwrap().starts_with("No matches"));
        assert!(rows.spans.is_empty());
        assert!(matches!(send(&mut p, KeyCode::Enter), Outcome::Stay));
        assert!(p.browse.focus.is_none());
        assert!(p.lines(SIZE).lines.last().unwrap().contains("Unknown"));
        send(&mut p, KeyCode::Tab);
        assert_focus(&p, SIZE, &labels("")[0]);
        send(&mut p, KeyCode::Backspace);
        assert!(p.input.is_empty() && p.browse.focus.is_none());
        p.event(Event::Text("sa".into()), SIZE);
        for (code, expected) in [(KeyCode::Tab, "w"), (KeyCode::Down, "w <path>"),
            (KeyCode::Up, "w")] {
            assert!(matches!(send(&mut p, code), Outcome::Stay));
            assert_eq!(p.input, "sa");
            assert_eq!(focused(&p), expected);
            assert_focus(&p, SIZE, expected);
        }
        send(&mut p, KeyCode::BackTab);
        assert_eq!(focused(&p), *labels("sa").last().unwrap());
        assert_eq!(p.input, "sa");
    }

    #[test]
    fn shared_search_layout_selection_and_multiple_action_groups() {
        let initial = Palette::default().lines(SIZE);
        assert_eq!(initial.lines.len(), ENTRIES.len() + 1 + 3);
        assert!(initial.lines[initial.lines.len() - 2].is_empty());
        let mut p = type_query("clo");
        let rows = p.lines(SIZE);
        assert_eq!(rows.lines.len(), initial.lines.len());
        assert!(rows.lines[1].trim_start().starts_with("q "));
        assert!(rows.lines.iter().any(|r| r.trim_start().starts_with("wq ")
            && r.contains("Close file after saving")));
        assert!(rows.lines.iter().any(|r| r.trim_start().starts_with("wqa ")
            && r.contains("Close editor after saving all files")));
        assert!(matches!(p.enter(SIZE), Outcome::Stay));
        assert_focus(&p, SIZE, "q");
        send(&mut p, KeyCode::Down);
        send(&mut p, KeyCode::Down);
        assert_eq!(p.input, "clo");
        assert_focus(&p, SIZE, "wq");
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: SaveClose, value: Value::None
        })));
        p.type_char('s');
        assert_eq!(p.input, "clos");
        assert!(p.browse.focus.is_none());
        send(&mut p, KeyCode::Backspace);
        assert_eq!(p.input, "clo");
        assert!(p.browse.focus.is_none());
    }

    #[test]
    fn small_palette_scrolls_to_save_and_keeps_footer() {
        let size = Size { width: 120, height: 16 };
        let mut p = Palette::default();
        p.complete(true, size);
        assert!(p.browse.top > 0);
        let last = labels("").last().unwrap().clone();
        assert_focus(&p, size, &last);
        for _ in 0..=ENTRIES.len() {
            p.complete(false, size);
            if focused(&p) == "w" { break; }
        }
        assert!(p.input.is_empty());
        assert_eq!(focused(&p), "w");
        let rows = p.lines(size);
        assert!(rows.lines.len() <= overlay_capacity(size));
        assert!(rows.lines[rows.lines.len() - 2].is_empty());
        assert_focus(&p, size, "w");
        assert!(matches!(p.enter(size), Outcome::Run(Invocation {
            id: Save, value: Value::None
        })));
    }

    #[test]
    fn command_family_and_contiguous_search() {
        assert_eq!(&promoted("w")[..4], ["w", "w <path>", "wq", "wqa"]);
        assert_eq!(promoted("SAVE"), ["w", "w <path>", "wq", "wqa"]);
        assert_eq!(promoted("save as"), ["w <path>"]);
        assert_eq!(promoted("q!"), ["q!"]);
        assert_eq!(command_search("wabc").1, "w");
        assert_eq!(command_search("sv").1, "s");
        for query in ["Ctrl+s", "Space h", "shortcuts"] {
            assert_ne!(command_search(query).1, query);
        }
        assert!(lookup("shortcuts").is_none());
        assert_eq!(&promoted("clo")[..4], ["q", "q!", "wq", "wqa"]);
        // A weak occurrence of "file" in the settings description follows
        // all eight file usages, and no separate profile command is present.
        assert_eq!(promoted("file"), ["q", "q!", "o <path>", "new", "w", "w <path>", "wq", "wqa", "set"]);
        let (file_rows, _) = command_search("file");
        assert_eq!(file_rows[8].match_rank, Some(search_list::DESCRIPTION_RANK + 3));
        assert!(file_rows[..8].iter().all(|row|
            row.match_rank < file_rows[8].match_rank));
        assert_eq!(promoted("open"), ["o <path>", "new"]);
        assert_eq!(promoted("buffer"), ["bn", "bp"]);
        assert_eq!(promoted("clipboard"), ["history"]);
        assert_eq!(promoted("profile"), ["set"]);
        assert_eq!(promoted("hints"), ["set"]);
        assert_eq!(promoted("ne")[0], "new");

    }

    #[test]
    fn every_search_preserves_all_catalog_rows_and_default_tail() {
        let default = labels("");
        assert_eq!(ENTRIES.len(), 15);
        assert_eq!(default.len(), 16);
        for e in ENTRIES {
            assert_eq!(default.iter().filter(|s| s.as_str() == e.syntax).count(), 1);
            for alias in e.aliases {
                assert_eq!(lookup(alias).unwrap().id, e.id);
                assert!(!default.iter().any(|s| s.as_str() == *alias));
            }
        }
        for query in ["", "file", "save", "close", "clipboard", "paste", "line",
            "buffer", "goto", "go to", "ne", "Q", "w", "filr", "🧪"] {
            let (rows, _) = command_search(query);
            assert_eq!(rows.len(), default.len(), "{query}");
            let tail: Vec<_> = rows.iter().filter(|r| r.match_rank.is_none())
                .map(|r| r.label.as_str()).collect();
            let expected: Vec<_> = default.iter().filter(|s| tail.contains(&s.as_str()))
                .map(String::as_str).collect();
            assert_eq!(tail, expected, "{query}");
            let mut actual = labels(query);
            let mut expected = default.clone();
            actual.sort(); expected.sort();
            assert_eq!(actual, expected, "{query}");
        }
    }

    #[test]
    fn editing_and_old_configuration_names_are_not_executable_palette_commands() {
        let expected = ["o <path>", "new", "w", "w <path>", "wq", "wqa", "q", "q!",
            "qa", "qa!", "history", "keys", "tutorial", "set", "bn", "bp"];
        assert_eq!(labels(""), expected);
        for removed in ["copy", "cut", "delete-lines", "select-lines",
            "first-nonblank", "goto", "line-above", "line-below", "move-up", "move-down",
            "paste-internal", "paste-internal-after", "paste-internal-before",
            "paste-system", "paste-system-after", "paste-system-before",
            "hints", "profile", "config"] {
            assert!(lookup(removed).is_none(), "{removed}");
            let mut p = type_query(removed);
            assert!(matches!(p.enter(SIZE), Outcome::Stay), "{removed}");
            assert!(p.command.is_none(), "{removed}");
        }
        // Classic Ctrl+g can still start a direct argument field without
        // advertising goto as a general executable command.
        let mut p = Palette::arguments(Goto);
        assert_eq!(p.label(), "Go to line: ");
        p.event(Event::Text("5".into()), SIZE);
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: Goto, value: Value::Number(5)
        })));
    }

    #[test]
    fn settings_group_shows_current_values_and_validates_before_applying() {
        use crate::interaction::Profile;
        let mut p = Palette::with_settings(Snapshot { hints: false, profile: Profile::EduSel, ..Snapshot::default() });
        p.event(Event::Text("set".into()), SIZE);
        assert!(matches!(p.enter(SIZE), Outcome::Stay));
        assert_eq!(p.label(), "Command set: ");
        let rows = p.lines(SIZE);
        assert!(rows.lines.iter().any(|r| r.starts_with("hints") && r.contains("off")));
        assert!(rows.lines.iter().any(|r| r.starts_with("profile") && r.contains("edusel")));
        assert_eq!(p.values(), ["hints", "numbers", "profile", "ruler", "scrolloff", "theme", "wrap", "wrap-width"]);
        p.complete(false, SIZE);
        assert_eq!(p.input, "hints");
        assert!(matches!(p.enter(SIZE), Outcome::Stay));
        assert_eq!(p.input, "hints ");
        assert!(p.lines(SIZE).lines.iter().any(|r| r == "hints off   (current)"));
        p.event(Event::Text("maybe".into()), SIZE);
        assert!(matches!(p.enter(SIZE), Outcome::Stay));
        assert!(!p.error.is_empty());
        for _ in 0..5 { send(&mut p, KeyCode::Backspace); }
        p.event(Event::Text("on".into()), SIZE);
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: Set, value: Value::Setting(SettingChange::Hints(true))
        })));
        let mut p = type_query("set profile vim");
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: Set, value: Value::Setting(SettingChange::Profile(Profile::Vim))
        })));
        let mut p = type_query("set profile unknown");
        assert!(matches!(p.enter(SIZE), Outcome::Stay));
        assert!(!p.error.is_empty());
        let mut p = type_query("set wrap auto");
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: Set, value: Value::Setting(SettingChange::Wrap(crate::interaction::settings::WrapPolicy::Auto))
        })));
        let mut p = type_query("set wrap word");
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: Set, value: Value::Setting(SettingChange::Wrap(crate::interaction::settings::WrapPolicy::Word))
        })));
        let mut p = type_query("set wrap-width 83");
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: Set, value: Value::Setting(SettingChange::WrapWidth(83))
        })));
        let mut p = type_query("set scrolloff lower-third");
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: Set, value: Value::Setting(SettingChange::ScrollOff(crate::interaction::settings::ScrollOff::LowerThird))
        })));
        let mut p = type_query("set scrolloff 17");
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: Set, value: Value::Setting(SettingChange::ScrollOff(crate::interaction::settings::ScrollOff::Margin(17)))
        })));
        let mut p = type_query("set wrap on");
        assert!(matches!(p.enter(SIZE), Outcome::Stay));
        assert!(!p.error.is_empty());
    }

    #[test]
    fn argument_label_and_fast_exact_execution() {
        let mut p = type_query("w");
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: Save, value: Value::None
        })));
        p.complete(false, SIZE);
        assert_eq!(p.label(), "Command w: ");
        assert!(p.input.is_empty());
        for ch in "new name.txt".chars() { p.type_char(ch); }
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation { id: Save,
            value: Value::Path(path) }) if path == std::path::Path::new("new name.txt")));
        let mut p = type_query("wqa");
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: SaveQuit, value: Value::None
        })));
        for open in ["o", "e"] {
            let mut p = type_query(open);
            p.complete(false, SIZE);
            assert_eq!(p.label(), "Command o: ");
            assert!(p.input.is_empty());
        }
        let mut p = type_query("save as");
        assert!(matches!(p.enter(SIZE), Outcome::Stay));
        assert_eq!(focused(&p), "w <path>");
        assert!(matches!(p.enter(SIZE), Outcome::Stay));
        assert_eq!(p.command, Some(Save));
    }
    #[test]
    fn invalid_suffix_keeps_highlights_not_execution() {
        let mut p = type_query("q!");
        let before = p.lines(SIZE);
        p.type_char('🧪');
        let after = p.lines(SIZE);
        assert_eq!(&before.lines[1..before.lines.len()-1], &after.lines[1..after.lines.len()-1]);
        assert!(after.lines.last().unwrap().contains("Match: q!"));
        let spans = |r: &menu::Rows| r.spans.iter().map(|s| (s.row, s.range.clone(), s.role)).collect::<Vec<_>>();
        assert_eq!(spans(&before), spans(&after));
        for _ in 0..2 {
            assert!(matches!(p.enter(SIZE), Outcome::Stay));
            assert!(p.browse.focus.is_none());
        }
        send(&mut p, KeyCode::Backspace);
        assert_eq!(p.input, "q!");
        assert_eq!(p.lines(SIZE).lines, before.lines);
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation {
            id: ForceClose, value: Value::None
        })));
    }
    #[test]
    fn explicit_palette_updates_without_a_timer() {
        let mut p = type_query("w");
        let before = p.lines(SIZE);
        assert!(before.lines.iter().any(|line| line.contains("Open file")));
        assert!(before.lines.iter().any(|line| line.contains("Save all files")));
        assert_eq!(before.lines[1].trim_start().split_whitespace().next(), Some("w"));
        p.type_char('🧪');
        assert_eq!(&before.lines[1..before.lines.len()-1], &p.lines(SIZE).lines[1..before.lines.len()-1]);
        assert!(p.lines(SIZE).lines.last().unwrap().contains("Match: w"));
        send(&mut p, KeyCode::Backspace);
        assert_eq!(p.lines(SIZE).lines, before.lines);
        assert_eq!(p.fixed_width(SIZE), Some(search_list::width(SIZE)));
    }
    #[test]
    fn preview_layout_is_bounded_and_only_for_wide_open_picker() {
        let p = Palette::arguments(Open);
        let capacity = p.result_capacity(SIZE);
        let rows = p.lines(SIZE);
        assert!(p.preview_width(SIZE).is_some());
        assert_eq!(rows.lines.len(), overlay_capacity(SIZE));
        assert!(rows.lines[capacity + 1..].len() >= 2);
        assert!(p.preview_path().is_none());
        let narrow = Size { width: 80, height: 24 };
        assert!(p.preview_width(narrow).is_none());
        assert!(Palette::arguments(Save).preview_width(SIZE).is_none());
    }

    #[test]
    fn open_picker_space_marks_without_moving_and_enter_opens_marked_files() {
        let mut p = Palette::arguments(Open);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while p.loading() {
            assert!(std::time::Instant::now() < deadline);
            p.tick();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let values = p.values();
        assert!(values.len() >= 2 && !values[0].ends_with('/') && !values[1].ends_with('/'));
        let key = |code| {
            Event::Key(crate::interaction::events::KeyEvent::new(
                code,
                KeyModifiers::NONE,
            ))
        };
        p.event(key(KeyCode::Tab), SIZE);
        p.event(key(KeyCode::Char(' ')), SIZE);
        assert_eq!(p.input, values[0]);
        p.event(key(KeyCode::Down), SIZE);
        p.event(key(KeyCode::Char(' ')), SIZE);
        assert_eq!(p.selection.indices().collect::<Vec<_>>(), vec![0, 1]);
        p.event(key(KeyCode::Up), SIZE);
        p.event(key(KeyCode::Char(' ')), SIZE);
        assert_eq!(p.selection.indices().collect::<Vec<_>>(), vec![1]);
        p.event(key(KeyCode::Char(' ')), SIZE);
        assert!(matches!(p.event(key(KeyCode::Enter), SIZE),
            Outcome::Run(Invocation { id: Open, value: Value::Paths(paths) })
                if paths == vec![paths::expand(&values[0]), paths::expand(&values[1])]));
    }


    #[test]
    fn command_and_choice_cycles_wrap() {
        let mut p = type_query("save");
        let order = labels("save");
        for expected in &order {
            p.complete(false, SIZE);
            assert_eq!(&focused(&p), expected);
            assert_eq!(p.input, "save");
        }
        p.complete(false, SIZE);
        assert_eq!(focused(&p), order[0]);
        p.complete(true, SIZE);
        assert_eq!(&focused(&p), order.last().unwrap());
        let mut p = type_query("set profile ");
        for expected in ["profile classic", "profile edusel", "profile vim", "profile classic"] {
            p.complete(false, SIZE);
            assert_eq!(p.input, expected);
        }
        p.complete(true, SIZE);
        assert_eq!(p.input, "profile vim");
        assert!(matches!(p.enter(SIZE), Outcome::Run(Invocation { id: Set,
            value: Value::Setting(SettingChange::Profile(crate::interaction::Profile::Vim)) })));
    }
}
