<#
.SYNOPSIS
Benchmark diskpeek against the native PowerShell baseline on Windows.

Runs one warmup per tool and then N measured iterations per command, always
rotating the tool order, and writes a JSON file consumed by
scripts/bench/chart.mjs.

-Tools selects what to measure:
  all       diskpeek + serial baseline + parallel baseline (default)
  serial    diskpeek + serial baseline
  parallel  parallel baseline only, merged into the existing JSON

Example:
  powershell -File scripts/bench/run-windows.ps1
  powershell -File scripts/bench/run-windows.ps1 -Root C:\Users\me\projects -Tools parallel
#>
[CmdletBinding()]
param(
    [string]$Root = "C:\Users\limag\projects",
    [string]$Binary = "",
    [int]$Runs = 5,
    [int]$Warmup = 1,
    [int]$BigMinMB = 500,
    [int]$DirsMinMB = 300,
    [string]$Names = "node_modules,venv,.venv",
    [string]$Out = "",
    [string]$WizTree = $env:WIZTREE,
    [ValidateSet("all", "serial", "parallel", "extra")][string]$Tools = "all"
)

$ErrorActionPreference = "Stop"

if (-not $Binary) {
    $Binary = Join-Path $PSScriptRoot "..\..\target\release\diskpeek.exe"
}
if (-not $Out) {
    $Out = Join-Path $PSScriptRoot "..\..\docs\benchmarks\results-windows.json"
}
if (-not (Test-Path -LiteralPath $Binary)) {
    throw "diskpeek binary not found at $Binary. Build it first: cargo build --release"
}
if ($Tools -eq "extra") {
    if (-not $WizTree) {
        throw "Set WIZTREE to wiztree64.exe (portable WizTree) to measure the extra tools."
    }
    if (-not (Test-Path -LiteralPath $WizTree)) {
        throw "WizTree not found at $WizTree"
    }
    $script:WizTree = (Resolve-Path -LiteralPath $WizTree).Path
}

$script:Binary = (Resolve-Path -LiteralPath $Binary).Path
$resolvedRoot = (Resolve-Path -LiteralPath $Root).Path
$script:IsAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator
)

$toolDefs = @()
switch ($Tools) {
    "all" {
        $toolDefs = @(
            @{ Name = "diskpeek"; Kind = "diskpeek" }
            @{ Name = "baseline"; Kind = "baseline"; Mode = "serial" }
            @{ Name = "baseline_parallel"; Kind = "baseline"; Mode = "parallel" }
        )
    }
    "serial" {
        $toolDefs = @(
            @{ Name = "diskpeek"; Kind = "diskpeek" }
            @{ Name = "baseline"; Kind = "baseline"; Mode = "serial" }
        )
    }
    "parallel" {
        $toolDefs = @(
            @{ Name = "baseline_parallel"; Kind = "baseline"; Mode = "parallel" }
        )
    }
    "extra" {
        $toolDefs = @(
            @{ Name = "wiztree"; Kind = "external"; Admin = $false }
        )
        if ($script:IsAdmin) {
            $toolDefs += @{ Name = "wiztree_admin"; Kind = "external"; Admin = $true }
        } else {
            Write-Warning "Not elevated: WizTree MFT (admin) will be skipped."
        }
    }
}

function Get-Field {
    param([string]$Text, [string]$Label)

    if ($Text -match ("(?m)^" + [regex]::Escape($Label) + "\s*:\s*([\d,]+)")) {
        return [long]($Matches[1] -replace ',', '')
    }
    return [long]0
}

function Get-Bytes {
    param([string]$Text)

    if ($Text -match '\((\d+) bytes\)') {
        return [long]$Matches[1]
    }
    return [long]0
}

function Invoke-Diskpeek {
    param([string[]]$Arguments)

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $text = (& $script:Binary @Arguments 2>&1 | Out-String)
    $sw.Stop()

    if ($LASTEXITCODE -ne 0) {
        throw "diskpeek exited with $LASTEXITCODE`: $text"
    }

    [pscustomobject]@{ Ms = $sw.Elapsed.TotalMilliseconds; Text = $text }
}

