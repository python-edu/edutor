# Storage experiment 3 — opening and navigation under load

## Goal

Display meaningful visible content before copying/indexing a large file.
Keep relative scrolling and byte-based jumps independent of the scanned prefix.
This isolated standard-library prototype does not implement a real terminal
renderer or the editor's production edit lifecycle.

## Design

- A dedicated viewport worker reads the live original using a separate file
  handle. A 256 KiB local window includes 64 KiB look-behind and forward
  read-ahead. Subsequent nearby movements reuse cached bytes. Distant byte
  jumps refill around the destination instead of traversing intervening content.
- Another worker copies to a newly created private file and simultaneously
  builds a sparse LF index (one offset per 256 physical lines). It yields
  between 256 KiB chunks if a viewport request is outstanding. Already
  executing I/O cannot be preempted by this policy.
- Single UI producer submits motions through a bounded 2,048-entry channel
  using try_send, without waiting on a full queue. The worker merges
  consecutive same-direction motions and discards older pending motions
  superseded by an absolute jump. Direction reversals retain order. The
  latest-result slot and request sequence prevent stale frames from appearing
  as results for a newer position. A full queue returns WouldBlock: the caller
  must retain/retry the input, rather than silently dropping it.
- A frame contains up to 40 physical lines, each represented by up to 160
  raw prefix bytes, and the actual byte anchor. A scroll from the beginning
  tracks exact line numbers. Byte jumps align to a real line without claiming
  a precise line number before the index is available.
- Source metadata is checked before/after viewport reads, and at the end of
  copying. Detected changes invalidate provisional views. On Unix we also
  compare inode/device and ctime. These are best-effort checks; the prototype
  neither guarantees an atomic source snapshot nor permits durable edits.
- The scan budget is 2 MiB per motion/frame. Very long lines return an explicit
  bounded-scan limitation; a production display needs a visual-segment and
  cancellation policy. This is not a permanent large-file editing restriction.

## Final results

Linux x86_64, Rust 1.100.1, release profile, 2026-12-17. One final trial at
each size, with files generated immediately beforehand; OS cache state was
not controlled. This is a raw viewport worker benchmark, not terminal drawing,
GPU throughput, or end-to-end keyboard-to-pixel measurement.

The input contains fixed 79-byte measurement rows. The benchmark independently
validates each delivered viewport against expected row bytes and verifies the
entire copied file byte-for-byte, plus every sparse index entry.

| Metric | 1M rows (79 MB) | 30M rows (2.37 GB) |
|---|---:|---:|
| Open + first viewport | 2.436 ms | 1.454 ms |
| Copied bytes at first viewport | 0 | 0 |
| Early jump near EOF, before copy | 0.188 ms | 0.439 ms |
| 120 Hz scrolling, timely frames | 358/360 | 356/360 |
| Scrolling timely p95 | 0.690 ms | 0.582 ms |
| Scrolling maximum timely frame | 4.471 ms | 3.817 ms |
| Max scroll submission time | 0.432 ms | 2.736 ms |
| 60 Hz distant jumps, timely frames | 120/120 | 120/120 |
| Distant jump timely p95 | 0.533 ms | 0.502 ms |
| Distant jumps beyond copy/index frontier | 0/120 | 120/120 |
| 1,000-event burst, final correct viewport | 1.188 ms | 2.021 ms |
| Elapsed from opening until copy join | 5.180 s | 12.822 s |
| Peak process RSS | 3.38 MiB | 4.32 MiB |
| Full file/index/content verification | passed | passed |

Scroll trial: 360 events at an 8.333 ms period, each moving 100 physical
lines, including direction reversals. The requested speed is 12,000 rows/s.
Jump trial: 120 events at 16.667 ms intervals, targeting dispersed positions.
The burst submits 1,000 scrolls of 20 rows without waiting for intermediate
frames; the resulting anchor must be exactly the 20,000th zero-based row.
All 360 scrolling events and 120 jump events on the 30M file were submitted
while copying/indexing remained incomplete. All 120 jump targets were beyond
the copy/index frontier at submission. The early jump reached the byte
2,369,992,100 (near EOF) before any bytes had been published as indexed.

Timely p95 and maximum only describe frames delivered within the deadline;
the missed-or-superseded counts are explicitly reported (2/360 and 4/360
for scrolling). The UI is not required to paint every intermediate position
when events outrun presentation, but the eventual cumulative position must
match. All final anchors were correct. Copy join elapsed includes the scripted
interactive workload and waiting for copying; it is not an isolated copy
latency. Peak RSS excludes OS page cache. No fsync or production conflict checks.

Raw final results: [results.txt](results.txt).

An initial mutex-based submission experiment had occasional long delays; on
the 30M file it recorded 15/360 missed scrolling frames, 7/120 missed distant
jumps and a maximum submission duration of 144.517 ms. We replaced its input
mailbox with the bounded nonblocking channel, then repeated the trials. The raw
initial diagnostic is [results-initial.txt](results-initial.txt); it describes
the earlier implementation, not a reproducible benchmark of this final source.
Independent single runs and uncontrolled cache/scheduler conditions do not
establish a causal performance guarantee.

## Reproduce

From this directory on Linux (Rust toolchain and bash):
```bash
cargo test --offline
./run_benchmarks.sh 100000
./run_benchmarks.sh
```
The script makes a private temporary directory and removes generated data.
The full trial needs about 4.75 GB free, plus build artifacts. Each run takes
at least the duration of its simulated event stream; data generation,
copying and independent byte verification can add time.

## Tests

Six unit tests cover browsing in both directions across a cache boundary,
accurate sparse index, 1,000-event scroll and jump bursts, invalidation after
external truncation, empty/unterminated final lines, the explicit bounded
long-line scan policy and refusal to overwrite an existing snapshot.
Four large-file trials (two initial diagnostic, two final) all verified
every copy byte and final navigation position.

## Follow-on engineering

The early display target is met in the measured workload. The scroll latency
target is met for most updates, not all, and the work has not been tested on
cold data, slower drives, network storage, Windows or macOS. Hardware stalls
cannot be eliminated by application-side scheduling. Do not promise zero missed
frames. Real rendering, wrap, Unicode/grapheme positions, resizing, scrollbars,
mouse events and CSV virtual padding remain untested.

Production must keep the actual UI event loop out of file open, file reads,
copying and thread joins. It must handle full input queues, report navigation
errors even if a newer request supersedes a frame, cancel obsolete expensive
work, and maintain correct bounded memory for pathological long lines. The
prototype returns a bounded-scan error rather than solving horizontal
navigation of a multi-megabyte line.

The private copy is not yet a production-safe immutable snapshot, and this
experiment intentionally does not allow editing against the provisional view.
Establish a safe handoff into the persistent piece tree and early editing:
investigate OS-supported copy-on-write snapshots, with a portable background
copy fallback, clear conflict semantics and robust lifecycle management.
Do not freeze the provisional browsing implementation as a second editor mode.
