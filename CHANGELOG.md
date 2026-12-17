# Changelog

## 0.0.5

- Integrated progressive opening into the production text and document cores.
  Independent viewport and preparation workers share a verified source identity.
- Added bounded, coalesced provisional browsing and exact byte progress.
- Added early local editing using the shared commands, chronological Undo/Redo,
  verified handoff of edits and selections, and explicit non-destructive recovery.
- Verified first viewport, rapid scroll, distant jumps/edits and complete
  Undo/Redo on a 30-million-row file. No new dependencies.
- Interactive terminal rendering, ordinary file save/watch and the remaining
  opening UX are still pending.

## 0.0.4

- Added profile-independent logical movement, word/character/line selection,
  character search, insertion, deletion and counted Undo/Redo.
- Added Unicode extended-grapheme navigation through bounded text windows;
  first narrow dependency: unicode-segmentation (MIT OR Apache-2.0).
- Verified repeated navigation and correct selections on a 30-million-row
  production buffer; added reproducible command benchmark mode.
- No changes to the persistent text backing. Keymaps, display-cell mapping
  and the interactive editor remain pending.

## 0.0.3

- Added document and revision identities, saved-state tracking and stale-edit
  rejection.
- Added directional, normalized selections including multiple cursors and one
  primary selection.
- Added one atomic transaction path, explicit post-edit selection policies,
  position maps and inverse maps for other views.
- Added grouped per-document Undo/Redo using shared immutable text revisions,
  with configurable entry/group limits and explicit eviction feedback.
- Verified 1,000 selections and complete Undo/Redo output on a 30-million-row
  file using the production document core.
- No changes to the persistent text backing or third-party dependencies.
  The interactive editor is not implemented yet.

## 0.0.2

- Added the production persistent UTF-8 piece-tree text buffer with checked
  byte/line coordinates, streaming range access and immutable revisions.
- Added atomic batch replacements in original coordinates, with no external
  library dependencies.
- Added one-pass private disk snapshot and line-index creation with progress,
  cancellation, best-effort source conflict detection and automatic backing
  lifetime management.
- Verified ordinary and multi-gigabyte text storage, including a 30-million-row
  fixture, and added a reproducible benchmark.
- The interactive editor is not implemented yet.

## 0.0.1

- Established the project name, consolidated requirements and proposed architecture.
- Initialized an independent dependency-free Cargo package with library and executable.
- Added basic help, version output and three CLI integration tests.
