//! Readable group/shortcut/description rows derived from the active keymap.
use super::{
    input::{self, Profile},
    layout::{Size, fit},
    terminal::overlay_capacity,
};

fn rows(query: &str, profile: Profile, size: Size) -> Vec<String> {
    let query = query.to_lowercase();
    let mut entries = input::help(profile);
    entries.retain(|(group, key, desc)| {
        query.is_empty()
            || [*group, key.as_str(), *desc]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
    });
    let key_width = (size.width.saturating_sub(12) / 3).clamp(7, 22);
    let mut rows = Vec::new();
    let mut prev = "";
    for (group, key, desc) in entries {
        if group != prev {
            rows.push(format!("[{group}]"));
            prev = group;
        }
        let indent = key_width + 2;
        let width = size.width.saturating_sub(10 + indent).max(1);
        let mut line = if key.len() > key_width {
            rows.push(key);
            " ".repeat(indent)
        } else {
            format!("{key:<key_width$}  ")
        };
        let mut used = 0;
        for word in desc.split_whitespace() {
            if used > 0 && used + 1 + word.len() > width {
                rows.push(line);
                line = " ".repeat(indent);
                used = 0;
            }
            if used > 0 {
                line.push(' ');
                used += 1;
            }
            line.push_str(word);
            used += word.len();
        }
        rows.push(line);
    }
    rows
}
pub(super) fn capacity(size: Size) -> usize {
    overlay_capacity(size).saturating_sub(2).max(1)
}
pub(super) fn max_top(query: &str, profile: Profile, size: Size) -> usize {
    rows(query, profile, size)
        .len()
        .saturating_sub(capacity(size))
}
pub(super) fn lines(query: &str, top: usize, profile: Profile, size: Size) -> Vec<String> {
    let all = rows(query, profile, size);
    let top = top.min(all.len().saturating_sub(capacity(size)));
    let last = (top + capacity(size)).min(all.len());
    let mut out = vec![format!("{} | Help  ·  Search: {query}", profile.name())];
    out.extend(all.into_iter().skip(top).take(capacity(size)));
    out.push(format!(
        "↑↓ Scroll  Esc Close  {}–{last} rows",
        if last == 0 { 0 } else { top + 1 }
    ));
    out
}
pub(super) fn prefix(prefix: &str, items: Vec<(String, &'static str)>, size: Size) -> Vec<String> {
    let mut rows = vec![if prefix == "Ctrl" {
        "Hold Ctrl, press a listed shortcut; release to close".into()
    } else if prefix.starts_with("Ctrl+") {
        format!("{prefix}: press next key (Ctrl may stay held)")
    } else {
        format!("{prefix}: press next key")
    }];
    let key_width = items
        .iter()
        .map(|(key, _)| key.len())
        .max()
        .unwrap_or(1)
        .min(18);
    rows.extend(
        items
            .into_iter()
            .take(capacity(size))
            .map(|(key, desc)| format!("{:<key_width$}  {desc}", fit(&key, key_width))),
    );
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcut_and_description_columns_align() {
        let size = Size {
            width: 100,
            height: 28,
        };
        let lines = rows("", Profile::Classic, size);
        let undo = lines
            .iter()
            .find(|line| line.starts_with("Ctrl+z"))
            .unwrap();
        let redo = lines
            .iter()
            .find(|line| line.starts_with("Ctrl+y"))
            .unwrap();
        assert_eq!(undo.find("Undo"), redo.find("Redo"));
        assert!(rows("nonexistent command xyz", Profile::Classic, size).is_empty());
    }
}
