# Edutor

Independent keyboard- and mouse-friendly terminal editor, written in Rust.

Three interaction profiles share one editing engine: Classic, Helix2 and Vim.

Version 0.0.8 includes the first working subset of all three profiles, multiple
open documents, independent cursor/selection and history for each buffer,
centered grouped help and the built-in Edu Dark UI palette. Existing Unicode
editing, progressive opening, Save/Save As and external reload are retained.

```bash
cargo build --release --locked
./target/release/edutor examples/profile-test-1.txt examples/profile-test-2.txt
```

- F4 cycles Classic → Helix2 → Vim → Classic without reopening documents.
- F1 opens searchable help for the active profile; Esc closes help.
- Click a buffer name above the document to switch buffers.
- Classic: Ctrl+G then N/P; Helix2: g n / g p; Vim: :bn / :bp.
- Classic: Ctrl+S saves, Ctrl+Q quits. Modal profiles: :w saves,
  :q closes the active buffer, :qa quits all.
- F2 opens the provisional Save As path input; F3 opens the provisional
  universally available command palette. In modal profiles, use `:` directly.
- `:hints off` and `:hints on` disable or enable prefix menus for this run.

The profiles are not complete emulations. Current Vim operators cover a
subset, and full selection/keymap parity, clipboard history, search, shared
file picker, TOML configuration, syntax highlighting and LSP are pending.
`PROJECT_STATUS.md` records the tested scope and limitations.

## Documentation

- [Requirements](REQUIREMENTS.md)
- [Architecture](ARCHITECTURE.md)
- [Project status](PROJECT_STATUS.md)
- [Build and testing](BUILD.md)
- [Changelog](CHANGELOG.md)
