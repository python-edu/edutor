# Build and testing

## Requirements

Rust and Cargo. Text storage and document modules remain independent of
third-party libraries. The terminal build includes these direct dependencies (see Cargo.toml and
Cargo.lock for the complete current set):

| Crate | Version | Purpose | License |
|---|---|---|---|
| unicode-segmentation | 1.14.0 | Grapheme navigation | MIT OR Apache-2.0 |
| unicode-width | 0.2.3 | Terminal cell widths | MIT OR Apache-2.0 |
| crossterm | 0.29.0 | Terminal events and operations | MIT |
| toml | 0.9.12 | Standard TOML keymap parsing | MIT OR Apache-2.0 |

The current build also uses chrono, toml_edit, optional arboard (enabled by
default), and libc on Unix. The Unix libc declaration matches the lockfile and the
nonblocking/no-follow preview open flags in src/app/preview.rs.

The TOML parser is used only in the interaction/configuration layer. Unicode crates do not bring normal dependencies of their own. Crossterm
has transitive and platform-specific dependencies (28 resolved third-party
packages for the earlier Linux target, including build-time dependencies). The Unix build enables
`use-dev-tty` because the default event source left some buffered input
unread during a 1,000-arrow PTY burst. The same test reaches exactly line
1,001 with the replacement backend. Include applicable licenses and notices
when distributing binaries; inspect `cargo tree --locked` for the target.

Download locked build dependencies once using `cargo fetch --locked`; cached
dependencies permit all subsequent checks and builds with `--offline`.

## Experimental desktop frontend

The optional `gui` feature adds three direct dependencies: winit 0.30.12
(native windows and input), softbuffer 0.4.8 (CPU drawing to a window) and
cosmic-text 0.14.2 (system font lookup, shaping and rasterization). All three
are MIT or Apache-2.0 licensed; review transitive licenses for distribution.
Both X11 and Wayland backends are enabled; direct KMS is disabled.
The GUI does not require GPU acceleration.

```bash
cargo build --release --features gui
cargo test --release --features gui
cargo test --no-default-features --lib
./target/release/edutor --gui
```

The first build resolves these new dependencies into Cargo.lock. It requires
network access and may take substantially longer than subsequent builds.
Retain the generated lockfile; after this first resolution use `--locked`
in reproducible builds. The minimum Rust version is set to the user's
verified stable compiler (1.91.1), but the new dependencies and GUI are not
yet verified on that version. Default builds enable the TUI and optional native text clipboard.
The experimental combined binary uses `--features gui` in addition to the
default TUI feature. A graphical session and a usable system monospace font
are required for GUI execution (not for automated tests). The full Windows
build uses `--features windows-desktop` (includes `gui`) to build both
`edutor.exe` and the GUI-subsystem `edutor-gui.exe` from shared entry logic.
The latter runs directly, not through a resident launcher.

## Native user installation

Linux: `just install` builds the combined editor and invokes
`sh scripts/install-user.sh`. Keep the existing checkout-linked ed
launcher; it now also creates the managed application menu entry
(`edutor.desktop`, explicit GUI mode). No unrelated links or menu
entries are overwritten. To remove the owned launcher and menu entry,
run `sh scripts/install-user.sh --remove`; source, configuration and
documents are retained. The isolated test uses a mock executable and
private HOME/XDG directories, covers spaces, safe install/update/remove,
desktop entry validation when available, and both installation modes:

```sh
sh tests/install_user.sh
```

Windows: `just install` builds both native entry points and calls
`scripts/install-user.ps1`. Its user-scoped destination is
`%LOCALAPPDATA%\Programs\Edutor`, containing `edutor.exe` for the console
and `edutor-gui.exe` for the Start menu without an extra console window.
The user PATH entry and Start menu shortcut are idempotent; the installer
migrates its previous shortcut target automatically. Close both GUI and TUI
before updating. The `just test` Windows combined feature pass asserts both
PE subsystem values; manually verify the new Start-menu GUI and console TUI.
A pre-existing unmanaged executable or unrelated shortcut is not overwritten; inspect older Cargo/manual installations before removing
anything. The installer does not terminate editor processes. Use a new
PowerShell to pick up user PATH changes and verify `Get-Command edutor -All`.
Windows native installer and process/PATH behavior require local validation.

