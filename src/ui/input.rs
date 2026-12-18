//! Profile-specific key sequences resolve to shared commands. The same
//! catalog supplies the aligned, grouped help and prefix continuations.
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use edutor::commands::{Command, Direction, Motion, SelectionBehavior, WordKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Profile {
    #[default]
    Classic,
    Helix2,
    Vim,
}
impl Profile {
    pub fn name(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Helix2 => "Helix2",
            Self::Vim => "Vim",
        }
    }
    fn index(self) -> usize {
        self as usize
    }
    fn next(self) -> Self {
        match self {
            Self::Classic => Self::Helix2,
            Self::Helix2 => Self::Vim,
            Self::Vim => Self::Classic,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
    VisualLine,
}
impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Insert => "INSERT",
            Self::Visual => "VISUAL",
            Self::VisualLine => "VISUAL LINE",
        }
    }
}

#[derive(Debug)]
pub(super) enum Action {
    Commands(Vec<Command>),
    Quit,
    Close,
    Help,
    Save,
    SaveAs,
    New,
    Buffer(Direction),
    Palette,
    Notice(&'static str),
}
#[derive(Clone, Copy, Debug)]
enum Op {
    Move(Motion),
    Page(Direction),
    SelectLines(Direction),
    SelectChar,
    SelectAll,
    Cancel,
    InsertBefore,
    InsertAfter,
    InsertAt(Motion),
    Delete(Direction),
    DeleteEnd,
    DeleteLines,
    Change,
    ChangeEnd,
    Undo,
    Redo,
    Visual,
    VisualLine,
    Find(Direction, bool),
    Buffer(Direction),
    Save,
    SaveAs,
    Quit,
    Close,
    New,
    Palette,
}
struct Binding {
    group: &'static str,
    desc: &'static str,
    keys: [&'static str; 3],
    op: Op,
}
use Direction::{Backward as B, Forward as Fw};
use Motion::{
    Character, DocumentEnd, DocumentStart, FirstNonWhitespace, Line, LineEnd, LineStart, Word,
    WordEnd,
};
use WordKind::{Broad as WW, Word as W};
macro_rules! bind {
    ($g:literal,$d:literal,$c:literal,$h:literal,$v:literal,$op:expr) => {
        Binding {
            group: $g,
            desc: $d,
            keys: [$c, $h, $v],
            op: $op,
        }
    };
}
const BINDINGS: &[Binding] = &[
    bind!("File / Documents", "Save", "Ctrl+s", "", "", Op::Save),
    bind!(
        "File / Documents",
        "Save As",
        "Ctrl+Shift+s",
        "",
        "",
        Op::SaveAs
    ),
    bind!(
        "File / Documents",
        "New document",
        "Ctrl+n",
        "",
        "",
        Op::New
    ),
    bind!(
        "File / Documents",
        "Close document",
        "Ctrl+w",
        "",
        "",
        Op::Close
    ),
    bind!(
        "File / Documents",
        "Quit editor",
        "Ctrl+q",
        "",
        "",
        Op::Quit
    ),
    bind!(
        "File / Buffers",
        "Next buffer",
        "Ctrl+g n",
        "g n",
        "",
        Op::Buffer(Fw)
    ),
    bind!(
        "File / Buffers",
        "Previous buffer",
        "Ctrl+g p",
        "g p",
        "",
        Op::Buffer(B)
    ),
    bind!(
        "Navigate / Movement",
        "Left",
        "Left",
        "h",
        "h",
        Op::Move(Character(B))
    ),
    bind!(
        "Navigate / Movement",
        "Down",
        "Down",
        "j",
        "j",
        Op::Move(Line(Fw))
    ),
    bind!(
        "Navigate / Movement",
        "Up",
        "Up",
        "k",
        "k",
        Op::Move(Line(B))
    ),
    bind!(
        "Navigate / Movement",
        "Right",
        "Right",
        "l",
        "l",
        Op::Move(Character(Fw))
    ),
    bind!(
        "Navigate / Movement",
        "Line start",
        "Home",
        "g h",
        "0",
        Op::Move(LineStart)
    ),
    bind!(
        "Navigate / Movement",
        "Line end",
        "End",
        "g l",
        "$",
        Op::Move(LineEnd)
    ),
    bind!(
        "Navigate / Movement",
        "First non-whitespace",
        "Ctrl+g s",
        "g s",
        "^",
        Op::Move(FirstNonWhitespace)
    ),
    bind!(
        "Navigate / Movement",
        "Document start",
        "Ctrl+Home",
        "g g",
        "g g",
        Op::Move(DocumentStart)
    ),
    bind!(
        "Navigate / Movement",
        "Document end",
        "Ctrl+End",
        "g e",
        "G",
        Op::Move(DocumentEnd)
    ),
    bind!(
        "Navigate / Movement",
        "Page up",
        "PageUp",
        "PageUp",
        "Ctrl+b",
        Op::Page(B)
    ),
    bind!(
        "Navigate / Movement",
        "Page down",
        "PageDown",
        "PageDown",
        "Ctrl+f",
        Op::Page(Fw)
    ),
    bind!(
        "Navigate / Movement",
        "Next word",
        "Ctrl+Right",
        "w",
        "w",
        Op::Move(Word {
            kind: W,
            direction: Fw
        })
    ),
    bind!(
        "Navigate / Movement",
        "Previous word",
        "Ctrl+Left",
        "b",
        "b",
        Op::Move(Word {
            kind: W,
            direction: B
        })
    ),
    bind!(
        "Navigate / Movement",
        "Word end",
        "",
        "e",
        "e",
        Op::Move(WordEnd(W))
    ),
    bind!(
        "Navigate / Movement",
        "Next WORD",
        "",
        "W",
        "W",
        Op::Move(Word {
            kind: WW,
            direction: Fw
        })
    ),
    bind!(
        "Navigate / Movement",
        "Previous WORD",
        "",
        "B",
        "B",
        Op::Move(Word {
            kind: WW,
            direction: B
        })
    ),
    bind!(
        "Navigate / Movement",
        "WORD end",
        "",
        "E",
        "E",
        Op::Move(WordEnd(WW))
    ),
    bind!(
        "Navigate / Movement",
        "Find forward",
        "",
        "f",
        "f",
        Op::Find(Fw, true)
    ),
    bind!(
        "Navigate / Movement",
        "Find backward",
        "",
        "F",
        "F",
        Op::Find(B, true)
    ),
    bind!(
        "Navigate / Movement",
        "Until forward",
        "",
        "t",
        "t",
        Op::Find(Fw, false)
    ),
    bind!(
        "Navigate / Movement",
        "Until backward",
        "",
        "T",
        "T",
        Op::Find(B, false)
    ),
    bind!(
        "Navigate / Selection",
        "Select line(s)",
        "Ctrl+k x",
        "x",
        "",
        Op::SelectLines(Fw)
    ),
    bind!(
        "Navigate / Selection",
        "Select line(s) backward",
        "",
        "X",
        "",
        Op::SelectLines(B)
    ),
    bind!(
        "Navigate / Selection",
        "Select character(s)",
        "",
        "v",
        "",
        Op::SelectChar
    ),
    bind!(
        "Navigate / Selection",
        "Select all",
        "Ctrl+a",
        "%",
        "",
        Op::SelectAll
    ),
    bind!(
        "Navigate / Selection",
        "Cancel selection",
        "Esc",
        "Esc",
        "Esc",
        Op::Cancel
    ),
    bind!(
        "Navigate / Selection",
        "Visual character selection",
        "",
        "",
        "v",
        Op::Visual
    ),
    bind!(
        "Navigate / Selection",
        "Visual line selection",
        "",
        "",
        "V",
        Op::VisualLine
    ),
    bind!(
        "Edit / Text",
        "Insert before",
        "",
        "i",
        "i",
        Op::InsertBefore
    ),
    bind!("Edit / Text", "Insert after", "", "a", "a", Op::InsertAfter),
    bind!(
        "Edit / Text",
        "Insert at line start",
        "",
        "I",
        "I",
        Op::InsertAt(FirstNonWhitespace)
    ),
    bind!(
        "Edit / Text",
        "Insert at line end",
        "",
        "A",
        "A",
        Op::InsertAt(LineEnd)
    ),
    bind!(
        "Edit / Text",
        "Delete character / selection",
        "Delete",
        "d",
        "x",
        Op::Delete(Fw)
    ),
    bind!(
        "Edit / Text",
        "Delete preceding character",
        "Backspace",
        "Backspace",
        "X",
        Op::Delete(B)
    ),
    bind!(
        "Edit / Text",
        "Delete to line end",
        "",
        "D",
        "D",
        Op::DeleteEnd
    ),
    bind!(
        "Edit / Text",
        "Change selection / character",
        "",
        "c",
        "s",
        Op::Change
    ),
    bind!(
        "Edit / Text",
        "Change to line end",
        "",
        "",
        "C",
        Op::ChangeEnd
    ),
    bind!(
        "Edit / Lines",
        "Delete line(s)",
        "Ctrl+k k",
        "",
        "d d",
        Op::DeleteLines
    ),
    bind!("Edit / History", "Undo", "Ctrl+z", "u", "u", Op::Undo),
    bind!("Edit / History", "Redo", "Ctrl+y", "U", "Ctrl+r", Op::Redo),
    bind!(
        "Config / Editor",
        "Command palette",
        "Ctrl+:",
        ":",
        ":",
        Op::Palette
    ),
];

#[derive(Default)]
pub(super) struct Input {
    pub profile: Profile,
    pub mode: Mode,
    prefix: String,
    count: u32,
    operator: Option<(bool, u32)>, // true = change
    find: Option<(Direction, bool, u32)>,
}
impl Input {
    pub fn status(&self) -> String {
        if self.profile == Profile::Classic {
            "Classic".into()
        } else {
            format!("{} {}", self.profile.name(), self.mode.name())
        }
    }
    pub fn reset_sequence(&mut self) {
        self.prefix.clear();
        self.count = 0;
        self.operator = None;
        self.find = None;
    }
    pub fn cycle(&mut self) {
        self.profile = self.profile.next();
        self.mode = Mode::Normal;
        self.reset_sequence();
    }
    pub fn set_profile(&mut self, p: Profile) {
        self.profile = p;
        self.mode = Mode::Normal;
        self.reset_sequence();
    }
    fn take_count(&mut self) -> u32 {
        std::mem::take(&mut self.count).max(1)
    }
    pub fn pending(&self) -> String {
        let count = if self.count > 0 {
            self.count.to_string()
        } else {
            String::new()
        };
        let op = self
            .operator
            .map_or("", |(change, _)| if change { "c " } else { "d " });
        let find = if self.find.is_some() {
            "character…"
        } else {
            ""
        };
        format!("{op}{count}{} {find}", self.prefix)
            .trim()
            .to_owned()
    }
    pub fn continuations(&self) -> Vec<(String, &'static str)> {
        if self.prefix.is_empty() {
            return Vec::new();
        }
        let prefix = format!("{} ", self.prefix);
        BINDINGS
            .iter()
            .filter_map(|b| {
                b.keys[self.profile.index()]
                    .trim()
                    .strip_prefix(&prefix)
                    .map(|key| (key.into(), b.desc))
            })
            .collect()
    }
    fn motion(&mut self, motion: Motion, count: u32, shifted: bool) -> Action {
        if let Some((change, n)) = self.operator.take() {
            if matches!(
                motion,
                Line(_) | DocumentStart | DocumentEnd | Motion::GoToLine(_)
            ) {
                return Action::Notice("This Vim operator motion is not implemented yet");
            }
            if change {
                self.mode = Mode::Insert;
            }
            return cmds(Command::DeleteMotion {
                motion,
                count: n.saturating_mul(count).min(100_000),
            });
        }
        let behavior = if shifted {
            SelectionBehavior::Extend
        } else if self.profile == Profile::Vim && self.mode == Mode::Visual {
            SelectionBehavior::Inclusive
        } else if self.profile == Profile::Vim && self.mode == Mode::VisualLine {
            if let Line(direction) = motion {
                return cmds(Command::SelectLines { direction, count });
            }
            SelectionBehavior::Extend
        } else if self.profile == Profile::Helix2
            && self.mode == Mode::Normal
            && matches!(
                motion,
                LineStart
                    | LineEnd
                    | FirstNonWhitespace
                    | Word { .. }
                    | WordEnd(_)
                    | Motion::Find { .. }
            )
        {
            SelectionBehavior::FromHead
        } else {
            SelectionBehavior::Move
        };
        cmds(Command::Move {
            motion,
            behavior,
            count,
        })
    }
    fn perform(&mut self, op: Op, count: u32, page: usize, shifted: bool) -> Option<Action> {
        if self.operator.is_some() && !matches!(op, Op::Move(_) | Op::Find(..) | Op::DeleteLines) {
            self.operator = None;
            return Some(Action::Notice("Unsupported Vim operator"));
        }
        let delete = |direction| Command::Delete {
            direction,
            count,
            group: None,
        };
        Some(match op {
            Op::Move(m) => self.motion(m, count, shifted),
            Op::Page(d) => self.motion(Line(d), count.saturating_mul(page.max(1) as u32), shifted),
            Op::SelectLines(direction) => cmds(Command::SelectLines { direction, count }),
            Op::SelectChar => cmds(Command::Move {
                motion: Character(Fw),
                behavior: SelectionBehavior::FromHead,
                count,
            }),
            Op::SelectAll => cmds(Command::SelectAll),
            Op::Cancel => {
                self.mode = Mode::Normal;
                self.reset_sequence();
                cmds(Command::CancelSelection)
            }
            Op::InsertBefore => {
                self.mode = Mode::Insert;
                cmds(Command::BeforeSelection)
            }
            Op::InsertAfter => {
                self.mode = Mode::Insert;
                if self.profile == Profile::Vim {
                    cmds(Command::Move {
                        motion: Character(Fw),
                        behavior: SelectionBehavior::Move,
                        count: 1,
                    })
                } else {
                    cmds(Command::AfterSelection)
                }
            }
            Op::InsertAt(m) => {
                self.mode = Mode::Insert;
                cmds(Command::Move {
                    motion: m,
                    behavior: SelectionBehavior::Move,
                    count: 1,
                })
            }
            Op::Delete(d) => {
                if matches!(self.mode, Mode::Visual | Mode::VisualLine) {
                    self.mode = Mode::Normal;
                }
                cmds(delete(d))
            }
            Op::DeleteEnd => {
                self.mode = Mode::Normal;
                cmds(Command::DeleteToLineEnd)
            }
            Op::DeleteLines => {
                let (change, n) = self.operator.take().unwrap_or((false, 1));
                if change {
                    self.mode = Mode::Insert;
                    cmds(Command::ChangeLines {
                        count: n.saturating_mul(count).min(100_000),
                    })
                } else {
                    cmds(Command::DeleteLines {
                        count: n.saturating_mul(count).min(100_000),
                    })
                }
            }
            Op::Change => {
                self.mode = Mode::Insert;
                cmds(delete(Fw))
            }
            Op::ChangeEnd => {
                self.mode = Mode::Insert;
                cmds(Command::DeleteToLineEnd)
            }
            Op::Undo => cmds(Command::Undo { count }),
            Op::Redo => cmds(Command::Redo { count }),
            Op::Visual => {
                if self.mode == Mode::Visual {
                    self.mode = Mode::Normal;
                    cmds(Command::CancelSelection)
                } else {
                    self.mode = Mode::Visual;
                    cmds(Command::Move {
                        motion: Character(Fw),
                        behavior: SelectionBehavior::FromHead,
                        count,
                    })
                }
            }
            Op::VisualLine => {
                self.mode = Mode::VisualLine;
                cmds(Command::SelectLines {
                    direction: Fw,
                    count,
                })
            }
            Op::Find(d, t) => {
                self.find = Some((d, t, count));
                return None;
            }
            Op::Buffer(d) => Action::Buffer(d),
            Op::Save => Action::Save,
            Op::SaveAs => Action::SaveAs,
            Op::Quit => Action::Quit,
            Op::Close => Action::Close,
            Op::New => Action::New,
            Op::Palette => Action::Palette,
        })
    }

