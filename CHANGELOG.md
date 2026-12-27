# Changelog

## 0.0.23 (development release)

- Complete the first adapted EduSel tutorial through file handling, with
  counted word motions, character replacement across a selection, mixed
  line comments and reopening a saved file from the console.
- Include the editable tutorial, its disposable-buffer safeguards and
  the automatic jump history (keyboard and mouse), absolute line ranges,
  lexical text objects, scoped search/edit, and multiline editing from
  the preceding 0.0.22 development checkpoint.
- Add the living TUTORIAL_STATUS.md coverage and implementation report;
  preserve separate future Classic and Vim tutorials.
- Prepare the existing native Linux and Windows packages for the internal
  software.lan distribution. No new runtime features or dependency changes
  relative to the tested 0.0.22 code checkpoint (73a0904).

## 0.0.22 (development checkpoint)

- Teach direct gn/gp document switching in the EduSel file lessons instead
  of palette commands; remove cross-profile instructions and move the
  temporary-tutorial notice to the chapter opening.

- Teach document switching before practicing file saves, reopening, close
  and quit on separate files. Tutorial buffers remain editable but cannot
  be saved and close without a save prompt; save-all excludes them.

- EduSel Normal Undo/Redo collapse restored multiple text selections as well
  as empty carets, so subsequent counted movement and line selection need
  no Escape after search-and-delete operations.

- Add mouse clicks, drag selections and coalesced wheel scrolling to
  EduSel jump history; restore even offscreen-caret viewports.
- Guide editing exercises to the local practice block rather than fixed
  absolute row numbers. Verify the intermediate insertion result and unchanged
  instruction rows across the continuous adapted tutorial regression.

- Restore a single primary cursor for EduSel Normal Undo/Redo when the
  history result consists only of carets. Keep real text selections and
  remove redundant Escape after multiline tutorial insertion Undo.

- Accept reversed absolute line ranges in EduSel and retain the selection
  direction; add a Space c line-comment toggle in EduSel and Vim.
- Practise editing search matches in different columns and toggling comments
  on single lines and reversed line blocks in tutorial chapter 4.

- Add EduSel N,Mx for inclusive absolute whole-line ranges without the command palette.

- Extend the adapted EduSel tutorial with whole-line deletion/change,
  copying and pasting, disjoint search scopes and multiline text insertion.
- Normal-mode Escape returns to the primary cursor after multi-selection
  editing or Undo; preserve ordinary line selection and counted extension.

- Add EduSel gf to traverse forward through the same five-position jump
  history, including viewport restoration and branching after a new jump.
- Add basic mi/ma lexical text objects for words, brackets and quotes with
  shared multi-selection behavior; teach them before editing in lesson 1.6.
- Clarify gl and use Esc where a movement demonstration needs a clear
  comparison. Preserve the remaining adapted exercise flow.

- Teach line boundaries before words; simplify lesson headings and use
  familiar local movements between exercises. Expand Undo/Redo and clarify
  deletion drills, with regression coverage of the actual command sequence.
- Fix repeated EduSel v to extend forward by one grapheme, including counts.
- Add optional native clipboard-operation tracing on Linux and Windows;
  keep clipboard contents out of the log and preserve existing behavior.

- Compact the start panel by grouping related actions, and replace the
  block-glyph tutorial heading with a padded, portable ASCII heading.
- Reorganize the adapted tutorial into movement/selection, editing,
  scoped search/replace and file commands; add practice text and correct
  lesson transitions. Keep remaining upstream material clearly separate.
- Default scrolloff to lower-third unless overridden in config.toml.
  Warm the modal block cursor toward copper-brown.
- Add an editor regression for mouse selection, y and clipboard ownership
  across focus changes using the injected clipboard service.

- Restore cursor screen placement on EduSel gb; keep the five most recent
  distinct jump origins and preserve the original column and horizontal scroll.
- Add persistent scrolloff (default 2, numeric margins, center, lower-third)
  in the shared GUI/TUI layout. Slightly tint the modal block cursor in every theme.
