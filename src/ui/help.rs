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
use edutor::{
    interaction::{bindings::by_id, keymap::Keymap},
    matching::natural_cmp,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Run {
    Keys(&'static str),
    Binding(&'static str),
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
    counted: Option<String>,
    count_run: Option<Run>,
    display_description: Option<String>,
    aliases: &'static [&'static str],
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
            count_run: None,
            display_description: None,
            aliases: &[],
        }
    }
    pub fn with_count(mut self, sequence: &str) -> Self {
        self.counted = Some(sequence.to_owned());
        self.count_run = Some(self.run);
        self
    }
    fn with_count_run(mut self, run: Run) -> Self {
        self.count_run = Some(run);
        self
    }
    pub fn with_effective_description(
        mut self,
        description: std::borrow::Cow<'static, str>,
    ) -> Self {
        if let std::borrow::Cow::Owned(text) = description {
            self.display_description = Some(text);
        }
        self
    }
    pub fn with_family(mut self, family: Family) -> Self {
        self.family = family;
        self
    }
    fn with_aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }
    pub fn with_group(mut self, group: &'static str) -> Self {
        self.group = group;
        self
    }
}

fn catalog(profile: Profile, keymap: &Keymap) -> Vec<Entry> {
    let mut entries = input::help(profile, keymap);
    let palette_key = keymap.key(profile, by_id("ui.palette").unwrap());
    entries.extend([
        Entry::new(
            input::palette_description(profile),
            palette_key,
            Run::OpenPalette,
        ),
        Entry::new(palette::description(Id::Profile, true), "F4", Run::Profile),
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
    if profile != Profile::Classic {
        let id = if profile == Profile::EduSel {
            "navigate.document.start"
        } else {
            "navigate.document.end"
        };
        let key = keymap.key(profile, by_id(id).unwrap());
        let default = if profile == Profile::EduSel {
            "gg"
        } else {
            "G"
        };
        let description = if profile == Profile::EduSel {
            "Go to absolute line N (e.g. 10gg)"
        } else {
            "Go to absolute line N (e.g. 10G)"
        };
        let mut entry = Entry::new(
            description,
            &format!("N{}", compact(key)),
            Run::Palette(Id::Goto, true),
        )
        .with_count(key)
        .with_count_run(Run::Binding(id));
        if compact(key) != default {
            entry.display_description =
                Some(description.replace(&format!("10{default}"), &format!("10{}", compact(key))));
        }
        entries.push(entry);
    }
    if profile == Profile::Vim {
        commands.extend([(Id::Next, false), (Id::Previous, false)]);
    }
    for (id, args) in commands {
        let key = format!(
            "{}{}{}",
            if palette_key == ":" {
                ":".to_owned()
            } else {
                format!("{} ", compact(palette_key))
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
                .with_family(palette::family(id, args))
                .with_aliases(palette::description_aliases(id)),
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
        description: entry
            .display_description
            .clone()
            .unwrap_or_else(|| entry.description.into()),
        entries: vec![entry],
    }
}
fn quick(profile: Profile, catalog: &[Entry]) -> Vec<Row> {
    // Curate the operations, not their default shortcuts. This order
    // remains meaningful when a profile's keymap is eventually replaced.
    let keys: &[(&str, &str, &str)] = match profile {
        Profile::EduSel => &[
            ("mode.insert.before", "", ""),
            ("navigate.selection.cancel", "", ""),
            ("navigate.character.left", "", ""),
            ("navigate.character.right", "", ""),
            ("navigate.line.down", "", ""),
            ("navigate.line.up", "", ""),
            ("navigate.document.start", "", ""),
            ("navigate.document.end", "", ""),
            (
                "navigate.selection.line_forward",
                "navigate.selection.line_backward",
                "Select lines forward / backward",
            ),
            ("edit.text.delete_forward", "", ""),
            ("edit.history.undo", "edit.history.redo", ""),
        ],
        Profile::Vim => &[
            ("mode.insert.before", "", ""),
            ("navigate.selection.cancel", "", ""),
            ("navigate.character.left", "", ""),
            ("navigate.character.right", "", ""),
            ("navigate.line.down", "", ""),
            ("navigate.line.up", "", ""),
            ("navigate.document.start", "", ""),
            ("navigate.document.end", "", ""),
            (
                "edit.text.delete_forward",
                "edit.text.delete_backward",
                "Delete character forward / backward",
            ),
            ("edit.lines.delete", "", ""),
            ("edit.history.undo", "edit.history.redo", ""),
        ],
        Profile::Classic => &[
            ("navigate.selection.cancel", "", ""),
            ("navigate.character.left", "", ""),
            ("navigate.character.right", "", ""),
            ("navigate.line.down", "", ""),
            ("navigate.line.up", "", ""),
            ("navigate.document.start", "", ""),
            ("navigate.document.end", "", ""),
            (
                "navigate.selection.line_forward",
                "navigate.selection.line_backward",
                "Select lines forward / backward",
            ),
            ("edit.text.delete_forward", "", ""),
            ("edit.history.undo", "edit.history.redo", ""),
        ],
    };
    let binding_run = |id| Run::Binding(by_id(id).expect("curated operation exists").id);
    let by_run = |run| catalog.iter().find(|e| e.run == run).cloned().map(single);
    let mut rows: Vec<_> = [Run::OpenPalette, Run::Profile]
        .into_iter()
        .filter_map(by_run)
        .collect();
    for (index, (id, other_id, desc)) in keys.iter().enumerate() {
        // Put the file commands immediately after mode/cancel, before movement.
        if index == if profile == Profile::Classic { 1 } else { 2 } {
            let file = if profile == Profile::Classic {
                [
                    Run::Palette(Id::Open, true),
                    binding_run("file.save"),
                    binding_run("file.save_as"),
                    binding_run("file.close"),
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
        let Some(first) = catalog.iter().find(|e| e.run == binding_run(id)).cloned() else {
            continue;
        };
        let mut row = single(first);
        if !desc.is_empty() {
            row.description = (*desc).into();
        }
        if !other_id.is_empty() {
            if let Some(other) = catalog
                .iter()
                .find(|e| e.run == binding_run(other_id))
                .cloned()
            {
                row.label = format!("{} / {}", row.label, other.shortcut);
                if desc.is_empty() {
                    row.description = format!("{} / {}", row.description, other.description);
                }
                row.entries.push(other);
            }
        } else if profile != Profile::Classic
            && matches!(
                *id,
                "navigate.character.left"
                    | "navigate.character.right"
                    | "navigate.line.down"
                    | "navigate.line.up"
            )
        {
            row.label = format!("{} / N{}", row.label, row.label);
        }
        rows.push(row);
    }
    rows.extend(by_run(Run::Palette(Id::Shortcuts, false)));
    rows
}

#[derive(Default)]
pub(super) struct Help {
    full: bool,
    keymap: Keymap,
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
    pub fn with_keymap(mut self, keymap: &Keymap) -> Self {
        self.keymap = keymap.clone();
        self
    }
    pub fn set_keymap(&mut self, keymap: &Keymap) {
        self.keymap = keymap.clone();
        self.reset_selection();
    }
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
        let catalog = catalog(profile, &self.keymap);
        if !self.full && self.query.is_empty() {
            return quick(profile, &catalog);
        }
        let mut entries: Vec<_> = catalog
            .iter()
            .cloned()
            .filter_map(|mut e| {
                let key_rank = menu::shortcut_rank(&e.shortcut, &self.query);
                let desc = menu::descriptive_match(e.description, e.aliases, e.family, &self.query);
                let r = if let Some(r) = key_rank {
                    r
                } else {
                    let (r, description, family) = desc?;
                    if e.description != description {
                        e.display_description = None;
                    }
                    e.description = description;
                    e.family = family;
                    r + 2
                };
                Some((r, e))
            })
            .collect();
        entries.sort_by(|(ar, a), (br, b)| {
            ar.cmp(br)
                .then_with(|| {
                    menu::description_cmp(a.description, a.family, b.description, b.family)
                })
                .then_with(|| a.group.cmp(b.group))
                .then_with(|| natural_cmp(&a.shortcut, &b.shortcut))
        });
        // On an explicitly typed member of a paired quick-help row, show
        // that very same pair with the matching action first in the choices.
        // This keeps both inverse actions discoverable without duplicate rows.
        let pair = quick(profile, &catalog)
            .into_iter()
            .find(|r| r.entries.len() > 1 && r.entries.iter().any(|e| e.shortcut == self.query));
        let mut rows = Vec::new();
        if let Some(mut pair) = pair {
            pair.entries.sort_by_key(|e| e.shortcut != self.query);
            entries.retain(|(_, e)| !pair.entries.iter().any(|p| p.run == e.run));
            rows.push(pair);
        }
        rows.extend(entries.into_iter().map(|(_, e)| single(e)));
        rows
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
        let catalog = catalog(profile, &self.keymap);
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
                    .as_deref()
                    .is_some_and(|s| compact(s).replace(' ', "") == key)
            })?
        };
        entry.counted.as_ref()?;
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
                            let run = count.map_or(entry.run, |_| entry.count_run.unwrap());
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
        // F1 remains key-first while filtering; entering a searched group
        // changes the arrangement. The explicitly opened full list already
        // uses the description-first arrangement.
        let full = self.full || (!self.query.is_empty() && self.choosing());
        let columns = menu::Columns::new(
            size,
            rows.iter()
                .map(|r| (r.label.as_str(), r.description.as_str())),
            full,
        );
        for (i, row) in rows.iter().enumerate().skip(top).take(cap) {
            let (text, key, description) =
                columns.row(&row.label, &row.description, selected_row == Some(i));
            let query = if self.choosing() { "" } else { &self.query };
            if row
                .entries
                .iter()
                .any(|e| menu::shortcut_rank(&e.shortcut, query).is_some())
            {
                out.shortcut_result(text, key, query, selected_row == Some(i));
            } else {
                out.result(text, description, query, selected_row == Some(i));
            }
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
pub(super) fn prefix(prefix: &str, items: Vec<(String, String)>, size: Size) -> Vec<String> {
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
    use edutor::matching::rank;
    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    #[test]
    fn actual_shortcuts_precede_description_matches_and_pairs_are_consistent() {
        let size = Size {
            width: 120,
            height: 32,
        };
        let mut h = Help::default();
        for (query, expected) in [("gg", "gg"), ("ge", "ge"), ("g", "gg")] {
            h.query = query.into();
            let rows = h.rows(Profile::EduSel);
            assert_eq!(rows[0].label, expected);
        }
        let rows = h.rows(Profile::EduSel);
        let prefix_count = rows.iter().take_while(|r| r.label.starts_with('g')).count();
        assert_eq!(prefix_count, 7);
        assert!(
            rows[prefix_count..]
                .iter()
                .all(|r| !r.label.starts_with('g'))
        );
        for (query, run) in [("u", "u"), ("U", "U"), ("x", "x"), ("X", "X")] {
            h.query = query.into();
            let rows = h.rows(Profile::EduSel);
            let quick = quick(
                Profile::EduSel,
                &catalog(Profile::EduSel, &Keymap::default()),
            );
            let original = quick.iter().find(|r| r.label == rows[0].label).unwrap();
            assert_eq!(rows[0].description, original.description);
            assert_eq!(rows[0].entries[0].shortcut, run);
            let painted = h.lines(Profile::EduSel, size);
            assert!(
                painted
                    .spans
                    .iter()
                    .any(|s| s.row == 1 && &painted.lines[1][s.range.clone()] == query)
            );
            h.event(key(KeyCode::Enter), Profile::EduSel, size);
            assert!(
                matches!(h.event(key(KeyCode::Enter), Profile::EduSel, size),
                    Outcome::Run(Run::Binding(id), None) if by_id(id).unwrap().key(Profile::EduSel) == run)
            );
            h.reset_selection();
        }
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
                .map(|r| {
                    menu::shortcut_rank(&r.label, "s")
                        .unwrap_or_else(|| rank(&r.description, "s").unwrap() + 2)
                })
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
            assert_eq!(close[2].description, "Close file after saving");
            assert_eq!(close[3].description, "Close editor after saving all files");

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
                    Outcome::Run(Run::Binding(id), Some(5)) if by_id(id).unwrap().key(profile) == sequence));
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
            Outcome::Run(Run::Binding("navigate.selection.line_forward"), Some(5))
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
            Outcome::Run(Run::Binding("navigate.document.start"), Some(5))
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
            Outcome::Run(Run::Binding("navigate.word.previous"), None)
        ));
        let mut h = Help::full();
        h.query = "Ctrl+y".into();
        assert_eq!(h.rows(Profile::Classic)[0].description, "Undo / Redo");
        h.query = "first line".into();
        h.event(key(KeyCode::Tab), Profile::Classic, size);
        h.event(
            Event::Key(KeyEvent::new(KeyCode::Up, KeyModifiers::CONTROL)),
            Profile::Classic,
            size,
        );
        assert!(matches!(
            h.event(key(KeyCode::Enter), Profile::Classic, size),
            Outcome::Run(Run::Binding("navigate.document.start"), None)
        ));
        h.query = "save".into();
        assert!(
            h.rows(Profile::Classic)
                .iter()
                .all(|r| r.description.to_lowercase().contains("save"))
        );
    }
}
