//! Bounded provisional byte viewport. No rendering, edit state or copy engine.
use super::{Frame, Motion, Row};
use crate::text::{Result, SourceStamp, TextError};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

const CACHE: usize = 256 * 1024;
const LOOK_BEHIND: u64 = 64 * 1024;
const MAX_SCAN: u64 = 2 * 1024 * 1024;
const SCREEN_ROWS: usize = 40;
const PREVIEW_BYTES: usize = 512;
const INDEX_STRIDE: u64 = 1024 * 1024;

/// Independent of text encoding: one prefix count per MiB, plus total.
/// Only a verified, complete index is published to the viewport worker.
pub(super) struct RawLineIndex {
    prefixes: Vec<u64>,
    total: u64,
}
impl RawLineIndex {
    pub(super) fn scan(source: &SourceStamp, mut proceed: impl FnMut() -> bool) -> Result<Self> {
        let mut file = source.reopen()?;
        let mut bytes = vec![0; INDEX_STRIDE as usize];
        let mut prefixes = vec![0];
        let mut total = 0;
        let mut remaining = source.len();
        while remaining != 0 {
            if !proceed() { return Err(TextError::Cancelled); }
            let n = remaining.min(INDEX_STRIDE) as usize;
            if let Err(error) = file.read_exact(&mut bytes[..n]) {
                source.verify(&file)?;
                return Err(error.into());
            }
            total += bytes[..n].iter().filter(|&&b| b == b'\n').count() as u64;
            remaining -= n as u64;
            prefixes.push(total);
        }
        source.verify(&file)?;
        Ok(Self { prefixes, total: total + 1 })
    }
}


pub(super) struct Reader {
    pub(super) file: File,
    len: u64,
    start: u64,
    cache: Vec<u8>,
    anchor: u64,
    known_line: Option<u64>,
    index: Option<RawLineIndex>,
}

impl Reader {
    pub(super) fn new(file: File, len: u64) -> Self {
        Self {
            file,
            len,
            start: 0,
            cache: Vec::new(),
            anchor: 0,
            known_line: Some(0),
            index: None,
        }
    }

    pub(super) fn install_index(&mut self, index: RawLineIndex) {
        self.index = Some(index);
    }

    fn resolve_line(&mut self) -> io::Result<()> {
        if self.known_line.is_some() { return Ok(()); }
        let Some(index) = &self.index else { return Ok(()); };
        let block = self.anchor / INDEX_STRIDE;
        let mut lines = index.prefixes[block as usize];
        let mut pos = block * INDEX_STRIDE;
        while pos < self.anchor {
            self.ensure(pos)?;
            let i = (pos - self.start) as usize;
            let n = (self.cache.len() - i).min((self.anchor - pos) as usize);
            lines += self.cache[i..i+n].iter().filter(|&&b| b == b'\n').count() as u64;
            pos += n as u64;
        }
        self.known_line = Some(lines);
        Ok(())
    }

    // One bounded window includes both forward read-ahead and backward scroll.
    // Refill only when the requested byte is outside the cached window.
    fn ensure(&mut self, pos: u64) -> io::Result<()> {
        if pos >= self.len {
            return Ok(());
        }
        if pos >= self.start && pos < self.start + self.cache.len() as u64 {
            return Ok(());
        }
        let start = pos.saturating_sub(LOOK_BEHIND);
        // Keep the previous valid cache if this I/O fails. Never publish a
        // partially overwritten cache under a different source byte range.
        let mut bytes = vec![0; (self.len - start).min(CACHE as u64) as usize];
        self.file.seek(SeekFrom::Start(start))?;
        self.file.read_exact(&mut bytes)?;
        self.start = start;
        self.cache = bytes;
        Ok(())
    }

    fn byte(&mut self, pos: u64) -> io::Result<u8> {
        self.ensure(pos)?;
        Ok(self.cache[(pos - self.start) as usize])
    }

