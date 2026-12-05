#!/usr/bin/env bash
# chain_ab.sh — the sibling-coder chain hook's encode A/B (perf/chain-encode-all).
#
# The 8-member census bundle (the 8 smallest silesia+squishy members —
# armexe.elf, winexe.exe and the minjs/class-bytecode duty shapes among
# them) encoded through the SAME 7zippy CLI under two routes:
#
#   us-serial  knob off: taskset 4 CPUs, the per-file fan-out — each file's
#              chain encode = filter once + one LZMA2 encode call (the
#              serial chain route ChainCoder keeps for the knob-off budget).
#   us-queue   knob on: XZIPPY_PAR_THREADS=4 XZIPPY_PAR_CHUNK=3145728 —
#              the chain's encode_all owns the budget: per-fragment head
#              filters inside the fragment pool, the filtered fragments
#              through xzippy's cross-file fragment queue.
#
# Engine reference rows on the same bundle at the same taskset cap:
#   7zz-lzma2    7zz a -m0=lzma2 -md=1m -mmt=<cpus> -mx=5
#   7zz-chain-*  7zz a -m0=<filter> -m1=lzma2:d=1m -mmt=<cpus> -mx=5
#
# Discipline: median-of-3 INTERLEAVED runs per route (A B B A A B per
# window, cancelling box drift), two windows per shape; each window's row
# carries both medians. Decision row per shape: us-queue wall vs us-serial
# wall at the same budget — the campaign boundary is ≥ +10% encode wall.
#
# Output: $AB_OUT/chain_ab.jsonl (one row per measurement) + stdout table.
# Env: AB_OUT (default /tmp/7zippy-chain-ab), Z7ZIPPY, ZZ, CORPORA_ROOT,
#      BUNDLE_CPUS (default 4), CHAIN_CHUNK (default 3145728, the census
#      bundle cell's own value).

set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT="${AB_OUT:-/tmp/7zippy-chain-ab}"
CORPORA="${CORPORA_ROOT:-/tmp/7zippy-corpora}"
CPUS="${BUNDLE_CPUS:-4}"
CHUNK="${CHAIN_CHUNK:-3145728}"
Z7ZIPPY="${Z7ZIPPY:-$REPO/target/release/7zippy}"
ZZ_DEFAULT="$REPO/vendor/bin/7zz"
ZZ="${ZZ:-$ZZ_DEFAULT}"
if ! command -v "$ZZ" >/dev/null 2>&1; then
    ZZ="$(command -v 7zz 2>/dev/null || command -v 7z 2>/dev/null || echo "$ZZ_DEFAULT")" || true
    if [ ! -x "$ZZ" ]; then
        echo "chain_ab.sh: no 7zz found (looked at $ZZ_DEFAULT, PATH's 7zz/7z)" >&2
        exit 1
    fi
fi
JSONL="$OUT/chain_ab.jsonl"
WORK="$OUT/work"
mkdir -p "$WORK"
: > "$JSONL"

row() { echo "$1" >> "$JSONL"; }
need_bytes() { stat -c %s "$1" 2>/dev/null || stat -f %z "$1"; }
now_ns() {
    local t
    t="$(date +%s%N 2>/dev/null)"
    case "$t" in
        *[!0-9]*|'') python3 -c 'import time; print(time.time_ns())' ;;
        *) printf '%s\n' "$t" ;;
    esac
}
median() { printf '%s\n' "$@" | sort -n | awk '{a[NR]=$1} END {print a[int((NR+1)/2)]}'; }

commit=$(git -C "$REPO" rev-parse HEAD)
dirty=$(git -C "$REPO" status --porcelain | wc -l | tr -d ' ')