- Enlarge the editable tutorial heading, simplify the opening prompt and move
  saving/exit instructions after movement, selection and word-motion lessons.

- Add a keyboard-first zero-document start screen with effective shortcuts
  across the three profiles; reuse the ordinary Help, file picker and palette.
  Use a centered, theme-aware panel with a full-width focus band, separate
  shortcut column and adaptive spacing. Widen it by 15% and shift it
  left/up by fractions of its own dimensions.
- Add a bundled editable tutorial, accessible from the start screen and
  palette. At the user's request retire generated profile-specific lessons
  and use the exact upstream Helix tutorial as a plain-text starting point
  for manual revisions. Replace its logo with a small Edutor heading and
  adapt the introduction and first three lessons (exit, document movement,
  character/line movement) for the revised EduSel bindings. Clearly mark the
  remaining unadapted upstream lessons. Keep the corresponding source and
  license in release archives. Each invocation opens a clean scratch copy.


- Add EduSel gb to return to the preceding jump position without selection.
  Keep a bounded, document-local history that tracks accepted edits. Teach
  gb in the document-motion lesson, streamline horizontal/vertical drills,
  and adapt deletion and word/WORD motions in lessons 1.4 and 1.5.
- Fix EduSel append at a bare caret; implement modal character replacement, including punctuation, with one Undo.

- EduSel Normal: h/l select within the current physical line; repeated
  motion extends in the same direction and reversal starts a fresh range.
  gg/ge select complete lines through the document boundary even without x/X.
  j/k, ordinary arrows and counted gg remain pure navigation; Esc retains
  the active cursor. Classic and Vim behavior is unchanged.

- Keep explicit save-failure feedback visible before the persistent file warning.
- User-local Linux and Windows installation, GUI application-menu entry,
  terminal command, and repeatable native updates with Just.
- Windows Start menu launches the native GUI subsystem directly, without
  an extra console window; the console entry remains unchanged. Update
  both entry points and the managed shortcut in the existing installer.
- Include native user installers in the existing debserver binary packages.
  Native Linux and Windows installation and launch are user-verified; publication pending.
- Remove cross-platform compiler warnings without raising the minimum Rust
  version or changing temporary-directory permissions.

## 0.0.21

- Record explicit frontend independence, host-neutral event normalization,
  terminal capability discovery/fallback and whole-menu workflow requirements.
- Move the profile input interpreter and its tests into the library and
  make the terminal event library optional; the default executable and
  existing bindings remain unchanged.
- Verify complete F1 and palette workflows across all three profiles,
  including no match, reverse cycling, dirty-document cancellation,
  repeated Enter, equivalent entry points, restored screen and saved bytes.
- Keep document-search matches visible within EduSel selections with a
  dedicated theme foreground and half-strength selection background on
  matching cells; palette and Help matching colors are unchanged.

## 0.0.20

- Read partial user overrides from standard TOML using stable operation IDs.
- Generate a commented keymaps template without overwriting existing files.
- Validate normalized exact/prefix collisions, protected contexts and unknown operations; keep the last valid complete map.
- Runtime dispatch, quick/full help, count execution, palette invocation labels and prefix hints use the effective map. Default shortcuts remain unchanged.
- Monitor keymaps in the background; no editor restart required. Protected context grammar and in-editor keymap configuration remain pending.

## 0.0.19

- Separate reusable interaction metadata and search ranking from the terminal UI; curated help resolves stable operation IDs. No key changes or new features.
- Record the staged portable-core and TOML keymap plan. Runtime TOML overrides are not yet enabled.

- Warm red confirmation mnemonics, with normal label colors unchanged.
- F1 and palette use shared two-column search/selection presentation; exact palette commands keep the fast path.
- Actual case-sensitive shortcut exact/prefix matches precede descriptive matches; paired inverse actions retain their actual independent execution.
- Shared canonical descriptions for Help and binding hints; Save/Close alternate description groups without duplicate operations.
- Enter on a descriptive palette search selects before executing; type a command or cycle and explicitly run.

## 0.0.18

