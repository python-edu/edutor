# Edutor

Independent keyboard- and mouse-friendly terminal editor, written in Rust.

Three interaction profiles will share one editing engine: Classic, Helix2 and Vim.

The persistent text, document and shared command cores are implemented and
tested, including Unicode-aware movement, multiple selections, atomic
transactions, Undo/Redo, progressive file opening and early edit handoff.
Version 0.0.7 extends the interactive terminal preview: open a UTF-8
file or an empty document, navigate, select and edit, Undo/Redo, use the
mouse, save, Save As, and automatic reload of clean documents when disk changes.

```bash
cargo build --release --locked
./target/release/edutor
./target/release/edutor example.txt
```

F1 opens centered searchable help; Ctrl+Q quits. Ctrl+S saves the current
document; Ctrl+Shift+S or temporary F2 opens a Save As path input.
Dirty documents retain local edits on external changes. The final profiles,
shared picker, configuration and language features are not implemented yet.

## Documentation

- [Requirements](REQUIREMENTS.md)
- [Architecture](ARCHITECTURE.md)
- [Project status](PROJECT_STATUS.md)
- [Build and testing](BUILD.md)
- [Changelog](CHANGELOG.md)