## Development checks

```bash
cargo fmt --check
cargo check
cargo clippy --all-targets -- -D warnings
cargo test
cargo test --no-default-features --lib
cargo test every_advertised_binding_reaches_its_operation_without_collisions -- --nocapture
```

Default features are `tui` and `system-clipboard`. A terminal-independent library check is:

```bash
cargo check --locked --no-default-features --lib
cargo test --locked --no-default-features --lib
cargo tree --locked --no-default-features
```

The dependency tree must have no Crossterm or its terminal-only dependencies.
These checks do not replace tests of the default terminal binary.

## Developer workflow with Just

Just is optional developer tooling, not an application dependency. Use the
root `justfile` on Debian 13 (Just 1.40.0) and native x86-64 Windows
(PowerShell 5.1, Just 1.60.0). Run from the checkout. The workflow follows
the existing Selio conventions, not its application-specific feature variants.

| Recipe | Behavior |
|---|---|
| `just` | List commands |
| `just patch PATH` | Switch to develop, check and apply patch, test and install |
| `just test` | Locked default, core-only and combined GUI/TUI tests; Linux also runs the launcher test |
| `just install` | Combined native release build, user-local executable/launcher and GUI menu entry on both platforms |
| `just commit "Description"` | Switch to develop, check whitespace, stage tracked changes, commit and push origin/develop |
| `just sync` | Switch to develop, fast-forward pull, test and install |
| `just promote` | Clean checkout; update both branches from origin, require matching remote refs, fast-forward main to develop, test and push main |
| `just release` | Clean checkout; switch to main, fast-forward pull, test and build/upload the native package |
| `just publish` | Explicitly finalize both native packages on debserver and invoke the existing publisher |

Use `just --list` and `just --dry-run test` on each host before first use.
The usual Rust, formatting, Clippy, terminal PTY and performance checks
below remain available; the ordinary recipe does not run Clippy or benchmarks.
Linux test/build validation of the previous Just workflow passed; the
new native installers still require host acceptance, especially Windows.

Use patch paths relative to the repository root or absolute paths; quote
paths containing spaces. Keep downloaded patches outside the checkout.
Review `git status`, `git diff` and `git diff --cached`, and test before
committing. To protect large local test documents and timing logs,
`just commit` stages tracked modifications/deletions via `git add -u`.
Explicitly stage intended new files first using `git add -- PATH ...`;
the recipe commits the resulting index. It does not automatically add
untracked files. On first installation of this workflow, explicitly add
`justfile` and `release/`, along with any intentional new application
source (for example `src/app/text_search.rs`). For promote/release, keep
unrelated local test artifacts outside the checkout or add their exact
paths to the local `.git/info/exclude` (do not ignore new source files). A failure stops subsequent commands but does
not undo a patch, reset a branch or delete local changes. Keep separate
worktrees/checkouts if you need to stay on develop during packaging.
Promotion and release finish on main; the source commit must be pushed
before promotion, and the version (Cargo.toml and Cargo.lock) must be
bumped before preparing a new release. No force pushes are used.

For two-system development, keep a native checkout on develop on each
host, with origin pointing to mygit (the GitHub remote is a source-only
copy). Initial install: `just install`. For subsequent updates, close the
editor and run `just sync` from its checkout. No cross-compilation is
needed. The stable user launcher and menu entry are refreshed
automatically after a successful native build. No new release or
publication is needed to test the newest develop on both machines.
After committing on the development machine, explicitly mirror source
to GitHub with `git push github develop`; binary artifacts stay on mygit.

## Native binary release and publication

The release workflow targets one full GUI/TUI package per native x86-64
host, using default features plus `gui`. It reuses the existing
`mygit` SSH alias and debserver distribution at `software.lan`. It does
not manage the website, replace the existing `publish-release` or publish
to GitHub.

