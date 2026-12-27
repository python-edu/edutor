//! Profile-specific key sequences resolve to shared commands. The same
//! catalog supplies the aligned, grouped help and prefix continuations.
use super::bindings::{BINDINGS, Op};
use super::clipboard::ClipboardOp;
use super::events::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, ModifierKeyCode};
use super::keymap::Keymap;
use super::{Mode, Profile};
use crate::commands::{Command, Direction, IndentLanguage, LinePlacement, Motion, SelectionBehavior, TextObject, WordKind};
use Direction::{Backward as B, Forward as Fw};
use Motion::{
    Character, DocumentEnd, DocumentStart, FirstNonWhitespace, Line, LineEnd, LineStart, Word,
    WordEnd,
};
use WordKind::Word as W;

#[derive(Debug)]
pub enum Action {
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
    Search,
    SearchNext(Direction),
    SearchAll,
    Notice(&'static str),
    Clipboard(ClipboardOp),
}
#[derive(Default)]
pub struct Input {
    pub profile: Profile,
    pub mode: Mode,
    pub keymap: Keymap,
    prefix: String,
    count: u32,
    line_number: u64,
    range_start: Option<u64>,
    count_entry: bool,
    operator: Option<(bool, u32)>, // true = change
    find: Option<(Direction, bool, u32)>,
    replace: Option<u32>,
    object: Option<bool>,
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
        self.line_number = 0;
        self.range_start = None;
        self.count_entry = false;
        self.operator = None;
        self.find = None;
        self.replace = None;
        self.object = None;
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
        self.line_number = 0;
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
    pub fn pending(&self) -> String {
        if let Some(first) = self.range_start {
            let last = if self.line_number == 0 { String::new() } else { self.line_number.to_string() };
            return format!("{first},{last} {}", self.prefix).trim_end().to_owned();
        }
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
        let find = if self.object.is_some() {
            "text object…"
        } else if self.find.is_some() || self.replace.is_some() {
            "character…"
        } else {
            ""
        };
        format!("{op}{count} {} {find}", self.prefix)
            .trim()
            .to_owned()
    }
    pub fn continuations(&self) -> Vec<(String, String)> {
        if self.object.is_some() {
            return [
                ("w", "Word"), ("W", "WORD"), ("( / )", "Parentheses"),
                ("[ / ]", "Square brackets"), ("{ / }", "Braces"),
                ("< / >", "Angle brackets"), ("\"", "Double quotes"),
                ("'", "Single quotes"), ("`", "Backticks"),
            ].into_iter().map(|(key, label)| (key.to_owned(), label.to_owned())).collect();
        }
        let prefix = format!("{} ", self.prefix);
        let mut items: Vec<_> = BINDINGS
            .iter()
            .filter_map(|b| {
                let key = self.keymap.key(self.profile, b);
                if self.ctrl_hint && self.prefix.is_empty() {
                    if !key.starts_with("Ctrl+") {
                        return None;
                    }
                    let (first, group) = key.split_once(' ').map_or_else(
                        || (key, self.keymap.description(self.profile, b).into_owned()),
                        |(first, _)| {
                            (
                                first,
                                if first == "Ctrl+e" {
                                    "Line navigation / selection"
                                } else {
                                    "Command group"
                                }
                                .to_owned(),
                            )
                        },
                    );
                    Some((first.to_owned(), group))
                } else if !self.prefix.is_empty() {
                    key.strip_prefix(&prefix).map(|key| {
                        (
                            key.to_owned(),
                            self.keymap.description(self.profile, b).into_owned(),
                        )
                    })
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
    fn perform(&mut self, op: Op, count: u32, page: usize, shifted: bool, newline: &str) -> Option<Action> {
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
                    | Op::Clipboard(_)
                    | Op::ToggleComment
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
                if self.profile == Profile::EduSel && self.mode == Mode::Normal {
                    let selecting = match m {
                        Character(direction) => Some((
                            Motion::LineCharacter { direction, allow_end: false },
                            SelectionBehavior::Horizontal,
                        )),
                        DocumentStart | DocumentEnd => Some((m, SelectionBehavior::LineBoundary)),
                        _ => None,
                    };
                    if let Some((motion, behavior)) = selecting {
                        return Some(cmds(Command::Move { motion, behavior, count }));
                    }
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
            Op::JumpBack => cmds(Command::JumpBack),
            Op::JumpForward => cmds(Command::JumpForward),
            Op::SelectObject(around) => {
                self.object = Some(around);
                return None;
            }
            Op::Page(d) => self.motion(Line(d), count.saturating_mul(page.max(1) as u32), shifted),
            Op::SelectLines(direction) => cmds(Command::SelectLines { direction, count }),
            Op::SelectChar => cmds(Command::Move {
                motion: Character(Fw),
                behavior: SelectionBehavior::ExtendForward,
                count,
            }),
            Op::SelectAll => cmds(Command::SelectAll),
            Op::ToggleComment => cmds(Command::ToggleComment { prefix: "#" }),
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
            Op::OpenLine(placement) => {
                if self.profile != Profile::Classic {
                    self.mode = Mode::Insert;
                }
                cmds(Command::NewLine {
                    placement,
                    newline: newline.into(),
                    language: IndentLanguage::Plain,
                })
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
            Op::Undo => cmds(Command::Undo {
                count, primary_caret: self.profile == Profile::EduSel && self.mode == Mode::Normal,
            }),
            Op::Redo => cmds(Command::Redo {
                count, primary_caret: self.profile == Profile::EduSel && self.mode == Mode::Normal,
            }),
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
            Op::ReplaceChar => {
                self.replace = Some(count);
                return None;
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
            Op::Search => Action::Search,
            Op::SearchNext(d) => Action::SearchNext(d),
            Op::SearchAll => Action::SearchAll,
            Op::Palette => Action::Palette,
            Op::GoToLine => Action::GoToLine,
            Op::Clipboard(op) => Action::Clipboard(op),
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
            && (ctrl || matches!(event.code, F(_)) || !self.prefix.is_empty() || self.count_entry)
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
                || self.replace.is_some()
                || self.object.is_some()
                || self.count != 0
                || self.count_entry
                || self.range_start.is_some())
        {
            self.reset_sequence();
            return None;
        }
        // A comma after an EduSel count starts an absolute line range.
        // Consume an invalid continuation instead of executing it as a
        // normal editing command. Endpoints are not repeat counts.
        if let Some(first) = self.range_start {
            if self.prefix.is_empty() && event.modifiers.is_empty()
                && let Char(c) = event.code && c.is_ascii_digit()
            {
                self.line_number = self.line_number.saturating_mul(10)
                    .saturating_add(u64::from(c.to_digit(10).unwrap()));
                return None;
            }
            if let Some(token) = key_name(event) {
                let seq = if self.prefix.is_empty() { token } else { format!("{} {token}", self.prefix) };
                if self.keymap.binding(self.profile, &seq).is_some_and(|b| matches!(b.op, Op::SelectLines(Fw))) {
                    let last = self.line_number;
                    self.reset_sequence();
                    return Some(if first != 0 && last != 0 {
                        cmds(Command::SelectLineRange { first, last })
                    } else { Action::Notice("Invalid line range: both numbers must be positive") });
                }
                if self.keymap.has_prefix(self.profile, &seq) {
                    self.prefix = seq;
                    return None;
                }
            }
            self.reset_sequence();
            return Some(Action::Notice("Invalid line range: use N,Mx or Esc"));
        }
        // The next printable key belongs to r, even if it is ':' or a
        // digit. It must not be reinterpreted as a palette or count command.
        if let Some(count) = self.replace.take() {
            return match event.code {
                Char(character) if event.kind == KeyEventKind::Press
                    && !event.modifiers.intersects(
                        KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER
                            | KeyModifiers::META | KeyModifiers::HYPER
                    ) && !character.is_control() =>
                    Some(cmds(Command::ReplaceChars { character, count })),
                _ => None,
            };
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
        if self.object.is_some() && event.kind == KeyEventKind::Repeat {
            return None;
        }
        if let Some(around) = self.object.take() {
            return match event.code {
                Char(c) if event.kind == KeyEventKind::Press
                    && !event.modifiers.intersects(
                        KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER
                            | KeyModifiers::META | KeyModifiers::HYPER
                    ) => Some(match TextObject::from_key(c) {
                        Some(object) => cmds(Command::SelectObject { object, around }),
                        None => Action::Notice("Unknown text object"),
                    }),
                _ => None,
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
                    return self.perform(op, n, page, false, newline);
                }
                if let Some(token) = key_name(event)
                    && let Some(binding) = self.keymap.binding(Profile::Classic, &token)
                {
                    let n = self.take_count();
                    return self.perform(binding.op, n, page, false, newline);
                }
                if ctrl || shift && matches!(event.code, Up | Down) {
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
            if !ctrl
                && (typing || event.code == Backspace || event.code == Delete)
                && matches!(event.code, Backspace | Delete | Enter | Tab | Char(_))
            {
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
                    Enter if typing => return Some(cmds(Command::NewLine {
                        placement: LinePlacement::AtSelection,
                        newline: newline.into(),
                        language: IndentLanguage::Plain,
                    })),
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
            if self.profile == Profile::EduSel && self.mode == Mode::Normal
                && c == ',' && self.count > 0 && event.modifiers.is_empty()
            {
                self.range_start = Some(self.line_number);
                self.count = 0;
                self.line_number = 0;
                return None;
            }
            if c.is_ascii_digit() && (c != '0' || self.count > 0) {
                if self.profile == Profile::EduSel && self.mode == Mode::Normal {
                    self.line_number = self.line_number.saturating_mul(10)
                        .saturating_add(u64::from(c.to_digit(10).unwrap()));
                }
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
                        return self.perform(Op::DeleteLines, n, page, false, newline);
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
        let exact = self.keymap.binding(self.profile, &sequence);
        if let Some(binding) = exact {
            if event.kind == KeyEventKind::Repeat && matches!(binding.op, Op::Clipboard(_) | Op::ReplaceChar) {
                self.reset_sequence();
                return None;
            }
            self.prefix.clear();
            let counted = self.count > 0;
            let count = self.take_count();
            if counted
                && (self.profile == Profile::Vim && matches!(binding.op, Op::Move(DocumentEnd))
                    || self.profile == Profile::EduSel
                        && matches!(binding.op, Op::Move(DocumentStart))
                    || matches!(binding.op, Op::GoToLine))
            {
                return Some(self.motion(Motion::GoToLine(u64::from(count - 1)), 1, false));
            }
            return self.perform(binding.op, count, page, false, newline);
        }
        if self.keymap.has_prefix(self.profile, &sequence) {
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
pub fn key_name(event: KeyEvent) -> Option<String> {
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
        Char(' ') if !ctrl => "Space".into(),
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
        F(n) if (2..=12).contains(&n) && n != 4 && event.modifiers.is_empty() => format!("F{n}"),
        Esc => "Esc".into(),
        Enter => "Enter".into(),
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
// Replay registered sequences only in binding-registry tests. The
// runtime help is informational and has no path to this dispatcher.
#[cfg(test)]
impl Input {
    fn replay_binding(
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

#[cfg(test)]
fn event_from_token(token: &str) -> KeyEvent {
    let (token, mut mods) = token
        .strip_prefix("Ctrl+")
        .map_or((token, KeyModifiers::NONE), |t| (t, KeyModifiers::CONTROL));
    let token = token.strip_prefix("Shift+").map_or(token, |t| {
        mods |= KeyModifiers::SHIFT;
        t
    });
    let code = match token {
        "Space" => KeyCode::Char(' '),
        "Left" => KeyCode::Left,
        "Right" => KeyCode::Right,
        "Up" => KeyCode::Up,
        "Down" => KeyCode::Down,
        "Home" => KeyCode::Home,
        "End" => KeyCode::End,
        "PageUp" => KeyCode::PageUp,
        "PageDown" => KeyCode::PageDown,
        "Enter" => KeyCode::Enter,
        "Backspace" => KeyCode::Backspace,
        "Delete" => KeyCode::Delete,
        "Esc" => KeyCode::Esc,
        t if t.len() > 1 && t.starts_with('F') => {
            KeyCode::F(t[1..].parse().expect("validated function key"))
        }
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
    fn headless_host_edits_and_undoes_in_every_profile() {
        use crate::{
            commands::{CursorState, execute},
            document::{Document, DocumentId, HistoryLimits, Selection, SelectionSet, ViewId},
            text::{ByteOffset, ByteRange, TextBuffer},
        };

        // This host has no widgets, file I/O or terminal. The same logical
        // event interface can be fed by another frontend.
        let source = "alpha beta gamma\n";
        for (profile, sequence, undo) in [
            (Profile::EduSel, "2 w d", "u"),
            (Profile::Classic, "Ctrl+2 Right Delete", "Ctrl+z"),
            (Profile::Vim, "2 d w", "u"),
        ] {
            let mut input = Input::default();
            input.set_profile(profile);
            let mut doc = Document::new(
                DocumentId(1),
                TextBuffer::from(source),
                HistoryLimits::default(),
            );
            let mut cursor = CursorState::new(
                SelectionSet::single(doc.text(), Selection::caret(ByteOffset::new(0))).unwrap(),
            );
            let contents = |doc: &Document| {
                doc.text()
                    .read(ByteRange::from_bytes(0, doc.text().byte_len()).unwrap())
                    .unwrap()
            };
            let mut dispatch = |events: &str, doc: &mut Document| {
                for token in events.split_whitespace() {
                    match input.key(event_from_token(token), 20, "\n") {
                        Some(Action::Command(command)) => {
                            execute(doc, doc.version(), ViewId(1), &mut cursor, command).unwrap();
                        }
                        None => {}
                        other => panic!("unexpected host request: {other:?}"),
                    }
                }
            };
            dispatch(sequence, &mut doc);
            assert_eq!(contents(&doc), "gamma\n", "{profile:?}");
            assert_eq!(doc.undo_depth(), 1);
            dispatch(undo, &mut doc);
            assert_eq!(contents(&doc), source, "{profile:?}");
        }
    }

    #[test]
    fn replacement_consumes_punctuation_digits_and_cancel() {
        for profile in [Profile::EduSel, Profile::Vim] {
            let mut input = Input::default();
            input.set_profile(profile);
            assert!(input.key(key('r'), 20, "\n").is_none());
            assert!(input.pending().contains("character"));
            assert!(matches!(input.key(key(':'), 20, "\n"),
                Some(Action::Command(Command::ReplaceChars { character: ':', count: 1 }))));
            assert_eq!(input.mode, Mode::Normal);
            assert!(input.key(key('2'), 20, "\n").is_none());
            assert!(input.key(key('r'), 20, "\n").is_none());
            assert!(matches!(input.key(key('3'), 20, "\n"),
                Some(Action::Command(Command::ReplaceChars { character: '3', count: 2 }))));
            assert!(input.key(key('r'), 20, "\n").is_none());
            assert!(input.key(event_from_token("Esc"), 20, "\n").is_none());
            assert!(matches!(input.key(key(':'), 20, "\n"), Some(Action::Palette)));
        }
    }

    #[test]
    fn edusel_selecting_and_pure_navigation_dispatch() {
        let cases = [
            ("h", Motion::LineCharacter { direction: B, allow_end: false }, SelectionBehavior::Horizontal, 1),
            ("5 l", Motion::LineCharacter { direction: Fw, allow_end: false }, SelectionBehavior::Horizontal, 5),
            ("j", Line(Fw), SelectionBehavior::MoveFromActive, 1),
            ("2 k", Motion::LineStartRelative(B), SelectionBehavior::MoveFromActive, 2),
            ("Left", Character(B), SelectionBehavior::MoveFromActive, 1),
            ("Right", Character(Fw), SelectionBehavior::MoveFromActive, 1),
            ("g g", DocumentStart, SelectionBehavior::LineBoundary, 1),
            ("g e", DocumentEnd, SelectionBehavior::LineBoundary, 1),
            ("1 0 g g", Motion::GoToLine(9), SelectionBehavior::MoveFromActive, 1),
        ];
        for (sequence, motion, behavior, count) in cases {
            let mut input = Input::default();
            input.set_profile(Profile::EduSel);
            let mut action = None;
            for token in sequence.split_whitespace() {
                action = input.key(event_from_token(token), 20, "\n");
            }
            assert!(matches!(action, Some(Action::Command(Command::Move {
                motion: m, behavior: b, count: n,
            })) if (m, b, n) == (motion, behavior, count)), "{sequence}");
        }
    }

    #[test]
    fn edusel_absolute_line_range_consumes_only_its_selection_command() {
        let mut i = Input::default();
        i.set_profile(Profile::EduSel);
        for c in "25,40".chars() {
            assert!(i.key(key(c), 20, "\n").is_none());
        }
        assert_eq!(i.pending(), "25,40");
        assert!(matches!(i.key(key('x'), 20, "\n"),
            Some(Action::Command(Command::SelectLineRange { first: 25, last: 40 }))));
        assert!(i.pending().is_empty());

        for c in "100001,100003".chars() {
            assert!(i.key(key(c), 20, "\n").is_none());
        }
        assert!(matches!(i.key(key('x'), 20, "\n"),
            Some(Action::Command(Command::SelectLineRange { first: 100001, last: 100003 }))));
        for c in "40,25".chars() { assert!(i.key(key(c), 20, "\n").is_none()); }
        assert!(matches!(i.key(key('x'), 20, "\n"),
            Some(Action::Command(Command::SelectLineRange { first: 40, last: 25 }))));
        for invalid in ["25,", "25,0"] {
            for c in invalid.chars() { assert!(i.key(key(c), 20, "\n").is_none()); }
            assert!(matches!(i.key(key('x'), 20, "\n"), Some(Action::Notice(_))));
        }
        for c in "25,40".chars() { i.key(key(c), 20, "\n"); }
        assert!(matches!(i.key(key('d'), 20, "\n"), Some(Action::Notice(_))));
        for c in "25,".chars() { i.key(key(c), 20, "\n"); }
        assert!(i.key(event_from_token("Esc"), 20, "\n").is_none());
        assert!(matches!(i.key(key('x'), 20, "\n"),
            Some(Action::Command(Command::SelectLines { count: 1, .. }))));
        i.key(key('5'), 20, "\n");
        assert!(matches!(i.key(key('x'), 20, "\n"),
            Some(Action::Command(Command::SelectLines { count: 5, .. }))));
        i.key(key('f'), 20, "\n");
        assert!(matches!(i.key(key(','), 20, "\n"),
            Some(Action::Command(Command::Move { motion: Motion::Find { target: ',', .. }, .. }))));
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
    fn edusel_text_object_prefix_accepts_closing_bracket_and_esc_cancels() {
        let mut input = Input::default();
        input.set_profile(Profile::EduSel);
        assert!(input.key(key('m'), 20, "\n").is_none());
        assert!(input.key(key('i'), 20, "\n").is_none());
        assert!(matches!(input.key(key(')'), 20, "\n"),
            Some(Action::Command(Command::SelectObject {
                object: TextObject::Pair('(', ')'), around: false
            }))));
        assert!(input.key(key('m'), 20, "\n").is_none());
        assert!(input.key(key('a'), 20, "\n").is_none());
        assert!(input.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), 20, "\n").is_none());
        assert!(input.pending().is_empty());
        assert!(matches!(input.key(key('i'), 20, "\n"), Some(Action::Command(Command::BeforeSelection))));
        assert_eq!(input.mode, Mode::Insert);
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
                if matches!(binding.op, Op::SelectObject(_)) {
                    assert!(action.is_none() && input.object.is_some());
                    action = input.key(key('w'), 20, "\n");
                }
                if matches!(binding.op, Op::ReplaceChar) {
                    assert!(action.is_none() && input.replace.is_some());
                    action = input.key(key(':'), 20, "\n");
                }
                let ok = match (&binding.op, action) {
                    (Op::Search, Some(Action::Search))
                    | (Op::SearchAll, Some(Action::SearchAll))
                    | (Op::Save, Some(Action::Save))
                    | (Op::SaveAs, Some(Action::SaveAs))
                    | (Op::Close, Some(Action::Close))
                    | (Op::New, Some(Action::New))
                    | (Op::Palette, Some(Action::Palette))
                    | (Op::GoToLine, Some(Action::GoToLine)) => true,
                    (Op::SearchNext(a), Some(Action::SearchNext(b))) => *a == b,
                    (Op::Buffer(a), Some(Action::Buffer(b))) => *a == b,
                    (Op::Clipboard(a), Some(Action::Clipboard(b))) => *a == b,
                    (
                        Op::Move(_) | Op::Page(_) | Op::Find(..) | Op::SelectChar | Op::Visual,
                        Some(Action::Command(Command::Move { .. })),
                    ) => true,
                    (
                        Op::SelectLines(a),
                        Some(Action::Command(Command::SelectLines { direction: b, .. })),
                    ) => *a == b,
                    (Op::OpenLine(a), Some(Action::Command(Command::NewLine { placement: b, .. }))) => *a == b,
                    (Op::SelectAll, Some(Action::Command(Command::SelectAll)))
                    | (
                        Op::Cancel,
                        Some(Action::Command(
                            Command::CancelSelection | Command::CancelInclusiveSelection,
                        )),
                    )
                    | (Op::ReplaceChar, Some(Action::Command(Command::ReplaceChars { character: ':', .. })))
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
                    | (Op::ToggleComment, Some(Action::Command(Command::ToggleComment { .. })))
                    | (Op::Undo, Some(Action::Command(Command::Undo { .. })))
                    | (Op::Redo, Some(Action::Command(Command::Redo { .. })))
                    | (Op::JumpBack, Some(Action::Command(Command::JumpBack)))
                    | (Op::JumpForward, Some(Action::Command(Command::JumpForward))) => true,
                    (Op::SelectObject(a), Some(Action::Command(Command::SelectObject { around: b, .. }))) => *a == b,
                    _ => false,
                };
                assert!(ok, "binding {profile:?} {sequence}: {}", binding.desc);
            }
            eprintln!("{profile:?}: {} canonical bindings dispatched", keys.len());
        }
    }

    #[test]
    fn every_editable_operation_can_replace_its_physical_binding() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            for binding in BINDINGS.iter().filter(|b| Keymap::editable(profile, b)) {
                let mut original = Input::default();
                original.set_profile(profile);
                let mut custom = Input::default();
                custom.set_profile(profile);
                custom.keymap = Keymap::parse(&format!(
                    "[{}.normal]\n\"{}\"='F2'",
                    profile.name().to_ascii_lowercase(),
                    binding.id
                ))
                .unwrap();
                for count in [None, Some(5)] {
                    if count.is_some() && !binding.counted(profile) {
                        continue;
                    }
                    original.reset_sequence();
                    custom.reset_sequence();
                    let expected = original.replay_binding(binding.key(profile), count, 20, "\n");
                    let actual = custom.replay_binding("F2", count, 20, "\n");
                    assert_eq!(
                        format!("{actual:?}"),
                        format!("{expected:?}"),
                        "{profile:?} {} count {count:?}",
                        binding.id
                    );
                    assert_eq!(custom.pending(), original.pending());
                    assert_eq!(custom.mode, original.mode);
                    original.mode = Mode::Normal;
                    custom.mode = Mode::Normal;
                }
            }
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
        assert!(matches!(
            i.key(event('x'), 20, "\n"),
            Some(Action::Clipboard(ClipboardOp::Cut))
        ));
        assert!(
            i.key(
                KeyEvent::new_with_kind(
                    KeyCode::Char('x'),
                    KeyModifiers::CONTROL,
                    KeyEventKind::Repeat
                ),
                20,
                "\n"
            )
            .is_none()
        );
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
