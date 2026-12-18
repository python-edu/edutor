//! Immutable revisions of editable UTF-8 text backed by memory or private disk
//! snapshots. All consumers use the same coordinates and editing operations.
//! No terminal, keymap, language or document-lifecycle dependencies.

mod backing;
mod tree;
mod types;

pub use types::{
    ByteOffset, BytePosition, ByteRange, Edit, LineIndex, Result, SnapshotProgress, TextError,
};

pub use backing::SourceStamp;
use backing::{Backing, PrivateSnapshot};
use std::{
    fs::File,
    io::{BufReader, Read, Write},
    path::Path,
    sync::Arc,
};
use tree::{CHUNK, Link};

// Leave room for the implicit final logical line even if all bytes are LF.
const MAX_BYTES: u64 = u64::MAX - 1;

/// A cheap immutable text revision. Clone shares unchanged pieces, including
/// disk backing. An edit returns a new revision without changing this one.
#[derive(Clone, Default)]
pub struct TextBuffer {
    root: Link,
}

impl From<&str> for TextBuffer {
    fn from(text: &str) -> Self {
        Self {
            root: tree::from_str(text),
        }
    }
}

impl TextBuffer {
    /// Copy and index a source in one pass into a privately owned snapshot.
    /// The caller supplies an existing trusted cache directory. It must not
    /// alter snapshot files. The callback receives exact progress, returns
    /// false to cancel, and can yield to interactive work. Operation is
    /// synchronous: invoke it on a preparation worker, never the UI thread.
    /// Metadata checks detect common source conflicts, not an atomic snapshot
    /// against arbitrary concurrent writers. Normal save/watch is separate.
    pub fn snapshot(
        source: &Path,
        cache_root: &Path,
        progress: impl FnMut(SnapshotProgress) -> bool,
    ) -> Result<Self> {
        let (source, input) = SourceStamp::open(source)?;
        Self::snapshot_verified(&source, input, cache_root, progress)
    }

    /// Prepare a replacement document and return the exact checked source
    /// identity, for the external-change lifecycle.
    pub fn snapshot_with_stamp(
        source: &Path,
        cache_root: &Path,
    ) -> Result<(Self, Arc<SourceStamp>)> {
        let (stamp, input) = SourceStamp::open(source)?;
        let text = Self::snapshot_verified(&stamp, input, cache_root, |_| true)?;
        Ok((text, Arc::new(stamp)))
    }

    /// Both opening workers are tied to the same checked source identity.
    pub(crate) fn snapshot_verified(
        source: &SourceStamp,
        input: File,
        cache_root: &Path,
        mut progress: impl FnMut(SnapshotProgress) -> bool,
    ) -> Result<Self> {
        let total = source.len();
        if total > MAX_BYTES {
            return Err(TextError::TooLarge);
        }
        source.verify(&input)?;
        if !progress(SnapshotProgress {
            copied_bytes: 0,
            total_bytes: total,
        }) {
            return Err(TextError::Cancelled);
        }
        let backing = Arc::new(Backing::Disk(PrivateSnapshot::create(cache_root)?));
        let Backing::Disk(snapshot) = backing.as_ref() else {
            unreachable!()
        };
        let mut output = snapshot.lock()?;
        let mut reader = BufReader::new(input);
        let mut leaves = Vec::new();
        let mut start = 0;
        while start < total {
            let mut bytes = vec![0; (total - start).min(CHUNK as u64) as usize];
            if let Err(error) = reader.read_exact(&mut bytes) {
                source.verify(reader.get_ref())?;
                return Err(error.into());
            }
            // Extend a chunk by up to three bytes if it cuts a UTF-8 character.
            loop {
                match std::str::from_utf8(&bytes) {
                    Ok(_) => break,
                    Err(error)
                        if error.error_len().is_none() && start + (bytes.len() as u64) < total =>
                    {
                        let mut next = [0];
                        if let Err(error) = reader.read_exact(&mut next) {
                            source.verify(reader.get_ref())?;
                            return Err(error.into());
                        }
                        bytes.push(next[0]);
                    }
                    Err(error) => {
                        source.verify(reader.get_ref())?;
                        return Err(error.into());
                    }
                }
            }
            output.write_all(&bytes)?;
            leaves.push(tree::leaf(backing.clone(), start, &bytes));
            start += bytes.len() as u64;
            if !progress(SnapshotProgress {
                copied_bytes: start,
                total_bytes: total,
            }) {
                return Err(TextError::Cancelled);
            }
        }
        source.verify(reader.get_ref())?;
        output.flush()?;
        drop(output);
        Ok(Self {
            root: tree::build(&leaves),
        })
    }

    pub fn byte_len(&self) -> u64 {
        self.root.as_ref().map_or(0, |node| node.bytes)
    }

    pub fn is_empty(&self) -> bool {
        self.byte_len() == 0
    }

    /// LF is the line break. CRLF bytes are preserved; a trailing LF creates
    /// a final empty logical line. An empty buffer has one line.
    pub fn line_count(&self) -> u64 {
        1 + self.root.as_ref().map_or(0, |node| node.lf)
    }

