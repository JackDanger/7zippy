#!/usr/bin/env bash
# census — frozen 7zippy-vs-7zz comparison across silesia + squishy.
#
# One cell per corpus member per engine:
#   encode  matched settings (LZMA2, same dict size, one thread)
#   decode  "t" round-trip with CRC verification
# Plus cross-checks: each engine must successfully decode the other's archive.
#
# Codec-breadth extension (v19, actions ADVERSARIAL_REVIEW.md F3 / F2 / F14 +
# F28 / F8-R4): setting CENSUS_CODECS (default "lzma2", i.e. the v18 lanes)
# turns on the extended census:
#
#   per-codec wall cells (F3: the 8 non-LZMA2 codecs had zero wall cells):
#   one lane per coder in the list, matched settings through the pairs
#     ours    `-m<method>[:<dict>]`     (src/cli.rs make_coder grammar)
#     7zz     `-m0=<method[:dict]>`     (props pinned to the same settings)
#   each lane emits encode_<codec>_us / encode_<codec>_7zz,
#   decode_<codec>_us / decode_<codec>_7zz rows + cross-check byte-exact
#   rows (each engine extracts the other's archive, diff -r against a truth
#   copy of the member). Lanes the CLI cannot encode through the one
#   production path (delta, bcj_x86, aes_lzma2 — no filter-chain or AES
#   folder-encode route in `a`, F22) ride 7zz-written archives and measure
#   the decode side; their us-encode cell simply does not exist (absence is
#   the receipt's record — env.json's codec_writers table).
#
#   x walls (F2: every census decode wall was a `t` wall): an
#   extract-to-disk wall row (`x`) for both engines, alongside `t`, on the
#   LZMA2 lane and every codec lane. Receipt semantics note (F20): `7zippy x`
#   does NOT verify SubStreams CRCs (src/cli.rs::cmd_extract — the only CLI
#   CRC gate is cmd_test), `7zz x` does; the x rows carry the untimed
#   byte-exactness verdict in an `exact` field instead.
#
#   The chain lanes (#71) are writer lanes on BOTH engines: the chain
#   encode_all route composes the head filter under one LZMA2 coder, and
#   the generic bond-graph decode reads either engine's two-coder folder.
#
#   CENSUS_REPEAT / member cap / lane metadata / sibling-crate heads are
#   recorded in env.json so the receipt can self-certify (F14/F28).
#
#   CENSUS_LARGE_MB opens the large-member tier as a second sweep over
#   members >= the cap (tool.bin / monorepo.tar / data.sqlite /
#   weights.safetensors under the shipped caps), same lanes, corpus rows
#   prefixed `large/` (F8/F25 slot: per-member decode at scale).
#
# With CENSUS_CODECS unset the harness is the v18 shape: the LZMA2 cells and
# rows are byte-identical (no x rows, no codec lanes, no large tier).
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
#   CENSUS_CODECS   codec lanes, space separated (default: "lzma2").
#                   Merely SETTING the var turns on the extended census;
#                   known lanes: lzma ppmd bzip2 deflate deflate64 delta
#                   bcj_x86 aes_lzma2 chain_arm chain_bcj chain_delta.
#                   An unknown name records clean FAIL rows for that lane
#                   and does not stop the sweep. The chain lanes are
#                   writer lanes on both engines since #71 (chain
#                   encode_all): a two-coder `-m0=<filter> -m1=lzma2`
#                   folder per member.
#   CENSUS_CHAIN_MULTI  1 = chain thread-scaling cell (`-m0=<filter>
#                   -m1=lzma2` fan-out over the 8 smallest members,
#                   both lanes arm and bcj) alongside the LZMA2 one.
#   CENSUS_REPEAT   repeats per timed call; median-of-N is the row value
#                   (default 1; recorded in env.json)
#   CENSUS_LARGE_MB large-member tier cap (default: unset/0 = tier off)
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
REPEAT="${CENSUS_REPEAT:-1}"
CODECS="${CENSUS_CODECS:-lzma2}"

