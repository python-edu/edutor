# Edutor

Independent keyboard- and mouse-friendly terminal editor, written in Rust.

Three interaction profiles share one editing engine: Classic, EduSel and Vim.

Version 0.0.21 retains validated live-reloaded keymaps and separates the
logical keyboard interpreter from terminal events. The default executable and
interface are unchanged. The library can be built and tested without the
terminal backend.
It preserves the default keys, shared search and help behavior, three
profiles, Unicode editing, independent buffers and progressive opening.
The reusable interaction definitions and effective map live in
`src/interaction/`; the terminal and document host stays separate.
See REQUIREMENTS.md §2.1.1–2.1.2 and ARCHITECTURE.md.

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
  by default. The existing F1 palette entry remains available.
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
parity, the interactive shortcut editor and additional keymap contexts,
the shared file picker, clipboard history, search, general TOML settings,
syntax highlighting and LSP are pending.
`PROJECT_STATUS.md` records the tested scope and limitations.

## Documentation

- [Requirements](REQUIREMENTS.md)
- [Architecture](ARCHITECTURE.md)
- [Project status](PROJECT_STATUS.md)
- [Build and testing](BUILD.md)
- [Changelog](CHANGELOG.md)


## User shortcuts

The first launch creates a commented `keymaps.toml` if it does not exist:

- Linux/macOS: `$XDG_CONFIG_HOME/edutor/keymaps.toml` or
  `~/.config/edutor/keymaps.toml`.
- Windows: `%APPDATA%/edutor/keymaps.toml` (native Windows runtime not yet tested).

Uncomment the relevant default assignment and replace its value. For example,
to deliberately replace Classic Save and EduSel right movement:

```toml
[classic.normal]
"file.save" = "F2"

[edusel.normal]
"navigate.character.right" = "r"
```

These are examples, not additional default shortcuts. A space separates keys
of a sequence (e.g. `"z z"`); letters in modal profiles are case-sensitive.
Use an explicit `Ctrl+Shift+` modifier for shifted Control shortcuts.
Edit the existing tables rather than creating duplicate tables. The effective
map is applied after validation, including swaps and prefix collisions.
F1, :shortcuts and prefix hints use the actual binding. The old binding is
removed, and a bad configuration keeps the last valid map (embedded defaults
on initial launch). Remove or comment an assignment to restore its default.
The configuration is re-read in the background approximately every 500 ms
plus I/O and UI scheduling time; the editor never rewrites an existing file.

This checkpoint supports configurable catalog operations in the normal
context of all three profiles; the same applicable Vim motion bindings are
used in Visual. Ordinary typing/navigation, Esc, the count grammar,
F1/F4, and the Vim operator grammar are protected. Other contexts and the
interactive :config shortcut editor remain pending. Only the listed
operations in the generated template are currently editable.
