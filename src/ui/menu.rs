//! Shared presentation metadata for searchable overlays. Text remains separate
//! from styling; neither filtering nor terminal rendering interprets ANSI text.
use edutor::matching::{natural_cmp, ranges};
use std::{cmp::Ordering, ops::Range};

/// An optional semantic family and order within it. Match rank always wins.
/// Otherwise group by the leading action word, then sort descriptions naturally.
pub(super) type Family = Option<(&'static str, u8)>;

pub(super) fn description_cmp(a: &str, af: Family, b: &str, bf: Family) -> Ordering {
    let (a_key, a_order) = af.unwrap_or((a.split_whitespace().next().unwrap_or(a), 0));
    let (b_key, b_order) = bf.unwrap_or((b.split_whitespace().next().unwrap_or(b), 0));
    natural_cmp(a_key, b_key)
        .then(a_order.cmp(&b_order))
        .then_with(|| natural_cmp(a, b))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Role {
    Selected,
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
    pub fn into_lines(self, spans: &mut Vec<Span>) -> Vec<String> {
        *spans = self.spans;
        self.lines
    }
}