# Validate the lane names up front: an unknown codec used to land a clean
# FAIL row per member plus a receipt Failure section entry (60 rows when the
# xz lane name slipped into the list — round-9's receipt). Warn once, drop.
# Supported lanes: the main-table lzma2 + both writers' grammars + the
# decode-only riders. Streaming containers like .xz are NOT 7z coder lanes —
# the external-format speed is the sibling crate's own benchmark.
for c in $CODECS; do
  case "$c" in
    lzma2|lzma|ppmd|bzip2|deflate|deflate64|chain_arm|chain_bcj|chain_delta|aes_lzma2|delta|bcj_x86) ;;
    *)
      echo "  [skip] CENSUS_CODECS entry [$c] is not a 7z coder lane — nothing like it in -m grammar; dropped"
      CODECS=$(echo " $CODECS " | tr ' ' '\n' | grep -vx "$c" | tr '\n' ' ' | sed 's/^ //;s/ $//')
      ;;
  esac
done
[ -n "$CODECS" ] || CODECS=lzma2
LARGE_MB="${CENSUS_LARGE_MB:-0}"
CHAIN_MULTI="${CENSUS_CHAIN_MULTI:-0}"
Z7ZIPPY="${Z7ZIPPY:-$REPO/target/release/7zippy}"
ZZ="${ZZ:-$REPO/vendor/bin/7zz}"
command -v "$ZZ" >/dev/null 2>&1 || ZZ="$(command -v 7zz || command -v 7z)"

# Extended census engages whenever CENSUS_CODECS was set at all; unsetting
# it keeps the v18 shape byte-for-byte.
if [ -z "${CENSUS_CODECS+x}" ]; then EXTENDED=0; else EXTENDED=1; fi

DICT="1m"   # matched dictionary size (-binary 7zz -md=$DICT ↔ ours -mlzma2:$DICT)
AES_PASS="7zippy-census"   # AES lane password (data encryption only; recorded in env.json)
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

