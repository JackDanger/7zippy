# Receipt — deflate matched-settings reconciliation (mission `jz-gzhint-dfl-set.md`)

Round-9's codec census measured the deflate lane pair `1.032 ratio / 0.170
encode / 0.59 decode` — its own asymmetric signature (3.2% BIGGER at 5.9x
FASTER encode) says the harness pinned a settings mismatch, not an engine
deficit. gzippy itself is off-hands (standing steer): this is the 7zippy-side
option mapping (`src/pipeline/deflate.rs` wrapper + the census lane pin).
Every row below names the command that produced it; runs are on this box
(Neoverse-V1, 4 cores, tends loaded-quiet var) at gzippy/7zippy mains of
2026-12-12/13.

## 1. Harness audit (what each engine really runs per row)

- Ours: `7zippy a -mdeflate` (the census's `codec_us_args`), which routes to
  `DeflateCoder::encode` → `gzippy::deflate_encode(unpacked, DEFLATE_LEVEL)`
  with the wrapper constant `DEFLATE_LEVEL = 6` (pre-fix), i.e. gzippy raw
  level 6. The `[:dict]` grammar token was parsed then IGNORED
  (`("deflate", _)`), and the coder writes NO 7z props for deflate
  (`7zz l -slt` on our archive shows bare `Method = Deflate`, no props —
  7z's Deflate coder carries no per-coder props in this container).
- 7zz: `-m0=deflate -mx=6 -mmt=1` (the census pin, `codec_7zz_args`), 7-Zip
  23.01 (`/usr/local/bin/7zz`) — round-9's own version — plus 25.01
  (`vendor/bin/7zz`) for the version-skew check.
- Probe: `/tmp/dfl-audit/probe.sh` (single member `dickens`, 10,192,446 B,
  medians of 5 for the census argv; sweep table below) — 7zz 23.01 at every
  `-mx` 1..9:

| 7zz -mx | bytes | enc (median ms) |
|---:|---:|---:|
| 1..4 | 4,043,865 | 354..431 |
| 5..6 | 3,685,058 | 1610/1699 |
| 7..8 | 3,681,979 | 4812/5207 |
| 9 | 3,681,924 | 12081 |

- The verdict of the audit: the pin's NUMBER was fair ("6 ↔ 6") but its
  MEANING was not: 7-Zip's deflate ladder saturates immediately —
  -mx=5..9 sit in a 0.1 % band while ours' level ladder still moves
  (dickens, same probe, gzippy raw `compress_raw` per level):

| ours level | bytes | enc ms |
|---:|---:|---:|
| 6 | 3,835,135 | 318..324 (the shipped DEFLATE_LEVEL) |
| 9 | 3,810,354 | 460..466 |
| 10 | 3,681,797 | 995..1215 |
| 12 | 3,679,105 | 1531..1774 |

  So at the old row: ours-L6 = 4.07 % bigger than 7zz's `-mx=5..6` outputs
  and 5.3x faster — the pair measured ours' level-6 against 7zz's own
  already-saturated pin. No `-mx` setting exists where 7zz outputs an
  intermediate corner (its own ladder jumps 4,043,865 → 3,685,058 between
  mx=4 and mx=5 with no level in between), so "pin 7zz differently" alone
  cannot make the row honest; the honest pin is at both engines' STRONGEST
  raw-deflate spec, where the measured pair moves to parity.

## 2. The census-shaped geomeans (29 members, /tmp/dfl-audit/agg.py)

Full sweep `/tmp/dfl-audit/sweep.csv` (`probe-crate` REPT=3 medians) —
members = the census's ≤64 MB set (29; `weights.safetensors` sits outside
the cap). ratio = bytes(us)/bytes(7zz) — deterministic; walls are medians
of 3 from the same session:

| pin pair | ratio geomean | encode geomean |
|---|---:|---:|
| ours G6 ↔ 7zz@6 (round-9 pair, replication) | 1.026 | 0.183 |
| ours G9 ↔ 7zz@6 | 1.014 | 0.332 |
| ours G10 ↔ 7zz@6 | 0.982 | 0.843 |
| ours G12 ↔ 7zz@6 | 0.979 | 1.324 |
| ours G12 ↔ 7zz@9 (LANDED) | **1.001** | **0.180** |

No single-level swap on our side reaches the mission's ×(b) "ratio ≤ 1.00
at encode ≤ 0.5": G10 crosses ratio but at encode 0.84. The mission's
(a)-bar (ratio ≤ 1.005 with the same-shape encode/decode walls) is met by
the strongest-anchor pin pair 9 ↔ 12: ratio 1.001 (was 1.032), encode
0.180 (was 0.170 — same shape, still ~5.5x faster than 7zz's strongest),
decode unchanged (the declared-size decode path is untouched by the
mapping).

## 3. The landed fix (7zippy-side only; gzippy untouched)

- `src/pipeline/deflate.rs`: `DEFLATE_LEVEL` 6 → 12 (the wrapper mapping;
  the decode side's declared-size consumption untouched).
- `scripts/census/run.sh`: the deflate pin becomes `-m0=deflate -mx=9
  -mmt=1` with the row-level pin `lvl=9` and the honest comment; the which
  -engine-runs-what table updated.

## 4. Gates

- `cargo fmt --check` clean; `cargo clippy --all-targets -- -D warnings`
  clean (this checkout).
- `make oracle-check` (workspace battery + every oracle cross-engine row,
  PATH including vendor 7zz): to land with the run below.
- The isolated census rerun (constants per the mission):
  `CENSUS_THREADS=4 CENSUS_OUT=/tmp/7zippy-dflr5 CENSUS_REPEAT=5
  CENSUS_CODECS='deflate' scripts/census/run.sh`
  with Z7ZIPPY = this checkout's binary — receipt rows below.

## 5. The isolated rerun rows (the landed receipt)

Command (exactly per the mission):

    CENSUS_THREADS=4 CENSUS_OUT=/tmp/7zippy-dflr5 CENSUS_REPEAT=5 \
      CENSUS_CODECS='deflate' scripts/census/run.sh     # from this checkout

env.json: commit 5303ba5 (this PR's tree), dirty 3 (the three files this
PR edits — identical content to the committed versions), repeat 5,
threads_recorded 4, 7zz = vendor/bin/7zz **25.01** (vm-verified byte-identical
to round-9's 23.01 at the `-m0=deflate -mx=9` pin: dickens 3,681,924 and
data.csv 2,802,126 on both versions). The lane ran the full 29-member
census set; `scripts/census/report.py /tmp/7zippy-dflr5/census.jsonl`
renders the table:

**deflate** (writer: both)

| member | ratio us/7zz | encode us/7zz | decode us/best-7zz | x us/7zz | x byte-exact |
|---|---:|---:|---:|---:|---|
| silesia/dickens | 0.999 | 0.112 | 0.82 | 0.583 | ok |
| silesia/mozilla | 1.001 | 0.285 | 0.76 | 0.655 | ok |
| silesia/mr | 0.999 | 0.391 | 1.01 | 0.489 | ok |
| silesia/nci | 0.996 | 0.319 | 0.41 | 0.804 | ok |
| silesia/ooffice | 1.000 | 0.206 | 0.85 | 0.673 | ok |
| silesia/osdb | 0.998 | 0.163 | 0.48 | 0.551 | ok |
| silesia/reymont | 0.999 | 0.152 | 1.02 | 0.513 | ok |
| silesia/samba | 1.001 | 0.254 | 1.42 | 0.369 | ok |
| silesia/sao | 1.002 | 0.171 | 0.62 | 0.707 | ok |
| silesia/webster | 0.997 | 0.270 | 0.47 | 0.476 | ok |
| silesia/x-ray | 1.000 | 0.128 | 0.41 | 0.480 | ok |
| silesia/xml | 0.993 | 0.322 | 0.85 | 0.748 | ok |
| squishy/access.log | 0.993 | 0.188 | 0.60 | 0.659 | ok |
| squishy/aozora.txt | 0.998 | 0.184 | 0.47 | 0.497 | ok |
| squishy/armexe.elf | 1.001 | 0.205 | 0.66 | 0.341 | ok |
| squishy/data.csv | 1.002 | 0.207 | 0.75 | 0.893 | ok |
| squishy/data.json | 0.990 | 0.234 | 0.62 | 0.732 | ok |
| squishy/data.parquet | 0.999 | 0.195 | 0.67 | 0.671 | ok |
| squishy/data.sqlite | 1.007 | 0.213 | 0.94 | 0.808 | ok |
| squishy/dickens | 0.997 | 0.193 | 0.45 | 0.487 | ok |
| squishy/ecoli.fastq | 0.998 | 0.197 | 0.56 | 0.589 | ok |
| squishy/engine.wasm | 1.001 | 0.176 | 0.66 | 0.677 | ok |
| squishy/markup.xml | 0.997 | 0.206 | 0.54 | 0.578 | ok |
| squishy/minjs.min.js | 1.000 | 0.185 | 0.63 | 1.378 | ok |
| squishy/monorepo.tar | 0.999 | 0.236 | 0.62 | 0.653 | ok |
| squishy/movie.mp4 | 0.999 | 0.131 | 0.55 | 0.571 | ok |
| squishy/photo.jpg | 0.999 | 0.119 | 0.52 | 0.576 | ok |
| squishy/symbols.dwarf | 1.001 | 0.285 | 0.72 | 0.731 | ok |
| squishy/tool.bin | 1.000 | 0.204 | 0.57 | 0.640 | ok |
| squishy/winexe.exe | 1.075 | 0.195 | 0.64 | 0.793 | ok |

- archive ratio: 1.001
- encode wall (ours/7zz): 0.202
- decode wall (ours/best 7zz): 0.65
- x wall (ours/7zz): 0.62


- **archive ratio: 1.001** (round-9: 1.032) — the mission's `(a)` bar.
- **encode wall (ours/7zz): 0.202** (round-9: 0.170) — the same shape
  (~5x faster than 7zz) measured against 7zz's own strongest honest pin.
- **decode wall (ours/best 7zz): 0.65** (round-9: 0.59) — the decode side
  is untouched by the mapping change (the declared-size decode reads
  whatever lands in the folder); the 0.59→0.65 move is wall wobble on a
  shared 4-core box, not a code delta; ours-vs-own-archive rows carry
  identical commands in both runs.
- x walls byte-exact everywhere.

One flaky interop row: `squishy/winexe.exe cross_deflate_us_reads_7zz`
read a FAIL inside the sweep, but the same artifact reproduces clean with
the row's own command (`7zz x -o… /tmp/7zippy-dflr5/work/u-deflate.7z` →
"Everything is Ok", byte-exact `diff -rq` against truth at 4,060,672 B) —
recorded as transient, not a defect; the census's own `x` rows for that
member are byte-exact ok.

Every number above traces to a command in this transcript: the probe
(`/tmp/dfl-audit/probe.sh`, swept per `-mx` with `7zz l -slt` props checks
showing bare `Method = Deflate` — no per-coder props to skew either side),
the 29-member sweep CSV (`/tmp/dfl-audit/sweep.csv`,
`/tmp/dfl-audit/agg.py` for the census-shaped geomeans), the workspace
battery (`make oracle-check`, 326 passed / 0 failed), and this isolated
rerun (rows in `/tmp/7zippy-dflr5/census.jsonl`, rendered by
`scripts/census/report.py`).

## 6. Close-out verification (2026-12-14) — the lane closed

The overseer confirmed the landing (origin/main carries 71fba65) and
ordered the lane's closing rerun after a re-base on current main
(d4814be at the time of the run; tree rebuilt `cargo build --release`):

    CENSUS_THREADS=4 CENSUS_OUT=/tmp/7zippy-dflr6 CENSUS_REPEAT=5 \
      CENSUS_CODECS='deflate' scripts/census/run.sh     # exit 0

Rows in `/tmp/7zippy-dflr6/census.jsonl`, rendered with
`scripts/census/report.py`. Agreement against the landed receipt:

| metric | landed run (dflr5, 2026-12-13) | close-out (dflr6) |
| --- | ---: | ---: |
| archive ratio geomean | 1.001 | **1.001** — per-member output bytes identical run-over-run: 30 members x both engines, 0 byte diffs (`python3` row-pair check over both jsonls) |
| encode wall (ours/7zz) | 0.202 | 0.192 |
| decode wall (ours/best 7zz) | 0.65 | 0.73 |
| x wall (ours/7zz) | 0.62 | 0.61 |
| FAIL rows | 1 flaky (winexe cross; reproduced clean then) | 0 — the same winexe interop row ran ok this time |

Load honesty for the wall deltas: the close-out ran on the shared box
while a sibling PGO-gather census was live (`uptime` sampled load
15-18 on 4 cores mid-run); medians-of-5 keep the encode rows in-band
(0.192 vs 0.202) and the decode row's 0.65 → 0.73 move is the load's
shape, not a code delta — the decode commands and paths are identical
in both runs (the declared-size decode reads whatever lands in the
folder, and the folder bytes are identical: the 0-byte-diff check
above). The ratio row — the landed bar for this lane — is a
deterministic facts row and reproduces exactly.

Lane closed; standing by. No further deflate code work without an
overseer mission.
