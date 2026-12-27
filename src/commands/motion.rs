//! Shared logical motions. Visual lines/cells and wrapped navigation are
//! intentionally separate from byte and grapheme coordinates.
use super::{Direction, Motion, Result, TextObject, WordKind, grapheme::Graphemes};
use crate::{
    document::Selection,
    text::{ByteOffset, ByteRange, LineIndex, TextBuffer},
};

fn offset(n: u64) -> ByteOffset {
    ByteOffset::new(n)
}

/// Exclude the real LF/CRLF from a physical line without splitting UTF-8.
pub(super) fn line_content_end(text: &TextBuffer, line: LineIndex) -> Result<ByteOffset> {
    let range = text.line_range(line)?;
    let end = range.end().get();
    if range.is_empty()
        || !text.is_boundary(offset(end - 1))?
        || text.read(ByteRange::from_bytes(end - 1, end)?)? != "\n"
    {
        return Ok(range.end());
    }
    let mut at = end - 1;
    if at > range.start().get()
        && text.is_boundary(offset(at - 1))?
        && text.read(ByteRange::from_bytes(at - 1, at)?)? == "\r"
    {
        at -= 1;
    }
    Ok(offset(at))
}

/// Resolve an active grapheme for character-position presentation and commands.
/// A selected line terminator is never a visible character. An empty line has
/// its caret at the empty content start.
pub(super) fn active_grapheme(
    text: &TextBuffer,
    g: &mut Graphemes<'_>,
    selection: Selection,
) -> Result<ByteOffset> {
    if selection.is_caret() || selection.is_backward() {
        return Ok(selection.head);
    }
    let at = g.prev(selection.head)?;
    let line = text.line_of(at)?;
    let end = line_content_end(text, line)?;
    if at >= end && text.line_start(line)? < end {
        g.prev(end)
    } else {
        Ok(at)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Punctuation,
}

fn class(g: &mut Graphemes<'_>, at: ByteOffset, kind: WordKind) -> Result<Option<Class>> {
    Ok(g.first_char(at)?.map(|c| {
        if c.is_whitespace() {
            Class::Space
        } else if kind == WordKind::Broad || c.is_alphanumeric() || c == '_' {
            Class::Word
        } else {
            Class::Punctuation
        }
    }))
}

/// First grapheme of the next run. Whitespace belongs to the range between
/// word starts, but the next word's first grapheme is never selected by w.
fn next_word(g: &mut Graphemes<'_>, at: ByteOffset, kind: WordKind) -> Result<ByteOffset> {
    next_word_until(g, at, kind, ByteOffset::new(u64::MAX))
}

fn next_word_until(
    g: &mut Graphemes<'_>,
    mut at: ByteOffset,
    kind: WordKind,
    limit: ByteOffset,
) -> Result<ByteOffset> {
    if at < limit
        && let Some(initial) = class(g, at, kind)?
    {
        if initial != Class::Space {
            while at < limit && class(g, at, kind)? == Some(initial) {
                at = g.next(at)?;
            }
        }
        while at < limit && class(g, at, kind)? == Some(Class::Space) {
            at = g.next(at)?;
        }
    }
    Ok(at)
}

fn previous_word(g: &mut Graphemes<'_>, mut at: ByteOffset, kind: WordKind) -> Result<ByteOffset> {
    if at.get() == 0 {
        return Ok(at);
    }
    at = g.prev(at)?;
    while class(g, at, kind)? == Some(Class::Space) && at.get() > 0 {
        at = g.prev(at)?;
    }
    let initial = class(g, at, kind)?;
    while at.get() > 0 {
        let before = g.prev(at)?;
        if class(g, before, kind)? != initial {
            break;
        }
        at = before;
    }
    Ok(at)
}

/// Exclusive end of a word run; a subsequent invocation starts with the
/// next run, not the last character of the previous word.
fn word_end(g: &mut Graphemes<'_>, mut at: ByteOffset, kind: WordKind) -> Result<ByteOffset> {
    while class(g, at, kind)? == Some(Class::Space) {
        at = g.next(at)?;
    }
    let Some(initial) = class(g, at, kind)? else {
        return Ok(at);
    };
    while class(g, at, kind)? == Some(initial) {
        at = g.next(at)?;
    }
    Ok(at)
}

/// Bound lexical object lookup so an unmatched delimiter in a huge file
/// cannot scan the entire document synchronously. No whole-file allocation.
const OBJECT_SCAN_BYTES: u64 = 1024 * 1024;

pub(super) fn text_object(
    text: &TextBuffer,
    g: &mut Graphemes<'_>,
    selection: Selection,
    object: TextObject,
    around: bool,
) -> Result<Option<Selection>> {
    let mut head = active_grapheme(text, g, selection)?;
    if !g.is_boundary(head)? { head = g.prev(head)?; }
    match object {
        TextObject::Word(kind) => word_object(text, g, head, kind, around),
        TextObject::Pair(open, close) => {
            if open != close && !selection.is_caret() {
                // Check the whole selected range, not only its active end.
                // This also handles an outer interior that ends at a nested
                // closing bracket (e.g. the contents of ((x))).
                let range = selection.range();
                let edges = if around {
                    Some((range.start(), g.prev(range.end())?))
                } else if range.start().get() > 0 {
                    Some((g.prev(range.start())?, range.end()))
                } else {
                    None
                };
                if let Some((start, end)) = edges
                    && start < end
                    && g.first_char(start)? == Some(open)
                    && g.first_char(end)? == Some(close)
                    && bracket_pair(text, g, start, end, open, close)? == Some((start, end))
                {
                    if start.get() > 0 {
                        let before = g.prev(start)?;
                        if let Some((outer_start, outer_end)) = bracket_pair(text, g, before, end, open, close)? {
                            return Ok(Some(pair_selection(g, outer_start, outer_end, around)?));
                        }
                    }
                    return Ok(Some(pair_selection(g, start, end, around)?));
                }
            }
            let pair = if open == close {
                quote_pair(text, g, head, open)?
            } else {
                bracket_pair(text, g, head, head, open, close)?
            };
            let Some((start, end)) = pair else { return Ok(None) };
            Ok(Some(pair_selection(g, start, end, around)?))
        }
    }
}

fn pair_selection(
    g: &mut Graphemes<'_>, start: ByteOffset, end: ByteOffset, around: bool,
) -> Result<Selection> {
    Ok(if around {
        Selection::new(start, g.next(end)?)
    } else {
        Selection::new(g.next(start)?, end)
    })
}

fn word_object(
    text: &TextBuffer, g: &mut Graphemes<'_>, head: ByteOffset, kind: WordKind, around: bool,
) -> Result<Option<Selection>> {
    let line = text.line_of(head)?;
    let first = text.line_start(line)?;
    let last = line_content_end(text, line)?;
    if head >= last { return Ok(None); }
    let Some(initial) = class(g, head, kind)? else { return Ok(None) };
    if initial == Class::Space { return Ok(None); }
    let mut start = head;
    while start > first {
        let prev = g.prev(start)?;
        if class(g, prev, kind)? != Some(initial) { break; }
        if head.get() - prev.get() > OBJECT_SCAN_BYTES { return Ok(None); }
        start = prev;
    }
    let mut end = head;
    while end < last && class(g, end, kind)? == Some(initial) {
        end = g.next(end)?;
        if end.get() - head.get() > OBJECT_SCAN_BYTES { return Ok(None); }
    }
    if around {
        // Prefer following horizontal whitespace; at line end include
        // preceding whitespace instead. Never include a line separator.
        let word_end = end;
        while end < last && class(g, end, kind)? == Some(Class::Space) {
            end = g.next(end)?;
            if end.get() - head.get() > OBJECT_SCAN_BYTES { return Ok(None); }
        }
        if end == word_end {
            while start > first {
                let prev = g.prev(start)?;
                if class(g, prev, kind)? != Some(Class::Space) { break; }
                if head.get() - prev.get() > OBJECT_SCAN_BYTES { return Ok(None); }
                start = prev;
            }
        }
    }
    Ok(Some(Selection::new(start, end)))
}

/// Locate the nearest containing pair of the requested bracket type.
/// Same-type nesting is balanced across rows. This is lexical, not a parser.
fn bracket_pair(
    text: &TextBuffer, g: &mut Graphemes<'_>, mut at: ByteOffset, head: ByteOffset,
    open: char, close: char,
) -> Result<Option<(ByteOffset, ByteOffset)>> {
    let mut depth = 0u64;
    let start = loop {
        if head.get() - at.get() > OBJECT_SCAN_BYTES { return Ok(None); }
        match g.first_char(at)? {
            Some(c) if c == open => {
                if depth == 0 { break at; }
                depth -= 1;
            }
            // On a closing bracket, the cursor belongs to its own pair.
            Some(c) if c == close && at != head => depth += 1,
            _ => {}
        }
        if at.get() == 0 { return Ok(None); }
        at = g.prev(at)?;
    };
    at = start;
    depth = 0;
    while at.get() < text.byte_len() {
        if at.get() - start.get() > OBJECT_SCAN_BYTES { return Ok(None); }
        match g.first_char(at)? {
            Some(c) if c == open => depth += 1,
            Some(c) if c == close => {
                depth -= 1;
                if depth == 0 {
                    return Ok((at >= head).then_some((start, at)));
                }
            }
            _ => {}
        }
        at = g.next(at)?;
    }
    Ok(None)
}

/// Single-line quotes/backticks are paired from the start of the row.
/// An odd run of preceding backslashes escapes a quote.
fn quote_pair(
    text: &TextBuffer, g: &mut Graphemes<'_>, head: ByteOffset, quote: char,
) -> Result<Option<(ByteOffset, ByteOffset)>> {
    let line = text.line_of(head)?;
    let first = text.line_start(line)?;
    let last = line_content_end(text, line)?;
    if head.get() - first.get() > OBJECT_SCAN_BYTES { return Ok(None); }
    let mut at = first;
    let mut start = None;
    let mut escaped = false;
    while at < last {
        if at.get() - first.get() > OBJECT_SCAN_BYTES { return Ok(None); }
        let c = g.first_char(at)?;
        if c == Some(quote) && !escaped {
            if let Some(open) = start.take() {
                if open <= head && head <= at { return Ok(Some((open, at))); }
                if at > head { return Ok(None); }
            } else if at <= head {
                start = Some(at);
            } else {
                return Ok(None);
            }
        }
        escaped = c == Some('\\') && !escaped;
        at = g.next(at)?;
    }
    Ok(None)
}

/// Fresh, directional word selections. A visible block cursor is not a
/// range boundary. In particular, adjoining selections must never overlap
/// at the first glyph of the word on the right.
pub(super) fn word_selection(
    text: &TextBuffer,
    g: &mut Graphemes<'_>,
    selection: Selection,
    motion: Motion,
    count: u32,
) -> Result<Option<Selection>> {
    let (kind, direction, trailing) = match motion {
        Motion::Word { kind, direction } => (kind, direction, true),
        Motion::WordEnd(kind) => (kind, Direction::Forward, false),
        _ => return Ok(None),
    };
    let head = selection.head;
    match direction {
        Direction::Forward => {
            // Begin at the next unselected boundary, not the last displayed
            // selected glyph. Skip whitespace before the first selected word.
            let mut start = head;
            while class(g, start, kind)? == Some(Class::Space) {
                start = g.next(start)?;
            }
            if class(g, start, kind)?.is_none() {
                return Ok(Some(selection));
            }
            let mut end = start;
            for _ in 0..count {
                let mut next = end;
                while class(g, next, kind)? == Some(Class::Space) {
                    next = g.next(next)?;
                }
                if class(g, next, kind)?.is_none() {
                    break;
                }
                end = word_end(g, next, kind)?;
                if trailing {
                    // Include actual horizontal whitespace following the word,
                    // but do not delete a line separator with a single word.
                    let limit = line_content_end(text, text.line_of(next)?)?;
                    while end < limit && class(g, end, kind)? == Some(Class::Space) {
                        end = g.next(end)?;
                    }
                }
            }
            Ok(Some(Selection::new(start, end)))
        }
        Direction::Backward => {
            let mut start = head;
            for _ in 0..count {
                let next = previous_word(g, start, kind)?;
                if next == start {
                    break;
                }
                start = next;
            }
            if start == head {
                return Ok(Some(selection));
            }
            // From a bare cursor inside a word (or on its trailing space),
            // include that glyph. At a word start, or when continuing a
            // backward selection, the origin is strictly exclusive.
            let before = g.prev(head)?;
            let end = if selection.is_caret()
                && head < line_content_end(text, text.line_of(head)?)?
                && (class(g, head, kind)? == Some(Class::Space)
                    || class(g, before, kind)? == class(g, head, kind)?)
            {
                g.next(head)?
            } else {
                head
            };
            Ok(Some(Selection::new(end, start)))
        }
    }
}

fn find(
    text: &TextBuffer,
    g: &mut Graphemes<'_>,
    head: ByteOffset,
    target: char,
    direction: Direction,
    through: bool,
    count: u32,
) -> Result<Option<ByteOffset>> {
    let line = text.line_of(head)?;
    let start = text.line_start(line)?;
    let end = line_content_end(text, line)?;
    let mut at = head.min(end);
    let mut remaining = count;
    match direction {
        Direction::Forward => {
            // Search after the current grapheme; never cross the physical line.
            at = g.next(at)?;
            while at < end {
                let after = g.next(at)?;
                // Match a scalar anywhere in the grapheme, without cutting it.
                if g.contains_scalar(at, after, target)? {
                    remaining -= 1;
                    if remaining == 0 {
                        return Ok(Some(if through { after } else { at }));
                    }
                }
                at = after;
            }
        }
        Direction::Backward => {
            if !g.is_boundary(at)? {
                at = g.prev(at)?;
            }
            while at > start {
                let before = g.prev(at)?;
                if g.contains_scalar(before, at, target)? {
                    remaining -= 1;
                    if remaining == 0 {
                        return Ok(Some(if through { before } else { at }));
                    }
                }
                at = before;
            }
        }
    }
    Ok(None)
}

/// Target and optional preferred logical grapheme column. None for a failed
/// character search, so the caller can retain its original selection.
pub(super) fn target(
    text: &TextBuffer,
    g: &mut Graphemes<'_>,
    head: ByteOffset,
    motion: Motion,
    count: u32,
    preferred: Option<u64>,
) -> Result<Option<(ByteOffset, Option<u64>)>> {
    let line = || text.line_of(head);
    let result = match motion {
        Motion::Character(direction) => g.advance(head, direction, count)?,
        Motion::LineCharacter {
            direction,
            allow_end,
        } => {
            let line = line()?;
            let start = text.line_start(line)?;
            let end = line_content_end(text, line)?;
            let limit = if allow_end || start == end {
                end
            } else {
                g.prev(end)?
            };
            // Clamp the origin as well as the target; never cross LF/CRLF.
            let mut at = head.clamp(start, end);
            for _ in 0..count {
                match direction {
                    Direction::Forward if at < limit => at = g.next(at)?,
                    Direction::Backward if at > start => at = g.prev(at)?,
                    _ => break,
                }
            }
            at.clamp(start, limit)
        }
        Motion::LineLast => {
            let line = line()?;
            let start = text.line_start(line)?;
            let end = line_content_end(text, line)?;
            if start == end { end } else { g.prev(end)? }
        }
        Motion::WordOnLine => {
            let end = line_content_end(text, line()?)?;
            let mut at = head.min(end);
            for _ in 0..count {
                let next = next_word_until(g, at, WordKind::Word, end)?;
                if next == at {
                    break;
                }
                at = next;
            }
            at
        }
        Motion::Line(direction) | Motion::LineCaret(direction) => {
            let line = line()?;
            let start = text.line_start(line)?;
            let end = line_content_end(text, line)?;
            let column = match preferred {
                Some(value) => value,
                None => g.column(start, head.min(end))?,
            };
            let next = match direction {
                Direction::Forward => line
                    .get()
                    .saturating_add(u64::from(count))
                    .min(text.line_count() - 1),
                Direction::Backward => line.get().saturating_sub(u64::from(count)),
            };
            let next = LineIndex::new(next);
            let start = text.line_start(next)?;
            let end = line_content_end(text, next)?;
            let mut target = g.at_column(start, end, column)?;
            if matches!(motion, Motion::LineCaret(_)) && target == end && start != end {
                target = g.prev(end)?;
            }
            return Ok(Some((target, Some(column))));
        }
        Motion::LineStartRelative(direction) => {
            let from = line()?.get();
            let next = match direction {
                Direction::Forward => from
                    .saturating_add(u64::from(count))
                    .min(text.line_count() - 1),
                Direction::Backward => from.saturating_sub(u64::from(count)),
            };
            text.line_start(LineIndex::new(next))?
        }
        Motion::LineStart => text.line_start(line()?)?,
        Motion::LineEnd => line_content_end(text, line()?)?,
        Motion::FirstNonWhitespace => {
            let line = line()?;
            let end = line_content_end(text, line)?;
            let mut at = text.line_start(line)?;
            while at < end && g.first_char(at)?.is_some_and(char::is_whitespace) {
                at = g.next(at)?;
            }
            at
        }
        Motion::DocumentStart => offset(0),
        Motion::DocumentEnd => offset(text.byte_len()),
        Motion::LastLineStart => {
            let mut last = LineIndex::new(text.line_count() - 1);
            // A final LF terminates the prior row; it does not add a visible
            // occupied line for a character-position navigation command.
            if last.get() > 0 && text.line_start(last)? == offset(text.byte_len()) {
                last = LineIndex::new(last.get() - 1);
            }
            text.line_start(last)?
        }
        Motion::GoToLine(number) => {
            text.line_start(LineIndex::new(number.min(text.line_count() - 1)))?
        }
        Motion::Word { kind, direction } => {
            let mut at = head;
            for _ in 0..count {
                let next = match direction {
                    Direction::Forward => next_word(g, at, kind)?,
                    Direction::Backward => previous_word(g, at, kind)?,
                };
                if next == at {
                    break;
                }
                at = next;
            }
            at
        }
        Motion::WordEnd(kind) => {
            let mut at = head;
            for _ in 0..count {
                let next = word_end(g, at, kind)?;
                if next == at {
                    break;
                }
                at = next;
            }
            at
        }
        Motion::Find {
            target,
            direction,
            through,
        } => {
            return Ok(find(text, g, head, target, direction, through, count)?.map(|at| (at, None)));
        }
    };
    Ok(Some((result, None)))
}

/// Inclusive physical line indices represented by a selection. An end exactly
/// at the next line start belongs to the previous covered line.
pub(super) fn covered_lines(text: &TextBuffer, selection: Selection) -> Result<(u64, u64)> {
    let range = selection.range();
    let first = text.line_of(range.start())?.get();
    let mut last = text.line_of(range.end())?.get();
    if !range.is_empty() && range.end() == text.line_start(LineIndex::new(last))? {
        last -= 1;
    }
    Ok((first, last))
}

/// Repeating whole-line selection extends an existing block by count lines
/// in the requested direction. A partial selection first rounds outward.
pub(super) fn select_lines(
    text: &TextBuffer,
    selection: Selection,
    direction: Direction,
    count: u32,
    extend: bool,
) -> Result<Selection> {
    let (mut first, mut last) = covered_lines(text, selection)?;
    let range = selection.range();
    let whole = !range.is_empty()
        && range.start() == text.line_start(LineIndex::new(first))?
        && range.end() == text.line_range(LineIndex::new(last))?.end();
    let extra = u64::from(if extend && whole { count } else { count - 1 });
    match direction {
        Direction::Forward => last = last.saturating_add(extra).min(text.line_count() - 1),
        Direction::Backward => first = first.saturating_sub(extra),
    }
    let start = text.line_start(LineIndex::new(first))?;
    let end = text.line_range(LineIndex::new(last))?.end();
    Ok(match direction {
        Direction::Forward => Selection::new(start, end),
        Direction::Backward => Selection::new(end, start),
    })
}

/// Remove the selected physical lines. If the last logical line has no LF,
/// consume its preceding line ending too, instead of leaving a phantom row.
pub(super) fn delete_lines(
    text: &TextBuffer,
    selection: Selection,
    count: u32,
) -> Result<Selection> {
    let selected = select_lines(text, selection, Direction::Forward, count, false)?;
    let range = selected.range();
    let (_, last) = covered_lines(text, selected)?;
    if last == text.line_count() - 1
        && range.start().get() > 0
        && range.end().get() == text.byte_len()
    {
        let first = text.line_of(range.start())?.get();
        let start = line_content_end(text, LineIndex::new(first - 1))?;
        Ok(Selection::new(start, range.end()))
    } else {
        Ok(selected)
    }
}

/// Expand a caret deletion to whole graphemes even if an externally supplied
/// caret is positioned between code points of a single grapheme.
pub(super) fn delete_chars(
    g: &mut Graphemes<'_>,
    selection: Selection,
    direction: Direction,
    count: u32,
) -> Result<Selection> {
    if !selection.is_caret() {
        return Ok(selection);
    }
    let head = selection.head;
    if g.is_boundary(head)? {
        return Ok(Selection::new(head, g.advance(head, direction, count)?));
    }
    let left = g.prev(head)?;
    let right = g.next(head)?;
    Ok(match direction {
        Direction::Forward => Selection::new(left, g.advance(right, direction, count - 1)?),
        Direction::Backward => Selection::new(right, g.advance(left, direction, count - 1)?),
    })
}