**One-time setup** (as mygit, no sudo): confirm that the actual Edutor bare
repository is `~/edutor/edutor.git` and that the `origin` remote on both
builders points to that repository. This location was confirmed during the user's debserver setup. Ensure the repository has commit/tag permissions and a Git
tagger identity, the SSH alias works without interactive prompts, and
`~/.bin/publish-release`, `generate-catalog`, `flock`, `tar`, `unzip`
and `sha256sum` are already available on debserver.

From the development checkout, create the release directory and install
the version-controlled, Edutor-specific finalizer as follows:

```sh
ssh -o BatchMode=yes mygit 'mkdir -p ~/edutor/releases ~/.bin'
scp -o BatchMode=yes release/publish.sh mygit:.bin/publish-edutor
ssh -o BatchMode=yes mygit 'chmod 700 ~/.bin/publish-edutor'
```

Repeat the finalizer copy after reviewing changes to that script. The
existing universal publisher is not copied or modified.

**Before packaging:** run the native GUI/TUI acceptance tests on both
hosts, confirm runtime requirements and applicable license terms/notices.
`THIRD_PARTY_NOTICES` records the locked Linux/Windows dependency sets
and collected license texts audited for 0.0.22 and retained for 0.0.23.
The 0.0.23 lockfile changes only the version of Edutor itself. Re-audit
the inventory if third-party dependency resolution or the release
feature set changes. No application LICENSE is selected yet.
The clipboard-win standard license text and nested Wayland protocol terms
are documented in the inventory; review protocol-specific notices, any
missing attributions, and the application license before public distribution.
The packagers include the notices; legal review is a manual release gate,
not automatically verified by the scripts.

```sh
# On development machine, after version bump and tests:
just commit "Prepare release"
just promote
# On each native builder independently (both must have the same main):
just release
# After both have succeeded, on either builder:
just publish
```

Linux builds for `x86_64-unknown-linux-gnu`; Windows builds for
`x86_64-pc-windows-msvc` using the MSVC Rust toolchain. Install the
corresponding Rust target and native build/runtime prerequisites first.
Linux binaries built on Debian 13 are not guaranteed compatible with
older glibc distributions. Local-only packaging without upload is
available via `sh release/package-linux.sh` or
`powershell.exe -NoProfile -File ./release/package-windows.ps1`
from a clean commit. Only the upload workflow runs the full Just test matrix.

Each builder produces an archive under `dist/vVERSION/` (ignored by Git).
In addition to the portable binary (both entry-point binaries on Windows),
README, RELEASE.txt and applicable license files, the native archive
contains the user installer copied from the repository. The finalizer also
checks that the correct installer and both Windows binaries are present.
Use the updated `release/publish.sh` for the Edutor-specific finalizer
before publishing; the debserver distribution service is unchanged. No Rust,
Git or Just is required for installing an extracted binary package. Review package integrity using SHA256SUMS before running
an installer from software.lan.

Linux, from the extracted archive:

```sh
sh INSTALL.sh
```

Windows PowerShell, from the extracted archive:

```powershell
powershell.exe -NoProfile -File ./INSTALL.ps1
```

If local execution policy blocks a reviewed, verified script, the same
invocation with `-ExecutionPolicy Bypass` applies only to that child
process. Do not change global execution policy. To update, repeat the
installer from the newer verified package. On Linux, remove the
checkout-linked ed launcher using its original
`sh scripts/install-user.sh --remove` before installing the binary
package; the latter creates the ed link to the installed edutor binary
in ~/.local/bin. Do not mix the two Linux installation modes. Removal
from binary package is `sh INSTALL.sh --remove` or
`powershell.exe -NoProfile -File ./INSTALL.ps1 -Remove`; removal leaves
configuration and documents alone. Final data-removing uninstall and
in-editor update command remain future work.

