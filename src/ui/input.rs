//! Terminal event conversion and Help catalog projection. The profile
//! interpreter lives in the library and is shared by all future hosts.
use crossterm::event as terminal;
use edutor::interaction::bindings::{BINDINGS, Op, by_id};
use edutor::interaction::events::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, ModifierKeyCode};
pub(super) use edutor::interaction::input::{Action, Input};
use edutor::interaction::keymap::Keymap;
pub(super) use edutor::interaction::{Mode, Profile};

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
    let mut modifiers = KeyModifiers::NONE;
    for (from, to) in [
        (terminal::KeyModifiers::SHIFT, KeyModifiers::SHIFT),
        (terminal::KeyModifiers::CONTROL, KeyModifiers::CONTROL),
        (terminal::KeyModifiers::ALT, KeyModifiers::ALT),
        (terminal::KeyModifiers::SUPER, KeyModifiers::SUPER),
        (terminal::KeyModifiers::HYPER, KeyModifiers::HYPER),
        (terminal::KeyModifiers::META, KeyModifiers::META),
    ] {
        if key.modifiers.contains(from) {
            modifiers |= to;
        }
    }
    KeyEvent::new_with_kind(code, modifiers, kind)
}

pub(super) fn key_name(event: terminal::KeyEvent) -> Option<String> {
    edutor::interaction::input::key_name(normalized(event))
}

pub(super) fn palette_description(profile: Profile) -> &'static str {
    by_id("ui.palette").unwrap().description(profile)
}

pub(super) fn help(profile: Profile, keymap: &Keymap) -> Vec<super::help::Entry> {
    use super::help::{Entry, Run};
    let mut rows = Vec::new();
    for b in BINDINGS {
        let k = keymap.key(profile, b);
        if k.is_empty() || matches!(b.op, Op::Palette) {
            continue;
        }
        let desc = b.description(profile);
        let entry = Entry::new(desc, k, Run::Binding(b.id))
            .with_effective_description(keymap.description(profile, b))
            .with_group(b.group)
            .with_family(b.family());
        let counted = b.counted(profile);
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
}
