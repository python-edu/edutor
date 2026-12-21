//! Shared, bounded clipboard history and its single-selection picker.
use super::{frame::overlay_capacity, layout::Size, menu};
use crate::{
    interaction::{
        events::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind},
        selection::{cycle_index, visible_start},
    },
    matching::rank,
};
use std::{collections::VecDeque, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;

const MAX_ENTRIES: usize = 100;
const PREVIEW_CHARS: usize = 512;
const QUERY_BYTES: usize = 1024;
// Limit work per repeated key. Larger runs continue as separate entries.
const DELETE_RUN_BYTES: usize = 8 * 1024;
const MAX_VISIBLE_RESULTS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Copy,
    Cut,
    Delete,
    System,
}
impl Source {
    fn label(self) -> &'static str {
        match self {
            Self::Copy => "Copy",
            Self::Cut => "Cut",
            Self::Delete => "Delete",
            Self::System => "System",
        }
    }
}

struct Entry {
    text: Arc<str>,
    preview: String,
    source: Source,
    pinned: bool,
}
impl Entry {
    fn new(text: Arc<str>, source: Source) -> Self {
        let mut preview: String = text
            .chars()
            .take(PREVIEW_CHARS)
            .map(|ch| match ch {
                '\n' => '↵',
                '\r' => '␍',
                '\t' => '⇥',
                ch if ch.is_control() => '�',
                ch => ch,
            })
            .collect();
        if preview.chars().all(|ch| ch == ' ') {
            preview = "␠".repeat(preview.len());
        }
        if text.chars().nth(PREVIEW_CHARS).is_some() {
            preview.push('…');
        }
        Self { text, preview, source, pinned: false }
    }
}

#[derive(Default)]
pub(super) struct History {
    entries: VecDeque<Entry>,
    pub notice: String,
}
impl History {
    pub fn record(&mut self, text: Arc<str>, source: Source) -> bool {
        self.record_bounded(text, source, MAX_ENTRIES, super::clipboard::LIMIT)
    }

    pub fn extend_delete(&mut self, text: &str, prepend: bool) -> bool {
        let Some(first) = self.entries.front() else { return false };
        if first.pinned || first.source != Source::Delete ||
            first.text.len().saturating_add(text.len()) > DELETE_RUN_BYTES {
            return false;
        }
        let total: usize = self.entries.iter().map(|entry| entry.text.len()).sum();
        if total.saturating_add(text.len()) > super::clipboard::LIMIT { return false; }
        let mut combined = String::with_capacity(first.text.len() + text.len());
        if prepend {
            combined.push_str(text);
            combined.push_str(&first.text);
        } else {
            combined.push_str(&first.text);
            combined.push_str(text);
        }
        // An extended run can itself become equal to the immediately
        // preceding record. Deduplicate without losing its pinned state.
        let pinned = if self.entries.get(1).is_some_and(|entry| entry.text.as_ref() == combined.as_str()) {
            self.entries.remove(1).unwrap().pinned
        } else {
            false
        };
        let mut joined = Entry::new(combined.into(), Source::Delete);
        joined.pinned = pinned;
        *self.entries.front_mut().unwrap() = joined;
        self.notice.clear();
        true
    }

    fn record_bounded(&mut self, text: Arc<str>, source: Source, max_entries: usize, max_bytes: usize) -> bool {
        if text.is_empty() { return false; }
        if let Some(first) = self.entries.front_mut().filter(|first| first.text == text) {
            first.source = source;
            self.notice.clear();
            return true;
        }
        let pinned = self.entries.iter().filter(|e| e.pinned);
        let pinned_count = pinned.clone().count();
        let pinned_bytes: usize = pinned.map(|e| e.text.len()).sum();
        if pinned_count >= max_entries || text.len() > max_bytes.saturating_sub(pinned_bytes) {
            self.notice = "Clipboard history limit: entry not recorded (pinned entries preserved)".into();
            return false;
        }
        let mut bytes: usize = self.entries.iter().map(|e| e.text.len()).sum();
        while self.entries.len() >= max_entries || bytes > max_bytes - text.len() {
            let i = self.entries.iter().rposition(|e| !e.pinned).expect("checked pinned capacity");
            bytes -= self.entries.remove(i).unwrap().text.len();
        }
        self.entries.push_front(Entry::new(text, source));
        self.notice.clear();
        true
    }
    #[cfg(test)]
    pub fn texts(&self) -> Vec<&str> {
        self.entries.iter().map(|entry| entry.text.as_ref()).collect()
    }
    fn clear(&mut self) {
        self.entries.retain(|entry| entry.pinned);
        self.notice.clear();
    }
}

pub(super) enum Outcome {
    Stay,
    Close,
    Paste(Arc<str>),
}

