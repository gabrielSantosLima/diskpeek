<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
  <img src="assets/logo.svg" alt="diskpeek" width="200" />
</picture>

# diskpeek

Escáner de uso de disco rápido, nativo y multihilo para Windows y Linux.

[![CI](https://github.com/gabrielSantosLima/diskpeek/actions/workflows/ci.yml/badge.svg)](https://github.com/gabrielSantosLima/diskpeek/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/gabrielSantosLima/diskpeek?label=release)](https://github.com/gabrielSantosLima/diskpeek/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English](README.md) | [Português (Brasil)](README.pt-BR.md) | [Español](README.es.md)

</div>

diskpeek es un escáner de uso de disco rápido, nativo y multihilo para Windows y
Linux. Muestra el tamaño total, las carpetas y archivos más grandes de primer
nivel y localiza carpetas de caché como `node_modules` y entornos virtuales para
ayudarte a liberar espacio.

En Windows, los tamaños se leen directamente de la entrada del directorio
mediante `FindFirstFileExW` (FFI de kernel32) — sin `stat` por archivo. En Linux,
el backend Unix usa `std::fs`. El recorrido se reparte entre hilos, así que
analizar un perfil completo tarda segundos.

## Características principales

- **Enumeración nativa** — en Windows, los tamaños vienen de `WIN32_FIND_DATAW`;
  en Linux, el backend Unix usa `std::fs`.
- **Multihilo** — los directorios se consumen de una cola compartida por todos
  los núcleos de la CPU.
- **Tres informes** — `scan` (totales y las carpetas y archivos más grandes),
  `big` (archivos más grandes) y `dirs` (carpetas de caché por nombre).
- **Seguro por defecto** — omite reparse points como las junctions de OneDrive y
  otros sistemas de archivos, y cuenta los errores de acceso denegado en lugar
  de abortar.

## Rendimiento

Medido en un perfil de 463 GB con cerca de 1,8 millones de archivos en un AMD Ryzen 7 5700X3D (8 núcleos / 16 hilos):

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-dark.svg">
  <img src="assets/benchmark.svg" alt="Tiempo de escaneo en segundos: stat por archivo cerca de 209 s, PowerShell nativo cerca de 34 s, Rust nativo cerca de 6,4 s, en un AMD Ryzen 7 5700X3D (8 núcleos / 16 hilos)" width="640">
</picture>

### Linux (WSL2)

Medido dentro de Ubuntu 24.04 en WSL2 (Rust 1.89) en el mismo AMD Ryzen 7
5700X3D (8 núcleos / 16 hilos). Este es un conjunto de datos diferente del
perfil de Windows anterior:

| Comando | Alcance | Tiempo |
| --- | --- | --- |
| `diskpeek scan / --top 5` | 13,6 GB, 324.984 archivos, 26.061 carpetas (montajes omitidos) | 0,76 s |
| `diskpeek scan /home/<user> --top 5` | 6,0 GB, 123.270 archivos, 13.700 carpetas | 0,42 s |
| `diskpeek big /home/<user> --min 500MB --top 5` | 6,0 GB | 0,07 s |
| `diskpeek dirs /home/<user> --names node_modules,venv,.venv --min 300MB` | 6,0 GB | 0,08 s |

Reproduce con `bash scripts/bench-linux.sh`.

## Cómo funciona

1. **Enumeración nativa** — en Windows, `FindFirstFileExW` con
   `FIND_FIRST_EX_LARGE_FETCH` devuelve el tamaño dentro de `WIN32_FIND_DATAW`;
   en Linux, el backend Unix usa `std::fs`.
2. **Hilos** — una pila compartida de directorios es consumida por todos los
   núcleos, con un contador de pendientes para terminar.
3. **Reparse points** — las junctions y los symlinks se omiten para evitar
   bucles.
4. **Errores** — las rutas con acceso denegado se cuentan, nunca son fatales.
5. **Montajes** — en Linux, los escaneos recursivos omiten otros sistemas de archivos (`st_dev`).

## Requisitos

- Windows 10 u 11 (x64), o Linux x86_64 (glibc).
- Rust con el objetivo MSVC para compilaciones en Windows, o GCC para Linux.
- Herramientas de compilación C++ de Visual Studio 2022 para Windows.

## Instalación (Windows)

Una línea con PowerShell 5.1 o superior:

```powershell
irm https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/install.ps1 | iex
```

PowerShell 7 o superior:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/install.ps1)))
```

El instalador coloca `diskpeek.exe` en `%LOCALAPPDATA%\Programs\diskpeek` y añade
esa carpeta al PATH del usuario. Ejecuta `uninstall.ps1` de la misma forma para
quitarlo.

## Instalación (Linux)

Linux x86_64 con glibc:

```bash
curl -fsSL https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/install.sh | sh
```

El instalador coloca `diskpeek` en `~/.local/bin` y muestra una pista de PATH.
Define `INSTALL_DIR` para elegir otro directorio.

O instala el paquete Debian desde la release:

```bash
sudo apt install ./diskpeek_*_amd64.deb
```

## Primeros pasos

Compila desde el código fuente en Windows:

```bat
build.bat
```

En Linux:

```bash
cargo build --release
```

El binario se genera en `target\release\diskpeek.exe` en Windows y
`target/release/diskpeek` en Linux.

## Uso

```bash
# Tamaño total, carpetas de primer nivel más grandes y archivos más grandes
diskpeek scan "C:\Users\me" --top 20

