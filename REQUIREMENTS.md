# Edutor requirements

Status: specification agreed on 16 December 2026, supplemented on 20 December 2026.

This document defines an independent, open-source text editor with terminal and graphical interfaces written in
Rust. It is the authoritative functional and non-functional specification, not a
description of an existing implementation.

The project is named **Edutor**. Its executable and repository name use the
lowercase form `edutor` (Windows: `edutor.exe`). `EduSel` is the approved
name for the custom selection-first modal profile (formerly Helix2 / Select).

Requirements describe the intended behavior. Proposed defaults and outstanding
key bindings are identified explicitly. Do not write specialized functionality
merely because another editor has it. Do not assume that a requirement has been
implemented or tested simply because it appears here.

---

# 1. Fundamental principles

- F01. Implement the editor in Rust.
- F02. Provide equivalent terminal (TUI) and graphical (GUI) interfaces in
  one editor, sharing the editing engine, interaction model and presentation
  semantics. Automatically select the frontend according to launch context;
  provide explicit overrides. Neither frontend is a separate editor.
- F03. Support Linux, Windows and macOS.
- F04. Create an independent codebase and architecture. Do not depend on or
  incorporate the editor codebases of Helix, Vim, Flow, Micro or VS Code.
  Learn from their concepts and behavior. Independent, appropriately licensed
  libraries and language grammars are allowed.
- F05. Support modal and non-modal interaction using one editing engine.
- F06. Provide essential functionality out of the box, without plugins.
- F07. Be usable without editing configuration files or installing optional
  analysis tools.
- F08. Be language independent, with strong support for programming, scientific
  and engineering work, ordinary prose and tabular measurement data.
- F09. Make the editor fully usable from the keyboard, with equally natural and
  functional mouse interaction. The reason to learn keyboard commands is
  efficiency, not artificially restricted mouse operation.
- F10. Make the code modular, maintainable, testable and extensible. Minimize
  dependencies and changes propagating across components.
- F11. Minimize the amount and complexity of code. Prefer straightforward,
  readable Rust, remove duplication and avoid tricks, premature abstraction,
  unnecessary layers or dependencies. Use descriptive names and document
  responsibilities, interfaces, invariants and reasons for non-obvious decisions.
  Readability and correctness take precedence over minimizing line count.
- F12. Maintain a public open-source project that other programmers can build,
  understand, modify and contribute to. English is the language of source code,
  comments, technical documentation and UI labels.
- F13. Preserve editing behavior regardless of the invoking program. Launch
  from a terminal, applications menu, file manager, Git or IPython must not
  implicitly change profile, keys, indentation, line numbering, theme, mouse,
  completion, ruler or scrolling settings. Caller-specific changes require an
  explicit, documented Edutor option or a deliberate user configuration.
  Normal language-specific rules still apply. The actual terminal can limit
  which key events reach Edutor; do not silently change editor semantics to
  imitate the caller.

The target is a compact editor, not an IDE, spreadsheet, Git client, language
server manager or Markdown viewer. Implement the operations that yield the most
practical benefit and reuse existing mechanisms whenever possible.

---

# 2. Architecture and implementation principles

## 2.1 Responsibilities

Use a modular monolith initially: one Rust application with clearly separated
modules, not a premature collection of crates, services or plugins.

The suggested responsibility boundaries are:

| Module or area | Responsibility |
|---|---|
| Text storage and document model | Efficient text access, edits, document identity and revisions |
| Selections and transactions | Cursor/range model, editing operations, position remapping |
| History | Reversible logical edit transactions |
| Commands | Shared operation catalog and execution |
| Input and profiles | Normalize keyboard/mouse events, translate them into commands |
| Application state | Coordinate documents, views, active commands and services |
| Presentation | Text layout, syntax colors, virtual CSV alignment, view rendering |
| UI | Lists, menus, dialogs, previews, status bars, input dispatch |
| Configuration | Typed settings, defaults, validation, TOML read/write and reload |
| Files | Filesystem access, save/load, monitoring, indexing |
| Filtering and sorting | Shared contiguous matching and natural sorting |
| Search | Literal and regex searches, result management |
| Completion | Combine independent providers, rank and deduplicate suggestions |
| Syntax | Tree-sitter integration, grammar/query resources |
| LSP | Standard protocol, server lifecycle, feature routing |
| Diagnostics | Aggregate and present problem information |
| Indentation and formatting | Language-aware indent and formatter coordination |
| Dictionary and spelling | Local word resources, spelling analysis and correction |
| CSV | Parse tabular data and calculate visual layout |
| Clipboard | System/internal clipboards and history |
| Terminal | Interactive PTY/ConPTY and terminal presentation |
| Git | On-demand read-only command output |
| Platform | Isolate OS-specific facilities |

These boundaries describe responsibilities, not a mandatory file layout or an
obligation to create one crate/module per row. Combine small, closely related
implementation units where that is simpler. Dependencies must be directed and
acyclic. Document ownership and interfaces. Avoid direct access to other
modules' internals.

## 2.1.1 Portable interaction layer (approved 20 December 2026)

- Develop and test the interaction design (primarily EduSel and Classic,
  preserving Vim support in Edutor) in the running Edutor application.
  Keep one repository and Cargo package for now; do not start a parallel
  editor, extension project or separate repository merely to move code.
- Distinguish the shared editing engine (documents, ranges, transactions,
  undo, movement and text operations), the interaction layer (profile and
  mode, stable operation IDs, keys/counts/prefixes, descriptions, argument
  metadata, command resolution and shared search rules), and the host
  adapter (terminal/browser events, widgets, files, clipboard, host services).
  The core must not depend on the interaction layer or host UI.
- Begin by separating the catalog and its reusable lookup and ranking
  policies inside Edutor's library. Keep definitions and descriptions
  centralized, including ordered quick help based on operation IDs rather
  than literal default keys. Keep profile-specific semantics explicit and
  preserve all approved shortcuts, counts, selection rules and menu flows.
  An identifier is not necessarily a text-engine command: entering Insert
  or opening the palette has interaction/host effects.
- Next implement an effective, context-aware keymap loaded from user TOML,
  with the embedded map as defaults. Replace one binding rather than add
  aliases; validate normalized collisions, prefixes, protected ordinary
  typing and special context behavior. The same effective map must drive
  dispatch, F1, hints, palette display and tutorial. A change of binding
  must not change the operation itself. Use a standard TOML parser; do not
  pretend a reference file or incomplete loader is a working configuration.
- Once the interaction contract and basic operations are stable and
  regression-tested, finish the host-independent key event/command
  resolution boundary and consider extracting an independent Rust crate
  (working project name Edu Core) within the same Cargo workspace.
  Do not freeze an external API while the workflow is still evolving.
- Edutor remains the reference host and acceptance-test environment. Build
  a small JupyterLab adapter as the first later proof of reuse, then consider
  adapters for other editors (e.g. VS Code). The host supplies its document,
  cursor, selection, editing and UI APIs, with clearly mapped semantics.
  Reuse common interaction rules, IDs and configuration; do not port
  Edutor's terminal renderer, storage engine or filesystem implementation
  unnecessarily. Host capability differences must be reported honestly;
  an unavailable feature is not automatically equivalent to a similar one.
- Consider a separate repository/distribution only after at least two
  hosts demonstrate that the reusable boundary is appropriate. Keep
  cross-host behavioral tests for the shared operations and mappings.
  Continue the normal Edutor release/test cycle throughout; the user
  tests ergonomics in the running editor, without needing a second
  development workflow. Do not invent extra shortcuts or change approved
  behavior to facilitate the extraction (§20.1).

Example of the keymap format (partial overrides of the embedded defaults):

```toml
[classic.normal]
"file.save" = "Ctrl+s"
"navigate.word.next" = "Ctrl+Right"

[edusel.normal]
"navigate.word.next" = "w"
"navigate.document.start" = "g g"
```

Classic is non-modal; its `normal` context denotes ordinary editing, not
an additional mode. A quoted dotted operation ID is independent of the
shortcut, and a space separates successive keys. The final schema must
cover all applicable contexts and support partial user overrides. In the first
normal-context implementation, protected typing and context grammar remain
fixed until their own contextual bindings are implemented and tested; this
does not remove the requirement for the complete contextual keymap. In this
example the two word bindings invoke the same existing selection behavior
in Classic and EduSel. The persistence/interactive shortcut editor and
invalid-configuration recovery remain governed by §8.

## 2.1.2 Frontend and terminal independence (approved 20 December 2026)

The graphical frontend and the current TUI must be clients of the same
editor and interaction components, not separate implementations of editing.
These requirements strengthen §2.1.1 and authorize incremental GUI implementation
without changing approved shortcuts or menu behavior.

- Editing engine: expose logical text, document, selection, cursor,
  transaction and history operations independently of widgets, screen cells,
  physical keyboard events and terminal libraries. The terminal-free library
  must build and its editing/interaction tests must run without linking the
  terminal backend.
- Interaction model: one profile/mode and context-aware key sequence
  interpreter for Classic, EduSel and Vim, with explicit counts, prefixes,
  and mode transitions. It consumes host-neutral logical input events and
  returns typed operations or host requests. Do not fork the key grammar for
  GUI, terminal or a later editor adapter.
- Command registry: one stable operation identity and canonical description,
  with shared argument, context and group metadata. Menus, hints, help,
  configuration and alternative frontends derive their available operations
  from it; a shortcut, palette spelling or UI control is only an invocation
  mechanism. Do not duplicate the corresponding editing implementation.
- Input normalization: adapters convert their host's actual keyboard events
  into the same logical representation, preserving reported character,
  modifiers and press/repeat/release. Normalize equivalent encodings in that
  boundary; distinguish text entry/paste from command input and do not
  fabricate unavailable events. A host should also translate its mouse,
  focus, resize and text-input events at the appropriate boundary. Raw
  terminal diagnostic information remains available on request.
- Terminal capabilities: detect and represent relevant support separately
  for extended keyboard events (including modifier/repeat/release and
  disambiguation), paste, mouse/focus reporting and presentation features
  such as cursor style and colors. Distinguish confirmed support, confirmed
  absence and unknown; an environment variable or an optimistic protocol
  request is not proof of support. Use bounded, nonblocking discovery and
  negotiation where practical; never require a capability response before
  opening or editing a document. Keep capability checks inside the host
  adapter, not in command semantics or settings defaults.
- Terminal protocols: use extended keyboard protocols such as Kitty where
  available, optionally, with a working legacy path when not supported or
  when capability is unknown. A protocol upgrade must not alter command
  meaning, add default shortcuts, or make ordinary editing depend on one
  terminal. Restore any modes changed by the editor at exit. A key
  intercepted or merged by the terminal/OS cannot be recovered within
  Edutor; retain menu access and explicit user keymap replacement (§5.2, §8).
- Frontend reuse: keep the common interaction and list/menu state (query,
  candidates, selected operation, argument, confirm/cancel) independent of
  drawing, cell coordinates and platform widgets wherever possible. A GUI
  may render the same model with different geometry, but must preserve
  command semantics and the agreed focus and search/selection transitions.
  Keep filesystem, clipboard, rendering and other platform services at
  explicit host boundaries. A GUI toolkit must be evaluated before adoption; do not create a separate
  GUI application with duplicated editor logic.

Acceptance checks: build and test the library without the terminal backend;
exercise equivalent normalized input with a host without a terminal, and
verify the actual TUI end-to-end. Future GUI and editor adapters must use the
same behavioral tests where applicable. These are incremental engineering
requirements, not a claim that every boundary or capability probe has
already been implemented.

## 2.1.3 Equivalent frontends and launch selection

- Launch from an interactive terminal, SSH, Git or IPython terminal workflow:
  use TUI by default. Launch from a graphical application menu, file manager
  or graphical application: use GUI by default.
- Provide explicit `--tui` and `--gui` overrides; conflicting overrides are
  errors. Help and version output must not initialize either frontend.
- Determine automatic selection from available host context, not solely from
  the presence of DISPLAY or an equivalent environment variable. Graphical
  launchers should explicitly select GUI where context is ambiguous. A forced
  unavailable frontend must report a clear error rather than silently switch.
- Preserve the same profiles, commands, menus, focus transitions, settings,
  themes, document operations and mouse semantics. Use a common presentation
  model; geometry and native host capabilities may differ. Aim for visually
  indistinguishable content and layout where host capabilities permit.
- Test launch selection independently from frontend initialization, then test
  actual terminal, graphical, SSH, Git and IPython launches where available.
  Compare both frontends using the same behavioral fixtures. Report untested
  platforms and unavoidable host differences explicitly.

---

## 2.2 Cross-cutting requirements

- A01. Each function has one implementation. Keyboard commands, mouse actions,
  help, command palette, external edits and LSP must reuse the same appropriate
  operation, not duplicate it.
- A02. Do not make the core aware of keyboard profiles, UI widgets or visual
  styles. The UI presents state and dispatches operations instead of modifying
  document text directly.
- A03. Use explicit interfaces for components that may need replacement;
  isolate dependencies on third-party libraries and OS APIs where appropriate.
  Avoid abstracting every detail merely for theoretical extensibility.
- A04. Each module declares its own settings and validation through the shared
  configuration system.
- A05. Time-consuming operations run without blocking interaction. Cancel or
  discard obsolete asynchronous work; apply results only to the appropriate
  document revision, view and request.
- A06. Optional services fail independently. Missing or malfunctioning LSP,
  spelling, Git, formatter or other optional service must not prevent normal
  editing. Do not generate recurring intrusive error dialogs for absent tools.
- A07. Test modules independently of the frontend. Maintain integration and
  regression tests for interactions between modules.
- A08. Extend through declarative configuration where practical (languages,
  servers, themes, keymaps), or through well-defined Rust modules. Contributors
  should not need to change the core to add a new provider, transform or format
  of data. Do not implement a runtime plugin system initially; avoid needless
  architectural barriers to adding one later.
- A09. Use the standard LSP protocol instead of hard-coding behavior for
  individual servers. Future servers should work through configuration to the
  extent their capabilities are supported.
- A10. Centralize reusable dictionary data, ranking/filtering, selection
  operations, overlays, configuration definitions and UI state.
- A11. Use multi-core processing and SIMD when measurements justify it. Allow
  isolated future hardware acceleration, including GPU, where useful. No
  dependency on a GPU or a particular vendor. Do not implement a GPU backend
  on speculation; CPU execution must remain complete.
- A12. Prefer independent libraries for genuinely difficult general-purpose
  tasks such as Unicode, regex, text storage, parsing and terminal protocols.
  Pin versions, audit licenses and minimize dependencies.
- A13. Use TOML for structured configuration. Apply valid external edits
  automatically when possible; retain the last valid configuration on error.

Candidate libraries, exact module interfaces and storage algorithms belong to
the subsequent architectural/implementation design; they are not frozen here.

---

# 3. Documents, storage and views

## 3.1 Model

- A text buffer stores and modifies text efficiently.
- A document owns its buffer, identity/path (optional), revision, saved state,
  history, encoding, line-ending information, language and associated analysis.
- A view presents a document and owns its cursor(s), selection(s), scroll
  position and display options.
- A split is a visible view in the editor layout. A document can be open
  without being visible, or visible in several splits.
- There is one live document for a given opened file identity, not copies of
  independent buffers per split.
- All views of a document see changes immediately. Their cursor positions,
  selections and scrolling are independent and are remapped safely after edits.
- Support unsaved new documents.
- Closing a view does not by itself close its document. Closing a document
  removes its views and buffer, subject to the unsaved-changes policy.

## 3.2 Text, positions and presentation

- Efficient storage for small and very large documents. Consider rope-like
  structures, piece tables, chunked storage or mapped backing files after
  benchmarking. Expose a stable internal text access/edit API without
  committing the whole editor to one representation too early.
- UTF-8 and Unicode-aware movement, selection and editing. Avoid splitting
  grapheme clusters in ordinary character navigation. Define behavior for
  tabs, wide characters, combining marks and emoji.
- Clearly distinguish byte offsets, text boundaries/characters, graphemes,
  line/column coordinates, visual columns and LSP positions. Centralize
  conversion, including the position encoding negotiated with a server.
- Preserve LF and CRLF without silently converting them. Preserve document
  content on load/save, including when a visualization inserts virtual padding.
