//! Generate one editable practice document from the active profile and keymap.
use crate::interaction::{
    Profile, bindings::by_id, keymap::Keymap, palette,
};

const TEMPLATE: &str = include_str!("../../runtime/tutorial/tutorial.txt");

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

fn value(profile: Profile, keymap: &Keymap, id: &str) -> String {
    use palette::Id;
    match id {
        "profile" => profile.name().to_owned(),
        "tutorial" => invocation(profile, keymap, Id::Tutorial, false),
        "open" => invocation(profile, keymap, Id::Open, true),
        "new" => file_action(profile, keymap, Id::New, false),
        "save" => file_action(profile, keymap, Id::Save, false),
        "history" => file_action(profile, keymap, Id::History, false),
        "next" => file_action(profile, keymap, Id::Next, false),
        "previous" => file_action(profile, keymap, Id::Previous, false),
        // Vim's Visual delete is part of the protected operator grammar.
        "delete_visual" if profile == Profile::Vim => "d".into(),
        id => binding(profile, keymap, id)
            .unwrap_or_else(|| panic!("tutorial: {id} is not bound in {}", profile.name())),
    }
}

/// A single source contains common rows and only the profile-specific
/// differences. The selector and column separator are never editable text.
fn active_line(profile: Profile, line: &str) -> Option<&str> {
    let Some(tagged) = line.strip_prefix('@') else { return Some(line); };
    let (selector, content) = tagged.split_once(' ').expect("tutorial profile selector");
    let active = match selector {
        "classic" => profile == Profile::Classic,
        "edusel" => profile == Profile::EduSel,
        "vim" => profile == Profile::Vim,
        "modal" => profile != Profile::Classic,
        "nonvim" => profile != Profile::Vim,
        "nonedusel" => profile != Profile::EduSel,
        _ => panic!("unknown tutorial profile selector: {selector}"),
    };
    active.then_some(content)
}

fn expand(profile: Profile, keymap: &Keymap, mut rest: &str) -> String {
    let mut result = String::new();
    while let Some((before, after)) = rest.split_once("{{") {
        result.push_str(before);
        let (id, tail) = after.split_once("}}").expect("closed tutorial placeholder");
        result.push_str(&value(profile, keymap, id));
        rest = tail;
    }
    result.push_str(rest);
    result
}

pub(super) fn render(profile: Profile, keymap: &Keymap) -> String {
    use unicode_width::UnicodeWidthStr;

    let rows: Vec<_> = TEMPLATE.lines()
        .filter_map(|line| active_line(profile, line))
        .map(|line| {
            let (left, right) = line.split_once('|').expect("tutorial columns");
            (expand(profile, keymap, left), expand(profile, keymap, right))
        })
        .collect();
    // The shortcut column is stable within a copy. Custom chords may make
    // it wider, but never collide with instructions or practice content.
    let width = rows.iter().map(|(key, _)| UnicodeWidthStr::width(key.as_str()) + 3)
        .max().unwrap_or(0).max(24);
    let mut result = String::new();
    for (key, instruction) in rows {
        if !key.is_empty() || !instruction.is_empty() {
            result.push_str(&key);
            result.push_str(&" ".repeat(width - UnicodeWidthStr::width(key.as_str())));
            result.push_str(&instruction);
        }
        result.push('\n');
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn step_columns_are_aligned_with_effective_profile_keys() {
        use unicode_width::UnicodeWidthStr;
        let map = Keymap::default();
        for (profile, key) in [
            (Profile::Classic, "Ctrl+Right"),
            (Profile::EduSel, "w"),
            (Profile::Vim, "v"),
        ] {
            let text = render(profile, &map);
            let heading = text.lines().find(|line| line.contains("STEP-BY-STEP PRACTICE")).unwrap();
            let column = UnicodeWidthStr::width(&heading[..heading.find("STEP-BY-STEP").unwrap()]);
            assert!(column >= 24);
            let practice = text.lines().find(|line| line.contains("A small garden")).unwrap();
            assert_eq!(UnicodeWidthStr::width(&practice[..practice.find("A small").unwrap()]), column);
            let instruction = if profile == Profile::Vim {
                "Enter characterwise Visual mode."
            } else {
                "Select small and the following space."
            };
            let step = text.lines().find(|line| line.contains(instruction)).unwrap();
            let left = &step[..step.find(instruction).unwrap()];
            assert_eq!(left.trim(), key);
            assert_eq!(UnicodeWidthStr::width(left), column);
        }
        let custom = Keymap::parse("[edusel.normal]\n\"navigate.word.next\" = \"z z\"\n").unwrap();
        let text = render(Profile::EduSel, &custom);
        let step = text.lines().find(|line| line.contains("Select small and the following space.")).unwrap();
        assert_eq!(step[..step.find("Select small").unwrap()].trim(), "zz");
    }

    #[test]
    fn one_template_uses_effective_profile_bindings() {
        let map = Keymap::default();
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let text = render(profile, &map);
            assert!(text.contains(&format!("Profile: {}", profile.name())));
            assert!(text.contains("I readd every day."));
            assert!(text.contains("pear apple pear"));
            assert!(!text.contains("{{"));
        }
        let custom = Keymap::parse("[edusel.normal]\n\"ui.palette\" = \";\"\n").unwrap();
        assert!(render(Profile::EduSel, &custom).contains("; tutorial Enter"));
    }
}
