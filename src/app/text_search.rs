//! Shared search interaction and one cancellable worker, independent of host.
use crate::{
    commands::Direction,
    document::{Document, DocumentSnapshot, DocumentVersion, Selection, SelectionSet},
    interaction::events::{Event, KeyCode, KeyEventKind, KeyModifiers},
    search::{Literal, LiteralOptions, Results, ScanState, Scope},
    text::ByteRange,
};
use std::{
    sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, TryRecvError}},
    thread,
};
use unicode_segmentation::UnicodeSegmentation;

const MAX_MATCHES: usize = 100_000;
const MAX_QUERY: usize = 4096;
const MAX_HISTORY: usize = 50;
type Scan = Result<Results, String>;

struct Session {
    snapshot: DocumentSnapshot,
    scope: Scope,
    query: String,
    result: Option<Scan>,
}
struct Worker {
    cancelled: Arc<AtomicBool>,
    receiver: Receiver<Scan>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

struct Field {
    caret: usize,
    selected: bool,
    history: Option<usize>,
    select_on_accept: bool,
    waiting_accept: bool,
}

#[derive(Default)]
pub(super) struct Search {
    current: Option<Session>,
    previous: Option<Session>,
    field: Option<Field>,
    worker: Option<Worker>,
    history: Vec<String>,
}

pub(super) enum Outcome {
    Stay,
    Cancel,
    Accept { select: bool },
}

impl Search {
    pub const LABEL: &'static str = "Search: ";
    pub fn editing(&self) -> bool { self.field.is_some() }
    pub fn active(&self) -> bool { self.current.is_some() }
    pub fn loading(&self) -> bool {
        self.worker.is_some() || self.current.as_ref().is_some_and(|s|
            !s.query.is_empty() && s.result.is_none())
    }
    fn cancel_worker(&self) {
        if let Some(worker) = &self.worker {
            worker.cancelled.store(true, Ordering::Relaxed);
        }
    }
    pub fn clear(&mut self) {
        self.cancel_worker();
        self.current = None;
        self.previous = None;
        self.field = None;
    }
    /// Invalidation also covers external reload, undo and buffer switching.
    pub fn validate(&mut self, version: Option<DocumentVersion>) -> bool {
        if self.current.as_ref().is_some_and(|s| Some(s.snapshot.version()) != version) {
            self.clear();
            true
        } else { false }
    }
    pub fn open(&mut self, document: &Document, selections: &SelectionSet, select: bool)
        -> crate::document::Result<()>
    {
        let snapshot = document.snapshot();
        let scope = Scope::capture(&snapshot, selections)?;
        self.cancel_worker();
        self.previous = self.current.take();
        let query = self.history.last().cloned().unwrap_or_default();
        self.field = Some(Field {
            caret: query.len(), selected: !query.is_empty(), history: None, select_on_accept: select, waiting_accept: false,
        });
        self.current = Some(Session { snapshot, scope, query, result: None });
        Ok(())
    }
    pub fn cancel(&mut self) {
        self.cancel_worker();
        self.current = self.previous.take();
        self.field = None;
    }
    pub fn accept(&mut self) {
        if let Some(session) = &self.current {
            if !session.query.is_empty() {
                self.history.retain(|q| q != &session.query);
                self.history.push(session.query.clone());
                if self.history.len() > MAX_HISTORY { self.history.remove(0); }
            }
        }
        self.previous = None;
        self.field = None;
        if self.current.as_ref().is_some_and(|s| s.query.is_empty()) { self.clear(); }
    }

