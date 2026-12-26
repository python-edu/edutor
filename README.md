# Edutor

Independent keyboard- and mouse-friendly text editor, written in Rust.
The terminal frontend is stable at the current checkpoint; the desktop
frontend is experimental.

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

The current development checkpoint adds interactive, background literal
document search to EduSel using the common GUI/TUI application layer.
Native verification of this checkpoint is pending; see PROJECT_STATUS.md
and COMMAND_CATALOG.md.

```bash
cargo build --release --locked
./target/release/edutor examples/editor-test.md examples/editor-test.py
```

### Launching Edutor

- An interactive terminal, including SSH, selects TUI automatically. The
  presence of a graphical desktop does not change this.
- `edutor --tui FILE` explicitly selects the terminal frontend.
- `edutor --gui FILE` explicitly selects the experimental graphical frontend.
  Build with `cargo build --release --features gui` to enable it.
  A build without that feature reports a clear error for GUI launches.
- `edutor -- --gui` opens a file literally named `--gui`.
- Help (`--help`) and version (`--version`) work without either frontend.

The command opens an empty window when no filenames are provided. Both
frontends use the same application, commands and cell painter. The first
GUI checkpoint does not yet include IME preedit display,
installation/desktop entries or verified platform parity.

### Linux: run the current development build from any directory

After building the combined frontend in a local checkout, run:

```bash
cargo build --release --features gui
sh scripts/install-user.sh
```

