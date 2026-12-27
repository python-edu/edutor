//! Toggle the language's line comment without changing line endings.
use super::{CommandError, Result, motion};
use crate::{
    document::SelectionSet,
    text::{ByteOffset, ByteRange, Edit, LineIndex, TextBuffer, TextError},
};

pub(super) fn plan(text: &TextBuffer, selections: &SelectionSet, marker: &str) -> Result<Vec<Edit>> {
    if !matches!(marker, "#" | "//" | "--" | ";" | "%") {
        return Err(CommandError::InvalidCommentPrefix);
    }
    let marker_len = marker.len();
    let mut rows = Vec::new();
    let mut next_line = 0;
    for &selection in selections.as_slice() {
        let (first, last) = motion::covered_lines(text, selection)?;
        for index in first.max(next_line)..=last {
            let line = LineIndex::new(index);
            let start = text.line_start(line)?;
            let end = motion::line_content_end(text, line)?;
            let mut at = start.get();
            let mut sample = [0; 3];
            let mut used = 0;
            // Keep at most the marker plus one space. Very long lines
            // need not be materialized merely to inspect their prefix.
            text.visit_chunks(ByteRange::new(start, end)?, |chunk| {
                for b in chunk.bytes() {
                    if used == 0 && matches!(b, b' ' | b'\t') {
                        at += 1;
                    } else {
                        if used == marker_len + 1 { break; }
                        sample[used] = b;
                        used += 1;
                    }
                }
                Ok(())
            })?;
            if used == 0 || (index == 0 && marker == "#" && sample.starts_with(b"#!")) {
                continue;
            }
            let remove = if sample[..used].starts_with(marker.as_bytes()) {
                marker_len + usize::from(sample.get(marker_len) == Some(&b' '))
            } else { 0 };
            rows.try_reserve(1).map_err(|_| TextError::TooLarge)?;
            rows.push((at, remove));
        }
        next_line = next_line.max(last + 1);
    }
    let uncomment = rows.iter().all(|(_, remove)| *remove != 0);
    let insert = format!("{marker} ");
    rows.into_iter().map(|(at, remove)| {
        let start = ByteOffset::new(at);
        Ok(if uncomment {
            Edit::new(ByteRange::from_bytes(at, at + remove as u64)?, "")
        } else {
            // Comment the whole block, including already-commented rows.
            // A second toggle then restores a mixed block exactly.
            Edit::new(ByteRange::at(start), insert.clone())
        })
    }).collect()
}
