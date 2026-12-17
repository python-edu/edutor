# Storage experiment 1

Status: complete, exploratory; no production backend selected.

Base Edutor commit: 2fb1e7b. Run on Linux x86_64 using Rust 1.100.1 in the
assistant development VM with approximately 9.7 GiB RAM. Release builds.
Three independent processes per backend and input size; medians below.
Kernel: Linux 6.18.64. Benchmark driver: Python 3.12.16.
The OS filesystem cache was not cleared. Alternating run order reduces,
but does not eliminate, cache and VM scheduling effects.

## Candidates

- **rope**: Ropey 1.6.1, a complete in-memory rope. It loads the whole input
  and supports general edits. The benchmark uses its ordinary line APIs.
- **file**: experimental buffered file access, sparse row index (one offset
  per 256 physical lines), and a map of edited rows. It displays the first
  rows before indexing; a complete index is built before random reads.
  Only per-row edits are implemented, not general editor operations.

Ropey and its dependencies are used only by this isolated experiment, not
the Edutor application. Retrieved package manifests declare Ropey MIT,
smallvec and str_indices MIT OR Apache-2.0.

## Workload

Generated variable-width UTF-8 CSV measurement records, including a header,
decimal coordinates, classes, Unicode descriptions and quoted comma-containing
fields. Row counts include the header. Each process reads the first 40
physical lines, loads/indexes the data, performs 1,000 deterministic
pseudo-random row reads (including boundary rows), prepends EDITED, to 1,000
rows, scans for the literal substring ground once per line, and streams
the complete modified content into a new file.

Both backends use the same positions, verify actual bytes read (checksum),
match count and SHA-256 of complete output. All 18 runs agreed, including
the nine paired output comparisons. The unit test covers mixed LF/CRLF,
Unicode, an unterminated last line and an edit.

## Results

All times are milliseconds; each value is the median of three runs.
RSS is peak process resident memory (Linux VmHWM); the kernel's filesystem
page cache and dirty output pages are not included. First 40 rows measures
access to text, not actual TUI rendering. File index time excludes its tiny
initial preview; rope load/index includes reading and building the rope.
Save uses buffered writes and flush, not fsync or an atomic save protocol.
The random-read test accesses the actual row bytes, not just metadata.

| Rows | Input (MiB) | Backend | Peak RSS (MiB) | First 40 rows (ms) | Index/load (ms) | 1,000 reads (ms) | 1,000 edits (ms) | Search (ms) | Save (ms) |
|---:|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 100,000 | 7.4 | file | 1.39 | 0.016 | 6.57 | 9.01 | 8.91 | 9.22 | 14.71 |
| 100,000 | 7.4 | rope | 10.82 | 11.891 | 11.15 | 1.35 | 3.38 | 14.62 | 5.31 |
| 1,000,000 | 75.2 | file | 1.42 | 0.021 | 61.97 | 9.11 | 9.70 | 88.25 | 148.19 |
| 1,000,000 | 75.2 | rope | 88.91 | 222.284 | 222.17 | 1.70 | 5.93 | 155.16 | 292.13 |
| 10,000,000 | 761.2 | file | 1.69 | 0.043 | 645.04 | 16.78 | 12.59 | 866.76 | 1585.89 |
| 10,000,000 | 761.2 | rope | 879.93 | 1129.411 | 1129.34 | 2.56 | 3.14 | 1412.84 | 805.82 |

At 10 million rows the file contains 798,141,430 bytes (761.2 MiB).
Ropey has peak RSS of about 880 MiB, whereas the row-indexed file prototype
has about 1.69 MiB. This is a process-memory result, not a claim that the
overall operating system uses no memory to cache file contents.

## Interpretation

- The file-backed approach permits prompt access to initial rows and keeps
  process RAM small even for large inputs.
- Ropey is faster for the 1,000 random reads and edits. The file prototype
  scans up to 256 lines for a random read; a richer local index/cache can
  be evaluated.
- For this line-oriented workload, the file scanner searches quickly, while
  Ropey streams the modified large document to output faster.
- Neither backend was measured here on a multi-gigabyte file, real UI
  rendering, concurrent requests, regex, full undo, arbitrary inserts and
  deletions, or stable snapshots under external file changes. The line
  overlay is NOT a general piece table and is not sufficient as the final
  editing engine.

## Design direction

Investigate one general piece-oriented text model with immutable original
chunks (memory or file-backed) and edit chunks, indexed for range and line
access. This is preferable to committing immediately to two unrelated
production editing engines. It must support arbitrary replacement (including
newlines), stable reads and safe external-change handling. Evaluate its
complexity and actual performance before selecting it over a rope. Do not
copy this limited row-overlay model into the core.

Next experiment: general piece-based range edits, line position mapping,
Unicode boundaries, undo/snapshot prerequisites and multi-gigabyte tests.
Establish the representation and invariants before implementing the UI.

## Reproduce

From this directory, on Linux, using Rust/Cargo and Python 3.11 or newer:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
python run_benchmarks.py 3
```

The runner creates temporary measurement CSVs below data/, deletes each output
after hashing and removes input fixtures after each size. It overwrites
results.json with measurements from the current run. Large data and build
outputs are ignored by Git. Approximately 2 GB of free disk space is needed
for the 10-million-row scenario, excluding the build and toolchain.

See results.json for exact per-run values.
