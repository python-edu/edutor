# User-local Windows installer. Run again to update the same executable.
param([switch]$Binary, [switch]$Remove)
$ErrorActionPreference = 'Stop'
if (-not $env:LOCALAPPDATA) { throw 'LOCALAPPDATA is not defined.' }
if ($Binary -and $Remove) { throw 'Choose installation or removal.' }
$destination = Join-Path $env:LOCALAPPDATA 'Programs\Edutor'
$exe = Join-Path $destination 'edutor.exe'
$marker = Join-Path $destination '.edutor-managed'
$programs = [Environment]::GetFolderPath('Programs')
if (-not $programs) { throw 'Cannot locate the user Start menu.' }
$shortcutPath = Join-Path $programs 'Edutor.lnk'
$shell = New-Object -ComObject WScript.Shell
function Test-OwnedShortcut {
    if (-not (Test-Path -LiteralPath $shortcutPath -PathType Leaf)) { return $false }
    return ($shell.CreateShortcut($shortcutPath).TargetPath -ieq $exe)
}
if ((Test-Path -LiteralPath $shortcutPath) -and -not (Test-OwnedShortcut)) {
    throw "Refusing to replace unrelated shortcut: $shortcutPath"
}
foreach ($path in @($destination, $exe, $marker, $shortcutPath)) {
    if ((Test-Path -LiteralPath $path) -and ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Refusing to modify a reparse point: $path"
    }
}
$managed = (Test-Path -LiteralPath $marker -PathType Leaf) -and ((Get-Content -LiteralPath $marker -Raw).Trim() -eq 'Edutor user installation')
if ((Test-Path -LiteralPath $exe) -and -not $managed) {
    throw "Unmanaged Edutor executable already exists at $exe. Review and move the old installation first."
}
# Do not terminate an editor that may contain unsaved changes.
if (Get-Process edutor -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq $exe }) {
    throw 'Close the installed Edutor before installing, updating or removing it.'
}

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$entries = @(([string]$userPath) -split ';')
function Test-InstallPath([string]$entry) {
    return ([Environment]::ExpandEnvironmentVariables($entry.Trim().Trim('"')).TrimEnd('\') -ieq $destination.TrimEnd('\'))
}
$pathHasEntry = @($entries | Where-Object { Test-InstallPath $_ }).Count -gt 0

if ($Remove) {
    if (-not $managed) { Write-Host 'No managed Edutor installation found.'; return }
    if (Test-OwnedShortcut) { Remove-Item -LiteralPath $shortcutPath -Force }
    if ($managed) {
        if (Test-Path -LiteralPath $exe -PathType Leaf) { Remove-Item -LiteralPath $exe -Force }
        Remove-Item -LiteralPath $marker -Force
        # Do not recurse into the user's data or unrelated files.
        if (-not (Get-ChildItem -LiteralPath $destination -Force)) { Remove-Item -LiteralPath $destination }
    }
    if ($pathHasEntry) {
        $newPath = ($entries | Where-Object { -not (Test-InstallPath $_) }) -join ';'
        [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
    }
    Write-Host 'Removed Edutor installation and menu entry. Configuration retained.'
    return
}

if ($Binary -or (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'RELEASE.txt'))) {
    $source = Join-Path $PSScriptRoot 'edutor.exe'
} else {
    $source = Join-Path $PSScriptRoot '..\target\release\edutor.exe'
}
if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "Release binary missing: $source" }

New-Item -ItemType Directory -Force $destination, $programs | Out-Null
Set-Content -LiteralPath $marker -Value 'Edutor user installation' -Encoding ascii
$temp = Join-Path $destination ('.new-' + [Guid]::NewGuid().ToString('N') + '.exe')
$backup = "$temp.bak"
try {
    Copy-Item -LiteralPath $source -Destination $temp
    if (Test-Path -LiteralPath $exe -PathType Leaf) {
        [IO.File]::Replace($temp, $exe, $backup)
    } else {
        [IO.File]::Move($temp, $exe)
    }
    $shortcut = $shell.CreateShortcut($shortcutPath)
    $shortcut.TargetPath = $exe
    $shortcut.Arguments = '--gui'
    $shortcut.WorkingDirectory = $HOME
    $shortcut.Save()
    if (-not $pathHasEntry) {
        $newPath = if ($userPath) { "$destination;$userPath" } else { $destination }
        [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
    }
    if (Test-Path -LiteralPath $backup) { Remove-Item -LiteralPath $backup -Force }
} catch {
    if (Test-Path -LiteralPath $backup) {
        Write-Warning "Previous executable retained at $backup"
    }
    throw
} finally {
    if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Force }
}
Write-Host "Installed $exe"
Write-Host 'Start menu: Edutor (GUI). Open a new PowerShell and run edutor for TUI.'
Write-Host 'If an older edutor is found first, inspect Get-Command edutor -All.'
