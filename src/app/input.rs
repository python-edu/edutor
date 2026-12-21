//! Shared Help catalog projection and profile interpreter.
use crate::interaction::bindings::{BINDINGS, Op, by_id};
pub(super) use crate::interaction::input::{Action, Input, key_name};
use crate::interaction::keymap::Keymap;
pub(super) use crate::interaction::{Mode, Profile};

pub(super) fn palette_description(profile: Profile) -> &'static str {
    by_id("ui.palette").unwrap().description(profile)
}

pub(super) fn help(profile: Profile, keymap: &Keymap) -> Vec<super::help::Entry> {
    use super::help::{Entry, EntryId};
    let mut rows = Vec::new();
    for b in BINDINGS {
        let k = keymap.key(profile, b);
        if k.is_empty() || matches!(b.op, Op::Palette) {
            continue;
        }
        let desc = b.description(profile);
        let entry = Entry::new(desc, k, EntryId::Binding(b.id))
            .with_effective_description(keymap.description(profile, b))
            .with_group(b.group)
            .with_family(b.family());
        rows.push(entry);
    }
    if profile == Profile::Vim {
        rows.extend([
            Entry::new("Delete word on line", "dw", EntryId::Keys("d w")),
            Entry::new("Change line(s)", "cc", EntryId::Keys("c c")),
            Entry::new("Delete visual selection", "d (Visual)", EntryId::Visual("d")),
            Entry::new("Change visual selection", "c (Visual)", EntryId::Visual("c")),
        ]);
    }
    if profile == Profile::Classic {
        rows.extend([
            Entry::new(
                "Select characters left (extend selection)",
                "Shift+Left",
                EntryId::Keys("Shift+Left"),
            ),
            Entry::new(
                "Select characters right (extend selection)",
                "Shift+Right",
                EntryId::Keys("Shift+Right"),
            ),
        ]);
    }
    rows
}
