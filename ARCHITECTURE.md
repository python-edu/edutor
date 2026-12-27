# Edutor architecture

Status: initial design proposal, following REQUIREMENTS.md.

Edutor (executable: `edutor`; Windows: `edutor.exe`) is an independent Rust
text editor with equivalent TUI and GUI frontends and three interaction profiles: Classic, EduSel and
Vim. This document proposes how to implement the agreed requirements. It does
not describe already implemented capabilities or verified performance.

The purpose of the architecture is to keep the code small and readable while
making new functions, language integrations and profiles local changes rather
than rewrites of existing components.

---

# 1. Decisions and constraints

| Decision | Rationale |
|---|---|
| One native Rust application | Avoid separate processes, plugin runtimes and unnecessary crates |
| Library target plus thin entry points | Core and application modules can be tested without initializing a terminal; Windows has console and GUI subsystem executables with shared startup logic |
| One document model and transaction engine | All profiles, mouse, formatting, LSP and CSV use the same edits |
| Independent view state | Splits and presentation must not duplicate or mutate document text |
| One command registry and input interpreter | Generate help and menus directly from operational metadata |
| One settings registry | Generate validated TOML templates and config UI from the same definitions |
| One list/filter/sort mechanism | Reuse for pickers, completion, clipboard history and menus |
| UI owns presentation, not edit logic | Both frontends share editor behavior without rewriting core |
| Services work on snapshots and return revision-tagged results | Slow or obsolete work cannot corrupt live document state |
| Large-file support designed from first increment | Prevent a small-file-only data model that later needs replacing |
| Offline, optional external tools | Normal editing depends neither on LSP nor Git |
| No runtime plugin system initially | Extensibility through small Rust modules and declarative resources |
| Platform-specific code isolated | Linux, Windows and macOS share behavior whenever possible |

The codebase does not incorporate the source of other editors. Independent,
appropriately licensed dependencies are allowed. Do not copy external editor
queries, themes or keymaps as implementation shortcuts.

Avoid broad, generic frameworks, service locators, event buses and dynamic
dispatch everywhere. Start with concrete Rust types, enums, functions and
ordinary module boundaries. Introduce a trait only when it represents a
genuinely useful substitution boundary, such as a completion provider or
text-access backend.

---

# 2. Source organization

One Cargo package with a library and the normal binary target. Windows
additionally builds a native desktop subsystem entry using the same GUI,
TUI and startup modules; it is not a separate running launcher. The following is the intended *growth* layout. Do not create empty
modules or files simply to match the diagram.

```text
edutor/
├── Cargo.toml
├── Cargo.lock
├── README.md
├── REQUIREMENTS.md
├── ARCHITECTURE.md
├── PROJECT_STATUS.md
├── BUILD.md
├── CHANGELOG.md
├── src/
│   ├── main.rs          # CLI, startup, shutdown
│   ├── lib.rs           # module roots
│   ├── app/             # application state and coordination
│   ├── text/            # storage, text access, position and line indexing
│   ├── document/        # documents, ranges, transactions, history
│   ├── view/            # view state, layouts, display-coordinate mapping
│   ├── commands/       # command catalog, dispatch and metadata
│   ├── input/           # normalized events, key sequences, profiles
│   ├── config/          # typed settings, TOML and resource definitions
│   ├── ui/              # TUI, terminal event adapter, overlays and widgets
│   ├── files/           # open, save, monitoring, index
│   ├── filter/          # common matching, natural sorting
│   ├── search/
│   ├── completion/
│   ├── syntax/
│   ├── lsp/
│   ├── diagnostics/
│   ├── language/        # language definitions, indentation, formatting
│   ├── dictionary/
│   ├── spelling/
│   ├── clipboard/
│   ├── csv/
│   ├── terminal/
│   ├── git/
│   └── platform/
├── runtime/
│   ├── keymaps/
│   ├── languages/
│   ├── themes/
│   ├── queries/
│   ├── dictionaries/
│   └── tutorial/
├── examples/
├── tests/
├── benches/
├── installers/          # future packaging
└── .github/workflows/  # future CI builds
```

Files and submodules may be added when their responsibility becomes substantial.
Keep related code together. For example, a very small Git output provider need
not become a hierarchy of unrelated files. Runtime assets are bundled into
the executable or otherwise packaged under the agreed distribution policy.

---

# 3. Dependency direction

The main flow of control is:

```text
physical input
    |
    v
platform/TUI event adapter
    |
    v
normalized input -> profile/key sequence interpreter
    |
    v
command invocation
    |
    v
application coordinator
    |
    +----> document / selection / transaction engine
    |
    +----> files, search, completion, language services, tools
    |
    v
view state + derived presentation
    |
    v
TUI renderer
```

The diagram is a runtime flow, not a chain of imports. The dependency rules are:

- Text storage imports no application, rendering, keymap or service code.
- Editing operations depend on text access, positions and transactions, not
  physical keys, UI widgets or terminal APIs.
- View layout reads document text and settings. Presentation never writes
  source text.
- Services use document snapshots and explicit requests, not mutable global
  application state. They publish typed results through the coordinator.
- Commands dispatch to applicable operations and services. Input interpreters
  do not implement document editing themselves.
- TUI renders state and forwards user intent; app state coordinates changes.
- Platform adapters handle OS APIs and live at boundaries.
- Settings definitions are available to relevant modules, but the settings
  registry does not depend on the frontend.
- No circular imports or hidden shared mutable global state. Child implementation
  details are private by default. Share only necessary types at boundaries.

A new syntax grammar should not change text storage. A new keyboard shortcut
should not change a text operation. A new theme should not change selection or
search. Adding a spelling dictionary should not change the completion engine.
These are practical architectural acceptance checks.

---

# 4. Text model and storage

## 4.1 Document ownership

Use stable internal identities for documents and views. File paths alone are
not document identity: an unsaved document has no path and Save As changes
path without replacing its object.

Suggested conceptual types (not final Rust declarations):

| Type | Responsibility |
|---|---|
| DocumentId | Stable document identity during session |
| ViewId | Stable visible view identity |
| Revision | Monotonically increasing logical document version |
| Document | Text buffer, path, language, saved baseline, revision, history |
| TextBuffer | Storage and operations for immutable text reads and edits |
| Selection | Anchor/head logical offsets with direction |
| SelectionSet | Ranges and one primary selection |
| ViewState | DocumentId, selections, preferred column, scroll, display options |
| Layout | Tree of horizontal/vertical split containers and view leaves |

Keep live documents in a central store, owned by the application. Views hold
DocumentId, not a second text buffer. Use ordinary ownership and borrowing,
with IDs at boundaries that otherwise need multiple long-lived references.
Prefer simple maps/arena-like containers before introducing a complex entity
component framework.

## 4.2 Large-file storage: early engineering decision

Do not build the editor against `String` and later attempt to convert it to
an editor that supports multi-gigabyte files.

Two possible implementations qualify for an early experiment:

| Candidate | Strength | Risk to evaluate |
|---|---|---|
| Rope / chunked mutable text | Simpler common editing and range/line operations | Loading a whole file into memory may be unacceptable for huge measurement data |
| File-backed piece table/tree | Unchanged data can remain in file-backed chunks; writes describe changes locally | Index, snapshot, external-mutation and persistence complexity |

The design recommendation is a **chunk-oriented, file-capable text access model**
that can use file-backed pieces or another measured storage representation.
Do not declare a specific library or two production backends until a small
prototype measures real opening, navigation, editing, search and memory costs.
A rope may suffice for many inputs, but success on modest files is not enough.

A simple file-backed piece model, if selected, consists of immutable original
chunks, appended edit chunks and a balanced/indexed sequence of references to
ranges in those chunks. It must support line/range access efficiently; a naive
linear list of thousands of pieces is not an acceptable final assumption.

Important safety constraint: a backing source used by a document snapshot must
remain stable. Do not directly memory-map an externally mutable original file
and assume it remains valid after another process truncates or replaces it.
Evaluate stable file handles, immutable temporary backing/snapshots and bounded
buffering with disk usage accounted for. Mmap alone does not solve ownership
or external-change correctness. Avoid unsafe code unless there is a measured
need and the safety invariants are documented and tested.

The internal text access boundary must expose:
- range and chunk iteration;
- byte and line access and conversions;
- logical range replacement;
- efficient snapshots/revisions or stable read views for background tasks;
- incremental updates to line indexing;
- streaming serialization to a file.

Do not expose a required full-document `String` to other modules. Avoid
requiring a read of all text for rendering one screen or running a search over a
small selection. Never implement a fixed-width line index that assumes lines
are short. Use sufficiently wide offsets and check arithmetic overflow.

### Initial experiment

See [Storage experiment 1](experiments/storage/RESULTS.md). The measured
process RAM difference favors further investigation of file-backed chunks for
large files. The sparse row-overlay prototype is not a general-purpose buffer.
The next experiment must validate arbitrary range edits, newline/index updates,
stable backing data, and snapshots. No final backend choice has been made.


### Second experiment: persistent piece tree

See [Storage experiment 2](experiments/piece-buffer/RESULTS.md). A
dependency-free balanced tree with immutable memory or snapshot-file backing
passed arbitrary replacement, Unicode boundary, line index, and retained
revision tests. It also produced byte-exact results after 1,000 edits to
each of four files, including 30M rows (2,370,000,000 bytes), with 9.75 MiB
peak process RSS at the largest size.

The leading storage design is therefore a persistent piece tree behind the
same text-access boundary for ordinary files and large files. Backing storage
is an internal choice, not a second editing mode. The copied-snapshot prototype
takes 20.458 s to open/index the largest file and requires extra disk space;
do not freeze this opening strategy or integrate the prototype unchanged.
Production backing ownership, concurrent changes, progressive opening or
copy-on-write copies, cache policy, coalescing, long-running edit workloads
and atomic save still need engineering and testing.

### Third experiment: viewport-first opening

See [Storage experiment 3](experiments/progressive-open/RESULTS.md). Separate
interactive reading from sequential copy/index work. The viewport worker
addresses the original file directly by byte anchor, with bounded cached
read-ahead and read-behind; physical line scrolling searches its local
neighborhood, even beyond the background index frontier. A byte jump can
display a nearby real line without claiming an exact line number. Background
work yields between bounded chunks when interactive requests are outstanding.

Use a nonblocking, bounded input queue and coalesce obsolete viewport work.
Preserve accepted relative scroll operations and let an absolute jump supersede
older pending movements. Only publish a frame matching the latest requested
position; while pending, keep the UI responsive and indicate loading. Real
terminal rendering remains a separate module. A prototype frame is raw visible
bytes, not a fully rendered screen or proof of grapheme/cell mapping.

A provisional preview of a live source is not an immutable text revision.
Invalidate preview data when source changes are detected. Do not mix provisional
bytes and durable edits. The experiment copies and indexes in a single
background pass; its source metadata checks are best effort, not a transactional
file-system snapshot. Establish a safe transition into the piece tree, including
an immediate stable snapshot via copy-on-write where supported and a controlled
fallback. Normal editing must become possible as early as safely achievable;
the provisional preview alone is not the final solution.


### Fourth experiment: early local edit transactions

See [Storage experiment 4](experiments/early-edit/RESULTS.md). Native
copy-on-write snapshots are optional; the test filesystem does not support
reflink. The portable approach freezes exact source bytes for a bounded
visible region and uses the ordinary persistent piece tree for local
transactions before the full stable backing is ready. Multiple disjoint
regions, revisiting and chronological undo/redo were exercised. After
preparation, validate source metadata and exact captured original byte
ranges, then adopt pending edits in original-coordinate order without
mutating the original file. Failed preparation or conflicts retain user
text and allow explicit recovery export/reload rather than silent rebasing.
The 2.37 GB workload had its first local edit at 1.942 ms, before any
published copied bytes, and exact full output after handoff.

