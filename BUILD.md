# Build and testing

## Current stage

This repository currently contains documentation only. There is no Cargo manifest
or compilable source yet.

## Planned workflow

1. Establish a Rust toolchain on Linux x86_64.
2. Add the minimal Cargo package with a library and thin executable.
3. Build, run and test the package in the development environment.
4. Record the actual commands and outcomes in PROJECT_STATUS.md.
5. Develop and benchmark the text storage prototype before committing to a storage
   architecture.

Once Cargo is configured, the intended standard checks are:

    cargo fmt --check
    cargo check
    cargo clippy
    cargo test

These commands are provisional and have not yet been run on Edutor.
Cross-platform CI and packaging will be added after the initial local development
loop is established.
