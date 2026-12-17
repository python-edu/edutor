# Storage experiment 2 — persistent, file-backed piece tree

## Question

Can one general-purpose text representation handle normal text and multi-gigabyte
measurement files without loading the complete file into process memory?

The experiment uses only the Rust standard library, no unsafe blocks and no
production editor changes. Both memory and disk backing share the same persistent
AVL piece tree. Each node caches byte length, LF count and height. Leaves refer
to bounded, immutable backing ranges; replacing an arbitrary valid UTF-8 byte
range creates a new revision and shares unchanged nodes with the old revision.
Logical lines are zero-based, LF-delimited, and include a final empty line after
a trailing LF. Byte offsets are u64. CRLF bytes are preserved.

## Method and results

Linux x86_64, Rust 1.100.1, release profile, 2026-12-17.
Each row is 79 ASCII bytes including LF. Data generation is outside the timings.
One run per size, in ascending order, on the same virtual environment.
The first operation copies input to a newly created private file and indexes
that copy. Reads use 1,000 deterministic line indices; edits use 1,000 distinct
original lines, processed in descending order. Each of five edit kinds occurs
200 times: prefix insertion, byte deletion, LF insertion, whole-line replacement
with Unicode/CRLF, and whole-line deletion. The net LF change is zero.
An old root is retained during edits and saving. Save streams the new revision
to a separate output. A streaming row oracle verifies **every output byte**.
Verification is included in peak process RSS but not the save or edit times.

| Physical rows | Input bytes | Open + index (ms) | 1,000 reads (ms) | 1,000 edits (ms) | Save (ms) | Peak RSS (MiB) | Exact output |
|---:|---:|---:|---:|---:|---:|---:|:---:|
| 100,000 | 7,900,000 | 32 | 36 | 68 | 9 | 3.50 | yes |
| 1,000,000 | 79,000,000 | 101 | 38 | 94 | 61 | 3.80 | yes |
| 10,000,000 | 790,000,000 | 11,063 | 45 | 108 | 7,799 | 5.85 | yes |
| 30,000,000 | 2,370,000,000 | 20,458 | 76 | 135 | 17,202 | 9.75 | yes |

Raw measurements: [results.txt](results.txt).

The 30M-row file exceeded both 2 GB and 2 GiB. Maximum RSS in this run was
9,984 KiB. RSS is not total system memory: the OS page cache is not included.
I/O timings are wall clock and cache state was not controlled. No repeated
trials or interactive latency percentiles were collected. Save timings do not
include fsync, atomic replacement or original-file conflict checks. The trial
uses different fixtures/workloads from experiment 1; these numbers are not a
controlled head-to-head speed comparison with Ropey.

At the largest size the additional snapshot and output each occupy roughly
2.37 GB, so the trial needs roughly 7.11 GB for three files at once. The initial
snapshot and indexing must complete before this prototype can be used.

## Correctness tests

Six unit tests pass in addition to the four full-file trials:

- Empty and CRLF text, Unicode, invalid byte offsets, and line bounds.
- UTF-8 sequence crossing a 64 KiB chunk boundary, external source truncation
  and rename, old revision preservation after a disk-backed edit.
- Invalid UTF-8 rejection and refusal to overwrite a pre-existing snapshot.
- 3,000 deterministic randomized replacements against a String oracle,
  including retained old revision, sampled line coordinates and tree invariants.
- A large multi-line replacement crossing several leaves, exact old/new contents.
- 10,000 alternating end insertions and balanced tree invariants.

The root editor still passes formatting, check, Clippy, its three CLI tests
and its release build; the isolated package passes the same checks, its six
unit tests and its release build.

## Reproduce

From this directory (Linux, bash, installed Rust toolchain):
```bash
cargo test --offline
./run_benchmarks.sh 10000
./run_benchmarks.sh
```
The first benchmark command is a small trial; the second runs the four sizes
above. The script creates and cleans up a distinct temporary directory.
Keep at least 7.2 GB free for the full trial, plus build files.
The raw results are from running the same binary and same workload sequentially;
the runner itself was additionally executed for 10,000 rows.

## Assessment

Retain the balanced piece tree with immutable interchangeable memory/disk
backing as the leading architecture. The core range, line and revision model
is independent of the backing choice; the implementation is not integrated into
the editor and the exact opening strategy is not locked in.

Important missing pieces:
- Safe production backing lifecycle, cleanup after crashes, disk-full handling,
  snapshot-file isolation, and detection of concurrent writes. Checking size
  and modification time during copying is only best-effort; do not assume an
  atomic source snapshot. The prototype's caller must keep the private snapshot
  unchanged and remove it when finished.
- Faster/progressive opening of large files without weakening snapshot safety;
  investigate OS-supported copy-on-write copies where feasible, and a bounded
  cache for disk leaf access. Do not rely on any unsupported OS feature.
- Fragmentation/coalescing and long-running undo-history budgets: the test
  shares old nodes but does not measure millions of edit transactions.
- Checked arithmetic, grapheme positions, streaming search interface,
  transaction grouping, multiple selections, recovery, atomic save, and
  cross-platform runtime validation. Only UTF-8 input is handled here.
- Tests of extremely long single lines and representative interactive workloads
  (including cold I/O and latency distributions) before a performance guarantee.

The measured initial open time and disk usage are the main engineering tradeoffs.
They must be addressed independently of the editor's command and display layers.
