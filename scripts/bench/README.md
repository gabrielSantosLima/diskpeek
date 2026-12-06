# Benchmarks

The README figures are generated from real runs of diskpeek and of the native
tools a user would reach for on each platform. Everything here is reproducible.

## Dataset

Both platforms scan the same tree so the numbers are comparable:

- Windows: `C:\Users\<user>\projects`
- WSL: `/mnt/c/Users/<user>/projects`
- 28.4 GB, 90,911 files, 18,327 folders

WSL reads the drive through drvfs (9p), which is much slower than a native
filesystem, so the Linux numbers measure diskpeek on a Windows drive from
inside WSL, not ext4 I/O. The `dirs` baseline is competitive there because both
tools end up re-walking the matched folders.

## Protocol

- One warmup per tool, then five measured runs per command.
- Tool order rotates each iteration to spread cache effects.
- Wall time measured around the tool invocation only; shell startup is excluded.
- Results report the median and the p95 of the samples.

Three tools run per command: `diskpeek`, the serial baseline and the parallel
baseline. `TOOLS=parallel` (`-Tools parallel` on Windows) measures only the
parallel baseline and merges it into the existing JSON, which is useful when the
serial run is already done.

## Baselines

The baseline is the everyday native tool, not a strawman:

| Platform | Command | Serial baseline | Parallel baseline |
| --- | --- | --- | --- |
| Windows | `scan` | `Get-ChildItem -Recurse` summing `Length` | runspace pool draining a shared directory queue |
| Windows | `big` | same walk, keeping files at or above the minimum | same, in the runspace pool |
| Windows | `dirs` | same walk plus a recursive size per matching folder | same, in the runspace pool |
| Linux | `scan` | `find -xdev -printf '%y %s\n'` | one `find` per top-level folder via `xargs -P` |
| Linux | `big` | `find -xdev -type f -size +N M` | same, via `xargs -P` |
| Linux | `dirs` | `find -xdev -type d -name ...` plus `du -sbx` | parallel `find`, then `du -sbx` via `xargs -P` |

All variants skip reparse points and other filesystems, mirroring diskpeek.

## Run it

```powershell
cargo build --release
powershell -ExecutionPolicy Bypass -File scripts/bench/run-windows.ps1
```

```bash
cargo build --release
bash scripts/bench/run-linux.sh
```

Add `-Tools parallel` / `TOOLS=parallel` to measure only the parallel variant.
`-Tools extra` / `TOOLS=extra` measures only the popular third-party tools
below, merged into the existing JSON.

## Popular third-party tools

`extra` measures the most popular analyzer on each platform. Only `scan` is
compared: it is the single report both tools expose non-interactively.

| Platform | Tool | Command |
| --- | --- | --- |
| Windows | WizTree (portable) | `wiztree64.exe "<root>" /export="out.csv" /admin=0 /exportdrivecapacity=0` |
| Linux | ncdu | `ncdu -0 -x -o out.json "<root>"` |

Set `WIZTREE` (or `-WizTree`) to `wiztree64.exe`; install ncdu with
`apt install ncdu`. WizTree runs without administrator rights in this harness,
so it uses the standard directory walk instead of the NTFS MFT, and its time
includes the CSV export. ncdu runs with its default single thread.

Each runner writes `docs/benchmarks/results-<platform>.json` (ignored by git).
Then regenerate the figures and the summary table:

```bash
node scripts/bench/chart.mjs
```

This writes `assets/benchmark-{scan,big,dirs}.svg` plus the `-dark` variants and
`docs/benchmarks/summary.md`.
