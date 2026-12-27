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

Historical requirement: original tutorial exercises and visual markers.
Superseded by the user's decision to begin with the verbatim Helix text
and manually revise it; see the newest tutorial checkpoint and current
REQUIREMENTS.md.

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

## Empty-window checkpoint (after the multi-file picker)

- No filename at startup now means zero documents. The global command palette,
  Help and profile selection work without a buffer; document-specific actions
  do not create one implicitly. No start screen is implemented.
- Help state and Help mouse activation belong to the application, not a document.
  Existing last-file close/quit behavior is retained for Git and IPython callers.
- Linux x86_64, Rust 1.100.1: release build, 108 automated Rust tests,
  86 terminal-free library tests, and all 25 ordinary PTY scenarios passed
  (including real Git and IPython and the new empty-window scenario in all three
  profiles). The earlier Rust 1.91.1 compatibility fix produces a deprecation
  warning for fetch_update on Rust 1.100.1; it is retained for compatibility.
  Large-file stress workloads and native Windows/macOS have not been rerun.
- The GUI and full common presentation boundary remain pending. The version
  stays 0.0.21 until a complete checkpoint is released.

## Shared-presentation checkpoint (pending compilation)

- The empty-window patch passed all 108 Rust tests and a release build on
  the user's Debian 13 / Rust 1.91.1.
- Moved viewport layout, screen model, menu presentation and theme to the
  terminal-free library. Unified popup geometry for drawing and hit testing.
  Shared menu styling preserves existing foreground/background colors.
- Existing layout tests move to the library; three new tests cover overlay
  geometry and menu marking/focus/search styles. No new shortcuts or GUI toolkit.
- At the user's request compilation and test execution are performed on their
  Linux system. This patch is verified only for clean application to the
  previous checkpoint; release build and all tests remain pending.


## Shared-application checkpoint (pending compilation)

- The shared-presentation checkpoint passed the user's release build and
  all 111 Rust tests (92 library, 16 binary, 3 CLI).
- The complete application coordinator, buffer/file lifecycle, Help, palette,
  picker, status and keymap loading now belong to the terminal-independent
  library. The TUI adapter translates host events, paints shared frames and
  owns its event loop. GUI and automatic host selection are still pending.
- Added two headless application tests and one terminal event adapter test.
  Expected count: 109 library, 2 binary, 3 CLI (114 total).
- No new shortcuts, start screen, appearance changes or version bump. At the
  user's request, compilation and execution of tests are left to their Linux
  environment. Patch application is checked against the previous checkpoint.


## Launch-selection checkpoint (pending compilation)

- The shared-application checkpoint passed the user's release build, all
  114 Rust tests and all 109 terminal-free library tests on Rust 1.91.1.
- The executable now separates CLI parsing, automatic frontend selection and
  frontend initialization. Explicit overrides, ambiguity handling, filename
  preservation, and diagnostic-only commands work through that boundary.
  Interactive and SSH launches select TUI; detached launches select GUI.
  The GUI renderer is not implemented; such launches report unavailability
  rather than silently switching frontends. No new dependencies.
- Added six platform-independent launch unit tests, one Unix native filename
  test, and four CLI subprocess tests. Expected Linux counts: 109 library,
  9 binary, 7 CLI (125 total), plus 109 terminal-free library tests.
- No changes to editing, existing profiles, appearance or startup document
  behavior. Version remains 0.0.21. Compiling and test execution are left to
  the user's Linux environment. Native Windows/macOS, actual GUI and new SSH
  workflows are unverified.


## Experimental desktop checkpoint (pending compilation)

- The launch-selection patch passed the user's Linux release build and all
  125 tests (109 library, 9 binary, 7 CLI).
- Added optional `gui` feature using pinned winit, softbuffer and cosmic-text.
  These were selected for native logical input, cross-platform software
  buffers, and system font shaping without importing an external editor.
  Default `tui` builds remain supported. The combined binary selects GUI
  automatically when detached, or explicitly via `--gui`.
- Extracted the existing cell painter into the shared library, with terminal
  and pixel canvas adapters. One application, normalized input dispatch,
  palette, file picker, theme, geometry, paint sequence and quit workflow.
  No GUI toolkit widget duplicates or new keybindings.
- Added three library tests (shared painting and guarded native close), two
  GUI adapter tests, and separated CLI tests that require the GUI-disabled
  build. Expected Linux counts: 112 library, 11 binary, 7 CLI with `gui`
  (130 total); 112 library, 9 binary, 9 CLI without `gui` (130 total).
- At the user's request no compilation or runtime tests have been executed
  here; patch application checked only. Cargo.lock needs to be resolved on
  the user's machine for the new optional dependencies and retained. The
  first native GUI is experimental: font fallback/DPI, IME composition,
  Ctrl/AltGr combinations, pointer and scroll behavior, large-file GUI
  performance, clipboard integration, application launchers and native
  Windows/macOS remain incomplete or untested. Version remains 0.0.21.


## Explicit clipboard checkpoint (user-tested)

- Native GUI passed the user's Linux release build and all 130 tests with
  the explicit u32 raster-color type fix; imported their resolved Cargo.lock.
  Manual keyboard operations and tiled/fullscreen resizing work in i3.
  Free mouse-driven window resizing is managed by i3; native mouse editing
  and geometry changes on other desktops remain to be verified.
- Added shared explicit clipboard operations (copy, cut, system/internal
  replace and before/after paste) through the binding registry and palette.
  A text-only arboard adapter is lazily initialized for both native hosts;
  the terminal-free library depends only on the injected interface.
- Four headless tests exercise cross-profile copy/paste, external changes,
  internal use without an OS clipboard, cut/Undo, grapheme-relative paste,
  and literal clipboard entry into the command palette.
  User confirmed 116 library, 11 binary, 7 CLI (134 total) after correcting
  the obsolete Ctrl+x negative assertion.
- This increment does not yet capture deletions and changes into the
  internal clipboard, nor implement structured paste/history UI.
  Native clipboard calls are synchronous and not yet platform-tested.
  No mouse/window behavior changes or version bump. Patch application
  checked only; user compiles and resolves the additional dependency.


## Clipboard history checkpoint (user-tested)

- Checked REQUIREMENTS.md sections 5, 7 and 9.3. No named registers and
  no invented default Classic shortcut: :history via its palette; Space h
  in both modal profiles. Reuse shared list ordering, visible window,
  filtering, overlay geometry and focus styles.
- Explicit copy/cut, observed system paste and the effective original
  ranges of successful ordinary delete/change commands enter one
  application history. Capture also covers accepted early edits and
  deferred commands; Undo/Redo, unchanged and rejected edits do not add
  records. System clipboard remains untouched by ordinary deletion.