# Receipt metadata the review flagged missing (F14/F28): repeat count,
# member cap, lane list + who writes each folder, and the sibling-crate
# HEADs this build rides (path deps ../<crate>).
_codecs_csv="$(echo "$CODECS" | sed -E 's/[[:space:]]+/ /g; s/^ +//; s/ +$//; s/ /","/g')"
codecs_json="[\"${_codecs_csv}\"]"
sibling_heads="{"
sibling_src_trees="{"
for s in lazippy lazippier bzippy2 pippyzippy jumpzippy jumpzippier deltazippy lockzippy; do
    srcdir="$REPO/../$s"
    h="$(git -C "$srcdir" rev-parse --short HEAD 2>/dev/null || true)"
    if [ -z "$h" ]; then
        # Not a git checkout (the sibling crates ride plain directories
        # when scripts/checkout_siblings.sh hasn't cloned them): the
        # crate's declared version is the next-best lineage line — the
        # census binary literally links that tree, so "absent" would
        # under-record what the walls ride (adversarial review F46). A
        # sibling's dirty worktree can also carry unmerged campaign
        # commits (round 6's F56/F55 found the links riding one), so the
        # hash of the actual src tree rides beside every head.
        h="v$(grep -m1 '^version' "$srcdir/Cargo.toml" 2>/dev/null | sed -E 's/.*"([^"]*)".*/\1/')"
        h="${h#v-}"
        [ "$h" = "v" ] && h=absent
    fi
    # Guarded INSIDE: a plain-directory sibling has no git repo (exit 128),
    # which would kill the loop under set -euo pipefail (round 6's missing
    # siblings hit exactly that — the census died before its first row).
    dirty="$( (git -C "$srcdir" status --porcelain 2>/dev/null || true) | wc -l | tr -d ' ')"
    sibling_heads="$sibling_heads\"$s\":\"$h(d$dirty)\","
    treeh="$( (tar -C "$srcdir" -cf - src 2>/dev/null || true) | sha256sum | cut -c1-12)"
    sibling_src_trees="$sibling_src_trees\"$s\":\"$treeh\","
done
sibling_heads="${sibling_heads%,}}"
sibling_src_trees="${sibling_src_trees%,}}"

cat > "$ENVF" <<EOF
{
  "commit": "$commit",
  "dirty": "$(git -C "$REPO" status --porcelain | wc -l)",
  "arch": "$arch",
  "kernel": "$kernel",
  "cpu": "$cpu",
  "cores": $cores,
  "threads_recorded": $THREADS,
  "repeat": $REPEAT,
  "max_mb": $MAX_MB,
  "large_mb": $LARGE_MB,
  "codecs": $codecs_json,
  "codec_writers": {"lzma":"both","ppmd":"both","bzip2":"both","deflate":"both","deflate64":"both","delta":"7zz_only","bcj_x86":"7zz_only","aes_lzma2":"both","chain_arm":"both","chain_bcj":"both","chain_delta":"both"},
  "chain_multi": $CHAIN_MULTI,
  "sibling_heads": $sibling_heads,
  "sibling_src_trees": $sibling_src_trees,
  "aes_password": "$AES_PASS",
  "x_semantics": "x wall = extract-to-disk for both engines; 7zippy x never CRC-verifies (src/cli.rs::cmd_extract — the only CLI CRC gate is cmd_test) while 7zz x does; byte-exactness rides the untimed diff -r against a truth copy (ADVERSARIAL_REVIEW F2/F20)",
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
# get the same discipline criterion gives benches. The function fails when
# every repeat's command failed, so `t=$(timed ...) || record-FAIL` catches a
# dying engine (a $() inside a || list suppresses set -e for everything
# inside it — the status must be carried out explicitly).
timed() {
    local ok=0 median=() t0 t1
    for _ in $(seq 1 "$REPEAT"); do
        t0=$(now_ns)
        if "$@" >/dev/null 2>"$OUT/last-err"; then ok=1; fi
        t1=$(now_ns)
        median+=($((t1 - t0)))
    done
    # Even repeat counts take the UPPER middle (the slower of the two
    # middle shots) — an even-N "median" was otherwise always the lower
    # sample, a slight speedover reading for whichever engine.
    printf '%s\n' "${median[@]}" | sort -n | awk '{a[NR]=$1} END { if (NR % 2) print a[(NR+1)/2]; else print a[NR/2+1] }'
    [ "$ok" = 1 ]
}

row() { echo "$1" >> "$JSONL"; }

WORK="$OUT/work"
mkdir -p "$WORK"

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

# ── codec lanes (extended census; CENSUS_CODECS) ─────────────────────────────
# Matched-settings table, `-m0=<method[:dict]>` ↔ 7zz `-m0=<spec>`:
#   lzma       ours -mlzma:1m (lc=3/lp=0/pb=2, dict 1 MiB)  ↔ -m0=lzma -md=1m
#   ppmd       ours -mppmd (order 6, mem 16 MiB)            ↔ -m0=ppmd:mem=16m:o=6
#   bzip2      ours -mbzip2 (level 6 = 600k block)          ↔ -m0=bzip2 -md=600k
#   deflate    ours -mdeflate (level 12, DEFLATE_LEVEL in
#              src/pipeline/deflate.rs)                     ↔ -m0=deflate -mx=9 (pinned).
#              The 2026-12-12 matched-settings audit re-measured the old
#              6↔6 pin as an unfair pair: 7zz 23.01's deflate ladder
#              saturates at -mx=5 (-mx=5..9 outputs sit in a 0.1% band)
#              and its "6" is heavier than gzippy's 6 (round-9 read
#              ratio 1.032 at encode 0.17). Pinned at both engines'
#              strongest honest spec (-mx=9 ↔ ours 12): the measured row
#              is ratio 1.001 at encode 0.18x, decode unchanged.
#   deflate64  ours -mdeflate64                             ↔ -m0=deflate64
#   delta      decode-only: -m0=delta:4 -m1=lzma2 (no CLI chain-encode route; -md is
#              E_INVALIDARG on 7-Zip 25.x for filter-chain writes, so 7zz's level
#              dict rides — both decoders read the stored props)
#   bcj_x86    decode-only: -m0=bcj -m1=lzma2 (the x86 filter is named bcj in 7-Zip 25.x)
#   aes_lzma2  writer lane (#71's -p route): ours -mlzma2:<dict> -p<pass> (AES-256-CBC
#              wrapped LZMA2 folders, data encryption only — no -mhe, our parser
#              reads plain headers); 7zz wraps the folder coder in AES when a
#              password is set
#   chain_arm / chain_bcj / chain_delta   writer lanes (#71's chain encode_all):
#   ours `-m0=<filter> -m1=lzma2:<dict>` ↔ 7zz `-m0=<filter> -m1=LZMA2:d=<dict>`.
#   7zz needs the dict spelled on the LZMA2 coder (`d=1m`); a bare `lzma2:1m`
#   shorthand is E_INVALIDARG there, while our make_coder grammar takes it.
codec_is_writer_us() {
    case "$1" in
        lzma|ppmd|bzip2|deflate|deflate64|chain_arm|chain_bcj|chain_delta|aes_lzma2) return 0 ;;
        *) return 1 ;;
    esac;
}
codec_is_decode_only() { case "$1" in delta|bcj_x86|aes_lzma2) return 0 ;; *) return 1 ;; esac; }