    pub fn key(&mut self, event: KeyEvent, page: usize, newline: &str) -> Option<Action> {
        if !matches!(event.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            return None;
        }
        use KeyCode::*;
        let ctrl = event.modifiers.contains(KeyModifiers::CONTROL)
            && !event.modifiers.contains(KeyModifiers::ALT);
        let shift = event.modifiers.contains(KeyModifiers::SHIFT);
        if event.kind == KeyEventKind::Press {
            match event.code {
                F(1) => {
                    self.reset_sequence();
                    return Some(Action::Help);
                }
                F(2) => {
                    self.reset_sequence();
                    return Some(Action::SaveAs);
                } // legacy fallback
                F(3) => {
                    self.reset_sequence();
                    return Some(Action::Palette);
                } // temporary portable palette
                _ => {}
            }
        }
        // Escape cancels a prefix before changing mode or selection.
        if event.code == Esc
            && (!self.prefix.is_empty()
                || self.operator.is_some()
                || self.find.is_some()
                || self.count != 0)
        {
            self.reset_sequence();
            return None;
        }
        if let Some((d, t, count)) = self.find.take() {
            return match event.code {
                Char(c) if !ctrl && !c.is_control() => Some(self.motion(
                    Motion::Find {
                        target: c,
                        direction: d,
                        through: t,
                    },
                    count,
                    false,
                )),
                _ => {
                    self.reset_sequence();
                    None
                }
            };
        }
        let typing = self.profile == Profile::Classic || self.mode == Mode::Insert;
        if self.mode == Mode::Insert && event.code == Esc && self.profile != Profile::Classic {
            self.mode = Mode::Normal;
            return Some(cmds(Command::CancelSelection));
        }
        // Ordinary arrows and the main editing keys are usable in all profiles.
        if self.prefix.is_empty() && self.operator.is_none() {
            let navigation = match event.code {
                Left => Some(if ctrl {
                    Word {
                        kind: W,
                        direction: B,
                    }
                } else {
                    Character(B)
                }),
                Right => Some(if ctrl {
                    Word {
                        kind: W,
                        direction: Fw,
                    }
                } else {
                    Character(Fw)
                }),
                Up => Some(Line(B)),
                Down => Some(Line(Fw)),
                Home => Some(if ctrl { DocumentStart } else { LineStart }),
                End => Some(if ctrl { DocumentEnd } else { LineEnd }),
                _ => None,
            };
            if let Some(m) = navigation {
                let n = self.take_count();
                return Some(self.motion(m, n, shift));
            }
            if matches!(event.code, PageUp | PageDown) {
                let n = self.take_count();
                return Some(self.motion(
                    Line(if event.code == PageUp { B } else { Fw }),
                    n.saturating_mul(page.max(1) as u32),
                    shift,
                ));
            }
            let insert = |text| cmds(Command::InsertText { text, group: None });
            if !ctrl && (typing || event.code == Backspace || event.code == Delete) {
                match event.code {
                    Backspace => {
                        return Some(cmds(Command::Delete {
                            direction: B,
                            count: 1,
                            group: None,
                        }));
                    }
                    Delete => {
                        return Some(cmds(Command::Delete {
                            direction: Fw,
                            count: 1,
                            group: None,
                        }));
                    }
                    Enter if typing => return Some(insert(newline.into())),
                    Tab if typing && !shift => return Some(insert("\t".into())),
                    Char(c) if typing && !c.is_control() => return Some(insert(c.to_string())),
                    _ => {}
                }
            }
        }
        if self.profile != Profile::Classic && self.mode == Mode::Insert {
            return None;
        }
        let token = key_name(event)?;
        if self.profile != Profile::Classic
            && self.prefix.is_empty()
            && !ctrl
            && let Char(c) = event.code
        {
            if c.is_ascii_digit() && (c != '0' || self.count > 0) {
                self.count = self
                    .count
                    .saturating_mul(10)
                    .saturating_add(c.to_digit(10).unwrap())
                    .min(100_000);
                return None;
            }
            if self.profile == Profile::Vim && matches!(c, 'd' | 'c') {
                if matches!(self.mode, Mode::Visual | Mode::VisualLine) {
                    self.mode = if c == 'c' { Mode::Insert } else { Mode::Normal };
                    return Some(cmds(Command::Delete {
                        direction: Fw,
                        count: 1,
                        group: None,
                    }));
                }
                if let Some((change, _)) = self.operator {
                    if change == (c == 'c') {
                        let n = self.take_count();
                        return self.perform(Op::DeleteLines, n, page, false);
                    }
                    self.reset_sequence();
                    return None;
                }
                let n = self.take_count();
                self.operator = Some((c == 'c', n));
                return None;
            }
        }
        // Ctrl held through the second key of a Classic chord is equivalent.
        let token = if !self.prefix.is_empty() && self.profile == Profile::Classic && ctrl {
            token.strip_prefix("Ctrl+").unwrap_or(&token).to_owned()
        } else {
            token
        };
        let sequence = if self.prefix.is_empty() {
            token
        } else {
            format!("{} {}", self.prefix, token)
        };
        let exact = BINDINGS
            .iter()
            .find(|b| b.keys[self.profile.index()].trim() == sequence);
        if let Some(binding) = exact {
            self.prefix.clear();
            let counted = self.count > 0;
            let count = self.take_count();
            if self.profile == Profile::Vim && sequence == "G" && counted {
                return Some(self.motion(Motion::GoToLine(u64::from(count - 1)), 1, false));
            }
            return self.perform(binding.op, count, page, false);
        }
        if BINDINGS.iter().any(|b| {
            b.keys[self.profile.index()]
                .trim()
                .strip_prefix(&sequence)
                .is_some_and(|s| s.starts_with(' '))
        }) {
            self.prefix = sequence;
            return None;
        }
        self.reset_sequence();
        None
    }
}
fn cmds(command: Command) -> Action {
    Action::Commands(vec![command])
}
fn key_name(event: KeyEvent) -> Option<String> {
    use KeyCode::*;
    let ctrl = event.modifiers.contains(KeyModifiers::CONTROL)
        && !event.modifiers.contains(KeyModifiers::ALT);
    let shift = event.modifiers.contains(KeyModifiers::SHIFT);
    let name = match event.code {
        Char(c) => {
            if ctrl {
                c.to_lowercase().to_string()
            } else {
                c.to_string()
            }
        }
        Left => "Left".into(),
        Right => "Right".into(),
        Up => "Up".into(),
        Down => "Down".into(),
        Home => "Home".into(),
        End => "End".into(),
        PageUp => "PageUp".into(),
        PageDown => "PageDown".into(),
        Esc => "Esc".into(),
        Backspace => "Backspace".into(),
        Delete => "Delete".into(),
        _ => return None,
    };
    Some(if ctrl {
        format!(
            "Ctrl+{}{name}",
            if shift && name != ":" { "Shift+" } else { "" }
        )
    } else {
        name
    })
}
pub(super) fn help(profile: Profile) -> Vec<(&'static str, String, &'static str)> {
    let mut rows = Vec::new();
    for b in BINDINGS {
        let k = b.keys[profile.index()].trim();
        if !k.is_empty() {
            rows.push((b.group, k.into(), b.desc));
        }
    }
    if profile != Profile::Classic {
        let colon = if profile == Profile::Helix2 {
            ":w / :w Tab"
        } else {
            ":w / :saveas"
        };
        rows.extend([
            ("File / Documents", colon.into(), "Save / Save As"),
            (
                "File / Documents",
                ":new / :q / :qa".into(),
                "New / Close / Quit",
            ),
            ("File / Documents", ":wq".into(), "Save and close"),
        ]);
        if profile == Profile::Vim {
            rows.extend([
                (
                    "File / Buffers",
                    ":bn / :bp".into(),
                    "Next / Previous buffer",
                ),
                (
                    "Edit / Text",
                    "d motion / c motion".into(),
                    "Delete / Change by motion",
                ),
                ("Edit / Lines", "cc".into(), "Change line(s)"),
                (
                    "Edit / Text",
                    "visual d / c".into(),
                    "Delete / Change selection",
                ),
            ]);
        }
        rows.push(("Edit / Text", "INSERT: Esc".into(), "Return to Normal"));
    }
    rows.extend([
        ("Config / Profiles", "F4".into(), "Cycle profile"),
        ("Config / Editor", "F1".into(), "Help"),
        (
            "Config / Editor",
            "F3 (temporary)".into(),
            "Command palette",
        ),
        ("File / Documents", "F2 (temporary)".into(), "Save As"),
    ]);
    if profile == Profile::Classic {
        rows.push((
            "Navigate / Selection",
            "Shift+movement".into(),
            "Extend selection",
        ));
    }
    // Preserve subgroup order even when extra rows were appended.
    rows.sort_by_key(|r| {
        let group = match r.0.split('/').next().unwrap().trim() {
            "File" => 0,
            "Navigate" => 1,
            "Edit" => 2,
            "Tools" => 3,
            _ => 4,
        };
        (group, r.0)
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
    }
    #[test]
    fn profile_and_counts() {
        let mut i = Input::default();
        assert!(
            matches!(i.key(key('x'),20,"\n"),Some(Action::Commands(c)) if matches!(&c[0],Command::InsertText{text,..} if text=="x"))
        );
        i.cycle();
        assert_eq!(i.profile, Profile::Helix2);
        i.key(key('3'), 20, "\n");
        assert!(
            matches!(i.key(key('x'),20,"\n"),Some(Action::Commands(c)) if matches!(c[0],Command::SelectLines{count:3,..}))
        );
        assert!(i.key(key('g'), 20, "\n").is_none());
        assert!(
            matches!(i.key(key('h'),20,"\n"),Some(Action::Commands(c)) if matches!(c[0],Command::Move{behavior:SelectionBehavior::FromHead,motion:LineStart,..}))
        );
        i.cycle();
        assert_eq!(i.profile, Profile::Vim);
        i.key(key('2'), 20, "\n");
        i.key(key('d'), 20, "\n");
        i.key(key('3'), 20, "\n");
        assert!(
            matches!(i.key(key('w'),20,"\n"),Some(Action::Commands(c)) if matches!(c[0],Command::DeleteMotion{count:6,..}))
        );
        i.cycle();
        assert_eq!(i.profile, Profile::Classic);
    }
}