# ── the bundle: the 8 smallest corpus members (the census bundler's rule) ───
BUNDLE="$WORK/multi-in"
rm -rf "$BUNDLE"; mkdir -p "$BUNDLE"
for f in "$CORPORA"/silesia/* "$CORPORA"/squishy/*; do
    [ -f "$f" ] && printf '%s\t%s\n' "$(need_bytes "$f")" "$f"
done | sort -n | head -8 | while IFS=$'\t' read -r _sz src; do
    cp "$src" "$BUNDLE/$(basename "$src")" 2>/dev/null || true
done
n_files=$(ls "$BUNDLE" 2>/dev/null | wc -l | tr -d ' ')
if [ "$n_files" -lt 4 ]; then
    echo "bundle too small ($n_files files) — stage corpora first (make corpora)" >&2
    exit 1
fi
total_in=0
for f in "$BUNDLE"/*; do total_in=$((total_in + $(need_bytes "$f"))); done
echo "== bundle $BUNDLE: $n_files files, ${total_in}B ($(ls "$BUNDLE" | tr '\n' ' '))"
echo "== engines: us=$("$Z7ZIPPY" --version) | $("$ZZ" 2>&1 | grep -F "7-Zip" | head -1)"
echo "== $(date -Iseconds) commit=$commit dirty=$dirty"
echo

MASK="0-$((CPUS-1))"

# One timed CLI encode of the bundle; echoes (wall_ns, out_bytes).
us_run() {
    local knob="$1" m0="$2" out7z="$3" t0 t1
    t0=$(now_ns)
    if [ "$knob" = "queue" ]; then
        env XZIPPY_PAR_THREADS="$CPUS" XZIPPY_PAR_CHUNK="$CHUNK" \
            taskset -c "$MASK" "$Z7ZIPPY" a -m0="$m0" -m1=lzma2:1m \
            "$out7z" "$BUNDLE"/* >/dev/null 2>"$OUT/err"
    else
        env -u XZIPPY_PAR_THREADS -u XZIPPY_PAR_CHUNK \
            taskset -c "$MASK" "$Z7ZIPPY" a -m0="$m0" -m1=lzma2:1m \
            "$out7z" "$BUNDLE"/* >/dev/null 2>"$OUT/err"
    fi
    t1=$(now_ns)
    echo "$((t1 - t0)) $(need_bytes "$out7z" 2>/dev/null || echo 0)"
}

# ── the chain shapes under test: [BCJ lane] → [LZMA2:1m] ────────────────────
for M0 in arm bcj; do
    echo "== shape: -m0=$M0 -m1=lzma2:1m (taskset -c $MASK)"
    serial_samples=()
    queue_samples=()
    for window in 1 2; do
        # Interleaved sample order per window (A B B A A B).
        for leg in serial queue queue serial serial queue; do
            read -r ns out_bytes < <(us_run "$leg" "$M0" "$WORK/us-$M0.$window.$leg.$RANDOM.7z")
            row "{\"recipe\":\"-$M0\",\"route\":\"us-$leg\",\"window\":$window,\"ns\":$ns,\"bytes_out\":$out_bytes,\"bytes_in\":$total_in,\"thread_count\":$CPUS,\"chunk\":$CHUNK,\"commit\":\"$commit\",\"dirty\":$dirty}"
            case "$leg" in
                serial) serial_samples+=($ns) ;;
                queue)  queue_samples+=($ns) ;;
            esac
        done
        s_med=$(median "${serial_samples[@]: -3}")
        q_med=$(median "${queue_samples[@]: -3}")
        fast=$(( (s_med - q_med) * 100 / s_med ))
        row "{\"recipe\":\"-$M0\",\"route\":\"window_median\",\"window\":$window,\"serial_ns\":$s_med,\"queue_ns\":$q_med,\"queue_vs_serial_pct\":-$fast}"
        printf '  window %d: serial %8d ns  queue %8d ns  ->  queue is %d%% earlier\n' \
            "$window" "$s_med" "$q_med" "$fast"
    done

    # Interop: 7zz must read the queue-route archive either way.
    "$ZZ" t "$WORK/us-$M0.1.queue."*.7z >/dev/null 2>&1 && xc=ok || xc=FAIL
    row "{\"recipe\":\"-$M0\",\"route\":\"cross_7zz_reads_us_queue\",\"status\":\"$xc\"}"
    printf '  interop: 7zz t on the queue-route archive: %s\n' "$xc"
    echo
done

# ── the engine reference rows on the same bundle, same taskset cap ──────────
zz_ref() {
    local label="$1"; shift
    local t0 t1 out_bytes
    t0=$(now_ns)
    taskset -c "$MASK" "$ZZ" a -t7z "$@" -mmt="$CPUS" "$WORK/$label.7z" \
        "$BUNDLE"/* >/dev/null 2>"$OUT/err"
    t1=$(now_ns)
    out_bytes=$(need_bytes "$WORK/$label.7z" 2>/dev/null || echo 0)
    row "{\"recipe\":\"7zz\",\"route\":\"$label\",\"ns\":$((t1 - t0)),\"bytes_out\":$out_bytes,\"bytes_in\":$total_in,\"thread_count\":$CPUS,\"commit\":\"$commit\",\"dirty\":$dirty}"
    printf '== 7zz ref %-14s %8d ns  out=%sB  (%s)\n' \
        "$label" "$((t1 - t0))" "$out_bytes" "$*"
}
zz_ref 7zz-lzma2 -m0=lzma2 -md=1m -mx=5
zz_ref 7zz-chain-arm -m0=arm -m1=lzma2:d=1m -mx=5
zz_ref 7zz-chain-bcj -m0=bcj -m1=lzma2:d=1m -mx=5

echo
echo "== JSONL: $JSONL"