- History is bounded to 100 entries/64 MiB of text; deduplicate consecutive
  values, protect pinned entries, warn on refused capture, filter
  a bounded 512-character preview and source, paste original multiline
  payload, pin/unpin, remove, clear unpinned, keyboard/mouse focus.
  Source labels distinguish copy, cut, deletion and system content.
- Remaining clipboard requirements: structured multi-range distribution
  and linewise semantics, configurable synchronization, history settings
  and optional pinned persistence. External changes are observed only on
  explicit paste. Native reads/writes still synchronous.
- Five new tests and an extended early-edit test; user-confirmed count with gui:
  121 library, 11 binary, 7 CLI (139 total). User compiles and tests;
  no new dependency or version change.


## Clipboard history usability correction (user-tested)

- Manual GUI screenshot showed a large history of individual deleted
  characters and gaps in vertical overlay borders; TUI also reported
  visually odd. Requirements sections 7 and 9.3 remain authoritative.
- Neighboring single-grapheme deletions with one caret, same direction
  and coordinate space and <= 2 seconds between edits now extend one
  history entry in source order. Multi-selection, explicit range/count
  deletion, movement, other actions, focus changes and pins delimit runs.
  Bound cumulative entry extension to 8 KiB; larger runs continue in a
  fresh entry. Preserve the last actual deletion in the internal clipboard,
  and preserve pinned entries and the system clipboard. No Undo grouping
  change.
- Shared picker displays at most 12 results at a time; it remains
  scrollable and keyboard/mouse navigable, with visible whitespace-only
  previews, aligned source labels, pin color and focus position. GUI
  draws the six shared widget box-drawing glyphs with connected cell-edge
  strokes (document text stays font-rendered).
- Four additional library tests and one GUI raster test: expected with
  gui 125 library, 12 binary, 7 CLI (144 total), confirmed by the user. Patch applies on a clean
  previous checkpoint. No dependencies or version changed; compilation
  and both visual frontends require user testing.

## Shared overlay footer and open-line operations (pending user test)

- Requirements 5.4, shortcut table, 7 and 14.1: restore open-line operations
  in EduSel/Vim (o/O) and Classic (Ctrl+Enter/Ctrl+Shift+Enter).
  Palette fallbacks: `:line-below`, `:line-above` (Classic opens the
  palette with Ctrl+:). Stable IDs are exposed by the shared shortcut catalog.
- One shared transaction planner for Enter, open above and open below.
  Keeps LF/CRLF convention, existing indentation, multiple-caret
  deduplication on the same physical line, and original selections for Undo.
  Initial bounded Python and TOML indentation fallback, independent of LSP;
  syntax-aware multiline parsing, full language configuration and all
  remaining indentation keys are still pending.
- A common presentation footer helper separates controls from results
  with a blank row, including history, help, palette and file prompts.
  History reserves vertical space for the separator and both control rows.
- Five added regression tests (expected 130 library, 12 binary, 7 CLI,
  149 total with gui). Patch application verified; compilation and visual
  checks remain with the user as requested. No dependency/version change.

### Follow-up: palette test viewport

- User's release compilation succeeded; 129 of 130 library tests passed.
  The initial-palette layout test incorrectly assumed Save must be in the
  first 23 results even as the catalog grows. The two new line commands
  moved it further down the existing sorted list.
- Make the full-list layout test independent of catalog size; separately
  test the small viewport, cycling to Save, footer spacing and exact
  invocation. No production behavior, ordering or shortcut changes.
- Expected: 131 library, 12 binary, 7 CLI tests (150 total with gui).
  User compilation/testing pending.

## Read-only Help (confirmed by user)

- Previous checkpoint: user confirmed 131 library, 12 binary, 7 CLI
  tests passed (150 total).
- F1 and the former :shortcuts shared one passive search overlay. Removed the
  help command dispatch/replay, selected Shortcut field, alternate layout,
  direct Ctrl execution, F4 profile changes and colon palette fallback.
  Preserve familiar quick reference at the top, then the remaining catalog
  accessible by scrolling. Filter full effective catalog with separate
  case-sensitive exact/prefix rows before description ranks; shared colors,
  spacing and fixed columns. Modified keys are searchable.
- Replaced five old executable Help tests with four informational list
  tests and one application-isolation regression (same expected test count).
  Updated PTY scenarios to exercise the new isolation while retaining
  separate direct editing/palette workflows. Python syntax checked only;
  user runs Cargo builds/tests and GUI/TUI acceptance. No dependencies
  or version changed.

## F1-only Help entry (user-tested)

- User confirmed all 150 tests passed after read-only Help.
- Removed the redundant :shortcuts entry and dispatch. F1 is the only
  Help entry point. The executable palette still uses named commands and
  argument syntax, not the physical binding list. Existing documented
  command invocations, direct bindings, search and argument behavior remain
  unchanged. No new names or bindings.
- Added a headless regression in each profile and negative palette searches;
  updated the terminal smoke scenario. Expected 132 library, 12 binary,
  7 CLI tests. User confirmed 151 tests passed and :shortcuts disappeared.


## Stable, curated read-only Help (user-tested)

- F1 always retains the full list and fixed overlay geometry; search promotes
  matching shortcuts and descriptions before unchanged default-order entries.
  Lowercase shortcut letters accept either case, uppercase must match literally.
  Colon-prefixed description search makes :op find :o Open file. No action
  occurs on Enter, including in an empty editor.
- Keep basic file/buffer commands without direct bindings and Classic history;
  all modal paste and open-line references use their real key bindings, not
  redundant technical command names. Leading action words group default rows.
  One row per reference keeps the same layout during search. Palette execution,
  available command names and path completion are unchanged.
- Extended empty-window geometry/isolation regression, added one catalog/
  grouping regression, revised search tests and terminal smoke scenarios.
  Expected 133 library, 12 binary, 7 CLI tests (152 total). No dependencies
  or version changed; compilation and runtime testing left to the user.

- User confirmed all 152 tests passed, with follow-up visual feedback on Help
  ranking and contrast.

## Help search relevance and visibility (user-tested)

- Preserve full-list, fixed-size, read-only Help and effective bindings.
  Promote all matching Open descriptions for :ope; keep existing file
  action groups. Accept goto, go to and the incremental prefix got. Rank
  word-start matches before incidental inside-word hits, which are ordered
  by position. Exact-case shortcuts are first, opposite-case variants
  before description hits. Unmatched rows retain the original order.
- Shared warm amber #F0CD83 for readable match spans in both frontends;
  no changes to palette dispatch, filenames, editors or picker selection.
- Two additional unit regressions cover the reported examples and highlight
  spans, and the terminal style expectation follows the shared color.
  Expected 135 library, 12 binary, 7 CLI tests (154 total). Compilation
  and interactive GUI/TUI verification left to the user.

- User build succeeded; 134 of 135 library tests passed. The failure
  exposed a ranking bug: for P, PageDown preceded the complete shortcut p.
  Full shortcut matches now precede every longer prefix regardless of case;
  the test checks P, p and PageDown/PageUp explicitly. Test count unchanged.

