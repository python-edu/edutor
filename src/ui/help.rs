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
        }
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
        "Ctrl+: (F3 fallback)"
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
        entries.push(Entry::new(
            "Go to absolute line N (e.g. 10gg)",
            "Ngg",
            Run::Palette(Id::Goto, true),
        ));
    } else if profile == Profile::Vim {
        entries.push(Entry::new(
            "Go to absolute line N (e.g. 10G)",
            "NG",
            Run::Palette(Id::Goto, true),
        ));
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
    Run(Run),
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
    fn selected(&self, choices: &[Entry]) -> Option<usize> {
        if let Some(typed) = &self.typed {
            let normalized = typed.replace(' ', "");
            choices
                .iter()
                .position(|e| e.shortcut.replace(' ', "") == normalized)
        } else {
            self.selection.filter(|&i| i < choices.len())
        }
    }
    fn choose(&mut self, profile: Profile, backward: bool) {
        let choices = self.choices(profile);
        if choices.is_empty() {
            return;
        }
        let index = match self.selected(&choices) {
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
                    if let Some(i) = self.selected(&choices) {
                        return Outcome::Run(choices[i].run);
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
                        self.selection = None;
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
        let rows = self.rows(profile);
        let choices: Vec<_> = rows
            .iter()
            .flat_map(|r| r.entries.iter().cloned())
            .collect();
        let selected = self.selected(&choices);
        let selected_row = selected.and_then(|i| {
            let mut first = 0;
            rows.iter().position(|r| {
                first += r.entries.len();
                i < first
            })
        });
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
                &self.query,
                selected_row == Some(i),
                true,
            );
        }
        out.push(if self.typed.is_some() && selected.is_none() {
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
    overlay_capacity(size).saturating_sub(2).max(1)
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
            .take(capacity(size))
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
                    "Discard all changes and quit editor",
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
    fn retained_query_and_selection_have_independent_style_spans() {
        use super::menu::Role;
        let size = Size {
            width: 120,
            height: 32,
        };
        let mut h = Help {
            query: "sa".into(),
            ..Help::default()
        };
        h.choose(Profile::EduSel, false);
        let rows = h.lines(Profile::EduSel, size);
        assert!(rows.lines[0].contains("Shortcut: :w"));
        let spans = |role| {
            rows.spans
                .iter()
                .filter(move |s| s.role == role)
                .map(|s| (s.row, &rows.lines[s.row][s.range.clone()]))
                .collect::<Vec<_>>()
        };
        assert_eq!(spans(Role::Selected), [(1, ">"), (1, "Save file")]);
        assert_eq!(
            spans(Role::Match),
            [(1, "Sa"), (2, "Sa"), (3, "Sa"), (4, "Sa")]
        );
        h.choose(Profile::EduSel, false);
        let rows = h.lines(Profile::EduSel, size);
        assert!(rows.lines[0].contains("Shortcut: :w filename"));
        assert!(
            rows.spans
                .iter()
                .any(|s| s.row == 2 && s.role == Role::Selected)
        );
        assert!(
            rows.spans
                .iter()
                .any(|s| s.row == 1 && s.role == Role::Match)
        );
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
            Outcome::Run(Run::Keys("b"))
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
            Outcome::Run(Run::Keys("Ctrl+Up"))
        ));
        h.query = "save".into();
        assert!(
            h.rows(Profile::Classic)
                .iter()
                .all(|r| r.description.to_lowercase().contains("save"))
        );
    }
}
