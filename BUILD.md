# Build and testing

## Requirements

Rust and Cargo. The initial project has no third-party dependencies.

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

The program currently provides a development status message, version and help.
It does not edit documents yet.

The checks and native Linux x86_64 release build were verified with Rust 1.100.1.
Other platforms have not been tested. Cargo's offline flag also works for
this dependency-free version.
