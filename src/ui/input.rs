//! Provisional Classic keymap. Command IDs and editing remain in the core.
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use edutor::commands::{Command, Direction, Motion, SelectionBehavior, WordKind};

pub(crate) enum Action {
    Command(Command),
    Quit,
    Help,
    Save,
    SaveAs,
}

pub(crate) fn key(event: KeyEvent, page: usize, newline: &str) -> Option<Action> {
    if !matches!(event.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
        return None;
    }
    use Direction::{Backward, Forward};
    use KeyCode::*;
    let ctrl = event.modifiers.contains(KeyModifiers::CONTROL)
        && !event.modifiers.contains(KeyModifiers::ALT);
    let shift = event.modifiers.contains(KeyModifiers::SHIFT);
    let behavior = if shift {
        SelectionBehavior::Extend
    } else {
        SelectionBehavior::Move
    };
    let motion = |motion, count| Command::Move {
        motion,
        behavior,
        count,
    };
    let insert = |text: String| Command::InsertText { text, group: None };
    let delete = |direction| Command::Delete {
        direction,
        count: 1,
        group: None,
    };

    let command = match event.code {
        Char('q' | 'Q') if ctrl => {
            return (event.kind == KeyEventKind::Press).then_some(Action::Quit);
        }
        Char('s' | 'S') if ctrl => {
            return (event.kind == KeyEventKind::Press).then_some(if shift {
                Action::SaveAs
            } else {
                Action::Save
            });
        }
        // Temporary fallback in legacy terminals that cannot encode Ctrl+Shift+S.
        F(2) => return (event.kind == KeyEventKind::Press).then_some(Action::SaveAs),
        F(1) => return (event.kind == KeyEventKind::Press).then_some(Action::Help),
        Char('a' | 'A') if ctrl => Command::SelectAll,
        Char('z' | 'Z') if ctrl && !shift => Command::Undo { count: 1 },
        Char('z' | 'Z' | 'y' | 'Y') if ctrl => Command::Redo { count: 1 },
        Left if ctrl => motion(
            Motion::Word {
                kind: WordKind::Word,
                direction: Backward,
            },
            1,
        ),
        Right if ctrl => motion(
            Motion::Word {
                kind: WordKind::Word,
                direction: Forward,
            },
            1,
        ),
        Left => motion(Motion::Character(Backward), 1),
        Right => motion(Motion::Character(Forward), 1),
        Up => motion(Motion::Line(Backward), 1),
        Down => motion(Motion::Line(Forward), 1),
        Home => motion(
            if ctrl {
                Motion::DocumentStart
            } else {
                Motion::LineStart
            },
            1,
        ),
        End => motion(
            if ctrl {
                Motion::DocumentEnd
            } else {
                Motion::LineEnd
            },
            1,
        ),
        PageUp => motion(
            Motion::Line(Backward),
            page.max(1).min(u32::MAX as usize) as u32,
        ),
        PageDown => motion(
            Motion::Line(Forward),
            page.max(1).min(u32::MAX as usize) as u32,
        ),
        Esc => Command::CancelSelection,
        Backspace if !ctrl => delete(Backward),
        Delete if !ctrl => delete(Forward),
        Enter if !ctrl => insert(newline.to_owned()),
        Tab if !ctrl && !shift => insert("\t".into()),
        Char(c) if !ctrl && !c.is_control() => insert(c.to_string()),
        _ => return None,
    };
    Some(Action::Command(command))
}

pub(crate) fn paste(text: String) -> Action {
    Action::Command(Command::InsertText { text, group: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classic_keys_use_shared_commands() {
        let Action::Command(cmd) =
            key(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT), 10, "\n").unwrap()
        else {
            panic!()
        };
        assert!(matches!(
            cmd,
            Command::Move {
                motion: Motion::Character(Direction::Forward),
                behavior: SelectionBehavior::Extend,
                count: 1
            }
        ));
        let Action::Command(cmd) = key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            10,
            "\r\n",
        )
        .unwrap() else {
            panic!()
        };
        assert!(matches!(cmd, Command::InsertText { text, .. } if text == "\r\n"));
        assert!(matches!(
            key(
                KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL),
                10,
                "\n"
            ),
            Some(Action::Quit)
        ));
    }
}
