//! Chunked Unicode grapheme navigation. The only module using the Unicode
//! segmentation dependency. Never materialize the complete document or line.
use super::{CommandError, Direction, Result};
use crate::text::{ByteOffset, ByteRange, TextBuffer, TextError};
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

const WINDOW: usize = 8 * 1024;

#[derive(Default)]
struct Chunk {
    start: usize,
    text: String,
}

impl Chunk {
    fn end(&self) -> usize {
        self.start + self.text.len()
    }
}

pub(crate) struct Graphemes<'a> {
    text: &'a TextBuffer,
    len: usize,
    chunk: Chunk,
}

impl<'a> Graphemes<'a> {
    pub(crate) fn new(text: &'a TextBuffer) -> Result<Self> {
        Ok(Self {
            text,
            len: usize::try_from(text.byte_len()).map_err(|_| TextError::TooLarge)?,
            chunk: Chunk::default(),
        })
    }

    fn align_before(&self, mut offset: usize) -> Result<usize> {
        while !self.text.is_boundary(ByteOffset::new(offset as u64))? {
            offset -= 1;
        }
        Ok(offset)
    }

    fn read_chunk(&self, start: usize, end: usize) -> Result<Chunk> {
        Ok(Chunk {
            start,
            text: self
                .text
                .read(ByteRange::from_bytes(start as u64, end as u64)?)?,
        })
    }

    fn after(&self, start: usize) -> Result<Chunk> {
        let end = self.align_before(start.saturating_add(WINDOW).min(self.len))?;
        self.read_chunk(start, end)
    }

    fn before(&self, end: usize) -> Result<Chunk> {
        let start = self.align_before(end.saturating_sub(WINDOW))?;
        self.read_chunk(start, end)
    }

    fn ensure(&mut self, pos: usize, direction: Direction) -> Result<()> {
        let current = match direction {
            Direction::Forward => self.chunk.start <= pos && pos < self.chunk.end(),
            Direction::Backward => self.chunk.start < pos && pos <= self.chunk.end(),
        };
        if !current {
            let start = self.align_before(pos.saturating_sub(WINDOW / 2))?;
            self.chunk = self.after(start)?;
        }
        Ok(())
    }

