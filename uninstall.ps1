#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\diskpeek"),
    [switch]$Yes
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $InstallDir)) {
    Write-Host "diskpeek is not installed at $InstallDir."
    return
}

if (-not $Yes) {
    $answer = Read-Host "Remove $InstallDir? [y/N]"
    if ($answer -notmatch '^(y|yes)$') {
        Write-Host "Cancelled."
        return
    }
}

Remove-Item -LiteralPath $InstallDir -Recurse -Force

$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($userPath) {
    $parts = @($userPath -split ';' | Where-Object { $_ -and ($_.TrimEnd('\') -ine $InstallDir.TrimEnd('\')) })
    [Environment]::SetEnvironmentVariable("Path", ($parts -join ';'), "User")
}

Write-Host "Removed diskpeek from $InstallDir."
Write-Host "Open a new terminal for the PATH change to take effect."
