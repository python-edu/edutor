# Edutor

Independent keyboard- and mouse-friendly terminal editor, written in Rust.

Three interaction profiles share one editing engine: Classic, Select and Vim.

Version 0.0.9 is a quality-focused checkpoint: multiple independent buffers,
three profiles with a tested initial subset, aligned grouped help, extended
keyboard handling with legacy fallback, and refined built-in Edu Dark colors.
Existing Unicode editing, progressive opening, Save/Save As and external
reload are retained. The selection-first profile is now named Select.

```bash
cargo build --release --locked
./target/release/edutor examples/profile-test-1.txt examples/profile-test-2.txt
```

- F4 cycles Classic → Select → Vim → Classic without reopening documents.
- F1 opens searchable help; Esc closes it. Classic Ctrl shortcuts execute
  directly from open help while ordinary letters filter it.
- Holding Ctrl in Classic opens hints when the terminal supplies standalone
  modifier press/release events; Ctrl+g and Ctrl+k remain subgroup prefixes.
- Click a buffer name above the document to switch buffers.
- Classic: Ctrl+G then N/P; Select: g n / g p; Vim: :bn / :bp.
- Classic: Ctrl+S saves, Ctrl+Q quits. Modal profiles: :w saves,
  :q closes the active buffer, :qa quits all.
- Classic Ctrl+Shift+S opens the Save As path input. Ctrl+: opens the command
  palette; F3 is a legacy-terminal fallback for the palette and its Save As
  command. In modal profiles use `:` directly. F2 is no longer assigned.
- Modal Normal uses a block cursor, Insert a vertical bar; both have distinct
  muted status colors.
- `:hints off` and `:hints on` disable or enable prefix menus for this run.

The profiles are not complete emulations. The released Vim subset includes
characterwise Visual mode and explicitly supported dd, dw (within the current
line) and cc operators. Unfinished word-end/find variants, visual line mode,
generalized operators, :wq and :w Tab file-picker behavior are withheld.
The shared file picker, full selection/keymap parity, clipboard history,
search, TOML configuration, syntax highlighting and LSP are pending.
`PROJECT_STATUS.md` records the tested scope and limitations.

## Documentation

- [Requirements](REQUIREMENTS.md)
- [Architecture](ARCHITECTURE.md)
- [Project status](PROJECT_STATUS.md)
- [Build and testing](BUILD.md)
- [Changelog](CHANGELOG.md)
