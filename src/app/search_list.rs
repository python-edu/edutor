//! Stable, full-catalog search and navigation shared by Help and command palette.
//! Row identity is opaque: only the caller decides what Enter may execute.
use super::{frame::overlay_capacity, layout::Size, menu::{self, Family}};
use crate::matching::{natural_cmp, ranges, rank};

#[derive(Clone)]
pub(super) struct Entry<I> {
    pub description: &'static str,
    pub group: &'static str,
    pub shortcut: String,
    pub identity: I,
    pub family: Family,
    pub display_description: Option<String>,
    pub aliases: &'static [&'static str],
}
pub(super) fn compact(key: &str) -> String {
    if key.split_whitespace().all(|s| s.chars().count() == 1) {
        key.split_whitespace().collect()
    } else {
        key.to_owned()
    }
}
impl<I> Entry<I> {
    pub fn new(description: &'static str, key: &str, identity: I) -> Self {
        Self {
            description,
            group: "",
            shortcut: compact(key),
            identity,
            family: None,
            display_description: None,
            aliases: &[],
        }
    }
    pub fn with_effective_description(
        mut self,
        description: std::borrow::Cow<'static, str>,
    ) -> Self {
        if let std::borrow::Cow::Owned(text) = description {
            self.display_description = Some(text);
        }
        self
    }
    pub fn with_family(mut self, family: Family) -> Self {
        self.family = family;
        self
    }
    pub fn with_aliases(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }
    pub fn with_group(mut self, group: &'static str) -> Self {
        self.group = group;
        self
    }
}


/// Each operation has one permanent row. Searching reorders rows, not their
/// membership or format, so the viewport never collapses into a picker.
pub(super) struct Row<I> {
    pub entry: Entry<I>,
    pub label: String,
    pub description: String,
    pub match_rank: Option<u8>,
    pub match_position: usize,
}

/// Full shortcuts in either case precede longer prefixes and descriptions.
/// Prefer literal case within full matches (e.g. P, p, then PageDown).
pub(super) const DESCRIPTION_RANK: u8 = 5;
pub(super) fn shortcut_rank(key: &str, query: &str) -> Option<u8> {
    if query.is_empty() || query.len() > key.len()
        || !key.bytes().zip(query.bytes()).all(|(k, q)| k.eq_ignore_ascii_case(&q))
    {
        return None;
    }
    let respects_case = key.bytes().zip(query.bytes()).all(|(k, q)| {
        !q.is_ascii_uppercase() || k == q
    });
    Some(if key == query { 0 }
        else if respects_case && key.len() == query.len() { 1 }
        else if key.len() == query.len() { 2 }
        else if respects_case { 3 }
        else { 4 })
}

fn description_query(query: &str) -> std::borrow::Cow<'_, str> {
    // A colon is an optional prefix for searching descriptions, not an
    // execution request. Apply it to every row, including direct bindings.
    let query = query.strip_prefix(':').unwrap_or(query);
    // Two spellings of the same action (including incremental typing).
    // Highlight the actual displayed "Go to", never an invisible alias.
    if query.eq_ignore_ascii_case("got") {
        return "go t".into();
    }
    if query.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("goto"))
        && query[4..].chars().next().is_none_or(char::is_whitespace)
    {
        return format!("go to{}", &query[4..]).into();
    }
    query.into()
}

/// A typed colon denotes the effective palette prefix in every profile.
fn shortcut_query<'a>(query: &'a str, palette_key: Option<&str>) -> std::borrow::Cow<'a, str> {
    if let Some(palette_key) = palette_key && palette_key != ":" && let Some(suffix) = query.strip_prefix(':') {
        return if suffix.is_empty() {
            palette_key.to_owned().into()
        } else {
            format!("{palette_key} {}", suffix.trim_start()).into()
        };
    }
    query.into()
}

