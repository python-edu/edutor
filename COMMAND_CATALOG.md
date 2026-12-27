# Command palette: EduSel reference scope

The executable palette and F1 have distinct roles. F1 is the read-only
reference of the effective profile's shortcuts and selected basic named
commands. The palette lists named operations, not keystrokes: w saves in
the palette, while F1 displays :w in EduSel/Vim or Ctrl+s in Classic.
Both routes invoke the same Save operation.

EduSel is the reference profile for this review. All three profiles
initially share the reduced palette defined in src/interaction/palette.rs
(15 names, 16 usage rows, counting the two forms of w). Later, adapt Classic
and Vim with the same operation IDs, and review profile-specific command
availability only where necessary. Do not retain ordinary editing names
merely because a direct binding is still missing.

## Current command groups

The first four groups are Open, Save, Close and Quit. Remaining groups
are ordered by leading action word. Secondary descriptions are searchable
without creating duplicate rows.

| Leading word | Syntax inside palette | Secondary search terms |
| --- | --- | --- |
| Open | `o <path>`, `new` | file, new |
| Save | `w`, `w <path>`, `wq`, `wqa` | file, filename, close, quit |
| Close | `q`, `q!` | file, discard, changes |
| Quit | `qa`, `qa!` | editor, discard, changes |
| Clipboard | `history` | history, clipboard |
| Inspect | `keys` | terminal, key, events |
| Practice | `tutorial` | tutorial, editing |
| Set | `set` | configuration, hints, numbers, profile, wrap, wrap-width, ruler, theme, scrolloff |
| Switch | `bn`, `bp` | buffer, next, previous |

Existing aliases (e, enew, bd, bnext, bprevious, clipboard-history)
are unchanged; no new aliases are added. wq and wqa have secondary
Close descriptions without additional rows.

## Settings

One command, set, opens a contextual list of implemented settings, their
current values and descriptions. Choose a setting with Tab/arrows and Enter;
choose a value and Enter to apply. A known setting name followed by Space or
Tab reaches its value list. Direct complete invocations are also supported:

| Setting | Valid values |
| --- | --- |
| hints | on, off |
| profile | classic, edusel, vim |
| numbers | relative, absolute, off |
| wrap | auto, off, word, char |
| wrap-width | 0–10000 manual display cells (0 = window; ignored in auto) |
| ruler | auto, off, 0–10000 display cells (0 = off) |
| scrolloff | 0–10000 visual rows, center, lower-third (default) |

For example, type set hints off or set profile edusel and press Enter.
Picker and direct changes apply immediately and persist the selected
setting in config.toml. Valid external changes reload automatically.
On a write failure the session change remains available with a warning. F4 continues to cycle the active profile. Standalone hints and profile
commands are removed. Planned configuration settings belong under set.

## Editing and binding review

The following former public command names are removed, not hidden aliases:
copy, cut, delete-lines, select-lines, first-nonblank, goto, line-above,
line-below, move-up, move-down, paste-internal, paste-internal-after,
paste-internal-before, paste-system, paste-system-after, paste-system-before.

The shared editing operations and existing direct bindings remain. In
particular, Classic Ctrl+g opens a shared numeric argument field, and
EduSel has counted line jumps and x/X line selections. In Normal mode,
h/l move and select graphemes within one physical line; a repeated movement
in the same direction extends the selection, and a reversal begins a new
selection at the active character. A count moves by N positions including
both the starting and destination characters in the selection. Arrows and
j/k only move. v selects one grapheme forward; vv/vvv extend one
grapheme at a time, and Nv selects or adds N. gb returns to the preceding jump position without selection,
including the original column and visible screen row where possible.
Repeated gb walks back through up to five document-local origins of mouse clicks,
drag selections, wheel-scroll gestures and gg/ge,
Ngg and counted j/k; gf walks forward through the visited positions. A new
jump discards the forward path. Both are separate from Undo.
mi/ma followed by w/W or a delimiter select the inside/whole text object.
For a word, ma includes nearby horizontal whitespace; delimiters include
(), [], {}, <>, double/single quotes and backticks. Both opening and closing
bracket keys are accepted.
gg/ge select complete lines through the start/end of the
document, including the current line even without x/X; an existing whole-line
selection is extended. Esc clears the selection without returning the cursor
to the origin, and counted gg remains pure absolute line navigation. Missing access
routes, such as Classic counted relative movement, Vim whole-line
selection (V), modal cut to both clipboards, and any unbound clipboard
replacement variants, are deliberate temporary gaps pending binding review.
Clipboard history is retained as a picker, not an ordinary editing command.

