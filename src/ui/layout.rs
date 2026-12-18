//! Terminal-cell layout of bounded text windows. No terminal I/O or keymaps.
use edutor::{
    commands::CursorState,
    document::{Selection, SelectionSet},
    text::{ByteOffset, ByteRange, LineIndex, TextBuffer},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const MAX_LINE_BYTES: u64 = 16 * 1024;
const TAB_STOP: usize = 4;
pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Debug)]
pub(crate) struct Glyph {
    pub x: usize,
    pub width: usize,
    pub text: String,
    pub start: u64,
    pub end: u64,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub number: Option<u64>,
    pub glyphs: Vec<Glyph>,
    pub current: bool,
    pub end: u64,
    pub end_x: usize,
    pub cursor_x: Option<usize>,
    pub clipped: bool,
    pub editable: bool,
}

impl Row {
    /// Nearest visible grapheme boundary, never the interior of a wide glyph.
    pub fn hit(&self, x: usize) -> u64 {
        for glyph in &self.glyphs {
            if x < glyph.x {
                return glyph.start;
            }
            if x < glyph.x + glyph.width {
                return if 2 * (x - glyph.x) < glyph.width {
                    glyph.start
                } else {
                    glyph.end
                };
            }
        }
        self.end
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Size {
    pub width: usize,
    pub height: usize,
}
impl Size {
    pub fn rows(self) -> usize {
        self.height.saturating_sub(2)
    }
    pub fn gutter(self, line_count: u64) -> usize {
        let digits = line_count.max(1).ilog10() as usize + 1;
        (digits + 2).min(self.width.saturating_sub(1))
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct View {
    pub top: u64,
    pub left: usize,
    pub cursors: CursorState,
}

impl View {
    pub fn set_caret(&mut self, text: &TextBuffer, head: u64, extend: bool) -> Result<()> {
        let head = ByteOffset::new(head);
        let anchor = if extend {
            self.cursors.selections().primary().anchor
        } else {
            head
        };
        self.cursors.set_selections(SelectionSet::new(
            text,
            vec![Selection::new(anchor, head)],
            0,
        )?);
        Ok(())
    }

    pub fn scroll(&mut self, text: &TextBuffer, delta: i64, size: Size) {
        let max_top = text.line_count().saturating_sub(size.rows().max(1) as u64);
        self.top = self.top.saturating_add_signed(delta).min(max_top);
    }

    pub fn reveal(&mut self, text: &TextBuffer, size: Size) -> Result<()> {
        let head = self.cursors.selections().primary().head;
        let line = text.line_of(head)?.get();
        let rows = size.rows().max(1) as u64;
        let margin = 2.min(rows.saturating_sub(1) / 2);
        if line < self.top.saturating_add(margin) {
            self.top = line.saturating_sub(margin);
        } else if line >= self.top.saturating_add(rows - margin) {
            self.top = line.saturating_sub(rows - margin - 1);
        }
        self.top = self.top.min(text.line_count().saturating_sub(rows));
        let content_width = size
            .width
            .saturating_sub(size.gutter(text.line_count()))
            .max(1);
        let input = bounded_line(text, line, Some(head.get()))?;
        if input.skipped {
            self.left = 0;
        } else {
            let at = cell_column(&input.text, head.get().saturating_sub(input.start) as usize);
            if at < self.left {
                self.left = at;
            } else if at >= self.left.saturating_add(content_width) {
                self.left = at.saturating_sub(content_width - 1);
            }
        }
        Ok(())
    }

    pub fn rows(
        &self,
        text: &TextBuffer,
        size: Size,
        number_base: Option<u64>,
    ) -> Result<Vec<Row>> {
        let head = self.cursors.selections().primary().head;
        let current = text.line_of(head)?.get();
        let width = size.width.saturating_sub(size.gutter(
            number_base.map_or(text.line_count(), |n| n.saturating_add(text.line_count())),
        ));
        let selections = self.cursors.selections().as_slice();
        let mut rows = Vec::new();
        for line in self.top
            ..self
                .top
                .saturating_add(size.rows() as u64)
                .min(text.line_count())
        {
            let input = bounded_line(text, line, (current == line).then_some(head.get()))?;
            let cursor = (current == line).then_some(head.get());
            let left = if input.skipped { 0 } else { self.left };
            rows.push(make_row(
                input,
                number_base.map(|n| n + line + 1),
                left,
                width,
                selections,
                cursor,
                true,
            ));
        }
        Ok(rows)
    }
}

struct Line {
    start: u64,
    text: String,
    clipped: bool,
    skipped: bool,
    ending: u64,
}

fn bounded_line(text: &TextBuffer, line: u64, head: Option<u64>) -> edutor::text::Result<Line> {
    let range = text.line_range(LineIndex::new(line))?;
    let origin = range.start().get();
    let mut start = origin;
    // A very long physical line is displayed from the caret if it lies
    // beyond the bounded prefix. This intentionally does not scan gigabytes
    // just to compute a horizontal display column.
    if let Some(head) = head
        && head.saturating_sub(origin) >= MAX_LINE_BYTES
    {
        start = head.min(range.end().get());
    }
    let mut end = start.saturating_add(MAX_LINE_BYTES).min(range.end().get());
    while end > start && !text.is_boundary(ByteOffset::new(end))? {
        end -= 1;
    }
    let mut content = text.read(ByteRange::from_bytes(start, end)?)?;
    let clipped = end < range.end().get();
    if clipped {
        // A capped prefix can end inside an extended grapheme even if its
        // UTF-8 endpoint is valid. Omit the uncertain final grapheme.
        if let Some((at, _)) = content.grapheme_indices(true).next_back() {
            content.truncate(at);
        }
    } else if content.ends_with('\n') {
        content.pop();
        if content.ends_with('\r') {
            content.pop();
        }
    }
    Ok(Line {
        start,
        text: content,
        clipped,
        skipped: start != origin,
        ending: range.end().get(),
    })
}

fn visible_grapheme(grapheme: &str, column: usize) -> (String, usize) {
    if grapheme == "\t" {
        let width = TAB_STOP - column % TAB_STOP;
        return (" ".repeat(width), width);
    }
    // Never print file content as terminal escape sequences, raw carriage
    // returns or control bytes. Keep grapheme boundaries for hit testing.
    if grapheme.chars().any(|c| c.is_control()) {
        return ("·".to_owned(), 1);
    }
    let width = UnicodeWidthStr::width(grapheme);
    if width == 0 {
        ("◌".to_owned(), 1)
    } else {
        (grapheme.to_owned(), width)
    }
}

fn cell_column(text: &str, at: usize) -> usize {
    let mut column = 0;
    for (offset, g) in text.grapheme_indices(true) {
        if offset >= at {
            break;
        }
        column += visible_grapheme(g, column).1;
    }
    column
}

fn make_row(
    input: Line,
    number: Option<u64>,
    left: usize,
    width: usize,
    selections: &[Selection],
    cursor: Option<u64>,
    editable: bool,
) -> Row {
    let mut row = Row {
        number,
        glyphs: Vec::new(),
        current: cursor.is_some(),
        end: input.start,
        end_x: 0,
        cursor_x: None,
        clipped: input.clipped || input.skipped,
        editable,
    };
    let mut col = 0usize;
    let right = left.saturating_add(width);
    let is_selected = |start: u64, end: u64| {
        selections.iter().any(|s| {
            let r = s.range();
            r.start().get() < end && start < r.end().get()
        })
    };
    let cursor_at = |byte: u64, cell: usize| {
        (cursor == Some(byte) && cell >= left && cell < right).then_some(cell.saturating_sub(left))
    };
    for (offset, g) in input.text.grapheme_indices(true) {
        let start = input.start + offset as u64;
        let end = start + g.len() as u64;
        let (shown, n) = visible_grapheme(g, col);
        if col >= right {
            row.clipped = true;
            break;
        }
        if let Some(x) = cursor_at(start, col) {
            row.cursor_x = Some(x);
        }
        if col >= left && col + n <= right {
            row.glyphs.push(Glyph {
                x: col - left,
                width: n,
                text: shown,
                start,
                end,
                selected: is_selected(start, end),
            });
        } else if col + n > left {
            row.clipped = true;
        }
        col += n;
        row.end = end;
        row.end_x = col.saturating_sub(left).min(width);
    }
    let content_end = input.start + input.text.len() as u64;
    if row.end == content_end && col < right && col >= left {
        if let Some(x) = cursor_at(content_end, col) {
            row.cursor_x = Some(x);
        }
        // Selection of the real line separator is represented by one cell.
        if !input.clipped && input.ending > content_end && is_selected(content_end, input.ending) {
            row.glyphs.push(Glyph {
                x: col - left,
                width: 1,
                text: " ".into(),
                start: content_end,
                end: content_end,
                selected: true,
            });
        }
    }
    if left > 0 {
        row.clipped = true;
    }
    row
}

pub(crate) fn raw_row(bytes: &[u8], number: Option<u64>, width: usize, complete: bool) -> Row {
    let valid = std::str::from_utf8(bytes).is_ok();
    let mut text = String::from_utf8_lossy(bytes).into_owned();
    if text.ends_with('\n') {
        text.pop();
        if text.ends_with('\r') {
            text.pop();
        }
    } else if !complete && let Some((offset, _)) = text.grapheme_indices(true).next_back() {
        text.truncate(offset);
    }
    make_row(
        Line {
            start: 0,
            text,
            clipped: !complete,
            skipped: false,
            ending: bytes.len() as u64,
        },
        number,
        0,
        width,
        &[],
        None,
        valid && complete,
    )
}

/// Fit arbitrary UI labels safely to a cell budget.
pub(crate) fn fit(label: &str, width: usize) -> String {
    let mut out = String::new();
    let mut col = 0;
    for g in label.graphemes(true) {
        let (g, n) = visible_grapheme(g, col);
        if col + n > width {
            break;
        }
        out.push_str(&g);
        col += n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_tabs_controls_and_mouse_boundaries() {
        let text = TextBuffer::from("a\t界e\u{301}\x1b\n");
        let view = View::default();
        let rows = view
            .rows(
                &text,
                Size {
                    width: 40,
                    height: 6,
                },
                Some(0),
            )
            .unwrap();
        let row = &rows[0];
        let glyphs: Vec<_> = row
            .glyphs
            .iter()
            .map(|g| (g.text.as_str(), g.x, g.width))
            .collect();
        assert_eq!(
            glyphs,
            vec![
                ("a", 0, 1),
                ("   ", 1, 3),
                ("界", 4, 2),
                ("e\u{301}", 6, 1),
                ("·", 7, 1)
            ]
        );
        assert_eq!(row.hit(4), 2);
        assert_eq!(row.hit(5), 5);
        assert!(!fit("ESC\x1b[2J", 20).contains('\x1b'));
    }
    #[test]
    fn bounded_long_line_and_scroll_margin() {
        let source = format!("{}\n{}", "x".repeat(100_000), "line\n".repeat(15));
        let text = TextBuffer::from(source.as_str());
        let mut view = View::default();
        let size = Size {
            width: 32,
            height: 7,
        };
        view.set_caret(&text, 99_999, false).unwrap();
        view.reveal(&text, size).unwrap();
        let rows = view.rows(&text, size, Some(0)).unwrap();
        assert_eq!(rows[0].cursor_x, Some(0));
        assert!(rows[0].clipped);
        view.scroll(&text, 10, size);
        assert_eq!(view.top, 10);
    }
    #[test]
    fn horizontal_reveal_and_selected_separator() {
        let text = TextBuffer::from("1234567890\r\nnext");
        let mut view = View::default();
        let size = Size {
            width: 8,
            height: 5,
        };
        view.set_caret(&text, 9, false).unwrap();
        view.reveal(&text, size).unwrap();
        assert!(view.left > 0);
        view.set_caret(&text, 12, true).unwrap();
        view.left = 7;
        let rows = view.rows(&text, size, Some(0)).unwrap();
        assert!(rows[0].glyphs.iter().any(|g| g.selected && g.text == " "));
    }
}