Keep opening states and backing choice below the shared text/transaction
and viewport interfaces. The proof uses bounded local windows; production
must integrate pending edits with visible coordinates, selection and
chronological history across handoff. Do not treat raw live-source preview
as an immutable revision. Make capture and verification asynchronous at the
UI boundary; a slow or conflicted source cannot justify losing accepted input.
Use independent source/target identities and robust save/reload conflict
handling. Explicit recovery is not crash-durable auto-recovery. Native clone
fast paths, one-pass tree index construction, resource limits and lifetime
management remain implementation work, rather than a new editor mode.


### Production core (0.0.2)

The tested text representation now lives in `src/text/`. Its public boundary
is deliberately small:

| File | Responsibility |
|---|---|
| `mod.rs` | Immutable `TextBuffer` revisions; checked range/line operations; streamed access; batched edits; one-pass snapshot preparation with progress/cancellation |
| `types.rs` | Explicit byte offsets/ranges/positions and logical line indices, edits, typed failures |
| `tree.rs` | Private persistent AVL piece tree, cached byte/LF counts, balanced split/join and chunk visitation |
| `backing.rs` | Private memory/disk backing and ownership of temporary snapshot files |

No other module may depend on the private tree or backing representation.
A cloned revision holds the same immutable backing as long as needed;
deleting or editing the original source after successful capture cannot
change a retained revision. The final reference releases the private disk
file and its directory. On cancellation or ordinary errors the partial
snapshot is also released. The caller must supply a trusted cache directory;
cleanup after process termination and platform-private permissions still need
the document lifecycle. Detect ordinary source changes at capture boundaries
without claiming an atomic filesystem snapshot against arbitrary external
writers.

Offsets are u64 and checked before traversal; ranges are half-open UTF-8 byte
boundaries. Logical lines are LF-delimited, retain actual CRLF bytes, and
include the empty final line after a trailing LF. Byte positions are not
graphemes or terminal cells. Streaming consumers visit valid UTF-8 chunks
without materializing a document. Batched edits use one original coordinate
space, reject overlap/ambiguous starts and return a new revision; normalized
multi-selection and document transaction history remain higher-level work.

The production snapshot function is synchronous by contract and must run on
a preparation worker. It builds the tree during the copy, without a second
full-file read or copy. The progressive viewport and early-edit prototypes
were subsequently integrated into the production file layer in 0.0.5. Do not equate complete snapshot preparation latency
with first-screen latency. Production opening reuses the tested viewport-first and early-edit model
and integrates with document revisions (see section 10).
The [production benchmark](examples/text_storage_results.txt) verifies
complete output after 1,000 batched edits on 100k through 30M rows.


## 4.3 Coordinates

Use distinct types (or explicitly checked boundaries) for:

- UTF-8 byte offsets;
- valid text boundaries;
- grapheme movement;
- logical line/column;
- visual screen column;
- negotiated LSP position encoding.

A canonical internal text range should use half-open offsets
`[start, end)` on valid UTF-8 boundaries. The selection retains direction by
storing its anchor and head; normalized range is derived, not stored as a
second independent fact.

Use an explicit helper for Unicode grapheme boundaries and terminal-cell width.
An editing command defines the range before it is rendered. A block modal
cursor can display a character even when the internal caret is a zero-length
range. Do not make an inclusive visual cursor alter the meaning of range
endpoints.

Use one coordinate-mapping component for soft wrap, tabs, wide characters,
rectangles, CSV alignment and mouse interactions. Virtual screen padding
has no editable text bytes. For clicking a virtual cell, use a well-defined
nearest legal boundary or an explicit field-boundary mapping rather than
manufacturing spaces.

---

# 5. Editing and history

## 5.1 Transactions

All mutation goes through one edit transaction path. A transaction consists
conceptually of old-revision range replacements, selection/state consequences
and a logical grouping policy.

For a proposed operation:
1. Validate document ID, revision, permissions and all offsets.
2. Resolve selection overlaps and compute ordered non-overlapping edits
   against the same source revision.
3. Produce the edit plan, including new text or references to immutable pieces.
4. Commit atomically at the logical-document level; increment revision.
5. Produce a position/change map to remap affected views and caches.
6. Record the inverse/reversible data for undo and notify affected providers.

The implementation must define insertion-side affinity at range boundaries
so anchors/heads remap predictably. Edits applied at multiple locations have
stable ordering; do not corrupt offsets by applying one change and using
unadjusted locations for another.

A formatter or LSP provider returns edits, not direct access to document
mutation. Reject or re-request stale edits (or use an explicitly tested
rebasing method). Search transformations based on incomplete results are not
silently committed as complete replacements.

## 5.2 History

Store reversible transactions or shared immutable data references, not one
full text copy after each keystroke. A group represents a user-visible logical
edit, with pre/post selection state appropriate to the initiating view.

Undo and redo use the same position map and provider notification path as
normal edits. New edits after undo discard the linear redo branch. Saving
establishes the saved baseline without clearing history. Clipboard state is not
part of undo.

For large operations, evaluate disk-backed transaction data or a sensible
bounded history policy. Do not evict existing history or drop an edit silently
without clear policy/feedback. Keep the saved-state comparison independent of
the monotonically increasing analysis revision, since undo may restore exact
saved contents under a newer revision.

### Production document core (0.0.3)

The shared document layer is implemented in `src/document/`. Only the
application owns mutable documents/views; the document never stores a
terminal, keymap, language service, or permanent array of view states.

| File | Responsibility |
|---|---|
| `mod.rs` | `Document`, document/revision identity, transactions, saved baseline, read-only gate and per-document history |
| `selection.rs` | Directional anchor/head, primary selection, UTF-8 validation and deterministic normalization |
| `change.rs` | Ordered original/new ranges, position affinities, forward/inverse maps and grouped map sequences |
| `tests.rs` | Deterministic/randomized selection, transaction, map and history regression tests |

A single transaction is stamped with the exact source document version.
Validate every selection and edit, reject ambiguous edits, and compute the
new immutable revision and selection outcome before changing the document.
Identical replacements are omitted by streamed comparison; they do not
create phantom dirty state or history. Checked offsets still come from the
production text boundary. The owner maps other views through the returned
change sequence; no second text-buffer implementation is introduced.

Selection normalization sorts by byte range, merges actual overlaps, duplicate
carets and carets touching selected text; adjacent nonempty ranges remain
separate. Prefer the primary nonempty member's direction in a merge; otherwise
retain the first nonempty direction. One primary member survives. Nonempty
selection endpoints map outward through replacements; carets use after
affinity. Explicit command outcomes can instead select new text or collapse
each replaced selection to its own replacement end. Adjacent deletions can
produce co-located empty inverse ranges; inverse mapping includes their whole
group according to affinity. Positions inside changed text cannot in general
round-trip. Unchanged positions do retain their relative offsets.

Document/revision IDs are distinct from content state identity. Undo and Redo
increase the analysis revision, but restore stored immutable states, so
returning to a saved state is clean. A save request captures a snapshot and
breaks the typing group; only a successful write calls `mark_saved` with that
snapshot. A stale successfully saved snapshot does not mark newer edits clean.
A separately recreated byte-identical state is not compared by scanning the
whole document. The file layer must serialize save completion; path ownership,
watch/reload and conflict decisions are not implemented here.

Undo/Redo restore the initiating history entry's selections in the active
view and return ordered forward/inverse maps for the other views. EduSel
Normal history commands collapse multiple restored selections (carets
or text ranges) to the primary active endpoint, without changing history
entries or a single restored selection. Both complete and progressive
documents use the same cursor-state rule. A group
token is supplied by the eventual command layer; only contiguous edits from
the same view and selection state can join. Movement, save and command
boundaries break groups; timing policy is deferred. The proposed internal
defaults (not yet a TOML setting) are 1,000 history entries and 1,024
transactions per group. Group splits and entry evictions are observable
results. A strict byte-budget and long-running fragmentation/coalescing remain
open. Undo/Redo use shared roots, not full document copies.

The document layer is synchronous; calls that involve large I/O/CPU work
must be coordinated off the eventual UI thread. Cursor movement at
Unicode-grapheme boundaries, rectangular and visual selection mapping,
command dispatch, clipboard and document opening/early-edit lifecycle are
still future integration tasks. All three profiles will use this same
transaction boundary.


---

# 6. Application and background work

Keep one clear owner of mutable application/editor state. The frontend event
loop coordinates UI, command execution and committing edits. CPU-intensive
work and blocking I/O are delegated to appropriate worker tasks.

Use simple bounded queues/jobs and cancellation tokens where they are needed.
Do not require every command to be async if it is a cheap synchronous edit.

A worker request identifies at least:
- job kind and request generation;
- document/view identity, where applicable;
- document revision or stable snapshot;
- effective scope/settings;
- cancellation state.

A returned message has the matching identity/generation and result. The
coordinator ignores outdated requests or revisions. Input updates cancel or
supersede old completion, search, preview, parsing and file-index filtering
jobs. Apply UI updates incrementally and avoid flooding the event loop.

Bound memory and concurrency:
- cap pending requests and obsolete result accumulation;
- share immutable data across read jobs where practical;
- index large text and folders incrementally;
- publish only necessary visible/summary results;
- cancel costly work promptly where possible;
- distinguish complete and partial search/index results.

For potentially long file writes and transforms, maintain an explicit operation
state and safe commit boundary; no partial destructive edits on cancellation.
CPU-only remains the reference path. Consider SIMD/multithreading/GPU for
specific measured bottlenecks later, not a general-purpose accelerator layer.

---

# 7. Commands, input and profiles

## 7.1 Command catalog

Define command metadata once, in typed Rust data (or an equally simple
declarative registry): stable ID, readable label/description, exactly one
functional subgroup, prerequisites/context, parameter schema if needed, and
implementation dispatch.

The five menu groups are File, Navigate, Edit, Tools and Config. The hierarchy
is shared by profiles. Command definitions are not duplicated by mode.

A keymap binds a sequence of normalized events and a context to a command
invocation. Argument/count handling and modal operators can compose primitive
operations. For example:
- Classic Ctrl+z -> Undo
- Helix2 u -> Undo
- Vim u -> Undo

Vim operator + motion composes an edit range and edit command. Helix2 word
motions create ranges immediately; Classic standard arrow movement and
Shift+movement create the same underlying ranges through its own input grammar.
Do not implement three separate editing engines.

Separate command availability from binding syntax. A command may be accessible
only through menus (no dedicated shortcut). One canonical binding per command
per profile/context. Normalize equivalent numeric keys and accepted chord event
forms without inventing separate operations.

### Production shared command core (0.0.4)

`src/commands/` defines typed operations, stable operation IDs, and a single
execution boundary independent of keyboard events, modal state and rendering.
A movement has an explicit behavior: move without selecting, form a new
directional range starting at the active endpoint, or extend an existing
range. Counts reuse the same operations. A later input interpreter chooses
these behaviors; no operation is duplicated for the three profiles.

Logical motions use checked half-open byte ranges, extended Unicode grapheme
boundaries, physical line ranges, and two word classifications (word runs,
punctuation runs and whitespace; broad words separated by whitespace).
Whole-line selection rounds out and grows in the requested direction;
character search is bounded to the physical line. Failed search leaves the
original selection intact. Insertions and deletions use the existing document
transaction path; for derived deletion ranges, Undo restores the initiating
view's original selections. Counted history operations compose change maps
in execution order for other views.

The private grapheme adapter uses unicode-segmentation with bounded UTF-8
windows and contextual boundary queries rather than allocating the whole
document or inventing a Unicode algorithm. The persistent text backing is
unchanged. Preferred logical grapheme columns are owned by the view's cursor
state and preserved through short physical lines. They are **not** screen
columns: tab expansion, Unicode cell width, CSV padding, wrapped lines and
mouse coordinates belong to the future display mapping system.