- Keep position mapping correct through every edit transaction and in all views.
- Display-only transformations (wrap, CSV alignment, tab display, syntax
  highlighting, search and diagnostic indications) must not change source text.
  Only explicit editing/formatting operations change it.
- Document-level settings: language, encoding, newline convention, indentation
  and CSV separator. View-level settings: line numbers, wrap, ruler, alignment,
  scroll position, current line highlighting. View-level overrides may differ
  for two views of the same document.

## 3.3 Files changed by other programs

Monitor opened files without blocking the editor. Handle in-place updates,
replacement by atomic rename and deletion.

| Event | Required behavior |
|---|---|
| External change to clean document | Reload automatically |
| External change to modified document | Preserve unsaved text, report conflict and offer explicit actions |
| Removal of file | Preserve in-memory document and notify user |
| Editor's own save | Do not redundantly reload |
| External change to configuration | Apply validated configuration or retain last valid version |

Preserve cursors, selections, scroll position and views as far as practicable.
Record external reloads in edit history where resources and correctness allow.
Never silently discard local edits or overwrite conflicting disk changes.
Recheck relevant disk state before saving and handle failures safely.

## 3.4 Very large documents

Handling measurement files with millions of rows is a foundational requirement,
not a later add-on.

- Support multi-gigabyte text/CSV/TSV files and documents with millions of lines,
  subject to realistic OS and disk limits.
- Open and display useful content before full indexing or analysis completes.
- During opening, allow keyboard navigation, mouse wheel scrolling and scrollbar
  jumps. Prioritize visible and nearby text over background work. User movement
  must not be restricted to the indexed prefix; cancel or coalesce obsolete
  viewport requests while preserving accepted relative movement.
- Keep the interface responsive even if a storage request is slow. Draw only
  the viewport, with bounded read-ahead and behind; do not render all intervening
  positions during a jump. If data is temporarily unavailable, show its loading
  state, not stale content labeled as the requested position.
- Report opening/indexing progress without taking focus. Distinguish exact
  line/position results from provisional byte-based browsing. Prevent edits
  against an unverified source revision; do not silently discard input.
- Permit safe local editing as early as possible, including beyond the indexed
  prefix. Capture and preserve accepted edits against verified visible bytes;
  no silent rebasing, loss of typed text, or overwrite on an external-change
  conflict. Provide explicit recovery/review when a stable base cannot be
  established. Keep the same editing semantics and history across opening
  and normal operation; do not expose a separate permanent large-file mode.
- Initial performance targets to validate experimentally: useful first screen
  below 200 ms; ordinary navigation and typing feedback within 16 ms. Measure
  input-to-viewport latency and missed updates under rapid scrolling while
  indexing; no promise of fixed latency on every storage device.
- Keep navigation, go-to-line, selection, editing, search, replacement,
  undo/redo, save and CSV display available.
- Avoid full-document copies and eagerly materializing millions of objects.
  Use incremental indexing, virtual rendering, chunked/streamed processing and
  bounded memory where appropriate.
- Render only the visible portion. Adapt analysis and indexing to file size,
  available memory and cost.
- Costly operations are cancellable and nonblocking. Distinguish partial results
  from completed results; destructive all-match operations must not silently
  act on an incomplete result set.
- Do not use a blanket restricted "large file mode". Limit individual optional
  operations when necessary, with clear feedback.
- Benchmark opening, memory, navigation, edit, search, save and CSV display on
  100,000, 1,000,000 and 10,000,000 lines and larger representative data.
  Record machine, file size, distributions and results. Establish measurable
  targets using these benchmarks rather than inventing performance claims.

---

# 4. Editing engine, cursors, selections and transactions

- Represent a cursor as a zero-length logical range, with anchor and active
  endpoint (head). Preserve selection direction. Profile-specific cursor
  presentation and inclusive-looking modal selections are adapters over the
  common logical range model.
- Support one or many selections from the outset; designate an active/primary
  selection for navigation and UI. Remove duplicates and resolve overlaps
  consistently before operations. Never edit the same range twice accidentally.
- Support character, line and rectangular selections in all profiles. Rectangles
  map visual columns to real text ranges and may be represented as multiple
  ranges. CSV field/column selection is semantic, not necessarily rectangular.
- Every edit, paste, completion, transform, formatting result and LSP edit
  uses the same transaction mechanism. One logical operation may contain many
  changes applied consistently to a document.
- Shared operations include movement, range construction, insertion, deletion,
  replacement, line operations, indentation, commenting, text object
  recognition, copying and transformations. Do not implement distinct
  algorithms for the three interaction profiles.
- Preserve appropriate selections after transforms. Map other views and
  analysis ranges through the edit. Use revision checking for asynchronous
  edits.
- Use character/grapheme-safe movement and maintain a preferred visual column
  during vertical navigation through shorter lines. Plain horizontal movement
  can cross line boundaries (configurable).
- Keyboard movement keeps the cursor visible; mouse scrolling does not move it.
- Default automatic scroll position: **lower-third**, with the cursor one
  third of the visible screen from the bottom. `:set scrolloff N` selects a
  numeric visual-row margin (0..10000, symmetric; clamp to fit the viewport).
  `:set scrolloff center` keeps the cursor near the center;
  `:set scrolloff lower-third` restores the default. Keep the viewport within document boundaries. The setting is
  global and persistent; stable GUI/TUI views use the same policy.
  A jump-back restores the saved visible row instead when available.
- Default page overlap: two lines (proposed). Vertical navigation with soft wrap
  uses visual lines by default (configurable).
- A numeric count in modal commands applies the operation repeatedly or to the
  requested span. Normalize number keys from main and numeric keypads when
  equivalent events are available. In examples, N/count is a number such as
  5, not a literal command key.

## 4.1 Undo and Redo

- Shared per-document linear undo/redo, independent of clipboard history.
- One Undo reverts a whole logical command: a multi-selection edit, deleted
  lines, paste, automatic bracket pair, formatter, table alignment, or
  search-select-change sequence including inserted replacement.
- Consecutive typing is grouped logically. A pause of one second is a proposed
  default grouping boundary, along with command/movement boundaries as
  appropriate.
- Navigation, selection, copying and searches alone do not add edit history.
- Restore appropriate cursor/selection positions in the initiating/active view.
  In EduSel Normal, Undo/Redo keep only the primary cursor when history
  restores multiple selections (empty carets or selected text), at the
  primary active endpoint. Keep a single restored selection and the
  full history unchanged.
- Saving and profile changes do not clear history. Return to the saved revision
  removes the modified indicator when contents match the saved state.
- Do not change clipboard history when undoing deletion.
- Store changes rather than complete document copies; bound memory and consider
  temporary backing storage for large edits. Limits must not silently cause
  document corruption.
- Proposed default: retain history for closed documents within the current
  session when feasible, not across application restarts. No branching history
  tree in the initial version.
- History policy is configurable; no session-restoration feature.

---

# 5. Commands, profiles and interaction

## 5.1 Three profiles only

| Profile | Purpose |
|---|---|
| Classic | Non-modal editing with familiar Windows/editor-style shortcuts |
| EduSel | Custom, optimized selection-first modal editing inspired by Helix, without compatibility constraints |
| Vim | Familiar Vim-style modal operations, operator/motion conventions and visual selection |

All three expose the same functionality. A profile is a technical way to invoke
the shared operations, not a different editor or a different feature set.
Implement a practical subset of Vim conventions, not Vimscript or every Vim
feature. Do not offer a separate original Helix profile.

F4 cycles through EduSel, Vim, Classic and back; preserve documents, views,
positions, selections, history and clipboards. Display the profile name
(Classic, EduSel, Vim) in a separate ordinary status field. Modal profiles
have a separate following field for NORMAL, INSERT or VISUAL. Color only
the mode text, never the profile label or field background; choose
clearly distinct but restrained, palette-matched foregrounds with enough contrast.
Separate bottom status fields with spacing, never vertical pipe separators.
Use a steady block cursor for Normal
versus a steady vertical bar for Insert. Normal (and Visual) cursor uses the
a subtle warm copper-brown tint of the active filename color; Insert/Classic use the terminal default
color. Restore the terminal's configured cursor style and default color when
leaving Edutor, using supported terminal operations.
First-launch profile is Classic (proposed default from the discussion); persist
profile preference in TOML. F1 opens help; `F1 Help` is always visible on the
bottom bar and clickable.

## 5.2 Input portability and ergonomics

- Keyboard shortcut priorities: ergonomic minimal presses, no internal or
  avoidable OS/terminal conflict (especially Windows), widespread conventions,
  logical grouping, cross-profile consistency.
- A single canonical shortcut or key sequence for a command in each applicable
  profile/context; a command may instead be accessible only from menus/palette.
  Selecting it in a menu is not an extra shortcut.
- Ordinary keyboard navigation/editing events and direct UI actions remain
  usable. Resolve context-dependent overlaps explicitly rather than relying on
  ambiguous dispatch. Avoid redundant command bindings.
- Normalize key events in one module, including number pad keys. Preserve normal
  typing, international keyboard layouts and AltGr. Avoid Ctrl+Alt+letter
  conflicts with international characters and avoid reliance on Alt+arrows,
  Home/End/Page keys, Ctrl+Tab, or inaccessible function keys for essential tasks.
- Support extended terminal keyboard protocols (notably Kitty keyboard
  protocol) if negotiated/available, with safe fallback in legacy terminals.
  The editor cannot distinguish key combinations intercepted by the OS or
  represented identically by a terminal. Prefer supported or remappable
  bindings. Do not automatically add editing commands to the palette when
  a direct binding is missing; review profile-specific access separately.
- Provide a key-event diagnostic tool (`:keys`) to show received key and modifier
  events, including press/repeat/release and paste lengths. Do not execute
  commands, modify the document, or display pasted clipboard contents in this tool.
- Classic: when a terminal supports standalone modifier events, holding Ctrl
  displays relevant shortcuts after the hints delay; release dismisses them.
  Quickly executing a shortcut must not require waiting for a hint.
- Single commands use direct shortcuts. Do not introduce a subgroup with
  only one command. Classic Ctrl+k directly deletes line(s); Ctrl+g directly
  opens Go to line. A future subgroup may be introduced only when multiple
  related, implemented commands justify it. Allow a following key without
  releasing Ctrl when a real chord is used. Reported auto-repeat must not
  repeat destructive actions or close multiple documents; distinct presses work.
- Classic counts: Ctrl+digits when separately reported; portable Ctrl+u then
  digits starts the same count parameter, not another operation. The next
  command consumes it; Esc cancels it. Unmodified digits type normally.
  Shift+Down/Up selects whole lines forward/backward using the EduSel x/X
  operation; repeating extends the selection. Ctrl+l is unassigned.
  Ctrl+k deletes current/selected lines. Ctrl+Left/Right selects words as
  EduSel b/w, including the same grapheme and whitespace boundaries.
  Count then Up/Down selects N whole lines; count then Left/Right selects N
  words (e.g. Ctrl+5 then Right). This applies whether Ctrl remains held or
  is released, as supported by the terminal. Ctrl+n/p remains buffer cycling;
  N in a count means numeric digits, not the letter n. The pure relative
  line jump needs a dedicated binding; its former palette fallback is removed.
  Ctrl+g then
  the number and Enter jumps to absolute 1-based line N (a count followed
  by Ctrl+g is immediate). Show both count forms and the exact operation
  in generated F1 help. Ctrl+x is reserved for conventional cut.
  Ctrl+Up/Down goes to the beginning/end of the document. Ctrl+e is a
  line selection group: h/l/s move and select to start/end/first
  nonblank character using the same operation as EduSel gh/gl/gs.
  Esc cancels the selection at the actual active grapheme; no separate
  H/L/S bindings. The second key may be pressed with Ctrl held or released
  (when reported distinctly). Plain arrows move one character/line without
  a count, Shift+Left/Right extends character selection. In EduSel NORMAL,
  Ctrl+arrow and Shift+Up/Down are unassigned, because w/b, gg/ge, x/X
  already provide the corresponding operations. Ordinary insertion-context
  navigation remains available.
  Do not depend on Home/End/PageUp/PageDown being separate physical keys
  or on Num Lock/keyboard firmware remapping; keys combined with arrows
  on the same physical key may report only arrows. Actual Home/End events
  may still work conventionally when the terminal supplies them.
  Paragraph-jump shortcuts are not required. Do not retain unused specialized
  paragraph navigation code. Paragraph text objects remain separately planned.
- Prefer editor shortcuts in the focused editor, not global remapping.
  A terminal owns its key interception: use app-scoped cooperation if
  supported (e.g. Kitty user-variable conditional shortcut mappings).
  Never silently rewrite the user's terminal or OS settings. Preserve the
  terminal's ordinary shortcuts outside Edutor, and document a fallback.
- Keymaps editable in TOML. Validate duplicate shortcuts, prefix collisions,
  normalized key collisions, contexts, and accessibility of every operation in
  every profile. Test actual terminals on each supported OS.

## 5.3 Shared command hierarchy and UI

Use one command catalog with stable operation IDs, descriptions, parameter and
availability/context metadata, functional group/subgroup and profile-specific
binding. A command has one canonical functional group/subgroup and description source;
no duplicate commands, bindings or independently maintained documentation.
An operation may have secondary searchable action-group descriptions, stored
with its canonical metadata. For example wq and wqa belong to Save and must
also be found in Close, with Close-leading equivalent wording when that
matches better. Return each operation/usage only once per result list.
In F1, each supported shortcut or basic command reference has one stable
row. Group related actions by the leading action word of their descriptions.
Each function is implemented
once independently of the interaction profile; shortcut sequences resolve to
stable operation IDs and explicit parameters (count, direction, selection
policy). User-defined bindings must change only the mapping, never duplicate
or modify operation semantics. All profiles target the same editing capabilities. EduSel is the reference
for reviewing scope and bindings first; Classic and Vim are adapted afterwards.
Temporary gaps in direct bindings are accepted during this review. A future
profile-specific palette projection may expose additional operations when
justified, without duplicating implementations or operation IDs.

Five main groups:

| Group | Subgroups |
|---|---|
| File | Documents, Buffers, Splits |
| Navigate | Movement, Selection, Objects, Multiple, Search |
| Edit | Text, Lines, Clipboard, Transform, History |
| Tools | Code, Spelling, Git, Terminal |
| Config | Editor, Appearance, Profiles, Languages, Update |

This taxonomy is identical in each profile. Assign each specific operation to
only one subgroup; an operation that involves several concerns still has one
canonical entry.

- F1 opens one read-only, searchable help overlay for the effective current
  profile. F1 is the only keyboard entry point; there is no :shortcuts command
  or separate full-help window. The same overlay stays open and keeps its
  width, height and columns while typing, including when there are no matches.
  Help never executes any operation, changes profile, or opens another window.
  There is no actionable selection context and Enter does nothing. Esc/F1 closes.
  Up/Down, PageUp/PageDown, Tab/Shift+Tab, Home/End and mouse wheel navigate;
  show one focused row after navigation and scroll it into view. Search edits
  reset focus. Backspace edits the query, Delete clears it.
- List effective physical shortcuts and a small set of basic named file and
  buffer commands without a direct binding, plus access to clipboard history
  in Classic. Do not list redundant editing command names or technical
  commands such as set and keys in F1. The modal paste references are
  p, P, Space p, Space P. Preserve a documented count variant such as Ngg
  where it invokes a distinct navigation operation.
