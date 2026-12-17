//! Position mapping between immutable text revisions, including inverses
//! for Undo/Redo. Edits use original coordinates and never shift each other.
use super::{Result, Selection, SelectionSet};
use crate::text::{ByteOffset, ByteRange, Edit, TextBuffer, TextError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Affinity {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub old: ByteRange,
    pub new: ByteRange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeMap {
    pub(super) old_len: u64,
    pub(super) new_len: u64,
    changes: Vec<Change>,
}

impl ChangeMap {
    /// Input must already be ordered, validated, nonoverlapping effective edits.
    pub(super) fn from_edits(old_len: u64, edits: &[Edit]) -> Result<Self> {
        let mut old_end = 0u64;
        let mut new_end = 0u64;
        let mut changes = Vec::with_capacity(edits.len());
        for edit in edits {
            let start = new_end
                .checked_add(edit.range.start().get() - old_end)
                .ok_or(TextError::TooLarge)?;
            new_end = start
                .checked_add(edit.text.len() as u64)
                .ok_or(TextError::TooLarge)?;
            old_end = edit.range.end().get();
            changes.push(Change {
                old: edit.range,
                new: ByteRange::from_bytes(start, new_end)?,
            });
        }
        let new_len = new_end
            .checked_add(old_len - old_end)
            .ok_or(TextError::TooLarge)?;
        Ok(Self {
            old_len,
            new_len,
            changes,
        })
    }

    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    pub fn inverse(&self) -> Self {
        Self {
            old_len: self.new_len,
            new_len: self.old_len,
            changes: self
                .changes
                .iter()
                .map(|c| Change {
                    old: c.new,
                    new: c.old,
                })
                .collect(),
        }
    }

    /// An offset strictly inside an edited range maps to the requested edge.
    /// The end of a nonempty old range maps after that edit, except that a
    /// subsequent edit starting at the same offset also obeys affinity.
    /// Multiple empty inverse ranges at one offset (adjacent deletions) map
    /// before/after the whole group. Unchanged text retains its relative offset.
    pub fn map(&self, offset: ByteOffset, affinity: Affinity) -> Result<ByteOffset> {
        if offset.get() > self.old_len {
            return Err(TextError::OutOfBounds(offset).into());
        }
        let index = self.changes.partition_point(|change| {
            change.old.end() < offset || (change.old.end() == offset && !change.old.is_empty())
        });
        let Some(change) = self.changes.get(index) else {
            return Ok(ByteOffset::new(
                self.new_len - (self.old_len - offset.get()),
            ));
        };
        if offset < change.old.start() {
            return Ok(ByteOffset::new(
                change.new.start().get() - (change.old.start().get() - offset.get()),
            ));
        }
        match affinity {
            Affinity::Before => Ok(change.new.start()),
            Affinity::After => {
                let end = self
                    .changes
                    .partition_point(|item| item.old.start() <= offset);
                Ok(self.changes[end - 1].new.end())
            }
        }
    }
}

/// A logical history group may contain multiple sequential maps. Inverse
/// traversal reverses their order as well as swapping each map's ranges.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeSequence(pub(super) Vec<ChangeMap>);

impl ChangeSequence {
    pub(crate) fn append(&mut self, next: Self) {
        self.0.extend(next.0);
    }

    pub fn maps(&self) -> &[ChangeMap] {
        &self.0
    }

    pub fn inverse(&self) -> Self {
        Self(self.0.iter().rev().map(ChangeMap::inverse).collect())
    }

    pub fn map(&self, mut offset: ByteOffset, affinity: Affinity) -> Result<ByteOffset> {
        for map in &self.0 {
            offset = map.map(offset, affinity)?;
        }
        Ok(offset)
    }

    /// Keep a caret after inserted text. Nonempty directed selections map
    /// outwards, including replacement/insertion at their boundaries.
    /// Normalize the resulting selections against the destination revision.
    pub fn map_selections(
        &self,
        selections: &SelectionSet,
        target: &TextBuffer,
    ) -> Result<SelectionSet> {
        let mapped = selections
            .as_slice()
            .iter()
            .map(|selection| {
                if selection.is_caret() {
                    return Ok(Selection::caret(self.map(selection.head, Affinity::After)?));
                }
                let (anchor_affinity, head_affinity) = if selection.is_backward() {
                    (Affinity::After, Affinity::Before)
                } else {
                    (Affinity::Before, Affinity::After)
                };
                Ok(Selection::new(
                    self.map(selection.anchor, anchor_affinity)?,
                    self.map(selection.head, head_affinity)?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        SelectionSet::new(target, mapped, selections.primary_index())
    }
}
