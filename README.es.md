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

El mismo árbol se mide en Windows y dentro de WSL2, contra la herramienta que un
usuario usaría en cada plataforma, en sus formas serial y paralela:
`Get-ChildItem -Recurse` y un pool de runspaces en Windows; `find`/`du` y
`xargs -P` en Linux. Cada herramienta ejecutó un calentamiento y cinco
ejecuciones cronometradas, rotando el orden; las figuras muestran la mediana.

El conjunto de datos es un árbol de proyectos de 28,4 GB con 90.911 archivos y
18.327 carpetas, en un AMD Ryzen 7 5700X3D (8 núcleos / 16 hilos), Windows 11 y
Ubuntu 24.04 en WSL2.

Comandos ejecutados para cada informe (`<root>` es la raíz del dataset):

| Informe | diskpeek | baseline Windows | baseline Linux |
| --- | --- | --- | --- |
| `scan` | `diskpeek scan <root> --top 0` | `Get-ChildItem -Recurse` | `find <root> -xdev -printf '%y %s\n'` |
| `big` | `diskpeek big <root> --min 500MB --top 0` | mismo recorrido, archivos de 500 MB o más | `find <root> -xdev -type f -size +499M` |
| `dirs` | `diskpeek dirs <root> --names node_modules,venv,.venv --min 300MB` | mismo recorrido más el tamaño recursivo de cada carpeta | `find <root> -xdev -type d -name ...` más `du -sbx` |

La variante paralela ejecuta los mismos comandos divididos por las carpetas de
nivel superior.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-scan-dark.svg">
  <img src="assets/benchmark-scan.svg" alt="tiempo de scan: diskpeek frente al baseline nativo en Windows y Linux (WSL2), escala log, menor es mejor" width="760">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-big-dark.svg">
  <img src="assets/benchmark-big.svg" alt="tiempo de big, archivos de 500 MB o más: diskpeek frente al baseline nativo en Windows y Linux (WSL2), escala log" width="760">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-dirs-dark.svg">
  <img src="assets/benchmark-dirs.svg" alt="tiempo de dirs, carpetas de caché de 300 MB o más: diskpeek frente al baseline nativo en Windows y Linux (WSL2), escala log" width="760">
</picture>

<table>
<thead>
<tr><th>Plataforma</th><th>Herramienta</th><th>Serial</th><th>Paralelo</th><th>Relación (serial / paralelo)</th></tr>
</thead>
<tbody>
<tr><td colspan="5"><strong>scan</strong></td></tr>
<tr><td>Windows</td><td>diskpeek</td><td><strong>323 ms (p95 344 ms)</strong></td><td><strong>323 ms (p95 344 ms)</strong></td><td>—</td></tr>
<tr><td></td><td>PowerShell</td><td>9,68 s (p95 9,78 s)</td><td>2,45 s (p95 2,69 s)</td><td>30× / 7,6×</td></tr>
<tr><td>Linux (WSL2)</td><td>diskpeek</td><td><strong>33,3 s (p95 34,4 s)</strong></td><td><strong>33,3 s (p95 34,4 s)</strong></td><td>—</td></tr>
<tr><td></td><td>find/du</td><td>2m (p95 2m 4s)</td><td>1m 59s (p95 2m)</td><td>3,6× / 3,6×</td></tr>
<tr><td colspan="5"><strong>big</strong></td></tr>
<tr><td>Windows</td><td>diskpeek</td><td><strong>332 ms (p95 345 ms)</strong></td><td><strong>332 ms (p95 345 ms)</strong></td><td>—</td></tr>
<tr><td></td><td>PowerShell</td><td>9,49 s (p95 9,50 s)</td><td>2,46 s (p95 2,52 s)</td><td>29× / 7,4×</td></tr>
<tr><td>Linux (WSL2)</td><td>diskpeek</td><td><strong>32,1 s (p95 35 s)</strong></td><td><strong>32,1 s (p95 35 s)</strong></td><td>—</td></tr>
<tr><td></td><td>find/du</td><td>2m (p95 2m 1s)</td><td>1m 57s (p95 2m 1s)</td><td>3,7× / 3,6×</td></tr>
<tr><td colspan="5"><strong>dirs</strong></td></tr>
<tr><td>Windows</td><td>diskpeek</td><td><strong>573 ms (p95 648 ms)</strong></td><td><strong>573 ms (p95 648 ms)</strong></td><td>—</td></tr>
<tr><td></td><td>PowerShell</td><td>11,7 s (p95 11,9 s)</td><td>4,96 s (p95 5,67 s)</td><td>20× / 8,7×</td></tr>
<tr><td>Linux (WSL2)</td><td>diskpeek</td><td>1m 24s (p95 1m 28s)</td><td>1m 24s (p95 1m 28s)</td><td>—</td></tr>
<tr><td></td><td>find/du</td><td><strong>1m 21s (p95 1m 25s)</strong></td><td><strong>1m 18s (p95 1m 22s)</strong></td><td>≈ 0,96× / ≈ 0,93×</td></tr>
</tbody>
</table>

WSL lee la unidad de Windows a través de drvfs, que es más lento que un sistema
de archivos nativo, así que las filas de Linux miden diskpeek sobre NTFS desde
dentro de WSL, no E/S nativa en ext4. Eso también limita el baseline paralelo en
Linux: `xargs -P` apenas ayuda porque el límite es drvfs, no la CPU. En ese
montaje, `dirs` queda prácticamente empatado con las herramientas nativas (un
poco por detrás).

La herramienta más popular de cada plataforma, medida en el mismo árbol con el
mismo protocolo (solo `scan`):

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-tools-dark.svg">
  <img src="assets/benchmark-tools.svg" alt="tiempo de scan: diskpeek frente a WizTree (sin y con MFT) en Windows y ncdu en Linux (WSL2), escala log" width="760">
</picture>

| Plataforma | Herramienta | diskpeek | herramienta | Relación |
| --- | --- | --- | --- | --- |
| Windows | WizTree 4.34 (sin admin) | 323 ms (p95 344 ms) | 1,02 s (p95 1,02 s) | 3,1× |
| Windows | WizTree 4.34 (MFT, admin) | 323 ms (p95 344 ms) | 1,02 s (p95 1,03 s) | 3,2× |
| Linux (WSL2) | ncdu 1.19 | 33,3 s (p95 34,4 s) | 1m 56s (p95 1m 59s) | 3,5× |

WizTree se midió sin privilegios de administrador (recorrido estándar) y con
privilegios (MFT de NTFS). Ambos modos incluyen la exportación CSV, que domina
en este tamaño de árbol, así que empatan; diskpeek, que no genera exportación,
es unas 3× más rápido que ambos. ncdu usa un solo hilo (valor predeterminado).

Reproduce con `powershell -ExecutionPolicy Bypass -File scripts/bench/run-windows.ps1`
y `bash scripts/bench/run-linux.sh`; consulta `scripts/bench/README.md`.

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
