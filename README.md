# Edutor

Independent keyboard- and mouse-friendly terminal editor, written in Rust.

Three interaction profiles share one editing engine: Classic, EduSel and Vim.

Version 0.0.11 is a quality-focused checkpoint: multiple independent buffers,
three profiles with a tested initial subset, aligned grouped help, extended
keyboard handling with legacy fallback, and refined built-in Edu Dark colors.
Existing Unicode editing, progressive opening, Save/Save As and external
reload are retained. The selection-first profile is now named EduSel.

```bash
cargo build --release --locked
./target/release/edutor examples/editor-test.md examples/editor-test.py
```

- F4 cycles Classic → EduSel → Vim → Classic without reopening documents.
- F1 opens searchable help; Esc closes it. Classic Ctrl shortcuts execute
  directly from open help while ordinary letters filter it.
- Holding Ctrl in Classic opens hints when the terminal supplies standalone
  modifier press/release events; Ctrl+g and Ctrl+k execute directly.
- Click a buffer name above the document to switch buffers.
- Classic: Ctrl+N/P; EduSel: g n / g p; Vim: :bn / :bp.
- Classic: Ctrl+S saves, Ctrl+Q closes the current document (last closes the
  editor). Modal profiles: :w saves, :q closes the active buffer. In every
  profile :qa quits all, with independent decisions for dirty documents.
- Classic: Ctrl+L selects a whole line; repeat to extend. Ctrl+K deletes
  current/selected lines (no second K needed). Ctrl+5 then Ctrl+L selects
  five lines on enhanced terminals; portable count entry is Ctrl+U then 5
  then Ctrl+L. Use the same count before Ctrl+K for deletion. Normal
  digits type normally; Esc cancels a pending count.
- Shared palette commands `:select-lines 5` and `:delete-lines 5` work in
  every profile, using the same operations as the corresponding key bindings.
- Classic Ctrl+Shift+S opens the Save As path input. Ctrl+: opens the command
  palette; F3 is a legacy-terminal fallback for the palette and its Save As
  command. In modal profiles use `:` directly. F2 is no longer assigned.
- Classic Ctrl+G, line number and Enter jumps to that line; a count before
  Up/Down moves by that many lines. Ctrl+Up/Down goes to paragraph boundaries.
  Ctrl+Shift+N creates a new document.
- EduSel j/k keeps the column for a single step, counted jumps of multiple
  lines go to the line start. w/W select through the word/nonblank-run end;
  b/B select backward to the start. The block cursor marks the real active
  selected character, and gl does not select a newline.
- Modal Normal/Visual uses a block cursor in the active filename color;
  Insert/Classic a vertical bar in the terminal default color. Modal status
  labels have distinct muted colors.
- If a terminal intercepts a shortcut, open `:keys` (in Classic: F3, then
  `keys`, Enter) to inspect received events without editing or exposing
  clipboard contents; Esc closes. Save As is also available via the palette
  command `w filename`.
- `:hints off` and `:hints on` disable or enable prefix menus for this run.

For Kitty, add these conditional mappings to `~/.config/kitty/kitty.conf`
to give Edutor the shifted shortcuts only while it is active:

```conf
map --when-focus-on var:edutor_active ctrl+shift+s
map --when-focus-on var:edutor_active ctrl+shift+n
```

Reload Kitty's configuration or restart Kitty. Edutor sets the Kitty window
variable on entry and clears it on a normal exit. Requires a Kitty version
supporting conditional mappings. Edutor never changes your terminal config;
F3, then `w filename`, Enter works without the shifted shortcut.
A terminal multiplexer or global OS shortcut may still consume events.

The profiles are not complete emulations. The released Vim subset includes
characterwise Visual mode and explicitly supported dd, dw (within the current
line) and cc operators. Unfinished word-end/find variants, visual line mode,
generalized operators, :wq and :w Tab file-picker behavior are withheld.
The shared line commands already have common operation IDs. Full profile
parity and editable TOML keymaps, the shared file picker, clipboard history,
search, TOML configuration, syntax highlighting and LSP are pending.
`PROJECT_STATUS.md` records the tested scope and limitations.

## Documentation

- [Requirements](REQUIREMENTS.md)
- [Architecture](ARCHITECTURE.md)
- [Project status](PROJECT_STATUS.md)
- [Build and testing](BUILD.md)
- [Changelog](CHANGELOG.md)
