# Build and testing

## Requirements

Rust and Cargo. The production package has no third-party dependencies.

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
The library has the persistent text and document cores; interactive editing
is not yet wired to the executable.

The checks and native Linux x86_64 release build were verified with Rust 1.100.1.
Other platforms have not been tested. Cargo's offline flag also works for
this dependency-free version.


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
