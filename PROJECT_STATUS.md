# Project status

## Checkpoint 0 — repository setup

- [x] Project named Edutor.
- [x] Initial consolidated requirements.
- [x] Proposed modular architecture and implementation checkpoints.
- [x] Bootstrap archive created and tested by extracting into a clean Git repository.
- [ ] User creates the authoritative local and GitHub repositories.
- [ ] Rust toolchain available in the development/test environment.
- [ ] Minimal Cargo project compiled and tested.
- [ ] Text storage prototype and large-file benchmarks.

## Current limitation

The initial assistant development environment did not contain rustc, cargo or
rustup. No Rust code or unverified binary is included in this archive.

The next development checkpoint requires a working Rust toolchain and reproducible
local build and test commands.

## Open decisions

See the open items in REQUIREMENTS.md and ARCHITECTURE.md. In particular,
measure storage and coordinate mapping before implementing extensive UI features.
The exact project license and third-party resource licenses have not been finalized.
