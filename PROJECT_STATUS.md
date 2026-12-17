# Project status

## Version 0.0.5 — progressive opening and early edit handoff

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
- [ ] Interactive terminal UI and opening-state coordination, ordinary save/watch
  lifecycle, key sequence dispatch, display-coordinate mapping and rendered views.

## Verification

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

## Next checkpoint

Build a minimal interactive terminal frontend using production opening,
viewport and document/command interfaces. Wire opening-state handoff,
rendering, resize, basic keyboard and mouse input and safe terminal exit.
Implement ordinary safe save/watch lifecycle and profile keymaps in
subsequent checkpoints. Native clone fast paths and cross-platform runtime
validation remain pending; keep the persistent text tree unchanged.

Resource licensing and the final project license remain open decisions.
