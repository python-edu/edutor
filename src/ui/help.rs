//! One searchable help list, derived from actual profile bindings and the
//! palette catalog. Search text and shortcut selection are separate states.
use super::{
    input::{self, Profile},
    layout::{Size, fit},
    menu::{self, Family},
    palette::{self, Id},
    terminal::overlay_capacity,
};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use edutor::matching::{natural_cmp, rank};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Run {
    Keys(&'static str),
    Visual(&'static str),
    Palette(Id, bool),
    OpenPalette,
    Profile,
}

#[derive(Clone)]
pub(super) struct Entry {
    description: &'static str,
    group: &'static str,
    shortcut: String,
    run: Run,
    family: Family,
    counted: Option<&'static str>,
}
fn compact(key: &str) -> String {
    if key.split_whitespace().all(|s| s.chars().count() == 1) {
        key.split_whitespace().collect()
    } else {
        key.to_owned()
    }
}
impl Entry {
    pub fn new(description: &'static str, key: &str, run: Run) -> Self {
        Self {
            description,
            group: "",
            shortcut: compact(key),
            run,
            family: None,
            counted: None,
        }
    }
    pub fn with_count(mut self, sequence: &'static str) -> Self {
        self.counted = Some(sequence);
        self
    }
    pub fn with_family(mut self, family: Family) -> Self {
        self.family = family;
        self
    }
    pub fn with_group(mut self, group: &'static str) -> Self {
        self.group = group;
        self
    }
}

fn catalog(profile: Profile) -> Vec<Entry> {
    let mut entries = input::help(profile);
    let palette_key = if profile == Profile::Classic {
        "Ctrl+:"
    } else {
        ":"
    };
    entries.extend([
        Entry::new(
            "Open command palette (type commands)",
            palette_key,
            Run::OpenPalette,
        ),
        Entry::new("Switch profile: Classic, EduSel, Vim", "F4", Run::Profile),
    ]);
    // Do not duplicate operations already available as direct bindings.
    let mut commands = vec![
        (Id::Open, true),
        (Id::ForceClose, false),
        (Id::Quit, false),
        (Id::ForceQuit, false),
        (Id::SaveClose, false),
        (Id::SaveQuit, false),
        (Id::Shortcuts, false),
        (Id::Hints, false),
    ];
    if profile != Profile::Classic {
        commands.extend([
            (Id::Save, false),
            (Id::Save, true),
            (Id::New, false),
            (Id::Close, false),
        ]);
    } else {
        commands.extend([(Id::Up, true), (Id::Down, true)]);
    }
    if profile == Profile::EduSel {
        entries.push(
            Entry::new(
                "Go to absolute line N (e.g. 10gg)",
                "Ngg",
                Run::Palette(Id::Goto, true),
            )
            .with_count("g g"),
        );
    } else if profile == Profile::Vim {
        entries.push(
            Entry::new(
                "Go to absolute line N (e.g. 10G)",
                "NG",
                Run::Palette(Id::Goto, true),
            )
            .with_count("G"),
        );
    }
    if profile == Profile::Vim {
        commands.extend([(Id::Next, false), (Id::Previous, false)]);
    }
    for (id, args) in commands {
        let key = format!(
            "{}{}{}",
            if profile == Profile::Classic {
                "Ctrl+: "
            } else {
                ":"
            },
            palette::name(id),
            if args {
                match id {
                    Id::Save => " filename",
                    Id::Up | Id::Down => " N",
                    _ => "",
                }
            } else {
                ""
            }
        );
        entries.push(
            Entry::new(palette::description(id, args), &key, Run::Palette(id, args))
                .with_family(palette::family(id, args)),
        );
    }
    entries
}

/// A quick-help row may present two related directions or undo/redo on one line.
/// Each choice retains its own operation when the user selects it.
struct Row {
    entries: Vec<Entry>,
    label: String,
    description: String,
}
fn single(entry: Entry) -> Row {
    Row {
        label: entry.shortcut.clone(),
        description: entry.description.into(),
        entries: vec![entry],
    }
}
fn quick(profile: Profile, catalog: &[Entry]) -> Vec<Row> {
    let keys: &[(&str, &str, &str)] = match profile {
        Profile::EduSel => &[
            ("i", "", "Enter Insert mode to type text"),
            ("Esc", "", ""),
            ("h", "", ""),
            ("l", "", ""),
            ("j", "", ""),
            ("k", "", ""),
            ("gg", "", ""),
            ("ge", "", ""),
            ("x", "X", "Select lines forward / backward"),
            ("d", "", ""),
            ("u", "U", "Undo / Redo"),
        ],
        Profile::Vim => &[
            ("i", "", "Enter Insert mode to type text"),
            ("Esc", "", ""),
            ("h", "", ""),
            ("l", "", ""),
            ("j", "", ""),
            ("k", "", ""),
            ("gg", "", ""),
            ("G", "", ""),
            ("x", "X", "Delete character forward / backward"),
            ("dd", "", ""),
            ("u", "Ctrl+r", "Undo / Redo"),
        ],
        Profile::Classic => &[
            ("Esc", "", ""),
            ("Left", "", "Move left one character"),
            ("Right", "", "Move right one character"),
            ("Down", "", "Move down one line"),
            ("Up", "", "Move up one line"),
            ("Ctrl+Up", "", ""),
            ("Ctrl+Down", "", ""),
            ("Shift+Down", "Shift+Up", "Select lines forward / backward"),
            ("Delete", "", ""),
            ("Ctrl+z", "Ctrl+y", "Undo / Redo"),
        ],
    };
    let by_run = |run| catalog.iter().find(|e| e.run == run).cloned().map(single);
    let mut rows: Vec<_> = [Run::OpenPalette, Run::Profile]
        .into_iter()
        .filter_map(by_run)
        .collect();
    for (index, (key, second, desc)) in keys.iter().enumerate() {
        // Put the file commands immediately after mode/cancel, before movement.
        if index == if profile == Profile::Classic { 1 } else { 2 } {
            let file = if profile == Profile::Classic {
                [
                    Run::Palette(Id::Open, true),
                    Run::Keys("Ctrl+s"),
                    Run::Keys("Ctrl+Shift+s"),
                    Run::Keys("Ctrl+q"),
                    Run::Palette(Id::ForceClose, false),
                ]
            } else {
                [
                    Run::Palette(Id::Open, true),
                    Run::Palette(Id::Save, false),
                    Run::Palette(Id::Save, true),
                    Run::Palette(Id::Close, false),
                    Run::Palette(Id::ForceClose, false),
                ]
            };
            rows.extend(file.into_iter().filter_map(by_run));
        }
        let Some(first) = catalog.iter().find(|e| e.shortcut == *key).cloned() else {
            continue;
        };
        let mut row = single(first);
        if !desc.is_empty() {
            row.description = (*desc).into();
        }
        if !second.is_empty() {
            if let Some(other) = catalog.iter().find(|e| e.shortcut == *second).cloned() {
                row.label = format!("{key} / {second}");
                row.entries.push(other);
            }
        } else if profile != Profile::Classic && matches!(*key, "h" | "l" | "j" | "k") {
            row.label = format!("{key} / N{key}");
        }
        rows.push(row);
    }
    rows.extend(by_run(Run::Palette(Id::Shortcuts, false)));
    rows
}

#[derive(Default)]
pub(super) struct Help {
    full: bool,
    query: String,
    selection: Option<usize>,
    typed: Option<String>,
    top: usize,
}
pub(super) enum Outcome {
    Stay,
    Close,
    Run(Run, Option<u32>),
}
impl Help {
    pub fn full() -> Self {
        Self {
            full: true,
            ..Self::default()
        }
    }
    pub fn choosing(&self) -> bool {
        self.selection.is_some() || self.typed.is_some()
    }
    pub fn reset_selection(&mut self) {
        self.selection = None;
        self.typed = None;
        self.top = 0;
    }
    fn rows(&self, profile: Profile) -> Vec<Row> {
        let catalog = catalog(profile);
        if !self.full && self.query.is_empty() {
            return quick(profile, &catalog);
        }
        let mut entries: Vec<_> = catalog
            .into_iter()
            .filter_map(|e| rank(e.description, &self.query).map(|r| (r, e)))
            .collect();
        entries.sort_by(|(ar, a), (br, b)| {
            ar.cmp(br)
                .then_with(|| {
                    menu::description_cmp(a.description, a.family, b.description, b.family)
                })
                .then_with(|| a.group.cmp(b.group))
                .then_with(|| natural_cmp(&a.shortcut, &b.shortcut))
        });
        entries.into_iter().map(|(_, e)| single(e)).collect()
    }
    fn choices(&self, profile: Profile) -> Vec<Entry> {
        self.rows(profile)
            .into_iter()
            .flat_map(|r| r.entries)
            .collect()
    }
    /// The editable shortcut field is not a second search. Resolve only
    /// catalog entries; a count alone applies to the originally chosen entry.
    /// A complete explicit shortcut may identify a different registered row.
    fn typed_match(&self, profile: Profile, choices: &[Entry]) -> Option<(Entry, Option<u32>)> {
        let typed = self.typed.as_ref()?.replace(' ', "");
        let catalog = catalog(profile);
        let exact = |e: &&Entry| e.shortcut.replace(' ', "") == typed;
        if let Some(entry) = choices
            .iter()
            .find(exact)
            .or_else(|| catalog.iter().find(exact))
        {
            return Some((entry.clone(), None));
        }
        let text = if profile == Profile::Classic {
            typed.strip_prefix("Ctrl+").unwrap_or(&typed)
        } else {
            &typed
        };
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || text.starts_with('0') {
            return None;
        }
        let count = text[..digits]
            .parse::<u32>()
            .ok()
            .filter(|n| *n <= 100_000)?;
        let key = &text[digits..];
        let entry = if key.is_empty() {
            choices.get(self.selection?)?
        } else {
            catalog.iter().find(|e| {
                e.counted
                    .is_some_and(|s| compact(s).replace(' ', "") == key)
            })?
        };
        entry.counted?;
        Some((entry.clone(), Some(count)))
    }
    fn selected(&self, profile: Profile, choices: &[Entry]) -> Option<usize> {
        if self.typed.is_some() {
            let (entry, _) = self.typed_match(profile, choices)?;
            choices
                .iter()
                .position(|e| e.run == entry.run && e.shortcut == entry.shortcut)
        } else {
            self.selection.filter(|&i| i < choices.len())
        }
    }
    fn choose(&mut self, profile: Profile, backward: bool) {
        let choices = self.choices(profile);
        if choices.is_empty() {
            return;
        }
        let index = match self.selected(profile, &choices) {
            Some(i) if backward => (i + choices.len() - 1) % choices.len(),
            Some(i) => (i + 1) % choices.len(),
            None if backward => choices.len() - 1,
            None => 0,
        };
        self.typed = None;
        self.selection = Some(index);
    }
    pub fn event(&mut self, event: Event, profile: Profile, size: Size) -> Outcome {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                KeyCode::Esc | KeyCode::F(1) => return Outcome::Close,
                KeyCode::Tab | KeyCode::BackTab => self.choose(
                    profile,
                    key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT),
                ),
                KeyCode::Down | KeyCode::Up if key.modifiers.is_empty() => {
                    self.choose(profile, key.code == KeyCode::Up);
                }
                KeyCode::Enter if key.kind == KeyEventKind::Press => {
                    let choices = self.choices(profile);
                    if self.typed.is_some() {
                        if let Some((entry, count)) = self.typed_match(profile, &choices) {
                            let run =
                                count.map_or(entry.run, |_| Run::Keys(entry.counted.unwrap()));
                            return Outcome::Run(run, count);
                        }
                    } else if let Some(i) = self.selected(profile, &choices) {
                        return Outcome::Run(choices[i].run, None);
                    }
                    if !self.choosing() {
                        self.choose(profile, false);
                    }
                }
                KeyCode::Backspace => {
                    if self.choosing() {
                        if let Some(typed) = &mut self.typed {
                            if typed.pop().is_none() {
                                self.reset_selection();
                            }
                        } else {
                            self.reset_selection();
                        }
                    } else {
                        self.query.pop();
                        self.top = 0;
                    }
                }
                KeyCode::PageUp => {
                    self.top = self.top.saturating_sub(capacity(size));
                    self.selection = None;
                    self.typed = None;
                }
                KeyCode::PageDown => {
                    self.top = (self.top + capacity(size))
                        .min(self.rows(profile).len().saturating_sub(capacity(size)));
                    self.selection = None;
                    self.typed = None;
                }
                _ if self.choosing() => {
                    if let Some(token) = input::key_name(key) {
                        let typed = self.typed.get_or_insert_with(String::new);
                        typed.push_str(&token);
                    }
                }
                KeyCode::Char(c)
                    if !c.is_control() && (key.modifiers - KeyModifiers::SHIFT).is_empty() =>
                {
                    self.query.push(c);
                    self.top = 0;
                }
                _ => {}
            },
            Event::Paste(text) if !self.choosing() => {
                self.query.extend(text.chars().filter(|c| !c.is_control()));
                self.top = 0;
            }
            Event::Mouse(mouse) => match mouse.kind {
                MouseEventKind::ScrollUp => {
                    self.top = self.top.saturating_sub(3);
                    self.selection = None;
                    self.typed = None;
                }
                MouseEventKind::ScrollDown => {
                    self.top =
                        (self.top + 3).min(self.rows(profile).len().saturating_sub(capacity(size)));
                    self.selection = None;
                    self.typed = None;
                }
                _ => {}
            },
            _ => {}
        }
        Outcome::Stay
    }
    pub fn label(&self, profile: Profile) -> String {
        format!(
            "{} | {}  ·  {}: ",
            profile.name(),
            if self.full { "Shortcuts" } else { "Help" },
            if self.choosing() {
                "Shortcut"
            } else {
                "Search"
            }
        )
    }
    pub fn lines(&self, profile: Profile, size: Size) -> menu::Rows {
        let mut rows = self.rows(profile);
        let choices: Vec<_> = rows
            .iter()
            .flat_map(|r| r.entries.iter().cloned())
            .collect();
        let selected = self.selected(profile, &choices);
        let external = self
            .typed_match(profile, &choices)
            .filter(|_| selected.is_none());
        let selected_row = selected.and_then(|i| {
            let mut first = 0;
            rows.iter().position(|r| {
                first += r.entries.len();
                i < first
            })
        });
        let selected_row = if let Some((entry, _)) = &external {
            rows = vec![single(entry.clone())];
            Some(0)
        } else {
            if self.typed.is_some() && selected_row.is_none() {
                rows.clear();
            }
            selected_row
        };
        let value = if let Some(typed) = &self.typed {
            typed
        } else if let Some(index) = selected {
            &choices[index].shortcut
        } else {
            &self.query
        };
        let mut out = menu::Rows::default();
        out.push(format!("{}{value}", self.label(profile)));
        let cap = capacity(size);
        let top = if let Some(index) = selected_row {
            self.top.min(index).max(index.saturating_sub(cap - 1))
        } else {
            self.top
        }
        .min(rows.len().saturating_sub(cap));
        let full = self.full || !self.query.is_empty();
        let width = size.width.saturating_sub(12).max(10);
        let max_key = rows.iter().map(|r| r.label.len()).max().unwrap_or(1);
        let key_width = max_key.min((width / 2).max(5));
        let desc_width = rows
            .iter()
            .map(|r| r.description.len())
            .max()
            .unwrap_or(1)
            .min(width.saturating_sub(key_width + 3).max(1));
        for (i, row) in rows.iter().enumerate().skip(top).take(cap) {
            let mark = if selected_row == Some(i) { '>' } else { ' ' };
            let (left, right, col) = if full {
                (
                    fit(&row.description, desc_width),
                    fit(&row.label, key_width),
                    desc_width,
                )
            } else {
                (
                    fit(&row.label, key_width),
                    fit(&row.description, desc_width),
                    key_width,
                )
            };
            let text = format!("{mark} {left:<col$}  {right}");
            let description = if full {
                2..2 + left.len()
            } else {
                text.len() - right.len()..text.len()
            };
            out.result(
                text,
                description,
                if self.choosing() { "" } else { &self.query },
                selected_row == Some(i),
            );
        }
        out.push(String::new());
        out.push(if self.typed.is_some() && selected_row.is_none() {
            "No matching shortcut  Tab: choose  Backspace: edit/search  Esc: close".into()
        } else if self.choosing() {
            "Tab: next  Type shortcut  Enter: run  Backspace: edit/search  Esc: close".into()
        } else {
            "Tab/↑↓: choose  Enter: select  Esc: close".into()
        });
        out
    }
}
pub(super) fn capacity(size: Size) -> usize {
    overlay_capacity(size).saturating_sub(3).max(1)
}
pub(super) fn prefix(prefix: &str, items: Vec<(String, &'static str)>, size: Size) -> Vec<String> {
    let mut rows = vec![if prefix == "Ctrl" {
        "Hold Ctrl, press a listed shortcut; release to close".into()
    } else if prefix.starts_with("Ctrl+") {
        format!("{prefix}: press next key (Ctrl may stay held)")
    } else {
        format!("{prefix}: press next key")
    }];
    let key_width = items
        .iter()
        .map(|(key, _)| key.len())
        .max()
        .unwrap_or(1)
        .min(18);
    rows.extend(
        items
            .into_iter()
            .take(overlay_capacity(size).saturating_sub(2).max(1))
            .map(|(key, desc)| format!("{:<key_width$}  {desc}", fit(&key, key_width))),
    );
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEvent;
    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    #[test]
    fn semantic_families_keep_match_rank_and_natural_order() {
        let mut h = Help::full();
        let labels = |h: &Help, profile| {
            h.rows(profile)
                .into_iter()
                .map(|r| r.label)
                .collect::<Vec<_>>()
        };
        for profile in [Profile::EduSel, Profile::Vim, Profile::Classic] {
            h.query = "sa".into();
            let expected = if profile == Profile::Classic {
                ["Ctrl+s", "Ctrl+Shift+s", "Ctrl+: wq", "Ctrl+: wqa"]
            } else {
                [":w", ":w filename", ":wq", ":wqa"]
            };
            assert_eq!(labels(&h, profile), expected);
            h.query = "s".into();
            let rows = h.rows(profile);
            let expected: Vec<_> = rows
                .iter()
                .filter(|r| r.description.starts_with("Save"))
                .map(|r| r.label.as_str())
                .collect();
            assert_eq!(expected.len(), 4);
            let indexes: Vec<_> = rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.description.starts_with("Save"))
                .map(|(i, _)| i)
                .collect();
            assert_eq!(indexes[3] - indexes[0], 3);
            let ranks: Vec<_> = rows
                .iter()
                .map(|r| rank(&r.description, "s").unwrap())
                .collect();
            assert!(ranks.windows(2).all(|p| p[0] <= p[1]));
            let prefix: Vec<_> = rows
                .iter()
                .filter(|r| r.description.starts_with('S'))
                .map(|r| r.description.split_whitespace().next().unwrap())
                .collect();
            assert!(prefix.windows(2).all(|p| natural_cmp(p[0], p[1]).is_le()));
            h.query = "close".into();
            let close = h.rows(profile);
            assert_eq!(close[0].description, "Close file");
            assert_eq!(close[1].description, "Close file (discard changes)");
            assert_eq!(close[2].description, "Save and close file");

            // Exact match always outranks family order.
            h.query = "Save all files and quit editor".into();
            assert_eq!(labels(&h, profile).len(), 1);
            h.query = "q".into();
            let rows = h.rows(profile);
            assert_eq!(
                rows.iter()
                    .map(|r| r.description.as_str())
                    .filter(|d| d.contains("quit") || d.starts_with("Quit"))
                    .collect::<Vec<_>>(),
                [
                    "Quit editor",
                    "Quit editor (discard all changes)",
                    "Save all files and quit editor"
                ]
            );
        }
        h.query = "insert".into();
        for profile in [Profile::EduSel, Profile::Vim] {
            assert_eq!(labels(&h, profile), ["a", "A", "i", "I"]);
        }
        h.query = "insert at".into();
        assert_eq!(labels(&h, Profile::EduSel), ["A", "I"]);
    }
    #[test]
    fn search_and_selected_rows_have_distinct_styles_and_footer_spacing() {
        use super::menu::Role;
        let size = Size {
            width: 120,
            height: 32,
        };
        let mut h = Help {
            query: "sa".into(),
            ..Help::default()
        };
        let rows = h.lines(Profile::EduSel, size);
        assert_eq!(
            rows.spans
                .iter()
                .map(|s| (s.role, &rows.lines[s.row][s.range.clone()]))
                .collect::<Vec<_>>(),
            vec![(Role::Match, "Sa"); 4]
        );
        for index in 1..=4 {
            h.choose(Profile::EduSel, false);
            let rows = h.lines(Profile::EduSel, size);
            assert_eq!(rows.spans.len(), 1);
            let span = &rows.spans[0];
            assert_eq!(span.role, Role::Selected);
            assert_eq!(span.row, index);
            assert_eq!(span.range, 0..rows.lines[index].len());
            assert!(rows.lines[index].starts_with("> Save"));
            assert!(rows.lines[rows.lines.len() - 2].is_empty());
        }
        h.reset_selection();
        assert_eq!(h.query, "sa");
        assert_eq!(h.lines(Profile::EduSel, size).spans.len(), 4);
        // Initial quick-help layout also colors the entire row, including its
        // shortcut on the left.
        let mut h = Help::default();
        h.choose(Profile::Classic, false);
        let rows = h.lines(Profile::Classic, size);
        assert!(rows.lines[1].starts_with("> Ctrl+:"));
        assert_eq!(rows.spans[0].range, 0..rows.lines[1].len());
    }

    #[test]
    fn counted_shortcuts_resolve_to_registered_actions() {
        let size = Size {
            width: 120,
            height: 32,
        };
        for profile in [Profile::EduSel, Profile::Vim] {
            for (query, typed, sequence) in [
                ("ri", "5", "l"),
                ("ri", "5l", "l"),
                ("left", "5", "h"),
                ("left", "5h", "h"),
                ("ri", "5h", "h"),
                ("left", "5l", "l"),
            ] {
                let mut h = Help {
                    query: query.into(),
                    ..Help::default()
                };
                h.event(key(KeyCode::Enter), profile, size);
                for ch in typed.chars() {
                    h.event(key(KeyCode::Char(ch)), profile, size);
                }
                let rows = h.lines(profile, size);
                let marked = &rows.lines[rows.spans[0].row];
                assert!(
                    marked.contains(if sequence == "h" {
                        "Move left"
                    } else {
                        "Move right"
                    }),
                    "{marked}"
                );
                assert!(matches!(h.event(key(KeyCode::Enter), profile, size),
                    Outcome::Run(Run::Keys(s), Some(5)) if s == sequence));
            }
            for bad in ["5r", "5q", "5:wqa", "100001l"] {
                let mut h = Help {
                    query: "ri".into(),
                    ..Help::default()
                };
                h.choose(profile, false);
                for ch in bad.chars() {
                    h.event(key(KeyCode::Char(ch)), profile, size);
                }
                let rows = h.lines(profile, size);
                assert!(rows.lines.last().unwrap().contains("No matching shortcut"));
                assert!(rows.spans.is_empty());
                assert!(matches!(
                    h.event(key(KeyCode::Enter), profile, size),
                    Outcome::Stay
                ));
            }
        }
        let mut h = Help {
            query: "select lines forward".into(),
            ..Help::default()
        };
        h.choose(Profile::Classic, false);
        h.event(key(KeyCode::Char('5')), Profile::Classic, size);
        assert!(matches!(
            h.event(key(KeyCode::Enter), Profile::Classic, size),
            Outcome::Run(Run::Keys("Shift+Down"), Some(5))
        ));
        let mut h = Help {
            query: "absolute line".into(),
            ..Help::default()
        };
        h.choose(Profile::EduSel, false);
        for ch in "5gg".chars() {
            h.event(key(KeyCode::Char(ch)), Profile::EduSel, size);
        }
        assert!(matches!(
            h.event(key(KeyCode::Enter), Profile::EduSel, size),
            Outcome::Run(Run::Keys("g g"), Some(5))
        ));
    }
    #[test]
    fn search_then_type_shortcut_and_run() {
        let size = Size {
            width: 120,
            height: 32,
        };
        let mut h = Help::default();
        for ch in "word".chars() {
            h.event(key(KeyCode::Char(ch)), Profile::EduSel, size);
        }
        assert!(
            h.rows(Profile::EduSel)
                .iter()
                .all(|row| row.description.to_lowercase().contains("word"))
        );
        h.event(key(KeyCode::Tab), Profile::EduSel, size);
        h.event(key(KeyCode::Char('b')), Profile::EduSel, size);
        assert!(matches!(
            h.event(key(KeyCode::Enter), Profile::EduSel, size),
            Outcome::Run(Run::Keys("b"), None)
        ));
        let mut h = Help::full();
        h.query = "Ctrl+y".into();
        assert!(h.rows(Profile::Classic).is_empty());
        h.query = "first line".into();
        h.event(key(KeyCode::Tab), Profile::Classic, size);
        h.event(
            Event::Key(KeyEvent::new(KeyCode::Up, KeyModifiers::CONTROL)),
            Profile::Classic,
            size,
        );
        assert!(matches!(
            h.event(key(KeyCode::Enter), Profile::Classic, size),
            Outcome::Run(Run::Keys("Ctrl+Up"), None)
        ));
        h.query = "save".into();
        assert!(
            h.rows(Profile::Classic)
                .iter()
                .all(|r| r.description.to_lowercase().contains("save"))
        );
    }
}