in_codecs() {   # $1 codec id — is the lane named in the CENSUS_CODECS list?
    local c
    for c in $CODECS; do [ "$c" = "$1" ] && return 0; done
    return 1
}

codec_us_args() {
    case "$1" in
        lzma)       printf '%s' "-mlzma:$DICT" ;;
        ppmd)       printf '%s' "-mppmd" ;;
        bzip2)      printf '%s' "-mbzip2" ;;
        deflate)    printf '%s' "-mdeflate" ;;
        deflate64)  printf '%s' "-mdeflate64" ;;
        chain_arm)  printf '%s' "-m0=arm -m1=lzma2:$DICT" ;;
        chain_bcj)  printf '%s' "-m0=bcj -m1=lzma2:$DICT" ;;
        chain_delta)  printf '%s' "-m0=delta:4 -m1=lzma2:$DICT" ;;
        aes_lzma2)    printf '%s' "-mlzma2:$DICT -p$AES_PASS" ;;
    esac
}

codec_7zz_args() {   # $1 codec, $2 level
    case "$1" in
        lzma)      printf '%s' "-m0=lzma -md=$DICT -mmt=1 -mx=$2" ;;
        ppmd)      printf '%s' "-m0=ppmd:mem=16m:o=6 -mmt=1 -mx=$2" ;;
        bzip2)     printf '%s' "-m0=bzip2 -md=600k -mmt=1 -mx=$2" ;;
        deflate)   printf '%s' "-m0=deflate -mx=9 -mmt=1" ;;          # pinned to 7zz's own strongest honest deflate (the 2026-12-12 matched-settings audit)
        deflate64) printf '%s' "-m0=deflate64 -mmt=1 -mx=$2" ;;
        delta)     printf '%s' "-m0=delta:4 -m1=lzma2 -mmt=1 -mx=$2" ;;
        bcj_x86)   printf '%s' "-m0=bcj -m1=lzma2 -mmt=1 -mx=$2" ;;
        aes_lzma2) printf '%s' "-m0=lzma2 -md=$DICT -mmt=1 -mx=$2 -p$AES_PASS" ;;
        chain_arm) printf '%s' "-m0=arm -m1=LZMA2:d=$DICT -mmt=1 -mx=$2" ;;
        chain_bcj) printf '%s' "-m0=bcj -m1=LZMA2:d=$DICT -mmt=1 -mx=$2" ;;
        chain_delta) printf '%s' "-m0=delta:4 -m1=LZMA2:d=$DICT -mmt=1 -mx=$2" ;;
    esac
}

