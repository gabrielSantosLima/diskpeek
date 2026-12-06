#!/usr/bin/env bash
# Benchmark diskpeek against the native Linux baseline (find/du).
#
# Runs one warmup per tool and then N measured iterations per command, always
# rotating the tool order, and writes a JSON file consumed by
# scripts/bench/chart.mjs.
#
# Usage:
#   bash scripts/bench/run-linux.sh [bin] [root]
#   BIN=./target/release/diskpeek ROOT=/mnt/c/Users/me/projects \
#     bash scripts/bench/run-linux.sh
#
# TOOLS selects what to measure:
#   all       diskpeek + serial baseline + parallel baseline (default)
#   serial    diskpeek + serial baseline
#   parallel  parallel baseline only, merged into the existing JSON
#   extra     popular third-party tools only (ncdu), merged into the existing JSON
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_dir/../.." && pwd)"

bin="${1:-${BIN:-$repo_root/target/release/diskpeek}}"
root="${2:-${ROOT:-/mnt/c/Users/limag/projects}}"
runs="${RUNS:-5}"
warmup="${WARMUP:-1}"
big_min="${BIG_MIN_MB:-500}"
dirs_min="${DIRS_MIN_MB:-300}"
names="${NAMES:-node_modules,venv,.venv}"
out="${OUT:-$repo_root/docs/benchmarks/results-linux.json}"
tools_mode="${TOOLS:-all}"

case "$tools_mode" in
    all) tools=(diskpeek baseline baseline_parallel) ;;
    serial) tools=(diskpeek baseline) ;;
    parallel) tools=(baseline_parallel) ;;
    extra) tools=(ncdu) ;;
    *)
        echo "invalid TOOLS: $tools_mode (use all, serial, parallel or extra)" >&2
        exit 2
        ;;
esac

if [ ! -x "$bin" ]; then
    echo "diskpeek binary not found at $bin" >&2
    echo "Build it first: cargo build --release" >&2
    exit 1
fi

if [ ! -d "$root" ]; then
    echo "root not found: $root" >&2
    exit 1
fi

if [[ " ${tools[*]} " == *" ncdu "* ]] && ! command -v ncdu >/dev/null 2>&1; then
    echo "ncdu is not installed. Install it first: apt install ncdu" >&2
    exit 1
fi

# Run the binary from ext4 so the drvfs mount does not add exec overhead.
work="$(mktemp -d "${TMPDIR:-/tmp}/diskpeek-bench.XXXXXX")"
trap 'rm -rf "$work"' EXIT
cp "$bin" "$work/diskpeek"
chmod +x "$work/diskpeek"
dp_bin="$work/diskpeek"

tmp_out="$work/out.txt"
last_ms=0
last_json=""
last_text=""

now_ms() {
    date +%s%3N
}

run_diskpeek() {
    local start end
    start="$(now_ms)"
    if ! "$dp_bin" "$@" >"$tmp_out" 2>&1; then
        cat "$tmp_out" >&2
        echo "diskpeek failed: $*" >&2
        exit 1
    fi
    end="$(now_ms)"
    last_ms=$((end - start))
    last_text="$(cat "$tmp_out")"
}

run_baseline() {
    local mode="$3" start end
    start="$(now_ms)"
    last_json="$(bash "$script_dir/baseline-linux.sh" "$1" "$root" "$2" "$names" "$mode")"
    end="$(now_ms)"
    last_ms=$((end - start))
}

run_ncdu() {
    local start end export="$work/ncdu.json"
    start="$(now_ms)"
    if ! ncdu -0 -x -o "$export" "$root" >/dev/null 2>&1; then
        echo "ncdu failed on $root" >&2
        exit 1
    fi
    end="$(now_ms)"
    last_ms=$((end - start))
    last_json="$(python3 "$script_dir/parse-ncdu.py" "$export")"
}

dp_field() {
    local label="$1" value
    value="$(sed -n "s/^${label} *: *\([0-9,]*\).*/\1/p" <<<"$last_text" | head -1 | tr -d ',')"
    printf '%s' "${value:-0}"
}

dp_bytes() {
    local value
    value="$(sed -n 's/.*(\([0-9]*\) bytes).*/\1/p' <<<"$last_text" | head -1)"
    printf '%s' "${value:-0}"
}

samples_file="$work/samples.tsv"
: >"$samples_file"

dataset_bytes=0
dataset_files=0
dataset_folders=0
dataset_errors=0

record() {
    printf '%s\t%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" "$5" >>"$samples_file"
}

measure_tool() {
    local tool="$1" ms result kind
    case "$tool" in
        diskpeek)
            run_diskpeek "${args[@]}"
            if [ "$cmd" = "scan" ]; then
                result="bytes=$(dp_bytes),files=$(dp_field Files),folders=$(dp_field Folders),errors=$(dp_field Errors)"
            else
                result="matches=$(dp_field Matches),errors=$(dp_field Errors)"
            fi
            kind=diskpeek
            ;;
        baseline)
            run_baseline "$cmd" "$min_mb" serial
            result="$(tr -d '\n' <<<"$last_json")"
            kind=baseline
            ;;
        baseline_parallel)
            run_baseline "$cmd" "$min_mb" parallel
            result="$(tr -d '\n' <<<"$last_json")"
            kind=baseline
            ;;
        ncdu)
            run_ncdu
            result="$(tr -d '\n' <<<"$last_json")"
            kind=external
            ;;
    esac
    record "$cmd" "$tool" "$kind" "$last_ms" "$result"
}

