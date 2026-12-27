//! Bundled plain-text tutorial and effective shortcuts for the start screen.
use crate::interaction::{
    Profile, bindings::by_id, keymap::Keymap, palette,
};

pub(super) const TEXT: &str = include_str!("../../runtime/tutorial/tutorial.txt");
// The one-time import must supply the upstream license and provenance as
// well as the text. Do not silently build an incomplete licensed resource.
const _: &[u8] = include_bytes!("../../runtime/tutorial/LICENSE");
const _: &[u8] = include_bytes!("../../runtime/tutorial/UPSTREAM.txt");

pub(super) fn binding(profile: Profile, keymap: &Keymap, id: &str) -> Option<String> {
    let key = keymap.key(profile, by_id(id)?);
    if key.is_empty() {
        None
    } else {
        Some(super::search_list::compact(key))
    }
}

/// Show the real effective palette chord, not a hard-coded modal colon.
pub(super) fn invocation(profile: Profile, keymap: &Keymap, id: palette::Id, argument: bool) -> String {
    let key = binding(profile, keymap, "ui.palette").expect("palette binding");
    let separator = if key == ":" { "" } else { " " };
    format!("{key}{separator}{} {}", palette::name(id), if argument { "Tab" } else { "Enter" })
}

pub(super) fn file_action(profile: Profile, keymap: &Keymap, id: palette::Id, argument: bool) -> String {
    binding(profile, keymap, id.operation_id(argument))
        .unwrap_or_else(|| invocation(profile, keymap, id, argument))
}