# One codec lane's cell for one member. Failures land as clean FAIL rows and
# the lane returns — a failing coder never stops the sweep (an unknown codec
# name gets the same treatment: both engines Err, receipt keeps going).
run_codec_cell() {   # $1 codec, $2 mem, $3 src, $4 level
    local codec=$1 mem=$2 src=$3 level=$4
    # Rows carry the level 7zz actually ran: the deflate lane pins 7zz to
    # -mx=9 (its own strongest honest deflate — the 2026-12-12 matched-
    # settings audit) regardless of the sweep's level; ours rides the
    # wrapper's DEFLATE_LEVEL=12 (see src/pipeline/deflate.rs for the pair's
    # measured row: ratio 1.001, encode 0.18).
    local lvl=$level
    [ "$codec" = "deflate" ] && lvl=9
    local arc7="$WORK/i-$codec.7z" arcu="$WORK/u-$codec.7z"
    local arc_own="$arc7"
    local t st st2 s7 sus verdict xc
    s7=0; sus=0
    local pw=()
    if [ "$codec" = "aes_lzma2" ]; then pw=(-p"$AES_PASS"); fi
    if codec_is_writer_us "$codec"; then arc_own="$arcu"; fi
    rm -f "$arc7" "$arcu"
    rm -rf "$WORK/xu" "$WORK/x7" "$WORK/xc"

    if codec_is_writer_us "$codec"; then
        # ── ours encode (matched CLI spec) ──────────────────────────────────
        # codec_us_args can be two tokens now (the chain lanes' filter +
        # LZMA2 specs), so word-split it: an unquoted expansion stays one
        # arg per `-m` spec. No glob chars, only those two verbs, safe.
        t=$(timed "$Z7ZIPPY" a $(codec_us_args "$codec") "$arcu" "$src") || {
            row "{\"corpus\":\"$mem\",\"kind\":\"encode_${codec}_us\",\"level\":$lvl,\"status\":\"FAIL\"}"
            echo "  [FAIL] our encode[$codec] $mem"; return 0; }
        sus=$(need_bytes "$arcu")
        row "{\"corpus\":\"$mem\",\"kind\":\"encode_${codec}_us\",\"level\":$lvl,\"thread\":1,\"ns\":$t,\"status\":\"ok\",\"bytes_out\":$sus,\"bytes_in\":$sz}"
    elif ! codec_is_decode_only "$codec"; then
        # unknown lane: both engines Err — clean FAIL rows, sweep continues.
        if t=$(timed "$Z7ZIPPY" a "-m$codec" "$arcu" "$src"); then
            sus=$(need_bytes "$arcu" 2>/dev/null || echo 0)
            row "{\"corpus\":\"$mem\",\"kind\":\"encode_${codec}_us\",\"level\":$lvl,\"thread\":1,\"ns\":$t,\"status\":\"ok\",\"bytes_out\":$sus,\"bytes_in\":$sz}"
        else
            row "{\"corpus\":\"$mem\",\"kind\":\"encode_${codec}_us\",\"level\":$lvl,\"status\":\"FAIL\"}"
        fi
        t=$(timed "$ZZ" a -t7z "-m0=$codec" -mmt=1 -mx=$level "$arc7" "$src") \
            || row "{\"corpus\":\"$mem\",\"kind\":\"encode_${codec}_7zz\",\"level\":$lvl,\"status\":\"FAIL\"}"
        echo "  [FAIL] unknown codec lane [$codec] $mem — clean Err rows recorded"
        return 0
    fi

    # ── 7zz encode (its spec is also the archive both decode walls read) ──
    t=$(timed "$ZZ" a -t7z $(codec_7zz_args "$codec" "$level") "$arc7" "$src") || {
        row "{\"corpus\":\"$mem\",\"kind\":\"encode_${codec}_7zz\",\"level\":$lvl,\"status\":\"FAIL\"}"
        echo "  [FAIL] 7zz encode[$codec] $mem"; return 0; }
    s7=$(need_bytes "$arc7")
    row "{\"corpus\":\"$mem\",\"kind\":\"encode_${codec}_7zz\",\"level\":$lvl,\"thread\":1,\"ns\":$t,\"status\":\"ok\",\"bytes_out\":$s7,\"bytes_in\":$sz}"

    # ── decode walls: 7zz t across thread counts; ours t once (recorded
    # thread:1 like the legacy rows).
    for st in $(seq 1 $THREADS); do
        t=$(timed "$ZZ" t -mmt=$st "${pw[@]+"${pw[@]}"}" "$arc7") && st2=ok || st2=FAIL
        row "{\"corpus\":\"$mem\",\"kind\":\"decode_${codec}_7zz\",\"level\":$lvl,\"thread\":$st,\"ns\":$t,\"status\":\"$st2\",\"bytes_out\":$sz,\"bytes_in\":$s7}"
    done
    t=$(timed "$Z7ZIPPY" t "${pw[@]+"${pw[@]}"}" "$arc_own") && st2=ok || st2=FAIL
    row "{\"corpus\":\"$mem\",\"kind\":\"decode_${codec}_us\",\"level\":$lvl,\"thread\":1,\"ns\":$t,\"status\":\"$st2\",\"bytes_out\":$sz,\"bytes_in\":$sus}"

    # ── x walls (F2): extract-to-disk, both engines on the lane archive;
    # untimed diff -r against the truth copy is the row's `exact` field.
    t=$(timed "$Z7ZIPPY" x -o"$WORK/xu" "${pw[@]+"${pw[@]}"}" "$arc_own") && st2=ok || st2=FAIL
    diff -rq "$WORK/truth" "$WORK/xu" >/dev/null 2>&1 && verdict=ok || verdict=FAIL
    row "{\"corpus\":\"$mem\",\"kind\":\"x_${codec}_us\",\"level\":$lvl,\"thread\":1,\"ns\":$t,\"status\":\"$st2\",\"bytes_out\":$sz,\"bytes_in\":$sus,\"exact\":\"$verdict\"}"
    t=$(timed "$ZZ" x -o"$WORK/x7" -y "${pw[@]+"${pw[@]}"}" "$arc7") && st2=ok || st2=FAIL
    diff -rq "$WORK/truth" "$WORK/x7" >/dev/null 2>&1 && verdict=ok || verdict=FAIL
    row "{\"corpus\":\"$mem\",\"kind\":\"x_${codec}_7zz\",\"level\":$lvl,\"thread\":1,\"ns\":$t,\"status\":\"$st2\",\"bytes_out\":$sz,\"bytes_in\":$s7,\"exact\":\"$verdict\"}"

    # ── interop cross-checks (untimed): who reads whose archive, byte-exact.
    if codec_is_writer_us "$codec"; then
        # The writer-lane cross: 7zz extracts OUR archive. The password MUST
        # ride the AES lane here — 7zz without it drops to its password
        # prompt on stdin, and that prompt eats the census reader's corpus
        # pipe (found live when the aes lane became a writer lane).
        "$ZZ" x -o"$WORK/xc" -y ${pw[@]+"${pw[@]}"} "$arcu" >/dev/null 2>&1 \
            && diff -rq "$WORK/truth" "$WORK/xc" >/dev/null 2>&1 && xc=ok || xc=FAIL
        row "{\"corpus\":\"$mem\",\"kind\":\"cross_${codec}_7zz_reads_us\",\"level\":$lvl,\"status\":\"$xc\"}"
    fi
    "$Z7ZIPPY" x -o"$WORK/xc" "${pw[@]+"${pw[@]}"}" "$arc7" >/dev/null 2>&1 \
        && diff -rq "$WORK/truth" "$WORK/xc" >/dev/null 2>&1 && xc=ok || xc=FAIL
    row "{\"corpus\":\"$mem\",\"kind\":\"cross_${codec}_us_reads_7zz\",\"level\":$lvl,\"status\":\"$xc\"}"

    echo "  [cell] $mem [$codec]  in=$sz  7zz=$s7  us=$sus"
}

