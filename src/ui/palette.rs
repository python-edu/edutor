//! Shared command palette; search text is not an implicit executable command.
use super::{layout::Size, terminal::overlay_capacity};
use edutor::matching::{natural_cmp, rank};

#[derive(Clone, Copy)]
struct Entry {
    syntax: &'static str,
    insert: &'static str,
    description: &'static str,
}
macro_rules! entry {
    ($name:literal, $description:literal) => {
        Entry {
            syntax: $name,
            insert: $name,
            description: $description,
        }
    };
    ($syntax:literal, $insert:literal, $description:literal) => {
        Entry {
            syntax: $syntax,
            insert: $insert,
            description: $description,
        }
    };
}
const ENTRIES: &[Entry] = &[
    entry!("w", "Save"),
    entry!("w <path>", "w ", "Save As"),
    entry!("wq", "Save and close document"),
    entry!("wqa", "Save all and quit editor"),
    entry!("goto <N>", "goto ", "Go to line number"),
    entry!("first-nonblank", "Go to first nonblank character"),
    entry!("new", "New document"),
    entry!("o <path>", "o ", "Open document"),
    entry!("q", "Close document"),
    entry!("q!", "Discard changes and close document"),
    entry!("qa", "Quit editor"),
    entry!("qa!", "Discard all changes and quit editor"),
    entry!("bn", "Next buffer"),
    entry!("bp", "Previous buffer"),
    entry!(
        "profile <name>",
        "profile ",
        "Switch Classic, EduSel or Vim"
    ),
    entry!("select-lines [N]", "select-lines ", "Select N whole lines"),
    entry!("delete-lines [N]", "delete-lines ", "Delete N whole lines"),
    entry!("move-up <N>", "move-up ", "Move up N lines to line start"),
    entry!(
        "move-down <N>",
        "move-down ",
        "Move down N lines to line start"
    ),
    entry!("keys", "Inspect terminal key events"),
    entry!("hints [on/off]", "hints ", "Toggle prefix hints"),
];

fn matches(query: &str) -> Vec<Entry> {
    let query = query.trim();
    // A real command token restricts results to its command family (e.g. w).
    // For ordinary text, search descriptions as well as command syntax.
    let command = !query.is_empty()
        && ENTRIES
            .iter()
            .any(|e| e.insert.trim().eq_ignore_ascii_case(query));
    let mut results: Vec<_> = ENTRIES
        .iter()
        .filter_map(|&e| {
            let name_rank = rank(e.syntax, query);
            let r = if command {
                name_rank.filter(|&r| r <= 1)
            } else {
                name_rank
                    .into_iter()
                    .chain(rank(e.description, query))
                    .min()
            }?;
            Some((r, e))
        })
        .collect();
    results.sort_by(|(ar, a), (br, b)| {
        ar.cmp(br)
            .then_with(|| natural_cmp(a.syntax, b.syntax))
            .then_with(|| a.syntax.cmp(b.syntax))
    });
    results.into_iter().map(|(_, e)| e).collect()
}

#[derive(Default)]
pub(super) struct Palette {
    pub input: String,
    cycle: Option<(String, usize)>,
}
impl Palette {
    pub fn with_input(input: &str) -> Self {
        Self {
            input: input.into(),
            cycle: None,
        }
    }

    pub fn edit(&mut self, edit: impl FnOnce(&mut String)) {
        self.cycle = None;
        edit(&mut self.input);
    }

    pub fn save_as_tab(&self) -> bool {
        self.cycle.is_none() && self.input == "w"
    }

    pub fn complete(&mut self, backwards: bool) {
        let query = self
            .cycle
            .as_ref()
            .map_or_else(|| self.input.clone(), |(q, _)| q.clone());
        let entries = matches(&query);
        if entries.is_empty() {
            return;
        }
        let index = match self.cycle {
            Some((_, i)) if backwards => (i + entries.len() - 1) % entries.len(),
            Some((_, i)) => (i + 1) % entries.len(),
            None if backwards => entries.len() - 1,
            None => 0,
        };
        self.input = entries[index].insert.into();
        self.cycle = Some((query, index));
    }

    pub fn lines(&self, size: Size) -> Vec<String> {
        let (query, selected) = self
            .cycle
            .as_ref()
            .map_or((self.input.as_str(), 0), |(q, i)| (q.as_str(), *i));
        let entries = matches(query);
        // Keep the cycled result visible even in a short terminal.
        let capacity = overlay_capacity(size).saturating_sub(3).max(1);
        let start = selected
            .saturating_sub(capacity - 1)
            .min(entries.len().saturating_sub(capacity));
        let column = entries
            .iter()
            .map(|e| e.syntax.len())
            .max()
            .unwrap_or(1)
            .min(size.width.saturating_sub(14).max(1) / 2)
            .max(1);
        let mut rows = vec![format!("Command: {}", self.input)];
        for e in entries.iter().skip(start).take(capacity) {
            rows.push(format!("{:<column$}  {}", e.syntax, e.description));
        }
        rows.push(String::new());
        rows.push("Tab: complete   Enter: run   Esc: cancel".into());
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_family_and_contiguous_search() {
        let names = |q| matches(q).iter().map(|e| e.syntax).collect::<Vec<_>>();
        assert_eq!(names("w"), ["w", "w <path>", "wq", "wqa"]);
        assert_eq!(names("SAVE"), ["w", "w <path>", "wq", "wqa"]);
        assert_eq!(names("save as"), ["w <path>"]);
        assert_eq!(names("q!"), ["q!"]);
        assert!(names("wabc").is_empty());
        assert!(names("sv").is_empty());
        assert!(names("").len() == ENTRIES.len());
    }
    #[test]
    fn tab_cycles_in_both_directions_and_edit_resets() {
        let mut palette = Palette::with_input("save");
        for expected in ["w", "w ", "wq", "wqa", "w"] {
            palette.complete(false);
            assert_eq!(palette.input, expected);
            assert!(!palette.save_as_tab());
        }
        palette.complete(true);
        assert_eq!(palette.input, "wqa");
        palette.edit(|s| s.push('x'));
        palette.complete(false);
        assert_eq!(palette.input, "wqax");
        assert!(Palette::with_input("w").save_as_tab());
        let lines = Palette::default().lines(Size {
            width: 100,
            height: 40,
        });
        assert_eq!(lines[0], "Command: ");
        assert!(
            !lines
                .iter()
                .any(|s| s.starts_with("Enter") || s.starts_with("Esc"))
        );
    }
}
