//! Shared presentation metadata for searchable overlays. Text remains separate
//! from styling; neither filtering nor terminal rendering interprets ANSI text.
use edutor::matching::ranges;
use std::ops::Range;

pub(super) use edutor::interaction::{Family, description_cmp, descriptive_match, shortcut_rank};

/// Shared two-column presentation for command/help lists. Initial menus
/// present keys first; a selected result group presents descriptions first.
pub(super) struct Columns {
    key_width: usize,
    desc_width: usize,
    descriptions_first: bool,
}
impl Columns {
    pub fn new<'a>(
        size: super::layout::Size,
        items: impl Iterator<Item = (&'a str, &'a str)>,
        descriptions_first: bool,
    ) -> Self {
        let (key, desc) = items.fold((1, 1), |(k, d), (key, desc)| {
            (k.max(key.len()), d.max(desc.len()))
        });
        let width = size.width.saturating_sub(12).max(10);
        let key_width = key.min((width / 2).max(5));
        let desc_width = desc.min(width.saturating_sub(key_width + 3).max(1));
        Self {
            key_width,
            desc_width,
            descriptions_first,
        }
    }

    pub fn row(
        &self,
        key: &str,
        description: &str,
        selected: bool,
    ) -> (String, Range<usize>, Range<usize>) {
        use super::layout::fit;
        let marker = if selected { '>' } else { ' ' };
        let key = fit(key, self.key_width);
        let description = fit(description, self.desc_width);
        let (left, right, col) = if self.descriptions_first {
            (&description, &key, self.desc_width)
        } else {
            (&key, &description, self.key_width)
        };
        let text = format!("{marker} {left:<col$}  {right}");
        let left_range = 2..2 + left.len();
        let right_range = text.len() - right.len()..text.len();
        if self.descriptions_first {
            (text, right_range, left_range)
        } else {
            (text, left_range, right_range)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Role {
    Selected,
    PickerFocus,
    PickerMarked,
    Match,
}
pub(super) struct Span {
    pub row: usize,
    pub range: Range<usize>,
    pub role: Role,
}
#[derive(Default)]
pub(super) struct Rows {
    pub lines: Vec<String>,
    pub spans: Vec<Span>,
}
impl Rows {
    pub fn push(&mut self, text: String) {
        self.lines.push(text);
    }
    /// The search column is explicit even if the shortcut is on its left.
    pub fn result(&mut self, text: String, search: Range<usize>, query: &str, selected: bool) {
        let row = self.lines.len();
        if selected {
            self.spans.push(Span {
                row,
                range: 0..text.len(),
                role: Role::Selected,
            });
        } else {
            for found in ranges(&text[search.clone()], query) {
                self.spans.push(Span {
                    row,
                    range: search.start + found.start..search.start + found.end,
                    role: Role::Match,
                });
            }
        }
        self.push(text);
    }
    /// Focus and marking are independent presentation roles for file pickers.
    pub fn picker_result(&mut self, text: String, search: Range<usize>, query: &str,
        focused: bool, marked: bool) {
        let row = self.lines.len();
        let len = text.len();
        self.result(text, search, query, false);
        if focused {
            self.spans.push(Span { row, range: 0..len, role: Role::PickerFocus });
        }
        if marked {
            self.spans.push(Span { row, range: 0..len, role: Role::PickerMarked });
        }
    }
    /// Highlight only the exact case-sensitive typed shortcut prefix; paired
    /// labels may contain both lower- and uppercase inverse shortcuts.
    pub fn shortcut_result(
        &mut self,
        text: String,
        search: Range<usize>,
        query: &str,
        selected: bool,
    ) {
        if selected || query.is_empty() {
            self.result(text, search, "", selected);
            return;
        }
        let row = self.lines.len();
        let column = &text[search.clone()];
        for (start, _) in column.match_indices(query) {
            if start == 0 || column[..start].ends_with(" / ") {
                self.spans.push(Span {
                    row,
                    range: search.start + start..search.start + start + query.len(),
                    role: Role::Match,
                });
            }
        }
        self.push(text);
    }
    pub fn into_lines(self, spans: &mut Vec<Span>) -> Vec<String> {
        *spans = self.spans;
        self.lines
    }
}
