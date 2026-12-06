<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
  <img src="assets/logo.svg" alt="diskpeek" width="200" />
</picture>

# diskpeek

Scanner de uso de disco rápido, nativo e multithread para Windows e Linux.

[![CI](https://github.com/gabrielSantosLima/diskpeek/actions/workflows/ci.yml/badge.svg)](https://github.com/gabrielSantosLima/diskpeek/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/gabrielSantosLima/diskpeek?label=release)](https://github.com/gabrielSantosLima/diskpeek/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English](README.md) | [Português (Brasil)](README.pt-BR.md) | [Español](README.es.md)

</div>

O diskpeek é um scanner de uso de disco rápido, nativo e multithread para
Windows e Linux. Ele mostra o tamanho total, as maiores pastas e arquivos de
primeiro nível e localiza pastas de cache como `node_modules` e ambientes
virtuais para ajudar você a liberar espaço.

No Windows, os tamanhos são lidos direto da entrada do diretório via
`FindFirstFileExW` (FFI do kernel32) — sem `stat` por arquivo. No Linux, o backend
Unix usa `std::fs`. A varredura é distribuída entre threads, então analisar um
perfil inteiro leva segundos.

## Principais recursos

- **Enumeração nativa** — no Windows, os tamanhos vêm de `WIN32_FIND_DATAW`; no
  Linux, o backend Unix usa `std::fs`.
- **Multithread** — os diretórios são consumidos de uma fila compartilhada por
  todos os núcleos da CPU.
- **Três relatórios** — `scan` (totais e as maiores pastas e arquivos), `big`
  (maiores arquivos) e `dirs` (pastas de cache por nome).
- **Seguro por padrão** — ignora reparse points como junctions do OneDrive e
  outros filesystems, e conta erros de acesso negado em vez de abortar.

## Desempenho

A mesma árvore é medida no Windows e dentro do WSL2, contra a ferramenta que um
usuário usaria em cada plataforma, nas formas serial e paralela:
`Get-ChildItem -Recurse` e um pool de runspaces no Windows; `find`/`du` e
`xargs -P` no Linux. Cada ferramenta rodou um aquecimento e cinco execuções
cronometradas, com a ordem rotacionada; as figuras mostram a mediana.

O conjunto de dados é uma árvore de projetos de 28,4 GB com 90.911 arquivos e
18.327 pastas, em um AMD Ryzen 7 5700X3D (8 núcleos / 16 threads), Windows 11 e
Ubuntu 24.04 no WSL2.

Comandos executados para cada relatório (`<root>` é a raiz do dataset):

| Relatório | diskpeek | baseline Windows | baseline Linux |
| --- | --- | --- | --- |
| `scan` | `diskpeek scan <root> --top 0` | `Get-ChildItem -Recurse` | `find <root> -xdev -printf '%y %s\n'` |
| `big` | `diskpeek big <root> --min 500MB --top 0` | mesma varredura, arquivos com 500 MB ou mais | `find <root> -xdev -type f -size +499M` |
| `dirs` | `diskpeek dirs <root> --names node_modules,venv,.venv --min 300MB` | mesma varredura mais o tamanho recursivo de cada pasta | `find <root> -xdev -type d -name ...` mais `du -sbx` |

A variante paralela executa os mesmos comandos divididos pelas pastas de topo.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-scan-dark.svg">
  <img src="assets/benchmark-scan.svg" alt="tempo do scan: diskpeek contra o baseline nativo no Windows e no Linux (WSL2), escala log, menor é melhor" width="760">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-big-dark.svg">
  <img src="assets/benchmark-big.svg" alt="tempo do big, arquivos com 500 MB ou mais: diskpeek contra o baseline nativo no Windows e no Linux (WSL2), escala log" width="760">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-dirs-dark.svg">
  <img src="assets/benchmark-dirs.svg" alt="tempo do dirs, pastas de cache com 300 MB ou mais: diskpeek contra o baseline nativo no Windows e no Linux (WSL2), escala log" width="760">
</picture>

<table>
<thead>
<tr><th>Plataforma</th><th>Ferramenta</th><th>Serial</th><th>Paralelo</th><th>Razão (serial / paralelo)</th></tr>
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

O WSL lê o disco do Windows via drvfs, que é mais lento que um filesystem
nativo, então as linhas do Linux medem o diskpeek no NTFS de dentro do WSL, e
não I/O nativo em ext4. Isso também limita o baseline paralelo no Linux: o
`xargs -P` quase não ajuda porque o gargalo é o drvfs, não a CPU. Nesse mount, o
`dirs` fica praticamente empatado com as ferramentas nativas (um pouco atrás).

A ferramenta mais popular de cada plataforma, medida na mesma árvore com o
mesmo protocolo (apenas `scan`):

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-tools-dark.svg">
  <img src="assets/benchmark-tools.svg" alt="tempo do scan: diskpeek contra o WizTree (sem e com MFT) no Windows e o ncdu no Linux (WSL2), escala log" width="760">
</picture>

| Plataforma | Ferramenta | diskpeek | ferramenta | Razão |
| --- | --- | --- | --- | --- |
| Windows | WizTree 4.34 (sem admin) | 323 ms (p95 344 ms) | 1,02 s (p95 1,02 s) | 3,1× |
| Windows | WizTree 4.34 (MFT, admin) | 323 ms (p95 344 ms) | 1,02 s (p95 1,03 s) | 3,2× |
| Linux (WSL2) | ncdu 1.19 | 33,3 s (p95 34,4 s) | 1m 56s (p95 1m 59s) | 3,5× |

O WizTree foi medido sem privilégios de administrador (varredura padrão) e com
privilégios (MFT do NTFS). Os dois modos incluem a exportação CSV, que domina
neste tamanho de árvore, então empatam; o diskpeek, que não gera exportação, é
cerca de 3× mais rápido que ambos. O ncdu roda com uma thread (padrão).

Reproduza com `powershell -ExecutionPolicy Bypass -File scripts/bench/run-windows.ps1`
e `bash scripts/bench/run-linux.sh`; veja `scripts/bench/README.md`.

## Como funciona

1. **Enumeração nativa** — no Windows, `FindFirstFileExW` com
   `FIND_FIRST_EX_LARGE_FETCH` devolve o tamanho dentro de `WIN32_FIND_DATAW`; no
   Linux, o backend Unix usa `std::fs`.
2. **Threads** — uma pilha compartilhada de diretórios é consumida por todos os
   núcleos, com um contador de pendências para encerrar.
3. **Reparse points** — junctions e symlinks são ignorados para evitar laços.
4. **Erros** — caminhos com acesso negado são contados, nunca fatais.
5. **Mounts** — no Linux, varreduras recursivas pulam outros filesystems (`st_dev`).

## Requisitos

- Windows 10 ou 11 (x64), ou Linux x86_64 (glibc).
- Rust com o alvo MSVC para builds Windows, ou GCC para builds Linux.
- Ferramentas de build C++ do Visual Studio 2022 para builds Windows.

## Instalação (Windows)

Uma linha com PowerShell 5.1 ou mais novo:

```powershell
irm https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/install.ps1 | iex
```

PowerShell 7 ou mais novo:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/install.ps1)))
```

O instalador coloca o `diskpeek.exe` em `%LOCALAPPDATA%\Programs\diskpeek` e
adiciona essa pasta ao PATH do usuário. Rode o `uninstall.ps1` da mesma forma
para remover.

## Instalação (Linux)

Linux x86_64 com glibc:

```bash
curl -fsSL https://raw.githubusercontent.com/gabrielSantosLima/diskpeek/main/install.sh | sh
```

O instalador coloca o `diskpeek` em `~/.local/bin` e mostra uma dica de PATH.
Defina `INSTALL_DIR` para escolher outro diretório.

Ou instale o pacote Debian da release:

```bash
sudo apt install ./diskpeek_*_amd64.deb
```

## Começando

Compile a partir do código-fonte no Windows:

```bat
build.bat
```

No Linux:

```bash
cargo build --release
```

O binário é gerado em `target\release\diskpeek.exe` no Windows e
`target/release/diskpeek` no Linux.

## Uso

```bash
# Tamanho total, maiores pastas de primeiro nível e maiores arquivos
diskpeek scan "C:\Users\me" --top 20

