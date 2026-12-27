//! One searchable help list, derived from actual profile bindings and the
//! palette catalog. Informational only: no executable actions.
use super::{
    frame::overlay_capacity,
    input::{self, Profile},
    layout::{Size, fit},
    menu,
    palette::{self, Id},
};
use crate::interaction::events::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind};
use crate::{
    interaction::{bindings::by_id, keymap::Keymap},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EntryId {
    Keys(&'static str),
    Binding(&'static str),
    Visual(&'static str),
    Palette(Id, bool),
    OpenPalette,
    Profile,
}

pub(super) type Entry = super::search_list::Entry<EntryId>;
type Row = super::search_list::Row<EntryId>;
use super::search_list::{self, Browse, compact, shortcut_rank};
#[cfg(test)]
use super::search_list::{DESCRIPTION_RANK, description_score};
pub(super) use super::search_list::width;
use super::search_list::capacity;

fn catalog(profile: Profile, keymap: &Keymap) -> Vec<Entry> {
    let mut entries = input::help(profile, keymap);
    let palette_key = keymap.key(profile, by_id("ui.palette").unwrap());
    entries.extend([
        Entry::new(
            input::palette_description(profile),
            palette_key,
            EntryId::OpenPalette,
        ),
        Entry::new("Switch profile: Classic, EduSel, Vim", "F4", EntryId::Profile),
    ]);
    // A deliberately small set of basic document commands and access to
    // history. All other named commands remain in the executable palette.
    // Prefer the effective direct binding over a redundant command reference.
    let commands = [
        (Id::Open, true),
        (Id::New, false),
        (Id::Save, false),
        (Id::Save, true),
        (Id::Close, false),
        (Id::ForceClose, false),
        (Id::Quit, false),
        (Id::ForceQuit, false),
        (Id::SaveClose, false),
        (Id::SaveQuit, false),
        (Id::Next, false),
        (Id::Previous, false),
        (Id::History, false),
        (Id::Tutorial, false),
    ];
    if profile != Profile::Classic {
        let id = if profile == Profile::EduSel {
            "navigate.document.start"
        } else {
            "navigate.document.end"
        };
        let key = keymap.key(profile, by_id(id).unwrap());
        let default = if profile == Profile::EduSel {
            "gg"
        } else {
            "G"
        };
        let description = if profile == Profile::EduSel {
            "Go to absolute line N (e.g. 10gg)"
        } else {
            "Go to absolute line N (e.g. 10G)"
        };
        let mut entry = Entry::new(
            description,
            &format!("N{}", compact(key)),
            EntryId::Palette(Id::Goto, true),
        );
        if compact(key) != default {
            entry.display_description =
                Some(description.replace(&format!("10{default}"), &format!("10{}", compact(key))));
        }
        entries.push(entry);
    }
    for (id, args) in commands {
        if by_id(id.operation_id(args))
            .is_some_and(|binding| !keymap.key(profile, binding).is_empty())
        {
            continue;
        }
        let key = format!(
            "{}{}{}",
            if palette_key == ":" {
                ":".to_owned()
            } else {
                format!("{} ", compact(palette_key))
            },
            palette::name(id),
            if args {
                match id {
                    Id::Save => " filename",
                    _ => "",
                }
            } else {
                ""
            }
        );
        entries.push(
            Entry::new(palette::description(id, args), &key, EntryId::Palette(id, args))
                .with_family(palette::family(id, args))
                .with_aliases(palette::description_aliases(id)),
        );
    }
    entries
}


fn named_reference(entry: &Entry) -> bool {
    matches!(entry.identity, EntryId::Palette(id, _) if id != Id::Goto)
}

fn action_order(entry: &Entry) -> u8 {
    match entry.identity {
        EntryId::OpenPalette => 0,
        EntryId::Profile => 1,
        _ => search_list::action_order(entry.description),
    }
}

#[derive(Default)]
pub(super) struct Help {
    keymap: Keymap,
    query: String,
    browse: Browse,
}
pub(super) enum Outcome {
    Stay,
    Close,
}
impl Help {
    pub fn with_keymap(mut self, keymap: &Keymap) -> Self {
        self.keymap = keymap.clone();
        self
    }
    pub fn set_keymap(&mut self, keymap: &Keymap) {
        self.keymap = keymap.clone();
        self.reset_navigation();
    }
    fn reset_navigation(&mut self) {
        self.browse.reset();
    }
    fn rows(&self, profile: Profile) -> Vec<Row> {
        self.search(profile).0
    }
    fn palette_key(&self, profile: Profile) -> String {
        compact(self.keymap.key(profile, by_id("ui.palette").unwrap()))
    }
    fn search(&self, profile: Profile) -> (Vec<Row>, &str) {
        search_list::search(catalog(profile, &self.keymap), &self.query,
            Some(&self.palette_key(profile)), action_order, named_reference)
    }
    fn append(&mut self, value: &str) {
        const QUERY_BYTES: usize = 4096;
        for ch in value.chars().filter(|ch| !ch.is_control()) {
            if self.query.len() + ch.len_utf8() > QUERY_BYTES { break; }
            self.query.push(ch);
        }
        self.reset_navigation();
    }
    fn type_key(&mut self, token: &str, profile: Profile, replace: bool) {
        // Recognize a continuation of a displayed multi-key shortcut
        // (e.g. actual Space then h, or a remapped Ctrl+k then k).
        if !self.query.is_empty() && !self.query.ends_with(' ') {
            let spaced = format!("{} {token}", self.query);
            if catalog(profile, &self.keymap).iter().any(|e| shortcut_rank(&e.shortcut, &spaced).is_some()) {
                self.append(" ");
                self.append(token);
                return;
            }
        }
        // A directly reported modified/function key starts a fresh search
        // rather than being appended to an unrelated descriptive phrase.
        if replace { self.query.clear(); }
        self.append(token);
    }
    fn navigate(&mut self, profile: Profile, size: Size, amount: usize, backwards: bool) {
        let len = self.rows(profile).len();
        self.browse.navigate(len, capacity(size), amount, backwards, false);
    }
    pub fn event(&mut self, event: Event, profile: Profile, size: Size) -> Outcome {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                let plain = key.modifiers.is_empty();
                match key.code {
                    KeyCode::Esc | KeyCode::F(1) if key.kind == KeyEventKind::Press => return Outcome::Close,
                    KeyCode::Backspace if plain => { self.query.pop(); self.reset_navigation(); }
                    KeyCode::Delete if plain => { self.query.clear(); self.reset_navigation(); }
                    KeyCode::Up | KeyCode::Down if plain => self.navigate(profile, size, 1, key.code == KeyCode::Up),
                    KeyCode::PageUp | KeyCode::PageDown if plain => self.navigate(profile, size, capacity(size), key.code == KeyCode::PageUp),
                    KeyCode::Home if plain => { let len = self.rows(profile).len(); self.browse.set_focus(0, len, capacity(size)); },
                    KeyCode::End if plain => {
                        let len = self.rows(profile).len();
                        self.browse.set_focus(len.saturating_sub(1), len, capacity(size));
                    },
                    KeyCode::Tab | KeyCode::BackTab => self.navigate(profile, size, 1, key.code == KeyCode::BackTab || key.modifiers.contains(KeyModifiers::SHIFT)),
                    KeyCode::Enter if plain => {} // deliberately not an action
                    KeyCode::Char(' ') if plain && self.query.is_empty() => self.append("Space"),
                    KeyCode::Char(ch) if !ch.is_control() && (key.modifiers - KeyModifiers::SHIFT).is_empty() => {
                        self.type_key(&ch.to_string(), profile, false);
                    }
                    _ if key.kind == KeyEventKind::Press => {
                        // A reported modified key is search text, not an
                        // invocation. Physical Space remains textual above.
                        let token = if key.code == KeyCode::F(4) && plain {
                            Some("F4".into())
                        } else {
                            input::key_name(key)
                        };
                        if let Some(token) = token { self.type_key(&token, profile, true); }
                    }
                    _ => {}
                }
            }
            Event::Paste(text) | Event::Text(text) => self.append(&text),
            Event::Mouse(mouse) => match mouse.kind {
                MouseEventKind::ScrollUp => self.navigate(profile, size, 3, true),
                MouseEventKind::ScrollDown => self.navigate(profile, size, 3, false),
                _ => {}
            },
            _ => {}
        }
        Outcome::Stay
    }
    pub fn label(&self, profile: Profile) -> String {
        format!("{} | Help  ·  Search: ", profile.name())
    }
    pub fn caret(&self) -> usize { self.query.len() }
    pub fn lines(&self, profile: Profile, size: Size) -> menu::Rows {
        let (rows, effective) = self.search(profile);
        let mut out = menu::Rows::default();
        out.push(format!("{}{}", self.label(profile), self.query));
        let cap = capacity(size);
        let top = self.browse.viewport_top(rows.len(), cap);
        search_list::append_rows(&mut out, &rows, effective, Some(&self.palette_key(profile)),
            size, top, cap, self.browse.focus);
        let footer = if !effective.is_empty() && effective != self.query {
            format!("Read-only  Match: {}  Delete: clear  Esc/F1: close", fit(effective, 24))
        } else {
            "Read-only  ↑↓/PgUp/PgDn: scroll  Delete: clear  Esc/F1: close".into()
        };
        out.footer([footer]);
        out
    }
}
pub(super) fn prefix(prefix: &str, items: Vec<(String, String)>, size: Size) -> Vec<String> {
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
            .take(overlay_capacity(size).saturating_sub(2).max(1))
            .map(|(key, desc)| format!("{:<key_width$}  {desc}", fit(&key, key_width))),
    );
    rows
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::interaction::events::KeyEvent;

    const SIZE: Size = Size { width: 120, height: 32 };
    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn shortcut_matches_are_complete_and_precede_description_matches() {
        let mut h = Help::default();
        for (query, expected) in [
            ("gg", "gg"), ("ge", "ge"), ("gb", "gb"), ("gf", "gf"), ("g", "gg"),
            ("mi", "mi"), ("ma", "ma"),
            ("u", "u"), ("U", "U"), ("x", "x"), ("X", "X"),
            ("p", "p"), ("P", "P"), ("Space p", "Space p"), ("Space P", "Space P"),
        ] {
            h.query = query.into();
            let rows = h.rows(Profile::EduSel);
            assert_eq!(rows[0].label, expected, "{query}");
            let actual: Vec<_> = rows.iter().filter(|r| matches!(r.match_rank, Some(0..=4)))
                .map(|r| r.label.as_str()).collect();
            let catalog = catalog(Profile::EduSel, &h.keymap);
            let expected: Vec<_> = catalog.iter().filter(|e| shortcut_rank(&e.shortcut, query).is_some())
                .map(|e| e.shortcut.as_str()).collect();
            assert_eq!(actual.len(), expected.len());
            assert!(expected.iter().all(|key| actual.contains(key)));
            assert!(rows.iter().take(actual.len()).all(|r| matches!(r.match_rank, Some(0..=4))));
            assert!(rows.iter().skip(actual.len()).all(|r| !matches!(r.match_rank, Some(0..=4))));
            let painted = h.lines(Profile::EduSel, SIZE);
            assert!(painted.spans.iter().any(|s| s.row == 1
                && &painted.lines[1][s.range.clone()] == query));
        }
        // Smart case changes only ranking/prefix highlighting, not membership.
        h.query = "p".into();
        let lower = h.rows(Profile::EduSel);
        assert!(lower.iter().any(|r| r.label == "P" && r.match_rank == Some(1)));
        let painted = h.lines(Profile::EduSel, SIZE);
        assert!(painted.spans.iter().any(|s| s.row == 2
            && &painted.lines[2][s.range.clone()] == "P"));
        h.query = "P".into();
        let upper = h.rows(Profile::EduSel);
        assert_eq!(upper[0].label, "P");
        assert_eq!(upper[1].label, "p");
        assert_eq!(upper[1].match_rank, Some(2));
        for label in ["PageDown", "PageUp"] {
            let row = upper.iter().find(|r| r.label == label).unwrap();
            assert_eq!(row.match_rank, Some(3));
        }
        assert_eq!(shortcut_rank("paste", "P"), Some(4));
        assert_eq!(shortcut_rank("Space P", "Space p"), Some(1));
        assert_eq!(shortcut_rank("Space p", "Space P"), Some(2));
    }

    #[test]
    fn search_keeps_complete_action_groups_and_highlights_them() {
        let mut h = Help::default();
        let profile = Profile::EduSel;
        let default = h.rows(profile);
        h.query = ":ope".into();
        let rows = h.rows(profile);
        let matching: Vec<_> = rows.iter().filter(|r| r.match_rank.is_some())
            .map(|r| r.label.as_str()).collect();
        assert_eq!(matching, [":o", ":new", ":"]);
        assert_eq!(rows.len(), default.len());
        let painted = h.lines(profile, SIZE);
        for index in 1..=3 {
            assert!(painted.spans.iter().any(|span| span.row == index
                && &painted.lines[span.row][span.range.clone()] == "Ope"));
        }
        // Opening a file and inserting a new text line are distinct action
        // groups. Keep the actual o/O bindings and do not duplicate them.
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            h.query = ":ope".into();
            let open_rows = h.rows(profile);
            assert!(open_rows.iter().filter(|r| r.match_rank.is_some())
                .all(|r| r.description.starts_with("Open")));
            h.query = "insert".into();
            let insert_rows = h.rows(profile);
            for (label, description) in if profile == Profile::Classic {
                [("Ctrl+Enter", "Insert line below"), ("Ctrl+Shift+Enter", "Insert line above")]
            } else {
                [("o", "Insert line below"), ("O", "Insert line above")]
            } {
                assert!(insert_rows.iter().any(|r| r.label == label
                    && r.description == description && r.match_rank.is_some()));
            }
        }
        // Keep the already useful Close/Open/Save grouping of "file".
        h.query = "file".into();
        let rows = h.rows(profile);
        let labels: Vec<_> = rows.iter().take(8).map(|r| r.label.as_str()).collect();
        assert_eq!(labels, [":q", ":q!", ":o", ":new", ":w", ":w filename", ":wq", ":wqa"]);

        for profile in [Profile::EduSel, Profile::Vim, Profile::Classic] {
            h.query = "go to".into();
            let labels: Vec<_> = h.rows(profile).iter().filter(|r| r.match_rank.is_some())
                .map(|r| r.label.clone()).collect();
            assert!(!labels.is_empty());
            for query in ["got", "goto"] {
                h.query = query.into();
                let rows = h.rows(profile);
                let actual: Vec<_> = rows.iter().filter(|r| r.match_rank.is_some())
                    .map(|r| r.label.clone()).collect();
                assert_eq!(actual, labels);
            }
            let painted = h.lines(profile, SIZE);
            assert!(painted.spans.iter().any(|span|
                &painted.lines[span.row][span.range.clone()] == "Go to"));
        }
    }

    #[test]
    fn word_prefix_and_case_variants_win_over_inside_word_hits() {
        let mut h = Help::default();
        let profile = Profile::EduSel;
        h.query = "ne".into();
        let rows = h.rows(profile);
        assert!(rows[0].description.contains("new") || rows[0].description.contains("next"));
        let strong = rows.iter().filter(|r| r.match_rank == Some(DESCRIPTION_RANK + 2))
            .map(|r| r.label.as_str()).collect::<Vec<_>>();
        assert!(strong.contains(&":new"));
        assert!(strong.contains(&"gn"));
        assert!(rows.iter().take(strong.len()).all(|r| r.match_rank == Some(DESCRIPTION_RANK + 2)));
        let weak = rows.iter().filter(|r| r.match_rank == Some(DESCRIPTION_RANK + 3))
            .collect::<Vec<_>>();
        assert!(!weak.is_empty());
        assert!(weak.windows(2).all(|pair| pair[0].match_position <= pair[1].match_position));
        assert_eq!(description_score("Go to line end", "ne"), Some((3, 8)));
        assert_eq!(description_score("Open new file", "ne"), Some((2, 5)));
        for (query, expected) in [("X", ["X", "x"]), ("x", ["x", "X"])] {
            h.query = query.into();
            let rows = h.rows(profile);
            assert_eq!([rows[0].label.as_str(), rows[1].label.as_str()], expected);
            let painted = h.lines(profile, SIZE);
            for (i, label) in expected.iter().enumerate() {
                assert!(painted.spans.iter().any(|span| span.row == i + 1
                    && &painted.lines[span.row][span.range.clone()] == *label));
            }
        }
    }

    #[test]
    fn colon_promotes_only_effective_palette_references_in_each_profile() {
        for profile in [Profile::EduSel, Profile::Classic, Profile::Vim] {
            let mut h = Help::default();
            let default = h.rows(profile);
            h.query = ":".into();
            let rows = h.rows(profile);
            assert_eq!(rows.len(), default.len());
            assert_eq!(rows[0].entry.identity, EntryId::OpenPalette);
            let labels: Vec<_> = rows.iter().filter(|r| r.match_rank.is_some())
                .map(|r| r.label.as_str()).collect();
            let prefix = h.palette_key(profile);
            assert!(labels.iter().all(|label| label.starts_with(&prefix)));
            assert!(!labels.contains(&"F4"));
            assert!(!labels.contains(&"Ctrl+u"));
            let expected: Vec<_> = default.iter().filter(|r| r.label.starts_with(&prefix))
                .map(|r| r.label.as_str()).collect();
            assert_eq!(labels.len(), expected.len());
            assert!(expected.iter().all(|label| labels.contains(label)));
            if profile == Profile::EduSel {
                assert_eq!(labels, [":", ":q", ":q!", ":o", ":new", ":tutorial", ":qa", ":qa!",
                    ":w", ":w filename", ":wq", ":wqa"]);
            } else if profile == Profile::Classic {
                assert_eq!(labels, ["Ctrl+:", "Ctrl+: history", "Ctrl+: q!", "Ctrl+: o",
                    "Ctrl+: tutorial", "Ctrl+: qa", "Ctrl+: qa!", "Ctrl+: wq", "Ctrl+: wqa"]);
            }
            let painted = h.lines(profile, SIZE);
            for index in 1..=labels.len() {
                assert!(painted.spans.iter().any(|span| span.row == index
                    && &painted.lines[index][span.range.clone()] == prefix.as_str()));
            }
            let remaining: Vec<_> = rows.iter().skip(labels.len()).map(|r| r.label.as_str()).collect();
            let expected_remaining: Vec<_> = default.iter().map(|r| r.label.as_str())
                .filter(|label| !labels.contains(label)).collect();
            assert_eq!(remaining, expected_remaining);
            h.query = ":o".into();
            assert_eq!(h.rows(profile)[0].label, if profile == Profile::Classic { "Ctrl+: o" } else { ":o" });
        }
    }

    #[test]
    fn invalid_suffix_preserves_last_good_prefix_order_and_actual_match_spans() {
        for profile in [Profile::EduSel, Profile::Classic, Profile::Vim] {
            for (valid, suffix) in [("fil", "r"), ("ne", "🧪"), ("goto", "🧪"), (":ope", "🧪")] {
                let mut h = Help::default();
                h.event(Event::Text(valid.into()), profile, SIZE);
                let before = h.lines(profile, SIZE);
                let labels = h.rows(profile).into_iter().map(|r| r.label).collect::<Vec<_>>();
                assert!(!before.spans.is_empty());
                h.event(Event::Text(suffix.into()), profile, SIZE);
                assert_eq!(h.query, format!("{valid}{suffix}"));
                assert_eq!(h.search(profile).1, valid);
                assert_eq!(h.rows(profile).into_iter().map(|r| r.label).collect::<Vec<_>>(), labels);
                let after = h.lines(profile, SIZE);
                assert_eq!(after.lines.len(), before.lines.len());
                assert_eq!(after.lines[1..after.lines.len()-1], before.lines[1..before.lines.len()-1]);
                assert!(after.lines.last().unwrap().contains(&format!("Match: {valid}")));
                let signature = |rows: &menu::Rows| rows.spans.iter()
                    .map(|span| (span.row, span.range.clone(), span.role)).collect::<Vec<_>>();
                assert_eq!(signature(&after), signature(&before));
                h.event(key(KeyCode::Backspace), profile, SIZE);
                assert_eq!(h.query, valid);
                assert_eq!(h.lines(profile, SIZE).lines, before.lines);
                h.event(key(KeyCode::Delete), profile, SIZE);
                assert!(h.lines(profile, SIZE).spans.is_empty());
                h.event(Event::Text("🧪fil".into()), profile, SIZE);
                assert_eq!(h.search(profile).1, "");
                assert!(h.lines(profile, SIZE).spans.is_empty());
            }
        }
        // A large paste still falls back to the same prefix; no stale results
        // or unbounded retry over the entire pasted string.
        let mut h = Help::default();
        h.event(Event::Text(format!("fil{}", "🧪".repeat(2000))), Profile::Classic, SIZE);
        assert_eq!(h.search(Profile::Classic).1, "fil");
    }

    #[test]
    fn navigation_highlights_one_read_only_row_and_keeps_it_visible() {
        for profile in [Profile::EduSel, Profile::Classic, Profile::Vim] {
            let mut h = Help::default();
            h.query = "file".into();
            let focused = |rows: &menu::Rows| rows.spans.iter()
                .filter(|s| s.role == menu::Role::PickerFocus).map(|s| s.row).collect::<Vec<_>>();
            assert!(focused(&h.lines(profile, SIZE)).is_empty());
            for (code, row) in [(KeyCode::Tab, 1), (KeyCode::Down, 2), (KeyCode::Up, 1),
                (KeyCode::Enter, 1), (KeyCode::Down, 2), (KeyCode::BackTab, 1)] {
                assert!(matches!(h.event(key(code), profile, SIZE), Outcome::Stay));
                assert_eq!(focused(&h.lines(profile, SIZE)), [row]);
                assert_eq!(h.query, "file");
            }
            h.event(key(KeyCode::End), profile, SIZE);
            let small = Size { width: 90, height: 12 };
            let rows = h.lines(profile, small);
            assert_eq!(focused(&rows), [rows.lines.len() - 3]);
            assert!(rows.lines.len() <= overlay_capacity(small));
            h.event(key(KeyCode::Home), profile, small);
            assert_eq!(focused(&h.lines(profile, small)), [1]);
            h.event(key(KeyCode::Backspace), profile, small);
            assert_eq!(h.query, "fil");
            assert!(focused(&h.lines(profile, small)).is_empty());
        }
    }

    #[test]
    fn description_order_highlights_and_full_list_remain_stable() {
        for profile in [Profile::EduSel, Profile::Vim, Profile::Classic] {
            let mut h = Help::default();
            let default = h.rows(profile);
            let initial = h.lines(profile, SIZE);
            h.query = "sa".into();
            let rows = h.rows(profile);
            let expected = if profile == Profile::Classic {
                ["Ctrl+s", "Ctrl+Shift+s", "Ctrl+: wq", "Ctrl+: wqa"]
            } else {
                [":w", ":w filename", ":wq", ":wqa"]
            };
            let found: Vec<_> = rows.iter().filter(|r| r.match_rank.is_some())
                .map(|r| r.label.as_str()).collect();
            assert_eq!(found, expected);
            let expected_remainder: Vec<_> = default.iter()
                .filter(|r| !found.contains(&r.label.as_str())).map(|r| &r.label).collect();
            let remainder: Vec<_> = rows.iter().filter(|r| r.match_rank.is_none())
                .map(|r| &r.label).collect();
            assert_eq!(remainder, expected_remainder);
            let painted = h.lines(profile, SIZE);
            assert_eq!(painted.spans.len(), 4);
            assert_eq!(painted.lines.len(), initial.lines.len());
            assert!(painted.lines[1].trim_start().starts_with(expected[0]));
            assert!(painted.lines[painted.lines.len() - 2].is_empty());
            for code in [KeyCode::Enter, KeyCode::Tab, KeyCode::Down] {
                assert!(matches!(h.event(key(code), profile, SIZE), Outcome::Stay));
                assert_eq!(h.query, "sa");
            }
            h.reset_navigation();
            h.query = "close".into();
            let rows = h.rows(profile);
            assert_eq!(rows[0].description, "Close file");
            assert_eq!(rows[1].description, "Close file (discard changes)");
            assert_eq!(rows[2].description, "Close file after saving");
            assert_eq!(rows[3].description, "Close editor after saving all files");
            h.query = "🧪no-match".into();
            let rows = h.rows(profile);
            assert!(rows.iter().all(|r| r.match_rank.is_none()));
            assert_eq!(rows.iter().map(|r| &r.label).collect::<Vec<_>>(),
                       default.iter().map(|r| &r.label).collect::<Vec<_>>());
            let painted = h.lines(profile, SIZE);
            assert_eq!(painted.lines[1..], initial.lines[1..]);
            assert!(painted.spans.is_empty());
        }
    }

    #[test]
    fn basic_command_references_and_paste_have_no_duplicate_help_rows() {
        for profile in [Profile::Classic, Profile::EduSel, Profile::Vim] {
            let mut h = Help::default();
            let default = h.rows(profile);
            assert_eq!(default[0].entry.identity, EntryId::OpenPalette);
            assert_eq!(default[1].entry.identity, EntryId::Profile);
            for row in &default {
                if let EntryId::Palette(id, args) = row.entry.identity {
                    if id != Id::Goto {
                        assert!(!by_id(id.operation_id(args))
                            .is_some_and(|b| !h.keymap.key(profile, b).is_empty()));
                    }
                    assert!(!matches!(id, Id::Set | Id::Keys));
                }
            }
            if profile != Profile::Classic {
                let paste: Vec<_> = default.iter().filter(|r| r.description.starts_with("Paste"))
                    .map(|r| r.label.as_str()).collect();
                assert_eq!(paste, ["p", "P", "Space p", "Space P"]);
                assert!(default.iter().any(|r| r.label == "o"));
                assert!(default.iter().any(|r| r.label == "O"));
                h.query = ":op".into();
                let rows = h.rows(profile);
                assert_eq!(rows[0].label, ":o");
                assert_eq!(rows.len(), default.len());
                assert!(rows[0].match_rank.is_some());
            } else {
                assert!(default.iter().any(|r| r.label == "Ctrl+: history"));
            }
            // Leading action words stay together in the default list, with
            // the global palette/profile references deliberately pinned first.
            let mut seen = std::collections::BTreeSet::new();
            let mut last = "";
            for row in default.iter().skip(2) {
                let word = row.description.split_whitespace().next().unwrap();
                if word != last {
                    assert!(seen.insert(word), "split group {word}");
                    last = word;
                }
            }
        }
    }

    #[test]
    fn physical_shortcuts_search_without_leaving_help() {
        let mut h = Help::default();
        let profile = Profile::Classic;
        h.event(Event::Text("save as".into()), profile, SIZE);
        let ctrl = Event::Key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL | KeyModifiers::SHIFT));
        assert!(matches!(h.event(ctrl, profile, SIZE), Outcome::Stay));
        assert_eq!(h.query, "Ctrl+Shift+s");
        assert_eq!(h.rows(profile)[0].label, "Ctrl+Shift+s");
        assert!(matches!(h.event(key(KeyCode::F(4)), profile, SIZE), Outcome::Stay));
        assert_eq!(h.query, "F4");
        assert!(matches!(h.event(key(KeyCode::Enter), profile, SIZE), Outcome::Stay));
        h.event(key(KeyCode::Delete), profile, SIZE);
        h.event(key(KeyCode::Char(' ')), Profile::EduSel, SIZE);
        h.event(key(KeyCode::Char('h')), Profile::EduSel, SIZE);
        assert_eq!(h.query, "Space h");
        assert_eq!(h.rows(Profile::EduSel)[0].label, "Space h");
        assert!(matches!(h.event(key(KeyCode::Esc), profile, SIZE), Outcome::Close));
    }

    #[test]
    fn unfiltered_catalog_scrolls_and_editing_resets_viewport() {
        let mut h = Help::default();
        let size = Size { width: 100, height: 14 };
        let profile = Profile::EduSel;
        let entries = catalog(profile, &h.keymap);
        let rows = h.rows(profile);
        assert!(entries.iter().all(|entry| rows.iter().any(|row|
            row.entry.identity == entry.identity)));
        let initial = h.lines(profile, size);
        h.event(key(KeyCode::End), profile, size);
        assert!(h.browse.top > 0);
        let last = h.lines(profile, size);
        assert_ne!(last.lines[1], initial.lines[1]);
        assert!(last.lines.len() <= overlay_capacity(size));
        assert!(last.lines[last.lines.len() - 2].is_empty());
        h.event(key(KeyCode::Char('g')), profile, size);
        assert_eq!(h.browse.top, 0);
        assert_eq!(h.lines(profile, size).lines[0], format!("{}g", h.label(profile)));
    }
}