- One contrasting foreground for both columns of the selected result; live match highlights only during Search, with a blank line before controls.
- Count-only and complete counted shortcuts in F1 use the existing dispatcher; correct left/right result and invalid-input handling.
- Group descriptions by leading action word without changing match rank or semantic family order.
- Remove Classic F3 palette fallback; retain Ctrl+: and existing F1 access.

## 0.0.17

- Logical Save and Insert family order within the existing exact/prefix/substring ranks; ordinary descriptions retain natural ordering.
- Muted violet selected descriptions and markers; distinct live match highlights in help, palette and path/argument completion.
- Shorter, beginner-oriented and profile-accurate help descriptions, including counted motion examples.
- Shared styling metadata, Unicode match ranges and terminal RGB regression tests.

## 0.0.16

- Compact ordered F1 help and description-first searchable :shortcuts in all profiles.
- Select/cycle or type a matching shortcut after Tab and execute with Enter.
- Contextual Enter opens selected directories; Tab cycles siblings.
- Immediate intentional-window filtering, faster asynchronous directory result delivery; existing automatic prefix-hint delay retained.
- Regression and PTY latency tests cover these interactions.

## 0.0.15

- One command/argument palette in all profiles, including direct Save As and unnamed-document saving.
- Space/Tab enters a separate editable argument field; Enter on w saves immediately.
- Nonblocking contextual path suggestions, natural matching, cyclic completion, home expansion and directory navigation for open/save.
- Modal F1 colon opens the same empty palette; delayed suggestions never delay command input.
- Bottom bar: margin, abbreviated path, distinct mode foreground, right-aligned line position and clickable help; remove byte status.
- Regression tests use actual terminal caret positions and verify the complete path argument workflow.

## 0.0.14

- Empty shared command palette, contiguous ranked natural search and cyclic Tab completion.
- Explicit force-close/quit commands; preserve direct Save As and protected saves.
- Classic counted directional selections reuse EduSel word and whole-line operations, remove duplicate modal modified-arrow bindings and Ctrl+L.
- F1 palette/profile shortcuts first; spaced status fields and improved mode contrast.
- Define interactive, conflict-checked TOML shortcut replacement as a requirement.

## 0.0.13

- Repeat till motions advance past the previous target; preserve exact directional selections.
- Separate profile and modal status fields; color mode text only.
- Shared save palette and dark path input, no redundant clean save, working wq/wqa with failure protection and lowercase decision mnemonics.
- Classic Ctrl+E h/l/s selects through the common motion engine; remove uppercase duplicates. Ctrl+: opens the palette from F1.
- Add focused regression cases for the reported behavior.

## 0.0.12

- Correct EduSel w/W (word and following horizontal spaces), restore e/E
  (word end without spaces), and fix b/B so repeated reverse selections
  do not overlap an adjacent word's first glyph. Preserve physical newline
  boundaries for single forward word selections. Complete counted gg.
- Verify shared semantics and the reported EduSel input/selection/deletion
  regressions before adding Classic mappings. Ctrl+Up/Down goes to document
  start/end; Ctrl+E h/l/s moves to line start/end/first nonblank; H/L/S
  selects to those positions. Explicit absolute vs relative count help.
  Remove unused paragraph-jump implementation and its private work budget.
- The Classic palette remains Ctrl+: (F3 fallback); shorten its profile
  entry and retain the same w filename mechanism.
- Added exact repeated word, cursor, selection, deletion, line-jump and
  shifted navigation PTY regressions.

## 0.0.11

- Direct Classic Ctrl+K, Ctrl+G, Ctrl+N/P; Ctrl+Shift+N creates a document.
  Counts support absolute line numbers and relative line movement.
- Classic Ctrl+Up/Down navigates paragraphs; standard and keypad keys share
  normalization. Extremely large paragraphs return a bounded-work notice
  rather than silently making a partial jump.
- EduSel w/W selects through the word end; b/B selects back to the start.
  Forward selections display the cursor on the last actual grapheme.
  Single j/k preserves column; multi-line counts jump to line start.
  gl excludes LF/CRLF and no line terminator draws a fake space.