## Search and interaction checks

- Empty input: all 16 rows; search always retains the full command list.
- w or save: four Save rows first. close: q, q!, wq, wqa first.
- file: eight strong file results, then the incidental substring in profile
  in the set description. open: open file/new file.
- clipboard: history. profile/hints: set. buffer: bn/bp.
- filr retains fil matches but the actual input stays editable.
- Unknown input never implicitly executes; first Enter on a complete
  nonexact descriptive match focuses a result.
- Tab/arrows: visible focused row, fixed columns, no overwriting the command
  query. Exact w Enter, w Tab and o Tab retain their existing semantics.
- F1 always remains informational and never executes.

## Functional test stages

1. EduSel: file/buffer lifecycle, single/multiple open, save, Save As,
   switched buffers, close/quit, save-and-close/save-and-quit.
2. EduSel: settings, history, diagnostics and the read-only F1 search.
3. EduSel: review editing shortcuts, counts, Undo, selection and clipboard
   behavior. Assign missing direct bindings only after a deliberate review.
4. Adapt Classic, then Vim. Revisit palette availability where equivalent
   keyboard access cannot reasonably be provided. Use the same operation and
   settings implementations in both frontends.

### EduSel document search checkpoint

| Shortcut | Operation |
|---|---|
| / | Search active document or original selection |
| n / N | Select next / previous match, cycling |
| s | Select all complete matches, or prompt for a search |
| c | Change the selected matches using ordinary editing |
| u | Undo the grouped change |

Search input: Enter accepts, Esc cancels, arrows edit/browse history.
The palette remains separate; F1 lists the actual registered shortcuts.

### Start screen and tutorial

The zero-document window offers Open file, New file, Tutorial, Help and
Change profile. It shows the effective bindings, including the configured
palette shortcut (Classic defaults to Ctrl+:; EduSel and Vim default to :).
Tab/Shift+Tab and Up/Down move focus; Enter or a mouse click runs the action.
Open file reuses the ordinary path picker; F1 remains read-only. The tutorial
command creates a new editable, initially clean buffer with no backing path.
It can also be opened from an ordinary editing session. Save and Save As
are unavailable for tutorial buffers; close/quit discard their changes
without a prompt, and wqa skips them. File exercises create ordinary files
and teach the direct EduSel gn/gp keys before closing a document.
Use a palette command in the lessons only if there is no direct shortcut.
Every fresh copy opens the plain source text at the beginning of the document. Its introduction
and five grouped chapters teach EduSel Normal mode: movement and selection,
editing, scoped search/replace, multiline editing, and finally document
switching, saving, opening, closing and exiting.
The exercises also cover counted word/WORD motions, replacement of each
selected character, mixed commented/uncommented blocks and opening a saved
practice file from a Linux or Windows console. TUTORIAL_STATUS.md compares
the Helix lessons with the implemented EduSel commands and tracks the
remaining work independently of the tutorial text.
The remaining Helix reference keeps only topics or aspects not yet
taught in the EduSel lessons, with original lesson numbers. Covered
material, recaps and named registers are removed; the remaining
commands are not necessarily supported or planned for Edutor.
Three separate profile-specific tutorials are planned, with EduSel as the
reference. Do not mix other profiles' keys into its lessons. The current
loader still opens the EduSel resource in every profile until the other
two resources are ready. Further revisions are manual.

### Modal append and character replacement

In EduSel, `a` with no selection moves after the occupied grapheme before
entering Insert mode; it never crosses a line separator. `i` enters Insert
before it. In EduSel and Vim, `r` waits for one printable character, including
`:`, space and digits, rather than dispatching another command. Esc cancels
the pending replacement. A count replaces that many characters on the same
line if they fit; a selected range replaces each grapheme and preserves line
breaks. The whole replacement is one Undo step, leaving Normal mode active.

### Absolute line ranges and comments

EduSel `N,Mx` selects physical lines including both endpoints, in either
direction (e.g. `30,10x` leaves the active end on line 10).
`Space c` in EduSel and Vim toggles line comments on all affected lines;
with a caret it acts on the current line. The file type supplies the marker
(e.g. # for Python, // for Rust). Blank lines are skipped, one Undo restores
the entire edit, and unsupported line-comment syntax is reported without
changing the file. No extra palette command is added.

In EduSel Normal, Undo and Redo (u/U) automatically return to the primary
cursor when history restores multiple selections, including selected text.
A subsequent movement or counted line selection starts at this cursor without
Escape. A single restored text selection retains its direction and range.