function Invoke-Baseline {
    param([string]$Name, [double]$MinMB, [string]$Mode)

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $json = & (Join-Path $PSScriptRoot "baseline-windows.ps1") `
        -Command $Name -Root $resolvedRoot -MinMB $MinMB -Names $Names -Mode $Mode
    $sw.Stop()

    [pscustomobject]@{ Ms = $sw.Elapsed.TotalMilliseconds; Result = ($json | ConvertFrom-Json) }
}

function Invoke-WizTree {
    param([string]$Path, [bool]$Admin)

    $csv = Join-Path ([System.IO.Path]::GetTempPath()) ("wiztree-bench-" + [guid]::NewGuid().ToString("N") + ".csv")
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $adminArg = if ($Admin) { "/admin=1" } else { "/admin=0" }
    $proc = Start-Process -FilePath $script:WizTree `
        -ArgumentList @("`"$Path`"", "/export=`"$csv`"", $adminArg, "/exportdrivecapacity=0") `
        -Wait -PassThru -WindowStyle Hidden
    $sw.Stop()

    try {
        if ($proc.ExitCode -ne 0) {
            throw "WizTree exited with $($proc.ExitCode)"
        }
        # First line is the donation banner, second the header, third the root row.
        $lines = Get-Content -LiteralPath $csv -TotalCount 3
        $row = @($lines[1..2] | ConvertFrom-Csv)[0]
        $props = @($row.PSObject.Properties)
        $result = [ordered]@{
            bytes   = [long]$props[1].Value
            files   = [long]$props[5].Value
            folders = [long]$props[6].Value
        }
    } finally {
        Remove-Item -LiteralPath $csv -Force -ErrorAction SilentlyContinue
    }

    [pscustomobject]@{ Ms = $sw.Elapsed.TotalMilliseconds; Result = $result }
}

function Read-DiskpeekResult {
    param([string]$Name, [string]$Text)

    if ($Name -eq "scan") {
        return [ordered]@{
            bytes   = Get-Bytes $Text
            files   = Get-Field $Text "Files"
            folders = Get-Field $Text "Folders"
            errors  = Get-Field $Text "Errors"
        }
    }

    return [ordered]@{
        matches = Get-Field $Text "Matches"
        errors  = Get-Field $Text "Errors"
    }
}

$specs = @(
    @{ Name = "scan"; Args = @("scan", $resolvedRoot, "--top", "0"); MinMB = 0 }
    @{ Name = "big"; Args = @("big", $resolvedRoot, "--min", "$($BigMinMB)MB", "--top", "0"); MinMB = $BigMinMB }
    @{ Name = "dirs"; Args = @("dirs", $resolvedRoot, "--names", $Names, "--min", "$($DirsMinMB)MB"); MinMB = $DirsMinMB }
)

$argumentsFor = [ordered]@{
    scan = "scan $resolvedRoot --top 0"
    big = "big $resolvedRoot --min $($BigMinMB)MB --top 0"
    dirs = "dirs $resolvedRoot --names $Names --min $($DirsMinMB)MB"
}

$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name).Trim()
$os = (Get-CimInstance Win32_OperatingSystem | Select-Object -First 1 -ExpandProperty Caption).Trim()
$cores = [Environment]::ProcessorCount

Write-Host "diskpeek: $(& $script:Binary --version)"
Write-Host "root:     $resolvedRoot"
Write-Host "tools:    $(($toolDefs | ForEach-Object { $_.Name }) -join ', ')"
Write-Host "host:     $cpu ($cores logical cores)"
Write-Host "protocol: $Warmup warmup + $Runs runs per tool"
Write-Host ""

$dataset = $null
$measurements = [ordered]@{}

