//! Width-aware status line. Positions are human-readable, never byte offsets.
use super::{
    input::{Input, Mode, Profile},
    layout::fit,
    paths,
};
use crate::{
    commands::grapheme::Graphemes,
    document::{Document, DocumentVersion},
    text::ByteOffset,
};
use std::{path::Path, time::{Duration, Instant}};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Cache the logical grapheme column of the real display caret. Extremely
/// long physical lines are counted in bounded passes rather than blocking a
/// frame or showing an incorrect byte/viewport coordinate.
#[derive(Default)]
pub(super) struct Column {
    progress: Option<Progress>,
}
struct Progress {
    version: DocumentVersion,
    line_start: ByteOffset,
    target: ByteOffset,
    scanned: ByteOffset,
    count: u64,
    complete: bool,
}
impl Column {
    pub fn pending(&self) -> bool {
        self.progress.as_ref().is_some_and(|p| !p.complete)
    }

    pub fn position(&mut self, document: &Document, head: ByteOffset) -> super::layout::Result<String> {
        let text = document.text();
        let pos = text.byte_position(head)?;
        let start = ByteOffset::new(head.get() - pos.byte_column);
        let version = document.version();
        // Reuse a completed or partial prefix only within the same revision
        // and logical line, and never for a position before that prefix.
        if self.progress.as_ref().is_none_or(|p|
            p.version != version || p.line_start != start || p.scanned > head)
        {
            self.progress = Some(Progress {
                version, line_start: start, target: head, scanned: start, count: 0, complete: false,
            });
        }
        let p = self.progress.as_mut().expect("column progress initialized");
        if p.target != head {
            p.target = head;
            p.complete = false;
        }
        if !p.complete {
            let (scanned, n, complete) = Graphemes::new(text)?.column_prefix(p.scanned, head, 8192)?;
            p.scanned = scanned;
            p.count += n;
            p.complete = complete;
        }
        let column = if p.complete { (p.count + 1).to_string() } else { "…".into() };
        Ok(format!("Ln {}/{} Col {column}", pos.line.get() + 1, text.line_count()))
    }
}

/// Sample the system's local clock at most once per second; a redraw is
/// requested only when the displayed minute has changed.
pub(super) struct Clock {
    value: String,
    next: Instant,
}
impl Clock {
    pub fn new() -> Self {
        Self { value: chrono::Local::now().format("%H:%M").to_string(),
            next: Instant::now() + Duration::from_secs(1) }
    }
    pub fn value(&self) -> &str { &self.value }
    pub fn tick(&mut self) -> bool {
        if Instant::now() < self.next { return false; }
        self.next = Instant::now() + Duration::from_secs(1);
        let value = chrono::Local::now().format("%H:%M").to_string();
        if self.value == value { return false; }
        self.value = value;
        true
    }
}

pub(super) struct Status {
    pub text: String,
    pub mode_span: Option<(std::ops::Range<usize>, Mode)>,
    pub help_start: usize,
    pub column_span: Option<std::ops::Range<usize>>,
    pub clock_span: Option<std::ops::Range<usize>>,
}

fn width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}
fn short_path(path: Option<&Path>, budget: usize) -> String {
    let Some(path) = path else {
        return fit("[New file]", budget);
    };
    let absolute = if let Some(home) = paths::home()
        && let Ok(rest) = path.strip_prefix(home)
    {
        if rest.as_os_str().is_empty() {
            "~".to_owned()
        } else {
            format!("~/{}", rest.display())
        }
    } else {
        path.display().to_string()
    };
    let absolute = fit(&absolute, usize::MAX);
    if width(&absolute) <= budget {
        return absolute;
    }
    // Compute a lexical relative path, including sibling directories.
    let relative = std::env::current_dir()
        .ok()
        .and_then(|cwd| {
            let a: Vec<_> = cwd.components().collect();
            let b: Vec<_> = path.components().collect();
            let shared = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
            if shared == 0 {
                return None;
            }
            let mut relative = std::path::PathBuf::new();
            for _ in shared..a.len() {
                relative.push("..");
            }
            for component in &b[shared..] {
                relative.push(component.as_os_str());
            }
            Some(fit(&relative.display().to_string(), usize::MAX))
        })
        .filter(|relative| width(relative) < width(&absolute))
        .unwrap_or(absolute);
    if width(&relative) <= budget {
        return relative;
    }
    if budget == 0 {
        return String::new();
    }
    let mut used = 1;
    let mut start = relative.len();
    for (index, g) in relative.grapheme_indices(true).rev() {
        let w = width(g);
        if used + w > budget {
            break;
        }
        used += w;
        start = index;
    }
    format!("…{}", &relative[start..])
}

