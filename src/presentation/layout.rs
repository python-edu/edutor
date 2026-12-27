//! Cell-grid layout of bounded text windows, shared by frontends.
use crate::{
    commands::{CursorState, JumpEvent},
    document::{Selection, SelectionSet},
    text::{ByteOffset, ByteRange, LineIndex, TextBuffer},
};
use crate::interaction::settings::{Numbers, ScrollOff, WrapMode};
use std::collections::VecDeque;
use super::wrap::{Segment, Segments, owns_caret};
use crate::commands::grapheme::Graphemes;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

const MAX_LINE_BYTES: u64 = 16 * 1024;
const TAB_STOP: usize = 4;
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Debug)]
pub struct Glyph {
    pub x: usize,
    pub width: usize,
    pub text: String,
    pub start: u64,
    pub end: u64,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub struct Row {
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
pub struct Size {
    pub width: usize,
    pub height: usize,
}
impl Size {
    pub fn rows(self) -> usize {
        self.height.saturating_sub(2)
    }
    pub fn gutter(self, line_count: u64) -> usize {
        let digits = line_count.max(1).ilog10() as usize + 1;
        // Stable four-digit number field, one diagnostic cell, one cell
        // of separation on each side of the number. Compact on tiny panes.
        let desired = if self.width >= 16 { digits.max(4) + 3 } else { digits + 2 };
        desired.min(self.width.saturating_sub(1))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct JumpPlacement {
    row: usize,
    left: usize,
    // A manual viewport or scrolled-away caret is not tied to a visible row.
    raw: Option<(u64, u64)>,
}

#[derive(Clone, Debug, Default)]
pub struct View {
    pub top: u64,
    pub left: usize,
    pub cursors: CursorState,
    pub inclusive_cursor: bool,
    pub numbers: Numbers,
    pub wrap: WrapMode,
    pub wrap_width: u16,
    pub scrolloff: ScrollOff,
    /// Byte offset within the top logical line, not a visual row index.
    pub wrap_offset: u64,
    pub(crate) jump_viewports: VecDeque<(u64, Option<JumpPlacement>)>,
}

impl View {
    pub fn gutter(&self, size: Size, line_count: u64) -> usize {
        if self.numbers == Numbers::Off { 0 } else { size.gutter(line_count) }
    }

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

    pub fn scroll(&mut self, text: &TextBuffer, delta: i64, size: Size) -> Result<()> {
        if self.wrap != WrapMode::Off {
            let mut walk = self.walker(text, size, Some(0));
            let mut top = walk.locate(self.top, self.wrap_offset)?;
            for _ in 0..delta.unsigned_abs() {
                let next = if delta < 0 { walk.prev(top)? } else { walk.next(top)? };
                let Some(next) = next else { break };
                top = next;
            }
            if delta > 0 { top = walk.fit_end(top, size.rows().max(1))?; }
            self.top = top.line;
            self.wrap_offset = top.byte;
            return Ok(());
        }
        let max_top = text.line_count().saturating_sub(size.rows().max(1) as u64);
        self.top = self.top.saturating_add_signed(delta).min(max_top);
        Ok(())
    }

    pub fn head(&self, text: &TextBuffer) -> Result<ByteOffset> {
        Ok(self.cursors.display_head(text, self.inclusive_cursor)?)
    }

    /// The visible row (including soft wrapping) and horizontal scroll
    /// at the jump origin, or the raw viewport if the caret is offscreen.
    pub(crate) fn jump_placement(&self, text: &TextBuffer, size: Size) -> Result<Option<JumpPlacement>> {
        let head = self.head(text)?;
        let line = text.line_of(head)?.get();
        let row = if self.wrap == WrapMode::Off {
            line.checked_sub(self.top).and_then(|n| usize::try_from(n).ok())
                .filter(|&n| n < size.rows())
        } else {
            let mut walk = self.walker(text, size, Some(0));
            let target = walk.locate(line, head.get() - text.line_start(LineIndex::new(line))?.get())?;
            let mut pos = walk.locate(self.top, self.wrap_offset)?;
            let mut found = None;
            for i in 0..size.rows() {
                if pos == target { found = Some(i); break; }
                if pos > target { break; }
                let Some(next) = walk.next(pos)? else { break };
                pos = next;
            }
            found
        };
        Ok(Some(row.map_or_else(|| self.raw_jump_placement(),
            |row| JumpPlacement { row, left: self.left, raw: None })))
    }

    pub(crate) fn raw_jump_placement(&self) -> JumpPlacement {
        JumpPlacement { row: 0, left: self.left, raw: Some((self.top, self.wrap_offset)) }
    }

    pub(crate) fn record_jump_placement(&mut self, event: JumpEvent, placement: Option<JumpPlacement>) {
        if let JumpEvent::Recorded(id) = event {
            self.jump_viewports.retain(|(id, _)| self.cursors.has_jump(*id));
            self.jump_viewports.push_back((id, placement));
        }
    }

    pub(crate) fn reveal_after_command(&mut self, text: &TextBuffer, size: Size,
        event: Option<JumpEvent>, origin: Option<JumpPlacement>) -> Result<()> {
        let mut row = None;
        let mut raw = None;
        if let Some(event) = event {
            let recorded = match event {
                JumpEvent::Recorded(id) => id,
                JumpEvent::Returned { id, origin } => {
                    if let Some((_, Some(placement))) = self.jump_viewports.iter().find(|(key, _)| *key == id) {
                        self.left = placement.left;
                        row = Some(placement.row);
                        raw = placement.raw;
                    }
                    origin
                }
            };
            self.jump_viewports.retain(|(id, _)| self.cursors.has_jump(*id));
            self.jump_viewports.push_back((recorded, origin));
        }
        if let Some((top, wrap_offset)) = raw {
            self.top = top;
            self.wrap_offset = wrap_offset;
            // Do not reveal the caret; scrolling may have put it offscreen.
            return self.scroll(text, 0, size);
        }
        self.reveal_position(text, size, row)
    }

    pub fn reveal(&mut self, text: &TextBuffer, size: Size) -> Result<()> {
        self.reveal_position(text, size, None)
    }

    fn reveal_position(&mut self, text: &TextBuffer, size: Size, row: Option<usize>) -> Result<()> {
        let head = self.head(text)?;
        let line = text.line_of(head)?.get();
        if self.wrap != WrapMode::Off { return self.reveal_wrapped(text, size, line, head.get(), row); }
        let rows = size.rows().max(1) as u64;
        let margin = self.scrolloff.margin(rows as usize) as u64;
        if let Some(row) = row.or_else(|| self.scrolloff.fixed_row(rows as usize)) {
            self.top = line.saturating_sub((row as u64).min(rows - 1));
        } else if line < self.top.saturating_add(margin) {
            self.top = line.saturating_sub(margin);
        } else if line >= self.top.saturating_add(rows - margin) {
            self.top = line.saturating_sub(rows - margin - 1);
        }
        self.top = self.top.min(text.line_count().saturating_sub(rows));
        let content_width = size
            .width
            .saturating_sub(self.gutter(size, text.line_count()))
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
        let head = self.head(text)?;
        let current = text.line_of(head)?.get();
        let width = size.width.saturating_sub(self.gutter(size,
            number_base.map_or(text.line_count(), |n| n.saturating_add(text.line_count())),
        ));
        if self.wrap != WrapMode::Off { return self.wrapped_rows(text, size, number_base, current, head.get()); }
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
                number_base.and_then(|n| self.numbers.label(n.saturating_add(line), n.saturating_add(current))),
                left,
                width,
                selections,
                cursor,
                true,
            ));
        }
        Ok(rows)
    }
    pub fn set_wrap(&mut self, text: &TextBuffer, size: Size, wrap: WrapMode) -> Result<()> {
        if self.wrap != wrap {
            self.wrap = wrap;
            self.wrap_offset = 0;
            self.left = 0;
            self.reveal(text, size)?;
        }
        Ok(())
    }

    pub fn set_wrap_width(&mut self, text: &TextBuffer, size: Size, width: u16) -> Result<()> {
        if self.wrap_width != width {
            self.wrap_width = width;
            if self.wrap != WrapMode::Off { self.reveal(text, size)?; }
        }
        Ok(())
    }

    pub fn clamp_after_reload(&mut self, text: &TextBuffer, size: Size) -> Result<()> {
        if self.wrap == WrapMode::Off {
            self.top = self.top.min(text.line_count().saturating_sub(size.rows().max(1) as u64));
        } else {
            let mut walk = self.walker(text, size, Some(0));
            let top = walk.locate(self.top, self.wrap_offset)?;
            let top = walk.fit_end(top, size.rows().max(1))?;
            self.top = top.line;
            self.wrap_offset = top.byte;
        }
        Ok(())
    }

    fn walker<'a>(&self, text: &'a TextBuffer, size: Size, number_base: Option<u64>) -> VisualWalker<'a> {
        let count = number_base.unwrap_or(0).saturating_add(text.line_count());
        let width = size.width.saturating_sub(self.gutter(size, count)).max(1);
        let width = if self.wrap_width == 0 { width } else { width.min(self.wrap_width as usize) };
        VisualWalker { text, width, mode: self.wrap, block: None }
    }

    fn reveal_wrapped(&mut self, text: &TextBuffer, size: Size, line: u64, head: u64, row: Option<usize>) -> Result<()> {
        let mut walk = self.walker(text, size, Some(0));
        let target = walk.locate(line, head.saturating_sub(text.line_start(LineIndex::new(line))?.get()))?;
        let old = walk.locate(self.top, self.wrap_offset)?;
        let rows = size.rows().max(1);
        let margin = self.scrolloff.margin(rows);
        let mut scanned = old;
        let mut distance = None;
        if target >= old {
            for i in 0..rows {
                if scanned == target { distance = Some(i); break; }
                let Some(next) = walk.next(scanned)? else { break };
                scanned = next;
            }
        }
        let behind = if let Some(row) = row.or_else(|| self.scrolloff.fixed_row(rows)) { Some(row.min(rows - 1)) }
        else if target < old || distance.is_some_and(|d| d < margin) {
            Some(margin)
        } else if distance.is_none_or(|d| d >= rows - margin) {
            Some(rows - 1 - margin)
        } else { None };
        let mut top = old;
        if let Some(behind) = behind {
            top = target;
            for _ in 0..behind {
                let Some(prev) = walk.prev(top)? else { break };
                top = prev;
            }
        }
        top = walk.fit_end(top, rows)?;
        self.top = top.line;
        self.wrap_offset = top.byte;
        self.left = 0;
        Ok(())
    }

    fn wrapped_rows(&self, text: &TextBuffer, size: Size, number_base: Option<u64>,
        current: u64, head: u64) -> Result<Vec<Row>> {
        let mut walk = self.walker(text, size, number_base);
        let mut pos = walk.locate(self.top, self.wrap_offset)?;
        let mut rows = Vec::new();
        for _ in 0..size.rows() {
            let number = if pos.byte == 0 {
                number_base.and_then(|n| self.numbers.label(n + pos.line, n + current))
            } else { None };
            rows.push(walk.row(pos, number, self.cursors.selections().as_slice(),
                (pos.line == current).then_some(head))?);
            let Some(next) = walk.next(pos)? else { break };
            pos = next;
        }
        Ok(rows)
    }

}

