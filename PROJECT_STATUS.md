# Project status

## Version 0.0.1 — development skeleton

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
- [ ] Production text storage and backing lifecycle.

## Verification

Base commit: 76cab35.

On Linux x86_64, Rust 1.100.1:
- `cargo fmt --check`: passed.
- `cargo check --offline`: passed.
- `cargo clippy --offline --all-targets -- -D warnings`: passed.
- `cargo test --offline`: passed (3 CLI tests).
- `cargo build --offline --release`: passed.
- Release binary executed with no arguments, --version and --help: passed.

No editor features or other OS runtime behavior have been tested yet.

## Storage experiment 1

The two experimental backends produced identical full output after 1,000
edits on 100k, 1M and 10M physical rows (three runs per backend per size).
At 10M rows (798,141,430 bytes), median peak process RSS was 1.69 MiB
for the file-row prototype and 879.93 MiB for Ropey.

See [experiment results](experiments/storage/RESULTS.md), reproducible source,
runner and raw results. Ropey is a dependency of the separate experimental
package only. The production editor remains dependency-free. The root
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

## Next checkpoint

Begin the production text module: one persistent piece-tree representation
with interchangeable immutable backing, checked text/range/line types,
stable revision ownership, and a shared transaction boundary. Use the
progressive opening and local-edit experiments as tested design evidence.
Integrate pending edits with production coordinates, history and lifecycle
in small verified increments. Keep UI, keymaps, syntax and other services
independent of backing details. No final snapshot/save/watch implementation
or cross-platform runtime validation yet.

Resource licensing and the final project license remain open decisions.
