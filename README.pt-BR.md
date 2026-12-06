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

Medido em um perfil de 463 GB com cerca de 1,8 milhão de arquivos em um AMD Ryzen 7 5700X3D (8 núcleos / 16 threads):

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmark-dark.svg">
  <img src="assets/benchmark.svg" alt="Tempo de varredura em segundos: stat por arquivo cerca de 209 s, PowerShell nativo cerca de 34 s, Rust nativo cerca de 6,4 s, em um AMD Ryzen 7 5700X3D (8 núcleos / 16 threads)" width="640">
</picture>

### Linux (WSL2)

Medido dentro do Ubuntu 24.04 no WSL2 (Rust 1.89) no mesmo AMD Ryzen 7 5700X3D
(8 núcleos / 16 threads). Este é um conjunto de dados diferente do perfil
Windows acima:

| Comando | Escopo | Tempo |
| --- | --- | --- |
| `diskpeek scan / --top 5` | 13,6 GB, 324.984 arquivos, 26.061 pastas (mounts ignorados) | 0,76 s |
| `diskpeek scan /home/<user> --top 5` | 6,0 GB, 123.270 arquivos, 13.700 pastas | 0,42 s |
| `diskpeek big /home/<user> --min 500MB --top 5` | 6,0 GB | 0,07 s |
| `diskpeek dirs /home/<user> --names node_modules,venv,.venv --min 300MB` | 6,0 GB | 0,08 s |

Reproduza com `bash scripts/bench-linux.sh`.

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
