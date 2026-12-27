//! Typed command names, arguments, descriptions and aliases. No UI or file access.
use super::{Family, clipboard::ClipboardOp};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id {
    Save,
    SaveClose,
    SaveQuit,
    Goto,
    New,
    Open,
    Close,
    ForceClose,
    Quit,
    ForceQuit,
    Next,
    Previous,
    Set,
    Keys,
    History,
    Tutorial,
}
impl Id {
    /// Stable operation ID shared with the binding catalog where applicable.
    /// Save As is a distinct invocation of Save with a path argument.
    pub fn operation_id(self, arguments: bool) -> &'static str {
        match self {
            Self::Save if arguments => "file.save_as",
            Self::Save => "file.save",
            Self::SaveClose => "file.save_close",
            Self::SaveQuit => "file.save_quit",
            Self::Goto => "navigate.line.goto",
            Self::New => "file.new",
            Self::Open => "file.open",
            Self::Close => "file.close",
            Self::ForceClose => "file.force_close",
            Self::Quit => "file.quit",
            Self::ForceQuit => "file.force_quit",
            Self::Next => "file.buffer.next",
            Self::Previous => "file.buffer.previous",
            Self::Keys => "ui.key_events",
            Self::Set => "config.set",
            Self::History => ClipboardOp::History.id(),
            Self::Tutorial => "ui.tutorial",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Arg {
    None,
    Path {
        required: bool,
    },
    Line,
    Settings,
}
impl Arg {
    pub fn required(self) -> bool {
        match self {
            Self::Line | Self::Settings => true,
            Self::Path { required } => required,
            _ => false,
        }
    }
}
#[derive(Clone, Copy)]
pub struct Entry {
    pub id: Id,
    pub name: &'static str,
    pub syntax: &'static str,
    pub arg: Arg,
    pub description: &'static str,
    pub aliases: &'static [&'static str],
    pub argument_usage: Option<(&'static str, &'static str)>,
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
// The named command projection is intentionally independent of the
// physical bindings. EduSel is the current reference scope for all profiles.
#[rustfmt::skip]
pub const ENTRIES: &[Entry] = &[
    command(History, "history", "history", Arg::None, ClipboardOp::History.description(), &["clipboard-history"]),

    command(Save, "w", "w", Arg::Path { required: false }, "Save file", &[]).with_argument_usage("w <path>", "Save As (type new filename)"),
    command(SaveClose, "wq", "wq", Arg::None, "Save and close file", &[]),
    command(SaveQuit, "wqa", "wqa", Arg::None, "Save all files and quit editor", &[]),
    command(New, "new", "new", Arg::None, "Open new file", &["enew"]),
    command(Open, "o", "o <path>", Arg::Path { required: true }, "Open file", &["e"]),
    command(Close, "q", "q", Arg::None, "Close file", &["bd"]),
    command(ForceClose, "q!", "q!", Arg::None, "Close file (discard changes)", &[]),
    command(Quit, "qa", "qa", Arg::None, "Quit editor", &[]),
    command(ForceQuit, "qa!", "qa!", Arg::None, "Quit editor (discard all changes)", &[]),
    command(Next, "bn", "bn", Arg::None, "Switch to next buffer", &["bnext"]),
    command(Previous, "bp", "bp", Arg::None, "Switch to previous buffer", &["bprevious"]),
    command(Keys, "keys", "keys", Arg::None, "Inspect terminal key events", &[]),
    command(Tutorial, "tutorial", "tutorial", Arg::None, "Practice editing (tutorial)", &[]),
    command(Set, "set", "set", Arg::Settings, "Set configuration: hints, numbers, profile, wrap, wrap-width, scrolloff, ruler, theme", &[]),
];

// The Classic Ctrl+g shortcut uses the same argument-field controller.
// This is a private-to-the-command-list argument invocation, not a named
// palette command: lookup and presentation intentionally exclude it.
const GOTO_ARGUMENT: Entry = command(Goto, "goto", "goto <N>", Arg::Line, "Go to line number", &[]);

pub fn entry(id: Id) -> &'static Entry {
    if id == Goto { &GOTO_ARGUMENT }
    else { ENTRIES.iter().find(|e| e.id == id).unwrap() }
}
pub fn lookup(name: &str) -> Option<&'static Entry> {
    ENTRIES
        .iter()
        .find(|e| e.name == name || e.aliases.contains(&name))
}
pub fn description(id: Id, arguments: bool) -> &'static str {
    let e = entry(id);
    if arguments {
        e.argument_usage.map_or(e.description, |(_, desc)| desc)
    } else {
        e.description
    }
}
/// Secondary search groups for multi-purpose operations; no extra command
/// names or key bindings.
pub fn description_aliases(id: Id) -> &'static [&'static str] {
    match id {
        SaveClose => &["Close file after saving"],
        SaveQuit => &["Close editor after saving all files"],
        _ => &[],
    }
}
/// Shared semantic order for save invocations and their direct bindings.
pub fn family(id: Id, arguments: bool) -> Family {
    match id {
        Save => Some(("Save", u8::from(arguments))),
        SaveClose => Some(("Save", 2)),
        SaveQuit => Some(("Save", 3)),
        _ => None,
    }
}
pub fn name(id: Id) -> &'static str {
    entry(id).name
}