- User confirmed 135 library, 12 binary and 7 CLI tests passed (154 total)
  after exact-first correction.

## Help search refinement and list focus (user-tested)

- Lone colon promotes the effective palette prefix in Classic, EduSel and
  Vim, without incidental description punctuation. Keep the approved
  EduSel order and actual Classic shortcut names. An invalid suffix retains
  the longest matching prefix and highlights only that prefix; the full
  typed query remains editable. Read-only focus follows keyboard navigation.
- Shared muted yellow-green match color #D0D39D and focused-row tint
  #3E4856; ordinary palette selection and read-only focus use the same
  background. Independent marking and command dispatch are unchanged.
- Empty clipboard history displays Empty; unmatched clipboard entries and
  unmatched command names display No matches with no action footer.
- Seven added library regressions cover exact colon groups and highlights,
  invalid suffixes, navigation, empty history and command search, history
  paste focus, and actual painted colors. Expected 142 library, 12 binary,
  7 CLI tests (161 total). Compilation/runtime testing left to the user.

- User confirmed all 161 tests passed (142 library, 12 binary, 7 CLI).

## Unified command-list presentation (pending user test)

- The executable command list now shares Help's full-catalog ranking,
  longest matching prefix, default unmatched tail, focus/viewport model,
  fixed columns and presentation colors. Command navigation no longer
  overwrites the editable query or swaps columns. No new commands,
  shortcuts, dependencies or version changes.
- Preserve exact invocation and argument-entry fast paths; deliberate
  selection can execute a command or enter argument input. An unmatched
  suffix never triggers implicit command selection/execution.
- Audit of all 31 command names (32 usage rows) in COMMAND_CATALOG.md.
  Keep all current operations available for staged functional review.
- Three additional library regressions (two palette tests plus one
  application test) and updated existing tests/terminal smoke expectations.
  Expected 145 library, 12 binary, 7 CLI tests (164 total).
  Rust compilation and runtime testing left to the user.


### Unified palette follow-up: ranking test and action vocabulary

- User's library test run: 144 passed, one failed. Searching file also
  matches profile as a weak inside-word substring, after all eight stronger
  file references. Correct the test to assert both the complete match list
  and this ranking relationship; no change to the matching algorithm.
- Distinguish Open file from Insert line above/below in the shared command
  and binding descriptions, while preserving all current commands, IDs,
  editing behavior and shortcuts. Update Help and palette regressions.
- Review requested: remove duplicate editing commands once direct operations
  are available in all profiles; Classic relative-line jumps and Vim
  line selection currently depend on palette fallbacks. Also review a
  unified set entry versus the existing planned config workflow.
- Test count unchanged (expected 145 library, 12 binary, 7 CLI).
  Rust compilation and runtime testing left to the user.

- User confirmed all 164 tests passed (145 library, 12 binary, 7 CLI).

## EduSel-reference palette scope and set (pending user test)

- User approved removing text-editing names immediately, even when some
  shortcuts are still missing. Keep the underlying editing operations and
  review EduSel first, then Classic/Vim. Initial shared catalog: 14 names,
  15 usage rows. File/buffer lifecycle, history and keys remain; direct
  Go to line (Ctrl+g) retains its numeric argument field.
- Single set command replaces hints/profile and the planned config entry.
  It uses a snapshot of actual runtime settings, the common contextual
  argument picker and typed validated changes. Supports hints on/off and
  profile classic/edusel/vim; persistence and further settings are pending.
- No new physical bindings or frontend-specific implementations. F1 remains
  read-only with actual profile bindings; shared ranking and colors unchanged.
- Four library regression tests added, older palette/help and terminal smoke
  expectations updated. Expected 149 library, 12 binary, 7 CLI (168 total).
  Rust compilation and runtime testing left to the user.

## Configuration, numbers and clipboard observation (pending user test)

- Baseline: palette scope and set, 168 tests confirmed by user.
- Shared config.toml loader with typed defaults, generated comments and live
  validation; session-only set changes. Existing keymap loader generalized.
- Relative (default), absolute and off numbering across profiles and hosts;
  progressive opening and handoff preserve number policy.
- Observe external clipboard on opening history, without regular OS polling
  or reimport of the same observed value after removing entries.
- Unit regression cases and isolated terminal smoke coverage added. Rust
  compilation and actual GUI/TUI smoke tests remain with the user.
- Visual wrap is the next independent checkpoint, not yet implemented.

## Visual wrap foundation (pending user test)

- Lazy shared wrap segmentation and consistent grapheme cell widths.
- Five regression tests for whitespace, exact fits, Unicode, tab widths,
  caret ownership and reconstruction of long lines.
- No active wrap setting or changed viewport behavior in this patch.
  Visual anchors, bounded indexing, scrolling, hit testing integration
  and opening handoff remain the next step. No Rust execution claimed.

## Visual wrap integration (pending user test)

- Visual wrap foundation: five targeted tests passed on Linux.
- Shared viewport integrates off/word/char, logical byte anchors, visual
  scrolling, caret reveal, selection and hit coordinates. Numbering and
  status positions stay logical; TOML and set share the typed policy.
- Nominal 16 KiB grapheme-aligned blocks for huge physical lines. Raw opening
  preview remains unwrapped until adoption; page motions remain logical.
- Six new unit tests plus expanded palette and TOML regression assertions.
  Expected 165 library, 12 binary, 7 CLI (184 total); compilation and
  execution left to the user.

## Persistent set and configured wrapping width (pending user test)

- User confirmed visual wrap is functioning.
- Built-in defaults, commented template, manual live-reload and set now
  cooperate: set persists one assignment while preserving other values and
  comments, with checked atomic publication and explicit session-only fallback.
- Global wrap-width 0..10000 (0 = available width) independent of gutter/ruler.
- Four new unit tests, expanded palette and terminal configuration assertions;
  expected 169 library, 12 binary, 7 CLI (188 total), subject to prior full
  visual wrap suite passing. Rust compilation left to user.
- New dependency toml_edit for preservation of TOML formatting; Cargo will
  update the lockfile during the user's build.

## Automatic file-type wrapping (confirmed on Linux)

- User confirmed persistent settings; attached full test result: 169 library,
  12 binary, 7 CLI (188 total), all passed on Linux.
- Auto becomes the embedded default; explicit existing TOML values are not
  migrated or overridden. Text/Markdown word/120, source and tables off.
  Manual width remains available and untouched in auto mode.
- Shared filename classification reused for Python/TOML indentation.
  Resolve each buffer independently, including after successful Save As.
- Three new tests; expanded settings and palette assertions; existing
  horizontal-scroll terminal fixtures explicitly select wrap off.
  172 library, 12 binary, 7 CLI (191 total) passed on Linux.
- Language-specific customization remains pending.