// Visual positions are stable logical byte coordinates, not global screen-row
// numbers. Long lines use deterministic, grapheme-aligned bounded blocks.
// A block boundary may be an additional soft break; no source bytes are lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct VisualPos { line: u64, byte: u64 }

struct VisualBlock {
    line: u64,
    origin: u64,
    start: u64,
    end: u64,
    logical_end: u64,
    content: String,
    segments: Vec<Segment>,
}

struct VisualWalker<'a> {
    text: &'a TextBuffer,
    width: usize,
    mode: WrapMode,
    block: Option<VisualBlock>,
}

impl VisualWalker<'_> {
    fn bounds(&self, line: u64) -> Result<(u64, u64)> {
        let range = self.text.line_range(LineIndex::new(line))?;
        let origin = range.start().get();
        let mut end = range.end().get();
        // Inspect only the last UTF-8 scalar(s), never materialize the line.
        let mut tail = end.saturating_sub(2).max(origin);
        while !self.text.is_boundary(ByteOffset::new(tail))? { tail -= 1; }
        let suffix = self.text.read(ByteRange::from_bytes(tail, end)?)?;
        if suffix.ends_with("\r\n") { end -= 2; }
        else if suffix.ends_with('\n') { end -= 1; }
        Ok((origin, end))
    }

    fn snap(&self, offset: u64, end: u64) -> Result<u64> {
        if offset >= end { return Ok(end); }
        let mut aligned = offset;
        while !self.text.is_boundary(ByteOffset::new(aligned))? { aligned -= 1; }
        let mut graphemes = Graphemes::new(self.text)?;
        let aligned = ByteOffset::new(aligned);
        if aligned.get() == offset && graphemes.is_boundary(aligned)? {
            Ok(offset)
        } else {
            Ok(graphemes.next(aligned)?.get().min(end))
        }
    }

    fn load(&mut self, line: u64, relative: u64) -> Result<()> {
        if let Some(b) = &self.block {
            let target = b.origin.saturating_add(relative).min(b.logical_end);
            if b.line == line && target >= b.start
                && (target < b.end || target == b.end && b.end == b.logical_end) {
                return Ok(());
            }
        }
        let (origin, logical_end) = self.bounds(line)?;
        let target = origin.saturating_add(relative).min(logical_end);
        // EOF belongs to the last nonempty block, not to an invented block.
        let probe = if target == logical_end && target > origin { target - 1 } else { target };
        let grid = origin + (probe - origin) / MAX_LINE_BYTES * MAX_LINE_BYTES;
        let mut start = self.snap(grid, logical_end)?;
        if start > probe {
            // A stale viewport anchor can be inside an extended grapheme.
            // Find its start and the canonical block containing it.
            let previous = Graphemes::new(self.text)?.prev(ByteOffset::new(start))?.get();
            let grid = origin + (previous.saturating_sub(origin)) / MAX_LINE_BYTES * MAX_LINE_BYTES;
            start = self.snap(grid, logical_end)?;
        }
        let next_grid = origin.saturating_add(
            ((start - origin) / MAX_LINE_BYTES + 1).saturating_mul(MAX_LINE_BYTES));
        let end = self.snap(next_grid, logical_end)?;
        // An adversarial multi-megabyte grapheme must not allocate its full
        // text just to draw one cell. Preserve the byte range as one marker.
        let read_end = if end - start > 2 * MAX_LINE_BYTES {
            Graphemes::new(self.text)?.prev(ByteOffset::new(end))?.get()
        } else { end };
        let content = self.text.read(ByteRange::from_bytes(start, read_end)?)?;
        let mut segments: Vec<_> = Segments::new(&content, self.width, self.mode).collect();
        if read_end < end {
            if content.is_empty() { segments.clear(); }
            segments.push(Segment { bytes: content.len()..usize::try_from(end - start)?, cells: 1 });
        }
        self.block = Some(VisualBlock { line, origin, start, end, logical_end, content, segments });
        Ok(())
    }

    fn locate(&mut self, line: u64, relative: u64) -> Result<VisualPos> {
        let line = line.min(self.text.line_count() - 1);
        self.load(line, relative)?;
        let b = self.block.as_ref().unwrap();
        let offset = b.origin.saturating_add(relative).min(b.logical_end).saturating_sub(b.start);
        let idx = b.segments.partition_point(|s| s.bytes.start as u64 <= offset).saturating_sub(1);
        Ok(VisualPos { line, byte: b.start - b.origin + b.segments[idx].bytes.start as u64 })
    }

    fn segment(&mut self, pos: VisualPos) -> Result<(&VisualBlock, &Segment)> {
        self.load(pos.line, pos.byte)?;
        let b = self.block.as_ref().unwrap();
        let offset = pos.byte.saturating_sub(b.start - b.origin);
        let idx = b.segments.partition_point(|s| s.bytes.start as u64 <= offset).saturating_sub(1);
        Ok((b, &b.segments[idx]))
    }

    fn next(&mut self, pos: VisualPos) -> Result<Option<VisualPos>> {
        let (b, s) = self.segment(pos)?;
        let end = b.start + s.bytes.end as u64;
        if end < b.logical_end {
            Ok(Some(VisualPos { line: pos.line, byte: end - b.origin }))
        } else if pos.line + 1 < self.text.line_count() {
            Ok(Some(VisualPos { line: pos.line + 1, byte: 0 }))
        } else { Ok(None) }
    }

    fn prev(&mut self, pos: VisualPos) -> Result<Option<VisualPos>> {
        if pos.byte > 0 { return Ok(Some(self.locate(pos.line, pos.byte - 1)?)); }
        if pos.line > 0 { return Ok(Some(self.locate(pos.line - 1, u64::MAX)?)); }
        Ok(None)
    }

    fn fit_end(&mut self, top: VisualPos, rows: usize) -> Result<VisualPos> {
        let mut last = top;
        for i in 1..rows {
            if let Some(next) = self.next(last)? { last = next; }
            else {
                let mut top = top;
                for _ in i..rows {
                    let Some(prev) = self.prev(top)? else { break };
                    top = prev;
                }
                return Ok(top);
            }
        }
        Ok(top)
    }

    fn row(&mut self, pos: VisualPos, number: Option<u64>, selections: &[Selection],
        head: Option<u64>) -> Result<Row> {
        let width = self.width;
        let (b, s) = self.segment(pos)?;
        let start = b.start + s.bytes.start as u64;
        let end = b.start + s.bytes.end as u64;
        let cursor = head.filter(|head| *head >= b.start && owns_caret(s,
            (*head - b.start) as usize, (b.end == b.logical_end).then_some((b.logical_end - b.start) as usize)));
        if s.bytes.end > b.content.len() || s.cells > width {
            let selected = selections.iter().any(|selection| {
                let r = selection.range(); r.start().get() < end && start < r.end().get()
            });
            return Ok(Row { number, current: cursor.is_some(), cursor_x: cursor.map(|_| 0),
                end, end_x: 1, clipped: false, editable: true,
                glyphs: vec![Glyph { x: 0, width: 1, text: "…".into(), start, end, selected }] });
        }
        let mut row = make_row(Line { start, text: b.content[s.bytes.clone()].to_owned(),
            clipped: false, skipped: false }, number, 0, width, selections, cursor, true);
        // An exact-fit end-of-line caret has no free cell to its right.
        // Show it on the final cell rather than hide it or add a blank row.
        if cursor == Some(end) && row.cursor_x.is_none() {
            row.cursor_x = Some(width - 1);
        }
        Ok(row)
    }
}