    // Scan only a bounded distance. Extremely long lines require a separate
    // horizontal/visual-segment policy; never block waiting for the whole line.
    fn next_line(&mut self, mut pos: u64, budget: &mut u64) -> io::Result<Option<u64>> {
        while pos < self.len && *budget > 0 {
            self.ensure(pos)?;
            let index = (pos - self.start) as usize;
            let count = (self.cache.len() - index).min(*budget as usize);
            let section = &self.cache[index..index + count];
            if let Some(n) = section.iter().position(|&b| b == b'\n') {
                *budget -= n as u64 + 1;
                return Ok(Some(pos + n as u64 + 1));
            }
            pos += count as u64;
            *budget -= count as u64;
        }
        if pos == self.len {
            Ok(None)
        } else {
            Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "line scan budget exhausted",
            ))
        }
    }

    fn previous_line(&mut self, anchor: u64, budget: &mut u64) -> io::Result<u64> {
        if anchor == 0 {
            return Ok(0);
        }
        // Exclude the LF directly before the present line.
        let mut end = anchor - 1;
        while end > 0 && *budget > 0 {
            self.ensure(end - 1)?;
            let index = (end - self.start) as usize;
            let count = index.min(*budget as usize);
            let section = &self.cache[index - count..index];
            if let Some(n) = section.iter().rposition(|&b| b == b'\n') {
                *budget -= (count - n) as u64;
                return Ok(end - count as u64 + n as u64 + 1);
            }
            end -= count as u64;
            *budget -= count as u64;
        }
        if end == 0 {
            Ok(0)
        } else {
            Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "line scan budget exhausted",
            ))
        }
    }

    pub(super) fn motion(&mut self, motion: Motion) -> io::Result<()> {
        let mut budget = MAX_SCAN;
        match motion {
            Motion::Jump(offset) => {
                let pos = offset.min(self.len);
                let anchor = if pos == 0 {
                    0
                } else if self.byte(pos - 1)? == b'\n' {
                    pos
                } else if let Some(next) = self.next_line(pos, &mut budget)? {
                    next
                } else {
                    // EOF without a trailing LF: locate the final line.
                    self.previous_line(self.len, &mut budget)?
                };
                self.anchor = anchor;
                self.known_line = (anchor == 0).then_some(0);
            }
            Motion::Scroll(delta) => {
                // Commit the anchor only once the entire motion succeeds.
                let mut anchor = self.anchor;
                let mut known = self.known_line;
                for _ in 0..delta.unsigned_abs() {
                    let next = if delta > 0 {
                        self.next_line(anchor, &mut budget)?.unwrap_or(anchor)
                    } else {
                        self.previous_line(anchor, &mut budget)?
                    };
                    if next == anchor {
                        break;
                    }
                    anchor = next;
                    known = known.map(|n| {
                        if delta > 0 {
                            n + 1
                        } else {
                            n.saturating_sub(1)
                        }
                    });
                }
                self.anchor = anchor;
                self.known_line = if anchor == 0 { Some(0) } else { known };
            }
        }
        Ok(())
    }

    pub(super) fn frame(&mut self, opening: u64, request: u64) -> io::Result<Frame> {
        self.resolve_line()?;
        let mut pos = self.anchor;
        let mut remaining = MAX_SCAN;
        let mut rows = Vec::new();
        let mut truncated = false;
        for _ in 0..SCREEN_ROWS {
            self.ensure(pos)?;
            // Exact source bytes, including the LF if present. A clipped
            // line is preview-only and cannot be captured for editing.
            let mut bytes = Vec::new();
            for byte_pos in pos..self.len.min(pos.saturating_add(PREVIEW_BYTES as u64)) {
                let byte = self.byte(byte_pos)?;
                bytes.push(byte);
                if byte == b'\n' {
                    break;
                }
            }
            let complete = pos + bytes.len() as u64 == self.len || bytes.last() == Some(&b'\n');
            rows.push(Row {
                start: pos,
                bytes,
                complete,
            });
            if pos == self.len {
                break;
            }
            match self.next_line(pos, &mut remaining) {
                Ok(Some(next)) => pos = next,
                Ok(None) => break,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    truncated = true;
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(Frame {
            opening,
            source_len: self.len,
            request,
            anchor: self.anchor,
            known_line: self.known_line,
            total_lines: self.index.as_ref().map(|index| index.total),
            rows,
            truncated,
        })
    }
}
