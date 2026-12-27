# Build the native combined GUI/TUI Windows package from a clean commit.
param([switch]$Upload)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
$stage = $null
$temporaryArchive = $null
try {
    if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { throw 'Use native x86-64 Windows PowerShell.' }
    $status = git status --porcelain
    if ($LASTEXITCODE -ne 0 -or $status) { throw 'Commit changes before packaging.' }
    $match = @(Select-String -Path Cargo.toml -Pattern '^version = "([0-9][0-9.]*)"$')
    if ($match.Count -ne 1) { throw 'Cannot determine version.' }
    $version = $match[0].Matches[0].Groups[1].Value
    if ($version -notmatch '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$') { throw 'Invalid version.' }
    $commit = git rev-parse HEAD
    if ($LASTEXITCODE -ne 0) { throw 'Cannot determine commit.' }
    function Assert-RemoteMain {
        $remoteMain = @(git ls-remote --exit-code origin refs/heads/main)
        if ($LASTEXITCODE -ne 0 -or $remoteMain.Count -ne 1 -or ($remoteMain[0] -split '\s+')[0] -ne $commit) {
            throw 'HEAD must match origin main before uploading.'
        }
    }
    if ($Upload) {
        Assert-RemoteMain
        just test
        if ($LASTEXITCODE -ne 0) { throw 'Tests failed.' }
    }
    $out = Join-Path (Get-Location).Path "dist\v$version"
    New-Item -ItemType Directory -Force $out | Out-Null
    $stage = Join-Path $out ('.package-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory $stage | Out-Null
    cargo build --locked --release --features windows-desktop --target-dir target/package --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw 'Edutor build failed.' }
    Copy-Item 'target\package\x86_64-pc-windows-msvc\release\edutor.exe' $stage
    Copy-Item 'target\package\x86_64-pc-windows-msvc\release\edutor-gui.exe' $stage
    Copy-Item README.md $stage
    Copy-Item scripts/install-user.ps1 (Join-Path $stage 'INSTALL.ps1')
    foreach ($file in @('LICENSE', 'LICENSE.txt', 'THIRD_PARTY_NOTICES', 'THIRD_PARTY_NOTICES.txt')) {
        if (Test-Path -LiteralPath $file -PathType Leaf) { Copy-Item -LiteralPath $file -Destination $stage }
    }
    # Include the corresponding source and license of the embedded tutorial.
    $tutorialSource = Join-Path $stage 'tutorial-source'
    New-Item -ItemType Directory $tutorialSource | Out-Null
    Copy-Item -LiteralPath @('runtime\tutorial\tutorial.txt', 'runtime\tutorial\LICENSE', 'runtime\tutorial\UPSTREAM.txt') -Destination $tutorialSource
    @("version=$version", "commit=$commit", 'platform=windows-x86_64') |
        Set-Content -Encoding ascii (Join-Path $stage 'RELEASE.txt')
    $name = 'edutor-windows-x86_64.zip'
    $archive = Join-Path $out $name
    $temporaryArchive = "$stage.zip"
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $temporaryArchive
    Move-Item -Force -LiteralPath $temporaryArchive -Destination $archive
    Write-Host $archive

    if ($Upload) {
        $status = git status --porcelain
        if ($LASTEXITCODE -ne 0 -or $status) { throw 'Checkout changed during packaging.' }
        $head = git rev-parse HEAD
        if ($LASTEXITCODE -ne 0 -or $head -ne $commit) { throw 'Checkout changed during packaging.' }
        Assert-RemoteMain
        $remote = ".build-v$version-$commit"
        $incoming = ssh -o BatchMode=yes mygit "set -eu; cd ~/edutor/releases; mkdir -p '$remote'; mktemp -d '$remote/.windows.XXXXXX'"
        if ($LASTEXITCODE -ne 0 -or -not $incoming -or $incoming -notmatch ('^' + [regex]::Escape($remote) + '/\.windows\.[a-zA-Z0-9]+$')) {
            throw 'Could not reserve remote staging directory.'
        }
        scp -o BatchMode=yes (Join-Path "dist\v$version" $name) "mygit:edutor/releases/$incoming/"
        if ($LASTEXITCODE -ne 0) { throw 'Upload failed.' }
        ssh -o BatchMode=yes mygit "set -eu; cd ~/edutor/releases; test ! -e '$remote/windows'; test ! -L '$remote/windows'; mv -Tn '$incoming' '$remote/windows'; test ! -e '$incoming'"
        if ($LASTEXITCODE -ne 0) { throw 'Remote staging failed (possibly already uploaded).' }
        Write-Host "Windows package ready on mygit: $remote/windows"
    }
} finally {
    if ($temporaryArchive -and (Test-Path -LiteralPath $temporaryArchive)) { Remove-Item -LiteralPath $temporaryArchive -Force }
    if ($stage -and (Test-Path -LiteralPath $stage)) { Remove-Item -LiteralPath $stage -Recurse -Force }
    Pop-Location
}
