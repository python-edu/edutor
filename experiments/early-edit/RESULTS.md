# Storage experiment 4 — early edits and safe handoff

## Goal

Allow useful local editing during progressive opening, without writing into an
externally mutable file or silently losing the user's edits on conflict.
Reuse the preceding viewport worker and persistent piece tree instead of
introducing a new text engine. No third-party Rust dependency or unsafe code.

## Safety model

A fast filesystem copy-on-write clone can be useful where natively supported,
but it cannot be a requirement. A capability probe on this test workspace's
ext4 filesystem, using a 64 KiB file and `cp --reflink=always`, returned
"Operation not supported". This external utility was used only for the probe;
the experiment does not call it or depend on it.

The portable fallback proceeds as follows:

1. The progressive viewport retrieves visible raw text and starts copying/indexing
   the source in the background. The active area is captured from the verified
   original and compared byte-for-byte with the displayed bytes. The capture
   contains real text, not presentation padding.
2. Freeze the captured UTF-8 bytes and use the same persistent `Text` tree for
   local edits. Pending regions refer to nonoverlapping original byte ranges.
   Returning to a captured region must preserve its edits.
3. Build the final piece-tree base from the already copied private snapshot on
   a preparation worker; no second full copy. The prototype still builds a
   sparse index in the copy pass and a tree index in a second pass.
4. Before handoff, check the source signature, validate every captured original
   range against the immutable base, then apply replacements in descending
   original-offset order. Check the source again. A new complete revision is
   returned only on success. No original file is modified.
5. On a failed copy, invalid UTF-8, range mismatch or detected external change,
   retain the journal. Explicitly export its original anchors, original bytes
   and latest edited bytes to a new recovery file; do not overwrite a file
   or automatically rebase. Recovery can be loaded and validated again.

Original/source changes after a successful handoff need the ordinary external
change and save conflict lifecycle. The metadata checks (including inode/device
and ctime on Unix) are best-effort, not an atomic filesystem snapshot or a
guarantee against arbitrary concurrent writers. The copied backing must remain
private and unchanged while revisions exist.

## Measured results

Linux x86_64, Rust 1.100.1, release profile, 2026-12-17. One trial per size.
The 79-byte input rows were generated immediately before measurement. OS cache
and scheduling were not controlled. The benchmark measures raw text operations,
not terminal rendering or actual keystroke-to-pixel latency.

Workflow: request first viewport; freeze its first row and insert Unicode;
perform 1,000 single-character insertions; jump near EOF, capture and replace
a row with a Unicode multi-line CRLF/LF replacement; undo/redo that change;
revisit the first row and verify that the pending text is still present.
Wait on the prepared base without blocking the viewport, apply the journal,
stream the complete edited revision to a separate file, and compare every
output byte with an independent row oracle.

| Metric | 1M rows (79 MB) | 30M rows (2.37 GB) |
|---|---:|---:|
| Open to first raw viewport | 1.114 ms | 1.920 ms |
| Open to first local edit | 1.136 ms | 1.942 ms |
| Published copied bytes at first local edit | 0 | 0 |
| 1,000 local edits | 2.406 ms | 4.921 ms |
| Jump near EOF, capture and edit | 0.207 ms | 0.206 ms |
| Published copy/index frontier before far edit | 262,144 B | 1,048,576 B |
| Complete copy and piece-tree base ready | 0.390 s | 4.656 s |
| Apply/validate pending regions after preparation | 3.626 ms | 3.728 ms |
| Stream edited file | 0.126 s | 2.786 s |
| Peak process RSS | 4.48 MiB | 9.79 MiB |
| Full edited output matches oracle | yes | yes |

At 30M rows, the far edit targeted byte 2,369,992,100 before the first
1.05 MB had been copied/indexed and published. Both early-edited regions were
retained and applied exactly; the initial revision remained unchanged.
The source is read-only throughout the experiment. Full save timing excludes
fsync, atomic replacement and the file watcher. Peak process RSS excludes the
OS page cache. Do not compare the preparation times causally against earlier
experiments with different workloads and cache state.

Raw measurements: [results.txt](results.txt).

## Verification

Eight tests cover:
- Local Unicode insertion, deletion and multiline replacement, chronological
  undo/redo across independent regions, and byte-exact final application.
- Revisiting local regions, overlapping/changed captures, invalid offsets and
  invalid UTF-8.
- All-or-nothing refusal on conflicting captured bytes; preservation of local
  user text and the original base.
- Lossless recovery file save/load; never overwriting an existing file;
  malformed/excessive recovery lengths rejected.
- Empty file and UTF-8 boundaries.
- Copy-to-tree handoff without another full copy, retained original revision.
- Source replacement after copying and source modification while preparing:
  pending user text stays available, the externally changed file is not written.

The new API additions to the two earlier experimental packages preserve their
existing tests. There are no changes to the production Cargo package.

Run on Linux with Rust and bash:
```bash
cargo test --offline
./run_benchmarks.sh 100000
./run_benchmarks.sh
```
The last command needs at least 7.2 GB free for the source, copy and output,
plus build artifacts. The runner creates a private temporary directory and
cleans it up. The full trials were performed before adding explicit recovery
file parsing/writing and joining the preparation worker at disposal; these
do not change the measured edit workflow. Re-run the small trial on final
source to confirm the archive.

## Production implications and remaining limits

The leading model is still one persistent piece tree, with local opening
transactions later adopted into the verified revision. Do not expose a
permanent second editor mode or use a second editing engine.

This is a proof of **bounded local editing**, not complete early editing of
arbitrary cross-region selections, global search/replace or whole-document
operations. The prototype accepts up to 64 disjoint original windows of up to
64 KiB, with up to 1 MiB edited text per window. It does not merge overlapping
windows, remap all viewport coordinates after changes, or implement an
integrated rendered overlay. Such operations need explicit availability and
correct coordinate semantics. The production UI must fetch captures through
the viewport worker (the experimental convenience method does synchronous
bounded I/O). No UI thread should wait on copy, disk access, indexing, cleanup
or thread joins.

Local undo/redo history is retained in the journal and tested; the common
production transaction/history module must carry it across the handoff.
Recovery files contain latest content and original coordinates, not complete
documents or undo history. This is explicit export/reload, not automatic
crash recovery or fsync-backed journal durability. A write failure must be
reported, not treated as a saved recovery.

For production, unify the copy and piece index construction where practical,
adopt immutable backing ownership and cancellation, and handle disk-full,
source races, resource budgets and crash cleanup. Investigate native
copy-on-write clone APIs on supporting filesystems; no such fast path was
validated here. Test cold/slow storage, huge lines, actual terminal and
Windows/macOS behavior. Preserve accepted user edits and safe conflict
decisions across all these changes.