## Configuration annotation migration and visual ruler (confirmed on Linux)

- Restore missing or outdated standard generated annotations in section-based
  TOML at startup and on set; preserve active values and user text.
- Shared automatic ruler, with file-specific defaults and manual global
  override. No source modification, wrapping remains independent.
- Six new regression tests covering migration, preservation, validation,
  classification, shared frame policy and selection/overflow paint priority.
  178 library, 12 binary, 7 CLI (197 total) passed on Linux. User also
  confirmed migration and committed the checkpoint.
- Per-language overrides, reset-to-default and unusual TOML annotation
  migration remain future work.

## Configuration spacing and cursor column (pending user test)

- Preserve blank-line separation of generated option annotations and table
  headers, including when migrating existing settings with active overrides.
- Actual one-based logical grapheme column in shared GUI/TUI status,
  independent of wraps and scrolling; bounded cached computation for long
  lines, no position shown for an empty editor window.
- Three new library tests and expanded terminal smoke coverage; expected
  181 library, 12 binary, 7 CLI (200 total). Compilation and execution
  remain with the user.
- Number-gutter visual refinement awaits comparison with Flow Edu settings.


## Stable gutter and clock (pending user test)

- User visually confirmed the logical column; full prior suite result not
  supplied. Column value has an independent muted orange accent; local
  HH:MM appears at left when space permits, updated on minute changes.
- Shared seven-cell minimum normal gutter, expandable for large counts.
  Reserved diagnostic space only; LSP and spelling services remain pending.
  Compact narrow panes and numbers-off behavior preserved.
- Three new library tests and adjusted PTY geometry assertions; expected
  184 library, 12 binary, 7 CLI (203 total) if prior suites passed.
  Chrono is a new cross-platform clock dependency; refresh Cargo.lock on
  user's Linux build. No Rust execution claimed.
- Flow Edu and Helix source comparison documented in ARCHITECTURE.md.
  Bounded common picker preview and provider separation are the next
  implementation checkpoint, not delivered in this patch.


## Status and gutter refinements (pending Linux verification)

- Clock moved to the right, between the cursor position and F1, using the
  INSERT foreground. The tab strip starts at half the current gutter width.
- Number gutter uses the ruler background and its active-row variant even
  with the ruler off. Numbers off still removes the gutter entirely.
- Added a tab geometry regression and updated shared status/painter and
  terminal smoke assertions. Rust compilation remains with the user.


## Contextual Open picker with preview (pending Linux verification)

- The existing contextual Open list has a bounded, shared GUI/TUI preview
  for focused files, with no change to query completion or multi-selection.
- One active read globally, newest pending request only, and stale-result
  rejection. Directly matching ready buffers use their immutable text
  revision. Binary/non-regular files and final symlinks have no text preview.
- Wide-window split and narrow list fallback; mouse clicks in the preview
  do not select files. Save As is unchanged at this checkpoint.
- Five added regression tests cover byte limits, Unicode/binary,
  stale results, split capacity and independent rendering. Unix libc is now
  a direct dependency for safe open flags. Refresh Cargo.lock on Linux.
- Recursive filename lookup, content search, alias identity, preview
  toggling, highlighting and benchmark verification remain pending.

### Invalid UTF-8 opening fallback (pending Linux build/tests)

A 1.6 GB mailbox exposed a terminal preparation error rather than a verified
large UTF-8 performance result. The failed buffer now has a bounded,
read-only page for local navigation, selection and copy; no writeback or
guessed encoding. Added regression tests for continued browsing, no
navigation-only dirty flag, no new deferred writes, and preservation of
accepted editing input. Full Rust build, tests and large valid UTF-8
performance measurements remain to be run on the user's Linux system.

### Large-file feedback: numbering, frame retention and contrast

User confirmed the previous 192 library, 12 executable and 7 CLI tests.
A 1.6 GB UTF-8 document opened within a noticeable 1–2 s interval; repeat
opening and save were reported fast (not instrumented measurements).
This checkpoint adds optional common application timings, preserves the
last visible frame during pending motions, adds exact raw LF indexing
after encoding failure, and softens only the foreground of document
glyphs to #B2BAC6. Added regressions for end jumps across sparse index
blocks, selection retention and pending-frame preservation. Build, test
and GUI/TUI timing verification pending on Linux.


### Six built-in themes (pending Linux verification)

The user's measured 1.6 GB UTF-8 test: GUI first frame 14 ms, ready
3962 ms, save 3252 ms; TUI first frame 5 ms, ready 3959 ms, save
3167 ms. Timings are for the user's machine, not universal targets.

Implemented all six original built-in theme identifiers from requirements
§18, using the existing typed settings and shared semantic frame painter.
Edu Dark remains unchanged and is the built-in default. The other five
palettes are proposals for visual evaluation. The existing set picker
previews its candidate without changing live configuration; Enter uses
the established persistence path; Esc clears the preview. Added tests
for role contrast, shared rendering, configuration validation/comment
preservation and preview/commit in all profiles. Custom TOML theme
definitions and future syntax/diagnostic roles remain open. No Rust
compilation or tests run here, per user's Linux-only build workflow.

### Default overrides and daily-use priorities (pending Linux verification)

The user confirmed all built-in themes work; further palette refinements
and custom theme files are deferred. Selecting any embedded default via
set now removes only that setting's explicit assignment. The normal
documented example is restored as a comment; inline notes are retained.
Unusual TOML layouts use a structural edit, with refusal if comments
would be lost. Other settings, including manually specified defaults,
are preserved. Tests cover each setting with LF/CRLF, inline notes,
inline tables, repeated reset and persistence/restart. Linux compilation
and execution remain with the user.

Prioritize a practical Linux daily-use milestone, not the entire initial
feature inventory:

1. Shared document search (literal, incremental, original frozen selection
   scope or full document; cancel stale scans and preserve large-file
   responsiveness). Navigation and select-all matches use existing
   selections; replacement is the ordinary editing transaction and undo.
   Then regex/options, open-document/directory scopes using the same engine.
2. Syntax highlighting and reliable local editing aids (initial Python,
   Markdown, Rust, TOML and plain text; extend language resources gradually).
   Complete essential indentation, local completion, multi-selection and
   binding gaps needed for daily work, without depending on LSP.
3. Basic Linux installation/launch and daily-use acceptance, including
   file integrity, external edits, Git/IPython invocation, GUI/TUI parity,
   and regression coverage. Begin using Edutor while extending remaining
   features, clearly documenting limitations.

Splits, recursive picker, full language coverage, LSP, advanced
CSV/Markdown, spelling, terminal/Git integration, custom themes and
Windows/macOS packaging remain planned, not abandoned. Prioritize them
as actual workflows require; do not block the first usable Linux milestone
on all of them. Preserve the authoritative requirements for eventual release.

### Linux user-local development launcher