# One member's full cell: the LZMA2 reference lane (v18 row shape byte-for-
# byte; x walls appended when extended), then every named codec lane in
# list order.
run_member_cell() {   # $1 mem, $2 src, $3 level
    local mem=$1 src=$2 level=$3
    local sz c7zz7z cus7z t_c7zz t_cus s7zz sus t_d7zz t_dus t_xu t_x7 st xc t xcu

    sz=$(need_bytes "$src")
    rm -rf "$WORK/truth" "$WORK/xu" "$WORK/x7" "$WORK/xc"
    mkdir -p "$WORK/truth"
    cp "$src" "$WORK/truth/$(basename "$src")"

    if in_codecs lzma2; then
    c7zz7z="$WORK/i.7z"
    cus7z="$WORK/u.7z"
    rm -f "$c7zz7z" "$cus7z"

    # ── encode: same algorithm (LZMA2), same dict, one thread ──────────────
    t_c7zz=$(timed "$ZZ" a -t7z -m0=lzma2 -md=$DICT -mmt=1 -mx=$level "$c7zz7z" "$src") || {
        row "{\"corpus\":\"$mem\",\"kind\":\"encode_7zz\",\"level\":$level,\"status\":\"FAIL\"}"
        echo "  [FAIL] 7zz encode $mem"; return 0; }
    s7zz=$(need_bytes "$c7zz7z")

    t_cus=$(timed "$Z7ZIPPY" a -mlzma2:$DICT "$cus7z" "$src") || {
        row "{\"corpus\":\"$mem\",\"kind\":\"encode_us\",\"level\":$level,\"status\":\"FAIL\"}"
        echo "  [FAIL] our encode $mem"; return 0; }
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

    # ── x walls (F2): extract-to-disk alongside `t`, both engines — the
    # extended census only; 7zippy x never CRC-verifies (env x_semantics).
    if [ "$EXTENDED" = 1 ]; then
        t_xu=$(timed "$Z7ZIPPY" x -o"$WORK/xu" "$cus7z") && st=ok || st=FAIL
        diff -rq "$WORK/truth" "$WORK/xu" >/dev/null 2>&1 && xcu=ok || xcu=FAIL
        row "{\"corpus\":\"$mem\",\"kind\":\"x_us\",\"level\":$level,\"thread\":1,\"ns\":$t_xu,\"status\":\"$st\",\"bytes_out\":$sz,\"bytes_in\":$sus,\"exact\":\"$xcu\"}"
        t_x7=$(timed "$ZZ" x -o"$WORK/x7" -y "$c7zz7z") && st=ok || st=FAIL
        diff -rq "$WORK/truth" "$WORK/x7" >/dev/null 2>&1 && xcu=ok || xcu=FAIL
        row "{\"corpus\":\"$mem\",\"kind\":\"x_7zz\",\"level\":$level,\"thread\":1,\"ns\":$t_x7,\"status\":\"$st\",\"bytes_out\":$sz,\"bytes_in\":$s7zz,\"exact\":\"$xcu\"}"
    fi
    fi # in_codecs lzma2

    # ── the census's other codec lanes, list order ─────────────────────────
    local codec
    for codec in $CODECS; do
        [ "$codec" = "lzma2" ] && continue
        run_codec_cell "$codec" "$mem" "$src" "$level"
    done
}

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
    run_member_cell "$mem" "$src" "$level"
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
  rm -rf "$MULTI_IN"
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