echo "diskpeek: $("$dp_bin" --version)"
echo "root:     $root"
echo "tools:    ${tools[*]}"
echo "protocol: $warmup warmup + $runs runs per tool"
echo ""

for cmd in scan big dirs; do
    if [ "$tools_mode" = "extra" ] && [ "$cmd" != "scan" ]; then
        continue
    fi
    case "$cmd" in
        scan) args=(scan "$root" --top 0); min_mb=0 ;;
        big) args=(big "$root" --min "${big_min}MB" --top 0); min_mb="$big_min" ;;
        dirs) args=(dirs "$root" --names "$names" --min "${dirs_min}MB"); min_mb="$dirs_min" ;;
    esac

    echo "[$cmd] warmup"
    for tool in "${tools[@]}"; do
        measure_tool "$tool"
        if [ "$cmd" = "scan" ] && [ "$tool" = "diskpeek" ]; then
            dataset_bytes="$(dp_bytes)"
            dataset_files="$(dp_field Files)"
            dataset_folders="$(dp_field Folders)"
            dataset_errors="$(dp_field Errors)"
        fi
    done

    for ((i = 0; i < runs; i++)); do
        line=""
        for ((k = 0; k < ${#tools[@]}; k++)); do
            tool="${tools[$(( (i + k) % ${#tools[@]} ))]}"
            measure_tool "$tool"
            line+=" | $tool ${last_ms} ms"
        done
        echo "  run $((i + 1))/$runs$line"
    done
    echo ""
done

cpu="$(lscpu 2>/dev/null | sed -n 's/^Model name: *//p' | head -1)"
cores="$(nproc)"
os_name="$(sed -n 's/^PRETTY_NAME="\(.*\)"/\1/p' /etc/os-release 2>/dev/null | head -1)"
kernel="$(uname -r)"

mkdir -p "$(dirname "$out")"

python3 - "$samples_file" "$out" "$root" "$dataset_bytes" "$dataset_files" "$dataset_folders" \
    "$dataset_errors" "$cpu" "$cores" "$os_name" "$kernel" "$warmup" "$runs" "$big_min" "$dirs_min" \
    "$names" "$tools_mode" <<'PY'
import datetime
import json
import os
import sys
from collections import OrderedDict

(samples_path, out_path, root, dbytes, dfiles, dfolders, derrors,
 cpu, cores, os_name, kernel, warmup, runs, big_min, dirs_min, names, tools_mode) = sys.argv[1:]

measured = OrderedDict()
for line in open(samples_path, encoding="utf-8"):
    line = line.rstrip("\n")
    if not line:
        continue
    cmd, tool, kind, ms, result = line.split("\t", 4)
    parsed = (json.loads(result) if result.startswith("{") else
              OrderedDict((k, int(v or 0)) for k, v in
                          (part.split("=", 1) for part in result.split(","))))
    entry = measured.setdefault(cmd, OrderedDict())
    slot = entry.setdefault(tool, OrderedDict(kind=kind, samplesMs=[]))
    slot["samplesMs"].append(int(ms))
    slot["result"] = parsed

arguments = OrderedDict(
    scan=f"scan {root} --top 0",
    big=f"big {root} --min {big_min}MB --top 0",
    dirs=f"dirs {root} --names {names} --min {dirs_min}MB",
)

host = OrderedDict(os=os_name, kernel=kernel, cpu=cpu, cores=int(cores))
protocol = OrderedDict(warmup=int(warmup), runs=int(runs),
                       metric="wall time in milliseconds, shell startup excluded")

doc = None
if os.path.exists(out_path):
    with open(out_path, encoding="utf-8") as handle:
        doc = json.load(handle, object_pairs_hook=OrderedDict)

if doc is None or tools_mode == "all":
    doc = OrderedDict(
        platform="linux",
        date=datetime.date.today().isoformat(),
        dataset=OrderedDict(root=root, bytes=int(dbytes), files=int(dfiles),
                            folders=int(dfolders), errors=int(derrors)),
        host=host,
        protocol=protocol,
        commands=OrderedDict(
            (name, OrderedDict(arguments=arguments[name], tools=OrderedDict()))
            for name in ("scan", "big", "dirs")
        ),
    )
else:
    doc["date"] = datetime.date.today().isoformat()
    doc["host"] = host
    doc["protocol"] = protocol
    if int(dbytes) > 0:
        doc["dataset"] = OrderedDict(root=root, bytes=int(dbytes), files=int(dfiles),
                                     folders=int(dfolders), errors=int(derrors))
    for name in ("scan", "big", "dirs"):
        doc["commands"].setdefault(name, OrderedDict(arguments=arguments[name], tools=OrderedDict()))

for cmd, tools in measured.items():
    entry = doc["commands"][cmd]
    entry["arguments"] = arguments[cmd]
    for tool, data in tools.items():
        entry["tools"][tool] = OrderedDict(
            kind=data["kind"], samplesMs=data["samplesMs"], result=data["result"])

with open(out_path, "w", encoding="utf-8") as handle:
    json.dump(doc, handle, indent=2)
    handle.write("\n")

print(f"wrote {out_path}")
PY