The server staging path is
`~/edutor/releases/.build-vVERSION-COMMIT/{linux,windows}/`.
Each builder uploads into a unique hidden directory, then exposes its
package atomically. An already uploaded platform is not overwritten.
If an upload was interrupted, incomplete hidden directories are not
published; inspect them as mygit before any manual cleanup.

The finalizer reads the version and commit from the server's main,
requires both packages with matching RELEASE.txt metadata, checks archive
integrity, computes SHA256SUMS, creates latest.toml, and validates or
creates the annotated Git tag vVERSION. It refuses to overwrite a
different existing release or move the version pointer backwards.
It moves the complete release to `~/edutor/releases/vVERSION/` and
updates the source latest.toml, then calls the existing
`~/.bin/publish-release edutor` to validate and publish to software.lan.
Staging is removed only after success; repeating `just publish` can
resume a failed HTTP publication of the same version/commit.

The final manifest contains the two archives:

```toml
[packages]
linux = "edutor-linux-x86_64.tar.gz"
windows = "edutor-windows-x86_64.zip"
```

Inspect the published manifest at `http://software.lan/edutor/latest.toml`
and verify checksums after download. SHA-256 integrity checking is not
authentication over HTTP; a signed release/update mechanism would be a
separate future task. GitHub Releases can later reuse the same version,
tag and checked packages, after license and compatibility review.

## Release build

```bash
cargo build --release
./target/release/edutor --version
```

Run the interactive editor in a terminal. Test at least two open files from
the start:

```bash
./target/release/edutor examples/editor-test.md examples/editor-test.py
```

The program also accepts one file or no files (empty document).
F4 cycles profiles; F1 opens centered help for the current profile.
Classic Ctrl+Q closes the current document, modal `:q` does the same;
closing the last exits. `:qa` (Classic Ctrl+: palette) quits all, with an
independent save/discard/cancel decision (s/d/c or Esc) for each dirty buffer.
The shared wq and wqa commands save before closing, retain buffers on errors,
and never ask for discard. Explicit q! / qa! discard changes and close/quit;
searching for an action does not execute it.
In Classic, Ctrl+S saves the current path and Ctrl+Shift+S opens Save As
(when reported by the terminal). The canonical palette shortcut is Ctrl+:
in Classic. F1 is the only Help entry point; it is read-only and cannot open the palette. F3 is not a default palette binding; deliberate user overrides are supported.
The palette supports `w filename`. The palette starts empty in every profile.
Space or Tab after an exact command accepting arguments switches to its
argument field; w Enter saves immediately. Tab/Shift+Tab cycle contiguous
command or argument search results; directory enumeration runs in a worker.
The contextual filesystem completion handles the current or explicitly
entered directory; the recursive file picker is pending. See README.md for
optional Kitty conditional mappings.
Existing targets require confirmation when
distinct from the current file. Normal save streams an immutable revision
to a private same-directory sibling, syncs file data and publishes it using
rename or a no-clobber hard link. A normal overwrite refuses a changed,
deleted, read-only, symlink or multiply linked target. New names require
hard-link support in the destination filesystem. No unsafe truncate-in-place
fallback. See ARCHITECTURE.md for metadata and concurrency limitations.

Clean documents reload external changes in the background. Dirty text and
deleted-file contents are retained. The metadata polling interval is 500 ms
plus filesystem and scheduler latency; opening/reload/save work is not
performed inside the terminal event handler. Recovery export still exists
for failed opening/deferred edit handoff.

Opening stores private disk snapshots in the user cache: Linux
`$XDG_CACHE_HOME/edutor` or `~/.cache/edutor`, macOS
`~/Library/Caches/Edutor`, Windows `%LOCALAPPDATA%/Edutor/cache`.
`EDUTOR_CACHE_DIR` can choose another directory, preferably on a disk with
sufficient free space. If no platform cache base is available the system
temporary directory is used. Normal exit cleans up private snapshots.

The checks and native Linux x86_64 release build were verified with Rust
1.100.1. Windows and macOS runtime behavior has not been tested.

## Interactive terminal test

