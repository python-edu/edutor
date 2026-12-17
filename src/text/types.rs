//! Text coordinates are byte-based and independent of terminal cells.
use std::{fmt, io};

/// An offset in UTF-8 bytes. Existence and character-boundary validity depend
/// on the particular buffer revision and are checked at its API boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteOffset(u64);

impl ByteOffset {
    pub const fn new(bytes: u64) -> Self {
        Self(bytes)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A half-open byte range. Construction checks ordering; the buffer validates
/// bounds and UTF-8 character boundaries before using it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteRange {
    start: ByteOffset,
    end: ByteOffset,
}

impl ByteRange {
    pub fn new(start: ByteOffset, end: ByteOffset) -> Result<Self> {
        if start > end {
            return Err(TextError::InvalidRange { start, end });
        }
        Ok(Self { start, end })
    }

    pub fn from_bytes(start: u64, end: u64) -> Result<Self> {
        Self::new(ByteOffset::new(start), ByteOffset::new(end))
    }

    pub const fn at(offset: ByteOffset) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    pub const fn start(self) -> ByteOffset {
        self.start
    }

    pub const fn end(self) -> ByteOffset {
        self.end
    }

    pub const fn len(self) -> u64 {
        self.end.get() - self.start.get()
    }

    pub const fn is_empty(self) -> bool {
        self.len() == 0
    }
}

/// Zero-based logical line index, independent of wrapping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineIndex(u64);

impl LineIndex {
    pub const fn new(index: u64) -> Self {
        Self(index)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A logical position measured in bytes, not Unicode graphemes or cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BytePosition {
    pub line: LineIndex,
    pub byte_column: u64,
}

/// All edits in a batch use coordinates from the same original revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: ByteRange,
    pub text: String,
}

impl Edit {
    pub fn new(range: ByteRange, text: impl Into<String>) -> Self {
        Self {
            range,
            text: text.into(),
        }
    }
}

#[derive(Debug)]
pub enum TextError {
    Io(io::Error),
    InvalidUtf8(std::str::Utf8Error),
    InvalidRange { start: ByteOffset, end: ByteOffset },
    OutOfBounds(ByteOffset),
    InvalidBoundary(ByteOffset),
    InvalidLine(LineIndex),
    OverlappingEdits,
    TooLarge,
    SourceChanged,
    Cancelled,
}

pub type Result<T> = std::result::Result<T, TextError>;

impl fmt::Display for TextError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(out, "{error}"),
            Self::InvalidUtf8(error) => write!(out, "invalid UTF-8: {error}"),
            Self::InvalidRange { start, end } => {
                write!(out, "reversed range {}..{}", start.get(), end.get())
            }
            Self::OutOfBounds(offset) => {
                write!(out, "byte offset {} is outside the revision", offset.get())
            }
            Self::InvalidBoundary(offset) => {
                write!(out, "byte offset {} cuts a UTF-8 character", offset.get())
            }
            Self::InvalidLine(line) => write!(out, "line {} is outside the revision", line.get()),
            Self::OverlappingEdits => write!(out, "overlapping or ambiguous edit ranges"),
            Self::TooLarge => write!(out, "text size exceeds representable limits"),
            Self::SourceChanged => write!(out, "source changed while creating a snapshot"),
            Self::Cancelled => write!(out, "snapshot preparation cancelled"),
        }
    }
}

impl std::error::Error for TextError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::InvalidUtf8(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for TextError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<std::str::Utf8Error> for TextError {
    fn from(error: std::str::Utf8Error) -> Self {
        Self::InvalidUtf8(error)
    }
}

/// A snapshot's progress is exact in bytes, not in rows or wall time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapshotProgress {
    pub copied_bytes: u64,
    pub total_bytes: u64,
}
