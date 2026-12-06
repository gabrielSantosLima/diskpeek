<#
.SYNOPSIS
Native PowerShell baseline for the diskpeek benchmarks.

Walks the tree with Get-ChildItem, skips reparse points and reports the same
aggregates as the matching diskpeek subcommand. Used by run-windows.ps1 and
also runnable on its own for a quick sanity check.

The parallel mode drains a shared directory queue with a runspace pool; the
serial mode uses a single Get-ChildItem -Recurse traversal.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet("scan", "big", "dirs")][string]$Command,
    [Parameter(Mandatory)][string]$Root,
    [double]$MinMB = 500,
    [string]$Names = "node_modules,venv,.venv",
    [ValidateSet("serial", "parallel")][string]$Mode = "serial",
    [int]$Threads = [Environment]::ProcessorCount
)

$ErrorActionPreference = "Stop"
$script:reparse = [System.IO.FileAttributes]::ReparsePoint
$script:minBytes = [long]($MinMB * 1MB)
$script:nameSet = @(
    $Names -split ','
) | ForEach-Object { $_.Trim() } | Where-Object { $_ }

function Invoke-ScanWalk {
    $files = 0
    $folders = 0
    $bytes = [long]0
    $errs = @()

    Get-ChildItem -LiteralPath $Root -Recurse -Force `
        -ErrorVariable +errs -ErrorAction SilentlyContinue |
        ForEach-Object {
            if (($_.Attributes -band $script:reparse) -ne 0) { return }
            if ($_.PSIsContainer) {
                $folders++
            } else {
                $files++
                $bytes += $_.Length
            }
        }

    [pscustomobject]@{ bytes = $bytes; files = $files; folders = $folders; errors = @($errs).Count }
}

function Invoke-BigWalk {
    $matches = 0
    $bytes = [long]0
    $errs = @()

    Get-ChildItem -LiteralPath $Root -Recurse -Force `
        -ErrorVariable +errs -ErrorAction SilentlyContinue |
        ForEach-Object {
            if (($_.Attributes -band $script:reparse) -ne 0) { return }
            if (-not $_.PSIsContainer -and $_.Length -ge $script:minBytes) {
                $matches++
                $bytes += $_.Length
            }
        }

    [pscustomobject]@{ matches = $matches; bytes = $bytes; errors = @($errs).Count }
}

function Measure-Subtree {
    param([string]$Path)

    $bytes = [long]0
    $errs = @()

    Get-ChildItem -LiteralPath $Path -Recurse -Force `
        -ErrorVariable +errs -ErrorAction SilentlyContinue |
        ForEach-Object {
            if (($_.Attributes -band $script:reparse) -ne 0) { return }
            if (-not $_.PSIsContainer) { $bytes += $_.Length }
        }

    $bytes
}

function Get-MatchedSizes {
    param([string[]]$Candidates)

    $matches = 0
    $bytes = [long]0
    $seen = New-Object System.Collections.Generic.List[string]

    foreach ($path in ($Candidates | Sort-Object Length)) {
        $nested = $false
        foreach ($outer in $seen) {
            $prefix = $outer + [System.IO.Path]::DirectorySeparatorChar
            if ($path.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
                $nested = $true
                break
            }
        }
        if ($nested) { continue }
        $seen.Add($path)

        $size = Measure-Subtree -Path $path
        if ($size -ge $script:minBytes) {
            $matches++
            $bytes += $size
        }
    }

    [pscustomobject]@{ matches = $matches; bytes = $bytes; errors = 0 }
}

function Invoke-DirsWalk {
    $candidates = New-Object System.Collections.Generic.List[string]
    $errs = @()

    Get-ChildItem -LiteralPath $Root -Recurse -Force `
        -ErrorVariable +errs -ErrorAction SilentlyContinue |
        ForEach-Object {
            if (($_.Attributes -band $script:reparse) -ne 0) { return }
            if ($_.PSIsContainer -and ($script:nameSet -contains $_.Name)) {
                $candidates.Add($_.FullName)
            }
        }

    $result = Get-MatchedSizes -Candidates $candidates
    [pscustomobject]@{ matches = $result.matches; bytes = $result.bytes; errors = @($errs).Count }
}

