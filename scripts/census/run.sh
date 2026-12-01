#!/usr/bin/env bash
# census — frozen 7zippy-vs-7zz comparison across silesia + squishy.
#
# One cell per corpus member per engine:
#   encode  matched settings (LZMA2, same dict size, one thread)
#   decode  "t" round-trip with CRC verification
# Plus cross-checks: each engine must successfully decode the other's archive.
#
# Output: $CENSUS_OUT/census.jsonl (one JSON object per line) and
#         $CENSUS_OUT/env.json    (hardware/software receipt).
# Postprocess with scripts/census/report.py.
#
# Env knobs:
#   CENSUS_OUT      default /tmp/7zippy-census
#   CENSUS_THREADS  threads recorded per cell (default: nproc)
#   CENSUS_MAX_MB   skip members larger than this (default 64)
#   CENSUS_LEVELS   7zz -mx levels, space separated (default: "5")
#   Z7ZIPPY         path to our CLI (default target/release/7zippy)
#   ZZ              path to 7zz (default vendor/bin/7zz, else PATH)

set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
OUT="${CENSUS_OUT:-/tmp/7zippy-census}"
CORPORA="${CORPORA_ROOT:-/tmp/7zippy-corpora}"
# Linux speaks nproc, macOS speaks sysctl.
cpu_count() { nproc 2>/dev/null || sysctl -n hw.ncpu; }
THREADS="${CENSUS_THREADS:-$(cpu_count)}"
MAX_MB="${CENSUS_MAX_MB:-64}"
LEVELS="${CENSUS_LEVELS:-5}"
Z7ZIPPY="${Z7ZIPPY:-$REPO/target/release/7zippy}"
ZZ="${ZZ:-$REPO/vendor/bin/7zz}"
command -v "$ZZ" >/dev/null 2>&1 || ZZ="$(command -v 7zz || command -v 7z)"

DICT="1m"   # matched dictionary size (-binary 7zz -md=$DICT ↔ ours -mlzma2:$DICT)
JSONL="$OUT/census.jsonl"
ENVF="$OUT/env.json"

mkdir -p "$OUT"
: > "$JSONL"

commit=$(git -C "$REPO" rev-parse HEAD)
arch=$(uname -m)
kernel=$(uname -r)
# CPU model: lscpu on Linux, sysctl on macOS; receipt tolerates "unknown".
cpu=$(lscpu 2>/dev/null | awk -F': *' '/Model name/ {print $2; exit}') || true
if [ -z "$cpu" ]; then
    cpu=$(sysctl -n machdep.cpu.brand_string 2>/dev/null || echo unknown)
fi
cores=$(cpu_count)
zz_ver=$("$ZZ" 2>&1 | grep -F "7-Zip" | head -1 || true)
zip_ver=$("$Z7ZIPPY" --version)

cat > "$ENVF" <<EOF
{
  "commit": "$commit",
  "dirty": "$(git -C "$REPO" status --porcelain | wc -l)",
  "arch": "$arch",
  "kernel": "$kernel",
  "cpu": "$cpu",
  "cores": $cores,
  "threads_recorded": $THREADS,
  "dict": "$DICT",
  "levels": [$LEVELS],
  "7zz": "$zz_ver",
  "7zippy": "$zip_ver",
  "date": "$(date -Iseconds 2>/dev/null || date '+%Y-%m-%dT%H:%M:%S%z')"
}
EOF
echo "== census env: $(tr -d '\n' < "$ENVF")"

need_bytes() { stat -c %s "$1" 2>/dev/null || stat -f %z "$1"; }

# Nanosecond timestamps: GNU date has %N, BSD date prints a literal "N"
# (and exits 0), so quality-check the output — anything non-numeric falls
# back to python3's time.time_ns().
now_ns() {
    local t
    t="$(date +%s%N 2>/dev/null)"
    case "$t" in
        *[!0-9]*) python3 -c 'import time; print(time.time_ns())' ;;
        '') python3 -c 'import time; print(time.time_ns())' ;;
        *) printf '%s\n' "$t" ;;
    esac
}

# Median-of-N timing (CENSUS_REPEAT, default 1): single-shot wall times on a
# shared box bounce ±6%, which used to bury real moves; the receipt's rows
# get the same discipline criterion gives benches.
timed() {
    local r median=() t0 t1
    for _ in $(seq 1 "${CENSUS_REPEAT:-1}"); do
        t0=$(now_ns)
        "$@" >/dev/null 2>"$OUT/last-err"
        t1=$(now_ns)
        median+=($((t1 - t0)))
    done
    printf '%s\n' "${median[@]}" | sort -n | awk '{a[NR]=$1} END {print a[int((NR+1)/2)]}'
}

row() { echo "$1" >> "$JSONL"; }