/// A failed explicit save must remain visible even if a persistent file
/// conflict already occupies the status bar. Other notices keep their priority.
pub(super) fn file_feedback(persistent: &str, action: &str) -> String {
    if persistent.is_empty() {
        action.to_owned()
    } else if action.is_empty() {
        persistent.to_owned()
    } else if action.starts_with("Save failed:") || action.starts_with("Save worker stopped;") {
        format!("{action}    {persistent}")
    } else {
        format!("{persistent}    {action}")
    }
}

pub(super) fn line(
    input: &Input,
    path: Option<&Path>,
    position: &str,
    notice: &str,
    columns: usize,
    clock: &str,
) -> Status {
    let total = columns.saturating_sub(1); // avoid terminal auto-wrap
    let margin = if total >= 30 { 2 } else { 0 };
    let help = "F1 Help";
    let help_start = total.saturating_sub(margin + help.len());
    let mut text = " ".repeat(margin);
    let mut mode_span = None;
    // Keep Help on the right, and reserve position before the path.
    let label = input.status();
    let min_left = margin
        + width(&label)
        + if notice.is_empty() {
            0
        } else {
            3 + width(notice).min(24)
        };
    let fits = |position: &str| !position.is_empty() && help_start >= width(position) + min_left + 4;
    let right = if fits(position) {
        format!("{position}    ")
    } else if let Some((line, _)) = position.split_once(" Col ")
        && fits(line)
    {
        format!("{line}    ")
    } else {
        String::new()
    };
    // Position is reserved first. The clock comes after it and yields to
    // feedback and a usable path field on narrow screens.
    let clock_width = width(clock) + 4;
    let show_clock = !clock.is_empty()
        && help_start.saturating_sub(width(&right)) >= min_left + clock_width + 8;
    let left_limit = help_start.saturating_sub(width(&right)
        + if show_clock { clock_width } else { 0 });
    if width(&text) + width(&label) <= left_limit {
        let start = text.len();
        text.push_str(&label);
        if input.profile != Profile::Classic {
            mode_span = Some((
                start + label.len() - input.mode.name().len()..start + label.len(),
                input.mode,
            ));
        }
    }
    // Feedback has priority over the path, but never displaces Help.
    let remaining = left_limit.saturating_sub(width(&text));
    let notice = fit(notice, remaining.saturating_sub(3));
    let reserved = if notice.is_empty() {
        0
    } else {
        width(&notice) + 3
    };
    let path_budget = remaining.saturating_sub(reserved + 3);
    if !position.is_empty() && path_budget >= 5 {
        let name = short_path(path, path_budget);
        if !name.is_empty() {
            text.push_str("   ");
            text.push_str(&name);
        }
    }
    if !notice.is_empty() {
        text.push_str("   ");
        text.push_str(&notice);
    }
    text.push_str(&" ".repeat(left_limit.saturating_sub(width(&text))));
    let column_span = right.split_once(" Col ").map(|(before, value)| {
        let start = text.len() + before.len() + " Col ".len();
        start..start + value.trim_end().len()
    });
    text.push_str(&right);
    let clock_span = if show_clock {
        let start = text.len();
        text.push_str(clock);
        text.push_str("    ");
        Some(start..start + clock.len())
    } else {
        None
    };
    text.push_str(help);
    text.push_str(&" ".repeat(margin));
    Status {
        text: fit(&text, total),
        mode_span,
        help_start,
        column_span,
        clock_span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_column_counts_logical_graphemes_and_restarts_at_newline_or_revision() {
        use crate::{document::{DocumentId, HistoryLimits}, text::TextBuffer};
        let source = "e\u{301}界\t\r\nlast";
        let mut document = Document::new(DocumentId(1), TextBuffer::from(source), HistoryLimits::default());
        let mut column = Column::default();
        for (byte, expected) in [(0, "Ln 1/2 Col 1"), ("e\u{301}".len(), "Ln 1/2 Col 2"),
            ("e\u{301}界\t".len(), "Ln 1/2 Col 4"), ("e\u{301}界\t\r\n".len(), "Ln 2/2 Col 1"),
            (source.len(), "Ln 2/2 Col 5"), (0, "Ln 1/2 Col 1")] {
            assert_eq!(column.position(&document, ByteOffset::new(byte as u64)).unwrap(), expected);
            assert!(!column.pending());
        }
        let offset = ByteOffset::new("e\u{301}".len() as u64);
        assert_eq!(column.position(&document, offset).unwrap(), "Ln 1/2 Col 2");
        document.reload_clean(TextBuffer::from("abc")).unwrap();
        assert_eq!(column.position(&document, offset).unwrap(), "Ln 1/1 Col 4");
    }

    #[test]
    fn long_column_progress_is_bounded_and_never_uses_stale_prefix_for_backward_motion() {
        use crate::{document::{DocumentId, HistoryLimits}, text::TextBuffer};
        let source = "a".repeat(20_000);
        let document = Document::new(DocumentId(1), TextBuffer::from(source.as_str()), HistoryLimits::default());
        let mut column = Column::default();
        let end = ByteOffset::new(20_000);
        assert_eq!(column.position(&document, end).unwrap(), "Ln 1/1 Col …");
        assert!(column.pending());
        assert_eq!(column.position(&document, end).unwrap(), "Ln 1/1 Col …");
        assert_eq!(column.position(&document, end).unwrap(), "Ln 1/1 Col 20001");
        assert!(!column.pending());
        assert_eq!(column.position(&document, ByteOffset::new(2)).unwrap(), "Ln 1/1 Col 3");
        assert_eq!(column.position(&document, ByteOffset::new(3)).unwrap(), "Ln 1/1 Col 4");
    }

    #[test]
    fn clock_and_column_have_independent_space_and_byte_spans() {
        let mut input = Input::default();
        input.set_profile(Profile::EduSel);
        let status = line(&input, Some(Path::new("/test/zażółć.py")), "Ln 35/85 Col 17", "", 100, "09:05");
        assert!(status.text.starts_with("  EduSel"));
        assert_eq!(&status.text[status.clock_span.unwrap()], "09:05");
        assert_eq!(&status.text[status.column_span.unwrap()], "17");
        assert_eq!(&status.text[status.mode_span.unwrap().0], "NORMAL");
        assert!(status.text.ends_with("Col 17    09:05    F1 Help  "));
        let compact = line(&input, None, "Ln 35/85 Col 17", "", 42, "09:05");
        assert!(!compact.text.contains("09:05"));
        assert!(compact.text.contains("Ln 35/85"));
    }

    #[test]
    fn failed_save_feedback_is_visible_alongside_persistent_conflict() {
        let input = Input::default();
        let persistent = "Disk conflict: local text retained; Save As";
        let action = "Save failed: Disk conflict: source changed; use Save As";
        let notice = file_feedback(persistent, action);
        for columns in [80, 100] {
            let status = line(&input, Some(Path::new("/test/save-all-second.txt")),
                "Ln 1/2 Col 2", &notice, columns, "11:47");
            assert!(status.text.contains("Save failed"), "{}", status.text);
            assert!(status.text.contains("F1 Help"), "{}", status.text);
        }
        assert_eq!(file_feedback(persistent, ""), persistent);
        assert!(file_feedback(persistent, "Other notice").starts_with(persistent));
        assert!(file_feedback(persistent, "Save worker stopped; document retained")
            .starts_with("Save worker stopped"));
    }

    #[test]
    fn layout_keeps_help_and_position_right_aligned() {
        let mut input = Input::default();
        input.set_profile(Profile::EduSel);
        let status = line(
            &input,
            Some(Path::new("/test/long/path/document.py")),
            "Ln 3/40 Col 17",
            "",
            80,
            "",
        );
        assert!(status.text.starts_with("  EduSel    NORMAL"));
        assert!(status.text.ends_with("Ln 3/40 Col 17    F1 Help  "));
        assert_eq!(&status.text[status.mode_span.unwrap().0], "NORMAL");
        assert_eq!(&status.text[status.column_span.unwrap()], "17");
        assert_eq!(
            width(status.text.split("F1 Help").next().unwrap()),
            status.help_start
        );
        let compact = line(&input, None, "Ln 3/40 Col 17", "", 39, "12:34");
        assert!(compact.text.contains("Ln 3/40") && !compact.text.contains("Col 17"));
        let narrow = line(&input, None, "Ln 3/40 Col 17", "Saved", 42, "12:34");
        assert!(narrow.text.contains("Saved"));
        assert!(narrow.text.ends_with("F1 Help  "));
    }
}