/// Find the longest still-matching typed prefix. Keep the actual input
/// intact, so Backspace can correct a mistake without losing search context.
/// Limit prefix checks by the longest searchable field, even for large paste.
fn effective_query<'a, I>(entries: &[Entry<I>], query: &'a str, palette_key: Option<&str>) -> &'a str {
    let max_chars = entries.iter().map(|e| {
        e.shortcut.len()
            .max(e.display_description.as_deref().unwrap_or(e.description).len())
            .max(e.aliases.iter().map(|a| a.len()).max().unwrap_or(0))
    }).max().unwrap_or(0).saturating_add(1);
    let ends: Vec<_> = query.char_indices().map(|(i, _)| i)
        .chain(std::iter::once(query.len())).take(max_chars + 1).collect();
    for end in ends.into_iter().rev() {
        let q = &query[..end];
        if q.is_empty() { break; }
        let key = shortcut_query(q, palette_key);
        let desc = description_query(q);
        if entries.iter().any(|e| {
            shortcut_rank(&e.shortcut, &key).is_some()
                || !desc.is_empty() && (
                    rank(e.display_description.as_deref().unwrap_or(e.description), &desc).is_some()
                    || e.display_description.is_none() && e.aliases.iter().any(|alias| rank(alias, &desc).is_some())
                )
        }) {
            return q;
        }
    }
    ""
}

/// Whole description, description prefix, word prefix, then inside a word.
/// Keep the original action groups for strong matches; use match position
/// to order weak, inside-word hits instead of unrelated action names.
pub(super) fn description_score(description: &str, query: &str) -> Option<(u8, usize)> {
    if query.is_empty() { return None; }
    match rank(description, query)? {
        r @ 0..=1 => Some((r, 0)),
        _ => {
            let hits = ranges(description, query);
            if let Some(hit) = hits.iter().find(|hit| {
                description[..hit.start].chars().next_back()
                    .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_')
            }) {
                Some((2, hit.start))
            } else {
                hits.first().map(|hit| (3, hit.start))
            }
        }
    }
}

fn description_match<I>(entry: &mut Entry<I>, query: &str) -> Option<(u8, usize)> {
    // Preserve effective descriptions for remapped bindings and reuse the
    // catalog's secondary action descriptions (one row per operation).
    let mut best = description_score(
        entry.display_description.as_deref().unwrap_or(entry.description), query);
    if entry.display_description.is_none() {
        for &alias in entry.aliases {
            if let Some(score) = description_score(alias, query) {
                if best.is_none_or(|(r, _)| score.0 < r) {
                    best = Some(score);
                    entry.description = alias;
                    entry.family = entry.family.map(|(_, order)| {
                        (alias.split_whitespace().next().unwrap_or(alias), order)
                    });
                }
            }
        }
    }
    best
}


fn entry_cmp<I>(a: &Entry<I>, b: &Entry<I>) -> std::cmp::Ordering {
    menu::description_cmp(a.description, a.family, b.description, b.family)
        .then_with(|| a.group.cmp(b.group))
        .then_with(|| natural_cmp(&a.shortcut, &b.shortcut))
        .then_with(|| a.shortcut.cmp(&b.shortcut))
}

/// The default leading-action priority is identical in both lists.
pub(super) fn action_order(description: &str) -> u8 {
    match description.split_whitespace().next().unwrap_or("") {
        "Open" => 2,
        "Save" => 3,
        "Close" => 4,
        "Quit" => 5,
        _ => 6,
    }
}

