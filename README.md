<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
  <img src="assets/logo.svg" alt="diskpeek" width="200" />
</picture>

# diskpeek

Fast, native, multithreaded disk-usage scanner for Windows and Linux.

[![CI](https://github.com/gabrielSantosLima/diskpeek/actions/workflows/ci.yml/badge.svg)](https://github.com/gabrielSantosLima/diskpeek/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/gabrielSantosLima/diskpeek?label=release)](https://github.com/gabrielSantosLima/diskpeek/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English](README.md) | [Português (Brasil)](README.pt-BR.md) | [Español](README.es.md)

</div>

diskpeek is a fast, native, multithreaded disk-usage scanner for Windows and
Linux. It reports total size, the largest top-level folders and files, and
locates cache directories such as `node_modules` and virtual environments to help
you reclaim disk space.

On Windows, sizes are read straight from the directory entry via
`FindFirstFileExW` (kernel32 FFI) — there is no per-file `stat`. On Linux, the
Unix backend uses `std::fs`. The walk is spread across threads, so scanning a
full profile takes seconds.

## Key features

- **Native enumeration** — on Windows, sizes come from `WIN32_FIND_DATAW`; on
  Linux, the Unix backend uses `std::fs`.
- **Multithreaded** — directories are consumed from a shared work queue by all
  CPU cores.
- **Three reports** — `scan` (totals plus the largest folders and files), `big`
  (largest files) and `dirs` (cache folders by name).
- **Safe by default** — skips reparse points such as OneDrive junctions and
  other filesystems, and counts access-denied errors instead of aborting.

## Benchmarks

The same tree is measured on Windows and inside WSL2, against the tool a user
would reach for on each platform, in both its serial and parallel form:
`Get-ChildItem -Recurse` and a PowerShell runspace pool on Windows; `find`/`du`
and `xargs -P` on Linux. Every tool ran one warmup and five measured runs, with
the order rotating; the figures show the median.

The dataset is a 28.4 GB project tree with 90,911 files and 18,327 folders, on an
AMD Ryzen 7 5700X3D (8 cores / 16 threads), Windows 11 and Ubuntu 24.04 on WSL2.

Commands executed for each report (`<root>` is the dataset root):

| Report | diskpeek | Windows baseline | Linux baseline |
| --- | --- | --- | --- |
| `scan` | `diskpeek scan <root> --top 0` | `Get-ChildItem -Recurse` | `find <root> -xdev -printf '%y %s\n'` |
| `big` | `diskpeek big <root> --min 500MB --top 0` | same walk, files at or above 500 MB | `find <root> -xdev -type f -size +499M` |
| `dirs` | `diskpeek dirs <root> --names node_modules,venv,.venv --min 300MB` | same walk plus a recursive size per match | `find <root> -xdev -type d -name ...` plus `du -sbx` |

The parallel variant runs the same commands split across the top-level folders.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-scan-dark.svg">
  <img src="assets/benchmark-scan.svg" alt="scan time: diskpeek versus the native baseline on Windows and Linux (WSL2), log scale, lower is better" width="760">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-big-dark.svg">
  <img src="assets/benchmark-big.svg" alt="big time, files at or above 500 MB: diskpeek versus the native baseline on Windows and Linux (WSL2), log scale" width="760">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-dirs-dark.svg">
  <img src="assets/benchmark-dirs.svg" alt="dirs time, cache folders at or above 300 MB: diskpeek versus the native baseline on Windows and Linux (WSL2), log scale" width="760">
</picture>

<table>
<thead>
<tr><th>Platform</th><th>Tool</th><th>Serial</th><th>Parallel</th><th>Ratio (serial / parallel)</th></tr>
</thead>
<tbody>
<tr><td colspan="5"><strong>scan</strong></td></tr>
<tr><td>Windows</td><td>diskpeek</td><td><strong>323 ms (p95 344 ms)</strong></td><td><strong>323 ms (p95 344 ms)</strong></td><td>—</td></tr>
<tr><td></td><td>PowerShell</td><td>9.68 s (p95 9.78 s)</td><td>2.45 s (p95 2.69 s)</td><td>30× / 7.6×</td></tr>
<tr><td>Linux (WSL2)</td><td>diskpeek</td><td><strong>33.3 s (p95 34.4 s)</strong></td><td><strong>33.3 s (p95 34.4 s)</strong></td><td>—</td></tr>
<tr><td></td><td>find/du</td><td>2m (p95 2m 4s)</td><td>1m 59s (p95 2m)</td><td>3.6× / 3.6×</td></tr>
<tr><td colspan="5"><strong>big</strong></td></tr>
<tr><td>Windows</td><td>diskpeek</td><td><strong>332 ms (p95 345 ms)</strong></td><td><strong>332 ms (p95 345 ms)</strong></td><td>—</td></tr>
<tr><td></td><td>PowerShell</td><td>9.49 s (p95 9.50 s)</td><td>2.46 s (p95 2.52 s)</td><td>29× / 7.4×</td></tr>
<tr><td>Linux (WSL2)</td><td>diskpeek</td><td><strong>32.1 s (p95 35 s)</strong></td><td><strong>32.1 s (p95 35 s)</strong></td><td>—</td></tr>
<tr><td></td><td>find/du</td><td>2m (p95 2m 1s)</td><td>1m 57s (p95 2m 1s)</td><td>3.7× / 3.6×</td></tr>
<tr><td colspan="5"><strong>dirs</strong></td></tr>
<tr><td>Windows</td><td>diskpeek</td><td><strong>573 ms (p95 648 ms)</strong></td><td><strong>573 ms (p95 648 ms)</strong></td><td>—</td></tr>
<tr><td></td><td>PowerShell</td><td>11.7 s (p95 11.9 s)</td><td>4.96 s (p95 5.67 s)</td><td>20× / 8.7×</td></tr>
<tr><td>Linux (WSL2)</td><td>diskpeek</td><td>1m 24s (p95 1m 28s)</td><td>1m 24s (p95 1m 28s)</td><td>—</td></tr>
<tr><td></td><td>find/du</td><td><strong>1m 21s (p95 1m 25s)</strong></td><td><strong>1m 18s (p95 1m 22s)</strong></td><td>≈ 0.96× / ≈ 0.93×</td></tr>
</tbody>
</table>

WSL reads the Windows drive through drvfs, which is slower than a native
filesystem, so the Linux rows measure diskpeek on NTFS from inside WSL rather
than native ext4 I/O. That also caps the Linux parallel baseline: `xargs -P`
barely helps because drvfs, not the CPU, is the limit. On that mount `dirs` is
roughly on par with the native tools (slightly behind).

The most popular analyzer on each platform, measured on the same tree with the
same protocol (`scan` only):

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-tools-dark.svg">
  <img src="assets/benchmark-tools.svg" alt="scan time: diskpeek versus WizTree (without and with MFT) on Windows and ncdu on Linux (WSL2), log scale" width="760">
</picture>

| Platform | Tool | diskpeek | tool | Ratio |
| --- | --- | --- | --- | --- |
| Windows | WizTree 4.34 (non-admin) | 323 ms (p95 344 ms) | 1.02 s (p95 1.02 s) | 3.1× |
| Windows | WizTree 4.34 (MFT, admin) | 323 ms (p95 344 ms) | 1.02 s (p95 1.03 s) | 3.2× |
| Linux (WSL2) | ncdu 1.19 | 33.3 s (p95 34.4 s) | 1m 56s (p95 1m 59s) | 3.5× |

WizTree was measured both without administrator rights (standard directory
walk) and with administrator rights (NTFS MFT). Both modes include the CSV
export, which dominates at this tree size, so they come out the same; diskpeek,
which writes no export, is about 3× faster than either. ncdu runs with its
default single thread.

Reproduce with `powershell -ExecutionPolicy Bypass -File scripts/bench/run-windows.ps1`
and `bash scripts/bench/run-linux.sh`; see `scripts/bench/README.md`.

## How it works

1. **Native enumeration** — on Windows, `FindFirstFileExW` with
   `FIND_FIRST_EX_LARGE_FETCH` returns the size inside `WIN32_FIND_DATAW`; on
   Linux, the Unix backend uses `std::fs`.
2. **Threads** — a shared stack of directories is drained by all cores, with a
   pending counter for termination.
3. **Reparse points** — junctions and symlinks are skipped so the walk cannot
   loop.
4. **Errors** — access-denied paths are counted, never fatal.
5. **Mounts** — on Linux, recursive scans skip other filesystems (`st_dev`).

## Requirements

- Windows 10 or 11 (x64), or Linux x86_64 (glibc).
- Rust with the MSVC target for Windows builds, or GCC for Linux builds.
- Visual Studio 2022 C++ build tools for Windows builds (for `vcvars64.bat`).

## Install (Windows)

One line with PowerShell 5.1 or newer:

```powershell
irm https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/install.ps1 | iex
```

PowerShell 7 or newer:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/install.ps1)))
```

The installer puts `diskpeek.exe` in `%LOCALAPPDATA%\Programs\diskpeek` and adds
that folder to your user PATH. Run `uninstall.ps1` the same way to remove it.

## Install (Linux)

x86_64 Linux with glibc:

```bash
curl -fsSL https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/install.sh | sh
```

The installer puts `diskpeek` in `~/.local/bin` and prints a PATH hint. Set
`INSTALL_DIR` to choose another directory.

Or install the Debian package from the release:

```bash
sudo apt install ./diskpeek_*_amd64.deb
```

## Getting started

Build from source on Windows:

```bat
build.bat
```

On Linux:

```bash
cargo build --release
```

The binary is written to `target\release\diskpeek.exe` on Windows and
`target/release/diskpeek` on Linux.

## Usage

```bash
# Total size, largest top-level folders and largest files
diskpeek scan "C:\Users\me" --top 20

