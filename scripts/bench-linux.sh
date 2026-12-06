#!/usr/bin/env bash
# Reproducible Linux/WSL benchmark for diskpeek.
# Usage: bash scripts/bench-linux.sh [binary] [root]
set -euo pipefail

BIN="${1:-./target/release/diskpeek}"
ROOT="${2:-$HOME}"

if [[ ! -x "$BIN" ]]; then
  echo "diskpeek binary not found at $BIN" >&2
  echo "Build it first: cargo build --release" >&2
  exit 1
fi

echo "diskpeek: $("$BIN" --version)"
echo "root:     $ROOT"
echo "threads:  $(nproc)"
echo

run() {
  local label="$1"
  shift
  local start end ms
  start=$(date +%s%N)
  "$BIN" "$@" >/tmp/diskpeek-bench.out 2>&1
  end=$(date +%s%N)
  ms=$(( (end - start) / 1000000 ))
  printf '%-44s %6d ms\n' "$label" "$ms"
  grep -E '^(Total|Files|Folders|Matches|Errors|Time)' /tmp/diskpeek-bench.out | sed 's/^/  /'
}

run "scan $ROOT --top 5" scan "$ROOT" --top 5
run "big $ROOT --min 500MB --top 5" big "$ROOT" --min 500MB --top 5
run "dirs $ROOT --min 300MB" dirs "$ROOT" --names node_modules,venv,.venv --min 300MB