# Archivos más grandes por encima de un tamaño mínimo
diskpeek big "C:\Users\me" --min 1GB --top 40

# Busca carpetas de caché por nombre y las mide
diskpeek dirs "C:\Users\me" --names node_modules,venv --min 300MB
```

## Modo interactivo

Ejecuta `diskpeek` sin argumentos para abrir el navegador interactivo. Empieza
en la carpeta actual y es de solo lectura.

```bash
diskpeek
```

| Tecla | Acción |
| --- | --- |
| `↑` / `↓` o `j` / `k` | Mover la selección |
| `Enter` / `→` | Abrir una carpeta |
| `Backspace` / `←` | Subir |
| `[` / `]` | Historial atrás / adelante |
| `s` | Medir la carpeta actual (`Esc` cancela) |
| `/` | Filtro difuso |
| `h` | Mostrar u ocultar elementos ocultos |
| `o` | Cambiar orden (tamaño, nombre, modificado) |
| `~` | Ir al home |
| `D` | Abrir ubicación (unidades, home, WSL) |
| `R` | Recargar |
| `?` | Ayuda |
| `q` | Salir |

## Configuración

| Flag | Aplica a | Descripción |
| --- | --- | --- |
| `--top N` | `scan`, `big` | Número de elementos a mostrar. |
| `--min SIZE` | `big`, `dirs` | Tamaño mínimo, por ejemplo `200KB`, `50MB` o `1GB`. |
| `--names LIST` | `dirs` | Nombres de carpetas separados por comas. |
| `--case-sensitive` | `dirs` | Distingue mayúsculas de minúsculas al comparar nombres. |
| `--threads N` | all | Hilos de trabajo para el escaneo (0 = uno por núcleo). |

## Desarrollo

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Genera un binario de release con `cargo build --release`.

## Releases

Las releases siguen Semantic Versioning y toman la versión de la última etiqueta
`vX.Y.Z`. Las notas de release se generan a partir de Conventional Commits con
`scripts/release-notes.mjs`, y el `diskpeek.exe` compilado se adjunta a la
release.

```bash
gh workflow run release.yml -f bump=minor -f summary="..."
```

## Licencia

Este proyecto está bajo la licencia MIT. Consulta el archivo
[LICENSE](LICENSE) para más detalles.