# Corpus: silesia members (staged by corpora/Makefile) + squishy members
# (staged by corpora/stage_squishy.py), capped at CENSUS_MAX_MB.
collect() {
    if [ -d "$CORPORA/silesia" ]; then
        for f in "$CORPORA"/silesia/*; do
            [ -f "$f" ] && printf '%s\t%s\n' silesia "$f"
        done
    fi
    if [ -d "$CORPORA/squishy" ]; then
        for f in "$CORPORA"/squishy/*; do
            [ -f "$f" ] && printf '%s\t%s\n' squishy "$f"
        done
    fi
}

WORK="$OUT/work"
mkdir -p "$WORK"
ENGINE=1

for level in $LEVELS; do
  collect | sort |
  while IFS=$'\t' read -r corpus src; do
    [ -f "$src" ] || continue
    sz=$(need_bytes "$src")
    if [ $sz -gt $((MAX_MB * 1024 * 1024)) ]; then
        echo "  [skip] $corpus/$(basename "$src") (${sz}B > ${MAX_MB}MB)"
        continue
    fi
    mem="${corpus}/$(basename "$src")"

    c7zz7z="$WORK/i.7z"
    cus7z="$WORK/u.7z"
    rm -f "$c7zz7z" "$cus7z"

    # ── encode: same algorithm (LZMA2), same dict, one thread ──────────────
    t_c7zz=$(timed "$ZZ" a -t7z -m0=lzma2 -md=$DICT -mmt=1 -mx=$level "$c7zz7z" "$src") || {
        row "{\"corpus\":\"$mem\",\"kind\":\"encode_7zz\",\"level\":$level,\"status\":\"FAIL\"}"
        echo "  [FAIL] 7zz encode $mem"; continue; }
    s7zz=$(need_bytes "$c7zz7z")

    t_cus=$(timed "$Z7ZIPPY" a -mlzma2:$DICT "$cus7z" "$src") || {
        row "{\"corpus\":\"$mem\",\"kind\":\"encode_us\",\"level\":$level,\"status\":\"FAIL\"}"
        echo "  [FAIL] our encode $mem"; continue; }
    sus=$(need_bytes "$cus7z")

    # ── decode (t = extract + CRC) ────────────────────────────────────────
    # 7zz decode: measure each thread count (LZMA2 container parallelism).
    # our decode: folder-serial in Phase 1, so a single thread:1 row is honest.
    for t in $(seq 1 $THREADS); do
        t_d7zz=$(timed "$ZZ" t -mmt=$t "$c7zz7z") && st=ok || st=FAIL
        row "{\"corpus\":\"$mem\",\"kind\":\"decode_7zz\",\"level\":$level,\"thread\":$t,\"ns\":$t_d7zz,\"status\":\"$st\",\"bytes_out\":$sz,\"bytes_in\":$s7zz}"
    done
    t_dus=$(timed "$Z7ZIPPY" t "$cus7z") && st=ok || st=FAIL
    row "{\"corpus\":\"$mem\",\"kind\":\"decode_us\",\"level\":$level,\"thread\":1,\"ns\":$t_dus,\"status\":\"$st\",\"bytes_out\":$sz,\"bytes_in\":$sus}"

    # ── encode rows ────────────────────────────────────────────────────────
    row "{\"corpus\":\"$mem\",\"kind\":\"encode_7zz\",\"level\":$level,\"thread\":1,\"ns\":$t_c7zz,\"status\":\"ok\",\"bytes_out\":$s7zz,\"bytes_in\":$sz}"
    row "{\"corpus\":\"$mem\",\"kind\":\"encode_us\",\"level\":$level,\"thread\":1,\"ns\":$t_cus,\"status\":\"ok\",\"bytes_out\":$sus,\"bytes_in\":$sz}"

    # ── cross-checks: interop both directions ──────────────────────────────
    "$ZZ" t "$cus7z" >/dev/null 2>&1 && xc=ok || xc=FAIL
    row "{\"corpus\":\"$mem\",\"kind\":\"cross_7zz_reads_us\",\"level\":$level,\"status\":\"$xc\"}"
    "$Z7ZIPPY" t "$c7zz7z" >/dev/null 2>&1 && xc=ok || xc=FAIL
    row "{\"corpus\":\"$mem\",\"kind\":\"cross_us_reads_7zz\",\"level\":$level,\"status\":\"$xc\"}"

    echo "  [cell] $mem  in=$sz  7zz=$s7zz  us=$sus  enc 7zz/us: $t_c7zz/$t_cus ns  dec: $t_d7zz/$t_dus ns"
  done
done

# ── optional: thread-scaling fan-out cell (CENSUS_MULTI=1) ────────────────
# One multi-file archive per engine; encode wall measured per CPU count.
# Linux-only taskset cap: available_parallelism honors the affinity mask,
# so `-c 0-(t-1)` gives an honest 1..N-core curve for both engines (ours
# via the CLI's encode fan-out, 7zz via -mmt). Guarded so the per-member
# census runs stay byte-identical when the cell is off.
if [ "${CENSUS_MULTI:-0}" = "1" ] && command -v taskset >/dev/null 2>&1; then
  MULTI_IN="$WORK/multi-in"
  mkdir -p "$MULTI_IN"
  n_multi=0
  multi_bytes=0
  collect | sort | while IFS=$'\t' read -r corpus src; do
    [ -f "$src" ] || continue
    printf '%s\t%s\n' "$(need_bytes "$src")" "$src"
  done | sort -n | head -8 | while IFS=$'\t' read -r _sz src; do
    cp "$src" "$MULTI_IN/$(basename "$src")" 2>/dev/null || true
  done
  n_multi=$(ls "$MULTI_IN" 2>/dev/null | wc -l | tr -d ' ')
  if [ "$n_multi" -ge 4 ]; then
    mf="fanout/${n_multi}files"
    in_sum=0
    for f in "$MULTI_IN"/*; do
        bs=$(need_bytes "$f")
        multi_bytes=$((multi_bytes + bs))
    done
    echo "  [bundle] $MULTI_IN: $n_multi files, ${multi_bytes}B"
    for t in $(seq 1 $THREADS); do
        mask="0-$((t-1))"
        f7zz="$WORK/multi.7zz.7z"
        fus="$WORK/multi.us.7z"
        rm -f "$f7zz" "$fus"
        tf7zz=$(timed taskset -c "$mask" "$ZZ" a -t7z -m0=lzma2 -md=$DICT -mmt=$t -mx=$level "$f7zz" "$MULTI_IN") \
          && st7=ok || st7=FAIL
        sf7zz=$(need_bytes "$f7zz" 2>/dev/null || echo 0)
        row "{\"corpus\":\"$mf\",\"kind\":\"encode_threadscal_7zz\",\"level\":$level,\"thread\":$t,\"ns\":$tf7zz,\"status\":\"$st7\",\"bytes_out\":$sf7zz,\"bytes_in\":$multi_bytes}"
        # Our fan-out cell rides xzippy's chunk-parallel LZMA2 encode
        # (xzippy #11): same taskset cap for both engines, but ours also
        # threads INSIDE each file through XZIPPY_PAR_THREADS, matching
        # what 7zz's -mmt does. Knob-off stays byte-identical legacy.
        tfus=$(timed env XZIPPY_PAR_THREADS=$t XZIPPY_PAR_CHUNK=3145728 \
              taskset -c "$mask" "$Z7ZIPPY" a -mlzma2:$DICT "$fus" "$MULTI_IN"/*) \
          && stu=ok || stu=FAIL
        sfus=$(need_bytes "$fus" 2>/dev/null || echo 0)
        row "{\"corpus\":\"$mf\",\"kind\":\"encode_threadscal_us\",\"level\":$level,\"thread\":$t,\"ns\":$tfus,\"status\":\"$stu\",\"bytes_out\":$sfus,\"bytes_in\":$multi_bytes}"
        echo "    [t=$t] 7zz=$tf7zz ns ($st7)  us=$tfus ns ($stu)"
    done
    # decode + interop on the full-width configs (one row each).
    mb=$THREADS
    t_d7zz=$(timed taskset -c "0-$((mb-1))" "$ZZ" t -mmt=$mb "$f7zz") && st=ok || st=FAIL
    row "{\"corpus\":\"$mf\",\"kind\":\"decode_threadscal_7zz\",\"level\":$level,\"thread\":$mb,\"ns\":$t_d7zz,\"status\":\"$st\",\"bytes_out\":$multi_bytes,\"bytes_in\":$sf7zz}"
    t_dus=$(timed taskset -c "0-$((mb-1))" "$Z7ZIPPY" t "$fus") && st=ok || st=FAIL
    row "{\"corpus\":\"$mf\",\"kind\":\"decode_threadscal_us\",\"level\":$level,\"thread\":$mb,\"ns\":$t_dus,\"status\":\"$st\",\"bytes_out\":$multi_bytes,\"bytes_in\":$sfus}"
    "$ZZ" t "$fus" >/dev/null 2>&1 && xc=ok || xc=FAIL
    row "{\"corpus\":\"$mf\",\"kind\":\"cross_7zz_reads_us\",\"level\":$level,\"status\":\"$xc\"}"
    "$Z7ZIPPY" t "$f7zz" >/dev/null 2>&1 && xc=ok || xc=FAIL
    row "{\"corpus\":\"$mf\",\"kind\":\"cross_us_reads_7zz\",\"level\":$level,\"status\":\"$xc\"}"
  else
    echo "  [bundle skip] fewer than 4 staged members — no thread-scaling cell"
  fi
fi

echo "census complete -> $JSONL"
