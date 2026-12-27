//! Directional logical selections. Visual coordinates and cursor shape belong
//! to the view, not to this representation.
use super::{DocumentError, Result};
use crate::text::{ByteOffset, ByteRange, TextBuffer, TextError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: ByteOffset,
    pub head: ByteOffset,
}

impl Selection {
    pub const fn new(anchor: ByteOffset, head: ByteOffset) -> Self {
        Self { anchor, head }
    }

    pub const fn caret(offset: ByteOffset) -> Self {
        Self::new(offset, offset)
    }

    pub fn range(self) -> ByteRange {
        ByteRange::new(self.anchor.min(self.head), self.anchor.max(self.head))
            .expect("ordered endpoints")
    }

    pub fn is_caret(self) -> bool {
        self.anchor == self.head
    }

    pub fn is_backward(self) -> bool {
        self.head < self.anchor
    }

    fn from_range(range: ByteRange, backward: bool) -> Self {
        if backward {
            Self::new(range.end(), range.start())
        } else {
            Self::new(range.start(), range.end())
        }
    }

    fn validate(self, text: &TextBuffer) -> Result<()> {
        for offset in [self.anchor, self.head] {
            if !text.is_boundary(offset)? {
                return Err(TextError::InvalidBoundary(offset).into());
            }
        }
        Ok(())
    }
}

/// Nonempty, sorted, normalized selections with one primary selection.
/// Touching nonempty ranges stay separate; duplicate carets and carets
/// touching a nonempty selection merge. Actual overlaps are united.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionSet {
    selections: Vec<Selection>,
    primary: usize,
}

impl Default for SelectionSet {
    fn default() -> Self {
        Self {
            selections: vec![Selection::caret(ByteOffset::new(0))],
            primary: 0,
        }
    }
}

impl SelectionSet {
    /// Shift a bounded region's selection to document coordinates. The
    /// receiving transaction validates it against its actual text revision.
    pub(crate) fn shifted(&self, base: u64) -> Result<Self> {
        let shift = |offset: ByteOffset| {
            offset
                .get()
                .checked_add(base)
                .map(ByteOffset::new)
                .ok_or(TextError::TooLarge)
        };
        let selections = self
            .selections
            .iter()
            .map(|selection| {
                Ok(Selection::new(
                    shift(selection.anchor)?,
                    shift(selection.head)?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            selections,
            primary: self.primary,
        })
    }

    pub fn new(text: &TextBuffer, selections: Vec<Selection>, primary: usize) -> Result<Self> {
        if selections.is_empty() || primary >= selections.len() {
            return Err(DocumentError::InvalidSelections);
        }

        let mut items: Vec<_> = selections
            .into_iter()
            .enumerate()
            .map(|(index, selection)| (selection, index == primary))
            .collect();
        for (selection, _) in &items {
            selection.validate(text)?;
        }
        // Stable ordering also makes non-primary direction resolution deterministic.
        items.sort_by_key(|(selection, _)| (selection.range().start(), selection.range().end()));
        let mut merged: Vec<(Selection, bool)> = Vec::new();

        for (selection, is_primary) in items {
            let b = selection.range();
            if let Some((previous, previous_primary)) = merged.last_mut() {
                let a = previous.range();
                let overlaps =
                    a.end() > b.start() || (a.end() == b.start() && (a.is_empty() || b.is_empty()));
                if overlaps {
                    // Prefer the direction of the primary nonempty member.
                    // Otherwise retain the first nonempty direction.
                    let backward = if is_primary && !selection.is_caret() || previous.is_caret() {
                        selection.is_backward()
                    } else {
                        previous.is_backward()
                    };
                    *previous = Selection::from_range(
                        ByteRange::new(a.start(), a.end().max(b.end()))?,
                        backward,
                    );
                    *previous_primary |= is_primary;
                    continue;
                }
            }
            merged.push((selection, is_primary));
        }
        let primary = merged
            .iter()
            .position(|(_, primary)| *primary)
            .expect("primary member retained");
        Ok(Self {
            selections: merged.into_iter().map(|(selection, _)| selection).collect(),
            primary,
        })
    }

    pub fn single(text: &TextBuffer, selection: Selection) -> Result<Self> {
        Self::new(text, vec![selection], 0)
    }

    pub fn as_slice(&self) -> &[Selection] {
        &self.selections
    }

    pub fn primary_index(&self) -> usize {
        self.primary
    }

    pub fn primary(&self) -> Selection {
        self.selections[self.primary]
    }

    /// Replace the selection set with a caret at the resolved active endpoint.
    pub(crate) fn retain_primary_as_caret(&mut self, head: ByteOffset) {
        self.selections.clear();
        self.selections.push(Selection::caret(head));
        self.primary = 0;
    }

    pub fn validate(&self, text: &TextBuffer) -> Result<()> {
        for selection in &self.selections {
            selection.validate(text)?;
        }
        Ok(())
    }
}