#[derive(Default)]
pub(super) struct Picker {
    query: String,
    focus: usize,
    message: String,
}
impl Picker {
    pub const LABEL: &'static str = "Clipboard history: ";
    fn matches(&self, history: &History) -> Vec<usize> {
        let mut matches: Vec<_> = history.entries.iter().enumerate().filter_map(|(i, e)| {
            let rank = rank(&e.preview, &self.query).into_iter()
                .chain(rank(e.source.label(), &self.query)).min()?;
            Some((rank, i))
        }).collect();
        matches.sort_unstable(); // shared match rank, newest first within a rank
        matches.into_iter().map(|(_, i)| i).collect()
    }
    fn capacity(&self, size: Size, history: &History) -> usize {
        let notice = !self.message.is_empty() || !history.notice.is_empty();
        overlay_capacity(size).saturating_sub(4 + usize::from(notice)).max(1).min(MAX_VISIBLE_RESULTS)
    }
    pub fn lines(&self, history: &History, size: Size) -> menu::Rows {
        let mut rows = menu::Rows::default();
        rows.push(format!("{}{}", Self::LABEL, self.query));
        let matches = self.matches(history);
        let capacity = self.capacity(size, history);
        let start = visible_start(self.focus, matches.len(), capacity);
        for (i, &index) in matches.iter().enumerate().skip(start).take(capacity) {
            let e = &history.entries[index];
            let label = format!("{:<6} {} ", e.source.label(), if e.pinned { "•" } else { " " });
            let budget = (size.width * 3 / 5).saturating_sub(8 + label.len()).max(4);
            let mut preview = super::layout::fit(&e.preview, budget);
            if preview != e.preview {
                preview = super::layout::fit(&e.preview, budget.saturating_sub(1));
                preview.push('…');
            }
            let text = format!("{label}{preview}");
            let len = text.len();
            rows.picker_result(text, label.len()..len, &self.query, self.focus == i, e.pinned);
        }
        if matches.is_empty() {
            rows.push(if history.entries.is_empty() { "Empty".into() } else { "No matches".into() });
            // Keep genuine errors, but no controls for unavailable actions.
            if !history.notice.is_empty() { rows.push(history.notice.clone()); }
            return rows;
        }
        if !self.message.is_empty() {
            rows.push(self.message.clone());
        } else if !history.notice.is_empty() {
            rows.push(history.notice.clone());
        }
        rows.footer([
            format!("Enter Paste | Ctrl+p Pin | Delete Remove  ({}/{})",
                if matches.is_empty() { 0 } else { self.focus.min(matches.len() - 1) + 1 },
                matches.len()),
            "Ctrl+k Clear unpinned | Esc Close".into(),
        ]);
        rows
    }
    pub fn caret(&self) -> usize { self.query.len() }
    fn change_query(&mut self) {
        self.focus = 0;
        self.message.clear();
    }
    fn navigate(&mut self, len: usize, backwards: bool, count: usize) {
        if len == 0 { self.focus = 0; return; }
        for _ in 0..count {
            self.focus = cycle_index(Some(self.focus), len, backwards).unwrap();
        }
    }
    pub fn click(&mut self, row: usize, size: Size, history: &History) {
        let matches = self.matches(history);
        let capacity = self.capacity(size, history);
        if (1..=capacity).contains(&row) {
            let index = visible_start(self.focus, matches.len(), capacity) + row - 1;
            if index < matches.len() { self.focus = index; }
        }
    }
    pub fn event(&mut self, event: Event, history: &mut History, size: Size) -> Outcome {
        let matches = self.matches(history);
        let current = matches.get(self.focus).copied();
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                KeyCode::Esc => return Outcome::Close,
                KeyCode::Enter if key.kind == KeyEventKind::Press => {
                    if let Some(i) = current { return Outcome::Paste(history.entries[i].text.clone()); }
                }
                KeyCode::Tab | KeyCode::BackTab => self.navigate(matches.len(),
                    key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT), 1),
                KeyCode::Up | KeyCode::Down => self.navigate(matches.len(), key.code == KeyCode::Up, 1),
                KeyCode::PageUp | KeyCode::PageDown => self.navigate(matches.len(), key.code == KeyCode::PageUp, self.capacity(size, history)),
                KeyCode::Char('p') if key.modifiers == KeyModifiers::CONTROL && key.kind == KeyEventKind::Press => {
                    if let Some(i) = current { history.entries[i].pinned = !history.entries[i].pinned; }
                }
                KeyCode::Char('k') if key.kind == KeyEventKind::Press && key.modifiers == KeyModifiers::CONTROL => {
                    history.clear();
                    self.change_query();
                    self.message = "Unpinned history cleared".into();
                }
                KeyCode::Delete if key.kind == KeyEventKind::Press && key.modifiers.is_empty() => {
                    if let Some(i) = current { history.entries.remove(i); self.focus = self.focus.min(matches.len().saturating_sub(2)); }
                }
                KeyCode::Backspace => {
                    if let Some((at, _)) = self.query.grapheme_indices(true).last() {
                        self.query.truncate(at);
                        self.change_query();
                    }
                }
                KeyCode::Char(c) if !c.is_control() && (key.modifiers - KeyModifiers::SHIFT).is_empty() => {
                    if self.query.len() + c.len_utf8() <= QUERY_BYTES {
                        self.query.push(c);
                        self.change_query();
                    }
                }
                _ => {}
            },
            Event::Paste(text) | Event::Text(text) => {
                for c in text.chars().filter(|c| !c.is_control()) {
                    if self.query.len() + c.len_utf8() > QUERY_BYTES { break; }
                    self.query.push(c);
                }
                self.change_query();
            }
            Event::Mouse(mouse) => match mouse.kind {
                MouseEventKind::ScrollUp => self.navigate(matches.len(), true, 3),
                MouseEventKind::ScrollDown => self.navigate(matches.len(), false, 3),
                _ => {}
            },
            _ => {}
        }
        Outcome::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_empty_or_filtered_out_has_no_action_controls() {
        let mut history = History::default();
        let mut picker = Picker::default();
        let size = Size { width: 120, height: 32 };
        let empty = picker.lines(&history, size);
        assert_eq!(empty.lines, ["Clipboard history: ", "Empty"]);
        assert!(empty.spans.is_empty());
        history.record("one".into(), Source::Copy);
        picker.event(Event::Text("zzz".into()), &mut history, size);
        let filtered = picker.lines(&history, size);
        assert_eq!(filtered.lines, ["Clipboard history: zzz", "No matches"]);
        assert!(filtered.spans.is_empty());
        assert!(matches!(picker.event(Event::Key(crate::interaction::events::KeyEvent::new(
            KeyCode::Enter, KeyModifiers::NONE)), &mut history, size), Outcome::Stay));
        assert_eq!(history.texts(), ["one"]);
    }

    #[test]
    fn history_focus_moves_with_tab_and_arrows_and_paste_uses_the_focused_entry() {
        let mut history = History::default();
        for text in ["old", "middle", "new"] { history.record(text.into(), Source::Copy); }
        let mut picker = Picker::default();
        let size = Size { width: 120, height: 32 };
        let focus = |rows: &menu::Rows| rows.spans.iter()
            .filter(|s| s.role == menu::Role::PickerFocus).map(|s| s.row).collect::<Vec<_>>();
        let key = |code| Event::Key(crate::interaction::events::KeyEvent::new(code, KeyModifiers::NONE));
        assert_eq!(focus(&picker.lines(&history, size)), [1]);
        for (code, row) in [(KeyCode::Tab, 2), (KeyCode::Down, 3), (KeyCode::BackTab, 2), (KeyCode::Up, 1), (KeyCode::Down, 2)] {
            assert!(matches!(picker.event(key(code), &mut history, size), Outcome::Stay));
            assert_eq!(focus(&picker.lines(&history, size)), [row]);
        }
        assert!(matches!(picker.event(key(KeyCode::Enter), &mut history, size),
            Outcome::Paste(value) if value.as_ref() == "middle"));
    }

    #[test]
    fn history_picker_is_bounded_and_whitespace_has_visible_preview() {
        let mut history = History::default();
        for n in 0..30 {
            history.record(format!("example {n}").into(), Source::Copy);
        }
        history.record("   ".into(), Source::Delete);
        let picker = Picker::default();
        let size = Size { width: 120, height: 50 };
        let rows = picker.lines(&history, size);
        assert!(rows.lines[1].contains("␠␠␠"));
        assert_eq!(rows.lines.len(), MAX_VISIBLE_RESULTS + 4);
        assert!(rows.lines[MAX_VISIBLE_RESULTS + 1].is_empty());
        assert!(rows.lines[MAX_VISIBLE_RESULTS + 2].contains("1/31"));
    }

    #[test]
    fn deletion_extension_never_modifies_pinned_entries_and_deduplicates_whole_run() {
        let mut history = History::default();
        history.record("abc".into(), Source::Copy);
        history.entries[0].pinned = true;
        history.record("c".into(), Source::Delete);
        assert!(history.extend_delete("b", true));
        assert!(history.extend_delete("a", true));
        assert_eq!(history.texts(), vec!["abc"]);
        assert!(history.entries[0].pinned);
        assert!(!history.extend_delete("x", true));
        assert_eq!(history.texts(), vec!["abc"]);
    }

    #[test]
    fn bounded_recency_deduplication_and_pinned_entries() {
        let mut h = History::default();
        h.record_bounded("one".into(), Source::Copy, 2, 6);
        h.entries[0].pinned = true;
        h.record_bounded("one".into(), Source::Cut, 2, 6);
        assert!(h.entries[0].pinned);
        assert_eq!(h.entries[0].source, Source::Cut);
        h.record_bounded("two".into(), Source::Delete, 2, 6);
        h.record_bounded("abc".into(), Source::System, 2, 6);
        assert_eq!(h.entries[0].text.as_ref(), "abc");
        assert_eq!(h.entries[1].text.as_ref(), "one");
        h.record_bounded("long".into(), Source::Copy, 2, 6);
        assert!(!h.notice.is_empty());
        assert_eq!(h.entries.len(), 2);
        h.clear();
        assert_eq!(h.entries.len(), 1);
        assert_eq!(h.entries[0].text.as_ref(), "one");
    }
}
