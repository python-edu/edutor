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
| Set | `set` | configuration, hints, numbers, profile, wrap, wrap-width, ruler |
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
EduSel has counted line jumps and x/X line selections. After x/X, including
counts and repeats, gg extends the selected lines to the beginning of the
document and ge extends them to the end. Esc cancels the selection; counted gg
remains an absolute line jump. Missing access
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
It can also be opened from an ordinary editing session. Save As is available;
the included template is never a save target. A fresh copy uses the current
profile/map; existing copies are not silently rewritten. The tutorial pairs
effective shortcuts in a fixed left text column with instructions and practice
text in the right column, and includes only applicable profile-specific steps.