pub(super) fn search<'a, I>(
    mut entries: Vec<Entry<I>>,
    query: &'a str,
    palette_key: Option<&str>,
    default_order: impl Fn(&Entry<I>) -> u8,
    prefer_named: impl Fn(&Entry<I>) -> bool,
) -> (Vec<Row<I>>, &'a str) {
    entries.sort_by(|a, b| default_order(a).cmp(&default_order(b)).then_with(|| entry_cmp(a, b)));

    let mut matched = Vec::new();
    let mut remaining = Vec::new();
    let effective = effective_query(&entries, query, palette_key);
    let key_query = shortcut_query(effective, palette_key);
    let query = description_query(effective);
    for mut entry in entries {
        let score = shortcut_rank(&entry.shortcut, &key_query)
            .map(|r| (r, 0))
            .or_else(|| description_match(&mut entry, &query)
                .map(|(r, pos)| (DESCRIPTION_RANK + r, pos)));
        let match_rank = score.map(|(r, _)| r);
        let row = Row {
            label: entry.shortcut.clone(),
            description: entry.display_description.clone().unwrap_or_else(|| entry.description.into()),
            entry,
            match_rank,
            match_position: score.map_or(0, |(_, pos)| pos),
        };
        if match_rank.is_some() {
            matched.push(row);
        } else {
            remaining.push(row);
        }
    }
    matched.sort_by(|a, b| a.match_rank.cmp(&b.match_rank)
        .then_with(|| {
            if effective.starts_with(':') && a.match_rank.is_some_and(|r| r >= DESCRIPTION_RANK) {
                prefer_named(&b.entry).cmp(&prefer_named(&a.entry))
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .then_with(|| {
            if a.match_rank == Some(DESCRIPTION_RANK + 3) {
                a.match_position.cmp(&b.match_position)
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .then_with(|| entry_cmp(&a.entry, &b.entry)));
    matched.extend(remaining);
    (matched, effective)
}

#[derive(Default)]
pub(super) struct Browse {
    pub top: usize,
    pub focus: Option<usize>,
}
impl Browse {
    pub fn reset(&mut self) { *self = Self::default(); }
    pub fn viewport_top(&self, len: usize, cap: usize) -> usize {
        let top = self.top.min(len.saturating_sub(cap));
        let Some(focus) = self.focus.map(|i| i.min(len.saturating_sub(1))) else { return top; };
        if focus < top { focus }
        else if focus >= top.saturating_add(cap) { focus + 1 - cap }
        else { top }
    }
    pub fn set_focus(&mut self, index: usize, len: usize, cap: usize) {
        self.focus = (len > 0).then_some(index.min(len.saturating_sub(1)));
        self.top = self.viewport_top(len, cap);
    }
    pub fn navigate(&mut self, len: usize, cap: usize, amount: usize, backwards: bool, wrap: bool) {
        let last = len.saturating_sub(1);
        let current = self.focus.unwrap_or(self.top).min(last);
        let next = if wrap && amount == 1 {
            crate::interaction::selection::cycle_index(self.focus, len, backwards).unwrap_or(0)
        } else if self.focus.is_none() && amount == 1 { current }
        else if backwards { current.saturating_sub(amount) }
        else { current.saturating_add(amount).min(last) };
        self.set_focus(next, len, cap);
    }
}

/// Both lists have fixed geometry; argument pickers keep their own layout.
pub(super) fn width(size: Size) -> usize {
    (size.width * 3 / 5).max(80).min(size.width.saturating_sub(4).max(1))
}
pub(super) fn capacity(size: Size) -> usize {
    overlay_capacity(size).saturating_sub(3).max(1)
}

pub(super) fn append_rows<I>(
    out: &mut menu::Rows, rows: &[Row<I>], effective: &str, palette_key: Option<&str>,
    size: Size, top: usize, cap: usize, focus: Option<usize>,
) {
    let columns = menu::Columns::new(
        Size { width: width(size).saturating_add(6), ..size },
        rows.iter().map(|r| (r.label.as_str(), r.description.as_str())),
    );
    let key_query = shortcut_query(effective, palette_key);
    let query = description_query(effective);
    for (index, row) in rows.iter().enumerate().skip(top).take(cap) {
        let (text, key, description) = columns.row(&row.label, &row.description);
        match row.match_rank {
            Some(0..=4) => {
                // Shortcut tokens are ASCII. Highlight only the visible
                // part of the actual matching prefix, including case variants.
                let end = key.start + key_query.len().min(key.len());
                if text.is_char_boundary(end) {
                    out.spans.push(menu::Span {
                        row: out.lines.len(),
                        range: key.start..end,
                        role: menu::Role::Match,
                    });
                }
                out.push(text);
            }
            Some(_) => out.result(text, description, &query, false),
            None => out.push(text),
        }
        if focus == Some(index) {
            out.focus_last();
        }
    }
}
