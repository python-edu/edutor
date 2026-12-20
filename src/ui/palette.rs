//! One palette state machine and command catalog. Command text is distinct
//! from arguments; completion never implicitly executes a search match.
use super::{
    layout::Size,
    menu::{self},
    paths,
    terminal::overlay_capacity,
};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use edutor::matching::{natural_cmp, rank};
use std::path::PathBuf;

use Id::*;
use edutor::interaction::palette::{Arg, ENTRIES, Entry, entry, lookup};
pub(super) use edutor::interaction::palette::{Id, description, description_aliases, family, name};

/// A selected palette entry uses its same typed argument validation.
pub(super) fn invocation(id: Id) -> Option<Invocation> {
    parse(entry(id), "", false)
        .ok()
        .filter(|_| !entry(id).arg.required())
}

#[derive(Clone, Copy)]
struct Suggestion {
    entry: &'static Entry,
    syntax: &'static str,
    description: &'static str,
    argument_variant: bool,
}
fn matches(query: &str) -> Vec<Suggestion> {
    let query = query.trim();
    let command_prefix = ENTRIES.iter().any(|e| e.name == query);
    let entries = ENTRIES.iter().flat_map(|e| {
        let primary = Suggestion {
            entry: e,
            syntax: e.syntax,
            description: e.description,
            argument_variant: false,
        };
        std::iter::once(primary).chain(e.argument_usage.map(|(syntax, description)| Suggestion {
            entry: e,
            syntax,
            description,
            argument_variant: true,
        }))
    });
    let mut results: Vec<_> = entries
        .filter_map(|mut s| {
            let r = if command_prefix {
                // A complete typed command is deliberately a closed family
                // (e.g. w only lists save invocations).
                menu::shortcut_rank(s.syntax, query)?
            } else if let Some(r) = menu::shortcut_rank(s.syntax, query) {
                r
            } else {
                let (r, description, _) = menu::descriptive_match(
                    s.description,
                    description_aliases(s.entry.id),
                    family(s.entry.id, s.argument_variant),
                    query,
                )?;
                s.description = description;
                r + 2
            };
            let order = family(s.entry.id, s.argument_variant).map(|(key, order)| {
                let group = s.description.split_whitespace().next().unwrap_or(key);
                (group, order)
            });
            Some((r, s, order))
        })
        .collect();
    results.sort_by(|(ar, a, af), (br, b, bf)| {
        ar.cmp(br).then_with(|| {
            if command_prefix {
                natural_cmp(a.syntax, b.syntax)
            } else {
                menu::description_cmp(a.description, *af, b.description, *bf)
            }
        })
    });
    results.into_iter().map(|(_, s, _)| s).collect()
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Value {
    None,
    Path(PathBuf),
    Paths(Vec<PathBuf>),
    Number(u64),
    Choice(String),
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
    typed: bool,
}
#[derive(Default)]
pub(super) struct Palette {
    input: String,
    command: Option<Id>,
    cycle: Option<Cycle>,
    listing: Option<paths::Listing>,
    pending_tabs: Vec<bool>,
    fixed_command: bool,
    caret: usize,
    pending_enter: bool,
    error: String,
    selection: edutor::interaction::selection::ListSelection,
}
impl Palette {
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
        self.pending_tabs.clear();
        self.pending_enter = false;
        self.error.clear();
        self.update_listing();
    }
    fn type_char(&mut self, ch: char) {
        if ch == ' '
            && self.caret == self.input.len()
            && self.command.is_none()
            && let Some(e) = lookup(&self.input)
            && e.arg != Arg::None
        {
            self.begin_arguments(e.id);
            return;
        }
        if self.command.is_none()
            && let Some(cycle) = &mut self.cycle
        {
            // As in Help, a typed command after choosing a result replaces
            // the selected command, not the original descriptive query.
            if !cycle.typed {
                self.input.clear();
                self.caret = 0;
                cycle.typed = true;
            }
            self.input.insert(self.caret, ch);
            self.caret += ch.len_utf8();
            self.error.clear();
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
            Arg::Choice {
                values: choices, ..
            } => {
                let mut values: Vec<_> = choices
                    .iter()
                    .filter_map(|s| rank(s, q).map(|r| (r, *s)))
                    .collect();
                values.sort_by(|(ar, a), (br, b)| ar.cmp(br).then_with(|| natural_cmp(a, b)));
                values.into_iter().map(|(_, s)| s.to_owned()).collect()
            }
            _ => Vec::new(),
        }
    }
    fn next_index(&self, len: usize, backwards: bool) -> usize {
        match &self.cycle {
            Some(c) if backwards => (c.index + len - 1) % len,
            Some(c) => (c.index + 1) % len,
            None if backwards => len - 1,
            None => 0,
        }
    }
    fn complete(&mut self, backwards: bool) {
        self.error.clear();
        if self.command.is_none() {
            if self.cycle.is_none()
                && let Some(e) = lookup(&self.input)
                && e.arg != Arg::None
            {
                self.begin_arguments(e.id);
                return;
            }
            let query = self.query().to_owned();
            let entries = matches(&query);
            // The two Save usage rows represent a single command. Cycle each
            // actual command once; a search specifically for Save As enters
            // its path argument directly.
            let mut choices = Vec::new();
            for s in entries {
                if !choices
                    .iter()
                    .any(|c: &Suggestion| c.entry.id == s.entry.id)
                {
                    choices.push(s);
                }
            }
            if choices.is_empty() {
                return;
            }
            let index = self.next_index(choices.len(), backwards);
            let selected = choices[index];
            if choices.len() == 1 && (selected.argument_variant || selected.entry.arg.required()) {
                self.begin_arguments(selected.entry.id);
                return;
            }
            self.input = selected.entry.name.into();
            self.caret = self.input.len();
            self.cycle = Some(Cycle {
                query,
                index,
                typed: false,
            });
        } else {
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
            self.cycle = Some(Cycle {
                query,
                index,
                typed: false,
            });
        }
    }
    pub fn tick(&mut self) -> (bool, Outcome) {
        let mut changed = false;
        if self.listing.as_mut().is_some_and(paths::Listing::tick) {
            changed = true;
            let pending = std::mem::take(&mut self.pending_tabs);
            for backwards in pending {
                self.complete(backwards);
            }
            if std::mem::take(&mut self.pending_enter) {
                return (true, self.enter());
            }
        }
        (changed, Outcome::Stay)
    }
    fn focus_file(&mut self, index: usize, toggle: bool, extend: bool) {
        let values = self.values();
        let Some(value) = values.get(index) else { return; };
        let query = self.query().to_owned();
        if extend && self.selection.indices().next().is_none() {
            let previous = self.cycle.as_ref().map_or(0, |c| c.index);
            self.selection.choose(previous, false, false);
        }
        self.selection.choose(index, toggle, extend);
        self.input = value.clone();
        self.caret = self.input.len();
        self.cycle = Some(Cycle { query, index, typed: false });
    }
    fn visible_start(&self, size: Size, len: usize) -> usize {
        let notice = self.listing.as_ref().map_or("", paths::Listing::notice);
        let capacity = overlay_capacity(size).saturating_sub(
            3 + usize::from(!notice.is_empty()) + usize::from(!self.error.is_empty()),
        ).max(1);
        self.cycle.as_ref().map_or(0, |c| c.index)
            .saturating_sub(capacity - 1).min(len.saturating_sub(capacity))
    }
    pub fn click(&mut self, row: usize, size: Size, modifiers: KeyModifiers) {
        if self.command != Some(Open) || row == 0 { return; }
        let values = self.values();
        let notice = self.listing.as_ref().map_or("", paths::Listing::notice);
        let capacity = overlay_capacity(size).saturating_sub(
            3 + usize::from(!notice.is_empty()) + usize::from(!self.error.is_empty()),
        ).max(1);
        if row > capacity { return; }
        let index = self.visible_start(size, values.len()) + row - 1;
        if let Some(value) = values.get(index) {
            if value.ends_with('/') {
                if modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SHIFT) { return; }
                self.selection = Default::default();
                self.input = value.clone();
                self.caret = self.input.len();
                self.changed();
            } else {
                self.focus_file(index, modifiers.contains(KeyModifiers::CONTROL), modifiers.contains(KeyModifiers::SHIFT));
            }
        }
    }
    fn enter(&mut self) -> Outcome {
        if !self.pending_tabs.is_empty() {
            self.pending_enter = true;
            return Outcome::Stay;
        }
        if self.command == Some(Open) {
            let values = self.values();
            let selected: Vec<_> = self.selection.indices().filter_map(|i| values.get(i))
                .filter(|value| !value.ends_with('/')).map(|value| paths::expand(value)).collect();
            if !selected.is_empty() {
                return Outcome::Run(Invocation { id: Open, value: Value::Paths(selected) });
            }
        }
        let result = if let Some(id) = self.command {
            let e = entry(id);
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
            parse(e, &self.input, true)
        } else if self.input.trim().is_empty() {
            return Outcome::Cancel;
        } else if let Some(e) = lookup(self.input.trim()) {
            if e.arg.required() {
                self.begin_arguments(e.id);
                return Outcome::Stay;
            }
            parse(e, "", false)
        } else {
            // Like Help, first Enter on a descriptive search is only a
            // selection. Exact typed commands above retain direct execution.
            if self.cycle.is_none() && !matches(&self.input).is_empty() {
                self.complete(false);
            } else {
                self.error = "Unknown or not yet implemented command".into();
            }
            return Outcome::Stay;
        };
        match result {
            Ok(invocation) => Outcome::Run(invocation),
            Err(error) => {
                self.error = error.into();
                Outcome::Stay
            }
        }
    }
    pub fn event(&mut self, event: Event) -> Outcome {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                KeyCode::Esc => return Outcome::Cancel,
                KeyCode::Enter if key.kind == KeyEventKind::Press => return self.enter(),
                KeyCode::Tab | KeyCode::BackTab => self.complete(
                    key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT),
                ),
                KeyCode::Down | KeyCode::Up if self.command == Some(Open) && key.modifiers.contains(KeyModifiers::SHIFT) => {
                    let len = self.values().len();
                    if len > 0 {
                        let current = self.cycle.as_ref().map_or(0, |c| c.index);
                        let index = if key.code == KeyCode::Up { current.saturating_sub(1) } else { (current + 1).min(len - 1) };
                        self.focus_file(index, false, true);
                    }
                }
                // In the Open picker, focus and marking are independent.
                // Before navigating results, Space remains ordinary path input.
                KeyCode::Char(' ') if self.command == Some(Open)
                    && self.cycle.is_some() && key.modifiers.is_empty() => {
                    if key.kind == KeyEventKind::Press {
                        let index = self.cycle.as_ref().unwrap().index;
                        if self.values().get(index).is_some_and(|value| !value.ends_with('/')) {
                            self.focus_file(index, true, false);
                        }
                    }
                }
                KeyCode::Down => self.complete(false),
                KeyCode::Up => self.complete(true),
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
                    if self.command.is_none() && self.cycle.is_some() {
                        self.input = self.cycle.take().unwrap().query;
                        self.caret = self.input.len();
                    } else if self.input.is_empty() && self.command.is_some() && !self.fixed_command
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
            Event::Paste(text) => {
                for ch in text.chars().filter(|c| !c.is_control()) {
                    self.type_char(ch);
                }
            }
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
        self.command.map_or_else(
            || "Command: ".into(),
            |id| format!("Command {}: ", entry(id).name),
        )
    }
    pub fn accent(&self) -> Option<std::ops::Range<usize>> {
        self.command.map(|id| 8..8 + entry(id).name.len())
    }
    pub fn lines(&self, size: Size) -> menu::Rows {
        let mut rows = menu::Rows::default();
        rows.push(format!("{}{}", self.label(), self.input));
        let notice = self.listing.as_ref().map_or("", paths::Listing::notice);
        let capacity = overlay_capacity(size)
            .saturating_sub(
                3 + usize::from(!notice.is_empty()) + usize::from(!self.error.is_empty()),
            )
            .max(1);
        let selected = self.cycle.as_ref().map_or(0, |c| c.index);
        let query = self.query();
        if self.command.is_some() {
            let values = self.values();
            let start = selected
                .saturating_sub(capacity - 1)
                .min(values.len().saturating_sub(capacity));
            for (i, value) in values.into_iter().enumerate().skip(start).take(capacity) {
                let (offset, fragment) = if self.listing.is_some() {
                    let (prefix, fragment) = paths::split(query);
                    (prefix.len(), fragment)
                } else {
                    (0, query)
                };
                let marked = self.command == Some(Open)
                    && self.selection.contains(i) && !value.ends_with('/');
                let len = value.len();
                let focused = self.cycle.is_some() && i == selected;
                if self.command == Some(Open) {
                    rows.picker_result(value, offset.min(len)..len,
                        if self.cycle.is_some() { "" } else { fragment }, focused, marked);
                } else {
                    rows.result(value, offset.min(len)..len,
                        if self.cycle.is_some() { "" } else { fragment }, focused);
                }
            }
            if !notice.is_empty() {
                rows.push(notice.into());
            }
        } else {
            let mut entries = matches(query);
            if self.cycle.as_ref().is_some_and(|c| c.typed)
                && let Some(command) = lookup(&self.input)
                && !entries.iter().any(|s| s.entry.id == command.id)
            {
                entries = matches(command.name);
            }
            // Match F1: main menu stays command-first during filtering;
            // the selected result group displays descriptions first.
            let descriptions_first = !query.is_empty() && self.cycle.is_some();
            let columns = menu::Columns::new(
                size,
                entries.iter().map(|s| (s.syntax, s.description)),
                descriptions_first,
            );
            let selected = self.cycle.as_ref().and_then(|_| {
                let command = lookup(&self.input)?;
                entries.iter().position(|s| s.entry.id == command.id)
            });
            let start = selected
                .unwrap_or(0)
                .saturating_sub(capacity - 1)
                .min(entries.len().saturating_sub(capacity));
            for (i, s) in entries.into_iter().enumerate().skip(start).take(capacity) {
                let chosen = selected == Some(i);
                let (text, key, description) = columns.row(s.syntax, s.description, chosen);
                let q = if self.cycle.is_some() {
                    ""
                } else {
                    query.trim()
                };
                if menu::shortcut_rank(s.syntax, q).is_some() {
                    rows.shortcut_result(text, key, q, chosen);
                } else {
                    rows.result(text, description, q, chosen);
                }
            }
        }
        if !self.error.is_empty() {
            rows.push(self.error.clone());
        }
        rows.push(String::new());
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
        } else {
            "run"
        };
        rows.push(if self.command.is_none() && self.cycle.is_some() {
            "Tab: next  Enter: run  Backspace: search  Esc: cancel".into()
        } else if self.command.is_none() && !query.is_empty() && lookup(query.trim()).is_none() {
            "Tab/↑↓: choose  Enter: select  Esc: cancel".into()
        } else if self.command == Some(Open) {
            "Space: mark  Shift+↑↓: range  Enter: open  Esc: cancel".into()
        } else {
            format!("Tab: complete   Enter: {enter}   Esc: cancel")
        });
        rows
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
        Arg::Count => Value::Number(if input.is_empty() {
            1
        } else {
            input
                .parse()
                .ok()
                .filter(|n| (1..=100_000).contains(n))
                .ok_or("Count must be an integer from 1 to 100000")?
        }),
        Arg::Choice {
            required: false, ..
        } if input.is_empty() => Value::None,
        Arg::Choice {
            values: choices, ..
        } => {
            let choice = input.to_ascii_lowercase();
            let choice = if e.id == Profile && matches!(choice.as_str(), "select" | "helix2") {
                "edusel".to_owned()
            } else {
                choice
            };
            if !choices.contains(&choice.as_str()) {
                return Err("Choose one of the listed values");
            }
            Value::Choice(choice)
        }
    };
    Ok(Invocation { id: e.id, value })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_search_layout_selection_and_multiple_action_groups() {
        let size = Size {
            width: 120,
            height: 32,
        };
        let mut p = Palette::default();
        let initial = p.lines(size);
        assert!(
            initial
                .lines
                .iter()
                .any(|line| line.trim_start().starts_with("w ") && line.contains("Save file"))
        );
        for ch in "clo".chars() {
            p.type_char(ch);
        }
        let rows = p.lines(size);
        assert!(rows.lines[1].trim_start().starts_with("q "));
        assert!(
            rows.lines
                .iter()
                .any(|r| r.trim_start().starts_with("wq ") && r.contains("Close file after saving"))
        );
        assert!(rows.lines.iter().any(|r| r.trim_start().starts_with("wqa ")
            && r.contains("Close editor after saving all files")));
        assert!(matches!(p.enter(), Outcome::Stay));
        let rows = p.lines(size);
        assert_eq!(rows.spans.len(), 1);
        assert_eq!(rows.spans[0].role, menu::Role::Selected);
        assert!(rows.lines[1].starts_with("> Close file"));
        p.type_char('w');
        p.type_char('q');
        assert_eq!(p.input, "wq");
        assert_eq!(p.query(), "clo");
        assert!(matches!(
            p.enter(),
            Outcome::Run(Invocation {
                id: SaveClose,
                value: Value::None
            })
        ));
        let mut p = Palette::default();
        for ch in "discard".chars() {
            p.type_char(ch);
        }
        assert!(matches!(p.enter(), Outcome::Stay));
        assert!(p.cycle.is_some());
        // Restore the original search rather than silently running or losing it.
        p.event(Event::Key(crossterm::event::KeyEvent::new(
            KeyCode::Backspace,
            KeyModifiers::NONE,
        )));
        assert_eq!(p.input, "discard");
        assert!(p.cycle.is_none());
    }
    #[test]
    fn command_family_and_contiguous_search() {
        let names = |q| matches(q).iter().map(|s| s.syntax).collect::<Vec<_>>();
        assert_eq!(names("w"), ["w", "w <path>", "wq", "wqa"]);
        assert_eq!(names("SAVE"), ["w", "w <path>", "wq", "wqa"]);
        assert_eq!(names("save as"), ["w <path>"]);
        assert_eq!(names("q!"), ["q!"]);
        assert!(names("wabc").is_empty());
        assert!(names("sv").is_empty());
    }
    #[test]
    fn argument_label_and_fast_exact_execution() {
        let mut p = Palette::default();
        p.type_char('w');
        assert!(matches!(
            p.enter(),
            Outcome::Run(Invocation {
                id: Save,
                value: Value::None
            })
        ));
        p.complete(false);
        assert_eq!(p.label(), "Command w: ");
        assert!(p.input.is_empty());
        for ch in "new name.txt".chars() {
            p.type_char(ch);
        }
        assert!(
            matches!(p.enter(), Outcome::Run(Invocation { id: Save, value: Value::Path(path) }) if path == std::path::Path::new("new name.txt"))
        );
        let mut p = Palette::default();
        for ch in "wqa".chars() {
            p.type_char(ch);
        }
        assert!(matches!(
            p.enter(),
            Outcome::Run(Invocation {
                id: SaveQuit,
                value: Value::None
            })
        ));
        let mut p = Palette::default();
        for ch in "discard".chars() {
            p.type_char(ch);
        }
        assert!(matches!(p.enter(), Outcome::Stay));
    }
    #[test]
    fn explicit_palette_updates_without_a_timer() {
        let size = Size {
            width: 110,
            height: 32,
        };
        let mut p = Palette::default();
        p.type_char('w');
        let rows = p.lines(size).lines.join("\n");
        assert!(rows.contains("Save file") && rows.contains("Save all files"));
        assert!(!rows.contains("Open file"));
        p.type_char('z');
        assert!(!p.lines(size).lines.join("\n").contains("Save file"));
        p.event(Event::Key(crossterm::event::KeyEvent::new(
            KeyCode::Backspace,
            KeyModifiers::NONE,
        )));
        assert!(p.lines(size).lines.join("\n").contains("Save file"));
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
        let key = |code| Event::Key(crossterm::event::KeyEvent::new(code, KeyModifiers::NONE));
        p.event(key(KeyCode::Tab));
        p.event(key(KeyCode::Char(' ')));
        assert_eq!(p.input, values[0]);
        p.event(key(KeyCode::Down));
        p.event(key(KeyCode::Char(' ')));
        assert_eq!(p.selection.indices().collect::<Vec<_>>(), vec![0, 1]);
        p.event(key(KeyCode::Up));
        p.event(key(KeyCode::Char(' ')));
        assert_eq!(p.selection.indices().collect::<Vec<_>>(), vec![1]);
        p.event(key(KeyCode::Char(' ')));
        assert!(matches!(p.event(key(KeyCode::Enter)),
            Outcome::Run(Invocation { id: Open, value: Value::Paths(paths) })
                if paths == vec![paths::expand(&values[0]), paths::expand(&values[1])]));
    }

    #[test]
    fn command_and_choice_cycles_wrap() {
        let mut p = Palette::default();
        for ch in "save".chars() {
            p.type_char(ch);
        }
        for expected in ["w", "wq", "wqa", "w"] {
            p.complete(false);
            assert_eq!(p.input, expected);
        }
        p.complete(true);
        assert_eq!(p.input, "wqa");
        let mut p = Palette::arguments(Profile);
        for expected in ["classic", "edusel", "vim", "classic"] {
            p.complete(false);
            assert_eq!(p.input, expected);
        }
        p.complete(true);
        assert_eq!(p.input, "vim");
        assert!(
            matches!(p.enter(), Outcome::Run(Invocation { id: Profile, value: Value::Choice(v) }) if v == "vim")
        );
    }
}