foreach ($spec in $specs) {
    $name = $spec.Name
    if ($Tools -eq "extra" -and $name -ne "scan") {
        continue
    }
    Write-Host "[$name] warmup"

    foreach ($tool in $toolDefs) {
        if ($tool.Kind -eq "diskpeek") {
            $warm = Invoke-Diskpeek -Arguments $spec.Args
            if ($name -eq "scan") {
                $dataset = Read-DiskpeekResult -Name $name -Text $warm.Text
            }
        } elseif ($tool.Kind -eq "external") {
            Invoke-WizTree -Path $resolvedRoot -Admin $tool.Admin | Out-Null
        } else {
            Invoke-Baseline -Name $name -MinMB $spec.MinMB -Mode $tool.Mode | Out-Null
        }
    }

    $samples = @{}
    $results = @{}
    foreach ($tool in $toolDefs) {
        $samples[$tool.Name] = @()
        $results[$tool.Name] = $null
    }

    for ($i = 0; $i -lt $Runs; $i++) {
        $line = ""
        for ($k = 0; $k -lt $toolDefs.Count; $k++) {
            $tool = $toolDefs[($i + $k) % $toolDefs.Count]
            if ($tool.Kind -eq "diskpeek") {
                $run = Invoke-Diskpeek -Arguments $spec.Args
                $result = Read-DiskpeekResult -Name $name -Text $run.Text
            } elseif ($tool.Kind -eq "external") {
                $run = Invoke-WizTree -Path $resolvedRoot -Admin $tool.Admin
                $result = $run.Result
            } else {
                $run = Invoke-Baseline -Name $name -MinMB $spec.MinMB -Mode $tool.Mode
                $result = $run.Result
            }
            $samples[$tool.Name] += [math]::Round($run.Ms, 1)
            $results[$tool.Name] = $result
            $line += (" | {0} {1:N1} ms" -f $tool.Name, $run.Ms)
        }
        Write-Host ("  run {0}/{1}{2}" -f ($i + 1), $Runs, $line)
    }

    $measurements[$name] = [ordered]@{}
    foreach ($tool in $toolDefs) {
        $measurements[$name][$tool.Name] = [ordered]@{
            kind      = $tool.Kind
            samplesMs = $samples[$tool.Name]
            result    = $results[$tool.Name]
        }
    }
    Write-Host ""
}

$existing = $null
if (Test-Path -LiteralPath $Out) {
    $existing = Get-Content -LiteralPath $Out -Raw | ConvertFrom-Json
}

if ($existing -and $Tools -ne "all") {
    $doc = [ordered]@{
        platform = $existing.platform
        date     = (Get-Date -Format "yyyy-MM-dd")
        dataset  = $existing.dataset
        host     = $existing.host
        protocol = $existing.protocol
        commands = [ordered]@{}
    }
    foreach ($name in @("scan", "big", "dirs")) {
        $entry = [ordered]@{ arguments = $argumentsFor[$name]; tools = [ordered]@{} }
        $old = $existing.commands.$name
        if ($old) {
            foreach ($property in $old.tools.PSObject.Properties) {
                $entry.tools[$property.Name] = $property.Value
            }
        }
        $doc.commands[$name] = $entry
    }
    foreach ($name in $measurements.Keys) {
        foreach ($tool in $measurements[$name].Keys) {
            $doc.commands[$name].tools[$tool] = $measurements[$name][$tool]
        }
    }
} else {
    $doc = [ordered]@{
        platform = "windows"
        date     = (Get-Date -Format "yyyy-MM-dd")
        dataset  = [ordered]@{
            root    = $resolvedRoot
            bytes   = $dataset.bytes
            files   = $dataset.files
            folders = $dataset.folders
            errors  = $dataset.errors
        }
        host     = [ordered]@{ os = $os; cpu = $cpu; cores = $cores }
        protocol = [ordered]@{
            warmup = $Warmup
            runs   = $Runs
            metric = "wall time in milliseconds, shell startup excluded"
        }
        commands = [ordered]@{}
    }
    foreach ($name in @("scan", "big", "dirs")) {
        $doc.commands[$name] = [ordered]@{
            arguments = $argumentsFor[$name]
            tools     = [ordered]@{}
        }
    }
    foreach ($name in $measurements.Keys) {
        foreach ($tool in $measurements[$name].Keys) {
            $doc.commands[$name].tools[$tool] = $measurements[$name][$tool]
        }
    }
}

$outDir = Split-Path -Parent $Out
if (-not (Test-Path -LiteralPath $outDir)) {
    New-Item -ItemType Directory -Path $outDir -Force | Out-Null
}

$json = $doc | ConvertTo-Json -Depth 10
[System.IO.File]::WriteAllText($Out, $json, (New-Object System.Text.UTF8Encoding($false)))

Write-Host "wrote $Out"
