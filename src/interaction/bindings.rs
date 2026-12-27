//! Default bindings and profile-specific semantics; no terminal dependencies.
use super::{Profile, clipboard::ClipboardOp};
use crate::commands::{Direction, LinePlacement, Motion, WordKind};
#[derive(Clone, Copy, Debug)]
pub enum Op {
    Move(Motion),
    JumpBack,
    JumpForward,
    SelectObject(bool), // true = around
    Page(Direction),
    SelectLines(Direction),
    SelectChar,
    SelectAll,
    ToggleComment,
    Cancel,
    InsertBefore,
    InsertAfter,
    InsertAt(Motion),
    Delete(Direction),
    DeleteEnd,
    DeleteLines,
    OpenLine(LinePlacement),
    Change,
    ReplaceChar,
    ChangeEnd,
    Undo,
    Redo,
    Visual,
    Find(Direction, bool),
    Search,
    SearchNext(Direction),
    SearchAll,
    Buffer(Direction),
    Save,
    SaveAs,
    Close,
    New,
    Palette,
    GoToLine,
    Count,
    Clipboard(ClipboardOp),
}
pub struct Binding {
    /// Stable interaction operation identifier, independent of the key.
    pub id: &'static str,
    pub group: &'static str,
    pub desc: &'static str,
    pub keys: [&'static str; 3],
    pub op: Op,
}
use Direction::{Backward as B, Forward as Fw};
impl Binding {
    pub fn description(&self, profile: Profile) -> &'static str {
        match self.op {
            Op::Clipboard(op) => op.description(),
            Op::Count => "Set count N: Ctrl+digits or Ctrl+u then digits",
            Op::Save => super::palette::description(super::palette::Id::Save, false),
            Op::SaveAs => super::palette::description(super::palette::Id::Save, true),
            Op::New => super::palette::description(super::palette::Id::New, false),
            Op::Close => super::palette::description(super::palette::Id::Close, false),
            Op::GoToLine => "Go to absolute line N (or count then Ctrl+g)",
            Op::SelectLines(Fw) if profile == Profile::EduSel => {
                "Select lines forward (N) or absolute range (N,M)"
            }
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
            Op::Move(Character(B)) if profile == Profile::Classic => "Move left one character",
            Op::Move(Character(Fw)) if profile == Profile::Classic => "Move right one character",
            Op::Move(Line(B)) if profile == Profile::Classic => "Move up one line",
            Op::Move(Line(Fw)) if profile == Profile::Classic => "Move down one line",
            Op::Move(DocumentStart) if profile == Profile::EduSel => "Select lines to beginning of document",
            Op::Move(DocumentStart) => "Go to first line",
            Op::Move(DocumentEnd) if profile == Profile::EduSel => "Select lines to end of document",
            Op::Move(DocumentEnd) => "Go to last line",
            Op::Move(Character(B)) if profile == Profile::EduSel => {
                "Move and select left 1 or N characters (e.g. 5h)"
            }
            Op::Move(Character(Fw)) if profile == Profile::EduSel => {
                "Move and select right 1 or N characters (e.g. 5l)"
            }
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
            Op::Buffer(Fw) => super::palette::description(super::palette::Id::Next, false),
            Op::Buffer(B) => super::palette::description(super::palette::Id::Previous, false),
            Op::Visual => "Select characters in Visual mode",
            Op::Cancel if profile != Profile::Classic => "Cancel selection / return to Normal",
            _ => self.base_description(profile),
        }
    }
    fn base_description(&self, profile: Profile) -> &'static str {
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
    ($id:literal,$g:literal,$d:expr,$c:literal,$h:literal,$v:literal,$op:expr) => {
        Binding {
            id: $id,
            group: $g,
            desc: $d,
            keys: [$c, $h, $v],
            op: $op,
        }
    };
}
pub static BINDINGS: &[Binding] = &[
    bind!(
        "edit.clipboard.copy",
        "Edit / Clipboard",
        ClipboardOp::Copy.description(),
        "Ctrl+c",
        "y",
        "y",
        Op::Clipboard(ClipboardOp::Copy)
    ),
    bind!(
        "edit.clipboard.cut",
        "Edit / Clipboard",
        ClipboardOp::Cut.description(),
        "Ctrl+x",
        "",
        "",
        Op::Clipboard(ClipboardOp::Cut)
    ),
    bind!(
        "edit.clipboard.system_replace",
        "Edit / Clipboard",
        ClipboardOp::SystemReplace.description(),
        "Ctrl+v",
        "",
        "",
        Op::Clipboard(ClipboardOp::SystemReplace)
    ),
    bind!(
        "edit.clipboard.system_after",
        "Edit / Clipboard",
        ClipboardOp::SystemAfter.description(),
        "",
        "Space p",
        "Space p",
        Op::Clipboard(ClipboardOp::SystemAfter)
    ),
    bind!(
        "edit.clipboard.system_before",
        "Edit / Clipboard",
        ClipboardOp::SystemBefore.description(),
        "",
        "Space P",
        "Space P",
        Op::Clipboard(ClipboardOp::SystemBefore)
    ),
    bind!(
        "edit.clipboard.internal_after",
        "Edit / Clipboard",
        ClipboardOp::InternalAfter.description(),
        "",
        "p",
        "p",
        Op::Clipboard(ClipboardOp::InternalAfter)
    ),
    bind!(
        "edit.clipboard.internal_before",
        "Edit / Clipboard",
        ClipboardOp::InternalBefore.description(),
        "",
        "P",
        "P",
        Op::Clipboard(ClipboardOp::InternalBefore)
    ),
    bind!(
        "edit.clipboard.history",
        "Edit / Clipboard",
        ClipboardOp::History.description(),
        "",
        "Space h",
        "Space h",
        Op::Clipboard(ClipboardOp::History)
    ),
    bind!(
        "input.count",
        "Navigate / Movement",
        "Enter count, then command (fallback)",
        "Ctrl+u",
        "",
        "",
        Op::Count
    ),
    bind!(
        "file.save",
        "File / Documents",
        "Save",
        "Ctrl+s",
        "",
        "",
        Op::Save
    ),
    bind!(
        "file.save_as",
        "File / Documents",
        "Save As",
        "Ctrl+Shift+s",
        "",
        "",
        Op::SaveAs
    ),
    bind!(
        "file.new",
        "File / Documents",
        "New document",
        "Ctrl+Shift+n",
        "",
        "",
        Op::New
    ),
    bind!(
        "file.close",
        "File / Documents",
        "Close document",
        "Ctrl+q",
        "",
        "",
        Op::Close
    ),
    bind!(
        "file.buffer.next",
        "File / Buffers",
        "Next buffer",
        "Ctrl+n",
        "g n",
        "",
        Op::Buffer(Fw)
    ),
    bind!(
        "file.buffer.previous",
        "File / Buffers",
        "Previous buffer",
        "Ctrl+p",
        "g p",
        "",
        Op::Buffer(B)
    ),
    bind!(
        "navigate.character.left",
        "Navigate / Movement",
        "Move left",
        "Left",
        "h",
        "h",
        Op::Move(Character(B))
    ),
    bind!(
        "navigate.line.down",
        "Navigate / Movement",
        "Move down a line",
        "Down",
        "j",
        "j",
        Op::Move(Line(Fw))
    ),
    bind!(
        "navigate.line.up",
        "Navigate / Movement",
        "Move up a line",
        "Up",
        "k",
        "k",
        Op::Move(Line(B))
    ),
    bind!(
        "navigate.character.right",
        "Navigate / Movement",
        "Move right",
        "Right",
        "l",
        "l",
        Op::Move(Character(Fw))
    ),
    bind!(
        "navigate.line.goto",
        "Navigate / Movement",
        "Go to line N: type N then Enter",
        "Ctrl+g",
        "",
        "",
        Op::GoToLine
    ),
    bind!(
        "navigate.line.start",
        "Navigate / Movement",
        "Go to line start",
        "Ctrl+e h",
        "g h",
        "0",
        Op::Move(LineStart)
    ),
    bind!(
        "navigate.line.end",
        "Navigate / Movement",
        "Go to line end",
        "Ctrl+e l",
        "g l",
        "$",
        Op::Move(LineEnd)
    ),
    bind!(
        "navigate.line.first_non_whitespace",
        "Navigate / Movement",
        "Go to first nonblank character",
        "Ctrl+e s",
        "g s",
        "^",
        Op::Move(FirstNonWhitespace)
    ),
    bind!(
        "navigate.document.start",
        "Navigate / Movement",
        "Go to first line",
        "Ctrl+Up",
        "g g",
        "g g",
        Op::Move(DocumentStart)
    ),
    bind!(
        "navigate.document.end",
        "Navigate / Movement",
        "Go to last line",
        "Ctrl+Down",
        "g e",
        "G",
        Op::Move(DocumentEnd)
    ),
    bind!(
        "navigate.jump.back",
        "Navigate / Movement",
        "Visit previous jump position",
        "",
        "g b",
        "",
        Op::JumpBack
    ),
    bind!(
        "navigate.jump.forward",
        "Navigate / Movement",
        "Visit next jump position",
        "",
        "g f",
        "",
        Op::JumpForward
    ),
    bind!(
        "navigate.page.up",
        "Navigate / Movement",
        "Scroll one page up",
        "PageUp",
        "PageUp",
        "Ctrl+b",
        Op::Page(B)
    ),
    bind!(
        "navigate.page.down",
        "Navigate / Movement",
        "Scroll one page down",
        "PageDown",
        "PageDown",
        "Ctrl+f",
        Op::Page(Fw)
    ),
    bind!(
        "navigate.word.next",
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
        "navigate.word.previous",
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
        "navigate.word.end",
        "Navigate / Movement",
        "Go to word end",
        "",
        "e",
        "",
        Op::Move(WordEnd(W))
    ),
    bind!(
        "navigate.broad_word.end",
        "Navigate / Movement",
        "Go to WORD end",
        "",
        "E",
        "",
        Op::Move(WordEnd(WW))
    ),
    bind!(
        "navigate.broad_word.next",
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
        "navigate.broad_word.previous",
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
        "navigate.find.forward",
        "Navigate / Movement",
        "Select through character forward",
        "",
        "f",
        "",
        Op::Find(Fw, true)
    ),
    bind!(
        "navigate.find.backward",
        "Navigate / Movement",
        "Select through character backward",
        "",
        "F",
        "",
        Op::Find(B, true)
    ),
    bind!(
        "navigate.find.until_forward",
        "Navigate / Movement",
        "Select before character forward",
        "",
        "t",
        "",
        Op::Find(Fw, false)
    ),
    bind!(
        "navigate.find.until_backward",
        "Navigate / Movement",
        "Select before character backward",
        "",
        "T",
        "",
        Op::Find(B, false)
    ),
    bind!(
        "navigate.selection.line_forward",
        "Navigate / Selection",
        "Select line(s) forward; repeat to extend",
        "Shift+Down",
        "x",
        "",
        Op::SelectLines(Fw)
    ),
    bind!(
        "navigate.selection.line_backward",
        "Navigate / Selection",
        "Select line(s) backward; repeat to extend",
        "Shift+Up",
        "X",
        "",
        Op::SelectLines(B)
    ),
    bind!(
        "navigate.selection.character",
        "Navigate / Selection",
        "Select character(s) forward; repeat to extend",
        "",
        "v",
        "",
        Op::SelectChar
    ),
    bind!(
        "navigate.selection.object_inside",
        "Navigate / Selection",
        "Select inside text object (then w/W or delimiter)",
        "",
        "m i",
        "",
        Op::SelectObject(false)
    ),
    bind!(
        "navigate.selection.object_around",
        "Navigate / Selection",
        "Select around text object (then w/W or delimiter)",
        "",
        "m a",
        "",
        Op::SelectObject(true)
    ),
    bind!(
        "navigate.selection.all",
        "Navigate / Selection",
        "Select all",
        "Ctrl+a",
        "%",
        "",
        Op::SelectAll
    ),
    bind!(
        "navigate.selection.cancel",
        "Navigate / Selection",
        "Cancel selection",
        "Esc",
        "Esc",
        "Esc",
        Op::Cancel
    ),
    bind!(
        "mode.visual",
        "Navigate / Selection",
        "Visual character selection",
        "",
        "",
        "v",
        Op::Visual
    ),
    bind!(
        "mode.insert.before",
        "Edit / Text",
        "Insert before cursor/selection (type text in Insert mode)",
        "",
        "i",
        "i",
        Op::InsertBefore
    ),
    bind!(
        "mode.insert.after",
        "Edit / Text",
        "Insert after cursor/selection (type text)",
        "",
        "a",
        "a",
        Op::InsertAfter
    ),
    bind!(
        "mode.insert.first_non_whitespace",
        "Edit / Text",
        "Insert at first nonblank character",
        "",
        "I",
        "I",
        Op::InsertAt(FirstNonWhitespace)
    ),
    bind!(
        "mode.insert.line_end",
        "Edit / Text",
        "Insert at line end",
        "",
        "A",
        "A",
        Op::InsertAt(LineEnd)
    ),
    bind!(
        "edit.text.delete_forward",
        "Edit / Text",
        "Delete character / selection",
        "Delete",
        "d",
        "x",
        Op::Delete(Fw)
    ),
    bind!(
        "edit.text.delete_backward",
        "Edit / Text",
        "Delete preceding character",
        "Backspace",
        "Backspace",
        "X",
        Op::Delete(B)
    ),
    bind!(
        "edit.text.delete_to_line_end",
        "Edit / Text",
        "Delete to line end",
        "",
        "D",
        "D",
        Op::DeleteEnd
    ),
    bind!(
        "edit.text.replace_character",
        "Edit / Text",
        "Replace character(s); type the replacement",
        "",
        "r",
        "r",
        Op::ReplaceChar
    ),
    bind!(
        "edit.text.change",
        "Edit / Text",
        "Change selection / character",
        "",
        "c",
        "s",
        Op::Change
    ),
    bind!(
        "edit.text.change_to_line_end",
        "Edit / Text",
        "Change to line end",
        "",
        "",
        "C",
        Op::ChangeEnd
    ),
    bind!(
        "edit.lines.open_below",
        "Edit / Lines",
        "Insert line below",
        "Ctrl+Enter",
        "o",
        "o",
        Op::OpenLine(LinePlacement::Below)
    ),
    bind!(
        "edit.lines.open_above",
        "Edit / Lines",
        "Insert line above",
        "Ctrl+Shift+Enter",
        "O",
        "O",
        Op::OpenLine(LinePlacement::Above)
    ),
    bind!(
        "edit.lines.comment",
        "Edit / Lines",
        "Toggle line comments",
        "",
        "Space c",
        "Space c",
        Op::ToggleComment
    ),
    bind!(
        "edit.lines.delete",
        "Edit / Lines",
        "Delete current or selected line(s)",
        "Ctrl+k",
        "",
        "d d",
        Op::DeleteLines
    ),
    bind!(
        "edit.history.undo",
        "Edit / History",
        "Undo",
        "Ctrl+z",
        "u",
        "u",
        Op::Undo
    ),
    bind!(
        "edit.history.redo",
        "Edit / History",
        "Redo",
        "Ctrl+y",
        "U",
        "Ctrl+r",
        Op::Redo
    ),
    bind!("search.open", "Navigate / Search", "Search text", "", "/", "", Op::Search),
    bind!("search.next", "Navigate / Search", "Select next search match", "", "n", "", Op::SearchNext(Fw)),
    bind!("search.previous", "Navigate / Search", "Select previous search match", "", "N", "", Op::SearchNext(B)),
    bind!("search.all", "Navigate / Search", "Select all search matches", "", "s", "", Op::SearchAll),
    bind!(
        "ui.palette",
        "Config / Editor",
        "Open command palette (type commands)",
        "Ctrl+:",
        ":",
        ":",
        Op::Palette
    ),
];

