# User-local Windows installer. Run again to update both entry points.
param([switch]$Binary, [switch]$Remove)
$ErrorActionPreference = 'Stop'
if (-not $env:LOCALAPPDATA) { throw 'LOCALAPPDATA is not defined.' }
if ($Binary -and $Remove) { throw 'Choose installation or removal.' }
$destination = Join-Path $env:LOCALAPPDATA 'Programs\Edutor'
$exe = Join-Path $destination 'edutor.exe'
$guiExe = Join-Path $destination 'edutor-gui.exe'
$executables = @($exe, $guiExe)
$marker = Join-Path $destination '.edutor-managed'
$programs = [Environment]::GetFolderPath('Programs')
if (-not $programs) { throw 'Cannot locate the user Start menu.' }
$shortcutPath = Join-Path $programs 'Edutor.lnk'
$shell = New-Object -ComObject WScript.Shell
function Test-OwnedShortcut {
    if (-not (Test-Path -LiteralPath $shortcutPath -PathType Leaf)) { return $false }
    # Accept the previous managed console target during upgrade as well.
    return ($executables -contains $shell.CreateShortcut($shortcutPath).TargetPath)
}
if ((Test-Path -LiteralPath $shortcutPath) -and -not (Test-OwnedShortcut)) {
    throw "Refusing to replace unrelated shortcut: $shortcutPath"
}
foreach ($path in @($destination, $exe, $guiExe, $marker, $shortcutPath)) {
    if ((Test-Path -LiteralPath $path) -and ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Refusing to modify a reparse point: $path"
    }
}
$managed = (Test-Path -LiteralPath $marker -PathType Leaf) -and ((Get-Content -LiteralPath $marker -Raw).Trim() -eq 'Edutor user installation')
foreach ($target in $executables) {
    if ((Test-Path -LiteralPath $target) -and -not $managed) {
        throw "Unmanaged Edutor executable already exists at $target. Review and move the old installation first."
    }
}
# Do not terminate an editor that may contain unsaved changes.
if (Get-Process edutor, edutor-gui -ErrorAction SilentlyContinue | Where-Object { $executables -contains $_.Path }) {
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
        foreach ($target in $executables) {
            if (Test-Path -LiteralPath $target -PathType Leaf) { Remove-Item -LiteralPath $target -Force }
        }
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
    $sourceDirectory = $PSScriptRoot
} else {
    $sourceDirectory = Join-Path $PSScriptRoot '..\target\release'
}
$files = @(foreach ($target in $executables) {
    $source = Join-Path $sourceDirectory (Split-Path -Leaf $target)
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "Release binary missing: $source" }
    $temp = Join-Path $destination ('.new-' + [Guid]::NewGuid().ToString('N') + '.exe')
    [PSCustomObject]@{ Source = $source; Target = $target; Temp = $temp; Backup = "$temp.bak" }
})

New-Item -ItemType Directory -Force $destination, $programs | Out-Null
Set-Content -LiteralPath $marker -Value 'Edutor user installation' -Encoding ascii
try {
    # Stage both before replacing either executable.
    foreach ($file in $files) {
        Copy-Item -LiteralPath $file.Source -Destination $file.Temp
    }
    foreach ($file in $files) {
        if (Test-Path -LiteralPath $file.Target -PathType Leaf) {
            [IO.File]::Replace($file.Temp, $file.Target, $file.Backup)
        } else {
            [IO.File]::Move($file.Temp, $file.Target)
        }
    }
    $shortcut = $shell.CreateShortcut($shortcutPath)
    $shortcut.TargetPath = $guiExe
    $shortcut.Arguments = '--gui'
    $shortcut.WorkingDirectory = $HOME
    $shortcut.Save()
    if (-not $pathHasEntry) {
        $newPath = if ($userPath) { "$destination;$userPath" } else { $destination }
        [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
    }
    foreach ($file in $files) {
        if (Test-Path -LiteralPath $file.Backup) { Remove-Item -LiteralPath $file.Backup -Force }
    }
} catch {
    foreach ($file in $files) {
        if (Test-Path -LiteralPath $file.Backup) {
            Write-Warning "Previous executable retained at $($file.Backup)"
        }
    }
    throw
} finally {
    foreach ($file in $files) {
        if (Test-Path -LiteralPath $file.Temp) { Remove-Item -LiteralPath $file.Temp -Force }
    }
}
Write-Host "Installed $exe"
Write-Host "Installed $guiExe"
Write-Host 'Start menu: Edutor (GUI). Open a new PowerShell and run edutor for TUI.'
Write-Host 'If an older edutor is found first, inspect Get-Command edutor -All.'
