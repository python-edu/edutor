# Changelog

## 0.0.2

- Added the production persistent UTF-8 piece-tree text buffer with checked
  byte/line coordinates, streaming range access and immutable revisions.
- Added atomic batch replacements in original coordinates, with no external
  library dependencies.
- Added one-pass private disk snapshot and line-index creation with progress,
  cancellation, best-effort source conflict detection and automatic backing
  lifetime management.
- Verified ordinary and multi-gigabyte text storage, including a 30-million-row
  fixture, and added a reproducible benchmark.
- The interactive editor is not implemented yet.

## 0.0.1

- Established the project name, consolidated requirements and proposed architecture.
- Initialized an independent dependency-free Cargo package with library and executable.
- Added basic help, version output and three CLI integration tests.
