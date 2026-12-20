//! Profile-specific key sequences resolve to shared commands. The same
//! catalog supplies the aligned, grouped help and prefix continuations.
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, ModifierKeyCode};
use edutor::commands::{Command, Direction, Motion, SelectionBehavior, WordKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Profile {
    #[default]
    Classic,
    EduSel,
    Vim,
}
impl Profile {
    pub fn name(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::EduSel => "EduSel",
            Self::Vim => "Vim",
        }
    }
    fn index(self) -> usize {
        self as usize
    }
    fn next(self) -> Self {
        match self {
            Self::Classic => Self::EduSel,
            Self::EduSel => Self::Vim,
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
}
impl Mode {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Insert => "INSERT",
            Self::Visual => "VISUAL",
        }
    }
}

#[derive(Debug)]
pub(super) enum Action {
    Command(Command),
    Quit,
    Close,
    Help,
    Save,
    SaveAs,
    New,
    Buffer(Direction),
    Palette,
    GoToLine,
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
    Find(Direction, bool),
    Buffer(Direction),
    Save,
    SaveAs,
    Close,
    New,
    Palette,
    GoToLine,
    Count,
}
struct Binding {
    group: &'static str,
    desc: &'static str,
    keys: [&'static str; 3],
    op: Op,
}
use Direction::{Backward as B, Forward as Fw};
impl Binding {
    fn description(&self, profile: Profile) -> &'static str {
        if matches!(profile, Profile::Classic | Profile::EduSel) {
            match self.op {
                Op::Move(LineStart) => "Select to line start",
                Op::Move(LineEnd) => "Select to line end",
                Op::Move(FirstNonWhitespace) => "Select to first nonblank character",
                Op::Move(Word {
                    kind: W,
                    direction: Fw,
                }) => "Select word and following spaces",
                Op::Move(Word {
                    kind: W,
                    direction: B,
                }) => "Select backward to word start",
                Op::Move(Word {
                    kind: WW,
                    direction: Fw,
                }) => "Select WORD and following spaces",
                Op::Move(Word {
                    kind: WW,
                    direction: B,
                }) => "Select backward to WORD start",
                Op::Move(WordEnd(W)) => "Select to word end (no following spaces)",
                Op::Move(WordEnd(WW)) => "Select to WORD end (no following spaces)",
                _ => self.desc,
            }
        } else {
            self.desc
        }
    }
}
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
    bind!(
        "Navigate / Movement",
        "Enter count, then command (fallback)",
        "Ctrl+u",
        "",
        "",
        Op::Count
    ),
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
        "Ctrl+Shift+n",
        "",
        "",
        Op::New
    ),
    bind!(
        "File / Documents",
        "Close document",
        "Ctrl+q",
        "",
        "",
        Op::Close
    ),
    bind!(
        "File / Buffers",
        "Next buffer",
        "Ctrl+n",
        "g n",
        "",
        Op::Buffer(Fw)
    ),
    bind!(
        "File / Buffers",
        "Previous buffer",
        "Ctrl+p",
        "g p",
        "",
        Op::Buffer(B)
    ),
    bind!(
        "Navigate / Movement",
        "Move left",
        "Left",
        "h",
        "h",
        Op::Move(Character(B))
    ),
    bind!(
        "Navigate / Movement",
        "Move down a line",
        "Down",
        "j",
        "j",
        Op::Move(Line(Fw))
    ),
    bind!(
        "Navigate / Movement",
        "Move up a line",
        "Up",
        "k",
        "k",
        Op::Move(Line(B))
    ),
    bind!(
        "Navigate / Movement",
        "Move right",
        "Right",
        "l",
        "l",
        Op::Move(Character(Fw))
    ),
    bind!(
        "Navigate / Movement",
        "Go to line N: type N then Enter",
        "Ctrl+g",
        "",
        "",
        Op::GoToLine
    ),
    bind!(
        "Navigate / Movement",
        "Go to line start",
        "Ctrl+e h",
        "g h",
        "0",
        Op::Move(LineStart)
    ),
    bind!(
        "Navigate / Movement",
        "Go to line end",
        "Ctrl+e l",
        "g l",
        "$",
        Op::Move(LineEnd)
    ),
    bind!(
        "Navigate / Movement",
        "Go to first nonblank character",
        "Ctrl+e s",
        "g s",
        "^",
        Op::Move(FirstNonWhitespace)
    ),
    bind!(
        "Navigate / Movement",
        "Go to first line",
        "Ctrl+Up",
        "g g",
        "g g",
        Op::Move(DocumentStart)
    ),
    bind!(
        "Navigate / Movement",
        "Go to last line",
        "Ctrl+Down",
        "g e",
        "G",
        Op::Move(DocumentEnd)
    ),
    bind!(
        "Navigate / Movement",
        "Scroll one page up",
        "PageUp",
        "PageUp",
        "Ctrl+b",
        Op::Page(B)
    ),
    bind!(
        "Navigate / Movement",
        "Scroll one page down",
        "PageDown",
        "PageDown",
        "Ctrl+f",
        Op::Page(Fw)
    ),
    bind!(
        "Navigate / Movement",
        "Go to next word",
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
        "Go to previous word",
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
        "Go to word end",
        "",
        "e",
        "",
        Op::Move(WordEnd(W))
    ),
    bind!(
        "Navigate / Movement",
        "Go to WORD end",
        "",
        "E",
        "",
        Op::Move(WordEnd(WW))
    ),
    bind!(
        "Navigate / Movement",
        "Go to next WORD (nonblank run)",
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
        "Go to previous WORD (nonblank run)",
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
        "Select through character forward",
        "",
        "f",
        "",
        Op::Find(Fw, true)
    ),
    bind!(
        "Navigate / Movement",
        "Select through character backward",
        "",
        "F",
        "",
        Op::Find(B, true)
    ),
    bind!(
        "Navigate / Movement",
        "Select before character forward",
        "",
        "t",
        "",
        Op::Find(Fw, false)
    ),
    bind!(
        "Navigate / Movement",
        "Select before character backward",
        "",
        "T",
        "",
        Op::Find(B, false)
    ),
    bind!(
        "Navigate / Selection",
        "Select line(s) forward; repeat to extend",
        "Shift+Down",
        "x",
        "",
        Op::SelectLines(Fw)
    ),
    bind!(
        "Navigate / Selection",
        "Select line(s) backward; repeat to extend",
        "Shift+Up",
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
        "Edit / Text",
        "Insert before cursor/selection (type text)",
        "",
        "i",
        "i",
        Op::InsertBefore
    ),
    bind!(
        "Edit / Text",
        "Insert after cursor/selection (type text)",
        "",
        "a",
        "a",
        Op::InsertAfter
    ),
    bind!(
        "Edit / Text",
        "Insert at first nonblank character",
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
        "Delete current or selected line(s)",
        "Ctrl+k",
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
    count_entry: bool,
    operator: Option<(bool, u32)>, // true = change
    find: Option<(Direction, bool, u32)>,
    ctrl_hint: bool,
}
impl Input {
    pub fn status(&self) -> String {
        if self.profile == Profile::Classic {
            "Classic".into()
        } else {
            format!("{}    {}", self.profile.name(), self.mode.name())
        }
    }
    pub fn reset_sequence(&mut self) {
        self.prefix.clear();
        self.count = 0;
        self.count_entry = false;
        self.operator = None;
        self.find = None;
        self.ctrl_hint = false;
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
        self.count_entry = false;
        std::mem::take(&mut self.count).max(1)
    }
    /// Standalone modifiers are not text or commands. Only an unconsumed Ctrl
    /// press arms its hint; releasing it or using a shortcut dismisses it.
    pub fn observe_key(&mut self, event: KeyEvent, allow_hint: bool) -> bool {
        if let KeyCode::Modifier(modifier) = event.code {
            if matches!(
                modifier,
                ModifierKeyCode::LeftControl | ModifierKeyCode::RightControl
            ) {
                if event.kind == KeyEventKind::Release {
                    self.ctrl_hint = false;
                } else if event.kind == KeyEventKind::Press {
                    self.ctrl_hint =
                        allow_hint && self.profile == Profile::Classic && self.prefix.is_empty();
                }
            }
            return true;
        }
        if event.kind != KeyEventKind::Release {
            self.ctrl_hint = false;
        }
        false
    }
    pub fn recognizes_control(&self, event: KeyEvent) -> bool {
        self.profile == Profile::Classic
            && event.kind != KeyEventKind::Release
            && key_name(event).is_some_and(|token| {
                token.starts_with("Ctrl+")
                    && BINDINGS.iter().any(|b| {
                        let k = b.keys[0];
                        k == token
                            || k.strip_prefix(&token)
                                .is_some_and(|rest| rest.starts_with(' '))
                    })
            })
    }
    pub fn pending(&self) -> String {
        if self.ctrl_hint && self.prefix.is_empty() {
            return "Ctrl".to_owned();
        }
        let count = if self.profile == Profile::Classic && self.count_entry {
            if self.count == 0 {
                "Count: enter digits".into()
            } else {
                format!("Count: {}", self.count)
            }
        } else if self.count > 0 {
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
        format!("{op}{count} {} {find}", self.prefix)
            .trim()
            .to_owned()
    }
    pub fn continuations(&self) -> Vec<(String, &'static str)> {
        let prefix = format!("{} ", self.prefix);
        let mut items: Vec<_> = BINDINGS
            .iter()
            .filter_map(|b| {
                let key = b.keys[self.profile.index()];
                if self.ctrl_hint && self.prefix.is_empty() {
                    if !key.starts_with("Ctrl+") {
                        return None;
                    }
                    let (first, group) = key
                        .split_once(' ')
                        .map_or((key, b.description(self.profile)), |(first, _)| {
                            (first, "Line navigation / selection")
                        });
                    Some((first.to_owned(), group))
                } else if !self.prefix.is_empty() {
                    key.strip_prefix(&prefix)
                        .map(|key| (key.to_owned(), b.description(self.profile)))
                } else {
                    None
                }
            })
            .collect();
        items.sort_by(|a, b| {
            a.0.to_ascii_lowercase()
                .cmp(&b.0.to_ascii_lowercase())
                .then(a.0.cmp(&b.0))
        });
        items.dedup_by(|a, b| a.0 == b.0);
        items
    }
    fn motion(&mut self, motion: Motion, count: u32, shifted: bool) -> Action {
        if let Some((change, n)) = self.operator.take() {
            if change
                || !matches!(
                    motion,
                    Word {
                        kind: W,
                        direction: Fw
                    }
                )
            {
                return Action::Notice("This Vim operator sequence is not available yet");
            }
            return cmds(Command::DeleteMotion {
                motion: Motion::WordOnLine,
                count: n.saturating_mul(count).min(100_000),
            });
        }
        // Vim normal/visual character navigation uses actual character
        // positions, rather than crossing physical line separators.
        let motion = if self.profile == Profile::Vim && self.mode != Mode::Insert {
            match motion {
                Character(direction) => Motion::LineCharacter {
                    direction,
                    allow_end: false,
                },
                LineEnd => Motion::LineLast,
                Line(direction) => Motion::LineCaret(direction),
                DocumentEnd => Motion::LastLineStart,
                other => other,
            }
        } else {
            motion
        };
        let edusel = self.profile == Profile::EduSel && self.mode == Mode::Normal;
        let behavior = if self.profile == Profile::Vim && self.mode == Mode::Visual {
            SelectionBehavior::Inclusive
        } else if shifted {
            SelectionBehavior::Extend
        } else if self.profile == Profile::EduSel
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
            SelectionBehavior::FromActive
        } else if edusel {
            SelectionBehavior::MoveFromActive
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
        // This checkpoint exposes only characterwise Vim visual selection,
        // movement, delete/change and cancel. Do not execute unrelated normal
        // commands against an active visual range.
        if self.mode == Mode::Visual
            && !matches!(
                op,
                Op::Move(_)
                    | Op::Page(_)
                    | Op::Cancel
                    | Op::Visual
                    | Op::Delete(Fw)
                    | Op::Change
                    | Op::Palette
            )
        {
            return None;
        }
        Some(match op {
            Op::Move(m) => {
                if self.profile == Profile::Classic
                    && matches!(m, LineStart | LineEnd | FirstNonWhitespace | Word { .. })
                {
                    return Some(cmds(Command::Move {
                        motion: m,
                        behavior: SelectionBehavior::FromActive,
                        count,
                    }));
                }
                let m = if self.profile == Profile::EduSel && count > 1 {
                    match m {
                        Line(d) => Motion::LineStartRelative(d),
                        other => other,
                    }
                } else {
                    m
                };
                self.motion(m, count, shifted)
            }
            Op::Page(d) => self.motion(Line(d), count.saturating_mul(page.max(1) as u32), shifted),
            Op::SelectLines(direction) => cmds(Command::SelectLines { direction, count }),
            Op::SelectChar => cmds(Command::Move {
                motion: Character(Fw),
                behavior: SelectionBehavior::FromActive,
                count,
            }),
            Op::SelectAll => cmds(Command::SelectAll),
            Op::Cancel => {
                let inclusive = self.mode == Mode::Visual || self.profile == Profile::EduSel;
                self.mode = Mode::Normal;
                self.reset_sequence();
                cmds(if inclusive {
                    Command::CancelInclusiveSelection
                } else {
                    Command::CancelSelection
                })
            }
            Op::InsertBefore => {
                self.mode = Mode::Insert;
                cmds(Command::BeforeSelection)
            }
            Op::InsertAfter => {
                self.mode = Mode::Insert;
                if self.profile == Profile::Vim {
                    cmds(Command::Move {
                        motion: Motion::LineCharacter {
                            direction: Fw,
                            allow_end: true,
                        },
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
                let visual = self.mode == Mode::Visual;
                if visual {
                    self.mode = Mode::Normal;
                }
                if self.profile == Profile::Vim && !visual {
                    cmds(Command::DeleteMotion {
                        motion: Motion::LineCharacter {
                            direction: d,
                            allow_end: true,
                        },
                        count,
                    })
                } else {
                    cmds(delete(d))
                }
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
                let visual = self.mode == Mode::Visual;
                self.mode = Mode::Insert;
                if self.profile == Profile::Vim && !visual {
                    cmds(Command::DeleteMotion {
                        motion: Motion::LineCharacter {
                            direction: Fw,
                            allow_end: true,
                        },
                        count,
                    })
                } else {
                    cmds(delete(Fw))
                }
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
                    cmds(Command::CancelInclusiveSelection)
                } else {
                    self.mode = Mode::Visual;
                    cmds(Command::Move {
                        motion: Character(Fw),
                        behavior: SelectionBehavior::FromHead,
                        count,
                    })
                }
            }
            Op::Find(d, t) => {
                self.find = Some((d, t, count));
                return None;
            }
            Op::Buffer(d) => Action::Buffer(d),
            Op::Save => Action::Save,
            Op::SaveAs => Action::SaveAs,
            Op::Close => Action::Close,
            Op::New => Action::New,
            Op::Palette => Action::Palette,
            Op::GoToLine => Action::GoToLine,
            Op::Count => {
                self.count_entry = true;
                return None;
            }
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
        // Releasing and pressing again is intentional; holding a destructive
        // shortcut must not delete/close repeatedly on enhanced terminals.
        if event.kind == KeyEventKind::Repeat
            && (ctrl || !self.prefix.is_empty() || self.count_entry)
            && !matches!(
                event.code,
                Left | Right | Up | Down | Home | End | PageUp | PageDown
            )
        {
            return None;
        }
        if event.kind == KeyEventKind::Press && event.code == F(1) {
            self.reset_sequence();
            return Some(Action::Help);
        }
        // Escape cancels a prefix before changing mode or selection.
        if event.code == Esc
            && (!self.prefix.is_empty()
                || self.operator.is_some()
                || self.find.is_some()
                || self.count != 0
                || self.count_entry)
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
        // Classic digits are ordinary text unless a count has been explicitly
        // started. Ctrl+u is portable; enhanced terminals also report Ctrl+digit.
        if self.profile == Profile::Classic
            && self.prefix.is_empty()
            && let Char(c) = event.code
            && c.is_ascii_digit()
            && ((ctrl && event.modifiers == KeyModifiers::CONTROL)
                || (self.count_entry && event.modifiers.is_empty()))
        {
            self.count_entry = true;
            self.count = self
                .count
                .saturating_mul(10)
                .saturating_add(c.to_digit(10).unwrap())
                .min(100_000);
            return None;
        }
        let typing = self.profile == Profile::Classic || self.mode == Mode::Insert;
        if self.mode == Mode::Insert && event.code == Esc && self.profile != Profile::Classic {
            self.mode = Mode::Normal;
            return Some(if self.profile == Profile::Vim {
                cmds(Command::Move {
                    motion: Motion::LineCharacter {
                        direction: B,
                        allow_end: false,
                    },
                    behavior: SelectionBehavior::Move,
                    count: 1,
                })
            } else {
                cmds(Command::CancelSelection)
            });
        }
        // Ordinary arrows and the main editing keys are usable in all profiles.
        if self.prefix.is_empty() && self.operator.is_none() {
            let arrow = matches!(event.code, Left | Right | Up | Down);
            if arrow && self.profile == Profile::Classic {
                // A count followed by an arrow selects N whole words/lines.
                // With no count, the canonical modified bindings below apply.
                if self.count > 0
                    && !event.modifiers.intersects(
                        KeyModifiers::ALT
                            | KeyModifiers::SUPER
                            | KeyModifiers::META
                            | KeyModifiers::HYPER,
                    )
                {
                    let n = self.take_count();
                    let op = match event.code {
                        Up => Op::SelectLines(B),
                        Down => Op::SelectLines(Fw),
                        Left => Op::Move(Word {
                            kind: W,
                            direction: B,
                        }),
                        Right => Op::Move(Word {
                            kind: W,
                            direction: Fw,
                        }),
                        _ => unreachable!(),
                    };
                    return self.perform(op, n, page, false);
                }
                if let Some(token) = key_name(event)
                    && let Some(binding) = BINDINGS
                        .iter()
                        .find(|b| b.keys[Profile::Classic.index()] == token)
                {
                    let n = self.take_count();
                    return self.perform(binding.op, n, page, false);
                }
                if ctrl {
                    self.reset_sequence();
                    return None;
                }
            }
            if self.profile == Profile::EduSel
                && self.mode == Mode::Normal
                && (ctrl && arrow || shift && matches!(event.code, Up | Down))
            {
                self.reset_sequence();
                return None;
            }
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
                Up => Some(if ctrl { DocumentStart } else { Line(B) }),
                Down => Some(if ctrl { DocumentEnd } else { Line(Fw) }),
                Home => Some(if ctrl { DocumentStart } else { LineStart }),
                End => Some(if ctrl { DocumentEnd } else { LineEnd }),
                _ => None,
            };
            if let Some(m) = navigation {
                let n = self.take_count();
                let m = if n > 1 && self.profile != Profile::Vim {
                    match m {
                        Line(d) => Motion::LineStartRelative(d),
                        other => other,
                    }
                } else {
                    m
                };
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
                let count = self.take_count();
                match event.code {
                    Backspace => {
                        return Some(cmds(Command::Delete {
                            direction: B,
                            count,
                            group: None,
                        }));
                    }
                    Delete => {
                        return Some(cmds(Command::Delete {
                            direction: Fw,
                            count,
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
                if self.mode == Mode::Visual {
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
            let continuation = token.strip_prefix("Ctrl+").unwrap_or(&token);
            if let Some(letter) = continuation.strip_prefix("Shift+")
                && letter.len() == 1
                && letter.as_bytes()[0].is_ascii_alphabetic()
            {
                letter.to_ascii_uppercase()
            } else {
                continuation.to_owned()
            }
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
            if counted
                && (self.profile == Profile::Vim && sequence == "G"
                    || self.profile == Profile::EduSel && sequence == "g g"
                    || matches!(binding.op, Op::GoToLine))
            {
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
    Action::Command(command)
}
pub(super) fn key_name(event: KeyEvent) -> Option<String> {
    use KeyCode::*;
    let ctrl = event.modifiers.contains(KeyModifiers::CONTROL)
        && !event.modifiers.contains(KeyModifiers::ALT);
    // Crossterm's Kitty alternate-key decoder returns the shifted glyph
    // and removes Shift. Recover it for ASCII Ctrl+letter shortcuts.
    let shift = event.modifiers.contains(KeyModifiers::SHIFT)
        || matches!(event.code, Char(c) if ctrl && c.is_ascii_uppercase());
    if event.modifiers.intersects(
        KeyModifiers::ALT | KeyModifiers::SUPER | KeyModifiers::HYPER | KeyModifiers::META,
    ) {
        return None;
    }
    let name = match event.code {
        Char(';') if ctrl && shift => ":".into(),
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
    } else if shift && matches!(event.code, Left | Right | Up | Down) {
        format!("Shift+{name}")
    } else {
        name
    })
}
/// Execute only a registered key sequence, through the ordinary dispatcher.
/// The help list never parses arbitrary query text into key events.
impl Input {
    pub(super) fn run_help(
        &mut self,
        sequence: &str,
        count: Option<u32>,
        page: usize,
        newline: &str,
    ) -> Option<Action> {
        if self.profile != Profile::Classic && self.mode == Mode::Insert && sequence != "Esc" {
            return Some(Action::Notice(
                "Return to Normal before using this shortcut",
            ));
        }
        self.reset_sequence();
        // Exactly the same pending count consumed by physical key dispatch.
        self.count = count.unwrap_or(0);
        let mut action = None;
        for token in sequence.split_whitespace() {
            action = self.key(event_from_token(token), page, newline);
        }
        action
    }
}

pub(super) fn help(profile: Profile) -> Vec<super::help::Entry> {
    use super::help::{Entry, Run};
    let mut rows = Vec::new();
    for b in BINDINGS {
        let k = b.keys[profile.index()].trim();
        if k.is_empty() || matches!(b.op, Op::Palette) {
            continue;
        }
        let desc = match b.op {
            Op::Count => "Set count N: Ctrl+digits or Ctrl+u then digits",
            Op::Save => "Save file",
            Op::SaveAs => "Save As (type new filename)",
            Op::New => "Open new file",
            Op::Close => "Close file",
            Op::GoToLine => "Go to absolute line N (or count then Ctrl+g)",
            Op::SelectLines(Fw) if profile == Profile::Classic => {
                "Select lines forward (count then Down)"
            }
            Op::SelectLines(B) if profile == Profile::Classic => {
                "Select lines backward (count then Up)"
            }
            Op::Move(Word { direction: Fw, .. }) if profile == Profile::Classic => {
                "Select word and spaces (count then Right)"
            }
            Op::Move(Word { direction: B, .. }) if profile == Profile::Classic => {
                "Select backward to word start (count then Left)"
            }
            Op::Move(DocumentStart) => "Go to first line",
            Op::Move(DocumentEnd) => "Go to last line",
            Op::Move(Character(B)) if profile != Profile::Classic => {
                "Move left 1 or N characters (e.g. 5h)"
            }
            Op::Move(Character(Fw)) if profile != Profile::Classic => {
                "Move right 1 or N characters (e.g. 5l)"
            }
            Op::Move(Line(B)) if profile == Profile::EduSel => {
                "Move up 1 line / N lines to line start (e.g. 5k)"
            }
            Op::Move(Line(B)) if profile == Profile::Vim => "Move up 1 or N lines (e.g. 5k)",
            Op::Move(Line(Fw)) if profile == Profile::EduSel => {
                "Move down 1 line / N lines to line start (e.g. 5j)"
            }
            Op::Move(Line(Fw)) if profile == Profile::Vim => "Move down 1 or N lines (e.g. 5j)",
            Op::Buffer(Fw) => "Switch to next buffer",
            Op::Buffer(B) => "Switch to previous buffer",
            Op::Visual => "Select characters in Visual mode",
            Op::Find(_, _) => b.description(profile),
            Op::Cancel if profile != Profile::Classic => "Cancel selection / return to Normal",
            _ => b.description(profile),
        };
        let family = match b.op {
            Op::Save => super::palette::family(super::palette::Id::Save, false),
            Op::SaveAs => super::palette::family(super::palette::Id::Save, true),
            Op::InsertAfter => Some(("Insert", 0)),
            Op::InsertAt(LineEnd) => Some(("Insert", 1)),
            Op::InsertBefore => Some(("Insert", 2)),
            Op::InsertAt(FirstNonWhitespace) => Some(("Insert", 3)),
            _ => None,
        };
        let entry = Entry::new(desc, k, Run::Keys(k))
            .with_group(b.group)
            .with_family(family);
        // Only operations whose implemented dispatcher consumes the count.
        // Classic plain arrows with a count are selection actions, not the
        // uncounted move advertised by those rows.
        let counted = match b.op {
            Op::Move(Character(_) | Line(_)) => profile != Profile::Classic,
            Op::Move(Word { .. } | WordEnd(_))
            | Op::Page(_)
            | Op::SelectLines(_)
            | Op::SelectChar
            | Op::Find(..)
            | Op::Delete(_)
            | Op::DeleteLines
            | Op::Undo
            | Op::Redo
            | Op::GoToLine => true,
            _ => false,
        };
        rows.push(if counted { entry.with_count(k) } else { entry });
    }
    if profile == Profile::Vim {
        rows.extend([
            Entry::new("Delete word on line", "dw", Run::Keys("d w")).with_count("d w"),
            Entry::new("Change line(s)", "cc", Run::Keys("c c")).with_count("c c"),
            Entry::new("Delete visual selection", "d (Visual)", Run::Visual("d")),
            Entry::new("Change visual selection", "c (Visual)", Run::Visual("c")),
        ]);
    }
    if profile == Profile::Classic {
        rows.extend([
            Entry::new(
                "Select characters left (extend selection)",
                "Shift+Left",
                Run::Keys("Shift+Left"),
            ),
            Entry::new(
                "Select characters right (extend selection)",
                "Shift+Right",
                Run::Keys("Shift+Right"),
            ),
        ]);
    }
    rows
}

fn event_from_token(token: &str) -> KeyEvent {
    let (token, mut mods) = token
        .strip_prefix("Ctrl+")
        .map_or((token, KeyModifiers::NONE), |t| (t, KeyModifiers::CONTROL));
    let token = token.strip_prefix("Shift+").map_or(token, |t| {
        mods |= KeyModifiers::SHIFT;
        t
    });
    let code = match token {
        "Left" => KeyCode::Left,
        "Right" => KeyCode::Right,
        "Up" => KeyCode::Up,
        "Down" => KeyCode::Down,
        "Home" => KeyCode::Home,
        "End" => KeyCode::End,
        "PageUp" => KeyCode::PageUp,
        "PageDown" => KeyCode::PageDown,
        "Backspace" => KeyCode::Backspace,
        "Delete" => KeyCode::Delete,
        "Esc" => KeyCode::Esc,
        t => {
            assert_eq!(t.chars().count(), 1, "bad key token {t}");
            KeyCode::Char(t.chars().next().unwrap())
        }
    };
    KeyEvent::new(code, mods)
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
            matches!(i.key(key('x'),20,"\n"),Some(Action::Command(c)) if matches!(&c,Command::InsertText{text,..} if text=="x"))
        );
        i.cycle();
        assert_eq!(i.profile, Profile::EduSel);
        i.key(key('3'), 20, "\n");
        assert!(
            matches!(i.key(key('x'),20,"\n"),Some(Action::Command(c)) if matches!(c,Command::SelectLines{count:3,..}))
        );
        assert!(i.key(key('g'), 20, "\n").is_none());
        assert!(
            matches!(i.key(key('h'),20,"\n"),Some(Action::Command(c)) if matches!(c,Command::Move{behavior:SelectionBehavior::FromActive,motion:LineStart,..}))
        );
        i.cycle();
        assert_eq!(i.profile, Profile::Vim);
        i.key(key('2'), 20, "\n");
        i.key(key('d'), 20, "\n");
        i.key(key('3'), 20, "\n");
        assert!(
            matches!(i.key(key('w'),20,"\n"),Some(Action::Command(c)) if matches!(c,Command::DeleteMotion{count:6,..}))
        );
        i.cycle();
        assert_eq!(i.profile, Profile::Classic);
    }

    #[test]
    fn every_advertised_binding_reaches_its_operation_without_collisions() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut keys = std::collections::BTreeSet::new();
            for binding in BINDINGS {
                let sequence = binding.keys[profile.index()];
                if sequence.is_empty() {
                    continue;
                }
                assert!(keys.insert(sequence), "duplicate {profile:?} {sequence}");
                let mut input = Input::default();
                input.set_profile(profile);
                let mut action = None;
                for token in sequence.split_whitespace() {
                    assert!(action.is_none(), "prefix collision {profile:?} {sequence}");
                    action = input.key(event_from_token(token), 20, "\n");
                }
                if matches!(binding.op, Op::Count) {
                    assert!(action.is_none() && input.count_entry);
                    continue;
                }
                if matches!(binding.op, Op::Find(..)) {
                    assert!(
                        action.is_none() && input.find.is_some(),
                        "{profile:?} {sequence}"
                    );
                    action = input.key(key('a'), 20, "\n");
                }
                let ok = match (&binding.op, action) {
                    (Op::Save, Some(Action::Save))
                    | (Op::SaveAs, Some(Action::SaveAs))
                    | (Op::Close, Some(Action::Close))
                    | (Op::New, Some(Action::New))
                    | (Op::Palette, Some(Action::Palette))
                    | (Op::GoToLine, Some(Action::GoToLine)) => true,
                    (Op::Buffer(a), Some(Action::Buffer(b))) => *a == b,
                    (
                        Op::Move(_) | Op::Page(_) | Op::Find(..) | Op::SelectChar | Op::Visual,
                        Some(Action::Command(Command::Move { .. })),
                    ) => true,
                    (
                        Op::SelectLines(a),
                        Some(Action::Command(Command::SelectLines { direction: b, .. })),
                    ) => *a == b,
                    (Op::SelectAll, Some(Action::Command(Command::SelectAll)))
                    | (
                        Op::Cancel,
                        Some(Action::Command(
                            Command::CancelSelection | Command::CancelInclusiveSelection,
                        )),
                    )
                    | (Op::InsertBefore, Some(Action::Command(Command::BeforeSelection)))
                    | (
                        Op::InsertAfter,
                        Some(Action::Command(Command::AfterSelection | Command::Move { .. })),
                    )
                    | (Op::InsertAt(_), Some(Action::Command(Command::Move { .. })))
                    | (
                        Op::Delete(_) | Op::Change,
                        Some(Action::Command(
                            Command::Delete { .. } | Command::DeleteMotion { .. },
                        )),
                    )
                    | (
                        Op::DeleteEnd | Op::ChangeEnd,
                        Some(Action::Command(Command::DeleteToLineEnd)),
                    )
                    | (Op::DeleteLines, Some(Action::Command(Command::DeleteLines { .. })))
                    | (Op::Undo, Some(Action::Command(Command::Undo { .. })))
                    | (Op::Redo, Some(Action::Command(Command::Redo { .. }))) => true,
                    _ => false,
                };
                assert!(ok, "binding {profile:?} {sequence}: {}", binding.desc);
            }
            eprintln!("{profile:?}: {} canonical bindings dispatched", keys.len());
        }
    }

    #[test]
    fn classic_directional_selection_matches_edusel() {
        for (code, modal, direct_mods) in [
            (KeyCode::Left, 'b', KeyModifiers::CONTROL),
            (KeyCode::Right, 'w', KeyModifiers::CONTROL),
            (KeyCode::Up, 'X', KeyModifiers::SHIFT),
            (KeyCode::Down, 'x', KeyModifiers::SHIFT),
        ] {
            for n in [1, 5] {
                let mut modal_input = Input::default();
                modal_input.set_profile(Profile::EduSel);
                if n != 1 {
                    assert!(modal_input.key(key('5'), 20, "\n").is_none());
                }
                let Some(Action::Command(expected)) = modal_input.key(key(modal), 20, "\n") else {
                    panic!("modal operation");
                };
                for mods in if n == 1 {
                    vec![direct_mods]
                } else {
                    vec![
                        KeyModifiers::NONE,
                        KeyModifiers::CONTROL,
                        KeyModifiers::SHIFT,
                    ]
                } {
                    let mut classic = Input::default();
                    if n != 1 {
                        assert!(
                            classic
                                .key(
                                    KeyEvent::new(KeyCode::Char('5'), KeyModifiers::CONTROL),
                                    20,
                                    "\n"
                                )
                                .is_none()
                        );
                    }
                    let Some(Action::Command(actual)) =
                        classic.key(KeyEvent::new(code, mods), 20, "\n")
                    else {
                        panic!("Classic directional selection");
                    };
                    assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
                    assert!(classic.pending().is_empty());
                }
                // Modified navigation cannot duplicate the canonical modal shortcut.
                assert!(
                    modal_input
                        .key(KeyEvent::new(code, direct_mods), 20, "\n")
                        .is_none()
                );
            }
        }
        let mut input = Input::default();
        assert!(input.key(event_from_token("Ctrl+l"), 20, "\n").is_none());
        assert!(matches!(
            input.key(event_from_token("Ctrl+n"), 20, "\n"),
            Some(Action::Buffer(Fw))
        ));
    }

    #[test]
    fn classic_counts_and_repeat_safety() {
        let mut i = Input::default();
        let event = |c: char| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        assert!(
            matches!(i.key(key('5'), 20, "\n"), Some(Action::Command(Command::InsertText { text, .. })) if text == "5")
        );
        assert!(i.key(event('5'), 20, "\n").is_none());
        let Some(Action::Command(selection)) =
            i.key(KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT), 20, "\n")
        else {
            panic!("select line")
        };
        assert_eq!(selection.id(), "navigate.selection.line_forward");
        assert!(matches!(selection, Command::SelectLines { count: 5, .. }));
        assert!(i.key(event('u'), 20, "\n").is_none());
        assert!(i.key(key('1'), 20, "\n").is_none());
        assert!(i.key(key('2'), 20, "\n").is_none());
        let repeated = KeyEvent::new_with_kind(
            KeyCode::Char('k'),
            KeyModifiers::CONTROL,
            KeyEventKind::Repeat,
        );
        assert!(i.key(repeated, 20, "\n").is_none());
        let Some(Action::Command(deletion)) = i.key(event('k'), 20, "\n") else {
            panic!("delete lines")
        };
        assert_eq!(deletion.id(), "edit.lines.delete");
        assert!(matches!(deletion, Command::DeleteLines { count: 12 }));
        assert!(matches!(
            i.key(event('k'), 20, "\n"),
            Some(Action::Command(Command::DeleteLines { count: 1 }))
        ));
        assert!(i.key(repeated, 20, "\n").is_none());
        assert!(i.pending().is_empty());
        assert!(matches!(i.key(event('q'), 20, "\n"), Some(Action::Close)));
        assert!(
            i.key(
                KeyEvent::new_with_kind(
                    KeyCode::Char('q'),
                    KeyModifiers::CONTROL,
                    KeyEventKind::Repeat
                ),
                20,
                "\n"
            )
            .is_none()
        );
        assert!(i.key(event('x'), 20, "\n").is_none());
    }

    #[test]
    fn count_is_consumed_or_cancelled_once() {
        let mut i = Input::default();
        let event = |c: char| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        i.key(event('u'), 20, "\n");
        i.key(key('5'), 20, "\n");
        i.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), 20, "\n");
        assert!(matches!(
            i.key(KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT), 20, "\n"),
            Some(Action::Command(Command::SelectLines { count: 1, .. }))
        ));
        i.key(event('u'), 20, "\n");
        i.key(key('2'), 20, "\n");
        assert!(
            matches!(i.key(key('a'), 20, "\n"), Some(Action::Command(Command::InsertText { text, .. })) if text == "a")
        );
        assert!(i.pending().is_empty());
        assert!(matches!(
            i.key(KeyEvent::new(KeyCode::Down, KeyModifiers::SHIFT), 20, "\n"),
            Some(Action::Command(Command::SelectLines { count: 1, .. }))
        ));
    }

    #[test]
    fn withheld_vim_commands_do_not_act() {
        let mut input = Input::default();
        input.set_profile(Profile::Vim);
        for c in ['V', 'e', 'E', 'f', 'F', 't', 'T'] {
            assert!(input.key(key(c), 20, "\n").is_none());
            assert!(input.pending().is_empty());
        }
        input.key(key('c'), 20, "\n");
        assert!(matches!(
            input.key(key('w'), 20, "\n"),
            Some(Action::Notice(_))
        ));
        assert_eq!(input.mode, Mode::Normal);
    }
}
