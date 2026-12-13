#!/usr/bin/env bash
# Delta decode hop attribution probe (mission jza-dz-decode-1, rule 1 + rule 2).
#
# For a few census members, build both 7zz-written folders — the plain
# LZMA2 twin and the `-m0=delta:4 -m1=lzma2` lane archive — over the SAME
# member bytes, then time each engine's `t` on both. The delta-lane minus
# lzma2-lane increment per engine is the decode hop the lane adds (7zz's
# scalar delta pass vs ours: LZMA2 hop + delta hop + wiring).
#
# Median-of-5 interleaved legs via scripts/census/run.sh's own repeat rule.
# Run under the fleet bench lock. Usage: delta_hop_probe.sh <dst-dir>
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
CORPORA="${CORPORA_ROOT:-/tmp/7zippy-corpora}"
DST="${1:?dst dir}"
US="$REPO/target/release/7zippy"
ZZ_DISTRO="$(command -v 7zz || echo /usr/lib/7zip/7zz)"
ZZ="$REPO/vendor/bin/7zz"
command -v "$ZZ" >/dev/null 2>&1 || ZZ="$ZZ_DISTRO"

mkdir -p "$DST"
rep=5
med() { sort -n | awk '{a[NR]=$1} END { if (NR % 2) print a[(NR+1)/2]; else print a[NR/2+1] }'; }
probe_member() { # $1 member path
    local mem="$1" base name
    base=$(basename "$mem"); name=${base%.*}
    for lane in lzma2 delta; do
        if [ "$lane" = lzma2 ]; then
            "$ZZ" a -t7z -m0=lzma2 -md=1m -mmt=1 -mx=5 "$DST/$name-$lane.7z" "$mem" >/dev/null
        else
            "$ZZ" a -t7z -m0=delta:4 -m1=lzma2 -mmt=1 -mx=5 "$DST/$name-$lane.7z" "$mem" >/dev/null
        fi
    done
    for who in us 7zz; do
        for lane in lzma2 delta; do
            local bin=($US t) eng=7zippy
            [ "$who" = 7zz ] && { bin=("$ZZ" t); eng=7zz; }
            local ts=()
            for _ in $(seq 1 $rep); do
                t0=$(date +%s%N 2>/dev/null || python3 -c 'import time; print(time.time_ns())')
                "${bin[@]}" "$DST/$name-$lane.7z" >/dev/null 2>&1
                t1=$(date +%s%N 2>/dev/null || python3 -c 'import time; print(time.time_ns())')
                ts+=($((t1 - t0)))
            done
            printf '%s\t%s\t%s\t%s\n' "$name" "$eng" "$lane" "$(printf '%s\n' "${ts[@]}" | med)"
        done
    done
}

for m in "$CORPORA"/silesia/ooffice "$CORPORA"/squishy/data.json \
         "$CORPORA"/squishy/movie.mp4 "$CORPORA"/squishy/photo.jpg \
         "$CORPORA"/silesia/sao "$CORPORA"/silesia/nci; do
    [ -f "$m" ] && probe_member "$m"
done