The operation IDs are the foundation for the catalog. Full metadata,
key sequence dispatch, mode transitions, clipboard history and generated help
are later steps; no new keyboard shortcuts have been fixed by this increment.

## 7.2 Prefix handling

Use a small explicit key-sequence interpreter, probably a trie or equivalent
prefix lookup, supporting counts and profile state (NORMAL/INSERT and Vim
visual/operator contexts). Validate prefix ambiguity and duplicate bindings on
load. Do not make input interpretation wait for UI rendering.

The command registry + active keymap generates:
- complete F1 hierarchy;
- command palette entries;
- contextual prefix hints;
- human-readable keymap documentation.

Hints show full bindings, are optional, and can render after a configurable
delay. Classic's hold-Ctrl hints require negotiated standalone modifier
events; legacy terminals use explicit prefix/menu access. No assumption that
the OS passes every keyboard combination. Keep diagnostics of received keys.

Input handling order is explicit by focus/context: modal overlay, completion
if active, terminal if focused, profile/editor otherwise, with appropriate
global cancellation/help. Resolve conflicts in tests; do not interpret a key
both as a terminal input and an editor edit.

---

# 8. Configuration and resources

Use typed config values, validation, defaults and descriptions contributed by
each module. Keep a single setting definition per logical setting. Apply
changes at defined boundaries: appearance/layout immediately, keymap after
validation, service settings may trigger a controlled restart.

A settings change may be session/view-local or persistent. Commands such as
:set wrap updates current-view presentation; global language defaults live in TOML.
Theme/profile/hints choices persist as specified. Keep effective-setting merge
order clear (embedded base -> user -> language -> applicable view/document
override), respecting the setting's scope.

Do not overwrite a user config with a freshly serialized entire struct. Use
comment-preserving TOML editing. The same canonical definitions produce the
commented installation template, current menu and validation. When a setting
is customized its active assignment remains next to its standard explanatory
comments. Restore template annotations safely; keep user notes and unknown
content without interpreting invalid options silently. Atomically replace saved
config, validate on reload, preserve last valid snapshot on errors, and avoid
monitoring feedback loops.

List themes and dictionaries by resource identifier and user file. Bundle the
default assets so launch does not depend on external downloads. Apply themes
by semantic roles, validate fallback/inheritance. Record origin/version/license
for grammar libraries and bundled dictionaries separately from user content.

---

# 9. Presentation and reusable UI

View rendering has two responsibilities:
1. build a bounded representation of the visible content and logical-to-visual
   mapping, with scroll and display options;
2. paint cells using semantic styles resolved from the active theme.

Only presentation sees terminal-cell coordinates. The TUI adapter passes
mouse intent to the layout/mapping and command layer. Future GUI can use a
different paint/input adapter; it need not mimic terminal character-cell
constraints.

Maintain common overlay/list state with item identity, filter query, selection,
scroll offset, optional preview, and optional hierarchy. Do not load all
preview contents. Long lists may be virtualized. Use one focus/overlay manager,
not an independent window implementation per feature.

Shared matching and sorting:
- contiguous exact/prefix/substring classifier;
- natural numeric-aware comparator, stable ties;
- ordered context-specific criteria (e.g. file type/depth or provider rank);
- empty result if no match, no dispersed fuzzy matching.

Separate filter predicates, comparator and data/index producers. Completion,
picker, command menu and clipboard can change ordering via their configuration
without changing code in the list widget.

CSV display supplies derived field positions and virtual pads to the view
mapping. Syntax and diagnostic providers supply revision-tagged spans or
line-level findings. None modifies actual text. Render visible lines instead
of a complete formatted document.

---

## 9.1 Tutorial presentation

Embed a plain UTF-8 tutorial resource without interpreting its contents.
The resource began as the original Helix tutor, with provenance and MPL-2.0
license maintained beside it. The introduction and five grouped chapters have been manually adapted for
EduSel: movement/selection, editing, search/editing, multiline editing, then file commands.
The remaining upstream material is explicitly marked as an unadapted reference.
The planned layout is one manually maintained resource per profile, with
EduSel as the reference for equivalent capabilities. Teach only the
profile's own keys, favouring direct bindings over palette commands.
The current loader continues to use the EduSel resource until separate
Classic and Vim lessons are implemented.
Each invocation opens the exact text in a fresh editable scratch document
using the ordinary document/view/Undo mechanisms. Start at offset zero and
retain the current profile. The tutorial flag prevents both save entry
points and excludes the scratch buffer from close/quit save decisions.
Ordinary buffers retain the same safeguards and save-all behaviour.
No lesson-specific rendering or validation is performed. The regular start-screen shortcuts still use the effective keymap.

## 9.2 First interactive terminal frontend (0.0.6)

The binary-level `src/ui/` modules form a replaceable adapter to the
terminal. The library-level text, document and shared commands remain
independent of terminal crates. Responsibilities:

- `input.rs`: provisional Classic key events to shared command IDs; future
  profile/key sequence dispatch belongs here, not in text storage.
- `layout.rs`: bounded visible-row layout, grapheme/cell widths, real-text
  selections, horizontal viewport, mouse position mapping and scroll margin.
- `opening.rs`: provisional viewport, captured complete rows, early command
  journal and transition to the normal document; no terminal events.
- `terminal.rs`: terminal session guard, drawing, event batching and cleanup.
- `mod.rs`: app state, command dispatch, prompts, deferred commands and
  background non-overwriting export.

Crossterm provides terminal mechanics only; layout, editor state, operation
semantics and visual style are Edutor's own. The Unix level-triggered event
source is enabled after a real PTY burst exposed unread input with the
default event source. unicode-width is only used for cell-width measurement.
Neither dependency decides editor commands or document structure.

The opening view shows verified source rows, not an empty blocking wait.
Commands requiring unprepared context are deferred. Captured region bytes
are not replaced with stale source bytes. During handoff, pending commands
are replayed in bounded batches. Export works from a snapshot on a worker;
existing paths are never overwritten. The dirty flag remains true after
export because the original document has not been saved. Snapshot storage
uses the user-local cache or EDUTOR_CACHE_DIR rather than a potentially
RAM-backed temporary directory.

This is a checkpoint, not a finished rendering/interaction subsystem:
single document/view, provisional keymap, no styling language providers,
no visual wrapping, logical grapheme-column vertical movement, bounded
long-line presentation and no final configuration or navigation picker.
Ordinary safe save, external file watching, all profiles, system clipboard
and final display-coordinate rules remain separate work.

---

# 10. Files and document lifecycle

Use shared file service for open/save, picker index and external change
notifications. Canonicalize identities sufficiently to avoid two writable
documents for one file; define behavior for aliases, symlinks, case-insensitive
filesystems and Save As to an already-open target.

- A new unnamed document has no file identity yet.
- Save writes appropriate exact content and line endings using bounded streaming
  and a safe replacement strategy appropriate to the platform.
- Before a destructive overwrite, compare the relevant disk state with the
  last loaded/saved state. File metadata can be a fast indicator, but not a
  guarantee; evaluate robust change detection for ambiguous timestamps and
  replacements.
- External watcher events are hints to re-evaluate state; they are not source
  changes themselves. Coalesce repeated events and recognize own saves.
- Clean buffer: reload. Dirty buffer: report conflict; retain text until
  resolution. Deleted disk file: retain document.
- Preserve identity and history on Save As; old file stays unchanged. Confirm
  overwrite of distinct existing target.
- Closing a view never destroys its document. Closing document checks changes,
  closes its views and releases resources safely.

## 10.1 Production progressive opening (0.0.5)

The new `src/files/` layer uses the existing persistent text, document,
transaction and command APIs. It does not import the private text tree.
Its responsibilities are split into three small modules:

- `mod.rs`: asynchronous opening, bounded request queue, coalescing, latest
  frame mailbox, exact copy progress and prepared snapshot result.
- `viewport.rs`: bounded raw file read-ahead/behind and physical line motions,
  independent of rendering and copy/index logic.
- `pending.rs`: frozen early regions, shared command execution, chronological
  local history, verified handoff and explicit recovery export.

Opening returns without disk I/O or joining workers on the UI-side owner.
The viewport worker opens the source and publishes the first verified frame
before spawning the copy/index worker. Both handles use one checked source
stamp; copying uses the existing one-pass `TextBuffer::snapshot_verified`
path, not another storage implementation. Copy work yields between chunks
when viewport requests are pending. Accepted same-direction relative requests
coalesce, direction reversals remain ordered and a newer jump supersedes
previous motions. A full input queue returns WouldBlock so the caller may
retain/retry rather than drop a movement. Results carry request IDs; an
obsolete frame is never returned as the latest position. Cancellation/Drop
signals the workers and returns immediately. Cleanup happens when workers
finish; system calls already in progress are not forcibly cancelled.

Provisional rows carry original source byte offsets and exact raw bytes;
an absolute jump need not know the logical row index before full indexing.
The current preview uses at most 40 rows, 512 bytes per row, a 256 KiB local
read cache and a 2 MiB scan budget per motion/frame. Very long lines can
produce clipped previews or a reported bounded-scan failure. No Unicode-cell
layout or terminal drawing occurs here.

Early editing freezes contiguous complete rows from a verified frame
belonging to this opening, never clipped previews. Multiple disjoint regions
retain original bytes, immutable local revisions and effective transactions.
Supported local commands use the actual shared `commands::execute` function.
Operations requiring unavailable context or the complete document, including
removing the LF at a non-final region boundary, are rejected explicitly; the eventual UI must retain or defer such input.
Limits are provisional: 64 regions, 64 KiB per original capture, 1 MiB per
edited region, 1,000 individual history actions and 8 MiB of stored inserted
payload (not a strict process-memory cap). One accepted command is one early
Undo step; normal typing-time group policy is not yet applied to early edits.

Handoff validates source identity and all captured original ranges, then
replays the chronological transactions into a normal `Document` using
translated offsets and directional selections. Restore the original redo
position so both Undo and Redo remain available. Map completed raw viewport
anchors and active local cursors through accepted early edits. The owner
must complete/take the newest viewport request, run handoff on a worker and
coordinate queued input while changing state. On failure, the journal remains
intact; recovery writes a length-prefixed explicit file using create-new
rather than overwriting any existing file. Recovery stores originals and
current local text, not all history, and automatic recovery import/review
UI is still pending. The two workers and final handoff perform best-effort
source checks, not transactional OS snapshots; post-opening watch/conflict
handling remains necessary. The source is never modified by opening/editing.

Picker index starts with shallow entries and traverses progressively. Reuse
index rather than rerunning filesystem scan for every character. Limit work
when no search is active, avoid watcher/resource explosion for recursive Home
search, honor filters and avoid cycles.

---

## 10.2 Ordinary file lifecycle (0.0.7)

The isolated file I/O worker adapter (`src/ui/file_io.rs`) consumes the
immutable document snapshot and original verified source stamp. No terminal
event or profile logic is involved. The app serializes saves and marks the
specific saved snapshot, not an arbitrary current text revision. Edits
made while writing remain dirty. Save As rebinds the current document
without rebuilding its edit history or modifying the previous source.

For an existing target, check regular-file status, writable access, sampled
source identity and permissions before streaming and immediately before
replacement. Use a private temporary directory in the same parent; write
and sync exact text bytes, copy ordinary permissions, rename the file, and
verify the published name using the writing handle. For a new name, publish
with a same-filesystem no-clobber hard link. Do not silently fall back to
truncating the target. An unsupported filesystem reports failure. Symlink
and multiple-hard-link overwrite are deliberately refused at this checkpoint.
Ownership, ACLs and extended attributes are not yet fully preserved. On
Unix, directory sync is best effort. Metadata checking is optimistic: a
portable stat-then-rename cannot exclude an arbitrary writer in the final
race window or detect all metadata-preserving writes. Windows/macOS
runtime and advanced filesystem semantics still require verification.