User supplied passing Linux results after default-settings reset:
200 library, 12 executable and 7 CLI tests. Added a user-scope development
launcher linking ~/.local/bin/ed directly to target/release/edutor in the
checkout; each successful combined release rebuild replaces the executable
used by subsequent launches. No system or shell configuration changes;
PATH precedence is an explicit user choice, including the intentional
shadowing of the system ed command. Safe removal leaves config and source
intact. The isolated shell launcher test passed in the assistant
environment. The actual user's PATH and invocation still need checking.
This is separate from the planned standalone distribution installer.
Document search remains the next functional checkpoint.

### Desktop marker and literal search core (pending Linux verification)

The user confirmed the local ed launcher resolves correctly and starts
Edutor 0.0.21 from outside the checkout. The GUI rasterizer now draws
a one-physical-pixel accent within the reserved final status cell,
blending the status background with the current theme's Insert color.
No shared theme, cell geometry, or terminal rendering changes.

Initial document search checkpoint (requirements §11): a shared
literal KMP scanner over immutable document snapshots and original
selection unions. UTF-8 coordinates survive piece boundaries; matches
are nonoverlapping, default comparison is case-insensitive Unicode
scalar lowercase (not full Unicode case folding or normalization).
Search does not copy entire documents and limits stored matches by a
caller-provided budget. Cancellation is checked between bounded pieces.
Results carry document identity/revision and completeness, and only
complete, current results can become ordinary multi-selections or
participate in cyclic navigation. Existing transactions perform
replacement and undo; no second editing engine.

Tests cover punctuation, UTF-8, CRLF, piece boundaries, repetitive
patterns, disjoint/adjacent scopes, cancellation, exact capacity,
stale/foreign revisions, navigation, replacement/undo, and an
independent string-search oracle. Next checkpoint: integrate background
jobs and incremental search input, visible-region priority, highlighting,
and EduSel bindings (/ n N s), then Classic/Vim and other scopes.
This core checkpoint does not yet expose search in the editor UI.
Rust build/tests are left to the user's Linux environment.

### EduSel interactive search (user-tested; contrast follow-up pending Linux verification)

The user supplied successful Linux results for the search core: 207
library, 13 executable, 7 CLI tests. The GUI marker is now a muted green
one-physical-pixel line along the entire bottom window edge.

EduSel gets registered /, n, N, s bindings and a shared search field.
Typing launches cancellable literal scans of the original selection or
active document; only one worker is in flight, newer requests cancel
rather than queue obsolete scans. Enter accepts once the result is
available; Esc restores the previous search. Reopening preselects the
last accepted query; arrows edit and browse session history. Search
hits have a theme-controlled foreground distinct from actual selection.
n/N navigate cyclically; s selects complete current matches only, or
opens search if no query is active. Results are invalidated immediately
on revision changes, buffer switches and reload; reopen to search again.
The maximum stored matches is 100,000, with no silent partial select-all.

EduSel change and subsequent typing share an undo group. Touching
selections must not collapse to duplicate carets before replacement;
in that case c leaves the selected ranges until first text input
(or Esc for an empty replacement). Explicit movement/actions cancel
that pending replacement. Tests exercise search navigation, cancellation,
scope, replacement/undo, adjacent hits and rapid query changes.

The user subsequently reported successful Linux results for interactive
search: 210 library, 13 executable and 7 CLI tests. A follow-up fixes
matches hidden by real selection highlighting: document matches have their
own amber foreground in each theme, and matching selected glyphs use
a 50% blend of selection and the underlying row/ruler background.
Menu matching and other selection colors stay unchanged. Regression
tests cover all six themes, normal/current rows and ruler overflow; a
PTY regression checks a literal search within a selected line. These
new tests and the visual result are pending the user's local verification.

Linux confirmed 213 library, 13 combined executable and 7 CLI tests after
the save-feedback fix. The complete PTY suite reached palette navigation,
then repeatedly failed on the redundant background escape before input
padding introduced by search-query selection. Restore the background only
for a selected field, preserving both the normal input and selected-query
appearance. The existing PTY assertion is unchanged; add a shared painter
regression for the query/padding colors. Full native verification pending.

Linux then confirmed 214 library, 13 combined executable and 7 CLI tests,
including the input painter regression. PTY palette and argument workflows
passed. The suite next stopped on a stale EduSel F1 description for x:
the binding now says Select line(s) forward; repeat to extend. Update the
PTY expectation to the current catalog without changing the shortcut,
search ranking or read-only assertions. The rest of the full PTY suite
remains to be verified before publishing packages.

Remaining: visible-region-first progressive results, automatic rescan
after edits, cross-buffer highlights, regex/options, Classic/Vim
bindings, directory scope and richer input including multiline queries.
The current input is single-line. No Rust build/tests here per workflow.


### Just and native release workflow (pending native verification)

Added one optional root justfile for Linux and Windows, retaining the
existing Rust test/build matrix and Linux development launcher. Windows
uses Cargo's user installation. Git commit stages tracked changes and
requires explicit staging of intended new files, so unrelated untracked
large documents and timing logs are not automatically committed.
Release scripts prepare one combined GUI/TUI x86-64 package per native
platform, staged by version and commit. The Edutor-specific finalizer
reuses the existing debserver publish-release edutor; it does not
introduce a second distribution system. The actual repository path on
debserver and both target hosts still need verification. Distribution
remains subject to license/notice review.

This automation patch preserves the current interactive EduSel search
checkpoint and its existing Unix libc declaration and lockfile. No
application source, dependency or version changes. No Rust build/test
run here. Next: confirm the interactive search checkpoint locally
(including both frontends, adjacent matches, cancellation and large-file
responsiveness), then address the remaining search work listed above.


### Save-all status feedback (pending Linux verification)

The user confirmed 212 library, 13 combined executable and 7 CLI tests and
the PTY regression for visible matches inside selections. The complete PTY
suite then stopped on a save-all conflict: the persistent file warning
preceded and clipped the actual Save failed message. Prioritize failed
explicit-save feedback in the shared status bar without changing the save
transaction, conflict protection or existing PTY assertion. A focused
status regression covers limited width; rerun the full PTY suite locally.


### Two-system installable development checkpoint 0.0.22 (native verification pending)

The user confirmed the mygit repository and GitHub code mirror, and chose GUI
from the program menu with TUI from the console. Use native source checkouts
on both hosts; just sync pulls develop, tests, builds and refreshes the user
installation with one command. Linux retains the checkout-linked ed launcher
and adds a managed desktop entry; Windows uses a user-local executable,
user PATH and a Start menu shortcut. Binary packages include the same
native installer so newer verified packages can be reinstalled without Cargo.
Final publication requires both native builds of the same promoted commit.
This is a development version, not a stable-release claim. The Rust package
version and corresponding existing Cargo.lock entry are now 0.0.22, with
no added dependencies. No background updater or final data-removing
uninstaller is claimed; stored configuration and documents are retained.
Linux launcher regression tests use mock executables; Windows installation
and Rust test/build verification remain with the user.