    pub fn is_boundary(&self, offset: ByteOffset) -> Result<bool> {
        if offset.get() > self.byte_len() {
            return Err(TextError::OutOfBounds(offset));
        }
        match &self.root {
            Some(root) => tree::is_boundary(root, offset.get()),
            None => Ok(true),
        }
    }

    fn check_boundary(&self, offset: ByteOffset) -> Result<()> {
        if self.is_boundary(offset)? {
            Ok(())
        } else {
            Err(TextError::InvalidBoundary(offset))
        }
    }

    fn check_range(&self, range: ByteRange) -> Result<()> {
        self.check_boundary(range.start())?;
        self.check_boundary(range.end())
    }

    pub fn line_start(&self, line: LineIndex) -> Result<ByteOffset> {
        if line.get() >= self.line_count() {
            return Err(TextError::InvalidLine(line));
        }
        if line.get() == 0 {
            return Ok(ByteOffset::new(0));
        }
        Ok(ByteOffset::new(
            tree::nth_lf(self.root.as_ref().unwrap(), line.get() - 1)? + 1,
        ))
    }

    /// Entire physical line including its LF or CRLF, if present.
    pub fn line_range(&self, line: LineIndex) -> Result<ByteRange> {
        let start = self.line_start(line)?;
        let end = if line.get() + 1 == self.line_count() {
            ByteOffset::new(self.byte_len())
        } else {
            self.line_start(LineIndex::new(line.get() + 1))?
        };
        ByteRange::new(start, end)
    }

    /// The number of line breaks before a valid byte position, including EOF.
    pub fn line_of(&self, offset: ByteOffset) -> Result<LineIndex> {
        self.check_boundary(offset)?;
        let n = match &self.root {
            Some(root) => tree::preceding_lf(root, offset.get())?,
            None => 0,
        };
        Ok(LineIndex::new(n))
    }

    pub fn byte_position(&self, offset: ByteOffset) -> Result<BytePosition> {
        let line = self.line_of(offset)?;
        Ok(BytePosition {
            line,
            byte_column: offset.get() - self.line_start(line)?.get(),
        })
    }

    /// Visit each intersecting UTF-8 slice without assembling a full document.
    /// The caller may stop by returning an error. Slices are bounded by pieces,
    /// not by lines, words or graphemes.
    pub fn visit_chunks(
        &self,
        range: ByteRange,
        mut visitor: impl FnMut(&str) -> Result<()>,
    ) -> Result<()> {
        self.check_range(range)?;
        if let Some(root) = &self.root {
            tree::visit(root, range.start().get()..range.end().get(), &mut visitor)?;
        }
        Ok(())
    }

    /// Materialize an explicitly bounded range when a consumer needs ownership.
    pub fn read(&self, range: ByteRange) -> Result<String> {
        let mut text = String::new();
        self.visit_chunks(range, |chunk| {
            text.try_reserve(chunk.len())
                .map_err(|_| TextError::TooLarge)?;
            text.push_str(chunk);
            Ok(())
        })?;
        Ok(text)
    }

    /// Stream exact original bytes, preserving line endings.
    pub fn write_to(&self, output: &mut impl Write) -> Result<()> {
        self.visit_chunks(ByteRange::from_bytes(0, self.byte_len())?, |chunk| {
            output.write_all(chunk.as_bytes())?;
            Ok(())
        })
    }

    /// Replace a valid half-open range, returning a new revision.
    pub fn replace(&self, range: ByteRange, text: &str) -> Result<Self> {
        self.check_range(range)?;
        self.byte_len()
            .checked_sub(range.len())
            .and_then(|n| n.checked_add(text.len() as u64))
            .filter(|&n| n <= MAX_BYTES)
            .ok_or(TextError::TooLarge)?;
        let (left, rest) = tree::split(self.root.clone(), range.start().get())?;
        let (_, right) = tree::split(rest, range.len())?;
        Ok(Self {
            root: tree::join(tree::join(left, tree::from_str(text)), right),
        })
    }

    /// Apply a batch against one original revision. Validate every range and
    /// reject ambiguous intersections before forming a new root. Identical
    /// starts (including empty insertions) are ambiguous; touching distinct
    /// ranges are allowed. The original is unchanged on any failure.
    pub fn apply_edits(&self, edits: &[Edit]) -> Result<Self> {
        let mut ordered: Vec<&Edit> = edits.iter().collect();
        ordered.sort_unstable_by_key(|edit| (edit.range.start(), edit.range.end()));
        let mut previous: Option<ByteRange> = None;
        for edit in &ordered {
            self.check_range(edit.range)?;
            if let Some(prev) = previous
                && (prev.start() == edit.range.start() || prev.end() > edit.range.start())
            {
                return Err(TextError::OverlappingEdits);
            }
            previous = Some(edit.range);
        }
        let mut revision = self.clone();
        for edit in ordered.into_iter().rev() {
            revision = revision.replace(edit.range, &edit.text)?;
        }
        Ok(revision)
    }
}

#[cfg(test)]
mod tests;
