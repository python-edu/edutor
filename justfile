# Optional developer workflow; just >= 1.40.0.
set shell := ["sh", "-eu", "-c"]
set windows-shell := ["powershell.exe", "-NoProfile", "-Command"]

# List available commands without modifying the project.
default:
    @just --list

# Apply a downloaded patch on develop, then test and install.
patch file: _develop (_apply file)
    just test
    just install

# Update develop without merge commits, then test and install.
sync: _develop
    git pull --ff-only origin develop
    just test
    just install

# Test default TUI, frontend-independent core and combined GUI/TUI.
[linux]
test:
    cargo test --locked
    cargo test --locked --no-default-features --lib
    cargo test --locked --features gui
    sh tests/install_user.sh

[windows]
test:
    cargo test --locked; exit $LASTEXITCODE
    cargo test --locked --no-default-features --lib; exit $LASTEXITCODE
    cargo test --locked --features windows-desktop; exit $LASTEXITCODE

# Build and install the full native editor for the current user.
[linux]
install:
    cargo build --locked --release --features gui --target-dir target
    sh scripts/install-user.sh

[windows]
install:
    cargo build --locked --release --features windows-desktop --target-dir target; exit $LASTEXITCODE
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File ./scripts/install-user.ps1; exit $LASTEXITCODE

# Review and test first; stage tracked changes and commit explicitly staged new files.
commit message: _develop (_commit message)
    git push origin develop

# Promote the tested, version-bumped remote develop to main.
promote: _clean _develop
    git pull --ff-only origin develop
    just _require-origin develop
    git switch main
    git pull --ff-only origin main
    just _require-origin main
    git merge --ff-only develop
    just test
    git push origin main

# Build and upload only this platform's package from origin/main.
release: _clean
    git switch main
    git pull --ff-only origin main
    just _require-origin main
    just _package

# Finalize on debserver after both native packages have been uploaded.
publish:
    ssh -o BatchMode=yes mygit '~/.bin/publish-edutor'

_develop:
    git switch develop

[linux]
_clean:
    @status=$(git status --porcelain) && test -z "$status" || { echo 'Commit changes first.' >&2; exit 1; }

[windows]
_clean:
    @$status = git status --porcelain; if ($LASTEXITCODE -ne 0 -or $status) { throw 'Commit changes first.' }

# Compare with the actual remote ref (a fast-forward pull also allows local ahead).
[linux]
_require-origin $EDUTOR_BRANCH:
    @head=$(git rev-parse HEAD); remote=$(git ls-remote --exit-code origin "refs/heads/$EDUTOR_BRANCH"); test "$head" = "$(printf '%s\n' "$remote" | cut -f1)" || { echo 'HEAD must match origin.' >&2; exit 1; }

[windows]
_require-origin $EDUTOR_BRANCH:
    @$head = git rev-parse HEAD; if ($LASTEXITCODE -ne 0) { exit 1 }; $remote = @(git ls-remote --exit-code origin "refs/heads/$env:EDUTOR_BRANCH"); if ($LASTEXITCODE -ne 0 -or $remote.Count -ne 1 -or ($remote[0] -split '\s+')[0] -ne $head) { throw 'HEAD must match origin.' }

[linux]
_apply $EDUTOR_PATCH:
    git apply --check -- "$EDUTOR_PATCH"
    git apply -- "$EDUTOR_PATCH"

[windows]
_apply $EDUTOR_PATCH:
    git apply --check -- "$env:EDUTOR_PATCH"; exit $LASTEXITCODE
    git apply -- "$env:EDUTOR_PATCH"; exit $LASTEXITCODE

[linux]
_commit $EDUTOR_MESSAGE:
    git diff --check
    git add -u
    git diff --cached --check
    git commit -m "$EDUTOR_MESSAGE"

[windows]
_commit $EDUTOR_MESSAGE:
    git diff --check; exit $LASTEXITCODE
    git add -u; exit $LASTEXITCODE
    git diff --cached --check; exit $LASTEXITCODE
    @$file = [IO.Path]::GetTempFileName(); try { [IO.File]::WriteAllText($file, $env:EDUTOR_MESSAGE, ([System.Text.UTF8Encoding]::new($false))); git commit -F $file; exit $LASTEXITCODE } finally { Remove-Item -LiteralPath $file -Force }

[linux]
_package:
    sh release/package-linux.sh --upload

[windows]
_package:
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File ./release/package-windows.ps1 -Upload; exit $LASTEXITCODE