# Largest files above a minimum size
diskpeek big "C:\Users\me" --min 1GB --top 40

# Find cache folders by name and measure them
diskpeek dirs "C:\Users\me" --names node_modules,venv --min 300MB
```

## Interactive mode

Run `diskpeek` with no arguments to open the interactive browser. It starts in
the current working directory and is read-only.

```bash
diskpeek
```

| Key | Action |
| --- | --- |
| `↑` / `↓` or `j` / `k` | Move selection |
| `Enter` / `→` | Open a folder |
| `Backspace` / `←` | Go up |
| `[` / `]` | History back / forward |
| `s` | Scan the current folder (`Esc` cancels) |
| `/` | Fuzzy filter |
| `h` | Show or hide hidden items |
| `o` | Cycle sort (size, name, modified) |
| `~` | Jump to home |
| `D` | Open location (drives, home, WSL) |
| `R` | Reload |
| `?` | Help |
| `q` | Quit |

## Configuration

| Flag | Applies to | Description |
| --- | --- | --- |
| `--top N` | `scan`, `big` | Number of items to show. |
| `--min SIZE` | `big`, `dirs` | Minimum size, for example `200KB`, `50MB` or `1GB`. |
| `--names LIST` | `dirs` | Comma-separated folder names. |
| `--case-sensitive` | `dirs` | Match names case-sensitively. |
| `--threads N` | all | Worker threads for scanning (0 = one per core). |

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Build a release binary with `cargo build --release`.

## Releasing

Releases follow Semantic Versioning and take their version from the latest
`vX.Y.Z` tag. Release notes are generated from Conventional Commits by
`scripts/release-notes.mjs`, and the built `diskpeek.exe` is attached to the
release.

```bash
gh workflow run release.yml -f bump=minor -f summary="..."
```

## License

This project is licensed under the MIT License. See the [LICENSE](LICENSE) file
for details.