A background check compares the exact last loaded/saved stamp every
500 ms plus work/scheduling time. If clean, prepare the changed disk
revision without replacing the displayed text until success. If local text
is dirty, or becomes dirty during reload, discard the candidate, retain
local edits, and report a persistent conflict. Removal retains the old
buffer and quitting requires Save/Discard/Cancel even without local edits.
A removed name can be restored through explicit Save As with no-clobber
publication. A successful reload preserves document identity and increments its
revision, clamps the old logical selection endpoints and scroll location
to the new document, and resets old Undo/Redo history (future improvement).
Save results invalidate in-flight watcher results; each revision's backing
lifetime remains governed by the unchanged persistent text tree.

F1 now uses the same centered terminal overlay geometry as save and quit
prompts. The document is drawn first; overlays are drawn over only their
content-sized area, keeping the status bar and surrounding document visible.
Help supports filtering and scrolling. Fully shared command-catalog-derived
help, complete file picker, and final key sequences are future checkpoints.

Invocation context is not a settings provider. Git commit messages, IPython
temporary Python files and ordinary launch use one input/command/setting
path. The configuration layer will have the precedence defined in
REQUIREMENTS.md, not caller-specific hidden overrides. Only currently
implemented Classic behavior has been validated through those callers.

---

# 11. Optional providers

Use narrow domain-specific request/result interfaces, not a single general
plugin framework. Initial providers may be regular Rust functions.

| Domain | Input / output boundary |
|---|---|
| Search | Stable readable text + scope/query -> matches, progress |
| Completion | Context (prefix/range, revision, language) -> typed insertion candidates |
| Syntax | Text snapshot/changes + grammar -> structure/highlighting |
| LSP | Standard requests, document sync + config -> capability-tagged results/edits |
| Formatting | Target/range + text/revision -> proposed transaction edits |
| Spellcheck | Text spans, dictionary IDs -> findings/correction suggestions |
| CSV | Text ranges/delimiter -> fields, width information, visual mapping |
| Git | Explicit approved read-only command + cwd -> bounded output stream |
| Clipboard | Shared textual/range payload + optional external OS adapter -> history/paste |
| Terminal | Interactive PTY events <-> screen/scrollback state |

Language parsing and optional LSP are independent. Syntax provider returns domain
information; callers need not import Tree-sitter internals. LSP client owns
transport, server processes, version sync, negotiated position encodings and
routing. Configure server launch command/args and priorities, never invent
automatic discovery of arbitrary unknown executables. Never start overlapping
servers just because they are present. Optional provider failure is isolated.
Do not install LSP executables automatically.

Dictionary resources are shared; spelling correction and completion filtering
are distinct consumers. Git has only the four explicit read-only operations
and no background state. Terminal is separately focused and hosts real shell
processes; it is not an editor command runner.

---

# 12. Candidate dependencies and verification

Dependencies must be chosen by an initial technical test, not by novelty.
Candidate families for evaluation:

| Problem | Candidates to evaluate |
|---|---|
| Terminal input/output | crossterm and possibly a small TUI component library such as ratatui |
| Storage | rope-like/chunked libraries, file-backed piece model prototype |
| Unicode | unicode-segmentation, unicode-width |
| Literal/regex search | regex and simple literal matching |
| TOML | serde/toml, comment-preserving editing with toml_edit |
| Filesystem | notify, ignore or equivalent narrow facilities |
| Analysis | tree-sitter and licensed original grammar resources |
| LSP | lsp-types, JSON serialization and simple standard transport/process logic |
| Background work | standard Rust threads/channels first; dedicated async runtime only if justified |
| Clipboard | arboard or equivalent platform adapter |
| PTY | portable-pty or independently verified platform-compatible facilities |

This is a candidate list, **not an approved lockfile**. No versions or feature
compatibility are asserted here. Check current upstream documentation,
maintenance, portability, licenses, dependency footprint and practical tests
before selection. Prefer safe Rust. Pin chosen versions in Cargo.lock and
record resource notices. Avoid two libraries doing substantially the same work.
Do not introduce a GPU, a plugin engine or a full UI framework prematurely.

Selected for 0.0.4: unicode-segmentation 1.14.0 (MIT OR Apache-2.0),
locked in Cargo.lock and used only through the private grapheme adapter.
Its package contains both license texts and a copyright notice, and declares
no normal dependencies. Extended-grapheme tests include combining marks,
emoji, regional indicators and chunk boundaries; see BUILD.md for notices.
The remaining libraries in the table are still candidates.

---

# 13. Implementation checkpoints

Checkpoints are small verified increments, not promised release numbers.
Continue only when the previous core invariants and regression tests pass.

| Checkpoint | Deliverable and gate |
|---|---|
| 0. Repository | Named project, documentation, minimal Cargo skeleton, reproducible build/test commands |
| 1. Text storage experiment | Compare representative ordinary and 100k/1M/10M-row inputs; memory/time evidence; choose storage implementation and test line/range access |
| 2. Core edit | Correct transactions, Unicode positions, selections, line/word ranges, undo and multi-selection tests without TUI |
| 3. Minimal TUI | Open/display/edit one document, resize, mouse movement, safe terminal exit; test keyboard event normalization |
| 4. Three profiles | Shared command interpreter with core Classic, Helix2 and Vim semantics; command tests and first generated help |
| 5. Document lifecycle | Save/Save As, watcher conflict handling, buffers, splits, picker; preserve identities and unsaved changes |
| 6. Shared UI/config | Menus, filtering, TOML comment-preserving config, themes, prefix hints toggle |
| 7. Search and completion | Scoped search/select/edit, local completion, cyclic Tab, clipboard history; performance regressions |
| 8. Syntax/languages | Grammar audit, syntax, indentation, LSP routing, diagnostics; test no-server behavior |
| 9. Data and writing | CSV visualization/coordinate mapping, Markdown transforms, dictionary and spelling |
| 10. Tools | Real integrated terminal, four read-only Git commands |
| 11. Distribution | Final bindings audit, tested built-in tutorial, packaged resources, tested installer/uninstaller, updates and multiplatform CI |

Early verify CSV virtual-padding mapping before finalizing view coordinates and
large-file indexing; it need not be a full early feature. Sink significant
time into a storage/coordinate prototype before expanding features. Do not
leave a defective storage layer to later checkpoints.

---

# 14. Tests as architectural enforcement

- Unit tests for text/range/transaction modules with no terminal dependency.
- Integration tests of commands by operation ID and profile key-event sequences;
  same operation results across all profiles where applicable.
- Tests for revision mismatch, incremental results, cancellation, clipboard
  payload distribution, watcher conflicts and view remapping.
- Golden/snapshot tests for small deterministic UI layouts and display
  mapping as needed; avoid freezing all appearance details in fragile snapshots.
- Terminal input and native platform tests explicitly identified by OS/terminal.
- Large-file benchmark fixture generator; separate from ordinary small test
  suite. Capture wall time, peak memory, I/O/disk use, and interactive latency.
  Establish budget after the initial baseline. No performance promise without
  measurements.
- Document accepted trade-offs and limitations in PROJECT_STATUS.md, not only
  in code comments. Repeat regression tests after every relevant change.
- Standard checks: cargo fmt --check, cargo check, cargo clippy, cargo test.
  Run/build before transferring code; document commands actually executed.
  Cross-compiled package is not proof of runtime behavior.

---

# 15. Next actions

1. Confirm or refine this proposed design, particularly storage strategy.
2. The user creates the local Edutor repository and matching GitHub repository;
   assistant works from the verified source snapshot. GitHub owner/URL are
   not yet known. Initial build and runtime testing take place in the available
   assistant environment when feasible, with the user's own Linux tests next.
3. Create a minimal Rust skeleton only after the initial architecture is accepted.
4. Establish text storage benchmark fixtures and measure before fixing concrete
   storage/position implementation.
5. Maintain REQUIREMENTS.md, ARCHITECTURE.md and PROJECT_STATUS.md as the
   authoritative intent/design/status distinction.

Open decisions: final crates and versions, app license/resource audits, precise
keymap collision resolution, exact Flow Edu diagnostic glyphs, final storage
backend, platform launch/keyboard support and distribution feasibility.


---

## Implemented profile and multi-buffer boundary (0.0.8)

The terminal frontend is decomposed into an editor coordinator, a buffer
lifecycle and a profile input adapter:

- `src/ui/editor.rs`: owns the active buffer index, stable document IDs,
  global profile, command palette and explicit close/quit workflow.
- `src/ui/mod.rs` and `opening.rs`: per-buffer document, view, private
  snapshot, pending actions, save/reload state. Distinct buffers receive
  distinct document/view identities. Buffer changes do not replace the text
  backing or command engine; background opening and watching continue even
  when a different buffer is active.
- `src/ui/input.rs`: one binding catalog and sequence state machine, with
  profile-specific key sequences resolved into shared commands. Modal state
  resets to Normal when changing profile or active buffer; actual document
  selections, cursor coordinates and history remain per buffer. The command
  engine receives shared motion/selection/transaction parameters; it does not
  import the profiles. Operator deletions and line changes are atomic.
- `src/ui/help.rs`: searchable, scrollable grouped help and aligned prefix
  hints. The implemented binding catalog is the source of the shortcut rows;
  command-palette aliases and temporary keys also appear in help. Unknown
  feature entries are not advertised as implemented. Prefix hints are delayed
  250 ms and toggled for the current runtime.
- `src/ui/theme.rs`: built-in Edu Dark UI roles; the color values come from
  the user's own Flow Edu palette (`src/tui/science_theme.json`, commit
  6ff7a9a), not from its code. Crossterm color output is explicitly enabled
  so a caller's NO_COLOR does not silently override the chosen theme.
  Syntax roles and TOML-configurable theme definitions are future work.
- `src/ui/terminal.rs`: portable cell painting, top buffer strip, status
  bar and centered framed overlay. Layout and shared command logic stay
  separate from terminal colors.

A quit-all decision does not remove any buffer before the last dirty-buffer
decision is accepted; cancelling leaves all open documents (already saved
documents remain saved). Save As to a name already open in another buffer
is rejected, including known canonical and Unix inode aliases. One
viewport per buffer is implemented; splits and a full buffer/file picker
are not implemented yet.

---

## Keyboard, display and release boundary (0.0.9)

The selection-first profile is now called Select (formerly Helix2). Its input
adapter is still independent of the shared command engine. Input state owns
the standalone Ctrl hint arm and actual chord state separately: a modifier
press arms it, release or a real command dismisses it, and losing focus clears
pending input. F1 forwards recognized Classic Ctrl bindings to the exact same
dispatcher; plain text remains help search. Prefix results are sorted by key.
Crossterm's Kitty alternate-key parsing may clear Shift after returning the
shifted character; normalization handles both the uppercase and explicit
Shift encodings, and the shifted semicolon/colon variants. No external
keyboard dependency was added.

On Unix, the terminal guard sends a nonblocking keyboard-mode push requesting
disambiguated/alternate keys, all-key reporting and event types; legacy
terminals ignore the private CSI sequence. It pops the mode at exit and resets
cursor shape and focus reporting. No blocking capability probe delays opening.
Raw PTY protocol tests are not graphical-terminal or physical-keyboard tests.
F3 was a temporary palette entry, removed in 0.0.18;
F2 is removed. Save As is a typed-path operation until the real picker is ready.

The renderer consumes a marked modal status span and editor-owned UI colors.
Active filename, heading colors and Normal/Insert/Visual colors are independent
theme roles; document coordinates do not depend on them. Normal and Visual
request a block cursor and Insert/Classic a bar. The modal status remains
visible before long operation messages. The provisional release withholds
known incomplete Vim variants and generalized operators, :wq and the premature
:w Tab picker. New shared, line-bound motions and inclusive cancellation
operate on underlying Unicode grapheme boundaries and are tested by the core.

---

## Counted shared operations and terminal input (0.0.10)