# ── optional: chain thread-scaling cell (CENSUS_CHAIN_MULTI=1, #71) ───────
# The fan-out cell re-run through the two-coder route: `-m0=<filter>
# -m1=lzma2` on both engines over the same 8-member bundle — 7zz spells
# the dict attached (`-m1=LZMA2:d=1m`; bare shorthand is E_INVALIDARG),
# ours `-m1=lzma2:1m` — taskset-capped per CPU count like the LZMA2 cell,
# ours riding #71's fragment-queue route (XZIPPY_PAR_THREADS). Rows land
# under corpus `chain/<lane>` with a chain_ lane infix in the kinds, so
# report.py keeps them out of the LZMA2 scaling curves.
if [ "$CHAIN_MULTI" = "1" ] && command -v taskset >/dev/null 2>&1; then
  MULTI_IN="$WORK/multi-in"
  rm -rf "$MULTI_IN"
  mkdir -p "$MULTI_IN"
  collect | sort | while IFS=$'\t' read -r corpus src; do
    [ -f "$src" ] || continue
    printf '%s\t%s\n' "$(need_bytes "$src")" "$src"
  done | sort -n | head -8 | while IFS=$'\t' read -r _sz src; do
    cp "$src" "$MULTI_IN/$(basename "$src")" 2>/dev/null || true
  done
  n_multi=$(ls "$MULTI_IN" 2>/dev/null | wc -l | tr -d ' ')
  if [ "$n_multi" -ge 4 ]; then
    multi_bytes=0
    for f in "$MULTI_IN"/*; do
        bs=$(need_bytes "$f")
        multi_bytes=$((multi_bytes + bs))
    done
    echo "  [chain bundle] $MULTI_IN: $n_multi files, ${multi_bytes}B"
    for chain_lane in arm bcj; do
      case "$chain_lane" in
          arm) cspec7="arm"  ;; bcj) cspec7="bcj" ;;
          *) echo "  [chain skip] no 7zz spec for lane $chain_lane"; continue ;;
      esac
      f7zz="$WORK/chain-$chain_lane.7zz.7z"
      fus="$WORK/chain-$chain_lane.us.7z"
      rm -f "$f7zz" "$fus"
      for t in $(seq 1 $THREADS); do
        mask="0-$((t-1))"
        tf7zz=$(timed taskset -c "$mask" "$ZZ" a -t7z -m0=$cspec7 -m1=LZMA2:d=$DICT -mmt=$t -mx=$level "$f7zz" "$MULTI_IN") \
          && st7=ok || st7=FAIL
        sf7zz=$(need_bytes "$f7zz" 2>/dev/null || echo 0)
        row "{\"corpus\":\"chain/$chain_lane\",\"kind\":\"encode_chain_${chain_lane}_threadscal_7zz\",\"level\":$level,\"thread\":$t,\"ns\":$tf7zz,\"status\":\"$st7\",\"bytes_out\":$sf7zz,\"bytes_in\":$multi_bytes}"
        tfus=$(timed env XZIPPY_PAR_THREADS=$t XZIPPY_PAR_CHUNK=3145728 \
              taskset -c "$mask" "$Z7ZIPPY" a -m0=$cspec7 -m1=lzma2:$DICT "$fus" "$MULTI_IN"/*) \
          && stu=ok || stu=FAIL
        sfus=$(need_bytes "$fus" 2>/dev/null || echo 0)
        row "{\"corpus\":\"chain/$chain_lane\",\"kind\":\"encode_chain_${chain_lane}_threadscal_us\",\"level\":$level,\"thread\":$t,\"ns\":$tfus,\"status\":\"$stu\",\"bytes_out\":$sfus,\"bytes_in\":$multi_bytes}"
        echo "    [chain-$chain_lane t=$t] 7zz=$tf7zz ns ($st7)  us=$tfus ns ($stu)"
      done
      # decode + interop at full width (one row each).
      mb=$THREADS
      t_d7zz=$(timed taskset -c "0-$((mb-1))" "$ZZ" t -mmt=$mb "$f7zz") && st=ok || st=FAIL
      row "{\"corpus\":\"chain/$chain_lane\",\"kind\":\"decode_chain_${chain_lane}_threadscal_7zz\",\"level\":$level,\"thread\":$mb,\"ns\":$t_d7zz,\"status\":\"$st\",\"bytes_out\":$multi_bytes,\"bytes_in\":$sf7zz}"
      t_dus=$(timed taskset -c "0-$((mb-1))" "$Z7ZIPPY" t "$fus") && st=ok || st=FAIL
      row "{\"corpus\":\"chain/$chain_lane\",\"kind\":\"decode_chain_${chain_lane}_threadscal_us\",\"level\":$level,\"thread\":$mb,\"ns\":$t_dus,\"status\":\"$st\",\"bytes_out\":$multi_bytes,\"bytes_in\":$sfus}"
      "$ZZ" t "$fus" >/dev/null 2>&1 && xc=ok || xc=FAIL
      row "{\"corpus\":\"chain/$chain_lane\",\"kind\":\"cross_7zz_reads_us\",\"level\":$level,\"status\":\"$xc\"}"
      "$Z7ZIPPY" t "$f7zz" >/dev/null 2>&1 && xc=ok || xc=FAIL
      row "{\"corpus\":\"chain/$chain_lane\",\"kind\":\"cross_us_reads_7zz\",\"level\":$level,\"status\":\"$xc\"}"
    done
  else
    echo "  [chain bundle skip] fewer than 4 staged members — no chain cell"
  fi
fi

# ── optional: the large-member tier (CENSUS_LARGE_MB, F8/R4) ─────────────
# Second sweep over members >= the cap (the census corpora's tool.bin,
# monorepo.tar, data.sqlite, weights.safetensors at the default caps).
# Same lanes as the small sweep; corpus rows prefixed `large/`. Unset
# keeps the tier closed entirely.
if [ "$LARGE_MB" -gt 0 ]; then
  echo "== large-member tier (>= ${LARGE_MB}MB) =="
  for level in $LEVELS; do
  collect | sort |
  while IFS=$'\t' read -r corpus src; do
    [ -f "$src" ] || continue
    sz=$(need_bytes "$src")
    if [ "$sz" -lt $((LARGE_MB * 1024 * 1024)) ]; then
        continue
    fi
    mem="large/$(basename "$src")"
    run_member_cell "$mem" "$src" "$level"
  done
  done
fi

echo "census complete -> $JSONL"