Linux installed 0.0.22 from develop commit 48e92eb and pushed both code
remotes. All 214 library, 13 combined executable and 7 CLI tests and the
launcher regression passed. The PTY suite passed shared-menu search,
menu cancellation and keymap startup, but stopped at the obsolete
custom-keymap Help label r / Nr. The actual remapped shortcut is r, and
the count example appears in its description (5r). Check the actual
shortcut/description row and search, preserving the existing counted
movement and saved-byte assertions. Remaining PTY checks are pending.
Windows cloned the mygit develop repository and reported successful
native release compilation and user-local installation; the transcript
omits some native output, so verify the version, test summaries and
GUI/TUI launch on Windows before publication.

The full Linux PTY suite passed at 60804ec, including external changes,
Git and IPython callers. Native Windows tests passed (214 library, 12
combined executable and 7 CLI); installation and GUI/menu plus TUI/console
launch were confirmed on both hosts. Windows emitted three warnings: one
deprecated AtomicU64::fetch_update and two unused mutable DirBuilder
variables. Use a checked relaxed compare-exchange loop and Unix-only
mutable builders, preserving Rust 1.91.1, unique non-wrapping opening IDs
and Unix 0700 directory permissions. Add a concurrent and exhaustion
regression; native compilation and test verification remain pending.

The dependency license inventory covers 168 resolved registry crates across
Linux and Windows, with no missing declared license expressions. The
collected texts are included in THIRD_PARTY_NOTICES and automatically
packaged. clipboard-win has a declared BSL-1.0 license but no standalone
text in the crate; the standard text is indexed with its provenance.
Nested Wayland Plasma protocol license documents are preserved; review
protocol-specific XML notices and application licensing before public
redistribution. The inventory is not a legal compliance certification.

### Start screen and tutorial, first stage

The user confirmed Linux tests/install and full PTY regression after the
EduSel x/X + gg/ge extension (216 library tests, 13 combined executable,
7 combined CLI; no failures), including manual xge/xgg.

Add the shared zero-document home screen and an initial English tutorial
template for all profiles. Keyboard navigation and visible effective
shortcuts are primary; clicking uses the identical action handlers.
The tutorial is an editable fresh scratch copy with a normal editing
history and no path; the palette offers tutorial within any editing session.
The current template covers working operations and reserves later topics
without promising unsupported shortcuts. A subsequent stage must add
tracked, edit-mapped exercise gutter markers and refine/extend the lessons
against the full requirements. Native compilation and execution tests of
this stage remain with the user.

The first start-screen/tutorial stage passed all Linux tests (219 library
tests, 13 combined executable and 7 combined CLI), installation and the
full PTY suite. In response to the user's visual review, refine only the
start screen presentation: a centered theme panel, separate right-aligned
shortcuts, full-width focus, spacing and compact fallback. Keep the
existing input handlers and tutorial behavior. Add geometry, shared
painter and six-theme contrast regressions; native verification pending.

The user confirmed the panel appearance and the Linux test transcript
passed 223 library tests, 13 combined executable and 7 combined CLI,
installation and the full PTY suite. Widen the panel by 15%, offset it
left/up by 20%/25% of its own dimensions, and clamp to the window bounds.
Replace the initial tutorial shortcut lists with aligned shortcut and task
columns and profile-specific practical instructions from the same
template. Add tests for custom keymaps, alignment and real word-selection
exercises in each profile. Native compilation and execution tests pending.


### Windows desktop subsystem (pending native verification)

Linux passed 225 library tests and the full PTY suite at the tutorial-column
checkpoint. Windows pulled develop through e50ce70, passed all Cargo test
matrix runs without compiler warnings and installed successfully on retry
after closing the editor. The Start-menu screenshot confirmed a working GUI
with an extra automatically allocated console window. Keep `edutor.exe` as
the console entry and install `edutor-gui.exe` with the native Windows GUI
subsystem. Both use shared startup and the same editor modules; there is no
launcher process, new dependency or configuration change. The existing
installer migrates the owned shortcut, guards both running binaries and
removes both on uninstall; the existing release workflow packages both.
The Windows combined Cargo test matrix checks both PE subsystem identifiers.
Native tests and Start-menu/TUI acceptance remain with the user. This changes
the interim Windows archive, not the unverified final three-file target.


### Tutorial lesson sequencing and practice blocks

The Windows desktop subsystem checkpoint was committed as 7f870af and pushed
both code repositories. Native Linux and Windows installations and GUI/TUI
launches were confirmed by the user. Both test matrices passed 225 library
tests without compiler warnings, including the Windows PE subsystem check.

Remove redundant F1/F4 introduction from the tutorial. The right column
marks all directions with `>` and separates plain practice data from expected
results with explicit headers and blank lines. Start with basic character and
line movements, teach counts and line-start/first-text sequences, and reuse
those and word motions in later editing exercises. Classic and EduSel line
motions that select instead of moving need cancellation and sometimes one
additional character move; Vim uses its direct motions. Add alignment and
profile/keymap regressions and execute the real movement sequence before
word deletion in the editor test. Exercise gutter metadata and additional
planned lessons remain future stages. Native testing remains with the user.


### Continuous tutorial navigation

The preceding tutorial-sequencing patch passed the user's Linux test matrix
(226 library, 13 combined executable and 7 combined CLI tests) and user
installation. Refine the lesson flow from explicit cursor positions: move
seven characters to the final n of mountain, then three to river, return to
line start from inside text, skip indentation and compare the word motion
with the counted character movement. Each lesson and the practical sub-
exercises now end with an explicit transition to the next exercise. Label
physical rows only in the template and compute counts after filtering by
profile. Classic uses Go to line after teaching ordinary line motion; modal
profiles use counted relative movement. Compute the first right-motion count
from the actual generated column width. Undo operations that remove rows
before continuing; named content remains the fallback if users edit extra
lines. Add tests for routes, custom bindings and replay of the printed first
four lessons through real editor events without repositioning between them.
The new Cargo tests and native interactive acceptance remain with the user.


### Action-first tutorial refinement

The continuous-navigation patch passed 228 library tests and the remaining
native Linux Cargo and installer checks. User review rejected the long
introductory text and overly complex English, not the underlying navigation.
Replace the preface and title with the first movement key: j (modal profiles)
or Down (Classic), landing on the practice text one row below. Use compact
modal counts, short action phrases and nearby practice/result blocks. Keep
the computed routes and real-editor regression, and add an immediate
first-move assertion plus a concise-instruction check and PTY smoke check.
Preserve all existing lesson topics and planned extensions. Review the new
presentation and run the test matrix locally before committing/pushing.

### Modal append / replace checkpoint