EduSel is the approved selection-first profile name. The existing stable
operation IDs `navigate.selection.line_forward` and `edit.lines.delete`
are independent of any profile. Classic Ctrl+L and Ctrl+K,K, EduSel x and
Vim dd, where applicable, resolve into the same shared command engine with
explicit direction and count. The palette exposes the shared counted
line selection/deletion to every profile, including when a dedicated
shortcut is withheld. Vim characterwise Visual behavior is not used to
imitate incomplete linewise Visual behavior. TOML keymap loading is still
pending: when introduced, the configuration must map stable operation IDs
to sequences, not redefine operations.

Input owns explicit count entry and chord state, separate from document
state. Ctrl+U then digits is portable; distinct Ctrl+digit events provide
direct count entry where available. Consume the count on command dispatch,
clear it on cancellation or ordinary text entry, and do not treat normal
digits in Classic as a count by default. Reported Repeat events from Ctrl
shortcuts/chords are suppressed except for repeatable navigation. Legacy
terminals that transmit repeated identical press bytes cannot distinguish
press from repeat. Classic Ctrl+Q dispatches Close; the shared quit-all
palette operation remains distinct. Hints show complete shortcuts and
explain the continuation key.

The `:keys` diagnostic is an isolated editor overlay. It receives decoded
key events and paste length before ordinary dispatch, exits with Esc, and
does not edit documents or expose clipboard contents. A terminal may intercept
or transform Ctrl+Shift+S; neither the diagnostic nor the editor can recover
the intended physical key from a different event. The decoder tests both
supported shifted-S encodings. Since 0.0.18, use the existing F1 palette
entry if Ctrl+: or the Save As shortcut is unavailable.

The terminal adapter requests the active filename RGB color with OSC 12
on entering modal Normal/Visual, and resets the cursor default with OSC
112 in Insert/Classic for Edu Dark or on exit. Other themes use their
text foreground for a contrasting bar cursor. Terminals without OSC support may ignore
the request. The configuration's default color, not an arbitrary previous
dynamic OSC override, is restored. The core is independent of terminal
styles.


## Selection presentation and focused terminal shortcuts (0.0.11)

Selections retain half-open byte ranges, independent of presentation.
The shared command module resolves the inclusive active grapheme for
EduSel movement, cancel, delete-to-end and block cursor presentation.
Forward selections display their actual final grapheme and backward
selections their actual start. Line endings remain part of storage and
whole-line editing but are never rendered as fake selected characters.
The viewport and status line use the same head resolver. Classic retains
ordinary insertion-boundary behavior. Multi-line counted j/k resolves
to a shared relative line-start operation; single-line movement retains
the preferred column. Paragraph navigation scans line boundaries using a
bounded synchronous budget of 20,000 steps; exceptionally large paragraphs
produce an explicit notice without partial movement. Asynchronous traversal
for pathological paragraphs remains future work.

Classic direct Ctrl+K dispatches the same DeleteLines command as the prior
two-key sequence. Ctrl+G opens a prefilled goto palette, or dispatches the
shared GoToLine motion if a count was entered. Ctrl+N/P cycle buffers.
Descriptions remain derived from the binding catalog with profile-specific
selection semantics. Classic displays palette commands without a colon key.

Kitty cooperation is confined to the terminal adapter: when KITTY_WINDOW_ID
is present, the adapter emits OSC 1337 SetUserVar=edutor_active on entry
and unsets it through the terminal guard on normal shutdown. The user's
conditional mapping is opt-in. The editor cannot override OS-level key
grabs, and a multiplexer may filter the OSC marker or shortcut. Abrupt
termination that bypasses cleanup can leave the variable until the window
is closed or the marker cleared. No settings are silently changed.


## Exact EduSel word ranges and navigation parity (0.0.12)

The shared motion layer now constructs fresh directional word selections
separately from ordinary insertion-point word movements. It uses the same
class/word-boundary primitives, not another profile-specific word parser.
The prior generic FromActive adjustment incorrectly included the origin glyph
for every backward word operation; a reverse repetition starts at an
exclusive origin and therefore cannot consume the next word's first glyph.
Word selection begins at the next actual word for forward repetitions.
Word forward includes trailing horizontal spaces only, word end excludes
them. The block cursor renders the last selected grapheme, not the half-open
range end. The previous paragraph-jump implementation is removed; document
start/end use the existing shared motions.

Counts remain pending through a prefix: EduSel consumes a count on the full
gg sequence, Classic consumes it on Ctrl+G or the corresponding counted
operation. Classic uses Ctrl+E continuations h/l/s and H/L/S for the same
line-boundary motion IDs with Move/Extend parameters. Normal arrows and
keypad normalization are unchanged. Ctrl+Up/Down uses DocumentStart/End
instead of paragraph scans. Confirm real terminal events separately from
the user's keyboard firmware or Kitty key interception.

Regression process is shared semantic tests, EduSel actual executable
(including exact saved bytes), then Classic dispatch and executable tests.

### EduSel directional character and document selection

The profile dispatcher distinguishes the letter motion operations from ordinary
arrows. Horizontal selection uses a grapheme-inclusive range on the current
physical line, reusing shared motion and selection code: the same direction
extends, while a reversal takes the current active glyph as a new anchor.
Full-line boundary selection is an explicit movement behavior, not an
implicit side effect of a generic document jump. The shared engine calculates
physical line ranges including LF/CRLF; counted gg and ordinary navigation
remain pure movement. Progressive loading defers document-wide selection
until verified coordinates are available; read-only previews cannot select
across unavailable pages. Both frontends consume the same resulting ranges.

### Jump history

The shared cursor state retains two revision-tagged stacks with a combined
limit of five positions for successful document and counted line jumps,
mouse clicks/drag selections and wheel-scroll gestures.
gb and gf traverse backward and forward in EduSel Normal mode, restoring a
single caret without selection and moving the departure position to the
opposite stack. A new jump clears the forward path; ordinary movement does
not add entries. Both directions are separate from edit Undo/Redo.
Opaque jump identities associate logical history entries with the shared
view's visible row and horizontal scroll. The view retains placement only
for identities still in the two stacks. On return, reveal uses the recorded
row rather than automatic scroll policy, clamped to document and viewport
bounds. Wrapped views count visual rows. Mouse origins and invisible carets retain
a raw viewport, clamped to the current document on return. A mouse jump can
share the same caret coordinate as the previous jump. The buffer records one
entry per drag and coalesces consecutive wheel events within 350 ms.
Accepted edits, including clipboard insertion and Undo/Redo, remap both
stacks through the existing change sequence; external revision replacement
clears both on next use. History is view-local and not serialized.
Progressive opening defers both directions until verified coordinates are
available; no preview-region coordinates are carried into the full document.

### Lexical text objects

The EduSel mi/ma prefixes dispatch a shared SelectObject command with
an object kind and inside/around policy. The grapheme adapter and existing
word classes locate the current word or WORD, or the nearest matching
lexical delimiters. Matching brackets of the same type balances nesting
across lines; repeating a matching bracket selection can expand to its
same-type parent. Quotes/backticks use line-local pairs and backslash
escaping. The bounded scan does not materialize the full document; missing
objects retain their original selection. Normalized multi-selection ranges
use existing clipboard and editing commands without new edit transactions.
The operation waits for verified full-document coordinates during opening.
No syntax parser, LSP or dependency is required; structural tags remain
planned.

## Shared selection continuation and save interactions (0.0.13)

CursorState records the previous successful till motion and whether a fresh
selection uses a grapheme endpoint. The half-open range is unchanged;
repeating the same till starts at its previous excluded target. This
supports adjacent matches and common Classic/EduSel line selection, without
a profile dependency in the core. Normal Classic Shift-navigation retains
the ordinary insertion boundary.

The same editor-side palette and buffer SaveAs prompt serve all profiles.
wq/wqa reuse pending-exit coordination with an explicit save policy;
a buffer is eligible to close only on successful save, not on failure or
cancel. Already-saved named documents avoid redundant writes. The renderer
receives input-field and decision emphasis metadata, not a second dialog
implementation. The complete file picker is still pending.


## Shared command palette and directional counts (0.0.14)

The small library matching module provides contiguous ranking and natural
numeric comparison for selector providers. The UI palette module owns the
catalog, editable query, completion cycle and two-column candidate rendering.
Editor coordination alone executes the explicit command and owns file
lifecycles; force exit refuses to interrupt a background save or handoff.
Save As retains its dedicated path-input state and overwrite guard.
Classic counted arrows and canonical modified-arrow bindings dispatch the
same shared motions/line operations as EduSel; plain arrows remain
navigation. No editor-mode-specific text mutation is introduced. Effective
TOML keymap replacement remains a future configuration integration.


## Unified palette argument state and status layout (0.0.15)

The palette owns a typed catalog of canonical command IDs, required/optional
argument types, descriptions and aliases. The same state machine handles
command search and argument editing, including direct Classic Save As and
the unnamed-document save continuation. An accepted invocation carries a
validated argument; Editor dispatches the existing shared operations, with
Buffer retaining its checked save, overwrite, and pending-exit lifecycle.
The two w usage rows describe one operation, not duplicate implementations.
Command-name cycles deduplicate that shared ID.

The palette has an editable Unicode-aware input caret, original-query
completion cycle, and 250 ms suggestion visibility delay. Enter on a valid
command does not wait. Enter/Tab on an argument-requiring command moves
into argument entry, with a separate rendered command-label accent. Tab on
an exact optional-argument command enters argument mode; Enter invokes its
default operation. A directory completion keeps the original query until
the user edits or enters the directory. Explicit completion while a listing
is pending waits for its result without blocking the input event loop.

The contextual path provider reads one directory in a worker, sorts filenames
naturally and filters the cached entries by contiguous match rank. A change of
directory invalidates/cancels the older request; typing within a directory
does not rescan. A directory listing has an explicit 50,000-entry safety
limit and omits non-UTF-8/control-character names from suggestions; explicit
path entry is not restricted by the listing. Hidden entries are suggested
when the typed component begins with a dot. Recursive picker indexing,
preview and platform-specific verification remain separate pending work.

The status module lays out terminal cells independently of document
operations, shortens paths without modifying them, reserves F1 Help and
the position field on the right, and communicates the mode color span and
help hit region to the renderer. Important status feedback can displace the
path/line field on narrow screens. Cursor correctness tests now inspect
terminal caret coordinates and document line positions rather than using
technical byte columns in the normal UI.

## Searchable shortcut selection and immediate filtering (0.0.16)

Help builds executable entries from the binding catalog and typed palette IDs.
Quick help is an ordered projection of those entries, pairing related keys
on one line. The full list filters descriptions with the shared matcher and
natural ordering. Its search query and explicit shortcut choice are distinct
states; cycling choices preserves the query, and Enter dispatches the chosen
registered sequence through Input or the existing typed palette invocation.
No arbitrary search string is replayed as editing events. Mode-dependent
shortcuts are checked before dispatch. The same Help state serves the three
profiles, F1 and :shortcuts. The current list supports keyboard choice and
mouse scrolling; mouse row selection remains pending.

The palette no longer has the 250 ms visibility timer described for 0.0.15.
A directory change starts a cancellable listing request immediately; cached
names are filtered and rendered on each edit. While a listing is pending,
the event loop uses the existing 5 ms active timeout instead of 100 ms idle
polling. Enter on a directory clears the original sibling cycle and loads
its contents; contextual footer text distinguishes entering a directory from
saving/opening a file. Automatic prefix hints keep their own unchanged delay.

## Search result presentation and family order (0.0.17)

The existing matcher still determines exact/prefix/substring rank. Help and
palette share the description comparator in ui/menu.rs: an optional family
name and ordinal are a deterministic secondary key, not a match score.
Save metadata is defined by the typed palette operation and reused for the
Classic direct bindings; Insert metadata is defined by the shared operation.
Unrelated entries retain natural description order. This prevents a key-length
sort from mixing unrelated commands. Quick help reuses catalog descriptions
except intentionally simplified mode/paired rows.