    /// Keep a single worker, even during rapid typing. The cancelled job
    /// releases the immutable snapshot before a newer job is started.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if let Some(worker) = &self.worker {
            let received = match worker.receiver.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => Some(Err("Search worker unavailable".into())),
                Err(TryRecvError::Empty) => None,
            };
            if let Some(result) = received {
                let cancelled = worker.cancelled.load(Ordering::Relaxed);
                self.worker = None;
                if !cancelled && let Some(session) = &mut self.current {
                    session.result = Some(result);
                    changed = true;
                }
            }
        }
        if self.worker.is_none()
            && let Some(session) = &mut self.current
            && !session.query.is_empty() && session.result.is_none()
        {
            let snapshot = session.snapshot.clone();
            let scope = session.scope.clone();
            let query = session.query.clone();
            let cancelled = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&cancelled);
            let (sender, receiver) = mpsc::channel();
            match thread::Builder::new().name("edutor-search".into()).spawn(move || {
                let result = Literal::new(&query, LiteralOptions::default())
                    .collect(&snapshot, &scope, MAX_MATCHES, || flag.load(Ordering::Relaxed))
                    .map_err(|error| error.to_string());
                let _ = sender.send(result);
            }) {
                Ok(_) => self.worker = Some(Worker { cancelled, receiver }),
                Err(error) => session.result = Some(Err(error.to_string())),
            }
            changed = true;
        }
        changed
    }

    pub fn result(&self) -> Option<&Results> {
        self.current.as_ref()?.result.as_ref()?.as_ref().ok()
    }
    pub fn matches(&self, version: DocumentVersion) -> &[ByteRange] {
        self.result().filter(|r| r.version() == version).map_or(&[], Results::matches)
    }
    pub fn notice(&self) -> String {
        let Some(session) = &self.current else { return "No search".into(); };
        if session.query.is_empty() { return "Type a search expression".into(); }
        match &session.result {
            None => "Searching…".into(),
            Some(Err(error)) => format!("Search failed: {error}"),
            Some(Ok(r)) => match r.state() {
                ScanState::Complete => format!("{} matches", r.matches().len()),
                ScanState::Cancelled => "Search cancelled".into(),
                ScanState::LimitReached => format!("More than {MAX_MATCHES} matches; narrow the search"),
            },
        }
    }
    pub fn ready_to_accept(&self) -> Option<bool> {
        let field = self.field.as_ref()?;
        (field.waiting_accept && self.current.as_ref()?.result.is_some()).then_some(field.select_on_accept)
    }
    pub fn lines(&self) -> Vec<String> {
        let session = self.current.as_ref().expect("search input");
        vec![format!("{}{}", Self::LABEL, session.query), self.notice(), String::new(),
             "Enter: accept   Esc: cancel   ↑↓: history".into()]
    }
    pub fn caret(&self) -> usize { self.field.as_ref().map_or(0, |f| f.caret) }
    pub fn field_selected(&self) -> bool { self.field.as_ref().is_some_and(|f| f.selected) }

    pub fn event(&mut self, event: Event) -> Outcome {
        let field = self.field.as_mut().expect("search input");
        let session = self.current.as_mut().expect("search input");
        if field.waiting_accept {
            return if matches!(event, Event::Key(key) if key.code == KeyCode::Esc && key.kind != KeyEventKind::Release) {
                Outcome::Cancel
            } else { Outcome::Stay };
        }
        let before = session.query.clone();
        let query = &mut session.query;
        let insert = |field: &mut Field, query: &mut String, value: &str| {
            let value: String = value.chars().filter(|ch| !ch.is_control()).collect();
            let remaining = if field.selected { 0 } else { query.len() };
            if value.len() > MAX_QUERY.saturating_sub(remaining) { return; }
            if field.selected { query.clear(); field.caret = 0; field.selected = false; }
            query.insert_str(field.caret, &value);
            field.caret += value.len();
            field.history = None;
        };
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                let plain = key.modifiers.is_empty();
                match key.code {
                    KeyCode::Esc => return Outcome::Cancel,
                    KeyCode::Enter if plain => {
                        // Do not close the field before the scan has settled.
                        // A following edit must never act on an unfinished set.
                        if query.is_empty() || session.result.is_some() {
                            return Outcome::Accept { select: field.select_on_accept };
                        }
                        field.waiting_accept = true;
                    }
                    KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End if plain => {
                        field.caret = match key.code {
                            KeyCode::Home => 0,
                            KeyCode::End => query.len(),
                            KeyCode::Left if field.selected => 0,
                            KeyCode::Right if field.selected => query.len(),
                            KeyCode::Left => query[..field.caret].grapheme_indices(true).last().map_or(0, |(i, _)| i),
                            _ => field.caret + query[field.caret..].graphemes(true).next().map_or(0, str::len),
                        };
                        field.selected = false;
                    }
                    KeyCode::Backspace | KeyCode::Delete if plain => {
                        if field.selected {
                            query.clear(); field.caret = 0; field.selected = false;
                        } else if key.code == KeyCode::Backspace {
                            let start = query[..field.caret].grapheme_indices(true).last().map_or(0, |(i, _)| i);
                            query.drain(start..field.caret);
                            field.caret = start;
                        } else {
                            let end = field.caret + query[field.caret..].graphemes(true).next().map_or(0, str::len);
                            query.drain(field.caret..end);
                        }
                        field.history = None;
                    }
                    KeyCode::Up | KeyCode::Down if plain && !self.history.is_empty() => {
                        let len = self.history.len();
                        let index = if key.code == KeyCode::Up {
                            field.history.map_or(len - 1, |i| i.saturating_sub(1))
                        } else { field.history.map_or(len - 1, |i| (i + 1).min(len - 1)) };
                        *query = self.history[index].clone();
                        field.caret = query.len(); field.selected = true; field.history = Some(index);
                    }
                    KeyCode::Char('a') if key.modifiers == KeyModifiers::CONTROL => {
                        field.selected = true; field.caret = query.len();
                    }
                    KeyCode::Char(ch) if !ch.is_control() && (key.modifiers - KeyModifiers::SHIFT).is_empty() => {
                        insert(field, query, &ch.to_string());
                    }
                    _ => {}
                }
            }
            Event::Paste(value) | Event::Text(value) => insert(field, query, &value),
            _ => {}
        }
        if *query != before {
            session.result = None;
            self.cancel_worker();
        }
        Outcome::Stay
    }

    pub fn selections(&self, document: &Document, original: &SelectionSet, direction: Option<Direction>)
        -> crate::document::Result<Option<SelectionSet>>
    {
        let Some(result) = self.result() else { return Ok(None); };
        if direction.is_none() { return result.select_all(document); }
        if result.version() != document.version() || result.state() != ScanState::Complete
            || result.matches().is_empty() { return Ok(None); }
        let direction = direction.unwrap();
        let selection = original.primary();
        let matches = result.matches();
        let range = selection.range();
        let exact = !selection.is_caret() && matches.binary_search_by_key(&range.start(), |r| r.start())
            .is_ok_and(|i| matches[i] == range);
        let hit = if exact {
            result.next(document, range.start(), direction)?
        } else {
            let i = match direction {
                Direction::Forward => matches.partition_point(|r| r.start() < selection.head) % matches.len(),
                Direction::Backward => {
                    let i = matches.partition_point(|r| r.start() <= selection.head);
                    if i == 0 { matches.len() - 1 } else { i - 1 }
                }
            };
            Some(Selection::new(matches[i].start(), matches[i].end()))
        };
        hit.map(|s| SelectionSet::single(document.text(), s)).transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document::{DocumentId, HistoryLimits}, text::TextBuffer};
    use std::time::{Duration, Instant};

    fn settle(search: &mut Search) {
        let start = Instant::now();
        while search.loading() {
            search.tick();
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn rapid_query_changes_never_publish_cancelled_results() {
        let doc = Document::new(DocumentId(1), TextBuffer::from("a b a"), HistoryLimits::default());
        let mut search = Search::default();
        search.open(&doc, &SelectionSet::default(), false).unwrap();
        search.event(Event::Text("a".into()));
        search.tick();
        search.event(Event::Text("z".into()));
        search.tick();
        search.event(Event::Key(crate::interaction::events::KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE)));
        search.event(Event::Key(crate::interaction::events::KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE)));
        search.event(Event::Text("b".into()));
        settle(&mut search);
        assert_eq!(search.matches(doc.version()), &[ByteRange::from_bytes(2, 3).unwrap()]);
        search.accept();
        search.open(&doc, &SelectionSet::default(), false).unwrap();
        assert!(search.field_selected());
        search.event(Event::Text("a".into()));
        search.tick();
        search.cancel();
        settle(&mut search);
        assert_eq!(search.matches(doc.version()), &[ByteRange::from_bytes(2, 3).unwrap()]);
        assert!(search.validate(None));
        assert!(search.matches(doc.version()).is_empty());
    }
}
