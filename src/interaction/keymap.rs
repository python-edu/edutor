//! Effective shortcuts, independent of the terminal and editor host.
use super::{
    Profile,
    bindings::{BINDINGS, Binding, Op, by_id},
};
use std::{borrow::Cow, collections::BTreeMap};

const PROFILES: [Profile; 3] = [Profile::Classic, Profile::EduSel, Profile::Vim];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keymap {
    overrides: [BTreeMap<&'static str, String>; 3],
}

impl Keymap {
    pub fn key(&self, profile: Profile, binding: &Binding) -> &str {
        self.overrides[profile.index()]
            .get(binding.id)
            .map(String::as_str)
            .unwrap_or(binding.key(profile))
    }

    pub fn description(&self, profile: Profile, binding: &Binding) -> Cow<'static, str> {
        let description = binding.description(profile);
        let default = binding.key(profile);
        let effective = self.key(profile, binding);
        if default == effective {
            return Cow::Borrowed(description);
        }
        let compact = |key: &str| {
            if key.split_whitespace().all(|s| s.chars().count() == 1) {
                key.split_whitespace().collect::<String>()
            } else {
                key.to_owned()
            }
        };
        if description.contains("(e.g. ") || description.contains("count then Ctrl+g") {
            Cow::Owned(
                description
                    .replace(
                        &format!("5{}", compact(default)),
                        &format!("5{}", compact(effective)),
                    )
                    .replace(
                        "count then Ctrl+g",
                        &format!("count then {}", compact(effective)),
                    ),
            )
        } else {
            Cow::Borrowed(description)
        }
    }

    pub fn binding(&self, profile: Profile, sequence: &str) -> Option<&'static Binding> {
        BINDINGS
            .iter()
            .find(|b| self.key(profile, b) == sequence && !sequence.is_empty())
    }

    pub fn has_prefix(&self, profile: Profile, sequence: &str) -> bool {
        BINDINGS.iter().any(|b| {
            self.key(profile, b)
                .strip_prefix(sequence)
                .is_some_and(|rest| rest.starts_with(' '))
        })
    }

    // Ordinary editing keys and context grammar are not interchangeable
    // normal-mode operations. Keep them protected until independently mapped.
    pub fn editable(profile: Profile, binding: &Binding) -> bool {
        let key = binding.key(profile);
        !key.is_empty()
            && !matches!(binding.op, Op::Count | Op::Cancel)
            && !matches!(
                key,
                "Ctrl+x"
                    | "Left"
                    | "Right"
                    | "Up"
                    | "Down"
                    | "Backspace"
                    | "Delete"
                    | "PageUp"
                    | "PageDown"
            )
            && !(profile == Profile::Vim && matches!(key, "d d" | "w"))
    }

    pub fn parse(source: &str) -> Result<Self, String> {
        let table: toml::Table = source.parse::<toml::Table>().map_err(|e| e.to_string())?;
        let mut keymap = Self::default();
        for (profile_name, contexts) in table {
            let profile = PROFILES
                .into_iter()
                .find(|p| p.name().eq_ignore_ascii_case(&profile_name))
                .filter(|p| p.name().to_ascii_lowercase() == profile_name)
                .ok_or_else(|| format!("Unknown profile: {profile_name}"))?;
            let contexts = contexts
                .as_table()
                .ok_or_else(|| format!("{profile_name}: expected a table"))?;
            for (context, entries) in contexts {
                if context != "normal" {
                    return Err(format!(
                        "{profile_name}.{context}: only normal context is configurable yet"
                    ));
                }
                let entries = entries
                    .as_table()
                    .ok_or_else(|| format!("{profile_name}.{context}: expected a table"))?;
                for (id, value) in entries {
                    let b = by_id(id).ok_or_else(|| format!("Unknown operation: {id}"))?;
                    let raw = value
                        .as_str()
                        .ok_or_else(|| format!("{id}: expected a shortcut string"))?;
                    // Explicit default assignments are harmless even for protected operations.
                    if raw == b.key(profile) && !raw.is_empty() {
                        continue;
                    }
                    if !Self::editable(profile, b) {
                        return Err(format!(
                            "{profile_name}: {id} is not configurable in this context"
                        ));
                    }
                    let canonical = normalize(profile, raw).map_err(|e| format!("{id}: {e}"))?;
                    if canonical != b.key(profile) {
                        keymap.overrides[profile.index()].insert(b.id, canonical);
                    }
                }
            }
        }
        // Validate the final map, not assignments in TOML order. Swaps work.
        for profile in PROFILES {
            for (i, a) in BINDINGS.iter().enumerate() {
                let key = keymap.key(profile, a);
                if key.is_empty() {
                    continue;
                }
                for b in &BINDINGS[i + 1..] {
                    let other = keymap.key(profile, b);
                    if !other.is_empty()
                        && (key == other
                            || key.strip_prefix(other).is_some_and(|r| r.starts_with(' '))
                            || other.strip_prefix(key).is_some_and(|r| r.starts_with(' ')))
                    {
                        return Err(format!(
                            "{}: shortcut/prefix collision {key} ({}) / {other} ({})",
                            profile.name(),
                            a.id,
                            b.id
                        ));
                    }
                }
            }
        }
        Ok(keymap)
    }

    pub fn template() -> String {
        let mut text = String::from(
            "# Edutor keymaps — uncomment an assignment to replace its default.\n# Space separates keys; uppercase modal letters are distinct.\n# Standard typing, count grammar, Esc, F1/F4 and Vim operators remain protected.\n# Changes are validated together; invalid edits retain the last valid map.\n",
        );
        for profile in PROFILES {
            text.push_str(&format!(
                "\n[{}.normal]\n",
                profile.name().to_ascii_lowercase()
            ));
            for b in BINDINGS.iter().filter(|b| Self::editable(profile, b)) {
                text.push_str(&format!(
                    "# {}\n# \"{}\" = \"{}\"\n",
                    b.description(profile),
                    b.id,
                    b.key(profile)
                ));
            }
        }
        text
    }
}