impl Binding {
    /// Semantic family used to order related search results.
    pub fn family(&self) -> super::Family {
        match self.op {
            Op::Save => super::palette::family(super::palette::Id::Save, false),
            Op::SaveAs => super::palette::family(super::palette::Id::Save, true),
            Op::InsertAfter => Some(("Insert", 0)),
            Op::InsertAt(LineEnd) => Some(("Insert", 1)),
            Op::InsertBefore => Some(("Insert", 2)),
            Op::InsertAt(FirstNonWhitespace) => Some(("Insert", 3)),
            _ => None,
        }
    }

    /// The current dispatcher consumes count for these operations.
    pub fn counted(&self, profile: Profile) -> bool {
        match self.op {
            Op::Move(Character(_) | Line(_)) => profile != Profile::Classic,
            Op::Move(Word { .. } | WordEnd(_))
            | Op::Page(_)
            | Op::SelectLines(_)
            | Op::SelectChar
            | Op::Find(..)
            | Op::ReplaceChar
            | Op::Delete(_)
            | Op::DeleteLines
            | Op::Undo
            | Op::Redo
            | Op::GoToLine => true,
            _ => false,
        }
    }

    pub fn key(&self, profile: Profile) -> &'static str {
        self.keys[profile.index()]
    }
}

/// Find the canonical interaction entry for a stable operation ID.
pub fn by_id(id: &str) -> Option<&'static Binding> {
    BINDINGS.iter().find(|binding| binding.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn stable_ids_and_default_key_sequences_are_unique() {
        let mut ids = BTreeSet::new();
        for binding in BINDINGS {
            assert!(ids.insert(binding.id), "duplicate ID {}", binding.id);
            assert!(std::ptr::eq(by_id(binding.id).unwrap(), binding));
        }
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let keys: Vec<_> = BINDINGS
                .iter()
                .map(|b| b.key(profile))
                .filter(|k| !k.is_empty())
                .collect();
            for (i, key) in keys.iter().enumerate() {
                for other in &keys[i + 1..] {
                    assert_ne!(key, other, "{profile:?}: duplicate {key}");
                    assert!(
                        !other.strip_prefix(key).is_some_and(|s| s.starts_with(' '))
                            && !key.strip_prefix(other).is_some_and(|s| s.starts_with(' ')),
                        "{profile:?}: prefix collision {key} / {other}"
                    );
                }
            }
        }
        assert_eq!(
            by_id("navigate.word.next").unwrap().key(Profile::EduSel),
            "w"
        );
        assert_eq!(
            by_id("navigate.word.next").unwrap().key(Profile::Classic),
            "Ctrl+Right"
        );
        assert_eq!(
            by_id("edit.history.undo").unwrap().key(Profile::Classic),
            "Ctrl+z"
        );
        assert_eq!(by_id("ui.palette").unwrap().key(Profile::Classic), "Ctrl+:");
    }

    #[test]
    fn shared_palette_bindings_keep_the_same_description_and_id() {
        use super::super::palette::{self, Id};
        for (id, args) in [
            (Id::Save, false),
            (Id::Save, true),
            (Id::New, false),
            (Id::Close, false),
            (Id::Next, false),
            (Id::Previous, false),
        ] {
            let binding = by_id(id.operation_id(args)).unwrap();
            assert_eq!(
                binding.description(Profile::Classic),
                palette::description(id, args)
            );
        }
    }
}
