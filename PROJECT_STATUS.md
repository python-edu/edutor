# Project status

## Version 0.0.7 — ordinary save, external changes and centered help

- [x] Project named Edutor.
- [x] Consolidated requirements and proposed modular architecture.
- [x] Authoritative local repository and public GitHub repository
  (https://github.com/python-edu/edutor).
- [x] Rust toolchain installed and checked in the assistant development environment.
- [x] Minimal Cargo package containing a library and thin executable.
- [x] Native Linux x86_64 debug/release builds verified.
- [x] All three CLI integration tests passed.
- [x] User integrated and pushed version 0.0.1 (commit 2fb1e7b).
- [x] Initial storage experiment: Ropey versus sparse-indexed file rows.
- [x] General-purpose piece-oriented buffer experiment and multi-gigabyte tests.
- [x] Viewport-first opening and scrolling with background copy/index experiment.
- [x] Early local edits, stable-backing handoff and conflict recovery experiment.
- [x] Production immutable piece-tree text storage, checked byte/line coordinates,
  atomic batched edits, one-pass snapshot preparation and private backing lifetime.
- [x] Document identity, checked directional multiple selections, atomic
  transactions, saved-state tracking, position maps and grouped Undo/Redo.
- [x] Shared logical movement, directional selection and basic editing commands,
  stable operation IDs, Unicode extended-grapheme boundaries and counted history.
- [x] Production progressive opening, bounded provisional browsing, early
  local edits and chronological history handoff into the ordinary document.
- [x] First interactive terminal UI, opening-state coordination, basic layout,
  provisional Classic keys, mouse, resize, F1, guarded exit and safe export.
- [x] First ordinary Save/Save As lifecycle, checked external reload/conflict,
  centered help overlay and real Git/IPython invocation tests.
- [ ] Final key sequence dispatch, full display-coordinate rules, shared
  picker, TOML configuration, multi-view support and cross-platform tests.

## Verification of 0.0.5 (historical)

Base commit for 0.0.5: 3e458c1.

On Linux x86_64, Rust 1.100.1:
- `cargo fmt --check`: passed.
- `cargo check --offline`: passed.
- `cargo clippy --offline --all-targets -- -D warnings`: passed.
- `cargo test --offline`: passed (15 text unit tests, 20 document unit tests,
  17 command unit tests, 10 opening unit/integration tests and 3 CLI tests;
  65 total).
- `cargo build --offline --release`: passed.
- Release binary executed with no arguments, --version and --help: passed.

The production text, document, command and opening cores are tested on Linux. The dependency-free
experiments 2–4 retain their preceding verified results. Experiment 1 was not
rerun because Ropey is not available in the offline Cargo cache; its recorded
results are unchanged. No interactive editor UI or other OS runtime behavior
has been tested yet.

## Storage experiment 1

The two experimental backends produced identical full output after 1,000
edits on 100k, 1M and 10M physical rows (three runs per backend per size).
At 10M rows (798,141,430 bytes), median peak process RSS was 1.69 MiB
for the file-row prototype and 879.93 MiB for Ropey.

See [experiment results](experiments/storage/RESULTS.md), reproducible source,
runner and raw results. Ropey is a dependency of the separate experimental
package only. At that checkpoint the production editor was dependency-free. The root
Cargo formatting, check, Clippy and three existing tests still pass.

The file-row prototype is not a general editing buffer. Do not select or
integrate it as the final engine solely on these measurements.

## Additional accepted requirement

The built-in interactive tutorial is required for all three profiles, with
original exercises and visual, non-textual exercise markers. It is specified
in REQUIREMENTS.md and ARCHITECTURE.md; implementation is pending until the
shared command and presentation systems are available.

## Storage experiment 2

The isolated dependency-free persistent AVL piece tree passed six unit tests,
including 3,000 random range replacements, retained revisions, UTF-8 chunk
boundaries and external modification of an original after copying it.
Four large-file trials (100k, 1M, 10M, 30M rows) verified every output byte
after 1,000 edits each. At 30M rows (2,370,000,000 input bytes), peak process
RSS was 9.75 MiB, open/index 20.458 s, 1,000 line reads 76 ms, 1,000 edits
135 ms and streamed save 17.202 s. One run per size; no fsync or cache control.
See [experiment results](experiments/piece-buffer/RESULTS.md).
Root Cargo checks, three CLI tests, and Linux release build still pass.
This experiment does not change the editor version or production dependencies.

## Storage experiment 3

The independent progressive opening experiment exercises raw viewport retrieval
during background copy/index and high-speed relative scrolling and byte jumps,
including beyond the index frontier. All six unit tests and both final workload
sizes were checked. At 30M rows the first raw viewport took 1.454 ms; 356/360
rapid scroll requests met their 8.333 ms deadline, all 120 distant jumps
beyond the index met their 16.667 ms deadline, and the 1,000-scroll burst
landed on the exact final row. Copy/index joined at 12.822 s. See [experiment results](experiments/progressive-open/RESULTS.md)
for timings, missed updates, full snapshot verification and limitations.
This is not terminal rendering or a production editable file lifecycle.

## Storage experiment 4

The isolated early-edit experiment reuses the piece tree and progressive
viewport through local package dependencies. It passed eight unit tests
and full-file verification on 1M and 30M rows. On the 2.37 GB source the
first local edit took 1.942 ms before any published copied bytes; 1,000 local
edits took 4.921 ms, a distant local edit 0.206 ms, and the prepared revision
adopted pending changes in 3.728 ms. The full output matched the independently
computed bytes. External modification and recovery roundtrip tests passed.
A reflink capability probe was unsupported on the test workspace.
See [experiment results](experiments/early-edit/RESULTS.md).
These are bounded local editing and preparation proofs, not a fully rendered
or production-safe document lifecycle.

## Production text core (0.0.2)

The shared `src/text/` module now contains the dependency-free immutable
piece tree, checked byte ranges and byte/line coordinates, local and batched
edits, chunk streaming, one-pass private disk snapshot/copy with cancellation,
and automatic backing cleanup after the last revision. Fifteen production
text unit tests cover Unicode, CRLF, 3,000 randomized edits, balanced insertion,
large single and multi-line ranges, cross-thread snapshots, cancellation,
source changes, invalid input and snapshot lifetime. The three CLI tests
still pass. The executable remains a development status/help/version tool.

Production-buffer results (Linux x86_64, Rust 1.100.1, release profile,
one trial per generated 79-byte-row fixture):

| Rows | Input bytes | Complete snapshot + index (ms) | 1,000 reads (ms) | 1,000 batched edits (ms) | Stream save (ms) | Peak process RSS (MiB) |
|---:|---:|---:|---:|---:|---:|---:|
| 100,000 | 7,900,000 | 37 | 53 | 72 | 42 | 3.48 |
| 1,000,000 | 79,000,000 | 357 | 54 | 114 | 352 | 3.93 |
| 10,000,000 | 790,000,000 | 1,081 | 49 | 123 | 656 | 5.74 |
| 30,000,000 | 2,370,000,000 | 3,343 | 50 | 124 | 4,568 | 9.88 |

Every byte of all four outputs matched an independent row oracle; the
private snapshot was released only when the last revision was dropped.
The raw results and reproducible benchmark are in `examples/`. Cache state
was uncontrolled, input was generated just before each trial, and peak RSS
excludes the OS page cache. Stream save is not atomic save or fsync.
These are full-buffer preparation times, not first-render latency.
Progressive UI opening and safe early-edit integration are still pending.

## Production document core (0.0.3)

The new `src/document/` module uses the unchanged production text API. Tests
cover primary/directional selection normalization, atomic multi-selection
edits, stale/read-only rejection, boundary affinity and inverse maps, 500
random mapping plans and 300 randomized multi-selection transactions checked
against independent references, no-op edits, grouping and save boundaries,
history limits, revision exhaustion and Undo/Redo. The production integration
test uses distinct selections and all edits in one transaction on disk-backed
documents, then verifies every byte after Undo and Redo independently.

| Rows | Input bytes | 1,000 selections/edits (ms) | Undo (µs) | Redo (µs) | Peak process RSS (MiB) |
|---:|---:|---:|---:|---:|---:|
| 100,000 | 7,900,000 | 75 | 6 | 5 | 3.73 |
| 1,000,000 | 79,000,000 | 172 | 6 | 5 | 3.98 |
| 30,000,000 | 2,370,000,000 | 112 | 5 | 6 | 9.57 |

One run per generated fixture, cache uncontrolled, same Linux/Rust release
environment as the preceding benchmark. The batch timing includes selection
and edit-plan construction; Undo/Redo timings include the history operation,
not full verification, terminal drawing or remapping all open views.
All three trials produced correct complete original and edited byte output.
See [raw results](examples/document_results.txt), and BUILD.md for reproduction.
The future config will expose history limits; the current defaults are
provisional and not a strict byte budget.

## Production shared command core (0.0.4)

The shared operations work on the existing document API, with Unicode grapheme
movement, logical line and word motion, directional and repeated line selection,
character searches, insertion, deletion, and counted Undo/Redo. Tests verify
combining marks, emoji, CRLF, Unicode chunk context, preferred logical column,
word/WORD boundaries, multiple cursors, derived edit ranges and history.
There is one narrow build dependency: unicode-segmentation 1.14.0
(MIT OR Apache-2.0). It has no normal transitive dependencies.

After preparation of the real production disk-backed buffer, the command
benchmark executes 4,000 operations with independently expected anchor/head
positions, including 1,000 line jumps distributed across the document.

| Rows | Input bytes | Total for 4,000 (ms) | P95 (µs) | Maximum (µs) | Peak process RSS (MiB) |
|---:|---:|---:|---:|---:|---:|
| 100,000 | 7,900,000 | 203 | 213 | 1,844 | 2.06 |
| 1,000,000 | 79,000,000 | 177 | 185 | 1,517 | 2.05 |
| 30,000,000 | 2,370,000,000 | 213 | 200 | 1,881 | 7.11 |

All 12,000 results matched; no measured command exceeded 16 ms. Linux x86_64,
Rust 1.100.1, release profile, one generated fixture per size, uncontrolled
cache state, no rendered output. The benchmark excludes file preparation from
command latency; full snapshot preparation at 30M rows took 2.992 s.
See [raw results](examples/command_results.txt). This is not a guarantee of
interactive latency on all inputs, exceptionally long physical lines, or
other platforms.

## Production progressive opening (0.0.5)

Opening now works through the production text/document/command cores, not the
experiment crates. It publishes verified provisional frames ahead of full
copy/index work and supports local edits before preparation, even beyond the
index frontier. Source identity, original captured bytes, chronological
Undo/Redo and view-coordinate transfer are checked at handoff.
Tests include rapid request coalescing, jump alignment, exact CRLF/Unicode,
empty files, multiple regions and chronological history, source changes
after snapshot, rejected clipped/overlapping ranges, resource boundaries,
failure of preparation, cancellation and private-backing cleanup.
No new third-party dependencies.

Final release benchmark, generated 79-byte rows, one trial per size:

| Rows | First raw viewport (ms) | First local edit (µs) | Viewport P95 (ms) | Slowest viewport (ms) | Peak RSS (MiB) |
|---:|---:|---:|---:|---:|---:|
| 100,000 | 0.841 | 15 | 1.047 | 47.621 | 2.92 |
| 1,000,000 | 1.197 | 18 | 1.130 | 9.524 | 3.04 |
| 30,000,000 | 1.382 | 23 | 0.537 | 11.244 | 8.64 |

At 30M rows (2.37 GB), both first and distant local edits took place before
any published copied bytes. The distant edit itself took 8 µs; the separate
distant viewport lookup is not included in that edit time. Of the 240 scheduled
requests, 237 occurred while copying and 68 of the absolute jumps addressed
positions beyond the current copy frontier. The 1,000-scroll burst landed at
the correct anchor in 533 µs, and handoff of both edited ranges/history took
277 µs. Every scheduled frame and all bytes of the full original after Undo
and edited document after Redo matched the reference on all three fixtures.
The final trials recorded one request above 16 ms on the 100k-row fixture
(47.621 ms); none on the 1M- or 30M-row fixture. Earlier development runs
also had occasional misses, so these measurements are not a universal
latency guarantee. OS cache state was not controlled; reported RSS excludes
OS page cache. This is a raw viewport and local command test, not terminal
input-to-render latency. See [raw results](examples/opening_results.txt).
The ready snapshot was observed after 3.039 s in the paced 30M-row workload,
not an exact copy completion time.

Current opening limits and handoff policy are described in ARCHITECTURE.md.
Early edits are bounded to captured complete rows; clipped or uncaptured
context, joining across an outer region boundary and full-document commands
cannot be edited until ready. Each early command forms one history entry,
not a timed typing group. Recovery export is explicit and lossless for the
captured current text; recovery import UI and crash-durable auto-recovery
are not yet implemented.

## Interactive terminal preview (0.0.6)

Base commit: 4073f16374ded4e2a8c79d5fba7f69520ec1e285.

Linux x86_64, Rust 1.100.1: formatting, offline check, strict Clippy, 69 Rust
tests (62 library, 4 UI, 3 CLI), native release build and PTY smoke tests passed.
Real-terminal escape events are decoded through Crossterm; input is batched
without dropping accepted commands. The first implementation of the default
event source failed the 1,000-arrow test; the Unix use-dev-tty backend fixed
that regression. See [PTY measurements](examples/terminal_results.txt).
Only Linux was executed; Windows/macOS remain unverified. For the 30M-row
(2.37 GB) fixture the first viewport was observed after 17.790 ms, row 1,001
appeared in output 10.322 ms after sending 1,000 Down events, and the final
prepared document reported cursor line 1,001 after 9,806.403 ms from that
burst. Early editing was observed, Undo/Redo worked after handoff, and export
size and prefix matched. These PTY measurements include test polling and are
not a physical display latency guarantee.

In 0.0.6 Ctrl+S was export to a new file, not ordinary Save. The original
is unchanged; exported copies do not clear the dirty indicator. The
first UI has no final profiles, clipboard integration, visual wrap,
multi-view, file picker, language or configuration features. Opening may
defer edits outside safe captured context. Crash-durable recovery and
recovery import remain pending. Large document snapshots need disk space.

## Version 0.0.7 verification

The delivered 0.0.6 archive was applied to GitHub commit 4073f16 (0.0.5);
the 0.0.7 update includes cumulative changed paths from that commit.
Linux x86_64 Rust 1.100.1: fmt, check, strict Clippy, release build and 71
Rust tests (63 library, 5 UI, 3 CLI) passed. See the PTY results in
[examples/terminal_results_007.txt](examples/terminal_results_007.txt).
The first real Git and IPython %ed -x invocation tests passed; the tests
compare current Classic behavior and actual files, not future TOML options.

Save As is currently a typed path with Tab to reuse the current name.
The full picker and final colon commands are pending. Ctrl+Shift+S depends
on terminal support; F2 is a temporary fallback. External reload resets
old history, and coarse metadata checks cannot guarantee protection from
arbitrary concurrent writers in every filesystem race. See ARCHITECTURE.md.
No Windows/macOS runtime tests. No new dependencies.

## Version 0.0.8 verification

Base GitHub commit: cfbf755009b951a08faa0ebbf5e92a509cc25f0f.

- First usable subset of Classic, Helix2 and Vim with F4 cycle, shared command
  engine, grouped aligned F1 help, and delayed prefix hints. F3 is a temporary
  terminal-portable palette key; F2 is a temporary Save As fallback.
- Multiple actual open buffers from the command line, per-buffer state and
  independent Undo/Redo, external reload while inactive, dirty indicators,
  title-strip mouse switching and guarded close/quit-all.
- Edu Dark UI colors based on the user's existing Flow Edu palette; explicit
  color output takes precedence over caller NO_COLOR. No syntax coloring yet.
- Linux x86_64 Rust 1.100.1: fmt, check, strict Clippy, release build and 73
  Rust tests (64 library, 6 UI, 3 CLI). Real PTY tests passed with two startup
  buffers, independent edit history, profile cycle, aligned/help filtering,
  save-as target protection, multiple dirty documents and Cancel, and actual
  Git and IPython callers. Single-file/empty launch remain separately tested.
- The 1M- and 30M-row PTY tests passed with the large file and a second small
  file open. The 30M-row / 2.37 GB fixture produced its first viewport after
  14.166 ms and row 1001 after a 1000-arrow burst in 10.810 ms. The prepared
  cursor was observed after 3542.697 ms from the burst. Early edits, Undo/
  Redo, edits during asynchronous save and full-byte saved equality passed.
  Timings include process startup or test polling as applicable; cache state
  was uncontrolled. See [30M results](examples/terminal_results_008.txt)
  and [1M results](examples/terminal_results_008_1m.txt).
- Centered help layout inspected from real PTY output at 42×12, 80×24 and
  100×28 cells; ordinary rows align, narrower layouts wrap/scroll.

Limitations: Classic is still provisional and does not have the full
selection-first shortcut parity; Helix2 and Vim have their initial motion,
selection, edit and history subset rather than all final behaviors. Vim uses
the shared half-open caret model: end-of-line/word motions, find endpoints,
visual line reversal and some operators are not yet fully Vim-compatible.
No clipboard history, search, syntax, dictionaries, splits, complete picker,
TOML settings or persistent theme/profile selection yet. Save As is still a
typed path rather than a browsable file picker. Some key combinations depend
on the terminal protocol; numpad and Windows/macOS have not been tested.
No new dependencies.

## Version 0.0.9 verification

Local reference tree is the exact delivered 0.0.8 source update applied to
the prior verified GitHub base cfbf755. Direct remote verification of the
user's new commit was unavailable because of a certificate-chain error;
this update therefore uses the known delivered snapshot.

Quality-focused checkpoint; Select is the proposed short name for the
selection-first profile previously called Helix2. Mandatory release gate
Q01–Q07 is recorded in REQUIREMENTS.md.

- Linux x86_64 Rust 1.100.1: formatting, offline compilation/check, strict
  Clippy, release build, 77 Rust tests (66 library, 8 UI, 3 CLI). The matrix
  test exercised actual dispatch of all 98 canonical key bindings in the
  current static catalog: Classic 29, Select 39, Vim 30, with collision checks.
  This is a dispatch and core test, not 98 separately verified physical
  keyboard/terminal combinations.
- Actual release executable driven through a PTY: extended Kitty-format
  events (both Ctrl keys, press/release, held chords, explicit Shift and
  alternate shifted keys, three colon encodings, keypad numbers/count and
  cursor/navigation keys), legacy input, direct Ctrl commands from F1,
  F2 absence, F3 fallback, hint toggle, sorted g popup, RGB colors, cursor
  shape/reset and keyboard stack restoration. Data and lifecycle checks
  cover two buffers, new/open/reuse/save-as/close/quit/cancel, inactive reload,
  independent history, real Git and IPython callers.
- The 30M-row (2.37 GB) fixture with a second open buffer passed: first
  viewport 14.475 ms after process start, row 1001 observed after 10.717 ms
  from the 1000-arrow burst, prepared cursor after 5229.949 ms from the burst.
  Early editing, Undo/Redo, edit during save and complete byte equality passed.
  Timings include PTY/polling; uncontrolled cache state. See
  [PTY results](examples/terminal_results_009.txt).
- No new third-party dependencies. Used the same Edutor core rather than
  separate profile implementations or copying another editor.

Explicit supported scope: the initial released Vim subset includes dd, cc,
line-local dw and characterwise Visual mode. Removed/withheld Vim V,
e/E, f/F/t/T, generalized untested operator motions, :wq and premature
:w Tab picker behavior. F2 removed; Classic F3 remains palette fallback.
Save As takes a typed path; the real file picker is not yet ready. Final
profile parity, TOML, syntax, search, clipboard history, dictionaries, splits
and LSP are pending. The initial Vim subset is not a full Vim implementation.

The actual graphical Kitty app, physical keyboards/OS interception, Windows
and macOS were not run here. A legacy terminal that cannot report standalone
Ctrl or distinguish Ctrl+Shift+S/Ctrl+: cannot provide those events to
Edutor; the palette offers a portable alternative. Configuration remains
in-memory until TOML is implemented.

## Version 0.0.10 verification

The source update is based on the exact delivered 0.0.9 tree (not a fresh
unverified GitHub checkout). The approved selection-first name is EduSel.

- Classic Ctrl+L selects whole lines and each distinct press extends the
  range. Ctrl+K,K uses the existing shared line deletion command.
  Ctrl+digits (enhanced protocol) and Ctrl+U then digits (portable) supply
  the common count parameter; ordinary text entry is unchanged. Cancel,
  paste, and new mouse caret actions clear pending input.
- Ctrl+Q closes just the active document; :qa explicitly quits all.
  Dirty close asks Save/Discard/Cancel. Reported shortcut Repeat events
  are suppressed except for repeatable navigation. Ctrl+X is unassigned
  until cut is implemented.
- Normal/Visual cursor requests the active filename color (#A9AA92).
  Classic/Insert and terminal exit restore the terminal default color.
  Ctrl hints now name full shortcuts and subgroup continuations.
- Shared :select-lines [N] and :delete-lines [N] work in every profile.
  Vim V is still withheld; the palette supports line selection with Delete.
  No separate per-profile line editing implementation is introduced.
- :keys safely displays actual decoded events and paste length without
  invoking commands or modifying the buffer. This diagnoses input delivered
  by the terminal, not the physical keyboard itself. F3 then saveas remains
  the usable fallback if Ctrl+Shift+S or Ctrl+: is intercepted.
- Linux x86_64 Rust 1.100.1: fmt, check, strict Clippy, release build and
  79 Rust tests (66 library, 10 UI, 3 CLI). All 98 canonical key bindings
  passed dispatch/collision checks (Classic 29, EduSel 39, Vim 30).
  End-to-end PTY tests compare the same CRLF file bytes after selecting
  and deleting five lines in the three profiles; verify counted/repeated
  Classic shortcuts, immediate close, dirty close, Cancel, save, repeat
  events, ordinary typing and paste, cursor color/reset and diagnostic
  safety. The previous regression suite, including real Git and IPython
  callers, is retained.
- The extracted Linux binary is tested with a 30-million-row fixture
  and a second open buffer. See examples/terminal_results_010.txt for
  actual timings and full-byte verification. No added third-party
  dependencies.

The physical graphical terminal, OS interception, Windows and macOS
remain untested. Legacy repeat bytes may be indistinguishable from
separate presses. Unsupported OSC sequences may be ignored; OSC 112 resets
the configured default rather than an arbitrary previous dynamic color.
Save As remains a typed-path dialog. Full command availability across
profiles, TOML user-defined bindings, picker, syntax, dictionaries and
other planned functions are not complete; they are not advertised as ready.

## Next checkpoint

Preserve the release gate and shared stable operation IDs. Implement the
common picker and TOML-backed keymap and settings, exposing only tested
operations and retaining profile-independent editing semantics.

## Version 0.0.11 verification

- Full current REQUIREMENTS.md reread, amended for direct Classic key
  bindings, relative/absolute counts, paragraph navigation, scoped terminal
  key priority, exact modal grapheme endpoints, descriptive help and test
  fixtures. Core selection storage remains independent of profiles.
- Native Linux x86_64: cargo fmt --check, cargo check --all-targets,
  cargo clippy --all-targets -- -D warnings, cargo test (69 library,
  10 UI/binary, 3 CLI tests; 82 passed), release build.
- Extracted release executable validated in real PTY integration scenarios,
  including all previous regression tests, direct line deletion, keypad and
  modified arrow events, count/jump semantics, buffer cycling, Save As,
  both shifted-S encodings, Kitty enter/exit marker, real terminal cursor
  coordinates, Unicode and exact saved CRLF bytes after gl/d, word motions
  and find/till. Existing Git commit and real IPython %ed tests passed.
- 30 million rows: first visible viewport 15.918 ms, 1,000-arrow burst
  10.360 ms, full ready cursor 13035.676 ms. Early edits, Undo/history,
  Save As, edits during save and full byte comparison passed. Measurements
  are from this environment, not physical monitor timings or a guarantee
  on every machine. Raw output: examples/terminal_results_011.txt.
- Two substantial startup fixtures: editor-test.md (83 lines) and
  editor-test.py (84 lines; executed successfully using Python 3).
- Kitty's normal Ctrl+Shift+S action may paste the primary selection.
  The editor implements an opt-in conditional mapping marker. The README
  describes the user's terminal configuration and reliable F3 palette
  w filename fallback. Physical Kitty input/passthrough, particular user
  keyboard hardware, Windows and macOS runtime remain unverified.
- Paragraph traversal has a 20,000 synchronous scan-step budget; excessive
  paragraphs return a notice and leave the cursor unchanged, rather than a
  false destination or unbounded synchronous scan. Full async traversal,
  the final file picker (w Tab), full profile parity and editable keymap
  TOML are still pending. No new unrelated functionality exposed.

## Version 0.0.12 verification

- The previous checkpoint's word-selection acceptance tests used the wrong
  semantics; the user reported w/e equivalence and overlapping reverse word
  selection. The new exact expectations distinguish w/W with trailing spaces
  from e/E without them, and verify gl Esc b b d on the actual reported text.
  User-facing count syntax is N gg, not N g. No Git history rewrite.
- Shared Rust tests were run before the user-facing EduSel regression against
  the actual built executable, and that regression passed before Classic
  bindings were changed. For the final build: cargo fmt --check, cargo check
  --all-targets, cargo clippy --all-targets -- -D warnings, cargo test
  (70 library, 10 UI/binary, 3 CLI tests; 83 passed), release build.
- Extracted Linux x86_64 executable passed the regression suite in a real
  pseudo-terminal with Kitty protocol and legacy events; exact saved bytes
  after the reported gl Esc b b d, ww d, ee d, W/E/B, counted words, LF and
  CRLF, visible block cursor on the trailing space, and 10gg. Separate
  Classic navigation checks verify Ctrl+Up/Down, numeric-keypad equivalent
  arrow events, Ctrl+E h/l/s and uppercase H/L/S, absolute and relative counts,
  line selection and indentation deletion/undo. The earlier real Git
  commit and IPython %ed scenarios, Save As, independent buffers and
  terminal cleanup also passed.
- 30 million rows: first visible viewport 15.891 ms, 1,000-arrow burst
  10.303 ms, full ready cursor 8902.281 ms. Early edits, Undo/history,
  Save As, edits during save and full saved-byte comparison passed.
  Raw test run: examples/terminal_results_012.txt. PTY timings are not
  physical monitor latency or a hardware-independent performance guarantee.
- The unused paragraph-jump implementation has been removed. The Classic
  Ctrl+E line-navigation group displaces the prior unimplemented editing
  group proposals; reconsider future editing bindings before adding them.
- Full interaction parity, TOML keymap loading, final browsable Save As
  picker, actual physical keyboard layouts and GUI Kitty key interception,
  Windows and macOS remain unverified or pending. Kitty conditional maps
  require compatible installed version and user consent; no automatic
  modification to terminal configuration is made.

## Version 0.0.13 verification

- Shared till continuation now skips the previously excluded target when the
  same t/T is repeated. Adjacent matches, both directions, failed search,
  deletion and the reported Markdown table row are covered. Classic Ctrl+E
  h/l/s uses the same range-building operation as EduSel gh/gl/gs; the
  uppercase continuations were removed. Ordinary Shift-arrow behavior remains.
- Separate plain profile and colored modal status fields. The palette and
  Save As path input are shared, with a dark editable field, visible caret
  and clipped-path suffix. The w-filter shows only implemented save commands.
  Already saved named files are not rewritten. wq/wqa use the existing
  asynchronous save coordinator without discard prompts; a failed second
  save leaves both buffers accessible, and cancelling an unnamed save
  retains its text. Dirty-close decisions use s/d/c or Esc.
- F1 Classic displays actual command sequences and accepts Ctrl+: with all
  three tested Kitty encodings; colon also opens the palette inside help.
  Actual desktop keyboard interception remains outside the PTY test.
- Linux x86_64: cargo fmt --check, cargo check --all-targets, strict Clippy,
  cargo test (71 library + 10 UI + 3 CLI = 84 passed), release build.
  The extracted executable passed the ordinary PTY suite, including
  exact prior word/navigation regressions, save/close, external changes,
  real Git commit and real IPython %ed.
- The full browsable file picker, :wa, complete profile parity, persistent
  TOML configuration and platform-native Windows/macOS tests remain pending.
  The test archive contains only the executable, notices and two fixtures;
  installation packaging is not yet a production installer.
- Extracted Linux x86_64 archive additionally passed the 30,000,000-row
  scenario: first view 14.233 ms, 1,000-arrow burst 10.431 ms, full ready
  cursor 4851.060 ms. Early edits, Undo/history, Save As, edits during save
  and full saved-byte equality passed. These are local PTY measurements.
  Complete run: examples/terminal_results_013.txt.


## Version 0.0.14 verification

- Linux x86_64, Rust 1.100.1: formatting, all-target check, strict Clippy,
  72 library + 13 UI + 3 CLI tests (88 total), release build passed.
- Empty shared command palette, contiguous ranking and natural ordering,
  cyclic Tab/Shift+Tab completion, separate footer, no implicit execution
  of search results. Save As w plus space or direct w Tab still opens the
  guarded path input; q!/qa! are tested explicit discard operations.
- F1 palette and profile switch first; diagnostic and redundant palette-only
  line commands removed from F1. The technical key diagnostic remains
  available explicitly in the palette. Status fields use spaces rather than
  pipes and only mode names receive the stronger foreground colors.
- Classic count+direction selects through the same shared word/line
  operations as EduSel. Ctrl+Left/Right and Shift+Up/Down are canonical;
  Ctrl+L and redundant EduSel NORMAL modified arrows are removed.
  Shared operations, endpoint behavior, repeated selections, Kitty/legacy
  keyboard encodings and main/numeric keypad arrows were tested with exact
  saved-byte comparisons. Relative pure movement remains in the palette.
- Full ordinary PTY regression suite passed on the actual extracted archive,
  including real Git commit and real IPython %ed. 30M-row regressions passed
  with progressive opening, early editing and exact persisted bytes:

  ```text
large_preview: rows=30000000 first_view_ms=15.401 preview_before_ready=True burst_1000_ms=10.316 ready_cursor_ms=15420.770 full_ready_and_terminal_restore=true
large_early_edit: rows=30000000 early_mode_observed=True history_save_as_edit_during_save_and_full_byte_match=true
  ```

  Complete run: examples/terminal_results_014.txt. These are local PTY
  timings; full indexing can vary with CPU and disk load.
- Interactive TOML rebinding is specified but not yet implemented; no
  partial config UI is exposed. Full browsable picker, remaining profile
  parity, actual graphical Kitty/hardware/Windows/macOS testing remain open.

## Version 0.0.15 verification

- Linux x86_64, Rust 1.100.1: formatting, all-target check, strict Clippy,
  72 library + 17 UI + 3 CLI tests (92 total), release build passed.
- A single typed command/argument palette serves all three profiles, direct
  Save As and unnamed-document saving. w Enter saves immediately; w Space
  or w Tab shows Command w: plus an empty editable argument field. One
  common path provider handles open/save, natural contiguous filtering,
  cyclic Tab/Shift+Tab, ~/ expansion, navigating directories, and edited
  or explicitly typed new names. Save and exit protections are unchanged.
- F1 colon opens the same empty palette in EduSel and Vim. Auto-suggestions
  wait for a 250 ms idle interval; typing, explicit completion and valid
  command execution do not wait for the interval. Status layout has
  margins, home/relative path shortening, comment-colored labels, distinct
  modal text colors, right-aligned Ln and clickable F1, no byte field.
- Ordinary terminal regressions on the extracted Linux binary passed,
  including the new path/argument workflow, exact saved bytes, actual
  terminal caret locations, actual Git commit and real IPython %ed.
- Extracted package passed the 30,000,000-row (2.37 GB) scenario:

  ```text
large_preview: rows=30000000 first_view_ms=13.869 preview_before_ready=True burst_1000_ms=10.422 ready_cursor_ms=3368.701 full_ready_and_terminal_restore=true
large_early_edit: rows=30000000 early_mode_observed=True history_save_as_edit_during_save_and_full_byte_match=true
  ```

  Complete run: examples/terminal_results_015.txt. Timing is local PTY
  timing, not a promise for every disk or terminal.
- Contextual completion lists a single current/explicit directory, with
  a reported 50,000-entry limit and UTF-8 suggestions. The recursive
  project/Home picker, preview, mouse selection of picker rows, persistent
  TOML/keymap editing, full feature parity and native GUI-terminal/Windows/
  macOS runtime tests remain pending. The development archive is not the
  final installation package.

## Version 0.0.16 verification

- Linux x86_64, Rust 1.100.1: formatting, all-target check, strict Clippy,
  72 library + 18 UI + 3 CLI tests (93 total), release build passed.
- F1 uses the ordered quick help projection. Search in F1 or :shortcuts
  filters actual descriptions; Tab/Shift+Tab and plain arrows cycle choices,
  typing a matching shortcut after Tab selects it, Enter dispatches the same
  registered operation. Tested in Classic, EduSel and Vim, including
  Ctrl+modified arrow input during shortcut selection. Paired quick rows,
  no matches, exact cursor positions, Undo and saved contents verified.
- Enter on a directory completion opens its contents; cyclic Tab stays on
  the current level. The footer explains that distinction. Both open and
  save use the same path UI. No deliberate delay for intentional menus.
- Popup benchmark, 24 observations per version on the same small local
  directory fixture, input to visible matching results:
  0.0.15 median 304.8 ms, max 311.9 ms;
  final packaged 0.0.16 median 2.4 ms, max 7.3 ms.
  PTY receipt time, not physical GUI display time.
- The extracted Linux binary passed the complete ordinary terminal suite,
  actual Git commit and real IPython %ed, and the 30,000,000-row (2.37 GB)
  opening, rapid movement, early editing, Undo/Redo, save and exact
  byte-comparison regressions. See examples/terminal_results_016.txt.
- Full mouse row selection, recursive file picker, persistent user keymap
  configuration and unimplemented editing functions remain pending.
  Physical Kitty keyboard/paint and native Windows/macOS runtime
  validation remain open. No new text-editing operations in this checkpoint.

## Version 0.0.17 verification

- Linux x86_64, Rust 1.100.1: formatting, all-target check, strict Clippy,
  73 library + 20 UI + 3 CLI tests (96 total), release build passed.
- F1 and :shortcuts share logical Save (w, w filename, wq, wqa) and
  Insert (a, A, i, I) family ordering within the existing match rank in
  every applicable profile. Ordinary Quit ordering is unchanged; broad
  and exact searches are tested. Descriptions explain file naming,
  mode changes, command entry and counted motion with examples.
- Selected description and marker use #C0A2C0; actual matching text uses
  #C6C8A8, including when a result is selected. Shared menu metadata
  styles the searched column, not unrelated shortcut text. Tests verify
  the original grapheme ranges, actual terminal RGB runs, live query
  updates, cyclic selection and path completion.
- Extracted Linux package passed the complete ordinary terminal regression
  suite, actual Git and IPython callers, and the 30,000,000-row (2.37 GB)
  progressive opening, 1,000-scroll burst, early edits/history/save and
  exact persisted content regressions. First useful screen 13.859 ms,
  burst 10.407 ms. The same 24-observation local popup filtering
  benchmark had median 2.2 ms, max 2.4 ms. See
  examples/terminal_results_017.txt. These are PTY timings, not GUI paint.
- No new text-editing commands or bindings. Physical Kitty rendering and
  hardware, Windows/macOS runtime, mouse row selection, recursive picker
  and persistent keymap configuration remain pending.

## Version 0.0.18 verification

- Linux x86_64, Rust 1.100.1: formatting, all-target check, strict Clippy,
  73 library + 21 UI + 3 CLI tests (97 total) and release build passed.
- F1 and :shortcuts distinguish Search (live matched contiguous text) from
  Shortcut (entire row uses #E1B9DD, no individual match highlights).
  Help, palette and path completion share the styling. Footer spacing is
  separated from results. Leading action words group descriptions naturally
  within the original matching ranks, preserving Save/Insert order.
- F3 is no longer a palette key or listed as one. Existing Classic Ctrl+:
  and F1 palette access are unchanged. Tests check F3 is inert in the editor
  and F1, and all three supported Ctrl+colon encodings still work.
- Counted help shortcuts reuse the existing dispatcher. In EduSel and Vim
  count-only (5) and explicit (5l, 5h) move exactly five characters; selecting
  the opposite direction updates the visible row. Invalid 5r does not
  execute. Classic counted line selection deletes precisely the selected
  lines, with exact undo and save bytes. No new standalone shortcut.
- The extracted binary passed the complete ordinary terminal regression suite,
  real Git and IPython callers, and both 30,000,000-row (2.37 GB) scenarios:
  first useful frame 14.290 ms, 1000-scroll burst 10.286 ms, full ready
  cursor 14071.966 ms (environment-dependent); early edits/history/save and
  full byte match passed. Local path-filtering latency n=24 median 2.2 ms,
  max 2.2 ms. See examples/terminal_results_018.txt.
- Physical Kitty appearance/input, Windows/macOS runtime and planned
  configuration/keymap editor remain unverified. PTY protocol tests do not
  measure graphical GUI paint or key interception.

## Version 0.0.19 verification

- Linux x86_64: formatting, all-target check, strict Clippy,
  75 library + 23 UI + 3 CLI tests (101 total), release build passed.
- The portable interaction plan is recorded in REQUIREMENTS.md §2.1.1.
  `src/interaction/` now owns default binding IDs, descriptions, profiles,
  modes, typed palette metadata and search ranking, with no UI dependency.
  Curated quick help resolves stable catalog IDs rather than fixed keys.
  Catalog tests check ID uniqueness, prefix collisions and shared file
  command metadata. The existing terminal dispatcher is unchanged.
- Common Help and palette search prioritizes actual shortcut matches,
  respects independent case-sensitive paired actions, and switches column
  order only on explicit selection. Save/Close alternate descriptions
  do not duplicate operations. Muted warm-red confirmation mnemonics
  and exact palette fast paths are covered by the real terminal tests.
- The extracted Linux binary passed all ordinary terminal regressions
  (including Git and IPython callers) and both 30,000,000-row (2.37 GB)
  scenarios. Useful first frame 15.632 ms; 1,000-scroll burst 10.395 ms;
  final ready cursor 5,297.359 ms; early edits/history/save and exact byte
  match passed. Local path suggestion test (24 observations): median
  2.2 ms, max 2.3 ms. These are PTY timings, not GUI paint.
  See examples/terminal_results_019.txt.
- No new shortcut or editing operation was introduced. Runtime user TOML
  keymap loading, complete host-independent dispatch and an external
  adapter are not implemented. They are separate next steps, not newly
  exposed features. Physical Kitty input/appearance and native
  Windows/macOS runtime tests remain open.

## Version 0.0.20 verification

- Linux x86_64, Rust 1.100.1: formatting, all-target check, strict Clippy,
  77 library + 24 UI + 3 CLI tests (104 total), release build passed.
- Standard TOML user overrides for the supported normal-context actions
  in Classic, EduSel and Vim. Initial template, replacement (not aliases),
  normalized exact and prefix collisions, simultaneous swaps and protection
  of text entry and context grammar. An invalid edit retains the last valid
  map, with default recovery at startup. Existing configuration bytes,
  including personal comments, are never rewritten by this checkpoint.
- Effective keys drive dispatch, quick help, full shortcuts, counts,
  palette invocation labels and prefix hints. Tests compare every editable
  operation under the default binding and a deliberately reassigned key,
  including its applicable counts. Actual packaged PTY tests cover all
  profiles, old binding removal, new prefix, help execution, live invalid
  and corrected configurations, and return to defaults. A separate
  packaged PTY startup test verifies first-launch template generation,
  malformed TOML feedback and byte-for-byte unchanged user config.
- The extracted Linux binary passed all ordinary terminal regressions
  (including real Git and IPython callers) and both 30,000,000-row (2.37 GB)
  scenarios. Useful first frame 14.060 ms; 1,000-scroll burst 10.860 ms;
  final ready cursor 4118.168 ms; early edits/history/save and exact byte
  match passed. Local path suggestion latency (n=24) median 2.2 ms, max
  33.1 ms; a repeat (n=24) median 2.2 ms, max 2.2 ms. These are PTY
  timings, not GUI paint. See examples/terminal_results_020.txt.
- Protected ordinary/context keys (including F1/F4, Esc, count grammar
  and Vim operators), separately configurable Insert/Visual contexts,
  template synchronization on upgrades, the interactive :config shortcut
  editor and remaining settings are not yet implemented. No new default
  bindings or text-editing commands. Native Windows/macOS runtime,
  physical Kitty input/appearance, portable event boundary and adapters
  remain unverified or pending.

## Version 0.0.21 verification

- REQUIREMENTS.md §2.1.2 explicitly separates editing engine, interaction
  model, registry, normalized events, capability discovery and optional
  terminal protocols from future frontend rendering. §20.2 now requires
  complete menu workflows, not only isolated shortcut dispatch.
- The profile interpreter and its tests have moved to the library.
  `interaction/events.rs` contains host-neutral logical keyboard types,
  `interaction/input.rs` converts them into typed commands/host requests;
  the TUI adapter converts Crossterm events. No default shortcuts, palette
  appearance or editing operation changed. The default `tui` feature builds
  the executable; a no-default-features library build and 85 tests pass
  with no Crossterm in the dependency tree. An in-memory headless host
  applies equivalent counted delete operations and undo in every profile
  using the same interpreter and document engine.
- Linux x86_64, Rust 1.100.1: formatting, all-target check, strict Clippy,
  85 library + 18 UI + 3 CLI tests (106 total), release build passed.
  Terminal adapter tests cover modifiers, phase, shifted/alternate glyph
  forms and preservation of reported AltGr-modified Unicode events.
- All packaged PTY regressions passed, including Help and palette workflows
  in EduSel, Classic and Vim: reverse/forward cyclic selection, no match,
  search restoration, explicit destructive selection and ignored repeat
  Enter on dirty documents, identical palette entry from F1/direct keys,
  byte-identical restored terminal frame on cancellation and exact saved
  text. The actual Git/IPython callers and both 30,000,000-row (2.37 GB)
  scenarios passed. First useful frame 13.065 ms; 1,000-scroll burst
  10.417 ms; final ready cursor 2,103.176 ms; early edits/history/save and
  exact byte match passed. Local path suggestion latency (n=24) median
  2.2 ms, max 20.1 ms. See examples/terminal_results_021.txt.
- These are terminal protocol/output measurements, not graphical paint
  or a manual ergonomic acceptance. Native Windows/macOS, physical Kitty
  and other terminal layouts remain unverified. Positive per-feature
  terminal capability discovery, common host-independent menu state,
  contextual F1/F4/Esc mapping, interactive configuration, and GUI/browser
  adapters remain pending. No new defaults or independent GUI project.


## Post-0.0.21 specification draft

Updated requirements and architecture for equivalent TUI/GUI and automatic
launch selection. No Rust source or version changed. Compilation and runtime
verification are blocked in the current environment: cargo/rustc unavailable
and Rust distribution host DNS resolution failed. This is not a release.
