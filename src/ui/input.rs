//! Terminal event conversion. All application interactions use logical events.
use crossterm::event as terminal;
use edutor::interaction::events::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, ModifierKeyCode, MouseButton, MouseEvent,
    MouseEventKind,
};

/// Convert once at the host boundary; never pass a terminal event into
/// the profile interpreter. Crossterm has already decoded the protocol,
/// including its Kitty numeric-keypad aliases and alternate key glyphs.
pub(super) fn normalized(key: terminal::KeyEvent) -> KeyEvent {
    use terminal::KeyCode as Code;
    let code = match key.code {
        Code::Char(c) => KeyCode::Char(c),
        Code::F(n) => KeyCode::F(n),
        Code::Esc => KeyCode::Esc,
        Code::Tab => KeyCode::Tab,
        Code::BackTab => KeyCode::BackTab,
        Code::Enter => KeyCode::Enter,
        Code::Left => KeyCode::Left,
        Code::Right => KeyCode::Right,
        Code::Up => KeyCode::Up,
        Code::Down => KeyCode::Down,
        Code::Home => KeyCode::Home,
        Code::End => KeyCode::End,
        Code::PageUp => KeyCode::PageUp,
        Code::PageDown => KeyCode::PageDown,
        Code::Backspace => KeyCode::Backspace,
        Code::Delete => KeyCode::Delete,
        Code::Modifier(m) => KeyCode::Modifier(match m {
            terminal::ModifierKeyCode::LeftControl => ModifierKeyCode::LeftControl,
            terminal::ModifierKeyCode::RightControl => ModifierKeyCode::RightControl,
            _ => ModifierKeyCode::Other,
        }),
        _ => KeyCode::Other,
    };
    let kind = match key.kind {
        terminal::KeyEventKind::Press => KeyEventKind::Press,
        terminal::KeyEventKind::Repeat => KeyEventKind::Repeat,
        terminal::KeyEventKind::Release => KeyEventKind::Release,
    };
    KeyEvent::new_with_kind(code, normalized_modifiers(key.modifiers), kind)
}

fn normalized_modifiers(raw: terminal::KeyModifiers) -> KeyModifiers {
    let mut modifiers = KeyModifiers::NONE;
    for (from, to) in [
        (terminal::KeyModifiers::SHIFT, KeyModifiers::SHIFT),
        (terminal::KeyModifiers::CONTROL, KeyModifiers::CONTROL),
        (terminal::KeyModifiers::ALT, KeyModifiers::ALT),
        (terminal::KeyModifiers::SUPER, KeyModifiers::SUPER),
        (terminal::KeyModifiers::HYPER, KeyModifiers::HYPER),
        (terminal::KeyModifiers::META, KeyModifiers::META),
    ] {
        if raw.contains(from) {
            modifiers |= to;
        }
    }
    modifiers
}

fn mouse_button(button: terminal::MouseButton) -> MouseButton {
    match button {
        terminal::MouseButton::Left => MouseButton::Left,
        terminal::MouseButton::Right => MouseButton::Right,
        terminal::MouseButton::Middle => MouseButton::Middle,
    }
}

pub(super) fn normalized_event(event: terminal::Event) -> Event {
    use terminal::MouseEventKind as Kind;
    match event {
        terminal::Event::Key(key) => Event::Key(normalized(key)),
        terminal::Event::Mouse(mouse) => Event::Mouse(MouseEvent {
            kind: match mouse.kind {
                Kind::Down(button) => MouseEventKind::Down(mouse_button(button)),
                Kind::Up(button) => MouseEventKind::Up(mouse_button(button)),
                Kind::Drag(button) => MouseEventKind::Drag(mouse_button(button)),
                Kind::Moved => MouseEventKind::Moved,
                Kind::ScrollUp => MouseEventKind::ScrollUp,
                Kind::ScrollDown => MouseEventKind::ScrollDown,
                Kind::ScrollLeft => MouseEventKind::ScrollLeft,
                Kind::ScrollRight => MouseEventKind::ScrollRight,
            },
            column: usize::from(mouse.column),
            row: usize::from(mouse.row),
            modifiers: normalized_modifiers(mouse.modifiers),
        }),
        terminal::Event::Paste(text) => Event::Paste(text),
        terminal::Event::Resize(width, height) => {
            Event::Resize(usize::from(width), usize::from(height))
        }
        terminal::Event::FocusGained => Event::FocusGained,
        terminal::Event::FocusLost => Event::FocusLost,
    }
}