# Maiores arquivos acima de um tamanho mínimo
diskpeek big "C:\Users\me" --min 1GB --top 40

# Encontra pastas de cache por nome e mede o tamanho
diskpeek dirs "C:\Users\me" --names node_modules,venv --min 300MB
```

## Modo interativo

Execute `diskpeek` sem argumentos para abrir o navegador interativo. Ele começa
na pasta atual e é somente leitura.

```bash
diskpeek
```

| Tecla | Ação |
| --- | --- |
| `↑` / `↓` ou `j` / `k` | Mover a seleção |
| `Enter` / `→` | Abrir uma pasta |
| `Backspace` / `←` | Subir |
| `[` / `]` | Histórico para trás / frente |
| `s` | Medir a pasta atual (`Esc` cancela) |
| `/` | Filtro fuzzy |
| `h` | Mostrar ou ocultar itens ocultos |
| `o` | Alternar ordenação (tamanho, nome, modificado) |
| `~` | Ir para o home |
| `D` | Abrir local (drives, home, WSL) |
| `R` | Recarregar |
| `?` | Ajuda |
| `q` | Sair |

## Configuração

| Flag | Aplica-se a | Descrição |
| --- | --- | --- |
| `--top N` | `scan`, `big` | Quantidade de itens exibidos. |
| `--min SIZE` | `big`, `dirs` | Tamanho mínimo, por exemplo `200KB`, `50MB` ou `1GB`. |
| `--names LIST` | `dirs` | Nomes de pastas separados por vírgula. |
| `--case-sensitive` | `dirs` | Diferencia maiúsculas de minúsculas ao casar nomes. |
| `--threads N` | all | Threads de trabalho para o scan (0 = uma por núcleo). |

## Desenvolvimento

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Gere um binário de release com `cargo build --release`.

## Releases

As releases seguem Semantic Versioning e usam a versão da última tag `vX.Y.Z`.
As notas de release são geradas a partir de Conventional Commits por
`scripts/release-notes.mjs`, e o `diskpeek.exe` compilado é anexado à release.

```bash
gh workflow run release.yml -f bump=minor -f summary="..."
```

## Licença

Este projeto está licenciado sob a licença MIT. Veja o arquivo
[LICENSE](LICENSE) para mais detalhes.
