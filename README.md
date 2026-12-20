# Edutor

Independent keyboard- and mouse-friendly terminal editor, written in Rust.

Three interaction profiles share one editing engine: Classic, EduSel and Vim.

Version 0.0.19 shares the search/selection layout of Help and the palette,
prioritizes actual shortcut matches, and improves confirmation mnemonics. It retains multiple independent
buffers, three profiles with a tested initial subset, extended
keyboard handling with legacy fallback, and refined built-in Edu Dark colors.
Existing Unicode editing, progressive opening, Save/Save As and external
reload are retained. The selection-first profile is now named EduSel.
The reusable interaction definitions are now separated from terminal UI in
`src/interaction/`; effective TOML override support remains planned.
See REQUIREMENTS.md §2.1.1 and ARCHITECTURE.md.

```bash
cargo build --release --locked
./target/release/edutor examples/editor-test.md examples/editor-test.py
```

- F4 cycles Classic → EduSel → Vim → Classic without reopening documents.
- F1 opens quick help. Its final entry or :shortcuts opens the whole list.
  Type a shortcut or descriptive word to search; actual exact/prefix shortcuts
  precede description matches. Matching text is highlighted, and the
  selected row uses a brighter grey-magenta foreground in both columns.
  Match highlights are visible only during search. Related actions share a
  leading description word; Save and Insert variants keep their logical order
  within the same match rank.
  Tab/Shift+Tab cycles choices, Enter runs
  the selected shortcut. After Tab, type an exact shortcut to select it
  directly, then Enter. For countable operations, type a number alone
  or a complete counted shortcut (e.g. 5l or 5h in EduSel/Vim). Esc closes;
  Backspace returns to search.
  Classic Ctrl shortcuts execute directly from Search focus. Ctrl+: opens
  the palette from help (plain colon also works inside Classic help).
  In EduSel and Vim, colon from F1 opens exactly the same empty palette.
- Holding Ctrl in Classic opens hints when the terminal supplies standalone
  modifier press/release events; Ctrl+g and Ctrl+k execute directly.
- Click a buffer name above the document to switch buffers.
- Classic: Ctrl+N/P; EduSel: g n / g p; Vim: :bn / :bp.
- Classic: Ctrl+S saves, Ctrl+Q closes the current document (last closes the
  editor). Modal profiles: :w saves, :q closes the active buffer. In every
  profile :wq saves and closes, :wqa saves all modified buffers and quits,
  and :qa quits all, with independent decisions for dirty documents
  (s save, d discard, c or Esc cancel).
- Classic: Shift+Down/Up selects whole lines (repeat to extend); Ctrl+Right/Left
  selects words like EduSel w/b. Ctrl+5 then an arrow selects five words
  or lines; the portable count entry is Ctrl+U then 5. Ctrl+K deletes
  current/selected lines; count then Ctrl+K deletes N lines. Ctrl+L is
  unassigned. Normal digits type normally; Esc cancels a pending count.
- Shared palette commands `:select-lines 5` and `:delete-lines 5` work in
  every profile, using the same operations as the corresponding key bindings.
- Classic Ctrl+Shift+S opens the Save As path input. Ctrl+: opens the command
  palette. In modal profiles use `:` directly. F2 and F3 are unassigned
  in the released subset. The existing F1 palette entry remains available.
- Classic Ctrl+G, line number and Enter jumps to that line; entering a
  count and pressing Ctrl+G makes the same absolute jump (e.g. Ctrl+5,
  Ctrl+G). For relative movement without selection, use palette
  move-up N / move-down N. Ctrl+Up/Down without a count jumps to document start/end.
  Ctrl+E then h/l/s selects to line start/end/first nonblank character,
  exactly like EduSel gh/gl/gs. Esc cancels at the active character.
  No separate
  Home/End keys are required. Ctrl+Shift+N creates a new document.
- EduSel j/k keeps the column for a single step, counted jumps of multiple
  lines go to the line start. 10gg goes to line 10; gg goes to document start.
  w/W selects a word/WORD plus following horizontal spaces; e/E selects
  only through its last grapheme. b/B selects backward without overlapping
  the first glyph of the word on the right. The block cursor marks the real
  active selected character, and gl does not select a newline. Repeating
  t/T with the same target advances past the previous match.
- Modal Normal/Visual uses a block cursor in the active filename color;
  Insert/Classic a vertical bar in the terminal default color. Modal status
  names have distinct muted foregrounds in a field separate from the
  profile name, on the ordinary status background.
- If a terminal intercepts a shortcut, open `:keys` (in Classic: Ctrl+:, then
  `keys`, Enter) to inspect received events without editing or exposing
  clipboard contents; Esc closes. Save As is also available via the palette
  command `w filename`. Pressing w then Enter saves immediately;
  w followed by Space or Tab opens the empty path field within the same
  palette (`Command w:`). `wq` and `wqa` are command names, not paths.
  Type a relative, absolute or ~/ path, Tab/Shift+Tab to cycle matches,
  edit the completed name, and Enter to save; Enter on a directory navigates
  into it. Existing distinct targets still require confirmation. Open (`o`),
  goto, profile, hints and count commands use the same argument handling.
  The contextual path listing covers the current/explicit directory; the
  full recursive file picker remains pending.
- Command palette starts empty and searches descriptions (exact, prefix,
  substring); an exact command token shows its command family. Intentional
  suggestions update immediately. Tab/Shift+Tab
  cycle matching command names or argument values. The bottom bar shows
  profile, separately colored modal state, abbreviated path, line position,
  and right-aligned clickable F1 Help; byte offsets are not shown.
  q! discards the active buffer; qa! discards all and exits. Enter must
  explicitly execute the command; search text is not an implicit action.
- `:hints off` and `:hints on` disable or enable prefix menus for this run.

For Kitty, add these conditional mappings to `~/.config/kitty/kitty.conf`
to give Edutor the shifted shortcuts only while it is active:

```conf
map --when-focus-on var:edutor_active ctrl+shift+s
map --when-focus-on var:edutor_active ctrl+shift+n
```

Reload Kitty's configuration (e.g. `kill -SIGUSR1 "$KITTY_PID"` inside Kitty on Linux) or restart Kitty. Edutor sets the Kitty window
variable on entry and clears it on a normal exit. Requires a Kitty version
supporting conditional mappings. Edutor never changes your terminal config;
The existing F1 palette entry, then `w filename`, Enter works without the shifted shortcut.
A terminal multiplexer or global OS shortcut may still consume events.

The profiles are not complete emulations. The released Vim subset includes
characterwise Visual mode and explicitly supported dd, dw (within the current
line) and cc operators. Unfinished Vim word-end/find variants, visual line mode,
generalized operators and the browsable :w Tab file picker are withheld.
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