The matcher also returns original byte ranges of matching graphemes, including
case expansions. The menu view supplies explicit searched-column spans and
selected spans, separate from plain text. The terminal adapter applies semantic
theme foregrounds, gives the match color precedence over selection color,
and coalesces adjacent same-color graphemes. The query remains intact during
completion. The mechanism is shared by help, command palette, path and enum
arguments without embedding escape codes in content or adding dependencies.


## Selected rows, description groups and counted help (0.0.18)

Help and palette use their common description comparator with the leading
action word as the default group key. Existing explicit family metadata is
still secondary to match rank. Close/quit force variants use the same leading
action word as the protected operation. The shared menu renderer applies the
selection foreground to both columns and the marker, and suppresses matching
spans after a choice. Search state remains available internally. Footer spacing
is explicit in the row layout.

Help resolves an edited Shortcut field against the effective catalog, with
optional positive numeric count. A count alone uses the original chosen row;
a complete registered shortcut selects its own row. Unsupported counts and
unrecognized text cannot execute. Countable entries carry the registered key
sequence, including absolute-line variants; the ordinary input dispatcher
consumes the pending count. No separate movement/selection implementation or
new keyboard binding is introduced. Classic plain arrows with a count are
selection operations, not a counted variant of its single-step move row.
The F3 palette fallback has been removed in both editor and Help.

## Common command search and description sources (0.0.19)

Binding descriptions (including profile-dependent semantics) are resolved in
Input once and reused by prefix hints and Help; direct file commands reference
the typed palette catalog descriptions. Quick pairs share executable entries
with the full list and preserve case-sensitive independent operations.
Palette metadata supplies semantic alternate descriptions for Save/Close,
selected only when they improve the match rank. No additional key bindings
or duplicate executable rows result. ui/menu.rs owns the shared shortcut rank,
description variant matching, two-column arrangement and highlight spans.
Main lists show keys first, including live filtering. Explicit entry into
a filtered group switches the common renderer to descriptions first;
returning to search restores the main arrangement. The exact palette token fast path retains command-family
filtering and direct execution or argument completion. Descriptive Enter
instead selects first; a subsequent explicit invocation executes. Quit
mnemonics have a separate theme foreground.


## Portable interaction boundary (0.0.19)

The first internal separation keeps the existing single Cargo package and
all user-visible behavior. The library's `src/interaction/` owns profile and
mode names, default key bindings and stable interaction IDs, description and
count/family metadata, typed palette command definitions, aliases, and shared
semantic search ranking. It imports the shared motion/operation types and
matching rules but neither terminal event types nor UI widgets/filesystem
services. The editing engine does not import it.

- `interaction/bindings.rs`: catalog and lookup by stable ID; descriptions
  for overlapping palette operations use the palette metadata.
- `interaction/palette.rs`: typed command/argument metadata and descriptions.
- `interaction/mod.rs`: profile/mode and reusable matching/order policy.
- `ui/input.rs`: existing terminal event normalization, input sequence state
  machine and dispatch into shared commands or editor actions.
- `ui/help.rs`: quick help chooses catalog entries by operation ID instead
  of default keys. It owns presentation, special context rows and UI state.
- `ui/palette.rs`: existing interactive search/argument state machine,
  argument validation, path expansion and resolved invocation.
- `ui/menu.rs`: terminal-facing row/column and highlighting metadata.

The extraction is intentionally incremental: Input still depends on
Crossterm and includes context-specific arrow/typing/operator rules; F1/F4
and some special Help entries still have explicit dispatcher paths. These
must be integrated into a validated effective keymap before TOML overrides
can be exposed. A catalog of defaults is not a configuration loader. No
new dependencies, bindings, repositories or separate public crates are
introduced. The next steps, including the TOML mapping and eventual
JupyterLab adapter, are agreed in REQUIREMENTS.md §2.1.1.


## Effective keymap (0.0.20)

`interaction/keymap.rs` validates partial TOML assignments against the
embedded catalog by stable operation ID. The immutable accepted snapshot
contains only overrides; defaults remain in the catalog. Compare normalized
sequences for exact and prefix collisions after applying every assignment,
so simultaneous swaps are valid. Context grammar and ordinary text keys
are protected; unsupported profiles, modes, operations and key forms are
rejected rather than silently ignored.

The terminal Input dispatcher resolves each sequence against this map,
including Classic modified arrows, count/prefix behavior and hints. Help
rows invoke stable binding IDs and resolve them through the current effective
map. Counted entries identify their actual operation separately from their
displayed shortcut. Explicit palette command names are unchanged; Help
displays the effective palette entry key. Examples in remapped descriptions
are derived from the same map. No extra default bindings are assigned.

