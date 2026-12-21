//! Translate reported native keyboard and pointer events; no keymap here.
use edutor::interaction::events::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, ModifierKeyCode, MouseButton,
};
use winit::{
    event::{ElementState, MouseButton as NativeButton},
    keyboard::{Key, KeyLocation, ModifiersState, NamedKey},
};

pub(super) fn modifiers(state: ModifiersState) -> KeyModifiers {
    let mut result = KeyModifiers::NONE;
    for (pressed, flag) in [
        (state.shift_key(), KeyModifiers::SHIFT),
        (state.control_key(), KeyModifiers::CONTROL),
        (state.alt_key(), KeyModifiers::ALT),
        (state.super_key(), KeyModifiers::SUPER),
    ] {
        if pressed {
            result |= flag;
        }
    }
    result
}

fn code(key: &Key, location: KeyLocation) -> KeyCode {
    use NamedKey as N;
    match key {
        Key::Character(value) => {
            let mut chars = value.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) => KeyCode::Char(ch),
                _ => KeyCode::Other,
            }
        }
        Key::Named(named) => match named {
            N::Escape => KeyCode::Esc,
            N::Tab => KeyCode::Tab,
            N::Enter => KeyCode::Enter,
            N::Space => KeyCode::Char(' '),
            N::ArrowLeft => KeyCode::Left,
            N::ArrowRight => KeyCode::Right,
            N::ArrowUp => KeyCode::Up,
            N::ArrowDown => KeyCode::Down,
            N::Home => KeyCode::Home,
            N::End => KeyCode::End,
            N::PageUp => KeyCode::PageUp,
            N::PageDown => KeyCode::PageDown,
            N::Backspace => KeyCode::Backspace,
            N::Delete => KeyCode::Delete,
            N::Control => KeyCode::Modifier(match location {
                KeyLocation::Left => ModifierKeyCode::LeftControl,
                KeyLocation::Right => ModifierKeyCode::RightControl,
                _ => ModifierKeyCode::Other,
            }),
            N::Shift | N::Alt | N::AltGraph | N::Super | N::Meta => {
                KeyCode::Modifier(ModifierKeyCode::Other)
            }
            N::F1 => KeyCode::F(1),
            N::F2 => KeyCode::F(2),
            N::F3 => KeyCode::F(3),
            N::F4 => KeyCode::F(4),
            N::F5 => KeyCode::F(5),
            N::F6 => KeyCode::F(6),
            N::F7 => KeyCode::F(7),
            N::F8 => KeyCode::F(8),
            N::F9 => KeyCode::F(9),
            N::F10 => KeyCode::F(10),
            N::F11 => KeyCode::F(11),
            N::F12 => KeyCode::F(12),
            _ => KeyCode::Other,
        },
        _ => KeyCode::Other,
    }
}

pub(super) fn key(raw: &winit::event::KeyEvent, mods: KeyModifiers) -> Event {
    let kind = match (raw.state, raw.repeat) {
        (ElementState::Released, _) => KeyEventKind::Release,
        (ElementState::Pressed, true) => KeyEventKind::Repeat,
        (ElementState::Pressed, false) => KeyEventKind::Press,
    };
    // A native key can commit several Unicode scalars (e.g. dead key
    // followed by a character). Do not split it into editor shortcuts.
    if kind != KeyEventKind::Release
        && !mods.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER)
        && let Some(text) = &raw.text
        && text.chars().count() > 1
        && text.chars().all(|ch| !ch.is_control())
    {
        return Event::Text(text.to_string());
    }
    Event::Key(KeyEvent::new_with_kind(
        code(&raw.logical_key, raw.location),
        mods,
        kind,
    ))
}

pub(super) fn mouse(button: NativeButton) -> Option<MouseButton> {
    match button {
        NativeButton::Left => Some(MouseButton::Left),
        NativeButton::Right => Some(MouseButton::Right),
        NativeButton::Middle => Some(MouseButton::Middle),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_logical_keys_preserve_unicode_keypad_and_modifier_identity() {
        assert_eq!(
            code(&Key::Character("ą".into()), KeyLocation::Standard),
            KeyCode::Char('ą')
        );
        assert_eq!(
            code(&Key::Character("5".into()), KeyLocation::Numpad),
            KeyCode::Char('5')
        );
        assert_eq!(
            code(&Key::Named(NamedKey::ArrowUp), KeyLocation::Numpad),
            KeyCode::Up
        );
        assert_eq!(
            code(&Key::Named(NamedKey::Control), KeyLocation::Right),
            KeyCode::Modifier(ModifierKeyCode::RightControl)
        );
        assert_eq!(
            code(&Key::Named(NamedKey::F4), KeyLocation::Standard),
            KeyCode::F(4)
        );
        assert_eq!(
            modifiers(ModifiersState::SHIFT | ModifiersState::CONTROL),
            KeyModifiers::SHIFT | KeyModifiers::CONTROL
        );
    }
}
