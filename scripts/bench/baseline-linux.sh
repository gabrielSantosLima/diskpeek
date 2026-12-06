#!/usr/bin/env bash
# Native Linux baseline for the diskpeek benchmarks.
#
# Uses the everyday tools (find, du) and mirrors diskpeek's mount skipping with
# -xdev. Used by run-linux.sh and runnable on its own:
#
#   bash scripts/bench/baseline-linux.sh scan /mnt/c/Users/<user>/projects
#
# The optional fifth argument selects the serial (default) or parallel variant.
# JOBS overrides the worker count of the parallel variant.
set -euo pipefail

command="${1:?usage: baseline-linux.sh scan|big|dirs <root> [min_mb] [names] [serial|parallel]}"
root="${2:?missing root}"
min_mb="${3:-500}"
names="${4:-node_modules,venv,.venv}"
mode="${5:-serial}"
jobs="${JOBS:-$(nproc)}"

min_bytes=$((min_mb * 1024 * 1024))

build_name_args() {
    args=()
    for name in ${names//,/ }; do
        if [ ${#args[@]} -gt 0 ]; then
            args+=(-o)
        fi
        args+=(-name "$name")
    done
}

case "$command" in
    scan)
        if [ "$mode" = "parallel" ]; then
            # One find per top-level entry, all running at the same time.
            read -r bytes files folders < <(
                find "$root" -mindepth 1 -maxdepth 1 -print0 2>/dev/null |
                    xargs -0 -r -P "$jobs" -n 1 bash -c \
                        'find "$1" -xdev -printf "%y %s\n" 2>/dev/null' _ |
                    awk '$1 == "f" { bytes += $2; files++ }
                         $1 == "d" { folders++ }
                         END { printf "%d %d %d\n", bytes, files, folders + 1 }' || true
            )
        else
            read -r bytes files folders < <(
                find "$root" -xdev -printf '%y %s\n' 2>/dev/null |
                    awk '$1 == "f" { bytes += $2; files++ }
                         $1 == "d" { folders++ }
                         END { printf "%d %d %d\n", bytes, files, folders }' || true
            )
        fi
        printf '{"bytes":%d,"files":%d,"folders":%d,"errors":0}\n' \
            "${bytes:-0}" "${files:-0}" "${folders:-0}"
        ;;
    big)
        if [ "$mode" = "parallel" ]; then
            read -r matches bytes < <(
                export DP_MIN="$((min_mb - 1))"
                find "$root" -mindepth 1 -maxdepth 1 -print0 2>/dev/null |
                    xargs -0 -r -P "$jobs" -n 1 bash -c \
                        'find "$1" -xdev -type f -size "+${DP_MIN}M" -printf "%s\n" 2>/dev/null' _ |
                    awk '{ matches++; bytes += $1 }
                         END { printf "%d %d\n", matches, bytes }' || true
            )
        else
            # -size +N with N = min-1 selects files of at least min MiB.
            read -r matches bytes < <(
                find "$root" -xdev -type f -size "+$((min_mb - 1))M" -printf '%s\n' 2>/dev/null |
                    awk '{ matches++; bytes += $1 }
                         END { printf "%d %d\n", matches, bytes }' || true
            )
        fi
        printf '{"matches":%d,"bytes":%d,"errors":0}\n' \
            "${matches:-0}" "${bytes:-0}"
        ;;
    dirs)
        build_name_args

        if [ "$mode" = "parallel" ]; then
            read -r matches bytes < <(
                export DP_NAMES="$names"
                find "$root" -mindepth 1 -maxdepth 1 -print0 2>/dev/null |
                    xargs -0 -r -P "$jobs" -n 1 bash -c '
                        set -f
                        IFS=, read -ra ns <<< "$DP_NAMES"
                        args=()
                        for n in "${ns[@]}"; do
                            if [ ${#args[@]} -gt 0 ]; then args+=(-o); fi
                            args+=(-name "$n")
                        done
                        find "$1" -xdev -type d \( "${args[@]}" \) -print0 2>/dev/null
                    ' _ |
                    xargs -0 -r -P "$jobs" -n 1 du -sbx 2>/dev/null |
                    awk -v min="$min_bytes" '$1 >= min { matches++; bytes += $1 }
                         END { printf "%d %d\n", matches, bytes }' || true
            )
        else
            matches=0
            bytes=0
            matched=()

            while IFS= read -r -d '' dir; do
                nested=0
                for seen in "${matched[@]:-}"; do
                    [ -n "$seen" ] || continue
                    case "$dir" in
                        "$seen"/*) nested=1; break ;;
                    esac
                done
                [ "$nested" -eq 1 ] && continue
                matched+=("$dir")

                size="$(du -sbx "$dir" 2>/dev/null | cut -f1)"
                size="${size:-0}"
                if [ "$size" -ge "$min_bytes" ]; then
                    matches=$((matches + 1))
                    bytes=$((bytes + size))
                fi
            done < <(
                find "$root" -xdev -type d \( "${args[@]}" \) -print0 2>/dev/null | sort -z
            )
        fi

        printf '{"matches":%d,"bytes":%d,"errors":0}\n' "$matches" "$bytes"
        ;;
    *)
        echo "unknown command: $command" >&2
        exit 2
        ;;
esac
