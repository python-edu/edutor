# Build and testing

## Requirements

Rust and Cargo. The production text and document modules remain independent of
third-party libraries. The shared command layer uses the single locked dependency
`unicode-segmentation` 1.14.0 (MIT OR Apache-2.0, no normal dependencies of its own).
It performs Unicode grapheme segmentation only; no external editor or runtime
service is required. Its source includes LICENSE-MIT, LICENSE-APACHE and COPYRIGHT.
Include applicable notices/licenses when distributing Edutor binaries.

Download locked build dependencies once using `cargo fetch --locked`; cached
dependencies permit all subsequent checks and builds with `--offline`.

## Development checks

```bash
cargo fmt --check
cargo check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Release build

```bash
cargo build --release
./target/release/edutor --version
```

The executable still provides a development status message, version and help.
The library has the persistent text, document, command and progressive opening cores; interactive editing
is not yet wired to the executable.

The checks and native Linux x86_64 release build were verified with Rust 1.100.1.
Other platforms have not been tested. All checks for 0.0.5 were run offline
after fetching the locked Unicode dependency.


## Production text storage benchmark

The ordinary test suite uses small deterministic fixtures, Unicode, disk
snapshot lifetime and cancellation, and randomized edits. The separate
benchmark exercises the same public production text API with large files:

```bash
cargo run --release --example text_storage_benchmark -- 100000
cargo run --release --example text_storage_benchmark -- 1000000
cargo run --release --example text_storage_benchmark -- 10000000
cargo run --release --example text_storage_benchmark -- 30000000
```

The example creates a unique temporary working directory under the current
directory and removes it when finished. An optional second argument names a
different existing working directory. Allow at least 7.2 GB of free disk
space for the 30-million-row run, plus build files. A process killed before
cleanup can leave its benchmark directory; inspect it before removing it.
The benchmark verifies every output byte and cleanup of the private backing.
The raw observed measurements are in
[examples/text_storage_results.txt](examples/text_storage_results.txt).

## Document transaction benchmark

Use the same reproducible fixture generator and output oracle, but drive the
actual document transaction/history API instead of directly editing the buffer:

```bash
cargo run --release --example text_storage_benchmark -- --document 100000
cargo run --release --example text_storage_benchmark -- --document 1000000
cargo run --release --example text_storage_benchmark -- --document 30000000
```

This mode needs at least 10,000 rows for distinct selections. It commits 1,000
edits as one action, checks the complete original after Undo, and checks the
complete edited output after Redo. Reported Undo/Redo latency measures the
history operation only, not subsequent full-byte verification or rendering.
See [examples/document_results.txt](examples/document_results.txt).


## Shared command benchmark

```bash
cargo run --release --example text_storage_benchmark -- --commands 100000
cargo run --release --example text_storage_benchmark -- --commands 1000000
cargo run --release --example text_storage_benchmark -- --commands 30000000
```

This mode needs space for the source and private snapshot (at least 4.8 GB
for 30 million rows). After the snapshot is complete, it invokes 4,000 commands:
1,000 distributed line jumps, word selections, vertical motions and counted
horizontal motions of each kind; every resulting anchor and head is checked.
The benchmark does not include UI rendering or full-file edits. The measured
process RSS excludes the OS page cache. See
[examples/command_results.txt](examples/command_results.txt).


## Progressive opening and early editing benchmark

```bash
cargo run --release --example text_storage_benchmark -- --opening 100000
cargo run --release --example text_storage_benchmark -- --opening 1000000
cargo run --release --example text_storage_benchmark -- --opening 30000000
```

This mode needs at least 4.8 GB of free disk for 30 million rows. It measures
the initial verified raw viewport and capture/edit of two disjoint rows,
including an immediate jump to the middle of the file. It drives 120 relative
scroll requests paced at up to 120 Hz, 120 absolute jumps paced at up to
60 Hz, and a 1,000-scroll burst. Every frame anchor is checked. It checks
selection/viewport transfer, chronological Undo/Redo and the complete original
and edited byte streams against independent expected input, without a large
output file. `ready_observed_ms` is elapsed time until the benchmark obtains
the prepared snapshot after its scheduled inputs; it is not precisely timed
copy completion. Command/viewport timing includes polling but no terminal
rendering. See [examples/opening_results.txt](examples/opening_results.txt).
