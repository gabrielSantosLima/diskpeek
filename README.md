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

## Performance

Measured on a 463 GB profile with about 1.8 million files on an AMD Ryzen 7 5700X3D (8 cores / 16 threads):

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-dark.svg">
  <img src="assets/benchmark.svg" alt="Scan time in seconds: per-file stat about 209 s, native PowerShell about 34 s, native Rust about 6.4 s, on an AMD Ryzen 7 5700X3D (8 cores / 16 threads)" width="640">
</picture>

### Linux (WSL2)

Measured inside Ubuntu 24.04 on WSL2 (Rust 1.89) on the same AMD Ryzen 7
5700X3D (8 cores / 16 threads). This is a different dataset from the Windows
profile above:

| Command | Scope | Time |
| --- | --- | --- |
| `diskpeek scan / --top 5` | 13.1 GB, 321,848 files, 25,320 folders (mounts skipped) | 0.82 s |
| `diskpeek scan /home/<user> --top 5` | 5.6 GB, 121,575 files, 13,332 folders | 0.38 s |
| `diskpeek big /home/<user> --min 500MB --top 5` | 5.6 GB | 0.06 s |
| `diskpeek dirs /home/<user> --names node_modules,venv,.venv --min 300MB` | 5.6 GB | 0.06 s |

Reproduce with `bash scripts/bench-linux.sh`.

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
