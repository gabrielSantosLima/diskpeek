# CLI roadmap

Status: planning. Nothing from this roadmap is implemented yet. The Windows
installer and release packaging described below are a planned approach.

## Decisions

- Primary target: Windows x86_64 (MSVC).
- Distribution: **GitHub Releases + `install.ps1`** (chosen). `cargo install` stays as the developer path.
- Interactive mode: running `diskpeek` with no arguments opens a TUI.
- Safety: v1 is read-only (navigate and measure). No delete.

## 1. Windows installation (chosen, planned)

### User-facing install

```powershell
irm https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/install.ps1 | iex
```

Modern Windows Terminal/PowerShell (7+) needs the explicit form:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/install.ps1)))
```

### What `install.ps1` will do

1. Detects the architecture (only `AMD64` for now; `ARM64` later).
2. Resolves the latest release (or `-Version <x.y.z>`).
3. Downloads `diskpeek-x86_64-pc-windows-msvc.zip`.
4. Verifies the adjacent `.sha256` when present (best effort).
5. Extracts to `%LOCALAPPDATA%\Programs\diskpeek`.
6. Adds that folder to the **user PATH** (no admin) unless `-NoPath`.
7. Runs `diskpeek --version` and prints the result.

Uninstall:

```powershell
irm https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/uninstall.ps1 | iex
# or, with a prompt bypass:
.\uninstall.ps1 -Yes
```

### Release assets (build workflow)

The Windows build job will produce and attach:

- `diskpeek.exe`
- `diskpeek-x86_64-pc-windows-msvc.zip` (exe + LICENSE + README)
- `diskpeek-x86_64-pc-windows-msvc.zip.sha256`

### Developer install

```powershell
cargo install --path . --force
```

or run `build.bat` and use `target\release\diskpeek.exe`.

### Later

- `winget` manifest and a Scoop bucket.
- Code signing to avoid SmartScreen warnings.
- `ARM64` build and asset.

## 2. Interactive mode (`diskpeek` with no arguments)

### Libraries

| Need | Choice | Why |
| --- | --- | --- |
| TUI render + input | `ratatui` + `crossterm` | de facto standard, cross-platform, light |
| Background scanning | `rayon` + `crossbeam-channel` | progress and cancellation without freezing the UI |
| Args | `clap` (already used) | subcommands plus TUI fallback |
| Optional wizard | `inquire` / `dialoguer` | first-run setup outside the TUI |

### Architecture

- `app`: state machine (path, selection, filter, scan jobs).
- `tui`: pure rendering from state.
- `scanner`: worker threads sending progress events.
- `event loop`: input, tick and scan events.
- Modes: `Browse`, `Analyze`, `Filter`, `Help`, `Confirm`.

### Layout

- Header: breadcrumb and active threads.
- Left: directory list with size bars.
- Right: details, top children, size composition.
- Footer: key hints.
- Status bar: scan progress and totals.

### Keymap (draft)

`↑/↓` or `j/k` move, `Enter/→` open, `Backspace/←` up, `s` scan, `/` filter,
`h` hidden, `t` theme, `?` help, `q` quit.

## 3. Filesystem navigation

- Lazy directory listing; sizes computed on demand in the background with a cache.
- Breadcrumb, back/forward history, filtering, hidden toggle, sorting.
- Roots: Windows drives plus WSL mounts.
- Skip reparse points; count permission errors instead of aborting.
- Read-only in v1; destructive actions are a separate, confirmed feature.

## Phases

1. Installer and release packaging (planned).
2. TUI scaffold with `ratatui` (list + details + status).
3. Filesystem navigation with lazy sizes.
4. Scan integration, filtering and help.
5. Polish, docs and screenshots.

## Open questions

- TUI scope for v1: navigate and measure only (no delete)?
- Sort and filter defaults (size desc, folders first)?
- Keyboard layout for Vim and non-Vim users?
- Ship `ARM64` in the first installer release?
