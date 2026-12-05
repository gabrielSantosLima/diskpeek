#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$Version = "latest",
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\diskpeek"),
    [switch]$NoPath
)

$ErrorActionPreference = "Stop"
try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch { }

$repo = "gabrielSantosLima/diskpeek"
$arch = $env:PROCESSOR_ARCHITECTURE
switch ($arch) {
    "AMD64" { $target = "x86_64-pc-windows-msvc" }
    default { throw "Unsupported architecture '$arch'. Only x86_64 Windows is supported for now." }
}

$asset = "diskpeek-$target.zip"
$releasePath = if ($Version -eq "latest") { "latest/download" } else { "download/v$($Version.TrimStart('v'))" }
$base = "https://github.com/$repo/releases/$releasePath"
$zipUrl = "$base/$asset"
$shaUrl = "$zipUrl.sha256"

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("diskpeek-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $tmp -Force | Out-Null

try {
    Write-Host "diskpeek installer"
    Write-Host "  repository: $repo"
    Write-Host "  target:     $target"
    Write-Host "  source:     $zipUrl"

    $zipPath = Join-Path $tmp $asset
    Write-Host "Downloading..."
    Invoke-WebRequest -Uri $zipUrl -OutFile $zipPath -UseBasicParsing

    try {
        $shaText = (Invoke-WebRequest -Uri $shaUrl -UseBasicParsing).Content
        if ($shaText -is [byte[]]) { $shaText = [Text.Encoding]::ASCII.GetString($shaText) }
        $expected = ($shaText.Trim() -split '\s+')[0].ToLowerInvariant()
        $actual = (Get-FileHash -Algorithm SHA256 -Path $zipPath).Hash.ToLowerInvariant()
        if ($expected -ne $actual) {
            throw "Checksum mismatch: expected $expected, got $actual."
        }
        Write-Host "Checksum OK."
    } catch {
        if ($_.Exception.Message -like "Checksum mismatch*") { throw }
        Write-Warning "SHA256 file not available; skipping checksum verification."
    }

    if (Test-Path -LiteralPath $InstallDir) {
        Write-Host "Updating existing install at $InstallDir"
        Get-ChildItem -LiteralPath $InstallDir -Force | Remove-Item -Recurse -Force
    } else {
        New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    }

    Expand-Archive -Path $zipPath -DestinationPath $InstallDir -Force
    Write-Host "Installed to $InstallDir"

    $exe = Join-Path $InstallDir "diskpeek.exe"
    if (-not (Test-Path -LiteralPath $exe)) {
        throw "diskpeek.exe was not found after extraction."
    }

    if (-not $NoPath) {
        $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
        $parts = @()
        if ($userPath) { $parts = @($userPath -split ';' | Where-Object { $_ }) }
        $already = $parts | Where-Object { $_.TrimEnd('\') -ieq $InstallDir.TrimEnd('\') }
        if (-not $already) {
            $newPath = (@($parts) + $InstallDir) -join ';'
            [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
            Write-Host "Added $InstallDir to the user PATH. Open a new terminal to use it."
        } else {
            Write-Host "$InstallDir is already on the user PATH."
        }
        $env:Path = "$env:Path;$InstallDir"
    }

    try {
        $ver = & $exe --version 2>$null
        Write-Host "Installed: $ver"
    } catch {
        Write-Host "Installed diskpeek.exe at $exe"
    }

    Write-Host ""
    Write-Host "Done. Open a new terminal and run: diskpeek"
} finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