struct Line {
    start: u64,
    text: String,
    clipped: bool,
    skipped: bool,
}

fn bounded_line(text: &TextBuffer, line: u64, head: Option<u64>) -> crate::text::Result<Line> {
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
    })
}

/// Shared cell measurement used by layout and visual wrapping.
pub(super) fn grapheme_width(grapheme: &str, column: usize) -> usize {
    if grapheme == "\t" {
        TAB_STOP - column % TAB_STOP
    } else if grapheme.chars().any(|c| c.is_control()) {
        1
    } else {
        UnicodeWidthStr::width(grapheme).max(1)
    }
}

fn visible_grapheme(grapheme: &str, column: usize) -> (String, usize) {
    let width = grapheme_width(grapheme, column);
    if grapheme == "\t" {
        return (" ".repeat(width), width);
    }
    // Never print file content as terminal escape sequences, raw carriage
    // returns or control bytes. Keep grapheme boundaries for hit testing.
    if grapheme.chars().any(|c| c.is_control()) {
        return ("·".to_owned(), width);
    }
    if UnicodeWidthStr::width(grapheme) == 0 {
        ("◌".to_owned(), width)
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
    if row.end == content_end
        && col < right
        && col >= left
        && let Some(x) = cursor_at(content_end, col)
    {
        row.cursor_x = Some(x);
    }
    if left > 0 {
        row.clipped = true;
    }
    row
}

pub fn raw_row(bytes: &[u8], number: Option<u64>, width: usize, complete: bool) -> Row {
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
pub fn fit(label: &str, width: usize) -> String {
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

/// Keep the caret visible inside long inputs without cutting graphemes.
pub fn input_window(value: &str, caret: usize, budget: usize) -> (String, usize) {
    let before = fit(&value[..caret], usize::MAX);
    let after = fit(&value[caret..], usize::MAX);
    let mut start = 0;
    let mut column = UnicodeWidthStr::width(before.as_str());
    if column > budget {
        let mut used = 1;
        start = before.len();
        for (index, grapheme) in before.grapheme_indices(true).rev() {
            let width = UnicodeWidthStr::width(grapheme);
            if used + width > budget {
                break;
            }
            start = index;
            used += width;
        }
        column = used.min(budget);
    }
    let display = if start == 0 {
        before
    } else if budget == 0 {
        String::new()
    } else {
        format!("…{}", &before[start..])
    };
    let suffix = fit(&after, budget.saturating_sub(column));
    (format!("{display}{suffix}"), column)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn configured_wrap_width_is_independent_of_window_and_gutter() {
        let text = TextBuffer::from("abcdefghijklmnop");
        let size = Size { width: 20, height: 8 };
        let mut view = View::default();
        view.set_wrap_width(&text, size, 6).unwrap();
        assert_eq!(view.rows(&text, size, Some(0)).unwrap().len(), 1);
        view.set_wrap(&text, size, WrapMode::Char).unwrap();
        let ends = |view: &View, size: Size| view.rows(&text, size, Some(0)).unwrap()
            .iter().map(|r| r.end).collect::<Vec<_>>();
        assert_eq!(ends(&view, size), [6, 12, 16]);
        view.numbers = Numbers::Off;
        assert_eq!(ends(&view, size), [6, 12, 16]);
        let narrow = Size { width: 4, height: 8 };
        view.reveal(&text, narrow).unwrap();
        assert_eq!(ends(&view, narrow), [4, 8, 12, 16]);
        view.set_wrap_width(&text, size, 0).unwrap();
        assert_eq!(ends(&view, size), [16]);
    }

    #[test]
    fn wrapping_renders_original_ranges_and_one_number_per_logical_line() {
        let text = TextBuffer::from("alpha beta gamma\r\nend");
        let size = Size { width: 11, height: 8 };
        let mut view = View::default();
        view.set_wrap(&text, size, WrapMode::Word).unwrap();
        view.set_caret(&text, 10, true).unwrap();
        view.reveal(&text, size).unwrap();
        let rows = view.rows(&text, size, Some(0)).unwrap();
        assert_eq!(rows.iter().map(|r| r.number).collect::<Vec<_>>(),
            [Some(1), None, None, Some(1)]);
        assert_eq!(rows.iter().map(|r| r.end).collect::<Vec<_>>(), [6, 11, 16, 21]);
        assert_eq!(rows[1].hit(0), 6);
        assert_eq!(rows[1].cursor_x, Some(4));
        assert_eq!(rows.iter().flat_map(|r| &r.glyphs).filter(|g| g.selected).count(), 10);
        assert!(rows.iter().all(|r| !r.clipped));
        view.set_wrap(&text, size, WrapMode::Char).unwrap();
        let rows = view.rows(&text, size, Some(0)).unwrap();
        assert_eq!(rows.iter().map(|r| r.end).collect::<Vec<_>>(), [8, 16, 21]);
        assert_eq!(text.read(ByteRange::from_bytes(0, text.byte_len()).unwrap()).unwrap(),
            "alpha beta gamma\r\nend");
    }

    #[test]
    fn scrolloff_places_cursor_and_jump_return_overrides_fixed_row() {
        let source = "abcdefghij\n".repeat(80);
        let text = TextBuffer::from(source.as_str());
        let size = Size { width: 5, height: 13 }; // eleven visible rows
        for wrap in [WrapMode::Off, WrapMode::Char] {
            let mut view = View { numbers: Numbers::Off, wrap, ..View::default() };
            let origin = 30 * 11;
            view.set_caret(&text, origin, false).unwrap();
            assert_eq!(view.scrolloff, ScrollOff::LowerThird);
            view.reveal(&text, size).unwrap();
            assert_eq!(view.jump_placement(&text, size).unwrap().unwrap().row, 7);
            view.scrolloff = ScrollOff::Center;
            view.reveal(&text, size).unwrap();
            assert_eq!(view.jump_placement(&text, size).unwrap().unwrap().row, 5);
            view.scrolloff = ScrollOff::Margin(10);
            view.reveal(&text, size).unwrap(); // margin clamps to half the screen
            assert_eq!(view.jump_placement(&text, size).unwrap().unwrap().row, 5);
            let saved = view.jump_placement(&text, size).unwrap();
            view.scrolloff = ScrollOff::LowerThird;
            view.set_caret(&text, 50 * 11, false).unwrap();
            view.reveal_after_command(&text, size, Some(JumpEvent::Recorded(1)), saved).unwrap();
            assert_eq!(view.jump_placement(&text, size).unwrap().unwrap().row, 7);
            let destination = view.jump_placement(&text, size).unwrap();
            view.set_caret(&text, origin, false).unwrap();
            view.reveal_after_command(&text, size, Some(JumpEvent::Returned { id: 1, origin: 2 }), destination).unwrap();
            assert_eq!(view.jump_placement(&text, size).unwrap(), saved);
            assert_eq!(view.jump_viewports.front(), Some(&(2, destination)));
            view.set_caret(&text, 0, false).unwrap();
            view.reveal(&text, size).unwrap();
            assert_eq!(view.jump_placement(&text, size).unwrap().unwrap().row, 0);
        }
    }

    #[test]
    fn visual_scroll_is_reversible_inside_one_logical_line() {
        let text = TextBuffer::from("abcdefghijklmnopqrstuvwxyz");
        let size = Size { width: 5, height: 4 };
        let mut view = View { numbers: Numbers::Off, ..View::default() };
        view.set_wrap(&text, size, WrapMode::Char).unwrap();
        view.scroll(&text, 3, size).unwrap();
        assert_eq!((view.top, view.wrap_offset), (0, 15));
        assert_eq!(view.rows(&text, size, Some(0)).unwrap()[0].hit(0), 15);
        view.scroll(&text, -3, size).unwrap();
        assert_eq!((view.top, view.wrap_offset), (0, 0));
        view.scroll(&text, 100, size).unwrap();
        assert_eq!(view.wrap_offset, 20); // last full viewport
        view.scroll(&text, -100, size).unwrap();
        assert_eq!(view.wrap_offset, 0);
    }

    #[test]
    fn long_line_block_boundary_does_not_split_or_skip_grapheme() {
        let source = format!("{}e\u{301}{}", "x".repeat(MAX_LINE_BYTES as usize - 1), "y".repeat(90_000));
        let text = TextBuffer::from(source.as_str());
        let mut walker = VisualWalker { text: &text, width: 17, mode: WrapMode::Char, block: None };
        let boundary = MAX_LINE_BYTES + 2;
        let before = walker.locate(0, boundary - 1).unwrap();
        let (block, segment) = walker.segment(before).unwrap();
        assert_eq!(block.end, boundary);
        assert_eq!(block.start + segment.bytes.end as u64, boundary);
        let after = walker.next(before).unwrap().unwrap();
        assert_eq!(after.byte, boundary);
        assert_eq!(walker.prev(after).unwrap(), Some(before));
        let mut view = View { numbers: Numbers::Off, ..View::default() };
        let size = Size { width: 17, height: 6 };
        view.set_caret(&text, text.byte_len() - 1, false).unwrap();
        view.set_wrap(&text, size, WrapMode::Word).unwrap();
        assert!(view.wrap_offset > MAX_LINE_BYTES);
        assert_eq!(view.rows(&text, size, Some(0)).unwrap().iter().filter(|r| r.cursor_x.is_some()).count(), 1);
    }

    #[test]
    fn resize_number_policy_and_toggle_keep_caret_and_final_empty_line() {
        let text = TextBuffer::from("1234567890\n");
        let mut view = View { numbers: Numbers::Off, ..View::default() };
        let size = Size { width: 5, height: 6 };
        view.set_caret(&text, 10, false).unwrap();
        view.set_wrap(&text, size, WrapMode::Char).unwrap();
        let rows = view.rows(&text, size, Some(0)).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].cursor_x, Some(4));
        assert_eq!(rows[2].end, 11);
        let narrow = Size { width: 4, height: 4 };
        view.reveal(&text, narrow).unwrap();
        assert_eq!(view.rows(&text, narrow, Some(0)).unwrap().iter().filter(|r| r.cursor_x.is_some()).count(), 1);
        view.numbers = Numbers::Absolute;
        view.reveal(&text, narrow).unwrap();
        assert_eq!(view.rows(&text, narrow, Some(0)).unwrap().iter().filter(|r| r.cursor_x.is_some()).count(), 1);
        view.set_wrap(&text, narrow, WrapMode::Off).unwrap();
        assert_eq!(view.wrap_offset, 0);
        assert_eq!(view.head(&text).unwrap().get(), 10);
        assert!(view.rows(&text, narrow, Some(0)).unwrap().iter().any(|r| r.cursor_x.is_some()));
    }

    #[test]
    fn oversized_cells_still_have_clickable_source_coordinates() {
        let text = TextBuffer::from("界\t");
        let size = Size { width: 1, height: 5 };
        let mut view = View { numbers: Numbers::Off, ..View::default() };
        view.set_wrap(&text, size, WrapMode::Char).unwrap();
        let rows = view.rows(&text, size, Some(0)).unwrap();
        assert_eq!(rows[0].hit(0), 0);
        assert_eq!(rows[0].hit(1), 3);
        assert_eq!(rows[1].hit(0), 3);
        assert_eq!(rows[1].hit(1), 4);
    }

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
        view.scroll(&text, 10, size).unwrap();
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
        assert!(rows[0].glyphs.iter().all(|g| g.text != " "));
        view.inclusive_cursor = true;
        view.reveal(&text, size).unwrap();
        let rows = view.rows(&text, size, Some(0)).unwrap();
        assert_eq!(view.head(&text).unwrap().get(), 9);
        assert!(rows[0].cursor_x.is_some());
        assert!(rows[0].glyphs.iter().any(|g| g.selected && g.text == "0"));
    }
    #[test]
    fn gutter_reserves_marker_and_minimum_digits_without_truncating_large_counts() {
        let size = Size { width: 80, height: 24 };
        assert_eq!(size.gutter(1), 7);
        assert_eq!(size.gutter(9999), 7);
        assert_eq!(size.gutter(100_000), 9);
        assert_eq!(Size { width: 11, height: 8 }.gutter(1), 3);
        assert_eq!(Size { width: 1, height: 8 }.gutter(1), 0);
    }

    #[test]
    fn relative_numbers_use_primary_actual_line_and_off_reclaims_width() {
        let text = TextBuffer::from("first\nsecond\nthird\nfourth\nfifth");
        let mut view = View::default();
        let size = Size { width: 20, height: 12 };
        let head = text.line_start(LineIndex::new(2)).unwrap().get();
        view.set_caret(&text, head, false).unwrap();
        view.reveal(&text, size).unwrap();
        let labels = |view: &View| view.rows(&text, size, Some(0)).unwrap()
            .iter().map(|r| r.number).collect::<Vec<_>>();
        assert_eq!(labels(&view), [Some(2), Some(1), Some(3), Some(1), Some(2)]);
        assert_eq!(view.gutter(size, text.line_count()), 7);
        view.numbers = Numbers::Absolute;
        assert_eq!(labels(&view), [Some(1), Some(2), Some(3), Some(4), Some(5)]);
        view.numbers = Numbers::Off;
        assert_eq!(labels(&view), [None; 5]);
        assert_eq!(view.gutter(size, text.line_count()), 0);
        let rows = view.rows(&text, size, Some(0)).unwrap();
        assert_eq!(rows[2].hit(0), head);
        assert_eq!(rows[2].cursor_x, Some(0));
        assert_eq!(view.head(&text).unwrap().get(), head);
        view.numbers = Numbers::Relative;
        // A provisional region has no absolute source label after early edits.
        assert!(view.rows(&text, size, None).unwrap().iter().all(|r| r.number.is_none()));
    }

}