User confirmed the action-first tutorial checkpoint compiled and passed the
local Cargo matrix. Review found EduSel append at a bare caret behaved like
insert-before; character replacement was documented but not dispatched.
Advance append over the occupied grapheme but not newline; add the shared
replace operation and a modal pending-character state. The argument is
consumed before palette/count dispatch, Escape cancels, replacements are
undoable. Word completion from buffers/dictionaries and LSP are not yet
implemented; contextual palette/path completion is separate. New tests are
provided for local execution.

### Local practice tutorial checkpoint

The 228-test action-first build passed locally, but the early drill still
required an artificial horizontal count to get past alignment padding.
Start the tutorial caret in the instruction column instead. Use short local
original drills: movement, deletion, insert/append, start/end insert,
character replacement, word/line selections, clipboard, search, files and
practice. Label the editable text and result using separate [ EDIT ] and
[ GOAL ] lines, without copying another editor's wording or marker. Keep
counts and routes profile-specific; line insertion is the last actual
exercise because it changes the physical row numbers. Planned services
such as dictionary/open-buffer suggestions and LSP are explicitly not
exercises yet. Theme-controlled range markers remain a separate future
implementation task. No Cargo compilation or execution was performed by
the patch author for this checkpoint.

### Verbatim Helix tutorial checkpoint

The user confirmed that a and r work; the previous Linux log passed all
232 library tests and the binary/CLI matrix. The user withdrew the previous
tutorial requirements and requested the exact upstream text as the new
starting point. Retire the course generator and content-specific regression
tests; retain the clean scratch-copy and real editor behavior checks.
The one-time import fetches tutorial.txt and LICENSE from a single upstream
revision, recording the revision and original hash in UPSTREAM.txt.
Every profile opens the same text without modification; Helix-specific
shortcuts and features will not necessarily work in Edutor until the user
reviews and revises each lesson. This checkpoint makes no editor behavior
changes to append or replacement. The source and its license are included
in both platform release archives. The user runs Cargo and the installer
locally.


### EduSel directional motion checkpoint

Per the revised requirements, h/l and their counted forms move and select
within a physical line, repeated movement extends in the same direction,
and reversal begins at the active glyph. j/k and ordinary arrows do not
select. Bare gg/ge select complete lines independent of column; existing
whole-line ranges extend and Ngg remains pure absolute navigation. Esc
keeps the active cursor. The shared engine, dispatch, F1 descriptions and
regressions for Unicode, CRLF and exact saved bytes have been updated.
Cargo and the terminal tests remain for local execution. The imported
tutorial text is a separate checkpoint.


### First adapted tutorial lessons

Use the exact upstream tutorial supplied by the user as the editing base.
Replace the logo and introduction; put the exit lesson first, followed by
gg/ge and Ngg, then arrows and h/j/k/l with counted and reversing practice.
Use short English instructions and a separate plain-text practice block.
Renumber the remaining three chapter 1 headings without changing their
content, and mark all subsequent lessons as not yet adapted. Retain the
upstream license and record the original hash. The checked line references
and real-editor regression rely on the EduSel directional motion checkpoint.
The author has not compiled or run Cargo tests; local validation follows.


### EduSel Help ordering follow-up

The user's Linux run of the directional motion patch passed 228 library
tests, including the new motion regressions; one existing Help test failed
because the renamed document-end description sorted before document-start
for the query g. Use beginning/end wording, preserving the original Help
ordering without changing ranking rules or editing behavior. Update the
terminal assertions consistently and retain the failing regression test.
The tutorial and this correction can be applied together on the already
patched motion baseline; the full matrix and installation remain pending.


### Jump-back and word-motion checkpoint

The user-provided Linux log confirmed all 230 library tests in each
configuration, binary/CLI tests, installer checks and release installation
for the previous tutorial/Help checkpoint. The user asked for gb after
document or counted line jumps and a simpler practice route without
unnecessary Escape or j/k. Add a bounded shared cursor history, follow
logical positions through edit maps, and defer gb until full coordinates
are available. Add a first-chapter word-motion lesson combining the
previous upstream 3.2 and 3.3, with punctuation-rich original practice
text. Adapt deletion to pure arrows so selecting h/l does not delete extra
characters. Remaining upstream lessons keep their body text and are
renumbered where needed. Update real-editor routes and jump regression
tests; Cargo and terminal test execution remain local.


### Jump viewport and scrolloff follow-up

The user's Linux log for the previous jump-back checkpoint confirmed 232
library tests in each configuration and successful binary, CLI and installer
checks. Retain up to five jump origins and associate them with bounded view
placements so returns restore visual row and horizontal scroll where possible.
Add persistent scrolloff for stable GUI/TUI views and a subtle modal cursor
tint. Simplify the tutorial heading and move saving/exit after word motions.
Added regression coverage for repeated returns, wrapped/unwrapped layout,
settings and theme contrast. Cargo tests, terminal tests and installation
of this follow-up remain pending local execution.


### Grouped tutorial and presentation follow-up

The user's Linux validation confirmed 236 library tests in each configuration,
binary/CLI and installer checks, and successful release installation.
Restructure the adapted lessons around movement/selection, editing, scoped
search/editing and optional file commands. Preserve the marked upstream
reference appendix. Compact the home panel, add a padded ASCII title, set
lower-third as the default scrolloff and tint the block cursor warm brown.
The user reported that y confirms both clipboard writes and p pastes
internally, but pasting into the browser was unsuccessful. Add a shared
mouse-selection, copy and focus-transition regression with an injected
clipboard; native external clipboard publication still needs local diagnosis.
The new code has not been built or Cargo-tested by the assistant.

### Local tutorial movement and clipboard audit

The user's Linux log confirmed 237 library tests in each configuration,
binary/CLI and installer checks. The user confirmed that system paste
resumed after a diagnostic test, although the original intermittent failure
was not reproduced. Source audit: both frontends on both OSes attach the
same optional native arboard 3.6.1 text service and keep its handle alive.
The Windows desktop binary uses the same GUI entry and shared clipboard
operations; the dependency selects its own OS backend. No Windows-specific
clipboard dispatch discrepancy was found in Edutor. Native runtime parity
and the cause of the intermittent external paste failure remain unverified.
Add opt-in EDUTOR_CLIPBOARD_LOG result tracing and simulated transient
failure coverage; no automatic retry or clearing of the OS clipboard.

Reduce tutorial title padding; use one separator per chapter. Teach line
boundaries before word motions, compare consecutive word selections
explicitly, use familiar short relative navigation, and practice multiple
Undo/Redo operations and clear deletion targets. Extend repeated EduSel v
forward by grapheme, including counts, without changing Classic/Vim
bindings. Tests cover Unicode, the adapted tutorial's exact routes and
operations, and transient clipboard write recovery. Await user Cargo tests
and native cross-platform verification.

### Bidirectional jumps and basic text objects

