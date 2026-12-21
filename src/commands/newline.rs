//! Shared newline/open-line planning in original document coordinates.
//! No profile, filesystem, syntax-server or renderer dependencies.
use super::{CommandError, Result, motion};
use crate::{
    document::{DocumentVersion, SelectionAfter, SelectionSet, Transaction, ViewId},
    text::{ByteOffset, ByteRange, Edit, LineIndex, TextBuffer, TextError},
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinePlacement {
    AtSelection,
    Below,
    Above,
}
impl LinePlacement {
    pub const fn id(self) -> &'static str {
        match self {
            Self::AtSelection => "edit.text.newline",
            Self::Below => "edit.lines.open_below",
            Self::Above => "edit.lines.open_above",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IndentLanguage {
    #[default]
    Plain,
    Python,
    Toml,
}

// Never read an entire enormous physical line just to determine indentation.
const LINE_SCAN: u64 = 16 * 1024;
const STYLE_LINES: u64 = 24;
const MAX_INSERT_BYTES: usize = 64 * 1024 * 1024;

fn line_prefix(text: &TextBuffer, line: LineIndex, end: ByteOffset, limit: u64) -> Result<(String, bool)> {
    let start = text.line_start(line)?;
    let mut stop = end.get().min(start.get().saturating_add(limit));
    while !text.is_boundary(ByteOffset::new(stop))? {
        stop -= 1;
    }
    Ok((text.read(ByteRange::new(start, ByteOffset::new(stop))?)?, stop == end.get()))
}

fn leading(value: &str) -> &str {
    let rest = value.trim_start_matches([' ', '\t']);
    &value[..value.len() - rest.len()]
}

// Check only a bounded local context. Existing tabs win when the current
// indentation uses them; otherwise use observed small space increments.
fn unit(text: &TextBuffer, line: LineIndex, indent: &str) -> Result<String> {
    if indent.contains('\t') {
        return Ok("\t".into());
    }
    let mut width = 4;
    let first = line.get().saturating_sub(STYLE_LINES);
    for row in first..=line.get() {
        let row = LineIndex::new(row);
        let end = motion::line_content_end(text, row)?;
        let (prefix, _) = line_prefix(text, row, end, 128)?;
        let sample = leading(&prefix);
        if sample.contains('\t') && indent.is_empty() {
            return Ok("\t".into());
        }
        if !sample.contains('\t') && (2..width).contains(&sample.len()) {
            width = sample.len();
        }
    }
    Ok(" ".repeat(width))
}

// Lightweight syntax fallback: skip strings and comments, recognize a Python
// block colon and open Python/TOML collections. No cross-line parser assumed.
fn adds_indent(value: &str, language: IndentLanguage) -> bool {
    if language == IndentLanguage::Plain { return false; }
    let mut quote = None;
    let mut escaped = false;
    let mut last = None;
    let mut depth = 0i32;
    for ch in value.chars() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' && (language == IndentLanguage::Python || q == '"') {
                escaped = true;
            } else if ch == q {
                quote = None;
                last = Some(ch);
            }
            continue;
        }
        match ch {
            '#' => break,
            '\'' | '"' => { quote = Some(ch); last = Some(ch); }
            '(' | '[' | '{' => { depth += 1; last = Some(ch); }
            ')' | ']' | '}' => { depth -= 1; last = Some(ch); }
            ch if !ch.is_whitespace() => last = Some(ch),
            _ => {}
        }
    }
    quote.is_none() && (depth > 0 || language == IndentLanguage::Python && last == Some(':'))
}

fn indentation(text: &TextBuffer, mut line: LineIndex, mut end: ByteOffset, mut after: bool, language: IndentLanguage) -> Result<String> {
    // At a genuinely empty row, the preceding physical line is the fallback.
    if text.line_start(line)? == motion::line_content_end(text, line)? && line.get() > 0 {
        line = LineIndex::new(line.get() - 1);
        end = motion::line_content_end(text, line)?;
        after = true;
    }
    let (prefix, complete) = line_prefix(text, line, end, LINE_SCAN)?;
    let indent = leading(&prefix);
    if !complete && indent.len() == prefix.len() {
        return Err(TextError::TooLarge.into());
    }
    let mut result = indent.to_owned();
    if after && complete && adds_indent(&prefix, language) {
        result.push_str(&unit(text, line, indent)?);
    }
    Ok(result)
}

pub(super) fn plan(
    text: &TextBuffer, expected: DocumentVersion, view: ViewId, selections: &SelectionSet,
    placement: LinePlacement, newline: &str, language: IndentLanguage,
) -> Result<Transaction> {
    if !matches!(newline, "\n" | "\r\n") { return Err(CommandError::InvalidNewline); }
    // A physical insertion position is unique even if several carets
    // are on the same row. The primary selection follows its insertion.
    let mut plans = BTreeMap::<(ByteOffset, ByteOffset), (String, usize, bool)>::new();
    let mut total = 0usize;
    for (i, &selection) in selections.as_slice().iter().enumerate() {
        let range = match placement {
            LinePlacement::AtSelection => selection.range(),
            LinePlacement::Below | LinePlacement::Above => {
                let (first, last) = motion::covered_lines(text, selection)?;
                let position = if placement == LinePlacement::Below {
                    motion::line_content_end(text, LineIndex::new(last))?
                } else {
                    text.line_start(LineIndex::new(first))?
                };
                ByteRange::at(position)
            }
        };
        let key = (range.start(), range.end());
        let primary = i == selections.primary_index();
        if let Some(existing) = plans.get_mut(&key) {
            existing.2 |= primary;
            continue;
        }
        let line = text.line_of(range.start())?;
        let after = placement != LinePlacement::Above;
        let end = if placement == LinePlacement::AtSelection {
            range.start().min(motion::line_content_end(text, line)?)
        } else {
            motion::line_content_end(text, line)?
        };
        let indent = indentation(text, line, end, after, language)?;
        let (value, offset) = if after {
            let value = format!("{newline}{indent}");
            let offset = value.len();
            (value, offset)
        } else {
            let offset = indent.len();
            (format!("{indent}{newline}"), offset)
        };
        total = total.saturating_add(value.len());
        if total > MAX_INSERT_BYTES { return Err(TextError::TooLarge.into()); }
        plans.insert(key, (value, offset, primary));
    }
    let mut primary = 0;
    let mut edits = Vec::new();
    let mut offsets = Vec::new();
    for ((start, end), (value, offset, is_primary)) in plans {
        if is_primary { primary = edits.len(); }
        edits.push(Edit::new(ByteRange::new(start, end)?, value));
        offsets.push(offset);
    }
    Ok(Transaction {
        expected, view, selections: selections.clone(), edits,
        after: SelectionAfter::EditCarets { primary, offsets },
        group: None,
    })
}
