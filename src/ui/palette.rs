//! One palette state machine and command catalog. Command text is distinct
//! from arguments; completion never implicitly executes a search match.
use super::{
    layout::Size,
    menu::{self, Family},
    paths,
    terminal::overlay_capacity,
};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use edutor::matching::{natural_cmp, rank};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Id {
    Save,
    SaveClose,
    SaveQuit,
    Goto,
    FirstNonblank,
    New,
    Open,
    Close,
    ForceClose,
    Quit,
    ForceQuit,
    Next,
    Previous,
    Profile,
    SelectLines,
    DeleteLines,
    Up,
    Down,
    Keys,
    Hints,
    Shortcuts,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Arg {
    None,
    Path {
        required: bool,
    },
    Line,
    Count,
    Choice {
        values: &'static [&'static str],
        required: bool,
    },
}
impl Arg {
    fn required(self) -> bool {
        match self {
            Self::Line => true,
            Self::Path { required } | Self::Choice { required, .. } => required,
            _ => false,
        }
    }
}
#[derive(Clone, Copy)]
struct Entry {
    id: Id,
    name: &'static str,
    syntax: &'static str,
    arg: Arg,
    description: &'static str,
    aliases: &'static [&'static str],
    argument_usage: Option<(&'static str, &'static str)>,
}
use Id::*;
const fn command(
    id: Id,
    name: &'static str,
    syntax: &'static str,
    arg: Arg,
    description: &'static str,
    aliases: &'static [&'static str],
) -> Entry {
    Entry {
        id,
        name,
        syntax,
        arg,
        description,
        aliases,
        argument_usage: None,
    }
}
impl Entry {
    const fn with_argument_usage(
        mut self,
        syntax: &'static str,
        description: &'static str,
    ) -> Self {
        self.argument_usage = Some((syntax, description));
        self
    }
}
#[rustfmt::skip]
const ENTRIES: &[Entry] = &[
    command(Save, "w", "w", Arg::Path { required: false }, "Save file", &[]).with_argument_usage("w <path>", "Save As (type new filename)"),
    command(SaveClose, "wq", "wq", Arg::None, "Save and close file", &[]),
    command(SaveQuit, "wqa", "wqa", Arg::None, "Save all files and quit editor", &[]),
    command(Goto, "goto", "goto <N>", Arg::Line, "Go to line number", &[]),
    command(FirstNonblank, "first-nonblank", "first-nonblank", Arg::None, "Go to first nonblank character", &[]),
    command(New, "new", "new", Arg::None, "Open new file", &["enew"]),
    command(Open, "o", "o <path>", Arg::Path { required: true }, "Open file", &["e"]),
    command(Close, "q", "q", Arg::None, "Close file", &["bd"]),
    command(ForceClose, "q!", "q!", Arg::None, "Close file (discard changes)", &[]),
    command(Quit, "qa", "qa", Arg::None, "Quit editor", &[]),
    command(ForceQuit, "qa!", "qa!", Arg::None, "Quit editor (discard all changes)", &[]),
    command(Next, "bn", "bn", Arg::None, "Switch to next buffer", &["bnext"]),
    command(Previous, "bp", "bp", Arg::None, "Switch to previous buffer", &["bprevious"]),
    command(Profile, "profile", "profile <name>", Arg::Choice { values: &["classic", "edusel", "vim"], required: true }, "Switch profile: Classic, EduSel, Vim", &[]),
    command(SelectLines, "select-lines", "select-lines [N]", Arg::Count, "Select N whole lines", &[]),
    command(DeleteLines, "delete-lines", "delete-lines [N]", Arg::Count, "Delete N whole lines", &[]),
    command(Up, "move-up", "move-up <N>", Arg::Count, "Move up by N lines to line start (e.g. 5)", &[]),
    command(Down, "move-down", "move-down <N>", Arg::Count, "Move down by N lines to line start (e.g. 5)", &[]),
    command(Keys, "keys", "keys", Arg::None, "Inspect terminal key events", &[]),
    command(Shortcuts, "shortcuts", "shortcuts", Arg::None, "Show all shortcuts", &[]),
    command(Hints, "hints", "hints [on/off]", Arg::Choice { values: &["on", "off"], required: false }, "Toggle prefix hints", &[]),
];
fn entry(id: Id) -> &'static Entry {
    ENTRIES.iter().find(|e| e.id == id).unwrap()
}
fn lookup(name: &str) -> Option<&'static Entry> {
    ENTRIES
        .iter()
        .find(|e| e.name == name || e.aliases.contains(&name))
}
/// A selected palette entry uses its same typed argument validation.
pub(super) fn invocation(id: Id) -> Option<Invocation> {
    parse(entry(id), "", false)
        .ok()
        .filter(|_| !entry(id).arg.required())
}
pub(super) fn description(id: Id, arguments: bool) -> &'static str {
    let e = entry(id);
    if arguments {
        e.argument_usage.map_or(e.description, |(_, desc)| desc)
    } else {
        e.description
    }
}
/// Shared semantic order for save invocations and their direct bindings.
pub(super) fn family(id: Id, arguments: bool) -> Family {
    match id {
        Save => Some(("Save", u8::from(arguments))),
        SaveClose => Some(("Save", 2)),
        SaveQuit => Some(("Save", 3)),
        _ => None,
    }
}
pub(super) fn name(id: Id) -> &'static str {
    entry(id).name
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
    let command_prefix = ENTRIES.iter().any(|e| e.name.eq_ignore_ascii_case(query));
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
        .filter_map(|s| {
            let name_rank = rank(s.syntax, query);
            let r = if command_prefix {
                name_rank.filter(|&r| r <= 1)
            } else {
                rank(s.description, query)
            }?;
            Some((r, s))
        })
        .collect();
    results.sort_by(|(ar, a), (br, b)| {
        ar.cmp(br).then_with(|| {
            if command_prefix {
                natural_cmp(a.syntax, b.syntax)
            } else {
                menu::description_cmp(
                    a.description,
                    family(a.entry.id, a.argument_variant),
                    b.description,
                    family(b.entry.id, b.argument_variant),
                )
            }
        })
    });
    results.into_iter().map(|(_, s)| s).collect()
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Value {
    None,
    Path(PathBuf),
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
}
impl Palette {
    pub fn arguments(id: Id) -> Self {
        let mut p = Self::default();
        p.begin_arguments(id);
        p.fixed_command = true;
        p
    }
    fn begin_arguments(&mut self, id: Id) {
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
            self.cycle = Some(Cycle { query, index });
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
            self.cycle = Some(Cycle { query, index });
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
    fn enter(&mut self) -> Outcome {
        if !self.pending_tabs.is_empty() {
            self.pending_enter = true;
            return Outcome::Stay;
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
            // Keep the search non-destructive; invalid input is never guessed.
            self.error = "Unknown or not yet implemented command".into();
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
                    if self.input.is_empty() && self.command.is_some() && !self.fixed_command {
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
                let len = value.len();
                rows.result(
                    value,
                    offset.min(len)..len,
                    if self.cycle.is_some() { "" } else { fragment },
                    self.cycle.is_some() && i == selected,
                );
            }
            if !notice.is_empty() {
                rows.push(notice.into());
            }
        } else {
            let entries = matches(query);
            let column = entries.iter().map(|s| s.syntax.len()).max().unwrap_or(1);
            let selected = if self.cycle.is_some() {
                entries
                    .iter()
                    .position(|s| s.entry.name == self.input)
                    .unwrap_or(0)
            } else {
                0
            };
            let start = selected
                .saturating_sub(capacity - 1)
                .min(entries.len().saturating_sub(capacity));
            let command_query = ENTRIES
                .iter()
                .any(|e| e.name.eq_ignore_ascii_case(query.trim()));
            for (i, s) in entries.into_iter().enumerate().skip(start).take(capacity) {
                let text = format!("{:<column$}  {}", s.syntax, s.description);
                let search = if command_query {
                    0..s.syntax.len()
                } else {
                    column + 2..text.len()
                };
                // Exact command-token search highlights syntax. Description
                // searches always highlight the matched description.
                rows.result(
                    text,
                    search,
                    if self.cycle.is_some() {
                        ""
                    } else {
                        query.trim()
                    },
                    self.cycle.is_some() && i == selected,
                );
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
        rows.push(format!("Tab: complete   Enter: {enter}   Esc: cancel"));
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