`ui/keymap_file.rs` resolves a user-specific configuration path independent
of the working directory. It creates a commented template exclusively if
missing, reads bounded snapshots and reloads in a background worker using
the same polling cadence as document monitoring. Invalid snapshots keep the
last accepted map and surface a persistent status notice. A successful
update resets any pending key sequence and Help selection to avoid running
an action selected in an obsolete map. User comments are not rewritten.
Restoring a missing/empty configuration returns to embedded defaults.
The context grammar (ordinary arrows and editing keys, count input,
Esc, Vim's operators, fixed F1/F4) still has explicit host paths; future
context-specific maps and the interactive editor remain intentionally
unreleased.

## Host-neutral keyboard interpreter (0.0.21)

The dependency direction in §3 and REQUIREMENTS.md §2.1.2 now has a concrete
library boundary. The existing profile interpreter and its tests have moved
from the TUI to `interaction/input.rs`; `interaction/events.rs` defines
logical keys, modifiers and event phases without Crossterm types. Its
`Input::key` returns the existing typed command or host action. Page-row
count and newline convention are explicit host parameters, not read from a
terminal. The dispatcher, Help replay, counts, Vim operator grammar and
effective TOML mapping reuse this same interpreter. No default binding,
editing semantics or menu appearance changes.

```text
terminal event      future GUI / browser event
      |                       |
terminal adapter        future host adapter
      |                       |
      +--- logical keyboard event ---+
                      |
           interaction interpreter
                      |
            typed command / action
                      |
       shared Edutor core or host API
```

`ui/input.rs` now only converts decoded terminal events and projects
catalog entries for Help. Raw terminal diagnostic output stays in the UI;
keymap file/reload error messages belong to the editor host. Crossterm is
optional under the default Cargo feature `tui`; the library builds/tests
without it using `--no-default-features --lib`. The library is an internal
interface, not a frozen external crate/API. The terminal binary is unchanged
as the default build target.

Remaining boundaries: F1/F4/Esc context grammar and persistence, overlay
state transitions and mouse/text/paste translation are still partly host
specific. Extract only shared, tested behavior incrementally. In particular,
the reusable menu model must eventually own the search/selection/execution
state and argument flow, leaving row geometry and drawing to a frontend.
The current terminal adapter requests enhanced keyboard events and legacy
terminals can ignore the request; it does not yet positively discover
per-feature terminal capabilities. Implement bounded, optional discovery
and negotiation later rather than treating a request as confirmation.
No GUI, browser integration, or additional terminal-specific mapping is
introduced by this checkpoint.


## Next checkpoint: equivalent TUI and GUI (design only)

The approved launch and parity requirements in REQUIREMENTS.md §2.1.3
supersede the earlier GUI deferral. Preserve the historical 0.0.21 record.

```text
CLI / graphical launcher
          |
    frontend selection
      /           \
 terminal host   graphical host
      \           /
 shared application and presentation state
          |
 interaction / commands / documents / text
```

Extract existing menu state and editor coordination incrementally before
adding a graphical renderer. Keep host-specific drawing, event conversion,
clipboard integration and lifecycle outside shared state. Do not select a
GUI dependency until its cross-platform input, rendering and packaging
properties have been evaluated. See the latest launch-selection checkpoint for
the implemented launch flags.

## Empty application state

The application may have zero open buffers. Starting with no filenames leaves
the document collection empty; only an explicit New or Open action creates a
buffer. The editor coordinates global Help and command palette independently
of buffer-owned save/quit/recovery prompts. Frontends can present an empty
document area while retaining the shared global commands and profile selection.
Document-specific operations must not implicitly create a buffer. The existing
close-last-file exit behavior is preserved for terminal callers such as Git
and IPython. No start-screen content is introduced by this checkpoint.

## Shared cell-grid presentation

The library module `presentation` owns the cell-grid model, viewport layout,
Unicode-aware text fitting, menu spans and RGB theme. Screen data and popup
geometry are shared between the renderer and mouse hit testing. The existing
terminal adapter converts the shared RGB values to Crossterm colors and performs
terminal I/O. Menu highlighting rules (including independent picker focus and
marking) are common, not encoded as terminal escape sequences.

The first graphical renderer can consume these same screen cells with its
font metrics and pixel-to-cell mapping. Neither a GUI toolkit nor a second
editing engine has been introduced.

## Shared application boundary

The library module `app` now owns the editor coordinator, buffer lifecycle,
file opening, save/reload workers, keymap lifecycle, Help, command palette,
path picker and status. Both hosts use the same normalized events from
`interaction::events`, including keyboard, mouse, paste, resize and focus.

The frontend creates `app::Editor`, calls `tick` for background work, obtains
the common `Screen`, and dispatches events with the displayed frame for hit
testing. The host chooses how to wait and draw; the application exposes
`poll_interval` for background polling. Raw key descriptions are optional
diagnostic information and never participate in shortcut matching.
The TUI adapter in `src/ui` only converts Crossterm events, paints the
frame and owns terminal resources and the event loop.

The common application library builds without the optional TUI dependency.
This checkpoint does not introduce a GUI window, automatic frontend
selection, or new shortcut bindings.


## Frontend launch selection

The executable parses native OS arguments before it initializes a frontend.
The `launch` module separates argument validation and frontend selection
from TUI/GUI host startup. `--tui` and `--gui` explicitly override automatic
selection; they conflict with one another. The `--` separator preserves
literal filenames beginning with a hyphen, including the frontend flags.
Help and version bypass context detection and all host initialization.

Any attached standard terminal stream, or a nonempty SSH session indicator,
selects TUI by default. This is a conservative indication of terminal intent,
not proof that both input and output are usable. The TUI host still checks
stdin and stdout before changing terminal state. With no terminal or SSH
indication, select GUI. A desktop session or DISPLAY does not override
terminal intent. Future application-menu, file-manager and desktop entry
launchers should explicitly use `--gui` when their context might be ambiguous.

No fallback between frontends: if the chosen host cannot start, explain why
and return failure. At the launch-selection checkpoint only the terminal renderer existed; GUI
selection returned a clear error. See the experimental desktop checkpoint
for the optional graphical adapter.


## Experimental desktop host and common cell painter

A native window toolkit is needed for events, not a second editor widget
set. Higher-level frameworks such as egui/eframe provide their own layout
and interaction model, and minifb offers a simpler but more limited native
key/window abstraction. Choose winit 0.30.12 (logical Unicode key, location,
modifier, press/repeat/release, mouse, resize and IME events), softbuffer
0.4.8 (desktop X11/Wayland/Win32/AppKit software buffers without requiring
a GPU), and cosmic-text 0.14.2 (system font lookup, shaping and rasterization).
These are candidate pinned versions for the first native GUI; runtime and
packaging compatibility must still be verified. No editing or text-widget
implementation from cosmic-text is used.

```text
app::Editor -> Screen -> presentation::paint::draw(Canvas)
                              |                       |
                     Crossterm canvas          CPU pixel canvas
                     terminal operations       font rasterization
```

The painter executes the same positioned text, background, style and cursor
operations in both hosts. Status alignment, overlay borders, input viewports,
selection, picker marking/focus, row gutters and tab styling no longer have
terminal-specific drawing rules. The two host canvases only translate those
primitives. The graphical canvas keeps a bounded glyph cache and converts
native pixel coordinates to the same grid cells used for mouse hit testing.
Font metrics derive from a system monospace font; actual terminal font metrics
and native DPI differ. The initial GUI font size is 15 logical pixels, with
20-pixel line height, and follows window scale changes.

The native window host calls the same application event dispatcher and
background tick with the same poll interval. Its close request invokes
the common guarded quit flow, not unconditional window destruction. Committed
IME strings use the existing paste event in text-entry contexts; IME preedit
display, native clipboard integration, advanced text shaping across cell
boundaries, window/desktop packaging, font settings and performance tuning
remain pending. There is no separate GUI keymap or document implementation.

References checked during selection:
- https://docs.rs/winit/0.30.12/winit/
- https://docs.rs/softbuffer/0.4.8/softbuffer/
- https://docs.rs/cosmic-text/0.14.2/cosmic_text/


## Explicit clipboard checkpoint

The common application owns one internal text value across documents and
profiles. ClipboardOp supplies stable command IDs and descriptions to the
registry and palette; hosts do not implement shortcuts. One optional
SystemClipboard interface is injected by both hosts, with lazy native
arboard 3.6.1 text access. Desktop selection ownership is retained while
the adapter lives. The native service is never queried in the background,
and a failed system read never substitutes stale internal content.

Explicit copy extracts real normalized selection bytes. Multiple selected
ranges are joined with LF in document order, omitting empty carets; this
first version uses plain text, not structured or linewise payloads.
A cut commits one selection-replacement transaction before publishing the
payload. Internal copy/cut remain usable after native publication failure.
System paste uses the independent OS value; the internal copy is unchanged.
Relative characterwise paste builds insertions at selection boundaries,
or the next occupied grapheme boundary for After with a bare caret,
and preserves original selections for Undo in one transaction. Replacing
a selection reuses the ordinary InsertText transaction. The 64 MiB materialized
text limit also bounds replicated insertions; oversized operations are
rejected rather than truncated. Clipboard access requires a prepared
document; temporary text fields receive literal pasted text, not shortcuts.

This is not yet the complete clipboard specification: deletion/change
capture, undo-independent history, multi-range distribution, linewise
paste, pinned entries, async native I/O and settings remain pending.
Native clipboard access is synchronous on explicit operations only.


## Clipboard history checkpoint

History uses shared immutable string payloads; the internal clipboard and
history can share a value without duplicating its storage. The bounded
history evicts oldest unpinned entries and never truncates payloads or
evicts pinned entries automatically. The 64 MiB budget applies to history
payloads, independently of the current internal clipboard and transient
edit buffers. Pins are session-local; no clipboard text is written to disk.

The application retains a shallow pre-edit text snapshot for forward
commands that may remove text, then materializes only the effective old
ranges returned by accepted transactions. Early edits expose local change
maps after acceptance; deferred commands preserve whether a removal should
be captured. Undo/Redo, rejected and unchanged edits never record a removal.
Capture failure does not invalidate an accepted edit. Clipboard paste and
explicit cut use their own operation path, so they cannot accidentally
overwrite the internal clipboard when replacing text.

The common history picker uses shared matching, visible-window/focus
helpers, Rows styles, geometry and normalized events. It searches a bounded
512-character sanitized preview and source label, but pastes the original
payload in one transaction. Empty query is newest first; filtered results
use match rank then recency. No background OS polling or new native code.
The next clipboard work is structured linewise and multi-range payload
distribution and general configuration/persistence.


### History deletion runs and compact picker

A deletion run is an application-level history policy, independent of
document Undo groups. Compare actual accepted old/new ranges, document
identity, early-coordinate region, direction and elapsed monotonic time.
Only consecutive single-grapheme deletions with one collapsed selection
can extend an unpinned history entry. The latest individual deletion
remains the internal clipboard value. Limit coalescing to 8 KiB per entry,
leave other deletion payloads and pinned records intact, and reset the run
on intervening operations. The shared picker limits visible results to
12, fits previews to its default width and uses existing list/mark styles.
GUI box-drawing strokes for widget borders are rasterized from the same
shared cell glyphs to cell edges instead of using font glyph metrics.

### Shared newlines and overlay controls

Enter and open-line actions route through the same command layer, independent
of profile or frontend. The newline planner uses bounded physical-line
prefixes and a local indentation-style sample. Buffer metadata chooses
the initial language fallback. Transactions can specify a per-edit UTF-8
caret offset in sorted replacement order, allowing an above-line insertion
to place the caret before its line separator while retaining the original
selection for Undo. Full language configuration and syntax-aware indentation
will build on this path.

Intentional menus and file prompts use the shared presentation footer helper
to put a blank row between results/content and the control block. Pickers
reserve room for the entire footer when computing their visible result count.

### Read-only Help boundary (2026-12-21)

This replaces the earlier executable Help/replay architecture. Help projects
the effective binding and typed palette catalogs into informational entries.
Identity metadata is used only to order/deduplicate the initial quick
reference; it cannot be dispatched. F1 alone opens the search state
(query, viewport, effective keymap). The application routes all
non-resize events to Help before clipboard import, profile switching, command
dispatch or document mouse handling; the outcome is Stay or Close only.
There is no actionable selection/execution state; the optional navigation
focus and viewport belong only to the read-only overlay. Keyboard replay helpers are confined
to binding-registry tests. Search keeps key/description columns fixed and
sorts exact/prefix shortcut matches before description ranks using existing
matching and family metadata. The palette and other actionable pickers keep
their existing execution workflows. The old Classic F1 palette fallback
was removed by request; a deliberate effective keymap override or GUI can
be used in terminals unable to report Ctrl+:.


### Stable Help and command-list presentation

The application projects the effective binding registry and only basic
file/buffer command references (plus Classic clipboard history) for Help.
Command references sharing a directly bound operation ID are omitted.
The executable palette instead projects every canonical named command and
distinct usage from the same typed operation catalog.

Both projections now use `app/search_list.rs`: generic row identities,
shared full-list stable partition and default action ordering, per-character
case priorities, description ranking (full, leading, word-leading,
inside-word by position), secondary action descriptions, and actual display
ranges. All nonmatching rows retain their default order. Effective palette
key normalization applies to Help only; goto/go to normalization and
longest matching typed prefix apply to both. The input itself is never
replaced by an effective prefix or a highlighted result.

The shared Browse model handles focus and viewport navigation; the shared
row formatter keeps syntax on the left and descriptions on the right.
The common Screen/overlay geometry fixes width and preserves row-count
height through search edits. Both frontends reuse the same row background
and muted yellow-green match spans. No alternate column order or selection
marker is required.

Help remains non-dispatchable. The palette owns execution: a valid exact
name (including existing aliases) can invoke immediately, a deliberate row
choice can invoke or enter an argument field, and a complete nonexact
search first focuses a row. A carried-forward matching prefix is strictly
visual; it cannot cause implicit dispatch on Enter. Exact argument-entry
shortcuts (including w Tab and o Tab) remain intact. Argument/path/choice
completion, validation, and file multi-selection retain their separate
contextual semantics in the same palette controller.

Empty clipboard history still uses its compact empty state. A command-name
search never collapses the catalog, even when no prefix matches. All
intentional overlay footers keep a blank line above their controls.
The preceding historical revisions describing command-only filtering or
column switching are superseded by this shared-list model.


### EduSel reference scope and shared settings arguments

The typed palette catalog is now intentionally smaller than the complete
operation/binding registry. It excludes text editing, selection, movement and
direct clipboard mutations, even for operations whose direct bindings are
still pending. EduSel defines the initial scope shared by all profiles. Future
Classic/Vim differences should be a projection of stable operation metadata,
not separate commands or duplicated implementations. The direct Classic
Go to line invocation retains the existing numeric argument controller without
a public named command. File commands retain their existing operation IDs and
aliases, independently of profile-specific physical shortcuts.

The common palette argument controller interprets set as a typed setting name
and value. interaction/settings.rs defines the available runtime choices and
typed changes. The editor supplies a snapshot of live settings when opening
the palette, and applies a validated Change on explicit execution only. The
setting and value lists use the existing contextual picker, focus styles and
completion. Hints and profile are the only implemented settings now; the
previous hints/profile commands are removed, and configuration persistence
and expanded setting definitions remain planned. F1 does not dispatch set.

## Shared configuration and line-number policy

The typed settings snapshot in interaction/settings.rs defines defaults,
validation, TOML fields, descriptions and palette choices. app/config_file.rs
generalizes the previous keymap loader to settings and keymaps: bounded
reads, initial commented template and background change detection. A valid
settings reload replaces the complete runtime snapshot; invalid input leaves
the previous effective values intact. Session commands never write the file.

The editor propagates the global number policy to ready buffers and progressive
opening views. presentation/layout.rs owns gutter sizing and relative labels,
so both frontends consume the same rows and hit coordinates. The policy
survives opening handoff. Unknown physical coordinates are never invented.

Opening clipboard history requests the current system value through the same
host service as explicit paste. A length/hash fingerprint of the last observed
or successfully published value prevents repeated import of unchanged content,
including after clearing history. This does not poll the OS or change either
clipboard, and history remains usable on failed native reads.

The next layout change, visual wrapping, must keep logical line IDs and byte
ranges distinct from visual rows. It must share the mapping for rendering,
caret reveal, mouse hit testing and scrolling, preserve grapheme clusters,
avoid repeated line labels, and bound work on huge physical lines.

### Visual wrap segmentation (foundation)

presentation/wrap.rs introduces lazy byte-range segmentation with off,
word (prefer whitespace, fallback to grapheme) and char (grapheme) modes.
It uses the same cell-width function as the existing renderer, preserves
all whitespace and consumes an oversized grapheme atomically. Segment
coordinates remain local to a bounded logical-line window. Adjacent rows
share a byte boundary but only the later row owns the caret there, except
at the actual logical line end. This is a pure layout primitive; it is not
yet wired into the viewport or a user-visible setting.

The next integration must maintain a visual anchor within a logical line
and a bounded cache of segment checkpoints for reverse scrolling and
distant caret reveal. The opening preview must not pretend to know visual
coordinates outside its available data; handoff must preserve source byte
coordinates. Resize/number-policy changes invalidate width-dependent
breaks. Keep vertical editing commands defined on logical lines unless
explicit visual navigation is introduced.

### Visual wrap viewport

The common View has a top logical line plus a relative byte anchor. A
short-lived visual walker maps the anchor to a segment, renders screen
rows, steps forward/backward and reveals the logical caret. The same row
glyph ranges drive mouse hit testing; selection and edit positions remain
document bytes. No frontend-specific wrapping or document edits occur.
Global persistent scrolloff defaults to lower-third, a cursor row one third
of the visible area from the bottom. Numeric scroll margins and center use the
same bounded reveal path, clamped to the available viewport.
The raw progressive preview retains its existing navigation until an
editable or stable view is available. The jump-back placement overrides
the policy on that command only.
Only the first segment receives a line number. Mouse scrolling moves by
visual rows; existing keyboard editing and page motions remain logical.

The walker caches one grapheme-aligned block (nominally 16 KiB) per
operation. For unusually long lines, fixed byte-grid checkpoints aligned
to grapheme boundaries may introduce an additional soft break, avoiding
a full-line scan for a distant cursor or reverse scroll. An oversized
grapheme that exceeds the block/viewport budget uses a coordinate-preserving
marker. An exact-width final caret is drawn on the last cell, without adding
a spurious logical row. Width or policy changes re-locate by byte anchor.

Global wrap settings are typed with the other settings, applied through
the palette, and inherited by new documents. The raw opening preview and
early edit region remain unwrapped until stable document handoff. No
provisional visual coordinates are used for capturing source rows.

### Persistent settings and wrap width

Embedded Snapshot defaults remain independent of files; initial templates
have only commented assignments. Set edits one assignment using a validated
in-place template activation or a comment-preserving TOML editor. The result
is parsed again and compared against the desired typed snapshot before a
same-directory checked publication (no truncation or invalid-file replacement).
The watcher acknowledges only the exact written bytes and discards stale
outstanding reads. External edits encountered before a set are merged; other
temporary runtime state is not persisted. Failed writes leave the requested
runtime setting active and expose a warning. Conflict checks are optimistic,
not a cross-process file lock.

Wrap width is an independent typed setting in screen cells: zero means the
available window, otherwise min(configured width, available content width).
It is propagated through the same buffer policy as wrap and numbers; changing
the width re-locates the visual anchor without editing the document.

### Automatic file-type wrapping

Persisted WrapPolicy is distinct from the resolved WrapMode used by
presentation: auto never reaches the segmentation engine. A shared
filename/extension classifier supplies indentation and file-type wrap
defaults. Prose and Markdown resolve to word/120, code, tables, structured
data and unknown/unnamed files to off. Manual off/word/char resolve to
the saved manual width. Auto ignores it without modifying it.

Buffer resolves the policy using its own path when opened, after stable
handoff, on successful Save As and on settings changes. Mixed file types
in the same session keep independent effective views. No extension checks
or settings persistence are duplicated in GUI/TUI. Detection is deliberately
filename-based at this checkpoint, not a syntax/content classifier.

### Configuration annotations and visual ruler

Settings metadata generates both the fresh template and standard annotation
migration. Startup and set use the same checked publication path; active TOML
values, user comments and invalid-file handling remain independent from
documentation. External watcher reads do not trigger writes. Canonical
section-based files are supported; unusual table syntax is not normalized.

The shared file classifier supplies the default ruler width. The editor's
typed global policy resolves it per active document at frame construction.
The shared painter clears the overflow region using darker colors, accounting
for the gutter and horizontal scroll; selected glyphs retain selection
background. Visual rows use their own display columns when wrapped. During raw
preview and handoff the guide is suppressed until layout coordinates are
stable. No changes to document text or frontend-specific policy.

### Absolute cursor status

The shared application status uses the actual display caret and logical
one-based grapheme columns (not UTF-8 bytes or visual screen cells). A
per-buffer prefix cache is stamped with document version and logical line
start. It counts via the existing chunked grapheme adapter, with bounded
passes for extremely long physical lines, displaying an ellipsis until an
exact column is available. The host poll loop continues redraws only while
the active buffer has pending position work. Wrapping and gutter geometry
do not affect the coordinate. On narrow windows the status falls back to
the line position before dropping the entire coordinate.


### Status clock and stable diagnostic gutter

The application samples the local system clock at most once per second and
invalidates the frame only when the minute changes. Chrono handles portable
local time without spawning a process. Status byte spans are independently
painted for mode and numeric column; UTF-8 paths must not shift those spans.
Clock visibility yields to the logical position and important feedback. The
clock is placed between the cursor position and F1 Help with the INSERT
foreground. The tab strip uses the actual gutter width divided by two for
its initial x coordinate, including hit testing. The gutter uses the same
background colors as the ruler, independently of ruler visibility.

One layout geometry is used for preview, ready view, selection, mouse hit
testing, wrap and ruler. For ordinary widths the gutter is one marker cell,
one gap, at least four right-aligned digits, and one trailing gap. It grows
with the document line count and contracts on very narrow panes; numbers off
removes it. The diagnostic lane is intentionally blank until revision-tagged
spelling and diagnostic producers are implemented.

### File picker preview design (planned; source comparison)

Flow Edu (python-edu/flow-edu, revision 6ff7a9a) uses a progressive
breadth-first scan, bounded path storage and a worker with revision-tagged
results (src/tui/science_file_scan.zig, science_file_picker_worker.zig).
It reads only the first 12 KiB for a selected file preview and excludes
binary data; its content search is a distinct ripgrep worker
(science_content_worker.zig). It has a shared split presentation but serializes
scan/rank/preview work in the filename worker. Its gutter uses a four-digit
minimum and three additional cells with symbols enabled (editor_gutter.zig).
Helix's helix-term/src/ui/picker.rs (upstream master, inspected 2026-12-22)
reuses already-open documents, otherwise opens and caches preview documents
with a 10 MiB per-file limit and asynchronous syntax highlighting. Nucleo
provides incremental fuzzy matching. Edutor does not adopt fuzzy matching or
copy either implementation.

Keep the existing contextual directory completion worker (app/paths.rs)
and shared selection and matching policy. Extract a reusable picker session:
list geometry, focused/marked item identity, query, result navigation and
preview surface. Distinct providers supply single-directory entries,
breadth-first names/paths from Working directory or Home, open buffers and
content hits (path plus line/range). Start recursive traversal only when
requested; reuse the indexed paths while the query changes. Respect ignore
rules and exclusion limits; explicit paths remain available. No background
Git calls. All share stable natural ordering and the existing file rank;
content matching can use literal/regex searches rather than filename ranking.

Use a separate bounded preview worker with latest-only pending requests and
generation/identity checks; stale completions cannot repaint the view.
Read at most an initial 16 KiB, at most 64 visual rows, off the UI thread;
non-regular files and binary content receive a concise explanation, never
a full document or a device read. Prefer the snapshot for unsaved open
buffers. A small byte-bounded LRU cache may be added after measurement,
invalidated by file metadata or document revision. Content hits need bounded
context around the hit, not a second full-file scan. The shared painter
draws list and preview in both frontends. Preserve Space toggle and Enter
behavior, and hide/toggle preview on narrow windows. Initially plain text;
optional visible-range syntax coloring later, never eager LSP per preview.

Validate rapid focus changes, cancellation, stale results, open unsaved
documents, very long/binary files, ignored paths, large directory trees,
bounded memory and first-result/preview latency before expanding the feature.
No performance comparison is claimed without comparable benchmarks.


### Contextual Open preview (first implementation)

The existing Open argument list supplies the focused path. The editor owns
one preview scheduler across picker sessions. There is at most one running
read and one replaceable pending source; a different key invalidates the
published result. The key contains an absolute lexical path and, for ready
open documents, the document revision. The worker shares a cheap immutable
TextBuffer root and returns bounded plain text; no disk I/O or canonicalization
on the input/render path. Open documents reached via path aliases are not
yet identified as the same buffer for preview; direct opening retains its
existing stronger identity checks.

Unopened files are checked for regular-file type before and after open;
final-component symlinks are refused for preview, not for explicit opening.
Unix uses nonblocking/no-follow flags via libc. The byte limit is 16 KiB and
the preview has at most 64 content rows; a partial UTF-8 suffix is discarded,
and binary or invalid UTF-8 is reported. Existing in-flight reads are not
forcibly interrupted; they cannot publish for an obsolete request, and the
next read is the most recently requested one. No file cache or syntax
highlighting is introduced.

Frame geometry and painter own the split, including mouse exclusion of the
preview pane. Header and footer span both panes. Wide Open windows (90+
columns, 12+ rows) show the split; smaller ones show the existing list.
Preview starts on keyboard or mouse focus. Recursive providers, content-hit
context, optional preview toggling, caching and performance measurements
remain future steps.

### Read-only fallback after invalid UTF-8

The existing progressive viewport worker remains alive after the independent
snapshot builder reports invalid UTF-8. OpeningView constructs a bounded
display-only page (at most the existing 40 rows of 512 source bytes each)
with lossy UTF-8 decoding, newline separation and a clipped-row marker.
Its temporary read-only document reuses shared grapheme navigation and
layout. It never becomes a Ready buffer or supplies coordinates to the
source journal. Page movement uses the original verified byte viewport;
cursor/selection state is local and resets with a new page. Source line
numbers are shown only when known. Source invalidation stops browsing.
Only a verified UTF-8 snapshot may enter the editable handoff. A failed
opening cannot receive more deferred actions; recovery retains the original
FIFO if it includes edits. No complete transcoding or extra whole-file
allocation is introduced.

### Raw index, progressive frame retention and timings

After invalid UTF-8 has been reported, the independent preparation worker
counts LF bytes in 1 MiB blocks, verifying the source before and after the
scan. It shares only the finished sparse prefix index (8 bytes per MiB
plus the vector header and final count). The viewport thread resolves an
arbitrary line anchor with at most one block of additional scanning,
including EOF, and republishes coordinates for the same request without
resetting the read-only page's selection. The index never enables source
editing or charset conversion. Existing coalesced viewport requests keep
priority. Ordinary UTF-8 opening does not run this second scan.

While awaiting asynchronous motion, the common screen retains the
previous viewport with its old coordinates; hit-testing of pending
frames is rejected. First-frame valid regions can become interactive
before snapshot adoption, with exact source line labels before edits.

Optional EDUTOR_TIMING instrumentation measures common application
milestones and emits one record on buffer close, not during rendering.


### Shared built-in theme selection

The typed setting carries a built-in theme identifier. The application
resolves it to a semantic RGB palette on each shared frame. A selected
theme argument temporarily overrides only that frame's palette; the
existing settings invocation commits and persists the identifier.
Neither renderer selects themes independently, and no document revision,
layout, or editing state depends on the theme. Existing role colors for
Edu Dark are preserved. User TOML theme discovery, inheritance and live
reload are a separate future increment; syntax and diagnostic roles
will be introduced alongside those features.

### Document search core

`src/search.rs` is separate from list/picker matching: it searches editable
text, not catalog labels. `Scope` captures the normalized union of original
nonempty selections or the full snapshot, tagged with document version.
`Literal` compiles a KMP failure table and visits bounded UTF-8 pieces
with pattern-sized working storage; matches retain original byte offsets.
The bounded collector returns an explicit completion/cancel/limit state.
The application must schedule scans off the UI thread, cancel and discard
obsolete query/revision results, and prioritize visible-region feedback.
The present core does not yet schedule jobs or paint highlights.
Complete valid matches can become existing `SelectionSet` values;
replacement uses the ordinary document transaction path. Future regex
and additional scopes should maintain these same safety boundaries.

The shared application `app/text_search.rs` owns the current search,
previous accepted session, editable input/history and one cancellable
worker. Worker completion is accepted only if its cancellation flag
is still clear; a superseding field edit cancels the old job before
starting the latest. The current snapshot is validated against active
document identity/revision on dispatch, tick and display. The screen
copies only matches intersecting displayed rows. The shared painter uses
the dedicated document_match theme role independently of menu_match.
Real selection and search can overlap: matching selected glyphs retain
the document match foreground and blend the selection background equally
with the underlying normal/current/ruler background. Other selected
glyphs are unchanged. No frontend owns a separate search or replacement path.

### Zero-document start screen and tutorial

The Editor owns home focus only when no document exists. Its frame carries
a Home model distinct from document rows and overlays. Common cell-grid
geometry handles focus visibility, clipping and mouse hit testing; the
shared painter renders the same actions in GUI and TUI. A theme panel
offset from center (20% of its width left, 25% of its height up, 15% wider
than the first design) separates action labels from right-aligned effective
shortcuts;
one full-row focus band, generous spacing and a compact small-window
fallback share the same click geometry. Decorative rows are not actions.
Standard global key dispatch and palette handling remain active. The five home actions
invoke existing document creation, path argument picker, F1 Help, profile
cycling or the new tutorial command.

The tutorial lives at `runtime/tutorial/tutorial.txt` and is embedded at
compile time verbatim. It started as upstream Helix text and is being
manually adapted; the five introductory chapters use Edutor-specific
instructions and statically verified line numbers. Transitions land two
lines below the lesson title; the remaining Helix text is a marked reference appendix. The previous generated Edutor lesson
template, dynamic route calculations and profile-specific columns are
superseded; separate profile-specific tutorial resources are planned instead.
The student can edit a temporary scratch copy, but cannot save
it; file lessons use other documents. Authors edit the source directly and rebuild. No automatic rewriting of its
text or active keymap is performed. Release packages carry the source text,
license and origin information in `tutorial-source/`.