```bash
python3 tests/terminal_smoke.py target/release/edutor
python3 tests/terminal_smoke.py target/release/edutor 30000000
```

The Python standard-library test drives an actual pseudo-terminal (PTY),
checks visible terminal output and RGB theme codes, grouped help/filter,
F4 switching, keyboard enhancement request/reset, Kitty-format press/release
and alternate shifted-key bytes, legacy keys, inert Ctrl commands in F1,
modifier hints and sorted continuations, numeric keypad events, cursor styles
and color/reset, count syntax and repeated line selection/deletion, identical
saved bytes across profiles, clean/dirty close, press/repeat safety and the
non-mutating key diagnostic, direct line deletion, absolute/relative counts,
Ctrl/Shift arrows and keypad, document/line navigation independent of Home/End,
Classic counted arrows and equivalent EduSel operations, empty palette input,
exact/prefix/substring filtering, cyclic completion, independent Help and palette access,
shared argument entry and path completion, explicit force close/quit,
right-aligned clickable help, actual ANSI caret coordinates instead of byte status,
repeated w/e/b and W/E/B with exact saved-byte comparisons and 10gg, real selected grapheme
endpoints and exact CRLF preservation, Kitty marker entry/exit,
two startup buffers, independent histories and dirty-buffer exit decisions,
ordinary save and Save As, terminal restoration, external changes, dirty
conflicts and overwrite confirmation including a changed confirmed target.
Normal interactive and large-file scenarios start with two buffers. The
empty-file and real Git/IPython invocation tests intentionally exercise the
single-document entry points.
Optional large-file tests check first viewport, the 1,000-arrow burst,
early edits, edits during background save, and full output byte equality. Large fixtures and cache are isolated in a temporary directory
under the working directory; `EDUTOR_TEST_DIR` can select an existing
disk-backed directory. Allow at least 9.6 GB free for 30 million rows (second save needs a temporary sibling),
plus build files. PTY timings include process startup for the first view
and polling; they are not physical screen refresh measurements. See
[examples/terminal_results_015.txt](examples/terminal_results_015.txt).

## Production text storage benchmark

The ordinary test suite uses small deterministic fixtures, Unicode, disk
snapshot lifetime and cancellation, and randomized edits. The separate
benchmark exercises the same public production text API with large files:

```bash
cargo run --release --example text_storage_benchmark -- 100000
cargo run --release --example text_storage_benchmark -- 1000000
cargo run --release --example text_storage_benchmark -- 10000000
cargo run --release --example text_storage_benchmark -- 30000000
```

The example creates a unique temporary working directory under the current
directory and removes it when finished. An optional second argument names a
different existing working directory. Allow at least 7.2 GB of free disk
space for the 30-million-row run, plus build files. A process killed before
cleanup can leave its benchmark directory; inspect it before removing it.
The benchmark verifies every output byte and cleanup of the private backing.
The raw observed measurements are in
[examples/text_storage_results.txt](examples/text_storage_results.txt).

## Document transaction benchmark

Use the same reproducible fixture generator and output oracle, but drive the
actual document transaction/history API instead of directly editing the buffer:

```bash
cargo run --release --example text_storage_benchmark -- --document 100000
cargo run --release --example text_storage_benchmark -- --document 1000000
cargo run --release --example text_storage_benchmark -- --document 30000000
```

This mode needs at least 10,000 rows for distinct selections. It commits 1,000
edits as one action, checks the complete original after Undo, and checks the
complete edited output after Redo. Reported Undo/Redo latency measures the
history operation only, not subsequent full-byte verification or rendering.
See [examples/document_results.txt](examples/document_results.txt).


## Shared command benchmark

```bash
cargo run --release --example text_storage_benchmark -- --commands 100000
cargo run --release --example text_storage_benchmark -- --commands 1000000
cargo run --release --example text_storage_benchmark -- --commands 30000000
```