fn normalize(profile: Profile, raw: &str) -> Result<String, String> {
    let bad = || format!("unsupported or reserved shortcut: {raw}");
    let tokens: Vec<_> = raw.split_whitespace().collect();
    if tokens.is_empty() || tokens.len() > 4 {
        return Err(bad());
    }
    let mut result = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let lower = token.to_ascii_lowercase();
        let normalized = if let Some(rest) = lower.strip_prefix("ctrl+") {
            let (shift, key) = rest
                .strip_prefix("shift+")
                .map_or((false, rest), |s| (true, s));
            if key.len() == 1
                && key.as_bytes()[0].is_ascii_alphabetic()
                && !matches!(key, "h" | "i" | "j" | "m")
                && !(profile == Profile::Classic && !shift && key == "x")
            {
                format!("Ctrl+{}{key}", if shift { "Shift+" } else { "" })
            } else if key == ":" && !shift {
                "Ctrl+:".into()
            } else if profile == Profile::Classic && tokens.len() == 1 && key == "enter" {
                format!("Ctrl+{}Enter", if shift { "Shift+" } else { "" })
            } else if profile == Profile::Classic
                && !shift
                && tokens.len() == 1
                && matches!(key, "left" | "right" | "up" | "down")
            {
                format!("Ctrl+{}{}", key[..1].to_ascii_uppercase(), &key[1..])
            } else {
                return Err(bad());
            }
        } else if profile == Profile::Classic
            && tokens.len() == 1
            && matches!(lower.as_str(), "shift+up" | "shift+down")
        {
            if lower.ends_with("up") {
                "Shift+Up".into()
            } else {
                "Shift+Down".into()
            }
        } else if lower == "space" && profile != Profile::Classic && i == 0 {
            "Space".into()
        } else if let Some(n) = lower
            .strip_prefix('f')
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|n| (2..=12).contains(n) && *n != 4)
        {
            format!("F{n}")
        } else if token.len() == 1 && token.as_bytes()[0].is_ascii_graphic() {
            if (i == 0 && profile == Profile::Classic)
                || token.as_bytes()[0].is_ascii_digit()
                || (i == 0 && profile == Profile::Vim && matches!(*token, "c" | "d"))
            {
                return Err(bad());
            }
            (*token).to_owned()
        } else {
            return Err(bad());
        };
        // Ctrl held on a Classic continuation is normalized by the dispatcher.
        // Require ordinary continuation tokens, so every accepted chord is reachable.
        if i > 0 && normalized.len() > 1 {
            return Err(bad());
        }
        result.push(normalized);
    }
    Ok(result.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overrides_replace_and_swaps_validate_as_a_whole() {
        let m = Keymap::parse("[classic.normal]\n\"file.save\"='ctrl+q'\n\"file.close\"='Ctrl+s'\n[edusel.normal]\n\"navigate.word.next\"='z z'").unwrap();
        assert_eq!(
            m.binding(Profile::Classic, "Ctrl+q").unwrap().id,
            "file.save"
        );
        assert_eq!(
            m.binding(Profile::Classic, "Ctrl+s").unwrap().id,
            "file.close"
        );
        assert!(m.binding(Profile::EduSel, "w").is_none());
        assert!(m.has_prefix(Profile::EduSel, "z"));
        assert_eq!(
            m.binding(Profile::EduSel, "z z").unwrap().id,
            "navigate.word.next"
        );
        assert_eq!(
            m.binding(Profile::Vim, "w").unwrap().id,
            "navigate.word.next"
        );
    }
    #[test]
    fn rejects_invalid_and_ambiguous_maps() {
        for text in [
            "[classic.normal]\n\"file.save\"='CTRL+Q'",
            "[classic.normal]\n\"file.save\"='a'",
            "[classic.normal]\n\"file.save\"='Ctrl+e'",
            "[classic.normal]\n\"file.save\"='Ctrl+e h q'",
            "[classic.normal]\n\"file.save\"='F1'",
            "[classic.normal]\n\"file.save\"='Ctrl+i'",
            "[edusel.normal]\n\"navigate.word.next\"='gg' ",
            "[edusel.normal]\n\"navigate.word.next\"='3'",
            "[vim.normal]\n\"edit.history.undo\"='d z'",
            "[vim.normal]\n\"edit.lines.delete\"='z'",
            "[edusel.insert]\n\"edit.history.undo\"='z'",
            "[classic.normal]\nunknown='F2'",
            "[classic.normal]\n\"file.save\"=1",
            "[classic.normal]\n\"file.save\"='F2'\n\"file.save\"='F3'",
        ] {
            assert!(Keymap::parse(text).is_err(), "{text}");
        }
        assert_eq!(
            Keymap::parse(&Keymap::template()).unwrap(),
            Keymap::default()
        );
    }
}