Linux and Windows both passed the preceding 239-library-test checkpoint,
including release installation. Windows required staging the existing
LICENSE, UPSTREAM.txt and .gitattributes files and restoring the tutorial
and license with their original LF line endings. No changes to the earlier
runtime clipboard behavior are made here.

Add gf as forward traversal of the same five-position gb history, restoring
column, visible row and horizontal viewport; a new jump branches the history.
Add lexical mi/ma word/WORD and bracket/quote text objects with Unicode-aware
word boundaries, nested brackets, line-local escaped quotes and multiple
selections. Semantic objects remain planned. Teach these in lesson 1.6,
correct the gl wording, and restore Esc specifically in word comparisons.
Keep the other lessons except for calculated line and transition references.
Add regression cases for forward history, object selection and tutorial
sequences; Cargo testing and native GUI/TUI validation remain pending.


### Tutorial editing exercises and multi-selection cancellation

Extend the previously adapted lessons with one/multiple whole-line deletes
and changes, above/below line insertion, both clipboard paste directions
and sources, history, scoped search across a blank line and a disjoint
first/last-line scope. Add a chapter for simultaneous I/A editing before
file commands; alignment remains unimplemented. For EduSel NORMAL, Escape keeps one primary cursor; leaving
INSERT preserves multiple edit carets. A regression checks single-line
selection at a chapter heading, including the following rule's glyphs,
and repeated x after primary-cursor cancellation. Extend the tutorial
command-sequence regression. Await local Cargo and GUI/TUI verification.


### Absolute line ranges

EduSel N,Mx selects the inclusive, 1-based physical line range and replaces
existing selections, without editing or copying. Ordinary counts (Nx) are
unchanged; absolute endpoints are not limited by the repeat count cap.
Reject invalid/reversed ranges and defer exact ranges until the document
is fully indexed. The tutorial now practices the range directly; regression
tests cover parsing, cancellation, CRLF and end of file. Cargo and native
acceptance remain pending.

### Reversed ranges, line comments and multiline match append

The preceding Linux line-range checkpoint passed 245 library, 13 program
and 7 CLI tests and the local installation. A modified tutorial screenshot
shows joined instruction lines and shifted absolute row numbers; the
cause of those edits is not yet established. Reopening the bundled
tutorial restores its original numbering.

Accept descending absolute ranges with the active end on the second
endpoint. Add language-specific line-comment toggling (Space c) in EduSel
and Vim, preserving line endings and indentation with one Undo transaction.
Teach comment toggling and appending to matches in different columns
in chapter 4; keep earlier lessons unchanged. Add regression cases for
both range directions, comment handling and tutorial command sequences.
New Cargo tests and native verification remain pending.

### Undo after multiline typing

Two native Linux tutorial traces confirmed that Undo of multiline I/A
typing restored four empty carets; without Escape the following 4x
selected seven lines (378–384) instead of four (378–381). Neither trace
changed the document line count (1737); the earlier joined lines did not
recur and their cause remains unconfirmed. Keep the primary cursor on
EduSel Normal Undo/Redo when only carets are restored, preserving real
text selections and the complete underlying undo history. Cover
counted selection after Undo, Redo, and the tutorial exercises with
regression tests. Cargo and native verification remain pending.

### Mouse navigation and tutorial resilience

The supplied Linux source snapshot contains the expected original practice
text (Thecat sleeps; "red fox" and a cat). The reported modified tutorial
has joined instruction rows and changed practice text; the exact operation
causing those edits has not been reproduced. From Chapter 2 onward, use the
local practice block instead of static line addresses; teach explicit
absolute ranges using the currently displayed line number. Keep the
movement exercises and the previously validated editing commands.
Extend the continuous regression to inspect intermediate text and
unchanged instructional rows. Mouse jump history now records a single
click/drag or wheel gesture, including the viewport with an offscreen
caret. Add end-to-end regression for scrolling, dragging, backward/forward
navigation and branching. Cargo and native testing are pending.

### Undo after deleting several search matches

The user reproduced excess line selection after deleting matches, deleting
their lines, then undoing both edits. Restored nonempty multi-selections
bypassed the earlier caret-only rule and remained active during movement.
EduSel Normal Undo/Redo now retain one caret at the primary active endpoint
whenever history restores multiple selections, including in progressive
documents. Single restored selections and stored history remain unchanged.
Regression cases cover the reported sequence followed by 5x or 10j3x,
without Escape. The preceding mouse-history patch passed Linux tests
(251 library, 13 program, 7 CLI); new Cargo and native tests are pending.

### File handling tutorial and scratch lifetime

The Undo multi-selection fix passed native Linux and Windows test matrices
(253 library tests on both). The missing comment module was subsequently
committed on develop; Windows synchronization and installation succeeded.
Expand chapter 5 with real file exercises in the home directory, keeping
the tutorial open as a reference. Teach next/previous before leaving its
tab, use the existing save/open/close commands, check actual saved text,
and reserve quit for the last exercise. The editable tutorial is disposable:
block save/Save As and save-and-close, skip it on save-all, and suppress
unsaved-change prompts on close/quit only for tutorial buffers. Ordinary
documents retain all save and discard safeguards. New native tests pending.

### Profile-specific tutorial direction

The file handling and disposable tutorial patch passed the user's Linux
matrix (255 library tests, 13 program, 7 CLI). EduSel remains the reference
tutorial. Plan separate Classic and Vim tutorials with equivalent editing
capabilities, without mixing their shortcut instructions into EduSel.
Prefer direct profile bindings throughout the lessons; chapter 5 now uses
gn/gp for all document switching and reserves palette commands for actions
without a binding. The file lesson regression follows these exact keys.
The current resource loader is unchanged until the other tutorials are
prepared. New Cargo/native verification is pending.

### Development release 0.0.23 preparation

The committed code/tutorial checkpoint 73a0904 (develop, mirrored to mygit
and GitHub) passed the user's native Linux and Windows test/build/install
workflow. On Linux the combined GUI/TUI run passed 255 library, 13
program and 7 CLI tests; on Windows the combined desktop/TUI run passed
255 library, 12 program and 8 CLI tests. Default and frontend-independent
library test configurations also passed on both hosts. No compiler
warnings were reported in these logs. The user confirmed the updated
tutorial works on Linux; the Windows log confirms automated verification
and installation, not manual execution of all new exercises.

The reference EduSel tutorial now covers the four previously outstanding
exercises for implemented features (counted word motions, replacing a
selection with a character, mixed comment blocks and opening a practice
file from the console). TUTORIAL_STATUS.md records remaining work and
intentional differences from Helix.

Bump Cargo.toml and the root Cargo.lock package entry to 0.0.23 without
changing the dependency set, Rust source, tutorial or packaging scripts.
This remains a development release: independent native builds, local
acceptance, promotion, package upload and publication to the existing
software.lan distribution are still to be completed. GitHub is a
source-only mirror. No public release or stable-version claim is made.