This mode needs space for the source and private snapshot (at least 4.8 GB
for 30 million rows). After the snapshot is complete, it invokes 4,000 commands:
1,000 distributed line jumps, word selections, vertical motions and counted
horizontal motions of each kind; every resulting anchor and head is checked.
The benchmark does not include UI rendering or full-file edits. The measured
process RSS excludes the OS page cache. See
[examples/command_results.txt](examples/command_results.txt).


## Progressive opening and early editing benchmark

```bash
cargo run --release --example text_storage_benchmark -- --opening 100000
cargo run --release --example text_storage_benchmark -- --opening 1000000
cargo run --release --example text_storage_benchmark -- --opening 30000000
```

This mode needs at least 4.8 GB of free disk for 30 million rows. It measures
the initial verified raw viewport and capture/edit of two disjoint rows,
including an immediate jump to the middle of the file. It drives 120 relative
scroll requests paced at up to 120 Hz, 120 absolute jumps paced at up to
60 Hz, and a 1,000-scroll burst. Every frame anchor is checked. It checks
selection/viewport transfer, chronological Undo/Redo and the complete original
and edited byte streams against independent expected input, without a large
output file. `ready_observed_ms` is elapsed time until the benchmark obtains
the prepared snapshot after its scheduled inputs; it is not precisely timed
copy completion. Command/viewport timing includes polling but no terminal
rendering. See [examples/opening_results.txt](examples/opening_results.txt).

## Popup filtering latency

```bash
python3 tests/popup_latency.py target/release/edutor
```

With a second executable argument the same benchmark compares releases.
The fixture has 120 sample files plus two matching targets; 24 insertion/
deletion observations measure PTY input to receipt of the correct visible
results, including the absence of stale matches. No GUI paint time is measured.

The terminal suite also verifies semantic family ordering and real RGB spans
in all profiles, including selection, typing/backspace and path completion.


Keymap tests use a private temporary XDG configuration root; never run
integration tests against the user's active configuration. Tests include
both the default map and explicit remapping, including replacement,
collision rejection, live reload, count semantics and generated help.

## Native text clipboard

The `system-clipboard` feature adds the pinned, text-only arboard 3.6.1
adapter shared by TUI and GUI (image support disabled). X11, Win32, AppKit
and Wayland data-control are platform-specific paths; a compositor may
not support the needed Wayland protocol. Clipboard initialization is lazy,
on explicit user requests, and native OS reads/writes may block. The core
library uses an injected interface, tested with an in-memory implementation.
A build with `--no-default-features --features tui` omits arboard and still
supports the internal clipboard. Retain the updated Cargo.lock after
resolving native clipboard dependencies.

```bash
cargo build --release --features gui
cargo test --release --features gui
cargo test --no-default-features --lib
```

## Timing an actual file in the common application

Use the optional diagnostic timing flag, with stderr redirected (especially
for TUI):

```bash
EDUTOR_TIMING=1 ./target/release/edutor --gui large-test.txt 2> timing-gui.txt
EDUTOR_TIMING=1 ./target/release/edutor --tui large-test.txt 2> timing-tui.txt
```

Close the editor to obtain the per-buffer measurements. All times are in
milliseconds: `first_frame_ms` is the first nonempty frame constructed by
the common application, `ready_ms` is the observed stable document and
completion of deferred input, and `save_ms` is the most recent successful
save (including observation by the application). A dash is unavailable;
a raw non-UTF-8 preview never becomes an editable Ready document.
The measurements exclude GUI initialization before buffer creation and
physical presentation by the display. They are not frame-latency
measurements. Compare successive runs without forcibly dropping OS caches.


#### Built-in theme manual verification

After building both frontends, open a text file and invoke `:set theme`
(through Ctrl+: in Classic). Enter the value list, cycle with Tab or
arrows, verify the whole frame changes, then Esc and verify restoration.
Choose a light theme and Enter; restart both frontends and verify the
same theme is loaded from `[editor] theme` in config.toml. Check the
gutter, ruler, status, tabs, help, palette, Open preview and selections
in each theme. The theme tests are included in the normal cargo test run.