/// Preserve what the terminal actually reported, including unsupported
/// key codes. This is used only while the explicit key diagnostic is open.
pub(super) fn key_description(event: &terminal::Event) -> Option<String> {
    match event {
        terminal::Event::Key(key) => Some(format!(
            "{:?}: {:?} {:?}",
            key.kind, key.code, key.modifiers
        )),
        _ => None,
    }
}

#[cfg(test)]
fn key_name(event: terminal::KeyEvent) -> Option<String> {
    edutor::interaction::input::key_name(normalized(event))
}

#[cfg(test)]
mod tests {
    use super::*;
    use terminal::{KeyCode as Code, KeyEvent as Raw, KeyEventKind as Kind, KeyModifiers as Mods};

    #[test]
    fn terminal_adapter_preserves_keys_modifiers_and_event_kind() {
        for kind in [Kind::Press, Kind::Repeat, Kind::Release] {
            let event = normalized(Raw::new_with_kind(
                Code::Char('ą'),
                Mods::CONTROL | Mods::ALT,
                kind,
            ));
            assert_eq!(event.code, KeyCode::Char('ą'));
            assert_eq!(event.modifiers, KeyModifiers::CONTROL | KeyModifiers::ALT);
            assert_eq!(
                event.kind,
                match kind {
                    Kind::Press => KeyEventKind::Press,
                    Kind::Repeat => KeyEventKind::Repeat,
                    Kind::Release => KeyEventKind::Release,
                }
            );
            assert_eq!(edutor::interaction::input::key_name(event), None);
        }
        let ctrl = normalized(Raw::new_with_kind(
            Code::Modifier(terminal::ModifierKeyCode::LeftControl),
            Mods::CONTROL,
            Kind::Release,
        ));
        assert_eq!(ctrl.code, KeyCode::Modifier(ModifierKeyCode::LeftControl));
        assert_eq!(ctrl.kind, KeyEventKind::Release);
        // Legacy and enhanced shifted glyph forms resolve to one command.
        for raw in [
            Raw::new(Code::Char(':'), Mods::CONTROL),
            Raw::new(Code::Char(';'), Mods::CONTROL | Mods::SHIFT),
            Raw::new(Code::Char(':'), Mods::CONTROL | Mods::SHIFT),
        ] {
            assert_eq!(key_name(raw).as_deref(), Some("Ctrl+:"));
        }
        for raw in [
            Raw::new(Code::Char('s'), Mods::CONTROL | Mods::SHIFT),
            Raw::new(Code::Char('S'), Mods::CONTROL),
        ] {
            assert_eq!(key_name(raw).as_deref(), Some("Ctrl+Shift+s"));
        }
        assert_eq!(
            normalized(Raw::new(Code::F(4), Mods::NONE)).code,
            KeyCode::F(4)
        );
        assert_eq!(
            normalized(Raw::new(Code::Insert, Mods::NONE)).code,
            KeyCode::Other
        );
    }

    #[test]
    fn terminal_adapter_translates_pointer_paste_resize_focus_and_backtab() {
        assert_eq!(
            normalized_event(terminal::Event::Mouse(terminal::MouseEvent {
                kind: terminal::MouseEventKind::Drag(terminal::MouseButton::Left),
                column: 42,
                row: 7,
                modifiers: Mods::SHIFT | Mods::CONTROL,
            })),
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Drag(MouseButton::Left),
                column: 42,
                row: 7,
                modifiers: KeyModifiers::SHIFT | KeyModifiers::CONTROL,
            })
        );
        let paste = terminal::Event::Paste("ą".into());
        assert!(key_description(&paste).is_none());
        assert_eq!(normalized_event(paste), Event::Paste("ą".into()));
        assert_eq!(
            normalized_event(terminal::Event::Resize(80, 24)),
            Event::Resize(80, 24)
        );
        assert_eq!(
            normalized_event(terminal::Event::FocusGained),
            Event::FocusGained
        );
        assert_eq!(
            normalized_event(terminal::Event::FocusLost),
            Event::FocusLost
        );
        assert_eq!(
            normalized_event(terminal::Event::Key(Raw::new(Code::BackTab, Mods::SHIFT))),
            Event::Key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT))
        );
    }
}
