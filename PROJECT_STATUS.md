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
- [ ] General-purpose piece-oriented buffer experiment and multi-gigabyte tests.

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

## Next checkpoint

Implement and test a general-purpose piece-oriented buffer experiment.
Measure arbitrary byte-range replacement, line index updates, snapshot
safety and multi-gigabyte input. Assess complexity and performance before
selecting the production text backend.

Resource licensing and the final project license remain open decisions.