- Search the entire displayed catalog live, including shortcut text and
  descriptions. Keep the shortcuts on the left and descriptions on the right.
  Promote shortcut matches first: literal exact, case-flexible exact,
  opposite-case exact, then case-respecting prefix and opposite-case prefix.
  Thus X precedes x, and both precede longer shortcut prefixes and
  description-only matches (P, p, PageDown, PageUp). Lowercase typed
  letters accept either case; uppercase gives the literal case priority,
  not exclusion of the opposite case. Search descriptions case-insensitively
  by full match, description prefix, word prefix, then inside-word substring.
  Preserve leading action groups for strong matches (e.g. file); order
  weaker inside-word matches by position nearest the start of the description.
  A lone colon searches the effective palette prefix, including Ctrl+: in
  Classic, never unrelated punctuation in descriptions. A colon-prefixed
  word searches every description, with named command
  references first among equally strong matches (e.g. :ope promotes all
  Open actions (file/new file and the palette reference), not Insert line
  actions. Treat goto and go to as equivalent
  search phrases for the same entries, including the incremental prefix got.
  If the full query has no matches, use the longest matching typed prefix
  (filr retains fil), keep the actual input editable and indicate the active
  prefix in the footer. If no nonempty prefix matches, retain the default
  list without match highlights. This rule also applies to the command-name list, not to argument, path
  or clipboard searches. It is not fuzzy matching or permission to execute
  a partial command. Help never executes the query.
  Every remaining row stays below in its default order, even when nothing
  matches; promote each matching row only once. The default order starts
  with the palette and profile references, then Open, Save, Close and Quit
  groups, then remaining leading action words. Preserve semantic order within
  families. No fuzzy matching or stale match highlights. Search uses the
  effective keymap and displayed descriptions.
- Highlight matches in their actual column using the shared presentation
  colors (muted yellow-green #D0D39D for matching text). Keep a blank line
  before the control footer. Read-only navigation focus uses the shared
  row background #3E4856, independently of match spans. No result chooser,
  execution state, or automatic transition to a different layout in Help.
  Explicit actionable selection and execution remain
  available only in the command palette and other actionable pickers.
- Keep existing canonical bindings and known operation descriptions,
  including meaningful counts and mode restrictions. A count typed in help
  searches documented text; it cannot change the editing state or execute.
  All keyboard, mouse, and pasted text events while Help is open belong to
  it, except resize and application-window lifecycle events.
- Command palette opens with `:` in EduSel and Vim, and Ctrl+:
  in Classic. Ctrl+: is the only direct Classic palette binding; do not
  add F3 or another fallback key. If the terminal consumes Ctrl+:, use a
  supported terminal encoding, GUI, or replace the binding through the
  keymap configuration. F1 is no longer an executable fallback. Opening the palette
  starts with an empty input; the invocation key is never part of its input.
  Show actual available command syntax in the left column and descriptions
  in the right column; never exchange columns or replace the query when
  navigating. The palette lists only executable named commands and their
  argument forms, not physical shortcuts or read-only Help entries.
  The initial EduSel-reference scope is file/buffer lifecycle, document
  pickers/history, configuration and diagnostics, with window/split commands
  added when implemented. Text motions, selections, insert/delete/copy/cut
  and direct paste belong to editor bindings, not the named command list.
  Remove obsolete editing names rather than keeping hidden aliases. The
  reduced scope is initially shared by all profiles; review missing bindings
  afterwards. For example, w is the Save command in the palette, while F1
  shows :w in EduSel or Ctrl+s in Classic. Both invoke the same operation.
  Use the same full-list search, leading action groups, ranking, stable
  unmatched tail, longest matching prefix, column layout, match colors,
  focused-row background and fixed geometry as F1. The default order starts
  with Open, Save, Close and Quit, followed by remaining action words.
  Even an exact command or no match retains the entire catalog in the list
  (subject to scrolling). Show the active prefix or No matches in the footer
  when appropriate. Keep the blank line before controls.
  Intentional windows update immediately on typing and deletion; no
  artificial debounce/idle delay. Only automatic prefix hints retain
  their configurable delay. Search edits reset focus and viewport.
  Tab/Shift+Tab and Up/Down navigate the complete ordered command list
  cyclically, except that an exact typed command accepting arguments may
  enter its argument field directly with Tab. PageUp/PageDown and mouse
  navigation keep focus visible. The actual query remains editable; typing
  and Backspace edit it rather than a completed command name. Select Save As
  as a distinct argument usage of Save, not a second command name.
  Enter on an explicitly focused command executes it or enters its required
  argument field. Enter on a valid exact typed command retains the direct
  fast path. For a full descriptive or prefix query, the first Enter
  focuses the first result and a further deliberate Enter executes it.
  A partial-retained or entirely unmatched query must never be treated
  as an exact invocation or automatically focus an action on Enter.
  Destructive commands require an explicit invocation, including q!/qa!.
  Read-only Help and executable palette share search/navigation/rendering,
  but never the dispatch policy. Context-specific argument completion
  stays separate and is not changed to a full-list search.
- Use a single command catalog describing supported command names, arguments
  (paths, counts, line numbers, enumerated choices, etc.), their validation,
  requirements/defaults and descriptions. A common palette/input mechanism
  interprets all arguments. Direct shortcuts that require input use the same
  mechanism as the palette (e.g. Classic Ctrl+g opens Go to line without
  exposing goto as a general named command). Do not write separate special-case windows for
  commands with arguments.
- The palette begins with an empty dark field after the label `Command:`.
  When a complete command token supports arguments, pressing Space or Tab
  moves the command name into the label, e.g. `Command w:` or
  `Command set:`, with the command name in a distinct theme foreground.
  Clear the editable field; only argument text and Tab-selected argument
  values appear in that field. Keep the same palette window and input style.
  A command accepting no argument, or an optional argument, executes
  immediately with Enter when the entered command is valid (e.g. w saves,
  wq saves/closes, wqa saves all/quits; no intermediate confirmation for a
  normal save). Enter on a command requiring an argument opens its argument
  field. Space is the explicit command/argument boundary; without it,
  wq/wqa remain ordinary command names, not filenames. Browsing the
  command-name list does not insert a command or argument placeholder into
  the field. A focused required-argument row or the Save As usage enters
  argument input on Enter.
- Argument completion is contextual: paths use filesystem entries, enum
  settings use valid values, numeric fields validate their type/range.
  Tab/Shift+Tab cycle matching values, including wrap; typing or editing
  resets the cycle. Esc cancels; Enter validates and invokes the chosen
  operation, even when no suggested path matches a new filename.
  Explicit Tab makes results available immediately when ready; pending
  completion and Enter must not execute a stale value while a new directory
  listing is loading. Do not interpret arguments as command text.
- A prefix hint displays only available continuations, grouped consistently
  using the same functional taxonomy. Same layout and behavior for every
  profile; only relevant bindings change. Within a prefix popup, order entries
  alphabetically by the displayed shortcut, not the command description,
  until an intentional search changes the result layout/order.
- Show contextual hints after a prefix automatically; default delay 250 ms.
  Accept the next key immediately even before the hints render. Nested
  prefixes update the list, Esc dismisses or goes back appropriately.
- `:set hints on` and `:set hints off` control automatic hints.
  Persistence is planned. Turning hints off
  does not disable sequences, intentional menus, help, palette or completion.
- Generate help, menus and keymap documentation from the actual command
  catalog and configuration. Implement once.

### 5.3.1 Built-in tutorial (revised)

The tutorial began with the upstream Helix text under its MPL-2.0
license. This is a text resource only; Edutor's editing engine and
implementation remain independent of other editors. The current design
requires three separate tutorials, one per editing profile. EduSel is
the reference: finish and verify its exercises first, then aim for
equivalent editing capabilities and exercises in Classic and Vim.
Do not teach other profiles' keys inside a profile's tutorial.
The earlier generated lessons, automatic validation and two-column
layout remain superseded.

- Store the tutorial as ordinary UTF-8 text at
  `runtime/tutorial/tutorial.txt`, with its accompanying license and
  recorded upstream revision. This file is the current EduSel reference.
  Revise the tutorials manually in small stages; use separate text
  resources selected by active profile when the Classic and Vim tutorials
  are ready, not runtime rewriting or shortcut substitution.
  Preserve the upstream license and identify modified portions.
- Open a new editable scratch copy from the start screen or the
  `tutorial` palette command in any profile. Begin at the start of the
  document. Normal editing and Undo work; reopening gives a fresh copy.
  Tutorial copies are temporary: Save, Save As and save-and-close are
  refused; closing or quitting discards tutorial changes without prompting.
  Save-all-and-quit skips tutorial copies but saves ordinary dirty documents.
  File exercises use separate ordinary documents and never overwrite existing
  files without the student's explicit confirmation.
- The adapted EduSel lessons are organized sequentially: movement and
  selection (document jumps, characters/lines, line boundaries, character
  finding, word/WORD, counted selection and basic text objects); editing text and code
  (replacement, Undo/Redo, deletion, insertion/change, clipboard);
  scoped search and replacement; multiline insertion and editing; then
  file handling (switch documents before saving, closing or reopening;
  practise with two real files, then exit). Teach alignment only when implemented.
  Prefer direct profile-specific shortcuts whenever they exist, throughout
  each lesson; use the palette only for actions without a direct binding.
  In EduSel, use gn/gp for switching documents rather than bn/bp.
  In file lessons, copy supplied practice text into new documents using
  already learned editing commands and short filenames; avoid repeated
  manual transcription or redundant exercises.
  Use short, simple English, original practice text and clear separation
  between instructions and exercises. Transitions into lessons move two
  lines below their heading. Absolute line numbers and counted routes must
  match the real text. After introducing a movement, prefer the shortest
  familiar local command over another absolute jump. Use Esc to make a new
  movement or selection comparison unambiguous; avoid redundant Esc in
  later exercises using familiar commands. Show each editing
  exercise with an explicit target or expected result.
  The introduction describes automatic TUI/GUI selection. The reference
  lessons cover counted word/WORD motions, replacing selected characters,
  mixed comment blocks and opening a saved practice file from the console.
  Maintain TUTORIAL_STATUS.md as the living comparison of tutorial coverage,
  implemented operations, deliberate simplifications and pending work.
  More advanced lessons should be adapted incrementally after verifying
  implemented commands.
- The remaining upstream Helix lessons are explicitly marked as not yet
  adapted. Remove material already covered by EduSel, redundant recaps
  and excluded designs (named registers); retain uncovered topics, with
  original lesson numbers, for later review. The reference is not an
  implementation commitment. Do not claim its commands are supported.
  Keep the modified tutorial source available under its license. Until the separate
  Classic and Vim resources are implemented, the existing loader still
  opens the EduSel reference in all profiles; it is not their tutorial.
- Keep the text embedded at compile time. No network access or Helix
  installation is needed for normal builds or runtime after the one-time
  import. Include its source, license and provenance in release archives.

## 5.4 EduSel semantics (normative)

NORMAL supports both pure movement and movement combined with selection.
Do not require a separate SELECT-mode prefix for normal selection-producing
operations. INSERT is text entry. Horizontal letter motions produce a
selection; ordinary unmodified arrows and vertical j/k are pure navigation.
Use x/X for explicit whole-line selection and gg/ge for whole-line selection
through a document boundary. These semantics are specific to EduSel NORMAL.

| Command | Behavior |
|---|---|
| h, l | Move by one grapheme within the current line and select both the origin and destination. Repetition in the same direction extends; reversing starts a new selection at the active character |
| count + h/l | Same selection behavior, moving by N graphemes (up to N+1 selected graphemes including the origin); stop at the physical line boundary |
| j, k | Move without selection; single j/k retains the preferred column |
| count + j/k (N > 1) | Move by N lines, to the beginning of the destination line; record the source position |
| gb / gf | Return backward / forward through up to five document-local jump positions, without selection. Restore the column, visible row and horizontal scroll where possible. Record gg/ge, Ngg, counted j/k, mouse clicks/drag selections and wheel-scroll gestures, not single ordinary keyboard movements. Consecutive wheel events within 350 ms form one jump; a drag forms one jump. Restore the viewport even when the caret was offscreen. A new jump after gb discards the forward path. Remap both directions through edits and Undo/Redo; discard history after an external reload. No position means no movement. |
| gh, gl | Move and select to beginning/end of line |
| gs | Select to first nonblank character |
| w, W | Select current word/WORD and following horizontal whitespace up to, but excluding, the next unit |
| e, E | Select through the end of the word/WORD itself, without preceding or following whitespace |
| b, B | Select backward to word/WORD start, including intervening spaces but not the first character of the unit to its right |
| count + w/W/b/B/e/E | Select specified number of units |
| miw / miW | Select the complete word/WORD under the active character |
| maw / maW | Select the complete word/WORD and adjacent horizontal whitespace (following, or preceding if none follows) |
| mi / ma + delimiter | Select inside / around the matching pair: (), [], {}, <>, double/single quotes or backticks. Opening and closing bracket keys are equivalent. |
| x, X | Select whole line(s) forward/downward or backward/upward |
| xx, xxx, XX, XXX | Each repeat extends by one additional whole line in its direction |
| count + x/X | Select the specified number of lines |
| N,Mx | Select absolute physical lines N through M inclusive, 1-based; replace existing selections, record jump origin. Accept either order, with the active end on line M; reject invalid bounds. Esc cancels pending range. |
| v, count + v | Select one or N graphemes forward; repeated v/COUNT+v extends an existing forward character selection by one/N. From a backward or whole-line selection, start a new forward selection at its active boundary. |
| f / F + character | Select through the specified character, forward/backward |
| t / T + character | Select up to before the specified character, forward/backward |
| Esc | In NORMAL, clear selections and keep only the primary cursor at its active endpoint; leaving INSERT preserves edit carets |
| i / a | Clear selection and enter INSERT before/after selected range, independent of direction; on a bare caret, a advances over the occupied grapheme but not the newline |
| c | Delete selected range and enter INSERT; without selection, change character at cursor |
| d | Delete selected range; without selection, delete character at cursor |
| count + d | Delete count characters without selection |
| D | Delete to end of line; with selection, from active endpoint to line end |
| Backspace | Delete preceding character or selected range |
| r + character | Replace occupied grapheme(s), preserve line breaks; count confined to current line, one Undo |
| I / A | Enter INSERT at first non-whitespace position / end of line |
| o / O | Insert a correctly indented line below/above, enter INSERT; descriptions start with Insert, not Open |
| y | Copy to internal and system clipboards |
| p / P | Paste from internal clipboard after/before selection or cursor |
| Space p / Space P | Paste from system clipboard after/before selection or cursor |
| Space h | Clipboard history |
| u / U | Undo / Redo, counts supported |
| /, n, N, s | Search, next/previous selected match, select all matches |
| % | Select whole document |
| & | Align selections or Markdown table |
| m i / m a + object | Select inside / around object |
| mm | Navigate to matching bracket |
| gg / ge | Select complete lines through the beginning/end of the document, including the current line at any cursor column; extend an existing whole-line range |
| count + gg | Go to the specified 1-based line without selection (e.g. 10gg or 1gg) |
| gn / gp | Next / previous buffer (cyclic) |
| gz / gu | Next / previous split (cyclic) |
| Space b | Buffer picker |
| Space c | Toggle comment |
| Space d | Duplicate line or selection without copying to clipboard |
| Space j / Space k | Move lines down/up |
| Space l / Space u | Lowercase / uppercase |
| ~ | Toggle case |
| Space t | Terminal |
| Space v | Proposed multiple-selections prefix; optimize before freezing map |

Important: in EduSel the active block cursor must indicate the actual last
selected grapheme for forward selections and the first for reversed selections,
not the exclusive storage boundary. The same active endpoint governs Esc and D.
Word and find/till commands use exact inclusive visible endpoints.
Repeating t/T with the same target advances past the previously found
grapheme; the new selection begins there and stops before/after the next
occurrence according to direction. A missing next match leaves the selection
unchanged. Counted till, adjacent occurrences, reversal and Unicode are tested.
w/W
includes actual spaces/tabs after the word, but not a character from the next
word; the cursor is on the last selected space when present. e/E ends at
the last real grapheme of the word, with neither leading nor trailing space.
Repeated forward word selections start at the next word, not on the space
before it. Repeated b/B must not overlap by a single glyph: with
"alpha beta gamma", gl Esc b b selects exactly "beta " with the cursor
on b, and d leaves "alpha gamma". From a bare cursor inside a word,
b/B includes the origin glyph; at the first glyph of a word it excludes
that glyph when selecting the previous word. A single forward word
selection does not include LF/CRLF after a last word; a counted selection
spanning words on multiple lines may contain the intervening line endings.
The storage range remains half-open and Unicode-safe. LF/CRLF is never drawn as a selectable
fake space or extra glyph; real trailing spaces remain real editable content.
gl selects through the final real character (including actual trailing spaces),
not through the line ending. Deleting its selection must preserve the next line.
Specify range endpoints with explicit tests. Repetition of x/X extends correctly across
line boundaries. Test empty lines, end of file, reversed ranges and counts.
Precise semantics of mixed repeated x/X, range/count behavior with existing
selections, and line-boundary inclusivity are part of command acceptance tests.

## 5.5 Classic and Vim mapping

The table records the current intended mappings, not all finalized bindings.
"Menu" is a historical access proposal; for ordinary editing this now
means direct binding pending. The table is a target, not a claim that every
listed binding currently works.
A dagger (*) marks an unresolved/terminal-sensitive proposal. Where earlier
proposals conflicted, keep the operation available and defer the binding rather
than duplicate a shortcut. Formalize the final context-sensitive keymap in
TOML before implementation and generate the complete table from it.

| Operation | Classic | EduSel | Vim |
|---|---|---|---|
| Movement by character/line | Arrow keys | Arrows and j/k without selection; h/l with selection | h/j/k/l |
| Beginning/end line | Ctrl+e h/l (with selection) | gh/gl (with selection) | 0/$; v then 0/$ for selection |
| First non-whitespace | Ctrl+e s (with selection) | gs | ^; v then ^ for selection |
| Beginning/end document | Ctrl+Up/Down | gg/ge (whole-line selection) | gg/G |
| Move page up/down | PageUp/PageDown * | PageUp/PageDown * | Ctrl+b/Ctrl+f |
| Go to line | Ctrl+g then N + Enter, or count then Ctrl+g | N gg | N G |
| Relative line jump | Direct binding pending | N j/k | N j/k |
| Word forward/back (with selection in Classic/EduSel) | Ctrl+Right/Left; count then Right/Left | w/b (select word and intervening spaces) | w/b |
| Word end | Menu | e (no following space) | e |
| WORD forward/back/end | Menu | W/B/E | W/B/E |
| Extend character selection | Shift+Left/Right | v/count+v; Shift+Left/Right in supported contexts | v then movement |
| Select whole line | Shift+Down/Up | x/X | V (pending) |
| Select multiple lines | Repeat Shift+Down/Up; count then Down/Up | xx / count+x (or X) | V then j/k (pending) |
| Select all | Ctrl+a | % | ggVG |
| Cancel selection | Esc | Esc | Esc |
| Delete selection/character | Delete | d | d (operator or visual); x character |
| Delete previous character | Backspace | Backspace | X in NORMAL |
| Change selection | Type replacement | c | c (operator or visual) |
| Edit before/after selection | Left/Right | i/a | i/a after selection handling |
| Replace character | Select and type | r + char | r + char |
| New line below/above | Ctrl+Enter / Ctrl+Shift+Enter * | o/O | o/O |
| Delete line | Ctrl+k | xd | dd |
| Copy line | Menu * | xy | yy |
| Join lines | Menu * | J * | J |
| Duplicate | Menu * | Space d | Space d |
| Move line(s) up/down | Menu * | Space k/j | Space k/j |
| Indent / unindent | Tab / Shift+Tab | Tab / Shift+Tab | Tab / Shift+Tab |
| Toggle comment | Menu * | Space c | Space c |
| Copy | Ctrl+c | y | y |
| Cut to both clipboards | Ctrl+x | Menu * | Menu * |
| System paste | Ctrl+v | Space p | Space p |
| Internal paste | Menu * | p / P | p / P |
| Clipboard history | Ctrl+:, history, Enter | Space h | Space h |
| Undo / Redo | Ctrl+z / Ctrl+y | u/U | u/Ctrl+r |
| Lowercase / uppercase | Menu * | Space l/u | gu/gU (operator/visual) |
| Toggle case | Menu * | ~ | ~ |
| Align | Menu * | & | Direct binding pending |
| Select object inside/around | Menu * | mi/ma + object | vi/va + object |
| Matching bracket | Menu * | mm | % |
| Add cursor below/above | Menu * | Space v, j/k * | Space v, j/k * |
| Add cursor by mouse | Ctrl+click | Ctrl+click | Ctrl+click |
| Rectangular selection | Menu * | Space v, v * | Ctrl+v in NORMAL |
| Add next matching occurrence | Ctrl+d | Space v, n * | Space v, n * |
| Find | Ctrl+f | / | / |
| Next/previous match | F3/Shift+F3 * | n/N | n/N |
| Select all matches | Menu * | s | Space s * |
| Find/replace convenience | Ctrl+h | Search + select + c | Shared search and edit |
| New document | Ctrl+Shift+n * | :new | :enew |
| Open document | Ctrl+o | :o | :e |
| Save | Ctrl+s | :w | :w |
| Save As | Ctrl+Shift+s * | :w then Tab or name | :w then Tab or name |
| Save all | Palette | :wa | :wa |
| Close document | Ctrl+q | :q | :bd |
| Quit editor | Ctrl+:, qa, Enter | :qa | :qa |
| Next/previous buffer | Ctrl+n/p | gn/gp | :bnext/:bprevious |
| Buffer picker | Menu * | Space b | Space b |
| Next/previous split | Menu | gz/gu | Ctrl+w, w/W * |
| Vertical/horizontal split | Palette | :vs/:hs | :vs/:sp |
| Close split | Palette | :close | :close |
| Only active split | Palette | :only | :only |
| Terminal | Ctrl+t * | Space t | Space t |
| Help | F1 * | F1 * | F1 * |
| Profile cycle | F4 * | F4 * | F4 * |
| Command palette | Ctrl+: * | : | : |
| Configuration | Ctrl+:, set, Enter | :set | :set |

Notes:
- A colon command is a palette command invocation, not an additional keyboard
  shortcut counted against a dedicated binding. Classic invokes colon commands
  via its palette.
- Classic Ctrl+q closes the active document immediately when clean; only its
  unsaved changes prompt a Save/Discard/Cancel decision. Closing the last
  document exits. Palette command qa explicitly requests quit-all. Classic
  Ctrl+g and Ctrl+k are direct actions. Ctrl+d selects next occurrence,
  not duplicate. Ctrl+e is now reserved for the implemented line movement
  and selection subgroup; reassess previous proposed editing/clipboard
  bindings before implementing them. The earlier Ctrl+m
  prefix can collide with Enter, so object operations use the menu until
  a useful non-conflicting group is implemented.
- Classic standard Shift+navigation combines movement and selection, while
  ordinary arrows move only. Provide equivalent selection-producing actions in
  the common menus and optimize their bindings. Do not force modal semantics
  onto routine Classic text entry.
- Vim's operator-motion and visual behavior is retained for conventional
  editing. All shared features, including multiple selections and clipboard
  history, remain available without implementing full Vim compatibility.
- Terminal-intercepted keys (Ctrl+w, Ctrl+t, Ctrl+Shift+s, Ctrl+Tab, F keys,
  Ctrl+: etc.) must be tested. Ensure accessible palette/menu actions rather
  than promise every physical combination works in every terminal.
- Exact bindings for remaining language, diagnostics, spelling, Git, CSV and
  multiple-cursor operations must be resolved at keymap design time. Use short
  practical bindings and shared functional subgroups; do not introduce a
  duplicate operation just to give it another shortcut.
- Replace Helix's Shift+c / Alt+Shift+c multiple-selection commands. Prefer a
  simpler two-key sequence if a suitable prefix is available; Space v submenu
  is only an interim proposal. Repeated j/k within that submenu adds cursors
  without retyping the prefix.

## 5.6 Mouse interaction

Provide common behavior independent of profile: click positions the cursor,
drag selects text, double-click selects a word, triple-click selects a line,
Shift+click extends selection, dragging outside viewport scrolls and extends.
Ctrl+click adds a cursor. Rectangular mouse selection (e.g. modifier+drag)
must be accessible when supported; provide selection menu access otherwise.

Mouse operations must work through aligned CSV, soft wrap, tabs and Unicode
mapping. Mouse can choose any menu item, scroll lists, activate buffers/views,
resize splits, edit controllable settings and invoke help. Mouse scrolling
does not move the cursor.

---

# 6. Text-level operations

## 6.1 Words, WORDs and text objects

Use one word boundary implementation for movement, selections, double-click
and related operations. Word units consist of runs of letters, digits and
underscore (Unicode-aware), or runs of punctuation. Whitespace separates
units. A WORD is a non-whitespace run. Retain distinct word-start/end operations in
the shared engine. Vim retains its w/b/e and W/B/E semantics as applicable;
EduSel w/W selects a word with trailing horizontal whitespace, e/E selects
only through its last grapheme, and b/B selects toward its beginning.
Test each motion separately and in repeated command sequences. Default
snake_case and camelCase are not split (configurable). Allow language-appropriate
word settings. Keep word movement identical in CSV, do not redefine w as
movement between fields.

Text objects available or planned via shared inside/around operations:
- word, WORD, paragraph;
- round, square and curly brackets;
- single/double quotes and backtick;
- HTML/XML tags;
- argument, function/method, class and code block when language analysis permits;
- CSV field and Markdown section when semantic structure is available.

Select default grammar of object commands: miw/maw, miW/maW, mi(/ma(,
mi[/ma[, mi{/ma{, mi</ma<, mi"/ma", mi'/ma', backtick equivalents, mip/map,
mit/mat, mia/maa (argument), mif/maf, mic/mac, mib/mab. Opening and closing
bracket keys can identify the same object. Match nesting and support expansion
to parent objects. Basic objects work without LSP or Tree-sitter; structural
ones may depend on syntax parsing. Automatic nearest surrounding object
(e.g. mii/maa was suggested) remains optional; resolve collisions before any
binding, not a first release requirement.

Basic EduSel checkpoint: word/WORD and the seven lexical delimiter pairs
are available via mi/ma, with same-type bracket nesting across lines and
repeated same-pair selection expanding to a containing same-type pair.
Quote and backtick matching is line-local and respects backslash escapes.
Object lookup uses bounded grapheme scanning (1 MiB); without a match keep
the selection unchanged. Angle brackets are lexical delimiters, not
HTML/XML element parsing. Paragraphs, tags, arguments and other semantic
objects remain planned.

## 6.2 Editing, indentation and completion keys

- Insert, delete, change, copy or paste using shared range operations.
- Without a line selection, line-scoped commands such as delete line, move,
  comment and duplicate act on the current line. With a selection, whole-line
  operations act on affected lines. Duplicate with an explicitly selected
  fragment duplicates the fragment, otherwise duplicates current line;
  never overwrite clipboard merely for duplication.
- Preserve selection after moving line blocks, allow repeat. Join lines using
  language-appropriate simple whitespace handling. Toggle line comments for
  selected lines; skip blank lines by default.
- In EduSel and Vim, Space c toggles complete affected lines (including
  disjoint selections) using the file type's line comment marker. Retain
  indentation and line endings, skip an initial shebang, and use one Undo
  step. If all affected nonblank lines are commented, remove a marker and
  its optional following space; otherwise prepend a marker and one space
  to each affected line. Use # in untitled and plain-text buffers for
  practice; report unsupported syntax without editing other file types.
- Auto-pair brackets and quotes and surround selected text by a typed pair
  where appropriate. Configure this by language. Pair insertion is one Undo.
- Tab and Shift+Tab behave the same in all profiles by context:

| Context | Tab | Shift+Tab |
|---|---|---|
| Completion visible | Next result, wrap last to first | Previous result, wrap first to last |
| Selection or indentation area, no completion | Increase indentation | Decrease indentation |
| At typed word with available completion, no list | Show completion | Show from last item |
| No completion available | Insert appropriate indentation | Decrease indentation where applicable |
| Command palette at complete command accepting arguments | Enter argument field in same palette | Context-specific navigation |
| Command argument field | Next matching argument, wrap | Previous matching argument, wrap |

Enter accepts the selected completion; Esc closes it without changing text.
Input events are routed according to focus and context, so completion never
breaks indentation or ordinary editing.

## 6.3 Multiple cursors

Provide add above/below, add next/previous occurrence, skip occurrence,
select all matches, rectangular selection, mouse multi-cursor and return to one
primary selection. All modifications apply to all relevant selections as one
transaction. Use efficient representations for large numbers of matches. The
number of selections is visible in the status bar when relevant. Default:
deduplicate and normalize overlaps; highlight all cursors.

## 6.4 Minimal transformation set

Only these high-value transformations are selected for initial scope:
- lowercase, uppercase, toggle case;
- sort (options for ascending/descending and numeric comparison);
- unique (remove duplicate lines);
- trim (trailing whitespace);
- align selections/columns or a Markdown table;
- reflow text to a selected width (changes line breaks; not visual wrap).

Apply to selected scope. For whole-document transformations when no selection,
make the scope explicit before modifying a document. One Undo, no clipboard
change, cancellable on large inputs and no partially applied changes on
cancellation. CSV separator conversion is defined in its own section. Do not
add assorted sequence generators, random shuffles, statistical spreadsheet
functions, or other speculative transformations.

---

# 7. Clipboard

Use two clipboards and a common history; **no named registers**.

| Operation | Internal clipboard | System clipboard |
|---|---|---|
| Explicit copy (Classic Ctrl+c, EduSel/Vim y) | Updated | Updated |
| Explicit cut (Classic Ctrl+x) | Updated | Updated |
| Delete/change (EduSel/Vim d/D/c; ordinary Delete) | Updated | Unchanged |
| Copy outside editor | Unchanged | Updated by OS |
| Internal paste (EduSel p/P) | Read | — |
| System paste (Classic Ctrl+v, EduSel Space p/P) | — | Read |

Deletion must not destroy the last external clipboard content. For example:
copy row A in editor, copy text B in browser, delete five rows C. Internal paste
returns C; system paste returns B; history can recover A, C and B when the
system clipboard permits observation/import.

- Synchronize explicit copy with system clipboard by default, configurable.
- Internal copy/paste remains usable without the system clipboard.
- Handle multiline text, linewise vs characterwise selection, multiple
  selections, line endings and real CSV content (not virtual padding).
- Avoid paste duplication, partial/multiline truncation or interpreting pasted
  text as keyboard commands.
- History shared across documents, views and profiles. Record copied, cut and
  deleted fragments; incorporate external clipboard content where supported,
  including on system paste and when opening history, without changing either
  clipboard. Do not reimport an unchanged external value after removal.
  Do not promise to capture every external change; this is on-demand, not
  background monitoring. Native read failure must not block history.
- Show preview and source, filter history, select by keyboard/mouse, pin
  important entries, remove entries and clear history, deduplicate consecutive
  identical payloads.
- Proposed defaults: enabled, up to 100 entries and 64 MiB total memory;
  ordinary history does not persist across restart, pinned entries may persist
  (configurable, explicit). Do not evict pinned data without warning. Implement
  a bounded strategy for very large copied ranges. Do not monitor clipboard
  where OS restrictions or permissions disallow it.
- Reuse shared list component and matching logic. Multiple-selection payload
  distribution and paste behavior at line ends are acceptance-test cases.

---

# 8. Configuration

## 8.1 Source of truth and structure

TOML throughout. Defaults must be embedded and sufficient for a fresh editor
even with no configuration directory. Suggested files:

```text
config/
├── config.toml
├── keymaps.toml
├── languages.toml
├── themes/
│   ├── my_dark.toml
│   └── my_light.toml
└── dictionaries/
```

Resources for custom dictionaries are not necessarily TOML. Exact resource
directories and optional template generation for auxiliary files depend on the
platform and implementation. Main configuration template is mandatory.

Settings precedence, highest to lowest: explicit changes made by the user
during the current run; explicit documented Edutor command-line overrides;
user TOML (including intentional language or view-specific settings);
embedded defaults. Use the same user configuration regardless of caller
or launch directory. Neither Git nor IPython may implicitly change the
active profile or language/view settings. Environment variables needed for
terminal capability, user paths or a deliberately documented Edutor setting
are distinct from implicit caller-based editing overrides.

## 8.2 Main config template

At installation (and if a configuration is deliberately created), generate a
complete human-readable commented template of all supported settings. Include
type/allowed values or range, default and brief explanation. Commented examples
are documentation, not the source of runtime defaults. Only active assignments
override embedded values.

```toml
[editor]

# Editor profile
# Values: classic, edusel, vim
# Default: classic
# profile = "classic"

# Line numbers
# Values: relative, absolute, off
# Default: relative
# numbers = "relative"

# Visual line wrapping
# Values: auto, off, word, char
# Default: auto
# wrap = "auto"

# Manual wrap columns
# Values: integer 0..10000 (0 = window)
# Default: 0
# wrap_width = 0

# Visual length guide
# Values: "auto", "off", integer 0..10000 (0 = off)
# Default: "auto"
# ruler = "auto"

[hints]

# Automatic command hints
# Values: true, false
# Default: true
# enabled = true

```

Active assignments remain next to their explanatory comments, not gathered at
the top. If the user uncomments a line, it becomes active; restore missing
standard documentation/default comments. Separate generated option blocks and
sections with a blank line. When an option is reset, restore its
commented default example rather than storing an override unnecessarily.

Use a TOML editing technique that preserves comments, structure and user text.
Regenerate/synchronize maintained annotations safely; do not erase personal
comments or duplicate active keys. Do not overwrite concurrent external edits.

## 8.3 Configuration behavior

- `:set` is the single configuration command. It opens the contextual
  settings list within the existing palette, with current values,
  explanations and valid choices. Support `:set <setting> <value>` directly.
  Select a setting and then a value with keyboard navigation and Enter.
  Initially only implemented runtime settings (hints on/off, profile
  classic/edusel/vim, numbers relative/absolute/off, wrap auto/off/word/char, wrap-width 0..10000, ruler auto/off/0..10000, scrolloff 0..10000/center/lower-third) are listed. Do not show unavailable settings.
  Logical subgroups and whole-configuration reset are planned as settings expand.
  Set persists only the selected setting in config.toml; built-in defaults
  remain authoritative for omitted assignments. Selecting the embedded default
  via set removes the selected active override, restoring its commented
  standard example in section-based TOML. Other assignments, even explicit
  defaults entered manually, remain unchanged; preserve comments and refuse
  unsafe rewrites. Manual edits also persist;
  valid reloads apply a full snapshot, invalid reloads keep current values.
  If saving fails, keep the session setting and report the failure without
  overwriting invalid or concurrently changed data. Standard section-based template annotations are migrated at startup and on set;
  unusual inline/dotted layouts are not reformatted. F4 profile cycling is session-only.
  Future theme, spell and keymap settings belong beneath set; do
  not add standalone setting commands or a second config dialog.
- Apply validated settings immediately where possible; notify if a restart or
  a service restart is needed. Save persistent changes safely.
- Configuration monitoring reuses the filesystem monitor. Avoid feedback loops
  from the editor's own writes. On invalid TOML or value, keep last valid
  state and report the issue without crashing.
- On upgrade, add newly introduced commented settings and update default/range
  descriptions while retaining active overrides and custom comments. Provide
  reset for individual setting and whole configuration.
- One definition per setting (type, default, validation, description, scope)
  drives runtime, template generation, menu and documentation. No manual
  duplication. Settings may be global, language-specific, document-level or
  view-level according to their effect.
- Keymap edits validate collisions. Provide an easy interactive shortcut
  editor from :set: find the operation, choose its profile/context and
  press the desired shortcut; show conflicts before applying. Replace the
  existing binding, do not add a second shortcut. Allow reset to default.
  Persist validated changes to keymaps.toml and immediately generate help
  and hints from the effective map. A terminal-intercepted shortcut can
  be replaced without editing source or recompiling. New theme files are detected automatically.
  Use atomic/safe writes and detect conflicts.

Later sections identify relevant defaults; illustrative setting/key names are
not a frozen TOML schema.

---

# 9. Interface and presentation

## 9.1 Layout

Minimal default layout:
- top buffer line listing open documents; current document named clearly and
  modified documents marked with `*`; indent the strip by half the actual gutter width
  (rounded down), with no indent when numbers are off;
- editing area with one or more splits;
- gutter for actual line numbers and diagnostic symbols only;
- bottom status bar and permanently visible, clickable `F1 Help`;
- Separate ordinary profile field and (only when modal) mode field;
  distinct subdued mode-name foregrounds, with the same status background;
- status bar with a small margin on both sides and no vertical separators.
  Left: profile, modal mode where applicable, then current document path
  (use `~` for home; when too long prefer a shorter working-directory-relative
  path, then elide to fit). Right: human-readable line and logical grapheme column (e.g. Ln 35/85 Col 17),
  counted from one independently of visual wrapping, horizontal offset and gutter
  followed by local time (HH:MM) in the INSERT foreground, then permanently
  visible clickable F1 Help. Omit byte-offset and
  byte-count fields from the user status bar. Preserve important save/error
  and opening feedback in limited width; normal status text uses the Edu Dark
  Python comment foreground #848D88; modal mode text and the numeric column
  value (muted light orange) have independent accents. The gutter background
  uses the ruler palette including its active-row variant, independently of
  ruler visibility. Time is omitted first
  when space is insufficient. Never change document content to shorten a path.
- vertical/horizontal scrollbar only when needed, per split;
- transient overlays, no permanent sidebar or oversized menu by default.

Show only existing lines, including one line in an empty document. Default line
numbers are relative in all profiles (absolute or hidden configurable). The
primary cursor row shows its actual one-based number; off removes the gutter.
Use a right-aligned minimum four-digit number field with a diagnostic symbol
cell and one blank cell on each side of the number. Grow for larger counts;
compact on extremely narrow panes. Do not show invented diagnostic markers.
The status line always reports absolute positions. Progressive previews may
show known absolute coordinates when a cursor reference is unavailable.
Filename treatment in
Edu Dark is muted grey-magenta (#95839B), no bold or extra background. Display
language, profile/mode, position, dictionary and useful diagnostic information
when space permits. Do not show Git branch, Git counts, Git file state, change
markers or untracked file indicators anywhere automatically.

Highlight current cursor line exactly once (one line, not two); with multiple
cursors highlight relevant lines. Use a subtle theme-controlled background
across the width, retaining distinction of overflow region. No underlining
diagnostics.

## 9.2 Visual line length, wrap and scroll

Visual ruler is a **darker background after the recommended column**, not a
vertical stripe, not a hard limit and not automatic formatting. Values:
Python 79, Markdown/TXT 120, CSV/TSV none. Proposed other defaults: Rust 100,
C/C++ 80, Java 100, JS/TS 80, HTML/CSS 80, TOML/YAML/JSON 120; review by language.
The implemented global override is `:set ruler auto/off/N` (0 disables it).
Auto uses the values above and disables the guide for other/unknown file
types. The guide tracks horizontal scrolling and uses display columns of each
visual row when wrapped. Per-language customization remains planned.

Soft wrap is available through `:set wrap auto` (default), `:set wrap off`,
`:set wrap word` (prefer whitespace boundaries) and `:set wrap char`
(grapheme boundaries). Auto resolves both mode and width for each file
independently: Markdown and plain prose use word wrapping at 120 display
cells; source code (including Python), config files, structured data and
unknown/unnamed files do not wrap. Detection uses names/extensions and is
re-evaluated after successful Save As. A manual policy overrides automatic
recognition globally for the current checkpoint. `:set wrap-width N` limits
manual wrapping to N display cells (excluding gutter, maximum current
window width); zero means window width. In auto mode the stored manual
width is retained but not applied. Per-language customization and per-view
overrides remain planned. Word wrapping falls back to grapheme boundaries
for long words; continuation rows have no additional line number. Display
only, never source text or ruler value. Default scrolloff lower-third; numeric margin and center also supported; scrollbars
auto/only when content needs them.

## 9.3 Common overlays and lists

One reusable component system for intentional selection lists, recursive menus,
help, palette, config, file and buffer selection, diagnostics, spell correction,
Git output selection and clipboard history. Reuse shared filtering, keyboard
navigation, mouse selection, preview and scroll logic. Different content
providers do not duplicate list UI.

- Main selection windows centered, proposed default width 60% of viewport;
  adapt dimensions to terminal size and content.
- F1 help is a centered, content-sized overlay, not a replacement of the
  document view. Keep the document visible around it whenever terminal size
  permits; allow keyboard/mouse scrolling and filtering. Close with Esc,
  restoring cursor, selections, and viewport without altering the document.
  Apply the same overlay principles to the other selection dialogs.
- Completion popup at cursor; diagnostic summary near affected line without
  disrupting editing; command-prefix hints automatically displayed as configured.
- One independent active overlay at a time; opening another independent overlay
  replaces previous. Nested submenus retain appropriate navigation state.
- Esc dismisses or returns one level; Enter selects/executes; arrow keys and
  mouse work; lists cycle where relevant. Scroll selected item into visible
  viewport; handle long lists and resized/small terminals.
- Actionable lists do not display stale results. Empty clipboard history
  shows Empty, and a query with no matching entries shows No matches,
  without action controls or a 0/0 counter. A focused actionable row has
  the same shared background as read-only Help navigation; file marks
  remain independent. Help and the command-name list retain the longest
  matching query prefix; clipboard history and argument pickers do not.
- Menus display the full binding in the current profile, automatically generated.
- Allow resize and responsive arrangement; all display state independent from
  document text. Normal editing remains accessible without overlays.

---

# 10. Files, folders, buffers and splits

## 10.1 Directory concepts

Working directory is the user-controlled base for picker/search and terminal.
Document directory is the containing folder of current file. Project root is
detected for language services; for Git, determine repository only on demand.
Home is the additional picker root. These are not four competing search ranges:
file selection offers only **Working directory** and **Home** as its two
recursive search roots. Direct path navigation may access any authorized file.
Opening a file elsewhere does not change working directory.

- `:pwd` displays working directory.
- `:cd path` changes directory; `:cd` opens directory selection.
- `:o` opens file selection; `:o path` opens an explicit file.
- Recognize relative/absolute paths and paths with spaces appropriately.

## 10.2 File picker and matching

One picker for all profiles, shared by opening and Save As. List plus optional
preview, name and path, keyboard/mouse support, scroll/cycle behavior, direct
path entry. Directories also shown after file matches so user can navigate.
Preview is bounded and does not eagerly load a massive file. Use a single
list-and-preview presentation for path browsing, recursive file lookup and
content results; their providers have distinct scopes and query semantics.
Preview follows the focused item, not the set of Space-marked files. It is
read-only and independent of document opening; no LSP or full parsing on focus.
Use the unsaved in-memory snapshot for an already-open document. Cancel/drop
obsolete work, bound preview memory and I/O, and keep typing responsive.
Content search results preview the matching line and surrounding text; ordinary
file results preview the beginning of the file. On narrow windows prioritize
the list and allow toggling the preview.

Shared contiguous filtering rules (used by all selector lists and completion):
exact match, then prefix match, then substring match; **never fuzzy matching
of scattered characters**. Default case-insensitive. No matching entries means
an empty list (no approximate suggestions or previous results). Empty query
returns complete available list.

Natural sort compares numeric runs by numeric value, so 01 and 1 are equivalent
in numeric ordering, and both are before 02; shorter spelling first on equal
numeric value is the proposed deterministic tie-breaker. Then stable
deterministic tie-breaks (e.g. full path). Avoid integer overflow for long
numeric portions.

Default file-picker sort priority hierarchy:
1. Files before directories.
2. Shallower relative directory depth before deeper nesting.
3. Exact match, prefix, contiguous substring.
4. Natural alphabetical ordering.

Thus a file near the top of the tree appears before a deeply nested filename
even with a stronger match, within the same entry type. Match against filename
and usable path queries; exact name vs base-name-without-extension treatment
should be explicit in tests.

Filter and sort order are **configurable** and applied immediately, without
rescanning. Example:
```toml
[filter]
match_order = ["exact", "prefix", "substring"]
case_sensitive = false
sort = "natural"

[file_picker]
sort_order = ["type", "depth", "match", "name"]
```
Names are illustrative.

Index breadth-first/progressively, publish useful shallow results early and
update on relevant filesystem changes. Filter the existing index as user types;
never rescan disk for each character. Skip inaccessible dirs, symlink cycles
and configurable technical directories (.git, .venv, __pycache__, node_modules,
target). Proposed defaults: recursive, omit hidden files, honor .gitignore for
picker exclusion, do not follow directory symlinks. Directly opening such a
file is still allowed. No Git integration/background status queries are
required to honor ignore files.

File tree is secondary/optional, not a default sidebar; it was proposed but
not finally required. Do not delay the picker in order to implement a tree.

## 10.3 Saving and closing

Colon commands (EduSel canonical spellings; same operations available via
Classic palette and Vim conventions):

| Invocation | Behavior |
|---|---|
| :new | New unsaved document |
| :o or :o path | Common path argument field or direct open |
| :w Enter | Save existing file immediately |
| :w Enter (unnamed file) | Open the w path argument field |
| :w Tab or :w Space | Enter empty path argument in the same palette; list working-directory files |
| :w fragment Tab | Complete matching filename/path in the path argument field; cycle and edit |
| :w new_name Enter | Save As directly |
| :wa | Save all modified documents |
| :q / :q! | Close document with unsaved-change protection / explicitly discard |
| :wq | Save and close document |
| :qa / :qa! | Exit editor with protection / explicitly discard |
| :wqa | Save all and exit |

In Save As, allow existing filename as template, editing it, selecting another
directory and confirming target. Successful Save As rebinds current document
to new path, preserving history/views; original disk file unchanged. Confirm
overwrite of a distinct existing target; avoid duplicate live buffer for same
file identity. Classic Ctrl+Shift+s opens equivalent dialog when available.
Ensure filenames, permissions, external-change conflicts and save failures
are handled without loss. Preserve text if saving fails.

The command palette is the same in all profiles; only its opening shortcut
differs. Typing w shows only implemented save invocations (w, w <path>,
wq, wqa; other save operations only after implementation). Section 5.3
defines the shared command/argument state machine. Explicit w Tab or w Space
shows the empty argument field with label Command w:. Typing a path (including
spaces) and pressing Enter saves under that name if valid. Direct w Enter
saves without opening the argument field for an existing named document.
Classic Save As and unnamed-document saving use that same argument UI.
Completion queries use real filesystem names. A typed prefix such as
~/pyth or ab filters the current path component; Tab/Shift+Tab cycle through
matches, preserving user-editable paths. Enter on a directory navigates
instead of saving it. Tab/Shift+Tab continue cycling siblings until Enter;
Enter on the chosen directory changes the listing to its immediate contents,
without requiring any extra typed character. Contextual footer labels explain
Enter: open directory versus Enter: save/open. Pending directory reads
must be processed promptly without blocking the editor event loop. The contextual path completion provider lists the
explicit directory or working directory; the separately planned recursive
picker (§10.2) will search both Working directory and Home roots using the
same matching rules. Directory listing/filtering must not block editing or
show stale results when switching directory. Do not silently overwrite an
existing different target, even if it is suggested by completion.
Already saved named documents need neither a save confirmation nor rewriting.
Ordinary saving of a modified named document does not ask whether to discard.
wq and wqa close only after all requested saves succeed; cancel/failure
retains unsaved buffers and text.

Prompt save / discard / cancel for closing modified document or exiting; use
lowercase labels with the first letter visibly emphasized in a restrained,
contrasting warm red semantic theme foreground (not diagnostic error red)
and executable as a mnemonic (s/d/c, with Esc also cancelling). Do not silently lose edits. Force variants explicitly discard. The last visible
split closing must leave a usable editor or follow explicit quit semantics.

## 10.4 Buffers and splits

- Keep open documents independent of displayed views. Buffer line visible by
  default, name marked with `*` when unsaved. Same mark by split name if
  shown. Mark clears after successful save or undo to saved state.
- Switch buffers cyclically, preserve position and scroll where feasible.
  Use one buffer picker.
- Vertical/horizontal split, adjustable divider, active-view indication,
  independent scroll and selections, cyclic split navigation.
- `:close` closes current view; `:only` removes all other splits while
  retaining all open documents as ordinary buffers, including their unsaved
  edits. `:vs` and `:hs` create splits in EduSel.
- Keyboard and mouse create/select/resize/close views. Auto-balance split
  dimensions on creation by default.
- No restoration of previous editor sessions on application start. Open
  explicitly supplied filenames; without filenames start with no documents,
  no file tab, line numbers or document caret. The shared start screen
  offers Open file, New file, Tutorial, Help (F1) and Change profile (F4).
  Display actual effective shortcuts for all five actions; named operations
  use the effective palette chord followed by the command and Tab/Enter.
  Up/Down, Tab/Shift+Tab and Enter select/activate actions without a mouse;
  clicking uses the same actions. A profile change or keymap reload updates
  the shortcuts immediately. The screen is not a document or an overlay.
  New documents require an explicit action. Global commands and menus
  work without a document. Persistent
  configuration is independent of session state.

---

# 11. Search and replacement

One shared literal/regex search engine and one UI. No separate replacement
engine: search, create selections and perform ordinary common change/edit.

## 11.1 Scope and interaction

- Default scope is existing selection(s), or full active document when no
  selection. Multiple existing selections define the union of ranges.
- Additional scopes in the **same search UI**: open documents (memory content,
  including unsaved edits) and files under current/selected directory,
  including unopened files. Do not duplicate search mechanisms.
- Default highlight results in all open buffers for the current search term;
  within originally selected ranges honor the active search scope. n/N/s act in
  active document only. Freeze original scope during a search so creating
  result selections does not unintentionally narrow it. Use open documents'
  current text rather than stale disk copies for project/file matches.
- / opens search (Classic Ctrl+f). Search incrementally during typing.
  Enter accepts and closes input, retaining highlighting. n/N navigate cyclically
  and select corresponding match in active document. s selects all matches
  for editing in matching scope; without prior query it can prompt then select.
- Example EduSel replacement: / query Enter, s, c, replacement text, Esc.
  Replace one chosen match with n/N then c. Classic Ctrl+h is a convenience
  frontend for the same search/selection/edit flow, not a separate text engine.
- Esc in search input cancels and restores prior state. Outside input,
  dismiss active selection first; subsequent Esc can clear search highlight.
- Match highlight distinct from normal selection; current match distinct from
  other matches, theme-controlled.
- On reopening /, prefill last search expression **fully selected**.
  Enter repeats it; typing replaces it; Left/Right allows editing; Up/Down
  navigates history. Restore last options (literal/regex, case, whole word);
  compute range from current context. History only for current session, not
  persisted across exit.

## 11.2 Options and regex

Default search is literal, accepting arbitrary code punctuation without
escaping (e.g. data[0], print(, a+b, ?>{[(). Optional regex mode uses a
standard dependable Rust regex implementation rather than custom syntax.
Support normal constructs such as ., character classes, \d, \w, \s, +,
*, ?, ^/$ (with multiline semantics when enabled), \b. Provide simple
syntax help and optional escaping when converting a literal into regex.
Invalid regex shows informative error, never crashes. No need for advanced
lookaround or backreferences if unsupported by adopted engine. Whole-word
and case-sensitive toggles optional.

Proposed defaults: literal; case insensitive; whole word off; cycle matches
on; highlight open buffers on; highlight word under cursor independently off;
session search history on.

## 11.3 Performance

Prioritize visible region for immediate feedback, then scan remaining text
asynchronously. Publish results progressively, cancel outdated searches on
query/edit, track revision and completion state, avoid full copies and excessive
allocation for matches. All-match editing respects a complete valid result set
(or explicitly selected subset); ensure atomic undo. Directory search is
read-only until documents are explicitly opened and edited.

---

# 12. Completion

## 12.1 Providers

Independent providers combined by one completion engine:
current buffer, other open buffers, local dictionaries, LSP.

Default provider order by document type:

| Priority | Source code | Markdown / TXT | CSV / TSV |
|---|---|---|---|
| 1 | buffer | buffer | buffer |
| 2 | open_buffers | dictionary | open_buffers |
| 3 | lsp | open_buffers | dictionary |
| 4 | dictionary | — | — |

Each source individually configurable, including ordering and language-specific
overrides. Dictionary completion is independent of spellcheck being enabled.

## 12.2 Filtering, UI and behavior

- Automatic popup after two typed characters by default; configurable.
  Update while typing; when no matches, show nothing. Explicit Tab completion
  when appropriate (see indentation rules).
- Use same contiguous exact/prefix/substring filtering and natural sorting
  logic as picker. Default criterion order: match category first (exact,
  prefix, substring), then configured source priority, then natural alphabetical
  sort. Match inside a word is allowed but below matches at start even from a
  higher priority source. No fuzzy matching. Criterion order configurable.
- Deduplicate suggestions without discarding richer semantics needed for
  insertion (e.g. LSP edits/signature when equivalent text also in a buffer).
  Display source by default.
- Tab and Shift+Tab cycle in both directions without stopping at ends.
  Enter accepts; Esc dismisses without modifying; further typing filters.
  Popup near cursor. Use common list/navigation mechanism.
- Automatically insert function/method parentheses where kind is known
  (e.g. LSP). Never duplicate already-existing parentheses; respect valid LSP
  insertion edits. Do not infer arbitrary words as functions.
- Incrementally index affected words, not rescan all buffers for every character.
  Bound index work for enormous files. Asynchronous LSP results augment local
  results without delaying them; cancel/ignore stale results.
- New sources plug into the provider interface without changing core or UI.
- Applying completion uses a normal edit transaction and participates in undo.
  No separate modification path.

---

# 13. Language support

Support syntax-independent editing for any text even without a grammar or LSP.
Recognize language by extension, specific filename and shebang where applicable;
allow manual change. Language config defines patterns, comments, indentation,
ruler, grammar and queries, optional servers/formatters and completion/spell
settings.

## 13.1 Target language and format set (50)

This is the target supported set, not a claim that grammar coverage and licenses
have already been audited. Plain text, CSV and TSV do not need Tree-sitter.
Dialects and adapter specifics need definition (e.g. Assembly, SQL).

| Category | Languages/formats | Count |
|---|---|---:|
| Main programming languages | Python, C, C++, C#, Rust, Java, JavaScript, TypeScript, Go, PHP | 10 |
| Other programming languages | Kotlin, Swift, Ruby, Dart, Lua, Perl, Zig, Scala, Haskell, Elixir, Erlang, F#, OCaml, Clojure, Visual Basic .NET, Assembly | 16 |
| Science and engineering | R, Julia, MATLAB, Fortran, SQL | 5 |
| Shells and automation | Bash, PowerShell, Fish, Windows Batch | 4 |
| Web | HTML, CSS, XML, Vue, Svelte | 5 |
| Documentation | Markdown, LaTeX, TXT | 3 |
| Config/tools | TOML, JSON, YAML, INI, Dockerfile | 5 |
| Tabular | CSV, TSV | 2 |
| Total | | 50 |

Makefile was mentioned for filename detection/indentation rules; it can receive
appropriate simple configuration without asserting a 51st full grammar in the
agreed list.

## 13.2 Tree-sitter

Use existing independently sourced grammars and Tree-sitter parser runtime.
No dependency on grammar packaging or syntax queries from other editors.
Retrieve from original grammar repositories, pin tested releases/revisions,
record provenance and licenses, prefer permissive MIT/BSD/Apache-2.0 when
possible. Verify each grammar and query's compatibility and redistributability.
Do not assume all grammars have MIT licenses. Include licenses/notices as
legally required, possibly embedded/resources in package.

Bundle verified base grammars with editor; no normal-operation network fetch or
manual grammar installation. Maintain project-owned syntax queries,
highlighting and structural-object definitions. Support additional grammars
through defined resources/configuration. Isolate Tree-sitter types and parser
lifecycles in syntax module; incremental parse and cancel/bound work for large
files. Basic editing, indentation fallback and text objects survive absence
of parser; Tree-sitter is not dependent on LSP.

## 13.3 LSP

Optional standard service. Basic editing, word completion, syntax coloring and
indentation work normally with or without LSP. Independent multi-server
connections per language/project, no single-server assumption. Detect negotiated
capabilities (including dynamic registration as supported) and position
encoding; multiplex requests/results and keep document versions accurate.

Core supported features: completion, diagnostics, hover, signature help,
definition, references, rename, formatting and code actions. Inlay hints
deferred. No need to implement every LSP method.

### Discovery and routing

Do not install/update LSP servers ourselves. Use available executables regardless
of installation method (pip, pipx, uv, npm, cargo, package manager or standalone).
Discovery order: explicit user path; appropriate trusted project-local
environment; active environment; PATH. Handle application-menu launches,
missing executables and differing project environments without relying on a
particular installation method. Avoid full disk scanning and avoid implicitly
running untrusted project executables.

LSP has no universal installed-server discovery protocol. Provide declarative
built-in catalog of known language servers (command, args, settings, language,
project detection, supported/intended roles). Users extend catalog and
preferences via TOML. A new compatible server should require no special Rust
code, within implemented LSP protocol features.

Select by user preference, language/project context, actual capabilities and
configured priority. Run complementary servers, not every redundant one.
Route by feature (completion, navigation, type analysis, lint diagnostics,
formatting, etc.). Merge/deduplicate relevant diagnostics/actions, avoid
redundant overlapping servers by default. Allow explicitly configuring several
servers and feature roles; fail over to the next permitted compatible provider
when useful. Do not choose arbitrarily based on temporary response speed.
Server startup, stop, restart and failure do not disrupt editing. Share a server
where correct across documents in its own project context; do not mix projects.

Python illustrates routing: prefer ty or another available configured type/
completion/navigation server (basedpyright, pyright, Jedi as candidates) and
Ruff for linting/formatting. Proposed ordered preferences subject to server
capability and installation:
```toml
[languages.python.lsp]
completion = ["ty", "basedpyright", "pyright", "jedi"]
navigation = ["ty", "basedpyright", "pyright", "jedi"]
type_checking = ["ty", "basedpyright", "pyright"]
linting = ["ruff"]
formatting = ["ruff"]
```
Use actual executable definitions and feature capabilities; no assumptions
that every configured role is supported. Recognize virtual environments and
allow explicit interpreter/server configuration where relevant.

On-demand Tools > Code > LSP panel shows installed/available/active/unavailable
servers, feature routing, and controls to choose/enable/disable/restart.
Use shared diagnostics/completion/UI mechanisms. LSP not required for editor
installation or normal use. Final server catalog and licenses require audit.

---

# 14. Indentation, formatting and diagnostics

## 14.1 Indentation

Shared language-aware logic, independent of LSP and profile. Enter and o/O
use appropriate indentation (including Python after colon and TOML structure).
Tab/Shift+Tab operate as defined in section 6. Backspace in indentation can
remove one indentation level.

Use syntax information when available; fall back to language-specific rules
then previous line indentation. Detect existing indentation style
(configurable default on); do not silently convert existing files.
Language-specific defaults, e.g. Python and Rust 4 spaces, JS/TS, HTML/CSS and
YAML 2 spaces, TOML 4 spaces, Makefile tab for its appropriate syntax.
Manual override in language settings.

## 14.2 Formatting

Single formatter coordinator, with language server, installed external
formatter or appropriate own transform as providers. `:format` applies
to document or selection when supported. Ask/indicate proper scope rather than
pretending a formatter supports selection. Do not build a collection of custom
language formatters unnecessarily. One edit transaction/Undo.

Format-on-save **off by default**, configurable using config and
`:format-on-save on/off`. Do not modify user code unexpectedly. Failure
cannot erase documents or prevent ordinary safe saving without clear feedback.
Asynchronous format edits must be checked against document revision.

## 14.3 Diagnostics and spelling indications

Aggregate syntax errors, LSP errors/warnings/info/hints and spelling findings
in a common diagnostic manager; keep source and severity/category. Deduplicate
where appropriate, ensure results correspond to current document revisions.
Spelling is distinguished from code diagnostics; code diagnostics take
precedence when both occur on one line.

**Only symbols in gutter, not E/W/I/H/S letters, no text underlining and no
syntax color changes.** Match the symbols used in Flow Edu; their exact
definitions must be recovered from the project before implementation.
Use theme-controlled distinct severity colors/symbols. One line shows the
highest-priority problem, but all messages accessible. Optional status counts
and diagnostic list do not add Git state.

When cursor enters a line with a problem, automatically show a short,
non-blocking diagnostic description, proposed delay 250 ms. Include multiple
brief descriptions if the line has multiple findings. Esc dismisses, and
do not reopen while cursor remains there unless the diagnostic changes;
leaving the line closes or updates the popup. Do not require pointing exactly
at the flagged character. Keep editing and movement working.

Tools > Code > Diagnostics offers current-line details, next/previous problem,
list for current document/all open documents, and relevant suggested fixes.
Esc closes the list. Show diagnostics without LSP if locally available.
Gutter diagnostics and summary configurable, underlining not implemented.

---

# 15. CSV, TSV and Markdown

## 15.1 CSV/TSV

CSV is text, not a separate editor or spreadsheet. Aligned display is purely
a presentation layer and must not add padding or replace separators in text.
Show the **actual separators**, not substituted graphic vertical lines. Virtual
padding aligns columns; display numbers right-aligned, text left-aligned
by default. Keep CSV easy to edit even in aligned mode:
- Automatic delimiter detection and manual override, comma, semicolon, tab
  and custom characters such as #, &, @. Respect quoted fields, escaped quotes,
  separators inside quoted fields and multiline records when supported.
  Temporarily malformed/incomplete CSV during typing remains editable.
- Cursor/selection and mouse click/drag map visual to source coordinates
  consistently, including virtual spaces. No virtual pad in clipboard, search,
  replacement, saved data or history.
- All word/line/character commands remain ordinary operations, not remapped
  to field semantics. Provide explicit next/previous field, start/end of field,
  select field, select column across records, and toggle aligned/raw view.
  Use semantic ranges and the same multi-selection editing engine.
- Explicit change of delimiter changes only structural separators appropriately,
  quoting as needed and preserving field contents; one undo. Changing merely
  the displayed/interpreted delimiter is a separate setting, not a content edit.
- Do not insert duplicated separators, lose quoting or corrupt alignment on
  edit. Recompute incrementally and preserve cursor usability.
- For millions of rows, compute useful alignment without scanning entire file
  before first display; bounded/incremental width calculation, usable during
  indexing; avoid expensive full-file passes on individual keypress.
- Default aligned view on; numeric right alignment on; distinguish header
  (proposed automatic/overridable header interpretation); alternating column
  colors off; visual length ruler disabled by default.
- Keep minimal feature scope: no calculations, formulas, spreadsheet engine or
  specialized speculative numeric transforms. Shared generic sort/transform
  operations and field selections suffice initially.

## 15.2 Markdown

Edit source text only. **No renderer or rendered preview**, including no
separate built-in Markdown browser view.

- Highlight headings by level, lists, links, blockquotes, tables and code.
  Fenced code blocks receive language-aware syntax coloring when available.
- Ruler 120 columns, visual wrap configurable (`:set wrap`); auto uses word wrap at 120 columns.
- Spellcheck prose, skip code, URL/link destinations and file paths.
- Enter continues list; numbered lists increment number; Enter on empty item
  ends list (when appropriate and configurable).
- Navigate headings/sections and select section including its content.
- Open links as appropriate documents or external URLs, not a Markdown
  rendering system. Do so by explicit action.
- `align` / EduSel & recognizes a Markdown table around cursor and aligns its
  columns and Markdown header delimiter row automatically with one action.
  For regular multiple-selections align corresponding starts; for an ordinary
  selected block allow specified separator-based alignment.
- Unlike CSV virtual alignment, explicit Markdown table alignment really
  inserts/removes padding in text and is a single undoable transform.
  Respect table syntax and quoted/escaped pipes where appropriate.
- Reuse syntax, text object, transformation, indentation, spelling and rendering
  modules; no separate Markdown editing engine.

---

# 16. Spellcheck and dictionaries

Independent offline dictionary module shared by completion and spellchecking.

- Own dictionary management and simple documented interchange format.
  Initial proposed text format UTF-8, one word per line. Morphological support
  (especially Polish) must be designed/tested; a flat list of roots alone
  cannot establish adequate inflected-word checking.
- Do not require system spellchecking services, installed dictionaries, or
  internet. Verify licenses of any source data used; own format does not
  remove source-data licensing obligations. Prefer clearly redistributable
  resources and record provenance.
- Bundle English, Polish and a computing terminology dictionary initially,
  subject to acceptable license and quality. Support custom specialist and
  user dictionaries, import/create/edit/share, multiple active dictionaries.
- Default checks: TXT entire text; Markdown prose; source-code comments and
  docstrings; optional text fields in CSV. Skip code entries/URLs/path
  destinations as appropriate.
- Reuse diagnostic gutter, no underlining. Display active dictionary(s) on
  status bar, e.g. EN+PL.
- On-demand correction menu offers replacement candidates, add to user
  dictionary, ignore in current document. Select by keyboard, mouse or numeric
  menu choices. Apply replacement through edit transaction.
- planned `:set spell on/off`; `:dictionary` opens active dictionary
  selection. Settings in TOML, local user words persisted.
- Spellcheck independent of dictionary-based completion. Disabling spelling
  checking doesn't remove the provider. Completion uses common contiguous
  matcher; spelling-correction suggestions may use edit-distance or linguistic
  methods because they solve typo correction, not picker matching.
- Isolate dictionary loading/indexing, spelling analysis and completion provider.
  Nonblocking/incremental checking and reuse caches where justified. No
  uncontrolled time/memory use on enormous documents.

---

# 17. Terminal and Git

## 17.1 Terminal

One optional integrated terminal, common module across profiles, Ctrl+t
(Classic) or Space t (modal profiles) where available; menu access always.

- Actual interactive system shell via PTY on Linux/macOS, ConPTY or equivalent
  on Windows. Do not implement independent shell or emulate only command output.
- Default shell from system/user; start in editor working directory and retain
  normal interactive shell operation, colors, Unicode, clipboard, Ctrl+c
  interrupt and Ctrl+d end-of-input/exit semantics.
- Bottom pane, proposed default size 40% of editor; keyboard and mouse resize,
  focus, scrollback and hide/show. Proposed 10,000 lines of scrollback,
  configurable. Hiding keeps process running; exiting editor cleans up or
  handles active shell safely. Terminal receives its own keystrokes while focused.
- One terminal instance initially, no tab/session multiplexing or extra shell
  features. Use shared view layout and platform layer as practicable.

## 17.2 Git: read-only, on demand only

Exactly four commands in the Git submenu, available only when user asks; no
automatic Git client integration:

| Menu key | Command |
|---|---|
| s | git status |
| d | git diff |
| l | git log |
| o | git log --oneline |

Use installed git executable regardless of installation method. Resolve
repository from active file context at invocation (or relevant working
directory for unnamed document). Display output in common read-only output
view/panel with scrolling, search, copying and Esc dismissal. Handle long
output without blocking, with cancellation where appropriate. No need to
invoke an external pager inside the output panel. If git is absent/fails, report
only on request; normal editing unaffected.

**Explicit exclusions:** no git show, stage/unstage, commit, push, pull, branch
operations, background Git state monitoring, automatic repo counters,
untracked-file markers, change markers in gutter, or branch/status indicators
in status bar. Use normal terminal for Git work. No Git client library required.

---

# 18. Themes and appearance

Six built-in original theme definitions:
- Edu Dark (default, formerly Science Dark)
- Classic Dark
- Darcula Dark (original scheme inspired by Darcula-style colors, not Nord)
- Edu Light
- Classic Light
- Warm Light

Internal identifiers: edu_dark, classic_dark, darcula_dark, edu_light,
classic_light, warm_light. Theme colors belong to semantic roles, not hardcoded
inside individual widgets. Theme affects editor, selection/cursor, syntax,
current line, ruler overflow, gutter, diagnostics, search matches, tabs/status,
overlays, terminal and CSV.

Edu Dark requirements:
- Background #20242B and filename foreground #95839B (muted grey/purple);
  no bold, no additional filename background/blank line.
- Subtle darkened single current line and darker region beyond language ruler.
- Muted coherent keyword color (def/return/class/raise/for/lambda/try/if etc.).
- Functions/methods, variable names and ordinary code not excessively
  differentiated. No aggressive yellow parentheses. Muted grey-green strings,
  slightly green/grey comments. Preserve separate decorator role.
- Subtle cursor and slightly blue-tinted, readable selection, avoiding
  overpowering contrast. Distinguish search highlights from real selections.
- No code-underlining diagnostics; theme-defined gutter symbols/colors.

Exact remaining palette values are to be visually tested in working editor,
not fixed here. Do not copy theme definitions from another proprietary editor.

Custom themes are individual TOML files in themes/; filename stem is the theme
name. Detect new/modified custom themes without restart. Allow inheriting a
built-in base and overriding selected semantic roles; validate and handle
missing/invalid definitions safely. planned `:set theme` opens common theme picker,
live previews on selection, Enter commits and persists, Esc restores previous
theme. Default and custom themes work in all three profiles.

---

# 19. Installation, distribution and updates

Target OS/architectures: Linux x86_64/ARM64, Windows x86_64/ARM64, macOS
Intel and Apple Silicon. Develop and first test Linux x86_64; then verify other
targets. Do not label cross-compiled executables as runtime-tested.

## 19.1 Packaging

For the Linux daily-use development checkpoint, provide the optional
user-local `ed` launcher linked to the checkout's current release binary.
Rebuilding at the same path updates subsequent invocations without an
additional copy/install. Do not overwrite an existing unrelated user
command or modify system files, shell startup files, or EDITOR implicitly.
This development convenience is not the final distribution installer.

Approved two-system development checkpoint: keep a checkout on each native
builder and use one explicit just sync to pull, test, build and refresh the
user-local installation. From a console launch TUI by default; the
application menu/Start menu shortcut explicitly launches GUI without
allocating an extra console window. On Windows the development checkpoint
uses two native subsystem entry points (`edutor.exe`, `edutor-gui.exe`)
sharing one implementation and configuration; no extra launcher process.
Installed settings and documents survive repeated installation. Native
debug/testing packages also include RELEASE.txt, README and applicable license notices
for the existing mygit distribution protocol, with a reusable installer
that can remove only the installed program and launcher. This interim
format does not claim the final exact three-file layout below, and neither
the final data-removing uninstaller nor an in-editor self-updater is
implemented by this checkpoint. The final Windows three-file target below
remains to be reconciled with the two native subsystem binaries before
claiming the final package layout.

Final distribution archives target exactly three top-level files:

```text
Linux/macOS:
edutor
INSTALL.sh
UNINSTALL.sh

Windows:
edutor.exe
INSTALL.ps1
UNINSTALL.ps1
```

Use executable with embedded or otherwise safely installed resources sufficient
for normal operation offline: embedded defaults, three keymaps, six themes,
verified base grammars, initial dictionaries and the interactive tutorial. Verify feasible bundling and
required license/notice delivery before claiming exact three-file packaging.
Prefer embedding notices/resources in executable or installation script rather
than requiring additional archive entries. The binary can run directly without
installation. If technical/licensing constraints prevent this layout, report
and resolve explicitly rather than silently change it.

Install at user scope without administrator privileges by default:
- install executable/resources in appropriate user-local directories;
- add only intended path entry to PATH;
- create configuration directory and full commented config.toml template
  without overwriting users' existing settings;
- provide application-menu launcher/shortcut that opens the GUI explicitly;
  normal interactive terminal invocation selects TUI (approved two-system
  checkpoint);
- no requirement for installed Rust, Python, Git, LSP or optional system
  dictionaries to run editor.

Uninstaller is **complete** as in Flow Edu:
- remove installed program directory and editor-specific configuration/data
  directory;
- remove only editor-specific PATH entry and only EDITOR variable if it
  actually points to this editor; preserve unrelated PATH/EDITOR values;
- remove application shortcuts created by installer;
- preserve downloaded archives, unpacked installer files, documents/projects,
  repositories and independently installed tools.
- Validate designated paths and avoid deleting unrelated files or symlink
  targets. The uninstall behavior must clearly identify removal of editor
  config/data, not delete user project files.

## 19.2 Version and updates

`:version` displays current release/build. `:update` checks for new
release on request and offers explicit update confirmation. No mandatory
background updates, no unapproved downloads/installations. Verify package
integrity, preserve user config, themes, dictionaries; update generated TOML
documentation without overwriting active settings. Restore previous program if
update installation fails. Test update and uninstall on each platform.

Public GitHub repository and GitHub Releases. Proposed MIT license for the
original code, final selection after checking dependency/resource licenses;
the licenses of third-party resources remain applicable.

---

# 20. Development workflow, testing and quality

**Release quality has priority over feature count and development speed.**
A smaller, reliable checkpoint is preferable to a larger one with unreliable
behavior. The user evaluates ergonomics and actual usefulness, not routine
functional correctness on behalf of the development process.

## 20.1 Ownership and working process

User maintains the authoritative local Git repository and connected public
GitHub repository (using gh as desired), named `edutor`:
`https://github.com/python-edu/edutor`.

Initial rapid development loop (mandatory):
1. Before every implementation checkpoint or change, read the current
   REQUIREMENTS.md in full. Treat it as authoritative; check the proposed
   scope and all affected requirements, and record new approved decisions.
   If a proposed change conflicts with a previous requirement, risks undoing
   a recently approved behavior, or has an ambiguous consequence, report the
   conflict and consequence to the user before changing that behavior. Obtain
   clarification for conflicting decisions; do not silently make additional
   changes or invent alternate bindings.
2. Work from the current authoritative source snapshot/version. Implement
   each shared operation independently of shortcuts. Specify exact input,
   selection range, cursor position, output text and undo before coding;
   verify the shared operation first, then its EduSel binding and complete
   real-editor regression. Only after EduSel passes may the operation be
   exposed through Classic (then Vim as applicable), using the identical
   shared mechanism. Do not expand a different profile in parallel with
   an unverified operation.
3. Build, run and test in the assistant environment before asking the user
   to run anything. The user evaluates ergonomics, not routine correctness.
4. Deliver the tested binary archive and source-update archive together at
   every release. Include exact extraction commands from ~/Pobrane, test
   launch commands, and Git add/commit/push commands in the same response.
   Source archive paths are relative to the repository root.
5. Reuse the single user-side test directory ~/edutor-test for every release.
   Close the previous editor instance before overwriting its binary and test
   files; do not create version-numbered test directories.
6. User applies the source update in ~/edutor, reviews status, commits and
   pushes. Indicate the required source base and disclose exactly which
   tests ran, what failed or remains untested.

Never claim a build or platform runtime test that has not actually been run.
When necessary download is inaccessible, provide exact link or explain
blocker. No silent broad rewrites outside agreed scope.

When code stabilizes and build frequency decreases, add GitHub Actions for
full multi-platform builds, tests and packaging. Continue local verification
of changes; CI complements, not replaces, local testing. User controls
commits/pushes. Release checked packages via GitHub when appropriate.

## 20.2 Testing policy and release gate (mandatory)

- Q01. Highest practical quality of architecture, code, algorithms, data
  integrity, responsiveness and interactions takes precedence over delivering
  additional features. Keep the implementation minimal, readable, documented
  and modular. Avoid shortcuts, hidden workarounds and duplicated logic.
- Q02. Distinguish specification, internal implementation, tested functionality
  and released user-visible functionality. Expose a feature only after its
  supported behavior passes its acceptance and regression tests. Incomplete
  implementations may remain internal; do not advertise or activate them as
  working commands. Withhold premature behavior from keymaps, help and palettes
  until correct rather than ship a misleading partial implementation.
- Q03. Test at three levels: shared operation semantics and edge cases, profile
  bindings and collisions, and end-to-end execution of the actual release
  binary (including real terminal-protocol input, visible UI state, cursor
  and mode changes, and saved file bytes). Check supported shortcuts against
  the actual binding catalog; merely testing a function is not sufficient.
- Q03a. Test complete UI workflows, not only whether a shortcut resolves
  to a command. In F1, the palette and future comparable menus,
  verify opening, source of entry, live filtering and no-match behavior,
  ranking/grouping, column arrangement, selected row and matching highlights,
  forward/reverse cycling, scrolling, focus, typed shortcuts/counts and
  arguments, execution/confirmation and cancellation. Check what remains
  visible, which buffer/mode/cursor/selection is active and the exact document
  contents after the whole sequence. Exercise intentional destructive
  choices with dirty documents; a search or repeat event alone must not
  discard changes. Check equivalent workflows in all three profiles and
  after a keymap change. Unit tests for command dispatch are necessary but
  do not replace end-to-end UI acceptance or a real user's ergonomic review.
- Q04. Every reported defect must gain a reproducible regression test before
  delivery, including negative cases when relevant. Exercise both supported
  extended and legacy keyboard encodings, press/repeat/release, and
  modifier/prefix combinations. Test multiple buffers from launch by default;
  keep separate entry-point tests for single-file and empty documents.
- Q05. A release must pass formatting, compile checks, strict Clippy, unit and
  integration tests, the relevant end-to-end regression suite and release
  build. Run large-file regressions after changes that can affect responsiveness
  or data integrity. Verify the actual packaged source and binary, not just
  the working tree. A failure blocks delivery until resolved or the affected
  feature is explicitly withdrawn. Never weaken a valid test to conceal a bug.
- Q06. State the tested OS, terminal/protocol, supported subset and remaining
  limitations accurately. A PTY sending Kitty protocol bytes verifies decoding
  and behavior but does not prove a specific graphical terminal, OS, keyboard
  layout or key interception works. Where input cannot reach the application,
  provide a reliable alternative through the palette/menu; do not claim that
  inaccessible physical keys work. Keep platform validation explicitly open.
- Q07. User reviews real usage and ergonomics; routine correctness checks are
  the developer's responsibility. Continue improving test coverage and test
  quality before expanding the released feature set.

Use standard Rust tooling: cargo fmt, cargo check, cargo clippy, cargo test.
Unit tests separate from UI where possible, integration tests for shared
commands/profile dispatch, terminal-level manual/automated smoke tests as
appropriate. Each fixed regression gains a focused test. Keep failures visible;
do not weaken tests to make bad behavior pass. Test small and large inputs.

Important acceptance cases:
- text storage edits, boundaries, LF/CRLF, Unicode graphemes/width and tab;
- repeat x/X and count selection over lines, empty line, last line; repeated
  w/b/e and W/B/E in EduSel, Vim word-start/end; include the literal
  gl Esc b b d, ww d, ee d, 10gg regressions with exact expected saved bytes;
  precise displayed cursor
  and saved bytes (including LF/CRLF, trailing whitespace, gl followed by d);
- Classic direct Ctrl+k, directional whole-line selection repeats, counted
  word and line selection with shared exact byte ranges, absolute vs relative line
  navigation, Ctrl+n/p buffer cycle; Ctrl/Shift arrows and keypad equivalence;
- f/F/t/T active grapheme endpoints, reverse selections, single vs counted j/k;
- selecting h/l and counts/repeats/reversal, pure j/k and ordinary arrows, whole-line gg/ge vs Ngg, gb/gf return to exact positions including column, basic inside/around objects, remapping through edits and external reload, Esc/i/a/c/d/D semantics;
- multi-cursor, rectangular selections, mouse coordinate mapping, overlap,
  one undo for multi-edit and search/c/replace;
- numpad counts, Ctrl+prefix choices, Kitty detection, legacy fallback and
  actual terminal/key layouts (particularly Windows and AltGr);
- tutorial opens offline as editable text; each profile is to open its own
  tutorial when all three are implemented;
  the adapted EduSel lesson routes work through normal editing commands;
  the remaining upstream lessons are clearly identified as unreviewed;
- common command catalog and full feature availability in three profiles;
  one canonical binding, no conflicts, accurate generated help, hints off/on;
- completion with no LSP, with multiple LSPs, stale responses, source rank,
  exact/prefix/substring, no matches, cyclic Tab/Shift+Tab, indentation priority,
  parentheses deduplication;
- correct Enter and o/O indentation for Python and TOML, independent of LSP;
- launch Edutor directly and via real Git commit and IPython %ed; compare
  effective editing behavior and settings for equivalent file types, including
  indentation, Tab, line numbers, keyboard/mouse and configured profile;
- centered F1 overlay with background visible, query, scroll, resize, Esc and
  unchanged cursor/selection/viewport;
- external file reload, external modification conflict, atomic replace/remove,
  safe save-as and unsaved change protection;
- :w Enter vs :w Tab, direct filename, overwrite and save failure scenarios;
- natural file sorting 1/01 before 02, file before dir, shallow before deep,
  no fuzzy/stale results, fast typing, scroll selected entry into view;
- buffer/split cycles, split identity, :only preserves all modified documents;
- search within frozen selection, multiple ranges, all open buffers matching,
  active-buffer n/N/s, remembered last query, literal punctuation, regex errors;
- multiline system/internal clipboard and history, bounded memory/pinning;
- CSV real separators, quoted fields, virtual padding, alignment in huge files,
  custom separator conversion (#, &, @, etc.), raw/visual toggle;
- Markdown align and list continuation, no rendered preview;
- separate local spelling and completion, gutter-only diagnostics, auto popup
  dismissed by Esc;
- configuration comments preserved, new options updated, malformed TOML
  retains last valid state, hot reload, user themes and reset;
- file size benchmarks, cancellation, latency/memory profiling;
- installer and uninstaller safe user-scope behavior and updates;
- Git only four explicit read-only operations; no status/background decoration.

Maintain two substantial complementary startup fixtures editor-test.md and
editor-test.py (runnable), with varied lengths, paragraphs, words, punctuation,
indentation, Unicode and explicit trailing-space cases. Maintain additional
manual fixtures in examples/ such as a substantial **runnable**
example.py, diagnostics.py with intentional warnings and spelling errors,
syntax_error.py intentionally broken, data.csv, data.tsv, notes.md, unicode.txt
and settings.toml. Include realistic language constructs, mixed severity,
long lines and custom separators. Clearly distinguish runnable from negative
fixtures. Generate very large benchmark inputs instead of distributing massive
fixtures in source repo.

## 20.3 Documentation

| File | Purpose |
|---|---|
| README.md | Short project introduction and installation |
| REQUIREMENTS.md | This authoritative evolving specification |
| ARCHITECTURE.md | Actual module responsibilities, boundaries, design decisions and interfaces |
| PROJECT_STATUS.md | Implemented, tested, pending functionality, known issues and next tasks |
| BUILD.md | Reproducible build and test workflow, distribution |
| CHANGELOG.md | Version history |

Generate profile keymaps/help from command catalog and TOML rather than
maintaining duplicate manually edited tables. Document significant test results
and implementation limitations in PROJECT_STATUS.md. Maintain these files as
part of each relevant change. The specification remains distinct from status.

## 20.4 Suggested implementation sequence

This is dependency order, not a frozen release timetable. Keep each increment
small and testable:
1. Architectural skeleton, shared configuration/command contracts, text model,
   positions, transactions and essential tests. Prototype on large file inputs
   early so storage/layout design remains viable.
2. TUI foundation and normalized input, single-document editing, independent
   selection model, Classic and EduSel core behavior; validate Vim semantics
   against same shared operations.
3. Document lifecycle, safe I/O, monitor, undo, views/buffers/splits and picker.
4. Shared lists, command catalog, generated hints/help and config editing.
5. Text search/selection, clipboard/history, minimal transforms and completion
   using local providers.
6. Language resources, syntax, indentation, LSP/diagnostics and formatting.
7. CSV/Markdown behaviors, dictionary/spellcheck, integrated terminal,
   minimal read-only Git; ensure early CSV layout/large-file proofs from step 1.
8. Complete keymap audit, appearance, built-in resources, cross-platform
   installer/uninstaller, updates and CI release packaging.

Some architectural concerns (large files, portability, Unicode, unified
transactions, licensing, testability) must be addressed from the beginning,
not held until their feature is visible in the UI.

---

# 21. Outstanding design and verification items

The document consolidates user-approved decisions and assistant proposals that
were not explicitly rejected. The following must be resolved as part of design
or implementation; do not treat them as silently settled defaults:

- Final license after resource audit and exact GitHub repository owner/URL.
  The project and executable name is Edutor / `edutor`.
- Final context-sensitive, generated **one-binding-per-operation** map across
  all three profiles. Especially Classic WORD/word ends, terminal portability,
  Vim feature extensions, simplified multiple-cursor prefix, and bindings
  for diagnostics, LSP, spelling, Git, CSV and remaining secondary actions.
- Exact modal selection endpoints, reverse/mixed line selection and counts,
  linewise paste/multi-range paste behavior, preserving familiar Vim conventions
  without adding excluded named registers. Prove these by explicit tests.
- Exact Flow Edu diagnostic glyphs: previous discussion established reuse of
  symbols, but did not recover their full mapping in this conversation.
- Concrete Rust library choices, text storage and indexing algorithms, precise
  position types, async execution strategy, data structure limits, measured
  performance targets and grammar/query compatibility.
- Audit original sources and redistribution rights for all 50 language/format
  targets and initial dictionary resources; handle Polish morphology and quality.
- Verify packaging feasibility (resources and notices in three-file archives),
  launcher, PATH modification, uninstall safety and recovery on every OS/arch.
- Review proposed non-critical defaults (some indentation/ruler values,
  history limits, first-launch profile, timing and overlay size) in actual
  UX tests. Optional file tree is not a committed initial requirement.

Any future change in requirements should be recorded here explicitly, and
implemented through the shared mechanisms whenever possible.


---

## Clarifications after interactive checkpoint 0.0.7

- Help and prefix-hint menus must use readable, consistently aligned shortcut
  and description columns; group headings are separated visually. Narrow
  windows may wrap rather than overlap descriptions.
- Edu Dark should use the already approved Flow Edu color values for the same
  UI roles, with Edutor's own rendering and future independent TOML theme
  definition. External caller environment must not silently change the theme.
- From the first multi-buffer milestone, perform ordinary interactive and
  large-file tests with at least two open buffers. Test the single-file and
  empty-start entry points separately, especially when called by Git/IPython.

---

## Clarifications after interactive checkpoint 0.0.8

- Active buffer name uses Flow Edu's muted olive-gray foreground #A9AA92;
  inactive names retain #95839B. No bold or extra background highlighting.
- Help section headings should be distinct but subdued, in a muted
  olive-gray, initially #A1A38B; do not reuse warning yellow.
- Save As has one canonical Classic shortcut Ctrl+Shift+S; remove F2.
  Ctrl+: opens the Classic palette where the terminal can report it; a
  clearly documented portable palette access remains available. Do not
  pretend that a terminal can distinguish a combination it never sends.
- The full file picker remains a requirement. A temporary text path input
  must not be presented as the final browsable picker.

---

## Clarifications after interactive checkpoint 0.0.10

- Help descriptions must be short, imperative, unambiguous and reflect actual
  profile behavior (e.g. Go to document end, Select to line end). Classic
  displays palette commands as such, without suggesting a modal colon key.
- Save As uses the existing w filename command; do not add saveas aliases
  or duplicate command entries. The old F3 palette fallback was rejected
  and removed after checkpoint 0.0.17. The contextual w Tab completion was
  refined after checkpoint 0.0.14.
- Classic Ctrl+n/p cycles buffers; Ctrl+Shift+n creates a document. Scoped
  terminal cooperation may be required for shifted shortcuts.
- Every release must pass regression tests for the reported issues, including
  real command dispatch and exact persisted contents. Never substitute manual
  trial by the user for developer-side testing. Deliver only working operations.

---

## Clarifications after interactive checkpoint 0.0.11

- Correct the prior mistaken equivalence of w and e. Use accepted examples
  as test oracles, not the implementation's current behavior.
- Work in strict order: shared function and its tests, EduSel interaction
  and end-to-end semantic tests, then Classic bindings and tests, then Vim.
- Avoid dependence on dedicated Home/End/Page keys for essential navigation.
  Ctrl+Up/Down is document start/end, not paragraph navigation. The
  Classic line-navigation subgroup is Ctrl+e (h/l/s; the uppercase variants
  were superseded in the next checkpoint). Keep
  direct count then Ctrl+g and explain its absolute meaning in help.
- Use 10gg for absolute line 10 in EduSel; the full gg sequence consumes
  the count, never the first g alone.

---

## Clarifications after interactive checkpoint 0.0.12

- Status fields, mode-name colors, shared save palette and Save As input,
  mnemonic decisions, repeated till selection and Classic Ctrl+e selection
  semantics are normative as specified above. The status foreground is a
  theme role; no mode-specific status background.
- Check every save-related operation for exact saved bytes, no unintended
  quit, cancellation and errors, including clean named files, new names
  and multiple dirty documents. Use the same dialogs and operations in all
  profiles. Verify Ctrl+: from open F1 with enhanced terminal events and
  the scoped bare-colon fallback. Normal Classic document typing is unchanged.
- The complete working-directory picker and additional save operations
  remain separate planned features; do not pretend a path input is a picker.

---

## Clarifications after interactive checkpoint 0.0.13

- The status bar uses spacing instead of vertical separators; only the modal
  mode text is colored, with slightly increased contrast (superseded for
  the numeric column accent and clock by §9.1).
- Command palette opens empty, uses common contiguous exact/prefix/substring
  matching with an unchanged full catalog, fixed command/description columns
  and cyclic Tab navigation; argument values retain contextual completion.
  Save As uses an explicit separating space or direct w Tab; the common
  argument-state rules of §5.3 and §10.3 supersede the separate Save As dialog. Force-close
  commands q! and qa! deliberately discard; never execute them based only
  on a search query. F1 starts with palette then profile switching.
- EduSel NORMAL has no duplicate Ctrl-arrow or Shift-vertical-arrow
  shortcuts. Classic's Ctrl-horizontal and Shift-vertical arrows share the
  EduSel word and line operations. A numeric count followed by an arrow
  selects that number of words/lines. Ctrl+n/p remains buffer switching.
  Ctrl+l is removed to avoid a second canonical line-selection shortcut.
- A simple user-facing rebind workflow using validated TOML is required,
  including conflict reporting and replacement rather than duplication.


## Clarifications after interactive checkpoint 0.0.14

- Keep one palette for all profiles, with the same empty field when invoked
  directly or from F1. When a command accepts arguments, Space or Tab switches
  the palette to argument entry, putting the command after Command in an
  accent foreground (e.g. Command w:) and clearing the field. The field
  contains only argument text or the selected completion. Do not use a
  separate Save As popup.
- w Enter is immediate save, w Space/Tab is path argument entry, wq Enter
  saves/closes and wqa Enter saves/quits. File completion supports natural
  ordered contiguous matches, cyclic Tab, relative/absolute paths, home
  abbreviation, directory traversal, editable completion and direct new
  names. Use the same provider for open and save. Preserve existing
  overwrite and unsaved-data protection.
- Use the common argument handling for all commands with parameters, not
  ad hoc per-command rules. The suggestion delay in that checkpoint was
  superseded by the immediate intentional-menu filtering rule in §5.3.
- Status layout and comment foreground are as specified in §9.1. Tests verify
  the actual visual caret location rather than requiring technical byte
  offsets in the status bar.

---

## Clarifications after interactive checkpoint 0.0.15

- Compact F1 order, paired keys, :shortcuts and explicit shortcut
  selection/execution follow §5.3 in every profile. Description-only matching
  was superseded by shortcut-first matching after checkpoint 0.0.18.
- Enter opens a selected directory. Tab remains cyclic on its current level.
  The same shared path UI is used by open and save.
- Intentional window results update on each edit with no deliberate delay;
  automatic modifier/prefix hints retain the 250 ms default. Measure
  input-to-visible-result latency of actual binary filtering (including
  insertion/deletion and stale-result checks) with a reproducible PTY test.
- Keep checkpoints small enough for focused ergonomic review, without
  reducing developer-side regression coverage.

---

## Clarifications after interactive checkpoint 0.0.16

- Search highlights, semantic family ordering within one match rank and
  beginner-oriented help descriptions are specified in §5.3. Selected-row
  color and highlight visibility were refined after checkpoint 0.0.17. Apply
  the same metadata and styling to all three profiles and
  existing searchable help, palette and path completion windows.
- Do not change actual editing behavior, bindings or query rank merely to
  improve help presentation. Test family adjacency on broad queries,
  independent exact matches, ordinary Quit ranking, live highlights after
  input and deletion, Tab cycling, and RGB output in the release binary.


---

## Clarifications after interactive checkpoint 0.0.17

- No extra F3 palette shortcut. Keep one direct binding (Classic Ctrl+:,
  EduSel/Vim :) and the existing F1 entry. Do not invent additional bindings.
- Select the entire result row using a brighter theme foreground, without
  changing its background. Search match highlighting stops during explicit
  selection; a blank line separates the footer from the content.
- Counted help shortcuts use their actual registered operation and the
  existing profile-specific count dispatcher. Test count-only, full
  counted shortcut, opposite direction, invalid input and exact caret
  positions. Prefix grouping is driven by the leading action word of
  descriptions, within the unchanged match ranks and semantic variant order.

---

## Clarifications after interactive checkpoint 0.0.18

- Confirmation mnemonics have a separate muted warm-red foreground.
- Main Help, palette and future intentional command menus are key-first
  both on opening and during live filtering. Only explicit entry into a
  filtered group changes to description-first; returning to Search restores
  the main layout. The explicitly opened full :shortcuts list stays
  description-first. Exact typed palette commands retain the existing
  command-family and argument-entry fast paths.
- Search actual exact/prefix shortcuts first, then descriptions; paired
  actions retain distinct case-sensitive execution. Canonical descriptions
  are shared between binding hints/help and palette where they describe the
  same action; secondary action groups improve discoverability without extra
  bindings or duplicate results.
- The conflict-reporting rule in §20.1 is mandatory before altering previously
  agreed behavior.

### Shared file picker interaction

All file picker entry points (including future Helix and Flow-style entry points)
reuse the same navigation, matching, marking and opening mechanisms across
Classic, EduSel and Vim, in TUI and GUI. Tab and arrows move focus; Space toggles
a file in result-navigation mode; Shift+arrows extend a range. Enter opens marked
files, or the focused file if none are marked. Mouse behavior is unchanged.
Focus and marking are separate visual roles; marked filenames use a muted warm
foreground from the theme, without checkbox prefixes.

---

## Clarification: read-only Help (2026-12-21)

The user's request supersedes every earlier Help-specific rule permitting
selection, replay of shortcuts/counts, Ctrl commands, F4 profile switching,
colon/palette fallback, tutorial opening, or transition to :shortcuts from
within F1, including the historical checkpoint notes above. Those entries
are now informational references only. F1 is the sole Help entry point;
it is shortcut-first at all times. The initial familiar quick reference
is followed by the remaining catalog in one scrollable list. Filtering
separates all exact and prefix shortcut matches before the existing
description ranks; no paired unrelated rows in filtered results. No actions
or other windows may be triggered from Help. All command-palette,
argument-entry, keymap and picker execution rules remain unchanged.
If a terminal does not report Classic Ctrl+:, use a supported terminal,
GUI or an explicit keymap override; the former F1 fallback has intentionally
been removed, with no new default shortcut.

### Clarification: Help entry and command names

Remove :shortcuts entirely, including catalog, dispatch, completion, and Help.
F1 alone opens Help; the command palette is an executable command list, not
another shortcut browser. A command name like w is not a physical shortcut:
the invocation :w Enter consists of opening the palette, entering the name,
and executing it. Help may document these established efficient invocations,
especially in a profile with no direct key binding for the operation; this
documentation does not offer a second execution route. Preserve the existing
canonical direct bindings and cross-profile command names for now. Shared
operations and argument handling remain single implementations; do not add
redundant names or additional direct bindings for the same purpose.


### Clarification: stable searchable Help list

This supersedes earlier F1-only rules that hid nonmatching rows, paired
quick-reference rows with different filtered row counts, or documented
every technical fallback. The F1 window is one fixed-size passive list:
search promotes shortcut/description matches, with all other rows in their
original order. Uppercase shortcut query letters prioritize literal case,
then the other case before description matches; lowercase accepts either case.
Word beginnings are stronger than inside-word hits, and the latter rank by
match position. Colon searches the effective palette key; colon-prefixed
description searches cover the whole catalog; goto and go to find the same
references. An invalid suffix retains the longest matching prefix, indicated
in the footer. The complete input remains editable. Read-only focus follows
navigation and never dispatches anything. The command-name list now
shares this full-list presentation, ranking and focus model with Help.
Only the executable palette accepts exact command invocation or deliberate
focused-row execution. Argument completion remains contextual and filtered.
See COMMAND_CATALOG.md for the initial executable command scope and review
groups. Do not make Help a second executable command menu.


### Palette scope and settings checkpoint (2026-12-21)

Review EduSel first, then adapt Classic and Vim using the same operation
catalog. The named palette initially has 14 names (15 usage rows); F1
remains a read-only reference of effective shortcuts and selected basic
commands. No new keybindings are introduced in this checkpoint. The removal
of text editing names is deliberate even when a direct binding is not yet
available in another profile. Do not delete the underlying shared operations.
Go to line via Classic Ctrl+g retains the common argument field.

The settings entry replaces standalone hints and profile commands and the
earlier proposed config command. It shows live values and applies validated
changes for this run; persistence and additional settings are not implemented
yet. F4 still cycles the profile. See COMMAND_CATALOG.md for the present
command list and the remaining binding gaps.

### Failed UTF-8 preparation

When stable UTF-8 preparation rejects an otherwise readable source, the
shared GUI/TUI buffer must permit bounded read-only browsing, keyboard/mouse
selection and copying of displayed text. Do not silently guess a charset,
transcode, or overwrite the source. Never replay pending edits into the
lossy preview. Navigation-only pending input is not a modification; if
editing input was accepted, preserve it for explicit separate recovery.
Whole-file selection and exact distant line jumps need stable coordinates
and are unavailable in this fallback.
