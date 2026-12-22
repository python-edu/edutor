//! Shared presentation metadata for searchable overlays. Text remains separate
//! from styling; neither filtering nor terminal rendering interprets ANSI text.
use crate::matching::ranges;
use std::ops::Range;

pub use crate::interaction::{Family, description_cmp};

/// Fixed command/shortcut column followed by the description column.
pub struct Columns {
    key_width: usize,
    desc_width: usize,
}
impl Columns {
    pub fn new<'a>(
        size: super::layout::Size,
        items: impl Iterator<Item = (&'a str, &'a str)>,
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
        }
    }

    pub fn row(
        &self,
        key: &str,
        description: &str,
    ) -> (String, Range<usize>, Range<usize>) {
        use super::layout::fit;
        let key = fit(key, self.key_width);
        let description = fit(description, self.desc_width);
        let text = format!("  {key:<width$}  {description}", width = self.key_width);
        let key_range = 2..2 + key.len();
        let desc_range = text.len() - description.len()..text.len();
        (text, key_range, desc_range)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Selected,
    PickerFocus,
    PickerMarked,
    Match,
}
pub struct Span {
    pub row: usize,
    pub range: Range<usize>,
    pub role: Role,
}
/// Resolve a row's background independently of its text color.
pub fn row_background(theme: &super::theme::Theme, spans: &[&Span]) -> super::theme::Rgb {
    if spans.iter().any(|span| matches!(span.role, Role::PickerFocus | Role::Selected)) {
        theme.picker_focus
    } else {
        theme.widget
    }
}

/// Resolve foreground for a grapheme (range is in UTF-8 bytes).
/// Marking takes precedence over search and ordinary result selection.
pub fn text_color(theme: &super::theme::Theme, spans: &[&Span], range: Range<usize>) -> super::theme::Rgb {
    let contains = |role| {
        spans.iter().any(|span| {
            span.role == role && span.range.start < range.end && range.start < span.range.end
        })
    };
    if contains(Role::PickerMarked) {
        theme.picker_marked
    } else if contains(Role::Match) {
        theme.menu_match
    } else if contains(Role::Selected) {
        theme.menu_selected
    } else {
        theme.widget_text
    }
}

/// All intentional windows separate their controls from the content.
pub fn append_footer(lines: &mut Vec<String>, controls: impl IntoIterator<Item = String>) {
    if !lines.last().is_some_and(String::is_empty) {
        lines.push(String::new());
    }
    lines.extend(controls);
}

#[derive(Default)]
pub struct Rows {
    pub lines: Vec<String>,
    pub spans: Vec<Span>,
}
impl Rows {
    pub fn push(&mut self, text: String) {
        self.lines.push(text);
    }
    pub fn footer(&mut self, controls: impl IntoIterator<Item = String>) {
        append_footer(&mut self.lines, controls);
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
    /// The current row's background is independent of its text match spans.
    pub fn focus_last(&mut self) {
        if let Some(text) = self.lines.last() {
            self.spans.push(Span {
                row: self.lines.len() - 1,
                range: 0..text.len(),
                role: Role::PickerFocus,
            });
        }
    }
    /// Focus and marking are independent presentation roles for file pickers.
    pub fn picker_result(
        &mut self,
        text: String,
        search: Range<usize>,
        query: &str,
        focused: bool,
        marked: bool,
    ) {
        let row = self.lines.len();
        let len = text.len();
        self.result(text, search, query, false);
        if focused {
            self.focus_last();
        }
        if marked {
            self.spans.push(Span {
                row,
                range: 0..len,
                role: Role::PickerMarked,
            });
        }
    }
    pub fn into_lines(self, spans: &mut Vec<Span>) -> Vec<String> {
        *spans = self.spans;
        self.lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presentation::theme::*;

    #[test]
    fn footer_has_blank_separator_and_preserves_content_rows() {
        let mut rows = Rows::default();
        rows.push("query".into());
        rows.push("result".into());
        rows.footer(["first control line".into(), "second control line".into()]);
        assert_eq!(rows.lines, ["query", "result", "", "first control line", "second control line"]);
        let mut lines = vec!["result".into(), String::new()];
        append_footer(&mut lines, ["controls".into()]);
        assert_eq!(lines, ["result", "", "controls"]);
    }

    #[test]
    fn picker_focus_and_marking_have_independent_style() {
        let mut rows = Rows::default();
        rows.picker_result("界.txt".into(), 0..7, "界", true, true);
        let spans = rows.spans.iter().collect::<Vec<_>>();
        assert_eq!(row_background(&EDU_DARK, &spans), PICKER_FOCUS);
        assert_eq!(text_color(&EDU_DARK, &spans, 0..3), PICKER_MARKED);
        assert_eq!(text_color(&EDU_DARK, &spans, 3..4), PICKER_MARKED);

        let mut rows = Rows::default();
        rows.picker_result("界.txt".into(), 0..7, "界", true, false);
        let spans = rows.spans.iter().collect::<Vec<_>>();
        assert_eq!(row_background(&EDU_DARK, &spans), PICKER_FOCUS);
        assert_eq!(text_color(&EDU_DARK, &spans, 0..3), MENU_MATCH);
        assert_eq!(text_color(&EDU_DARK, &spans, 3..4), WIDGET_TEXT);
    }
}