    fn step(&mut self, cursor: &mut GraphemeCursor, direction: Direction) -> Result<Option<usize>> {
        let pos = cursor.cur_cursor();
        if (pos == self.len && direction == Direction::Forward)
            || (pos == 0 && direction == Direction::Backward)
        {
            return Ok(None);
        }
        self.ensure(pos, direction)?;
        loop {
            let result = match direction {
                Direction::Forward => cursor.next_boundary(&self.chunk.text, self.chunk.start),
                Direction::Backward => cursor.prev_boundary(&self.chunk.text, self.chunk.start),
            };
            match result {
                Ok(boundary) => return Ok(boundary),
                Err(GraphemeIncomplete::NextChunk) => self.chunk = self.after(self.chunk.end())?,
                Err(GraphemeIncomplete::PrevChunk) => self.chunk = self.before(self.chunk.start)?,
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let context = self.before(end)?;
                    cursor.provide_context(&context.text, context.start);
                }
                Err(GraphemeIncomplete::InvalidOffset) => {
                    return Err(CommandError::GraphemeContext);
                }
            }
        }
    }

    pub(super) fn advance(
        &mut self,
        offset: ByteOffset,
        direction: Direction,
        count: u32,
    ) -> Result<ByteOffset> {
        let start = usize::try_from(offset.get()).map_err(|_| TextError::TooLarge)?;
        let mut cursor = GraphemeCursor::new(start, self.len, true);
        let mut pos = start;
        for _ in 0..count {
            let Some(next) = self.step(&mut cursor, direction)? else {
                break;
            };
            pos = next;
        }
        Ok(ByteOffset::new(pos as u64))
    }

    pub(crate) fn next(&mut self, offset: ByteOffset) -> Result<ByteOffset> {
        self.advance(offset, Direction::Forward, 1)
    }

    pub(crate) fn prev(&mut self, offset: ByteOffset) -> Result<ByteOffset> {
        self.advance(offset, Direction::Backward, 1)
    }

    pub(crate) fn is_boundary(&mut self, offset: ByteOffset) -> Result<bool> {
        let pos = usize::try_from(offset.get()).map_err(|_| TextError::TooLarge)?;
        if pos == 0 || pos == self.len {
            return Ok(true);
        }
        self.ensure(pos, Direction::Forward)?;
        let mut cursor = GraphemeCursor::new(pos, self.len, true);
        loop {
            match cursor.is_boundary(&self.chunk.text, self.chunk.start) {
                Ok(value) => return Ok(value),
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let context = self.before(end)?;
                    cursor.provide_context(&context.text, context.start);
                }
                Err(GraphemeIncomplete::NextChunk) => self.chunk = self.after(self.chunk.end())?,
                Err(GraphemeIncomplete::PrevChunk) => self.chunk = self.before(self.chunk.start)?,
                Err(GraphemeIncomplete::InvalidOffset) => {
                    return Err(CommandError::GraphemeContext);
                }
            }
        }
    }

    pub(super) fn first_char(&mut self, offset: ByteOffset) -> Result<Option<char>> {
        let pos = usize::try_from(offset.get()).map_err(|_| TextError::TooLarge)?;
        if pos == self.len {
            return Ok(None);
        }
        self.ensure(pos, Direction::Forward)?;
        Ok(self.chunk.text[pos - self.chunk.start..].chars().next())
    }

    /// Avoid a backing read for each character in a line search. A grapheme
    /// that straddles the cached chunk still uses the checked streaming API.
    pub(super) fn contains_scalar(
        &self,
        start: ByteOffset,
        end: ByteOffset,
        target: char,
    ) -> Result<bool> {
        let a = start.get() as usize;
        let b = end.get() as usize;
        if self.chunk.start <= a && b <= self.chunk.end() {
            return Ok(self.chunk.text[a - self.chunk.start..b - self.chunk.start].contains(target));
        }
        let mut hit = false;
        self.text
            .visit_chunks(ByteRange::new(start, end)?, |chunk| {
                hit |= chunk.contains(target);
                Ok(())
            })?;
        Ok(hit)
    }

    /// Count logical extended graphemes, not visual cells.
    pub(super) fn column(&mut self, start: ByteOffset, end: ByteOffset) -> Result<u64> {
        Ok(self.column_prefix(start, end, u64::MAX)?.1)
    }

    /// Count a bounded prefix so a presentation request cannot lock the UI
    /// on a physical line that spans megabytes. Return the last full boundary,
    /// its distance from start, and whether the requested endpoint was reached.
    pub(crate) fn column_prefix(
        &mut self,
        start: ByteOffset,
        end: ByteOffset,
        limit: u64,
    ) -> Result<(ByteOffset, u64, bool)> {
        let mut cursor = GraphemeCursor::new(start.get() as usize, self.len, true);
        let mut last = start;
        let mut count = 0;
        while last < end && count < limit {
            match self.step(&mut cursor, Direction::Forward)? {
                Some(boundary) if boundary <= end.get() as usize => {
                    last = ByteOffset::new(boundary as u64);
                    count += 1;
                }
                _ => return Ok((last, count, true)),
            }
        }
        Ok((last, count, last == end))
    }

    pub(super) fn at_column(
        &mut self,
        start: ByteOffset,
        end: ByteOffset,
        column: u64,
    ) -> Result<ByteOffset> {
        let mut cursor = GraphemeCursor::new(start.get() as usize, self.len, true);
        let mut pos = start;
        for _ in 0..column {
            if pos >= end {
                break;
            }
            let Some(next) = self.step(&mut cursor, Direction::Forward)? else {
                break;
            };
            if next as u64 > end.get() {
                break;
            }
            pos = ByteOffset::new(next as u64);
        }
        Ok(pos)
    }
}