- Contextual Kitty marker for opt-in shortcut forwarding, canonical palette
  w filename (no saveas alias), clearer help and subdued mode backgrounds.
- Two realistic Markdown and runnable Python test fixtures and regression
  coverage of cursor endpoints, rendered output, saved bytes and shortcuts.

## 0.0.10

- Approved name EduSel; modal Normal/Visual cursor uses active filename color.
- Classic Ctrl+Q closes the active document; :qa explicitly quits all.
- Classic Ctrl+L selects lines and repeat extends; Ctrl+K,K deletes lines.
  Count entry via Ctrl+digits or portable Ctrl+U then digits; suppress reported
  shortcut auto-repeat, while distinct presses still execute.
- Shared :select-lines and :delete-lines count commands in all profiles.
- Ctrl hints show full shortcuts and clarify subgroup continuation behavior.
- Non-mutating :keys terminal-event diagnostic, including paste length only;
  F3 palette saveas remains available when the terminal intercepts shortcuts.
- Expanded regression coverage, no new dependencies.

## 0.0.9

- Quality-focused checkpoint; mandatory release tests and supported-scope gate.
- Select is the new name for the selection-first profile formerly Helix2.
- Active buffer name uses Flow Edu olive-gray, subdued olive help headings,
  distinct modal status colors and block/bar cursor shapes.
- Extended keyboard event request/reset, standalone Ctrl hints, direct Ctrl
  dispatch from Classic F1, sorted prefix continuations, normalized shifted
  Save As and palette shortcuts, and removed F2. Classic F3 remains the
  portable palette fallback.
- Tightened tested Vim character/line boundaries and explicitly withheld
  unfinished Vim variants, :wq, and premature :w Tab picker behavior.
- Automated catalog dispatch/collision checks and expanded PTY regressions.
- No new third-party dependencies.

## 0.0.8

- First shared key-sequence dispatcher for Classic, Helix2 and Vim; F4 cycles
  profiles without replacing document state. Grouped searchable help aligns
  shortcut and description columns; delayed prefix hints can be disabled.
- Multiple buffers with their own document/view identity, cursor, selection,
  history and background file lifecycle; startup accepts multiple filenames.
  Tab labels, mouse switching, command palette, close and guarded quit-all.
- Built-in Edu Dark UI palette using the user-approved Flow Edu color values
  (independent rendering implementation). No syntax highlighting yet.
- Shared atomic operator and line-change commands, first Vim visual selection.
- New PTY scenarios exercise two documents, profile switching, independent
  edits, inactive external reload, and cancel/save/discard during quit-all.
- No new third-party dependencies. Profiles, picker and configuration are
  still incomplete; F2/F3 and some chords are provisional.

## 0.0.7

- Ordinary background Save and Save As with exact saved-revision tracking,
  checked overwrite, non-destructive conflict handling and explicit Save /
  Discard / Cancel on quit.
- Background external-change polling and clean reload; dirty documents and
  removed files are retained. Reload preserves document identity and advances
  revision, with current checkpoint resetting old edit history.
- Centered searchable F1 help with background document visible, keyboard/
  mouse scrolling, and clickable status-bar label.
- Documented caller-independent settings and verified real Git commit and
  IPython %ed invocation with the same provisional Classic behavior.
- No new third-party dependencies. Final profiles, full picker and general
  TOML configuration remain pending.

## 0.0.6

- Added the first interactive terminal frontend over the existing production
  text, document, command and progressive opening APIs.
- Added provisional Classic bindings, Unicode cell layout, line numbers,
  selection, mouse, resize, F1 help and guarded exit.
- Integrated early edit and prepared-document handoff without replacing
  accepted changes, and added non-overwriting background export.
- Chose Crossterm for portable terminal events/operations and unicode-width
  for display widths; no editor framework.
- Added real PTY integration tests, including large-file opening and rapid
  input; moved snapshot storage to the user-local cache.
- Ordinary Save/Save As, final profiles and platform runtime validation
  remain pending.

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