function Initialize-WalkState {
    if (-not ("DiskpeekWalkState" -as [type])) {
        Add-Type -TypeDefinition @"
using System.Collections.Concurrent;
using System.Threading;

public sealed class DiskpeekWalkState
{
    public readonly ConcurrentQueue<string> Queue = new ConcurrentQueue<string>();
    private int pending;

    public void Push(string dir)
    {
        Interlocked.Increment(ref pending);
        Queue.Enqueue(dir);
    }

    public bool TryTake(out string dir)
    {
        return Queue.TryDequeue(out dir);
    }

    public bool CompleteOne()
    {
        return Interlocked.Decrement(ref pending) == 0;
    }

    public int Pending { get { return Volatile.Read(ref pending); } }
}
"@
    }
}

$script:parallelWorker = {
    param($State, $Reparse, $CommandName, $MinBytes, $NameSet)

    $files = 0
    $folders = 0
    $bytes = [long]0
    $errors = 0
    $matches = 0
    $matchBytes = [long]0
    $dirs = New-Object System.Collections.Generic.List[string]

    $dir = $null
    while ($true) {
        if ($State.TryTake([ref]$dir)) {
            try {
                $items = Get-ChildItem -LiteralPath $dir -Force -ErrorAction Stop
            } catch {
                $errors++
                if ($State.CompleteOne()) { break }
                continue
            }

            foreach ($item in $items) {
                if (($item.Attributes -band $Reparse) -ne 0) { continue }
                if ($item.PSIsContainer) {
                    $folders++
                    if ($NameSet -and ($NameSet -contains $item.Name)) {
                        $dirs.Add($item.FullName)
                    }
                    $State.Push($item.FullName)
                } else {
                    $files++
                    $bytes += $item.Length
                    if ($CommandName -eq "big" -and $item.Length -ge $MinBytes) {
                        $matches++
                        $matchBytes += $item.Length
                    }
                }
            }

            if ($State.CompleteOne()) { break }
        } elseif ($State.Pending -eq 0) {
            break
        } else {
            Start-Sleep -Milliseconds 1
        }
    }

    [pscustomobject]@{
        files      = $files
        folders    = $folders
        bytes      = $bytes
        errors     = $errors
        matches    = $matches
        matchBytes = $matchBytes
        dirs       = $dirs.ToArray()
    }
}

function Invoke-ParallelWalk {
    Initialize-WalkState

    $state = New-Object DiskpeekWalkState
    $state.Push($Root)

    $pool = [runspacefactory]::CreateRunspacePool(1, $Threads)
    $pool.Open()

    $tasks = @()
    for ($i = 0; $i -lt $Threads; $i++) {
        $ps = [powershell]::Create()
        $ps.RunspacePool = $pool
        [void]$ps.AddScript($script:parallelWorker).
            AddArgument($state).
            AddArgument($script:reparse).
            AddArgument($Command).
            AddArgument($script:minBytes).
            AddArgument($script:nameSet)
        $tasks += [pscustomobject]@{ PS = $ps; Handle = $ps.BeginInvoke() }
    }

    $files = 0
    $folders = 0
    $bytes = [long]0
    $errors = 0
    $matches = 0
    $matchBytes = [long]0
    $dirs = New-Object System.Collections.Generic.List[string]

    foreach ($task in $tasks) {
        $output = $task.PS.EndInvoke($task.Handle)
        foreach ($part in $output) {
            if ($part -is [pscustomobject]) {
                $files += $part.files
                $folders += $part.folders
                $bytes += $part.bytes
                $errors += $part.errors
                $matches += $part.matches
                $matchBytes += $part.matchBytes
                foreach ($dir in $part.dirs) { $dirs.Add($dir) }
            }
        }
        $task.PS.Dispose()
    }

    $pool.Close()
    $pool.Dispose()

    if ($Command -eq "dirs") {
        $sized = Get-MatchedSizes -Candidates $dirs
        return [pscustomobject]@{ matches = $sized.matches; bytes = $sized.bytes; errors = $errors }
    }

    if ($Command -eq "big") {
        return [pscustomobject]@{ matches = $matches; bytes = $matchBytes; errors = $errors }
    }

    [pscustomobject]@{ bytes = $bytes; files = $files; folders = $folders; errors = $errors }
}

if ($Mode -eq "parallel") {
    $result = Invoke-ParallelWalk
} else {
    $result = switch ($Command) {
        "scan" { Invoke-ScanWalk }
        "big" { Invoke-BigWalk }
        "dirs" { Invoke-DirsWalk }
    }
}

[pscustomobject]$result | ConvertTo-Json -Compress