This creates only the current user's `~/.local/bin/ed` symbolic link to
the checkout's `target/release/edutor`. It refuses to overwrite an unrelated
existing entry. Put `$HOME/.local/bin` before system directories in PATH
(e.g. in Bash's `~/.bashrc`):

```bash
export PATH="$HOME/.local/bin:$PATH"
```

Then `ed file.txt` opens that file in the current directory and
`ed --gui file.txt` explicitly selects GUI. Every successful rebuild at
the same release path is used on the next launch; installation is not
repeated. This intentionally shadows the system `ed` command for this
user only; invoke the system executable by its absolute path if needed.
Shell aliases/functions take precedence over PATH; use `type -a ed` to
diagnose conflicts. No administrator privileges, shell configuration edits,
or changes to EDITOR are performed by the script. To remove the development
link without deleting any files or settings, run
`sh scripts/install-user.sh --remove` from the checkout.
This is not yet the standalone distribution installer.

### Optional developer automation

Install Just separately from Edutor. Run `just` to list recipes,
`just test` to check the Cargo test matrix, or `just install` to build
and install the combined GUI/TUI development binary. Linux reuses the
existing `ed` launcher; Windows uses Cargo's user installation of
`edutor.exe`. See [BUILD.md](BUILD.md#developer-workflow-with-just) for the
Git workflow and the [native release process](BUILD.md#native-binary-release-and-publication)
using the existing debserver distribution service.

### Editing

- Explicit clipboard commands work in both hosts. Classic: Ctrl+c, Ctrl+x,
  Ctrl+v; EduSel/Vim: y copies the current selection, p/P insert the
  internal clipboard after/before, Space+p/Space+P insert the system
  clipboard after/before. Ordinary editing uses direct bindings, not the
  command palette.
- Copy/cut update the internal clipboard and attempt system clipboard
  publication; internal paste remains available without a display server
  or native clipboard service. A system paste never silently falls back
  to internal content. Ordinary deletion and replacement update only the
  internal clipboard. Undo/Redo does not modify clipboard history.
- Clipboard history: Space h in EduSel/Vim; Classic Ctrl+: then history,
  Enter (also :history in the modal palette). Search the bounded text
  preview or source; Up/Down, Tab/Shift+Tab and mouse select a result;
  Enter pastes the original text without changing either clipboard.
  Ctrl+p pins/unpins, Delete removes the selected entry, Ctrl+k clears
  unpinned history, Esc closes. Up to 100 entries and 64 MiB payloads,
  in memory across open documents/profiles; pinned entries remain until
  explicitly removed or restart. External content is observed on system paste and when opening history,
  not by polling the OS. An unchanged clipboard is not reimported after
  removal or clearing of entries. Adjacent single-character deletions in the same
  direction at one caret, within a two-second interval, are grouped in
  history in document order; the internal clipboard still holds the last
  individual deletion. Movement, selection or another operation starts a
  new history entry. Structured linewise/multi-range distribution and
  configurable persistence remain pending.


- F4 cycles Classic → EduSel → Vim → Classic without reopening documents.
- F1 opens one fixed-size, read-only searchable help list. F1 is its only
  keyboard entry point. Effective shortcuts and basic command references
  are grouped by their leading action word, without technical fallback
  duplicates. Search promotes shortcut matches and then description matches;
  unmatched entries stay visible below in their default order. Lowercase
  shortcut query letters accept both cases; uppercase prioritizes its own
  case, then the opposite case before longer shortcut prefixes and description hits. Description prefixes
  and word beginnings precede inside-word hits; goto also finds Go to,
  and :ope finds Open file actions and the palette reference; Insert line
  actions are separate. A lone colon also finds Ctrl+: references
  in Classic. If a suffix has no match, Help keeps the longest matching
  prefix (e.g. filr retains fil) and names it in the footer. Matching
  characters use muted yellow-green. Use arrows, PageUp/PageDown, Tab or
  the mouse wheel to navigate with a visible focused row; Backspace
  edits the query, Delete clears it, Esc/F1 closes. Enter does nothing.
  Ctrl shortcuts, F4 and colon are search input, never commands while Help
  is open. To execute :o, close Help and open the command palette first.
- The command palette (Ctrl+: in Classic, : in EduSel and Vim) searches and
  executes command names and their descriptions, not physical key bindings.
  It uses the same fixed columns, full-list live ranking, longest matching
  prefix and colors as F1. Commands stay on the left; descriptions stay on
  the right. All nonmatching commands remain below the matches, including
  on a typo. Tab/Shift+Tab and arrows focus rows without changing the query.
  Empty clipboard history still shows Empty; argument lists remain contextual.
  See COMMAND_CATALOG.md for the current executable commands and search groups.
  For example, w is the Save command; :w Enter is its modal invocation,
  documented in Help where appropriate. Ctrl+s is a separate direct binding
  for the same operation in Classic, not a second palette command.
- Holding Ctrl in Classic opens hints when the terminal supplies standalone
  modifier press/release events; Ctrl+g and Ctrl+k execute directly.
- Click a buffer name above the document to switch buffers.
- Classic: Ctrl+N/P; EduSel: g n / g p; Vim: :bn / :bp.
- Starting without filenames opens an empty window. Use the New or Open
  command to create or open a document; global Help and palette work immediately.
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
- Classic Ctrl+Shift+S opens the Save As path input. Ctrl+: opens the command
  palette. In modal profiles use `:` directly. F2 and F3 are unassigned
  by default. Help is informational; close it before opening the palette.
- Classic Ctrl+G, line number and Enter jumps to that line; entering a
  count and pressing Ctrl+G makes the same absolute jump (e.g. Ctrl+5,
  Ctrl+G). A counted relative jump without selection is still pending in
  Classic; Ctrl+Up/Down without a count jumps to document start/end.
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
  direct Go to line (Ctrl+g) and settings (set) use the same argument handling.
  The contextual path listing covers the current/explicit directory. In
  Open (`:o Tab` or `:o Enter`), at least 90 columns and 12 rows enable a
  right-hand read-only preview of the focused file (Tab/arrows). Space
  marking and Enter are unchanged. Preview reads up to 16 KiB asynchronously;
  it uses the matching open buffer revision when available. Narrow windows
  retain a single list. Recursive file lookup remains pending.
- Command palette starts empty and immediately promotes exact command names,
  name prefixes, and description matches without removing any row. Tab and
  arrows browse the complete command list; exact w/o followed by Tab still
  enters the associated path field. The bottom bar shows
  profile, separately colored modal state, abbreviated path, line and logical
  column position (column number in muted orange), local time (HH:MM) in the
  INSERT color, and right-aligned clickable F1 Help; byte offsets are not shown.
  The number gutter uses the ruler background; tabs start at half the gutter.
  q! discards the active buffer; qa! discards all and exits. Enter must
  explicitly execute an exact command or a focused row; a descriptive
  search first focuses a result and never executes an incomplete matching prefix.
- The palette follows the EduSel reference scope in all three profiles:
  file/buffer commands, clipboard history, settings and diagnostics. Ordinary
  editing and movement commands are no longer named palette commands.
  Some direct bindings remain pending; see COMMAND_CATALOG.md.
- Use `:set` (Classic: Ctrl+: then set) to see current settings and choose
  a setting and value with Tab/arrows and Enter. `:set hints off` /
  `:set hints on` control automatic prefix menus; `:set profile edusel`,
  `:set profile classic` and `:set profile vim` switch profiles.
  Use `:set numbers relative`, `:set numbers absolute` or `:set numbers off`.
  Relative is the default in all profiles; the cursor line has its actual
  number. The gutter has a four-digit minimum number field and reserved
  diagnostic space; it grows for large counts. Off removes the gutter, and
  status positions remain absolute. Diagnostic producers are not yet implemented.
  `:set wrap auto` (default) resolves wrapping for each file: Markdown and
  plain text use word wrap at 120 columns, source code and structured data
  remain unwrapped. Unknown/unnamed files also remain unwrapped. File names
  and extensions are recognized without scanning the document; successful
  Save As re-evaluates the policy. `:set wrap off`, `:set wrap word` and
  `:set wrap char` explicitly override automatic detection for all buffers.
  Continuations are not numbered; the status position and editing motions
  remain logical. Mouse scrolling is visual. During progressive opening
  wrap takes effect when the document is adopted. Set applies changes
  immediately and persists them. F4 still cycles profiles for the run only.

For Kitty, add these conditional mappings to `~/.config/kitty/kitty.conf`
to give Edutor the shifted shortcuts only while it is active:

```conf
map --when-focus-on var:edutor_active ctrl+shift+s
map --when-focus-on var:edutor_active ctrl+shift+n
```

Reload Kitty's configuration (e.g. `kill -SIGUSR1 "$KITTY_PID"` inside Kitty on Linux) or restart Kitty. Edutor sets the Kitty window
variable on entry and clears it on a normal exit. Requires a Kitty version
supporting conditional mappings. Edutor never changes your terminal config;
Use the palette shortcut (Ctrl+: in Classic or : in a modal profile), then `w filename`, Enter if the shifted shortcut is unavailable. If Classic Ctrl+: is not reported, configure its binding or use the GUI.
A terminal multiplexer or global OS shortcut may still consume events.

The profiles are not complete emulations. The released Vim subset includes
characterwise Visual mode and explicitly supported dd, dw (within the current
line) and cc operators. Unfinished Vim word-end/find variants, visual line mode,
generalized operators and the browsable :w Tab file picker are withheld.
The shared line commands already have common operation IDs. Full profile
parity, the interactive shortcut editor and additional keymap contexts,
the remaining picker features, structured clipboard payloads, extended search
options/scopes and Classic/Vim search bindings, expanded TOML settings,
syntax highlighting and LSP are pending.
`PROJECT_STATUS.md` records the tested scope and limitations.

## Configuration

On first launch Edutor creates a commented `config.toml`, next to
`keymaps.toml`, in `$XDG_CONFIG_HOME/edutor` (fallback `~/.config/edutor`)
or `%APPDATA%/edutor` on Windows. Uncomment or edit the assignments:

```toml
[editor]
profile = "edusel"
numbers = "relative"
wrap = "auto"
wrap_width = 0
ruler = "auto"

[hints]
enabled = true
```

Omitted assignments use built-in defaults (classic, relative, auto, width 0, ruler auto, theme edu_dark, true).
No active configuration is required. `:set wrap-width 83` sets the manual
wrapping limit to 83 display cells, excluding the gutter. Zero uses the
available window width; a narrower window always limits wrapping. In auto
mode the detected file type controls both mode and width: the stored manual
width is retained but ignored until word/char is explicitly selected.
A valid external file change reloads the full settings snapshot; invalid
changes keep the current settings and report an error. `:set` writes the selected setting, preserving other values and user
comments. Selecting a built-in default (for example `:set wrap auto`)
removes that active override and restores its commented example in the
standard TOML layout. Other assignments remain unchanged. External reloads
do not write the file. If saving fails, the
setting applies only to the current session and an error is displayed.
Existing section-based configuration files receive missing standard comments
and updated generated default descriptions on startup and on set, without
changing active values. Unusual inline/dotted table layouts are not reformatted.
The visual length guide is independent of wrapping: `:set ruler auto` uses
file-type defaults, `:set ruler off` disables it, and `:set ruler 79` sets
a global manual limit. The darker area begins after the configured display
column (per visual row when wrapped). It never modifies file contents.
Choose an original built-in appearance with `:set theme` then Enter.
Use Tab/Up/Down to preview the six themes in the whole editor; Enter commits
and writes the chosen name to configuration, Esc cancels the preview.
The same selection is available in Classic (Ctrl+:), EduSel and Vim, in
GUI and TUI. A direct command such as `:set theme edu_light` also works.
The default is Edu Dark; other names are `classic_dark`, `darcula_dark`,
`edu_light`, `classic_light` and `warm_light`. Custom theme files are
planned, not supported at this checkpoint.

During progressive file opening, a preview with no reliable cursor reference
uses known absolute numbers, or no numbers when coordinates are unknown.
If the file is not valid UTF-8, Edutor continues in a bounded read-only
preview instead of waiting for a document that cannot be prepared.
Navigate, scroll and select/copy within the loaded page; whole-file
selection, exact distant line jumps and editing are unavailable. A separate
background byte index restores true physical line numbers and the total
after a distant byte jump; the column counts displayed graphemes. Until
that index arrives, unavailable coordinates are labeled unknown. Invalid
bytes are displayed with replacement characters, not converted in the
source; clipped lines end with an ellipsis. Copy returns displayed text,
not the original bytes. Previously accepted edits, if any, can be
exported separately using recovery. Never save a mailbox in this mode.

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
F1 and prefix hints use the actual binding. The old binding is
removed, and a bad configuration keeps the last valid map (embedded defaults
on initial launch). Remove or comment an assignment to restore its default.
The configuration is re-read in the background approximately every 500 ms
plus I/O and UI scheduling time; the editor never rewrites an existing file.

This checkpoint supports configurable catalog operations in the normal
context of all three profiles; the same applicable Vim motion bindings are
used in Visual. Ordinary typing/navigation, Esc, the count grammar,
F1/F4, and the Vim operator grammar are protected. Other contexts and the
interactive :set shortcut editor remain pending. Only the listed
operations in the generated template are currently editable.

### Inserting a new line

- EduSel and Vim (Normal): `o` opens a line below, `O` above, and enters Insert.
- Classic: Ctrl+Enter / Ctrl+Shift+Enter (when reported by the frontend).
- Enter while typing uses the same indentation planner. Existing whitespace
  and newline convention are preserved; initial Python/TOML language fallback
  does not require LSP. Full configurable indentation remains pending.
